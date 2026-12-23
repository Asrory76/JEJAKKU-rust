use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use jejakku_backend::store::Store;
use jejakku_backend::{build_router, AppState};
use serde_json::{json, Value};
use tower::ServiceExt;

fn unique_temp_json(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("jejakku_test_{name}_{nanos}.json"))
}

struct TestApp {
    router: axum::Router,
    db_path: PathBuf,
}

impl TestApp {
    fn new(name: &str) -> Self {
        let db_path = unique_temp_json(name);
        let store = Arc::new(Store::from_json_path(db_path.clone()).unwrap());
        let state = Arc::new(AppState {
            store,
            jwt_secret: "jejakku_test_secret".to_string(),
            started_at: Instant::now(),
        });
        let public_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public");
        let router = build_router(state, public_dir);
        Self { router, db_path }
    }

    async fn send(&self, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, json)
    }

    async fn send_raw(&self, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, headers, String::from_utf8_lossy(&bytes).to_string())
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.db_path);
    }
}

fn json_req(method: Method, uri: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    builder.body(Body::from(body.to_string())).unwrap()
}

fn empty_req(method: Method, uri: &str, token: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn health_and_static_demo() {
    let app = TestApp::new("health");

    let (status, headers, body) = app.send(empty_req(Method::GET, "/api/health", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["storage"], "local-json");
    assert!(headers
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("no-store"));

    let (status, headers, _) = app.send_raw(empty_req(Method::GET, "/", None)).await;
    assert!(status.is_redirection());
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/demo/");

    let (status, _, html) = app.send_raw(empty_req(Method::GET, "/demo/", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.to_lowercase().contains("jejakku"));
}

#[tokio::test]
async fn auth_login_and_register() {
    let app = TestApp::new("auth");

    // Missing fields -> 400
    let (status, _, body) = app
        .send(json_req(Method::POST, "/api/auth/login", None, json!({})))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["success"], false);

    // Wrong password -> 401
    let (status, _, _) = app
        .send(json_req(
            Method::POST,
            "/api/auth/login",
            None,
            json!({ "username": "aryacahyo", "password": "wrong" }),
        ))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Valid login -> 200 + token
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/auth/login",
            None,
            json!({ "username": "aryacahyo", "password": "password123" }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
    assert_eq!(body["user"]["username"], "aryacahyo");
    let token = body["token"].as_str().unwrap();
    assert_eq!(token.split('.').count(), 3);

    // Register new user -> 201
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/auth/register",
            None,
            json!({
                "username": "budi123",
                "email": "budi@example.com",
                "password": "secret",
                "name": "Budi Santoso"
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["user"]["name"], "Budi Santoso");

    // Duplicate register -> 409
    let (status, _, _) = app
        .send(json_req(
            Method::POST,
            "/api/auth/register",
            None,
            json!({
                "username": "budi123",
                "email": "other@example.com",
                "password": "secret"
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn vehicles_crud_positions_and_auth_middleware() {
    let app = TestApp::new("vehicles");

    // Invalid token -> 401
    let (status, _, _) = app
        .send(empty_req(Method::GET, "/api/vehicles", Some("bad.jwt.token")))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // No token -> dev fallback user_id 1 -> 200
    let (status, _, body) = app.send(empty_req(Method::GET, "/api/vehicles", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vehicles"].as_array().unwrap().len(), 2);

    // Login for token
    let (_, _, login_body) = app
        .send(json_req(
            Method::POST,
            "/api/auth/login",
            None,
            json!({ "username": "aryacahyo", "password": "password123" }),
        ))
        .await;
    let token = login_body["token"].as_str().unwrap().to_string();

    // Create vehicle -> 201
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles",
            Some(&token),
            json!({
                "name": "Yamaha Aerox 155",
                "plate": "ab 7777 kl",
                "isMotor": true,
                "status": "connected"
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["vehicle"]["plate"], "AB 7777 KL");
    let new_id = body["vehicle"]["id"].as_i64().unwrap();

    // Duplicate plate -> 409
    let (status, _, _) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles",
            Some(&token),
            json!({ "name": "Other Bike", "plate": "AB 7777 KL" }),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Get by id -> 200
    let (status, _, body) = app
        .send(empty_req(
            Method::GET,
            &format!("/api/vehicles/{new_id}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vehicle"]["id"], new_id);

    // Queue buzzer-test before ESP32 posts position
    let (status, _, _) = app
        .send(empty_req(
            Method::POST,
            &format!("/api/vehicles/{new_id}/buzzer-test"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    // POST /api/positions with bufferedPoints -> returns and pops command
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/positions",
            Some(&token),
            json!({
                "vehicleId": new_id,
                "lat": -7.7812,
                "lng": 110.3665,
                "speedKmh": 32.5,
                "odometerKm": 12.4,
                "satellites": 8,
                "address": "Jl. Jend. Sudirman, Yogyakarta",
                "bufferedPoints": [
                    { "lat": -7.7820, "lng": 110.3660, "speedKmh": 25.0, "odometerKm": 12.1, "satellites": 7 }
                ]
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["commands"]["buzzerTest"], true);
    assert_eq!(body["position"]["lat"], -7.7812);

    // Second POST /api/positions confirms command was cleared
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/positions",
            Some(&token),
            json!({
                "vehicleId": new_id,
                "lat": -7.7810,
                "lng": 110.3667,
                "speedKmh": 0.0
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["commands"]["buzzerTest"], false);

    // GET latest position
    let (status, _, body) = app
        .send(empty_req(
            Method::GET,
            &format!("/api/positions/{new_id}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["position"]["lat"], -7.7810);
    assert_eq!(body["telemetry"]["isOnline"], true);

    // GET history
    let (status, _, body) = app
        .send(empty_req(
            Method::GET,
            &format!("/api/positions/{new_id}/history"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["count"], 3);

    // Delete vehicle -> 200, then GET -> 404
    let (status, _, _) = app
        .send(empty_req(
            Method::DELETE,
            &format!("/api/vehicles/{new_id}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = app
        .send(empty_req(
            Method::GET,
            &format!("/api/vehicles/{new_id}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn iot_control_endpoints_and_404() {
    let app = TestApp::new("controls");

    // Empty body buzzer-off
    let (status, _, body) = app
        .send(empty_req(Method::POST, "/api/vehicles/1/buzzer-off", None))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);

    for action in ["buzzer-test", "find-bike", "reset-oil", "reset-odo", "reset-trip"] {
        let (status, _, body) = app
            .send(empty_req(
                Method::POST,
                &format!("/api/vehicles/1/{action}"),
                None,
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "action {action} failed");
        assert_eq!(body["success"], true);
    }

    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/parking-mode",
            None,
            json!({ "enabled": true }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["parkingMode"], true);

    // Speed limit invalid -> 400
    let (status, _, _) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/speed-limit",
            None,
            json!({ "limitKmh": 5 }),
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Speed limit valid -> 200
    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/speed-limit",
            None,
            json!({ "limitKmh": 80 }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["speedLimitKmh"], 80.0);

    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/simulate-oil",
            None,
            json!({ "km": 2000 }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);

    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/shake-sensitivity",
            None,
            json!({ "thresholdG": 1.4, "tiltDeg": 20.0, "zeroTiltDeg": 2.0 }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["shakeThresholdG"], 1.4);

    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/simulate-shake",
            None,
            json!({ "impactG": 1.7, "tiltDeg": 21.0 }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);

    let (status, _, body) = app
        .send(json_req(
            Method::POST,
            "/api/vehicles/1/simulate-move",
            None,
            json!({ "distanceM": 45 }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);

    // Verify telemetry reflects shake/move/theft
    let (_, _, vbody) = app.send(empty_req(Method::GET, "/api/vehicles/1", None)).await;
    assert_eq!(vbody["vehicle"]["telemetry"]["theftAlert"], true);
    assert_eq!(vbody["vehicle"]["telemetry"]["parkingDistM"], 45.0);

    // Clear history
    let (status, _, body) = app
        .send(empty_req(Method::DELETE, "/api/vehicles/1/history", None))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);

    // Unknown route -> 404 JSON
    let (status, _, body) = app
        .send(empty_req(Method::GET, "/api/invalid-endpoint", None))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["success"], false);
    assert!(body["message"]
        .as_str()
        .unwrap()
        .contains("/api/invalid-endpoint"));
}
