use super::*;
use serde_json::Value;

const USERS: &str = "/api/user-groups";
const DEVICES: &str = "/api/device-groups";

#[tokio::test]
async fn legacy_sync_preserves_sparse_peers_and_commits_the_catalog_with_them() {
    let state = fixture().await;
    let form = |value: Value| json!({"data":value.to_string()});
    let initial = form(json!({
        "peers":[{"id":"legacy","alias":"Desk","rdpPort":"3390","tags":["red"]}],
        "tags":["red"],"tag_colors":"{\"red\":42}"
    }));
    assert!(script(&state, "POST", "/api/ab", initial).await.is_null());
    let sparse = form(json!({"peers":[{"id":"legacy","alias":null}],"tags":["red","lab"]}));
    script(&state, "POST", "/api/ab", sparse).await;
    let original = script(&state, "GET", "/api/ab", Value::Null).await;
    let book: Value = serde_json::from_str(original["data"].as_str().unwrap()).unwrap();
    assert_eq!(book["peers"][0]["alias"], "Desk");
    assert_eq!(book["peers"][0]["rdpPort"], "3390");
    assert_eq!(book["peers"][0]["tags"], json!(["red"]));
    assert_eq!(book["tag_colors"], r#"{"lab":0,"red":42}"#);
    state.db.execute_unprepared(
        "CREATE TRIGGER reject_tag BEFORE INSERT ON tags BEGIN SELECT RAISE(FAIL, 'no tag'); END",
    ).await.unwrap();
    for request in [
        json!({"peers":[],"tag_colors":"{"}),
        json!({"peers":[{"id":"one"},{"id":"one"}]}),
        json!({"peers":[],"tags":["blocked"]}),
    ] {
        let (status, _) = json_request(&state, "POST", "/api/ab", form(request), Some("token-3")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(script(&state, "GET", "/api/ab", Value::Null).await, original);
    }
    let clear_tags = form(json!({"peers":null,"tags":[],"tag_colors":"{\"red\":42}"}));
    script(&state, "POST", "/api/ab", clear_tags).await;
    let saved = script(&state, "POST", "/api/ab/get", Value::Null).await;
    let after: Value = serde_json::from_str(saved["data"].as_str().unwrap()).unwrap();
    assert_eq!(after["peers"], book["peers"]);
    assert_eq!(after["tags"], json!([]));
    assert_eq!(after["tag_colors"], "{}");
}

#[tokio::test]
async fn ungrouped_personal_guid_works_only_for_the_owner_and_literal_zero() {
    let mut state = fixture().await;
    std::sync::Arc::make_mut(&mut state.config).rustdesk.personal = 1;
    user::ActiveModel {
        id: Set(3),
        group_id: Set(0),
        ..Default::default()
    }
    .update(&state.db)
    .await
    .unwrap();
    let personal = script(&state, "GET", "/api/ab/personal", Value::Null).await;
    assert_eq!(personal["guid"], "0-3-0");
    let payload = json!({"data":json!({"peers":[{"id":"one"}]}).to_string()});
    script(&state, "POST", "/api/ab", payload).await;
    let list = script(&state, "GET", "/api/ab/peers?ab=0-3-0", Value::Null).await;
    assert_eq!(list["total"], 1);
    for (token, guid) in [("token-2", "0-3-0"), ("token-3", "bad-3-0"), ("token-3", "3-3-0")] {
        let path = format!("/api/ab/peers?ab={guid}");
        let (status, _) = json_request(&state, "GET", &path, Value::Null, Some(token)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn shared_book_specific_rules_override_broader_grants_and_tags_intersect() {
    let state = fixture().await;
    for name in ["Team", "Editors"] {
        script(&state, "POST", USERS, json!({"name":name})).await;
    }
    let created = script(
        &state,
        "POST",
        "/api/ab/shared/add",
        json!({"name":"Fleet"}),
    )
    .await;
    let guid = created["guid"].as_str().unwrap();
    let rule = "/api/ab/rule";
    script(&state, "POST", rule, json!({"guid":guid,"rule":3})).await;
    script(
        &state,
        "POST",
        rule,
        json!({"guid":guid,"group":"Editors","rule":2}),
    )
    .await;
    let (_, group) = json_request(
        &state,
        "GET",
        "/api/ab/shared/profiles",
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(group["data"][0]["rule"], 2);
    script(
        &state,
        "POST",
        rule,
        json!({"guid":guid,"user":"user-2","rule":1}),
    )
    .await;
    let (_, personal) = json_request(
        &state,
        "GET",
        "/api/ab/shared/profiles",
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(personal["data"][0]["rule"], 1);
    let (_, profile) = json_request(
        &state,
        "GET",
        &format!("/api/ab/shared/profile?ab={guid}"),
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(profile["rule"], 1);
    let (status, _) = json_request(
        &state,
        "POST",
        &format!("/api/ab/peer/add/{guid}"),
        json!({"id":"unauthorized"}),
        Some("token-2"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = json_request(
        &state,
        "POST",
        rule,
        json!({"guid":guid,"user":"user-1","rule":3}),
        Some("token-2"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for (id, tags) in [
        ("a", json!(["red", "lab"])),
        ("b", json!(["red"])),
        ("c", json!([])),
    ] {
        address_book::ActiveModel {
            user_id: Set(3),
            collection_id: Set(1),
            id: Set(id.into()),
            tags: Set(tags),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    for (filter, total) in [
        ("tag=red", 2),
        ("tags=%5B%22red%22%2C%22lab%22%5D", 1),
        ("tags=%5B%5D", 1),
        ("tag=", 1),
    ] {
        let path = format!("/api/ab/peers?ab={guid}&{filter}&pageSize=1");
        let (_, list) = json_request(&state, "GET", &path, Value::Null, Some("token-2")).await;
        assert_eq!(list["total"], total, "{path}: {list}");
    }
    let (status, _) = json_request(
        &state,
        "GET",
        &format!("/api/ab/peers?ab={guid}&tags=oops"),
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn directory_filters_and_sorting_stay_within_the_assigned_device_groups() {
    let state = fixture().await;
    script(&state, "POST", DEVICES, json!({"name":"Lab"})).await;
    for (id, group_id, online) in [
        ("device-3", 1, true),
        ("device-2", 1, true),
        ("device-4", 2, true),
        ("device-5", 1, false),
    ] {
        peer::ActiveModel {
            id: Set(id.into()),
            user_id: Set(if id == "device-4" { 2 } else { 0 }),
            group_id: Set(group_id),
            version: Set("1.5.3".into()),
            os: Set("Linux 6".into()),
            last_online_time: Set(if online {
                chrono::Utc::now().timestamp()
            } else {
                0
            }),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let (_, grant) = json_request(
        &state,
        "PUT",
        "/api/admin/console-role/1",
        json!({"role":"device_group_operator","group_ids":[1]}),
        Some("token-3"),
    )
    .await;
    assert_eq!(grant["code"], 0);
    let path = "/api/admin/peer/list";
    let (_, body) = json_request(&state,"GET",
        &format!("{path}?group_id=1&online=true&os=Linux&version=1.5&order_by=id&order=desc&page_size=1&page=2"),
        Value::Null,Some("token-1")).await;
    assert_eq!(body["data"]["total"], 2, "{body}");
    assert_eq!(body["data"]["list"][0]["id"], "device-2");
    assert_eq!(body["data"]["list"][0]["group_name"], "Lab");
    assert!(body["data"]["as_of"].as_i64().is_some_and(|at| at > 0));
    assert!(body["data"].get("inspection").is_none());
    let shown = body["data"]["list"][0]["row_id"].as_i64().unwrap();
    let hidden = peer::Entity::find().filter(peer::Column::Id.eq("device-4"))
        .one(&state.db).await.unwrap().unwrap().row_id;
    let (_, pinned) = json_request(&state, "GET",
        &format!("{path}?row_ids={shown},{hidden},{shown}"), Value::Null, Some("token-1")).await;
    assert_eq!(pinned["data"]["total"], 1, "{pinned}");
    assert_eq!(pinned["data"]["list"][0]["id"], "device-2");
    for value in ["", "0", "-1", "1,,2", "x", &vec!["1"; 101].join(",")] {
        let (_, invalid) = json_request(&state, "GET", &format!("{path}?row_ids={value}"),
            Value::Null, Some("token-3")).await;
        assert_eq!(invalid["code"], 101, "{invalid}");
    }
    for (filter, total) in [
        ("group_id=2", 0),
        ("group_id=0", 0),
        ("online=false", 1),
        ("inspection=offline", 0),
        ("inspection=unreported", 1),
        ("inspection=ungrouped", 0),
        ("version=1.4", 0),
    ] {
        let (_, body) = json_request(
            &state,
            "GET",
            &format!("{path}?{filter}&page_size=1"),
            Value::Null,
            Some("token-1"),
        )
        .await;
        assert_eq!(body["data"]["total"], total, "{body}");
    }
    let (_, body) = json_request(
        &state,
        "GET",
        &format!("{path}?order_by=unknown"),
        Value::Null,
        Some("token-3"),
    )
    .await;
    assert_eq!(body["code"], 101);
    let (_, body) = json_request(
        &state,
        "GET",
        "/api/admin/my/peer/list?online=true&os=Linux&version=1.5&order_by=id&order=desc",
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(body["data"]["total"], 1, "{body}");
    assert_eq!(body["data"]["list"][0]["id"], "device-4");
    assert_eq!(body["data"]["list"][0]["group_name"], "");
}

#[tokio::test]
async fn inspection_keeps_unreported_devices_separate_and_intersects_directory_filters() {
    let state = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let mut rows = vec![];
    for (id, last, status) in [
        ("recent", now - 3600, 1),
        ("stale", now - 8 * 86_400, 1),
        ("blocked", now, 2),
    ] {
        let row = peer::ActiveModel {
            id: Set(id.into()),
            last_online_time: Set(last),
            status: Set(status),
            group_id: Set(1),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        rows.push(row.row_id);
    }
    let path = "/api/admin/peer/list?inspection=";
    let only_recent = format!("offline&row_ids={}", rows[0]);
    for (filter, expected) in [
        ("offline", vec!["recent", "stale"]),
        (only_recent.as_str(), vec!["recent"]),
        ("offline&online=true", vec![]),
        ("stale&online=false", vec!["stale"]),
        ("stale&group_id=0", vec![]),
        ("disabled&online=true", vec!["blocked"]),
        ("ungrouped", vec!["device-1"]),
        ("unreported", vec!["device-1"]),
    ] {
        let url = format!("{path}{filter}");
        let (_, result) = json_request(&state, "GET", &url, Value::Null, Some("token-3")).await;
        assert_eq!(result["data"]["total"], expected.len(), "{url}: {result}");
        assert_eq!(
            result["data"]["inspection"],
            filter.split('&').next().unwrap()
        );
        let ids: Vec<_> = result["data"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, expected, "{url}");
    }
    for (url, token) in [
        ("/api/admin/peer/list?inspection=unknown", "token-3"),
        ("/api/admin/peer/list?inspection=", "token-3"),
        ("/api/admin/my/peer/list?inspection=offline", "token-2"),
        (
            "/api/admin/my/peer/accessible/list?inspection=disabled",
            "token-2",
        ),
    ] {
        let (_, result) = json_request(&state, "GET", url, Value::Null, Some(token)).await;
        assert_eq!(result["code"], 101, "{url}: {result}");
    }
}

#[tokio::test]
async fn device_directory_paginates_mixed_ownership_and_grants_without_leaking_other_rows() {
    let state = fixture().await;
    // The shared fixture assigns user 2 a group ID but does not create that
    // group. A grant requires both sides of the relationship to exist.
    entity::group::ActiveModel {
        id: Set(2),
        name: Set("Support".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    entity::device_group::ActiveModel {
        id: Set(42),
        name: Set("Shared desks".into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    connection_grant::ActiveModel {
        user_group_id: Set(2),
        device_group_id: Set(42),
    }
    .insert(&state.db)
    .await
    .unwrap();
    let mut peers = Vec::new();
    let mut owned = Vec::new();
    let mut accessible = Vec::new();
    for index in 0..105 {
        for (prefix, owner, group, status) in [
            ("mine", 2, 0, 1),
            ("private", 1, 0, 1),
            ("granted", 1, 42, 1),
            ("missing-owner", 999, 42, 1),
            ("unassigned", 0, 42, 1),
            ("disabled", 2, 42, 2),
        ] {
            let id = format!("{prefix}-{index}");
            if prefix == "mine" {
                owned.push(id.clone());
            }
            if matches!(prefix, "mine" | "granted" | "unassigned") {
                accessible.push(id.clone());
            }
            peers.push(peer::ActiveModel {
                id: Set(id),
                user_id: Set(owner),
                group_id: Set(group),
                status: Set(status),
                ..Default::default()
            });
        }
    }
    for batch in peers.chunks(100) {
        peer::Entity::insert_many(batch.iter().cloned())
            .exec(&state.db)
            .await
            .unwrap();
    }
    let router = crate::http::router::build(state.clone());
    for (query, expected) in [("owned", owned), ("accessible&accessible=", accessible)] {
        let mut ids = Vec::new();
        for page in 1..=expected.len().div_ceil(100) + 1 {
            let path = format!("/api/peers?scope={query}&status=1&current={page}&pageSize=100");
            let request = Request::builder()
                .uri(path)
                .header("authorization", "Bearer token-2")
                .body(Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["current"], page);
            assert_eq!(body["total"], expected.len());
            let rows = body["data"].as_array().unwrap();
            assert_eq!(rows.len(), (expected.len() - ids.len()).min(100));
            for row in rows {
                let id = row["id"].as_str().unwrap();
                let mine = id.starts_with("mine-");
                assert_eq!(row["owned"], mine);
                assert_eq!(row.get("preference").is_some(), mine);
                assert_eq!(row.get("owner_guid").is_some(), mine);
                ids.push(id.to_owned());
            }
        }
        assert_eq!(ids, expected);
    }
}

#[tokio::test]
async fn personal_inventory_finds_the_displayed_alias_and_the_original_device_alias() {
    let state = fixture().await;
    for (id, owner) in [("mine", 2), ("theirs", 1)] {
        peer::ActiveModel {
            id: Set(id.into()),
            user_id: Set(owner),
            alias: Set("original".into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    for (id, owner, alias) in [
        ("mine", 2, "former"),
        ("mine", 2, "Front desk"),
        ("mine", 2, "   "),
        ("mine", 1, "other"),
        ("theirs", 2, "Front desk"),
    ] {
        address_book::ActiveModel {
            user_id: Set(owner),
            id: Set(id.into()),
            alias: Set(alias.into()),
            tags: Set(json!([])),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    for (alias, count) in [("desk", 1), ("original", 1), ("former", 0), ("other", 0)] {
        let path = format!("/api/admin/my/peer/list?alias={alias}&page_size=1");
        let (_, result) = json_request(&state, "GET", &path, Value::Null, Some("token-2")).await;
        assert_eq!(result["data"]["total"], count, "{result}");
        if count == 1 {
            assert_eq!(result["data"]["list"][0]["id"], "mine");
            assert_eq!(result["data"]["list"][0]["alias"], "Front desk");
            assert_eq!(
                result["data"]["list"][0]["preference"],
                json!({"favorite":false,"alias":"","version":0})
            );
        }
    }
    let mine = services::peer::find_by_id(&state.db, "mine")
        .await
        .unwrap()
        .unwrap();
    let preferred = entity::device_preference::ActiveModel {
        user_id: Set(2),
        peer_row_id: Set(mine.row_id),
        alias: Set("Preferred".into()),
        note: Set(String::new()),
        tags: Set(json!([])),
        favorite: Set(true),
        version: Set(1),
        updated_at: Set(chrono::Utc::now().naive_utc()),
    }
    .insert(&state.db)
    .await
    .unwrap();
    for (alias, count) in [("Preferred", 1), ("original", 1), ("desk", 0)] {
        let path = format!("/api/admin/my/peer/list?alias={alias}&page_size=1");
        let (_, result) = json_request(&state, "GET", &path, Value::Null, Some("token-2")).await;
        assert_eq!(result["data"]["total"], count, "{result}");
        if count == 1 {
            assert_eq!(result["data"]["list"][0]["alias"], "Preferred");
            assert_eq!(
                result["data"]["list"][0]["preference"],
                json!({"favorite":true,"alias":"Preferred","version":1})
            );
        }
    }
    let mut cleared: entity::device_preference::ActiveModel = preferred.into();
    cleared.alias = Set(String::new());
    cleared.version = Set(2);
    cleared.update(&state.db).await.unwrap();
    for (alias, count) in [("Preferred", 0), ("original", 1), ("desk", 0)] {
        let path = format!("/api/admin/my/peer/list?alias={alias}&page_size=1");
        let (_, result) = json_request(&state, "GET", &path, Value::Null, Some("token-2")).await;
        assert_eq!(result["data"]["total"], count, "{result}");
        if count == 1 {
            assert_eq!(result["data"]["list"][0]["alias"], "original");
            assert_eq!(
                result["data"]["list"][0]["preference"],
                json!({"favorite":true,"alias":"","version":2})
            );
        }
    }
}

#[tokio::test]
async fn device_group_presence_is_opt_in_and_only_counts_matching_groups() {
    let state = fixture().await;
    let now = chrono::Utc::now().timestamp();
    state
        .db
        .execute_unprepared(&format!(
            "INSERT INTO device_groups (id, name) VALUES
             (1, 'Lab!_100% West'), (2, 'Other'), (3, 'LabXa100z East');
         INSERT INTO peers (id, group_id, last_online_time, status) VALUES
             ('live', 1, {now}, 1), ('offline', 1, {}, 1), ('stale', 1, 1, 2),
             ('missing', 1, 0, 1), ('other', 2, {now}, 2)",
            now - 3600
        ))
        .await
        .unwrap();
    let path = "/api/admin/device_group/list";
    let url = format!("{path}?include_presence=true&name=Lab");
    let (_, denied) = json_request(&state, "GET", &url, Value::Null, Some("token-2")).await;
    assert_eq!(denied["code"], crate::http::response::CODE_NO_ACCESS);
    let admin = Some("token-3");
    let (_, body) = json_request(&state, "GET", &url, Value::Null, admin).await;
    let page = &body["data"];
    assert_eq!(page["total"], 2, "{body}");
    assert!(page["as_of"].as_i64().is_some_and(|at| at >= now));
    assert_eq!(page["list"][0]["id"], 1);
    assert_eq!(
        page["list"][0]["presence"],
        json!({
            "devices":4, "online_devices":1, "offline_devices":2,
            "no_heartbeat_devices":1, "stale_devices":1, "disabled_devices":1
        })
    );
    let next = format!("{url}&page=2&page_size=1");
    let (_, body) = json_request(&state, "GET", &next, Value::Null, admin).await;
    assert_eq!(body["data"]["total"], 2);
    let empty = &body["data"]["list"][0];
    assert_eq!(empty["id"], 3);
    assert_eq!(
        empty["presence"],
        json!({
            "devices":0, "online_devices":0, "offline_devices":0,
            "no_heartbeat_devices":0, "stale_devices":0, "disabled_devices":0
        })
    );

    // Legacy selectors and empty result pages must not query peers.
    state
        .db
        .execute_unprepared("DROP TABLE peers")
        .await
        .unwrap();
    for (suffix, total) in [
        ("", 3),
        ("?name=%20&include_presence=false", 3),
        ("?name=%20%25%20", 1),
        ("?name=_", 1),
        ("?name=%21", 1),
    ] {
        let url = format!("{path}{suffix}");
        let (_, body) = json_request(&state, "GET", &url, Value::Null, admin).await;
        assert_eq!(body["data"]["total"], total, "{url}: {body}");
        assert!(body["data"].get("as_of").is_none());
        assert!(body["data"]["list"][0].get("presence").is_none());
    }
    let missing = format!("{path}?include_presence=true&name=absent");
    let (_, body) = json_request(&state, "GET", &missing, Value::Null, admin).await;
    assert_eq!(body["data"]["list"], json!([]));
    assert!(body["data"]["as_of"].is_i64());
    let (_, failed) = json_request(&state, "GET", &url, Value::Null, admin).await;
    assert_eq!(failed["code"], 101);
}

#[tokio::test]
async fn script_device_pages_preserve_literal_filters_and_unassigned_devices() {
    let state = fixture().await;
    script(&state, "POST", USERS, json!({"name":"Team"})).await;
    script(&state, "POST", DEVICES, json!({"name":"Lab_1"})).await;
    for (id, host, group) in [
        ("comp-01", "Desk_2", 1),
        ("comp-02", "Desk_2", 1),
        ("comp%a", "DeskX2", 0),
    ] {
        peer::ActiveModel {
            id: Set(id.into()),
            username: Set("Alice".into()),
            hostname: Set(host.into()),
            group_id: Set(group),
            user_id: Set(group),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
    }
    let page = script(
        &state,
        "GET",
        "/api/devices?id=comp-&device_name=%25Desk_2%25&device_username=Alice&user_name=user-1&group_name=Team&device_group_name=Lab_1&current=2&pageSize=1",
        Value::Null,
    )
    .await;
    assert_eq!(page["total"], 2, "{page}");
    assert_eq!(page["data"][0]["id"], "comp-01");
    assert_eq!(page["data"][0]["user_name"], "user-1");
    assert_eq!(page["data"][0]["group_name"], "Team");
    assert_eq!(page["data"][0]["device_group_name"], "Lab_1");
    for (query, total) in [
        ("device_name=Desk_2", 2),
        ("device_name=desk_2", 0),
        ("id=comp%25a", 1),
        ("group_name=Te", 0),
        ("device_group_name=%25ab%25", 2),
        ("user_name=-&group_name=-", 1),
        ("device_group_name=-", 2),
        ("device_group_name=%25", 4),
    ] {
        let page = script(&state, "GET", &format!("/api/devices?{query}"), Value::Null).await;
        assert_eq!(page["total"], total, "{query}: {page}");
    }
}

#[tokio::test]
async fn script_shared_address_book_names_and_unsupported_shared_passwords_are_explicit() {
    let state = fixture().await;
    for bad in ["3-3-invalid", "3-3-1-extra"] {
        let (status, _) = json_request(
            &state,
            "GET",
            &format!("/api/ab/peers?ab={bad}"),
            Value::Null,
            Some("token-3"),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let add = "/api/ab/shared/add";
    let book = script(&state, "POST", add, json!({"name":"Team","note":null})).await;
    script(&state, "POST", add, json!({"name":"Team two"})).await;
    for (method, path) in [("POST", add), ("PUT", "/api/ab/shared/update/profile")] {
        let (status,_) = json_request(&state,method,path,json!({
            "guid": book["guid"],"name":"Unexpected","info":{"password":"unsupported-test-value"}
        }),Some("token-3")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let exact = script(
        &state,
        "GET",
        "/api/ab/shared/profiles?name=Team",
        Value::Null,
    )
    .await;
    assert_eq!(exact["total"], 1);
    assert_eq!(exact["data"][0]["guid"], book["guid"]);
    let second = script(
        &state,
        "GET",
        "/api/ab/shared/profiles?name=%25eam%25&current=2&pageSize=1",
        Value::Null,
    )
    .await;
    assert_eq!(second["total"], 2);
    assert_eq!(second["data"][0]["name"], "Team two");
    let (_, other) = json_request(
        &state,
        "GET",
        "/api/ab/shared/profiles",
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(other["total"], 0);
}

async fn script(state: &AppState, method: &str, path: &str, input: Value) -> Value {
    let (status, result) = json_request(state, method, path, input, Some("token-3")).await;
    assert_eq!(status, StatusCode::OK, "{method} {path}: {result}");
    result
}

#[tokio::test]
async fn shared_book_rules_transfer_and_batch_deletion_keep_entries_together() {
    let state = fixture().await;
    script(&state, "POST", USERS, json!({"name":"Owners"})).await;
    script(&state, "POST", USERS, json!({"name":"Editors"})).await;
    let create = "/api/ab/shared/add";
    let (_, first) = json_request(
        &state,
        "POST",
        create,
        json!({"name":"First"}),
        Some("token-1"),
    )
    .await;
    let (_, second) = json_request(
        &state,
        "POST",
        create,
        json!({"name":"Second"}),
        Some("token-2"),
    )
    .await;
    let first = first["guid"].as_str().unwrap();
    let second = second["guid"].as_str().unwrap();
    let rule = "/api/ab/rule";
    for input in [
        json!({"guid":first,"rule":1}),
        json!({"guid":first,"group":"Editors","rule":2}),
    ] {
        let (status, _) = json_request(&state, "POST", rule, input, Some("token-1")).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (_, profile) = json_request(
        &state,
        "GET",
        &format!("/api/ab/shared/profile?ab={first}"),
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(profile["rule"], 2);
    let mutate = |method: &'static str, path: String, input: Value, actor: i32| {
        let state = state.clone();
        async move {
            crate::http::router::build(state)
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .header("authorization", format!("Bearer token-{actor}"))
                        .header("content-type", "application/json")
                        .body(Body::from(input.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status()
        }
    };
    assert_eq!(
        mutate(
            "POST",
            format!("/api/ab/tag/add/{first}"),
            json!({"name":"Lab","color":4294967295_u64}),
            2
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        mutate(
            "POST",
            format!("/api/ab/peer/add/{first}"),
            json!({"id":"device-1","tags":["Lab"],"alias":"Example","note":"test"}),
            2
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        mutate("DELETE", "/api/ab/shared".into(), json!([first, second]), 1).await,
        StatusCode::BAD_REQUEST
    );
    let (_, peers) = json_request(
        &state,
        "GET",
        &format!("/api/ab/peers?ab={first}&alias=Ex"),
        Value::Null,
        Some("token-1"),
    )
    .await;
    assert_eq!(peers["total"], 1);
    assert_eq!(peers["data"][0]["tags"], json!(["Lab"]));
    assert_eq!(
        mutate(
            "PUT",
            "/api/ab/shared/update/profile".into(),
            json!({"guid":first,"owner":"user-2"}),
            1
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    let updated = script(
        &state,
        "PUT",
        "/api/ab/shared/update/profile",
        json!({"guid":first,"owner":"user-2","note":"Transferred"}),
    )
    .await;
    let current = updated["guid"].as_str().unwrap();
    assert_ne!(first, current);
    let (status, _) = json_request(
        &state,
        "GET",
        &format!("/api/ab/peers?ab={first}"),
        Value::Null,
        Some("token-1"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, tags) = json_request(
        &state,
        "GET",
        &format!("/api/ab/tags/{current}"),
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(tags[0]["name"], "Lab");
    let (_, readers) = json_request(
        &state,
        "GET",
        &format!("/api/ab/shared/profile?ab={current}"),
        Value::Null,
        Some("token-1"),
    )
    .await;
    assert_eq!(readers["rule"], 1);
    assert_eq!(readers["note"], "Transferred");
    assert_eq!(
        mutate(
            "PUT",
            format!("/api/ab/peer/update/{current}"),
            json!({"id":"device-1","alias":"No"}),
            1
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        mutate(
            "DELETE",
            "/api/ab/shared".into(),
            json!([current, second]),
            2
        )
        .await,
        StatusCode::OK
    );
    let (_, remaining) = json_request(
        &state,
        "GET",
        "/api/ab/shared/profiles",
        Value::Null,
        Some("token-2"),
    )
    .await;
    assert_eq!(remaining["total"], 0);
    assert!(entity::tag::Entity::find()
        .all(&state.db)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn script_group_edits_keep_name_note_and_grants_consistent() {
    let state = fixture().await;
    let first = script(
        &state,
        "POST",
        USERS,
        json!({"name":"Owners","note":"Initial"}),
    )
    .await;
    let second = script(
        &state,
        "POST",
        USERS,
        json!({"name":"Helpers","allowed_outgoings":[{"type":0,"name":"Owners"}]}),
    )
    .await;
    assert!(allowed(&state, "token-2", "device-1").await);
    let path = format!("{USERS}/{}", first["guid"].as_str().unwrap());
    script(&state, "PATCH", &path, json!({"note":"Edited"})).await;
    let row = script(&state, "GET", "/api/user-groups?name=Owners", Value::Null).await;
    let row = &row["data"][0];
    assert_eq!(row["note"], "Edited");
    assert_eq!(
        row["allowed_incomings"],
        json!([{"type":0,"name":"Helpers"}])
    );
    for invalid in [
        json!({"name":"Helpers"}),
        json!({"name":"   "}),
        json!({"name":"Renamed","note":"Wrong","allowed_incomings":[{"type":2,"name":"missing"}]}),
    ] {
        let (status, _) = json_request(&state, "PATCH", &path, invalid, Some("token-3")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let unchanged = script(&state, "GET", "/api/user-groups?name=Owners", Value::Null).await;
    assert_eq!(&unchanged["data"][0], row);
    script(&state, "PATCH", &path, json!({"allowed_incomings":[]})).await;
    assert!(!allowed(&state, "token-2", "device-1").await);
    let device = script(
        &state,
        "POST",
        DEVICES,
        json!({
            "name":"Lab","note":"Restricted","allowed_incomings":[{"type":2,"name":"user-2"}]
        }),
    )
    .await;
    let lab = format!("{DEVICES}/{}", device["guid"].as_str().unwrap());
    script(&state, "POST", &lab, json!(["device-1"])).await;
    assert!(allowed(&state, "token-2", "device-1").await);
    script(
        &state,
        "PATCH",
        &lab,
        json!({"note":"","allowed_incomings":[]}),
    )
    .await;
    assert!(!allowed(&state, "token-2", "device-1").await);
    script(
        &state,
        "PATCH",
        &format!("{USERS}/{}", second["guid"].as_str().unwrap()),
        json!({"allowed_outgoings":[{"type":1,"name":"Lab"}]}),
    )
    .await;
    let labs = script(&state, "GET", DEVICES, Value::Null).await;
    assert_eq!(labs["data"][0]["note"], "");
    assert_eq!(labs["data"][0]["name"], "Lab");
    assert_eq!(
        labs["data"][0]["allowed_incomings"],
        json!([{"type":0,"name":"Helpers"}])
    );
    assert!(allowed(&state, "token-2", "device-1").await);
    script(
        &state,
        "DELETE",
        &format!("{lab}/devices"),
        json!(["device-1"]),
    )
    .await;
    assert!(!allowed(&state, "token-2", "device-1").await);
}

#[tokio::test]
async fn script_membership_filters_run_before_pagination_and_batch_updates_roll_back() {
    let state = fixture().await;
    script(&state, "POST", USERS, json!({"name":"Team Beta"})).await;
    script(&state, "POST", USERS, json!({"name":"Team"})).await;
    let exact = "/api/users?group_name=Team&current=1&pageSize=1";
    let members = script(&state, "GET", exact, Value::Null).await;
    assert_eq!(members["total"], 1);
    assert_eq!(members["data"][0]["name"], "user-2");
    let (status, _) = json_request(
        &state,
        "POST",
        "/api/user-groups/2",
        json!(["1", "999"]),
        Some("token-3"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(script(&state, "GET", exact, Value::Null).await["total"], 1);
    script(&state, "POST", "/api/user-groups/2", json!(["1"])).await;
    let second = script(
        &state,
        "GET",
        "/api/users?group_name=%25eam%25&current=2&pageSize=1",
        Value::Null,
    )
    .await;
    assert_eq!(second["total"], 2);
    assert_eq!(second["data"][0]["name"], "user-2");
    let (_, member) = json_request(&state, "GET", exact, Value::Null, Some("token-1")).await;
    assert_eq!(member["total"], 1, "{member}");
    assert_eq!(member["data"][0]["name"], "user-1");
}
