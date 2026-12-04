//! Every repository, declared with [`repository!`](crate::repository): the SQL the
//! services and entry points run. A repository that a service holds behind a
//! trait declares that trait here too, so tests can swap in fakes.
//!
//! The free functions at the end are the SQL that HTTP handlers run inside their
//! own transactions.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{
        BoardColumn, ConnectedApp, CreateTaskRequest, DiscordSprintReminder, DiscordStalledTask,
        Feature, Project, Sprint, SprintDetail, SprintEndingEvent, SprintObjective,
        StalledTaskEvent, Task, UpdateTaskRequest,
    },
    vocabulary::{MemberRole, TaskPriority},
};

// ---------------------------------------------------------------------------
// Projects, columns, features and sprints
// ---------------------------------------------------------------------------

const DEFAULT_COLUMNS: [&str; 5] = ["Todo", "In progress", "Reviewing", "Validating", "Done"];

pub const SPRINT_COLS: &str = "id, project_id, name, goal, status, starts_on, ends_on,
                started_at, ended_at, created_at";

const TASK_COLS: &str = "id, project_id, column_id, assignee_id, sprint_id, title, description, spec, position, priority,
                task_number, created_at, updated_at";

const MEMBER_ROLE: &str = "SELECT role FROM project_members WHERE project_id = $1 AND user_id = $2";

