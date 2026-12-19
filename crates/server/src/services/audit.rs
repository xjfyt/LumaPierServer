//! Audit service — ports `service/audit.go` (conn + file logs).

use chrono::{LocalResult, NaiveDate, NaiveDateTime, TimeZone};
use chrono_tz::{GapInfo, Tz};
use futures_util::{Stream, StreamExt};
use sea_orm::sea_query::{Alias, Expr, LikeExpr, Query, SimpleExpr};
use sea_orm::*;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use ::entity::{
    active_connection, audit_alarm, audit_conn, audit_file, console_audit, login_log, peer,
};

use crate::services::paginate;

// ---- AuditConn ----

#[derive(Default)]
pub(crate) struct ScriptSearch {
    pub page: u64,
    pub page_size: u64,
    pub target: Option<String>,
    pub created_at: Option<NaiveDateTime>,
}

impl ScriptSearch {
    pub(super) async fn list<E: EntityTrait>(
        self,
        db: &DatabaseConnection,
        mut query: Select<E>,
        target: E::Column,
        created_at: E::Column,
        id: E::Column,
    ) -> Result<::entity::ListResult<E::Model>, DbErr>
    where
        E::Model: Serialize + Send + Sync,
    {
        if let Some(text) = self
            .target
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            query = match text {
                "-" => query.filter(target.eq("")),
                _ if text.contains('%') => query.filter(target.like(text)),
                _ => query.filter(target.contains(text)),
            };
        }
        if let Some(start) = self.created_at {
            query = query.filter(created_at.gte(start));
        }
        let (page, size) = paginate(self.page, self.page_size);
        let total = query.clone().count(db).await? as i64;
        let list = query
            .order_by_desc(id)
            .offset((page - 1) * size)
            .limit(size)
            .all(db)
            .await?;
        Ok(::entity::ListResult::new(
            list,
            page as i64,
            size as i64,
            total,
        ))
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ConnSearch {
    page: Option<u64>,
    page_size: Option<u64>,
    peer_id: Option<String>,
    from_peer: Option<String>,
    #[serde(default)]
    exact_peer_id: bool,
    #[serde(default)]
    exact_from_peer: bool,
    q: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

/// The site uses an IANA time zone from TZ. Standalone installs default to UTC.
pub(crate) fn audit_timezone() -> Tz {
    std::env::var("TZ")
        .ok()
        .and_then(|name| name.trim().parse().ok())
        .unwrap_or(Tz::UTC)
}

fn parse_date(value: Option<&str>) -> Result<Option<NaiveDate>, &'static str> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        if value.len() == 10 && value == date.format("%Y-%m-%d").to_string() {
            return Ok(Some(date));
        }
    }
    Err("AuditDateFormat")
}

pub(super) fn start_of_day(date: NaiveDate, zone: Tz) -> Result<NaiveDateTime, &'static str> {
    let midnight = date.and_time(chrono::NaiveTime::MIN);
    match zone.from_local_datetime(&midnight) {
        LocalResult::Single(time) => Some(time),
        LocalResult::Ambiguous(first, second) => Some(first.min(second)),
        LocalResult::None => GapInfo::new(&midnight, &zone).and_then(|gap| gap.end),
    }
    .map(|time| time.naive_utc())
    .ok_or("AuditDateFormat")
}

#[derive(Debug, Default)]
pub(crate) struct TimeWindow {
    start: Option<NaiveDateTime>,
    end: Option<NaiveDateTime>,
}

impl TimeWindow {
    pub(crate) fn new(
        from: Option<&str>,
        to: Option<&str>,
        zone: Tz,
    ) -> Result<Self, &'static str> {
        let from = parse_date(from)?;
        let to = parse_date(to)?;
        if matches!((from, to), (Some(from), Some(to)) if from > to) {
            return Err("AuditDateOrder");
        }
        Ok(Self {
            start: from.map(|day| start_of_day(day, zone)).transpose()?,
            end: to
                .map(|day| start_of_day(day.succ_opt().ok_or("AuditDateFormat")?, zone))
                .transpose()?,
        })
    }

    pub(crate) fn condition(&self, column: impl ColumnTrait) -> Condition {
        Condition::all()
            .add_option(self.start.map(|start| column.gte(start)))
            .add_option(self.end.map(|end| column.lt(end)))
    }
}

impl ConnSearch {
    pub(crate) fn query(
        &self,
        backend: DbBackend,
        zone: Tz,
    ) -> Result<Select<audit_conn::Entity>, &'static str> {
        use audit_conn::Column as C;
        let window = TimeWindow::new(self.from.as_deref(), self.to.as_deref(), zone)?;
        let mut query = audit_conn::Entity::find()
            .filter(window.condition(C::CreatedAt))
            .filter(device_filters(
                backend,
                [
                    (C::PeerId, &self.peer_id, self.exact_peer_id),
                    (C::FromPeer, &self.from_peer, self.exact_from_peer),
                ],
            ));
        if let Some(keyword) = self.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            let literal = keyword
                .replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_");
            let pattern = LikeExpr::new(format!("%{literal}%")).escape('!');
            let matching = [
                audit_conn::Column::PeerId,
                audit_conn::Column::FromPeer,
                audit_conn::Column::FromName,
                audit_conn::Column::Ip,
                audit_conn::Column::Note,
            ]
            .into_iter()
            .fold(Condition::any(), |condition, column| {
                condition.add(column.like(pattern.clone()))
            });
            query = query.filter(matching);
        }
        Ok(query)
    }
}

fn device_filters(
    backend: DbBackend,
    fields: [(impl ColumnTrait, &Option<String>, bool); 2],
) -> Condition {
    let mut condition = Condition::all();
    for (column, value, exact) in fields {
        if let Some(id) = value.as_deref().filter(|id| !id.is_empty()) {
            condition = if exact {
                condition.add(super::exact_device_id_eq(backend, column, id))
            } else {
                condition.add(column.contains(id))
            };
        }
    }
    condition
}

#[derive(Debug)]
struct ConnReport {
    row: audit_conn::Model,
    has_recent_snapshot: i32,
}

