//! Thesis mode of a manuscript (phase 17, deliverable 2): the details the
//! cover, title page and approval page are made from, the part each section
//! plays (abstract, text, appendix...), and what the PDF needs from the
//! vault: the sections' texts in order and the citations formatted in ABNT.
//!
//! The details live in the manuscript's element map beside its sections,
//! one value per field, so two devices that fill in different fields keep
//! both:
//!
//! - `t:kind`: "tese", "dissertacao" or "tcc" (absent: a thesis);
//! - `t:subtitle`, `t:author`, `t:institution`, `t:unit`, `t:city`,
//!   `t:year`, `t:nature`, `t:advisor`, `t:coadvisor`, `t:approval_date`,
//!   `t:ficha`: text (absent: not given);
//! - `t:examiners`, `t:keywords`, `t:keywords_en`: lists of text;
//! - `t:sans`: `true` for the Arial family;
//! - `s:<id>:part`: the part a section plays (absent: the text).
//!
//! The title is the manuscript's own. A device of an older version reads
//! none of these keys and keeps them as they are.
//!
//! Analogy: the form a graduate office hands out with the binder. The
//! binder (the manuscript) holds the chapters; the form says who wrote it,
//! for which programme, and which booklet is the abstract and which an
//! appendix. The binding (the PDF) is made from both.

use std::collections::{BTreeMap, HashMap};

use qn_cite::Reference;
use qn_tese::abnt::{Details, Kind, Role};
use qn_tese::tree::Styled;

use crate::keyed::prelude::*;

/// Longest one-line detail (an author, an institution, a city), in
/// characters.
pub const MAX_THESIS_FIELD: usize = 300;
/// Longest nature line (what the work is and for which degree).
pub const MAX_THESIS_NATURE: usize = 1_000;
/// Longest catalogue card, in characters; the one detail with line breaks.
pub const MAX_THESIS_FICHA: usize = 3_000;
/// Most members of the examining board.
pub const MAX_EXAMINERS: usize = 10;
/// Most keywords in each language.
pub const MAX_KEYWORDS: usize = 12;
/// Longest keyword, in characters.
pub const MAX_KEYWORD: usize = 100;

/// The thesis details as the editor shows and sends them. Empty text, an
/// empty list or `false` means "not given".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThesisDetails {
    /// "tese", "dissertacao" or "tcc"; empty reads as "tese".
    pub kind: String,
    pub subtitle: String,
    pub author: String,
    pub institution: String,
    pub unit: String,
    pub city: String,
    pub year: String,
    /// The nature line; the PDF writes one from the kind when empty.
    pub nature: String,
    pub advisor: String,
    pub coadvisor: String,
    pub examiners: Vec<String>,
    pub approval_date: String,
    pub keywords: Vec<String>,
    pub keywords_en: Vec<String>,
    /// The Arial family instead of Times.
    pub sans: bool,
    /// The catalogue card the library made, line by line.
    pub ficha: String,
}

