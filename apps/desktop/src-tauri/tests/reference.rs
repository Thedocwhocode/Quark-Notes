//! The article record's panel through the window's commands: the model
//! reads the first pages of the note's PDF and fills the record's empty
//! fields, with a scripted model in place of llama-server.

use std::sync::{Arc, Mutex};

use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use qn_ask::ScriptedLlm;
use qn_ask::doi_lookup::{LookupProblem, Service};
use qn_ask::grobid::GrobidProblem;
use qn_core::{KdfParams, PdfAdded};
use qn_engine_client::EngineClient;
use quark_notes_desktop::backend::{Backend, engine_path};

const PW: &str = "pão de queijo às três da tarde";

fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = Arc::new(Backend::new(
        dir.join("vault"),
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    b.set_models_dir(dir.join("modelos"));
    b.create(PW).unwrap();
    b
}

/// A one-page PDF with no metadata that prints each of `lines`; with no
/// lines, a page with no text at all, as a scan without a text layer.
fn pdf(lines: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let mut operations = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 12.into()]),
        Operation::new("Td", vec![72.into(), 720.into()]),
    ];
    for line in lines {
        operations.push(Operation::new("Tj", vec![Object::string_literal(*line)]));
        operations.push(Operation::new("Td", vec![0.into(), (-16).into()]));
    }
    operations.push(Operation::new("ET", vec![]));
    let content = Content { operations };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

const PAGE: &[&str] = &[
    "Statins after stroke: a randomised trial",
    "Maria Silva and Joao Costa",
    "Journal of Vascular Tests 2021",
    "doi: 10.5555/statins.2021",
];

/// The note made for `bytes`, named after `name`.
fn reference_note(b: &Backend, name: &str, bytes: &[u8]) -> String {
    match b.add_pdf(None, name, bytes).unwrap() {
        PdfAdded::Kept { note, .. } => note.id,
        other => panic!("expected Kept, got {other:?}"),
    }
}

/// A model that must not be asked: any call fails the test.
struct Never;

impl qn_ask::Llm for Never {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        _sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        panic!("the model was asked");
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        _system: &str,
        _user: &str,
        _sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<qn_ask::Ended> {
        panic!("the model was asked");
    }
}

/// A model that holds the job until told to go on, then answers `.2`.
struct Held(
    Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    std::sync::mpsc::Sender<()>,
    &'static str,
);

impl qn_ask::Llm for Held {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        let _ = self.1.send(());
        if let Some(rx) = self.0.lock().unwrap().take() {
            let _ = rx.recv();
        }
        let _ = sink(self.2);
        Ok(())
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<qn_ask::Ended> {
        self.complete(system, user, sink, keep_going)?;
        Ok(qn_ask::Ended::Whole)
    }
}

