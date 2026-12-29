//! Native LumaPier desktop identity. Shared groups and console administrator
//! privileges never add rows or grant write access to another user's directory.
#[cfg(test)]
mod tests;

use super::{middleware::RustClientUser, response};
use crate::{services::desktop_devices as devices, state::AppState};
use axum::{
    extract::{DefaultBodyLimit, FromRequestParts, State},
    http::{header, request::Parts, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use entity::{user, user_token};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::set_header::SetResponseHeaderLayer;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/desktop/remember", post(remember))
        .route("/api/desktop/register", post(register))
        .route("/api/desktop/devices", get(list))
        .route("/api/desktop/preference", post(save))
        .layer(DefaultBodyLimit::max(2048))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

struct Desktop(user::Model, user_token::Model);

#[async_trait::async_trait]
impl FromRequestParts<AppState> for Desktop {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        if parts.headers.contains_key("api-token")
            || parts.headers.get_all(header::AUTHORIZATION).iter().count() != 1
        {
            return Err(response::unauthorized());
        }
        let caller = RustClientUser::from_request_parts(parts, state).await?;
        let token = user_token::Entity::find()
            .filter(user_token::Column::UserId.eq(caller.user.id))
            .filter(user_token::Column::Token.eq(caller.token))
            .one(&state.db)
            .await
            .map_err(|e| failure(e.into()))?
            .ok_or_else(response::unauthorized)?;
        Ok(Self(caller.user, token))
    }
}

fn failure(error: devices::Error) -> Response {
    use devices::Error;
    let (status, code) = match error {
        Error::Forbidden => (StatusCode::FORBIDDEN, "desktop_access_denied"),
        Error::NotRegistered => (StatusCode::CONFLICT, "registration_required"),
        Error::Invalid => (StatusCode::BAD_REQUEST, "invalid_preference"),
        Error::Conflict => (StatusCode::CONFLICT, "preference_changed"),
        Error::Database(_) => (StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
    };
    (status, Json(json!({"error":code}))).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {}

async fn remember(
    State(state): State<AppState>,
    Desktop(_, token): Desktop,
    Json(_): Json<Register>,
) -> Result<Json<Value>, Response> {
    let access = crate::services::desktop_sessions::exchange(&state.db, &token)
        .await
        .map_err(failure)?;
    Ok(Json(json!({"code":0,"access_token":access})))
}

async fn register(
    State(state): State<AppState>,
    Desktop(account, token): Desktop,
    Json(_): Json<Register>,
) -> Result<Json<Value>, Response> {
    let id = devices::register(&state.db, &account, &token)
        .await
        .map_err(failure)?;
    Ok(Json(json!({"code":0,"id":id})))
}

async fn list(
    State(state): State<AppState>,
    Desktop(account, token): Desktop,
) -> Result<Json<Value>, Response> {
    devices::list(&state.db, &account, &token, super::desktop_live::presence)
        .await
        .map(Json)
        .map_err(failure)
}

async fn save(
    State(state): State<AppState>,
    Desktop(account, token): Desktop,
    Json(change): Json<devices::Change>,
) -> Result<Json<Value>, Response> {
    devices::save(&state.db, &account, &token, change)
        .await
        .map(Json)
        .map_err(failure)
}
