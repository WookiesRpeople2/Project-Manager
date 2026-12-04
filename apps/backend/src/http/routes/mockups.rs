use crate::http::forms::UploadMockupForm;
use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::http::platform::files;
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::{Form, Json},
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{CreateIframeMockupRequest, OkResponse, TaskMockup},
    vocabulary::MockupKind,
};

async fn ensure_task(state: &AppState, project_id: Uuid, task_id: Uuid) -> ApiResult<()> {
    let found: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM tasks WHERE id = $1 AND project_id = $2")
            .bind(task_id)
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
    path = "/api/projects/{project_id}/tasks/{task_id}/mockups",
    tag = "mockups"
)]
pub async fn list_mockups(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<TaskMockup>>> {
    require_member(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    let items = sqlx::query_as::<_, TaskMockup>(
        "SELECT id, task_id, kind, title, url, file_path, mime, created_at
         FROM task_mockups WHERE task_id = $1 ORDER BY created_at",
    )
    .bind(task_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(items))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/tasks/{task_id}/mockups",
    tag = "mockups"
)]
pub async fn create_iframe_mockup(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<CreateIframeMockupRequest>,
) -> ApiResult<Json<TaskMockup>> {
    require_member(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    if body.url.trim().is_empty() {
        return Err(AppError::BadRequest("url required".into()).into());
    }
    let title = body
        .title
        .unwrap_or_else(|| "Embed".into())
        .trim()
        .to_string();
    let item = sqlx::query_as::<_, TaskMockup>(
        "INSERT INTO task_mockups (task_id, kind, title, url) VALUES ($1, 'iframe', $2, $3)
         RETURNING id, task_id, kind, title, url, file_path, mime, created_at",
    )
    .bind(task_id)
    .bind(title)
    .bind(body.url.trim())
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::MockupCreated {
            task_id,
            mockup: item.clone(),
        },
    );
    Ok(Json(item))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/tasks/{task_id}/mockups/upload",
    tag = "mockups"
)]
pub async fn upload_mockup(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Form(form): Form<UploadMockupForm>,
) -> ApiResult<Json<TaskMockup>> {
    require_member(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;

    let title = form.title.unwrap_or_else(|| "Mockup".into());
    let filename = form
        .file
        .metadata
        .file_name
        .unwrap_or_else(|| "upload.bin".into());
    let data = form.file.contents;
    let kind = match form.kind.map(|kind| kind.0) {
        None => MockupKind::File,
        Some(MockupKind::Iframe) => {
            return Err(AppError::BadRequest("an upload cannot be an iframe".into()).into())
        }
        Some(kind) => kind,
    };
    let mime = mime_guess::from_path(&filename)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let key = files::save_upload(&state.store, project_id, &filename, &data, &mime).await?;

    let item = sqlx::query_as::<_, TaskMockup>(
        "INSERT INTO task_mockups (task_id, kind, title, file_path, mime)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id, task_id, kind, title, url, file_path, mime, created_at",
    )
    .bind(task_id)
    .bind(kind)
    .bind(title.trim())
    .bind(&key)
    .bind(&mime)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::MockupCreated {
            task_id,
            mockup: item.clone(),
        },
    );
    Ok(Json(item))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/tasks/{task_id}/mockups/{mockup_id}",
    tag = "mockups"
)]
pub async fn delete_mockup(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id, mockup_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    let res = sqlx::query("DELETE FROM task_mockups WHERE id = $1 AND task_id = $2")
        .bind(mockup_id)
        .bind(task_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound.into());
    }
    state.events.broadcast(
        project_id,
        ProjectEvent::MockupDeleted { task_id, mockup_id },
    );
    Ok(Json(OkResponse { ok: true }))
}