#[test]
fn the_model_fills_the_empty_fields_with_what_the_pages_print() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let before = b.reference_get(&id).unwrap().unwrap();
    assert!(before.title_from_file, "{before:?}");
    assert!(
        before.doi.is_empty(),
        "a printed DOI is never kept on its own"
    );

    // One author the pages do not print: dropped, and named as dropped.
    let llm = ScriptedLlm::new(
        r#"{"title": "Statins after stroke: a randomised trial",
            "authors": [{"family": "Silva", "given": "Maria"},
                        {"family": "Costa", "given": "Joao"},
                        {"family": "Pereira", "given": "Ana"}],
            "journal": "Journal of Vascular Tests", "year": 2021,
            "doi": "10.5555/statins.2021", "study_type": "intervention"}"#,
    );
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let out = b.reference_read_as(&id, None).unwrap();
    assert_eq!(out.set, ["title", "authors", "journal", "year", "study"]);
    assert_eq!(out.dropped, ["authors"]);
    // The DOI the pages print may be a cited article's: offered, not written.
    assert_eq!(out.doi_to_check.as_deref(), Some("10.5555/statins.2021"));
    let r = &out.reference;
    assert_eq!(r.title, "Statins after stroke: a randomised trial");
    assert!(!r.title_from_file);
    assert_eq!(r.authors, ["Maria Silva", "Joao Costa"]);
    assert_eq!(r.journal, "Journal of Vascular Tests");
    assert_eq!(r.year, Some(2021));
    assert_eq!(r.doi, "");
    assert_eq!(r.study.as_deref(), Some("intervention"));
    assert_eq!(b.reference_get(&id).unwrap().as_ref(), Some(r));

    // The model read the pages' own words.
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.contains("Journal of Vascular Tests 2021"), "{user}");
    // The note's text, still the one written from the record, follows it.
    let body = b.read_note(&id).unwrap().body;
    assert!(body.starts_with("# Statins after stroke"), "{body}");
    assert!(body.contains("Maria Silva"), "{body}");

    // The person confirms it.
    let r = b
        .reference_use_doi(&id, "10.5555/statins.2021")
        .unwrap()
        .reference;
    assert_eq!(r.doi, "10.5555/statins.2021");

    // Read again with the record whole: the model is not asked.
    b.use_llm(Arc::new(Never));
    let again = b.reference_read_as(&id, None).unwrap();
    assert!(again.set.is_empty() && again.dropped.is_empty());
    assert_eq!(again.doi_to_check, None);
    assert_eq!(again.reference, r);
}

#[test]
fn values_the_pages_do_not_print_leave_the_record_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let before = b.reference_get(&id).unwrap();
    let body = b.read_note(&id).unwrap().body;
    b.use_llm(Arc::new(ScriptedLlm::new(
        r#"{"title": "A different article", "authors": ["Ana Pereira"],
            "journal": "The Lancet", "year": 1999,
            "doi": "10.1000/elsewhere", "study_type": "a poem"}"#,
    )));

    let out = b.reference_read_as(&id, None).unwrap();
    assert!(out.set.is_empty(), "{out:?}");
    assert_eq!(out.dropped, ["title", "authors", "journal", "year", "doi"]);
    assert_eq!(b.reference_get(&id).unwrap(), before);
    assert_eq!(b.read_note(&id).unwrap().body, body);
}

#[test]
fn a_reply_that_is_not_a_record_twice_is_a_failure_that_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let before = b.reference_get(&id).unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new("I could not find a title.")));

    let err = b.reference_read_as(&id, None).unwrap_err();
    assert_eq!(err.code, "reference_failed");
    assert_eq!(b.reference_get(&id).unwrap(), before);
}

#[test]
fn what_is_missing_is_said_before_the_model_is_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(Never));

    // A note that is not a reference.
    let plain = b.create_note(None, "doc").unwrap();
    assert_eq!(
        b.reference_read_as(&plain.id, None).unwrap_err().code,
        "reference_none"
    );
    assert_eq!(b.reference_get(&plain.id).unwrap(), None);

    // A reference imported without its PDF.
    b.import_references(
        None,
        "@article{silva2021, title={Statins after stroke}, author={Silva, Maria}}",
    )
    .unwrap();
    let imported = b
        .notes(None)
        .unwrap()
        .into_iter()
        .find(|n| n.title.starts_with("Statins after stroke"))
        .unwrap();
    assert_eq!(
        b.reference_read_as(&imported.id, None).unwrap_err().code,
        "reference_no_pdf"
    );

    // A PDF with no text to read, as a scan.
    let scan = reference_note(&b, "scan.pdf", &pdf(&[]));
    assert_eq!(
        b.reference_read_as(&scan, None).unwrap_err().code,
        "reference_no_text"
    );

    // A note in the trash.
    let trashed = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    b.trash_note(&trashed).unwrap();
    assert_eq!(
        b.reference_read_as(&trashed, None).unwrap_err().code,
        "tools_in_trash"
    );
}

