//! The local llama-server: started by the app, reachable only by the app.
//!
//! Three locks keep the model to ourselves. It listens on 127.0.0.1 only,
//! so nothing outside this computer can reach it. Its port is picked at
//! random for each run, so no other program can count on finding it. And
//! every request must carry a token generated at start, which lives only
//! in this process's memory (handed to the server through its environment,
//! never on the command line where other users could read it).
//!
//! Before the first question the app also checks that whoever answers on
//! that port is the server it started, not a program that grabbed the
//! port in between: the server is given a second secret (its model name)
//! the same way, and must say it back.
//!
//! Think of a doorman hired for one evening: he works in a back room with
//! no street door, the room number changes every night, and he only opens
//! for whoever shows the password whispered to him when the shift began.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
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
}

impl ServerConfig {
    pub fn new(exe: PathBuf, model: PathBuf, threads: usize) -> Self {
        Self {
            exe,
            model,
            ctx: 8192,
            threads,
            load_timeout: Duration::from_secs(180),
        }
    }
}

/// Lines of the server's own log kept for error messages.
const LOG_LINES: usize = 40;
/// Tries with a fresh port when another program took the one picked.
const PORT_TRIES: usize = 3;

pub struct LlamaServer {
    child: Mutex<Child>,
    port: u16,
    token: Zeroizing<String>,
    /// The model name given to this server only, which it must say back.
    name: Zeroizing<String>,
    log: Arc<Mutex<VecDeque<String>>>,
}

impl std::fmt::Debug for LlamaServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlamaServer")
            .field("port", &self.port)
            .field("token", &"…")
            .finish()
    }
}

/// A free port on the loopback interface, chosen by the system.
pub fn free_port() -> Result<u16> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(l.local_addr()?.port())
}

/// 32 random bytes as hex: the per-run password.
pub fn new_token() -> Result<Zeroizing<String>> {
    let mut raw = Zeroizing::new([0u8; 32]);
    getrandom::fill(raw.as_mut()).map_err(|e| AskError::Server(format!("random: {e}")))?;
    let mut s = Zeroizing::new(String::with_capacity(64));
    for b in raw.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    Ok(s)
}

impl LlamaServer {
    /// Starts the server and waits until the model is loaded.
    /// `keep_going` is asked while waiting; `false` stops the start.
    pub fn start(cfg: &ServerConfig, keep_going: impl Fn() -> bool) -> Result<Arc<Self>> {
        Self::start_with(cfg, keep_going, |spawn| spawn().map(Arc::new))
    }

