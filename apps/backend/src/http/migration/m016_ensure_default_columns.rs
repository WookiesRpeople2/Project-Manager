use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
INSERT INTO board_columns (project_id, name, position)
SELECT p.id, v.name, v.position
FROM projects p
CROSS JOIN (
    VALUES
        ('Todo', 0::double precision),
        ('In progress', 1),
        ('Reviewing', 2),
        ('Validating', 3),
        ('Done', 4)
) AS v(name, position)
WHERE NOT EXISTS (
    SELECT 1
    FROM board_columns c
    WHERE c.project_id = p.id
      AND c.name = v.name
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
        "016_ensure_default_columns"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
