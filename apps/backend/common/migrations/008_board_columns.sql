-- Legacy column renames from the original board layout.
-- Never rename Todo → Reviewing (that caused tasks to churn into Reviewing on every boot).

UPDATE board_columns SET name = 'In progress', position = 0 WHERE name = 'Backlog';
UPDATE board_columns SET name = 'Validating', position = 2 WHERE name = 'Doing';
UPDATE board_columns SET position = 3 WHERE name = 'Done';