    /// [`LlamaServer::start`], with each process created through `admit`.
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
        let mut last = None;
        for _ in 0..PORT_TRIES {
            // Asked before each spawn too: a start cancelled while the
            // model file was being checked creates no process at all.
            if !keep_going() {
                return Err(AskError::Cancelled);
            }
            let port = free_port()?;
            // A fresh password each try: a program that took the port we
            // picked hears the one it was sent, and that one dies with
            // the try.
            let (token, name) = (new_token()?, new_token()?);
            let server = admit(&mut || Self::spawn(cfg, port, token.clone(), name.clone()))?;
            match server.wait_ready(cfg.load_timeout, &keep_going) {
                Ok(()) => return Ok(server),
                Err(AskError::Server(why))
                    if why == NOT_OURS || (server.exited() && why.contains("bind")) =>
                {
                    // Our child may still be alive, holding a password the
                    // program on its port has heard; whoever kept it (to
                    // kill it on a lock) must not keep it running.
                    server.stop();
                    last = Some(AskError::Server(why));
                }
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| AskError::Server("sem porta livre".into())))
    }

    fn spawn(
        cfg: &ServerConfig,
        port: u16,
        token: Zeroizing<String>,
        name: Zeroizing<String>,
    ) -> Result<Self> {
        let mut cmd = Command::new(&cfg.exe);
        cmd.arg("--model")
            .arg(&cfg.model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--ctx-size", &cfg.ctx.to_string()])
            .args(["--threads", &cfg.threads.to_string()])
            // One conversation at a time: the whole context goes to it.
            .args(["--parallel", "1"])
            // The answer is the pipeline's, not a chat app's.
            .arg("--no-webui")
            // Never reach for the network, even to fetch a model.
            .arg("--offline")
            // Thinking out loud costs seconds and adds nothing to a cited answer.
            .args(["--reasoning", "off"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // Settings the user's shell may carry for some other llama.cpp must
        // not reach this one (a host of 0.0.0.0, a model URL, a key file).
        for (k, _) in std::env::vars_os() {
            if let Some(k) = k.to_str()
                && (k.starts_with("LLAMA_") || k.starts_with("HF_"))
            {
                cmd.env_remove(k);
            }
        }
        cmd.env("LLAMA_API_KEY", token.as_str());
        cmd.env("LLAMA_ARG_ALIAS", name.as_str());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window flashing up behind the app.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| AskError::Server(format!("não consegui iniciar o servidor: {e}")))?;
        let err = child.stderr.take();
        // Owned (and so killed on drop) before anything else can fail.
        let server = Self {
            child: Mutex::new(child),
            port,
            token,
            name,
            log: Arc::new(Mutex::new(VecDeque::with_capacity(LOG_LINES))),
        };
        if let Some(err) = err {
            let log = Arc::clone(&server.log);
            std::thread::Builder::new()
                .name("llama-log".into())
                .spawn(move || {
                    for line in BufReader::new(err).lines().map_while(|l| l.ok()) {
                        let mut l = log.lock().unwrap_or_else(|p| p.into_inner());
                        if l.len() == LOG_LINES {
                            l.pop_front();
                        }
                        l.push_back(line);
                    }
                })?;
        }
        Ok(server)
    }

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
            // 503 while the model loads; refused before it listens.
            if let Ok(200) = health(self.port) {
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

    /// The program on our port knows the name only our server was given,
    /// and is still our running child.
    fn answers_to_its_name(&self) -> bool {
        let Ok((200, body)) = get(self.port, "/v1/models", Some(&self.token)) else {
            return false;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) else {
            return false;
        };
        let named = v["data"].as_array().is_some_and(|d| {
            d.iter()
                .any(|m| m["id"].as_str() == Some(self.name.as_str()))
        });
        named && self.is_running()
    }

    /// Kills the server's process now, even while others still hold this
    /// value (an answer being written): the model and whatever passages it
    /// still has in memory leave with it. Later requests fail at once.
    pub fn stop(&self) {
        let mut c = self.child.lock().unwrap_or_else(|p| p.into_inner());
        let _ = c.kill();
        let _ = c.wait();
    }

    /// The server's process has ended.
    pub fn exited(&self) -> bool {
        !self.is_running()
    }

    /// The server's process is still running.
    pub fn is_running(&self) -> bool {
        let mut c = self.child.lock().unwrap_or_else(|p| p.into_inner());
        matches!(c.try_wait(), Ok(None))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Where the OpenAI-shaped API answers.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    /// The last lines the server logged, for an error message.
    pub fn log_tail(&self) -> String {
        let l = self.log.lock().unwrap_or_else(|p| p.into_inner());
        l.iter()
            .rev()
            .take(5)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

impl Drop for LlamaServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Why a start was thrown away: another program answered on the port.
const NOT_OURS: &str = "outro programa respondeu na porta do servidor";
/// Most bytes read from one of these small answers.
const MAX_RESPONSE: usize = 256 * 1024;
/// Longest wait for one of them.
const RESPONSE_DEADLINE: Duration = Duration::from_secs(3);

/// The status code of `GET /health`.
pub fn health(port: u16) -> std::io::Result<u16> {
    get(port, "/health", None).map(|(code, _)| code)
}

/// `GET path` on the loopback port, over a plain socket: these checks must
/// not depend on an HTTP client that could be routed through a proxy. The
/// whole answer is read (HTTP/1.0: the server closes when done), up to a
/// size and a deadline.
fn get(port: u16, path: &str, token: Option<&str>) -> std::io::Result<(u16, Vec<u8>)> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))?;
    let mut req = Zeroizing::new(format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1\r\n"));
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes())?;
    let start = Instant::now();
    let mut all = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let left = RESPONSE_DEADLINE.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "resposta lenta demais",
            ));
        }
        s.set_read_timeout(Some(left))?;
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if all.len() + n > MAX_RESPONSE {
            return Err(std::io::Error::other("resposta grande demais"));
        }
        all.extend_from_slice(&buf[..n]);
    }
    parse_response(&all)
}

/// The status code and body of a whole HTTP/1.x answer.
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

