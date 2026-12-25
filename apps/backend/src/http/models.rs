use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{FromJsonQueryResult, FromQueryResult};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::entities;
use crate::http::vocabulary::{
    DiscordTargetKind, DocumentKind, MemberRole, MockupKind, RepoKind, RoadmapStatus, SprintStatus,
    TaskField, TaskPriority,
};
pub fn nullable<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OkResponse {
    pub ok: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SyncCommitsResponse {
    pub synced: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Serialize, FromQueryResult, ToSchema)]
pub struct TaskCommitCount {
    pub task_id: Uuid,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    /// False for accounts that sign in with emailed links only.
    pub has_password: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
    /// The role of the user who asked.
    pub role: MemberRole,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct ProjectRepo {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub kind: RepoKind,
    #[schema(required = true)]
    pub github_repo: Option<String>,
    #[schema(required = true)]
    pub local_path: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct BoardColumn {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub position: f64,
    /// True for exactly one column per project. Tasks in it, or in a later column, are finished.
    pub is_done: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(
    Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema, FromJsonQueryResult,
)]
pub struct TaskSpec {
    #[serde(default)]
    #[schema(required = true)]
    pub goal: String,
    #[serde(default)]
    #[schema(required = true)]
    pub criteria: Vec<SpecCriterion>,
    #[serde(default)]
    #[schema(required = true)]
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SpecCriterion {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(
    Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema, FromJsonQueryResult,
)]
pub struct TaskFields(pub Vec<TaskField>);

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct Feature {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub description: String,
    pub color: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct Task {
    pub id: Uuid,
    pub project_id: Uuid,
    pub column_id: Uuid,
    #[schema(required = true)]
    pub assignee_id: Option<Uuid>,
    #[schema(required = true)]
    pub sprint_id: Option<Uuid>,
    pub title: String,
    pub description: String,
    pub spec: TaskSpec,
    pub position: f64,
    pub priority: TaskPriority,
    #[schema(required = true)]
    pub story_points: Option<i32>,
    pub hidden_fields: TaskFields,
    pub task_number: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub column_entered_at: DateTime<Utc>,
    #[sea_orm(skip)]
    pub feature_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct Sprint {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub goal: String,
    pub status: SprintStatus,
    #[schema(required = true)]
    pub starts_on: Option<NaiveDate>,
    #[schema(required = true)]
    pub ends_on: Option<NaiveDate>,
    #[schema(required = true)]
    pub started_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub ended_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct SprintObjective {
    pub id: Uuid,
    pub sprint_id: Uuid,
    pub title: String,
    pub done: bool,
    pub position: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct RoadmapItem {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub status: RoadmapStatus,
    #[schema(required = true)]
    pub starts_on: Option<NaiveDate>,
    #[schema(required = true)]
    pub ends_on: Option<NaiveDate>,
    pub color: String,
    pub position: f64,
    #[schema(required = true)]
    pub sprint_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SprintDetail {
    #[serde(flatten)]
    pub sprint: Sprint,
    pub objectives: Vec<SprintObjective>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct TaskMockup {
    pub id: Uuid,
    pub task_id: Uuid,
    pub kind: MockupKind,
    pub title: String,
    #[schema(required = true)]
    pub url: Option<String>,
    #[schema(required = true)]
    pub file_path: Option<String>,
    #[schema(required = true)]
    pub mime: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TaskWatchers {
    pub user_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TaskComment {
    pub id: Uuid,
    pub task_id: Uuid,
    /// Null once the author deletes their account.
    #[schema(required = true)]
    pub author_id: Option<Uuid>,
    #[schema(required = true)]
    pub author_name: Option<String>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct Commit {
    pub id: Uuid,
    pub project_id: Uuid,
    pub repo_id: Uuid,
    pub sha: String,
    pub message: String,
    pub author: String,
    #[schema(required = true)]
    pub committed_at: Option<DateTime<Utc>>,
    pub source: RepoKind,
    #[schema(required = true)]
    pub html_url: Option<String>,
    pub repo_name: String,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct DocFolder {
    pub id: Uuid,
    pub project_id: Uuid,
    #[schema(required = true)]
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct Document {
    pub id: Uuid,
    pub project_id: Uuid,
    #[schema(required = true)]
    pub folder_id: Option<Uuid>,
    pub name: String,
    pub mime: String,
    pub file_path: String,
    pub kind: DocumentKind,
    pub pinned: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct DocumentAttachment {
    pub id: Uuid,
    pub document_id: Uuid,
    pub name: String,
    pub mime: String,
    pub file_path: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub email: String,
    /// Omit to sign in with emailed links only.
    #[schema(required = false)]
    pub password: Option<String>,
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VerifyEmailRequest {
    pub token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResendVerificationRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MagicLinkRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConsumeMagicLinkRequest {
    pub token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteAccountRequest {
    /// The account's own email, typed as confirmation.
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    /// Required when the account already has a password.
    #[schema(required = false)]
    pub current_password: Option<String>,
    pub new_password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthResponse {
    pub token: String,
    pub user: User,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisterResponse {
    pub email: String,
    #[schema(required = false)]
    pub session: Option<AuthResponse>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFeatureRequest {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFeatureRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateProjectRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRepoRequest {
    pub name: String,
    pub kind: RepoKind,
    pub github_repo: Option<String>,
    pub local_path: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateRepoRequest {
    pub name: Option<String>,
    pub github_repo: Option<String>,
    pub local_path: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddMemberRequest {
    pub email: String,
    pub role: Option<MemberRole>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateColumnRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateColumnRequest {
    pub name: Option<String>,
    pub position: Option<f64>,
    /// `true` makes this the done column instead of the current one.
    pub is_done: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTaskRequest {
    pub title: String,
    pub column_id: Uuid,
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    #[schema(minimum = 0, maximum = 100)]
    pub story_points: Option<i32>,
    pub hidden_fields: Option<TaskFields>,
    pub feature_ids: Option<Vec<Uuid>>,
    pub assignee_id: Option<Uuid>,
    pub sprint_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTaskRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(minimum = 0, maximum = 100)]
    pub story_points: Option<Option<i32>>,
    pub hidden_fields: Option<TaskFields>,
    pub spec: Option<TaskSpec>,
    pub column_id: Option<Uuid>,
    pub feature_ids: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "nullable")]
    pub assignee_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "nullable")]
    pub sprint_id: Option<Option<Uuid>>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct SprintAutomation {
    #[schema(minimum = 0, maximum = 90)]
    pub duration_days: i32,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct StalledTaskAlerts {
    #[schema(minimum = 0, maximum = 30)]
    pub days_in_column: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordTargetView {
    pub id: Uuid,
    pub kind: DiscordTargetKind,
    pub guild_id: Option<String>,
    #[schema(required = true)]
    pub channel_id: Option<String>,
    #[schema(required = true)]
    pub user_id: Option<String>,
    #[schema(required = true)]
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DiscordTargetUpdate {
    pub kind: DiscordTargetKind,
    #[serde(default)]
    #[schema(required = true)]
    pub guild_id: Option<String>,
    #[serde(default)]
    #[schema(required = true)]
    pub channel_id: Option<String>,
    #[serde(default)]
    #[schema(required = true)]
    pub user_id: Option<String>,
    #[serde(default)]
    #[schema(required = true)]
    pub label: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectIntegrations {
    pub email_enabled: bool,
    pub discord_enabled: bool,
    pub discord_configured: bool,
    pub discord_targets: Vec<DiscordTargetView>,
    #[schema(minimum = 0, maximum = 30)]
    pub days_in_column: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProjectIntegrations {
    pub email_enabled: bool,
    pub discord_enabled: bool,
    /// Omit to leave unchanged; `null` or `[]` clears; array replaces all destinations.
    #[serde(default, deserialize_with = "nullable")]
    pub discord_targets: Option<Option<Vec<DiscordTargetUpdate>>>,
    #[schema(minimum = 0, maximum = 30)]
    pub days_in_column: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordStatus {
    pub configured: bool,
    pub connected: bool,
    pub username: Option<String>,
    pub bot_invite_url: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordGuild {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordChannelOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordMemberOption {
    pub id: String,
    pub username: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscordDestination {
    pub kind: DiscordTargetKind,
    pub id: String,
    pub label: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSprintRequest {
    pub name: String,
    pub goal: Option<String>,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub objectives: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSprintRequest {
    pub name: Option<String>,
    pub goal: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub starts_on: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "nullable")]
    pub ends_on: Option<Option<NaiveDate>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateObjectiveRequest {
    pub title: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRoadmapItemRequest {
    pub title: String,
    pub description: Option<String>,
    pub status: Option<RoadmapStatus>,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub color: Option<String>,
    pub sprint_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateRoadmapItemRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<RoadmapStatus>,
    #[serde(default, deserialize_with = "nullable")]
    pub starts_on: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "nullable")]
    pub ends_on: Option<Option<NaiveDate>>,
    pub color: Option<String>,
    pub position: Option<f64>,
    #[serde(default, deserialize_with = "nullable")]
    pub sprint_id: Option<Option<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateObjectiveRequest {
    pub title: Option<String>,
    pub done: Option<bool>,
    pub position: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTextDocumentRequest {
    pub name: String,
    pub content: Option<String>,
    pub pinned: Option<bool>,
    pub folder_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDocumentRequest {
    pub name: Option<String>,
    pub content: Option<String>,
    pub pinned: Option<bool>,
    #[serde(default, deserialize_with = "nullable")]
    pub folder_id: Option<Option<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCommentRequest {
    pub body: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCommentRequest {
    pub body: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MoveTaskRequest {
    pub column_id: Uuid,
    pub position: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateIframeMockupRequest {
    pub title: Option<String>,
    pub url: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectBoard {
    pub project: Project,
    pub columns: Vec<BoardColumn>,
    pub tasks: Vec<Task>,
    pub features: Vec<Feature>,
    pub members: Vec<ProjectMemberView>,
}

#[derive(Debug, Serialize, FromQueryResult, ToSchema)]
pub struct ProjectMemberView {
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
    pub role: MemberRole,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StartOAuthRequest {
    pub return_to: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StartOAuthResponse {
    pub url: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GithubStatus {
    pub connected: bool,
    #[schema(required = true)]
    pub login: Option<String>,
    pub configured: bool,
}

/// The query string an MCP client sends to the authorization endpoint
/// (OAuth 2.1 authorization request with PKCE and an RFC 8707 resource indicator).
#[derive(Debug, Clone, Default, Deserialize, Serialize, ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OAuthAuthorizationRequest {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub scope: Option<String>,
    pub state: Option<String>,
    pub resource: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OAuthConsent {
    pub client_name: String,
    pub redirect_uri: String,
    /// True when the client receives the code on this machine (loopback or a native app scheme),
    /// so the consent page cannot vouch for who is on the other end.
    pub local_redirect: bool,
    pub scope: String,
    /// Set when the request is invalid in a way the client must hear about; send the user there.
    #[schema(required = true)]
    pub error_redirect: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OAuthDecisionRequest {
    pub approve: bool,
    pub request: OAuthAuthorizationRequest,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OAuthRedirect {
    pub redirect_url: String,
}

/// An MCP client the user authorized; revoking it ends the client's access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromQueryResult, ToSchema)]
pub struct ConnectedApp {
    pub id: Uuid,
    pub client_name: String,
    pub connected_at: DateTime<Utc>,
    #[schema(required = true)]
    pub last_refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromQueryResult)]
pub struct SprintEndingEvent {
    pub sprint_id: Uuid,
    pub sprint_name: String,
    pub ends_on: NaiveDate,
    pub project_id: Uuid,
    pub project_name: String,
}

#[derive(Debug, FromQueryResult)]
pub struct StalledTaskEvent {
    pub task_id: Uuid,
    pub task_number: i32,
    pub title: String,
    pub column_name: String,
    pub column_entered_at: DateTime<Utc>,
    pub project_id: Uuid,
    pub project_name: String,
    pub stalled_task_days: i32,
    pub assignee_name: String,
}

macro_rules! from_entity {
    ($($model:ident from $entity:ident { $($field:ident),+ $(,)? })+) => {$(
        impl From<entities::$entity::Model> for $model {
            fn from(row: entities::$entity::Model) -> Self {
                Self { $($field: row.$field),+ }
            }
        }
    )+};
}

from_entity! {
    BoardColumn from board_columns { id, project_id, name, position, is_done, created_at }
    Feature from features { id, project_id, name, description, color, created_at }
    Sprint from sprints {
        id, project_id, name, goal, status, starts_on, ends_on, started_at, ended_at, created_at,
    }
    SprintObjective from sprint_objectives { id, sprint_id, title, done, position, created_at }
    RoadmapItem from roadmap_items {
        id, project_id, title, description, status, starts_on, ends_on, color, position,
        sprint_id, created_at,
    }
    TaskMockup from task_mockups { id, task_id, kind, title, url, file_path, mime, created_at }
    DocFolder from document_folders { id, project_id, parent_id, name, created_at }
    Document from documents {
        id, project_id, folder_id, name, mime, file_path, kind, pinned, created_at,
    }
    DocumentAttachment from document_attachments {
        id, document_id, name, mime, file_path, created_at,
    }
}

impl From<entities::users::Model> for User {
    fn from(row: entities::users::Model) -> Self {
        Self {
            id: row.id,
            email: row.email,
            name: row.name,
            created_at: row.created_at,
            has_password: row.password_hash.is_some(),
        }
    }
}

impl From<(entities::projects::Model, MemberRole)> for Project {
    fn from((row, role): (entities::projects::Model, MemberRole)) -> Self {
        Self {
            id: row.id,
            name: row.name,
            slug: row.slug,
            created_at: row.created_at,
            role,
        }
    }
}

impl
    From<(
        entities::task_comments::Model,
        Option<entities::users::Model>,
    )> for TaskComment
{
    fn from(
        (comment, author): (
            entities::task_comments::Model,
            Option<entities::users::Model>,
        ),
    ) -> Self {
        Self {
            id: comment.id,
            task_id: comment.task_id,
            author_id: comment.author_id,
            author_name: author.map(|author| author.name),
            body: comment.body,
            created_at: comment.created_at,
        }
    }
}

impl From<entities::tasks::Model> for Task {
    fn from(row: entities::tasks::Model) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            column_id: row.column_id,
            assignee_id: row.assignee_id,
            sprint_id: row.sprint_id,
            title: row.title,
            description: row.description,
            spec: row.spec,
            position: row.position,
            priority: row.priority,
            story_points: row.story_points,
            hidden_fields: row.hidden_fields,
            task_number: row.task_number,
            created_at: row.created_at,
            updated_at: row.updated_at,
            column_entered_at: row.column_entered_at,
            feature_ids: Vec::new(),
        }
    }
}
