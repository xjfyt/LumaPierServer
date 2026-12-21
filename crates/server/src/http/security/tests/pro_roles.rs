use super::*;
use serde_json::Value;

const ADMIN: &str = "/api/admin-roles";
const CONTROL: &str = "/api/control-roles";

#[tokio::test]
async fn script_verification_changes_only_the_requested_factor_and_rolls_back_missing_users() {
    let state = fixture().await;
    let path = "/api/users/disable_login_verification";
    user::ActiveModel {
        id: Set(2),
        tfa_enabled: Set(true),
        tfa_enforced: Set(true),
        tfa_secret: Set("test-only".into()),
        email_verification_enabled: Set(true),
        login_device_verification_enabled: Set(true),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    for (token, kind, ids) in [
        ("token-1", "email", json!(["2"])),
        ("token-3", "other", json!(["2"])),
        ("token-3", "2fa", json!(["2", "999"])),
    ] {
        let (status, _) = json_request(
            &state,
            "PUT",
            path,
            json!({"user_guids":ids,"type":kind}),
            Some(token),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let target = || user::Entity::find_by_id(2).one(&state.db);
    let before = target().await.unwrap().unwrap();
    assert!(before.email_verification_enabled && before.tfa_enabled);
    for kind in ["email", "2fa"] {
        script(&state, "PUT", path, json!({"user_guids":["2"],"type":kind})).await;
        let row = target().await.unwrap().unwrap();
        assert!(!row.email_verification_enabled);
        assert!(row.tfa_enforced && row.login_device_verification_enabled);
        assert_eq!(row.tfa_enabled, kind == "email");
        assert_eq!(row.tfa_secret.is_empty(), kind == "2fa");
        let session = user_token::Entity::find()
            .filter(user_token::Column::UserId.eq(2))
            .one(&state.db)
            .await
            .unwrap();
        assert_eq!(session.is_some(), kind == "email");
    }
}

async fn grant_role(state: &AppState, form: Value, id: i32) -> String {
    let role = script(state, "POST", ADMIN, form).await;
    let guid = role["guid"].as_str().unwrap();
    script(
        state,
        "POST",
        &format!("{ADMIN}/{guid}/users"),
        json!({"users":[id.to_string()]}),
    )
    .await;
    guid.to_owned()
}

async fn as_operator(
    state: &AppState,
    method: &str,
    path: &str,
    body: Value,
    permitted: bool,
) -> Value {
    let (status, value) = json_request(state, method, path, body, Some("token-1")).await;
    assert_eq!(
        status == StatusCode::OK,
        permitted,
        "{method} {path}: {status} {value}"
    );
    value
}

#[tokio::test]
async fn admin_memberships_merge_only_permissions_on_the_same_group() {
    let state = fixture().await;
    for name in ["West", "East"] {
        script(&state, "POST", "/api/device-groups", json!({"name":name})).await;
    }
    script(&state, "POST", "/api/device-groups/1", json!(["device-1"])).await;
    peer::ActiveModel {
        id: Set("device-2".into()),
        group_id: Set(2),
        user_id: Set(2),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let audit = grant_role(
        &state,
        json!({"name":"Audit","type":1,"permissions":[1281]}),
        1,
    )
    .await;
    let west = grant_role(
        &state,
        json!({"name":"West view","type":3,"permissions":[517,1025],"device_groups":["West"]}),
        1,
    )
    .await;
    let moves = grant_role(
        &state,
        json!({"name":"East move","type":3,"permissions":[519],"device_groups":["East"]}),
        1,
    )
    .await;
    let web_devices = "/api/admin/peer/list";
    assert_eq!(
        console(&state, "GET", web_devices, Value::Null, 1).await["code"],
        401
    );
    let list = as_operator(&state, "GET", "/api/devices", Value::Null, true).await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["data"][0]["id"], "device-1");
    let groups = as_operator(&state, "GET", "/api/device-groups", Value::Null, true).await;
    assert_eq!(groups["total"], 1);
    assert_eq!(groups["data"][0]["name"], "West");
    assert!(groups["data"][0].get("allowed_incomings").is_none());
    let assign = "/api/devices/1/assign";
    as_operator(
        &state,
        "POST",
        assign,
        json!({"type":"device_name","value":"Lab"}),
        true,
    )
    .await;
    as_operator(
        &state,
        "POST",
        assign,
        json!({"type":"user_name","value":"user-2"}),
        false,
    )
    .await;
    as_operator(
        &state,
        "POST",
        assign,
        json!({"type":"device_group_name","value":"East"}),
        false,
    )
    .await;
    as_operator(
        &state,
        "POST",
        "/api/devices/2/assign",
        json!({"type":"device_name","value":"Wrong"}),
        false,
    )
    .await;
    as_operator(
        &state,
        "POST",
        "/api/device-groups/2",
        json!(["device-1"]),
        false,
    )
    .await;
    let refreshed = script(
        &state,
        "PUT",
        &format!("{ADMIN}/{moves}"),
        json!({"device_groups":["West","East"]}),
    )
    .await;
    assert_eq!(refreshed["device_groups"], json!(["West", "East"]));
    let current = console(&state, "GET", "/api/admin/user/current", Value::Null, 1).await;
    assert_eq!(
        current["data"]["route_names"],
        json!(["AuditReader", "DeviceGroupOperator"])
    );
    assert_eq!(
        current["data"]["device_groups"],
        json!([{"id":1,"name":"West"}])
    );
    let page = console(&state, "GET", web_devices, Value::Null, 1).await;
    assert_eq!(page["data"]["total"], 1);
    assert!(page["data"]["list"][0].get("owner_name").is_none());
    assert!(page["data"]["list"][0].get("owner_id").is_none());
    let owner_query = "/api/admin/peer/list?owner_id=1";
    assert_eq!(
        console(&state, "GET", owner_query, Value::Null, 1).await["code"],
        101
    );
    assert_eq!(
        console(
            &state,
            "GET",
            "/api/admin/console-audit/list",
            Value::Null,
            1
        )
        .await["code"],
        0
    );
    assert_eq!(
        console(
            &state,
            "POST",
            "/api/admin/peer/update",
            json!({"row_id":1,"group_id":2}),
            1
        )
        .await["code"],
        401
    );
    as_operator(&state, "GET", "/api/audits/console", Value::Null, true).await;
    for guid in [&west, &moves, &audit] {
        let members = script(&state, "GET", &format!("{ADMIN}/{guid}/users"), Value::Null).await;
        assert_eq!(members["total"], 1);
    }
    script(
        &state,
        "DELETE",
        &format!("{ADMIN}/{audit}/users"),
        json!({"users":["1"]}),
    )
    .await;
    as_operator(&state, "GET", "/api/audits/console", Value::Null, false).await;
    assert_eq!(
        console(&state, "GET", web_devices, Value::Null, 1).await["code"],
        0
    );
    script(&state, "DELETE", ADMIN, json!({"guids":[moves]})).await;
    assert_eq!(
        console(&state, "GET", web_devices, Value::Null, 1).await["code"],
        401
    );
    let remaining = as_operator(&state, "GET", "/api/devices", Value::Null, true).await;
    assert_eq!(remaining["data"][0]["device_name"], "Lab");
    as_operator(
        &state,
        "POST",
        assign,
        json!({"type":"device_group_name","value":"East"}),
        false,
    )
    .await;
}

#[tokio::test]
async fn individual_and_unassigned_scopes_do_not_include_other_peoples_devices() {
    let state = fixture().await;
    for (id, owner) in [("other", 2), ("unassigned", 0)] {
        peer::ActiveModel {
            id: Set(id.into()),
            user_id: Set(owner),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    grant_role(
        &state,
        json!({"name":"Personal","type":2,"permissions":[257,513,517]}),
        1,
    )
    .await;
    let people = as_operator(&state, "GET", "/api/users?current=1", Value::Null, true).await;
    assert_eq!(people["total"], 1);
    assert_eq!(people["data"][0]["guid"], "1");
    let initial = as_operator(&state, "GET", "/api/devices", Value::Null, true).await;
    assert_eq!(initial["total"], 1);
    as_operator(
        &state,
        "POST",
        "/api/devices/1/assign",
        json!({"type":"note","value":"mine"}),
        true,
    )
    .await;
    as_operator(
        &state,
        "POST",
        "/api/devices/2/assign",
        json!({"type":"note","value":"wrong"}),
        false,
    )
    .await;
    grant_role(
        &state,
        json!({"name":"Unassigned","type":3,"permissions":[513,515],"unassigned":true}),
        1,
    )
    .await;
    let expanded = as_operator(&state, "GET", "/api/devices", Value::Null, true).await;
    assert_eq!(expanded["total"], 2);
    assert_eq!(expanded["data"][0]["id"], "unassigned");
    for id in [1, 2, 3] {
        as_operator(
            &state,
            "POST",
            &format!("/api/devices/{id}/disable"),
            Value::Null,
            id == 3,
        )
        .await;
    }
    let disabled = as_operator(
        &state,
        "GET",
        "/api/devices?id=unassigned",
        Value::Null,
        true,
    )
    .await;
    assert_eq!(disabled["data"][0]["status"], user::STATUS_DISABLED);
    as_operator(&state, "POST", "/api/devices/3/enable", Value::Null, true).await;
    as_operator(&state, "DELETE", "/api/devices/3", Value::Null, false).await;
}

#[tokio::test]
async fn global_script_permissions_protect_privileged_accounts_and_private_options() {
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    state
        .db
        .execute(
            state
                .db
                .get_database_backend()
                .build(&schema.create_table_from_entity(entity::strategy::Entity)),
        )
        .await
        .unwrap();
    entity::strategy::ActiveModel {
        name: Set("Lab".into()),
        guid: Set("lab".into()),
        config_options: Set("private".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let control = script(&state, "POST", CONTROL, json!({"name":"Guest"})).await;
    let path = format!("{CONTROL}/{}", control["guid"].as_str().unwrap());
    grant_role(
        &state,
        json!({"name":"Reader","type":1,"permissions":[257,262,769,1537,2049]}),
        1,
    )
    .await;
    as_operator(&state, "GET", CONTROL, Value::Null, true).await;
    as_operator(&state, "GET", &path, Value::Null, true).await;
    as_operator(&state, "GET", &format!("{path}/users"), Value::Null, false).await;
    as_operator(&state, "PUT", &path, json!({"name":"No"}), false).await;
    as_operator(&state, "GET", ADMIN, Value::Null, false).await;
    as_operator(&state, "GET", "/api/user-groups", Value::Null, true).await;
    let strategy = as_operator(&state, "GET", "/api/strategies/lab", Value::Null, true).await;
    assert_eq!(strategy["name"], "Lab");
    assert!(strategy.get("config_options").is_none());
    assert!(strategy.get("extra").is_none());
    as_operator(
        &state,
        "PUT",
        "/api/strategies/lab/status",
        json!(false),
        false,
    )
    .await;
    let users = as_operator(&state, "GET", "/api/users?current=1", Value::Null, true).await;
    assert_eq!(users["total"], 2);
    for id in [1, 3, 2] {
        as_operator(
            &state,
            "POST",
            &format!("/api/users/{id}/disable"),
            Value::Null,
            id == 2,
        )
        .await;
    }
    let disabled = as_operator(&state, "GET", "/api/users?name=user-2", Value::Null, true).await;
    assert_eq!(disabled["data"][0]["status"], user::STATUS_DISABLED);
    as_operator(&state, "POST", "/api/users/2/enable", Value::Null, true).await;
    grant_role(
        &state,
        json!({"name":"Other","type":2,"permissions":[257]}),
        2,
    )
    .await;
    as_operator(&state, "POST", "/api/users/2/disable", Value::Null, false).await;
}

async fn script(state: &AppState, method: &str, path: &str, input: Value) -> Value {
    let (status, result) = json_request(state, method, path, input, Some("token-3")).await;
    assert_eq!(status, StatusCode::OK, "{method} {path}: {result}");
    result
}

async fn console(state: &AppState, method: &str, path: &str, body: Value, actor: i32) -> Value {
    let response = crate::http::router::build(state.clone())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("api-token", format!("token-{actor}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
}

#[tokio::test]
async fn named_admin_grants_are_atomic_and_refresh_real_console_access() {
    let state = fixture().await;
    let audit = "/api/admin/console-audit/list";
    let body = json!({"name":"Readers","type":1,"permissions":[1281]});
    let (status, _) = json_request(&state, "POST", ADMIN, body.clone(), Some("token-1")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        console(&state, "GET", ADMIN, Value::Null, 1).await["code"],
        401
    );
    let role = script(&state, "POST", ADMIN, body).await;
    let guid = role["guid"].as_str().unwrap();
    let url = format!("{ADMIN}/{guid}");
    let members = format!("{url}/users");
    let directory = format!("/api/users?admin_role_guid={guid}&current=1&pageSize=1");
    assert_eq!(script(&state, "GET", &url, Value::Null).await, role);
    assert_eq!(
        script(
            &state,
            "GET",
            "/api/admin-roles?type=1&name=Read&current=1&pageSize=1",
            Value::Null
        )
        .await,
        json!({"total":1,"data":[role]})
    );
    for users in [json!(["1", "3"]), json!(["1", "99"])] {
        let (status, _) = json_request(
            &state,
            "POST",
            &members,
            json!({"users":users}),
            Some("token-3"),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            script(&state, "GET", &directory, Value::Null).await["total"],
            0
        );
    }
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 1).await["code"],
        401
    );
    script(&state, "POST", &members, json!({"users":["1","2"]})).await;
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 1).await["code"],
        0
    );
    let page = script(&state, "GET", &directory, Value::Null).await;
    assert_eq!(page["total"], 2);
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    assert_eq!(page["data"][0]["guid"], "1");
    let (_, denied) = json_request(&state, "GET", &directory, Value::Null, Some("token-1")).await;
    assert!(denied.get("error").is_some());
    let web = console(&state, "GET", &members, Value::Null, 3).await;
    assert_eq!(web["code"], 0, "{web}");
    assert_eq!(web["data"]["data"][1]["name"], "user-2");
    assert_eq!(web["data"]["total"], 2);
    script(
        &state,
        "PUT",
        &url,
        json!({"permissions":[],"name":"Paused"}),
    )
    .await;
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 1).await["code"],
        401
    );
    script(&state, "PUT", &url, json!({"permissions":[1281]})).await;
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 1).await["code"],
        0
    );
    script(&state, "DELETE", &members, json!({"users":["1"]})).await;
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 1).await["code"],
        401
    );
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 2).await["code"],
        0
    );
    script(&state, "DELETE", ADMIN, json!({"guids":[guid]})).await;
    assert_eq!(
        console(&state, "GET", audit, Value::Null, 2).await["code"],
        401
    );
    assert_eq!(script(&state, "GET", ADMIN, Value::Null).await["total"], 0);
}

