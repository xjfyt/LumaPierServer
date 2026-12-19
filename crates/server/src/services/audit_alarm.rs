use sea_orm::{
    sea_query::LikeExpr, ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DbErr,
    EntityTrait, FromQueryResult, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Select,
    Set,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use ::entity::audit_alarm;

use crate::services::{
    audit::{ScriptSearch, TimeWindow},
    now, paginate,
};

#[derive(Default, Deserialize)]
#[serde(default)]
struct AlarmEvent {
    id: String,
    uuid: String,
    typ: i32,
    info: String,
    conn_id: Option<i64>,
    nonce: Option<String>,
    conn_audit_ref: Option<String>,
}

pub async fn record_event<C: ConnectionTrait>(db: &C, body: &Value) -> Result<(), DbErr> {
    let event = AlarmEvent::deserialize(body)
        .map_err(|error| DbErr::Custom(format!("Invalid alarm audit: {error}")))?;
    audit_alarm::ActiveModel {
        id: Set(event.id),
        uuid: Set(event.uuid),
        typ: Set(event.typ),
        info: Set(event.info),
        conn_id: Set(event.conn_id),
        nonce: Set(event.nonce),
        conn_audit_ref: Set(event.conn_audit_ref),
        created_at: Set(now()),
        ..Default::default()
    }
    .insert(db)
    .await?;
    Ok(())
}

pub(crate) async fn list(
    db: &DatabaseConnection,
    search: ScriptSearch,
) -> Result<::entity::ListResult<audit_alarm::Model>, DbErr> {
    use audit_alarm::Column as C;
    search
        .list(
            db,
            audit_alarm::Entity::find(),
            C::Id,
            C::CreatedAt,
            C::RowId,
        )
        .await
}

#[derive(Default, Deserialize)]
pub(crate) struct Search {
    page: Option<u64>,
    page_size: Option<u64>,
    device: Option<String>,
    #[serde(default)]
    exact_device: bool,
    typ: Option<i32>,
    info: Option<String>,
    conn_id: Option<i64>,
}

#[derive(FromQueryResult, Serialize)]
pub(crate) struct Row {
    row_id: i32,
    id: String,
    typ: i32,
    info: String,
    conn_id: Option<i64>,
    #[serde(serialize_with = "entity::datetime::serialize_opt")]
    created_at: Option<chrono::NaiveDateTime>,
}

impl Search {
    pub(crate) fn query(
        &self,
        db: &DatabaseConnection,
        window: TimeWindow,
    ) -> Select<audit_alarm::Entity> {
        use audit_alarm::Column as C;
        let mut query = audit_alarm::Entity::find().filter(window.condition(C::CreatedAt));
        if let Some(typ) = self.typ {
            query = query.filter(C::Typ.eq(typ));
        }
        if let Some(conn_id) = self.conn_id {
            query = query.filter(C::ConnId.eq(conn_id));
        }
        for (field, value, exact) in [
            (C::Id, &self.device, self.exact_device),
            (C::Info, &self.info, false),
        ] {
            if exact {
                if let Some(id) = value.as_deref().filter(|id| !id.is_empty()) {
                    query = query.filter(super::exact_device_id_eq(
                        db.get_database_backend(),
                        field,
                        id,
                    ));
                }
                continue;
            }
            if let Some(text) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let literal = text
                    .replace('!', "!!")
                    .replace('%', "!%")
                    .replace('_', "!_");
                query = query.filter(field.like(LikeExpr::new(format!("%{literal}%")).escape('!')));
            }
        }
        query.order_by_desc(C::CreatedAt).order_by_desc(C::RowId)
    }

    pub(crate) async fn results(
        self,
        db: &DatabaseConnection,
        window: TimeWindow,
    ) -> Result<entity::ListResult<Row>, DbErr> {
        use audit_alarm::Column as C;
        let (page, size) = paginate(
            self.page.unwrap_or_default(),
            self.page_size.unwrap_or_default(),
        );
        let query = self.query(db, window);
        let total = query.clone().count(db).await?;
        let rows = query
            .select_only()
            .columns([C::RowId, C::Id, C::Typ, C::Info, C::ConnId, C::CreatedAt])
            .offset((page - 1) * size)
            .limit(size)
            .into_model::<Row>()
            .all(db)
            .await?;
        Ok(entity::ListResult::new(
            rows,
            page as i64,
            size as i64,
            total as i64,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ConnectOptions, Database, Schema};
    use serde_json::json;

    async fn setup_db() -> DatabaseConnection {
        let mut options = ConnectOptions::new("sqlite::memory:");
        options.max_connections(1);
        let db = Database::connect(options).await.unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        db.execute(backend.build(&schema.create_table_from_entity(audit_alarm::Entity)))
            .await
            .unwrap();
        db
    }

    #[tokio::test]
    async fn persists_current_client_alarm_without_changing_wire_fields() {
        let db = setup_db().await;
        let body = json!({
            "id": "123456789", "uuid": "device-uuid", "typ": 3,
            "info": "{\"message\":\"scope violation\"}", "conn_id": 42,
            "nonce": "alarm-nonce", "conn_audit_ref": "connection-ref"
        });
        record_event(&db, &body).await.unwrap();
        let result = list(&db, ScriptSearch::default()).await.unwrap();
        assert_eq!((result.total, result.page, result.page_size), (1, 1, 10));
        let saved = serde_json::to_value(&result.list[0]).unwrap();
        for (field, value) in body.as_object().unwrap() {
            assert_eq!(&saved[field], value, "{field}");
        }
        assert!(saved["created_at"].is_string());
    }

    #[tokio::test]
    async fn accepts_legacy_alarms_without_optional_fields_or_nonce_deduplication() {
        let db = setup_db().await;
        let body = json!({
            "id": "legacy-device", "uuid": "legacy-uuid", "typ": 0,
            "info": "{}", "future_field": true
        });
        record_event(&db, &body).await.unwrap();
        record_event(&db, &body).await.unwrap();
        let result = list(&db, ScriptSearch::default()).await.unwrap();
        assert_eq!(result.total, 2);
        assert_eq!(result.list[0].conn_id, None);
        assert_eq!(result.list[0].nonce, None);
        assert_eq!(result.list[0].conn_audit_ref, None);
    }

    #[tokio::test]
    async fn alarm_device_link_is_exact_for_list_and_csv_only_when_requested() {
        use crate::services::audit::{alarm_export, ExportSelection};

        let db = setup_db().await;
        for id in ["Lab1", "Lab10", "lab1"] {
            record_event(&db, &json!({"id": id, "info": "example"}))
                .await
                .unwrap();
        }
        for (exact, total) in [(false, 3), (true, 1)] {
            let search = Search {
                device: Some("Lab1".into()),
                exact_device: exact,
                info: Some("amp".into()),
                ..Default::default()
            };
            let query = search.query(&db, TimeWindow::default());
            let csv = alarm_export(&db, query, ExportSelection::default())
                .await
                .unwrap();
            let result = search.results(&db, TimeWindow::default()).await.unwrap();
            assert_eq!(result.total, total);
            assert_eq!(csv.matches("\r\n").count(), total as usize + 1);
            assert!(csv.contains("\"Lab1\""));
        }
    }

    #[tokio::test]
    async fn lists_filtered_alarms_newest_first_with_total_before_pagination() {
        let db = setup_db().await;
        for id in ["target-1", "other", "target-2", "target-3"] {
            record_event(&db, &json!({"id": id, "typ": 1, "info": "{}"}))
                .await
                .unwrap();
        }
        let filtered = |page| ScriptSearch {
            page,
            page_size: 2,
            target: Some("target".to_string()),
            ..Default::default()
        };
        let result = list(&db, filtered(2)).await.unwrap();
        assert_eq!((result.total, result.page, result.page_size), (3, 2, 2));
        assert_eq!(result.list.len(), 1);
        assert_eq!(result.list[0].id, "target-1");
        let first = list(&db, filtered(1)).await.unwrap();
        assert_eq!(first.list[0].id, "target-3");
        assert_eq!(first.list[1].id, "target-2");
    }
}
