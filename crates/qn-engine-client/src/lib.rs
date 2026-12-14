//! Client for the `qd-engine` sidecar. The engine is a separate GPL program;
//! this crate only exchanges JSON lines with it, so the app stays closed
//! source while the engine stays free software.
//!
//! The client restarts the engine if it crashes or hangs, so a bad document
//! can never take the editor down with it.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("could not start the engine at {path}: {source}")]
    Spawn {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the engine did not answer in time")]
    Timeout,
    #[error("the engine stopped unexpectedly")]
    Gone,
    #[error("the engine reported: {0}")]
    Engine(String),
    #[error("bad response from the engine: {0}")]
    Protocol(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Only the id of a reply, read when the whole reply cannot be: serde
/// skips the other fields without building them (and without a nesting
/// limit), so a reply too deep to read still reaches its caller.
#[derive(Deserialize)]
struct ReplyId {
    id: Option<u64>,
}

/// The deepest reply the client reads. The engine caps its own nesting
/// (48 block containers, 48 inline levels, 64 nested function calls), which
/// keeps a sound reply well under this; deeper is refused as a protocol
/// error rather than read.
const MAX_REPLY_DEPTH: usize = 1024;

/// Stack for the thread that reads replies: reading recurses once per JSON
/// level, and `MAX_REPLY_DEPTH` levels need more room than the default.
const READER_STACK: usize = 32 * 1024 * 1024;

/// A reply as the reader hands it on: the parsed reply, or why the line
/// could not be read (a protocol error for the call that sent it).
type Reply = std::result::Result<Value, String>;

/// How deep `line` nests, counting `[` and `{` outside strings, without
/// parsing it. Counting stops once it passes `limit`.
fn json_depth(line: &str, limit: usize) -> usize {
    let (mut depth, mut deepest) = (0usize, 0usize);
    let (mut in_string, mut escaped) = (false, false);
    for b in line.bytes() {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
                if deepest > limit {
                    break;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// Reads one reply line, up to `MAX_REPLY_DEPTH` levels deep: serde_json's
/// own limit (128) is lower than a sound tree of nested quotes can reach.
fn read_reply(line: &str) -> Reply {
    if json_depth(line, MAX_REPLY_DEPTH) > MAX_REPLY_DEPTH {
        return Err(format!("nested deeper than {MAX_REPLY_DEPTH} levels"));
    }
    let mut de = serde_json::Deserializer::from_str(line);
    de.disable_recursion_limit();
    let v = Value::deserialize(&mut de).map_err(|e| e.to_string())?;
    de.end().map_err(|e| e.to_string())?;
    Ok(v)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: String,
    pub message: String,
    /// Byte offsets in the source.
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineEntry {
    pub level: u8,
    pub number: Option<String>,
    pub text: String,
    pub id: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rendered {
    pub html: String,
    pub css: String,
    pub meta: Value,
    pub outline: Vec<OutlineEntry>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A document as the engine reads it, before it is laid out as HTML: its
/// nodes (each `{"t": kind, "c": fields}`), the metadata of its header and
/// what the engine found wrong. The thesis PDF is written from the nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    pub nodes: Value,
    pub meta: Value,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionInfo {
    pub name: String,
    pub category: String,
    pub signature: String,
    pub summary: String,
    pub snippet: String,
    pub block: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RenderRequest {
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doctype: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
}

/// The calls waiting on this engine, by request id, and whether its replies
/// can no longer be trusted to name their request (the engine is then
/// replaced on the next call).
#[derive(Default)]
struct Waiting {
    calls: HashMap<u64, Sender<Reply>>,
    broken: bool,
}

type Pending = Arc<Mutex<Waiting>>;

struct Process {
    child: Child,
    stdin: ChildStdin,
    pending: Pending,
}

impl Process {
    /// Whether this engine's replies stopped naming their requests (or it
    /// stopped answering): it is replaced rather than written to again.
    fn broken(&self) -> bool {
        self.pending.lock().expect("lock").broken
    }

    /// Registers the call `id` to get the reply on `tx`; `false`, with
    /// nothing registered, once this engine is broken.
    fn wait_for(&self, id: u64, tx: Sender<Reply>) -> bool {
        let mut waiting = self.pending.lock().expect("lock");
        if waiting.broken {
            return false;
        }
        waiting.calls.insert(id, tx);
        true
    }

    /// Starts the engine with piped stdin and stdout (retrying briefly while its file
    /// is busy) and a thread that hands each reply to the call waiting on its `id`.
    fn spawn(path: &PathBuf) -> Result<Self> {
        // "Text file busy": the file was just written and another process,
        // forked in that instant, still holds it open (an update replacing
        // the engine, or parallel tests). It clears within milliseconds.
        let mut attempt = 0u64;
        let mut child = loop {
            let started = Command::new(path)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match started {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 10 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10 * attempt));
                }
                other => {
                    break other.map_err(|source| EngineError::Spawn {
                        path: path.clone(),
                        source,
                    })?;
                }
            }
        };
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let pending: Pending = Arc::default();
        let reader_pending = pending.clone();
        std::thread::Builder::new()
            .name("qd-engine-reader".into())
            .stack_size(READER_STACK)
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    let named = match read_reply(&line) {
                        Ok(v) => v.get("id").and_then(Value::as_u64).map(|id| (id, Ok(v))),
                        // A reply that cannot be read (too deep) may still
                        // name its request, which is read without building
                        // the rest: that call gets a protocol error now
                        // rather than waiting out its time.
                        Err(why) => match serde_json::from_str::<ReplyId>(&line) {
                            Ok(ReplyId { id: Some(id) }) => {
                                Some((id, Err(format!("unreadable engine reply: {why}"))))
                            }
                            _ => None,
                        },
                    };
                    let mut waiting = reader_pending.lock().expect("lock");
                    let Some((id, reply)) = named else {
                        // A reply that names no request (broken JSON, or no
                        // id) cannot be matched to its call without guessing:
                        // every waiting call gets a protocol error, and the
                        // engine is replaced on the next call.
                        waiting.broken = true;
                        for (_, tx) in waiting.calls.drain() {
                            let _ = tx.send(Err("unreadable engine reply that names no request; \
                                 the engine is restarted"
                                .to_owned()));
                        }
                        break;
                    };
                    if let Some(tx) = waiting.calls.remove(&id) {
                        let _ = tx.send(reply);
                    }
                }
                // Engine gone (or out of step): dropping the senders wakes
                // every waiter, and the next call starts a new engine.
                let mut waiting = reader_pending.lock().expect("lock");
                waiting.broken = true;
                waiting.calls.clear();
            })
            .expect("spawn reader thread");
        Ok(Self {
            child,
            stdin,
            pending,
        })
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A handle to the engine. Cheap to share behind an `Arc`; calls from
/// several threads are serialised per request id, not per call.
pub struct EngineClient {
    path: PathBuf,
    timeout: Duration,
    proc: Mutex<Option<Process>>,
    next_id: Mutex<u64>,
    catalog: Mutex<Option<Vec<FunctionInfo>>>,
}

impl EngineClient {
    /// A client for the engine at `path`, started on the first call; calls time out
    /// after 5 seconds.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            timeout: Duration::from_secs(5),
            proc: Mutex::new(None),
            next_id: Mutex::new(1),
            catalog: Mutex::new(None),
        }
    }

    /// The same client with another time limit for each call.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Checks that the engine answers.
    pub fn ping(&self) -> Result<()> {
        self.call(json!({ "op": "ping" })).map(|_| ())
    }

    /// `(engine version, license)`.
    pub fn version(&self) -> Result<(String, String)> {
        let v = self.call(json!({ "op": "version" }))?;
        let field = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok((field("engine"), field("license")))
    }

    /// The function catalog that drives the editor's buttons. Cached.
    pub fn functions(&self) -> Result<Vec<FunctionInfo>> {
        if let Some(c) = self.catalog.lock().expect("lock").clone() {
            return Ok(c);
        }
        let v = self.call(json!({ "op": "functions" }))?;
        let list: Vec<FunctionInfo> =
            serde_json::from_value(v.get("functions").cloned().unwrap_or_default())
                .map_err(|e| EngineError::Protocol(e.to_string()))?;
        *self.catalog.lock().expect("lock") = Some(list.clone());
        Ok(list)
    }

    /// Asks the engine to render a document.
    pub fn render(&self, req: &RenderRequest) -> Result<Rendered> {
        let mut msg =
            serde_json::to_value(req).map_err(|e| EngineError::Protocol(e.to_string()))?;
        msg["op"] = json!("render");
        let v = self.call(msg)?;
        serde_json::from_value(v).map_err(|e| EngineError::Protocol(e.to_string()))
    }

    /// Asks the engine for a document's tree (the "tree" op), with the
    /// same request a render takes.
    pub fn tree(&self, req: &RenderRequest) -> Result<Tree> {
        let mut msg =
            serde_json::to_value(req).map_err(|e| EngineError::Protocol(e.to_string()))?;
        msg["op"] = json!("tree");
        let v = self.call(msg)?;
        serde_json::from_value(v).map_err(|e| EngineError::Protocol(e.to_string()))
    }

    /// Sends one request with a new id and waits for its reply. A timeout or a dead
    /// engine drops the process (the next call starts a new one); a reply without
    /// `ok: true` is the engine's error.
    fn call(&self, mut msg: Value) -> Result<Value> {
        let id = {
            let mut n = self.next_id.lock().expect("lock");
            *n += 1;
            *n
        };
        msg["id"] = json!(id);
        msg["v"] = json!(PROTOCOL_VERSION);
        let rx = self.send(id, &msg)?;
        let res = match rx.recv_timeout(self.timeout) {
            Ok(Ok(v)) => v,
            Ok(Err(why)) => return Err(EngineError::Protocol(why)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // A hung engine is killed and replaced on the next call.
                self.proc.lock().expect("lock").take();
                return Err(EngineError::Timeout);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                self.proc.lock().expect("lock").take();
                return Err(EngineError::Gone);
            }
        };
        if res.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(res)
        } else {
            Err(EngineError::Engine(
                res.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
                    .to_owned(),
            ))
        }
    }

    /// Writes the request to the engine, starting it if needed (or replacing
    /// one whose replies went out of step), and gives the channel its reply
    /// comes on. A broken pipe gets one new process and one retry, then `Gone`.
    fn send(&self, id: u64, msg: &Value) -> Result<Receiver<Reply>> {
        let mut line =
            serde_json::to_string(msg).map_err(|e| EngineError::Protocol(e.to_string()))?;
        line.push('\n');
        let mut guard = self.proc.lock().expect("lock");
        // Two tries: if the pipe is broken, respawn once and retry.
        for _ in 0..2 {
            if guard.as_ref().is_some_and(Process::broken) {
                *guard = None;
            }
            if guard.is_none() {
                *guard = Some(Process::spawn(&self.path)?);
            }
            let p = guard.as_mut().expect("set above");
            let (tx, rx) = channel();
            if !p.wait_for(id, tx) {
                // Broke since the check above: replace it and try again.
                *guard = None;
                continue;
            }
            if p.stdin
                .write_all(line.as_bytes())
                .and_then(|_| p.stdin.flush())
                .is_ok()
            {
                return Ok(rx);
            }
            *guard = None;
        }
        Err(EngineError::Gone)
    }
}

/// Converts a byte offset in `source` to a UTF-16 offset, as editors count.
/// Offsets inside a character snap to its start.
pub fn byte_to_utf16(source: &str, byte: usize) -> usize {
    let mut b = byte.min(source.len());
    while !source.is_char_boundary(b) {
        b -= 1;
    }
    source[..b].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::{MAX_REPLY_DEPTH, byte_to_utf16, json_depth, read_reply};

    #[test]
    fn depth_counts_brackets_outside_strings_only() {
        assert_eq!(json_depth(r#"{"a":[1,{"b":2}]}"#, 10), 3);
        assert_eq!(json_depth(r#"{"a":"[[[{{{","b":"\\\"[["}"#, 10), 1);
        assert_eq!(json_depth("1", 10), 0);
        // Stops once past the limit.
        assert_eq!(json_depth(&"[".repeat(50), 5), 6);
    }

    #[test]
    fn a_reply_deeper_than_serde_default_is_read_up_to_the_cap() {
        let at = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
        assert!(read_reply(&at(500)).is_ok());
        assert!(read_reply(&at(MAX_REPLY_DEPTH)).is_ok());
        let too_deep = read_reply(&at(MAX_REPLY_DEPTH + 1)).unwrap_err();
        assert!(too_deep.contains("deeper than"), "{too_deep}");
        assert!(read_reply("{not json").is_err());
        assert!(read_reply("{} {}").is_err());
    }

    #[test]
    fn utf16_offsets() {
        let s = "a🚀é";
        assert_eq!(byte_to_utf16(s, 1), 1);
        assert_eq!(byte_to_utf16(s, 5), 3);
        assert_eq!(byte_to_utf16(s, 3), 1);
        assert_eq!(byte_to_utf16(s, 99), 4);
    }
}