#[test]
fn the_printed_doi_goes_on_a_record_without_one_and_never_over_one() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));

    let out = b
        .reference_use_doi(&id, "https://doi.org/10.5555/STATINS.2021")
        .unwrap();
    assert_eq!(out.set, ["doi"]);
    assert_eq!(out.reference.doi, "10.5555/statins.2021");

    let again = b.reference_use_doi(&id, "10.1000/other").unwrap();
    assert!(again.set.is_empty());
    assert_eq!(again.reference.doi, "10.5555/statins.2021");

    assert_eq!(
        b.reference_use_doi(&id, "not a doi").unwrap_err().code,
        "invalid_input"
    );
    let plain = b.create_note(None, "doc").unwrap();
    assert_eq!(
        b.reference_use_doi(&plain.id, "10.5555/x")
            .unwrap_err()
            .code,
        "not_found"
    );
}

#[test]
fn a_reading_waits_for_no_one_and_says_who_holds_the_model() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));

    let (go, wait) = std::sync::mpsc::channel();
    let (started, asked) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Held(
        Mutex::new(Some(wait)),
        started,
        "not a record",
    )));

    let reading = {
        let b = Arc::clone(&b);
        let id = id.clone();
        std::thread::spawn(move || b.reference_read_as(&id, None))
    };
    asked.recv().unwrap();
    // A text tool asked meanwhile is told the model is reading a PDF.
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "# Reunião\n\nAna envia o relatório.")
        .unwrap();
    assert_eq!(
        b.note_tool(&n.id, "tasks", None).unwrap_err().code,
        "model_busy_reading"
    );
    go.send(()).unwrap();
    assert_eq!(
        reading.join().unwrap().unwrap_err().code,
        "reference_failed"
    );
}

#[test]
fn a_note_sent_to_the_trash_while_the_model_reads_is_not_filled() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let before = b.reference_get(&id).unwrap();
    let (go, wait) = std::sync::mpsc::channel();
    let (started, asked) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Held(
        Mutex::new(Some(wait)),
        started,
        r#"{"title": "Statins after stroke: a randomised trial", "authors": null,
            "journal": null, "year": 2021, "doi": null, "study_type": null}"#,
    )));
    let reading = {
        let b = Arc::clone(&b);
        let id = id.clone();
        std::thread::spawn(move || b.reference_read_as(&id, None))
    };
    asked.recv().unwrap();
    b.trash_note(&id).unwrap();
    go.send(()).unwrap();
    assert_eq!(reading.join().unwrap().unwrap_err().code, "tools_in_trash");
    assert_eq!(b.reference_get(&id).unwrap(), before);
}

#[test]
fn a_doi_that_does_not_read_as_one_still_counts_as_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.import_references(
        None,
        r#"[{"id": "silva2021", "type": "article-journal",
             "title": "Statins after stroke: a randomised trial",
             "author": [{"family": "Silva", "given": "Maria"}],
             "container-title": "Journal of Vascular Tests",
             "issued": {"date-parts": [[2021]]}, "DOI": "pending",
             "quark-study-type": "intervention"}]"#,
    )
    .unwrap();
    let id = b
        .notes(None)
        .unwrap()
        .into_iter()
        .find(|n| n.title.starts_with("Statins after stroke"))
        .unwrap()
        .id;
    b.attach_pdf(&id, "statins_trial.pdf", &pdf(PAGE)).unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new(
        r#"{"title": null, "authors": null, "journal": null, "year": null,
            "doi": "10.5555/statins.2021", "study_type": null}"#,
    )));
    let out = b.reference_read_as(&id, None).unwrap();
    // Read as missing, so the model was asked; what it found is offered.
    assert!(out.set.is_empty());
    assert_eq!(out.reference.doi, "pending");
    assert_eq!(out.doi_to_check.as_deref(), Some("10.5555/statins.2021"));
}

