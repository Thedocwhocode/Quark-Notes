//! Whole-system sync tests: real vaults, the real client, a real server
//! (in-memory repository) on a local port.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::{Dev, FAST, PW, header_blob, pdf_with_content, serve as serve_repo, url};
use qn_core::proto::Role;
use qn_core::{ChatMessage, NoteKind, Workspace};
use qn_sync_client::{ClientError, Event, Status, SyncClient, fetch_header};
use qn_sync_server::{Access, MemRepo, Repo};

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(15);

async fn serve() -> SocketAddr {
    serve_keeping().await.0
}

/// A server whose repository the test can look into afterwards.
async fn serve_keeping() -> (SocketAddr, MemRepo) {
    let repo = MemRepo::default();
    (serve_repo(repo.clone(), "e2e").await, repo)
}

/// A relay in front of the server that the test can hold shut: while shut,
/// bytes going either way wait in the relay (nothing is dropped), so the
/// test decides which of two devices' messages reaches the server first.
async fn relay(to: SocketAddr) -> (SocketAddr, tokio::sync::watch::Sender<bool>) {
    let (gate, open) = tokio::sync::watch::channel(true);
    let (_cut, era) = tokio::sync::watch::channel(0u64);
    (relay_with(to, open.clone(), open, era).await, gate)
}

/// [`relay`], plus a cut: bumping it drops every connection made before,
/// with whatever waits in the relay for them, as a connection lost before
/// those bytes left the device would.
async fn relay_cut(
    to: SocketAddr,
) -> (
    SocketAddr,
    tokio::sync::watch::Sender<bool>,
    tokio::sync::watch::Sender<u64>,
) {
    let (gate, open) = tokio::sync::watch::channel(true);
    let (cut, era) = tokio::sync::watch::channel(0u64);
    (relay_with(to, open.clone(), open, era).await, gate, cut)
}

/// A relay with a gate for each way: `up` holds what the device sends,
/// `down` what the server sends back. With only `down` shut, the server
/// gets the device's messages and acts on them, and the device hears
/// nothing of it yet.
async fn relay_split(
    to: SocketAddr,
) -> (
    SocketAddr,
    tokio::sync::watch::Sender<bool>,
    tokio::sync::watch::Sender<bool>,
) {
    let (up, up_open) = tokio::sync::watch::channel(true);
    let (down, down_open) = tokio::sync::watch::channel(true);
    let (_cut, era) = tokio::sync::watch::channel(0u64);
    (relay_with(to, up_open, down_open, era).await, up, down)
}

async fn relay_with(
    to: SocketAddr,
    up: tokio::sync::watch::Receiver<bool>,
    down: tokio::sync::watch::Receiver<bool>,
    era: tokio::sync::watch::Receiver<u64>,
) -> SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    async fn pipe(
        mut from: tokio::net::tcp::OwnedReadHalf,
        mut into: tokio::net::tcp::OwnedWriteHalf,
        mut open: tokio::sync::watch::Receiver<bool>,
        era: tokio::sync::watch::Receiver<u64>,
    ) {
        let born = *era.borrow();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match from.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            if open.wait_for(|o| *o).await.is_err()
                || *era.borrow() != born
                || into.write_all(&buf[..n]).await.is_err()
            {
                break;
            }
        }
        let _ = into.shutdown().await;
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((inner, _)) = listener.accept().await {
            let Ok(outer) = tokio::net::TcpStream::connect(to).await else {
                continue;
            };
            let (ir, iw) = inner.into_split();
            let (or, ow) = outer.into_split();
            tokio::spawn(pipe(ir, ow, up.clone(), era.clone()));
            tokio::spawn(pipe(or, iw, down.clone(), era.clone()));
        }
    });
    addr
}

/// `N` new accounts, all made first and then each started in turn, with
/// sync on and the client online at `addr`.
async fn online<const N: usize>(addr: SocketAddr) -> [Dev; N] {
    let mut devs: [Dev; N] = std::array::from_fn(|_| Dev::create().0);
    for d in &mut devs {
        d.start(addr).await;
    }
    devs
}

/// An account on two devices that both read one note ("# Antes\nda
/// troca"), with the first one stopped again. Returns the first device
/// (stopped), the second (online), the phrase and the note.
async fn two_devices_then_one_offline(addr: SocketAddr) -> (Dev, Dev, String, String) {
    let (mut a, old_phrase) = Dev::create();
    let note = a.new_note("# Antes\nda troca");
    a.start(addr).await;
    let mut b = Dev::link(addr, &old_phrase).await;
    b.start(addr).await;
    b.reads("the note on the other device", &note, "# Antes\nda troca")
        .await;
    a.stop().await;
    (a, b, old_phrase, note)
}

/// The owner shares `note` with `editor` as an editor, then with `reader`
/// as a reader.
async fn share_editor_and_reader(owner: &Dev, note: &str, editor: &str, reader: &str) {
    owner.client().share(note, editor).await.unwrap();
    owner
        .client()
        .share_as(note, reader, Role::Reader)
        .await
        .unwrap();
}

/// What only these tests ask of a device.
impl Dev {
    /// Waits until no share this device made is still waiting to go out.
    async fn delivered(&self, what: &str) {
        self.until(what, |d| {
            d.with(|w| w.store().meta("pending_shares").unwrap().is_none())
        })
        .await;
    }

    /// The device list the client reported last, if it reported one.
    fn devices(&self) -> Option<Vec<qn_core::DeviceView>> {
        self.host
            .events
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Changes(c) => c.devices.clone(),
                _ => None,
            })
    }

    /// Turns sync back on for a device whose account was closed while it
    /// was away, waits until it says so, and stops its client again.
    async fn learns_account_closed(&mut self, addr: SocketAddr) {
        self.with(|w| w.enable_sync(&url(addr))).unwrap();
        self.client = Some(SyncClient::start(self.host.clone(), url(addr)));
        self.until("B learns its account was closed", |d| {
            d.with(|w| w.account_closed_here().unwrap())
        })
        .await;
        self.stop().await;
    }

    /// Waits until this device brought everything it carried from its old
    /// account.
    async fn nothing_left_to_bring(&self) {
        self.until("nothing left to bring", |d| {
            let left = d.with(|w| w.carry_left().unwrap());
            left.notes == 0 && left.files == 0
        })
        .await;
    }

    /// A new note here that reads `text`; returns its id.
    fn new_note(&self, text: &str) -> String {
        self.with(|w| {
            let n = w.create_note(None, NoteKind::Doc).unwrap();
            w.set_note_text(&n.id, text).unwrap();
            n.id
        })
    }

    /// A new note that reads `text`, sent to the server before this
    /// returns (waiting names `what`); returns its id.
    async fn posted_note(&self, what: &str, text: &str) -> String {
        let note = self.new_note(text);
        self.poke();
        self.sent(what).await;
        note
    }

    /// The names of this device's folders, sorted.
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
    b.reads("the note to arrive", &note, "# Plano\nprimeira linha")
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
    let fresh = b.new_note("feito no B");
    b.poke();
    a.reads("B's note", &fresh, "feito no B").await;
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
async fn the_assistant_s_memory_travels_and_forgetting_it_reaches_every_device() {
    let addr = serve().await;
    let (mut a, phrase) = Dev::create();
    let (fact, chat) = a.with(|w| {
        let f = w.remember("Me chame de Luiz").unwrap();
        let (c, _) = w
            .start_chat_with(&[ChatMessage::user("quando volto?")])
            .unwrap();
        (f.id, c.id)
    });
    a.start(addr).await;
    let mut b = Dev::link(addr, &phrase).await;
    b.start(addr).await;
    b.until("the memory and the conversation", |d| {
        d.with(|w| {
            w.facts()
                .unwrap()
                .iter()
                .any(|f| f.text == "Me chame de Luiz")
                && w.chat(&chat).map(|m| m.len() == 1).unwrap_or(false)
        })
    })
    .await;
    // Still not notes on the other device either.
    assert!(b.with(|w| w.notes(None).unwrap().is_empty()));

    // B answers in the conversation and forgets the memory; A follows.
    b.with(|w| {
        w.add_chat_messages(&chat, &[ChatMessage::assistant("Em março.")])
            .unwrap();
        w.forget_fact(&fact).unwrap();
    });
    b.poke();
    a.until("the forgetting and the answer", |d| {
        d.with(|w| {
            w.facts().unwrap().is_empty()
                && w.store().note(&fact).is_err()
                && w.chat(&chat).map(|m| m.len() == 2).unwrap_or(false)
        })
    })
    .await;

    a.stop().await;
    b.stop().await;
}

/// The titles and completion days of a device's tasks, sorted by title.
fn task_titles(d: &Dev, today: qn_core::planner::Date) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = d.with(|w| {
        w.tasks(today)
            .unwrap()
            .tasks
            .into_iter()
            .map(|t| (t.title, t.done_on.is_some()))
            .collect()
    });
    all.sort();
    all
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tasks_travel_and_two_devices_editing_one_task_keep_both_changes() {
    use qn_core::NewTaskPlace;
    use qn_core::planner::{Date, Lang};
    let today = Date::from_ymd(2026, 12, 7).unwrap();
    let addr = serve().await;
    let (mut a, mut b) = Dev::pair(addr).await;
    // Both offline, each makes its first task: each makes its own list.
    a.stop().await;
    b.stop().await;
    let add = |d: &Dev, line: &str| {
        d.with(|w| {
            w.add_task(line, today, Lang::Pt, NewTaskPlace::default())
                .unwrap()
        })
    };
    add(&a, "Do A");
    let from_b = add(&b, "Do B");
    a.start(addr).await;
    b.start(addr).await;
    a.poke();
    b.poke();
    let both = vec![("Do A".to_string(), false), ("Do B".to_string(), false)];
    for d in [&a, &b] {
        d.until("both lists joined", |d| task_titles(d, today) == both)
            .await;
    }
    // Still not notes on either device.
    assert!(b.with(|w| w.notes(None).unwrap().is_empty()));

    // B goes offline and completes B's task while A renames it.
    b.stop().await;
    let mut renamed = from_b.clone();
    renamed.title = "Do B, revisto".into();
    a.with(|w| w.update_task(from_b.clone(), renamed).unwrap());
    b.with(|w| w.complete_task(&from_b.id, today).unwrap());
    b.start(addr).await;
    a.poke();
    b.poke();
    let merged = vec![
        ("Do A".to_string(), false),
        ("Do B, revisto".to_string(), true),
    ];
    for d in [&a, &b] {
        d.until("the rename and the completion", |d| {
            task_titles(d, today) == merged
        })
        .await;
    }
    a.stop().await;
    b.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edits_made_offline_go_out_once_on_reconnect() {
    let addr = serve().await;
    let (mut a, mut b) = Dev::pair(addr).await;

    let note = a.with(|w| w.create_note(None, NoteKind::Doc).unwrap().id);
    a.poke();
    b.until("the empty note", |d| d.body(&note).is_some()).await;

    // B goes offline, both edit, B comes back.
    b.stop().await;
    a.write(&note, "linha de A");
    b.with(|w| w.set_note_text(&note, "linha de B").unwrap());
    // Wait for A's push to land before B returns.
    a.sent("A's push acked").await;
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
    let [mut ana, mut bia] = online(addr).await;

    let (shared, other) = ana.with(|w| {
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "Lista de compras\nleite").unwrap();
        let o = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&o.id, "Diário").unwrap();
        (n.id, o.id)
    });
    ana.poke();
    let bia_code = bia.code();
    let ana_client = ana.client();
    // The push must reach the server before the grant names the document.
    ana.sent("ana's notes on the server").await;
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
    bia.reads("the shared note's text", &shared, "Lista de compras\nleite")
        .await;
    assert!(bia.body(&other).is_none());

    // Bia edits; Ana sees it.
    bia.write(&shared, "Lista de compras\nleite\npão");
    ana.reads("bia's edit", &shared, "Lista de compras\nleite\npão")
        .await;

    // Answered shares were acknowledged: a reconnect brings none back.
    bia.stop().await;
    bia.start(addr).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(bia.with(|w| w.incoming_shares().unwrap()).is_empty());

    // Ana stops sharing: Bia keeps her copy but gets no more edits.
    ana.client().unshare(&shared, &bia_code).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    ana.write(&shared, "segredo novo");
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(
        bia.body(&shared).as_deref(),
        Some("Lista de compras\nleite\npão")
    );

    ana.stop().await;
    bia.stop().await;
}

