//! Named roles for the RustDesk management scripts. Admin assignments use the
//! existing Console authority transaction. Control policies can only add denies.

use entity::{device_group, group, system_setting, user};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    console_roles::{self, ConsoleRole, RemovedScope},
    device_admission::{self, ControlRole},
};

mod access;
pub(super) use access::write_scope;
pub(crate) use access::{edit_device, scope, set_user_status, DeviceEdit, Scope};

pub(crate) const USER_VIEW: u16 = 0x0101;
pub(crate) const USER_STATUS: u16 = 0x0106;
pub(crate) const DEVICE_VIEW: u16 = 0x0201;
pub(crate) const DEVICE_STATUS: u16 = 0x0203;
pub(crate) const DEVICE_EDIT: u16 = 0x0205;
pub(crate) const DEVICE_MOVE: u16 = 0x0207;
pub(crate) const USER_GROUP_VIEW: u16 = 0x0301;
pub(crate) const DEVICE_GROUP_VIEW: u16 = 0x0401;
pub(crate) const AUDIT_VIEW: u16 = 0x0501;
pub(crate) const STRATEGY_VIEW: u16 = 0x0601;
pub(crate) const CONTROL_ROLE_VIEW: u16 = 0x0801;

const USER_GROUP: &[u16] = &[USER_VIEW, USER_STATUS];
const DEVICE_GROUP: &[u16] = &[DEVICE_VIEW, DEVICE_EDIT, DEVICE_MOVE];

#[derive(Deserialize)]
#[serde(untagged)]
enum Membership {
    Single(String),
    Multiple(Vec<String>),
}

impl Membership {
    fn values(self) -> Vec<String> {
        match self {
            Self::Single(guid) => vec![guid],
            Self::Multiple(guids) => guids,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Admin,
    Control,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Admin => "role:admin:",
            Self::Control => "role:control:",
        }
    }

    pub(super) fn member_prefix(self) -> &'static str {
        match self {
            Self::Admin => "membership:admin:",
            Self::Control => "membership:control:",
        }
    }

    pub(super) fn member_key(self, user_id: i32) -> String {
        format!("{}{user_id}", self.member_prefix())
    }

    fn role_key(self, guid: &str) -> String {
        format!("{}{guid}", self.prefix())
    }

    pub(super) async fn unlink(self, db: &DatabaseTransaction, user_id: i32) -> Result<(), DbErr> {
        system_setting::Entity::delete_many()
            .filter(system_setting::Column::Key.eq(self.member_key(user_id)))
            .exec(db)
            .await?;
        Ok(())
    }

    async fn memberships(
        self,
        db: &impl ConnectionTrait,
        user_id: i32,
    ) -> Result<Vec<String>, DbErr> {
        let Some(saved): Option<Membership> =
            console_roles::setting(db, &self.member_key(user_id)).await?
        else {
            return Ok(Vec::new());
        };
        let guids = saved.values();
        if guids.is_empty() || self == Kind::Control && guids.len() != 1 {
            return Err(DbErr::Custom("Invalid role membership".into()));
        }
        Ok(guids)
    }

    async fn member_ids(self, db: &impl ConnectionTrait, guid: &str) -> Result<Vec<i32>, DbErr> {
        let prefix = self.member_prefix();
        let candidates = system_setting::Entity::find()
            .select_only()
            .column(system_setting::Column::Key)
            .column(system_setting::Column::Value)
            .filter(system_setting::Column::Key.starts_with(prefix))
            .filter(system_setting::Column::Value.contains(&json!(guid).to_string()))
            .into_tuple::<(String, String)>()
            .all(db)
            .await?;
        let mut ids = Vec::with_capacity(candidates.len());
        for (key, value) in candidates {
            let membership: Membership =
                serde_json::from_str(&value).map_err(|err| DbErr::Custom(err.to_string()))?;
            if membership.values().iter().any(|id| id == guid) {
                ids.push(
                    key.strip_prefix(prefix)
                        .and_then(|id| id.parse::<i32>().ok())
                        .filter(|id| *id > 0)
                        .ok_or_else(|| DbErr::Custom("Invalid role membership".into()))?,
                );
            }
        }
        Ok(ids)
    }
}

