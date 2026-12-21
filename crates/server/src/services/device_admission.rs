use ::entity::{control_role, deployment_event, device_admission, routing_settings};
use base64::{Engine, engine::general_purpose::STANDARD};
use sea_orm::{
    sea_query::{Expr, OnConflict},
    *,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{now, paginate};

const PENDING: i32 = 1;
const APPROVED: i32 = 2;
const REVOKED: i32 = 3;

pub fn token_is_configured(token: &str) -> bool {
    (32..=256).contains(&token.len())
        && token.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'=' | b'+' | b'/')
        })
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeviceKey {
    pub id: String,
    pub uuid: String,
    pub public_key: String,
}

impl DeviceKey {
    pub fn valid(&self) -> bool {
        (6..=128).contains(&self.id.len())
            && !self.id.chars().any(char::is_control)
            && self.uuid.len() <= 344
            && STANDARD
                .decode(&self.uuid)
                .is_ok_and(|bytes| !bytes.is_empty())
            && STANDARD
                .decode(&self.public_key)
                .is_ok_and(|bytes| bytes.len() == 32)
    }

    fn matches(&self, known: &device_admission::Model) -> bool {
        self.uuid == known.uuid && self.public_key == known.public_key
    }

    fn active(&self, status: i32) -> device_admission::ActiveModel {
        device_admission::ActiveModel {
            device_id: Set(self.id.clone()),
            uuid: Set(self.uuid.clone()),
            public_key: Set(self.public_key.clone()),
            status: Set(status),
            updated_at: Set(chrono::Utc::now().naive_utc()),
        }
    }
}

pub async fn required(db: &DatabaseConnection) -> Result<bool, DbErr> {
    Ok(routing_settings::Entity::find_by_id(1)
        .one(db)
        .await?
        .is_some_and(|settings| settings.require_deployment))
}