/// The one-line text fields, by the key they are stored under, in the
/// order of the form.
fn text_fields(d: &ThesisDetails) -> [(&'static str, &String); 10] {
    [
        ("subtitle", &d.subtitle),
        ("author", &d.author),
        ("institution", &d.institution),
        ("unit", &d.unit),
        ("city", &d.city),
        ("year", &d.year),
        ("nature", &d.nature),
        ("advisor", &d.advisor),
        ("coadvisor", &d.coadvisor),
        ("approval_date", &d.approval_date),
    ]
}

/// The list fields, by the key they are stored under.
fn list_fields(d: &ThesisDetails) -> [(&'static str, &Vec<String>); 3] {
    [
        ("examiners", &d.examiners),
        ("keywords", &d.keywords),
        ("keywords_en", &d.keywords_en),
    ]
}

/// Refuses a detail with a short reason, the way the manuscript refuses an
/// op.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("manuscript: {why}"))
}

/// Refuses a list longer than `most`, or with an item that is blank, too
/// long or not on one line.
fn check_list(list: &[String], most: usize, longest: usize, what: &str) -> Result<()> {
    if list.len() > most {
        return Err(bad(&format!("more than {most} {what}")));
    }
    for item in list {
        check_label("manuscript", item, longest, what)?;
        if item.trim().is_empty() {
            return Err(bad(&format!("blank {what}")));
        }
    }
    Ok(())
}

impl ThesisDetails {
    /// The kind of work, a thesis when none (or an unknown one) is stored.
    fn kind(&self) -> Kind {
        Kind::from_code(&self.kind).unwrap_or_default()
    }

    /// Refuses details the PDF could not take: an unknown kind, text too
    /// long or with a line break (the catalogue card may have line breaks,
    /// but no other control character), lists too long.
    pub(crate) fn check(&self) -> Result<()> {
        if !self.kind.is_empty() && Kind::from_code(&self.kind).is_none() {
            return Err(bad("unknown kind of work"));
        }
        for (key, text) in text_fields(self) {
            let most = if key == "nature" {
                MAX_THESIS_NATURE
            } else {
                MAX_THESIS_FIELD
            };
            check_label("manuscript", text, most, key)?;
        }
        if too_long(&self.ficha, MAX_THESIS_FICHA) {
            return Err(bad(&format!(
                "catalogue card longer than {MAX_THESIS_FICHA} characters"
            )));
        }
        if self.ficha.chars().any(|c| c.is_control() && c != '\n') {
            return Err(bad("catalogue card holds a control character"));
        }
        check_list(
            &self.examiners,
            MAX_EXAMINERS,
            MAX_THESIS_FIELD,
            "examiners",
        )?;
        check_list(&self.keywords, MAX_KEYWORDS, MAX_KEYWORD, "keywords")?;
        check_list(&self.keywords_en, MAX_KEYWORDS, MAX_KEYWORD, "keywords")?;
        Ok(())
    }

    /// Every field as stored: its key and its JSON, `None` for one not
    /// given (the key is then removed).
    fn stored(&self) -> Vec<(String, Option<String>)> {
        let text = |s: &str| (!s.is_empty()).then(|| json_str(s));
        let mut out = Vec::with_capacity(16);
        let kind = self.kind();
        out.push((
            "kind".to_owned(),
            (kind != Kind::default()).then(|| json_str(kind.code())),
        ));
        for (key, value) in text_fields(self) {
            out.push((key.to_owned(), text(value)));
        }
        for (key, list) in list_fields(self) {
            let json = (!list.is_empty()).then(|| Value::from(list.clone()).to_string());
            out.push((key.to_owned(), json));
        }
        out.push(("sans".to_owned(), self.sans.then(|| "true".to_owned())));
        out.push(("ficha".to_owned(), text(&self.ficha)));
        out.into_iter()
            .map(|(key, json)| (format!("t:{key}"), json))
            .collect()
    }

    /// Writes into `edits` the fields that differ from `before`, and only
    /// those: a field another device changed at the same time is kept.
    pub(crate) fn changes(&self, before: &ThesisDetails, edits: &mut Edits) {
        let old: HashMap<String, Option<String>> = before.stored().into_iter().collect();
        for (key, json) in self.stored() {
            if old.get(&key) != Some(&json) {
                edits.insert(key, json);
            }
        }
    }

    /// Takes the stored fields in `changed` (as [`Self::changes`] wrote
    /// them: a key removed reads as not given) and leaves the rest.
    pub(crate) fn apply(&mut self, changed: &Edits) {
        for (key, json) in changed {
            let Some(field) = key.strip_prefix("t:") else {
                continue;
            };
            let value = json
                .as_deref()
                .and_then(|j| serde_json::from_str(j).ok())
                .unwrap_or(Value::Null);
            self.read_field(field, value);
        }
    }

    /// Takes stored field `field`. A value of the wrong shape (or from a
    /// newer version) reads as not given, so the rest still shows.
    pub(crate) fn read_field(&mut self, field: &str, value: Value) {
        let list = |v: Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|i| i.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let text = |v: Value| v.as_str().map(str::to_owned).unwrap_or_default();
        match field {
            "kind" => {
                self.kind = text(value);
                if Kind::from_code(&self.kind).is_none() {
                    self.kind.clear();
                }
            }
            "subtitle" => self.subtitle = text(value),
            "author" => self.author = text(value),
            "institution" => self.institution = text(value),
            "unit" => self.unit = text(value),
            "city" => self.city = text(value),
            "year" => self.year = text(value),
            "nature" => self.nature = text(value),
            "advisor" => self.advisor = text(value),
            "coadvisor" => self.coadvisor = text(value),
            "approval_date" => self.approval_date = text(value),
            "examiners" => self.examiners = list(value),
            "keywords" => self.keywords = list(value),
            "keywords_en" => self.keywords_en = list(value),
            "sans" => self.sans = value.as_bool().unwrap_or(false),
            "ficha" => self.ficha = text(value),
            _ => {}
        }
    }

    /// The details as the layout takes them, with the manuscript's title.
    fn for_layout(&self, title: &str) -> Details {
        Details {
            kind: self.kind(),
            title: title.to_owned(),
            subtitle: self.subtitle.clone(),
            author: self.author.clone(),
            institution: self.institution.clone(),
            unit: self.unit.clone(),
            city: self.city.clone(),
            year: self.year.clone(),
            nature: self.nature.clone(),
            advisor: self.advisor.clone(),
            coadvisor: self.coadvisor.clone(),
            examiners: self.examiners.clone(),
            approval_date: self.approval_date.clone(),
            keywords: self.keywords.clone(),
            keywords_en: self.keywords_en.clone(),
            sans: self.sans,
            ficha: self.ficha.clone(),
        }
    }
}

/// The part a stored code names; the text for none or an unknown one.
pub(crate) fn read_part(code: Option<&str>) -> Role {
    code.and_then(Role::from_code).unwrap_or_default()
}

/// Refuses a part code the layout does not know.
pub(crate) fn check_part(code: &str) -> Result<Role> {
    Role::from_code(code).ok_or_else(|| bad("unknown part"))
}

/// A part as stored: its code, removed for the text (the default).
pub(crate) fn part_value(role: Role) -> Option<String> {
    (role != Role::default()).then(|| json_str(role.code()))
}

/// One section of the thesis, its note read now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThesisSection {
    pub part: Role,
    /// The note's title, for a section whose text has no heading.
    pub title: String,
    /// 0 for a chapter, 1 for a section under it, 2 below that.
    pub depth: u64,
    /// The note's text, in the engine's markup.
    pub text: String,
}

