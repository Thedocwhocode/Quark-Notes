//! Helpers shared by the workspace tests: a fresh vault, a note with a
//! text, and a PDF written with lopdf.
//!
//! Each test file is its own crate and takes only the part it needs, so
//! the rest goes unused there.
#![allow(dead_code, reason = "each test file uses a part of these helpers")]

use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use qn_core::*;

/// Fast key stretching, so a test makes vaults in milliseconds.
pub const FAST: KdfParams = KdfParams::insecure_fast();
/// The vault password of every test.
pub const PW: &str = "pão de queijo às três da tarde";

/// A new vault in a temporary folder, open. Keep the folder alive as long
/// as the vault.
pub fn fresh() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    (dir, ws)
}

/// A new document note at the top, typed in as `text` the way the editor
/// sends it (one insertion); returns its id.
pub fn note(ws: &mut Workspace, text: &str) -> String {
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    ws.edit_note(
        &n.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: text.into(),
        }],
    )
    .unwrap();
    n.id
}

/// A new document note in `folder` (the top when `None`) holding `text`,
/// set whole as a sync or an import would; returns its id.
pub fn note_in(ws: &mut Workspace, folder: Option<&str>, text: &str) -> String {
    let n = ws.create_note(folder, NoteKind::Doc).unwrap();
    ws.set_note_text(&n.id, text).unwrap();
    n.id
}

/// Where the first `what` of note `id`'s text stands, in UTF-16 offsets.
pub fn stretch(ws: &mut Workspace, id: &str, what: &str) -> (usize, usize) {
    let body = ws.read_note(id).unwrap().body;
    let start = body.find(what).unwrap();
    let from = body[..start].encode_utf16().count();
    (from, from + what.encode_utf16().count())
}

/// A PDF whose page n prints `pages[n - 1]`, one line each.
pub fn pdf(pages: &[&str]) -> Vec<u8> {
    let pages: Vec<TestPage> = pages.iter().map(|text| TestPage::Text(text)).collect();
    pdf_of(&pages)
}

/// A page of a test PDF: one line of text, or a picture of one colour
/// over the whole page (a figure, for the search by meaning).
pub enum TestPage<'a> {
    Text(&'a str),
    Picture([u8; 3]),
}

/// A PDF of A4 `pages`, written with lopdf.
pub fn pdf_of(pages: &[TestPage]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let helvetica =
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" };
    let font_id = doc.add_object(helvetica);
    let kids: Vec<Object> = pages
        .iter()
        .map(|page| {
            let mut page_dict = dictionary! {};
            let ops: Vec<(&str, Vec<Object>)> = match page {
                TestPage::Text(text) => vec![
                    ("BT", vec![]),
                    ("Tf", vec!["F1".into(), 12.into()]),
                    ("Td", vec![72.into(), 720.into()]),
                    ("Tj", vec![Object::string_literal(*text)]),
                    ("ET", vec![]),
                ],
                TestPage::Picture(rgb) => {
                    let image = dictionary! {
                        "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 2,
                        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
                    };
                    let image = doc.add_object(Stream::new(image, rgb.repeat(4)));
                    let xobjects = dictionary! { "Im1" => image };
                    page_dict.set("Resources", dictionary! { "XObject" => xobjects });
                    let full: Vec<Object> = [595, 0, 0, 842, 0, 0].map(Object::from).into();
                    vec![
                        ("q", vec![]),
                        ("cm", full),
                        ("Do", vec!["Im1".into()]),
                        ("Q", vec![]),
                    ]
                }
            };
            let operations: Vec<Operation> = ops
                .into_iter()
                .map(|(op, args)| Operation::new(op, args))
                .collect();
            let encoded = Content { operations }.encode().unwrap();
            let contents = doc.add_object(Stream::new(dictionary! {}, encoded));
            let media_box: Vec<Object> = vec![0.into(), 0.into(), 595.into(), 842.into()];
            page_dict.set("Type", "Page");
            page_dict.set("Parent", pages_id);
            page_dict.set("Contents", contents);
            page_dict.set("MediaBox", media_box);
            doc.add_object(page_dict).into()
        })
        .collect();
    let count = kids.len() as i64;
    let fonts = dictionary! { "Font" => dictionary! { "F1" => font_id } };
    let tree =
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => fonts };
    doc.objects.insert(pages_id, Object::Dictionary(tree));
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", root);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// Makes the vectors of every note waiting for model `e`, as the
/// indexer does, in one go.
pub fn index_notes(ws: &mut Workspace, e: &dyn qn_semantic::Embedder) {
    for job in ws.semantic_jobs(e.model_id(), 64).unwrap() {
        let v = e.embed_passages(&job.chunks).unwrap();
        ws.semantic_save(e.model_id(), &job, v).unwrap();
    }
}

/// The search bar with `e` reading images: the query's vector carries the
/// image model, so pictures and figures compete with the passages.
pub fn search(ws: &mut Workspace, e: &qn_semantic::HashEmbedder, q: &str) -> Vec<SearchHit> {
    search_as(ws, e, q, qn_core::Guarded::Searched)
}

/// Marks note `n` sensitive and checks that "vermelho" finds it, as `shows`
/// tells, only when the guarded notes are searched (phase 20, 8b2): left
/// out, or found by title, its pictures and figures are never looked at.
pub fn found_only_when_searched(
    ws: &mut Workspace,
    e: &qn_semantic::HashEmbedder,
    n: &str,
    shows: impl Fn(&SearchHit) -> bool,
) {
    use qn_core::Guarded;
    ws.set_note_sensitive(n, true).unwrap();
    let found = search_as(ws, e, "vermelho", Guarded::Searched);
    assert!(
        found.iter().any(|h| h.note.id == n && shows(h)),
        "{found:?}"
    );
    for scope in [Guarded::Left, Guarded::ByTitle] {
        let hits = search_as(ws, e, "vermelho", scope);
        assert!(hits.iter().all(|h| h.note.id != n), "{scope:?}: {hits:?}");
    }
}

/// [`search`], with the guarded notes treated as `guarded` says (phase 20,
/// 8b2).
pub fn search_as(
    ws: &mut Workspace,
    e: &qn_semantic::HashEmbedder,
    q: &str,
    guarded: qn_core::Guarded,
) -> Vec<SearchHit> {
    use qn_semantic::Embedder;
    let v = e.embed_query(q).unwrap();
    ws.search_hybrid(q, Some(QueryVector::of(e, &v)), guarded)
        .unwrap()
}

/// The same query's vector from `e`, but with no image model named: what
/// the search finds when pictures and figures are not read.
pub fn search_without_pictures(
    ws: &mut Workspace,
    e: &qn_semantic::HashEmbedder,
    q: &str,
) -> Vec<SearchHit> {
    use qn_semantic::Embedder;
    let v = e.embed_query(q).unwrap();
    let plain = qn_semantic::HashEmbedder::default();
    ws.search_hybrid(
        q,
        Some(QueryVector::of(&plain, &v)),
        qn_core::Guarded::Searched,
    )
    .unwrap()
}

/// Both `kept` and `gone` are found for "vermelho"; once `gone` goes to the
/// trash, only `kept` is.
pub fn trash_drops_the_note(
    ws: &mut Workspace,
    e: &qn_semantic::HashEmbedder,
    kept: &str,
    gone: &str,
) {
    assert_eq!(search(ws, e, "vermelho").len(), 2);
    ws.trash_note(gone).unwrap();
    let hits = search(ws, e, "vermelho");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].note.id, kept);
}
