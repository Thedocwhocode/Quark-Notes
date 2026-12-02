//! Covers through the window's commands, drawn by the real engine: every
//! template of the app draws without a complaint, the note's data shows as
//! plain text however it looks, and a template being written reports its
//! mistakes where the editor counts them.

use std::sync::Arc;

use qn_core::{CoverChoice, CoverContext, CoverKind, KdfParams};
use qn_engine_client::EngineClient;
use quark_notes_desktop::backend::{Backend, engine_path};
use quark_notes_desktop::cover::MAX_COVERS_PER_CALL;

const PW: &str = "pão de queijo às três da tarde";

fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = Arc::new(Backend::new(
        dir.join("vault"),
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    b.create(PW).unwrap();
    b
}

// A title that looks like Quarkdown and HTML. On a cover it must read as
// written: no box drawn, no tag let through.
const BIB: &str = r#"@article{silva2024,
  title = {Metformina .box mortalidade <img src=x onerror=alert(1)> \# título},
  author = {Silva, Ana and Costa, Bruno},
  journal = {Revista de Cardiologia},
  year = {2024}
}"#;

fn ctx() -> CoverContext {
    CoverContext {
        study: Default::default(),
        colors: [("blue".to_string(), "#1565c0".to_string())].into(),
        tz_offset_min: -180,
    }
}

#[test]
fn every_template_of_the_app_draws_the_note_s_data_as_plain_text() {
    let d = tempfile::tempdir().unwrap();
    let b = backend(d.path());
    let folder = b.create_folder("Cardiologia", None).unwrap();
    b.set_folder_style(&folder.id, None, Some("blue")).unwrap();
    let report = b.import_references(Some(&folder.id), BIB).unwrap();
    let art = report.added[0].id.clone();

    let templates = b.cover_templates().unwrap();
    assert!(templates.len() >= 4);
    for t in templates.iter().filter(|t| t.builtin) {
        let c = b
            .cover_preview(&art, Some(&t.id), None, &ctx())
            .unwrap()
            .unwrap();
        assert!(c.diagnostics.is_empty(), "{}: {:?}", t.id, c.diagnostics);
        assert_eq!(c.template, t.id);
        assert!(
            c.html.contains("Metformina .box mortalidade"),
            "{}: {}",
            t.id,
            c.html
        );
        assert!(!c.html.contains("qd-box"), "{}: a box was drawn", t.id);
        assert!(!c.html.contains("<img"), "{}: a tag got through", t.id);
        assert!(c.html.contains("&lt;img"), "{}", t.id);
    }

    // The list's covers: the article has one, a plain note none, a
    // whiteboard none, and a note that does not exist is skipped.
    let plain = b.create_note(Some(&folder.id), "doc").unwrap();
    let board = b.create_note(None, "canvas").unwrap();
    let ids = vec![
        art.clone(),
        plain.id.clone(),
        board.id.clone(),
        "nada".into(),
    ];
    let list = b.covers(&ids, &ctx()).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].note_id, art);
    assert!(list[0].html.contains("#1565c0"));

    b.note_cover_set(&plain.id, &CoverChoice::Template("nota-cor".into()))
        .unwrap();
    let list = b.covers(&ids, &ctx()).unwrap();
    assert_eq!(list.len(), 2);

    let too_many = vec![art.clone(); MAX_COVERS_PER_CALL + 1];
    assert!(b.covers(&too_many, &ctx()).is_err());
}

#[test]
fn a_template_being_written_shows_its_mistakes_where_the_editor_counts() {
    let d = tempfile::tempdir().unwrap();
    let b = backend(d.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "# Diário de campo").unwrap();

    // "çã " takes 5 bytes but 3 UTF-16 units: the mistake after it starts
    // at 3 in the editor, not 5.
    let source = "çã .read {nada}";
    let c = b
        .cover_preview(&n.id, None, Some((source, CoverKind::Note)), &ctx())
        .unwrap()
        .unwrap();
    assert_eq!(c.template, "");
    assert_eq!(c.diagnostics.len(), 1, "{:?}", c.diagnostics);
    assert_eq!(c.diagnostics[0].start, 3);

    let ok = b
        .cover_preview(
            &n.id,
            None,
            Some(("# .read {titulo}", CoverKind::Note)),
            &ctx(),
        )
        .unwrap()
        .unwrap();
    assert!(ok.diagnostics.is_empty());
    assert!(ok.html.contains("Diário de campo"));

    let t = b
        .cover_save(
            None,
            "Diário",
            CoverKind::Note,
            "# .read {titulo}\n\n.read {data}",
        )
        .unwrap();
    b.note_cover_set(&n.id, &CoverChoice::Template(t.id.clone()))
        .unwrap();
    let mine = b.cover_preview(&n.id, None, None, &ctx()).unwrap().unwrap();
    assert_eq!(mine.template, t.id);
    b.cover_delete(&t.id).unwrap();
    assert!(
        b.cover_preview(&n.id, None, None, &ctx())
            .unwrap()
            .is_none()
    );
}
