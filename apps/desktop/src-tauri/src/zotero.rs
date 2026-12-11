//! "Importar do Zotero": the window lists the collections of the Zotero
//! installed on this computer and imports the ones the person picks into
//! a folder; importing them again brings the notes up to date. The
//! reading is [`qn_ask::zotero`]'s (Zotero's local API, on this computer
//! only); the vault's side is [`qn_core::Workspace::import_from_zotero`].

use std::collections::HashSet;
use std::sync::Arc;

use qn_ask::zotero::{MAX_COLLECTIONS, Zotero, ZoteroCollection, ZoteroProblem};
use qn_cite::Reference;
use qn_core::ZoteroReport;
use serde::Serialize;

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

/// Where the collections and items come from. The app's own is the
/// Zotero on this computer; tests put a stand-in here, so no test ever
/// reads a real library.
pub trait ZoteroSource: Send + Sync {
    /// Every collection in the library.
    fn collections(&self) -> Result<Vec<ZoteroCollection>, ZoteroProblem>;
    /// The works in the collections `keys`, each once.
    fn items(&self, keys: &[String]) -> Result<Vec<Reference>, ZoteroProblem>;
}

impl ZoteroSource for Zotero {
    fn collections(&self) -> Result<Vec<ZoteroCollection>, ZoteroProblem> {
        Zotero::collections(self)
    }

    fn items(&self, keys: &[String]) -> Result<Vec<Reference>, ZoteroProblem> {
        Zotero::items(self, keys)
    }
}

/// The picker's content: Zotero's collections, and the keys of those to
/// tick because they were imported into the folder last time.
#[derive(Debug, Serialize)]
pub struct ZoteroLibrary {
    pub collections: Vec<ZoteroCollection>,
    pub picked: Vec<String>,
}

/// What the window says for each problem.
fn problem(p: ZoteroProblem) -> Msg {
    match p {
        ZoteroProblem::NotRunning => Msg::new("zotero_not_running"),
        ZoteroProblem::Disabled => Msg::new("zotero_disabled"),
        ZoteroProblem::Unrecognized => Msg::new("zotero_unrecognized"),
        ZoteroProblem::TooMany => {
            Msg::new("zotero_over_limit").with("max", qn_core::MAX_IMPORT_REFS.to_string())
        }
        ZoteroProblem::TooManyCollections => {
            Msg::new("zotero_collections_over_limit").with("max", MAX_COLLECTIONS.to_string())
        }
    }
}

impl Backend {
    /// For tests: read collections and items from `source` instead of
    /// Zotero.
    pub fn use_zotero(&self, source: impl ZoteroSource + 'static) {
        self.ask_state().zotero = Some(Arc::new(source));
    }

    /// The reader in use: the stand-in a test set, or the Zotero on this
    /// computer.
    fn zotero(&self) -> Arc<dyn ZoteroSource> {
        self.ask_state()
            .zotero
            .clone()
            .unwrap_or_else(|| Arc::new(Zotero::local()))
    }

    /// The collections of the Zotero on this computer, for the picker, with
    /// those last imported into `folder_id` on this device (only the ones
    /// Zotero still has). Only with the vault open, since they are read to
    /// go into it.
    pub fn zotero_collections(&self, folder_id: Option<&str>) -> CmdResult<ZoteroLibrary> {
        if self.lock_ws().is_none() {
            return Err(crate::backend::locked());
        }
        let collections = self.zotero().collections().map_err(problem)?;
        let picked = self.with(|ws| ws.zotero_picked(folder_id))?;
        let known: HashSet<&str> = collections.iter().map(|c| c.key.as_str()).collect();
        let picked = picked
            .into_iter()
            .filter(|k| known.contains(k.as_str()))
            .collect();
        Ok(ZoteroLibrary {
            collections,
            picked,
        })
    }

    /// Imports the items of the collections in `keys` into `folder_id`, or
    /// brings up to date the notes made from them before. Zotero is read
    /// with the vault let go, so the app stays usable meanwhile.
    pub fn zotero_import(
        &self,
        folder_id: Option<&str>,
        keys: &[String],
    ) -> CmdResult<ZoteroReport> {
        if keys.is_empty() || keys.len() > MAX_COLLECTIONS {
            return Err(Msg::new("invalid_input").with("detail", "collections"));
        }
        if self.lock_ws().is_none() {
            return Err(crate::backend::locked());
        }
        let items = self.zotero().items(keys).map_err(problem)?;
        self.change(|ws| {
            let report = ws.import_from_zotero(folder_id, items)?;
            // The ticks are only a convenience for next time: failing to keep
            // them must not report the import, which happened, as failed.
            let _ = ws.remember_zotero_picked(folder_id, keys);
            Ok(report)
        })
    }
}
