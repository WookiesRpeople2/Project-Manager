use sea_orm::entity::prelude::*;

use crate::http::vocabulary::RepoKind;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "commits")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub project_id: Uuid,
    #[sea_orm(column_type = "Text", unique_key = "commits_repo_id_sha_key")]
    pub sha: String,
    #[sea_orm(column_type = "Text")]
    pub message: String,
    #[sea_orm(column_type = "Text")]
    pub author: String,
    pub committed_at: Option<DateTimeUtc>,
    #[sea_orm(column_type = "Text")]
    pub source: RepoKind,
    #[sea_orm(column_type = "Text", nullable)]
    pub html_url: Option<String>,
    #[sea_orm(unique_key = "commits_repo_id_sha_key")]
    pub repo_id: Uuid,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::project_repos::Entity",
        from = "Column::RepoId",
        to = "super::project_repos::Column::Id",
        on_update = "NoAction",
        on_delete = "Cascade"
    )]
    ProjectRepos,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::Id",
        on_update = "NoAction",
        on_delete = "Cascade"
    )]
    Projects,
    #[sea_orm(has_many = "super::task_commits::Entity")]
    TaskCommits,
}

impl Related<super::project_repos::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectRepos.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl Related<super::task_commits::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskCommits.def()
    }
}

impl Related<super::tasks::Entity> for Entity {
    fn to() -> RelationDef {
        super::task_commits::Relation::Tasks.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::task_commits::Relation::Commits.def().rev())
    }
}

impl ActiveModelBehavior for ActiveModel {}
