//! "Índice cheio": phase 14, deliverable 1 of the maturity plan.
//!
//! Since protocol 12 the server holds each account to ceilings of space,
//! items and bytes a day. The account index (the manifest) has room of its
//! own past them, so a full account can still change its list of notes:
//! that is how it deletes anything. But that room counts the index's own
//! log, and an account from before the room existed can hold a log that
//! is already over it. Erasing a note there used to stall for ever: the
//! index change that drops the note was refused, and the note's deletion
//! waits for that change, so the space never came free.
//!
//! One device syncs a note and a long index history through a real server
//! with no ceilings. The server then restarts, on the same address and
//! data, with ceilings the account is already past and an index room its
//! log already fills. The device erases the note, and the test checks, on
//! the server itself, that:
//!
//! - the index is folded (one base in place of its whole log), with the
//!   change that drops the note in it, and nothing of the index is left
//!   waiting on the device;
//! - the note's document is deleted, and the account's usage falls.
//!
//! When even the fold cannot help, the note's deletion goes before the
//! index change. A second test makes the device that deleted it drop off
//! right then, its index change never sent, and checks that the account's
//! other device still drops the note: the deletion's receipt, kept by the
//! server, proves it.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Dev, url};
use futures_util::{SinkExt, StreamExt};
use qn_sync_proto::{
    ClientMsg, DocId, MANIFEST_SALT, QuotaLimit, ServerMsg, decode, doc_id, doc_salt, encode,
};
use qn_sync_server::{Access, MemRepo, Options, Quotas, Repo, app_with};
use tokio_tungstenite::tungstenite::Message;

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(20);

/// Starts a sync server with `quotas` on `addr` (port 0: a free one) and
/// gives back its address and the task serving it, so the test can stop
/// it and start another on the same address.
async fn serve_at(
    repo: MemRepo,
    addr: SocketAddr,
    quotas: Quotas,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    // The address was just in use by the first server.
    socket.set_reuseaddr(true).unwrap();
    socket.bind(addr).unwrap();
    let listener = socket.listen(64).unwrap();
    let addr = listener.local_addr().unwrap();
    let options = Options {
        quotas,
        ..Default::default()
    };
    let router =
        app_with(repo, "indice-cheio", options).into_make_service_with_connect_info::<SocketAddr>();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (addr, task)
}

/// Ceilings no step of the first part comes near.
fn roomy() -> Quotas {
    Quotas {
        stored: u64::MAX / 4,
        items: u64::MAX / 4,
        daily: u64::MAX / 4,
        ..Quotas::default()
    }
}

/// The bytes the server keeps in the log of `doc`.
fn log_bytes(repo: &MemRepo, doc: DocId) -> u64 {
    repo.logged_updates()
        .into_iter()
        .filter(|(d, _)| *d == doc)
        .map(|(_, blob)| blob.len() as u64)
        .sum()
}

