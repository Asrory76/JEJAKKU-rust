use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;

use crate::error::AppError;
use crate::middleware::{AppState, AuthUser};
use crate::models::{
    parse_json_bytes, val_bool, val_f64, val_non_empty_str, val_str, PositionResponse,
    VehicleListLastPosition, VehiclePatch,
};
use crate::store::Store;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(get_vehicles).post(create_vehicle))
        .route("/{id}", get(get_vehicle_by_id).delete(delete_vehicle))
        .route("/{id}/buzzer-off", post(queue_buzzer_off))
        .route("/{id}/buzzer-test", post(queue_buzzer_test))
        .route("/{id}/find-bike", post(queue_find_bike))
        .route("/{id}/parking-mode", post(queue_parking_mode))
        .route("/{id}/speed-limit", post(queue_speed_limit))
        .route("/{id}/reset-oil", post(queue_reset_oil))
        .route("/{id}/reset-odo", post(queue_reset_odo))
        .route("/{id}/reset-trip", post(queue_reset_trip))
        .route("/{id}/simulate-oil", post(queue_simulate_oil))
        .route("/{id}/shake-sensitivity", post(queue_shake_sensitivity))
        .route("/{id}/simulate-shake", post(queue_simulate_shake))
        .route("/{id}/simulate-move", post(queue_simulate_move))
        .route("/{id}/history", delete(clear_history))
}

fn parse_vehicle_id(raw: &str) -> Result<i64, AppError> {
    raw.parse::<i64>()
        .map_err(|_| AppError::NotFound(format!("Kendaraan dengan ID {raw} tidak ditemukan")))
}

async fn get_vehicles(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    let rows = state.store.list_vehicles(user.id).await?;
    let formatted: Vec<_> = rows
        .into_iter()
        .map(|(v, p)| {
            let live_status = Store::compute_live_status(&v);
            let telemetry = state.store.format_telemetry(&v);
            let last_position = p.map(|pos| VehicleListLastPosition {
                lat: pos.lat,
                lng: pos.lng,
                address: pos.address.unwrap_or_default(),
                timestamp: pos.timestamp,
                speed_kmh: v.speed_kmh,
                odometer_km: v.odometer_km,
                oil_km: v.oil_km,
                satellites: v.satellites,
                buzzer_on: v.buzzer_on,
            });
            json!({
                "id": v.id,
                "userId": v.user_id,
                "name": v.name,
                "plate": v.plate,
                "isMotor": v.is_motor,
                "status": live_status,
                "createdAt": v.created_at,
                "telemetry": telemetry,
                "lastPosition": last_position
            })
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(json!({ "success": true, "vehicles": formatted })),
    ))
}

async fn get_vehicle_by_id(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let Some(vehicle) = state.store.get_vehicle(id).await? else {
        return Err(AppError::NotFound(format!(
            "Kendaraan dengan ID {id} tidak ditemukan"
        )));
    };

    let latest_position = state
        .store
        .get_latest_position(id)
        .await?
        .map(|p| PositionResponse::from(&p));

    Ok((
        StatusCode::OK,
        Json(json!({
            "success": true,
            "vehicle": {
                "id": vehicle.id,
                "userId": vehicle.user_id,
                "name": vehicle.name,
                "plate": vehicle.plate,
                "isMotor": vehicle.is_motor,
                "status": Store::compute_live_status(&vehicle),
                "createdAt": vehicle.created_at,
                "telemetry": state.store.format_telemetry(&vehicle),
                "lastPosition": latest_position
            }
        })),
    ))
}

async fn create_vehicle(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let payload = parse_json_bytes(&body);
    let name = val_non_empty_str(payload.get("name"));
    let plate = val_non_empty_str(payload.get("plate"));

    let (Some(name), Some(plate)) = (name, plate) else {
        return Err(AppError::BadRequest(
            "Nama kendaraan dan plat nomor wajib diisi".into(),
        ));
    };

    let clean_plate = plate.trim().to_uppercase();
    if state
        .store
        .find_vehicle_by_plate(&clean_plate)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "Kendaraan dengan plat nomor tersebut sudah terdaftar".into(),
        ));
    }

    let is_motor = payload
        .get("isMotor")
        .map(|v| val_bool(Some(v)))
        .unwrap_or(true);
    let status = val_str(payload.get("status"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "connected".into());

    let created = state
        .store
        .create_vehicle(user.id, name.trim(), &clean_plate, is_motor, &status)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "success": true,
            "message": "Kendaraan berhasil ditambahkan",
            "vehicle": {
                "id": created.id,
                "userId": created.user_id,
                "name": created.name,
                "plate": created.plate,
                "isMotor": created.is_motor,
                "status": created.status
            }
        })),
    ))
}

