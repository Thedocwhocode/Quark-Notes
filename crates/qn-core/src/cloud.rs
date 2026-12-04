//! The user's own key for a model in the cloud, and the choice to use it.
//!
//! Quark Notes answers with a model on this computer. The cloud is a door
//! the user opens on purpose, with a key of their own: nothing goes out
//! until they paste a key **and** switch the cloud on, and forgetting the
//! key closes the door again.
//!
//! Both live in the vault's `meta` table, inside the SQLCipher database,
//! like the device's sync key: encrypted at rest under the Master Key,
//! gone with the vault's password, and never synced. A key belongs to the
//! device it was typed on, the way a house key stays in the pocket of the
//! person who carries it, even when the whole family shares the address.

use zeroize::Zeroizing;

use crate::{CoreError, Result, Workspace};

const KEY: &str = "cloud_anthropic_key";
const ON: &str = "cloud_on";

/// Anthropic's keys start with this; anything else was pasted by mistake.
const PREFIX: &str = "sk-ant-";
/// Longest key accepted, in bytes. Real keys are about a hundred.
pub const MAX_CLOUD_KEY_BYTES: usize = 256;
/// Shortest key accepted, in bytes, prefix included.
const MIN_CLOUD_KEY_BYTES: usize = 20;

/// What the window may know about the cloud: never the key itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CloudChoice {
    /// A key is kept in this vault, on this device.
    pub has_key: bool,
    /// The user chose the cloud over the model on this computer.
    pub on: bool,
}

/// Whether `key` looks like an Anthropic key: the right prefix, only
/// visible ASCII (no spaces, line breaks or control characters a copy
/// may drag along) and a sane length. It says nothing about whether the
/// key works: only Anthropic can tell, on the first request.
pub fn check_cloud_key(key: &str) -> bool {
    key.starts_with(PREFIX)
        && (MIN_CLOUD_KEY_BYTES..=MAX_CLOUD_KEY_BYTES).contains(&key.len())
        && key.bytes().all(|b| b.is_ascii_graphic())
}

impl Workspace {
    /// Whether a cloud key is saved and whether the cloud is switched on.
    pub fn cloud_choice(&self) -> Result<CloudChoice> {
        let has_key = self.store.meta(KEY)?.is_some();
        Ok(CloudChoice {
            has_key,
            // A choice left behind without its key counts for nothing.
            on: has_key && self.store.meta(ON)?.is_some(),
        })
    }

    /// The key, when the cloud is switched on. `None` when it is off or
    /// no key is kept, so a caller cannot reach the key without the
    /// user's choice. The copy is wiped from memory when dropped.
    pub fn cloud_key(&self) -> Result<Option<Zeroizing<String>>> {
        if !self.cloud_choice()?.on {
            return Ok(None);
        }
        let Some(raw) = self.store.meta(KEY)?.map(Zeroizing::new) else {
            return Ok(None);
        };
        let key = Zeroizing::new(
            std::str::from_utf8(&raw)
                .map_err(|_| CoreError::Invalid("the cloud key is damaged".into()))?
                .to_owned(),
        );
        Ok(Some(key))
    }

    /// Keeps `key`, replacing any earlier one. Keeping a key does not
    /// switch the cloud on: that is a choice of its own.
    pub fn set_cloud_key(&self, key: &str) -> Result<()> {
        if !check_cloud_key(key) {
            return Err(CoreError::Invalid(
                "that does not look like an Anthropic key".into(),
            ));
        }
        self.store.set_meta(KEY, key.as_bytes())?;
        Ok(())
    }

    /// Erases the key and switches the cloud off.
    pub fn forget_cloud_key(&self) -> Result<()> {
        self.store.delete_meta(ON)?;
        self.store.delete_meta(KEY)?;
        Ok(())
    }

    /// Switches the cloud on or off. On needs a key first.
    pub fn set_cloud_on(&self, on: bool) -> Result<()> {
        if !on {
            self.store.delete_meta(ON)?;
            return Ok(());
        }
        if self.store.meta(KEY)?.is_none() {
            return Err(CoreError::Invalid("no cloud key is kept".into()));
        }
        self.store.set_meta(ON, b"1")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";

    #[test]
    fn only_a_plausible_key_passes() {
        assert!(check_cloud_key(GOOD));
        assert!(!check_cloud_key(""));
        assert!(!check_cloud_key("sk-ant-"));
        assert!(!check_cloud_key("sk-proj-abcdefghijklmnopqrstuvwxyz"));
        assert!(!check_cloud_key(&format!("{GOOD}\n")));
        assert!(!check_cloud_key(&format!(" {GOOD}")));
        assert!(!check_cloud_key("sk-ant-abc def ghi jkl mno pqr"));
        assert!(!check_cloud_key(&format!(
            "sk-ant-{}",
            "a".repeat(MAX_CLOUD_KEY_BYTES)
        )));
        assert!(!check_cloud_key("sk-ant-çãoabcdefghijklmnop"));
    }
}
