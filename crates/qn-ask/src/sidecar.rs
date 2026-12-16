//! The local llama-server: started by the app, reachable only by the app.
//!
//! The server does not listen on a network port at all. It listens on a
//! Unix socket, a file-shaped door, inside a folder this app creates fresh
//! for each run with permissions only its own user can open (0700). Other
//! users of the computer cannot reach the door, cannot take its place,
//! and cannot see it opening and closing.
//!
//! On every connection that carries the token or a passage, before a
//! single byte goes out, the app asks the operating system who is on the
//! other end of the socket, and goes on only if it is the very process it
//! started, still running. The one connection without that check is the
//! startup probe, a fixed `GET /health` with nothing secret in it that
//! only asks whether the server is up; what it hears decides nothing on
//! its own, since the checks below still follow before the first question. Swapping
//! the socket file after the server is up gains nothing: the next
//! connection meets the impostor, and the app hangs up before sending the
//! token or a passage. Before the first question it also checks that the
//! server knows the model name only that process was given and accepts
//! the token generated at start, and turns away a wrong one. The token
//! reaches the server through a pipe it reads once at start, so it never
//! sits in the server's environment, where other programs of the same
//! user could read it; the name goes through that environment, emptied
//! first. Neither is ever on the command line, which every user can read.
//!
//! Think of a doorman hired for one evening: he works behind a door whose
//! only key is in our pocket, we recognise his face before handing him
//! anything, and he still asks for the password whispered when his shift
//! began, and we look at his face again every time we open the door.
//! On Linux the app also asks the system not to let other programs look
//! into its own memory (see `harden_process`). That protects the app's
//! process only. The server's memory, which holds the token and the
//! passages it is answering about, stays outside it: the server is a
//! separate program the app cannot close, so another program of the same
//! user can look into it where the system allows one program to inspect
//! another (Ubuntu does not, by default). Beyond that lies anything a
//! program running as the user can do anyway: swap files, log keys. No
//! app closes that.
//!
//! On Windows there is no such channel yet, so the server is not started
//! there.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::{AskError, Result};

/// How the server is started.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub exe: PathBuf,
    pub model: PathBuf,
    /// Context window in tokens: the instruction, the passages and the
    /// answer must fit together.
    pub ctx: u32,
    pub threads: usize,
    /// How long to wait for the model to load.
    pub load_timeout: Duration,
    /// Started to turn text into vectors (an embedding model such as
    /// EmbeddingGemma 2) instead of to write answers.
    pub embeddings: bool,
    /// The projector that reads images into the embedding model's space
    /// (phase 20, deliverable 3c), when the person turned images on.
    pub mmproj: Option<PathBuf>,
}

impl ServerConfig {
    /// A config with a context of 8192 tokens and three minutes to load the model.
    pub fn new(exe: PathBuf, model: PathBuf, threads: usize) -> Self {
        Self {
            exe,
            model,
            ctx: 8192,
            threads,
            load_timeout: Duration::from_secs(180),
            embeddings: false,
            mmproj: None,
        }
    }

    /// A config for an embedding model: a context of [`EMBED_CTX`] tokens,
    /// read in one piece, and a minute to load (the file is a few hundred
    /// megabytes, not gigabytes).
    pub fn for_embeddings(exe: PathBuf, model: PathBuf, threads: usize) -> Self {
        Self {
            exe,
            model,
            ctx: EMBED_CTX,
            threads,
            load_timeout: Duration::from_secs(60),
            embeddings: true,
            mmproj: None,
        }
    }

    /// The same config, with the projector that lets the server read
    /// images too (it loads alongside the model, about 0.6 GB more).
    pub fn with_mmproj(mut self, mmproj: PathBuf) -> Self {
        self.mmproj = Some(mmproj);
        self
    }
}

/// The longest text, in tokens, the embedding server reads. An embedding
/// model reads its whole text at once (each token looks at all the
/// others), so the server's physical batch must hold a whole text: both
/// are set to this. The app's passages are about 120 words, far below it.
pub const EMBED_CTX: u32 = 2048;

/// Lines of the server's own log kept for error messages.
const LOG_LINES: usize = 40;
/// Tries for a fresh folder name, in case one is already taken.
#[cfg(unix)]
const DIR_TRIES: usize = 8;
/// The socket's file name inside the private folder. llama-server takes
/// any host ending in `.sock` as a Unix socket.
#[cfg(unix)]
const SOCKET_NAME: &str = "s.sock";
/// Longest socket path every Unix accepts (macOS allows 104 bytes).
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 100;
/// The only variables of the app's environment the server inherits.
#[cfg(unix)]
const ENV_KEPT: &[&str] = &["TMPDIR"];

/// Never a real token (those are long and random): a server that lets it
/// in has no key at all.
#[cfg(unix)]
const WRONG_TOKEN: &str = "x";

#[cfg_attr(not(unix), allow(dead_code))]
pub struct LlamaServer {
    child: Arc<Mutex<Child>>,
    /// The private folder holding the socket, removed when the server stops.
    dir: PathBuf,
    socket: PathBuf,
    token: Zeroizing<String>,
    /// The model name given to this server only, which it must say back.
    name: Zeroizing<String>,
    log: Arc<Mutex<VecDeque<String>>>,
}

