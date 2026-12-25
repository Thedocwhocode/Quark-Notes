//! The screening of a systematic review (phase 16, deliverable 3): two
//! searches imported with their duplicates left out, each record decided by
//! title and abstract and then by full text, and the PRISMA 2020 counts
//! that always close, kept across a restart and drawn as a diagram; and
//! (3b) the blind screening, whose names, finished stages and settlements
//! are always this vault's own.

mod common;

use common::{PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn changes(v: Value) -> Vec<ScreeningOp> {
    serde_json::from_value(v).unwrap()
}

/// One invented RIS record.
fn ris(title: &str, author: &str, year: u32, doi: &str) -> String {
    let doi = if doi.is_empty() {
        String::new()
    } else {
        format!("DO  - {doi}\n")
    };
    format!("TY  - JOUR\nTI  - {title}\nAU  - {author}\nPY  - {year}\n{doi}ER  - \n\n")
}

/// The first search: four records, the last one twice in the file.
fn pubmed() -> String {
    [
        ris("Caminhada e glicemia", "Lima, Clara", 2023, "10.1000/a1"),
        ris("Sono e pressão", "Rocha, Davi", 2024, "10.1000/a2"),
        ris("Dieta e humor", "Souza, Eva", 2022, ""),
        ris("Yoga e dor lombar", "Melo, Ivo", 2021, "10.1000/a4"),
        ris("Yoga e dor lombar", "Melo, Ivo", 2021, "10.1000/a4"),
    ]
    .concat()
}

/// The second search: two records the first found, and two new ones.
fn scopus() -> String {
    [
        ris("Caminhada e glicemia", "Lima, Clara", 2023, "10.1000/A1"),
        ris("Dieta e humor", "Souza, Eva", 2022, ""),
        ris("Natação e asma", "Reis, Leo", 2020, "10.1000/a5"),
        ris("Leitura e memória", "Dias, Rui", 2019, "10.1000/a6"),
    ]
    .concat()
}

/// A screening "Revisão" with both searches and two reasons.
fn review(ws: &mut Workspace) -> String {
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    ws.screening_apply(
        &id,
        &changes(json!([
            {"op": "setTitle", "title": "Revisão"},
            {"op": "addReason", "id": "pop", "label": "População errada"},
            {"op": "addReason", "id": "des", "label": "Desenho errado", "after": "pop"},
        ])),
    )
    .unwrap();
    let first = ws
        .screening_import(&id, "PubMed", "2026-11-02", &pubmed())
        .unwrap();
    assert_eq!(
        (
            first.found,
            first.added,
            first.duplicates,
            first.new_articles
        ),
        (5, 4, 1, 4)
    );
    let second = ws.screening_import(&id, "Scopus", "", &scopus()).unwrap();
    assert_eq!(
        (
            second.found,
            second.added,
            second.duplicates,
            second.new_articles
        ),
        (4, 2, 2, 2)
    );
    id
}

/// The record of the article titled `title`.
fn record(v: &ScreeningView, title: &str) -> String {
    v.records
        .iter()
        .find(|r| r.article.title == title)
        .unwrap()
        .id
        .clone()
}

/// The example screening as it reads, and its record "Caminhada e glicemia".
fn walked(ws: &mut Workspace) -> (String, ScreeningView, String) {
    let id = review(ws);
    let v = ws.screening_read(&id).unwrap();
    let walk = record(&v, "Caminhada e glicemia");
    (id, v, walk)
}

/// The example screening with every record decided, as it reads then.
fn decided(ws: &mut Workspace) -> (String, ScreeningView) {
    let id = review(ws);
    decide_all(ws, &id);
    let v = ws.screening_read(&id).unwrap();
    (id, v)
}

/// Decides every record by title and abstract: two out and four
/// through.
fn decide_ta(ws: &mut Workspace, id: &str) {
    let v = ws.screening_read(id).unwrap();
    let ops: Vec<Value> = v
        .records
        .iter()
        .filter(|r| !r.duplicate)
        .map(|r| {
            let out = ["Natação e asma", "Leitura e memória"].contains(&r.article.title.as_str());
            let verdict = if out { "exclude" } else { "include" };
            json!({"op": "decide", "stage": "ta", "record": r.id, "verdict": verdict})
        })
        .collect();
    ws.screening_apply(id, &changes(Value::Array(ops))).unwrap();
}

/// Decides every record: by title and abstract, two out (one with a
/// reason) and four through; by full text, one not retrieved, two out
/// (one for its design, one for its population) and one in.
fn decide_all(ws: &mut Workspace, id: &str) {
    let v = ws.screening_read(id).unwrap();
    let r = |t| record(&v, t);
    let (walk, sleep, diet, yoga) = (
        r("Caminhada e glicemia"),
        r("Sono e pressão"),
        r("Dieta e humor"),
        r("Yoga e dor lombar"),
    );
    let (swim, read) = (r("Natação e asma"), r("Leitura e memória"));
    ws.screening_apply(
        id,
        &changes(json!([
            {"op": "decide", "stage": "ta", "record": walk, "verdict": "include"},
            {"op": "decide", "stage": "ta", "record": sleep, "verdict": "include"},
            {"op": "decide", "stage": "ta", "record": diet, "verdict": "include"},
            {"op": "decide", "stage": "ta", "record": yoga, "verdict": "include"},
            {"op": "decide", "stage": "ta", "record": swim, "verdict": "exclude",
             "reason": "pop"},
            {"op": "decide", "stage": "ta", "record": read, "verdict": "exclude"},
            {"op": "decide", "stage": "ft", "record": walk, "verdict": "include"},
            {"op": "decide", "stage": "ft", "record": sleep, "verdict": "missing"},
            {"op": "decide", "stage": "ft", "record": diet, "verdict": "exclude",
             "reason": "des"},
            {"op": "decide", "stage": "ft", "record": yoga, "verdict": "exclude",
             "reason": "pop"},
        ])),
    )
    .unwrap();
}

#[test]
fn two_searches_leave_out_their_duplicates_and_the_counts_close() {
    let (_d, mut ws) = fresh();
    let id = review(&mut ws);
    // Six articles in the library, one note each, none made twice.
    assert_eq!(ws.references(None).unwrap().len(), 6);
    let v = ws.screening_read(&id).unwrap();
    assert_eq!(v.records.len(), 6);
    let walk = v
        .records
        .iter()
        .find(|r| r.article.title == "Caminhada e glicemia")
        .unwrap();
    assert_eq!(
        walk.sources.len(),
        2,
        "found by both searches, counted once"
    );
    assert_eq!(v.sources[0].date, "2026-11-02");

    decide_all(&mut ws, &id);
    let p = ws.screening_read(&id).unwrap().prisma;
    assert_eq!((p.identified, p.duplicates, p.screened), (9, 3, 6));
    assert_eq!((p.ta_excluded, p.ta_pending, p.sought), (2, 0, 4));
    assert_eq!((p.not_retrieved, p.assessed), (1, 3));
    assert_eq!((p.ft_excluded_total, p.ft_pending, p.included), (2, 0, 1));
    let by_reason: Vec<(&str, u32)> = p
        .ft_excluded
        .iter()
        .map(|r| (r.label.as_str(), r.count))
        .collect();
    assert_eq!(by_reason, [("População errada", 1), ("Desenho errado", 1)]);
    // Identified, less duplicates, less everything turned away, is what
    // the review includes.
    assert_eq!(
        p.identified - p.duplicates - p.ta_excluded - p.not_retrieved - p.ft_excluded_total,
        p.included
    );
}

#[test]
fn a_copy_without_its_doi_is_the_same_article_and_another_doi_is_not() {
    let (_d, mut ws) = fresh();
    let id = review(&mut ws);
    let text = [
        // The first search's article, exported here without its DOI.
        ris("Sono e pressão", "Rocha, Davi", 2024, ""),
        // A new article twice in this file, once without its DOI.
        ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/b1"),
        ris("Ruído e sono", "Alves, Ana", 2018, ""),
        // The same title as an article already found, but its own DOI.
        ris("Natação e asma", "Reis, Leo", 2020, "10.1000/b2"),
    ]
    .concat();
    let r = ws.screening_import(&id, "Embase", "", &text).unwrap();
    assert_eq!(
        (r.found, r.added, r.duplicates, r.new_articles),
        (4, 2, 2, 2)
    );
    let v = ws.screening_read(&id).unwrap();
    assert_eq!(v.records.len(), 8);
    let sleep = v
        .records
        .iter()
        .find(|r| r.article.title == "Sono e pressão")
        .unwrap();
    assert_eq!(sleep.sources.len(), 2, "found by PubMed and Embase");
    let p = v.prisma;
    assert_eq!((p.identified, p.duplicates, p.screened), (13, 5, 8));
}

#[test]
fn an_article_the_library_has_is_screened_as_its_own_note() {
    let (_d, mut ws) = fresh();
    let before = ws.import_references(
        None,
        &ris("Sono e pressão", "Rocha, Davi", 2024, "10.1000/a2"),
    );
    let note = before.unwrap().added[0].id.clone();
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    let report = ws.screening_import(&id, "PubMed", "", &pubmed()).unwrap();
    assert_eq!((report.added, report.new_articles), (4, 3));
    let v = ws.screening_read(&id).unwrap();
    assert!(v.records.iter().any(|r| r.note == note));
}

#[test]
fn the_counts_wait_while_decisions_are_missing() {
    let (_d, mut ws) = fresh();
    let (id, v, walk) = walked(&mut ws);
    let sleep = record(&v, "Sono e pressão");
    ws.screening_apply(
        &id,
        &changes(json!([
            {"op": "decide", "stage": "ta", "record": walk, "verdict": "include"},
            {"op": "decide", "stage": "ta", "record": sleep, "verdict": "maybe"},
        ])),
    )
    .unwrap();
    let p = ws.screening_read(&id).unwrap().prisma;
    assert_eq!((p.screened, p.sought, p.ta_pending), (6, 1, 5));
    assert_eq!((p.assessed, p.ft_pending, p.included), (1, 1, 0));
}

#[test]
fn decisions_follow_the_rules_of_each_stage() {
    let (_d, mut ws) = fresh();
    let (id, _, walk) = walked(&mut ws);
    let refused = |ws: &mut Workspace, op: Value| ws.screening_apply(&id, &changes(json!([op])));
    // The full text waits for the first stage.
    assert!(
        refused(
            &mut ws,
            json!({"op": "decide", "stage": "ft", "record": walk, "verdict": "include"})
        )
        .is_err()
    );
    // Only a full text can be missing; a reason goes only with an exclusion.
    assert!(
        refused(
            &mut ws,
            json!({"op": "decide", "stage": "ta", "record": walk, "verdict": "missing"})
        )
        .is_err()
    );
    assert!(
        refused(
            &mut ws,
            json!({"op": "decide", "stage": "ta", "record": walk, "verdict": "include", "reason": "pop"})
        )
        .is_err()
    );
    refused(
        &mut ws,
        json!({"op": "decide", "stage": "ta", "record": walk, "verdict": "include"}),
    )
    .unwrap();
    // A full-text exclusion needs its reason.
    assert!(
        refused(
            &mut ws,
            json!({"op": "decide", "stage": "ft", "record": walk, "verdict": "exclude"})
        )
        .is_err()
    );
    // A duplicate is not screened.
    refused(
        &mut ws,
        json!({"op": "markDuplicate", "record": walk, "duplicate": true}),
    )
    .unwrap();
    assert!(
        refused(
            &mut ws,
            json!({"op": "decide", "stage": "ta", "record": walk, "verdict": "exclude"})
        )
        .is_err()
    );
    let p = ws.screening_read(&id).unwrap().prisma;
    assert_eq!((p.identified, p.duplicates, p.screened), (9, 4, 5));
}

#[test]
fn a_window_cannot_write_searches_records_or_another_reviewer() {
    for op in [
        json!({"op": "addSource", "id": "s1", "name": "x", "date": "", "format": "ris", "found": 900}),
        json!({"op": "addRecord", "id": "r1", "note": "n1", "source": "s1"}),
        json!({"op": "found", "source": "s1", "record": "r1"}),
    ] {
        assert!(serde_json::from_value::<Vec<ScreeningOp>>(json!([op])).is_err());
    }
    let (_d, mut ws) = fresh();
    let (id, _, walk) = walked(&mut ws);
    ws.screening_apply(
        &id,
        &changes(json!([{"op": "decide", "stage": "ta", "record": walk,
                         "verdict": "include", "reviewer": "someoneelse"}])),
    )
    .unwrap();
    let v = ws.screening_read(&id).unwrap();
    let r = v.records.iter().find(|r| r.id == walk).unwrap();
    assert_eq!(r.ta.voters, 1);
    assert_eq!(
        r.ta.mine.as_ref().map(|m| m.verdict),
        Some(Verdict::Include)
    );
    assert_eq!(v.me.len(), 24);
}

#[test]
fn removing_a_search_takes_only_the_records_it_alone_found() {
    let (_d, mut ws) = fresh();
    let (id, v) = decided(&mut ws);
    let second = v.sources[1].id.clone();
    let (swim, read) = (
        record(&v, "Natação e asma"),
        record(&v, "Leitura e memória"),
    );
    ws.screening_apply(
        &id,
        &changes(json!([{"op": "markDuplicate", "record": read, "duplicate": true}])),
    )
    .unwrap();
    ws.screening_apply(&id, &changes(json!([{"op": "removeSource", "id": second}])))
        .unwrap();
    let v = ws.screening_read(&id).unwrap();
    assert_eq!(v.records.len(), 4);
    assert!(v.records.iter().all(|r| r.sources.len() == 1));
    let p = v.prisma;
    assert_eq!(
        (p.identified, p.duplicates, p.screened, p.ta_excluded),
        (5, 1, 4, 0)
    );
    // The same file again brings its records back, undecided, and the
    // articles stay the library's own.
    let again = ws.screening_import(&id, "Scopus", "", &scopus()).unwrap();
    assert_eq!((again.added, again.new_articles), (2, 0));
    // The same records come back (a removal that reaches another device
    // after its import still finds them there), with no decision and no
    // duplicate mark.
    let v = ws.screening_read(&id).unwrap();
    let back = |id: &str| v.records.iter().find(|r| r.id == id).unwrap();
    assert_eq!(back(&swim).ta.outcome, Outcome::Pending);
    assert!(!back(&read).duplicate);
}

#[test]
fn a_screening_is_kept_across_a_restart_and_found_by_search() {
    let (dir, mut ws) = fresh();
    let (id, _) = decided(&mut ws);
    let s = ws
        .notes(None)
        .unwrap()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap();
    assert_eq!((s.title.as_str(), s.kind), ("Revisão", "screening"));
    assert_eq!(s.excerpt, "PubMed · Scopus");
    assert!(
        ws.search("Desenho")
            .unwrap()
            .iter()
            .any(|h| h.note.id == id)
    );
    let before = ws.screening_read(&id).unwrap();
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(ws.screening_read(&id).unwrap(), before);
}

#[test]
fn the_diagram_and_the_file_carry_every_count_and_escape_names() {
    let (_d, mut ws) = fresh();
    let (id, v) = decided(&mut ws);
    let pubmed = v.sources[0].id.clone();
    ws.screening_apply(
        &id,
        &changes(
            json!([{"op": "setSource", "id": pubmed, "name": "PubMed <&> \"MEDLINE\"",
                         "date": "2026-11-02"}]),
        ),
    )
    .unwrap();
    let labels = PrismaLabels {
        identification: "Identificação".into(),
        screening: "Triagem".into(),
        included_phase: "Inclusão".into(),
        identified: "Registros identificados em:".into(),
        databases: "Bases de dados".into(),
        removed: "Removidos antes da triagem:".into(),
        duplicates: "Duplicados".into(),
        screened: "Registros triados".into(),
        excluded: "Registros excluídos".into(),
        sought: "Relatórios buscados".into(),
        not_retrieved: "Relatórios não obtidos".into(),
        assessed: "Relatórios avaliados".into(),
        reports_excluded: "Relatórios excluídos:".into(),
        no_reason: "Sem motivo".into(),
        included: "Estudos incluídos".into(),
        pending: "Aguardando decisão".into(),
    };
    let (title, svg) = ws.screening_prisma_svg(&id, &labels).unwrap();
    assert_eq!(title, "Revisão");
    assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
    // Each count is held to its words by no-break spaces.
    assert!(!svg.contains("(n = "));
    let svg = svg.replace('\u{a0}', " ");
    for line in [
        "Bases de dados (n = 9)",
        "PubMed &lt;&amp;&gt; &quot;MEDLINE&quot; (n = 5)",
        "Duplicados (n = 3)",
        "Registros triados (n = 6)",
        "Registros excluídos (n = 2)",
        "Relatórios não obtidos (n = 1)",
        "População errada (n = 1)",
        "Estudos incluídos (n = 1)",
    ] {
        assert!(svg.contains(line), "{line} missing");
    }
    assert!(!svg.contains("<&>") && !svg.contains("Aguardando"));

    let labels = ScreeningLabels {
        article: "Artigo".into(),
        key: "Chave".into(),
        year: "Ano".into(),
        doi: "DOI".into(),
        sources: "Buscas".into(),
        duplicate: "Duplicado".into(),
        title_abstract: "Título e resumo".into(),
        full_text: "Texto completo".into(),
        reason: "Motivo".into(),
        include: "Incluído".into(),
        exclude: "Excluído".into(),
        maybe: "Talvez".into(),
        missing: "Não obtido".into(),
        conflict: "Divergência".into(),
        pending: "Pendente".into(),
        yes: "Sim".into(),
    };
    let out = ws.screening_csv(&id, &labels, false).unwrap();
    assert_eq!(out.left_out, 0);
    let csv = out.text;
    let lines: Vec<&str> = csv.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 7);
    assert!(lines[0].starts_with("Artigo,Chave,Ano,DOI,Buscas,Duplicado,Título e resumo,Motivo"));
    assert!(lines.iter().any(|l| l.contains("Dieta e humor")
        && l.contains("Incluído")
        && l.contains("Excluído,Desenho errado")));
}

