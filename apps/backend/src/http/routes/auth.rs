use crate::http::ApiResult;
use axum::extract::State;
use sqlx::Row;

use crate::{
    http::auth::{create_token, hash_password, verify_password, AuthUser},
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    models::{
        AuthResponse, LoginRequest, OkResponse, RegisterRequest, RegisterResponse,
        ResendVerificationRequest, User, VerifyEmailRequest,
    },
    services::notifications::{hash_token, new_verify_token, send_verification_email},
};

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
    if body.email.trim().is_empty() || body.password.len() < 6 {
        return Err(AppError::BadRequest(
            "email required and password must be at least 6 characters".into(),
        )
        .into());
    }

    let email = body.email.trim().to_lowercase();
    let name = body.name.trim().to_string();
    let hash = hash_password(&body.password)?;
    let (raw_token, token_hash, expires_at) = new_verify_token();
    let email_configured = state.email.is_some();

    let row = sqlx::query(
        "INSERT INTO users (
            email, password_hash, name, email_verified_at,
            email_verify_token_hash, email_verify_expires_at
         ) VALUES (
            $1, $2, $3,
            CASE WHEN $4 THEN NULL ELSE NOW() END,
            CASE WHEN $4 THEN $5 ELSE NULL END,
            CASE WHEN $4 THEN $6 ELSE NULL END
         )
         RETURNING id, email, name, created_at",
    )
    .bind(&email)
    .bind(&hash)
    .bind(&name)
    .bind(email_configured)
    .bind(&token_hash)
    .bind(expires_at)
    .fetch_one(&state.db)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.constraint().is_some() => {
            AppError::BadRequest("email already registered".into())
        }
        other => other.into(),
    })?;

    let user = User {
        id: row.get("id"),
        email: row.get("email"),
        name: row.get("name"),
        created_at: row.get("created_at"),
    };

    if let Some(client) = &state.email {
        send_verification_email(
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
    let row = sqlx::query(
        "SELECT id, email, name, password_hash, created_at, email_verified_at
         FROM users WHERE email = $1",
    )
    .bind(body.email.trim().to_lowercase())
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::Unauthorized)?;

    let hash: String = row.get("password_hash");
    if !verify_password(&body.password, &hash)? {
        return Err(AppError::Unauthorized.into());
    }
    let verified_at: Option<chrono::DateTime<chrono::Utc>> = row.get("email_verified_at");
    if verified_at.is_none() {
        return Err(AppError::BadRequest("verify your email before signing in".into()).into());
    }

    let user = User {
        id: row.get("id"),
        email: row.get("email"),
        name: row.get("name"),
        created_at: row.get("created_at"),
    };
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
    let row = sqlx::query(
        "UPDATE users
         SET email_verified_at = NOW(),
             email_verify_token_hash = NULL,
             email_verify_expires_at = NULL
         WHERE email_verify_token_hash = $1
           AND email_verify_expires_at IS NOT NULL
           AND email_verify_expires_at > NOW()
           AND email_verified_at IS NULL
         RETURNING id, email, name, created_at",
    )
    .bind(&token_hash)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::BadRequest("verification link is invalid or expired".into()))?;

    let user = User {
        id: row.get("id"),
        email: row.get("email"),
        name: row.get("name"),
        created_at: row.get("created_at"),
    };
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
        return Err(AppError::BadRequest("email delivery is not configured".into()).into());
    };

    let row = sqlx::query("SELECT id, email, name, email_verified_at FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&state.db)
        .await?;

    // Always succeed to avoid email enumeration.
    if let Some(row) = row {
        let verified_at: Option<chrono::DateTime<chrono::Utc>> = row.get("email_verified_at");
        if verified_at.is_none() {
            let (raw_token, token_hash, expires_at) = new_verify_token();
            sqlx::query(
                "UPDATE users
                 SET email_verify_token_hash = $2,
                     email_verify_expires_at = $3
                 WHERE id = $1",
            )
            .bind(row.get::<uuid::Uuid, _>("id"))
            .bind(&token_hash)
            .bind(expires_at)
            .execute(&state.db)
            .await?;
            let name: String = row.get("name");
            let to: String = row.get("email");
            send_verification_email(client, &state.frontend_origin, &to, &name, &raw_token).await?;
        }
    }

    Ok(Json(OkResponse { ok: true }))
}

#[utoipa::path(get, path = "/api/auth/me", tag = "auth")]
pub async fn current_user(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<User>> {
    let u =
        sqlx::query_as::<_, User>("SELECT id, email, name, created_at FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::Unauthorized)?;
    Ok(Json(u))
}
