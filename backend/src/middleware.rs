use std::sync::Arc;
use std::time::Instant;

use axum::extract::{FromRequestParts, Request};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, EXPIRES, PRAGMA};
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use chrono::Utc;

use crate::error::AppError;
use crate::jwt::verify_token;
use crate::store::Store;

pub struct AppState {
    pub store: Arc<Store>,
    pub jwt_secret: String,
    pub started_at: Instant,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: i64,
    #[allow(dead_code)]
    pub username: String,
    #[allow(dead_code)]
    pub email: Option<String>,
    #[allow(dead_code)]
    pub name: String,
}

impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let Some(auth_header) = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
        else {
            // Mode fleksibel untuk development: default user_id 1 jika tidak ada token
            return Ok(Self {
                id: 1,
                username: "aryacahyo".into(),
                email: Some("arya@jejakku.com".into()),
                name: "Arya Cahyo".into(),
            });
        };

        let token = auth_header
            .strip_prefix("Bearer ")
            .unwrap_or(auth_header);
        let claims = verify_token(token, &state.jwt_secret)?;
        Ok(Self {
            id: claims.id,
            username: claims.username,
            email: claims.email,
            name: claims.name,
        })
    }
}

pub async fn no_cache_middleware(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, proxy-revalidate"),
    );
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(EXPIRES, HeaderValue::from_static("0"));
    headers.insert(
        HeaderName::from_static("surrogate-control"),
        HeaderValue::from_static("no-store"),
    );
    res
}

pub async fn request_logger_middleware(req: Request, next: Next) -> Response {
    let start = Instant::now();
    let timestamp = Utc::now().to_rfc3339();
    let method = req.method().clone();
    let uri = req.uri().to_string();

    let res = next.run(req).await;

    let duration_ms = start.elapsed().as_millis();
    let status = res.status().as_u16();
    let color = if status >= 500 {
        "\x1b[31m"
    } else if status >= 400 {
        "\x1b[33m"
    } else if status >= 300 {
        "\x1b[36m"
    } else {
        "\x1b[32m"
    };
    let reset = "\x1b[0m";

    println!("[{timestamp}] {method} {uri} {color}{status}{reset} - {duration_ms}ms");
    res
}
