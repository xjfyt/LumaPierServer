//! Peer service — ports `service/peer.go`.

use sea_orm::*;

use ::entity::{peer, user};

use crate::services::{now, paginate};

pub async fn find_by_id(db: &impl ConnectionTrait, id: &str) -> Result<Option<peer::Model>, DbErr> {
    peer::Entity::find()
        .filter(peer::Column::Id.eq(id))
        .one(db)
        .await
}

pub async fn find_by_uuid(
    db: &DatabaseConnection,
    uuid: &str,
) -> Result<Option<peer::Model>, DbErr> {
    peer::Entity::find()
        .filter(peer::Column::Uuid.eq(uuid))
        .one(db)
        .await
}

pub async fn info_by_row_id(
    db: &DatabaseConnection,
    row_id: i32,
) -> Result<Option<peer::Model>, DbErr> {
    peer::Entity::find_by_id(row_id).one(db).await
}

pub async fn erase_user_id(db: &DatabaseTransaction, user_id: i32) -> Result<(), DbErr> {
    peer::Entity::update_many()
        .col_expr(peer::Column::UserId, sea_orm::sea_query::Expr::value(0))
        .col_expr(peer::Column::UpdatedAt, sea_orm::sea_query::Expr::value(now()))
        .filter(peer::Column::UserId.eq(user_id))
        .exec(db)
        .await?;
    Ok(())
}

