use super::*;
use crate::http::response::{CODE_NEED_LOGIN, CODE_NO_ACCESS};

async fn overview_fixture() -> AppState {
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    for table in [
        schema.create_table_from_entity(entity::audit_file::Entity),
        schema.create_table_from_entity(entity::audit_alarm::Entity),
    ] {
        state
            .db
            .execute(DbBackend::Sqlite.build(&table))
            .await
            .unwrap();
    }
    state
}

#[tokio::test]
async fn overview_requires_admin_and_limits_requested_calendar_days() {
    let state = overview_fixture().await;
    entity::system_setting::ActiveModel {
        key: Set("console_role:2".into()),
        value: Set(json!({"role":"audit_reader"}).to_string()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .unwrap();
    let path = "/api/admin/overview";
    for (token, denied) in [
        (None, CODE_NEED_LOGIN),
        (Some("token-1"), CODE_NO_ACCESS),
        (Some("token-2"), CODE_NO_ACCESS),
    ] {
        let (_, body) = json_request(&state, "GET", path, json!(null), token).await;
        assert_eq!(body["code"], denied, "{body}");
        assert!(body["data"].is_null());
    }

    for (query, count) in [("", 7), ("?days=7", 7), ("?days=30", 30)] {
        let (_, body) = json_request(
            &state,
            "GET",
            &format!("{path}{query}"),
            json!(null),
            Some("token-3"),
        )
        .await;
        assert_eq!(body["code"], 0, "{body}");
        assert_eq!(body["data"]["activity"].as_array().unwrap().len(), count);
        let live = body["data"]["desktop_live"].as_object().unwrap();
        assert_eq!(live.len(), 5);
        for name in [
            "online_devices",
            "active_sessions",
            "watch_sessions",
            "used_slots",
            "slot_limit",
        ] {
            assert!(live[name].is_u64(), "{name}");
        }
        let totals = &body["data"]["totals"];
        assert_eq!(totals["no_heartbeat_devices"], 1);
        assert_eq!(totals["ungrouped_devices"], 1);
        for name in [
            "online_devices",
            "offline_devices",
            "stale_devices",
            "disabled_devices",
            "unassigned_devices",
            "pending_admissions",
            "today_alerts",
        ] {
            assert_eq!(totals[name], 0, "{name}");
        }
    }
    for invalid in ["", "0", "31", "all", "7&days=30"] {
        let (_, body) = json_request(
            &state,
            "GET",
            &format!("{path}?days={invalid}"),
            json!(null),
            Some("token-3"),
        )
        .await;
        assert_eq!(body["code"], 101, "{body}");
    }
}

#[tokio::test]
async fn management_totals_and_owner_filters_exclude_private_data() {
    let state = overview_fixture().await;
    state
        .db
        .execute_unprepared(
            "UPDATE peers SET username='local-login', group_id=6 WHERE user_id=1;
         INSERT INTO peers (id, user_id, group_id) VALUES
           ('device-2',1,0), ('free',0,6), ('missing-owner',100,0);
         INSERT INTO address_books (id, user_id, alias, tags)
           VALUES ('device-1',1,'personal-only','[]');
         INSERT INTO device_admissions (device_id, uuid, public_key, status, updated_at) VALUES
           ('p','x','x',1,CURRENT_TIMESTAMP),
           ('a','x','x',2,CURRENT_TIMESTAMP),
           ('r','x','x',3,CURRENT_TIMESTAMP);",
        )
        .await
        .unwrap();
    let get = |path, token| json_request(&state, "GET", path, json!(null), Some(token));
    let (_, overview) = get("/api/admin/overview", "token-3").await;
    let totals = &overview["data"]["totals"];
    assert_eq!(totals["users"], 3);
    assert_eq!(totals["admins"], 1);
    assert_eq!(totals["devices"], 4);
    assert_eq!(totals["ungrouped_devices"], 2);
    assert_eq!(totals["unassigned_devices"], 1);
    assert_eq!(totals["pending_admissions"], 1);

    let (_, page) = get(
        "/api/admin/peer/list?owner_id=1&page=1&page_size=1",
        "token-3",
    )
    .await;
    let data = &page["data"];
    assert_eq!(data["total"], 2);
    assert_eq!(data["owner_id"], 1);
    let row = &data["list"][0];
    assert_eq!(row["owner_id"], 1);
    assert_eq!(row["owner_name"], "user-1");
    assert_eq!(row["username"], "local-login");
    assert!(row.get("preference").is_none());
    let (_, page) = get("/api/admin/peer/list?owner_id=0&group_id=6", "token-3").await;
    assert_eq!(page["data"]["total"], 1);
    assert_eq!(page["data"]["owner_id"], 0);
    assert_eq!(page["data"]["list"][0]["id"], "free");
    assert_eq!(page["data"]["list"][0]["owner_name"], "");
    let (_, page) = get("/api/admin/peer/list?owner_id=100", "token-3").await;
    assert_eq!(page["data"]["list"][0]["owner_name"], "");
    assert_eq!(page["data"]["list"][0]["owner_id"], 100);
    let (_, page) = get(
        "/api/admin/peer/list?owner_id=1&alias=personal-only",
        "token-3",
    )
    .await;
    assert_eq!(page["data"]["total"], 0);
    assert_eq!(page["data"]["owner_id"], 1);
    let (_, page) = get("/api/admin/my/peer/list", "token-1").await;
    assert_eq!(page["data"]["total"], 2);
    assert!(page["data"]["list"][0].get("owner_name").is_none());
    assert!(page["data"]["list"][0].get("owner_id").is_none());
    for (path, token) in [
        ("/api/admin/my/peer/list?owner_id=0", "token-1"),
        ("/api/admin/my/peer/accessible/list?owner_id=1", "token-1"),
        ("/api/admin/peer/list?owner_id=-1", "token-3"),
    ] {
        let (_, page) = get(path, token).await;
        assert_eq!(page["code"], 101, "{page}");
    }
}

#[tokio::test]
async fn device_admission_filters_status_before_count_and_pagination() {
    let state = fixture().await;
    state
        .db
        .execute_unprepared(
            "INSERT INTO device_admissions (device_id, uuid, public_key, status, updated_at) VALUES
           ('a','x','x',2,CURRENT_TIMESTAMP), ('b','x','x',3,CURRENT_TIMESTAMP),
           ('p-2','x','x',1,CURRENT_TIMESTAMP), ('p-1','x','x',1,CURRENT_TIMESTAMP);",
        )
        .await
        .unwrap();
    for (query, total, first, status) in [
        ("", 4, "a", None),
        ("status=", 4, "a", None),
        (
            "status=pending&page_size=1&page=2",
            2,
            "p-2",
            Some("pending"),
        ),
        ("status=pending&device_id=p-1", 1, "p-1", Some("pending")),
        ("status=approved", 1, "a", Some("approved")),
        ("status=revoked", 1, "b", Some("revoked")),
    ] {
        let path = format!("/api/admin/device-admission/list?{query}");
        let (_, body) = json_request(&state, "GET", &path, json!(null), Some("token-3")).await;
        let page = &body["data"];
        assert_eq!(page["total"], total, "{body}");
        assert_eq!(page["list"][0]["device_id"], first);
        assert_eq!(
            page.get("status").and_then(serde_json::Value::as_str),
            status
        );
        if let Some(status) = status {
            assert_eq!(page["list"][0]["status"], status);
            assert_eq!(page["list"].as_array().unwrap().len(), 1);
        }
    }
    for (token, status, code) in [
        ("token-3", "invalid", 101),
        ("token-1", "pending", CODE_NO_ACCESS),
    ] {
        let path = format!("/api/admin/device-admission/list?status={status}");
        let (_, body) = json_request(&state, "GET", &path, json!(null), Some(token)).await;
        assert_eq!(body["code"], code, "{body}");
    }
}

#[tokio::test]
async fn recent_activity_uses_current_names_and_bounded_audit_details() {
    use chrono::{TimeDelta, Utc};
    use entity::{active_connection, audit_conn, login_log};

    let state = overview_fixture().await;
    let db = &state.db;
    db.execute_unprepared(
        "UPDATE users SET nickname = ' Mira ' WHERE id = 1;
         UPDATE peers SET alias = 'Workshop', hostname = 'desk' WHERE id = 'device-1';
         INSERT INTO peers (id, alias, hostname) VALUES ('source', ' ', 'Support');
         INSERT INTO address_books (id, alias, note, tags)
            VALUES ('device-1', 'private alias', 'private note', '[]');",
    )
    .await
    .unwrap();
    let now = Utc::now().naive_utc();
    let started = now - TimeDelta::seconds(30);
    for id in 1..=7 {
        login_log::ActiveModel {
            user_id: Set(match id {
                7 => 1,
                6 => 2,
                _ => 99,
            }),
            created_at: Set(Some(started)),
            uuid: Set("private login UUID".into()),
            ..Default::default()
        }
        .insert(db)
        .await
        .unwrap();
        audit_conn::ActiveModel {
            conn_id: Set(id),
            peer_id: Set(if id == 5 { "Device-1" } else { "device-1" }.into()),
            from_peer: Set("source".into()),
            from_name: Set("private historical name".into()),
            uuid: Set("private connection UUID".into()),
            note: Set("private audit note".into()),
            created_at: Set(Some(started)),
            close_time: Set(if id == 7 {
                now.and_utc().timestamp()
            } else {
                0
            }),
            ..Default::default()
        }
        .insert(db)
        .await
        .unwrap();
    }
    login_log::ActiveModel {
        user_id: Set(3),
        is_deleted: Set(1),
        created_at: Set(Some(started)),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    active_connection::ActiveModel {
        conn_id: Set(6),
        peer_id: Set("device-1".into()),
        uuid: Set("private connection UUID".into()),
        updated_at: Set(Some(now)),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let response = crate::http::router::build(state)
        .oneshot(
            Request::builder()
                .uri("/api/admin/overview")
                .header("api-token", "token-3")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 16_384).await.unwrap()).unwrap();
    let data = &body["data"];
    assert!(!data.to_string().contains("private"));
    for kind in ["recent_logins", "recent_connections"] {
        let rows = data[kind].as_array().unwrap();
        let ids: Vec<_> = rows.iter().map(|row| row["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, [7, 6, 5, 4, 3, 2]);
    }
    let logins = &data["recent_logins"];
    assert_eq!(data["totals"]["login_logs"], 7);
    assert_eq!(logins[0]["display_name"], "Mira");
    assert_eq!(logins[1]["display_name"], "user-2");
    assert_eq!(logins[2]["display_name"], "");
    let sessions = &data["recent_connections"];
    assert_eq!(sessions[0]["peer_name"], "Workshop");
    assert_eq!(sessions[0]["from_name"], "Support");
    assert_eq!(sessions[0]["end_status"], "closed");
    assert_eq!(sessions[0]["duration_seconds"], 30);
    assert_eq!(sessions[1]["end_status"], "active");
    assert_eq!(sessions[1].get("duration_seconds"), Some(&json!(null)));
    assert_eq!(sessions[2]["end_status"], "unknown");
    assert_eq!(sessions[2]["peer_name"], "");
}
