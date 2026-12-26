//! Helpers shared by the window-command tests: a vault to work in and
//! scripted models in place of llama-server.
//!
//! Each test file is its own crate and takes only the part it needs, so
//! the rest goes unused there.
#![allow(dead_code, reason = "each test file uses a part of these helpers")]

use std::ops::ControlFlow;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use qn_ask::doi_lookup::{LookupProblem, Service};
use qn_core::{KdfParams, PdfAdded};
use qn_engine_client::EngineClient;
use quark_notes_desktop::ask::BoardShape;
use quark_notes_desktop::backend::{Backend, engine_path};
use quark_notes_desktop::idle::IdleClock;
use quark_notes_desktop::msg::Msg;
use quark_notes_desktop::voice::{Block, Capture, Microphone};

/// `at` moved on by `d` on both clocks, for the tests of waits.
pub fn after(at: IdleClock, d: Duration) -> IdleClock {
    IdleClock {
        steady: at.steady + d,
        wall_ms: at.wall_ms + i64::try_from(d.as_millis()).unwrap(),
    }
}

/// The vault password of every test.
pub const PW: &str = "pão de queijo às três da tarde";

/// How long a step of a test waits for the other side before it fails
/// and says which signal never came, rather than hanging the whole run.
pub const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A backend on `vault`, with the real engine and fast key stretching; no
/// vault is made yet.
pub fn new_backend(vault: &std::path::Path) -> Arc<Backend> {
    Arc::new(Backend::new(
        vault,
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ))
}

/// A backend with a vault made, its words typed back, and open in
/// `dir/vault`, its models looked for in `dir/modelos`.
pub fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = new_backend(&dir.join("vault"));
    b.set_models_dir(dir.join("modelos"));
    let words = b.create(PW).unwrap();
    b.check_words(&words.join(" ")).unwrap();
    b
}

/// A text note holding `text`, marked sensitive when `marked`: its id.
pub fn text_note(b: &Backend, text: &str, marked: bool) -> String {
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, text).unwrap();
    if marked {
        b.note_sensitive_set(&n.id, true).unwrap();
    }
    n.id
}

/// A sensitive note ("Prontuário") and an open one ("Pauta"): their ids.
pub fn secret_and_open(b: &Backend) -> (String, String) {
    (
        text_note(b, "# Prontuário\n\nSilva.", true),
        text_note(b, "# Pauta\n\nitem 1", false),
    )
}

/// A folder named "Pacientes", marked sensitive: its id.
pub fn marked_folder(b: &Backend) -> String {
    let folder = b.create_folder("Pacientes", None).unwrap();
    b.folder_sensitive_set(&folder.id, true).unwrap();
    folder.id
}

/// A new, empty board in the vault of `b`: the note "Organizar" arranges.
pub fn board(b: &Backend) -> String {
    b.create_note(None, "canvas").unwrap().id
}

/// The two boxes the board tests hand the model.
pub fn shapes() -> Vec<BoardShape> {
    vec![
        BoardShape {
            kind: "box".into(),
            label: "Coleta".into(),
        },
        BoardShape {
            kind: "box".into(),
            label: "Análise".into(),
        },
    ]
}

/// The note made for `bytes`, named after `name`.
pub fn reference_note(b: &Backend, name: &str, bytes: &[u8]) -> String {
    match b.add_pdf(None, name, bytes).unwrap() {
        PdfAdded::Kept { note, .. } => note.id,
        other => panic!("expected Kept, got {other:?}"),
    }
}

