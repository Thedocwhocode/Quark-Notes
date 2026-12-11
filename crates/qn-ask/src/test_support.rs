//! Test doubles shared by the modules' own tests.

use std::ops::ControlFlow;
use std::sync::Mutex;

use crate::{AskError, Ended, Llm, Result};

/// Where a reply's text goes, as [`Llm::complete`] takes it.
type Sink<'a> = &'a mut dyn FnMut(&str) -> ControlFlow<()>;
/// Whether the caller still wants the reply, as [`Llm::complete`] takes it.
type KeepGoing<'a> = &'a dyn Fn() -> bool;

/// A model that answers each call with the next reply in the list, and
/// keeps what it was asked and the budget of each long call. It stops
/// with [`AskError::Cancelled`] when told to stop or when the sink breaks.
pub(crate) struct Replies {
    left: Mutex<Vec<String>>,
    /// What each call was asked: (system, user).
    pub(crate) asked: Mutex<Vec<(String, String)>>,
    /// The `max_tokens` of each [`Llm::complete_long`] call.
    pub(crate) budgets: Mutex<Vec<u64>>,
    /// Which replies, by place, end as cut off for length.
    cut: Vec<bool>,
}

impl Replies {
    /// Replies that all end whole.
    pub(crate) fn new(replies: &[&str]) -> Self {
        Self::cut_at(replies, &[])
    }

    /// Replies where `cut[n]` says the n-th one ran out of room.
    pub(crate) fn cut_at(replies: &[&str], cut: &[bool]) -> Self {
        let mut left: Vec<String> = replies.iter().map(|r| (*r).to_owned()).collect();
        left.reverse();
        Self {
            left: Mutex::new(left),
            asked: Mutex::new(Vec::new()),
            budgets: Mutex::new(Vec::new()),
            cut: cut.to_vec(),
        }
    }

    /// The user side of each call, in order.
    pub(crate) fn users(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|(_, user)| user.clone())
            .collect()
    }
}

impl Llm for Replies {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: Sink<'_>,
        keep_going: KeepGoing<'_>,
    ) -> Result<()> {
        self.asked
            .lock()
            .unwrap()
            .push((system.to_owned(), user.to_owned()));
        if !keep_going() {
            return Err(AskError::Cancelled);
        }
        let reply = self.left.lock().unwrap().pop().expect("one reply per call");
        if sink(&reply).is_break() {
            return Err(AskError::Cancelled);
        }
        Ok(())
    }

    fn complete_long(
        &self,
        max_tokens: u64,
        system: &str,
        user: &str,
        sink: Sink<'_>,
        keep_going: KeepGoing<'_>,
    ) -> Result<Ended> {
        self.budgets.lock().unwrap().push(max_tokens);
        self.complete(system, user, sink, keep_going)?;
        let n = self.asked.lock().unwrap().len() - 1;
        Ok(if self.cut.get(n).copied().unwrap_or(false) {
            Ended::Cut
        } else {
            Ended::Whole
        })
    }
}

/// A server on this computer that answers each request in turn with the
/// next `(status line, body)` of `replies`, `delay` after reading it, with
/// `headers` (each ending in "\r\n") between the status line and the
/// length. Gives back its address ("http://127.0.0.1:port") and each
/// request's first line and headers as it read them.
#[cfg(feature = "consulta")]
pub(crate) fn serve_http(
    replies: Vec<(String, String)>,
    delay: std::time::Duration,
    headers: &'static str,
) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (head, body) in replies {
            let Ok((mut c, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(c.try_clone().unwrap());
            let mut request = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                request.push_str(&line);
            }
            let _ = tx.send(request);
            std::thread::sleep(delay);
            let _ = write!(
                c,
                "{head}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (base, rx)
}

/// A server on this computer that takes one connection and says nothing
/// for `hold` before closing it, to test giving up on a slow answer.
/// Gives back its address ("http://127.0.0.1:port") and a channel that
/// gets a word once the connection was taken: a test that waits on it
/// knows the client did reach the server and gave up on the wait, rather
/// than failing to connect at all.
#[cfg(feature = "consulta")]
pub(crate) fn silent_server(hold: std::time::Duration) -> (String, std::sync::mpsc::Receiver<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (c, _) = listener
            .accept()
            .expect("the stand-in server takes the connection");
        let _ = tx.send(());
        std::thread::sleep(hold);
        drop(c);
    });
    (base, rx)
}

/// The address ("http://127.0.0.1:port") of a port on this computer that
/// nothing listens on: it was taken and let go.
#[cfg(feature = "consulta")]
pub(crate) fn dead_address() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}
