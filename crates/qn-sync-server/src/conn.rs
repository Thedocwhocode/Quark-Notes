//! One WebSocket connection, from challenge to close.
//!
//! The flow is a doorman followed by a mail room: before login the
//! connection may only fetch a header (to link a device), answer the
//! challenge, or ping. After login it can subscribe to documents it owns or
//! was granted, push updates, manage members and pass share envelopes.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{Sink, SinkExt, StreamExt};
use qn_crypto::{DsaKey, KemCard, PublicIdentity};
use qn_sync_proto::{
    AccountId, Auth, ClientMsg, DocId, ErrorCode, Fixed, Item, ItemKind, MANIFEST_SALT, MAX_BASE,
    MAX_DELETE_RECEIPT, MAX_FRAME, MAX_KEM_CARD, MAX_SMALL_BLOB, MAX_UPDATE, OTHER_ACCOUNT_CLOSED,
    OWN_ACCOUNT_CLOSED, OWN_ACCOUNT_DELETED, PQ_SIGNATURE_REQUIRED, PROTOCOL_VERSION, QuotaLimit,
    Role, ServerMsg, Sub, SubIntent, UpdateId, Usage, account_close_bytes, account_delete_bytes,
    account_id, auth_transcript, decode, device_cert_bytes, device_revoke_bytes, doc_id, encode,
    key_epoch_version, sealed_key_version,
};
use serde_bytes::ByteBuf;
use tokio::sync::{Notify, broadcast, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::Shared;
use crate::hub::{DocHub, Live};
use crate::limits::Scope;
use crate::repo::{
    Access, DOC_DELETED, DeletedAccount, Deletion, DeviceId, EnvelopeCaps, INBOX_FULL, Repo,
    RepoError, SENT_FULL, Settling,
};
use crate::watch::{self, Event};

/// A client that says nothing for this long is gone (clients ping every 30 s).
/// It also bounds how long one message may take to arrive: the wait covers
/// the whole message, so a client that sends a frame a byte at a time is cut
/// off after this long too.
const IDLE: Duration = Duration::from_secs(90);
/// The most server work one message may cost (phase 14 deliverable 3):
/// reading and writing the repository and checking signatures. Time spent
/// waiting for the client to take what is sent back does not count, and a
/// subscription to many documents starts the count again for each one
/// (see [`Budget`]). A message past it closes the connection; the client
/// reconnects and carries on from its cursors.
const WORK_LIMIT: Duration = Duration::from_secs(30);
/// How long the client may take to accept one frame before the server
/// gives up on it. Generous (a 16 MiB frame at about 55 KB/s), so only a
/// client that stops reading is cut off, and the server never keeps
/// writing to one forever.
const SEND_STALL: Duration = Duration::from_secs(300);
const PAGE: u32 = 500;
const MAX_SUBSCRIPTIONS: usize = 10_000;
const MAX_HEADER_FETCHES: u32 = 3;
/// How many envelopes may wait: 1 000 per recipient, and 512 MiB per
/// sender over all recipients (some 16 000 invites of 32 KiB), so one
/// account cannot fill the disk by spreading envelopes over many inboxes.
const ENVELOPE_CAPS: EnvelopeCaps = EnvelopeCaps {
    inbox: 1_000,
    sent_bytes: 512 * 1024 * 1024,
};
const MAX_STRIKES: u32 = 5;
/// What one catch-up message may carry in items' data, so the frame stays
/// under [`MAX_FRAME`]: an attachment's pieces are a megabyte each, and a
/// page of them in one message could never be sent.
const FRAME_BUDGET: usize = MAX_FRAME - 64 * 1024;
/// What an item costs in a frame besides its data (sequence, kind, the
/// byte string's header), counted generously.
const ITEM_COST: usize = 64;

/// What a request needs on a document.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    Read,
    Write,
    Owner,
}

enum Out {
    Msg(ServerMsg),
    Close,
}

type Tx = mpsc::Sender<Out>;

enum Phase {
    Fresh {
        nonce: [u8; 32],
    },
    Ready {
        account: AccountId,
        device: DeviceId,
    },
}

/// Ends the connection (the client reconnects and catches up).
struct Fatal;

/// The first four bytes of an id (an account, a document), in hex: enough
/// to tell them apart in the server's log without writing whole ids there.
fn short_id(id: &[u8]) -> String {
    id.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

impl From<RepoError> for Fatal {
    fn from(e: RepoError) -> Self {
        tracing::error!("repository error: {e}");
        Fatal
    }
}

/// Numbers each connection, so a live notice can say which one caused it.
static NEXT_CONN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

struct Conn<R: Repo> {
    /// This connection's number (see [`NEXT_CONN`]).
    id: u64,
    shared: Arc<Shared<R>>,
    ip: IpAddr,
    tx: Tx,
    phase: Phase,
    forwarders: HashMap<DocId, JoinHandle<()>>,
    inbox: Option<JoinHandle<()>>,
    header_fetches: u32,
    strikes: u32,
    /// The server work spent on the message being handled ([`WORK_LIMIT`]).
    budget: Arc<Budget>,
}

/// What one message has cost the server so far (phase 14 deliverable 3).
///
/// It keeps the moment the count started; the work spent is the time since
/// then, less any wait for the client. A wait for the client to take a
/// reply stops the count while it lasts and then moves the start forward by
/// it, so a slow reader is not taken for slow work; a new unit of work (the
/// next document of a subscription) moves the start to now.
///
/// A step that changes stored state and then tells the live connections
/// about it (store an edit, then hand it to the other devices) holds the
/// budget ([`Budget::hold`]) while it runs: the limit then waits for it to
/// end, so it is never cut between the write and the news of it.
///
/// > Analogy: a chess clock that runs while the server thinks and stops
/// > while it waits on the other player; a move already started is played
/// > to the end before the flag falls.
struct Budget {
    clock: Mutex<Clock>,
    /// Told when the last [`Hold`] ends.
    released: Notify,
}

/// The [`Budget`]'s state: when the count started, when the wait for the
/// client under way (if any) began, and how many steps hold it.
struct Clock {
    since: Instant,
    waiting: Option<Instant>,
    held: u32,
}

/// A step that must finish once begun ([`Budget::hold`]); ends when dropped.
struct Hold(Arc<Budget>);

impl Drop for Hold {
    /// The step is over: the last one to end lets a limit already past
    /// take effect.
    fn drop(&mut self) {
        let free = {
            let mut clock = self.0.clock();
            clock.held = clock.held.saturating_sub(1);
            clock.held == 0
        };
        if free {
            self.0.released.notify_waiters();
        }
    }
}

impl Budget {
    /// A count that starts now.
    fn new() -> Self {
        Self {
            clock: Mutex::new(Clock {
                since: Instant::now(),
                waiting: None,
                held: 0,
            }),
            released: Notify::new(),
        }
    }

    /// The clock (a poisoned lock still holds a time).
    fn clock(&self) -> std::sync::MutexGuard<'_, Clock> {
        self.clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Starts the count again, for a new message or a new unit of work.
    fn restart(&self) {
        let mut clock = self.clock();
        clock.since = Instant::now();
        clock.waiting = None;
    }

    /// Starts a step that must finish once begun: until the [`Hold`] is
    /// dropped, [`within`] does not stop the work, even past its limit.
    fn hold(self: &Arc<Self>) -> Hold {
        self.clock().held += 1;
        Hold(self.clone())
    }

    /// Whether a step that must finish is under way.
    fn held(&self) -> bool {
        self.clock().held > 0
    }

    /// A wait for the client begins: the count stops.
    fn wait_begins(&self) {
        self.clock().waiting = Some(Instant::now());
    }

    /// The wait for the client is over: it is left out of the count.
    fn wait_ends(&self) {
        let mut clock = self.clock();
        if let Some(began) = clock.waiting.take() {
            clock.since += began.elapsed();
        }
    }

    /// The server work spent since the count started.
    fn spent(&self) -> Duration {
        let clock = self.clock();
        match clock.waiting {
            Some(began) => began.saturating_duration_since(clock.since),
            None => clock.since.elapsed(),
        }
    }
}

/// Runs `work` until it ends, or until it has cost the server `limit` by
/// `budget` (which `work` keeps up to date): `None` then, and `work` is
/// dropped. Checked when the time left would run out, so a count stopped
/// or moved forward meanwhile only gives `work` longer. A step that holds
/// the budget ([`Budget::hold`]) is let finish first, so `work` is only
/// ever dropped between such steps.
async fn within<F: std::future::Future>(
    work: F,
    budget: &Budget,
    limit: Duration,
) -> Option<F::Output> {
    tokio::pin!(work);
    loop {
        if let Some(left) = limit
            .checked_sub(budget.spent())
            .filter(|left| !left.is_zero())
        {
            tokio::select! {
                out = &mut work => return Some(out),
                () = tokio::time::sleep(left) => {}
            }
            continue;
        }
        // Out of time. Listen before looking, so a step that ends between
        // the look and the wait is not missed.
        let released = budget.released.notified();
        tokio::pin!(released);
        released.as_mut().enable();
        if !budget.held() {
            return None;
        }
        tokio::select! {
            out = &mut work => return Some(out),
            () = released => {}
        }
    }
}

/// Writes what the connection queues to the client until it closes, the
/// client goes, or the client takes more than `stall` to accept one frame.
async fn write_out<S>(mut sink: S, mut rx: mpsc::Receiver<Out>, stall: Duration)
where
    S: Sink<Message> + Unpin,
{
    while let Some(out) = rx.recv().await {
        match out {
            Out::Msg(m) => {
                let Ok(bytes) = encode(&m) else { break };
                let sent = tokio::time::timeout(stall, sink.send(Message::Binary(bytes.into())));
                if !matches!(sent.await, Ok(Ok(()))) {
                    break;
                }
            }
            Out::Close => break,
        }
    }
    // A sink that stopped taking frames may not take the close either.
    let _ = tokio::time::timeout(stall, sink.close()).await;
}

/// One client's connection: sends the login challenge, then reads and handles binary
/// frames until the client goes, stays idle too long or makes `MAX_STRIKES` mistakes.
/// Its forwarders stop with it.
pub(crate) async fn run<R: Repo>(socket: WebSocket, shared: Arc<Shared<R>>, ip: IpAddr) {
    let (sink, mut stream) = socket.split();
    let (tx, rx) = mpsc::channel::<Out>(1024);

    let writer = tokio::spawn(write_out(sink, rx, SEND_STALL));

    let mut nonce = [0u8; 32];
    if getrandom::fill(&mut nonce).is_err() {
        return;
    }
    let mut conn = Conn {
        id: NEXT_CONN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        shared: shared.clone(),
        ip,
        tx: tx.clone(),
        phase: Phase::Fresh { nonce },
        forwarders: HashMap::new(),
        inbox: None,
        header_fetches: 0,
        strikes: 0,
        budget: Arc::new(Budget::new()),
    };
    let hello = ServerMsg::Challenge {
        protocol: PROTOCOL_VERSION,
        server_name: shared.name.clone(),
        nonce: Fixed(nonce),
    };
    // Why the server closed the connection, when it was the client's fault
    // or the work limit (a security event); `None` when the client left,
    // went idle or the connection simply ended.
    let mut by_error: Option<&'static str> = None;
    if tx.send(Out::Msg(hello)).await.is_ok() {
        loop {
            let frame = match tokio::time::timeout(IDLE, stream.next()).await {
                Ok(Some(Ok(f))) => f,
                _ => break,
            };
            let bytes = match frame {
                Message::Binary(b) => b,
                Message::Close(_) => break,
                Message::Ping(_) | Message::Pong(_) => continue,
                Message::Text(_) => {
                    conn.error(ErrorCode::BadRequest, "binary frames only", None)
                        .await;
                    by_error = Some("the client sent a text frame");
                    break;
                }
            };
            let msg = match decode::<ClientMsg>(&bytes) {
                Ok(m) => m,
                Err(e) => {
                    conn.error(ErrorCode::BadRequest, &e.to_string(), None)
                        .await;
                    by_error = Some("the client sent a frame that does not decode");
                    break;
                }
            };
            let budget = conn.budget.clone();
            budget.restart();
            let strikes_before = conn.strikes;
            match within(conn.handle(msg), &budget, WORK_LIMIT).await {
                Some(Ok(())) if conn.strikes < MAX_STRIKES => {}
                Some(_) => {
                    // An end with no new mistake is the client gone or a
                    // storage error (logged on its own), not the client's
                    // fault.
                    if conn.strikes >= MAX_STRIKES {
                        by_error = Some("the client made too many mistakes");
                    } else if conn.strikes > strikes_before {
                        by_error = Some("the server refused a request and closed");
                    }
                    break;
                }
                None => {
                    by_error = Some("a message cost the server more than the work limit (30 s)");
                    break;
                }
            }
        }
    }
    if let Some(why) = by_error {
        conn.security(Event::ClosedByError, why);
    }
    for (_, h) in conn.forwarders.drain() {
        h.abort();
    }
    if let Some(h) = conn.inbox.take() {
        h.abort();
    }
    let _ = tx.send(Out::Close).await;
    drop(tx);
    drop(conn);
    let _ = writer.await;
    shared.hub.sweep();
}

/// The words that tell a device its own account ended: deleted (protocol
/// 23; a deleted account keeps no identity) or closed by a change of keys,
/// which another device can join. Read when it is said, so a device of a
/// deleted account is never sent to join a new one that does not exist.
async fn own_closed_words<R: Repo>(repo: &R, account: AccountId) -> &'static str {
    match repo.identity(account).await {
        Ok(None) => OWN_ACCOUNT_DELETED,
        _ => OWN_ACCOUNT_CLOSED,
    }
}

