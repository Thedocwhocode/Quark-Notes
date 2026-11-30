//! Sync and sharing for the window: starts and stops the sync client with
//! the vault, turns its events into messages for the web view, and wraps
//! the sharing calls. Like the rest of the backend it has no Tauri types.

use std::sync::Arc;

use qn_core::{CoreError, SyncChanges, Workspace};
use qn_sync_client::{ClientError, Event, Host, Status, SyncClient, SyncHandle, fetch_header};
use serde::Serialize;

use crate::backend::{Backend, CmdResult, user_error};

/// What the sync screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SyncInfo {
    pub enabled: bool,
    pub server: Option<String>,
    /// `off`, `connecting`, `online` or `offline`.
    pub state: &'static str,
    pub error: Option<String>,
    pub retry_in_secs: Option<u64>,
    /// "qn1:…": what someone needs to share a note with this vault.
    pub share_code: String,
    pub fingerprint: String,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MemberDto {
    pub code: String,
    pub fingerprint: String,
}

pub(crate) type Notifier = Box<dyn Fn(UiEvent) + Send + Sync>;

/// The client and the last status it reported.
pub(crate) struct SyncState {
    client: Option<SyncClient>,
    /// Bumped for every client started, so a stopped client's last words
    /// never overwrite the status of the one that replaced it.
    generation: u64,
    status: Status,
    notifier: Option<Notifier>,
}

impl Default for SyncState {
    fn default() -> Self {
        Self {
            client: None,
            generation: 0,
            status: Status::Stopped,
            notifier: None,
        }
    }
}

/// What one client borrows: the backend, and which client it is.
struct ClientHost {
    backend: Arc<Backend>,
    generation: u64,
}

pub fn client_error(e: ClientError) -> String {
    match e {
        ClientError::Core(e) => user_error(e),
        ClientError::Connect(why) => {
            format!("Não consegui falar com o servidor de sincronização ({why}).")
        }
        ClientError::Closed => "A conexão com o servidor de sincronização caiu.".into(),
        ClientError::Timeout => "O servidor de sincronização não respondeu.".into(),
        ClientError::Protocol(why) => format!("O servidor respondeu algo inesperado ({why})."),
        ClientError::Locked => "O cofre está trancado.".into(),
        ClientError::Stopped => "A sincronização está desligada.".into(),
    }
}

const NOT_SYNCING: &str = "Ative a sincronização e conecte-se ao servidor para compartilhar.";

impl Host for ClientHost {
    fn with_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        self.backend.lock_ws().as_mut().map(f)
    }

    fn on_event(&self, event: Event) {
        let b = &self.backend;
        match event {
            Event::Status(s) => {
                {
                    let mut st = b.sync_state();
                    if st.generation != self.generation {
                        return;
                    }
                    st.status = s;
                }
                if let Ok(info) = b.sync_info() {
                    b.notify(UiEvent::Status(info));
                }
            }
            Event::Changes(c) => b.notify(UiEvent::Changes(c)),
        }
    }
}

impl Backend {
    pub(crate) fn sync_state(&self) -> std::sync::MutexGuard<'_, SyncState> {
        self.sync.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Where sync events go (the window). Set once at start.
    pub fn set_notifier(&self, f: impl Fn(UiEvent) + Send + Sync + 'static) {
        self.sync_state().notifier = Some(Box::new(f));
    }

    fn notify(&self, e: UiEvent) {
        if let Some(n) = &self.sync_state().notifier {
            n(e);
        }
    }

    fn handle(&self) -> Option<SyncHandle> {
        self.sync_state().client.as_ref().map(SyncClient::handle)
    }

    /// Tells the client something changed locally.
    pub(crate) fn poke(&self) {
        if let Some(h) = self.handle() {
            h.poke();
        }
    }

