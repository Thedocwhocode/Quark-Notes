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
            // A file that cannot be read is a failure, never "nothing in
            // clear": an empty file read fine stays fine.
            let raw = fs::read(f).unwrap_or_else(|e| panic!("could not read {}: {e}", f.display()));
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
        .unwrap()
        .gravar(format!("{SEGREDO}\n").repeat(10_000).as_bytes())
        .unwrap();
    assert!(
        ws.rascunho()
            .unwrap()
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

/// The exit status the crashing child leaves with.
const CRASHED: i32 = 86;
const CHILD: &str = "QN_COFRE_QUEDA";

/// The crashing side: opens the vault, writes a scratch file, says where,
/// and dies on the spot, with nothing run on the way out.
#[test]
#[ignore = "run by a_crash_leaves_scratch_noise_that_the_next_unlock_wipes"]
fn queda_filho() {
    let Ok(dir) = std::env::var(CHILD) else {
        return;
    };
    let ws = Workspace::unlock(Path::new(&dir), PW).unwrap();
    let disco = ws.rascunho().unwrap();
    let r = disco.gravar(SEGREDO.as_bytes()).unwrap();
    println!("DEIXOU {}", disco.dir().join(r.nome()).display());
    // Leaves without dropping anything, like a crash, but with an exit
    // status of its own and no core dump: a dump taken now would copy the
    // open session's memory to somewhere this test does not clean.
    std::process::exit(CRASHED);
}

#[test]
fn a_crash_leaves_scratch_noise_that_the_next_unlock_wipes() {
    let dir = tempfile::tempdir().unwrap();
    drop(Workspace::create(dir.path(), PW, FAST).unwrap());
    // A crash, in a process of its own: the key dies with it, the file
    // stays, and the session's lock goes with the process.
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "queda_filho", "--nocapture"])
        .env(CHILD, dir.path())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(CRASHED),
        "the child did not stop where it was meant to: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let left = PathBuf::from(
        stdout
            .lines()
            .find_map(|l| l.strip_prefix("DEIXOU "))
            .unwrap_or_else(|| panic!("the child said nothing: {stdout}")),
    );
    assert!(left.exists());
    assert_eq!(found_in_clear(dir.path()), Vec::<String>::new());
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(!left.exists(), "the leftover of the crash is still there");
    assert_eq!(ws.rascunho().unwrap().quantos().unwrap(), 0);
}

/// A scratch folder that cannot open must not lock anyone out of their
/// notes: the vault opens, and only the scratch disk says why it cannot
/// be used. Nothing falls back to clear files.
#[test]
fn a_scratch_folder_that_cannot_open_does_not_lock_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    ws.set_note_text(&n.id, "# ainda aqui").unwrap();
    drop(ws);
    // Where the scratch folder goes, a file nobody can turn into one.
    fs::remove_dir(dir.path().join("rascunho")).unwrap();
    fs::write(dir.path().join("rascunho"), b"nao sou uma pasta").unwrap();
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(ws.read_note(&n.id).unwrap().body, "# ainda aqui");
    assert!(matches!(
        ws.rascunho(),
        Err(CoreError::ScratchUnavailable(_))
    ));
    assert_eq!(
        fs::read(dir.path().join("rascunho")).unwrap(),
        b"nao sou uma pasta"
    );
    drop(ws);
    // Put right, the next unlock has it back.
    fs::remove_file(dir.path().join("rascunho")).unwrap();
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    let r = ws.rascunho().unwrap().gravar(b"de volta").unwrap();
    assert_eq!(
        ws.rascunho().unwrap().ler(&r).unwrap().as_slice(),
        b"de volta"
    );
}
