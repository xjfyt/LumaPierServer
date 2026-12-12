//! Directional grants use stable principal IDs. The existing group-to-device-group
//! relation remains authoritative so changes through either console take effect.
use std::collections::BTreeSet;

use entity::{connection_grant as grant, device_group, group, system_setting as setting, user};
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, DbErr, EntityTrait, QueryFilter,
    QuerySelect, Set,
};
use serde::{Deserialize, Serialize};

use super::console_roles;

pub(crate) const USER_GROUP: i32 = 0;
pub(crate) const DEVICE_GROUP: i32 = 1;
pub(crate) const USER: i32 = 2;
const PREFIX: &str = "connection-rule:";

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Rule {
    #[serde(rename = "type")]
    pub r#type: i32,
    pub name: String,
}

#[derive(Default, Debug, Serialize)]
pub(crate) struct Rules {
    pub allowed_incomings: Vec<Rule>,
    pub allowed_outgoings: Vec<Rule>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Node(i32, i32);

impl Node {
    fn prefix(self) -> String {
        format!("{PREFIX}{}:{}:", self.0, self.1)
    }

    fn suffix(self) -> String {
        format!(":{}:{}", self.0, self.1)
    }

    fn edge(self, to: Self) -> String {
        format!("{}{}:{}", self.prefix(), to.0, to.1)
    }

