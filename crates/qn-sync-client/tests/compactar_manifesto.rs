//! "Compactar o manifesto": phase 10, deliverable 7b of the maturity plan.
//!
//! The manifest (the account's index of notes, folders, files and people)
//! is a CRDT, and its history used to keep every value it ever held: the
//! name of a deleted folder, the wrapped key of an erased note, the
//! signatures of the people it was shared with (finding 4 of
//! `docs/MODELO-DE-AMEACAS.md`). Since v0.9.46 a removal scrubs that history
//! on the device, and the device folds the manifest's log on the server into
//! one clean base.
//!
//! One account with two devices syncs through a real server. The desktop
//! makes a folder with a name that must not survive, then deletes it. The
//! test then looks at three places:
//!
//! - the server: none of the manifest blobs from before the deletion is
//!   kept, under any document;
//! - the laptop, which saw the folder: its own history forgets the name;
//! - a device linked afterwards: what it downloads never held the name.

mod common;

use std::time::Duration;

use common::{Dev, serve};
use qn_core::Workspace;
use qn_sync_proto::{MANIFEST_SALT, doc_id};
use qn_sync_server::MemRepo;

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(15);

/// The folder name that has to go everywhere once the folder is deleted.
const SECRET: &str = "pasta-que-deve-sumir";

/// Every blob the server keeps in the manifest's log.
fn manifest_blobs(repo: &MemRepo, w: &Workspace) -> Vec<Vec<u8>> {
    let doc = doc_id(&w.account(), &MANIFEST_SALT);
    repo.logged_updates()
        .into_iter()
        .filter(|(d, _)| *d == doc)
        .map(|(_, blob)| blob)
        .collect()
}

/// Whether anything this device keeps of its manifest (the snapshot and
/// the updates after it, every change since the first) still holds `text`.
fn history_holds(w: &Workspace, text: &str) -> bool {
    let store = w.store();
    let doc = loro::LoroDoc::new();
    if let Some(s) = store.meta("manifest_snapshot").unwrap() {
        doc.import(&s).unwrap();
    }
    for u in store.manifest_updates().unwrap() {
        doc.import(&u.data).unwrap();
    }
    let history = doc
        .export_json_updates(&loro::VersionVector::default(), &doc.oplog_vv())
        .unwrap();
    format!("{history:?}").contains(text)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deleted_folder_leaves_no_name_behind() {
    let repo = MemRepo::default();
    let addr = serve(repo.clone(), "compactar").await;
    let (mut desk, phrase) = Dev::create();
    desk.start(addr).await;
    let mut laptop = Dev::link(addr, &phrase).await;
    laptop.start(addr).await;

    let folder = desk.with(|w| w.create_folder(SECRET, None).unwrap().id);
    desk.poke();
    laptop
        .until("the folder reaches the laptop", |d| {
            d.with(|w| w.folders().unwrap().iter().any(|f| f.id == folder))
        })
        .await;
    desk.sent("the folder").await;
    assert!(desk.with(|w| history_holds(w, SECRET)));
    assert!(laptop.with(|w| history_holds(w, SECRET)));
    let before = desk.with(|w| manifest_blobs(&repo, w));
    assert!(!before.is_empty());

    desk.with(|w| w.delete_folder(&folder).unwrap());
    // The scrub on the device is done before the call returns.
    assert!(!desk.with(|w| history_holds(w, SECRET)));
    desk.poke();
    desk.until("the server folds the manifest", |d| {
        d.with(|w| w.store().meta("manifest_fold").unwrap().is_none())
    })
    .await;

    let stored = repo.stored_bytes();
    for blob in &before {
        assert!(
            !stored.contains(blob),
            "the server still keeps a manifest blob from before the deletion"
        );
    }

    laptop
        .until("the laptop forgets the folder's name", |d| {
            d.with(|w| {
                !w.folders().unwrap().iter().any(|f| f.id == folder) && !history_holds(w, SECRET)
            })
        })
        .await;

    // A device linked now downloads the folded base, which never held it.
    let mut third = Dev::link(addr, &phrase).await;
    third.start(addr).await;
    third
        .until("the new device reads the manifest", |d| {
            d.with(|w| w.store().meta("manifest_snapshot").unwrap().is_some())
                || d.with(|w| !w.store().manifest_updates().unwrap().is_empty())
        })
        .await;
    assert!(!third.with(|w| history_holds(w, SECRET)));

    // A note made after the fold still reaches every device: the folded
    // log goes on as before.
    let note = desk.with(|w| w.create_note(None, qn_core::NoteKind::Doc).unwrap().id);
    desk.write(&note, "depois da limpeza");
    desk.poke();
    laptop
        .reads("the new note", &note, "depois da limpeza")
        .await;
    third
        .reads("the new note", &note, "depois da limpeza")
        .await;

    desk.stop().await;
    laptop.stop().await;
    third.stop().await;
}
