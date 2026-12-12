//! Stable RustDesk Pro-compatible facade for official `res/*.py` scripts.
//! These routes are adapters over the console-owned Fleet/Policy/Evidence
//! models; they do not write hbbs registration state.

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{NaiveDateTime, TimeZone, Utc};
use sea_orm::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use ::entity::{console_audit, device_group, group, peer, strategy, strategy_assignment, user};

use crate::http::{
    middleware::{AcceptLang, AdminUser, ClientIp, RustClientUser},
    pro_roles::global_access,
    security_audit::AuditContext,
};
use crate::http::response as resp;
use crate::services::{self, pro_roles};
use crate::state::AppState;

#[derive(Deserialize, Default)]
pub struct ProPageQuery {
    #[serde(default)]
    #[serde(alias = "current")]
    pub page: Option<u64>,
    #[serde(default, rename = "pageSize", alias = "page_size")]
    pub page_size: Option<u64>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub user_name: Option<String>,
    #[serde(default)]
    pub group_name: Option<String>,
    #[serde(default)]
    pub device_group_name: Option<String>,
    #[serde(default)]
    pub device_username: Option<String>,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub conn_type: Option<i32>,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct ProDevice {
    guid: String,
    id: String,
    device_name: String,
    user_name: String,
    group_name: String,
    device_group_name: String,
    device_username: String,
    last_online: String,
    status: i32,
}

#[derive(Debug, Serialize)]
struct ProUser {
    guid: String,
    name: String,
    email: String,
    note: String,
    group_name: String,
    status: i32,
}

pub async fn devices(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    let Ok(Some(scope)) = pro_roles::scope(&state.db, &user.user, pro_roles::DEVICE_VIEW).await
    else {
        return resp::error("Permission denied");
    };
    let (page, size) = services::paginate(
        q.page.unwrap_or(1),
        q.page_size.unwrap_or(30).max(1),
    );
    let backend = state.db.get_database_backend();
    let mut query = peer::Entity::find()
        .filter(scope.device_filter())
        .join(
            JoinType::LeftJoin,
            peer::Entity::belongs_to(user::Entity)
                .from(peer::Column::UserId)
                .to(user::Column::Id)
                .into(),
        )
        .join(
            JoinType::LeftJoin,
            user::Entity::belongs_to(group::Entity)
                .from(user::Column::GroupId)
                .to(group::Column::Id)
                .into(),
        )
        .join(
            JoinType::LeftJoin,
            peer::Entity::belongs_to(device_group::Entity)
                .from(peer::Column::GroupId)
                .to(device_group::Column::Id)
                .into(),
        )
        .column_as(user::Column::Username, "user_name")
        .column_as(group::Column::Name, "group_name")
        .column_as(device_group::Column::Name, "device_group_name");
    for filter in [
        device_filter(backend, peer::Column::Id, q.id.as_deref(), false),
        device_filter(backend, peer::Column::Hostname, q.device_name.as_deref(), false),
        device_filter(backend, peer::Column::Username, q.device_username.as_deref(), false),
        device_filter(backend, user::Column::Username, q.user_name.as_deref(), false),
        device_filter(backend, group::Column::Name, q.group_name.as_deref(), true),
        device_filter(backend, device_group::Column::Name, q.device_group_name.as_deref(), true),
    ]
    .into_iter()
    .flatten()
    {
        query = query.filter(filter);
    }
    let Ok(total) = query.clone().count(&state.db).await else {
        return resp::error("Unable to count devices");
    };
    let Ok(rows) = query
        .order_by_desc(peer::Column::RowId)
        .offset((page - 1) * size)
        .limit(size)
        .into_model::<DeviceRow>()
        .all(&state.db)
        .await
    else {
        return resp::error("Unable to load device directory");
    };
    let devices = rows
        .into_iter()
        .map(|row| {
            let p = row.device;
            ProDevice {
                guid: peer_guid(&p),
                id: p.id,
                device_name: p.hostname,
                user_name: row.user_name.unwrap_or_default(),
                group_name: row.group_name.unwrap_or_default(),
                device_group_name: row.device_group_name.unwrap_or_default(),
                device_username: p.username,
                last_online: iso_from_unix(p.last_online_time),
                status: p.status,
            }
        })
        .collect::<Vec<_>>();
    resp::data_response(total as i64, devices)
}

pub async fn device_disable(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    set_device_status(state, user, guid, user::STATUS_DISABLED).await
}

pub async fn device_enable(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    set_device_status(state, user, guid, user::STATUS_ENABLE).await
}

pub async fn device_delete(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let Some(p) = find_peer_by_guidish(&state.db, &guid).await else {
        return resp::error("device not found");
    };
    match services::peer::delete(&state.db, &p).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

#[derive(Deserialize, Default)]
pub struct DeviceAssignForm {
    #[serde(default, rename = "type")]
    pub assign_type: String,
    #[serde(default)]
    pub value: String,
}

pub async fn device_assign(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(f): Json<DeviceAssignForm>,
) -> Response {
    if !user.user.is_admin() {
        let change = pro_roles::DeviceEdit::Assignment(&f.assign_type, &f.value);
        return scoped_write(
            pro_roles::edit_device(&state.db, user.user.id, &user.token, &guid, change).await,
        );
    }
    let Some(p) = find_peer_by_guidish(&state.db, &guid).await else {
        return resp::error("device not found");
    };
    match assign_device_value(&state, p, &f.assign_type, &f.value).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e),
    }
}

