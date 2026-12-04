use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, Statement, TransactionTrait};
use sea_orm_migration::SchemaManager;

macro_rules! legacy_migrations {
    ($($id:literal $(from $file:literal)?),+ $(,)?) => {
        &[$(($id, legacy_migrations!(@file $id $($file)?))),+]
    };
    (@file $id:literal) => {
        include_str!(concat!("../../../migrations/legacy/", $id, ".sql"))
    };
    (@file $id:literal $file:literal) => {
        include_str!(concat!("../../../migrations/legacy/", $file, ".sql"))
    };
}

pub const MIGRATIONS: &[(&str, &str)] = legacy_migrations![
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
    "008_board_columns_no_todo_rename" from "008_board_columns",
];

pub async fn run(db: &DatabaseConnection) -> Result<(), DbErr> {
    db.execute_unprepared(include_str!(
        "../../../migrations/legacy/015_schema_migrations.sql"
    ))
    .await?;
    reclaim_from_seaql(db).await?;
    if SchemaManager::new(db).has_table("users").await? {
        record(db, "001_init").await?;
    }
    for (id, sql) in MIGRATIONS {
        if applied(db, id).await? {
            continue;
        }
        let tx = db.begin().await?;
        tx.execute_unprepared(sql).await?;
        record(&tx, id).await?;
        tx.commit().await?;
        tracing::info!("applied legacy migration {id}");
    }
    Ok(())
}

async fn applied(db: &impl ConnectionTrait, id: &str) -> Result<bool, DbErr> {
    Ok(db
        .query_one_raw(Statement::from_sql_and_values(
            db.get_database_backend(),
            "SELECT 1 FROM schema_migrations WHERE id = $1",
            [id.into()],
        ))
        .await?
        .is_some())
}

async fn record(db: &impl ConnectionTrait, id: &str) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        db.get_database_backend(),
        "INSERT INTO schema_migrations (id) VALUES ($1) ON CONFLICT DO NOTHING",
        [id.into()],
    ))
    .await?;
    Ok(())
}

async fn reclaim_from_seaql(db: &DatabaseConnection) -> Result<(), DbErr> {
    if !SchemaManager::new(db).has_table("seaql_migrations").await? {
        return Ok(());
    }
    let ids: Vec<sea_orm::Value> = MIGRATIONS.iter().map(|(id, _)| (*id).into()).collect();
    let placeholders: Vec<String> = (1..=ids.len()).map(|n| format!("${n}")).collect();
    let list = placeholders.join(", ");
    let tx = db.begin().await?;
    tx.execute_raw(Statement::from_sql_and_values(
        db.get_database_backend(),
        format!(
            "INSERT INTO schema_migrations (id) SELECT version FROM seaql_migrations \
             WHERE version IN ({list}) ON CONFLICT DO NOTHING"
        ),
        ids.clone(),
    ))
    .await?;
    tx.execute_raw(Statement::from_sql_and_values(
        db.get_database_backend(),
        format!("DELETE FROM seaql_migrations WHERE version IN ({list})"),
        ids,
    ))
    .await?;
    tx.commit().await
}
