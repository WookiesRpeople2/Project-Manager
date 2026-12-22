use crate::http::ApiResult;
use axum::extract::State;
use chrono::Utc;
use sea_orm::{
    sea_query::{Expr, ExprTrait},
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set, SqlErr,
};

use crate::email::{magic_links, verification};
use crate::http::{
    entities::users,
    error::AppError,
    models::{
        AuthResponse, ChangePasswordRequest, ConsumeMagicLinkRequest, DeleteAccountRequest,
        LoginRequest, MagicLinkRequest, OkResponse, RegisterRequest, RegisterResponse,
        ResendVerificationRequest, User, VerifyEmailRequest,
    },
    platform::tokens::{hash_token, new_verify_token},
    services::accounts,
};
use crate::{
    http::auth::{create_token, hash_password, verify_password, AuthUser},
    http::state::AppState,
    http::Json,
};

const MIN_PASSWORD_LENGTH: usize = 6;

#[utoipa::path(
    post,
    path = "/api/auth/register",
    tag = "auth",
    security(()),
)]
pub async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterRequest>,
) -> ApiResult<Json<RegisterResponse>> {
    if body.email.trim().is_empty()
        || matches!(&body.password, Some(password) if password.len() < MIN_PASSWORD_LENGTH)
    {
        return Err(AppError::BadRequest(
            "email required and password must be at least 6 characters".into(),
        )
        .into());
    }
    if body.password.is_none() && state.email.is_none() {
        return Err(email_not_configured().into());
    }

    let email = body.email.trim().to_lowercase();
    let name = body.name.trim().to_string();
    let hash = body.password.as_deref().map(hash_password).transpose()?;
    let (raw_token, token_hash, expires_at) = new_verify_token();
    let email_configured = state.email.is_some();

    let now = Utc::now();
    let user = users::ActiveModel {
        email: Set(email.clone()),
        password_hash: Set(hash),
        name: Set(name),
        email_verified_at: Set((!email_configured).then_some(now)),
        email_verify_token_hash: Set(email_configured.then_some(token_hash)),
        email_verify_expires_at: Set(email_configured.then_some(expires_at)),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .map_err(|error| match error.sql_err() {
        Some(SqlErr::UniqueConstraintViolation(_)) => {
            AppError::BadRequest("email already registered".into())
        }
        _ => error.into(),
    })?;
    let user = User::from(user);

    if let (Some(client), None) = (&state.email, &body.password) {
        if let Some(message) =
            magic_links::issue(&state.db, &state.frontend_origin, &user.email).await?
        {
            client.send(&message).await?;
        }
        return Ok(Json(RegisterResponse {
            email: user.email,
            session: None,
        }));
    }

    if let Some(client) = &state.email {
        verification::send(
            client,
            &state.frontend_origin,
            &user.email,
            &user.name,
            &raw_token,
        )
        .await?;
        return Ok(Json(RegisterResponse {
            email: user.email,
            session: None,
        }));
    }

    tracing::warn!("RESEND_API_KEY unset; registered {email} without verification email");
    let token = create_token(user.id, &state.jwt_secret)?;
    Ok(Json(RegisterResponse {
        email: user.email.clone(),
        session: Some(AuthResponse { token, user }),
    }))
}

#[utoipa::path(
    post,
    path = "/api/auth/login",
    tag = "auth",
    security(()),
)]
pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let row = users::Entity::find()
        .filter(users::Column::Email.eq(body.email.trim().to_lowercase()))
        .one(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)?;

    let Some(hash) = row.password_hash.as_deref() else {
        return Err(AppError::Unauthorized.into());
    };
    if !verify_password(&body.password, hash)? {
        return Err(AppError::Unauthorized.into());
    }
    if row.email_verified_at.is_none() {
        return Err(AppError::BadRequest("verify your email before signing in".into()).into());
    }

    let user = User::from(row);
    let token = create_token(user.id, &state.jwt_secret)?;
    Ok(Json(AuthResponse { token, user }))
}