pub async fn record_pairing(db: &DatabaseConnection) -> Result<(), DbErr> {
    routing_settings::Entity::insert(routing_settings::ActiveModel {
        id: Set(1),
        require_deployment: Set(false),
        last_contact_at: Set(now()),
    })
    .on_conflict(
        OnConflict::column(routing_settings::Column::Id)
            .update_column(routing_settings::Column::LastContactAt)
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub async fn ready(db: &DatabaseConnection) -> Result<bool, DbErr> {
    let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::seconds(45);
    Ok(routing_settings::Entity::find_by_id(1)
        .one(db)
        .await?
        .and_then(|row| row.last_contact_at)
        .is_some_and(|last| last >= cutoff))
}

pub async fn set_required(db: &DatabaseConnection, enabled: bool) -> Result<(), DbErr> {
    routing_settings::Entity::insert(routing_settings::ActiveModel {
        id: Set(1),
        require_deployment: Set(enabled),
        last_contact_at: Set(None),
    })
    .on_conflict(
        OnConflict::column(routing_settings::Column::Id)
            .update_column(routing_settings::Column::RequireDeployment)
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub async fn allowed(
    db: &DatabaseConnection,
    key: &DeviceKey,
    observe: bool,
) -> Result<bool, DbErr> {
    if !required(db).await? {
        return Ok(true);
    }
    if !key.valid() {
        return Ok(false);
    }
    if let Some(known) = device_admission::Entity::find_by_id(&key.id)
        .one(db)
        .await?
    {
        return Ok(known.status == APPROVED && key.matches(&known));
    }
    // Earlier versions kept a successful deployment receipt plus the
    // deployed device's UUID and public key.
    let prior_deployment = super::peer::find_by_id(db, &key.id)
        .await?
        .is_some_and(|peer| {
            peer.status == ::entity::user::STATUS_ENABLE
                && peer.uuid == key.uuid
                && peer.pk == key.public_key
        })
        && deployment_event::Entity::find()
            .filter(deployment_event::Column::PeerId.eq(&key.id))
            .filter(deployment_event::Column::Uuid.eq(&key.uuid))
            .filter(deployment_event::Column::Action.eq(deployment_event::ACTION_DEPLOY))
            .filter(deployment_event::Column::Result.eq("OK"))
            .one(db)
            .await?
            .is_some();
    if prior_deployment || observe {
        device_admission::Entity::insert(key.active(if prior_deployment {
            APPROVED
        } else {
            PENDING
        }))
        .on_conflict(
            OnConflict::column(device_admission::Column::DeviceId)
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(db)
        .await?;
    }
    Ok(device_admission::Entity::find_by_id(&key.id)
        .one(db)
        .await?
        .is_some_and(|row| row.status == APPROVED && key.matches(&row)))
}

pub async fn record_deployment(tx: &DatabaseTransaction, key: &DeviceKey) -> Result<(), DbErr> {
    if !key.valid() {
        return Ok(());
    }
    device_admission::Entity::insert(key.active(APPROVED))
        .on_conflict(
            OnConflict::column(device_admission::Column::DeviceId)
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(tx)
        .await?;
    device_admission::Entity::update_many()
        .col_expr(device_admission::Column::Status, Expr::value(APPROVED))
        .col_expr(device_admission::Column::Uuid, Expr::value(&key.uuid))
        .col_expr(
            device_admission::Column::PublicKey,
            Expr::value(&key.public_key),
        )
        .col_expr(device_admission::Column::UpdatedAt, Expr::value(now()))
        .filter(device_admission::Column::DeviceId.eq(&key.id))
        .filter(device_admission::Column::Status.ne(REVOKED))
        .exec(tx)
        .await?;
    Ok(())
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
#[repr(i32)]
pub enum AdmissionStatus {
    Pending = PENDING,
    Approved = APPROVED,
    Revoked = REVOKED,
}

#[derive(Serialize)]
pub struct AdmissionView {
    pub device_id: String,
    pub fingerprint: String,
    pub status: AdmissionStatus,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Serialize)]
pub struct AdmissionPage {
    #[serde(flatten)]
    rows: ::entity::ListResult<AdmissionView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<AdmissionStatus>,
}

pub(super) async fn pending_count(db: &DatabaseConnection) -> Result<u64, DbErr> {
    device_admission::Entity::find()
        .filter(device_admission::Column::Status.eq(PENDING))
        .count(db)
        .await
}

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    size: u64,
    device_id: Option<String>,
    status: Option<AdmissionStatus>,
) -> Result<AdmissionPage, DbErr> {
    let (page, size) = paginate(page, size);
    let mut query = device_admission::Entity::find();
    if let Some(id) = device_id.filter(|id| !id.trim().is_empty()) {
        query = query.filter(device_admission::Column::DeviceId.contains(id.trim()));
    }
    if let Some(status) = status {
        query = query.filter(device_admission::Column::Status.eq(status as i32));
    }
    let paginated = query
        .order_by_desc(device_admission::Column::UpdatedAt)
        .order_by_asc(device_admission::Column::DeviceId)
        .paginate(db, size);
    let total = paginated.num_items().await?;
    let rows = paginated.fetch_page(page - 1).await?;
    let views = rows
        .into_iter()
        .map(|row| AdmissionView {
            device_id: row.device_id,
            fingerprint: STANDARD
                .decode(row.public_key)
                .map(|pk| format!("{:x}", Sha256::digest(pk)))
                .unwrap_or_default(),
            status: match row.status {
                APPROVED => AdmissionStatus::Approved,
                REVOKED => AdmissionStatus::Revoked,
                _ => AdmissionStatus::Pending,
            },
            updated_at: row.updated_at.and_utc(),
        })
        .collect();
    Ok(AdmissionPage {
        rows: ::entity::ListResult::new(views, page as i64, size as i64, total as i64),
        status,
    })
}

pub async fn review(
    db: &DatabaseConnection,
    id: &str,
    fingerprint: &str,
    approved: bool,
) -> Result<bool, DbErr> {
    let Some(row) = device_admission::Entity::find_by_id(id).one(db).await? else {
        return Ok(false);
    };
    let Ok(pk) = STANDARD.decode(&row.public_key) else {
        return Ok(false);
    };
    if format!("{:x}", Sha256::digest(pk)) != fingerprint {
        return Ok(false);
    }
    let result = device_admission::Entity::update_many()
        .col_expr(
            device_admission::Column::Status,
            Expr::value(if approved { APPROVED } else { REVOKED }),
        )
        .col_expr(device_admission::Column::UpdatedAt, Expr::value(now()))
        .filter(device_admission::Column::DeviceId.eq(id))
        .filter(device_admission::Column::PublicKey.eq(row.public_key))
        .filter(device_admission::Column::Uuid.eq(row.uuid))
        .exec(db)
        .await?;
    Ok(result.rows_affected == 1)
}

// ControlPermissions.Permission order. Only 01 (deny) is valid for each slot.
// Slot 13 (USB) has no receiver-side implementation.
pub(crate) const CONTROL_FIELDS: [&str; 13] = [
    "deny_keyboard",
    "deny_remote_printer",
    "deny_clipboard",
    "deny_file",
    "deny_audio",
    "deny_camera",
    "deny_terminal",
    "deny_tunnel",
    "deny_restart",
    "deny_recording",
    "deny_block_input",
    "deny_remote_modify",
    "deny_privacy_mode",
];
const LEGACY_DENIES: u32 = 1 | (1 << 4) | (1 << 6);
const EXTRA_DENIES: u32 = 0x0155_5555 & !LEGACY_DENIES;
const INVALID_CONTROLS: &str =
    "Provide deny_keyboard, deny_clipboard and deny_file and use only supported boolean controls";

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(try_from = "Value")]
pub struct ControlRole(u32);

impl TryFrom<Value> for ControlRole {
    type Error = &'static str;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        Self::default().updated(&value, None)
    }
}

impl Serialize for ControlRole {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(CONTROL_FIELDS.iter().enumerate().map(|(index, name)| {
            (*name, self.0 & (1 << (index * 2)) != 0)
        }))
    }
}

impl ControlRole {
    pub(super) fn updated(self, changes: &Value, expected: Option<&Value>) -> Result<Self, &'static str> {
        if expected.is_some_and(|old| *old != serde_json::json!(self)) {
            return Err("Control permissions changed. Reload and try again.");
        }
        let mut submitted = 0;
        let mut denies = 0;
        for (key, value) in changes.as_object().ok_or(INVALID_CONTROLS)? {
            let index = CONTROL_FIELDS.iter().position(|name| *name == key).ok_or(INVALID_CONTROLS)?;
            let bit = 1 << (index * 2);
            submitted |= bit;
            if value.as_bool().ok_or(INVALID_CONTROLS)? {
                denies |= bit;
            }
        }
        if submitted & LEGACY_DENIES != LEGACY_DENIES {
            return Err(INVALID_CONTROLS);
        }
        // Legacy editors send just the three original fields. Retain other denials.
        Ok(Self((self.0 & !submitted) | denies))
    }

    fn from_row(row: control_role::Model) -> Result<Self, DbErr> {
        let extra = row.extra_denies.unwrap_or_default() as u32;
        if extra & !EXTRA_DENIES != 0 {
            return Err(DbErr::Custom("Invalid stored control restrictions".into()));
        }
        Ok(Self(extra
            | u32::from(row.deny_keyboard)
            | (u32::from(row.deny_clipboard) << 4)
            | (u32::from(row.deny_file) << 6)))
    }

    pub(super) fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn mask(self) -> u64 {
        u64::from(self.0)
    }
}

pub async fn control_role(db: &impl ConnectionTrait, user_id: i32) -> Result<ControlRole, DbErr> {
    Ok(control_role::Entity::find_by_id(user_id)
        .one(db)
        .await?
        .map(ControlRole::from_row)
        .transpose()?
        .unwrap_or_default())
}

pub(super) async fn save_control_role(
    db: &DatabaseTransaction,
    user_id: i32,
    role: ControlRole,
) -> Result<(), DbErr> {
    if role.mask() == 0 {
        control_role::Entity::delete_by_id(user_id).exec(db).await?;
        return Ok(());
    }
    let extra = (role.0 & EXTRA_DENIES) as i32;
    control_role::Entity::insert(control_role::ActiveModel {
        user_id: Set(user_id),
        deny_keyboard: Set(role.0 & 1 != 0),
        deny_clipboard: Set(role.0 & (1 << 4) != 0),
        deny_file: Set(role.0 & (1 << 6) != 0),
        extra_denies: Set((extra != 0).then_some(extra)),
    })
    .on_conflict(
        OnConflict::column(control_role::Column::UserId)
            .update_columns([
                control_role::Column::DenyKeyboard,
                control_role::Column::DenyClipboard,
                control_role::Column::DenyFile,
                control_role::Column::ExtraDenies,
            ])
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}
