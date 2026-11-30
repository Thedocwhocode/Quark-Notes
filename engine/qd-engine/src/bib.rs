//! Minimal bibliography support on top of the `biblatex` crate.

use biblatex::{Bibliography, ChunksExt, Person};

#[derive(Debug, Clone, PartialEq)]
pub struct BibEntry {
    pub key: String,
    pub authors: Vec<String>,
    /// Family names, used by the author-year style.
    pub surnames: Vec<String>,
    pub title: Option<String>,
    pub container: Option<String>,
    pub year: Option<String>,
    pub url: Option<String>,
    pub doi: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BibStyle {
    Numeric,
    AuthorYear,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bib {
    pub entries: Vec<BibEntry>,
    pub style: BibStyle,
}

fn person(p: &Person) -> String {
    let mut s = String::new();
    if !p.given_name.is_empty() {
        s.push_str(&p.given_name);
        s.push(' ');
    }
    if !p.prefix.is_empty() {
        s.push_str(&p.prefix);
        s.push(' ');
    }
    s.push_str(&p.name);
    s
}

impl Bib {
    pub fn parse(src: &str, style: &str) -> Result<Bib, String> {
        let bib = Bibliography::parse(src).map_err(|e| format!("invalid bibliography: {e}"))?;
        let field = |e: &biblatex::Entry, k: &str| {
            e.get(k)
                .map(|c| c.format_verbatim())
                .filter(|s| !s.is_empty())
        };
        let entries = bib
            .iter()
            .map(|e| {
                let people: Vec<Person> = e.author().unwrap_or_default();
                let year = field(e, "year")
                    .or_else(|| field(e, "date").map(|d| d.chars().take(4).collect()));
                BibEntry {
                    key: e.key.clone(),
                    authors: people.iter().map(person).collect(),
                    surnames: people.iter().map(|p| p.name.clone()).collect(),
                    title: field(e, "title"),
                    container: field(e, "journaltitle")
                        .or_else(|| field(e, "journal"))
                        .or_else(|| field(e, "booktitle"))
                        .or_else(|| field(e, "publisher")),
                    year,
                    url: field(e, "url"),
                    doi: field(e, "doi"),
                }
            })
            .collect();
        let style = match style {
            "authoryear" | "apa" | "author-year" => BibStyle::AuthorYear,
            _ => BibStyle::Numeric,
        };
        Ok(Bib { entries, style })
    }

    pub fn index(&self, key: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.key == key)
    }

    /// Label shown in the bibliography list.
    pub fn label(&self, i: usize) -> String {
        match self.style {
            BibStyle::Numeric => format!("[{}]", i + 1),
            BibStyle::AuthorYear => String::new(),
        }
    }

    /// In-text citation of one or more keys (unknown keys are returned separately).
    pub fn cite(&self, keys: &[String]) -> (String, Vec<String>) {
        let mut parts = Vec::new();
        let mut missing = Vec::new();
        for k in keys {
            match self.index(k) {
                Some(i) => parts.push(match self.style {
                    BibStyle::Numeric => format!("{}", i + 1),
                    BibStyle::AuthorYear => {
                        let e = &self.entries[i];
                        let who = match e.surnames.len() {
                            0 => e.key.clone(),
                            1 => e.surnames[0].clone(),
                            2 => format!("{} & {}", e.surnames[0], e.surnames[1]),
                            _ => format!("{} et al.", e.surnames[0]),
                        };
                        match &e.year {
                            Some(y) => format!("{who}, {y}"),
                            None => who,
                        }
                    }
                }),
                None => {
                    parts.push("?".into());
                    missing.push(k.clone());
                }
            }
        }
        let text = match self.style {
            BibStyle::Numeric => format!("[{}]", parts.join(", ")),
            BibStyle::AuthorYear => format!("({})", parts.join("; ")),
        };
        (text, missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
@article{knuth84,
  author = {Donald E. Knuth},
  title = {Literate Programming},
  journal = {The Computer Journal},
  year = {1984},
}
@book{lamport94,
  author = {Leslie Lamport and Jane Doe},
  title = {LaTeX: A Document Preparation System},
  publisher = {Addison-Wesley},
  year = {1994},
}
"#;

    #[test]
    fn parses_and_cites() {
        let b = Bib::parse(SRC, "numeric").unwrap();
        assert_eq!(b.entries.len(), 2);
        assert_eq!(b.entries[0].authors, vec!["Donald E. Knuth"]);
        assert_eq!(
            b.cite(&["lamport94".into(), "nope".into()]),
            ("[2, ?]".into(), vec!["nope".into()])
        );
        let ay = Bib::parse(SRC, "authoryear").unwrap();
        assert_eq!(ay.cite(&["lamport94".into()]).0, "(Lamport & Doe, 1994)");
    }
}
