//! The script and Console transports share role operations and authorization.

use axum::{
    extract::{Extension, FromRequestParts, MatchedPath, Path, Query, State},
    http::{request::Parts, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, put},
    Json, Router,
};
use entity::{group, user};
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, JoinType, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{
    api::{request_public_base, PageQuery},
    middleware::{AdminUser, RustClientUser},
    payloads::UserPayload,
    response as resp,
    security_audit::AuditContext,
};
use crate::{
    services::{
        self,
        pro_roles::{self, Change, Error, Kind, Operation, Search},
    },
    state::AppState,
};

pub(super) fn routes() -> Router<AppState> {
    let shared = |base: &str| {
        Router::new()
            .route(base, get(list).post(create).delete(remove))
            .route(&format!("{base}/:guid"), get(detail).put(update))
            .route(
                &format!("{base}/:guid/users"),
                get(members).post(assign).delete(remove_users),
            )
    };
    shared("/api/admin-roles")
        .layer(Extension(Kind::Admin))
        .merge(
            shared("/api/control-roles")
                .route("/api/control-roles/enable", put(enable))
                .route("/api/control-roles/users", delete(remove_control_users))
                .layer(Extension(Kind::Control)),
        )
}

struct RoleAdmin {
    id: i32,
    console: bool,
}

#[async_trait::async_trait]
impl FromRequestParts<AppState> for RoleAdmin {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if parts.headers.contains_key("api-token") && !parts.headers.contains_key("authorization") {
            let admin = AdminUser::from_request_parts(parts, state).await?;
            return Ok(Self {
                id: admin.user.id,
                console: true,
            });
        }
        let actor = RustClientUser::from_request_parts(parts, state).await?;
        let read_control = parts.method == Method::GET
            && matches!(
                parts
                    .extensions
                    .get::<MatchedPath>()
                    .map(MatchedPath::as_str),
                Some("/api/control-roles" | "/api/control-roles/:guid")
            );
        if !actor.user.is_admin()
            && !(read_control && global_access(state, &actor, pro_roles::CONTROL_ROLE_VIEW).await)
        {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({"error":"Permission denied"})),
            )
                .into_response());
        }
        Ok(Self {
            id: actor.user.id,
            console: false,
        })
    }
}

pub(super) async fn global_access(
    state: &AppState,
    actor: &RustClientUser,
    permission: u16,
) -> bool {
    match pro_roles::scope(&state.db, &actor.user, permission).await {
        Ok(scope) => scope.is_some_and(|scope| scope.global),
        Err(error) => {
            tracing::warn!(%error, "Unable to read role permissions");
            false
        }
    }
}

impl RoleAdmin {
    fn respond<T: Serialize>(&self, result: Result<T, Error>) -> Response {
        let response = match result {
            Ok(value) if self.console => resp::success(value),
            Ok(value) => Json(value).into_response(),
            Err(err) => {
                let message = match err {
                    Error::Invalid(msg) => msg,
                    Error::Database(error) => {
                        tracing::warn!(%error, "Role operation failed");
                        "Unable to complete role operation"
                    }
                };
                if self.console {
                    resp::fail(101, message)
                } else {
                    resp::error(message)
                }
            }
        };
        resp::no_store(response)
    }
}

async fn list(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Query(q): Query<Search>,
) -> Response {
    actor.respond(pro_roles::list(&state.db, kind, q).await)
}

async fn detail(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Path(guid): Path<String>,
) -> Response {
    actor.respond(pro_roles::detail(&state.db, kind, &guid).await)
}

async fn create(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Json(form): Json<Change>,
) -> Response {
    actor.respond(pro_roles::save(&state.db, actor.id, kind, None, form).await)
}