pub struct PeerListResult {
    pub as_of: i64,
    pub(crate) inspection: Option<Inspection>,
    pub list: Vec<peer::Model>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

/// Last heartbeat in the same time window as the fleet overview. A disabled
/// machine can still send heartbeats; its authorization is a separate check.
pub(crate) fn is_online(device: &peer::Model, as_of: i64) -> bool {
    device.last_online_time >= as_of - super::overview::ONLINE_WINDOW_SECONDS
}

pub async fn list_by_user_ids(
    db: &DatabaseConnection,
    user_ids: &[i32],
    page: u64,
    page_size: u64,
) -> Result<PeerListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let q = peer::Entity::find().filter(peer::Column::UserId.is_in(user_ids.to_vec()));
    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_asc(peer::Column::RowId)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(PeerListResult {
        as_of: chrono::Utc::now().timestamp(),
        inspection: None,
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
    id_like: Option<String>,
) -> Result<PeerListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let mut q = peer::Entity::find();
    if let Some(id) = id_like.filter(|s| !s.is_empty()) {
        q = q.filter(peer::Column::Id.contains(&id));
    }
    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_asc(peer::Column::RowId)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(PeerListResult {
        as_of: chrono::Utc::now().timestamp(),
        inspection: None,
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

fn existing_groups(ids: &[i32]) -> sea_orm::sea_query::SelectStatement {
    use ::entity::device_group;
    sea_orm::sea_query::Query::select()
        .column(device_group::Column::Id)
        .from(device_group::Entity)
        .and_where(device_group::Column::Id.is_in(ids.iter().copied()))
        .to_owned()
}

pub(crate) async fn detail_in_groups(
    db: &DatabaseConnection,
    row_id: i32,
    ids: &[i32],
) -> Result<Option<peer::Model>, DbErr> {
    peer::Entity::find_by_id(row_id)
        .filter(peer::Column::GroupId.in_subquery(existing_groups(ids)))
        .one(db)
        .await
}

/// Apply an operator's edit with the membership predicate on the database write.
pub(crate) async fn update_in_groups(
    db: &DatabaseConnection,
    actor_id: i32,
    row_id: i32,
    alias: Option<String>,
    destination: Option<i32>,
) -> Result<bool, DbErr> {
    use super::console_roles::{self, ConsoleRole};
    use sea_orm::sea_query::Expr;

    let transaction = console_roles::authority_transaction(db).await?;
    let actor = ::entity::user::Entity::find_by_id(actor_id)
        .one(&transaction)
        .await?;
    if !actor.is_some_and(|actor| actor.is_enabled() && !actor.is_admin()) {
        return Ok(false);
    }
    let group_ids = match console_roles::for_user(&transaction, actor_id).await? {
        ConsoleRole::DeviceGroupOperator { group_ids }
        | ConsoleRole::Combined {
            device_group_ids: group_ids,
            ..
        } if !group_ids.is_empty() => group_ids,
        _ => return Ok(false),
    };
    if let Some(id) = destination {
        if !group_ids.contains(&id)
            || ::entity::device_group::Entity::find_by_id(id)
                .one(&transaction)
                .await?
                .is_none()
        {
            return Ok(false);
        }
    }
    let mut update = peer::Entity::update_many()
        .col_expr(peer::Column::UpdatedAt, Expr::value(now()))
        .filter(peer::Column::RowId.eq(row_id))
        .filter(peer::Column::GroupId.in_subquery(existing_groups(&group_ids)));
    if let Some(alias) = alias {
        update = update.col_expr(peer::Column::Alias, Expr::value(alias));
    }
    if let Some(group_id) = destination {
        update = update.col_expr(peer::Column::GroupId, Expr::value(group_id));
    }
    let changed = update.exec(&transaction).await?.rows_affected > 0;
    transaction.commit().await?;
    Ok(changed)
}

pub async fn create(db: &impl ConnectionTrait, am: peer::ActiveModel) -> Result<peer::Model, DbErr> {
    let mut am = am;
    am.created_at = Set(now());
    am.updated_at = Set(now());
    am.insert(db).await
}

pub async fn update(db: &impl ConnectionTrait, am: peer::ActiveModel) -> Result<(), DbErr> {
    let mut am = am;
    am.updated_at = Set(now());
    am.update(db).await?;
    Ok(())
}

pub(crate) async fn update_assignment(
    db: &DatabaseConnection,
    mut am: peer::ActiveModel,
) -> Result<(), DbErr> {
    if !matches!(am.group_id, Set(_)) && !matches!(am.user_id, Set(_)) {
        return update(db, am).await;
    }
    let tx = super::console_roles::authority_transaction(db).await?;
    if let Set(id) = am.group_id {
        if id < 0 || id > 0 && ::entity::device_group::Entity::find_by_id(id).one(&tx).await?.is_none() {
            return Err(DbErr::RecordNotFound("Device group".into()));
        }
    }
    if let Set(id) = am.user_id {
        if id < 0 || id > 0 && user::Entity::find_by_id(id).one(&tx).await?.is_none() {
            return Err(DbErr::RecordNotFound("User".into()));
        }
    }
    am.updated_at = Set(now());
    am.update(&tx).await?;
    tx.commit().await
}

pub async fn delete(db: &DatabaseConnection, p: &peer::Model) -> Result<(), DbErr> {
    batch_delete(db, &[p.row_id]).await
}

pub async fn batch_delete(db: &DatabaseConnection, ids: &[i32]) -> Result<(), DbErr> {
    use ::entity::{strategy_assignment, strategy_delivery};
    let ids = ids.iter().copied().collect::<std::collections::BTreeSet<_>>();
    if ids.is_empty() || ids.iter().any(|id| *id <= 0) {
        return Err(DbErr::Custom("Select existing devices".into()));
    }
    let tx = super::console_roles::authority_transaction(db).await?;
    let rows = peer::Entity::find()
        .select_only()
        .columns([peer::Column::Id, peer::Column::Uuid])
        .filter(peer::Column::RowId.is_in(ids.iter().copied()))
        .into_tuple::<(String, String)>()
        .all(&tx)
        .await?;
    if rows.len() != ids.len() {
        return Err(DbErr::RecordNotFound("Device".into()));
    }
    let expected = rows.len() as u64;
    let (peer_ids, uuids): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    super::strategy::remove_targets(&tx, strategy_assignment::TARGET_PEER, peer_ids).await?;
    strategy_delivery::Entity::delete_many()
        .filter(strategy_delivery::Column::PeerRowId.is_in(ids.iter().copied()))
        .exec(&tx)
        .await?;
    super::user::flush_tokens_by_uuids(&tx, uuids.into_iter().filter(|v| !v.is_empty())).await?;
    let result = peer::Entity::delete_many()
        .filter(peer::Column::RowId.is_in(ids))
        .exec(&tx)
        .await?;
    if result.rows_affected != expected {
        return Err(DbErr::RecordNotFound("Device".into()));
    }
    tx.commit().await
}

/// Filters for the admin/my peer list (≈ `admin.PeerQuery`).
#[derive(Default)]
pub struct PeerFilters {
    pub user_id: Option<i32>,
    pub time_ago: i64,
    pub id: Option<String>,
    pub exact_id: bool,
    pub hostname: Option<String>,
    pub username: Option<String>,
    pub ip: Option<String>,
    pub alias: Option<String>,
}

pub async fn list_filtered(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
    f: PeerFilters,
) -> Result<PeerListResult, DbErr> {
    list_filtered_in_groups(db, page, page_size, f, None).await
}

pub(crate) enum DirectoryScope<'a> {
    DeviceGroups(&'a [i32]),
    Accessible(&'a user::Model),
}

pub(crate) async fn accessible_devices(
    db: &DatabaseConnection,
    caller: &user::Model,
) -> Result<Condition, DbErr> {
    let scope = super::connection_rules::directory(db, caller).await?;
    let mut visible = Condition::any().add(peer::Column::UserId.eq(caller.id));
    let enabled_owners = user::Entity::find()
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::Status.eq(user::STATUS_ENABLE));
    if !scope.user_groups.is_empty() {
        let owners = enabled_owners.clone()
            .filter(user::Column::GroupId.is_in(scope.user_groups))
            .into_query();
        visible = visible.add(peer::Column::UserId.in_subquery(owners));
    }
    if !scope.device_groups.is_empty() {
        visible = visible.add(
            Condition::all()
                .add(peer::Column::GroupId.is_in(scope.device_groups))
                .add(Condition::any()
                    .add(peer::Column::UserId.eq(0))
                    .add(peer::Column::UserId.in_subquery(enabled_owners.into_query()))),
        );
    }
    // The signal server also rejects empty or overlong IDs before evaluating grants.
    let valid_id = match db.get_database_backend() {
        DbBackend::Sqlite => "length(CAST(id AS BLOB)) BETWEEN 1 AND 128",
        _ => "OCTET_LENGTH(id) BETWEEN 1 AND 128",
    };
    Ok(Condition::all()
        .add(peer::Column::Status.eq(user::STATUS_ENABLE))
        .add(sea_orm::sea_query::Expr::cust(valid_id))
        .add(visible))
}

/// Keep the overview totals and their device-list drilldowns on the same predicates.
#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Inspection {
    Offline,
    Unreported,
    Stale,
    Disabled,
    Ungrouped,
}

impl Inspection {
    pub(crate) fn condition(self, as_of: i64) -> Condition {
        let inactive = |seconds: i64| {
            Condition::all()
                .add(peer::Column::LastOnlineTime.gt(0))
                .add(peer::Column::LastOnlineTime.lt(as_of - seconds))
        };
        match self {
            Self::Offline => inactive(super::overview::ONLINE_WINDOW_SECONDS),
            Self::Unreported => Condition::all().add(peer::Column::LastOnlineTime.lte(0)),
            Self::Stale => inactive(7 * 86_400),
            Self::Disabled => Condition::all().add(peer::Column::Status.eq(user::STATUS_DISABLED)),
            Self::Ungrouped => Condition::all().add(peer::Column::GroupId.eq(0)),
        }
    }
}

pub(crate) struct DirectoryFilter<'a> {
    pub row_ids: Option<Vec<i32>>,
    pub inspection: Option<Inspection>,
    pub scope: Option<DirectoryScope<'a>>,
    // An administrative filter must not enable private alias search.
    pub owner_id: Option<i32>,
    pub group_id: Option<i32>,
    pub online: Option<bool>,
    pub version: Option<String>,
    pub os: Option<String>,
    pub sort: peer::Column,
    pub order: Order,
}

fn personal_alias_matches(backend: DbBackend, user_id: i32, text: &str) -> Condition {
    use ::entity::device_preference::{Column as Preference, Entity as Preferences};
    let preferences = Preferences::find()
        .select_only()
        .column(Preference::PeerRowId)
        .filter(Preference::UserId.eq(user_id))
        .filter(Preference::Version.gt(0));
    let matching = preferences
        .clone()
        .filter(Preference::Alias.contains(text))
        .into_query();
    Condition::any()
        .add(peer::Column::RowId.in_subquery(matching))
        .add(
            Condition::all()
                .add(peer::Column::RowId.not_in_subquery(preferences.into_query()))
                .add(legacy_alias_matches(backend, user_id, text)),
        )
}

// Only for accounts that have yet to migrate. An explicitly cleared personal
// alias must not bring back either the old display value or its search result.
fn legacy_alias_matches(backend: DbBackend, user_id: i32, text: &str) -> sea_query::SimpleExpr {
    use ::entity::address_book::{Column as Book, Entity as Books};
    use sea_query::{Alias, Expr, Func, OverStatement, Query, WindowStatement};

    // Pick the same alias as aliases_by_user_and_ids, ranking the user's books once per query.
    let window = WindowStatement::new()
        .add_partition_by(super::exact_device_id(backend, Book::Id).into())
        .order_by(Book::UpdatedAt, Order::Desc)
        .order_by(Book::RowId, Order::Desc)
        .take();
    let ranked = Query::select()
        .columns([Book::Id, Book::Alias])
        .expr_window_as(Expr::cust("ROW_NUMBER()"), window, "position")
        .from(Books)
        .and_where(Book::UserId.eq(user_id))
        .and_where(Book::Id.ne(""))
        .and_where(Expr::expr(Func::cust(Alias::new("TRIM")).arg(Expr::col(Book::Alias))).ne(""))
        .to_owned();
    let matches = Query::select()
        .expr(super::exact_device_id(backend, Book::Id))
        .from_subquery(ranked, Alias::new("book_aliases"))
        .and_where(Expr::col(Alias::new("position")).eq(1))
        .and_where(Expr::col(Book::Alias).like(format!("%{text}%")))
        .to_owned();
    super::exact_device_id(backend, (peer::Entity, peer::Column::Id)).in_subquery(matches)
}

pub(crate) async fn list_filtered_in_groups(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
    f: PeerFilters,
    directory: Option<DirectoryFilter<'_>>,
) -> Result<PeerListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let mut q = peer::Entity::find();
    let as_of = chrono::Utc::now().timestamp();
    let (sort, order, inspection) = if let Some(filters) = directory {
        if let Some(ids) = filters.row_ids {
            q = q.filter(peer::Column::RowId.is_in(ids));
        }
        if let Some(scope) = filters.scope {
            q = q.filter(match scope {
                DirectoryScope::DeviceGroups(ids) => Condition::all()
                    .add(peer::Column::GroupId.in_subquery(existing_groups(ids))),
                DirectoryScope::Accessible(caller) => accessible_devices(db, caller).await?,
            });
        }
        if let Some(id) = filters.owner_id {
            q = q.filter(peer::Column::UserId.eq(id));
        }
        if let Some(id) = filters.group_id {
            q = q.filter(peer::Column::GroupId.eq(id));
        }
        if let Some(online) = filters.online {
            let cutoff = as_of - super::overview::ONLINE_WINDOW_SECONDS;
            q = q.filter(if online {
                peer::Column::LastOnlineTime.gte(cutoff)
            } else {
                peer::Column::LastOnlineTime.lt(cutoff)
            });
        }
        if let Some(version) = filters.version.filter(|v| !v.is_empty()) {
            q = q.filter(peer::Column::Version.contains(version));
        }
        if let Some(os) = filters.os.filter(|v| !v.is_empty()) {
            q = q.filter(peer::Column::Os.contains(os));
        }
        (filters.sort, filters.order, filters.inspection)
    } else {
        (peer::Column::RowId, Order::Asc, None)
    };
    if let Some(filter) = inspection {
        q = q.filter(filter.condition(as_of));
    }
    if let Some(uid) = f.user_id {
        q = q.filter(peer::Column::UserId.eq(uid));
    }
    if f.time_ago > 0 {
        let lt = as_of - f.time_ago;
        q = q.filter(peer::Column::LastOnlineTime.lt(lt));
    } else if f.time_ago < 0 {
        let gt = as_of + f.time_ago;
        q = q.filter(peer::Column::LastOnlineTime.gt(gt));
    }
    if let Some(v) = f.id.filter(|s| !s.is_empty()) {
        q = if f.exact_id {
            q.filter(super::exact_device_id_eq(
                db.get_database_backend(),
                peer::Column::Id,
                &v,
            ))
        } else {
            q.filter(peer::Column::Id.contains(&v))
        };
    }
    if let Some(v) = f.hostname.filter(|s| !s.is_empty()) {
        q = q.filter(peer::Column::Hostname.contains(&v));
    }
    if let Some(v) = f.username.filter(|s| !s.is_empty()) {
        q = q.filter(peer::Column::Username.contains(&v));
    }
    if let Some(v) = f.ip.filter(|s| !s.is_empty()) {
        q = q.filter(peer::Column::LastOnlineIp.contains(&v));
    }
    if let Some(v) = f.alias.filter(|s| !s.is_empty()) {
        let mut aliases = Condition::any().add(peer::Column::Alias.contains(&v));
        if let Some(user_id) = f.user_id {
            aliases = aliases.add(personal_alias_matches(db.get_database_backend(), user_id, &v));
        }
        q = q.filter(aliases);
    }
    let total = q.clone().count(db).await? as i64;
    q = q.order_by(sort, order);
    if !matches!(sort, peer::Column::RowId) {
        q = q.order_by_asc(peer::Column::RowId);
    }
    let list = q
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(PeerListResult {
        as_of,
        inspection,
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

/// Only full administrators receive account names for a page of devices.
pub(crate) async fn owner_names(
    db: &DatabaseConnection,
    page: &[peer::Model],
) -> Result<std::collections::HashMap<i32, String>, DbErr> {
    let ids: Vec<_> = page
        .iter()
        .map(|p| p.user_id)
        .filter(|id| *id > 0)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut rows = std::collections::HashMap::with_capacity(ids.len());
    for batch in ids.chunks(500) {
        let names = user::Entity::find()
            .select_only()
            .columns([user::Column::Id, user::Column::Username])
            .filter(user::Column::Id.is_in(batch.iter().copied()))
            .into_tuple::<(i32, String)>()
            .all(db)
            .await?;
        rows.extend(names);
    }
    Ok(rows)
}

/// Fetch peers by row ids (used by batch-create-from-peers).
pub async fn list_by_row_ids(
    db: &DatabaseConnection,
    row_ids: &[i32],
) -> Result<Vec<peer::Model>, DbErr> {
    if row_ids.is_empty() {
        return Ok(vec![]);
    }
    peer::Entity::find()
        .filter(peer::Column::RowId.is_in(row_ids.to_vec()))
        .all(db)
        .await
}

/// Public "simple data" for given ids — only id + version (≈ `SimpleData`).
pub async fn simple_data(
    db: &DatabaseConnection,
    ids: &[String],
) -> Result<Vec<serde_json::Value>, DbErr> {
    let peers = peer::Entity::find()
        .select_only()
        .column(peer::Column::Id)
        .column(peer::Column::Version)
        .filter(peer::Column::Id.is_in(ids.iter().cloned()))
        .into_tuple::<(String, String)>()
        .all(db)
        .await?;
    Ok(peers
        .into_iter()
        .map(|(id, version)| serde_json::json!({ "id": id, "version": version }))
        .collect())
}
