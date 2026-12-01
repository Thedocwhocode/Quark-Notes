//! The local llama-server: started by the app, reachable only by the app.
//!
//! Three locks keep the model to ourselves. It listens on 127.0.0.1 only,
//! so nothing outside this computer can reach it. Its port is picked at
//! random for each run, so no other program can count on finding it. And
//! every request must carry a token generated at start, which lives only
//! in this process's memory (handed to the server through its environment,
//! never on the command line where other users could read it).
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
    child: Child,
    port: u16,
    token: Zeroizing<String>,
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
    pub fn start(cfg: &ServerConfig, keep_going: impl Fn() -> bool) -> Result<Self> {
        if !cfg.exe.is_file() {
            return Err(AskError::Server(format!(
                "o servidor de modelo não está em {}",
                cfg.exe.display()
            )));
        }
        if !cfg.model.is_file() {
            return Err(AskError::NotInstalled);
        }
        let token = new_token()?;
        let mut last = None;
        for _ in 0..PORT_TRIES {
            let port = free_port()?;
            let mut server = Self::spawn(cfg, port, token.clone())?;
            match server.wait_ready(cfg.load_timeout, &keep_going) {
                Ok(()) => return Ok(server),
                Err(AskError::Server(why)) if server.exited() && why.contains("bind") => {
                    last = Some(AskError::Server(why));
                }
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| AskError::Server("sem porta livre".into())))
    }

    fn spawn(cfg: &ServerConfig, port: u16, token: Zeroizing<String>) -> Result<Self> {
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
        let log = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_LINES)));
        if let Some(err) = child.stderr.take() {
            let log = Arc::clone(&log);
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
        Ok(Self {
            child,
            port,
            token,
            log,
        })
    }

    fn wait_ready(&mut self, timeout: Duration, keep_going: &impl Fn() -> bool) -> Result<()> {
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
                return Ok(());
            }
            if start.elapsed() > timeout {
                return Err(AskError::Server(
                    "o modelo demorou demais para carregar".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// The server's process has ended.
    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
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
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The status code of `GET /health`, over a plain socket: this check must
/// not depend on an HTTP client that could be routed through a proxy.
pub fn health(port: u16) -> std::io::Result<u16> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")?;
    let mut head = [0u8; 64];
    let n = s.read(&mut head)?;
    let line = String::from_utf8_lossy(&head[..n]);
    line.split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| std::io::Error::other("resposta sem status"))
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