async fn update(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Path(guid): Path<String>,
    Json(form): Json<Change>,
) -> Response {
    actor.respond(pro_roles::save(&state.db, actor.id, kind, Some(&guid), form).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    guids: Vec<String>,
}

async fn remove(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Json(form): Json<Remove>,
) -> Response {
    actor.respond(
        pro_roles::change_roles(&state.db, actor.id, kind, form.guids, Operation::Delete).await,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enable {
    guids: Vec<String>,
    disable: bool,
}

async fn enable(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Json(form): Json<Enable>,
) -> Response {
    actor.respond(
        pro_roles::change_roles(
            &state.db,
            actor.id,
            Kind::Control,
            form.guids,
            Operation::Enable(!form.disable),
        )
        .await,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Members {
    users: Option<Vec<String>>,
    user_guids: Option<Vec<String>>,
}

impl Members {
    fn ids(self, kind: Kind) -> Result<Vec<i32>, Error> {
        let values = match (kind, self.users, self.user_guids) {
            (Kind::Admin, Some(v), None) | (Kind::Control, None, Some(v)) => v,
            _ => {
                return Err(Error::Invalid(
                    "Supply users for admin roles or user_guids for control roles",
                ))
            }
        };
        let mut ids = values
            .into_iter()
            .map(|s| {
                s.parse::<i32>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or(Error::Invalid("Invalid user GUID"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }
}

async fn change_members(
    state: AppState,
    actor: RoleAdmin,
    kind: Kind,
    audit: AuditContext,
    guid: Option<&str>,
    remove: bool,
    form: Members,
) -> Response {
    let ids = match form.ids(kind) {
        Ok(ids) => ids,
        Err(err) => return actor.respond::<()>(Err(err)),
    };
    if let [id] = ids.as_slice() {
        audit.subject(*id);
    }
    actor.respond(pro_roles::change_members(&state.db, actor.id, kind, guid, remove, &ids).await)
}

async fn assign(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    audit: AuditContext,
    Path(guid): Path<String>,
    Json(form): Json<Members>,
) -> Response {
    change_members(state, actor, kind, audit, Some(&guid), false, form).await
}

async fn remove_users(
    State(state): State<AppState>,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    audit: AuditContext,
    Path(guid): Path<String>,
    Json(form): Json<Members>,
) -> Response {
    change_members(state, actor, kind, audit, Some(&guid), true, form).await
}

async fn remove_control_users(
    State(state): State<AppState>,
    actor: RoleAdmin,
    audit: AuditContext,
    Json(form): Json<Members>,
) -> Response {
    change_members(state, actor, Kind::Control, audit, None, true, form).await
}

async fn members(
    State(state): State<AppState>,
    headers: HeaderMap,
    actor: RoleAdmin,
    Extension(kind): Extension<Kind>,
    Path(guid): Path<String>,
    Query(q): Query<PageQuery>,
) -> Response {
    actor.respond(member_page(&state, &headers, Some((kind, &guid)), None, &q).await)
}

pub(super) async fn directory(
    state: &AppState,
    headers: &HeaderMap,
    actor: &RustClientUser,
    q: &PageQuery,
) -> Option<Response> {
    let membership_filter = q.admin_role_guid.is_some() || q.control_role_guid.is_some();
    if membership_filter && !actor.user.is_admin() {
        return Some(resp::error("Permission denied"));
    }
    let scope = if actor.user.is_admin() {
        if !membership_filter && q.name.is_none() && q.group_name.is_none() {
            return None;
        }
        None
    } else {
        if q.accessible.is_some() {
            return None;
        }
        match pro_roles::scope(&state.db, &actor.user, pro_roles::USER_VIEW).await {
            Ok(Some(scope)) => Some(scope),
            Ok(None) => return None,
            Err(error) => {
                tracing::warn!(%error, "Unable to read user directory scope");
                return Some(resp::error("Unable to read user directory"));
            }
        }
    };
    let role = match (q.admin_role_guid.as_deref(), q.control_role_guid.as_deref()) {
        (Some(guid), None) => Some((Kind::Admin, guid)),
        (None, Some(guid)) => Some((Kind::Control, guid)),
        (None, None) => None,
        _ => return Some(resp::error("Specify exactly one role")),
    };
    Some(
        RoleAdmin {
            id: actor.user.id,
            console: false,
        }
        .respond(member_page(state, headers, role, scope, q).await),
    )
}

#[derive(FromQueryResult)]
struct MemberRow {
    #[sea_orm(nested)]
    account: user::Model,
    group_name: Option<String>,
}

async fn member_page(
    state: &AppState,
    headers: &HeaderMap,
    role: Option<(Kind, &str)>,
    scope: Option<pro_roles::Scope>,
    q: &PageQuery,
) -> Result<Value, Error> {
    let (page, size) =
        services::paginate(q.page.unwrap_or_default(), q.page_size.unwrap_or_default());
    let mut query = user::Entity::find()
        .join(
            JoinType::LeftJoin,
            user::Entity::belongs_to(group::Entity)
                .from(user::Column::GroupId)
                .to(group::Column::Id)
                .into(),
        )
        .column_as(group::Column::Name, "group_name");
    if let Some((kind, guid)) = role {
        let ids = pro_roles::members(&state.db, kind, guid).await?;
        query = query.filter(user::Column::Id.is_in(ids));
    }
    if let Some(scope) = &scope {
        query = query.filter(
            Condition::any()
                .add(user::Column::IsAdmin.eq(false))
                .add(user::Column::IsAdmin.is_null()),
        );
        if !scope.global {
            let mut allowed =
                Condition::any().add(user::Column::GroupId.is_in(scope.groups.iter().copied()));
            if let Some(id) = scope.owner {
                allowed = allowed.add(user::Column::Id.eq(id));
            }
            query = query.filter(allowed);
        }
    }
    if let Some(status) = q.status {
        query = query.filter(user::Column::Status.eq(status));
    }
    if let Some(name) = q
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        query = query.filter(if name.contains('%') {
            user::Column::Username.like(name)
        } else if role.is_some() {
            user::Column::Username.contains(name)
        } else {
            user::Column::Username.eq(name)
        });
    }
    if let Some(name) = q
        .group_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        query = match name {
            "-" => query.filter(
                Condition::any()
                    .add(group::Column::Name.is_null())
                    .add(group::Column::Name.eq("")),
            ),
            _ if name.contains('%') => query.filter(group::Column::Name.like(name)),
            _ => query.filter(group::Column::Name.eq(name)),
        };
    }
    let total = query.clone().count(&state.db).await?;
    let base = request_public_base(headers, state);
    let data = query
        .order_by_asc(user::Column::Id)
        .offset((page - 1) * size)
        .limit(size)
        .into_model::<MemberRow>()
        .all(&state.db)
        .await?
        .into_iter()
        .map(|member| {
            let mut payload = UserPayload::from_user_with_avatar_base(&member.account, &base);
            payload.group_name = member.group_name.unwrap_or_default();
            if scope.is_some() {
                payload.email.clear();
                payload.info.clear();
            } else {
                payload.note = member.account.remark;
            }
            payload
        })
        .collect::<Vec<_>>();
    Ok(json!({"total": total, "data": data}))
}
