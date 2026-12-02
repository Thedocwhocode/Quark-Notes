//! The structured summary through the window's commands: the model reads
//! the first pages of the note's PDF into the outline the kind of study
//! calls for, each field held to the page it came from, with a scripted
//! model in place of llama-server.

use std::sync::{Arc, Mutex};

use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use qn_ask::{ScriptedLlm, ScriptedReplies};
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

const PAGE_1: &[&str] = &[
    "Statins after stroke: a randomised trial",
    "We enrolled 240 adults after ischaemic stroke in four hospitals.",
    "Patients received atorvastatin 80 mg daily or placebo.",
];
const PAGE_2: &[&str] = &[
    "Methods",
    "The primary outcome was recurrent stroke at 12 months.",
];

fn article(b: &Backend) -> String {
    reference_note(b, "statins_trial.pdf", &pages_pdf(&[PAGE_1, PAGE_2]))
}

const PICOT: &str = r#"{
  "population": {"text": "240 adults after ischaemic stroke", "page": 1,
                 "quote": "We enrolled 240 adults after ischaemic stroke"},
  "intervention": {"text": "Atorvastatin 80 mg daily", "page": 2,
                   "quote": "Patients received atorvastatin 80 mg daily"},
  "comparison": {"text": "Placebo", "page": 1, "quote": "atorvastatin 80 mg daily or placebo"},
  "outcome": {"text": "Recurrent stroke at 12 months", "page": 2,
              "quote": "The primary outcome was recurrent stroke at 12 months"},
  "time": {"text": "Followed for 36 months", "page": 2,
           "quote": "recurrent stroke at 12 months"}
}"#;

#[test]
fn the_kind_of_study_picks_the_outline_and_each_field_points_at_its_page() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = article(&b);
    assert_eq!(b.summary_get(&id).unwrap(), None);
    let body = b.read_note(&id).unwrap().body;

    // The record does not say the kind of study: the model is asked it
    // first, then reads the pages into that kind's outline.
    let llm = ScriptedReplies::new(&[r#"{"study_type": "intervention"}"#, PICOT]);
    let asked = Arc::clone(&llm.asked);
    b.use_llm(Arc::new(llm));
    let out = b.summary_make_as(&id, None, None).unwrap();

    assert_eq!(out.study.as_deref(), Some("intervention"));
    let s = &out.summary;
    assert_eq!(s.outline, "picot");
    let keys: Vec<&str> = s.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "population",
            "intervention",
            "comparison",
            "outcome",
            "time"
        ]
    );
    assert_eq!(s.fields[0].page, Some(1));
    // The model named page 2; the excerpt is printed on page 1.
    assert_eq!(s.fields[1].page, Some(1));
    assert_eq!(s.fields[3].page, Some(2));
    // "36 months" is not printed: that field is not found, and named.
    assert_eq!(out.dropped, ["time"]);
    assert!(s.fields[4].text.is_empty());
    assert!(out.kept_yours.is_empty());

    // The kind of study went on the record, which had none.
    assert_eq!(
        b.reference_get(&id).unwrap().unwrap().study.as_deref(),
        Some("intervention")
    );
    assert_eq!(b.summary_get(&id).unwrap().as_ref(), Some(s));
    // The note's text is the person's: the summary sits beside it.
    assert_eq!(b.read_note(&id).unwrap().body, body);

    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert!(asked[1].1.contains("<page n=\"2\">"), "{}", asked[1].1);
    assert!(asked[1].1.contains("recurrent stroke at 12 months"));
}

