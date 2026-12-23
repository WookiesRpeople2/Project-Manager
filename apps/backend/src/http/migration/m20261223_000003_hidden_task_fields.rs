sql_migration!(
    "m20261223_000003_hidden_task_fields",
    "ALTER TABLE tasks ADD COLUMN hidden_fields JSONB NOT NULL DEFAULT '[]';"
);
