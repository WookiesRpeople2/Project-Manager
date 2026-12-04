//! What the email and Discord alerts share: the queries for due events, the
//! dedupe ledger that stops an alert going out twice, and how often to poll.

use std::time::Duration as PollDuration;

use chrono::Utc;
use sea_orm::{ConnectionTrait, DbErr, EntityTrait, Set};

use crate::http::{entities::email_dispatches, models::StalledTaskEvent};

/// How often the alert workers look for due events.
pub const POLL_INTERVAL: PollDuration = PollDuration::from_secs(15 * 60);

/// Active sprints ending tomorrow in projects with alerts on. `{recipient}` selects the
/// recipient columns, `{targets}` joins the recipients, and `{enabled}` is the
/// `project_integrations` flag that must be set, followed by any recipient filter.
pub const SPRINTS_ENDING_TOMORROW: &str = "
    SELECT s.id AS sprint_id, s.name AS sprint_name, s.ends_on, p.id AS project_id,
           p.name AS project_name, {recipient}
    FROM sprints s
    JOIN projects p ON p.id = s.project_id
    JOIN project_integrations i ON i.project_id = p.id
    {targets}
    WHERE s.status = 'active'
      AND s.ends_on IS NOT NULL
      AND s.ends_on = CURRENT_DATE + 1
      AND i.{enabled}";

/// Assigned tasks that have sat outside the final column longer than the project's
/// stalled-task threshold; placeholders as in [`SPRINTS_ENDING_TOMORROW`].
pub const STALLED_TASKS: &str = "
    SELECT t.id AS task_id, t.task_number, t.title, c.name AS column_name,
           t.column_entered_at, p.id AS project_id, p.name AS project_name,
           p.stalled_task_days, a.name AS assignee_name, {recipient}
    FROM tasks t
    JOIN board_columns c ON c.id = t.column_id
    JOIN projects p ON p.id = t.project_id
    JOIN project_integrations i ON i.project_id = p.id
    JOIN users a ON a.id = t.assignee_id
    {targets}
    WHERE p.stalled_task_days > 0
      AND i.{enabled}
      AND t.assignee_id IS NOT NULL
      AND c.id <> (
          SELECT last_column.id
          FROM board_columns last_column
          WHERE last_column.project_id = p.id
          ORDER BY last_column.position DESC, last_column.created_at DESC, last_column.id DESC
          LIMIT 1
      )
      AND t.column_entered_at <= NOW() - make_interval(days => p.stalled_task_days)";

/// Fills the placeholders of [`SPRINTS_ENDING_TOMORROW`] or [`STALLED_TASKS`].
pub fn due_events_sql(template: &str, recipient: &str, targets: &str, enabled: &str) -> String {
    template
        .replace("{recipient}", recipient)
        .replace("{targets}", targets)
        .replace("{enabled}", enabled)
}

/// Records that the alert `dedupe_key` was sent; false when it already was.
pub async fn claim(db: &impl ConnectionTrait, kind: &str, dedupe_key: &str) -> Result<bool, DbErr> {
    let inserted = email_dispatches::Entity::insert(email_dispatches::ActiveModel {
        kind: Set(kind.to_owned()),
        dedupe_key: Set(dedupe_key.to_owned()),
        ..Default::default()
    })
    .on_conflict_do_nothing_on([email_dispatches::Column::DedupeKey])
    .exec_without_returning(db)
    .await?;
    Ok(matches!(inserted, sea_orm::TryInsertResult::Inserted(rows) if rows > 0))
}

pub fn stalled_task_age(event: &StalledTaskEvent) -> i64 {
    (Utc::now() - event.column_entered_at)
        .num_days()
        .max(i64::from(event.stalled_task_days))
}

pub fn board_url(frontend_origin: &str, project_id: uuid::Uuid) -> String {
    format!(
        "{}/projects/{}",
        frontend_origin.trim_end_matches('/'),
        project_id
    )
}
