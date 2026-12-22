use crate::http::forms::UploadMockupForm;
use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use uuid::Uuid;

use crate::http::platform::files;
use crate::http::{
    entities::{task_mockups, tasks},
    error::AppError,
    events::ProjectEvent,
    models::{CreateIframeMockupRequest, OkResponse, TaskMockup},
    vocabulary::MockupKind,
};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::{Form, Json},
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
    let items: Vec<TaskMockup> = task_mockups::Entity::find()
        .filter(task_mockups::Column::TaskId.eq(task_id))
        .order_by_asc(task_mockups::Column::CreatedAt)
        .all(&state.db)
        .await?
        .into_iter()
        .map(TaskMockup::from)
        .collect();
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
    require_editor(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    if body.url.trim().is_empty() {
        return Err(AppError::BadRequest("url required".into()).into());
    }
    let title = body
        .title
        .unwrap_or_else(|| "Embed".into())
        .trim()
        .to_string();
    let item = TaskMockup::from(
        task_mockups::ActiveModel {
            task_id: Set(task_id),
            kind: Set(MockupKind::Iframe),
            title: Set(title.to_owned()),
            url: Set(Some(body.url.trim().to_owned())),
            ..Default::default()
        }
        .insert(&state.db)
        .await?,
    );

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
    require_editor(&state, project_id, user.id).await?;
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

    let item = TaskMockup::from(
        task_mockups::ActiveModel {
            task_id: Set(task_id),
            kind: Set(kind),
            title: Set(title.trim().to_owned()),
            file_path: Set(Some(key.clone())),
            mime: Set(Some(mime.clone())),
            ..Default::default()
        }
        .insert(&state.db)
        .await?,
    );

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
    require_editor(&state, project_id, user.id).await?;
    ensure_task(&state, project_id, task_id).await?;
    let res = task_mockups::Entity::delete_many()
        .filter(task_mockups::Column::Id.eq(mockup_id))
        .filter(task_mockups::Column::TaskId.eq(task_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }
    state.events.broadcast(
        project_id,
        ProjectEvent::MockupDeleted { task_id, mockup_id },
    );
    Ok(Json(OkResponse { ok: true }))
}
