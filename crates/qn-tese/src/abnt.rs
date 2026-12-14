//! The whole thesis as one Typst source laid out by the ABNT rules: the
//! template (`abnt.typ`), then the person's details and parts in the order
//! the rules give them, whatever order the sections have in the manuscript.
//!
//! Like a binder who receives loose chapters and a cover sheet: the cover,
//! title page and approval page are made from the details; the summary
//! and lists are generated; each section goes where its role says
//! (abstract before the summary, appendices after the references).

use std::collections::HashMap;
use std::fmt::Write as _;

use serde_json::Value;

use crate::markup;
use crate::math;
use crate::tree::{self, Context, Labels, MAX_LEVEL, Notes, Styled, Writer};

/// The template, written for the app (no norm text in it).
const TEMPLATE: &str = include_str!("abnt.typ");

/// The kind of academic work, which sets the default wording of its nature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Tese,
    Dissertacao,
    Tcc,
}

impl Kind {
    /// The code saved in the manuscript.
    pub fn code(self) -> &'static str {
        match self {
            Kind::Tese => "tese",
            Kind::Dissertacao => "dissertacao",
            Kind::Tcc => "tcc",
        }
    }

    /// The kind for a saved code; `None` for an unknown one.
    pub fn from_code(code: &str) -> Option<Kind> {
        [Kind::Tese, Kind::Dissertacao, Kind::Tcc]
            .into_iter()
            .find(|k| k.code() == code)
    }

    /// The nature line when the person wrote none: what the work is and
    /// for what degree, with the unit and institution when given.
    fn default_nature(self, details: &Details) -> String {
        let what = match self {
            Kind::Tese => {
                "Tese apresentada como requisito parcial para a obtenção do título de Doutor(a)"
            }
            Kind::Dissertacao => {
                "Dissertação apresentada como requisito parcial para a obtenção do título de Mestre(a)"
            }
            Kind::Tcc => {
                "Trabalho de conclusão de curso apresentado como requisito parcial para a obtenção do grau"
            }
        };
        let place: Vec<&str> = [details.unit.trim(), details.institution.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if place.is_empty() {
            format!("{what}.")
        } else {
            format!("{what}. {}.", place.join(", "))
        }
    }
}

/// What a section is in the thesis. The order here is the order of the
/// parts in the PDF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Errata,
    Dedicatoria,
    Agradecimentos,
    Epigrafe,
    Resumo,
    Abstract,
    Siglas,
    Simbolos,
    #[default]
    Texto,
    Glossario,
    Apendice,
    Anexo,
}

impl Role {
    /// Every role, in the order of the parts.
    pub const ALL: [Role; 12] = [
        Role::Errata,
        Role::Dedicatoria,
        Role::Agradecimentos,
        Role::Epigrafe,
        Role::Resumo,
        Role::Abstract,
        Role::Siglas,
        Role::Simbolos,
        Role::Texto,
        Role::Glossario,
        Role::Apendice,
        Role::Anexo,
    ];

    /// The code saved in the manuscript (`s:<id>:part`).
    pub fn code(self) -> &'static str {
        match self {
            Role::Errata => "errata",
            Role::Dedicatoria => "dedicatoria",
            Role::Agradecimentos => "agradecimentos",
            Role::Epigrafe => "epigrafe",
            Role::Resumo => "resumo",
            Role::Abstract => "abstract",
            Role::Siglas => "siglas",
            Role::Simbolos => "simbolos",
            Role::Texto => "texto",
            Role::Glossario => "glossario",
            Role::Apendice => "apendice",
            Role::Anexo => "anexo",
        }
    }

    /// The role for a saved code; `None` for an unknown one.
    pub fn from_code(code: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.code() == code)
    }

    /// The fixed title of a part whose sections all go under one heading;
    /// `None` for parts with no title (dedication, epigraph) or with one
    /// heading per section (text, appendices, annexes).
    pub(crate) fn shared_title(self) -> Option<&'static str> {
        match self {
            Role::Errata => Some("ERRATA"),
            Role::Agradecimentos => Some("AGRADECIMENTOS"),
            Role::Resumo => Some("RESUMO"),
            Role::Abstract => Some("ABSTRACT"),
            Role::Siglas => Some("LISTA DE ABREVIATURAS E SIGLAS"),
            Role::Simbolos => Some("LISTA DE SÍMBOLOS"),
            Role::Glossario => Some("GLOSSÁRIO"),
            _ => None,
        }
    }

    /// Whether the part comes after the summary and so shows in it.
    pub(crate) fn in_summary(self) -> bool {
        self >= Role::Texto
    }
}

