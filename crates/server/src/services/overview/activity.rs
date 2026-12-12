use chrono::{Duration, NaiveDateTime};
use entity::{audit_conn, login_log};
use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr,
    EntityTrait, QueryFilter, QuerySelect,
};
use serde::Serialize;

#[derive(Debug, Default, Clone, Serialize)]
pub struct DailyActivity {
    day: String,
    controllers: i64,
    devices: i64,
    sessions: i64,
    logins: i64,
}

pub(super) async fn week(
    db: &DatabaseConnection,
    now: NaiveDateTime,
) -> Result<Vec<DailyActivity>, DbErr> {
    let offset = Duration::hours(8);
    let first = (now + offset).date() - Duration::days(6);
    let since = first.and_time(chrono::NaiveTime::MIN) - offset;
    // Use one fixed business timezone regardless of the host and database session.
    let bucket = match db.get_database_backend() {
        DatabaseBackend::Postgres => "TO_CHAR(created_at + INTERVAL '8 hours', 'YYYY-MM-DD')",
        DatabaseBackend::MySql => "DATE_FORMAT(created_at + INTERVAL 8 HOUR, '%Y-%m-%d')",
        DatabaseBackend::Sqlite => "date(created_at, '+8 hours')",
    };
    let mut days: Vec<_> = (0..7)
        .map(|i| DailyActivity {
            day: (first + Duration::days(i)).to_string(),
            ..Default::default()
        })
        .collect();
    let sessions = audit_conn::Entity::find()
        .select_only()
        .expr_as(Expr::cust(bucket), "activity_day")
        .expr_as(Expr::cust("COUNT(DISTINCT from_peer)"), "controllers")
        .expr_as(Expr::cust("COUNT(DISTINCT peer_id)"), "devices")
        .column_as(audit_conn::Column::Id.count(), "sessions")
        .filter(audit_conn::Column::CreatedAt.between(since, now))
        .filter(audit_conn::Column::Type.eq(0))
        .filter(audit_conn::Column::FromPeer.ne(""))
        .filter(audit_conn::Column::PeerId.ne(""))
        .group_by(Expr::cust(bucket))
        .into_tuple::<(String, i64, i64, i64)>()
        .all(db)
        .await?;
    for (day, controllers, devices, count) in sessions {
        if let Some(row) = days.iter_mut().find(|row| row.day == day) {
            row.controllers = controllers;
            row.devices = devices;
            row.sessions = count;
        }
    }
    let logins = login_log::Entity::find()
        .select_only()
        .expr_as(Expr::cust(bucket), "activity_day")
        .expr_as(Expr::cust("COUNT(DISTINCT user_id)"), "logins")
        .filter(login_log::Column::UserId.gt(0))
        .filter(login_log::Column::CreatedAt.between(since, now))
        .group_by(Expr::cust(bucket))
        .into_tuple::<(String, i64)>()
        .all(db)
        .await?;
    for (day, count) in logins {
        if let Some(row) = days.iter_mut().find(|row| row.day == day) {
            row.logins = count;
        }
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ActiveModelTrait, Database, Schema, Set};

    #[tokio::test]
    async fn activity_groups_identified_desktops_by_china_date() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        for table in [
            schema.create_table_from_entity(audit_conn::Entity),
            schema.create_table_from_entity(login_log::Entity),
        ] {
            db.execute(backend.build(&table)).await.unwrap();
        }
        let midnight = "2026-03-08T16:00:00".parse::<NaiveDateTime>().unwrap();
        for (controller, device, kind, seconds) in [
            ("a", "one", 0, -1),
            ("a", "one", 0, 0),
            ("a", "two", 0, 1),
            ("a", "one", 0, 2),
            ("b", "one", 1, 3),
            ("", "three", 0, 4),
        ] {
            audit_conn::ActiveModel {
                from_peer: Set(controller.into()),
                peer_id: Set(device.into()),
                r#type: Set(kind),
                created_at: Set(Some(midnight + Duration::seconds(seconds))),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        for id in [1, 1, 2] {
            login_log::ActiveModel {
                user_id: Set(id),
                created_at: Set(Some(midnight)),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        let rows = week(&db, midnight + Duration::minutes(1)).await.unwrap();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].sessions, 0);
        assert_eq!(rows[5].sessions, 1);
        let today = &rows[6];
        assert_eq!(today.day, "2026-03-09");
        assert_eq!(
            (
                today.controllers,
                today.devices,
                today.sessions,
                today.logins
            ),
            (1, 2, 3, 2)
        );
    }
}