const CONTROLS: [&str; 13] = [
    "deny_keyboard", "deny_remote_printer", "deny_clipboard", "deny_file",
    "deny_audio", "deny_camera", "deny_terminal", "deny_tunnel", "deny_restart",
    "deny_recording", "deny_block_input", "deny_remote_modify", "deny_privacy_mode",
];

fn controls(mut info: Value) -> Value {
    for key in CONTROLS {
        if info.get(key).is_none() {
            info[key] = json!(false);
        }
    }
    info
}

#[tokio::test]
async fn only_supported_deny_bits_are_delivered_and_personal_edits_detect_conflicts() {
    let state = fixture().await;
    let fields = "/api/admin/control-capabilities";
    let direct = "/api/admin/user/control-role/1";
    let auth = "/api/server/authorize-connection";
    assert_ne!(console(&state, "GET", fields, Value::Null, 1).await["code"], 0);
    assert_eq!(console(&state, "GET", fields, Value::Null, 3).await["data"]["supported"], json!(CONTROLS));
    let empty = controls(json!({}));
    let mut current = empty.clone();
    for (index, field) in CONTROLS.iter().enumerate() {
        let mut update = empty.clone();
        update[*field] = json!(true);
        let mut checked = update.clone();
        checked["expected_info"] = current;
        assert_eq!(console(&state, "PUT", direct, checked, 3).await["code"], 0);
        current = console(&state, "GET", direct, Value::Null, 3).await["data"].take();
        assert_eq!(current, update);
        let (_, policy) = json_request(&state, "POST", auth, json!({"id":"device-1"}), Some("token-1")).await;
        assert_eq!(policy, json!({"allowed":true,"control_permissions":1u64 << (index * 2)}));
    }
    let mut stale = empty.clone();
    stale["expected_info"] = empty.clone();
    for invalid in [stale, json!({"deny_keyboard":false}), json!({
        "deny_keyboard":false,"deny_clipboard":false,"deny_file":false,"deny_audio":null
    })] {
        assert_eq!(console(&state, "PUT", direct, invalid, 3).await["code"], 101);
    }
    assert_eq!(console(&state, "PUT", direct, empty.clone(), 1).await["code"], 401);
    let old = json!({"deny_keyboard":false,"deny_clipboard":false,"deny_file":false});
    assert_eq!(console(&state, "PUT", direct, old, 3).await["code"], 0);
    assert_eq!(console(&state, "GET", direct, Value::Null, 3).await["data"], current);
    assert_eq!(console(&state, "PUT", direct, empty, 3).await["code"], 0);
    let (_, cleared) = json_request(&state, "POST", auth, json!({"id":"device-1"}), Some("token-1")).await;
    assert_eq!(cleared, json!({"allowed":true}));
}

