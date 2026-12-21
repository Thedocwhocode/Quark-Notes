//! Keeps an open vault in step with a Quark Notes sync server.
//!
//! The vault's sync logic lives in `qn-core` and never touches the network
//! ([`Workspace::sync_handle`] takes a message and returns the replies).
//! This crate is the courier between that logic and a WebSocket: it dials
//! the server, carries frames both ways, sends a ping every 30 seconds,
//! notices a dead line and dials again with growing pauses.
//!
//! The app owns the [`Workspace`]; the client borrows it for each message
//! through [`Host::with_workspace`], so the app can keep editing while the
//! connection is open.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use qn_core::proto::{ClientMsg, PROTOCOL_VERSION, Role, ServerMsg, decode, encode};
use qn_core::{CoreError, SyncChanges, SyncSession, Workspace};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(30);
/// No frame at all for this long (pings get pongs) means the line is dead.
const SILENCE_LIMIT: Duration = Duration::from_secs(75);
/// Local edits are pushed on [`SyncClient::poke`]; this timer is the net
/// under it, for changes made without a poke.
const POLL_EVERY: Duration = Duration::from_secs(5);
/// A poke waits this long, so a burst of keystrokes goes out as one batch.
const PUSH_DELAY: Duration = Duration::from_millis(250);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(60);
/// A connection that stayed up this long resets the pause to the first one.
const STABLE_AFTER: Duration = Duration::from_secs(30);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// What the app lends the client.
pub trait Host: Send + Sync + 'static {
    /// Runs `f` on the open vault, or returns `None` when it is locked
    /// (the client then stops).
    fn with_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R>;

    /// Called from the client's task; keep it quick (send it on to the UI).
    fn on_event(&self, event: Event);

    /// Tests only: `true` makes a send fail, as a lost connection does,
    /// whenever the step before it changed notes on this device, so a test
    /// can check that those changes still reach the screen.
    #[cfg(feature = "test-faults")]
    fn fail_sends_after_note_changes(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Online,
    /// Not connected; trying again in `retry_in` unless stopped.
    Offline {
        error: String,
        retry_in: Duration,
    },
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Status(Status),
    /// Boxed: the changes are far larger than a status, and most events
    /// are statuses.
    Changes(Box<SyncChanges>),
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("could not reach the sync server: {0}")]
    Connect(String),
    #[error("the connection to the sync server dropped")]
    Closed,
    #[error("the sync server stopped answering")]
    Timeout,
    #[error("the sync server sent something this app does not understand: {0}")]
    Protocol(String),
    #[error("the vault is locked")]
    Locked,
    #[error("sync is stopped")]
    Stopped,
    #[error(transparent)]
    Core(#[from] CoreError),
}

type Reply = oneshot::Sender<Result<(), ClientError>>;

/// Something to do on the vault with the live session; its messages go out
/// right after.
type Action =
    Box<dyn FnOnce(&mut Workspace, &mut SyncSession) -> Result<Vec<ClientMsg>, CoreError> + Send>;

enum Cmd {
    Poke,
    Act { f: Action, reply: Reply },
    Stop,
}

/// A running connection loop. Dropping it stops the loop.
pub struct SyncClient {
    handle: SyncHandle,
    task: Option<tokio::task::JoinHandle<()>>,
}

/// A cheap, cloneable way to talk to a running client. Unlike the client
/// itself, dropping a handle leaves the loop running.
#[derive(Clone)]
pub struct SyncHandle {
    tx: mpsc::UnboundedSender<Cmd>,
}

