use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::{Position, PositionResponse, TelemetryUpdate, User, Vehicle, VehiclePatch};

use super::ComputedTelemetry;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileState {
    next_user_id: i64,
    next_vehicle_id: i64,
    next_position_id: i64,
    users: Vec<User>,
    vehicles: Vec<Vehicle>,
    positions: Vec<Position>,
}

impl FileState {
    fn default_seed() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            next_user_id: 2,
            next_vehicle_id: 3,
            next_position_id: 4,
            users: vec![User {
                id: 1,
                username: "aryacahyo".into(),
                email: "arya@jejakku.com".into(),
                password: "password123".into(),
                name: Some("Arya Cahyo".into()),
                created_at: now.clone(),
            }],
            vehicles: vec![
                Vehicle {
                    id: 1,
                    user_id: 1,
                    name: "Honda Vario 160 (ESP32)".into(),
                    plate: "AB 1234 XY".into(),
                    is_motor: true,
                    status: "connected".into(),
                    created_at: now.clone(),
                    oil_limit_km: 2000.0,
                    speed_limit_kmh: 110.0,
                    ..Default::default()
                },
                Vehicle {
                    id: 2,
                    user_id: 1,
                    name: "Toyota Avanza".into(),
                    plate: "AB 5678 CD".into(),
                    is_motor: false,
                    status: "connected".into(),
                    created_at: now.clone(),
                    odometer_km: 1420.5,
                    oil_km: 1420.5,
                    oil_limit_km: 2000.0,
                    speed_limit_kmh: 110.0,
                    ..Default::default()
                },
            ],
            positions: vec![
                Position {
                    id: 1,
                    vehicle_id: 1,
                    lat: -7.743462,
                    lng: 110.354662,
                    address: Some("Yogyakarta (Menunggu sinyal ESP32)".into()),
                    speed_kmh: 0.0,
                    odometer_km: 0.0,
                    oil_km: 0.0,
                    satellites: 0,
                    hdop: 0.0,
                    course_deg: 0.0,
                    altitude_m: 0.0,
                    timestamp: now.clone(),
                },
                Position {
                    id: 2,
                    vehicle_id: 2,
                    lat: -7.7569,
                    lng: 110.3784,
                    address: Some("Jl. Kaliurang KM 5, Sleman, Yogyakarta".into()),
                    speed_kmh: 0.0,
                    odometer_km: 1420.5,
                    oil_km: 1420.5,
                    satellites: 0,
                    hdop: 0.0,
                    course_deg: 0.0,
                    altitude_m: 0.0,
                    timestamp: now,
                },
            ],
        }
    }
}

pub struct LocalJsonStore {
    path: PathBuf,
    state: Mutex<FileState>,
}

impl LocalJsonStore {
    pub fn open_or_seed(path: PathBuf) -> Result<Self, AppError> {
        let state = if path.exists() {
            match fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<FileState>(&s).ok())
            {
                Some(loaded) => loaded,
                None => {
                    let seed = FileState::default_seed();
                    Self::write_state(&path, &seed);
                    seed
                }
            }
        } else {
            let seed = FileState::default_seed();
            Self::write_state(&path, &seed);
            seed
        };

