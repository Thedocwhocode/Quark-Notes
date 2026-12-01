//! The interface language the person picked. The web view keeps nothing of
//! its own (browser storage sits in plain text and `scripts/seguranca`
//! refuses it), so the choice lives here, in a small file in the vault
//! folder, beside the encrypted database. It is not secret, and it is
//! needed before the vault is unlocked, so it stays outside the database.

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

/// The languages the window has phrases for (`src/i18n/locales`).
pub const LOCALES: [&str; 4] = ["pt-BR", "en", "es", "zh-CN"];

const FILE: &str = "idioma.json";
const SIDE: &str = "idioma.json.novo";

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    locale: String,
}

impl Backend {
    /// The language picked earlier, or `None` (first launch, or a file this
    /// version does not understand): the window then follows the system.
    pub fn locale(&self) -> Option<String> {
        let bytes = std::fs::read(self.dir().join(FILE)).ok()?;
        let saved: Saved = serde_json::from_slice(&bytes).ok()?;
        LOCALES
            .contains(&saved.locale.as_str())
            .then_some(saved.locale)
    }

    /// Keeps the choice for the next launch. `seq` grows with every choice
    /// the window makes; one lock covers the check and the whole write, so
    /// a slow, older write that arrives after a newer one changes nothing,
    /// and two writes never overlap on the file. A file written halfway
    /// never replaces the old one: the new bytes go to a side file first and
    /// take its place in one rename.
    pub fn set_locale(&self, locale: &str, seq: u64) -> CmdResult<()> {
        if !LOCALES.contains(&locale) {
            return Err(Msg::new("invalid_input").with("detail", locale));
        }
        let mut last = self.locale_seq.lock().unwrap_or_else(|p| p.into_inner());
        if seq <= *last {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&Saved {
            locale: locale.to_owned(),
        })
        .map_err(Msg::internal)?;
        let side = self.dir().join(SIDE);
        std::fs::create_dir_all(self.dir())
            .and_then(|()| std::fs::write(&side, bytes))
            .and_then(|()| std::fs::rename(&side, self.dir().join(FILE)))
            .map_err(|e| Msg::new("locale_save_failed").with("detail", e))?;
        *last = seq;
        Ok(())
    }
}
