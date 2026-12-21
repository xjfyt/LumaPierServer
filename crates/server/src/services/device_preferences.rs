//! Owner-scoped metadata. Device identity, group grants and login material are never changed.
mod import;
pub(crate) use import::reconcile;

use entity::{device_preference as prefs, peer, user};
use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, DatabaseConnection, DbErr, EntityTrait,
    QueryFilter, QuerySelect, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("invalid preference")]
    Invalid,
    #[error("device not found")]
    NotFound,
    #[error("preference changed")]
    Conflict,
    #[error("import too large")]
    Limit,
    #[error("database unavailable")]
    Db(#[from] DbErr),
}

#[derive(Debug, Default, Clone, Serialize)]
pub(crate) struct Preference {
    pub id: String,
    pub version: i64,
    pub favorite: bool,
    pub alias: String,
    pub note: String,
    pub tags: Vec<String>,
}

impl Preference {
    fn from_row(id: String, row: prefs::Model) -> Result<Self, DbErr> {
        Ok(Self {
            id,
            version: row.version,
            favorite: row.favorite,
            alias: row.alias,
            note: row.note,
            tags: serde_json::from_value(row.tags)
                .map_err(|_| DbErr::Custom("Invalid device preference tags".into()))?,
        })
    }

    fn model(&self, user_id: i32, peer_row_id: i32) -> prefs::ActiveModel {
        prefs::ActiveModel {
            user_id: Set(user_id),
            peer_row_id: Set(peer_row_id),
            alias: Set(self.alias.clone()),
            favorite: Set(self.favorite),
            note: Set(self.note.clone()),
            tags: Set(serde_json::json!(&self.tags)),
            version: Set(self.version),
            updated_at: Set(chrono::Utc::now().naive_utc()),
        }
    }