async fn delete_vehicle(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    if state.store.get_vehicle(id).await?.is_none() {
        return Err(AppError::NotFound(format!(
            "Kendaraan dengan ID {id} tidak ditemukan"
        )));
    }

    state.store.delete_vehicle(id).await?;
    Ok((
        StatusCode::OK,
        Json(json!({
            "success": true,
            "message": "Vehicle deleted successfully"
        })),
    ))
}

// === KONTROL DARI APLIKASI KE ESP32 ===

async fn queue_buzzer_off(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let v = state.store.get_vehicle(id).await?;
    let mut patch = VehiclePatch {
        cmd_buzzer_off: Some(true),
        cmd_buzzer_test: Some(false),
        buzzer_on: Some(false),
        theft_alert: Some(false),
        crash_alert: Some(false),
        buzzer_silenced: Some(true),
        ..Default::default()
    };
    if v.is_some_and(|veh| veh.theft_alert) {
        patch.parking_mode = Some(false);
        patch.parking_dist_m = Some(0.0);
    }
    state.store.clear_shake(id);
    state.store.apply_vehicle_patch(id, patch).await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah MATIKAN BUZZER dikirim ke ESP32"
    })))
}

async fn queue_find_bike(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_find_bike: Some(true),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah CARI MOTOR (3x beep) dikirim ke ESP32"
    })))
}

async fn queue_parking_mode(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let enabled = val_bool(payload.get("enabled"));

    let mut patch = VehiclePatch {
        cmd_parking_mode: Some(Some(if enabled { 1 } else { 0 })),
        parking_mode: Some(enabled),
        theft_alert: Some(false),
        parking_dist_m: Some(0.0),
        ..Default::default()
    };

    if enabled {
        if let Some(latest_pos) = state.store.get_latest_position(id).await? {
            if latest_pos.lat != 0.0 || latest_pos.lng != 0.0 {
                patch.park_lat = Some(latest_pos.lat);
                patch.park_lng = Some(latest_pos.lng);
            }
        }
    }

    state.store.apply_vehicle_patch(id, patch).await?;
    let msg = if enabled {
        "Alarm Anti-Geser (Radius 40m) DIAKTIFKAN pada ESP32"
    } else {
        "Alarm Anti-Geser (Radius 40m) DIMATIKAN pada ESP32"
    };
    Ok(Json(json!({
        "success": true,
        "parkingMode": enabled,
        "message": msg
    })))
}

async fn queue_speed_limit(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let Some(raw) = val_f64(payload.get("limitKmh")) else {
        return Err(AppError::BadRequest(
            "Batas kecepatan harus antara 10 sampai 250 km/jam".into(),
        ));
    };
    if !(10.0..=250.0).contains(&raw) {
        return Err(AppError::BadRequest(
            "Batas kecepatan harus antara 10 sampai 250 km/jam".into(),
        ));
    }

    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_speed_limit_kmh: Some(Some(raw)),
                speed_limit_kmh: Some(raw),
                ..Default::default()
            },
        )
        .await?;

    Ok(Json(json!({
        "success": true,
        "speedLimitKmh": raw,
        "message": format!("Speed Limit diubah ke {raw} km/jam")
    })))
}

async fn queue_buzzer_test(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_buzzer_test: Some(true),
                cmd_buzzer_off: Some(false),
                buzzer_on: Some(true),
                buzzer_silenced: Some(false),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah TES BUZZER dikirim ke ESP32"
    })))
}

async fn queue_reset_oil(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_reset_oil: Some(true),
                oil_km: Some(0.0),
                oil_alert: Some(false),
                buzzer_on: Some(false),
                buzzer_silenced: Some(false),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah RESET SERVIS OLI dikirim ke ESP32"
    })))
}

async fn queue_reset_odo(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_reset_odo: Some(true),
                odometer_km: Some(0.0),
                oil_km: Some(0.0),
                trip_distance_m: Some(0.0),
                oil_alert: Some(false),
                buzzer_on: Some(false),
                buzzer_silenced: Some(false),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah RESET ODOMETER ke 0 km dikirim ke ESP32"
    })))
}

