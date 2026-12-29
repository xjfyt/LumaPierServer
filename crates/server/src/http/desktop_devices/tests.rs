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
    let phone = Uuid::new_v4();
    for (id, owner, uuid, os, client) in [
        (1, 1, first, "Windows", "client"),
        (2, 1, Uuid::new_v4(), "Windows", "client"),
        (3, 1, Uuid::new_v4(), "macOS", "client"),
        (4, 1, first, "Windows", "client"),
        (5, 2, first, "Windows", "client"),
        (6, 1, first, "Windows", "webclient"),
        (7, 1, Uuid::nil(), "Windows", "client"),
        (8, 1, first, "Android", "client"),
        (9, 1, phone, "Android", "client"),
        (10, 1, Uuid::new_v4(), "iOS", "client"),
        (11, 1, Uuid::new_v4(), "Windows", "client"),
        (12, 1, first, "Android", "client"),
        (13, 1, phone, "Windows", "client"),
        (14, 1, Uuid::new_v4(), "Android", "webclient"),
        (15, 1, Uuid::new_v4(), "Android", "client"),
    ] {
        let marker = match id {
            9..=12 | 14 => "lumapier-viewer:Mobile",
            15 => "legacy-android",
            _ => "lumapier-desktop:Office",
        };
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
async fn viewer_registration_is_separate_and_lists_only_owned_windows_targets() {
    let s = fixture().await;
    let windows = register(&s, 1).await;
    register(&s, 3).await;
    register(&s, 5).await;
    for actor in [9, 10] {
        call(&s, actor, "devices", Value::Null, 409).await;
        let local = register(&s, actor).await;
        assert_eq!(register(&s, actor).await, local);
        let result = call(&s, actor, "devices", Value::Null, 200).await;
        assert_eq!(result["local_id"], local);
        assert_eq!(result["scope"], "owned");
        assert_eq!(result["total"], 1);
        assert_eq!(result["data"][0]["id"], windows);
        assert_eq!(result["data"][0]["info"]["os"], "Windows");
        call(&s, actor, "remember", json!({}), 403).await;
        for (caller, id) in [(actor, &windows), (1, &local)] {
            call(
                &s,
                caller,
                "preference",
                json!({"id":id,"expected_version":0,"favorite":true}),
                403,
            )
            .await;
        }
    }
    let desktop = call(&s, 1, "devices", Value::Null, 200).await;
    assert_eq!(desktop["total"], 2);
    assert!(!desktop.to_string().contains("Mobile"));
    // Wrong platform marker, existing installation of the other role,
    // browser login and the original mobile identity are all ineligible.
    for id in [8, 11, 12, 13, 14, 15] {
        call(&s, id, "register", json!({}), 403).await;
    }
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

// Only synthetic login records in the isolated in-memory database.
async fn visit(s: &AppState, key: &str, method: &str, uri: &str, status: u16) -> Value {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {key}"))
        .header("Content-Type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let response = router::build(s.clone()).oneshot(req).await.unwrap();
    assert_eq!(response.status().as_u16(), status, "{method} {uri}");
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

#[tokio::test]
async fn desktop_can_revoke_mobile_login_but_viewer_cannot_manage_logins() {
    let s = fixture().await;
    register(&s, 9).await;
    let inventory = visit(&s, "fixture-1", "GET", "/api/login-devices", 200).await;
    let rows = inventory["data"].as_array().unwrap();
    let mobile = rows.iter().find(|row| row["session_id"] == 9).unwrap();
    assert_eq!(mobile["name"], "Mobile");
    assert_eq!(mobile["platform"], "Android");
    assert!(!rows
        .iter()
        .any(|row| row["session_id"] == 11 || row["session_id"] == 14));
    visit(&s, "fixture-9", "GET", "/api/login-devices", 403).await;
    visit(&s, "fixture-9", "POST", "/api/login-devices/1/revoke", 403).await;
    visit(&s, "fixture-1", "POST", "/api/login-devices/9/revoke", 200).await;
    call(&s, 9, "devices", Value::Null, 401).await;
}

#[tokio::test]
async fn remember_replaces_the_source_and_keeps_only_desktop_permissions() {
    use crate::services::user as sessions;
    let s = fixture().await;
    let grant = call(&s, 5, "remember", json!({}), 200).await;
    let token = grant["access_token"].as_str().unwrap();
    assert_eq!(grant["code"], 0);
    assert_ne!(token, "fixture-5");
    let record = user_token::Entity::find_by_id(5)
        .one(&s.db)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(record.token, token);
    assert_eq!(record.user_id, 2);
    assert!((29 * 86400..=30 * 86400).contains(&(record.expired_at - Utc::now().timestamp())));
    for value in [token, &record.token, "fixture-5"] {
        assert!(sessions::session_by_token(&s.db, value)
            .await
            .unwrap()
            .is_none());
        assert!(sessions::info_by_access_token(&s.db, value)
            .await
            .unwrap()
            .is_none());
    }
    visit(&s, "fixture-5", "GET", "/api/user/info", 401).await;
    visit(&s, &record.token, "GET", "/api/user/info", 401).await;
    visit(&s, token, "POST", "/api/currentUser", 401).await;
    visit(&s, token, "POST", "/api/desktop/remember", 401).await;
    visit(&s, token, "POST", "/api/desktop/register", 200).await;
    visit(&s, token, "GET", "/api/desktop/devices", 200).await;
    let older = Utc::now() - chrono::Duration::days(5);
    user_token::ActiveModel {
        id: Set(5),
        created_at: Set(Some(older.naive_utc())),
        expired_at: Set(Utc::now().timestamp() + 600),
        ..Default::default()
    }
    .update(&s.db)
    .await
    .unwrap();
    visit(&s, token, "GET", "/api/user/info", 200).await;
    let inventory = visit(&s, token, "GET", "/api/login-devices", 200).await;
    assert_eq!(inventory["data"][0]["session_id"], 5);
    assert!(
        inventory["data"][0]["expires_at"].as_i64().unwrap() > Utc::now().timestamp() + 29 * 86400
    );
    visit(&s, token, "POST", "/api/logout", 200).await;
    visit(&s, token, "GET", "/api/user/info", 401).await;
}

#[tokio::test]
async fn scoped_grants_honor_client_provenance_revocation_and_factor_changes() {
    let s = fixture().await;
    for id in [6, 7, 8] {
        call(&s, id, "remember", json!({}), 403).await;
    }
    user_token::ActiveModel {
        id: Set(4),
        renewable: Set(false),
        ..Default::default()
    }
    .update(&s.db)
    .await
    .unwrap();
    call(&s, 4, "remember", json!({}), 403).await;
    let a = call(&s, 1, "remember", json!({}), 200).await;
    let b = call(&s, 3, "remember", json!({}), 200).await;
    let first = a["access_token"].as_str().unwrap();
    let second = b["access_token"].as_str().unwrap();
    visit(&s, first, "POST", "/api/login-devices/3/revoke", 200).await;
    visit(&s, second, "GET", "/api/user/info", 401).await;
    user::ActiveModel {
        id: Set(1),
        tfa_enabled: Set(true),
        ..Default::default()
    }
    .update(&s.db)
    .await
    .unwrap();
    visit(&s, first, "GET", "/api/user/info", 401).await;
    user_token::ActiveModel {
        id: Set(2),
        auth_level: Set(crate::services::user::AUTH_TOTP),
        ..Default::default()
    }
    .update(&s.db)
    .await
    .unwrap();
    let c = call(&s, 2, "remember", json!({}), 200).await;
    let third = c["access_token"].as_str().unwrap();
    visit(&s, third, "GET", "/api/user/info", 200).await;
    user::ActiveModel {
        id: Set(1),
        must_change_password: Set(true),
        ..Default::default()
    }
    .update(&s.db)
    .await
    .unwrap();
    visit(&s, third, "GET", "/api/user/info", 401).await;
}