#[tokio::test]
async fn extended_role_edits_preserve_hidden_denies_and_conflicting_assignments_roll_back() {
    let state = fixture().await;
    let direct = "/api/admin/user/control-role/1";
    let old = json!({"deny_keyboard":false,"deny_clipboard":false,"deny_file":false});
    let mut personal = old.clone();
    personal["deny_remote_modify"] = json!(true);
    assert_eq!(console(&state, "PUT", direct, personal, 3).await["code"], 0);
    let created = script(&state, "POST", CONTROL, json!({"name":"Restricted"})).await;
    let guid = created["guid"].as_str().unwrap();
    let url = format!("{CONTROL}/{guid}");
    let mut info = old.clone();
    info["deny_audio"] = json!(true);
    info["deny_remote_modify"] = json!(true);
    let update = json!({"info":info, "expected_info":created["info"]});
    script(&state, "PUT", &url, update).await;
    let stale = json!({"name":"stale", "info":old, "expected_info":created["info"]});
    assert_eq!(console(&state, "PUT", &url, stale, 3).await["code"], 101);
    let saved = script(&state, "PUT", &url, json!({"info":old})).await;
    assert_eq!(saved["info"], controls(info));
    assert_eq!(saved["name"], "Restricted");
    script(&state, "POST", &format!("{url}/users"), json!({"user_guids":["1"]})).await;
    let second = script(&state, "POST", CONTROL, json!({"name":"Second"})).await;
    let members = format!("{CONTROL}/{}/users", second["guid"].as_str().unwrap());
    let mixed = console(&state, "POST", &members, json!({"user_guids":["2","1"]}), 3).await;
    assert_eq!(mixed["code"], 101);
    assert_eq!(script(&state, "GET", &members, Value::Null).await["total"], 0);
    for (disabled, mask) in [(false, 0x400100), (true, 0x400000), (false, 0x400100)] {
        script(&state, "PUT", "/api/control-roles/enable", json!({"guids":[guid],"disable":disabled})).await;
        let (_, result) = json_request(
            &state, "POST", "/api/server/authorize-connection", json!({"id":"device-1"}), Some("token-1"),
        ).await;
        assert_eq!(result, json!({"allowed":true,"control_permissions":mask}));
    }
}

