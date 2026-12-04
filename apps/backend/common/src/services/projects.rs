use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{BoardColumn, CreateColumnRequest, CreateProjectRequest, Project},
    repositories::projects::ProjectRepository,
};

/// Projects and their board columns, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Projects {
    repository: ProjectRepository,
    events: ProjectEvents,
}

impl Projects {
    pub fn new(repository: ProjectRepository, events: ProjectEvents) -> Self {
        Self { repository, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        self.repository
            .member_role(project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Projects the user is a member of, newest first.
    pub async fn list(&self, user: Uuid) -> AppResult<Vec<Project>> {
        self.repository.member_projects(user).await
    }

    /// Creates a project owned by the user with the default board columns.
    pub async fn create(&self, user: Uuid, body: CreateProjectRequest) -> AppResult<Project> {
        let name = body.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("name required".into()));
        }
        self.repository.create(user, name, &slugify(name)).await
    }

    /// Board columns of a project the user is a member of, in board order.
    pub async fn columns(&self, user: Uuid, project: Uuid) -> AppResult<Vec<BoardColumn>> {
        self.check_member(user, project).await?;
        self.repository.columns(project).await
    }

    /// Inserts a column before the final workflow column and broadcasts it.
    pub async fn create_column(
        &self,
        user: Uuid,
        project: Uuid,
        body: CreateColumnRequest,
    ) -> AppResult<BoardColumn> {
        self.check_member(user, project).await?;
        let name = validate_column_name(&body.name)?;
        let column = self.repository.insert_column(project, name).await?;
        self.events.broadcast(
            project,
            ProjectEvent::ColumnCreated {
                column: column.clone(),
            },
        );
        Ok(column)
    }
}

pub fn validate_column_name(name: &str) -> AppResult<&str> {
    let name = name.trim();
    if !(1..=60).contains(&name.chars().count()) {
        return Err(AppError::BadRequest(
            "column name must be 1 to 60 characters".into(),
        ));
    }
    Ok(name)
}

fn slugify(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        format!("project-{}", &Uuid::new_v4().to_string()[..8])
    } else {
        format!("{}-{}", s, &Uuid::new_v4().to_string()[..6])
    }
}