async fn queue_reset_trip(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_reset_trip: Some(true),
                trip_distance_m: Some(0.0),
                max_speed_kmh: Some(0.0),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": "Perintah RESET TRIP dikirim ke ESP32"
    })))
}

async fn queue_simulate_oil(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let km = val_f64(payload.get("km"))
        .filter(|x| *x != 0.0)
        .unwrap_or(2000.0);
    let v = state.store.get_vehicle(id).await?;
    let cur_odo = v.as_ref().map(|x| x.odometer_km).unwrap_or(0.0);
    let limit_km = v
        .as_ref()
        .map(|x| if x.oil_limit_km == 0.0 { 2000.0 } else { x.oil_limit_km })
        .unwrap_or(2000.0);

    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                cmd_set_oil_km: Some(Some(km)),
                oil_km: Some(km),
                odometer_km: Some(if cur_odo < km { km } else { cur_odo }),
                oil_alert: Some(km >= limit_km),
                buzzer_on: Some(km >= limit_km),
                buzzer_silenced: Some(false),
                ..Default::default()
            },
        )
        .await?;
    Ok(Json(json!({
        "success": true,
        "message": format!("Simulasi {km} km dikirim ke ESP32")
    })))
}

async fn queue_shake_sensitivity(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let raw_g = val_f64(payload.get("thresholdG"));
    let raw_tilt = val_f64(payload.get("tiltDeg"));
    let raw_zero_tilt = val_f64(payload.get("zeroTiltDeg"));

    let cfg = state
        .store
        .set_shake_config(id, raw_g, raw_tilt, raw_zero_tilt);
    if raw_g.is_some() || raw_tilt.is_some() || raw_zero_tilt.is_some() {
        state.store.clear_shake(id);
    }

    Ok(Json(json!({
        "success": true,
        "shakeThresholdG": cfg.threshold_g,
        "shakeTiltDeg": cfg.tilt_deg,
        "zeroTiltDeg": cfg.zero_tilt_deg,
        "message": format!(
            "Sensitivitas guncangan diatur ke {:.2} G / {:.0}°",
            cfg.threshold_g, cfg.tilt_deg
        )
    })))
}

async fn queue_simulate_shake(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let impact_g = val_f64(payload.get("impactG"))
        .filter(|x| *x != 0.0)
        .unwrap_or(1.68);
    let tilt_deg = val_f64(payload.get("tiltDeg"))
        .filter(|x| *x != 0.0)
        .unwrap_or(19.5);
    let now_iso = Utc::now().to_rfc3339();

    state
        .store
        .record_shake(id, impact_g, tilt_deg, Some(now_iso.clone()));
    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                mpu_ok: Some(true),
                impact_g: Some(impact_g),
                tilt_deg: Some(tilt_deg),
                last_telemetry_at: Some(now_iso),
                ..Default::default()
            },
        )
        .await?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Simulasi guncangan GPS ({impact_g:.2} G) diaktifkan")
    })))
}

async fn queue_simulate_move(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
    body: Bytes,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    let payload = parse_json_bytes(&body);
    let dist_m = val_f64(payload.get("distanceM"))
        .filter(|x| *x != 0.0)
        .unwrap_or(42.0)
        .max(40.0);
    let now_iso = Utc::now().to_rfc3339();

    state
        .store
        .apply_vehicle_patch(
            id,
            VehiclePatch {
                parking_mode: Some(true),
                parking_dist_m: Some(dist_m),
                theft_alert: Some(true),
                buzzer_on: Some(true),
                buzzer_silenced: Some(false),
                cmd_buzzer_test: Some(true),
                cmd_buzzer_off: Some(false),
                last_telemetry_at: Some(now_iso),
                ..Default::default()
            },
        )
        .await?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Simulasi motor digeser {dist_m:.0} meter & alarm aktif")
    })))
}

async fn clear_history(
    State(state): State<Arc<AppState>>,
    _user: AuthUser,
    Path(id_raw): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let id = parse_vehicle_id(&id_raw)?;
    state.store.clear_history(id).await?;
    Ok(Json(json!({
        "success": true,
        "message": "Riwayat rute kendaraan dibersihkan"
    })))
}
