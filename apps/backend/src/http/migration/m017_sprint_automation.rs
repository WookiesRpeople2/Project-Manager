use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
ALTER TABLE projects ADD COLUMN sprint_duration_days INTEGER NOT NULL DEFAULT 0
    CHECK (sprint_duration_days BETWEEN 0 AND 90);
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "017_sprint_automation"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
