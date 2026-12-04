//! Covers: one page in Quarkdown, made from a template and the note's own
//! data (title, authors, journal, year, kind of study, folder, date).
//!
//! The app brings a few templates, and anyone can write their own. A
//! template someone wrote sits in the manifest, so it is encrypted and
//! reaches the account's other devices like a folder does. Which template
//! a note uses sits in the note itself, in its element map under
//! [`COVER_ELEMENT`], so it travels with the note.
//!
//! The note's data never goes into the template's text. Each field reaches
//! the engine as a file of the request, and the template reads it with
//! `.read {titulo}`, which the engine shows as plain text: a title that
//! happens to look like Quarkdown (`.box {…}`) is shown as written and
//! never run.

use std::collections::{BTreeMap, HashMap};

use qn_store::NoteKind;
use serde::{Deserialize, Serialize};

use crate::manifest::ManifestCover;
use crate::{CoreError, Result, Workspace};

/// Where a note keeps its choice of cover: `{"template": "id"}`, or
/// `{"template": null}` for no cover. With nothing there, an article takes
/// [`DEFAULT_SCIENTIFIC`] and any other note has no cover.
pub const COVER_ELEMENT: &str = "quark-cover";
/// The cover an article takes until the person picks another.
pub const DEFAULT_SCIENTIFIC: &str = "cientifica";
/// Longest name of a template.
pub const MAX_COVER_NAME: usize = 60;
/// Largest template, in bytes.
pub const MAX_COVER_SOURCE: usize = 16 * 1024;
/// Most templates one account keeps, besides the app's own.
pub const MAX_COVER_TEMPLATES: usize = 50;
/// Longest value of a field, in characters. A cover is one page: more
/// would only spill off it.
pub const MAX_FIELD_CHARS: usize = 400;
/// Authors named on a cover; the rest are "et al.".
pub const MAX_COVER_AUTHORS: usize = 6;
/// The color of a cover whose note has no folder color.
pub const DEFAULT_COLOR: &str = "#3b5b8c";
/// The fields a template can read, each with `.read {name}`.
pub const COVER_FIELDS: &[&str] = &[
    "titulo",
    "subtitulo",
    "autores",
    "revista",
    "ano",
    "tipo",
    "doi",
    "data",
    "pasta",
    "cor",
    "tinta",
];
/// Ids of templates written here start with this, so none ever takes the
/// name of one of the app's.
const CUSTOM_PREFIX: &str = "u-";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverKind {
    /// For an article: title, authors, journal, year, kind of study.
    Scientific,
    /// For any other note: title, subtitle, date.
    Note,
}

impl CoverKind {
    /// The name stored and shown for this kind of cover.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scientific => "scientific",
            Self::Note => "note",
        }
    }

    /// The kind a stored name stands for, if it is one.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "scientific" => Some(Self::Scientific),
            "note" => Some(Self::Note),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CoverTemplate {
    pub id: String,
    /// Empty for the app's own, which the window names in its language.
    pub name: String,
    pub kind: CoverKind,
    pub source: String,
    pub builtin: bool,
}

/// The app's templates: id, kind and Quarkdown.
const BUILTIN: &[(&str, CoverKind, &str)] = &[
    (
        DEFAULT_SCIENTIFIC,
        CoverKind::Scientific,
        include_str!("covers/cientifica.qd"),
    ),
    (
        "cientifica-faixa",
        CoverKind::Scientific,
        include_str!("covers/cientifica-faixa.qd"),
    ),
    ("nota", CoverKind::Note, include_str!("covers/nota.qd")),
    (
        "nota-cor",
        CoverKind::Note,
        include_str!("covers/nota-cor.qd"),
    ),
];

