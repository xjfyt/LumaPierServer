//! RustDesk PC-client API (`/api/*`), ports of `http/controller/api/*.go`.

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Duration, Utc};
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, DatabaseTransaction, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, QueryTrait, Set,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

use entity::{
    address_book, address_book_collection, address_book_collection_rule, deployment_event,
    deployment_token, group, login_log, peer, user,
};

use crate::http::middleware::{AcceptLang, AddressBookUser, ClientIp, DeploymentAuth, RustClientUser};
use crate::http::payloads::*;
use crate::http::response as resp;
use crate::services;
use crate::state::AppState;

// ---------- index ----------

pub async fn index() -> Response {
    resp::success("Hello Gwen")
}

pub async fn version(State(state): State<AppState>) -> Response {
    resp::success(state.version.as_str())
}

pub(crate) fn request_public_base(headers: &HeaderMap, state: &AppState) -> String {
    let host = first_header_value(headers, "x-forwarded-host")
        .or_else(|| forwarded_header_part(headers, "host"))
        .or_else(|| first_header_value(headers, "host"));
    let Some(host) = host else {
        return state
            .config
            .rustdesk
            .api_server
            .trim_end_matches('/')
            .to_string();
    };
    let proto = first_header_value(headers, "x-forwarded-proto")
        .or_else(|| forwarded_header_part(headers, "proto"))
        .or_else(|| cf_visitor_scheme(headers))
        .unwrap_or_else(|| {
            if state.config.rustdesk.api_server.starts_with("https://") {
                "https".to_string()
            } else {
                "http".to_string()
            }
        });
    format!("{}://{}", proto.trim_end_matches(':'), host)
}

fn first_header_value(headers: &HeaderMap, key: &str) -> Option<String> {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn forwarded_header_part(headers: &HeaderMap, part: &str) -> Option<String> {
    let raw = headers.get("forwarded")?.to_str().ok()?;
    for segment in raw.split(',') {
        for item in segment.split(';') {
            let Some((key, value)) = item.trim().split_once('=') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case(part) {
                let value = value.trim().trim_matches('"');
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

fn cf_visitor_scheme(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("cf-visitor")?.to_str().ok()?;
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| {
            v.get("scheme")
                .and_then(|scheme| scheme.as_str())
                .map(str::to_string)
        })
        .filter(|v| !v.trim().is_empty())
}

#[derive(Deserialize, Default)]
pub struct HeartbeatForm {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub ver: i64,
    #[serde(default)]
    pub conns: Option<Vec<i64>>,
    #[serde(default)]
    pub modified_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct HeartbeatStrategy {
    #[serde(default)]
    config_options: HashMap<String, String>,
    #[serde(default)]
    extra: HashMap<String, String>,
    translate_mode: bool,
}

pub async fn heartbeat(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    let info: HeartbeatForm = match serde_json::from_str(&body) {
        Ok(info) => info,
        Err(e) => return Json(json!({ "error": e.to_string() })).into_response(),
    };
    let rustdesk_id = resolve_heartbeat_rustdesk_id(&info.id, &info.uuid);
    if rustdesk_id.is_empty() {
        return Json(json!({ "error": "missing id" })).into_response();
    }
    if let Err(response) =
        super::security::authorize_report(&state, &headers, &rustdesk_id, &info.uuid).await
    {
        return response.into_response();
    }
    let peer = match services::peer::find_by_id(&state.db, &rustdesk_id).await {
        Ok(peer) => peer,
        Err(e) => {
            tracing::warn!("failed to query heartbeat peer {rustdesk_id}: {e}");
            None
        }
    };
    if let Some(p) = &peer {
        if Utc::now().timestamp() - p.last_online_time >= 30 {
            let am = peer::ActiveModel {
                row_id: Set(p.row_id),
                last_online_time: Set(Utc::now().timestamp()),
                ..Default::default()
            };
            let _ = services::peer::update(&state.db, am).await;
        }
        services::webhook::spawn_device_seen(state.db.clone(), p.clone());
    }
    let disconnect_key = heartbeat_disconnect_key(&info.uuid, &rustdesk_id);
    // Stock RustDesk omits `conns` when the last session ends.
    let conns = info.conns.as_deref().unwrap_or_default();
    if let Err(e) =
        services::active_connection::sync_for_device(&state.db, &rustdesk_id, &info.uuid, conns).await
    {
        tracing::warn!("failed to sync active connections: {e}");
    }
    state
        .disconnect_store
        .remove_disconnected(&disconnect_key, conns);

    let mut modified_at = info.modified_at;
    let mut strategy = resolve_capability(&normalize_reported_version(&info.version, info.ver));
    if let Some(p) = &peer {
        match services::strategy::effective_for_peer(&state.db, p).await {
            Ok(effective) => {
                if let Some(effective) = &effective {
                    strategy.extra.extend(effective.extra.clone());
                }
                match services::strategy::options_for_delivery(
                    &state.db, p, effective.as_ref(), info.modified_at,
                )
                .await
                {
                    Ok(Some((revision, options))) => {
                        modified_at = revision;
                        strategy.config_options = options;
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!("failed to prepare strategy for {}: {e}", p.id),
                }
            }
            Err(e) => tracing::warn!("failed to resolve strategy for {}: {e}", p.id),
        }
    }

    let mut res = json!({
        "modified_at": modified_at,
        // Leave a second reporting opportunity within the presence window.
        "max_idle_seconds": services::overview::ONLINE_WINDOW_SECONDS / 2,
        "strategy": strategy,
    });
    if let Some(p) = &peer {
        if p.force_sysinfo_refresh {
            res["sysinfo"] = json!(true);
            let am = peer::ActiveModel {
                row_id: Set(p.row_id),
                force_sysinfo_refresh: Set(false),
                ..Default::default()
            };
            if let Err(e) = services::peer::update(&state.db, am).await {
                tracing::warn!("failed to clear sysinfo refresh flag for {}: {e}", p.id);
            }
        }
    }
    let disconnect = state.disconnect_store.pending(&disconnect_key);
    if !disconnect.is_empty() {
        res["disconnect"] = json!(disconnect);
    }
    Json(res).into_response()
}

fn resolve_heartbeat_rustdesk_id(id: &str, uuid: &str) -> String {
    if !id.is_empty() {
        id.to_string()
    } else {
        uuid.to_string()
    }
}

fn heartbeat_disconnect_key(uuid: &str, rustdesk_id: &str) -> String {
    if !uuid.is_empty() {
        uuid.to_string()
    } else {
        rustdesk_id.to_string()
    }
}

fn normalize_reported_version(version: &str, ver: i64) -> String {
    if !version.is_empty() {
        version.to_string()
    } else if ver > 0 {
        ver.to_string()
    } else {
        String::new()
    }
}

fn resolve_capability(version: &str) -> HeartbeatStrategy {
    let translate_mode = version_gte(version, "1.4.6");
    let mut extra = HashMap::new();
    extra.insert("translate_mode".to_string(), translate_mode.to_string());
    HeartbeatStrategy {
        config_options: HashMap::new(),
        extra,
        translate_mode,
    }
}

fn version_gte(version: &str, target: &str) -> bool {
    let version = parse_version(version);
    let target = parse_version(target);
    for i in 0..3 {
        if version[i] > target[i] {
            return true;
        }
        if version[i] < target[i] {
            return false;
        }
    }
    true
}

fn parse_version(version: &str) -> [i64; 3] {
    let version = version.trim().trim_start_matches('v');
    let mut parsed = [0; 3];
    for (i, part) in version.split('.').take(3).enumerate() {
        let Ok(n) = part.parse::<i64>() else {
            return [0; 3];
        };
        parsed[i] = n;
    }
    parsed
}

#[cfg(test)]
mod heartbeat_tests {
    use super::*;

    #[tokio::test]
    async fn stock_heartbeat_without_conns_clears_the_device_snapshot() {
        use sea_orm::{ConnectionTrait, Database, Schema};

        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        for table in [
            schema.create_table_from_entity(peer::Entity),
            schema.create_table_from_entity(entity::active_connection::Entity),
        ] {
            db.execute(backend.build(&table)).await.unwrap();
        }
        let state = super::deployment_tests::test_state(db.clone());
        let response = heartbeat(
            State(state.clone()),
            HeaderMap::new(),
            json!({"id":"peer-1","uuid":"uuid-1","conns":[42]}).to_string(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(services::active_connection::count(&db).await.unwrap(), 1);
        state.disconnect_store.add_pending("uuid-1", &[42]);
        let response = heartbeat(
            State(state.clone()),
            HeaderMap::new(),
            json!({"id":"peer-1","uuid":"uuid-1"}).to_string(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(services::active_connection::count(&db).await.unwrap(), 0);
        assert!(state.disconnect_store.pending("uuid-1").is_empty());
    }

    #[test]
    fn heartbeat_id_prefers_id_and_falls_back_to_uuid() {
        assert_eq!(
            resolve_heartbeat_rustdesk_id("182921366", "u-1"),
            "182921366"
        );
        assert_eq!(resolve_heartbeat_rustdesk_id("", "u-1"), "u-1");
    }

    #[test]
    fn heartbeat_version_prefers_string_and_falls_back_to_numeric_ver() {
        assert_eq!(normalize_reported_version("1.4.6", 1002070), "1.4.6");
        assert_eq!(normalize_reported_version("", 10604), "10604");
        assert_eq!(normalize_reported_version("", 0), "");
    }

    #[test]
    fn heartbeat_disconnect_key_prefers_uuid_and_falls_back_to_rustdesk_id() {
        assert_eq!(heartbeat_disconnect_key("uuid-1", "182921366"), "uuid-1");
        assert_eq!(heartbeat_disconnect_key("", "182921366"), "182921366");
    }

    #[test]
    fn heartbeat_capability_enables_translate_mode_from_1_4_6() {
        assert!(!resolve_capability("1.4.5").translate_mode);
        assert!(resolve_capability("1.4.6").translate_mode);
        assert!(resolve_capability("v1.4.7").translate_mode);
    }

    #[test]
    fn public_base_helpers_parse_proxy_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-host", "console.example.com".parse().unwrap());
        headers.insert("cf-visitor", r#"{"scheme":"https"}"#.parse().unwrap());
        assert_eq!(
            first_header_value(&headers, "x-forwarded-host").as_deref(),
            Some("console.example.com")
        );
        assert_eq!(cf_visitor_scheme(&headers).as_deref(), Some("https"));
    }

    #[test]
    fn forwarded_header_part_ignores_unrelated_segments() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "forwarded",
            r#"for=192.0.2.1;proto=https;host="console.example.com""#
                .parse()
                .unwrap(),
        );
        assert_eq!(
            forwarded_header_part(&headers, "host").as_deref(),
            Some("console.example.com")
        );
        assert_eq!(
            forwarded_header_part(&headers, "proto").as_deref(),
            Some("https")
        );
    }
}

// ---------- login ----------

#[derive(Deserialize, Default)]
pub struct DeviceInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub os: String,
    #[serde(default, rename = "type")]
    pub r#type: String,
}

#[derive(Deserialize, Default)]
pub struct LoginForm {
    #[serde(default, rename = "autoLogin")]
    pub auto_login: bool,
    #[serde(default, rename = "deviceInfo")]
    pub device_info: DeviceInfo,
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "type")]
    pub r#type: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default, rename = "verificationCode")]
    pub verification_code: String,
    #[serde(default, rename = "tfaCode")]
    pub tfa_code: String,
    #[serde(default)]
    pub secret: String,
}

pub async fn login(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    audit: super::security_audit::AuditContext,
    Json(mut form): Json<LoginForm>,
) -> Response {
    let avatar_base_url = request_public_base(&headers, &state);
    if state.config.app.disable_pwd_login && form.secret.trim().is_empty() {
        audit.decision("password", "rejected", "password_login_disabled");
        return resp::error(state.tr(&lang, "PwdLoginDisabled"));
    }
    if state.limiter.check_security_status(&ip).0 {
        audit.decision("login", "rejected", "source_banned");
        return resp::error(state.tr(&lang, "LoginBanned"));
    }
    if !form.secret.trim().is_empty() {
        let verified = match services::login_security::verify_login_challenge(
            &state.db,
            &state.config,
            &form.secret,
            Some(&form.verification_code),
            Some(&form.tfa_code),
            services::login_security::ChallengeAudience::Native,
        )
        .await
        {
            Ok(result) => result,
            Err(e) => {
                audit.decision("challenge", "rejected", "challenge_invalid");
                state.limiter.record_failed_attempt(&ip);
                return resp::error(state.tr(&lang, &e));
            }
        };
        let user = verified.account;
        let device = verified.device;
        let method = super::admin::challenge_method(verified.federated, verified.kind);
        audit.subject(user.id);
        if !user.is_enabled() {
            audit.decision(method, "rejected", "account_disabled");
            return resp::error(state.tr(&lang, "UserDisabled"));
        }
        let ut = match services::user::login_with_binding(
            &state.db,
            &state.jwt,
            &state.config,
            &user,
            services::user::LoginEvent {
                proof: verified.kind.into(),
                client: device.client_type,
                device_id: device.id,
                uuid: device.uuid,
                ip,
                login_type: if verified.federated {
                    login_log::TYPE_OAUTH
                } else {
                    login_log::TYPE_ACCOUNT
                }
                .to_owned(),
                platform: device.os,
            },
            verified.oauth_binding_id,
        )
        .await
        {
            Ok(ut) => ut,
            Err(_) => {
                audit.decision(method, "rejected", "session_issue_denied");
                return resp::error(state.tr(&lang, "OperationFailed"));
            }
        };
        return client_session_response(&audit, method, &user, ut, &avatar_base_url);
    }
    if !(2..=256).contains(&form.username.len()) || form.password.len() < 4 {
        audit.decision("password", "rejected", "invalid_input");
        state.limiter.record_failed_attempt(&ip);
        return resp::error(state.tr(&lang, "ParamsError"));
    }
    if !state.limiter.reserve_password_attempt(&ip, &form.username) {
        audit.decision("password", "rejected", "rate_limited");
        return resp::error(state.tr(&lang, "LoginBanned"));
    }
    let user = match services::user::info_by_username_password(
        &state.db,
        &state.config,
        &form.username,
        &form.password,
    )
    .await
    {
        Ok(Some(u)) => u,
        Ok(None) => {
            audit.decision("password", "rejected", "invalid_credentials");
            state.limiter.record_failed_attempt(&ip);
            return resp::error(state.tr(&lang, "UsernameOrPasswordError"));
        }
        Err(_) => {
            audit.decision("password", "error", "credential_store_unavailable");
            return resp::error(state.tr(&lang, "OperationFailed"));
        }
    };
    audit.subject(user.id);
    if !user.is_enabled() {
        audit.decision("password", "rejected", "account_disabled");
        return resp::error(state.tr(&lang, "UserDisabled"));
    }
    // referer => web client login
    if headers.get("referer").is_some() {
        form.device_info.r#type = login_log::CLIENT_WEB.to_string();
    }
    let device = client_login_device_info(&form, &ip);
    match services::login_security::required_verification(&state.db, &user, &device).await {
        Ok(Some(kind)) => {
            let challenge = match services::login_security::create_login_challenge(
                &state.db, &user, &device, kind, &lang,
            )
            .await
            {
                Ok(challenge) => challenge,
                Err(e) => {
                    audit.decision("password", "rejected", "challenge_unavailable");
                    return resp::error(state.tr(&lang, &e));
                }
            };
            audit.decision("password", "pending", "challenge_issued");
            return client_challenge_response(&user, challenge, &avatar_base_url);
        }
        Ok(None) => {}
        Err(_) => {
            audit.decision("password", "error", "policy_unavailable");
            return resp::error(state.tr(&lang, "OperationFailed"));
        }
    }
    let ut = match services::user::login(
        &state.db,
        &state.jwt,
        &state.config,
        &user,
        services::user::LoginEvent {
            proof: services::user::LoginProof::SingleFactor,
            client: device.client_type,
            device_id: form.id.clone(),
            uuid: form.uuid.clone(),
            ip,
            login_type: login_log::TYPE_ACCOUNT.to_string(),
            platform: form.device_info.os.clone(),
        },
    )
    .await
    {
        Ok(ut) => ut,
        Err(_) => {
            audit.decision("password", "rejected", "session_issue_denied");
            return resp::error(state.tr(&lang, "OperationFailed"));
        }
    };
    client_session_response(&audit, "password", &user, ut, &avatar_base_url)
}

pub(super) fn client_challenge_response(
    user: &user::Model,
    challenge: services::login_security::LoginChallenge,
    avatar_base_url: &str,
) -> Response {
    resp::no_store(
        Json(LoginRes {
            r#type: "email_check".into(),
            access_token: String::new(),
            user: UserPayload::from_user_with_avatar_base(user, avatar_base_url),
            secret: challenge.secret,
            tfa_type: challenge.kind.response_tfa_type().to_owned(),
        })
        .into_response(),
    )
}

pub(super) fn client_session_response(
    audit: &super::security_audit::AuditContext,
    method: &'static str,
    user: &user::Model,
    session: entity::user_token::Model,
    avatar_base_url: &str,
) -> Response {
    audit.principal(user.id, session.id);
    audit.decision(method, "accepted", "session_issued");
    resp::no_store(
        Json(LoginRes {
            r#type: "access_token".into(),
            access_token: session.token,
            user: UserPayload::from_user_with_avatar_base(user, avatar_base_url),
            secret: String::new(),
            tfa_type: String::new(),
        })
        .into_response(),
    )
}

/// A caller's device metadata cannot select the console challenge audience.
pub(super) fn client_login_type(reported: &str) -> &'static str {
    match reported {
        login_log::CLIENT_APP => login_log::CLIENT_APP,
        login_log::CLIENT_WEB | "browser" => login_log::CLIENT_WEB,
        _ => login_log::CLIENT_NATIVE,
    }
}

fn client_login_device_info(
    form: &LoginForm,
    ip: &str,
) -> services::login_security::DeviceLoginInfo {
    services::login_security::DeviceLoginInfo {
        id: form.id.clone(),
        uuid: form.uuid.clone(),
        name: form.device_info.name.clone(),
        os: form.device_info.os.clone(),
        client_type: client_login_type(&form.device_info.r#type).to_owned(),
        ip: ip.to_string(),
        auto_login: form.auto_login,
    }
}

pub async fn login_options(State(state): State<AppState>) -> Response {
    let mut ops = services::oauth::get_login_providers(&state.db, &state.config)
        .await
        .unwrap_or_default();
    if state.config.app.web_sso {
        ops.push(services::oauth::LoginProvider {
            name: "webauth".to_string(),
            oauth_type: entity::oauth::TYPE_WEBAUTH.to_string(),
        });
    }
    let oidc_items: Vec<Map<String, Value>> = ops
        .iter()
        .map(|v| {
            let mut m = Map::new();
            m.insert("name".into(), Value::String(v.name.clone()));
            m
        })
        .collect();
    let common = serde_json::to_string(&oidc_items).unwrap_or_else(|_| "[]".into());
    let mut res = vec![format!("common-oidc/{common}")];
    for v in &ops {
        res.push(format!("oidc/{}", v.name));
    }
    Json(res).into_response()
}

pub async fn logout(State(state): State<AppState>, user: RustClientUser) -> Response {
    if let Err(error) = services::user::logout(&state.db, user.user.id, &user.token).await {
        tracing::warn!(%error, "failed to revoke client access token");
        return resp::error("Failed to log out");
    }
    Json(Value::Null).into_response()
}

// ---------- user ----------

pub async fn user_info(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: RustClientUser,
) -> Response {
    let avatar_base_url = request_public_base(&headers, &state);
    Json(UserPayload::from_user_with_avatar_base(
        &user.user,
        &avatar_base_url,
    ))
    .into_response()
}

// ---------- sysinfo ----------

#[derive(Deserialize, Default, Clone)]
pub struct PeerForm {
    #[serde(default)]
    pub cpu: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub memory: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub version: String,
    #[serde(default, rename = "preset-user-name")]
    pub preset_user_name: Option<String>,
    #[serde(default, rename = "preset-strategy-name")]
    pub preset_strategy_name: Option<String>,
    #[serde(default, rename = "preset-device-group-name")]
    pub preset_device_group_name: Option<String>,
    #[serde(default, rename = "preset-address-book-name")]
    pub preset_address_book_name: Option<String>,
    #[serde(default, rename = "preset-address-book-tag")]
    pub preset_address_book_tag: Option<String>,
    #[serde(default, rename = "preset-address-book-alias")]
    pub preset_address_book_alias: Option<String>,
    #[serde(default, rename = "preset-address-book-password")]
    pub preset_address_book_password: Option<String>,
    #[serde(default, rename = "preset-address-book-note")]
    pub preset_address_book_note: Option<String>,
    #[serde(default, rename = "preset-device-username")]
    pub preset_device_username: Option<String>,
    #[serde(default, rename = "preset-device-name")]
    pub preset_device_name: Option<String>,
    #[serde(default, rename = "preset-note")]
    pub preset_note: Option<String>,
}

pub async fn sysinfo(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    headers: HeaderMap,
    Json(f): Json<PeerForm>,
) -> Response {
    if let Err(response) = super::security::authorize_report(&state, &headers, &f.id, &f.uuid).await
    {
        return response.into_response();
    }
    let existing = match services::peer::find_by_id(&state.db, &f.id).await {
        Ok(p) => p,
        Err(e) => return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e)),
    };
    match existing {
        None => {
            let am = peer::ActiveModel {
                id: Set(f.id.clone()),
                cpu: Set(f.cpu.clone()),
                hostname: Set(f.hostname.clone()),
                memory: Set(f.memory.clone()),
                os: Set(f.os.clone()),
                username: Set(f.username.clone()),
                uuid: Set(f.uuid.clone()),
                version: Set(f.version.clone()),
                user_id: Set(0),
                group_id: Set(0),
                ..Default::default()
            };
            match services::peer::create(&state.db, am).await {
                Ok(peer) => peer,
                Err(e) => {
                    return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e))
                }
            }
        }
        Some(p) => {
            let am = peer::ActiveModel {
                row_id: Set(p.row_id),
                id: Set(f.id.clone()),
                cpu: Set(f.cpu.clone()),
                hostname: Set(f.hostname.clone()),
                memory: Set(f.memory.clone()),
                os: Set(f.os.clone()),
                username: Set(f.username.clone()),
                uuid: Set(f.uuid.clone()),
                version: Set(f.version.clone()),
                ..Default::default()
            };
            if let Err(e) = services::peer::update(&state.db, am).await {
                return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
            }
            match services::peer::find_by_id(&state.db, &f.id).await {
                Ok(Some(peer)) => peer,
                Ok(None) => return resp::error(state.tr(&lang, "ItemNotFound")),
                Err(e) => {
                    return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e))
                }
            }
        }
    };
    "SYSINFO_UPDATED".into_response()
}