impl SyncClient {
    /// Starts syncing with `url` (`wss://…/v1/sync`). Must be called from
    /// inside a Tokio runtime.
    pub fn start<H: Host>(host: Arc<H>, url: String) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(host, url, rx));
        Self {
            handle: SyncHandle { tx },
            task: Some(task),
        }
    }

    /// A handle for sending the client commands; it can be cloned and kept elsewhere.
    pub fn handle(&self) -> SyncHandle {
        self.handle.clone()
    }

    /// Stops the loop and waits for it to close the connection.
    pub async fn stop(mut self) {
        let _ = self.handle.tx.send(Cmd::Stop);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

/// The client answers everything its handle does (share, unshare, roles,
/// devices, compaction).
impl std::ops::Deref for SyncClient {
    type Target = SyncHandle;
    fn deref(&self) -> &SyncHandle {
        &self.handle
    }
}

impl Drop for SyncClient {
    /// Stops the loop at once: a dropped client never touches the vault
    /// again. Aborting is safe because the loop only uses the vault inside
    /// synchronous calls, never across an `.await`.
    fn drop(&mut self) {
        let _ = self.handle.tx.send(Cmd::Stop);
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl SyncHandle {
    /// Tells the client the vault changed locally, so it pushes now.
    pub fn poke(&self) {
        let _ = self.tx.send(Cmd::Poke);
    }

    /// Shares a note with the owner of `code`, as an editor. Needs a live
    /// connection.
    pub async fn share(&self, note: &str, code: &str) -> Result<(), ClientError> {
        self.share_as(note, code, Role::Editor).await
    }

    /// Shares a note with the owner of `code`, as an editor or a reader.
    pub async fn share_as(&self, note: &str, code: &str, role: Role) -> Result<(), ClientError> {
        let (note, code) = (note.to_owned(), code.to_owned());
        self.act(move |w, s| {
            // Pending pushes go first, so the server knows the note before
            // the grant names it.
            let mut out = w.sync_poll(s)?;
            match w.share_note(s, &note, &code, role) {
                Ok(more) => out.extend(more),
                Err(e) => {
                    // Nothing is sent: give back what the poll claimed.
                    s.release(&out);
                    return Err(e);
                }
            }
            Ok(out)
        })
        .await
    }

    /// Removes someone from a note and gives the note a new key that only
    /// the remaining members get.
    pub async fn unshare(&self, note: &str, code: &str) -> Result<(), ClientError> {
        let (note, code) = (note.to_owned(), code.to_owned());
        self.act(move |w, s| {
            // The removal and the new key epoch are written locally in one
            // step. The poll sends the epoch; the removal itself goes only
            // once the server has stored it (on its `Ack`), so the server
            // already turns back edits under the old key when the removal
            // lands. Both are kept on disk until the server confirms them.
            w.unshare_note(s, &note, &code)?;
            w.sync_poll(s)
        })
        .await
    }

    /// Accepts the notice that someone on our notes changed their keys
    /// ([`Workspace::incoming_handovers`]): their old identity comes off
    /// those notes under a new key, and they are shared again with the new
    /// one, with the same role, once the removal is through. Needs a live
    /// connection, with the list of people read.
    pub async fn accept_handover(&self, id: u64) -> Result<(), ClientError> {
        self.act(move |w, s| {
            w.accept_handover(s, id)?;
            w.sync_poll(s)
        })
        .await
    }

    /// Makes a member a reader or an editor.
    pub async fn set_role(&self, note: &str, code: &str, role: Role) -> Result<(), ClientError> {
        let (note, code) = (note.to_owned(), code.to_owned());
        self.act(move |w, s| w.set_member_role(s, &note, &code, role))
            .await
    }

    /// Asks for this account's devices; they arrive as
    /// [`SyncChanges::devices`].
    pub async fn list_devices(&self) -> Result<(), ClientError> {
        self.act(|w, s| w.list_devices(s)).await
    }

    /// Asks how much of this account's room on the server is used; the
    /// answer arrives as [`SyncChanges::usage`].
    pub async fn usage(&self) -> Result<(), ClientError> {
        self.act(|w, s| w.sync_usage(s)).await
    }

    /// Revokes another device of this account (hex id from the list).
    pub async fn revoke_device(&self, device: &str) -> Result<(), ClientError> {
        let device = device.to_owned();
        self.act(move |w, s| w.revoke_device(s, &device)).await
    }

    /// Asks the server to delete this account and what it keeps of it
    /// (protocol 23); the answer arrives as [`SyncChanges::account_deleted`]
    /// or [`SyncChanges::account_delete_refused`].
    pub async fn delete_account(&self) -> Result<(), ClientError> {
        self.act(|w, s| w.delete_account(s)).await
    }

    /// Folds the server's history of one of our notes into one snapshot.
    pub async fn compact(&self, note: &str) -> Result<(), ClientError> {
        let note = note.to_owned();
        self.act(move |w, s| {
            let mut out = w.sync_poll(s)?;
            match w.compact_note(s, &note) {
                Ok(more) => out.extend(more),
                Err(e) => {
                    // Nothing is sent: give back what the poll claimed.
                    s.release(&out);
                    return Err(e);
                }
            }
            Ok(out)
        })
        .await
    }

    /// Runs `f` on the workspace inside the live session and sends the messages it
    /// gives; `Stopped` when the client is gone.
    async fn act(
        &self,
        f: impl FnOnce(&mut Workspace, &mut SyncSession) -> Result<Vec<ClientMsg>, CoreError>
        + Send
        + 'static,
    ) -> Result<(), ClientError> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(Cmd::Act {
                f: Box::new(f),
                reply,
            })
            .map_err(|_| ClientError::Stopped)?;
        rx.await.map_err(|_| ClientError::Stopped)?
    }
}

/// Installs rustls's ring provider, once; later calls do nothing.
fn install_crypto() {
    // tokio-tungstenite's rustls build leaves the provider choice to us.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// The WebSocket settings: messages and frames capped at the protocol's `MAX_FRAME`.
fn ws_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(qn_core::proto::MAX_FRAME))
        .max_frame_size(Some(qn_core::proto::MAX_FRAME))
}

/// Opens the WebSocket to `url`; `Timeout` after `CONNECT_TIMEOUT`.
async fn dial(url: &str) -> Result<Socket, ClientError> {
    install_crypto();
    let connect = tokio_tungstenite::connect_async_with_config(url, Some(ws_config()), true);
    match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
        Err(_) => Err(ClientError::Timeout),
        Ok(Err(e)) => Err(ClientError::Connect(e.to_string())),
        Ok(Ok((ws, _))) => Ok(ws),
    }
}

