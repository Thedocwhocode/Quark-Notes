//! "Nada em claro": phase 10, deliverable 2 of the maturity plan.
//!
//! Two devices of one account and a second person write every kind of
//! content the app keeps (note text and title, folder name, whiteboard text,
//! PDF name and contents, a conversation, a memory, a reference, a cover
//! template, a contact name, a shared note and its title), and everything
//! syncs through a real server. A recording relay sits between the devices
//! and the server and keeps every byte both ways. Then the test searches,
//! for each known phrase:
//!
//! - the recorded traffic, raw and with the WebSocket frames unmasked;
//! - everything the server's repository keeps (memory, or a real database
//!   when `QN_TEST_DATABASE_URL` is set);
//! - every file in each device's vault folder.
//!
//! A single hit fails the test. Positive controls prove the search can see:
//! the server's name, which the protocol sends in clear, must be found, and
//! every log entry the server stored must turn up in the unmasked traffic.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qn_core::{ChatMessage, CoverKind, KdfParams, NoteKind, Workspace};
use qn_sync_client::{Event, Host, Status, SyncClient, fetch_header};
use qn_sync_server::{MemRepo, PgRepo, app};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";
const WAIT: Duration = Duration::from_secs(20);
/// Sent by the server in clear in its welcome: the positive control.
const SERVER_NAME: &str = "servidor-controle-positivo-4417";

/// Every phrase the user writes, with what kind of content it is. Each one
/// is distinctive enough that finding it anywhere means it leaked.
const PHRASES: &[(&str, &str)] = &[
    ("nome de pasta", "Pasta Girassol Quântico"),
    ("título de nota", "Título Hipopótamo Lilás"),
    ("texto de nota", "zebra-violeta-7731"),
    ("texto com acento", "coração da questão é ação"),
    ("edição do segundo aparelho", "ornitorrinco-azul-2208"),
    ("texto do quadro", "capivara-do-quadro-5590"),
    ("nome do PDF", "tese-pelicano-secreto"),
    ("conteúdo do PDF", "tamandua-dentro-do-pdf-6612"),
    ("pergunta na conversa", "pergunta-quati-3307"),
    ("resposta na conversa", "resposta-jabuti-9913"),
    ("lembrança do assistente", "lembranca-lontra-4471"),
    ("título de referência", "Arara Vermelha Bibliográfica"),
    ("autor de referência", "Pernalonga"),
    ("modelo de capa", "capa-tucano-1206"),
    ("nome de contato", "Flamingo Contatado"),
    ("título compartilhado", "Gaivota Compartilhada"),
    ("texto compartilhado", "segredo-dividido-3141"),
    ("edição de quem recebeu", "golfinho-da-bia-5150"),
];

// ---------------------------------------------------------------- relay

/// One direction of one connection through the relay.
struct Stream {
    to_server: bool,
    bytes: Vec<u8>,
}

type Tape = Arc<Mutex<Vec<Arc<Mutex<Stream>>>>>;

/// A TCP relay in front of `server` that keeps every byte in `tape`.
async fn relay(server: SocketAddr, tape: Tape) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(upstream) = tokio::net::TcpStream::connect(server).await else {
                continue;
            };
            let up = Arc::new(Mutex::new(Stream {
                to_server: true,
                bytes: Vec::new(),
            }));
            let down = Arc::new(Mutex::new(Stream {
                to_server: false,
                bytes: Vec::new(),
            }));
            tape.lock().unwrap().extend([up.clone(), down.clone()]);
            let (cr, cw) = client.into_split();
            let (sr, sw) = upstream.into_split();
            tokio::spawn(pump(cr, sw, up));
            tokio::spawn(pump(sr, cw, down));
        }
    });
    addr
}

async fn pump(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    keep: Arc<Mutex<Stream>>,
) {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        keep.lock().unwrap().bytes.extend_from_slice(&buf[..n]);
        if to.write_all(&buf[..n]).await.is_err() {
            break;
        }
    }
    let _ = to.shutdown().await;
}

