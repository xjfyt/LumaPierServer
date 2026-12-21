use crate::{
    bootstrap::migrate_and_seed,
    http::{api::deployment_tests::test_state, router},
    state::AppState,
};
use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use chrono::Utc;
use entity::{desktop_device, login_log, user, user_token};
use sea_orm::{ActiveModelTrait, Database, EntityTrait, PaginatorTrait, Set};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn fixture() -> AppState {
    let state = test_state(Database::connect("sqlite::memory:").await.unwrap());
    let mut config = (*state.config).clone();
    config.admin.password.clear();
    migrate_and_seed(&state.db, &config, &state.i18n, "en")
        .await
        .unwrap();
    for id in [1, 2] {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("owner-{id}")),
            is_admin: Set(Some(id == 2)),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let first = Uuid::new_v4();
    for (id, owner, uuid, os, client) in [
        (1, 1, first, "Windows", "client"),
        (2, 1, Uuid::new_v4(), "Windows", "client"),
        (3, 1, Uuid::new_v4(), "macOS", "client"),
        (4, 1, first, "Windows", "client"),
        (5, 2, first, "Windows", "client"),
        (6, 1, first, "Windows", "webclient"),
        (7, 1, Uuid::nil(), "Windows", "client"),
        (8, 1, first, "Android", "client"),
    ] {
        let marker = "lumapier-desktop:Office";
        user_token::ActiveModel {
            id: Set(id),
            user_id: Set(owner),
            token: Set(format!("fixture-{id}")),
            device_id: Set(marker.into()),
            device_uuid: Set(uuid.to_string()),
            created_at: Set(Some(Utc::now().naive_utc())),
            expired_at: Set(Utc::now().timestamp() + 3600),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        login_log::ActiveModel {
            user_id: Set(owner),
            user_token_id: Set(id),
            device_id: Set(marker.into()),
            uuid: Set(uuid.to_string()),
            client: Set(client.into()),
            platform: Set(os.into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    state
}

async fn call(s: &AppState, actor: i32, path: &str, body: Value, status: u16) -> Value {
    let request = Request::builder()
        .method(if path == "devices" { "GET" } else { "POST" })
        .uri(format!("/api/desktop/{path}"))
        .header("Authorization", format!("Bearer fixture-{actor}"))
        .header("Content-Type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = router::build(s.clone()).oneshot(request).await.unwrap();
    assert_eq!(res.status().as_u16(), status, "actor {actor} {path}");
    assert_eq!(res.headers()["cache-control"], "no-store");
    let bytes = to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

async fn register(s: &AppState, actor: i32) -> String {
    let body = call(s, actor, "register", json!({}), 200).await;
    assert_eq!(body["code"], 0);
    let id = body["id"].as_str().unwrap();
    assert_eq!(id.len(), 10);
    assert!(id.bytes().all(|b| b.is_ascii_digit()));
    id.to_owned()
}

#[tokio::test]
async fn three_same_name_desktops_share_one_directory_and_keep_their_ids() {
    let s = fixture().await;
    call(&s, 1, "devices", Value::Null, 409).await;
    let (a, b, c, again) = tokio::join!(
        register(&s, 1),
        register(&s, 2),
        register(&s, 3),
        register(&s, 4)
    );
    assert_eq!(a, again);
    let ids = [a, b, c];
    for (index, local) in ids.iter().enumerate() {
        let result = call(&s, index as i32 + 1, "devices", Value::Null, 200).await;
        assert_eq!(result["local_id"], *local);
        let rows = result["data"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        for (n, id) in ids.iter().enumerate() {
            let row = rows.iter().find(|r| r["id"] == *id).unwrap();
            assert_eq!(row["info"]["device_name"], "Office");
            assert_eq!(row["info"]["os"], if n == 2 { "macOS" } else { "Windows" });
            assert_eq!(row["online"], false);
            assert_eq!(row["owner_guid"], "1");
            assert_eq!(row["owned"], true);
            assert_eq!(row["preference"]["id"], *id);
            assert_eq!(row["preference"]["version"], 0);
        }
        for private in ["fixture-", "uuid", "installation", "device_id", "token"] {
            assert!(!result.to_string().contains(private));
        }
    }
}

#[tokio::test]
async fn preferences_are_versioned_and_scoped_even_for_admin_with_matching_uuid() {
    let s = fixture().await;
    let a = register(&s, 1).await;
    let b = register(&s, 5).await;
    assert_ne!(a, b);
    let result = call(&s, 5, "devices", Value::Null, 200).await;
    assert_eq!(result["data"].as_array().unwrap().len(), 1);
    let star = json!({"id":a,"expected_version":0,"favorite":true});
    call(&s, 5, "preference", star.clone(), 403).await;
    call(&s, 1, "preference", star.clone(), 200).await;
    call(&s, 1, "preference", star, 409).await;
    let saved = call(
        &s,
        4,
        "preference",
        json!({"id":a,"expected_version":1,"alias":"工作站"}),
        200,
    )
    .await;
    assert_eq!(
        saved,
        json!({"code":0,"id":a,"version":2,"alias":"工作站","favorite":true})
    );
    user::Entity::delete_by_id(1).exec(&s.db).await.unwrap();
    assert_eq!(
        desktop_device::Entity::find().count(&s.db).await.unwrap(),
        1
    );
}

#[tokio::test]
async fn registration_requires_verified_desktop_context_and_accepts_no_id_override() {
    let s = fixture().await;
    for actor in [6, 7, 8] {
        call(&s, actor, "register", json!({}), 403).await;
    }
    call(&s, 1, "register", json!({"id":"1234567890"}), 422).await;
    register(&s, 1).await;
    user_token::Entity::delete_by_id(1)
        .exec(&s.db)
        .await
        .unwrap();
    call(&s, 1, "devices", Value::Null, 401).await;
}
