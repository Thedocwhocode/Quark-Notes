//! The model behind the answer, as a narrow interface.
//!
//! The pipeline only needs one thing from a language model: given the
//! instruction and the message, stream text back until it is done or told
//! to stop. Tests use a stand-in that answers from a script; the app uses
//! [`RigLlm`], which talks to the local llama-server through Rig's
//! llama.cpp provider.

use std::ops::ControlFlow;

use zeroize::Zeroizing;

use crate::Result;

/// How a reply came to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The model finished what it had to say.
    Whole,
    /// The model ran out of the room it was given (`max_tokens`): the
    /// last line may stop in the middle of a word.
    Cut,
}

pub trait Llm: Send + Sync {
    /// Streams the reply to `user` under `system`. Each piece of text goes
    /// to `sink`; `ControlFlow::Break` from it, or `false` from
    /// `keep_going` (asked a few times a second, also while the model is
    /// still reading the passages), stops with [`crate::AskError::Cancelled`].
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<()>;

    /// [`Llm::complete`] with room for a longer reply than an answer
    /// needs, up to about `max_tokens` tokens: a diagram is a few dozen
    /// short lines, and cut short it is no diagram at all. A model with
    /// no such limit of its own ignores it. The answer says whether the
    /// reply ended or ran out of room, so a half-written last line is not
    /// taken for a whole one.
    ///
    /// No default on purpose: a wrapper that forwarded only `complete`
    /// once dropped the budget without a word, like a relay runner who
    /// passes on the baton but not the message. Every `Llm` now says
    /// what it does with the budget.
    fn complete_long(
        &self,
        max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<Ended>;
}

/// Writes the [`Llm::complete_long`] of a test model with no budget of its
/// own: it answers as [`Llm::complete`] does and says the reply ended
/// ([`Ended::Whole`]). Named in each `impl` that uses it, so every `Llm`
/// still says what it does with the budget (see the trait), without the
/// same seven-line forwarder copied into every test.
#[doc(hidden)]
#[macro_export]
macro_rules! long_reply_is_whole {
    () => {
        fn complete_long(
            &self,
            _max_tokens: u64,
            system: &str,
            user: &str,
            sink: &mut dyn FnMut(&str) -> ::std::ops::ControlFlow<()>,
            keep_going: &dyn Fn() -> bool,
        ) -> $crate::Result<$crate::Ended> {
            self.complete(system, user, sink, keep_going)?;
            Ok($crate::Ended::Whole)
        }
    };
}

/// Asks for a long reply ([`Llm::complete_long`] with `max_tokens`) and
/// gathers it, stopping the model as soon as the text would pass `cap`
/// bytes: the text keeps its first `cap` bytes, cut at a character start.
/// It is gathered in a buffer sized for `cap` from the start, so it never
/// moves in memory and a caller that wipes it wipes the only copy.
/// Returns how the call ended, the text, and whether it was stopped for
/// the cap (the call then ends in [`crate::AskError::Cancelled`]). Each
/// caller decides what a reply stopped that way is still good for.
pub(crate) fn capped_reply(
    llm: &dyn Llm,
    max_tokens: u64,
    system: &str,
    user: &str,
    cap: usize,
    keep_going: &dyn Fn() -> bool,
) -> (Result<Ended>, String, bool) {
    let mut reply = String::with_capacity(cap);
    let mut full = false;
    let outcome = llm.complete_long(
        max_tokens,
        system,
        user,
        &mut |piece| {
            let room = cap - reply.len();
            if piece.len() > room {
                // Only what fits: the rest would have been cut anyway.
                reply.push_str(&piece[..piece.floor_char_boundary(room)]);
                full = true;
                ControlFlow::Break(())
            } else {
                reply.push_str(piece);
                ControlFlow::Continue(())
            }
        },
        keep_going,
    );
    (outcome, reply, full)
}

/// A draft's reply: [`capped_reply`] (at most `cap` bytes), with whether
/// it was cut (by the cap or by the server's token budget), in a buffer
/// that wipes itself. A reply stopped only for the cap is used as far as
/// it goes; a stop the caller asked for stays an error. Shared by the text
/// tools and the meeting minutes, which read a cut reply the same way: its
/// last line may be half a line.
pub(crate) fn draft_reply(
    llm: &dyn Llm,
    max_tokens: u64,
    system: &str,
    user: &str,
    cap: usize,
    keep_going: &dyn Fn() -> bool,
) -> Result<(Zeroizing<String>, bool)> {
    let (outcome, reply, full) = capped_reply(llm, max_tokens, system, user, cap, keep_going);
    let reply = Zeroizing::new(reply);
    match outcome {
        // Cut for length, not stopped: used as far as it goes.
        Err(crate::AskError::Cancelled) if full && keep_going() => Ok((reply, true)),
        Err(e) => Err(e),
        // The server stopped it at the budget: its last line may be half
        // a line, so it is treated as cut too.
        Ok(Ended::Cut) => Ok((reply, true)),
        Ok(Ended::Whole) => Ok((reply, full)),
    }
}

/// A scripted model for tests: always answers `reply`, in small pieces.
#[derive(Clone, Debug, Default)]
pub struct ScriptedLlm {
    pub reply: String,
    /// Says the reply ran out of room once it is all sent, as a model
    /// stopped by `max_tokens` would.
    pub cut: bool,
    /// What it was last asked, to check the prompt.
    pub seen: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>>,
}

impl ScriptedLlm {
    /// A scripted model that always answers `reply`.
    pub fn new(reply: &str) -> Self {
        Self {
            reply: reply.into(),
            ..Default::default()
        }
    }
}

impl Llm for ScriptedLlm {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<()> {
        *self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((system.to_owned(), user.to_owned()));
        if !keep_going() {
            return Err(crate::AskError::Cancelled);
        }
        let mut piece = String::new();
        for c in self.reply.chars() {
            piece.push(c);
            if piece.len() >= 4 {
                if !keep_going() || sink(&piece).is_break() {
                    return Err(crate::AskError::Cancelled);
                }
                piece.clear();
            }
        }
        if !piece.is_empty() && (!keep_going() || sink(&piece).is_break()) {
            return Err(crate::AskError::Cancelled);
        }
        Ok(())
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<Ended> {
        self.complete(system, user, sink, keep_going)?;
        Ok(if self.cut { Ended::Cut } else { Ended::Whole })
    }
}

/// A scripted model for tests that answers each call with the next reply
/// of its list, in small pieces, and the last one again once the list is
/// spent: for a task that asks the model more than once with different
/// questions (classify, then read).
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct ScriptedReplies {
    left: std::sync::Mutex<std::collections::VecDeque<String>>,
    last: std::sync::Mutex<String>,
    /// What it was asked, in order: (system, user).
    pub asked: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
}

impl ScriptedReplies {
    /// A scripted model that gives these replies in order, one per question.
    pub fn new(replies: &[&str]) -> Self {
        Self {
            left: std::sync::Mutex::new(
                replies
                    .iter()
                    .map(std::string::ToString::to_string)
                    .collect(),
            ),
            ..Default::default()
        }
    }
}

impl Llm for ScriptedReplies {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<()> {
        self.asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((system.to_owned(), user.to_owned()));
        let reply = {
            let mut last = self
                .last
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(next) = self
                .left
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front()
            {
                *last = next;
            }
            last.clone()
        };
        ScriptedLlm::new(&reply).complete(system, user, sink, keep_going)
    }

