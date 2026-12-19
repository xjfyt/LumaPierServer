use super::*;
use entity::strategy;
use serde_json::Value;

#[tokio::test]
async fn explicit_zero_group_is_an_unassigned_user_filter() {
    let state = fixture().await;
    entity::group::ActiveModel {
        id: Set(2),
        name: Set("Support".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    for (id, user_id) in [(1, 2), (2, 2), (3, 4)] {
        entity::trusted_login_device::ActiveModel {
            id: Set(id),
            user_id: Set(user_id),
            device_id: Set(format!("trusted-{id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    for id in [5, 4] {
        user::ActiveModel {
            id: Set(id),
            username: Set(format!("free-{id}")),
            group_id: Set(0),
            status: Set(if id == 4 { 2 } else { 1 }),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let endpoint = "/api/admin/user/list?page=2&page_size=1";
    for (filter, total, user_id, group, trusted) in
        [("", 5, 2, "Support", 2), ("&group_id=0", 2, 5, "", 0), ("&status=1", 4, 2, "Support", 2)]
    {
        let (_, page) = json_request(
            &state,
            "GET",
            &format!("{endpoint}{filter}"),
            Value::Null,
            Some("token-3"),
        )
        .await;
        assert_eq!(page["data"]["total"], total, "{page}");
        let row = &page["data"]["list"][0];
        assert_eq!(row["id"], user_id);
        assert_eq!(row["group_name"], group);
        assert_eq!(row["trusted_device_count"], trusted);
    }
    let path = "/api/admin/user/list?status=2&group_id=0&username=free";
    let (_, page) = json_request(&state, "GET", path, Value::Null, Some("token-3")).await;
    assert_eq!(page["data"]["total"], 1);
    assert_eq!(page["data"]["list"][0]["id"], 4);
}

#[tokio::test]
async fn user_create_distinguishes_an_explicit_zero_from_the_default_group() {
    let state = fixture().await;
    let admin = Some("token-3");
    let (_, saved) = json_request(
        &state,
        "POST",
        "/api/admin/group/create",
        json!({"name":"Default"}),
        admin,
    )
    .await;
    assert_eq!(saved["code"], 0, "{saved}");
    for (name, group) in [("defaulted", 1), ("unassigned", 0)] {
        let mut form = json!({"username": name, "password": uuid::Uuid::new_v4().to_string()});
        if group == 0 {
            form["group_id"] = json!(0);
        }
        let (_, saved) = json_request(&state, "POST", "/api/admin/user/create", form, admin).await;
        assert_eq!(saved["code"], 0, "{saved}");
        let path = format!("/api/admin/user/list?username={name}");
        let (_, users) = json_request(&state, "GET", &path, Value::Null, admin).await;
        assert_eq!(users["data"]["list"][0]["group_id"], group);
    }
}

#[tokio::test]
async fn user_update_preserves_omitted_fields_and_respects_explicit_clears() {
    let state = fixture().await;
    let admin = Some("token-3");
    let path = "/api/admin/user/update";
    for body in [
        json!({"id": 1, "remark": "Support", "email":"test@example.test", "is_admin":true}),
        json!({"id": 1, "nickname": "Sam"}),
    ] {
        let (_, result) = json_request(&state, "POST", path, body, admin).await;
        assert_eq!(result["code"], 0, "{result}");
    }
    for body in [
        json!({"id":1}),
        json!({"id":1,"username":"  "}),
        json!({"id":1,"email":"invalid","group_id":999}),
    ] {
        let (_, result) = json_request(&state, "POST", path, body, admin).await;
        assert_eq!(result["code"], 101, "{result}");
    }
    let detail = "/api/admin/user/detail/1";
    let (_, result) = json_request(&state, "GET", detail, Value::Null, admin).await;
    let row = &result["data"];
    assert_eq!(row["username"], "user-1");
    assert_eq!(row["nickname"], "Sam");
    assert_eq!(row["email"], "test@example.test");
    assert_eq!(row["remark"], "Support");
    assert_eq!(row["is_admin"], true);
    assert_eq!(row["group_id"], 1);
    assert_eq!(row["status"], user::STATUS_ENABLE);
    let clear = json!({"id":1,"remark":"","email":"","is_admin":false,"group_id":0,"status":2});
    let (_, result) = json_request(&state, "POST", path, clear, admin).await;
    assert_eq!(result["code"], 0, "{result}");
    let (_, result) = json_request(&state, "GET", detail, Value::Null, admin).await;
    let row = &result["data"];
    assert_eq!(row["remark"], "");
    assert_eq!(row["email"], "");
    assert_eq!(row["is_admin"], false);
    assert_eq!(row["group_id"], 0);
    assert_eq!(row["status"], user::STATUS_DISABLED);
    let (_, result) = json_request(
        &state,
        "POST",
        path,
        json!({"id":3,"is_admin":false}),
        admin,
    )
    .await;
    assert_eq!(result["code"], 101, "last enabled admin must remain");
}

#[tokio::test]
async fn native_group_names_are_unique_per_kind_and_rename_preserves_group_type() {
    let state = fixture().await;
    let admin = Some("token-3");
    for kind in ["group", "device_group"] {
        let base = format!("/api/admin/{kind}");
        for (op, body, code) in [
            ("create", json!({"name":"  Primary  ","type":2}), 0),
            ("create", json!({"name":"Primary"}), 101),
            ("create", json!({"name":"   "}), 101),
            ("create", json!({"name":"a".repeat(256)}), 101),
            ("create", json!({"name":"Other"}), 0),
            ("update", json!({"id":1,"name":" Primary "}), 0),
            ("update", json!({"id":1,"name":"Other"}), 101),
            ("update", json!({"id":1,"name":" "}), 101),
        ] {
            let (_, result) =
                json_request(&state, "POST", &format!("{base}/{op}"), body, admin).await;
            assert_eq!(result["code"], code, "{base}/{op}: {result}");
        }
        let (_, detail) = json_request(
            &state,
            "GET",
            &format!("{base}/detail/1"),
            Value::Null,
            admin,
        )
        .await;
        assert_eq!(detail["data"]["name"], "Primary");
        if kind == "group" {
            assert_eq!(detail["data"]["type"], 2);
        }
    }
}

#[tokio::test]
async fn new_accounts_do_not_retain_missing_groups() {
    let state = fixture().await;
    for group_id in [1, 42] {
        let account = user::ActiveModel {
            username: Set(format!("new-{group_id}")),
            group_id: Set(group_id),
            ..Default::default()
        };
        let created =
            services::login_security::insert_user_with_enrollment_policy(&state.db, account).await;
        if group_id == 1 {
            assert_eq!(created.unwrap().group_id, 0);
        } else {
            assert!(created.is_err());
        }
    }
}

#[tokio::test]
async fn invalid_device_assignments_and_partial_deletes_preserve_devices_and_policies() {
    use entity::strategy_assignment;
    let state = fixture().await;
    let assignment = strategy_assignment::ActiveModel {
        target_type: Set(strategy_assignment::TARGET_PEER.into()),
        target_id: Set("device-1".into()),
        strategy_id: Set(7),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let update = "/api/admin/peer/update";
    let delete = "/api/admin/peer/batchDelete";
    let admin = Some("token-3");
    for (url, body) in [
        (update, json!({"row_id":1,"alias":"changed","group_id":999})),
        (update, json!({"row_id":1,"alias":"changed","user_id":999})),
        (delete, json!({"row_ids":[1,999]})),
        (delete, json!({"row_ids":[]})),
    ] {
        let (_, result) = json_request(&state, "POST", url, body, admin).await;
        assert_ne!(result["code"], 0, "{result}");
    }
    let device = || peer::Entity::find_by_id(1).one(&state.db);
    let policy = || strategy_assignment::Entity::find_by_id(assignment.id).one(&state.db);
    let row = device().await.unwrap().unwrap();
    assert_eq!((row.alias.as_str(), row.user_id, row.group_id), ("", 1, 0));
    assert!(policy().await.unwrap().is_some());
    let (_, result) = json_request(&state, "POST", delete, json!({"row_ids":[1,1]}), admin).await;
    assert_eq!(result["code"], 0, "{result}");
    assert!(device().await.unwrap().is_none());
    assert!(policy().await.unwrap().is_none());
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
async fn login_settings_change_only_submitted_factors() {
    let state = fixture().await;
    let path = "/api/admin/user/security";
    let admin = Some("token-3");
    for body in [
        json!({"id":1,"tfa_enforced":true,"email_verification_enabled":true}),
        json!({"id":1,"login_device_verification_enabled":true}),
        json!({"id":1,"email_verification_enabled":false}),
    ] {
        let (_, result) = json_request(&state, "POST", path, body, admin).await;
        assert_eq!(result["code"], 0, "{result}");
    }
    let (_, empty) = json_request(&state, "POST", path, json!({"id":1}), admin).await;
    assert_eq!(empty["code"], 101);
    let account = user::Entity::find_by_id(1)
        .one(&state.db)
        .await
        .unwrap()
        .unwrap();
    assert!(account.tfa_enforced && account.login_device_verification_enabled);
    assert!(!account.email_verification_enabled);
}

#[tokio::test]
async fn invalid_smtp_sender_leaves_the_active_configuration_intact() {
    let state = fixture().await;
    let backend = DbBackend::Sqlite;
    let table = Schema::new(backend).create_table_from_entity(entity::smtp_email_config::Entity);
    state.db.execute(backend.build(&table)).await.unwrap();
    let path = "/api/admin/config/smtp";
    let admin = Some("token-3");
    let mut form = json!({"name":"Mail","host":"smtp.example.test","from":"mail@example.test"});
    let (_, result) = json_request(&state, "POST", path, form.clone(), admin).await;
    assert_eq!(result["code"], 0, "{result}");
    form["id"] = result["data"]["id"].clone();
    form["from"] = json!("invalid@@example.test");
    let (_, rejected) = json_request(&state, "POST", path, form, admin).await;
    assert_eq!(rejected["code"], 101, "{rejected}");
    let (_, rows) = json_request(&state, "GET", path, Value::Null, admin).await;
    assert_eq!(rows["data"][0], result["data"]);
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
    let (_, page) = json_request(
        &state,
        "GET",
        "/api/admin/user/list?username=user-2",
        Value::Null,
        Some("token-3"),
    )
    .await;
    assert_eq!(page["data"]["list"][0]["effective_tfa_required"], true);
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
async fn partial_strategy_edits_preserve_effective_options_and_reject_invalid_maps() {
    async fn script(state: &AppState, method: &str, path: &str, body: Value) -> Value {
        let (status, result) = json_request(state, method, path, body, Some("token-3")).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        result
    }
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    state.db.execute(DbBackend::Sqlite.build(&schema.create_table_from_entity(strategy::Entity)))
        .await.unwrap();
    let create = |body| script(&state, "POST", "/api/admin/strategy/create", body);
    let update = |body| script(&state, "POST", "/api/admin/strategy/update", body);
    let detail = || script(&state, "GET", "/api/admin/strategy/detail/1", Value::Null);
    let effective = || script(&state, "GET", "/api/admin/peer/effective-strategy/1", Value::Null);
    let policy = json!({
        "name":"Work","status":2,"config_options":{"enable-clipboard":false},
        "extra":"{\"edition\":3}"
    });
    assert_eq!(create(policy).await["code"], 0);
    let target = json!({"strategy_id":1,"target_type":"peer","target_id":"device-1"});
    assert_eq!(script(&state, "POST", "/api/admin/strategy/assign", target).await["code"], 0);
    assert_eq!(update(json!({"id":1,"note":"Paused","config_options":null})).await["code"], 0);
    let paused = detail().await;
    assert_eq!(paused["data"]["status"], 2);
    assert_eq!(paused["data"]["config_options"], r#"{"enable-clipboard":"N"}"#);
    assert_eq!(paused["data"]["extra"], r#"{"edition":"3"}"#);
    assert!(effective().await["data"].is_null());
    for invalid in [
        json!({"id":1}),
        json!({"id":1,"config_options":"enable-clipboard=Y,broken"}),
        json!({"id":1,"extra":"{broken","note":"changed"}),
        json!({"id":1,"extra":{"edition":[]}}),
        json!({"id":1,"status":999}),
    ] {
        assert_eq!(update(invalid).await["code"], 101);
        assert_eq!(detail().await, paused);
    }
    assert_eq!(update(json!({"id":1,"status":1})).await["code"], 0);
    let revision = effective().await["data"]["revision"].clone();
    assert!(revision.is_number());
    assert_eq!(update(json!({"id":1,"note":"","name":"Office"})).await["code"], 0);
    assert_eq!(effective().await["data"]["revision"], revision);
    assert_eq!(update(json!({"id":1,"config_options":"enable-clipboard=Y"})).await["code"], 0);
    assert_ne!(effective().await["data"]["revision"], revision);
    assert_eq!(update(json!({"id":1,"config_options":{},"extra":""})).await["code"], 0);
    let cleared = detail().await;
    assert_eq!(cleared["data"]["note"], "");
    assert_eq!(cleared["data"]["config_options"], "{}");
    assert_eq!(cleared["data"]["extra"], "{}");
}

#[tokio::test]
async fn effective_strategy_tracks_legacy_reset_and_repeated_heartbeat_reports() {
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    state
        .db
        .execute(DbBackend::Sqlite.build(&schema.create_table_from_entity(strategy::Entity)))
        .await
        .unwrap();
    let path = "/api/admin/peer/effective-strategy/1";
    let effective = || json_request(&state, "GET", path, Value::Null, Some("token-3"));
    let beat = |revision: i64| {
        json_request(
            &state,
            "POST",
            "/api/heartbeat",
            json!({"id":"device-1","uuid":"device-uuid","version":"1.5.5","modified_at":revision}),
            Some("token-1"),
        )
    };
    let write =
        |path: &'static str, body| json_request(&state, "POST", path, body, Some("token-3"));
    let assign = |id: i32| {
        write(
            "/api/admin/strategy/assign",
            json!({"strategy_id":id,"target_type":"peer","target_id":"device-1"}),
        )
    };
    let policy = json!({"name":"Work","status":1,"config_options":{"allow-remove-wallpaper":"Y"}});
    assert_eq!(
        write("/api/admin/strategy/create", policy).await.1["code"],
        0
    );
    assert_eq!(assign(1).await.1["code"], 0);
    let (_, denied) = json_request(&state, "GET", path, Value::Null, Some("token-1")).await;
    assert_eq!(denied["code"], 401);
    let waiting = json!({"state":"waiting","changed_at":null});
    assert_eq!(effective().await.1["data"]["delivery"], waiting);
    entity::strategy_delivery::ActiveModel {
        peer_row_id: Set(1),
        managed_keys: Set(json!([])),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    assert_eq!(
        effective().await.1["data"]["delivery"],
        json!({"state":"unknown","changed_at":null})
    );
    let (_, first) = beat(0).await;
    assert_eq!(first["max_idle_seconds"], 45);
    assert_eq!(
        first["strategy"]["config_options"]["allow-remove-wallpaper"], "Y",
        "{first}"
    );
    let revision = first["modified_at"].as_i64().unwrap();
    let offered = effective().await.1;
    assert_eq!(offered["data"]["delivery"]["state"], "offered");
    assert!(offered["data"]["delivery"]["changed_at"].is_string());
    assert_eq!(
        beat(revision).await.1["strategy"]["config_options"],
        json!({})
    );
    assert_eq!(effective().await.1["data"]["delivery"]["state"], "reported");
    state
        .db
        .execute_unprepared(
            "UPDATE strategy_delivery SET changed_at='2020-01-01 00:00:00' WHERE peer_row_id=1",
        )
        .await
        .unwrap();
    assert_eq!(
        beat(revision).await.1["strategy"]["config_options"],
        json!({})
    );
    assert_eq!(
        effective().await.1["data"]["delivery"]["changed_at"],
        "2020-01-01 00:00:00"
    );

    assert_eq!(assign(0).await.1["code"], 0);
    assert!(effective().await.1["data"].is_null());
    let (_, reset) = beat(revision).await;
    assert_eq!(reset["modified_at"], 0);
    assert_eq!(
        reset["strategy"]["config_options"],
        json!({"allow-remove-wallpaper":""})
    );
    assert_eq!(beat(0).await.1["strategy"]["config_options"], json!({}));
    assert_eq!(assign(1).await.1["code"], 0);
    assert_eq!(effective().await.1["data"]["delivery"], waiting);
    assert_eq!(beat(0).await.1["modified_at"], revision);
    let edit = json!({"id":1,"config_options":{"allow-remove-wallpaper":"N"}});
    assert_eq!(write("/api/admin/strategy/update", edit).await.1["code"], 0);
    assert_eq!(effective().await.1["data"]["delivery"], waiting);
    let (_, switched) = beat(revision).await;
    assert_eq!(
        switched["strategy"]["config_options"]["allow-remove-wallpaper"],
        "N"
    );
    assert_eq!(effective().await.1["data"]["delivery"]["state"], "offered");
}

#[tokio::test]
async fn incomplete_assignment_forms_never_unassign_an_existing_target() {
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    state.db.execute(DbBackend::Sqlite.build(&schema.create_table_from_entity(strategy::Entity)))
        .await.unwrap();
    let write = |path: &'static str, body| json_request(&state, "POST", path, body, Some("token-3"));
    let list = || json_request(&state, "GET", "/api/admin/strategy_assignment/list", Value::Null, Some("token-3"));
    let assign = "/api/admin/strategy/assign";
    let create = "/api/admin/strategy_assignment/create";
    let update = "/api/admin/strategy_assignment/update";
    let delete = "/api/admin/strategy_assignment/delete";
    let policy = json!({"name":"Paused","status":2});
    assert_eq!(write("/api/admin/strategy/create", policy).await.1["code"], 0);
    assert_eq!(write(create, json!({"strategy_id":1,"target_type":"default"})).await.1["code"], 0);
    assert_eq!(write(create, json!({"strategy_id":1,"target_type":"user","target_id":1})).await.1["code"], 0);
    let (_, before) = list().await;
    assert_eq!(before["data"]["total"], 2);
    let id = before["data"]["list"][0]["id"].clone();
    for (path, body) in [
        (assign, json!({"target_type":"default"})),
        (create, json!({"target_type":"default","strategy_id":0})),
        (update, json!({"id":id,"target_type":"default","strategy_id":0})),
        (update, json!({"id":id,"target_type":"default","strategy_id":null})),
    ] {
        assert_eq!(write(path, body).await.1["code"], 101);
        assert_eq!(list().await.1, before);
    }
    assert_eq!(write(assign, json!({"target_type":"default","strategy_id":0})).await.1["code"], 0);
    assert_eq!(list().await.1["data"]["total"], 1);
    assert_eq!(write(delete, json!({"id":id})).await.1["code"], 0);
    assert_eq!(write(delete, json!({"id":id})).await.1["code"], 101);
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