pub async fn sysinfo_ver(State(state): State<AppState>) -> Response {
    format!("{}\n{}", state.version, state.start_time).into_response()
}

// ---------- group ----------

mod device_directory;

#[derive(Deserialize)]
pub struct PageQuery {
    pub scope: Option<String>,
    pub exact_id: Option<String>,
    pub accessible: Option<String>,
    #[serde(default)]
    #[serde(alias = "current")]
    pub page: Option<u64>,
    #[serde(default, rename = "pageSize")]
    pub page_size: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub group_name: Option<String>,
    #[serde(default)]
    pub status: Option<i32>,
    pub admin_role_guid: Option<String>,
    pub control_role_guid: Option<String>,
}

pub async fn group_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: RustClientUser,
    Query(q): Query<PageQuery>,
) -> Response {
    if let Some(response) = super::pro_roles::directory(&state, &headers, &user, &q).await {
        return response;
    }
    let avatar_base_url = request_public_base(&headers, &state);
    let u = &user.user;
    let gr = services::group::info_by_id(&state.db, u.group_id)
        .await
        .ok()
        .flatten();
    let is_share = gr.map(|g| g.r#type == group::TYPE_SHARE).unwrap_or(false);

    let (users, total) = if let Some(status) = q.status {
        match directory_users_with_status(&state.db, u, is_share, &q, status).await {
            Ok(result) => result,
            Err(error) => return resp::error(error.to_string()),
        }
    } else if !u.is_admin() && !is_share {
        (vec![u.clone()], 1i64)
    } else if u.is_admin() {
        let r = services::user::list(
            &state.db,
            q.page.unwrap_or(1),
            q.page_size.unwrap_or(10),
            q.name.map(strip_like),
        )
        .await
        .unwrap_or(services::user::UserListResult {
            list: vec![],
            page: 1,
            page_size: 10,
            total: 0,
        });
        (r.list, r.total)
    } else {
        let r = services::user::list_by_group_id(
            &state.db,
            u.group_id,
            q.page.unwrap_or(1),
            q.page_size.unwrap_or(10),
        )
        .await
        .unwrap_or(services::user::UserListResult {
            list: vec![],
            page: 1,
            page_size: 10,
            total: 0,
        });
        (r.list, r.total)
    };
    let group_names: std::collections::HashMap<i32, String> =
        services::group::list(&state.db, 1, 9999)
            .await
            .map(|r| r.list.into_iter().map(|g| (g.id, g.name)).collect())
            .unwrap_or_default();
    let mut data: Vec<UserPayload> = users
        .iter()
        .map(|u| {
            let mut payload = UserPayload::from_user_with_avatar_base(u, &avatar_base_url);
            payload.group_name = group_names.get(&u.group_id).cloned().unwrap_or_default();
            if user.user.is_admin() {
                payload.note = u.remark.clone();
            } else if q.accessible.is_some() && u.id != user.user.id {
                payload.email.clear();
                payload.info.clear();
                payload.is_admin = None;
            }
            payload
        })
        .collect();
    if let Some(group_name) = q
        .group_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        data.retain(|u| matches_ab_filter(&u.group_name, Some(group_name)));
    }
    let total = if q
        .group_name
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
    {
        data.len() as i64
    } else {
        total
    };
    resp::data_response(total, data)
}

fn strip_like(value: String) -> String {
    value.trim().trim_matches('%').to_string()
}

async fn directory_users_with_status(
    db: &DatabaseConnection,
    current: &user::Model,
    is_share: bool,
    query: &PageQuery,
    status: i32,
) -> Result<(Vec<user::Model>, i64), DbErr> {
    let mut users = user::Entity::find().filter(user::Column::Status.eq(status));
    if !current.is_admin() {
        users = if query.accessible.is_some() {
            let mut scope = services::connection_rules::directory(db, current).await?;
            if is_share && current.group_id > 0 {
                scope.user_groups.insert(current.group_id);
            }
            users.filter(user::Column::Status.eq(user::STATUS_ENABLE)).filter(
                Condition::any().add(user::Column::Id.eq(current.id))
                    .add(user::Column::GroupId.is_in(scope.user_groups)),
            )
        } else if is_share {
            users.filter(user::Column::GroupId.eq(current.group_id))
        } else {
            users.filter(user::Column::Id.eq(current.id))
        };
    } else if let Some(name) = query.name.as_deref() {
        let name = name.trim().trim_matches('%');
        if !name.is_empty() {
            users = users.filter(user::Column::Username.contains(name));
        }
    }
    let total = users.clone().count(db).await? as i64;
    let (page, page_size) =
        services::paginate(query.page.unwrap_or(1), query.page_size.unwrap_or(10));
    let users = users
        .order_by_asc(user::Column::Id)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok((users, total))
}

