use sea_orm::{
    sea_query::{Expr, ExprTrait, LockType},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{projects, sprint_objectives, sprints},
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateObjectiveRequest, CreateSprintRequest, Sprint, SprintDetail, SprintObjective},
    services::projects::member_role,
    vocabulary::SprintStatus,
};

/// Sprints and their objectives, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Sprints {
    db: DatabaseConnection,
    events: ProjectEvents,
}

impl Sprints {
    pub fn new(db: DatabaseConnection, events: ProjectEvents) -> Self {
        Self { db, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        member_role(&self.db, project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Sprints of a project the user is a member of, active first.
    pub async fn list(&self, user: Uuid, project: Uuid) -> AppResult<Vec<SprintDetail>> {
        self.check_member(user, project).await?;
        let mut rows = sprints::Entity::find()
            .filter(sprints::Column::ProjectId.eq(project))
            .order_by_desc(sprints::Column::CreatedAt)
            .all(&self.db)
            .await?;
        rows.sort_by_key(|sprint| match sprint.status {
            SprintStatus::Active => 0,
            SprintStatus::Planned => 1,
            SprintStatus::Completed => 2,
        });
        let mut out = Vec::with_capacity(rows.len());
        for sprint in rows {
            let objectives = load_objectives(&self.db, sprint.id).await?;
            out.push(SprintDetail {
                sprint: sprint.into(),
                objectives,
            });
        }
        Ok(out)
    }

    /// Creates a sprint for a project member and broadcasts it.
    pub async fn create(
        &self,
        user: Uuid,
        project: Uuid,
        body: CreateSprintRequest,
    ) -> AppResult<SprintDetail> {
        self.check_member(user, project).await?;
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
        let tx = self.db.begin().await?;
        lock_schedule(&tx, project).await?;
        let sprint = sprints::ActiveModel {
            project_id: Set(project),
            name: Set(name.to_owned()),
            goal: Set(body.goal.unwrap_or_default()),
            starts_on: Set(body.starts_on),
            ends_on: Set(body.ends_on),
            ..Default::default()
        }
        .insert(&tx)
        .await?;
        let objectives: Vec<_> = body
            .objectives
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(position, title)| (position as f64, title.trim()))
            .filter(|(_, title)| !title.is_empty())
            .map(|(position, title)| sprint_objectives::ActiveModel {
                sprint_id: Set(sprint.id),
                title: Set(title.to_owned()),
                position: Set(position),
                ..Default::default()
            })
            .collect();
        if !objectives.is_empty() {
            sprint_objectives::Entity::insert_many(objectives)
                .exec(&tx)
                .await?;
        }
        tx.commit().await?;
        let detail = load_detail(&self.db, project, sprint.id).await?;
        self.events.broadcast(
            project,
            ProjectEvent::SprintCreated {
                sprint: detail.clone(),
            },
        );
        Ok(detail)
    }

    /// Adds an objective to a sprint for a project member and broadcasts it.
    pub async fn create_objective(
        &self,
        user: Uuid,
        project: Uuid,
        sprint: Uuid,
        body: CreateObjectiveRequest,
    ) -> AppResult<SprintObjective> {
        self.check_member(user, project).await?;
        let detail = load_detail(&self.db, project, sprint).await?;
        if detail.sprint.status == SprintStatus::Completed {
            return Err(AppError::BadRequest(
                "completed sprints are read-only".into(),
            ));
        }
        let title = body.title.trim();
        if title.is_empty() {
            return Err(AppError::BadRequest("title required".into()));
        }
        let tx = self.db.begin().await?;
        let last: Option<f64> = sprint_objectives::Entity::find()
            .select_only()
            .expr(Expr::col(sprint_objectives::Column::Position).max())
            .filter(sprint_objectives::Column::SprintId.eq(sprint))
            .into_tuple()
            .one(&tx)
            .await?
            .flatten();
        let objective = SprintObjective::from(
            sprint_objectives::ActiveModel {
                sprint_id: Set(sprint),
                title: Set(title.to_owned()),
                position: Set(last.unwrap_or(-1.0) + 1.0),
                ..Default::default()
            }
            .insert(&tx)
            .await?,
        );
        tx.commit().await?;
        self.events.broadcast(
            project,
            ProjectEvent::SprintObjectiveCreated {
                sprint_id: sprint,
                objective: objective.clone(),
            },
        );
        Ok(objective)
    }
}

/// Locks the project row so sprint scheduling changes run one at a time, and returns
/// the project's sprint length in days.
pub async fn lock_schedule(db: &impl ConnectionTrait, project: Uuid) -> AppResult<i32> {
    projects::Entity::find_by_id(project)
        .lock(LockType::NoKeyUpdate)
        .one(db)
        .await?
        .map(|project| project.sprint_duration_days)
        .ok_or(AppError::NotFound)
}

/// A sprint's objectives, in board order.
pub async fn load_objectives(
    db: &impl ConnectionTrait,
    sprint: Uuid,
) -> AppResult<Vec<SprintObjective>> {
    Ok(sprint_objectives::Entity::find()
        .filter(sprint_objectives::Column::SprintId.eq(sprint))
        .order_by_asc(sprint_objectives::Column::Position)
        .order_by_asc(sprint_objectives::Column::CreatedAt)
        .all(db)
        .await?
        .into_iter()
        .map(SprintObjective::from)
        .collect())
}

/// A project's sprint with its objectives.
pub async fn load_detail(
    db: &impl ConnectionTrait,
    project: Uuid,
    sprint: Uuid,
) -> AppResult<SprintDetail> {
    let sprint = sprints::Entity::find_by_id(sprint)
        .filter(sprints::Column::ProjectId.eq(project))
        .one(db)
        .await?
        .ok_or(AppError::NotFound)?;
    let objectives = load_objectives(db, sprint.id).await?;
    Ok(SprintDetail {
        sprint: Sprint::from(sprint),
        objectives,
    })
}
