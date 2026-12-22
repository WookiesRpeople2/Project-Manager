use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{
    sea_query::{Expr, ExprTrait},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use uuid::Uuid;

use crate::http::{
    entities::{roadmap_items, sprints},
    error::AppError,
    models::{CreateRoadmapItemRequest, OkResponse, RoadmapItem, UpdateRoadmapItemRequest},
    vocabulary::RoadmapStatus,
};
use crate::{
    http::auth::{require_editor, require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

async fn ensure_sprint(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    sprint_id: Uuid,
) -> ApiResult<()> {
    let found = sprints::Entity::find_by_id(sprint_id)
        .filter(sprints::Column::ProjectId.eq(project_id))
        .count(db)
        .await?;
    if found == 0 {
        return Err(AppError::BadRequest("sprint not found".into()).into());
    }
    Ok(())
}

#[utoipa::path(get, path = "/api/projects/{project_id}/roadmap", tag = "roadmap")]
pub async fn list_roadmap_items(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RoadmapItem>>> {
    require_member(&state, project_id, user.id).await?;
    let items = roadmap_items::Entity::find()
        .filter(roadmap_items::Column::ProjectId.eq(project_id))
        .order_by_asc(roadmap_items::Column::Position)
        .order_by_asc(roadmap_items::Column::CreatedAt)
        .all(&state.db)
        .await?
        .into_iter()
        .map(RoadmapItem::from)
        .collect();
    Ok(Json(items))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/roadmap", tag = "roadmap")]
pub async fn create_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateRoadmapItemRequest>,
) -> ApiResult<Json<RoadmapItem>> {
    require_editor(&state, project_id, user.id).await?;
    let title = body.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("title required".into()).into());
    }
    let status = body.status.unwrap_or(RoadmapStatus::Planned);
    let color = body
        .color
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or("#3ddc97");

    if let Some(sprint_id) = body.sprint_id {
        ensure_sprint(&state.db, project_id, sprint_id).await?;
    }

    let max_position: Option<f64> = roadmap_items::Entity::find()
        .select_only()
        .expr(Expr::col(roadmap_items::Column::Position).max())
        .filter(roadmap_items::Column::ProjectId.eq(project_id))
        .into_tuple::<Option<f64>>()
        .one(&state.db)
        .await?
        .flatten();
    let position = max_position.unwrap_or(0.0) + 1.0;

    let item = roadmap_items::ActiveModel {
        project_id: Set(project_id),
        title: Set(title.to_owned()),
        description: Set(body.description.unwrap_or_default()),
        status: Set(status),
        starts_on: Set(body.starts_on),
        ends_on: Set(body.ends_on),
        color: Set(color.to_owned()),
        position: Set(position),
        sprint_id: Set(body.sprint_id),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    let item = RoadmapItem::from(item);

    Ok(Json(item))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/roadmap/{item_id}",
    tag = "roadmap"
)]
pub async fn update_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, item_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateRoadmapItemRequest>,
) -> ApiResult<Json<RoadmapItem>> {
    require_editor(&state, project_id, user.id).await?;

    let existing = roadmap_items::Entity::find_by_id(item_id)
        .filter(roadmap_items::Column::ProjectId.eq(project_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;

    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(&existing.title);
    let description = body.description.as_deref().unwrap_or(&existing.description);
    let status = body.status.unwrap_or(existing.status);
    let color = body
        .color
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or(&existing.color);
    let position = body.position.unwrap_or(existing.position);
    let starts_on = match body.starts_on {
        Some(v) => v,
        None => existing.starts_on,
    };
    let ends_on = match body.ends_on {
        Some(v) => v,
        None => existing.ends_on,
    };
    let sprint_id = match body.sprint_id {
        Some(v) => v,
        None => existing.sprint_id,
    };

    if let Some(sprint_id) = sprint_id {
        ensure_sprint(&state.db, project_id, sprint_id).await?;
    }

    let (title, description, color) = (title.to_owned(), description.to_owned(), color.to_owned());
    let mut item = existing.into_active_model();
    item.title = Set(title);
    item.description = Set(description);
    item.status = Set(status);
    item.starts_on = Set(starts_on);
    item.ends_on = Set(ends_on);
    item.color = Set(color);
    item.position = Set(position);
    item.sprint_id = Set(sprint_id);
    let item = RoadmapItem::from(item.update(&state.db).await?);

    Ok(Json(item))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/roadmap/{item_id}",
    tag = "roadmap"
)]
pub async fn delete_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_editor(&state, project_id, user.id).await?;
    let res = roadmap_items::Entity::delete_many()
        .filter(roadmap_items::Column::Id.eq(item_id))
        .filter(roadmap_items::Column::ProjectId.eq(project_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(Json(OkResponse { ok: true }))
}
