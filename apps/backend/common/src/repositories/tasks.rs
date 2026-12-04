use crate::{
    error::{AppError, AppResult},
    models::{CreateTaskRequest, Task, UpdateTaskRequest},
    vocabulary::{MemberRole, TaskPriority},
};
use sqlx::PgPool;
use uuid::Uuid;

#[async_trait::async_trait]
pub trait TaskRepository: Send + Sync {
    async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>>;
    async fn create(&self, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task>;
    async fn fetch_task(&self, project_id: Uuid, task_id: Uuid) -> AppResult<Task>;
    async fn update(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task>;
    async fn move_to_column(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        column_id: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task>;
    async fn delete(&self, project_id: Uuid, task_id: Uuid) -> AppResult<()>;
    async fn projects(&self, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>>;
    async fn columns(&self, project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>>;
    async fn tasks(&self, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>>;
    async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid>;
    async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>>;
    async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid>;
    async fn columns_named(&self, project_id: Uuid, name: &str) -> AppResult<Vec<(Uuid, bool)>>;
}

pub struct PgTaskRepository {
    db: PgPool,
}

impl PgTaskRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

#[async_trait::async_trait]
impl TaskRepository for PgTaskRepository {
    async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>> {
        Ok(super::membership::member_role(&self.db, project, user).await?)
    }

    async fn create(&self, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
        create(&self.db, project_id, body).await
    }

    async fn fetch_task(&self, project_id: Uuid, task_id: Uuid) -> AppResult<Task> {
        fetch_task(&self.db, project_id, task_id).await
    }

    async fn update(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        update(&self.db, project_id, task_id, body).await
    }

    async fn move_to_column(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        column_id: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task> {
        move_to_column(&self.db, project_id, task_id, column_id, position).await
    }

    async fn delete(&self, project_id: Uuid, task_id: Uuid) -> AppResult<()> {
        delete(&self.db, project_id, task_id).await
    }

    async fn projects(&self, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        Ok(sqlx::query_as(
            "SELECT p.id, p.name FROM projects p
                 JOIN project_members m ON m.project_id = p.id
                 WHERE m.user_id = $1 AND strpos(lower(p.name), lower($2)) > 0
                 ORDER BY lower(p.name), p.id LIMIT 25",
        )
        .bind(user_id)
        .bind(query)
        .fetch_all(&self.db)
        .await?)
    }

    async fn columns(&self, project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        Ok(sqlx::query_as(
            "SELECT id, name FROM board_columns
                     WHERE project_id = $1 AND strpos(lower(name), lower($2)) > 0
                     ORDER BY position, id LIMIT 25",
        )
        .bind(project_id)
        .bind(query)
        .fetch_all(&self.db)
        .await?)
    }

    async fn tasks(&self, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>> {
        Ok(sqlx::query_as(
                    "SELECT task_number, title FROM tasks
                     WHERE project_id = $1 AND task_number > 0 AND
                        (strpos(lower(title), lower($2)) > 0 OR starts_with(task_number::text, ltrim($2, '#')))
                     ORDER BY task_number DESC LIMIT 25",
                )
                .bind(project_id)
                .bind(query)
                .fetch_all(&self.db)
                .await?)
    }

    async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid> {
        sqlx::query_scalar("SELECT id FROM users WHERE discord_id = $1")
            .bind(discord_id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(AppError::Unauthorized)
    }

    async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>> {
        Ok(
            sqlx::query_scalar(
                "SELECT id FROM sprints WHERE project_id = $1 AND status = 'active'",
            )
            .bind(project_id)
            .fetch_optional(&self.db)
            .await?,
        )
    }

    async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid> {
        sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1 AND task_number = $2")
            .bind(project_id)
            .bind(number)
            .fetch_optional(&self.db)
            .await?
            .ok_or(AppError::NotFound)
    }

    async fn columns_named(&self, project_id: Uuid, name: &str) -> AppResult<Vec<(Uuid, bool)>> {
        Ok(sqlx::query_as(
            "SELECT id, name = $2 AS exact FROM board_columns
             WHERE project_id = $1 AND CASE WHEN $3::uuid IS NULL THEN lower(name) = lower($2) ELSE id = $3 END
             ORDER BY exact DESC LIMIT 2",
        )
        .bind(project_id)
        .bind(name)
        .bind(Uuid::parse_str(name).ok())
        .fetch_all(&self.db)
        .await?)
    }
}

const TASK_COLS: &str = "id, project_id, column_id, assignee_id, sprint_id, title, description, spec, position, priority,
                task_number, created_at, updated_at";

async fn ensure_assignee(
    db: &PgPool,
    project_id: Uuid,
    assignee_id: Option<Uuid>,
) -> AppResult<()> {
    let Some(uid) = assignee_id else {
        return Ok(());
    };
    let ok: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM project_members WHERE project_id = $1 AND user_id = $2",
    )
    .bind(project_id)
    .bind(uid)
    .fetch_optional(db)
    .await?;
    if ok.is_none() {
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
    let count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM features WHERE project_id = $1 AND id = ANY($2)")
            .bind(project_id)
            .bind(feature_ids)
            .fetch_one(db)
            .await?;
    if count.0 as usize != feature_ids.len() {
        return Err(AppError::BadRequest("invalid feature".into()));
    }
    Ok(())
}

async fn ensure_sprint(db: &PgPool, project_id: Uuid, sprint_id: Option<Uuid>) -> AppResult<()> {
    let Some(sid) = sprint_id else {
        return Ok(());
    };
    let ok: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM sprints WHERE id = $1 AND project_id = $2")
            .bind(sid)
            .bind(project_id)
            .fetch_optional(db)
            .await?;
    if ok.is_none() {
        return Err(AppError::BadRequest("invalid sprint".into()));
    }
    Ok(())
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

    let mut map: std::collections::HashMap<Uuid, Vec<Uuid>> = std::collections::HashMap::new();
    for (task_id, feature_id) in rows {
        map.entry(task_id).or_default().push(feature_id);
    }
    for task in tasks.iter_mut() {
        task.feature_ids = map.remove(&task.id).unwrap_or_default();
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

async fn create(db: &PgPool, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
    let col: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM board_columns WHERE id = $1 AND project_id = $2")
            .bind(body.column_id)
            .bind(project_id)
            .fetch_optional(db)
            .await?;
    if col.is_none() {
        return Err(AppError::BadRequest("invalid column".into()));
    }
    let feature_ids = body.feature_ids.unwrap_or_default();
    ensure_features(db, project_id, &feature_ids).await?;
    ensure_assignee(db, project_id, body.assignee_id).await?;
    ensure_sprint(db, project_id, body.sprint_id).await?;
    let max: (Option<f64>,) =
        sqlx::query_as("SELECT MAX(position) FROM tasks WHERE column_id = $1")
            .bind(body.column_id)
            .fetch_one(db)
            .await?;
    let position = max.0.unwrap_or(-1.0) + 1.0;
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
    let task = fetch_task(db, project_id, inserted.id).await?;

    Ok(task)
}

async fn update(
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

    let task = fetch_task(db, project_id, task_id).await?;
    Ok(task)
}

async fn move_to_column(
    db: &PgPool,
    project_id: Uuid,
    task_id: Uuid,
    column_id: Uuid,
    position: Option<f64>,
) -> AppResult<Task> {
    let col: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM board_columns WHERE id = $1 AND project_id = $2")
            .bind(column_id)
            .bind(project_id)
            .fetch_optional(db)
            .await?;
    if col.is_none() {
        return Err(AppError::BadRequest("invalid column".into()));
    }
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

    let task = fetch_task(db, project_id, task_id).await?;
    Ok(task)
}

async fn delete(db: &PgPool, project_id: Uuid, task_id: Uuid) -> AppResult<()> {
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
