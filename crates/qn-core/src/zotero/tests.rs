//! The vault's side of the Zotero bridge, with invented items.

use qn_cite::{Date, Name, Reference};
use serde_json::{Value, json};

use super::*;
use crate::STUDY_KEY;
use crate::library::tests::ws;

/// An item as the reader hands it over: its record, marked with the
/// Zotero key and a fingerprint, here made from `edit`, the count of
/// changes the record had in Zotero.
fn item(key: &str, edit: u64, title: &str, doi: &str) -> Reference {
    let mut r = Reference {
        title: title.into(),
        doi: doi.into(),
        container: "Revista de Exemplo".into(),
        authors: vec![Name {
            family: "Prado".into(),
            given: "Lia".into(),
            ..Default::default()
        }],
        issued: Date::parse("2022"),
        ..Default::default()
    };
    r.extra.insert(ZOTERO_KEY.into(), json!(key));
    r.extra.insert(ZOTERO_SOURCE.into(), source(edit));
    r
}

/// The fingerprint of the record's `edit`-th version.
fn source(edit: u64) -> Value {
    json!(format!("fingerprint-{edit}"))
}

#[test]
fn a_first_import_makes_notes_marked_with_their_zotero_item() {
    let (_d, mut ws) = ws();
    let folder = ws.create_folder("Zotero", None).unwrap();
    let report = ws
        .import_from_zotero(
            Some(&folder.id),
            vec![
                item("AB23CD45", 7, "Sono no plantão", "10.5555/sono"),
                item("EF67GH89", 3, "Café e vigília", ""),
            ],
        )
        .unwrap();
    assert_eq!(report.added.len(), 2);
    assert_eq!(
        (report.updated.len(), report.unchanged, report.duplicates),
        (0, 0, 0)
    );
    let refs = ws.references(Some(&folder.id)).unwrap();
    assert_eq!(zotero_key(&refs[0].1), Some("AB23CD45"));
    assert_eq!(refs[0].1.extra.get(ZOTERO_SOURCE), Some(&source(7)));
    // Both got a citation key of their own.
    assert!(!refs[0].1.id.is_empty() && refs[0].1.id != refs[1].1.id);
}

#[test]
fn the_same_record_again_changes_nothing_not_even_what_the_app_filled() {
    let (_d, mut ws) = ws();
    let report = ws
        .import_from_zotero(None, vec![item("AB23CD45", 7, "Sono no plantão", "")])
        .unwrap();
    let id = report.added[0].id.clone();
    // The person found the DOI in the app.
    let found = Reference {
        doi: "10.5555/achado".into(),
        ..Default::default()
    };
    ws.fill_reference(&id, &found, None).unwrap();

    let again = ws
        .import_from_zotero(None, vec![item("AB23CD45", 7, "Sono no plantão", "")])
        .unwrap();
    assert_eq!(again.unchanged, 1);
    assert!(again.added.is_empty());
    assert_eq!(ws.reference(&id).unwrap().unwrap().doi, "10.5555/achado");
}

#[test]
fn a_changed_record_takes_zoteros_record_and_keeps_the_key_and_the_apps_fields() {
    let (_d, mut ws) = ws();
    let mut first = item("AB23CD45", 7, "Sono no plantao", "10.5555/sono");
    first.pages = "10-20".into();
    let report = ws.import_from_zotero(None, vec![first]).unwrap();
    let id = report.added[0].id.clone();
    let key = ws.reference(&id).unwrap().unwrap().id;
    // The app's own field, set in the app.
    ws.fill_reference(&id, &Reference::default(), Some("observational"))
        .unwrap();

    // In Zotero the title was fixed and the pages field emptied.
    let fixed = item("AB23CD45", 9, "Sono no plantão", "10.5555/sono");
    let again = ws.import_from_zotero(None, vec![fixed]).unwrap();
    assert_eq!(
        (again.updated.clone(), again.unchanged),
        (vec![id.clone()], 0)
    );

    let r = ws.reference(&id).unwrap().unwrap();
    assert_eq!(r.title, "Sono no plantão");
    assert_eq!(r.id, key, "every .cite still finds it");
    assert_eq!(r.extra.get(STUDY_KEY), Some(&json!("observational")));
    assert_eq!(r.pages, "10-20", "what Zotero left empty stays");
    assert_eq!(r.extra.get(ZOTERO_SOURCE), Some(&source(9)));
    // The text was still the one made from the record, so it follows.
    assert!(
        ws.read_note(&id)
            .unwrap()
            .body
            .starts_with("# Sono no plantão\n")
    );
}