impl std::fmt::Debug for LlamaServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlamaServer")
            .field("socket", &self.socket)
            .field("token", &"…")
            .finish()
    }
}

/// `n` random bytes as hex.
fn random_hex(n: usize) -> Result<Zeroizing<String>> {
    let mut raw = Zeroizing::new(vec![0u8; n]);
    getrandom::fill(raw.as_mut()).map_err(|e| AskError::Server(format!("random: {e}")))?;
    let mut s = Zeroizing::new(String::with_capacity(2 * n));
    for b in raw.iter() {
        let _ = write!(s, "{b:02x}");
    }
    Ok(s)
}

/// 32 random bytes as hex: the per-run password.
pub fn new_token() -> Result<Zeroizing<String>> {
    random_hex(32)
}

/// A new folder only this user can open, for the socket. `mkdir` makes it
/// in one step and fails if anything already has that name (a folder, a
/// file, a link someone left there), so the folder is always our own.
#[cfg(unix)]
fn private_dir() -> Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    // The per-user runtime folder when the system has one (already closed
    // to others), the temporary folder otherwise.
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir() && fits(p))
        .unwrap_or_else(std::env::temp_dir);
    let base = if fits(&base) {
        base
    } else {
        PathBuf::from("/tmp")
    };
    for _ in 0..DIR_TRIES {
        let dir = base.join(format!("qn-llm-{}", random_hex(8)?.as_str()));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                let m = std::fs::symlink_metadata(&dir)?;
                if !m.is_dir() || m.mode() & 0o077 != 0 {
                    let _ = std::fs::remove_dir(&dir);
                    return Err(AskError::Server(
                        "a pasta privada do servidor não ficou fechada".into(),
                    ));
                }
                return Ok(dir);
            }
            // Taken: the next name is tried at the top of the loop.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(AskError::Server(
        "não consegui criar a pasta privada do servidor".into(),
    ))
}

/// The socket path built under `base` is short enough for every Unix and
/// reads as one address to llama-server, which splits `--host` at commas
/// and quotes and trims spaces.
#[cfg(unix)]
fn fits(base: &Path) -> bool {
    let Some(b) = base.to_str() else {
        return false;
    };
    // "/qn-llm-" + 16 hex + "/" + SOCKET_NAME
    b.len() + 8 + 16 + 1 + SOCKET_NAME.len() <= MAX_SOCKET_PATH
        && !b.contains([',', '"'])
        && !b.chars().any(char::is_whitespace)
}

impl LlamaServer {
    /// Starts the server and waits until the model is loaded.
    /// `keep_going` is asked while waiting; `false` stops the start.
    pub fn start(cfg: &ServerConfig, keep_going: impl Fn() -> bool) -> Result<Arc<Self>> {
        Self::start_with(cfg, keep_going, |spawn| spawn().map(Arc::new))
    }

    /// [`LlamaServer::start`], with the process created through `admit`.
    /// `admit` gets the spawn to run and decides, in one step, whether it
    /// still may (refusing with an error) and where the new process is
    /// kept while it loads, so whoever ends the start can kill it there.
    /// Run under the same lock as that ending, no process can come to
    /// life after it: like a door that only opens while the guard holds
    /// the key, and the guard writes down everyone who walks through.
    pub fn start_with(
        cfg: &ServerConfig,
        keep_going: impl Fn() -> bool,
        admit: impl Fn(&mut dyn FnMut() -> Result<Self>) -> Result<Arc<Self>>,
    ) -> Result<Arc<Self>> {
        if !cfg.exe.is_file() {
            return Err(AskError::Server(format!(
                "o servidor de modelo não está em {}",
                cfg.exe.display()
            )));
        }
        if !cfg.model.is_file() {
            return Err(AskError::NotInstalled);
        }
        #[cfg(not(unix))]
        {
            let _ = (keep_going, admit);
            Err(AskError::Server(
                "o servidor de modelo ainda não roda no Windows: falta o canal privado".into(),
            ))
        }
        #[cfg(unix)]
        {
            // Asked before the spawn too: a start cancelled while the model
            // file was being checked creates no process at all.
            if !keep_going() {
                return Err(AskError::Cancelled);
            }
            let (token, name) = (new_token()?, new_token()?);
            let server = admit(&mut || Self::spawn(cfg, token.clone(), name.clone()))?;
            match server.wait_ready(cfg.load_timeout, &keep_going) {
                Ok(()) => Ok(server),
                Err(e) => {
                    // Whoever kept it (to kill it on a lock) must not keep
                    // a server that failed its start running.
                    server.stop();
                    Err(e)
                }
            }
        }
    }

