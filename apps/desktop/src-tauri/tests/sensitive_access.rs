//! The access diary (phase 20, deliverable 8c): a line for each opening
//! of the sensitive notes with the password, each first opening of a
//! sensitive note since then, and each export, share, unmarking, trip to
//! the trash and deletion of one; nothing for an open note, nor for what
//! the closed drawer refused; the chain holds.

mod common;

use common::{
    PW, backend, marked_folder, pages_pdf, reference_note, secret_and_open, text_note as note,
};
use quark_notes_desktop::backend::Backend;

/// The diary as (action, title, detail), oldest first.
fn diary(b: &Backend) -> Vec<(String, String, String)> {
    let mut lines: Vec<_> = b
        .access_log(None, 100)
        .unwrap()
        .into_iter()
        .map(|l| (l.action, l.title, l.detail))
        .collect();
    lines.reverse();
    lines
}

/// `(action, title, detail)` as owned strings.
fn line(action: &str, title: &str, detail: &str) -> (String, String, String) {
    (action.into(), title.into(), detail.into())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_use_of_a_sensitive_note_writes_one_line() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (secret, open) = secret_and_open(&b);
    // Marking a note is no line; a refused opening is none either.
    assert_eq!(b.read_note(&secret).unwrap_err().code, "sensitive_locked");
    assert!(diary(&b).is_empty());

    b.sensitive_unlock(PW).unwrap();
    b.read_note(&secret).unwrap();
    // The editor reads it again (a sync, a save): still one opening.
    b.read_note(&secret).unwrap();
    b.read_note(&open).unwrap();
    assert_eq!(
        diary(&b),
        [line("drawer", "", ""), line("open", "Prontuário", "")]
    );
    // A new opening of the drawer counts the note again.
    b.sensitive_lock();
    b.sensitive_unlock(PW).unwrap();
    b.read_note(&secret).unwrap();
    assert_eq!(diary(&b).len(), 4);

    // Sharing with no sync sends nothing, so it is no line.
    assert_eq!(
        b.share_note(&secret, "codigo", "editor")
            .await
            .unwrap_err()
            .code,
        "sync_needed_to_share"
    );
    // Exported in a site, beside an open note that writes nothing; named
    // twice, it is still one page and one line.
    b.site_pages(
        &[secret.clone(), open.clone(), secret.clone()],
        "não publicada",
        "Sem título",
        true,
    )
    .unwrap();
    // Its mark taken off and put back: only the taking off is a line.
    b.note_sensitive_set(&secret, false).unwrap();
    b.note_sensitive_set(&secret, true).unwrap();
    // To the trash, then deleted for good, its title kept in the line.
    b.trash_note(&secret).unwrap();
    b.purge_note(&secret).unwrap();
    // An open note's trip to the trash is no line.
    b.trash_note(&open).unwrap();
    assert_eq!(
        diary(&b)[4..],
        [
            line("export", "Prontuário", "site"),
            line("unmark", "Prontuário", ""),
            line("trash", "Prontuário", ""),
            line("erase", "Prontuário", ""),
        ]
    );
    let check = b.access_log_check().unwrap();
    assert_eq!((check.lines, check.broken_at), (8, None));
    // Read a page at a time, newest first.
    let page = b.access_log(Some(8), 2).unwrap();
    assert_eq!(page.iter().map(|l| l.seq).collect::<Vec<_>>(), [7, 6]);
}

#[test]
fn a_sensitive_folder_unmarked_or_a_note_moved_out_of_it_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = marked_folder(&b);
    let inside = note(&b, "# Laudo\n\nnormal", false);
    b.move_note(&inside, Some(&folder)).unwrap();
    // Out of the marked folder, it would open: that needs the drawer.
    assert_eq!(
        b.move_note(&inside, None).unwrap_err().code,
        "sensitive_locked"
    );
    b.sensitive_unlock(PW).unwrap();
    b.move_note(&inside, None).unwrap();
    b.folder_sensitive_set(&folder, false).unwrap();
    assert_eq!(
        diary(&b),
        [
            line("drawer", "", ""),
            line("unmark", "Laudo", "move"),
            line("unmark", "Pacientes", "folder"),
        ]
    );
}

/// A sensitive note's PDF opened is its note opened, once per opening of
/// the drawer, its file named in the line.
#[test]
fn a_sensitive_notes_file_opened_is_written_as_its_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let paper = reference_note(&b, "laudo.pdf", &pages_pdf(&[&["Laudo do exame"]]));
    let file = b.attachments(&paper).unwrap()[0].id.clone();
    // The note's own title, read before any line is written.
    let title = b.read_note(&paper).unwrap().note.title;
    assert!(!title.is_empty());
    b.note_sensitive_set(&paper, true).unwrap();
    assert_eq!(
        b.pdf_highlights(&file).unwrap_err().code,
        "sensitive_locked"
    );
    b.sensitive_unlock(PW).unwrap();
    b.pdf_highlights(&file).unwrap();
    b.pdf_highlights(&file).unwrap();
    // A copy saved outside the vault is an export, each time.
    b.attachment_copy(&file, true).unwrap();
    b.attachment_copy(&file, true).unwrap();
    assert_eq!(
        diary(&b),
        [
            line("drawer", "", ""),
            line("open", &title, "file"),
            line("export", &title, "file"),
            line("export", &title, "file"),
        ]
    );
}

/// A sensitive screening's PRISMA diagram saved outside the vault is an
/// export, each time, even with the screening already opened.
#[test]
fn a_sensitive_screenings_prisma_saved_is_an_export_each_time() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = b.create_note(None, "screening").unwrap().id;
    let title = b.read_note(&id).unwrap().note.title;
    b.note_sensitive_set(&id, true).unwrap();
    let words = [
        "identification",
        "screening",
        "includedPhase",
        "identified",
        "databases",
        "removed",
        "duplicates",
        "screened",
        "excluded",
        "sought",
        "notRetrieved",
        "assessed",
        "reportsExcluded",
        "noReason",
        "included",
        "pending",
    ];
    let labels: qn_core::PrismaLabels = serde_json::from_value(serde_json::Value::Object(
        words
            .iter()
            .map(|w| ((*w).to_owned(), serde_json::Value::from(*w)))
            .collect(),
    ))
    .unwrap();
    let out = tmp.path().join("fora");
    std::fs::create_dir(&out).unwrap();
    assert_eq!(
        b.screening_save_prisma(&out, &id, &labels)
            .unwrap_err()
            .code,
        "sensitive_locked"
    );
    b.sensitive_unlock(PW).unwrap();
    b.read_note(&id).unwrap();
    b.screening_save_prisma(&out, &id, &labels).unwrap();
    b.screening_save_prisma(&out, &id, &labels).unwrap();
    assert_eq!(
        diary(&b),
        [
            line("drawer", "", ""),
            line("open", &title, ""),
            line("export", &title, "prisma"),
            line("export", &title, "prisma"),
        ]
    );
}
