//! "Apagar no servidor": phase 10, deliverable 7 of the maturity plan.
//!
//! Erasing a note for good used to take it off every device and leave its
//! whole sealed log on the server: edits, key epochs and the pieces of its
//! files (finding 2 of `docs/MODELO-DE-AMEACAS.md`). Since protocol 5 the
//! device that erases it asks the server to delete the note's document and
//! each file's document, once the manifest that drops them is on the server.
//!
//! One account with two devices writes a note, attaches a PDF and shares the
//! note with someone else; everything syncs through a real server. The
//! laptop goes offline and keeps editing the note. The desktop then erases
//! it, and the test looks at what the server kept:
//!
//! - nothing of what the note and its file left there before (no blob of
//!   their logs, under any document);
//! - the person it was shared with keeps the copy they had, read-only, as
//!   after any removal;
//! - the laptop, back online with its offline edit, does not bring the note
//!   back: the server refuses to make the document again, and the note goes
//!   from the laptop when the manifest says so.
//!
//! The manifest's own history, which held the note's wrapped key, is
//! scrubbed since deliverable 7b; `compactar_manifesto.rs` tests that.

mod common;

use std::collections::HashSet;
use std::time::Duration;

use common::{Dev, pdf_with_content, serve};
use qn_core::NoteKind;
use qn_sync_proto::{DocId, asset_salt, doc_id, doc_salt};
use qn_sync_server::{Access, MemRepo, Repo};

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(15);

/// Every blob the server keeps in the logs of `docs`.
fn logged_in(repo: &MemRepo, docs: &HashSet<DocId>) -> Vec<Vec<u8>> {
    repo.logged_updates()
        .into_iter()
        .filter(|(d, _)| docs.contains(d))
        .map(|(_, blob)| blob)
        .collect()
}

/// Makes a document note with `text` and attaches a PDF whose page reads
/// `pdf_text`; gives back the note's id and the file's id.
fn note_with_file(w: &mut qn_core::Workspace, text: &str, pdf_text: &str) -> (String, String) {
    let n = w.create_note(None, NoteKind::Doc).unwrap().id;
    w.set_note_text(&n, text).unwrap();
    let pdf = pdf_with_content(pdf_text);
    let att = match w.attach_pdf(&n, "anexo.pdf", &pdf).unwrap() {
        qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
        other => panic!("expected Kept, got {other:?}"),
    };
    (n, att)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_erased_note_leaves_nothing_on_the_server() {
    let repo = MemRepo::default();
    let addr = serve(repo.clone(), "apagar").await;
    let (mut desk, mut laptop) = Dev::pair(addr).await;
    let (mut bia, _) = Dev::create();
    bia.start(addr).await;

    // A note with a file, shared with Bia.
    let (note, att) = desk.with(|w| {
        note_with_file(
            w,
            "# Diário\nsegredo que deve sumir",
            "anexo que deve sumir",
        )
    });
    desk.poke();
    desk.client().share(&note, &bia.code()).await.unwrap();
    bia.invited("the invite").await;
    let invite = bia.with(|w| w.incoming_shares().unwrap().remove(0));
    bia.with(|w| w.accept_share(invite.id).unwrap());
    bia.poke();
    bia.reads("the shared note", &note, "# Diário\nsegredo que deve sumir")
        .await;
    laptop
        .reads(
            "the note on the laptop",
            &note,
            "# Diário\nsegredo que deve sumir",
        )
        .await;

    let account = desk.with(|w| w.account());
    let note_doc = doc_id(&account, &doc_salt(&note));
    let file_doc = doc_id(&account, &asset_salt(&att));
    let docs: HashSet<DocId> = [note_doc, file_doc].into();
    desk.until("the note, its key epoch and the file on the server", |_| {
        let logged = repo.logged_updates();
        logged.iter().any(|(d, _)| *d == note_doc) && logged.iter().any(|(d, _)| *d == file_doc)
    })
    .await;
    desk.sent("the desktop's edits").await;

    // The laptop goes offline and keeps writing.
    laptop.stop().await;
    laptop.with(|w| w.set_note_text(&note, "# Diário\nescrito offline").unwrap());

    let before = logged_in(&repo, &docs);
    assert!(!before.is_empty());

    desk.with(|w| {
        w.trash_note(&note).unwrap();
        w.purge_note(&note).unwrap();
    });
    desk.poke();
    desk.until("the server confirms both deletions", |d| {
        d.with(|w| w.store().meta("pending_deletes").unwrap().is_none())
    })
    .await;

    let stored = repo.stored_bytes();
    for blob in &before {
        assert!(
            !stored.contains(blob),
            "the server still keeps a blob of the erased note or its file"
        );
    }
    assert!(logged_in(&repo, &docs).is_empty());

    // Bia keeps what she had, read-only.
    bia.until("bia's copy turns read-only", |d| {
        d.with(|w| matches!(w.store().shared_access(&note).unwrap(), Some((_, true))))
    })
    .await;
    assert!(bia.body(&note).is_some());

    // The laptop comes back with its offline edit: the note goes there too,
    // and nothing of it reaches the server again.
    laptop.start(addr).await;
    laptop
        .until("the note leaves the laptop", |d| d.body(&note).is_none())
        .await;
    laptop.poke();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        logged_in(&repo, &docs).is_empty(),
        "the laptop brought the erased note's edits back"
    );
    for d in &docs {
        assert_eq!(
            repo.access(*d, account).await.unwrap(),
            Access::NoDoc,
            "the laptop made the erased note's document again"
        );
    }
    assert!(
        !laptop.saw_event(|e| matches!(e, qn_sync_client::Event::Changes(c)
            if c.errors.iter().any(|m| m.contains("not found")))),
        "the laptop showed an error for a note deleted on purpose"
    );

    desk.stop().await;
    laptop.stop().await;
    bia.stop().await;
}