    /// Starts llama-server on a Unix socket in a private folder, offline and with an
    /// empty environment, hands it the token through stdin and keeps its last log lines.
    #[cfg(unix)]
    fn spawn(
        cfg: &ServerConfig,
        token: Zeroizing<String>,
        name: Zeroizing<String>,
    ) -> Result<Self> {
        let dir = private_dir()?;
        let socket = dir.join(SOCKET_NAME);
        let mut cmd = Command::new(&cfg.exe);
        cmd.arg("--model")
            .arg(&cfg.model)
            .arg("--host")
            .arg(&socket)
            .args(["--ctx-size", &cfg.ctx.to_string()])
            .args(["--threads", &cfg.threads.to_string()])
            // One conversation at a time: the whole context goes to it.
            .args(["--parallel", "1"])
            // The answer is the pipeline's, not a chat app's.
            .arg("--no-webui")
            // Never reach for the network, even to fetch a model.
            .arg("--offline");
        if cfg.embeddings {
            // Vectors instead of answers, each text read in one batch:
            // the flags the path test of phase 20 (deliverable 2a,
            // scripts/medir-embeddings.py) measured.
            let ctx = cfg.ctx.to_string();
            cmd.arg("--embeddings")
                .args(["--batch-size", &ctx])
                .args(["--ubatch-size", &ctx]);
            // Images go through the projector into the same space as the
            // text (deliverable 3c); the path test ran with these flags.
            if let Some(mmproj) = &cfg.mmproj {
                cmd.arg("--mmproj").arg(mmproj);
            }
        } else {
            // Thinking out loud costs seconds and adds nothing to a cited answer.
            cmd.args(["--reasoning", "off"]);
        }
        cmd
            // The token comes down a pipe, read once at start: a pipe
            // leaves nothing behind for other programs to read, where the
            // environment stays readable in the system's process table
            // for as long as the server runs.
            .args(["--api-key-file", "/dev/stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // An empty environment: settings the user's shell may carry for
        // some other llama.cpp (a TCP host, a model URL, a key file, the
        // cloud-hosting variables that move its port) never reach this one.
        cmd.env_clear();
        for k in ENV_KEPT {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        cmd.env("LLAMA_ARG_ALIAS", name.as_str());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(AskError::Server(format!(
                    "não consegui iniciar o servidor: {e}"
                )));
            }
        };
        // A few dozen bytes fit in the pipe whether or not the server is
        // reading yet, and closing it ends the file. A server that could
        // not read it holds no key and fails the check below, which
        // refuses a server that answers a stranger.
        if let Some(mut pipe) = child.stdin.take() {
            let line = Zeroizing::new(format!("{}\n", token.as_str()));
            let _ = pipe.write_all(line.as_bytes());
        }
        let err = child.stderr.take();
        // Owned (and so killed on drop) before anything else can fail.
        let server = Self {
            child: Arc::new(Mutex::new(child)),
            dir,
            socket,
            token,
            name,
            log: Arc::new(Mutex::new(VecDeque::with_capacity(LOG_LINES))),
        };
        if let Some(err) = err {
            let log = Arc::clone(&server.log);
            std::thread::Builder::new()
                .name("llama-log".into())
                .spawn(move || {
                    for line in BufReader::new(err)
                        .lines()
                        .map_while(std::result::Result::ok)
                    {
                        let mut l = log
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if l.len() == LOG_LINES {
                            l.pop_front();
                        }
                        l.push_back(line);
                    }
                })?;
        }
        Ok(server)
    }

    /// Waits until the server answers its health check and proves it is ours; fails
    /// if it exits, the wait passes `timeout`, or `keep_going` turns false.
    #[cfg(unix)]
    fn wait_ready(&self, timeout: Duration, keep_going: &impl Fn() -> bool) -> Result<()> {
        let start = Instant::now();
        loop {
            if !keep_going() {
                return Err(AskError::Cancelled);
            }
            if self.exited() {
                // Give the log thread a moment to read the last lines.
                std::thread::sleep(Duration::from_millis(100));
                return Err(AskError::Server(format!(
                    "o servidor parou ao carregar o modelo: {}",
                    self.log_tail()
                )));
            }
            // 503 while the model loads; no socket before it listens.
            if let Ok(200) = health(&self.socket) {
                return if self.answers_to_its_name() {
                    Ok(())
                } else {
                    Err(AskError::Server(NOT_OURS.into()))
                };
            }
            if start.elapsed() > timeout {
                return Err(AskError::Server(
                    "o modelo demorou demais para carregar".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// The program on our socket is the process we started, still running,
    /// knows the name only that process was given, and turns away a wrong
    /// token (so it did read the real one from its pipe).
    #[cfg(unix)]
    fn answers_to_its_name(&self) -> bool {
        let check = self.peer_check();
        let Ok(stranger) = request(&self.socket, "/v1/models", Some((WRONG_TOKEN, &check))) else {
            return false;
        };
        let Ok(a) = request(&self.socket, "/v1/models", Some((&self.token, &check))) else {
            return false;
        };
        knows_its_key_and_name(&stranger, &a, &self.name)
            && self.is_our_child(stranger.peer)
            && self.is_our_child(a.peer)
    }

    /// `peer` is our child's process, and it is still running.
    #[cfg(unix)]
    fn is_our_child(&self, peer: Option<i32>) -> bool {
        is_running_child(&self.child, peer)
    }

    /// The question every connection to the server asks first: is the
    /// process on the other end ours? Cheap to copy, and it keeps the
    /// answer up to date: once the server stops, nobody is ours.
    pub fn peer_check(&self) -> PeerCheck {
        let child = Arc::clone(&self.child);
        PeerCheck(Arc::new(move |peer| is_running_child(&child, peer)))
    }

    /// Kills the server's process now, even while others still hold this
    /// value (an answer being written): the model and whatever passages it
    /// still has in memory leave with it, and so does its private folder.
    /// Later requests fail at once.
    pub fn stop(&self) {
        let mut c = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = c.kill();
        let _ = c.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    /// The server's process has ended.
    pub fn exited(&self) -> bool {
        !self.is_running()
    }

    /// The server's process is still running.
    pub fn is_running(&self) -> bool {
        let mut c = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        matches!(c.try_wait(), Ok(None))
    }

    /// The Unix socket where the OpenAI-shaped API answers.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// The token the server asks every request for.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// `POST path` with a JSON body, the token and the peer check
    /// included, its answer read whole within `max_bytes` and `deadline`:
    /// the status code and the body.
    pub fn post_json(
        &self,
        path: &str,
        body: &[u8],
        max_bytes: usize,
        deadline: Duration,
    ) -> std::io::Result<(u16, Vec<u8>)> {
        #[cfg(unix)]
        {
            let check = self.peer_check();
            let limits = Limits {
                max_bytes,
                deadline,
            };
            let a = exchange(
                &self.socket,
                &format!("POST {path}"),
                Some(body),
                Some((&self.token, &check)),
                limits,
            )?;
            Ok((a.code, a.body))
        }
        #[cfg(not(unix))]
        {
            let _ = (path, body, max_bytes, deadline);
            Err(std::io::Error::other("sem canal privado neste sistema"))
        }
    }

    /// The last lines the server logged, for an error message.
    pub fn log_tail(&self) -> String {
        let l = self
            .log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        l.iter()
            .rev()
            .take(5)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

/// Says whether the process on the other end of a connection is the
/// server this app started, still running. See [`LlamaServer::peer_check`].
#[derive(Clone)]
pub struct PeerCheck(Arc<dyn Fn(Option<i32>) -> bool + Send + Sync>);

impl PeerCheck {
    /// Whether the process with this id (from the connection's peer) is our server.
    pub fn is_ours(&self, peer: Option<i32>) -> bool {
        (self.0)(peer)
    }

    /// A check that accepts only `pid`, for tests that play the server.
    #[cfg(test)]
    pub(crate) fn only(pid: u32) -> Self {
        let pid = i32::try_from(pid).ok();
        PeerCheck(Arc::new(move |peer| peer.is_some() && peer == pid))
    }
}

impl std::fmt::Debug for PeerCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PeerCheck")
    }
}

/// `peer` is `child`'s process, and it is still running. Checked under
/// the child's lock: an unreaped child keeps its number, so no other
/// process can be wearing it at that moment.
fn is_running_child(child: &Mutex<Child>, peer: Option<i32>) -> bool {
    let mut c = child
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(id) = i32::try_from(c.id()) else {
        return false;
    };
    peer == Some(id) && matches!(c.try_wait(), Ok(None))
}

impl Drop for LlamaServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Why a start or a request was refused: another program answered on
/// the socket.
pub const NOT_OURS: &str = "outro programa respondeu no lugar do servidor";
/// Most bytes read from one of these small answers.
#[cfg(unix)]
const MAX_RESPONSE: usize = 256 * 1024;
/// Longest wait for one of them.
#[cfg(unix)]
const RESPONSE_DEADLINE: Duration = Duration::from_secs(3);

/// One small answer read off the socket, with who sent it.
#[cfg(unix)]
struct Answer {
    code: u16,
    body: Vec<u8>,
    /// The process on the other end, as the operating system reports it.
    peer: Option<i32>,
}

/// The status code of `GET /health`.
#[cfg(unix)]
pub fn health(socket: &Path) -> std::io::Result<u16> {
    request(socket, "/health", None).map(|a| a.code)
}

/// `GET path` on the socket, read whole (HTTP/1.0: the server closes when
/// done), up to a size and a deadline. With a token, the process on the
/// other end must pass `check` before the request, token included, is
/// written.
#[cfg(unix)]
fn request(
    socket: &Path,
    path: &str,
    token: Option<(&str, &PeerCheck)>,
) -> std::io::Result<Answer> {
    exchange(socket, &format!("GET {path}"), None, token, SMALL)
}

/// How much one exchange may read, and for how long.
#[cfg(unix)]
#[derive(Clone, Copy)]
struct Limits {
    max_bytes: usize,
    deadline: Duration,
}

/// The health check and the name check: small answers, quickly.
#[cfg(unix)]
const SMALL: Limits = Limits {
    max_bytes: MAX_RESPONSE,
    deadline: RESPONSE_DEADLINE,
};

/// One request (`head` is the method and path) with an optional JSON
/// body, its answer read whole within `limits`. The peer check, when a
/// token is given, comes before a single byte is written.
#[cfg(unix)]
fn exchange(
    socket: &Path,
    head: &str,
    body: Option<&[u8]>,
    token: Option<(&str, &PeerCheck)>,
    limits: Limits,
) -> std::io::Result<Answer> {
    let mut s = UnixStream::connect(socket)?;
    let peer = peer_pid(&s);
    let mut req = Zeroizing::new(format!("{head} HTTP/1.0\r\nHost: localhost\r\n"));
    if let Some((t, check)) = token {
        if !check.is_ours(peer) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                NOT_OURS,
            ));
        }
        let _ = writeln!(req, "Authorization: Bearer {t}\r");
    }
    if let Some(b) = body {
        let _ = writeln!(req, "Content-Type: application/json\r");
        let _ = writeln!(req, "Content-Length: {}\r", b.len());
    }
    req.push_str("\r\n");
    let start = Instant::now();
    let left = || limits.deadline.saturating_sub(start.elapsed());
    s.set_write_timeout(Some(limits.deadline))?;
    s.write_all(req.as_bytes())?;
    if let Some(b) = body {
        s.write_all(b)?;
    }
    let mut all = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let wait = left();
        if wait.is_zero() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "resposta lenta demais",
            ));
        }
        s.set_read_timeout(Some(wait))?;
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if all.len() + n > limits.max_bytes {
            return Err(std::io::Error::other("resposta grande demais"));
        }
        all.extend_from_slice(&buf[..n]);
    }
    let (code, body) = parse_response(&all)?;
    Ok(Answer { code, body, peer })
}