/// Comments travel with the note: an editor comments under a name of her
/// own, the owner's device shows the thread on the same words with that
/// name, and the owner's reply reaches the editor (phase 17, deliverable 4a).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comments_reach_everyone_who_shares_the_note() {
    let addr = serve().await;
    let [mut ana, mut bia] = online(addr).await;

    let note = ana
        .posted_note("the note on the server", "Introdução\nresultado bom")
        .await;
    let bia_code = bia.code();
    ana.client().share(&note, &bia_code).await.unwrap();
    bia.accepts(&note, "Introdução\nresultado bom").await;

    // Bia comments on "resultado" (chars 11..20) under her own name.
    bia.with(|w| {
        let at = w.read_note(&note).unwrap().version;
        let ops = vec![
            qn_core::CommentOp::SetName {
                name: "Bia Orientadora".into(),
            },
            qn_core::CommentOp::Comment {
                seen: None,
                id: "c1".into(),
                from: 11,
                to: 20,
                text: "Cite a fonte.".into(),
            },
        ];
        w.comments_apply(&note, ops, &at).unwrap()
    });
    bia.poke();
    let seen = |d: &Dev, replies: usize| {
        d.with(|w| {
            let at = w.read_note(&note).unwrap().version;
            w.comments_read(&note, &at)
                .is_ok_and(|v| v.threads.len() == 1 && v.threads[0].comments.len() == replies + 1)
        })
    };
    ana.until("bia's comment", |d| seen(d, 0)).await;
    let view = ana.with(|w| {
        let at = w.read_note(&note).unwrap().version;
        w.comments_read(&note, &at).unwrap()
    });
    let thread = &view.threads[0];
    assert_eq!(thread.quote, "resultado");
    assert_eq!((thread.from, thread.to), (11, 20));
    assert_eq!(thread.place, qn_core::CommentPlace::Here);
    assert_eq!(thread.comments[0].name, "Bia Orientadora");
    assert!(!thread.comments[0].mine);

    // Ana answers; the reply reaches Bia, marked as not hers.
    ana.with(|w| {
        let at = w.read_note(&note).unwrap().version;
        let ops = vec![qn_core::CommentOp::Reply {
            id: "c2".into(),
            parent: "c1".into(),
            text: "Feito.".into(),
        }];
        w.comments_apply(&note, ops, &at).unwrap()
    });
    ana.poke();
    bia.until("ana's reply", |d| seen(d, 1)).await;
    let reply = bia.with(|w| {
        let at = w.read_note(&note).unwrap().version;
        w.comments_read(&note, &at).unwrap().threads[0].comments[1].clone()
    });
    assert_eq!(reply.text, "Feito.");
    assert!(!reply.mine);

    ana.stop().await;
    bia.stop().await;
}

/// Suggested changes travel like comments, and accepting one changes the
/// text on every device; accepted on two devices at once (one of them
/// offline), the proposed words still read once everywhere (phase 17,
/// deliverable 4b).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_suggestion_accepted_on_two_devices_at_once_reads_once_everywhere() {
    let addr = serve().await;
    let [mut ana, mut bia] = online(addr).await;
    let note = ana
        .posted_note("the note on the server", "Introdução\nresultado bom")
        .await;
    ana.client().share(&note, &bia.code()).await.unwrap();
    bia.accepts(&note, "Introdução\nresultado bom").await;
    let suggest = |d: &Dev, id: &str, from, to, text: &str| {
        d.with(|w| {
            let at = w.read_note(&note).unwrap().version;
            let op = qn_core::CommentOp::Suggest {
                seen: None,
                id: id.into(),
                from,
                to,
                text: text.into(),
            };
            w.comments_apply(&note, vec![op], &at).unwrap()
        });
        d.poke();
    };
    let accept = |d: &Dev, id: &str| {
        d.with(|w| {
            let at = w.read_note(&note).unwrap().version;
            let op = qn_core::CommentOp::Accept { id: id.into() };
            w.comments_apply(&note, vec![op], &at).unwrap()
        })
    };
    let state = |d: &Dev, id: &str| {
        d.with(|w| {
            let at = w.read_note(&note).unwrap().version;
            w.comments_read(&note, &at).ok().and_then(|v| {
                v.suggestions
                    .into_iter()
                    .find(|s| s.id == id)
                    .map(|s| s.state)
            })
        })
    };
    use qn_core::SuggestionState::{Accepted, Open};

    // Bia proposes other words; Ana sees them and accepts.
    suggest(&bia, "s1", 21, 24, "excelente");
    ana.until("bia's suggestion", |d| state(d, "s1") == Some(Open))
        .await;
    assert!(accept(&ana, "s1").text_changed);
    ana.poke();
    bia.reads(
        "the accepted words",
        &note,
        "Introdução\nresultado excelente",
    )
    .await;
    assert_eq!(state(&bia, "s1"), Some(Accepted));

    // Both accept the next one while Bia is offline.
    suggest(&bia, "s2", 0, 10, "Introdução geral");
    ana.until("the second suggestion", |d| state(d, "s2") == Some(Open))
        .await;
    bia.sent("everything sent").await;
    bia.stop().await;
    accept(&ana, "s2");
    ana.poke();
    ana.sent("ana's acceptance sent").await;
    accept(&bia, "s2");
    bia.start(addr).await;
    let once = "Introdução geral\nresultado excelente";
    for d in [&bia, &ana] {
        d.until("the words written once", |d| {
            d.poke();
            d.body(&note).as_deref() == Some(once)
        })
        .await;
    }
    for d in [&ana, &bia] {
        d.sent("everything sent").await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(ana.body(&note).as_deref(), Some(once));
    assert_eq!(bia.body(&note).as_deref(), Some(once));

    ana.stop().await;
    bia.stop().await;
}

/// An invite to someone who has not opened the updated app waits on the
/// owner's device, sends the server nothing but a request for their key
/// card, and goes out once the card is there, sealed with the hybrid
/// envelope (the server holds an ML-KEM ciphertext for it, nothing older).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_invite_waits_for_the_person_s_key_card_and_goes_out_hybrid() {
    let (addr, repo) = serve_keeping().await;
    let [mut ana] = online(addr).await;
    let (mut bia, _) = Dev::create();
    let note = ana
        .posted_note("ana's note on the server", "Plano da tese")
        .await;
    ana.client().share(&note, &bia.code()).await.unwrap();
    let waiting = |d: &Dev| d.with(|w| w.members(&note).unwrap()[0].waiting);
    assert!(waiting(&ana));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(waiting(&ana), "no card on the server yet");
    let sealed_for_kem = |repo: &MemRepo| {
        repo.stored_bytes()
            .iter()
            .any(|b| b.windows(8).any(|w| w == b"\"kem_ct\""))
    };
    assert!(!sealed_for_kem(&repo));

    // Bia opens the app (it publishes her card); Ana's next connection
    // fetches and pins it, and the invite goes out.
    bia.start(addr).await;
    ana.stop().await;
    ana.start(addr).await;
    ana.until("the invite goes out", |d| !waiting(d)).await;
    bia.until("the invite in bia's inbox", |d| {
        d.with(|w| w.incoming_shares().unwrap().len()) == 1
    })
    .await;
    assert!(sealed_for_kem(&repo), "the envelope is hybrid");
    let id = bia.with(|w| w.incoming_shares().unwrap())[0].id;
    assert_eq!(bia.with(|w| w.accept_share(id).unwrap()), note);
    bia.poke();
    bia.reads("the shared note", &note, "Plano da tese").await;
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
        d.saw_event(|e| matches!(e, Event::Status(Status::Offline { .. })))
    })
    .await;
    let code = Dev::create().0.code();
    let err = a.client().share(&note, &code).await;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn readers_cannot_write_and_a_removed_member_loses_new_edits() {
    let addr = serve().await;
    let [mut ana, mut bia, mut caio] = online(addr).await;

    let note = ana.posted_note("the note on the server", "Plano\nv1").await;
    let bia_code = bia.code();
    let caio_code = caio.code();
    share_editor_and_reader(&ana, &note, &bia_code, &caio_code).await;
    let roles: Vec<String> = ana.with(|w| {
        let mut m: Vec<_> = w.members(&note).unwrap();
        m.sort_by(|a, b| a.code.cmp(&b.code));
        m.into_iter().map(|m| m.role).collect()
    });
    assert!(roles.contains(&"reader".to_string()) && roles.contains(&"editor".to_string()));

    for d in [&bia, &caio] {
        d.invited("the invite").await;
    }
    let invite = caio.with(|w| w.incoming_shares().unwrap().remove(0));
    assert_eq!(invite.role, "reader");
    assert!(!invite.known_sender, "first contact is shown as new");
    caio.with(|w| w.accept_share(invite.id).unwrap());
    let invite = bia.with(|w| w.incoming_shares().unwrap().remove(0));
    assert_eq!(invite.role, "editor");
    bia.with(|w| w.accept_share(invite.id).unwrap());
    // Both now know Ana.
    assert!(caio.with(|w| w.contacts().unwrap()).len() == 1);
    bia.poke();
    caio.poke();
    for d in [&bia, &caio] {
        d.reads("the note", &note, "Plano\nv1").await;
    }

    // The reader's vault refuses edits before anything reaches the server.
    assert!(!caio.with(|w| w.is_writable(&note).unwrap()));
    let err = caio.with(|w| w.set_note_text(&note, "invasão").unwrap_err());
    assert!(err.to_string().contains("read-only"), "{err}");
    // An import is an edit too.
    let err = caio.with(|w| w.import_update(&note, b"anything").unwrap_err());
    assert!(err.to_string().contains("read-only"), "{err}");
    assert!(bia.with(|w| w.is_writable(&note).unwrap()));

    // Ana removes Bia: the note gets a new key that only Caio receives.
    ana.client().unshare(&note, &bia_code).await.unwrap();
    bia.until("bia sees the removal", |d| {
        !d.with(|w| w.is_writable(&note).unwrap())
    })
    .await;
    ana.until("the key change reached the server", |d| {
        d.with(|w| w.store().outbox().unwrap().is_empty())
    })
    .await;
    ana.write(&note, "Plano\nv2 secreto");
    caio.reads(
        "caio reads the edit under the new key",
        &note,
        "Plano\nv2 secreto",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(bia.body(&note).as_deref(), Some("Plano\nv1"));

    // Ana makes Caio an editor; Caio's vault follows the server.
    ana.client()
        .set_role(&note, &caio_code, Role::Editor)
        .await
        .unwrap();
    caio.until("caio may edit", |d| {
        d.with(|w| w.is_writable(&note).unwrap())
    })
    .await;
    caio.write(&note, "Plano\nv3 do caio");
    ana.reads("caio's edit", &note, "Plano\nv3 do caio").await;

    // Folding the history keeps everyone in step.
    ana.client().compact(&note).await.unwrap();
    ana.write(&note, "Plano\nv4");
    caio.reads("an edit after the fold", &note, "Plano\nv4")
        .await;

    ana.stop().await;
    bia.stop().await;
    caio.stop().await;
}

/// Finding 1: a reader holds the same note key as an editor, so only the
/// server kept them from writing. Here the server itself is dishonest: it
/// slips into the note's log an edit the reader signed, one with no
/// signature at all, and one sealed under a key that was never announced.
/// Ana (the owner) and Bia (an editor) leave all three out and keep
/// syncing; Bia's own edit, signed with Ana's pass, still reaches Ana.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reader_and_a_dishonest_server_cannot_slip_an_edit_into_a_note() {
    use qn_core::proto::{Fixed, ItemKind, doc_id, doc_salt};
    use qn_sync_server::Repo;

    let (addr, repo) = serve_keeping().await;
    let [mut ana, mut bia, mut caio] = online(addr).await;
    let note = ana.posted_note("the note on the server", "Ata\nv1").await;
    let bia_code = bia.code();
    let caio_code = caio.code();
    share_editor_and_reader(&ana, &note, &bia_code, &caio_code).await;
    for d in [&bia, &caio] {
        d.invited("the invite").await;
        let id = d.with(|w| w.incoming_shares().unwrap().remove(0).id);
        d.with(|w| w.accept_share(id).unwrap());
        d.poke();
        d.reads("the note", &note, "Ata\nv1").await;
    }

    // Caio's attack material: a real CRDT edit from a scratch note of his
    // own, and the note's key, which as a reader he holds.
    let crdt = caio.with(|w| {
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "invasão do leitor").unwrap();
        w.store()
            .unsynced(100)
            .unwrap()
            .into_iter()
            .find(|(id, _)| *id == n.id)
            .unwrap()
            .1
            .data
    });
    let (version, signed, unsigned, ahead) = caio.with(|w| {
        let key = w.note_key(&note).unwrap();
        let signed_id = [0xc1; 16];
        let plain = w
            .signed_edit_for_tests(&note, key.version, signed_id, &crdt)
            .unwrap();
        let signed = key.seal_update(&note, &Fixed(signed_id), &plain).unwrap();
        let unsigned = key.seal_update(&note, &Fixed([0xc2; 16]), &crdt).unwrap();
        // A key version nobody announced, to make the others wait forever.
        let mut ahead = (key.version + 7).to_be_bytes().to_vec();
        ahead.extend_from_slice(&[0xc3; 16]);
        ahead.extend_from_slice(b"wait for me");
        (key.version, signed, unsigned, ahead)
    });
    assert!(version >= 1);

    // The dishonest server writes them straight into the note's log, past
    // its own role check.
    ana.stop().await;
    bia.stop().await;
    let doc = doc_id(&ana.with(|w| w.account()), &doc_salt(&note));
    for (n, blob) in [signed, unsigned, ahead].into_iter().enumerate() {
        let id = [0xd0 + n as u8; 16];
        repo.append(
            doc,
            Fixed([0xee; 32]),
            Fixed(id),
            blob,
            ItemKind::Data,
            None,
        )
        .await
        .unwrap();
    }
    ana.start(addr).await;
    bia.start(addr).await;

    // Bia writes after them; once her edit reaches Ana, both have read
    // past the forged items.
    bia.write(&note, "Ata\nv2 da Bia");
    ana.reads("bia's edit", &note, "Ata\nv2 da Bia").await;
    for d in [&ana, &bia] {
        let body = d.body(&note).unwrap();
        assert!(!body.contains("invasão"), "{body}");
        // Bia's edit rewrote the whole text, so the body alone does not
        // prove it: none of the forged updates is kept in the vault.
        let kept: Vec<_> = d.with(|w| {
            w.store()
                .updates(&note)
                .unwrap()
                .into_iter()
                .filter_map(|u| u.update_id)
                .collect()
        });
        for forged in [[0xc1; 16], [0xc2; 16], [0xc3; 16]] {
            assert!(!kept.contains(&forged), "a forged update was kept");
        }
        let errors: Vec<String> = d
            .host
            .events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                Event::Changes(c) => Some(c.errors.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        for why in ["did not let write", "unsigned update", "never announced"] {
            assert!(errors.iter().any(|e| e.contains(why)), "{why}: {errors:?}");
        }
    }

    ana.stop().await;
    bia.stop().await;
    caio.stop().await;
}

