use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
UPDATE board_columns SET name = 'In progress', position = 0 WHERE name = 'Backlog';
UPDATE board_columns SET name = 'Validating', position = 2 WHERE name = 'Doing';
UPDATE board_columns SET position = 3 WHERE name = 'Done';
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "008_board_columns"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