/// The thesis details the person fills in once. Empty text means "not
/// given": that line is left out of the pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub institution: String,
    pub unit: String,
    pub city: String,
    pub year: String,
    /// The nature line on the title page; a default by kind when empty.
    pub nature: String,
    pub advisor: String,
    pub coadvisor: String,
    /// One name per member; the approval page shows when any is given (or
    /// a date).
    pub examiners: Vec<String>,
    pub approval_date: String,
    pub keywords: Vec<String>,
    pub keywords_en: Vec<String>,
    /// Arial family instead of Times.
    pub sans: bool,
    /// The catalogue card made by the library, line by line; no card when
    /// empty.
    pub ficha: String,
}

/// The font families tried, first one present wins: the usual one, then
/// its free look-alike (the app hands over only these files, see
/// `thesis_fonts` in the desktop backend), then the serif font the app
/// carries (`qn-leitor/fontes`).
pub fn families(sans: bool) -> &'static [&'static str] {
    if sans {
        &["Arial", "Liberation Sans", "Libertinus Serif"]
    } else {
        &["Times New Roman", "Liberation Serif", "Libertinus Serif"]
    }
}

/// One section of the manuscript, as the engine read it.
pub struct Section<'a> {
    pub role: Role,
    pub title: &'a str,
    /// 0 for a top section, 1 for one under it, and so on.
    pub depth: u64,
    /// The engine's tree of the section's text.
    pub nodes: &'a Value,
}

/// The finished source and what writing it found.
#[derive(Debug)]
pub struct Built {
    pub source: String,
    pub notes: Notes,
}

/// `text` as Typst content in brackets.
fn content(text: &str) -> String {
    format!("[{}]", markup::text(text.trim()))
}

/// `text` as content, or `none` when empty.
fn optional(text: &str) -> String {
    if text.trim().is_empty() {
        "none".into()
    } else {
        content(text)
    }
}

/// A heading of a part, unnumbered.
fn part_heading(title: &str, outlined: bool) -> String {
    let outlined = if outlined { "" } else { ", outlined: false" };
    format!(
        "#heading(level: 1, numbering: none{outlined})[{}]\n\n",
        markup::text(title)
    )
}

/// A keywords line: the label in bold, the words separated by semicolons.
fn keywords(label: &str, words: &[String]) -> String {
    let words: Vec<String> = words
        .iter()
        .map(|w| markup::text(w.trim()))
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return String::new();
    }
    format!(
        "#v(1em)\n#par(first-line-indent: 0pt)[#strong[{label}:] {}\\.]\n\n",
        words.join("; ")
    )
}