    crate::long_reply_is_whole!();
}

#[cfg(feature = "llm")]
pub use rig::RigLlm;

#[cfg(feature = "llm")]
mod rig {
    use std::ops::ControlFlow;
    use std::time::Duration;

    use futures::StreamExt;
    use rig_core::completion::{CompletionRequest, FinishReason};
    use rig_core::providers::llamacpp::LLAMA_CPP;
    use rig_core::providers::openai::OpenAIConfig;
    use rig_core::providers::openai::wire::{Chat, LLAMACPP};
    use rig_core::streaming::{Item, StreamEvent};

    use super::{Ended, Llm};
    use crate::sidecar::PeerCheck;
    use crate::{AskError, Result};

    /// Longest answer, in tokens: a few cited sentences fit with room.
    const MAX_TOKENS: u64 = 512;
    /// Low, so the same question over the same notes gives nearly the
    /// same answer.
    const TEMPERATURE: f64 = 0.2;

    /// llama-server through Rig, on a private runtime so callers stay
    /// synchronous.
    pub struct RigLlm {
        model: rig_core::Model<Chat>,
        rt: tokio::runtime::Runtime,
        /// The tasks that drive each connection. The runtime runs them only
        /// inside `block_on`, so a dropped reply does not close its socket
        /// by itself: [`RigLlm::complete`] ends them before it returns.
        conns: Conns,
        /// One question at a time on this runtime, so ending the connections
        /// of one never cuts off another's.
        calls: std::sync::Mutex<()>,
    }

