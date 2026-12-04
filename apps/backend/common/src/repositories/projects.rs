use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{BoardColumn, Project},
    repositories::membership::member_role,
    vocabulary::MemberRole,
};

const DEFAULT_COLUMNS: [&str; 5] = ["Todo", "In progress", "Reviewing", "Validating", "Done"];

#[derive(Clone)]
pub struct ProjectRepository {
    db: PgPool,
}

impl ProjectRepository {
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

    /// Projects the user is a member of, newest first.
    pub async fn member_projects(&self, user_id: Uuid) -> AppResult<Vec<Project>> {
        Ok(sqlx::query_as::<_, Project>(
            "SELECT p.id, p.name, p.slug, p.created_at
             FROM projects p
             JOIN project_members m ON m.project_id = p.id
             WHERE m.user_id = $1
             ORDER BY p.created_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.db)
        .await?)
    }

    /// Creates a project owned by `owner_id` with the default board columns.
    pub async fn create(&self, owner_id: Uuid, name: &str, slug: &str) -> AppResult<Project> {
        let mut tx = self.db.begin().await?;
        let project = sqlx::query_as::<_, Project>(
            "INSERT INTO projects (name, slug) VALUES ($1, $2)
             RETURNING id, name, slug, created_at",
        )
        .bind(name)
        .bind(slug)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO project_members (project_id, user_id, role) VALUES ($1, $2, 'owner')",
        )
        .bind(project.id)
        .bind(owner_id)
        .execute(&mut *tx)
        .await?;

        for (i, col) in DEFAULT_COLUMNS.iter().enumerate() {
            sqlx::query(
                "INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)",
            )
            .bind(project.id)
            .bind(*col)
            .bind(i as f64)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query("INSERT INTO project_integrations (project_id) VALUES ($1)")
            .bind(project.id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        Ok(project)
    }

    pub async fn columns(&self, project_id: Uuid) -> AppResult<Vec<BoardColumn>> {
        columns_of(&self.db, project_id).await
    }

    /// Inserts a column before the final workflow column.
    pub async fn insert_column(&self, project_id: Uuid, name: &str) -> AppResult<BoardColumn> {
        let mut tx = self.db.begin().await?;
        lock_project_for_column_change(&mut tx, project_id).await?;
        require_unique_column_name(&mut tx, project_id, None, name).await?;

        let last_positions = sqlx::query_scalar(
            "SELECT position FROM board_columns WHERE project_id = $1
             ORDER BY position DESC, created_at DESC, id DESC LIMIT 2",
        )
        .bind(project_id)
        .fetch_all(&mut *tx)
        .await?;
        let position = position_before_last(&last_positions);
        let column = sqlx::query_as::<_, BoardColumn>(
            "INSERT INTO board_columns (project_id, name, position) VALUES ($1, $2, $3)
             RETURNING id, project_id, name, position, created_at",
        )
        .bind(project_id)
        .bind(name)
        .bind(position)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(column)
    }
}

/// Board columns of a project, in board order.
pub async fn columns_of(db: &PgPool, project_id: Uuid) -> AppResult<Vec<BoardColumn>> {
    Ok(sqlx::query_as::<_, BoardColumn>(
        "SELECT id, project_id, name, position, created_at FROM board_columns
         WHERE project_id = $1 ORDER BY position",
    )
    .bind(project_id)
    .fetch_all(db)
    .await?)
}

pub async fn lock_project_for_column_change(
    db: &mut PgConnection,
    project_id: Uuid,
) -> AppResult<()> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects WHERE id = $1 FOR NO KEY UPDATE")
        .bind(project_id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

pub async fn require_unique_column_name(
    db: &mut PgConnection,
    project_id: Uuid,
    column_id: Option<Uuid>,
    name: &str,
) -> AppResult<()> {
    let existing_names = sqlx::query_scalar::<_, String>(
        "SELECT name FROM board_columns
         WHERE project_id = $1 AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind(project_id)
    .bind(column_id)
    .fetch_all(db)
    .await?;
    let name = name.to_lowercase();
    if existing_names
        .iter()
        .any(|existing| existing.trim().to_lowercase() == name)
    {
        return Err(AppError::BadRequest(
            "a column with this name already exists".into(),
        ));
    }
    Ok(())
}

fn position_before_last(last_positions: &[f64]) -> f64 {
    match last_positions {
        [last, previous, ..] => last.midpoint(*previous),
        [last] => last - 1.0,
        [] => 0.0,
    }
}

#[cfg(test)]
#[test]
fn new_column_position_uses_the_end_of_the_workflow() {
    assert_eq!(position_before_last(&[4.0, 3.0]), 3.5);
    assert_eq!(position_before_last(&[4.0]), 3.0);
    assert_eq!(position_before_last(&[]), 0.0);
}
