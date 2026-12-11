//! Citing by identifier (phase 15, deliverable 4): `@doi:` or `@pmid:`
//! typed in a note becomes `.cite {key}`, pointing at a reference of the
//! library.
//!
//! The library is asked first, on this computer: a reference that already
//! has the DOI or PMID is cited as it is, and nothing leaves the machine.
//! Only when it has none does the window ask the person whether to look
//! the identifier up (Crossref or OpenAlex for a DOI, PubMed for a PMID);
//! what the service answers then comes here to become a new reference
//! note, unless it turns out to be a work the library already has.

use qn_cite::Reference;
use serde::Serialize;

use crate::{CoreError, Result, Workspace};

/// The kind of identifier typed after the "@".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CiteId {
    Doi,
    Pmid,
}

impl CiteId {
    /// The kind a code names ("doi" or "pmid"), if any.
    pub fn parse(s: &str) -> Option<CiteId> {
        match s {
            "doi" => Some(CiteId::Doi),
            "pmid" => Some(CiteId::Pmid),
            _ => None,
        }
    }

    /// `id` in canonical form, when it is an identifier of this kind.
    pub fn normalize(self, id: &str) -> Option<String> {
        match self {
            CiteId::Doi => qn_cite::normalize_doi(id),
            CiteId::Pmid => qn_cite::normalize_pmid(id),
        }
    }

    /// Whether `r` carries `id` (already canonical) as its identifier of
    /// this kind.
    fn carried_by(self, id: &str, r: &Reference) -> bool {
        match self {
            CiteId::Doi => qn_cite::normalize_doi(&r.doi).as_deref() == Some(id),
            CiteId::Pmid => r.pmid().as_deref() == Some(id),
        }
    }
}

/// The reference a citation by identifier points at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CitedReference {
    /// The reference's note.
    pub note_id: String,
    /// What goes inside `.cite {}`.
    pub key: String,
    /// The work's title, for the window to show what was cited.
    pub title: String,
    /// Whether this call made the note (false: the library had the work).
    pub added: bool,
}

impl CitedReference {
    /// What the window is told about reference note `note_id`, whose record is `r`.
    fn of(note_id: &str, r: &Reference, added: bool) -> Self {
        CitedReference {
            note_id: note_id.to_owned(),
            key: r.usable_key().unwrap_or_default().to_owned(),
            title: r.title.clone(),
            added,
        }
    }
}

impl Workspace {
    /// The library's reference (outside the trash) whose DOI or PMID is
    /// `id`, if there is one. Reads only the vault.
    pub fn reference_by_id(&mut self, kind: CiteId, id: &str) -> Result<Option<CitedReference>> {
        let Some(id) = kind.normalize(id) else {
            return Ok(None);
        };
        Ok(self
            .references(None)?
            .iter()
            .find(|(_, r)| kind.carried_by(&id, r))
            .map(|(note, r)| CitedReference::of(note, r, false)))
    }

