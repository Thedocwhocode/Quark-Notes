//! The Scientific tab's references: importing a library exported from
//! Zotero, Mendeley or EndNote, and exporting it back.
//!
//! Each reference is a text note, so it is encrypted, searched and synced
//! like any other. Its record, in CSL-JSON, sits in the note's element map
//! under [`CSL_ELEMENT`], apart from the text: the person can write in the
//! note freely, and the record stays what export reads. A version that
//! does not know the record shows the note as plain text.

use qn_cite::{BrokenEntry, CiteError, Format, Reference};
use qn_store::NoteKind;
use serde::Serialize;

use crate::{CoreError, LeftNote, NoteSummary, Result, Workspace};

/// Where a note keeps its reference record.
pub const CSL_ELEMENT: &str = "csl";
/// A key of the record: the title was the PDF's file name, for want of one
/// inside the file, so a title found later takes its place. Left out of
/// what an export writes.
pub const TITLE_FROM_FILE: &str = "quark-title-from-file";
/// A key of the record: the kind of study, as a code the app knows
/// ("intervention", "observational", "diagnostic", "qualitative",
/// "scoping-review", "systematic-review", "other").
pub const STUDY_KEY: &str = "quark-study-type";
/// The largest file an import reads.
pub const MAX_IMPORT_BYTES: usize = 20 * 1024 * 1024;
/// The most references one import adds, so a huge file cannot freeze the
/// app making notes.
pub const MAX_IMPORT_REFS: usize = 2000;

/// Why a reference file was refused, before any note was made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("the file is larger than {} MB", MAX_IMPORT_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("not BibTeX, RIS or CSL-JSON")]
    UnknownFormat,
    #[error("the file has {0} references; one import takes up to {MAX_IMPORT_REFS}")]
    TooMany(usize),
    /// The format was recognized but the file is broken; the reason says
    /// where.
    #[error("{0}")]
    Unreadable(CiteError),
    #[error("unknown export format {0:?}")]
    UnknownExportFormat(String),
}

/// The references written out by [`Workspace::export_references`]: the
/// text, how many guarded notes' records were left out, and the guarded
/// notes whose record went in (each gets a line in the access diary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencesExport {
    pub text: String,
    pub left_out: usize,
    pub guarded_in: Vec<String>,
}

/// One article of the library view.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryEntry {
    pub note: NoteSummary,
    pub reference: Reference,
    /// How many PDFs the note has.
    pub pdfs: usize,
}

/// What an import did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    /// "bibtex", "ris" or "csl-json".
    pub format: &'static str,
    /// The notes made, one per new reference, in the file's order.
    pub added: Vec<NoteSummary>,
    /// References left out because the vault, or the file itself, already
    /// had them (same DOI, or same title, year and first author).
    pub duplicates: usize,
    /// BibTeX entries left out because they could not be read.
    pub broken: Vec<BrokenEntry>,
}

