use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    #[sea_orm(column_type = "Text")]
    pub name: String,
    #[sea_orm(column_type = "Text", unique)]
    pub slug: String,
    pub created_at: DateTimeUtc,
    pub sprint_duration_days: i32,
    pub stalled_task_days: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::board_columns::Entity")]
    BoardColumns,
    #[sea_orm(has_many = "super::commits::Entity")]
    Commits,
    #[sea_orm(has_many = "super::document_folders::Entity")]
    DocumentFolders,
    #[sea_orm(has_many = "super::documents::Entity")]
    Documents,
    #[sea_orm(has_many = "super::features::Entity")]
    Features,
    #[sea_orm(has_many = "super::project_discord_destinations::Entity")]
    ProjectDiscordDestinations,
    #[sea_orm(has_one = "super::project_integrations::Entity")]
    ProjectIntegrations,
    #[sea_orm(has_many = "super::project_members::Entity")]
    ProjectMembers,
    #[sea_orm(has_many = "super::project_repos::Entity")]
    ProjectRepos,
    #[sea_orm(has_many = "super::roadmap_items::Entity")]
    RoadmapItems,
    #[sea_orm(has_many = "super::sprints::Entity")]
    Sprints,
    #[sea_orm(has_many = "super::tasks::Entity")]
    Tasks,
    #[sea_orm(has_many = "super::task_notifications::Entity")]
    TaskNotifications,
}

impl Related<super::board_columns::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::BoardColumns.def()
    }
}

impl Related<super::commits::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Commits.def()
    }
}

impl Related<super::document_folders::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::DocumentFolders.def()
    }
}

impl Related<super::documents::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Documents.def()
    }
}

impl Related<super::features::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Features.def()
    }
}

impl Related<super::project_discord_destinations::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectDiscordDestinations.def()
    }
}

impl Related<super::project_integrations::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectIntegrations.def()
    }
}

impl Related<super::project_members::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectMembers.def()
    }
}

impl Related<super::project_repos::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectRepos.def()
    }
}

impl Related<super::roadmap_items::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::RoadmapItems.def()
    }
}

impl Related<super::sprints::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Sprints.def()
    }
}

impl Related<super::tasks::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Tasks.def()
    }
}

impl Related<super::users::Entity> for Entity {
    fn to() -> RelationDef {
        super::project_members::Relation::Users.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::project_members::Relation::Projects.def().rev())
    }
}

impl Related<super::task_notifications::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskNotifications.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
