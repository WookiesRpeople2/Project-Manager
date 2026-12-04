use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateObjectiveRequest, CreateSprintRequest, SprintDetail, SprintObjective},
    repositories::sprints::{NewSprint, SprintRepository},
    vocabulary::SprintStatus,
};

/// Sprints and their objectives, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Sprints {
    repository: SprintRepository,
    events: ProjectEvents,
}

impl Sprints {
    pub fn new(repository: SprintRepository, events: ProjectEvents) -> Self {
        Self { repository, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        self.repository
            .member_role(project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Sprints of a project the user is a member of, active first.
    pub async fn list(&self, user: Uuid, project: Uuid) -> AppResult<Vec<SprintDetail>> {
        self.check_member(user, project).await?;
        self.repository.list(project).await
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
        let titles = body.objectives.unwrap_or_default();
        let objectives = titles
            .iter()
            .enumerate()
            .map(|(i, title)| (i as f64, title.trim()))
            .filter(|(_, title)| !title.is_empty())
            .collect();
        let detail = self
            .repository
            .insert(
                project,
                NewSprint {
                    name,
                    goal: body.goal.as_deref().unwrap_or_default(),
                    starts_on: body.starts_on,
                    ends_on: body.ends_on,
                    objectives,
                },
            )
            .await?;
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
        let detail = self.repository.detail(project, sprint).await?;
        if detail.sprint.status == SprintStatus::Completed {
            return Err(AppError::BadRequest(
                "completed sprints are read-only".into(),
            ));
        }
        let title = body.title.trim();
        if title.is_empty() {
            return Err(AppError::BadRequest("title required".into()));
        }
        let objective = self.repository.insert_objective(sprint, title).await?;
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
