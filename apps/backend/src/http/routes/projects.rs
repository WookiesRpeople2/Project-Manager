use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{
    sea_query::{Expr, LockType},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{board_columns, features, project_members, projects, tasks, users},
    error::{AppError, AppResult},
    events::ProjectEvent,
    models::{
        AddMemberRequest, BoardColumn, CreateColumnRequest, CreateProjectRequest, Feature,
        OkResponse, Project, ProjectBoard, ProjectMemberView, Task, UpdateColumnRequest,
        UpdateProjectRequest,
    },
    services::{
        projects::{
            columns_of, lock_for_column_change, require_unique_column_name, validate_column_name,
        },
        tasks::attach_feature_ids,
    },
    vocabulary::MemberRole,
};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

async fn members_of(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    by_role: bool,
) -> AppResult<Vec<ProjectMemberView>> {
    let mut query = project_members::Entity::find()
        .select_only()
        .column_as(users::Column::Id, "user_id")
        .columns([users::Column::Email, users::Column::Name])
        .column(project_members::Column::Role)
        .inner_join(users::Entity)
        .filter(project_members::Column::ProjectId.eq(project_id));
    if by_role {
        query = query.order_by_asc(project_members::Column::Role);
    }
    Ok(query
        .order_by_asc(users::Column::Name)
        .into_model::<ProjectMemberView>()
        .all(db)
        .await?)
}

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
    let role = require_member(&state, project_id, user.id).await?;
    let project = projects::Entity::find_by_id(project_id)
        .one(&state.db)
        .await?
        .map(|project| Project::from((project, role)))
        .ok_or(AppError::NotFound)?;

    let columns = columns_of(&state.db, project_id).await?;

    let mut tasks: Vec<Task> = tasks::Entity::find()
        .filter(tasks::Column::ProjectId.eq(project_id))
        .order_by_asc(tasks::Column::Position)
        .all(&state.db)
        .await?
        .into_iter()
        .map(Task::from)
        .collect();
    attach_feature_ids(&state.db, &mut tasks).await?;

    let features = features::Entity::find()
        .filter(features::Column::ProjectId.eq(project_id))
        .order_by_asc(features::Column::CreatedAt)
        .all(&state.db)
        .await?
        .into_iter()
        .map(Feature::from)
        .collect();

    let members = members_of(&state.db, project_id, false).await?;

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
    let project = projects::Entity::find_by_id(project_id)
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    let project = match body.name {
        Some(name) => {
            let mut project = project.into_active_model();
            project.name = Set(name);
            project.update(&state.db).await?
        }
        None => project,
    };
    let project = Project::from((project, role));
    Ok(Json(project))
}

#[utoipa::path(get, path = "/api/projects/{project_id}/members", tag = "projects")]
pub async fn list_members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectMemberView>>> {
    require_member(&state, project_id, user.id).await?;
    let members = members_of(&state.db, project_id, true).await?;
    Ok(Json(members))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/members", tag = "projects")]
pub async fn add_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<AddMemberRequest>,
) -> ApiResult<Json<ProjectMemberView>> {
    Ok(Json(
        state.projects.set_member(user.id, project_id, body).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/members/{user_id}",
    tag = "projects"
)]
pub async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, user_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    state
        .projects
        .remove_member(user.id, project_id, user_id)
        .await?;
    Ok(Json(OkResponse { ok: true }))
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
    require_editor(&state, project_id, user.id).await?;
    if body.name.is_none() && body.position.is_none() && body.is_done.is_none() {
        return Err(AppError::BadRequest("name, position or is_done required".into()).into());
    }
    if body.is_done == Some(false) {
        return Err(AppError::BadRequest("mark another column as done instead".into()).into());
    }
    if body.position.is_some_and(|position| !position.is_finite()) {
        return Err(AppError::BadRequest("position must be finite".into()).into());
    }
    let name = body.name.as_deref().map(validate_column_name).transpose()?;

    let tx = state.db.begin().await?;
    lock_for_column_change(&tx, project_id).await?;
    let mut column = board_columns::Entity::find_by_id(column_id)
        .filter(board_columns::Column::ProjectId.eq(project_id))
        .one(&tx)
        .await?
        .ok_or(AppError::NotFound)?
        .into_active_model();
    if let Some(name) = name {
        column.name = Set(name.to_owned());
    }
    if let Some(position) = body.position {
        column.position = Set(position);
    }
    let mut updated = Vec::new();
    if body.is_done.is_some() {
        updated = board_columns::Entity::update_many()
            .col_expr(board_columns::Column::IsDone, Expr::value(false))
            .filter(board_columns::Column::ProjectId.eq(project_id))
            .filter(board_columns::Column::Id.ne(column_id))
            .filter(board_columns::Column::IsDone.eq(true))
            .exec_with_returning(&tx)
            .await?;
        column.is_done = Set(true);
    }
    let column = column.update(&tx).await?;
    updated.push(column.clone());
    if let Some(name) = name {
        require_unique_column_name(&tx, project_id, Some(column_id), name).await?;
    }

    tx.commit().await?;
    for column in updated {
        state.events.broadcast(
            project_id,
            ProjectEvent::ColumnUpdated {
                column: column.into(),
            },
        );
    }
    Ok(Json(column.into()))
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
    require_editor(&state, project_id, user.id).await?;
    let tx = state.db.begin().await?;
    lock_for_column_change(&tx, project_id).await?;
    let column = board_columns::Entity::find_by_id(column_id)
        .filter(board_columns::Column::ProjectId.eq(project_id))
        .lock(LockType::Update)
        .one(&tx)
        .await?
        .ok_or(AppError::NotFound)?;

    let task_count = tasks::Entity::find()
        .filter(tasks::Column::ColumnId.eq(column_id))
        .filter(tasks::Column::ProjectId.eq(project_id))
        .count(&tx)
        .await?;
    if task_count > 0 {
        return Err(
            AppError::BadRequest("move or delete tasks before removing column".into()).into(),
        );
    }

    let column_count = board_columns::Entity::find()
        .filter(board_columns::Column::ProjectId.eq(project_id))
        .count(&tx)
        .await?;
    if column_count == 1 {
        return Err(AppError::BadRequest("a board needs at least one column".into()).into());
    }
    if column.is_done {
        return Err(AppError::BadRequest(
            "mark another column as done before removing this one".into(),
        )
        .into());
    }

    board_columns::Entity::delete_by_id(column_id)
        .exec(&tx)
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
