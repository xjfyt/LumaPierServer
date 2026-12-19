//! Active connection tracking from RustDesk heartbeat `conns`.

use std::collections::BTreeSet;

use chrono::{TimeDelta, Utc};
use sea_orm::sea_query::Expr;
use sea_orm::*;

use ::entity::{active_connection, peer, version};

use crate::services::{exact_device_id_eq, paginate};

pub(super) const ACTIVE_CONNECTION_WINDOW: TimeDelta = TimeDelta::seconds(90);
// Each snapshot row binds five values. Stay below SQLite's legacy 999-variable limit.
const INSERT_BATCH_SIZE: usize = 180;

pub struct ActiveConnectionListResult {
    pub list: Vec<active_connection::Model>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

pub(super) fn freshness_cutoff() -> chrono::NaiveDateTime {
    Utc::now().naive_utc() - ACTIVE_CONNECTION_WINDOW
}

fn current_connections() -> Select<active_connection::Entity> {
    active_connection::Entity::find()
        .filter(active_connection::Column::UpdatedAt.gte(freshness_cutoff()))
}

pub async fn count(db: &DatabaseConnection) -> Result<u64, DbErr> {
    current_connections().count(db).await
}

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
    peer_id: Option<String>,
    uuid: Option<String>,
    exact_peer_id: bool,
) -> Result<ActiveConnectionListResult, DbErr> {
    let (page, page_size) = paginate(page, page_size);
    let mut q = current_connections();
    if let Some(peer_id) = peer_id.filter(|s| !s.is_empty()) {
        let column = active_connection::Column::PeerId;
        q = if exact_peer_id {
            q.filter(exact_device_id_eq(
                db.get_database_backend(),
                column,
                &peer_id,
            ))
        } else {
            q.filter(column.contains(&peer_id))
        };
    }
    if let Some(uuid) = uuid.filter(|s| !s.is_empty()) {
        q = q.filter(active_connection::Column::Uuid.contains(&uuid));
    }

    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_desc(active_connection::Column::UpdatedAt)
        .order_by_desc(active_connection::Column::Id)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;

    Ok(ActiveConnectionListResult {
        list,
        page: page as i64,
        page_size: page_size as i64,
        total,
    })
}

// Lock before reading, including the first heartbeat when there are no rows
// to lock in active_connections. Clearing the snapshot takes the same lock.
async fn begin_snapshot(
    db: &DatabaseConnection,
    peer_id: &str,
    uuid: &str,
) -> Result<DatabaseTransaction, DbErr> {
    let backend = db.get_database_backend();
    let txn = match backend {
        DatabaseBackend::Postgres => {
            let txn = db
                .begin_with_config(Some(IsolationLevel::ReadCommitted), None)
                .await?;
            let key = if peer_id.is_empty() { uuid } else { peer_id };
            txn.query_one(Statement::from_sql_and_values(
                backend,
                "SELECT pg_advisory_xact_lock(1866693623, hashtext($1))",
                [key.into()],
            ))
            .await?;
            txn
        }
        DatabaseBackend::MySql => {
            let txn = db.begin().await?;
            let (column, key) = if peer_id.is_empty() {
                (peer::Column::Uuid, uuid)
            } else {
                (peer::Column::Id, peer_id)
            };
            let device = peer::Entity::find()
                .select_only()
                .column(peer::Column::RowId)
                .filter(exact_device_id_eq(backend, column, key))
                .order_by_asc(peer::Column::RowId)
                .lock_exclusive()
                .into_tuple::<i32>()
                .one(&txn)
                .await?;
            // Legacy clients may report before enrollment. Serialize only those
            // orphan snapshots on the first permanent schema version row.
            if device.is_none() {
                version::Entity::find()
                    .order_by_asc(version::Column::Id)
                    .lock_exclusive()
                    .one(&txn)
                    .await?
                    .ok_or_else(|| DbErr::Custom("Missing schema version".into()))?;
            }
            txn
        }
        DatabaseBackend::Sqlite => {
            let txn = db.begin().await?;
            // Start as a writer so two readers cannot race to upgrade a deferred transaction.
            txn.execute_unprepared("DELETE FROM active_connections WHERE 0")
                .await?;
            txn
        }
    };
    Ok(txn)
}