pub async fn group_peers(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<PageQuery>,
) -> Response {
    let u = &user.user;
    if q.scope.is_some() || q.exact_id.is_some() {
        return device_directory::list(&state.db, u, &q).await;
    }
    let gr = services::group::info_by_id(&state.db, u.group_id)
        .await
        .ok()
        .flatten();
    let is_share = gr.map(|g| g.r#type == group::TYPE_SHARE).unwrap_or(false);

    let mut device_groups = Vec::new();
    let users = if !u.is_admin() && q.accessible.is_some() {
        let mut scope = match services::connection_rules::directory(&state.db, u).await {
            Ok(scope) => scope,
            Err(_) => return resp::error("Directory unavailable"),
        };
        if is_share && u.group_id > 0 {
            scope.user_groups.insert(u.group_id);
        }
        device_groups.extend(scope.device_groups);
        match user::Entity::find().filter(user::Column::Status.eq(user::STATUS_ENABLE))
            .filter(Condition::any().add(user::Column::Id.eq(u.id))
                .add(user::Column::GroupId.is_in(scope.user_groups)))
            .all(&state.db).await
        {
            Ok(users) => users,
            Err(_) => return resp::error("Directory unavailable"),
        }
    } else if u.is_admin() {
        match user::Entity::find().all(&state.db).await {
            Ok(users) => users,
            Err(error) => return resp::error(error.to_string()),
        }
    } else if !is_share {
        vec![u.clone()]
    } else {
        services::user::list_id_and_name_by_group_id(&state.db, u.group_id)
            .await
            .unwrap_or_default()
    };
    let names: std::collections::HashMap<i32, String> =
        users.iter().map(|x| (x.id, x.username.clone())).collect();
    let user_ids: Vec<i32> = users.iter().map(|x| x.id).collect();

    let dgroups = services::group::device_group_list_all(&state.db)
        .await
        .unwrap_or_default();
    let dgroup_names: std::collections::HashMap<i32, String> =
        dgroups.iter().map(|g| (g.id, g.name.clone())).collect();

    let (peers, total) = if u.is_admin() || q.status.is_some() || q.accessible.is_some() {
        let visible_user_ids = (!u.is_admin()).then_some(user_ids.as_slice());
        match directory_peers(&state.db, visible_user_ids, &device_groups, &q).await {
            Ok(result) => result,
            Err(error) => return resp::error(error.to_string()),
        }
    } else {
        let result = services::peer::list_by_user_ids(
            &state.db,
            &user_ids,
            q.page.unwrap_or(1),
            q.page_size.unwrap_or(10),
        )
        .await
        .unwrap_or(services::peer::PeerListResult {
            as_of: Utc::now().timestamp(),
            inspection: None,
            list: vec![],
            page: 1,
            page_size: 10,
            total: 0,
        });
        (result.list, result.total)
    };
    let data: Vec<GroupPeerPayload> = peers
        .iter()
        .map(|p| {
            let uname = names.get(&p.user_id).cloned().unwrap_or_default();
            let dgname = dgroup_names.get(&p.group_id).cloned().unwrap_or_default();
            GroupPeerPayload::from_peer(p, &uname, &dgname)
        })
        .collect();
    resp::data_response(total, data)
}

async fn directory_peers(
    db: &DatabaseConnection,
    visible_user_ids: Option<&[i32]>,
    device_groups: &[i32],
    query: &PageQuery,
) -> Result<(Vec<peer::Model>, i64), DbErr> {
    let mut peers = peer::Entity::find();
    if let Some(user_ids) = visible_user_ids {
        let mut visible = Condition::any().add(peer::Column::UserId.is_in(user_ids.iter().copied()));
        if !device_groups.is_empty() {
            let enabled = user::Entity::find().select_only().column(user::Column::Id)
                .filter(user::Column::Status.eq(user::STATUS_ENABLE)).into_query();
            visible = visible.add(Condition::all()
                .add(peer::Column::GroupId.is_in(device_groups.iter().copied()))
                .add(Condition::any().add(peer::Column::UserId.eq(0))
                    .add(peer::Column::UserId.in_subquery(enabled))));
        }
        peers = peers.filter(visible);
        if query.accessible.is_some() {
            peers = peers.filter(peer::Column::Status.eq(user::STATUS_ENABLE));
        }
    }
    if let Some(status) = query.status {
        peers = peers.filter(peer::Column::Status.eq(status));
    }
    let total = peers.clone().count(db).await? as i64;
    let (page, page_size) =
        services::paginate(query.page.unwrap_or(1), query.page_size.unwrap_or(10));
    let peers = peers
        .order_by_asc(peer::Column::RowId)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok((peers, total))
}

pub async fn device_group_accessible(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(query): Query<PageQuery>,
) -> Response {
    let mut dgroups = match services::group::device_group_list_all(&state.db).await {
        Ok(groups) => groups,
        Err(_) => return resp::error("Directory unavailable"),
    };
    if !user.user.is_admin() {
        let Ok(scope) = services::connection_rules::directory(&state.db, &user.user).await else {
            return resp::error("Directory unavailable");
        };
        dgroups.retain(|group| scope.device_groups.contains(&group.id));
    }
    let total = dgroups.len() as i64;
    if query.page.is_some() || query.page_size.is_some() {
        let (page, page_size) =
            services::paginate(query.page.unwrap_or(1), query.page_size.unwrap_or(10));
        dgroups.sort_by_key(|group| group.id);
        dgroups = dgroups
            .into_iter()
            .skip(usize::try_from((page - 1) * page_size).unwrap_or(usize::MAX))
            .take(usize::try_from(page_size).unwrap_or(usize::MAX))
            .collect();
    }
    if user.user.is_admin() {
        resp::data_response(total, dgroups)
    } else {
        resp::data_response(total, dgroups.into_iter().map(|g| json!({"name":g.name})).collect::<Vec<_>>())
    }
}

// ---------- device deployment / CLI assignment ----------

#[derive(Deserialize, Default)]
pub struct DeviceDeployForm {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub pk: String,
}

pub async fn device_deploy(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: DeploymentAuth,
    audit: super::security_audit::AuditContext,
    Json(f): Json<DeviceDeployForm>,
) -> Response {
    let event = services::deployment::EventSource {
        token_id: auth.deployment_token_id(),
        peer_id: f.id.trim(),
        uuid: &f.uuid,
        action: deployment_event::ACTION_DEPLOY,
        ip: &ip,
    };
    if f.id.trim().is_empty() || f.uuid.trim().is_empty() {
        let _ = event
            .record(&state.db, "INVALID_INPUT", "missing id or uuid")
            .await;
        audit.decision("device_deploy", "rejected", "invalid_input");
        return Json(json!({ "result": "INVALID_INPUT" })).into_response();
    }
    if !auth.has_scope(deployment_token::SCOPE_DEPLOY) {
        let _ = event
            .record(
                &state.db,
                "UNAUTHORIZED",
                "deployment token lacks deploy scope",
            )
            .await;
        audit.decision("device_deploy", "rejected", "authorization_denied");
        return Json(json!({ "error": "Unauthorized" })).into_response();
    }
    match persist_deployment(&state, &auth, &f).await {
        Ok(()) => {
            let _ = event.record(&state.db, "OK", "").await;
            audit.decision("device_deploy", "accepted", "device_deployed");
            Json(json!({ "result": "OK" })).into_response()
        }
        Err(DeviceDeployError::Unauthorized) => {
            if event
                .record(&state.db, "UNAUTHORIZED", "deployment not authorized")
                .await
                .is_err()
            {
                tracing::trace!("Could not record rejected deployment");
            }
            audit.decision("device_deploy", "rejected", "authorization_denied");
            Json(json!({ "error": "Unauthorized" })).into_response()
        }
        Err(DeviceDeployError::AdmissionFailed) => {
            let message = "Failed to persist device approval";
            let _ = event.record(&state.db, "ERROR", message).await;
            audit.decision("device_deploy", "error", "admission_write_failed");
            Json(json!({ "error": message })).into_response()
        }
        Err(DeviceDeployError::IdTaken) => {
            let _ = event
                .record(&state.db, "ID_TAKEN", "device id belongs to another uuid")
                .await;
            audit.decision("device_deploy", "rejected", "device_id_taken");
            Json(json!({ "result": "ID_TAKEN" })).into_response()
        }
        Err(DeviceDeployError::InvalidInput) => {
            let _ = event
                .record(
                    &state.db,
                    "INVALID_INPUT",
                    "invalid device deployment input",
                )
                .await;
            audit.decision("device_deploy", "rejected", "invalid_input");
            Json(json!({ "result": "INVALID_INPUT" })).into_response()
        }
        Err(DeviceDeployError::Other(e)) => {
            let _ = event.record(&state.db, "ERROR", &e).await;
            audit.decision("device_deploy", "error", "deployment_failed");
            Json(json!({ "error": e })).into_response()
        }
    }
}

#[derive(Debug)]
enum DeviceDeployError {
    Unauthorized,
    AdmissionFailed,
    InvalidInput,
    IdTaken,
    Other(String),
}

async fn persist_deployment(
    state: &AppState,
    auth: &DeploymentAuth,
    f: &DeviceDeployForm,
) -> Result<(), DeviceDeployError> {
    let token = auth.deployment_token.as_ref();
    let tx = services::deployment::begin_assignment(&state.db, token)
        .await
        .map_err(|_| DeviceDeployError::Other("Failed to begin deployment".into()))?
        .ok_or(DeviceDeployError::Unauthorized)?;
    let peer = upsert_deployed_peer(&tx, auth, None, &f.id, &f.uuid, Some(&f.pk), None).await?;
    let strategy_id = token.map_or(0, |token| token.default_strategy_id);
    services::strategy::assign_deployed_peer(&tx, &peer.id, strategy_id, None)
        .await
        .map_err(|_| DeviceDeployError::Other("Failed to assign deployment strategy".into()))?;
    if services::device_admission::token_is_configured(&state.config.security.hbbs_admission_token) {
        let key = services::device_admission::DeviceKey {
            id: peer.id, uuid: peer.uuid, public_key: peer.pk,
        };
        services::device_admission::record_deployment(&tx, &key)
            .await
            .map_err(|_| DeviceDeployError::AdmissionFailed)?;
    }
    tx.commit().await.map_err(|_| DeviceDeployError::Other("Failed to commit deployment".into()))
}

#[derive(Deserialize, Default)]
pub struct DeviceCliForm {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub user_name: Option<String>,
    #[serde(default)]
    pub strategy_name: Option<String>,
    #[serde(default)]
    pub address_book_name: Option<String>,
    #[serde(default)]
    pub address_book_tag: Option<String>,
    #[serde(default)]
    pub address_book_alias: Option<String>,
    #[serde(default)]
    pub address_book_password: Option<String>,
    #[serde(default)]
    pub address_book_note: Option<String>,
    #[serde(default)]
    pub device_group_name: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub device_username: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
}

pub async fn device_cli(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: DeploymentAuth,
    audit: super::security_audit::AuditContext,
    Json(f): Json<DeviceCliForm>,
) -> Response {
    let event = services::deployment::EventSource {
        token_id: auth.deployment_token_id(),
        peer_id: f.id.trim(),
        uuid: "",
        action: deployment_event::ACTION_ASSIGN,
        ip: &ip,
    };
    if !auth.has_scope(deployment_token::SCOPE_ASSIGN) {
        let _ = services::deployment::EventSource {
            uuid: &f.uuid,
            ..event
        }
        .record(
            &state.db,
            "UNAUTHORIZED",
            "deployment token lacks assign scope",
        )
        .await;
        audit.decision("device_assignment", "rejected", "authorization_denied");
        return "UNAUTHORIZED".into_response();
    }

    match apply_device_cli_assignment(&state, &auth, &f).await {
        Ok(message) => {
            let _ = event.record(&state.db, "OK", "").await;
            audit.decision("device_assignment", "accepted", "device_assigned");
            message.into_response()
        }
        Err(message) if message == "UNAUTHORIZED" => {
            let _ = event.record(&state.db, "UNAUTHORIZED", "assignment not authorized").await;
            audit.decision("device_assignment", "rejected", "authorization_denied");
            message.into_response()
        }
        Err(message) => {
            let result = match message.as_str() {
                code @ ("INVALID_INPUT" | "ID_TAKEN") => code,
                _ => "ERROR",
            };
            if event.record(&state.db, result, &message).await.is_err() {
                tracing::trace!("Could not record rejected device assignment");
            }
            audit.decision("device_assignment", "rejected", "assignment_failed");
            message.into_response()
        }
    }
}

async fn apply_device_cli_assignment(
    state: &AppState,
    auth: &DeploymentAuth,
    f: &DeviceCliForm,
) -> Result<String, String> {
    if f.id.trim().is_empty() || f.uuid.trim().is_empty() {
        return Err("INVALID_INPUT".to_string());
    }
    if let Some(caller) = auth.user.as_ref().filter(|user| !user.is_admin()) {
        if option_text(&f.user_name).is_some_and(|name| name != caller.username)
            || option_text(&f.device_group_name).is_some()
            || option_text(&f.strategy_name).is_some()
        {
            return Err("UNAUTHORIZED".to_string());
        }
    }
    let book = option_text(&f.address_book_name);
    let strategy = option_text(&f.strategy_name);
    if (book.is_some() && !auth.has_scope(deployment_token::SCOPE_ADDRESS_BOOK_ASSIGN))
        || (strategy.is_some() && !auth.has_scope(deployment_token::SCOPE_STRATEGY_ASSIGN))
    {
        return Err("UNAUTHORIZED".into());
    }
    let token = auth.deployment_token.as_ref();
    let tx = services::deployment::begin_assignment(&state.db, token)
        .await
        .map_err(|_| "Failed to begin assignment".to_owned())?
        .ok_or_else(|| "UNAUTHORIZED".to_owned())?;
    let target_user = match option_text(&f.user_name) {
        Some(name) => services::user::info_by_username(&tx, &name)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("User not found: {name}"))?,
        None => resolve_deployment_default_user(&tx, auth).await?,
    };
    let device_group_id = match option_text(&f.device_group_name) {
        Some(name) => Some(
            services::group::device_group_info_by_name(&tx, &name)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("Device group not found: {name}"))?
                .id,
        ),
        None => auth
            .deployment_token
            .as_ref()
            .map(|token| token.default_device_group_id)
            .filter(|id| *id > 0),
    };
    let mut peer = upsert_deployed_peer(
        &tx,
        auth,
        Some(&target_user),
        &f.id,
        &f.uuid,
        None,
        device_group_id,
    )
    .await
    .map_err(|e| match e {
        DeviceDeployError::Unauthorized => "UNAUTHORIZED".to_string(),
        DeviceDeployError::AdmissionFailed => "Failed to persist device approval".to_owned(),
        DeviceDeployError::InvalidInput => "INVALID_INPUT".to_string(),
        DeviceDeployError::IdTaken => "ID_TAKEN".to_string(),
        DeviceDeployError::Other(e) => e,
    })?;

    let mut changed_peer = false;
    if let Some(name) = option_text(&f.device_username) {
        peer.username = name;
        changed_peer = true;
    }
    if let Some(name) = option_text(&f.device_name) {
        peer.hostname = name;
        changed_peer = true;
    }
    if let Some(note) = option_text(&f.note) {
        peer.alias = note;
        changed_peer = true;
    }
    if changed_peer {
        let am = peer::ActiveModel {
            row_id: Set(peer.row_id),
            id: Set(peer.id.clone()),
            uuid: Set(peer.uuid.clone()),
            username: Set(peer.username.clone()),
            hostname: Set(peer.hostname.clone()),
            alias: Set(peer.alias.clone()),
            user_id: Set(peer.user_id),
            group_id: Set(peer.group_id),
            ..Default::default()
        };
        services::peer::update(&tx, am)
            .await
            .map_err(|e| e.to_string())?;
    }

    if let Some(name) = book {
        assign_peer_to_address_book(&tx, &target_user, &peer, &name, f).await?;
    }
    let default_id = token.map_or(0, |token| token.default_strategy_id);
    services::strategy::assign_deployed_peer(&tx, &peer.id, default_id, strategy.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|_| "Failed to commit assignment".to_owned())?;
    Ok(String::new())
}

async fn upsert_deployed_peer(
    tx: &DatabaseTransaction,
    auth: &DeploymentAuth,
    user_override: Option<&entity::user::Model>,
    id: &str,
    uuid: &str,
    pk: Option<&str>,
    device_group_id: Option<i32>,
) -> Result<peer::Model, DeviceDeployError> {
    let id = id.trim();
    let uuid = uuid.trim();
    if id.is_empty() || uuid.is_empty() {
        return Err(DeviceDeployError::InvalidInput);
    }
    let pk = pk.map(str::trim).filter(|value| !value.is_empty());
    let user = match user_override {
        Some(user) => user.clone(),
        None => resolve_deployment_default_user(tx, auth)
            .await
            .map_err(DeviceDeployError::Other)?,
    };
    let group_id = device_group_id
        .or_else(|| {
            auth.deployment_token
                .as_ref()
                .map(|token| token.default_device_group_id)
                .filter(|id| *id > 0)
        })
        .unwrap_or(0);
    if !user.is_enabled() {
        return Err(DeviceDeployError::Other("Deployment user is missing or disabled".into()));
    }
    services::deployment::validate_device_group(tx, group_id)
        .await
        .map_err(|e| DeviceDeployError::Other(e.to_string()))?;
    let existing = services::peer::find_by_id(tx, id)
        .await
        .map_err(|e| DeviceDeployError::Other(e.to_string()))?;
    match existing {
        Some(mut p) => {
            if !p.uuid.is_empty() && p.uuid != uuid {
                return Err(DeviceDeployError::IdTaken);
            }
            if auth
                .user
                .as_ref()
                .is_some_and(|caller| !caller.is_admin() && p.user_id != caller.id)
            {
                return Err(DeviceDeployError::Other("UNAUTHORIZED".to_string()));
            }
            p.uuid = uuid.to_string();
            p.user_id = user.id;
            if let Some(pk) = pk {
                p.pk = pk.to_string();
            }
            if p.guid.is_empty() {
                p.guid = uuid::Uuid::new_v4().to_string();
            }
            if device_group_id.is_some() {
                p.group_id = group_id;
            }
            let am = peer::ActiveModel {
                row_id: Set(p.row_id),
                id: Set(p.id.clone()),
                uuid: Set(p.uuid.clone()),
                pk: Set(p.pk.clone()),
                guid: Set(p.guid.clone()),
                user_id: Set(p.user_id),
                group_id: Set(p.group_id),
                ..Default::default()
            };
            services::peer::update(tx, am)
                .await
                .map_err(|e| DeviceDeployError::Other(e.to_string()))?;
            Ok(p)
        }
        None => {
            // Stock enrollment carries no proof that a normal account controls
            // this RustDesk ID. Only an administrator or scoped deployment token
            // may establish the ownership used by connection authorization.
            if auth.user.as_ref().is_some_and(|caller| !caller.is_admin()) {
                return Err(DeviceDeployError::Other("UNAUTHORIZED".to_string()));
            }
            let p = peer::ActiveModel {
                id: Set(id.to_string()),
                uuid: Set(uuid.to_string()),
                pk: Set(pk.unwrap_or_default().to_string()),
                guid: Set(uuid::Uuid::new_v4().to_string()),
                user_id: Set(user.id),
                group_id: Set(group_id),
                status: Set(entity::user::STATUS_ENABLE),
                ..Default::default()
            };
            services::peer::create(tx, p)
                .await
                .map_err(|e| DeviceDeployError::Other(e.to_string()))
        }
    }
}

async fn resolve_deployment_default_user(
    tx: &DatabaseTransaction,
    auth: &DeploymentAuth,
) -> Result<entity::user::Model, String> {
    let user_id = auth.user.as_ref().map(|user| user.id)
        .or_else(|| auth.deployment_token.as_ref().map(|token| token.default_user_id))
        .ok_or_else(|| "Unauthorized".to_owned())?;
    if user_id <= 0 {
        return Err("deployment token has no default user".to_string());
    }
    services::deployment::deployment_user(tx, user_id).await.map_err(|e| e.to_string())
}

