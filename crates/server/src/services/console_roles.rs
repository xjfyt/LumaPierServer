//! Console role assignments and the transaction lock for account authority changes.

use ::entity::{device_group, group, system_setting, user};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr,
    EntityTrait, PaginatorTrait, QueryFilter, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};

use super::now;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConsoleRole {
    #[default]
    Member,
    AuditReader,
    DeviceGroupOperator {
        group_ids: Vec<i32>,
    },
    ScopedAdministrator {
        group_ids: Vec<i32>,
        collection_ids: Vec<i32>,
    },
    Combined {
        audit: bool,
        user_group_ids: Vec<i32>,
        device_group_ids: Vec<i32>,
    },
}

pub(super) const KEY_PREFIX: &str = "console_role:";

fn key(user_id: i32) -> String {
    format!("{KEY_PREFIX}{user_id}")
}

pub(super) async fn setting<T: serde::de::DeserializeOwned>(
    db: &impl ConnectionTrait,
    key: &str,
) -> Result<Option<T>, DbErr> {
    system_setting::Entity::find()
        .filter(system_setting::Column::Key.eq(key))
        .one(db)
        .await?
        .map(|row| serde_json::from_str(&row.value).map_err(|err| DbErr::Custom(err.to_string())))
        .transpose()
}

pub(super) async fn write_setting(
    db: &impl ConnectionTrait,
    key: String,
    value: String,
) -> Result<(), DbErr> {
    let existing = system_setting::Entity::find()
        .filter(system_setting::Column::Key.eq(&key))
        .one(db)
        .await?;
    if let Some(row) = existing {
        let mut setting: system_setting::ActiveModel = row.into();
        setting.value = Set(value);
        setting.updated_at = Set(now());
        setting.update(db).await?;
    } else {
        system_setting::ActiveModel {
            key: Set(key),
            value: Set(value),
            created_at: Set(now()),
            updated_at: Set(now()),
            ..Default::default()
        }
        .insert(db)
        .await?;
    }
    Ok(())
}

/// Acquire the same durable write lock before reading or changing account authority.
pub(crate) async fn authority_transaction(
    db: &DatabaseConnection,
) -> Result<DatabaseTransaction, DbErr> {
    let transaction = db.begin().await?;
    // Use a reserved negative primary key. Existing installations may lack
    // the unique index on the setting key, but always have the primary key.
    system_setting::Entity::insert(system_setting::ActiveModel {
        id: Set(i32::MIN),
        key: Set("console_authority_lock".to_owned()),
        created_at: Set(now()),
        value: Set(String::new()),
        updated_at: Set(now()),
    })
    .on_conflict(
        OnConflict::column(system_setting::Column::Id)
            .update_column(system_setting::Column::UpdatedAt)
            .to_owned(),
    )
    .exec_without_returning(&transaction)
    .await?;
    Ok(transaction)
}

pub(crate) async fn for_user(
    db: &impl ConnectionTrait,
    user_id: i32,
) -> Result<ConsoleRole, DbErr> {
    Ok(setting(db, &key(user_id)).await?.unwrap_or_default())
}

pub(super) async fn clear(db: &impl ConnectionTrait, user_id: i32) -> Result<(), DbErr> {
    system_setting::Entity::delete_many()
        .filter(system_setting::Column::Key.is_in([
            key(user_id),
            super::pro_roles::Kind::Admin.member_key(user_id),
        ]))
        .exec(db)
        .await?;
    Ok(())
}

pub(super) enum RemovedScope {
    DeviceGroup(i32),
    UserGroup(i32),
    Collection(i32),
}

/// Remove a deleted or transferred resource while the authority lock is held.
pub(super) async fn remove_scope(
    db: &DatabaseTransaction,
    scope: RemovedScope,
) -> Result<(), DbErr> {
    super::pro_roles::retire_scope(db, &scope).await?;
    let assignments = system_setting::Entity::find()
        .filter(system_setting::Column::Key.starts_with(KEY_PREFIX))
        .all(db)
        .await?;
    for row in assignments {
        let mut role: ConsoleRole =
            serde_json::from_str(&row.value).map_err(|err| DbErr::Custom(err.to_string()))?;
        let (ids, removed) = match (&mut role, &scope) {
            (ConsoleRole::DeviceGroupOperator { group_ids }, RemovedScope::DeviceGroup(id))
            | (
                ConsoleRole::Combined {
                    device_group_ids: group_ids,
                    ..
                },
                RemovedScope::DeviceGroup(id),
            )
            | (
                ConsoleRole::Combined {
                    user_group_ids: group_ids,
                    ..
                },
                RemovedScope::UserGroup(id),
            )
            | (ConsoleRole::ScopedAdministrator { group_ids, .. }, RemovedScope::UserGroup(id)) => {
                (group_ids, id)
            }
            (
                ConsoleRole::ScopedAdministrator { collection_ids, .. },
                RemovedScope::Collection(id),
            ) => (collection_ids, id),
            _ => continue,
        };
        if ids.contains(removed) {
            ids.retain(|id| id != removed);
            let mut setting: system_setting::ActiveModel = row.into();
            setting.value =
                Set(serde_json::to_string(&role).map_err(|err| DbErr::Custom(err.to_string()))?);
            setting.updated_at = Set(now());
            setting.update(db).await?;
        }
    }
    Ok(())
}

