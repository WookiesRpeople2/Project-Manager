use axum::extract::{Path, State};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::http::{
    auth::{require_member, AuthUser},
    entities::task_watchers,
    models::{OkResponse, TaskWatchers},
    services::{tasks::find_task, watchers},
    state::AppState,
    ApiResult, Json,
};

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/tasks/{task_id}/watchers",
    tag = "watchers"
)]
pub async fn list_watchers(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<TaskWatchers>> {
    require_member(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    let watchers = task_watchers::Entity::find()
        .filter(task_watchers::Column::TaskId.eq(task_id))
        .all(&state.db)
        .await?;
    Ok(Json(TaskWatchers {
        user_ids: watchers.into_iter().map(|row| row.user_id).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/api/projects/{project_id}/tasks/{task_id}/watch",
    tag = "watchers"
)]
pub async fn watch_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    watchers::watch(&state.db, task_id, user.id).await?;
    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/tasks/{task_id}/watch",
    tag = "watchers"
)]
pub async fn unwatch_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    watchers::unwatch(&state.db, task_id, user.id).await?;
    Ok(Json(OkResponse { ok: true }))
}
