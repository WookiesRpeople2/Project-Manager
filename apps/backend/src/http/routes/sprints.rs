use axum::extract::{Path, State};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::ProjectEvent,
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
    models::{
        CreateObjectiveRequest, CreateSprintRequest, OkResponse, Sprint, SprintAutomation,
        SprintDetail, SprintObjective, UpdateObjectiveRequest, UpdateSprintRequest,
    },
    vocabulary::{MemberRole, SprintStatus},
};

const SPRINT_COLS: &str = "id, project_id, name, goal, status, starts_on, ends_on,
                started_at, ended_at, created_at";

async fn lock_sprint_schedule(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> AppResult<i32> {
    Ok(sqlx::query_scalar(
        "SELECT sprint_duration_days FROM projects WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(project_id)
    .fetch_one(&mut **tx)
    .await?)
}

async fn lock_sprint_status(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    sprint_id: Uuid,
) -> AppResult<SprintStatus> {
    sqlx::query_scalar("SELECT status FROM sprints WHERE id = $1 AND project_id = $2 FOR UPDATE")
        .bind(sprint_id)
        .bind(project_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(AppError::NotFound)
}

async fn plan_next_sprint(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    duration_days: i32,
) -> AppResult<Option<SprintDetail>> {
    if duration_days == 0 {
        return Ok(None);
    }

    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "WITH schedule AS (
            SELECT GREATEST(
                CURRENT_DATE,
                MAX(COALESCE(ends_on + 1, starts_on + $2, CURRENT_DATE + $2))
                    FILTER (WHERE status = 'active')
            ) AS start_date
            FROM sprints WHERE project_id = $1
            HAVING COUNT(*) FILTER (WHERE status = 'planned') = 0
         )
         INSERT INTO sprints (project_id, name, starts_on, ends_on)
         SELECT $1, 'Sprint ' || to_char(start_date, 'YYYY-MM-DD'),
                start_date, start_date + ($2 - 1)
         FROM schedule
         RETURNING {SPRINT_COLS}"
    ))
    .bind(project_id)
    .bind(duration_days)
    .fetch_optional(&mut **tx)
    .await?;

    Ok(sprint.map(|sprint| SprintDetail {
        sprint,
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
) -> AppResult<Json<SprintAutomation>> {
    require_member(&state, project_id, user.id).await?;
    let duration_days =
        sqlx::query_scalar("SELECT sprint_duration_days FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_one(&state.db)
            .await?;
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
) -> AppResult<Json<SprintAutomation>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden);
    }
    if !(0..=90).contains(&settings.duration_days) {
        return Err(AppError::BadRequest(
            "Sprint duration must be between 0 and 90 days".into(),
        ));
    }

    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE projects SET sprint_duration_days = $2 WHERE id = $1")
        .bind(project_id)
        .bind(settings.duration_days)
        .execute(&mut *tx)
        .await?;
    let planned = plan_next_sprint(&mut tx, project_id, settings.duration_days).await?;
    tx.commit().await?;
    if let Some(sprint) = planned {
        state
            .events
            .broadcast(project_id, ProjectEvent::SprintCreated { sprint });
    }
    Ok(Json(settings))
}

async fn load_objectives(state: &AppState, sprint_id: Uuid) -> AppResult<Vec<SprintObjective>> {
    Ok(sqlx::query_as::<_, SprintObjective>(
        "SELECT id, sprint_id, title, done, position, created_at
         FROM sprint_objectives
         WHERE sprint_id = $1
         ORDER BY position, created_at",
    )
    .bind(sprint_id)
    .fetch_all(&state.db)
    .await?)
}

async fn load_detail(
    state: &AppState,
    project_id: Uuid,
    sprint_id: Uuid,
) -> AppResult<SprintDetail> {
    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "SELECT {SPRINT_COLS} FROM sprints WHERE id = $1 AND project_id = $2"
    ))
    .bind(sprint_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;
    let objectives = load_objectives(state, sprint_id).await?;
    Ok(SprintDetail { sprint, objectives })
}

