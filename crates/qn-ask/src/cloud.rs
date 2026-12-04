//! A model in the cloud, with the user's own key: Anthropic's Messages
//! API, streamed over HTTPS.
//!
//! The app answers on this computer by default. This is the other door,
//! opened only when the user pastes a key of their own and switches the
//! cloud on (see `qn_core::Workspace::cloud_key`). Whatever the job sends
//! the local model (the question and its passages, the note to
//! translate, the shapes to arrange) then goes to Anthropic instead, over
//! TLS, and nothing else: no account name, no device, no note that the
//! job did not already pick.
//!
//! It speaks raw HTTP because Rust has no official Anthropic SDK, and it
//! reuses the `ureq` client that already downloads the models, so the
//! cloud adds no crate to the build. Each reply streams as Server-Sent
//! Events; a background thread reads the socket and the caller polls its
//! Stop button between pieces, like a cook who checks the pot between
//! chopping, never with the knife in the air.

use std::io::{BufRead, BufReader, Read};
use std::ops::ControlFlow;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::Duration;

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::llm::{Ended, Llm};
use crate::{AskError, CloudProblem, Result};

/// The model the cloud answers with.
pub const CLOUD_MODEL: &str = "claude-opus-5-5";
const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Lets Anthropic hand a request its safety checks decline to another
/// model in the same call, instead of ending with nothing.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Room for an answer from [`Llm::complete`].
const ANSWER_TOKENS: u64 = 16_000;
/// The model thinks before it writes, and the thinking counts against
/// `max_tokens`: a 512-token budget for the board would otherwise be
/// spent before the first line.
const THINKING_ROOM: u64 = 16_000;
/// Longest silence on the socket before the reply is given up on. The
/// API sends a `ping` now and then, so a live stream never gets close.
const STALL_LIMIT: Duration = Duration::from_secs(120);
/// How often the Stop button is looked at while waiting for a piece.
const POLL: Duration = Duration::from_millis(200);

/// The cloud model, holding the user's key. Its `Debug` never shows the
/// key, and the copy is wiped from memory when the model is dropped.
pub struct CloudLlm {
    key: Zeroizing<String>,
    endpoint: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for CloudLlm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudLlm")
            .field("model", &CLOUD_MODEL)
            .field("key", &"<hidden>")
            .finish()
    }
}

impl CloudLlm {
    /// A client for Anthropic's API with this key, over HTTPS only.
    pub fn new(key: Zeroizing<String>) -> Self {
        Self::at(key, ENDPOINT, true)
    }

    /// A client for the API at `endpoint`; tests pass a local one with `https_only` off,
    /// which also bypasses any proxy.
    fn at(key: Zeroizing<String>, endpoint: &str, https_only: bool) -> Self {
        let mut config = ureq::Agent::config_builder()
            .https_only(https_only)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(STALL_LIMIT))
            // The reading thread ends on its own after the same silence,
            // even when nobody listens any more (after Stop).
            .timeout_per_read(Some(STALL_LIMIT));
        if !https_only {
            // Tests talk to a server on this machine, never through a proxy.
            config = config.proxy(None);
        }
        Self {
            key,
            endpoint: endpoint.to_owned(),
            agent: config.build().into(),
        }
    }

    /// Sends one streamed request and hands each piece of text to `sink`. A failed
    /// connection or a status other than 200 is a cloud error the person can read.
    fn stream(
        &self,
        max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<Ended> {
        if !keep_going() {
            return Err(AskError::Cancelled);
        }
        let body = json!({
            "model": CLOUD_MODEL,
            "max_tokens": max_tokens,
            "stream": true,
            "system": system,
            "messages": [{ "role": "user", "content": user }],
            "fallbacks": "default",
        });
        let resp = self
            .agent
            .post(&self.endpoint)
            .header("x-api-key", self.key.as_str())
            .header("anthropic-version", API_VERSION)
            .header("anthropic-beta", FALLBACK_BETA)
            .header("content-type", "application/json")
            .send(body.to_string())
            .map_err(|_| AskError::Cloud(CloudProblem::Unreachable))?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(AskError::Cloud(problem_for_status(status)));
        }
        read_events(
            lines_in_background(resp.into_body().into_reader()),
            sink,
            keep_going,
        )
    }
}

impl Llm for CloudLlm {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<()> {
        self.stream(ANSWER_TOKENS, system, user, sink, keep_going)
            .map(|_| ())
    }

