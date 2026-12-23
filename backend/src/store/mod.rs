pub mod local_json;
pub mod postgres;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};

use crate::error::AppError;
use crate::models::{
    CommandsResponse, Position, RecentShake, ShakeConfig, TelemetryResponse, TelemetryUpdate,
    TelemetryUpdateResult, User, Vehicle, VehiclePatch,
};

use self::local_json::LocalJsonStore;
use self::postgres::PostgresStore;

const SHAKE_HOLD_MS: i64 = 10_000;

pub enum StoreBackend {
    Postgres(PostgresStore),
    LocalJson(Arc<LocalJsonStore>),
}

pub struct Store {
    backend: StoreBackend,
    recent_shakes: RwLock<HashMap<i64, RecentShake>>,
    shake_configs: RwLock<HashMap<i64, ShakeConfig>>,
}

pub struct ComputedTelemetry {
    pub commands: CommandsResponse,
    pub effective_parking_mode: bool,
    pub effective_speed_limit: f64,
    pub effective_park_lat: f64,
    pub effective_park_lng: f64,
    pub effective_parking_dist_m: f64,
    pub effective_theft_alert: bool,
    pub effective_buzzer_on: bool,
    pub effective_crash_alert: bool,
}

impl Store {
    pub async fn from_env() -> Result<Self, AppError> {
        let db_url = std::env::var("DATABASE_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if let Some(url) = db_url {
            let pg = PostgresStore::connect_and_init(&url).await?;
            Ok(Self {
                backend: StoreBackend::Postgres(pg),
                recent_shakes: RwLock::new(HashMap::new()),
                shake_configs: RwLock::new(HashMap::new()),
            })
        } else {
            let path = PathBuf::from("database.json");
            let local = LocalJsonStore::open_or_seed(path)?;
            Ok(Self {
                backend: StoreBackend::LocalJson(Arc::new(local)),
                recent_shakes: RwLock::new(HashMap::new()),
                shake_configs: RwLock::new(HashMap::new()),
            })
        }
    }

    pub async fn from_postgres_url(database_url: &str) -> Result<Self, AppError> {
        let pg = PostgresStore::connect_and_init(database_url).await?;
        Ok(Self {
            backend: StoreBackend::Postgres(pg),
            recent_shakes: RwLock::new(HashMap::new()),
            shake_configs: RwLock::new(HashMap::new()),
        })
    }

    pub fn from_json_path(path: PathBuf) -> Result<Self, AppError> {
        let local = LocalJsonStore::open_or_seed(path)?;
        Ok(Self {
            backend: StoreBackend::LocalJson(Arc::new(local)),
            recent_shakes: RwLock::new(HashMap::new()),
            shake_configs: RwLock::new(HashMap::new()),
        })
    }

