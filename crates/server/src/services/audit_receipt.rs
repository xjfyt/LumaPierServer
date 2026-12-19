use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use entity::{active_connection, audit_conn, audit_receipt, record_file};
use sea_orm::{
    sea_query::{Expr, Query},
    ActiveModelTrait, ColumnTrait, Condition, DatabaseBackend, DatabaseConnection,
    DatabaseTransaction, DbErr, Set, SqlErr, TransactionTrait,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Connection,
    File,
    Alarm,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Connection => "conn",
            Self::File => "file",
            Self::Alarm => "alarm",
        }
    }
}

/// A missing date cannot establish that a legacy snapshot expired.
pub(super) fn snapshot_protection(fresh_since: NaiveDateTime) -> Condition {
    Condition::any()
        .add(active_connection::Column::UpdatedAt.gte(fresh_since))
        .add(active_connection::Column::UpdatedAt.is_null())
}

// Receipts contain the original report, not foreign keys. Only fixed field
// names appear here. JSON values remain data in all three database dialects.
fn report_value(backend: DatabaseBackend, key: &'static str) -> String {
    let payload = "audit_receipts.payload";
    match backend {
        DatabaseBackend::Postgres => format!("({payload} ->> '{key}')"),
        DatabaseBackend::MySql => {
            format!("NULLIF(JSON_UNQUOTE(JSON_EXTRACT({payload}, '$.{key}')), 'null')")
        }
        DatabaseBackend::Sqlite => format!("CAST(json_extract({payload}, '$.{key}') AS TEXT)"),
    }
}

/// Use uncorrelated subqueries for the participant sets. A busy installation
/// should not scan all the recordings or open connections for each receipt.
fn unprotected(device: &str, fresh_since: NaiveDateTime) -> Condition {
    let mut allowed = Condition::all();
    for blocked in [
        Query::select()
            .from(active_connection::Entity)
            .column(active_connection::Column::PeerId)
            .cond_where(snapshot_protection(fresh_since))
            .to_owned(),
        Query::select()
            .from(record_file::Entity)
            .column(record_file::Column::PeerId)
            .to_owned(),
        Query::select()
            .from(audit_conn::Entity)
            .column(audit_conn::Column::PeerId)
            .and_where(audit_conn::Column::CloseTime.eq(0))
            .to_owned(),
        Query::select()
            .from(audit_conn::Entity)
            .column(audit_conn::Column::FromPeer)
            .and_where(audit_conn::Column::CloseTime.eq(0))
            .to_owned(),
    ] {
        allowed = allowed.add(Expr::expr(Expr::cust(device)).not_in_subquery(blocked));
    }
    allowed
}

pub(super) fn expired(
    backend: DatabaseBackend,
    now: DateTime<Utc>,
    fresh_since: NaiveDateTime,
    connection: Option<DateTime<Utc>>,
    file: Option<DateTime<Utc>>,
    alarm: Option<DateTime<Utc>>,
) -> Option<Condition> {
    use audit_receipt::Column as Receipt;

    if connection.is_none() && file.is_none() && alarm.is_none() {
        return None;
    }
    let id = report_value(backend, "id");
    let peer = report_value(backend, "peer_id");
    let from = report_value(backend, "from_peer");
    // A connection peer update can be the only surviving association after
    // its session was removed manually. Accept both [id, name] and scalar id.
    let paired = match backend {
        DatabaseBackend::Postgres => "(audit_receipts.payload -> 'peer' ->> 0)".to_owned(),
        _ => report_value(backend, "peer[0]"),
    };
    let scalar = report_value(backend, "peer");
    let owner = format!("COALESCE(NULLIF({id}, ''), {peer})");
    let remote = format!("COALESCE(NULLIF({from}, ''), {paired}, {scalar}, {peer}, '')");
    let mut expired = Condition::any();
    for (kind, cutoff) in [
        (Kind::Connection, connection),
        (Kind::File, file),
        (Kind::Alarm, alarm),
    ] {
        let Some(cutoff) = cutoff else { continue };
        // Never forget a retry within 24 hours, even if a shorter policy is
        // supported in future. All cutoffs are strict UTC instants.
        let cutoff = cutoff.min(now - Duration::days(1));
        let mut eligible = Condition::all()
            .add(Receipt::Kind.eq(kind.as_str()))
            .add(Receipt::CreatedAt.lt(cutoff.naive_utc()));
        if matches!(kind, Kind::Connection) {
            // Peer updates can name a remote participant missing from the
            // original "new" or "close" receipt. Retain all receipts for a
            // matching session until its audit row has actually been removed.
            let conn = report_value(backend, "conn_id");
            let cast = if backend == DatabaseBackend::MySql {
                "CHAR"
            } else {
                "TEXT"
            };
            let session = Query::select()
                .from(audit_conn::Entity)
                .expr(Expr::value(1))
                .and_where(Expr::cust(format!("audit_conns.peer_id = {owner}")))
                .and_where(Expr::cust(format!(
                    "(COALESCE({conn}, '') = '' OR CAST(audit_conns.conn_id AS {cast}) = {conn})"
                )))
                .to_owned();
            eligible = eligible.add(Expr::exists(session).not());
        }
        expired = expired.add(eligible);
    }
    Some(
        Condition::all()
            .add(expired)
            .add(Expr::cust(format!("{owner} <> ''")))
            .add(unprotected(&owner, fresh_since))
            .add(
                Condition::any()
                    .add(Expr::cust(format!("{remote} = ''")))
                    .add(unprotected(&remote, fresh_since)),
            ),
    )
}

