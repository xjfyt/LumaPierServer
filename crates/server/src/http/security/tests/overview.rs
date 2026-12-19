use super::*;
use crate::http::response::{CODE_NEED_LOGIN, CODE_NO_ACCESS};

async fn overview_fixture() -> AppState {
    let state = fixture().await;
    let schema = Schema::new(DbBackend::Sqlite);
    let table = schema.create_table_from_entity(entity::audit_file::Entity);
    state
        .db
        .execute(DbBackend::Sqlite.build(&table))
        .await
        .unwrap();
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
        let totals = &body["data"]["totals"];
        assert_eq!(totals["no_heartbeat_devices"], 1);
        assert_eq!(totals["ungrouped_devices"], 1);
        for name in [
            "online_devices",
            "offline_devices",
            "stale_devices",
            "disabled_devices",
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
