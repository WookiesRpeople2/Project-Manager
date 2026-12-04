use crate::http::ApiResult;
use axum::extract::{Path, State};
use chrono::{Days, NaiveDate};
use sea_orm::{
    sea_query::{Expr, LockType},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, IntoActiveModel,
    PaginatorTrait, QueryFilter, QuerySelect, Set, Statement, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{projects, sprint_objectives, sprints},
    error::AppError,
    events::ProjectEvent,
    models::{
        CreateObjectiveRequest, CreateSprintRequest, OkResponse, Sprint, SprintAutomation,
        SprintDetail, SprintObjective, UpdateObjectiveRequest, UpdateSprintRequest,
    },
    services::sprints::{load_detail, load_objectives, lock_schedule},
    vocabulary::{MemberRole, SprintStatus},
};
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};

async fn lock_sprint_status(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    sprint_id: Uuid,
) -> ApiResult<SprintStatus> {
    sprints::Entity::find_by_id(sprint_id)
        .filter(sprints::Column::ProjectId.eq(project_id))
        .lock(LockType::Update)
        .one(db)
        .await?
        .map(|sprint| sprint.status)
        .ok_or(AppError::NotFound.into())
}

/// The database's current date, which the sprint schedule is measured in.
async fn current_date(db: &impl ConnectionTrait) -> ApiResult<NaiveDate> {
    let row = db
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT CURRENT_DATE AS today",
        ))
        .await?
        .ok_or_else(|| AppError::Internal("no current date".into()))?;
    Ok(row.try_get("", "today")?)
}

/// Plans the sprint after the active one when automation is on and none is planned yet.
async fn plan_next_sprint(
    db: &impl ConnectionTrait,
    project_id: Uuid,
    duration_days: i32,
) -> ApiResult<Option<SprintDetail>> {
    if duration_days == 0 {
        return Ok(None);
    }
    let planned = sprints::Entity::find()
        .filter(sprints::Column::ProjectId.eq(project_id))
        .filter(sprints::Column::Status.eq(SprintStatus::Planned))
        .count(db)
        .await?;
    if planned > 0 {
        return Ok(None);
    }
    let today = current_date(db).await?;
    let duration = Days::new(duration_days as u64);
    let active = sprints::Entity::find()
        .filter(sprints::Column::ProjectId.eq(project_id))
        .filter(sprints::Column::Status.eq(SprintStatus::Active))
        .all(db)
        .await?;
    let start = active
        .iter()
        .map(|sprint| match (sprint.ends_on, sprint.starts_on) {
            (Some(ends_on), _) => ends_on + Days::new(1),
            (None, Some(starts_on)) => starts_on + duration,
            (None, None) => today + duration,
        })
        .max()
        .map_or(today, |start| start.max(today));
    let sprint = sprints::ActiveModel {
        project_id: Set(project_id),
        name: Set(format!("Sprint {}", start.format("%Y-%m-%d"))),
        starts_on: Set(Some(start)),
        ends_on: Set(Some(start + Days::new(duration_days as u64 - 1))),
        ..Default::default()
    }
    .insert(db)
    .await?;
    Ok(Some(SprintDetail {
        sprint: sprint.into(),
        objectives: Vec::new(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/sprint-automation",
    tag = "sprints"
)]
pub async fn get_sprint_automation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<SprintAutomation>> {
    require_member(&state, project_id, user.id).await?;
    let duration_days = projects::Entity::find_by_id(project_id)
        .select_only()
        .column(projects::Column::SprintDurationDays)
        .into_tuple()
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(SprintAutomation { duration_days }))
}

#[utoipa::path(
    put,
    path = "/api/projects/{project_id}/sprint-automation",
    tag = "sprints"
)]
pub async fn save_sprint_automation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(settings): Json<SprintAutomation>,
) -> ApiResult<Json<SprintAutomation>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    if !(0..=90).contains(&settings.duration_days) {
        return Err(
            AppError::BadRequest("Sprint duration must be between 0 and 90 days".into()).into(),
        );
    }

    let tx = state.db.begin().await?;
    projects::Entity::update_many()
        .col_expr(
            projects::Column::SprintDurationDays,
            Expr::value(settings.duration_days),
        )
        .filter(projects::Column::Id.eq(project_id))
        .exec(&tx)
        .await?;
    let planned = plan_next_sprint(&tx, project_id, settings.duration_days).await?;
    tx.commit().await?;
    if let Some(sprint) = planned {
        state
            .events
            .broadcast(project_id, ProjectEvent::SprintCreated { sprint });
    }
    Ok(Json(settings))
}

