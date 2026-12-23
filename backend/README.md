# JEJAKKU GPS Tracker - Backend REST API (Rust)

Backend REST API untuk aplikasi mobile **JEJAKKU (GPS Tracker)** berbasis **Rust**, **Axum 0.8**, dan **SQLx 0.8 (PostgreSQL)** dengan fallback otomatis ke file lokal **`database.json`** bila `DATABASE_URL` tidak disetel.

---

## Teknologi
- **Bahasa**: Rust (Edition 2021)
- **Web Framework**: Axum 0.8 + Tokio + Tower-HTTP (`cors`, `fs`)
- **Database**: SQLx 0.8 PostgreSQL (`DATABASE_URL`) atau JSON lokal (`database.json`)
- **Autentikasi**: JWT HS256 pure-Rust (`hmac`, `sha2`, `base64`), kompatibel dengan format token backend Node.js sebelumnya
- **Frontend Demo**: File statis di `public/` (`/demo/`) tetap dipertahankan

---

## Struktur Direktori
```text
backend/
├── Cargo.toml
├── Procfile
├── .env.example
├── .gitignore
├── public/                    # Web demo UI & aset (index.html, logo.png, manifest.json)
├── src/
│   ├── main.rs                # Entrypoint server & graceful shutdown
│   ├── lib.rs                 # Ekspor AppState & build_router
│   ├── error.rs               # Error HTTP standar ({ success: false, message })
│   ├── jwt.rs                 # Sign & verify JWT HS256
│   ├── middleware.rs          # AuthUser extractor, no-cache API, request logger
│   ├── models.rs              # Struct domain, DTO response, & parser JSON fleksibel
│   ├── store/
│   │   ├── mod.rs             # Facade store + logika telemetri/haversine/shake
│   │   ├── postgres.rs        # Backend PostgreSQL via SQLx
│   │   └── local_json.rs      # Fallback penyimpanan lokal database.json
│   └── routes/
│       ├── mod.rs             # Gabungan router, CORS, static /demo, /api/health, 404
│       ├── auth.rs            # POST /api/auth/login, /api/auth/register
│       ├── vehicles.rs        # CRUD kendaraan + 13 endpoint kontrol IoT ESP32
│       └── positions.rs       # POST /api/positions, GET latest & history
└── tests/
    └── api_tests.rs           # Integration test endpoint dengan tower::oneshot
```

---

## Konfigurasi Environment (`.env`)
```env
PORT=3000
JWT_SECRET=jejakku_super_secret_jwt_key_2026
# Opsional: aktifkan untuk memakai PostgreSQL (mis. Heroku Postgres)
# DATABASE_URL=postgres://user:password@localhost:5432/jejakku
```

---

## Menjalankan & Menguji

```powershell
# Development
cargo run

# Build produksi
cargo build --release

# Menjalankan integration test
cargo test
```

## Pengujian Integrasi PostgreSQL
1. Isi `DATABASE_URL` pada file `backend/.env` (sudah diabaikan oleh `.gitignore`), misalnya dari Heroku Postgres, Neon, atau Supabase:
   ```env
   DATABASE_URL=postgres://user:password@host:5432/dbname
   ```
   *(Atau gunakan `TEST_DATABASE_URL` jika ingin memisahkan database uji.)*
2. Jalankan suite integrasi PostgreSQL (non-destruktif; membuat akun/kendaraan uji sementara dan otomatis menghapusnya kembali):
   ```powershell
   cargo test --test postgres_tests -- --nocapture
   ```
   Jika `DATABASE_URL` belum diisi, test ini otomatis dilewati (`SKIPPED`) sehingga `cargo test` offline tetap hijau.

Server aktif di `http://localhost:3000` (UI demo di `http://localhost:3000/demo/`, health check di `http://localhost:3000/api/health`).

---

## Deploy ke Heroku