    fn normalize(&mut self) -> Result<(), Error> {
        if self.alias.chars().count() > 128
            || self.alias.chars().any(char::is_control)
            || self.note.chars().count() > 2048
            || self
                .note
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
            || self.tags.len() > 32
        {
            return Err(Error::Invalid);
        }
        self.alias = self.alias.trim().to_owned();
        self.note = self.note.trim().to_owned();
        let mut tags = Vec::new();
        for tag in &self.tags {
            if tag.trim().is_empty()
                || tag.chars().count() > 48
                || tag.chars().any(char::is_control)
            {
                return Err(Error::Invalid);
            }
            if !tags.iter().any(|entry: &String| entry == tag.trim()) {
                tags.push(tag.trim().to_owned());
            }
        }
        self.tags = tags;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    id: String,
    expected_version: i64,
    favorite: Option<bool>,
    alias: Option<String>,
    note: Option<String>,
    tags: Option<Vec<String>>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.trim() == id && !id.chars().any(char::is_control)
}

async fn target(
    db: &impl ConnectionTrait,
    user_id: i32,
    id: &str,
    writing: bool,
) -> Result<peer::Model, Error> {
    if !valid_id(id) {
        return Err(Error::Invalid);
    }
    let mut q = peer::Entity::find()
        .filter(super::exact_device_id_eq(
            db.get_database_backend(),
            peer::Column::Id,
            id,
        ))
        .limit(2);
    if writing {
        q = q.lock_exclusive();
    }
    let mut rows = q.all(db).await?;
    let row = rows.pop().ok_or(Error::NotFound)?;
    if user_id <= 0
        || !rows.is_empty()
        || row.user_id != user_id
        || row.status != user::STATUS_ENABLE
    {
        return Err(Error::NotFound);
    }
    Ok(row)
}

async fn load(db: &impl ConnectionTrait, owner: i32, p: &peer::Model) -> Result<Preference, DbErr> {
    match prefs::Entity::find_by_id((owner, p.row_id)).one(db).await? {
        Some(row) => Preference::from_row(p.id.clone(), row),
        None => Ok(Preference {
            id: p.id.clone(),
            ..Default::default()
        }),
    }
}

/// Accept only a page of peers selected from the authenticated directory.
/// Group visibility and the global administrator role do not confer ownership.
pub(crate) async fn for_owned_peers(
    db: &DatabaseConnection,
    user_id: i32,
    peers: &[peer::Model],
) -> Result<HashMap<i32, Preference>, DbErr> {
    let mut out = HashMap::new();
    if user_id <= 0 {
        return Ok(out);
    }
    for page in peers.chunks(256) {
        let ids: Vec<_> = page
            .iter()
            .filter(|p| p.user_id == user_id)
            .map(|p| p.row_id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let mut by_row: HashMap<_, _> = prefs::Entity::find()
            .filter(prefs::Column::UserId.eq(user_id))
            .filter(prefs::Column::PeerRowId.is_in(ids))
            .all(db)
            .await?
            .into_iter()
            .map(|row| (row.peer_row_id, row))
            .collect();
        for p in page.iter().filter(|p| p.user_id == user_id) {
            let pref = match by_row.remove(&p.row_id) {
                Some(row) => Preference::from_row(p.id.clone(), row)?,
                None => Preference {
                    id: p.id.clone(),
                    ..Default::default()
                },
            };
            out.insert(p.row_id, pref);
        }
    }
    Ok(out)
}

pub(crate) async fn get(
    db: &DatabaseConnection,
    user_id: i32,
    id: &str,
) -> Result<Preference, Error> {
    let p = target(db, user_id, id, false).await?;
    Ok(load(db, user_id, &p).await?)
}

pub(crate) async fn save(
    db: &DatabaseConnection,
    user_id: i32,
    change: Change,
) -> Result<Preference, Error> {
    if change.expected_version < 0
        || (change.alias.is_none()
            && change.favorite.is_none()
            && change.tags.is_none()
            && change.note.is_none())
    {
        return Err(Error::Invalid);
    }
    let tx = db.begin().await?;
    let p = target(&tx, user_id, &change.id, true).await?;
    let mut pref = load(&tx, user_id, &p).await?;
    if pref.version != change.expected_version {
        return Err(Error::Conflict);
    }
    if let Some(value) = change.alias {
        pref.alias = value;
    }
    if let Some(value) = change.note {
        pref.note = value;
    }
    if let Some(value) = change.tags {
        pref.tags = value;
    }
    if let Some(value) = change.favorite {
        pref.favorite = value;
    }
    pref.normalize()?;
    pref.version = pref.version.checked_add(1).ok_or(Error::Conflict)?;
    if change.expected_version == 0 {
        prefs::Entity::insert(pref.model(user_id, p.row_id))
            .exec(&tx)
            .await
            .map_err(insert_error)?;
    } else {
        let update = prefs::Entity::update_many()
            .filter(prefs::Column::UserId.eq(user_id))
            .filter(prefs::Column::PeerRowId.eq(p.row_id))
            .filter(prefs::Column::Version.eq(change.expected_version))
            .col_expr(prefs::Column::Alias, Expr::value(pref.alias.clone()))
            .col_expr(prefs::Column::Favorite, Expr::value(pref.favorite))
            .col_expr(prefs::Column::Note, Expr::value(pref.note.clone()))
            .col_expr(
                prefs::Column::Tags,
                Expr::value(serde_json::json!(&pref.tags)),
            )
            .col_expr(
                prefs::Column::UpdatedAt,
                Expr::value(chrono::Utc::now().naive_utc()),
            )
            .col_expr(prefs::Column::Version, Expr::value(pref.version))
            .exec(&tx)
            .await?;
        if update.rows_affected != 1 {
            return Err(Error::Conflict);
        }
    }
    tx.commit().await?;
    Ok(pref)
}

fn insert_error(err: DbErr) -> Error {
    if matches!(
        err.sql_err(),
        Some(sea_orm::SqlErr::UniqueConstraintViolation(_))
    ) {
        Error::Conflict
    } else {
        Error::Db(err)
    }
}
