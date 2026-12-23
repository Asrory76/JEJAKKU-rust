pub mod auth;
pub mod positions;
pub mod vehicles;

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, PRAGMA};
use axum::http::{Method, StatusCode};
use axum::middleware as axum_mw;
use axum::response::{IntoResponse, Redirect};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

use crate::middleware::{no_cache_middleware, request_logger_middleware, AppState};

pub fn build_router(state: Arc<AppState>, public_dir: PathBuf) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([CONTENT_TYPE, AUTHORIZATION, CACHE_CONTROL, PRAGMA]);

    let api_router = Router::new()
        .route("/health", get(health_check))
        .nest("/auth", auth::router())
        .nest("/vehicles", vehicles::router())
        .nest("/positions", positions::router())
        .layer(axum_mw::from_fn(no_cache_middleware));

    Router::new()
        .route("/", get(|| async { Redirect::temporary("/demo/") }))
        .nest_service("/demo", ServeDir::new(public_dir))
        .nest("/api", api_router)
        .fallback(not_found_handler)
        .layer(axum_mw::from_fn(request_logger_middleware))
        .layer(cors)
        .with_state(state)
}

async fn health_check(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> impl IntoResponse {
    let uptime = state.started_at.elapsed().as_secs_f64();
    Json(json!({
        "status": "ok",
        "app": "JEJAKKU (DEMO)",
        "storage": state.store.mode(),
        "uptime": uptime,
        "timestamp": Utc::now().to_rfc3339()
    }))
}

async fn not_found_handler(method: Method, uri: axum::http::Uri) -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "success": false,
            "message": format!("Endpoint {} {} tidak ditemukan", method, uri)
        })),
    )
}
