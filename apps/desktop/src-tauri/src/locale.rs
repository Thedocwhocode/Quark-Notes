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

    /// Keeps the choice for the next launch.
    pub fn set_locale(&self, locale: &str) -> CmdResult<()> {
        if !LOCALES.contains(&locale) {
            return Err(Msg::new("invalid_input").with("detail", locale));
        }
        let bytes = serde_json::to_vec(&Saved {
            locale: locale.to_owned(),
        })
        .map_err(Msg::internal)?;
        std::fs::create_dir_all(self.dir())
            .and_then(|()| std::fs::write(self.dir().join(FILE), bytes))
            .map_err(|e| Msg::new("locale_save_failed").with("detail", e))
    }
}
