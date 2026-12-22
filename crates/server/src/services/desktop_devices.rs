//! Account-scoped installation identities for the native LumaPier transport.
//! A code locates a desktop. Neither the code nor the installation label grants access.
use entity::{desktop_device as device, login_log, user, user_token};
use rand::{rngs::OsRng, Rng};
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ColumnTrait, DatabaseConnection, DbErr, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, SqlErr,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("desktop session required")]
    Forbidden,
    #[error("desktop registration required")]
    NotRegistered,
    #[error("invalid preference")]
    Invalid,
    #[error("preference changed")]
    Conflict,
    #[error("desktop storage unavailable")]
    Database(#[from] DbErr),
}

fn safe_label(value: &str) -> bool {
    !value.chars().any(|ch| {
        ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

// Called after authenticated native or scoped desktop login. Bind the
// identity to that exact login. Do not accept owner, name, UUID or platform
// fields from directory requests. The label is only for display.
pub(super) async fn identity(
    db: &impl sea_orm::ConnectionTrait,
    account: &user::Model,
    token: &user_token::Model,
) -> Result<(String, String), Error> {
    use login_log::Column as Log;
    let name = token
        .device_id
        .strip_prefix("lumapier-desktop:")
        .filter(|v| !v.trim().is_empty() && v.len() <= 96 && safe_label(v))
        .ok_or(Error::Forbidden)?;
    let installation = Uuid::parse_str(&token.device_uuid).map_err(|_| Error::Forbidden)?;
    if account.id != token.user_id
        || account.must_change_password
        || installation.get_version_num() != 4
        || installation.get_variant() != uuid::Variant::RFC4122
        || installation.to_string() != token.device_uuid
    {
        return Err(Error::Forbidden);
    }
    let platform = login_log::Entity::find()
        .filter(Log::UserId.eq(account.id))
        .filter(Log::UserTokenId.eq(token.id))
        .filter(Log::Client.eq(login_log::CLIENT_NATIVE))
        .filter(Log::DeviceId.eq(&token.device_id))
        .filter(Log::Uuid.eq(&token.device_uuid))
        .select_only()
        .column(Log::Platform)
        .into_tuple::<String>()
        .one(db)
        .await?
        .filter(|os| matches!(os.as_str(), "Windows" | "macOS" | "Linux"))
        .ok_or(Error::Forbidden)?;
    Ok((name.trim().to_owned(), platform))
}

fn installation(token: &user_token::Model) -> sea_orm::Select<device::Entity> {
    device::Entity::find()
        .filter(device::Column::UserId.eq(token.user_id))
        .filter(device::Column::Installation.eq(&token.device_uuid))
}

pub(crate) async fn current(
    db: &DatabaseConnection,
    account: &user::Model,
    token: &user_token::Model,
) -> Result<String, Error> {
    identity(db, account, token).await?;
    installation(token)
        .select_only()
        .column(device::Column::Code)
        .into_tuple::<String>()
        .one(db)
        .await?
        .ok_or(Error::NotRegistered)
}

pub(crate) async fn register(
    db: &DatabaseConnection,
    account: &user::Model,
    token: &user_token::Model,
) -> Result<String, Error> {
    let (name, platform) = identity(db, account, token).await?;
    // Separate unique indexes serialize concurrent first registration and
    // handle a generated code already taken by a different installation.
    for _ in 0..8 {
        if let Some(row) = installation(token).one(db).await? {
            if row.name != name || row.platform != platform {
                device::ActiveModel {
                    row_id: Set(row.row_id),
                    name: Set(name),
                    platform: Set(platform),
                    ..Default::default()
                }
                .update(db)
                .await?;
            }
            return Ok(row.code);
        }
        let code = OsRng
            .gen_range(1_000_000_000_u64..10_000_000_000)
            .to_string();
        let row = device::ActiveModel {
            user_id: Set(account.id),
            installation: Set(token.device_uuid.clone()),
            code: Set(code.clone()),
            name: Set(name.clone()),
            platform: Set(platform.clone()),
            alias: Set(String::new()),
            favorite: Set(false),
            version: Set(0),
            ..Default::default()
        };
        match device::Entity::insert(row).exec(db).await {
            Ok(_) => return Ok(code),
            Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(DbErr::Custom("desktop code allocation failed".into()).into())
}

fn preference(row: &device::Model) -> Value {
    json!({"id":row.code, "alias":row.alias, "favorite":row.favorite, "version":row.version})
}

pub(crate) async fn list(
    db: &DatabaseConnection,
    account: &user::Model,
    token: &user_token::Model,
    online: fn(&str) -> bool,
) -> Result<Value, Error> {
    let local_id = current(db, account, token).await?;
    let rows = device::Entity::find()
        .filter(device::Column::UserId.eq(account.id))
        .order_by_asc(device::Column::RowId)
        .all(db)
        .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            json!({
                "id":row.code,"row_id":row.row_id,"status":1,"owned":true,
                "owner_guid":account.id.to_string(),"online":online(&row.code),
                "info":{"device_name":row.name,"os":row.platform},
                "preference":preference(row)
            })
        })
        .collect();
    Ok(json!({"code":0,"local_id":local_id,"scope":"owned","total":data.len(),"data":data}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    id: String,
    expected_version: i64,
    alias: Option<String>,
    favorite: Option<bool>,
}

pub(crate) async fn save(
    db: &DatabaseConnection,
    account: &user::Model,
    token: &user_token::Model,
    change: Change,
) -> Result<Value, Error> {
    use device::Column as C;
    current(db, account, token).await?;
    if change.alias.is_none() && change.favorite.is_none() || change.expected_version < 0 {
        return Err(Error::Invalid);
    }
    let mut row = device::Entity::find()
        .filter(C::UserId.eq(account.id))
        .filter(C::Code.eq(&change.id))
        .one(db)
        .await?
        .ok_or(Error::Forbidden)?;
    if row.version != change.expected_version {
        return Err(Error::Conflict);
    }
    if let Some(alias) = change.alias {
        if !safe_label(&alias) || alias.chars().count() > 128 {
            return Err(Error::Invalid);
        }
        row.alias = alias.trim().to_owned();
    }
    if let Some(favorite) = change.favorite {
        row.favorite = favorite;
    }
    row.version = row.version.checked_add(1).ok_or(Error::Conflict)?;
    let result = device::Entity::update_many()
        .filter(C::UserId.eq(account.id))
        .filter(C::RowId.eq(row.row_id))
        .filter(C::Version.eq(change.expected_version))
        .col_expr(C::Alias, Expr::value(row.alias.clone()))
        .col_expr(C::Favorite, Expr::value(row.favorite))
        .col_expr(C::Version, Expr::value(row.version))
        .exec(db)
        .await?;
    if result.rows_affected != 1 {
        return Err(Error::Conflict);
    }
    let mut result = preference(&row);
    result["code"] = json!(0);
    Ok(result)
}
