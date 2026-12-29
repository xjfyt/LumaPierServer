//! Account sign-ins only. A desktop label is untrusted presentation data.
//! It must never be resolved against peers, used for routing, or grant access.
use super::{desktop_devices::VIEWER_PREFIX, desktop_sessions, user as sessions};
use chrono::{DateTime, NaiveDateTime, Utc};
use entity::{login_log as log, user, user_token as token};
use sea_orm::{
    sea_query::Expr, ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, DbErr,
    EntityTrait, FromQueryResult, JoinType, QueryFilter, QueryOrder, QuerySelect, Select,
    TransactionTrait,
};
use serde::Serialize;

const LIMIT: usize = 100;
const LABEL: &str = "lumapier-desktop:";

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("desktop session required")]
    Forbidden,
    #[error("session not found")]
    NotFound,
    #[error("use logout for the current session")]
    Current,
    #[error("session storage unavailable")]
    Database(#[from] DbErr),
}

#[derive(FromQueryResult)]
struct Record {
    auth_level: i32,
    id: i32,
    device_id: String,
    platform: String,
    created_at: NaiveDateTime,
    expired_at: i64,
}

#[derive(Serialize)]
struct Entry {
    session_id: i32,
    name: String,
    platform: String,
    current: bool,
    created_at: i64,
    expires_at: i64,
}

#[derive(Serialize)]
pub(crate) struct Page {
    data: Vec<Entry>,
    truncated: bool,
}

fn display(text: &str, limit: usize, fallback: &str) -> String {
    let text = text.trim();
    if text.is_empty()
        || text.len() > limit
        || text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return fallback.into();
    }
    text.into()
}

impl Record {
    fn entry(self, current: bool, admin: bool) -> Entry {
        let created_at = self.created_at.and_utc().timestamp();
        Entry {
            session_id: self.id,
            name: display(
                self.device_id
                    .strip_prefix(LABEL)
                    .or_else(|| self.device_id.strip_prefix(VIEWER_PREFIX))
                    .unwrap_or(""),
                96,
                "LumaPier",
            ),
            platform: display(&self.platform, 48, ""),
            current,
            created_at,
            expires_at: if admin && !desktop_sessions::scoped(self.auth_level) {
                self.expired_at
                    .min(created_at + sessions::ADMIN_SESSION_SECONDS)
            } else {
                self.expired_at
            },
        }
    }
}

// Require a matching native login event as well as the installation marker. A
// browser reporting an identical display name cannot appear in this list.
// The allow-list projection deliberately omits IP, UUID and the bearer token.
fn installations(account: &user::Model, now: i64, include_viewers: bool) -> Select<token::Entity> {
    use log::Column as L;
    use token::Column as T;
    // Desktops can revoke a lost mobile viewer. Viewers cannot manage sessions.
    let mut devices = Condition::any()
        .add(T::DeviceId.eq("lumapier-desktop"))
        .add(T::DeviceId.starts_with(LABEL));
    if include_viewers {
        devices = devices.add(
            Condition::all()
                .add(T::DeviceId.starts_with(VIEWER_PREFIX))
                .add(L::Platform.is_in(["Android", "iOS"])),
        );
    }
    let mut ordinary = Condition::all().add(T::AuthLevel.eq(if account.tfa_enabled {
        sessions::AUTH_TOTP
    } else {
        0
    }));
    if account.is_admin() {
        let cutoff = DateTime::<Utc>::from_timestamp(now - sessions::ADMIN_SESSION_SECONDS, 0)
            .unwrap_or_default()
            .naive_utc();
        ordinary = ordinary.add(T::CreatedAt.gt(cutoff));
    }
    token::Entity::find()
        .join(
            JoinType::InnerJoin,
            token::Entity::belongs_to(log::Entity)
                .from(T::Id)
                .to(L::UserTokenId)
                .into(),
        )
        .filter(T::UserId.eq(account.id))
        .filter(L::UserId.eq(account.id))
        .filter(L::Client.eq(log::CLIENT_NATIVE))
        .filter(Expr::col((token::Entity, T::DeviceId)).equals((log::Entity, L::DeviceId)))
        .filter(Expr::col((token::Entity, T::DeviceUuid)).equals((log::Entity, L::Uuid)))
        .filter(devices)
        .filter(T::CreatedAt.is_not_null())
        .filter(T::ExpiredAt.gt(now))
        .filter(
            Condition::any()
                .add(ordinary)
                .add(T::AuthLevel.eq(desktop_sessions::level(account))),
        )
        .select_only()
        .columns([T::Id, T::DeviceId, T::CreatedAt, T::ExpiredAt, T::AuthLevel])
        // Clearing personal sign-in history does not end a live session.
        // Keep it revocable, but do not surface deleted log metadata.
        .expr_as(
            Expr::case(L::IsDeleted.eq(0), Expr::col((log::Entity, L::Platform))).finally(""),
            "platform",
        )
}

async fn caller(
    db: &impl ConnectionTrait,
    account: &user::Model,
    bearer: &str,
    now: i64,
) -> Result<Record, Error> {
    installations(account, now, false)
        .filter(token::Column::Token.eq(bearer))
        .into_model::<Record>()
        .one(db)
        .await?
        .ok_or(Error::Forbidden)
}

pub(crate) async fn list(
    db: &DatabaseConnection,
    account: &user::Model,
    bearer: &str,
) -> Result<Page, Error> {
    let now = Utc::now().timestamp();
    let current = caller(db, account, bearer, now).await?;
    let mut others = installations(account, now, true)
        .filter(token::Column::Id.ne(current.id))
        .order_by_desc(token::Column::Id)
        .limit(LIMIT as u64)
        .into_model::<Record>()
        .all(db)
        .await?;
    let truncated = others.len() == LIMIT;
    others.truncate(LIMIT - 1);
    let mut data = vec![current.entry(true, account.is_admin())];
    data.extend(
        others
            .into_iter()
            .map(|row| row.entry(false, account.is_admin())),
    );
    Ok(Page { data, truncated })
}

pub(crate) async fn revoke(
    db: &DatabaseConnection,
    account: &user::Model,
    bearer: &str,
    target: i32,
) -> Result<(), Error> {
    let tx = db.begin().await?;
    let owner = sessions::lock_account(&tx, account.id)
        .await?
        .ok_or(Error::Forbidden)?;
    let current = caller(&tx, &owner, bearer, Utc::now().timestamp()).await?;
    desktop_sessions::lock_for_revoke(&tx, &owner, current.id, bearer)
        .await
        .map_err(|error| match error {
            DbErr::Custom(_) => Error::Forbidden,
            other => Error::Database(other),
        })?;
    if current.id == target {
        return Err(Error::Current);
    }
    let now = Utc::now().timestamp();
    installations(&owner, now, true)
        .filter(token::Column::Id.eq(target))
        .into_model::<Record>()
        .one(&tx)
        .await?
        .ok_or(Error::NotFound)?;
    // Same revocation as logout. Constrain the write independently to the
    // caller's own other session, even if a second request raced this one.
    let deleted = token::Entity::delete_many()
        .filter(token::Column::UserId.eq(owner.id))
        .filter(token::Column::Id.eq(target))
        .filter(token::Column::Id.ne(current.id))
        .filter(token::Column::ExpiredAt.gt(now))
        .exec(&tx)
        .await?;
    if deleted.rows_affected != 1 {
        return Err(Error::NotFound);
    }
    tx.commit().await?;
    Ok(())
}
