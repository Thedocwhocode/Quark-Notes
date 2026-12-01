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
    use rig_reqwest::{ReqwestClient, reqwest};

    use super::Llm;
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
        /// the passages elsewhere.
        #[cfg(unix)]
        pub fn connect(socket: &std::path::Path, token: &str) -> Result<Self> {
            let http = reqwest::Client::builder()
                .unix_socket(socket.to_path_buf())
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(5))
                .build()
                .map_err(|e| AskError::Llm(e.to_string()))?;
            let mut cfg = OpenAIConfig::with_key(&LLAMACPP, token.to_owned());
            // Only the path counts; the host is never looked up.
            cfg.base_url = "http://localhost/v1".to_owned();
            let model = cfg.connect(ReqwestClient::from(http)).chat(LLAMA_CPP);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            Ok(Self { model, rt })
        }

        /// No private channel here yet, so no server to talk to.
        #[cfg(not(unix))]
        pub fn connect(_socket: &std::path::Path, _token: &str) -> Result<Self> {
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
        let llm = super::RigLlm::connect(&sock, "senha").unwrap();
        let _ = llm.complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true);
        let req = heard.join().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions"), "{req}");
        assert!(req.contains("Bearer senha"), "{req}");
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