/// A wrong token was turned away and the real one let in, with the name
/// only our server was given. A server that read no key lets everyone in.
#[cfg(unix)]
fn knows_its_key_and_name(stranger: &Answer, a: &Answer, name: &str) -> bool {
    if stranger.code != 401 || a.code != 200 {
        return false;
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&a.body) else {
        return false;
    };
    v["data"]
        .as_array()
        .is_some_and(|d| d.iter().any(|m| m["id"].as_str() == Some(name)))
}

/// What the system granted when the app closed itself off at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hardening {
    /// Other programs of the same user cannot attach a debugger or read
    /// the process's memory and environment (Linux only).
    pub memory_closed: bool,
    /// The core-file limit is zero, soft and hard, here and in any program
    /// started from here (the motor, the local model, the window's web
    /// processes), and cannot be raised again without root. That stops the
    /// core files the kernel writes itself. It is not, alone, a promise
    /// about a crash collector: see `crash_collector`.
    pub no_core_files: bool,
    /// The system hands crashes to a collector program (systemd-coredump,
    /// apport) instead of writing core files (Linux, `core_pattern` starts
    /// with `|`). The kernel does not apply the zero limit on that path:
    /// it passes the limit to the collector, and the collector decides
    /// what to keep. This process itself is still covered when
    /// `memory_closed` is true, because the kernel dumps nothing of a
    /// process marked not dumpable; for the programs started from here,
    /// what is kept is the collector's choice.
    pub crash_collector: bool,
}