/// The capital letter of the n-th appendix or annex (A, B, ... Z, AA...).
fn letter(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// What a section's text becomes in the thesis, the same for every format
/// the thesis is written in (Typst for the PDF, Word for the DOCX).
pub(crate) enum Shape<'a> {
    /// A section of the text with its own leading "# Title": all of it,
    /// that heading being the section's.
    Own(&'a Value),
    /// A section of the text without one: a heading made from its title at
    /// `level`, then all of it.
    Titled {
        level: u64,
        title: &'a str,
        nodes: &'a Value,
    },
    /// An appendix or annex: its "APÊNDICE A – Title" heading, then the
    /// text after the note's own title.
    Lettered { heading: String, rest: &'a [Value] },
    /// A dedication or epigraph: the text at the foot of the page, on the
    /// right half.
    Foot(&'a [Value]),
    /// Any other part: the text after the note's own title, under the
    /// part's shared heading.
    Rest(&'a [Value]),
}

/// One section ready to be written: its role, how its headings go and
/// what it becomes.
pub(crate) struct Prepared<'a> {
    pub role: Role,
    /// Whether headings are numbered (the textual part).
    pub numbered: bool,
    /// The level the section's own title has (see `tree::Context`).
    pub base_level: u64,
    pub shape: Shape<'a>,
}

/// The sections in the order of the rules (a stable sort keeps the
/// manuscript order inside each part), each prepared, and every id they
/// give, collected first so a reference can point forward.
pub(crate) fn prepare<'a>(sections: &[Section<'a>]) -> (Labels, Vec<Prepared<'a>>) {
    let mut order: Vec<&Section<'a>> = sections.iter().collect();
    order.sort_by_key(|s| s.role);
    let mut labels = Labels::default();
    for section in &order {
        labels.collect(section.nodes, section.role == Role::Texto);
    }
    let mut appendix = 0;
    let mut annex = 0;
    let prepared = order
        .into_iter()
        .map(|section| {
            let numbered = section.role == Role::Texto;
            // A section note starts with its "# Title". In the text that
            // heading is the section's own, one level below its parent; in
            // the other parts the fixed title (or the appendix line)
            // replaces it.
            let (leading, rest) = tree::split_title(section.nodes);
            // Without its own heading the section gets one from its title,
            // and the headings in its text go one level further down.
            let base_level = if numbered {
                (section.depth + u64::from(leading.is_none())).min(MAX_LEVEL - 1)
            } else {
                0
            };
            let title = section.title.trim();
            let shape = match section.role {
                Role::Texto if leading.is_some() => Shape::Own(section.nodes),
                Role::Texto => Shape::Titled {
                    level: base_level.max(1),
                    title: if title.is_empty() {
                        "Sem título"
                    } else {
                        title
                    },
                    nodes: section.nodes,
                },
                Role::Apendice | Role::Anexo => {
                    let (word, n) = if section.role == Role::Apendice {
                        appendix += 1;
                        ("APÊNDICE", appendix)
                    } else {
                        annex += 1;
                        ("ANEXO", annex)
                    };
                    let given =
                        leading.map(|h| tree::plain(h.get("content").unwrap_or(&Value::Null)));
                    let title = given
                        .as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .unwrap_or(title);
                    let heading = if title.is_empty() {
                        format!("{word} {}", letter(n - 1))
                    } else {
                        format!("{word} {} – {title}", letter(n - 1))
                    };
                    Shape::Lettered { heading, rest }
                }
                Role::Dedicatoria | Role::Epigrafe => Shape::Foot(rest),
                _ => Shape::Rest(rest),
            };
            Prepared {
                role: section.role,
                numbered,
                base_level,
                shape,
            }
        })
        .collect();
    (labels, prepared)
}

/// One piece of the finished thesis, in the order the rules give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Cover,
    TitlePage,
    /// The catalogue card, when the person gave one.
    Card,
    /// Every section of a role, under its shared heading if it has one.
    Part(Role),
    /// The approval page, when examiners or a date are given.
    Approval,
    /// The keywords line after the abstract in Portuguese (`false`) or in
    /// English (`true`), when that abstract is there.
    Keywords(bool),
    /// The list of illustrations, when there is any figure with a caption.
    Figures,
    /// The list of tables, likewise.
    Tables,
    Summary,
    /// Where the textual part, and the page numbers, start.
    TextStart,
    /// The reference list, when there is any reference.
    References,
}

/// The pieces of the thesis in order: `has` says whether a role has any
/// section, `figures` and `tables` how many captioned ones the text has.
pub(crate) fn pieces(
    details: &Details,
    has: impl Fn(Role) -> bool,
    figures: usize,
    tables: usize,
    references: bool,
) -> Vec<Piece> {
    let mut out = vec![Piece::Cover, Piece::TitlePage];
    if !details.ficha.trim().is_empty() {
        out.push(Piece::Card);
    }
    out.push(Piece::Part(Role::Errata));
    if !details.examiners().is_empty() || !details.approval_date.trim().is_empty() {
        out.push(Piece::Approval);
    }
    out.extend([Role::Dedicatoria, Role::Agradecimentos, Role::Epigrafe].map(Piece::Part));
    for (role, english) in [(Role::Resumo, false), (Role::Abstract, true)] {
        out.push(Piece::Part(role));
        if has(role) {
            out.push(Piece::Keywords(english));
        }
    }
    if figures > 0 {
        out.push(Piece::Figures);
    }
    if tables > 0 {
        out.push(Piece::Tables);
    }
    out.extend([
        Piece::Part(Role::Siglas),
        Piece::Part(Role::Simbolos),
        Piece::Summary,
        Piece::TextStart,
        Piece::Part(Role::Texto),
    ]);
    if references {
        out.push(Piece::References);
    }
    out.extend([Role::Glossario, Role::Apendice, Role::Anexo].map(Piece::Part));
    out
}

