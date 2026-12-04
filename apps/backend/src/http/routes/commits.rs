use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    github::{account, commits},
    http::auth::{require_member, AuthUser},
    http::models::{Commit, SyncCommitsResponse, TaskCommitCount},
    http::state::AppState,
    http::Json,
};

#[utoipa::path(get, path = "/api/projects/{project_id}/commits", tag = "commits")]
pub async fn list_commits(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Commit>>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(commits::list(&state.db, project_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/tasks/{task_id}/commits",
    tag = "commits"
)]
pub async fn list_task_commits(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<Commit>>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(
        commits::for_task(&state.db, project_id, task_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/commits/sync",
    tag = "commits"
)]
pub async fn sync_commits(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<SyncCommitsResponse>> {
    require_member(&state, project_id, user.id).await?;
    let user_token = account::user_token(&state.db, user.id).await?;
    Ok(Json(
        commits::sync(
            &state.db,
            &state.events,
            project_id,
            user_token.as_deref(),
            state.github_token.as_deref(),
        )
        .await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/commit-counts",
    tag = "commits"
)]
pub async fn commit_counts(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<TaskCommitCount>>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(commits::counts(&state.db, project_id).await?))
}
