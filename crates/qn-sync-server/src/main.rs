//! `qn-sync-server`: configuration from the environment.
//!
//! - `QN_BIND` (default `127.0.0.1:8787`)
//! - `QN_SERVER_NAME` (default `quark-notes`): signed into every login.
//! - `QN_DATABASE_URL`: Postgres or pgrust URL. Without it the server keeps
//!   everything in memory and loses it on restart.
//! - `QN_CLIENT_IP_HEADER`: header with the client's real address, set by
//!   the proxy in front (for example `CF-Connecting-IP`). Without it the
//!   server uses the TCP peer, which behind a proxy is the proxy itself.
//! - `QN_QUOTA_STORAGE_MIB`, `QN_QUOTA_ITEMS`, `QN_QUOTA_DAILY_MIB`: each
//!   account's ceilings (defaults 5 GiB, 1,000,000 items, 2 GiB a day).
//!   The server refuses to start with storage or the day below 16 MiB (the
//!   largest item it accepts) or with 0 items: an item that can never fit
//!   would be refused for ever, and the device would retry it for ever.
//! - `QN_STORAGE_ALERT_GIB` (default 50, `0` = off): the server warns in its
//!   log, once an hour, when all accounts together keep more than this.
//! - `QN_ORPHAN_DAYS` (default 30, `0` = off): an attached file whose
//!   upload stopped half way, untouched for this many days, is emptied and
//!   its space given back to the account (the device sends it again if it
//!   comes back).
//! - `QN_ADMIN_BIND` (default off): an address for the internal page with
//!   the security counters (`GET /metrics`, Prometheus text) and a health
//!   check. Bind it to the internal network only (for example
//!   `10.0.0.5:9787`, or a port the container does not publish), never to
//!   the public address: the counters tell an attacker how far a probe has
//!   got. Alerts themselves are log lines with target `qn_security::alert`,
//!   and every security event a line with target `qn_security` (see
//!   `docs/ROTEIRO-DE-INCIDENTE.md`).
//!
//! `qn-sync-server apagar-contas <id>...` deletes accounts again after a
//! backup taken before their deletion was restored (each id as the 32 hex
//! digits the server logged with `event="account_deleted"`): it needs
//! `QN_DATABASE_URL`, runs with the server stopped, and says what it did.

use std::net::SocketAddr;

use qn_sync_server::{Apps, MemRepo, Options, PgRepo, Quotas, Repo, apps};

/// A whole number from environment variable `name`, or `None` when it is
/// missing; a value that is not a number stops the server with a clear
/// message instead of silently using the default.
fn env_number(name: &str) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    match std::env::var(name) {
        Ok(v) => {
            Ok(Some(v.trim().parse().map_err(|_| {
                format!("{name} must be a whole number, got {v:?}")
            })?))
        }
        Err(_) => Ok(None),
    }
}

/// The ceilings from `QN_QUOTA_*`, each falling back to its default, and
/// checked so that the largest item fits (see [`Quotas::check`]).
fn quotas_from_env() -> Result<Quotas, Box<dyn std::error::Error>> {
    const MIB: u64 = 1024 * 1024;
    let mut q = Quotas::default();
    if let Some(n) = env_number("QN_QUOTA_STORAGE_MIB")? {
        q.stored = n.saturating_mul(MIB);
    }
    if let Some(n) = env_number("QN_QUOTA_ITEMS")? {
        q.items = n;
    }
    if let Some(n) = env_number("QN_QUOTA_DAILY_MIB")? {
        q.daily = n.saturating_mul(MIB);
    }
    q.check()?;
    Ok(q)
}

/// Deletes again each account named in `ids` (32 hex digits each), as a
/// deletion from the app does (see `Repo::delete_account`): for a backup
/// restored from before those deletions. Takes the database as its only
/// writer before anything else (migrations included), so beside a server
/// it refuses without touching the database.
async fn delete_accounts_again(ids: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let accounts = ids
        .iter()
        .map(|id| {
            qn_sync_server::account_from_hex(id)
                .ok_or_else(|| format!("not an account id (32 hex digits): {id:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let url = std::env::var("QN_DATABASE_URL").map_err(|_| "QN_DATABASE_URL is not set")?;
    let (repo, _writer) = PgRepo::connect_for_maintenance(&url).await?;
    for (id, account) in ids.iter().zip(accounts) {
        match repo.delete_account(account).await? {
            Some(d) => println!(
                "{id}: deleted ({} documents, {} devices, {} envelopes)",
                d.closed.docs.len(),
                d.closed.devices.len(),
                d.envelopes
            ),
            None => println!("{id}: already deleted, nothing to do"),
        }
    }
    Ok(())
}

/// Starts the sync server: listens on `QN_BIND`, keeps data in Postgres when
/// `QN_DATABASE_URL` is set (and stops if it loses its claim on it) or in memory
/// otherwise, and shuts down on Ctrl-C.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The arguments only choose to run `apagar-contas` instead of the
    // server (the program's own path, `args[0]`, is never read): whoever can
    // start the program with them already holds `QN_DATABASE_URL`, so they
    // grant nothing.
    // nosemgrep: rust.lang.security.args.args
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some((first, ids)) = args.split_first()
        && first == "apagar-contas"
    {
        return delete_accounts_again(ids).await;
    }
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
        quotas: quotas_from_env()?,
        storage_alert: match env_number("QN_STORAGE_ALERT_GIB")?.unwrap_or(50) {
            0 => None,
            gib => Some(gib.saturating_mul(1024 * 1024 * 1024)),
        },
        orphan_after: match env_number("QN_ORPHAN_DAYS")?.unwrap_or(30) {
            0 => None,
            days => Some(std::time::Duration::from_secs(
                days.saturating_mul(24 * 60 * 60),
            )),
        },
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
            apps(repo, name, options)
        }
        Err(_) => {
            tracing::warn!("QN_DATABASE_URL not set: keeping data in memory only");
            apps(MemRepo::new(), name, options)
        }
    };
    let Apps { public, admin } = router;
    // Off when missing or blank, so `QN_ADMIN_BIND=` in an env file turns
    // the page off instead of stopping the server on a bad address.
    if let Some(admin_bind) = std::env::var("QN_ADMIN_BIND")
        .ok()
        .filter(|v| !v.trim().is_empty())
    {
        let admin_listener = tokio::net::TcpListener::bind(&admin_bind).await?;
        tracing::info!("internal metrics on {admin_bind}; keep it off the public network");
        tokio::spawn(async move {
            if let Err(e) = axum::serve(admin_listener, admin).await {
                tracing::error!("the internal metrics page stopped: {e}");
            }
        });
    }
    axum::serve(
        listener,
        public.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
