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
    models::{CreateRepoRequest, OkResponse, ProjectRepo, UpdateRepoRequest},
    vocabulary::RepoKind,
};

#[utoipa::path(get, path = "/api/projects/{project_id}/repos", tag = "repos")]
pub async fn list_repos(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectRepo>>> {
    require_member(&state, project_id, user.id).await?;
    let repos = sqlx::query_as::<_, ProjectRepo>(
        "SELECT id, project_id, name, kind, github_repo, local_path, created_at,
                (github_token IS NOT NULL AND btrim(github_token) <> '') AS has_token
         FROM project_repos
         WHERE project_id = $1
         ORDER BY created_at",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(repos))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/repos", tag = "repos")]
pub async fn create_repo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateRepoRequest>,
) -> ApiResult<Json<ProjectRepo>> {
    require_member(&state, project_id, user.id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()).into());
    }

    let (github_repo, github_token, local_path) = match body.kind {
        RepoKind::Github => {
            let repo = body
                .github_repo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("github_repo required".into()))?;
            let token = body
                .github_token
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            (Some(repo.to_string()), token, None)
        }
        RepoKind::Local => {
            let path = body
                .local_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("local_path required".into()))?;
            (None, None, Some(path.to_string()))
        }
    };

    let repo = sqlx::query_as::<_, ProjectRepo>(
        "INSERT INTO project_repos (project_id, name, kind, github_repo, github_token, local_path)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, project_id, name, kind, github_repo, local_path, created_at,
                   (github_token IS NOT NULL AND btrim(github_token) <> '') AS has_token",
    )
    .bind(project_id)
    .bind(name)
    .bind(body.kind)
    .bind(github_repo)
    .bind(github_token)
    .bind(local_path)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(repo))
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
    require_member(&state, project_id, user.id).await?;
    let existing = sqlx::query_as::<_, (RepoKind,)>(
        "SELECT kind FROM project_repos WHERE id = $1 AND project_id = $2",
    )
    .bind(repo_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let github_repo = body
        .github_repo
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let local_path = body
        .local_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let clear_token = body.clear_token.unwrap_or(false);
    let new_token = body
        .github_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if existing.0 == RepoKind::Github && github_repo.is_none() && body.github_repo.is_some() {
        return Err(AppError::BadRequest("github_repo cannot be empty".into()).into());
    }
    if existing.0 == RepoKind::Local && local_path.is_none() && body.local_path.is_some() {
        return Err(AppError::BadRequest("local_path cannot be empty".into()).into());
    }

    let repo = sqlx::query_as::<_, ProjectRepo>(
        "UPDATE project_repos SET
            name = COALESCE($3, name),
            github_repo = CASE WHEN kind = 'github' THEN COALESCE($4, github_repo) ELSE github_repo END,
            local_path = CASE WHEN kind = 'local' THEN COALESCE($5, local_path) ELSE local_path END,
            github_token = CASE
                WHEN kind <> 'github' THEN github_token
                WHEN $6 THEN NULL
                WHEN $7::text IS NOT NULL THEN $7
                ELSE github_token
            END
         WHERE id = $1 AND project_id = $2
         RETURNING id, project_id, name, kind, github_repo, local_path, created_at,
                   (github_token IS NOT NULL AND btrim(github_token) <> '') AS has_token",
    )
    .bind(repo_id)
    .bind(project_id)
    .bind(name)
    .bind(github_repo)
    .bind(local_path)
    .bind(clear_token)
    .bind(new_token)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(repo))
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
    require_member(&state, project_id, user.id).await?;
    let res = sqlx::query("DELETE FROM project_repos WHERE id = $1 AND project_id = $2")
        .bind(repo_id)
        .bind(project_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(Json(OkResponse { ok: true }))
}