impl FromQueryResult for ConnReport {
    fn from_query_result(result: &QueryResult, prefix: &str) -> Result<Self, DbErr> {
        Ok(Self {
            row: audit_conn::Model::from_query_result(result, prefix)?,
            has_recent_snapshot: result.try_get(prefix, "has_recent_snapshot")?,
        })
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct ConnAuditRow {
    #[serde(flatten)]
    pub row: audit_conn::Model,
    pub(super) end_status: &'static str,
    pub(super) duration_seconds: Option<i64>,
    #[serde(skip)]
    closed_at: Option<NaiveDateTime>,
}

impl From<ConnReport> for ConnAuditRow {
    fn from(report: ConnReport) -> Self {
        let row = report.row;
        let closed_at = chrono::DateTime::from_timestamp(row.close_time, 0)
            .filter(|time| time.timestamp() > 0)
            .map(|time| time.naive_utc());
        let duration_seconds = row.created_at.and_then(|start| {
            // Close events have second precision. A same-second close lasts zero seconds.
            let seconds = closed_at?.and_utc().timestamp() - start.and_utc().timestamp();
            (seconds >= 0).then_some(seconds)
        });
        let end_status = if closed_at.is_some() {
            "closed"
        } else if report.has_recent_snapshot == 1 {
            "active"
        } else {
            "unknown"
        };
        Self {
            row,
            end_status,
            duration_seconds,
            closed_at,
        }
    }
}

fn conn_reports(query: Select<audit_conn::Entity>) -> Select<audit_conn::Entity> {
    use active_connection::Column as Snapshot;
    use audit_conn::Column as Audit;

    let prior = Alias::new("newer_audit_conn");
    let source = |column| (audit_conn::Entity, column);
    let newer = Query::select()
        .from_as(audit_conn::Entity, prior.clone())
        .expr(Expr::value(1))
        .and_where(Expr::col((prior.clone(), Audit::PeerId)).equals(source(Audit::PeerId)))
        .and_where(Expr::col((prior.clone(), Audit::Uuid)).equals(source(Audit::Uuid)))
        .and_where(Expr::col((prior.clone(), Audit::ConnId)).equals(source(Audit::ConnId)))
        .and_where(Expr::col((prior, Audit::Id)).gt(Expr::col(source(Audit::Id))))
        .to_owned();
    let fresh_snapshot = Query::select()
        .from(active_connection::Entity)
        .expr(Expr::value(1))
        .and_where(
            Expr::col((active_connection::Entity, Snapshot::PeerId)).equals(source(Audit::PeerId)),
        )
        .and_where(
            Expr::col((active_connection::Entity, Snapshot::Uuid)).equals(source(Audit::Uuid)),
        )
        .and_where(
            Expr::col((active_connection::Entity, Snapshot::ConnId)).equals(source(Audit::ConnId)),
        )
        .and_where(Snapshot::UpdatedAt.gte(super::active_connection::freshness_cutoff()))
        .and_where(
            Expr::col((active_connection::Entity, Snapshot::UpdatedAt))
                .gte(Expr::col(source(Audit::CreatedAt))),
        )
        .to_owned();
    let recent = Condition::all()
        .add(Audit::CloseTime.lte(0))
        .add(Audit::ConnId.gt(0))
        .add(Audit::PeerId.ne(""))
        .add(Audit::Uuid.ne(""))
        .add(Expr::exists(fresh_snapshot))
        .add(Expr::exists(newer).not());
    let has_recent_snapshot: SimpleExpr = Expr::case(recent, 1_i32).finally(0_i32).into();
    query.column_as(has_recent_snapshot, "has_recent_snapshot")
}

#[derive(Debug, Serialize)]
pub(crate) struct DeviceConnectionReport {
    id: i32,
    peer_id: String,
    from_peer: String,
    #[serde(serialize_with = "::entity::datetime::serialize_opt")]
    created_at: Option<NaiveDateTime>,
    close_time: i64,
    end_status: &'static str,
}

/// Read existing audit reports for a device on either side of a connection.
pub(crate) async fn conn_recent_for_device(
    db: &DatabaseConnection,
    device: &peer::Model,
    since: NaiveDateTime,
    until: NaiveDateTime,
    limit: u64,
) -> Result<Vec<DeviceConnectionReport>, DbErr> {
    use super::exact_device_id_eq;
    use audit_conn::Column as Audit;

    if device.id.is_empty() {
        return Ok(Vec::new());
    }
    let backend = db.get_database_backend();
    let target = exact_device_id_eq(backend, Audit::PeerId, &device.id).add_option(
        (!device.uuid.is_empty()).then(|| {
            Condition::any()
                .add(exact_device_id_eq(backend, Audit::Uuid, ""))
                .add(exact_device_id_eq(backend, Audit::Uuid, &device.uuid))
        }),
    );
    let source = exact_device_id_eq(backend, Audit::FromPeer, &device.id);
    let query = audit_conn::Entity::find()
        .filter(Condition::any().add(target).add(source))
        .filter(Audit::CreatedAt.between(since, until));
    let reports = conn_reports(query)
        .order_by_desc(Audit::CreatedAt)
        .order_by_desc(Audit::Id)
        .limit(limit)
        .into_model::<ConnReport>()
        .all(db)
        .await?;
    Ok(reports
        .into_iter()
        .map(ConnAuditRow::from)
        .map(|report| DeviceConnectionReport {
            id: report.row.id,
            peer_id: report.row.peer_id,
            from_peer: report.row.from_peer,
            created_at: report.row.created_at,
            close_time: report.row.close_time,
            end_status: report.end_status,
        })
        .collect())
}

pub(crate) async fn conn_list_with_details(
    db: &DatabaseConnection,
    query: Select<audit_conn::Entity>,
    search: &ConnSearch,
) -> Result<::entity::ListResult<ConnAuditRow>, DbErr> {
    let (page, page_size) = paginate(
        search.page.unwrap_or_default(),
        search.page_size.unwrap_or_default(),
    );
    let total = query.clone().count(db).await? as i64;
    let rows = conn_rows_with_details(db, query, (page - 1) * page_size, page_size).await?;
    Ok(::entity::ListResult::new(
        rows,
        page as i64,
        page_size as i64,
        total,
    ))
}

/// The overview needs the same status and duration without counting all audits again.
pub(super) async fn conn_rows_with_details(
    db: &DatabaseConnection,
    query: Select<audit_conn::Entity>,
    offset: u64,
    limit: u64,
) -> Result<Vec<ConnAuditRow>, DbErr> {
    let reports = conn_reports(query)
        .order_by_desc(audit_conn::Column::Id)
        .offset(offset)
        .limit(limit)
        .into_model::<ConnReport>()
        .all(db)
        .await?;
    Ok(reports.into_iter().map(ConnAuditRow::from).collect())
}

pub(crate) async fn conn_list(
    db: &DatabaseConnection,
    search: ScriptSearch,
    conn_type: Option<i32>,
) -> Result<::entity::ListResult<audit_conn::Model>, DbErr> {
    use audit_conn::Column as C;
    let mut query = audit_conn::Entity::find();
    if let Some(kind) = conn_type {
        // A pending "new" event has a default zero type until the peer logs in.
        query = query.filter(C::Type.eq(kind)).filter(C::FromPeer.ne(""));
    }
    search.list(db, query, C::PeerId, C::CreatedAt, C::Id).await
}

pub async fn conn_info_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> Result<Option<audit_conn::Model>, DbErr> {
    audit_conn::Entity::find_by_id(id).one(db).await
}

pub async fn delete_conn(db: &DatabaseConnection, id: i32) -> Result<(), DbErr> {
    audit_conn::Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

pub async fn batch_delete_conn(db: &DatabaseConnection, ids: &[i32]) -> Result<(), DbErr> {
    delete_log_rows::<audit_conn::Entity>(db, audit_conn::Column::Id, ids).await
}

pub(super) async fn delete_log_rows<E: EntityTrait>(
    db: &DatabaseConnection,
    column: E::Column,
    ids: &[i32],
) -> Result<(), DbErr> {
    if ids.is_empty() || ids.iter().any(|id| *id <= 0) {
        return Err(DbErr::Custom("Select existing log entries".into()));
    }
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let tx = db.begin().await?;
    // Keep bind counts below SQLite's limit without allowing a partially committed selection.
    for chunk in ids.chunks(500) {
        let deleted = E::delete_many()
            .filter(column.is_in(chunk.iter().copied()))
            .exec(&tx)
            .await?;
        if deleted.rows_affected != chunk.len() as u64 {
            return Err(DbErr::RecordNotFound("Log entries changed. Refresh and retry".into()));
        }
    }
    tx.commit().await
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnPeer {
    id: String,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnEvent {
    action: Option<String>,
    conn_id: i64,
    peer_id: String,
    from_peer: String,
    from_name: String,
    ip: String,
    session_id: String,
    audit_instance: Option<String>,
    r#type: i32,
    uuid: String,
    close_time: i64,
    note: Option<String>,
    peer: Option<ConnPeer>,
}

pub async fn record_conn_event(db: &impl ConnectionTrait, body: &JsonValue) -> Result<(), DbErr> {
    let event = ConnEvent::from_json(body)?;

    if let Some(note) = &event.note {
        update_conn_note(db, &event, note).await?;
        return Ok(());
    }

    if let Some(action) = &event.action {
        match action.as_str() {
            "new" => insert_conn_event(db, &event).await?,
            "close" => update_conn_event(db, &event).await?,
            _ => {}
        }
        return Ok(());
    }

    if event.peer.is_some() {
        update_conn_event(db, &event).await?;
    }

    Ok(())
}

pub async fn active_conn_guid(
    db: &DatabaseConnection,
    peer_id: &str,
    session_id: &str,
    conn_type: Option<i32>,
) -> Result<Option<String>, DbErr> {
    let mut query = audit_conn::Entity::find()
        .filter(audit_conn::Column::PeerId.eq(peer_id))
        .filter(audit_conn::Column::SessionId.eq(session_id));
    if let Some(conn_type) = conn_type {
        query = query.filter(audit_conn::Column::Type.eq(conn_type));
    }
    let row = query.order_by_desc(audit_conn::Column::Id).one(db).await?;
    Ok(row.map(|row| row.id.to_string()))
}

pub async fn update_conn_note_by_guid(
    db: &DatabaseConnection,
    guid: &str,
    note: &str,
    owner_id: Option<i32>,
) -> Result<(), DbErr> {
    let mut query = audit_conn::Entity::update_many()
        .col_expr(audit_conn::Column::Note, Expr::value(note.to_string()))
        .col_expr(
            audit_conn::Column::UpdatedAt,
            Expr::value(crate::services::now()),
        );
    query = match guid.parse::<i32>() {
        Ok(id) => query.filter(audit_conn::Column::Id.eq(id)),
        Err(_) => query.filter(audit_conn::Column::SessionId.eq(guid)),
    };
    if let Some(owner_id) = owner_id {
        let devices = peer::Entity::find()
            .select_only()
            .column(peer::Column::Id)
            .filter(peer::Column::UserId.eq(owner_id))
            .into_tuple::<String>()
            .all(db)
            .await?;
        query = query.filter(
            Condition::any()
                .add(audit_conn::Column::PeerId.is_in(devices.clone()))
                .add(audit_conn::Column::FromPeer.is_in(devices)),
        );
    }
    if query.exec(db).await?.rows_affected == 0 {
        return Err(DbErr::Custom(
            "audit not found or not authorized".to_string(),
        ));
    }
    Ok(())
}

async fn insert_conn_event(db: &impl ConnectionTrait, event: &ConnEvent) -> Result<(), DbErr> {
    let now = crate::services::now();
    let am = audit_conn::ActiveModel {
        action: Set(event.action.clone().unwrap_or_default()),
        conn_id: Set(event.conn_id),
        peer_id: Set(event.peer_id.clone()),
        from_peer: Set(event.from_peer.clone()),
        from_name: Set(event.from_name.clone()),
        ip: Set(event.ip.clone()),
        session_id: Set(event.session_id.clone()),
        audit_instance: Set(event.audit_instance.clone()),
        r#type: Set(event.r#type),
        uuid: Set(event.uuid.clone()),
        note: Set(String::new()),
        close_time: Set(event.close_time),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    am.insert(db).await?;
    Ok(())
}

async fn update_conn_note(
    db: &impl ConnectionTrait,
    event: &ConnEvent,
    note: &str,
) -> Result<(), DbErr> {
    // Controller notes are normally session-wide and have no instance ID.
    let mut update = audit_conn::Entity::update_many();
    if let Some(instance) = &event.audit_instance {
        update = update.filter(audit_conn::Column::AuditInstance.eq(instance));
    }
    update
        .col_expr(audit_conn::Column::Note, Expr::value(note.to_string()))
        .col_expr(
            audit_conn::Column::UpdatedAt,
            Expr::value(crate::services::now()),
        )
        .filter(audit_conn::Column::SessionId.eq(&event.session_id))
        .filter(
            Condition::any()
                .add(audit_conn::Column::PeerId.eq(&event.peer_id))
                .add(audit_conn::Column::FromPeer.eq(&event.peer_id)),
        )
        .exec(db)
        .await?;
    Ok(())
}

async fn update_conn_event(db: &impl ConnectionTrait, event: &ConnEvent) -> Result<(), DbErr> {
    use audit_conn::Column as Col;
    use sea_orm::sea_query::Func;

    if event.peer_id.is_empty() {
        return Err(DbErr::Custom("missing audit device identity".to_string()));
    }

    // Connection numbers can repeat after a restart. Pick the latest row BEFORE
    // checking close_time, so a duplicate close cannot fall back to an older row.
    let backend = db.get_database_backend();
    let latest = Alias::new("latest_id");
    let matched = Alias::new("session_row_id");
    let mut rows = Query::select();
    rows.from(audit_conn::Entity)
        .expr_as(Func::max(Expr::col(Col::Id)), latest.clone())
        .and_where(Col::ConnId.eq(event.conn_id))
        .cond_where(super::exact_device_id_eq(
            backend,
            Col::PeerId,
            &event.peer_id,
        ));
    if !event.uuid.is_empty() {
        rows.cond_where(super::exact_device_id_eq(backend, Col::Uuid, &event.uuid));
    }
    // A paired client may reuse both the connection number and the controller
    // session. Scope the whole history check to its individual connection.
    rows.and_where(match &event.audit_instance {
        Some(instance) => Col::AuditInstance.eq(instance),
        None => Col::AuditInstance.is_null(),
    });
    let mut target = Query::select();
    target.column(latest.clone());
    let mut update = audit_conn::Entity::update_many().filter(Col::CloseTime.eq(0));
    if !matches!(event.session_id.as_str(), "" | "0") {
        // "new" precedes login. Accept an initial binding, but never attach a
        // delayed report from an older session to a still-unidentified row.
        let same = super::exact_device_id_eq(backend, Col::SessionId, &event.session_id);
        rows.expr_as(
            Func::max(Expr::case(same.clone(), Expr::col(Col::Id))),
            matched.clone(),
        );
        target.cond_where(
            Condition::any()
                .add(Expr::col(matched.clone()).is_null())
                .add(Expr::col(matched).equals(latest)),
        );
        update = update
            .filter(
                Condition::any()
                    .add(Col::SessionId.is_in(["", "0"]))
                    .add(same),
            )
            .col_expr(Col::SessionId, Expr::value(event.session_id.clone()));
    }
    // The aggregate derived table also supports MySQL self-table updates.
    target.from_subquery(rows, Alias::new("connection_rows"));
    if event.action.as_deref() == Some("close") {
        let close_time = if event.close_time > 0 {
            event.close_time
        } else {
            chrono::Utc::now().timestamp()
        };
        update = update
            .col_expr(Col::Action, Expr::value("close"))
            .col_expr(Col::CloseTime, Expr::value(close_time));
    } else if let Some(peer) = &event.peer {
        update = update
            .col_expr(Col::FromPeer, Expr::value(peer.id.clone()))
            .col_expr(Col::FromName, Expr::value(peer.name.clone()))
            .col_expr(Col::Type, Expr::value(event.r#type));
    }
    update
        .col_expr(Col::UpdatedAt, Expr::value(crate::services::now()))
        .filter(Col::Id.in_subquery(target))
        .exec(db)
        .await?;
    Ok(())
}

impl ConnEvent {
    fn from_json(body: &JsonValue) -> Result<Self, DbErr> {
        // Invalid explicit IDs must never silently select the legacy namespace.
        let audit_instance = body
            .get("audit_instance")
            .map(|value| {
                value
                    .as_str()
                    .and_then(|raw| uuid::Uuid::parse_str(raw).ok())
                    .filter(|id| !id.is_nil())
                    .map(|id| id.to_string())
                    .ok_or_else(|| DbErr::Custom("invalid audit_instance".to_owned()))
            })
            .transpose()?;
        let peer = parse_peer(body.get("peer"));
        let peer_id = first_non_empty(&[string_field(body, "id"), string_field(body, "peer_id")]);
        let from_peer = first_non_empty(&[
            string_field(body, "from_peer"),
            peer.as_ref().map(|p| p.id.clone()).unwrap_or_default(),
        ]);
        let from_name = first_non_empty(&[
            string_field(body, "from_name"),
            peer.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
        ]);

        Ok(Self {
            action: body.get("action").map(value_to_string),
            conn_id: i64_field(body, "conn_id"),
            peer_id,
            from_peer,
            from_name,
            ip: string_field(body, "ip"),
            session_id: string_field(body, "session_id"),
            audit_instance,
            r#type: i32_field(body, "type"),
            uuid: string_field(body, "uuid"),
            close_time: i64_field(body, "close_time"),
            note: body.get("note").map(value_to_string),
            peer,
        })
    }
}

fn parse_peer(value: Option<&JsonValue>) -> Option<ConnPeer> {
    match value? {
        JsonValue::Array(items) => Some(ConnPeer {
            id: items.first().map(value_to_string).unwrap_or_default(),
            name: items.get(1).map(value_to_string).unwrap_or_default(),
        }),
        value => Some(ConnPeer {
            id: value_to_string(value),
            name: String::new(),
        }),
    }
}

fn first_non_empty(values: &[String]) -> String {
    values
        .iter()
        .find(|v| !v.is_empty())
        .cloned()
        .unwrap_or_default()
}

fn string_field(body: &JsonValue, key: &str) -> String {
    body.get(key).map(value_to_string).unwrap_or_default()
}

fn i64_field(body: &JsonValue, key: &str) -> i64 {
    body.get(key).map(value_to_i64).unwrap_or(0)
}

fn i32_field(body: &JsonValue, key: &str) -> i32 {
    i32::try_from(i64_field(body, key)).unwrap_or(0)
}

fn bool_field(body: &JsonValue, key: &str) -> bool {
    match body.get(key) {
        Some(JsonValue::Bool(v)) => *v,
        Some(JsonValue::String(v)) => matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "true" | "y" | "yes" | "1"
        ),
        Some(JsonValue::Number(v)) => v.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

fn value_to_string(value: &JsonValue) -> String {
    match value {
        JsonValue::String(s) => s.clone(),
        JsonValue::Number(n) => n.to_string(),
        JsonValue::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn value_to_i64(value: &JsonValue) -> i64 {
    match value {
        JsonValue::Number(n) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|v| i64::try_from(v).ok()))
            .unwrap_or(0),
        JsonValue::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{
        ConnectOptions, ConnectionTrait, Database, EntityTrait, PaginatorTrait, QueryOrder, Schema,
    };
    use serde_json::json;

    async fn setup_audit_db() -> DatabaseConnection {
        let mut options = ConnectOptions::new("sqlite::memory:");
        options.max_connections(1);
        let db = Database::connect(options).await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        let stmt = schema
            .create_table_from_entity(audit_conn::Entity)
            .to_owned();
        db.execute(backend.build(&stmt)).await.unwrap();
        let stmt = schema
            .create_table_from_entity(audit_file::Entity)
            .to_owned();
        db.execute(backend.build(&stmt)).await.unwrap();
        let stmt = schema
            .create_table_from_entity(active_connection::Entity)
            .to_owned();
        db.execute(backend.build(&stmt)).await.unwrap();
        db
    }

    #[tokio::test]
    async fn stale_batch_selections_retain_logs_across_pages_and_duplicate_ids_count_once() {
        let db = setup_audit_db().await;
        let rows = (1..=501).map(|id| audit_conn::ActiveModel {
            id: Set(id),
            ..Default::default()
        });
        audit_conn::Entity::insert_many(rows).exec_without_returning(&db).await.unwrap();
        let mut selection: Vec<_> = (1..=502).collect();
        assert!(batch_delete_conn(&db, &selection).await.is_err());
        assert_eq!(audit_conn::Entity::find().count(&db).await.unwrap(), 501);
        selection[501] = 1;
        batch_delete_conn(&db, &selection).await.unwrap();
        assert_eq!(audit_conn::Entity::find().count(&db).await.unwrap(), 0);

        let schema = Schema::new(DbBackend::Sqlite);
        db.execute(DbBackend::Sqlite.build(&schema.create_table_from_entity(login_log::Entity)))
            .await.unwrap();
        login_log::ActiveModel { id: Set(1), ..Default::default() }.insert(&db).await.unwrap();
        audit_file::ActiveModel { id: Set(1), ..Default::default() }.insert(&db).await.unwrap();
        for invalid in [vec![], vec![1, 0], vec![1, 2]] {
            assert!(batch_delete_file(&db, &invalid).await.is_err());
            assert!(crate::services::login_log::batch_delete(&db, &invalid).await.is_err());
        }
        assert_eq!(audit_file::Entity::find().count(&db).await.unwrap(), 1);
        assert_eq!(login_log::Entity::find().count(&db).await.unwrap(), 1);
        batch_delete_file(&db, &[1]).await.unwrap();
        crate::services::login_log::batch_delete(&db, &[1]).await.unwrap();
        assert_eq!(audit_file::Entity::find().count(&db).await.unwrap(), 0);
        assert_eq!(login_log::Entity::find().count(&db).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn connection_list_and_csv_share_keyword_and_inclusive_local_day_filters() {
        let db = setup_audit_db().await;
        let note = " =中文,\"原文\"\n第二行";
        for (id, timestamp, target, source, name) in [
            (1, "2026-03-08 04:59:59", "target-a", "source-a", "Operator"),
            (2, "2026-03-08 05:00:00", "target-a", "source-a", "Operator"),
            (3, "2026-03-09 03:59:59", "target-a", "source-a", "Operator"),
            (4, "2026-03-09 04:00:00", "target-a", "source-a", "Operator"),
            (5, "2026-03-08 16:00:00", "target-b", "source-a", "Operator"),
            (6, "2026-03-08 16:00:00", "target-a", "source-b", "Operator"),
            (7, "2026-03-08 16:00:00", "target-a", "source-a", "Other"),
        ] {
            let start =
                NaiveDateTime::parse_from_str(timestamp, ::entity::datetime::FORMAT).unwrap();
            audit_conn::ActiveModel {
                id: Set(id),
                peer_id: Set(target.to_owned()),
                from_peer: Set(source.to_owned()),
                from_name: Set(name.to_owned()),
                ip: Set("203.0.113.14".to_owned()),
                created_at: Set(Some(start)),
                close_time: Set(start.and_utc().timestamp() + 60),
                note: Set(if id != 7 { note } else { "other 50%_!" }.to_owned()),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        let zone = chrono_tz::America::New_York;
        let search = ConnSearch {
            page: Some(2),
            page_size: Some(1),
            peer_id: Some("target-a".into()),
            from_peer: Some("source-a".into()),
            q: Some("中文".into()),
            from: Some("2026-03-08".into()),
            to: Some("2026-03-08".into()),
            ..ConnSearch::default()
        };
        let query = search.query(db.get_database_backend(), zone).unwrap();
        let listed = conn_list_with_details(&db, query.clone(), &search)
            .await
            .unwrap();
        assert_eq!(listed.total, 2);
        assert_eq!(listed.list[0].row.id, 2);
        assert_eq!(listed.list[0].duration_seconds, Some(60));
        assert_eq!(listed.list[0].end_status, "closed");
        let exported = conn_export(&db, query, ExportSelection::default())
            .await
            .unwrap();
        let exported = exported.split_once("\r\n").unwrap().1;
        assert!(exported.starts_with("\"3\","));
        assert!(exported.contains("\r\n\"2\","));
        assert!(exported.contains("\"2026-03-08T05:00:00Z\",\"2026-03-08T05:01:00Z\",\"60\",\"closed\",\"' =中文,\"\"原文\"\"\n第二行\""));
        assert_eq!(exported.matches("\r\n").count(), 2);

        for (keyword, total) in [
            ("target-b", 1),
            ("source-b", 1),
            ("Operator", 6),
            ("203.0.113.14", 7),
            ("%_!", 1),
        ] {
            let search = ConnSearch {
                q: Some(keyword.into()),
                ..ConnSearch::default()
            };
            let query = search.query(db.get_database_backend(), zone).unwrap();
            assert_eq!(query.count(&db).await.unwrap(), total, "{keyword}");
        }
    }

    #[test]
    fn connection_date_filters_validate_dates_and_handle_a_skipped_day() {
        let zone = chrono_tz::Pacific::Apia;
        for invalid in ["2026-1-01", "2026-01-32", "2026-01-01T00:00:00Z"] {
            let search = ConnSearch {
                from: Some(invalid.into()),
                ..ConnSearch::default()
            };
            assert_eq!(
                search.query(DbBackend::Sqlite, zone).unwrap_err(),
                "AuditDateFormat"
            );
        }
        let backwards = ConnSearch {
            from: Some("2026-04-01".into()),
            to: Some("2026-03-31".into()),
            ..ConnSearch::default()
        };
        assert_eq!(
            backwards.query(DbBackend::Sqlite, zone).unwrap_err(),
            "AuditDateOrder"
        );
        let skipped = NaiveDate::from_ymd_opt(2011, 12, 30).unwrap();
        assert_eq!(
            start_of_day(skipped, zone).unwrap(),
            start_of_day(skipped.succ_opt().unwrap(), zone).unwrap()
        );
    }

    #[tokio::test]
    async fn exact_device_filters_match_the_same_rows_in_both_audit_lists_and_exports() {
        let db = setup_audit_db().await;
        for (id, source) in [("Lab1", "East1"), ("Lab10", "East10"), ("lab1", "east1")] {
            let body = json!({"action":"new","peer_id":id,"from_peer":source});
            record_conn_event(&db, &body).await.unwrap();
            record_file_event(&db, &body).await.unwrap();
        }
        for (params, total) in [
            (json!({"peer_id":"Lab1"}), 3),
            (
                json!({"peer_id":"Lab1","exact_peer_id":true,"from_peer":"Ea"}),
                1,
            ),
            (
                json!({"from_peer":"East1","exact_from_peer":true,"peer_id":"La"}),
                1,
            ),
        ] {
            let search: ConnSearch = serde_json::from_value(params.clone()).unwrap();
            let query = search.query(db.get_database_backend(), Tz::UTC).unwrap();
            let connections = conn_list_with_details(&db, query.clone(), &search)
                .await
                .unwrap();
            let connection_csv = conn_export(&db, query, ExportSelection::default())
                .await
                .unwrap();
            let files: FileSearch = serde_json::from_value(params).unwrap();
            let file_csv = file_export(&db, &files, ExportSelection::default())
                .await
                .unwrap();
            let files = file_list_with_details(&db, files).await.unwrap();
            assert_eq!(connections.total, total);
            assert_eq!(files.total, total);
            for csv in [connection_csv, file_csv] {
                assert_eq!(csv.matches("\r\n").count(), total as usize + 1);
                assert!(csv.contains("\"Lab1\""));
            }
        }
    }

    #[tokio::test]
    async fn connection_list_requires_a_fresh_matching_snapshot_for_active_status() {
        let db = setup_audit_db().await;
        for (conn_id, uuid) in [
            (1, "peer-uuid"),
            (1, "peer-uuid"),
            (2, "peer-uuid"),
            (3, "wrong-uuid"),
        ] {
            record_conn_event(
                &db,
                &json!({"action":"new","conn_id":conn_id,"id":"target","uuid":uuid}),
            )
            .await
            .unwrap();
        }
        super::super::active_connection::sync_for_device(&db, "target", "peer-uuid", &[1, 2, 3])
            .await
            .unwrap();
        active_connection::Entity::update_many()
            .filter(active_connection::Column::ConnId.eq(2))
            .col_expr(
                active_connection::Column::UpdatedAt,
                Expr::value(
                    super::super::active_connection::freshness_cutoff()
                        - chrono::TimeDelta::seconds(1),
                ),
            )
            .exec(&db)
            .await
            .unwrap();
        let search = ConnSearch::default();
        let query = search.query(db.get_database_backend(), Tz::UTC).unwrap();
        let listed = conn_list_with_details(&db, query, &search).await.unwrap();
        let status: Vec<_> = listed.list.iter().map(|report| report.end_status).collect();
        assert_eq!(status, ["unknown", "unknown", "active", "unknown"]);
    }

    #[tokio::test]
    async fn csv_rejects_exports_above_the_row_or_byte_limit() {
        let rows = futures_util::stream::iter((0..=EXPORT_MAX_ROWS).map(Ok));
        assert!(matches!(
            export_csv(rows, ExportSelection::default(), &["test"], |csv, _| csv
                .write_row(["row"]))
            .await,
            Err(ExportError::Limit)
        ));
        let rows = futures_util::stream::iter([Ok("a".repeat(EXPORT_MAX_BYTES))]);
        assert!(matches!(
            export_csv(rows, ExportSelection::default(), &["test"], |csv, data| csv
                .write_row([data.as_str()]))
            .await,
            Err(ExportError::Limit)
        ));
    }

    #[test]
    fn csv_quotes_columns_and_protects_spreadsheet_formula_prefixes() {
        let mut csv = CsvDocument(String::new());
        csv.write_row([
            "=1",
            "+1",
            "-1",
            "@1",
            "\tword",
            "\rword",
            "\nword",
            " \u{feff}＝1",
            "中文,\"引号\"\n下一行",
        ])
        .unwrap();
        assert_eq!(csv.0, "\"'=1\",\"'+1\",\"'-1\",\"'@1\",\"'\tword\",\"'\rword\",\"'\nword\",\"' \u{feff}＝1\",\"中文,\"\"引号\"\"\n下一行\"\r\n");
    }

    async fn count_conn_rows(db: &DatabaseConnection) -> u64 {
        audit_conn::Entity::find().count(db).await.unwrap()
    }

    async fn only_conn_row(db: &DatabaseConnection) -> audit_conn::Model {
        audit_conn::Entity::find()
            .order_by_asc(audit_conn::Column::Id)
            .one(db)
            .await
            .unwrap()
            .unwrap()
    }

    async fn count_file_rows(db: &DatabaseConnection) -> u64 {
        audit_file::Entity::find().count(db).await.unwrap()
    }

    async fn only_file_row(db: &DatabaseConnection) -> audit_file::Model {
        audit_file::Entity::find()
            .order_by_asc(audit_file::Column::Id)
            .one(db)
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn conn_event_updates_a_single_lifecycle_record() {
        let db = setup_audit_db().await;

        record_conn_event(
            &db,
            &json!({
                "action": "new",
                "conn_id": 762,
                "id": "182921366",
                "ip": "103.156.242.225",
                "session_id": 0,
                "uuid": "u-1"
            }),
        )
        .await
        .unwrap();
        assert_eq!(count_conn_rows(&db).await, 1);

        let row = only_conn_row(&db).await;
        assert_eq!(row.action, "new");
        assert_eq!(row.conn_id, 762);
        assert_eq!(row.peer_id, "182921366");
        assert_eq!(row.session_id, "0");

        record_conn_event(
            &db,
            &json!({
                "conn_id": 762,
                "id": "182921366",
                "peer": ["1139987256", "SYSTEM"],
                "session_id": 17409556129324805845u64,
                "type": 0,
                "uuid": "u-1"
            }),
        )
        .await
        .unwrap();
        assert_eq!(count_conn_rows(&db).await, 1);

        let row = only_conn_row(&db).await;
        assert_eq!(row.peer_id, "182921366");
        assert_eq!(row.from_peer, "1139987256");
        assert_eq!(row.from_name, "SYSTEM");
        assert_eq!(row.session_id, "17409556129324805845");
        assert_eq!(row.r#type, 0);

        record_conn_event(
            &db,
            &json!({
                "id": "1139987256",
                "note": "operator note",
                "session_id": 17409556129324805845u64
            }),
        )
        .await
        .unwrap();
        assert_eq!(count_conn_rows(&db).await, 1);

        let row = only_conn_row(&db).await;
        assert_eq!(row.note, "operator note");

        record_conn_event(
            &db,
            &json!({
                "action": "close",
                "conn_id": 762,
                "id": "182921366",
                "session_id": 17409556129324805845u64,
                "uuid": "u-1"
            }),
        )
        .await
        .unwrap();
        assert_eq!(count_conn_rows(&db).await, 1);

        let mut row = only_conn_row(&db).await;
        assert_eq!(row.action, "close");
        assert!(row.close_time > 0);
        row.created_at = chrono::DateTime::from_timestamp(row.close_time, 500_000_000)
            .map(|time| time.naive_utc());
        let report = ConnAuditRow::from(ConnReport {
            row,
            has_recent_snapshot: 0,
        });
        assert_eq!(report.duration_seconds, Some(0));
    }

    #[tokio::test]
    async fn reused_conn_id_keeps_history_and_rejects_late_reports() {
        let db = setup_audit_db().await;
        let report = |mut body: JsonValue| {
            body["id"] = json!("device");
            body["uuid"] = json!("uuid");
            body["conn_id"] = json!(42);
            body
        };
        for event in [
            json!({"action":"new","session_id":0}),
            json!({"peer":["first","A"],"session_id":11}),
            json!({"action":"close","session_id":11,"close_time":100}),
        ] {
            record_conn_event(&db, &report(event)).await.unwrap();
        }
        let first = only_conn_row(&db).await;
        assert_eq!(first.close_time, 100);
        for event in [
            json!({"action":"new"}),
            json!({"action":"close","session_id":11,"close_time":101}),
            json!({"peer":["late","A"],"session_id":11}),
            json!({"peer":["second","B"],"session_id":22}),
            json!({"peer":["wrong","C"],"session_id":33}),
            json!({"action":"close","session_id":33,"close_time":102}),
            json!({"action":"close","session_id":22,"close_time":200}),
            json!({"action":"close","session_id":22,"close_time":201}),
        ] {
            record_conn_event(&db, &report(event)).await.unwrap();
        }
        let rows = audit_conn::Entity::find()
            .order_by_asc(audit_conn::Column::Id)
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], first);
        assert_eq!(rows[1].from_peer, "second");
        assert_eq!(rows[1].session_id, "22");
        assert_eq!(rows[1].close_time, 200);
    }

    #[tokio::test]
    async fn reconnect_reuses_session_but_closes_only_the_reported_instance() {
        let db = setup_audit_db().await;
        let first = uuid::Uuid::new_v4().to_string();
        let second = uuid::Uuid::new_v4().to_string();
        let report = |instance: &str, mut body: JsonValue| {
            body["id"] = json!("device");
            body["uuid"] = json!("uuid");
            body["conn_id"] = json!(7);
            body["audit_instance"] = json!(instance);
            body
        };
        for (instance, name) in [(&first, "A"), (&second, "B")] {
            let new = report(instance, json!({"action":"new","session_id":0}));
            let login = report(instance, json!({"peer":["operator",name],"session_id":11}));
            record_conn_event(&db, &new).await.unwrap();
            record_conn_event(&db, &login).await.unwrap();
        }
        let close = |time| json!({"action":"close","close_time":time,"session_id":11});
        let mut legacy = report(&second, close(50));
        legacy.as_object_mut().unwrap().remove("audit_instance");
        record_conn_event(&db, &legacy).await.unwrap();
        for (instance, time) in [(&first, 100), (&first, 101), (&second, 200)] {
            record_conn_event(&db, &report(instance, close(time)))
                .await
                .unwrap();
        }
        let note = json!({"id":"operator","session_id":11,"note":"shared"});
        record_conn_event(&db, &note).await.unwrap();
        let specific = report(&second, json!({"session_id":11,"note":"second"}));
        record_conn_event(&db, &specific).await.unwrap();
        let rows = audit_conn::Entity::find()
            .order_by_asc(audit_conn::Column::Id)
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].note, "shared");
        assert_eq!(rows[1].note, "second");
        for (row, name, time) in [(&rows[0], "A", 100), (&rows[1], "B", 200)] {
            assert_eq!(row.session_id, "11");
            assert_eq!(row.from_name, name);
            assert_eq!(row.close_time, time);
            assert!(serde_json::to_value(row)
                .unwrap()
                .get("audit_instance")
                .is_none());
        }
    }

    #[tokio::test]
    async fn invalid_or_unmatched_instance_cannot_close_a_legacy_connection() {
        let db = setup_audit_db().await;
        let mut body = json!({"id":"device","conn_id":7,"action":"new"});
        record_conn_event(&db, &body).await.unwrap();
        body["action"] = json!("close");
        for invalid in [
            json!(""),
            json!("bad"),
            json!(0),
            json!(null),
            json!(uuid::Uuid::nil().to_string()),
        ] {
            body["audit_instance"] = invalid;
            assert!(record_conn_event(&db, &body).await.is_err());
        }
        body["audit_instance"] = json!(uuid::Uuid::new_v4().to_string());
        record_conn_event(&db, &body).await.unwrap();
        assert_eq!(only_conn_row(&db).await.close_time, 0);
    }

    #[tokio::test]
    async fn legacy_close_never_falls_back_to_an_older_unclosed_row() {
        let db = setup_audit_db().await;
        for event in [
            json!({"id":"device","conn_id":7,"action":"new"}),
            json!({"id":"device","conn_id":7,"action":"new","session_id":44}),
            json!({"id":"device","conn_id":7,"peer":["remote","B"],"session_id":0}),
            json!({"id":"device","conn_id":7,"action":"close","close_time":200}),
            json!({"id":"device","conn_id":7,"action":"close","close_time":201}),
        ] {
            record_conn_event(&db, &event).await.unwrap();
        }
        let rows = audit_conn::Entity::find()
            .order_by_asc(audit_conn::Column::Id)
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows[0].close_time, 0);
        assert!(rows[0].from_peer.is_empty());
        assert_eq!(rows[1].session_id, "44");
        assert_eq!(rows[1].from_peer, "remote");
        assert_eq!(rows[1].close_time, 200);
    }

    #[tokio::test]
    async fn connection_events_only_update_the_reporting_device() {
        let db = setup_audit_db().await;
        for (id, uuid) in [("device-a", "uuid-a"), ("device-b", "uuid-b")] {
            record_conn_event(
                &db,
                &json!({"action": "new", "conn_id": 1, "id": id, "uuid": uuid}),
            )
            .await
            .unwrap();
        }
        record_conn_event(&db, &json!({"conn_id": 1, "id": "device-a", "peer": ["remote", "operator"], "session_id": "session-a"}))
            .await.unwrap();
        record_conn_event(
            &db,
            &json!({"action": "close", "conn_id": 1, "id": "device-a", "uuid": "uuid-a"}),
        )
        .await
        .unwrap();
        let rows = audit_conn::Entity::find()
            .order_by_asc(audit_conn::Column::Id)
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows[0].action, "close");
        assert_eq!(rows[0].from_peer, "remote");
        assert_eq!(rows[0].session_id, "session-a");
        assert_eq!(rows[1].action, "new");
        assert_eq!(rows[1].uuid, "uuid-b");
        assert!(rows[1].from_peer.is_empty());
        assert!(rows[1].session_id.is_empty());
        for body in [
            json!({"action": "close", "conn_id": 1}),
            json!({"peer": ["remote", "operator"], "conn_id": 1}),
        ] {
            assert!(record_conn_event(&db, &body).await.is_err());
        }
    }

    #[tokio::test]
    async fn active_conn_guid_can_update_note_by_guid() {
        let db = setup_audit_db().await;

        record_conn_event(
            &db,
            &json!({
                "action": "new",
                "conn_id": 762,
                "id": "182921366",
                "session_id": "17409556129324805845",
                "type": 0,
                "uuid": "u-1"
            }),
        )
        .await
        .unwrap();

        let guid = active_conn_guid(&db, "182921366", "17409556129324805845", Some(0))
            .await
            .unwrap()
            .unwrap();
        update_conn_note_by_guid(&db, &guid, "operator note", None)
            .await
            .unwrap();

        let row = only_conn_row(&db).await;
        assert_eq!(row.note, "operator note");
    }

    #[test]
    fn conn_event_keeps_large_numeric_session_id_as_string() {
        let event = ConnEvent::from_json(&json!({
            "session_id": 17409556129324805845u64
        }))
        .unwrap();

        assert_eq!(event.session_id, "17409556129324805845");
    }

    #[tokio::test]
    async fn file_event_maps_rustdesk_client_fields_like_go_api() {
        let db = setup_audit_db().await;

        record_file_event(
            &db,
            &json!({
                "id": "182921366",
                "uuid": "u-1",
                "peer_id": "1139987256",
                "type": 1,
                "path": "/tmp/report.txt",
                "is_file": true,
                "info": serde_json::json!({
                    "ip": "103.156.242.225",
                    "name": "SYSTEM",
                    "num": 3,
                    "files": [["report.txt", 1024]]
                }).to_string()
            }),
        )
        .await
        .unwrap();

        assert_eq!(count_file_rows(&db).await, 1);
        let row = only_file_row(&db).await;
        assert_eq!(row.peer_id, "182921366");
        assert_eq!(row.from_peer, "1139987256");
        assert_eq!(row.from_name, "SYSTEM");
        assert_eq!(row.ip, "103.156.242.225");
        assert_eq!(row.num, 3);
        assert_eq!(row.path, "/tmp/report.txt");
        assert!(row.is_file);
        assert_eq!(row.r#type, 1);
        let detail = serde_json::to_value(FileAuditRow::from_row(row)).unwrap();
        assert_eq!(detail["direction"], "received");
        assert_eq!(detail["file_count"], 3);
        assert_eq!(detail["size_bytes"], "1024");
        assert_eq!(detail["size_is_partial"], true);
        assert_eq!(detail["files_truncated"], false);
        assert_eq!(
            detail["files"],
            json!([{ "name": "report.txt", "size_bytes": "1024" }])
        );
        let search = FileSearch {
            direction: Some(FileDirection::Received),
            peer_id: Some("182921".to_owned()),
            from_peer: Some("113998".to_owned()),
            path: Some("report".to_owned()),
            ..FileSearch::default()
        };
        let exported = file_export(&db, &search, ExportSelection::default())
            .await
            .unwrap();
        assert!(exported
            .contains("\"/tmp/report.txt\",\"true\",\"received\",\"3\",\"1024\",\"partial\""));
        assert_eq!(file_list_with_details(&db, search).await.unwrap().total, 1);
    }

    #[tokio::test]
    async fn file_totals_cover_the_entire_report_and_flag_incomplete_sizes() {
        let db = setup_audit_db().await;
        let mut files: Vec<_> = (1..=25).map(|n| json!([format!("{n}.txt"), n])).collect();
        record_file_event(&db, &json!({
            "id": "host", "type": 0, "info": { "num": 25, "files": files }
        })).await.unwrap();
        let reports = file_list_with_details(&db, FileSearch::default()).await.unwrap();
        let report = serde_json::to_value(&reports.list[0]).unwrap();
        assert_eq!(report["files"].as_array().unwrap().len(), 10);
        assert_eq!(report["files_truncated"], true);
        assert_eq!(report["size_bytes"], "325");
        assert_eq!(report["size_is_partial"], false);
        let csv = file_export(&db, &FileSearch::default(), ExportSelection::default())
            .await
            .unwrap();
        assert!(csv.contains("\"sent\",\"25\",\"325\",\"complete\""));
        assert!(csv.lines().next().unwrap().ends_with("\"files_truncated\""));
        assert!(csv.lines().nth(1).unwrap().ends_with("\"true\""));

        let mut row = only_file_row(&db).await;
        files[24] = json!(["missing.txt", null]);
        row.info = json!({"files":files}).to_string();
        let incomplete = FileAuditRow::from_row(row.clone());
        assert_eq!(incomplete.size_bytes.as_deref(), Some("300"));
        assert!(incomplete.size_is_partial);
        files[24] = json!(["large.txt", u64::MAX]);
        row.info = json!({"files":files}).to_string();
        let overflow = FileAuditRow::from_row(row);
        assert!(overflow.size_bytes.is_none() && overflow.size_is_partial);
    }

    #[tokio::test]
    async fn file_audit_distinguishes_reported_zero_and_sparse_legacy_rows() {
        let db = setup_audit_db().await;
        audit_file::ActiveModel {
            peer_id: Set("legacy-device".to_owned()),
            path: Set("/home/legacy.txt".to_owned()),
            r#type: Set(0),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        record_file_event(&db, &json!({ "peer_id": "sparse", "type": "invalid" }))
            .await
            .unwrap();
        record_file_event(
            &db,
            &json!({
                "id": "host",
                "peer_id": "remote",
                "conn_id": 325,
                "type": 0,
                "path": "/home/complete.txt",
                "info": {
                    "num": 1,
                    "files": [["", 9007199254740993u64]],
                },
            }),
        )
        .await
        .unwrap();

        let reports = file_list_with_details(&db, FileSearch::default())
            .await
            .unwrap();
        assert_eq!(reports.total, 3);
        let report = serde_json::to_value(&reports.list[0]).unwrap();
        assert_eq!(report["direction"], "sent");
        assert_eq!(report["conn_id"], 325);
        assert_eq!(report["peer_id"], "host");
        assert_eq!(report["from_peer"], "remote");
        assert_eq!(report["size_bytes"], "9007199254740993");
        assert_eq!(report["size_is_partial"], false);
        assert_eq!(report["files"][0]["size_bytes"], "9007199254740993");
        assert_eq!(reports.list[1].row.peer_id, "sparse");
        assert_eq!(reports.list[1].row.from_peer, "");
        for legacy in &reports.list[1..] {
            let legacy = serde_json::to_value(legacy).unwrap();
            assert!(legacy["direction"].is_null());
            assert!(legacy["file_count"].is_null());
            assert!(legacy["size_bytes"].is_null());
        }
        let export = file_export(&db, &FileSearch::default(), ExportSelection::default())
            .await
            .unwrap();
        assert!(export.contains("\"unknown\",\"\",\"\",\"unknown\""));
        assert!(export.contains("\"sent\",\"1\",\"9007199254740993\",\"complete\""));
        let filtered = file_list_with_details(
            &db,
            FileSearch {
                path: Some("/home".to_owned()),
                direction: Some(FileDirection::Sent),
                ..FileSearch::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.list[0].row.peer_id, "host");

        let pro = file_list(
            &db,
            ScriptSearch {
                target: Some("host".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let raw = serde_json::to_value(&pro.list[0]).unwrap();
        assert_eq!(raw["type"], 0);
        assert!(raw["info"].is_string());
        assert!(raw.get("conn_id").is_none());
        assert!(raw.get("direction").is_none());
    }
}

// ---- AuditFile ----

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDirection {
    Sent,
    Received,
}

#[derive(Debug, Default, Deserialize)]
pub struct FileSearch {
    page: Option<u64>,
    page_size: Option<u64>,
    peer_id: Option<String>,
    from_peer: Option<String>,
    #[serde(default)]
    exact_peer_id: bool,
    #[serde(default)]
    exact_from_peer: bool,
    path: Option<String>,
    direction: Option<FileDirection>,
    #[serde(skip)]
    pub(crate) window: TimeWindow,
}

impl FileSearch {
    fn query(&self, backend: DbBackend) -> Select<audit_file::Entity> {
        use audit_file::Column as C;
        let mut query = audit_file::Entity::find()
            .filter(self.window.condition(C::CreatedAt))
            .filter(device_filters(
                backend,
                [
                    (C::PeerId, &self.peer_id, self.exact_peer_id),
                    (C::FromPeer, &self.from_peer, self.exact_from_peer),
                ],
            ));
        if let Some(path) = self.path.as_deref().filter(|path| !path.is_empty()) {
            query = query.filter(audit_file::Column::Path.contains(path));
        }
        match self.direction {
            Some(FileDirection::Sent) => query.filter(audit_file::Column::ReportedType.eq(0)),
            Some(FileDirection::Received) => query.filter(
                Condition::any()
                    .add(audit_file::Column::ReportedType.eq(1))
                    .add(
                        Condition::all()
                            .add(audit_file::Column::ReportedType.is_null())
                            .add(audit_file::Column::Type.eq(1)),
                    ),
            ),
            None => query,
        }
    }
}

#[derive(Serialize)]
pub struct FileAuditRow {
    #[serde(flatten)]
    row: audit_file::Model,
    direction: Option<FileDirection>,
    conn_id: Option<i32>,
    file_count: Option<u64>,
    size_bytes: Option<String>,
    size_is_partial: bool,
    files_truncated: bool,
    files: Vec<FileAuditEntry>,
}

#[derive(Serialize)]
struct FileAuditEntry {
    name: String,
    size_bytes: Option<String>,
}

impl FileAuditRow {
    pub(crate) fn peer_ids(&self) -> [&str; 2] {
        [&self.row.peer_id, &self.row.from_peer]
    }

    fn from_row(row: audit_file::Model) -> Self {
        let info = serde_json::from_str::<JsonValue>(&row.info).unwrap_or(JsonValue::Null);
        let file_count = if row.num > 0 {
            u64::try_from(row.num).ok()
        } else {
            unsigned_json_number(&info["num"])
        };
        let direction = match (row.reported_type, row.r#type) {
            (Some(0), _) => Some(FileDirection::Sent),
            (Some(1), _) | (None, 1) => Some(FileDirection::Received),
            // Older rows use zero both for sent files and a missing type.
            _ => None,
        };
        let entries = info["files"].as_array();
        const PREVIEW_LIMIT: usize = 10;
        let files_truncated = entries.is_some_and(|entries| entries.len() > PREVIEW_LIMIT);
        let mut files = Vec::new();
        let mut sizes = 0u64;
        let mut count_with_size = 0;
        let mut size_overflow = false;
        if let Some(entries) = entries {
            for (index, entry) in entries.iter().enumerate() {
                let Some(name) = entry.get(0).and_then(JsonValue::as_str) else {
                    continue;
                };
                let size_bytes = entry.get(1).and_then(unsigned_json_number);
                if let Some(size) = size_bytes {
                    if let Some(sum) = sizes.checked_add(size) {
                        sizes = sum;
                    } else {
                        size_overflow = true;
                    }
                    count_with_size += 1;
                }
                if index < PREVIEW_LIMIT {
                    files.push(FileAuditEntry {
                        name: name.to_owned(),
                        size_bytes: size_bytes.map(|size| size.to_string()),
                    });
                }
            }
        }
        let size_is_partial = size_overflow
            || file_count != Some(count_with_size)
            || entries.is_none_or(|raw| raw.len() as u64 != count_with_size);
        let size_bytes = (!size_overflow
            && (count_with_size > 0 || (!size_is_partial && file_count == Some(0))))
        .then(|| sizes.to_string());
        Self {
            conn_id: row.conn_id,
            row,
            direction,
            file_count,
            size_bytes,
            size_is_partial,
            files_truncated,
            files,
        }
    }
}

fn unsigned_json_number(value: &JsonValue) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub(crate) async fn file_list(
    db: &DatabaseConnection,
    search: ScriptSearch,
) -> Result<::entity::ListResult<audit_file::Model>, DbErr> {
    use audit_file::Column as C;
    search
        .list(
            db,
            audit_file::Entity::find(),
            C::PeerId,
            C::CreatedAt,
            C::Id,
        )
        .await
}

pub async fn file_list_with_details(
    db: &DatabaseConnection,
    search: FileSearch,
) -> Result<::entity::ListResult<FileAuditRow>, DbErr> {
    let rows = find_file_reports(db, search).await?;
    let list = rows.list.into_iter().map(FileAuditRow::from_row).collect();
    Ok(::entity::ListResult::new(
        list,
        rows.page,
        rows.page_size,
        rows.total,
    ))
}

async fn find_file_reports(
    db: &DatabaseConnection,
    search: FileSearch,
) -> Result<::entity::ListResult<audit_file::Model>, DbErr> {
    let (page, page_size) = paginate(
        search.page.unwrap_or_default(),
        search.page_size.unwrap_or_default(),
    );
    let q = search.query(db.get_database_backend());
    let total = q.clone().count(db).await? as i64;
    let list = q
        .order_by_desc(audit_file::Column::Id)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    Ok(::entity::ListResult::new(
        list,
        page as i64,
        page_size as i64,
        total,
    ))
}

const EXPORT_MAX_ROWS: u64 = 1_000;
const EXPORT_MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct ExportSelection(Vec<i64>);

impl ExportSelection {
    pub(crate) fn parse(ids: Option<&str>) -> Option<Self> {
        let Some(ids) = ids else {
            return Some(Self::default());
        };
        let mut values = Vec::new();
        for raw in ids.split(',') {
            if values.len() == 100 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let id = raw.parse::<i64>().ok()?;
            if id < 1 || values.contains(&id) {
                return None;
            }
            values.push(id);
        }
        Some(Self(values))
    }

    pub(crate) fn is_selected(&self) -> bool {
        !self.0.is_empty()
    }

    fn restrict<E: EntityTrait>(&self, query: Select<E>, id: E::Column) -> Select<E> {
        if self.is_selected() {
            query.filter(id.is_in(self.0.iter().copied()))
        } else {
            query
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ExportError {
    #[error(transparent)]
    Database(#[from] DbErr),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("audit export exceeds its size limit")]
    Limit,
    #[error(
        "Some selected audit records are no longer available. Refresh the list and try again."
    )]
    SelectionChanged,
}

struct CsvDocument(String);

impl CsvDocument {
    fn write_row<'a>(
        &mut self,
        fields: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), ExportError> {
        for (index, value) in fields.into_iter().enumerate() {
            let significant = value.trim_start_matches(|c: char| {
                c.is_whitespace() || c.is_control() || c == '\u{feff}'
            });
            let protect = value.starts_with(['\t', '\r', '\n'])
                || significant.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']);
            let quoted_length =
                value.len() + value.as_bytes().iter().filter(|&&b| b == b'"').count();
            if self.0.len() + quoted_length + usize::from(protect) + 5 > EXPORT_MAX_BYTES {
                return Err(ExportError::Limit);
            }
            if index != 0 {
                self.0.push(',');
            }
            self.0.push('"');
            if protect {
                self.0.push('\'');
            }
            for part in value.split_inclusive('"') {
                self.0.push_str(part);
                if part.ends_with('"') {
                    self.0.push('"');
                }
            }
            self.0.push('"');
        }
        self.0.push_str("\r\n");
        Ok(())
    }
}

async fn export_csv<T>(
    rows: impl Stream<Item = Result<T, DbErr>>,
    selected: ExportSelection,
    header: &[&str],
    write: impl Fn(&mut CsvDocument, T) -> Result<(), ExportError>,
) -> Result<String, ExportError> {
    futures_util::pin_mut!(rows);
    let mut csv = CsvDocument(String::from("\u{feff}"));
    csv.write_row(header.iter().copied())?;
    let mut count = 0;
    while let Some(row) = rows.next().await {
        let row = row?;
        if count == EXPORT_MAX_ROWS {
            return Err(ExportError::Limit);
        }
        write(&mut csv, row)?;
        count += 1;
    }
    if selected.is_selected() && count != selected.0.len() as u64 {
        return Err(ExportError::SelectionChanged);
    }
    Ok(csv.0)
}

fn csv_time(value: Option<NaiveDateTime>) -> String {
    value
        .map(|time| {
            time.and_utc()
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        })
        .unwrap_or_default()
}

fn csv_local_time(value: Option<NaiveDateTime>, zone: Tz) -> String {
    value
        .map(|time| {
            time.and_utc()
                .with_timezone(&zone)
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
        })
        .unwrap_or_default()
}

pub(crate) async fn alarm_export(
    db: &DatabaseConnection,
    query: Select<audit_alarm::Entity>,
    selected: ExportSelection,
) -> Result<String, ExportError> {
    let zone = audit_timezone();
    let query = selected.restrict(query, audit_alarm::Column::RowId);
    let rows = query.limit(EXPORT_MAX_ROWS + 1).stream(db).await?;
    export_csv(
        rows,
        selected,
        &[
            "id",
            "device_id",
            "typ",
            "info",
            "conn_id",
            "created_at_utc",
            "created_at_local",
        ],
        |csv, row| {
            csv.write_row([
                row.row_id.to_string().as_str(),
                &row.id,
                &row.typ.to_string(),
                &row.info,
                &row.conn_id.map(|id| id.to_string()).unwrap_or_default(),
                &csv_time(row.created_at),
                &csv_local_time(row.created_at, zone),
            ])
        },
    )
    .await
}

pub(crate) async fn console_export(
    db: &DatabaseConnection,
    query: Select<console_audit::Entity>,
    selected: ExportSelection,
) -> Result<String, ExportError> {
    let zone = audit_timezone();
    let query = selected.restrict(query, console_audit::Column::Id);
    let rows = query.limit(EXPORT_MAX_ROWS + 1).stream(db).await?;
    export_csv(
        rows,
        selected,
        &[
            "id",
            "action",
            "result",
            "actor_id",
            "subject_id",
            "created_at_utc",
            "created_at_local",
        ],
        |csv, row| {
            csv.write_row([
                row.id.to_string().as_str(),
                &row.action,
                &row.result,
                &row.actor_id.to_string(),
                &row.subject_id.map(|id| id.to_string()).unwrap_or_default(),
                &csv_time(Some(row.created_at)),
                &csv_local_time(Some(row.created_at), zone),
            ])
        },
    )
    .await
}

pub(crate) async fn login_export(
    db: &DatabaseConnection,
    query: Select<login_log::Entity>,
    selected: ExportSelection,
) -> Result<String, ExportError> {
    let zone = audit_timezone();
    let query = selected.restrict(query, login_log::Column::Id);
    let rows = query.limit(EXPORT_MAX_ROWS + 1).stream(db).await?;
    export_csv(
        rows,
        selected,
        &[
            "id",
            "user_id",
            "client",
            "type",
            "device_id",
            "platform",
            "ip",
            "created_at_utc",
            "created_at_local",
        ],
        |csv, row| {
            csv.write_row([
                row.id.to_string().as_str(),
                &row.user_id.to_string(),
                &row.client,
                &row.r#type,
                &row.device_id,
                &row.platform,
                &row.ip,
                &csv_time(row.created_at),
                &csv_local_time(row.created_at, zone),
            ])
        },
    )
    .await
}

pub(crate) async fn conn_export(
    db: &DatabaseConnection,
    query: Select<audit_conn::Entity>,
    selected: ExportSelection,
) -> Result<String, ExportError> {
    let zone = audit_timezone();
    let query = selected.restrict(query, audit_conn::Column::Id);
    let rows = conn_reports(query)
        .order_by_desc(audit_conn::Column::Id)
        .limit(EXPORT_MAX_ROWS + 1)
        .into_model::<ConnReport>()
        .stream(db)
        .await?;
    export_csv(
        rows,
        selected,
        &[
            "id",
            "peer_id",
            "from_peer",
            "from_name",
            "ip",
            "created_at_utc",
            "closed_at_utc",
            "duration_seconds",
            "end_status",
            "note",
            "action",
            "conn_id",
            "session_id",
            "type",
            "uuid",
            "updated_at_utc",
            "created_at_local",
            "closed_at_local",
            "updated_at_local",
        ],
        |csv, report| {
            let report = ConnAuditRow::from(report);
            let row = report.row;
            csv.write_row([
                row.id.to_string().as_str(),
                &row.peer_id,
                &row.from_peer,
                &row.from_name,
                &row.ip,
                &csv_time(row.created_at),
                &csv_time(report.closed_at),
                &report
                    .duration_seconds
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                report.end_status,
                &row.note,
                &row.action,
                &row.conn_id.to_string(),
                &row.session_id,
                &row.r#type.to_string(),
                &row.uuid,
                &csv_time(row.updated_at),
                &csv_local_time(row.created_at, zone),
                &csv_local_time(report.closed_at, zone),
                &csv_local_time(row.updated_at, zone),
            ])
        },
    )
    .await
}

pub(crate) async fn file_export(
    db: &DatabaseConnection,
    search: &FileSearch,
    selected: ExportSelection,
) -> Result<String, ExportError> {
    let zone = audit_timezone();
    let rows = selected
        .restrict(
            search.query(db.get_database_backend()),
            audit_file::Column::Id,
        )
        .order_by_desc(audit_file::Column::Id)
        .limit(EXPORT_MAX_ROWS + 1)
        .stream(db)
        .await?;
    export_csv(
        rows,
        selected,
        &[
            "id",
            "peer_id",
            "from_peer",
            "from_name",
            "ip",
            "created_at_utc",
            "path",
            "is_file",
            "direction",
            "file_count",
            "size_bytes",
            "size_status",
            "reported_files",
            "conn_id",
            "uuid",
            "updated_at_utc",
            "created_at_local",
            "updated_at_local",
            "files_truncated",
        ],
        |csv, row| {
            let report = FileAuditRow::from_row(row);
            let row = report.row;
            let direction = match report.direction {
                Some(FileDirection::Sent) => "sent",
                Some(FileDirection::Received) => "received",
                None => "unknown",
            };
            let size_status = match &report.size_bytes {
                None => "unknown",
                Some(_) if report.size_is_partial => "partial",
                Some(_) => "complete",
            };
            csv.write_row([
                row.id.to_string().as_str(),
                &row.peer_id,
                &row.from_peer,
                &row.from_name,
                &row.ip,
                &csv_time(row.created_at),
                &row.path,
                &row.is_file.to_string(),
                direction,
                &report.file_count.map(|v| v.to_string()).unwrap_or_default(),
                report.size_bytes.as_deref().unwrap_or_default(),
                size_status,
                &serde_json::to_string(&report.files)?,
                &report.conn_id.map(|v| v.to_string()).unwrap_or_default(),
                &row.uuid,
                &csv_time(row.updated_at),
                &csv_local_time(row.created_at, zone),
                &csv_local_time(row.updated_at, zone),
                &report.files_truncated.to_string(),
            ])
        },
    )
    .await
}

pub async fn record_file_event(db: &impl ConnectionTrait, body: &JsonValue) -> Result<(), DbErr> {
    let event = FileEvent::from_json(body);
    let now = crate::services::now();
    let am = audit_file::ActiveModel {
        from_peer: Set(event.from_peer),
        info: Set(event.info),
        is_file: Set(event.is_file),
        path: Set(event.path),
        peer_id: Set(event.peer_id),
        r#type: Set(event.r#type),
        reported_type: Set(event.reported_type),
        conn_id: Set(event.conn_id),
        uuid: Set(event.uuid),
        ip: Set(event.ip),
        num: Set(event.num),
        from_name: Set(event.from_name),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    am.insert(db).await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileEvent {
    peer_id: String,
    from_peer: String,
    info: String,
    is_file: bool,
    path: String,
    r#type: i32,
    reported_type: Option<i32>,
    conn_id: Option<i32>,
    uuid: String,
    ip: String,
    num: i32,
    from_name: String,
}

impl FileEvent {
    fn from_json(body: &JsonValue) -> Self {
        let info = match &body["info"] {
            info @ JsonValue::Object(_) => info.to_string(),
            info => value_to_string(info),
        };
        let info_json = serde_json::from_str::<JsonValue>(&info).unwrap_or(JsonValue::Null);
        let body_num = i32_field(body, "num");
        let info_num = i32_field(&info_json, "num");
        let report_id = string_field(body, "id");
        let peer_id = string_field(body, "peer_id");
        let from_peer = string_field(body, "from_peer");
        // Stock RustDesk supplies a reporting ID in `id` and a remote ID in `peer_id`.
        // Older callers can supply the reporting ID as `peer_id` and the remote as `from_peer`.
        let (peer_id, from_peer) = if report_id.is_empty() {
            (peer_id, from_peer)
        } else if from_peer.is_empty() {
            (report_id, peer_id)
        } else {
            (report_id, from_peer)
        };
        let optional_i32 = |field: &JsonValue| {
            field
                .as_i64()
                .or_else(|| field.as_str()?.parse().ok())
                .and_then(|value| i32::try_from(value).ok())
        };
        let reported_type = optional_i32(&body["type"]);

        Self {
            peer_id,
            from_peer,
            info,
            is_file: bool_field(body, "is_file"),
            path: string_field(body, "path"),
            r#type: reported_type.unwrap_or_default(),
            reported_type,
            conn_id: optional_i32(&body["conn_id"]),
            uuid: string_field(body, "uuid"),
            ip: first_non_empty(&[string_field(body, "ip"), string_field(&info_json, "ip")]),
            num: if body_num != 0 { body_num } else { info_num },
            from_name: first_non_empty(&[
                string_field(body, "from_name"),
                string_field(&info_json, "name"),
            ]),
        }
    }
}

pub async fn file_info_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> Result<Option<audit_file::Model>, DbErr> {
    audit_file::Entity::find_by_id(id).one(db).await
}

pub async fn delete_file(db: &DatabaseConnection, id: i32) -> Result<(), DbErr> {
    audit_file::Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

pub async fn batch_delete_file(db: &DatabaseConnection, ids: &[i32]) -> Result<(), DbErr> {
    delete_log_rows::<audit_file::Entity>(db, audit_file::Column::Id, ids).await
}