#[test]
fn the_window_cannot_write_a_count_no_import_made() {
    // Only the app's own operations add searches and records: a raw
    // element written as a drawing would be is refused before anything is
    // stored, and the diagram keeps the count the import made.
    let (_d, mut ws) = fresh();
    let id = review(&mut ws);
    let before = ws.screening_read(&id).unwrap();
    let source = before.sources[0].id.clone();
    let fake = [(format!("s:{source}:found"), "900".to_owned())];
    assert!(ws.drawing_apply(&id, &fake, &[]).is_err());
    let after = ws.screening_read(&id).unwrap();
    assert_eq!(after.prisma.identified, before.prisma.identified);
    assert_eq!(after.sources[0].found, before.sources[0].found);
}

/// The records of `v` with title `title`.
fn titled<'a>(v: &'a ScreeningView, title: &str) -> Vec<&'a ScreeningRecord> {
    v.records
        .iter()
        .filter(|r| r.article.title == title)
        .collect()
}

#[test]
fn two_dois_never_land_on_one_article_without_a_doi() {
    let (_d, mut ws) = fresh();
    let (none, a, b) = (
        ris("Ruído e sono", "Alves, Ana", 2018, ""),
        ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/c1"),
        ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/c2"),
    );
    // In one file, in either order: the two DOIs are two articles, and the
    // copy without one could be either, so it stays its own record.
    for text in [
        [none.clone(), a.clone(), b.clone()].concat(),
        [a.clone(), b.clone(), none.clone()].concat(),
    ] {
        let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
        let r = ws.screening_import(&id, "PubMed", "", &text).unwrap();
        assert_eq!((r.found, r.added, r.duplicates), (3, 3, 0));
    }
    // The library has the article without its DOI: the first DOI's copy
    // is that article, and learns its DOI; the second is another article.
    let (_d, mut ws) = fresh();
    let lib = ws.import_references(None, &none).unwrap().added[0]
        .id
        .clone();
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    let r = ws
        .screening_import(&id, "PubMed", "", &[a.clone(), b].concat())
        .unwrap();
    assert_eq!((r.added, r.new_articles), (2, 1));
    let v = ws.screening_read(&id).unwrap();
    assert!(v.records.iter().any(|r| r.note == lib));
    assert!(v.records.iter().all(|r| !r.duplicate), "{:?}", v.records);
    // A later search with the first DOI finds that record again.
    let r = ws.screening_import(&id, "Scopus", "", &a).unwrap();
    assert_eq!((r.added, r.duplicates), (0, 1));
}

