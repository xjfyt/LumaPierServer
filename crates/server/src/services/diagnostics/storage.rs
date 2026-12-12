use std::time::{Duration, Instant};

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use serde::Serialize;
use tokio::time::timeout;

use super::{DiagnosticCheck, DiagnosticStatus};

const MIB: u64 = 1024 * 1024;
const MOUNTS: [(&str, &str); 6] = [
    ("api", "data"),
    ("signal", "/data"),
    ("configuration", "conf"),
    ("recordings", "resources/record"),
    ("uploads", "resources/public/upload"),
    ("runtime", "runtime"),
];

#[derive(Debug, Clone, Serialize)]
pub(super) struct Capacity {
    database_bytes: Option<i64>,
    threshold_mib: u64,
    volumes: Vec<Volume>,
}

#[derive(Debug, Clone, Serialize)]
struct Volume {
    kind: &'static str,
    available_bytes: Option<u64>,
    total_bytes: Option<u64>,
    status: &'static str,
}

fn volume(kind: &'static str, space: Option<(u64, u64)>, threshold_mib: u64) -> Volume {
    let space = space.filter(|(available, total)| *total > 0 && available <= total);
    Volume {
        kind,
        available_bytes: space.map(|(available, _)| available),
        total_bytes: space.map(|(_, total)| total),
        status: match space {
            None => "unknown",
            Some((available, _)) if available / MIB < threshold_mib => "low",
            Some(_) => "ok",
        },
    }
}

async fn database_bytes(db: &DatabaseConnection) -> Result<Option<i64>, DbErr> {
    let row = db
        .query_one(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT pg_database_size(current_database()) AS bytes",
        ))
        .await?;
    row.map(|row| row.try_get("", "bytes")).transpose()
}

pub(super) async fn inspect(
    db: &DatabaseConnection,
    checks: &mut Vec<DiagnosticCheck>,
) -> Option<Capacity> {
    if db.get_database_backend() != DatabaseBackend::Postgres {
        return None;
    }
    let threshold_mib = std::env::var("LUMAPIER_STORAGE_MIN_MIB")
        .ok()?
        .parse::<u32>()
        .unwrap_or(1024) as u64;
    if threshold_mib == 0 {
        return None;
    }

    let started = Instant::now();
    let mounts = tokio::task::spawn_blocking(move || {
        MOUNTS.map(|(kind, path)| {
            let space = fs2::statvfs(path)
                .ok()
                .map(|stats| (stats.available_space(), stats.total_space()));
            volume(kind, space, threshold_mib)
        })
    });
    let limit = Duration::from_secs(3);
    let (database, volumes) =
        tokio::join!(timeout(limit, database_bytes(db)), timeout(limit, mounts));
    let database_bytes = match database {
        Ok(Ok(value)) => value,
        _ => None,
    };
    let volumes = match volumes {
        Ok(Ok(volumes)) => volumes,
        _ => MOUNTS.map(|(kind, _)| volume(kind, None, threshold_mib)),
    };
    let (status, message) = if volumes.iter().any(|v| v.status == "low") {
        (
            DiagnosticStatus::Warning,
            "Low free space on application storage",
        )
    } else if database_bytes.is_none() || volumes.iter().any(|v| v.status == "unknown") {
        (
            DiagnosticStatus::Warning,
            "Some storage measurements are unavailable",
        )
    } else {
        (
            DiagnosticStatus::Ok,
            "Application storage is above the warning threshold",
        )
    };
    checks.push(DiagnosticCheck {
        key: "storage_capacity".into(),
        label: "Storage capacity".into(),
        status,
        message: message.into(),
        elapsed_ms: started.elapsed().as_millis(),
    });
    Some(Capacity {
        database_bytes,
        threshold_mib,
        volumes: volumes.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_threshold_distinguishes_low_space_from_missing_measurements() {
        assert_eq!(volume("api", Some((MIB, 2 * MIB)), 1).status, "ok");
        assert_eq!(volume("api", Some((MIB - 1, 2 * MIB)), 1).status, "low");
        let full = volume("api", Some((0, MIB)), 1);
        assert_eq!((full.status, full.available_bytes), ("low", Some(0)));
        let missing = volume("api", None, 1);
        assert_eq!((missing.status, missing.available_bytes), ("unknown", None));
    }
}
