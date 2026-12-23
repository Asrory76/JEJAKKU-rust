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

async fn send(
    router: &axum::Router,
    req: Request<Body>,
) -> Result<(StatusCode, Value), String> {
    let res = router
        .clone()
        .oneshot(req)
        .await
        .map_err(|e| format!("oneshot error: {e}"))?;
    let status = res.status();
    let bytes = res
        .into_body()
        .collect()
        .await
        .map_err(|e| format!("body collect error: {e}"))?
        .to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok((status, json))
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

async fn run_e2e_checks(router: &axum::Router, username: &str, email: &str, plate: &str) -> Result<(), String> {
    let expect_eq = |actual: StatusCode, expected: StatusCode, ctx: &str, body: &Value| -> Result<(), String> {
        if actual != expected {
            Err(format!("{ctx}: expected {expected}, got {actual} (body: {body})"))
        } else {
            Ok(())
        }
    };

    // 1. Health check reports postgresql
    let (status, body) = send(router, empty_req(Method::GET, "/api/health", None)).await?;
    expect_eq(status, StatusCode::OK, "GET /api/health", &body)?;
    if body["storage"] != "postgresql" {
        return Err(format!("expected storage=postgresql, got {}", body["storage"]));
    }

    // 2. Register, duplicate -> 409, Login -> 200 + JWT
    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/auth/register",
            None,
            json!({
                "username": username,
                "email": email,
                "password": "pg_test_password_123",
                "name": "PG Integration Test"
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::CREATED, "POST /api/auth/register", &body)?;

    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/auth/register",
            None,
            json!({
                "username": username,
                "email": email,
                "password": "pg_test_password_123"
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::CONFLICT, "duplicate POST /api/auth/register", &body)?;

    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/auth/login",
            None,
            json!({
                "username": username,
                "password": "pg_test_password_123"
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "POST /api/auth/login", &body)?;
    let token = body["token"]
        .as_str()
        .ok_or_else(|| "missing JWT token in login response".to_string())?
        .to_string();

    // 3. Vehicle create, list, get by id
    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/vehicles",
            Some(&token),
            json!({
                "name": "PG Test Vario",
                "plate": plate,
                "isMotor": true,
                "status": "connected"
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::CREATED, "POST /api/vehicles", &body)?;
    let vehicle_id = body["vehicle"]["id"]
        .as_i64()
        .ok_or_else(|| format!("missing vehicle id: {body}"))?;

    let (status, body) = send(router, empty_req(Method::GET, "/api/vehicles", Some(&token))).await?;
    expect_eq(status, StatusCode::OK, "GET /api/vehicles", &body)?;
    let found = body["vehicles"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|v| v["id"].as_i64() == Some(vehicle_id)));
    if !found {
        return Err(format!("created vehicle {vehicle_id} not found in GET /api/vehicles: {body}"));
    }

    let (status, body) = send(
        router,
        empty_req(Method::GET, &format!("/api/vehicles/{vehicle_id}"), Some(&token)),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "GET /api/vehicles/{id}", &body)?;

    // 4. IoT controls (exercises SQLx QueryBuilder in apply_vehicle_patch)
    let controls: Vec<(&str, Option<Value>)> = vec![
        ("buzzer-test", None),
        ("parking-mode", Some(json!({ "enabled": true }))),
        ("speed-limit", Some(json!({ "limitKmh": 85 }))),
        ("simulate-oil", Some(json!({ "km": 2000 }))),
        ("simulate-shake", Some(json!({ "impactG": 1.65, "tiltDeg": 20.0 }))),
        ("simulate-move", Some(json!({ "distanceM": 48 }))),
    ];
    for (action, payload) in controls {
        let uri = format!("/api/vehicles/{vehicle_id}/{action}");
        let req = match payload {
            Some(body_json) => json_req(Method::POST, &uri, Some(&token), body_json),
            None => empty_req(Method::POST, &uri, Some(&token)),
        };
        let (status, body) = send(router, req).await?;
        expect_eq(status, StatusCode::OK, &format!("POST {uri}"), &body)?;
    }

    // 5. POST /api/positions with bufferedPoints returns & clears queued commands
    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/positions",
            Some(&token),
            json!({
                "vehicleId": vehicle_id,
                "lat": -7.7812,
                "lng": 110.3665,
                "speedKmh": 30.0,
                "odometerKm": 2001.5,
                "satellites": 8,
                "address": "PG Test Sudirman",
                "bufferedPoints": [
                    { "lat": -7.7820, "lng": 110.3660, "speedKmh": 20.0, "odometerKm": 2001.2, "satellites": 7 }
                ]
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::CREATED, "POST /api/positions #1", &body)?;
    if body["commands"]["buzzerTest"] != true {
        return Err(format!("expected commands.buzzerTest=true, got {}", body["commands"]));
    }
    if body["commands"]["parkingMode"] != true {
        return Err(format!("expected commands.parkingMode=true, got {}", body["commands"]));
    }
    if body["commands"]["setSpeedLimit"] != 85.0 {
        return Err(format!("expected commands.setSpeedLimit=85.0, got {}", body["commands"]));
    }

    let (status, body) = send(
        router,
        json_req(
            Method::POST,
            "/api/positions",
            Some(&token),
            json!({
                "vehicleId": vehicle_id,
                "lat": -7.7810,
                "lng": 110.3667,
                "speedKmh": 0.0
            }),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::CREATED, "POST /api/positions #2", &body)?;
    if body["commands"]["buzzerTest"] != false {
        return Err(format!("expected commands.buzzerTest=false after pop, got {}", body["commands"]));
    }

    // 6. GET latest position & history
    let (status, body) = send(
        router,
        empty_req(Method::GET, &format!("/api/positions/{vehicle_id}"), Some(&token)),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "GET /api/positions/{id}", &body)?;
    if body["position"]["lat"] != -7.7810 {
        return Err(format!("unexpected latest position lat: {}", body["position"]));
    }

    let (status, body) = send(
        router,
        empty_req(
            Method::GET,
            &format!("/api/positions/{vehicle_id}/history"),
            Some(&token),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "GET /api/positions/{id}/history", &body)?;
    if body["count"].as_i64() != Some(3) {
        return Err(format!("expected 3 history positions, got count={}", body["count"]));
    }

    // 7. Clear history, delete vehicle, confirm 404
    let (status, body) = send(
        router,
        empty_req(
            Method::DELETE,
            &format!("/api/vehicles/{vehicle_id}/history"),
            Some(&token),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "DELETE /api/vehicles/{id}/history", &body)?;

    let (status, body) = send(
        router,
        empty_req(
            Method::DELETE,
            &format!("/api/vehicles/{vehicle_id}"),
            Some(&token),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::OK, "DELETE /api/vehicles/{id}", &body)?;

    let (status, body) = send(
        router,
        empty_req(
            Method::GET,
            &format!("/api/vehicles/{vehicle_id}"),
            Some(&token),
        ),
    )
    .await?;
    expect_eq(status, StatusCode::NOT_FOUND, "GET deleted vehicle", &body)?;

    Ok(())
}

#[tokio::test]
async fn postgres_end_to_end_integration() {
    dotenvy::dotenv().ok();

    let url = std::env::var("TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DATABASE_URL").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let Some(database_url) = url else {
        println!(
            "SKIPPED: set DATABASE_URL in backend/.env to run PostgreSQL integration tests"
        );
        return;
    };

    let store = Arc::new(
        Store::from_postgres_url(&database_url)
            .await
            .expect("gagal terhubung ke PostgreSQL"),
    );
    let state = Arc::new(AppState {
        store: store.clone(),
        jwt_secret: "jejakku_pg_test_secret".to_string(),
        started_at: Instant::now(),
    });
    let public_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public");
    let router = build_router(state, public_dir);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let test_username = format!("pgtest_{nanos}");
    let test_email = format!("{test_username}@example.com");
    let short_suffix = &nanos.to_string()[nanos.to_string().len().saturating_sub(8)..];
    let test_plate = format!("PG{short_suffix}");

    let result = run_e2e_checks(&router, &test_username, &test_email, &test_plate).await;

    // Selalu bersihkan akun & seluruh kendaraan/posisi uji (ON DELETE CASCADE)
    let cleanup_res = store.delete_user_by_username(&test_username).await;

    if let Err(err) = result {
        panic!("PostgreSQL integration test gagal: {err} (cleanup: {cleanup_res:?})");
    }
    cleanup_res.expect("gagal membersihkan data uji PostgreSQL");
}