fn group_error(error: DbErr) -> Response {
    match error {
        DbErr::Custom(message) => resp::error(message),
        error => {
            tracing::warn!(%error, "Group operation failed");
            resp::error("Unable to complete group operation")
        }
    }
}

async fn list_groups(
    state: AppState,
    user: RustClientUser,
    q: ProPageQuery,
    kind: i32,
) -> Response {
    let permission = if kind == services::connection_rules::USER_GROUP {
        pro_roles::USER_GROUP_VIEW
    } else {
        pro_roles::DEVICE_GROUP_VIEW
    };
    let Ok(Some(scope)) = pro_roles::scope(&state.db, &user.user, permission).await else {
        return resp::error("Permission denied");
    };
    match services::pro_groups::list(
        &state.db,
        kind,
        (!user.user.is_admin()).then_some(&scope),
        q.page.unwrap_or(1),
        q.page_size.unwrap_or(50),
        q.name,
    )
    .await
    {
        Ok((total, rows)) => resp::no_store(resp::data_response(total, rows)),
        Err(error) => group_error(error),
    }
}

async fn save_group(
    state: AppState,
    user: RustClientUser,
    kind: i32,
    guid: Option<&str>,
    form: services::pro_groups::Change,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    match services::pro_groups::save(&state.db, user.user.id, kind, guid, form).await {
        Ok((id, name)) => {
            Json(json!({"success": true, "guid": id.to_string(), "name": name})).into_response()
        }
        Err(error) => group_error(error),
    }
}

pub async fn device_groups(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    list_groups(state, user, q, services::connection_rules::DEVICE_GROUP).await
}

pub async fn device_group_create(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(form): Json<services::pro_groups::Change>,
) -> Response {
    save_group(
        state,
        user,
        services::connection_rules::DEVICE_GROUP,
        None,
        form,
    )
    .await
}

pub async fn device_group_update(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(form): Json<services::pro_groups::Change>,
) -> Response {
    save_group(
        state,
        user,
        services::connection_rules::DEVICE_GROUP,
        Some(&guid),
        form,
    )
    .await
}