#[utoipa::path(get, path = "/api/projects/{project_id}/sprints", tag = "sprints")]
pub async fn list_sprints(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> AppResult<Json<Vec<SprintDetail>>> {
    Ok(Json(project_sprints(&state, &user, project_id).await?))
}

/// Sprints of a project the user is a member of, active first.
pub async fn project_sprints(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
) -> AppResult<Vec<SprintDetail>> {
    require_member(state, project_id, user.id).await?;
    let sprints = sqlx::query_as::<_, Sprint>(&format!(
        "SELECT {SPRINT_COLS} FROM sprints
         WHERE project_id = $1
         ORDER BY
           CASE status WHEN 'active' THEN 0 WHEN 'planned' THEN 1 ELSE 2 END,
           created_at DESC"
    ))
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(sprints.len());
    for sprint in sprints {
        let objectives = load_objectives(state, sprint.id).await?;
        out.push(SprintDetail { sprint, objectives });
    }
    Ok(out)
}

#[utoipa::path(post, path = "/api/projects/{project_id}/sprints", tag = "sprints")]
pub async fn create_sprint(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateSprintRequest>,
) -> AppResult<Json<SprintDetail>> {
    Ok(Json(insert_sprint(&state, &user, project_id, body).await?))
}

/// Creates a sprint for a project member and broadcasts it.
pub async fn insert_sprint(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
    body: CreateSprintRequest,
) -> AppResult<SprintDetail> {
    require_member(state, project_id, user.id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()));
    }
    if let (Some(start), Some(end)) = (body.starts_on, body.ends_on) {
        if end < start {
            return Err(AppError::BadRequest(
                "ends_on must be on or after starts_on".into(),
            ));
        }
    }

    let mut tx = state.db.begin().await?;
    lock_sprint_schedule(&mut tx, project_id).await?;
    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "INSERT INTO sprints (project_id, name, goal, starts_on, ends_on)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {SPRINT_COLS}"
    ))
    .bind(project_id)
    .bind(name)
    .bind(body.goal.unwrap_or_default())
    .bind(body.starts_on)
    .bind(body.ends_on)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(titles) = body.objectives {
        for (i, title) in titles.into_iter().enumerate() {
            let title = title.trim();
            if title.is_empty() {
                continue;
            }
            sqlx::query(
                "INSERT INTO sprint_objectives (sprint_id, title, position) VALUES ($1, $2, $3)",
            )
            .bind(sprint.id)
            .bind(title)
            .bind(i as f64)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    let detail = load_detail(state, project_id, sprint.id).await?;
    state.events.broadcast(
        project_id,
        ProjectEvent::SprintCreated {
            sprint: detail.clone(),
        },
    );
    Ok(detail)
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
) -> AppResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(load_detail(&state, project_id, sprint_id).await?))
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
) -> AppResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let existing = load_detail(&state, project_id, sprint_id).await?;
    if existing.sprint.status == SprintStatus::Completed {
        return Err(AppError::BadRequest(
            "completed sprints are read-only".into(),
        ));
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
            return Err(AppError::BadRequest(
                "ends_on must be on or after starts_on".into(),
            ));
        }
    }

    sqlx::query(
        "UPDATE sprints SET name = $3, goal = $4, starts_on = $5, ends_on = $6
         WHERE id = $1 AND project_id = $2",
    )
    .bind(sprint_id)
    .bind(project_id)
    .bind(name)
    .bind(goal)
    .bind(starts_on)
    .bind(ends_on)
    .execute(&state.db)
    .await?;

    let detail = load_detail(&state, project_id, sprint_id).await?;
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
) -> AppResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let mut tx = state.db.begin().await?;
    lock_sprint_schedule(&mut tx, project_id).await?;
    let status = lock_sprint_status(&mut tx, project_id, sprint_id).await?;
    if status == SprintStatus::Active {
        return Err(AppError::BadRequest(
            "end the active sprint before deleting".into(),
        ));
    }
    sqlx::query("DELETE FROM sprints WHERE id = $1 AND project_id = $2")
        .bind(sprint_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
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
) -> AppResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let mut tx = state.db.begin().await?;
    let duration_days = lock_sprint_schedule(&mut tx, project_id).await?;
    let status = lock_sprint_status(&mut tx, project_id, sprint_id).await?;
    if status != SprintStatus::Planned {
        return Err(AppError::BadRequest(
            "only planned sprints can be started".into(),
        ));
    }
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sprints WHERE project_id = $1 AND status = 'active')",
    )
    .bind(project_id)
    .fetch_one(&mut *tx)
    .await?;
    if active {
        return Err(AppError::BadRequest(
            "another sprint is already active — end it first".into(),
        ));
    }

    sqlx::query(
        "UPDATE sprints SET status = 'active', started_at = NOW(),
            starts_on = COALESCE(starts_on, CURRENT_DATE)
         WHERE id = $1 AND project_id = $2",
    )
    .bind(sprint_id)
    .bind(project_id)
    .execute(&mut *tx)
    .await?;
    let planned = plan_next_sprint(&mut tx, project_id, duration_days).await?;
    tx.commit().await?;
    if let Some(sprint) = planned {
        state
            .events
            .broadcast(project_id, ProjectEvent::SprintCreated { sprint });
    }

    let detail = load_detail(&state, project_id, sprint_id).await?;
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
) -> AppResult<Json<SprintDetail>> {
    require_member(&state, project_id, user.id).await?;
    let mut tx = state.db.begin().await?;
    let duration_days = lock_sprint_schedule(&mut tx, project_id).await?;
    if lock_sprint_status(&mut tx, project_id, sprint_id).await? != SprintStatus::Active {
        return Err(AppError::BadRequest(
            "only the active sprint can be ended".into(),
        ));
    }
    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "UPDATE sprints SET status = 'completed', ended_at = NOW(),
            ends_on = COALESCE(ends_on, CURRENT_DATE)
         WHERE id = $1 AND project_id = $2 AND status = 'active'
         RETURNING {SPRINT_COLS}"
    ))
    .bind(sprint_id)
    .bind(project_id)
    .fetch_one(&mut *tx)
    .await?;
    let planned = plan_next_sprint(&mut tx, project_id, duration_days).await?;
    tx.commit().await?;
    let objectives = load_objectives(&state, sprint_id).await?;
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
) -> AppResult<Json<SprintObjective>> {
    Ok(Json(
        insert_objective(&state, &user, project_id, sprint_id, body).await?,
    ))
}

