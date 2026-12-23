use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use jejakku_backend::store::Store;
use jejakku_backend::{build_router, AppState};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3000);
    let jwt_secret = std::env::var("JWT_SECRET")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "jejakku_super_secret_jwt_key_2026".to_string());

    let store = match Store::from_env().await {
        Ok(s) => Arc::new(s),
        Err(err) => {
            eprintln!("Gagal menginisialisasi store: {:?}", err);
            std::process::exit(1);
        }
    };

    let storage_mode = store.mode();
    let state = Arc::new(AppState {
        store,
        jwt_secret,
        started_at: Instant::now(),
    });

    let public_dir = resolve_public_dir();
    let app = build_router(state, public_dir);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("Gagal bind ke {addr}: {err}");
            std::process::exit(1);
        }
    };

    println!("====================================================");
    println!(" JEJAKKU (DEMO) Rust Backend running on port {port} ({storage_mode})");
    println!(" Laptop URL : http://localhost:{port}/demo/");
    println!(" API Health : http://localhost:{port}/api/health");
    println!(" ESP32 POST : http://<IP-LAPTOP>:{port}/api/positions");
    println!("====================================================");

    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("Gagal menjalankan server: {err}");
        std::process::exit(1);
    }
}

fn resolve_public_dir() -> PathBuf {
    let cwd_public = PathBuf::from("public");
    if cwd_public.is_dir() {
        return cwd_public;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public")
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    println!("\nShutting down JEJAKKU Rust Backend...");
}