    /// The connection tasks still open, shared with the socket client.
    type Conns = std::sync::Arc<std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>>;

    /// Ends every connection task and waits until each has let go of its
    /// socket, so the server sees the connection close (and stops writing)
    /// now, not at the next question. Like hanging up the phone instead of
    /// just putting it down on the table.
    async fn hang_up(conns: &Conns) {
        let open = std::mem::take(
            &mut *conns
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for task in open {
            task.abort();
            let _ = task.await;
        }
    }

    impl RigLlm {
        /// Talks to the server this app started, over its private Unix
        /// socket and nothing else: no network address is ever dialled,
        /// so no proxy, DNS answer or redirect can send the question and
        /// the passages elsewhere. Every connection first asks the
        /// operating system who is on the other end and hangs up, before
        /// the token or a passage is written, unless `check` says it is
        /// our server.
        #[cfg(unix)]
        pub fn connect(socket: &std::path::Path, token: &str, check: PeerCheck) -> Result<Self> {
            let conns = Conns::default();
            let http = PrivateSocket {
                path: std::sync::Arc::new(socket.to_path_buf()),
                check,
                conns: std::sync::Arc::clone(&conns),
            };
            let mut cfg = OpenAIConfig::with_key(&LLAMACPP, token.to_owned());
            // Only the path counts; the host is never looked up.
            "http://localhost/v1".clone_into(&mut cfg.base_url);
            let model = cfg.connect(http).chat(LLAMA_CPP);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            Ok(Self {
                model,
                rt,
                conns,
                calls: std::sync::Mutex::new(()),
            })
        }

        /// No private channel here yet, so no server to talk to.
        #[cfg(not(unix))]
        pub fn connect(_socket: &std::path::Path, _token: &str, _check: PeerCheck) -> Result<Self> {
            Err(AskError::Llm(
                "o servidor de modelo ainda não roda no Windows".into(),
            ))
        }
    }

    impl Llm for RigLlm {
        fn complete(
            &self,
            system: &str,
            user: &str,
            sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
            keep_going: &dyn Fn() -> bool,
        ) -> Result<()> {
            // An answer cut at its limit is still shown as far as it goes.
            self.complete_long(MAX_TOKENS, system, user, sink, keep_going)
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
            let req = CompletionRequest::new(user.to_owned())
                .preamble(system.to_owned())
                .temperature(TEMPERATURE)
                .max_tokens(max_tokens);
            if !keep_going() {
                return Err(AskError::Cancelled);
            }
            let _one = self
                .calls
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            self.rt.block_on(async {
                let answer = self.talk(req, sink, keep_going).await;
                hang_up(&self.conns).await;
                answer
            })
        }
    }

    impl RigLlm {
        /// The question and the streamed answer; on return the stream is
        /// dropped and [`hang_up`] closes what it left open.
        async fn talk(
            &self,
            req: CompletionRequest,
            sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
            keep_going: &dyn Fn() -> bool,
        ) -> Result<Ended> {
            {
                let mut stream = self
                    .model
                    .stream(req)
                    .map_err(|e| AskError::Llm(e.to_string()))?;
                let mut tick = tokio::time::interval(Duration::from_millis(200));
                loop {
                    tokio::select! {
                        item = stream.next() => match item {
                            // Stop wins over a reply that happens to be
                            // ready at the same moment.
                            _ if !keep_going() => return Err(AskError::Cancelled),
                            None => break,
                            Some(Ok(Item::Event(StreamEvent::Text { text, .. }))) => {
                                if sink(&text).is_break() {
                                    return Err(AskError::Cancelled);
                                }
                            }
                            Some(Ok(_)) => {}
                            Some(Err(e)) => return Err(AskError::Llm(e.to_string())),
                        },
                        _ = tick.tick() => {
                            if !keep_going() {
                                // The stream is dropped here and the caller
                                // ends its connection task, so the socket
                                // closes and llama-server stops generating.
                                return Err(AskError::Cancelled);
                            }
                        }
                    }
                }
                // The server says why it stopped only at the end: "length"
                // is a reply that ran out of room. A server that says
                // nothing, or an end that cannot be read, counts as whole,
                // as the reply did before this was asked.
                Ok(match stream.finish().await {
                    Ok(r) if r.finish_reason() == Some(FinishReason::Length) => Ended::Cut,
                    _ => Ended::Whole,
                })
            }
        }
    }

    /// Rig's HTTP, done by hand over the server's socket so that each
    /// connection can be checked before anything is written to it.
    #[cfg(unix)]
    #[derive(Clone)]
    struct PrivateSocket {
        path: std::sync::Arc<std::path::PathBuf>,
        check: PeerCheck,
        conns: Conns,
    }

    #[cfg(unix)]
    #[allow(
        clippy::result_large_err,
        reason = "the error type is Rig's, which the trait fixes"
    )]
    mod private_socket {
        use std::future::Future;
        use std::time::Duration;