pub async fn sync_for_device(
    db: &DatabaseConnection,
    peer_id: &str,
    uuid: &str,
    conn_ids: &[i64],
) -> Result<(), DbErr> {
    if peer_id.is_empty() && uuid.is_empty() {
        return Ok(());
    }

    use active_connection::{Column, Entity};

    let mut incoming: BTreeSet<_> = conn_ids.iter().copied().filter(|id| *id > 0).collect();
    let backend = db.get_database_backend();
    let mut scope = Condition::all();
    if !peer_id.is_empty() {
        scope = scope.add(exact_device_id_eq(backend, Column::PeerId, peer_id));
    }
    if !uuid.is_empty() {
        scope = scope.add(exact_device_id_eq(backend, Column::Uuid, uuid));
    }
    // Most idle heartbeats have nothing to clear. A single read suffices
    // when the snapshot is already empty, without acquiring a writer lock.
    if incoming.is_empty()
        && Entity::find()
            .select_only()
            .column(Column::Id)
            .filter(scope.clone())
            .into_tuple::<i32>()
            .one(db)
            .await?
            .is_none()
    {
        return Ok(());
    }
    let txn = begin_snapshot(db, peer_id, uuid).await?;
    if incoming.is_empty() {
        Entity::delete_many().filter(scope).exec(&txn).await?;
        return txn.commit().await;
    }

    let previous = Entity::find()
        .filter(scope.clone())
        .order_by_asc(Column::Id)
        .all(&txn)
        .await?;
    let timestamp = Utc::now().naive_utc();
    let cutoff = timestamp - ACTIVE_CONNECTION_WINDOW;
    let mut obsolete = Vec::new();
    let mut retained = false;
    for row in previous {
        // Only one fresh row represents the same session. A reused ID after
        // expiry starts a new session with its own first-seen timestamp.
        if row.peer_id == peer_id
            && row.uuid == uuid
            && row.updated_at.is_some_and(|at| at >= cutoff)
            && incoming.remove(&row.conn_id)
        {
            retained = true;
        } else {
            obsolete.push(row.id);
        }
    }
    for batch in obsolete.chunks(INSERT_BATCH_SIZE) {
        Entity::delete_many()
            .filter(Column::Id.is_in(batch.iter().copied()))
            .exec(&txn)
            .await?;
    }
    if retained {
        Entity::update_many()
            .filter(scope)
            .col_expr(Column::UpdatedAt, Expr::value(timestamp))
            .exec(&txn)
            .await?;
    }
    let additions: Vec<_> = incoming.into_iter().collect();
    for batch in additions.chunks(INSERT_BATCH_SIZE) {
        let rows = batch.iter().map(|&conn_id| active_connection::ActiveModel {
            conn_id: Set(conn_id),
            peer_id: Set(peer_id.to_string()),
            uuid: Set(uuid.to_string()),
            created_at: Set(Some(timestamp)),
            updated_at: Set(Some(timestamp)),
            ..Default::default()
        });
        active_connection::Entity::insert_many(rows)
            .exec_without_returning(&txn)
            .await?;
    }
    txn.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ConnectOptions, ConnectionTrait, Database, EntityTrait, Schema};

    async fn create_table(db: &DatabaseConnection) {
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        let stmt = schema
            .create_table_from_entity(active_connection::Entity)
            .to_owned();
        db.execute(backend.build(&stmt)).await.unwrap();
    }

    async fn setup_db() -> DatabaseConnection {
        let mut options = ConnectOptions::new("sqlite::memory:");
        options.max_connections(1);
        let db = Database::connect(options).await.unwrap();
        create_table(&db).await;
        db
    }

    async fn all_rows(db: &DatabaseConnection) -> Vec<active_connection::Model> {
        active_connection::Entity::find()
            .order_by_asc(active_connection::Column::ConnId)
            .all(db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn exact_peer_filter_is_applied_before_active_connection_pagination() {
        let db = setup_db().await;
        for id in ["Lab1", "Lab10", "lab1"] {
            sync_for_device(&db, id, id, &[1]).await.unwrap();
        }
        let query = |exact| list(&db, 1, 1, Some("Lab1".into()), None, exact);
        assert_eq!(query(false).await.unwrap().total, 3);
        let exact = query(true).await.unwrap();
        assert_eq!(exact.total, 1);
        assert_eq!(exact.list[0].peer_id, "Lab1");
    }

    #[tokio::test]
    async fn sync_for_device_replaces_existing_connections_for_same_device() {
        let db = setup_db().await;

        sync_for_device(&db, "peer-1", "uuid-1", &[100, 101])
            .await
            .unwrap();
        let before = all_rows(&db).await;
        assert_eq!(before.len(), 2);

        sync_for_device(&db, "peer-1", "uuid-1", &[101, 102, 102, 0])
            .await
            .unwrap();

        let rows = all_rows(&db).await;
        let conn_ids: Vec<i64> = rows.iter().map(|row| row.conn_id).collect();
        assert_eq!(conn_ids, vec![101, 102]);
        assert_eq!(rows[0].id, before[1].id);
        assert_eq!(rows[0].created_at, before[1].created_at);
        assert!(rows.iter().all(|row| row.peer_id == "peer-1"));
        assert!(rows.iter().all(|row| row.uuid == "uuid-1"));
    }

    #[tokio::test]
    async fn repeated_snapshot_refreshes_only_last_seen_and_restarts_expired_ids() {
        let db = setup_db().await;
        let first = Utc::now().naive_utc() - TimeDelta::minutes(10);
        let recent = Utc::now().naive_utc() - TimeDelta::seconds(30);
        for (id, last_seen) in [
            (1, Some(recent)),
            (1, Some(recent)),
            (2, Some(first)),
            (3, None),
        ] {
            active_connection::ActiveModel {
                conn_id: Set(id),
                peer_id: Set("peer".into()),
                uuid: Set("uuid".into()),
                created_at: Set(Some(first)),
                updated_at: Set(last_seen),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        let original_id = active_connection::Entity::find()
            .order_by_asc(active_connection::Column::Id)
            .one(&db)
            .await
            .unwrap()
            .unwrap()
            .id;
        sync_for_device(&db, "peer", "uuid", &[1, 2, 3])
            .await
            .unwrap();
        let rows = all_rows(&db).await;
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, original_id);
        assert_eq!(rows[0].created_at, Some(first));
        assert!(rows.iter().all(|row| row.updated_at > Some(recent)));
        assert!(rows[1..].iter().all(|row| row.created_at == row.updated_at));

        sync_for_device(&db, "peer", "uuid", &[3, 2, 1])
            .await
            .unwrap();
        let refreshed = all_rows(&db).await;
        assert_eq!(refreshed.len(), rows.len());
        for (old, new) in rows.iter().zip(refreshed) {
            assert_eq!((old.id, old.created_at), (new.id, new.created_at));
        }
    }

    #[tokio::test]
    async fn concurrent_first_reports_produce_one_complete_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("snapshots.db");
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let db = Database::connect(url.clone()).await.unwrap();
        create_table(&db).await;
        let second = Database::connect(url).await.unwrap();
        let (a, b) = tokio::join!(
            sync_for_device(&db, "peer", "uuid", &[1, 2]),
            sync_for_device(&second, "peer", "uuid", &[2, 3]),
        );
        a.unwrap();
        b.unwrap();
        let ids: Vec<_> = all_rows(&db).await.iter().map(|row| row.conn_id).collect();
        assert!(ids == [1, 2] || ids == [2, 3]);
        second.close().await.unwrap();
        db.close().await.unwrap();
    }

    #[tokio::test]
    async fn failed_later_batch_preserves_the_previous_snapshot() {
        let db = setup_db().await;
        let last = INSERT_BATCH_SIZE as i64 + 2;
        sync_for_device(&db, "peer", "uuid", &[7, last + 1])
            .await
            .unwrap();
        let before = all_rows(&db).await;
        db.execute_unprepared(&format!(
            "CREATE TRIGGER fail_insert BEFORE INSERT ON active_connections WHEN NEW.conn_id = {last}
             BEGIN SELECT RAISE(ABORT, 'test failure'); END"
        )).await.unwrap();
        let ids: Vec<_> = (1..=last).collect();
        assert!(sync_for_device(&db, "peer", "uuid", &ids).await.is_err());
        assert_eq!(all_rows(&db).await, before);
    }

    #[tokio::test]
    async fn sync_for_device_empty_connection_list_clears_device_rows() {
        let db = setup_db().await;

        sync_for_device(&db, "peer-1", "uuid-1", &[100])
            .await
            .unwrap();
        sync_for_device(&db, "peer-1", "uuid-2", &[100])
            .await
            .unwrap();
        sync_for_device(&db, "peer-2", "uuid-1", &[100])
            .await
            .unwrap();
        sync_for_device(&db, "peer-1", "uuid-1", &[]).await.unwrap();

        let rows = all_rows(&db).await;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|row| row.uuid == "uuid-2"));
        assert!(rows.iter().any(|row| row.peer_id == "peer-2"));
    }

    #[tokio::test]
    async fn active_list_excludes_expired_and_undated_snapshots() {
        let db = setup_db().await;
        let current = chrono::Utc::now().naive_utc();
        for (conn_id, timestamp) in [
            (101, Some(current)),
            (102, Some(current - chrono::TimeDelta::days(100))),
            (103, None),
        ] {
            active_connection::ActiveModel {
                conn_id: Set(conn_id),
                peer_id: Set("peer-1".into()),
                uuid: Set("uuid-1".into()),
                updated_at: Set(timestamp),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }

        let result = list(&db, 1, 1, Some("peer-1".into()), None, false)
            .await
            .unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.list[0].conn_id, 101);
        assert_eq!(count(&db).await.unwrap(), 1);
    }
}
