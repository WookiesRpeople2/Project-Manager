use axum::extract::{Path, State};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, QueryFilter,
    QueryOrder, Set,
};
use uuid::Uuid;

use crate::http::{
    auth::{require_editor, require_member, AuthUser},
    entities::{task_comments, users},
    error::{AppError, AppResult},
    events::ProjectEvent,
    models::{CreateCommentRequest, OkResponse, Task, TaskComment, UpdateCommentRequest},
    services::{tasks::find_task, watchers},
    state::AppState,
    vocabulary::MemberRole,
    ApiResult, Json,
};

const MAX_COMMENT_LENGTH: usize = 10_000;

fn validate_comment(body: &str) -> AppResult<&str> {
    let text = body.trim();
    if !(1..=MAX_COMMENT_LENGTH).contains(&text.chars().count()) {
        return Err(AppError::BadRequest(
            "comment must be 1 to 10000 characters".into(),
        ));
    }
    Ok(text)
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/tasks/{task_id}/comments",
    tag = "comments"
)]
pub async fn list_comments(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<TaskComment>>> {
    require_member(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    let comments = task_comments::Entity::find()
        .find_also_related(users::Entity)
        .filter(task_comments::Column::TaskId.eq(task_id))
        .order_by_asc(task_comments::Column::CreatedAt)
        .order_by_asc(task_comments::Column::Id)
        .all(&state.db)
        .await?
        .into_iter()
        .map(TaskComment::from)
        .collect();
    Ok(Json(comments))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/tasks/{task_id}/comments",
    tag = "comments"
)]
pub async fn create_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<CreateCommentRequest>,
) -> ApiResult<Json<TaskComment>> {
    require_editor(&state, project_id, user.id).await?;
    let task = Task::from(find_task(&state.db, project_id, task_id).await?);
    let text = validate_comment(&body.body)?;
    let author = users::Entity::find_by_id(user.id).one(&state.db).await?;
    let comment = task_comments::ActiveModel {
        task_id: Set(task_id),
        author_id: Set(Some(user.id)),
        body: Set(text.to_owned()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    if let Err(error) = watchers::commented(&state.db, &task, user.id, text).await {
        tracing::error!("telling task watchers failed: {error}");
    }
    let comment = TaskComment::from((comment, author));
    state.events.broadcast(
        project_id,
        ProjectEvent::CommentCreated {
            comment: comment.clone(),
        },
    );
    Ok(Json(comment))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/tasks/{task_id}/comments/{comment_id}",
    tag = "comments"
)]
pub async fn update_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id, comment_id)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<UpdateCommentRequest>,
) -> ApiResult<Json<TaskComment>> {
    require_editor(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    let (comment, author) = task_comments::Entity::find_by_id(comment_id)
        .find_also_related(users::Entity)
        .filter(task_comments::Column::TaskId.eq(task_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    if comment.author_id != Some(user.id) {
        return Err(AppError::Forbidden.into());
    }
    let mut comment = comment.into_active_model();
    comment.body = Set(validate_comment(&body.body)?.to_owned());
    let comment = TaskComment::from((comment.update(&state.db).await?, author));
    state.events.broadcast(
        project_id,
        ProjectEvent::CommentUpdated {
            comment: comment.clone(),
        },
    );
    Ok(Json(comment))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/tasks/{task_id}/comments/{comment_id}",
    tag = "comments"
)]
pub async fn delete_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, task_id, comment_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_editor(&state, project_id, user.id).await?;
    let role = require_member(&state, project_id, user.id).await?;
    find_task(&state.db, project_id, task_id).await?;
    let comment = task_comments::Entity::find_by_id(comment_id)
        .filter(task_comments::Column::TaskId.eq(task_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    if comment.author_id != Some(user.id) && role != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    comment.delete(&state.db).await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::CommentDeleted {
            task_id,
            comment_id,
        },
    );
    Ok(Json(OkResponse { ok: true }))
}