async fn assign_peer_to_address_book(
    tx: &DatabaseTransaction,
    user: &entity::user::Model,
    peer: &peer::Model,
    collection_name: &str,
    f: &DeviceCliForm,
) -> Result<(), String> {
    let collection = match services::address_book::collection_info_by_user_and_name(
        tx,
        user.id,
        collection_name,
    )
    .await
    .map_err(|e| e.to_string())?
    {
        Some(collection) => collection,
        None => services::address_book::create_collection(tx, user.id, collection_name)
            .await
            .map_err(|e| e.to_string())?,
    };

    let tags = option_text(&f.address_book_tag)
        .map(|tag| json!([tag]))
        .unwrap_or_else(|| Value::Array(vec![]));
    let mut ab = services::address_book::from_peer(peer);
    ab.user_id = user.id;
    ab.collection_id = collection.id;
    ab.tags = tags;
    if let Some(alias) = option_text(&f.address_book_alias) {
        ab.alias = alias;
    }
    if let Some(note) = option_text(&f.address_book_note) {
        ab.note = note;
    }
    if let Some(password) = option_text(&f.address_book_password) {
        ab.password = password;
    }

    if let Some(existing) = services::address_book::info_by_user_id_and_id_and_cid(
        tx,
        user.id,
        &ab.id,
        collection.id,
    )
    .await
    .map_err(|e| e.to_string())?
    {
        ab.row_id = existing.row_id;
        services::address_book::update_all(tx, ab)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        services::address_book::create(tx, ab)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn option_text(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
}

// ---------- web client ----------

pub async fn server_config(State(state): State<AppState>, user: RustClientUser) -> Response {
    let cfg = state.webclient_config.get().await;
    let abs = services::address_book::list_by_user_and_collection(&state.db, user.user.id, 0)
        .await
        .unwrap_or_default();
    let tm = (Utc::now() - Duration::hours(24))
        .timestamp_nanos_opt()
        .unwrap_or(0);
    let mut peers = Map::new();
    for ab in &abs {
        let pp = WebClientPeerPayload::from_address_book(ab, tm);
        peers.insert(
            ab.id.clone(),
            serde_json::to_value(pp).unwrap_or(Value::Null),
        );
    }
    resp::success(json!({
        "id_server": cfg.id_server,
        "key": cfg.key,
        "relay_server": cfg.relay_server,
        "api_server": cfg.api_server,
        "peers": peers,
    }))
}

pub async fn server_config_v2(State(state): State<AppState>, _user: RustClientUser) -> Response {
    let cfg = state.webclient_config.get().await;
    resp::success(json!({
        "id_server": cfg.id_server,
        "key": cfg.key,
        "relay_server": cfg.relay_server,
        "api_server": cfg.api_server,
    }))
}

pub async fn shared_peer(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let cfg = state.webclient_config.get().await;
    let token = body
        .get("share_token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if token.is_empty() {
        return resp::fail(101, "share_token is required");
    }
    let sr = match services::address_book::shared_peer(&state.db, token).await {
        Ok(Some(sr)) => sr,
        _ => return resp::fail(101, "share not found"),
    };
    let owner = services::user::info_by_id(&state.db, sr.user_id)
        .await
        .ok()
        .flatten();
    let device = services::peer::find_by_id(&state.db, &sr.peer_id)
        .await
        .ok()
        .flatten();
    if !matches!((&owner, &device), (Some(owner), Some(device))
        if owner.is_enabled() && !owner.must_change_password
            && device.status == entity::user::STATUS_ENABLE
            && (owner.is_admin() || device.user_id == owner.id))
    {
        return resp::fail(101, "share is no longer authorized");
    }
    if sr.expire != 0 {
        let expires = Duration::try_seconds(sr.expire)
            .and_then(|duration| sr.created_at?.checked_add_signed(duration));
        if sr.expire < 0 || expires.is_none_or(|expires| expires < Utc::now().naive_utc()) {
            return resp::fail(101, "share expired");
        }
    }
    let ab =
        match services::address_book::info_by_user_id_and_id(&state.db, sr.user_id, &sr.peer_id)
            .await
        {
            Ok(Some(ab)) => ab,
            _ => return resp::fail(101, "peer not found"),
        };
    let tm = Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let mut pp = WebClientPeerPayload::from_share_record(&sr, tm);
    pp.info.username = ab.username.clone();
    pp.info.hostname = ab.hostname.clone();
    resp::success(json!({
        "id_server": cfg.id_server,
        "key": cfg.key,
        "relay_server": cfg.relay_server,
        "api_server": cfg.api_server,
        "peer": pp,
    }))
}

// ---------- audit ----------

pub async fn audit_conn(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(response) = super::security::authorize_report(
        &state,
        &headers,
        body["id"].as_str().unwrap_or_default(),
        body["uuid"].as_str().unwrap_or_default(),
    )
    .await
    {
        return response.into_response();
    }
    let result = if services::audit_receipt::has_nonce(&body) {
        services::audit_receipt::record_event(
            &state.db,
            services::audit_receipt::Kind::Connection,
            &body,
        )
        .await
    } else {
        services::audit::record_conn_event(&state.db, &body).await
    };
    audit_response(result)
}

#[derive(Deserialize, Default)]
pub struct AuditConnActiveQuery {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub conn_type: Option<i32>,
}

pub async fn audit_conn_active(
    State(state): State<AppState>,
    _user: RustClientUser,
    Query(q): Query<AuditConnActiveQuery>,
) -> Response {
    if q.id.is_empty() || q.session_id.is_empty() {
        return Json(String::new()).into_response();
    }
    match services::audit::active_conn_guid(&state.db, &q.id, &q.session_id, q.conn_type).await {
        Ok(Some(guid)) => Json(guid).into_response(),
        Ok(None) => Json(String::new()).into_response(),
        Err(e) => {
            tracing::warn!("failed to query active audit conn: {e}");
            Json(String::new()).into_response()
        }
    }
}

pub async fn audit_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(response) = super::security::authorize_report(
        &state,
        &headers,
        body["id"].as_str().unwrap_or_default(),
        body["uuid"].as_str().unwrap_or_default(),
    )
    .await
    {
        return response.into_response();
    }
    let result = if services::audit_receipt::has_nonce(&body) {
        services::audit_receipt::record_event(
            &state.db,
            services::audit_receipt::Kind::File,
            &body,
        )
        .await
    } else {
        services::audit::record_file_event(&state.db, &body).await
    };
    audit_response(result)
}

pub async fn audit_alarm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(response) = super::security::authorize_report(
        &state,
        &headers,
        body["id"].as_str().unwrap_or_default(),
        body["uuid"].as_str().unwrap_or_default(),
    )
    .await
    {
        return response.into_response();
    }
    let result = if services::audit_receipt::has_nonce(&body) {
        services::audit_receipt::record_event(
            &state.db,
            services::audit_receipt::Kind::Alarm,
            &body,
        )
        .await
    } else {
        services::audit_alarm::record_event(&state.db, &body).await
    };
    audit_response(result)
}

fn audit_response(result: Result<(), sea_orm::DbErr>) -> Response {
    match result {
        Ok(()) => "".into_response(),
        Err(error) => {
            tracing::warn!("failed to store audit event: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": "Failed to store audit event"})),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod audit_response_tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn stored_audits_return_the_empty_success_body_expected_by_the_client() {
        let response = audit_response(Ok(()));
        assert_eq!(response.status(), StatusCode::OK);
        assert!(to_bytes(response.into_body(), 1024).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn storage_failures_return_a_retryable_error_instead_of_success() {
        let response = audit_response(Err(sea_orm::DbErr::Custom("unavailable".to_owned())));
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"], "Failed to store audit event");
    }
}

#[derive(Deserialize, Default)]
pub struct AuditNoteForm {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub note: String,
}

pub async fn audit_update(
    State(state): State<AppState>,
    user: RustClientUser,
    Json(form): Json<AuditNoteForm>,
) -> Response {
    if form.guid.is_empty() {
        return resp::error("missing guid");
    }
    if let Err(e) = services::audit::update_conn_note_by_guid(
        &state.db,
        &form.guid,
        &form.note,
        (!user.user.is_admin()).then_some(user.user.id),
    )
    .await
    {
        tracing::warn!("failed to update audit note: {e}");
        return resp::error("failed to update audit note");
    }
    Json(Value::Null).into_response()
}

// ---------- recording upload ----------

#[derive(Deserialize, Default)]
pub struct RecordQuery {
    #[serde(default, rename = "type")]
    pub record_type: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub length: Option<usize>,
}

pub async fn record(
    State(state): State<AppState>,
    user: RustClientUser,
    Query(q): Query<RecordQuery>,
    body: Bytes,
) -> Response {
    // Recording rows have no per-user ownership. A filename is not authority
    // to overwrite or remove evidence, including in legacy report mode.
    if !user.user.is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let filename = match services::record_file::sanitize_filename(&q.file) {
        Ok(filename) => filename,
        Err(e) => return resp::error(e),
    };
    let result = match q.record_type.as_str() {
        "new" => record_new(&state, &filename).await,
        "part" => record_write(&state, &filename, q.offset, q.length, body, false).await,
        "tail" => record_write(&state, &filename, q.offset, q.length, body, true).await,
        "remove" => record_remove(&state, &filename).await,
        "" => Err("missing record type".to_string()),
        _ => Err("invalid record type".to_string()),
    };

    match result {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => resp::error(e),
    }
}

async fn record_new(state: &AppState, filename: &str) -> Result<(), String> {
    let (profile_id, cfg, location) = recording_location(state, filename).await?;
    services::record_storage::start_upload(
        &cfg, &state.config.gin.resources_path, filename, &location,
    ).await?;
    services::record_file::save_upload(
        &state.db, filename, &location, profile_id, 0, entity::record_file::STATUS_UPLOADING,
    ).await.map_err(|_| "failed to save recording metadata".to_string())
}

async fn record_write(
    state: &AppState,
    filename: &str,
    offset: Option<u64>,
    length: Option<usize>,
    body: Bytes,
    complete: bool,
) -> Result<(), String> {
    let offset = offset.ok_or_else(|| "missing offset".to_string())?;
    if let Some(length) = length {
        if length != body.len() {
            return Err("record length mismatch".to_string());
        }
    }
    let (profile_id, cfg, location) = recording_location(state, filename).await?;
    let write = services::record_storage::write_chunk(
        &cfg,
        &state.config.gin.resources_path,
        &location,
        filename,
        offset,
        body,
        complete,
    )
    .await?;
    let status = if complete {
        entity::record_file::STATUS_COMPLETE
    } else {
        entity::record_file::STATUS_UPLOADING
    };
    services::record_file::save_upload(&state.db, filename, &location, profile_id, write.size, status)
        .await.map_err(|_| "failed to save recording metadata".to_string())

}

async fn recording_location(
    state: &AppState,
    filename: &str,
) -> Result<(Option<String>, crate::config::RecordStorage, services::record_storage::RecordStorageLocation), String> {
    let row = services::record_file::info_by_filename(&state.db, filename)
        .await.map_err(|_| "failed to query record file".to_string())?;
    if let Some(row) = row {
        let cfg = state.record_storage_config.for_recording(row.storage_profile_id.as_deref()).await?;
        let location = services::record_storage::RecordStorageLocation {
            backend: services::record_storage::normalize_backend(&row.storage_backend).to_string(),
            key: row.storage_key,
        };
        return Ok((row.storage_profile_id, cfg, location));
    }
    let (profile_id, cfg) = state.record_storage_config.recording_destination().await?;
    let location = services::record_storage::location_for(&cfg, &state.config.gin.resources_path, filename)?;
    Ok((profile_id, cfg, location))
}

async fn record_remove(state: &AppState, filename: &str) -> Result<(), String> {
    let (_, cfg, location) = recording_location(state, filename).await?;
    services::record_storage::delete_object(
        &cfg,
        &state.config.gin.resources_path,
        &location.backend,
        &location.key,
        filename,
    )
    .await?;
    services::record_storage::cleanup_staging(
        &cfg,
        &state.config.gin.resources_path,
        &location.backend,
        filename,
    )
    .await?;
    services::record_file::delete_by_filename(&state.db, filename)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod record_tests {
    use super::*;

    #[test]
    fn record_filename_accepts_client_generated_names() {
        assert_eq!(
            services::record_file::sanitize_filename(
                "incoming_123456__20260617123345001_display0_vp9.webm"
            )
            .unwrap(),
            "incoming_123456__20260617123345001_display0_vp9.webm"
        );
    }

    #[test]
    fn record_filename_rejects_path_traversal() {
        assert!(services::record_file::sanitize_filename("../x.webm").is_err());
        assert!(services::record_file::sanitize_filename("dir/x.webm").is_err());
        assert!(services::record_file::sanitize_filename(r"dir\x.webm").is_err());
        assert!(services::record_file::sanitize_filename(".").is_err());
    }
}

// ---------- address book (legacy /ab) ----------

pub async fn ab_get(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: RustClientUser,
) -> Response {
    let uid = user.user.id;
    let Ok(cid) = services::address_book::client_personal_collection_id(&state.db, uid).await else {
        return resp::error(state.tr(&lang, "OperationFailed"));
    };
    let Ok(abs) = services::address_book::list_by_user_and_collection(&state.db, uid, cid).await else {
        return resp::error(state.tr(&lang, "OperationFailed"));
    };
    let Ok(tags) = services::tag::list_by_user_and_collection(&state.db, uid, cid).await else {
        return resp::error(state.tr(&lang, "OperationFailed"));
    };
    let mut tag_names = vec![];
    let mut tag_colors = Map::new();
    for t in tags {
        tag_names.push(t.name.clone());
        tag_colors.insert(t.name, json!(t.color));
    }
    let inner = json!({
        "peers": abs,
        "tags": tag_names,
        "tag_colors": Value::Object(tag_colors).to_string(),
    });
    Json(json!({ "data": inner.to_string() })).into_response()
}

#[derive(Deserialize)]
pub struct AbForm {
    pub data: String,
}

#[derive(Deserialize)]
struct AbFormData {
    tags: Option<Vec<String>>,
    peers: Option<Vec<Map<String, Value>>>,
    tag_colors: Option<String>,
}

pub async fn ab_update(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: RustClientUser,
    Json(form): Json<AbForm>,
) -> Response {
    let Ok(abd) = serde_json::from_str::<AbFormData>(&form.data) else {
        return resp::error(state.tr(&lang, "ParamsError"));
    };
    let colors = match abd.tag_colors.as_deref().map(str::trim) {
        None | Some("" | "null") => None,
        Some(raw) => match serde_json::from_str(raw) {
            Ok(colors) => Some(colors),
            Err(_) => return resp::error(state.tr(&lang, "ParamsError")),
        },
    };
    if services::address_book::sync_legacy(&state.db, user.user.id, abd.peers, abd.tags, colors)
        .await
        .is_err()
    {
        return resp::error(state.tr(&lang, "OperationFailed"));
    }
    Json(Value::Null).into_response()
}
// ---------- address book (personal) ----------

fn parse_guid(guid: &str) -> (i32, i32, i32) {
    let parts: Vec<&str> = guid.split('-').collect();
    // A malformed shared collection must not fall back to the personal book.
    let cid = match parts.as_slice() {
        [_, _] => 0,
        [_, _, value] => match value.parse::<i32>() {
            Ok(id) if id >= 0 => id,
            _ => return (0, 0, 0),
        },
        _ => return (0, 0, 0),
    };
    let (Ok(gid), Ok(uid)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) else {
        return (0, 0, 0);
    };
    if gid < 0 || uid <= 0 || (gid == 0 && parts[0] != "0") {
        return (0, 0, 0);
    }
    (gid, uid, cid)
}

fn compose_guid(gid: i32, uid: i32, cid: i32) -> String {
    format!("{gid}-{uid}-{cid}")
}

fn script_page(page: Option<u64>, page_size: Option<u64>) -> (u64, u64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(30).max(1);
    (page, page_size)
}

fn matches_ab_filter(value: &str, pattern: Option<&str>) -> bool {
    let Some(pattern) = pattern.map(str::trim).filter(|v| !v.is_empty()) else {
        return true;
    };
    if pattern == "-" {
        return value.is_empty();
    }
    let needle = pattern.trim_matches('%');
    if pattern.contains('%') {
        value.contains(needle)
    } else {
        value == needle || value.contains(needle)
    }
}

/// Validate a guid against the current user (≈ `CheckGuid`); returns (uid, cid).
async fn check_guid(
    state: &AppState,
    cur: &entity::user::Model,
    guid: &str,
) -> Result<(i32, i32), &'static str> {
    let (gid, uid, cid) = parse_guid(guid);
    if uid == 0 {
        return Err("ParamsError");
    }
    let group_id = if cur.id == uid {
        cur.group_id
    } else {
        match services::user::info_by_id(&state.db, uid).await {
            Ok(Some(u)) => u.group_id,
            _ => return Err("ParamsError"),
        }
    };
    if group_id != gid {
        return Err("ParamsError");
    }
    if cid == 0 && cur.id != uid {
        return Err("ParamsError");
    }
    if cid > 0 {
        match services::address_book::collection_info_by_id(&state.db, cid).await {
            Ok(Some(c)) if c.user_id == uid => {}
            _ => return Err("ParamsError"),
        }
    }
    Ok((uid, cid))
}

async fn full_control_collection(
    state: &AppState,
    cur: &entity::user::Model,
    guid: &str,
) -> Result<(entity::user::Model, address_book_collection::Model), &'static str> {
    let (uid, cid) = check_guid(state, cur, guid).await?;
    if cid == 0 {
        return Err("ParamsError");
    }
    let collection = match services::address_book::collection_info_by_id(&state.db, cid).await {
        Ok(Some(row)) => row,
        _ => return Err("ItemNotFound"),
    };
    if !cur.is_admin() {
        match services::address_book::can_full_control(&state.db, cur.id, cur.group_id, uid, cid)
            .await
        {
            Ok(true) => {}
            _ => return Err("NoAccess"),
        }
    }
    let owner = match services::user::info_by_id(&state.db, uid).await {
        Ok(Some(row)) => row,
        _ => return Err("ItemNotFound"),
    };
    Ok((owner, collection))
}

async fn can_control_collection_id(
    state: &AppState,
    cur: &entity::user::Model,
    collection_id: i32,
) -> bool {
    let collection =
        match services::address_book::collection_info_by_id(&state.db, collection_id).await {
            Ok(Some(row)) => row,
            _ => return false,
        };
    cur.is_admin()
        || services::address_book::can_full_control(
            &state.db,
            cur.id,
            cur.group_id,
            collection.user_id,
            collection.id,
        )
        .await
        .unwrap_or(false)
}

async fn resolve_rule_target(state: &AppState, f: &AbRuleForm) -> Result<(i32, i32), &'static str> {
    if !matches!(
        f.rule,
        address_book_collection_rule::RULE_READ
            | address_book_collection_rule::RULE_READ_WRITE
            | address_book_collection_rule::RULE_FULL_CONTROL
    ) {
        return Err("ParamsError");
    }
    let user_name = f.user.trim();
    let group_name = f.group.trim();
    if !user_name.is_empty() && !group_name.is_empty() {
        return Err("ParamsError");
    }
    if !user_name.is_empty() {
        let user = match services::user::info_by_username(&state.db, user_name).await {
            Ok(Some(row)) => row,
            _ => return Err("user not found"),
        };
        return Ok((address_book_collection_rule::RULE_TYPE_PERSONAL, user.id));
    }
    if !group_name.is_empty() {
        let group = match group::Entity::find()
            .filter(group::Column::Name.eq(group_name))
            .one(&state.db)
            .await
        {
            Ok(Some(row)) => row,
            _ => return Err("group not found"),
        };
        return Ok((address_book_collection_rule::RULE_TYPE_GROUP, group.id));
    }
    Ok((address_book_collection_rule::RULE_TYPE_GROUP, 0))
}