impl Hardening {
    /// Whether the memory is closed wherever the app promises it: on Linux
    /// that the system accepted the switch, elsewhere (no such switch)
    /// always.
    pub fn memory_as_promised(&self) -> bool {
        self.memory_closed || !cfg!(any(target_os = "linux", target_os = "android"))
    }
}

/// Asks the system to keep other programs, even ones running as the same
/// user, out of this process's memory: no debugger can attach, its
/// `/proc` entries (memory, environment) become root's, and a crash
/// leaves no core file with the vault key, a token or note text in it.
/// Call it first thing at start, before any other program is started.
///
/// The memory switch is Linux's and does not survive into the programs
/// the app starts (every new program starts open again, which is why the
/// model server's token comes down a pipe). The core-file limit does: it
/// is set to zero, soft and hard, on every Unix, and children inherit it.
/// Where crashes go to a collector program, the zero limit is the
/// collector's to honour (see [`Hardening::crash_collector`]).
pub fn harden_process() -> Hardening {
    Hardening {
        memory_closed: close_memory(),
        no_core_files: forbid_core_files(),
        crash_collector: crash_collector(),
    }
}

/// Whether crashes go to a collector program (Linux: `core_pattern` is a
/// pipe). If the setting cannot be read, assumes one: a promise is
/// narrowed, never widened, by what could not be checked.
pub fn crash_collector() -> bool {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        std::fs::read_to_string("/proc/sys/kernel/core_pattern")
            .map_or(true, |p| p.trim_start().starts_with('|'))
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        false
    }
}

/// Marks this process not dumpable (Linux only), so other programs cannot read its
/// memory; false where it could not be done.
fn close_memory() -> bool {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        nix::sys::prctl::set_dumpable(false).is_ok()
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        false
    }
}

/// Sets the core-file size limit to zero, the hard limit too, so neither
/// this process nor anything it starts can turn core files back on. That
/// covers the core files the kernel writes itself. A system that pipes
/// crashes to a collector (systemd-coredump, apport) gets the limit passed
/// along and decides on its own what to keep; the kernel does not enforce
/// it there. Returns whether the limit reads back as zero.
pub fn forbid_core_files() -> bool {
    #[cfg(unix)]
    {
        use nix::sys::resource::{Resource, getrlimit, setrlimit};
        setrlimit(Resource::RLIMIT_CORE, 0, 0).is_ok()
            && getrlimit(Resource::RLIMIT_CORE).is_ok_and(|l| l == (0, 0))
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// The process listening on the other end of a connected Unix socket.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_pid(s: &UnixStream) -> Option<i32> {
    use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
    getsockopt(s, PeerCredentials).ok().map(|c| c.pid())
}

/// The process listening on the other end of a connected Unix socket.
#[cfg(target_vendor = "apple")]
fn peer_pid(s: &UnixStream) -> Option<i32> {
    use nix::sys::socket::{getsockopt, sockopt::LocalPeerPid};
    getsockopt(s, LocalPeerPid).ok()
}

/// No way to ask on this system: nobody counts as our server.
#[cfg(all(
    unix,
    not(any(target_os = "linux", target_os = "android", target_vendor = "apple"))
))]
fn peer_pid(_: &UnixStream) -> Option<i32> {
    None
}