pub(crate) fn has_nonce(body: &Value) -> bool {
    body["nonce"]
        .as_str()
        .is_some_and(|nonce| !nonce.is_empty())
}

pub(crate) async fn record_event(
    db: &DatabaseConnection,
    kind: Kind,
    body: &Value,
) -> Result<(), DbErr> {
    let Some(transaction) = begin(db, kind.as_str(), body).await? else {
        return Ok(());
    };
    match kind {
        Kind::Connection => super::audit::record_conn_event(&transaction, body).await?,
        Kind::File => super::audit::record_file_event(&transaction, body).await?,
        Kind::Alarm => super::audit_alarm::record_event(&transaction, body).await?,
    }
    transaction.commit().await
}

async fn begin(
    db: &DatabaseConnection,
    kind: &str,
    body: &Value,
) -> Result<Option<DatabaseTransaction>, DbErr> {
    let nonce = body["nonce"]
        .as_str()
        .filter(|nonce| !nonce.is_empty())
        .ok_or_else(|| DbErr::Custom("missing audit nonce".to_owned()))?;
    let identity = serde_json::to_vec(&[
        kind,
        body["id"].as_str().unwrap_or_default(),
        body["uuid"].as_str().unwrap_or_default(),
        nonce,
    ])
    .map_err(|error| DbErr::Custom(error.to_string()))?;
    let transaction = db.begin().await?;
    let receipt = audit_receipt::ActiveModel {
        id: Set(format!("{:x}", Sha256::digest(identity))),
        kind: Set(kind.to_owned()),
        payload: Set(body.clone()),
        created_at: Set(super::now()),
    };
    match receipt.insert(&transaction).await {
        Ok(_) => Ok(Some(transaction)),
        Err(error) if matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            transaction.rollback().await?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use entity::{audit_conn, audit_file};
    use sea_orm::{ConnectOptions, ConnectionTrait, Database, EntityTrait, PaginatorTrait, Schema};
    use serde_json::json;

    async fn database() -> DatabaseConnection {
        let mut options = ConnectOptions::new("sqlite::memory:");
        options.max_connections(1);
        let db = Database::connect(options).await.unwrap();
        let schema = Schema::new(db.get_database_backend());
        for statement in [
            schema.create_table_from_entity(audit_receipt::Entity),
            schema.create_table_from_entity(audit_conn::Entity),
            schema.create_table_from_entity(audit_file::Entity),
        ] {
            db.execute(db.get_database_backend().build(&statement))
                .await
                .unwrap();
        }
        db
    }

    #[tokio::test]
    async fn retries_create_one_event_and_keep_association_metadata() {
        let db = database().await;
        let body = json!({"id":"123", "uuid":"device", "nonce":"event", "action":"new", "conn_audit_ref":"reference"});
        for _ in 0..2 {
            record_event(&db, Kind::Connection, &body).await.unwrap();
            record_event(&db, Kind::File, &body).await.unwrap();
        }
        assert_eq!(audit_conn::Entity::find().count(&db).await.unwrap(), 1);
        assert_eq!(audit_file::Entity::find().count(&db).await.unwrap(), 1);
        let receipt = audit_receipt::Entity::find()
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(receipt.payload["conn_audit_ref"], "reference");
    }

    #[tokio::test]
    async fn failed_event_can_be_retried_without_losing_it() {
        let db = database().await;
        db.execute_unprepared("DROP TABLE audit_files")
            .await
            .unwrap();
        let body = json!({"id":"123", "uuid":"device", "nonce":"event"});
        assert!(record_event(&db, Kind::File, &body).await.is_err());
        let statement =
            Schema::new(db.get_database_backend()).create_table_from_entity(audit_file::Entity);
        db.execute(db.get_database_backend().build(&statement))
            .await
            .unwrap();
        record_event(&db, Kind::File, &body).await.unwrap();
        assert_eq!(audit_file::Entity::find().count(&db).await.unwrap(), 1);
    }
}