    fn complete_long(
        &self,
        max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<Ended> {
        let room = max_tokens.saturating_add(THINKING_ROOM);
        self.stream(room, system, user, sink, keep_going)
    }
}

/// What an HTTP status other than 200 means for the person.
fn problem_for_status(status: u16) -> CloudProblem {
    match status {
        401 => CloudProblem::KeyRejected,
        402 => CloudProblem::NoCredit,
        403 => CloudProblem::NotAllowed,
        429 => CloudProblem::RateLimited,
        500..=599 => CloudProblem::Busy,
        _ => CloudProblem::Unexpected,
    }
}

/// What an `error` event in the stream means for the person.
fn problem_for_error(kind: &str) -> CloudProblem {
    match kind {
        "authentication_error" => CloudProblem::KeyRejected,
        "billing_error" => CloudProblem::NoCredit,
        "permission_error" => CloudProblem::NotAllowed,
        "rate_limit_error" => CloudProblem::RateLimited,
        "overloaded_error" | "api_error" => CloudProblem::Busy,
        _ => CloudProblem::Unexpected,
    }
}

/// Reads the body line by line on its own thread, so the caller can look
/// at the Stop button while the network is quiet. The thread ends at the
/// end of the body, on an error (a long silence is one), or as soon as
/// nobody listens: dropping the receiver drops the connection, and with
/// it the reply Anthropic was still writing.
fn lines_in_background(body: impl Read + Send + 'static) -> Receiver<std::io::Result<String>> {
    let (tx, rx) = sync_channel(16);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(body);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {
                    if tx.send(Ok(line)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        }
    });
    rx
}