impl Workspace {
    /// Reads a BibTeX, RIS or CSL-JSON file (the format is told from the
    /// text) and makes one note per reference in `folder_id`. References
    /// the vault already has are skipped, and every new one gets a
    /// citation key no other reference in the vault has.
    pub fn import_references(
        &mut self,
        folder_id: Option<&str>,
        text: &str,
    ) -> Result<ImportReport> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let (format, parsed, broken) = read_library_file(text)?;
        let existing: Vec<Reference> = self.references(None)?.into_iter().map(|(_, r)| r).collect();
        let (added, duplicates) = self.add_new_references(folder_id, &existing, parsed)?;
        Ok(ImportReport {
            format: format.name(),
            added,
            duplicates,
            broken,
        })
    }

    /// Makes a note in `folder_id` for each of `fresh` the vault does not
    /// have yet: works whose fingerprint one of `existing` (the vault's
    /// references) already has, and repeats among `fresh`, are left out,
    /// and each new one gets a citation key no other reference has. The
    /// notes come all or none. Gives back the new notes and how many were
    /// left out as already known.
    pub(crate) fn add_new_references(
        &mut self,
        folder_id: Option<&str>,
        existing: &[Reference],
        fresh: Vec<Reference>,
    ) -> Result<(Vec<NoteSummary>, usize)> {
        let known: std::collections::HashSet<String> =
            existing.iter().filter_map(Reference::fingerprint).collect();
        let total = fresh.len();
        let (fresh, _) = qn_cite::dedupe(fresh);
        let fresh: Vec<Reference> = fresh
            .into_iter()
            .filter(|r| r.fingerprint().is_none_or(|f| !known.contains(&f)))
            .collect();
        let duplicates = total - fresh.len();
        let fresh = self.with_fresh_keys(existing, fresh)?;
        let added = all_or_none(
            self,
            &fresh,
            |ws, r| ws.make_reference_note(folder_id, r),
            |ws, note| {
                ws.trash_note(&note.id)
                    .map(|_| ())
                    .map_err(|_| LeftNote::from(note))
            },
        )?;
        Ok((added, duplicates))
    }

    /// Gives each new reference a citation key no reference in the vault
    /// (`existing`, or one in the trash) has, keeping a CSL "citation-key"
    /// the file already gave when it is free and BibTeX can read it.
    pub(crate) fn with_fresh_keys(
        &mut self,
        existing: &[Reference],
        mut fresh: Vec<Reference>,
    ) -> Result<Vec<Reference>> {
        // A CSL "citation-key" is the reference's key: BibTeX export writes
        // it, so it is the one kept unique across the vault. A key BibTeX
        // cannot read ("a 1") is dropped here and made anew below, so the
        // export does not have to make one that could clash.
        for r in &mut fresh {
            r.id = r.usable_key().unwrap_or_default().to_owned();
        }
        // The vault's keys go first, so a new key never takes one of them;
        // the trash's too, so restoring a note cannot bring back a key a
        // new reference has since been given.
        let mut all: Vec<Reference> = existing
            .iter()
            .flat_map(reserved_keys)
            .chain(self.trashed_reference_keys()?)
            .map(|id| Reference {
                id,
                ..Default::default()
            })
            .collect();
        let taken = all.len();
        all.append(&mut fresh);
        qn_cite::assign_keys(&mut all);
        let mut fresh = all.split_off(taken);
        for r in &mut fresh {
            if r.extra.contains_key("citation-key") {
                r.extra.insert(
                    "citation-key".into(),
                    serde_json::Value::String(r.id.clone()),
                );
            }
        }
        Ok(fresh)
    }

    /// Makes one reference note in `folder_id`, with a citation key of its
    /// own (a PDF added on its own, with the details read from it).
    pub(crate) fn add_reference(
        &mut self,
        folder_id: Option<&str>,
        r: Reference,
    ) -> Result<NoteSummary> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let existing: Vec<Reference> = self.references(None)?.into_iter().map(|(_, r)| r).collect();
        let mut fresh = self.with_fresh_keys(&existing, vec![r])?;
        let r = fresh.remove(0);
        self.make_reference_note(folder_id, &r)
    }

    /// Writes the references in `folder` (or in the whole vault, for
    /// `None`) in the format asked for, in the order the notes were made.
    /// A guarded note's record goes in only with `guarded`, the person's
    /// yes (phase 20, 8b2b); how many were left out comes back with the
    /// text, and so do the guarded notes put in, for the access diary
    /// (phase 20, 8c).
    pub fn export_references(
        &mut self,
        folder: Option<&str>,
        format: &str,
        guarded: bool,
    ) -> Result<ReferencesExport> {
        let format =
            Format::parse(format).ok_or_else(|| ImportError::UnknownExportFormat(format.into()))?;
        if let Some(f) = folder.filter(|f| !f.is_empty()) {
            self.require_folder(f)?;
        }
        let mut found = self.references(folder)?;
        let before = found.len();
        let marked = self.store.guarded_note_ids()?;
        let mut guarded_in = Vec::new();
        if guarded {
            guarded_in.extend(
                found
                    .iter()
                    .filter(|(note, _)| marked.contains(note))
                    .map(|(note, _)| note.clone()),
            );
        } else {
            found.retain(|(note, _)| !marked.contains(note));
        }
        let left_out = before - found.len();
        let refs: Vec<Reference> = found
            .into_iter()
            .map(|(_, mut r)| {
                // The app's own bookkeeping, not part of the work.
                for key in [TITLE_FROM_FILE, crate::ZOTERO_KEY, crate::ZOTERO_SOURCE] {
                    r.extra.remove(key);
                }
                r
            })
            .collect();
        Ok(ReferencesExport {
            text: qn_cite::write(&refs, format),
            left_out,
            guarded_in,
        })
    }

    /// The notes that hold a reference record, with the record, in
    /// `folder` (`Some("")` for the notes outside any folder) or in the
    /// whole vault, oldest first. Notes in the trash are left out.
    pub fn references(&mut self, folder: Option<&str>) -> Result<Vec<(String, Reference)>> {
        // In the order they were made (the file's order, for an import),
        // not the list's newest-first order.
        let mut rows: Vec<_> = self
            .store
            .notes(folder)?
            .into_iter()
            .filter(|n| n.kind == NoteKind::Doc)
            .collect();
        rows.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        let ids: Vec<String> = rows.into_iter().map(|n| n.id).collect();
        let mut out = Vec::new();
        for id in ids {
            if let Some(r) = self.reference(&id)? {
                out.push((id, r));
            }
        }
        Ok(out)
    }

    /// The articles of the library view: the notes with a reference record
    /// in `folder` and in every folder inside it (`Some("")` for the notes
    /// outside any folder, `None` for the whole vault), with how many PDFs
    /// each one has. Notes in the trash are left out; the order is the
    /// list's, the window sorts by its own columns.
    pub fn library(&mut self, folder: Option<&str>) -> Result<Vec<LibraryEntry>> {
        let rows = self.doc_notes_under(folder)?;
        let mut out = Vec::new();
        for row in rows {
            let Some(reference) = self.reference(&row.id)? else {
                continue;
            };
            let pdfs = self
                .store
                .attachments(&row.id)?
                .iter()
                .filter(|a| a.mime == "application/pdf")
                .count();
            out.push(LibraryEntry {
                note: row.into(),
                reference,
                pdfs,
            });
        }
        Ok(out)
    }

    /// The text notes in `folder` and in every folder inside it (`Some("")`
    /// for the notes outside any folder, `None` for the whole vault), the
    /// trash left out, in the list's order.
    pub(crate) fn doc_notes_under(
        &mut self,
        folder: Option<&str>,
    ) -> Result<Vec<qn_store::NoteRow>> {
        let rows = match folder.filter(|f| !f.is_empty()) {
            None => self.store.notes(folder)?,
            Some(top) => {
                self.require_folder(top)?;
                let inside = self.folder_and_inside(top)?;
                let mut rows = Vec::new();
                for f in &inside {
                    rows.extend(self.store.notes(Some(f))?);
                }
                rows
            }
        };
        Ok(rows
            .into_iter()
            .filter(|n| n.kind == NoteKind::Doc)
            .collect())
    }

    /// `top` and the ids of every folder inside it, at any depth, `top`
    /// first. A folder seen twice (a cycle a bad sync could leave) is
    /// taken once.
    pub(crate) fn folder_and_inside(&self, top: &str) -> Result<Vec<String>> {
        let folders = self.store.folders()?;
        let mut out = vec![top.to_owned()];
        let mut seen: std::collections::HashSet<String> = out.iter().cloned().collect();
        let mut i = 0;
        while i < out.len() {
            let parent = out[i].clone();
            for f in &folders {
                if f.parent_id.as_deref() == Some(parent.as_str()) && seen.insert(f.id.clone()) {
                    out.push(f.id.clone());
                }
            }
            i += 1;
        }
        Ok(out)
    }

    /// The note's reference record, if it has one. A record that no longer
    /// reads as CSL-JSON is treated as none, so one damaged note does not
    /// stop an export.
    pub fn reference(&mut self, id: &str) -> Result<Option<Reference>> {
        let json = self.peek_doc(id, |d| {
            d.canvas_elements()
                .into_iter()
                .find_map(|(k, v)| (k == CSL_ELEMENT).then_some(v))
        })?;
        Ok(json
            .and_then(|j| qn_cite::from_csl_json(&j).ok())
            .and_then(|mut v| (v.len() == 1).then(|| v.remove(0))))
    }

    /// Fills the fields of the note's record that are still empty with
    /// what `found` has: title (also one that was only the PDF's file
    /// name), authors, journal, year and DOI, the kind of study, and the
    /// details a registry knows (volume, issue, pages, publisher). A field
    /// the record already has is never changed, whoever filled it. Hands
    /// back the fields set, by code ("title", "authors", "journal",
    /// "year", "doi", "study", "volume", "issue", "pages", "publisher"),
    /// in that order.
    ///
    /// The note's text was written from the record when the note was made;
    /// while it is still exactly that text, it is written again from the
    /// filled record. Once the person has changed it, it is theirs and
    /// stays as it is.
    pub fn fill_reference(
        &mut self,
        id: &str,
        found: &Reference,
        study: Option<&str>,
    ) -> Result<Vec<&'static str>> {
        self.ensure_writable(id)?;
        let old = self
            .reference(id)?
            .ok_or_else(|| CoreError::NotFound(format!("reference record of note {id}")))?;
        let mut r = old.clone();
        let mut set = Vec::new();
        let from_file = r.extra.get(TITLE_FROM_FILE) == Some(&serde_json::Value::Bool(true));
        if !found.title.trim().is_empty() && (r.title.trim().is_empty() || from_file) {
            found.title.trim().clone_into(&mut r.title);
            r.extra.remove(TITLE_FROM_FILE);
            set.push("title");
        }
        if r.authors.is_empty() && !found.authors.is_empty() {
            r.authors.clone_from(&found.authors);
            set.push("authors");
        }
        if r.container.trim().is_empty() && !found.container.trim().is_empty() {
            found.container.trim().clone_into(&mut r.container);
            set.push("journal");
        }
        if r.issued.is_none()
            && let Some(d) = found.issued
        {
            r.issued = Some(d);
            set.push("year");
        }
        if qn_cite::normalize_doi(&r.doi).is_none()
            && let Some(d) = qn_cite::normalize_doi(&found.doi)
        {
            r.doi = d;
            set.push("doi");
        }
        if let Some(code) = study.map(str::trim).filter(|c| !c.is_empty())
            // A null or empty value (kept from an imported file) is no
            // kind of study.
            && !r
                .extra
                .get(STUDY_KEY)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        {
            r.extra
                .insert(STUDY_KEY.into(), serde_json::Value::String(code.to_owned()));
            set.push("study");
        }
        for (code, mine, theirs) in [
            ("volume", &mut r.volume, &found.volume),
            ("issue", &mut r.issue, &found.issue),
            ("pages", &mut r.pages, &found.pages),
            ("publisher", &mut r.publisher, &found.publisher),
        ] {
            if mine.trim().is_empty() && !theirs.trim().is_empty() {
                theirs.trim().clone_into(mine);
                set.push(code);
            }
        }
        if set.is_empty() {
            return Ok(set);
        }
        let untouched = self.read_note(id)?.body == reference_text(&old);
        // The record and its text in one stored change: a failure partway
        // never leaves a new record under the old text.
        let text = untouched.then(|| reference_text(&r));
        self.canvas_put_with_text(id, CSL_ELEMENT, &qn_cite::to_csl_item(&r), text.as_deref())?;
        Ok(set)
    }

    /// The citation keys of the references in the trash.
    fn trashed_reference_keys(&mut self) -> Result<Vec<String>> {
        Ok(self
            .trashed_references()?
            .iter()
            .flat_map(reserved_keys)
            .collect())
    }

    /// The references among the notes in the trash.
    pub(crate) fn trashed_references(&mut self) -> Result<Vec<Reference>> {
        let ids: Vec<String> = self
            .store
            .trashed()?
            .into_iter()
            .filter(|n| n.kind == NoteKind::Doc)
            .map(|n| n.id)
            .collect();
        let mut refs = Vec::new();
        for id in ids {
            refs.extend(self.reference(&id)?);
        }
        Ok(refs)
    }

    /// A new note for one reference: its CSL record in the element map and
    /// its text from [`reference_text`]; the note goes to the trash if filling fails.
    pub(crate) fn make_reference_note(
        &mut self,
        folder_id: Option<&str>,
        r: &Reference,
    ) -> Result<NoteSummary> {
        let note = self.create_note(folder_id, NoteKind::Doc)?;
        fill_or_trash(
            self,
            &note,
            |ws, id| {
                ws.doc(id)
                    .and_then(|d| d.canvas_put(CSL_ELEMENT, &qn_cite::to_csl_item(r)))
                    .and_then(|update| ws.store_change(id, update))
                    .and_then(|_| ws.set_note_text(id, &reference_text(r)))
            },
            |ws, id| ws.trash_note(id).map(|_| ()),
        )
    }
}

