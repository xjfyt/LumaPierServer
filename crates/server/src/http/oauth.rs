//! OAuth/OIDC login endpoints, ports of `http/controller/api/ouath.go` and the
//! admin `Login` OAuth methods + `admin/oauth.go` bind/confirm/info. Drives the
//! authorize → callback → poll(auth-query) handshake via the in-memory cache.

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::http::api::request_public_base;
use crate::http::middleware::{AcceptLang, BackendUser, ClientIp};
use crate::http::response as resp;
use crate::http::security_audit::AuditContext;
use crate::services;
use crate::services::login_security::{ChallengeAudience, DeviceLoginInfo, LoginChallenge};
use crate::services::user::LoginProof;
use crate::state::AppState;
use crate::support::oauth_cache::{OauthCacheItem, ACTION_BIND, ACTION_LOGIN};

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
pub struct OidcAuthRequest {
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default, rename = "deviceInfo")]
    pub device_info: DeviceInfo,
}

async fn begin_value(
    state: &AppState,
    f: &OidcAuthRequest,
    device_type: &str,
) -> Result<serde_json::Value, String> {
    let auth = services::oauth::begin_auth(&state.config, &state.db, &f.op).await?;
    let poll_secret = crate::support::random::random_string(40);
    let code = format!("{}.{poll_secret}", auth.state);
    state.oauth_cache.set(
        &auth.state,
        OauthCacheItem {
            action: ACTION_LOGIN.into(),
            poll_secret,
            id: f.id.clone(),
            op: f.op.clone(),
            uuid: f.uuid.clone(),
            device_name: f.device_info.name.clone(),
            device_os: f.device_info.os.clone(),
            device_type: device_type.to_string(),
            verifier: auth.verifier,
            nonce: auth.nonce,
            provider_identity: auth.provider_identity,
            ..Default::default()
        },
        5 * 60,
    );
    Ok(json!({ "code": code, "url": auth.url }))
}

// ---------- client ----------

