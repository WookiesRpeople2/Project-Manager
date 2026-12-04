use uuid::Uuid;

use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Set,
};

use crate::http::{
    entities::features,
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateFeatureRequest, Feature},
    services::projects::member_role,
};

const DEFAULT_COLOR: &str = "#0D9488";

/// Project features, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Features {
    db: DatabaseConnection,
    events: ProjectEvents,
}

impl Features {
    pub fn new(db: DatabaseConnection, events: ProjectEvents) -> Self {
        Self { db, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        member_role(&self.db, project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Features of a project the user is a member of.
    pub async fn list(&self, user: Uuid, project: Uuid) -> AppResult<Vec<Feature>> {
        self.check_member(user, project).await?;
        Ok(features::Entity::find()
            .filter(features::Column::ProjectId.eq(project))
            .order_by_asc(features::Column::CreatedAt)
            .all(&self.db)
            .await?
            .into_iter()
            .map(Feature::from)
            .collect())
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
        let feature = Feature::from(
            features::ActiveModel {
                project_id: Set(project),
                name: Set(name.to_owned()),
                description: Set(body.description.unwrap_or_default()),
                color: Set(body.color.unwrap_or_else(|| DEFAULT_COLOR.to_owned())),
                ..Default::default()
            }
            .insert(&self.db)
            .await?,
        );
        self.events.broadcast(
            project,
            ProjectEvent::FeatureCreated {
                feature: feature.clone(),
            },
        );
        Ok(feature)
    }
}
