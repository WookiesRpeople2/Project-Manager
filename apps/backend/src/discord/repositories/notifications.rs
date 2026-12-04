use common::{
    models::{DiscordSprintReminder, DiscordStalledTask},
    services::notifications::discord::DiscordNotificationRepository,
};

common::repository! {
    /// Finds the sprint reminders and stalled-task alerts due for each Discord
    /// destination, and records each delivery so it happens once.
    pub struct PgDiscordNotificationRepository;

    impl DiscordNotificationRepository {
        fn discord_sprint_reminders() -> anyhow::Result<Vec<DiscordSprintReminder>> {
            query_as fetch_all
            "SELECT s.id AS sprint_id, s.name AS sprint_name, s.ends_on, p.id AS project_id,
                    p.name AS project_name, d.id AS destination_id, d.kind AS target_kind,
                    d.channel_id, d.user_id
             FROM sprints s
             JOIN projects p ON p.id = s.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_discord_destinations d ON d.project_id = p.id
             WHERE s.status = 'active'
               AND s.ends_on IS NOT NULL
               AND s.ends_on = CURRENT_DATE + 1
               AND i.discord_enabled"
        }

        fn discord_stalled_tasks() -> anyhow::Result<Vec<DiscordStalledTask>> {
            query_as fetch_all
            "SELECT t.id AS task_id, t.task_number, t.title, c.name AS column_name,
                    t.column_entered_at, p.id AS project_id, p.name AS project_name,
                    p.stalled_task_days, a.name AS assignee_name,
                    d.id AS destination_id, d.kind AS target_kind, d.channel_id, d.user_id
             FROM tasks t
             JOIN board_columns c ON c.id = t.column_id
             JOIN projects p ON p.id = t.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_discord_destinations d ON d.project_id = p.id
             JOIN users a ON a.id = t.assignee_id
             WHERE p.stalled_task_days > 0
               AND i.discord_enabled
               AND t.assignee_id IS NOT NULL
               AND c.id <> (
                   SELECT last_column.id
                   FROM board_columns last_column
                   WHERE last_column.project_id = p.id
                   ORDER BY last_column.position DESC, last_column.created_at DESC, last_column.id DESC
                   LIMIT 1
               )
               AND t.column_entered_at <= NOW() - make_interval(days => p.stalled_task_days)"
        }

        fn claim(kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
            query execute
            "INSERT INTO email_dispatches (kind, dedupe_key) VALUES ($1, $2)
             ON CONFLICT (dedupe_key) DO NOTHING"
                => |done| done.rows_affected() > 0
        }
    }
}
