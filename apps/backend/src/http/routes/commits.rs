use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::routes::github_oauth::user_github_token,
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{Commit, SyncCommitsResponse, TaskCommitCount},
    vocabulary::RepoKind,
};

use crate::http::platform::{github, local_git};

const COMMIT_SELECT: &str = "SELECT c.id, c.project_id, c.repo_id, c.sha, c.message, c.author,
         c.committed_at, c.source, c.html_url, r.name AS repo_name
         FROM commits c
         JOIN project_repos r ON r.id = c.repo_id";

#[utoipa::path(get, path = "/api/projects/{project_id}/commits", tag = "commits")]
pub async fn list_commits(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Commit>>> {
    require_member(&state, project_id, user.id).await?;
    let commits = sqlx::query_as::<_, Commit>(&format!(
        "{COMMIT_SELECT}
         WHERE c.project_id = $1
         ORDER BY c.committed_at DESC NULLS LAST LIMIT 200"
    ))
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(commits))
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
    let commits = sqlx::query_as::<_, Commit>(&format!(
        "{COMMIT_SELECT}
         JOIN task_commits tc ON tc.commit_id = c.id
         WHERE tc.task_id = $1 AND c.project_id = $2
         ORDER BY c.committed_at DESC NULLS LAST"
    ))
    .bind(task_id)
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(commits))
}

async fn upsert_and_auto_link(
    state: &AppState,
    project_id: Uuid,
    repo_id: Uuid,
    commits: Vec<github::NormalizedCommit>,
) -> ApiResult<usize> {
    let mut count = 0;
    for c in commits {
        let row = sqlx::query_as::<_, (Uuid,)>(
            "INSERT INTO commits (project_id, repo_id, sha, message, author, committed_at, source, html_url)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (repo_id, sha) DO UPDATE SET
                message = EXCLUDED.message,
                author = EXCLUDED.author,
                committed_at = EXCLUDED.committed_at,
                html_url = COALESCE(EXCLUDED.html_url, commits.html_url)
             RETURNING id",
        )
        .bind(project_id)
        .bind(repo_id)
        .bind(&c.sha)
        .bind(&c.message)
        .bind(&c.author)
        .bind(c.committed_at)
        .bind(c.source)
        .bind(&c.html_url)
        .fetch_one(&state.db)
        .await?;
        count += 1;

        for num in local_git::extract_task_numbers(&c.message) {
            let task: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM tasks WHERE project_id = $1 AND task_number = $2")
                    .bind(project_id)
                    .bind(num)
                    .fetch_optional(&state.db)
                    .await?;
            if let Some((task_id,)) = task {
                sqlx::query(
                    "INSERT INTO task_commits (task_id, commit_id) VALUES ($1, $2)
                     ON CONFLICT DO NOTHING",
                )
                .bind(task_id)
                .bind(row.0)
                .execute(&state.db)
                .await?;
                state.events.broadcast(
                    project_id,
                    ProjectEvent::CommitLinked {
                        task_id,
                        commit_id: row.0,
                    },
                );
            }
        }
    }
    Ok(count)
}

#[derive(sqlx::FromRow)]
struct RepoSyncRow {
    id: Uuid,
    kind: RepoKind,
    github_repo: Option<String>,
    github_token: Option<String>,
    local_path: Option<String>,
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
    let repos = sqlx::query_as::<_, RepoSyncRow>(
        "SELECT id, kind, github_repo, github_token, local_path
         FROM project_repos WHERE project_id = $1 ORDER BY created_at",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    if repos.is_empty() {
        return Err(
            AppError::BadRequest("add at least one repository in project settings".into()).into(),
        );
    }

    let oauth_token = user_github_token(&state, user.id).await?;

    let mut total = 0usize;
    let mut errors = Vec::new();
    for repo in repos {
        let result = match repo.kind {
            RepoKind::Github => {
                let Some(name) = repo.github_repo.filter(|r| !r.is_empty()) else {
                    errors.push(format!("{}: missing github_repo", repo.id));
                    continue;
                };
                let token = repo
                    .github_token
                    .as_deref()
                    .filter(|t| !t.is_empty())
                    .or(oauth_token.as_deref())
                    .or(state.github_token.as_deref());
                github::fetch_commits(&name, token).await
            }
            RepoKind::Local => {
                let Some(path) = repo.local_path.filter(|p| !p.is_empty()) else {
                    errors.push(format!("{}: missing local_path", repo.id));
                    continue;
                };
                local_git::fetch_local_commits(&path).await
            }
        };

        match result {
            Ok(commits) => {
                total += upsert_and_auto_link(&state, project_id, repo.id, commits).await?;
            }
            Err(e) => errors.push(format!("{}: {e}", repo.id)),
        }
    }

    state
        .events
        .broadcast(project_id, ProjectEvent::CommitsSynced { count: total });

    if total == 0 && !errors.is_empty() {
        return Err(AppError::BadRequest(errors.join("; ")).into());
    }

    Ok(Json(SyncCommitsResponse {
        synced: total,
        errors,
    }))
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
    let rows = sqlx::query_as::<_, TaskCommitCount>(
        "SELECT t.id as task_id, COUNT(tc.commit_id) as count
         FROM tasks t
         LEFT JOIN task_commits tc ON tc.task_id = t.id
         WHERE t.project_id = $1
         GROUP BY t.id",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}