/// What the person chose for a note's cover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "choice", content = "template", rename_all = "lowercase")]
pub enum CoverChoice {
    /// Nothing chosen: an article has [`DEFAULT_SCIENTIFIC`], any other
    /// note has none.
    Default,
    /// No cover, even on an article.
    None,
    Template(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteCover {
    pub choice: CoverChoice,
    /// The template the note's cover is made from now, if it has one. A
    /// template that was chosen and later deleted (or not synced here yet)
    /// gives way to the default.
    pub template: Option<String>,
}

/// What only the window knows: the kinds of study in its language, the
/// palette's colors and the time zone, for the date.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct CoverContext {
    /// Kind of study code ("intervention") to its name.
    #[serde(default)]
    pub study: HashMap<String, String>,
    /// Palette name ("blue") to `#rrggbb`.
    #[serde(default)]
    pub colors: HashMap<String, String>,
    /// Minutes to add to UTC for the local time.
    #[serde(default)]
    pub tz_offset_min: i32,
}

/// One cover, ready for the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverRequest {
    /// The template's id; empty for a template being written.
    pub template: String,
    pub kind: CoverKind,
    pub source: String,
    /// One file per field of [`COVER_FIELDS`], each present, even empty, so
    /// `.read` never fails on a field the note does not have.
    pub files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct StoredChoice {
    template: Option<String>,
}

/// Whether `c` is a `#rrggbb` color.
fn is_hex_color(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit)
}

/// One color channel of `#rrggbb` at byte `at`, made linear (sRGB).
fn channel(c: &str, at: usize) -> f64 {
    let v = u8::from_str_radix(&c[at..at + 2], 16).unwrap_or(0) as f64 / 255.0;
    if v <= 0.03928 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of a `#rrggbb` color (WCAG formula).
fn luminance(c: &str) -> f64 {
    0.2126 * channel(c, 1) + 0.7152 * channel(c, 3) + 0.0722 * channel(c, 5)
}

/// White or near-black, whichever reads better on `color` (`#rrggbb`).
pub fn ink_for(color: &str) -> &'static str {
    const DARK: &str = "#1d1d1f";
    let l = luminance(color);
    let on_white = 1.05 / (l + 0.05);
    let on_dark = (l + 0.05) / (luminance(DARK) + 0.05);
    if on_white >= on_dark { "#ffffff" } else { DARK }
}

/// `ms` (Unix time) as `yyyy-mm-dd` in local time.
fn local_date(ms: i64, tz_offset_min: i32) -> String {
    let secs = ms.div_euclid(1000) + i64::from(tz_offset_min) * 60;
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// One line of at most `MAX_FIELD_CHARS`. A longer one ends at the last
/// whole word that fits, with "…", so a cover never shows half a word.
fn clip(s: &str) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= MAX_FIELD_CHARS {
        return joined;
    }
    let room: String = joined.chars().take(MAX_FIELD_CHARS - 1).collect();
    let cut = match room.rfind(' ') {
        Some(i) if i > 0 => room[..i].to_owned(),
        _ => room,
    };
    format!("{cut}…")
}

/// A template from another device, when it is one this version can use.
fn custom_of(c: ManifestCover) -> Option<CoverTemplate> {
    let kind = CoverKind::parse(&c.kind)?;
    let name = c.name.trim().to_owned();
    (c.id.starts_with(CUSTOM_PREFIX)
        && !name.is_empty()
        && name.chars().count() <= MAX_COVER_NAME
        && c.source.len() <= MAX_COVER_SOURCE)
        .then_some(CoverTemplate {
            id: c.id,
            name,
            kind,
            source: c.source,
            builtin: false,
        })
}

impl Workspace {
    /// The app's templates, then the account's, by name.
    pub fn cover_templates(&mut self) -> Result<Vec<CoverTemplate>> {
        let mut out: Vec<CoverTemplate> = BUILTIN
            .iter()
            .map(|(id, kind, source)| CoverTemplate {
                id: (*id).to_owned(),
                name: String::new(),
                kind: *kind,
                source: (*source).to_owned(),
                builtin: true,
            })
            .collect();
        out.extend(self.custom_covers()?);
        Ok(out)
    }

    /// The account's own templates, from the manifest, sorted by name.
    fn custom_covers(&mut self) -> Result<Vec<CoverTemplate>> {
        self.fresh_manifest()?;
        let mut mine: Vec<CoverTemplate> = self
            .manifest
            .covers()
            .into_iter()
            .filter_map(custom_of)
            .collect();
        mine.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(mine)
    }

    /// The template with this id, the app's own or the account's.
    fn cover_template(&mut self, id: &str) -> Result<Option<CoverTemplate>> {
        Ok(self.cover_templates()?.into_iter().find(|t| t.id == id))
    }

