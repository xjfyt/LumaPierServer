//! Keep script group edits, notes, and directional grants in one transaction.

use entity::{device_group, group, peer, system_setting, user};
use sea_orm::{
    sea_query::Expr,
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr,
    EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use super::{
    connection_rules::{self, Rule, Rules, USER_GROUP},
    console_roles, now, paginate,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    name: Option<String>,
    note: Option<String>,
    allowed_incomings: Option<Vec<Rule>>,
    allowed_outgoings: Option<Vec<Rule>>,
}

#[derive(Serialize)]
pub(crate) struct Group {
    guid: String,
    name: String,
    note: String,
    #[serde(flatten)]
    rules: Option<Rules>,
}

fn note_key(id: i32) -> String {
    format!("user-group-note:{id}")
}

pub(super) async fn clear_note(tx: &DatabaseTransaction, id: i32) -> Result<(), DbErr> {
    system_setting::Entity::delete_many()
        .filter(system_setting::Column::Key.eq(note_key(id)))
        .exec(tx)
        .await?;
    Ok(())
}

pub(crate) async fn list(
    db: &DatabaseConnection,
    kind: i32,
    scope: Option<&super::pro_roles::Scope>,
    page: u64,
    size: u64,
    name: Option<String>,
) -> Result<(i64, Vec<Group>), DbErr> {
    let (page, size) = paginate(page, size);
    let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let offset = (page - 1) * size;
    let mut rows = Vec::new();
    let total;
    if kind == USER_GROUP {
        let mut query = group::Entity::find();
        if let Some(scope) = scope.filter(|scope| !scope.global) {
            query = query.filter(group::Column::Id.is_in(scope.groups.iter().copied()));
        }
        if let Some(name) = name {
            query = query.filter(if name.contains('%') {
                group::Column::Name.like(name)
            } else {
                group::Column::Name.eq(name)
            });
        }
        total = query.clone().count(db).await?;
        for row in query
            .order_by_desc(group::Column::Id)
            .offset(offset)
            .limit(size)
            .all(db)
            .await?
        {
            rows.push(Group {
                guid: row.id.to_string(),
                name: row.name,
                note: console_roles::setting(db, &note_key(row.id))
                    .await?
                    .unwrap_or_default(),
                rules: if scope.is_none() {
                    Some(connection_rules::list(db, kind, row.id).await?)
                } else {
                    None
                },
            });
        }
    } else {
        let mut query = device_group::Entity::find();
        if let Some(scope) = scope.filter(|scope| !scope.global) {
            query = query.filter(device_group::Column::Id.is_in(scope.groups.iter().copied()));
        }
        if let Some(name) = name {
            query = query.filter(if name.contains('%') {
                device_group::Column::Name.like(name)
            } else {
                device_group::Column::Name.eq(name)
            });
        }
        total = query.clone().count(db).await?;
        for row in query
            .order_by_desc(device_group::Column::Id)
            .offset(offset)
            .limit(size)
            .all(db)
            .await?
        {
            rows.push(Group {
                guid: row.id.to_string(),
                name: row.name,
                note: row.note,
                rules: if scope.is_none() {
                    Some(connection_rules::list(db, kind, row.id).await?)
                } else {
                    None
                },
            });
        }
    }
    Ok((total as i64, rows))
}

fn id(guid: &str) -> Result<i32, DbErr> {
    guid.parse::<i32>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| DbErr::Custom("Invalid GUID".into()))
}

async fn transaction(db: &DatabaseConnection, actor: i32) -> Result<DatabaseTransaction, DbErr> {
    let tx = console_roles::authority_transaction(db).await?;
    if !user::Entity::find_by_id(actor)
        .one(&tx)
        .await?
        .is_some_and(|u| u.is_admin() && u.is_enabled() && !u.must_change_password)
    {
        return Err(DbErr::Custom("Administrator access required".into()));
    }
    Ok(tx)
}

