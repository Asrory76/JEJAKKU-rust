use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;

use crate::error::AppError;
use crate::middleware::{AppState, AuthUser};
use crate::models::{
    parse_json_bytes, val_bool, val_f64, val_i32, val_i64, val_non_empty_str,
    val_present_not_null, BufferedPoint, PositionResponse, TelemetryUpdate,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", post(update_position))
        .route("/{vehicle_id}/history", get(get_position_history))
        .route("/{vehicle_id}", get(get_latest_position))
}

fn parse_vehicle_id(raw: &str) -> Result<i64, AppError> {
    raw.parse::<i64>()
        .map_err(|_| AppError::NotFound(format!("Kendaraan dengan ID {raw} tidak ditemukan")))
}

async fn update_position(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let payload = parse_json_bytes(&body);

    let Some(vehicle_id) = val_i64(payload.get("vehicleId")).filter(|id| *id != 0) else {
        return Err(AppError::BadRequest("vehicleId wajib diisi".into()));
    };

    let pos_timestamp = val_non_empty_str(payload.get("timestamp"))
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    let num_speed = val_f64(payload.get("speedKmh"))
        .or_else(|| val_f64(payload.get("speed")))
        .unwrap_or(0.0);
    let num_max_speed = val_f64(payload.get("maxSpeedKmh")).unwrap_or(0.0);
    let num_avg_speed = val_f64(payload.get("avgSpeedKmh")).unwrap_or(0.0);
    let num_trip_m = val_f64(payload.get("tripDistanceM")).unwrap_or(0.0);
    let num_odo_km = val_f64(payload.get("odometerKm")).unwrap_or(0.0);
    let num_oil_km = val_f64(payload.get("oilKm")).unwrap_or(0.0);
    let num_oil_limit = val_f64(payload.get("oilLimitKm"))
        .filter(|x| *x != 0.0)
        .unwrap_or(2000.0);
    let num_sats = val_i32(payload.get("satellites")).unwrap_or(0);
    let num_hdop = val_f64(payload.get("hdop")).unwrap_or(0.0);
    let num_course = val_f64(payload.get("courseDeg")).unwrap_or(0.0);
    let num_alt = val_f64(payload.get("altitudeM")).unwrap_or(0.0);

    let lat_val = payload.get("lat");
    let lng_val = payload.get("lng");
    let parsed_lat = val_f64(lat_val);
    let parsed_lng = val_f64(lng_val);
    let has_valid_coord = match (parsed_lat, parsed_lng) {
        (Some(la), Some(ln)) => la != 0.0 || ln != 0.0,
        _ => false,
    };

    let is_fix = if val_present_not_null(payload.get("fix")) {
        val_bool(payload.get("fix")) && has_valid_coord
    } else {
        has_valid_coord
    };

    let is_moving = if val_present_not_null(payload.get("moving")) {
        val_bool(payload.get("moving"))
    } else {
        num_speed >= 1.5
    };

    let is_oil_alert = if val_present_not_null(payload.get("oilAlert")) {
        val_bool(payload.get("oilAlert"))
    } else {
        num_oil_km >= num_oil_limit
    };

    let num_speed_limit = val_f64(payload.get("speedLimitKmh"))
        .filter(|x| *x != 0.0)
        .unwrap_or(110.0);

    let is_overspeed = if val_present_not_null(payload.get("overspeed")) {
        val_bool(payload.get("overspeed"))
    } else {
        is_fix && num_speed >= num_speed_limit
    };

    let pos_address = val_non_empty_str(payload.get("address")).unwrap_or_else(|| {
        format!("Kecepatan: {num_speed:.1} km/jam | Odo: {num_odo_km:.2} km | Sat: {num_sats}")
    });

    let buffered_points: Vec<BufferedPoint> = payload
        .get("bufferedPoints")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|pt| {
                    let la = val_f64(pt.get("lat"))?;
                    let ln = val_f64(pt.get("lng"))?;
                    Some(BufferedPoint {
                        lat: la,
                        lng: ln,
                        speed_kmh: val_f64(pt.get("speedKmh")).unwrap_or(0.0),
                        odometer_km: val_f64(pt.get("odometerKm")).unwrap_or(0.0),
                        oil_km: val_f64(pt.get("oilKm")).unwrap_or(0.0),
                        satellites: val_i32(pt.get("satellites")).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let shake_alert = val_bool(payload.get("shakeAlert"))
        || val_bool(payload.get("vibrationAlert"))
        || val_bool(payload.get("guncangan"));

    let update = TelemetryUpdate {
        lat: if has_valid_coord {
            parsed_lat.unwrap_or(0.0)
        } else {
            0.0
        },
        lng: if has_valid_coord {
            parsed_lng.unwrap_or(0.0)
        } else {
            0.0
        },
        address: pos_address,
        timestamp: pos_timestamp,
        speed_kmh: num_speed,
        max_speed_kmh: num_max_speed,
        avg_speed_kmh: num_avg_speed,
        trip_distance_m: num_trip_m,
        odometer_km: num_odo_km,
        oil_km: num_oil_km,
        oil_limit_km: num_oil_limit,
        satellites: num_sats,
        hdop: num_hdop,
        course_deg: num_course,
        altitude_m: num_alt,
        has_valid_coord,
        is_fix,
        is_moving,
        is_oil_alert,
        is_overspeed,
        speed_limit_kmh: num_speed_limit,
        parking_mode: val_bool(payload.get("parkingMode")),
        park_lat: val_f64(payload.get("parkLat")).unwrap_or(0.0),
        park_lng: val_f64(payload.get("parkLng")).unwrap_or(0.0),
        parking_dist_m: val_f64(payload.get("parkingDistM")).unwrap_or(0.0),
        theft_alert: val_bool(payload.get("theftAlert")),
        mpu_ok: val_bool(payload.get("mpuOk")),
        crash_alert: val_bool(payload.get("crashAlert")),
        shake_alert,
        impact_g: val_f64(payload.get("impactG")).unwrap_or(0.0),
        tilt_deg: val_f64(payload.get("tiltDeg")).unwrap_or(0.0),
        is_buzzer_on: val_bool(payload.get("buzzerOn")),
        is_buzzer_silenced: val_bool(payload.get("buzzerSilenced")),
        buffered_points,
    };

    let Some(result) = state
        .store
        .update_telemetry_and_pop_commands(vehicle_id, update)
        .await?
    else {
        return Err(AppError::NotFound(format!(
            "Kendaraan dengan ID {vehicle_id} tidak ditemukan"
        )));
    };

    let msg = if is_fix {
        "Position & telemetry updated"
    } else {
        "Telemetry updated (waiting GPS fix)"
    };

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "success": true,
            "message": msg,
            "position": result.position,
            "commands": result.commands
        })),
    ))
}

