//! "Pergunte às notas": questions answered from the vault, with citations,
//! by a language model running on this computer.
//!
//! The work is a fixed pipeline, so the same question over the same notes
//! takes the same path every time:
//!
//! 1. `qn_core::Workspace::ask_passages` picks at most six passages by
//!    words and meaning (hybrid search).
//! 2. With no passage, the answer is "not found" and the model is never
//!    called: it cannot answer from what it was not given.
//! 3. [`prompt`] numbers the passages and wraps them in a fixed
//!    instruction; the [`llm::Llm`] streams the answer back.
//! 4. [`cite`] reads the "[n]" marks out of the answer, so each becomes a
//!    link to its note.
//!
//! The model runs inside [`sidecar::LlamaServer`] (llama.cpp's server),
//! reachable only through a Unix socket in a folder closed to other users,
//! with a per-run token; [`model`] downloads
//! and checks its weights and [`hardware`] suggests which ones.

pub mod board;
pub mod cite;
#[cfg(feature = "nuvem")]
pub mod cloud;
pub mod diagram;
#[cfg(feature = "consulta")]
pub mod doi_lookup;
pub mod embedder;
pub mod extract;
#[cfg(feature = "consulta")]
pub mod grobid;
pub mod hardware;
pub mod llm;
pub mod metadata;
pub mod minutes;
pub mod model;
pub mod prompt;
#[cfg(feature = "consulta")]
pub mod retraction_fetch;
pub mod sidecar;
pub mod summary;
#[cfg(test)]
mod test_support;
pub mod tools;
pub mod translate;
#[cfg(feature = "consulta")]
pub mod zotero;

use std::ops::ControlFlow;

use qn_core::Passage;
use serde::Serialize;

#[cfg(feature = "nuvem")]
pub use cloud::{CLOUD_MODEL, CloudLlm};
#[cfg(feature = "llm")]
pub use llm::RigLlm;
pub use llm::{Ended, Llm, ScriptedLlm, ScriptedReplies};

#[derive(Debug, thiserror::Error)]
pub enum AskError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("download: {0}")]
    Download(String),
    #[error("{file} does not match its pinned checksum (got {got})")]
    Checksum { file: String, got: String },
    #[error("the model is not installed")]
    NotInstalled,
    #[error("model server: {0}")]
    Server(String),
    #[error("model: {0}")]
    Llm(String),
    #[error("cancelled")]
    Cancelled,
    #[error("cloud: {0:?}")]
    Cloud(CloudProblem),
}

/// Why the model in the cloud did not answer, in words the window can
/// turn into advice: a key to check, credit to add, a moment to wait.
/// Always compiled, so the window can name these with or without the
/// cloud built in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudProblem {
    /// Anthropic turned the key down (wrong, revoked or expired).
    KeyRejected,
    /// The account behind the key has no credit left.
    NoCredit,
    /// The key may not use this model.
    NotAllowed,
    /// Too many requests for now.
    RateLimited,
    /// Anthropic is busy or had a fault on its side.
    Busy,
    /// The model declined to answer this request.
    Refused,
    /// No connection, or it broke before the reply ended.
    Unreachable,
    /// Anything else the API said that the app does not know.
    Unexpected,
    /// Not sent: what the request would carry was marked sensitive after
    /// the job began (phase 20, 8b2). Never said by the API; the app's
    /// own check right before each request leaves the computer says it.
    Guarded,
}

pub type Result<T> = std::result::Result<T, AskError>;

/// A passage the answer may cite, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Source {
    /// Its number in the answer: "[1]" is the first source.
    pub n: usize,
    pub note_id: String,
    pub title: String,
    pub seq: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub text: String,
    /// Every passage the model was given, numbered as in the text.
    pub sources: Vec<Source>,
    /// The source numbers the text actually cites, in order of appearance.
    pub cited: Vec<usize>,
    /// The notes did not hold the answer.
    pub not_found: bool,
}

impl Answer {
    /// The notes the answer cites, each once, in order of appearance.
    pub fn cited_notes(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for n in &self.cited {
            if let Some(s) = self.sources.get(n - 1)
                && !out.contains(&s.note_id.as_str())
            {
                out.push(&s.note_id);
            }
        }
        out
    }
}

/// Answers `question` from `passages`. Text goes to `on_text` as it
/// arrives; see [`Llm::complete`] for stopping.
pub fn answer(
    question: &str,
    passages: Vec<Passage>,
    llm: &dyn Llm,
    on_text: impl FnMut(&str) -> ControlFlow<()>,
    keep_going: &dyn Fn() -> bool,
) -> Result<Answer> {
    answer_with(
        question,
        passages,
        &prompt::Context::default(),
        llm,
        on_text,
        keep_going,
    )
}

