use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgRow, PgSslMode};
use sqlx::{PgPool, Postgres, QueryBuilder, Row};

use crate::error::AppError;
use crate::models::{Position, PositionResponse, TelemetryUpdate, User, Vehicle, VehiclePatch};

use super::ComputedTelemetry;

pub struct PostgresStore {
    pool: PgPool,
}

impl PostgresStore {
    pub async fn connect_and_init(database_url: &str) -> Result<Self, AppError> {
        let mut opts = PgConnectOptions::from_str(database_url).map_err(AppError::internal)?;
        let lower_url = database_url.to_lowercase();
        let is_local = lower_url.contains("localhost") || lower_url.contains("127.0.0.1");
        if !lower_url.contains("sslmode=") && !is_local {
            opts = opts.ssl_mode(PgSslMode::Require);
        }
        // Hindari error "prepared statement already exists" pada PgBouncer transaction pooler (Supabase/Neon)
        opts = opts.statement_cache_capacity(0);

        let pool = PgPoolOptions::new()
            .max_connections(3)
            .idle_timeout(Duration::from_secs(15))
            .acquire_timeout(Duration::from_secs(15))
            .connect_with(opts)
            .await?;

        let store = Self { pool };
        store.init_schema().await?;
        Ok(store)
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    async fn init_schema(&self) -> Result<(), AppError> {
        let col_check: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = 'vehicles' AND column_name = 'crash_alert'
             LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await?;

        if col_check.is_some() {
            return Ok(());
        }

        let statements = [
            "CREATE TABLE IF NOT EXISTS users (
                id SERIAL PRIMARY KEY,
                username TEXT UNIQUE NOT NULL,
                email TEXT UNIQUE NOT NULL,
                password TEXT NOT NULL,
                name TEXT,
                created_at TIMESTAMPTZ DEFAULT NOW()
            )",
            "CREATE TABLE IF NOT EXISTS vehicles (
                id SERIAL PRIMARY KEY,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                plate TEXT UNIQUE NOT NULL,
                is_motor BOOLEAN DEFAULT TRUE,
                status TEXT DEFAULT 'connected',
                created_at TIMESTAMPTZ DEFAULT NOW(),
                speed_kmh DOUBLE PRECISION DEFAULT 0,
                max_speed_kmh DOUBLE PRECISION DEFAULT 0,
                avg_speed_kmh DOUBLE PRECISION DEFAULT 0,
                trip_distance_m DOUBLE PRECISION DEFAULT 0,
                odometer_km DOUBLE PRECISION DEFAULT 0,
                oil_km DOUBLE PRECISION DEFAULT 0,
                oil_limit_km DOUBLE PRECISION DEFAULT 2000,
                satellites INTEGER DEFAULT 0,
                hdop DOUBLE PRECISION DEFAULT 0,
                course_deg DOUBLE PRECISION DEFAULT 0,
                altitude_m DOUBLE PRECISION DEFAULT 0,
                gps_fix BOOLEAN DEFAULT FALSE,
                moving BOOLEAN DEFAULT FALSE,
                oil_alert BOOLEAN DEFAULT FALSE,
                buzzer_on BOOLEAN DEFAULT FALSE,
                buzzer_silenced BOOLEAN DEFAULT FALSE,
                last_telemetry_at TIMESTAMPTZ,
                cmd_buzzer_off BOOLEAN DEFAULT FALSE,
                cmd_buzzer_test BOOLEAN DEFAULT FALSE,
                cmd_reset_oil BOOLEAN DEFAULT FALSE,
                cmd_reset_odo BOOLEAN DEFAULT FALSE,
                cmd_reset_trip BOOLEAN DEFAULT FALSE,
                cmd_set_oil_km DOUBLE PRECISION
            )",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS overspeed BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS speed_limit_kmh DOUBLE PRECISION DEFAULT 110",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS parking_mode BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS park_lat DOUBLE PRECISION DEFAULT 0",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS park_lng DOUBLE PRECISION DEFAULT 0",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS parking_dist_m DOUBLE PRECISION DEFAULT 0",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS theft_alert BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS cmd_find_bike BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS cmd_parking_mode INTEGER",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS cmd_speed_limit_kmh DOUBLE PRECISION",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS mpu_ok BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS crash_alert BOOLEAN DEFAULT FALSE",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS impact_g DOUBLE PRECISION DEFAULT 0",
            "ALTER TABLE vehicles ADD COLUMN IF NOT EXISTS tilt_deg DOUBLE PRECISION DEFAULT 0",
            "CREATE TABLE IF NOT EXISTS positions (
                id SERIAL PRIMARY KEY,
                vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
                lat DOUBLE PRECISION NOT NULL,
                lng DOUBLE PRECISION NOT NULL,
                address TEXT,
                speed_kmh DOUBLE PRECISION DEFAULT 0,
                odometer_km DOUBLE PRECISION DEFAULT 0,
                oil_km DOUBLE PRECISION DEFAULT 0,
                satellites INTEGER DEFAULT 0,
                hdop DOUBLE PRECISION DEFAULT 0,
                course_deg DOUBLE PRECISION DEFAULT 0,
                altitude_m DOUBLE PRECISION DEFAULT 0,
                timestamp TIMESTAMPTZ DEFAULT NOW()
            )",
        ];

        for stmt in statements {
            sqlx::query(stmt).execute(&self.pool).await?;
        }

        let (cnt,): (i64,) = sqlx::query_as("SELECT COUNT(*)::bigint FROM users")
            .fetch_one(&self.pool)
            .await?;

        if cnt == 0 {
            let (uid,): (i32,) = sqlx::query_as(
                "INSERT INTO users (username, email, password, name) VALUES ($1,$2,$3,$4) RETURNING id",
            )
            .bind("aryacahyo")
            .bind("arya@jejakku.com")
            .bind("password123")
            .bind("Arya Cahyo")
            .fetch_one(&self.pool)
            .await?;

            let (vid,): (i32,) = sqlx::query_as(
                "INSERT INTO vehicles (user_id, name, plate, is_motor, status, odometer_km, oil_km, oil_limit_km)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
            )
            .bind(uid)
            .bind("Honda Vario 160 (ESP32)")
            .bind("AB 1234 XY")
            .bind(true)
            .bind("connected")
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(2000.0_f64)
            .fetch_one(&self.pool)
            .await?;

            sqlx::query(
                "INSERT INTO positions (vehicle_id, lat, lng, address) VALUES ($1,$2,$3,$4)",
            )
            .bind(vid)
            .bind(-7.743462_f64)
            .bind(110.354662_f64)
            .bind("Yogyakarta (Menunggu sinyal ESP32)")
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }

    fn map_user(row: &PgRow) -> Result<User, sqlx::Error> {
        let id: i32 = row.try_get("id")?;
        let created: Option<DateTime<Utc>> = row.try_get("created_at").ok().flatten();
        Ok(User {
            id: i64::from(id),
            username: row.try_get("username")?,
            email: row.try_get("email")?,
            password: row.try_get("password")?,
            name: row.try_get("name").ok().flatten(),
            created_at: created
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339()),
        })
    }

    fn map_vehicle(row: &PgRow) -> Result<Vehicle, sqlx::Error> {
        let id: i32 = row.try_get("id")?;
        let user_id: i32 = row.try_get("user_id")?;
        let created: Option<DateTime<Utc>> = row.try_get("created_at").ok().flatten();
        let last_tel: Option<DateTime<Utc>> = row.try_get("last_telemetry_at").ok().flatten();
        Ok(Vehicle {
            id: i64::from(id),
            user_id: i64::from(user_id),
            name: row.try_get("name")?,
            plate: row.try_get("plate")?,
            is_motor: row.try_get::<Option<bool>, _>("is_motor").ok().flatten().unwrap_or(true),
            status: row
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "connected".into()),
            created_at: created
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339()),
            speed_kmh: row.try_get::<Option<f64>, _>("speed_kmh").ok().flatten().unwrap_or(0.0),
            max_speed_kmh: row.try_get::<Option<f64>, _>("max_speed_kmh").ok().flatten().unwrap_or(0.0),
            avg_speed_kmh: row.try_get::<Option<f64>, _>("avg_speed_kmh").ok().flatten().unwrap_or(0.0),
            trip_distance_m: row.try_get::<Option<f64>, _>("trip_distance_m").ok().flatten().unwrap_or(0.0),
            odometer_km: row.try_get::<Option<f64>, _>("odometer_km").ok().flatten().unwrap_or(0.0),
            oil_km: row.try_get::<Option<f64>, _>("oil_km").ok().flatten().unwrap_or(0.0),
            oil_limit_km: row.try_get::<Option<f64>, _>("oil_limit_km").ok().flatten().unwrap_or(2000.0),
            satellites: row.try_get::<Option<i32>, _>("satellites").ok().flatten().unwrap_or(0),
            hdop: row.try_get::<Option<f64>, _>("hdop").ok().flatten().unwrap_or(0.0),
            course_deg: row.try_get::<Option<f64>, _>("course_deg").ok().flatten().unwrap_or(0.0),
            altitude_m: row.try_get::<Option<f64>, _>("altitude_m").ok().flatten().unwrap_or(0.0),
            gps_fix: row.try_get::<Option<bool>, _>("gps_fix").ok().flatten().unwrap_or(false),
            moving: row.try_get::<Option<bool>, _>("moving").ok().flatten().unwrap_or(false),
            oil_alert: row.try_get::<Option<bool>, _>("oil_alert").ok().flatten().unwrap_or(false),
            overspeed: row.try_get::<Option<bool>, _>("overspeed").ok().flatten().unwrap_or(false),
            speed_limit_kmh: row.try_get::<Option<f64>, _>("speed_limit_kmh").ok().flatten().unwrap_or(110.0),
            parking_mode: row.try_get::<Option<bool>, _>("parking_mode").ok().flatten().unwrap_or(false),
            park_lat: row.try_get::<Option<f64>, _>("park_lat").ok().flatten().unwrap_or(0.0),
            park_lng: row.try_get::<Option<f64>, _>("park_lng").ok().flatten().unwrap_or(0.0),
            parking_dist_m: row.try_get::<Option<f64>, _>("parking_dist_m").ok().flatten().unwrap_or(0.0),
            theft_alert: row.try_get::<Option<bool>, _>("theft_alert").ok().flatten().unwrap_or(false),
            mpu_ok: row.try_get::<Option<bool>, _>("mpu_ok").ok().flatten().unwrap_or(false),
            crash_alert: row.try_get::<Option<bool>, _>("crash_alert").ok().flatten().unwrap_or(false),
            impact_g: row.try_get::<Option<f64>, _>("impact_g").ok().flatten().unwrap_or(0.0),
            tilt_deg: row.try_get::<Option<f64>, _>("tilt_deg").ok().flatten().unwrap_or(0.0),
            buzzer_on: row.try_get::<Option<bool>, _>("buzzer_on").ok().flatten().unwrap_or(false),
            buzzer_silenced: row.try_get::<Option<bool>, _>("buzzer_silenced").ok().flatten().unwrap_or(false),
            last_telemetry_at: last_tel.map(|dt| dt.to_rfc3339()),
            cmd_buzzer_off: row.try_get::<Option<bool>, _>("cmd_buzzer_off").ok().flatten().unwrap_or(false),
            cmd_buzzer_test: row.try_get::<Option<bool>, _>("cmd_buzzer_test").ok().flatten().unwrap_or(false),
            cmd_find_bike: row.try_get::<Option<bool>, _>("cmd_find_bike").ok().flatten().unwrap_or(false),
            cmd_parking_mode: row.try_get::<Option<i32>, _>("cmd_parking_mode").ok().flatten(),
            cmd_reset_oil: row.try_get::<Option<bool>, _>("cmd_reset_oil").ok().flatten().unwrap_or(false),
            cmd_reset_odo: row.try_get::<Option<bool>, _>("cmd_reset_odo").ok().flatten().unwrap_or(false),
            cmd_reset_trip: row.try_get::<Option<bool>, _>("cmd_reset_trip").ok().flatten().unwrap_or(false),
            cmd_set_oil_km: row.try_get::<Option<f64>, _>("cmd_set_oil_km").ok().flatten(),
            cmd_speed_limit_kmh: row.try_get::<Option<f64>, _>("cmd_speed_limit_kmh").ok().flatten(),
        })
    }

    fn map_position(row: &PgRow) -> Result<Position, sqlx::Error> {
        let id: i32 = row.try_get("id")?;
        let vehicle_id: i32 = row.try_get("vehicle_id")?;
        let ts: Option<DateTime<Utc>> = row.try_get("timestamp").ok().flatten();
        Ok(Position {
            id: i64::from(id),
            vehicle_id: i64::from(vehicle_id),
            lat: row.try_get::<Option<f64>, _>("lat").ok().flatten().unwrap_or(0.0),
            lng: row.try_get::<Option<f64>, _>("lng").ok().flatten().unwrap_or(0.0),
            address: row.try_get::<Option<String>, _>("address").ok().flatten(),
            speed_kmh: row.try_get::<Option<f64>, _>("speed_kmh").ok().flatten().unwrap_or(0.0),
            odometer_km: row.try_get::<Option<f64>, _>("odometer_km").ok().flatten().unwrap_or(0.0),
            oil_km: row.try_get::<Option<f64>, _>("oil_km").ok().flatten().unwrap_or(0.0),
            satellites: row.try_get::<Option<i32>, _>("satellites").ok().flatten().unwrap_or(0),
            hdop: row.try_get::<Option<f64>, _>("hdop").ok().flatten().unwrap_or(0.0),
            course_deg: row.try_get::<Option<f64>, _>("course_deg").ok().flatten().unwrap_or(0.0),
            altitude_m: row.try_get::<Option<f64>, _>("altitude_m").ok().flatten().unwrap_or(0.0),
            timestamp: ts
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339()),
        })
    }

    fn parse_timestamp(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    }

    pub async fn find_user_by_login(&self, idf_lower: &str) -> Result<Option<User>, AppError> {
        let row = sqlx::query(
            "SELECT * FROM users WHERE LOWER(username)=$1 OR LOWER(email)=$1 LIMIT 1",
        )
        .bind(idf_lower)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(Self::map_user).transpose().map_err(Into::into)
    }

    pub async fn find_user_conflict(
        &self,
        username: &str,
        email: &str,
    ) -> Result<Option<User>, AppError> {
        let row = sqlx::query("SELECT * FROM users WHERE username=$1 OR email=$2 LIMIT 1")
            .bind(username)
            .bind(email)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(Self::map_user).transpose().map_err(Into::into)
    }

    pub async fn create_user(
        &self,
        username: &str,
        email: &str,
        password: &str,
        name: &str,
    ) -> Result<User, AppError> {
        let row = sqlx::query(
            "INSERT INTO users (username, email, password, name) VALUES ($1,$2,$3,$4) RETURNING *",
        )
        .bind(username)
        .bind(email)
        .bind(password)
        .bind(name)
        .fetch_one(&self.pool)
        .await?;
        Self::map_user(&row).map_err(Into::into)
    }

    pub async fn list_vehicles(
        &self,
        user_id: i64,
    ) -> Result<Vec<(Vehicle, Option<Position>)>, AppError> {
        let rows = sqlx::query("SELECT * FROM vehicles WHERE user_id=$1 ORDER BY id ASC")
            .bind(user_id as i32)
            .fetch_all(&self.pool)
            .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let v = Self::map_vehicle(row)?;
            let pos_row = sqlx::query(
                "SELECT * FROM positions WHERE vehicle_id=$1 ORDER BY id DESC LIMIT 1",
            )
            .bind(v.id as i32)
            .fetch_optional(&self.pool)
            .await?;
            let pos = pos_row.as_ref().map(Self::map_position).transpose()?;
            out.push((v, pos));
        }
        Ok(out)
    }

    pub async fn get_vehicle(&self, id: i64) -> Result<Option<Vehicle>, AppError> {
        let row = sqlx::query("SELECT * FROM vehicles WHERE id=$1")
            .bind(id as i32)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(Self::map_vehicle).transpose().map_err(Into::into)
    }

    pub async fn find_vehicle_by_plate(&self, plate: &str) -> Result<Option<Vehicle>, AppError> {
        let row = sqlx::query("SELECT * FROM vehicles WHERE plate=$1")
            .bind(plate)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(Self::map_vehicle).transpose().map_err(Into::into)
    }

    pub async fn create_vehicle(
        &self,
        user_id: i64,
        name: &str,
        plate: &str,
        is_motor: bool,
        status: &str,
    ) -> Result<Vehicle, AppError> {
        let row = sqlx::query(
            "INSERT INTO vehicles (user_id, name, plate, is_motor, status) VALUES ($1,$2,$3,$4,$5) RETURNING *",
        )
        .bind(user_id as i32)
        .bind(name)
        .bind(plate)
        .bind(is_motor)
        .bind(status)
        .fetch_one(&self.pool)
        .await?;
        Self::map_vehicle(&row).map_err(Into::into)
    }

    pub async fn delete_vehicle(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM positions WHERE vehicle_id=$1")
            .bind(id as i32)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM vehicles WHERE id=$1")
            .bind(id as i32)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn apply_telemetry_update(
        &self,
        vehicle_id: i64,
        data: &TelemetryUpdate,
        computed: &ComputedTelemetry,
    ) -> Result<Option<PositionResponse>, AppError> {
        let ts = Self::parse_timestamp(&data.timestamp);
        let vid = vehicle_id as i32;

        sqlx::query(
            "UPDATE vehicles SET
               status='connected', speed_kmh=$1, max_speed_kmh=$2, avg_speed_kmh=$3,
               trip_distance_m=$4, odometer_km=$5, oil_km=$6, oil_limit_km=$7,
               satellites=$8, hdop=$9, course_deg=$10, altitude_m=$11,
               gps_fix=$12, moving=$13, oil_alert=$14, buzzer_on=$15, buzzer_silenced=$16,
               overspeed=$17, speed_limit_kmh=$18, parking_mode=$19,
               park_lat=$20, park_lng=$21, parking_dist_m=$22, theft_alert=$23,
               mpu_ok=$24, crash_alert=$25, impact_g=$26, tilt_deg=$27,
               last_telemetry_at=$28,
               cmd_buzzer_off=FALSE, cmd_buzzer_test=FALSE, cmd_find_bike=FALSE,
               cmd_parking_mode=NULL, cmd_reset_oil=FALSE, cmd_reset_odo=FALSE,
               cmd_reset_trip=FALSE, cmd_set_oil_km=NULL, cmd_speed_limit_kmh=NULL
             WHERE id=$29",
        )
        .bind(data.speed_kmh)
        .bind(data.max_speed_kmh)
        .bind(data.avg_speed_kmh)
        .bind(data.trip_distance_m)
        .bind(data.odometer_km)
        .bind(data.oil_km)
        .bind(data.oil_limit_km)
        .bind(data.satellites)
        .bind(data.hdop)
        .bind(data.course_deg)
        .bind(data.altitude_m)
        .bind(data.is_fix)
        .bind(data.is_moving)
        .bind(data.is_oil_alert)
        .bind(computed.effective_buzzer_on)
        .bind(data.is_buzzer_silenced)
        .bind(data.is_overspeed)
        .bind(computed.effective_speed_limit)
        .bind(computed.effective_parking_mode)
        .bind(computed.effective_park_lat)
        .bind(computed.effective_park_lng)
        .bind(computed.effective_parking_dist_m)
        .bind(computed.effective_theft_alert)
        .bind(data.mpu_ok)
        .bind(computed.effective_crash_alert)
        .bind(data.impact_g)
        .bind(data.tilt_deg)
        .bind(ts)
        .bind(vid)
        .execute(&self.pool)
        .await?;

        for pt in &data.buffered_points {
            if !pt.lat.is_nan() && !pt.lng.is_nan() && (pt.lat != 0.0 || pt.lng != 0.0) {
                sqlx::query(
                    "INSERT INTO positions (vehicle_id, lat, lng, address, timestamp, speed_kmh, odometer_km, oil_km, satellites)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
                )
                .bind(vid)
                .bind(pt.lat)
                .bind(pt.lng)
                .bind(format!("Buffer Offline | Odo: {:.2} km", pt.odometer_km))
                .bind(ts)
                .bind(pt.speed_kmh)
                .bind(pt.odometer_km)
                .bind(pt.oil_km)
                .bind(pt.satellites)
                .execute(&self.pool)
                .await?;
            }
        }

        let should_save_point =
            data.is_fix || (data.has_valid_coord && (data.lat != 0.0 || data.lng != 0.0));
        if should_save_point {
            let (pos_id,): (i32,) = sqlx::query_as(
                "INSERT INTO positions (vehicle_id, lat, lng, address, timestamp, speed_kmh, odometer_km, oil_km, satellites, hdop, course_deg, altitude_m)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING id",
            )
            .bind(vid)
            .bind(data.lat)
            .bind(data.lng)
            .bind(&data.address)
            .bind(ts)
            .bind(data.speed_kmh)
            .bind(data.odometer_km)
            .bind(data.oil_km)
            .bind(data.satellites)
            .bind(data.hdop)
            .bind(data.course_deg)
            .bind(data.altitude_m)
            .fetch_one(&self.pool)
            .await?;

            return Ok(Some(PositionResponse {
                id: i64::from(pos_id),
                vehicle_id,
                lat: data.lat,
                lng: data.lng,
                address: data.address.clone(),
                speed_kmh: data.speed_kmh,
                odometer_km: data.odometer_km,
                oil_km: data.oil_km,
                satellites: data.satellites,
                timestamp: data.timestamp.clone(),
            }));
        }

        Ok(None)
    }

    pub async fn get_latest_position(&self, vehicle_id: i64) -> Result<Option<Position>, AppError> {
        let row = sqlx::query(
            "SELECT * FROM positions WHERE vehicle_id=$1 ORDER BY id DESC LIMIT 1",
        )
        .bind(vehicle_id as i32)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(Self::map_position).transpose().map_err(Into::into)
    }

    pub async fn get_position_history(
        &self,
        vehicle_id: i64,
        limit: i64,
    ) -> Result<Vec<Position>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM (
               SELECT * FROM positions WHERE vehicle_id=$1 ORDER BY id DESC LIMIT $2
             ) sub ORDER BY id ASC",
        )
        .bind(vehicle_id as i32)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(Self::map_position).collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub async fn apply_vehicle_patch(
        &self,
        vehicle_id: i64,
        patch: &VehiclePatch,
    ) -> Result<(), AppError> {
        let mut qb: QueryBuilder<'_, Postgres> = QueryBuilder::new("UPDATE vehicles SET ");
        let mut sep = qb.separated(", ");
        let mut has_any = false;

        if let Some(val) = patch.odometer_km {
            sep.push("odometer_km = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.oil_km {
            sep.push("oil_km = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.trip_distance_m {
            sep.push("trip_distance_m = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.max_speed_kmh {
            sep.push("max_speed_kmh = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.oil_alert {
            sep.push("oil_alert = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.speed_limit_kmh {
            sep.push("speed_limit_kmh = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.parking_mode {
            sep.push("parking_mode = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.park_lat {
            sep.push("park_lat = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.park_lng {
            sep.push("park_lng = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.parking_dist_m {
            sep.push("parking_dist_m = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.theft_alert {
            sep.push("theft_alert = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.mpu_ok {
            sep.push("mpu_ok = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.crash_alert {
            sep.push("crash_alert = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.impact_g {
            sep.push("impact_g = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.tilt_deg {
            sep.push("tilt_deg = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.buzzer_on {
            sep.push("buzzer_on = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.buzzer_silenced {
            sep.push("buzzer_silenced = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(ref val) = patch.last_telemetry_at {
            sep.push("last_telemetry_at = ")
                .push_bind_unseparated(Self::parse_timestamp(val));
            has_any = true;
        }
        if let Some(val) = patch.cmd_buzzer_off {
            sep.push("cmd_buzzer_off = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_buzzer_test {
            sep.push("cmd_buzzer_test = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_find_bike {
            sep.push("cmd_find_bike = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_parking_mode {
            sep.push("cmd_parking_mode = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_reset_oil {
            sep.push("cmd_reset_oil = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_reset_odo {
            sep.push("cmd_reset_odo = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_reset_trip {
            sep.push("cmd_reset_trip = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_set_oil_km {
            sep.push("cmd_set_oil_km = ").push_bind_unseparated(val);
            has_any = true;
        }
        if let Some(val) = patch.cmd_speed_limit_kmh {
            sep.push("cmd_speed_limit_kmh = ").push_bind_unseparated(val);
            has_any = true;
        }

        if !has_any {
            return Ok(());
        }

        qb.push(" WHERE id = ").push_bind(vehicle_id as i32);
        qb.build().execute(&self.pool).await?;
        Ok(())
    }

    pub async fn clear_history(&self, vehicle_id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM positions WHERE vehicle_id=$1")
            .bind(vehicle_id as i32)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_user_by_username(&self, username: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM users WHERE username=$1")
            .bind(username)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
