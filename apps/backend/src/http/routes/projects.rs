use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::ProjectEvent,
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
    models::{
        AddMemberRequest, BoardColumn, CreateColumnRequest, CreateProjectRequest, Feature,
        OkResponse, Project, ProjectBoard, ProjectMemberView, Task, UpdateColumnRequest,
        UpdateProjectRequest,
    },
    vocabulary::MemberRole,
};

fn slugify(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        format!("project-{}", &Uuid::new_v4().to_string()[..8])
    } else {
        format!("{}-{}", s, &Uuid::new_v4().to_string()[..6])
    }
}

#[utoipa::path(get, path = "/api/projects", tag = "projects")]
pub async fn list_projects(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Project>>> {
    Ok(Json(member_projects(&state, &user).await?))
}

/// Projects the user is a member of, newest first.
pub async fn member_projects(state: &AppState, user: &AuthUser) -> AppResult<Vec<Project>> {
    let projects = sqlx::query_as::<_, Project>(
        "SELECT p.id, p.name, p.slug, p.created_at
         FROM projects p
         JOIN project_members m ON m.project_id = p.id
         WHERE m.user_id = $1
         ORDER BY p.created_at DESC",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    Ok(projects)
}

/// Board columns of a project the user is a member of, in board order.
pub async fn project_columns(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
) -> AppResult<Vec<BoardColumn>> {
    require_member(state, project_id, user.id).await?;
    columns_of(state, project_id).await
}

async fn columns_of(state: &AppState, project_id: Uuid) -> AppResult<Vec<BoardColumn>> {
    let columns = sqlx::query_as::<_, BoardColumn>(
        "SELECT id, project_id, name, position, created_at FROM board_columns
         WHERE project_id = $1 ORDER BY position",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(columns)
}

#[utoipa::path(post, path = "/api/projects", tag = "projects")]
pub async fn create_project(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateProjectRequest>,
) -> AppResult<Json<Project>> {
    Ok(Json(insert_project(&state, &user, body).await?))
}

/// Creates a project owned by the user with the default board columns.
pub async fn insert_project(
    state: &AppState,
    user: &AuthUser,
    body: CreateProjectRequest,
) -> AppResult<Project> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()));
    }
    let slug = slugify(name);
    let mut tx = state.db.begin().await?;
    let project = sqlx::query_as::<_, Project>(
        "INSERT INTO projects (name, slug) VALUES ($1, $2)
         RETURNING id, name, slug, created_at",
    )
    .bind(name)
    .bind(&slug)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO project_members (project_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(project.id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;

    let defaults = ["Todo", "In progress", "Reviewing", "Validating", "Done"];
    for (i, col) in defaults.iter().enumerate() {
        sqlx::query("INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)")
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

#[utoipa::path(get, path = "/api/projects/{project_id}", tag = "projects")]
pub async fn get_project(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> AppResult<Json<ProjectBoard>> {
    require_member(&state, project_id, user.id).await?;
    let project = sqlx::query_as::<_, Project>(
        "SELECT id, name, slug, created_at FROM projects WHERE id = $1",
    )
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let columns = columns_of(&state, project_id).await?;

    let mut tasks = sqlx::query_as::<_, Task>(
        "SELECT id, project_id, column_id, assignee_id, sprint_id, title, description, spec, position, priority,
                task_number, created_at, updated_at
         FROM tasks WHERE project_id = $1 ORDER BY position",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    crate::repositories::tasks::attach_feature_ids(&state.db, &mut tasks).await?;

    let features = sqlx::query_as::<_, Feature>(
        "SELECT id, project_id, name, description, color, created_at
         FROM features WHERE project_id = $1 ORDER BY created_at",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    let members = sqlx::query_as::<_, ProjectMemberView>(
        "SELECT u.id as user_id, u.email, u.name, m.role
         FROM project_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.project_id = $1
         ORDER BY u.name",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    Ok(Json(ProjectBoard {
        project,
        columns,
        tasks,
        features,
        members,
    }))
}

#[utoipa::path(patch, path = "/api/projects/{project_id}", tag = "projects")]
pub async fn update_project(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<UpdateProjectRequest>,
) -> AppResult<Json<Project>> {
    let role = require_member(&state, project_id, user.id).await?;
    if role != MemberRole::Owner {
        return Err(AppError::Forbidden);
    }
    let project = sqlx::query_as::<_, Project>(
        "UPDATE projects SET name = COALESCE($2, name)
         WHERE id = $1
         RETURNING id, name, slug, created_at",
    )
    .bind(project_id)
    .bind(body.name)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(project))
}

#[utoipa::path(get, path = "/api/projects/{project_id}/members", tag = "projects")]
pub async fn list_members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> AppResult<Json<Vec<ProjectMemberView>>> {
    require_member(&state, project_id, user.id).await?;
    let members = sqlx::query_as::<_, ProjectMemberView>(
        "SELECT u.id as user_id, u.email, u.name, m.role
         FROM project_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.project_id = $1
         ORDER BY m.role, u.name",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(members))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/members", tag = "projects")]
pub async fn add_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<AddMemberRequest>,
) -> AppResult<Json<ProjectMemberView>> {
    let role = require_member(&state, project_id, user.id).await?;
    if role != MemberRole::Owner {
        return Err(AppError::Forbidden);
    }
    let member_role = body.role.unwrap_or(MemberRole::Member);
    let target = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, email, name FROM users WHERE email = $1",
    )
    .bind(body.email.trim().to_lowercase())
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::BadRequest("user not found".into()))?;

    sqlx::query(
        "INSERT INTO project_members (project_id, user_id, role) VALUES ($1, $2, $3)
         ON CONFLICT (project_id, user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind(project_id)
    .bind(target.0)
    .bind(member_role)
    .execute(&state.db)
    .await?;

    Ok(Json(ProjectMemberView {
        user_id: target.0,
        email: target.1,
        name: target.2,
        role: member_role,
    }))
}

fn validate_column_name(name: &str) -> AppResult<&str> {
    let name = name.trim();
    if !(1..=60).contains(&name.chars().count()) {
        return Err(AppError::BadRequest(
            "column name must be 1 to 60 characters".into(),
        ));
    }
    Ok(name)
}

async fn lock_project_for_column_change(
    db: &mut sqlx::PgConnection,
    project_id: Uuid,
) -> AppResult<()> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects WHERE id = $1 FOR NO KEY UPDATE")
        .bind(project_id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

async fn require_unique_column_name(
    db: &mut sqlx::PgConnection,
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

#[utoipa::path(post, path = "/api/projects/{project_id}/columns", tag = "projects")]
pub async fn create_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateColumnRequest>,
) -> AppResult<Json<BoardColumn>> {
    Ok(Json(insert_column(&state, &user, project_id, body).await?))
}

/// Inserts a column before the final workflow column and broadcasts it.
pub async fn insert_column(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
    body: CreateColumnRequest,
) -> AppResult<BoardColumn> {
    require_member(state, project_id, user.id).await?;
    let name = validate_column_name(&body.name)?;
    let mut tx = state.db.begin().await?;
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
    let col = sqlx::query_as::<_, BoardColumn>(
        "INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)
         RETURNING id, project_id, name, position, created_at",
    )
    .bind(project_id)
    .bind(name)
    .bind(position)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::ColumnCreated {
            column: col.clone(),
        },
    );
    Ok(col)
}

fn position_before_last(last_positions: &[f64]) -> f64 {
    match last_positions {
        [last, previous, ..] => last.midpoint(*previous),
        [last] => last - 1.0,
        [] => 0.0,
    }
}

#[cfg(test)]
#[test]
fn new_column_position_uses_the_end_of_the_workflow() {
    assert_eq!(position_before_last(&[4.0, 3.0]), 3.5);
    assert_eq!(position_before_last(&[4.0]), 3.0);
    assert_eq!(position_before_last(&[]), 0.0);
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/columns/{column_id}",
    tag = "projects"
)]
pub async fn update_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, column_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateColumnRequest>,
) -> AppResult<Json<BoardColumn>> {
    require_member(&state, project_id, user.id).await?;
    if body.name.is_none() && body.position.is_none() {
        return Err(AppError::BadRequest("name or position required".into()));
    }
    if body.position.is_some_and(|position| !position.is_finite()) {
        return Err(AppError::BadRequest("position must be finite".into()));
    }
    let name = body.name.as_deref().map(validate_column_name).transpose()?;

    let mut tx = state.db.begin().await?;
    lock_project_for_column_change(&mut tx, project_id).await?;
    let column = sqlx::query_as::<_, BoardColumn>(
        "UPDATE board_columns SET name = COALESCE($3, name), position = COALESCE($4, position)
         WHERE id = $1 AND project_id = $2
         RETURNING id, project_id, name, position, created_at",
    )
    .bind(column_id)
    .bind(project_id)
    .bind(name)
    .bind(body.position)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if let Some(name) = name {
        require_unique_column_name(&mut tx, project_id, Some(column_id), name).await?;
    }

    tx.commit().await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::ColumnUpdated {
            column: column.clone(),
        },
    );
    Ok(Json(column))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/columns/{column_id}",
    tag = "projects"
)]
pub async fn delete_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, column_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let mut tx = state.db.begin().await?;
    lock_project_for_column_change(&mut tx, project_id).await?;
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM board_columns WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(column_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;

    let task_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM tasks WHERE column_id = $1 AND project_id = $2",
    )
    .bind(column_id)
    .bind(project_id)
    .fetch_one(&mut *tx)
    .await?;
    if task_count > 0 {
        return Err(AppError::BadRequest(
            "move or delete tasks before removing column".into(),
        ));
    }

    let column_count =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM board_columns WHERE project_id = $1")
            .bind(project_id)
            .fetch_one(&mut *tx)
            .await?;
    if column_count == 1 {
        return Err(AppError::BadRequest(
            "a board needs at least one column".into(),
        ));
    }

    sqlx::query("DELETE FROM board_columns WHERE id = $1 AND project_id = $2")
        .bind(column_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    state
        .events
        .broadcast(project_id, ProjectEvent::ColumnDeleted { column_id });
    Ok(Json(OkResponse { ok: true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_name_is_trimmed() {
        assert_eq!(
            validate_column_name("  In progress\n").unwrap(),
            "In progress"
        );
    }

    #[test]
    fn column_name_length_counts_characters() {
        for name in ["".into(), " \t".into(), "é".repeat(61)] {
            assert!(matches!(
                validate_column_name(&name),
                Err(AppError::BadRequest(_))
            ));
        }
        for name in ["é".to_owned(), "é".repeat(60)] {
            assert_eq!(validate_column_name(&name).unwrap(), name);
        }
    }
}