#[derive(Debug)]
pub(crate) enum Error {
    Invalid(&'static str),
    Database(DbErr),
}

impl From<DbErr> for Error {
    fn from(error: DbErr) -> Self {
        Self::Database(error)
    }
}

use Error::Invalid;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    name: Option<String>,
    note: Option<String>,
    #[serde(rename = "type")]
    role_type: Option<u8>,
    permissions: Option<Vec<u16>>,
    user_groups: Option<Vec<String>>,
    device_groups: Option<Vec<String>>,
    unassigned: Option<bool>,
    #[serde(default, deserialize_with = "provided_value")]
    info: Option<Value>,
    #[serde(default, deserialize_with = "provided_value")]
    expected_info: Option<Value>,
}

fn provided_value<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(input).map(Some)
}

#[derive(Deserialize)]
pub(crate) struct Search {
    #[serde(default, alias = "current")]
    page: u64,
    #[serde(default, alias = "pageSize")]
    page_size: u64,
    name: Option<String>,
    #[serde(rename = "type")]
    role_type: Option<u8>,
    status: Option<u8>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Role {
    guid: String,
    name: String,
    note: String,
    policy: Policy,
}

#[derive(Debug, Deserialize, Serialize)]
enum Policy {
    Admin {
        role_type: u8,
        permissions: Vec<u16>,
        user_groups: Vec<i32>,
        device_groups: Vec<i32>,
        #[serde(default)]
        unassigned: bool,
    },
    Control {
        enabled: bool,
        info: ControlRole,
    },
}

impl Policy {
    fn kind(&self) -> Kind {
        match self {
            Self::Admin { .. } => Kind::Admin,
            Self::Control { .. } => Kind::Control,
        }
    }

    fn validate(&self) -> Result<(), Error> {
        let Self::Admin {
            role_type,
            permissions,
            user_groups,
            device_groups,
            unassigned,
        } = self
        else {
            return Err(Invalid("An admin role is required"));
        };
        if !matches!(*role_type, 1..=3) {
            return Err(Invalid("Invalid admin role type"));
        }
        for &permission in permissions {
            let supported = match permission {
                USER_VIEW | DEVICE_VIEW | DEVICE_EDIT => true,
                USER_STATUS | DEVICE_STATUS | DEVICE_MOVE | USER_GROUP_VIEW | DEVICE_GROUP_VIEW => {
                    *role_type != 2
                }
                AUDIT_VIEW | STRATEGY_VIEW | CONTROL_ROLE_VIEW => *role_type == 1,
                _ => false,
            };
            if !supported {
                return Err(Invalid("Unsupported permission for this role type"));
            }
        }
        if *role_type != 3 && (!user_groups.is_empty() || !device_groups.is_empty() || *unassigned)
        {
            return Err(Invalid("Only group roles accept group scopes"));
        }
        if !permissions.is_empty() {
            let users = permissions
                .iter()
                .any(|p| matches!(*p, USER_VIEW | USER_STATUS | USER_GROUP_VIEW));
            let devices = permissions.iter().any(|p| {
                matches!(
                    *p,
                    DEVICE_VIEW | DEVICE_STATUS | DEVICE_EDIT | DEVICE_MOVE | DEVICE_GROUP_VIEW
                )
            });
            if !users && !user_groups.is_empty()
                || !devices && (!device_groups.is_empty() || *unassigned)
            {
                return Err(Invalid("Group scopes must match the selected permissions"));
            }
        }
        Ok(())
    }

