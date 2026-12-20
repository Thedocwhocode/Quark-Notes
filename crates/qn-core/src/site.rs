//! Exporting notes as a small website (phase 19, deliverable 2): the text
//! of each chosen note, ready for the engine to render, with its page
//! name and its title. The window cleans the HTML, builds the pages and
//! has them written to a new folder; nothing here reads or writes files.
//!
//! What leaves the vault follows the rules of docs/PUBLICACAO-NA-WEB.md:
//!
//! - only the note's own text: comments, suggestions, snapshots, history,
//!   attachments and folder names live outside it and are never read here;
//! - a link to a note exported with it becomes a link to that note's page,
//!   named by the title the page itself shows;
//! - a link to any other note becomes a fixed text ("uma nota não
//!   publicada"), with no id and no title, so publishing a note never
//!   reveals what the private notes it cites are called;
//! - a page's title is read from its first line with every link in it
//!   read as that fixed text, so one exported note's title cannot carry
//!   the title of another note, exported or not.
//!
//! A link written inside code or a formula is part of that code and stays
//! as written, as in the preview and the other exports.
//!
//! A sensitive note (phase 20, 8b2b) leaves the vault only when the person
//! says so (`guarded`, which needs the drawer open): otherwise it gets no
//! page, is listed apart, and a link to it reads as one to any other note
//! left out, so neither its words nor its title reach the site.
//!
//! Analogy: copying letters out of a diary for a newspaper. Each letter
//! is copied by hand, alone; where it mentions another letter that is
//! also going to print, the copy says "see page 3"; where it mentions one
//! that is not, the copy says "another letter", never its date or its
//! first line. The diary's margin notes stay in the diary.

use std::collections::{HashMap, HashSet};

use qn_store::NoteKind;
use serde::Serialize;

use crate::error::{CoreError, Result};
use crate::links::{escape_markup, with_titles};
use crate::workspace::{Workspace, title_and_excerpt};

/// Most notes one export takes.
pub const MAX_SITE_NOTES: usize = 500;
/// Longest page name, before ".html".
const MAX_PAGE_STEM: usize = 60;
/// Page names the site keeps for itself: the list of pages and the style
/// sheet every page shares, written by the window next to the pages.
const RESERVED_STEMS: [&str; 2] = ["index", "estilo"];

/// One page of an exported site: the text the engine renders, the name of
/// its file in the site's folder and the title it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SiteSource {
    /// `<name>.html`, made of `a`-`z`, `0`-`9` and `-` only.
    pub file: String,
    pub title: String,
    pub source: String,
}

/// An exported site's pages, and the chosen notes left out of it because
/// they are sensitive and the person did not ask to put them in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SiteSources {
    pub pages: Vec<SiteSource>,
    /// The ids of the sensitive notes left out, in the order asked.
    pub left_out: Vec<String>,
}

