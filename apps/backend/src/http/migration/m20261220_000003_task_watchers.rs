sql_migration!(
    "m20261220_000003_task_watchers",
    r#"
CREATE TABLE task_watchers (
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, user_id)
);

CREATE INDEX idx_task_watchers_user ON task_watchers(user_id);

INSERT INTO task_watchers (task_id, user_id)
SELECT id, assignee_id FROM tasks WHERE assignee_id IS NOT NULL;

-- Changes waiting to be sent. The task columns are copies without a foreign key,
-- so watchers still hear about a task that was deleted.
CREATE TABLE task_notifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    task_id UUID NOT NULL,
    task_number INT NOT NULL,
    task_title TEXT NOT NULL,
    change TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

CREATE INDEX idx_task_notifications_task ON task_notifications(task_id, user_id);
"#
);