    pub fn mode(&self) -> &'static str {
        match self.backend {
            StoreBackend::Postgres(_) => "postgresql",
            StoreBackend::LocalJson(_) => "local-json",
        }
    }

    pub fn haversine_meters(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
        let r = 6_371_000.0_f64;
        let d_lat = (lat2 - lat1).to_radians();
        let d_lng = (lng2 - lng1).to_radians();
        let a = (d_lat / 2.0).sin().powi(2)
            + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lng / 2.0).sin().powi(2);
        2.0 * r * a.sqrt().atan2((1.0 - a).max(0.0).sqrt())
    }

    pub fn compute_live_status(v: &Vehicle) -> &'static str {
        let Some(ref last) = v.last_telemetry_at else {
            return "disconnected";
        };
        let Ok(parsed) = DateTime::parse_from_rfc3339(last) else {
            return "disconnected";
        };
        let age_ms = Utc::now().timestamp_millis() - parsed.timestamp_millis();
        if age_ms > 15_000 {
            return "disconnected";
        }
        if v.gps_fix {
            "connected"
        } else {
            "searching"
        }
    }

    pub fn get_shake_config(&self, vehicle_id: i64) -> ShakeConfig {
        self.shake_configs
            .read()
            .ok()
            .and_then(|map| map.get(&vehicle_id).cloned())
            .unwrap_or_default()
    }

    pub fn set_shake_config(
        &self,
        vehicle_id: i64,
        threshold_g: Option<f64>,
        tilt_deg: Option<f64>,
        zero_tilt_deg: Option<f64>,
    ) -> ShakeConfig {
        let mut map = self
            .shake_configs
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let prev = map.get(&vehicle_id).cloned().unwrap_or_default();
        let next = ShakeConfig {
            threshold_g: threshold_g
                .filter(|x| !x.is_nan())
                .map(|x| x.clamp(1.1, 2.5))
                .unwrap_or(prev.threshold_g),
            tilt_deg: tilt_deg
                .filter(|x| !x.is_nan())
                .map(|x| x.clamp(5.0, 45.0))
                .unwrap_or(prev.tilt_deg),
            zero_tilt_deg: zero_tilt_deg
                .filter(|x| !x.is_nan())
                .map(|x| x.clamp(0.0, 90.0))
                .unwrap_or(prev.zero_tilt_deg),
        };
        map.insert(vehicle_id, next.clone());
        next
    }

    pub fn record_shake(
        &self,
        vehicle_id: i64,
        impact_g: f64,
        tilt_deg: f64,
        timestamp_iso: Option<String>,
    ) {
        let at_iso = timestamp_iso.unwrap_or_else(|| Utc::now().to_rfc3339());
        let mut map = self
            .recent_shakes
            .write()
            .unwrap_or_else(|e| e.into_inner());
        map.insert(
            vehicle_id,
            RecentShake {
                until_ms: Utc::now().timestamp_millis() + SHAKE_HOLD_MS,
                impact_g,
                tilt_deg,
                at_iso,
            },
        );
    }

    pub fn clear_shake(&self, vehicle_id: i64) {
        let mut map = self
            .recent_shakes
            .write()
            .unwrap_or_else(|e| e.into_inner());
        map.remove(&vehicle_id);
    }

    pub fn format_telemetry(&self, v: &Vehicle) -> TelemetryResponse {
        let live_status = Self::compute_live_status(v);
        let is_online = live_status != "disconnected";
        let raw_impact_g = v.impact_g;
        let tilt_deg = v.tilt_deg;
        let speed_kmh = if is_online { v.speed_kmh } else { 0.0 };
        let crash_alert = v.crash_alert;

        let shake_cfg = self.get_shake_config(v.id);
        let g_dev = (shake_cfg.threshold_g - 1.05).max(0.06);
        let low_drop = (1.05 - g_dev).max(0.25);
        let effective_tilt = (tilt_deg - shake_cfg.zero_tilt_deg).abs();

        let recent_shake = self
            .recent_shakes
            .read()
            .ok()
            .and_then(|map| map.get(&v.id).cloned());
        let now_ms = Utc::now().timestamp_millis();
        let recent_shake_active = recent_shake.as_ref().is_some_and(|r| now_ms < r.until_ms);

        let live_sensor_shake = is_online
            && !crash_alert
            && ((speed_kmh < 8.0
                && (raw_impact_g >= shake_cfg.threshold_g
                    || (raw_impact_g >= 0.05 && raw_impact_g <= low_drop)
                    || effective_tilt >= shake_cfg.tilt_deg))
                || raw_impact_g >= shake_cfg.threshold_g + 0.4
                || effective_tilt >= shake_cfg.tilt_deg + 12.0);
        let shake_alert = !crash_alert && (recent_shake_active || live_sensor_shake);

        let impact_g = if recent_shake_active && raw_impact_g < 1.2 {
            recent_shake
                .as_ref()
                .map(|r| r.impact_g)
                .unwrap_or(raw_impact_g)
        } else {
            raw_impact_g
        };

        let last_telemetry_at = v.last_telemetry_at.as_ref().map(|s| {
            DateTime::parse_from_rfc3339(s)
                .map(|dt| dt.with_timezone(&Utc).to_rfc3339())
                .unwrap_or_else(|_| s.clone())
        });

        TelemetryResponse {
            speed_kmh,
            max_speed_kmh: v.max_speed_kmh,
            avg_speed_kmh: v.avg_speed_kmh,
            trip_distance_m: v.trip_distance_m,
            odometer_km: v.odometer_km,
            oil_km: v.oil_km,
            oil_limit_km: if v.oil_limit_km == 0.0 {
                2000.0
            } else {
                v.oil_limit_km
            },
            satellites: if is_online { v.satellites } else { 0 },
            hdop: if is_online { v.hdop } else { 0.0 },
            course_deg: v.course_deg,
            altitude_m: v.altitude_m,
            gps_fix: live_status == "connected",
            is_online,
            live_status: live_status.to_string(),
            moving: is_online && v.moving,
            oil_alert: v.oil_alert,
            overspeed: is_online && v.overspeed,
            speed_limit_kmh: if v.speed_limit_kmh == 0.0 {
                110.0
            } else {
                v.speed_limit_kmh
            },
            parking_mode: v.parking_mode,
            park_lat: v.park_lat,
            park_lng: v.park_lng,
            parking_dist_m: v.parking_dist_m,
            theft_alert: v.theft_alert,
            mpu_ok: is_online && v.mpu_ok,
            crash_alert,
            shake_alert,
            shake_threshold_g: shake_cfg.threshold_g,
            shake_tilt_deg: shake_cfg.tilt_deg,
            last_shake_at: recent_shake.map(|r| r.at_iso),
            impact_g,
            tilt_deg,
            buzzer_on: is_online && v.buzzer_on,
            buzzer_silenced: v.buzzer_silenced,
            last_telemetry_at,
        }
    }

    fn compute_telemetry_transition(
        &self,
        vid: i64,
        vehicle: &Vehicle,
        data: &TelemetryUpdate,
    ) -> ComputedTelemetry {
        let commands = CommandsResponse {
            buzzer_off: vehicle.cmd_buzzer_off,
            buzzer_test: vehicle.cmd_buzzer_test,
            find_bike: vehicle.cmd_find_bike,
            parking_mode: match vehicle.cmd_parking_mode {
                Some(1) => Some(true),
                Some(0) => Some(false),
                _ => None,
            },
            reset_oil: vehicle.cmd_reset_oil,
            reset_odo: vehicle.cmd_reset_odo,
            reset_trip: vehicle.cmd_reset_trip,
            set_oil_km: vehicle.cmd_set_oil_km,
            set_speed_limit: vehicle.cmd_speed_limit_kmh,
        };

        let effective_parking_mode = commands.parking_mode.unwrap_or(data.parking_mode);
        let effective_speed_limit = commands.set_speed_limit.unwrap_or(data.speed_limit_kmh);

        let mut effective_park_lat = data.park_lat;
        let mut effective_park_lng = data.park_lng;
        if effective_parking_mode && effective_park_lat == 0.0 && effective_park_lng == 0.0 {
            if vehicle.park_lat != 0.0 || vehicle.park_lng != 0.0 {
                effective_park_lat = vehicle.park_lat;
                effective_park_lng = vehicle.park_lng;
            } else if data.is_fix && (data.lat != 0.0 || data.lng != 0.0) {
                effective_park_lat = data.lat;
                effective_park_lng = data.lng;
            }
        }

        let mut effective_parking_dist_m = data.parking_dist_m;
        if effective_parking_mode
            && effective_parking_dist_m <= 0.0
            && data.is_fix
            && (data.lat != 0.0 || data.lng != 0.0)
            && (effective_park_lat != 0.0 || effective_park_lng != 0.0)
        {
            effective_parking_dist_m = Self::haversine_meters(
                effective_park_lat,
                effective_park_lng,
                data.lat,
                data.lng,
            );
        }
        if commands.parking_mode == Some(false) {
            effective_parking_dist_m = 0.0;
        }

        let moved_40m_detected = data.theft_alert
            || (effective_parking_mode && effective_parking_dist_m >= 40.0)
            || effective_parking_dist_m >= 40.0;

        let effective_theft_alert =
            if commands.buzzer_off || commands.parking_mode == Some(false) {
                false
            } else {
                moved_40m_detected
            };
        let effective_buzzer_on = if commands.buzzer_off {
            false
        } else {
            data.is_buzzer_on || effective_theft_alert
        };
        let effective_crash_alert = if commands.buzzer_off {
            false
        } else {
            data.crash_alert
        };

        if commands.buzzer_off {
            self.clear_shake(vid);
        } else if !effective_crash_alert {
            let shake_cfg = self.get_shake_config(vid);
            let g_dev = (shake_cfg.threshold_g - 1.05).max(0.06);
            let low_drop = (1.05 - g_dev).max(0.25);
            let effective_tilt = (data.tilt_deg - shake_cfg.zero_tilt_deg).abs();
            let has_sensor_data = data.mpu_ok || data.impact_g >= 0.05;
            let sensor_shake = has_sensor_data
                && if data.speed_kmh < 8.0 {
                    data.impact_g >= shake_cfg.threshold_g
                        || (data.impact_g >= 0.05 && data.impact_g <= low_drop)
                        || effective_tilt >= shake_cfg.tilt_deg
                } else {
                    data.impact_g >= shake_cfg.threshold_g + 0.4
                        || effective_tilt >= shake_cfg.tilt_deg + 12.0
                };

            if data.shake_alert || sensor_shake {
                self.record_shake(
                    vid,
                    data.impact_g,
                    data.tilt_deg,
                    Some(data.timestamp.clone()),
                );
            }
        }

        ComputedTelemetry {
            commands,
            effective_parking_mode,
            effective_speed_limit,
            effective_park_lat,
            effective_park_lng,
            effective_parking_dist_m,
            effective_theft_alert,
            effective_buzzer_on,
            effective_crash_alert,
        }
    }

    // --- Public async CRUD / query API ---

    pub async fn find_user_by_login(&self, identifier: &str) -> Result<Option<User>, AppError> {
        let idf = identifier.trim().to_lowercase();
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.find_user_by_login(&idf).await,
            StoreBackend::LocalJson(local) => local.find_user_by_login(&idf),
        }
    }

    pub async fn find_user_conflict(
        &self,
        username: &str,
        email: &str,
    ) -> Result<Option<User>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.find_user_conflict(username, email).await,
            StoreBackend::LocalJson(local) => local.find_user_conflict(username, email),
        }
    }

    pub async fn create_user(
        &self,
        username: &str,
        email: &str,
        password: &str,
        name: &str,
    ) -> Result<User, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.create_user(username, email, password, name).await,
            StoreBackend::LocalJson(local) => local.create_user(username, email, password, name),
        }
    }

    pub async fn list_vehicles(
        &self,
        user_id: i64,
    ) -> Result<Vec<(Vehicle, Option<Position>)>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.list_vehicles(user_id).await,
            StoreBackend::LocalJson(local) => local.list_vehicles(user_id),
        }
    }

    pub async fn get_vehicle(&self, id: i64) -> Result<Option<Vehicle>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.get_vehicle(id).await,
            StoreBackend::LocalJson(local) => local.get_vehicle(id),
        }
    }

    pub async fn find_vehicle_by_plate(&self, plate: &str) -> Result<Option<Vehicle>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.find_vehicle_by_plate(plate).await,
            StoreBackend::LocalJson(local) => local.find_vehicle_by_plate(plate),
        }
    }

    pub async fn create_vehicle(
        &self,
        user_id: i64,
        name: &str,
        plate: &str,
        is_motor: bool,
        status: &str,
    ) -> Result<Vehicle, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => {
                pg.create_vehicle(user_id, name, plate, is_motor, status)
                    .await
            }
            StoreBackend::LocalJson(local) => {
                local.create_vehicle(user_id, name, plate, is_motor, status)
            }
        }
    }

    pub async fn delete_vehicle(&self, id: i64) -> Result<(), AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.delete_vehicle(id).await,
            StoreBackend::LocalJson(local) => local.delete_vehicle(id),
        }
    }

    pub async fn update_telemetry_and_pop_commands(
        &self,
        vehicle_id: i64,
        data: TelemetryUpdate,
    ) -> Result<Option<TelemetryUpdateResult>, AppError> {
        let Some(vehicle) = self.get_vehicle(vehicle_id).await? else {
            return Ok(None);
        };
        let computed = self.compute_telemetry_transition(vehicle_id, &vehicle, &data);

        match &self.backend {
            StoreBackend::Postgres(pg) => {
                let inserted = pg
                    .apply_telemetry_update(vehicle_id, &data, &computed)
                    .await?;
                Ok(Some(TelemetryUpdateResult {
                    position: inserted,
                    commands: computed.commands,
                }))
            }
            StoreBackend::LocalJson(local) => {
                let inserted = local.apply_telemetry_update(vehicle_id, &data, &computed)?;
                Ok(Some(TelemetryUpdateResult {
                    position: inserted,
                    commands: computed.commands,
                }))
            }
        }
    }

    pub async fn get_latest_position(&self, vehicle_id: i64) -> Result<Option<Position>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.get_latest_position(vehicle_id).await,
            StoreBackend::LocalJson(local) => local.get_latest_position(vehicle_id),
        }
    }

    pub async fn get_position_history(
        &self,
        vehicle_id: i64,
        limit: i64,
    ) -> Result<Vec<Position>, AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.get_position_history(vehicle_id, limit).await,
            StoreBackend::LocalJson(local) => local.get_position_history(vehicle_id, limit),
        }
    }

    pub async fn apply_vehicle_patch(
        &self,
        vehicle_id: i64,
        patch: VehiclePatch,
    ) -> Result<(), AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.apply_vehicle_patch(vehicle_id, &patch).await,
            StoreBackend::LocalJson(local) => local.apply_vehicle_patch(vehicle_id, &patch),
        }
    }

    pub async fn clear_history(&self, vehicle_id: i64) -> Result<(), AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.clear_history(vehicle_id).await,
            StoreBackend::LocalJson(local) => local.clear_history(vehicle_id),
        }
    }

    pub async fn delete_user_by_username(&self, username: &str) -> Result<(), AppError> {
        match &self.backend {
            StoreBackend::Postgres(pg) => pg.delete_user_by_username(username).await,
            StoreBackend::LocalJson(_) => Ok(()),
        }
    }
}
