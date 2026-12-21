//! Personal desktop login inventory. Never returns a connection identifier.
#[cfg(test)]
mod tests;

use super::{middleware::RustClientUser, response, security_audit::AuditContext};
use crate::{services::login_devices as devices, state::AppState};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, FromRequestParts, Path, State},
    http::{header, request::Parts, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use tower_http::set_header::SetResponseHeaderLayer;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/login-devices", get(list))
        .route("/api/login-devices/:id/revoke", post(revoke))
        .layer(DefaultBodyLimit::max(128))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

struct Actor(RustClientUser);

#[async_trait::async_trait]
impl FromRequestParts<AppState> for Actor {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        if parts.headers.contains_key("api-token")
            || parts.headers.get_all(header::AUTHORIZATION).iter().count() != 1
        {
            return Err(response::unauthorized());
        }
        RustClientUser::from_request_parts(parts, state)
            .await
            .map(Self)
    }
}

fn failure(error: devices::Error) -> Response {
    use devices::Error;
    let (status, code) = match error {
        Error::Forbidden => (StatusCode::FORBIDDEN, "desktop_session_required"),
        Error::NotFound => (StatusCode::NOT_FOUND, "session_not_found"),
        Error::Current => (StatusCode::CONFLICT, "use_logout"),
        Error::Database(_) => (StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
    };
    (status, Json(json!({"error":code}))).into_response()
}

async fn list(State(state): State<AppState>, Actor(caller): Actor) -> Response {
    match devices::list(&state.db, &caller.user, &caller.token).await {
        Ok(page) => Json(page).into_response(),
        Err(error) => failure(error),
    }
}

async fn revoke(
    State(state): State<AppState>,
    Actor(caller): Actor,
    Path(id): Path<i32>,
    audit: AuditContext,
    _body: Bytes,
) -> Response {
    audit.subject(caller.user.id);
    audit.management("login_security.revoke_desktop_session");
    match devices::revoke(&state.db, &caller.user, &caller.token, id).await {
        Ok(()) => {
            audit.decision("desktop_session", "success", "other_session_revoked");
            Json(json!({"revoked":true})).into_response()
        }
        Err(error) => {
            audit.decision("desktop_session", "rejected", "session_not_revoked");
            failure(error)
        }
    }
}