    async fn change(&mut self, db: &DatabaseTransaction, form: Change) -> Result<(), Error> {
        match self {
            Self::Control { info, .. } => {
                if form.role_type.is_some()
                    || form.permissions.is_some()
                    || form.user_groups.is_some()
                    || form.device_groups.is_some()
                    || form.unassigned.is_some()
                {
                    return Err(Invalid(
                        "Admin permissions are not valid for a control role",
                    ));
                }
                if let Some(updated) = form.info {
                    *info = info.updated(&updated, form.expected_info.as_ref()).map_err(Invalid)?;
                } else if form.expected_info.is_some() {
                    return Err(Invalid("Provide the updated control permissions"));
                }
            }
            Self::Admin {
                role_type,
                permissions,
                user_groups,
                device_groups,
                unassigned,
            } => {
                if form.info.is_some() || form.expected_info.is_some()
                    || form.role_type.is_some_and(|t| t != *role_type)
                {
                    return Err(Invalid("Role type cannot be changed"));
                }
                if let Some(value) = form.unassigned {
                    *unassigned = value;
                }
                if *role_type != 3
                    && (form.user_groups.is_some()
                        || form.device_groups.is_some()
                        || form.unassigned.is_some())
                {
                    return Err(Invalid("Only group roles accept group scopes"));
                }
                if let Some(mut ids) = form.permissions {
                    if ids.contains(&DEVICE_EDIT) {
                        ids.push(DEVICE_VIEW);
                    }
                    ids.sort_unstable();
                    ids.dedup();
                    *permissions = ids;
                }
                if let Some(names) = form.user_groups {
                    *user_groups = scope_ids(db, names, false).await?;
                }
                if let Some(names) = form.device_groups {
                    *device_groups = scope_ids(db, names, true).await?;
                }
                self.validate()?;
            }
        }
        Ok(())
    }
}

async fn scope_ids(
    db: &DatabaseTransaction,
    mut names: Vec<String>,
    devices: bool,
) -> Result<Vec<i32>, Error> {
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    if names.len() > 50 || names.iter().any(|name| name.trim().is_empty()) {
        return Err(Invalid("Select up to 50 groups by name"));
    }
    let mut found: Vec<(String, i32)> = if devices {
        device_group::Entity::find()
            .filter(device_group::Column::Name.is_in(names.iter().cloned()))
            .all(db)
            .await?
            .into_iter()
            .map(|g| (g.name, g.id))
            .collect()
    } else {
        group::Entity::find()
            .filter(group::Column::Name.is_in(names.iter().cloned()))
            .all(db)
            .await?
            .into_iter()
            .map(|g| (g.name, g.id))
            .collect()
    };
    found.sort_unstable();
    if found.iter().any(|(_, id)| *id <= 0) || !found.iter().map(|(name, _)| name).eq(names.iter())
    {
        return Err(Invalid("Group names must exist and be unambiguous"));
    }
    let mut ids: Vec<_> = found.into_iter().map(|(_, id)| id).collect();
    ids.sort_unstable();
    Ok(ids)
}

impl Role {
    fn new(kind: Kind, input: &Change) -> Result<Self, Error> {
        let policy = match kind {
            Kind::Control => Policy::Control {
                enabled: true,
                info: ControlRole::default(),
            },
            Kind::Admin => {
                if input.permissions.is_none() {
                    return Err(Invalid("Specify admin role permissions"));
                }
                Policy::Admin {
                    role_type: input.role_type.ok_or(Invalid("Specify the role type"))?,
                    permissions: Vec::new(),
                    user_groups: Vec::new(),
                    device_groups: Vec::new(),
                    unassigned: false,
                }
            }
        };
        Ok(Self {
            guid: Uuid::new_v4().to_string(),
            name: String::new(),
            note: String::new(),
            policy,
        })
    }

    async fn save(&self, db: &DatabaseTransaction) -> Result<(), DbErr> {
        let value = serde_json::to_string(self).map_err(|e| DbErr::Custom(e.to_string()))?;
        console_roles::write_setting(db, self.policy.kind().role_key(&self.guid), value).await
    }

