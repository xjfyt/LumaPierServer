use super::*;

#[tokio::test]
async fn personal_outgoing_rules_preserve_inherited_grants_and_filter_the_member_directory() {
    let state = fixture().await;
    for id in [1, 2] {
        entity::group::ActiveModel {
            id: Set(id),
            name: Set(format!("team-{id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        entity::device_group::ActiveModel {
            id: Set(id),
            name: Set(format!("desk-{id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    for (id, owner, group, status) in [
        ("device-2", 0, 1, 1),
        ("inherited", 0, 2, 1),
        ("owned", 2, 0, 1),
        ("missing-owner", 999, 1, 1),
        ("disabled", 1, 1, 2),
        ("not-authorized", 0, 0, 1),
    ] {
        peer::ActiveModel {
            id: Set(id.into()),
            user_id: Set(owner),
            group_id: Set(group),
            status: Set(status),
            hostname: Set("Workstation".into()),
            os: Set("Linux".into()),
            version: Set("1.5".into()),
            username: Set("private".into()),
            last_online_ip: Set("192.0.2.1".into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let admin = Some("token-3");
    let member = Some("token-2");
    let path = "/api/admin/connection-rules/2/2";
    let list = "/api/admin/my/peer/accessible/list";
    let targets = json!([{"type":0,"name":"team-1"},{"type":1,"name":"desk-1"}]);
    let body = json!({"allowed_outgoings":targets});
    for method in ["GET", "PUT"] {
        let (_, denied) = json_request(&state, method, path, body.clone(), member).await;
        assert_eq!(denied["code"], 401);
    }
    let (_, unauthenticated) = json_request(&state, "GET", list, json!(null), None).await;
    assert_eq!(unauthenticated["code"], 403);
    // Team 2 and user 2 intentionally have the same numeric ID.
    let (_, grant) = json_request(
        &state,
        "PUT",
        "/api/admin/connection-grants/2/2",
        json!(null),
        admin,
    )
    .await;
    assert_eq!(grant["code"], 0);
    let (_, initial) = json_request(&state, "GET", path, json!(null), admin).await;
    assert_eq!(
        initial["data"],
        json!({"allowed_incomings":[], "allowed_outgoings":[]})
    );
    let (_, edit) = json_request(&state, "PUT", path, body, admin).await;
    assert_eq!(edit["data"]["allowed_outgoings"], targets);
    for bad in [
        json!({"allowed_outgoings":[{"type":1,"name":"desk-2"},{"type":0,"name":"unknown"}]}),
        json!({"allowed_incomings":[{"type":0,"name":"team-1"}]}),
        json!({"allowed_outgoings":[{"type":2,"name":"user-1"}]}),
    ] {
        let (_, denied) = json_request(&state, "PUT", path, bad, admin).await;
        assert_ne!(denied["code"], 0);
    }
    let (_, saved) = json_request(&state, "GET", path, json!(null), admin).await;
    assert_eq!(
        saved["data"],
        json!({"allowed_incomings":[], "allowed_outgoings":targets})
    );
    let (_, reverse) = json_request(
        &state,
        "GET",
        "/api/admin/connection-rules/1/1",
        json!(null),
        admin,
    )
    .await;
    assert_eq!(
        reverse["data"]["allowed_incomings"],
        json!([{"type":2,"name":"user-2"}])
    );
    for id in ["device-1", "device-2", "inherited", "owned"] {
        assert!(allowed(&state, "token-2", id).await, "{id}");
    }
    let page = format!("{list}?order_by=id&page_size=1&page=2");
    let (_, rows) = json_request(&state, "GET", &page, json!(null), member).await;
    assert_eq!(rows["data"]["total"], 4, "{rows}");
    assert_eq!(
        rows["data"]["list"],
        json!([{
            "id":"device-2","alias":"","hostname":"Workstation","os":"Linux","version":"1.5",
            "group_id":1,"group_name":"desk-1","last_online_time":0
        }])
    );
    let filtered = format!("{list}?group_id=1&online=false&version=1.5&os=Linux");
    let (_, rows) = json_request(&state, "GET", &filtered, json!(null), member).await;
    assert_eq!(rows["data"]["total"], 1);
    let (_, denied) = json_request(
        &state,
        "GET",
        &format!("{list}?ip=192.0.2.1"),
        json!(null),
        member,
    )
    .await;
    assert_eq!(denied["code"], 101);
    user::ActiveModel {
        id: Set(1),
        status: Set(user::STATUS_DISABLED),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    let (_, rows) = json_request(&state, "GET", list, json!(null), member).await;
    assert_eq!(rows["data"]["total"], 3);
    assert!(!allowed(&state, "token-2", "device-1").await);
    let (_, clear) =
        json_request(&state, "PUT", path, json!({"allowed_outgoings":[]}), admin).await;
    assert_eq!(clear["code"], 0);
    assert!(!allowed(&state, "token-2", "device-2").await);
    assert!(allowed(&state, "token-2", "inherited").await);
    let (_, rows) = json_request(&state, "GET", list, json!(null), member).await;
    assert_eq!(rows["data"]["total"], 2);
}

#[tokio::test]
async fn directional_grants_use_the_current_owner_and_preserve_other_directions() {
    let state = fixture().await;
    for id in [1, 2] {
        entity::group::ActiveModel {
            id: Set(id),
            name: Set(format!("team-{id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    peer::ActiveModel {
        id: Set("device-2".into()),
        uuid: Set("second-uuid".into()),
        user_id: Set(2),
        status: Set(1),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let url = "/api/admin/connection-rules/0/1";
    let edit = json!({"allowed_incomings":[{"type":0,"name":"team-2"}]});
    let (_, denied) = json_request(&state, "PUT", url, edit.clone(), Some("token-2")).await;
    assert_ne!(denied["code"], 0);
    assert!(!allowed(&state, "token-2", "device-1").await);
    let (_, ok) = json_request(&state, "PUT", url, edit.clone(), Some("token-3")).await;
    assert_eq!(ok["code"], 0, "{ok}");
    assert!(allowed(&state, "token-2", "device-1").await);
    assert!(!allowed(&state, "token-1", "device-2").await);
    let (_, source) = json_request(
        &state,
        "GET",
        "/api/admin/connection-rules/0/2",
        json!(null),
        Some("token-3"),
    )
    .await;
    assert_eq!(
        source["data"]["allowed_outgoings"],
        json!([{"type":0,"name":"team-1"}])
    );
    let (_, bad) = json_request(
        &state,
        "PUT",
        url,
        json!({
            "allowed_incomings":[], "allowed_outgoings":[{"type":1,"name":"not-a-group"}]
        }),
        Some("token-3"),
    )
    .await;
    assert_ne!(bad["code"], 0);
    assert!(allowed(&state, "token-2", "device-1").await);
    let (_, cleared) = json_request(
        &state,
        "PUT",
        "/api/admin/connection-rules/0/2",
        json!({"allowed_outgoings":[]}),
        Some("token-3"),
    )
    .await;
    assert_eq!(cleared["code"], 0);
    assert!(!allowed(&state, "token-2", "device-1").await);
}

#[tokio::test]
async fn device_group_accepts_named_users_and_shares_legacy_grants() {
    let state = fixture().await;
    entity::group::ActiveModel {
        id: Set(2),
        name: Set("support".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    entity::device_group::ActiveModel {
        id: Set(42),
        name: Set("desk".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    peer::Entity::update_many()
        .col_expr(peer::Column::UserId, 0.into())
        .col_expr(peer::Column::GroupId, 42.into())
        .exec(&state.db)
        .await
        .unwrap();
    let admin = Some("token-3");
    let url = "/api/admin/connection-rules/1/42";
    let (_, result) = json_request(
        &state,
        "PUT",
        url,
        json!({"allowed_incomings":[
            {"type":2,"name":"user-1"},{"type":0,"name":"support"}
        ]}),
        admin,
    )
    .await;
    assert_eq!(result["code"], 0, "{result}");
    assert!(allowed(&state, "token-1", "device-1").await);
    assert!(allowed(&state, "token-2", "device-1").await);
    let directory = "/api/device-group/accessible?current=1&pageSize=100";
    let peers = "/api/peers?accessible=&status=1&current=1&pageSize=100";
    for session in ["token-1", "token-2"] {
        let (status, page) =
            json_request(&state, "GET", directory, json!(null), Some(session)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page, json!({"total":1,"data":[{"name":"desk"}]}));
        let (_, page) = json_request(&state, "GET", peers, json!(null), Some(session)).await;
        assert_eq!(page["total"], 1);
        assert_eq!(page["data"][0]["id"], "device-1");
    }
    let (_, ok) = json_request(
        &state,
        "DELETE",
        "/api/admin/connection-grants/2/42",
        json!(null),
        admin,
    )
    .await;
    assert_eq!(ok["code"], 0);
    assert!(allowed(&state, "token-1", "device-1").await);
    assert!(!allowed(&state, "token-2", "device-1").await);
    for path in [directory, peers] {
        let (_, page) = json_request(&state, "GET", path, json!(null), Some("token-2")).await;
        assert_eq!(page, json!({"total":0,"data":[]}));
    }
    services::group::device_group_delete(&state.db, 42)
        .await
        .unwrap();
    entity::device_group::ActiveModel {
        id: Set(42),
        name: Set("other".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    assert!(!allowed(&state, "token-1", "device-1").await);
}
