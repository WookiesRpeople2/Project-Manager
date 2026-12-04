use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
ALTER TABLE projects
    ALTER COLUMN stalled_task_days SET DEFAULT 0;
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "022_stalled_task_days_default_zero"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
