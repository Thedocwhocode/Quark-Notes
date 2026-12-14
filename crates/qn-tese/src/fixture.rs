//! Shared pieces for the tests of the thesis writers (`abnt` for Typst,
//! `docx` for Word): the same sample manuscript feeds both, so a part that
//! one format places and the other forgets shows up as a failing test.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::abnt::{Details, Kind, Role, Section};
use crate::tree::Styled;

/// Thesis details with every field that shows somewhere. `title`,
/// `subtitle` and `ficha` vary, so each format can test its own escapes.
pub fn details(title: &str, subtitle: &str, ficha: &str) -> Details {
    Details {
        kind: Kind::Dissertacao,
        title: title.into(),
        subtitle: subtitle.into(),
        author: "Fulana de Tal".into(),
        institution: "Universidade Imaginária".into(),
        unit: "Programa de Pós-Graduação em Exemplos".into(),
        city: "São Paulo".into(),
        year: "2026".into(),
        advisor: "Prof. Dr. Beltrano".into(),
        examiners: vec!["Prof.ª Dr.ª Ciclana".into(), "Prof. Dr. Fulano".into()],
        approval_date: "1 de dezembro de 2026".into(),
        keywords: vec!["teste".into(), "modelo".into()],
        keywords_en: vec!["test".into()],
        ficha: ficha.into(),
        ..Details::default()
    }
}

/// One paragraph holding `text`.
pub fn para(text: &str) -> Value {
    json!([{"t": "Para", "c": {"content": [{"t": "Text", "c": text}]}}])
}

/// A manuscript section with the given role, title and depth.
pub fn section<'a>(role: Role, title: &'a str, depth: u64, nodes: &'a Value) -> Section<'a> {
    Section {
        role,
        title,
        depth,
        nodes,
    }
}

/// A plain text chapter called "Capítulo".
pub fn chapter_section(nodes: &Value) -> Section<'_> {
    section(Role::Texto, "Capítulo", 0, nodes)
}

/// The citation text for the key `silva`, as the processor would give it.
pub fn silva_marks() -> HashMap<Vec<String>, Vec<Styled>> {
    HashMap::from([(
        vec!["silva".to_owned()],
        vec![Styled {
            text: "Silva (2020)".into(),
            ..Styled::default()
        }],
    )])
}

/// A numbered table (`tab`), a long quote and an ordered list starting at
/// `start` with one `item`: the elements every format must lay out.
pub fn table_quote_list(start: u64, item: &str) -> Vec<Value> {
    vec![
        json!({"t": "Table", "c": {"aligns": ["Left", "Right"],
          "head": [[{"t": "Text", "c": "Item"}], [{"t": "Text", "c": "Valor"}]],
          "rows": [[[{"t": "Text", "c": "a"}], [{"t": "Text", "c": "1"}]]],
          "caption": [{"t": "Text", "c": "Dados"}], "id": "tab"}}),
        json!({"t": "Quote", "c": {"children": [{"t": "Para", "c": {"content": [{"t": "Text", "c": "Uma citação longa."}]}}]}}),
        json!({"t": "List", "c": {"ordered": true, "start": start, "items": [
            {"children": [{"t": "Para", "c": {"content": [{"t": "Text", "c": item}]}}]}
        ]}}),
    ]
}

/// The short parts a whole thesis has besides its chapter and appendix.
pub struct Parts {
    pub resumo: Value,
    pub abstract_: Value,
    pub dedicatoria: Value,
}

impl Parts {
    /// One paragraph each.
    pub fn new() -> Self {
        Self {
            resumo: para("Este é o resumo."),
            abstract_: para("This is it."),
            dedicatoria: para("Aos meus."),
        }
    }

    /// The sections of a whole thesis, given out of order on purpose
    /// (appendix first, dedication last) so a writer must sort them.
    pub fn sections<'a>(&'a self, apendice: &'a Value, chapter: &'a Value) -> Vec<Section<'a>> {
        vec![
            section(Role::Apendice, "Questionário", 0, apendice),
            section(Role::Texto, "Introdução", 0, chapter),
            section(Role::Resumo, "Resumo", 0, &self.resumo),
            section(Role::Abstract, "Abstract", 0, &self.abstract_),
            section(Role::Dedicatoria, "", 0, &self.dedicatoria),
        ]
    }
}