    async fn view(&self, db: &impl ConnectionTrait) -> Result<Value, DbErr> {
        let mut view = json!({"guid": self.guid, "name": self.name, "note": self.note});
        match &self.policy {
            Policy::Control { enabled, info } => {
                view["status"] = json!(u8::from(*enabled));
                view["info"] = json!(info);
            }
            Policy::Admin {
                role_type,
                permissions,
                user_groups,
                device_groups,
                unassigned,
            } => {
                view["type"] = json!(role_type);
                view["permissions"] = json!(permissions);
                if *role_type == 3 {
                    let users: Vec<_> = if user_groups.is_empty() {
                        Vec::new()
                    } else {
                        group::Entity::find()
                            .filter(group::Column::Id.is_in(user_groups.iter().copied()))
                            .order_by_asc(group::Column::Id)
                            .all(db)
                            .await?
                            .into_iter()
                            .map(|g| g.name)
                            .collect()
                    };
                    let devices: Vec<_> = if device_groups.is_empty() {
                        Vec::new()
                    } else {
                        device_group::Entity::find()
                            .filter(device_group::Column::Id.is_in(device_groups.iter().copied()))
                            .order_by_asc(device_group::Column::Id)
                            .all(db)
                            .await?
                            .into_iter()
                            .map(|g| g.name)
                            .collect()
                    };
                    view["user_groups"] = json!(users);
                    view["device_groups"] = json!(devices);
                    view["unassigned"] = json!(unassigned);
                }
            }
        }
        Ok(view)
    }
}

async fn load(db: &impl ConnectionTrait, kind: Kind, guid: &str) -> Result<Role, Error> {
    if Uuid::parse_str(guid).is_err() {
        return Err(Invalid("Invalid role GUID"));
    }
    let role: Role = console_roles::setting(db, &kind.role_key(guid))
        .await?
        .ok_or(Invalid("Role not found"))?;
    if role.guid != guid || role.policy.kind() != kind {
        return Err(Invalid("Invalid role"));
    }
    Ok(role)
}

async fn roles(db: &impl ConnectionTrait, kind: Kind) -> Result<Vec<Role>, DbErr> {
    system_setting::Entity::find()
        .filter(system_setting::Column::Key.starts_with(kind.prefix()))
        .order_by_asc(system_setting::Column::Id)
        .all(db)
        .await?
        .into_iter()
        .map(|row| {
            let role: Role =
                serde_json::from_str(&row.value).map_err(|e| DbErr::Custom(e.to_string()))?;
            if role.policy.kind() != kind || row.key != kind.role_key(&role.guid) {
                return Err(DbErr::Custom("Invalid named role".into()));
            }
            Ok(role)
        })
        .collect()
}

pub(crate) async fn list(db: &DatabaseConnection, kind: Kind, q: Search) -> Result<Value, Error> {
    if (kind == Kind::Admin && q.status.is_some())
        || (kind == Kind::Control && q.role_type.is_some())
        || q.status.is_some_and(|s| s > 1)
    {
        return Err(Invalid("Invalid role filter"));
    }
    let (page, size) = super::paginate(q.page, q.page_size);
    let name = q
        .name
        .as_deref()
        .unwrap_or_default()
        .trim()
        .trim_matches('%')
        .to_lowercase();
    let mut rows = roles(db, kind).await?;
    rows.retain(|role| {
        role.name.to_lowercase().contains(&name)
            && match &role.policy {
                Policy::Control { enabled, .. } => q.status.is_none_or(|s| s == u8::from(*enabled)),
                Policy::Admin { role_type, .. } => q.role_type.is_none_or(|t| t == *role_type),
            }
    });
    let total = rows.len();
    let mut data = Vec::new();
    for row in rows
        .iter()
        .skip(((page - 1) * size) as usize)
        .take(size as usize)
    {
        data.push(row.view(db).await?);
    }
    Ok(json!({"total":total, "data": data}))
}

pub(crate) async fn detail(
    db: &DatabaseConnection,
    kind: Kind,
    guid: &str,
) -> Result<Value, Error> {
    Ok(load(db, kind, guid).await?.view(db).await?)
}

async fn authority(db: &DatabaseConnection, actor: i32) -> Result<DatabaseTransaction, Error> {
    let tx = console_roles::authority_transaction(db).await?;
    if !user::Entity::find_by_id(actor)
        .one(&tx)
        .await?
        .is_some_and(|u| u.is_admin() && u.is_enabled() && !u.must_change_password)
    {
        return Err(Invalid("Administrator access required"));
    }
    Ok(tx)
}

pub(crate) async fn save(
    db: &DatabaseConnection,
    actor: i32,
    kind: Kind,
    guid: Option<&str>,
    mut form: Change,
) -> Result<Value, Error> {
    let tx = authority(db, actor).await?;
    let mut role = match guid {
        Some(guid) => load(&tx, kind, guid).await?,
        None => Role::new(kind, &form)?,
    };
    if let Some(name) = form.name.take() {
        role.name = name.trim().to_owned();
    }
    if let Some(note) = form.note.take() {
        role.note = note;
    }
    if role.name.is_empty() || role.name.chars().count() > 128 || role.note.chars().count() > 1024 {
        return Err(Invalid(
            "Specify a 1-128 character role name and a note up to 1024 characters",
        ));
    }
    if roles(&tx, kind).await?.iter().any(|other| {
        role.guid != other.guid && role.name.to_lowercase() == other.name.to_lowercase()
    }) {
        return Err(Invalid("Role name already exists"));
    }
    let refresh = guid.is_some()
        && kind == Kind::Admin
        && (form.permissions.is_some()
            || form.user_groups.is_some()
            || form.device_groups.is_some()
            || form.unassigned.is_some());
    role.policy.change(&tx, form).await?;
    role.save(&tx).await?;
    if refresh {
        for id in kind.member_ids(&tx, &role.guid).await? {
            let assignments = kind.memberships(&tx, id).await?;
            reconcile(&tx, kind, id, &assignments).await?;
        }
    }

    let view = role.view(&tx).await?;
    tx.commit().await?;
    Ok(view)
}

async fn reconcile(
    tx: &DatabaseTransaction,
    kind: Kind,
    id: i32,
    guids: &[String],
) -> Result<(), DbErr> {
    if kind == Kind::Admin {
        let role = access::grants(tx, id, guids).await?.console_role();
        console_roles::assign_locked(tx, id, role).await?;
    }
    let value = match guids {
        [] => return kind.unlink(tx, id).await,
        [guid] => json!(guid),
        _ => json!(guids),
    };
    console_roles::write_setting(tx, kind.member_key(id), value.to_string()).await?;
    Ok(())
}

async fn grant(tx: &DatabaseTransaction, role: &Role, id: i32) -> Result<(), Error> {
    let kind = role.policy.kind();
    let mut current = kind.memberships(tx, id).await?;
    if current.contains(&role.guid) {
        return Ok(());
    }
    if kind == Kind::Control && !current.is_empty() {
        return Err(Invalid("Remove the existing control role first"));
    }
    if current.len() >= 50 {
        return Err(Invalid("Assign up to 50 admin roles per user"));
    }
    let user = user::Entity::find_by_id(id)
        .one(tx)
        .await?
        .ok_or(Invalid("User not found"))?;
    if kind == Kind::Admin {
        if user.is_admin() {
            return Err(Invalid("Restricted roles require a non-admin account"));
        }
        if current.is_empty() && console_roles::for_user(tx, id).await? != ConsoleRole::Member {
            return Err(Invalid("Remove the existing Console role first"));
        }
    }
    current.push(role.guid.clone());
    Ok(reconcile(tx, kind, id, &current).await?)
}

async fn revoke(
    tx: &DatabaseTransaction,
    kind: Kind,
    id: i32,
    guid: Option<&str>,
) -> Result<(), Error> {
    let mut current = kind.memberships(tx, id).await?;
    let index = current
        .iter()
        .position(|value| guid.is_none_or(|target| target == value))
        .ok_or(Invalid("User does not belong to the requested role"))?;
    current.remove(index);
    Ok(reconcile(tx, kind, id, &current).await?)
}

pub(crate) async fn change_members(
    db: &DatabaseConnection,
    actor: i32,
    kind: Kind,
    guid: Option<&str>,
    remove: bool,
    users: &[i32],
) -> Result<(), Error> {
    if users.is_empty() {
        return Err(Invalid("Specify one or more users"));
    }
    let tx = authority(db, actor).await?;
    let role = match guid {
        Some(guid) => Some(load(&tx, kind, guid).await?),
        None if remove && kind == Kind::Control => None,
        None => return Err(Invalid("A role is required")),
    };
    for &id in users {
        if remove {
            revoke(&tx, kind, id, guid).await?;
        } else if let Some(role) = role.as_ref() {
            grant(&tx, role, id).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn members(
    db: &DatabaseConnection,
    kind: Kind,
    guid: &str,
) -> Result<Vec<i32>, Error> {
    load(db, kind, guid).await?;
    Ok(kind.member_ids(db, guid).await?)
}

pub(crate) enum Operation {
    Delete,
    Enable(bool),
}

pub(crate) async fn change_roles(
    db: &DatabaseConnection,
    actor: i32,
    kind: Kind,
    mut guids: Vec<String>,
    operation: Operation,
) -> Result<(), Error> {
    if guids.is_empty() {
        return Err(Invalid("Specify one or more roles"));
    }
    guids.sort_unstable();
    guids.dedup();
    let tx = authority(db, actor).await?;
    for guid in guids {
        let mut role = load(&tx, kind, &guid).await?;
        match operation {
            Operation::Delete => {
                for id in kind.member_ids(&tx, &guid).await? {
                    revoke(&tx, kind, id, Some(&guid)).await?;
                }
                system_setting::Entity::delete_many()
                    .filter(system_setting::Column::Key.eq(kind.role_key(&guid)))
                    .exec(&tx)
                    .await?;
            }
            Operation::Enable(value) => {
                let Policy::Control { enabled, .. } = &mut role.policy else {
                    return Err(Invalid("A control role is required"));
                };
                *enabled = value;
                role.save(&tx).await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Remove stored group IDs together with their materialized Console grants.
/// A later group with the same ID must never inherit a retired scope.
pub(super) async fn retire_scope(
    tx: &DatabaseTransaction,
    scope: &RemovedScope,
) -> Result<(), DbErr> {
    if matches!(scope, RemovedScope::Collection(_)) {
        return Ok(());
    }
    let mut changed = std::collections::BTreeSet::new();
    for mut role in roles(tx, Kind::Admin).await? {
        let Policy::Admin {
            user_groups,
            device_groups,
            ..
        } = &mut role.policy
        else {
            continue;
        };
        let (groups, removed) = match scope {
            RemovedScope::UserGroup(id) => (user_groups, id),
            RemovedScope::DeviceGroup(id) => (device_groups, id),
            RemovedScope::Collection(_) => continue,
        };
        if groups.contains(removed) {
            groups.retain(|id| id != removed);
            role.save(tx).await?;
            changed.extend(Kind::Admin.member_ids(tx, &role.guid).await?);
        }
    }
    for id in changed {
        let assignments = Kind::Admin.memberships(tx, id).await?;
        reconcile(tx, Kind::Admin, id, &assignments).await?;
    }
    Ok(())
}

#[derive(Serialize)]
struct AssignedControlRole {
    guid: String,
    name: String,
    enabled: bool,
    info: ControlRole,
}

#[derive(Serialize)]
pub(crate) struct ControlRestrictions {
    personal: ControlRole,
    role: Option<AssignedControlRole>,
    effective: ControlRole,
}

pub(crate) async fn save_personal_controls(
    db: &DatabaseConnection,
    actor: i32,
    id: i32,
    mut form: serde_json::Map<String, Value>,
) -> Result<(), Error> {
    let tx = authority(db, actor).await?;
    if user::Entity::find_by_id(id).one(&tx).await?.is_none() {
        return Err(Invalid("ItemNotFound"));
    }
    let expected = form.remove("expected_info");
    let personal = device_admission::control_role(&tx, id).await?;
    let updated = personal.updated(&Value::Object(form), expected.as_ref()).map_err(Invalid)?;
    device_admission::save_control_role(&tx, id, updated).await?;
    tx.commit().await?;
    Ok(())
}

async fn assigned_control_role(
    db: &DatabaseConnection,
    id: i32,
) -> Result<Option<AssignedControlRole>, DbErr> {
    let Some(guid) = Kind::Control.memberships(db, id).await?.pop() else {
        return Ok(None);
    };
    let named: Role = console_roles::setting(db, &Kind::Control.role_key(&guid))
        .await?
        .ok_or_else(|| DbErr::Custom("Missing assigned control role".into()))?;
    if named.guid != guid {
        return Err(DbErr::Custom("Invalid assigned control role".into()));
    }
    match named.policy {
        Policy::Control { enabled, info } => Ok(Some(AssignedControlRole {
            guid,
            name: named.name,
            enabled,
            info,
        })),
        Policy::Admin { .. } => Err(DbErr::Custom("Invalid assigned control role".into())),
    }
}

pub(crate) async fn control_restrictions(
    db: &DatabaseConnection,
    id: i32,
) -> Result<ControlRestrictions, DbErr> {
    let personal = device_admission::control_role(db, id).await?;
    let role = assigned_control_role(db, id).await?;
    let mut effective = personal;
    if let Some(assigned) = role.as_ref().filter(|role| role.enabled) {
        effective = effective.union(assigned.info);
    }
    Ok(ControlRestrictions {
        personal,
        role,
        effective,
    })
}

pub(crate) async fn control_mask(db: &DatabaseConnection, id: i32) -> Result<u64, DbErr> {
    Ok(control_restrictions(db, id).await?.effective.mask())
}
