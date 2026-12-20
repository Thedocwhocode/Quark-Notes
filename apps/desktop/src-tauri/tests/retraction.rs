//! Alerts for retracted articles: the database is downloaded only when
//! asked, kept outside the vault, used by "Conferir referências" and by a
//! reference's card, and forgotten on request. The file comes from a
//! server on this computer, never from the real one.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Instant;

use common::{WAIT, backend};
use quark_notes_desktop::backend::Backend;

/// A database of `n` invented retractions; the first one is about the
/// DOI the library below holds.
fn csv(n: usize) -> String {
    let mut s = String::from(
        "Record ID,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n\
1,3/4/2023 0:00,10.5555/aviso,10.5555/abc,,Retraction,+Fake Peer Review;\n",
    );
    s.extend(
        (2..=n).map(|i| format!("{i},1/2/2024 0:00,,10.5555/rw.{i},,Retraction,+Plagiarism;\n")),
    );
    s
}

/// A server on this computer that answers each of `bodies` once, in turn,
/// with the file; gives back its address.
fn serve(bodies: Vec<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/retraction_watch.csv",
        listener.local_addr().unwrap()
    );
    std::thread::spawn(move || {
        for body in bodies {
            let Ok((mut c, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(c.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                line.clear();
            }
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

/// A server that takes the connection and never answers, so a download
/// stays under way until it is cancelled. Keep the handle alive meanwhile.
fn silent_source() -> (
    String,
    std::thread::JoinHandle<std::io::Result<std::net::TcpStream>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/f.csv", listener.local_addr().unwrap());
    let hold = std::thread::spawn(move || listener.accept().map(|(c, _)| c));
    (url, hold)
}

/// Waits for the download under way to end, and says how it went.
fn wait_done(b: &Backend) -> quark_notes_desktop::retraction::RetractionStatus {
    let start = Instant::now();
    loop {
        let status = b.retraction_status();
        if status.downloading.is_none() {
            return status;
        }
        assert!(start.elapsed() < WAIT, "the download never ended");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn the_database_is_kept_used_and_forgotten() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.import_references(
        None,
        "@article{silva2021, title={Sono e exercício}, author={Silva, Ana}, journal={Revista}, \
         year={2021}, volume={1}, pages={1--2}, doi={10.5555/ABC}}",
    )
    .unwrap();
    let text = "Como mostrou .cite {silva2021}.";

    // Before the person's yes: no database, nothing flagged, no request.
    let status = b.retraction_status();
    assert!(status.base.is_none() && status.downloading.is_none());
    let check = b.check_citations(text, None, false).unwrap();
    assert!(check.retracted.is_empty());
    assert_eq!(check.retraction_base, None);

    b.use_retraction_source(&serve(vec![csv(5), "não é o arquivo".into()]), 3);
    for bad in ["11/12/2026", "2026-02-30"] {
        assert_eq!(
            b.retraction_download(bad).unwrap_err().code,
            "invalid_input"
        );
    }
    let before = b.retraction_status().revision;
    b.retraction_download("2026-12-11").unwrap();
    let status = wait_done(&b);
    assert!(status.error.is_none(), "{:?}", status.error);
    // The window learns the index changed, even if the day were the same.
    assert!(status.revision > before);
    let revision = status.revision;
    let base = status.base.unwrap();
    assert_eq!((base.fetched.as_str(), base.notices), ("2026-12-11", 5));

    // Kept outside the vault, in the models folder.
    let saved = tmp.path().join("modelos/retratacoes/retraction-watch.json");
    assert!(saved.is_file());
    assert!(!tmp.path().join("vault/retratacoes").exists());

    let check = b.check_citations(text, None, false).unwrap();
    assert_eq!(check.retraction_base.as_deref(), Some("2026-12-11"));
    // The check says which revision it used, so the screen can tell it apart
    // from a newer database of the same day.
    assert_eq!(check.retraction_revision, Some(revision));
    assert_eq!(check.retracted.len(), 1);
    assert_eq!(
        check.retracted[0].notices[0].date.as_deref(),
        Some("2023-03-04")
    );
    let note = check.retracted[0].reference.note.clone();
    let notices = b.retraction_notices(&note).unwrap();
    assert_eq!(notices[0].reasons, ["Fake Peer Review"]);

    // A second download that brings something else keeps the good index.
    b.retraction_download("2026-12-12").unwrap();
    let status = wait_done(&b);
    assert_eq!(status.error.unwrap().code, "retraction_unreadable");
    assert_eq!(status.base.unwrap().fetched, "2026-12-11");
    assert_eq!(status.revision, revision);

    // A new window (a new backend) reads the index saved on disk.
    let again = common::new_backend(&tmp.path().join("vault"));
    again.set_models_dir(tmp.path().join("modelos"));
    again.unlock(common::PW).unwrap();
    assert_eq!(again.retraction_status().base.unwrap().notices, 5);

    again.retraction_forget().unwrap();
    assert!(!saved.exists());
    // The first window sees the delete too, without a restart.
    let status = b.retraction_status();
    assert!(status.base.is_none() && status.revision > revision);
    assert!(
        b.check_citations(text, None, false)
            .unwrap()
            .retracted
            .is_empty()
    );
    assert!(again.retraction_status().base.is_none());
    assert!(again.retraction_notices(&note).unwrap().is_empty());
    assert!(
        again
            .check_citations(text, None, false)
            .unwrap()
            .retracted
            .is_empty()
    );
}

#[test]
fn two_windows_downloading_at_once_never_share_a_temporary_file() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let other = common::new_backend(&tmp.path().join("vault"));
    other.set_models_dir(tmp.path().join("modelos"));
    other.unlock(common::PW).unwrap();
    // Both windows count downloads from 1. A file already at the first
    // temporary name stands for the other window's download still being
    // written: it must be left alone, not written over or renamed.
    let dir = tmp.path().join("modelos/retratacoes");
    std::fs::create_dir_all(&dir).unwrap();
    let theirs = dir.join(format!(
        "retraction-watch.json.{}.1.0.tmp",
        std::process::id()
    ));
    std::fs::write(&theirs, "meio arquivo da outra janela").unwrap();

    b.use_retraction_source(&serve(vec![csv(5)]), 3);
    other.use_retraction_source(&serve(vec![csv(6)]), 3);
    b.retraction_download("2026-12-11").unwrap();
    other.retraction_download("2026-12-11").unwrap();
    for w in [&b, &other] {
        let status = wait_done(w);
        assert!(status.error.is_none(), "{:?}", status.error);
    }
    assert_eq!(
        std::fs::read_to_string(&theirs).unwrap(),
        "meio arquivo da outra janela"
    );
    // Whichever rename came last is the database on disk, and both windows
    // read that one, not the index each one wrote.
    let on_disk = qn_cite::Retractions::from_json(
        &std::fs::read_to_string(dir.join("retraction-watch.json")).unwrap(),
    )
    .unwrap()
    .len();
    for w in [&b, &other] {
        assert_eq!(w.retraction_status().base.unwrap().notices, on_disk);
    }
    // Only the planted file is left among the temporary ones.
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_broken_saved_index_is_reported_and_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let dir = tmp.path().join("modelos/retratacoes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("retraction-watch.json"), "{ quebrado").unwrap();

    let status = b.retraction_status();
    assert!(status.base.is_none());
    assert_eq!(status.error.unwrap().code, "retraction_saved_unreadable");

    // A replacement that is cancelled leaves the broken file reported.
    let (url, _hold) = silent_source();
    b.use_retraction_source(&url, 3);
    b.retraction_download("2026-12-11").unwrap();
    b.retraction_cancel();
    assert_eq!(
        b.retraction_status().error.unwrap().code,
        "retraction_saved_unreadable"
    );

    b.use_retraction_source(&serve(vec![csv(4)]), 3);
    b.retraction_download("2026-12-11").unwrap();
    let status = wait_done(&b);
    assert!(status.error.is_none());
    assert_eq!(status.base.unwrap().notices, 4);
    // No temporary file is left beside the index.
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left, ["retraction-watch.json"]);
}

#[test]
fn one_download_at_a_time_and_cancel_or_forget_stop_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (url, _hold) = silent_source();

    b.use_retraction_source(&url, 3);
    b.retraction_download("2026-12-11").unwrap();
    assert_eq!(
        b.retraction_download("2026-12-11").unwrap_err().code,
        "retraction_already_downloading"
    );
    b.retraction_cancel();
    let status = b.retraction_status();
    assert!(status.downloading.is_none() && status.error.is_none());
    // Forget also stops one under way.
    b.retraction_download("2026-12-11").unwrap();
    b.retraction_forget().unwrap();
    let status = b.retraction_status();
    assert!(status.base.is_none() && status.downloading.is_none());
}

/// A guarded article's retraction stays in the vault while the drawer is
/// closed (phase 20, 8b2b): its card's notices are refused, and the check
/// counts the citation as known without listing the retraction; open,
/// both show it as before.
#[test]
fn a_guarded_article_s_retraction_shows_only_while_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let note = b
        .import_references(
            None,
            "@article{silva2021, title={Sono e exercício}, author={Silva, Ana}, \
             journal={Revista}, year={2021}, doi={10.5555/ABC}}",
        )
        .unwrap()
        .added[0]
        .id
        .clone();
    b.note_sensitive_set(&note, true).unwrap();
    b.use_retraction_source(&serve(vec![csv(5)]), 3);
    b.retraction_download("2026-12-11").unwrap();
    assert!(wait_done(&b).error.is_none());
    let text = "Como mostrou .cite {silva2021}.";

    assert_eq!(
        b.retraction_notices(&note).unwrap_err().code,
        "sensitive_locked"
    );
    let check = b.check_citations(text, None, false).unwrap();
    assert!(check.retracted.is_empty() && check.unknown.is_empty());
    assert_eq!(check.held, 1);

    b.sensitive_unlock(common::PW).unwrap();
    assert_eq!(b.retraction_notices(&note).unwrap().len(), 1);
    let check = b.check_citations(text, None, false).unwrap();
    assert_eq!((check.retracted.len(), check.held), (1, 0));
    // The window still shows the drawer closed: checked as closed.
    assert!(
        b.check_citations(text, None, true)
            .unwrap()
            .retracted
            .is_empty()
    );
}
