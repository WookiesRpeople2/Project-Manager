use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
DO $$
DECLARE
  r RECORD;
  keep_id UUID;
  dup_id UUID;
BEGIN
  FOR r IN
    SELECT project_id
    FROM board_columns
    WHERE name = 'Reviewing'
    GROUP BY project_id
    HAVING COUNT(*) > 1
  LOOP
    SELECT id INTO keep_id
    FROM board_columns
    WHERE project_id = r.project_id AND name = 'Reviewing'
    ORDER BY created_at ASC, id ASC
    LIMIT 1;

    FOR dup_id IN
      SELECT id
      FROM board_columns
      WHERE project_id = r.project_id AND name = 'Reviewing' AND id <> keep_id
    LOOP
      UPDATE tasks SET column_id = keep_id WHERE column_id = dup_id;
      DELETE FROM board_columns WHERE id = dup_id;
    END LOOP;
  END LOOP;
END $$;

INSERT INTO board_columns (project_id, name, position)
SELECT p.id, 'Todo', 0
FROM projects p
WHERE NOT EXISTS (
  SELECT 1 FROM board_columns c WHERE c.project_id = p.id AND c.name = 'Todo'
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
        "013_dedupe_reviewing_columns"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
