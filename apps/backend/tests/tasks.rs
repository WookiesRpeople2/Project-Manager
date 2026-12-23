use chrono::Utc;
use project_manager::http::{
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateTaskRequest, Task, UpdateTaskRequest},
    services::tasks::{TaskRepository, Tasks},
    vocabulary::{MemberRole, TaskPriority},
};
use uuid::Uuid;

struct TaskRepositoryFixture {
    project: Uuid,
    member: Uuid,
}

#[async_trait::async_trait]
impl TaskRepository for TaskRepositoryFixture {
    async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>> {
        Ok((project == self.project && user == self.member).then_some(MemberRole::Member))
    }

    async fn create(&self, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
        let now = Utc::now();
        Ok(Task {
            id: Uuid::new_v4(),
            project_id,
            column_id: body.column_id,
            title: body.title,
            description: body.description.unwrap_or_default(),
            priority: body.priority.unwrap_or(TaskPriority::Medium),
            assignee_id: body.assignee_id,
            sprint_id: body.sprint_id,
            story_points: body.story_points,
            hidden_fields: body.hidden_fields.unwrap_or_default(),
            feature_ids: body.feature_ids.unwrap_or_default(),
            spec: Default::default(),
            position: 0.0,
            task_number: 1,
            created_at: now,
            updated_at: now,
            column_entered_at: now,
        })
    }

    async fn fetch_task(&self, _project_id: Uuid, _task_id: Uuid) -> AppResult<Task> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn update(
        &self,
        _project_id: Uuid,
        _task_id: Uuid,
        _body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn move_to_column(
        &self,
        _project_id: Uuid,
        _task_id: Uuid,
        _column_id: Uuid,
        _position: Option<f64>,
    ) -> AppResult<Task> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn delete(&self, _project_id: Uuid, _task_id: Uuid) -> AppResult<()> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn changed(
        &self,
        _actor: Uuid,
        _before: Option<&Task>,
        _after: Option<&Task>,
    ) -> AppResult<()> {
        Ok(())
    }

    async fn projects(&self, _user_id: Uuid, _query: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn columns(&self, _project_id: Uuid, _query: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn tasks(&self, _project_id: Uuid, _query: String) -> AppResult<Vec<(i32, String)>> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn linked_user(&self, _discord_id: &str) -> AppResult<Uuid> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn active_sprint(&self, _project_id: Uuid) -> AppResult<Option<Uuid>> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn task_id(&self, _project_id: Uuid, _number: i32) -> AppResult<Uuid> {
        unreachable!("unexpected lookup or mutation")
    }

    async fn columns_named(&self, _project_id: Uuid, _name: &str) -> AppResult<Vec<(Uuid, bool)>> {
        unreachable!("unexpected lookup or mutation")
    }
}

#[tokio::test]
async fn shared_task_service_authorizes_validates_and_publishes_creation() {
    let (project, member, outsider, column) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let events = ProjectEvents::default();
    let mut subscriber = events.project_sender(project).subscribe();
    let tasks = Tasks::new(TaskRepositoryFixture { project, member }, events);
    let request = |title: &str| CreateTaskRequest {
        title: title.into(),
        column_id: column,
        description: None,
        priority: None,
        story_points: None,
        hidden_fields: None,
        assignee_id: None,
        sprint_id: None,
        feature_ids: None,
    };

    assert!(matches!(
        tasks.create(outsider, project, request("Blocked")).await,
        Err(AppError::Forbidden)
    ));
    assert!(matches!(
        tasks.create(member, project, request("   ")).await,
        Err(AppError::BadRequest(_))
    ));
    for story_points in [Some(-1), Some(101)] {
        let body = CreateTaskRequest {
            story_points,
            ..request("Estimated")
        };
        assert!(matches!(
            tasks.create(member, project, body).await,
            Err(AppError::BadRequest(_))
        ));
    }
    assert!(matches!(
        subscriber.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));

    let task = tasks
        .create(member, project, request("  Ship  "))
        .await
        .unwrap();
    assert_eq!(task.title, "Ship");
    assert_eq!(task.column_id, column);
    let event: serde_json::Value = serde_json::from_str(&subscriber.try_recv().unwrap()).unwrap();
    assert_eq!(
        event,
        serde_json::to_value(ProjectEvent::TaskCreated { task }).unwrap()
    );
}
