use chrono::{Duration, NaiveDateTime};
use chrono_tz::Tz;
use entity::{audit_conn, login_log};
use sea_orm::{
    sea_query::{Alias, CaseStatement, Expr, SimpleExpr},
    ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter, QuerySelect,
};
use serde::Serialize;

use crate::services::audit;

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
    week_in_zone(db, now, audit::audit_timezone()).await
}

async fn week_in_zone(
    db: &DatabaseConnection,
    now: NaiveDateTime,
    zone: Tz,
) -> Result<Vec<DailyActivity>, DbErr> {
    let first = now.and_utc().with_timezone(&zone).date_naive() - Duration::days(6);
    let boundary = |date| audit::start_of_day(date, zone).map_err(|e| DbErr::Custom(e.into()));
    let since = boundary(first)?;
    // Local midnights can be 23 or 25 hours apart. Use the audit filters' UTC
    // boundaries so all backends agree without relying on database time zones.
    let mut bucket = CaseStatement::new();
    for i in 0..6 {
        let date = first + Duration::days(i);
        let end = boundary(date + Duration::days(1))?;
        bucket = bucket.case(
            Expr::col(Alias::new("created_at")).lt(end),
            date.to_string(),
        );
    }
    let bucket: SimpleExpr = bucket
        .finally((first + Duration::days(6)).to_string())
        .into();
    let mut days: Vec<_> = (0..7)
        .map(|i| DailyActivity {
            day: (first + Duration::days(i)).to_string(),
            ..Default::default()
        })
        .collect();
    let sessions = audit_conn::Entity::find()
        .select_only()
        .expr_as(bucket.clone(), "activity_day")
        .expr_as(Expr::cust("COUNT(DISTINCT from_peer)"), "controllers")
        .expr_as(Expr::cust("COUNT(DISTINCT peer_id)"), "devices")
        .column_as(audit_conn::Column::Id.count(), "sessions")
        .filter(audit_conn::Column::CreatedAt.between(since, now))
        .filter(audit_conn::Column::Type.eq(0))
        .filter(audit_conn::Column::FromPeer.ne(""))
        .filter(audit_conn::Column::PeerId.ne(""))
        .group_by(Expr::col(Alias::new("activity_day")))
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
        .expr_as(bucket, "activity_day")
        .expr_as(Expr::cust("COUNT(DISTINCT user_id)"), "logins")
        .filter(login_log::Column::UserId.gt(0))
        .filter(login_log::Column::CreatedAt.between(since, now))
        .group_by(Expr::col(Alias::new("activity_day")))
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
    use sea_orm::{ActiveModelTrait, ConnectionTrait, Database, Schema, Set};

    #[tokio::test]
    async fn activity_groups_identified_desktops_and_logins_by_audit_date() {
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
        let now = midnight + Duration::minutes(1);
        let rows = week_in_zone(&db, now, chrono_tz::Asia::Shanghai)
            .await
            .unwrap();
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

        let rows = week_in_zone(&db, now, Tz::UTC).await.unwrap();
        assert_eq!(rows[0].day, "2026-03-02");
        assert_eq!(rows[6].day, "2026-03-08");
        assert_eq!(
            (rows[5].sessions, rows[6].sessions, rows[6].logins),
            (0, 4, 2)
        );

        for (id, stamp) in [
            (4, "2026-03-08T04:59:59"),
            (5, "2026-03-08T05:00:00"),
            (6, "2026-03-09T03:59:59"),
            (7, "2026-03-09T04:00:00"),
        ] {
            login_log::ActiveModel {
                user_id: Set(id),
                created_at: Set(Some(stamp.parse().unwrap())),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        let now = "2026-03-09T04:00:00".parse().unwrap();
        let rows = week_in_zone(&db, now, chrono_tz::America::New_York)
            .await
            .unwrap();
        assert_eq!(rows[6].day, "2026-03-09");
        assert_eq!((rows[4].logins, rows[5].logins, rows[6].logins), (1, 4, 1));
    }
}
