//! What Rust tells the person, without knowing their language: a stable
//! code and its values. The window turns `{ code, params }` into a sentence
//! from `src/i18n/locales/<idioma>/errors.json`, so adding a language never
//! touches Rust. A code without a phrase fails the frontend's translation
//! check, which reads every `Msg::new("...")` in this crate.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Msg {
    pub code: &'static str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<&'static str, String>,
    /// A message this one wraps, shown where the phrase has `{{cause}}`
    /// ("O download não terminou: {{cause}}").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Box<Msg>>,
}

impl Msg {
    pub fn new(code: &'static str) -> Self {
        Self {
            code,
            params: BTreeMap::new(),
            cause: None,
        }
    }

    /// Wraps `inner`: the window translates it into this phrase's `{{cause}}`.
    pub fn because(mut self, inner: Msg) -> Self {
        self.cause = Some(Box::new(inner));
        self
    }

    /// Adds a value the sentence shows, e.g. a model's name or a file error.
    pub fn with(mut self, name: &'static str, value: impl fmt::Display) -> Self {
        self.params.insert(name, value.to_string());
        self
    }

    /// An error that has no sentence of its own (a library's, the system's).
    /// Its text, usually in English, is shown after "Erro interno".
    pub fn internal(detail: impl fmt::Display) -> Self {
        Self::new("internal").with("detail", detail)
    }

    /// The value of `name`, for tests and logs.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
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
    }
}
