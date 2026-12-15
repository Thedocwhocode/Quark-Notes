//! The isolated PDF reader (phase 14, deliverable 5b), which also typesets
//! the thesis PDF (phase 17, deliverable 2).
//!
//! A PDF imported from disk may have been made by anyone, and reading it
//! means parsing a format built for printers, full of compressed streams
//! and cross references. The readers in [`qn_cite`] are bounded and catch
//! their own panics, but a file built to exhaust memory or to loop for a
//! long time would still do it inside the app, taking the open notes with
//! it. So the same readers run here in a child process, like a lab
//! glovebox: the file goes in through the gloves (the child's stdin), the
//! answer comes out the same way (its stdout), and whatever goes wrong
//! inside stays inside.
//!
//! - The app calls [`serve_if_asked`] first thing in `main`: started with
//!   [`HELPER_FLAG`], the same program becomes the reader, answers one
//!   request and exits.
//! - At startup the app also calls [`use_helper`] with its own path. From
//!   then on [`try_read_pdf`], [`first_pages_texts`], [`first_pages_text`],
//!   [`first_pages_pdf`], [`clean_pdf`] and [`typeset`] start a reader for
//!   each call. Without it (tests, tools), they run in process, as before.
//! - [`typeset`] lays out a thesis written in Typst with the fonts found on
//!   the computer: the source is the app's own, but the font files are not,
//!   and a font parser is as exposed as a PDF parser, so they are read only
//!   in here, under larger memory and time limits (see `tipo`).
//! - What holds depends on the platform:
//!   - Linux: before it reads a byte of the file, the reader caps its
//!     memory and CPU time, writes no file, opens no new file, starts no
//!     process and cannot be attached to; once the file is in and before it
//!     is parsed, it locks itself with seccomp, and with Landlock where the
//!     kernel has it (see `tranca`).
//!   - macOS and the BSDs: the file, open-file and CPU limits. The memory
//!     limit is asked for but not counted on: depending on the version,
//!     macOS may refuse it or not enforce it, and it is untested on a Mac.
//!   - Windows: only the separate process.
//!
//!   On every platform the app kills a reader after a wall clock limit.
//! - Any failure (a crash, the limits, garbage or too much in reply) gives
//!   the same answer as a file that will not parse: empty details, no
//!   text, no copy. It never falls back to reading in process. The `try_`
//!   functions tell the two apart, for callers that should try again later
//!   rather than keep an empty answer.
//!
//! The reader cannot reach the app's memory, but what it hands back is
//! believed: a mistake in the parser's logic, or a reader taken over by a
//! flaw in it, could hand back a copy that is not clean, or wrong details
//! and text. The workspace forbids unsafe code only in its own crates; the
//! parsing dependencies (lopdf, encoding_rs) are outside that rule, so such
//! a flaw could be in them, in the logic or in the compiler. On Linux the
//! kernel locks leave a taken-over reader nothing else to do meanwhile.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use qn_cite::{DoiSource, PdfDetails};
use serde_json::{Value, json};
use zeroize::Zeroizing;

mod pagina;
mod tipo;

pub use pagina::PagePicture;
#[cfg(target_os = "linux")]
mod tranca;

/// The first argument that turns the program into the reader.
pub const HELPER_FLAG: &str = "--qn-leitor-pdf";

/// What a request starts with, so a reader started by mistake (or by
/// someone else) with garbage on its stdin answers nothing.
const REQUEST_MAGIC: &[u8; 4] = b"QNL1";
/// What a reply starts with.
const REPLY_MAGIC: &[u8; 4] = b"QNR1";
/// Request header: magic, operation, pages, max characters, memory limit,
/// CPU limit, file length.
const HEADER_LEN: usize = 4 + 1 + 4 + 8 + 8 + 4 + 8;
/// Reply header: magic, status (0 nothing, 1 a value), payload length.
const REPLY_HEADER_LEN: usize = 4 + 1 + 8;
/// The largest file a reader takes.
const MAX_INPUT: u64 = 2 * 1024 * 1024 * 1024;
/// Memory a reader gets before counting the file.
const BASE_MEMORY: u64 = 1024 * 1024 * 1024;
/// Memory a reader gets for each byte of the file (the file itself, the
/// parsed objects, the inflated streams, the copy being written).
const MEMORY_PER_BYTE: u64 = 8;
/// The most memory any reader gets.
const MAX_MEMORY: u64 = 8 * 1024 * 1024 * 1024;
/// CPU seconds a reader gets.
const CPU_SECS: u32 = 30;
/// Wall clock time a reader gets before the app kills it.
const WALL: Duration = Duration::from_secs(60);
/// How often the app looks whether the reader is done.
const POLL: Duration = Duration::from_millis(2);
/// The largest details reply (fields are cut at 1000 characters).
const MAX_DETAILS_REPLY: u64 = 4 * 1024 * 1024;
/// The largest text reply, whatever the characters asked for.
const MAX_TEXT_REPLY: u64 = 256 * 1024 * 1024;
/// The largest copy, whatever the file's size.
const MAX_COPY_REPLY: u64 = 2 * 1024 * 1024 * 1024;
/// The most bytes a typeset PDF may come back as.
const MAX_TYPESET_REPLY: u64 = 1024 * 1024 * 1024;
/// The memory a typesetter starts with: Typst holds the whole document,
/// its fonts and every laid-out page in memory at once.
const TYPESET_MEMORY: u64 = 2 * 1024 * 1024 * 1024;
/// CPU seconds and wall clock for a typesetter: a long thesis is laid out
/// in a few seconds, so these only stop a source that runs away.
const TYPESET_CPU_SECS: u32 = 120;
const TYPESET_WALL: Duration = Duration::from_secs(180);
/// The most font files one request may carry.
const MAX_FONTS: u32 = 256;
/// The largest side a page may be drawn at: the picture checker downstream
/// takes nothing larger.
pub const MAX_DRAW_SIDE: u32 = 4096;

