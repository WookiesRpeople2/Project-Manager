use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{
        AddMemberRequest, BoardColumn, CreateColumnRequest, CreateProjectRequest, Feature,
        OkResponse, Project, ProjectBoard, ProjectMemberView, Task, UpdateColumnRequest,
        UpdateProjectRequest,
    },
    repositories::projects::{
        columns_of, lock_project_for_column_change, require_unique_column_name,
    },
    services::projects::validate_column_name,
    vocabulary::MemberRole,
};

#[utoipa::path(get, path = "/api/projects", tag = "projects")]
pub async fn list_projects(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<Project>>> {
    Ok(Json(state.projects.list(user.id).await?))
}

#[utoipa::path(post, path = "/api/projects", tag = "projects")]
pub async fn create_project(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateProjectRequest>,
) -> ApiResult<Json<Project>> {
    Ok(Json(state.projects.create(user.id, body).await?))
}

#[utoipa::path(get, path = "/api/projects/{project_id}", tag = "projects")]
pub async fn get_project(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<ProjectBoard>> {
    require_member(&state, project_id, user.id).await?;
    let project = sqlx::query_as::<_, Project>(
        "SELECT id, name, slug, created_at FROM projects WHERE id = $1",
    )
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let columns = columns_of(&state.db, project_id).await?;

    let mut tasks = sqlx::query_as::<_, Task>(
        "SELECT id, project_id, column_id, assignee_id, sprint_id, title, description, spec, position, priority,
                task_number, created_at, updated_at
         FROM tasks WHERE project_id = $1 ORDER BY position",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    common::repositories::tasks::attach_feature_ids(&state.db, &mut tasks).await?;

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
) -> ApiResult<Json<Project>> {
    let role = require_member(&state, project_id, user.id).await?;
    if role != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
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
) -> ApiResult<Json<Vec<ProjectMemberView>>> {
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
) -> ApiResult<Json<ProjectMemberView>> {
    let role = require_member(&state, project_id, user.id).await?;
    if role != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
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

#[utoipa::path(post, path = "/api/projects/{project_id}/columns", tag = "projects")]
pub async fn create_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateColumnRequest>,
) -> ApiResult<Json<BoardColumn>> {
    Ok(Json(
        state
            .projects
            .create_column(user.id, project_id, body)
            .await?,
    ))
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
) -> ApiResult<Json<BoardColumn>> {
    require_member(&state, project_id, user.id).await?;
    if body.name.is_none() && body.position.is_none() {
        return Err(AppError::BadRequest("name or position required".into()).into());
    }
    if body.position.is_some_and(|position| !position.is_finite()) {
        return Err(AppError::BadRequest("position must be finite".into()).into());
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
) -> ApiResult<Json<OkResponse>> {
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
        return Err(
            AppError::BadRequest("move or delete tasks before removing column".into()).into(),
        );
    }

    let column_count =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM board_columns WHERE project_id = $1")
            .bind(project_id)
            .fetch_one(&mut *tx)
            .await?;
    if column_count == 1 {
        return Err(AppError::BadRequest("a board needs at least one column".into()).into());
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