/// Phase 14, deliverable 1: removing one file (its note stays) deletes the
/// file's document on the server too, so its pieces stop using the
/// account's space; and the app can read how much space the account uses,
/// before and after.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_file_leaves_the_server_and_frees_its_space() {
    let repo = MemRepo::default();
    let addr = serve(repo.clone(), "anexo").await;
    let (mut desk, _) = Dev::create();
    desk.start(addr).await;
    let (note, att) = desk.with(|w| note_with_file(w, "# Com anexo", "anexo que sai do servidor"));
    desk.poke();
    let account = desk.with(|w| w.account());
    let file_doc = doc_id(&account, &asset_salt(&att));
    desk.until("the file's pieces on the server", |_| {
        repo.logged_updates().iter().any(|(d, _)| *d == file_doc)
    })
    .await;
    desk.sent("the desktop's edits").await;
    let used = |d: &Dev| {
        d.saw_event(|e| matches!(e, qn_sync_client::Event::Changes(c) if c.usage.is_some()))
    };
    desk.client().usage().await.unwrap();
    desk.until("the space used", used).await;
    let with_file = repo.usage(account).await.unwrap();
    assert!(with_file.0 > 0);

    desk.with(|w| w.remove_attachment(&att).unwrap());
    desk.poke();
    desk.until("the server confirms the file's deletion", |d| {
        d.with(|w| w.store().meta("pending_deletes").unwrap().is_none())
    })
    .await;
    assert!(
        !repo.logged_updates().iter().any(|(d, _)| *d == file_doc),
        "the server still keeps the removed file's pieces"
    );
    let after = repo.usage(account).await.unwrap();
    assert!(after.0 < with_file.0, "{after:?} >= {with_file:?}");
    // The note itself stays.
    assert_eq!(desk.body(&note).as_deref(), Some("# Com anexo"));
    desk.stop().await;
}