        use futures::StreamExt;
        use http_body_util::{BodyExt, BodyStream, Full, Limited};
        use hyper::body::Incoming;
        use hyper::header::{HOST, HeaderValue};
        use hyper_util::rt::TokioIo;
        use rig_core::http_client::{
            BoxedStream, Bytes, Error, HttpClientExt, LazyBody, MultipartForm, Request, Response,
            Result, StreamingResponse,
        };

        use super::PrivateSocket;
        use crate::sidecar::NOT_OURS;

        /// Longest wait for the socket to accept a connection.
        const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
        /// Most bytes read from a reply that is not streamed.
        const MAX_BODY: usize = 4 * 1024 * 1024;

        impl PrivateSocket {
            /// Connects, checks who answered, and only then sends `req`.
            async fn exchange(&self, req: Request<Bytes>) -> Result<Response<Incoming>> {
                let stream = tokio::time::timeout(
                    CONNECT_TIMEOUT,
                    tokio::net::UnixStream::connect(self.path.as_path()),
                )
                .await
                .map_err(|_| Error::transient("o servidor do modelo não atendeu"))?
                .map_err(Error::transient)?;
                let peer = stream.peer_cred().ok().and_then(|c| c.pid());
                if !self.check.is_ours(peer) {
                    return Err(Error::permanent(NOT_OURS));
                }
                let (mut sender, conn) =
                    hyper::client::conn::http1::handshake(TokioIo::new(stream))
                        .await
                        .map_err(Error::transient)?;
                let task = tokio::spawn(async move {
                    let _ = conn.await;
                });
                {
                    let mut open = self
                        .conns
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    open.retain(|t| !t.is_finished());
                    open.push(task);
                }
                let (mut parts, body) = req.into_parts();
                let target = parts
                    .uri
                    .path_and_query()
                    .map_or("/", |p| p.as_str())
                    .parse()
                    .map_err(|e: hyper::http::uri::InvalidUri| Error::Protocol(e.into()))?;
                parts.uri = target;
                parts
                    .headers
                    .insert(HOST, HeaderValue::from_static("localhost"));
                sender
                    .send_request(Request::from_parts(parts, Full::new(body)))
                    .await
                    .map_err(Error::transient)
            }
        }

        /// The whole response body, refused past `MAX_BODY` bytes.
        async fn read_whole(body: Incoming) -> Result<Bytes> {
            Limited::new(body, MAX_BODY)
                .collect()
                .await
                .map(http_body_util::Collected::to_bytes)
                .map_err(Error::transient)
        }

        /// A reply that is not a success, as Rig expects it.
        async fn refused(resp: Response<Incoming>) -> Error {
            let (parts, body) = resp.into_parts();
            let body = read_whole(body)
                .await
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            Error::non_success_with_details(parts.status, parts.headers, body)
        }

        impl HttpClientExt for PrivateSocket {
            fn send(
                &self,
                req: Request<Bytes>,
            ) -> impl Future<Output = Result<Response<LazyBody>>> + Send + 'static {
                let this = self.clone();
                async move {
                    let resp = this.exchange(req).await?;
                    if !resp.status().is_success() {
                        return Err(refused(resp).await);
                    }
                    let (parts, body) = resp.into_parts();
                    let body: LazyBody = Box::pin(read_whole(body));
                    Ok(Response::from_parts(parts, body))
                }
            }

