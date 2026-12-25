use sea_orm::{
    sea_query::{Expr, LockType},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{board_columns, project_integrations, project_members, projects, tasks, users},
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{
        AddMemberRequest, BoardColumn, CreateColumnRequest, CreateProjectRequest, Project,
        ProjectMemberView,
    },
    vocabulary::MemberRole,
};

const DEFAULT_COLUMNS: [&str; 5] = ["Todo", "In progress", "Reviewing", "Validating", "Done"];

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

    pub async fn list(&self, user: Uuid) -> AppResult<Vec<Project>> {
        Ok(project_members::Entity::find()
            .find_also_related(projects::Entity)
            .filter(project_members::Column::UserId.eq(user))
            .order_by_desc(projects::Column::CreatedAt)
            .all(&self.db)
            .await?
            .into_iter()
            .filter_map(|(member, project)| Some(Project::from((project?, member.role))))
            .collect())
    }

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
                is_done: Set(position == DEFAULT_COLUMNS.len() - 1),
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
        Ok((project, MemberRole::Owner).into())
    }

    pub async fn columns(&self, user: Uuid, project: Uuid) -> AppResult<Vec<BoardColumn>> {
        self.check_member(user, project).await?;
        columns_of(&self.db, project).await
    }

    pub async fn create_column(
        &self,
        user: Uuid,
        project: Uuid,
        body: CreateColumnRequest,
    ) -> AppResult<BoardColumn> {
        check_editor(&self.db, project, user).await?;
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

impl Projects {
    async fn check_owner(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        if member_role(&self.db, project, user).await? != Some(MemberRole::Owner) {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }

    /// Adds a member, or changes the role of an existing one when the request names a role.
    pub async fn set_member(
        &self,
        user: Uuid,
        project: Uuid,
        body: AddMemberRequest,
    ) -> AppResult<ProjectMemberView> {
        self.check_owner(user, project).await?;
        let target = users::Entity::find()
            .filter(users::Column::Email.eq(body.email.trim().to_lowercase()))
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::BadRequest("user not found".into()))?;

        let tx = self.db.begin().await?;
        lock_members(&tx, project).await?;
        let current = member_role(&tx, project, target.id).await?;
        let role = body.role.or(current).unwrap_or(MemberRole::Member);
        let member = project_members::ActiveModel {
            project_id: Set(project),
            user_id: Set(target.id),
            role: Set(role),
        };
        if current.is_some() {
            member.update(&tx).await?;
        } else {
            member.insert(&tx).await?;
        }
        require_an_owner(&tx, project).await?;
        tx.commit().await?;
        Ok(ProjectMemberView {
            user_id: target.id,
            email: target.email,
            name: target.name,
            role,
        })
    }

    pub async fn remove_member(&self, user: Uuid, project: Uuid, target: Uuid) -> AppResult<()> {
        self.check_owner(user, project).await?;
        let tx = self.db.begin().await?;
        lock_members(&tx, project).await?;
        let removed = project_members::Entity::delete_by_id((project, target))
            .exec(&tx)
            .await?;
        if removed.rows_affected == 0 {
            return Err(AppError::NotFound);
        }
        require_an_owner(&tx, project).await?;
        tasks::Entity::update_many()
            .col_expr(tasks::Column::AssigneeId, Expr::value(None::<Uuid>))
            .filter(tasks::Column::ProjectId.eq(project))
            .filter(tasks::Column::AssigneeId.eq(target))
            .exec(&tx)
            .await?;
        tx.commit().await?;
        self.events
            .broadcast(project, ProjectEvent::MemberRemoved { user_id: target });
        Ok(())
    }
}

async fn lock_members(db: &impl ConnectionTrait, project: Uuid) -> AppResult<()> {
    projects::Entity::find_by_id(project)
        .lock(LockType::Update)
        .one(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

async fn require_an_owner(db: &impl ConnectionTrait, project: Uuid) -> AppResult<()> {
    let owners = project_members::Entity::find()
        .filter(project_members::Column::ProjectId.eq(project))
        .filter(project_members::Column::Role.eq(MemberRole::Owner))
        .count(db)
        .await?;
    if owners == 0 {
        return Err(AppError::BadRequest(
            "a project needs at least one owner".into(),
        ));
    }
    Ok(())
}

pub async fn check_editor(db: &impl ConnectionTrait, project: Uuid, user: Uuid) -> AppResult<()> {
    match member_role(db, project, user).await? {
        Some(role) if role.can_edit() => Ok(()),
        _ => Err(AppError::Forbidden),
    }
}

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

pub async fn lock_for_column_change(db: &impl ConnectionTrait, project: Uuid) -> AppResult<()> {
    projects::Entity::find_by_id(project)
        .lock(LockType::NoKeyUpdate)
        .one(db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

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
