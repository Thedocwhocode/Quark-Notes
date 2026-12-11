//! The code note (phase 11): a piece of code kept with its language, so the
//! editor can colour it. The app never runs it: the note is for keeping and
//! reading code, not for executing it.
//!
//! The code itself is the note's text (the one a text note uses), so it
//! merges between devices letter by letter, keeps its edit history and is
//! searched like any other text. The rest lives in the note's element map,
//! one value per field:
//!
//! - `title`: the note's name; when empty, the first line of code stands in;
//! - `lang`: the language's name as the editor knows it ("Python", "C++");
//!   empty for plain text. A name this version does not know still reads
//!   back as it was, so a newer device's language is never lost.
//!
//! Analogy: a recipe card with a label on the corner saying which cuisine
//! it is. The card holds the recipe word for word; the label only tells the
//! reader which glasses to put on, and nobody cooks anything by reading it.

use crate::keyed::prelude::*;
use crate::workspace::one_line;

/// Longest name of a code note, in characters.
pub const MAX_CODE_TITLE: usize = 200;
/// Longest language name, in characters.
pub const MAX_CODE_LANG: usize = 32;
/// Most changes to the name and language one save may carry.
pub const MAX_CODE_OPS: usize = 16;

/// A code note as the editor opens it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CodeView {
    pub title: String,
    /// The language's name; empty for plain text.
    pub lang: String,
    /// The code.
    pub body: String,
    /// The version of `body`, handed back with edits made on it (see
    /// [`Workspace::edit_note_at`]).
    pub version: String,
}

/// One change to a code note's name or language. The code changes through
/// the text edits every note with text takes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum CodeOp {
    SetTitle { title: String },
    SetLang { lang: String },
}

/// A code note's element map, read.
#[derive(Debug, Default)]
pub(crate) struct Model {
    title: String,
    lang: String,
}

/// Whether `lang` may name a language: short, and only the letters, digits
/// and marks languages are named with ("C++", "C#", "Objective-C", "ASN.1",
/// "Common Lisp", "Closure Stylesheets (GSS)").
fn valid_lang(lang: &str) -> bool {
    lang.len() <= MAX_CODE_LANG
        && lang.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | '+' | '#' | '.' | '-' | '_' | '(' | ')')
        })
}