/// What the registries were asked, in order.
type Asked = Arc<Mutex<Vec<(Service, String)>>>;

/// Answers lookups with `answer` and writes down each one.
fn finder(b: &Backend, answer: Result<qn_cite::Reference, LookupProblem>) -> Asked {
    let asked: Asked = Arc::default();
    let log = Arc::clone(&asked);
    b.use_finder(move |service, doi| {
        log.lock().unwrap().push((service, doi.to_owned()));
        answer.clone()
    });
    asked
}

fn registry_record() -> qn_cite::Reference {
    qn_cite::Reference {
        title: "A title from the registry".into(),
        authors: vec![qn_cite::Name::new("Maria", "Silva")],
        container: "Journal of Vascular Tests".into(),
        issued: Some(qn_cite::Date::year(2021)),
        volume: "12".into(),
        issue: "3".into(),
        pages: "101-110".into(),
        publisher: "Vascular Press".into(),
        doi: "10.5555/statins.2021".into(),
        ..Default::default()
    }
}

#[test]
fn a_lookup_sends_the_records_doi_and_fills_only_the_empty_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    let asked = finder(&b, Ok(registry_record()));

    let out = b
        .reference_lookup(&id, "crossref", "https://doi.org/10.5555/STATINS.2021")
        .unwrap();
    assert_eq!(
        *asked.lock().unwrap(),
        [(Service::Crossref, "10.5555/statins.2021".to_owned())]
    );
    // The DOI was already there; a title that was only the file's name
    // counts as empty.
    assert_eq!(
        out.set,
        [
            "title",
            "authors",
            "journal",
            "year",
            "volume",
            "issue",
            "pages",
            "publisher"
        ]
    );
    let r = &out.reference;
    assert_eq!(r.title, "A title from the registry");
    assert!(!r.title_from_file);
    assert_eq!(r.authors, ["Maria Silva"]);
    assert_eq!((r.volume.as_str(), r.issue.as_str()), ("12", "3"));
    assert_eq!(
        (r.pages.as_str(), r.publisher.as_str()),
        ("101-110", "Vascular Press")
    );
    assert_eq!(b.reference_get(&id).unwrap().as_ref(), Some(r));

    // A second lookup has nothing left to fill.
    let again = b
        .reference_lookup(&id, "openalex", "10.5555/statins.2021")
        .unwrap();
    assert!(again.set.is_empty());
    assert_eq!(asked.lock().unwrap()[1].0, Service::OpenAlex);
}

#[test]
fn nothing_is_sent_unless_it_is_the_doi_the_person_saw_on_a_note_that_can_take_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let asked = finder(&b, Ok(registry_record()));

    // No DOI on the record yet.
    let err = b
        .reference_lookup(&id, "crossref", "10.5555/statins.2021")
        .unwrap_err();
    assert_eq!(err.code, "reference_doi_changed");

    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    for (service, doi, code) in [
        ("crossref", "10.5555/another", "reference_doi_changed"),
        ("crossref", "not a doi", "invalid_input"),
        ("google", "10.5555/statins.2021", "invalid_input"),
    ] {
        let err = b.reference_lookup(&id, service, doi).unwrap_err();
        assert_eq!(err.code, code, "{service} {doi}");
    }
    b.trash_note(&id).unwrap();
    let err = b
        .reference_lookup(&id, "crossref", "10.5555/statins.2021")
        .unwrap_err();
    assert_eq!(err.code, "tools_in_trash");
    assert!(asked.lock().unwrap().is_empty(), "nothing was looked up");
}