/// Sends the messages as binary frames, flushed once at the end; `Closed` when the
/// socket is gone.
async fn send(ws: &mut Socket, msgs: Vec<ClientMsg>) -> Result<(), ClientError> {
    for m in msgs {
        let frame = encode(&m).map_err(|e| ClientError::Protocol(e.to_string()))?;
        ws.feed(Message::Binary(frame.into()))
            .await
            .map_err(|_| ClientError::Closed)?;
    }
    ws.flush().await.map_err(|_| ClientError::Closed)
}

/// The next server message, skipping pings and text.
async fn next_msg(ws: &mut Socket) -> Result<ServerMsg, ClientError> {
    loop {
        match ws.next().await {
            Some(Ok(Message::Binary(b))) => {
                return decode(&b).map_err(|e| ClientError::Protocol(e.to_string()));
            }
            None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Err(ClientError::Closed),
            Some(Ok(_)) => {}
        }
    }
}

/// For linking a new device: asks the server, before logging in, for the
/// vault header stored under `lookup` (from [`Workspace::link_lookup`]).
/// `None` means the server holds none for that recovery phrase.
pub async fn fetch_header(url: &str, lookup: [u8; 32]) -> Result<Option<Vec<u8>>, ClientError> {
    let mut ws = dial(url).await?;
    let work = async {
        match next_msg(&mut ws).await? {
            ServerMsg::Challenge { protocol, .. } if protocol == PROTOCOL_VERSION => {}
            ServerMsg::Challenge { protocol, .. } => {
                return Err(ClientError::Protocol(format!(
                    "the server speaks protocol {protocol}; this app speaks {PROTOCOL_VERSION}"
                )));
            }
            other => {
                return Err(ClientError::Protocol(format!(
                    "expected a challenge, got {other:?}"
                )));
            }
        }
        send(
            &mut ws,
            vec![ClientMsg::FetchHeader {
                lookup: qn_core::proto::Fixed(lookup),
            }],
        )
        .await?;
        loop {
            match next_msg(&mut ws).await? {
                ServerMsg::Header { blob } => {
                    // A closure, as this crate does not name `serde_bytes`.
                    #[allow(clippy::redundant_closure_for_method_calls)]
                    let blob = blob.map(|b| b.into_vec());
                    return Ok(blob);
                }
                ServerMsg::Error { message, .. } => return Err(ClientError::Protocol(message)),
                _ => {}
            }
        }
    };
    let out = tokio::time::timeout(CONNECT_TIMEOUT, work)
        .await
        .map_err(|_| ClientError::Timeout)?;
    let _ = ws.close(None).await;
    out
}

