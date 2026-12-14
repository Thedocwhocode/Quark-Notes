//! Helpers shared by the sync tests: a device (its vault folder, the vault,
//! its host and, once started, its client) and a PDF written by hand.
//!
//! Each test file is its own crate and takes only the part it needs, so
//! the rest goes unused there. Each file also sets its own `WAIT`: how long
//! a device waits for something before the test fails.
#![allow(dead_code, reason = "each test file uses a part of these helpers")]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qn_core::{KdfParams, Workspace};
use qn_sync_client::{Event, Host, Status, SyncClient, fetch_header};
use qn_sync_server::{Repo, app};

use super::WAIT;

/// Fast key stretching, so a test makes vaults in milliseconds.
pub const FAST: KdfParams = KdfParams::insecure_fast();
/// The vault password of every test.
pub const PW: &str = "pão de queijo às três da tarde";

/// Starts a real sync server named `name` on a free local port, with
/// `repo` behind it, and gives back its address.
pub async fn serve<R: Repo>(repo: R, name: &str) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app(repo, name).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

/// The sync address of a server listening on `addr`.
pub fn url(addr: SocketAddr) -> String {
    format!("ws://{addr}/v1/sync")
}

/// What the client sees of the app: the open vault and a log of events.
pub struct TestHost {
    pub ws: Mutex<Option<Workspace>>,
    pub events: Mutex<Vec<Event>>,
    /// While set, a send that follows a step which changed notes here fails
    /// as a dropped connection does.
    pub fail_after_changes: AtomicBool,
}

impl Host for TestHost {
    fn with_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        self.ws.lock().unwrap().as_mut().map(f)
    }
    fn on_event(&self, event: Event) {
        self.events.lock().unwrap().push(event);
    }
    fn fail_sends_after_note_changes(&self) -> bool {
        self.fail_after_changes.load(Ordering::SeqCst)
    }
}

/// One device: its vault directory, the vault, and (once started) its client.
pub struct Dev {
    pub dir: tempfile::TempDir,
    pub host: Arc<TestHost>,
    pub client: Option<SyncClient>,
}

impl Dev {
    /// A device on the vault `ws`, kept in `dir`, with no client yet.
    pub fn new(ws: Workspace, dir: tempfile::TempDir) -> Self {
        Self {
            dir,
            host: Arc::new(TestHost {
                ws: Mutex::new(Some(ws)),
                events: Mutex::new(Vec::new()),
                fail_after_changes: AtomicBool::new(false),
            }),
            client: None,
        }
    }

