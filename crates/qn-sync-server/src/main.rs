//! `qn-sync-server`: configuration from the environment.
//!
//! - `QN_BIND` (default `127.0.0.1:8787`)
//! - `QN_SERVER_NAME` (default `quark-notes`): signed into every login.
//! - `QN_DATABASE_URL`: Postgres or pgrust URL. Without it the server keeps
//!   everything in memory and loses it on restart.

use qn_sync_server::{MemRepo, PgRepo, app};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let bind = std::env::var("QN_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let name = std::env::var("QN_SERVER_NAME").unwrap_or_else(|_| "quark-notes".into());
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind} as {name:?}");
    let router = match std::env::var("QN_DATABASE_URL") {
        Ok(url) => {
            let repo = PgRepo::connect(&url).await?;
            tracing::info!("storage: database");
            app(repo, name)
        }
        Err(_) => {
            tracing::warn!("QN_DATABASE_URL not set: keeping data in memory only");
            app(MemRepo::new(), name)
        }
    };
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
