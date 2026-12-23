use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;

use crate::error::AppError;
use crate::jwt::{sign_token, JwtClaims};
use crate::middleware::AppState;
use crate::models::{parse_json_bytes, val_non_empty_str, UserPublic};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/login", post(login))
        .route("/register", post(register))
}

async fn login(
    State(state): State<Arc<AppState>>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let payload = parse_json_bytes(&body);
    let username = val_non_empty_str(payload.get("username"));
    let password = val_non_empty_str(payload.get("password"));

    let (Some(username), Some(password)) = (username, password) else {
        return Err(AppError::BadRequest(
            "Username dan password wajib diisi".into(),
        ));
    };

    let Some(user) = state.store.find_user_by_login(&username).await? else {
        return Err(AppError::Unauthorized(
            "Username atau password tidak cocok".into(),
        ));
    };

    if user.password != password {
        return Err(AppError::Unauthorized(
            "Username atau password tidak cocok".into(),
        ));
    }

    let now = Utc::now().timestamp();
    let display_name = user.name.clone().unwrap_or_else(|| user.username.clone());
    let claims = JwtClaims {
        id: user.id,
        username: user.username.clone(),
        email: Some(user.email.clone()),
        name: display_name,
        iat: now,
        exp: now + 7 * 24 * 60 * 60,
    };
    let token = sign_token(&claims, &state.jwt_secret)?;

    Ok((
        StatusCode::OK,
        Json(json!({
            "success": true,
            "user": UserPublic::from(&user),
            "token": token
        })),
    ))
}

async fn register(
    State(state): State<Arc<AppState>>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let payload = parse_json_bytes(&body);
    let username = val_non_empty_str(payload.get("username"));
    let email = val_non_empty_str(payload.get("email"));
    let password = val_non_empty_str(payload.get("password"));
    let name = val_non_empty_str(payload.get("name"));

    let (Some(username), Some(email), Some(password)) = (username, email, password) else {
        return Err(AppError::BadRequest(
            "Username, email, dan password wajib diisi".into(),
        ));
    };

    let clean_username = username.trim().to_string();
    let clean_email = email.trim().to_string();

    if let Some(existing) = state
        .store
        .find_user_conflict(&clean_username, &clean_email)
        .await?
    {
        let msg = if existing.username == clean_username {
            "Username sudah digunakan"
        } else {
            "Email sudah terdaftar"
        };
        return Err(AppError::Conflict(msg.into()));
    }

    let display_name = name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| clean_username.clone());

    let created = state
        .store
        .create_user(&clean_username, &clean_email, &password, &display_name)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "success": true,
            "message": "User registered successfully",
            "user": UserPublic::from(&created)
        })),
    ))
}
