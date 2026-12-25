//! Exporting notes as a small website, on this device (phase 19,
//! deliverable 2; docs/PUBLICACAO-NA-WEB.md, option 1).
//!
//! Three steps, of which two are here:
//!
//! 1. [`Backend::site_pages`]: the vault gives each chosen note's text with
//!    its links rewritten (`qn_core::Workspace::site_sources`), and the
//!    engine renders it, as for the preview;
//! 2. the window cleans each page's HTML (DOMPurify, as in the preview),
//!    writes math as MathML and builds the finished pages, with a content
//!    policy that allows no script (`apps/desktop/src/site/build.ts`);
//! 3. [`save_site`]: the files go to a new folder of their own in
//!    Downloads, which is written to and never read.
//!
//! Analogy: a print shop's counter. The vault hands over the copies it
//! chose, the press prints them, the counter checks that each sheet is one
//! the shop prints (a name it knows, no hidden ink) and puts them in a new
//! box with the customer's name; it never opens a box already on the shelf.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::CmdResult;
use crate::backend::{Backend, first_free, windows_device};
use crate::msg::Msg;

/// Most files one site has: a page and a style sheet for each note, the
/// list of pages, the shared style sheet and the icon.
const MAX_SITE_FILES: usize = 2 * qn_core::MAX_SITE_NOTES + 3;

/// The one picture a site has, for the browser's tab: its name and its
/// whole text. An SVG can hold code, so no other one is taken.
const SITE_ICON: (&str, &str) = ("icone.svg", include_str!("../../src/brand/icon.svg"));
/// Most bytes one site takes, all files together.
const MAX_SITE_BYTES: usize = 256 * 1024 * 1024;
/// Longest file name, with its ending.
const MAX_SITE_NAME: usize = 70;
/// The name of the folder made for each site in Downloads; a second
/// export goes to "site-quark-notes (2)", and so on.
const SITE_FOLDER: &str = "site-quark-notes";

/// One rendered page, for the window to clean and build.
#[derive(Clone, Debug, Serialize)]
pub struct SitePage {
    /// `<name>.html`, made of `a`-`z`, `0`-`9` and `-` only.
    pub file: String,
    pub title: String,
    pub html: String,
    pub css: String,
}

/// The rendered pages of a site, and the chosen notes left out of it
/// because they are sensitive and the person did not ask to put them in
/// (phase 20, 8b2b).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SitePages {
    pub pages: Vec<SitePage>,
    /// The ids of the sensitive notes left out, in the order asked.
    pub left_out: Vec<String>,
}

/// One finished file of the site, as the window built it.
#[derive(Clone, Debug, Deserialize)]
pub struct SiteFile {
    pub name: String,
    pub text: String,
}

impl Backend {
    /// The pages of a site made of the text notes `ids`, rendered by the
    /// engine. `unpublished` is what a link to a note left out reads as,
    /// `untitled` the title of a note with none. A note the engine reads
    /// with an error stops the export, named in the message. A sensitive
    /// note gets a page only when the person asked for it (`guarded`),
    /// which needs the drawer open; else it is listed in `left_out`.
    pub fn site_pages(
        &self,
        ids: &[String],
        unpublished: &str,
        untitled: &str,
        guarded: bool,
    ) -> CmdResult<SitePages> {
        let sources = self.export_asked(guarded, ids, "site", |ws| {
            ws.site_sources(ids, unpublished, untitled, guarded)
        })?;
        let pages = sources
            .pages
            .into_iter()
            .map(|s| {
                let rendered = self.render(s.source, None)?;
                // A page the engine could not read in full (a call it does
                // not know, a text over its size limit) is not published
                // half drawn: the export stops and names the note.
                if let Some(error) = rendered.diagnostics.iter().find(|d| d.severity == "error") {
                    return Err(Msg::new("site_page_error")
                        .with("title", &s.title)
                        .with("detail", &error.message));
                }
                Ok(SitePage {
                    file: s.file,
                    title: s.title,
                    html: rendered.html,
                    css: rendered.css,
                })
            })
            .collect::<CmdResult<_>>()?;
        Ok(SitePages {
            pages,
            left_out: sources.left_out,
        })
    }
}

/// Writes `files` to a new folder in `dir`, and says where it is. Each
/// name must be one the site's builder makes (`a`-`z`, `0`-`9` and `-`,
/// ending in `.html` or `.css`) or the app's own icon, given once, with an `index.html` among
/// them; no file may hold a `<script` tag, which no page of the site has.
/// Nothing is written unless every file passes; a folder left half written
/// by a failed write is taken away again.
pub fn save_site(dir: &Path, files: &[SiteFile]) -> CmdResult<PathBuf> {
    check_site(files)?;
    let folder = new_folder(dir)?;
    let mut written = Vec::with_capacity(files.len());
    for f in files {
        let path = folder.join(&f.name);
        match write_new(&path, f.text.as_bytes()) {
            Ok(()) => written.push(path),
            Err(e) => {
                // Only what this call wrote goes, file by file: the folder
                // was made by it, empty, a moment ago.
                for p in &written {
                    let _ = std::fs::remove_file(p);
                }
                let _ = std::fs::remove_dir(&folder);
                return Err(Msg::new("export_save_failed").with("detail", e));
            }
        }
    }
    Ok(folder)
}