/// The key version an update blob was sealed with: its first four bytes.
fn sealed_version(blob: &[u8]) -> u32 {
    u32::from_be_bytes(blob[..4].try_into().unwrap())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_editor_back_online_seals_offline_edits_with_the_key_after_a_removal() {
    // Threat model, finding 12: an editor that was offline while the owner
    // removed someone must not send its pending edits under the old key,
    // which the removed member still holds.
    let (addr, repo) = serve_keeping().await;
    let [mut ana, mut bia, mut caio] = online(addr).await;

    let note = ana.posted_note("the note on the server", "Plano\nv1").await;
    let bia_code = bia.code();
    let caio_code = caio.code();
    ana.client().share(&note, &bia_code).await.unwrap();
    ana.client().share(&note, &caio_code).await.unwrap();
    for d in [&bia, &caio] {
        d.invited("the invite").await;
        let invite = d.with(|w| w.incoming_shares().unwrap().remove(0));
        d.with(|w| w.accept_share(invite.id).unwrap());
        d.poke();
        d.reads("the note", &note, "Plano\nv1").await;
    }

    // Caio goes offline and keeps writing.
    caio.stop().await;
    caio.with(|w| w.set_note_text(&note, "Plano\nsegredo-da-janela").unwrap());

    // Meanwhile Ana removes Bia: version 2 of the key, for Ana and Caio.
    ana.client().unshare(&note, &bia_code).await.unwrap();
    ana.until("the key change reached the server", |d| {
        d.with(|w| w.store().outbox().unwrap().is_empty())
    })
    .await;
    let before: Vec<(_, Vec<u8>)> = repo.logged_updates();

    caio.start(addr).await;
    ana.reads("caio's offline edit", &note, "Plano\nsegredo-da-janela")
        .await;
    let new: Vec<u32> = repo
        .logged_updates()
        .into_iter()
        .filter(|u| !before.contains(u))
        .map(|(_, blob)| sealed_version(&blob))
        .collect();
    // Version 0 is the manifest; a note's edits carry their key version.
    assert!(new.contains(&2), "caio's edit reached the server: {new:?}");
    assert!(
        !new.contains(&1),
        "an edit went out under the key bia still holds: {new:?}"
    );

    ana.stop().await;
    bia.stop().await;
    caio.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_device_can_be_revoked_from_another() {
    let addr = serve().await;
    let (mut desk, mut laptop) = Dev::pair(addr).await;

    desk.client().list_devices().await.unwrap();
    desk.until("the device list", |d| {
        d.devices().is_some_and(|v| v.len() == 2)
    })
    .await;
    let list = desk.devices().unwrap();
    assert_eq!(list.iter().filter(|d| d.this_device).count(), 1);
    let lost = list.iter().find(|d| !d.this_device).unwrap().id.clone();

    // Revoking this device itself is refused; the other one goes.
    let me = list.iter().find(|d| d.this_device).unwrap().id.clone();
    assert!(desk.client().revoke_device(&me).await.is_err());
    desk.client().revoke_device(&lost).await.unwrap();
    laptop
        .until("the laptop is cut off", |d| {
            d.saw_event(|e| matches!(e, Event::Status(Status::Offline { .. })))
        })
        .await;
    desk.until("the list shows it revoked", |d| {
        d.devices()
            .is_some_and(|v| v.iter().any(|x| x.id == lost && x.revoked))
    })
    .await;

    desk.stop().await;
    laptop.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_share_or_fold_does_not_hold_back_edits() {
    let addr = serve().await;
    let (mut ana, _) = Dev::create();
    ana.start(addr).await;
    let note = ana.with(|w| w.create_note(None, NoteKind::Doc).unwrap().id);
    ana.poke();
    ana.sent("the note on the server").await;
    let client = ana.client();

    // An edit waits; a share with a mistyped code fails on the same line.
    ana.with(|w| w.set_note_text(&note, "um").unwrap());
    assert!(
        client
            .share_as(&note, "not-a-code", Role::Reader)
            .await
            .is_err()
    );
    ana.poke();
    ana.sent("the edit goes out after the failed share").await;

    // Same for a fold of a note that does not exist.
    ana.with(|w| w.set_note_text(&note, "dois").unwrap());
    assert!(client.compact("no-such-note").await.is_err());
    ana.poke();
    ana.sent("the edit goes out after the failed fold").await;
    ana.stop().await;
}

/// A one-page PDF written by hand, `pad` bytes of comment making it as
/// large as a test needs.
fn hand_pdf(pad: usize) -> Vec<u8> {
    pdf_with_content(&format!("% {}", "x".repeat(pad)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_attached_pdf_reaches_the_other_device_whole_and_its_removal_too() {
    let addr = serve().await;
    let (mut a, phrase) = Dev::create();
    // Kept before sync was turned on, in three pieces.
    let first = hand_pdf(2 * 1024 * 1024 + 300);
    let (note, att) = a.with(
        |w| match w.add_pdf(None, "silva2021.pdf", &first).unwrap() {
            qn_core::PdfAdded::Kept {
                note, attachment, ..
            } => (note.id, attachment.id),
            other => panic!("expected Kept, got {other:?}"),
        },
    );
    a.start(addr).await;
    let mut b = Dev::link(addr, &phrase).await;
    b.start(addr).await;
    b.until("the PDF to arrive whole", |d| {
        d.with(|w| {
            w.attachment_file(&att)
                .map(|(info, bytes)| info.note_id == note && bytes == first)
                .unwrap_or(false)
        })
    })
    .await;
    assert!(
        b.saw_event(|e| matches!(e, Event::Changes(c) if c.attachments.contains(&note))),
        "the window hears which note's files changed"
    );

    // One added on B while both are online travels back to A.
    let second = hand_pdf(10);
    let other = b.with(
        |w| match w.attach_pdf(&note, "segundo.pdf", &second).unwrap() {
            qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        },
    );
    b.poke();
    a.until("B's PDF", |d| {
        d.with(|w| {
            w.attachment_file(&other)
                .map(|(_, bytes)| bytes == second)
                .unwrap_or(false)
        })
    })
    .await;

    // Removing one on A removes it on B.
    a.with(|w| w.remove_attachment(&att).unwrap());
    a.poke();
    b.until("the removal", |d| {
        d.with(|w| {
            let left = w.attachments(&note).unwrap();
            left.len() == 1 && left[0].id == other
        })
    })
    .await;

    a.stop().await;
    b.stop().await;
}

/// The newest key version a device holds for a note.
fn newest_key(d: &Dev, note: &str) -> u32 {
    d.with(|w| w.store().note_keys(note).unwrap().last().unwrap().0)
}

/// Nothing of the owner's left to send for a note: no key change queued,
/// no removal waiting for the server.
fn settled(d: &Dev) -> bool {
    d.with(|w| {
        w.store().outbox().unwrap().is_empty()
            && w.store().meta("pending_revokes").unwrap().is_none()
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_devices_of_the_owner_removing_at_once_end_on_one_key_without_the_person() {
    // CodeRabbit on PR 52: two devices of the owner that change a note's
    // key at the same moment must not leave two different keys for one
    // version, nor a key the removed person holds. The server keeps one
    // epoch per version; the device turned back drops its key, takes the
    // winner's and changes the key again on top of it. The laptop talks
    // through a relay held shut while both remove her, so its epoch always
    // reaches the server second and is always turned back: every round
    // takes exactly two key changes, not two only when timing allows.
    let addr = serve().await;
    let (mut desk, phrase) = Dev::create();
    let (mut bia, _) = Dev::create();
    desk.start(addr).await;
    bia.start(addr).await;
    let note = desk.posted_note("the note on the server", "Ata\nv0").await;
    let (via, gate) = relay(addr).await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(via).await;
    laptop
        .reads("the note on the laptop", &note, "Ata\nv0")
        .await;
    let bia_code = bia.code();
    let mut current = "Ata\nv0".to_string();

    for round in 1..=3u32 {
        desk.client().share(&note, &bia_code).await.unwrap();
        bia.until("the invite", |d| {
            !d.with(|w| w.incoming_shares().unwrap()).is_empty()
        })
        .await;
        let invite = bia.with(|w| w.incoming_shares().unwrap().remove(0));
        bia.with(|w| w.accept_share(invite.id).unwrap());
        bia.poke();
        bia.reads("bia reads the note", &note, &current).await;

        // Both of the owner's devices remove her before either hears of the
        // other's removal: the laptop's goes out first but waits in the
        // relay until the desk's epoch is stored.
        laptop.until("the laptop settles first", settled).await;
        let start = newest_key(&desk, &note);
        laptop
            .until("the laptop on the desk's key", |d| {
                newest_key(d, &note) == start
            })
            .await;
        gate.send_replace(false);
        laptop.client().unshare(&note, &bia_code).await.unwrap();
        desk.client().unshare(&note, &bia_code).await.unwrap();
        desk.poke();
        desk.until("the desk settles", settled).await;
        assert_eq!(newest_key(&desk, &note), start + 1);
        gate.send_replace(true);
        laptop.poke();
        laptop.until("the laptop settles", settled).await;
        laptop
            .until("both devices on one key", |d| {
                newest_key(d, &note) == newest_key(&desk, &note)
            })
            .await;
        // Exactly two changes: the desk's, and the laptop's made again on
        // top of it after its own was turned back.
        let key = newest_key(&desk, &note);
        assert_eq!(key, start + 2, "round {round}");

        // What the owner writes now reaches the other device and not her.
        let text = format!("Ata\nrodada {round} secreta");
        desk.write(&note, &text);
        laptop
            .reads("the laptop reads the edit", &note, &text)
            .await;
        // And back: each opens what the other seals, so both hold the same
        // key for the newest version, not two.
        let back = format!("{text}\ndo notebook");
        laptop.write(&note, &back);
        desk.reads("the desk reads the laptop's edit", &note, &back)
            .await;
        bia.until("bia sees the removal", |d| {
            !d.with(|w| w.is_writable(&note).unwrap_or(false))
        })
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let seen = bia.body(&note).unwrap_or_default();
        assert!(
            !seen.contains(&format!("rodada {round}")),
            "round {round}: {seen}"
        );
        current = back;
    }

    desk.stop().await;
    laptop.stop().await;
    bia.stop().await;
}

/// Accepts invites on `d` until `n` were accepted. Waiting for the count,
/// not just for the first invite, matters when several devices share at
/// once: an invite still on its way would otherwise be left over and be
/// taken, stale, for the next round's.
async fn accept_invites(d: &Dev, what: &str, n: usize) {
    accept_invites_from(d, what, n, &[]).await;
}

/// [`accept_invites`] for invites sent by `owners`: if they do not all come,
/// the failure shows where each owner device's invites stand and every
/// invite this device received, answered or not, so a failure says where
/// an invite stopped.
async fn accept_invites_from(d: &Dev, what: &str, n: usize, owners: &[(&str, &Dev)]) {
    let accepted = std::cell::Cell::new(0);
    d.until_or(
        what,
        |d| {
            for invite in d.with(|w| w.incoming_shares().unwrap()) {
                d.with(|w| w.accept_share(invite.id).unwrap());
                accepted.set(accepted.get() + 1);
            }
            accepted.get() >= n
        },
        || invite_trail(d, accepted.get(), owners),
    )
    .await;
    assert_eq!(accepted.get(), n, "{what}: more invites than shares");
    d.poke();
}

/// Where invites stand, for a failure report: each owner device's shares
/// still on their way (their envelopes left out, as they are large) and
/// those waiting for the person's card, then every invite `d` received,
/// with its answer.
fn invite_trail(d: &Dev, accepted: usize, owners: &[(&str, &Dev)]) -> String {
    use std::fmt::Write as _;
    let mut out = format!("\naccepted so far: {accepted}");
    for (name, owner) in owners {
        let (pending, awaiting) = owner.with(|w| {
            let st = w.store();
            (
                st.meta("pending_shares").unwrap(),
                st.meta("shares_awaiting_card").unwrap(),
            )
        });
        let pending = pending.map(|b| {
            let mut v: serde_json::Value = serde_json::from_slice(&b).unwrap_or_default();
            if let Some(list) = v.as_array_mut() {
                for share in list.iter_mut().filter_map(|s| s.as_object_mut()) {
                    share.remove("payload");
                }
            }
            v.to_string()
        });
        let awaiting = awaiting.map(|b| String::from_utf8_lossy(&b).into_owned());
        let _ = write!(
            out,
            "\n{name}: pending shares {pending:?}; awaiting a card {awaiting:?}"
        );
    }
    let received = d.with(|w| {
        w.store()
            .incoming_shares()
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.answer))
            .collect::<Vec<_>>()
    });
    let _ = write!(out, "\ninvites received (id, answer): {received:?}");
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_devices_of_the_owner_removing_two_people_at_once_leave_both_out() {
    // CodeRabbit on PR 52: one device of the owner takes Carol off while
    // the other takes Bia off. Whichever epoch loses, the key change made
    // on top of the winner must reach neither: the device that still
    // listed the person the winner left out takes them off its list when
    // it reads the winner's epoch. Two rounds, so the race goes both ways:
    // each device talks through its own relay, and in each round one of
    // them is held shut while both remove, so its epoch always reaches the
    // server second, is turned back, and is made again on top of the
    // winner's (not merely made after reading it).
    let addr = serve().await;
    let (desk_via, desk_gate) = relay(addr).await;
    let (laptop_via, laptop_gate) = relay(addr).await;
    let (mut desk, phrase) = Dev::create();
    let (mut bia, _) = Dev::create();
    let (mut carol, _) = Dev::create();
    desk.start(desk_via).await;
    bia.start(addr).await;
    carol.start(addr).await;
    let note = desk.posted_note("the note on the server", "Ata\nv0").await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(laptop_via).await;
    laptop
        .reads("the note on the laptop", &note, "Ata\nv0")
        .await;
    let bia_code = bia.code();
    let carol_code = carol.code();
    let mut current = "Ata\nv0".to_string();

    for round in 1..=2u32 {
        // Both people are shared from both devices, and both read the note.
        // One device after the other: a device with no key card for someone
        // yet holds its invite until the card comes, and drops it if the
        // other device has put them on the note meanwhile (they hold its key
        // already, see `still_wanted`). Shared at once, a person got one
        // invite or two, as that race went, and the count of two was left
        // waiting (CI, Dec 6, 11 and 15; here 1 run in 40 on a busy
        // machine). The laptop shares once it lists both people from the
        // desk's shares (finding 15): to people already on the note, its
        // invite goes out at once, card or not, so each device sends one.
        for (owner, name) in [(&desk, "desk"), (&laptop, "laptop")] {
            if name == "laptop" {
                laptop
                    .until("the laptop lists both people", |d| listed(d, &note) == 2)
                    .await;
            }
            for code in [&bia_code, &carol_code] {
                owner.client().share(&note, code).await.unwrap();
            }
            for (who, person) in [(&bia, "bia"), (&carol, "carol")] {
                accept_invites_from(who, person, 1, &[(name, owner)]).await;
            }
            owner.delivered("the shares delivered").await;
        }
        for who in [&bia, &carol] {
            who.reads("reads the note", &note, &current).await;
        }

        // The desk takes Carol off while the laptop takes Bia off. Round 1
        // holds the laptop, round 2 the desk.
        desk.until("the desk settles first", settled).await;
        laptop.until("the laptop settles first", settled).await;
        let start = newest_key(&desk, &note);
        laptop
            .until("the laptop on the desk's key", |d| {
                newest_key(d, &note) == start
            })
            .await;
        let (held, held_gate, free) = if round % 2 == 1 {
            (&laptop, &laptop_gate, &desk)
        } else {
            (&desk, &desk_gate, &laptop)
        };
        held_gate.send_replace(false);
        let held_code = if round % 2 == 1 {
            &bia_code
        } else {
            &carol_code
        };
        let free_code = if round % 2 == 1 {
            &carol_code
        } else {
            &bia_code
        };
        held.client().unshare(&note, held_code).await.unwrap();
        // The key the held device made for the next version, before it
        // hears of the other's.
        let own = held.with(|w| w.store().note_keys(&note).unwrap().last().unwrap().clone());
        assert_eq!(own.0, start + 1);
        free.client().unshare(&note, free_code).await.unwrap();
        free.poke();
        free.until("the free device settles", settled).await;
        assert_eq!(newest_key(free, &note), start + 1, "round {round}");
        held_gate.send_replace(true);
        held.poke();
        held.until("the held device settles", settled).await;
        free.until("both devices on one key", |d| {
            newest_key(d, &note) == newest_key(held, &note)
        })
        .await;
        // Exactly two changes: the free device's, and the held device's
        // made again on top of it after its own was turned back (its key
        // for that version is gone, the winner's taken in its place).
        assert_eq!(newest_key(&desk, &note), start + 2, "round {round}");
        let replaced = held.with(|w| {
            w.store()
                .note_keys(&note)
                .unwrap()
                .into_iter()
                .find(|(v, _)| *v == own.0)
                .unwrap()
        });
        assert_ne!(replaced.1, own.1, "round {round}: turned back, not kept");
        // Neither device lists either of them any more.
        for (d, name) in [(&desk, "desk"), (&laptop, "laptop")] {
            d.until(name, |d| d.with(|w| w.members(&note).unwrap().is_empty()))
                .await;
        }

        let text = format!("Ata\nrodada {round} secreta");
        desk.write(&note, &text);
        laptop
            .reads("the laptop reads the edit", &note, &text)
            .await;
        for (who, name) in [(&bia, "bia"), (&carol, "carol")] {
            who.until(name, |d| !d.with(|w| w.is_writable(&note).unwrap_or(false)))
                .await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        let sealing = newest_key(&desk, &note);
        for who in [&bia, &carol] {
            // Neither holds the key the owner seals under now.
            let held = who.with(|w| {
                w.store()
                    .note_keys(&note)
                    .unwrap()
                    .last()
                    .map_or(0, |(v, _)| *v)
            });
            assert!(held < sealing, "round {round}: {held} of {sealing}");
            let seen = who.body(&note).unwrap_or_default();
            assert!(
                !seen.contains(&format!("rodada {round}")),
                "round {round}: {seen}"
            );
        }
        current = text;
    }

    desk.stop().await;
    laptop.stop().await;
    bia.stop().await;
    carol.stop().await;
}

fn listed(d: &Dev, note: &str) -> usize {
    d.with(|w| w.store().members(note).unwrap().len())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_share_made_on_one_device_survives_a_key_change_on_another() {
    // Finding 15: each device kept its own member list, so a key change on
    // the laptop sealed the new key only for the people the laptop had
    // shared with. Bia, shared on the desk, lost access the moment the
    // laptop took Carol off. The list now travels signed in the manifest:
    // the laptop's key change reaches Bia, and a removal on the desk
    // leaves the laptop's list too.
    let addr = serve().await;
    let (mut desk, phrase) = Dev::create();
    let (mut bia, _) = Dev::create();
    let (mut carol, _) = Dev::create();
    desk.start(addr).await;
    bia.start(addr).await;
    carol.start(addr).await;
    let note = desk.posted_note("the note on the server", "Ata\nv0").await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(addr).await;
    laptop
        .reads("the note on the laptop", &note, "Ata\nv0")
        .await;

    // Both shared on the desk, after the laptop was linked.
    let bia_code = bia.code();
    let carol_code = carol.code();
    for code in [&bia_code, &carol_code] {
        desk.client().share(&note, code).await.unwrap();
    }
    accept_invites(&bia, "bia's invite", 1).await;
    accept_invites(&carol, "carol's invite", 1).await;
    for (d, who) in [(&bia, "bia"), (&carol, "carol")] {
        d.reads(&format!("{who} reads the note"), &note, "Ata\nv0")
            .await;
    }
    desk.until("the desk settles", settled).await;
    laptop
        .until("both on the laptop's list", |d| listed(d, &note) == 2)
        .await;

    // The laptop takes Carol off: the new key still reaches Bia.
    laptop.until("the laptop settles", settled).await;
    let start = newest_key(&laptop, &note);
    laptop.client().unshare(&note, &carol_code).await.unwrap();
    laptop.poke();
    laptop
        .until("the laptop's new key", |d| {
            newest_key(d, &note) == start + 1
        })
        .await;
    laptop.until("the laptop settles", settled).await;
    desk.until("the desk's list drops carol", |d| listed(d, &note) == 1)
        .await;
    let text = "Ata\ndepois da troca de chave".to_string();
    laptop.write(&note, &text);
    bia.reads("bia reads the edit under the new key", &note, &text)
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !carol.body(&note).unwrap_or_default().contains("depois"),
        "carol was taken off"
    );

    // The desk takes Bia off: she leaves the laptop's list, and what the
    // laptop writes next does not reach her.
    desk.until("the desk on the laptop's key", |d| {
        newest_key(d, &note) == start + 1
    })
    .await;
    desk.until("the desk settles", settled).await;
    // The laptop's key can reach the desk through the manifest before its
    // epoch does; until the desk reads that epoch it refuses to change the
    // key, so it asks again while the epoch is on its way.
    when_ready("the desk could not take bia off", || {
        desk.client().unshare(&note, &bia_code)
    })
    .await;
    desk.poke();
    desk.until("the desk settles", settled).await;
    laptop
        .until("the laptop's list drops bia", |d| listed(d, &note) == 0)
        .await;
    laptop
        .until("the laptop on the desk's key", |d| {
            newest_key(d, &note) == newest_key(&desk, &note)
        })
        .await;
    let secret = format!("{text}\nsó para o dono");
    laptop.write(&note, &secret);
    desk.reads("the desk reads the laptop's edit", &note, &secret)
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !bia.body(&note)
            .unwrap_or_default()
            .contains("só para o dono"),
        "bia was taken off"
    );

    desk.stop().await;
    laptop.stop().await;
    bia.stop().await;
    carol.stop().await;
}

/// The roles a device lists for a note, in their share codes' order.
fn roles_listed(d: &Dev, note: &str) -> Vec<String> {
    d.with(|w| w.members(note).unwrap())
        .into_iter()
        .map(|m| m.role)
        .collect()
}

/// Asks the owner's device to share again until it may: it refuses while a
/// key it read through the manifest has not yet arrived as an epoch.
async fn share_when_ready(d: &Dev, note: &str, code: &str, role: Role) {
    when_ready("could not share again", || {
        d.client().share_as(note, code, role)
    })
    .await;
}

/// Runs `step` until it goes through, again every 100 ms while it answers
/// that a key is still on its way, for up to 20 s; any other error, or that
/// one after the 20 s, fails the test as `what`.
async fn when_ready<F>(what: &str, mut step: impl FnMut() -> F)
where
    F: std::future::Future<Output = Result<(), ClientError>>,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        match step().await {
            Ok(()) => return,
            Err(e)
                if e.to_string().contains("still on its way")
                    && tokio::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(e) => panic!("{what}: {e}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_role_confirmed_after_a_removal_does_not_outrank_another_devices_new_share() {
    // CodeRabbit on PR 54: the desk changes Bia's role before it hears the
    // server applied the change; meanwhile she is removed and shared again
    // under the removal's key. The desk's change, confirmed only then,
    // must not outrank the new share: not in either device's list, and not
    // on the server. The desk talks through a relay whose way back is held
    // shut, so the server applies what the desk sends while the desk hears
    // nothing of it. Since v0.9.24 a role change also changes the key, and
    // a device sends one key change at a time: a removal queued on the
    // desk behind its role change could not reach the server while the
    // desk hears nothing, and a share again on the laptop is refused until
    // that removal's key is there (unit test
    // `sharing_again_waits_for_the_key_of_a_removal_made_on_another_device`).
    // So the laptop, which reads the desk's new key, removes her and
    // shares her again. Two rounds: the change from before the removal is
    // first broader than the new share (Editor, then shared again as
    // Reader), then narrower (Reader, then shared again as Editor), where
    // a tie between the two would pick the wrong one: only the removal's
    // key era decides.
    let (addr, repo) = serve_keeping().await;
    let (via, _up, down) = relay_split(addr).await;
    let (mut desk, phrase) = Dev::create();
    let (mut bia, _) = Dev::create();
    desk.start(via).await;
    bia.start(addr).await;
    let note = desk.posted_note("the note on the server", "Ata\nv0").await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(addr).await;
    laptop
        .reads("the note on the laptop", &note, "Ata\nv0")
        .await;
    let bia_code = bia.code();
    let bia_account = bia.with(|w| w.account());
    let on_server = || -> Vec<Role> {
        repo.roles_of(bia_account)
            .into_iter()
            .map(|(_, r)| r)
            .collect()
    };
    desk.client()
        .share_as(&note, &bia_code, Role::Reader)
        .await
        .unwrap();
    accept_invites(&bia, "bia's invite", 1).await;
    bia.poke();
    bia.reads("bia reads the note", &note, "Ata\nv0").await;
    desk.until("the desk settles", settled).await;
    laptop
        .until("bia on the laptop's list", |d| listed(d, &note) == 1)
        .await;

    let name = |r: Role| match r {
        Role::Editor => "editor",
        Role::Reader => "reader",
    };
    for (round, before, again) in [
        (1u32, Role::Editor, Role::Reader),
        (2, Role::Reader, Role::Editor),
    ] {
        // Round 2 starts from an editor, so the change made before the
        // removal narrows her role.
        if before == Role::Reader {
            desk.client()
                .set_role(&note, &bia_code, Role::Editor)
                .await
                .unwrap();
            desk.until("the desk settles", settled).await;
            laptop
                .until("the laptop lists her as an editor", |d| {
                    roles_listed(d, &note) == ["editor"]
                })
                .await;
            assert_eq!(on_server(), [Role::Editor]);
        }
        laptop.until("the laptop settles", settled).await;
        let start = newest_key(&desk, &note);
        laptop
            .until("the laptop on the desk's key", |d| {
                newest_key(d, &note) == start
            })
            .await;

        // The desk changes her role; the server applies it and stores the
        // new key, and the desk hears of neither.
        down.send_replace(false);
        let desk_client = desk.client();
        desk_client
            .set_role(&note, &bia_code, before)
            .await
            .unwrap();
        desk.poke();
        let deadline = tokio::time::Instant::now() + WAIT;
        while on_server() != [before] {
            assert!(
                tokio::time::Instant::now() < deadline,
                "round {round}: the server never applied the change: {:?}",
                on_server()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        laptop
            .until("the laptop reads the new key", |d| {
                newest_key(d, &note) == start + 1
            })
            .await;

        // The laptop removes her (a key change of its own) and shares her
        // again under that key, without having read the desk's role change
        // (only confirmed later).
        laptop.client().unshare(&note, &bia_code).await.unwrap();
        laptop.until("the laptop settles", settled).await;
        laptop
            .until("the laptop on the removal's key", |d| {
                newest_key(d, &note) == start + 2 && listed(d, &note) == 0
            })
            .await;
        share_when_ready(&laptop, &note, &bia_code, again).await;
        laptop.until("the laptop settles", settled).await;
        accept_invites(&bia, "bia's new invite", 1).await;
        bia.poke();

        // Now the desk hears it all: the role change is confirmed after the
        // removal and the new share.
        down.send_replace(true);
        desk.poke();
        desk.until("the desk settles", settled).await;
        for (d, who) in [(&desk, "desk"), (&laptop, "laptop")] {
            d.until(
                &format!("round {round}: the {who} lists the new share"),
                |d| roles_listed(d, &note) == [name(again)],
            )
            .await;
        }
        let deadline = tokio::time::Instant::now() + WAIT;
        while on_server() != [again] {
            assert!(
                tokio::time::Instant::now() < deadline,
                "round {round}: the server keeps {:?}, not {again:?}",
                on_server()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        bia.until("bia's vault follows the server", |d| {
            d.with(|w| w.is_writable(&note).unwrap_or(false)) == (again == Role::Editor)
        })
        .await;
        // She is back under the new key: what the laptop writes reaches her.
        let text = format!("Ata\nrodada {round}");
        laptop.write(&note, &text);
        bia.reads("bia reads the edit under the new key", &note, &text)
            .await;
        // And it holds: a while later, still the new share's role.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(on_server(), [again], "round {round}");
        assert_eq!(roles_listed(&desk, &note), [name(again)], "round {round}");
        assert_eq!(roles_listed(&laptop, &note), [name(again)], "round {round}");
        desk.until("the desk on the removal's key", |d| {
            newest_key(d, &note) == start + 2
        })
        .await;
    }

    desk.stop().await;
    laptop.stop().await;
    bia.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_downgrade_after_a_share_held_behind_a_key_change_ends_as_reader_on_the_server() {
    downgrade_after_a_held_share(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_downgrade_of_an_editor_shared_again_behind_a_key_change_ends_as_reader() {
    // The same, with Bia already an editor on the server: the share is a
    // second one to her, so a downgrade that went ahead of its grant would
    // be undone by it, and the server would keep her an editor.
    downgrade_after_a_held_share(true).await;
}

async fn downgrade_after_a_held_share(bia_was_editor: bool) {
    // CodeRabbit on PR 54: Carol is an editor. The owner shares the note
    // with Bia as an editor, takes Carol off (a key change, not yet
    // stored, that the share's grant must wait for) and then makes Bia a
    // reader. The
    // server must end with Bia a reader: the downgrade waits for the
    // share's grant instead of going ahead of it. The owner talks through
    // a relay held shut while all three are made; the connection is then
    // lost with all of it still in the relay, so nothing reached the
    // server and the reconnect sends it again: the key change first, the
    // share held behind it, the downgrade held behind the share.
    let (addr, repo) = serve_keeping().await;
    let (via, gate, cut) = relay_cut(addr).await;
    let (mut ana, _) = Dev::create();
    let (mut bia, _) = Dev::create();
    let (mut carol, _) = Dev::create();
    ana.start(via).await;
    bia.start(addr).await;
    carol.start(addr).await;
    let note = ana.posted_note("the note on the server", "Plano\nv1").await;
    let bia_code = bia.code();
    let carol_code = carol.code();
    let bia_account = bia.with(|w| w.account());
    let carol_account = carol.with(|w| w.account());
    let on_server = |who| -> Vec<Role> { repo.roles_of(who).into_iter().map(|(_, r)| r).collect() };
    ana.client().share(&note, &carol_code).await.unwrap();
    accept_invites(&carol, "carol's invite", 1).await;
    carol.poke();
    carol
        .reads("carol reads the note", &note, "Plano\nv1")
        .await;
    ana.until("ana settles", settled).await;
    assert_eq!(on_server(carol_account), [Role::Editor]);
    let bia_before: Vec<Role> = if bia_was_editor {
        ana.client().share(&note, &bia_code).await.unwrap();
        accept_invites(&bia, "bia's first invite", 1).await;
        bia.reads("bia reads the note", &note, "Plano\nv1").await;
        ana.until("ana settles", settled).await;
        assert!(bia.with(|w| w.is_writable(&note).unwrap()));
        vec![Role::Editor]
    } else {
        Vec::new()
    };
    assert_eq!(on_server(bia_account), bia_before);

    gate.send_replace(false);
    let client = ana.client();
    client.share(&note, &bia_code).await.unwrap();
    client.unshare(&note, &carol_code).await.unwrap();
    client
        .set_role(&note, &bia_code, Role::Reader)
        .await
        .unwrap();
    assert_eq!(roles_listed(&ana, &note), ["reader"]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        on_server(bia_account),
        bia_before,
        "nothing reached the server yet"
    );

    // The connection is lost before any of it left the relay.
    drop(ana.client.take());
    ana.host.events.lock().unwrap().clear();
    cut.send_replace(1);
    gate.send_replace(true);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        on_server(bia_account),
        bia_before,
        "the lost bytes never arrived"
    );
    assert_eq!(on_server(carol_account), [Role::Editor]);
    ana.start(via).await;
    ana.poke();
    ana.until("ana settles", settled).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while on_server(bia_account) != [Role::Reader] || !on_server(carol_account).is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the server has bia {:?} and carol {:?}",
            on_server(bia_account),
            on_server(carol_account)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Her share hands over the key made when Carol left, and Carol never
    // gets it. (A second share to her may come as an invite again.)
    bia.until("bia holds the new key", |d| {
        for invite in d.with(|w| w.incoming_shares().unwrap()) {
            d.with(|w| w.accept_share(invite.id).unwrap());
            d.poke();
        }
        d.with(|w| w.store().note_keys(&note).unwrap())
            .iter()
            .any(|(v, _)| *v == 2)
    })
    .await;
    assert!(
        !carol
            .with(|w| w.store().note_keys(&note).unwrap())
            .iter()
            .any(|(v, _)| *v == 2),
        "carol was taken off"
    );
    bia.until("bia's vault follows the server", |d| {
        !d.with(|w| w.is_writable(&note).unwrap_or(true))
    })
    .await;
    // Ana reconnects once more: nothing queued brings back the editor role.
    ana.stop().await;
    ana.start(via).await;
    ana.poke();
    ana.until("ana settles", settled).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(on_server(bia_account), [Role::Reader]);
    assert!(on_server(carol_account).is_empty());
    assert_eq!(roles_listed(&ana, &note), ["reader"]);
    assert!(!bia.with(|w| w.is_writable(&note).unwrap()));

    ana.stop().await;
    bia.stop().await;
    carol.stop().await;
}

/// Someone shared after a key change reads the whole note: the edits made
/// before the change are its history, sealed under the older key, and the
/// invite hands that key over sealed under the newest. Someone removed and
/// invited again reads the edits made while they were off the note.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn someone_shared_after_a_key_change_reads_the_whole_note() {
    let addr = serve().await;
    let [mut ana, mut bia, mut dani] = online(addr).await;

    let note = ana.posted_note("the note on the server", "Plano\nv1").await;
    let bia_code = bia.code();
    let dani_code = dani.code();
    share_when_ready(&ana, &note, &bia_code, Role::Editor).await;
    accept_invites(&bia, "bia's invite", 1).await;
    bia.reads("bia reads the note", &note, "Plano\nv1").await;

    // Bia leaves: the note changes key, and the next edit is sealed under it.
    ana.client().unshare(&note, &bia_code).await.unwrap();
    ana.until("the key change reached the server", |d| {
        d.with(|w| w.store().outbox().unwrap().is_empty()) && newest_key(d, &note) == 2
    })
    .await;
    ana.write(&note, "Plano\nv2 sem a bia");
    ana.sent("the edit under key 2 on the server").await;

    // Dani comes in under key 2 and reads everything, key 1 included.
    share_when_ready(&ana, &note, &dani_code, Role::Editor).await;
    accept_invites(&dani, "dani's invite", 1).await;
    dani.poke();
    dani.reads("dani reads the whole note", &note, "Plano\nv2 sem a bia")
        .await;
    assert_eq!(newest_key(&dani, &note), 2);
    // And keeps up, and can write.
    ana.write(&note, "Plano\nv3");
    dani.reads("dani reads the next edit", &note, "Plano\nv3")
        .await;
    dani.write(&note, "Plano\nv4 da dani");
    ana.reads("dani's edit", &note, "Plano\nv4 da dani").await;

    // Bia, invited again, reads what was written while she was off it.
    share_when_ready(&ana, &note, &bia_code, Role::Editor).await;
    accept_invites(&bia, "bia's second invite", 1).await;
    bia.poke();
    bia.reads("bia reads the edits she missed", &note, "Plano\nv4 da dani")
        .await;

    ana.stop().await;
    bia.stop().await;
    dani.stop().await;
}

/// Changing a vault's keys (finding 8) moves it to a new account on the
/// same server: the first connection closes the old account with the
/// record kept from before (its other devices are cut off), the next one
/// fills the new account, and only the new phrase links a device to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_the_keys_moves_the_vault_to_a_new_account_and_closes_the_old_one() {
    let (addr, repo) = serve_keeping().await;
    let (mut a, mut b, old_phrase, note) = two_devices_then_one_offline(addr).await;

    let old_account = a.with(|w| w.account());
    let new_phrase = change_keys(&mut a);
    a.with(|w| w.set_note_text(&note, "# Depois\nda troca").unwrap());
    assert_ne!(a.with(|w| w.account()), old_account);
    a.start(addr).await;

    assert!(repo.is_closed(old_account).await.unwrap());
    let said_closed = |d: &Dev| {
        d.saw_event(|e| match e {
            Event::Status(Status::Offline { error, .. }) => error.contains("account was closed"),
            Event::Changes(c) => c.errors.iter().any(|m| m.contains("account was closed")),
            _ => false,
        })
    };
    b.until("the old account's device is told it is closed", said_closed)
        .await;
    assert_eq!(b.body(&note).as_deref(), Some("# Antes\nda troca"));

    // The old phrase finds nothing any more; the new one links a device
    // that reads what was written after the change.
    let old_lookup = Workspace::link_lookup(&old_phrase).unwrap();
    assert!(
        fetch_header(&url(addr), old_lookup)
            .await
            .unwrap()
            .is_none()
    );
    header_blob(addr, &new_phrase, WAIT, "no header for the new phrase").await;
    let mut c = Dev::link(addr, &new_phrase).await;
    c.start(addr).await;
    c.reads(
        "the note under the new account",
        &note,
        "# Depois\nda troca",
    )
    .await;
    // Both keep in step on the new account.
    c.write(&note, "# Depois\nda troca\nde C");
    a.reads("C's edit", &note, "# Depois\nda troca\nde C").await;

    a.stop().await;
    b.stop().await;
    c.stop().await;
}

/// A device revoked by another while it was offline still closes the old
/// account after changing its keys: the closing login uses a key of its
/// own, which no revocation names.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_revoked_while_offline_still_closes_the_old_account() {
    let (addr, repo) = serve_keeping().await;
    let (mut a, mut b, _, note) = two_devices_then_one_offline(addr).await;

    b.client().list_devices().await.unwrap();
    b.until("the device list", |d| {
        d.devices().is_some_and(|v| v.len() == 2)
    })
    .await;
    let a_device = b
        .devices()
        .unwrap()
        .into_iter()
        .find(|d| !d.this_device)
        .unwrap()
        .id;
    b.client().revoke_device(&a_device).await.unwrap();
    b.client().list_devices().await.unwrap();
    b.until("A's device revoked", |d| {
        d.devices()
            .is_some_and(|v| v.iter().any(|x| x.id == a_device && x.revoked))
    })
    .await;

    let old_account = a.with(|w| w.account());
    let new_phrase = change_keys(&mut a);
    a.start(addr).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while !repo.is_closed(old_account).await.unwrap() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the old account was never closed"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let new_lookup = Workspace::link_lookup(&new_phrase).unwrap();
    while fetch_header(&url(addr), new_lookup)
        .await
        .unwrap()
        .is_none()
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no header for the new phrase"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut c = Dev::link(addr, &new_phrase).await;
    c.start(addr).await;
    c.reads("the note under the new account", &note, "# Antes\nda troca")
        .await;

    a.stop().await;
    b.stop().await;
    c.stop().await;
}

/// Ana changes her keys while sharing a note with Bia as an editor. Her
/// app invites Bia again from the new account; Bia's inbox shows it as
/// Ana's move, accepting it moves the note there, and edits keep flowing
/// both ways on the new account.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shared_note_follows_its_owner_to_new_keys() {
    let (addr, repo) = serve_keeping().await;
    let [mut ana, mut bia] = online(addr).await;
    let note = ana
        .posted_note("ana's note on the server", "# Plano\nantes da troca")
        .await;
    let bia_code = bia.code();
    share_when_ready(&ana, &note, &bia_code, Role::Editor).await;
    accept_invites(&bia, "ana's invite", 1).await;
    bia.reads("the shared note's text", &note, "# Plano\nantes da troca")
        .await;
    bia.with(|w| w.name_contact(&ana.code(), "Ana").unwrap());
    ana.delivered("the share delivered").await;
    ana.stop().await;

    let old_code = ana.code();
    let old_account = ana.with(|w| w.account());
    change_keys(&mut ana);
    ana.with(|w| w.set_note_text(&note, "# Plano\ndepois da troca").unwrap());
    let new_code = ana.code();
    assert_ne!(new_code, old_code);
    ana.start(addr).await;
    assert!(repo.is_closed(old_account).await.unwrap());

    bia.invited("ana's invite from her new keys").await;
    let invite = bia.with(|w| w.incoming_shares().unwrap()).remove(0);
    assert_eq!(invite.moved_from_code.as_deref(), Some(old_code.as_str()));
    assert_eq!(invite.moved_from_name, "Ana");
    assert!(!invite.move_disputed);
    assert_eq!(invite.from_fingerprint, ana.with(|w| w.my_fingerprint()));
    assert_eq!(bia.with(|w| w.accept_share(invite.id).unwrap()), note);
    bia.poke();
    bia.reads(
        "what ana wrote after the change",
        &note,
        "# Plano\ndepois da troca",
    )
    .await;

    bia.write(&note, "# Plano\ndepois da troca\ne da Bia");
    ana.reads(
        "bia's edit on the new account",
        &note,
        "# Plano\ndepois da troca\ne da Bia",
    )
    .await;
    ana.write(&note, "# Plano\ndepois da troca\ne da Bia\ne da Ana");
    bia.reads(
        "ana's next edit",
        &note,
        "# Plano\ndepois da troca\ne da Bia\ne da Ana",
    )
    .await;

    ana.stop().await;
    bia.stop().await;
}

/// Bia, an editor on Ana's note, changes her keys. Her app tells Ana;
/// Ana accepts, and her app takes Bia's old identity off the note and
/// shares it again with the new one. Bia accepts that invite, shown as
/// Ana's, and edits keep flowing both ways, signed by the new identity.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_who_changes_keys_is_shared_again_by_the_owner() {
    let (addr, repo) = serve_keeping().await;
    let [mut ana, mut bia] = online(addr).await;
    let note = ana
        .posted_note("ana's note on the server", "# Plano\nantes da troca")
        .await;
    let old_bia = bia.code();
    share_when_ready(&ana, &note, &old_bia, Role::Editor).await;
    accept_invites(&bia, "ana's invite", 1).await;
    bia.reads("the shared note's text", &note, "# Plano\nantes da troca")
        .await;
    ana.with(|w| w.name_contact(&old_bia, "Bia").unwrap());
    bia.with(|w| w.name_contact(&ana.code(), "Ana").unwrap());
    ana.delivered("the share delivered").await;
    bia.stop().await;

    let old_account = bia.with(|w| w.account());
    change_keys(&mut bia);
    let new_bia = bia.code();
    assert_ne!(new_bia, old_bia);
    bia.start(addr).await;
    assert!(repo.is_closed(old_account).await.unwrap());
    bia.until("the notice to ana sent", |d| {
        d.with(|w| w.store().meta("identity_notices_owed").unwrap().is_none())
    })
    .await;

    ana.until("bia's notice", |d| {
        d.with(|w| w.incoming_handovers().unwrap().len()) == 1
    })
    .await;
    assert!(ana.with(|w| w.incoming_shares().unwrap()).is_empty());
    let notice = ana.with(|w| w.incoming_handovers().unwrap()).remove(0);
    assert_eq!(notice.moved_from_code, old_bia);
    assert_eq!(notice.moved_from_name, "Bia");
    assert_eq!(notice.from_code, new_bia);
    assert!(!notice.disputed);
    ana.client().accept_handover(notice.id).await.unwrap();
    ana.poke();
    ana.until("bia shared again on her new keys", |d| {
        d.with(|w| {
            w.store().meta("identity_handovers_owed").unwrap().is_none()
                && w.store().meta("pending_shares").unwrap().is_none()
                && w.store().meta("pending_revokes").unwrap().is_none()
        })
    })
    .await;
    let members = ana.with(|w| w.members(&note).unwrap());
    assert_eq!(members.len(), 1, "only the new identity");
    assert_eq!(members[0].code, new_bia);
    assert_eq!(members[0].role, "editor");
    assert_eq!(members[0].name, "Bia");

    accept_invites(&bia, "ana's invite to the new keys", 1).await;
    ana.write(&note, "# Plano\ndepois da troca");
    bia.reads(
        "what ana wrote after the change",
        &note,
        "# Plano\ndepois da troca",
    )
    .await;
    bia.write(&note, "# Plano\ndepois da troca\ne da Bia");
    ana.reads(
        "bia's edit from her new keys",
        &note,
        "# Plano\ndepois da troca\ne da Bia",
    )
    .await;

    ana.stop().await;
    bia.stop().await;
}

/// A device that was offline when another changed the vault's keys finds
/// its account closed, joins the new account with the new phrase and
/// brings what only it had: an edit, a note created there, a PDF attached
/// there. A note the other device deleted after this one had seen it stays
/// deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_device_joins_the_new_keys_and_brings_what_only_it_had() {
    let (addr, _repo) = serve_keeping().await;
    let (mut a, old_phrase) = Dev::create();
    let (kept, gone) = a.with(|w| {
        let k = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&k.id, "# Fica").unwrap();
        let g = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&g.id, "# Some").unwrap();
        (k.id, g.id)
    });
    a.start(addr).await;
    let mut b = Dev::link(addr, &old_phrase).await;
    b.start(addr).await;
    b.until("both notes on the other device", |d| {
        d.body(&kept).as_deref() == Some("# Fica") && d.body(&gone).as_deref() == Some("# Some")
    })
    .await;
    b.stop().await;
    a.stop().await;

    // Offline, B edits, creates and attaches; A deletes a note B had seen.
    let pdf = hand_pdf(40);
    let fresh = b.with(|w| {
        w.set_note_text(&kept, "# Fica\nescrito em B").unwrap();
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "# Nova em B").unwrap();
        match w.attach_pdf(&kept, "de-b.pdf", &pdf).unwrap() {
            qn_core::PdfAdded::Kept { .. } => {}
            other => panic!("expected Kept, got {other:?}"),
        }
        n.id
    });
    a.with(|w| {
        w.trash_note(&gone).unwrap();
        w.purge_note(&gone).unwrap();
    });
    let new_phrase = change_keys(&mut a);
    a.start(addr).await;

    // B comes back to a closed account and says so.
    b.learns_account_closed(addr).await;

    // The wrong phrase and a wrong password change nothing.
    let header = header_for(addr, &new_phrase).await;
    let old_account = b.with(|w| w.account());
    assert!(
        b.with(|w| w.relink(header.clone(), &new_phrase, "senha errada", FAST))
            .is_err()
    );
    assert_eq!(b.with(|w| w.account()), old_account);
    assert_eq!(b.body(&kept).as_deref(), Some("# Fica\nescrito em B"));

    b.with(|w| w.relink(header, &new_phrase, "cavalo correto bateria grampo", FAST))
        .unwrap();
    assert_eq!(b.with(|w| w.account()), a.with(|w| w.account()));
    assert!(!b.with(|w| w.account_closed_here().unwrap()));
    // Until the new account's notes come in, what B had is still readable.
    assert!(b.with(|w| w.carry_left().unwrap()).notes >= 2);
    b.start(addr).await;

    a.until("B's edit, note and PDF reach A", |d| {
        d.body(&kept).as_deref() == Some("# Fica\nescrito em B")
            && d.body(&fresh).as_deref() == Some("# Nova em B")
            && d.with(|w| holds_pdf(w, &kept, &pdf))
    })
    .await;
    b.nothing_left_to_bring().await;
    // The open screen hears of what was put back: the new note and the
    // note whose file came back are reported as changed on B itself.
    b.until("B's screen told of what came back", |d| {
        d.saw_event(|e| matches!(e, Event::Changes(c) if c.notes.contains(&fresh)))
            && d.saw_event(|e| matches!(e, Event::Changes(c) if c.attachments.contains(&kept)))
    })
    .await;
    assert!(
        a.body(&gone).is_none() && b.body(&gone).is_none(),
        "the note deleted on purpose stays deleted"
    );
    assert_eq!(
        b.with(|w| w.attachments(&kept).unwrap().len()),
        1,
        "the PDF is not doubled"
    );

    // Both keep in step on the new account.
    a.write(&fresh, "# Nova em B\ne lida em A");
    b.reads("A's edit", &fresh, "# Nova em B\ne lida em A")
        .await;

    a.stop().await;
    b.stop().await;
}

/// A note put back after joining the new keys reaches the open screen even
/// when what the step that put it back would send never leaves the device:
/// the session that fails takes its record of changes with it, so the
/// client tells the screen before it sends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_comes_back_reaches_the_screen_when_the_send_fails() {
    let (addr, _repo) = serve_keeping().await;
    let (mut a, old_phrase) = Dev::create();
    a.start(addr).await;
    let mut b = Dev::link(addr, &old_phrase).await;
    b.start(addr).await;
    b.stop().await;
    a.stop().await;

    // Offline, B writes a note A never saw; A changes its keys.
    let fresh = b.new_note("# Só em B");
    let new_phrase = change_keys(&mut a);
    a.start(addr).await;

    let header = header_for(addr, &new_phrase).await;
    b.with(|w| w.relink(header, &new_phrase, "cavalo correto bateria grampo", FAST))
        .unwrap();

    // The send after the step that puts the note back fails.
    b.host
        .fail_after_changes
        .store(true, std::sync::atomic::Ordering::SeqCst);
    b.start(addr).await;
    b.until("the note put back and the screen told", |d| {
        d.with(|w| w.carry_left().unwrap()).notes == 0
            && d.saw_event(|e| matches!(e, Event::Changes(c) if c.notes.contains(&fresh)))
    })
    .await;

    // Once sends go through again, the note reaches A.
    b.host
        .fail_after_changes
        .store(false, std::sync::atomic::Ordering::SeqCst);
    a.reads("B's note reaches A", &fresh, "# Só em B").await;
    a.stop().await;
    b.stop().await;
}

/// The header another device left for linking with `phrase`, once it is up.
async fn header_for(addr: SocketAddr, phrase: &str) -> qn_crypto::VaultHeader {
    let blob = header_blob(addr, phrase, WAIT, "no header").await;
    Workspace::open_linked_header(phrase, &blob).unwrap()
}

/// Whether the note `note` has a PDF attached whose bytes are `pdf`.
fn holds_pdf(w: &mut Workspace, note: &str, pdf: &[u8]) -> bool {
    w.attachments(note).unwrap().iter().any(|f| {
        w.attachment_file(&f.id)
            .map(|(_, bytes)| bytes == pdf)
            .unwrap_or(false)
    })
}

/// Changes the vault's keys on `d` and returns the new phrase.
fn change_keys(d: &mut Dev) -> String {
    d.with(|w| {
        let p = w.begin_master_rotation(PW).unwrap();
        w.confirm_master_rotation(p.expose()).unwrap();
        p.expose().to_owned()
    })
}

/// A device that joined the new keys but had not unpacked what it brought
/// yet when the keys changed a second time takes all of it to the newest
/// keys: an edit, a note only it had, one in its trash and a PDF.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_was_not_unpacked_yet_survives_a_second_change_of_keys() {
    let (addr, _repo) = serve_keeping().await;
    let (mut a, old_phrase) = Dev::create();
    let kept = a.with(|w| {
        let k = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&k.id, "# Fica").unwrap();
        k.id
    });
    a.start(addr).await;
    let mut b = Dev::link(addr, &old_phrase).await;
    b.start(addr).await;
    b.reads("the note on B", &kept, "# Fica").await;
    b.stop().await;
    a.stop().await;

    let pdf = hand_pdf(91);
    let (fresh, binned) = b.with(|w| {
        w.set_note_text(&kept, "# Fica\nescrito em B").unwrap();
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "# Só em B").unwrap();
        let t = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&t.id, "# Lixo de B").unwrap();
        w.trash_note(&t.id).unwrap();
        match w.attach_pdf(&kept, "de-b.pdf", &pdf).unwrap() {
            qn_core::PdfAdded::Kept { .. } => {}
            other => panic!("expected Kept, got {other:?}"),
        }
        (n.id, t.id)
    });

    // B joins the first new keys, but never connects to unpack.
    let first = change_keys(&mut a);
    a.start(addr).await;
    let header = header_for(addr, &first).await;
    b.with(|w| w.relink(header, &first, "cavalo correto bateria grampo", FAST))
        .unwrap();
    let left = b.with(|w| w.carry_left().unwrap());
    assert!(left.notes >= 3 && left.files == 1, "{left:?}");
    a.stop().await;

    // The keys change again before B ever reaches the server.
    let second = change_keys(&mut a);
    a.start(addr).await;
    let header = header_for(addr, &second).await;
    b.with(|w| w.relink(header, &second, "cavalo correto bateria grampo", FAST))
        .unwrap();
    assert_eq!(b.with(|w| w.account()), a.with(|w| w.account()));
    let again = b.with(|w| w.carry_left().unwrap());
    assert_eq!(again, left, "the box goes along whole");
    b.start(addr).await;

    a.until("all of B's reach the newest keys", |d| {
        d.body(&kept).as_deref() == Some("# Fica\nescrito em B")
            && d.body(&fresh).as_deref() == Some("# Só em B")
            && d.with(|w| w.trashed().unwrap().iter().any(|n| n.id == binned))
            && d.with(|w| holds_pdf(w, &kept, &pdf))
    })
    .await;
    b.nothing_left_to_bring().await;
    assert!(
        b.with(|w| w.trashed().unwrap().iter().any(|n| n.id == binned)),
        "still in B's trash"
    );

    a.stop().await;
    b.stop().await;
}

/// The same PDF attached on both devices while apart is kept once after
/// the old device joins the new keys; a note the other device moved to the
/// trash keeps the old device's edit, and stays in the trash.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides() {
    let (addr, _repo) = serve_keeping().await;
    let (mut a, old_phrase) = Dev::create();
    let (paper, binned) = a.with(|w| {
        let p = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&p.id, "# Artigo").unwrap();
        let t = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&t.id, "# Lixeira").unwrap();
        (p.id, t.id)
    });
    a.start(addr).await;
    let mut b = Dev::link(addr, &old_phrase).await;
    b.start(addr).await;
    // Their text, not only their rows: B writing into a note whose text has
    // not arrived yet makes a second, unrelated "# Lixeira" that the merge
    // rightly keeps, and the test would read that as a doubled note.
    b.until("both notes' text on B", |d| {
        d.body(&paper).as_deref() == Some("# Artigo")
            && d.body(&binned).as_deref() == Some("# Lixeira")
    })
    .await;
    b.stop().await;
    a.stop().await;

    let pdf = hand_pdf(77);
    let attach = |w: &mut Workspace| match w.attach_pdf(&paper, "silva2021.pdf", &pdf).unwrap() {
        qn_core::PdfAdded::Kept { .. } => {}
        other => panic!("expected Kept, got {other:?}"),
    };
    b.with(|w| {
        attach(w);
        w.set_note_text(&binned, "# Lixeira\nmexida em B").unwrap();
    });
    a.with(|w| {
        attach(w);
        w.trash_note(&binned).unwrap();
    });
    let new_phrase = change_keys(&mut a);
    a.start(addr).await;

    b.learns_account_closed(addr).await;
    let header = header_for(addr, &new_phrase).await;
    b.with(|w| w.relink(header, &new_phrase, "cavalo correto bateria grampo", FAST))
        .unwrap();
    // Measured from before the connection opens: the first tick of the
    // 5 s timer then falls past the bound, so only the prompt poll passes.
    let started = std::time::Instant::now();
    b.start(addr).await;
    a.reads(
        "B's edit in the trashed note",
        &binned,
        "# Lixeira\nmexida em B",
    )
    .await;
    // Each document B reads to its end lets the next step go at once (the
    // notes it lists, then the carried note), instead of one step per
    // tick of the client's 5 s timer; here that is about a quarter of a
    // second.
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the carried edit waited for the timer: {:?}",
        started.elapsed()
    );
    b.nothing_left_to_bring().await;
    // In the trash on both: not active, and not gone either.
    let trashed = |d: &Dev| d.with(|w| w.trashed().unwrap().iter().any(|n| n.id == binned));
    assert!(trashed(&a) && trashed(&b), "the note stays in the trash");
    for d in [&a, &b] {
        let files = d.with(|w| w.attachments(&paper).unwrap());
        assert_eq!(files.len(), 1, "the PDF is kept once: {files:?}");
        assert!(d.with(|w| w.attachment_file(&files[0].id).unwrap().1 == pdf));
    }

    a.stop().await;
    b.stop().await;
}

