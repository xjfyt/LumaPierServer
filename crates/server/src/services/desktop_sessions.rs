//! Opt-in, revocable desktop-only grants. Never accepted as console,
//! general client, enrollment or credential-issuance sessions.
use super::{
    desktop_devices::{identity, Error},
    user as sessions,
};
use chrono::Utc;
use entity::{
    user,
    user_token::{self as token, Column as T},
};
use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr,
    EntityTrait, QueryFilter, TransactionTrait,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const DESKTOP: i32 = 5;
const DESKTOP_TOTP: i32 = 6;
const DAY: i64 = 24 * 60 * 60;
const LIFETIME: i64 = 30 * DAY;
const RAW: &str = "lpdt_";
const STORED: &str = "lpdt-sha256:";

pub(super) fn level(account: &user::Model) -> i32 {
    if account.tfa_enabled {
        DESKTOP_TOTP
    } else {
        DESKTOP
    }
}
pub(super) fn scoped(auth_level: i32) -> bool {
    matches!(auth_level, DESKTOP | DESKTOP_TOTP)
}

// The irreversible database key is never a bearer credential. Derive it
// only at the allowed HTTP entry points, never from a stored digest.
pub(crate) fn key(bearer: &str) -> Option<String> {
    bearer
        .starts_with(RAW)
        .then(|| format!("{STORED}{:x}", Sha256::digest(bearer.as_bytes())))
}

pub(crate) async fn exchange(
    db: &DatabaseConnection,
    source: &token::Model,
) -> Result<String, Error> {
    let tx = db.begin().await?;
    let owner = sessions::lock_account(&tx, source.user_id)
        .await?
        .ok_or(Error::Forbidden)?;
    sessions::lock_full_session(&tx, &owner, source.id)
        .await
        .map_err(|e| match e {
            DbErr::Custom(_) => Error::Forbidden,
            other => Error::Database(other),
        })?;
    // Re-read the exact locked credential. Browser handoffs with a bounded
    // parent lifetime and already-scoped tokens cannot buy a new lifetime.
    let login = token::Entity::find_by_id(source.id)
        .filter(T::Token.eq(&source.token))
        .filter(T::Renewable.eq(true))
        .one(&tx)
        .await?
        .ok_or(Error::Forbidden)?;
    let (_, os, _) = identity(&tx, &owner, &login).await?;
    if !matches!(os.as_str(), "Windows" | "macOS") {
        return Err(Error::Forbidden);
    }
    let bearer = format!(
        "{RAW}{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let digest = key(&bearer).ok_or(Error::Forbidden)?;
    let now = Utc::now();
    let updated = token::Entity::update_many()
        .col_expr(T::Token, Expr::value(digest))
        .col_expr(T::AuthLevel, Expr::value(level(&owner)))
        .col_expr(T::ExpiredAt, Expr::value(now.timestamp() + LIFETIME))
        .col_expr(T::UpdatedAt, Expr::value(now.naive_utc()))
        .filter(T::Id.eq(login.id))
        .filter(T::Token.eq(&login.token))
        .filter(T::ExpiredAt.gt(now.timestamp()))
        .exec(&tx)
        .await?;
    if updated.rows_affected != 1 {
        return Err(Error::Forbidden);
    }
    tx.commit().await?;
    Ok(bearer)
}

async fn valid(
    db: &impl ConnectionTrait,
    owner: &user::Model,
    login: &token::Model,
) -> Result<bool, DbErr> {
    Ok(owner.is_enabled()
        && !owner.must_change_password
        && login.user_id == owner.id
        && login.auth_level == level(owner)
        && login.token.starts_with(STORED)
        && login.renewable
        && login.expired_at > Utc::now().timestamp()
        && (owner.tfa_enabled || !sessions::requires_totp(db, owner).await?))
}

/// WebSocket revalidation and explicitly allowed desktop requests only.
/// Input here is the canonical database key returned by the extractor.
pub(crate) async fn authenticate(
    db: &DatabaseConnection,
    stored: &str,
) -> Result<Option<(user::Model, token::Model)>, DbErr> {
    if !stored.starts_with(STORED) {
        return sessions::info_by_access_token(db, stored).await;
    }
    let Some(mut login) = token::Entity::find()
        .filter(T::Token.eq(stored))
        .one(db)
        .await?
    else {
        return Ok(None);
    };
    let Some(owner) = sessions::info_by_id(db, login.user_id).await? else {
        return Ok(None);
    };
    if !valid(db, &owner, &login).await? {
        return Ok(None);
    }
    // Only one write per day, even if an idle socket is verified frequently.
    // Update in place so revocation cannot be undone by a concurrent refresh.
    let now = Utc::now();
    if login.expired_at <= now.timestamp() + LIFETIME - DAY {
        login.expired_at = now.timestamp() + LIFETIME;
        let changed = token::Entity::update_many()
            .col_expr(T::ExpiredAt, Expr::value(login.expired_at))
            .col_expr(T::UpdatedAt, Expr::value(now.naive_utc()))
            .filter(T::Id.eq(login.id))
            .filter(T::Token.eq(stored))
            .filter(T::AuthLevel.eq(login.auth_level))
            .filter(T::ExpiredAt.gt(now.timestamp()))
            .exec(db)
            .await?;
        if changed.rows_affected != 1 {
            return Ok(None);
        }
    }
    Ok(Some((owner, login)))
}

// Only for revoking another desktop login, under the existing account lock.
pub(super) async fn lock_for_revoke(
    tx: &DatabaseTransaction,
    owner: &user::Model,
    id: i32,
    stored: &str,
) -> Result<(), DbErr> {
    if !stored.starts_with(STORED) {
        return sessions::lock_full_session(tx, owner, id).await.map(|_| ());
    }
    let denied = || DbErr::Custom("invalid desktop grant".into());
    token::Entity::update_many()
        .col_expr(T::Id, Expr::col(T::Id).into())
        .filter(T::Id.eq(id))
        .filter(T::Token.eq(stored))
        .filter(T::UserId.eq(owner.id))
        .exec(tx)
        .await?;
    let login = token::Entity::find_by_id(id)
        .filter(T::Token.eq(stored))
        .one(tx)
        .await?
        .ok_or_else(denied)?;
    if !valid(tx, owner, &login).await? {
        return Err(denied());
    }
    Ok(())
}
