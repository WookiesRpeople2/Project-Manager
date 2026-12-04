use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
ALTER TABLE users
    ADD COLUMN email_verified_at TIMESTAMPTZ,
    ADD COLUMN email_verify_token_hash TEXT,
    ADD COLUMN email_verify_expires_at TIMESTAMPTZ;

UPDATE users SET email_verified_at = created_at WHERE email_verified_at IS NULL;

ALTER TABLE tasks
    ADD COLUMN column_entered_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

UPDATE tasks SET column_entered_at = updated_at;

ALTER TABLE projects
    ADD COLUMN stalled_task_days INTEGER NOT NULL DEFAULT 2
        CHECK (stalled_task_days BETWEEN 0 AND 30);

CREATE TABLE email_dispatches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    kind TEXT NOT NULL,
    dedupe_key TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_email_dispatches_created ON email_dispatches (created_at);
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "018_email_notifications"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
