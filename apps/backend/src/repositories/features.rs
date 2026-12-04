use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppResult, models::Feature, repositories::membership::member_role,
    vocabulary::MemberRole,
};

#[derive(Clone)]
pub struct FeatureRepository {
    db: PgPool,
}

impl FeatureRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub async fn member_role(
        &self,
        project_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<MemberRole>> {
        Ok(member_role(&self.db, project_id, user_id).await?)
    }

    pub async fn list(&self, project_id: Uuid) -> AppResult<Vec<Feature>> {
        Ok(sqlx::query_as::<_, Feature>(
            "SELECT id, project_id, name, description, color, created_at
             FROM features WHERE project_id = $1 ORDER BY created_at",
        )
        .bind(project_id)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn insert(
        &self,
        project_id: Uuid,
        name: &str,
        description: &str,
        color: &str,
    ) -> AppResult<Feature> {
        Ok(sqlx::query_as::<_, Feature>(
            "INSERT INTO features (project_id, name, description, color)
             VALUES ($1, $2, $3, $4)
             RETURNING id, project_id, name, description, color, created_at",
        )
        .bind(project_id)
        .bind(name)
        .bind(description)
        .bind(color)
        .fetch_one(&self.db)
        .await?)
    }
}
