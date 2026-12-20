//! "Conferir referências" (phase 15, deliverable 2): reads the `.cite`
//! calls of a manuscript and matches them against the library, the way a
//! careful advisor would before a submission.
//!
//! It reports four things: keys no reference in the vault has (a typo or a
//! reference never added), keys two references share (an export keeps the
//! key for the first and renames the others, so the text may point at the
//! wrong work), cited references missing what the ABNT asks for,
//! or holding something in their DOI field that is no DOI, and, only when
//! a folder is chosen, the references in it the text never cites. The
//! rules per kind of work live in `qn_cite::missing_fields`.
//!
//! It also writes the reference list of the works cited, in ABNT (phase
//! 15, deliverable 1), ready to copy into the manuscript, and, when the
//! person has downloaded the Retraction Watch database, flags the cited
//! works it lists as retracted or under an expression of concern (phase
//! 15, deliverable 5). That comparison runs on this computer: the list of
//! cited works goes nowhere.

use std::collections::{BTreeMap, HashMap, HashSet};

use qn_cite::Reference;
use serde::Serialize;

use crate::{Result, Workspace};

/// The most lines listed for one key; a key cited more often than this is
/// reported with its first lines and a count.
pub const MAX_LINES_PER_KEY: usize = 20;

/// One reference of the library, as the result names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RefNote {
    /// The note that holds the record.
    pub note: String,
    /// The key a `.cite` uses for it.
    pub key: String,
    pub title: String,
    /// The note is guarded and the check was asked with the drawer closed
    /// (phase 20, 8b2b): `title` is the note's own, `key` is empty, and
    /// nothing of the record is told.
    pub held: bool,
}

/// A key the text cites that no reference of the vault has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UnknownKey {
    pub key: String,
    /// The first lines it is on (up to [`MAX_LINES_PER_KEY`]).
    pub lines: Vec<usize>,
    /// How many times the text cites it.
    pub uses: usize,
    /// A key of the vault that differs only in case or accents, when there
    /// is exactly one ("Silva2021" for "silva2021").
    pub suggestion: Option<String>,
}

/// A key the text cites that two or more references share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SharedKey {
    pub key: String,
    pub lines: Vec<usize>,
    pub uses: usize,
    pub notes: Vec<RefNote>,
}

/// A cited reference that lacks fields the ABNT asks for, or whose DOI
/// field holds no DOI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncompleteRef {
    #[serde(flatten)]
    pub reference: RefNote,
    /// The fields it lacks, as codes ("title", "pages", ...).
    pub missing: Vec<&'static str>,
    pub bad_doi: bool,
}

/// A cited reference the Retraction Watch database has notices about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RetractedRef {
    #[serde(flatten)]
    pub reference: RefNote,
    /// The notices, oldest first, with their dates and published reasons.
    pub notices: Vec<qn_cite::Notice>,
    /// True when the key is shared by several notes and this is one of
    /// them: the text may cite another, so it is a possibility, not a
    /// finding about the work cited.
    pub shared: bool,
}

/// One stretch of a formatted reference with one look (see `qn_cite::Run`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FormattedRun {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small_caps: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sup: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sub: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// One entry of the reference list for the works the text cites.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FormattedRef {
    /// The note that holds the record.
    pub note: String,
    pub key: String,
    /// The entry as plain text and as escaped HTML (for the clipboard).
    pub text: String,
    pub html: String,
    /// The entry as styled stretches, for the screen.
    pub runs: Vec<FormattedRun>,
}

