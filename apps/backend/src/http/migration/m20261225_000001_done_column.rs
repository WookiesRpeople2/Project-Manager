sql_migration!(
    "m20261225_000001_done_column",
    r#"
ALTER TABLE board_columns ADD COLUMN is_done BOOLEAN NOT NULL DEFAULT FALSE;

UPDATE board_columns SET is_done = TRUE
WHERE id IN (
    SELECT DISTINCT ON (project_id) id
    FROM board_columns
    ORDER BY project_id, LOWER(TRIM(name)) = 'done' DESC,
             position DESC, created_at DESC, id DESC
);

CREATE UNIQUE INDEX idx_board_columns_done ON board_columns(project_id) WHERE is_done;
"#
);
