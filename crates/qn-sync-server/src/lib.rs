//! The Quark Notes sync server.
//!
//! It is deliberately "dumb": a post office that orders, stores and relays
//! sealed envelopes. Every note update arrives already encrypted with a key
//! the server never sees, so a stolen database (or a curious operator)
//! learns only sizes, timing and which accounts share documents.
//!
//! Run it behind a TLS-terminating proxy (wss://); the payloads are
//! end-to-end encrypted either way, but TLS hides the metadata in transit.

mod conn;
mod hub;
mod limits;
mod pg;
mod repo;
mod watch;

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Weak};

use axum::Router;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

pub use limits::{Ceiling, Limits, Quotas, Rate, SMALL_ITEM};
pub use pg::PgRepo;
pub use repo::{
    Access, Appended, ClosedAccount, DOC_DELETED, DeletedAccount, Deletion, DeviceId, EnvelopeCaps,
    INBOX_FULL, MAX_DEVICES, MemRepo, Repo, RepoError, RepoResult, SENT_FULL, Settling,
    StoredEnvelope,
};
pub use watch::{AlertRules, log_filter};

pub(crate) struct Shared<R: Repo> {
    pub repo: R,
    pub hub: hub::Hub,
    /// Signed into every login, so a login for one server is useless on another.
    pub name: String,
    pub limiter: limits::Limiter,
    /// Each account's ceilings (phase 14, deliverable 1).
    pub quotas: Quotas,
    /// What each account sent today, against [`Quotas::daily`].
    pub budget: limits::DailyBudget,
    /// The security events and their alerts (phase 14, deliverable 7).
    pub watch: watch::Watch,
    client_ip_header: Option<String>,
}

/// How the server is set up beyond its storage and name.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Per-address ceilings.
    pub limits: Limits,
    /// Header that carries the client's real address, set by the proxy in
    /// front (`CF-Connecting-IP`, `X-Real-IP`). `None` = the TCP peer.
    /// When set and missing from a request, the request is refused: the
    /// limits would otherwise all fall on the proxy's address.
    pub client_ip_header: Option<String>,
    /// Per-account ceilings: storage, items and bytes a day.
    pub quotas: Quotas,
    /// Bytes all accounts together may keep before the server warns, once
    /// an hour, in its log (the disk alarm). `None` = no alarm.
    pub storage_alert: Option<u64>,
    /// How long a provisional document (an attached file still uploading,
    /// protocol 13) may go untouched before the server empties it and
    /// gives its space back (see [`Repo::reap`]). `None` = never.
    pub orphan_after: Option<std::time::Duration>,
    /// How often the server looks for such documents. `None`, or zero
    /// (which a timer cannot take), = once an hour.
    pub reap_every: Option<std::time::Duration>,
    /// When a burst of security events raises an alert (phase 14,
    /// deliverable 7).
    pub alerts: AlertRules,
}

/// How many provisional documents one look of the emptying pass reads at a
/// time.
const REAP_BATCH: u32 = 100;

/// The disk alarm: once an hour, warns in the log when every account's
/// documents together keep more than `alert` bytes, so whoever runs the
/// server grows the disk (or the ceilings come down) before it fills. Holds
/// the shared state only weakly, between looks, so it ends when the app is
/// dropped, even with other background tasks still running.
///
/// > Analogy: the gauge on a water tank. It does not stop anyone using
/// > water; it tells the caretaker to order more before it runs dry.
async fn storage_alarm<R: Repo>(shared: Weak<Shared<R>>, alert: u64) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60 * 60));
    loop {
        tick.tick().await;
        let Some(shared) = shared.upgrade() else {
            return;
        };
        match shared.repo.total_stored().await {
            Ok(total) if total > alert => tracing::warn!(
                total_bytes = total,
                alert_bytes = alert,
                "stored data passed the disk alarm; grow the disk or lower the ceilings"
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("disk alarm could not read the total stored: {e}"),
        }
    }
}