/// What the PDF is made from: the details (with the manuscript's title)
/// and the readable sections in order; `skipped` counts the sections left
/// out because their note could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThesisSource {
    pub details: Details,
    pub sections: Vec<ThesisSection>,
    pub skipped: usize,
    /// Sections left out because their note is sensitive and the person
    /// did not ask for them (phase 20, 8b2b).
    pub left_out: usize,
}

/// The citations of a thesis formatted in ABNT: each mark by its group of
/// keys, the reference list, and what could not be formatted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThesisCitations {
    pub marks: HashMap<Vec<String>, Vec<Styled>>,
    pub references: Vec<Vec<Styled>>,
    /// Keys no reference in the vault has: their marks show as the keys.
    pub unknown: Vec<String>,
    /// Keys more than one reference has: which work is meant is unclear,
    /// so they are not formatted either.
    pub shared: Vec<String>,
    /// Why the formatter refused, if it did: then no mark is formatted.
    pub error: Option<String>,
    /// Keys whose only work is a sensitive note's, left out of the list
    /// because the person did not ask for them (phase 20, 8b2b): their
    /// marks show as the keys, as an unknown key's do.
    pub left_out: Vec<String>,
}

/// One run of formatted text as the layout takes it. A link is not kept:
/// the address is in the text already.
fn styled(run: qn_cite::Run) -> Styled {
    Styled {
        text: run.text,
        bold: run.bold,
        italic: run.italic,
        small_caps: run.small_caps,
        underline: run.underline,
        sup: run.sup,
        sub: run.sub,
    }
}