pub async fn device_group_delete(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let Some(row) = find_device_group_by_guidish(&state.db, &guid).await else {
        return resp::error("device group not found");
    };
    match services::group::device_group_delete(&state.db, row.id).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

pub async fn device_group_add_devices(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(ids): Json<Vec<String>>,
) -> Response {
    set_devices_group(state, user, guid, ids, true).await
}

pub async fn device_group_remove_devices(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(ids): Json<Vec<String>>,
) -> Response {
    set_devices_group(state, user, guid, ids, false).await
}

fn strategy_record(row: strategy::Model, admin: bool) -> Value {
    let mut record = json!(row);
    if !admin {
        // Raw client options can include proxy credentials.
        if let Some(object) = record.as_object_mut() {
            object.remove("config_options");
            object.remove("extra");
        }
    }
    record
}

pub async fn strategies(State(state): State<AppState>, user: RustClientUser) -> Response {
    if !global_access(&state, &user, pro_roles::STRATEGY_VIEW).await {
        return resp::error("Permission denied");
    }
    let Ok(rows) = strategy::Entity::find()
        .order_by_desc(strategy::Column::Id)
        .all(&state.db)
        .await
    else {
        return resp::error("Unable to load strategies");
    };
    let data = rows
        .into_iter()
        .map(|row| strategy_record(row, user.user.is_admin()))
        .collect::<Vec<_>>();
    resp::no_store(Json(data).into_response())
}

pub async fn strategy_detail(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    if !global_access(&state, &user, pro_roles::STRATEGY_VIEW).await {
        return resp::error("Permission denied");
    }
    match services::strategy::info_by_guid(&state.db, &guid).await {
        Ok(Some(row)) => {
            resp::no_store(Json(strategy_record(row, user.user.is_admin())).into_response())
        }
        _ => resp::error("strategy not found"),
    }
}

pub async fn strategy_status(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(enabled): Json<bool>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let row = match services::strategy::info_by_guid(&state.db, &guid).await {
        Ok(Some(row)) => row,
        _ => return resp::error("strategy not found"),
    };
    match services::strategy::set_status(&state.db, row, enabled).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

#[derive(Deserialize, Default)]
pub struct StrategyAssignPayload {
    #[serde(default)]
    pub strategy: Option<String>,
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub users: Vec<String>,
    #[serde(default)]
    pub groups: Vec<String>,
}

pub async fn strategy_assign(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(f): Json<StrategyAssignPayload>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let strategy_id = match f.strategy.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(guid) => match services::strategy::info_by_guid(&state.db, guid).await {
            Ok(Some(row)) => row.id,
            _ => return resp::error("strategy not found"),
        },
        None => 0,
    };
    let mut targets = std::collections::BTreeSet::new();
    for guid in f.peers {
        let Some(device) = find_peer_by_guidish(&state.db, &guid).await else {
            return resp::error("Device not found");
        };
        if device.id.trim().is_empty() {
            return resp::error("Invalid device ID");
        }
        targets.insert((strategy_assignment::TARGET_PEER, device.id));
    }
    for (kind, guids) in [
        (strategy_assignment::TARGET_USER, f.users),
        (strategy_assignment::TARGET_DEVICE_GROUP, f.groups),
    ] {
        for guid in guids {
            let Some(id) = guid.parse::<i32>().ok().filter(|id| *id > 0) else {
                return resp::error("Invalid strategy target");
            };
            targets.insert((kind, id.to_string()));
        }
    }
    match services::strategy::assign_batch(&state.db, strategy_id, targets).await {
        Ok(()) => Json(json!({ "success": true })).into_response(),
        Err(DbErr::Custom(message)) => resp::error(message),
        Err(DbErr::RecordNotFound(_)) => resp::error("Strategy or target not found"),
        Err(_) => resp::error("Unable to update strategy assignments"),
    }
}

pub async fn user_groups(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    list_groups(state, user, q, services::connection_rules::USER_GROUP).await
}

pub async fn user_group_create(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(form): Json<services::pro_groups::Change>,
) -> Response {
    save_group(
        state,
        user,
        services::connection_rules::USER_GROUP,
        None,
        form,
    )
    .await
}

pub async fn user_group_update(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(form): Json<services::pro_groups::Change>,
) -> Response {
    save_group(
        state,
        user,
        services::connection_rules::USER_GROUP,
        Some(&guid),
        form,
    )
    .await
}

pub async fn user_group_delete(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let Some(row) = find_user_group_by_guidish(&state.db, &guid).await else {
        return resp::error("user group not found");
    };
    match services::group::delete(&state.db, row.id).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

pub async fn user_group_add_users(
    State(state): State<AppState>,
    user: RustClientUser,
    Path(guid): Path<String>,
    Json(user_guids): Json<Vec<String>>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    match services::pro_groups::assign_users(&state.db, user.user.id, &guid, user_guids).await {
        Ok(()) => Json(json!({"success":true})).into_response(),
        Err(error) => group_error(error),
    }
}

#[derive(Deserialize, Default)]
pub struct UserCreateForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub group_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub note: String,
}

pub async fn user_create(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(f): Json<UserCreateForm>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    if !valid_user_create_form(&f) {
        return resp::error("ParamsError");
    }
    let group_id = if f.group_name.trim().is_empty() {
        1
    } else {
        match group::Entity::find()
            .filter(group::Column::Name.eq(f.group_name.trim()))
            .one(&state.db)
            .await
        {
            Ok(Some(row)) => row.id,
            _ => return resp::error("user group not found"),
        }
    };
    let model = user::Model {
        id: 0,
        username: f.name.trim().to_string(),
        email: f.email.trim().to_string(),
        password: f.password,
        nickname: String::new(),
        avatar: String::new(),
        group_id,
        is_admin: Some(false),
        status: user::STATUS_ENABLE,
        must_change_password: false,
        tfa_secret: String::new(),
        tfa_enabled: false,
        tfa_enforced: false,
        email_verification_enabled: false,
        login_device_verification_enabled: false,
        remark: f.note,
        created_at: None,
        updated_at: None,
    };
    match services::user::create(&state.db, model).await {
        Ok(row) => {
            Json(json!({ "guid": row.id.to_string(), "name": row.username })).into_response()
        }
        Err(e) => resp::error(e),
    }
}

fn valid_user_create_form(f: &UserCreateForm) -> bool {
    !f.name.trim().is_empty() && !f.password.trim().is_empty()
}

#[derive(Deserialize, Default)]
pub struct UserInviteForm {
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub group_name: String,
    #[serde(default)]
    pub note: String,
}

pub async fn user_invite(
    State(state): State<AppState>,
    user: RustClientUser,
    AcceptLang(lang): AcceptLang,
    ClientIp(ip): ClientIp,
    audit: AuditContext,
    Json(f): Json<UserInviteForm>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    match invite(&state, &lang, &ip, &audit, f).await {
        Ok(data) => Json(data).into_response(),
        Err(key) => resp::error(state.tr(&lang, key)),
    }
}

pub(crate) async fn console_invite(
    State(state): State<AppState>,
    _admin: AdminUser,
    AcceptLang(lang): AcceptLang,
    ClientIp(ip): ClientIp,
    audit: AuditContext,
    Json(f): Json<UserInviteForm>,
) -> Response {
    match invite(&state, &lang, &ip, &audit, f).await {
        Ok(data) => resp::success(data),
        Err(key) => resp::fail(101, state.tr(&lang, key)),
    }
}

async fn invite(
    state: &AppState,
    lang: &str,
    ip: &str,
    audit: &AuditContext,
    f: UserInviteForm,
) -> Result<Value, &'static str> {
    let username = services::user::format_username(f.name.trim());
    if !(2..=128).contains(&username.len()) || username.chars().any(char::is_control) {
        return Err("InviteInvalidName");
    }
    let email = f.email.trim().to_owned();
    services::login_security::validate_invitation(&state.db, &email).await?;
    let group_id = if f.group_name.trim().is_empty() {
        1
    } else {
        let matches = group::Entity::find()
            .filter(group::Column::Name.eq(f.group_name.trim()))
            .limit(2)
            .all(&state.db)
            .await
            .map_err(|_| "OperationFailed")?;
        let [row] = matches.as_slice() else {
            return Err("InviteUnknownGroup");
        };
        row.id
    };
    let model = user::Model {
        id: 0,
        username,
        email,
        password: crate::support::random::random_string(48),
        nickname: String::new(),
        avatar: String::new(),
        group_id,
        is_admin: Some(false),
        status: user::STATUS_ENABLE,
        must_change_password: true,
        tfa_secret: String::new(),
        tfa_enabled: false,
        tfa_enforced: false,
        email_verification_enabled: false,
        login_device_verification_enabled: false,
        remark: f.note,
        created_at: None,
        updated_at: None,
    };
    let row = services::user::create(&state.db, model).await.map_err(|error| {
        if error == "UsernameExists" { "InviteAlreadyExists" } else { "OperationFailed" }
    })?;
    audit.subject(row.id);
    services::login_security::invite_user(&state.db, &row, ip, lang)
        .await
        .map_err(|_| "InviteDeliveryFailed")?;
    Ok(json!({ "guid": row.id.to_string(), "name": row.username, "delivered": true }))
}

