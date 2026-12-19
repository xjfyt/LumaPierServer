//! Machine-readable health and Prometheus metrics endpoints.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, MethodRouter};
use axum::Json;
use chrono::Utc;
use futures_util::future::{BoxFuture, FutureExt, Shared};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
use serde::Serialize;
use tokio::time::{timeout, Instant};

use entity::{audit_conn, audit_file, login_log, peer, user};

use crate::services::{active_connection, overview::uptime_seconds};
use crate::state::AppState;

const ONLINE_WINDOW_SECONDS: i64 = 90;
const CLIENT_PROBE_INTERVAL: Duration = Duration::from_secs(2);
const CLIENT_PROBE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Serialize)]
struct HealthResponse {
    #[serde(flatten)]
    health: ClientHealth,
    version: String,
    revision: &'static str,
    start_time: String,
    uptime_seconds: i64,
}

#[derive(Debug, Clone, Serialize)]
struct ClientHealth {
    status: &'static str,
    database: ComponentHealth,
}

#[derive(Debug, Clone, Serialize)]
struct ComponentHealth {
    status: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct MetricsSnapshot {
    version: String,
    uptime_seconds: i64,
    db_up: bool,
    users_total: u64,
    peers_total: u64,
    peers_online: u64,
    active_connections_total: u64,
    audit_conns_total: u64,
    audit_files_total: u64,
    login_logs_total: u64,
}

fn health_status(db_up: bool) -> (StatusCode, ClientHealth) {
    let (code, status, database) = if db_up {
        (StatusCode::OK, "ok", "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "degraded", "error")
    };
    (
        code,
        ClientHealth {
            status,
            database: ComponentHealth { status: database },
        },
    )
}

// Share one bounded ping per router, including failures. Finishing the probe even
// if a caller disconnects prevents repeated cancellations from draining the pool.
type Probe = Shared<BoxFuture<'static, bool>>;

#[derive(Default)]
struct ClientProbes(Mutex<Option<(Instant, Probe)>>);

impl ClientProbes {
    fn sample(
        &self,
        ping: impl Future<Output = Result<(), sea_orm::DbErr>> + Send + 'static,
    ) -> Probe {
        let mut current = self.0.lock().unwrap_or_else(|err| err.into_inner());
        if let Some((started, result)) = current.as_ref() {
            if started.elapsed() < CLIENT_PROBE_INTERVAL {
                return result.clone();
            }
        }
        let task =
            tokio::spawn(
                async move { matches!(timeout(CLIENT_PROBE_TIMEOUT, ping).await, Ok(Ok(()))) },
            );
        let result = task.map(|done| done.unwrap_or(false)).boxed().shared();
        *current = Some((Instant::now(), result.clone()));
        result
    }
}

pub(super) fn client_health() -> MethodRouter<AppState> {
    let probes = Arc::new(ClientProbes::default());
    get(move |State(state): State<AppState>| {
        let result = probes.sample(async move { state.db.ping().await });
        async move {
            let (code, health) = health_status(result.await);
            super::response::no_store((code, Json(health)).into_response())
        }
    })
}

pub async fn health(State(state): State<AppState>) -> Response {
    let (status_code, health) = health_status(state.db.ping().await.is_ok());
    (
        status_code,
        Json(HealthResponse {
            health,
            version: state.version.as_str().to_owned(),
            revision: option_env!("RUSTDESK_CONSOLE_BUILD_REVISION").unwrap_or("unknown"),
            start_time: state.start_time.as_str().to_owned(),
            uptime_seconds: uptime_seconds(state.start_time.as_str()),
        }),
    )
        .into_response()
}

pub async fn metrics(State(state): State<AppState>) -> Response {
    let snapshot = collect_metrics(&state).await.unwrap_or_else(|err| {
        tracing::warn!("failed to collect metrics: {err}");
        MetricsSnapshot {
            version: state.version.as_str().to_owned(),
            uptime_seconds: uptime_seconds(state.start_time.as_str()),
            db_up: false,
            ..Default::default()
        }
    });

    let mut response = format_metrics(&snapshot).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

async fn collect_metrics(state: &AppState) -> Result<MetricsSnapshot, sea_orm::DbErr> {
    state.db.ping().await?;

    let now = Utc::now().timestamp();
    let online_since = now - ONLINE_WINDOW_SECONDS;

    Ok(MetricsSnapshot {
        version: state.version.as_str().to_owned(),
        uptime_seconds: uptime_seconds(state.start_time.as_str()),
        db_up: true,
        users_total: user::Entity::find().count(&state.db).await?,
        peers_total: peer::Entity::find().count(&state.db).await?,
        peers_online: peer::Entity::find()
            .filter(peer::Column::LastOnlineTime.gte(online_since))
            .count(&state.db)
            .await?,
        active_connections_total: active_connection::count(&state.db).await?,
        audit_conns_total: audit_conn::Entity::find().count(&state.db).await?,
        audit_files_total: audit_file::Entity::find().count(&state.db).await?,
        login_logs_total: login_log::Entity::find().count(&state.db).await?,
    })
}

fn format_metrics(snapshot: &MetricsSnapshot) -> String {
    let version = escape_label_value(&snapshot.version);
    let db_up = u8::from(snapshot.db_up);

    format!(
        concat!(
            "# HELP rustdesk_console_info LumaPierServer build information.\n",
            "# TYPE rustdesk_console_info gauge\n",
            "rustdesk_console_info{{version=\"{version}\"}} 1\n",
            "# HELP rustdesk_console_uptime_seconds Seconds since the API server started.\n",
            "# TYPE rustdesk_console_uptime_seconds gauge\n",
            "rustdesk_console_uptime_seconds {uptime_seconds}\n",
            "# HELP rustdesk_console_db_up Database connectivity status, 1 for up and 0 for down.\n",
            "# TYPE rustdesk_console_db_up gauge\n",
            "rustdesk_console_db_up {db_up}\n",
            "# HELP rustdesk_console_users_total Total users.\n",
            "# TYPE rustdesk_console_users_total gauge\n",
            "rustdesk_console_users_total {users_total}\n",
            "# HELP rustdesk_console_peers_total Total registered peers.\n",
            "# TYPE rustdesk_console_peers_total gauge\n",
            "rustdesk_console_peers_total {peers_total}\n",
            "# HELP rustdesk_console_peers_online Peers seen in the last {online_window_seconds} seconds.\n",
            "# TYPE rustdesk_console_peers_online gauge\n",
            "rustdesk_console_peers_online {peers_online}\n",
            "# HELP rustdesk_console_active_connections_total Active connection rows reported by heartbeats.\n",
            "# TYPE rustdesk_console_active_connections_total gauge\n",
            "rustdesk_console_active_connections_total {active_connections_total}\n",
            "# HELP rustdesk_console_audit_conns_total Total connection audit rows.\n",
            "# TYPE rustdesk_console_audit_conns_total gauge\n",
            "rustdesk_console_audit_conns_total {audit_conns_total}\n",
            "# HELP rustdesk_console_audit_files_total Total file audit rows.\n",
            "# TYPE rustdesk_console_audit_files_total gauge\n",
            "rustdesk_console_audit_files_total {audit_files_total}\n",
            "# HELP rustdesk_console_login_logs_total Total login log rows.\n",
            "# TYPE rustdesk_console_login_logs_total gauge\n",
            "rustdesk_console_login_logs_total {login_logs_total}\n",
        ),
        version = version,
        uptime_seconds = snapshot.uptime_seconds,
        db_up = db_up,
        users_total = snapshot.users_total,
        peers_total = snapshot.peers_total,
        online_window_seconds = ONLINE_WINDOW_SECONDS,
        peers_online = snapshot.peers_online,
        active_connections_total = snapshot.active_connections_total,
        audit_conns_total = snapshot.audit_conns_total,
        audit_files_total = snapshot.audit_files_total,
        login_logs_total = snapshot.login_logs_total,
    )
}

fn escape_label_value(value: &str) -> String {
    value
        .replace('\\', r"\\")
        .replace('\n', r"\n")
        .replace('"', r#"\""#)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use serde_json::{json, Value};
    use tower::ServiceExt;

    use crate::http::{api::deployment_tests::test_state, router};

    async fn request(app: &axum::Router, path: &str, code: StatusCode) -> Value {
        let response = app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), code);
        if path == "/api/client-health" {
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn client_health_is_anonymous_minimal_and_scoped_to_one_router() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let app = router::build(test_state(db.clone()));
        let path = "/api/client-health";
        assert_eq!(
            request(&app, path, StatusCode::OK).await,
            json!({"status":"ok","database":{"status":"ok"}})
        );
        let internal = request(&app, "/health", StatusCode::OK).await;
        assert_eq!(internal["version"], "test");
        assert!(internal["revision"].is_string());
        assert!(internal["start_time"].is_string());
        assert!(internal["uptime_seconds"].is_number());
        let post = app
            .oneshot(Request::post(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);

        let other = router::build(test_state(db.clone()));
        db.close().await.unwrap();
        let failed = StatusCode::SERVICE_UNAVAILABLE;
        assert_eq!(
            request(&other, path, failed).await,
            json!({"status":"degraded","database":{"status":"error"}})
        );
        let internal = request(&other, "/health", failed).await;
        assert_eq!(internal["status"], "degraded");
        assert_eq!(internal["database"]["status"], "error");
        assert_eq!(internal["version"], "test");
    }

    #[tokio::test]
    async fn client_probes_share_timeouts_and_retry_after_expiry() {
        let probes = ClientProbes::default();
        let slow = probes.sample(std::future::pending());
        let concurrent = probes.sample(std::future::ready(Ok(())));
        let results = timeout(Duration::from_secs(4), async {
            tokio::join!(slow, concurrent)
        })
        .await
        .unwrap();
        assert_eq!(results, (false, false));
        probes.0.lock().unwrap().as_mut().unwrap().0 -= CLIENT_PROBE_INTERVAL;
        assert!(probes.sample(std::future::ready(Ok(()))).await);
    }

    #[test]
    fn metrics_format_includes_prometheus_gauges() {
        let snapshot = MetricsSnapshot {
            version: "0.2.3".to_string(),
            uptime_seconds: 42,
            db_up: true,
            users_total: 2,
            peers_total: 3,
            peers_online: 1,
            active_connections_total: 4,
            audit_conns_total: 5,
            audit_files_total: 6,
            login_logs_total: 7,
        };

        let body = format_metrics(&snapshot);

        assert!(body.contains("rustdesk_console_info{version=\"0.2.3\"} 1"));
        assert!(body.contains("rustdesk_console_db_up 1"));
        assert!(body.contains("rustdesk_console_peers_online 1"));
        assert!(body.contains("rustdesk_console_login_logs_total 7"));
    }

    #[test]
    fn metric_label_values_are_escaped() {
        assert_eq!(escape_label_value("a\"b\\c\nd"), r#"a\"b\\c\nd"#);
    }

    #[test]
    fn invalid_start_time_has_zero_uptime() {
        assert_eq!(uptime_seconds("not-a-date"), 0);
    }
}
