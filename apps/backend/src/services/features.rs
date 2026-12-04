use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateFeatureRequest, Feature},
    repositories::features::FeatureRepository,
};

const DEFAULT_COLOR: &str = "#0D9488";

/// Project features, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Features {
    repository: FeatureRepository,
    events: ProjectEvents,
}

impl Features {
    pub fn new(repository: FeatureRepository, events: ProjectEvents) -> Self {
        Self { repository, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        self.repository
            .member_role(project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Features of a project the user is a member of.
    pub async fn list(&self, user: Uuid, project: Uuid) -> AppResult<Vec<Feature>> {
        self.check_member(user, project).await?;
        self.repository.list(project).await
    }

    /// Creates a feature for a project member and broadcasts it.
    pub async fn create(
        &self,
        user: Uuid,
        project: Uuid,
        body: CreateFeatureRequest,
    ) -> AppResult<Feature> {
        self.check_member(user, project).await?;
        let name = body.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("name required".into()));
        }
        let feature = self
            .repository
            .insert(
                project,
                name,
                &body.description.unwrap_or_default(),
                body.color.as_deref().unwrap_or(DEFAULT_COLOR),
            )
            .await?;
        self.events.broadcast(
            project,
            ProjectEvent::FeatureCreated {
                feature: feature.clone(),
            },
        );
        Ok(feature)
    }
}
