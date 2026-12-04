use sea_orm::{
    sea_query::LockType, ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{board_columns, project_integrations, project_members, projects},
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{BoardColumn, CreateColumnRequest, CreateProjectRequest, Project},
    vocabulary::MemberRole,
};

const DEFAULT_COLUMNS: [&str; 5] = ["Todo", "In progress", "Reviewing", "Validating", "Done"];

/// Projects and their board columns, shared by the REST API and MCP.
#[derive(Clone)]
pub struct Projects {
    db: DatabaseConnection,
    events: ProjectEvents,
}

impl Projects {
    pub fn new(db: DatabaseConnection, events: ProjectEvents) -> Self {
        Self { db, events }
    }

    async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        member_role(&self.db, project, user)
            .await?
            .ok_or(AppError::Forbidden)?;
        Ok(())
    }

    /// Projects the user is a member of, newest first.
    pub async fn list(&self, user: Uuid) -> AppResult<Vec<Project>> {
        Ok(projects::Entity::find()
            .inner_join(project_members::Entity)
            .filter(project_members::Column::UserId.eq(user))
            .order_by_desc(projects::Column::CreatedAt)
            .all(&self.db)
            .await?
            .into_iter()
            .map(Project::from)
            .collect())
    }

    /// Creates a project owned by the user with the default board columns.
    pub async fn create(&self, user: Uuid, body: CreateProjectRequest) -> AppResult<Project> {
        let name = body.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("name required".into()));
        }
        let tx = self.db.begin().await?;
        let project = projects::ActiveModel {
            name: Set(name.to_owned()),
            slug: Set(slugify(name)),
            ..Default::default()
        }
        .insert(&tx)
        .await?;
        project_members::ActiveModel {
            project_id: Set(project.id),
            user_id: Set(user),
            role: Set(MemberRole::Owner),
        }
        .insert(&tx)
        .await?;
        board_columns::Entity::insert_many(DEFAULT_COLUMNS.iter().enumerate().map(
            |(position, name)| board_columns::ActiveModel {
                project_id: Set(project.id),
                name: Set((*name).to_owned()),
                position: Set(position as f64),
                ..Default::default()
            },
        ))
        .exec(&tx)
        .await?;
        project_integrations::ActiveModel {
            project_id: Set(project.id),
            ..Default::default()
        }
        .insert(&tx)
        .await?;
        tx.commit().await?;
        Ok(project.into())
    }

    /// Board columns of a project the user is a member of, in board order.
    pub async fn columns(&self, user: Uuid, project: Uuid) -> AppResult<Vec<BoardColumn>> {
        self.check_member(user, project).await?;
        columns_of(&self.db, project).await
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
        let tx = self.db.begin().await?;
        lock_for_column_change(&tx, project).await?;
        require_unique_column_name(&tx, project, None, name).await?;
        let last_positions: Vec<f64> = board_columns::Entity::find()
            .select_only()
            .column(board_columns::Column::Position)
            .filter(board_columns::Column::ProjectId.eq(project))
            .order_by_desc(board_columns::Column::Position)
            .order_by_desc(board_columns::Column::CreatedAt)
            .order_by_desc(board_columns::Column::Id)
            .limit(2)
            .into_tuple()
            .all(&tx)
            .await?;
        let column = board_columns::ActiveModel {
            project_id: Set(project),
            name: Set(name.to_owned()),
            position: Set(position_before_last(&last_positions)),
            ..Default::default()
        }
        .insert(&tx)
        .await?;
        tx.commit().await?;
        let column = BoardColumn::from(column);
        self.events.broadcast(
            project,
            ProjectEvent::ColumnCreated {
                column: column.clone(),
            },
        );
        Ok(column)
    }
}

/// The user's role in the project, or `None` when they are not a member.
pub async fn member_role(
    db: &impl ConnectionTrait,
    project: Uuid,
    user: Uuid,
) -> AppResult<Option<MemberRole>> {
    Ok(project_members::Entity::find_by_id((project, user))
        .one(db)
        .await?
        .map(|member| member.role))
}

/// Board columns of a project, in board order.
pub async fn columns_of(db: &impl ConnectionTrait, project: Uuid) -> AppResult<Vec<BoardColumn>> {
    Ok(board_columns::Entity::find()
        .filter(board_columns::Column::ProjectId.eq(project))
        .order_by_asc(board_columns::Column::Position)
        .all(db)
        .await?
        .into_iter()
        .map(BoardColumn::from)
        .collect())
}

/// Locks the project row so concurrent column changes run one at a time.
pub async fn lock_for_column_change(db: &impl ConnectionTrait, project: Uuid) -> AppResult<()> {
    projects::Entity::find_by_id(project)
        .lock(LockType::NoKeyUpdate)
        .one(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

/// Rejects `name` when another column of the project has it, ignoring case.
pub async fn require_unique_column_name(
    db: &impl ConnectionTrait,
    project: Uuid,
    column: Option<Uuid>,
    name: &str,
) -> AppResult<()> {
    let mut query = board_columns::Entity::find()
        .select_only()
        .column(board_columns::Column::Name)
        .filter(board_columns::Column::ProjectId.eq(project));
    if let Some(column) = column {
        query = query.filter(board_columns::Column::Id.ne(column));
    }
    let existing: Vec<String> = query.into_tuple().all(db).await?;
    let name = name.to_lowercase();
    if existing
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

#[cfg(test)]
#[test]
fn new_column_position_uses_the_end_of_the_workflow() {
    assert_eq!(position_before_last(&[4.0, 3.0]), 3.5);
    assert_eq!(position_before_last(&[4.0]), 3.0);
    assert_eq!(position_before_last(&[]), 0.0);
}