#[test]
fn a_record_without_a_doi_takes_one_doi_and_keeps_it() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    let none = ris("Ruído e sono", "Alves, Ana", 2018, "");
    ws.screening_import(&id, "PubMed", "", &none).unwrap();
    // The record has no DOI: the first copy with one is it, the second is
    // another article, and the two stay apart in every later reading.
    let both = [
        ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/c1"),
        ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/c2"),
    ]
    .concat();
    let r = ws.screening_import(&id, "Scopus", "", &both).unwrap();
    assert_eq!((r.added, r.duplicates), (1, 1));
    let v = ws.screening_read(&id).unwrap();
    let records = titled(&v, "Ruído e sono");
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| !r.duplicate && r.same_as.is_none()));
    assert_eq!(v.prisma.screened, 2);
}

#[test]
fn a_doi_filled_in_the_library_tells_a_new_doi_apart() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    ws.screening_import(
        &id,
        "PubMed",
        "",
        &ris("Ruído e sono", "Alves, Ana", 2018, ""),
    )
    .unwrap();
    let note = ws.screening_read(&id).unwrap().records[0].note.clone();
    // The person fills in the article's DOI in the library.
    let mut found = ws.reference(&note).unwrap().unwrap();
    found.doi = "10.1000/c1".into();
    ws.fill_reference(&note, &found, None).unwrap();
    let r = ws
        .screening_import(
            &id,
            "Scopus",
            "",
            &ris("Ruído e sono", "Alves, Ana", 2018, "10.1000/c2"),
        )
        .unwrap();
    assert_eq!(
        (r.added, r.duplicates),
        (1, 0),
        "another DOI, another article"
    );
    let v = ws.screening_read(&id).unwrap();
    assert!(
        v.records
            .iter()
            .all(|r| !r.duplicate && r.same_as.is_none())
    );
    // The record learnt the library's DOI: that DOI finds it again.
    let r = ws
        .screening_import(
            &id,
            "Embase",
            "",
            &ris("Noise and sleep", "Alves, Ana", 2018, "10.1000/C1"),
        )
        .unwrap();
    assert_eq!((r.added, r.duplicates), (0, 1));
}

