//! Document-wide settings set by functions such as `.doctype` and `.pageformat`.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct PageSetup {
    pub format: Option<String>,
    pub orientation: Option<String>,
    pub margin: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Meta {
    pub doctype: String,
    pub theme: Option<String>,
    pub layout: Option<String>,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub lang: Option<String>,
    pub page: PageSetup,
    /// Numbering formats set with `.numbering`; `None` disables a kind.
    #[serde(skip)]
    pub numbering: BTreeMap<String, Option<String>>,
    #[serde(skip)]
    pub auto_pagebreak: Option<u8>,
}

impl Meta {
    pub fn new(doctype: &str) -> Self {
        Meta {
            doctype: normalize_doctype(doctype).to_string(),
            theme: None,
            layout: None,
            title: None,
            authors: Vec::new(),
            lang: None,
            page: PageSetup::default(),
            numbering: BTreeMap::new(),
            auto_pagebreak: None,
        }
    }

    /// Numbering format for a kind (`headings`, `figures`, `tables`, `equations`, `code`).
    pub fn numbering_for(&self, kind: &str) -> Option<String> {
        if let Some(v) = self.numbering.get(kind) {
            return v.clone();
        }
        let numbered_doc = matches!(self.doctype.as_str(), "paged" | "docs");
        match kind {
            "headings" if numbered_doc => Some("1.1.1".into()),
            "figures" | "tables" if numbered_doc => Some("1.1".into()),
            "equations" if numbered_doc => Some("(1)".into()),
            _ => None,
        }
    }

    pub fn lang_code(&self) -> &str {
        self.lang.as_deref().unwrap_or("en")
    }
}

pub fn normalize_doctype(s: &str) -> &'static str {
    match s.trim().to_ascii_lowercase().as_str() {
        "paged" => "paged",
        "slides" => "slides",
        "docs" => "docs",
        _ => "plain",
    }
}

/// Localized labels for captions.
pub fn label(lang: &str, kind: &str) -> &'static str {
    let lang = lang.split(['-', '_']).next().unwrap_or("en");
    match (lang, kind) {
        ("pt", "figure") => "Figura",
        ("pt", "table") => "Tabela",
        ("pt", "code") => "Listagem",
        ("pt", "toc") => "Sumário",
        ("pt", "bibliography") => "Referências",
        ("es", "figure") => "Figura",
        ("es", "table") => "Tabla",
        ("es", "code") => "Listado",
        ("es", "toc") => "Índice",
        ("es", "bibliography") => "Referencias",
        ("it", "figure") => "Figura",
        ("it", "table") => "Tabella",
        ("it", "code") => "Listato",
        ("it", "toc") => "Indice",
        ("it", "bibliography") => "Bibliografia",
        ("fr", "figure") => "Figure",
        ("fr", "table") => "Tableau",
        ("fr", "code") => "Listing",
        ("fr", "toc") => "Table des matières",
        ("fr", "bibliography") => "Bibliographie",
        ("de", "figure") => "Abbildung",
        ("de", "table") => "Tabelle",
        ("de", "code") => "Listing",
        ("de", "toc") => "Inhaltsverzeichnis",
        ("de", "bibliography") => "Literatur",
        (_, "figure") => "Figure",
        (_, "table") => "Table",
        (_, "code") => "Listing",
        (_, "toc") => "Table of contents",
        (_, "bibliography") => "Bibliography",
        _ => "",
    }
}