pub async fn oidc_auth(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    Json(f): Json<OidcAuthRequest>,
) -> Response {
    let client = super::api::client_login_type(&f.device_info.r#type);
    match begin_value(&state, &f, client).await {
        Ok(v) => resp::no_store(Json(v).into_response()),
        Err(message) => resp::error(state.tr(&lang, &message)),
    }
}

#[derive(Deserialize, Default)]
pub struct OidcAuthQuery {
    #[serde(default)]
    pub code: String,
}

enum OidcLogin {
    Session(entity::user::Model, entity::user_token::Model, &'static str),
    Challenge(entity::user::Model, LoginChallenge),
}

#[derive(Clone, Copy, Debug)]
enum PollError {
    Expired,
    Invalid,
    Pending,
    Failed,
    Provider(&'static str),
    ConsolePolicy(&'static str),
}

impl PollError {
    fn response(self, state: &AppState, lang: &str) -> Response {
        match self {
            Self::Expired => resp::error(state.tr(lang, "OauthExpired")),
            Self::Invalid => resp::error(state.tr(lang, "ParamsError")),
            Self::Pending => Json(json!({
                "message": "Authorization in progress, please login and bind",
                "error": "No authed oidc is found"
            }))
            .into_response(),
            Self::Failed => resp::error(state.tr(lang, "LoginFailed")),
            Self::Provider(message) => resp::fail(101, state.tr(lang, message)),
            Self::ConsolePolicy(message) => resp::fail(101, message),
        }
    }
}

/// Redeem an approved attempt once, then satisfy local authentication policy.
async fn auth_query_pre(
    state: &AppState,
    ip: &str,
    code: &str,
    client: ChallengeAudience,
    audit: &AuditContext,
) -> Result<OidcLogin, PollError> {
    let Some(pending) = state.oauth_cache.get_poll(code) else {
        audit.decision("federated", "rejected", "attempt_expired");
        return Err(PollError::Expired);
    };
    let console = matches!(client, ChallengeAudience::Console);
    if pending.action != ACTION_LOGIN
        || (pending.device_type == entity::login_log::CLIENT_WEB_ADMIN) != console
    {
        audit.decision("federated", "rejected", "invalid_attempt");
        return Err(PollError::Invalid);
    }
    if pending.user_id == 0 && pending.failure.is_none() {
        audit.decision("federated", "pending", "awaiting_provider");
        return Err(PollError::Pending);
    }
    let Some(v) = state.oauth_cache.take_ready_login(code, console) else {
        audit.decision("federated", "rejected", "attempt_expired");
        return Err(PollError::Expired);
    };
    if let Some(message) = v.failure {
        return Err(PollError::Provider(message));
    }
    let Some(account) = services::user::info_by_id(&state.db, v.user_id)
        .await
        .map_err(|_| PollError::Failed)?
        .filter(entity::user::Model::is_enabled)
    else {
        audit.decision("federated", "rejected", "account_unavailable");
        return Err(PollError::Failed);
    };
    audit.subject(account.id);
    let device = DeviceLoginInfo {
        id: v.id,
        uuid: v.uuid,
        name: v.device_name,
        os: v.device_os,
        client_type: v.device_type,
        ip: ip.to_owned(),
        auto_login: false,
    };
    let webauth = v.op == entity::oauth::TYPE_WEBAUTH;
    let proof = if webauth {
        let Some(session_id) = v.source_session_id.filter(|_| state.config.app.web_sso) else {
            audit.decision("webauth", "rejected", "approval_unavailable");
            return Err(PollError::Provider("OauthApprovalUnavailable"));
        };
        LoginProof::WebSso { session_id }
    } else {
        let binding_id = v.binding_id.ok_or(PollError::Failed)?;
        if !services::oauth::binding_active(&state.db, &state.config, account.id, binding_id)
            .await
            .map_err(|_| PollError::Failed)?
        {
            return Err(PollError::Provider("OauthBindingRequired"));
        }
        let kind = services::login_security::required_verification(&state.db, &account, &device)
            .await
            .map_err(|_| PollError::Failed)?;
        if let Some(kind) = kind {
            // The bundled web viewer only handles a final token on its OAuth
            // poll. Direct it to web approval instead of consuming a challenge.
            if device.client_type == entity::login_log::CLIENT_WEB {
                audit.decision("federated", "rejected", "web_challenge_unsupported");
                return Err(PollError::Provider("OauthNativeVerification"));
            }
            let challenge = services::login_security::create_federated_challenge(
                &state.db,
                &account,
                &device,
                kind,
                &state.config.lang,
                binding_id,
            )
            .await
            .map_err(|_| PollError::Failed)?;
            audit.decision("federated", "pending", "challenge_issued");
            return Ok(OidcLogin::Challenge(account, challenge));
        }
        if console {
            super::admin::console_login_proof(state, &account)
                .await
                .map_err(PollError::ConsolePolicy)?
        } else {
            LoginProof::SingleFactor
        }
    };
    let method = if webauth { "webauth" } else { "federated" };
    let session = services::user::login_with_binding(
        &state.db,
        &state.jwt,
        &state.config,
        &account,
        services::user::LoginEvent {
            proof,
            client: device.client_type,
            device_id: device.id,
            uuid: device.uuid,
            ip: device.ip,
            login_type: entity::login_log::TYPE_OAUTH.to_owned(),
            platform: device.os,
        },
        v.binding_id,
    )
    .await
    .map_err(|_| {
        audit.decision(method, "rejected", "session_issue_denied");
        if webauth {
            PollError::Provider("OauthApprovalUnavailable")
        } else {
            PollError::Failed
        }
    })?;
    Ok(OidcLogin::Session(account, session, method))
}

pub async fn oidc_auth_query(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    audit: AuditContext,
    Query(q): Query<OidcAuthQuery>,
) -> Response {
    let avatar_base_url = request_public_base(&headers, &state);
    resp::no_store(
        match auth_query_pre(&state, &ip, &q.code, ChallengeAudience::Native, &audit).await {
            Ok(OidcLogin::Session(u, ut, method)) => {
                super::api::client_session_response(&audit, method, &u, ut, &avatar_base_url)
            }
            Ok(OidcLogin::Challenge(u, challenge)) => {
                super::api::client_challenge_response(&u, challenge, &avatar_base_url)
            }
            Err(PollError::Provider(message)) => resp::error(state.tr(&lang, message)),
            Err(error) => error.response(&state, &lang),
        },
    )
}

#[derive(Deserialize, Default)]
pub struct CallbackQuery {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub code: String,
}

fn render_template(state: &AppState, name: &str, message: &str, sub: &str) -> Response {
    let tpl = crate::assets::Resources::read_string(&format!("templates/{name}"))
        .unwrap_or_else(|| "<html><body>{{.message}}</body></html>".to_string());
    let message = json!(message).to_string().replace('<', "\\u003c");
    let html = tpl
        .replace("{{.message}}", &message)
        .replace("{{.sub_message}}", sub);
    let _ = state;
    Html(html).into_response()
}

pub async fn oauth_callback(
    State(state): State<AppState>,
    audit: AuditContext,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let Some(mut attempt) = state.oauth_cache.claim_callback(&q.state) else {
        return resp::no_store(render_template(
            &state,
            "oauth_fail.html",
            "OauthExpired",
            "",
        ));
    };
    let outcome = complete_provider_callback(&state, &q, &mut attempt).await;
    let return_to_console = attempt.device_type == entity::login_log::CLIENT_WEB_ADMIN;
    let binding = attempt.action == ACTION_BIND;
    let user_id = attempt.user_id;
    if let Err(message) = outcome {
        attempt.failure = Some(message);
        audit.decision("federated", "rejected", message);
    } else {
        if user_id != 0 {
            audit.subject(user_id);
        }
        audit.decision("federated", "pending", "provider_identity_verified");
    }
    if !state.oauth_cache.complete_callback(&q.state, attempt) {
        return resp::no_store(render_template(
            &state,
            "oauth_fail.html",
            "OauthExpired",
            "",
        ));
    }

    let response = if binding {
        Redirect::to("/_admin/#/my?oidc=bind").into_response()
    } else if return_to_console {
        Redirect::to("/_admin/#/login?oidc=return").into_response()
    } else if let Err(message) = outcome {
        render_template(&state, "oauth_fail.html", message, "")
    } else {
        render_template(&state, "oauth_success.html", "OauthSuccess", "")
    };
    resp::no_store(response)
}

async fn complete_provider_callback(
    state: &AppState,
    q: &CallbackQuery,
    attempt: &mut OauthCacheItem,
) -> Result<(), &'static str> {
    if q.code.is_empty() {
        return Err("OauthAuthorizationCancelled");
    }
    let provider = services::oauth::login_provider(&state.db, &state.config, &attempt.op)
        .await
        .map_err(|_| "OperationFailed")?
        .filter(|provider| {
            services::oauth::provider_identity(provider) == attempt.provider_identity
        })
        .ok_or("ConfigNotFound")?;
    let identity = services::oauth::callback(
        &state.config, &provider, &q.code, &attempt.verifier, &attempt.nonce,
    ).await.map_err(|error| {
        tracing::warn!(provider = %provider.op, %error, "OIDC callback could not verify the identity");
        "OauthFailed"
    })?;

    if attempt.action == ACTION_BIND {
        attempt.identity = Some(identity);
        return Ok(());
    }
    let allow_registration = provider.auto_register == Some(true)
        && services::login_security::registration_enabled(&state.db, state.config.app.register)
            .await
            .map_err(|_| "OperationFailed")?;
    let binding = services::oauth::resolve_identity(
        &state.db,
        &provider,
        &identity,
        allow_registration,
    )
    .await
    .map_err(|error| {
        tracing::warn!(provider = %provider.op, %error, "Could not resolve the OAuth binding");
        "OperationFailed"
    })?
    .ok_or("OauthBindingRequired")?;
    attempt.user_id = binding.user_id;
    attempt.binding_id = Some(binding.id);
    Ok(())
}

#[derive(Deserialize, Default)]
pub struct MessageParams {
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub msg: String,
}

pub async fn message(State(state): State<AppState>, Query(mp): Query<MessageParams>) -> Response {
    let mut res = String::new();
    if !mp.title.is_empty() {
        let t = state.i18n.translate(&mp.lang, &mp.title);
        res.push_str(&format!(";title={};", json!(t)));
    }
    if !mp.msg.is_empty() {
        let m = state.i18n.translate(&mp.lang, &mp.msg);
        res.push_str(&format!("msg = {};", json!(m)));
    }
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript")],
        res,
    )
        .into_response()
}

// ---------- admin ----------

pub async fn admin_oidc_auth(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    Json(f): Json<OidcAuthRequest>,
) -> Response {
    match begin_value(&state, &f, entity::login_log::CLIENT_WEB_ADMIN).await {
        Ok(v) => resp::no_store(resp::success(v)),
        Err(message) => resp::error(state.tr(&lang, &message)),
    }
}

pub async fn admin_oidc_auth_query(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    ClientIp(ip): ClientIp,
    audit: AuditContext,
    Query(q): Query<OidcAuthQuery>,
) -> Response {
    match auth_query_pre(&state, &ip, &q.code, ChallengeAudience::Console, &audit).await {
        Ok(OidcLogin::Session(u, ut, method)) => {
            super::admin::console_session_response(&audit, method, &u, ut)
        }
        Ok(OidcLogin::Challenge(u, challenge)) => {
            super::admin::console_challenge_response(&u, challenge, None)
        }
        Err(error) => error.response(&state, &lang),
    }
}

#[derive(Deserialize, Default)]
pub struct CodeForm {
    #[serde(default)]
    pub code: String,
}

/// Attach the current admin user to a webauth login request (≈ `Confirm`).
pub async fn admin_confirm(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: BackendUser,
    audit: AuditContext,
    Json(f): Json<CodeForm>,
) -> Response {
    if !state.config.app.web_sso || pending_webauth(&state, &f.code).is_none() {
        return resp::fail(101, state.tr(&lang, "OauthExpired"));
    }
    if services::user::validate_webauth_session(&state.db, user.user.id, user.user_token.id)
        .await
        .is_err()
    {
        audit.decision("webauth", "rejected", "approval_unavailable");
        return resp::fail(101, state.tr(&lang, "OauthApprovalUnavailable"));
    }
    if !state
        .oauth_cache
        .confirm_webauth(&f.code, user.user.id, user.user_token.id)
    {
        return resp::fail(101, state.tr(&lang, "OauthExpired"));
    }
    audit.decision("webauth", "accepted", "approval_granted");
    resp::success(serde_json::Value::Null)
}

#[derive(Deserialize, Default)]
pub struct BindForm {
    #[serde(default)]
    pub op: String,
}

pub async fn admin_to_bind(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: BackendUser,
    Json(f): Json<BindForm>,
) -> Response {
    if let Err(error) =
        services::oauth::validate_binding_session(&state.db, user.user.id, user.user_token.id).await
    {
        tracing::debug!(%error, user_id = user.user.id, "OIDC binding requires a fully verified session");
        return resp::fail(101, state.tr(&lang, "OauthVerifySession"));
    }
    let provider = match services::oauth::login_provider(&state.db, &state.config, &f.op).await {
        Ok(Some(provider)) => provider,
        _ => return resp::fail(101, state.tr(&lang, "ConfigNotFound")),
    };
    match services::oauth::user_thirds_by_user_id(&state.db, user.user.id).await {
        Ok(bindings)
            if bindings
                .iter()
                .any(|binding| services::oauth::binding_matches(binding, &provider)) =>
        {
            return resp::fail(101, state.tr(&lang, "OauthHasBindOtherUser"));
        }
        Err(_) => return resp::fail(101, state.tr(&lang, "OperationFailed")),
        _ => {}
    }
    let auth = match services::oauth::begin_auth(&state.config, &state.db, &f.op).await {
        Ok(auth) => auth,
        Err(error) => return resp::fail(101, state.tr(&lang, &error)),
    };
    let poll_secret = crate::support::random::random_string(40);
    let code = format!("{}.{poll_secret}", auth.state);
    state.oauth_cache.set(
        &auth.state,
        OauthCacheItem {
            action: ACTION_BIND.into(),
            source_session_id: Some(user.user_token.id),
            op: f.op,
            user_id: user.user.id,
            poll_secret,
            verifier: auth.verifier,
            nonce: auth.nonce,
            provider_identity: auth.provider_identity,
            ..Default::default()
        },
        5 * 60,
    );
    resp::no_store(resp::success(json!({ "code": code, "url": auth.url })))
}

pub async fn admin_bind_confirm(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    user: BackendUser,
    audit: AuditContext,
    Json(f): Json<CodeForm>,
) -> Response {
    let Some(attempt) =
        state
            .oauth_cache
            .take_ready_binding(&f.code, user.user.id, user.user_token.id)
    else {
        return resp::fail(101, state.tr(&lang, "OauthExpired"));
    };
    let Some(identity) = attempt.identity else {
        return resp::fail(101, state.tr(&lang, attempt.failure.unwrap_or("BindFail")));
    };
    let result = services::oauth::bind_user_with_session(
        &state.db,
        &state.config,
        user.user.id,
        user.user_token.id,
        &attempt.provider_identity,
        &attempt.op,
        &identity,
    )
    .await;
    match result {
        Ok(()) => {
            audit.subject(user.user.id);
            audit.management("oauth.bind");
            resp::no_store(resp::success(serde_json::Value::Null))
        }
        Err(sea_orm::DbErr::Custom(message)) if message == "OauthHasBindOtherUser" => {
            resp::fail(101, state.tr(&lang, "OauthHasBindOtherUser"))
        }
        Err(error)
            if matches!(
                error.sql_err(),
                Some(sea_orm::SqlErr::UniqueConstraintViolation(_))
            ) =>
        {
            resp::fail(101, state.tr(&lang, "OauthHasBindOtherUser"))
        }
        Err(error) => {
            tracing::warn!(%error, user_id = user.user.id, "Could not bind OAuth identity");
            resp::fail(101, state.tr(&lang, "BindFail"))
        }
    }
}

fn pending_webauth(state: &AppState, code: &str) -> Option<OauthCacheItem> {
    state.oauth_cache.get(code).filter(|attempt| {
        attempt.action == ACTION_LOGIN
            && attempt.op == entity::oauth::TYPE_WEBAUTH
            && attempt.user_id == 0
    })
}

pub async fn admin_info(
    State(state): State<AppState>,
    AcceptLang(lang): AcceptLang,
    _user: BackendUser,
    Query(q): Query<OidcAuthQuery>,
) -> Response {
    if q.code.is_empty() {
        return resp::fail(101, state.tr(&lang, "ParamsError"));
    }
    match pending_webauth(&state, &q.code).filter(|_| state.config.app.web_sso) {
        Some(v) => resp::no_store(resp::success(v)),
        None => resp::fail(101, state.tr(&lang, "OauthExpired")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use sea_orm::{
        ActiveModelTrait, ConnectionTrait, Database, DatabaseConnection, EntityTrait, Schema, Set,
    };
    use serde_json::Value;
    use std::sync::Arc;

    async fn login_state() -> AppState {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        for stmt in [
            schema.create_table_from_entity(entity::user::Entity),
            schema.create_table_from_entity(entity::user_token::Entity),
            schema.create_table_from_entity(entity::login_log::Entity),
            schema.create_table_from_entity(entity::system_setting::Entity),
            schema.create_table_from_entity(entity::oauth::Entity),
            schema.create_table_from_entity(entity::user_third::Entity),
            schema.create_table_from_entity(entity::login_verification::Entity),
            schema.create_table_from_entity(entity::totp_counter::Entity),
        ] {
            db.execute(backend.build(&stmt)).await.unwrap();
        }
        let mut state = crate::http::api::deployment_tests::test_state(db);
        let cfg = Arc::make_mut(&mut state.config);
        cfg.rustdesk.api_server = "https://console.example.test/".into();
        cfg.app.web_sso = true;
        state
    }

    async fn response_json(response: Response) -> Value {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    async fn start_webauth(state: &AppState) -> (String, String) {
        let response = oidc_auth(
            State(state.clone()),
            AcceptLang("en".into()),
            Json(OidcAuthRequest {
                op: entity::oauth::TYPE_WEBAUTH.into(),
                device_info: DeviceInfo {
                    r#type: entity::login_log::CLIENT_WEB_ADMIN.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )
        .await;
        let body = response_json(response).await;
        let code = body["code"].as_str().unwrap();
        let key = body["url"]
            .as_str()
            .unwrap()
            .strip_prefix("https://console.example.test/_admin/#/oauth/")
            .unwrap();
        assert_ne!(key, code);
        assert_eq!(
            state.oauth_cache.get_poll(code).unwrap().device_type,
            entity::login_log::CLIENT_NATIVE
        );
        (key.into(), code.into())
    }

    async fn native_poll(state: &AppState, code: &str) -> Value {
        let response = oidc_auth_query(
            State(state.clone()),
            AcceptLang("en".into()),
            ClientIp("127.0.0.1".into()),
            HeaderMap::new(),
            AuditContext::default(),
            Query(OidcAuthQuery { code: code.into() }),
        )
        .await;
        assert_eq!(response.headers()["cache-control"], "no-store");
        response_json(response).await
    }

    async fn bound_state(totp: bool) -> (AppState, tempfile::TempDir, String) {
        let mut state = login_state().await;
        let tmp = tempfile::tempdir().unwrap();
        let cfg = Arc::make_mut(&mut state.config);
        cfg.app.disable_pwd_login = true;
        cfg.security.totp_key_file = tmp.path().join("totp.key").display().to_string();
        let seed = services::login_security::generate_totp_secret();
        let sealed = crate::support::totp_vault::TotpVault::load(cfg, true)
            .unwrap()
            .seal(42, &seed)
            .unwrap();
        entity::user::ActiveModel {
            id: Set(42),
            username: Set("member".into()),
            is_admin: Set(Some(totp)),
            tfa_enabled: Set(totp),
            tfa_secret: Set(if totp { sealed } else { String::new() }),
            email_verification_enabled: Set(!totp),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        entity::oauth::ActiveModel {
            op: Set("SSO".into()),
            oauth_type: Set("oidc".into()),
            issuer: Set("https://issuer.example.test".into()),
            client_id: Set("fixture".into()),
            client_secret: Set("fixture-secret".into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        entity::user_third::ActiveModel {
            id: Set(7),
            user_id: Set(42),
            op: Set("SSO".into()),
            open_id: Set("subject".into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        (state, tmp, seed)
    }

    async fn native_verify(state: &AppState, secret: &str, email: &str, totp: &str) -> Value {
        use crate::http::api::{login, LoginForm};
        response_json(
            login(
                State(state.clone()),
                AcceptLang("en".into()),
                ClientIp("127.0.0.1".into()),
                HeaderMap::new(),
                AuditContext::default(),
                Json(LoginForm {
                    secret: secret.into(),
                    verification_code: email.into(),
                    tfa_code: totp.into(),
                    ..Default::default()
                }),
            )
            .await,
        )
        .await
    }

    #[tokio::test]
    async fn native_federated_totp_issues_one_admin_session_only_on_the_originating_route() {
        let (state, _tmp, seed) = bound_state(true).await;
        state.oauth_cache.set(
            "state",
            OauthCacheItem {
                user_id: 42,
                binding_id: Some(7),
                op: "SSO".into(),
                action: ACTION_LOGIN.into(),
                device_type: entity::login_log::CLIENT_NATIVE.into(),
                id: "original-device".into(),
                poll_secret: "poll".into(),
                ..Default::default()
            },
            300,
        );
        let challenge = native_poll(&state, "state.poll").await;
        assert_eq!(challenge["type"], "email_check");
        assert_eq!(challenge["tfa_type"], "tfa_check");
        assert_eq!(challenge["access_token"], "");
        assert_eq!(challenge["user"]["name"], "member");
        let secret = challenge["secret"].as_str().unwrap();
        let code = services::login_security::test_totp_code(&seed, 0);
        let wrong_route = crate::http::admin::login(
            State(state.clone()),
            AcceptLang("en".into()),
            ClientIp("127.0.0.1".into()),
            AuditContext::default(),
            HeaderMap::new(),
            Json(crate::http::admin::LoginForm {
                secret: secret.into(),
                tfa_code: code.clone(),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(response_json(wrong_route).await["code"], 101);
        let result = native_verify(&state, secret, "", &code).await;
        let token = result["access_token"].as_str().unwrap();
        let (account, session) = services::user::info_by_access_token(&state.db, token)
            .await
            .unwrap()
            .unwrap();
        assert!(account.is_admin());
        assert_eq!(session.auth_level, services::user::AUTH_TOTP);
        assert_eq!(session.device_id, "original-device");
        let log = entity::login_log::Entity::find()
            .one(&state.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(log.r#type, entity::login_log::TYPE_OAUTH);
        assert_eq!(log.client, entity::login_log::CLIENT_NATIVE);
        assert!(native_verify(&state, secret, "", &code).await["error"].is_string());
        assert!(native_poll(&state, "state.poll").await["error"].is_string());
    }

    #[tokio::test]
    async fn native_federated_email_requires_native_challenge_and_live_binding() {
        use entity::{login_log, login_verification};
        use sha2::{Digest, Sha256};
        let (state, _tmp, _) = bound_state(false).await;
        // Simulate an issued email code without configuring an outbound mail server.
        for (secret, client, binding) in [
            ("console", login_log::CLIENT_WEB_ADMIN, Some(7)),
            ("missing", login_log::CLIENT_NATIVE, None),
            ("valid", login_log::CLIENT_APP, Some(7)),
            ("revoked", login_log::CLIENT_NATIVE, Some(7)),
        ] {
            login_verification::ActiveModel {
                user_id: Set(42),
                secret: Set(secret.into()),
                kind: Set(login_verification::KIND_EMAIL.into()),
                device_type: Set(client.into()),
                federated: Set(true),
                oauth_binding_id: Set(binding),
                code_hash: Set(format!("{:x}", Sha256::digest(format!("{secret}:123456")))),
                expires_at: Set(chrono::Utc::now().timestamp() + 60),
                ..Default::default()
            }
            .insert(&state.db)
            .await
            .unwrap();
        }
        for secret in ["console", "missing"] {
            assert!(native_verify(&state, secret, "123456", "").await["error"].is_string());
        }
        assert!(services::login_security::verify_login_challenge(
            &state.db,
            &state.config,
            "console",
            Some("123456"),
            None,
            ChallengeAudience::Console
        )
        .await
        .is_ok());
        assert_eq!(
            native_verify(&state, "valid", "123456", "").await["type"],
            "access_token"
        );
        entity::user_third::Entity::delete_by_id(7)
            .exec(&state.db)
            .await
            .unwrap();
        assert!(native_verify(&state, "revoked", "123456", "").await["error"].is_string());
        assert_eq!(
            entity::user_token::Entity::find()
                .all(&state.db)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    async fn approve(state: &AppState, key: &str, admin: bool, level: i32) -> (Value, i32) {
        let user = entity::user::ActiveModel {
            username: Set(format!("user-{level}")),
            is_admin: Set(admin.then_some(true)),
            tfa_enabled: Set(matches!(
                level,
                services::user::AUTH_TOTP | services::user::AUTH_TRUSTED_BROWSER
            )),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        let user_token = entity::user_token::ActiveModel {
            user_id: Set(user.id),
            token: Set(format!("console-{level}")),
            auth_level: Set(level),
            expired_at: Set(chrono::Utc::now().timestamp() + 300),
            created_at: Set(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        let id = user_token.id;
        let response = admin_confirm(
            State(state.clone()),
            AcceptLang("en".into()),
            BackendUser {
                user,
                token: user_token.token.clone(),
                user_token,
            },
            AuditContext::default(),
            Json(CodeForm { code: key.into() }),
        )
        .await;
        (response_json(response).await, id)
    }

    #[tokio::test]
    async fn webauth_redeems_member_and_verified_administrator_approvals_once() {
        for (admin, level) in [(false, 0), (true, services::user::AUTH_TOTP)] {
            let state = login_state().await;
            let (key, code) = start_webauth(&state).await;
            assert_eq!(
                native_poll(&state, &code).await["error"],
                "No authed oidc is found"
            );
            assert_eq!(approve(&state, &key, admin, level).await.0["code"], 0);
            let body = native_poll(&state, &code).await;
            assert_eq!(body["type"], "access_token", "{body}");
            assert_eq!(body["user"]["is_admin"], admin);
            let token = body["access_token"].as_str().unwrap();
            let (_, session) = services::user::info_by_access_token(&state.db, token)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(session.auth_level, level);
            assert!(!session.renewable);
            assert_eq!(
                native_poll(&state, &code).await["error"],
                state.tr("en", "OauthExpired")
            );
        }
    }

    #[tokio::test]
    async fn webauth_rejects_limited_sessions_before_approval_and_rechecks_revocation() {
        use services::user::{AUTH_CONSOLE_ADMIN, AUTH_ENROLLMENT, AUTH_TRUSTED_BROWSER};
        let state = login_state().await;
        let (key, code) = start_webauth(&state).await;
        for level in [AUTH_CONSOLE_ADMIN, AUTH_ENROLLMENT, AUTH_TRUSTED_BROWSER] {
            let (error, _) = approve(&state, &key, true, level).await;
            assert_eq!(error["code"], 101);
            assert_eq!(error["message"], state.tr("en", "OauthApprovalUnavailable"));
            assert_eq!(state.oauth_cache.get_poll(&code).unwrap().user_id, 0);
        }
        let (result, session) = approve(&state, &key, false, 0).await;
        assert_eq!(result["code"], 0);
        entity::user_token::Entity::delete_by_id(session)
            .exec(&state.db)
            .await
            .unwrap();
        let body = native_poll(&state, &code).await;
        assert_eq!(body["error"], state.tr("en", "OauthApprovalUnavailable"));
        assert!(body.get("access_token").is_none());
    }

    #[tokio::test]
    async fn native_login_options_publish_deployment_provider_without_credentials() {
        let mut state = login_state().await;
        Arc::make_mut(&mut state.config).oidc = crate::config::Oidc {
            issuer: "https://login.example.test".into(),
            client_id: "test-client".into(),
            client_secret: "test-secret".into(),
            name: "SSO".into(),
            ..Default::default()
        };
        let options = response_json(crate::http::api::login_options(State(state)).await).await;
        assert_eq!(
            options,
            json!([
                r#"common-oidc/[{"name":"SSO"},{"name":"webauth"}]"#,
                "oidc/SSO",
                "oidc/webauth"
            ])
        );
    }

    #[tokio::test]
    async fn review_oauth_message_quotes_untrusted_text_as_one_js_string() {
        let state =
            crate::http::api::deployment_tests::test_state(DatabaseConnection::Disconnected);
        let text = "';alert(1);//\ntranslation";
        let response = message(
            State(state),
            Query(MessageParams {
                title: text.into(),
                msg: text.into(),
                ..Default::default()
            }),
        )
        .await;
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        let quoted = serde_json::to_string(text).unwrap();
        assert_eq!(body, format!(";title={quoted};msg = {quoted};"));
    }

    #[tokio::test]
    async fn oauth_templates_preserve_error_text_inside_the_inline_script() {
        let state =
            crate::http::api::deployment_tests::test_state(DatabaseConnection::Disconnected);
        let message = "Database error for 'name'\n</script><script>alert(1)</script>";
        for name in ["oauth_fail.html", "oauth_success.html"] {
            let response = render_template(&state, name, message, "");
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let html = String::from_utf8(body.to_vec()).unwrap();
            let literal = html
                .lines()
                .find_map(|line| line.trim().strip_prefix("var msg = "))
                .unwrap();
            assert!(!literal.contains('<'), "{name} must not close the script");
            assert_eq!(serde_json::from_str::<String>(literal).unwrap(), message);
        }
    }

    #[tokio::test]
    async fn oauth_binding_is_only_redeemed_by_the_originating_console_session() {
        let state =
            crate::http::api::deployment_tests::test_state(DatabaseConnection::Disconnected);
        state.oauth_cache.set(
            "state",
            OauthCacheItem {
                action: ACTION_BIND.into(),
                user_id: 1,
                source_session_id: Some(2),
                poll_secret: "secret".into(),
                ..Default::default()
            },
            300,
        );
        assert!(state
            .oauth_cache
            .take_ready_binding("state.secret", 1, 2)
            .is_none());
        let mut attempt = state.oauth_cache.claim_callback("state").unwrap();
        assert!(state.oauth_cache.claim_callback("state").is_none());
        attempt.identity = Some(services::oauth::OauthUser {
            open_id: "subject".into(),
            ..Default::default()
        });
        assert!(state.oauth_cache.complete_callback("state", attempt));
        assert!(state
            .oauth_cache
            .take_ready_binding("state.secret", 9, 2)
            .is_none());
        assert!(state
            .oauth_cache
            .take_ready_binding("state.secret", 1, 9)
            .is_none());
        assert!(state
            .oauth_cache
            .take_ready_binding("state", 1, 2)
            .is_none());
        assert!(state
            .oauth_cache
            .take_ready_binding("state.invalid", 1, 2)
            .is_none());
        assert!(state
            .oauth_cache
            .take_ready_binding("state.secret", 1, 2)
            .is_some());
        assert!(state
            .oauth_cache
            .take_ready_binding("state.secret", 1, 2)
            .is_none());
    }
}