#[test]
fn blind_names_finishes_and_settlements_are_the_vault_s_own() {
    let (_d, mut ws) = fresh();
    let id = review(&mut ws);
    ws.screening_apply(
        &id,
        &changes(json!([
            {"op": "setBlind", "blind": true},
            {"op": "setName", "name": "Clara", "reviewer": "someoneelse"},
        ])),
    )
    .unwrap();
    decide_ta(&mut ws, &id);
    ws.screening_apply(
        &id,
        &changes(json!([{"op": "finish", "stage": "ta", "done": true, "reviewer": "someoneelse"}])),
    )
    .unwrap();
    let v = ws.screening_read(&id).unwrap();
    assert_eq!(v.reviewers.len(), 1);
    let me = &v.reviewers[0];
    assert_eq!((me.id.as_str(), me.name.as_str()), (v.me.as_str(), "Clara"));
    assert_eq!((me.ta.decided, me.ta.finished), (6, true));
    // Alone in a blind screening: nothing shows, and the full text and a
    // settlement wait for a second reviewer.
    assert!(v.blind && !v.ta.revealed);
    assert!(v.records.iter().all(|r| r.ta.hidden && r.ft.is_none()));
    assert_eq!(v.prisma.ta_pending, v.prisma.screened);
    let walk = record(&v, "Caminhada e glicemia");
    for op in [
        json!({"op": "decide", "stage": "ft", "record": walk, "verdict": "include"}),
        json!({"op": "resolve", "stage": "ta", "record": walk, "verdict": "include"}),
    ] {
        assert!(ws.screening_apply(&id, &changes(json!([op]))).is_err());
    }
    // Opened again, every outcome shows.
    ws.screening_apply(&id, &changes(json!([{"op": "setBlind", "blind": false}])))
        .unwrap();
    let v = ws.screening_read(&id).unwrap();
    assert!(v.ta.revealed && v.records.iter().all(|r| !r.ta.hidden));
    assert_eq!(v.prisma.sought, 4);
}

