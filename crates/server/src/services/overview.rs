//! Admin overview aggregation for the console landing page.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Local, NaiveDateTime, Utc};
use sea_orm::sea_query::{Expr, Func};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseConnection, EntityTrait, PaginatorTrait,
    QueryFilter, QuerySelect,
};
use serde::Serialize;

use entity::{address_book, audit_alarm, audit_conn, audit_file, peer, share_record, user};

use super::{active_connection, audit, audit_devices, login_log, peer::Inspection};
mod activity;

pub(crate) const ONLINE_WINDOW_SECONDS: i64 = 90;
const RECENT_LIMIT: u64 = 6;

/// Restrict the number of audit calendar days (and SQL buckets) to the UI choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub enum ActivityPeriod {
    #[default]
    #[serde(rename = "7")]
    Week = 7,
    #[serde(rename = "30")]
    ThirtyDays = 30,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub generated_at: String,
    pub version: String,
    pub start_time: String,
    pub uptime_seconds: i64,
    pub totals: OverviewTotals,
    pub desktop_live: Option<DesktopOverview>,
    pub platforms: Vec<NameCount>,
    pub activity: Vec<activity::DailyActivity>,
    pub recent_logins: Vec<LoginSummary>,
    pub recent_connections: Vec<ConnectionSummary>,
}