impl Workspace {
    /// What manuscript `id`'s PDF is made from: its details and each
    /// readable section's text with its part and level. The sensitive
    /// sections are left out and counted unless `guarded`: the person
    /// asked for them (phase 20, 8b2b).
    pub fn manuscript_thesis_as(&mut self, id: &str, guarded: bool) -> Result<ThesisSource> {
        let (title, thesis, order) = self.manuscript_parts(id)?;
        let mut sections = Vec::with_capacity(order.len());
        let mut skipped = 0;
        let mut left_out = 0;
        for (note, depth, part) in order {
            let (state, note_title, text) = self.section_note_as(&note, !guarded);
            match text {
                Some(text) => sections.push(ThesisSection {
                    part,
                    title: note_title,
                    depth: u64::from(depth.saturating_sub(1)),
                    text,
                }),
                None if state == crate::SectionState::Held => left_out += 1,
                None => skipped += 1,
            }
        }
        Ok(ThesisSource {
            details: thesis.for_layout(&title),
            sections,
            skipped,
            left_out,
        })
    }

    /// The ABNT marks of `groups` (each the keys of one citation, in the
    /// order of the text) and the list of the works they cite, from the
    /// vault's references (the trash left out), keyed as a `.cite` uses
    /// them. A group with a key that names no work, or more than one, is
    /// not formatted: its keys show in the PDF so the gap is seen, but the
    /// works it does name still go in the list. `groups` come once each, as
    /// `qn_tese::cite_groups` gives them.
    pub fn thesis_citations(&mut self, groups: &[Vec<String>]) -> Result<ThesisCitations> {
        self.thesis_citations_as(groups, true)
    }

