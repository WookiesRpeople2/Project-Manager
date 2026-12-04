use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
INSERT INTO board_columns (project_id, name, position)
SELECT p.id, 'Todo', 0
FROM projects p
WHERE NOT EXISTS (
    SELECT 1 FROM board_columns c
    WHERE c.project_id = p.id AND c.name = 'Todo'
);

UPDATE board_columns SET position = 0 WHERE name = 'Todo';
UPDATE board_columns SET position = 1 WHERE name = 'In progress';
UPDATE board_columns SET position = 2 WHERE name = 'Reviewing';
UPDATE board_columns SET position = 3 WHERE name = 'Validating';
UPDATE board_columns SET position = 4 WHERE name = 'Done';
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "009_todo_column"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