#[derive(Deserialize, Default)]
pub struct UserGuidListForm {
    #[serde(default)]
    pub user_guids: Vec<String>,
    #[serde(default)]
    pub enforce: Option<bool>,
    #[serde(default)]
    pub url: String,
    #[serde(default, rename = "type")]
    pub verification_type: String,
}

pub async fn user_tfa_enforce(
    State(state): State<AppState>,
    user: RustClientUser,
    audit: AuditContext,
    Json(f): Json<UserGuidListForm>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let Some(enforce) = f.enforce else {
        return resp::error("Specify the TOTP enforcement setting");
    };
    let change = services::login_security::VerificationChange::EnforceTotp(enforce);
    verification_batch(&state, &user, &audit, f.user_guids, change).await
}

pub async fn user_disable_login_verification(
    State(state): State<AppState>,
    user: RustClientUser,
    audit: AuditContext,
    Json(f): Json<UserGuidListForm>,
) -> Response {
    use services::login_security::VerificationChange;
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let change = match f.verification_type.as_str() {
        "email" => VerificationChange::DisableEmail,
        "2fa" => {
            audit.management("login_security.reset_totp");
            VerificationChange::ResetTotp
        }
        _ => return resp::error("Unsupported verification type"),
    };
    verification_batch(&state, &user, &audit, f.user_guids, change).await
}

async fn verification_batch(
    state: &AppState,
    user: &RustClientUser,
    audit: &AuditContext,
    guids: Vec<String>,
    change: services::login_security::VerificationChange,
) -> Response {
    let mut ids = std::collections::BTreeSet::new();
    for guid in guids {
        let Some(id) = guid.parse::<i32>().ok().filter(|id| *id > 0) else {
            return resp::error("Invalid user GUID");
        };
        ids.insert(id);
    }
    if ids.is_empty() {
        return resp::error("No users specified");
    }
    if let Some(id) = ids.first().filter(|_| ids.len() == 1) {
        audit.subject(*id);
    }
    match services::login_security::change_verification(
        &state.db, user.user.id, &user.token, &ids, change,
    ).await {
        Ok(()) => Json(json!({ "success": true })).into_response(),
        Err(DbErr::Custom(message)) => resp::error(message),
        Err(_) => resp::error("Unable to update verification"),
    }
}

