//! What Rust tells the person, without knowing their language: a stable
//! code and its values. The window turns `{ code, params }` into a sentence
//! from `src/i18n/locales/<idioma>/errors.json`, so adding a language never
//! touches Rust. A code without a phrase fails the frontend's translation
//! check, which reads every `Msg::new("...")` in this crate.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

/// A value a sentence shows. A number goes to the window as a JSON number,
/// so the phrase can pick its plural form ("1 minuto", "2 minutos") and
/// write it the way the language does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Text(String),
    Number(u64),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(t) => f.write_str(t),
            Value::Number(n) => write!(f, "{n}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Msg {
    pub code: &'static str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<&'static str, Value>,
    /// A message this one wraps, shown where the phrase has `{{cause}}`
    /// ("O download não terminou: {{cause}}").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Box<Msg>>,
    /// A second message this one wraps, shown where the phrase has
    /// `{{also}}`, for a sentence that reports two causes at once ("the
    /// sound failed because X, and the transcript because Y").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub also: Option<Box<Msg>>,
    /// Notes the message is about, for the window to list in full, each
    /// with a way to open it ("these notes could not go to the trash").
    /// The sentence itself only counts them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NoteRef>,
}

/// A note a message names: its id, to open it, and its title as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteRef {
    pub id: String,
    pub title: String,
}

impl Msg {
    /// A message with its code and nothing else; add values with [`Msg::with`] and [`Msg::number`].
    pub fn new(code: &'static str) -> Self {
        Self {
            code,
            params: BTreeMap::new(),
            cause: None,
            also: None,
            notes: Vec::new(),
        }
    }

    /// Wraps `inner`: the window translates it into this phrase's `{{cause}}`.
    pub fn because(mut self, inner: Msg) -> Self {
        self.cause = Some(Box::new(inner));
        self
    }

    /// Wraps a second message: the window translates it into `{{also}}`.
    pub fn and_because(mut self, inner: Msg) -> Self {
        self.also = Some(Box::new(inner));
        self
    }

    /// Names the notes the message is about (see `notes`).
    pub fn about_notes(mut self, notes: impl IntoIterator<Item = NoteRef>) -> Self {
        self.notes.extend(notes);
        self
    }

    /// Adds a value the sentence shows, e.g. a model's name or a file error.
    pub fn with(mut self, name: &'static str, value: impl fmt::Display) -> Self {
        self.params.insert(name, Value::Text(value.to_string()));
        self
    }

    /// Adds a number; as `count`, it picks the phrase's plural form.
    pub fn number(mut self, name: &'static str, value: u64) -> Self {
        self.params.insert(name, Value::Number(value));
        self
    }

    /// An error that has no sentence of its own (a library's, the system's).
    /// Its text, usually in English, is shown after "Erro interno".
    pub fn internal(detail: impl fmt::Display) -> Self {
        Self::new("internal").with("detail", detail)
    }

    /// The text value of `name`, for tests and logs.
    pub fn param(&self, name: &str) -> Option<&str> {
        match self.params.get(name)? {
            Value::Text(t) => Some(t),
            Value::Number(_) => None,
        }
    }

    /// The number value of `name`, for tests and logs.
    pub fn number_param(&self, name: &str) -> Option<u64> {
        match self.params.get(name)? {
            Value::Number(n) => Some(*n),
            Value::Text(_) => None,
        }
    }
}

/// For logs and tests: the code and its values, never shown to people.
impl fmt::Display for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code)?;
        for (k, v) in &self.params {
            write!(f, " {k}={v}")?;
        }
        if let Some(c) = &self.cause {
            write!(f, " ({c})")?;
        }
        if let Some(a) = &self.also {
            write!(f, " (+{a})")?;
        }
        Ok(())
    }
}

impl std::error::Error for Msg {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_to_the_window_as_a_code_and_its_values() {
        let m = Msg::new("model_unknown").with("id", "qwen");
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            serde_json::json!({ "code": "model_unknown", "params": { "id": "qwen" } })
        );
        assert_eq!(
            serde_json::to_value(Msg::new("vault_locked")).unwrap(),
            serde_json::json!({ "code": "vault_locked" })
        );
        assert_eq!(m.to_string(), "model_unknown id=qwen");
        let wrapped = Msg::new("download_failed").because(Msg::new("model_checksum"));
        assert_eq!(
            serde_json::to_value(&wrapped).unwrap(),
            serde_json::json!({ "code": "download_failed", "cause": { "code": "model_checksum" } })
        );
        // A count is a number, not text: the window needs it to pick
        // "1 minuto" or "2 minutos".
        let wait = Msg::new("too_many_attempts_minutes").number("count", 2);
        assert_eq!(
            serde_json::to_value(&wait).unwrap(),
            serde_json::json!({ "code": "too_many_attempts_minutes", "params": { "count": 2 } })
        );
        assert_eq!(wait.number_param("count"), Some(2));
        assert_eq!(wait.to_string(), "too_many_attempts_minutes count=2");
    }
}