#[cfg(test)]
mod tests {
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
    fn ports_are_free_loopback_ports() {
        let p = free_port().unwrap();
        assert!(p > 0);
        TcpListener::bind((Ipv4Addr::LOCALHOST, p)).unwrap();
    }

    #[test]
    fn health_reads_the_status_code() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0u8; 256];
            let _ = c.read(&mut buf).unwrap();
            c.write_all(b"HTTP/1.1 503 Service Unavailable\r\n\r\n")
                .unwrap();
        });
        assert_eq!(health(port).unwrap(), 503);
        t.join().unwrap();
    }

    #[test]
    fn a_status_line_split_across_reads_is_read_whole() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0u8; 256];
            let _ = c.read(&mut buf).unwrap();
            c.write_all(b"HTTP/1.1 20").unwrap();
            c.flush().unwrap();
            std::thread::sleep(Duration::from_millis(50));
            c.write_all(b"0 OK\r\n\r\n{}").unwrap();
        });
        assert_eq!(get(port, "/health", None).unwrap(), (200, b"{}".to_vec()));
        t.join().unwrap();
    }

    #[test]
    fn half_an_answer_is_not_a_status() {
        assert!(parse_response(b"HTTP/1.1 20").is_err());
        assert!(parse_response(b"HTTP/1.1 20\r\n").is_err());
        assert!(parse_response(b"SSH-2.0 x\r\n").is_err());
        assert_eq!(parse_response(b"HTTP/1.0 503 X\r\n\r\n").unwrap().0, 503);
    }

    /// A stand-in program on the port: answers health with 200 and the
    /// model list with `id`.
    #[cfg(unix)]
    fn impostor(id: &'static str) -> u16 {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut buf = [0u8; 1024];
                let _ = c.read(&mut buf).unwrap();
                let body = format!(r#"{{"data":[{{"id":"{id}"}}]}}"#);
                let _ = write!(c, "HTTP/1.1 200 OK\r\n\r\n{body}");
            }
        });
        port
    }

    #[cfg(unix)]
    fn server_on(port: u16, name: &str) -> LlamaServer {
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        LlamaServer {
            child: Mutex::new(child),
            port,
            token: Zeroizing::new("t".into()),
            name: Zeroizing::new(name.into()),
            log: Arc::default(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_the_program_that_knows_its_name_counts_as_ready() {
        let s = server_on(impostor("outro"), "segredo");
        assert!(!s.answers_to_its_name());
        assert!(matches!(
            s.wait_ready(Duration::from_secs(5), &|| true),
            Err(AskError::Server(ref m)) if m == NOT_OURS
        ));
        let s = server_on(impostor("segredo"), "segredo");
        assert!(s.answers_to_its_name());
        assert!(s.is_running());
        drop(s);
    }

    #[cfg(unix)]
    #[test]
    fn stop_kills_the_process_while_others_still_hold_the_server() {
        let s = Arc::new(server_on(impostor("segredo"), "segredo"));
        let held = Arc::clone(&s);
        assert!(held.is_running());
        s.stop();
        assert!(
            !held.is_running(),
            "an answer holding it does not keep it alive"
        );
        s.stop();
    }

    #[test]
    fn a_cancelled_start_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("srv");
        let model = dir.path().join("m.gguf");
        std::fs::write(&exe, b"").unwrap();
        std::fs::write(&model, b"").unwrap();
        // The program is not runnable: spawning it would be an error, so
        // `Cancelled` shows the check came first.
        let cfg = ServerConfig::new(exe, model, 1);
        assert!(matches!(
            LlamaServer::start(&cfg, || false),
            Err(AskError::Cancelled)
        ));
    }

    #[test]
    fn a_start_refused_by_its_gate_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("srv");
        let model = dir.path().join("m.gguf");
        std::fs::write(&exe, b"").unwrap();
        std::fs::write(&model, b"").unwrap();
        let cfg = ServerConfig::new(exe, model, 1);
        let r = LlamaServer::start_with(&cfg, || true, |_spawn| Err(AskError::Cancelled));
        assert!(matches!(r, Err(AskError::Cancelled)));
    }

    #[cfg(unix)]
    #[test]
    fn a_loading_server_kept_by_its_gate_can_be_killed_from_outside() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("srv");
        let model = dir.path().join("m.gguf");
        // Never answers: it stands for a model still loading.
        std::fs::write(&exe, b"#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(&model, b"").unwrap();
        let cfg = ServerConfig::new(exe, model, 1);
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
