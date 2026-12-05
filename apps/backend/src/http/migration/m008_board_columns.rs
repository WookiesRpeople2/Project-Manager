sql_migration!(
    "008_board_columns",
    r#"
UPDATE board_columns SET name = 'In progress', position = 0 WHERE name = 'Backlog';
UPDATE board_columns SET name = 'Validating', position = 2 WHERE name = 'Doing';
UPDATE board_columns SET position = 3 WHERE name = 'Done';
"#
);