    /// The reference for `found`, what a service answered about `id`: the
    /// library's own when it already has the work (the same identifier, or
    /// the same DOI or title, year and first author), otherwise a new
    /// reference note outside any folder, with a citation key no other
    /// reference has. A `found` that does not carry `id` is refused, so a
    /// reply about another work never lands under the identifier typed.
    pub fn cite_reference(
        &mut self,
        kind: CiteId,
        id: &str,
        found: Reference,
    ) -> Result<CitedReference> {
        let id = kind
            .normalize(id)
            .ok_or_else(|| CoreError::Invalid("identifier".into()))?;
        if !kind.carried_by(&id, &found) {
            return Err(CoreError::Invalid(
                "reference for another identifier".into(),
            ));
        }
        let existing = self.references(None)?;
        let print = found.fingerprint();
        let known = existing.iter().find(|(_, r)| {
            kind.carried_by(&id, r) || (print.is_some() && r.fingerprint() == print)
        });
        if let Some((note, r)) = known {
            return Ok(CitedReference::of(note, r, false));
        }
        let existing: Vec<Reference> = existing.into_iter().map(|(_, r)| r).collect();
        let fresh = self.with_fresh_keys(&existing, vec![found])?;
        let note = self.make_reference_note(None, &fresh[0])?;
        Ok(CitedReference::of(&note.id, &fresh[0], true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::ws;
    use serde_json::json;

    /// An invented article as PubMed would describe it.
    fn from_pubmed(pmid: &str, doi: &str) -> Reference {
        let mut r = Reference {
            title: "Sono em plantões noturnos".into(),
            authors: vec![qn_cite::Name::new("C. A.", "Moreira")],
            issued: Some(qn_cite::Date::year(2019)),
            doi: doi.into(),
            ..Default::default()
        };
        r.extra.insert("PMID".into(), json!(pmid));
        r
    }

    #[test]
    fn a_new_work_becomes_a_reference_note_with_its_own_key() {
        let (_d, mut ws) = ws();
        assert_eq!(ws.reference_by_id(CiteId::Pmid, "4242").unwrap(), None);
        let cited = ws
            .cite_reference(CiteId::Pmid, "PMID: 4242", from_pubmed("4242", ""))
            .unwrap();
        assert!(cited.added);
        assert_eq!(cited.key, "moreira2019sono");
        assert_eq!(cited.title, "Sono em plantões noturnos");
        let r = ws.reference(&cited.note_id).unwrap().unwrap();
        assert_eq!(r.pmid().as_deref(), Some("4242"));
        // Next time the library answers, and nothing is made again.
        let again = ws.reference_by_id(CiteId::Pmid, "4242").unwrap().unwrap();
        assert_eq!(
            (again.note_id.as_str(), again.added),
            (cited.note_id.as_str(), false)
        );
        assert_eq!(ws.references(None).unwrap().len(), 1);
    }

    #[test]
    fn a_work_the_library_has_under_another_identifier_is_not_made_twice() {
        let (_d, mut ws) = ws();
        let bib = "@article{moreira2019, author = {Moreira, Carla}, title = {Outro}, \
                   year = {2019}, doi = {10.5555/sono}}";
        ws.import_references(None, bib).unwrap();
        // PubMed's answer lists the DOI the library already has.
        let cited = ws
            .cite_reference(CiteId::Pmid, "4242", from_pubmed("4242", "10.5555/SONO"))
            .unwrap();
        assert!(!cited.added);
        assert_eq!(cited.key, "moreira2019");
        assert_eq!(ws.references(None).unwrap().len(), 1);
        // And a DOI typed finds it at once, without any service.
        let by_doi = ws
            .reference_by_id(CiteId::Doi, "https://doi.org/10.5555/sono")
            .unwrap()
            .unwrap();
        assert_eq!(by_doi.key, "moreira2019");
    }

    #[test]
    fn an_answer_about_another_identifier_is_refused() {
        let (_d, mut ws) = ws();
        let err = ws
            .cite_reference(CiteId::Pmid, "4242", from_pubmed("4243", ""))
            .unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)), "{err}");
        let err = ws
            .cite_reference(CiteId::Doi, "10.5555/a", from_pubmed("1", "10.5555/b"))
            .unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)), "{err}");
        assert!(matches!(
            ws.cite_reference(CiteId::Doi, "não é doi", Reference::default()),
            Err(CoreError::Invalid(_))
        ));
        assert!(ws.references(None).unwrap().is_empty());
        assert_eq!(ws.reference_by_id(CiteId::Doi, "não é doi").unwrap(), None);
    }

    #[test]
    fn a_reference_in_the_trash_is_not_cited() {
        let (_d, mut ws) = ws();
        let first = ws
            .cite_reference(CiteId::Pmid, "4242", from_pubmed("4242", ""))
            .unwrap();
        ws.trash_note(&first.note_id).unwrap();
        assert_eq!(ws.reference_by_id(CiteId::Pmid, "4242").unwrap(), None);
        // A new one is made, and its key does not take the trashed one's.
        let second = ws
            .cite_reference(CiteId::Pmid, "4242", from_pubmed("4242", ""))
            .unwrap();
        assert!(second.added);
        assert_ne!(second.key, first.key);
        assert_eq!(CiteId::parse("pmid"), Some(CiteId::Pmid));
        assert_eq!(CiteId::parse("isbn"), None);
    }
}
