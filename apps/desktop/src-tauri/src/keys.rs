//! Changing the vault's master key from the window (finding 8), and what
//! follows on the other devices: a device whose account was closed by the
//! change joins the new one with the new phrase, and the owner of a shared
//! note answers a member who changed keys. Like the rest of the backend it
//! has no Tauri types.

use std::sync::Arc;

use qn_core::{CarryLeft, Workspace};
use serde::Serialize;

use crate::account_delete::{Frozen, Pin};
use crate::backend::{Backend, CmdResult, Words, user_error};
use crate::msg::Msg;
use crate::sync::client_error;

/// What a device that joined the new keys still has to bring over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CarryDto {
    pub notes: usize,
    /// Notes shared with us: they wait for their owner to share them again.
    pub waiting_for_owners: usize,
    pub files: usize,
}

impl From<CarryLeft> for CarryDto {
    fn from(c: CarryLeft) -> Self {
        Self {
            notes: c.notes,
            waiting_for_owners: c.waiting_for_owners,
            files: c.files,
        }
    }
}

/// A member of our shared notes who says they changed keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingHandoverDto {
    pub id: u64,
    pub from_code: String,
    pub from_fingerprint: String,
    pub moved_from_code: String,
    /// The name the user gave the old identity, or empty.
    pub moved_from_name: String,
    /// The titles of our notes the old identity is on.
    pub notes: Vec<String>,
    /// Another message says the same person moved elsewhere: neither can be
    /// accepted until the wrong one is declined.
    pub disputed: bool,
}

impl Backend {
    /// Starts a change of the master key: checks the password and returns
    /// the new recovery phrase, which opens nothing until it is typed back
    /// ([`Backend::confirm_master_rotation`]).
    pub fn begin_master_rotation(&self, password: &str) -> CmdResult<Words> {
        self.with(|ws| Ok(Words::of(ws.begin_master_rotation(password)?.words())))
    }

    /// Whether a change of the master key waits for its phrase.
    pub fn master_rotation_pending(&self) -> CmdResult<bool> {
        self.with(|ws| Ok(ws.master_rotation_pending()))
    }

    /// Drops a change of the master key not yet confirmed.
    pub fn cancel_master_rotation(&self) -> CmdResult<()> {
        self.with(qn_core::Workspace::cancel_master_rotation)
    }

    /// Makes the change, with the new phrase typed back. The client stops
    /// first, so no message of the old account's session goes out sealed
    /// with the new keys, and starts again on the new account (closing the
    /// old one first). Refused before anything is touched while "Apagar a
    /// conta" runs, so its request to the server is not cut.
    pub fn confirm_master_rotation(self: &Arc<Self>, phrase: &str) -> CmdResult<()> {
        let _pin = Frozen::take(self, Pin::ChangingKeys)?;
        self.stop_client();
        let done = self.with(|ws| ws.confirm_master_rotation(phrase));
        self.start_sync_if_enabled();
        done
    }

    /// Whether another device changed the vault's keys and the server said
    /// this device's account is closed.
    pub fn account_closed(&self) -> CmdResult<bool> {
        self.with(|ws| ws.account_closed_here())
    }

    /// What is still to be brought over from before the vault's keys changed.
    pub fn carry_left(&self) -> CmdResult<CarryDto> {
        self.with(|ws| Ok(ws.carry_left()?.into()))
    }

    /// Joins the account the vault moved to when another device changed its
    /// keys: the new phrase finds the header that device left on the sync
    /// server this vault uses, and `password` is this device's password.
    /// What only this device had comes along and is merged as the new
    /// account's notes come in. Refused, as the change of the master key
    /// is, while "Apagar a conta" runs.
    pub async fn relink_device(self: &Arc<Self>, phrase: &str, password: &str) -> CmdResult<()> {
        let pin = Frozen::take(self, Pin::ChangingKeys)?;
        let server = self
            .with(|ws| Ok(ws.sync_config()?.map(|c| c.server)))?
            .ok_or_else(|| Msg::new("sync_off"))?;
        let blob = crate::sync::linked_header_blob(&server, phrase).await?;
        let header = Workspace::open_linked_header(phrase, &blob).map_err(user_error)?;
        self.stop_client();
        let me = Arc::clone(self);
        let (phrase, password) = (
            zeroize::Zeroizing::new(phrase.to_owned()),
            zeroize::Zeroizing::new(password.to_owned()),
        );
        let kdf = self.kdf();
        let done = tokio::task::spawn_blocking(move || {
            // The mark goes with the work and is given back only once sync
            // runs again, so "Apagar a conta" can't start its wait on a
            // client this restart would replace; a caller dropped meanwhile
            // doesn't cut it short.
            let _pin = pin;
            let done = me.with(|ws| ws.relink(header, &phrase, &password, kdf));
            // Started again either way: after a refusal the vault is as it was.
            me.start_sync_if_enabled();
            done
        })
        .await;
        done.map_err(Msg::internal)?
    }

    /// Notices of a change of keys from people on our notes, as the window lists them.
    pub fn incoming_handovers(&self) -> CmdResult<Vec<IncomingHandoverDto>> {
        self.with(|ws| {
            Ok(ws
                .incoming_handovers()?
                .into_iter()
                .map(|h| IncomingHandoverDto {
                    id: h.id,
                    from_code: h.from_code,
                    from_fingerprint: h.from_fingerprint,
                    moved_from_code: h.moved_from_code,
                    moved_from_name: h.moved_from_name,
                    notes: h.notes,
                    disputed: h.disputed,
                })
                .collect())
        })
    }

    /// Takes the old identity off our notes and shares them with the new
    /// one. Needs the server: the removal changes each note's key.
    pub async fn accept_handover(&self, id: u64) -> CmdResult<()> {
        let h = self
            .sync_handle()
            .ok_or_else(|| Msg::new("sync_needed_to_share"))?;
        h.accept_handover(id).await.map_err(client_error)
    }

    /// Turns down a notice of a change of keys and tells sync.
    pub fn decline_handover(&self, id: u64) -> CmdResult<()> {
        self.with(|ws| ws.decline_handover(id))?;
        self.poke();
        Ok(())
    }
}
