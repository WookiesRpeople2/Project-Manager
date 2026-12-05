use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::http::models::{
    CreateTaskRequest, MoveTaskRequest, OkResponse, Task, UpdateTaskRequest,
};
use crate::{http::auth::AuthUser, http::state::AppState, http::Json};

#[utoipa::path(post, path = "/api/projects/{project_id}/tasks", tag = "tasks")]
pub async fn create_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateTaskRequest>,
) -> ApiResult<Json<Task>> {
    Ok(state
        .tasks
        .create(user.id, project_id, body)
        .await
        .map(Json)?)
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/tasks/{task_id}",
    tag = "tasks"
)]
pub async fn get_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Task>> {
    Ok(state
        .tasks
        .get(user.id, project_id, task_id)
        .await
        .map(Json)?)
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/tasks/{task_id}",
    tag = "tasks"
)]
pub async fn update_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateTaskRequest>,
) -> ApiResult<Json<Task>> {
    Ok(state
        .tasks
        .update(user.id, project_id, task_id, body)
        .await
        .map(Json)?)
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/tasks/{task_id}/move",
    tag = "tasks"
)]
pub async fn move_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<MoveTaskRequest>,
) -> ApiResult<Json<Task>> {
    Ok(state
        .tasks
        .move_to_column(
            user.id,
            project_id,
            task_id,
            body.column_id,
            Some(body.position),
        )
        .await
        .map(Json)?)
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/tasks/{task_id}",
    tag = "tasks"
)]
pub async fn delete_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    state.tasks.delete(user.id, project_id, task_id).await?;
    Ok(Json(OkResponse { ok: true }))
}