crate::repository! {
    pub struct ProjectRepository;

    impl {
        fn member_role(project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
            |db| Ok(member_role(db, project_id, user_id).await?)
        }

        /// Projects the user is a member of, newest first.
        fn member_projects(user_id: Uuid) -> AppResult<Vec<Project>> {
            query_as fetch_all
            "SELECT p.id, p.name, p.slug, p.created_at
             FROM projects p
             JOIN project_members m ON m.project_id = p.id
             WHERE m.user_id = $1
             ORDER BY p.created_at DESC"
        }

        /// Creates a project owned by `owner_id` with the default board columns.
        fn create(owner_id: Uuid, name: &str, slug: &str) -> AppResult<Project> {
            |db| {
                let mut tx = db.begin().await?;
                let project = sqlx::query_as::<_, Project>(
                    "INSERT INTO projects (name, slug) VALUES ($1, $2)
                     RETURNING id, name, slug, created_at",
                )
                .bind(name)
                .bind(slug)
                .fetch_one(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO project_members (project_id, user_id, role) VALUES ($1, $2, 'owner')",
                )
                .bind(project.id)
                .bind(owner_id)
                .execute(&mut *tx)
                .await?;

                for (i, col) in DEFAULT_COLUMNS.iter().enumerate() {
                    sqlx::query(
                        "INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)",
                    )
                    .bind(project.id)
                    .bind(*col)
                    .bind(i as f64)
                    .execute(&mut *tx)
                    .await?;
                }

                sqlx::query("INSERT INTO project_integrations (project_id) VALUES ($1)")
                    .bind(project.id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
                Ok(project)
            }
        }

        fn columns(project_id: Uuid) -> AppResult<Vec<BoardColumn>> {
            |db| columns_of(db, project_id).await
        }

        /// Inserts a column before the final workflow column.
        fn insert_column(project_id: Uuid, name: &str) -> AppResult<BoardColumn> {
            |db| {
                let mut tx = db.begin().await?;
                lock_project_for_column_change(&mut tx, project_id).await?;
                require_unique_column_name(&mut tx, project_id, None, name).await?;

                let last_positions = sqlx::query_scalar(
                    "SELECT position FROM board_columns WHERE project_id = $1
                     ORDER BY position DESC, created_at DESC, id DESC LIMIT 2",
                )
                .bind(project_id)
                .fetch_all(&mut *tx)
                .await?;
                let position = position_before_last(&last_positions);
                let column = sqlx::query_as::<_, BoardColumn>(
                    "INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)
                     RETURNING id, project_id, name, position, created_at",
                )
                .bind(project_id)
                .bind(name)
                .bind(position)
                .fetch_one(&mut *tx)
                .await?;

                tx.commit().await?;
                Ok(column)
            }
        }
    }
}

crate::repository! {
    pub struct FeatureRepository;

    impl {
        fn member_role(project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
            |db| Ok(member_role(db, project_id, user_id).await?)
        }

        fn list(project_id: Uuid) -> AppResult<Vec<Feature>> {
            query_as fetch_all
            "SELECT id, project_id, name, description, color, created_at
             FROM features WHERE project_id = $1 ORDER BY created_at"
        }

        fn insert(project_id: Uuid, name: &str, description: &str, color: &str) -> AppResult<Feature> {
            query_as fetch_one
            "INSERT INTO features (project_id, name, description, color)
             VALUES ($1, $2, $3, $4)
             RETURNING id, project_id, name, description, color, created_at"
        }
    }
}

pub struct NewSprint<'a> {
    pub name: &'a str,
    pub goal: &'a str,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    /// Objective titles with their board positions.
    pub objectives: Vec<(f64, &'a str)>,
}

crate::repository! {
    pub struct SprintRepository;

    impl {
        fn member_role(project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
            |db| Ok(member_role(db, project_id, user_id).await?)
        }

        /// Sprints of a project, active first.
        fn list(project_id: Uuid) -> AppResult<Vec<SprintDetail>> {
            |db| {
                let sprints = sqlx::query_as::<_, Sprint>(&format!(
                    "SELECT {SPRINT_COLS} FROM sprints
                     WHERE project_id = $1
                     ORDER BY
                       CASE status WHEN 'active' THEN 0 WHEN 'planned' THEN 1 ELSE 2 END,
                       created_at DESC"
                ))
                .bind(project_id)
                .fetch_all(db)
                .await?;

                let mut out = Vec::with_capacity(sprints.len());
                for sprint in sprints {
                    let objectives = load_objectives(db, sprint.id).await?;
                    out.push(SprintDetail { sprint, objectives });
                }
                Ok(out)
            }
        }

        fn detail(project_id: Uuid, sprint_id: Uuid) -> AppResult<SprintDetail> {
            |db| load_detail(db, project_id, sprint_id).await
        }

        fn insert(project_id: Uuid, sprint: NewSprint<'_>) -> AppResult<SprintDetail> {
            |db| {
                let mut tx = db.begin().await?;
                lock_sprint_schedule(&mut tx, project_id).await?;
                let inserted = sqlx::query_as::<_, Sprint>(&format!(
                    "INSERT INTO sprints (project_id, name, goal, starts_on, ends_on)
                     VALUES ($1, $2, $3, $4, $5)
                     RETURNING {SPRINT_COLS}"
                ))
                .bind(project_id)
                .bind(sprint.name)
                .bind(sprint.goal)
                .bind(sprint.starts_on)
                .bind(sprint.ends_on)
                .fetch_one(&mut *tx)
                .await?;

                for (position, title) in sprint.objectives {
                    sqlx::query(
                        "INSERT INTO sprint_objectives (sprint_id, title, position) VALUES ($1, $2, $3)",
                    )
                    .bind(inserted.id)
                    .bind(title)
                    .bind(position)
                    .execute(&mut *tx)
                    .await?;
                }

                tx.commit().await?;
                load_detail(db, project_id, inserted.id).await
            }
        }

        /// Appends an objective after the sprint's last one.
        fn insert_objective(sprint_id: Uuid, title: &str) -> AppResult<SprintObjective> {
            query_as fetch_one
            "INSERT INTO sprint_objectives (sprint_id, title, position)
             VALUES ($1, $2, COALESCE((SELECT MAX(position) FROM sprint_objectives WHERE sprint_id = $1), -1) + 1)
             RETURNING id, sprint_id, title, done, position, created_at"
        }
    }
}

// ---------------------------------------------------------------------------
// Tasks
// ---------------------------------------------------------------------------

crate::repository! {
    pub struct PgTaskRepository;

    /// Task storage for the task service, shared by the board and Discord commands.
    pub trait TaskRepository {
        fn member_role(project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>> {
            query_scalar fetch_optional
            "SELECT role FROM project_members WHERE project_id = $1 AND user_id = $2"
        }

        fn create(project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
            |db| create_task(db, project_id, body).await
        }

        fn fetch_task(project_id: Uuid, task_id: Uuid) -> AppResult<Task> {
            |db| fetch_task(db, project_id, task_id).await
        }

        fn update(project_id: Uuid, task_id: Uuid, body: UpdateTaskRequest) -> AppResult<Task> {
            |db| update_task(db, project_id, task_id, body).await
        }

        fn move_to_column(
            project_id: Uuid,
            task_id: Uuid,
            column_id: Uuid,
            position: Option<f64>,
        ) -> AppResult<Task> {
            |db| move_task(db, project_id, task_id, column_id, position).await
        }

        fn delete(project_id: Uuid, task_id: Uuid) -> AppResult<()> {
            |db| {
                let res = sqlx::query("DELETE FROM tasks WHERE id = $1 AND project_id = $2")
                    .bind(task_id)
                    .bind(project_id)
                    .execute(db)
                    .await?;
                if res.rows_affected() == 0 {
                    return Err(AppError::NotFound);
                }
                Ok(())
            }
        }

        fn projects(user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
            query_as fetch_all
            "SELECT p.id, p.name FROM projects p
             JOIN project_members m ON m.project_id = p.id
             WHERE m.user_id = $1 AND strpos(lower(p.name), lower($2)) > 0
             ORDER BY lower(p.name), p.id LIMIT 25"
        }

        fn columns(project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
            query_as fetch_all
            "SELECT id, name FROM board_columns
             WHERE project_id = $1 AND strpos(lower(name), lower($2)) > 0
             ORDER BY position, id LIMIT 25"
        }

        fn tasks(project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>> {
            query_as fetch_all
            "SELECT task_number, title FROM tasks
             WHERE project_id = $1 AND task_number > 0 AND
                (strpos(lower(title), lower($2)) > 0 OR starts_with(task_number::text, ltrim($2, '#')))
             ORDER BY task_number DESC LIMIT 25"
        }

        fn linked_user(discord_id: &str) -> AppResult<Uuid> {
            |db| {
                sqlx::query_scalar("SELECT id FROM users WHERE discord_id = $1")
                    .bind(discord_id)
                    .fetch_optional(db)
                    .await?
                    .ok_or(AppError::Unauthorized)
            }
        }

        fn active_sprint(project_id: Uuid) -> AppResult<Option<Uuid>> {
            query_scalar fetch_optional
            "SELECT id FROM sprints WHERE project_id = $1 AND status = 'active'"
        }

        fn task_id(project_id: Uuid, number: i32) -> AppResult<Uuid> {
            |db| {
                sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1 AND task_number = $2")
                    .bind(project_id)
                    .bind(number)
                    .fetch_optional(db)
                    .await?
                    .ok_or(AppError::NotFound)
            }
        }

        fn columns_named(project_id: Uuid, name: &str) -> AppResult<Vec<(Uuid, bool)>> {
            query_as fetch_all
            "SELECT id, name = $2 AS exact FROM board_columns
             WHERE project_id = $1 AND CASE WHEN $3::uuid IS NULL THEN lower(name) = lower($2) ELSE id = $3 END
             ORDER BY exact DESC LIMIT 2"
                binds(project_id, name, Uuid::parse_str(name).ok())
        }
    }
}

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

#[derive(Debug, FromRow)]
pub struct EmailSprintReminder {
    #[sqlx(flatten)]
    pub event: SprintEndingEvent,
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
}

#[derive(Debug, FromRow)]
pub struct EmailStalledTask {
    #[sqlx(flatten)]
    pub event: StalledTaskEvent,
    pub recipient_id: Uuid,
    pub recipient_email: String,
    pub recipient_name: String,
}

crate::repository! {
    /// Finds the email reminders and alerts due, and records each delivery so it happens once.
    pub struct PgNotificationRepository;

    impl {
        fn email_sprint_reminders() -> anyhow::Result<Vec<EmailSprintReminder>> {
            query_as fetch_all
            "SELECT s.id AS sprint_id, s.name AS sprint_name, s.ends_on, p.id AS project_id,
                    p.name AS project_name, u.id AS user_id, u.email, u.name
             FROM sprints s
             JOIN projects p ON p.id = s.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_members m ON m.project_id = p.id
             JOIN users u ON u.id = m.user_id
             WHERE s.status = 'active'
               AND s.ends_on IS NOT NULL
               AND s.ends_on = CURRENT_DATE + 1
               AND i.email_enabled
               AND u.email_verified_at IS NOT NULL"
        }

        fn email_stalled_tasks() -> anyhow::Result<Vec<EmailStalledTask>> {
            query_as fetch_all
            "SELECT t.id AS task_id, t.task_number, t.title, c.name AS column_name,
                    t.column_entered_at, p.id AS project_id, p.name AS project_name,
                    p.stalled_task_days, a.name AS assignee_name, u.id AS recipient_id,
                    u.email AS recipient_email, u.name AS recipient_name
             FROM tasks t
             JOIN board_columns c ON c.id = t.column_id
             JOIN projects p ON p.id = t.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN users a ON a.id = t.assignee_id
             JOIN project_members m ON m.project_id = p.id
             JOIN users u ON u.id = m.user_id
             WHERE p.stalled_task_days > 0
               AND i.email_enabled
               AND t.assignee_id IS NOT NULL
               AND t.assignee_id <> u.id
               AND c.id <> (
                   SELECT last_column.id
                   FROM board_columns last_column
                   WHERE last_column.project_id = p.id
                   ORDER BY last_column.position DESC, last_column.created_at DESC, last_column.id DESC
                   LIMIT 1
               )
               AND t.column_entered_at <= NOW() - make_interval(days => p.stalled_task_days)
               AND u.email_verified_at IS NOT NULL"
        }

        fn claim(kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
            query execute
            "INSERT INTO email_dispatches (kind, dedupe_key) VALUES ($1, $2)
             ON CONFLICT (dedupe_key) DO NOTHING"
                => |done| done.rows_affected() > 0
        }
    }
}

crate::repository! {
    /// Finds the sprint reminders and stalled-task alerts due for each Discord
    /// destination, and records each delivery so it happens once.
    pub struct PgDiscordNotificationRepository;

    /// What Discord alert delivery needs from storage.
    pub trait DiscordNotificationRepository {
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

crate::repository! {
    /// Stalled-task alert settings, stored on the project row.
    pub struct PgAlertSettingsRepository;

    /// What the alert settings service needs from storage.
    pub trait AlertSettingsRepository {
        fn member_role(project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
            query_scalar fetch_optional
            "SELECT role FROM project_members WHERE project_id = $1 AND user_id = $2"
        }

        fn stalled_task_days(project_id: Uuid) -> AppResult<i32> {
            query_scalar fetch_one "SELECT stalled_task_days FROM projects WHERE id = $1"
        }

        fn set_stalled_task_days(project_id: Uuid, days: i32) -> AppResult<()> {
            query execute "UPDATE projects SET stalled_task_days = $2 WHERE id = $1"
        }
    }
}

// ---------------------------------------------------------------------------
// OAuth authorization server (guards the MCP endpoint). Secrets (client
// secrets, codes, tokens) are stored only as SHA-256 hashes.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: String,
    pub secret_hash: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct AuthorizationCode {
    pub code_hash: String,
    pub client_id: String,
    pub user_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scope: String,
    pub resource: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Grant {
    pub id: Uuid,
    pub client_id: String,
    pub user_id: Uuid,
    pub scope: String,
    pub resource: String,
    pub access_token_hash: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh_token_hash: String,
    pub refresh_expires_at: DateTime<Utc>,
    /// The refresh token this grant's current one replaced, kept to detect replays.
    pub previous_refresh_token_hash: Option<String>,
    pub created_at: DateTime<Utc>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// The outcome of presenting an authorization code at the token endpoint.
#[derive(Debug, Clone)]
pub enum CodeClaim {
    /// First redemption: the code is now marked used and tied to the grant about to be issued.
    Claimed(AuthorizationCode),
    /// The code was redeemed before.
    Reused,
    Unknown,
}

/// What `delete_stale` removes.
#[derive(Debug, Clone, Copy)]
pub struct CleanupCutoffs {
    /// Grants whose refresh token expired before this are removed.
    pub grants_expired_before: DateTime<Utc>,
    /// Codes that expired before this are removed once no grant issued from them is left.
    pub codes_expired_before: DateTime<Utc>,
    /// Clients registered before this that never completed a flow are removed.
    pub clients_registered_before: DateTime<Utc>,
}

crate::repository! {
    pub struct PgOAuthRepository;

    /// What the OAuth service needs from storage.
    pub trait OAuthRepository {
        fn insert_client(client: &OAuthClient) -> AppResult<()> {
            query execute
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method, secret_hash, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)"
                binds(&client.id, &client.name, &client.redirect_uris, &client.auth_method,
                      &client.secret_hash, client.created_at)
        }

        fn client(id: &str) -> AppResult<Option<OAuthClient>> {
            query_as fetch_optional
            "SELECT id, name, redirect_uris, auth_method, secret_hash, created_at
             FROM oauth_clients WHERE id = $1"
        }

        fn ensure_metadata_client(client: &OAuthClient) -> AppResult<()> {
            query execute
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method, created_at)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (id) DO NOTHING"
                binds(&client.id, &client.name, &client.redirect_uris, &client.auth_method,
                      client.created_at)
        }

        fn insert_code(code: &AuthorizationCode) -> AppResult<()> {
            query execute
            "INSERT INTO oauth_authorization_codes
                (code_hash, client_id, user_id, redirect_uri, code_challenge, scope, resource, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
                binds(&code.code_hash, &code.client_id, code.user_id, &code.redirect_uri,
                      &code.code_challenge, &code.scope, &code.resource, code.expires_at)
        }

        /// Marks the code used and records `grant_id` as the grant it issues, unless it was
        /// already used. Used codes are kept so a second redemption can revoke that grant.
        fn claim_code(code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim> {
            |db| {
                let claimed: Option<AuthorizationCode> = sqlx::query_as(
                    "UPDATE oauth_authorization_codes SET used_at = NOW(), grant_id = $2
                     WHERE code_hash = $1 AND used_at IS NULL
                     RETURNING code_hash, client_id, user_id, redirect_uri, code_challenge,
                               scope, resource, expires_at",
                )
                .bind(code_hash)
                .bind(grant_id)
                .fetch_optional(db)
                .await?;
                if let Some(code) = claimed {
                    return Ok(CodeClaim::Claimed(code));
                }
                let used: Option<String> = sqlx::query_scalar(
                    "SELECT code_hash FROM oauth_authorization_codes WHERE code_hash = $1",
                )
                .bind(code_hash)
                .fetch_optional(db)
                .await?;
                Ok(match used {
                    Some(_) => CodeClaim::Reused,
                    None => CodeClaim::Unknown,
                })
            }
        }

        /// Stores the grant issued from a claimed code and marks its client as having completed a
        /// flow. Returns false, storing nothing, when the code was revoked by a replay meanwhile.
        fn insert_grant(grant: &Grant, code_hash: &str) -> AppResult<bool> {
            |db| {
                let mut transaction = db.begin().await?;
                let live: Option<bool> = sqlx::query_scalar(
                    "SELECT revoked_at IS NULL FROM oauth_authorization_codes
                     WHERE code_hash = $1 FOR UPDATE",
                )
                .bind(code_hash)
                .fetch_optional(&mut *transaction)
                .await?;
                if live != Some(true) {
                    return Ok(false);
                }
                sqlx::query(
                    "INSERT INTO oauth_grants
                        (id, client_id, user_id, scope, resource, access_token_hash,
                         access_expires_at, refresh_token_hash, refresh_expires_at, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(grant.id)
                .bind(&grant.client_id)
                .bind(grant.user_id)
                .bind(&grant.scope)
                .bind(&grant.resource)
                .bind(&grant.access_token_hash)
                .bind(grant.access_expires_at)
                .bind(&grant.refresh_token_hash)
                .bind(grant.refresh_expires_at)
                .bind(grant.created_at)
                .execute(&mut *transaction)
                .await?;
                sqlx::query(
                    "UPDATE oauth_clients SET authorized_at = $2 WHERE id = $1 AND authorized_at IS NULL",
                )
                .bind(&grant.client_id)
                .bind(grant.created_at)
                .execute(&mut *transaction)
                .await?;
                transaction.commit().await?;
                Ok(true)
            }
        }

        fn grant_by_access_token(access_token_hash: &str) -> AppResult<Option<Grant>> {
            query_as fetch_optional
            "SELECT id, client_id, user_id, scope, resource, access_token_hash, access_expires_at,
                    refresh_token_hash, refresh_expires_at, previous_refresh_token_hash,
                    created_at, refreshed_at
             FROM oauth_grants WHERE access_token_hash = $1"
        }

        fn grant_by_refresh_token(refresh_token_hash: &str) -> AppResult<Option<Grant>> {
            query_as fetch_optional
            "SELECT id, client_id, user_id, scope, resource, access_token_hash, access_expires_at,
                    refresh_token_hash, refresh_expires_at, previous_refresh_token_hash,
                    created_at, refreshed_at
             FROM oauth_grants WHERE refresh_token_hash = $1"
        }

        /// Replaces the grant's tokens (and its previous refresh token hash) only while
        /// `previous_refresh_hash` is still current, so two concurrent refreshes with the same
        /// token cannot both succeed. The service treats the loser as a replay and revokes the grant.
        fn rotate_grant(previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool> {
            query execute
            "UPDATE oauth_grants
             SET access_token_hash = $3, access_expires_at = $4,
                 refresh_token_hash = $5, refresh_expires_at = $6,
                 previous_refresh_token_hash = $7, refreshed_at = $8
             WHERE id = $1 AND refresh_token_hash = $2"
                binds(grant.id, previous_refresh_hash, &grant.access_token_hash,
                      grant.access_expires_at, &grant.refresh_token_hash, grant.refresh_expires_at,
                      &grant.previous_refresh_token_hash, grant.refreshed_at)
                => |done| done.rows_affected() == 1
        }

        /// Revokes the grant whose previous refresh token is this one; returns whether one existed.
        fn delete_grant_by_previous_refresh_token(refresh_token_hash: &str) -> AppResult<bool> {
            query execute "DELETE FROM oauth_grants WHERE previous_refresh_token_hash = $1"
                => |done| done.rows_affected() > 0
        }

        /// Revokes a replayed code and the grant issued from it; returns whether a grant existed.
        /// Serialized with `insert_grant` on the code's row, so a grant still being issued is
        /// either deleted here or never stored.
        fn revoke_code(code_hash: &str) -> AppResult<bool> {
            |db| {
                let mut transaction = db.begin().await?;
                let issued: Option<Option<Uuid>> = sqlx::query_scalar(
                    "UPDATE oauth_authorization_codes SET revoked_at = COALESCE(revoked_at, NOW())
                     WHERE code_hash = $1 RETURNING grant_id",
                )
                .bind(code_hash)
                .fetch_optional(&mut *transaction)
                .await?;
                let Some(Some(grant_id)) = issued else {
                    transaction.commit().await?;
                    return Ok(false);
                };
                let result = sqlx::query("DELETE FROM oauth_grants WHERE id = $1")
                    .bind(grant_id)
                    .execute(&mut *transaction)
                    .await?;
                transaction.commit().await?;
                Ok(result.rows_affected() > 0)
            }
        }

        /// Revokes the client's grant whose current access or refresh token has this hash.
        fn delete_client_grant_by_token(client_id: &str, token_hash: &str) -> AppResult<bool> {
            query execute
            "DELETE FROM oauth_grants
             WHERE client_id = $1 AND (access_token_hash = $2 OR refresh_token_hash = $2)"
                => |done| done.rows_affected() > 0
        }

        /// The user's grants whose refresh token is still valid at `now`, newest first.
        fn connected_apps(user_id: Uuid, now: DateTime<Utc>) -> AppResult<Vec<ConnectedApp>> {
            query_as fetch_all
            "SELECT g.id, c.name AS client_name, g.created_at AS connected_at,
                    g.refreshed_at AS last_refreshed_at
             FROM oauth_grants g JOIN oauth_clients c ON c.id = g.client_id
             WHERE g.user_id = $1 AND g.refresh_expires_at > $2
             ORDER BY g.created_at DESC"
        }

        fn delete_user_grant(user_id: Uuid, id: Uuid) -> AppResult<bool> {
            query execute "DELETE FROM oauth_grants WHERE id = $1 AND user_id = $2"
                binds(id, user_id)
                => |done| done.rows_affected() > 0
        }

        /// Deletes expired grants, expired codes whose grant is gone, and abandoned clients.
        fn delete_stale(cutoffs: CleanupCutoffs) -> AppResult<()> {
            |db| {
                let mut transaction = db.begin().await?;
                sqlx::query("DELETE FROM oauth_grants WHERE refresh_expires_at <= $1")
                    .bind(cutoffs.grants_expired_before)
                    .execute(&mut *transaction)
                    .await?;
                sqlx::query(
                    "DELETE FROM oauth_authorization_codes c
                     WHERE c.expires_at <= $1
                       AND NOT EXISTS (SELECT 1 FROM oauth_grants g WHERE g.id = c.grant_id)",
                )
                .bind(cutoffs.codes_expired_before)
                .execute(&mut *transaction)
                .await?;
                sqlx::query("DELETE FROM oauth_clients WHERE authorized_at IS NULL AND created_at <= $1")
                    .bind(cutoffs.clients_registered_before)
                    .execute(&mut *transaction)
                    .await?;
                transaction.commit().await?;
                Ok(())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// SQL helpers for HTTP handlers that run their own transactions
// ---------------------------------------------------------------------------

pub async fn member_role(
    db: &PgPool,
    project_id: Uuid,
    user_id: Uuid,
) -> Result<Option<MemberRole>, sqlx::Error> {
    sqlx::query_scalar(MEMBER_ROLE)
        .bind(project_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

/// Board columns of a project, in board order.
pub async fn columns_of(db: &PgPool, project_id: Uuid) -> AppResult<Vec<BoardColumn>> {
    Ok(sqlx::query_as::<_, BoardColumn>(
        "SELECT id, project_id, name, position, created_at FROM board_columns
         WHERE project_id = $1 ORDER BY position",
    )
    .bind(project_id)
    .fetch_all(db)
    .await?)
}

pub async fn lock_project_for_column_change(
    db: &mut PgConnection,
    project_id: Uuid,
) -> AppResult<()> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects WHERE id = $1 FOR NO KEY UPDATE")
        .bind(project_id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

pub async fn require_unique_column_name(
    db: &mut PgConnection,
    project_id: Uuid,
    column_id: Option<Uuid>,
    name: &str,
) -> AppResult<()> {
    let existing_names = sqlx::query_scalar::<_, String>(
        "SELECT name FROM board_columns
         WHERE project_id = $1 AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind(project_id)
    .bind(column_id)
    .fetch_all(db)
    .await?;
    let name = name.to_lowercase();
    if existing_names
        .iter()
        .any(|existing| existing.trim().to_lowercase() == name)
    {
        return Err(AppError::BadRequest(
            "a column with this name already exists".into(),
        ));
    }
    Ok(())
}

pub async fn lock_sprint_schedule(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> AppResult<i32> {
    Ok(sqlx::query_scalar(
        "SELECT sprint_duration_days FROM projects WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(project_id)
    .fetch_one(&mut **tx)
    .await?)
}

pub async fn load_objectives(db: &PgPool, sprint_id: Uuid) -> AppResult<Vec<SprintObjective>> {
    Ok(sqlx::query_as::<_, SprintObjective>(
        "SELECT id, sprint_id, title, done, position, created_at
         FROM sprint_objectives
         WHERE sprint_id = $1
         ORDER BY position, created_at",
    )
    .bind(sprint_id)
    .fetch_all(db)
    .await?)
}

pub async fn load_detail(
    db: &PgPool,
    project_id: Uuid,
    sprint_id: Uuid,
) -> AppResult<SprintDetail> {
    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "SELECT {SPRINT_COLS} FROM sprints WHERE id = $1 AND project_id = $2"
    ))
    .bind(sprint_id)
    .bind(project_id)
    .fetch_optional(db)
    .await?
    .ok_or(AppError::NotFound)?;
    let objectives = load_objectives(db, sprint_id).await?;
    Ok(SprintDetail { sprint, objectives })
}

pub async fn attach_feature_ids(db: &PgPool, tasks: &mut [Task]) -> AppResult<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = tasks.iter().map(|t| t.id).collect();
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT tf.task_id, tf.feature_id
         FROM task_features tf
         JOIN features f ON f.id = tf.feature_id
         WHERE tf.task_id = ANY($1)
         ORDER BY f.created_at",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;

    let mut map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (task_id, feature_id) in rows {
        map.entry(task_id).or_default().push(feature_id);
    }
    for task in tasks.iter_mut() {
        task.feature_ids = map.remove(&task.id).unwrap_or_default();
    }
    Ok(())
}

fn position_before_last(last_positions: &[f64]) -> f64 {
    match last_positions {
        [last, previous, ..] => last.midpoint(*previous),
        [last] => last - 1.0,
        [] => 0.0,
    }
}

// Task writes span several statements and checks, so `PgTaskRepository` delegates here.

async fn ensure_assignee(
    db: &PgPool,
    project_id: Uuid,
    assignee_id: Option<Uuid>,
) -> AppResult<()> {
    let Some(uid) = assignee_id else {
        return Ok(());
    };
    if member_role(db, project_id, uid).await?.is_none() {
        return Err(AppError::BadRequest(
            "assignee must be a project member".into(),
        ));
    }
    Ok(())
}

async fn ensure_features(db: &PgPool, project_id: Uuid, feature_ids: &[Uuid]) -> AppResult<()> {
    if feature_ids.is_empty() {
        return Ok(());
    }
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM features WHERE project_id = $1 AND id = ANY($2)")
            .bind(project_id)
            .bind(feature_ids)
            .fetch_one(db)
            .await?;
    if count as usize != feature_ids.len() {
        return Err(AppError::BadRequest("invalid feature".into()));
    }
    Ok(())
}

async fn ensure_sprint(db: &PgPool, project_id: Uuid, sprint_id: Option<Uuid>) -> AppResult<()> {
    let Some(sid) = sprint_id else {
        return Ok(());
    };
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM sprints WHERE id = $1 AND project_id = $2")
            .bind(sid)
            .bind(project_id)
            .fetch_optional(db)
            .await?;
    if found.is_none() {
        return Err(AppError::BadRequest("invalid sprint".into()));
    }
    Ok(())
}

async fn ensure_column(db: &PgPool, project_id: Uuid, column_id: Uuid) -> AppResult<()> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM board_columns WHERE id = $1 AND project_id = $2")
            .bind(column_id)
            .bind(project_id)
            .fetch_optional(db)
            .await?;
    if found.is_none() {
        return Err(AppError::BadRequest("invalid column".into()));
    }
    Ok(())
}

async fn fetch_task(db: &PgPool, project_id: Uuid, task_id: Uuid) -> AppResult<Task> {
    let mut task = sqlx::query_as::<_, Task>(&format!(
        "SELECT {TASK_COLS} FROM tasks WHERE id = $1 AND project_id = $2"
    ))
    .bind(task_id)
    .bind(project_id)
    .fetch_optional(db)
    .await?
    .ok_or(AppError::NotFound)?;
    attach_feature_ids(db, std::slice::from_mut(&mut task)).await?;
    Ok(task)
}

async fn replace_task_features(db: &PgPool, task_id: Uuid, feature_ids: &[Uuid]) -> AppResult<()> {
    sqlx::query("DELETE FROM task_features WHERE task_id = $1")
        .bind(task_id)
        .execute(db)
        .await?;
    for fid in feature_ids {
        sqlx::query(
            "INSERT INTO task_features (task_id, feature_id) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
        )
        .bind(task_id)
        .bind(fid)
        .execute(db)
        .await?;
    }
    Ok(())
}

async fn create_task(db: &PgPool, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
    ensure_column(db, project_id, body.column_id).await?;
    let feature_ids = body.feature_ids.unwrap_or_default();
    ensure_features(db, project_id, &feature_ids).await?;
    ensure_assignee(db, project_id, body.assignee_id).await?;
    ensure_sprint(db, project_id, body.sprint_id).await?;
    let max: Option<f64> =
        sqlx::query_scalar("SELECT MAX(position) FROM tasks WHERE column_id = $1")
            .bind(body.column_id)
            .fetch_one(db)
            .await?;
    let position = max.unwrap_or(-1.0) + 1.0;
    let priority = body.priority.unwrap_or(TaskPriority::Medium);
    let inserted = sqlx::query_as::<_, Task>(&format!(
        "INSERT INTO tasks (project_id, column_id, assignee_id, sprint_id, title, description, position, priority)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING {TASK_COLS}"
    ))
    .bind(project_id)
    .bind(body.column_id)
    .bind(body.assignee_id)
    .bind(body.sprint_id)
    .bind(body.title)
    .bind(body.description.unwrap_or_default())
    .bind(position)
    .bind(priority)
    .fetch_one(db)
    .await?;

    replace_task_features(db, inserted.id, &feature_ids).await?;
    fetch_task(db, project_id, inserted.id).await
}

async fn update_task(
    db: &PgPool,
    project_id: Uuid,
    task_id: Uuid,
    body: UpdateTaskRequest,
) -> AppResult<Task> {
    ensure_assignee(db, project_id, body.assignee_id.flatten()).await?;
    ensure_sprint(db, project_id, body.sprint_id.flatten()).await?;
    if let Some(feature_ids) = &body.feature_ids {
        ensure_features(db, project_id, feature_ids).await?;
    }

    let updated = sqlx::query(
        "UPDATE tasks SET title = COALESCE($3, title), description = COALESCE($4, description),
            priority = COALESCE($5, priority), column_id = COALESCE($6, column_id),
            spec = COALESCE($7, spec), updated_at = NOW(),
            assignee_id = CASE WHEN $8 THEN $9 ELSE assignee_id END,
            sprint_id = CASE WHEN $10 THEN $11 ELSE sprint_id END,
            column_entered_at = CASE WHEN $6 IS NOT NULL AND column_id IS DISTINCT FROM $6
                                     THEN NOW() ELSE column_entered_at END
         WHERE id = $1 AND project_id = $2",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(body.title)
    .bind(body.description)
    .bind(body.priority)
    .bind(body.column_id)
    .bind(body.spec.map(sqlx::types::Json))
    .bind(body.assignee_id.is_some())
    .bind(body.assignee_id.flatten())
    .bind(body.sprint_id.is_some())
    .bind(body.sprint_id.flatten())
    .execute(db)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    if let Some(feature_ids) = body.feature_ids {
        replace_task_features(db, task_id, &feature_ids).await?;
    }
    fetch_task(db, project_id, task_id).await
}

async fn move_task(
    db: &PgPool,
    project_id: Uuid,
    task_id: Uuid,
    column_id: Uuid,
    position: Option<f64>,
) -> AppResult<Task> {
    ensure_column(db, project_id, column_id).await?;
    sqlx::query(
        "UPDATE tasks SET column_id = $3,
            position = COALESCE($4, (SELECT MAX(position) FROM tasks WHERE column_id = $3) + 1, 0),
            updated_at = NOW(),
            column_entered_at = CASE WHEN column_id IS DISTINCT FROM $3 THEN NOW() ELSE column_entered_at END
         WHERE id = $1 AND project_id = $2",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(column_id)
    .bind(position)
    .execute(db)
    .await?;
    fetch_task(db, project_id, task_id).await
}

#[cfg(test)]
#[test]
fn new_column_position_uses_the_end_of_the_workflow() {
    assert_eq!(position_before_last(&[4.0, 3.0]), 3.5);
    assert_eq!(position_before_last(&[4.0]), 3.0);
    assert_eq!(position_before_last(&[]), 0.0);
}
