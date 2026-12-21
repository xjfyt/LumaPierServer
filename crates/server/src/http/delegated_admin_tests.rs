use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use chrono::Utc;
use entity::{
    active_connection, address_book, address_book_collection as collection,
    address_book_collection_rule as rule, address_book_trash, audit_conn, audit_file,
    console_audit, group, login_verification, system_setting, tag, user, user_token,
};
use sea_orm::{
    ActiveModelTrait, ConnectionTrait, Database, DatabaseConnection, DbBackend, EntityTrait,
    Schema, Set,
};
use serde_json::{json, Value};
use tower::ServiceExt;

use super::super::api::deployment_tests::test_state;

const SCOPES: &str = "/api/admin/delegated/scopes";
const ROLE: &str = "/api/admin/console-role/2";
const GROUP_USERS: &str = "/api/admin/delegated/groups/10/users";
const USER_STATUS: &str = "/api/admin/delegated/groups/10/users/status";
const COLLECTION: &str = "/api/admin/delegated/collections/10";
const ENTRIES: &str = "/api/admin/delegated/collections/10/entries";
const ENTRY: &str = "/api/admin/delegated/collections/10/entries/100";

async fn session(db: &DatabaseConnection, id: i32) {
    user_token::ActiveModel {
        id: Set(id),
        user_id: Set(id),
        token: Set(format!("token{id}")),
        auth_level: Set(if id == 1 {
            crate::services::user::AUTH_TOTP
        } else {
            0
        }),
        expired_at: Set(Utc::now().timestamp() + 300),
        created_at: Set(crate::services::now()),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
}

async fn share(db: &DatabaseConnection, id: i32, collection_id: i32, owner: i32) {
    rule::ActiveModel {
        id: Set(id),
        user_id: Set(owner),
        collection_id: Set(collection_id),
        rule: Set(rule::RULE_READ),
        r#type: Set(rule::RULE_TYPE_GROUP),
        to_id: Set(0),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
}

async fn setup() -> (DatabaseConnection, Router) {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    let schema = Schema::new(DbBackend::Sqlite);
    for table in [
        schema.create_table_from_entity(user::Entity),
        schema.create_table_from_entity(user_token::Entity),
        schema.create_table_from_entity(::entity::developer_key::Entity),
        schema.create_table_from_entity(entity::control_role::Entity),
        schema.create_table_from_entity(::entity::trusted_browser::Entity),
        schema.create_table_from_entity(entity::trusted_login_device::Entity),
        schema.create_table_from_entity(entity::peer::Entity),
        schema.create_table_from_entity(entity::strategy_assignment::Entity),
        schema.create_table_from_entity(entity::strategy_delivery::Entity),
        schema.create_table_from_entity(group::Entity),
        schema.create_table_from_entity(collection::Entity),
        schema.create_table_from_entity(rule::Entity),
        schema.create_table_from_entity(address_book::Entity),
        schema.create_table_from_entity(address_book_trash::Entity),
        schema.create_table_from_entity(tag::Entity),
        schema.create_table_from_entity(console_audit::Entity),
        schema.create_table_from_entity(entity::login_log::Entity),
        schema.create_table_from_entity(login_verification::Entity),
        schema.create_table_from_entity(system_setting::Entity),
        schema.create_table_from_entity(audit_conn::Entity),
        schema.create_table_from_entity(audit_file::Entity),
        schema.create_table_from_entity(entity::audit_alarm::Entity),
        schema.create_table_from_entity(active_connection::Entity),
    ] {
        db.execute(DbBackend::Sqlite.build(&table)).await.unwrap();
    }
    for id in 1..=6 {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("user{id}")),
            group_id: Set(if id == 4 { 20 } else { 10 }),
            is_admin: Set(Some(id == 1)),
            tfa_enabled: Set(id == 1),
            status: Set(user::STATUS_ENABLE),
            password: Set("never returned".into()),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        session(&db, id).await;
    }
    for id in [10, 20] {
        group::ActiveModel {
            id: Set(id),
            name: Set(format!("Group {id}")),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    for (id, owner) in [(10, 1), (20, 1), (30, 5)] {
        collection::ActiveModel {
            id: Set(id),
            user_id: Set(owner),
            name: Set(format!("Book {id}")),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    share(&db, 10, 10, 1).await;
    share(&db, 20, 20, 1).await;
    share(&db, 30, 30, 1).await; // Rule owner does not match the collection.
    for (row_id, collection_id, owner) in [(100, 10, 1), (200, 20, 1), (300, 10, 4), (400, 0, 1)] {
        address_book::ActiveModel {
            row_id: Set(row_id),
            id: Set(row_id.to_string()),
            collection_id: Set(collection_id),
            user_id: Set(owner),
            password: Set("never returned".into()),
            tags: Set(json!([])),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    let app = crate::http::router::build(test_state(db.clone()));
    (db, app)
}

#[tokio::test]
async fn audit_exports_grant_the_same_access_as_lists() {
    let (db, app) = setup().await;
    let (_, body) = request(
        &app,
        "PUT",
        "/api/admin/console-role/6",
        1,
        json!({"role":"audit_reader"}),
    )
    .await;
    assert_eq!(body["code"], 0);
    user_token::Entity::delete_by_id(6).exec(&db).await.unwrap();
    session(&db, 6).await;
    for (kind, first_column) in [
        ("audit_conn", "peer_id"),
        ("audit_file", "peer_id"),
        ("audit_alarm", "device_id"),
        ("login_log", "user_id"),
        ("console-audit", "action"),
    ] {
        for path in ["list", "export", "export?ids=1"] {
            let denied = format!("/api/admin/{kind}/{path}");
            let (_, body) = request(&app, "GET", &denied, 3, Value::Null).await;
            assert_eq!(body["code"], 401, "{denied}: {body}");
        }
        let list = format!("/api/admin/{kind}/list");
        let (_, body) = request(&app, "GET", &list, 6, Value::Null).await;
        assert_eq!(body["code"], 0, "{list}: {body}");
        for actor in [1, 6] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/admin/{kind}/export"))
                        .header("api-token", format!("token{actor}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let (parts, body) = response.into_parts();
            let csv = to_bytes(body, 1024).await.unwrap();
            assert_eq!(parts.status, StatusCode::OK);
            assert_eq!(
                parts.headers["content-type"],
                "text/csv; charset=utf-8",
                "{kind} for actor {actor}: {}",
                String::from_utf8_lossy(&csv)
            );
            assert!(parts.headers["content-disposition"]
                .to_str()
                .unwrap()
                .ends_with(".csv"));
            assert_eq!(parts.headers["cache-control"], "no-store");
            assert!(!parts.headers.contains_key("x-audit-export-scope"));
            let prefix = format!("\u{feff}\"id\",\"{first_column}\"");
            assert!(csv.starts_with(prefix.as_bytes()));
            let headers = std::str::from_utf8(&csv).unwrap().lines().next().unwrap();
            assert!(headers.contains("created_at_utc") && headers.contains("created_at_local"));
        }
    }
}

#[tokio::test]
async fn audit_lists_and_exports_share_date_ranges_and_resource_filters() {
    let (db, app) = setup().await;
    for (day, marker) in [(1, "early"), (10, "inside"), (10, "filtered"), (20, "late")] {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 1, day)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let included = marker != "filtered";
        audit_conn::ActiveModel {
            peer_id: Set(if included { "host" } else { "other" }.into()),
            note: Set(marker.into()),
            created_at: Set(Some(date)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        console_audit::ActiveModel {
            actor_id: Set(if included { 1 } else { 2 }),
            action: Set(marker.into()),
            result: Set("success".into()),
            created_at: Set(date),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        entity::login_log::ActiveModel {
            client: Set(if included {
                "client".into()
            } else {
                "webadmin".into()
            }),
            device_id: Set(marker.into()),
            created_at: Set(Some(date)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        audit_file::ActiveModel {
            peer_id: Set(if included {
                "host".into()
            } else {
                "other".into()
            }),
            path: Set(marker.into()),
            created_at: Set(Some(date)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        entity::audit_alarm::ActiveModel {
            id: Set(if included {
                "host".into()
            } else {
                "other".into()
            }),
            info: Set(marker.into()),
            typ: Set(3),
            conn_id: Set(Some(44)),
            nonce: Set(Some("private-reference".into())),
            uuid: Set("private-device".into()),
            created_at: Set(Some(date)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    for (kind, filter) in [
        ("login_log", "client=native"),
        ("console-audit", "actor_id=1"),
        ("audit_conn", "peer_id=host"),
        ("audit_file", "peer_id=host"),
        ("audit_alarm", "device=hos&typ=3&conn_id=44&info=inside"),
    ] {
        let query = format!("from=2026-01-09&to=2026-01-11&{filter}");
        let list = format!("/api/admin/{kind}/list?{query}");
        let (_, body) = request(&app, "GET", &list, 1, Value::Null).await;
        assert_eq!(body["data"]["total"], 1, "{kind}: {body}");
        if kind == "audit_alarm" {
            let row = &body["data"]["list"][0];
            assert_eq!(row["info"], "inside");
            assert!(row.get("uuid").is_none() && row.get("nonce").is_none());
        }
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/admin/{kind}/export?{query}&page=2&page_size=1"
                    ))
                    .header("api-token", "token1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        let csv = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(csv.lines().count(), 2, "{kind}: {csv}");
        assert!(
            csv.contains("\"inside\"") && !csv.contains("filtered"),
            "{kind}: {csv}"
        );
        assert!(!csv.contains("private-"));
        for ids in ["1,2", "2,3", "2,999"] {
            let stale = format!("/api/admin/{kind}/export?{query}&ids={ids}");
            let (_, body) = request(&app, "GET", &stale, 1, Value::Null).await;
            assert_eq!(body["code"], 101, "{stale}: {body}");
        }
        for op in ["list", "export"] {
            let bad = format!("/api/admin/{kind}/{op}?from=2026-02-01&to=2026-01-01");
            let (_, body) = request(&app, "GET", &bad, 1, Value::Null).await;
            assert_eq!(body["code"], 101, "{kind}: {body}");
        }
    }
}

#[tokio::test]
async fn audit_csv_can_select_a_page_when_the_day_exceeds_the_export_limit() {
    let (db, app) = setup().await;
    let now = Utc::now().naive_utc();
    console_audit::Entity::insert_many((3_000_000_000_i64..=3_000_001_000).map(|id| {
        console_audit::ActiveModel {
            id: Set(id),
            action: Set("bulk".into()),
            result: Set("success".into()),
            actor_id: Set(1),
            created_at: Set(now),
            ..Default::default()
        }
    }))
    .exec(&db)
    .await
    .unwrap();
    let base = "/api/admin/console-audit/export?action=bulk";
    let too_many = (0..=100)
        .map(|i| (3_000_000_000_i64 + i).to_string())
        .collect::<Vec<_>>()
        .join(",");
    for params in [
        "",
        "&ids=",
        "&ids=0",
        "&ids=3000000000,3000000000",
        &format!("&ids={too_many}"),
    ] {
        let (_, body) = request(&app, "GET", &format!("{base}{params}"), 1, Value::Null).await;
        assert_eq!(body["code"], 101, "{body}");
    }
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("{base}&ids=3000000000,3000001000"))
                .header("api-token", "token1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(response.headers()["x-audit-export-scope"], "selected");
    let bytes = to_bytes(response.into_body(), 2048).await.unwrap();
    let rows = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("\"3000001000\",") && rows[1].starts_with("\"3000000000\","));
}

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    actor: i32,
    input: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("api-token", format!("token{actor}"))
                .header("content-type", "application/json")
                .body(Body::from(input.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn assign(app: &Router, db: &DatabaseConnection) {
    let (_, body) = request(
        app,
        "PUT",
        ROLE,
        1,
        json!({
            "role": "scoped_administrator", "group_ids":[10,10], "collection_ids":[10],
        }),
    )
    .await;
    assert_eq!(body["code"], 0, "{body}");
    assert!(user_token::Entity::find_by_id(2)
        .one(db)
        .await
        .unwrap()
        .is_none());
    session(db, 2).await;
}

#[tokio::test]
async fn notification_history_filters_and_summarizes_without_message_bodies() {
    use entity::{webhook_delivery, webhook_subscription};
    let (db, app) = setup().await;
    let schema = Schema::new(DbBackend::Sqlite);
    for table in [
        schema.create_table_from_entity(webhook_delivery::Entity),
        schema.create_table_from_entity(webhook_subscription::Entity),
    ] {
        db.execute(DbBackend::Sqlite.build(&table)).await.unwrap();
    }
    webhook_subscription::ActiveModel {
        id: Set(2),
        name: Set("Operations".into()),
        url: Set("private-url".into()),
        secret: Set("private-secret".into()),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    for (subscription, status, attempt, error) in [
        (2, "failed", 3, "private-error"),
        (2, "success", 2, ""),
        (2, "failed", 1, "notification connection failed"),
        (
            9,
            "failed",
            1,
            "notification destination disabled, deleted or changed",
        ),
        (2, "pending", 0, ""),
        (2, "pending", 1, "notification request timed out"),
        (2, "sending", 2, "previous HTTP error"),
    ] {
        webhook_delivery::ActiveModel {
            subscription_id: Set(subscription),
            status: Set(status.into()),
            status_code: Set(if status == "sending" { 503 } else { 0 }),
            attempt: Set(attempt),
            error: Set(error.into()),
            execute_at: Set(1700000000),
            request_body: Set("private-payload".into()),
            response_body: Set("private-response".into()),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    assign(&app, &db).await;
    let path = "/api/admin/webhook/deliveries";
    let summary = format!("{path}?summary=true");
    assert_eq!(
        request(&app, "GET", &summary, 2, Value::Null).await.1["code"],
        401
    );
    let lookup = |query: &str| format!("{summary}&{query}");
    let (_, page) = request(
        &app,
        "GET",
        &lookup("subscription_id=2&status=failed&page=2&page_size=1"),
        1,
        Value::Null,
    )
    .await;
    assert_eq!(page["data"]["total"], 2, "{page}");
    let row = &page["data"]["list"][0];
    assert_eq!(row["id"], 1);
    assert_eq!(row["subscription_name"], "Operations");
    assert_eq!(row["error"], "unknown");
    let (_, all) = request(&app, "GET", &lookup("page_size=999"), 1, Value::Null).await;
    assert_eq!(all["data"]["page_size"], 100);
    let rows = &all["data"]["list"];
    assert!(!rows.to_string().contains("private-"));
    assert!(rows[0].get("request_body").is_none() && rows[0].get("response_body").is_none());
    assert!(rows[0]["next_retry_at"].is_null());
    assert_eq!(rows[0]["status_code"], 0);
    assert_eq!(rows[0]["error"], "");
    assert_eq!(rows[1]["next_retry_at"], 1700000000);
    assert_eq!(rows[1]["error"], "timeout");
    assert!(rows[2]["next_retry_at"].is_null());
    assert!(rows[3]["subscription_name"].is_null());
    assert_eq!(rows[3]["error"], "destination");
    assert_eq!(rows[4]["error"], "connection");
    assert_eq!(rows[5]["error"], "");
    let (_, legacy) = request(&app, "GET", path, 1, Value::Null).await;
    assert_eq!(legacy["data"]["list"][0]["status_code"], 503);
    assert_eq!(legacy["data"]["list"][0]["error"], "previous HTTP error");
    assert_eq!(legacy["data"]["list"][0]["request_body"], "private-payload");
    assert_eq!(
        legacy["data"]["list"][0]["response_body"],
        "private-response"
    );
    for mode in ["", "summary=true&"] {
        let query = |filter: &str| format!("{path}?{mode}{filter}");
        let (_, unfiltered) = request(
            &app,
            "GET",
            &query("status=&subscription_id=0"),
            1,
            Value::Null,
        )
        .await;
        if mode.is_empty() {
            assert_eq!(unfiltered, legacy);
        } else {
            assert_eq!(unfiltered["data"]["list"], *rows);
        }
        let (_, invalid) = request(&app, "GET", &query("status=unknown"), 1, Value::Null).await;
        assert_eq!(invalid["code"], 101);
        assert!(invalid["data"].is_null());
    }
}

#[tokio::test]
async fn deployment_history_is_admin_only_and_filters_before_pagination() {
    use entity::deployment_event;
    let (db, app) = setup().await;
    let table = Schema::new(DbBackend::Sqlite).create_table_from_entity(deployment_event::Entity);
    db.execute(DbBackend::Sqlite.build(&table)).await.unwrap();
    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 10)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    for (token, peer, action, result) in [
        (0, "", "assign", "OK"),
        (4, "Desk", "assign", "ERROR"),
        (4, "Desk", "deploy", "OK"),
        (4, "Desk-1", "deploy", "OK"),
        (6, "Desk", "deploy", "OK"),
    ] {
        deployment_event::ActiveModel {
            token_id: Set(token),
            peer_id: Set(peer.into()),
            action: Set(action.into()),
            result: Set(result.into()),
            uuid: Set("not-for-list".into()),
            ip: Set("192.0.2.1".into()),
            message: Set("private failure detail".into()),
            created_at: Set(Some(date)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    assign(&app, &db).await;
    let path = "/api/admin/deployment_event/list";
    assert_eq!(
        request(&app, "GET", path, 2, Value::Null).await.1["code"],
        401
    );
    let lookup = |filters: &str| format!("{path}?token_id=4&peer_id=Desk&{filters}");
    let (_, page) = request(&app, "GET", &lookup("page=2&page_size=1"), 1, Value::Null).await;
    assert_eq!(page["data"]["total"], 2, "{page}");
    assert_eq!(
        page["data"]["list"],
        json!([{
            "id":2, "token_id":4, "peer_id":"Desk", "action":"assign", "result":"ERROR",
            "created_at":"2026-01-10 12:00:00"
        }])
    );
    for (filter, total) in [
        ("action=deploy&result=OK&from=2026-01-09&to=2026-01-11", 1),
        ("action=deploy&result=ERROR", 0),
        ("from=2026-01-15", 0),
    ] {
        let (_, page) = request(&app, "GET", &lookup(filter), 1, Value::Null).await;
        assert_eq!(page["data"]["total"], total, "{filter}: {page}");
    }
    let legacy = format!("{path}?token_id=0");
    let (_, legacy) = request(&app, "GET", &legacy, 1, Value::Null).await;
    assert_eq!(legacy["data"]["total"], 1);
    assert_eq!(legacy["data"]["list"][0]["peer_id"], "");
    for filter in [
        "token_id=-1",
        "action=unknown",
        "result=anything",
        "from=2026-00-01",
    ] {
        let (_, invalid) = request(&app, "GET", &format!("{path}?{filter}"), 1, Value::Null).await;
        assert_eq!(invalid["code"], 101, "{invalid}");
    }
}

#[tokio::test]
async fn user_batch_move_checks_roles_original_groups_and_delegated_visibility() {
    let (db, app) = setup().await;
    assign(&app, &db).await;
    let path = "/api/admin/user/batch-group";
    let (_, result) = request(&app, "GET", "/api/admin/user/list", 1, Value::Null).await;
    let rows = &result["data"]["list"];
    assert_eq!(rows[0]["can_batch_group"], false, "{result}");
    assert_eq!(rows[1]["can_batch_group"], false);
    assert_eq!(rows[2]["can_batch_group"], true);
    let move_user = |id, previous| {
        json!({"group_id":20, "members":[
            {"id":3, "group_id":10}, {"id":id, "group_id":previous}
        ]})
    };
    let (_, denied) = request(&app, "POST", path, 2, move_user(5, 10)).await;
    assert_eq!(denied["code"], 401);
    for invalid in [
        move_user(1, 10),
        move_user(2, 10),
        move_user(3, 10),
        move_user(4, 10),
        move_user(900, 10),
        json!({"group_id":900, "members":[{"id":3,"group_id":10}]}),
        json!({"group_id":0,"members":[]}),
        json!({"group_id":0,"members":vec![json!({"id":3,"group_id":10});101]}),
    ] {
        let (_, result) = request(&app, "POST", path, 1, invalid).await;
        assert_eq!(result["code"], 101, "{result}");
    }
    let (_, before) = request(&app, "GET", GROUP_USERS, 2, Value::Null).await;
    assert_eq!(before["data"]["total"], 3, "{before}");
    let (_, saved) = request(&app, "POST", path, 1, move_user(5, 10)).await;
    assert_eq!(saved["data"]["updated"], 2, "{saved}");
    let (_, after) = request(&app, "GET", GROUP_USERS, 2, Value::Null).await;
    assert_eq!(after["data"]["total"], 1);
    assert_eq!(after["data"]["list"][0]["id"], 6);
    let (_, history) = request(
        &app,
        "GET",
        "/api/admin/console-audit/list?action=roles.user_group",
        1,
        Value::Null,
    )
    .await;
    assert_eq!(history["data"]["list"][0]["result"], "success");
    assert_eq!(history["data"]["list"][1]["result"], "failed");
}

#[tokio::test]
async fn device_batch_move_preserves_owners_and_rejects_stale_selections() {
    use entity::{device_group, peer};
    let (db, app) = setup().await;
    let schema = Schema::new(DbBackend::Sqlite);
    db.execute(DbBackend::Sqlite.build(&schema.create_table_from_entity(device_group::Entity)))
        .await
        .unwrap();
    device_group::ActiveModel {
        id: Set(8),
        name: Set("Lab".into()),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    for (id, group_id) in [(1, 8), (2, 0)] {
        peer::ActiveModel {
            row_id: Set(id),
            id: Set(format!("device-{id}")),
            group_id: Set(group_id),
            user_id: Set(5),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    let path = "/api/admin/peer/batch-group";
    let change = |group, old| {
        json!({"group_id":group,"members":[
            {"id":1,"group_id":8},{"id":2,"group_id":old}
        ]})
    };
    let (_, denied) = request(&app, "POST", path, 2, change(8, 0)).await;
    assert_eq!(denied["code"], 401);
    for invalid in [change(0, 8), change(99, 0)] {
        let (_, result) = request(&app, "POST", path, 1, invalid).await;
        assert_eq!(result["code"], 101);
    }
    let (_, moved) = request(&app, "POST", path, 1, change(8, 0)).await;
    assert_eq!(moved["data"]["updated"], 1, "{moved}");
    let (_, released) = request(&app, "POST", path, 1, change(0, 8)).await;
    assert_eq!(released["data"]["updated"], 2, "{released}");
    let devices = peer::Entity::find().all(&db).await.unwrap();
    assert_eq!(devices.len(), 2);
    assert!(devices.iter().all(|p| p.group_id == 0 && p.user_id == 5));
}

#[tokio::test]
async fn personal_console_keeps_device_navigation_without_legacy_book_routes() {
    let (_, app) = setup().await;
    let (_, body) = request(&app, "GET", "/api/admin/user/current", 3, Value::Null).await;
    let data = &body["data"];
    assert_eq!(data["guid"], "3");
    let routes = data["route_names"].as_array().unwrap();
    assert!(routes.iter().any(|r| r == "MyPeer"));
    for retired in ["MyTagList", "MyAddressBookList", "MyAddressBookCollection"] {
        assert!(!routes.iter().any(|r| r == retired));
    }
}

#[tokio::test]
async fn delegated_routes_filter_lists_and_check_every_target_before_status_updates() {
    let (db, app) = setup().await;
    let (_, body) = request(&app, "GET", SCOPES, 3, Value::Null).await;
    assert_eq!(body["code"], 401);
    assign(&app, &db).await;
    let (_, body) = request(
        &app,
        "PUT",
        "/api/admin/console-role/6",
        1,
        json!({"role":"audit_reader"}),
    )
    .await;
    assert_eq!(body["code"], 0);
    let (_, body) = request(&app, "GET", "/api/admin/user/current", 2, Value::Null).await;
    assert_eq!(body["data"]["guid"], "2");
    assert_eq!(body["data"]["route_names"], json!(["ScopedAdministrator"]));
    let (_, body) = request(&app, "GET", SCOPES, 2, Value::Null).await;
    assert_eq!(body["data"]["groups"].as_array().unwrap().len(), 1);
    assert_eq!(body["data"]["groups"][0]["id"], 10);
    assert_eq!(body["data"]["collections"].as_array().unwrap().len(), 1);
    assert_eq!(body["data"]["collections"][0]["id"], 10);

    let (_, body) = request(&app, "GET", GROUP_USERS, 2, Value::Null).await;
    assert_eq!(body["code"], 0, "{body}");
    assert_eq!(body["data"]["total"], 2);
    assert_eq!(body["data"]["list"][0]["id"], 3);
    assert_eq!(body["data"]["list"][1]["id"], 5);
    assert!(body["data"]["list"][0].get("password").is_none());
    for path in [
        "/api/admin/delegated/groups/20/users",
        "/api/admin/delegation-collections",
        "/api/admin/user/list",
        "/api/admin/console-audit/list",
    ] {
        let (_, body) = request(&app, "GET", path, 2, Value::Null).await;
        assert_eq!(body["code"], 401, "{path}: {body}");
    }
    for path in [
        ROLE,
        "/api/admin/user/changePwd",
        "/api/admin/user/tfa/reset",
    ] {
        let method = if path == ROLE { "PUT" } else { "POST" };
        let (_, body) = request(&app, method, path, 2, json!({})).await;
        assert_eq!(body["code"], 401, "{path}: {body}");
    }

    for forbidden in [1, 2, 4, 6, 999] {
        let (_, body) = request(
            &app,
            "PUT",
            USER_STATUS,
            2,
            json!({"user_ids":[3,forbidden],"enabled":false}),
        )
        .await;
        assert_eq!(body["code"], 401, "{body}");
        assert_eq!(
            user::Entity::find_by_id(3)
                .one(&db)
                .await
                .unwrap()
                .unwrap()
                .status,
            1
        );
        assert!(user_token::Entity::find_by_id(3)
            .one(&db)
            .await
            .unwrap()
            .is_some());
    }
    let (_, body) = request(
        &app,
        "PUT",
        USER_STATUS,
        2,
        json!({"user_ids":[3,5],"enabled":false}),
    )
    .await;
    assert_eq!(body["code"], 0, "{body}");
    for id in [3, 5] {
        assert_eq!(
            user::Entity::find_by_id(id)
                .one(&db)
                .await
                .unwrap()
                .unwrap()
                .status,
            2
        );
        assert!(user_token::Entity::find_by_id(id)
            .one(&db)
            .await
            .unwrap()
            .is_none());
    }
    let (_, body) = request(
        &app,
        "PUT",
        USER_STATUS,
        2,
        json!({"user_ids":[3,5],"enabled":true}),
    )
    .await;
    assert_eq!(body["code"], 0, "{body}");
}

#[tokio::test]
async fn scoped_collection_edits_exclude_private_and_cross_collection_references() {
    let (db, app) = setup().await;
    let (_, body) = request(
        &app,
        "GET",
        "/api/admin/delegation-collections",
        1,
        Value::Null,
    )
    .await;
    assert_eq!(body["data"]["total"], 2);
    let (_, body) = request(
        &app,
        "PUT",
        ROLE,
        1,
        json!({
            "role":"scoped_administrator","group_ids":[],"collection_ids":[30],
        }),
    )
    .await;
    assert_ne!(body["code"], 0);
    assign(&app, &db).await;
    let (_, body) = request(&app, "GET", ENTRIES, 2, Value::Null).await;
    assert_eq!(body["data"]["total"], 1);
    assert_eq!(body["data"]["list"][0]["row_id"], 100);
    assert!(body["data"]["list"][0].get("password").is_none());

    for path in [
        "/api/admin/delegated/collections/20/entries/200",
        "/api/admin/delegated/collections/10/entries/200",
        "/api/admin/delegated/collections/10/entries/300",
        "/api/admin/delegated/collections/10/entries/400",
    ] {
        let (_, body) = request(&app, "PUT", path, 2, json!({"alias":"attempted","note":""})).await;
        assert_eq!(body["code"], 401, "{path}: {body}");
    }
    let (status, _) = request(
        &app,
        "PUT",
        COLLECTION,
        2,
        json!({"name":"New","note":"","user_id":2}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, body) = request(
        &app,
        "POST",
        "/api/admin/address_book_collection_rule/create",
        2,
        json!({}),
    )
    .await;
    assert_eq!(body["code"], 401);
    let (_, body) = request(
        &app,
        "PUT",
        COLLECTION,
        2,
        json!({"name":"New book","note":"shared"}),
    )
    .await;
    assert_eq!(body["code"], 0, "{body}");
    let (_, body) = request(
        &app,
        "PUT",
        ENTRY,
        2,
        json!({"alias":"New alias","note":"scoped"}),
    )
    .await;
    assert_eq!(body["code"], 0, "{body}");
    let entry = address_book::Entity::find_by_id(100)
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(entry.alias, "New alias");
    assert_eq!(entry.password, "never returned");
}

#[tokio::test]
async fn removing_roles_and_retiring_resources_invalidates_stale_grants() {
    use crate::services;

    let (db, app) = setup().await;
    assign(&app, &db).await;
    services::address_book::delete_rule(&db, 10).await.unwrap();
    share(&db, 10, 10, 1).await;
    let (_, body) = request(&app, "GET", ENTRIES, 2, Value::Null).await;
    assert_eq!(body["code"], 401);
    let (_, body) = request(&app, "GET", ROLE, 1, Value::Null).await;
    assert_eq!(body["data"]["collection_ids"], json!([]));

    let (_, body) = request(
        &app,
        "PUT",
        ROLE,
        1,
        json!({"role":"scoped_administrator","group_ids":[10],"collection_ids":[10]}),
    )
    .await;
    assert_eq!(body["code"], 0);
    session(&db, 2).await;
    let original = collection::Entity::find_by_id(10)
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    services::address_book::update_collection_profile(&db, &original, 3, "Transferred", None)
        .await
        .unwrap();
    let (_, body) = request(&app, "GET", ENTRIES, 2, Value::Null).await;
    assert_eq!(body["code"], 401);

    services::group::delete(&db, 10).await.unwrap();
    group::ActiveModel {
        id: Set(10),
        name: Set("Reused ID".into()),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    let (_, body) = request(&app, "GET", GROUP_USERS, 2, Value::Null).await;
    assert_eq!(body["code"], 401);
    let (_, body) = request(&app, "GET", ROLE, 1, Value::Null).await;
    assert_eq!(body["data"]["group_ids"], json!([]));

    let (_, body) = request(&app, "PUT", ROLE, 1, json!({"role":"member"})).await;
    assert_eq!(body["code"], 0);
    let (_, body) = request(&app, "GET", SCOPES, 2, Value::Null).await;
    assert_eq!(body["code"], 403);
    session(&db, 2).await;
    let (_, body) = request(&app, "GET", SCOPES, 2, Value::Null).await;
    assert_eq!(body["code"], 401);
}

#[tokio::test]
async fn persists_full_size_scoped_assignment() {
    let (db, app) = setup().await;
    let ids = (1_000_000_000..1_000_000_050).collect::<Vec<_>>();
    for &id in &ids {
        group::ActiveModel {
            id: Set(id),
            name: Set(format!("Group {id}")),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        collection::ActiveModel {
            id: Set(id),
            user_id: Set(1),
            name: Set(format!("Collection {id}")),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        share(&db, id, id, 1).await;
    }
    let assignment = json!({
        "role":"scoped_administrator", "group_ids":ids, "collection_ids":ids,
    });
    let (_, saved) = request(&app, "PUT", ROLE, 1, assignment.clone()).await;
    assert_eq!(saved["code"], 0, "{saved}");
    let (_, loaded) = request(&app, "GET", ROLE, 1, Value::Null).await;
    assert_eq!(loaded["data"], assignment);
}

#[tokio::test]
async fn deleting_sharing_recipients_only_revokes_collections_that_lose_their_last_share() {
    use crate::services;

    for (kind, recipient) in [(rule::RULE_TYPE_GROUP, 20), (rule::RULE_TYPE_PERSONAL, 4)] {
        let (db, app) = setup().await;
        rule::ActiveModel {
            id: Set(10),
            r#type: Set(kind),
            to_id: Set(recipient),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap();
        rule::ActiveModel {
            id: Set(21),
            user_id: Set(1),
            collection_id: Set(20),
            rule: Set(rule::RULE_READ),
            r#type: Set(kind),
            to_id: Set(recipient),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let (_, saved) = request(
            &app,
            "PUT",
            ROLE,
            1,
            json!({
                "role":"scoped_administrator", "group_ids":[], "collection_ids":[10,20],
            }),
        )
        .await;
        assert_eq!(saved["code"], 0, "{saved}");
        session(&db, 2).await;

        if kind == rule::RULE_TYPE_GROUP {
            services::group::delete(&db, recipient).await.unwrap();
            let member = user::Entity::find_by_id(4).one(&db).await.unwrap().unwrap();
            assert_eq!(member.group_id, 0, "deleted groups must release their users");
        } else {
            let account = user::Entity::find_by_id(recipient)
                .one(&db)
                .await
                .unwrap()
                .unwrap();
            services::user::delete(&db, &account).await.unwrap();
        }
        for id in [10, 21] {
            assert!(rule::Entity::find_by_id(id).one(&db).await.unwrap().is_none());
        }
        let (_, role) = request(&app, "GET", ROLE, 1, Value::Null).await;
        assert_eq!(role["data"]["collection_ids"], json!([20]));

        // A new share must never reactivate the old delegation grant.
        share(&db, 11, 10, 1).await;
        let (_, denied) = request(&app, "GET", ENTRIES, 2, Value::Null).await;
        assert_eq!(denied["code"], 401);
        let (_, preserved) = request(
            &app,
            "GET",
            "/api/admin/delegated/collections/20/entries",
            2,
            Value::Null,
        )
        .await;
        assert_eq!(preserved["code"], 0);
    }
}

#[tokio::test]
async fn deleting_a_collection_owner_retires_the_delegation() {
    let (db, app) = setup().await;
    share(&db, 31, 30, 5).await;
    let (_, saved) = request(
        &app,
        "PUT",
        ROLE,
        1,
        json!({
            "role":"scoped_administrator", "group_ids":[], "collection_ids":[30],
        }),
    )
    .await;
    assert_eq!(saved["code"], 0, "{saved}");
    session(&db, 2).await;

    let owner = user::Entity::find_by_id(5).one(&db).await.unwrap().unwrap();
    let controls = "/api/admin/user/control-role/5";
    let (_, saved) = request(&app, "PUT", controls, 1, json!({
        "deny_keyboard":true,"deny_clipboard":false,"deny_file":false,"deny_camera":true,
    })).await;
    assert_eq!(saved["code"], 0);
    let device = entity::peer::ActiveModel {
        id: Set("owner-device".into()),
        user_id: Set(owner.id),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    db.execute_unprepared(
        "CREATE TRIGGER fail_release BEFORE UPDATE OF user_id ON peers
         BEGIN SELECT RAISE(FAIL, 'device update failed'); END",
    )
    .await
    .unwrap();
    assert!(crate::services::user::delete(&db, &owner).await.is_err());
    assert_eq!(request(&app, "GET", controls, 1, Value::Null).await.1["data"]["deny_camera"], true);
    assert!(user::Entity::find_by_id(owner.id).one(&db).await.unwrap().is_some());
    assert!(user_token::Entity::find_by_id(owner.id).one(&db).await.unwrap().is_some());
    db.execute_unprepared("DROP TRIGGER fail_release").await.unwrap();
    crate::services::user::delete(&db, &owner).await.unwrap();
    assert!(user_token::Entity::find_by_id(owner.id).one(&db).await.unwrap().is_none());
    let released = entity::peer::Entity::find_by_id(device.row_id).one(&db).await.unwrap().unwrap();
    assert_eq!(released.user_id, 0);
    let (_, role) = request(&app, "GET", ROLE, 1, Value::Null).await;
    assert_eq!(role["data"]["collection_ids"], json!([]));

    user::ActiveModel {
        id: Set(owner.id),
        username: Set("replacement-owner".into()),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    let (_, cleared) = request(&app, "GET", controls, 1, Value::Null).await;
    assert_eq!(cleared["data"]["deny_keyboard"], false);
    assert_eq!(cleared["data"]["deny_camera"], false);
    let (_, denied) = request(
        &app,
        "GET",
        "/api/admin/delegated/collections/30/entries",
        2,
        Value::Null,
    )
    .await;
    assert_eq!(denied["code"], 401);
}
