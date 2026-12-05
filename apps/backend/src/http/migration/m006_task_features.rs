sql_migration!(
    "006_task_features",
    r#"
CREATE TABLE IF NOT EXISTS task_features (
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    feature_id UUID NOT NULL REFERENCES features(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, feature_id)
);

CREATE INDEX IF NOT EXISTS idx_task_features_feature ON task_features(feature_id);

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_name = 'tasks' AND column_name = 'feature_id'
    ) THEN
        INSERT INTO task_features (task_id, feature_id)
        SELECT id, feature_id FROM tasks
        WHERE feature_id IS NOT NULL
        ON CONFLICT DO NOTHING;

        ALTER TABLE tasks DROP COLUMN feature_id;
    END IF;
END $$;
"#
);
