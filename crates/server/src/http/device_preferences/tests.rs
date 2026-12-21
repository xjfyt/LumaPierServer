use crate::{
    http::{api::deployment_tests::test_state, router},
    state::AppState,
};
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
};
use entity::{
    address_book as book, address_book_collection as collection,
    address_book_collection_rule as rule, device_preference, device_preference_import as ledger,
    peer, user, user_token,
};
use sea_orm::{
    ActiveModelTrait, ConnectionTrait, Database, EntityTrait, PaginatorTrait, Schema, Set,
};
use serde_json::{json, Value};
use tower::ServiceExt;

const ENDPOINT: &str = "/api/device-preferences";
const IMPORT: &str = "/api/device-preferences/import";
const GET: &str = "/api/device-preferences?id=laptop";

async fn fixture() -> AppState {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    let schema = Schema::new(db.get_database_backend());
    for table in [
        schema.create_table_from_entity(user::Entity),
        schema.create_table_from_entity(user_token::Entity),
        schema.create_table_from_entity(entity::ldap_identity::Entity),
        schema.create_table_from_entity(entity::blocklist_rule::Entity),
        schema.create_table_from_entity(entity::system_setting::Entity),
        schema.create_table_from_entity(peer::Entity),
        schema.create_table_from_entity(device_preference::Entity),
        schema.create_table_from_entity(ledger::Entity),
        schema.create_table_from_entity(book::Entity),
        schema.create_table_from_entity(collection::Entity),
        schema.create_table_from_entity(rule::Entity),
    ] {
        db.execute(db.get_database_backend().build(&table))
            .await
            .unwrap();
    }
    for id in [1, 2] {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("test-{id}")),
            is_admin: Set(Some(id == 2)),
            tfa_enabled: Set(id == 2),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        user_token::ActiveModel {
            token: Set(format!("test-{id}")),
            user_id: Set(id),
            created_at: Set(Some(chrono::Utc::now().naive_utc())),
            auth_level: Set(if id == 2 {
                crate::services::user::AUTH_TOTP
            } else {
                0
            }),
            expired_at: Set(chrono::Utc::now().timestamp() + 3600),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    for (row, id, owner) in [
        (1, "laptop", 1),
        (2, "other", 2),
        (3, "duplicate", 1),
        (4, "duplicate", 1),
    ] {
        peer::ActiveModel {
            row_id: Set(row),
            id: Set(id.into()),
            user_id: Set(owner),
            guid: Set(format!("guid-{row}")),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    test_state(db)
}

async fn call(
    state: &AppState,
    owner: i32,
    uri: &str,
    body: Option<Value>,
    expected: u16,
) -> Value {
    let method = if body.is_some() { "POST" } else { "GET" };
    let request = Request::builder()
        .uri(uri)
        .method(method)
        .header("Authorization", format!("Bearer test-{owner}"))
        .header("Content-Type", "application/json")
        .body(
            body.map(|data| Body::from(data.to_string()))
                .unwrap_or_default(),
        )
        .unwrap();
    let res = router::build(state.clone()).oneshot(request).await.unwrap();
    assert_eq!(
        res.status(),
        StatusCode::from_u16(expected).unwrap(),
        "{uri}"
    );
    if expected == 200 {
        assert_eq!(res.headers().get("cache-control").unwrap(), "no-store");
        serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap()
    } else {
        Value::Null
    }
}

#[tokio::test]
async fn server_identity_is_required_and_admin_is_not_owner() {
    let s = fixture().await;
    call(&s, 0, GET, None, 401).await;
    call(&s, 2, GET, None, 404).await;
    call(
        &s,
        2,
        ENDPOINT,
        Some(json!({"id":"laptop","expected_version":0,"alias":"other"})),
        404,
    )
    .await;
    call(&s, 1, "/api/device-preferences?id=duplicate", None, 404).await;
    call(&s, 1, "/api/device-preferences?id=Laptop", None, 404).await;
    let first = call(&s, 1, GET, None, 200).await;
    assert_eq!(
        first,
        json!({"id":"laptop","alias":"","note":"","favorite":false,"tags":[],"version":0})
    );
    assert_eq!(
        device_preference::Entity::find()
            .count(&s.db)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn console_and_native_share_preferences_but_cannot_mix_sessions() {
    let s = fixture().await;
    let app = router::build(s.clone());
    let request = Request::builder()
        .uri(ENDPOINT)
        .method("POST")
        .header("api-token", "test-1")
        .header("Content-Type", "application/json")
        .body(Body::from(
            json!({"id":"laptop","expected_version":0,"favorite":true}).to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(call(&s, 1, GET, None, 200).await["favorite"], true);
    for builder in [
        Request::builder(),
        Request::builder().header("Authorization", "Bearer invalid-key"),
        Request::builder()
            .header("api-token", "test-1")
            .header("Authorization", "Bearer test-2"),
        Request::builder()
            .header("api-token", "test-1")
            .header("api-token", "test-1"),
    ] {
        let request = builder.uri(IMPORT).body(Body::empty()).unwrap();
        let res = app.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn partial_change_cas_and_transfer_are_isolated() {
    let s = fixture().await;
    let row = call(
        &s,
        1,
        ENDPOINT,
        Some(json!({
            "id":"laptop","expected_version":0,"alias":" A ",
            "tags":["a","b"," a "],"note":"private"
        })),
        200,
    )
    .await;
    assert_eq!(row["tags"], json!(["a", "b"]));
    assert_eq!(row["alias"], "A");
    call(
        &s,
        1,
        ENDPOINT,
        Some(json!({"id":"laptop","expected_version":0,"alias":"stale"})),
        409,
    )
    .await;
    let row = call(
        &s,
        1,
        ENDPOINT,
        Some(json!({"id":"laptop","expected_version":1,"favorite":true})),
        200,
    )
    .await;
    assert_eq!(row["version"], 2);
    assert_eq!(row["note"], "private");
    assert_eq!(row["favorite"], true);
    assert_eq!(call(&s, 1, GET, None, 200).await, row);
    s.db.execute_unprepared("UPDATE peers SET user_id=2 WHERE row_id=1")
        .await
        .unwrap();
    call(&s, 1, GET, None, 404).await;
    let new_owner = call(&s, 2, GET, None, 200).await;
    assert_eq!(new_owner["version"], 0);
    assert_eq!(new_owner["favorite"], false);
    assert_eq!(new_owner["note"], "");
    s.db.execute_unprepared("DELETE FROM peers WHERE row_id=1")
        .await
        .unwrap();
    assert_eq!(
        device_preference::Entity::find()
            .count(&s.db)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn owner_only_and_strict_field_validation() {
    let s = fixture().await;
    for body in [
        json!({"id":"laptop","expected_version":0,"alias":"bad\nname"}),
        json!({"id":"laptop","expected_version":0,"tags":[""]}),
        json!({"id":"laptop","expected_version":0,"user_id":2,"favorite":true}),
        json!({"id":"laptop","expected_version":0,"alias":"a".repeat(129)}),
        json!({"id":"laptop","expected_version":0}),
    ] {
        call(&s, 1, ENDPOINT, Some(body), 422).await;
    }
    call(&s, 1, IMPORT, Some(json!({"confirm":false})), 422).await;
    assert_eq!(
        device_preference::Entity::find()
            .count(&s.db)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn import_preview_and_apply_are_counted_idempotent_and_private() {
    let s = fixture().await;
    collection::ActiveModel {
        id: Set(1),
        user_id: Set(1),
        ..Default::default()
    }
    .insert(&s.db)
    .await
    .unwrap();
    rule::ActiveModel {
        collection_id: Set(1),
        user_id: Set(1),
        to_id: Set(2),
        rule: Set(3),
        ..Default::default()
    }
    .insert(&s.db)
    .await
    .unwrap();
    for (i, id) in [
        "laptop",
        "laptop",
        "other",
        "missing",
        "duplicate",
        "laptop",
        "laptop",
        "laptop",
        "laptop",
    ]
    .iter()
    .enumerate()
    {
        book::ActiveModel {
            id: Set((*id).to_string()),
            user_id: Set(1),
            collection_id: Set(if i == 5 { 1 } else { 0 }),
            same_server: Set(i != 6),
            force_always_relay: Set(i == 7),
            alias: Set(format!("old-{i}")),
            note: Set(if i == 0 { "keep".into() } else { String::new() }),
            tags: Set(if i == 8 { json!([1]) } else { json!(["local"]) }),
            ..Default::default()
        }
        .insert(&s.db)
        .await
        .unwrap();
    }
    let before = book::Entity::find().all(&s.db).await.unwrap();
    let preview = call(&s, 1, IMPORT, None, 200).await;
    assert_eq!(ledger::Entity::find().count(&s.db).await.unwrap(), 0);
    assert_eq!(
        preview,
        json!({"preview":true,"total":9,"excluded":3,"merged":1,"invalid":1,"unmatched":2,"ambiguous":1,"existing":0,"eligible":1,"inserted":0})
    );
    assert_eq!(
        device_preference::Entity::find()
            .count(&s.db)
            .await
            .unwrap(),
        0
    );
    let applied = call(&s, 1, IMPORT, Some(json!({"confirm":true})), 200).await;
    assert_eq!(applied["inserted"], 1);
    let audit = ledger::Entity::find().all(&s.db).await.unwrap();
    assert_eq!(audit.len(), 9);
    assert_eq!(audit.iter().filter(|entry| entry.applied).count(), 2);
    assert_eq!(
        audit
            .iter()
            .filter(|entry| entry.outcome == "ambiguous")
            .count(),
        1
    );
    assert_eq!(
        call(&s, 1, GET, None, 200).await,
        json!({"id":"laptop","version":1,"favorite":false,"alias":"old-1","note":"keep","tags":["local"]})
    );
    call(
        &s,
        1,
        ENDPOINT,
        Some(json!({"id":"laptop","expected_version":1,"alias":""})),
        200,
    )
    .await;
    let repeat = call(&s, 1, IMPORT, Some(json!({"confirm":true})), 200).await;
    assert_eq!(repeat["existing"], 1);
    assert_eq!(repeat["inserted"], 0);
    assert_eq!(ledger::Entity::find().all(&s.db).await.unwrap(), audit);
    assert_eq!(call(&s, 1, GET, None, 200).await["alias"], "");
    assert_eq!(book::Entity::find().all(&s.db).await.unwrap(), before);
    assert_eq!(
        peer::Entity::find_by_id(2)
            .one(&s.db)
            .await
            .unwrap()
            .unwrap()
            .user_id,
        2
    );
    s.db.execute_unprepared("DELETE FROM peers WHERE row_id=1")
        .await
        .unwrap();
    peer::ActiveModel {
        row_id: Set(10),
        id: Set("laptop".into()),
        user_id: Set(1),
        guid: Set("replacement".into()),
        ..Default::default()
    }
    .insert(&s.db)
    .await
    .unwrap();
    let replay = call(&s, 1, IMPORT, Some(json!({"confirm":true})), 200).await;
    assert_eq!(replay["inserted"], 0);
    assert_eq!(call(&s, 1, GET, None, 200).await["version"], 0);
}
