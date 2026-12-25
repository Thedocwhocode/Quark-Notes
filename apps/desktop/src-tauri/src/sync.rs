//! Sync and sharing for the window: starts and stops the sync client with
//! the vault, turns its events into messages for the web view, and wraps
//! the sharing calls. Like the rest of the backend it has no Tauri types.

use std::sync::Arc;

use qn_core::proto::Role;
use qn_core::{
    ACCOUNT_CLOSED_TEXT, ACCOUNT_DELETED_TEXT, Contact, OLD_ACCOUNT_KEY_FOREIGN,
    OLD_ACCOUNT_LEFT_OPEN, OldAccountNotice, SyncChanges, Workspace, check_server_url,
};
use qn_sync_client::{ClientError, Event, Host, Status, SyncClient, SyncHandle, fetch_header};
use serde::Serialize;

use crate::backend::{Backend, CmdResult, user_error};
use crate::msg::Msg;

/// What the sync screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SyncInfo {
    pub enabled: bool,
    pub server: Option<String>,
    /// `off`, `connecting`, `online` or `offline`.
    pub state: &'static str,
    pub error: Option<Msg>,
    pub retry_in_secs: Option<u64>,
    /// "qn1:…": what someone needs to share a note with this vault.
    pub share_code: String,
    pub fingerprint: String,
    /// Another device changed the vault's keys and the server closed this
    /// device's account: it joins the new one with the new phrase.
    pub account_closed: bool,
    /// The server said this vault's account is deleted (protocol 23), from
    /// another device: nothing of it is left there, and this device's copy
    /// is all there is (it can be deleted here too).
    pub account_deleted: bool,
    /// This device moved to new keys but the old account stayed open on the
    /// server: `left_open` (the change was made before v0.9.54) or
    /// `key_foreign` (the server holds another ML-DSA key for it). Shown
    /// until the person dismisses it, after reconnects too.
    pub old_account_notice: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiEvent {
    Status(SyncInfo),
    Changes(SyncChanges),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingShareDto {
    pub id: u64,
    pub title: String,
    pub kind: String,
    pub from_code: String,
    pub from_fingerprint: String,
    /// `editor` or `reader`.
    pub role: String,
    /// We have dealt with this person before.
    pub known_sender: bool,
    /// We compared fingerprints with them and marked them verified.
    pub verified_sender: bool,
    /// The name the user gave the sender, or empty.
    pub from_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MemberDto {
    pub code: String,
    pub fingerprint: String,
    pub role: String,
    /// The name the user gave this person, or empty.
    pub name: String,
    /// The invite waits for this person to open the updated app once (their
    /// ML-KEM card, entrega 8b).
    pub waiting: bool,
}

/// The role the window names, "editor" or "reader"; anything else is refused.
fn parse_role(role: &str) -> CmdResult<Role> {
    match role {
        "editor" => Ok(Role::Editor),
        "reader" => Ok(Role::Reader),
        _ => Err(Msg::new("share_role_unknown").with("role", role)),
    }
}

pub(crate) type Notifier = Arc<dyn Fn(UiEvent) + Send + Sync>;

/// The parts of [`SyncInfo`] that live in the vault. Kept here so a status
/// change from the client never has to wait for the vault lock.
#[derive(Clone, Debug)]
struct BaseInfo {
    server: Option<String>,
    share_code: String,
    fingerprint: String,
    account_closed: bool,
    /// Said by the server this session, never kept in the vault: the next
    /// login hears it again.
    account_deleted: bool,
    old_account_notice: Option<OldAccountNotice>,
}

/// The answer to a request to delete the account (see
/// `account_delete.rs`): what the server deleted (`None` when it only said
/// the account was deleted before), or why it refused, in plain words.
pub(crate) type DeletionAnswer = Result<Option<qn_core::DeletedOnServer>, String>;

/// The client and the last status it reported.
pub(crate) struct SyncState {
    client: Option<SyncClient>,
    /// The server the running client talks to, set and cleared with
    /// `client`: a request to delete the account goes out only through a
    /// client for the server it was meant for.
    client_server: Option<String>,
    /// Bumped for every client started or stopped, so a stopped client's
    /// last words never reach the vault or the window.
    generation: u64,
    status: Status,
    base: Option<BaseInfo>,
    notifier: Option<Notifier>,
    /// Who waits for the server's answer to a request to delete the
    /// account, if one went out, with the generation of the client it went
    /// through: only that client's answer counts.
    deletion: Option<(u64, tokio::sync::oneshot::Sender<DeletionAnswer>)>,
    /// How many times the client was told of a local change, client or not:
    /// lets tests check that a change reaches sync, even a failed one.
    #[cfg(test)]
    pub(crate) pokes: usize,
}

impl Default for SyncState {
    fn default() -> Self {
        Self {
            client: None,
            client_server: None,
            generation: 0,
            status: Status::Stopped,
            base: None,
            notifier: None,
            deletion: None,
            #[cfg(test)]
            pokes: 0,
        }
    }
}

/// What the sync screen shows, from the vault's settings and the client's status. The
/// account counts as closed as soon as the client's error says so.
fn build_info(base: &BaseInfo, status: &Status) -> SyncInfo {
    let enabled = base.server.is_some();
    // The vault records the closed account once the server says so; the
    // status says it first, before the window asks the vault again.
    let account_closed = base.account_closed
        || matches!(status, Status::Offline { error, .. } if error.contains(ACCOUNT_CLOSED_TEXT));
    let account_deleted = base.account_deleted
        || matches!(status, Status::Offline { error, .. } if error.contains(ACCOUNT_DELETED_TEXT));
    let (state, error, retry) = match (status, enabled) {
        (_, false) => ("off", None, None),
        (Status::Connecting, _) => ("connecting", None, None),
        (Status::Online, _) => ("online", None, None),
        (Status::Offline { error, retry_in }, _) => (
            "offline",
            // The client's own words, in English: shown as the detail.
            Some(Msg::new("sync_offline").with("detail", error)),
            Some(retry_in.as_secs().max(1)),
        ),
        (Status::Stopped, _) => ("offline", Some(Msg::new("sync_stopped")), None),
    };
    SyncInfo {
        enabled,
        server: base.server.clone(),
        state,
        error,
        retry_in_secs: retry,
        share_code: base.share_code.clone(),
        fingerprint: base.fingerprint.clone(),
        account_closed: enabled && account_closed,
        account_deleted: enabled && account_deleted,
        old_account_notice: base.old_account_notice.map(|n| match n {
            OldAccountNotice::LeftOpen => "left_open",
            OldAccountNotice::KeyForeign => "key_foreign",
        }),
    }
}

/// The old account left open, when the client's error says so. The vault
/// records it before the error is raised; the status says it first, so the
/// cached screen info keeps it once the connection comes back.
fn notice_in(status: &Status) -> Option<OldAccountNotice> {
    let Status::Offline { error, .. } = status else {
        return None;
    };
    if error.contains(OLD_ACCOUNT_LEFT_OPEN) {
        Some(OldAccountNotice::LeftOpen)
    } else if error.contains(OLD_ACCOUNT_KEY_FOREIGN) {
        Some(OldAccountNotice::KeyForeign)
    } else {
        None
    }
}

/// What one client borrows: the backend, and which client it is.
struct ClientHost {
    backend: Arc<Backend>,
    generation: u64,
}

/// What another device left on `server` for the recovery `phrase`: the
/// sealed vault header a device needs to join that vault, whether it is
/// new here ([`Backend::link_device`]) or follows a change of keys.
///
/// The other device says it is in sync a moment before that header goes up
/// (it waits for the whole manifest), so a phrase the server does not know
/// yet is asked for a few more times before it is called unknown.
pub(crate) async fn linked_header_blob(server: &str, phrase: &str) -> CmdResult<Vec<u8>> {
    let lookup = Workspace::link_lookup(phrase).map_err(user_error)?;
    for wait in LINK_WAITS {
        if let Some(blob) = fetch_header(server, lookup).await.map_err(client_error)? {
            return Ok(blob);
        }
        tokio::time::sleep(wait).await;
    }
    fetch_header(server, lookup)
        .await
        .map_err(client_error)?
        .ok_or_else(|| Msg::new("link_phrase_unknown"))
}

/// How long to wait before each new try of [`linked_header_blob`]: 7 s in
/// all, and few enough tries for the server's own limit on them.
const LINK_WAITS: [std::time::Duration; 3] = [
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(2),
    std::time::Duration::from_secs(4),
];

/// A sync client error as the message the window shows.
pub fn client_error(e: ClientError) -> Msg {
    match e {
        ClientError::Core(e) => user_error(e),
        ClientError::Connect(why) => Msg::new("sync_unreachable").with("detail", why),
        ClientError::Closed => Msg::new("sync_connection_dropped"),
        ClientError::Timeout => Msg::new("sync_timeout"),
        ClientError::Protocol(why) => Msg::new("sync_protocol").with("detail", why),
        ClientError::Locked => crate::backend::locked(),
        ClientError::Stopped => Msg::new("sync_off"),
    }
}

/// The message for sharing while sync is off: it needs the server.
fn not_syncing() -> Msg {
    Msg::new("sync_needed_to_share")
}

impl ClientHost {
    /// Whether this host still belongs to the running client. A replaced or stopped client
    /// must not touch the vault, and its events are ignored.
    fn current(&self) -> bool {
        self.backend.sync_state().generation == self.generation
    }
}

impl Host for ClientHost {
    fn with_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        // A replaced client must not touch the vault (it may belong to
        // another server by now).
        if !self.current() {
            return None;
        }
        self.backend.lock_ws().as_mut().map(f)
    }

    fn on_event(&self, event: Event) {
        let b = &self.backend;
        match event {
            Event::Status(s) => {
                let info = {
                    let mut st = b.sync_state();
                    if st.generation != self.generation {
                        return;
                    }
                    let notice = notice_in(&s);
                    st.status = s;
                    let status = st.status.clone();
                    st.base.as_mut().map(|base| {
                        if notice.is_some() {
                            base.old_account_notice = notice;
                        }
                        build_info(base, &status)
                    })
                };
                if let Some(info) = info {
                    b.notify(UiEvent::Status(info));
                }
            }
            Event::Changes(c) => {
                // The vault just recorded that this account was closed, or
                // the server said it is deleted: the cached screen info says
                // so from now on, since the status that follows only says
                // the connection dropped. An answer to this device's own
                // request to delete the account goes to whoever waits for
                // it, not to the screen.
                let answer = match (&c.account_deleted, &c.account_delete_refused) {
                    (Some(d), _) => Some(Ok(d.deleted)),
                    (None, Some(why)) => Some(Err(why.clone())),
                    (None, None) => None,
                };
                let info = if c.account_closed || answer.is_some() {
                    let mut st = b.sync_state();
                    if st.generation != self.generation {
                        return;
                    }
                    // Only the client the request went through answers it;
                    // a client started since (another server) never does.
                    let mine = self.generation;
                    let waiter = answer.and_then(|a| {
                        st.deletion
                            .take_if(|(g, _)| *g == mine)
                            .map(|(_, w)| (w, a))
                    });
                    let asked = waiter.is_some();
                    if let Some((w, a)) = waiter {
                        let _ = w.send(a);
                    }
                    let status = st.status.clone();
                    let deleted = c.account_deleted.is_some() && !asked;
                    if c.account_closed || deleted {
                        st.base.as_mut().map(|base| {
                            base.account_closed |= c.account_closed;
                            base.account_deleted |= deleted;
                            build_info(base, &status)
                        })
                    } else {
                        None
                    }
                } else {
                    None
                };
                if self.current() {
                    if let Some(info) = info {
                        b.notify(UiEvent::Status(info));
                    }
                    b.notify(UiEvent::Changes(*c));
                }
            }
        }
    }
}

impl Backend {
    /// The sync state, behind its lock; a panic elsewhere never poisons it for good.
    pub(crate) fn sync_state(&self) -> std::sync::MutexGuard<'_, SyncState> {
        self.sync
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Where sync events go (the window). Set once at start.
    pub fn set_notifier(&self, f: impl Fn(UiEvent) + Send + Sync + 'static) {
        self.sync_state().notifier = Some(Arc::new(f));
    }

    /// Calls the notifier outside the sync lock, so a slow window never
    /// holds up the client.
    fn notify(&self, e: UiEvent) {
        let n = self.sync_state().notifier.clone();
        if let Some(n) = n {
            n(e);
        }
    }

    /// A handle to the running client, if sync is on.
    fn handle(&self) -> Option<SyncHandle> {
        self.sync_state().client.as_ref().map(SyncClient::handle)
    }

    /// [`Backend::handle`] for the rest of the crate.
    pub(crate) fn sync_handle(&self) -> Option<SyncHandle> {
        self.handle()
    }

    /// Registers `answer` to hear the reply to a request to delete the
    /// account and gives the running client to send it through, both under
    /// one lock, so the reply counts only from that client. The client must
    /// talk to `server`, the one the request was meant for: checked under
    /// the same lock, so a switch to another server can't slip in between.
    /// Nothing is registered when sync is not running
    /// (`account_delete_offline`) or runs for another server
    /// (`account_delete_server_changed`).
    pub(crate) fn await_deletion(
        &self,
        server: &str,
        answer: tokio::sync::oneshot::Sender<DeletionAnswer>,
    ) -> CmdResult<SyncHandle> {
        let mut st = self.sync_state();
        let Some(handle) = st.client.as_ref().map(SyncClient::handle) else {
            return Err(Msg::new("account_delete_offline"));
        };
        if st.client_server.as_deref() != Some(server) {
            return Err(Msg::new("account_delete_server_changed"));
        }
        st.deletion = Some((st.generation, answer));
        Ok(handle)
    }

    /// Whether a request to delete the account waits for its answer: lets
    /// tests check that a step refused meanwhile left it alone.
    #[cfg(test)]
    pub(crate) fn deletion_awaited(&self) -> bool {
        self.sync_state().deletion.is_some()
    }

    /// Forgets a request to delete the account whose answer is no longer
    /// waited for.
    pub(crate) fn forget_deletion(&self) {
        self.sync_state().deletion = None;
    }

    /// Tells the client something changed locally.
    pub(crate) fn poke(&self) {
        #[cfg(test)]
        {
            self.sync_state().pokes += 1;
        }
        if let Some(h) = self.handle() {
            h.poke();
        }
    }

    /// What the sync screen shows. Also keeps it for later events, without forgetting a
    /// closed account that the client recorded after the vault was read.
    pub fn sync_info(&self) -> CmdResult<SyncInfo> {
        let mut base = self.with(|ws| {
            Ok(BaseInfo {
                server: ws.sync_config()?.map(|c| c.server),
                share_code: ws.my_share_code(),
                fingerprint: ws.my_fingerprint(),
                account_closed: ws.account_closed_here()?,
                account_deleted: false,
                old_account_notice: ws.old_account_notice()?,
            })
        })?;
        let mut st = self.sync_state();
        // The vault was read before this lock was taken: a closure the
        // client recorded in between (`Event::Changes`) is newer than that
        // read, and a closed account never opens again. The flag stays for
        // the same identity; joining the new keys makes a new identity
        // (another fingerprint), which starts from the vault's own answer.
        // The same for a deletion the server told this session about, which
        // the vault never keeps.
        if let Some(old) = st
            .base
            .as_ref()
            .filter(|old| old.fingerprint == base.fingerprint)
        {
            base.account_closed |= old.account_closed;
            // A deletion is the word of one server: another server may
            // still keep the account, and must be asked itself.
            base.account_deleted |= old.account_deleted && old.server == base.server;
        }
        // Likewise a notice the client recorded in between; dismissing it
        // clears the cache first (`dismiss_old_account_notice`).
        if base.old_account_notice.is_none() {
            base.old_account_notice = st.base.as_ref().and_then(|old| old.old_account_notice);
        }
        let info = build_info(&base, &st.status);
        st.base = Some(base);
        Ok(info)
    }

    /// Starts the client if this vault has sync turned on. Called after
    /// the vault opens; must run inside the Tokio runtime.
    pub fn start_sync_if_enabled(self: &Arc<Self>) {
        let server = match self.with(|ws| ws.sync_config()) {
            Ok(Some(c)) => c.server,
            _ => return,
        };
        // Fill the cached screen info first, so the client's first status
        // reaches the window.
        let _ = self.sync_info();
        self.start_client(server);
    }

    /// Starts a client for `server` in place of any running one. Without a Tokio runtime
    /// it stops sync instead, so the screen says it is stopped.
    fn start_client(self: &Arc<Self>, server: String) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            // No runtime to run on: the screen says sync is stopped.
            self.stop_client();
            return;
        };
        let _guard = rt.enter();
        let mut st = self.sync_state();
        st.generation += 1;
        st.status = Status::Connecting;
        let host = Arc::new(ClientHost {
            backend: Arc::clone(self),
            generation: st.generation,
        });
        st.client_server = Some(server.clone());
        // A deletion waiting on the old client will never hear from it:
        // dropping its sender ends the wait now, as unanswered.
        st.deletion = None;
        let old = st.client.replace(SyncClient::start(host, server));
        drop(st);
        drop(old);
    }

    /// Stops the client, if any. The generation moves on first, so the old client's last
    /// events change nothing.
    pub(crate) fn stop_client(&self) {
        let mut st = self.sync_state();
        st.generation += 1;
        st.status = Status::Stopped;
        st.client_server = None;
        // As in `start_client`: the wait ends now, as unanswered.
        st.deletion = None;
        let old = st.client.take();
        drop(st);
        drop(old);
    }

    /// Turns sync on with `server`. The old client stops before the vault points elsewhere;
    /// if the vault refuses, the old setup starts again.
    pub fn sync_enable(self: &Arc<Self>, server: &str) -> CmdResult<SyncInfo> {
        let server = check_server_url(server).map_err(user_error)?;
        // The old client stops before the vault points elsewhere, so it can
        // never push to or pull from the wrong server.
        self.stop_client();
        if let Err(e) = self.with(|ws| ws.enable_sync(&server)) {
            self.start_sync_if_enabled();
            return Err(e);
        }
        let _ = self.sync_info();
        self.start_client(server);
        self.sync_info()
    }

    /// Stops the client and switches sync off on this device; the window hears the new status.
    pub fn sync_disable(&self) -> CmdResult<SyncInfo> {
        self.stop_client();
        self.with(qn_core::Workspace::disable_sync)?;
        let info = self.sync_info()?;
        self.notify(UiEvent::Status(info.clone()));
        Ok(info)
    }

    /// The person read the notice that the old account stayed open: it goes
    /// from the vault and the cached screen info; the window hears the new state.
    pub fn dismiss_old_account_notice(&self) -> CmdResult<SyncInfo> {
        self.with(qn_core::Workspace::dismiss_old_account_notice)?;
        if let Some(base) = self.sync_state().base.as_mut() {
            base.old_account_notice = None;
        }
        let info = self.sync_info()?;
        self.notify(UiEvent::Status(info.clone()));
        Ok(info)
    }

    /// Shares note `id` with share code `code` as `role`, then returns the note's people.
    /// Needs sync.
    pub async fn share_note(&self, id: &str, code: &str, role: &str) -> CmdResult<Vec<MemberDto>> {
        let role = parse_role(role)?;
        // Sharing hands the note's text to someone else: a guarded note is
        // shared only while the sensitive notes are open, as it is
        // exported (phase 20, 8b2b3). The drawer answers first; without
        // sync nothing can go, so nothing is written in the access diary
        // (phase 20, 8c).
        let Some(h) = self.handle() else {
            let guarded = self.with(|ws| ws.note_guarded(id))?;
            self.sensitive_pass(guarded)?;
            return Err(not_syncing());
        };
        self.with_access(
            crate::sensitive::Access::on(qn_core::AccessAction::Share, id, ""),
            |_| Ok(()),
        )?;
        h.share_as(id, code.trim(), role)
            .await
            .map_err(client_error)?;
        self.members(id)
    }

    /// Changes the role of `code` on note `id`, then returns the note's people. Needs sync.
    pub async fn set_member_role(
        &self,
        id: &str,
        code: &str,
        role: &str,
    ) -> CmdResult<Vec<MemberDto>> {
        let role = parse_role(role)?;
        let h = self.handle().ok_or_else(not_syncing)?;
        h.set_role(id, code, role).await.map_err(client_error)?;
        self.members(id)
    }

    /// Asks the server for this account's devices; the list arrives as a
    /// `changes` event with `devices`.
    pub async fn list_devices(&self) -> CmdResult<()> {
        let h = self.handle().ok_or_else(not_syncing)?;
        h.list_devices().await.map_err(client_error)
    }

    /// Asks the server how much of this account's room is used; the answer
    /// arrives as a `changes` event with `usage`.
    pub async fn sync_usage(&self) -> CmdResult<()> {
        let h = self.handle().ok_or_else(not_syncing)?;
        h.usage().await.map_err(client_error)
    }

    /// Revokes another device of this account, by the hex id from the list. Needs sync.
    pub async fn revoke_device(&self, device: &str) -> CmdResult<()> {
        let h = self.handle().ok_or_else(not_syncing)?;
        h.revoke_device(device).await.map_err(client_error)
    }

    /// The saved contacts, each with the fingerprint of its share code.
    pub fn contacts(&self) -> CmdResult<Vec<Contact>> {
        self.with(|ws| ws.contacts())
    }

    /// Names a person (an empty name clears it) and returns the contacts.
    pub fn name_contact(&self, code: &str, name: &str) -> CmdResult<Vec<Contact>> {
        self.with(|ws| {
            ws.name_contact(code, name)?;
            ws.contacts()
        })
    }

    /// Marks a person as verified or not, and returns the contacts.
    pub fn verify_contact(&self, code: &str, verified: bool) -> CmdResult<Vec<Contact>> {
        self.with(|ws| {
            ws.verify_contact(code, verified)?;
            ws.contacts()
        })
    }

    /// Whether this device may change note `id`.
    pub fn note_writable(&self, id: &str) -> CmdResult<bool> {
        self.with(|ws| ws.is_writable(id))
    }

    /// Removes `code` from note `id`, which gets a new key, then returns the note's people.
    /// Needs sync.
    pub async fn unshare_note(&self, id: &str, code: &str) -> CmdResult<Vec<MemberDto>> {
        let h = self.handle().ok_or_else(not_syncing)?;
        h.unshare(id, code).await.map_err(client_error)?;
        self.members(id)
    }

    /// The people on note `id`, with role, name and fingerprint.
    pub fn members(&self, id: &str) -> CmdResult<Vec<MemberDto>> {
        self.with(|ws| {
            Ok(ws
                .members(id)?
                .into_iter()
                .map(|m| MemberDto {
                    code: m.code,
                    fingerprint: m.fingerprint,
                    role: m.role,
                    name: m.name,
                    waiting: m.waiting,
                })
                .collect())
        })
    }

    /// Shares waiting for an answer, as the window lists them.
    pub fn incoming_shares(&self) -> CmdResult<Vec<IncomingShareDto>> {
        self.with(|ws| {
            Ok(ws
                .incoming_shares()?
                .into_iter()
                .map(|s| IncomingShareDto {
                    id: s.id,
                    title: s.title,
                    kind: s.kind,
                    from_code: s.from_code,
                    from_fingerprint: s.from_fingerprint,
                    role: s.role,
                    known_sender: s.known_sender,
                    verified_sender: s.verified_sender,
                    from_name: s.from_name,
                })
                .collect())
        })
    }

    /// Adds a shared note to this vault, tells sync, and returns the note's id.
    pub fn accept_share(&self, id: u64) -> CmdResult<String> {
        let note = self.with(|ws| ws.accept_share(id))?;
        self.poke();
        Ok(note)
    }

    /// Turns a share down and tells sync.
    pub fn decline_share(&self, id: u64) -> CmdResult<()> {
        self.with(|ws| ws.decline_share(id))?;
        self.poke();
        Ok(())
    }

    /// Sets this computer up as another device of an existing account: the
    /// recovery phrase finds and opens the vault header the other device
    /// left on the server, and `password` becomes this device's password.
    pub async fn link_device(
        self: &Arc<Self>,
        server: &str,
        phrase: &str,
        password: &str,
    ) -> CmdResult<()> {
        if self.status() != "none" {
            return Err(Msg::new("vault_exists_here"));
        }
        let server = check_server_url(server).map_err(user_error)?;
        let blob = linked_header_blob(&server, phrase).await?;
        let header = Workspace::open_linked_header(phrase, &blob).map_err(user_error)?;
        self.stop_client();
        let me = Arc::clone(self);
        let (phrase, password, srv) = (
            zeroize::Zeroizing::new(phrase.to_owned()),
            zeroize::Zeroizing::new(password.to_owned()),
            server,
        );
        tokio::task::spawn_blocking(move || -> CmdResult<()> {
            std::fs::create_dir_all(me.dir()).map_err(|e| user_error(e.into()))?;
            let mut ws = Workspace::link(me.dir(), header, &phrase, &password, me.kdf())
                .map_err(user_error)?;
            // The vault is already here; a sync setting that fails to save
            // leaves sync off rather than losing the new vault.
            let _ = ws.enable_sync(&srv);
            me.open_vault(ws);
            Ok(())
        })
        .await
        .map_err(Msg::internal)??;
        self.start_sync_if_enabled();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qn_core::KdfParams;
    use qn_engine_client::EngineClient;

    /// A fresh vault with sync turned on, pointed at a port nobody serves.
    /// The directory is returned so the vault outlives the test's body.
    fn synced_backend() -> (tempfile::TempDir, Backend) {
        let dir = tempfile::tempdir().unwrap();
        let b = Backend::new(
            dir.path().join("vault"),
            EngineClient::new(dir.path().join("sem-motor")),
            KdfParams::insecure_fast(),
        );
        b.create("pão de queijo às três da tarde").unwrap();
        b.with(|ws| ws.enable_sync("ws://127.0.0.1:9")).unwrap();
        (dir, b)
    }

    /// A request to delete the account goes out only through a client for
    /// the server it was meant for: a switch to another server between the
    /// deletion's check and its request leaves nothing registered and
    /// nothing sent; a client stopped while the request waits ends the
    /// wait; with sync stopped, nothing is registered either.
    #[test]
    fn a_deletion_waits_only_on_a_client_for_its_own_server() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _in_rt = rt.enter();
        let (_dir, b) = synced_backend();
        let b = Arc::new(b);
        let first = b.sync_enable("ws://127.0.0.1:9").unwrap().server.unwrap();
        let second = b.sync_enable("ws://127.0.0.1:10").unwrap().server.unwrap();
        assert_ne!(first, second);
        let (tx, _rx) = tokio::sync::oneshot::channel();
        assert_eq!(
            b.await_deletion(&first, tx).err(),
            Some(Msg::new("account_delete_server_changed")),
            "the client now talks to another server"
        );
        assert!(b.sync_state().deletion.is_none());
        // A wait ends at once, unanswered, when its client goes, instead of
        // holding "Apagar a conta" until the deadline.
        let ended = |b: &Backend, mut rx: tokio::sync::oneshot::Receiver<DeletionAnswer>| {
            b.sync_state().deletion.is_none()
                && matches!(
                    rx.try_recv(),
                    Err(tokio::sync::oneshot::error::TryRecvError::Closed)
                )
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        assert!(b.await_deletion(&second, tx).is_ok());
        assert!(b.sync_state().deletion.is_some());
        // `sync_enable` stops the old client first; a client started in its
        // place directly (as at unlock) ends the wait as well.
        b.start_client(first.clone());
        assert!(ended(&b, rx), "a client for another server took its place");
        let (tx, rx) = tokio::sync::oneshot::channel();
        assert!(b.await_deletion(&first, tx).is_ok());
        b.stop_client();
        assert!(ended(&b, rx), "sync stopped");
        let (tx, _rx) = tokio::sync::oneshot::channel();
        assert_eq!(
            b.await_deletion(&first, tx).err(),
            Some(Msg::new("account_delete_offline")),
            "no client, no request"
        );
    }

    /// The client can record the closed account (`Event::Changes`) after
    /// `sync_info` read the vault and before it took the sync lock. The
    /// cached screen info must not lose that closure to the older read; a
    /// new identity (joining the new keys) starts from the vault's answer.
    #[test]
    fn a_closure_seen_while_the_vault_was_read_stays_for_the_same_identity() {
        let (_dir, b) = synced_backend();
        assert!(!b.sync_info().unwrap().account_closed);
        // The closure reaches the cache; the vault read already done says
        // nothing of it yet.
        b.sync_state().base.as_mut().unwrap().account_closed = true;
        assert!(
            b.sync_info().unwrap().account_closed,
            "a closed account never opens again"
        );
        b.sync_state().base.as_mut().unwrap().fingerprint = "outra identidade".into();
        assert!(
            !b.sync_info().unwrap().account_closed,
            "a new identity starts from the vault's answer"
        );
    }

    /// The notice that the old account stayed open (v0.9.54) comes from the
    /// client's error first, outlives the reconnect that clears that error,
    /// and goes only when the person dismisses it.
    #[test]
    fn the_old_account_notice_stays_until_dismissed() {
        let (_dir, b) = synced_backend();
        assert_eq!(b.sync_info().unwrap().old_account_notice, None);
        let offline = Status::Offline {
            error: format!("invalid data: {OLD_ACCOUNT_LEFT_OPEN}"),
            retry_in: std::time::Duration::from_secs(1),
        };
        {
            let mut st = b.sync_state();
            let notice = notice_in(&offline);
            assert_eq!(notice, Some(OldAccountNotice::LeftOpen));
            st.base.as_mut().unwrap().old_account_notice = notice;
            st.status = Status::Online;
        }
        let info = b.sync_info().unwrap();
        assert_eq!(info.state, "online");
        assert_eq!(info.old_account_notice, Some("left_open"));
        let info = b.dismiss_old_account_notice().unwrap();
        assert_eq!(info.old_account_notice, None);
        assert_eq!(b.sync_info().unwrap().old_account_notice, None);
        assert_eq!(notice_in(&Status::Online), None);
    }

    /// A change that fails after writing part of its work (a note made, then
    /// the step after it refused, as in a failed mind map conversion) still
    /// tells sync, so what it left reaches the other devices.
    #[test]
    fn a_change_that_fails_after_writing_still_tells_sync() {
        let (_dir, b) = synced_backend();
        let before = b.sync_state().pokes;
        let made = std::cell::RefCell::new(String::new());
        let out: CmdResult<()> = b.change(|ws| {
            *made.borrow_mut() = ws.create_note(None, qn_core::NoteKind::Doc)?.id;
            Err(qn_core::CoreError::Invalid(
                "the step after the note".into(),
            ))
        });
        assert!(out.is_err());
        assert_eq!(b.sync_state().pokes, before + 1);
        let id = made.into_inner();
        let notes = b.with(|ws| ws.notes(None)).unwrap();
        assert!(notes.iter().any(|n| n.id == id), "the note it made stays");
        // A change that succeeds tells sync too.
        b.change(|ws| ws.create_note(None, qn_core::NoteKind::Doc))
            .unwrap();
        assert_eq!(b.sync_state().pokes, before + 2);
    }
}