/// The status code and body of a whole HTTP/1.x answer.
#[cfg(unix)]
fn parse_response(all: &[u8]) -> std::io::Result<(u16, Vec<u8>)> {
    let bad = || std::io::Error::other("resposta sem status");
    let line_end = all.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
    let line = std::str::from_utf8(&all[..line_end]).map_err(|_| bad())?;
    let mut parts = line.split(' ');
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else {
        return Err(bad());
    };
    if !version.starts_with("HTTP/1.") || code.len() != 3 {
        return Err(bad());
    }
    let code: u16 = code.parse().map_err(|_| bad())?;
    let body = all
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| all[i + 4..].to_vec())
        .unwrap_or_default();
    Ok((code, body))
}

/// A pretend llama-server for tests: `script` written as a runnable file
/// in `dir`, beside an empty model file, so a start runs the script.
#[cfg(all(test, unix))]
pub(crate) fn fake_server(dir: &Path, script: &str) -> ServerConfig {
    use std::os::unix::fs::PermissionsExt;
    let exe = dir.join("srv");
    let model = dir.join("m.gguf");
    std::fs::write(&exe, script).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(&model, b"").unwrap();
    ServerConfig::new(exe, model, 1)
}

#[cfg(all(test, unix))]
mod tests {
    use super::fake_server;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn tokens_are_long_random_and_different() {
        let a = new_token().unwrap();
        let b = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(*a, *b);
    }

    #[test]
    fn each_private_folder_is_new_and_closed_to_others() {
        let a = private_dir().unwrap();
        let b = private_dir().unwrap();
        assert_ne!(a, b);
        for d in [&a, &b] {
            let m = std::fs::symlink_metadata(d).unwrap();
            assert!(m.is_dir());
            assert_eq!(m.permissions().mode() & 0o777, 0o700);
            assert!(fits(d.parent().unwrap()));
            std::fs::remove_dir(d).unwrap();
        }
    }

    #[test]
    fn a_socket_path_must_be_short_and_one_address() {
        assert!(fits(Path::new("/run/user/1000")));
        assert!(!fits(Path::new("/tmp/a,b")));
        assert!(!fits(Path::new("/tmp/a b")));
        assert!(!fits(Path::new("/tmp/\"a\"")));
        assert!(!fits(&PathBuf::from(format!("/{}", "x".repeat(80)))));
    }

