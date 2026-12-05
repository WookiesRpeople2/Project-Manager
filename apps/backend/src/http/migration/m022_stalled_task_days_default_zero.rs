sql_migration!(
    "022_stalled_task_days_default_zero",
    r#"
ALTER TABLE projects
    ALTER COLUMN stalled_task_days SET DEFAULT 0;
"#
);