    /// A brand-new account. Returns the device and its recovery phrase.
    pub fn create() -> (Self, String) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
        (Self::new(ws, dir), phrase.expose().to_owned())
    }

    /// A second device of an existing account, linked with the phrase.
    pub async fn link(addr: SocketAddr, phrase: &str) -> Self {
        // The first device uploads its header once its manifest is all on
        // the server, a moment after it logs in.
        let blob = header_blob(
            addr,
            phrase,
            Duration::from_secs(20),
            "the first device uploads its header",
        )
        .await;
        let header = Workspace::open_linked_header(phrase, &blob).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::link(
            dir.path(),
            header,
            phrase,
            "cavalo correto bateria grampo",
            FAST,
        )
        .unwrap();
        Self::new(ws, dir)
    }

    /// A new account with two devices, both started on `addr`: the first
    /// one, and a second linked to it with the recovery phrase.
    pub async fn pair(addr: SocketAddr) -> (Self, Self) {
        let (mut first, phrase) = Self::create();
        first.start(addr).await;
        let mut second = Self::link(addr, &phrase).await;
        second.start(addr).await;
        (first, second)
    }

    /// Runs `f` on the open vault.
    pub fn with<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> R {
        self.host.with_workspace(f).unwrap()
    }

    /// Turns sync on towards `addr`, starts the client and waits until it
    /// is online.
    pub async fn start(&mut self, addr: SocketAddr) {
        self.with(|w| w.enable_sync(&url(addr))).unwrap();
        self.client = Some(SyncClient::start(self.host.clone(), url(addr)));
        self.until("online", |d| d.saw(&Status::Online)).await;
    }

    /// Stops the client, if running, and forgets the events seen so far.
    pub async fn stop(&mut self) {
        if let Some(c) = self.client.take() {
            c.stop().await;
        }
        self.host.events.lock().unwrap().clear();
    }

    /// The running client.
    pub fn client(&self) -> &SyncClient {
        self.client.as_ref().unwrap()
    }

    /// Asks the client to sync now.
    pub fn poke(&self) {
        self.client().poke();
    }

    /// Whether the client reported `status`.
    pub fn saw(&self, status: &Status) -> bool {
        self.saw_event(|e| matches!(e, Event::Status(s) if s == status))
    }

    /// Whether any event the client reported passes `test`.
    pub fn saw_event(&self, test: impl Fn(&Event) -> bool) -> bool {
        self.host.events.lock().unwrap().iter().any(test)
    }

    /// Waits until `cond` holds, failing the test (and naming `what`) after
    /// `WAIT`.
    pub async fn until(&self, what: &str, cond: impl Fn(&Self) -> bool) {
        self.until_or(what, cond, String::new).await;
    }

    /// [`Dev::until`], with `more` saying, when it times out, what else the
    /// failure report should show (the state of other devices, say): a test
    /// that fails only now and then can then be read from one CI log.
    pub async fn until_or(
        &self,
        what: &str,
        cond: impl Fn(&Self) -> bool,
        more: impl Fn() -> String,
    ) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !cond(self) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}; events: {:?}{}",
                self.host.events.lock().unwrap(),
                more()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The text of a note, if this device can read it.
    pub fn body(&self, note: &str) -> Option<String> {
        self.with(|w| w.read_note(note).ok().map(|c| c.body))
    }

    /// Sets the note's text here and asks the client to send it now.
    pub fn write(&self, note: &str, text: &str) {
        self.with(|w| w.set_note_text(note, text).unwrap());
        self.poke();
    }

    /// Waits until the note reads exactly `text` here.
    pub async fn reads(&self, what: &str, note: &str, text: &str) {
        self.until(what, |d| d.body(note).as_deref() == Some(text))
            .await;
    }

    /// Waits until this device has no edit left to send.
    pub async fn sent(&self, what: &str) {
        self.until(what, |d| {
            d.with(|w| w.store().unsynced(10).unwrap().is_empty())
        })
        .await;
    }

    /// Waits until exactly one invitation to a shared note waits here.
    pub async fn invited(&self, what: &str) {
        self.until(what, |d| {
            d.with(|w| w.incoming_shares().unwrap().len()) == 1
        })
        .await;
    }

    /// Waits for the one invite, accepts it, and waits until shared note
    /// `note` reads `text` here.
    pub async fn accepts(&self, note: &str, text: &str) {
        self.invited("the invite").await;
        let invite = self.with(|w| w.incoming_shares().unwrap().remove(0));
        self.with(|w| w.accept_share(invite.id).unwrap());
        self.poke();
        self.reads("the shared note", note, text).await;
    }

    /// This device's share code.
    pub fn code(&self) -> String {
        self.with(|w| w.my_share_code())
    }
}

/// The header another device left on the server for linking with
/// `phrase`, as stored (sealed), waiting up to `wait` for it to be up.
pub async fn header_blob(addr: SocketAddr, phrase: &str, wait: Duration, what: &str) -> Vec<u8> {
    let lookup = Workspace::link_lookup(phrase).unwrap();
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        if let Some(blob) = fetch_header(&url(addr), lookup).await.unwrap() {
            return blob;
        }
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A one-page PDF written by hand whose content stream is `content`.
pub fn pdf_with_content(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>".to_string(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut out = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}