/// The references in a BibTeX, RIS or CSL-JSON file (the format is told
/// from the text), refused before anything is made when the file is too
/// large, of no known format, broken, or holds more than one import takes.
pub(crate) fn read_reference_file(text: &str) -> Result<(Format, Vec<Reference>)> {
    let format = reference_format(text)?;
    let parsed = qn_cite::read(text).map_err(ImportError::Unreadable)?;
    Ok((format, few_enough(parsed)?))
}

/// [`read_reference_file`] for the library, where one broken BibTeX entry
/// does not keep the others out: it comes back named instead. A review's
/// import stays with the whole file or nothing, since the number of
/// records found goes into its PRISMA diagram.
fn read_library_file(text: &str) -> Result<(Format, Vec<Reference>, Vec<BrokenEntry>)> {
    if reference_format(text)? != Format::Bibtex {
        let (format, parsed) = read_reference_file(text)?;
        return Ok((format, parsed, Vec::new()));
    }
    let (parsed, broken) = qn_cite::from_bibtex_sparing(text).map_err(ImportError::Unreadable)?;
    Ok((Format::Bibtex, few_enough(parsed)?, broken))
}

/// The format of a reference file, once its size is checked.
fn reference_format(text: &str) -> Result<Format> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge.into());
    }
    Ok(qn_cite::detect(text).ok_or(ImportError::UnknownFormat)?)
}