#[utoipa::path(
    post,
    path = "/api/auth/verify-email",
    tag = "auth",
    security(()),
)]
pub async fn verify_email(
    State(state): State<AppState>,
    Json(body): Json<VerifyEmailRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let token = body.token.trim();
    if token.is_empty() {
        return Err(AppError::BadRequest("verification token required".into()).into());
    }
    let token_hash = hash_token(token);
    let verified = users::Entity::update_many()
        .col_expr(users::Column::EmailVerifiedAt, Expr::current_timestamp())
        .col_expr(
            users::Column::EmailVerifyTokenHash,
            Expr::value(None::<String>),
        )
        .col_expr(
            users::Column::EmailVerifyExpiresAt,
            Expr::value(None::<chrono::DateTime<Utc>>),
        )
        .filter(users::Column::EmailVerifyTokenHash.eq(&token_hash))
        .filter(users::Column::EmailVerifyExpiresAt.is_not_null())
        .filter(Expr::col(users::Column::EmailVerifyExpiresAt).gt(Expr::current_timestamp()))
        .filter(users::Column::EmailVerifiedAt.is_null())
        .exec_with_returning(&state.db)
        .await?;
    let user =
        verified.into_iter().next().map(User::from).ok_or_else(|| {
            AppError::BadRequest("verification link is invalid or expired".into())
        })?;
    let token = create_token(user.id, &state.jwt_secret)?;
    Ok(Json(AuthResponse { token, user }))
}

#[utoipa::path(
    post,
    path = "/api/auth/resend-verification",
    tag = "auth",
    security(()),
)]
pub async fn resend_verification(
    State(state): State<AppState>,
    Json(body): Json<ResendVerificationRequest>,
) -> ApiResult<Json<OkResponse>> {
    let email = body.email.trim().to_lowercase();
    let Some(client) = &state.email else {
        return Err(email_not_configured().into());
    };

    let row = users::Entity::find()
        .filter(users::Column::Email.eq(&email))
        .one(&state.db)
        .await?;

    if let Some(row) = row.filter(|row| row.email_verified_at.is_none()) {
        let (raw_token, token_hash, expires_at) = new_verify_token();
        let (name, to) = (row.name.clone(), row.email.clone());
        let mut user = row.into_active_model();
        user.email_verify_token_hash = Set(Some(token_hash));
        user.email_verify_expires_at = Set(Some(expires_at));
        user.update(&state.db).await?;
        verification::send(client, &state.frontend_origin, &to, &name, &raw_token).await?;
    }

    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(
    post,
    path = "/api/auth/magic-link",
    tag = "auth",
    security(()),
)]
pub async fn request_magic_link(
    State(state): State<AppState>,
    Json(body): Json<MagicLinkRequest>,
) -> ApiResult<Json<OkResponse>> {
    let Some(client) = &state.email else {
        return Err(email_not_configured().into());
    };
    if let Some(message) =
        magic_links::issue(&state.db, &state.frontend_origin, &body.email).await?
    {
        magic_links::deliver_later(client.clone(), message);
    }
    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(
    post,
    path = "/api/auth/magic-link/consume",
    tag = "auth",
    security(()),
)]
pub async fn consume_magic_link(
    State(state): State<AppState>,
    Json(body): Json<ConsumeMagicLinkRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let user = magic_links::consume(&state.db, &body.token).await?;
    let token = create_token(user.id, &state.jwt_secret)?;
    Ok(Json(AuthResponse { token, user }))
}

fn email_not_configured() -> AppError {
    AppError::BadRequest("email delivery is not configured".into())
}

#[utoipa::path(get, path = "/api/auth/me", tag = "auth")]
pub async fn current_user(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<User>> {
    let user = users::Entity::find_by_id(user.id)
        .one(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)?;
    Ok(Json(user.into()))
}

#[utoipa::path(delete, path = "/api/auth/me", tag = "auth")]
pub async fn delete_current_user(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DeleteAccountRequest>,
) -> ApiResult<Json<OkResponse>> {
    for project_id in accounts::delete_account(&state.db, user.id, &body.email).await? {
        if let Err(error) = state.store.delete_project(project_id).await {
            tracing::error!("files of deleted project {project_id} remain: {error}");
        }
    }
    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(put, path = "/api/auth/password", tag = "auth")]
pub async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ChangePasswordRequest>,
) -> ApiResult<Json<User>> {
    if body.new_password.len() < MIN_PASSWORD_LENGTH {
        return Err(AppError::BadRequest("password must be at least 6 characters".into()).into());
    }
    let row = users::Entity::find_by_id(user.id)
        .one(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if let Some(hash) = row.password_hash.as_deref() {
        let current = body.current_password.unwrap_or_default();
        if !verify_password(&current, hash)? {
            return Err(AppError::BadRequest("current password is incorrect".into()).into());
        }
    }
    let mut row = row.into_active_model();
    row.password_hash = Set(Some(hash_password(&body.new_password)?));
    Ok(Json(row.update(&state.db).await?.into()))
}
