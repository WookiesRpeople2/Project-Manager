sql_migration!(
    "m20261223_000002_story_points",
    "ALTER TABLE tasks ADD COLUMN story_points INT CHECK (story_points BETWEEN 0 AND 100);"
);
