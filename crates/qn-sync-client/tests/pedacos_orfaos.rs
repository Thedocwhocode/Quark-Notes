//! "Pedaços órfãos": phase 14, deliverable 1 of the maturity plan.
//!
//! Since protocol 13 the server keeps the document of a file on its way
//! as provisional, and empties one nobody touched for a while: the pieces
//! of an upload whose device never came back would otherwise count
//! against the account for ever. A device settles each file once all its
//! pieces and the index listing it are on the server; a device that
//! received the file settles it too.
//!
//! One account with two devices syncs through a real server whose emptying
//! pass runs every 100 ms and empties what was untouched for a second. A
//! PDF attached on the first device reaches the second; both settle it;
//! after the emptying window has passed several times over, nothing of the
//! account is provisional on the server any more, and a third device
//! linked later still receives the file whole.
//!
//! What happens when the server does empty an upload (the pieces go
//! again, a late answer from before the emptying is not trusted) is tested
//! step by step in `qn-core` (`an_upload_is_settled_and_sent_again_after_an_emptying`,
//! `a_received_file_settles_and_fills_an_emptied_upload`) and on the
//! server (`an_emptying_is_told_and_the_upload_goes_again`).

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::{Dev, pdf_with_content};
use qn_core::NoteKind;
use qn_sync_server::{MemRepo, Options, Repo, app_with};

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(20);

/// A real sync server on a free local port, with `repo` behind it, whose
/// emptying pass runs every 100 ms and empties what was untouched for a
/// second.
async fn serve_reaping(repo: MemRepo) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let options = Options {
        orphan_after: Some(Duration::from_secs(1)),
        reap_every: Some(Duration::from_millis(100)),
        ..Options::default()
    };
    let router = app_with(repo, "pedacos-orfaos", options)
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

/// Whether this device owes no settle for any file.
fn nothing_to_settle(d: &Dev) -> bool {
    d.with(|w| w.store().settles_ready(100).unwrap().is_empty())
}

/// Whether this device keeps `att` whole, with these bytes.
fn has_file(d: &Dev, att: &str, bytes: &[u8]) -> bool {
    d.with(|w| {
        w.attachment_file(att)
            .map(|(_, b)| b == bytes)
            .unwrap_or(false)
    })
}

/// Puts an upload that nobody will settle into `repo`, under an account of
/// its own: one piece, then silence, so the emptying pass takes it.
async fn abandoned_upload(repo: &MemRepo) -> qn_sync_proto::DocId {
    let account = qn_sync_proto::Fixed([0x5e; 16]);
    let device = qn_sync_proto::Fixed([0x5e; 32]);
    let doc = qn_sync_proto::Fixed([0x5e; 16]);
    repo.register_device(account, [1; 64], device, [2; 64])
        .await
        .unwrap();
    repo.create_doc(doc, account, qn_sync_proto::SubIntent::Upload)
        .await
        .unwrap();
    repo.append(
        doc,
        device,
        qn_sync_proto::Fixed([0x5e; 16]),
        vec![0; 10],
        qn_sync_proto::ItemKind::Data,
        None,
    )
    .await
    .unwrap();
    doc
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_settled_upload_outlives_the_emptying_pass() {
    let repo = MemRepo::new();
    let addr = serve_reaping(repo.clone()).await;
    let (mut a, phrase) = Dev::create();
    a.start(addr).await;
    let mut b = Dev::link(addr, &phrase).await;
    b.start(addr).await;

    // Larger than a mebibyte: more than one piece.
    let pdf = pdf_with_content(&format!("% {}", "x".repeat(1024 * 1024 + 300)));
    let att = a.with(|w| {
        let n = w.create_note(None, NoteKind::Doc).unwrap().id;
        match w.attach_pdf(&n, "artigo.pdf", &pdf).unwrap() {
            qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        }
    });
    a.poke();
    b.until("the PDF on the second device", |d| has_file(d, &att, &pdf))
        .await;
    a.until("the first device settles its upload", |d| {
        nothing_to_settle(d) && d.with(|w| w.store().unsettled_reaped_seen(&att).unwrap().is_none())
    })
    .await;
    b.until("the second device settles what it received", |d| {
        nothing_to_settle(d) && d.with(|w| w.store().unsettled_reaped_seen(&att).unwrap().is_none())
    })
    .await;

    // A sentinel: an upload nobody settles, put straight into the
    // repository. Once the emptying pass has taken it, the pass has run
    // after both settles, so waiting for it replaces a fixed pause.
    let sentinel = abandoned_upload(&repo).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while repo.reaped_head(sentinel).await.unwrap() == 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the emptying pass never ran"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        repo.provisional_before(i64::MAX, 10)
            .await
            .unwrap()
            .is_empty(),
        "nothing of the account is still on its way"
    );
    let mut c = Dev::link(addr, &phrase).await;
    c.start(addr).await;
    c.until("the PDF whole on a device linked later", |d| {
        has_file(d, &att, &pdf)
    })
    .await;

    a.stop().await;
    b.stop().await;
    c.stop().await;
}
