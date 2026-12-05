sql_migration!(
    "019_project_integrations",
    r#"
CREATE TABLE project_integrations (
    project_id UUID PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    email_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    discord_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    discord_webhook_url TEXT
);

INSERT INTO project_integrations (project_id)
SELECT id FROM projects
ON CONFLICT DO NOTHING;
"#
);