/// The reader the free functions use, once the app has named one.
static INSTALLED: OnceLock<Reader> = OnceLock::new();

/// What a reader is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// [`qn_cite::read_pdf`].
    Details = 1,
    /// [`qn_cite::first_pages_texts`].
    Texts = 2,
    /// [`qn_cite::first_pages_pdf`].
    Pages = 3,
    /// [`typeset`]: Typst source and fonts in, PDF out.
    Typeset = 4,
    /// [`try_figure_pages`]: which of the first pages have a figure.
    Figures = 5,
    /// [`try_draw_page`]: one page drawn as a picture.
    Draw = 6,
}

impl Op {
    /// The operation a request byte names, if any.
    fn from_byte(byte: u8) -> Option<Op> {
        match byte {
            1 => Some(Op::Details),
            2 => Some(Op::Texts),
            3 => Some(Op::Pages),
            4 => Some(Op::Typeset),
            5 => Some(Op::Figures),
            6 => Some(Op::Draw),
            _ => None,
        }
    }
}

/// How much a reader may use: memory (bytes of address space) and CPU
/// seconds, which it sets on itself on Unix, and wall clock time, after
/// which the app kills it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub memory: u64,
    pub cpu_secs: u32,
    pub wall: Duration,
}

impl Limits {
    /// The usual limits for a file of `len` bytes: a base plus a share for
    /// each byte, never more than [`MAX_MEMORY`].
    pub fn for_input(len: usize) -> Limits {
        let share = (len as u64).saturating_mul(MEMORY_PER_BYTE);
        Limits {
            memory: BASE_MEMORY.saturating_add(share).min(MAX_MEMORY),
            cpu_secs: CPU_SECS,
            wall: WALL,
        }
    }

    /// The usual limits for typesetting a request of `len` bytes (source
    /// and fonts): more memory and time than reading a PDF takes.
    pub fn for_typesetting(len: usize) -> Limits {
        let share = (len as u64).saturating_mul(MEMORY_PER_BYTE);
        Limits {
            memory: TYPESET_MEMORY.saturating_add(share).min(MAX_MEMORY),
            cpu_secs: TYPESET_CPU_SECS,
            wall: TYPESET_WALL,
        }
    }
}

/// A typeset document: the PDF, and whether a font file handed in gave
/// an upright regular face (when none did, the text is in the app's own
/// font, and the app says so).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typeset {
    /// The PDF file.
    pub pdf: Vec<u8>,
    /// Whether a font handed in parsed into a regular, upright face.
    pub regular_font: bool,
}

/// Why typesetting gave no PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypesetError {
    /// The typesetter failed: it crashed, ran out of memory or time, or
    /// answered garbage. Nothing is known about the source.
    Failed,
    /// Typst refused the source; the text is its first error messages.
    Refused(String),
}

/// A way to start readers: the program to run (started with
/// [`HELPER_FLAG`]) and, for tests, limits other than the usual ones.
#[derive(Clone, Debug)]
pub struct Reader {
    program: PathBuf,
    limits: Option<Limits>,
}

impl Reader {
    /// Readers started from `program`, with the usual limits.
    pub fn new(program: PathBuf) -> Reader {
        Reader {
            program,
            limits: None,
        }
    }

    /// The same readers with `limits` for every file.
    pub fn with_limits(mut self, limits: Limits) -> Reader {
        self.limits = Some(limits);
        self
    }

    /// [`qn_cite::read_pdf`] in a reader: empty details if it fails.
    pub fn read_pdf(&self, bytes: &[u8]) -> PdfDetails {
        self.try_read_pdf(bytes).unwrap_or_default()
    }

    /// [`qn_cite::read_pdf`] in a reader, telling a failed reader (`None`)
    /// apart from a file that has nothing to read (empty details), so a
    /// caller can try again later instead of keeping "no DOI" for good.
    pub fn try_read_pdf(&self, bytes: &[u8]) -> Option<PdfDetails> {
        self.ask(Op::Details, bytes, 0, 0, MAX_DETAILS_REPLY)
            .and_then(|payload| details_from_json(&payload?))
    }

    /// [`qn_cite::first_pages_texts`] in a reader: no pages if it fails.
    pub fn first_pages_texts(
        &self,
        bytes: &[u8],
        pages: u32,
        max_chars: usize,
    ) -> Vec<(u32, String)> {
        self.try_first_pages_texts(bytes, pages, max_chars)
            .unwrap_or_default()
    }

    /// [`qn_cite::first_pages_texts`] in a reader, with `None` for a failed
    /// reader, apart from a file with no text (an empty list).
    pub fn try_first_pages_texts(
        &self,
        bytes: &[u8],
        pages: u32,
        max_chars: usize,
    ) -> Option<Vec<(u32, String)>> {
        // A character may come back escaped as six bytes of JSON.
        let cap = (max_chars as u64)
            .saturating_mul(6)
            .saturating_add(1024 * 1024)
            .min(MAX_TEXT_REPLY);
        self.ask(Op::Texts, bytes, pages, max_chars, cap)
            .and_then(|payload| texts_from_json(&payload?, pages, max_chars))
    }

    /// [`qn_cite::first_pages_pdf`] in a reader: no copy if it fails.
    pub fn first_pages_pdf(&self, bytes: &[u8], pages: u32) -> Option<Vec<u8>> {
        // Objects packed in compressed object streams are written out one
        // by one, so a copy can be larger than the file.
        let cap = (bytes.len() as u64)
            .saturating_mul(4)
            .saturating_add(16 * 1024 * 1024)
            .min(MAX_COPY_REPLY);
        self.ask(Op::Pages, bytes, pages, 0, cap)?
            .map(|mut copy| std::mem::take(&mut *copy))
    }