pub async fn user_force_logout(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(f): Json<UserGuidListForm>,
) -> Response {
    if !user.user.is_admin() {
        return resp::error("Permission denied");
    }
    let mut ids = vec![];
    for guid in f.user_guids {
        let Some(row) = find_user_by_guidish(&state.db, &guid).await else {
            return resp::error(format!("user not found: {guid}"));
        };
        ids.push(row.id);
    }
    match services::user::delete_tokens_by_user_ids(&state.db, &ids).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

pub async fn user_disable(
    State(state): State<AppState>,
    admin: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    set_user_status(state, admin, guid, user::STATUS_DISABLED).await
}

pub async fn user_enable(
    State(state): State<AppState>,
    admin: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    set_user_status(state, admin, guid, user::STATUS_ENABLE).await
}

pub async fn user_delete(
    State(state): State<AppState>,
    admin: RustClientUser,
    Path(guid): Path<String>,
) -> Response {
    if !admin.user.is_admin() {
        return resp::error("Permission denied");
    }
    let Some(row) = find_user_by_guidish(&state.db, &guid).await else {
        return resp::error("user not found");
    };
    match services::user::delete(&state.db, &row).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e),
    }
}

impl ProPageQuery {
    fn audit_search(self, alarm: bool) -> Result<services::audit::ScriptSearch, &'static str> {
        let created_at = self
            .created_at
            .as_deref()
            .map(|start| NaiveDateTime::parse_from_str(start, "%Y-%m-%d %H:%M:%S%.f"))
            .transpose()
            .map_err(|_| "Invalid created_at")?;
        let remote = self.remote.or(self.id);
        Ok(services::audit::ScriptSearch {
            page: self.page.unwrap_or_default(),
            page_size: self.page_size.unwrap_or_default(),
            target: if alarm {
                self.device.or(remote)
            } else {
                remote
            },
            created_at,
        })
    }
}

fn dated_audit(row: &impl Serialize, created_at: Option<NaiveDateTime>, admin: bool) -> Value {
    let mut record = json!(row);
    if !admin {
        if let Some(object) = record.as_object_mut() {
            for key in ["session_id", "uuid", "nonce", "conn_audit_ref"] {
                object.remove(key);
            }
        }
    }
    record["created_at"] = json!(created_at.map(|t| t.and_utc().timestamp()));
    record
}

