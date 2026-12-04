use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS github_id BIGINT,
    ADD COLUMN IF NOT EXISTS github_login TEXT,
    ADD COLUMN IF NOT EXISTS github_access_token TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS users_github_id_uidx
    ON users (github_id)
    WHERE github_id IS NOT NULL;
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "010_github_oauth"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
