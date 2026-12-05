sql_migration!(
    "017_sprint_automation",
    r#"
ALTER TABLE projects ADD COLUMN sprint_duration_days INTEGER NOT NULL DEFAULT 0
    CHECK (sprint_duration_days BETWEEN 0 AND 90);
"#
);
