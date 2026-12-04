//! The GitHub and local git repositories a project pulls commits from.

use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, QueryFilter,
    QueryOrder, Set, TryIntoModel,
};
use uuid::Uuid;

use crate::http::{
    entities::project_repos as repos,
    error::{AppError, AppResult},
    models::{CreateRepoRequest, ProjectRepo, UpdateRepoRequest},
    vocabulary::RepoKind,
};

impl From<repos::Model> for ProjectRepo {
    fn from(row: repos::Model) -> Self {
        Self {
            has_token: row
                .github_token
                .as_deref()
                .is_some_and(|token| !token.trim().is_empty()),
            id: row.id,
            project_id: row.project_id,
            name: row.name,
            kind: row.kind,
            github_repo: row.github_repo,
            local_path: row.local_path,
            created_at: row.created_at,
        }
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The project's repositories, oldest first.
pub async fn list(db: &impl ConnectionTrait, project_id: Uuid) -> AppResult<Vec<ProjectRepo>> {
    Ok(all(db, project_id)
        .await?
        .into_iter()
        .map(ProjectRepo::from)
        .collect())
}

/// The project's repositories with their tokens, oldest first.
pub(crate) async fn all(
    db: &impl ConnectionTrait,
    project_id: Uuid,
) -> AppResult<Vec<repos::Model>> {
    Ok(repos::Entity::find()
        .filter(repos::Column::ProjectId.eq(project_id))
        .order_by_asc(repos::Column::CreatedAt)
        .all(db)
        .await?)
}

pub async fn create(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    body: CreateRepoRequest,
) -> AppResult<ProjectRepo> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()));
    }

    let (github_repo, github_token, local_path) = match body.kind {
        RepoKind::Github => {
            let repo = non_empty(body.github_repo.as_deref())
                .ok_or_else(|| AppError::BadRequest("github_repo required".into()))?;
            let token = non_empty(body.github_token.as_deref()).map(str::to_string);
            (Some(repo.to_string()), token, None)
        }
        RepoKind::Local => {
            let path = non_empty(body.local_path.as_deref())
                .ok_or_else(|| AppError::BadRequest("local_path required".into()))?;
            (None, None, Some(path.to_string()))
        }
    };

    let repo = repos::ActiveModel {
        project_id: Set(project_id),
        name: Set(name.to_owned()),
        kind: Set(body.kind),
        github_repo: Set(github_repo),
        github_token: Set(github_token),
        local_path: Set(local_path),
        ..Default::default()
    }
    .insert(db)
    .await?;
    Ok(repo.into())
}

/// Renames the repository and changes its source; the fields of the other kind stay put.
pub async fn update(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    repo_id: Uuid,
    body: UpdateRepoRequest,
) -> AppResult<ProjectRepo> {
    let existing = repos::Entity::find_by_id(repo_id)
        .filter(repos::Column::ProjectId.eq(project_id))
        .one(db)
        .await?
        .ok_or(AppError::NotFound)?;

    let name = non_empty(body.name.as_deref());
    let github_repo = non_empty(body.github_repo.as_deref());
    let local_path = non_empty(body.local_path.as_deref());
    let clear_token = body.clear_token.unwrap_or(false);
    let new_token = non_empty(body.github_token.as_deref());

    if existing.kind == RepoKind::Github && github_repo.is_none() && body.github_repo.is_some() {
        return Err(AppError::BadRequest("github_repo cannot be empty".into()));
    }
    if existing.kind == RepoKind::Local && local_path.is_none() && body.local_path.is_some() {
        return Err(AppError::BadRequest("local_path cannot be empty".into()));
    }

    let kind = existing.kind;
    let mut repo = existing.into_active_model();
    if let Some(name) = name {
        repo.name = Set(name.to_owned());
    }
    match kind {
        RepoKind::Github => {
            if let Some(github_repo) = github_repo {
                repo.github_repo = Set(Some(github_repo.to_owned()));
            }
            if clear_token {
                repo.github_token = Set(None);
            } else if let Some(token) = new_token {
                repo.github_token = Set(Some(token.to_owned()));
            }
        }
        RepoKind::Local => {
            if let Some(local_path) = local_path {
                repo.local_path = Set(Some(local_path.to_owned()));
            }
        }
    }
    let repo = if repo.is_changed() {
        repo.update(db).await?
    } else {
        repo.try_into_model()?
    };
    Ok(repo.into())
}

pub async fn delete(db: &impl ConnectionTrait, project_id: Uuid, repo_id: Uuid) -> AppResult<()> {
    let deleted = repos::Entity::delete_many()
        .filter(repos::Column::Id.eq(repo_id))
        .filter(repos::Column::ProjectId.eq(project_id))
        .exec(db)
        .await?;
    if deleted.rows_affected == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}