#[test]
fn a_doi_changed_while_the_service_answers_takes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    // While the service answers, the record is written with another DOI
    // (sync from another device, an edit).
    let weak = Arc::downgrade(&b);
    let note = id.clone();
    b.use_finder(move |_, _| {
        let other = qn_cite::Reference {
            title: "Another article".into(),
            doi: "10.5555/another".into(),
            ..Default::default()
        };
        weak.upgrade()
            .unwrap()
            .canvas_put(&note, "csl", &qn_cite::to_csl_item(&other))
            .unwrap();
        Ok(registry_record())
    });

    let err = b
        .reference_lookup(&id, "crossref", "10.5555/statins.2021")
        .unwrap_err();
    assert_eq!(err.code, "reference_doi_changed");
    let r = b.reference_get(&id).unwrap().unwrap();
    assert_eq!(r.doi, "10.5555/another");
    assert_eq!(
        (r.volume.as_str(), r.pages.as_str(), r.publisher.as_str()),
        ("", "", ""),
        "nothing of the first article was written"
    );
}

#[test]
fn a_lookup_that_brings_nothing_says_why_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    let before = b.reference_get(&id).unwrap();
    for (problem, code) in [
        (LookupProblem::Unreachable, "reference_lookup_unreachable"),
        (LookupProblem::NotFound, "reference_lookup_not_found"),
        (LookupProblem::Busy, "reference_lookup_busy"),
        (LookupProblem::Unreadable, "reference_lookup_unreadable"),
    ] {
        finder(&b, Err(problem));
        let err = b
            .reference_lookup(&id, "openalex", "10.5555/statins.2021")
            .unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(
            err.params
                .get("service")
                .map(ToString::to_string)
                .as_deref(),
            Some("OpenAlex")
        );
        assert_eq!(b.reference_get(&id).unwrap(), before);
    }
}

/// A PDF of several pages, each printing its own lines.
fn pages_pdf(pages: &[&[&str]]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for lines in pages {
        let mut operations = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
        ];
        for line in *lines {
            operations.push(Operation::new("Tj", vec![Object::string_literal(*line)]));
            operations.push(Operation::new("Td", vec![0.into(), (-16).into()]));
        }
        operations.push(Operation::new("ET", vec![]));
        let content = Content { operations };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        kids.push(Object::from(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        })));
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

/// What the GROBID server was sent, in order.
type Sent = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// Answers each reading with `answer` and writes down what was sent where.
fn grobid(b: &Backend, answer: Result<qn_cite::Reference, GrobidProblem>) -> Sent {
    let sent: Sent = Arc::default();
    let log = Arc::clone(&sent);
    b.use_grobid(move |server, pages| {
        log.lock()
            .unwrap()
            .push((server.base.clone(), pages.to_vec()));
        answer.clone()
    });
    sent
}

/// GROBID's reading of PAGE, with one author the pages never print.
fn grobid_record() -> qn_cite::Reference {
    qn_cite::Reference {
        title: "Statins after stroke: a randomised trial".into(),
        authors: vec![
            qn_cite::Name::new("Maria", "Silva"),
            qn_cite::Name::new("Joao", "Costa"),
            qn_cite::Name::new("Ana", "Pereira"),
        ],
        container: "Journal of Vascular Tests".into(),
        issued: Some(qn_cite::Date::year(2021)),
        doi: "10.5555/statins.2021".into(),
        ..Default::default()
    }
}

