use crate::http::forms::UploadAttachmentForm;
use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use uuid::Uuid;

use crate::http::platform::files;
use crate::http::{
    entities::{document_attachments as attachments, documents},
    error::AppError,
    events::ProjectEvent,
    models::{DocumentAttachment, OkResponse},
};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::{Binary, Form, Json},
};

async fn ensure_document(state: &AppState, project_id: Uuid, doc_id: Uuid) -> ApiResult<()> {
    let found = documents::Entity::find_by_id(doc_id)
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
    path = "/api/projects/{project_id}/documents/{doc_id}/attachments",
    tag = "documents"
)]
pub async fn list_attachments(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<DocumentAttachment>>> {
    require_member(&state, project_id, user.id).await?;
    ensure_document(&state, project_id, doc_id).await?;
    let items: Vec<DocumentAttachment> = attachments::Entity::find()
        .filter(attachments::Column::DocumentId.eq(doc_id))
        .order_by_asc(attachments::Column::CreatedAt)
        .all(&state.db)
        .await?
        .into_iter()
        .map(DocumentAttachment::from)
        .collect();
    Ok(Json(items))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/documents/{doc_id}/attachments",
    tag = "documents"
)]
pub async fn upload_attachment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
    Form(form): Form<UploadAttachmentForm>,
) -> ApiResult<Json<DocumentAttachment>> {
    require_editor(&state, project_id, user.id).await?;
    ensure_document(&state, project_id, doc_id).await?;

    let filename = form
        .file
        .metadata
        .file_name
        .unwrap_or_else(|| "upload.bin".into());
    let data = form.file.contents;
    let name = form
        .name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| filename.clone());
    let mime = mime_guess::from_path(&filename)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let key = files::save_upload(&state.store, project_id, &filename, &data, &mime).await?;

    let item = DocumentAttachment::from(
        attachments::ActiveModel {
            document_id: Set(doc_id),
            name: Set(name.trim().to_owned()),
            mime: Set(mime.clone()),
            file_path: Set(key.clone()),
            ..Default::default()
        }
        .insert(&state.db)
        .await?,
    );

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentAttachmentCreated {
            document_id: doc_id,
            attachment: item.clone(),
        },
    );
    Ok(Json(item))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/documents/{doc_id}/attachments/{attachment_id}",
    tag = "documents"
)]
pub async fn delete_attachment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id, attachment_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_editor(&state, project_id, user.id).await?;
    ensure_document(&state, project_id, doc_id).await?;

    let Some(attachment) = attachments::Entity::find_by_id(attachment_id)
        .filter(attachments::Column::DocumentId.eq(doc_id))
        .one(&state.db)
        .await?
    else {
        return Err(AppError::NotFound.into());
    };
    let path = attachment.file_path;

    attachments::Entity::delete_by_id(attachment_id)
        .exec(&state.db)
        .await?;
    let _ = state.store.delete(&path).await;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentAttachmentDeleted {
            document_id: doc_id,
            attachment_id,
        },
    );
    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/documents/{doc_id}/attachments/{attachment_id}/raw",
    tag = "documents"
)]
pub async fn raw_attachment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id, attachment_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Binary> {
    require_member(&state, project_id, user.id).await?;
    let Some(attachment) = attachments::Entity::find_by_id(attachment_id)
        .inner_join(documents::Entity)
        .filter(attachments::Column::DocumentId.eq(doc_id))
        .filter(documents::Column::ProjectId.eq(project_id))
        .one(&state.db)
        .await?
    else {
        return Err(AppError::NotFound.into());
    };
    let (path, mime, name) = (attachment.file_path, attachment.mime, attachment.name);
    let (bytes, stored_mime) = state.store.get(&path).await?;
    let content_type = stored_mime.unwrap_or(mime);
    Ok(Binary {
        bytes,
        content_type,
        disposition: Some(format!("inline; filename=\"{name}\"")),
    })
}
