//! Model Context Protocol endpoint (Streamable HTTP, JSON responses only).
//!
//! MCP clients authenticate with an OAuth access token issued for this endpoint
//! (see `crate::http::oauth`) and get the same project-membership checks as the REST API,
//! because every tool calls the services the REST handlers use.

mod auth;

use axum::{
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Router,
};
use chrono::NaiveDate;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use uuid::Uuid;

use common::{
    error::AppError,
    models::{
        CreateColumnRequest, CreateFeatureRequest, CreateObjectiveRequest, CreateProjectRequest,
        CreateSprintRequest, CreateTaskRequest,
    },
    services::{
        features::Features,
        oauth::{OAuth, MCP_PATH},
        projects::Projects,
        sprints::Sprints,
        tasks::Tasks,
    },
    vocabulary::TaskPriority,
};

use self::auth::McpUser;

/// The services MCP tools call; the same ones the REST API uses.
#[derive(Clone)]
pub struct McpState {
    pub oauth: OAuth,
    pub projects: Projects,
    pub features: Features,
    pub sprints: Sprints,
    pub tasks: Tasks,
}

pub fn router(state: McpState) -> Router {
    Router::new()
        .route(MCP_PATH, post(handle))
        .with_state(state)
}

/// Newest first; the first entry is offered when the client asks for an unknown version.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const INSTRUCTIONS: &str = "Manage Project Manager boards over MCP. Prefer list_* tools before \
create_* ones. create_task puts the task in the first column when column_id is omitted. \
Sprint dates use YYYY-MM-DD.";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

async fn handle(State(state): State<McpState>, McpUser(user): McpUser, body: Bytes) -> Response {
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => return rpc_error(Value::Null, PARSE_ERROR, error.to_string()),
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        if message.is_object() && message.get("id").is_some() {
            return StatusCode::ACCEPTED.into_response();
        }
        return rpc_error(
            Value::Null,
            INVALID_REQUEST,
            "expected a JSON-RPC message".into(),
        );
    };
    let Some(id) = message.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response();
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    match dispatch(&state, user, method, params).await {
        Ok(result) => {
            axum::Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
        }
        Err((code, text)) => rpc_error(id, code, text),
    }
}

fn rpc_error(id: Value, code: i64, message: String) -> Response {
    let status = if code == PARSE_ERROR || code == INVALID_REQUEST {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::OK
    };
    let body = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
    (status, axum::Json(body)).into_response()
}

type RpcResult = Result<Value, (i64, String)>;

async fn dispatch(state: &McpState, user: Uuid, method: &str, params: Value) -> RpcResult {
    match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => call_tool(state, user, params).await,
        other => Err((METHOD_NOT_FOUND, format!("method not found: {other}"))),
    }
}

