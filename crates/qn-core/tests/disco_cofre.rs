//! Everything the app writes to the vault folder, under attack: someone
//! with the folder in hand (a stolen laptop, a backup, a synced copy, a
//! crash left behind) finds no note text, no PDF text and no scratch file
//! in clear, while the vault is open and after it locks.

use std::fs;
use std::path::{Path, PathBuf};

use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use qn_core::*;

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";
const SEGREDO: &str = "Prontuario7731 sigilo absoluto do paciente";

/// A PDF whose page n prints `pages[n - 1]`, one line each.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for text in pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(*text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(page_id.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

fn every_file(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            every_file(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Where in the vault folder the secret shows, in UTF-8 or UTF-16.
fn found_in_clear(dir: &Path) -> Vec<String> {
    let utf8 = SEGREDO.as_bytes().to_vec();
    let utf16: Vec<u8> = SEGREDO.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut files = Vec::new();
    every_file(dir, &mut files);
    files
        .into_iter()
        .filter(|f| {
            let raw = fs::read(f).unwrap_or_default();
            [&utf8, &utf16]
                .iter()
                .any(|n| raw.windows(n.len()).any(|w| w == n.as_slice()))
        })
        .map(|f| f.display().to_string())
        .collect()
}

#[test]
fn nothing_the_app_writes_is_in_clear() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    for i in 0..50 {
        ws.edit_note(
            &n.id,
            &[TextEdit {
                from: 0,
                to: 0,
                insert: format!("{SEGREDO} {i}\n"),
            }],
        )
        .unwrap();
    }
    ws.set_note_text(&n.id, &format!("{SEGREDO}\n").repeat(200))
        .unwrap();
    match ws
        .attach_pdf(&n.id, "laudo.pdf", &pdf(&[SEGREDO, SEGREDO]))
        .unwrap()
    {
        PdfAdded::Kept { .. } => {}
        other => panic!("expected Kept, got {other:?}"),
    }
    assert!(!ws.search("Prontuario7731").unwrap().is_empty());
    let r = ws
        .rascunho()
        .gravar(format!("{SEGREDO}\n").repeat(10_000).as_bytes())
        .unwrap();
    assert!(
        ws.rascunho()
            .ler(&r)
            .unwrap()
            .starts_with(SEGREDO.as_bytes())
    );
    // While open: the database, its journal and the scratch disk.
    assert_eq!(found_in_clear(dir.path()), Vec::<String>::new());
    drop(ws);
    // After locking.
    assert_eq!(found_in_clear(dir.path()), Vec::<String>::new());
    assert!(
        fs::read_dir(dir.path().join("rascunho"))
            .unwrap()
            .next()
            .is_none(),
        "the scratch disk was not wiped when the vault locked"
    );
}

#[test]
fn a_crash_leaves_scratch_noise_that_the_next_unlock_wipes() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let r = ws.rascunho().gravar(SEGREDO.as_bytes()).unwrap();
    let left = dir.path().join("rascunho").join(r.nome());
    // A crash: nothing runs on the way out.
    std::mem::forget(ws);
    assert!(left.exists());
    assert_eq!(found_in_clear(dir.path()), Vec::<String>::new());
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(!left.exists(), "the leftover of the crash is still there");
    assert!(ws.rascunho().ler(&r).is_err());
}