#[tokio::test]
async fn named_control_denies_combine_with_personal_denies_without_granting_connections() {
    let state = fixture().await;
    let personal = json!({"deny_keyboard":true,"deny_clipboard":false,"deny_file":false});
    let direct = "/api/admin/user/control-role/1";
    let summary = format!("{direct}/effective");
    assert_ne!(console(&state, "GET", &summary, Value::Null, 1).await["code"], 0);
    assert_ne!(
        console(&state, "GET", "/api/admin/user/control-role/999/effective", Value::Null, 3).await["code"],
        0
    );
    assert_eq!(
        console(&state, "PUT", direct, personal.clone(), 3).await["code"],
        0
    );
    let personal = controls(personal);
    let created = script(
        &state,
        "POST",
        CONTROL,
        json!({"name":"Guest","note":"Test"}),
    )
    .await;
    let guid = created["guid"].as_str().unwrap();
    let url = format!("{CONTROL}/{guid}");
    let members = format!("{url}/users");
    let info = json!({"deny_keyboard":false,"deny_clipboard":true,"deny_file":true});
    let (status, rejected) = json_request(
        &state, "PUT", &url,
        json!({"info":{"deny_keyboard":false, "deny_clipboard":true, "deny_file":true, "deny_usb":true}}),
        Some("token-3"),
    ).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(rejected["error"]
        .as_str()
        .unwrap()
        .contains("deny_keyboard"));
    let updated = console(&state, "PUT", &url, json!({"info":info}), 3).await;
    assert_eq!(updated["code"], 0, "{updated}");
    let info = controls(info);
    assert_eq!(script(&state, "GET", &url, Value::Null).await["info"], info);
    script(&state, "POST", &members, json!({"user_guids":["1","2"]})).await;
    let page = script(
        &state,
        "GET",
        &format!("/api/users?control_role_guid={guid}"),
        Value::Null,
    )
    .await;
    assert_eq!(page["total"], 2);
    let other = script(&state, "POST", CONTROL, json!({"name":"Other"})).await;
    let stale = format!("{CONTROL}/{}/users", other["guid"].as_str().unwrap());
    let denied = console(&state, "DELETE", &stale, json!({"user_guids":["1"]}), 3).await;
    assert_ne!(denied["code"], 0);
    let authorization = "/api/server/authorize-connection";
    let target = json!({"id":"device-1"});
    let (_, denied) = json_request(
        &state,
        "POST",
        authorization,
        target.clone(),
        Some("token-2"),
    )
    .await;
    assert_eq!(denied, json!({"allowed":false}));
    for (disabled, expected) in [(false, 81), (true, 1), (false, 81)] {
        script(
            &state,
            "PUT",
            "/api/control-roles/enable",
            json!({"guids":[guid],"disable":disabled}),
        )
        .await;
        let restrictions = console(&state, "GET", &summary, Value::Null, 3).await;
        assert_eq!(
            restrictions["data"],
            json!({
                "personal": personal,
                "role": {"guid":guid,"name":"Guest","enabled":!disabled,"info":info},
                "effective": controls(json!({"deny_keyboard":true,"deny_clipboard":!disabled,"deny_file":!disabled}))
            })
        );
        let (_, result) = json_request(
            &state,
            "POST",
            authorization,
            target.clone(),
            Some("token-1"),
        )
        .await;
        assert_eq!(
            result,
            json!({"allowed":true,"control_permissions":expected})
        );
        assert_eq!(
            script(&state, "GET", "/api/control-roles?status=0", Value::Null).await["total"],
            u8::from(disabled)
        );
    }
    script(
        &state,
        "DELETE",
        "/api/control-roles/users",
        json!({"user_guids":["1"]}),
    )
    .await;
    let (_, result) = json_request(
        &state,
        "POST",
        authorization,
        target.clone(),
        Some("token-1"),
    )
    .await;
    assert_eq!(result["control_permissions"], 1);
    let removed = console(&state, "GET", &summary, Value::Null, 3).await;
    assert_eq!(removed["data"], json!({"personal":personal,"role":null,"effective":personal}));
    script(&state, "POST", &members, json!({"user_guids":["1"]})).await;
    assert_eq!(
        console(&state, "DELETE", &members, json!({"user_guids":["2"]}), 3).await["code"],
        0
    );
    assert_eq!(
        script(&state, "GET", &members, Value::Null).await["total"],
        1
    );
    script(&state, "DELETE", CONTROL, json!({"guids":[guid]})).await;
    let (_, result) = json_request(&state, "POST", authorization, target, Some("token-1")).await;
    assert_eq!(result["control_permissions"], 1);
    assert_eq!(
        console(&state, "GET", direct, Value::Null, 3).await["data"],
        personal
    );
}

