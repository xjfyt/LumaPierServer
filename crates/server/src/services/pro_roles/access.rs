//! Merge only grants for the same permission and resource. A Console operation
//! that edits several fields requires its complete permission set on that group.

use std::collections::{BTreeMap, BTreeSet};

use entity::{device_group, peer, system_setting, user, user_token};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, DbErr, EntityTrait, QueryFilter, QuerySelect, Set,
};

use super::{
    ConsoleRole, Kind, Policy, Role, AUDIT_VIEW, DEVICE_EDIT, DEVICE_GROUP, DEVICE_MOVE,
    DEVICE_STATUS, USER_GROUP, USER_GROUP_VIEW, USER_STATUS, USER_VIEW,
};
use crate::services::{self, console_roles, delegated_admin};

#[derive(Default)]
pub(crate) struct Scope {
    pub global: bool,
    pub owner: Option<i32>,
    pub groups: BTreeSet<i32>,
    unassigned: bool,
}

impl Scope {
    pub(in crate::services) fn can_move_to(&self, group_id: i32, owner_id: i32) -> bool {
        self.global
            || self.groups.contains(&group_id)
            || self.unassigned && group_id == 0 && owner_id == 0
    }

    pub(crate) fn device_filter(&self) -> Condition {
        if self.global {
            return Condition::all();
        }
        let mut selection =
            Condition::any().add(peer::Column::GroupId.is_in(self.groups.iter().copied()));
        if let Some(id) = self.owner {
            selection = selection.add(peer::Column::UserId.eq(id));
        }
        if self.unassigned {
            selection = selection.add(
                Condition::all()
                    .add(peer::Column::GroupId.eq(0))
                    .add(peer::Column::UserId.eq(0)),
            );
        }
        selection
    }
}

#[derive(Default)]
pub(super) struct Grants(BTreeMap<u16, Scope>);

impl Grants {
    fn include(&mut self, user_id: i32, policy: &Policy) -> Result<(), DbErr> {
        policy
            .validate()
            .map_err(|_| DbErr::Custom("Invalid admin policy".into()))?;
        let Policy::Admin {
            role_type,
            permissions,
            user_groups,
            device_groups,
            unassigned,
        } = policy
        else {
            return Err(DbErr::Custom("Missing admin policy".into()));
        };
        for &permission in permissions {
            let scope = self.0.entry(permission).or_default();
            match *role_type {
                1 => scope.global = true,
                2 => scope.owner = Some(user_id),
                3 if matches!(permission, USER_VIEW | USER_STATUS | USER_GROUP_VIEW) => {
                    scope.groups.extend(user_groups);
                }
                3 => {
                    scope.groups.extend(device_groups);
                    scope.unassigned |= *unassigned;
                }
                _ => return Err(DbErr::Custom("Invalid admin role type".into())),
            }
        }
        Ok(())
    }

    fn complete_groups(&self, permissions: &[u16]) -> Vec<i32> {
        let ids: BTreeSet<i32> = permissions
            .iter()
            .filter_map(|p| self.0.get(p))
            .flat_map(|scope| scope.groups.iter().copied())
            .collect();
        ids.into_iter()
            .filter(|id| {
                permissions.iter().all(|p| {
                    self.0
                        .get(p)
                        .is_some_and(|scope| scope.global || scope.groups.contains(id))
                })
            })
            .collect()
    }

    pub(super) fn console_role(&self) -> ConsoleRole {
        let audit = self.0.get(&AUDIT_VIEW).is_some_and(|scope| scope.global);
        let user_group_ids = self.complete_groups(USER_GROUP);
        let device_group_ids = self.complete_groups(DEVICE_GROUP);
        match (
            audit,
            user_group_ids.is_empty(),
            device_group_ids.is_empty(),
        ) {
            (false, true, true) => ConsoleRole::Member,
            (true, true, true) => ConsoleRole::AuditReader,
            (false, false, true) => ConsoleRole::ScopedAdministrator {
                group_ids: user_group_ids,
                collection_ids: Vec::new(),
            },
            (false, true, false) => ConsoleRole::DeviceGroupOperator {
                group_ids: device_group_ids,
            },
            _ => ConsoleRole::Combined {
                audit,
                user_group_ids,
                device_group_ids,
            },
        }
    }
}

pub(super) async fn grants(
    db: &impl ConnectionTrait,
    user_id: i32,
    guids: &[String],
) -> Result<Grants, DbErr> {
    let mut grants = Grants::default();
    if guids.is_empty() {
        return Ok(grants);
    }
    let rows = system_setting::Entity::find()
        .filter(
            system_setting::Column::Key.is_in(guids.iter().map(|guid| Kind::Admin.role_key(guid))),
        )
        .all(db)
        .await?;
    if rows.len() != guids.len() {
        return Err(DbErr::Custom("Missing assigned admin role".into()));
    }
    for row in rows {
        let role: Role =
            serde_json::from_str(&row.value).map_err(|error| DbErr::Custom(error.to_string()))?;
        if row.key != Kind::Admin.role_key(&role.guid) || !guids.contains(&role.guid) {
            return Err(DbErr::Custom("Invalid assigned admin role".into()));
        }
        grants.include(user_id, &role.policy)?;
    }
    Ok(grants)
}