async fn get_latest_position(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let vehicle_id = parse_vehicle_id(&id_raw)?;
    let Some(vehicle) = state.store.get_vehicle(vehicle_id).await? else {
        return Err(AppError::NotFound(format!(
            "Kendaraan dengan ID {vehicle_id} tidak ditemukan"
        )));
    };

    let position = state
        .store
        .get_latest_position(vehicle_id)
        .await?
        .map(|p| PositionResponse::from(&p));

    Ok((
        StatusCode::OK,
        Json(json!({
            "success": true,
            "position": position,
            "telemetry": state.store.format_telemetry(&vehicle)
        })),
    ))
}

async fn get_position_history(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<impl IntoResponse, AppError> {
    let vehicle_id = parse_vehicle_id(&id_raw)?;
    let limit = query
        .get("limit")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(200);

    let Some(vehicle) = state.store.get_vehicle(vehicle_id).await? else {
        return Err(AppError::NotFound(format!(
            "Kendaraan dengan ID {vehicle_id} tidak ditemukan"
        )));
    };

    let history = state.store.get_position_history(vehicle_id, limit).await?;
    let mut formatted_history: Vec<PositionResponse> =
        history.iter().map(PositionResponse::from).collect();

    if formatted_history.is_empty() {
        if let Some(latest_pos) = state.store.get_latest_position(vehicle_id).await? {
            formatted_history.push(PositionResponse::from(&latest_pos));
        }
    }

    let last_position = formatted_history.last().cloned();
    let count = formatted_history.len();

    Ok((
        StatusCode::OK,
        Json(json!({
            "success": true,
            "vehicle": { "id": vehicle.id, "name": vehicle.name },
            "telemetry": state.store.format_telemetry(&vehicle),
            "lastPosition": last_position,
            "count": count,
            "history": formatted_history
        })),
    ))
}