/// What the checker found in one text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CitationCheck {
    /// How many `.cite` keys the text has, repeats included.
    pub uses: usize,
    /// How many different keys.
    pub keys: usize,
    pub unknown: Vec<UnknownKey>,
    pub shared: Vec<SharedKey>,
    pub incomplete: Vec<IncompleteRef>,
    /// The references in the chosen folder (and the folders inside it)
    /// the text never cites; empty when no folder was chosen.
    pub uncited: Vec<RefNote>,
    /// The reference list, in ABNT, of the cited keys that name exactly one
    /// reference (unknown and shared keys are listed above instead), in the
    /// order the style sorts them.
    pub formatted: Vec<FormattedRef>,
    /// Why the list could not be written, when it could not; the rest of
    /// the check still stands.
    pub format_error: Option<String>,
    /// The cited references (one record per key) the retraction database
    /// has notices about, in the order first cited.
    pub retracted: Vec<RetractedRef>,
    /// The day the retraction database was downloaded, when the check
    /// used one; `None` when the person has not downloaded it.
    pub retraction_base: Option<String>,
    /// Which version of the database the check used, as the app numbers
    /// them; set by the app (the library leaves it `None`), so the screen
    /// can tell a check made before a same-day update.
    pub retraction_revision: Option<u64>,
    /// How many cited references were left out of the list, the missing
    /// fields and the retractions because their note is guarded and the
    /// drawer is closed (phase 20, 8b2b). Their keys still count as known.
    pub held: usize,
}

impl Workspace {
    /// Checks the `.cite` calls of `text` against every reference of the
    /// vault (the trash left out). With `folder` (`Some("")` for the notes
    /// outside any folder), also lists the references there, and in the
    /// folders inside it, that the text never cites. With `retractions`,
    /// also flags the cited works that database lists. Reads only.
    ///
    /// With `hold` (the drawer is closed, phase 20, 8b2b), a reference
    /// whose note is guarded still answers for its key, so the text is not
    /// told its citation is unknown, but none of its record is checked or
    /// listed: it is named by its note's title, which the note list shows
    /// anyway, and counted in `held` when cited.
    pub fn check_citations(
        &mut self,
        text: &str,
        folder: Option<&str>,
        retractions: Option<&qn_cite::Retractions>,
        hold: bool,
    ) -> Result<CitationCheck> {
        // Each key, in the order first cited, with the lines it is on and
        // how many times it is cited.
        let mut order: Vec<String> = Vec::new();
        let mut lines: HashMap<String, (Vec<usize>, usize)> = HashMap::new();
        let uses = qn_cite::cite_uses(text);
        for u in &uses {
            let (at, n) = lines.entry(u.key.clone()).or_insert_with(|| {
                order.push(u.key.clone());
                (Vec::new(), 0)
            });
            *n += 1;
            // A key cited twice on one line lists that line once.
            if at.last() != Some(&u.line) {
                at.push(u.line);
            }
        }

        // The vault's references by the key a `.cite` would use.
        let mut by_key: BTreeMap<String, Vec<(String, Reference)>> = BTreeMap::new();
        // A reference with no key BibTeX can read gets a made-up one on
        // export, which no text can cite yet: it only counts as uncited.
        let mut keyless: Vec<(String, Reference)> = Vec::new();
        let refs = self.references(None)?;
        // The guarded references' notes, by their own titles, when their
        // records are to be held back.
        let mut held: HashMap<String, String> = HashMap::new();
        if hold {
            let guarded = self.store.guarded_note_ids()?;
            for (note, _) in refs.iter().filter(|(n, _)| guarded.contains(n)) {
                held.insert(note.clone(), self.store.note(note)?.title);
            }
        }
        // How the result names a reference: by its record, or held back.
        let name = |note: &str, r: &Reference| match held.get(note) {
            Some(title) => RefNote {
                note: note.to_owned(),
                key: String::new(),
                title: title.clone(),
                held: true,
            },
            None => ref_note(note, r),
        };
        for (note, r) in refs {
            match r.usable_key() {
                Some(key) => by_key.entry(key.to_owned()).or_default().push((note, r)),
                None => keyless.push((note, r)),
            }
        }
        // Keys folded (no case, no accents), to suggest the one meant. A key
        // only held notes carry is never suggested: it names their author
        // and year, which the hold keeps back.
        let mut folded: HashMap<String, Vec<&str>> = HashMap::new();
        for (key, notes) in &by_key {
            if notes.iter().all(|(note, _)| held.contains_key(note)) {
                continue;
            }
            folded.entry(qn_cite::fold_key(key)).or_default().push(key);
        }

        let mut out = CitationCheck {
            uses: uses.len(),
            keys: order.len(),
            retraction_base: retractions.map(|db| db.fetched().to_owned()),
            ..CitationCheck::default()
        };
        for key in &order {
            let (at, n) = &lines[key];
            let shown = at.iter().copied().take(MAX_LINES_PER_KEY).collect();
            match by_key.get(key).map(Vec::as_slice) {
                None | Some([]) => {
                    let fold = qn_cite::fold_key(key);
                    let suggestion = match folded.get(&fold).map(Vec::as_slice) {
                        Some([one]) if !fold.is_empty() => Some((*one).to_owned()),
                        _ => None,
                    };
                    out.unknown.push(UnknownKey {
                        key: key.clone(),
                        lines: shown,
                        uses: *n,
                        suggestion,
                    });
                }
                Some([(note, _)]) if held.contains_key(note) => out.held += 1,
                Some([(note, r)]) => {
                    let missing: Vec<_> = qn_cite::missing_fields(r)
                        .into_iter()
                        .map(qn_cite::Field::code)
                        .collect();
                    let bad_doi = qn_cite::bad_doi(r);
                    if !missing.is_empty() || bad_doi {
                        out.incomplete.push(IncompleteRef {
                            reference: ref_note(note, r),
                            missing,
                            bad_doi,
                        });
                    }
                    out.retracted.extend(retracted(retractions, note, r, false));
                }
                Some(many) => {
                    // The held candidates are counted, as a single one is.
                    out.held += many.iter().filter(|(n, _)| held.contains_key(n)).count();
                    // Each candidate the database lists is shown, marked as
                    // only one of the works the key may mean.
                    for (note, r) in many.iter().filter(|(n, _)| !held.contains_key(n)) {
                        out.retracted.extend(retracted(retractions, note, r, true));
                    }
                    out.shared.push(SharedKey {
                        key: key.clone(),
                        lines: shown,
                        uses: *n,
                        notes: many.iter().map(|(n, r)| name(n, r)).collect(),
                    });
                }
            }
        }

        // The cited references with a key of their own, keyed by it so each
        // list entry finds its note; the list is written in one go so the
        // style can sort it and tell same-author works of a year apart.
        let cited: Vec<(&str, &str, &Reference)> = order
            .iter()
            .filter_map(|key| match by_key.get(key).map(Vec::as_slice) {
                Some([(note, r)]) if !held.contains_key(note) => {
                    Some((key.as_str(), note.as_str(), r))
                }
                _ => None,
            })
            .collect();
        match formatted_list(&cited) {
            Ok(list) => out.formatted = list,
            Err(e) => out.format_error = Some(e.to_string()),
        }

        if folder.is_some() {
            // The records were all read above; only which notes sit in the
            // folder is asked of the store. `by_key` keeps the list in key order.
            let inside: HashSet<String> = self
                .doc_notes_under(folder)?
                .into_iter()
                .map(|n| n.id)
                .collect();
            let never = by_key
                .iter()
                .filter(|(key, _)| !lines.contains_key(*key))
                .flat_map(|(_, refs)| refs)
                .chain(&keyless);
            for (note, r) in never.filter(|(n, _)| inside.contains(n)) {
                out.uncited.push(name(note, r));
            }
        }
        Ok(out)
    }
}