/// The payloads of every WebSocket frame in one direction, unmasked and
/// joined. Skips the HTTP upgrade; stops at a frame cut short.
fn ws_payloads(stream: &[u8]) -> Vec<u8> {
    let Some(start) = stream.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Vec::new();
    };
    let mut i = start + 4;
    let mut out = Vec::new();
    while i + 2 <= stream.len() {
        let masked = stream[i + 1] & 0x80 != 0;
        let mut len = (stream[i + 1] & 0x7f) as usize;
        i += 2;
        if len == 126 {
            if i + 2 > stream.len() {
                break;
            }
            len = u16::from_be_bytes([stream[i], stream[i + 1]]) as usize;
            i += 2;
        } else if len == 127 {
            if i + 8 > stream.len() {
                break;
            }
            len = u64::from_be_bytes(stream[i..i + 8].try_into().unwrap()) as usize;
            i += 8;
        }
        let mask = if masked {
            if i + 4 > stream.len() {
                break;
            }
            let m = [stream[i], stream[i + 1], stream[i + 2], stream[i + 3]];
            i += 4;
            Some(m)
        } else {
            None
        };
        if i + len > stream.len() {
            break;
        }
        let payload = &stream[i..i + len];
        match mask {
            Some(m) => out.extend(payload.iter().enumerate().map(|(k, b)| b ^ m[k % 4])),
            None => out.extend_from_slice(payload),
        }
        i += len;
    }
    out
}

fn contains(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn the_frame_reader_unmasks_what_a_client_sends() {
    // A client frame (masked) with a 16-bit length, then a server frame.
    let text = "olá ".repeat(40);
    let payload = text.as_bytes();
    let key = [0x37, 0xfa, 0x21, 0x3d];
    let mut s = b"GET /v1/sync HTTP/1.1\r\nHost: x\r\n\r\n".to_vec();
    s.extend([0x82, 0x80 | 126]);
    s.extend((payload.len() as u16).to_be_bytes());
    s.extend(key);
    s.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
    s.extend([0x82, 5]);
    s.extend(b"pong!");
    // The masked bytes hide the text; the reader brings it back.
    assert!(contains(&s, payload).is_none());
    let out = ws_payloads(&s);
    assert!(contains(&out, payload).is_some());
    assert!(contains(&out, b"pong!").is_some());
}

// ---------------------------------------------------------------- devices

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

struct Dev {
    dir: tempfile::TempDir,
    host: Arc<TestHost>,
    client: Option<SyncClient>,
}

fn url(addr: SocketAddr) -> String {
    format!("ws://{addr}/v1/sync")
}

impl Dev {
    fn new(ws: Workspace, dir: tempfile::TempDir) -> Self {
        Self {
            dir,
            host: Arc::new(TestHost {
                ws: Mutex::new(Some(ws)),
                events: Mutex::new(Vec::new()),
            }),
            client: None,
        }
    }

    fn create() -> (Self, String) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
        (Self::new(ws, dir), phrase.expose().to_owned())
    }

    async fn link(addr: SocketAddr, phrase: &str) -> Self {
        let lookup = Workspace::link_lookup(phrase).unwrap();
        // The first device uploads its header once its manifest is all on
        // the server, a moment after it logs in.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let blob = loop {
            if let Some(blob) = fetch_header(&url(addr), lookup).await.unwrap() {
                break blob;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the first device uploads its header"
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        };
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

    fn with<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> R {
        self.host.with_workspace(f).unwrap()
    }

    async fn start(&mut self, addr: SocketAddr) {
        self.with(|w| w.enable_sync(&url(addr))).unwrap();
        self.client = Some(SyncClient::start(self.host.clone(), url(addr)));
        self.until("online", |d| {
            d.host
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, Event::Status(Status::Online)))
        })
        .await;
    }

    async fn stop(&mut self) {
        if let Some(c) = self.client.take() {
            c.stop().await;
        }
    }

    fn poke(&self) {
        self.client.as_ref().unwrap().poke();
    }

    async fn until(&self, what: &str, cond: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !cond(self) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn body(&self, note: &str) -> Option<String> {
        self.with(|w| w.read_note(note).ok().map(|c| c.body))
    }

    async fn settled(&self) {
        self.until("everything sent", |d| {
            d.with(|w| w.store().unsynced(10).unwrap().is_empty())
        })
        .await;
    }

    /// Closes the vault so its files are what a thief would copy.
    fn close(&self) {
        self.host.ws.lock().unwrap().take();
    }
}

/// A PDF whose content stream carries `text`.
fn pdf_with(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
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

/// Every file under `dir`. A file or folder that cannot be read fails the
/// test, so the search never passes by skipping part of the vault.
fn files_under(dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()));
    for entry in entries {
        let p = entry
            .unwrap_or_else(|e| panic!("cannot read an entry of {}: {e}", dir.display()))
            .path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            let bytes =
                std::fs::read(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()));
            out.push((p.display().to_string(), bytes));
        }
    }
}

// ---------------------------------------------------------------- scenario

/// What a thief of each place would have.
struct Loot {
    /// Name of the place and its bytes.
    places: Vec<(String, Vec<u8>)>,
    /// Unmasked payloads, client to server, joined.
    sent: Vec<u8>,
    /// Unmasked payloads, server to client, joined.
    received: Vec<u8>,
}