/// The emptying pass (protocol 13, phase 14 deliverable 1): every `every`,
/// empties the provisional documents nobody wrote to, or followed to send
/// to, for `after` (see [`Repo::reap`]): the pieces of an upload whose
/// device never came back. Holds the shared state only weakly, between
/// passes, so it ends when the app is dropped.
///
/// > Analogy: the coat check's monthly round. A ticket nobody touched for
/// > a month goes to lost and found; a coat whose owner still comes by,
/// > even to say "the rest is on its way", stays on its hook.
async fn reaper<R: Repo>(
    shared: Weak<Shared<R>>,
    after: std::time::Duration,
    every: std::time::Duration,
) {
    let mut tick = tokio::time::interval(every);
    loop {
        tick.tick().await;
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let after_ms = i64::try_from(after.as_millis()).unwrap_or(i64::MAX);
        let cutoff = repo::now().saturating_sub(after_ms);
        match reap_untouched(&shared, cutoff).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(
                documents = n,
                "emptied uploads left untouched; their space was given back"
            ),
            Err(e) => tracing::warn!("the emptying pass failed, tried again later: {e}"),
        }
    }
}

/// Empties every provisional document untouched since `cutoff`, each
/// under its document's turn (as a deletion takes it), so no push lands
/// half way, and tells whoever follows it. Returns how many were emptied.
async fn reap_untouched<R: Repo>(shared: &Shared<R>, cutoff: i64) -> RepoResult<usize> {
    let mut emptied = 0;
    loop {
        let due = shared.repo.provisional_before(cutoff, REAP_BATCH).await?;
        let full = due.len() as u32 == REAP_BATCH;
        let before = emptied;
        for doc in due {
            let hub = shared.hub.doc(doc);
            let turn = hub.lock.lock().await;
            if let Some(head) = shared.repo.reap(doc, cutoff).await? {
                let _ = hub.tx.send(hub::Live::Reaped { head });
                emptied += 1;
            }
            drop(turn);
            drop(hub);
            shared.hub.forget_if_idle(doc);
        }
        // A batch where nothing was emptied (each touched since it was
        // listed) would only be listed again.
        if !full || emptied == before {
            return Ok(emptied);
        }
    }
}

/// The account id written as 32 hex digits (as the server logs a deleted
/// account), or `None` if `text` is anything else.
pub fn account_from_hex(text: &str) -> Option<qn_sync_proto::AccountId> {
    let text = text.trim();
    if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut id = [0u8; 16];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(qn_sync_proto::Fixed(id))
}

/// Builds the HTTP app: `GET /v1/sync` (WebSocket) and `GET /health`.
///
/// Serve it with `into_make_service_with_connect_info::<SocketAddr>()`
/// (or set [`Options::client_ip_header`]): without a client address the
/// sync route answers 403, because the limits need one.
pub fn app<R: Repo>(repo: R, server_name: impl Into<String>) -> Router {
    app_with(repo, server_name, Options::default())
}

/// [`app`] with explicit [`Options`].
pub fn app_with<R: Repo>(repo: R, server_name: impl Into<String>, options: Options) -> Router {
    apps(repo, server_name, options).public
}

/// The server's two HTTP apps, sharing one state.
pub struct Apps {
    /// What clients reach: `GET /v1/sync` and `GET /health` (see [`app`]).
    pub public: Router,
    /// What only the internal network may reach: `GET /metrics` (the
    /// security counters, in the Prometheus text format) and `GET /health`.
    /// Serve it on its own address, never on the public one: the counters
    /// tell an attacker how far a probe has got.
    pub admin: Router,
}

