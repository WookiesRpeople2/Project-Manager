use crate::error::{AppError, AppResult};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn projects(db: &PgPool, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.name FROM projects p
             JOIN project_members m ON m.project_id = p.id
             WHERE m.user_id = $1 AND strpos(lower(p.name), lower($2)) > 0
             ORDER BY lower(p.name), p.id LIMIT 25",
    )
    .bind(user_id)
    .bind(query)
    .fetch_all(db)
    .await?)
}

pub async fn columns(
    db: &PgPool,
    project_id: Uuid,
    query: String,
) -> AppResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, name FROM board_columns
                 WHERE project_id = $1 AND strpos(lower(name), lower($2)) > 0
                 ORDER BY position, id LIMIT 25",
    )
    .bind(project_id)
    .bind(query)
    .fetch_all(db)
    .await?)
}

pub async fn tasks(db: &PgPool, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>> {
    Ok(sqlx::query_as(
                "SELECT task_number, title FROM tasks
                 WHERE project_id = $1 AND task_number > 0 AND
                    (strpos(lower(title), lower($2)) > 0 OR starts_with(task_number::text, ltrim($2, '#')))
                 ORDER BY task_number DESC LIMIT 25",
            )
            .bind(project_id)
            .bind(query)
            .fetch_all(db)
            .await?)
}

pub async fn linked_user(db: &PgPool, discord_id: &str) -> AppResult<Uuid> {
    sqlx::query_scalar("SELECT id FROM users WHERE discord_id = $1")
        .bind(discord_id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::Unauthorized)
}

pub async fn active_sprint(db: &PgPool, project_id: Uuid) -> AppResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT id FROM sprints WHERE project_id = $1 AND status = 'active'")
            .bind(project_id)
            .fetch_optional(db)
            .await?,
    )
}

pub async fn task_id(db: &PgPool, project_id: Uuid, number: i32) -> AppResult<Uuid> {
    sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1 AND task_number = $2")
        .bind(project_id)
        .bind(number)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn columns_named(
    db: &PgPool,
    project_id: Uuid,
    name: &str,
) -> AppResult<Vec<(Uuid, bool)>> {
    Ok(sqlx::query_as(
        "SELECT id, name = $2 AS exact FROM board_columns
         WHERE project_id = $1 AND CASE WHEN $3::uuid IS NULL THEN lower(name) = lower($2) ELSE id = $3 END
         ORDER BY exact DESC LIMIT 2",
    )
    .bind(project_id)
    .bind(name)
    .bind(Uuid::parse_str(name).ok())
    .fetch_all(db)
    .await?)
}
