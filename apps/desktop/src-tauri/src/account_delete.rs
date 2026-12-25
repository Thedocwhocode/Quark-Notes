//! "Apagar a conta" (phase 20, deliverable 8d2b): the account and what the
//! sync server keeps of it deleted, then this device's vault erased, with
//! a receipt left in Downloads.
//!
//! The order matters. The password is asked again first, and nothing is
//! touched until it is right. The server goes next (when the vault syncs):
//! the vault here is erased only once the server says the account is gone,
//! so a refusal, a lost connection or no answer leaves everything as it
//! was, and the person can try again. Then the vault closes and its files
//! are erased ([`Workspace::erase_vault`]): its notes, attachments,
//! meetings and access diary all live inside it. Last, the receipt says
//! what was deleted, where and when, and what stays (the edits made in
//! other people's notes, copies the person exported, other devices that
//! were offline). When it cannot be saved, the window shows it to copy.
//!
//! > Analogy: closing a bank account. You sign at the counter, the bank
//! > confirms, you shred the cards at home, and you keep the letter that
//! > says when and what was closed.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use qn_core::{CoreError, DeletedOnServer, ErasedVault, Workspace};
use serde::Serialize;

use crate::backend::{Backend, CmdResult, locked, save_export, user_error};
use crate::msg::Msg;
use crate::sync::client_error;

/// How long the server's answer is waited for before the deletion counts as
/// unanswered (nothing here is erased then).
const ANSWER_WAIT: Duration = Duration::from_secs(60);
/// The receipt's format, named in it.
const RECEIPT_FORMAT: &str = "quark-notes/comprovante-exclusao/v1";
/// The receipt's file name in Downloads (with " (2)" and so on when taken).
const RECEIPT_FILE: &str = "comprovante-exclusao-quark-notes.json";

/// What happened to the account on the sync server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum OnServer {
    /// The vault never synced: the server keeps nothing of it.
    NoSync,
    /// Deleted now, with what the server counted.
    Deleted(DeletedOnServer),
    /// The server said the account was already deleted (from another
    /// device, or by an earlier try whose answer was lost).
    DeletedBefore,
}

/// What "Apagar a conta" did, for the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDeleteReport {
    /// What happened on the sync server.
    pub on_server: OnServer,
    /// What was erased from this device, and what is still in the folder.
    pub erased: ErasedVault,
    /// Where the receipt was saved, or `None` when it could not be.
    pub receipt: Option<String>,
    /// Why the receipt could not be saved.
    pub receipt_error: Option<Msg>,
    /// The receipt itself, to show and copy.
    pub receipt_text: String,
}

/// The receipt, as saved (JSON). Keys in English, like the export's list.
#[derive(Serialize)]
struct Receipt<'a> {
    format: &'static str,
    app: &'static str,
    /// When the vault was erased, in milliseconds since 1970 (UTC).
    deleted_at: i64,
    /// The same moment, readable.
    deleted_at_utc: String,
    /// The account's id, as the server's log names it.
    account: &'a str,
    /// The sync server, if the vault synced.
    server: Option<&'a str>,
    on_server: OnServer,
    on_this_device: &'a ErasedVault,
    /// What a deletion does not reach.
    stays: [&'static str; 3],
}

/// What a deletion does not reach, said in every receipt.
const STAYS: [&str; 3] = [
    "edits made in other people's shared notes stay in those notes",
    "copies exported before (for example with \"Exportar tudo\") stay where they were saved",
    "another device of this account that was offline keeps its own copy until it is deleted there",
];

