use super::*;
use entity::strategy;
use serde_json::Value;

#[tokio::test]
async fn explicit_zero_group_is_an_unassigned_user_filter() {
    let state = fixture().await;
    for id in [5, 4] {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("free-{id}")),
            group_id: Set(0),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let endpoint = "/api/admin/user/list?page=2&page_size=1";
    for (filter, total, user_id) in [("", 5, 2), ("&group_id=0", 2, 5)] {
        let (_, page) = json_request(
            &state,
            "GET",
            &format!("{endpoint}{filter}"),
            Value::Null,
            Some("token-3"),
        )
        .await;
        assert_eq!(page["data"]["total"], total, "{page}");
        assert_eq!(page["data"]["list"][0]["id"], user_id);
    }
}

async fn admin_write(
    state: &AppState,
    method: &str,
    path: &str,
    body: Value,
    expected: StatusCode,
) {
    let (status, data) = json_request(state, method, path, body, Some("token-3")).await;
    assert_eq!(status, expected, "{method} {path} returned {data}");
    if status == StatusCode::OK {
        assert_eq!(data["success"], true);
    }
}

#[tokio::test]
async fn totp_policy_is_explicit_and_atomic_across_users() {
    let state = fixture().await;
    let route = "/api/users/tfa/totp/enforce";
    let account = || user::Entity::find_by_id(2).one(&state.db);
    user::ActiveModel {
        id: Set(2),
        email_verification_enabled: Set(true),
        login_device_verification_enabled: Set(true),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    admin_write(
        &state,
        "PUT",
        route,
        json!({"user_guids":["2","999"],"enforce":true}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(!account().await.unwrap().unwrap().tfa_enforced);
    admin_write(
        &state,
        "PUT",
        route,
        json!({"user_guids":["2","2"],"enforce":true}),
        StatusCode::OK,
    )
    .await;
    for invalid in [
        json!({"user_guids":["2"]}),
        json!({"user_guids":[],"enforce":false}),
        json!({"user_guids":["2","unknown"],"enforce":false}),
    ] {
        admin_write(&state, "PUT", route, invalid, StatusCode::BAD_REQUEST).await;
    }
    let row = account().await.unwrap().unwrap();
    assert!(
        row.tfa_enforced && row.login_device_verification_enabled && row.email_verification_enabled
    );
}

#[tokio::test]
async fn failed_multi_target_policy_assignments_preserve_existing_inheritance() {
    let state = fixture().await;
    let backend = DbBackend::Sqlite;
    state
        .db
        .execute(backend.build(&Schema::new(backend).create_table_from_entity(strategy::Entity)))
        .await
        .unwrap();
    strategy::ActiveModel {
        guid: Set("test-policy".into()),
        name: Set("Policy".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let device = peer::Entity::find_by_id(1)
        .one(&state.db)
        .await
        .unwrap()
        .unwrap();
    let effective = || services::strategy::effective_for_peer(&state.db, &device);
    let route = "/api/strategies/assign";
    admin_write(
        &state,
        "POST",
        route,
        json!({"strategy":"test-policy","peers":["1"],"users":["1"],"groups":["999"]}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(effective().await.unwrap().is_none());
    admin_write(
        &state,
        "POST",
        route,
        json!({"strategy":"test-policy","users":["1"]}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(effective().await.unwrap().unwrap().source, "user");
    for invalid in [
        json!({"users":["1","999"]}),
        json!({"strategy":"test-policy","peers":["1","missing"]}),
        json!({"strategy":"test-policy","peers":[""]}),
        json!({"strategy":"test-policy"}),
    ] {
        admin_write(&state, "POST", route, invalid, StatusCode::BAD_REQUEST).await;
        assert_eq!(effective().await.unwrap().unwrap().source, "user");
    }
}