            #[allow(
                clippy::manual_async_fn,
                reason = "the trait wants a 'static future, which an async fn on &self is not"
            )]
            fn send_multipart(
                &self,
                _req: Request<MultipartForm>,
            ) -> impl Future<Output = Result<Response<LazyBody>>> + Send + 'static {
                async { Err(Error::permanent("envio de arquivos não é usado aqui")) }
            }

            fn send_streaming(
                &self,
                req: Request<Bytes>,
            ) -> impl Future<Output = Result<StreamingResponse>> + Send {
                let this = self.clone();
                async move {
                    let resp = this.exchange(req).await?;
                    if !resp.status().is_success() {
                        return Err(refused(resp).await);
                    }
                    let (parts, body) = resp.into_parts();
                    let chunks = BodyStream::new(body).filter_map(|frame| async move {
                        match frame {
                            Ok(f) => f.into_data().ok().map(Ok),
                            Err(e) => Some(Err(Error::transient(e))),
                        }
                    });
                    let chunks: BoxedStream = Box::pin(chunks);
                    Ok(Response::from_parts(parts, chunks))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "llm", unix))]
    #[test]
    fn questions_go_down_the_socket_with_the_token() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let heard = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = vec![0u8; 64 * 1024];
            let n = c.read(&mut buf).unwrap();
            let _ = c.write_all(b"HTTP/1.1 500 X\r\nContent-Length: 0\r\n\r\n");
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        // The listener is this test process, playing the server.
        let check = crate::sidecar::PeerCheck::only(std::process::id());
        let llm = super::RigLlm::connect(&sock, "senha", check).unwrap();
        let _ = llm.complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true);
        let req = heard.join().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions"), "{req}");
        assert!(req.contains("Bearer senha"), "{req}");
    }

    /// A longer reply asks the server for more room than an answer gets.
    #[cfg(all(feature = "llm", unix))]
    #[test]
    fn a_long_reply_asks_for_its_own_token_budget() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let heard = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            c.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            // Reads the whole request by its own framing: the head up to
            // the blank line, then exactly Content-Length bytes of body. A
            // read that happens to end mid-body is no reason to stop.
            let mut got = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            let head_end = loop {
                if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
                let n = c.read(&mut buf).unwrap();
                assert!(n > 0, "connection closed before the head ended");
                got.extend_from_slice(&buf[..n]);
            };
            let head = String::from_utf8_lossy(&got[..head_end]).to_ascii_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .expect("the request says how long its body is")
                .trim()
                .parse()
                .unwrap();
            while got.len() < head_end + len {
                let n = c.read(&mut buf).unwrap();
                assert!(n > 0, "connection closed before the body ended");
                got.extend_from_slice(&buf[..n]);
            }
            let _ = c.write_all(b"HTTP/1.1 500 X\r\nContent-Length: 0\r\n\r\n");
            got[head_end..head_end + len].to_vec()
        });
        let check = crate::sidecar::PeerCheck::only(std::process::id());
        let llm = super::RigLlm::connect(&sock, "senha", check).unwrap();
        let _ = llm.complete_long(1024, "s", "u", &mut |_| ControlFlow::Continue(()), &|| true);
        let body = heard.join().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        // The number itself: a text search for 1024 would also pass 10240.
        assert_eq!(json["max_tokens"].as_u64(), Some(1024), "{json}");
    }

    /// The server's word on why the reply ended reaches the caller: a reply
    /// stopped by `max_tokens` ("length") is told apart from one that was
    /// done ("stop"), so its half-written last line is not kept as whole.
    #[cfg(all(feature = "llm", unix))]
    #[test]
    fn a_reply_that_ran_out_of_room_says_so() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        for (reason, want) in [("length", super::Ended::Cut), ("stop", super::Ended::Whole)] {
            let dir = tempfile::tempdir().unwrap();
            let sock = dir.path().join("s.sock");
            let l = UnixListener::bind(&sock).unwrap();
            let server = std::thread::spawn(move || {
                let (mut c, _) = l.accept().unwrap();
                let mut buf = vec![0u8; 64 * 1024];
                let _ = c.read(&mut buf).unwrap();
                let events = [
                    concat!(
                        "data: {\"id\":\"x\",\"object\":\"chat.completion.chunk\",",
                        "\"created\":0,\"model\":\"m\",\"choices\":[{\"index\":0,",
                        "\"delta\":{\"role\":\"assistant\",\"content\":\"- [ ] Envi\"},",
                        "\"finish_reason\":null}]}\n\n"
                    )
                    .to_owned(),
                    format!(
                        "data: {{\"id\":\"x\",\"object\":\"chat.completion.chunk\",\
                         \"created\":0,\"model\":\"m\",\"choices\":[{{\"index\":0,\
                         \"delta\":{{}},\"finish_reason\":\"{reason}\"}}]}}\n\n"
                    ),
                    "data: [DONE]\n\n".to_owned(),
                ];
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                    Transfer-Encoding: chunked\r\n\r\n";
                c.write_all(head.as_bytes()).unwrap();
                // The app may hang up as soon as it has the end of the answer,
                // before the last chunks are written: a write that meets the
                // closed socket ("broken pipe") is not a failure of the test.
                // What the app got is checked on its side.
                for e in events {
                    let _ = c.write_all(format!("{:x}\r\n{e}\r\n", e.len()).as_bytes());
                }
                let _ = c.write_all(b"0\r\n\r\n");
                // Held open until the app hangs up.
                let _ = c.read(&mut buf);
            });
            let check = crate::sidecar::PeerCheck::only(std::process::id());
            let llm = super::RigLlm::connect(&sock, "senha", check).unwrap();
            let mut got = String::new();
            let ended = llm
                .complete_long(
                    64,
                    "s",
                    "u",
                    &mut |t| {
                        got.push_str(t);
                        ControlFlow::Continue(())
                    },
                    &|| true,
                )
                .unwrap();
            assert_eq!(got, "- [ ] Envi");
            assert_eq!(ended, want, "{reason}");
            drop(llm);
            server.join().unwrap();
        }
    }

    /// Stop ends the connection at once: the server, in the middle of an
    /// answer, sees the socket close without a second question.
    #[cfg(all(feature = "llm", unix))]
    #[test]
    fn a_stopped_answer_closes_its_connection_now() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let heard = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = vec![0u8; 64 * 1024];
            let _ = c.read(&mut buf).unwrap();
            let chunk = concat!(
                "data: {\"id\":\"x\",\"object\":\"chat.completion.chunk\",",
                "\"created\":0,\"model\":\"m\",\"choices\":[{\"index\":0,",
                "\"delta\":{\"content\":\"Olá\"},\"finish_reason\":null}]}\n\n"
            );
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                Transfer-Encoding: chunked\r\n\r\n";
            c.write_all(head.as_bytes()).unwrap();
            c.write_all(format!("{:x}\r\n{chunk}\r\n", chunk.len()).as_bytes())
                .unwrap();
            // The answer is not over: wait for the app to hang up.
            c.set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            c.read(&mut buf).map_err(|e| e.kind())
        });
        let check = crate::sidecar::PeerCheck::only(std::process::id());
        let llm = super::RigLlm::connect(&sock, "senha", check).unwrap();
        let stop = AtomicBool::new(false);
        let r = llm.complete(
            "s",
            "u",
            &mut |_| {
                stop.store(true, Ordering::Relaxed);
                ControlFlow::Continue(())
            },
            &|| !stop.load(Ordering::Relaxed),
        );
        assert!(matches!(r, Err(crate::AskError::Cancelled)), "{r:?}");
        // End of file, not the ten-second wait running out.
        assert_eq!(heard.join().unwrap(), Ok(0));
    }

    /// Someone swapped the socket after the server came up: the question
    /// meets the impostor, and not a byte of it, token included, goes out.
    #[cfg(all(feature = "llm", unix))]
    #[test]
    fn a_swapped_socket_hears_nothing() {
        use std::io::Read;
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let heard = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut got = Vec::new();
            let _ = c.read_to_end(&mut got);
            got
        });
        // The server is some other process; this test is the impostor.
        let check = crate::sidecar::PeerCheck::only(std::process::id() + 1);
        let llm = super::RigLlm::connect(&sock, "senha", check).unwrap();
        let r = llm.complete("s", "segredo", &mut |_| ControlFlow::Continue(()), &|| true);
        assert!(
            matches!(r, Err(crate::AskError::Llm(ref m)) if m.contains(crate::sidecar::NOT_OURS)),
            "{r:?}"
        );
        assert!(heard.join().unwrap().is_empty(), "not a byte went out");
    }

    #[test]
    fn a_stopped_question_never_reaches_the_sink() {
        let llm = ScriptedLlm::new("");
        let mut heard = false;
        let r = llm.complete(
            "s",
            "u",
            &mut |_| {
                heard = true;
                ControlFlow::Continue(())
            },
            &|| false,
        );
        assert!(matches!(r, Err(crate::AskError::Cancelled)));
        assert!(!heard);
    }
}