/// The ABNT list for these (key, note, record) triples. Each record goes in
/// with its cite key as id, so the entries come back keyed by it.
fn formatted_list(
    cited: &[(&str, &str, &Reference)],
) -> std::result::Result<Vec<FormattedRef>, qn_cite::FormatError> {
    let records: Vec<Reference> = cited
        .iter()
        .map(|(key, _, r)| Reference {
            id: (*key).to_owned(),
            ..(*r).clone()
        })
        .collect();
    let notes: HashMap<&str, &str> = cited.iter().map(|(k, n, _)| (*k, *n)).collect();
    let entries = qn_cite::bibliography(&qn_cite::Style::abnt(), &records)?;
    Ok(entries
        .into_iter()
        .map(|e| FormattedRef {
            note: notes
                .get(e.key.as_str())
                .copied()
                .unwrap_or_default()
                .to_owned(),
            text: e.formatted.text,
            html: e.formatted.html,
            runs: e.formatted.runs.into_iter().map(run_out).collect(),
            key: e.key,
        })
        .collect())
}

/// One run of `qn_cite` as the result sends it.
fn run_out(r: qn_cite::Run) -> FormattedRun {
    FormattedRun {
        text: r.text,
        bold: r.bold,
        italic: r.italic,
        small_caps: r.small_caps,
        underline: r.underline,
        sup: r.sup,
        sub: r.sub,
        link: r.link,
    }
}

