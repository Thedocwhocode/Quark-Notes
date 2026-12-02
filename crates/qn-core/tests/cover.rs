//! Covers: the app's templates and the account's, the choice kept in the
//! note, and the note's data handed to the engine as files, never as text
//! of the template.

use qn_core::*;

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";

fn fresh() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    (dir, ws)
}

fn note(ws: &mut Workspace, folder: Option<&str>, text: &str) -> String {
    let n = ws.create_note(folder, NoteKind::Doc).unwrap();
    ws.set_note_text(&n.id, text).unwrap();
    n.id
}

const BIB: &str = r#"@article{silva2024,
  title = {Metformina e .box {mortalidade} cardiovascular},
  author = {Silva, Ana and Costa, Bruno},
  journal = {Revista de Cardiologia},
  year = {2024},
  doi = {10.1000/xyz}
}"#;

fn article(ws: &mut Workspace, folder: Option<&str>) -> String {
    let mut report = ws.import_references(folder, BIB).unwrap();
    assert_eq!(report.added.len(), 1);
    report.added.remove(0).id
}

fn ctx() -> CoverContext {
    CoverContext {
        study: [("intervention".to_string(), "Intervenção".to_string())].into(),
        colors: [("blue".to_string(), "#1565c0".to_string())].into(),
        tz_offset_min: 0,
    }
}

#[test]
fn an_article_has_the_scientific_cover_and_a_plain_note_none_until_chosen() {
    let (_d, mut ws) = fresh();
    let plain = note(&mut ws, None, "# Ideias\n\nUma lista de coisas");
    let art = article(&mut ws, None);

    let c = ws.note_cover(&art).unwrap();
    assert_eq!(c.choice, CoverChoice::Default);
    assert_eq!(c.template.as_deref(), Some(DEFAULT_SCIENTIFIC));
    let c = ws.note_cover(&plain).unwrap();
    assert_eq!(c.template, None);
    assert_eq!(ws.cover_request(&plain, None, None, &ctx()).unwrap(), None);

    let c = ws
        .set_note_cover(&plain, &CoverChoice::Template("nota".into()))
        .unwrap();
    assert_eq!(c.template.as_deref(), Some("nota"));
    let req = ws
        .cover_request(&plain, None, None, &ctx())
        .unwrap()
        .unwrap();
    assert_eq!(req.template, "nota");
    assert_eq!(req.files["titulo"], "Ideias");

    // "No cover" holds even on an article; "default" takes the choice off.
    let c = ws.set_note_cover(&art, &CoverChoice::None).unwrap();
    assert_eq!((c.choice, c.template), (CoverChoice::None, None));
    let c = ws.set_note_cover(&art, &CoverChoice::Default).unwrap();
    assert_eq!(c.template.as_deref(), Some(DEFAULT_SCIENTIFIC));

    // A template that does not exist is refused, and a whiteboard has none.
    assert!(matches!(
        ws.set_note_cover(&plain, &CoverChoice::Template("nenhum".into())),
        Err(CoreError::NotFound(_))
    ));
    let board = ws.create_note(None, NoteKind::Canvas).unwrap();
    assert!(ws.note_cover(&board.id).is_err());
}

#[test]
fn the_note_s_data_reaches_the_engine_as_files_with_every_field_present() {
    let (_d, mut ws) = fresh();
    let f = ws.create_folder("Cardiologia", None).unwrap();
    ws.set_folder_style(&f.id, None, Some("blue")).unwrap();
    let art = article(&mut ws, Some(&f.id));

    let req = ws.cover_request(&art, None, None, &ctx()).unwrap().unwrap();
    for k in COVER_FIELDS {
        assert!(req.files.contains_key(*k), "missing field {k}");
    }
    // The title is a file of the request, untouched: it never becomes part
    // of the template's text, so `.box` in it is never run.
    assert_eq!(
        req.files["titulo"],
        "Metformina e .box mortalidade cardiovascular"
    );
    assert!(!req.source.contains("Metformina"));
    assert_eq!(req.files["autores"], "Ana Silva; Bruno Costa");
    assert_eq!(req.files["revista"], "Revista de Cardiologia");
    assert_eq!(req.files["ano"], "2024");
    assert_eq!(req.files["doi"], "10.1000/xyz");
    assert_eq!(req.files["pasta"], "Cardiologia");
    assert_eq!(req.files["cor"], "#1565c0");
    assert_eq!(req.files["tinta"], "#ffffff");
    assert_eq!(req.files["tipo"], "");

    // A free color is used as it is; a palette name the window did not
    // send falls back to the default color.
    ws.set_folder_style(&f.id, None, Some("#ffd54f")).unwrap();
    let req = ws.cover_request(&art, None, None, &ctx()).unwrap().unwrap();
    assert_eq!(
        (req.files["cor"].as_str(), req.files["tinta"].as_str()),
        ("#ffd54f", "#1d1d1f")
    );
    ws.set_folder_style(&f.id, None, Some("teal")).unwrap();
    let req = ws.cover_request(&art, None, None, &ctx()).unwrap().unwrap();
    assert_eq!(req.files["cor"], "#3b5b8c");

    // The gallery asks for any template with the note's data.
    let req = ws
        .cover_request(&art, Some("nota-cor"), None, &ctx())
        .unwrap()
        .unwrap();
    assert_eq!(
        (req.template.as_str(), req.kind),
        ("nota-cor", CoverKind::Note)
    );
}