/// Why `files` cannot be a site, if they cannot.
fn check_site(files: &[SiteFile]) -> CmdResult<()> {
    let bad = |why: &str| Err(Msg::new("invalid_input").with("detail", why));
    if files.is_empty() || files.len() > MAX_SITE_FILES {
        return bad("número de arquivos do site");
    }
    let mut names = std::collections::HashSet::new();
    let mut total = 0usize;
    for f in files {
        let icon = (f.name.as_str(), f.text.as_str()) == SITE_ICON;
        if !(icon || site_name(&f.name)) || !names.insert(f.name.as_str()) {
            return bad("nome de arquivo do site");
        }
        total = total.saturating_add(f.text.len());
        if total > MAX_SITE_BYTES {
            return bad("site grande demais");
        }
        if has_script(&f.text) {
            return bad("o site não leva scripts");
        }
    }
    if !names.contains("index.html") {
        return bad("o site precisa de uma página inicial");
    }
    Ok(())
}

/// Whether `name` is one the site's builder makes: a stem of `a`-`z`,
/// `0`-`9` and `-` that starts with a letter or digit and is not a name
/// Windows keeps for a device, and the ending `.html` or `.css`.
fn site_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    name.len() <= MAX_SITE_NAME
        && matches!(ext, "html" | "css")
        && stem
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !windows_device(stem)
}

/// Whether `text` holds a `<script` tag, in any case.
fn has_script(text: &str) -> bool {
    const TAG: &[u8] = b"<script";
    text.as_bytes()
        .windows(TAG.len())
        .any(|w| w.eq_ignore_ascii_case(TAG))
}

/// A new, empty folder in `dir` for one site, readable by this user only:
/// `SITE_FOLDER`, or the first of "… (2)", "… (3)", ... not taken there.
fn new_folder(dir: &Path) -> CmdResult<PathBuf> {
    new_folder_named(dir, SITE_FOLDER)
}

/// A new, empty folder in `dir`, readable by this user only: `stem`, or
/// the first of "… (2)", "… (3)", ... not taken there.
pub(crate) fn new_folder_named(dir: &Path, stem: &str) -> CmdResult<PathBuf> {
    folder_named(dir, stem, false)
}

/// [`new_folder_named`], or with `reuse` the folder `stem` already in
/// `dir` (a real folder, never a link to one elsewhere): like two boxes
/// with one label going on one shelf. A file of that name, or with no
/// `reuse` anything of it, is passed over for "… (2)" and so on. Readable
/// by this user only on systems with such modes.
pub(crate) fn folder_named(dir: &Path, stem: &str, reuse: bool) -> CmdResult<PathBuf> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let (path, ()) = first_free(
        dir,
        stem,
        "",
        |path| match builder.create(path) {
            Err(e)
                if reuse
                    && e.kind() == std::io::ErrorKind::AlreadyExists
                    && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) =>
            {
                Ok(())
            }
            made => made,
        },
        "too many folders with this name",
    )?;
    Ok(path)
}

/// Writes `bytes` to `path`, which must not exist yet, readable by this
/// user only (the copy leaves the vault in clear), and flushed to disk.
/// A file that could not be written in full is removed again.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut f = options.open(path)?;
    let done = f.write_all(bytes).and_then(|()| f.sync_all());
    if done.is_err() {
        // This call made the file a moment ago, so a half-written copy
        // goes with it, and the folder can be taken away empty.
        drop(f);
        let _ = std::fs::remove_file(path);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &str) -> SiteFile {
        SiteFile {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn names_are_only_the_builders_own() {
        for ok in [
            "index.html",
            "estilo.css",
            "acao-rapida-2.html",
            "9-notas.css",
        ] {
            assert!(site_name(ok), "{ok}");
        }
        for bad in [
            "",
            "index",
            ".html",
            "-a.html",
            "A.html",
            "a.htm",
            "a.js",
            "a.svg",
            "../a.html",
            "sub/a.html",
            "a b.html",
            "con.html",
            "com1.css",
            "a.html.exe",
            "ação.html",
            &format!("{}.html", "a".repeat(MAX_SITE_NAME)),
        ] {
            assert!(!site_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_site_needs_its_index_and_no_scripts() {
        assert!(check_site(&[]).is_err());
        assert!(check_site(&[file("a.html", "x")]).is_err());
        assert!(check_site(&[file("index.html", "x"), file("index.html", "y")]).is_err());
        assert!(check_site(&[file("index.html", "<p>ok</p>")]).is_ok());
        for script in ["<script>x</script>", "<SCRIPT src=a>", "a<ScRiPt"] {
            assert!(
                check_site(&[file("index.html", script)]).is_err(),
                "{script}"
            );
        }
        assert!(check_site(&[file("index.html", "<p>scripts são proibidos</p>")]).is_ok());
    }

    #[test]
    fn the_only_picture_a_site_takes_is_the_apps_icon() {
        let site = |name, text| check_site(&[file("index.html", "x"), file(name, text)]);
        assert!(site("icone.svg", SITE_ICON.1).is_ok());
        assert!(site("icone.svg", "<svg onload=\"x()\"/>").is_err());
        assert!(site("outro.svg", SITE_ICON.1).is_err());
    }

    #[test]
    fn each_site_gets_a_new_folder_and_nothing_is_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let files = [
            file("index.html", "<p>início</p>"),
            file("estilo.css", "p{}"),
        ];
        let first = save_site(tmp.path(), &files).unwrap();
        assert_eq!(first, tmp.path().join(SITE_FOLDER));
        let second = save_site(tmp.path(), &files).unwrap();
        assert_eq!(second, tmp.path().join(format!("{SITE_FOLDER} (2)")));
        assert_eq!(
            std::fs::read_to_string(first.join("index.html")).unwrap(),
            "<p>início</p>"
        );
        // A refused site writes nothing at all.
        let before = std::fs::read_dir(tmp.path()).unwrap().count();
        assert!(save_site(tmp.path(), &[file("index.html", "<script>")]).is_err());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), before);
    }

    #[cfg(unix)]
    #[test]
    fn the_site_is_readable_by_this_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let folder = save_site(tmp.path(), &[file("index.html", "x")]).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&folder.join("index.html")), 0o600);
    }
}