fn parse_i32(value: &str) -> Option<i32> {
    value.trim().parse::<i32>().ok()
}

pub async fn ab_personal(State(state): State<AppState>, user: AddressBookUser) -> Response {
    if !user.console && state.config.rustdesk.personal != 1 {
        return StatusCode::NOT_FOUND.into_response();
    }

    let guid = compose_guid(user.user.group_id, user.user.id, 0);
    Json(json!({ "guid": guid, "name": user.user.username, "rule": 3 })).into_response()
}

pub async fn ab_settings() -> Response {
    Json(json!({ "max_peer_one_ab": 0 })).into_response()
}

#[derive(Deserialize, Default)]
pub struct AbProfilesQuery {
    #[serde(default)]
    #[serde(alias = "current")]
    pub page: Option<u64>,
    #[serde(default, rename = "pageSize")]
    pub page_size: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
}

pub async fn ab_shared_profiles(
    State(state): State<AppState>,
    user: AddressBookUser,
    Query(q): Query<AbProfilesQuery>,
) -> Response {
    let mut res: Vec<SharedProfilesPayload> = vec![];
    let u = &user.user;
    let Ok(my) = services::address_book::collection_list_by_user_id(&state.db, u.id).await else {
        return resp::error("Unable to list shared address books");
    };
    for ab in &my {
        res.push(SharedProfilesPayload {
            guid: compose_guid(u.group_id, u.id, ab.id),
            name: ab.name.clone(),
            owner: u.username.clone(),
            note: ab.note.clone(),
            rule: entity::address_book_collection_rule::RULE_FULL_CONTROL,
        });
    }
    // shared-with-me collections
    let Ok(rules) =
        services::address_book::collection_read_rules(&state.db, u.id, u.group_id).await
    else {
        return resp::error("Unable to list shared address book permissions");
    };
    let cids: Vec<i32> = rules.keys().map(|(_, id)| *id).collect();
    let Ok(mut collections) =
        services::address_book::collection_list_by_ids(&state.db, &cids).await
    else {
        return resp::error("Unable to list shared address books");
    };
    collections.sort_by_key(|book| book.id);
    let owner_ids: Vec<i32> = collections.iter().map(|c| c.user_id).collect();
    let Ok(owners) = services::user::list_by_ids(&state.db, &owner_ids).await else {
        return resp::error("Unable to load shared address book owners");
    };
    let owner_map: std::collections::HashMap<i32, entity::user::Model> =
        owners.into_iter().map(|u| (u.id, u)).collect();
    for c in &collections {
        if c.user_id == u.id {
            continue;
        }
        if let (Some(owner), Some(&rule)) =
            (owner_map.get(&c.user_id), rules.get(&(c.user_id, c.id)))
        {
            res.push(SharedProfilesPayload {
                guid: compose_guid(owner.group_id, owner.id, c.id),
                name: c.name.clone(),
                owner: owner.username.clone(),
                note: c.note.clone(),
                rule,
            });
        }
    }
    let mut res: Vec<SharedProfilesPayload> = res
        .into_iter()
        .filter(|profile| match q.name.as_deref().map(str::trim) {
            Some(name)
                if !user.console && !name.is_empty() && name != "-" && !name.contains('%') =>
            {
                profile.name == name
            }
            pattern => matches_ab_filter(&profile.name, pattern),
        })
        .collect();
    let total = res.len() as i64;
    let (page, page_size) = script_page(q.page, q.page_size);
    let start = usize::try_from((page - 1).saturating_mul(page_size)).unwrap_or(usize::MAX);
    res = res
        .into_iter()
        .skip(start)
        .take(usize::try_from(page_size).unwrap_or(usize::MAX))
        .collect();
    Json(json!({ "total": total, "data": res })).into_response()
}

pub async fn ab_shared_profile(
    State(state): State<AppState>,
    user: AddressBookUser,
    Query(q): Query<AbQuery>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &q.ab).await {
        Ok((uid, cid)) if cid > 0 => (uid, cid),
        _ => return resp::error("ItemNotFound"),
    };
    let rule = match services::address_book::effective_rule(
        &state.db, user.user.id, user.user.group_id, uid, cid,
    )
    .await
    {
        Ok(rule) if rule >= address_book_collection_rule::RULE_READ => rule,
        _ => return resp::error("NoAccess"),
    };
    let Ok(Some(book)) = services::address_book::collection_info_by_id(&state.db, cid).await else {
        return resp::error("ItemNotFound");
    };
    let Ok(Some(owner)) = services::user::info_by_id(&state.db, uid).await else {
        return resp::error("ItemNotFound");
    };
    Json(SharedProfilesPayload {
        guid: q.ab,
        name: book.name,
        owner: owner.username,
        note: book.note,
        rule,
    })
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct SharedAbForm {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub owner: String,
    pub info: Option<Value>,
}

impl SharedAbForm {
    fn has_shared_password(&self) -> bool {
        self.info
            .as_ref()
            .is_some_and(|info| info.get("password").is_some())
    }
}

pub async fn ab_shared_add(
    State(state): State<AppState>,
    user: AddressBookUser,
    Json(f): Json<SharedAbForm>,
) -> Response {
    if f.has_shared_password() {
        return resp::error("Shared address book passwords are not supported");
    }
    let name = f.name.trim();
    let note = f.note.as_deref().unwrap_or_default().trim();
    if name.is_empty() || name.chars().count() > 120 || note.chars().count() > 255 {
        return resp::error("ParamsError");
    }
    match services::address_book::create_collection_with_note(&state.db, user.user.id, name, note).await {
        Ok(row) => Json(json!({
            "guid": compose_guid(user.user.group_id, user.user.id, row.id),
            "name": row.name,
        }))
        .into_response(),
        Err(e) => resp::error(e.to_string()),
    }
}