    /// A stand-in on a socket in `dir`, inside this test process: answers
    /// every request with `reply`.
    fn stand_in(dir: &Path, reply: &'static [u8]) -> PathBuf {
        let sock = dir.join(SOCKET_NAME);
        let l = UnixListener::bind(&sock).unwrap();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { return };
                let mut buf = [0u8; 1024];
                let _ = c.read(&mut buf);
                let _ = c.write_all(reply);
            }
        });
        sock
    }

    #[test]
    fn health_reads_the_status_code() {
        let dir = tempfile::tempdir().unwrap();
        let sock = stand_in(dir.path(), b"HTTP/1.1 503 Service Unavailable\r\n\r\n");
        assert_eq!(health(&sock).unwrap(), 503);
    }

    #[test]
    fn the_process_on_the_other_end_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let sock = stand_in(dir.path(), b"HTTP/1.1 200 OK\r\n\r\n{}");
        let a = request(&sock, "/health", None).unwrap();
        assert_eq!((a.code, a.body.as_slice()), (200, b"{}".as_slice()));
        // The stand-in runs in this very process.
        assert_eq!(a.peer, i32::try_from(std::process::id()).ok());
    }

    #[test]
    fn a_status_line_split_across_reads_is_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join(SOCKET_NAME);
        let l = UnixListener::bind(&sock).unwrap();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0u8; 256];
            let _ = c.read(&mut buf).unwrap();
            c.write_all(b"HTTP/1.1 20").unwrap();
            c.flush().unwrap();
            std::thread::sleep(Duration::from_millis(50));
            c.write_all(b"0 OK\r\n\r\n{}").unwrap();
        });
        let a = request(&sock, "/health", None).unwrap();
        assert_eq!((a.code, a.body), (200, b"{}".to_vec()));
        t.join().unwrap();
    }

    #[test]
    fn half_an_answer_is_not_a_status() {
        assert!(parse_response(b"HTTP/1.1 20").is_err());
        assert!(parse_response(b"HTTP/1.1 20\r\n").is_err());
        assert!(parse_response(b"SSH-2.0 x\r\n").is_err());
        assert_eq!(parse_response(b"HTTP/1.0 503 X\r\n\r\n").unwrap().0, 503);
    }

    /// A server value around a `sleep` child, with a stand-in answering on
    /// its socket that says it is `id`.
    fn server_with(reply: &'static [u8], name: &str) -> LlamaServer {
        let dir = private_dir().unwrap();
        let socket = stand_in(&dir, reply);
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        LlamaServer {
            child: Arc::new(Mutex::new(child)),
            dir,
            socket,
            token: Zeroizing::new("t".into()),
            name: Zeroizing::new(name.into()),
            log: Arc::default(),
        }
    }

    const NAMED_SEGREDO: &[u8] = b"HTTP/1.1 200 OK\r\n\r\n{\"data\":[{\"id\":\"segredo\"}]}";

    #[test]
    fn a_program_that_is_not_our_child_is_refused_even_knowing_the_name() {
        // Wrong name and wrong process.
        let s = server_with(NAMED_SEGREDO, "outro");
        assert!(!s.answers_to_its_name());
        // Right name, but the answer comes from this test process, not
        // from the child the server value started.
        let s = server_with(NAMED_SEGREDO, "segredo");
        assert!(!s.answers_to_its_name());
        assert!(matches!(
            s.wait_ready(Duration::from_secs(5), &|| true),
            Err(AskError::Server(ref m)) if m == NOT_OURS
        ));
    }

    #[test]
    fn a_server_that_lets_a_wrong_token_in_is_not_ours() {
        let answer = |code, body: &[u8]| Answer {
            code,
            body: body.to_vec(),
            peer: None,
        };
        let named = br#"{"data":[{"id":"segredo"}]}"#;
        // Turns the stranger away, lets us in, knows the name.
        assert!(knows_its_key_and_name(
            &answer(401, b""),
            &answer(200, named),
            "segredo"
        ));
        // Read no key: lets everyone in.
        assert!(!knows_its_key_and_name(
            &answer(200, named),
            &answer(200, named),
            "segredo"
        ));
        // Refuses us too, or does not know the name.
        assert!(!knows_its_key_and_name(
            &answer(401, b""),
            &answer(401, b""),
            "segredo"
        ));
        assert!(!knows_its_key_and_name(
            &answer(401, b""),
            &answer(200, named),
            "outro"
        ));
    }

    #[test]
    fn only_our_running_child_counts_as_the_server() {
        let s = server_with(NAMED_SEGREDO, "segredo");
        let id = i32::try_from(s.child.lock().unwrap().id()).unwrap();
        assert!(s.is_our_child(Some(id)));
        assert!(!s.is_our_child(Some(id + 1)));
        assert!(!s.is_our_child(None));
        s.stop();
        assert!(!s.is_our_child(Some(id)), "a stopped child is nobody");
    }

    #[test]
    fn the_token_is_not_written_to_a_program_that_is_not_our_child() {
        let dir = private_dir().unwrap();
        let sock = dir.join(SOCKET_NAME);
        let l = UnixListener::bind(&sock).unwrap();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut got = Vec::new();
            let _ = c.read_to_end(&mut got);
            got
        });
        // The listener is this test process; the check wants another.
        let check = PeerCheck::only(std::process::id() + 1);
        let r = request(&sock, "/v1/models", Some(("segredo", &check)));
        assert!(matches!(r, Err(ref e) if e.kind() == std::io::ErrorKind::PermissionDenied));
        assert!(t.join().unwrap().is_empty(), "not a byte went out");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_peer_check_follows_the_server_until_it_stops() {
        let s = server_with(NAMED_SEGREDO, "segredo");
        let check = s.peer_check();
        let id = i32::try_from(s.child.lock().unwrap().id()).unwrap();
        assert!(check.is_ours(Some(id)));
        assert!(!check.is_ours(Some(id + 1)));
        s.stop();
        assert!(!check.is_ours(Some(id)));
    }

    #[test]
    fn stop_kills_the_process_and_removes_its_folder_while_others_hold_it() {
        let s = Arc::new(server_with(NAMED_SEGREDO, "segredo"));
        let held = Arc::clone(&s);
        let dir = s.dir.clone();
        assert!(held.is_running());
        assert!(dir.is_dir());
        s.stop();
        assert!(
            !held.is_running(),
            "an answer holding it does not keep it alive"
        );
        assert!(!dir.exists(), "the private folder goes with it");
        s.stop();
    }

    #[test]
    fn a_cancelled_start_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        // Not runnable: spawning it would be an error, so `Cancelled` shows
        // the check came first.
        let cfg = fake_server(dir.path(), "");
        std::fs::set_permissions(&cfg.exe, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            LlamaServer::start(&cfg, || false),
            Err(AskError::Cancelled)
        ));
    }

    #[test]
    fn a_start_refused_by_its_gate_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake_server(dir.path(), "");
        let r = LlamaServer::start_with(&cfg, || true, |_spawn| Err(AskError::Cancelled));
        assert!(matches!(r, Err(AskError::Cancelled)));
    }

    #[test]
    fn the_server_gets_an_empty_environment_and_a_socket_in_a_closed_folder() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("visto");
        // Writes down what it was given (its pipe first, which the app
        // closes right after writing), then stands for a model loading.
        let script = format!(
            "#!/bin/sh\ncat > '{o}.key'\nfor a in \"$@\"; do echo \"$a\"; done > '{o}.args'\n/usr/bin/env > '{o}.env'\nexec sleep 30\n",
            o = out.display()
        );
        let cfg = fake_server(dir.path(), &script);
        let env_file = out.with_extension("env");
        let seen = env_file.clone();
        let r = LlamaServer::start(&cfg, move || {
            !std::fs::read_to_string(&seen).is_ok_and(|e| e.ends_with('\n'))
        });
        assert!(matches!(r, Err(AskError::Cancelled)), "{r:?}");

        let env = std::fs::read_to_string(&env_file).unwrap();
        let keys: Vec<&str> = env.lines().filter_map(|l| l.split('=').next()).collect();
        // Besides what the shell itself sets, only the name (and the
        // temporary folder, if the app has one). The token is not there.
        let shell = ["PWD", "SHLVL", "_", "OLDPWD"];
        for k in &keys {
            assert!(
                ENV_KEPT.contains(k) || shell.contains(k) || *k == "LLAMA_ARG_ALIAS",
                "{k} chegou ao servidor"
            );
        }
        assert!(keys.contains(&"LLAMA_ARG_ALIAS"));
        assert!(!env.contains("LLAMA_API_KEY"), "{env}");
        assert!(!env.contains("PATH="), "{env}");

        let args = std::fs::read_to_string(out.with_extension("args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        let host = args[args.iter().position(|a| *a == "--host").unwrap() + 1];
        assert!(host.ends_with("/s.sock"), "{host}");
        assert!(!args.contains(&"--port"));
        // The token came down the pipe, one line, and never as an argument.
        let file = args[args.iter().position(|a| *a == "--api-key-file").unwrap() + 1];
        assert_eq!(file, "/dev/stdin");
        let key = std::fs::read_to_string(out.with_extension("key")).unwrap();
        let token = key.strip_suffix('\n').unwrap();
        assert!(token.len() >= 32 && !token.contains('\n'), "{key:?}");
        assert!(!args.iter().any(|a| a.contains(token)));
        assert!(!env.contains(token));
        // The folder was closed while it lived, and is gone after the stop.
        let folder = Path::new(host).parent().unwrap();
        assert!(!folder.exists(), "a pasta privada deveria ter sumido");
    }

    /// Phase 20, deliverable 3c: an embedding server with images on gets
    /// the projector beside the model, and one without gets none.
    #[test]
    fn the_projector_is_passed_only_when_images_are_on() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("visto");
        let script = format!(
            "#!/bin/sh\ncat > /dev/null\nfor a in \"$@\"; do echo \"$a\"; done > '{o}.tmp'\nmv '{o}.tmp' '{o}.args'\nexec sleep 30\n",
            o = out.display()
        );
        let base = fake_server(dir.path(), &script);
        let args_file = out.with_extension("args");
        let args_of = |cfg: ServerConfig| -> Vec<String> {
            let _ = std::fs::remove_file(&args_file);
            let seen = args_file.clone();
            let r = LlamaServer::start(&cfg, move || !seen.exists());
            assert!(matches!(r, Err(AskError::Cancelled)), "{r:?}");
            let args = std::fs::read_to_string(&args_file).unwrap();
            args.lines().map(str::to_owned).collect()
        };
        let text = ServerConfig::for_embeddings(base.exe.clone(), base.model, 1);
        assert!(!args_of(text.clone()).iter().any(|a| a == "--mmproj"));
        let proj = dir.path().join("mmproj.gguf");
        let args = args_of(text.with_mmproj(proj.clone()));
        let at = args.iter().position(|a| a == "--mmproj").unwrap();
        assert_eq!(args[at + 1], proj.display().to_string());
        assert!(args.iter().any(|a| a == "--embeddings"));
    }

    #[test]
    fn a_loading_server_kept_by_its_gate_can_be_killed_from_outside() {
        let dir = tempfile::tempdir().unwrap();
        // Never answers: it stands for a model still loading.
        let cfg = fake_server(dir.path(), "#!/bin/sh\nexec sleep 30\n");
        let kept: Arc<Mutex<Option<Arc<LlamaServer>>>> = Arc::default();
        let killer = {
            let kept = Arc::clone(&kept);
            std::thread::spawn(move || {
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(10) {
                    if let Some(s) = kept.lock().unwrap().as_ref() {
                        s.stop();
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            })
        };
        let t = Instant::now();
        let r = LlamaServer::start_with(
            &cfg,
            || true,
            |spawn| {
                let mut k = kept.lock().unwrap();
                let s = Arc::new(spawn()?);
                *k = Some(Arc::clone(&s));
                Ok(s)
            },
        );
        killer.join().unwrap();
        assert!(
            matches!(r, Err(AskError::Server(ref m)) if m.contains("parou")),
            "{r:?}"
        );
        assert!(t.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_missing_program_or_model_is_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = ServerConfig::new(dir.path().join("nada"), dir.path().join("m.gguf"), 1);
        let e = LlamaServer::start(&cfg, || true).unwrap_err();
        assert!(matches!(e, AskError::Server(ref m) if m.contains("não está")));
        let exe = dir.path().join("srv");
        std::fs::write(&exe, b"").unwrap();
        let cfg = ServerConfig::new(exe, dir.path().join("m.gguf"), 1);
        assert!(matches!(
            LlamaServer::start(&cfg, || true),
            Err(AskError::NotInstalled)
        ));
    }
}