impl Backend {
    /// Deletes the account (protocol 23) and erases this device's vault,
    /// once `password` is the vault's; `downloads` is where the receipt
    /// goes. See the module's notes for the order of the steps.
    pub async fn delete_account(
        self: &Arc<Self>,
        password: &str,
        downloads: Option<&Path>,
    ) -> CmdResult<AccountDeleteReport> {
        // The slow key derivation runs with the vault let go, as opening
        // the sensitive notes does; a wrong password counts toward the
        // wait between tries.
        let ask = self.with(|ws| Ok(ws.password_ask()))?;
        let given = zeroize::Zeroizing::new(password.to_owned());
        let ask = tokio::task::spawn_blocking(move || ask.confirm(&given).map(|()| ask))
            .await
            .map_err(Msg::internal)?
            .map_err(user_error)?;
        // From here to the end the vault's keys cannot change (a change of
        // the master key or joining new keys takes the same mark first and
        // is refused while this one holds it; one under way refuses this),
        // so the account read here is the one erased.
        let (frozen, account, server, ever) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(locked)?;
            if !ask.is_for(ws) {
                return Err(user_error(CoreError::StaleVault));
            }
            let frozen = Frozen::take(self, Pin::Deleting)?;
            (
                frozen,
                ws.account().to_hex(),
                ws.sync_config().map_err(user_error)?.map(|c| c.server),
                ws.sync_server_ever().map_err(user_error)?,
            )
        };
        let on_server = match (&server, ever) {
            (Some(s), _) => self.delete_on_server(s).await?,
            (None, None) => OnServer::NoSync,
            // Synced once and turned off since: the server may still keep
            // the account, so it is asked first, with sync on again.
            (None, Some(_)) => return Err(Msg::new("account_delete_sync_off")),
        };
        // Gone on the server (or never there): the vault closes, which
        // stops sync, and its files go. Closing waits for a meeting to
        // stop, so both run on the blocking pool.
        let me = Arc::clone(self);
        let deleted_account = account.clone();
        let erased = tokio::task::spawn_blocking(move || {
            // The mark goes with the work, so it holds until the files are
            // gone even if the caller is dropped meanwhile.
            let _frozen = frozen;
            // The keys are frozen since the account was read, so this only
            // confirms it; a vault that closed meanwhile is the same one
            // (closed, its keys cannot change; frozen, nor could they
            // before it closed).
            match me.with(|ws| Ok(ws.account().to_hex() == deleted_account)) {
                Ok(true) => {}
                Ok(false) => return Err(Msg::new("account_delete_keys_changed")),
                Err(e) if e.code == "vault_locked" => {}
                Err(e) => return Err(e),
            }
            me.lock();
            let erased = Workspace::erase_vault(
                me.dir(),
                &[
                    crate::locale::FILE,
                    crate::locale::SIDE,
                    crate::updates::FILE,
                    crate::updates::SIDE,
                ],
            );
            // The closed vault's reminders and Pomodoro end are not told.
            me.notices_erased();
            Ok(erased)
        })
        .await
        .map_err(Msg::internal)??;
        let now = qn_core::now_ms();
        let receipt = Receipt {
            format: RECEIPT_FORMAT,
            app: env!("CARGO_PKG_VERSION"),
            deleted_at: now,
            deleted_at_utc: utc_text(now),
            account: &account,
            server: server.as_deref(),
            on_server,
            on_this_device: &erased,
            stays: STAYS,
        };
        let receipt_text = serde_json::to_string_pretty(&receipt).map_err(Msg::internal)?;
        let (receipt, receipt_error) = match downloads {
            None => (None, Some(Msg::new("export_no_folder"))),
            Some(dir) => match save_export(dir, RECEIPT_FILE, &receipt_text) {
                Ok(path) => (Some(path.display().to_string()), None),
                Err(e) => (None, Some(e)),
            },
        };
        Ok(AccountDeleteReport {
            on_server,
            erased,
            receipt,
            receipt_error,
            receipt_text,
        })
    }

    /// Asks the server to delete the account and waits for its answer:
    /// already deleted when it said so before; refused, unanswered or
    /// without a connection, an error, and nothing deleted here.
    /// `server` is the one read with the account: a sync pointed elsewhere
    /// since then is not asked.
    async fn delete_on_server(&self, server: &str) -> CmdResult<OnServer> {
        let info = self.sync_info()?;
        if info.server.as_deref() != Some(server) {
            return Err(Msg::new("account_delete_server_changed"));
        }
        if info.account_deleted {
            return Ok(OnServer::DeletedBefore);
        }
        if info.state != "online" {
            return Err(Msg::new("account_delete_offline"));
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        // One request at a time is assured by `Frozen`, taken by the caller.
        let handle = self.await_deletion(server, tx)?;
        // One deadline for sending the request and hearing the answer: a
        // send stuck on the connection counts against it too.
        let asked = tokio::time::timeout(ANSWER_WAIT, async {
            handle.delete_account().await.map_err(client_error)?;
            Ok::<_, Msg>(rx.await)
        })
        .await;
        match asked {
            Ok(Ok(Ok(Ok(Some(deleted))))) => Ok(OnServer::Deleted(deleted)),
            Ok(Ok(Ok(Ok(None)))) => Ok(OnServer::DeletedBefore),
            Ok(Ok(Ok(Err(why)))) => Err(Msg::new("account_delete_refused").with("detail", why)),
            Ok(Err(e)) => {
                self.forget_deletion();
                Err(e)
            }
            // No answer in time, or the client stopped: the server may or
            // may not have deleted it; the next try finds out (it says so
            // at login).
            Ok(Ok(Err(_))) | Err(_) => {
                self.forget_deletion();
                Err(Msg::new("account_delete_no_answer"))
            }
        }
    }
}

