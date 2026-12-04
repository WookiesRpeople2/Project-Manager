use crate::http::ApiResult;
use axum::extract::{Path, State};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{DocFolder, OkResponse},
};

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFolderRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFolderRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "common::models::nullable")]
    pub parent_id: Option<Option<Uuid>>,
}

#[utoipa::path(get, path = "/api/projects/{project_id}/folders", tag = "folders")]
pub async fn list_folders(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DocFolder>>> {
    require_member(&state, project_id, user.id).await?;
    let folders = sqlx::query_as::<_, DocFolder>(
        "SELECT id, project_id, parent_id, name, created_at
         FROM document_folders WHERE project_id = $1
         ORDER BY name",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(folders))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/folders", tag = "folders")]
pub async fn create_folder(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateFolderRequest>,
) -> ApiResult<Json<DocFolder>> {
    require_member(&state, project_id, user.id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()).into());
    }
    if let Some(parent_id) = body.parent_id {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM document_folders WHERE id = $1 AND project_id = $2")
                .bind(parent_id)
                .bind(project_id)
                .fetch_optional(&state.db)
                .await?;
        if ok.is_none() {
            return Err(AppError::BadRequest("invalid parent folder".into()).into());
        }
    }
    let folder = sqlx::query_as::<_, DocFolder>(
        "INSERT INTO document_folders (project_id, parent_id, name)
         VALUES ($1, $2, $3)
         RETURNING id, project_id, parent_id, name, created_at",
    )
    .bind(project_id)
    .bind(body.parent_id)
    .bind(name)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::FolderCreated {
            folder: folder.clone(),
        },
    );
    Ok(Json(folder))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/folders/{folder_id}",
    tag = "folders"
)]
pub async fn update_folder(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, folder_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateFolderRequest>,
) -> ApiResult<Json<DocFolder>> {
    require_member(&state, project_id, user.id).await?;
    let existing = sqlx::query_as::<_, DocFolder>(
        "SELECT id, project_id, parent_id, name, created_at
         FROM document_folders WHERE id = $1 AND project_id = $2",
    )
    .bind(folder_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let name = body
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or(existing.name);
    let parent_id = match body.parent_id {
        Some(v) => v,
        None => existing.parent_id,
    };
    if parent_id == Some(folder_id) {
        return Err(AppError::BadRequest("folder cannot be its own parent".into()).into());
    }
    if let Some(pid) = parent_id {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM document_folders WHERE id = $1 AND project_id = $2")
                .bind(pid)
                .bind(project_id)
                .fetch_optional(&state.db)
                .await?;
        if ok.is_none() {
            return Err(AppError::BadRequest("invalid parent folder".into()).into());
        }
    }

    let folder = sqlx::query_as::<_, DocFolder>(
        "UPDATE document_folders SET name = $3, parent_id = $4
         WHERE id = $1 AND project_id = $2
         RETURNING id, project_id, parent_id, name, created_at",
    )
    .bind(folder_id)
    .bind(project_id)
    .bind(name)
    .bind(parent_id)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::FolderUpdated {
            folder: folder.clone(),
        },
    );
    Ok(Json(folder))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/folders/{folder_id}",
    tag = "folders"
)]
pub async fn delete_folder(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, folder_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    // Documents in this folder become root (ON DELETE SET NULL).
    // Child folders cascade.
    let res = sqlx::query("DELETE FROM document_folders WHERE id = $1 AND project_id = $2")
        .bind(folder_id)
        .bind(project_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound.into());
    }
    state
        .events
        .broadcast(project_id, ProjectEvent::FolderDeleted { folder_id });
    Ok(Json(OkResponse { ok: true }))
}
