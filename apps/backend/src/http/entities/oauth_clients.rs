use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "oauth_clients")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, column_type = "Text")]
    pub id: String,
    #[sea_orm(column_type = "Text")]
    pub name: String,
    pub redirect_uris: Vec<String>,
    #[sea_orm(column_type = "Text")]
    pub auth_method: String,
    #[sea_orm(column_type = "Text", nullable)]
    pub secret_hash: Option<String>,
    pub created_at: DateTimeUtc,
    pub authorized_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::oauth_authorization_codes::Entity")]
    OauthAuthorizationCodes,
    #[sea_orm(has_many = "super::oauth_grants::Entity")]
    OauthGrants,
}

impl Related<super::oauth_authorization_codes::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::OauthAuthorizationCodes.def()
    }
}

impl Related<super::oauth_grants::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::OauthGrants.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
