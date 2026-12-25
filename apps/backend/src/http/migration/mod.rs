macro_rules! sql_migration {
    ($name:literal) => {
        sql_migration!(@define $name, |_manager| { Ok(()) });
    };
    ($name:literal, unless_table = $table:literal, $sql:expr) => {
        pub const SQL: &str = $sql;
        sql_migration!(@define $name, |manager| {
            if manager.has_table($table).await? {
                return Ok(());
            }
            super::execute(manager, SQL).await
        });
    };
    ($name:literal, $sql:expr) => {
        pub const SQL: &str = $sql;
        sql_migration!(@define $name, |manager| { super::execute(manager, SQL).await });
    };
    (@define $name:literal, |$manager:ident| $up:block) => {
        pub struct Migration;

        impl sea_orm_migration::MigrationName for Migration {
            fn name(&self) -> &str {
                $name
            }
        }

        #[async_trait::async_trait]
        impl sea_orm_migration::MigrationTrait for Migration {
            async fn up(
                &self,
                $manager: &sea_orm_migration::SchemaManager,
            ) -> Result<(), sea_orm::DbErr> $up
        }
    };
}

mod m001_init;
mod m002_features_and_storage;
mod m003_assignees;
mod m004_doc_folders;
mod m005_project_repos;
mod m006_task_features;
mod m007_sprints;
mod m008_board_columns;
mod m009_todo_column;
mod m010_github_oauth;
mod m011_document_attachments;
mod m012_task_documents;
mod m013_dedupe_reviewing_columns;
mod m014_roadmap_items;
mod m015_schema_migrations;
mod m016_ensure_default_columns;
mod m017_sprint_automation;
mod m018_email_notifications;
mod m019_project_integrations;
mod m020_discord_bot_targets;
mod m021_discord_destinations_many;
mod m022_stalled_task_days_default_zero;
mod m023_oauth;
mod m024_oauth_revocation;
mod m025_magic_links;
mod m026_board_columns_no_todo_rename;
mod m20261204_000001_drop_repo_tokens;
mod m20261220_000001_task_comments;
mod m20261220_000002_viewer_role;
mod m20261220_000003_task_watchers;
mod m20261223_000001_unlink_commits_by_number;
mod m20261223_000002_story_points;
mod m20261223_000003_hidden_task_fields;
mod m20261225_000001_done_column;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr};
use sea_orm_migration::{MigrationTrait, MigratorTrait};

pub struct Migrator;

impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m001_init::Migration),
            Box::new(m002_features_and_storage::Migration),
            Box::new(m003_assignees::Migration),
            Box::new(m004_doc_folders::Migration),
            Box::new(m005_project_repos::Migration),
            Box::new(m006_task_features::Migration),
            Box::new(m007_sprints::Migration),
            Box::new(m008_board_columns::Migration),
            Box::new(m009_todo_column::Migration),
            Box::new(m010_github_oauth::Migration),
            Box::new(m011_document_attachments::Migration),
            Box::new(m012_task_documents::Migration),
            Box::new(m013_dedupe_reviewing_columns::Migration),
            Box::new(m014_roadmap_items::Migration),
            Box::new(m015_schema_migrations::Migration),
            Box::new(m016_ensure_default_columns::Migration),
            Box::new(m017_sprint_automation::Migration),
            Box::new(m018_email_notifications::Migration),
            Box::new(m019_project_integrations::Migration),
            Box::new(m020_discord_bot_targets::Migration),
            Box::new(m021_discord_destinations_many::Migration),
            Box::new(m022_stalled_task_days_default_zero::Migration),
            Box::new(m023_oauth::Migration),
            Box::new(m024_oauth_revocation::Migration),
            Box::new(m025_magic_links::Migration),
            Box::new(m026_board_columns_no_todo_rename::Migration),
            Box::new(m20261204_000001_drop_repo_tokens::Migration),
            Box::new(m20261220_000001_task_comments::Migration),
            Box::new(m20261220_000002_viewer_role::Migration),
            Box::new(m20261220_000003_task_watchers::Migration),
            Box::new(m20261223_000001_unlink_commits_by_number::Migration),
            Box::new(m20261223_000002_story_points::Migration),
            Box::new(m20261223_000003_hidden_task_fields::Migration),
            Box::new(m20261225_000001_done_column::Migration),
        ]
    }
}

async fn execute(manager: &sea_orm_migration::SchemaManager<'_>, sql: &str) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(sql).await?;
    Ok(())
}

pub async fn run(db: &DatabaseConnection) -> Result<(), DbErr> {
    Migrator::up(db, None).await
}
