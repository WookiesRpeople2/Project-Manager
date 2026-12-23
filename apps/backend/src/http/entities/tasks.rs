use sea_orm::entity::prelude::*;

use crate::http::{
    models::{TaskFields, TaskSpec},
    vocabulary::TaskPriority,
};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "tasks")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub project_id: Uuid,
    pub column_id: Uuid,
    #[sea_orm(column_type = "Text")]
    pub title: String,
    #[sea_orm(column_type = "Text")]
    pub description: String,
    #[sea_orm(column_type = "JsonBinary")]
    pub spec: TaskSpec,
    #[sea_orm(column_type = "Double")]
    pub position: f64,
    #[sea_orm(column_type = "Text")]
    pub priority: TaskPriority,
    pub task_number: i32,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub assignee_id: Option<Uuid>,
    pub sprint_id: Option<Uuid>,
    pub column_entered_at: DateTimeUtc,
    pub story_points: Option<i32>,
    #[sea_orm(column_type = "JsonBinary")]
    pub hidden_fields: TaskFields,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::board_columns::Entity",
        from = "Column::ColumnId",
        to = "super::board_columns::Column::Id",
        on_update = "NoAction",
        on_delete = "Cascade"
    )]
    BoardColumns,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::Id",
        on_update = "NoAction",
        on_delete = "Cascade"
    )]
    Projects,
    #[sea_orm(
        belongs_to = "super::sprints::Entity",
        from = "Column::SprintId",
        to = "super::sprints::Column::Id",
        on_update = "NoAction",
        on_delete = "SetNull"
    )]
    Sprints,
    #[sea_orm(has_many = "super::task_comments::Entity")]
    TaskComments,
    #[sea_orm(has_many = "super::task_commits::Entity")]
    TaskCommits,
    #[sea_orm(has_many = "super::task_documents::Entity")]
    TaskDocuments,
    #[sea_orm(has_many = "super::task_features::Entity")]
    TaskFeatures,
    #[sea_orm(has_many = "super::task_mockups::Entity")]
    TaskMockups,
    #[sea_orm(
        belongs_to = "super::users::Entity",
        from = "Column::AssigneeId",
        to = "super::users::Column::Id",
        on_update = "NoAction",
        on_delete = "SetNull"
    )]
    Users,
    #[sea_orm(has_many = "super::task_watchers::Entity")]
    TaskWatchers,
}

impl Related<super::board_columns::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::BoardColumns.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl Related<super::sprints::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Sprints.def()
    }
}

impl Related<super::task_comments::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskComments.def()
    }
}

impl Related<super::task_commits::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskCommits.def()
    }
}

impl Related<super::task_documents::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskDocuments.def()
    }
}

impl Related<super::task_features::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskFeatures.def()
    }
}

impl Related<super::task_mockups::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskMockups.def()
    }
}

impl Related<super::users::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Users.def()
    }
}

impl Related<super::commits::Entity> for Entity {
    fn to() -> RelationDef {
        super::task_commits::Relation::Commits.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::task_commits::Relation::Tasks.def().rev())
    }
}

impl Related<super::documents::Entity> for Entity {
    fn to() -> RelationDef {
        super::task_documents::Relation::Documents.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::task_documents::Relation::Tasks.def().rev())
    }
}

impl Related<super::features::Entity> for Entity {
    fn to() -> RelationDef {
        super::task_features::Relation::Features.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::task_features::Relation::Tasks.def().rev())
    }
}

impl Related<super::task_watchers::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskWatchers.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
