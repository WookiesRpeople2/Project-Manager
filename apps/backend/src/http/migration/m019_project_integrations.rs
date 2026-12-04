use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
CREATE TABLE project_integrations (
    project_id UUID PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    email_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    discord_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    discord_webhook_url TEXT
);

INSERT INTO project_integrations (project_id)
SELECT id FROM projects
ON CONFLICT DO NOTHING;
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "019_project_integrations"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
