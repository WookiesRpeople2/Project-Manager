use crate::{
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateTaskRequest, Task, UpdateTaskRequest},
    repositories::tasks::TaskRepository,
};
use std::sync::Arc;

use crate::vocabulary::MemberRole;
use uuid::Uuid;

#[derive(Clone)]
pub struct Tasks {
    repository: Arc<dyn TaskRepository>,
    events: ProjectEvents,
}

impl Tasks {
    pub fn new(repository: impl TaskRepository + 'static, events: ProjectEvents) -> Self {
        Self {
            repository: Arc::new(repository),
            events,
        }
    }

    pub async fn member_role(&self, user: Uuid, project: Uuid) -> AppResult<MemberRole> {
        self.repository
            .member_role(project, user)
            .await?
            .ok_or(AppError::Forbidden)
    }

    pub async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        self.member_role(user, project).await?;
        Ok(())
    }

    pub async fn create(
        &self,
        user: Uuid,
        project: Uuid,
        mut body: CreateTaskRequest,
    ) -> AppResult<Task> {
        self.check_member(user, project).await?;
        if body.title.trim().is_empty() {
            return Err(AppError::BadRequest("title required".into()));
        }
        body.title = body.title.trim().to_owned();
        let task = self.repository.create(project, body).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskCreated { task: task.clone() });
        Ok(task)
    }

    pub async fn get(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<Task> {
        self.check_member(user, project).await?;
        self.repository.fetch_task(project, id).await
    }

    pub async fn update(
        &self,
        user: Uuid,
        project: Uuid,
        id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        self.check_member(user, project).await?;
        let task = self.repository.update(project, id, body).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskUpdated { task: task.clone() });
        Ok(task)
    }

    pub async fn move_to_column(
        &self,
        user: Uuid,
        project: Uuid,
        id: Uuid,
        column: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task> {
        self.check_member(user, project).await?;
        let task = self
            .repository
            .move_to_column(project, id, column, position)
            .await?;
        self.events
            .broadcast(project, ProjectEvent::TaskMoved { task: task.clone() });
        Ok(task)
    }

    pub async fn delete(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<()> {
        self.check_member(user, project).await?;
        self.repository.delete(project, id).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskDeleted { task_id: id });
        Ok(())
    }

    pub(crate) async fn projects(
        &self,
        user_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(Uuid, String)>> {
        self.repository.projects(user_id, query).await
    }

    pub(crate) async fn columns(
        &self,
        project_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(Uuid, String)>> {
        self.repository.columns(project_id, query).await
    }

    pub(crate) async fn tasks(
        &self,
        project_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(i32, String)>> {
        self.repository.tasks(project_id, query).await
    }

    pub(crate) async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid> {
        self.repository.linked_user(discord_id).await
    }

    pub(crate) async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>> {
        self.repository.active_sprint(project_id).await
    }

    pub(crate) async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid> {
        self.repository.task_id(project_id, number).await
    }

    pub(crate) async fn columns_named(
        &self,
        project_id: Uuid,
        name: &str,
    ) -> AppResult<Vec<(Uuid, bool)>> {
        self.repository.columns_named(project_id, name).await
    }
}

#[cfg(test)]
impl Tasks {
    pub(crate) fn closed() -> Self {
        Self::new(ClosedRepository, ProjectEvents::default())
    }
}

#[cfg(test)]
struct ClosedRepository;

#[cfg(test)]
#[async_trait::async_trait]
impl TaskRepository for ClosedRepository {
    async fn member_role(&self, _: Uuid, _: Uuid) -> AppResult<Option<MemberRole>> {
        unreachable!("task repository unused")
    }

    async fn create(&self, _: Uuid, _: CreateTaskRequest) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn fetch_task(&self, _: Uuid, _: Uuid) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn update(&self, _: Uuid, _: Uuid, _: UpdateTaskRequest) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn move_to_column(&self, _: Uuid, _: Uuid, _: Uuid, _: Option<f64>) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn delete(&self, _: Uuid, _: Uuid) -> AppResult<()> {
        unreachable!("task repository unused")
    }

    async fn projects(&self, _: Uuid, _: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("task repository unused")
    }

    async fn columns(&self, _: Uuid, _: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("task repository unused")
    }

    async fn tasks(&self, _: Uuid, _: String) -> AppResult<Vec<(i32, String)>> {
        unreachable!("task repository unused")
    }

    async fn linked_user(&self, _: &str) -> AppResult<Uuid> {
        unreachable!("task repository unused")
    }

    async fn active_sprint(&self, _: Uuid) -> AppResult<Option<Uuid>> {
        unreachable!("task repository unused")
    }

    async fn task_id(&self, _: Uuid, _: i32) -> AppResult<Uuid> {
        unreachable!("task repository unused")
    }

    async fn columns_named(&self, _: Uuid, _: &str) -> AppResult<Vec<(Uuid, bool)>> {
        unreachable!("task repository unused")
    }
}
