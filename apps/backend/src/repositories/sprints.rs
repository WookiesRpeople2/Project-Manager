use chrono::NaiveDate;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{Sprint, SprintDetail, SprintObjective},
    repositories::membership::member_role,
    vocabulary::MemberRole,
};

pub const SPRINT_COLS: &str = "id, project_id, name, goal, status, starts_on, ends_on,
                started_at, ended_at, created_at";

pub struct NewSprint<'a> {
    pub name: &'a str,
    pub goal: &'a str,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    /// Objective titles with their board positions.
    pub objectives: Vec<(f64, &'a str)>,
}

#[derive(Clone)]
pub struct SprintRepository {
    db: PgPool,
}

impl SprintRepository {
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

    /// Sprints of a project, active first.
    pub async fn list(&self, project_id: Uuid) -> AppResult<Vec<SprintDetail>> {
        let sprints = sqlx::query_as::<_, Sprint>(&format!(
            "SELECT {SPRINT_COLS} FROM sprints
             WHERE project_id = $1
             ORDER BY
               CASE status WHEN 'active' THEN 0 WHEN 'planned' THEN 1 ELSE 2 END,
               created_at DESC"
        ))
        .bind(project_id)
        .fetch_all(&self.db)
        .await?;

        let mut out = Vec::with_capacity(sprints.len());
        for sprint in sprints {
            let objectives = load_objectives(&self.db, sprint.id).await?;
            out.push(SprintDetail { sprint, objectives });
        }
        Ok(out)
    }

    pub async fn detail(&self, project_id: Uuid, sprint_id: Uuid) -> AppResult<SprintDetail> {
        load_detail(&self.db, project_id, sprint_id).await
    }

    pub async fn insert(&self, project_id: Uuid, sprint: NewSprint<'_>) -> AppResult<SprintDetail> {
        let mut tx = self.db.begin().await?;
        lock_sprint_schedule(&mut tx, project_id).await?;
        let inserted = sqlx::query_as::<_, Sprint>(&format!(
            "INSERT INTO sprints (project_id, name, goal, starts_on, ends_on)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING {SPRINT_COLS}"
        ))
        .bind(project_id)
        .bind(sprint.name)
        .bind(sprint.goal)
        .bind(sprint.starts_on)
        .bind(sprint.ends_on)
        .fetch_one(&mut *tx)
        .await?;

        for (position, title) in sprint.objectives {
            sqlx::query(
                "INSERT INTO sprint_objectives (sprint_id, title, position) VALUES ($1, $2, $3)",
            )
            .bind(inserted.id)
            .bind(title)
            .bind(position)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        load_detail(&self.db, project_id, inserted.id).await
    }

    /// Appends an objective after the sprint's last one.
    pub async fn insert_objective(
        &self,
        sprint_id: Uuid,
        title: &str,
    ) -> AppResult<SprintObjective> {
        let max: (Option<f64>,) =
            sqlx::query_as("SELECT MAX(position) FROM sprint_objectives WHERE sprint_id = $1")
                .bind(sprint_id)
                .fetch_one(&self.db)
                .await?;
        let position = max.0.unwrap_or(-1.0) + 1.0;
        Ok(sqlx::query_as::<_, SprintObjective>(
            "INSERT INTO sprint_objectives (sprint_id, title, position)
             VALUES ($1, $2, $3)
             RETURNING id, sprint_id, title, done, position, created_at",
        )
        .bind(sprint_id)
        .bind(title)
        .bind(position)
        .fetch_one(&self.db)
        .await?)
    }
}

pub async fn lock_sprint_schedule(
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

pub async fn load_objectives(db: &PgPool, sprint_id: Uuid) -> AppResult<Vec<SprintObjective>> {
    Ok(sqlx::query_as::<_, SprintObjective>(
        "SELECT id, sprint_id, title, done, position, created_at
         FROM sprint_objectives
         WHERE sprint_id = $1
         ORDER BY position, created_at",
    )
    .bind(sprint_id)
    .fetch_all(db)
    .await?)
}

pub async fn load_detail(
    db: &PgPool,
    project_id: Uuid,
    sprint_id: Uuid,
) -> AppResult<SprintDetail> {
    let sprint = sqlx::query_as::<_, Sprint>(&format!(
        "SELECT {SPRINT_COLS} FROM sprints WHERE id = $1 AND project_id = $2"
    ))
    .bind(sprint_id)
    .bind(project_id)
    .fetch_optional(db)
    .await?
    .ok_or(AppError::NotFound)?;
    let objectives = load_objectives(db, sprint_id).await?;
    Ok(SprintDetail { sprint, objectives })
}
