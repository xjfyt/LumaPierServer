//! Native, foreground desktop assistance. Only server-issued IDs are routable.
//! Routing state and media are local to this process and vanish on disconnect.
mod hub;
mod protocol;

use super::{middleware::RustClientUser, response};
use crate::{
    services::{desktop_devices, desktop_sessions},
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
use hub::{Hub, Identity, Link, MAX_FRAME};
use sea_orm::DatabaseConnection;
use std::{
    sync::{LazyLock, Mutex, MutexGuard},
    time::Duration,
};
use tokio::time::{interval, timeout, MissedTickBehavior};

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

pub(crate) fn online(id: &str) -> bool {
    hub().online(id)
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
    let id = desktop_devices::current(db, &account, &login)
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    let name = login
        .device_id
        .strip_prefix("lumapier-desktop:")
        .ok_or(StatusCode::FORBIDDEN)?;
    Ok(Identity {
        id,
        owner: account.id,
        name: name.to_string(),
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
    // Reserve atomically before upgrading. A competing process cannot replace
    // a live desktop. Dropping a failed upgrade also drops the reservation.
    let (owner, session, id) = (identity.owner, identity.session, identity.id.clone());
    let joined = hub().join(
        identity,
        supports_v2(&headers),
        supports_catalog(&headers),
        video_mode(&headers),
        transport_extensions(&headers),
    );
    let Some((link, outbound)) = joined else {
        return if online(&id) {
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
    mut socket: WebSocket,
    db: DatabaseConnection,
    token: String,
    owner: i32,
    session: i32,
    registration: Registration,
    mut outbound: tokio::sync::mpsc::Receiver<hub::Packet>,
) {
    let link = &registration.0;
    let mut verify = interval(RECHECK);
    verify.set_missed_tick_behavior(MissedTickBehavior::Skip);
    verify.tick().await;
    loop {
        tokio::select! {
            _ = verify.tick() => {
                let Ok(Ok(current)) = timeout(IO_TIMEOUT, authenticate(&db, &token)).await else { break };
                if current.owner != owner || current.session != session || current.id != link.id
                    || !hub().tick(link, true) { break; }
            }
            next = outbound.recv() => {
                let Some(packet) = next else { break };
                let Some(message) = hub().take(link, packet) else {
                    continue;
                };
                if !matches!(timeout(IO_TIMEOUT, socket.send(message)).await, Ok(Ok(()))) {
                    break;
                }
            }
            incoming = socket.recv() => {
                let keep = match incoming {
                    Some(Ok(Message::Text(text))) if text.len() <= MAX_CATALOG => {
                        let Some(mut command) = protocol::parse(&text, MAX_COMMAND) else { break };
                        if let protocol::Command::CatalogResult { ref rid, ref apps } = command {
                            // Decode only after checking the current recipient, outside
                            // the registry lock. Dispatch checks the grant again.
                            if !hub().expects_catalog(link,rid) { continue; }
                            if !protocol::valid_catalog(apps) {
                                command = protocol::Command::CatalogError { rid: rid.clone() };
                            }
                        }
                        hub().command(link, command)
                    }
                    Some(Ok(Message::Binary(bytes))) => hub().frame(link, bytes),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => true,
                    _ => false,
                };
                if !keep { break; }
            }
        }
    }
}