/// Writes every kind of content on three vaults syncing through `server`
/// behind a recording relay, and returns the traffic and the vault files.
async fn write_everything_and_sync(server: SocketAddr) -> Loot {
    let tape: Tape = Arc::default();
    let addr = relay(server, tape.clone()).await;
    let pdf = pdf_with("tamandua-dentro-do-pdf-6612");

    // Ana's first device writes before sync is ever on.
    let (mut a1, phrase) = Dev::create();
    let (note, chat, att) = a1.with(|w| {
        let f = w.create_folder("Pasta Girassol Quântico", None).unwrap();
        let n = w.create_note(Some(&f.id), NoteKind::Doc).unwrap();
        w.set_note_text(
            &n.id,
            "# Título Hipopótamo Lilás\nCorpo com zebra-violeta-7731.\n\
             O coração da questão é ação.",
        )
        .unwrap();
        let board = w.create_note(None, NoteKind::Canvas).unwrap();
        w.canvas_put_with_text(
            &board.id,
            "el-1",
            r#"{"type":"text","text":"capivara-do-quadro-5590","x":10,"y":20}"#,
            Some("capivara-do-quadro-5590"),
        )
        .unwrap();
        let att = match w
            .add_pdf(Some(&f.id), "tese-pelicano-secreto.pdf", &pdf)
            .unwrap()
        {
            qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        };
        let c = w.start_chat().unwrap();
        w.add_chat_message(&c.id, &ChatMessage::user("pergunta-quati-3307"))
            .unwrap();
        w.add_chat_message(&c.id, &ChatMessage::assistant("resposta-jabuti-9913"))
            .unwrap();
        w.remember("lembranca-lontra-4471").unwrap();
        w.import_references(
            Some(&f.id),
            "@article{pernalonga2024,\n  author = {Pernalonga, Ana},\n  \
             title = {Arara Vermelha Bibliográfica},\n  journal = {Revista},\n  year = {2024}\n}\n",
        )
        .unwrap();
        w.save_cover_template(
            None,
            "capa-tucano-1206",
            CoverKind::Note,
            "## .read {titulo}",
        )
        .unwrap();
        (n.id, c.id, att)
    });
    a1.start(addr).await;
    a1.settled().await;

    // Her second device links with the phrase and gets everything.
    let mut a2 = Dev::link(addr, &phrase).await;
    a2.start(addr).await;
    a2.until("everything on the second device", |d| {
        d.body(&note)
            .is_some_and(|b| b.contains("zebra-violeta-7731"))
            && d.with(|w| {
                w.attachment_file(&att).is_ok_and(|(_, b)| b == pdf)
                    && w.chat(&chat).is_ok_and(|m| m.len() == 2)
                    && w.facts().unwrap().len() == 1
            })
    })
    .await;
    a2.with(|w| {
        w.set_note_text(
            &note,
            "# Título Hipopótamo Lilás\nCorpo com zebra-violeta-7731.\n\
             O coração da questão é ação.\nornitorrinco-azul-2208",
        )
        .unwrap()
    });
    a2.poke();
    a1.until("the second device's edit", |d| {
        d.body(&note)
            .is_some_and(|b| b.contains("ornitorrinco-azul-2208"))
    })
    .await;

    // Bia, another person: Ana names her and shares a note; Bia edits it.
    let (mut bia, _) = Dev::create();
    bia.start(addr).await;
    let bia_code = bia.with(|w| w.my_share_code());
    let shared = a1.with(|w| {
        w.name_contact(&bia_code, "Flamingo Contatado").unwrap();
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "Gaivota Compartilhada\nsegredo-dividido-3141")
            .unwrap();
        n.id
    });
    a1.poke();
    a1.settled().await;
    a1.client
        .as_ref()
        .unwrap()
        .share(&shared, &bia_code)
        .await
        .unwrap();
    bia.until("the invitation", |d| {
        d.with(|w| w.incoming_shares().unwrap().len()) == 1
    })
    .await;
    let invite = bia.with(|w| w.incoming_shares().unwrap())[0].id;
    bia.with(|w| w.accept_share(invite).unwrap());
    bia.poke();
    bia.until("the shared text", |d| {
        d.body(&shared)
            .is_some_and(|b| b.contains("segredo-dividido-3141"))
    })
    .await;
    bia.with(|w| {
        w.set_note_text(
            &shared,
            "Gaivota Compartilhada\nsegredo-dividido-3141\ngolfinho-da-bia-5150",
        )
        .unwrap()
    });
    bia.poke();
    a1.until("Bia's edit", |d| {
        d.body(&shared)
            .is_some_and(|b| b.contains("golfinho-da-bia-5150"))
    })
    .await;
    a2.until("the contact name and the share on the second device", |d| {
        d.body(&shared)
            .is_some_and(|b| b.contains("golfinho-da-bia-5150"))
    })
    .await;

    for d in [&a1, &a2, &bia] {
        d.settled().await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    for d in [&mut a1, &mut a2, &mut bia] {
        d.stop().await;
        d.close();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;

    let mut places = Vec::new();
    let mut sent = Vec::new();
    let mut received = Vec::new();
    for (i, s) in tape.lock().unwrap().iter().enumerate() {
        let s = s.lock().unwrap();
        let dir = if s.to_server {
            "ao servidor"
        } else {
            "do servidor"
        };
        let payloads = ws_payloads(&s.bytes);
        places.push((format!("tráfego {i} {dir}, bruto"), s.bytes.clone()));
        places.push((format!("tráfego {i} {dir}, sem máscara"), payloads.clone()));
        if s.to_server {
            &mut sent
        } else {
            &mut received
        }
        .extend(payloads);
    }
    for (who, d) in [("Ana 1", &a1), ("Ana 2", &a2), ("Bia", &bia)] {
        let mut files = Vec::new();
        files_under(d.dir.path(), &mut files);
        assert!(!files.is_empty(), "{who}'s vault has files");
        for (path, bytes) in files {
            places.push((format!("cofre de {who}: {path}"), bytes));
        }
    }
    assert!(
        sent.len() > pdf.len(),
        "the relay saw the PDF go up ({} bytes sent)",
        sent.len()
    );
    Loot {
        places,
        sent,
        received,
    }
}

/// Fails with every phrase found, and where.
fn assert_nothing_in_clear(loot: &Loot, server: &[Vec<u8>]) {
    // Positive controls: the search sees what is in clear, and the unmasked
    // traffic is the real traffic.
    assert!(
        contains(&loot.received, SERVER_NAME.as_bytes()).is_some(),
        "the server's name travels in clear and the search must find it"
    );
    let logs: Vec<&Vec<u8>> = server.iter().filter(|b| b.len() >= 64).collect();
    assert!(!logs.is_empty(), "the server stored something");
    let seen =
        |b: &[u8]| contains(&loot.sent, b).is_some() || contains(&loot.received, b).is_some();
    // An account's identity is stored as its two public keys joined; they
    // travel as two separate 32-byte fields.
    let missing: Vec<String> = logs
        .iter()
        .filter(|b| !seen(b) && !(b.len() == 64 && seen(&b[..32]) && seen(&b[32..])))
        .map(|b| format!("{} bytes, starts {:02x?}", b.len(), &b[..16]))
        .collect();
    assert!(
        missing.is_empty(),
        "every stored entry turns up in the unmasked traffic; missing:\n{}",
        missing.join("\n")
    );

    let mut places: Vec<(String, &[u8])> = loot
        .places
        .iter()
        .map(|(n, b)| (n.clone(), b.as_slice()))
        .collect();
    for (i, b) in server.iter().enumerate() {
        places.push((format!("banco do servidor, campo {i}"), b));
    }
    let mut leaks = Vec::new();
    for (kind, phrase) in PHRASES {
        for (place, bytes) in &places {
            if let Some(at) = contains(bytes, phrase.as_bytes()) {
                leaks.push(format!("{kind} ({phrase:?}) em {place}, byte {at}"));
            }
        }
    }
    assert!(leaks.is_empty(), "conteúdo em claro:\n{}", leaks.join("\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_the_user_writes_leaves_in_clear() {
    let repo = MemRepo::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = listener.local_addr().unwrap();
    let served = repo.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app(served, SERVER_NAME).into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let loot = write_everything_and_sync(server).await;
    assert_nothing_in_clear(&loot, &repo.stored_bytes());
}

/// The same against a real database (Postgres or pgrust), whose tables are
/// read back whole. Runs when `QN_TEST_DATABASE_URL` is set; CI sets it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_reaches_the_database_in_clear() {
    let Ok(db) = std::env::var("QN_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("QN_REQUIRE_DB").is_err(),
            "QN_REQUIRE_DB is set but QN_TEST_DATABASE_URL is not"
        );
        eprintln!("skipping: QN_TEST_DATABASE_URL not set");
        return;
    };
    let repo = PgRepo::connect(&db)
        .await
        .expect("connect to the database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests().await.expect("reset the database");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app(repo, SERVER_NAME).into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let loot = write_everything_and_sync(server).await;
    let reader = PgRepo::connect(&db).await.expect("connect again to read");
    let stored = reader.stored_bytes().await.expect("read every table");
    assert_nothing_in_clear(&loot, &stored);
}
