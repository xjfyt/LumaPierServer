//! GET /api/peers?scope=owned|accessible&current=1&pageSize=100[&exact_id=...].
//!
//! The scope echo lets native clients tell these responses apart from an older
//! server silently ignoring new parameters. A directory entry is never a grant
//! for a session. In particular, the administrator's fleet view, shared-group
//! discovery and address books are separate from these two scopes.
//!
//! `owned` filters on the authenticated user's internal ID even for admins.
//! Disabled devices remain visible unless filtered with `status=1`.
//! `accessible` lists enabled devices (ID length 1–128 bytes) owned by the
//! caller or covered by grants from the caller or their user group to a device
//! group or owner group. Device-group grants can include unassigned devices.
//! Devices of disabled or missing owners are excluded.
//! Both scopes apply a case-sensitive `exact_id` filter before pagination.
//! `owner_guid` and `preference` appear only on owned rows. The integer
//! `row_id` identifies a record within this server, not a permanent device ID.

use super::*;
use sea_orm::ConnectionTrait;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Owned,
    Accessible,
}

#[derive(Serialize)]
struct Device {
    #[serde(flatten)]
    peer: GroupPeerPayload,
    row_id: i32,
    owned: bool,
    online: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_guid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preference: Option<services::device_preferences::Preference>,
}

pub(super) async fn list(
    db: &DatabaseConnection,
    caller: &user::Model,
    query: &PageQuery,
) -> Response {
    if caller.id <= 0 || !caller.is_enabled() || caller.must_change_password {
        return resp::unauthorized();
    }
    let scope = match query.scope.as_deref() {
        Some("owned") if query.accessible.is_none() => Scope::Owned,
        // Older servers only know the accessible flag. Permit clients to
        // include it alongside the explicit scope during the rollout.
        Some("accessible") => Scope::Accessible,
        _ => return resp::error("Invalid device scope"),
    };
    if query
        .exact_id
        .as_ref()
        .is_some_and(|id| id.is_empty() || id.len() > 128)
    {
        return resp::error("Invalid device ID");
    }
    match query_devices(db, caller, scope, query).await {
        Ok(response) => resp::no_store(response),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "Directory unavailable"})),
        )
            .into_response(),
    }
}