/// [`answer`] with what the user asked to remember and the conversation so
/// far. Neither is a source: with no passage the model is still not called.
pub fn answer_with(
    question: &str,
    passages: Vec<Passage>,
    ctx: &prompt::Context,
    llm: &dyn Llm,
    mut on_text: impl FnMut(&str) -> ControlFlow<()>,
    keep_going: &dyn Fn() -> bool,
) -> Result<Answer> {
    let sources: Vec<Source> = passages
        .into_iter()
        .enumerate()
        .map(|(i, p)| Source {
            n: i + 1,
            note_id: p.note_id,
            title: p.title,
            seq: p.seq,
            text: p.text,
        })
        .collect();
    if sources.is_empty() {
        let _ = on_text(prompt::NOT_FOUND);
        return Ok(Answer {
            text: prompt::NOT_FOUND.into(),
            sources,
            cited: Vec::new(),
            not_found: true,
        });
    }
    let as_passages: Vec<Passage> = sources
        .iter()
        .map(|s| Passage {
            note_id: s.note_id.clone(),
            title: s.title.clone(),
            seq: s.seq,
            text: s.text.clone(),
        })
        .collect();
    let user = prompt::user_message_with(question, &as_passages, ctx);
    let mut text = String::new();
    llm.complete(
        prompt::SYSTEM,
        &user,
        &mut |piece| {
            text.push_str(piece);
            on_text(piece)
        },
        keep_going,
    )?;
    let text = text.trim().to_owned();
    let cited = cite::cited(&text, sources.len());
    let not_found = cited.is_empty() && is_not_found(&text);
    Ok(Answer {
        text,
        sources,
        cited,
        not_found,
    })
}

/// The model's way of saying the notes do not answer, allowing for small
/// changes in wording and the other languages it may reply in.
fn is_not_found(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "não encontrei",
        "nao encontrei",
        "not find",
        "couldn't find",
        "no encontré",
        "未找到",
        "没有找到",
    ]
    .iter()
    .any(|k| t.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, title: &str, text: &str) -> Passage {
        Passage {
            note_id: id.into(),
            title: title.into(),
            seq: 0,
            text: text.into(),
        }
    }

    #[test]
    fn no_passage_means_not_found_without_asking_the_model() {
        let llm = ScriptedLlm::new("isto não deveria aparecer");
        let mut streamed = String::new();
        let a = answer(
            "q",
            vec![],
            &llm,
            |t| {
                streamed.push_str(t);
                ControlFlow::Continue(())
            },
            &|| true,
        )
        .unwrap();
        assert!(a.not_found && a.cited.is_empty());
        assert_eq!(streamed, prompt::NOT_FOUND);
        assert!(llm.seen.lock().unwrap().is_none());
    }

    #[test]
    fn the_answer_streams_and_its_citations_point_at_notes() {
        let llm = ScriptedLlm::new("Volte em março [2]. A receita é de cenoura [1][2].");
        let mut streamed = String::new();
        let a = answer(
            "quando volto?",
            vec![
                p("bolo", "Bolo", "cenoura"),
                p("cardio", "Consulta", "março"),
            ],
            &llm,
            |t| {
                streamed.push_str(t);
                ControlFlow::Continue(())
            },
            &|| true,
        )
        .unwrap();
        assert_eq!(streamed, a.text);
        assert_eq!(a.cited, vec![2, 1]);
        assert_eq!(a.cited_notes(), vec!["cardio", "bolo"]);
        assert!(!a.not_found);
        let (system, user) = llm.seen.lock().unwrap().clone().unwrap();
        assert_eq!(system, prompt::SYSTEM);
        assert!(user.contains("nota=\"Consulta\"") && user.ends_with("Pergunta: quando volto?"));
    }

    #[test]
    fn the_model_saying_not_found_is_recognised() {
        let llm = ScriptedLlm::new("Não encontrei isso nas suas notas.");
        let a = answer(
            "q",
            vec![p("a", "A", "x")],
            &llm,
            |_| ControlFlow::Continue(()),
            &|| true,
        )
        .unwrap();
        assert!(a.not_found && a.cited.is_empty());
    }

    #[test]
    fn stopping_midway_is_a_cancel() {
        let llm = ScriptedLlm::new("uma resposta bem comprida que vai ser cortada");
        let mut n = 0;
        let r = answer(
            "q",
            vec![p("a", "A", "x")],
            &llm,
            |_| {
                n += 1;
                if n == 2 {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
            &|| true,
        );
        assert!(matches!(r, Err(AskError::Cancelled)));
        let r = answer(
            "q",
            vec![p("a", "A", "x")],
            &llm,
            |_| ControlFlow::Continue(()),
            &|| false,
        );
        assert!(matches!(r, Err(AskError::Cancelled)));
    }
}