pub async fn audits_conn(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    if !global_access(&state, &user, pro_roles::AUDIT_VIEW).await {
        return resp::error("Permission denied");
    }
    let conn_type = q.conn_type;
    let search = match q.audit_search(false) {
        Ok(search) => search,
        Err(msg) => return resp::error(msg),
    };
    match services::audit::conn_list(&state.db, search, conn_type).await {
        Ok(r) => {
            let rows = r
                .list
                .iter()
                .map(|row| {
                    let mut record = dated_audit(row, row.created_at, user.user.is_admin());
                    record["remote"] = json!(row.peer_id);
                    if !row.from_peer.is_empty() {
                        record["conn_type"] = json!(row.r#type);
                    }
                    record["end_time"] = json!((row.close_time > 0).then_some(row.close_time));
                    record
                })
                .collect::<Vec<_>>();
            resp::no_store(resp::data_response(r.total, rows))
        }
        Err(_) => resp::error("Unable to load connection audit records"),
    }
}

pub async fn audits_file(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    if !global_access(&state, &user, pro_roles::AUDIT_VIEW).await {
        return resp::error("Permission denied");
    }
    let search = match q.audit_search(false) {
        Ok(search) => search,
        Err(msg) => return resp::error(msg),
    };
    match services::audit::file_list(&state.db, search).await {
        Ok(r) => {
            let rows = r
                .list
                .iter()
                .map(|row| {
                    let mut record = dated_audit(row, row.created_at, user.user.is_admin());
                    record["remote"] = json!(row.peer_id);
                    record
                })
                .collect::<Vec<_>>();
            resp::no_store(resp::data_response(r.total, rows))
        }
        Err(_) => resp::error("Unable to load file audit records"),
    }
}

pub async fn audits_alarm(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<ProPageQuery>,
) -> Response {
    if !global_access(&state, &user, pro_roles::AUDIT_VIEW).await {
        return resp::error("Permission denied");
    }
    let search = match q.audit_search(true) {
        Ok(search) => search,
        Err(msg) => return resp::error(msg),
    };
    match services::audit_alarm::list(&state.db, search).await {
        Ok(r) => {
            let rows = r
                .list
                .iter()
                .map(|row| {
                    let mut record = dated_audit(row, row.created_at, user.user.is_admin());
                    record["device"] = json!(row.id);
                    record
                })
                .collect::<Vec<_>>();
            resp::no_store(resp::data_response(r.total, rows))
        }
        Err(_) => resp::error("Unable to load alarm audit records"),
    }
}

#[derive(FromQueryResult)]
struct ConsoleAuditRow {
    #[sea_orm(nested)]
    audit: console_audit::Model,
    operator: Option<String>,
}

impl ConsoleAuditRow {
    fn script_record(self) -> Value {
        let row = self.audit;
        let mut record = json!({
            "id": row.id,
            "operator": self.operator.unwrap_or_default(),
            "actor_id": row.actor_id,
            "subject_id": row.subject_id,
            "created_at": row.created_at.and_utc().timestamp(),
            "action": row.action,
            "result": row.result,
        });
        // Some native operations have no exact counterpart in res/audits.py.
        let (typ, iop) = match row.action.as_str() {
            "roles.user_group" | "roles.device_group" => (0, None),
            "user_groups.create" | "device_groups.create" => (0, Some(1)),
            "user_groups.delete" | "device_groups.delete" => (0, Some(4)),
            "user_groups.update" | "device_groups.update" => (0, Some(10)),
            "users.create" => (1, Some(2)),
            "users.enable" => (1, Some(6)),
            "users.disable" => (1, Some(7)),
            "users.update" => (1, Some(11)),
            "users.delete" => (1, Some(13)),
            "users.invite" | "delegation.user_status" => (1, None),
            "devices.create" => (2, Some(3)),
            "devices.disconnect_requested" => (2, Some(5)),
            "devices.enable" => (2, Some(8)),
            "devices.disable" => (2, Some(9)),
            "devices.update" => (2, Some(12)),
            "devices.delete" => (2, Some(14)),
            "address_book.create" => (3, Some(15)),
            "address_book.delete" => (3, Some(16)),
            "address_book.update" => (3, None),
            "address_book.rename" => (3, Some(17)),
            "address_book.trash_delete" => (3, Some(18)),
            "address_book.trash_clear" => (3, Some(19)),
            "address_book.grant_create" => (3, Some(20)),
            "address_book.grant_delete" => (3, Some(21)),
            "address_book.grant_update" => (3, Some(22)),
            _ => return record,
        };
        record["typ"] = json!(typ);
        if let Some(code) = iop {
            record["iop"] = json!(code);
        }
        record
    }
}

pub async fn audits_console(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(mut q): Query<ProPageQuery>,
) -> Response {
    if !global_access(&state, &user, pro_roles::AUDIT_VIEW).await {
        return resp::error("Permission denied");
    }
    let operator = q.operator.take();
    let search = match q.audit_search(false) {
        Ok(search) => search,
        Err(msg) => return resp::error(msg),
    };
    let (page, size) = services::paginate(search.page, search.page_size.min(100));
    let mut query = console_audit::Entity::find()
        .join(
            JoinType::LeftJoin,
            console_audit::Entity::belongs_to(user::Entity)
                .from(console_audit::Column::ActorId)
                .to(user::Column::Id)
                .into(),
        )
        .column_as(user::Column::Username, "operator");
    if let Some(pattern) = operator.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        query = match pattern {
            "-" => query.filter(
                Condition::any()
                    .add(user::Column::Username.is_null())
                    .add(user::Column::Username.eq("")),
            ),
            _ if pattern.contains('%') => query.filter(user::Column::Username.like(pattern)),
            _ => query.filter(user::Column::Username.contains(pattern)),
        };
    }
    if let Some(time) = search.created_at {
        query = query.filter(console_audit::Column::CreatedAt.gte(time));
    }
    let Ok(total) = query.clone().count(&state.db).await else {
        return resp::error("Unable to count Console audit records");
    };
    match query
        .order_by_desc(console_audit::Column::CreatedAt)
        .order_by_desc(console_audit::Column::Id)
        .offset((page - 1) * size)
        .limit(size)
        .into_model::<ConsoleAuditRow>()
        .all(&state.db)
        .await
    {
        Ok(rows) => resp::no_store(resp::data_response(
            total as i64,
            rows.into_iter()
                .map(ConsoleAuditRow::script_record)
                .collect::<Vec<_>>(),
        )),
        Err(_) => resp::error("Unable to load Console audit records"),
    }
}

fn scoped_write(result: Result<(), DbErr>) -> Response {
    match result {
        Ok(()) => Json(json!({"success": true})).into_response(),
        Err(DbErr::Custom(_)) => resp::error("Permission denied"),
        Err(error) => {
            tracing::warn!(%error, "Delegated operation failed");
            resp::error("Unable to complete operation")
        }
    }
}