impl Details {
    /// The title shown: "Sem título" when none was given.
    pub(crate) fn shown_title(&self) -> &str {
        let title = self.title.trim();
        if title.is_empty() {
            "Sem título"
        } else {
            title
        }
    }

    /// The nature line shown: the person's, or the default for the kind.
    pub(crate) fn shown_nature(&self) -> String {
        if self.nature.trim().is_empty() {
            self.kind.default_nature(self)
        } else {
            self.nature.clone()
        }
    }

    /// The examiners' names that are not blank.
    pub(crate) fn examiners(&self) -> Vec<&str> {
        self.examiners
            .iter()
            .map(String::as_str)
            .filter(|e| !e.trim().is_empty())
            .collect()
    }
}

/// Builds the thesis: `sections` in manuscript order, `marks` the
/// formatted citation marks by key group, `references` the formatted
/// reference list (already in order).
pub fn build(
    details: &Details,
    sections: &[Section<'_>],
    marks: &HashMap<Vec<String>, Vec<Styled>>,
    references: &[Vec<Styled>],
) -> Built {
    let (labels, prepared) = prepare(sections);
    let mut notes = Notes::default();
    let mut bodies: Vec<(Role, String)> = Vec::with_capacity(prepared.len());
    for section in &prepared {
        let context = Context {
            labels: &labels,
            marks,
            base_level: section.base_level,
            numbered: section.numbered,
        };
        let mut writer = Writer::new(&context, &mut notes);
        let text = match &section.shape {
            Shape::Own(nodes) => writer.blocks(nodes, 0),
            Shape::Titled {
                level,
                title,
                nodes,
            } => {
                let body = writer.blocks(nodes, 0);
                format!(
                    "#heading(level: {level})[{}]\n\n{body}",
                    markup::text(title)
                )
            }
            Shape::Lettered { heading, rest } => {
                let body = writer.blocks_of(rest, 0);
                format!("{}{body}", part_heading(heading, true))
            }
            Shape::Foot(rest) => format!("#qn-pe-direita[{}]\n\n", writer.blocks_of(rest, 0)),
            Shape::Rest(rest) => writer.blocks_of(rest, 0),
        };
        bodies.push((section.role, text));
    }

    let mut out = String::with_capacity(
        TEMPLATE.len() + bodies.iter().map(|b| b.1.len()).sum::<usize>() + 4096,
    );
    out.push_str(TEMPLATE);
    out.push_str("\n// ---- Dados do trabalho, escritos pelo app ----\n\n");
    let title = details.shown_title();
    let _ = writeln!(
        out,
        "#set document(title: {}, author: ({},))",
        math::string(title),
        math::string(details.author.trim())
    );
    let fonts: Vec<String> = families(details.sans)
        .iter()
        .map(|f| math::string(f))
        .collect();
    let _ = write!(
        out,
        "#show: qn-tese.with(fontes: ({},))\n\n",
        fonts.join(", ")
    );
    let nature = details.shown_nature();
    let has = |role: Role| bodies.iter().any(|(r, _)| *r == role);
    let order = pieces(
        details,
        has,
        notes.figures,
        notes.tables,
        !references.is_empty(),
    );
    let mut parts = bodies.iter().peekable();
    for piece in order {
        match piece {
            Piece::Cover => {
                let _ = write!(
                    out,
                    "#qn-capa(instituicao: {}, unidade: {}, autor: {}, titulo: {}, subtitulo: {}, cidade: {}, ano: {})\n\n",
                    optional(&details.institution),
                    optional(&details.unit),
                    content(&details.author),
                    content(title),
                    optional(&details.subtitle),
                    content(&details.city),
                    content(&details.year),
                );
            }
            Piece::TitlePage => {
                let _ = write!(
                    out,
                    "#qn-rosto(autor: {}, titulo: {}, subtitulo: {}, natureza: {}, orientador: {}, coorientador: {}, cidade: {}, ano: {})\n\n",
                    content(&details.author),
                    content(title),
                    optional(&details.subtitle),
                    content(&nature),
                    optional(&details.advisor),
                    optional(&details.coadvisor),
                    content(&details.city),
                    content(&details.year),
                );
            }
            Piece::Card => {
                let lines: Vec<String> = details
                    .ficha
                    .lines()
                    .map(|l| markup::text(l.trim()))
                    .collect();
                let _ = write!(out, "#qn-ficha[{}]\n\n", lines.join(" #linebreak() "));
            }
            Piece::Part(role) => write_role(&mut out, role, &mut parts),
            Piece::Approval => {
                let _ = write!(
                    out,
                    "#qn-aprovacao(autor: {}, titulo: {}, subtitulo: {}, natureza: {}, data: {}, banca: ({}))\n\n",
                    content(&details.author),
                    content(title),
                    optional(&details.subtitle),
                    content(&nature),
                    optional(&details.approval_date),
                    details
                        .examiners()
                        .iter()
                        .map(|e| format!("{},", content(e)))
                        .collect::<String>(),
                );
            }
            Piece::Keywords(false) => {
                out.push_str(&keywords("Palavras-chave", &details.keywords));
            }
            Piece::Keywords(true) => out.push_str(&keywords("Keywords", &details.keywords_en)),
            Piece::Figures => out.push_str(
                "#outline(title: [LISTA DE ILUSTRAÇÕES], target: figure.where(kind: image))\n\n",
            ),
            Piece::Tables => out.push_str(
                "#outline(title: [LISTA DE TABELAS], target: figure.where(kind: table))\n\n",
            ),
            Piece::Summary => out.push_str("#outline(title: [SUMÁRIO], depth: 5)\n\n"),
            // Its first page is where page numbers start showing.
            Piece::TextStart => {
                out.push_str("#pagebreak(weak: true)\n#metadata(none) <qn:inicio-textual>\n\n");
            }
            Piece::References => {
                out.push_str(&part_heading("REFERÊNCIAS", true));
                let items: Vec<String> = references
                    .iter()
                    .map(|r| format!("[{}],", tree::styled(r)))
                    .collect();
                let _ = write!(out, "#qn-referencias(({}))\n\n", items.join(" "));
            }
        }
    }
    Built { source: out, notes }
}

/// The parts written so far, in order, as `build` walks them.
type Parts<'b> = std::iter::Peekable<std::slice::Iter<'b, (Role, String)>>;

/// Writes every next part of `role` (under its shared heading, if the role
/// has one).
fn write_role(out: &mut String, role: Role, parts: &mut Parts<'_>) {
    let mut first = true;
    while let Some((_, text)) = parts.next_if(|(r, _)| *r == role) {
        if first {
            if let Some(title) = role.shared_title() {
                out.push_str(&part_heading(title, role.in_summary()));
            }
            first = false;
        }
        out.push_str(text);
        out.push_str("\n\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, chapter_section, para, section, silva_marks, table_quote_list};
    use serde_json::json;

    /// The shared details, with characters Typst markup must escape.
    fn details() -> Details {
        fixture::details(
            "Um título de teste: com *asteriscos* e #cerquilha",
            "subtítulo [entre colchetes]",
            "Tal, Fulana de\n  Um título de teste / Fulana de Tal. -- 2026.",
        )
    }

    #[test]
    fn codes_round_trip_and_letters_count_on() {
        for role in Role::ALL {
            assert_eq!(Role::from_code(role.code()), Some(role));
        }
        assert_eq!(Kind::from_code("tcc"), Some(Kind::Tcc));
        assert_eq!(Role::from_code("capa"), None);
        assert_eq!(letter(0), "A");
        assert_eq!(letter(25), "Z");
        assert_eq!(letter(26), "AA");
    }

    #[test]
    fn a_whole_thesis_compiles_with_every_part_in_its_place() {
        let chapter = json!([
            {"t": "Para", "c": {"content": [
                {"t": "Text", "c": "Como diz "}, {"t": "Cite", "c": ["silva"]},
                {"t": "Text", "c": ", ver "}, {"t": "Ref", "c": "tab"}, {"t": "Text", "c": " e "},
                {"t": "Ref", "c": "eq"}, {"t": "Text", "c": "."}
            ]}},
            {"t": "MathBlock", "c": {"tex": "\\frac{a}{b} = \\sqrt{c}", "id": "eq"}},
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Subseção"}], "id": "sub"}}
        ]);
        let mut chapter = chapter.as_array().cloned().unwrap_or_default();
        chapter.extend(table_quote_list(1, "um"));
        chapter.push(json!({"t": "Para", "c": {"content": [{"t": "Image", "c": {"src": "x.png", "alt": "um gráfico"}}]}}));
        let chapter = Value::Array(chapter);
        let apendice = json!([
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Questionário "}, {"t": "Emph", "c": [{"t": "Text", "c": "aplicado"}]}]}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Material extra."}]}}
        ]);
        let metodo = json!([
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Método"}], "id": "metodo"}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Texto."}]}}
        ]);
        let parts = fixture::Parts::new();
        let agradecimentos = para("Obrigada.");
        let mut sections = parts.sections(&apendice, &chapter);
        sections.push(section(Role::Agradecimentos, "", 0, &agradecimentos));
        sections.push(section(Role::Texto, "Método", 1, &metodo));
        let marks = silva_marks();
        let references = vec![vec![
            Styled {
                text: "SILVA, A. ".into(),
                ..Styled::default()
            },
            Styled {
                text: "Um livro".into(),
                bold: true,
                ..Styled::default()
            },
            Styled {
                text: ". São Paulo: Editora, 2020.".into(),
                ..Styled::default()
            },
        ]];
        let built = build(&details(), &sections, &marks, &references);
        let src = &built.source;
        // The parts come in the order of the rules, not of the manuscript.
        let at = |needle: &str| {
            src.find(needle)
                .unwrap_or_else(|| panic!("{needle} missing:\n{src}"))
        };
        assert!(at("#qn-capa(") < at("#qn-rosto("));
        assert!(at("#qn-rosto(") < at("#qn-aprovacao("));
        assert!(at("[RESUMO]") < at("[ABSTRACT]"));
        assert!(at("[ABSTRACT]") < at("[SUMÁRIO]"));
        assert!(at("[SUMÁRIO]") < at("[Introdução]"));
        assert!(at("[Introdução]") < at("[Método]"));
        assert!(at("[REFERÊNCIAS]") < at("APÊNDICE A – Questionário aplicado]"));
        // The note's own "# Title" is the section heading, one level below
        // its parent; a section without one gets its title, and the
        // headings in its text go below that.
        assert!(src.contains("#heading(level: 1)[Introdução]"), "{src}");
        assert!(
            src.contains("#heading(level: 2)[Subseção] <qn-sub>"),
            "{src}"
        );
        assert!(
            src.contains("#heading(level: 2)[Método] <qn-metodo>"),
            "{src}"
        );
        assert_eq!(src.matches("[Método]").count(), 1, "{src}");
        assert!(
            !src.contains("[Questionário"),
            "the appendix's own heading is dropped: {src}"
        );
        assert!(src.contains("Silva \\(2020)"), "{src}");
        assert!(src.contains("#ref(<qn-tab>)"));
        assert_eq!(built.notes.tables, 1);
        assert_eq!(built.notes.images_left_out, 1);
        let pdf = qn_leitor::typeset(src, &[])
            .unwrap_or_else(|e| panic!("{e:?}\n{src}"))
            .pdf;
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn awkward_notes_still_compile() {
        // A call followed by "(", a heading and page breaks inside
        // containers, ids that look like the template's label or hold a
        // character Typst refuses in a label: each once broke the source.
        let t = |text: &str| json!({"t": "Text", "c": text});
        let chapter = json!([
            {"t": "Para", "c": {"content": [
                {"t": "Strong", "c": [t("Fig.")]}, t("(a) "), {"t": "Code", "c": "map"}, t("(x) "),
                {"t": "Emph", "c": [t("a")]}, t("(read(\"main.typ\")) "),
                {"t": "Ref", "c": "inicio-textual"}, t(" "), {"t": "Ref", "c": "eq²"},
                t(" página "), {"t": "CurrentPage"}, t(" de "), {"t": "TotalPages"},
                t(" "), {"t": "Ref", "c": "fig: 1.a"}, t(" "), {"t": "Ref", "c": "margem"},
            ]}},
            {"t": "Heading", "c": {"level": 2, "content": [t("Início")], "id": "inicio-textual"}},
            {"t": "MathBlock", "c": {"tex": "x", "id": "eq²"}},
            {"t": "MathBlock", "c": {"tex": "y", "id": "fig: 1.a"}},
            {"t": "PageMargin", "c": {"position": "top", "content": [
                {"t": "Heading", "c": {"level": 2, "content": [t("Margem")], "id": "margem"}},
            ]}},
            {"t": "Quote", "c": {"children": [
                {"t": "Heading", "c": {"level": 1, "content": [t("Dentro")]}},
                {"t": "PageBreak", "c": null},
            ]}},
            {"t": "List", "c": {"ordered": false, "items": [
                {"children": [{"t": "PageBreak", "c": null}, {"t": "Heading", "c": {"level": 1, "content": [t("Item")]}}]},
            ]}},
            {"t": "PageBreak", "c": null},
        ]);
        let resumo = para("(começa com parêntese)");
        let sections = [
            section(Role::Resumo, "Resumo", 0, &resumo),
            chapter_section(&chapter),
        ];
        let built = build(&details(), &sections, &HashMap::new(), &[]);
        let src = &built.source;
        assert!(!src.contains("read("), "{src}");
        assert_eq!(
            src.matches("#metadata(none) <qn:inicio-textual>").count(),
            1,
            "{src}"
        );
        assert!(src.contains("counter(page).final().first()"), "{src}");
        let pdf = qn_leitor::typeset(src, &[])
            .unwrap_or_else(|e| panic!("{e:?}\n{src}"))
            .pdf;
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn a_thesis_with_nothing_filled_in_still_compiles() {
        let built = build(&Details::default(), &[], &HashMap::new(), &[]);
        let pdf = qn_leitor::typeset(&built.source, &[])
            .unwrap_or_else(|e| panic!("{e:?}"))
            .pdf;
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn a_catalogue_card_too_long_for_its_box_is_refused_not_cut() {
        let typeset = |ficha: String| {
            let mut d = details();
            d.ficha = ficha;
            let built = build(&d, &[], &HashMap::new(), &[]);
            qn_leitor::typeset(&built.source, &[])
        };
        // A card of a few lines fits, smaller letters if need be.
        assert!(typeset(details().ficha).is_ok());
        let lines = typeset("Linha da ficha.\n".repeat(14));
        assert!(lines.is_ok(), "{lines:?}");
        // One with more lines than the box holds says so.
        match typeset("Linha da ficha.\n".repeat(60)) {
            Err(qn_leitor::TypesetError::Refused(why)) => {
                assert!(why.contains("ficha catalográfica"), "{why}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn every_printable_character_and_every_formula_compiles() {
        // All of ASCII's punctuation, in a title, a paragraph and a
        // reference, and a spread of formulas: Typst must accept them all.
        let ascii: String = (0x20u8..0x7f).map(char::from).collect();
        let formulas = [
            "x^2 + y_i",
            "\\frac{1}{2}",
            "\\sqrt[3]{x}",
            "\\sum_{i=1}^{n} i",
            "\\int_0^\\infty e^{-x} dx",
            "\\alpha \\beta \\Gamma",
            "\\left( a \\right)",
            "\\{ a, b \\}",
            "a \\leq b \\neq c",
            "\\text{se } x > 0",
            "\\mathbf{v} \\cdot \\vec{u}",
            "\\hat{x} \\bar{y}",
            "\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}",
            "f(x) = \\begin{cases} 1 & x > 0 \\\\ 0 & x \\le 0 \\end{cases}",
            "\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}",
            "\\unknowncommand{x}",
            "a % comment",
            "\\mathbb{R} \\to \\mathcal{C}",
            "x', \"y\"; z: [0, 1)",
            "#$@/\\\\",
            "\\sqrt{} \\hat{} \\frac{}{} \\sqrt[]{x} \\mathbf{}",
            "\\sqrt",
            "\\frac12 + x^23",
            "{2^3}^4 + {a, b}_1",
        ];
        let mut nodes = vec![json!({"t": "Para", "c": {"content": [{"t": "Text", "c": ascii}]}})];
        for f in formulas {
            nodes.push(json!({"t": "MathBlock", "c": {"tex": f}}));
            nodes.push(json!({"t": "Para", "c": {"content": [{"t": "MathInline", "c": f}]}}));
        }
        let nodes = Value::Array(nodes);
        let sections = [section(Role::Texto, &ascii, 0, &nodes)];
        let references = vec![vec![Styled {
            text: ascii.clone(),
            italic: true,
            ..Styled::default()
        }]];
        let mut d = details();
        d.title = ascii.clone();
        d.author = ascii.clone();
        d.keywords = vec![ascii.clone()];
        let built = build(&d, &sections, &HashMap::new(), &references);
        let pdf = qn_leitor::typeset(&built.source, &[])
            .unwrap_or_else(|e| panic!("{e:?}\n{}", built.source))
            .pdf;
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
