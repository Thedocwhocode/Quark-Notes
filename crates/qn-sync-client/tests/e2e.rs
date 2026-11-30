//! Whole-system sync tests: real vaults, the real client, a real server
//! (in-memory repository) on a local port.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qn_core::{KdfParams, NoteKind, Workspace};
use qn_sync_client::{Event, Host, Status, SyncClient, fetch_header};
use qn_sync_server::{MemRepo, app};

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "senha-teste-123";
const WAIT: Duration = Duration::from_secs(15);

async fn serve() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app(MemRepo::default(), "e2e"))
            .await
            .unwrap();
    });
    addr
}

fn url(addr: SocketAddr) -> String {
    format!("ws://{addr}/v1/sync")
}

struct TestHost {
    ws: Mutex<Option<Workspace>>,
    events: Mutex<Vec<Event>>,
}

impl Host for TestHost {
    fn with_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        self.ws.lock().unwrap().as_mut().map(f)
    }
    fn on_event(&self, event: Event) {
        self.events.lock().unwrap().push(event);
    }
}

/// One device: its vault directory, the vault, and (once started) its client.
struct Dev {
    _dir: tempfile::TempDir,
    host: Arc<TestHost>,
    client: Option<SyncClient>,
}

impl Dev {
    fn new(ws: Workspace, dir: tempfile::TempDir) -> Self {
        Self {
            _dir: dir,
            host: Arc::new(TestHost {
                ws: Mutex::new(Some(ws)),
                events: Mutex::new(Vec::new()),
            }),
            client: None,
        }
    }