#[test]
fn a_text_the_person_wrote_stays_when_the_record_is_updated() {
    let (_d, mut ws) = ws();
    let report = ws
        .import_from_zotero(None, vec![item("AB23CD45", 1, "Antigo", "")])
        .unwrap();
    let id = report.added[0].id.clone();
    ws.set_note_text(&id, "# Minhas notas\n\nO que achei do artigo.")
        .unwrap();
    ws.import_from_zotero(None, vec![item("AB23CD45", 2, "Novo", "")])
        .unwrap();
    assert_eq!(ws.reference(&id).unwrap().unwrap().title, "Novo");
    assert_eq!(
        ws.read_note(&id).unwrap().body,
        "# Minhas notas\n\nO que achei do artigo."
    );
}

#[test]
fn a_work_the_vault_has_from_a_file_or_in_the_trash_is_not_added_again() {
    let (_d, mut ws) = ws();
    ws.import_references(
        None,
        "@article{prado2022, author = {Prado, Lia}, title = {Do arquivo}, year = {2022}, doi = {10.5555/SONO}}\n",
    )
    .unwrap();
    let report = ws
        .import_from_zotero(None, vec![item("EF67GH89", 1, "Café e vigília", "")])
        .unwrap();
    ws.trash_note(&report.added[0].id).unwrap();

    let again = ws
        .import_from_zotero(
            None,
            vec![
                item("AB23CD45", 1, "Sono no plantão", "10.5555/sono"),
                item("EF67GH89", 2, "Café e vigília", ""),
            ],
        )
        .unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.duplicates, 2);
    assert_eq!(ws.references(None).unwrap().len(), 1);
}

#[test]
fn an_item_in_two_chosen_collections_makes_one_note() {
    let (_d, mut ws) = ws();
    let report = ws
        .import_from_zotero(
            None,
            vec![
                item("AB23CD45", 1, "Sono no plantão", ""),
                item("AB23CD45", 1, "Sono no plantão", ""),
            ],
        )
        .unwrap();
    assert_eq!(report.added.len(), 1);
    assert_eq!(report.duplicates, 0);
}

#[test]
fn a_record_without_a_zotero_key_is_ignored() {
    let (_d, mut ws) = ws();
    let mut loose = item("", 1, "Sem chave", "");
    loose.extra.remove(ZOTERO_KEY);
    let report = ws
        .import_from_zotero(None, vec![loose, item("", 1, "Chave vazia", "")])
        .unwrap();
    assert_eq!(report, ZoteroReport::default());
}

#[test]
fn too_many_items_are_refused_before_any_note() {
    let (_d, mut ws) = ws();
    let many: Vec<Reference> = (0..=MAX_IMPORT_REFS)
        .map(|i| item(&format!("K{i:07}"), 1, &format!("Obra {i}"), ""))
        .collect();
    assert!(ws.import_from_zotero(None, many).is_err());
    assert!(ws.references(None).unwrap().is_empty());
}

#[test]
fn an_export_leaves_the_zotero_marks_out() {
    let (_d, mut ws) = ws();
    ws.import_from_zotero(None, vec![item("AB23CD45", 4, "Sono no plantão", "")])
        .unwrap();
    let out = ws.export_references(None, "csl-json", false).unwrap().text;
    let v: Value = serde_json::from_str(&out).unwrap();
    let first = &v[0];
    assert!(first.get(ZOTERO_KEY).is_none(), "{out}");
    assert!(first.get(ZOTERO_SOURCE).is_none(), "{out}");
    assert_eq!(first["title"], json!("Sono no plantão"));
}