/// The entry for `r` in the retracted list, when the database has notices
/// about it; `shared` marks one of several notes with the same key.
fn retracted(
    db: Option<&qn_cite::Retractions>,
    note: &str,
    r: &Reference,
    shared: bool,
) -> Option<RetractedRef> {
    let notices = db?.for_reference(r);
    (!notices.is_empty()).then(|| RetractedRef {
        reference: ref_note(note, r),
        notices: notices.into_iter().cloned().collect(),
        shared,
    })
}

/// How the result names one reference.
fn ref_note(note: &str, r: &Reference) -> RefNote {
    RefNote {
        note: note.to_owned(),
        key: r.usable_key().unwrap_or_default().to_owned(),
        title: r.title.clone(),
        held: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CSL_ELEMENT;
    use crate::library::tests::ws;

    /// A library with one reference of each kind, complete, plus planted
    /// errors: an article with no pages, a book with no publisher, a web
    /// page with no access day and a chapter with a broken DOI.
    const LIBRARY: &str = "\
@article{silva2021, author = {Silva, Ana}, title = {Sono e exercício}, journal = {Revista de Saúde}, \
year = {2021}, volume = {12}, number = {3}, pages = {10--20}, doi = {10.5555/abc}}
@book{lima2019, author = {Lima, Pedro}, title = {Manual de pesquisa}, publisher = {Atlas}, \
address = {São Paulo}, year = {2019}}
@incollection{rocha2020, author = {Rocha, Clara}, title = {Um capítulo}, booktitle = {Livro organizado}, \
publisher = {Editora}, address = {Recife}, year = {2020}, pages = {33--50}}
@phdthesis{alves2018, author = {Alves, Davi}, title = {Uma tese}, school = {USP}, address = {São Paulo}, \
year = {2018}, type = {Tese (Doutorado)}}
@article{sempaginas2022, author = {Moura, Eva}, title = {Sem páginas}, journal = {Revista}, \
year = {2022}, volume = {1}}
@book{semeditora2017, author = {Neves, Rui}, title = {Sem editora}, address = {Natal}, year = {2017}}
@misc{pagina2024, author = {Instituto}, title = {Uma página}, howpublished = {\\url{https://example.org/x}}, \
year = {2024}}
@incollection{doiruim2016, author = {Pires, Lia}, title = {DOI quebrado}, booktitle = {Coletânea}, \
publisher = {Editora}, address = {Belém}, year = {2016}, pages = {1--9}, doi = {10.5555}}
@article{nunca2015, author = {Reis, Ivo}, title = {Nunca citado}, journal = {Revista}, year = {2015}, \
volume = {2}, pages = {5--6}}
";

    /// A manuscript that cites the library with planted errors: a typo in
    /// a key, a key in another case, a key that does not exist, and calls
    /// that must not count (code, escape, a word before the dot).
    const MANUSCRIPT: &str = "\
# Introdução

O sono importa .cite {silva2021}. Ver também .cite {lima2019, rocha2020}.
A tese .cite {alves2018} e o artigo .cite {sempaginas2022}.

Outro livro .cite {semeditora2017}; a página .cite {pagina2024}; o capítulo .cite {doiruim2016}.
Erros: .cite {silva2012} e .cite {Lima2019} e .cite {inexistente}.

```
.cite {dentro_do_codigo}
```
Em código `.cite {inline}`, escapado \\.cite {escapado}, colado x.cite {colado}.
De novo .cite {silva2021}.
";

    #[test]
    fn finds_every_planted_error_and_nothing_else() {
        let (_d, mut ws) = ws();
        let folder = ws.create_folder("Tese", None).unwrap();
        let report = ws.import_references(Some(&folder.id), LIBRARY).unwrap();
        assert_eq!(report.added.len(), 9, "{report:?}");
        // The web page's access day is not something BibTeX carries, and
        // its address must be a URL field for the rule to see it.
        let page = ws
            .references(None)
            .unwrap()
            .into_iter()
            .find(|(_, r)| r.id == "pagina2024")
            .unwrap();
        let mut r = page.1.clone();
        r.kind = qn_cite::Kind::Webpage;
        r.url = "https://example.org/x".into();
        ws.canvas_put(&page.0, CSL_ELEMENT, &qn_cite::to_csl_item(&r))
            .unwrap();

        let check = ws
            .check_citations(MANUSCRIPT, Some(&folder.id), None, false)
            .unwrap();
        assert_eq!(check.uses, 12);
        assert_eq!(check.keys, 11);

        let unknown: Vec<_> = check
            .unknown
            .iter()
            .map(|u| (u.key.as_str(), u.lines.clone(), u.suggestion.as_deref()))
            .collect();
        assert_eq!(
            unknown,
            vec![
                ("silva2012", vec![7], None),
                ("Lima2019", vec![7], Some("lima2019")),
                ("inexistente", vec![7], None),
            ]
        );
        assert!(check.shared.is_empty());

        let incomplete: Vec<_> = check
            .incomplete
            .iter()
            .map(|i| (i.reference.key.as_str(), i.missing.clone(), i.bad_doi))
            .collect();
        assert_eq!(
            incomplete,
            vec![
                ("sempaginas2022", vec!["pages"], false),
                ("semeditora2017", vec!["publisher"], false),
                ("pagina2024", vec!["accessed"], false),
                ("doiruim2016", vec![], true),
            ]
        );

        let uncited: Vec<_> = check.uncited.iter().map(|u| u.key.as_str()).collect();
        assert_eq!(uncited, ["nunca2015"]);
    }

    #[test]
    fn writes_the_abnt_list_of_the_works_cited_once() {
        let (_d, mut ws) = ws();
        ws.import_references(None, LIBRARY).unwrap();
        let text = "Ver .cite {silva2021}, .cite {lima2019} e .cite {silva2021}; \
                    .cite {faltando} fica de fora.";
        let check = ws.check_citations(text, None, None, false).unwrap();
        assert_eq!(check.format_error, None);
        let keys: Vec<_> = check.formatted.iter().map(|f| f.key.as_str()).collect();
        // Sorted by author, as the style says, each cited work once.
        assert_eq!(keys, ["lima2019", "silva2021"]);
        let lima = &check.formatted[0];
        assert_eq!(
            lima.text,
            "LIMA, Pedro. Manual de pesquisa. São Paulo: Atlas, 2019."
        );
        assert!(lima.html.contains("<b>Manual de pesquisa</b>"));
        assert_eq!(lima.runs.iter().filter(|r| r.bold).count(), 1);
        let note = ws
            .references(None)
            .unwrap()
            .into_iter()
            .find(|(_, r)| r.id == "lima2019")
            .unwrap()
            .0;
        assert_eq!(lima.note, note);
        let json = serde_json::to_value(lima).unwrap();
        assert_eq!(
            json["runs"][0],
            serde_json::json!({ "text": "LIMA, Pedro. " })
        );
    }

    #[test]
    fn without_a_folder_nothing_is_called_uncited_and_repeats_are_counted() {
        let (_d, mut ws) = ws();
        ws.import_references(None, LIBRARY).unwrap();
        let text = (1..=30).map(|_| ".cite {faltando}\n").collect::<String>();
        let check = ws.check_citations(&text, None, None, false).unwrap();
        assert!(check.uncited.is_empty());
        assert_eq!(check.unknown.len(), 1);
        assert_eq!(check.unknown[0].uses, 30);
        assert_eq!(check.unknown[0].lines.len(), MAX_LINES_PER_KEY);
        assert_eq!(check.unknown[0].lines[..3], [1, 2, 3]);
    }

    /// A library whose two first references share the key "silva2021", as
    /// a second device could make it: the second one's set by hand as the
    /// CSL "citation-key", which a `.cite` reads first. The added notes
    /// come back in order.
    fn shared_silva() -> (tempfile::TempDir, Workspace, Vec<String>) {
        let (d, mut ws) = ws();
        let report = ws.import_references(None, LIBRARY).unwrap();
        let added: Vec<String> = report.added.into_iter().map(|n| n.id).collect();
        let other = &added[1];
        let mut r = ws.reference(other).unwrap().unwrap();
        r.extra
            .insert("citation-key".into(), serde_json::json!("silva2021"));
        ws.canvas_put(other, CSL_ELEMENT, &qn_cite::to_csl_item(&r))
            .unwrap();
        (d, ws, added)
    }

    #[test]
    fn a_key_two_references_share_is_reported_with_both_notes() {
        let (_d, mut ws, added) = shared_silva();
        let other = &added[1];

        let check = ws
            .check_citations("Ver .cite {silva2021}.", None, None, false)
            .unwrap();
        assert!(check.unknown.is_empty());
        assert!(check.incomplete.is_empty());
        assert_eq!(check.shared.len(), 1);
        let notes: Vec<_> = check.shared[0]
            .notes
            .iter()
            .map(|n| n.note.as_str())
            .collect();
        assert_eq!(notes.len(), 2);
        assert!(notes.contains(&added[0].as_str()));
        assert!(notes.contains(&other.as_str()));

        // A candidate the retraction database lists is shown, marked as one
        // of the works the key may mean.
        let csv = "Record ID,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n\
1,3/4/2023 0:00,,10.5555/abc,,Retraction,+Plagiarism;\n";
        let db = qn_cite::Retractions::read_csv(csv.as_bytes(), "2026-12-11").unwrap();
        let check = ws
            .check_citations("Ver .cite {silva2021}.", None, Some(&db), false)
            .unwrap();
        assert_eq!(check.shared.len(), 1);
        assert_eq!(check.retracted.len(), 1);
        assert!(check.retracted[0].shared);
        assert_eq!(check.retracted[0].reference.note, added[0]);
    }

    #[test]
    fn a_line_is_listed_once_and_a_suggestion_keeps_punctuation() {
        let (_d, mut ws) = ws();
        ws.import_references(None, LIBRARY).unwrap();
        let check = ws
            .check_citations(
                ".cite {Sílva2021} .cite {Sílva2021}\n.cite {silva-2021}",
                None,
                None,
                false,
            )
            .unwrap();
        let unknown: Vec<_> = check
            .unknown
            .iter()
            .map(|u| {
                (
                    u.key.as_str(),
                    u.lines.clone(),
                    u.uses,
                    u.suggestion.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            unknown,
            vec![
                ("Sílva2021", vec![1], 2, Some("silva2021")),
                ("silva-2021", vec![2], 1, None),
            ]
        );
    }

    #[test]
    fn a_shared_key_counts_its_held_candidates() {
        let (_d, mut ws, added) = shared_silva();
        for note in &added[..2] {
            ws.set_note_sensitive(note, true).unwrap();
        }
        let check = |ws: &mut Workspace, hold| {
            ws.check_citations("Ver .cite {silva2021}.", None, None, hold)
                .unwrap()
        };
        // Still a shared key, and both its works were held back.
        let closed = check(&mut ws, true);
        assert_eq!((closed.shared.len(), closed.held), (1, 2));
        assert_eq!(check(&mut ws, false).held, 0);
    }

    #[test]
    fn a_held_key_is_never_suggested() {
        let (_d, mut ws) = ws();
        let report = ws.import_references(None, LIBRARY).unwrap();
        let silva = report
            .added
            .iter()
            .find(|n| ws.reference(&n.id).unwrap().unwrap().id == "silva2021")
            .unwrap()
            .id
            .clone();
        ws.set_note_sensitive(&silva, true).unwrap();
        let suggest = |ws: &mut Workspace, hold| {
            ws.check_citations(".cite {Sílva2021}", None, None, hold)
                .unwrap()
                .unknown[0]
                .suggestion
                .clone()
        };
        // The key names the author and year the closed drawer keeps back.
        assert_eq!(suggest(&mut ws, true), None);
        assert_eq!(suggest(&mut ws, false).as_deref(), Some("silva2021"));
    }

    #[test]
    fn keys_are_read_as_the_export_writes_them() {
        let (_d, mut ws) = ws();
        let folder = ws.create_folder("Tese", None).unwrap();
        let report = ws.import_references(Some(&folder.id), LIBRARY).unwrap();
        // A key with spaces around it is cited trimmed; a citation key
        // BibTeX cannot read gives way to the reference's own key.
        let first = &report.added[0].id;
        let mut r = ws.reference(first).unwrap().unwrap();
        r.id = format!(" {} ", r.id);
        r.extra
            .insert("citation-key".into(), serde_json::json!("não pode"));
        ws.canvas_put(first, CSL_ELEMENT, &qn_cite::to_csl_item(&r))
            .unwrap();
        let bib = ws.export_references(None, "bibtex", false).unwrap().text;
        assert!(bib.contains("{silva2021,"), "{bib}");
        let all = ".cite {silva2021, lima2019, rocha2020, alves2018, sempaginas2022, \
semeditora2017, pagina2024, doiruim2016, nunca2015}";
        let check = ws
            .check_citations(all, Some(&folder.id), None, false)
            .unwrap();
        assert!(check.unknown.is_empty(), "{check:?}");
        assert!(check.uncited.is_empty(), "{check:?}");

        // A reference with no key BibTeX can read gets one made up on
        // export, so no text cites it yet: it is only ever uncited.
        let second = &report.added[1].id;
        let mut r = ws.reference(second).unwrap().unwrap();
        r.id = "sem chave".into();
        ws.canvas_put(second, CSL_ELEMENT, &qn_cite::to_csl_item(&r))
            .unwrap();
        let check = ws
            .check_citations(".cite {lima2019}", Some(&folder.id), None, false)
            .unwrap();
        assert_eq!(check.unknown[0].key, "lima2019");
        assert!(
            check
                .uncited
                .iter()
                .any(|u| u.key.is_empty() && u.title == "Manual de pesquisa"),
            "{check:?}"
        );
    }

    #[test]
    fn a_reference_in_the_trash_is_unknown_and_a_text_with_no_cites_is_clean() {
        let (_d, mut ws) = ws();
        let report = ws.import_references(None, LIBRARY).unwrap();
        ws.trash_note(&report.added[0].id).unwrap();
        let check = ws
            .check_citations(".cite {silva2021}", None, None, false)
            .unwrap();
        assert_eq!(check.unknown.len(), 1);
        assert_eq!(
            ws.check_citations("Nada citado.", None, None, false)
                .unwrap(),
            CitationCheck::default()
        );
    }

    /// A cited work the retraction database lists is flagged with its
    /// notices; a work it does not list, an unknown key and the day the
    /// database was downloaded come back as they are.
    #[test]
    fn a_cited_work_the_database_lists_is_flagged() {
        let (_d, mut ws) = ws();
        ws.import_references(None, LIBRARY).unwrap();
        let csv = "Record ID,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n\
1,3/4/2023 0:00,10.5555/aviso,10.5555/ABC,,Retraction,+Duplication of Image;+Fake Peer Review;\n\
2,1/1/2023 0:00,,10.5555/outro,,Retraction,+Plagiarism;\n";
        let db = qn_cite::Retractions::read_csv(csv.as_bytes(), "2026-12-11").unwrap();
        let text = ".cite {silva2021} e .cite {lima2019} e .cite {silva2012}";

        let check = ws.check_citations(text, None, Some(&db), false).unwrap();
        assert_eq!(check.retraction_base.as_deref(), Some("2026-12-11"));
        assert_eq!(check.retracted.len(), 1);
        let flagged = &check.retracted[0];
        assert_eq!(flagged.reference.key, "silva2021");
        assert!(!flagged.shared);
        assert_eq!(flagged.notices[0].date.as_deref(), Some("2023-03-04"));
        assert_eq!(
            flagged.notices[0].reasons,
            ["Duplication of Image", "Fake Peer Review"]
        );
        assert_eq!(
            flagged.notices[0].notice_doi.as_deref(),
            Some("10.5555/aviso")
        );

        // Without the database nothing is flagged and no day is given.
        let check = ws.check_citations(text, None, None, false).unwrap();
        assert!(check.retracted.is_empty());
        assert_eq!(check.retraction_base, None);
    }
}