    /// [`try_figure_pages`] in a reader: the pages, among the first
    /// `scan`, that have a figure, at most `most` of them; `None` for a
    /// failed reader, apart from a file with no figures (an empty list).
    pub fn try_figure_pages(&self, bytes: &[u8], scan: u32, most: u32) -> Option<Vec<u32>> {
        // A page number takes at most ten digits and a comma.
        let cap = u64::from(most).saturating_mul(11).saturating_add(16);
        self.ask(Op::Figures, bytes, scan, most as usize, cap)
            .and_then(|payload| figures_from_json(&payload?, scan, most))
    }

    /// [`try_draw_page`] in a reader: page `number` with its longest side
    /// at most `side` pixels; `None` for a failed reader (or a reply that
    /// does not hold together), `Some(None)` for a page that could not be
    /// drawn.
    pub fn try_draw_page(
        &self,
        bytes: &[u8],
        number: u32,
        side: u32,
    ) -> Option<Option<PagePicture>> {
        let side = side.min(MAX_DRAW_SIDE);
        let cap = u64::from(side) * u64::from(side) * 3 + 8;
        match self.ask(Op::Draw, bytes, number, side as usize, cap)? {
            Some(payload) => picture_from_reply(payload, side).map(Some),
            None => Some(None),
        }
    }

    /// [`typeset`] in a typesetter, under the typesetting limits (or the
    /// ones given with [`Reader::with_limits`]).
    pub fn typeset(&self, source: &str, fonts: &[Vec<u8>]) -> Result<Typeset, TypesetError> {
        let job = encode_job(source, fonts).ok_or(TypesetError::Failed)?;
        let reader = match self.limits {
            Some(_) => self.clone(),
            None => self.clone().with_limits(Limits::for_typesetting(job.len())),
        };
        let mut payload = reader
            .ask(Op::Typeset, &job, 0, 0, MAX_TYPESET_REPLY)
            .flatten()
            .ok_or(TypesetError::Failed)?;
        decode_typeset_reply(std::mem::take(&mut *payload))
    }

    /// Starts a reader, hands it the request and `bytes`, and gives back
    /// its reply: `None` if anything failed, `Some(None)` if the reader
    /// had nothing to give, `Some(Some(payload))` otherwise. A reply over
    /// `cap` bytes counts as a failure. The reply is read into memory that
    /// is wiped when it is dropped (a drawn page is the person's own
    /// document); a caller that keeps a plain copy takes it out.
    fn ask(
        &self,
        op: Op,
        bytes: &[u8],
        pages: u32,
        max_chars: usize,
        cap: u64,
    ) -> Option<Option<Zeroizing<Vec<u8>>>> {
        if bytes.len() as u64 > MAX_INPUT {
            return None;
        }
        let limits = self
            .limits
            .unwrap_or_else(|| Limits::for_input(bytes.len()));
        let header = request_header(op, pages, max_chars, &limits, bytes.len());
        let mut child = self.start()?;
        let mut stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (status, reply) = std::thread::scope(|scope| {
            // The file goes in on one thread and the reply comes out on
            // another, so neither waits on a full pipe. A reader that stops
            // early makes the write fail, which is fine: its reply says why.
            scope.spawn(move || {
                let _ = stdin
                    .write_all(&header)
                    .and_then(|()| stdin.write_all(bytes));
            });
            let reading = scope.spawn(move || {
                read_wiped(stdout, cap.saturating_add(REPLY_HEADER_LEN as u64 + 1)).ok()
            });
            let status = wait_or_kill(&mut child, limits.wall);
            (status, reading.join().ok().flatten())
        });
        if !status? {
            return None;
        }
        parse_reply(reply?, cap)
    }

    /// Starts the program as a reader: an empty environment (but for what
    /// the system needs to load the program), a folder
    /// where it can write nothing, its stdin and stdout piped and its
    /// stderr thrown away.
    fn start(&self) -> Option<Child> {
        let mut command = Command::new(&self.program);
        command
            .arg(HELPER_FLAG)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        command.current_dir("/");
        // An AppImage finds the libraries it carries through this variable;
        // without it the reader would not even start. It names folders the
        // app itself already loads from.
        #[cfg(target_os = "linux")]
        if let Some(path) = std::env::var_os("LD_LIBRARY_PATH") {
            command.env("LD_LIBRARY_PATH", path);
        }
        #[cfg(windows)]
        {
            // Windows needs this to load its own libraries. The working
            // folder is the system one, which a user cannot write to: the
            // working folder is searched for libraries, so one anyone can
            // write to (like the temporary folder) could plant code in the
            // reader.
            if let Some(root) = std::env::var_os("SystemRoot") {
                command.current_dir(std::path::Path::new(&root).join("System32"));
                command.env("SystemRoot", root);
            }
        }
        command.spawn().ok()
    }
}