/// Turns the event stream into text for `sink` and an ending. Only
/// `text_delta` pieces reach the sink: the model's thinking, and the
/// marker a fallback leaves, are not part of the reply.
fn read_events(
    lines: Receiver<std::io::Result<String>>,
    sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
    keep_going: &dyn Fn() -> bool,
) -> Result<Ended> {
    let mut stop_reason: Option<String> = None;
    loop {
        if !keep_going() {
            return Err(AskError::Cancelled);
        }
        let line = match lines.recv_timeout(POLL) {
            Ok(Ok(line)) => line,
            Ok(Err(_)) if !keep_going() => return Err(AskError::Cancelled),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                // The body ended (or broke) before `message_stop`: a
                // reply cut off on the way is no reply.
                return Err(AskError::Cloud(CloudProblem::Unreachable));
            }
            Err(RecvTimeoutError::Timeout) => continue,
        };
        let Some(data) = line.trim_end().strip_prefix("data:") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(data.trim_start()) else {
            return Err(AskError::Cloud(CloudProblem::Unexpected));
        };
        match event["type"].as_str() {
            Some("content_block_delta") => {
                let delta = &event["delta"];
                if delta["type"] == "text_delta"
                    && let Some(text) = delta["text"].as_str()
                    && !text.is_empty()
                    && (!keep_going() || sink(text).is_break())
                {
                    return Err(AskError::Cancelled);
                }
            }
            Some("message_delta") => {
                if let Some(r) = event["delta"]["stop_reason"].as_str() {
                    stop_reason = Some(r.to_owned());
                }
            }
            Some("error") => {
                let kind = event["error"]["type"].as_str().unwrap_or_default();
                return Err(AskError::Cloud(problem_for_error(kind)));
            }
            Some("message_stop") => {
                return match stop_reason.as_deref() {
                    // Check this before using the text: a reply declined
                    // half-way is not an answer, whatever came before.
                    Some("refusal") => Err(AskError::Cloud(CloudProblem::Refused)),
                    Some("max_tokens" | "model_context_window_exceeded") => Ok(Ended::Cut),
                    _ => Ok(Ended::Whole),
                };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    const KEY: &str = "sk-ant-api03-chave-de-teste-0123456789";

    /// A server on this machine that answers one request with `status`
    /// and `body`, and keeps what it was sent.
    fn fake(status: u16, body: &'static str) -> (String, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(String::new()));
        let kept = Arc::clone(&seen);
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(sock.try_clone().unwrap());
            let mut head = String::new();
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut req = vec![0u8; length];
            reader.read_exact(&mut req).unwrap();
            head.push_str(&String::from_utf8(req).unwrap());
            *kept.lock().unwrap() = head;
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(reply.as_bytes());
        });
        (url, seen)
    }

    fn llm(url: &str) -> CloudLlm {
        CloudLlm::at(Zeroizing::new(KEY.into()), url, false)
    }

    const WHOLE: &str = "event: message_start\n\
data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\"}}\n\n\
event: content_block_start\n\
data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"segredo\"}}\n\n\
event: ping\n\
data: {\"type\":\"ping\"}\n\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Olá, \"}}\n\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"mundo [1].\"}}\n\n\
event: message_delta\n\
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":9}}\n\n\
event: message_stop\n\
data: {\"type\":\"message_stop\"}\n\n";

    #[test]
    fn a_reply_streams_its_text_and_the_request_carries_the_key_and_the_job() {
        let (url, seen) = fake(200, WHOLE);
        let mut got = String::new();
        let ended = llm(&url)
            .complete_long(
                512,
                "Responda em português.",
                "Pergunta: oi",
                &mut |t| {
                    got.push_str(t);
                    ControlFlow::Continue(())
                },
                &|| true,
            )
            .unwrap();
        assert_eq!(ended, Ended::Whole);
        // The thinking stays out of the reply.
        assert_eq!(got, "Olá, mundo [1].");
        let req = seen.lock().unwrap().clone();
        let lower = req.to_ascii_lowercase();
        assert!(lower.contains(&format!("x-api-key: {}", KEY.to_ascii_lowercase())));
        assert!(lower.contains(&format!("anthropic-version: {API_VERSION}")));
        assert!(lower.contains(&format!("anthropic-beta: {FALLBACK_BETA}")));
        let body: Value = serde_json::from_str(&req[req.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body["model"], CLOUD_MODEL);
        assert_eq!(body["stream"], true);
        assert_eq!(body["max_tokens"], 512 + THINKING_ROOM);
        assert_eq!(body["system"], "Responda em português.");
        assert_eq!(
            body["messages"],
            json!([{ "role": "user", "content": "Pergunta: oi" }])
        );
        assert_eq!(body["fallbacks"], "default");
        // Nothing about who asks: only what the job picked.
        let keys: Vec<&String> = body.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 6, "unexpected fields in the request: {keys:?}");
    }

    #[test]
    fn running_out_of_room_says_cut() {
        let body = "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"flowchart TD\\nA --> B\"}}\n\n\
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\n\
data: {\"type\":\"message_stop\"}\n\n";
        let (url, _) = fake(200, body);
        let ended = llm(&url)
            .complete_long(64, "s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .unwrap();
        assert_eq!(ended, Ended::Cut);
    }

    #[test]
    fn a_refusal_is_an_error_even_after_some_text() {
        let body = "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Começo\"}}\n\n\
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n\n\
data: {\"type\":\"message_stop\"}\n\n";
        let (url, _) = fake(200, body);
        let err = llm(&url)
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .unwrap_err();
        assert!(
            matches!(err, AskError::Cloud(CloudProblem::Refused)),
            "{err:?}"
        );
    }

    #[test]
    fn statuses_and_stream_errors_become_plain_problems() {
        for (status, want) in [
            (401, CloudProblem::KeyRejected),
            (402, CloudProblem::NoCredit),
            (403, CloudProblem::NotAllowed),
            (429, CloudProblem::RateLimited),
            (529, CloudProblem::Busy),
            (400, CloudProblem::Unexpected),
        ] {
            let (url, _) = fake(status, "{\"type\":\"error\"}");
            let err = llm(&url)
                .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
                .unwrap_err();
            assert!(
                matches!(err, AskError::Cloud(p) if p == want),
                "{status}: {err:?}"
            );
        }
        let body = "data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        let (url, _) = fake(200, body);
        let err = llm(&url)
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .unwrap_err();
        assert!(
            matches!(err, AskError::Cloud(CloudProblem::Busy)),
            "{err:?}"
        );
    }

    #[test]
    fn a_stream_cut_off_before_its_end_is_no_reply() {
        let body = "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"meia \"}}\n\n";
        let (url, _) = fake(200, body);
        let err = llm(&url)
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .unwrap_err();
        assert!(
            matches!(err, AskError::Cloud(CloudProblem::Unreachable)),
            "{err:?}"
        );
    }

    #[test]
    fn stop_ends_the_reply_and_nothing_is_sent_once_stopped() {
        let (url, seen) = fake(200, WHOLE);
        let mut pieces = 0;
        let err = llm(&url)
            .complete(
                "s",
                "u",
                &mut |_| {
                    pieces += 1;
                    ControlFlow::Break(())
                },
                &|| true,
            )
            .unwrap_err();
        assert!(matches!(err, AskError::Cancelled));
        assert_eq!(pieces, 1);
        assert!(!seen.lock().unwrap().is_empty());

        // Stopped before it began: the request never leaves.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
        let err = llm(&url)
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| false)
            .unwrap_err();
        assert!(matches!(err, AskError::Cancelled));
        listener.set_nonblocking(true).unwrap();
        assert!(
            listener.accept().is_err(),
            "a connection was made after Stop"
        );
    }

    #[test]
    fn the_key_never_shows_in_debug_and_plain_http_is_refused() {
        let real = CloudLlm::new(Zeroizing::new(KEY.into()));
        assert!(!format!("{real:?}").contains(KEY));
        // The real client speaks HTTPS only: a downgraded address fails
        // before anything is sent.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
        let strict = CloudLlm::at(Zeroizing::new(KEY.into()), &url, true);
        let err = strict
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .unwrap_err();
        assert!(
            matches!(err, AskError::Cloud(CloudProblem::Unreachable)),
            "{err:?}"
        );
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err(), "plain HTTP reached the server");
    }
}