#[test]
fn a_record_gone_from_this_device_is_not_named_while_held() {
    let (_d, mut ws) = fresh();
    let (id, _, walk) = walked(&mut ws);
    let note = ws
        .screening_read(&id)
        .unwrap()
        .records
        .iter()
        .find(|r| r.id == walk)
        .unwrap()
        .note
        .clone();
    ws.trash_note(&note).unwrap();
    ws.purge_note(&note).unwrap();
    let at = |v: ScreeningView| v.records.into_iter().find(|r| r.id == walk).unwrap();
    // Closed: the copy of its record the screening keeps stays back.
    let held = at(ws.screening_read_held(&id, true).unwrap());
    assert!(held.article.held && held.article.title.is_empty() && held.article.doi.is_empty());
    // Open: named from that copy, as before.
    let open = at(ws.screening_read_held(&id, false).unwrap());
    assert_eq!(open.article.title, "Caminhada e glicemia");
}

#[test]
fn a_record_comes_with_its_abstract_to_decide_by() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Screening).unwrap().id;
    let file = "TY  - JOUR\nTI  - Caminhada e glicemia\nAB  - Ensaio com 84 adultos.\nER  - \n\n\
                TY  - JOUR\nTI  - Sono e pressão\nER  - \n\n";
    ws.screening_import(&id, "PubMed", "", file).unwrap();
    let records = ws.screening_read(&id).unwrap().records;
    let rec = |title: &str| {
        let r = records.iter().find(|r| r.article.title == title).unwrap();
        (r.id.clone(), r.note.clone())
    };
    let (walk, note) = rec("Caminhada e glicemia");
    let (sleep, _) = rec("Sono e pressão");
    // One without an abstract, or not of this screening, is left out.
    let asked = [walk.clone(), sleep, "nada".to_owned()];
    let got = ws.screening_abstracts(&id, &asked, false).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].record, walk);
    assert_eq!(got[0].text, "Ensaio com 84 adultos.");
    assert!(!got[0].guarded);
    // More than a page at once is refused, and a purged note has none.
    let many = vec![walk; 101];
    assert!(ws.screening_abstracts(&id, &many, false).is_err());
    ws.trash_note(&note).unwrap();
    ws.purge_note(&note).unwrap();
    assert!(
        ws.screening_abstracts(&id, &asked, false)
            .unwrap()
            .is_empty()
    );
}
