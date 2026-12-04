//! `qn-sync-server`: configuration from the environment.
//!
//! - `QN_BIND` (default `127.0.0.1:8787`)
//! - `QN_SERVER_NAME` (default `quark-notes`): signed into every login.
//! - `QN_DATABASE_URL`: Postgres or pgrust URL. Without it the server keeps
//!   everything in memory and loses it on restart.
//! - `QN_CLIENT_IP_HEADER`: header with the client's real address, set by
//!   the proxy in front (for example `CF-Connecting-IP`). Without it the
//!   server uses the TCP peer, which behind a proxy is the proxy itself.

use std::net::SocketAddr;

use qn_sync_server::{MemRepo, Options, PgRepo, app_with};

/// Starts the sync server: listens on `QN_BIND`, keeps data in Postgres when
/// `QN_DATABASE_URL` is set (and stops if it loses its claim on it) or in memory
/// otherwise, and shuts down on Ctrl-C.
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
    let options = Options {
        client_ip_header: std::env::var("QN_CLIENT_IP_HEADER").ok(),
        ..Options::default()
    };
    let router = match std::env::var("QN_DATABASE_URL") {
        Ok(url) => {
            let repo = PgRepo::connect(&url).await?;
            // Kept until the server stops (see `PgRepo::claim_sole_writer`).
            // If its session is lost, the claim is gone: another server
            // may take the database, so this one stops (its writes would
            // be refused once that happens anyway).
            let writer = repo.claim_sole_writer().await?;
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    if writer.lost() {
                        tracing::error!(
                            "lost the database session that keeps this server the only one writing; stopping"
                        );
                        std::process::exit(1);
                    }
                }
            });
            tracing::info!("storage: database");
            app_with(repo, name, options)
        }
        Err(_) => {
            tracing::warn!("QN_DATABASE_URL not set: keeping data in memory only");
            app_with(MemRepo::new(), name, options)
        }
    };
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