pub(crate) async fn scope(
    db: &impl ConnectionTrait,
    actor: &user::Model,
    permission: u16,
) -> Result<Option<Scope>, DbErr> {
    if actor.is_admin() {
        return Ok(Some(Scope {
            global: true,
            ..Default::default()
        }));
    }
    let guids = Kind::Admin.memberships(db, actor.id).await?;
    Ok(grants(db, actor.id, &guids).await?.0.remove(&permission))
}

fn denied() -> DbErr {
    DbErr::Custom("Permission denied".into())
}

pub(in crate::services) async fn write_scope(
    db: &DatabaseConnection,
    actor_id: i32,
    token: &str,
    permission: u16,
) -> Result<(DatabaseTransaction, Scope), DbErr> {
    let tx = console_roles::authority_transaction(db).await?;
    let actor = services::user::lock_account(&tx, actor_id)
        .await?
        .filter(|actor| !actor.is_admin())
        .ok_or_else(denied)?;
    let session = user_token::Entity::find()
        .filter(user_token::Column::UserId.eq(actor_id))
        .filter(user_token::Column::Token.eq(token))
        .one(&tx)
        .await?
        .ok_or_else(denied)?;
    services::user::lock_full_session(&tx, &actor, session.id)
        .await
        .map_err(|_| denied())?;
    let grant = scope(&tx, &actor, permission).await?.ok_or_else(denied)?;
    Ok((tx, grant))
}

pub(crate) async fn set_user_status(
    db: &DatabaseConnection,
    actor_id: i32,
    token: &str,
    guid: &str,
    status: i32,
) -> Result<(), DbErr> {
    let id = guid
        .parse::<i32>()
        .ok()
        .filter(|id| *id > 0 && *id != actor_id)
        .ok_or_else(denied)?;
    let (tx, scope) = write_scope(db, actor_id, token, USER_STATUS).await?;
    let target = services::user::lock_account(&tx, id)
        .await?
        .ok_or_else(denied)?;
    if !scope.global && !scope.groups.contains(&target.group_id) {
        return Err(denied());
    }
    let account = delegated_admin::ordinary_group_users(target.group_id, tx.get_database_backend())
        .filter(user::Column::Id.eq(id))
        .one(&tx)
        .await?
        .ok_or_else(denied)?;
    if account.status != status {
        let mut update: user::ActiveModel = account.into();
        update.status = Set(status);
        update.updated_at = Set(services::now());
        update.update(&tx).await?;
        services::user::revoke_credentials(&tx, id).await?;
    }
    tx.commit().await
}

pub(crate) enum DeviceEdit<'a> {
    Status(i32),
    Assignment(&'a str, &'a str),
}

pub(crate) async fn edit_device(
    db: &DatabaseConnection,
    actor_id: i32,
    token: &str,
    guid: &str,
    change: DeviceEdit<'_>,
) -> Result<(), DbErr> {
    let permission = match change {
        DeviceEdit::Status(_) => DEVICE_STATUS,
        DeviceEdit::Assignment("note" | "device_username" | "device_name", _) => DEVICE_EDIT,
        DeviceEdit::Assignment("device_group_name", _) => DEVICE_MOVE,
        _ => return Err(denied()),
    };
    let (tx, scope) = write_scope(db, actor_id, token, permission).await?;
    let mut matches = Condition::any().add(peer::Column::Guid.eq(guid));
    if let Ok(id) = guid.parse::<i32>() {
        matches = matches.add(
            Condition::all()
                .add(peer::Column::RowId.eq(id))
                .add(peer::Column::Guid.eq("")),
        );
    }
    let mut rows = peer::Entity::find()
        .filter(matches)
        .filter(scope.device_filter())
        .limit(2)
        .lock_exclusive()
        .all(&tx)
        .await?;
    if rows.len() != 1 || guid.is_empty() {
        return Err(denied());
    }
    let row = rows.pop().ok_or_else(denied)?;
    if !row.guid.is_empty() && row.guid != guid {
        return Err(denied());
    }
    let owner = row.user_id;
    let mut update: peer::ActiveModel = row.into();
    match change {
        DeviceEdit::Status(status) => update.status = Set(status),
        DeviceEdit::Assignment("note", value) => update.alias = Set(value.to_owned()),
        DeviceEdit::Assignment("device_username", value) => update.username = Set(value.to_owned()),
        DeviceEdit::Assignment("device_name", value) => update.hostname = Set(value.to_owned()),
        DeviceEdit::Assignment("device_group_name", name) => {
            let groups = device_group::Entity::find()
                .filter(device_group::Column::Name.eq(name))
                .limit(2)
                .all(&tx)
                .await?;
            let [group] = groups.as_slice() else {
                return Err(denied());
            };
            if group.name != name || !scope.can_move_to(group.id, owner) {
                return Err(denied());
            }
            update.group_id = Set(group.id);
        }
        _ => return Err(denied()),
    }
    update.updated_at = Set(services::now());
    update.update(&tx).await?;
    tx.commit().await
}