    async fn check_principal(self, db: &impl ConnectionTrait) -> Result<(), DbErr> {
        let exists = self.1 > 0
            && match self.0 {
                USER => user::Entity::find_by_id(self.1).one(db).await?.is_some(),
                USER_GROUP => group::Entity::find_by_id(self.1).one(db).await?.is_some(),
                DEVICE_GROUP => device_group::Entity::find_by_id(self.1)
                    .one(db)
                    .await?
                    .is_some(),
                _ => false,
            };
        if exists {
            Ok(())
        } else {
            Err(DbErr::Custom("Select an existing user or group".into()))
        }
    }
}

async fn resolve(
    db: &impl ConnectionTrait,
    rules: Vec<Rule>,
    incoming: bool,
) -> Result<BTreeSet<Node>, DbErr> {
    let mut nodes = BTreeSet::new();
    for rule in rules {
        let name = rule.name.trim();
        if name.is_empty() {
            return Err(DbErr::Custom("Principal name is required".into()));
        }
        let ids = match rule.r#type {
            USER_GROUP => {
                group::Entity::find()
                    .select_only()
                    .column(group::Column::Id)
                    .filter(group::Column::Name.eq(name))
                    .limit(2)
                    .into_tuple::<i32>()
                    .all(db)
                    .await?
            }
            USER if incoming => {
                user::Entity::find()
                    .select_only()
                    .column(user::Column::Id)
                    .filter(user::Column::Username.eq(name))
                    .limit(2)
                    .into_tuple::<i32>()
                    .all(db)
                    .await?
            }
            DEVICE_GROUP if !incoming => {
                device_group::Entity::find()
                    .select_only()
                    .column(device_group::Column::Id)
                    .filter(device_group::Column::Name.eq(name))
                    .limit(2)
                    .into_tuple::<i32>()
                    .all(db)
                    .await?
            }
            _ => return Err(DbErr::Custom("Unsupported grant direction".into())),
        };
        let [id] = ids.as_slice() else {
            return Err(DbErr::Custom(
                "Principal name is unknown or ambiguous".into(),
            ));
        };
        if *id <= 0 || !nodes.insert(Node(rule.r#type, *id)) {
            return Err(DbErr::Custom("Invalid or duplicate principal".into()));
        }
    }
    Ok(nodes)
}

fn incoming_to(node: Node) -> Condition {
    Condition::all()
        .add(setting::Column::Key.starts_with(PREFIX))
        .add(setting::Column::Key.ends_with(node.suffix()))
}

pub(super) async fn remove(tx: &DatabaseTransaction, kind: i32, id: i32) -> Result<(), DbErr> {
    let node = Node(kind, id);
    setting::Entity::delete_many()
        .filter(
            Condition::any()
                .add(setting::Column::Key.starts_with(node.prefix()))
                .add(incoming_to(node)),
        )
        .exec(tx)
        .await?;
    Ok(())
}

async fn save(tx: &DatabaseTransaction, from: Node, to: Node) -> Result<(), DbErr> {
    if from.0 == USER_GROUP && to.0 == DEVICE_GROUP {
        grant::Entity::insert(grant::ActiveModel {
            user_group_id: Set(from.1),
            device_group_id: Set(to.1),
        })
        .exec_without_returning(tx)
        .await?;
        return Ok(());
    }
    console_roles::write_setting(tx, from.edge(to), "true".into()).await
}

/// Callers hold the shared authority transaction until the whole edit succeeds.
pub(crate) async fn replace(
    tx: &DatabaseTransaction,
    kind: i32,
    id: i32,
    incoming: Option<Vec<Rule>>,
    outgoing: Option<Vec<Rule>>,
) -> Result<(), DbErr> {
    let node = Node(kind, id);
    node.check_principal(tx).await?;
    if kind == USER && incoming.is_some() {
        return Err(DbErr::Custom("Users can only have outgoing grants".into()));
    }
    if kind == DEVICE_GROUP && outgoing.as_ref().is_some_and(|rules| !rules.is_empty()) {
        return Err(DbErr::Custom(
            "Device groups cannot initiate connections".into(),
        ));
    }
    let sources = match incoming {
        Some(rules) => Some(resolve(tx, rules, true).await?),
        None => None,
    };
    let targets = match outgoing {
        Some(rules) if kind != DEVICE_GROUP => Some(resolve(tx, rules, false).await?),
        _ => None,
    };
    if let (Some(sources), Some(targets)) = (&sources, &targets) {
        if sources.contains(&node) != targets.contains(&node) {
            return Err(DbErr::Custom(
                "Intra-group access must match in both directions".into(),
            ));
        }
    }
    if let Some(sources) = sources {
        setting::Entity::delete_many()
            .filter(incoming_to(node))
            .exec(tx)
            .await?;
        if kind == DEVICE_GROUP {
            grant::Entity::delete_many()
                .filter(grant::Column::DeviceGroupId.eq(id))
                .exec(tx)
                .await?;
        }
        for from in sources {
            save(tx, from, node).await?;
        }
    }
    if let Some(targets) = targets {
        setting::Entity::delete_many()
            .filter(setting::Column::Key.starts_with(node.prefix()))
            .exec(tx)
            .await?;
        if kind == USER_GROUP {
            grant::Entity::delete_many()
                .filter(grant::Column::UserGroupId.eq(id))
                .exec(tx)
                .await?;
        }
        for to in targets {
            save(tx, node, to).await?;
        }
    }
    Ok(())
}

async fn names(db: &impl ConnectionTrait, nodes: BTreeSet<Node>) -> Result<Vec<Rule>, DbErr> {
    let ids = |kind| {
        nodes
            .iter()
            .filter(move |n| n.0 == kind)
            .map(|n| n.1)
            .collect::<Vec<_>>()
    };
    let mut rules = Vec::with_capacity(nodes.len());
    for kind in [USER_GROUP, DEVICE_GROUP, USER] {
        let values = ids(kind);
        if values.is_empty() {
            continue;
        }
        let names = match kind {
            USER_GROUP => {
                group::Entity::find()
                    .select_only()
                    .column(group::Column::Name)
                    .filter(group::Column::Id.is_in(values))
                    .into_tuple::<String>()
                    .all(db)
                    .await?
            }
            DEVICE_GROUP => {
                device_group::Entity::find()
                    .select_only()
                    .column(device_group::Column::Name)
                    .filter(device_group::Column::Id.is_in(values))
                    .into_tuple::<String>()
                    .all(db)
                    .await?
            }
            _ => {
                user::Entity::find()
                    .select_only()
                    .column(user::Column::Username)
                    .filter(user::Column::Id.is_in(values))
                    .into_tuple::<String>()
                    .all(db)
                    .await?
            }
        };
        rules.extend(names.into_iter().map(|name| Rule { r#type: kind, name }));
    }
    rules.sort();
    Ok(rules)
}

pub(crate) async fn list(db: &impl ConnectionTrait, kind: i32, id: i32) -> Result<Rules, DbErr> {
    let node = Node(kind, id);
    node.check_principal(db).await?;
    let mut incoming = BTreeSet::new();
    let mut outgoing = BTreeSet::new();
    if kind != USER {
        let rows = grant::Entity::find()
            .filter(if kind == USER_GROUP {
                grant::Column::UserGroupId.eq(id)
            } else {
                grant::Column::DeviceGroupId.eq(id)
            })
            .all(db)
            .await?;
        for row in rows {
            if kind == USER_GROUP {
                outgoing.insert(Node(DEVICE_GROUP, row.device_group_id));
            } else {
                incoming.insert(Node(USER_GROUP, row.user_group_id));
            }
        }
    }
    let mut relevant = Condition::any().add(setting::Column::Key.starts_with(node.prefix()));
    if kind != USER {
        relevant = relevant.add(incoming_to(node));
    }
    let keys = setting::Entity::find()
        .select_only()
        .column(setting::Column::Key)
        .filter(relevant)
        .filter(setting::Column::Value.eq("true"))
        .into_tuple::<String>()
        .all(db)
        .await?;
    for key in keys {
        let parts = key
            .split(':')
            .skip(1)
            .map(str::parse::<i32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| DbErr::Custom("Invalid connection rule".into()))?;
        let [source, source_id, target, target_id] = parts.as_slice() else {
            return Err(DbErr::Custom("Invalid connection rule".into()));
        };
        let from = Node(*source, *source_id);
        let to = Node(*target, *target_id);
        if from == node {
            outgoing.insert(to);
        }
        if to == node {
            incoming.insert(from);
        }
    }
    Ok(Rules {
        allowed_incomings: names(db, incoming).await?,
        allowed_outgoings: names(db, outgoing).await?,
    })
}

#[derive(Default)]
pub(crate) struct Directory {
    pub user_groups: BTreeSet<i32>,
    pub device_groups: BTreeSet<i32>,
}

pub(crate) async fn directory(
    db: &impl ConnectionTrait,
    caller: &user::Model,
) -> Result<Directory, DbErr> {
    let mut scope = Directory::default();
    let mut sources =
        Condition::any().add(setting::Column::Key.starts_with(Node(USER, caller.id).prefix()));
    if caller.group_id > 0 {
        sources = sources
            .add(setting::Column::Key.starts_with(Node(USER_GROUP, caller.group_id).prefix()));
        let devices = grant::Entity::find()
            .select_only()
            .column(grant::Column::DeviceGroupId)
            .filter(grant::Column::UserGroupId.eq(caller.group_id))
            .into_tuple::<i32>()
            .all(db)
            .await?;
        scope.device_groups.extend(devices);
    }
    let keys = setting::Entity::find()
        .select_only()
        .column(setting::Column::Key)
        .filter(sources)
        .filter(setting::Column::Value.eq("true"))
        .into_tuple::<String>()
        .all(db)
        .await?;
    for key in keys {
        let mut parts = key.rsplit(':');
        let Some(id) = parts
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .filter(|id| *id > 0)
        else {
            continue;
        };
        match parts.next().and_then(|s| s.parse::<i32>().ok()) {
            Some(USER_GROUP) => {
                scope.user_groups.insert(id);
            }
            Some(DEVICE_GROUP) => {
                scope.device_groups.insert(id);
            }
            _ => return Err(DbErr::Custom("Invalid connection rule".into())),
        }
    }
    Ok(scope)
}

pub(crate) async fn allows(
    db: &impl ConnectionTrait,
    caller: &user::Model,
    owner_group: i32,
    device_group_id: i32,
) -> Result<bool, DbErr> {
    let mut keys = Vec::with_capacity(3);
    if owner_group > 0 {
        let target = Node(USER_GROUP, owner_group);
        if caller.group_id > 0 {
            keys.push(Node(USER_GROUP, caller.group_id).edge(target));
        }
        keys.push(Node(USER, caller.id).edge(target));
    }
    if device_group_id > 0 {
        keys.push(Node(USER, caller.id).edge(Node(DEVICE_GROUP, device_group_id)));
    }
    if keys.is_empty() {
        return Ok(false);
    }
    Ok(setting::Entity::find()
        .filter(setting::Column::Key.is_in(keys))
        .filter(setting::Column::Value.eq("true"))
        .one(db)
        .await?
        .is_some())
}