/// Every version of `note` this device keeps (its stored snapshot and
/// the changes after it), as Loro's JSON export of the whole history.
fn stored_history(d: &Dev, note: &str) -> String {
    d.with(|w| {
        let doc = loro::LoroDoc::new();
        if let Some(snapshot) = w.store().snapshot(note).unwrap() {
            doc.import(&snapshot).unwrap();
        }
        let updates: Vec<Vec<u8>> = w
            .store()
            .updates(note)
            .unwrap()
            .into_iter()
            .map(|u| u.data)
            .collect();
        if let Err(e) = doc.import_batch(&updates) {
            panic!("{} updates: {e}", updates.len());
        }
        let json = doc
            .export_json_updates_without_peer_compression(
                &loro::VersionVector::default(),
                &doc.oplog_vv(),
            )
            .unwrap();
        serde_json::to_string(&json).unwrap()
    })
}

/// Deliverable 9: "Esquecer versões anteriores" takes text typed and
/// deleted out of every version kept, here and on the server. The
/// server never sends the owner's own edits back, so the fold covers them
/// only because each answer steps the cursor over them; the member's copy
/// forgets once the fold reaches it, and someone invited afterwards
/// reads a history that never held the deleted text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forgetting_earlier_versions_reaches_the_server_and_every_member() {
    let addr = serve().await;
    let [mut ana, mut bia, mut dani] = online(addr).await;

    let note = ana.posted_note("the note on the server", "Plano").await;
    let bia_code = bia.code();
    share_when_ready(&ana, &note, &bia_code, Role::Editor).await;
    accept_invites(&bia, "bia's invite", 1).await;
    bia.reads("bia reads the note", &note, "Plano").await;

    ana.write(&note, "Plano SEGREDO");
    bia.reads("the secret reaches bia", &note, "Plano SEGREDO")
        .await;
    ana.write(&note, "Plano final");
    bia.reads("the secret is deleted", &note, "Plano final")
        .await;
    assert!(stored_history(&ana, &note).contains("SEGREDO"));
    assert!(stored_history(&bia, &note).contains("SEGREDO"));

    ana.with(|w| w.forget_note_versions(&note)).unwrap();
    assert!(!stored_history(&ana, &note).contains("SEGREDO"));
    ana.poke();
    ana.until("the server's history is folded", |d| {
        d.with(|w| w.store().meta("note_folds").unwrap().is_none())
    })
    .await;
    bia.poke();
    bia.until("bia's copy forgets the secret", |d| {
        d.with(|w| w.store().meta("note_scrubs").unwrap().is_none())
            && !stored_history(d, &note).contains("SEGREDO")
    })
    .await;
    assert_eq!(bia.body(&note).as_deref(), Some("Plano final"));

    let dani_code = dani.code();
    share_when_ready(&ana, &note, &dani_code, Role::Reader).await;
    accept_invites(&dani, "dani's invite", 1).await;
    dani.poke();
    dani.reads("dani reads the note", &note, "Plano final")
        .await;
    assert!(!stored_history(&dani, &note).contains("SEGREDO"));

    ana.stop().await;
    bia.stop().await;
    dani.stop().await;
}

