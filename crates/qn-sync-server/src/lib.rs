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
mod pg;
mod repo;

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::response::Response;
use axum::routing::get;

pub use pg::PgRepo;
pub use repo::{Access, Appended, DeviceId, MemRepo, Repo, RepoError, RepoResult, StoredEnvelope};

pub(crate) struct Shared<R: Repo> {
    pub repo: R,
    pub hub: hub::Hub,
    /// Signed into every login, so a login for one server is useless on another.
    pub name: String,
}

/// Builds the HTTP app: `GET /v1/sync` (WebSocket) and `GET /health`.
pub fn app<R: Repo>(repo: R, server_name: impl Into<String>) -> Router {
    let shared = Arc::new(Shared {
        repo,
        hub: hub::Hub::default(),
        name: server_name.into(),
    });
    Router::new()
        .route("/v1/sync", get(ws_handler::<R>))
        .route("/health", get(|| async { "ok" }))
        .with_state(shared)
}

async fn ws_handler<R: Repo>(
    State(shared): State<Arc<Shared<R>>>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.max_message_size(qn_sync_proto::MAX_FRAME)
        .max_frame_size(qn_sync_proto::MAX_FRAME)
        .on_upgrade(move |socket| conn::run(socket, shared))
}
