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
        /// `base_url` must be the loopback address of the server this app
        /// started; anything else is refused.
        pub fn connect(base_url: &str, token: &str) -> Result<Self> {
            if !base_url.starts_with("http://127.0.0.1:") {
                return Err(AskError::Llm(format!(
                    "endereço fora desta máquina recusado: {base_url}"
                )));
            }
            // No proxy, even if the system has one, and no redirects: the
            // question and the passages must go to 127.0.0.1 and nowhere
            // else.
            let http = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(5))
                .build()
                .map_err(|e| AskError::Llm(e.to_string()))?;
            let mut cfg = OpenAIConfig::with_key(&LLAMACPP, token.to_owned());
            cfg.base_url = base_url.to_owned();
            let model = cfg.connect(ReqwestClient::from(http)).chat(LLAMA_CPP);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            Ok(Self { model, rt })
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
            self.rt.block_on(async {
                let mut stream = self
                    .model
                    .stream(req)
                    .map_err(|e| AskError::Llm(e.to_string()))?;
                let mut tick = tokio::time::interval(Duration::from_millis(200));
                loop {
                    tokio::select! {
                        item = stream.next() => match item {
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