fn initialize(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .iter()
        .find(|version| Some(**version) == requested)
        .unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "project-manager", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tool_definitions() -> Value {
    let uuid = json!({ "type": "string", "format": "uuid" });
    let date = json!({ "type": "string", "format": "date", "description": "YYYY-MM-DD" });
    let priorities: Vec<&str> = TaskPriority::ALL.iter().map(|p| p.as_str()).collect();
    json!([
        {
            "name": "list_projects",
            "title": "List projects",
            "description": "List the projects you are a member of.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "create_project",
            "title": "Create project",
            "description": "Create a project you own with the default board columns.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "minLength": 1 } },
                "required": ["name"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "list_columns",
            "title": "List board columns",
            "description": "List a project's board columns in board order.",
            "inputSchema": {
                "type": "object",
                "properties": { "project_id": uuid },
                "required": ["project_id"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "create_column",
            "title": "Create board column",
            "description": "Append a column to a project's board.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": uuid,
                    "name": { "type": "string", "minLength": 1 },
                },
                "required": ["project_id", "name"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "list_sprints",
            "title": "List sprints",
            "description": "List a project's sprints with objectives (active first).",
            "inputSchema": {
                "type": "object",
                "properties": { "project_id": uuid },
                "required": ["project_id"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "create_sprint",
            "title": "Create sprint",
            "description": "Create a sprint. Optional objectives become sprint goals.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": uuid,
                    "name": { "type": "string", "minLength": 1 },
                    "goal": { "type": "string" },
                    "starts_on": date,
                    "ends_on": date,
                    "objectives": {
                        "type": "array",
                        "items": { "type": "string", "minLength": 1 },
                    },
                },
                "required": ["project_id", "name"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "create_sprint_objective",
            "title": "Create sprint objective",
            "description": "Add an objective to an existing sprint.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": uuid,
                    "sprint_id": uuid,
                    "title": { "type": "string", "minLength": 1 },
                },
                "required": ["project_id", "sprint_id", "title"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "list_features",
            "title": "List features",
            "description": "List a project's features.",
            "inputSchema": {
                "type": "object",
                "properties": { "project_id": uuid },
                "required": ["project_id"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "create_feature",
            "title": "Create feature",
            "description": "Create a feature label on a project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": uuid,
                    "name": { "type": "string", "minLength": 1 },
                    "description": { "type": "string" },
                    "color": { "type": "string", "description": "CSS color, default #0D9488" },
                },
                "required": ["project_id", "name"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "create_task",
            "title": "Create task",
            "description": "Create a task on a project's board. Omit column_id to use the first column.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": uuid,
                    "title": { "type": "string", "minLength": 1 },
                    "column_id": uuid,
                    "description": { "type": "string", "description": "Markdown" },
                    "priority": { "type": "string", "enum": priorities, "default": "medium" },
                    "sprint_id": uuid,
                    "feature_ids": { "type": "array", "items": uuid },
                },
                "required": ["project_id", "title"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
    ])
}

#[derive(Deserialize)]
struct ToolCall {
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectArgs {
    project_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateProjectArgs {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateColumnArgs {
    project_id: Uuid,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSprintArgs {
    project_id: Uuid,
    name: String,
    goal: Option<String>,
    starts_on: Option<NaiveDate>,
    ends_on: Option<NaiveDate>,
    objectives: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateObjectiveArgs {
    project_id: Uuid,
    sprint_id: Uuid,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateFeatureArgs {
    project_id: Uuid,
    name: String,
    description: Option<String>,
    color: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateTaskArgs {
    project_id: Uuid,
    title: String,
    column_id: Option<Uuid>,
    description: Option<String>,
    priority: Option<TaskPriority>,
    sprint_id: Option<Uuid>,
    feature_ids: Option<Vec<Uuid>>,
}

async fn call_tool(state: &McpState, user: Uuid, params: Value) -> RpcResult {
    let call: ToolCall =
        serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, e.to_string()))?;
    let outcome = match call.name.as_str() {
        "list_projects" => list_projects(state, user, call.arguments).await,
        "create_project" => create_project(state, user, call.arguments).await,
        "list_columns" => list_columns(state, user, call.arguments).await,
        "create_column" => create_column(state, user, call.arguments).await,
        "list_sprints" => list_sprints(state, user, call.arguments).await,
        "create_sprint" => create_sprint(state, user, call.arguments).await,
        "create_sprint_objective" => create_sprint_objective(state, user, call.arguments).await,
        "list_features" => list_features(state, user, call.arguments).await,
        "create_feature" => create_feature(state, user, call.arguments).await,
        "create_task" => create_task(state, user, call.arguments).await,
        other => return Err((INVALID_PARAMS, format!("unknown tool: {other}"))),
    };
    Ok(match outcome {
        Ok(content) => tool_result(content, false),
        Err(error) => tool_result(json!({ "error": tool_error_message(error) }), true),
    })
}

fn tool_result(content: Value, is_error: bool) -> Value {
    let text = serde_json::to_string_pretty(&content).unwrap_or_default();
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": content,
        "isError": is_error,
    })
}

fn tool_error_message(error: AppError) -> String {
    match error {
        AppError::Forbidden => "forbidden: you are not a member of this project".into(),
        AppError::Sqlx(_) | AppError::Anyhow(_) | AppError::Internal(_) => {
            tracing::error!("mcp tool failed: {error}");
            "internal error".into()
        }
        other => other.to_string(),
    }
}

fn arguments<T: DeserializeOwned>(arguments: Value) -> Result<T, AppError> {
    let arguments = if arguments.is_null() {
        json!({})
    } else {
        arguments
    };
    serde_json::from_value(arguments).map_err(|e| AppError::BadRequest(e.to_string()))
}

async fn list_projects(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let NoArgs {} = arguments(args)?;
    let projects = state.projects.list(user).await?;
    Ok(json!({ "projects": projects }))
}

async fn create_project(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let CreateProjectArgs { name } = arguments(args)?;
    let project = state
        .projects
        .create(user, CreateProjectRequest { name })
        .await?;
    Ok(json!({ "project": project }))
}

async fn list_columns(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let ProjectArgs { project_id } = arguments(args)?;
    let columns = state.projects.columns(user, project_id).await?;
    Ok(json!({ "columns": columns }))
}

async fn create_column(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let CreateColumnArgs { project_id, name } = arguments(args)?;
    let column = state
        .projects
        .create_column(user, project_id, CreateColumnRequest { name })
        .await?;
    Ok(json!({ "column": column }))
}

async fn list_sprints(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let ProjectArgs { project_id } = arguments(args)?;
    let sprints = state.sprints.list(user, project_id).await?;
    Ok(json!({ "sprints": sprints }))
}

async fn create_sprint(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let args: CreateSprintArgs = arguments(args)?;
    let sprint = state
        .sprints
        .create(
            user,
            args.project_id,
            CreateSprintRequest {
                name: args.name,
                goal: args.goal,
                starts_on: args.starts_on,
                ends_on: args.ends_on,
                objectives: args.objectives,
            },
        )
        .await?;
    Ok(json!({ "sprint": sprint }))
}

async fn create_sprint_objective(
    state: &McpState,
    user: Uuid,
    args: Value,
) -> Result<Value, AppError> {
    let CreateObjectiveArgs {
        project_id,
        sprint_id,
        title,
    } = arguments(args)?;
    let objective = state
        .sprints
        .create_objective(
            user,
            project_id,
            sprint_id,
            CreateObjectiveRequest { title },
        )
        .await?;
    Ok(json!({ "objective": objective }))
}

async fn list_features(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let ProjectArgs { project_id } = arguments(args)?;
    let features = state.features.list(user, project_id).await?;
    Ok(json!({ "features": features }))
}

async fn create_feature(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let args: CreateFeatureArgs = arguments(args)?;
    let feature = state
        .features
        .create(
            user,
            args.project_id,
            CreateFeatureRequest {
                name: args.name,
                description: args.description,
                color: args.color,
            },
        )
        .await?;
    Ok(json!({ "feature": feature }))
}

async fn create_task(state: &McpState, user: Uuid, args: Value) -> Result<Value, AppError> {
    let args: CreateTaskArgs = arguments(args)?;
    let column_id = match args.column_id {
        Some(column_id) => column_id,
        None => state
            .projects
            .columns(user, args.project_id)
            .await?
            .first()
            .map(|column| column.id)
            .ok_or_else(|| AppError::BadRequest("project has no columns".into()))?,
    };
    let request = CreateTaskRequest {
        title: args.title,
        column_id,
        description: args.description,
        priority: args.priority,
        feature_ids: args.feature_ids,
        assignee_id: None,
        sprint_id: args.sprint_id,
    };
    let task = state.tasks.create(user, args.project_id, request).await?;
    Ok(json!({ "task": task }))
}