/// Text that does not compress (random letters), so the note takes real
/// space.
fn noise(len: usize) -> String {
    let mut out = String::with_capacity(len + 32);
    while out.len() < len {
        let chunk: [u8; 32] = qn_crypto::random_bytes().unwrap();
        out.extend(chunk.iter().map(|b| char::from(b'a' + b % 26)));
    }
    out.truncate(len);
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_index_still_lets_an_erased_note_go() {
    let repo = MemRepo::default();
    let (addr, first) = serve_at(repo.clone(), "127.0.0.1:0".parse().unwrap(), roomy()).await;
    let (mut desk, _) = Dev::create();
    desk.start(addr).await;

    // A note that takes space, and a long history in the index.
    let note = desk.with(|w| {
        let n = w.create_note(None, qn_core::NoteKind::Doc).unwrap().id;
        w.set_note_text(&n, &noise(40_000)).unwrap();
        for i in 0..40 {
            w.create_folder(&format!("pasta {i}"), None).unwrap();
        }
        n
    });
    desk.poke();
    desk.sent("the note").await;
    desk.until("the index is on the server", |d| {
        d.with(|w| w.store().unsynced_manifest(1).unwrap().is_empty())
    })
    .await;
    let account = desk.with(|w| w.account());
    let index = doc_id(&account, &MANIFEST_SALT);
    let note_doc = doc_id(&account, &doc_salt(&note));
    assert!(log_bytes(&repo, note_doc) > 40_000);
    let index_log = log_bytes(&repo, index);
    let (used, _) = repo.usage(account).await.unwrap();
    desk.stop().await;
    first.abort();
    let _ = first.await;

    // The same server comes back with ceilings the account is already
    // past, and an index room its log already fills.
    let (_, _second) = serve_at(
        repo.clone(),
        addr,
        Quotas {
            stored: used / 2,
            stored_grace: 0,
            items: u64::MAX / 4,
            items_grace: 0,
            daily: u64::MAX / 4,
            daily_grace: 0,
            manifest_grace: index_log,
            manifest_items_grace: u64::MAX / 4,
        },
    )
    .await;
    desk.start(addr).await;
    desk.with(|w| {
        w.trash_note(&note).unwrap();
        w.purge_note(&note).unwrap();
    });
    desk.poke();
    desk.until("the note's document is deleted on the server", |_| {
        log_bytes(&repo, note_doc) == 0
    })
    .await;
    desk.until("nothing of the index waits on the device", |d| {
        d.with(|w| w.store().unsynced_manifest(1).unwrap().is_empty())
    })
    .await;

    // The index was folded: its log is one base, smaller than before.
    let kept = repo
        .logged_updates()
        .into_iter()
        .filter(|(d, _)| *d == index)
        .count();
    assert_eq!(kept, 1, "one base in place of the index's log");
    assert!(log_bytes(&repo, index) < index_log);
    let (now, _) = repo.usage(account).await.unwrap();
    assert!(now + 40_000 < used, "the space came free: {now} of {used}");
    desk.stop().await;
}

/// A door in front of the server at `server` that turns down every change
/// to the account index `index` while `refuse` is set, as a server with
/// no room for it would ([`QuotaLimit::Storage`]), and passes everything
/// else through. Gives back the address devices connect to.
async fn index_refusing_door(
    server: SocketAddr,
    index: DocId,
    refuse: Arc<AtomicBool>,
) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let refuse = refuse.clone();
            tokio::spawn(async move {
                let Ok(device) = tokio_tungstenite::accept_async(tcp).await else {
                    return;
                };
                let Ok((upstream, _)) = tokio_tungstenite::connect_async(url(server)).await else {
                    return;
                };
                let (mut to_device, mut from_device) = device.split();
                let (mut to_server, mut from_server) = upstream.split();
                let (refusals, mut refused) = tokio::sync::mpsc::unbounded_channel::<Message>();
                // The server's answers and the door's refusals, to the device.
                tokio::spawn(async move {
                    loop {
                        let m = tokio::select! {
                            m = from_server.next() => match m {
                                Some(Ok(m)) => m,
                                _ => break,
                            },
                            Some(m) = refused.recv() => m,
                        };
                        if to_device.send(m).await.is_err() {
                            break;
                        }
                    }
                });
                while let Some(Ok(m)) = from_device.next().await {
                    if let Message::Binary(frame) = &m
                        && refuse.load(Ordering::SeqCst)
                        && let Ok(msg) = decode::<ClientMsg>(frame)
                        && let Some(update) = index_change(&msg, index)
                    {
                        let no = ServerMsg::OverQuota {
                            doc: index,
                            update,
                            limit: QuotaLimit::Storage,
                        };
                        let _ = refusals.send(Message::Binary(encode(&no).unwrap().into()));
                        continue;
                    }
                    if to_server.send(m).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    addr
}

/// The update id of `msg` when it is a change to the index `index` (an
/// edit or a fold).
fn index_change(msg: &ClientMsg, index: DocId) -> Option<qn_sync_proto::UpdateId> {
    match msg {
        ClientMsg::Push { doc, update, .. } | ClientMsg::Compact { doc, update, .. }
            if *doc == index =>
        {
            Some(*update)
        }
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_note_deleted_by_a_device_that_drops_off_still_leaves_the_other() {
    let repo = MemRepo::default();
    let (server, _task) = serve_at(repo.clone(), "127.0.0.1:0".parse().unwrap(), roomy()).await;
    let (mut desk, phrase) = Dev::create();
    let account = desk.with(|w| w.account());
    let index = doc_id(&account, &MANIFEST_SALT);
    let refuse = Arc::new(AtomicBool::new(false));
    let door = index_refusing_door(server, index, refuse.clone()).await;
    desk.start(door).await;
    let mut laptop = Dev::link(door, &phrase).await;
    laptop.start(door).await;

    // A note both devices have.
    let note = desk.with(|w| {
        let n = w.create_note(None, qn_core::NoteKind::Doc).unwrap().id;
        w.set_note_text(&n, "rascunho que vai sumir").unwrap();
        n
    });
    desk.poke();
    laptop
        .reads("the note on the laptop", &note, "rascunho que vai sumir")
        .await;
    laptop.stop().await;

    // The index has no room at all: neither the change that drops the note
    // nor the fold for room goes, so the deletion goes first.
    refuse.store(true, Ordering::SeqCst);
    desk.with(|w| {
        w.trash_note(&note).unwrap();
        w.purge_note(&note).unwrap();
    });
    desk.poke();
    let note_doc = doc_id(&account, &doc_salt(&note));
    desk.until("the note's document is deleted on the server", |_| {
        log_bytes(&repo, note_doc) == 0
    })
    .await;
    assert_eq!(repo.access(note_doc, account).await.unwrap(), Access::NoDoc);
    // The desk drops off right then, its index change still queued.
    desk.stop().await;
    assert!(
        !desk.with(|w| w.store().unsynced_manifest(1).unwrap().is_empty()),
        "the index change that drops the note never reached the server"
    );

    // The laptop comes back and drops the note on the receipt alone, then
    // sends the index change itself once there is room.
    refuse.store(false, Ordering::SeqCst);
    laptop.start(door).await;
    laptop
        .until("the note leaves the laptop", |d| d.body(&note).is_none())
        .await;
    laptop.poke();
    laptop
        .until("the laptop's index change reaches the server", |d| {
            d.with(|w| w.store().unsynced_manifest(1).unwrap().is_empty())
        })
        .await;
    assert_eq!(
        repo.access(note_doc, account).await.unwrap(),
        Access::NoDoc,
        "the laptop made the deleted note's document again"
    );
    laptop.stop().await;
}
