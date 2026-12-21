use crate::{
    http::{api::deployment_tests::test_state, router},
    state::AppState,
};
use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use chrono::Utc;
use entity::{console_audit, login_log, user, user_token};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, Database, EntityTrait, QueryFilter, Schema, Set,
};
use serde_json::{json, Value};
use tower::ServiceExt;

const PATH: &str = "/api/login-devices";

async fn fixture() -> AppState {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    let schema = Schema::new(db.get_database_backend());
    for table in [
        schema.create_table_from_entity(user::Entity),
        schema.create_table_from_entity(user_token::Entity),
        schema.create_table_from_entity(login_log::Entity),
        schema.create_table_from_entity(console_audit::Entity),
        schema.create_table_from_entity(entity::ldap_identity::Entity),
        schema.create_table_from_entity(entity::blocklist_rule::Entity),
        schema.create_table_from_entity(entity::system_setting::Entity),
    ] {
        db.execute(db.get_database_backend().build(&table))
            .await
            .unwrap();
    }
    for id in [1, 2] {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("owner-{id}")),
            is_admin: Set(Some(id == 2)),
            tfa_enabled: Set(id == 2),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
    }
    let state = test_state(db);
    for (id, uid, marker, client, ttl) in [
        (1, 1, "lumapier-desktop:本机", "client", 3600),
        (2, 1, "lumapier-desktop:工作站", "client", 3600),
        (3, 2, "lumapier-desktop:管理员", "client", 3600),
        (4, 1, "lumapier-desktop:浏览器", "webclient", 3600),
        (5, 1, "lumapier-desktop:旧会话", "client", -1),
        (6, 1, "other-app", "client", 3600),
        (7, 1, "lumapier-desktop", "client", 3600),
    ] {
        insert(&state, id, uid, marker, client, ttl).await;
    }
    state
}

async fn insert(s: &AppState, id: i32, uid: i32, marker: &str, client: &str, ttl: i64) {
    user_token::ActiveModel {
        id: Set(id),
        token: Set(format!("test-session-{id}")),
        user_id: Set(uid),
        device_id: Set(marker.to_owned()),
        device_uuid: Set("private-uuid".into()),
        created_at: Set(Some(Utc::now().naive_utc())),
        auth_level: Set(if uid == 2 {
            crate::services::user::AUTH_TOTP
        } else {
            0
        }),
        expired_at: Set(Utc::now().timestamp() + ttl),
        ..Default::default()
    }
    .insert(&s.db)
    .await
    .unwrap();
    login_log::ActiveModel {
        user_id: Set(uid),
        user_token_id: Set(id),
        device_id: Set(marker.to_owned()),
        uuid: Set("private-uuid".into()),
        ip: Set("192.0.2.1".into()),
        client: Set(client.to_owned()),
        platform: Set("Windows".into()),
        ..Default::default()
    }
    .insert(&s.db)
    .await
    .unwrap();
}

async fn call(s: &AppState, me: i32, revoke: Option<i32>, status: u16) -> Value {
    let mut req = Request::builder()
        .uri(
            revoke
                .map(|id| format!("{PATH}/{id}/revoke"))
                .unwrap_or_else(|| PATH.into()),
        )
        .method(if revoke.is_some() { "POST" } else { "GET" })
        .header("Authorization", format!("Bearer test-session-{}", me.abs()));
    if me < 0 {
        req = req.header("api-token", "other");
    }
    let res = router::build(s.clone())
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), status);
    assert_eq!(res.headers().get("cache-control").unwrap(), "no-store");
    let bytes = to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn lists_only_live_desktops_and_omits_credentials() {
    let s = fixture().await;
    let result = call(&s, 1, None, 200).await;
    assert_eq!(result["truncated"], false);
    let rows = result["data"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["current"], true);
    assert_eq!(rows[0]["name"], "本机");
    assert_eq!(rows[1]["name"], "LumaPier");
    assert_eq!(rows[2]["name"], "工作站");
    assert_eq!(rows[2]["platform"], "Windows");
    assert_eq!(rows[2]["current"], false);
    for item in rows {
        assert_eq!(item.as_object().unwrap().len(), 6);
        assert!(item["created_at"].as_i64().unwrap() < item["expires_at"].as_i64().unwrap());
    }
    for private in ["private-uuid", "192.0.2.1", "test-session-", "device_id"] {
        assert!(!result.to_string().contains(private));
    }
    assert_eq!(
        call(&s, 3, None, 200).await["data"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    call(&s, 5, None, 401).await;
    call(&s, -1, None, 401).await;
    call(&s, 4, None, 403).await;
}

#[tokio::test]
async fn logout_only_revokes_another_owned_desktop() {
    let s = fixture().await;
    call(&s, 1, Some(1), 409).await;
    for id in [3, 4, 5, 6, 999] {
        call(&s, 1, Some(id), 404).await;
    }
    call(&s, 3, Some(1), 404).await;
    call(&s, 4, Some(1), 403).await;
    call(&s, -1, Some(2), 401).await;
    assert_eq!(call(&s, 1, Some(2), 200).await, json!({"revoked":true}));
    call(&s, 1, Some(2), 404).await;
    call(&s, 2, None, 401).await;
    assert_eq!(
        call(&s, 1, None, 200).await["data"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let audit = console_audit::Entity::find()
        .filter(console_audit::Column::Result.eq("success"))
        .one(&s.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(audit.action, "login_security.revoke_desktop_session");
}

#[tokio::test]
async fn clearing_history_does_not_hide_a_live_session_or_restore_log_metadata() {
    let s = fixture().await;
    let history = login_log::Entity::find()
        .filter(login_log::Column::UserTokenId.eq(2))
        .one(&s.db)
        .await
        .unwrap()
        .unwrap();
    crate::services::login_log::soft_delete(&s.db, history.id)
        .await
        .unwrap();
    let result = call(&s, 1, None, 200).await;
    assert_eq!(result["data"][2]["session_id"], 2);
    assert_eq!(result["data"][2]["platform"], "");
    call(&s, 1, Some(2), 200).await;
    call(&s, 2, None, 401).await;
}

#[tokio::test]
async fn bounded_list_pins_current_even_when_oldest() {
    let s = fixture().await;
    for id in 8..112 {
        insert(&s, id, 1, "lumapier-desktop:同名", "client", 1000).await;
    }
    let result = call(&s, 1, None, 200).await;
    assert_eq!(result["truncated"], true);
    assert_eq!(result["data"].as_array().unwrap().len(), 100);
    assert_eq!(result["data"][0]["session_id"], 1);
    assert_eq!(result["data"][1]["session_id"], 111);
}