#[test]
fn a_long_title_reaches_the_cover_whole_or_cut_at_a_word() {
    let (_d, mut ws) = fresh();
    // 139 characters: the list keeps 120 and cuts "da" off after the "d",
    // the cover gets every word.
    let long = format!("# {}", "Efeito da qualidade de vida ".repeat(5).trim());
    let n = note(&mut ws, None, &format!("{long}\n\ntexto"));
    let req = ws
        .cover_request(&n, Some("nota-cor"), None, &ctx())
        .unwrap()
        .unwrap();
    assert_eq!(req.files["titulo"], long.trim_start_matches("# "));
    assert_eq!(ws.notes(None).unwrap()[0].title.chars().count(), 120);

    // Past the cover's limit (400 characters) it ends at the last whole
    // word, with "…".
    let huge = "palavra ".repeat(80);
    let n = note(&mut ws, None, &huge);
    let req = ws
        .cover_request(&n, Some("nota-cor"), None, &ctx())
        .unwrap()
        .unwrap();
    let t = &req.files["titulo"];
    assert!(t.chars().count() <= 400, "{}", t.chars().count());
    assert!(t.ends_with("palavra…"), "{t}");
}

#[test]
fn a_template_written_here_is_kept_changed_and_deleted_and_notes_fall_back() {
    let (_d, mut ws) = fresh();
    let plain = note(&mut ws, None, "# Diário\n\nHoje");
    let art = article(&mut ws, None);
    let builtin = ws.cover_templates().unwrap().len();

    let t = ws
        .save_cover_template(
            None,
            "  Meu   pôster ",
            CoverKind::Scientific,
            "# .read {titulo}",
        )
        .unwrap();
    assert_eq!(t.name, "Meu pôster");
    assert!(!t.builtin);
    assert_eq!(ws.cover_templates().unwrap().len(), builtin + 1);

    ws.set_note_cover(&art, &CoverChoice::Template(t.id.clone()))
        .unwrap();
    ws.set_note_cover(&plain, &CoverChoice::Template(t.id.clone()))
        .unwrap();
    let req = ws.cover_request(&art, None, None, &ctx()).unwrap().unwrap();
    assert_eq!(req.source, "# .read {titulo}");

    let t2 = ws
        .save_cover_template(Some(&t.id), "Pôster", CoverKind::Note, "## .read {titulo}")
        .unwrap();
    assert_eq!(t2.id, t.id);
    let req = ws.cover_request(&art, None, None, &ctx()).unwrap().unwrap();
    assert_eq!(
        (req.source.as_str(), req.kind),
        ("## .read {titulo}", CoverKind::Note)
    );

    // Once it is deleted, the article takes the default again and the
    // plain note has no cover; the choice stays, should it come back.
    ws.delete_cover_template(&t.id).unwrap();
    assert_eq!(
        ws.note_cover(&art).unwrap().template.as_deref(),
        Some(DEFAULT_SCIENTIFIC)
    );
    let c = ws.note_cover(&plain).unwrap();
    assert_eq!(
        (c.choice, c.template),
        (CoverChoice::Template(t.id.clone()), None)
    );
    assert!(matches!(
        ws.delete_cover_template(&t.id),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn templates_are_checked_and_the_app_s_own_cannot_be_changed() {
    let (_d, mut ws) = fresh();
    for (name, source) in [
        ("", "# x"),
        ("   ", "# x"),
        (&"n".repeat(MAX_COVER_NAME + 1) as &str, "# x"),
        ("Nome", "   "),
        ("Nome", &"x".repeat(MAX_COVER_SOURCE + 1) as &str),
    ] {
        assert!(
            matches!(
                ws.save_cover_template(None, name, CoverKind::Note, source),
                Err(CoreError::Invalid(_))
            ),
            "accepted {name:?}"
        );
    }
    assert!(matches!(
        ws.save_cover_template(Some(DEFAULT_SCIENTIFIC), "x", CoverKind::Note, "# x"),
        Err(CoreError::Invalid(_))
    ));
    assert!(matches!(
        ws.save_cover_template(Some("u-nada"), "x", CoverKind::Note, "# x"),
        Err(CoreError::NotFound(_))
    ));
    assert!(ws.delete_cover_template(DEFAULT_SCIENTIFIC).is_err());

    for i in 0..MAX_COVER_TEMPLATES {
        ws.save_cover_template(None, &format!("m{i}"), CoverKind::Note, "# x")
            .unwrap();
    }
    assert!(matches!(
        ws.save_cover_template(None, "um a mais", CoverKind::Note, "# x"),
        Err(CoreError::Invalid(_))
    ));

    // A template being written is never kept, and is checked for size too.
    let n = note(&mut ws, None, "# t");
    let req = ws
        .cover_request(
            &n,
            None,
            Some(("# .read {titulo}", CoverKind::Note)),
            &ctx(),
        )
        .unwrap()
        .unwrap();
    assert_eq!(req.template, "");
    assert!(
        ws.cover_request(
            &n,
            None,
            Some((&"x".repeat(MAX_COVER_SOURCE + 1), CoverKind::Note)),
            &ctx()
        )
        .is_err()
    );
}

#[test]
fn templates_and_choices_survive_closing_and_opening_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let n = note(&mut ws, None, "# Diário");
    let t = ws
        .save_cover_template(None, "Pôster", CoverKind::Note, "# .read {titulo}")
        .unwrap();
    ws.set_note_cover(&n, &CoverChoice::Template(t.id.clone()))
        .unwrap();
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.cover_templates().unwrap().iter().any(|x| x.id == t.id));
    assert_eq!(
        ws.note_cover(&n).unwrap().template.as_deref(),
        Some(t.id.as_str())
    );
}