/// What holds the vault's keys still, in [`Backend::keys_pinned`].
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Pin {
    /// "Apagar a conta": the account read at its start is the one erased.
    Deleting = 1,
    /// A change of the master key or joining new keys
    /// (`confirm_master_rotation`, `relink_device`).
    ChangingKeys = 2,
}

/// The mark that "Apagar a conta" or a change of the keys is under way,
/// held by one of them at a time and given back when it ends, however it
/// ends. It keeps the backend alive, so a mark moved into a blocking
/// worker outlives a caller dropped meanwhile.
pub(crate) struct Frozen(Arc<Backend>);

impl Frozen {
    /// Takes the mark for `pin`, or refuses, saying who holds it, before
    /// anything is touched (sync stopped, the server asked).
    pub(crate) fn take(b: &Arc<Backend>, pin: Pin) -> CmdResult<Self> {
        match b.keys_pinned.compare_exchange(
            0,
            pin as u8,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        ) {
            Ok(_) => Ok(Self(Arc::clone(b))),
            Err(held) => Err(Msg::new(match (pin, held == Pin::Deleting as u8) {
                (Pin::Deleting, true) => "account_delete_busy",
                (Pin::Deleting, false) => "account_delete_keys_changing",
                (Pin::ChangingKeys, true) => "account_delete_in_progress",
                (Pin::ChangingKeys, false) => "keys_change_busy",
            })),
        }
    }
}

impl Drop for Frozen {
    /// Gives the mark back.
    fn drop(&mut self) {
        self.0
            .keys_pinned
            .store(0, std::sync::atomic::Ordering::SeqCst);
    }
}

/// `ms` (since 1970, UTC) as `YYYY-MM-DD HH:MM:SS UTC`.
fn utc_text(ms: i64) -> String {
    let (y, m, d) = qn_core::planner::Date::local(ms, 0).ymd();
    let secs = ms.div_euclid(1000).rem_euclid(24 * 60 * 60);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// While a deletion is under way the master key cannot change, and it
    /// can again once the deletion ends. The refusal comes before sync is
    /// touched, so the deletion's wait for the server stays. And a change
    /// of the keys under way refuses a deletion in turn.
    #[test]
    fn the_keys_stay_put_while_the_account_is_deleted() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _in_rt = rt.enter();
        let dir = tempfile::tempdir().unwrap();
        let b = Arc::new(Backend::new(
            dir.path().join("vault"),
            qn_engine_client::EngineClient::new(crate::backend::engine_path()),
            qn_core::KdfParams::insecure_fast(),
        ));
        b.create("pão de queijo às três da tarde").unwrap();
        let server = b.sync_enable("ws://127.0.0.1:9").unwrap().server.unwrap();
        let words = b
            .begin_master_rotation("pão de queijo às três da tarde")
            .unwrap();
        let phrase = words.join(" ");
        let frozen = Frozen::take(&b, Pin::Deleting).unwrap();
        assert_eq!(
            Frozen::take(&b, Pin::Deleting).err().map(|m| m.code),
            Some("account_delete_busy")
        );
        let (tx, _rx) = tokio::sync::oneshot::channel();
        b.await_deletion(&server, tx).unwrap();
        let err = b.confirm_master_rotation(&phrase).unwrap_err();
        assert_eq!(err.code, "account_delete_in_progress");
        assert!(
            b.deletion_awaited(),
            "the refused change left the deletion's wait alone"
        );
        // Joining new keys is refused the same way, before the server is
        // asked for their header.
        let err = rt
            .block_on(b.relink_device(&phrase, "pão de queijo às três da tarde"))
            .unwrap_err();
        assert_eq!(err.code, "account_delete_in_progress");
        assert!(b.deletion_awaited());
        drop(frozen);
        let changing = Frozen::take(&b, Pin::ChangingKeys).unwrap();
        assert_eq!(
            Frozen::take(&b, Pin::Deleting).err().map(|m| m.code),
            Some("account_delete_keys_changing")
        );
        drop(changing);
        b.confirm_master_rotation(&phrase).unwrap();
    }

    #[test]
    fn the_receipt_reads_its_moment_in_utc() {
        assert_eq!(utc_text(0), "1970-01-01 00:00:00 UTC");
        // 2026-12-21 04:33:05.250 UTC.
        assert_eq!(utc_text(1_797_827_585_250), "2026-12-21 04:33:05 UTC");
    }
}