### Opsi 1 (Direkomendasikan): Heroku Container Stack (Auto-Deploy dari GitHub)
File `heroku.yml` di **root repository** sudah mengarah ke `backend/Dockerfile`, sehingga Heroku bisa build & auto-deploy langsung dari GitHub:
1. Buat app baru di Heroku Dashboard, lalu atur stack ke `container` (wajib untuk `heroku.yml`):
   ```powershell
   heroku stack:set container -a <NAMA_APP_HEROKU>
   ```
2. Pasang add-on **Heroku Postgres** (`DATABASE_URL` otomatis disetel) dan set `JWT_SECRET`:
   ```powershell
   heroku addons:create heroku-postgresql:essential-0 -a <NAMA_APP_HEROKU>
   heroku config:set JWT_SECRET="<SECRET_KUAT_ANDA>" -a <NAMA_APP_HEROKU>
   ```
   *(Lewati `addons:create` jika PostgreSQL sudah terpasang di tab **Resources**.)*
3. Di tab **Deploy → GitHub**, hubungkan repository **`JEJAKKU-rust`**, lalu klik **Deploy Branch (`main`)** (opsional: aktifkan *Automatic Deploys*).
   *(Atau lewat CLI dari root repo: `git remote add heroku https://git.heroku.com/<NAMA_APP_HEROKU>.git` lalu `git push heroku main`.)*

### Opsi 2 (Alternatif): Buildpack Rust (`RustConfig` + `Procfile`)
```powershell
heroku buildpacks:set emk/heroku-buildpack-rust -a <NAMA_APP_HEROKU>
heroku config:set JWT_SECRET="<SECRET_KUAT_ANDA>" -a <NAMA_APP_HEROKU>
git subtree push --prefix backend heroku main
```

### Verifikasi Setelah Deploy
- Cek `GET https://<NAMA_APP_HEROKU>.herokuapp.com/api/health` — pastikan `"status": "ok"` dan `"storage": "postgresql"`.
- Jika memakai app Heroku **baru**, perbarui base URL di aplikasi Flutter (`lib/services/api_service.dart`) dan layanan Android (`AlertMonitorService.kt`) agar mengarah ke URL Heroku baru.

---

## Koneksi dari Flutter

| Platform Pengujian Flutter | Base URL |
| :--- | :--- |
| **Flutter Web** | `http://localhost:3000` |
| **Android Emulator** | `http://10.0.2.2:3000` |
| **iOS Simulator** | `http://localhost:3000` |
| **HP Fisik (WiFi / USB)** | `http://<IP-LAPTOP-ANDA>:3000` |

---

## Ringkasan Endpoint API

- **Health**: `GET /api/health`
- **Auth**:
  - `POST /api/auth/login`
  - `POST /api/auth/register`
- **Vehicles**:
  - `GET /api/vehicles`
  - `POST /api/vehicles`
  - `GET /api/vehicles/:id`
  - `DELETE /api/vehicles/:id`
  - `DELETE /api/vehicles/:id/history`
- **Kontrol IoT ESP32**:
  - `POST /api/vehicles/:id/buzzer-off`
  - `POST /api/vehicles/:id/buzzer-test`
  - `POST /api/vehicles/:id/find-bike`
  - `POST /api/vehicles/:id/parking-mode`
  - `POST /api/vehicles/:id/speed-limit`
  - `POST /api/vehicles/:id/reset-oil`
  - `POST /api/vehicles/:id/reset-odo`
  - `POST /api/vehicles/:id/reset-trip`
  - `POST /api/vehicles/:id/simulate-oil`
  - `POST /api/vehicles/:id/shake-sensitivity`
  - `POST /api/vehicles/:id/simulate-shake`
  - `POST /api/vehicles/:id/simulate-move`
- **Positions & Telemetri**:
  - `POST /api/positions`
  - `GET /api/positions/:vehicleId`
  - `GET /api/positions/:vehicleId/history?limit=200`

### Akun Demo Default
- **Username**: `aryacahyo`
- **Password**: `password123`
- **Email**: `arya@jejakku.com`
