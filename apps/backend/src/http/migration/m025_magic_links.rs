use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
ALTER TABLE users ALTER COLUMN password_hash DROP NOT NULL;

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS magic_link_token_hash TEXT,
    ADD COLUMN IF NOT EXISTS magic_link_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS magic_link_sent_at TIMESTAMPTZ;

CREATE UNIQUE INDEX IF NOT EXISTS users_magic_link_token_idx ON users (magic_link_token_hash);
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "025_magic_links"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
