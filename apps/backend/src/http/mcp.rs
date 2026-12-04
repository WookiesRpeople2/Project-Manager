//! Model Context Protocol endpoint (Streamable HTTP, JSON responses only).
//!
//! MCP clients authenticate with the same bearer token as the REST API and get
//! the same project-membership checks, because every tool calls the functions
//! the REST handlers use.

use axum::{
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    http::auth::AuthUser,
    error::AppError,
    models::CreateTaskRequest,
    http::routes::{
        projects::{member_projects, project_columns},
    },
    http::state::AppState,
    vocabulary::TaskPriority,
};

/// Newest first; the first entry is offered when the client asks for an unknown version.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const INSTRUCTIONS: &str = "Create Project Manager tasks. Call list_projects to find a project, \
list_columns to see its board columns, then create_task. create_task puts the task in the \
first column when column_id is omitted.";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

pub async fn handle(State(state): State<AppState>, user: AuthUser, body: Bytes) -> Response {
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
    match dispatch(&state, &user, method, params).await {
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

async fn dispatch(state: &AppState, user: &AuthUser, method: &str, params: Value) -> RpcResult {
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
struct CreateTaskArgs {
    project_id: Uuid,
    title: String,
    column_id: Option<Uuid>,
    description: Option<String>,
    priority: Option<TaskPriority>,
}

async fn call_tool(state: &AppState, user: &AuthUser, params: Value) -> RpcResult {
    let call: ToolCall =
        serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, e.to_string()))?;
    let outcome = match call.name.as_str() {
        "list_projects" => list_projects(state, user, call.arguments).await,
        "list_columns" => list_columns(state, user, call.arguments).await,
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

async fn list_projects(state: &AppState, user: &AuthUser, args: Value) -> Result<Value, AppError> {
    let NoArgs {} = arguments(args)?;
    let projects = member_projects(state, user).await?;
    Ok(json!({ "projects": projects }))
}

async fn list_columns(state: &AppState, user: &AuthUser, args: Value) -> Result<Value, AppError> {
    let ProjectArgs { project_id } = arguments(args)?;
    let columns = project_columns(state, user, project_id).await?;
    Ok(json!({ "columns": columns }))
}

async fn create_task(state: &AppState, user: &AuthUser, args: Value) -> Result<Value, AppError> {
    let args: CreateTaskArgs = arguments(args)?;
    let column_id = match args.column_id {
        Some(column_id) => column_id,
        None => project_columns(state, user, args.project_id)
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
        feature_ids: None,
        assignee_id: None,
        sprint_id: None,
    };
    let task = state.tasks.create(user.id, args.project_id, request).await?;
    Ok(json!({ "task": task }))
}