async fn set_device_status(
    state: AppState,
    user: RustClientUser,
    guid: String,
    status: i32,
) -> Response {
    if !user.user.is_admin() {
        return scoped_write(
            pro_roles::edit_device(
                &state.db,
                user.user.id,
                &user.token,
                &guid,
                pro_roles::DeviceEdit::Status(status),
            )
            .await,
        );
    }
    let Some(p) = find_peer_by_guidish(&state.db, &guid).await else {
        return resp::error("device not found");
    };
    let mut am: peer::ActiveModel = p.into();
    am.status = Set(status);
    am.updated_at = Set(services::now());
    match am.update(&state.db).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

async fn set_user_status(
    state: AppState,
    admin: RustClientUser,
    guid: String,
    status: i32,
) -> Response {
    if !admin.user.is_admin() {
        return scoped_write(
            pro_roles::set_user_status(&state.db, admin.user.id, &admin.token, &guid, status).await,
        );
    }
    let Some(mut row) = find_user_by_guidish(&state.db, &guid).await else {
        return resp::error("user not found");
    };
    row.status = status;
    match services::user::update(&state.db, &row).await {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => resp::error(e),
    }
}

async fn set_devices_group(
    state: AppState,
    user: RustClientUser,
    guid: String,
    ids: Vec<String>,
    assign: bool,
) -> Response {
    match services::pro_groups::assign_devices(
        &state.db,
        &user.user,
        &user.token,
        &guid,
        ids,
        assign,
    )
    .await
    {
        Ok(()) => Json(json!({"success":true})).into_response(),
        Err(error) => group_error(error),
    }
}

async fn assign_device_value(
    state: &AppState,
    p: peer::Model,
    assign_type: &str,
    value: &str,
) -> Result<(), String> {
    match assign_type {
        "user_name" => {
            let user = services::user::info_by_username(&state.db, value)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("user not found: {value}"))?;
            update_peer(p, &state.db, |am| am.user_id = Set(user.id)).await
        }
        "device_group_name" => {
            let group = services::group::device_group_info_by_name(&state.db, value)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("device group not found: {value}"))?;
            update_peer(p, &state.db, |am| am.group_id = Set(group.id)).await
        }
        "strategy_name" => {
            services::strategy::assign_peer_by_strategy_name(&state.db, &p.id, value)
                .await
                .map_err(|e| e.to_string())
        }
        "note" => update_peer(p, &state.db, |am| am.alias = Set(value.to_string())).await,
        "device_username" => {
            update_peer(p, &state.db, |am| am.username = Set(value.to_string())).await
        }
        "device_name" => update_peer(p, &state.db, |am| am.hostname = Set(value.to_string())).await,
        "ab" => assign_address_book_value(state, &p, value).await,
        _ => Err("invalid assignment type".to_string()),
    }
}

async fn update_peer<F>(p: peer::Model, db: &DatabaseConnection, change: F) -> Result<(), String>
where
    F: FnOnce(&mut peer::ActiveModel),
{
    let mut am: peer::ActiveModel = p.into();
    change(&mut am);
    am.updated_at = Set(services::now());
    am.update(db).await.map_err(|e| e.to_string())?;
    Ok(())
}