#[test]
fn the_merge_takes_zoteros_values_where_it_has_them() {
    let old = item("AB23CD45", 1, "Antigo", "");
    let new = merged(&old, item("AB23CD45", 2, "Novo", ""));
    assert_eq!(new.title, "Novo");
    assert_eq!(new.extra.get(ZOTERO_SOURCE), Some(&source(2)));
}

#[test]
fn a_work_thrown_away_from_a_file_import_does_not_come_back_from_zotero() {
    let (_d, mut ws) = ws();
    let report = ws
        .import_references(
            None,
            "@article{prado2022, author = {Prado, Lia}, title = {Sono}, year = {2022}, doi = {10.5555/SONO}}\n",
        )
        .unwrap();
    ws.trash_note(&report.added[0].id).unwrap();
    let again = ws
        .import_from_zotero(
            None,
            vec![item("AB23CD45", 1, "Sono no plantão", "10.5555/sono")],
        )
        .unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.duplicates, 1);
}

#[test]
fn new_items_are_checked_against_the_records_just_updated() {
    let (_d, mut ws) = ws();
    ws.import_from_zotero(None, vec![item("AB23CD45", 1, "Sono", "10.5555/antigo")])
        .unwrap();
    // In Zotero the DOI of the first item was fixed; a second item has the
    // new DOI (the same work) and a third the old one (no longer in the
    // vault).
    let again = ws
        .import_from_zotero(
            None,
            vec![
                item("AB23CD45", 2, "Sono", "10.5555/novo"),
                item("EF67GH89", 1, "Sono (cópia)", "10.5555/novo"),
                item("JK23LM45", 1, "Outra obra", "10.5555/antigo"),
            ],
        )
        .unwrap();
    assert_eq!(again.updated.len(), 1);
    assert_eq!(again.duplicates, 1);
    assert_eq!(again.added.len(), 1);
    let refs = ws.references(None).unwrap();
    assert!(refs.iter().any(|(_, r)| r.title == "Outra obra"));
    assert!(!refs.iter().any(|(_, r)| r.title == "Sono (cópia)"));
}

#[test]
fn the_merge_keeps_other_csl_fields_zotero_left_empty() {
    let mut old = item("AB23CD45", 1, "Obra", "");
    old.extra.insert("edition".into(), json!("2"));
    old.extra.insert("event-title".into(), json!("Congresso"));
    let mut new = item("AB23CD45", 2, "Obra", "");
    new.extra.insert("event-title".into(), json!(" "));
    let kept = merged(&old, new);
    assert_eq!(kept.extra.get("edition"), Some(&json!("2")));
    assert_eq!(kept.extra.get("event-title"), Some(&json!("Congresso")));
    // A value Zotero has wins.
    let mut newer = item("AB23CD45", 3, "Obra", "");
    newer.extra.insert("edition".into(), json!("3"));
    assert_eq!(merged(&old, newer).extra.get("edition"), Some(&json!("3")));
}

#[test]
fn the_collections_picked_are_kept_per_folder() {
    let (_dir, mut ws) = ws();
    let a = ws.create_folder("Tese", None).unwrap();
    assert!(ws.zotero_picked(Some(&a.id)).unwrap().is_empty());
    let keys = vec!["AB23CD45".to_owned(), "EF67GH89".to_owned()];
    ws.remember_zotero_picked(Some(&a.id), &keys).unwrap();
    assert_eq!(ws.zotero_picked(Some(&a.id)).unwrap(), keys);
    // Another folder, and the top level, keep their own.
    assert!(ws.zotero_picked(None).unwrap().is_empty());
    ws.remember_zotero_picked(Some(&a.id), &keys[1..]).unwrap();
    assert_eq!(ws.zotero_picked(Some(&a.id)).unwrap(), &keys[1..]);
}