pub async fn ab_shared_update_profile(
    State(state): State<AppState>,
    user: AddressBookUser,
    audit: super::security_audit::AuditContext,
    Json(f): Json<SharedAbForm>,
) -> Response {
    let (owner, collection) = match full_control_collection(&state, &user.user, &f.guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    if f.has_shared_password() {
        return resp::error("Shared address book passwords are not supported");
    }
    let new_name = if f.name.trim().is_empty() {
        collection.name.clone()
    } else {
        f.name.trim().to_string()
    };
    let new_owner = if f.owner.trim().is_empty() || f.owner.trim() == owner.username {
        owner.clone()
    } else {
        if !user.user.is_admin() {
            return resp::error("NoAccess");
        }
        match services::user::info_by_username(&state.db, f.owner.trim()).await {
            Ok(Some(row)) => row,
            _ => return resp::error("owner not found"),
        }
    };
    let note = f.note.as_deref().map(str::trim);
    if new_name != collection.name {
        audit.management("address_book.rename");
    }
    if new_name.chars().count() > 120 || note.is_some_and(|note| note.chars().count() > 255) {
        return resp::error("ParamsError");
    }
    if let Err(e) = services::address_book::update_collection_profile(
        &state.db, &collection, new_owner.id, &new_name, note,
    ).await {
        return resp::error(e.to_string());
    }
    Json(json!({
        "guid": compose_guid(new_owner.group_id, new_owner.id, collection.id),
        "name": new_name,
    }))
    .into_response()
}

pub async fn ab_shared_delete(
    State(state): State<AppState>,
    user: AddressBookUser,
    Json(guids): Json<Vec<String>>,
) -> Response {
    if guids.is_empty() || guids.len() > 250 {
        return resp::error("ParamsError");
    }
    let mut collections = std::collections::BTreeSet::new();
    for guid in guids {
        match check_guid(&state, &user.user, &guid).await {
            Ok((owner_id, id)) if id > 0 => {
                collections.insert((owner_id, id));
            }
            Ok(_) => return resp::error("ParamsError"),
            Err(message) => return resp::error(message),
        }
    }
    match services::address_book::delete_shared_collections(&state.db, user.user.id, &collections)
        .await
    {
        Ok(()) => "".into_response(),
        Err(DbErr::Custom(message)) => resp::error(message),
        Err(error) => {
            tracing::warn!(%error, "Shared address book deletion failed");
            resp::error("OperationFailed")
        }
    }
}

#[derive(Deserialize)]
pub struct AbQuery {
    #[serde(default)]
    pub ab: String,
}

#[derive(Deserialize, Default)]
pub struct AbPeersQuery {
    #[serde(default)]
    pub ab: String,
    #[serde(default)]
    #[serde(alias = "current")]
    pub page: Option<u64>,
    #[serde(default, rename = "pageSize")]
    pub page_size: Option<u64>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub alias: Option<String>,
    pub hostname: Option<String>,
    pub username: Option<String>,
    pub note: Option<String>,
    pub tag: Option<String>,
    pub tags: Option<String>,
}

pub async fn ab_peers(
    State(state): State<AppState>,
    user: AddressBookUser,
    Query(q): Query<AbPeersQuery>,
) -> Response {
    let tags = match (q.tag, q.tags) {
        (Some(_), Some(_)) => return resp::error("Specify tag or tags, not both"),
        (None, Some(tags)) => match serde_json::from_str::<Vec<String>>(&tags) {
            Ok(tags) if tags.iter().all(|tag| !tag.trim().is_empty()) => Some(tags),
            _ => return resp::error("Expected tags as an array of tag names"),
        },
        (Some(tag), None) if tag.is_empty() => Some(Vec::new()),
        (Some(tag), None) => Some(vec![tag]),
        (None, None) => None,
    };
    let (uid, cid) = match check_guid(&state, &user.user, &q.ab).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_read(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let Ok(mut abs) =
        services::address_book::list_by_user_and_collection(&state.db, uid, cid).await
    else {
        return resp::error("Unable to list address book peers");
    };
    abs = dedup_address_book_peers(abs);
    abs.retain(|ab| {
        matches_ab_filter(&ab.id, q.id.as_deref())
            && matches_ab_filter(&ab.alias, q.alias.as_deref())
            && matches_ab_filter(&ab.hostname, q.hostname.as_deref())
            && matches_ab_filter(&ab.username, q.username.as_deref())
            && matches_ab_filter(&ab.note, q.note.as_deref())
            && tags
                .as_deref()
                .is_none_or(|names| match ab.tags.as_array() {
                    Some(tags) if names.is_empty() => tags.is_empty(),
                    Some(tags) => names
                        .iter()
                        .all(|name| tags.iter().any(|tag| tag.as_str() == Some(name))),
                    None => names.is_empty(),
                })
    });
    let total = abs.len() as i64;
    let (page, page_size) = script_page(q.page, q.page_size);
    let start = usize::try_from((page - 1).saturating_mul(page_size)).unwrap_or(usize::MAX);
    let abs: Vec<address_book::Model> = abs
        .into_iter()
        .skip(start)
        .take(usize::try_from(page_size).unwrap_or(usize::MAX))
        .map(|mut peer| {
            if user.console {
                peer.password.clear();
                peer.hash.clear();
            }
            peer
        })
        .collect();
    Json(json!({
        "total": total,
        "data": abs,
        "licensed_devices": 99999,
    }))
    .into_response()
}

fn address_book_peer_is_newer(
    candidate: &address_book::Model,
    current: &address_book::Model,
) -> bool {
    match (candidate.updated_at.as_ref(), current.updated_at.as_ref()) {
        (Some(a), Some(b)) => a > b || (a == b && candidate.row_id > current.row_id),
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => candidate.row_id > current.row_id,
    }
}

fn prefer_peer_text(current: &mut String, candidate: String, candidate_is_newer: bool) {
    if !candidate.trim().is_empty() && (current.trim().is_empty() || candidate_is_newer) {
        *current = candidate;
    }
}

fn address_book_tags_non_empty(tags: &Value) -> bool {
    matches!(tags, Value::Array(items) if !items.is_empty())
}

fn merge_duplicate_address_book_peer(
    current: &mut address_book::Model,
    candidate: address_book::Model,
) {
    let candidate_is_newer = address_book_peer_is_newer(&candidate, current);
    let address_book::Model {
        row_id,
        id: _,
        username,
        password,
        hostname,
        alias,
        note,
        platform,
        tags,
        hash,
        user_id,
        force_always_relay,
        rdp_port,
        rdp_username,
        online,
        login_name,
        same_server,
        collection_id,
        created_at,
        updated_at,
    } = candidate;

    if candidate_is_newer {
        current.row_id = row_id;
        current.user_id = user_id;
        current.force_always_relay = force_always_relay;
        current.online = online;
        current.same_server = same_server;
        current.collection_id = collection_id;
        current.created_at = created_at;
        current.updated_at = updated_at;
    }

    prefer_peer_text(&mut current.username, username, candidate_is_newer);
    prefer_peer_text(&mut current.password, password, candidate_is_newer);
    prefer_peer_text(&mut current.hostname, hostname, candidate_is_newer);
    prefer_peer_text(&mut current.alias, alias, candidate_is_newer);
    prefer_peer_text(&mut current.note, note, candidate_is_newer);
    prefer_peer_text(&mut current.platform, platform, candidate_is_newer);
    prefer_peer_text(&mut current.hash, hash, candidate_is_newer);
    prefer_peer_text(&mut current.rdp_port, rdp_port, candidate_is_newer);
    prefer_peer_text(&mut current.rdp_username, rdp_username, candidate_is_newer);
    prefer_peer_text(&mut current.login_name, login_name, candidate_is_newer);
    if address_book_tags_non_empty(&tags)
        && (!address_book_tags_non_empty(&current.tags) || candidate_is_newer)
    {
        current.tags = tags;
    }
}

fn dedup_address_book_peers(abs: Vec<address_book::Model>) -> Vec<address_book::Model> {
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut peers = Vec::new();
    for ab in abs {
        if let Some(pos) = positions.get(&ab.id).copied() {
            merge_duplicate_address_book_peer(&mut peers[pos], ab);
        } else {
            positions.insert(ab.id.clone(), peers.len());
            peers.push(ab);
        }
    }
    peers
}

pub async fn ab_tags(
    State(state): State<AppState>,
    user: AddressBookUser,
    Path(guid): Path<String>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_read(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let tags = if user.console {
        services::tag::list_address_book_tags(&state.db, uid, cid).await
    } else {
        services::tag::list_by_user_and_collection(&state.db, uid, cid).await
    };
    match tags {
        Ok(tags) => Json(tags).into_response(),
        Err(_) if user.console => {
            (StatusCode::INTERNAL_SERVER_ERROR, "OperationFailed").into_response()
        }
        Err(_) => Json(Vec::<entity::tag::Model>::new()).into_response(),
    }
}

pub async fn ab_peer_add(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_write(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let g = |k: &str| {
        body.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let mut platform = g("platform");
    let mut username = g("username");
    let mut hostname = g("hostname");
    let id = g("id");
    let id = id.trim().to_owned();
    if id.is_empty() || id.len() > 128 {
        return resp::error(state.tr(&lang, "ParamsError"));
    }
    if platform.is_empty() || username.is_empty() || hostname.is_empty() {
        if let Ok(Some(peer)) = services::peer::find_by_id(&state.db, &id).await {
            platform = services::address_book::platform_from_os(&peer.os);
            username = peer.username;
            hostname = peer.hostname;
        }
    }
    let force_relay = match body.get("forceAlwaysRelay") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    };
    let tags = body.get("tags").cloned().unwrap_or(Value::Array(vec![]));
    let peer = address_book::Model {
        row_id: 0,
        id,
        username,
        password: g("password"),
        hostname,
        alias: g("alias"),
        note: g("note"),
        platform,
        tags,
        hash: g("hash"),
        user_id: uid,
        force_always_relay: force_relay,
        rdp_port: g("rdpPort"),
        rdp_username: g("rdpUsername"),
        online: false,
        login_name: g("loginName"),
        same_server: false,
        collection_id: cid,
        created_at: None,
        updated_at: None,
    };
    if let Err(e) = services::address_book::add_or_update(&state.db, peer).await {
        return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
    }
    "".into_response()
}

pub async fn ab_peer_del(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(ids): Json<Vec<String>>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_full_control(
        &state.db,
        user.user.id,
        user.user.group_id,
        uid,
        cid,
    )
    .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    if ids.is_empty() || ids.len() > 250 {
        return resp::error(state.tr(&lang, "ParamsError"));
    }
    let mut ids = ids;
    ids.sort_unstable();
    ids.dedup();
    match services::address_book::move_to_trash(&state.db, uid, cid, &ids).await {
        Ok(()) => "".into_response(),
        Err(DbErr::RecordNotFound(_)) => resp::error(state.tr(&lang, "ItemNotFound")),
        Err(_) => resp::error(state.tr(&lang, "OperationFailed")),
    }
}

pub async fn ab_peer_update(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_write(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let Some(id) = body.get("id").and_then(|v| v.as_str()) else {
        return resp::error(state.tr(&lang, "ParamsError"));
    };
    match services::address_book::update_fields_by_identity(&state.db, uid, id, cid, &body).await {
        Ok(true) => {}
        Ok(false) => return resp::error(state.tr(&lang, "ItemNotFound")),
        Err(e) => return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e)),
    }
    "".into_response()
}

// ---------- personal tags ----------

#[derive(Deserialize)]
pub struct TagAddForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: i64,
}

pub async fn ab_tag_add(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(t): Json<TagAddForm>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_write(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    if let Ok(Some(_)) =
        services::tag::info_by_user_name_collection(&state.db, uid, &t.name, cid).await
    {
        return resp::error(state.tr(&lang, "ItemExists"));
    }
    if let Err(e) = services::tag::create(&state.db, &t.name, t.color, uid, cid).await {
        return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
    }
    "".into_response()
}

#[derive(Deserialize)]
pub struct TagRenameForm {
    pub old: String,
    pub new: String,
    pub color: Option<i64>,
}

pub async fn ab_tag_rename(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(t): Json<TagRenameForm>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_write(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let tag =
        match services::tag::info_by_user_name_collection(&state.db, uid, &t.old, cid).await {
            Ok(Some(tag)) => tag,
            _ => return resp::error(state.tr(&lang, "ItemNotFound")),
        };
    let name = t.new.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return resp::error(state.tr(&lang, "ParamsError"));
    }
    if name != tag.name
        && services::tag::info_by_user_name_collection(&state.db, uid, name, cid)
            .await.is_ok_and(|known| known.is_some())
    {
        return resp::error(state.tr(&lang, "ItemExists"));
    }
    if let Err(e) = services::tag::rename_and_recolor(&state.db, &tag, name, t.color).await {
        return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
    }
    "".into_response()
}

#[derive(Deserialize)]
pub struct TagColorForm {
    pub name: String,
    #[serde(default)]
    pub color: i64,
}

pub async fn ab_tag_update(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(t): Json<TagColorForm>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_write(&state.db, user.user.id, user.user.group_id, uid, cid)
        .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    let mut tag =
        match services::tag::info_by_user_name_collection(&state.db, uid, &t.name, cid).await {
            Ok(Some(tag)) => tag,
            _ => return resp::error(state.tr(&lang, "ItemNotFound")),
        };
    tag.color = t.color;
    if let Err(e) = services::tag::update(&state.db, &tag).await {
        return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
    }
    "".into_response()
}

pub async fn ab_tag_del(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(names): Json<Vec<String>>,
) -> Response {
    let (uid, cid) = match check_guid(&state, &user.user, &guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    match services::address_book::can_full_control(
        &state.db,
        user.user.id,
        user.user.group_id,
        uid,
        cid,
    )
    .await
    {
        Ok(true) => {}
        _ => return resp::error("NoAccess"),
    }
    for name in names {
        match services::tag::info_by_user_name_collection(&state.db, uid, &name, cid).await {
            Ok(Some(tag)) => {
                if let Err(e) = services::tag::delete_with_peers(&state.db, &tag).await {
                    return resp::error(format!("{}{}", state.tr(&lang, "OperationFailed"), e));
                }
            }
            _ => return resp::error(state.tr(&lang, "ItemNotFound")),
        }
    }
    "".into_response()
}

#[derive(Deserialize, Default)]
pub struct AbRulesQuery {
    #[serde(default)]
    pub ab: String,
    #[serde(default)]
    #[serde(alias = "current")]
    pub page: Option<u64>,
    #[serde(default, rename = "pageSize")]
    pub page_size: Option<u64>,
}

#[derive(Serialize)]
struct AbRulePayload {
    guid: String,
    #[serde(rename = "type")]
    rule_type: String,
    user: String,
    group: String,
    rule: i32,
}

pub async fn ab_rules(
    State(state): State<AppState>,
    user: AddressBookUser,
    Query(q): Query<AbRulesQuery>,
) -> Response {
    let (_, collection) = match full_control_collection(&state, &user.user, &q.ab).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    let (page, page_size) = script_page(q.page, q.page_size);
    let rules = match services::address_book::rules_by_collection(
        &state.db,
        collection.id,
        page,
        page_size,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return resp::error(e.to_string()),
    };
    let user_ids: Vec<i32> = rules
        .list
        .iter()
        .filter(|r| r.r#type == address_book_collection_rule::RULE_TYPE_PERSONAL)
        .map(|r| r.to_id)
        .collect();
    let users = services::user::list_by_ids(&state.db, &user_ids)
        .await
        .unwrap_or_default();
    let user_names: std::collections::HashMap<i32, String> =
        users.into_iter().map(|u| (u.id, u.username)).collect();
    let groups = services::group::list(&state.db, 1, 9999)
        .await
        .map(|r| r.list)
        .unwrap_or_default();
    let group_names: std::collections::HashMap<i32, String> =
        groups.into_iter().map(|g| (g.id, g.name)).collect();
    let data: Vec<AbRulePayload> = rules
        .list
        .into_iter()
        .map(|r| {
            let (rule_type, user, group) =
                if r.r#type == address_book_collection_rule::RULE_TYPE_PERSONAL {
                    (
                        "user".to_string(),
                        user_names.get(&r.to_id).cloned().unwrap_or_default(),
                        String::new(),
                    )
                } else if r.to_id == 0 {
                    (
                        "everyone".to_string(),
                        String::new(),
                        "everyone".to_string(),
                    )
                } else {
                    (
                        "group".to_string(),
                        String::new(),
                        group_names.get(&r.to_id).cloned().unwrap_or_default(),
                    )
                };
            AbRulePayload {
                guid: r.id.to_string(),
                rule_type,
                user,
                group,
                rule: r.rule,
            }
        })
        .collect();
    resp::data_response(rules.total, data)
}

#[derive(Deserialize, Default)]
pub struct AbRuleForm {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub rule: i32,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub group: String,
}

pub async fn ab_rule_add(
    State(state): State<AppState>,
    user: AddressBookUser,
    audit: super::security_audit::AuditContext,
    Json(f): Json<AbRuleForm>,
) -> Response {
    let (owner, collection) = match full_control_collection(&state, &user.user, &f.guid).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    let (rule_type, to_id) = match resolve_rule_target(&state, &f).await {
        Ok(v) => v,
        Err(message) => return resp::error(message),
    };
    let mut row = match services::address_book::rule_info_by_type_to_cid(
        &state.db,
        rule_type,
        to_id,
        collection.id,
    )
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => address_book_collection_rule::Model {
            id: 0,
            user_id: owner.id,
            collection_id: collection.id,
            rule: f.rule,
            r#type: rule_type,
            to_id,
            created_at: None,
            updated_at: None,
        },
        Err(e) => return resp::error(e.to_string()),
    };
    row.rule = f.rule;
    row.user_id = owner.id;
    let saved = if row.id > 0 {
        match services::address_book::update_rule(&state.db, &row).await {
            Ok(_) => row,
            Err(e) => return resp::error(e.to_string()),
        }
    } else {
        match services::address_book::create_rule(&state.db, &row).await {
            Ok(row) => row,
            Err(e) => return resp::error(e.to_string()),
        }
    };
    audit.decision("address_book_grant", "accepted", "grant_saved");
    Json(json!({ "guid": saved.id.to_string(), "rule": saved.rule })).into_response()
}

pub async fn ab_rule_update(
    State(state): State<AppState>,
    user: AddressBookUser,
    audit: super::security_audit::AuditContext,
    Json(f): Json<AbRuleForm>,
) -> Response {
    if !(address_book_collection_rule::RULE_READ..=address_book_collection_rule::RULE_FULL_CONTROL)
        .contains(&f.rule)
    {
        return resp::error("ParamsError");
    }
    let Some(rule_id) = parse_i32(&f.guid) else {
        return resp::error("ParamsError");
    };
    let mut rule = match services::address_book::rule_info_by_id(&state.db, rule_id).await {
        Ok(Some(row)) => row,
        _ => return resp::error("ItemNotFound"),
    };
    if !can_control_collection_id(&state, &user.user, rule.collection_id).await {
        return resp::error("NoAccess");
    }
    rule.rule = f.rule;
    match services::address_book::update_rule(&state.db, &rule).await {
        Ok(_) => {
            audit.decision("address_book_grant", "accepted", "grant_updated");
            "".into_response()
        }
        Err(e) => resp::error(e.to_string()),
    }
}

pub async fn ab_rules_delete(
    State(state): State<AppState>,
    user: AddressBookUser,
    audit: super::security_audit::AuditContext,
    Json(guids): Json<Vec<String>>,
) -> Response {
    if guids.is_empty() || guids.len() > 250 {
        return resp::error("ParamsError");
    }
    let Some(ids) = guids.iter().map(|guid| parse_i32(guid)).collect::<Option<std::collections::BTreeSet<_>>>() else {
        return resp::error("ParamsError");
    };
    let mut scope = sea_orm::Condition::any();
    let mut collections = std::collections::BTreeSet::new();
    for id in &ids {
        let rule = match services::address_book::rule_info_by_id(&state.db, *id).await {
            Ok(Some(row)) => row,
            _ => return resp::error("ItemNotFound"),
        };
        if !can_control_collection_id(&state, &user.user, rule.collection_id).await {
            return resp::error("NoAccess");
        }
        collections.insert(rule.collection_id);
        scope = scope.add(sea_orm::Condition::all()
            .add(address_book_collection_rule::Column::Id.eq(rule.id))
            .add(address_book_collection_rule::Column::CollectionId.eq(rule.collection_id)));
    }
    let Ok(tx) = services::console_roles::authority_transaction(&state.db).await else {
        return resp::error("OperationFailed");
    };
    match address_book_collection_rule::Entity::delete_many().filter(scope).exec(&tx).await {
        Ok(result) if result.rows_affected == ids.len() as u64 => {
            for collection_id in collections {
                if services::address_book::clear_unshared_delegation(&tx, collection_id).await.is_err() {
                    return resp::error("OperationFailed");
                }
            }
            if tx.commit().await.is_err() {
                return resp::error("OperationFailed");
            }
        }
        _ => return resp::error("OperationFailed"),
    }
    if let Some(subject) = ids.first().filter(|_| ids.len() == 1) {
        audit.subject(*subject);
    }
    audit.decision("address_book_grant", "accepted", "grant_revoked");
    "".into_response()
}

async fn trash_book_scope(
    state: &AppState,
    caller: &entity::user::Model,
    guid: &str,
) -> Result<(i32, i32), &'static str> {
    let (uid, cid) = check_guid(state, caller, guid).await?;
    if services::address_book::can_full_control(&state.db, caller.id, caller.group_id, uid, cid)
        .await
        .unwrap_or(false)
    {
        Ok((uid, cid))
    } else {
        Err("NoAccess")
    }
}

pub async fn ab_trash_list(
    State(state): State<AppState>,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Query(q): Query<AbPeersQuery>,
) -> Response {
    let (uid, cid) = match trash_book_scope(&state, &user.user, &guid).await {
        Ok(scope) => scope,
        Err(message) => return resp::error(message),
    };
    let entries = match services::address_book::trash_entries(&state.db, uid, cid).await {
        Ok(entries) => entries,
        Err(_) => return resp::error("OperationFailed"),
    };
    let matches: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| {
            let book: address_book::Model = serde_json::from_value(entry.snapshot).ok()?;
            if !matches_ab_filter(&book.id, q.id.as_deref())
                || !matches_ab_filter(&book.hostname, q.hostname.as_deref())
                || !matches_ab_filter(&book.username, q.username.as_deref())
            {
                return None;
            }
            Some(json!({
                "row_id": entry.id,
                "id": book.id,
                "hostname": book.hostname,
                "username": book.username,
                "alias": book.alias,
                "note": book.note,
                "tags": book.tags,
                "deleted_at": entry.deleted_at.and_utc(),
            }))
        })
        .collect();
    let total = matches.len() as i64;
    let (page, size) = services::paginate(q.page.unwrap_or(1), q.page_size.unwrap_or(30));
    let start = (page - 1).saturating_mul(size);
    resp::data_response(total, matches.into_iter().skip(start as usize).take(size as usize).collect::<Vec<_>>())
}

#[derive(Deserialize)]
pub struct TrashEntryForm {
    pub id: Option<i32>,
}

pub async fn ab_trash_restore(
    State(state): State<AppState>,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(form): Json<TrashEntryForm>,
) -> Response {
    let (uid, cid) = match trash_book_scope(&state, &user.user, &guid).await {
        Ok(scope) => scope,
        Err(message) => return resp::error(message),
    };
    let Some(id) = form.id.filter(|id| *id > 0) else {
        return resp::error("ParamsError");
    };
    match services::address_book::restore_from_trash(&state.db, uid, cid, id).await {
        Ok(()) => resp::success(Value::Null),
        Err(DbErr::RecordNotFound(_)) => resp::error("ItemNotFound"),
        Err(DbErr::Custom(message)) => resp::error(message),
        Err(_) => resp::error("OperationFailed"),
    }
}

pub async fn ab_trash_purge(
    State(state): State<AppState>,
    user: AddressBookUser,
    audit: super::security_audit::AuditContext,
    Path(guid): Path<String>,
    Json(form): Json<TrashEntryForm>,
) -> Response {
    let (uid, cid) = match trash_book_scope(&state, &user.user, &guid).await {
        Ok(scope) => scope,
        Err(message) => return resp::error(message),
    };
    if form.id.is_some_and(|id| id <= 0) {
        return resp::error("ParamsError");
    }
    audit.management(if form.id.is_some() {
        "address_book.trash_delete"
    } else {
        "address_book.trash_clear"
    });
    match services::address_book::purge_trash(&state.db, uid, cid, form.id).await {
        Ok(()) => resp::success(Value::Null),
        Err(_) => resp::error("OperationFailed"),
    }
}

#[derive(Deserialize)]
pub struct AbImportForm {
    pub peer_ids: Vec<i32>,
}

pub async fn ab_peer_import(
    State(state): State<AppState>,
    user: AddressBookUser,
    Path(guid): Path<String>,
    Json(form): Json<AbImportForm>,
) -> Response {
    let (owner_id, collection_id) = match check_guid(&state, &user.user, &guid).await {
        Ok(scope) => scope,
        Err(message) => return resp::error(message),
    };
    if !services::address_book::can_write(
        &state.db, user.user.id, user.user.group_id, owner_id, collection_id,
    )
    .await
    .unwrap_or(false)
    {
        return resp::error("NoAccess");
    }
    if form.peer_ids.is_empty() || form.peer_ids.len() > 250 {
        return resp::error("ParamsError");
    }
    let mut ids = form.peer_ids;
    ids.sort_unstable();
    ids.dedup();
    let peers = match services::peer::list_by_row_ids(&state.db, &ids).await {
        Ok(peers) => peers,
        Err(_) => return resp::error("OperationFailed"),
    };
    if peers.len() != ids.len() || peers.iter().any(|peer| peer.user_id != user.user.id) {
        return resp::error("NoAccess");
    }
    match services::address_book::import_peers(&state.db, owner_id, collection_id, &peers).await {
        Ok(added) => resp::success(json!({ "added": added })),
        Err(_) => resp::error("OperationFailed"),
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn client_page_query_accepts_current_and_page_size_aliases() {
        let q: PageQuery = serde_json::from_value(json!({
            "current": 4,
            "pageSize": 12,
            "name": "alice",
            "group_name": "support"
        }))
        .unwrap();

        assert_eq!(q.page, Some(4));
        assert_eq!(q.page_size, Some(12));
        assert_eq!(q.name.as_deref(), Some("alice"));
        assert_eq!(q.group_name.as_deref(), Some("support"));
    }

    #[test]
    fn shared_address_book_queries_accept_script_pagination_aliases() {
        let profiles: AbProfilesQuery = serde_json::from_value(json!({
            "current": 2,
            "pageSize": 20,
            "name": "team"
        }))
        .unwrap();
        let peers: AbPeersQuery = serde_json::from_value(json!({
            "ab": "1-2-3",
            "current": 3,
            "pageSize": 15,
            "alias": "laptop"
        }))
        .unwrap();
        let rules: AbRulesQuery = serde_json::from_value(json!({
            "ab": "1-2-3",
            "current": 5,
            "pageSize": 8
        }))
        .unwrap();

        assert_eq!(profiles.page, Some(2));
        assert_eq!(profiles.page_size, Some(20));
        assert_eq!(profiles.name.as_deref(), Some("team"));
        assert_eq!(peers.ab, "1-2-3");
        assert_eq!(peers.page, Some(3));
        assert_eq!(peers.page_size, Some(15));
        assert_eq!(peers.alias.as_deref(), Some("laptop"));
        assert_eq!(rules.ab, "1-2-3");
        assert_eq!(rules.page, Some(5));
        assert_eq!(rules.page_size, Some(8));
    }

    #[test]
    fn script_page_defaults_and_clamps_to_positive_values() {
        assert_eq!(script_page(None, None), (1, 30));
        assert_eq!(script_page(Some(0), Some(0)), (1, 1));
    }

    #[test]
    fn dedup_address_book_peers_preserves_non_empty_alias() {
        let ts = |day| {
            chrono::NaiveDate::from_ymd_opt(2026, 6, day)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        };
        let peer = |row_id, alias: &str, updated_at| address_book::Model {
            row_id,
            id: "1380385931".to_string(),
            username: "czyt".to_string(),
            password: String::new(),
            hostname: "hpdev".to_string(),
            alias: alias.to_string(),
            note: alias
                .is_empty()
                .then(String::new)
                .unwrap_or_else(|| "机房 A 排 3".to_string()),
            platform: "Windows".to_string(),
            tags: serde_json::json!([]),
            hash: String::new(),
            user_id: 1,
            force_always_relay: false,
            rdp_port: String::new(),
            rdp_username: String::new(),
            online: false,
            login_name: String::new(),
            same_server: false,
            collection_id: 1,
            created_at: None,
            updated_at: Some(updated_at),
        };

        let peers =
            dedup_address_book_peers(vec![peer(1, "公司开发台式机", ts(17)), peer(3, "", ts(18))]);

        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].alias, "公司开发台式机");
        assert_eq!(peers[0].note, "机房 A 排 3");
        assert_eq!(peers[0].row_id, 3);
    }
}

