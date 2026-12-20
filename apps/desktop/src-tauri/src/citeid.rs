//! Citing by identifier: `@doi:` or `@pmid:` typed in a note becomes
//! `.cite {key}`. The library is asked first, on this computer
//! ([`Backend::reference_find_id`]); only when it has no such work does the
//! window ask the person, every time, whether to send the identifier to a
//! service, and then [`Backend::reference_cite_id`] looks it up and makes
//! the reference note. The vault's side is
//! [`qn_core::Workspace::cite_reference`].

use qn_ask::doi_lookup::Service as LookupService;
use qn_core::{CiteId, CitedReference};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

/// The kind of identifier a code names, or the message for one it does not.
fn kind(code: &str) -> CmdResult<CiteId> {
    CiteId::parse(code).ok_or_else(|| Msg::new("invalid_input").with("detail", code))
}

impl Backend {
    /// The library's reference with this DOI or PMID, if any. Nothing
    /// leaves the computer. A guarded reference is found only while the
    /// drawer is open; closed, the answer is `sensitive_locked`, not "none",
    /// so the window never offers to look a work up online that the
    /// library already holds, and never makes it twice (phase 20, 8b2b).
    pub fn reference_find_id(
        &self,
        kind_code: &str,
        id: &str,
    ) -> CmdResult<Option<CitedReference>> {
        let kind = kind(kind_code)?;
        self.with_found(|ws| ws.reference_by_id(kind, id), cited_note)
    }

    /// The reference to cite for `id`: the library's when it has the work
    /// (then nothing is sent), otherwise what `service` records for it,
    /// made into a new reference note. The window calls this only after
    /// the person said yes to sending that identifier to that service; a
    /// DOI goes only to Crossref or OpenAlex, a PMID only to PubMed.
    pub fn reference_cite_id(
        &self,
        kind_code: &str,
        id: &str,
        service: &str,
    ) -> CmdResult<CitedReference> {
        let kind = kind(kind_code)?;
        let service = LookupService::parse(service)
            .filter(|s| s.takes_pmid() == (kind == CiteId::Pmid))
            .ok_or_else(|| Msg::new("invalid_input").with("detail", service))?;
        let id = kind
            .normalize(id)
            .ok_or_else(|| Msg::new("invalid_input").with("detail", kind_code))?;
        // Made meanwhile (another tab, sync): cited without asking anyone.
        if let Some(known) = self.with_found(|ws| ws.reference_by_id(kind, &id), cited_note)? {
            return Ok(known);
        }
        let found = self.find_online(service, &id)?;
        // Checked again under the lock: a work made meanwhile is cited, not
        // made twice. The library's own work, found by its title, year and
        // first author, passes as [`Backend::reference_find_id`]'s does.
        let cited = self.with_found(
            |ws| ws.cite_reference(kind, &id, found),
            |r| Some(r.note_id.as_str()),
        );
        self.poke();
        cited
    }
}

/// The reference note a find names, for the drawer's check.
fn cited_note(found: &Option<CitedReference>) -> Option<&str> {
    found.as_ref().map(|r| r.note_id.as_str())
}