#[test]
fn grobid_reads_a_copy_of_the_first_pages_and_fills_only_what_they_print() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let article = pages_pdf(&[
        PAGE,
        &["Methods on page two"],
        &["Results only on page three"],
    ]);
    let id = reference_note(&b, "statins_trial.pdf", &article);
    let view = b
        .grobid_set(Some("http://localhost:8070"))
        .unwrap()
        .unwrap();
    assert!(view.local);
    let sent = grobid(&b, Ok(grobid_record()));

    let out = b.reference_grobid(&id, None).unwrap();
    assert_eq!(out.set, ["title", "authors", "journal", "year"]);
    assert_eq!(out.dropped, ["authors"]);
    // The DOI may be a cited article's: offered, not written.
    assert_eq!(out.doi_to_check.as_deref(), Some("10.5555/statins.2021"));
    let r = &out.reference;
    assert_eq!(r.authors, ["Maria Silva", "Joao Costa"]);
    assert_eq!(r.journal, "Journal of Vascular Tests");
    assert_eq!(r.doi, "");
    assert_eq!(b.reference_get(&id).unwrap().as_ref(), Some(r));

    // Sent: a copy of the first two pages, not the article.
    let sent_now = sent.lock().unwrap().clone();
    assert_eq!(sent_now.len(), 1);
    let (base, pages) = &sent_now[0];
    assert_eq!(base, "http://localhost:8070");
    assert_ne!(pages, &article);
    let copy = Document::load_mem(pages).unwrap();
    assert_eq!(copy.get_pages().len(), 2);
    let text = qn_cite::first_pages_text(pages, 5, 10_000);
    assert!(text.contains("Methods on page two"), "{text}");
    assert!(!text.contains("page three"), "{text}");

    // With the DOI confirmed the header is whole: nothing more is sent.
    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    let again = b.reference_grobid(&id, None).unwrap();
    assert!(again.set.is_empty() && again.dropped.is_empty());
    assert_eq!(sent.lock().unwrap().len(), 1);
}

#[test]
fn nothing_goes_to_grobid_unless_it_is_set_and_named_and_the_note_can_take_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    let sent = grobid(&b, Ok(grobid_record()));

    assert_eq!(
        b.reference_grobid(&id, None).unwrap_err().code,
        "grobid_off"
    );

    // Another machine: the window names it, and only that one is sent to.
    let view = b
        .grobid_set(Some("https://GROBID.example.org/svc/"))
        .unwrap()
        .unwrap();
    assert!(!view.local);
    assert_eq!(view.host, "grobid.example.org");
    for host in [None, Some("other.example.org"), Some("localhost:8070")] {
        let err = b.reference_grobid(&id, host).unwrap_err();
        assert_eq!(err.code, "grobid_server_changed", "{host:?}");
    }
    assert!(sent.lock().unwrap().is_empty());
    b.reference_grobid(&id, Some("Grobid.Example.org")).unwrap();
    assert_eq!(sent.lock().unwrap()[0].0, "https://grobid.example.org/svc");

    // No record, a scan with no text, a note in the trash: nothing is sent.
    b.grobid_set(Some("http://127.0.0.1:8070")).unwrap();
    let plain = b.create_note(None, "doc").unwrap();
    assert_eq!(
        b.reference_grobid(&plain.id, None).unwrap_err().code,
        "reference_none"
    );
    let scan = reference_note(&b, "scan.pdf", &pdf(&[]));
    assert_eq!(
        b.reference_grobid(&scan, None).unwrap_err().code,
        "reference_no_text"
    );
    b.trash_note(&id).unwrap();
    assert_eq!(
        b.reference_grobid(&id, None).unwrap_err().code,
        "tools_in_trash"
    );
    assert_eq!(sent.lock().unwrap().len(), 1, "nothing more was sent");
}

#[test]
fn a_reading_that_brings_nothing_names_the_server_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = reference_note(&b, "statins_trial.pdf", &pdf(PAGE));
    b.grobid_set(Some("http://localhost:8070")).unwrap();
    let before = b.reference_get(&id).unwrap();
    for (problem, code) in [
        (GrobidProblem::Unreachable, "reference_grobid_unreachable"),
        (GrobidProblem::Busy, "reference_grobid_busy"),
        (GrobidProblem::Nothing, "reference_grobid_nothing"),
        (GrobidProblem::Unreadable, "reference_grobid_unreadable"),
    ] {
        grobid(&b, Err(problem));
        let err = b.reference_grobid(&id, None).unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(
            err.params.get("server").map(ToString::to_string).as_deref(),
            Some("localhost:8070")
        );
        assert_eq!(b.reference_get(&id).unwrap(), before);
    }

    // A reading of another article: every field the pages contradict is
    // dropped and the record stays as it was.
    let other = qn_cite::Reference {
        title: "Aspirin in migraine".into(),
        container: "Headache Letters".into(),
        issued: Some(qn_cite::Date::year(1999)),
        ..Default::default()
    };
    grobid(&b, Ok(other));
    let out = b.reference_grobid(&id, None).unwrap();
    assert!(out.set.is_empty(), "{out:?}");
    assert_eq!(out.dropped, ["title", "journal", "year"]);
    assert_eq!(b.reference_get(&id).unwrap(), before);
}