/// A relay whose server the test can swap: the devices keep one address,
/// and so one server URL, while the server behind it changes, as when the
/// same domain comes back from a backup. Connections made before a swap
/// stay with the old server, so the test stops its devices first.
///
/// > Analogy: the post office keeps its street address while the sorting
/// > room behind the counter is rebuilt from last week's copy.
async fn swappable(to: SocketAddr) -> (SocketAddr, std::sync::Arc<std::sync::Mutex<SocketAddr>>) {
    let target = std::sync::Arc::new(std::sync::Mutex::new(to));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let current = target.clone();
    tokio::spawn(async move {
        while let Ok((mut inner, _)) = listener.accept().await {
            let to = *current.lock().unwrap();
            tokio::spawn(async move {
                if let Ok(mut outer) = tokio::net::TcpStream::connect(to).await {
                    let _ = tokio::io::copy_bidirectional(&mut inner, &mut outer).await;
                }
            });
        }
    });
    (addr, target)
}

/// Waits until `test` holds for what the repository answers, failing the
/// test (and naming `what`) after [`WAIT`].
async fn repo_until<F, Fut>(what: &str, test: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + WAIT;
    while !test().await {
        assert!(tokio::time::Instant::now() < deadline, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_restored_from_a_backup_gets_back_what_it_lost() {
    // Phase 14, deliverable 7b: the server is put back from last night's
    // copy. What the devices did since (an edit, a new note, two removals
    // with their key changes, a revoked device) is no longer there. The
    // owner's device notices the new log generation, sends everything
    // again, climbs the key versions the copy lacks, and removes again the
    // people and the device it had removed.
    use qn_core::proto::{doc_id, doc_salt};

    let (first, repo) = serve_keeping().await;
    let (addr, target) = swappable(first).await;
    let (mut ana, phrase) = Dev::create();
    ana.start(addr).await;
    let [mut bia, mut caio, mut dan, mut eva] = online(addr).await;
    let note = ana.posted_note("the note on the server", "Ata\nv1").await;
    // A note the copy still holds, deleted for good after it.
    let doomed = ana.posted_note("a note to delete", "Apagar").await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(addr).await;
    laptop
        .reads("the note on the laptop", &note, "Ata\nv1")
        .await;

    // Before the copy: Bia edits the note, Caio and Dan read it.
    share_editor_and_reader(&ana, &note, &bia.code(), &caio.code()).await;
    ana.client()
        .share_as(&note, &dan.code(), Role::Reader)
        .await
        .unwrap();
    ana.delivered("the invites").await;
    for d in [&bia, &caio, &dan] {
        accept_invites(d, "the invite", 1).await;
        d.reads("the note", &note, "Ata\nv1").await;
    }
    // Eva comes and goes before the copy, so the copy already holds a key
    // change: the versions made after it must then be announced again in
    // order, one step at a time.
    ana.client()
        .share_as(&note, &eva.code(), Role::Reader)
        .await
        .unwrap();
    accept_invites(&eva, "eva's invite", 1).await;
    eva.reads("eva reads the note", &note, "Ata\nv1").await;
    ana.client().unshare(&note, &eva.code()).await.unwrap();
    ana.poke();
    ana.until("eva's removal settles", settled).await;
    caio.stop().await;
    dan.stop().await;
    eva.stop().await;
    let account = ana.with(|w| w.account());
    let doc = doc_id(&account, &doc_salt(&note));
    let copied = repo.newest_key_version(doc).await.unwrap();
    assert!(copied >= 1, "the copy holds a key change");
    let caio_account = caio.with(|w| w.account());
    let dan_account = dan.with(|w| w.account());
    let backup = repo.restored_copy();

    // After the copy: an edit, a new note, two removals and a revoked
    // device, all lost when the server comes back from the copy.
    ana.write(&note, "Ata\nv2");
    bia.reads("bia reads v2", &note, "Ata\nv2").await;
    let fresh = ana
        .posted_note("the new note", "Nova depois do backup")
        .await;
    let doomed_doc = doc_id(&account, &doc_salt(&doomed));
    ana.with(|w| {
        w.trash_note(&doomed).unwrap();
        w.purge_note(&doomed).unwrap();
    });
    ana.poke();
    repo_until("the note deleted on the server", || async {
        repo.access(doomed_doc, account).await.unwrap() == Access::NoDoc
    })
    .await;
    let start = newest_key(&ana, &note);
    for code in [caio.code(), dan.code()] {
        ana.client().unshare(&note, &code).await.unwrap();
        ana.poke();
        ana.until("the removal settles", settled).await;
    }
    assert_eq!(newest_key(&ana, &note), start + 2);
    assert_eq!(
        start, copied,
        "the copy's newest key is the one changed from"
    );
    ana.client().list_devices().await.unwrap();
    ana.until("the device list", |d| {
        d.devices().is_some_and(|v| v.len() == 2)
    })
    .await;
    let lost = ana
        .devices()
        .unwrap()
        .into_iter()
        .find(|d| !d.this_device)
        .unwrap()
        .id;
    ana.client().revoke_device(&lost).await.unwrap();
    ana.client().list_devices().await.unwrap();
    ana.until("the laptop revoked", |d| {
        d.devices()
            .is_some_and(|v| v.iter().any(|x| x.id == lost && x.revoked))
    })
    .await;
    laptop.stop().await;

    // The server comes back from the copy, at the same address.
    ana.stop().await;
    bia.stop().await;
    *target.lock().unwrap() = serve_repo(backup.clone(), "e2e").await;
    ana.start(addr).await;
    bia.start(addr).await;

    // The removals and the revoked device are made again on the restored
    // server, and the key versions it lacks are announced again.
    repo_until("caio and dan removed again", || async {
        backup.access(doc, caio_account).await.unwrap() == Access::Denied
            && backup.access(doc, dan_account).await.unwrap() == Access::Denied
    })
    .await;
    repo_until("the laptop revoked again", || async {
        backup.devices(account).await.unwrap().iter().any(|d| {
            d.revoked
                && d.device
                    .0
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
                    == lost
        })
    })
    .await;
    repo_until("the deleted note deleted again", || async {
        backup.access(doomed_doc, account).await.unwrap() == Access::NoDoc
    })
    .await;
    ana.until("nothing left to send again", settled).await;
    let newest = newest_key(&ana, &note);
    repo_until("every key version on the server", || async {
        backup.newest_key_version(doc).await.unwrap() == newest
    })
    .await;

    // Bia still edits with Ana; what they write now reaches both.
    ana.write(&note, "Ata\nv3 depois da restauração");
    bia.reads("bia reads v3", &note, "Ata\nv3 depois da restauração")
        .await;
    bia.write(&note, "Ata\nv4 da Bia");
    ana.reads("ana reads bia's v4", &note, "Ata\nv4 da Bia")
        .await;

    // A device linked now gets everything, including what the copy lacked.
    let mut phone = Dev::link(addr, &phrase).await;
    phone.start(addr).await;
    phone
        .reads("the note on a new device", &note, "Ata\nv4 da Bia")
        .await;
    phone
        .reads(
            "the note made after the copy",
            &fresh,
            "Nova depois do backup",
        )
        .await;

    ana.stop().await;
    bia.stop().await;
    phone.stop().await;
}