    /// Keeps a template: a new one when `id` is none, otherwise the
    /// account's template `id`, rewritten. The app's own cannot be changed.
    pub fn save_cover_template(
        &mut self,
        id: Option<&str>,
        name: &str,
        kind: CoverKind,
        source: &str,
    ) -> Result<CoverTemplate> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err(CoreError::Invalid("the template needs a name".into()));
        }
        if name.chars().count() > MAX_COVER_NAME {
            return Err(CoreError::Invalid(format!(
                "a template's name has at most {MAX_COVER_NAME} characters"
            )));
        }
        if source.trim().is_empty() {
            return Err(CoreError::Invalid("the template is empty".into()));
        }
        if source.len() > MAX_COVER_SOURCE {
            return Err(CoreError::Invalid(format!(
                "a template has at most {} KB",
                MAX_COVER_SOURCE / 1024
            )));
        }
        let mine = self.custom_covers()?;
        let (id, created) = match id {
            Some(id) => {
                let Some(old) = mine.iter().find(|t| t.id == id) else {
                    return Err(if BUILTIN.iter().any(|(b, ..)| *b == id) {
                        CoreError::Invalid("the app's own templates cannot be changed".into())
                    } else {
                        CoreError::NotFound(format!("cover template {id}"))
                    });
                };
                let created = self
                    .manifest
                    .covers()
                    .into_iter()
                    .find(|c| c.id == old.id)
                    .map_or(0, |c| c.created);
                (old.id.clone(), created)
            }
            None => {
                if mine.len() >= MAX_COVER_TEMPLATES {
                    return Err(CoreError::Invalid(format!(
                        "an account keeps at most {MAX_COVER_TEMPLATES} templates; delete one first"
                    )));
                }
                (
                    format!("{CUSTOM_PREFIX}{}", crate::new_id()),
                    crate::now_ms(),
                )
            }
        };
        let entry = ManifestCover {
            id: id.clone(),
            name: name.clone(),
            kind: kind.as_str().to_owned(),
            source: source.to_owned(),
            created,
        };
        self.write_manifest(|_, m| m.put_cover(&entry))?;
        Ok(CoverTemplate {
            id,
            name,
            kind,
            source: source.to_owned(),
            builtin: false,
        })
    }

    /// Deletes the account's template `id`. Notes that used it take the
    /// default cover again.
    pub fn delete_cover_template(&mut self, id: &str) -> Result<()> {
        if BUILTIN.iter().any(|(b, ..)| *b == id) {
            return Err(CoreError::Invalid(
                "the app's own templates cannot be deleted".into(),
            ));
        }
        self.fresh_manifest()?;
        if !self.manifest.covers().iter().any(|c| c.id == id) {
            return Err(CoreError::NotFound(format!("cover template {id}")));
        }
        self.write_manifest(|_, m| m.remove_cover(id))
    }

    /// Reloads the manifest first if another device changed it.
    fn fresh_manifest(&mut self) -> Result<()> {
        if self.manifest_stale {
            self.reload_manifest()?;
        }
        Ok(())
    }

    /// The note's row, refusing a note that is not a text note.
    fn require_doc(&mut self, id: &str) -> Result<qn_store::NoteRow> {
        let row = self.store.note(id)?;
        if row.kind != NoteKind::Doc {
            return Err(CoreError::Invalid("only text notes have a cover".into()));
        }
        Ok(row)
    }

    /// The cover choice saved in the note's element map; none saved, or one
    /// that does not read, counts as the default.
    fn stored_choice(&mut self, id: &str) -> Result<CoverChoice> {
        let json = self.peek_doc(id, |d| {
            d.canvas_elements()
                .into_iter()
                .find_map(|(k, v)| (k == COVER_ELEMENT).then_some(v))
        })?;
        // A choice that does not read is taken as none made.
        Ok(
            match json.and_then(|j| serde_json::from_str::<StoredChoice>(&j).ok()) {
                None => CoverChoice::Default,
                Some(StoredChoice { template: None }) => CoverChoice::None,
                Some(StoredChoice { template: Some(t) }) => CoverChoice::Template(t),
            },
        )
    }

    /// Note `id`'s cover: what was chosen and the template in effect.
    pub fn note_cover(&mut self, id: &str) -> Result<NoteCover> {
        self.require_doc(id)?;
        let choice = self.stored_choice(id)?;
        let template = self.effective_cover(id, &choice)?.map(|t| t.id);
        Ok(NoteCover { choice, template })
    }

    /// The template a choice comes to: the one chosen, or for the default the
    /// scientific template when the note holds a reference, otherwise none.
    fn effective_cover(&mut self, id: &str, choice: &CoverChoice) -> Result<Option<CoverTemplate>> {
        let chosen = match choice {
            CoverChoice::None => return Ok(None),
            CoverChoice::Template(t) => self.cover_template(t)?,
            CoverChoice::Default => None,
        };
        if chosen.is_some() {
            return Ok(chosen);
        }
        if self.reference(id)?.is_some() {
            self.cover_template(DEFAULT_SCIENTIFIC)
        } else {
            Ok(None)
        }
    }

    /// Sets note `id`'s cover.
    pub fn set_note_cover(&mut self, id: &str, choice: &CoverChoice) -> Result<NoteCover> {
        self.require_doc(id)?;
        match choice {
            CoverChoice::Default => {
                if self.stored_choice(id)? != CoverChoice::Default {
                    self.canvas_remove(id, COVER_ELEMENT)?;
                }
            }
            CoverChoice::None => {
                self.canvas_put(id, COVER_ELEMENT, r#"{"template":null}"#)?;
            }
            CoverChoice::Template(t) => {
                if self.cover_template(t)?.is_none() {
                    return Err(CoreError::NotFound(format!("cover template {t}")));
                }
                let json = serde_json::json!({ "template": t }).to_string();
                self.canvas_put(id, COVER_ELEMENT, &json)?;
            }
        }
        self.note_cover(id)
    }

    /// Note `id`'s cover for the engine, or none when it has no cover.
    /// `template` asks for that template instead of the note's (the
    /// gallery shows each one with the note's data); `source` for a
    /// template still being written, which is never kept here.
    pub fn cover_request(
        &mut self,
        id: &str,
        template: Option<&str>,
        source: Option<(&str, CoverKind)>,
        ctx: &CoverContext,
    ) -> Result<Option<CoverRequest>> {
        let row = self.require_doc(id)?;
        let (template, kind, source) = match (source, template) {
            (Some((src, kind)), _) => {
                if src.len() > MAX_COVER_SOURCE {
                    return Err(CoreError::Invalid(format!(
                        "a template has at most {} KB",
                        MAX_COVER_SOURCE / 1024
                    )));
                }
                (String::new(), kind, src.to_owned())
            }
            (None, Some(t)) => {
                let t = self
                    .cover_template(t)?
                    .ok_or_else(|| CoreError::NotFound(format!("cover template {t}")))?;
                (t.id, t.kind, t.source)
            }
            (None, None) => {
                let choice = self.stored_choice(id)?;
                match self.effective_cover(id, &choice)? {
                    Some(t) => (t.id, t.kind, t.source),
                    None => return Ok(None),
                }
            }
        };
        let files = self.cover_fields(&row, ctx)?;
        Ok(Some(CoverRequest {
            template,
            kind,
            source,
            files,
        }))
    }

    /// The values a template fills in for this note: title, date, folder,
    /// the folder's color with ink that reads on it, and the reference's
    /// fields when there is one.
    fn cover_fields(
        &mut self,
        row: &qn_store::NoteRow,
        ctx: &CoverContext,
    ) -> Result<BTreeMap<String, String>> {
        let reference = self.reference(&row.id)?;
        let folder = match &row.folder_id {
            Some(f) => self.store.folders()?.into_iter().find(|x| &x.id == f),
            None => None,
        };
        let color = folder
            .as_ref()
            .and_then(|f| f.color.as_deref())
            .and_then(|c| {
                if is_hex_color(c) {
                    Some(c.to_owned())
                } else {
                    ctx.colors.get(c).filter(|h| is_hex_color(h)).cloned()
                }
            })
            .unwrap_or_else(|| DEFAULT_COLOR.to_owned());
        let mut f: BTreeMap<String, String> = COVER_FIELDS
            .iter()
            .map(|k| ((*k).to_owned(), String::new()))
            .collect();
        let mut put = |k: &str, v: &str| {
            f.insert(k.to_owned(), clip(v));
        };
        // The list's title stops at 120 characters, often mid-word; a cover
        // has room for the whole first line.
        let title = crate::workspace::full_title(&self.doc(&row.id)?.text());
        put("titulo", &title);
        put("data", &local_date(row.created_at, ctx.tz_offset_min));
        put("pasta", folder.as_ref().map_or("", |x| x.name.as_str()));
        put("tinta", ink_for(&color));
        put("cor", &color);
        match &reference {
            Some(r) => {
                if !r.title.trim().is_empty() {
                    put("titulo", &r.title);
                }
                if let Some(s) = r.extra.get("subtitle").and_then(|v| v.as_str()) {
                    put("subtitulo", s);
                }
                let mut names: Vec<String> = r
                    .authors
                    .iter()
                    .take(MAX_COVER_AUTHORS)
                    .map(qn_cite::Name::display)
                    .collect();
                if r.authors.len() > MAX_COVER_AUTHORS {
                    names.push("et al.".into());
                }
                put("autores", &names.join("; "));
                put("revista", &r.container);
                if let Some(d) = r.issued {
                    put("ano", &d.year.to_string());
                }
                put("doi", &r.doi);
                let study = r
                    .extra
                    .get(crate::STUDY_KEY)
                    .and_then(|v| v.as_str())
                    .and_then(|code| ctx.study.get(code));
                if let Some(label) = study {
                    put("tipo", label);
                }
            }
            None => put("subtitulo", &row.excerpt),
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_local_and_ink_reads_on_its_color() {
        // 2026-12-02 01:30 UTC is still the 1st in São Paulo (UTC-3).
        let ms = 1_796_175_000_000;
        assert_eq!(local_date(ms, 0), "2026-12-02");
        assert_eq!(local_date(ms, -180), "2026-12-01");
        assert_eq!(local_date(0, 0), "1970-01-01");
        assert_eq!(local_date(951_782_400_000, 0), "2000-02-29");
        assert_eq!(ink_for("#1565c0"), "#ffffff");
        assert_eq!(ink_for("#ffd54f"), "#1d1d1f");
        assert_eq!(ink_for("#ffffff"), "#1d1d1f");
        assert_eq!(ink_for("#000000"), "#ffffff");
    }

    /// A cover page is 420 × 594 px (the window draws it at that size and
    /// scales it down), and a title can take five lines or more. So no
    /// template of the app holds the title in a band of fixed height, which
    /// cuts it off, and none spends more than a third of the page before it,
    /// which pushes what follows it off the page.
    #[test]
    fn a_long_title_has_room_on_every_template_of_the_app() {
        const PAGE_PX: u32 = 594;
        let attr = |line: &str, name: &str| {
            let key = format!(" {name}:{{");
            line.find(&key).map(|i| {
                let rest = &line[i + key.len()..];
                rest[..rest.find('}').unwrap()].to_owned()
            })
        };
        let px = |v: &str| {
            let first = v.split_whitespace().next().unwrap_or("0");
            first.trim_end_matches("px").parse::<u32>().unwrap()
        };
        for (id, _, source) in BUILTIN {
            let (before, _) = source.split_once("# .read {titulo}").unwrap();
            let mut space = 0;
            for line in before.lines().map(str::trim_start) {
                if line.starts_with(".container") {
                    if let Some(h) = attr(line, "height") {
                        assert_eq!(h, "100%", "{id}: the title is in a band of fixed height");
                    }
                    space += attr(line, "padding").map(|p| px(&p)).unwrap_or(0);
                } else if line.starts_with(".whitespace") {
                    space += px(&attr(line, "height").unwrap());
                }
            }
            assert!(space <= PAGE_PX / 3, "{id}: {space}px before the title");
        }
    }

    #[test]
    fn a_template_from_another_device_is_used_only_when_sane() {
        let ok = ManifestCover {
            id: "u-1".into(),
            name: " Minha ".into(),
            kind: "note".into(),
            source: "# .read {titulo}".into(),
            created: 0,
        };
        assert_eq!(custom_of(ok.clone()).unwrap().name, "Minha");
        for bad in [
            ManifestCover {
                kind: "poster".into(),
                ..ok.clone()
            },
            ManifestCover {
                id: "cientifica".into(),
                ..ok.clone()
            },
            ManifestCover {
                name: "  ".into(),
                ..ok.clone()
            },
            ManifestCover {
                name: "x".repeat(MAX_COVER_NAME + 1),
                ..ok.clone()
            },
            ManifestCover {
                source: "x".repeat(MAX_COVER_SOURCE + 1),
                ..ok
            },
        ] {
            assert_eq!(custom_of(bad), None);
        }
    }
}