impl KeyedNote for Model {
    type Op = CodeOp;
    const KIND: NoteKind = NoteKind::Code;
    const NAME: &'static str = "code";
    const MAX_OPS: usize = MAX_CODE_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        for (key, value) in entries(elements) {
            match (key.as_slice(), value) {
                (["title"], Value::String(s)) => m.title = s,
                // A damaged language reads as plain text, never as a name
                // the editor would then try to load.
                (["lang"], Value::String(s)) if valid_lang(&s) => m.lang = s,
                _ => {}
            }
        }
        m
    }

    fn check(&mut self, op: &CodeOp, edits: &mut Edits) -> Result<()> {
        match op {
            CodeOp::SetTitle { title } => {
                check_label(Self::NAME, title, MAX_CODE_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            CodeOp::SetLang { lang } => {
                if !valid_lang(lang) {
                    return Err(CoreError::Invalid(format!(
                        "{}: bad language name",
                        Self::NAME
                    )));
                }
                edits.insert("lang".into(), Some(json_str(lang)));
                self.lang.clone_from(lang);
            }
        }
        Ok(())
    }
}

/// The first line of `body` that holds more than spaces, trimmed.
fn first_line(body: &str) -> &str {
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
}

/// A code note's title, excerpt and search text. The title is its name or,
/// without one, its first line of code; the excerpt says the language and
/// starts the code; the whole code (with the name and language) goes to
/// the search index, as a text note's whole text does.
pub(crate) fn code_summary(elements: &[(String, String)], body: &str) -> (String, String, String) {
    let m = Model::from_elements(elements);
    let name = m.title.trim();
    let title = if name.is_empty() {
        one_line(first_line(body), 120)
    } else {
        one_line(name, 120)
    };
    let code = one_line(body, 120);
    let excerpt = match (m.lang.is_empty(), code.is_empty()) {
        (true, _) => code,
        (false, true) => m.lang.clone(),
        (false, false) => format!("{} · {code}", m.lang),
    };
    let index = [m.title.as_str(), m.lang.as_str(), body]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    (title, excerpt, index)
}

impl Workspace {
    /// Checks `ops` in order and saves them all as one change, or none of
    /// them: a refused op keeps the name and language as they were.
    pub fn code_apply(&mut self, id: &str, ops: &[CodeOp]) -> Result<NoteSummary> {
        self.apply_keyed::<Model>(id, ops)
    }

    /// A code note as the editor opens it: name, language, code and the
    /// version the editor's code edits are based on.
    pub fn code_read(&mut self, id: &str) -> Result<CodeView> {
        let m = self.read_keyed::<Model>(id)?;
        let doc = self.doc(id)?;
        Ok(CodeView {
            title: m.title,
            lang: m.lang,
            body: doc.text(),
            version: doc.version_token(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::{built, stored};

    /// The summary of a note whose map came from `ops` and whose code is `body`.
    fn summary(ops: &[CodeOp], body: &str) -> (String, String, String) {
        let (_, edits) = built::<Model>(ops).unwrap();
        code_summary(&stored(&edits), body)
    }

    #[test]
    fn name_and_language_are_saved_and_read_back() {
        let (m, edits) = built::<Model>(&[
            CodeOp::SetTitle {
                title: "Média móvel".into(),
            },
            CodeOp::SetLang { lang: "C++".into() },
            CodeOp::SetLang {
                lang: "Python".into(),
            },
        ])
        .unwrap();
        assert_eq!(
            (m.title.as_str(), m.lang.as_str()),
            ("Média móvel", "Python")
        );
        // The last change to a field wins, and what was saved reads back.
        let again = Model::from_elements(&stored(&edits));
        assert_eq!((again.title, again.lang), (m.title, m.lang));
    }

    #[test]
    fn bad_names_and_languages_are_refused() {
        let line_break = CodeOp::SetTitle {
            title: "a\nb".into(),
        };
        let long = CodeOp::SetTitle {
            title: "x".repeat(MAX_CODE_TITLE + 1),
        };
        let script = CodeOp::SetLang {
            lang: "<script>".into(),
        };
        let long_lang = CodeOp::SetLang {
            lang: "a".repeat(MAX_CODE_LANG + 1),
        };
        for op in [line_break, long, script, long_lang] {
            assert!(built::<Model>(&[op]).is_err());
        }
        // The longest allowed name and language pass.
        assert!(
            built::<Model>(&[
                CodeOp::SetTitle {
                    title: "é".repeat(MAX_CODE_TITLE),
                },
                CodeOp::SetLang {
                    lang: "Objective-C++".into(),
                },
            ])
            .is_ok()
        );
    }

    #[test]
    fn a_damaged_language_reads_as_plain_text() {
        let m = Model::from_elements(&[
            ("lang".into(), r#""<b>bold</b>""#.into()),
            ("title".into(), "not json".into()),
        ]);
        assert_eq!((m.title.as_str(), m.lang.as_str()), ("", ""));
    }

    #[test]
    fn the_title_falls_back_to_the_first_line_of_code() {
        let body = "\n\n   import numpy as np\nx = np.arange(10)\n";
        let (title, excerpt, index) = summary(
            &[CodeOp::SetLang {
                lang: "Python".into(),
            }],
            body,
        );
        assert_eq!(title, "import numpy as np");
        assert_eq!(excerpt, "Python · import numpy as np x = np.arange(10)");
        assert_eq!(index, format!("Python\n{body}"));
        // A name wins over the code, and an empty note has empty texts.
        let named = summary(
            &[CodeOp::SetTitle {
                title: "  Arranjo  ".into(),
            }],
            body,
        );
        assert_eq!(named.0, "Arranjo");
        assert_eq!(
            summary(&[], ""),
            (String::new(), String::new(), String::new())
        );
        // A language with no code yet still says which language it is.
        let only_lang = summary(&[CodeOp::SetLang { lang: "R".into() }], "  ");
        assert_eq!(only_lang.1, "R");
    }
}