/// Builds both apps (see [`Apps`]) from one state, with explicit [`Options`].
pub fn apps<R: Repo>(repo: R, server_name: impl Into<String>, options: Options) -> Apps {
    let shared = Arc::new(Shared {
        repo,
        hub: hub::Hub::default(),
        name: server_name.into(),
        limiter: limits::Limiter::new(options.limits),
        quotas: options.quotas,
        budget: limits::DailyBudget::new(options.quotas),
        watch: watch::Watch::new(options.alerts),
        client_ip_header: options
            .client_ip_header
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| !h.is_empty()),
    });
    if let Some(alert) = options.storage_alert {
        tokio::spawn(storage_alarm(Arc::downgrade(&shared), alert));
    }
    if let Some(after) = options.orphan_after {
        let every = options
            .reap_every
            .filter(|d| !d.is_zero())
            .unwrap_or(std::time::Duration::from_secs(60 * 60));
        tokio::spawn(reaper(Arc::downgrade(&shared), after, every));
    }
    let admin = Router::new()
        .route("/metrics", get(metrics::<R>))
        .route("/health", get(|| async { "ok" }))
        .with_state(shared.clone());
    let public = Router::new()
        .route("/v1/sync", get(ws_handler::<R>))
        .route("/health", get(|| async { "ok" }))
        .with_state(shared);
    Apps { public, admin }
}

/// The internal metrics page: the security counters (see `watch.rs`).
async fn metrics<R: Repo>(State(shared): State<Arc<Shared<R>>>) -> impl IntoResponse {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        shared.watch.metrics(),
    )
}

/// The client's address, from the configured header or the TCP peer.
/// `None` when it cannot be told.
struct ClientIp(Option<IpAddr>);

impl<R: Repo> FromRequestParts<Arc<Shared<R>>> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        shared: &Arc<Shared<R>>,
    ) -> Result<Self, Self::Rejection> {
        let ip = match &shared.client_ip_header {
            Some(name) => parts
                .headers
                // The header can come as several fields: the client may send
                // its own, and the proxy adds one after it. Only the last
                // field is the proxy's.
                .get_all(name.as_str())
                .iter()
                .next_back()
                .and_then(|v| v.to_str().ok())
                // X-Forwarded-For style lists: the client can write the
                // first entries itself; only the last one, appended by the
                // proxy we trust, is the address it actually saw.
                .and_then(|v| v.rsplit(',').next())
                .and_then(|v| v.trim().parse::<IpAddr>().ok()),
            None => parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|c| c.0.ip()),
        };
        Ok(ClientIp(ip))
    }
}

/// Accepts a WebSocket from a known client address that is under the rate limits,
/// and hands it to the connection loop; otherwise answers 403 or 429.
async fn ws_handler<R: Repo>(
    State(shared): State<Arc<Shared<R>>>,
    ClientIp(ip): ClientIp,
    ws: WebSocketUpgrade,
) -> Response {
    // Fail closed: no address, no way to apply the limits.
    let Some(ip) = ip else {
        tracing::warn!("refused a connection without a client address");
        return (StatusCode::FORBIDDEN, "client address unknown").into_response();
    };
    if shared.limiter.blocked(limits::Scope::FailedLogin, ip)
        || !shared.limiter.hit(limits::Scope::Connection, ip)
    {
        // Logged before a connection exists, so the line has no `conn`
        // number; the address and the event are what tell it apart.
        tracing::warn!(
            target: watch::LOG,
            %ip,
            event = watch::Event::RateLimited.name(),
            "connection refused by rate limit"
        );
        shared.watch.record(watch::Event::RateLimited);
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "too many attempts, try again later",
        )
            .into_response();
    }
    ws.max_message_size(qn_sync_proto::MAX_FRAME)
        .max_frame_size(qn_sync_proto::MAX_FRAME)
        .on_upgrade(move |socket| conn::run(socket, shared, ip))
}

#[cfg(test)]
mod tests {
    use super::account_from_hex;

    /// An id reads back from the way the server logs it; anything else is
    /// refused instead of deleting some other account.
    #[test]
    fn an_account_id_reads_from_its_hex() {
        let id = qn_sync_proto::Fixed([0xab; 16]);
        let logged: String = id.0.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(account_from_hex(&logged), Some(id));
        assert_eq!(
            account_from_hex(&format!(" {} ", logged.to_uppercase())),
            Some(id)
        );
        for bad in [
            "",
            "ab",
            &logged[1..],
            &format!("{logged}0"),
            &format!("{}zz", &logged[2..]),
        ] {
            assert_eq!(account_from_hex(bad), None, "{bad:?}");
        }
    }
}