/// The references read, unless they are more than one import takes.
fn few_enough(parsed: Vec<Reference>) -> Result<Vec<Reference>> {
    if parsed.len() > MAX_IMPORT_REFS {
        return Err(ImportError::TooMany(parsed.len()).into());
    }
    Ok(parsed)
}

/// Fills a note just made; when that fails, the note goes to the trash,
/// since a half-made note (a reference without its record, an outline
/// without its text) would look finished and export as nothing. When even that fails, the error names the note as it is in
/// the folder now: with its own title, which may still be empty, as the
/// text was never written.
pub(crate) fn fill_or_trash(
    ws: &mut Workspace,
    note: &NoteSummary,
    fill: impl FnOnce(&mut Workspace, &str) -> Result<NoteSummary>,
    trash: impl FnOnce(&mut Workspace, &str) -> Result<()>,
) -> Result<NoteSummary> {
    match fill(ws, &note.id) {
        Ok(n) => Ok(n),
        Err(e) => match trash(ws, &note.id) {
            Ok(()) => Err(e),
            Err(_) => Err(left_notes(e, vec![LeftNote::from(note)])),
        },
    }
}

/// The keys a reference holds: its id and, when it differs, its CSL
/// citation key, both of which a new key must not take.
fn reserved_keys(r: &Reference) -> Vec<String> {
    let mut keys = vec![r.id.clone()];
    if let Some(k) = r.citation_key().filter(|k| *k != r.id) {
        keys.push(k.to_string());
    }
    keys
}

/// Makes one note per item; when one fails, the notes already made go to
/// the trash and the error is returned, so an import adds all its notes
/// or none (and the person never has notes the window was not told of).
/// An undo that fails gives back the note's id, and the error then names
/// every note still in the folder.
fn all_or_none<T, N>(
    ws: &mut Workspace,
    items: &[T],
    mut make: impl FnMut(&mut Workspace, &T) -> Result<N>,
    mut undo: impl FnMut(&mut Workspace, &N) -> std::result::Result<(), LeftNote>,
) -> Result<Vec<N>> {
    let mut made = Vec::with_capacity(items.len());
    for item in items {
        match make(ws, item) {
            Ok(n) => made.push(n),
            Err(e) => {
                let left: Vec<LeftNote> = made
                    .iter()
                    .rev()
                    .filter_map(|n| undo(ws, n).err())
                    .collect();
                return Err(left_notes(e, left));
            }
        }
    }
    Ok(made)
}