#[tokio::test]
async fn device_scope_is_explicit_and_retired_groups_never_regrant_access() {
    let state = fixture().await;
    for id in [1, 2] {
        entity::device_group::ActiveModel {
            id: Set(id),
            name: Set(format!("Lab {id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    peer::ActiveModel {
        row_id: Set(1),
        group_id: Set(1),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    for invalid in [
        json!({"type":2,"name":"test","permissions":[1281]}),
        json!({"type":3,"name":"test","permissions":[513,65535],"device_groups":["Lab 1"]}),
        json!({"type":3,"name":"test","permissions":[513,517,519],"device_groups":["missing"]}),
        json!({"type":3,"name":"test","permissions":[257],"device_groups":["Lab 1"],"unassigned":true}),
    ] {
        let (status, _) = json_request(&state, "POST", ADMIN, invalid, Some("token-3")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let role = script(
        &state,
        "POST",
        ADMIN,
        json!({"name":"Lab operator","type":3,
        "permissions":[519,513,517],"device_groups":["Lab 1"]}),
    )
    .await;
    let url = format!("{ADMIN}/{}", role["guid"].as_str().unwrap());
    script(
        &state,
        "POST",
        &format!("{url}/users"),
        json!({"users":["1"]}),
    )
    .await;
    let path = "/api/admin/peer/detail/1";
    assert_eq!(
        console(&state, "GET", path, Value::Null, 1).await["code"],
        0
    );
    let denied = console(
        &state,
        "POST",
        "/api/admin/peer/update",
        json!({"row_id":1,"group_id":2}),
        1,
    )
    .await;
    assert_eq!(denied["code"], 401);
    script(&state, "PUT", &url, json!({"device_groups":["Lab 2"]})).await;
    assert_ne!(
        console(&state, "GET", path, Value::Null, 1).await["code"],
        0
    );
    services::group::device_group_delete(&state.db, 2)
        .await
        .unwrap();
    assert_eq!(
        console(&state, "GET", "/api/admin/console-role/1", Value::Null, 3).await["data"]["role"],
        "member"
    );
    entity::device_group::ActiveModel {
        id: Set(2),
        name: Set("Replacement".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    peer::ActiveModel {
        row_id: Set(1),
        group_id: Set(2),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    assert_eq!(
        script(&state, "GET", &url, Value::Null).await["device_groups"],
        json!([])
    );
    script(&state, "PUT", &url, json!({"note":"no stale group"})).await;
    assert_ne!(
        console(&state, "GET", path, Value::Null, 1).await["code"],
        0
    );
}

#[tokio::test]
async fn user_group_assignments_require_fresh_login_and_respect_individual_roles() {
    let state = fixture().await;
    for id in [1, 2] {
        entity::group::ActiveModel {
            id: Set(id),
            name: Set(format!("Team {id}")),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let direct = "/api/admin/console-role/1";
    let web = console(
        &state,
        "POST",
        ADMIN,
        json!({
            "name":"Helpdesk","type":3,"permissions":[257,262],"user_groups":["Team 2"]
        }),
        3,
    )
    .await;
    assert_eq!(web["code"], 0, "{web}");
    let guid = web["data"]["guid"].as_str().unwrap();
    let members = format!("{ADMIN}/{guid}/users");
    let audit_reader = json!({"role":"audit_reader"});
    assert_eq!(
        console(&state, "PUT", direct, audit_reader.clone(), 3).await["code"],
        0
    );
    let conflict = console(&state, "POST", &members, json!({"users":["1"]}), 3).await;
    assert_ne!(conflict["code"], 0);
    assert_eq!(
        console(&state, "GET", direct, Value::Null, 3).await["data"],
        audit_reader
    );
    assert_eq!(
        console(&state, "PUT", direct, json!({"role":"member"}), 3).await["code"],
        0
    );
    script(&state, "POST", &members, json!({"users":["1"]})).await;
    grant_role(
        &state,
        json!({"name":"Reader","type":1,"permissions":[1281]}),
        1,
    )
    .await;
    user::ActiveModel {
        id: Set(4),
        username: Set("privileged".into()),
        group_id: Set(2),
        is_admin: Set(Some(false)),
        status: Set(user::STATUS_ENABLE),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    grant_role(
        &state,
        json!({"name":"Individual","type":2,"permissions":[257]}),
        4,
    )
    .await;
    let path = "/api/admin/delegated/groups/2/users";
    assert_eq!(
        console(&state, "GET", path, Value::Null, 1).await["code"],
        403
    );
    user_token::ActiveModel {
        user_id: Set(1),
        token: Set("token-1".to_owned()),
        expired_at: Set(chrono::Utc::now().timestamp() + 300),
        created_at: Set(services::now()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let users = console(&state, "GET", path, Value::Null, 1).await;
    assert_eq!(users["data"]["total"], 1, "{users}");
    let current = console(&state, "GET", "/api/admin/user/current", Value::Null, 1).await;
    assert_eq!(
        current["data"]["route_names"],
        json!(["AuditReader", "ScopedAdministrator"])
    );
    let status = format!("{path}/status");
    let denied = console(
        &state,
        "PUT",
        &status,
        json!({"user_ids":[2,4],"enabled":false}),
        1,
    )
    .await;
    assert_eq!(denied["code"], 401);
    let unchanged = console(&state, "GET", path, Value::Null, 1).await;
    assert_eq!(unchanged["data"]["list"][0]["status"], user::STATUS_ENABLE);
    let applied = console(
        &state,
        "PUT",
        &status,
        json!({"user_ids":[2],"enabled":false}),
        1,
    )
    .await;
    assert_eq!(applied["code"], 0, "{applied}");
    let users = console(&state, "GET", path, Value::Null, 1).await;
    assert_eq!(users["data"]["list"][0]["status"], user::STATUS_DISABLED);
    as_operator(&state, "POST", "/api/users/2/enable", Value::Null, true).await;
    let history = as_operator(
        &state,
        "GET",
        "/api/audits/console?operator=user-1",
        Value::Null,
        true,
    )
    .await;
    assert!(history["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["action"] == "delegation.user_status" && row["result"] == "success"));
    assert!(history["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["action"] == "users.enable" && row["typ"] == 1 && row["iop"] == 6));
    assert_eq!(
        console(&state, "PUT", direct, audit_reader.clone(), 3).await["code"],
        0
    );
    assert_eq!(
        script(&state, "GET", &members, Value::Null).await["total"],
        0
    );
    script(&state, "DELETE", ADMIN, json!({"guids":[guid]})).await;
    assert_eq!(
        console(&state, "GET", direct, Value::Null, 3).await["data"],
        audit_reader
    );
}