#[test]
fn a_new_reading_keeps_the_persons_corrections() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = article(&b);
    b.use_llm(Arc::new(ScriptedLlm::new(PICOT)));
    // The window names the outline: the model is asked nothing else.
    b.summary_make_as(&id, Some("picot"), None).unwrap();

    let s = b
        .summary_correct(&id, "time", "Followed for 12 months")
        .unwrap();
    let time = s.fields.iter().find(|f| f.key == "time").unwrap();
    assert!(time.by_person);
    assert_eq!(time.text, "Followed for 12 months");

    let again = b.summary_make_as(&id, Some("picot"), None).unwrap();
    assert_eq!(again.kept_yours, ["time"]);
    // The model's text for that field was not taken, so it is not named.
    assert!(again.dropped.is_empty(), "{:?}", again.dropped);
    let time = again
        .summary
        .fields
        .iter()
        .find(|f| f.key == "time")
        .unwrap();
    assert_eq!(time.text, "Followed for 12 months");

    // A window that has not read the summary yet asks for no outline: the
    // one already there is kept, and the model is not asked the kind of
    // study (that reply would have picked another outline).
    let llm = ScriptedReplies::new(&[PICOT, r#"{"study_type": "qualitative"}"#]);
    let asked = Arc::clone(&llm.asked);
    b.use_llm(Arc::new(llm));
    let blind = b.summary_make_as(&id, None, None).unwrap();
    assert_eq!(blind.summary.outline, "picot");
    assert_eq!(blind.kept_yours, ["time"]);
    assert_eq!(blind.study, None);
    assert_eq!(asked.lock().unwrap().len(), 1);

    // Another outline starts over.
    b.use_llm(Arc::new(ScriptedLlm::new(
        r#"{"objective": {"text": "Statins after stroke", "page": 1,
            "quote": "Statins after stroke: a randomised trial"}}"#,
    )));
    let other = b.summary_make_as(&id, Some("omrc"), None).unwrap();
    assert_eq!(other.summary.outline, "omrc");
    assert!(other.kept_yours.is_empty());
    assert_eq!(other.study, None);
}

#[test]
fn a_kind_of_study_the_record_already_has_is_not_reported_as_new() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = article(&b);
    // Imported with a kind of study the list does not know ("RCT"): the
    // model is asked, but the record keeps its own.
    let (_, csl) = b
        .canvas_elements(&id)
        .unwrap()
        .into_iter()
        .map(|e| (e.id, e.json))
        .find(|(k, _)| k == qn_core::CSL_ELEMENT)
        .unwrap();
    let mut csl: serde_json::Value = serde_json::from_str(&csl).unwrap();
    csl[qn_core::STUDY_KEY] = "RCT".into();
    b.canvas_put(&id, qn_core::CSL_ELEMENT, &csl.to_string())
        .unwrap();
    assert_eq!(b.reference_get(&id).unwrap().unwrap().study, None);
    b.use_llm(Arc::new(ScriptedReplies::new(&[
        r#"{"study_type": "intervention"}"#,
        PICOT,
    ])));
    let out = b.summary_make_as(&id, None, None).unwrap();
    assert_eq!(out.summary.outline, "picot");
    assert_eq!(out.study, None);
}

#[test]
fn what_is_missing_is_said_before_the_model_is_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(Never));

    let plain = b.create_note(None, "doc").unwrap();
    assert_eq!(
        b.summary_make_as(&plain.id, None, None).unwrap_err().code,
        "reference_none"
    );
    let id = article(&b);
    assert_eq!(
        b.summary_make_as(&id, Some("pico"), None).unwrap_err().code,
        "invalid_input"
    );
    assert_eq!(
        b.summary_correct(&id, "population", "x").unwrap_err().code,
        "summary_none"
    );
    let scan = reference_note(&b, "scan.pdf", &pages_pdf(&[&[]]));
    assert_eq!(
        b.summary_make_as(&scan, Some("omrc"), None)
            .unwrap_err()
            .code,
        "summary_no_text"
    );
    b.trash_note(&id).unwrap();
    assert_eq!(
        b.summary_make_as(&id, None, None).unwrap_err().code,
        "tools_in_trash"
    );
}

#[test]
fn a_reply_that_is_not_a_summary_twice_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = article(&b);
    b.use_llm(Arc::new(ScriptedLlm::new(
        "Here is a summary of the article.",
    )));
    assert_eq!(
        b.summary_make_as(&id, Some("picot"), None)
            .unwrap_err()
            .code,
        "summary_failed"
    );
    assert_eq!(b.summary_get(&id).unwrap(), None);
}

#[test]
fn a_summary_waits_for_no_one_and_a_note_sent_to_the_trash_meanwhile_is_not_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = article(&b);
    let (go, wait) = std::sync::mpsc::channel();
    let (started, asked) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Held(Mutex::new(Some(wait)), started, PICOT)));
    let reading = {
        let b = Arc::clone(&b);
        let id = id.clone();
        std::thread::spawn(move || b.summary_make_as(&id, Some("picot"), None))
    };
    asked.recv().unwrap();
    assert_eq!(
        b.reference_read_as(&id, None).unwrap_err().code,
        "model_busy_summarizing"
    );
    b.trash_note(&id).unwrap();
    go.send(()).unwrap();
    assert_eq!(reading.join().unwrap().unwrap_err().code, "tools_in_trash");
    assert_eq!(b.summary_get(&id).unwrap(), None);
}
