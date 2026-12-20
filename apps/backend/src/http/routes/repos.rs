use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::github::repos;
use crate::http::models::{CreateRepoRequest, OkResponse, ProjectRepo, UpdateRepoRequest};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

#[utoipa::path(get, path = "/api/projects/{project_id}/repos", tag = "repos")]
pub async fn list_repos(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectRepo>>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(repos::list(&state.db, project_id).await?))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/repos", tag = "repos")]
pub async fn create_repo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateRepoRequest>,
) -> ApiResult<Json<ProjectRepo>> {
    require_editor(&state, project_id, user.id).await?;
    Ok(Json(repos::create(&state.db, project_id, body).await?))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/repos/{repo_id}",
    tag = "repos"
)]
pub async fn update_repo(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, repo_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateRepoRequest>,
) -> ApiResult<Json<ProjectRepo>> {
    require_editor(&state, project_id, user.id).await?;
    Ok(Json(
        repos::update(&state.db, project_id, repo_id, body).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/repos/{repo_id}",
    tag = "repos"
)]
pub async fn delete_repo(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, repo_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_editor(&state, project_id, user.id).await?;
    repos::delete(&state.db, project_id, repo_id).await?;
    Ok(Json(OkResponse { ok: true }))
}