/// `e`, with the notes in `left` named as still in the folder.
pub(crate) fn left_notes(e: CoreError, mut left: Vec<LeftNote>) -> CoreError {
    if left.is_empty() {
        return e;
    }
    match e {
        CoreError::ImportLeftNotes {
            cause,
            left: mut earlier,
        } => {
            earlier.append(&mut left);
            CoreError::ImportLeftNotes {
                cause,
                left: earlier,
            }
        }
        other => CoreError::ImportLeftNotes {
            cause: Box::new(other),
            left,
        },
    }
}

/// The note's text: the title as a heading, then authors, where and when
/// it was published, the DOI and the abstract. Plain text the person can
/// edit; the record is kept apart.
pub(crate) fn reference_text(r: &Reference) -> String {
    let mut out = String::new();
    let title = if r.title.trim().is_empty() {
        r.id.as_str()
    } else {
        r.title.as_str()
    };
    out.push_str("# ");
    out.push_str(&escape(&one_line(title)));
    out.push('\n');
    let authors: Vec<String> = r.authors.iter().map(|n| one_line(&n.display())).collect();
    let mut line = Vec::new();
    if !authors.is_empty() {
        line.push(escape_line(&authors.join("; ")));
    }
    let mut source = String::new();
    if !r.container.is_empty() {
        source.push('*');
        source.push_str(&escape(&one_line(&r.container)));
        source.push('*');
    }
    if let Some(d) = r.issued {
        if !source.is_empty() {
            source.push_str(", ");
        }
        source.push_str(&d.year.to_string());
    }
    if !source.is_empty() {
        line.push(source);
    }
    if !line.is_empty() {
        out.push('\n');
        out.push_str(&line.join(" · "));
        out.push('\n');
    }
    if !r.doi.is_empty() {
        out.push_str("\nDOI: ");
        out.push_str(&escape(&one_line(&r.doi)));
        out.push('\n');
    }
    for para in r
        .abstract_
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        out.push('\n');
        out.push_str(&escape_line(&one_line(para)));
        out.push('\n');
    }
    out
}

/// A field on one line: a line break inside a title or a name (CSL-JSON
/// keeps them) would otherwise start a heading, a list or a block function
/// in the note.
pub(crate) fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text from a reference file, made safe to put on one line of a note:
/// characters that would start formatting, a link, math or a Quarkdown
/// function are escaped, so a title like "Converting .pdf files with .NET"
/// or "$5 tests" reads as written. A "." is escaped where the engine would
/// read it as a call (after a space, an opening bracket or a quote); the
/// marks that only matter at the start of a line, only there, including
/// the "." or ")" after a leading number ("1. Background" is not a list).
fn escape(s: &str) -> String {
    escape_at(s, false)
}

/// `escape` for text that starts a line of the note, where a leading
/// number followed by "." or ")" would start a numbered list.
pub(crate) fn escape_line(s: &str) -> String {
    escape_at(s, true)
}

