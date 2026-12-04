use crate::http::forms::UploadAttachmentForm;
use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::http::platform::files;
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::{Binary, Form, Json},
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{DocumentAttachment, OkResponse},
};

const ATT_COLS: &str = "id, document_id, name, mime, file_path, created_at";

async fn ensure_document(state: &AppState, project_id: Uuid, doc_id: Uuid) -> ApiResult<()> {
    let found: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM documents WHERE id = $1 AND project_id = $2")
            .bind(doc_id)
            .bind(project_id)
            .fetch_optional(&state.db)
            .await?;
    if found.is_none() {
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
    let items = sqlx::query_as::<_, DocumentAttachment>(&format!(
        "SELECT {ATT_COLS} FROM document_attachments
         WHERE document_id = $1 ORDER BY created_at"
    ))
    .bind(doc_id)
    .fetch_all(&state.db)
    .await?;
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
    require_member(&state, project_id, user.id).await?;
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

    let item = sqlx::query_as::<_, DocumentAttachment>(&format!(
        "INSERT INTO document_attachments (document_id, name, mime, file_path)
         VALUES ($1, $2, $3, $4)
         RETURNING {ATT_COLS}"
    ))
    .bind(doc_id)
    .bind(name.trim())
    .bind(&mime)
    .bind(&key)
    .fetch_one(&state.db)
    .await?;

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
    require_member(&state, project_id, user.id).await?;
    ensure_document(&state, project_id, doc_id).await?;

    let row: Option<(String,)> = sqlx::query_as(
        "SELECT file_path FROM document_attachments
         WHERE id = $1 AND document_id = $2",
    )
    .bind(attachment_id)
    .bind(doc_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((path,)) = row else {
        return Err(AppError::NotFound.into());
    };

    sqlx::query("DELETE FROM document_attachments WHERE id = $1")
        .bind(attachment_id)
        .execute(&state.db)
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
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT a.file_path, a.mime, a.name
         FROM document_attachments a
         JOIN documents d ON d.id = a.document_id
         WHERE a.id = $1 AND a.document_id = $2 AND d.project_id = $3",
    )
    .bind(attachment_id)
    .bind(doc_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((path, mime, name)) = row else {
        return Err(AppError::NotFound.into());
    };
    let (bytes, stored_mime) = state.store.get(&path).await?;
    let content_type = stored_mime.unwrap_or(mime);
    Ok(Binary {
        bytes,
        content_type,
        disposition: Some(format!("inline; filename=\"{name}\"")),
    })
}