    pub fn sync_info(&self) -> CmdResult<SyncInfo> {
        let (config, share_code, fingerprint) =
            self.with(|ws| Ok((ws.sync_config()?, ws.my_share_code(), ws.my_fingerprint())))?;
        let status = self.sync_state().status.clone();
        let enabled = config.is_some();
        let (state, error, retry) = match (&status, enabled) {
            (_, false) => ("off", None, None),
            (Status::Connecting, _) => ("connecting", None, None),
            (Status::Online, _) => ("online", None, None),
            (Status::Offline { error, retry_in }, _) => (
                "offline",
                Some(error.clone()),
                Some(retry_in.as_secs().max(1)),
            ),
            (Status::Stopped, _) => ("connecting", None, None),
        };
        Ok(SyncInfo {
            enabled,
            server: config.map(|c| c.server),
            state,
            error,
            retry_in_secs: retry,
            share_code,
            fingerprint,
        })
    }

    /// Starts the client if this vault has sync turned on. Called after
    /// the vault opens; must run inside the Tokio runtime.
    pub fn start_sync_if_enabled(self: &Arc<Self>) {
        let server = match self.with(|ws| ws.sync_config()) {
            Ok(Some(c)) => c.server,
            _ => return,
        };
        self.start_client(server);
    }

    fn start_client(self: &Arc<Self>, server: String) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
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
        let old = st.client.replace(SyncClient::start(host, server));
        drop(st);
        drop(old);
    }

    pub(crate) fn stop_client(&self) {
        let mut st = self.sync_state();
        st.generation += 1;
        st.status = Status::Stopped;
        let old = st.client.take();
        drop(st);
        drop(old);
    }

    pub fn sync_enable(self: &Arc<Self>, server: &str) -> CmdResult<SyncInfo> {
        let server = server.trim().to_owned();
        self.with(|ws| ws.enable_sync(&server))?;
        self.stop_client();
        self.start_client(server);
        self.sync_info()
    }

    pub fn sync_disable(&self) -> CmdResult<SyncInfo> {
        self.stop_client();
        self.with(|ws| ws.disable_sync())?;
        let info = self.sync_info()?;
        self.notify(UiEvent::Status(info.clone()));
        Ok(info)
    }

    pub async fn share_note(&self, id: &str, code: &str) -> CmdResult<Vec<MemberDto>> {
        let h = self.handle().ok_or_else(|| NOT_SYNCING.to_string())?;
        h.share(id, code.trim()).await.map_err(client_error)?;
        self.members(id)
    }

    pub async fn unshare_note(&self, id: &str, code: &str) -> CmdResult<Vec<MemberDto>> {
        let h = self.handle().ok_or_else(|| NOT_SYNCING.to_string())?;
        h.unshare(id, code).await.map_err(client_error)?;
        self.members(id)
    }

    pub fn members(&self, id: &str) -> CmdResult<Vec<MemberDto>> {
        self.with(|ws| {
            Ok(ws
                .members(id)?
                .into_iter()
                .map(|m| MemberDto {
                    code: m.code,
                    fingerprint: m.fingerprint,
                })
                .collect())
        })
    }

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
                })
                .collect())
        })
    }

    pub fn accept_share(&self, id: u64) -> CmdResult<String> {
        let note = self.with(|ws| ws.accept_share(id))?;
        self.poke();
        Ok(note)
    }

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
        let server = server.trim().to_owned();
        if !(server.starts_with("wss://") || server.starts_with("ws://")) {
            return Err(user_error(CoreError::Invalid(
                "o endereço do servidor começa com wss:// (ou ws:// numa rede privada)".into(),
            )));
        }
        let lookup = Workspace::link_lookup(phrase).map_err(user_error)?;
        let blob = fetch_header(&server, lookup)
            .await
            .map_err(client_error)?
            .ok_or_else(|| {
                "O servidor não conhece essas palavras. Abra o Quark Notes no outro aparelho com a sincronização ligada e tente de novo.".to_string()
            })?;
        let header = Workspace::open_linked_header(phrase, &blob).map_err(user_error)?;
        let me = Arc::clone(self);
        let (phrase, password, srv) = (phrase.to_owned(), password.to_owned(), server.clone());
        tokio::task::spawn_blocking(move || -> CmdResult<()> {
            std::fs::create_dir_all(me.dir()).map_err(|e| user_error(e.into()))?;
            let mut ws = Workspace::link(me.dir(), header, &phrase, &password, me.kdf())
                .map_err(user_error)?;
            ws.enable_sync(&srv).map_err(user_error)?;
            *me.lock_ws() = Some(ws);
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())??;
        self.start_client(server);
        Ok(())
    }
}