        Ok(Self {
            path,
            state: Mutex::new(state),
        })
    }

    fn write_state(path: &PathBuf, state: &FileState) {
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = fs::write(path, json);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FileState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn find_user_by_login(&self, idf_lower: &str) -> Result<Option<User>, AppError> {
        let s = self.lock();
        Ok(s.users
            .iter()
            .find(|u| {
                u.username.to_lowercase() == idf_lower || u.email.to_lowercase() == idf_lower
            })
            .cloned())
    }

    pub fn find_user_conflict(
        &self,
        username: &str,
        email: &str,
    ) -> Result<Option<User>, AppError> {
        let s = self.lock();
        Ok(s.users
            .iter()
            .find(|u| u.username == username || u.email == email)
            .cloned())
    }

    pub fn create_user(
        &self,
        username: &str,
        email: &str,
        password: &str,
        name: &str,
    ) -> Result<User, AppError> {
        let mut s = self.lock();
        let id = s.next_user_id;
        s.next_user_id += 1;
        let user = User {
            id,
            username: username.to_string(),
            email: email.to_string(),
            password: password.to_string(),
            name: Some(name.to_string()),
            created_at: Utc::now().to_rfc3339(),
        };
        s.users.push(user.clone());
        Self::write_state(&self.path, &s);
        Ok(user)
    }

    pub fn list_vehicles(
        &self,
        user_id: i64,
    ) -> Result<Vec<(Vehicle, Option<Position>)>, AppError> {
        let s = self.lock();
        let out = s
            .vehicles
            .iter()
            .filter(|v| v.user_id == user_id)
            .map(|v| {
                let last_pos = s
                    .positions
                    .iter()
                    .rev()
                    .find(|p| p.vehicle_id == v.id)
                    .cloned();
                (v.clone(), last_pos)
            })
            .collect();
        Ok(out)
    }

    pub fn get_vehicle(&self, id: i64) -> Result<Option<Vehicle>, AppError> {
        let s = self.lock();
        Ok(s.vehicles.iter().find(|v| v.id == id).cloned())
    }

    pub fn find_vehicle_by_plate(&self, plate: &str) -> Result<Option<Vehicle>, AppError> {
        let s = self.lock();
        Ok(s.vehicles.iter().find(|v| v.plate == plate).cloned())
    }

    pub fn create_vehicle(
        &self,
        user_id: i64,
        name: &str,
        plate: &str,
        is_motor: bool,
        status: &str,
    ) -> Result<Vehicle, AppError> {
        let mut s = self.lock();
        let id = s.next_vehicle_id;
        s.next_vehicle_id += 1;
        let v = Vehicle {
            id,
            user_id,
            name: name.to_string(),
            plate: plate.to_string(),
            is_motor,
            status: status.to_string(),
            created_at: Utc::now().to_rfc3339(),
            oil_limit_km: 2000.0,
            speed_limit_kmh: 110.0,
            ..Default::default()
        };
        s.vehicles.push(v.clone());
        Self::write_state(&self.path, &s);
        Ok(v)
    }

    pub fn delete_vehicle(&self, id: i64) -> Result<(), AppError> {
        let mut s = self.lock();
        s.positions.retain(|p| p.vehicle_id != id);
        s.vehicles.retain(|v| v.id != id);
        Self::write_state(&self.path, &s);
        Ok(())
    }

    pub fn apply_telemetry_update(
        &self,
        vehicle_id: i64,
        data: &TelemetryUpdate,
        computed: &ComputedTelemetry,
    ) -> Result<Option<PositionResponse>, AppError> {
        let mut s = self.lock();
        let Some(v) = s.vehicles.iter_mut().find(|x| x.id == vehicle_id) else {
            return Ok(None);
        };

        v.status = "connected".into();
        v.speed_kmh = data.speed_kmh;
        v.max_speed_kmh = data.max_speed_kmh;
        v.avg_speed_kmh = data.avg_speed_kmh;
        v.trip_distance_m = data.trip_distance_m;
        v.odometer_km = data.odometer_km;
        v.oil_km = data.oil_km;
        v.oil_limit_km = data.oil_limit_km;
        v.satellites = data.satellites;
        v.hdop = data.hdop;
        v.course_deg = data.course_deg;
        v.altitude_m = data.altitude_m;
        v.gps_fix = data.is_fix;
        v.moving = data.is_moving;
        v.oil_alert = data.is_oil_alert;
        v.overspeed = data.is_overspeed;
        v.speed_limit_kmh = computed.effective_speed_limit;
        v.parking_mode = computed.effective_parking_mode;
        v.park_lat = computed.effective_park_lat;
        v.park_lng = computed.effective_park_lng;
        v.parking_dist_m = computed.effective_parking_dist_m;
        v.theft_alert = computed.effective_theft_alert;
        v.mpu_ok = data.mpu_ok;
        v.crash_alert = computed.effective_crash_alert;
        v.impact_g = data.impact_g;
        v.tilt_deg = data.tilt_deg;
        v.buzzer_on = computed.effective_buzzer_on;
        v.buzzer_silenced = data.is_buzzer_silenced;
        v.last_telemetry_at = Some(data.timestamp.clone());
        v.cmd_buzzer_off = false;
        v.cmd_buzzer_test = false;
        v.cmd_find_bike = false;
        v.cmd_parking_mode = None;
        v.cmd_reset_oil = false;
        v.cmd_reset_odo = false;
        v.cmd_reset_trip = false;
        v.cmd_set_oil_km = None;
        v.cmd_speed_limit_kmh = None;

        for pt in &data.buffered_points {
            if !pt.lat.is_nan() && !pt.lng.is_nan() && (pt.lat != 0.0 || pt.lng != 0.0) {
                let id = s.next_position_id;
                s.next_position_id += 1;
                s.positions.push(Position {
                    id,
                    vehicle_id,
                    lat: pt.lat,
                    lng: pt.lng,
                    address: Some(format!("Buffer Offline | Odo: {:.2} km", pt.odometer_km)),
                    speed_kmh: pt.speed_kmh,
                    odometer_km: pt.odometer_km,
                    oil_km: pt.oil_km,
                    satellites: pt.satellites,
                    hdop: 0.0,
                    course_deg: 0.0,
                    altitude_m: 0.0,
                    timestamp: data.timestamp.clone(),
                });
            }
        }

        let mut inserted = None;
        let should_save_point =
            data.is_fix || (data.has_valid_coord && (data.lat != 0.0 || data.lng != 0.0));
        if should_save_point {
            let id = s.next_position_id;
            s.next_position_id += 1;
            let pos = Position {
                id,
                vehicle_id,
                lat: data.lat,
                lng: data.lng,
                address: Some(data.address.clone()),
                speed_kmh: data.speed_kmh,
                odometer_km: data.odometer_km,
                oil_km: data.oil_km,
                satellites: data.satellites,
                hdop: data.hdop,
                course_deg: data.course_deg,
                altitude_m: data.altitude_m,
                timestamp: data.timestamp.clone(),
            };
            inserted = Some(PositionResponse::from(&pos));
            s.positions.push(pos);
        }

        if s.positions.len() > 1000 {
            let drain_count = s.positions.len() - 1000;
            s.positions.drain(0..drain_count);
        }

        Self::write_state(&self.path, &s);
        Ok(inserted)
    }

    pub fn get_latest_position(&self, vehicle_id: i64) -> Result<Option<Position>, AppError> {
        let s = self.lock();
        Ok(s.positions
            .iter()
            .rev()
            .find(|p| p.vehicle_id == vehicle_id)
            .cloned())
    }

    pub fn get_position_history(
        &self,
        vehicle_id: i64,
        limit: i64,
    ) -> Result<Vec<Position>, AppError> {
        let s = self.lock();
        let list: Vec<Position> = s
            .positions
            .iter()
            .filter(|p| p.vehicle_id == vehicle_id)
            .cloned()
            .collect();
        let lim = limit.max(0) as usize;
        if list.len() > lim {
            Ok(list[list.len() - lim..].to_vec())
        } else {
            Ok(list)
        }
    }

    pub fn apply_vehicle_patch(&self, vehicle_id: i64, patch: &VehiclePatch) -> Result<(), AppError> {
        let mut s = self.lock();
        if let Some(v) = s.vehicles.iter_mut().find(|x| x.id == vehicle_id) {
            if let Some(val) = patch.odometer_km {
                v.odometer_km = val;
            }
            if let Some(val) = patch.oil_km {
                v.oil_km = val;
            }
            if let Some(val) = patch.trip_distance_m {
                v.trip_distance_m = val;
            }
            if let Some(val) = patch.max_speed_kmh {
                v.max_speed_kmh = val;
            }
            if let Some(val) = patch.oil_alert {
                v.oil_alert = val;
            }
            if let Some(val) = patch.speed_limit_kmh {
                v.speed_limit_kmh = val;
            }
            if let Some(val) = patch.parking_mode {
                v.parking_mode = val;
            }
            if let Some(val) = patch.park_lat {
                v.park_lat = val;
            }
            if let Some(val) = patch.park_lng {
                v.park_lng = val;
            }
            if let Some(val) = patch.parking_dist_m {
                v.parking_dist_m = val;
            }
            if let Some(val) = patch.theft_alert {
                v.theft_alert = val;
            }
            if let Some(val) = patch.mpu_ok {
                v.mpu_ok = val;
            }
            if let Some(val) = patch.crash_alert {
                v.crash_alert = val;
            }
            if let Some(val) = patch.impact_g {
                v.impact_g = val;
            }
            if let Some(val) = patch.tilt_deg {
                v.tilt_deg = val;
            }
            if let Some(val) = patch.buzzer_on {
                v.buzzer_on = val;
            }
            if let Some(val) = patch.buzzer_silenced {
                v.buzzer_silenced = val;
            }
            if let Some(ref val) = patch.last_telemetry_at {
                v.last_telemetry_at = Some(val.clone());
            }
            if let Some(val) = patch.cmd_buzzer_off {
                v.cmd_buzzer_off = val;
            }
            if let Some(val) = patch.cmd_buzzer_test {
                v.cmd_buzzer_test = val;
            }
            if let Some(val) = patch.cmd_find_bike {
                v.cmd_find_bike = val;
            }
            if let Some(val) = patch.cmd_parking_mode {
                v.cmd_parking_mode = val;
            }
            if let Some(val) = patch.cmd_reset_oil {
                v.cmd_reset_oil = val;
            }
            if let Some(val) = patch.cmd_reset_odo {
                v.cmd_reset_odo = val;
            }
            if let Some(val) = patch.cmd_reset_trip {
                v.cmd_reset_trip = val;
            }
            if let Some(val) = patch.cmd_set_oil_km {
                v.cmd_set_oil_km = val;
            }
            if let Some(val) = patch.cmd_speed_limit_kmh {
                v.cmd_speed_limit_kmh = val;
            }
            Self::write_state(&self.path, &s);
        }
        Ok(())
    }

    pub fn clear_history(&self, vehicle_id: i64) -> Result<(), AppError> {
        let mut s = self.lock();
        s.positions.retain(|p| p.vehicle_id != vehicle_id);
        Self::write_state(&self.path, &s);
        Ok(())
    }
}