/// Process-local desktop protocol counters. The managed hbbs fleet is counted separately.
#[derive(Debug, Clone, Serialize)]
pub struct DesktopOverview {
    pub online_devices: usize,
    pub active_sessions: usize,
    pub watch_sessions: usize,
    pub used_slots: usize,
    pub slot_limit: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewTotals {
    pub users: u64,
    pub admins: u64,
    pub devices: u64,
    pub online_devices: u64,
    pub offline_devices: u64,
    pub no_heartbeat_devices: u64,
    pub stale_devices: u64,
    pub disabled_devices: u64,
    pub ungrouped_devices: u64,
    pub unassigned_devices: u64,
    pub pending_admissions: u64,
    pub today_alerts: u64,
    pub active_connections: u64,
    pub address_books: u64,
    pub share_records: u64,
    pub login_logs: u64,
    pub audit_connections: u64,
    pub audit_files: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NameCount {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginSummary {
    pub id: i32,
    pub user_id: i32,
    pub display_name: String,
    pub client: String,
    pub ip: String,
    pub r#type: String,
    pub platform: String,
    pub created_at: Option<sea_orm::prelude::DateTime>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionSummary {
    pub id: i32,
    pub action: String,
    pub conn_id: i64,
    pub peer_id: String,
    pub from_peer: String,
    pub peer_name: String,
    pub from_name: String,
    pub end_status: &'static str,
    pub duration_seconds: Option<i64>,
    pub ip: String,
    pub created_at: Option<sea_orm::prelude::DateTime>,
}

async fn recent_logins(db: &DatabaseConnection) -> Result<Vec<LoginSummary>, sea_orm::DbErr> {
    let rows = login_log::query(Default::default())
        .limit(RECENT_LIMIT)
        .all(db)
        .await?;
    let ids: HashSet<_> = rows
        .iter()
        .map(|row| row.user_id)
        .filter(|id| *id > 0)
        .collect();
    let names: HashMap<_, _> = if ids.is_empty() {
        HashMap::new()
    } else {
        user::Entity::find()
            .select_only()
            .columns([
                user::Column::Id,
                user::Column::Nickname,
                user::Column::Username,
            ])
            .filter(user::Column::Id.is_in(ids))
            .into_tuple::<(i32, String, String)>()
            .all(db)
            .await?
            .into_iter()
            .map(|(id, nickname, username)| {
                let name = if nickname.trim().is_empty() {
                    username
                } else {
                    nickname
                };
                (id, name.trim().to_owned())
            })
            .collect()
    };
    Ok(rows
        .into_iter()
        .map(|row| LoginSummary {
            id: row.id,
            user_id: row.user_id,
            display_name: names.get(&row.user_id).cloned().unwrap_or_default(),
            client: row.client,
            ip: row.ip,
            r#type: row.r#type,
            platform: row.platform,
            created_at: row.created_at,
        })
        .collect())
}

async fn recent_connections(
    db: &DatabaseConnection,
) -> Result<Vec<ConnectionSummary>, sea_orm::DbErr> {
    let rows =
        audit::conn_rows_with_details(db, audit_conn::Entity::find(), 0, RECENT_LIMIT).await?;
    let ids = rows
        .iter()
        .flat_map(|report| [report.row.peer_id.as_str(), report.row.from_peer.as_str()]);
    let names = audit_devices::current_names(db, ids).await?;
    Ok(rows
        .into_iter()
        .map(|report| {
            let row = report.row;
            ConnectionSummary {
                id: row.id,
                action: row.action,
                conn_id: row.conn_id,
                peer_name: names.get(&row.peer_id).cloned().unwrap_or_default(),
                from_name: names.get(&row.from_peer).cloned().unwrap_or_default(),
                peer_id: row.peer_id,
                from_peer: row.from_peer,
                end_status: report.end_status,
                duration_seconds: report.duration_seconds,
                ip: row.ip,
                created_at: row.created_at,
            }
        })
        .collect())
}

pub async fn load(
    db: &DatabaseConnection,
    version: &str,
    start_time: &str,
    period: ActivityPeriod,
    desktop_live: Option<DesktopOverview>,
) -> Result<Overview, sea_orm::DbErr> {
    let now = Utc::now();
    let fleet = fleet_summary(db, now.timestamp()).await?;
    let recent_logins = recent_logins(db).await?;
    let recent_connections = recent_connections(db).await?;

    Ok(Overview {
        generated_at: now.to_rfc3339(),
        version: version.to_string(),
        start_time: start_time.to_string(),
        uptime_seconds: uptime_seconds(start_time),
        desktop_live,
        totals: OverviewTotals {
            users: user::Entity::find().count(db).await?,
            admins: user::Entity::find()
                .filter(user::Column::IsAdmin.eq(true))
                .count(db)
                .await?,
            devices: fleet.devices,
            online_devices: fleet.online,
            offline_devices: fleet.offline,
            no_heartbeat_devices: fleet.no_heartbeat,
            stale_devices: fleet.stale,
            disabled_devices: fleet.disabled,
            ungrouped_devices: fleet.ungrouped,
            unassigned_devices: fleet.unassigned,
            pending_admissions: super::device_admission::pending_count(db).await?,
            today_alerts: today_alerts(db, now, audit::audit_timezone()).await?,
            active_connections: active_connection::count(db).await?,
            address_books: address_book::Entity::find().count(db).await?,
            share_records: share_record::Entity::find().count(db).await?,
            login_logs: login_log::visible().count(db).await?,
            audit_connections: audit_conn::Entity::find().count(db).await?,
            audit_files: audit_file::Entity::find().count(db).await?,
        },
        platforms: fleet.platforms,
        activity: activity::daily(db, now.naive_utc(), period).await?,
        recent_logins,
        recent_connections,
    })
}

async fn today_alerts(
    db: &DatabaseConnection,
    now: DateTime<Utc>,
    zone: chrono_tz::Tz,
) -> Result<u64, sea_orm::DbErr> {
    let today = now.with_timezone(&zone).date_naive();
    let since = audit::start_of_day(today, zone).map_err(|e| sea_orm::DbErr::Custom(e.into()))?;
    audit_alarm::Entity::find()
        .filter(audit_alarm::Column::CreatedAt.between(since, now.naive_utc()))
        .count(db)
        .await
}

fn platform_name(os: &str) -> &'static str {
    let lower = os.to_lowercase();
    if lower.contains("windows") {
        "Windows"
    } else if lower.contains("android") {
        "Android"
    } else if lower.contains("linux") {
        "Linux"
    } else if lower.contains("mac") || lower.contains("darwin") || lower.contains("osx") {
        "macOS"
    } else if os.trim().is_empty() {
        "Unknown"
    } else {
        "Other"
    }
}

#[derive(Default)]
struct FleetSummary {
    devices: u64,
    online: u64,
    offline: u64,
    no_heartbeat: u64,
    stale: u64,
    disabled: u64,
    ungrouped: u64,
    unassigned: u64,
    platforms: Vec<NameCount>,
}

#[derive(sea_orm::FromQueryResult)]
struct PlatformTotals {
    os_name: String,
    devices: i64,
    online: i64,
    offline: i64,
    no_heartbeat: i64,
    stale: i64,
    disabled: i64,
    ungrouped: i64,
    unassigned: i64,
}

async fn fleet_summary(
    db: &DatabaseConnection,
    as_of: i64,
) -> Result<FleetSummary, sea_orm::DbErr> {
    // Keep all device counts in one snapshot. MySQL's default text collation
    // can merge OS strings that the Rust platform classifier treats differently.
    let os_key = match db.get_database_backend() {
        DatabaseBackend::MySql => Expr::cust("BINARY os"),
        _ => Expr::col(peer::Column::Os).into(),
    };
    let online = Expr::case(
        peer::Column::LastOnlineTime.gte(as_of - ONLINE_WINDOW_SECONDS),
        1,
    )
    .finally(Option::<i32>::None);
    // Reuse the device list filters so every count has a matching drill-down.
    let matching = |filter: Inspection| {
        Func::count(Expr::case(filter.condition(as_of), 1).finally(Option::<i32>::None))
    };
    let groups = peer::Entity::find()
        .select_only()
        .column_as(peer::Column::Os.min(), "os_name")
        .column_as(peer::Column::RowId.count(), "devices")
        .expr_as(Func::count(online), "online")
        .expr_as(matching(Inspection::Offline), "offline")
        .expr_as(matching(Inspection::Unreported), "no_heartbeat")
        .expr_as(matching(Inspection::Stale), "stale")
        .expr_as(matching(Inspection::Disabled), "disabled")
        .expr_as(matching(Inspection::Ungrouped), "ungrouped")
        .expr_as(
            Func::count(Expr::case(peer::Column::UserId.eq(0), 1).finally(Option::<i32>::None)),
            "unassigned",
        )
        .group_by(os_key)
        .into_model::<PlatformTotals>()
        .all(db)
        .await?;
    let mut fleet = FleetSummary::default();
    let mut counts = BTreeMap::new();
    for group in groups {
        fleet.devices += group.devices as u64;
        fleet.online += group.online as u64;
        fleet.offline += group.offline as u64;
        fleet.no_heartbeat += group.no_heartbeat as u64;
        fleet.stale += group.stale as u64;
        fleet.disabled += group.disabled as u64;
        fleet.ungrouped += group.ungrouped as u64;
        fleet.unassigned += group.unassigned as u64;
        *counts.entry(platform_name(&group.os_name)).or_insert(0) += group.devices as u64;
    }
    fleet.platforms = counts
        .into_iter()
        .map(|(name, count)| NameCount {
            name: name.to_owned(),
            count,
        })
        .collect();
    fleet
        .platforms
        .sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    Ok(fleet)
}

pub fn uptime_seconds(start_time: &str) -> i64 {
    let started_at = DateTime::parse_from_rfc3339(start_time)
        .ok()
        .map(|time| time.timestamp())
        .or_else(|| {
            // Bootstrap exposes local wall time to existing clients.
            NaiveDateTime::parse_from_str(start_time, "%Y-%m-%d %H:%M:%S")
                .ok()?
                .and_local_timezone(Local)
                .latest()
                .map(|time| time.timestamp())
        });
    started_at.map_or(0, |start| (Utc::now().timestamp() - start).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_accepts_bootstrap_local_time_and_rfc3339() {
        let start = chrono::Local::now() - chrono::Duration::minutes(2);
        let local = start.format("%Y-%m-%d %H:%M:%S").to_string();
        assert!((120..130).contains(&uptime_seconds(&local)));
        assert!((120..130).contains(&uptime_seconds(&start.to_rfc3339())));
    }

    #[test]
    fn platform_name_normalizes_common_os_strings() {
        assert_eq!(platform_name("Windows 11"), "Windows");
        assert_eq!(platform_name("android"), "Android");
        assert_eq!(platform_name("Ubuntu Linux"), "Linux");
        assert_eq!(platform_name("Darwin 23"), "macOS");
        assert_eq!(platform_name(""), "Unknown");
        assert_eq!(platform_name("FreeBSD"), "Other");
    }

    #[tokio::test]
    async fn alert_count_starts_at_audit_midnight_and_excludes_future_events() {
        use sea_orm::{ActiveModelTrait, Database, Schema, Set};

        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        db.execute(
            backend.build(&Schema::new(backend).create_table_from_entity(audit_alarm::Entity)),
        )
        .await
        .unwrap();
        // In New York this day starts at 05:00 UTC. It is not a 24-hour day.
        let now = "2026-03-08T19:00:00Z".parse::<DateTime<Utc>>().unwrap();
        for hour in [4, 5, 19, 20] {
            audit_alarm::ActiveModel {
                created_at: Set(now.date_naive().and_hms_opt(hour, 0, 0)),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        assert_eq!(
            today_alerts(&db, now, chrono_tz::America::New_York)
                .await
                .unwrap(),
            2
        );
        assert_eq!(today_alerts(&db, now, chrono_tz::UTC).await.unwrap(), 3);
    }

    #[tokio::test]
    async fn fleet_summary_preserves_platform_counts_and_inclusive_online_boundary() {
        use sea_orm::{Database, Schema};

        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        db.execute(backend.build(&Schema::new(backend).create_table_from_entity(peer::Entity)))
            .await
            .unwrap();
        let as_of = 1_000_000;
        let empty = fleet_summary(&db, as_of).await.unwrap();
        assert_eq!(
            (empty.devices, empty.online, empty.platforms.len()),
            (0, 0, 0)
        );
        // The cutoffs are 999910 for online and 395200 for seven days ago.
        db.execute_unprepared(
            "INSERT INTO peers (os, last_online_time, status, group_id) VALUES
                ('Windows 10', 999909, 1, 1), ('Windows 10', 999910, 2, 1),
                ('Windows 11', 999911, 1, 0), ('linux', 395199, 1, 1),
                ('linux', 395200, 2, 0), (' ', 0, 1, 0), ('FreeBSD', -1, 1, 0)",
        )
        .await
        .unwrap();
        let summary = fleet_summary(&db, as_of).await.unwrap();
        assert_eq!((summary.devices, summary.online), (7, 2));
        assert_eq!((summary.offline, summary.no_heartbeat), (3, 2));
        assert_eq!(
            (summary.stale, summary.disabled, summary.ungrouped),
            (1, 2, 4)
        );
        assert_eq!(
            summary.platforms,
            vec![
                NameCount {
                    name: "Windows".to_string(),
                    count: 3,
                },
                NameCount {
                    name: "Linux".to_string(),
                    count: 2,
                },
                NameCount {
                    name: "Other".to_string(),
                    count: 1,
                },
                NameCount {
                    name: "Unknown".to_string(),
                    count: 1,
                },
            ]
        );
    }
}