#[cfg(test)]
pub(crate) mod deployment_tests {
    use super::*;
    use crate::config::{Config, RecordStorage};
    use crate::i18n::I18n;
    use crate::support::admin_config::{AdminConfigStore, AdminPanelConfig};
    use crate::support::disconnect_store::DisconnectStore;
    use crate::support::jwt::Jwt;
    use crate::support::login_limiter::{LoginLimiter, SecurityPolicy};
    use crate::support::oauth_cache::OauthCache;
    use crate::support::record_storage_config::RecordStorageConfigStore;
    use crate::support::webclient_config::{WebClientConfig, WebClientConfigStore};
    use sea_orm::{
        ActiveModelTrait, ConnectionTrait, Database, DatabaseConnection, DbBackend, Schema,
    };
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration as StdDuration;

    async fn setup_db() -> DatabaseConnection {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(DbBackend::Sqlite);
        db.execute(backend.build(&schema.create_table_from_entity(entity::user::Entity)))
            .await
            .unwrap();
        db.execute(backend.build(&schema.create_table_from_entity(entity::ldap_identity::Entity)))
            .await
            .unwrap();
        db.execute(backend.build(&schema.create_table_from_entity(peer::Entity)))
            .await
            .unwrap();
        entity::user::ActiveModel {
            id: Set(7),
            username: Set("deployer".to_string()),
            status: Set(entity::user::STATUS_ENABLE),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        db
    }

    pub(crate) fn test_state(db: DatabaseConnection) -> AppState {
        let config = Config::default();
        AppState {
            features: Arc::new(crate::features::FeatureStore::new(&PathBuf::from("/tmp/rustdesk-console-test-config.yaml"))),
            db,
            blocklist_pairing: Arc::new(Default::default()),
            config: Arc::new(config.clone()),
            jwt: Arc::new(Jwt::new("test", StdDuration::from_secs(3600))),
            limiter: Arc::new(LoginLimiter::new(SecurityPolicy {
                captcha_threshold: -1,
                ban_threshold: 0,
                attempts_window: StdDuration::from_secs(60),
                ban_duration: StdDuration::from_secs(60),
            })),
            i18n: Arc::new(I18n::load("en")),
            oauth_cache: Arc::new(OauthCache::new()),
            disconnect_store: Arc::new(DisconnectStore::new()),
            wake_on_lan: Arc::new(crate::support::wake_on_lan::WakeOnLan::new()),
            external_webclient: None,
            admin_config: Arc::new(AdminConfigStore::new(
                PathBuf::from("/tmp/rustdesk-console-test-config.yaml"),
                AdminPanelConfig::from(&config.admin),
            )),
            webclient_config: Arc::new(WebClientConfigStore::new(
                PathBuf::from("/tmp/rustdesk-console-test-config.yaml"),
                WebClientConfig::default(),
            )),
            record_storage_config: Arc::new(RecordStorageConfigStore::new(
                PathBuf::from("/tmp/rustdesk-console-test-config.yaml"),
                RecordStorage::default(),
            )),
            start_time: Arc::new(String::new()),
            version: Arc::new("test".to_string()),
        }
    }

    pub(super) async fn directory_state() -> AppState {
        let db = setup_db().await;
        let backend = db.get_database_backend();
        let schema = Schema::new(DbBackend::Sqlite);
        for statement in [
            schema.create_table_from_entity(group::Entity),
            schema.create_table_from_entity(entity::device_group::Entity),
            schema.create_table_from_entity(entity::connection_grant::Entity),
            schema.create_table_from_entity(entity::system_setting::Entity),
            schema.create_table_from_entity(entity::device_preference::Entity),
        ] {
            db.execute(backend.build(&statement)).await.unwrap();
        }
        group::ActiveModel {
            id: Set(1),
            name: Set("Shared".into()),
            r#type: Set(group::TYPE_SHARE),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        for (user_id, username, status) in [(8, "disabled", 2), (9, "colleague", 1)] {
            user::ActiveModel {
                id: Set(user_id),
                username: Set(username.into()),
                group_id: Set(1),
                status: Set(status),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        for (name, user_id, status) in [
            ("disabled", 7, 2),
            ("own", 7, 1),
            ("other", 8, 1),
            ("unowned", 0, 1),
        ] {
            peer::ActiveModel {
                id: Set(name.into()),
                user_id: Set(user_id),
                status: Set(status),
                group_id: Set(1),
                alias: Set(format!("{name} note")),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        for name in ["Desktops", "Servers"] {
            entity::device_group::ActiveModel {
                name: Set(name.into()),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        test_state(db)
    }

    async fn directory_response(response: Response) -> Value {
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn review_cli_limits_regular_accounts_to_their_own_assignments() {
        let state = directory_state().await;
        let current = services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap();
        for extra in [
            json!({"user_name":"colleague"}),
            json!({"device_group_name":"Desktops"}),
            json!({"strategy_name":"restricted"}),
        ] {
            let mut form = json!({"id":"review-device","uuid":"review-uuid"});
            form.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let auth = DeploymentAuth {
                user: Some(current.clone()),
                token: String::new(),
                deployment_token: None,
            };
            assert_eq!(
                apply_device_cli_assignment(&state, &auth, &serde_json::from_value(form).unwrap())
                    .await
                    .unwrap_err(),
                "UNAUTHORIZED"
            );
            assert!(services::peer::find_by_id(&state.db, "review-device")
                .await
                .unwrap()
                .is_none());
        }
        for (is_admin, target) in [(false, "deployer"), (true, "colleague")] {
            let mut caller = current.clone();
            caller.is_admin = Some(is_admin);
            let auth = DeploymentAuth {
                user: Some(caller),
                token: String::new(),
                deployment_token: None,
            };
            let form = serde_json::from_value(
                json!({"id":format!("review-{target}"),"uuid":"review-uuid","user_name":target}),
            )
            .unwrap();
            let result = apply_device_cli_assignment(&state, &auth, &form).await;
            if is_admin {
                assert!(result.is_ok());
            } else {
                assert_eq!(result.unwrap_err(), "UNAUTHORIZED");
            }
        }
        let auth = DeploymentAuth {
            user: Some(current),
            token: String::new(),
            deployment_token: None,
        };
        let form =
            serde_json::from_value(json!({"id":"review-colleague","uuid":"review-uuid"})).unwrap();
        assert_eq!(
            apply_device_cli_assignment(&state, &auth, &form)
                .await
                .unwrap_err(),
            "UNAUTHORIZED"
        );
        let form = serde_json::from_value(
            json!({"id":"review-token","uuid":"review-uuid","user_name":"colleague"}),
        )
        .unwrap();
        prepare_deployment(&state.db).await;
        assert!(
            apply_device_cli_assignment(&state, &deployment_auth(), &form)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn review_client_logout_reports_a_database_failure() {
        let state = test_state(setup_db().await);
        let current = services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap();
        let response = logout(
            State(state),
            RustClientUser {
                user: current,
                token: "token".into(),
            },
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(directory_response(response).await["error"].is_string());
    }
    #[tokio::test]
    async fn client_directory_users_filter_status_before_paginating_without_expanding_scope() {
        let state = directory_state().await;
        let current = services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap();
        let mut admin = current.clone();
        admin.is_admin = Some(true);
        for (current, query, expected_total, expected_name) in [
            (
                admin.clone(),
                json!({"current":2,"pageSize":1,"status":1}),
                2,
                "colleague",
            ),
            (admin, json!({"current":2,"pageSize":1}), 3, "disabled"),
            (current, json!({"status":1}), 1, "deployer"),
            (
                services::user::info_by_id(&state.db, 9)
                    .await
                    .unwrap()
                    .unwrap(),
                json!({"status":1}),
                1,
                "colleague",
            ),
        ] {
            let response = group_users(
                State(state.clone()),
                HeaderMap::new(),
                RustClientUser {
                    user: current,
                    token: String::new(),
                },
                Query(serde_json::from_value(query).unwrap()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            let body = directory_response(response).await;
            assert_eq!(body["total"], expected_total);
            assert_eq!(body["data"].as_array().unwrap().len(), 1);
            assert_eq!(body["data"][0]["name"], expected_name);
        }
    }

    #[tokio::test]
    async fn client_directory_peers_include_admin_cross_group_devices_and_preserve_peer_status() {
        let state = directory_state().await;
        let current = services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap();
        let mut admin = current.clone();
        admin.is_admin = Some(true);
        for (current, query, expected_total, expected_id, expected_status) in [
            (
                admin.clone(),
                json!({"current":2,"pageSize":1,"status":1}),
                3,
                "other",
                1,
            ),
            (
                admin.clone(),
                json!({"current":3,"pageSize":1,"status":1}),
                3,
                "unowned",
                1,
            ),
            (admin, json!({"current":1,"pageSize":1}), 4, "disabled", 2),
            (current, json!({"status":1}), 1, "own", 1),
            (
                services::user::info_by_id(&state.db, 9)
                    .await
                    .unwrap()
                    .unwrap(),
                json!({"status":1}),
                1,
                "other",
                1,
            ),
        ] {
            let response = group_peers(
                State(state.clone()),
                RustClientUser {
                    user: current,
                    token: String::new(),
                },
                Query(serde_json::from_value(query).unwrap()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            let body = directory_response(response).await;
            assert_eq!(body["total"], expected_total);
            assert_eq!(body["data"].as_array().unwrap().len(), 1);
            assert_eq!(body["data"][0]["id"], expected_id);
            assert_eq!(body["data"][0]["status"], expected_status);
            assert_eq!(body["data"][0]["note"], format!("{expected_id} note"));
        }
    }

    #[tokio::test]
    async fn client_directory_device_groups_page_with_a_real_total_and_retain_admin_access() {
        let state = directory_state().await;
        let mut current = services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap();
        for is_admin in [true, false] {
            current.is_admin = Some(is_admin);
            let response = device_group_accessible(
                State(state.clone()),
                RustClientUser {
                    user: current.clone(),
                    token: String::new(),
                },
                Query(serde_json::from_value(json!({"current":2,"pageSize":1})).unwrap()),
            )
            .await;
            if is_admin {
                assert_eq!(response.status(), StatusCode::OK);
                let body = directory_response(response).await;
                assert_eq!(body["total"], 2);
                assert_eq!(body["data"].as_array().unwrap().len(), 1);
                assert_eq!(body["data"][0]["name"], "Servers");
            } else {
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(directory_response(response).await, json!({"total":0,"data":[]}));
            }
        }
    }

    #[tokio::test]
    async fn switch_grant_route_rejects_unavailable_control_and_oversized_body() {
        use axum::{body::{to_bytes, Body}, http::{Request, StatusCode}};
        use tower::ServiceExt;

        let mut state = test_state(DatabaseConnection::Disconnected);
        Arc::make_mut(&mut state.config).admin.id_server_port = 0;
        let app = crate::http::router::build(state);
        let grant = json!({
            "id": "123456789",
            "switch_code_verifier": "A".repeat(43) + "=",
            "timestamp": "1793232000",
            "signature": "A".repeat(86) + "==",
        });
        let request = |body: String| Request::builder()
            .method("POST")
            .uri("/api/switch-grant")
            .header("content-type", "application/json")
            .body(Body::from(body)).unwrap();
        let response = app.clone().oneshot(request(grant.to_string())).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"accepted": false}));
        let response = app.oneshot(request(" ".repeat(1025))).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn uploaded_content_has_a_sandbox_and_cannot_override_its_mime_type() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;

        let app = crate::http::router::build(test_state(DatabaseConnection::Disconnected));
        let response = app.oneshot(Request::builder().uri("/upload/missing.html")
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.headers()["content-security-policy"], "sandbox; default-src 'none'");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    }

    #[tokio::test]
    async fn access_token_stops_authenticating_when_user_is_disabled() {
        let db = setup_db().await;
        let schema = Schema::new(DbBackend::Sqlite);
        db.execute(
            db.get_database_backend()
                .build(&schema.create_table_from_entity(entity::user_token::Entity)),
        )
        .await
        .unwrap();
        db.execute(
            db.get_database_backend()
                .build(&schema.create_table_from_entity(entity::system_setting::Entity)),
        )
        .await
        .unwrap();
        entity::user_token::ActiveModel {
            user_id: Set(7),
            token: Set("existing-token".to_string()),
            expired_at: Set(chrono::Utc::now().timestamp() + 3600),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        assert!(services::user::info_by_access_token(&db, "existing-token")
            .await
            .unwrap()
            .is_some());
        entity::user::ActiveModel {
            id: Set(7),
            status: Set(entity::user::STATUS_DISABLED),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap();
        assert!(services::user::info_by_access_token(&db, "existing-token")
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn password_login_preserves_legacy_hash_upgrade() {
        let db = setup_db().await;
        entity::user::ActiveModel {
            id: Set(7),
            password: Set(crate::support::password::md5_hex("passwordrustdesk-api")),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap();
        let user = services::user::info_by_username_password(
            &db,
            &Config::default(),
            "deployer",
            "password",
        )
        .await
        .unwrap()
        .unwrap();
        assert!(user.password.starts_with("$2"));
        assert_eq!(
            services::user::info_by_id(&db, 7)
                .await
                .unwrap()
                .unwrap()
                .password,
            user.password
        );
        assert!(services::user::info_by_username_password(
            &db,
            &Config::default(),
            "deployer",
            "wrong",
        )
        .await
        .unwrap()
        .is_none());
    }

    #[tokio::test]
    async fn banned_ip_cannot_submit_password_or_challenge_login() {
        let mut state = test_state(setup_db().await);
        state.limiter = Arc::new(LoginLimiter::new(SecurityPolicy {
            captcha_threshold: -1,
            ban_threshold: 1,
            attempts_window: StdDuration::from_secs(60),
            ban_duration: StdDuration::from_secs(60),
        }));
        state.limiter.record_failed_attempt("test-ip");
        for secret in ["", "challenge-secret"] {
            let native = login(
                State(state.clone()),
                AcceptLang("en".into()),
                ClientIp("test-ip".into()),
                HeaderMap::new(),
                crate::http::security_audit::AuditContext::default(),
                Json(LoginForm {
                    secret: secret.into(),
                    ..Default::default()
                }),
            )
            .await;
            let body = axum::body::to_bytes(native.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["error"], state.tr("en", "LoginBanned"));
            let admin = crate::http::admin::login(
                State(state.clone()),
                AcceptLang("en".into()),
                ClientIp("test-ip".into()),
                crate::http::security_audit::AuditContext::default(),
                HeaderMap::new(),
                Json(crate::http::admin::LoginForm {
                    secret: secret.into(),
                    ..Default::default()
                }),
            )
            .await;
            let body = axum::body::to_bytes(admin.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["code"], 101);
            assert_eq!(body["message"], state.tr("en", "LoginBanned"));
        }
    }

    #[tokio::test]
    async fn record_deletion_reports_failures_and_preserves_metadata() {
        for backend in ["s3", "local"] {
            let db = setup_db().await;
            let schema = Schema::new(DbBackend::Sqlite);
            db.execute(
                db.get_database_backend()
                    .build(&schema.create_table_from_entity(entity::record_file::Entity)),
            )
            .await
            .unwrap();
            let row = entity::record_file::ActiveModel {
                filename: Set("test.webm".into()),
                storage_backend: Set(backend.into()),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
            if backend == "local" {
                db.execute(sea_orm::Statement::from_string(
                    DbBackend::Sqlite,
                    "CREATE TRIGGER reject_record_delete BEFORE DELETE ON record_files BEGIN SELECT RAISE(FAIL, 'delete failed'); END;",
                ))
                .await
                .unwrap();
            }
            let state = test_state(db.clone());
            assert!(record_remove(&state, "test.webm").await.is_err());
            let admin = crate::http::admin::record_file_delete(
                State(state),
                AcceptLang("en".into()),
                crate::http::middleware::AdminUser {
                    auth_level: crate::services::user::AUTH_TOTP,
                    user: services::user::info_by_id(&db, 7).await.unwrap().unwrap(),
                    token: String::new(),
                },
                Json(crate::http::admin::IdForm { id: row.id }),
            )
            .await;
            let body = axum::body::to_bytes(admin.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["code"], 101);
            assert!(services::record_file::info_by_id(&db, row.id)
                .await
                .unwrap()
                .is_some());
        }
    }

    fn deployment_auth() -> DeploymentAuth {
        DeploymentAuth {
            user: None,
            token: "rdt_test".to_string(),
            deployment_token: Some(deployment_token::Model {
                id: 42,
                token_hash: "hash".to_string(),
                name: "test-token".to_string(),
                scopes: serde_json::to_string(&services::deployment::default_scopes()).unwrap(),
                default_user_id: 7,
                default_device_group_id: 5,
                default_strategy_id: 0,
                expires_at: 0,
                max_uses: 0,
                used_count: 0,
                revoked_at: 0,
                created_by: 1,
                created_at: None,
                updated_at: None,
            }),
        }
    }

    async fn prepare_deployment(db: &DatabaseConnection) {
        let schema = Schema::new(DbBackend::Sqlite);
        for mut statement in [
            schema.create_table_from_entity(entity::system_setting::Entity),
            schema.create_table_from_entity(entity::device_group::Entity),
            schema.create_table_from_entity(deployment_token::Entity),
            schema.create_table_from_entity(deployment_event::Entity),
        ] {
            statement.if_not_exists();
            db.execute(db.get_database_backend().build(&statement))
                .await
                .unwrap();
        }
        entity::device_group::ActiveModel {
            id: Set(5),
            name: Set("Enrollment".into()),
            ..Default::default()
        }.insert(db).await.unwrap();
        let mut token = deployment_auth().deployment_token.unwrap();
        token.max_uses = 1;
        let active: deployment_token::ActiveModel = token.into();
        active.insert(db).await.unwrap();
    }

    #[tokio::test]
    async fn concurrent_deploy_and_assign_share_one_token_use() {
        let db = setup_db().await;
        prepare_deployment(&db).await;
        let state = test_state(db.clone());
        let (deploy, assign) = tokio::join!(
            device_deploy(
                State(state.clone()),
                ClientIp("127.0.0.1".to_string()),
                deployment_auth(),
                crate::http::security_audit::AuditContext::default(),
                Json(DeviceDeployForm {
                    id: "deploy-1".into(),
                    uuid: "uuid-1".into(),
                    pk: String::new(),
                }),
            ),
            device_cli(
                State(state),
                ClientIp("127.0.0.1".to_string()),
                deployment_auth(),
                crate::http::security_audit::AuditContext::default(),
                Json(DeviceCliForm {
                    id: "assign-2".into(),
                    uuid: "uuid-2".into(),
                    ..Default::default()
                }),
            ),
        );
        let deploy = axum::body::to_bytes(deploy.into_body(), usize::MAX)
            .await
            .unwrap();
        let deploy: Value = serde_json::from_slice(&deploy).unwrap();
        let assign = axum::body::to_bytes(assign.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            usize::from(deploy["result"] == "OK") + usize::from(assign.is_empty()),
            1
        );
        let event = deployment_event::Entity::find()
            .filter(deployment_event::Column::Action.eq(deployment_event::ACTION_ASSIGN))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.peer_id, "assign-2");
        assert_eq!(event.token_id, 42);
        assert_eq!(deployment_event::Entity::find().count(&db).await.unwrap(), 2);
        assert_eq!(peer::Entity::find().count(&db).await.unwrap(), 1);
        assert_eq!(
            services::deployment::info_by_id(&db, 42)
                .await
                .unwrap()
                .unwrap()
                .used_count,
            1
        );
    }

    #[tokio::test]
    async fn deployment_rejects_unknown_targets_and_rolls_back_failed_assignments() {
        let db = setup_db().await;
        prepare_deployment(&db).await;
        let schema = Schema::new(DbBackend::Sqlite);
        for statement in [
            schema.create_table_from_entity(entity::strategy::Entity),
            schema.create_table_from_entity(entity::strategy_delivery::Entity),
            schema.create_table_from_entity(entity::strategy_assignment::Entity),
            schema.create_table_from_entity(address_book::Entity),
            schema.create_table_from_entity(address_book_collection::Entity),
        ] {
            db.execute(db.get_database_backend().build(&statement)).await.unwrap();
        }
        for (owner, group, policy) in [(8, 5, 0), (7, 6, 0), (7, 5, 8)] {
            let input = services::deployment::CreateTokenInput {
                name: "bad-default".into(),
                scopes: services::deployment::default_scopes(),
                default_user_id: owner,
                default_device_group_id: group,
                default_strategy_id: policy,
                expires_at: 0,
                max_uses: 1,
                created_by: 7,
            };
            assert!(services::deployment::create_token(&db, input).await.is_err());
        }
        assert_eq!(deployment_token::Entity::find().count(&db).await.unwrap(), 1);
        let mut state = test_state(db.clone());
        Arc::make_mut(&mut state.config).security.hbbs_admission_token = "a".repeat(32);
        let form = DeviceCliForm {
            id: "desk".into(),
            uuid: "uuid".into(),
            address_book_name: Some("Lab".into()),
            strategy_name: Some("missing".into()),
            ..Default::default()
        };
        assert!(apply_device_cli_assignment(&state, &deployment_auth(), &form).await.is_err());
        assert_eq!(address_book_collection::Entity::find().count(&db).await.unwrap(), 0);
        assert_eq!(address_book::Entity::find().count(&db).await.unwrap(), 0);
        let mut auth = deployment_auth();
        auth.deployment_token.as_mut().unwrap().default_strategy_id = 8;
        let deploy = |auth| device_deploy(
            State(state.clone()),
            ClientIp("127.0.0.1".into()),
            auth,
            crate::http::security_audit::AuditContext::default(),
            Json(DeviceDeployForm {
                id: " office-desk ".into(),
                uuid: "dXVpZA==".into(),
                pk: format!("{}=", "A".repeat(43)),
            }),
        );
        let failure = directory_response(deploy(auth).await).await;
        assert_eq!(failure["error"], "Failed to assign deployment strategy");
        let approval = directory_response(deploy(deployment_auth()).await).await;
        assert_eq!(approval["error"], "Failed to persist device approval");
        assert_eq!(peer::Entity::find().count(&db).await.unwrap(), 0);
        assert_eq!(services::deployment::info_by_id(&db, 42).await.unwrap().unwrap().used_count, 0);
        let table = schema.create_table_from_entity(entity::device_admission::Entity);
        db.execute(db.get_database_backend().build(&table)).await.unwrap();
        let success = directory_response(deploy(deployment_auth()).await).await;
        assert_eq!(success["result"], "OK");
        let exhausted = directory_response(deploy(deployment_auth()).await).await;
        assert_eq!(exhausted["error"], "Unauthorized");
        let events = deployment_event::Entity::find().all(&db).await.unwrap();
        assert!(events.iter().all(|event| event.peer_id == "office-desk"));
        assert!(events.iter().any(|event| event.result == "UNAUTHORIZED"));
        assert_eq!(entity::device_admission::Entity::find().count(&db).await.unwrap(), 1);
        assert_eq!(services::deployment::info_by_id(&db, 42).await.unwrap().unwrap().used_count, 1);
    }

    #[tokio::test]
    async fn deployment_upsert_persists_uuid_pk_and_rejects_conflicting_uuid() {
        let db = setup_db().await;
        prepare_deployment(&db).await;
        let auth = deployment_auth();
        let tx = services::console_roles::authority_transaction(&db).await.unwrap();
        let peer = upsert_deployed_peer(
            &tx,
            &auth,
            None,
            "desk-1",
            "uuid-1",
            Some("public-key-1"),
            None,
        )
        .await
        .unwrap();

        assert_eq!(peer.id, "desk-1");
        assert_eq!(peer.uuid, "uuid-1");
        assert_eq!(peer.pk, "public-key-1");
        assert_eq!(peer.user_id, 7);
        assert_eq!(peer.group_id, 5);
        tx.commit().await.unwrap();
        let stored = services::peer::find_by_id(&db, "desk-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.uuid, "uuid-1");
        assert_eq!(stored.pk, "public-key-1");
        assert_eq!(stored.user_id, 7);
        assert_eq!(stored.group_id, 5);

        for (uuid, result) in [("", "INVALID_INPUT"), ("uuid-2", "ID_TAKEN")] {
            let response = device_cli(
                State(test_state(db.clone())),
                ClientIp("127.0.0.1".into()),
                deployment_auth(),
                crate::http::security_audit::AuditContext::default(),
                Json(DeviceCliForm {
                    id: stored.id.clone(),
                    uuid: uuid.into(),
                    ..Default::default()
                }),
            )
            .await;
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            assert_eq!(body, result);
            let events = deployment_event::Entity::find().all(&db).await.unwrap();
            assert!(events.iter().any(|event| event.result == result));
        }

        let tx = services::console_roles::authority_transaction(&db).await.unwrap();
        let conflict = upsert_deployed_peer(
            &tx,
            &auth,
            None,
            "desk-1",
            "uuid-2",
            Some("public-key-2"),
            None,
        )
        .await;

        assert!(matches!(conflict, Err(DeviceDeployError::IdTaken)));
    }
}
