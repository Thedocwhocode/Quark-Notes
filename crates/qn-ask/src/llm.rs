//! The model behind the answer, as a narrow interface.
//!
//! The pipeline only needs one thing from a language model: given the
//! instruction and the message, stream text back until it is done or told
//! to stop. Tests use a stand-in that answers from a script; the app uses
//! [`RigLlm`], which talks to the local llama-server through Rig's
//! llama.cpp provider.

use std::ops::ControlFlow;

use crate::Result;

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
}

/// A scripted model for tests: always answers `reply`, in small pieces.
#[derive(Clone, Debug, Default)]
pub struct ScriptedLlm {
    pub reply: String,
    /// What it was last asked, to check the prompt.
    pub seen: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>>,
}

impl ScriptedLlm {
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
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) =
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
}

#[cfg(feature = "llm")]
pub use rig::RigLlm;

#[cfg(feature = "llm")]
mod rig {
    use std::ops::ControlFlow;
    use std::time::Duration;

    use futures::StreamExt;
    use rig_core::completion::CompletionRequest;
    use rig_core::providers::llamacpp::LLAMA_CPP;
    use rig_core::providers::openai::OpenAIConfig;
    use rig_core::providers::openai::wire::{Chat, LLAMACPP};
    use rig_core::streaming::{Item, StreamEvent};

    use super::Llm;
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
            let http = PrivateSocket {
                path: std::sync::Arc::new(socket.to_path_buf()),
                check,
            };
            let mut cfg = OpenAIConfig::with_key(&LLAMACPP, token.to_owned());
            // Only the path counts; the host is never looked up.
            cfg.base_url = "http://localhost/v1".to_owned();
            let model = cfg.connect(http).chat(LLAMA_CPP);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            Ok(Self { model, rt })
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
            let req = CompletionRequest::new(user.to_owned())
                .preamble(system.to_owned())
                .temperature(TEMPERATURE)
                .max_tokens(MAX_TOKENS);
            if !keep_going() {
                return Err(AskError::Cancelled);
            }
            self.rt.block_on(async {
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
                            None => return Ok(()),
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
                                // Dropping the stream closes the connection,
                                // and llama-server stops generating.
                                return Err(AskError::Cancelled);
                            }
                        }
                    }
                }
            })
        }
    }

    /// Rig's HTTP, done by hand over the server's socket so that each
    /// connection can be checked before anything is written to it.
    #[cfg(unix)]
    #[derive(Clone)]
    struct PrivateSocket {
        path: std::sync::Arc<std::path::PathBuf>,
        check: PeerCheck,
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
                tokio::spawn(async move {
                    let _ = conn.await;
                });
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

        async fn read_whole(body: Incoming) -> Result<Bytes> {
            Limited::new(body, MAX_BODY)
                .collect()
                .await
                .map(|c| c.to_bytes())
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