pub(crate) async fn save(
    db: &DatabaseConnection,
    actor: i32,
    kind: i32,
    guid: Option<&str>,
    form: Change,
) -> Result<(i32, String), DbErr> {
    let current = guid.map(id).transpose()?;
    let tx = transaction(db, actor).await?;
    if form.name.is_none()
        && form.note.is_none()
        && form.allowed_incomings.is_none()
        && form.allowed_outgoings.is_none()
    {
        return Err(DbErr::Custom("Specify at least one group property".into()));
    }
    let name = form.name.as_deref().map(str::trim);
    if current.is_none() && name.is_none()
        || name.is_some_and(|n| n.is_empty() || n.chars().count() > 255)
        || form
            .note
            .as_deref()
            .is_some_and(|s| s.chars().count() > 255)
    {
        return Err(DbErr::Custom(
            "Specify a nonempty group name and limit each field to 255 characters".into(),
        ));
    }
    let (id, name) = if kind == USER_GROUP {
        let mut model: group::ActiveModel = if let Some(id) = current {
            group::Entity::find_by_id(id)
                .one(&tx)
                .await?
                .ok_or_else(|| DbErr::Custom("User group not found".into()))?
                .into()
        } else {
            group::ActiveModel {
                r#type: Set(group::TYPE_DEFAULT),
                created_at: Set(now()),
                ..Default::default()
            }
        };
        if let Some(name) = name {
            super::group::validate_name(&tx, kind, current.unwrap_or_default(), name).await?;
            model.name = Set(name.into());
        }
        model.updated_at = Set(now());
        let row = if current.is_some() {
            model.update(&tx).await?
        } else {
            model.insert(&tx).await?
        };
        if let Some(note) = form.note {
            if note.is_empty() {
                clear_note(&tx, row.id).await?;
            } else {
                let value =
                    serde_json::to_string(&note).map_err(|e| DbErr::Custom(e.to_string()))?;
                console_roles::write_setting(&tx, note_key(row.id), value).await?;
            }
        }
        (row.id, row.name)
    } else {
        let mut model: device_group::ActiveModel = if let Some(id) = current {
            device_group::Entity::find_by_id(id)
                .one(&tx)
                .await?
                .ok_or_else(|| DbErr::Custom("Device group not found".into()))?
                .into()
        } else {
            device_group::ActiveModel {
                created_at: Set(now()),
                ..Default::default()
            }
        };
        if let Some(name) = name {
            super::group::validate_name(&tx, kind, current.unwrap_or_default(), name).await?;
            model.name = Set(name.into());
        }
        if let Some(note) = form.note {
            model.note = Set(note);
        }
        model.updated_at = Set(now());
        let row = if current.is_some() {
            model.update(&tx).await?
        } else {
            model.insert(&tx).await?
        };
        (row.id, row.name)
    };
    connection_rules::replace(
        &tx,
        kind,
        id,
        form.allowed_incomings,
        form.allowed_outgoings,
    )
    .await?;
    tx.commit().await?;
    Ok((id, name))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BatchMove {
    group_id: i32,
    members: Vec<Member>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    id: i32,
    group_id: i32,
}

pub(crate) async fn movable_users(
    db: &DatabaseConnection,
    page: &[user::Model],
) -> Result<HashSet<i32>, DbErr> {
    if page.is_empty() {
        return Ok(HashSet::new());
    }
    let ids = super::delegated_admin::ordinary_users(db.get_database_backend())
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::Id.is_in(page.iter().map(|row| row.id)))
        .into_tuple::<i32>()
        .all(db)
        .await?;
    Ok(ids.into_iter().collect())
}