/// The body of [`escape`] and [`escape_line`]; `starts_line` says whether
/// the text opens a line of the note.
fn escape_at(s: &str, starts_line: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    let mut leading_digits = starts_line;
    for c in s.chars() {
        let at_start = prev.is_none();
        let after_number = leading_digits && prev.is_some();
        leading_digits = leading_digits && c.is_ascii_digit();
        let boundary = prev
            .is_none_or(|p| p.is_whitespace() || matches!(p, '(' | '[' | '"' | '\'' | '{' | '“'));
        let special = matches!(
            c,
            '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '$' | '|' | '~'
        ) || (boundary && c == '.')
            || (at_start && matches!(c, '#' | '-' | '+' | '='))
            || (after_number && matches!(c, '.' | ')'));
        if special {
            out.push('\\');
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::KdfParams;

    /// A new vault in a temporary folder, with the fast test key settings.
    pub(crate) fn ws() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, _) = Workspace::create(
            dir.path(),
            "senha-de-teste-longa",
            KdfParams::insecure_fast(),
        )
        .unwrap();
        (dir, ws)
    }

    const BIB: &str = "@article{silva2021,\n  author = {Silva, Ana and Costa, Bruno},\n  \
        title = {Sono e exerc{\\'\\i}cio},\n  journal = {Revista},\n  year = {2021},\n  \
        doi = {10.5555/abc},\n  abstract = {Primeiro parágrafo.\n\nSegundo.}\n}\n\
        @book{lima2019, author = {Lima, Pedro}, title = {Manual}, year = {2019}}\n";

    #[test]
    fn an_import_makes_one_note_per_reference_with_its_record() {
        let (_d, mut ws) = ws();
        let folder = ws.create_folder("Artigos", None).unwrap();
        let report = ws.import_references(Some(&folder.id), BIB).unwrap();
        assert_eq!(report.format, "bibtex");
        assert_eq!(report.duplicates, 0);
        let titles: Vec<_> = report.added.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["Sono e exercício", "Manual"]);
        let note = ws.read_note(&report.added[0].id).unwrap();
        assert_eq!(
            note.body,
            "# Sono e exercício\n\nAna Silva; Bruno Costa · *Revista*, 2021\n\n\
             DOI: 10.5555/abc\n\nPrimeiro parágrafo.\n\nSegundo.\n"
        );
        let refs = ws.references(Some(&folder.id)).unwrap();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].1.id, "silva2021");
        assert_eq!(refs[0].1.doi, "10.5555/abc");
        // Editing the text leaves the record alone.
        ws.set_note_text(&report.added[0].id, "# Outro título")
            .unwrap();
        assert_eq!(
            ws.reference(&report.added[0].id).unwrap().unwrap().title,
            "Sono e exercício"
        );
    }

    #[test]
    fn importing_again_skips_what_the_vault_has_and_keeps_keys_unique() {
        let (_d, mut ws) = ws();
        ws.import_references(None, BIB).unwrap();
        let again = "TY  - JOUR\nTI  - Sono e exercício\nAU  - Silva, Ana\nPY  - 2021\nDO  - 10.5555/ABC\nER  - \n\
                     TY  - JOUR\nTI  - Outro estudo\nAU  - Silva, Ana\nPY  - 2021\nID  - silva2021\nER  - \n";
        let report = ws.import_references(None, again).unwrap();
        assert_eq!(report.format, "ris");
        assert_eq!(report.duplicates, 1, "same DOI, written another way");
        assert_eq!(report.added.len(), 1);
        let keys: Vec<String> = ws
            .references(None)
            .unwrap()
            .into_iter()
            .map(|(_, r)| r.id)
            .collect();
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len(), "{keys:?}");
        assert!(keys.contains(&"silva2021".to_string()));
    }

    #[test]
    fn export_writes_the_folder_in_each_format_and_skips_plain_notes() {
        let (_d, mut ws) = ws();
        let folder = ws.create_folder("Artigos", None).unwrap();
        ws.import_references(Some(&folder.id), BIB).unwrap();
        let plain = ws.create_note(Some(&folder.id), NoteKind::Doc).unwrap();
        ws.set_note_text(&plain.id, "# Minhas ideias").unwrap();
        ws.import_references(None, "@misc{fora, title={Fora da pasta}}")
            .unwrap();
        for format in ["bibtex", "ris", "csl-json"] {
            let out = ws
                .export_references(Some(&folder.id), format, false)
                .unwrap()
                .text;
            let back = qn_cite::read(&out).unwrap();
            let titles: Vec<_> = back.iter().map(|r| r.title.as_str()).collect();
            assert_eq!(titles.len(), 2, "{format}: {out}");
            assert!(titles.contains(&"Sono e exercício"), "{format}: {out}");
            assert!(!titles.contains(&"Fora da pasta"));
        }
        assert_eq!(
            ws.export_references(None, "ris", false)
                .unwrap()
                .text
                .matches("TY  -")
                .count(),
            3
        );
        assert!(ws.export_references(None, "docx", false).is_err());
    }

    #[test]
    fn a_broken_bibtex_entry_is_named_and_the_others_come_in() {
        let (_d, mut ws) = ws();
        let text = "@article{boa, title={Boa}}\n@article{ruim, title={aberto,\n}\n\
                    @article{outra, title={Outra}}\n";
        let report = ws.import_references(None, text).unwrap();
        let titles: Vec<&str> = report.added.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["Boa", "Outra"]);
        assert_eq!(report.broken.len(), 1);
        assert_eq!((report.broken[0].line, &*report.broken[0].key), (2, "ruim"));
        // A review counts what its file held, so it takes all or nothing.
        assert!(read_reference_file(text).is_err());
    }

    #[test]
    fn bad_files_are_refused_before_anything_is_made() {
        let (_d, mut ws) = ws();
        assert!(matches!(
            ws.import_references(None, "só texto"),
            Err(crate::CoreError::Import(ImportError::UnknownFormat))
        ));
        assert!(
            ws.import_references(None, "@article{a, title={sem fim}")
                .is_err()
        );
        assert!(
            ws.import_references(Some("pasta-que-nao-existe"), BIB)
                .is_err()
        );
        let big = format!(
            "[{}]",
            vec!["{\"title\":\"x\"}"; MAX_IMPORT_REFS + 1].join(",")
        );
        assert!(matches!(
            ws.import_references(None, &big),
            Err(crate::CoreError::Import(ImportError::TooMany(n))) if n == MAX_IMPORT_REFS + 1
        ));
        assert!(ws.notes(None).unwrap().is_empty());
    }

    #[test]
    fn text_from_a_file_cannot_start_formatting_or_a_function() {
        let r = Reference {
            title: ".pdf para *todos* [e] $5".into(),
            container: "#Revista_A".into(),
            ..Default::default()
        };
        let text = reference_text(&r);
        assert!(
            text.starts_with("# \\.pdf para \\*todos\\* \\[e\\] \\$5\n"),
            "{text}"
        );
        assert!(text.contains("*\\#Revista\\_A*"), "{text}");
        // The list shows the title as written, without the escapes.
        let (_d, mut ws) = ws();
        let report = ws
            .import_references(None, "@misc{a, title = {.pdf para todos: p < 0,05}}")
            .unwrap();
        assert_eq!(report.added[0].title, ".pdf para todos: p < 0,05");
    }

    #[test]
    fn a_line_break_in_a_field_cannot_start_a_block() {
        let (_d, mut ws) = ws();
        let csl = r#"[{"title":"Título real\n\n.box {Injetado}\n    corpo",
            "author":[{"family":"Doe\n.box {X}","given":"Ana\n# Falso"}],
            "container-title":"Revista\n- item",
            "abstract":"1. Introdução\n\nGuardado em .csv e ~~riscado~~."}]"#;
        let report = ws.import_references(None, csl).unwrap();
        let body = ws.read_note(&report.added[0].id).unwrap().body;
        assert_eq!(
            body,
            "# Título real \\.box {Injetado} corpo\n\n\
             Ana # Falso Doe \\.box {X} · *Revista - item*\n\n\
             1\\. Introdução\n\nGuardado em \\.csv e \\~\\~riscado\\~\\~.\n"
        );
    }

    #[test]
    fn a_dot_in_the_middle_of_a_title_is_not_a_call() {
        let r = Reference {
            title: "Converting .pdf files with .NET (.v2) e 3.5".into(),
            doi: "10.5555/a.b".into(),
            ..Default::default()
        };
        let text = reference_text(&r);
        assert!(
            text.starts_with("# Converting \\.pdf files with \\.NET (\\.v2) e 3.5\n"),
            "{text}"
        );
        assert!(text.contains("DOI: 10.5555/a.b\n"), "{text}");
    }

    #[test]
    fn a_new_key_does_not_take_the_key_of_a_reference_in_the_trash() {
        let (_d, mut ws) = ws();
        let first = ws
            .import_references(None, "@article{silva2021, title={Um}, year={2021}}")
            .unwrap();
        ws.trash_note(&first.added[0].id).unwrap();
        let second = ws
            .import_references(None, "@article{silva2021, title={Outro}, year={2021}}")
            .unwrap();
        ws.restore_note(&first.added[0].id).unwrap();
        let keys: Vec<String> = ws
            .references(None)
            .unwrap()
            .into_iter()
            .map(|(_, r)| r.id)
            .collect();
        assert_eq!(keys.len(), 2);
        assert_ne!(keys[0], keys[1], "{keys:?}");
        assert_eq!(
            ws.reference(&second.added[0].id).unwrap().unwrap().title,
            "Outro"
        );
    }

    #[test]
    fn a_csl_citation_key_is_the_vault_s_key_and_stays_unique() {
        let (_d, mut ws) = ws();
        let a = ws.create_folder("A", None).unwrap();
        let b = ws.create_folder("B", None).unwrap();
        ws.import_references(
            Some(&a.id),
            r#"[{"id":"http://zotero.org/1","citation-key":"shared","title":"Um"}]"#,
        )
        .unwrap();
        ws.import_references(
            Some(&b.id),
            r#"[{"id":"http://zotero.org/2","citation-key":"shared","title":"Dois"}]"#,
        )
        .unwrap();
        let key = |ws: &mut Workspace, f: &str| {
            let out = ws.export_references(Some(f), "bibtex", false).unwrap().text;
            qn_cite::from_bibtex(&out).unwrap()[0].id.clone()
        };
        let (ka, kb) = (key(&mut ws, &a.id), key(&mut ws, &b.id));
        assert_eq!(ka, "shared");
        assert_ne!(ka, kb);
        for (_, r) in ws.references(None).unwrap() {
            assert_eq!(
                r.extra.get("citation-key").and_then(|v| v.as_str()),
                Some(r.id.as_str())
            );
        }
    }

    #[test]
    fn an_id_bibtex_cannot_read_gets_a_vault_key_that_stays_unique() {
        let (_d, mut ws) = ws();
        let a = ws.create_folder("A", None).unwrap();
        let b = ws.create_folder("B", None).unwrap();
        ws.import_references(Some(&a.id), r#"[{"id":"a 1","title":"Alpha one"}]"#)
            .unwrap();
        ws.import_references(Some(&b.id), r#"[{"id":"b 2","title":"Alpha two"}]"#)
            .unwrap();
        let key = |ws: &mut Workspace, f: &str| {
            let out = ws.export_references(Some(f), "bibtex", false).unwrap().text;
            qn_cite::from_bibtex(&out).unwrap()[0].id.clone()
        };
        let (ka, kb) = (key(&mut ws, &a.id), key(&mut ws, &b.id));
        assert_ne!(ka, kb);
        for (_, r) in ws.references(None).unwrap() {
            assert!(!qn_cite::unreadable_key(&r.id), "{}", r.id);
        }
    }

    #[test]
    fn a_note_whose_text_was_never_written_is_named_as_it_is_in_the_folder() {
        let (_d, mut ws) = ws();
        let note = ws.create_note(None, NoteKind::Doc).unwrap();
        // The fill fails before the reference's text is written, and the
        // trash fails too: the note stays, still without a title.
        let made = fill_or_trash(
            &mut ws,
            &note,
            |_, _| Err(crate::CoreError::Crdt("falhou".into())),
            |_, _| Err(crate::CoreError::NotFound("lixeira".into())),
        );
        let stored = ws
            .notes(None)
            .unwrap()
            .into_iter()
            .find(|n| n.id == note.id)
            .unwrap();
        match made {
            Err(crate::CoreError::ImportLeftNotes { cause, left }) => {
                assert!(matches!(*cause, crate::CoreError::Crdt(_)));
                assert_eq!(left, [LeftNote::from(&stored)]);
            }
            other => panic!("{other:?}"),
        }
        // When the trash works, only the fill's error comes back.
        let made = fill_or_trash(
            &mut ws,
            &note,
            |_, _| Err(crate::CoreError::Crdt("falhou".into())),
            |_, _| Ok(()),
        );
        assert!(matches!(made, Err(crate::CoreError::Crdt(_))));
    }

    #[test]
    fn notes_an_undo_could_not_trash_are_named_in_the_error() {
        let (_d, mut ws) = ws();
        let made = all_or_none(
            &mut ws,
            &[1, 2, 3],
            |_, &n| {
                if n == 3 {
                    Err(crate::CoreError::NotFound("nota".into()))
                } else {
                    Ok(n)
                }
            },
            |_, &n| {
                if n == 1 {
                    Err(LeftNote {
                        id: format!("nota-{n}"),
                        title: "Primeira".into(),
                    })
                } else {
                    Ok(())
                }
            },
        );
        match made {
            Err(crate::CoreError::ImportLeftNotes { cause, left }) => {
                assert!(matches!(*cause, crate::CoreError::NotFound(_)));
                assert_eq!(left.len(), 1);
                assert_eq!(
                    (left[0].id.as_str(), left[0].title.as_str()),
                    ("nota-1", "Primeira")
                );
            }
            other => panic!("{other:?}"),
        }
        // A note that a failed make could not trash joins the list.
        let e = left_notes(
            crate::CoreError::ImportLeftNotes {
                cause: Box::new(crate::CoreError::Crdt("x".into())),
                left: vec![LeftNote {
                    id: "nova".into(),
                    title: "Nova".into(),
                }],
            },
            vec![LeftNote {
                id: "velha".into(),
                title: "Velha".into(),
            }],
        );
        match e {
            crate::CoreError::ImportLeftNotes { left, .. } => {
                let ids: Vec<&str> = left.iter().map(|n| n.id.as_str()).collect();
                assert_eq!(ids, ["nova", "velha"]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_import_that_fails_partway_leaves_no_notes_behind() {
        let (_d, mut ws) = ws();
        let mut undone = Vec::new();
        let made = all_or_none(
            &mut ws,
            &[1, 2, 3, 4],
            |_, &n| {
                if n == 3 {
                    Err(crate::CoreError::NotFound("nota".into()))
                } else {
                    Ok(n)
                }
            },
            |_, &n| {
                undone.push(n);
                Ok(())
            },
        );
        assert!(made.is_err());
        assert_eq!(undone, [2, 1]);
        let all = all_or_none(
            &mut ws,
            &[1, 2],
            |_, &n| Ok(n * 10),
            |_, _: &i32| -> std::result::Result<(), LeftNote> { panic!("nothing to undo") },
        );
        assert_eq!(all.unwrap(), [10, 20]);
    }

    #[test]
    fn reading_every_reference_does_not_keep_the_notes_in_memory() {
        let (_d, mut ws) = ws();
        ws.import_references(None, BIB).unwrap();
        ws.docs.clear();
        assert_eq!(ws.references(None).unwrap().len(), 2);
        assert!(ws.docs.is_empty());
        ws.import_references(None, BIB).unwrap();
        assert!(ws.docs.len() <= 2, "only the new notes, at most");
    }

    #[test]
    fn the_library_lists_the_articles_of_a_folder_and_of_the_folders_inside_it() {
        let (_d, mut ws) = ws();
        let top = ws.create_folder("Artigos", None).unwrap();
        let inner = ws.create_folder("Sono", Some(&top.id)).unwrap();
        let deeper = ws.create_folder("Crianças", Some(&inner.id)).unwrap();
        let other = ws.create_folder("Outros", None).unwrap();
        ws.import_references(Some(&top.id), BIB).unwrap();
        let deep = ws
            .import_references(
                Some(&deeper.id),
                "@article{rocha2020, author = {Rocha, Clara}, title = {Sono infantil}, year = {2020}}\n",
            )
            .unwrap();
        ws.import_references(
            Some(&other.id),
            "@article{melo2018, author = {Melo, Davi}, title = {Fora}, year = {2018}}\n",
        )
        .unwrap();
        let outside = ws
            .import_references(
                None,
                "@article{nunes2017, author = {Nunes, Eva}, title = {Solta}, year = {2017}}\n",
            )
            .unwrap();
        // A plain note is not an article.
        ws.create_note(Some(&top.id), NoteKind::Doc).unwrap();

        let titles = |rows: Vec<LibraryEntry>| {
            let mut t: Vec<String> = rows.into_iter().map(|r| r.reference.title).collect();
            t.sort();
            t
        };
        assert_eq!(
            titles(ws.library(Some(&top.id)).unwrap()),
            ["Manual", "Sono e exercício", "Sono infantil"]
        );
        assert_eq!(
            titles(ws.library(Some(&inner.id)).unwrap()),
            ["Sono infantil"]
        );
        assert_eq!(titles(ws.library(Some("")).unwrap()), ["Solta"]);
        assert_eq!(ws.library(None).unwrap().len(), 5);
        let row = ws
            .library(Some(&deeper.id))
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(row.note.folder_id.as_deref(), Some(deeper.id.as_str()));
        assert_eq!(row.pdfs, 0);

        // The trash is not part of the library.
        ws.trash_note(&deep.added[0].id).unwrap();
        ws.trash_note(&outside.added[0].id).unwrap();
        assert_eq!(
            titles(ws.library(Some(&inner.id)).unwrap()),
            Vec::<String>::new()
        );
        assert_eq!(ws.library(None).unwrap().len(), 3);
        assert!(matches!(
            ws.library(Some("no-such-folder")),
            Err(CoreError::NotFound(_))
        ));
    }
}
