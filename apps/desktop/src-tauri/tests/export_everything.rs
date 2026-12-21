//! "Exportar tudo" (phase 20, deliverable 8d): every note in an open form
//! in a new folder, with its files, the references and a list of what went
//! where; the sensitive notes only when asked, with the drawer open and a
//! line each in the access diary.

mod common;

use std::path::{Path, PathBuf};

use common::{PW, backend, diary_of, pages_pdf, reference_note, text_note as note};
use quark_notes_desktop::backend::Backend;

/// The folders `dir` holds, by name.
fn folders(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// The export's list of what went where.
fn manifest(folder: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(folder.join("manifesto.json")).unwrap()).unwrap()
}

/// The ids the list names.
fn listed(m: &serde_json::Value) -> Vec<String> {
    m["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The diary as (action, target, detail), oldest first.
fn diary(b: &Backend) -> Vec<(String, String, String)> {
    diary_of(b, |l| (l.action, l.target, l.detail))
}

/// A folder of downloads beside the vault.
fn downloads(tmp: &Path) -> PathBuf {
    let dir = tmp.join("Downloads");
    std::fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn every_note_goes_out_whole_and_the_sensitive_ones_only_when_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let out = downloads(tmp.path());
    let folder = b.create_folder("Pesquisa", None).unwrap();
    let plain = b.create_note(Some(&folder.id), "doc").unwrap().id;
    b.set_note_text(&plain, "# Ideias\n\nprimeira linha")
        .unwrap();
    let table = b.create_note(None, "table").unwrap().id;
    let paper = reference_note(&b, "laudo.pdf", &pages_pdf(&[&["Laudo do exame"]]));
    let secret = note(&b, "# Prontuário\n\nSilva.", true);
    // A guarded reference: its record goes in the references file too, yet
    // it is still one line in the diary.
    let cited = b
        .import_references(None, "@misc{sigilo, title={Laudo sigiloso}}")
        .unwrap()
        .added[0]
        .id
        .clone();
    b.note_sensitive_set(&cited, true).unwrap();
    let trashed = note(&b, "# Rascunho\n\nvelho", false);
    b.trash_note(&trashed).unwrap();

    // Left out unless asked: listed as left out, nothing of it written.
    let done = b.export_everything(&out, false).unwrap();
    assert_eq!((done.left_out, done.unread, done.files), (2, 0, 1));
    let first = PathBuf::from(&done.path);
    assert_eq!(first, out.join("exportacao-quark-notes"));
    // Finished: the notice that it is not is gone.
    assert!(!first.join("exportacao-incompleta.txt").exists());
    let m = manifest(&first);
    let ids = listed(&m);
    for id in [&plain, &table, &paper, &trashed] {
        assert!(ids.contains(id), "{id} not in {ids:?}");
    }
    assert!(!ids.contains(&secret) && !ids.contains(&cited));
    assert_eq!(done.notes, ids.len());
    assert_eq!(m["leftOut"], 2);
    let entry = m["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == plain.as_str())
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(
        &std::fs::read(first.join(entry["json"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert_eq!(json["content"]["text"], "# Ideias\n\nprimeira linha");
    assert_eq!(json["folder"], serde_json::json!(["Pesquisa"]));
    let text = entry["text"].as_str().unwrap();
    assert!(text.starts_with("notas/Pesquisa/Ideias ["), "{text}");
    assert_eq!(
        std::fs::read_to_string(first.join(text)).unwrap(),
        "# Ideias\n\nprimeira linha"
    );
    let with_file = m["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == paper.as_str())
        .unwrap();
    let file = with_file["files"][0].as_str().unwrap();
    assert!(
        file.starts_with("anexos/") && file.ends_with(".pdf"),
        "{file}"
    );
    assert!(
        std::fs::read(first.join(file))
            .unwrap()
            .starts_with(b"%PDF")
    );
    assert!(first.join("referencias.json").is_file());
    let everything = walk(&first);
    assert!(
        everything
            .iter()
            .all(|t| !t.contains("Silva") && !t.contains("sigilo")),
        "a sensitive note's text left the vault"
    );
    assert!(diary(&b).is_empty());

    // Asked with the drawer closed: refused, and no folder left behind.
    assert_eq!(
        b.export_everything(&out, true).unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(folders(&out), ["exportacao-quark-notes"]);

    // Open, asked: in, with one line each in the diary, after the opening.
    b.sensitive_unlock(PW).unwrap();
    let done = b.export_everything(&out, true).unwrap();
    assert_eq!(done.left_out, 0);
    assert_eq!(
        PathBuf::from(&done.path),
        out.join("exportacao-quark-notes (2)")
    );
    let second = Path::new(&done.path);
    assert!(listed(&manifest(second)).contains(&secret));
    assert!(walk(second).iter().any(|t| t.contains("Silva")));
    let refs = std::fs::read_to_string(second.join("referencias.json")).unwrap();
    assert!(refs.contains("sigilo"));
    // One line each, though the reference also went in the references file.
    assert_eq!(
        diary(&b),
        [
            ("drawer".into(), String::new(), String::new()),
            ("export".into(), secret, "everything".into()),
            ("export".into(), cited, "everything".into()),
        ]
    );
}

/// The text of every file under `dir`.
fn walk(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned());
        }
    }
    out
}