impl<R: Repo> Conn<R> {
    /// Queues a message to the client; `Fatal` once the connection is gone.
    /// A wait for room in the queue (a client slow to read) is left out of
    /// the message's [`Budget`].
    async fn send(&self, m: ServerMsg) -> Result<(), Fatal> {
        self.budget.wait_begins();
        let sent = self.tx.send(Out::Msg(m)).await;
        self.budget.wait_ends();
        sent.map_err(|_| Fatal)
    }

    /// Writes a security event to the security log, with the connection's
    /// number, the client's address and why, never anything the client
    /// sent, and counts it towards the alerts (see `watch.rs`).
    fn security(&self, event: Event, why: &str) {
        tracing::warn!(
            target: watch::LOG,
            conn = self.id,
            ip = %self.ip,
            event = event.name(),
            "{why}"
        );
        self.shared.watch.record(event);
    }

    /// Ends this connection's account after its signed request: closes it
    /// (an identity move, `forget` false) or deletes it with what the
    /// server keeps of it (`forget` true, protocol 23), tells every member
    /// of its documents and its other devices, answers, and ends the
    /// session.
    async fn end_account(&mut self, account: AccountId, forget: bool) -> Result<(), Fatal> {
        // Each owned document's turn is held while it is deleted, so
        // no append, grant or envelope of a member lands half way;
        // taken in id order, like nobody else holds two at once.
        let hubs: Vec<(DocId, Arc<DocHub>)> = self
            .shared
            .repo
            .owned_docs(account)
            .await?
            .into_iter()
            .map(|d| (d, self.shared.hub.doc(d)))
            .collect();
        // Closing and telling every member and device go together.
        let _hold = self.budget.hold();
        let mut turns = Vec::with_capacity(hubs.len());
        for (_, h) in &hubs {
            turns.push(h.lock.lock().await);
        }
        let ended = if forget {
            self.shared.repo.delete_account(account).await?
        } else {
            self.shared
                .repo
                .close_account(account)
                .await?
                .map(|closed| DeletedAccount {
                    closed,
                    envelopes: 0,
                })
        };
        let Some(DeletedAccount { closed, envelopes }) = ended else {
            drop(turns);
            self.own_account_closed(account, None).await;
            return Err(Fatal);
        };
        // Members still following a deleted document keep their
        // copy, read-only, as after any removal.
        for (doc, members) in &closed.docs {
            let hub = match hubs.iter().find(|(d, _)| d == doc) {
                Some((_, h)) => h.clone(),
                None => self.shared.hub.doc(*doc),
            };
            *hub.key_version
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            for m in members {
                let _ = hub.tx.send(Live::Revoked(*m));
            }
        }
        drop(turns);
        // Every other session of the account ends, before the answer and
        // whatever becomes of it (CodeRabbit on PR 169): a session that
        // lives on keeps following other people's notes. That includes a
        // second session of this same device, so this session's own
        // listener goes first: it would hear its device too and answer
        // after the reply below.
        if let Some(inbox) = self.inbox.take() {
            inbox.abort();
        }
        for d in &closed.devices {
            let _ = self.shared.hub.account(account).send(*d);
        }
        let answered = if forget {
            // The id, for whoever restores a backup taken before now: the
            // account it names has to be deleted again (see the incident
            // runbook). Nothing else about it is kept. Its own target is
            // always written, whatever `RUST_LOG` says (see
            // `watch::log_filter`).
            let id: String = account.0.iter().map(|b| format!("{b:02x}")).collect();
            tracing::info!(
                target: watch::DELETED_LOG,
                event = "account_deleted",
                account = %id,
                "an account was deleted"
            );
            self.send(ServerMsg::AccountDeleted {
                docs: closed.docs.len() as u64,
                devices: closed.devices.len() as u64,
                envelopes,
            })
            .await
        } else {
            tracing::info!("an account was closed");
            self.send(ServerMsg::AccountClosed).await
        };
        answered?;
        Err(Fatal)
    }

    /// Tells this device its own account ended, in the words
    /// [`own_closed_words`] picks.
    async fn own_account_closed(&mut self, account: AccountId, doc: Option<DocId>) {
        let words = own_closed_words(&self.shared.repo, account).await;
        self.error(ErrorCode::AccountClosed, words, doc).await;
    }

    /// Sends the client an error and counts a strike against the connection.
    async fn error(&mut self, code: ErrorCode, message: &str, doc: Option<DocId>) {
        self.strikes += 1;
        let _ = self
            .send(ServerMsg::Error {
                code,
                message: message.into(),
                doc,
            })
            .await;
    }

    /// Answers one message: ping and header fetches need no login, `Auth` logs in, and
    /// everything else waits for it.
    async fn handle(&mut self, msg: ClientMsg) -> Result<(), Fatal> {
        match msg {
            ClientMsg::Ping => self.send(ServerMsg::Pong).await,
            ClientMsg::FetchHeader { lookup } => {
                self.header_fetches += 1;
                if self.header_fetches > MAX_HEADER_FETCHES
                    || !self.shared.limiter.hit(Scope::HeaderFetch, self.ip)
                {
                    self.security(Event::RateLimited, "too many link lookups");
                    self.error(ErrorCode::Forbidden, "too many header requests", None)
                        .await;
                    return Err(Fatal);
                }
                let blob = self.shared.repo.header(lookup).await?;
                self.send(ServerMsg::Header {
                    blob: blob.map(ByteBuf::from),
                })
                .await
            }
            ClientMsg::Auth(auth) => self.auth(auth).await,
            other => {
                let Phase::Ready { account, device } = self.phase else {
                    self.error(ErrorCode::Unauthenticated, "log in first", None)
                        .await;
                    return Ok(());
                };
                self.authed(account, device, other).await
            }
        }
    }