async fn assign_address_book_value(
    state: &AppState,
    p: &peer::Model,
    value: &str,
) -> Result<(), String> {
    let parts: Vec<&str> = value.split(',').collect();
    let collection_name = parts.first().map(|s| s.trim()).unwrap_or("");
    if collection_name.is_empty() {
        return Err("address book name is required".to_string());
    }
    let user_id = if p.user_id > 0 { p.user_id } else { 1 };
    let collection = match services::address_book::collection_info_by_user_and_name(
        &state.db,
        user_id,
        collection_name,
    )
    .await
    .map_err(|e| e.to_string())?
    {
        Some(collection) => collection,
        None => services::address_book::create_collection(&state.db, user_id, collection_name)
            .await
            .map_err(|e| e.to_string())?,
    };
    let mut ab = services::address_book::from_peer(p);
    ab.user_id = user_id;
    ab.collection_id = collection.id;
    if let Some(alias) = parts.get(2).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        ab.alias = alias.to_string();
    }
    if let Some(password) = parts.get(3).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        ab.password = password.to_string();
    }
    if let Some(note) = parts.get(4).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if ab.alias.is_empty() {
            ab.alias = note.to_string();
        }
    }
    if let Some(existing) = services::address_book::info_by_user_id_and_id_and_cid(
        &state.db,
        user_id,
        &ab.id,
        collection.id,
    )
    .await
    .map_err(|e| e.to_string())?
    {
        ab.row_id = existing.row_id;
        services::address_book::update_all(&state.db, ab)
            .await
            .map_err(|e| e.to_string())
    } else {
        services::address_book::create(&state.db, ab)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

async fn find_peer_by_guidish(db: &DatabaseConnection, guid: &str) -> Option<peer::Model> {
    if guid.trim().is_empty() {
        return None;
    }
    if let Ok(row_id) = guid.parse::<i32>() {
        if let Ok(Some(row)) = services::peer::info_by_row_id(db, row_id).await {
            return Some(row);
        }
    }
    if let Ok(Some(row)) = peer::Entity::find()
        .filter(peer::Column::Guid.eq(guid))
        .one(db)
        .await
    {
        return Some(row);
    }
    services::peer::find_by_id(db, guid).await.ok().flatten()
}

async fn find_user_by_guidish(db: &DatabaseConnection, guid: &str) -> Option<user::Model> {
    let id = guid.parse::<i32>().ok()?;
    services::user::info_by_id(db, id).await.ok().flatten()
}

async fn find_device_group_by_guidish(
    db: &DatabaseConnection,
    guid: &str,
) -> Option<device_group::Model> {
    let id = guid.parse::<i32>().ok()?;
    services::group::device_group_info_by_id(db, id)
        .await
        .ok()
        .flatten()
}

async fn find_user_group_by_guidish(db: &DatabaseConnection, guid: &str) -> Option<group::Model> {
    let id = guid.parse::<i32>().ok()?;
    services::group::info_by_id(db, id).await.ok().flatten()
}

fn peer_guid(p: &peer::Model) -> String {
    if p.guid.trim().is_empty() {
        p.row_id.to_string()
    } else {
        p.guid.clone()
    }
}

#[derive(FromQueryResult)]
struct DeviceRow {
    #[sea_orm(nested)]
    device: peer::Model,
    user_name: Option<String>,
    group_name: Option<String>,
    device_group_name: Option<String>,
}

fn device_filter(
    backend: DatabaseBackend,
    column: impl ColumnTrait,
    pattern: Option<&str>,
    group: bool,
) -> Option<Condition> {
    use sea_orm::sea_query::{Alias, Expr, Func};
    let pattern = pattern.map(str::trim).filter(|p| !p.is_empty())?;
    if pattern == "-" {
        return Some(
            Condition::any()
                .add(column.is_null())
                .add(services::exact_device_id_eq(backend, column, "")),
        );
    }
    if group && !pattern.contains('%') {
        return Some(services::exact_device_id_eq(backend, column, pattern));
    }
    // The scripts use % around a case-sensitive literal, not SQL wildcards.
    let needle = pattern.trim_matches('%');
    if needle.is_empty() {
        return None;
    }
    let function = match backend {
        DatabaseBackend::Postgres => "STRPOS",
        _ => "INSTR",
    };
    let position = Func::cust(Alias::new(function))
        .arg(services::exact_device_id(backend, column.as_column_ref()))
        .arg(Expr::val(needle));
    Some(Condition::all().add(Expr::expr(position).gt(0)))
}

fn iso_from_unix(ts: i64) -> String {
    match Utc.timestamp_opt(ts.max(0), 0).single() {
        Some(dt) => dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        None => "1970-01-01T00:00:00.000Z".to_string(),
    }
}

#[allow(dead_code)]
fn naive_to_unix(ts: Option<NaiveDateTime>) -> i64 {
    ts.map(|ts| ts.and_utc().timestamp()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pro_page_query_accepts_script_pagination_aliases() {
        let q: ProPageQuery = serde_json::from_value(json!({
            "current": 3,
            "pageSize": 7,
            "device_name": "workstation"
        }))
        .unwrap();

        assert_eq!(q.page, Some(3));
        assert_eq!(q.page_size, Some(7));
        assert_eq!(q.device_name.as_deref(), Some("workstation"));
    }

    #[test]
    fn pro_page_query_keeps_native_page_field() {
        let q: ProPageQuery = serde_json::from_value(json!({
            "page": 2,
            "pageSize": 25,
            "group_name": "ops"
        }))
        .unwrap();

        assert_eq!(q.page, Some(2));
        assert_eq!(q.page_size, Some(25));
        assert_eq!(q.group_name.as_deref(), Some("ops"));
    }

    #[test]
    fn pro_user_create_accepts_official_script_payload_without_email() {
        let f: UserCreateForm = serde_json::from_value(json!({
            "name": "script-user",
            "password": "secret",
            "group_name": "ops",
            "note": "created by users.py"
        }))
        .unwrap();

        assert!(valid_user_create_form(&f));
        assert!(f.email.is_empty());
    }

    #[test]
    fn pro_user_create_rejects_missing_password() {
        let f: UserCreateForm = serde_json::from_value(json!({
            "name": "script-user",
            "group_name": "ops"
        }))
        .unwrap();

        assert!(!valid_user_create_form(&f));
    }
}
