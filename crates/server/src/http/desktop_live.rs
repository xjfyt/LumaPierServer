//! Native, foreground desktop assistance. Only server-issued IDs are routable.
//! Routing state and media are local to this process and vanish on disconnect.
mod hub;
mod protocol;
mod transport;

use super::{middleware::RustClientUser, response};
use crate::{
    services::{
        desktop_devices::{self, Role},
        desktop_sessions,
    },
    state::AppState,
};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::StreamExt;
use hub::{Hub, Identity, Link, MAX_FRAME};
use sea_orm::DatabaseConnection;
use std::{
    sync::{LazyLock, Mutex, MutexGuard},
    time::Duration,
};

static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Mutex::default);
const RECHECK: Duration = Duration::from_secs(4);
const IO_TIMEOUT: Duration = Duration::from_secs(3);
// A v2 LAN candidate carries a public certificate and up to four endpoints.
const MAX_COMMAND: usize = 1280;
const MAX_CATALOG: usize = 416 * 1024;

fn supports_catalog(headers: &HeaderMap) -> bool {
    supports_extension(headers, "x-lumapier-catalog")
}

fn supports_extension(headers: &HeaderMap, name: &'static str) -> bool {
    let mut versions = headers.get_all(name).iter();
    supports_v2(headers) && versions.next().is_some_and(|v| v == "1") && versions.next().is_none()
}

fn transport_extensions(headers: &HeaderMap) -> hub::Extensions {
    let avc = supports_extension(headers, "x-lumapier-avc");
    hub::Extensions {
        tailnet: supports_extension(headers, "x-lumapier-tailnet"),
        avc,
        avc_recovery: avc && supports_extension(headers, "x-lumapier-avc-recovery"),
        feedback: supports_extension(headers, "x-lumapier-feedback"),
        mobile: hub::MobileCaps {
            control: supports_extension(headers, "x-lumapier-mobile-control"),
            android_host: supports_extension(headers, "x-lumapier-android-host"),
            display: supports_extension(headers, "x-lumapier-display"),
            lan: supports_extension(headers, "x-lumapier-mobile-lan"),
        },
    }
}

fn video_mode(headers: &HeaderMap) -> protocol::VideoMode {
    if !supports_extension(headers, "x-lumapier-regions") {
        protocol::VideoMode::Full
    } else if supports_extension(headers, "x-lumapier-atlas") {
        protocol::VideoMode::Atlas
    } else {
        protocol::VideoMode::Regions
    }
}

fn supports_v2(headers: &HeaderMap) -> bool {
    let mut versions = headers.get_all("x-lumapier-desktop").iter();
    versions.next().is_some_and(|v| v == "2") && versions.next().is_none()
}

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|error| {
        // Fail closed if a task panicked partway through a state transition.
        let mut state = error.into_inner();
        *state = Hub::default();
        HUB.clear_poison();
        state
    })
}

pub(super) fn presence(id: &str, owner: i32) -> Option<desktop_devices::MobileAvailability> {
    hub().presence(id, owner)
}

pub(super) fn overview() -> Option<crate::services::overview::DesktopOverview> {
    HUB.lock().ok().map(|hub| hub.overview())
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/desktop/live", get(connect))
}

async fn authenticate(db: &DatabaseConnection, token: &str) -> Result<Identity, StatusCode> {
    let unavailable = StatusCode::SERVICE_UNAVAILABLE;
    let (account, login) = desktop_sessions::authenticate(db, token)
        .await
        .map_err(|_| unavailable)?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if account.must_change_password {
        return Err(StatusCode::FORBIDDEN);
    }
    let local = desktop_devices::current(db, &account, &login)
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    Ok(Identity {
        id: local.id,
        owner: account.id,
        name: local.name,
        role: local.role,
        session: login.id,
    })
}

async fn connect(
    State(state): State<AppState>,
    headers: HeaderMap,
    caller: RustClientUser,
    ws: WebSocketUpgrade,
) -> Response {
    if headers.contains_key(header::ORIGIN)
        || headers.contains_key("api-token")
        || headers.get_all(header::AUTHORIZATION).iter().count() != 1
    {
        return response::unauthorized();
    }
    let identity = match authenticate(&state.db, &caller.token).await {
        Ok(identity) if identity.owner == caller.user.id => identity,
        Ok(_) => return response::unauthorized(),
        Err(status) => return status.into_response(),
    };
    let v2 = supports_v2(&headers);
    let extensions = transport_extensions(&headers);
    if !extensions.mobile.valid_for(identity.role, v2)
        || (headers.contains_key("x-lumapier-android-host") && !extensions.mobile.android_host)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Reserve atomically before upgrading. A competing process cannot replace
    // a live desktop. Dropping a failed upgrade also drops the reservation.
    let (owner, session, id) = (identity.owner, identity.session, identity.id.clone());
    let joined = hub().join(
        identity,
        v2,
        supports_catalog(&headers),
        video_mode(&headers),
        extensions,
    );
    let Some((link, outbound)) = joined else {
        return if hub().online(&id) {
            StatusCode::CONFLICT.into_response()
        } else {
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        };
    };
    let registration = Registration(link);
    ws.max_frame_size(MAX_FRAME)
        .max_message_size(MAX_FRAME)
        .on_upgrade(move |socket| {
            serve(
                socket,
                state.db,
                caller.token,
                owner,
                session,
                registration,
                outbound,
            )
        })
}

struct Registration(Link);

impl Drop for Registration {
    fn drop(&mut self) {
        hub().leave(&self.0);
    }
}

async fn serve(
    socket: WebSocket,
    db: DatabaseConnection,
    token: String,
    owner: i32,
    session: i32,
    registration: Registration,
    outbound: tokio::sync::mpsc::Receiver<hub::Packet>,
) {
    let link = &registration.0;
    let (tx, rx) = socket.split();
    transport::run(link, tx, rx, outbound, RECHECK, || async {
        authenticate(&db, &token).await.is_ok_and(|current| {
            current.owner == owner
                && current.session == session
                && current.id == link.id
                && current.role == link.role
        })
    })
    .await;
}
