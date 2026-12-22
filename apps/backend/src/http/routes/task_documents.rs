use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::{
    entities::{documents, task_documents, tasks},
    error::AppError,
    events::ProjectEvent,
    models::{Document, OkResponse},
};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

async fn ensure_task(state: &AppState, project_id: Uuid, task_id: Uuid) -> ApiResult<()> {
    let found = tasks::Entity::find_by_id(task_id)
        .filter(tasks::Column::ProjectId.eq(project_id))
        .count(&state.db)
        .await?;
    if found == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(())
}

async fn ensure_document(state: &AppState, project_id: Uuid, document_id: Uuid) -> ApiResult<()> {
    let found = documents::Entity::find_by_id(document_id)
        .filter(documents::Column::ProjectId.eq(project_id))
        .count(&state.db)
        .await?;
    if found == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/tasks/{task_id}/documents",
    tag = "tasks"
)]
pub async fn list_task_documents(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<Document>>> {
    require_member(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    let docs: Vec<Document> = documents::Entity::find()
        .inner_join(task_documents::Entity)
        .filter(task_documents::Column::TaskId.eq(task_id))
        .filter(documents::Column::ProjectId.eq(project_id))
        .order_by_desc(documents::Column::Pinned)
        .order_by_asc(documents::Column::Name)
        .all(&state.db)
        .await?
        .into_iter()
        .map(Document::from)
        .collect();
    Ok(Json(docs))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LinkDocumentRequest {
    pub document_id: Uuid,
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/tasks/{task_id}/documents",
    tag = "tasks"
)]
pub async fn link_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<LinkDocumentRequest>,
) -> ApiResult<Json<Document>> {
    require_editor(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    ensure_document(&state, project_id, body.document_id).await?;

    task_documents::Entity::insert(task_documents::ActiveModel {
        task_id: Set(task_id),
        document_id: Set(body.document_id),
    })
    .on_conflict_do_nothing()
    .exec_without_returning(&state.db)
    .await?;

    let doc = documents::Entity::find_by_id(body.document_id)
        .one(&state.db)
        .await?
        .map(Document::from)
        .ok_or(AppError::NotFound)?;

    state.events.broadcast(
        project_id,
        ProjectEvent::TaskDocumentLinked {
            task_id,
            document: doc.clone(),
        },
    );
    Ok(Json(doc))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/tasks/{task_id}/documents/{document_id}",
    tag = "tasks"
)]
pub async fn unlink_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id, document_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_editor(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;

    let res = task_documents::Entity::delete_many()
        .filter(task_documents::Column::TaskId.eq(task_id))
        .filter(task_documents::Column::DocumentId.eq(document_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }

    state.events.broadcast(
        project_id,
        ProjectEvent::TaskDocumentUnlinked {
            task_id,
            document_id,
        },
    );
    Ok(Json(OkResponse { ok: true }))
}
