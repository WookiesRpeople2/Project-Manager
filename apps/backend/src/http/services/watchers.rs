//! Who watches a task, and telling them when it changes.

use std::time::Duration;

use chrono::Utc;
use sea_orm::{
    sea_query::{Expr, ExprTrait},
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect, Set,
};
use uuid::Uuid;

use crate::http::{
    entities::{
        board_columns, project_integrations, project_members, projects, sprints,
        task_notifications, task_watchers, users,
    },
    error::AppResult,
    models::Task,
};

const POLL_INTERVAL: Duration = Duration::from_secs(15);
/// The task drawer saves while the user types, so changes are sent once they stop.
const QUIET_PERIOD: Duration = Duration::from_secs(60);
/// Sends what has gathered even if the task keeps changing.
const MAX_WAIT: Duration = Duration::from_secs(10 * 60);
const EXCERPT_LENGTH: usize = 200;

/// Everything that happened to one task since its watcher last heard about it.
#[derive(Debug, Clone)]
pub struct TaskUpdate {
    pub project_id: Uuid,
    pub project_name: String,
    pub task_id: Uuid,
    pub task_number: i32,
    pub task_title: String,
    pub changes: Vec<String>,
    pub recipient_name: String,
    /// Set when the address is verified and the project allows email alerts.
    pub email: Option<String>,
    /// Set when the recipient linked a Discord account.
    pub discord_id: Option<String>,
}

#[async_trait::async_trait]
pub trait TaskUpdateChannel: Send + Sync {
    async fn deliver(&self, update: &TaskUpdate) -> anyhow::Result<()>;
}

pub async fn watch(db: &impl ConnectionTrait, task: Uuid, user: Uuid) -> AppResult<()> {
    task_watchers::Entity::insert(task_watchers::ActiveModel {
        task_id: Set(task),
        user_id: Set(user),
    })
    .on_conflict_do_nothing()
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub async fn unwatch(db: &impl ConnectionTrait, task: Uuid, user: Uuid) -> AppResult<()> {
    task_watchers::Entity::delete_by_id((task, user))
        .exec(db)
        .await?;
    Ok(())
}

pub async fn commented(
    db: &impl ConnectionTrait,
    task: &Task,
    actor: Uuid,
    comment: &str,
) -> AppResult<()> {
    let mut excerpt: String = comment.chars().take(EXCERPT_LENGTH).collect();
    if excerpt.len() < comment.len() {
        excerpt.push('…');
    }
    notify(db, task, actor, vec![format!("commented: {excerpt}")]).await
}

/// Pass no `before` for a new task, and call with no `after` while a deleted task still exists.
pub async fn task_changed(
    db: &impl ConnectionTrait,
    actor: Uuid,
    before: Option<&Task>,
    after: Option<&Task>,
) -> AppResult<()> {
    let Some(after) = after else {
        return match before {
            Some(before) => notify(db, before, actor, vec!["deleted the task".into()]).await,
            None => Ok(()),
        };
    };
    if let Some(assignee) = after.assignee_id {
        if before.and_then(|task| task.assignee_id) != Some(assignee) {
            watch(db, after.id, assignee).await?;
        }
    }
    let changes = match before {
        Some(before) => describe(db, before, after).await?,
        None => vec!["created the task".into()],
    };
    notify(db, after, actor, changes).await
}

async fn describe(
    db: &impl ConnectionTrait,
    before: &Task,
    after: &Task,
) -> AppResult<Vec<String>> {
    let mut changes = Vec::new();
    if before.column_id != after.column_id {
        let column = board_columns::Entity::find_by_id(after.column_id)
            .one(db)
            .await?;
        changes.push(format!(
            "moved it to {}",
            column.map_or_else(|| "another column".into(), |column| column.name)
        ));
    }
    if before.sprint_id != after.sprint_id {
        let sprint = match after.sprint_id {
            Some(id) => sprints::Entity::find_by_id(id).one(db).await?,
            None => None,
        };
        changes.push(match sprint {
            Some(sprint) => format!("moved it to the sprint {}", sprint.name),
            None => "removed it from its sprint".into(),
        });
    }
    if before.assignee_id != after.assignee_id {
        let assignee = match after.assignee_id {
            Some(id) => users::Entity::find_by_id(id).one(db).await?,
            None => None,
        };
        changes.push(match assignee {
            Some(user) => format!("assigned it to {}", user.name),
            None => "unassigned it".into(),
        });
    }
    if before.priority != after.priority {
        changes.push(format!("set the priority to {}", after.priority.as_str()));
    }
    if before.story_points != after.story_points {
        changes.push(match after.story_points {
            Some(points) => format!("set the story points to {points}"),
            None => "removed the story points".into(),
        });
    }
    let edits = [
        (before.title != after.title, "changed the title"),
        (
            before.description != after.description,
            "edited the description",
        ),
        (before.spec != after.spec, "edited the spec"),
        (
            before.feature_ids != after.feature_ids,
            "changed the features",
        ),
    ];
    changes.extend(
        edits
            .into_iter()
            .filter(|(changed, _)| *changed)
            .map(|(_, text)| text.to_owned()),
    );
    Ok(changes)
}

async fn notify(
    db: &impl ConnectionTrait,
    task: &Task,
    actor: Uuid,
    changes: Vec<String>,
) -> AppResult<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let watchers = task_watchers::Entity::find()
        .filter(task_watchers::Column::TaskId.eq(task.id))
        .filter(task_watchers::Column::UserId.ne(actor))
        .all(db)
        .await?;
    if watchers.is_empty() {
        return Ok(());
    }
    let actor = users::Entity::find_by_id(actor)
        .one(db)
        .await?
        .map_or_else(|| "Someone".into(), |user| user.name);
    let rows = watchers.iter().flat_map(|watcher| {
        changes
            .iter()
            .map(|change| task_notifications::ActiveModel {
                user_id: Set(watcher.user_id),
                project_id: Set(task.project_id),
                task_id: Set(task.id),
                task_number: Set(task.task_number),
                task_title: Set(task.title.clone()),
                change: Set(format!("{actor} {change}")),
                ..Default::default()
            })
    });
    task_notifications::Entity::insert_many(rows)
        .exec_without_returning(db)
        .await?;
    Ok(())
}

