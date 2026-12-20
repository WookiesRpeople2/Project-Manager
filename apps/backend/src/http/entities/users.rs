use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "users")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    #[sea_orm(column_type = "Text", unique)]
    pub email: String,
    #[sea_orm(column_type = "Text", nullable)]
    pub password_hash: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub name: String,
    pub created_at: DateTimeUtc,
    pub github_id: Option<i64>,
    #[sea_orm(column_type = "Text", nullable)]
    pub github_login: Option<String>,
    #[sea_orm(column_type = "Text", nullable)]
    pub github_access_token: Option<String>,
    pub email_verified_at: Option<DateTimeUtc>,
    #[sea_orm(column_type = "Text", nullable)]
    pub email_verify_token_hash: Option<String>,
    pub email_verify_expires_at: Option<DateTimeUtc>,
    #[sea_orm(column_type = "Text", nullable)]
    pub discord_id: Option<String>,
    #[sea_orm(column_type = "Text", nullable)]
    pub discord_username: Option<String>,
    #[sea_orm(column_type = "Text", nullable)]
    pub discord_access_token: Option<String>,
    #[sea_orm(column_type = "Text", nullable, unique)]
    pub magic_link_token_hash: Option<String>,
    pub magic_link_expires_at: Option<DateTimeUtc>,
    pub magic_link_sent_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::oauth_authorization_codes::Entity")]
    OauthAuthorizationCodes,
    #[sea_orm(has_many = "super::oauth_grants::Entity")]
    OauthGrants,
    #[sea_orm(has_many = "super::project_members::Entity")]
    ProjectMembers,
    #[sea_orm(has_many = "super::task_comments::Entity")]
    TaskComments,
    #[sea_orm(has_many = "super::tasks::Entity")]
    Tasks,
    #[sea_orm(has_many = "super::task_notifications::Entity")]
    TaskNotifications,
    #[sea_orm(has_many = "super::task_watchers::Entity")]
    TaskWatchers,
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

impl Related<super::project_members::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectMembers.def()
    }
}

impl Related<super::task_comments::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskComments.def()
    }
}

impl Related<super::tasks::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Tasks.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        super::project_members::Relation::Projects.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::project_members::Relation::Users.def().rev())
    }
}

impl Related<super::task_notifications::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskNotifications.def()
    }
}

impl Related<super::task_watchers::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskWatchers.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