impl Workspace {
    /// The pages of a site made of the text notes `ids`, in the order
    /// asked (an id given twice counts once). `unpublished` is what a link
    /// to a note left out reads as, and `untitled` the title of a note with
    /// none. Refuses a note that is not a text note, or is in the trash.
    /// A sensitive note gets a page only when `guarded` (the person's yes);
    /// else it is listed in `left_out` and its text is never read (only
    /// its store row, to learn its kind and mark).
    pub fn site_sources(
        &mut self,
        ids: &[String],
        unpublished: &str,
        untitled: &str,
        guarded: bool,
    ) -> Result<SiteSources> {
        let mut seen = HashSet::new();
        let ids: Vec<&String> = ids.iter().filter(|id| seen.insert(id.as_str())).collect();
        if ids.is_empty() {
            return Err(CoreError::Invalid("nenhuma nota escolhida".into()));
        }
        if ids.len() > MAX_SITE_NOTES {
            return Err(CoreError::Invalid(format!(
                "no máximo {MAX_SITE_NOTES} notas por site"
            )));
        }
        let missing = escape_markup(unpublished);
        let mut taken: HashSet<String> = RESERVED_STEMS.iter().map(|s| (*s).to_owned()).collect();
        // First the titles and page names of every page, which the links
        // of the others need; then each text with its links rewritten.
        let mut pages = Vec::with_capacity(ids.len());
        let mut left_out = Vec::new();
        for id in ids {
            let row = self.store.note(id)?;
            if row.kind != NoteKind::Doc || row.trashed_at.is_some() {
                return Err(CoreError::Invalid(
                    "só notas de texto fora da lixeira viram páginas".into(),
                ));
            }
            // Its text is not read: text and title stay in the vault, and a
            // link to it reads as one to any other note left out.
            if row.guarded && !guarded {
                left_out.push(id.clone());
                continue;
            }
            // The same read the editor makes, which first sets the note
            // right where it may (a suggestion accepted on two devices at
            // once keeps one copy of its words), so the page shows the
            // text the person sees.
            let body = self.read_note(id)?.body;
            let title = title_and_excerpt(&with_titles(&body, |_| None, &missing)).0;
            let title = if title.trim().is_empty() {
                untitled.to_owned()
            } else {
                title
            };
            let file = page_file(&title, &mut taken);
            pages.push((id.as_str(), body, title, file));
        }
        let targets: HashMap<&str, String> = pages
            .iter()
            .map(|(id, _, title, file)| (*id, format!("[{}]({file})", escape_markup(title))))
            .collect();
        let pages = pages
            .iter()
            .map(|(_, body, title, file)| SiteSource {
                file: file.clone(),
                title: title.clone(),
                source: with_titles(body, |id| targets.get(id).cloned(), &missing),
            })
            .collect();
        Ok(SiteSources { pages, left_out })
    }
}

/// The file name of a page titled `title`: the title without accents, in
/// lowercase, with every run of other characters made one `-`, cut to
/// `MAX_PAGE_STEM`; "nota" when nothing is left. A name already `taken`
/// (or kept for the site) gets `-2`, `-3`, ... The name is added to `taken`.
fn page_file(title: &str, taken: &mut HashSet<String>) -> String {
    let mut stem = String::new();
    for c in qn_cite::fold_key(title).chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c);
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    // Only ASCII is left, so any byte is a place to cut.
    stem.truncate(MAX_PAGE_STEM);
    let stem = match stem.trim_end_matches('-') {
        "" => "nota",
        s => s,
    };
    let mut name = stem.to_owned();
    let mut n = 2;
    // A name Windows keeps for a device ("con.html" opens the console
    // there) is passed over like a name already taken: "con-2.html".
    while windows_device(&name) || !taken.insert(name.clone()) {
        name = format!("{stem}-{n}");
        n += 1;
    }
    format!("{name}.html")
}

/// Whether Windows takes the page name `stem` (made of `a`-`z`, `0`-`9`
/// and `-` only) for a device: CON, PRN, AUX, NUL, COM0-9 or LPT0-9.
fn windows_device(stem: &str) -> bool {
    if matches!(stem, "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let rest = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    rest.is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_names_are_plain_and_never_repeat() {
        let mut taken: HashSet<String> = RESERVED_STEMS.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            page_file("Ação Rápida: um teste!", &mut taken),
            "acao-rapida-um-teste.html"
        );
        assert_eq!(
            page_file("Ação rápida, um teste", &mut taken),
            "acao-rapida-um-teste-2.html"
        );
        assert_eq!(page_file("índex", &mut taken), "index-2.html");
        assert_eq!(page_file("Estilo", &mut taken), "estilo-2.html");
        assert_eq!(page_file("…", &mut taken), "nota.html");
        assert_eq!(page_file("文字", &mut taken), "nota-2.html");
        let long = page_file(&"palavra ".repeat(30), &mut taken);
        assert!(long.len() <= MAX_PAGE_STEM + ".html".len());
        assert!(!long.contains("-.html"));
    }

    #[test]
    fn a_name_windows_keeps_for_a_device_is_passed_over() {
        let mut taken = HashSet::new();
        assert_eq!(page_file("CON", &mut taken), "con-2.html");
        assert_eq!(page_file("Nul", &mut taken), "nul-2.html");
        assert_eq!(page_file("COM1", &mut taken), "com1-2.html");
        assert_eq!(page_file("lpt9", &mut taken), "lpt9-2.html");
        // Not a device: a longer name, or COM with two digits.
        assert_eq!(page_file("Console", &mut taken), "console.html");
        assert_eq!(page_file("COM10", &mut taken), "com10.html");
    }
}
