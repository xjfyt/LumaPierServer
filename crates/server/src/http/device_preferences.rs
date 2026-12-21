//! Personal device metadata for a single authenticated account.
#[cfg(test)]
mod tests;
use super::{
    middleware::{BackendUser, RustClientUser},
    response,
};
use crate::{
    services::device_preferences::{self as prefs, Change, Error},
    state::AppState,
};
use axum::{
    extract::{FromRequestParts, Query, State},
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Require exactly one login session. Never use API-key authentication,
/// fallback from invalid headers or elevate console privileges here.
pub(super) struct AccountUser(i32);

#[async_trait::async_trait]
impl FromRequestParts<AppState> for AccountUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let count = |name: &str| parts.headers.get_all(name).iter().count();
        let user = match (count("authorization"), count("api-token")) {
            (1, 0) => RustClientUser::from_request_parts(parts, state).await?.user,
            (0, 1) => BackendUser::from_request_parts(parts, state).await?.user,
            _ => return Err(response::unauthorized()),
        };
        if user.id <= 0 || !user.is_enabled() || user.must_change_password {
            return Err(response::unauthorized());
        }
        Ok(Self(user.id))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Import {
    confirm: bool,
}

fn reply(result: Result<impl Serialize, Error>) -> Response {
    let response = match result {
        Ok(data) => Json(data).into_response(),
        Err(error) => {
            let (status, code) = match error {
                Error::Invalid => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_preference"),
                Error::NotFound => (StatusCode::NOT_FOUND, "device_not_found"),
                Error::Conflict => (StatusCode::CONFLICT, "preference_conflict"),
                Error::Limit => (StatusCode::PAYLOAD_TOO_LARGE, "import_limit"),
                Error::Db(_) => (StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
            };
            (status, Json(json!({"error":code}))).into_response()
        }
    };
    response::no_store(response)
}

pub(super) async fn get(
    State(state): State<AppState>,
    AccountUser(user_id): AccountUser,
    Query(target): Query<Target>,
) -> Response {
    reply(prefs::get(&state.db, user_id, &target.id).await)
}

pub(super) async fn save(
    State(state): State<AppState>,
    AccountUser(user_id): AccountUser,
    Json(change): Json<Change>,
) -> Response {
    reply(prefs::save(&state.db, user_id, change).await)
}

pub(super) async fn preview_import(
    State(state): State<AppState>,
    AccountUser(user_id): AccountUser,
) -> Response {
    reply(prefs::reconcile(&state.db, user_id, false).await)
}

pub(super) async fn import(
    State(state): State<AppState>,
    AccountUser(user_id): AccountUser,
    Json(import): Json<Import>,
) -> Response {
    if !import.confirm {
        return reply(Err::<(), _>(Error::Invalid));
    }
    reply(prefs::reconcile(&state.db, user_id, true).await)
}