/// A PDF with one page for each entry of `pages`, in Helvetica 12 (`F1`),
/// each page drawn by the operations that `draw` makes of its entry.
pub fn pdf_of<T>(pages: &[T], draw: impl Fn(&T) -> Vec<Operation>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let tree = doc.new_object_id();
    let helvetica: Dictionary = [
        ("Type", "Font"),
        ("Subtype", "Type1"),
        ("BaseFont", "Helvetica"),
    ]
    .into_iter()
    .map(|(k, v)| (k, Object::Name(v.into())))
    .collect();
    let font = doc.add_object(helvetica);
    let a4: Vec<Object> = [0, 0, 595, 842].into_iter().map(Object::from).collect();
    let kids: Vec<Object> = pages
        .iter()
        .map(|page| {
            let bytes = Content {
                operations: draw(page),
            }
            .encode()
            .unwrap();
            let contents = doc.add_object(Stream::new(Dictionary::new(), bytes));
            let mut leaf = Dictionary::new();
            leaf.set("Type", "Page");
            leaf.set("Parent", tree);
            leaf.set("Contents", contents);
            leaf.set("MediaBox", a4.clone());
            doc.add_object(leaf).into()
        })
        .collect();
    let mut node = Dictionary::new();
    node.set("Type", "Pages");
    node.set("Kids", kids.clone());
    node.set("Count", kids.len() as i64);
    node.set(
        "Resources",
        dictionary! { "Font" => dictionary! { "F1" => font } },
    );
    doc.objects.insert(tree, node.into());
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    doc.trailer.set("Root", root);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// A PDF with one page for each entry of `pages`, each page printing its
/// lines from the top left, one under the other.
pub fn pages_pdf(pages: &[&[&str]]) -> Vec<u8> {
    pdf_of(pages, |lines| {
        let start = [
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
        ];
        let each = lines.iter().flat_map(|line| {
            [
                Operation::new("Tj", vec![Object::string_literal(*line)]),
                Operation::new("Td", vec![0.into(), (-16).into()]),
            ]
        });
        start
            .into_iter()
            .chain(each)
            .chain([Operation::new("ET", vec![])])
            .collect()
    })
}

/// A test model made of one function, called with the message, the sink
/// and `keep_going` as [`qn_ask::Llm::complete`] is. A long reply is
/// answered the same way and ends whole ([`qn_ask::long_reply_is_whole`]),
/// so each test model is only what it does, not the trait's signatures
/// written out once more.
pub struct Model<F>(F);

/// Where a reply's text goes, as [`qn_ask::Llm::complete`] takes it.
pub type Sink<'a> = &'a mut dyn FnMut(&str) -> ControlFlow<()>;

/// What a [`Model`] is made of: a function of the message, the sink and
/// `keep_going`, safe to share between threads.
pub trait Answer:
    Fn(&str, &mut dyn FnMut(&str) -> ControlFlow<()>, &dyn Fn() -> bool) -> qn_ask::Result<()>
    + Send
    + Sync
{
}

impl<F> Answer for F where
    F: Fn(&str, &mut dyn FnMut(&str) -> ControlFlow<()>, &dyn Fn() -> bool) -> qn_ask::Result<()>
        + Send
        + Sync
{
}

/// Wraps `answer` as a [`Model`]; the bound gives the closure its types.
pub fn model<F: Answer>(answer: F) -> Model<F> {
    Model(answer)
}

impl<F: Answer> qn_ask::Llm for Model<F> {
    fn complete(
        &self,
        _system: &str,
        user: &str,
        sink: Sink<'_>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        (self.0)(user, sink, keep_going)
    }

    qn_ask::long_reply_is_whole!();
}

/// A model that must not be asked: any call fails the test.
pub fn never() -> impl qn_ask::Llm {
    model(|_, _, _| panic!("the model was asked"))
}

/// A model that says it started on `started`, holds the job until `go`
/// hears from the test (or the test drops its end), then answers `reply`.
pub fn held(go: Receiver<()>, started: Sender<()>, reply: &'static str) -> impl qn_ask::Llm {
    let go = Mutex::new(Some(go));
    model(move |_, sink, _| {
        let _ = started.send(());
        if let Some(rx) = go.lock().unwrap().take() {
            let _ = rx.recv();
        }
        let _ = sink(reply);
        Ok(())
    })
}

/// Answers each call with the next reply in `list`.
pub fn replies(list: Vec<&'static str>) -> impl qn_ask::Llm {
    let left = Mutex::new(list);
    model(move |_, sink, _| {
        let reply = left.lock().unwrap().remove(0);
        let _ = sink(reply);
        Ok(())
    })
}

/// Puts in place of the model one that says it started, waits for "go"
/// (once the test drops its end, it waits no more), then answers `reply`
/// unless told to stop. The first end hears when a job reaches it, the
/// second says "go".
pub fn waiting(b: &Backend, reply: &'static str) -> (Receiver<()>, Sender<()>) {
    let (started, on_start) = channel();
    let (go, on_go) = channel();
    let on_go = Mutex::new(on_go);
    b.use_llm(Arc::new(model(move |_, sink, keep_going| {
        let _ = started.send(());
        if let Err(RecvTimeoutError::Timeout) = on_go.lock().unwrap().recv_timeout(WAIT) {
            panic!("the test never said go to the model");
        }
        if !keep_going() || sink(reply).is_break() {
            return Err(qn_ask::AskError::Cancelled);
        }
        Ok(())
    })));
    (on_start, go)
}

/// What the registries (Crossref, OpenAlex, PubMed) were asked, in order.
pub type Asked = Arc<Mutex<Vec<(Service, String)>>>;

/// Answers lookups with `answer` and writes down each one.
pub fn finder(b: &Backend, answer: Result<qn_cite::Reference, LookupProblem>) -> Asked {
    let asked: Asked = Arc::default();
    let log = Arc::clone(&asked);
    b.use_finder(move |service, id| {
        log.lock().unwrap().push((service, id.to_owned()));
        answer.clone()
    });
    asked
}

/// Each way a lookup can bring nothing, with the message code the window gets.
pub fn lookup_failures() -> [(LookupProblem, &'static str); 4] {
    [
        (LookupProblem::Unreachable, "reference_lookup_unreachable"),
        (LookupProblem::NotFound, "reference_lookup_not_found"),
        (LookupProblem::Busy, "reference_lookup_busy"),
        (LookupProblem::Unreadable, "reference_lookup_unreadable"),
    ]
}

/// `seconds` of a 440 Hz tone at `rate`, as someone talking.
pub fn tone(seconds: f32, rate: u32) -> Vec<f32> {
    let n = (seconds * rate as f32) as usize;
    (0..n)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin())
        .collect()
}

/// The sample rate of the recorded "microphones" of the voice and meeting tests.
pub const RATE: u32 = 48_000;

/// Plays a fixed recording into the belt, in 10 ms blocks, as a sound card
/// would. The belt stays open until the capture is dropped.
pub struct RecordedMic(pub Vec<f32>);

/// A device that plays its recording and then reports an error, as a
/// microphone pulled out mid-meeting.
pub struct FailingMic(pub Vec<f32>);

/// The capture both test devices hand back: it keeps the belt open and
/// reports `fault`, if any, as the device's trouble.
struct RecordedCapture {
    _belt: Sender<Block>,
    fault: Option<Msg>,
}

impl Capture for RecordedCapture {
    fn rate(&self) -> u32 {
        RATE
    }

    fn trouble(&self) -> Option<Msg> {
        self.fault.clone()
    }
}

/// Sends `sound` into the belt in 10 ms blocks and returns the capture
/// that keeps it open, reporting `fault` as its trouble.
fn play(sound: &[f32], belt: Sender<Block>, fault: Option<Msg>) -> Result<Box<dyn Capture>, Msg> {
    for block in sound.chunks(RATE as usize / 100) {
        belt.send(Block::now(block.to_vec()))
            .map_err(Msg::internal)?;
    }
    Ok(Box::new(RecordedCapture { _belt: belt, fault }))
}

impl Microphone for RecordedMic {
    fn open(&self, belt: Sender<Block>) -> Result<Box<dyn Capture>, Msg> {
        play(&self.0, belt, None)
    }
}

impl Microphone for FailingMic {
    fn open(&self, belt: Sender<Block>) -> Result<Box<dyn Capture>, Msg> {
        let fault = Msg::new("system_sound_stream_failed").with("detail", "device unplugged");
        play(&self.0, belt, Some(fault))
    }
}

/// A microphone that never opens, as when the computer has none.
pub struct BrokenMic;

impl Microphone for BrokenMic {
    fn open(&self, _: Sender<Block>) -> Result<Box<dyn Capture>, Msg> {
        Err(Msg::new("mic_none"))
    }
}

/// The text of the one file in `dir`.
pub fn only_file(dir: &std::path::Path) -> String {
    let files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    std::fs::read_to_string(&files[0]).unwrap()
}

/// The access diary of `b`, oldest first, each line as `pick` takes it.
pub fn diary_of<T>(
    b: &Backend,
    pick: impl Fn(quark_notes_desktop::sensitive::AccessLineDto) -> T,
) -> Vec<T> {
    let mut lines: Vec<T> = b
        .access_log(None, 100)
        .unwrap()
        .into_iter()
        .map(pick)
        .collect();
    lines.reverse();
    lines
}
