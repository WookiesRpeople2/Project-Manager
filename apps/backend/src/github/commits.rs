//! Commit history: syncing it from each project repository and linking commits to
//! the tasks their messages mention (`#12`, `TASK-12`).

use sea_orm::{
    sea_query::{Expr, ExprTrait, NullOrdering, OnConflict, Order},
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select, Set,
};
use uuid::Uuid;

use super::{client, local_git, repos};
use crate::http::{
    entities::{commits, project_repos, task_commits, tasks},
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{Commit, SyncCommitsResponse, TaskCommitCount},
    vocabulary::RepoKind,
};

/// Commits with the name of the repository each came from, newest first.
fn with_repo_name(query: Select<commits::Entity>) -> Select<commits::Entity> {
    query
        .column_as(project_repos::Column::Name, "repo_name")
        .inner_join(project_repos::Entity)
        .order_by_with_nulls(
            commits::Column::CommittedAt,
            Order::Desc,
            NullOrdering::Last,
        )
}

/// The project's 200 most recent commits.
pub async fn list(db: &impl ConnectionTrait, project_id: Uuid) -> AppResult<Vec<Commit>> {
    Ok(
        with_repo_name(commits::Entity::find().filter(commits::Column::ProjectId.eq(project_id)))
            .limit(200)
            .into_model::<Commit>()
            .all(db)
            .await?,
    )
}

/// The commits linked to a task.
pub async fn for_task(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    task_id: Uuid,
) -> AppResult<Vec<Commit>> {
    Ok(with_repo_name(
        commits::Entity::find()
            .inner_join(task_commits::Entity)
            .filter(task_commits::Column::TaskId.eq(task_id))
            .filter(commits::Column::ProjectId.eq(project_id)),
    )
    .into_model::<Commit>()
    .all(db)
    .await?)
}

/// How many commits each of the project's tasks has.
pub async fn counts(
    db: &impl ConnectionTrait,
    project_id: Uuid,
) -> AppResult<Vec<TaskCommitCount>> {
    Ok(tasks::Entity::find()
        .select_only()
        .column_as(tasks::Column::Id, "task_id")
        .column_as(
            Expr::col((task_commits::Entity, task_commits::Column::CommitId)).count(),
            "count",
        )
        .left_join(task_commits::Entity)
        .filter(tasks::Column::ProjectId.eq(project_id))
        .group_by(tasks::Column::Id)
        .into_model::<TaskCommitCount>()
        .all(db)
        .await?)
}

/// Fetches every repository's history, stores new commits and links them to tasks.
/// A GitHub repository without its own token uses `user_token`, then `fallback_token`.
pub async fn sync(
    db: &impl ConnectionTrait,
    events: &ProjectEvents,
    project_id: Uuid,
    user_token: Option<&str>,
    fallback_token: Option<&str>,
) -> AppResult<SyncCommitsResponse> {
    let repos = repos::all(db, project_id).await?;
    if repos.is_empty() {
        return Err(AppError::BadRequest(
            "add at least one repository in project settings".into(),
        ));
    }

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
                    .or(user_token)
                    .or(fallback_token);
                client::fetch_commits(&name, token).await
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
            Ok(commits) => total += store(db, events, project_id, repo.id, commits).await?,
            Err(e) => errors.push(format!("{}: {e}", repo.id)),
        }
    }

    events.broadcast(project_id, ProjectEvent::CommitsSynced { count: total });

    if total == 0 && !errors.is_empty() {
        return Err(AppError::BadRequest(errors.join("; ")));
    }
    Ok(SyncCommitsResponse {
        synced: total,
        errors,
    })
}

/// Upserts the repository's commits and links each to the tasks its message mentions.
async fn store(
    db: &impl ConnectionTrait,
    events: &ProjectEvents,
    project_id: Uuid,
    repo_id: Uuid,
    fetched: Vec<client::NormalizedCommit>,
) -> AppResult<usize> {
    let mut count = 0;
    for commit in fetched {
        let task_numbers = local_git::extract_task_numbers(&commit.message);
        let stored = commits::Entity::insert(commits::ActiveModel {
            project_id: Set(project_id),
            repo_id: Set(repo_id),
            sha: Set(commit.sha),
            message: Set(commit.message),
            author: Set(commit.author),
            committed_at: Set(commit.committed_at),
            source: Set(commit.source),
            html_url: Set(commit.html_url),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::columns([commits::Column::RepoId, commits::Column::Sha])
                .update_columns([
                    commits::Column::Message,
                    commits::Column::Author,
                    commits::Column::CommittedAt,
                ])
                .value(
                    commits::Column::HtmlUrl,
                    Expr::cust("COALESCE(EXCLUDED.html_url, commits.html_url)"),
                )
                .to_owned(),
        )
        .exec_with_returning(db)
        .await?;
        count += 1;

        for number in task_numbers {
            let task: Option<Uuid> = tasks::Entity::find()
                .select_only()
                .column(tasks::Column::Id)
                .filter(tasks::Column::ProjectId.eq(project_id))
                .filter(tasks::Column::TaskNumber.eq(number))
                .into_tuple()
                .one(db)
                .await?;
            let Some(task_id) = task else {
                continue;
            };
            task_commits::Entity::insert(task_commits::ActiveModel {
                task_id: Set(task_id),
                commit_id: Set(stored.id),
            })
            .on_conflict_do_nothing()
            .exec_without_returning(db)
            .await?;
            events.broadcast(
                project_id,
                ProjectEvent::CommitLinked {
                    task_id,
                    commit_id: stored.id,
                },
            );
        }
    }
    Ok(count)
}
