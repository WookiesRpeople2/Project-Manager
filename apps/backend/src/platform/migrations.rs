async fn apply_migration(db: &sqlx::PgPool, id: &str, sql: &str) -> anyhow::Result<()> {
    let applied: (bool,) =
        sqlx::query_as("SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE id = $1)")
            .bind(id)
            .fetch_one(db)
            .await?;
    if applied.0 {
        return Ok(());
    }
    sqlx::raw_sql(sql).execute(db).await?;
    sqlx::query("INSERT INTO schema_migrations (id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(id)
        .execute(db)
        .await?;
    tracing::info!("applied {id}");
    Ok(())
}

pub async fn run(db: &sqlx::PgPool) -> anyhow::Result<()> {
    // Ensure migration ledger exists before any versioned migration.
    sqlx::raw_sql(include_str!("../../migrations/015_schema_migrations.sql"))
        .execute(db)
        .await?;

    let users_exist: (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_name = 'users')",
    )
    .fetch_one(db)
    .await?;
    if !users_exist.0 {
        apply_migration(
            db,
            "001_init",
            include_str!("../../migrations/001_init.sql"),
        )
        .await?;
    } else {
        // Existing databases already have the base schema; record it so we don't re-run.
        sqlx::query(
            "INSERT INTO schema_migrations (id) VALUES ('001_init') ON CONFLICT DO NOTHING",
        )
        .execute(db)
        .await?;
    }

    apply_migration(
        db,
        "002_features_and_storage",
        include_str!("../../migrations/002_features_and_storage.sql"),
    )
    .await?;
    apply_migration(
        db,
        "003_assignees",
        include_str!("../../migrations/003_assignees.sql"),
    )
    .await?;
    apply_migration(
        db,
        "004_doc_folders",
        include_str!("../../migrations/004_doc_folders.sql"),
    )
    .await?;
    apply_migration(
        db,
        "005_project_repos",
        include_str!("../../migrations/005_project_repos.sql"),
    )
    .await?;
    apply_migration(
        db,
        "006_task_features",
        include_str!("../../migrations/006_task_features.sql"),
    )
    .await?;
    apply_migration(
        db,
        "007_sprints",
        include_str!("../../migrations/007_sprints.sql"),
    )
    .await?;
    apply_migration(
        db,
        "008_board_columns",
        include_str!("../../migrations/008_board_columns.sql"),
    )
    .await?;
    apply_migration(
        db,
        "009_todo_column",
        include_str!("../../migrations/009_todo_column.sql"),
    )
    .await?;
    apply_migration(
        db,
        "010_github_oauth",
        include_str!("../../migrations/010_github_oauth.sql"),
    )
    .await?;
    apply_migration(
        db,
        "011_document_attachments",
        include_str!("../../migrations/011_document_attachments.sql"),
    )
    .await?;
    apply_migration(
        db,
        "012_task_documents",
        include_str!("../../migrations/012_task_documents.sql"),
    )
    .await?;
    apply_migration(
        db,
        "013_dedupe_reviewing_columns",
        include_str!("../../migrations/013_dedupe_reviewing_columns.sql"),
    )
    .await?;
    apply_migration(
        db,
        "014_roadmap_items",
        include_str!("../../migrations/014_roadmap_items.sql"),
    )
    .await?;
    apply_migration(
        db,
        "015_schema_migrations",
        include_str!("../../migrations/015_schema_migrations.sql"),
    )
    .await?;
    apply_migration(
        db,
        "016_ensure_default_columns",
        include_str!("../../migrations/016_ensure_default_columns.sql"),
    )
    .await?;

    apply_migration(
        db,
        "017_sprint_automation",
        include_str!("../../migrations/017_sprint_automation.sql"),
    )
    .await?;
    apply_migration(
        db,
        "018_email_notifications",
        include_str!("../../migrations/018_email_notifications.sql"),
    )
    .await?;
    apply_migration(
        db,
        "019_project_integrations",
        include_str!("../../migrations/019_project_integrations.sql"),
    )
    .await?;
    apply_migration(
        db,
        "020_discord_bot_targets",
        include_str!("../../migrations/020_discord_bot_targets.sql"),
    )
    .await?;
    apply_migration(
        db,
        "021_discord_destinations_many",
        include_str!("../../migrations/021_discord_destinations_many.sql"),
    )
    .await?;
    apply_migration(
        db,
        "022_stalled_task_days_default_zero",
        include_str!("../../migrations/022_stalled_task_days_default_zero.sql"),
    )
    .await?;
    apply_migration(
        db,
        "023_oauth",
        include_str!("../../migrations/023_oauth.sql"),
    )
    .await?;
    apply_migration(
        db,
        "024_oauth_revocation",
        include_str!("../../migrations/024_oauth_revocation.sql"),
    )
    .await?;
    apply_migration(
        db,
        "025_magic_links",
        include_str!("../../migrations/025_magic_links.sql"),
    )
    .await?;

    // Re-apply the safe 008 rewrite once for databases that already recorded the
    // older Todo→Reviewing version of 008 under the same migration id.
    apply_migration(
        db,
        "008_board_columns_no_todo_rename",
        include_str!("../../migrations/008_board_columns.sql"),
    )
    .await?;
    Ok(())
}