/// Takes the changes of every task that has been quiet for `quiet`, grouped per watcher.
pub async fn take_due(db: &DatabaseConnection, quiet: Duration) -> AppResult<Vec<TaskUpdate>> {
    let created_at = || Expr::col(task_notifications::Column::CreatedAt);
    let now = Utc::now();
    let due: Vec<(Uuid, Uuid)> = task_notifications::Entity::find()
        .select_only()
        .columns([
            task_notifications::Column::TaskId,
            task_notifications::Column::UserId,
        ])
        .group_by(task_notifications::Column::TaskId)
        .group_by(task_notifications::Column::UserId)
        .having(
            created_at()
                .max()
                .lte(now - quiet)
                .or(created_at().min().lte(now - MAX_WAIT)),
        )
        .into_tuple()
        .all(db)
        .await?;
    let mut updates = Vec::new();
    for (task, user) in due {
        // Deleting first means a crash loses an update instead of sending it twice, and
        // two servers cannot both take it.
        let mut rows = task_notifications::Entity::delete_many()
            .filter(task_notifications::Column::TaskId.eq(task))
            .filter(task_notifications::Column::UserId.eq(user))
            .exec_with_returning(db)
            .await?;
        rows.sort_by_key(|row| row.created_at);
        updates.extend(prepare(db, rows).await?);
    }
    Ok(updates)
}

async fn prepare(
    db: &impl ConnectionTrait,
    rows: Vec<task_notifications::Model>,
) -> AppResult<Option<TaskUpdate>> {
    let Some(last) = rows.last().cloned() else {
        return Ok(None);
    };
    // Someone who left the project must not keep reading about it.
    let member = project_members::Entity::find_by_id((last.project_id, last.user_id))
        .find_also_related(users::Entity)
        .one(db)
        .await?;
    let Some((_, Some(user))) = member else {
        return Ok(None);
    };
    let Some(project) = projects::Entity::find_by_id(last.project_id)
        .one(db)
        .await?
    else {
        return Ok(None);
    };
    let email_enabled = project_integrations::Entity::find_by_id(last.project_id)
        .one(db)
        .await?
        .is_some_and(|settings| settings.email_enabled);
    let mut changes: Vec<String> = Vec::new();
    for row in rows {
        if !changes.contains(&row.change) {
            changes.push(row.change);
        }
    }
    Ok(Some(TaskUpdate {
        project_id: project.id,
        project_name: project.name,
        task_id: last.task_id,
        task_number: last.task_number,
        task_title: last.task_title,
        changes,
        recipient_name: user.name,
        email: (email_enabled && user.email_verified_at.is_some()).then_some(user.email),
        discord_id: user.discord_id,
    }))
}

pub fn spawn(db: DatabaseConnection, channels: Vec<Box<dyn TaskUpdateChannel>>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let updates = match take_due(&db, QUIET_PERIOD).await {
                Ok(updates) => updates,
                Err(error) => {
                    tracing::error!("task updates failed: {error}");
                    continue;
                }
            };
            for update in &updates {
                for channel in &channels {
                    if let Err(error) = channel.deliver(update).await {
                        tracing::error!("task update delivery failed: {error:#}");
                    }
                }
            }
        }
    });
}