/// Adds an objective to a sprint for a project member and broadcasts it.
pub async fn insert_objective(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
    sprint_id: Uuid,
    body: CreateObjectiveRequest,
) -> AppResult<SprintObjective> {
    require_member(state, project_id, user.id).await?;
    let sprint = load_detail(state, project_id, sprint_id).await?;
    if sprint.sprint.status == SprintStatus::Completed {
        return Err(AppError::BadRequest(
            "completed sprints are read-only".into(),
        ));
    }
    let title = body.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("title required".into()));
    }
    let max: (Option<f64>,) =
        sqlx::query_as("SELECT MAX(position) FROM sprint_objectives WHERE sprint_id = $1")
            .bind(sprint_id)
            .fetch_one(&state.db)
            .await?;
    let position = max.0.unwrap_or(-1.0) + 1.0;
    let obj = sqlx::query_as::<_, SprintObjective>(
        "INSERT INTO sprint_objectives (sprint_id, title, position)
         VALUES ($1, $2, $3)
         RETURNING id, sprint_id, title, done, position, created_at",
    )
    .bind(sprint_id)
    .bind(title)
    .bind(position)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::SprintObjectiveCreated {
            sprint_id,
            objective: obj.clone(),
        },
    );
    Ok(obj)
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
) -> AppResult<Json<SprintObjective>> {
    require_member(&state, project_id, user.id).await?;
    let sprint = load_detail(&state, project_id, sprint_id).await?;
    if sprint.sprint.status == SprintStatus::Completed && body.title.is_some() {
        return Err(AppError::BadRequest(
            "completed sprints are read-only".into(),
        ));
    }

    let existing = sqlx::query_as::<_, SprintObjective>(
        "SELECT id, sprint_id, title, done, position, created_at
         FROM sprint_objectives WHERE id = $1 AND sprint_id = $2",
    )
    .bind(objective_id)
    .bind(sprint_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(existing.title);
    let done = body.done.unwrap_or(existing.done);
    let position = body.position.unwrap_or(existing.position);

    let obj = sqlx::query_as::<_, SprintObjective>(
        "UPDATE sprint_objectives SET title = $3, done = $4, position = $5
         WHERE id = $1 AND sprint_id = $2
         RETURNING id, sprint_id, title, done, position, created_at",
    )
    .bind(objective_id)
    .bind(sprint_id)
    .bind(title)
    .bind(done)
    .bind(position)
    .fetch_one(&state.db)
    .await?;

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
) -> AppResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let sprint = load_detail(&state, project_id, sprint_id).await?;
    if sprint.sprint.status == SprintStatus::Completed {
        return Err(AppError::BadRequest(
            "completed sprints are read-only".into(),
        ));
    }
    let res = sqlx::query("DELETE FROM sprint_objectives WHERE id = $1 AND sprint_id = $2")
        .bind(objective_id)
        .bind(sprint_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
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
