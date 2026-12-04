use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, Set,
};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::{
    entities::document_folders as folders,
    error::AppError,
    events::ProjectEvent,
    models::{DocFolder, OkResponse},
};
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

async fn ensure_parent(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    parent_id: Uuid,
) -> ApiResult<()> {
    let found = folders::Entity::find_by_id(parent_id)
        .filter(folders::Column::ProjectId.eq(project_id))
        .count(db)
        .await?;
    if found == 0 {
        return Err(AppError::BadRequest("invalid parent folder".into()).into());
    }
    Ok(())
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFolderRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFolderRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "crate::http::models::nullable")]
    pub parent_id: Option<Option<Uuid>>,
}

#[utoipa::path(get, path = "/api/projects/{project_id}/folders", tag = "folders")]
pub async fn list_folders(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DocFolder>>> {
    require_member(&state, project_id, user.id).await?;
    let list: Vec<DocFolder> = folders::Entity::find()
        .filter(folders::Column::ProjectId.eq(project_id))
        .order_by_asc(folders::Column::Name)
        .all(&state.db)
        .await?
        .into_iter()
        .map(DocFolder::from)
        .collect();
    Ok(Json(list))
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
        ensure_parent(&state.db, project_id, parent_id).await?;
    }
    let folder = DocFolder::from(
        folders::ActiveModel {
            project_id: Set(project_id),
            parent_id: Set(body.parent_id),
            name: Set(name.to_owned()),
            ..Default::default()
        }
        .insert(&state.db)
        .await?,
    );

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
    let existing = folders::Entity::find_by_id(folder_id)
        .filter(folders::Column::ProjectId.eq(project_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;

    let name = body
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| existing.name.clone());
    let parent_id = match body.parent_id {
        Some(v) => v,
        None => existing.parent_id,
    };
    if parent_id == Some(folder_id) {
        return Err(AppError::BadRequest("folder cannot be its own parent".into()).into());
    }
    if let Some(parent_id) = parent_id {
        ensure_parent(&state.db, project_id, parent_id).await?;
    }

    let mut folder = existing.into_active_model();
    folder.name = Set(name);
    folder.parent_id = Set(parent_id);
    let folder = DocFolder::from(folder.update(&state.db).await?);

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
    let res = folders::Entity::delete_many()
        .filter(folders::Column::Id.eq(folder_id))
        .filter(folders::Column::ProjectId.eq(project_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }
    state
        .events
        .broadcast(project_id, ProjectEvent::FolderDeleted { folder_id });
    Ok(Json(OkResponse { ok: true }))
}