async fn query_devices(
    db: &DatabaseConnection,
    caller: &user::Model,
    scope: Scope,
    query: &PageQuery,
) -> Result<Response, DbErr> {
    let mut peers = peer::Entity::find().filter(match scope {
        Scope::Owned => Condition::all().add(peer::Column::UserId.eq(caller.id)),
        Scope::Accessible => services::peer::accessible_devices(db, caller).await?,
    });
    if let Some(id) = query.exact_id.as_deref() {
        peers = peers.filter(services::exact_device_id_eq(
            db.get_database_backend(),
            peer::Column::Id,
            id,
        ));
    }
    if let Some(status) = query.status {
        peers = peers.filter(peer::Column::Status.eq(status));
    }

    let (page, page_size) = services::paginate(
        query.page.unwrap_or(1),
        query.page_size.unwrap_or(10).min(100),
    );
    let total = peers.clone().count(db).await?;
    let peers = peers
        .order_by_asc(peer::Column::RowId)
        .offset((page - 1) * page_size)
        .limit(page_size)
        .all(db)
        .await?;
    let names =
        super::super::admin::device_group_names(db, peers.iter().map(|p| p.group_id)).await?;
    let mut prefs = services::device_preferences::for_owned_peers(db, caller.id, &peers).await?;
    let as_of = Utc::now().timestamp();
    let data: Vec<_> = peers
        .iter()
        .map(|p| {
            let owned = p.user_id == caller.id;
            let username = if owned { caller.username.as_str() } else { "" };
            let group = names
                .get(&p.group_id)
                .map(String::as_str)
                .unwrap_or_default();
            let mut peer = GroupPeerPayload::from_peer(p, username, group);
            let preference = if owned {
                prefs.remove(&p.row_id)
            } else {
                // Explicit access doesn't require the other user's OS login.
                peer.info.username.clear();
                None
            };
            if let Some(pref) = preference.as_ref().filter(|pref| !pref.alias.is_empty()) {
                peer.note.clone_from(&pref.alias);
            }
            Device {
                peer,
                row_id: p.row_id,
                owned,
                online: services::peer::is_online(p, as_of),
                owner_guid: owned.then(|| caller.id.to_string()),
                preference,
            }
        })
        .collect();
    Ok(Json(json!({
        "scope": scope, "total": total, "current": page, "pageSize": page_size,
        "as_of": as_of, "data": data
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::api::deployment_tests::directory_state;
    use sea_orm::ActiveModelTrait;

    async fn request(state: &AppState, caller: &user::Model, q: Value) -> Response {
        group_peers(
            State(state.clone()),
            RustClientUser {
                user: caller.clone(),
                token: String::new(),
            },
            Query(serde_json::from_value(q).unwrap()),
        )
        .await
    }

    async fn read(state: &AppState, caller: &user::Model, q: Value) -> Value {
        let response = request(state, caller, q).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn owner(state: &AppState) -> user::Model {
        services::user::info_by_id(&state.db, 7)
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn owner_scope_and_exact_id_are_applied_before_pagination_even_for_admins() {
        let state = directory_state().await;
        let mut caller = owner(&state).await;
        caller.is_admin = Some(true);
        state
            .db
            .execute_unprepared(
                "UPDATE peers SET last_online_time=strftime('%s','now') WHERE id='own'",
            )
            .await
            .unwrap();
        let body = read(
            &state,
            &caller,
            json!({"scope":"owned","current":2,"pageSize":1}),
        )
        .await;
        assert_eq!(body["scope"], "owned");
        assert_eq!(body["total"], 2);
        let row = &body["data"][0];
        assert_eq!(row["id"], "own");
        assert_eq!(row["online"], true);
        assert_eq!(row["owned"], true);
        assert_eq!(row["owner_guid"], "7");
        assert_eq!(row["preference"]["version"], 0);
        assert!(row["row_id"].as_i64().unwrap() > 0);
        assert!(row.get("pk").is_none());
        for (id, count) in [("own", 1), ("OWN", 0), ("other", 0), ("disabled", 0)] {
            let page = read(
                &state,
                &caller,
                json!({"scope":"owned","status":1,"exact_id":id,"pageSize":500}),
            )
            .await;
            assert_eq!(page["pageSize"], 100);
            assert_eq!(page["total"], count);
            assert_eq!(page["data"].as_array().unwrap().len(), count);
        }
    }

    #[tokio::test]
    async fn shared_group_visibility_is_not_a_grant_and_disabled_owners_stay_hidden() {
        let state = directory_state().await;
        let mut caller = owner(&state).await;
        caller.group_id = 1;
        peer::ActiveModel {
            id: Set("shared".into()),
            group_id: Set(1),
            user_id: Set(9),
            status: Set(1),
            username: Set("private".into()),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .unwrap();
        let change = serde_json::from_value(json!({
            "id":"own", "expected_version":0, "alias":"My desktop", "favorite":true
        }))
        .unwrap();
        services::device_preferences::save(&state.db, caller.id, change)
            .await
            .unwrap();
        let change = serde_json::from_value(json!({
            "id":"shared", "expected_version":0, "alias":"Secret alias"
        }))
        .unwrap();
        services::device_preferences::save(&state.db, 9, change)
            .await
            .unwrap();
        let q = json!({"scope":"accessible","accessible":"","status":1});
        let limited = read(&state, &caller, q.clone()).await;
        assert_eq!(limited["total"], 1);
        assert_eq!(limited["data"][0]["id"], "own");
        assert_eq!(limited["data"][0]["note"], "My desktop");
        assert_eq!(limited["data"][0]["preference"]["favorite"], true);
        assert_eq!(limited["data"][0]["online"], false);
        entity::connection_grant::ActiveModel {
            user_group_id: Set(1),
            device_group_id: Set(1),
        }
        .insert(&state.db)
        .await
        .unwrap();
        let expanded = read(&state, &caller, q).await;
        assert_eq!(expanded["scope"], "accessible");
        assert_eq!(expanded["total"], 3);
        let data = expanded["data"].as_array().unwrap();
        assert_eq!(data[1]["id"], "unowned");
        assert_eq!(data[2]["id"], "shared");
        assert_ne!(data[2]["note"], "Secret alias");
        for row in &data[1..] {
            assert_eq!(row["owned"], false);
            assert_eq!(row["info"]["username"], "");
            assert!(row.get("owner_guid").is_none());
            assert!(row.get("preference").is_none());
        }
    }

    #[tokio::test]
    async fn invalid_scope_cannot_silently_fall_back_to_legacy_directory() {
        let state = directory_state().await;
        let mut caller = owner(&state).await;
        for q in [
            json!({"scope":"unknown"}),
            json!({"scope":"owned","accessible":""}),
            json!({"scope":"owned","exact_id":""}),
            json!({"scope":"owned","exact_id":"机".repeat(43)}),
            json!({"exact_id":"own"}),
        ] {
            let response = request(&state, &caller, q).await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        }
        caller.must_change_password = true;
        let response = request(&state, &caller, json!({"scope":"owned"})).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}