    /// A brand-new account. Returns the device and its recovery phrase.
    fn create() -> (Self, String) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
        (Self::new(ws, dir), phrase.expose().to_owned())
    }

    /// A second device of an existing account, linked with the phrase.
    async fn link(addr: SocketAddr, phrase: &str) -> Self {
        let lookup = Workspace::link_lookup(phrase).unwrap();
        let blob = fetch_header(&url(addr), lookup)
            .await
            .unwrap()
            .expect("the first device uploads its header on login");
        let header = Workspace::open_linked_header(phrase, &blob).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::link(dir.path(), header, phrase, "outra-senha-456", FAST).unwrap();
        Self::new(ws, dir)
    }

    fn with<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> R {
        self.host.with_workspace(f).unwrap()
    }

    async fn start(&mut self, addr: SocketAddr) {
        self.with(|w| w.enable_sync(&url(addr))).unwrap();
        self.client = Some(SyncClient::start(self.host.clone(), url(addr)));
        self.until("online", |d| d.saw(&Status::Online)).await;
    }

    async fn stop(&mut self) {
        if let Some(c) = self.client.take() {
            c.stop().await;
        }
        self.host.events.lock().unwrap().clear();
    }

    fn poke(&self) {
        self.client.as_ref().unwrap().poke();
    }

    fn saw(&self, status: &Status) -> bool {
        self.host
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, Event::Status(s) if s == status))
    }

    async fn until(&self, what: &str, cond: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !cond(self) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}; events: {:?}",
                self.host.events.lock().unwrap()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn body(&self, note: &str) -> Option<String> {
        self.with(|w| w.read_note(note).ok().map(|c| c.body))
    }

    fn folder_names(&self) -> Vec<String> {
        let mut v: Vec<String> =
            self.with(|w| w.folders().unwrap().into_iter().map(|f| f.name).collect());
        v.sort();
        v
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_linked_device_gets_everything_and_both_keep_in_step() {
    let addr = serve().await;
    let (mut a, phrase) = Dev::create();
    // Written before sync was ever turned on: enabling seeds the server.
    let (folder, note) = a.with(|w| {
        let f = w.create_folder("Projetos", None).unwrap();
        let n = w.create_note(Some(&f.id), NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "# Plano\nprimeira linha").unwrap();
        (f.id, n.id)
    });
    a.start(addr).await;

    let mut b = Dev::link(addr, &phrase).await;
    b.start(addr).await;
    b.until("the note to arrive", |d| {
        d.body(&note).as_deref() == Some("# Plano\nprimeira linha")
    })
    .await;
    assert_eq!(b.folder_names(), vec!["Projetos".to_string()]);
    let on_b = b.with(|w| w.read_note(&note).unwrap().note);
    assert_eq!(on_b.folder_id.as_deref(), Some(folder.as_str()));

    // Both edit at once: A types at the end, B pins the note and renames
    // the folder. Every change survives on both.
    a.with(|w| {
        w.set_note_text(&note, "# Plano\nprimeira linha\nsegunda de A")
            .unwrap()
    });
    b.with(|w| {
        w.set_pinned(&note, true).unwrap();
        w.rename_folder(&folder, "Projetos 2026").unwrap();
    });
    a.poke();
    b.poke();
    for d in [&a, &b] {
        d.until("edits to converge", |d| {
            d.body(&note).as_deref() == Some("# Plano\nprimeira linha\nsegunda de A")
                && d.with(|w| w.read_note(&note).unwrap().note.pinned)
                && d.folder_names() == vec!["Projetos 2026".to_string()]
        })
        .await;
    }

    // A note made on B shows up on A, and trashing it travels too.
    let fresh = b.with(|w| {
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "feito no B").unwrap();
        n.id
    });
    b.poke();
    a.until("B's note", |d| {
        d.body(&fresh).as_deref() == Some("feito no B")
    })
    .await;
    b.with(|w| w.trash_note(&fresh).unwrap());
    b.poke();
    a.until("the trash", |d| {
        d.with(|w| w.trashed().unwrap().iter().any(|n| n.id == fresh))
    })
    .await;

    a.stop().await;
    b.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edits_made_offline_go_out_once_on_reconnect() {
    let addr = serve().await;
    let (mut a, phrase) = Dev::create();
    a.start(addr).await;
    let mut b = Dev::link(addr, &phrase).await;
    b.start(addr).await;

    let note = a.with(|w| w.create_note(None, NoteKind::Doc).unwrap().id);
    a.poke();
    b.until("the empty note", |d| d.body(&note).is_some()).await;

    // B goes offline, both edit, B comes back.
    b.stop().await;
    a.with(|w| w.set_note_text(&note, "linha de A").unwrap());
    a.poke();
    b.with(|w| w.set_note_text(&note, "linha de B").unwrap());
    // Wait for A's push to land before B returns.
    a.until("A's push acked", |d| {
        d.with(|w| w.store().unsynced(10).unwrap().is_empty())
    })
    .await;
    b.start(addr).await;
    let expected = |d: &Dev| {
        let body = d.body(&note).unwrap_or_default();
        body.contains("linha de A") && body.contains("linha de B")
    };
    a.until("B's offline edit", expected).await;
    b.until("A's edit", expected).await;
    let settled = a.body(&note);
    assert_eq!(settled, b.body(&note));

    // Reconnecting again sends nothing twice and changes nothing.
    b.stop().await;
    b.start(addr).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(a.body(&note), settled);
    assert_eq!(b.body(&note), settled);
    assert!(b.with(|w| w.store().unsynced(10).unwrap().is_empty()));

    a.stop().await;
    b.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_a_note_with_someone_else() {
    let addr = serve().await;
    let (mut ana, _) = Dev::create();
    let (mut bia, _) = Dev::create();
    ana.start(addr).await;
    bia.start(addr).await;

    let (shared, other) = ana.with(|w| {
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "Lista de compras\nleite").unwrap();
        let o = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&o.id, "Diário").unwrap();
        (n.id, o.id)
    });
    ana.poke();
    let bia_code = bia.with(|w| w.my_share_code());
    let ana_client = ana.client.as_ref().unwrap();
    // The push must reach the server before the grant names the document.
    ana.until("ana's notes on the server", |d| {
        d.with(|w| w.store().unsynced(10).unwrap().is_empty())
    })
    .await;
    ana_client.share(&shared, &bia_code).await.unwrap();
    ana_client.share(&other, &bia_code).await.unwrap();
    assert_eq!(ana.with(|w| w.members(&shared).unwrap()).len(), 1);

    bia.until("two shares in the inbox", |d| {
        d.with(|w| w.incoming_shares().unwrap().len()) == 2
    })
    .await;
    let inbox = bia.with(|w| w.incoming_shares().unwrap());
    let ana_fp = ana.with(|w| w.my_fingerprint());
    assert!(inbox.iter().all(|s| s.from_fingerprint == ana_fp));
    let compras = inbox
        .iter()
        .find(|s| s.title == "Lista de compras")
        .unwrap()
        .id;
    let diario = inbox.iter().find(|s| s.title == "Diário").unwrap().id;
    assert_eq!(bia.with(|w| w.accept_share(compras).unwrap()), shared);
    bia.with(|w| w.decline_share(diario).unwrap());
    bia.poke();
    bia.until("the shared note's text", |d| {
        d.body(&shared).as_deref() == Some("Lista de compras\nleite")
    })
    .await;
    assert!(bia.body(&other).is_none());

    // Bia edits; Ana sees it.
    bia.with(|w| {
        w.set_note_text(&shared, "Lista de compras\nleite\npão")
            .unwrap()
    });
    bia.poke();
    ana.until("bia's edit", |d| {
        d.body(&shared).as_deref() == Some("Lista de compras\nleite\npão")
    })
    .await;

    // Answered shares were acknowledged: a reconnect brings none back.
    bia.stop().await;
    bia.start(addr).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(bia.with(|w| w.incoming_shares().unwrap()).is_empty());

    // Ana stops sharing: Bia keeps her copy but gets no more edits.
    ana.client
        .as_ref()
        .unwrap()
        .unshare(&shared, &bia_code)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    ana.with(|w| w.set_note_text(&shared, "segredo novo").unwrap());
    ana.poke();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(
        bia.body(&shared).as_deref(),
        Some("Lista de compras\nleite\npão")
    );

    ana.stop().await;
    bia.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreachable_server_reports_offline_and_sharing_needs_a_line() {
    // Bind and drop a port so nothing listens there.
    let addr = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let (mut a, _) = Dev::create();
    let note = a.with(|w| w.create_note(None, NoteKind::Doc).unwrap().id);
    a.with(|w| w.enable_sync(&url(addr))).unwrap();
    a.client = Some(SyncClient::start(a.host.clone(), url(addr)));
    a.until("offline", |d| {
        d.host
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, Event::Status(Status::Offline { .. })))
    })
    .await;
    let code = Dev::create().0.with(|w| w.my_share_code());
    let err = a.client.as_ref().unwrap().share(&note, &code).await;
    assert!(err.is_err());
    // Locking the vault stops the client.
    *a.host.ws.lock().unwrap() = None;
    a.client.take().unwrap().stop().await;
    assert!(a.saw(&Status::Stopped));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn linking_with_an_unknown_phrase_finds_nothing() {
    let addr = serve().await;
    let (_, phrase) = Dev::create();
    let lookup = Workspace::link_lookup(&phrase).unwrap();
    assert_eq!(fetch_header(&url(addr), lookup).await.unwrap(), None);
}
