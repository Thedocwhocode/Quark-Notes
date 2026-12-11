//! "Importar do Zotero": the window lists the collections of the Zotero
//! installed on this computer and imports the ones the person picks into
//! a folder; importing them again brings the notes up to date. The
//! reading is [`qn_ask::zotero`]'s (Zotero's local API, on this computer
//! only); the vault's side is [`qn_core::Workspace::import_from_zotero`].

use std::sync::Arc;

use qn_ask::zotero::{MAX_COLLECTIONS, Zotero, ZoteroCollection, ZoteroProblem};
use qn_cite::Reference;
use qn_core::ZoteroReport;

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

/// What the window says for each problem.
fn problem(p: ZoteroProblem) -> Msg {
    match p {
        ZoteroProblem::NotRunning => Msg::new("zotero_not_running"),
        ZoteroProblem::Disabled => Msg::new("zotero_disabled"),
        ZoteroProblem::Unrecognized => Msg::new("zotero_unrecognized"),
        ZoteroProblem::TooMany => {
            Msg::new("zotero_over_limit").with("max", qn_core::MAX_IMPORT_REFS.to_string())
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

    /// The collections of the Zotero on this computer, for the picker.
    /// Only with the vault open, since they are read to go into it.
    pub fn zotero_collections(&self) -> CmdResult<Vec<ZoteroCollection>> {
        if self.lock_ws().is_none() {
            return Err(crate::backend::locked());
        }
        self.zotero().collections().map_err(problem)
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
        self.change(|ws| ws.import_from_zotero(folder_id, items))
    }
}