#[test]
fn the_grobid_address_is_checked_before_it_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.grobid_get().unwrap(), None);
    for (url, code) in [
        ("http://grobid.example.org", "grobid_url_needs_https"),
        ("http://user:pw@localhost:8070", "grobid_url_invalid"),
        ("http://localhost:8070/api?x=1", "grobid_url_invalid"),
        ("localhost:8070", "grobid_url_invalid"),
    ] {
        assert_eq!(b.grobid_set(Some(url)).unwrap_err().code, code, "{url}");
    }
    assert_eq!(b.grobid_get().unwrap(), None, "nothing was kept");

    let view = b.grobid_set(Some(" http://localhost:8070/ ")).unwrap();
    assert_eq!(b.grobid_get().unwrap(), view);
    let view = view.unwrap();
    assert_eq!(
        (view.url.as_str(), view.host.as_str(), view.local),
        ("http://localhost:8070", "localhost:8070", true)
    );
    assert_eq!(b.grobid_set(Some("  ")).unwrap(), None);
    assert_eq!(b.grobid_get().unwrap(), None);
}

#[test]
fn the_library_shows_each_article_with_its_record_and_its_pdfs() {
    let d = tempfile::tempdir().unwrap();
    let b = backend(d.path());
    let top = b.create_folder("Artigos", None).unwrap();
    let inner = b.create_folder("AVC", Some(&top.id)).unwrap();
    b.import_references(
        Some(&inner.id),
        "@article{silva2021, title={Statins after stroke}, author={Silva, Maria and Costa, Rui}, \
         journal={Stroke}, year={2021}, doi={10.1000/xyz}}",
    )
    .unwrap();
    let id = b.notes(Some(&inner.id)).unwrap()[0].id.clone();
    let (_, csl) = b
        .canvas_elements(&id)
        .unwrap()
        .into_iter()
        .map(|e| (e.id, e.json))
        .find(|(k, _)| k == qn_core::CSL_ELEMENT)
        .unwrap();
    let mut csl: serde_json::Value = serde_json::from_str(&csl).unwrap();
    csl[qn_core::STUDY_KEY] = "intervention".into();
    b.canvas_put(&id, qn_core::CSL_ELEMENT, &csl.to_string())
        .unwrap();
    let with_pdf = reference_note(&b, "scan.pdf", &pdf(&["Aspirin trial"]));

    let rows = b.library_list(Some(&top.id)).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.note.id, id);
    assert_eq!(row.note.folder_id.as_deref(), Some(inner.id.as_str()));
    assert_eq!(row.reference.title, "Statins after stroke");
    assert_eq!(row.reference.authors, ["Maria Silva", "Rui Costa"]);
    assert_eq!(row.reference.journal, "Stroke");
    assert_eq!(row.reference.year, Some(2021));
    assert_eq!(row.reference.study.as_deref(), Some("intervention"));
    assert_eq!(row.pdfs, 0);

    let all = b.library_list(None).unwrap();
    assert_eq!(all.len(), 2);
    let pdf_row = all.iter().find(|r| r.note.id == with_pdf).unwrap();
    assert_eq!(pdf_row.pdfs, 1);
    assert_eq!(b.library_list(Some("")).unwrap().len(), 1);
    assert_eq!(
        b.library_list(Some("no-such-folder")).unwrap_err().code,
        "not_found"
    );
}