    /// [`Self::thesis_citations`], with the works of sensitive notes left
    /// out unless `guarded`: the person asked for them (phase 20, 8b2b). A
    /// key only such works have is listed in `left_out` and its marks show
    /// as the key; a key a sensitive work shares with others still counts
    /// as shared, so which work is meant stays unclear, as it is.
    pub fn thesis_citations_as(
        &mut self,
        groups: &[Vec<String>],
        guarded: bool,
    ) -> Result<ThesisCitations> {
        let mut by_key: BTreeMap<String, Vec<Reference>> = BTreeMap::new();
        // Keys some sensitive note's work has, kept out of the list.
        let mut held: BTreeMap<String, usize> = BTreeMap::new();
        for (note, r) in self.references(None)? {
            if let Some(key) = r.usable_key().map(str::to_owned) {
                if !guarded && self.note_guarded_or_gone(&note)? {
                    *held.entry(key).or_default() += 1;
                    continue;
                }
                // Keyed by the cite key, so the list's entries and the marks
                // name the same work whatever its stored id is.
                by_key
                    .entry(key.clone())
                    .or_default()
                    .push(Reference { id: key, ..r });
            }
        }
        let mut out = ThesisCitations::default();
        let mut kept: Vec<&Vec<String>> = Vec::new();
        let mut works: Vec<Vec<&Reference>> = Vec::new();
        // The known works of groups that cannot be formatted whole. They go
        // to the processor after every kept group, so they reach the list
        // without changing any mark of the text ("Ibid." and the like).
        let mut list_only: Vec<Vec<&Reference>> = Vec::new();
        for group in groups {
            let mut refs = Vec::with_capacity(group.len());
            for key in group {
                let held_here = held.get(key).copied().unwrap_or(0);
                match by_key.get(key).map(Vec::as_slice) {
                    // Another work has the key too: still unclear which.
                    Some([_]) if held_here > 0 => {
                        if !out.shared.contains(key) {
                            out.shared.push(key.clone());
                        }
                    }
                    Some([one]) => refs.push(one),
                    Some([]) | None if held_here > 1 => {
                        if !out.shared.contains(key) {
                            out.shared.push(key.clone());
                        }
                    }
                    Some([]) | None if held_here == 1 => {
                        if !out.left_out.contains(key) {
                            out.left_out.push(key.clone());
                        }
                    }
                    Some([]) | None => {
                        if !out.unknown.contains(key) {
                            out.unknown.push(key.clone());
                        }
                    }
                    Some(_) => {
                        if !out.shared.contains(key) {
                            out.shared.push(key.clone());
                        }
                    }
                }
            }
            if refs.len() == group.len() && !refs.is_empty() {
                kept.push(group);
                works.push(refs);
            } else if !refs.is_empty() {
                list_only.push(refs);
            }
        }
        if works.is_empty() && list_only.is_empty() {
            return Ok(out);
        }
        works.extend(list_only);
        match qn_cite::document(&qn_cite::Style::abnt(), &works) {
            Ok(doc) => {
                // Only the first marks are of kept groups; the rest are of
                // list-only works and are not shown.
                for (group, mark) in kept.into_iter().zip(doc.marks) {
                    out.marks
                        .insert(group.clone(), mark.runs.into_iter().map(styled).collect());
                }
                out.references = doc
                    .list
                    .into_iter()
                    .map(|e| e.formatted.runs.into_iter().map(styled).collect())
                    .collect();
            }
            Err(e) => out.error = Some(e.to_string()),
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> ThesisDetails {
        ThesisDetails {
            kind: "dissertacao".into(),
            author: "Fulana de Tal".into(),
            examiners: vec!["Prof. A".into(), "Prof. B".into()],
            keywords: vec!["sono".into()],
            sans: true,
            ficha: "Tal, Fulana\n  Título.".into(),
            ..ThesisDetails::default()
        }
    }

    #[test]
    fn details_store_only_what_changed_and_read_back() {
        let mut edits = Edits::new();
        filled().changes(&ThesisDetails::default(), &mut edits);
        assert_eq!(edits["t:kind"].as_deref(), Some("\"dissertacao\""));
        assert_eq!(
            edits["t:examiners"].as_deref(),
            Some("[\"Prof. A\",\"Prof. B\"]")
        );
        assert_eq!(edits["t:sans"].as_deref(), Some("true"));
        assert!(
            !edits.contains_key("t:city"),
            "unchanged fields are not written"
        );
        let mut back = ThesisDetails::default();
        back.apply(&edits);
        assert_eq!(back, filled());

        // Clearing a field removes its key; the others are left alone.
        let mut edits = Edits::new();
        let cleared = ThesisDetails {
            examiners: Vec::new(),
            ..filled()
        };
        cleared.changes(&filled(), &mut edits);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits["t:examiners"], None);
        // Applied over other details, only that field changes.
        let mut other = ThesisDetails {
            city: "Natal".into(),
            ..filled()
        };
        other.apply(&edits);
        assert!(other.examiners.is_empty());
        assert_eq!(
            (other.city.as_str(), other.author.as_str()),
            ("Natal", "Fulana de Tal")
        );
    }

    #[test]
    fn bad_details_are_refused_and_odd_stored_ones_read_as_empty() {
        assert!(filled().check().is_ok());
        let refuse = |d: ThesisDetails| assert!(d.check().is_err(), "{d:?}");
        refuse(ThesisDetails {
            kind: "livro".into(),
            ..filled()
        });
        refuse(ThesisDetails {
            author: "a\nb".into(),
            ..filled()
        });
        refuse(ThesisDetails {
            city: "x".repeat(MAX_THESIS_FIELD + 1),
            ..filled()
        });
        refuse(ThesisDetails {
            ficha: "a\u{7}b".into(),
            ..filled()
        });
        refuse(ThesisDetails {
            keywords: vec![" ".into()],
            ..filled()
        });
        refuse(ThesisDetails {
            examiners: vec!["p".into(); MAX_EXAMINERS + 1],
            ..filled()
        });

        let mut d = ThesisDetails::default();
        d.read_field("kind", Value::from("romance"));
        d.read_field("examiners", Value::from("not a list"));
        d.read_field("sans", Value::from("yes"));
        d.read_field("future", Value::from(1));
        assert_eq!(d, ThesisDetails::default());
        assert_eq!(read_part(Some("anexo")), Role::Anexo);
        assert_eq!(read_part(Some("capa")), Role::Texto);
        assert_eq!(part_value(Role::Texto), None);
        assert!(check_part("capa").is_err());
    }

    /// A vault with two works in its references: Silva 2021 and Lima 2019.
    fn two_works() -> (tempfile::TempDir, Workspace) {
        let (d, mut ws) = crate::library::tests::ws();
        ws.import_references(
            None,
            "@book{silva2021, author = {Silva, Ana}, title = {Sono}, year = {2021}}\n\
             @book{lima2019, author = {Lima, Pedro}, title = {Manual}, year = {2019}}\n",
        )
        .unwrap();
        (d, ws)
    }

    /// A citation with one key that names no work is not formatted, but the
    /// work it does name still reaches the reference list.
    #[test]
    fn a_partly_known_citation_keeps_its_known_work_in_the_list() {
        let (_d, mut ws) = two_works();
        let groups = vec![
            vec!["lima2019".to_owned()],
            vec!["silva2021".to_owned(), "typo".to_owned()],
        ];
        let out = ws.thesis_citations(&groups).unwrap();
        assert_eq!(out.error, None);
        assert_eq!(out.unknown, ["typo"]);
        // Only the whole group has a mark; the other shows its keys.
        assert_eq!(out.marks.len(), 1);
        assert!(out.marks.contains_key(&groups[0]));
        let list: Vec<String> = out
            .references
            .iter()
            .map(|runs| runs.iter().map(|r| r.text.as_str()).collect())
            .collect();
        assert_eq!(list.len(), 2, "{list:?}");
        assert!(list.iter().any(|e| e.contains("SILVA")), "{list:?}");
        // A citation whose only key is unknown adds nothing.
        let none = ws.thesis_citations(&[vec!["typo".to_owned()]]).unwrap();
        assert!(none.references.is_empty() && none.marks.is_empty());
    }

    /// The works of sensitive notes stay out of the list unless asked for
    /// (phase 20, 8b2b): a key only they have shows as the key and is
    /// counted; a key a sensitive work shares with another stays unclear.
    #[test]
    fn a_sensitive_work_stays_out_of_the_list_unless_asked_for() {
        let (_d, mut ws) = two_works();
        let note_of = |ws: &mut Workspace, key: &str| {
            let refs = ws.references(None).unwrap();
            refs.into_iter()
                .find(|(_, r)| r.usable_key() == Some(key))
                .unwrap()
                .0
        };
        let silva = note_of(&mut ws, "silva2021");
        ws.set_note_sensitive(&silva, true).unwrap();
        let groups = vec![vec!["silva2021".to_owned()], vec!["lima2019".to_owned()]];
        let texts = |out: &ThesisCitations| -> Vec<String> {
            out.references
                .iter()
                .map(|runs| runs.iter().map(|r| r.text.as_str()).collect())
                .collect()
        };
        let out = ws.thesis_citations_as(&groups, false).unwrap();
        assert_eq!(out.left_out, ["silva2021"]);
        assert!(out.unknown.is_empty() && out.shared.is_empty());
        assert_eq!(out.marks.len(), 1);
        assert!(
            texts(&out).iter().all(|e| !e.contains("SILVA")),
            "{:?}",
            texts(&out)
        );
        // Asked for, it is in the list like any other.
        let all = ws.thesis_citations_as(&groups, true).unwrap();
        assert!(all.left_out.is_empty());
        assert!(texts(&all).iter().any(|e| e.contains("SILVA")));
        // A public work with the same key: which one is meant is unclear.
        let lima = note_of(&mut ws, "lima2019");
        let mut r = ws.reference(&lima).unwrap().unwrap();
        r.extra
            .insert("citation-key".into(), serde_json::json!("silva2021"));
        ws.canvas_put(&lima, crate::CSL_ELEMENT, &qn_cite::to_csl_item(&r))
            .unwrap();
        let shared = ws.thesis_citations_as(&groups, false).unwrap();
        assert_eq!(shared.shared, ["silva2021"]);
        assert!(shared.left_out.is_empty());
    }
}
