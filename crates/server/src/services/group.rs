//! Group + DeviceGroup service — ports `service/group.go`.

use sea_orm::*;

use ::entity::{device_group, group, peer, strategy_assignment, user};

use crate::services::{now, paginate};
use super::connection_rules::{DEVICE_GROUP, USER_GROUP};

// --- Group ---

pub async fn info_by_id(db: &DatabaseConnection, id: i32) -> Result<Option<group::Model>, DbErr> {
    group::Entity::find_by_id(id).one(db).await
}

pub(crate) async fn names(
    db: &DatabaseConnection,
    ids: impl Iterator<Item = i32>,
) -> Result<std::collections::HashMap<i32, String>, DbErr> {
    let ids: std::collections::BTreeSet<_> = ids.filter(|id| *id > 0).collect();
    if ids.is_empty() {
        return Ok(Default::default());
    }
    group::Entity::find()
        .select_only()
        .columns([group::Column::Id, group::Column::Name])
        .filter(group::Column::Id.is_in(ids))
        .into_tuple::<(i32, String)>()
        .all(db)
        .await
        .map(|rows| rows.into_iter().collect())
}

pub struct GroupListResult {
    pub list: Vec<group::Model>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
) -> Result<GroupListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let q = group::Entity::find();
    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_asc(group::Column::Id)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(GroupListResult {
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

pub async fn create(
    db: &impl ConnectionTrait,
    name: &str,
    group_type: i32,
) -> Result<group::Model, DbErr> {
    let am = group::ActiveModel {
        name: Set(name.to_string()),
        r#type: Set(group_type),
        created_at: Set(now()),
        updated_at: Set(now()),
        ..Default::default()
    };
    am.insert(db).await
}

pub(super) async fn validate_name(
    tx: &DatabaseTransaction,
    kind: i32,
    id: i32,
    name: &str,
) -> Result<(), DbErr> {
    if name.is_empty() || name.chars().count() > 255 {
        return Err(DbErr::Custom("Specify a group name of 1 to 255 characters".into()));
    }
    if kind == USER_GROUP {
        if group::Entity::find()
            .filter(group::Column::Name.eq(name))
            .filter(group::Column::Id.ne(id))
            .one(tx)
            .await?
            .is_some()
        {
            return Err(DbErr::Custom("User group name already exists".into()));
        }
    } else if device_group::Entity::find()
        .filter(device_group::Column::Name.eq(name))
        .filter(device_group::Column::Id.ne(id))
        .one(tx)
        .await?
        .is_some()
    {
        return Err(DbErr::Custom("Device group name already exists".into()));
    }
    Ok(())
}

pub(crate) async fn create_managed(
    db: &DatabaseConnection,
    name: &str,
    group_type: i32,
) -> Result<(), DbErr> {
    let tx = super::console_roles::authority_transaction(db).await?;
    let name = name.trim();
    validate_name(&tx, USER_GROUP, 0, name).await?;
    create(&tx, name, group_type).await?;
    tx.commit().await
}

pub async fn update(db: &DatabaseConnection, id: i32, name: String, t: i32) -> Result<(), DbErr> {
    let tx = super::console_roles::authority_transaction(db).await?;
    let name = name.trim();
    validate_name(&tx, USER_GROUP, id, name).await?;
    let mut am = group::ActiveModel {
        id: Set(id),
        name: Set(name.to_owned()),
        updated_at: Set(now()),
        ..Default::default()
    };
    if t != 0 {
        am.r#type = Set(t);
    }
    am.update(&tx).await?;
    tx.commit().await
}

pub async fn delete(db: &DatabaseConnection, id: i32) -> Result<(), DbErr> {
    use super::address_book::{self, ShareRecipient};

    let transaction = super::console_roles::authority_transaction(db).await?;
    let affected = address_book::remove_recipient_rules(
        &transaction,
        ShareRecipient::Group(id),
    )
    .await?;
    if id <= 0 || group::Entity::delete_by_id(id).exec(&transaction).await?.rows_affected != 1 {
        return Err(DbErr::RecordNotFound("User group".into()));
    }
    user::Entity::update_many()
        .col_expr(user::Column::GroupId, 0.into())
        .col_expr(user::Column::UpdatedAt, sea_orm::sea_query::Expr::value(now()))
        .filter(user::Column::GroupId.eq(id))
        .exec(&transaction)
        .await?;
    super::pro_groups::clear_note(&transaction, id).await?;
    super::connection_rules::remove(&transaction, super::connection_rules::USER_GROUP, id).await?;
    for collection_id in affected {
        address_book::clear_unshared_delegation(&transaction, collection_id).await?;
    }
    super::console_roles::remove_scope(
        &transaction,
        super::console_roles::RemovedScope::UserGroup(id),
    )
    .await?;
    transaction.commit().await
}

// --- DeviceGroup ---

pub async fn device_group_list_all(
    db: &DatabaseConnection,
) -> Result<Vec<device_group::Model>, DbErr> {
    device_group::Entity::find().all(db).await
}

pub async fn device_group_info_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> Result<Option<device_group::Model>, DbErr> {
    device_group::Entity::find_by_id(id).one(db).await
}

pub async fn device_group_info_by_name(
    db: &impl ConnectionTrait,
    name: &str,
) -> Result<Option<device_group::Model>, DbErr> {
    device_group::Entity::find()
        .filter(device_group::Column::Name.eq(name))
        .one(db)
        .await
}

pub struct DeviceGroupListResult {
    pub list: Vec<device_group::Model>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

pub async fn device_group_list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
) -> Result<DeviceGroupListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let q = device_group::Entity::find();
    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_asc(device_group::Column::Id)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(DeviceGroupListResult {
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

pub async fn device_group_create(
    db: &DatabaseConnection,
    name: &str,
) -> Result<device_group::Model, DbErr> {
    device_group_create_with_note(db, name, String::new()).await
}

pub(crate) async fn device_group_create_with_note(
    db: &DatabaseConnection,
    name: &str,
    note: String,
) -> Result<device_group::Model, DbErr> {
    let tx = super::console_roles::authority_transaction(db).await?;
    let name = name.trim();
    validate_name(&tx, DEVICE_GROUP, 0, name).await?;
    let am = device_group::ActiveModel {
        name: Set(name.to_string()),
        note: Set(note),
        created_at: Set(now()),
        updated_at: Set(now()),
        ..Default::default()
    };
    let row = am.insert(&tx).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn device_group_update(
    db: &DatabaseConnection,
    id: i32,
    name: String,
) -> Result<(), DbErr> {
    let tx = super::console_roles::authority_transaction(db).await?;
    let name = name.trim();
    validate_name(&tx, DEVICE_GROUP, id, name).await?;
    let am = device_group::ActiveModel {
        id: Set(id),
        name: Set(name.to_owned()),
        updated_at: Set(now()),
        ..Default::default()
    };
    am.update(&tx).await?;
    tx.commit().await
}

pub async fn device_group_delete(db: &DatabaseConnection, id: i32) -> Result<(), DbErr> {
    let transaction = super::console_roles::authority_transaction(db).await?;
    if id <= 0 || device_group::Entity::delete_by_id(id).exec(&transaction).await?.rows_affected != 1 {
        return Err(DbErr::RecordNotFound("Device group".into()));
    }
    super::strategy::remove_targets(
        &transaction,
        strategy_assignment::TARGET_DEVICE_GROUP,
        [id.to_string()],
    )
    .await?;
    peer::Entity::update_many()
        .col_expr(peer::Column::GroupId, 0.into())
        .col_expr(peer::Column::UpdatedAt, sea_orm::sea_query::Expr::value(now()))
        .filter(peer::Column::GroupId.eq(id))
        .exec(&transaction)
        .await?;
    super::connection_rules::remove(&transaction, super::connection_rules::DEVICE_GROUP, id).await?;
    super::console_roles::remove_scope(
        &transaction,
        super::console_roles::RemovedScope::DeviceGroup(id),
    )
    .await?;
    transaction.commit().await
}