enum Exit {
    Stop,
    Locked,
}

/// `d` plus a random part of up to a quarter of it.
fn jitter(d: Duration) -> Duration {
    // Up to a quarter more, so many devices do not knock at once.
    let mut b = [0u8; 2];
    let _ = getrandom::fill(&mut b);
    let frac = u16::from_le_bytes(b) as u64 * 250 / u16::MAX as u64;
    d + d * frac as u32 / 1000
}

/// The client's loop: runs a session, and after each failure waits a backoff that
/// doubles up to `MAX_RETRY` (reset after a stable session) before trying again. Stops
/// on `Stop`, when the client is dropped, or when the workspace is locked.
async fn run<H: Host>(host: Arc<H>, url: String, mut rx: mpsc::UnboundedReceiver<Cmd>) {
    let mut pause = FIRST_RETRY;
    loop {
        host.on_event(Event::Status(Status::Connecting));
        let started = Instant::now();
        let err = match session(&*host, &url, &mut rx).await {
            Ok(Exit::Stop) | Ok(Exit::Locked) => break,
            Err(e) => e,
        };
        if started.elapsed() >= STABLE_AFTER {
            pause = FIRST_RETRY;
        }
        let retry_in = jitter(pause);
        tracing::info!(error = %err, ?retry_in, "sync offline");
        host.on_event(Event::Status(Status::Offline {
            error: err.to_string(),
            retry_in,
        }));
        // Wait, still answering the app: shares need a connection.
        let wake = tokio::time::sleep(retry_in);
        tokio::pin!(wake);
        let stop = loop {
            tokio::select! {
                _ = &mut wake => break false,
                cmd = rx.recv() => match cmd {
                    None | Some(Cmd::Stop) => break true,
                    Some(Cmd::Poke) => {}
                    Some(Cmd::Act { reply, .. }) => {
                        let _ = reply.send(Err(ClientError::Core(CoreError::Invalid(
                            "connect to the sync server first".into(),
                        ))));
                    }
                }
            }
        };
        if stop {
            break;
        }
        pause = (pause * 2).min(MAX_RETRY);
    }
    host.on_event(Event::Status(Status::Stopped));
}

/// Sends what a step of the session (a server message handled, a poll)
/// produced. `notes_changed` is whether that step changed notes here; under
/// the `test-faults` feature the host can make such a send fail as a
/// dropped connection would.
async fn send_step<H: Host>(
    host: &H,
    ws: &mut Socket,
    msgs: Vec<ClientMsg>,
    notes_changed: bool,
) -> Result<(), ClientError> {
    #[cfg(feature = "test-faults")]
    if notes_changed && host.fail_sends_after_note_changes() {
        return Err(ClientError::Closed);
    }
    #[cfg(not(feature = "test-faults"))]
    let _ = (host, notes_changed);
    send(ws, msgs).await
}

/// Tells the screen what changed on this device (notes put back from
/// before a change of keys, files that came back). Called before anything
/// is sent, since a send that fails ends the session and its record of
/// changes with it, and once more when the session ends for any reason.
fn emit_changes<H: Host>(host: &H, s: &mut SyncSession) {
    let changes = s.take_changes();
    if !changes.is_empty() {
        host.on_event(Event::Changes(Box::new(changes)));
    }
}

/// One poll of the vault and the send of what it asks for. `Some` ends the
/// session with that result (the vault was locked, the poll failed or the
/// send did); `None` keeps it going.
async fn poll_and_send<H: Host>(
    host: &H,
    ws: &mut Socket,
    s: &mut SyncSession,
) -> Option<Result<Exit, ClientError>> {
    let out = match host.with_workspace(|w| w.sync_poll(s)) {
        None => return Some(Ok(Exit::Locked)),
        Some(Err(e)) => return Some(Err(e.into())),
        Some(Ok(out)) => out,
    };
    // What the poll changed here (notes put back from before a change of
    // keys) reaches the screen now, even if the send below fails.
    let notes_changed = s.notes_changed();
    emit_changes(host, s);
    send_step(host, ws, out, notes_changed).await.err().map(Err)
}

