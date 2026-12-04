//! Schema migrations, run with SeaORM's migrator. Each migration applies one SQL file
//! from `migrations/`; applied versions are recorded in `seaql_migrations`.
//!
//! Databases created before the migrator recorded their versions in the
//! `schema_migrations` table instead. [`run`] copies those versions across first, so
//! a migration that already ran is never applied twice.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, Set, Statement};
use sea_orm_migration::{
    async_trait::async_trait, seaql_migrations, MigrationName, MigrationTrait, MigratorTrait,
    SchemaManager,
};

/// One migration: a SQL file applied as a whole.
struct SqlMigration {
    name: &'static str,
    sql: &'static str,
}

impl MigrationName for SqlMigration {
    fn name(&self) -> &str {
        self.name
    }
}

#[async_trait]
impl MigrationTrait for SqlMigration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // The base schema predates every ledger, so a database that already has it
        // records the migration without running it.
        if self.name == "001_init" && manager.has_table("users").await? {
            return Ok(());
        }
        manager
            .get_connection()
            .execute_unprepared(self.sql)
            .await?;
        Ok(())
    }
}

macro_rules! sql_migrations {
    ($($name:literal $(from $file:literal)?),+ $(,)?) => {
        vec![$(Box::new(SqlMigration {
            name: $name,
            sql: sql_migrations!(@file $name $($file)?),
        }) as Box<dyn MigrationTrait>),+]
    };
    (@file $name:literal) => { include_str!(concat!("../../../migrations/", $name, ".sql")) };
    (@file $name:literal $file:literal) => { include_str!(concat!("../../../migrations/", $file, ".sql")) };
}

pub struct Migrator;

impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        sql_migrations![
            "001_init",
            "002_features_and_storage",
            "003_assignees",
            "004_doc_folders",
            "005_project_repos",
            "006_task_features",
            "007_sprints",
            "008_board_columns",
            "009_todo_column",
            "010_github_oauth",
            "011_document_attachments",
            "012_task_documents",
            "013_dedupe_reviewing_columns",
            "014_roadmap_items",
            "015_schema_migrations",
            "016_ensure_default_columns",
            "017_sprint_automation",
            "018_email_notifications",
            "019_project_integrations",
            "020_discord_bot_targets",
            "021_discord_destinations_many",
            "022_stalled_task_days_default_zero",
            "023_oauth",
            "024_oauth_revocation",
            "025_magic_links",
            // Re-applies the safe rewrite of 008 once on databases that recorded the
            // older Todo→Reviewing version of 008 under the same name.
            "008_board_columns_no_todo_rename" from "008_board_columns",
        ]
    }
}

/// Applies every pending migration.
pub async fn run(db: &DatabaseConnection) -> Result<(), DbErr> {
    migrate(db).await?;
    Migrator::up(db, None).await
}

/// Records the versions the old `schema_migrations` ledger lists as applied.
async fn migrate(db: &DatabaseConnection) -> Result<(), DbErr> {
    if !SchemaManager::new(db)
        .has_table("schema_migrations")
        .await?
    {
        return Ok(());
    }
    Migrator::install(db).await?;
    let known: Vec<String> = Migrator::migrations()
        .iter()
        .map(|migration| migration.name().to_owned())
        .collect();
    let applied = db
        .query_all_raw(Statement::from_string(
            db.get_database_backend(),
            "SELECT id FROM schema_migrations",
        ))
        .await?;
    let now = chrono::Utc::now().timestamp();
    let rows: Vec<_> = applied
        .iter()
        .map(|row| row.try_get::<String>("", "id"))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|version| known.contains(version))
        .map(|version| seaql_migrations::ActiveModel {
            version: Set(version),
            applied_at: Set(now),
        })
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    seaql_migrations::Entity::insert_many(rows)
        .on_conflict_do_nothing_on([seaql_migrations::Column::Version])
        .exec(db)
        .await?;
    Ok(())
}