pub(crate) async fn batch_move(
    db: &DatabaseConnection,
    actor: i32,
    kind: i32,
    BatchMove {
        group_id,
        mut members,
    }: BatchMove,
) -> Result<u64, DbErr> {
    use peer::Column as Device;
    use user::Column as Account;

    if group_id < 0
        || !(1..=100).contains(&members.len())
        || members.iter().any(|m| m.id <= 0 || m.group_id < 0)
    {
        return Err(DbErr::Custom("GroupMoveInvalid".into()));
    }
    members.sort_unstable_by_key(|m| m.id);
    if members.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err(DbErr::Custom("GroupMoveInvalid".into()));
    }
    let tx = transaction(db, actor).await?;
    let groups: HashSet<_> = members
        .iter()
        .map(|m| m.group_id)
        .chain([group_id])
        .filter(|id| *id > 0)
        .collect();
    if !groups.is_empty() {
        let valid = if kind == USER_GROUP {
            group::Entity::find()
                .filter(group::Column::Id.is_in(groups.iter().copied()))
                .count(&tx)
                .await?
        } else {
            device_group::Entity::find()
                .filter(device_group::Column::Id.is_in(groups.iter().copied()))
                .count(&tx)
                .await?
        };
        if valid != groups.len() as u64 {
            return Err(DbErr::Custom("GroupMoveMissing".into()));
        }
    }
    let ids = members.iter().map(|m| m.id);
    let current = if kind == USER_GROUP {
        super::delegated_admin::ordinary_users(tx.get_database_backend())
            .select_only()
            .columns([Account::Id, Account::GroupId])
            .filter(Account::Id.is_in(ids))
            .order_by_asc(Account::Id)
            .lock_exclusive()
            .into_tuple::<(i32, i32)>()
            .all(&tx)
            .await?
    } else {
        peer::Entity::find()
            .select_only()
            .columns([Device::RowId, Device::GroupId])
            .filter(Device::RowId.is_in(ids))
            .order_by_asc(Device::RowId)
            .lock_exclusive()
            .into_tuple::<(i32, i32)>()
            .all(&tx)
            .await?
    };
    if !current
        .into_iter()
        .eq(members.iter().map(|m| (m.id, m.group_id)))
    {
        return Err(DbErr::Custom("GroupMoveChanged".into()));
    }
    members.retain(|m| m.group_id != group_id);
    let count = members.len() as u64;
    if count != 0 {
        let ids = members.iter().map(|m| m.id);
        let result = if kind == USER_GROUP {
            user::Entity::update_many()
                .col_expr(Account::GroupId, Expr::value(group_id))
                .col_expr(Account::UpdatedAt, Expr::value(now()))
                .filter(Account::Id.is_in(ids))
                .exec(&tx)
                .await?
        } else {
            peer::Entity::update_many()
                .col_expr(Device::GroupId, Expr::value(group_id))
                .col_expr(Device::UpdatedAt, Expr::value(now()))
                .filter(Device::RowId.is_in(ids))
                .exec(&tx)
                .await?
        };
        if result.rows_affected != count {
            return Err(DbErr::Custom("GroupMoveChanged".into()));
        }
    }
    tx.commit().await?;
    Ok(count)
}

pub(crate) async fn assign_users(
    db: &DatabaseConnection,
    actor: i32,
    guid: &str,
    users: Vec<String>,
) -> Result<(), DbErr> {
    let group_id = id(guid)?;
    let tx = transaction(db, actor).await?;
    if users.is_empty()
        || group::Entity::find_by_id(group_id)
            .one(&tx)
            .await?
            .is_none()
    {
        return Err(DbErr::Custom(
            "Select a user group and existing users".into(),
        ));
    }
    for guid in users {
        let user = user::Entity::find_by_id(id(&guid)?)
            .one(&tx)
            .await?
            .ok_or_else(|| DbErr::Custom("User not found".into()))?;
        let mut model: user::ActiveModel = user.into();
        model.group_id = Set(group_id);
        model.updated_at = Set(now());
        model.update(&tx).await?;
    }
    tx.commit().await
}

pub(crate) async fn assign_devices(
    db: &DatabaseConnection,
    actor: &user::Model,
    token: &str,
    guid: &str,
    devices: Vec<String>,
    assign: bool,
) -> Result<(), DbErr> {
    let group_id = id(guid)?;
    let (tx, scope) = if actor.is_admin() {
        (transaction(db, actor.id).await?, None)
    } else {
        let (tx, scope) =
            super::pro_roles::write_scope(db, actor.id, token, super::pro_roles::DEVICE_MOVE)
                .await?;
        if !scope.global && !scope.groups.contains(&group_id) {
            return Err(DbErr::Custom("Permission denied".into()));
        }
        (tx, Some(scope))
    };
    if devices.is_empty()
        || device_group::Entity::find_by_id(group_id)
            .one(&tx)
            .await?
            .is_none()
    {
        return Err(DbErr::Custom(
            "Select a device group and existing devices".into(),
        ));
    }
    for device in devices {
        let mut query = peer::Entity::find().filter(super::exact_device_id_eq(
            tx.get_database_backend(),
            peer::Column::Id,
            &device,
        ));
        if !assign {
            query = query.filter(peer::Column::GroupId.eq(group_id));
        }
        if let Some(scope) = &scope {
            query = query.filter(scope.device_filter());
        }
        let peer = query
            .lock_exclusive()
            .one(&tx)
            .await?
            .ok_or_else(|| DbErr::Custom("Device not found in the requested scope".into()))?;
        let destination = if assign { group_id } else { 0 };
        if scope
            .as_ref()
            .is_some_and(|scope| !scope.can_move_to(destination, peer.user_id))
        {
            return Err(DbErr::Custom("Permission denied".into()));
        }
        let mut model: peer::ActiveModel = peer.into();
        model.group_id = Set(destination);
        model.updated_at = Set(now());
        model.update(&tx).await?;
    }
    tx.commit().await
}
