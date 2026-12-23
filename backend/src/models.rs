use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub password: String,
    pub name: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: i64,
    pub name: String,
    pub username: String,
    pub email: String,
}

impl From<&User> for UserPublic {
    fn from(u: &User) -> Self {
        Self {
            id: u.id,
            name: u.name.clone().unwrap_or_else(|| u.username.clone()),
            username: u.username.clone(),
            email: u.email.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Vehicle {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub plate: String,
    #[serde(default = "default_true")]
    pub is_motor: bool,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub speed_kmh: f64,
    #[serde(default)]
    pub max_speed_kmh: f64,
    #[serde(default)]
    pub avg_speed_kmh: f64,
    #[serde(default)]
    pub trip_distance_m: f64,
    #[serde(default)]
    pub odometer_km: f64,
    #[serde(default)]
    pub oil_km: f64,
    #[serde(default = "default_oil_limit")]
    pub oil_limit_km: f64,
    #[serde(default)]
    pub satellites: i32,
    #[serde(default)]
    pub hdop: f64,
    #[serde(default)]
    pub course_deg: f64,
    #[serde(default)]
    pub altitude_m: f64,
    #[serde(default)]
    pub gps_fix: bool,
    #[serde(default)]
    pub moving: bool,
    #[serde(default)]
    pub oil_alert: bool,
    #[serde(default)]
    pub overspeed: bool,
    #[serde(default = "default_speed_limit")]
    pub speed_limit_kmh: f64,
    #[serde(default)]
    pub parking_mode: bool,
    #[serde(default)]
    pub park_lat: f64,
    #[serde(default)]
    pub park_lng: f64,
    #[serde(default)]
    pub parking_dist_m: f64,
    #[serde(default)]
    pub theft_alert: bool,
    #[serde(default)]
    pub mpu_ok: bool,
    #[serde(default)]
    pub crash_alert: bool,
    #[serde(default)]
    pub impact_g: f64,
    #[serde(default)]
    pub tilt_deg: f64,
    #[serde(default)]
    pub buzzer_on: bool,
    #[serde(default)]
    pub buzzer_silenced: bool,
    #[serde(default)]
    pub last_telemetry_at: Option<String>,
    #[serde(default)]
    pub cmd_buzzer_off: bool,
    #[serde(default)]
    pub cmd_buzzer_test: bool,
    #[serde(default)]
    pub cmd_find_bike: bool,
    #[serde(default)]
    pub cmd_parking_mode: Option<i32>,
    #[serde(default)]
    pub cmd_reset_oil: bool,
    #[serde(default)]
    pub cmd_reset_odo: bool,
    #[serde(default)]
    pub cmd_reset_trip: bool,
    #[serde(default)]
    pub cmd_set_oil_km: Option<f64>,
    #[serde(default)]
    pub cmd_speed_limit_kmh: Option<f64>,
}

fn default_true() -> bool {
    true
}

fn default_status() -> String {
    "connected".to_string()
}

fn default_oil_limit() -> f64 {
    2000.0
}

fn default_speed_limit() -> f64 {
    110.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub id: i64,
    pub vehicle_id: i64,
    pub lat: f64,
    pub lng: f64,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub speed_kmh: f64,
    #[serde(default)]
    pub odometer_km: f64,
    #[serde(default)]
    pub oil_km: f64,
    #[serde(default)]
    pub satellites: i32,
    #[serde(default)]
    pub hdop: f64,
    #[serde(default)]
    pub course_deg: f64,
    #[serde(default)]
    pub altitude_m: f64,
    pub timestamp: String,
}

#[derive(Debug, Clone)]
pub struct ShakeConfig {
    pub threshold_g: f64,
    pub tilt_deg: f64,
    pub zero_tilt_deg: f64,
}

impl Default for ShakeConfig {
    fn default() -> Self {
        Self {
            threshold_g: 1.28,
            tilt_deg: 18.0,
            zero_tilt_deg: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecentShake {
    pub until_ms: i64,
    pub impact_g: f64,
    #[allow(dead_code)]
    pub tilt_deg: f64,
    pub at_iso: String,
}

#[derive(Debug, Default, Clone)]
pub struct VehiclePatch {
    pub odometer_km: Option<f64>,
    pub oil_km: Option<f64>,
    pub trip_distance_m: Option<f64>,
    pub max_speed_kmh: Option<f64>,
    pub oil_alert: Option<bool>,
    pub speed_limit_kmh: Option<f64>,
    pub parking_mode: Option<bool>,
    pub park_lat: Option<f64>,
    pub park_lng: Option<f64>,
    pub parking_dist_m: Option<f64>,
    pub theft_alert: Option<bool>,
    pub mpu_ok: Option<bool>,
    pub crash_alert: Option<bool>,
    pub impact_g: Option<f64>,
    pub tilt_deg: Option<f64>,
    pub buzzer_on: Option<bool>,
    pub buzzer_silenced: Option<bool>,
    pub last_telemetry_at: Option<String>,
    pub cmd_buzzer_off: Option<bool>,
    pub cmd_buzzer_test: Option<bool>,
    pub cmd_find_bike: Option<bool>,
    pub cmd_parking_mode: Option<Option<i32>>,
    pub cmd_reset_oil: Option<bool>,
    pub cmd_reset_odo: Option<bool>,
    pub cmd_reset_trip: Option<bool>,
    pub cmd_set_oil_km: Option<Option<f64>>,
    pub cmd_speed_limit_kmh: Option<Option<f64>>,
}

#[derive(Debug, Clone)]
pub struct BufferedPoint {
    pub lat: f64,
    pub lng: f64,
    pub speed_kmh: f64,
    pub odometer_km: f64,
    pub oil_km: f64,
    pub satellites: i32,
}

#[derive(Debug, Clone)]
pub struct TelemetryUpdate {
    pub lat: f64,
    pub lng: f64,
    pub address: String,
    pub timestamp: String,
    pub speed_kmh: f64,
    pub max_speed_kmh: f64,
    pub avg_speed_kmh: f64,
    pub trip_distance_m: f64,
    pub odometer_km: f64,
    pub oil_km: f64,
    pub oil_limit_km: f64,
    pub satellites: i32,
    pub hdop: f64,
    pub course_deg: f64,
    pub altitude_m: f64,
    pub has_valid_coord: bool,
    pub is_fix: bool,
    pub is_moving: bool,
    pub is_oil_alert: bool,
    pub is_overspeed: bool,
    pub speed_limit_kmh: f64,
    pub parking_mode: bool,
    pub park_lat: f64,
    pub park_lng: f64,
    pub parking_dist_m: f64,
    pub theft_alert: bool,
    pub mpu_ok: bool,
    pub crash_alert: bool,
    pub shake_alert: bool,
    pub impact_g: f64,
    pub tilt_deg: f64,
    pub is_buzzer_on: bool,
    pub is_buzzer_silenced: bool,
    pub buffered_points: Vec<BufferedPoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryResponse {
    pub speed_kmh: f64,
    pub max_speed_kmh: f64,
    pub avg_speed_kmh: f64,
    pub trip_distance_m: f64,
    pub odometer_km: f64,
    pub oil_km: f64,
    pub oil_limit_km: f64,
    pub satellites: i32,
    pub hdop: f64,
    pub course_deg: f64,
    pub altitude_m: f64,
    pub gps_fix: bool,
    pub is_online: bool,
    pub live_status: String,
    pub moving: bool,
    pub oil_alert: bool,
    pub overspeed: bool,
    pub speed_limit_kmh: f64,
    pub parking_mode: bool,
    pub park_lat: f64,
    pub park_lng: f64,
    pub parking_dist_m: f64,
    pub theft_alert: bool,
    pub mpu_ok: bool,
    pub crash_alert: bool,
    pub shake_alert: bool,
    pub shake_threshold_g: f64,
    pub shake_tilt_deg: f64,
    pub last_shake_at: Option<String>,
    pub impact_g: f64,
    pub tilt_deg: f64,
    pub buzzer_on: bool,
    pub buzzer_silenced: bool,
    pub last_telemetry_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleListLastPosition {
    pub lat: f64,
    pub lng: f64,
    pub address: String,
    pub timestamp: String,
    pub speed_kmh: f64,
    pub odometer_km: f64,
    pub oil_km: f64,
    pub satellites: i32,
    pub buzzer_on: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionResponse {
    pub id: i64,
    pub vehicle_id: i64,
    pub lat: f64,
    pub lng: f64,
    pub address: String,
    pub speed_kmh: f64,
    pub odometer_km: f64,
    pub oil_km: f64,
    pub satellites: i32,
    pub timestamp: String,
}

impl From<&Position> for PositionResponse {
    fn from(p: &Position) -> Self {
        Self {
            id: p.id,
            vehicle_id: p.vehicle_id,
            lat: p.lat,
            lng: p.lng,
            address: p.address.clone().unwrap_or_default(),
            speed_kmh: p.speed_kmh,
            odometer_km: p.odometer_km,
            oil_km: p.oil_km,
            satellites: p.satellites,
            timestamp: p.timestamp.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandsResponse {
    pub buzzer_off: bool,
    pub buzzer_test: bool,
    pub find_bike: bool,
    pub parking_mode: Option<bool>,
    pub reset_oil: bool,
    pub reset_odo: bool,
    pub reset_trip: bool,
    pub set_oil_km: Option<f64>,
    pub set_speed_limit: Option<f64>,
}

pub struct TelemetryUpdateResult {
    pub position: Option<PositionResponse>,
    pub commands: CommandsResponse,
}

// --- Flexible JSON extraction helpers matching JS parseFloat/parseInt/Boolean semantics ---

pub fn val_f64(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| !x.is_nan()),
        _ => None,
    }
}

pub fn val_i32(v: Option<&Value>) -> Option<i32> {
    match v? {
        Value::Number(n) => n
            .as_i64()
            .map(|i| i as i32)
            .or_else(|| n.as_f64().map(|f| f as i32)),
        Value::String(s) => s
            .trim()
            .parse::<i32>()
            .ok()
            .or_else(|| s.trim().parse::<f64>().ok().map(|f| f as i32)),
        _ => None,
    }
}

pub fn val_i64(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| s.trim().parse::<f64>().ok().map(|f| f as i64)),
        _ => None,
    }
}

pub fn val_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
        _ => false,
    }
}

pub fn val_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => {
            if s.is_empty() {
                None
            } else {
                Some(s.clone())
            }
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

pub fn val_present_not_null(v: Option<&Value>) -> bool {
    matches!(v, Some(x) if !x.is_null())
}

pub fn val_non_empty_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

pub fn parse_json_bytes(bytes: &axum::body::Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or_else(|_| Value::Object(serde_json::Map::new()))
}