#[utoipa::path(get, path = "/api/projects/{project_id}/sprints", tag = "sprints")]
pub async fn list_sprints(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<SprintDetail>>> {
    Ok(Json(state.sprints.list(user.id, project_id).await?))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/sprints", tag = "sprints")]
pub async fn create_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateSprintRequest>,
) -> ApiResult<Json<SprintDetail>> {
    Ok(Json(state.sprints.create(user.id, project_id, body).await?))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/sprints/{sprint_id}",
    tag = "sprints"
)]
pub async fn get_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(load_detail(&state.db, project_id, sprint_id).await?))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/sprints/{sprint_id}",
    tag = "sprints"
)]
pub async fn update_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateSprintRequest>,
) -> ApiResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let existing = load_detail(&state.db, project_id, sprint_id).await?;
    if existing.sprint.status == SprintStatus::Completed {
        return Err(AppError::BadRequest("completed sprints are read-only".into()).into());
    }

    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(existing.sprint.name);
    let goal = body.goal.unwrap_or(existing.sprint.goal);
    let starts_on = match body.starts_on {
        Some(v) => v,
        None => existing.sprint.starts_on,
    };
    let ends_on = match body.ends_on {
        Some(v) => v,
        None => existing.sprint.ends_on,
    };
    if let (Some(start), Some(end)) = (starts_on, ends_on) {
        if end < start {
            return Err(
                AppError::BadRequest("ends_on must be on or after starts_on".into()).into(),
            );
        }
    }

    sprints::Entity::update_many()
        .set(sprints::ActiveModel {
            name: Set(name),
            goal: Set(goal),
            starts_on: Set(starts_on),
            ends_on: Set(ends_on),
            ..Default::default()
        })
        .filter(sprints::Column::Id.eq(sprint_id))
        .filter(sprints::Column::ProjectId.eq(project_id))
        .exec(&state.db)
        .await?;

    let detail = load_detail(&state.db, project_id, sprint_id).await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::SprintUpdated {
            sprint: detail.clone(),
        },
    );
    Ok(Json(detail))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/sprints/{sprint_id}",
    tag = "sprints"
)]
pub async fn delete_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let tx = state.db.begin().await?;
    lock_schedule(&tx, project_id).await?;
    let status = lock_sprint_status(&tx, project_id, sprint_id).await?;
    if status == SprintStatus::Active {
        return Err(AppError::BadRequest("end the active sprint before deleting".into()).into());
    }
    sprints::Entity::delete_by_id(sprint_id).exec(&tx).await?;
    tx.commit().await?;
    state
        .events
        .broadcast(project_id, ProjectEvent::SprintDeleted { sprint_id });
    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/sprints/{sprint_id}/start",
    tag = "sprints"
)]
pub async fn start_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let tx = state.db.begin().await?;
    let duration_days = lock_schedule(&tx, project_id).await?;
    let status = lock_sprint_status(&tx, project_id, sprint_id).await?;
    if status != SprintStatus::Planned {
        return Err(AppError::BadRequest("only planned sprints can be started".into()).into());
    }
    let active = sprints::Entity::find()
        .filter(sprints::Column::ProjectId.eq(project_id))
        .filter(sprints::Column::Status.eq(SprintStatus::Active))
        .count(&tx)
        .await?;
    if active > 0 {
        return Err(
            AppError::BadRequest("another sprint is already active — end it first".into()).into(),
        );
    }

    sprints::Entity::update_many()
        .col_expr(sprints::Column::Status, Expr::value(SprintStatus::Active))
        .col_expr(sprints::Column::StartedAt, Expr::current_timestamp())
        .col_expr(
            sprints::Column::StartsOn,
            Expr::cust("COALESCE(starts_on, CURRENT_DATE)"),
        )
        .filter(sprints::Column::Id.eq(sprint_id))
        .filter(sprints::Column::ProjectId.eq(project_id))
        .exec(&tx)
        .await?;
    let planned = plan_next_sprint(&tx, project_id, duration_days).await?;
    tx.commit().await?;
    if let Some(sprint) = planned {
        state
            .events
            .broadcast(project_id, ProjectEvent::SprintCreated { sprint });
    }

    let detail = load_detail(&state.db, project_id, sprint_id).await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::SprintStarted {
            sprint: detail.clone(),
        },
    );
    Ok(Json(detail))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/sprints/{sprint_id}/end",
    tag = "sprints"
)]
pub async fn end_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let tx = state.db.begin().await?;
    let duration_days = lock_schedule(&tx, project_id).await?;
    if lock_sprint_status(&tx, project_id, sprint_id).await? != SprintStatus::Active {
        return Err(AppError::BadRequest("only the active sprint can be ended".into()).into());
    }
    let sprint = sprints::Entity::update_many()
        .col_expr(
            sprints::Column::Status,
            Expr::value(SprintStatus::Completed),
        )
        .col_expr(sprints::Column::EndedAt, Expr::current_timestamp())
        .col_expr(
            sprints::Column::EndsOn,
            Expr::cust("COALESCE(ends_on, CURRENT_DATE)"),
        )
        .filter(sprints::Column::Id.eq(sprint_id))
        .filter(sprints::Column::ProjectId.eq(project_id))
        .filter(sprints::Column::Status.eq(SprintStatus::Active))
        .exec_with_returning(&tx)
        .await?
        .into_iter()
        .next()
        .map(Sprint::from)
        .ok_or(AppError::NotFound)?;
    let planned = plan_next_sprint(&tx, project_id, duration_days).await?;
    tx.commit().await?;
    let objectives = load_objectives(&state.db, sprint_id).await?;
    let detail = SprintDetail { sprint, objectives };
    state.events.broadcast(
        project_id,
        ProjectEvent::SprintEnded {
            sprint: detail.clone(),
        },
    );
    if let Some(sprint) = planned {
        state
            .events
            .broadcast(project_id, ProjectEvent::SprintCreated { sprint });
    }
    Ok(Json(detail))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/sprints/{sprint_id}/objectives",
    tag = "sprints"
)]
pub async fn create_objective(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<CreateObjectiveRequest>,
) -> ApiResult<Json<SprintObjective>> {
    Ok(Json(
        state
            .sprints
            .create_objective(user.id, project_id, sprint_id, body)
            .await?,
    ))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/sprints/{sprint_id}/objectives/{objective_id}",
    tag = "sprints"
)]
pub async fn update_objective(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id, objective_id)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<UpdateObjectiveRequest>,
) -> ApiResult<Json<SprintObjective>> {
    require_member(&state, project_id, user.id).await?;
    let sprint = load_detail(&state.db, project_id, sprint_id).await?;
    if sprint.sprint.status == SprintStatus::Completed && body.title.is_some() {
        return Err(AppError::BadRequest("completed sprints are read-only".into()).into());
    }

    let existing = sprint_objectives::Entity::find_by_id(objective_id)
        .filter(sprint_objectives::Column::SprintId.eq(sprint_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;

    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| existing.title.clone());
    let done = body.done.unwrap_or(existing.done);
    let position = body.position.unwrap_or(existing.position);

    let mut objective = existing.into_active_model();
    objective.title = Set(title);
    objective.done = Set(done);
    objective.position = Set(position);
    let obj = SprintObjective::from(objective.update(&state.db).await?);

    state.events.broadcast(
        project_id,
        ProjectEvent::SprintObjectiveUpdated {
            sprint_id,
            objective: obj.clone(),
        },
    );
    Ok(Json(obj))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/sprints/{sprint_id}/objectives/{objective_id}",
    tag = "sprints"
)]
pub async fn delete_objective(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, sprint_id, objective_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let sprint = load_detail(&state.db, project_id, sprint_id).await?;
    if sprint.sprint.status == SprintStatus::Completed {
        return Err(AppError::BadRequest("completed sprints are read-only".into()).into());
    }
    let res = sprint_objectives::Entity::delete_many()
        .filter(sprint_objectives::Column::Id.eq(objective_id))
        .filter(sprint_objectives::Column::SprintId.eq(sprint_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }
    state.events.broadcast(
        project_id,
        ProjectEvent::SprintObjectiveDeleted {
            sprint_id,
            objective_id,
        },
    );
    Ok(Json(OkResponse { ok: true }))
}
