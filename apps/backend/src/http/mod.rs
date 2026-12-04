//! The REST API and the core domain every integration builds on.

pub mod auth;
pub mod entities;
pub mod error;
pub mod events;
pub mod forms;
pub mod migration;
pub mod models;
mod openapi;
pub mod platform;
pub mod router;
mod routes;
pub mod services;
pub mod state;
pub mod vocabulary;
mod ws;

use std::collections::BTreeMap;

use axum::{
    extract::{FromRequest, FromRequestParts, Request},
    http::{header, request::Parts, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use axum_typed_multipart::{TryFromMultipartWithState, TypedMultipart};
use serde::{de::DeserializeOwned, Serialize};
use utoipa::{
    openapi::{
        extensions::ExtensionsBuilder,
        response::Response as ResponseDoc,
        schema::{ArrayBuilder, KnownFormat, Type},
        ContentBuilder, ObjectBuilder, Ref, RefOr, ResponseBuilder, Schema, SchemaFormat,
    },
    IntoResponses, ToSchema,
};

use self::{error::AppError, models::ErrorResponse};

pub const MAX_UPLOAD_MB: usize = 50;
pub const MAX_UPLOAD_BYTES: usize = MAX_UPLOAD_MB * 1024 * 1024;

pub const SCHEMAS_EXTENSION: &str = "x-schemas";

type ResponseDocs = BTreeMap<String, RefOr<ResponseDoc>>;

pub trait Model: ToSchema {}

macro_rules! models {
    ($($model:ident),+ $(,)?) => { $(impl Model for models::$model {})+ };
}

models!(
    AuthResponse,
    BoardColumn,
    Commit,
    ConnectedApp,
    DocFolder,
    Document,
    DocumentAttachment,
    Feature,
    GithubStatus,
    OAuthConsent,
    OAuthRedirect,
    OkResponse,
    Project,
    ProjectBoard,
    ProjectMemberView,
    ProjectRepo,
    RoadmapItem,
    RegisterResponse,
    SprintAutomation,
    SprintDetail,
    SprintObjective,
    DiscordChannelOption,
    DiscordDestination,
    DiscordGuild,
    DiscordStatus,
    DiscordTargetUpdate,
    DiscordTargetView,
    ProjectIntegrations,
    StalledTaskAlerts,
    StartOAuthResponse,
    SyncCommitsResponse,
    Task,
    TaskCommitCount,
    TaskMockup,
    User,
);

pub struct Json<T>(pub T);

impl<T, S> FromRequest<S> for Json<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let axum::Json(body) = axum::Json::from_request(request, state)
            .await
            .map_err(|rejection| AppError::BadRequest(rejection.body_text()))?;
        Ok(Self(body))
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

pub struct Query<T>(pub T);

impl<T, S> FromRequestParts<S> for Query<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let axum::extract::Query(query) = axum::extract::Query::from_request_parts(parts, state)
            .await
            .map_err(|rejection| AppError::BadRequest(rejection.body_text()))?;
        Ok(Self(query))
    }
}

pub struct Form<T>(pub T);

impl<T, S> FromRequest<S> for Form<T>
where
    T: TryFromMultipartWithState<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let TypedMultipart(form) = TypedMultipart::from_request(request, state).await.map_err(
            |rejection| match rejection.get_status() {
                StatusCode::PAYLOAD_TOO_LARGE => {
                    AppError::PayloadTooLarge(format!("File is too large (max {MAX_UPLOAD_MB} MB)"))
                }
                _ => AppError::BadRequest(rejection.to_string()),
            },
        )?;
        Ok(Self(form))
    }
}

pub struct Binary {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub disposition: Option<String>,
}

impl IntoResponse for Binary {
    fn into_response(self) -> Response {
        let mut response = self.bytes.into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(&self.content_type)
                .unwrap_or(HeaderValue::from_static("application/octet-stream")),
        );
        if let Some(disposition) = self
            .disposition
            .and_then(|value| HeaderValue::from_bytes(value.as_bytes()).ok())
        {
            headers.insert(header::CONTENT_DISPOSITION, disposition);
        }
        response
    }
}

pub struct Redirect(pub String);

impl IntoResponse for Redirect {
    fn into_response(self) -> Response {
        axum::response::Redirect::temporary(&self.0).into_response()
    }
}

fn model_schemas<T: ToSchema>() -> Vec<(String, RefOr<Schema>)> {
    let mut schemas = vec![(T::name().into_owned(), T::schema())];
    T::schemas(&mut schemas);
    schemas
}

fn json_response<T: ToSchema>(
    status: &str,
    description: &str,
    schema: impl Into<RefOr<Schema>>,
) -> ResponseDocs {
    let response = ResponseBuilder::new()
        .description(description)
        .content(
            "application/json",
            ContentBuilder::new().schema(Some(schema)).build(),
        )
        .extensions(Some(
            ExtensionsBuilder::new()
                .add(SCHEMAS_EXTENSION, serde_json::json!(model_schemas::<T>()))
                .build(),
        ))
        .build();
    BTreeMap::from([(status.into(), response.into())])
}

impl<T: Model> IntoResponses for Json<T> {
    fn responses() -> ResponseDocs {
        json_response::<T>("200", "", Ref::from_schema_name(T::name()))
    }
}

impl<T: Model> IntoResponses for Json<Vec<T>> {
    fn responses() -> ResponseDocs {
        let items = ArrayBuilder::new().items(Ref::from_schema_name(T::name()));
        json_response::<T>("200", "", items)
    }
}

impl IntoResponses for Binary {
    fn responses() -> ResponseDocs {
        let schema = ObjectBuilder::new()
            .schema_type(Type::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary)));
        let response = ResponseBuilder::new()
            .content(
                "application/octet-stream",
                ContentBuilder::new().schema(Some(schema)).build(),
            )
            .build();
        BTreeMap::from([("200".into(), response.into())])
    }
}

impl IntoResponses for Redirect {
    fn responses() -> ResponseDocs {
        BTreeMap::from([("307".into(), ResponseBuilder::new().build().into())])
    }
}

/// An [`AppError`] on its way out as an HTTP response. `?` converts any error that
/// converts into `AppError`, so handlers return [`ApiResult`] and propagate service errors.
#[derive(Debug)]
pub struct ApiError(pub AppError);

pub type ApiResult<T> = Result<T, ApiError>;

impl std::fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl<E: Into<AppError>> From<E> for ApiError {
    fn from(error: E) -> Self {
        Self(error.into())
    }
}

impl IntoResponses for ApiError {
    fn responses() -> ResponseDocs {
        json_response::<ErrorResponse>("default", "Error", Ref::from_schema_name("ErrorResponse"))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self.0 {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized".into()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "forbidden".into()),
            AppError::NotFound => (StatusCode::NOT_FOUND, "not found".into()),
            AppError::PayloadTooLarge(m) => (StatusCode::PAYLOAD_TOO_LARGE, m),
            AppError::Db(e) => {
                tracing::error!("db error: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
            }
            AppError::Anyhow(e) => {
                tracing::error!("error: {e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
            }
            AppError::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
        };
        (status, axum::Json(ErrorResponse { error: msg })).into_response()
    }
}