    /// Logs in: checks the device certificate and the signed challenge, limits new
    /// accounts per address, registers the device (refused if revoked), then sends what
    /// waits in the inbox and forwards new envelopes until the device is revoked.
    async fn auth(&mut self, a: Auth) -> Result<(), Fatal> {
        let Phase::Fresh { nonce } = self.phase else {
            self.error(ErrorCode::BadRequest, "already logged in", None)
                .await;
            return Ok(());
        };
        let account = account_id(&a.identity_x25519.0, &a.identity_ed25519.0);
        let verified = (|| {
            let id_key = VerifyingKey::from_bytes(&a.identity_ed25519.0).ok()?;
            id_key
                .verify_strict(
                    &device_cert_bytes(&account, &a.device.0),
                    &Signature::from_bytes(&a.cert.0),
                )
                .ok()?;
            let dev_key = VerifyingKey::from_bytes(&a.device.0).ok()?;
            let transcript = auth_transcript(
                &self.shared.name,
                &nonce,
                &a.client_nonce.0,
                &account,
                &a.device.0,
            );
            dev_key
                .verify_strict(&transcript, &Signature::from_bytes(&a.signature.0))
                .ok()
        })();
        if verified.is_none() {
            self.shared.limiter.hit(Scope::FailedLogin, self.ip);
            self.security(Event::LoginRefused, "login failed the signature check");
            self.error(ErrorCode::AuthFailed, "signature check failed", None)
                .await;
            return Err(Fatal);
        }
        // Protocol 9: once the account's ML-DSA-87 key is pinned, the
        // device certificate needs its ML-DSA signature too, so a forged
        // Ed25519 key alone no longer logs in. Checked only after the
        // Ed25519 certificate held, so a stranger cannot make the server
        // spend an ML-DSA check (or a pin) on someone else's account.
        // A card stored before protocol 9 is pinned by the first login
        // that brings an ML-DSA certificate (an app of today), not by one
        // without: that one may be an app's close record from before
        // v0.9.54, which could never sign, and pinning under it would
        // leave that old account open for good.
        let public = PublicIdentity {
            x25519: a.identity_x25519.0,
            ed25519: a.identity_ed25519.0,
        };
        let pin_from = (!a.cert_pq.is_empty()).then_some(&public);
        let dsa = self.pinned_dsa(account, pin_from).await?;
        let cert = device_cert_bytes(&account, &a.device.0);
        if !pq_signed(dsa.as_ref(), &cert, &a.cert_pq) {
            self.shared.limiter.hit(Scope::FailedLogin, self.ip);
            self.security(
                Event::LoginRefused,
                "login lacked the ML-DSA-87 certificate",
            );
            self.error(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED, None)
                .await;
            return Err(Fatal);
        }
        // A new account is state that someone else pays to keep: cap how
        // many one address can mint.
        if !self.shared.repo.account_exists(account).await?
            && !self.shared.limiter.hit(Scope::NewAccount, self.ip)
        {
            self.security(Event::RateLimited, "new account refused by rate limit");
            self.error(
                ErrorCode::Forbidden,
                "too many new accounts from this address, try again later",
                None,
            )
            .await;
            return Err(Fatal);
        }
        // Listen for revocations of this account's devices before checking
        // ours: one that commits before the check shows in its answer, one
        // that commits after it reaches this receiver.
        let mut revoked = self.shared.hub.subscribe_account(account);
        let mut identity = [0u8; 64];
        identity[..32].copy_from_slice(&a.identity_x25519.0);
        identity[32..].copy_from_slice(&a.identity_ed25519.0);
        let allowed = match self
            .shared
            .repo
            .register_device(account, identity, a.device, a.cert.0)
            .await
        {
            Ok(ok) => ok,
            Err(RepoError::Conflict(why)) => {
                self.security(Event::LoginRefused, why);
                self.error(ErrorCode::AuthFailed, why, None).await;
                return Err(Fatal);
            }
            Err(RepoError::Closed) => {
                self.own_account_closed(account, None).await;
                return Err(Fatal);
            }
            Err(e) => return Err(e.into()),
        };
        if !allowed {
            self.security(Event::LoginRefused, "a revoked device tried to log in");
            self.error(ErrorCode::AuthFailed, "this device was revoked", None)
                .await;
            return Err(Fatal);
        }
        self.phase = Phase::Ready {
            account,
            device: a.device,
        };
        // The log's generation, read at every login: data brought back from
        // a backup has a new one, and the devices then send again what it
        // lost (protocol 14).
        let generation = Some(Fixed(self.shared.repo.log_generation().await?));
        self.send(ServerMsg::Welcome {
            account,
            generation,
        })
        .await?;
        // Inbox: subscribe first, then send what is stored, so nothing
        // that arrives in between is lost (duplicates are harmless).
        let mut rx = self.shared.hub.subscribe_inbox(account);
        for e in self.shared.repo.envelopes(account).await? {
            self.send(ServerMsg::Envelope {
                id: e.id,
                from: e.from,
                payload: ByteBuf::from(e.payload),
            })
            .await?;
        }
        let tx = self.tx.clone();
        let me = a.device;
        let shared = self.shared.clone();
        self.inbox = Some(tokio::spawn(async move {
            loop {
                let got = tokio::select! {
                    got = rx.recv() => got,
                    dev = revoked.recv() => {
                        // Ours, or possibly ours: a lagged receiver may have
                        // missed it, and a closed one can no longer tell.
                        let ours = match dev {
                            Ok(d) => d == me,
                            Err(_) => true,
                        };
                        if ours {
                            // Closing the account revokes every device:
                            // say which of the two happened.
                            let closed =
                                matches!(shared.repo.is_closed(account).await, Ok(true));
                            let (code, message) = if closed {
                                (
                                    ErrorCode::AccountClosed,
                                    own_closed_words(&shared.repo, account).await,
                                )
                            } else {
                                (ErrorCode::AuthFailed, "this device was revoked")
                            };
                            let _ = tx
                                .send(Out::Msg(ServerMsg::Error {
                                    code,
                                    message: message.into(),
                                    doc: None,
                                }))
                                .await;
                            let _ = tx.send(Out::Close).await;
                            break;
                        }
                        continue;
                    }
                };
                match got {
                    Ok(e) => {
                        let m = ServerMsg::Envelope {
                            id: e.id,
                            from: e.from,
                            payload: ByteBuf::from(e.payload),
                        };
                        if tx.send(Out::Msg(m)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let _ = tx.send(Out::Close).await;
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }));
        Ok(())
    }

    /// Handles a message from a logged-in device of `account`.
    async fn authed(
        &mut self,
        account: AccountId,
        device: DeviceId,
        msg: ClientMsg,
    ) -> Result<(), Fatal> {
        match msg {
            ClientMsg::PutHeader {
                lookup,
                blob,
                generation,
            } => {
                if blob.len() > MAX_SMALL_BLOB {
                    self.error(ErrorCode::TooLarge, "header too large", None)
                        .await;
                    return Ok(());
                }
                match self
                    .shared
                    .repo
                    .put_header(account, lookup, blob.into_vec(), generation)
                    .await
                {
                    Ok(()) => Ok(()),
                    Err(RepoError::Conflict(why)) => {
                        self.error(ErrorCode::Forbidden, why, None).await;
                        Ok(())
                    }
                    // Closed or deleted from another device just before:
                    // this session ends with it.
                    Err(RepoError::Closed) => {
                        self.own_account_closed(account, None).await;
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                }
            }
            ClientMsg::Subscribe { docs } => {
                if self.forwarders.len() + docs.len() > MAX_SUBSCRIPTIONS {
                    self.error(ErrorCode::TooLarge, "too many subscriptions", None)
                        .await;
                    return Ok(());
                }
                for sub in docs {
                    // Each document is a unit of work of its own, so a new
                    // device subscribing to thousands of them is not cut off.
                    self.budget.restart();
                    self.subscribe(account, device, sub).await?;
                }
                Ok(())
            }
            ClientMsg::Push {
                doc,
                update,
                data,
                kind,
            } => {
                if data.len() > MAX_UPDATE {
                    self.error(ErrorCode::TooLarge, "update too large", Some(doc))
                        .await;
                    return Ok(());
                }
                let need = match kind {
                    ItemKind::Data => Need::Write,
                    ItemKind::KeyEpoch => Need::Owner,
                    ItemKind::Base => {
                        self.error(ErrorCode::BadRequest, "bases come from Compact", Some(doc))
                            .await;
                        return Ok(());
                    }
                };
                // The access check and the append share the document's
                // turn with Grant and Revoke, so a role change cannot land
                // between them.
                let hub = self.shared.hub.doc(doc);
                let appended = {
                    let _turn = hub.lock.lock().await;
                    if let Err((code, why)) = self.access_verdict(doc, account, need).await? {
                        // Release the turn first: the denial reply waits on a
                        // slow client, and Grant/Revoke must not wait with it.
                        drop(_turn);
                        self.error(code, why, Some(doc)).await;
                        return Ok(());
                    }
                    let data = data.into_vec();
                    // Key versions: an epoch must say which key it brings,
                    // and an edit sealed under an older key than the newest
                    // epoch is turned back, so nothing written after a
                    // removal sits in the log under a key the removed
                    // member still holds (the device seals it again). An
                    // edit under a key no epoch announced is refused, so a
                    // member cannot make the others wait for a key that
                    // never comes. The newest version is read before
                    // anything is stored: if that read fails, nothing was
                    // appended and a retry starts clean.
                    let newest = self.key_version(&hub, doc).await?;
                    let announced = match kind {
                        ItemKind::KeyEpoch => match key_epoch_version(&data) {
                            // One epoch per version, each the one after the
                            // newest: two devices of the owner that change
                            // the key at once cannot both store a version 2
                            // with different keys. The second is turned back
                            // and changes the key again after the first.
                            // A log with no epoch yet takes any version
                            // past 1: the owner moved to this server with
                            // a key already changed elsewhere, and announces
                            // the key it holds before anything is sealed
                            // under it here. At the last version there is no
                            // next one: only a retry of the stored epoch gets
                            // through (below, with its original Ack).
                            Some(v)
                                if newest.max(1).checked_add(1) == Some(v)
                                    || (newest == 0 && v >= 2) =>
                            {
                                Some(v)
                            }
                            Some(_) => {
                                // A retry of an epoch already stored (the Ack
                                // was lost) gets its original Ack.
                                if self.ack_if_stored(_turn, doc, device, update).await? {
                                    return Ok(());
                                }
                                return self
                                    .send(ServerMsg::EpochStale {
                                        doc,
                                        update,
                                        key_version: newest,
                                    })
                                    .await;
                            }
                            None => {
                                drop(_turn);
                                self.error(
                                    ErrorCode::BadRequest,
                                    "a key epoch must announce its version",
                                    Some(doc),
                                )
                                .await;
                                return Ok(());
                            }
                        },
                        _ => match seal_check(&data, newest) {
                            SealCheck::Current => None,
                            SealCheck::Stale => {
                                // A retry of an edit stored before the key
                                // changed (the Ack was lost with the
                                // connection) gets its original Ack, not a
                                // round trip to seal it again.
                                if let Some(seq) =
                                    self.shared.repo.stored_seq(doc, device, update).await?
                                {
                                    drop(_turn);
                                    return self.ack_again(doc, update, seq).await;
                                }
                                return self.send_stale(_turn, doc, update, newest).await;
                            }
                            SealCheck::Unannounced => {
                                return self.refuse_unannounced(_turn, doc).await;
                            }
                        },
                    };
                    // Quotas (phase 14, deliverable 1). A key epoch is never
                    // refused for space, or a full account could not take a
                    // member out; it is only counted (below, once stored).
                    // Anything else must fit the writer's day and the
                    // owner's ceilings, checked and counted in the same step
                    // as the write. A small change of the owner's own folder
                    // list gets more room (`Quotas::manifest_ceiling`): a
                    // deletion starts there, and is how a full account
                    // frees space.
                    // From here the write and the news of it to the other
                    // devices go together, never cut by the time limit.
                    let _hold = self.budget.hold();
                    let counted = kind != ItemKind::KeyEpoch;
                    let ceiling = counted.then(|| self.ceiling_for(account, doc, data.len()));
                    let taken = if counted {
                        match self.shared.budget.take(account, data.len()) {
                            Some(t) => Some(t),
                            None => {
                                // A retry of an item already stored is not
                                // new traffic: it gets its original Ack.
                                if self.ack_if_stored(_turn, doc, device, update).await? {
                                    return Ok(());
                                }
                                return self
                                    .over_quota(account, doc, update, QuotaLimit::Daily)
                                    .await;
                            }
                        }
                    } else {
                        None
                    };
                    let a = match self
                        .shared
                        .repo
                        .append(doc, device, update, data.clone(), kind, ceiling)
                        .await
                    {
                        Ok(a) => a,
                        Err(e) => {
                            if let Some(t) = taken {
                                self.shared.budget.give_back(account, t);
                            }
                            if let RepoError::OverQuota(limit) = e {
                                drop(_turn);
                                return self.over_quota(account, doc, update, limit).await;
                            }
                            return Err(e.into());
                        }
                    };
                    if a.duplicate
                        && let Some(t) = taken
                    {
                        self.shared.budget.give_back(account, t);
                    }
                    if !counted && !a.duplicate {
                        // A key epoch: counted once it is in, never refused.
                        self.shared.budget.count(account, data.len());
                    }
                    if let Some(v) = announced
                        && !a.duplicate
                    {
                        *hub.key_version
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) =
                            Some(newest.max(v));
                    }
                    if !a.duplicate {
                        let _ = hub.tx.send(Live::Update {
                            seq: a.seq,
                            device,
                            data: Arc::new(data),
                            kind,
                        });
                    }
                    a
                };
                self.send(ServerMsg::Ack {
                    doc,
                    update,
                    seq: appended.seq,
                    duplicate: appended.duplicate,
                })
                .await
            }
            ClientMsg::Grant { doc, member, .. } | ClientMsg::Revoke { doc, member, .. }
                if member == account =>
            {
                self.error(
                    ErrorCode::BadRequest,
                    "owners are always members",
                    Some(doc),
                )
                .await;
                Ok(())
            }
            ClientMsg::Grant {
                doc,
                member,
                role,
                key_version,
                nonce,
            } => {
                if !self.check_access(doc, account, Need::Owner).await? {
                    return Ok(());
                }
                if !self.shared.repo.account_exists(member).await? {
                    self.error(ErrorCode::NotFound, "no such account", Some(doc))
                        .await;
                    return Ok(());
                }
                {
                    let hub = self.shared.hub.doc(doc);
                    let _turn = hub.lock.lock().await;
                    // The role change and the news of it go together.
                    let _hold = self.budget.hold();
                    match key_version {
                        // A share: under the turn, so a key epoch is either
                        // stored before this check or after the grant. It
                        // must hand over the newest key (1 before any
                        // epoch): an older one would leave the member in,
                        // unable to read anything new; a newer one, not yet
                        // stored as an epoch, could not open what the
                        // others still write. Refused either way, and the
                        // owner's device shares again under the newest key.
                        Some(v) => {
                            let newest = self.key_version(&hub, doc).await?;
                            if v != newest.max(1) {
                                // Their role as it stands, read under the
                                // turn: a retried grant that went through
                                // before (its reply lost) still counts.
                                let member_role = match self.shared.repo.access(doc, member).await?
                                {
                                    Access::Editor => Some(Role::Editor),
                                    Access::Reader => Some(Role::Reader),
                                    _ => None,
                                };
                                drop(_turn);
                                return self
                                    .send(ServerMsg::GrantStale {
                                        doc,
                                        member,
                                        key_version: newest,
                                        nonce,
                                        member_role,
                                    })
                                    .await;
                            }
                            match self.shared.repo.set_member(doc, member, Some(role)).await {
                                Ok(()) => {}
                                Err(RepoError::Closed) => {
                                    drop(_turn);
                                    self.error(
                                        ErrorCode::AccountClosed,
                                        OTHER_ACCOUNT_CLOSED,
                                        Some(doc),
                                    )
                                    .await;
                                    return Ok(());
                                }
                                Err(e) => return Err(e.into()),
                            }
                        }
                        // A role change hands over no key: it changes an
                        // existing member's role and keeps the point their
                        // grant was made at, so a removal decided before
                        // it still takes them off. It never adds anyone.
                        None => {
                            if !self.shared.repo.set_role(doc, member, role).await? {
                                drop(_turn);
                                self.error(
                                    ErrorCode::NotFound,
                                    "that person is not a member",
                                    Some(doc),
                                )
                                .await;
                                return Ok(());
                            }
                        }
                    }
                    // A member already subscribed learns the new role at once.
                    let _ = hub.tx.send(Live::Access {
                        member,
                        writable: role == Role::Editor,
                    });
                }
                self.send(ServerMsg::Granted {
                    doc,
                    member,
                    role,
                    nonce,
                })
                .await
            }
            ClientMsg::Revoke {
                doc,
                member,
                before,
            } => {
                if !self.check_access(doc, account, Need::Owner).await? {
                    return Ok(());
                }
                {
                    let hub = self.shared.hub.doc(doc);
                    let _turn = hub.lock.lock().await;
                    // Under the turn, so a Grant from another device of the
                    // owner is either before this removal or after it. A
                    // grant made after the epoch at `before` is kept: the
                    // removal was decided before that share. Either way the
                    // sender gets `Revoked`, so it stops resending.
                    // The removal and the news of it go together: a member
                    // taken out must stop getting the document live.
                    let _hold = self.budget.hold();
                    let still = self.shared.repo.remove_member(doc, member, before).await?;
                    if !still {
                        let _ = hub.tx.send(Live::Revoked(member));
                    }
                }
                self.send(ServerMsg::Revoked { doc, member }).await
            }
            ClientMsg::SendEnvelope {
                to,
                payload,
                nonce,
                doc,
                key_version,
            } => {
                if payload.len() > MAX_SMALL_BLOB {
                    self.error(ErrorCode::TooLarge, "envelope too large", None)
                        .await;
                    return Ok(());
                }
                if !self.shared.repo.account_exists(to).await? {
                    self.error(ErrorCode::NotFound, "no such account", None)
                        .await;
                    return Ok(());
                }
                let share = match (doc, key_version) {
                    (Some(doc), Some(v)) => Some((doc, v)),
                    (None, None) => None,
                    _ => {
                        self.error(
                            ErrorCode::BadRequest,
                            "a share names both its document and its key version",
                            doc,
                        )
                        .await;
                        return Ok(());
                    }
                };
                if let Some((doc, _)) = share
                    && !self.check_access(doc, account, Need::Owner).await?
                {
                    return Ok(());
                }
                let payload = payload.into_vec();
                // A share's envelope is stored under the document's turn,
                // after checking that the person is still a member and that
                // it hands over the newest key: a key epoch stored between
                // the grant and this envelope (another device removing
                // someone) would otherwise leave the person in with a key
                // that opens nothing new, and a removal landed meanwhile
                // would let a key reach someone no longer in.
                let hub = share.map(|(doc, _)| self.shared.hub.doc(doc));
                let _turn = match &hub {
                    Some(h) => Some(h.lock.lock().await),
                    None => None,
                };
                if let (Some((doc, v)), Some(h)) = (share, &hub) {
                    let member = self.shared.repo.access(doc, to).await?.can_read();
                    let newest = self.key_version(h, doc).await?;
                    if !member || v != newest.max(1) {
                        drop(_turn);
                        return self
                            .send(ServerMsg::EnvelopeStale {
                                to,
                                nonce,
                                key_version: newest,
                                member,
                            })
                            .await;
                    }
                }
                // The envelope and the news of it to the recipient go together.
                let _hold = self.budget.hold();
                let id = match self
                    .shared
                    .repo
                    .push_envelope(
                        to,
                        account,
                        payload.clone(),
                        share.map(|(doc, _)| doc),
                        ENVELOPE_CAPS,
                    )
                    .await
                {
                    Ok(id) => id,
                    Err(RepoError::Conflict(why @ (INBOX_FULL | SENT_FULL))) => {
                        drop(_turn);
                        self.error(ErrorCode::TooLarge, why, None).await;
                        return Ok(());
                    }
                    Err(RepoError::Closed) => {
                        drop(_turn);
                        // The recipient's account, or this one, closed or
                        // deleted from another device just before.
                        let why = if self.shared.repo.is_closed(account).await? {
                            own_closed_words(&self.shared.repo, account).await
                        } else {
                            OTHER_ACCOUNT_CLOSED
                        };
                        self.error(ErrorCode::AccountClosed, why, None).await;
                        return Ok(());
                    }
                    Err(e) => return Err(e.into()),
                };
                drop(_turn);
                // The envelope uses the sender's day but is never refused
                // for it, nor for the account's ceilings: an invite or a
                // key change must not wait on space. It is still refused
                // when too large, or past `ENVELOPE_CAPS` (the recipient's
                // inbox full, or the sender's waiting envelopes at their
                // cap), counted with the insert in `push_envelope`. The
                // per-address limits do not cover envelopes.
                self.shared.budget.count(account, payload.len());
                let _ = self.shared.hub.inbox(to).send(crate::repo::StoredEnvelope {
                    id,
                    from: account,
                    payload,
                });
                self.send(ServerMsg::Sent { to, nonce }).await
            }
            ClientMsg::AckEnvelope { id } => {
                self.shared.repo.drop_envelope(account, id).await?;
                Ok(())
            }
            ClientMsg::ListDevices => {
                let items = self.shared.repo.devices(account).await?;
                self.send(ServerMsg::Devices { items }).await
            }
            ClientMsg::Settle { doc, reaped_seen } => {
                // Owner only, decided by the repo on the document's row
                // (an emptying under way finishes first). An id that names
                // nothing answers settled: there is nothing to keep.
                match self.shared.repo.settle(doc, account, reaped_seen).await? {
                    Settling::Settled => self.send(ServerMsg::Settled { doc }).await,
                    Settling::Reaped(head) => self.send(ServerMsg::Reaped { doc, head }).await,
                    Settling::NotOwner => {
                        self.error(
                            ErrorCode::Forbidden,
                            "only the owner can settle a document",
                            Some(doc),
                        )
                        .await;
                        Ok(())
                    }
                }
            }
            ClientMsg::Usage => {
                // What this account keeps and sent today, against its
                // ceilings, so the app can show the space left.
                let (stored, items) = self.shared.repo.usage(account).await?;
                let (sent_today, day_left) = self.shared.budget.used(account);
                let q = self.shared.quotas;
                self.send(ServerMsg::Usage(Usage {
                    stored,
                    stored_max: q.stored,
                    items,
                    items_max: q.items,
                    sent_today,
                    sent_max: q.daily,
                    day_ends_in: day_left.as_secs(),
                }))
                .await
            }
            ClientMsg::RevokeDevice {
                device: target,
                signature,
                pq_signature,
            } => {
                if target == device {
                    self.error(
                        ErrorCode::BadRequest,
                        "revoke this device from another one",
                        None,
                    )
                    .await;
                    return Ok(());
                }
                let revoke = device_revoke_bytes(&account, &target.0);
                if let Some(why) = self
                    .account_signed(account, &revoke, &signature.0, &pq_signature)
                    .await?
                    .refusal("revocation not signed")
                {
                    self.error(ErrorCode::AuthFailed, why, None).await;
                    return Ok(());
                }
                // The revocation and the end of that device's sessions go
                // together.
                let _hold = self.budget.hold();
                let revoked = match self
                    .shared
                    .repo
                    .revoke_device(account, target, signature.0)
                    .await
                {
                    Ok(revoked) => revoked,
                    Err(RepoError::Closed) => {
                        self.own_account_closed(account, None).await;
                        return Ok(());
                    }
                    Err(e) => return Err(e.into()),
                };
                if !revoked {
                    self.error(ErrorCode::NotFound, "no such device", None)
                        .await;
                    return Ok(());
                }
                let _ = self.shared.hub.account(account).send(target);
                self.send(ServerMsg::DeviceRevoked { device: target }).await
            }
            ClientMsg::CloseAccount {
                signature,
                pq_signature,
            } => {
                let close = account_close_bytes(&account);
                if let Some(why) = self
                    .account_signed(account, &close, &signature.0, &pq_signature)
                    .await?
                    .refusal("closing not signed")
                {
                    self.error(ErrorCode::AuthFailed, why, None).await;
                    return Ok(());
                }
                self.end_account(account, false).await
            }
            ClientMsg::DeleteAccount {
                signature,
                pq_signature,
            } => {
                let delete = account_delete_bytes(&account);
                if let Some(why) = self
                    .account_signed(account, &delete, &signature.0, &pq_signature)
                    .await?
                    .refusal("deletion not signed")
                {
                    self.error(ErrorCode::AuthFailed, why, None).await;
                    return Ok(());
                }
                self.end_account(account, true).await
            }
            ClientMsg::Compact {
                doc,
                covers,
                update,
                data,
            } => {
                if data.len() > MAX_BASE {
                    self.error(ErrorCode::TooLarge, "base too large", Some(doc))
                        .await;
                    return Ok(());
                }
                if !self.check_access(doc, account, Need::Owner).await? {
                    return Ok(());
                }
                let hub = self.shared.hub.doc(doc);
                let seq = {
                    let _turn = hub.lock.lock().await;
                    let data = data.into_vec();
                    let newest = self.key_version(&hub, doc).await?;
                    match seal_check(&data, newest) {
                        SealCheck::Current => {}
                        SealCheck::Stale => {
                            return self.send_stale(_turn, doc, update, newest).await;
                        }
                        SealCheck::Unannounced => {
                            return self.refuse_unannounced(_turn, doc).await;
                        }
                    }
                    // A fold is held to the owner's ceilings only when it
                    // keeps more than it takes out (the repo decides, in the
                    // same step as the write), and the owner's folder list
                    // gets its extra room, as for a push. Its bytes come out
                    // of the writer's day like any other upload, or a fold
                    // of the same size, again and again, would move any
                    // amount a day. A refusal is answered like a push's
                    // (`OverQuota`, no strike): the account is full for now,
                    // so the app keeps the fold owed and sends it later.
                    // The fold and the news of it go together.
                    let _hold = self.budget.hold();
                    let taken = match self.shared.budget.take(account, data.len()) {
                        Some(t) => t,
                        None => {
                            drop(_turn);
                            return self
                                .over_quota(account, doc, update, QuotaLimit::Daily)
                                .await;
                        }
                    };
                    let ceiling = self.ceiling_for(account, doc, data.len());
                    let seq = match self
                        .shared
                        .repo
                        .compact(doc, covers, device, update, data.clone(), Some(ceiling))
                        .await
                    {
                        Ok(seq) => seq,
                        Err(e) => {
                            self.shared.budget.give_back(account, taken);
                            drop(_turn);
                            return match e {
                                RepoError::Conflict(why) => {
                                    self.error(ErrorCode::BadRequest, why, Some(doc)).await;
                                    Ok(())
                                }
                                RepoError::OverQuota(limit) => {
                                    self.over_quota(account, doc, update, limit).await
                                }
                                e => Err(e.into()),
                            };
                        }
                    };
                    let _ = hub.tx.send(Live::Update {
                        seq,
                        device,
                        data: Arc::new(data),
                        kind: ItemKind::Base,
                    });
                    seq
                };
                self.send(ServerMsg::Compacted { doc, seq }).await
            }
            ClientMsg::DeleteDoc { doc, receipt } => {
                // The receipt is kept for good with the deleted id: a few
                // dozen bytes, never more.
                if receipt
                    .as_ref()
                    .is_some_and(|r| r.len() > MAX_DELETE_RECEIPT)
                {
                    self.error(
                        ErrorCode::BadRequest,
                        "deletion receipt too large",
                        Some(doc),
                    )
                    .await;
                    return Ok(());
                }
                // Checked before the document's live state is made, so an id
                // that names nothing (or someone else's document) leaves no
                // entry in the hub: asking for many would otherwise grow it
                // for as long as the connection lasts. Already gone answers
                // like a deletion, for a retry after a lost answer.
                match self.shared.repo.access(doc, account).await? {
                    Access::Owner => {}
                    Access::NoDoc => {
                        return self.send(ServerMsg::Deleted { doc, receipt: None }).await;
                    }
                    _ => {
                        self.error(
                            ErrorCode::Forbidden,
                            "only the owner can delete a document",
                            Some(doc),
                        )
                        .await;
                        return Ok(());
                    }
                }
                // Under the document's turn, like closing an account: no
                // append, grant or share envelope lands half way. The repo
                // decides again there, in case the document changed hands
                // or went in the meantime.
                let hub = self.shared.hub.doc(doc);
                let turn = hub.lock.lock().await;
                // The deletion and the news of it go together.
                let _hold = self.budget.hold();
                let receipt = receipt.map(ByteBuf::into_vec);
                match self
                    .shared
                    .repo
                    .delete_doc(doc, account, receipt.as_deref())
                    .await?
                {
                    Deletion::NotOwner => {
                        drop(turn);
                        self.error(
                            ErrorCode::Forbidden,
                            "only the owner can delete a document",
                            Some(doc),
                        )
                        .await;
                        return Ok(());
                    }
                    // Already gone: a retry after a lost answer.
                    Deletion::Missing => {}
                    Deletion::Gone => {
                        *hub.key_version
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                        let _ = hub.tx.send(Live::Deleted {
                            receipt: receipt.map(Arc::new),
                            from: self.id,
                        });
                        tracing::info!("a document was deleted");
                    }
                }
                drop(turn);
                drop(hub);
                // A deleted document never comes back, so its live state
                // goes now unless a connection still listens to it.
                self.shared.hub.forget_if_idle(doc);
                self.send(ServerMsg::Deleted { doc, receipt: None }).await
            }
            ClientMsg::PutKemCard { card } => {
                // Each app still checks a card against the identity it
                // pinned before sealing anything with it. Since protocol 9
                // the server checks it too, against the account's own
                // identity, because the card's ML-DSA-87 key becomes the
                // one this account's logins, revocations and close must be
                // signed with: a card someone else signed, or half a card,
                // never pins anything.
                if card.len() > MAX_KEM_CARD {
                    self.error(ErrorCode::TooLarge, "card too large", None)
                        .await;
                    return Ok(());
                }
                let Some(identity) = self.shared.repo.identity(account).await? else {
                    return Err(Fatal);
                };
                let Some(checked) = checked_card(&card, &public_identity(&identity)) else {
                    self.error(ErrorCode::BadRequest, "not this account's key card", None)
                        .await;
                    return Ok(());
                };
                let dsa = checked.dsa.map(|k| k.to_bytes());
                match self
                    .shared
                    .repo
                    .put_kem_card(account, card.into_vec(), dsa)
                    .await
                {
                    Ok(()) => self.send(ServerMsg::KemCardStored).await,
                    Err(RepoError::Closed) => {
                        self.own_account_closed(account, None).await;
                        Ok(())
                    }
                    Err(RepoError::Conflict(why)) => {
                        tracing::warn!("a key card would drop or swap the pinned ML-DSA key");
                        self.error(ErrorCode::Forbidden, why, None).await;
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                }
            }
            ClientMsg::FetchKemCard { account: of } => {
                // Anyone logged in may read a card, like an identity: it
                // holds only public keys. Unknown and closed accounts both
                // answer `None`.
                let card = self.shared.repo.kem_card(of).await?;
                self.send(ServerMsg::KemCard {
                    account: of,
                    card: card.map(ByteBuf::from),
                })
                .await
            }
            ClientMsg::Ping | ClientMsg::FetchHeader { .. } | ClientMsg::Auth(_) => {
                unreachable!("handled before login check")
            }
        }
    }

    /// Whether a request over `bytes` was signed by the account itself:
    /// `signature` must check against its Ed25519 key, the second half of
    /// its stored identity, and, once its ML-DSA-87 key is pinned
    /// (protocol 9), `pq_signature` against that key. An account with no
    /// identity stored ends the connection.
    async fn account_signed(
        &self,
        account: AccountId,
        bytes: &[u8],
        signature: &[u8; 64],
        pq_signature: &[u8],
    ) -> Result<Signed, Fatal> {
        let Some(identity) = self.shared.repo.identity(account).await? else {
            return Err(Fatal);
        };
        let ed = public_identity(&identity).ed25519;
        let signed = VerifyingKey::from_bytes(&ed).ok().and_then(|k| {
            k.verify_strict(bytes, &Signature::from_bytes(signature))
                .ok()
        });
        if signed.is_none() {
            return Ok(Signed::No);
        }
        let dsa = self.pinned_dsa(account, None).await?;
        Ok(if pq_signed(dsa.as_ref(), bytes, pq_signature) {
            Signed::Yes
        } else {
            Signed::WithoutPq
        })
    }

    /// The account's pinned ML-DSA-87 key (protocol 9). At a login that
    /// brings an ML-DSA certificate (`identity` given), an account that has
    /// none pinned yet but holds a card from before protocol 9 that carries
    /// one gets it pinned now, after the card is checked against
    /// `identity`, so that certificate is checked against it at once. A
    /// stored key that no longer reads ends the connection.
    async fn pinned_dsa(
        &self,
        account: AccountId,
        identity: Option<&PublicIdentity>,
    ) -> Result<Option<DsaKey>, Fatal> {
        let repo = &self.shared.repo;
        if let Some(raw) = repo.dsa_key(account).await? {
            return read_pinned(&raw).map(Some);
        }
        let Some(identity) = identity else {
            return Ok(None);
        };
        let Some(card) = repo.kem_card(account).await? else {
            return Ok(None);
        };
        let Some(key) = checked_card(&card, identity).and_then(|c| c.dsa) else {
            return Ok(None);
        };
        repo.pin_dsa_key(account, key.to_bytes()).await?;
        // Read back: a card stored in between may have pinned it first.
        match repo.dsa_key(account).await? {
            Some(raw) => read_pinned(&raw).map(Some),
            None => Ok(None),
        }
    }

    /// Answers a retry: if this device already stored `update` in `doc`
    /// (looked up while still holding the note's turn), sends its original
    /// Ack again and says so. The turn is let go either way, so the caller
    /// only sends its own refusal when this gives back `false`.
    async fn ack_if_stored(
        &self,
        turn: tokio::sync::MutexGuard<'_, ()>,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
    ) -> Result<bool, Fatal> {
        let stored = self.shared.repo.stored_seq(doc, device, update).await?;
        drop(turn);
        match stored {
            Some(seq) => self.ack_again(doc, update, seq).await.map(|()| true),
            None => Ok(false),
        }
    }

    /// Sends again the Ack of an item this device already stored at `seq`:
    /// its first Ack was lost with the connection, so the retry is answered
    /// as a duplicate instead of being stored, counted or turned down.
    async fn ack_again(&self, doc: DocId, update: UpdateId, seq: u64) -> Result<(), Fatal> {
        self.send(ServerMsg::Ack {
            doc,
            update,
            seq,
            duplicate: true,
        })
        .await
    }

    /// Turns down an edit sealed under an older key than the note's newest:
    /// lets go of the note's turn, then tells the device which key version
    /// to seal it under again.
    async fn send_stale(
        &self,
        turn: tokio::sync::MutexGuard<'_, ()>,
        doc: DocId,
        update: UpdateId,
        newest: u32,
    ) -> Result<(), Fatal> {
        drop(turn);
        self.send(ServerMsg::Stale {
            doc,
            update,
            key_version: newest,
        })
        .await
    }

    /// Turns down an item that would pass one of the account's ceilings
    /// (phase 14, deliverable 1). Not a strike: a full account is not
    /// misbehaving, and its app pauses sending until space is freed. Call
    /// after letting go of the note's turn. The log names a short prefix of
    /// the account, enough to tell accounts apart, never the whole id.
    async fn over_quota(
        &self,
        account: AccountId,
        doc: DocId,
        update: UpdateId,
        limit: QuotaLimit,
    ) -> Result<(), Fatal> {
        // The day is the writer's; storage and items are the document
        // owner's, who may be someone else when `account` edits a note
        // shared with it. The log names the writer and the document, never
        // anything of the item.
        tracing::warn!(
            target: watch::LOG,
            conn = self.id,
            ip = %self.ip,
            event = Event::QuotaExceeded.name(),
            writer = %short_id(&account.0),
            doc = %short_id(&doc.0),
            ?limit,
            "an item passed the day of its writer or the ceilings of its document's owner"
        );
        self.shared.watch.record(Event::QuotaExceeded);
        self.send(ServerMsg::OverQuota { doc, update, limit }).await
    }

    /// The storage ceilings for an item of `len` bytes that `account` sends
    /// to `doc`: the owner's own folder list gets
    /// [`crate::Quotas::manifest_ceiling`], anything else the plain
    /// [`crate::Quotas::ceiling`]. Only the owner writes its folder list, so
    /// the list's id is the writer's.
    fn ceiling_for(&self, account: AccountId, doc: DocId, len: usize) -> crate::Ceiling {
        if doc == doc_id(&account, &MANIFEST_SALT) {
            self.shared.quotas.manifest_ceiling(len)
        } else {
            self.shared.quotas.ceiling(len)
        }
    }

    /// Turns down an edit sealed under a key no key epoch of the note
    /// announced, after letting go of the note's turn.
    async fn refuse_unannounced(
        &mut self,
        turn: tokio::sync::MutexGuard<'_, ()>,
        doc: DocId,
    ) -> Result<(), Fatal> {
        drop(turn);
        self.error(ErrorCode::BadRequest, UNANNOUNCED, Some(doc))
            .await;
        Ok(())
    }

    /// The newest key version of `doc`, read from the log the first time and
    /// kept in its hub after that. Call while holding the document's turn.
    async fn key_version(&self, hub: &DocHub, doc: DocId) -> Result<u32, Fatal> {
        let cached = *hub
            .key_version
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(v) = cached {
            return Ok(v);
        }
        let v = self.shared.repo.newest_key_version(doc).await?;
        *hub.key_version
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(v);
        Ok(v)
    }

    /// True if `account` has what `need` asks on `doc`. Otherwise reports
    /// why and returns false.
    async fn check_access(
        &mut self,
        doc: DocId,
        account: AccountId,
        need: Need,
    ) -> Result<bool, Fatal> {
        Ok(self.access_for(doc, account, need).await?.is_some())
    }

    /// The account's access to the document when it meets `need`; otherwise sends the
    /// error and gives `None`.
    async fn access_for(
        &mut self,
        doc: DocId,
        account: AccountId,
        need: Need,
    ) -> Result<Option<Access>, Fatal> {
        match self.access_verdict(doc, account, need).await? {
            Ok(access) => Ok(Some(access)),
            Err((code, why)) => {
                self.error(code, why, Some(doc)).await;
                Ok(None)
            }
        }
    }

    /// The access check without the reply, for callers that must release
    /// a lock before they answer.
    async fn access_verdict(
        &self,
        doc: DocId,
        account: AccountId,
        need: Need,
    ) -> Result<Result<Access, (ErrorCode, &'static str)>, Fatal> {
        let access = self.shared.repo.access(doc, account).await?;
        let ok = match need {
            Need::Read => access.can_read(),
            Need::Write => access.can_write(),
            Need::Owner => access == Access::Owner,
        };
        Ok(if ok {
            Ok(access)
        } else {
            Err(match access {
                Access::NoDoc => (ErrorCode::NotFound, "no such document"),
                _ => (ErrorCode::Forbidden, "not allowed on this document"),
            })
        })
    }

    /// Answers a subscription to our own document that another device of
    /// ours deleted: `DOC_DELETED`, then the owner's receipt when the
    /// deletion carried one, so this device can drop the note even if the
    /// manifest change that drops it never reaches the server.
    async fn deleted_with_receipt(&mut self, doc: DocId, account: AccountId) -> Result<(), Fatal> {
        self.error(ErrorCode::NotFound, DOC_DELETED, Some(doc))
            .await;
        if let Some(r) = self.shared.repo.deletion_receipt(doc, account).await? {
            self.send(ServerMsg::Deleted {
                doc,
                receipt: Some(ByteBuf::from(r)),
            })
            .await?;
        }
        Ok(())
    }

    /// Starts sending the client a document's updates after `since`, then each new one
    /// live. With a salt the document is the account's own: its id must come from the salt, and
    /// it is created if new.
    async fn subscribe(
        &mut self,
        account: AccountId,
        device: DeviceId,
        sub: Sub,
    ) -> Result<(), Fatal> {
        let Sub {
            doc,
            salt,
            since,
            intent,
        } = sub;
        if let Some(salt) = salt {
            if doc_id(&account, &salt) != doc {
                self.error(
                    ErrorCode::Forbidden,
                    "document id does not match its owner",
                    Some(doc),
                )
                .await;
                return Ok(());
            }
            match self.shared.repo.create_doc(doc, account, intent).await {
                Ok(()) => {}
                // A note deleted on another device: gone, never made again.
                // The owner's receipt follows, so this device can drop the
                // note even if the manifest change that drops it never
                // reaches the server.
                Err(RepoError::Conflict(DOC_DELETED)) => {
                    return self.deleted_with_receipt(doc, account).await;
                }
                Err(RepoError::Conflict(why)) => {
                    self.error(ErrorCode::Forbidden, why, Some(doc)).await;
                    return Ok(());
                }
                Err(RepoError::Closed) => {
                    self.own_account_closed(account, Some(doc)).await;
                    return Err(Fatal);
                }
                Err(e) => return Err(e.into()),
            }
        }
        // Register for live updates and read access inside the document's
        // turn, which Grant and Revoke also take: every role change is then
        // either in the snapshot or queued after it, never both. The turn is
        // released before any reply, since a reply can wait on the client.
        //
        // A provisional document of ours (protocol 13) is also asked, in
        // the same turn, whether its log was emptied: an emptying takes the
        // turn too, so it is either seen here or heard live after, never
        // missed in between. Notes and the folder list are never
        // provisional, so they skip the question.
        let hub = self.shared.hub.doc(doc);
        let (mut rx, verdict, reaped) = {
            let _turn = hub.lock.lock().await;
            let rx = hub.tx.subscribe();
            let verdict = self.access_verdict(doc, account, Need::Read).await?;
            let reaped = if salt.is_some() && intent != SubIntent::Plain {
                self.shared.repo.reaped_head(doc).await?
            } else {
                0
            };
            (rx, verdict, reaped)
        };
        let access = match verdict {
            Ok(access) => access,
            // Our own document, deleted by another device of ours after it
            // was looked up above but before the turn: answered as if it
            // had been gone already, with the receipt. A deletion after the
            // turn reaches this follower live instead.
            Err(_)
                if salt.is_some()
                    && self
                        .shared
                        .repo
                        .deletion_receipt(doc, account)
                        .await?
                        .is_some() =>
            {
                return self.deleted_with_receipt(doc, account).await;
            }
            Err((code, why)) => {
                self.error(code, why, Some(doc)).await;
                return Ok(());
            }
        };
        if let Some(old) = self.forwarders.remove(&doc) {
            old.abort();
        }
        // The head is read before the catch-up: every item up to it was
        // stored before this read, so the catch-up below sends each one
        // that is not this device's own. `Subscribed` then tells the device
        // that whatever up to `head` it did not get is its own (its cursor
        // may step over it, see the client's `Subscribed`); a head read
        // after could name an item another device stored meanwhile, which
        // comes live, after that message.
        let head = self.shared.repo.head(doc).await?;
        let mut cursor = since;
        loop {
            let page = self
                .shared
                .repo
                .updates_since(doc, cursor, device, PAGE)
                .await?;
            let full = page.len() as u32 == PAGE;
            if let Some((last, _, _)) = page.last() {
                cursor = *last;
                for items in in_frames(page) {
                    self.send(ServerMsg::Updates {
                        doc,
                        items,
                        live: false,
                    })
                    .await?;
                }
            }
            if !full {
                break;
            }
        }
        self.send(ServerMsg::Subscribed {
            doc,
            head,
            writable: access.can_write(),
        })
        .await?;
        // Still provisional and emptied once: the device that keeps the
        // file sends its pieces again (it compares the head with the last
        // emptying it took in, so it acts on each one once).
        if reaped > 0 {
            self.send(ServerMsg::Reaped { doc, head: reaped }).await?;
        }
        let tx = self.tx.clone();
        let conn = self.id;
        let handle = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(Live::Update {
                        seq,
                        device: from,
                        data,
                        kind,
                    }) => {
                        // The writer already has what it wrote.
                        if from == device {
                            continue;
                        }
                        let m = ServerMsg::Updates {
                            doc,
                            items: vec![Item {
                                seq,
                                data: ByteBuf::from(data.as_ref().clone()),
                                kind,
                            }],
                            live: true,
                        };
                        if tx.send(Out::Msg(m)).await.is_err() {
                            break;
                        }
                    }
                    Ok(Live::Revoked(member)) if member == account => {
                        let _ = tx.send(Out::Msg(ServerMsg::Revoked { doc, member })).await;
                        break;
                    }
                    // A member keeps its copy, as after a removal; the
                    // owner's other devices learn the note is gone.
                    // The device that asked has its own answer already.
                    Ok(Live::Deleted { from, .. }) if from == conn => break,
                    Ok(Live::Deleted { receipt, .. }) => {
                        let m = if access == Access::Owner {
                            ServerMsg::Deleted {
                                doc,
                                receipt: receipt.map(|r| ByteBuf::from(r.to_vec())),
                            }
                        } else {
                            ServerMsg::Revoked {
                                doc,
                                member: account,
                            }
                        };
                        let _ = tx.send(Out::Msg(m)).await;
                        break;
                    }
                    Ok(Live::Reaped { head }) => {
                        let m = ServerMsg::Reaped { doc, head };
                        if tx.send(Out::Msg(m)).await.is_err() {
                            break;
                        }
                    }
                    Ok(Live::Access { member, writable }) if member == account => {
                        let m = ServerMsg::Access { doc, writable };
                        if tx.send(Out::Msg(m)).await.is_err() {
                            break;
                        }
                    }
                    Ok(Live::Revoked(_)) | Ok(Live::Access { .. }) => {}
                    // Fell behind: drop the connection; the client
                    // reconnects and catches up from its cursor.
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let _ = tx.send(Out::Close).await;
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        self.forwarders.insert(doc, handle);
        Ok(())
    }
}

const UNANNOUNCED: &str = "sealed under a key no key epoch of this note announced";

/// What the key version of an edit or base says, against the newest key
/// epoch of its document (`newest`; 0 for a document with none).
#[derive(Debug, PartialEq, Eq)]
enum SealCheck {
    /// Sealed under the newest key, or the document has no epoch.
    Current,
    /// Sealed under an older key, or too short to say which: the device
    /// seals it again.
    Stale,
    /// Sealed under a newer key than any epoch announced: refused.
    Unannounced,
}

/// Checks the key version an edit or base was sealed with against the document's
/// newest key epoch (0 means none, so anything passes).
fn seal_check(data: &[u8], newest: u32) -> SealCheck {
    if newest == 0 {
        // Notes never re-keyed, and documents that carry no key version
        // (the manifest, attached files).
        return SealCheck::Current;
    }
    match sealed_key_version(data) {
        None => SealCheck::Stale,
        Some(v) if v < newest => SealCheck::Stale,
        Some(v) if v > newest => SealCheck::Unannounced,
        Some(_) => SealCheck::Current,
    }
}

/// Splits a page of items into messages that each fit in a frame. An item
/// too large to share a message goes alone; every item the server takes
/// (at most [`MAX_BASE`]) fits alone.
fn in_frames(page: Vec<(u64, Vec<u8>, ItemKind)>) -> Vec<Vec<Item>> {
    let mut out: Vec<Vec<Item>> = Vec::new();
    let mut current: Vec<Item> = Vec::new();
    let mut used = 0usize;
    for (seq, data, kind) in page {
        let cost = data.len() + ITEM_COST;
        if !current.is_empty() && used + cost > FRAME_BUDGET {
            out.push(std::mem::take(&mut current));
            used = 0;
        }
        used += cost;
        current.push(Item {
            seq,
            data: ByteBuf::from(data),
            kind,
        });
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// How a request the account must sign itself came out (see
/// `Conn::account_signed`).
enum Signed {
    Yes,
    /// The Ed25519 signature failed.
    No,
    /// The Ed25519 signature held, but the account's pinned ML-DSA-87 key
    /// did not sign it too (protocol 9).
    WithoutPq,
}

impl Signed {
    /// The words of the refusal, or `None` when the request was signed:
    /// `unsigned` for a failed Ed25519 signature, and
    /// [`PQ_SIGNATURE_REQUIRED`] for a missing or wrong ML-DSA one, so an
    /// app holding only the old signature can tell it will never pass.
    fn refusal(self, unsigned: &'static str) -> Option<&'static str> {
        match self {
            Signed::Yes => None,
            Signed::No => Some(unsigned),
            Signed::WithoutPq => Some(PQ_SIGNATURE_REQUIRED),
        }
    }
}

/// Whether `sig` is a valid ML-DSA-87 signature over `msg` by the pinned
/// key; with no key pinned there is nothing to check yet, and anything
/// passes (the Ed25519 signature was checked before). Once a key is
/// pinned, an empty signature is refused like a wrong one.
fn pq_signed(dsa: Option<&DsaKey>, msg: &[u8], sig: &[u8]) -> bool {
    dsa.is_none_or(|key| !sig.is_empty() && key.verify(msg, sig).is_ok())
}

/// The stored identity (X25519 ‖ Ed25519) as the keys it holds.
fn public_identity(identity: &[u8; 64]) -> PublicIdentity {
    let mut keys = PublicIdentity {
        x25519: [0; 32],
        ed25519: [0; 32],
    };
    keys.x25519.copy_from_slice(&identity[..32]);
    keys.ed25519.copy_from_slice(&identity[32..]);
    keys
}

/// A pinned ML-DSA-87 key read back from the store. It was checked before
/// it was pinned, so one that no longer reads means damaged storage: the
/// connection ends rather than let the account in without the check.
fn read_pinned(raw: &[u8]) -> Result<DsaKey, Fatal> {
    DsaKey::from_bytes(raw).map_err(|_| {
        tracing::error!("an account's pinned ML-DSA key does not read");
        Fatal
    })
}

/// `card` read as a key card that `identity` signed, with its ML-DSA part
/// whole if it has one (see [`KemCard::verify`]); `None` for anything else.
fn checked_card(card: &[u8], identity: &PublicIdentity) -> Option<KemCard> {
    let card: KemCard = serde_json::from_slice(card).ok()?;
    card.verify(identity).ok()?;
    Some(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qn_sync_proto::{ServerMsg, encode};

    fn page(sizes: &[usize]) -> Vec<(u64, Vec<u8>, ItemKind)> {
        sizes
            .iter()
            .enumerate()
            .map(|(i, &n)| (i as u64 + 1, vec![7u8; n], ItemKind::Data))
            .collect()
    }

    #[test]
    fn a_page_of_large_items_goes_out_in_frames_that_fit() {
        let mib = 1024 * 1024;
        for sizes in [
            vec![mib; 40],
            vec![MAX_UPDATE; 5],
            vec![MAX_BASE, 10, MAX_BASE],
            vec![10; 500],
            vec![],
        ] {
            let frames = in_frames(page(&sizes));
            let seqs: Vec<u64> = frames.iter().flatten().map(|i| i.seq).collect();
            assert_eq!(seqs, (1..=sizes.len() as u64).collect::<Vec<_>>());
            for items in frames {
                assert!(!items.is_empty());
                let m = ServerMsg::Updates {
                    doc: Fixed([1; 16]),
                    items,
                    live: false,
                };
                let bytes = encode(&m).expect("every frame encodes");
                assert!(bytes.len() <= MAX_FRAME);
            }
        }
        // Small items still share one message.
        assert_eq!(in_frames(page(&[10; 500])).len(), 1);
    }

    /// Phase 14 deliverable 3: work that runs past the limit is stopped.
    #[tokio::test(start_paused = true)]
    async fn work_past_the_limit_is_stopped() {
        let budget = Budget::new();
        let slow = tokio::time::sleep(WORK_LIMIT + Duration::from_secs(1));
        assert!(within(slow, &budget, WORK_LIMIT).await.is_none());
        budget.restart();
        let quick = async {
            tokio::time::sleep(WORK_LIMIT / 2).await;
            7
        };
        assert_eq!(within(quick, &budget, WORK_LIMIT).await, Some(7));
    }

    /// Waiting on a slow client is not work, and a new unit of work (the
    /// next document of a subscription) starts the count again.
    /// A step that holds the budget (a write and the news of it) is let
    /// finish past the limit; the work is stopped right after it.
    #[tokio::test(start_paused = true)]
    async fn a_held_step_finishes_before_the_limit_stops_the_work() {
        let budget = Arc::new(Budget::new());
        let done = Arc::new(Mutex::new(Vec::new()));
        let work = {
            let (budget, done) = (budget.clone(), done.clone());
            async move {
                {
                    let _hold = budget.hold();
                    tokio::time::sleep(WORK_LIMIT * 2).await;
                    done.lock().unwrap().push("gravou e avisou");
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
                done.lock().unwrap().push("passo seguinte");
            }
        };
        assert!(within(work, &budget, WORK_LIMIT).await.is_none());
        assert_eq!(*done.lock().unwrap(), ["gravou e avisou"]);
        assert!(!budget.held());
        // A held step that ends the work returns its result.
        budget.restart();
        let finished = {
            let budget = budget.clone();
            async move {
                let _hold = budget.hold();
                tokio::time::sleep(WORK_LIMIT * 2).await;
                9
            }
        };
        assert_eq!(within(finished, &budget, WORK_LIMIT).await, Some(9));
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_on_the_client_and_a_new_unit_of_work_do_not_count() {
        let budget = Budget::new();
        let patient = async {
            budget.wait_begins();
            tokio::time::sleep(WORK_LIMIT * 3).await;
            budget.wait_ends();
            tokio::time::sleep(WORK_LIMIT / 2).await;
            "sent"
        };
        let start = Instant::now();
        assert_eq!(within(patient, &budget, WORK_LIMIT).await, Some("sent"));
        assert!(start.elapsed() > WORK_LIMIT * 3);
        budget.restart();
        let many = async {
            for _ in 0..4 {
                tokio::time::sleep(WORK_LIMIT * 2 / 3).await;
                budget.restart();
            }
            "all"
        };
        assert_eq!(within(many, &budget, WORK_LIMIT).await, Some("all"));
        // The same work without the new starts runs past the limit.
        budget.restart();
        let unbroken = tokio::time::sleep(WORK_LIMIT * 8 / 3);
        assert!(within(unbroken, &budget, WORK_LIMIT).await.is_none());
    }

    /// A sink that never takes a frame: a client that stopped reading. Each
    /// frame starts a send that never ends, so flushing and closing never
    /// end either.
    fn stuck() -> impl Sink<Message> + Unpin {
        futures_util::sink::unfold((), |(), _: Message| {
            std::future::pending::<Result<(), std::io::Error>>()
        })
    }

    /// The writer gives up on a client that takes no frame for the stall
    /// limit, and the connection's queue closes with it, so whatever waits
    /// to send learns the connection is gone.
    #[tokio::test(start_paused = true)]
    async fn the_writer_gives_up_on_a_client_that_stops_reading() {
        let (tx, rx) = mpsc::channel::<Out>(4);
        let start = Instant::now();
        let writer = tokio::spawn(write_out(stuck(), rx, SEND_STALL));
        tx.send(Out::Msg(ServerMsg::Pong)).await.ok().unwrap();
        writer.await.unwrap();
        assert!(start.elapsed() >= SEND_STALL);
        assert!(start.elapsed() <= SEND_STALL * 2 + Duration::from_secs(1));
        assert!(tx.send(Out::Msg(ServerMsg::Pong)).await.is_err());
    }
}
