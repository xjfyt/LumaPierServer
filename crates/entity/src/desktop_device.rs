//! LumaPier installation directory. Installation keys stay internal to the server.
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "desktop_devices")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub row_id: i32,
    pub user_id: i32,
    #[sea_orm(column_type = "String(StringLen::N(36))")]
    pub installation: String,
    #[sea_orm(column_type = "String(StringLen::N(10))")]
    pub code: String,
    pub name: String,
    pub platform: String,
    pub alias: String,
    pub favorite: bool,
    pub version: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::user::Entity",
        from = "Column::UserId",
        to = "super::user::Column::Id",
        on_delete = "Cascade"
    )]
    User,
}

impl ActiveModelBehavior for ActiveModel {}