/// Waits for `child` until `wall` has passed, then kills it. True when it
/// ended on its own and well and the app saw it end before `wall` was up;
/// `None` when it could not even be waited on.
///
/// The end must be seen in time, not only happen in time: an app thread
/// kept from running (a busy machine) could otherwise find, long after the
/// limit, a reader that had already finished, and take its reply as if the
/// limit held. The waits are cut at the limit, so a reader that ends before
/// it is seen before it, but for the last poll's few milliseconds.
fn wait_or_kill(child: &mut Child, wall: Duration) -> Option<bool> {
    let deadline = Instant::now() + wall;
    loop {
        // The time is read after `try_wait` answers, never before: a thread
        // paused between the two (CodeRabbit on PR 99) would otherwise date a
        // late finish, or a late "still running", too early.
        let status = child.try_wait();
        let now = Instant::now();
        match status {
            Ok(Some(status)) => return Some(status.success() && now < deadline),
            Ok(None) if now < deadline => std::thread::sleep(POLL.min(deadline - now)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Some(false);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The request header for `op` on a file of `len` bytes.
fn request_header(op: Op, pages: u32, max_chars: usize, limits: &Limits, len: usize) -> Vec<u8> {
    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(REQUEST_MAGIC);
    header.push(op as u8);
    header.extend_from_slice(&pages.to_le_bytes());
    header.extend_from_slice(&(max_chars as u64).to_le_bytes());
    header.extend_from_slice(&limits.memory.to_le_bytes());
    header.extend_from_slice(&limits.cpu_secs.to_le_bytes());
    header.extend_from_slice(&(len as u64).to_le_bytes());
    header
}

/// Reads `from` to its end, at most `limit` bytes, into memory that is
/// wiped when dropped. When the buffer must grow, the bigger one is a new
/// wiped buffer and the old one is wiped as it goes, so no piece of what
/// was read is left behind in freed memory (as `read_to_end` would leave).
fn read_wiped(from: impl Read, limit: u64) -> std::io::Result<Zeroizing<Vec<u8>>> {
    const CHUNK: usize = 64 * 1024;
    let mut from = from.take(limit);
    let mut read = Zeroizing::new(Vec::with_capacity(CHUNK));
    let mut chunk = Zeroizing::new(vec![0u8; CHUNK]);
    loop {
        let n = match from.read(&mut chunk) {
            Ok(0) => return Ok(read),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if read.len() + n > read.capacity() {
            let room = read.capacity().saturating_mul(2).max(read.len() + n);
            let mut bigger = Zeroizing::new(Vec::with_capacity(room));
            bigger.extend_from_slice(&read);
            read = bigger;
        }
        read.extend_from_slice(&chunk[..n]);
    }
}

/// A reader's reply, checked: its magic, a known status, a payload of
/// exactly the length it says and at most `cap` bytes. The payload is the
/// reply itself with the header taken off, in the same wiped memory.
fn parse_reply(mut reply: Zeroizing<Vec<u8>>, cap: u64) -> Option<Option<Zeroizing<Vec<u8>>>> {
    let (header, payload) = reply.split_at_checked(REPLY_HEADER_LEN)?;
    if &header[..4] != REPLY_MAGIC {
        return None;
    }
    let len = u64::from_le_bytes(header[5..13].try_into().ok()?);
    if len > cap || len != payload.len() as u64 {
        return None;
    }
    let (status, empty) = (header[4], payload.is_empty());
    match status {
        0 if empty => Some(None),
        1 => {
            reply.drain(..REPLY_HEADER_LEN);
            Some(Some(reply))
        }
        _ => None,
    }
}

/// Details as the reader writes them: the reference as a CSL item, then
/// where the DOI came from, the printed DOI and whether it is encrypted.
fn details_to_json(details: &PdfDetails) -> Vec<u8> {
    json!({
        "csl": qn_cite::to_csl_item(&details.reference),
        "metadata_doi": details.doi_source == Some(DoiSource::Metadata),
        "printed_doi": details.printed_doi,
        "encrypted": details.encrypted,
    })
    .to_string()
    .into_bytes()
}

/// Details read back from [`details_to_json`]; `None` for anything else.
/// The DOI comes back exactly as the reader read it: reading the CSL item
/// would clean it a second time (a `%25` in it would turn into `%`).
fn details_from_json(payload: &[u8]) -> Option<PdfDetails> {
    let value: Value = serde_json::from_slice(payload).ok()?;
    let csl = value.get("csl")?.as_str()?;
    let mut reference = qn_cite::from_csl_json(csl).ok()?.into_iter().next()?;
    let item: Value = serde_json::from_str(csl).ok()?;
    reference.doi = match item.get("DOI") {
        None => String::new(),
        Some(Value::String(doi)) => doi.clone(),
        Some(_) => return None,
    };
    let printed_doi = match value.get("printed_doi")? {
        Value::Null => None,
        Value::String(doi) => Some(doi.clone()),
        _ => return None,
    };
    Some(PdfDetails {
        reference,
        doi_source: value
            .get("metadata_doi")?
            .as_bool()?
            .then_some(DoiSource::Metadata),
        printed_doi,
        encrypted: value.get("encrypted")?.as_bool()?,
    })
}

/// Page texts as the reader writes them: `[[page, text], ...]`.
fn texts_to_json(texts: &[(u32, String)]) -> Vec<u8> {
    Value::Array(
        texts
            .iter()
            .map(|(page, text)| json!([page, text]))
            .collect(),
    )
    .to_string()
    .into_bytes()
}

/// Page texts read back from [`texts_to_json`], held to what was asked:
/// pages from 1 to `pages`, rising, `max_chars` characters in all.
fn texts_from_json(payload: &[u8], pages: u32, max_chars: usize) -> Option<Vec<(u32, String)>> {
    let value: Value = serde_json::from_slice(payload).ok()?;
    let mut texts = Vec::new();
    let mut chars = 0usize;
    let mut last = 0u32;
    for item in value.as_array()? {
        let page = u32::try_from(item.get(0)?.as_u64()?).ok()?;
        let text = item.get(1)?.as_str()?;
        chars = chars.checked_add(text.chars().count())?;
        if page <= last || page > pages || chars > max_chars || item.as_array()?.len() != 2 {
            return None;
        }
        last = page;
        texts.push((page, text.to_string()));
    }
    Some(texts)
}

/// The figure pages as a reply: a JSON array of page numbers.
fn figures_to_json(pages: &[u32]) -> Vec<u8> {
    json!(pages).to_string().into_bytes()
}

/// The figure pages back from a reply, checked: page numbers from 1 up to
/// `scan`, rising, at most `most` of them; `None` for anything else.
fn figures_from_json(payload: &[u8], scan: u32, most: u32) -> Option<Vec<u32>> {
    let pages: Vec<u32> = serde_json::from_slice(payload).ok()?;
    let rising = pages.windows(2).all(|pair| pair[0] < pair[1]);
    let in_range = pages.iter().all(|&page| (1..=scan).contains(&page));
    (rising && in_range && pages.len() <= most as usize).then_some(pages)
}

/// A drawn page as a reply: width and height (little-endian `u32`s), then
/// the RGB pixels.
fn picture_to_reply(picture: &PagePicture) -> Vec<u8> {
    let mut reply = Vec::with_capacity(8 + picture.rgb.len());
    reply.extend_from_slice(&picture.width.to_le_bytes());
    reply.extend_from_slice(&picture.height.to_le_bytes());
    reply.extend_from_slice(&picture.rgb);
    reply
}

/// A drawn page back from a reply, checked: both sides from 1 to `side`
/// and exactly three bytes for each pixel; `None` for anything else. The
/// pixels stay in the reply's wiped memory, with the sides taken off.
fn picture_from_reply(mut payload: Zeroizing<Vec<u8>>, side: u32) -> Option<PagePicture> {
    let (width, rest) = payload.split_first_chunk::<4>()?;
    let (height, rgb) = rest.split_first_chunk::<4>()?;
    let (width, height) = (u32::from_le_bytes(*width), u32::from_le_bytes(*height));
    // The sides are checked before anything is worked out from them, and
    // the size is worked out without overflowing whatever they are.
    if !((1..=side).contains(&width) && (1..=side).contains(&height)) {
        return None;
    }
    let size = u64::from(width)
        .checked_mul(u64::from(height))?
        .checked_mul(3)?;
    if usize::try_from(size).ok()? != rgb.len() {
        return None;
    }
    payload.drain(..8);
    Some(PagePicture {
        width,
        height,
        rgb: payload,
    })
}

/// Becomes the reader when the program was started with [`HELPER_FLAG`]:
/// answers one request on stdin and exits. Returns at once otherwise.
/// Call it first thing in `main`, before anything opens a window, a file
/// or a socket.
pub fn serve_if_asked() {
    // The flag only chooses to answer one request on stdin, under the
    // limits and locks: whoever can start the program with it could already
    // read anything the program can, so it grants nothing.
    // nosemgrep: rust.lang.security.args-os.args-os
    if std::env::args_os().nth(1).as_deref() == Some(OsStr::new(HELPER_FLAG)) {
        std::process::exit(serve());
    }
}

/// The reader's side: limits itself, reads one request, answers it.
/// The exit code is 0 when it answered, 2 when the request was not one,
/// 3 when it could not limit or lock itself (and so read nothing).
fn serve() -> i32 {
    // Before the file: nothing written to disk, no new open files, no new
    // processes. Memory and CPU come with the request.
    if limit_self_early().is_err() {
        return 3;
    }
    // Not dumpable: an ordinary program of the same user cannot attach to
    // the reader or read its memory (the file, the copy) through /proc. A
    // process with CAP_SYS_PTRACE still can.
    #[cfg(target_os = "linux")]
    if nix::sys::prctl::set_dumpable(false).is_err() {
        return 3;
    }
    let mut stdin = std::io::stdin().lock();
    let mut header = [0u8; HEADER_LEN];
    if stdin.read_exact(&mut header).is_err() || &header[..4] != REQUEST_MAGIC {
        return 2;
    }
    let Some(op) = Op::from_byte(header[4]) else {
        return 2;
    };
    let (pages, max_chars, memory, cpu, len) = (
        u32_at(&header, 5),
        u64_at(&header, 9),
        u64_at(&header, 17),
        u32_at(&header, 25),
        u64_at(&header, 29),
    );
    if len > MAX_INPUT {
        return 2;
    }
    if limit_self(memory, cpu).is_err() {
        return 3;
    }
    let mut bytes = Vec::new();
    if stdin.take(len).read_to_end(&mut bytes).is_err() || bytes.len() as u64 != len {
        return 2;
    }
    // Typst lays out with rayon; its pool must be the calling thread alone
    // before the locks, which leave no way to start another.
    if op == Op::Typeset {
        tipo::one_thread();
    }
    // The whole file is in: from here on the reader needs no file, no
    // socket and no new process, so the kernel takes them all away.
    #[cfg(target_os = "linux")]
    if tranca::lock_down().is_err() {
        return 3;
    }
    let max_chars = usize::try_from(max_chars).unwrap_or(usize::MAX);
    // For the two page operations "max characters" carries the other
    // number: the most figure pages, or the side to draw at.
    let other = u32::try_from(max_chars).unwrap_or(u32::MAX);
    let payload = match op {
        Op::Figures => Some(figures_to_json(&pagina::figure_pages(
            std::mem::take(&mut bytes),
            pages,
            other,
        ))),
        Op::Draw => pagina::draw_page(std::mem::take(&mut bytes), pages, other.min(MAX_DRAW_SIDE))
            .map(|picture| picture_to_reply(&picture)),
        Op::Typeset => Some(typeset_reply(&bytes)),
        Op::Details => Some(details_to_json(&qn_cite::read_pdf(&bytes))),
        Op::Texts => Some(texts_to_json(&qn_cite::first_pages_texts(
            &bytes, pages, max_chars,
        ))),
        Op::Pages => qn_cite::first_pages_pdf(&bytes, pages),
    };
    drop(bytes);
    let mut reply = Vec::with_capacity(REPLY_HEADER_LEN + payload.as_ref().map_or(0, Vec::len));
    reply.extend_from_slice(REPLY_MAGIC);
    reply.push(u8::from(payload.is_some()));
    let payload = payload.unwrap_or_default();
    reply.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    reply.extend_from_slice(&payload);
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(&reply).and_then(|()| stdout.flush()) {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

/// The little-endian `u32` at `at` in the request header.
fn u32_at(header: &[u8; HEADER_LEN], at: usize) -> u32 {
    let mut bytes = [0u8; 4];
    bytes.copy_from_slice(&header[at..at + 4]);
    u32::from_le_bytes(bytes)
}

/// The little-endian `u64` at `at` in the request header.
fn u64_at(header: &[u8; HEADER_LEN], at: usize) -> u64 {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&header[at..at + 8]);
    u64::from_le_bytes(bytes)
}

/// The limits a reader sets before it reads the request: no file may grow
/// past zero bytes (a pipe is no file, so the reply still goes out), no
/// new file may be opened, no core dump, and on Linux no new process.
/// Lowering a limit never needs a privilege, so a refusal means something
/// is wrong: the reader then reads nothing (`Err`) rather than read
/// without the limit it was promised.
#[cfg(unix)]
fn limit_self_early() -> Result<(), nix::Error> {
    use nix::sys::resource::{Resource, setrlimit};
    setrlimit(Resource::RLIMIT_FSIZE, 0, 0)?;
    setrlimit(Resource::RLIMIT_CORE, 0, 0)?;
    // Only stdin, stdout and stderr stay open, plus one: the Landlock
    // ruleset is a file descriptor while it is being set (then seccomp
    // refuses every call that opens one).
    setrlimit(Resource::RLIMIT_NOFILE, 4, 4)?;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    setrlimit(Resource::RLIMIT_NPROC, 0, 0)?;
    Ok(())
}

/// No limits of the operating system's own on this platform: the app's
/// wall clock limit still holds.
#[cfg(not(unix))]
fn limit_self_early() -> Result<(), ()> {
    Ok(())
}

/// The limits that come with the request: address space and CPU seconds.
/// Past the CPU limit the kernel stops the reader; past the memory limit
/// an allocation fails and the reader aborts. A refused CPU limit, or a
/// refused memory limit on Linux, stops the reader (`Err`). macOS may
/// refuse the address-space limit or take it without enforcing it,
/// depending on the version, so there its result is not checked (a
/// refusal must not fail every read): on macOS no memory cap is assured,
/// and the CPU and wall clock limits are what end a runaway file.
#[cfg(unix)]
fn limit_self(memory: u64, cpu_secs: u32) -> Result<(), nix::Error> {
    use nix::sys::resource::{Resource, setrlimit};
    #[cfg(any(target_os = "linux", target_os = "android"))]
    setrlimit(Resource::RLIMIT_AS, memory, memory)?;
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    )))]
    let _ = setrlimit(Resource::RLIMIT_AS, memory, memory);
    setrlimit(
        Resource::RLIMIT_CPU,
        u64::from(cpu_secs),
        u64::from(cpu_secs),
    )
}

/// See the Unix version: here only the wall clock limit holds.
#[cfg(not(unix))]
fn limit_self(_memory: u64, _cpu_secs: u32) -> Result<(), ()> {
    Ok(())
}

/// Names the program that readers are started from (the app itself), so
/// the free functions read every PDF in a reader from now on. Only the
/// first call counts.
pub fn use_helper(program: PathBuf) {
    let _ = INSTALLED.set(Reader::new(program));
}

/// [`qn_cite::read_pdf`], in a reader once [`use_helper`] named one;
/// `None` when that reader failed (read in process, it never fails).
pub fn try_read_pdf(bytes: &[u8]) -> Option<PdfDetails> {
    match INSTALLED.get() {
        Some(reader) => reader.try_read_pdf(bytes),
        None => Some(qn_cite::read_pdf(bytes)),
    }
}

/// [`qn_cite::first_pages_texts`], in a reader once [`use_helper`] named
/// one; `None` when that reader failed.
pub fn try_first_pages_texts(
    bytes: &[u8],
    pages: u32,
    max_chars: usize,
) -> Option<Vec<(u32, String)>> {
    match INSTALLED.get() {
        Some(reader) => reader.try_first_pages_texts(bytes, pages, max_chars),
        None => Some(qn_cite::first_pages_texts(bytes, pages, max_chars)),
    }
}

/// [`try_first_pages_texts`], with no pages when the reader failed.
pub fn first_pages_texts(bytes: &[u8], pages: u32, max_chars: usize) -> Vec<(u32, String)> {
    try_first_pages_texts(bytes, pages, max_chars).unwrap_or_default()
}

/// [`qn_cite::first_pages_text`], in a reader once [`use_helper`] named one.
pub fn first_pages_text(bytes: &[u8], pages: u32, max_chars: usize) -> String {
    qn_cite::joined_text(first_pages_texts(bytes, pages, max_chars))
}

/// [`qn_cite::first_pages_pdf`], in a reader once [`use_helper`] named one.
pub fn first_pages_pdf(bytes: &[u8], pages: u32) -> Option<Vec<u8>> {
    match INSTALLED.get() {
        Some(reader) => reader.first_pages_pdf(bytes, pages),
        None => qn_cite::first_pages_pdf(bytes, pages),
    }
}

/// The pages, among the first `scan`, that have a figure (a large picture,
/// or many lines and shapes), at most `most` of them, in a reader once
/// [`use_helper`] named one; `None` when that reader failed.
pub fn try_figure_pages(bytes: &[u8], scan: u32, most: u32) -> Option<Vec<u32>> {
    match INSTALLED.get() {
        Some(reader) => reader.try_figure_pages(bytes, scan, most),
        None => Some(pagina::figure_pages(bytes.to_vec(), scan, most)),
    }
}

/// Page `number` (from 1) drawn on white with its longest side at most
/// `side` pixels (and at most [`MAX_DRAW_SIDE`]), in a reader once
/// [`use_helper`] named one; `None` when that reader failed, `Some(None)`
/// when the page could not be drawn (a page the file does not have, or
/// one the drawing gives up on).
pub fn try_draw_page(bytes: &[u8], number: u32, side: u32) -> Option<Option<PagePicture>> {
    match INSTALLED.get() {
        Some(reader) => reader.try_draw_page(bytes, number, side),
        None => Some(pagina::draw_page(
            bytes.to_vec(),
            number,
            side.min(MAX_DRAW_SIDE),
        )),
    }
}

/// [`qn_cite::clean_pdf`], in a reader once [`use_helper`] named one.
pub fn clean_pdf(bytes: &[u8]) -> Option<Vec<u8>> {
    first_pages_pdf(bytes, u32::MAX)
}

/// Typesets Typst `source` with `fonts` (whole font files) plus the fonts the
/// app carries, in a typesetter once [`use_helper`] named one, in
/// process otherwise. The source sees no file, package or clock.
pub fn typeset(source: &str, fonts: &[Vec<u8>]) -> Result<Typeset, TypesetError> {
    match INSTALLED.get() {
        Some(reader) => reader.typeset(source, fonts),
        None => tipo::typeset(source, fonts.to_vec()).map_err(TypesetError::Refused),
    }
}

/// A typesetting request as it goes to the child: the number of fonts, the
/// length of each, the fonts, then the source. `None` when there are too
/// many fonts or it would be too large to send.
fn encode_job(source: &str, fonts: &[Vec<u8>]) -> Option<Vec<u8>> {
    let count = u32::try_from(fonts.len())
        .ok()
        .filter(|&n| n <= MAX_FONTS)?;
    let total = fonts
        .iter()
        .try_fold(source.len(), |sum, font| sum.checked_add(font.len()))?
        .checked_add(4 + 8 * fonts.len())?;
    if total as u64 > MAX_INPUT {
        return None;
    }
    let mut job = Vec::with_capacity(total);
    job.extend_from_slice(&count.to_le_bytes());
    for font in fonts {
        job.extend_from_slice(&(font.len() as u64).to_le_bytes());
    }
    for font in fonts {
        job.extend_from_slice(font);
    }
    job.extend_from_slice(source.as_bytes());
    Some(job)
}

/// A request read back from [`encode_job`]: the source and the fonts, or
/// `None` when the lengths do not add up or the source is not UTF-8.
fn decode_job(job: &[u8]) -> Option<(&str, Vec<Vec<u8>>)> {
    let (count, mut rest) = job.split_first_chunk::<4>()?;
    let count = u32::from_le_bytes(*count);
    if count > MAX_FONTS {
        return None;
    }
    let mut lengths = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (len, after) = rest.split_first_chunk::<8>()?;
        lengths.push(usize::try_from(u64::from_le_bytes(*len)).ok()?);
        rest = after;
    }
    let mut fonts = Vec::with_capacity(lengths.len());
    for len in lengths {
        let (font, after) = rest.split_at_checked(len)?;
        fonts.push(font.to_vec());
        rest = after;
    }
    Some((std::str::from_utf8(rest).ok()?, fonts))
}

/// The child's answer to a typesetting request: `P`, a byte saying whether
/// a regular face was handed in (`1`) or not (`0`) and the PDF; `E` and
/// Typst's error messages; or `F` alone for a request that does not decode
/// (a fault of the app, not of the text, read back as
/// [`TypesetError::Failed`]).
fn typeset_reply(job: &[u8]) -> Vec<u8> {
    let Some((source, fonts)) = decode_job(job) else {
        return b"F".to_vec();
    };
    match tipo::typeset(source, fonts) {
        Ok(out) => [b"P".as_slice(), &[u8::from(out.regular_font)], &out.pdf].concat(),
        Err(message) => [b"E".as_slice(), message.as_bytes()].concat(),
    }
}

/// [`typeset_reply`] read back on the app's side.
fn decode_typeset_reply(payload: Vec<u8>) -> Result<Typeset, TypesetError> {
    match payload.split_first() {
        Some((b'P', rest)) => match rest.split_first() {
            Some((&flag @ (0 | 1), pdf)) if pdf.starts_with(b"%PDF-") => Ok(Typeset {
                pdf: pdf.to_vec(),
                regular_font: flag == 1,
            }),
            _ => Err(TypesetError::Failed),
        },
        Some((b'E', message)) => Err(TypesetError::Refused(
            String::from_utf8_lossy(message).into_owned(),
        )),
        _ => Err(TypesetError::Failed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figure_pages_come_back_only_rising_and_within_what_was_asked() {
        assert_eq!(figures_to_json(&[2, 5]), b"[2,5]");
        assert_eq!(figures_from_json(b"[2,5]", 5, 2), Some(vec![2, 5]));
        assert_eq!(figures_from_json(b"[]", 5, 2), Some(vec![]));
        for bad in [
            &b"[5,2]"[..],
            b"[2,2]",
            b"[0]",
            b"[6]",
            b"[1,2,3]",
            b"{}",
            b"[-1]",
        ] {
            assert_eq!(
                figures_from_json(bad, 5, 2),
                None,
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn a_drawn_page_comes_back_only_whole_and_within_the_side() {
        let picture = PagePicture {
            width: 2,
            height: 1,
            rgb: Zeroizing::new(vec![1, 2, 3, 4, 5, 6]),
        };
        let reply = picture_to_reply(&picture);
        let back = |bytes: &[u8], side| picture_from_reply(Zeroizing::new(bytes.to_vec()), side);
        assert_eq!(back(&reply, 2), Some(picture.clone()));
        // Too wide for the side asked, a pixel short, a byte too many.
        assert_eq!(back(&reply, 1), None);
        assert_eq!(back(&reply[..reply.len() - 1], 2), None);
        let mut long = reply.clone();
        long.push(0);
        assert_eq!(back(&long, 2), None);
        // No sides at all, or a side of 0.
        assert_eq!(back(&reply[..7], 2), None);
        let mut empty = PagePicture {
            width: 0,
            ..picture
        };
        empty.rgb.clear();
        assert_eq!(back(&picture_to_reply(&empty), 2), None);
        // Sides as large as they come are refused without overflowing,
        // even against a side that would let them through.
        let mut huge = u32::MAX.to_le_bytes().to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&[0; 6]);
        assert_eq!(back(&huge, 2), None);
        assert_eq!(back(&huge, u32::MAX), None);
    }

    #[test]
    fn a_reply_is_read_whole_however_it_grows() {
        // Past several chunks, so the buffer grows more than once.
        let sent: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let read = read_wiped(&sent[..], u64::MAX).expect("read");
        assert_eq!(*read, sent);
        // Never more than the limit.
        let read = read_wiped(&sent[..], 70_000).expect("read");
        assert_eq!(*read, sent[..70_000]);
        assert!(read_wiped(&[][..], 10).expect("read").is_empty());
    }

    #[test]
    fn a_reply_must_say_exactly_how_long_it_is_and_stay_under_the_cap() {
        let reply = |status: u8, len: u64, payload: &[u8]| {
            let mut r = REPLY_MAGIC.to_vec();
            r.push(status);
            r.extend_from_slice(&len.to_le_bytes());
            r.extend_from_slice(payload);
            Zeroizing::new(r)
        };
        assert_eq!(
            parse_reply(reply(1, 3, b"abc"), 10),
            Some(Some(Zeroizing::new(b"abc".to_vec())))
        );
        assert_eq!(parse_reply(reply(0, 0, b""), 10), Some(None));
        // Says less, says more, over the cap, unknown status, nothing at all.
        assert_eq!(parse_reply(reply(1, 2, b"abc"), 10), None);
        assert_eq!(parse_reply(reply(1, 4, b"abc"), 10), None);
        assert_eq!(parse_reply(reply(1, 3, b"abc"), 2), None);
        assert_eq!(parse_reply(reply(7, 3, b"abc"), 10), None);
        assert_eq!(parse_reply(reply(0, 3, b"abc"), 10), None);
        assert_eq!(parse_reply(Zeroizing::new(b"QNR1".to_vec()), 10), None);
        let mut wrong = reply(1, 3, b"abc");
        wrong[0] = b'X';
        assert_eq!(parse_reply(wrong, 10), None);
    }

    #[test]
    fn page_texts_coming_back_are_held_to_what_was_asked() {
        let ok = texts_to_json(&[(1, "um".into()), (3, "três".into())]);
        assert_eq!(
            texts_from_json(&ok, 3, 10),
            Some(vec![(1, "um".into()), (3, "três".into())])
        );
        // A page past the ones asked, too many characters, pages out of
        // order, a page 0, an item with more than two parts.
        assert_eq!(texts_from_json(&ok, 2, 10), None);
        assert_eq!(texts_from_json(&ok, 3, 5), None);
        assert_eq!(texts_from_json(br#"[[2,"a"],[1,"b"]]"#, 3, 10), None);
        assert_eq!(texts_from_json(br#"[[0,"a"]]"#, 3, 10), None);
        assert_eq!(texts_from_json(br#"[[1,"a","b"]]"#, 3, 10), None);
        assert_eq!(texts_from_json(b"{}", 3, 10), None);
    }

    #[test]
    fn details_survive_the_trip_and_garbage_does_not() {
        let mut details = PdfDetails::default();
        details.reference.title = "Diabetes e sono".into();
        details.reference.doi = "10.1000/xyz".into();
        details.doi_source = Some(DoiSource::Metadata);
        details.printed_doi = Some("10.1000/abc".into());
        details.encrypted = true;
        let back = details_from_json(&details_to_json(&details)).expect("details");
        assert_eq!(back.reference.title, details.reference.title);
        assert_eq!(back.reference.doi, details.reference.doi);
        assert_eq!(
            (back.doi_source, back.printed_doi, back.encrypted),
            (details.doi_source, details.printed_doi.clone(), true)
        );
        assert_eq!(details_from_json(b"{\"csl\":1}"), None);
        assert_eq!(details_from_json(b"not json"), None);
        // A DOI whose own text holds "%25" comes back as read, not cleaned
        // a second time; no DOI stays no DOI.
        details.reference.doi = "10.1000/a%2541".into();
        let back = details_from_json(&details_to_json(&details)).expect("details");
        assert_eq!(back.reference.doi, "10.1000/a%2541");
        details.reference.doi.clear();
        let back = details_from_json(&details_to_json(&details)).expect("details");
        assert_eq!(back.reference.doi, "");
    }

    #[test]
    fn limits_grow_with_the_file_up_to_a_ceiling() {
        assert_eq!(Limits::for_input(0).memory, BASE_MEMORY);
        assert_eq!(Limits::for_input(1024).memory, BASE_MEMORY + 8 * 1024);
        assert_eq!(Limits::for_input(usize::MAX).memory, MAX_MEMORY);
    }

    #[test]
    fn a_typesetting_request_survives_the_trip_and_bad_ones_do_not() {
        let fonts = vec![b"fonte um".to_vec(), Vec::new(), b"dois".to_vec()];
        let job = encode_job("= Título", &fonts).expect("job");
        let (source, back) = decode_job(&job).expect("decoded");
        assert_eq!((source, back), ("= Título", fonts));
        // Cut short, a length past the end, too many fonts, not UTF-8.
        assert_eq!(decode_job(&job[..10]), None);
        let mut long = job.clone();
        long[4] = 0xff;
        assert_eq!(decode_job(&long), None);
        assert_eq!(decode_job(&(MAX_FONTS + 1).to_le_bytes()), None);
        assert_eq!(decode_job(&[0, 0, 0, 0, 0xff]), None);
        assert_eq!(
            encode_job("", &vec![Vec::new(); MAX_FONTS as usize + 1]),
            None
        );
    }

    #[test]
    fn a_typesetting_reply_is_a_pdf_or_a_message() {
        assert_eq!(
            decode_typeset_reply(b"P\x01%PDF-1.7 ...".to_vec()),
            Ok(Typeset {
                pdf: b"%PDF-1.7 ...".to_vec(),
                regular_font: true
            })
        );
        assert_eq!(
            decode_typeset_reply(b"P\x00%PDF-1.7".to_vec()).map(|t| t.regular_font),
            Ok(false)
        );
        assert_eq!(
            decode_typeset_reply(b"Eunknown variable".to_vec()),
            Err(TypesetError::Refused("unknown variable".into()))
        );
        for garbage in [
            &b""[..],
            b"Pnot a pdf",
            b"P%PDF-1.7",
            b"P\x02%PDF-1.7",
            b"Xwhat",
        ] {
            assert_eq!(
                decode_typeset_reply(garbage.to_vec()),
                Err(TypesetError::Failed)
            );
        }
        // A request that does not decode is the app's fault, not the text's.
        assert_eq!(
            decode_typeset_reply(typeset_reply(&[0xff, 0xff])),
            Err(TypesetError::Failed)
        );
    }
}