/// One connection to the server: handles its messages, the app's commands, pings
/// and polls until it fails or is told to stop; what it changed here reaches the app
/// either way.
async fn session<H: Host>(
    host: &H,
    url: &str,
    rx: &mut mpsc::UnboundedReceiver<Cmd>,
) -> Result<Exit, ClientError> {
    let mut ws = dial(url).await?;
    let mut s = SyncSession::new();
    let mut ping = tokio::time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut poll = tokio::time::interval_at(Instant::now() + POLL_EVERY, POLL_EVERY);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_heard = Instant::now();
    let mut soon: Option<Instant> = None;

    let result = loop {
        tokio::select! {
            frame = ws.next() => {
                let msg = match frame {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break Err(ClientError::Closed),
                    Some(Ok(Message::Binary(b))) => {
                        last_heard = Instant::now();
                        match decode::<ServerMsg>(&b) {
                            Ok(m) => m,
                            Err(e) => break Err(ClientError::Protocol(e.to_string())),
                        }
                    }
                    Some(Ok(_)) => {
                        last_heard = Instant::now();
                        continue;
                    }
                };
                let was_ready = s.is_ready();
                let out = match host.with_workspace(|w| w.sync_handle(&mut s, msg)) {
                    None => break Ok(Exit::Locked),
                    Some(Err(e)) => break Err(e.into()),
                    Some(Ok(out)) => out,
                };
                // A message from the server can run a poll (notes put back
                // from before a change of keys): the screen hears of it
                // before the send, which may fail.
                let notes_changed = s.notes_changed();
                emit_changes(host, &mut s);
                if let Err(e) = send_step(host, &mut ws, out, notes_changed).await {
                    break Err(e);
                }
                if !was_ready && s.is_ready() {
                    host.on_event(Event::Status(Status::Online));
                }
                // Work that waited for a document to be read (an edit, a
                // note carried from before a change of keys) goes out now,
                // not on the next tick of the timer.
                if s.take_poll_wanted() {
                    soon.get_or_insert_with(|| Instant::now() + PUSH_DELAY);
                }
            }
            cmd = rx.recv() => {
                let (out, reply) = match cmd {
                    None | Some(Cmd::Stop) => break Ok(Exit::Stop),
                    Some(Cmd::Poke) => {
                        soon.get_or_insert_with(|| Instant::now() + PUSH_DELAY);
                        continue;
                    }
                    Some(Cmd::Act { f, reply }) => {
                        let r = host.with_workspace(|w| f(w, &mut s));
                        emit_changes(host, &mut s);
                        match r {
                            None => break Ok(Exit::Locked),
                            Some(r) => (r, Some(reply)),
                        }
                    }
                };
                match out {
                    Ok(msgs) => {
                        let sent = send(&mut ws, msgs).await;
                        let failed = sent.is_err();
                        if let Some(r) = reply {
                            let _ = r.send(sent.as_ref().map(|_| ()).map_err(|_| ClientError::Closed));
                        }
                        if failed {
                            break Err(ClientError::Closed);
                        }
                    }
                    Err(e) => match reply {
                        Some(r) => {
                            let _ = r.send(Err(e.into()));
                        }
                        None => break Err(e.into()),
                    },
                }
            }
            _ = tokio::time::sleep_until(soon.unwrap_or_else(Instant::now)), if soon.is_some() => {
                soon = None;
                if let Some(end) = poll_and_send(host, &mut ws, &mut s).await {
                    break end;
                }
            }
            _ = ping.tick() => {
                if last_heard.elapsed() > SILENCE_LIMIT {
                    break Err(ClientError::Timeout);
                }
                if let Err(e) = send(&mut ws, vec![ClientMsg::Ping]).await {
                    break Err(e);
                }
            }
            _ = poll.tick() => {
                soon = None;
                if let Some(end) = poll_and_send(host, &mut ws, &mut s).await {
                    break end;
                }
            }
        }
    };
    // Whatever ended the session, what it changed here is not lost with it.
    emit_changes(host, &mut s);
    if result.is_ok() {
        let _ = ws.close(None).await;
    }
    result
}