pub(crate) async fn assign(
    db: &DatabaseConnection,
    user_id: i32,
    role: ConsoleRole,
) -> Result<(), DbErr> {
    if matches!(role, ConsoleRole::Combined { .. }) {
        return Err(DbErr::Custom(
            "Assign combined permissions through named roles".into(),
        ));
    }
    let transaction = authority_transaction(db).await?;
    assign_locked(&transaction, user_id, role).await?;
    super::pro_roles::Kind::Admin
        .unlink(&transaction, user_id)
        .await?;
    transaction.commit().await
}

pub(super) async fn assign_locked(
    transaction: &DatabaseTransaction,
    user_id: i32,
    mut role: ConsoleRole,
) -> Result<(), DbErr> {
    let account = user::Entity::find_by_id(user_id)
        .one(transaction)
        .await?
        .ok_or_else(|| DbErr::RecordNotFound("Account not found".to_owned()))?;
    if account.is_admin() && role != ConsoleRole::Member {
        return Err(DbErr::Custom(
            "Restricted roles require a non-admin account".to_owned(),
        ));
    }
    if let Some(group_ids) = match &mut role {
        ConsoleRole::DeviceGroupOperator { group_ids } => Some(group_ids),
        ConsoleRole::Combined {
            device_group_ids, ..
        } if !device_group_ids.is_empty() => Some(device_group_ids),
        _ => None,
    } {
        group_ids.sort_unstable();
        group_ids.dedup();
        if group_ids.is_empty()
            || group_ids.len() > 50
            || group_ids.iter().any(|id| *id <= 0)
            || device_group::Entity::find()
                .filter(device_group::Column::Id.is_in(group_ids.iter().copied()))
                .count(transaction)
                .await?
                != group_ids.len() as u64
        {
            return Err(DbErr::Custom(
                "Select between 1 and 50 existing device groups".to_owned(),
            ));
        }
    }
    let mut no_collections = Vec::new();
    if let Some((group_ids, collection_ids)) = match &mut role {
        ConsoleRole::ScopedAdministrator {
            group_ids,
            collection_ids,
        } => Some((group_ids, collection_ids)),
        ConsoleRole::Combined { user_group_ids, .. } if !user_group_ids.is_empty() => {
            Some((user_group_ids, &mut no_collections))
        }
        _ => None,
    } {
        for ids in [&mut *group_ids, &mut *collection_ids] {
            if ids.len() > 50 || ids.iter().any(|id| *id <= 0) {
                return Err(DbErr::Custom(
                    "Select up to 50 groups and 50 shared collections".into(),
                ));
            }
            ids.sort_unstable();
            ids.dedup();
        }
        if (group_ids.is_empty() && collection_ids.is_empty())
            || group::Entity::find()
                .filter(group::Column::Id.is_in(group_ids.iter().copied()))
                .count(transaction)
                .await?
                != group_ids.len() as u64
            || super::delegated_admin::shared_collections()
                .filter(
                    entity::address_book_collection::Column::Id
                        .is_in(collection_ids.iter().copied()),
                )
                .count(transaction)
                .await?
                != collection_ids.len() as u64
        {
            return Err(DbErr::Custom(
                "Select existing user groups or shared collections".into(),
            ));
        }
    }
    let previous = for_user(transaction, user_id).await?;
    let delegated = |role: &ConsoleRole| {
        matches!(role, ConsoleRole::ScopedAdministrator { .. })
            || matches!(role, ConsoleRole::Combined { user_group_ids, .. } if !user_group_ids.is_empty())
    };
    if previous != role && (delegated(&previous) || delegated(&role)) {
        super::user::revoke_credentials(transaction, user_id).await?;
    }
    if role == ConsoleRole::Member {
        clear(transaction, user_id).await?;
    } else {
        let value = serde_json::to_string(&role).map_err(|err| DbErr::Custom(err.to_string()))?;
        write_setting(transaction, key(user_id), value).await?;
    }
    Ok(())
}
