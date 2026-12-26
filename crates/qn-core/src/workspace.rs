use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use qn_crypto::{
    CryptoError, Identity, KdfParams, MasterKey, NoteKey, PublicIdentity, RecoveryPhrase, Vault,
    VaultHeader, WrappedNoteKey,
};
use qn_store::{Folder, Guarded, NoteKind, NoteRow, Store};
use serde::Serialize;

use crate::folder_style;
use crate::manifest::{Manifest, ManifestFolder, ManifestNote, sane_parents};
use crate::{CoreError, NoteDoc, Result, TextEdit, new_id, now_ms};

pub(crate) const HEADER_FILE: &str = "vault.json";
pub(crate) const DB_FILE: &str = "notes.db";
/// The encrypted scratch disk's folder, inside the vault folder.
pub(crate) const SCRATCH_DIR: &str = "rascunho";
/// Meta key of the id that marks this vault's scratch sessions.
pub(crate) const SCRATCH_OWNER: &str = "scratch_owner";

/// The id that marks this vault's scratch leftovers, kept in the vault
/// itself; made and saved the first time. An error says why the scratch
/// disk cannot open, and never stops the vault from opening.
fn scratch_owner(store: &Store) -> std::result::Result<[u8; 16], String> {
    match store.meta(SCRATCH_OWNER).map_err(|e| e.to_string())? {
        Some(v) if v.len() == 16 => Ok(v.try_into().expect("16 bytes")),
        _ => {
            let d: [u8; 16] = qn_crypto::random_bytes().map_err(|e| e.to_string())?;
            store
                .set_meta(SCRATCH_OWNER, &d)
                .map_err(|e| e.to_string())?;
            Ok(d)
        }
    }
}
/// Fold updates into a snapshot once a note has this many.
const COMPACT_AFTER: usize = 200;
#[cfg(test)]
pub(crate) const COMPACT_AFTER_FOR_TESTS: usize = COMPACT_AFTER;
/// Meta key: an entry left the manifest, and the values it held are still
/// in the history kept here, until a scrub forgets them (see
/// [`Workspace::maybe_compact_manifest`]). Written with the change, so a
/// crash before the scrub does not lose the debt.
pub(crate) const MANIFEST_SCRUB: &str = "manifest_scrub";
/// Meta key: the manifest's history was scrubbed here, and the server's
/// copy is owed the same (see `Workspace::manifest_fold_owed`). Its value
/// is a random token, so the answer to one fold does not clear a newer one.
pub(crate) const MANIFEST_FOLD: &str = "manifest_fold";
/// Meta key: a change of the manifest from another device was stored, and
/// making this device match it (the notes it erased, who has our notes,
/// the files) is still owed. Written with the change, so a projection that
/// fails is tried again by the next poll, not only by the next change.
pub(crate) const MANIFEST_PROJECT: &str = "manifest_project";
/// Meta key: this vault's manifest history was owed its first scrub. A
/// vault kept by a version before the scrub holds in its history every
/// value its entries were ever removed with; without this it would keep
/// them until the next removal. Set with the debt, on the first opening.
pub(crate) const MANIFEST_SCRUBBED: &str = "manifest_scrubbed";
const EXCERPT_CHARS: usize = 160;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteSummary {
    pub id: String,
    pub folder_id: Option<String>,
    pub kind: &'static str,
    pub title: String,
    pub excerpt: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub trashed: bool,
    /// The person marked this note sensitive (phase 20, deliverable 8b).
    pub sensitive: bool,
    /// Guarded: marked itself or in a marked folder at any depth. A guarded
    /// note's summary carries no excerpt, so the list never shows its text,
    /// and it opens only after the password is asked again.
    pub guarded: bool,
}

impl From<NoteRow> for NoteSummary {
    fn from(r: NoteRow) -> Self {
        Self {
            id: r.id,
            folder_id: r.folder_id,
            kind: r.kind.as_str(),
            title: r.title,
            // The one place a row becomes what the window lists: a guarded
            // note's text stops here.
            excerpt: if r.guarded { String::new() } else { r.excerpt },
            pinned: r.pinned,
            created_at: r.created_at,
            updated_at: r.updated_at,
            trashed: r.trashed_at.is_some(),
            sensitive: r.sensitive,
            guarded: r.guarded,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteContent {
    pub note: NoteSummary,
    pub body: String,
    /// The version of `body`, handed back with edits made on it.
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub note: NoteSummary,
    pub snippet: String,
    /// Found by meaning only: none of the typed words is in the note (nor
    /// in its PDFs, when the snippet comes from one).
    pub meaning: bool,
    /// The page of the note's PDF the snippet comes from, when it comes
    /// from a PDF and not from the note's own text.
    pub page: Option<u32>,
    /// The note's image that matched by meaning, when the snippet is its
    /// name (phase 20, deliverable 3c): the list shows its thumbnail.
    pub image: Option<String>,
    /// What matched by meaning is a figure printed on `page` of the note's
    /// PDF, whose name is the snippet (phase 20, deliverable 3d).
    pub figure: bool,
}

/// An unlocked vault. Dropping it wipes the keys from memory.
pub struct Workspace {
    pub(crate) dir: PathBuf,
    pub(crate) header: VaultHeader,
    pub(crate) mk: MasterKey,
    pub(crate) identity: Identity,
    pub(crate) store: Store,
    pub(crate) peer: u64,
    pub(crate) docs: HashMap<String, NoteDoc>,
    pub(crate) manifest: Manifest,
    /// The manifest in memory may hold a change that was never stored,
    /// and reading it again from the store failed too. No change is made
    /// until it has been read again.
    pub(crate) manifest_stale: bool,
    /// Notes whose change was stored but whose title, excerpt and search
    /// text could not be made again. The next save of the note remakes
    /// them, even one with nothing new to store (the same cell typed
    /// again), so a stored answer is never left out of the search.
    pub(crate) summaries_owed: HashSet<String>,
    /// Matrices whose search text could not be remade after a mark changed
    /// (phase 20, 8b2b3): their old text may hold a guarded article's
    /// cells, so every search and question passes them over, even when
    /// taking that text out of the store failed too, until a summary of
    /// theirs is made again. Kept in memory only: the next open checks
    /// the matrices again before any search (`matrices_follow_guards`).
    pub(crate) search_withheld: HashSet<String>,
    /// Makes the next reading of the manifest from the store fail.
    #[cfg(test)]
    pub(crate) fail_manifest_reload: bool,
    /// Makes storing the next manifest change from elsewhere fail.
    #[cfg(test)]
    pub(crate) fail_manifest_store: bool,
    /// Makes listing the conversations fail.
    #[cfg(test)]
    pub(crate) fail_chat_list: bool,
    /// Makes the next rewrite of a conversation that forgets a deleted
    /// note fail.
    #[cfg(test)]
    pub(crate) fail_chat_forget: bool,
    /// Makes the next remaking of a note's title and excerpt fail.
    #[cfg(test)]
    pub(crate) fail_summarize: bool,
    /// Makes the next remaking of this one note's title and excerpt fail,
    /// leaving every other note's alone.
    #[cfg(test)]
    pub(crate) fail_summarize_of: Option<String>,
    /// Makes every write of the owed-titles list fail (with the change it
    /// goes with, when the two are written together), until turned off.
    #[cfg(test)]
    pub(crate) fail_owed_writes: bool,
    /// Makes the next taking of a note's text out of the search fail.
    #[cfg(test)]
    pub(crate) fail_unindex: bool,
    /// Makes the next read of a memory forgotten on another device fail.
    #[cfg(test)]
    pub(crate) fail_fact_read: bool,
    /// Makes the next save of the shares owed to new identities fail.
    #[cfg(test)]
    pub(crate) fail_handovers_store: bool,
    /// Makes the next reading of a PDF's details fail as if the isolated
    /// reader had failed.
    #[cfg(test)]
    pub(crate) fail_pdf_reader: bool,
    /// Makes the next reading of a note (its summary, its comments) after
    /// a kept write fail, as a store hiccup between the write and the read
    /// would.
    #[cfg(test)]
    pub(crate) fail_kept_reread: bool,
    /// Makes the next move of a note to the trash fail.
    #[cfg(test)]
    pub(crate) fail_trash: bool,
    /// How many of the next trash marks the manifest refuses, after the
    /// note's row took each, as failed writes of the manifest's copy would.
    #[cfg(test)]
    pub(crate) fail_trash_mirror: u8,
    /// Passage vectors kept in memory after the first semantic search.
    pub(crate) vectors: Option<crate::semantic::VectorCache>,
    /// Image vectors kept in memory after the first search that reads
    /// images (phase 20, deliverable 3c).
    pub(crate) image_vectors: Option<crate::image_search::ImageCache>,
    /// Figure vectors of the PDFs kept in memory after the first search
    /// that reads images (phase 20, deliverable 3d).
    pub(crate) figure_vectors: Option<crate::figure_search::FigureCache>,
    /// A key arrived outside the sync session (an accepted invite): the
    /// next poll follows parked notes again, since one may wait on it.
    pub(crate) unpark_wanted: bool,
    /// Notes whose log is read again from the start on the next poll:
    /// older keys for them came in with an invite.
    pub(crate) reread_wanted: std::collections::HashSet<qn_sync_proto::DocId>,
    /// Notes whose scrub failed in this session, each with the pass of
    /// its last failure: the next passes try the others first, then the
    /// failed ones from the longest ago, so a few notes that keep failing
    /// never hold back the cleanup of the rest, nor of one another (see
    /// [`Workspace::settle_note_scrubs`]).
    pub(crate) scrub_failed: std::collections::HashMap<String, u64>,
    /// Files kept from before a change of keys whose PDF the isolated
    /// reader failed on in this session. The carry skips them until the
    /// vault is opened again: a file that keeps failing would otherwise
    /// hold the vault for up to the reader's full time on every poll. Their
    /// pieces stay, so the next session tries again.
    pub(crate) carry_unread: std::collections::HashSet<String>,
    /// The encrypted scratch disk: any file the app needs on disk for a
    /// while goes here, never in clear. Wiped when the vault locks. If it
    /// could not open, the reason, kept for whoever asks for it: the vault
    /// itself opens all the same, and nothing falls back to clear files.
    rascunho: std::result::Result<qn_disco::Disco, String>,
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// The oldest header generation whose 24 words were typed back, which proved
/// the paper they are on; [`NEVER_CHECKED`] from the vault's making until
/// then. A header older than it (a power cut may bring back the one from
/// before the words were changed) has words nobody proved. Vaults from
/// before this was kept have none, and are not asked.
const WORDS_CHECKED_FROM: &str = "words_checked_from";
const NEVER_CHECKED: u64 = u64::MAX;

/// Whether the person opening the vault has just typed its 24 words.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Words {
    Typed,
    NotTyped,
}

/// Extra writes for a note change's transaction (see
/// `Workspace::after_change_kept_with`).
pub(crate) type StoreHook<'a> = dyn Fn(&qn_store::Store) -> qn_store::Result<()> + 'a;

impl Workspace {
    /// The encrypted scratch disk of this session. Files written there are
    /// sealed under a key that lives only in memory and dies with the
    /// session; the folder is wiped when the vault locks and again when it
    /// opens, after a crash. Fails, with the reason, if the disk could
    /// not open with the vault.
    pub fn rascunho(&self) -> Result<&qn_disco::Disco> {
        self.rascunho
            .as_ref()
            .map_err(|e| CoreError::ScratchUnavailable(e.clone()))
    }

    /// Whether `dir` already holds a vault (its header file).
    pub fn exists(dir: &Path) -> bool {
        dir.join(HEADER_FILE).is_file()
    }

    /// Creates a new vault in `dir`. Show the returned phrase to the user
    /// once; it is the only way back in without the password.
    pub fn create(dir: &Path, password: &str, kdf: KdfParams) -> Result<(Self, RecoveryPhrase)> {
        if Self::exists(dir) {
            return Err(CoreError::VaultExists);
        }
        crate::password::require_strong(password)?;
        std::fs::create_dir_all(dir)?;
        let (header, mk, phrase) = Vault::create(password, kdf)?;
        write_header(dir, &header)?;
        let ws = Self::open(dir, header, mk, Words::NotTyped)?;
        Ok((ws, phrase))
    }

    /// Sets this device up as another device of an existing account: the
    /// header came from the server (see [`Workspace::link_lookup`]), the
    /// phrase opens it, and `password` becomes this device's password.
    /// Folders and notes arrive with the first sync.
    pub fn link(
        dir: &Path,
        header: VaultHeader,
        phrase: &str,
        password: &str,
        kdf: KdfParams,
    ) -> Result<Self> {
        if Self::exists(dir) {
            return Err(CoreError::VaultExists);
        }
        crate::password::require_strong(password)?;
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let mk = Vault::recover(&header, &phrase, 0).map_err(|e| match e {
            CryptoError::Decrypt => CoreError::WrongRecoveryPhrase,
            other => other.into(),
        })?;
        std::fs::create_dir_all(dir)?;
        write_header(dir, &header)?;
        let mut ws = Self::open(dir, header, mk, Words::Typed)?;
        ws.set_password(password, kdf)?;
        Ok(ws)
    }

    /// Opens the vault. Wrong passwords count toward a wait (see
    /// [`crate::wait_after`]); while it runs, every try fails with
    /// [`CoreError::TooManyAttempts`] without deriving a key.
    pub fn unlock(dir: &Path, password: &str) -> Result<Self> {
        let header = read_header(dir)?;
        let _turn = crate::guard::turn();
        crate::guard::check(dir)?;
        let mk = crate::guard::guess(
            dir,
            Vault::unlock(&header, password, 0),
            CoreError::WrongPassword,
        )?;
        // A change of keys may have stopped half way (finding 8): the same
        // password opens its new header too.
        let s = crate::rotation::settle(dir, header, mk, |next| Vault::unlock(next, password, 0))?;
        Self::open(dir, s.header, s.mk, Words::NotTyped)
    }

    /// Opens the vault with the recovery phrase and sets a new password.
    /// Wrong phrases count toward the same wait as wrong passwords.
    pub fn recover(dir: &Path, phrase: &str, new_password: &str, kdf: KdfParams) -> Result<Self> {
        let (header, next) = crate::rotation::header_and_next(dir)?;
        crate::password::require_strong(new_password)?;
        // A phrase that does not parse (a typo, a word off the list) tells
        // nothing about the vault, so it does not count as a guess.
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let _turn = crate::guard::turn();
        crate::guard::check(dir)?;
        // The phrase may be the one that came with a change of keys that
        // stopped half way (finding 8): it opens only the new header.
        let settled = match Vault::recover(&header, &phrase, 0) {
            Ok(mk) => {
                crate::guard::succeeded(dir);
                crate::rotation::settle(dir, header, mk, |n| Vault::recover(n, &phrase, 0))?
            }
            Err(CryptoError::Decrypt) => match next.map(|n| (Vault::recover(&n, &phrase, 0), n)) {
                Some((Ok(new_mk), n)) => {
                    crate::guard::succeeded(dir);
                    crate::rotation::settle_from_next(dir, n, new_mk)?
                }
                Some((Err(CryptoError::Decrypt), _)) | None => {
                    crate::guard::failed(dir);
                    return Err(CoreError::WrongRecoveryPhrase);
                }
                Some((Err(other), _)) => return Err(other.into()),
            },
            Err(other) => return Err(other.into()),
        };
        let mut ws = Self::open(dir, settled.header, settled.mk, Words::Typed)?;
        ws.set_password(new_password, kdf)?;
        Ok(ws)
    }

    /// Opens the vault once its Master Key is known: the encrypted database,
    /// the rollback check against the newest header generation seen here, this
    /// device's peer id, the identity, the manifest and the scratch disk (which
    /// may fail without locking the notes away).
    ///
    /// `words` says whether the 24 words brought the person here. Without
    /// them, the first opening of a vault's database marks them as still to
    /// be checked, before anything else is kept in it: a vault whose making
    /// was cut at any point asks for them at the next unlock. A header this
    /// refuses changes nothing about them.
    pub(crate) fn open(
        dir: &Path,
        header: VaultHeader,
        mk: MasterKey,
        words: Words,
    ) -> Result<Self> {
        let store = Store::open(&dir.join(DB_FILE), &mk.database_key())?;
        // Rollback guard: the database (encrypted, local) remembers the
        // newest header generation this device has seen.
        let seen = store.meta("seen_generation")?;
        let first_opening = seen.is_none();
        let seen = seen
            .and_then(|v| v.try_into().ok())
            .map(u64::from_be_bytes)
            .unwrap_or(0);
        if header.generation < seen {
            return Err(CoreError::StaleVault);
        }
        let checked_from = match words {
            Words::Typed => Some(header.generation),
            // What a link cut right here had already kept stays.
            Words::NotTyped if first_opening && store.meta(WORDS_CHECKED_FROM)?.is_none() => {
                Some(NEVER_CHECKED)
            }
            Words::NotTyped => None,
        };
        if let Some(from) = checked_from {
            store.set_meta(WORDS_CHECKED_FROM, &from.to_be_bytes())?;
        }
        store.set_meta("seen_generation", &header.generation.to_be_bytes())?;
        let peer = match store.meta("peer_id")? {
            Some(v) if v.len() == 8 => u64::from_be_bytes(v.try_into().expect("8 bytes")),
            _ => {
                let p = u64::from_be_bytes(qn_crypto::random_bytes()?);
                store.set_meta("peer_id", &p.to_be_bytes())?;
                p
            }
        };
        let identity = Identity::from_master(&mk);
        let manifest = stored_manifest(&store, peer)?;
        // A scratch folder that cannot open (a leftover that will not go, a
        // folder planted as a link) must not lock you out of your notes.
        // The scratch disk wipes leftovers only of the vault this id names,
        // kept inside the vault itself.
        // Reading or saving that id is part of the same step: if it fails,
        // the scratch disk is unavailable for this session, and the notes
        // still open. A new id is only used once the store has kept it.
        let rascunho = scratch_owner(&store).and_then(|dono| {
            qn_disco::Disco::abrir(&dir.join(SCRATCH_DIR), &dono).map_err(|e| e.to_string())
        });
        let mut ws = Self {
            dir: dir.to_owned(),
            header,
            mk,
            identity,
            store,
            peer,
            docs: HashMap::new(),
            manifest,
            manifest_stale: false,
            summaries_owed: HashSet::new(),
            search_withheld: HashSet::new(),
            #[cfg(test)]
            fail_manifest_reload: false,
            #[cfg(test)]
            fail_manifest_store: false,
            #[cfg(test)]
            fail_chat_list: false,
            #[cfg(test)]
            fail_chat_forget: false,
            #[cfg(test)]
            fail_summarize: false,
            #[cfg(test)]
            fail_summarize_of: None,
            #[cfg(test)]
            fail_owed_writes: false,
            #[cfg(test)]
            fail_unindex: false,
            #[cfg(test)]
            fail_fact_read: false,
            #[cfg(test)]
            fail_handovers_store: false,
            #[cfg(test)]
            fail_pdf_reader: false,
            #[cfg(test)]
            fail_kept_reread: false,
            #[cfg(test)]
            fail_trash: false,
            #[cfg(test)]
            fail_trash_mirror: 0,
            vectors: None,
            image_vectors: None,
            figure_vectors: None,
            unpark_wanted: false,
            reread_wanted: Default::default(),
            scrub_failed: Default::default(),
            carry_unread: Default::default(),
            rascunho,
        };
        if ws.store.meta("manifest_backfilled")?.is_none() {
            // Vaults from before sync: list what is already here, once.
            ws.write_manifest(|ws, m| {
                for f in ws.store.folders()? {
                    m.put_folder(&manifest_folder(&f))?;
                }
                for id in ws.store.all_note_ids()? {
                    m.put_note(&ws.manifest_note(&id)?)?;
                }
                Ok(())
            })?;
            ws.store.set_meta("manifest_backfilled", b"1")?;
        }
        if ws.store.meta("attachments_backfilled")?.is_none() {
            // Files kept before they travelled: list them, once, so the
            // account's other devices get them too.
            ws.write_manifest(|ws, m| {
                for row in ws.store.all_attachments()? {
                    if m.attachment(&row.id).is_none() {
                        m.put_attachment(&ws.manifest_attachment(&row)?)?;
                    }
                }
                Ok(())
            })?;
            ws.store.set_meta("attachments_backfilled", b"1")?;
        }
        ws.backfill_text_hashes()?;
        ws.backfill_board_index()?;
        ws.backfill_links()?;
        ws.settle_owed_summaries();
        // A row an older version kept as a text note is set right here,
        // not only when the manifest next changes.
        ws.retype_from_manifest()?;
        ws.marks_from_manifest()?;
        // A matrix indexed by an older version, or before a mark copied
        // from the manifest just above, stops being found by a guarded
        // article's cells (phase 20, 8b2b3).
        ws.matrices_follow_guards();
        ws.drop_unlisted_memories();
        // A scrub owed from last time (one that failed or was cut short),
        // one the stored history needs (it held a scrubbed and a whole copy
        // of the same changes), or the first one a vault from an older
        // version is owed, is done now rather than at the next change. A
        // failure stays owed and never keeps the vault shut.
        let first = matches!(ws.store.meta(MANIFEST_SCRUBBED), Ok(None));
        let removed = ws.manifest.take_removed() || first;
        if removed {
            let _ = ws.store.transaction(|st| {
                st.set_meta(MANIFEST_SCRUB, b"1")?;
                st.set_meta(MANIFEST_SCRUBBED, b"1")
            });
        }
        let _ = ws.maybe_compact_manifest(removed);
        // Conversations that still owe forgetting a deleted note (a crash
        // or a failed write the last time): the debt is kept until paid.
        // Then the notes still owed forgetting their earlier versions, a
        // few at a time (every note, once, in a vault from before the scrub).
        ws.settle_chat_forgets_or_say();
        Ok(ws)
    }

    /// Changes the password. The current one is asked again even though the
    /// vault is open: someone at a computer left unlocked must not be able
    /// to lock its owner out (ASVS 2.1.6). Wrong answers count toward the
    /// same wait as at the door.
    pub fn change_password(
        &mut self,
        current_password: &str,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<()> {
        crate::password::require_strong(new_password)?;
        let _turn = crate::guard::turn();
        crate::guard::check(&self.dir)?;
        // Ask the header on disk, not the copy this handle loaded: another
        // handle on the same folder may have changed the password since.
        let header = self.current_header()?;
        crate::guard::guess(
            &self.dir,
            Vault::unlock(&header, current_password, 0),
            CoreError::WrongPassword,
        )?;
        self.header = header;
        self.set_password(new_password, kdf)
    }

    /// The header as it is on disk now, so that a new one is built on top
    /// of it and never undoes a change another handle made (a password, a
    /// phrase). Refuses a file from another vault or an older generation.
    /// Callers that write hold `guard::turn()`, so nothing in this process
    /// writes between this read and their write.
    pub(crate) fn current_header(&self) -> Result<VaultHeader> {
        header_since(&self.dir, &self.header)
    }

    /// Sets the password without asking for the current one: for recover
    /// and link, where the phrase already proved who is here.
    fn set_password(&mut self, new_password: &str, kdf: KdfParams) -> Result<()> {
        crate::password::require_strong(new_password)?;
        let base = self.current_header()?;
        let next = Vault::change_password(&base, &self.mk, new_password, kdf)?;
        let written = write_header(&self.dir, &next)?;
        self.header = next;
        self.remember_generation(written);
        Ok(())
    }

    /// Issues a new recovery phrase; the old one stops opening this vault.
    /// Asks for the current password, which has to be sealed again for the
    /// new header; wrong answers count toward the same wait as at the door.
    pub fn rotate_recovery(&mut self, current_password: &str) -> Result<RecoveryPhrase> {
        let _turn = crate::guard::turn();
        self.rotate_recovery_in_turn(current_password)
    }

    /// [`Workspace::rotate_recovery`] for a caller that already holds
    /// `guard::turn()`.
    fn rotate_recovery_in_turn(&mut self, current_password: &str) -> Result<RecoveryPhrase> {
        crate::guard::check(&self.dir)?;
        let base = self.current_header()?;
        let (next, phrase) = crate::guard::guess(
            &self.dir,
            Vault::rotate_recovery(&base, &self.mk, current_password),
            CoreError::WrongPassword,
        )?;
        let written = write_header(&self.dir, &next)?;
        self.header = next;
        self.remember_generation(written);
        Ok(phrase)
    }

    /// Whether the 24 words still have to be typed back from the paper (see
    /// [`Workspace::check_words`]): the vault was made, and the app closed
    /// before that was done, or a power cut brought back a header from
    /// before the words that were typed back. Asks the header on disk, not
    /// the copy this handle loaded: another handle may have changed the
    /// words and checked them since.
    pub fn words_unchecked(&self) -> Result<bool> {
        let Some(from) = self.store.meta(WORDS_CHECKED_FROM)? else {
            return Ok(false);
        };
        let from = from.try_into().map_or(NEVER_CHECKED, u64::from_be_bytes);
        Ok(self.current_header()?.generation < from)
    }

    /// Takes the 24 words typed back and, when they open this vault, stops
    /// asking for them. Wrong ones count toward the same wait as at the
    /// door; ones that are not a phrase at all (a typo) do not.
    pub fn check_words(&mut self, phrase: &str) -> Result<()> {
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let _turn = crate::guard::turn();
        crate::guard::check(&self.dir)?;
        let header = self.current_header()?;
        crate::guard::guess(
            &self.dir,
            Vault::recover(&header, &phrase, 0),
            CoreError::WrongRecoveryPhrase,
        )?;
        self.header = header;
        // Kept as a generation, not as a plain "checked": the header that
        // took these words may not be on disk for good yet.
        Ok(self
            .store
            .set_meta(WORDS_CHECKED_FROM, &self.header.generation.to_be_bytes())?)
    }

    /// New 24 words for a vault whose first ones were never checked: they
    /// are not kept anywhere, so they cannot be shown again. The new ones
    /// have to be typed back too. Refused once the words were checked, and
    /// on a vault that ever synced, whose other devices would keep the old
    /// ones.
    pub fn replace_unchecked_words(&mut self, current_password: &str) -> Result<RecoveryPhrase> {
        // Held from the question to the answer, so the words are not checked
        // through another handle in between.
        let _turn = crate::guard::turn();
        if !self.words_unchecked()? || self.sync_server_ever()?.is_some() {
            return Err(CoreError::Invalid(
                "the 24 words of this vault are changed in the security settings".into(),
            ));
        }
        self.rotate_recovery_in_turn(current_password)
    }

    /// Raises the oldest header this vault will open to the one just
    /// written, but only once the folder confirmed the write. A header that
    /// may still go back to the old one after a power cut leaves the floor
    /// where it was: the new header is in use now, and the old one is still
    /// accepted if the system brings it back, so you are never locked out.
    /// The next unlock raises the floor from whichever header is on disk.
    ///
    /// Runs after the new header is on disk and in `self.header`, and
    /// cannot fail: by then the change has happened (the new password is
    /// the one that opens, the old phrase no longer does), so an error here
    /// would tell the caller it did not, and a new recovery phrase would be
    /// lost before anyone saw it. A floor that could not be saved is treated
    /// like an unconfirmed write: it stays where it was until the next
    /// unlock raises it.
    pub(crate) fn remember_generation(&self, written: Written) {
        if written == Written::Durable {
            // Same outcome as `Written::Unconfirmed` if the save fails, but
            // said in the log, so a database that keeps failing is noticed.
            if let Err(e) = self
                .store
                .set_meta("seen_generation", &self.header.generation.to_be_bytes())
            {
                eprintln!(
                    "Quark Notes: could not save the oldest vault header to accept ({e}); \
                     the next unlock will save it"
                );
            }
        }
    }

    /// The public half of this vault's identity.
    pub fn public_identity(&self) -> PublicIdentity {
        self.identity.public()
    }

    /// The vault header as it is on disk.
    pub fn header(&self) -> &VaultHeader {
        &self.header
    }

    // ---------------------------------------------------------------- folders

    /// Every folder, in the order the store keeps them.
    pub fn folders(&self) -> Result<Vec<Folder>> {
        Ok(self.store.folders()?)
    }

    /// A new folder, at the end of the list, inside `parent_id` when given.
    pub fn create_folder(&mut self, name: &str, parent_id: Option<&str>) -> Result<Folder> {
        let name = clean_name(name)?;
        if let Some(p) = parent_id {
            self.require_folder(p)?;
        }
        let sort = self.store.folders()?.len() as i64;
        let f = Folder {
            id: new_id(),
            parent_id: parent_id.map(Into::into),
            name,
            sort,
            icon: None,
            color: None,
            sensitive: false,
        };
        self.save_folder(&f, None)?;
        Ok(f)
    }

    /// Renames a folder, after the same checks as a new name.
    pub fn rename_folder(&mut self, id: &str, name: &str) -> Result<Folder> {
        let before = self.require_folder(id)?;
        let mut f = before.clone();
        f.name = clean_name(name)?;
        self.save_folder(&f, Some(&before))?;
        Ok(f)
    }

    /// Sets a folder's icon and color (`None` takes either off). Both are
    /// checked here, so a folder never stores something the window cannot
    /// draw; they travel to the other devices in the manifest.
    pub fn set_folder_style(
        &mut self,
        id: &str,
        icon: Option<&str>,
        color: Option<&str>,
    ) -> Result<Folder> {
        let before = self.require_folder(id)?;
        let mut f = before.clone();
        if let Some(i) = icon
            && !folder_style::valid_icon(i)
        {
            return Err(CoreError::Invalid(format!("not a folder icon: {i:?}")));
        }
        if let Some(c) = color
            && !folder_style::valid_color(c)
        {
            return Err(CoreError::Invalid(format!("not a folder color: {c:?}")));
        }
        f.icon = icon.map(Into::into);
        f.color = color.map(str::to_ascii_lowercase);
        self.save_folder(&f, Some(&before))?;
        Ok(f)
    }

    /// Moves a folder under another (or to the root). Refuses cycles.
    /// The app has no way to move a folder yet; this stays, tested, for when
    /// the sidebar lets folders be dragged.
    pub fn move_folder(&mut self, id: &str, parent_id: Option<&str>) -> Result<Folder> {
        let before = self.require_folder(id)?;
        let mut f = before.clone();
        if let Some(p) = parent_id {
            let all = self.store.folders()?;
            let mut cursor = Some(p.to_owned());
            while let Some(c) = cursor {
                if c == id {
                    return Err(CoreError::Invalid(
                        "a folder cannot go inside itself".into(),
                    ));
                }
                cursor = all
                    .iter()
                    .find(|x| x.id == c)
                    .and_then(|x| x.parent_id.clone());
            }
            self.require_folder(p)?;
        }
        f.parent_id = parent_id.map(Into::into);
        self.save_folder(&f, Some(&before))?;
        Ok(f)
    }

    /// Deletes a folder. Its notes go to the root and its sub-folders move
    /// up, here and (through the manifest) on the other devices.
    pub fn delete_folder(&mut self, id: &str) -> Result<()> {
        let children: Vec<String> = self
            .store
            .folders()?
            .into_iter()
            .filter(|f| f.parent_id.as_deref() == Some(id))
            .map(|f| f.id)
            .collect();
        let notes: Vec<String> = self
            .store
            .all_note_ids()?
            .into_iter()
            .filter(|n| {
                self.store
                    .note(n)
                    .map(|r| r.folder_id.as_deref() == Some(id))
                    .unwrap_or(false)
            })
            .collect();
        let guarded = self.store.guarded_folders()?.contains(id);
        self.store.delete_folder(id)?;
        self.write_manifest(|ws, m| {
            if guarded {
                m.mark_guarded_gone(id)?;
            }
            for f in ws.store.folders()? {
                if children.contains(&f.id) {
                    m.put_folder(&manifest_folder(&f))?;
                }
            }
            for n in &notes {
                m.put_note(&ws.manifest_note(n)?)?;
            }
            m.remove_folder(id)
        })
    }

    /// Writes a folder to the store and then to the manifest. When the
    /// manifest cannot take it, the store goes back to `before` (a new
    /// folder is taken out), so this device never keeps a folder, a name,
    /// a place or a style the other devices will not hear of.
    pub(crate) fn save_folder(&mut self, f: &Folder, before: Option<&Folder>) -> Result<()> {
        self.store.put_folder(f)?;
        if let Err(e) = self.write_manifest(|_, m| m.put_folder(&manifest_folder(f))) {
            // The manifest's error is the one that matters; if the store
            // cannot go back either, the next sync reads the manifest again.
            let _ = match before {
                Some(b) => self.store.put_folder(b),
                None => self.store.delete_folder(&f.id),
            };
            return Err(e);
        }
        // A mark set or taken off, or a folder moved, guards or opens the
        // notes inside: the matrices citing them follow (phase 20, 8b2b3).
        if before.is_some_and(|b| b.sensitive != f.sensitive || b.parent_id != f.parent_id) {
            self.matrices_follow_guards();
        }
        Ok(())
    }

    /// Puts back a folder another device of the account had, under its own
    /// id (`sync/carry.rs`): two devices bringing it back write the same
    /// folder. A name the manifest held that is no longer a fit name still
    /// brings the folder back, under a plain one.
    pub(crate) fn recreate_folder(
        &mut self,
        f: &ManifestFolder,
        parent: Option<&str>,
    ) -> Result<()> {
        let folder = Folder {
            id: f.id.clone(),
            parent_id: parent.map(Into::into),
            name: clean_name(&f.name).unwrap_or_else(|_| "…".into()),
            sort: f.sort,
            icon: f.icon.clone(),
            color: f.color.clone(),
            sensitive: f.sensitive,
        };
        self.save_folder(&folder, None)
    }

    /// Lets the scratch disk go before the handle is opened again on
    /// another database (`sync/carry.rs`), so the two never hold it at once.
    pub(crate) fn close_scratch(&mut self) {
        self.rascunho = Err("the vault is being opened again".into());
    }

    /// The folder with this id, or [`CoreError::NotFound`].
    pub(crate) fn require_folder(&self, id: &str) -> Result<Folder> {
        self.store
            .folders()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| CoreError::NotFound(format!("folder {id}")))
    }

    // ------------------------------------------------------------------ notes

    /// A new empty note of `kind`, listed in the manifest too; if the manifest
    /// cannot take it, the note is taken out again.
    pub fn create_note(&mut self, folder_id: Option<&str>, kind: NoteKind) -> Result<NoteSummary> {
        let row = self.make_note(folder_id, kind)?;
        // A note the manifest never heard of would stay on this device
        // only, so when the manifest cannot take it, it is taken out.
        if let Err(e) = self.mirror_note(&row.id) {
            self.drop_unlisted(&row.id);
            return Err(e);
        }
        Ok(row.into())
    }

    /// A new text note in `folder_id` that starts with `text`, written and
    /// listed in the manifest as one step: if either fails, the note is
    /// taken out again, so no empty or unlisted note is left behind. Used
    /// by the `[[` link that makes its note and by the dictation shortcut,
    /// which keeps what was said in a note of its own.
    pub fn create_text_note(&mut self, folder_id: Option<&str>, text: &str) -> Result<NoteSummary> {
        let row = self.make_note(folder_id, NoteKind::Doc)?;
        let made = self
            .set_note_text(&row.id, text)
            .and_then(|summary| self.mirror_note(&row.id).map(|()| summary));
        if made.is_err() {
            self.drop_unlisted(&row.id);
        }
        made
    }

    /// Makes a note on this device only: its row, its key and an empty
    /// document. Until the manifest lists it, [`Self::drop_unlisted`]
    /// takes it out again without touching the manifest.
    pub(crate) fn make_note(&mut self, folder_id: Option<&str>, kind: NoteKind) -> Result<NoteRow> {
        let key = NoteKey::generate()?;
        self.make_note_as(new_id(), key, now_ms(), folder_id, kind)
    }

    /// [`Self::make_note`] with the id, first key and creation time given:
    /// a note brought back after a change of keys keeps the id it had
    /// (`sync/carry.rs`).
    pub(crate) fn make_note_as(
        &mut self,
        id: String,
        key: NoteKey,
        created_at: i64,
        folder_id: Option<&str>,
        kind: NoteKind,
    ) -> Result<NoteRow> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let now = now_ms();
        // A note made in a guarded folder is guarded from its first moment,
        // so the summary handed back says so.
        let guarded = match folder_id {
            Some(f) => self.store.guarded_folders()?.contains(f),
            None => false,
        };
        let row = NoteRow {
            id: id.clone(),
            folder_id: folder_id.map(Into::into),
            kind,
            title: String::new(),
            excerpt: String::new(),
            pinned: false,
            created_at,
            updated_at: now,
            trashed_at: None,
            key_version: key.version,
            sensitive: false,
            guarded,
        };
        let wrapped = key.wrap(&self.mk, &id)?;
        let wrapped = serde_json::to_vec(&wrapped).map(|w| (wrapped.version, w))?;
        // A note made by this version takes only signed edits from its
        // first key on (see `edits.rs`).
        let made = self
            .store
            .put_note(&row)
            .and_then(|()| self.store.put_note_key(&id, wrapped.0, &wrapped.1))
            .map_err(CoreError::from)
            .and_then(|()| self.mark_new_note_signed(&id))
            .and_then(|()| NoteDoc::new(self.peer));
        match made {
            Ok(doc) => {
                self.docs.insert(id, doc);
                Ok(row)
            }
            Err(e) => {
                self.drop_unlisted(&id);
                Err(e)
            }
        }
    }

    /// Takes out a note the manifest does not list: its document, its
    /// vectors and its row (with its key and history). Best effort; what
    /// stays is wiped when the vault is next opened or synced.
    pub(crate) fn drop_unlisted(&mut self, id: &str) {
        self.docs.remove(id);
        self.forget_vectors(id);
        let _ = self.store.purge_note(id);
    }

    /// The notes outside the trash: all of them with `None`, the ones in no
    /// folder with `Some("")`, otherwise the ones in that folder.
    pub fn notes(&self, folder: Option<&str>) -> Result<Vec<NoteSummary>> {
        Ok(self
            .store
            .notes(folder)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    /// The notes in the trash.
    pub fn trashed(&self) -> Result<Vec<NoteSummary>> {
        Ok(self.store.trashed()?.into_iter().map(Into::into).collect())
    }

    /// Note `id`'s summary, read from its row alone. Unlike
    /// [`Workspace::read_note`] it never sets the note's text right, so it
    /// can be asked before the note's guard is checked (phase 20, 8b2):
    /// looking at an envelope's label, not opening it.
    pub fn note_info(&self, id: &str) -> Result<NoteSummary> {
        Ok(self.store.note(id)?.into())
    }

    /// A note's summary, its text and the version the editor sends back with
    /// its edits.
    ///
    /// A body that still holds a `\r` (written before line breaks were
    /// stored as `\n`, see [`crate::doc::plain_breaks`]) is set right first
    /// when we may change the note, so the editor and its comments count
    /// the same characters as the note.
    pub fn read_note(&mut self, id: &str) -> Result<NoteContent> {
        let old = self.doc(id)?.text();
        if old.contains('\r') && self.is_writable(id)? {
            self.set_note_text(id, &old)?;
        }
        // A suggestion accepted on two devices at once: one copy of its
        // words goes (see `crate::suggestions`). The editor reads the note
        // again whenever another device's change arrives, so here.
        self.drop_double_accepts(id)?;
        let row = self.store.note(id)?;
        let doc = self.doc(id)?;
        let (body, version) = (doc.text(), doc.version_token());
        Ok(NoteContent {
            note: row.into(),
            body,
            version,
        })
    }

    /// Applies editor edits, persists the CRDT update and refreshes the
    /// title, excerpt and search index. Returns the new summary.
    pub fn edit_note(&mut self, id: &str, edits: &[TextEdit]) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        let update = self.doc(id)?.apply_edits(edits)?;
        self.after_change(id, update)
    }

    /// Edits made while the editor showed the text at `base` (from
    /// [`NoteContent::version`] or a previous call). Other devices' changes
    /// since then are merged around them. Returns the summary and the
    /// version of the text the editor now shows.
    pub fn edit_note_at(
        &mut self,
        id: &str,
        base: &str,
        edits: &[TextEdit],
    ) -> Result<(NoteSummary, String)> {
        self.ensure_writable(id)?;
        let (update, seen) = self.doc(id)?.apply_edits_at(base, edits)?;
        Ok((self.after_change(id, update)?, seen))
    }

    /// Replaces the whole body (paste, import). Only the diff is stored.
    pub fn set_note_text(&mut self, id: &str, text: &str) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        let update = self.doc(id)?.set_text(text)?;
        self.after_change(id, update)
    }

    /// Every element of a note's element map, as `(id, json)`.
    pub fn canvas_elements(&mut self, id: &str) -> Result<Vec<(String, String)>> {
        Ok(self.doc(id)?.canvas_elements())
    }

    /// Writes one element (which must be valid JSON) to a note we may change.
    pub fn canvas_put(&mut self, id: &str, element_id: &str, json: &str) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        serde_json::from_str::<serde_json::Value>(json)?;
        let update = self.doc(id)?.canvas_put(element_id, json)?;
        self.after_change(id, update)
    }

    /// Writes one element and, when given, the whole body, as one stored
    /// change: a failure keeps neither.
    pub fn canvas_put_with_text(
        &mut self,
        id: &str,
        element_id: &str,
        json: &str,
        text: Option<&str>,
    ) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        serde_json::from_str::<serde_json::Value>(json)?;
        let update = self.doc(id)?.canvas_put_and_text(element_id, json, text)?;
        self.after_change(id, update)
    }

    /// Removes one element from a note we may change.
    pub fn canvas_remove(&mut self, id: &str, element_id: &str) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        let update = self.doc(id)?.canvas_remove(element_id)?;
        self.after_change(id, update)
    }

    /// Several element writes and removals as one stored change, after
    /// checking every element is valid JSON.
    pub fn canvas_apply(
        &mut self,
        id: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<NoteSummary> {
        let update = self.canvas_update(id, puts, removes)?;
        self.after_change(id, update)
    }

    /// The window's change to a drawing: [`Workspace::canvas_apply`] on a
    /// note that must be a drawing (kind canvas). The other kinds that keep
    /// elements (tables, mind maps, matrices, screenings…) change only
    /// through their typed operations, which check what each element may
    /// hold: a raw write from the window could otherwise put on a screening
    /// a count no import made, or on a matrix a model's reading no page
    /// backed. Checked before anything is written.
    ///
    /// Analogy: the whiteboard marker works on the whiteboard; the ledger
    /// next to it takes entries only from the clerk.
    pub fn drawing_apply(
        &mut self,
        id: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<NoteSummary> {
        self.ensure_kind(id, NoteKind::Canvas)?;
        self.canvas_apply(id, puts, removes)
    }

    /// The change `canvas_apply` stores, made in memory only: checks the
    /// note may be changed and every element is valid JSON, then writes
    /// them to the note's document. The caller stores it.
    pub(crate) fn canvas_update(
        &mut self,
        id: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<Option<Vec<u8>>> {
        self.ensure_writable(id)?;
        crate::keyed::check_json(puts)?;
        self.doc(id)?.canvas_apply(puts, removes)
    }

    /// Merges an update that arrived outside sync, refusing it on a
    /// read-only note. The app has no import of raw updates yet: the tests
    /// use it to bring in an edit made on another device without a server.
    pub fn import_update(&mut self, id: &str, update: &[u8]) -> Result<NoteSummary> {
        self.ensure_writable(id)?;
        let merged = self.doc(id)?.import(update)?;
        self.store
            .append_update(id, merged.as_deref().unwrap_or(update), false, None)?;
        self.refresh_summary(id)
    }

    /// Merges an update that came down from the sync server. Returns
    /// `false` if it was already here.
    pub(crate) fn import_remote(
        &mut self,
        id: &str,
        update: &[u8],
        update_id: [u8; 16],
    ) -> Result<bool> {
        if self.store.note(id).is_err() {
            return Ok(false);
        }
        // Merged here first: an update holding changes this note holds too,
        // scrubbed on one side only (a fold, see `crate::history`), is
        // stored by what it adds, as the merge returns it; stored as it
        // came, it would not load with the history here.
        let before = self.doc(id)?.version();
        let merged = self.doc(id)?.import(update)?;
        if merged.is_some() && self.doc(id)?.version() == before {
            // Changes all here already (an update delivered again after its
            // stored copy was folded away): nothing to keep, but the other
            // side forgot what the copy here may still hold.
            crate::history::owe_scrubs(&self.store, [id])?;
            return Ok(false);
        }
        // Kept with its scrub debt in one step: a crash in between must not
        // leave what the copy here should forget unowed.
        let kept = self.store.transaction(|st| {
            let kept = st.append_update(
                id,
                merged.as_deref().unwrap_or(update),
                true,
                Some(update_id),
            )?;
            if kept.is_some() && merged.is_some() {
                // The other side forgot what the copy here may still hold.
                crate::history::owe_scrubs(st, [id])?;
            }
            Ok(kept)
        });
        match kept {
            // Delivered again: here already, and merging it changed nothing.
            Ok(None) => return Ok(false),
            Ok(Some(_)) => {}
            Err(e) => {
                // Not stored: the copy in memory goes, so it is read again
                // from the store and the update is taken when it comes again.
                self.docs.remove(id);
                return Err(e.into());
            }
        }
        self.refresh_summary(id)?;
        Ok(true)
    }

    /// Moves a note to another folder, or out of any with `None`.
    pub fn rename_note_folder(&mut self, id: &str, folder_id: Option<&str>) -> Result<NoteSummary> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        self.change_note_row(id, |row| {
            row.folder_id = folder_id.map(Into::into);
            row.updated_at = now_ms();
        })
    }

    /// Pins a note to the top of its list, or unpins it.
    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> Result<NoteSummary> {
        self.change_note_row(id, |row| row.pinned = pinned)
    }

    /// Moves a note to the trash.
    pub fn trash_note(&mut self, id: &str) -> Result<NoteSummary> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_trash) {
            return Err(CoreError::Invalid("test: trash".into()));
        }
        self.change_note_row(id, |row| row.trashed_at = Some(now_ms()))
    }

    /// Sends note `id` to the trash; whether it is in the trash afterwards,
    /// here and in the manifest. A trash the manifest refuses is undone
    /// here (see [`Self::change_note_row`]); should even that fail, the
    /// row says "trash" while the manifest does not, so the manifest is
    /// told once more, and the note counts as trashed only if that works:
    /// otherwise the next projection of the manifest brings it back.
    pub(crate) fn trashed_everywhere(&mut self, id: &str) -> bool {
        if self.trash_note(id).is_ok() {
            return true;
        }
        self.store.note(id).is_ok_and(|r| r.trashed_at.is_some()) && self.mirror_note(id).is_ok()
    }

    /// Takes a note back out of the trash.
    pub fn restore_note(&mut self, id: &str) -> Result<NoteSummary> {
        self.change_note_row(id, |row| row.trashed_at = None)
    }

    /// Changes note `id`'s row with `change`, in the store and then in the
    /// manifest. When the manifest cannot take it, the store goes back to
    /// the row as it was, so this device never keeps a folder, a pin or a
    /// trash mark the other devices will not hear of (and that the next
    /// projection of the manifest would undo unseen). The manifest's error
    /// is the one given; if the store cannot go back either, that next
    /// projection puts the row back as the manifest has it.
    pub(crate) fn change_note_row(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut NoteRow),
    ) -> Result<NoteSummary> {
        let before = self.store.note(id)?;
        let mut row = before.clone();
        change(&mut row);
        self.store.put_note(&row)?;
        if let Err(e) = self.mirror_note(id) {
            let _ = self.store.put_note(&before);
            return Err(e);
        }
        // Read back: a new folder or mark changes the guard, which only a
        // read works out. The change is made either way, so a read that
        // fails hands back the row as written, counted as guarded when it
        // may be (a mark, or any folder), so its excerpt stays out.
        let after = self.store.note(id).unwrap_or_else(|_| {
            row.guarded |= row.sensitive || row.folder_id.is_some();
            row
        });
        // A guard that came or went changes what a matrix citing the note
        // may be found by (phase 20, 8b2b3).
        if after.guarded != before.guarded {
            self.matrices_follow_guards();
        }
        Ok(after.into())
    }

    /// Deletes a note for good. Only notes already in the trash.
    pub fn purge_note(&mut self, id: &str) -> Result<()> {
        let row = self.store.note(id)?;
        if row.trashed_at.is_none() {
            return Err(CoreError::Invalid(
                "move the note to the trash first".into(),
            ));
        }
        self.erase_note(id)
    }

    /// Whether nothing was ever put in note `id`: no change in its document
    /// (its text, elements, cover and comments all live there), no file, no
    /// task, no pin and no sensitive mark, its own or its folder's (taking away a
    /// guarded note is written in the access log, and this is not). A note typed
    /// in and emptied again, or one shared with us, is not untouched.
    fn is_untouched(&mut self, id: &str) -> Result<bool> {
        let row = self.store.note(id)?;
        if !row.kind.is_note()
            || row.trashed_at.is_some()
            || row.pinned
            || row.guarded
            || self.store.shared_access(id)?.is_some()
            || !self.doc(id)?.version().is_empty()
        {
            return Ok(false);
        }
        if self.manifest_stale {
            self.reload_manifest()?;
        }
        // The store and the manifest are both asked: each may know of a file
        // or a person before the other does.
        Ok(self.store.attachments(id)?.is_empty()
            && self.manifest.attachments().iter().all(|a| a.note != id)
            && self.members(id)?.is_empty()
            && self.manifest.members().iter().all(|m| m.note != id)
            && !self.has_task_of(id)?)
    }

    /// Takes away a new note the person left without putting anything in it;
    /// whether it did ([`Self::is_untouched`] says no to any other note).
    /// `made_in` is the folder it was made in: one put elsewhere since, even
    /// blank, was meant to stay.
    ///
    /// In a vault that never synced, the note goes for good: there is nothing
    /// in it to keep. With sync, another device may already have written in
    /// it and not reached us yet, so it goes to the trash, where those words
    /// can still be found.
    pub fn discard_untouched(&mut self, id: &str, made_in: Option<&str>) -> Result<bool> {
        if self.store.note(id)?.folder_id.as_deref() != made_in || !self.is_untouched(id)? {
            return Ok(false);
        }
        if self.sync_server_ever()?.is_some() {
            self.trash_note(id)?;
        } else {
            self.erase_note(id)?;
        }
        Ok(true)
    }

    /// Erases a note for good, here and (through the manifest) on the
    /// account's other devices, without the trash step.
    ///
    /// The manifest goes first: if writing it fails, the note is still
    /// here and the erase can be tried again; if purging fails after it,
    /// the removal already reaches the other devices and the next try (or
    /// the next projection of the manifest) finishes it here.
    ///
    /// On the server, the note's document (when it is ours: a note shared
    /// with us belongs to its owner) and each file's document are queued
    /// for deletion in the same transaction that stores the manifest
    /// change, so neither is kept without the other (a crash in between
    /// would otherwise lose the files' ids with the manifest entries that
    /// named them). They go once the manifest is all on the server (see
    /// `Workspace::deletes_owed`).
    pub(crate) fn erase_note(&mut self, id: &str) -> Result<()> {
        let (note_doc, ours) = self.note_doc(id)?;
        if self.manifest_stale {
            self.reload_manifest()?;
        }
        // Its files go with it, everywhere.
        let files: Vec<String> = self
            .manifest
            .attachments()
            .into_iter()
            .filter(|a| a.note == id)
            .map(|a| a.id)
            .collect();
        // A note of ours goes first, ahead of its files: when deletions go
        // before the index change, the note's receipt (which drops it on our
        // other devices, files and all) then reaches them before any of its
        // files leaves the server, so a connection that drops in between
        // never leaves a note listed with a file that is already gone.
        let mut server_docs: Vec<qn_sync_proto::DocId> = Vec::with_capacity(files.len() + 1);
        if ours {
            server_docs.push(note_doc);
        }
        server_docs.extend(files.iter().map(|f| self.asset_doc(f).0));
        // A note of ours may go before its index change (its receipt drops
        // it on our other devices, files and all); files of a note that is
        // not ours wait for the change.
        let owed = self.server_deletes_queued(&server_docs, !ours)?;
        // A note can be an answer's source and a memory was saved in a
        // conversation: the conversations owe forgetting it from the same
        // transaction that removes it. A memory's text finds the exchanges
        // saved before they named their memory.
        let kind = self.store.note(id)?.kind;
        let traced = kind.is_note() || kind == NoteKind::Memory;
        let fact = match kind {
            NoteKind::Memory => self.doc(id).map(NoteDoc::text).ok(),
            _ => None,
        };
        self.write_manifest_with(
            |_, m| {
                m.remove_note(id)?;
                // Who had it no longer matters anywhere.
                m.remove_members(id)?;
                for f in &files {
                    m.remove_attachment(f)?;
                }
                Ok(())
            },
            |st| {
                if traced {
                    crate::memory::owe_chat_forgets(st, [(id, fact.clone())])?;
                }
                match &owed {
                    Some(bytes) => st.set_meta(crate::sync::PENDING_DELETES, bytes),
                    None => Ok(()),
                }
            },
        )?;
        self.docs.remove(id);
        self.forget_vectors(id);
        self.store.purge_note(id)?;
        for f in files {
            self.store.drop_inbox(&f)?;
            self.store.drop_copies(&f)?;
        }
        // Where this device had read each document up to: nothing left to read.
        for d in &server_docs {
            self.store.reset_cursor(&d.0)?;
        }
        if !ours {
            self.store.reset_cursor(&note_doc.0)?;
        }
        // The note is gone either way; a conversation that cannot be
        // rewritten now keeps the debt for the next try.
        self.settle_chat_forgets_or_say();
        // A gone article counts as guarded: a matrix that cites it stops
        // being found by its cells (phase 20, 8b2b3).
        self.matrices_follow_guards();
        Ok(())
    }

    /// Full-text search over the notes: up to 50 hits, each with a snippet.
    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        self.search_scoped(query, Guarded::Searched)
    }

    /// [`Workspace::search`], with the guarded notes treated as `guarded`
    /// says before the 50 are taken (phase 20, 8b2).
    pub fn search_scoped(&self, query: &str, guarded: Guarded) -> Result<Vec<SearchHit>> {
        let mut out = Vec::new();
        for (id, snippet) in self.words_found(query, guarded)? {
            if let Ok(row) = self.store.note(&id) {
                out.push(SearchHit {
                    note: row.into(),
                    snippet,
                    meaning: false,
                    page: None,
                    image: None,
                    figure: false,
                });
            }
        }
        Ok(out)
    }

    /// The word search's 50 best (id, snippet) for `query`, the matrices
    /// held out of the search ([`Workspace::search_withheld`]) left out:
    /// not even their title finds them, since their old text may hold
    /// what the title would be found beside.
    pub(crate) fn words_found(
        &self,
        query: &str,
        guarded: Guarded,
    ) -> Result<Vec<(String, String)>> {
        let mut words = self.store.search_scoped(query, 50, guarded)?;
        words.retain(|(id, _)| !self.search_withheld.contains(id));
        Ok(words)
    }

    /// The notes a search by meaning must pass over for `guarded`: none
    /// when the guarded notes are searched, every guarded note otherwise,
    /// since a vector tells nothing of a title (phase 20, 8b2). The
    /// matrices held out of the search ([`Workspace::search_withheld`])
    /// are passed over always.
    pub(crate) fn passed_over(&self, guarded: Guarded) -> Result<HashSet<String>> {
        let mut out = match guarded {
            Guarded::Searched => HashSet::new(),
            Guarded::ByTitle | Guarded::Left => self.store.guarded_note_ids()?,
        };
        out.extend(self.search_withheld.iter().cloned());
        Ok(out)
    }

    /// Whether this device may change the note: false for a note shared
    /// with us as a reader, or one whose owner removed us.
    pub fn is_writable(&self, id: &str) -> Result<bool> {
        Ok(match self.store.shared_access(id)? {
            Some((role, revoked)) => !revoked && role != "reader",
            None => true,
        })
    }

    /// Refuses a change to a note shared with us as a reader, or one whose
    /// owner stopped sharing it.
    pub(crate) fn ensure_writable(&self, id: &str) -> Result<()> {
        match self.store.shared_access(id)? {
            Some((_, true)) => Err(CoreError::ReadOnly(
                "the owner stopped sharing it with you".into(),
            )),
            Some((role, _)) if role == "reader" => Err(CoreError::ReadOnly(
                "it was shared with you to read only".into(),
            )),
            _ => Ok(()),
        }
    }

    /// Stores a newer key for a note (after a rotation) and records it in
    /// the manifest, so this account's other devices get it too.
    pub(crate) fn store_note_key(&mut self, id: &str, key: &NoteKey) -> Result<()> {
        let wrapped = key.wrap(&self.mk, id)?;
        self.store
            .put_note_key(id, wrapped.version, &serde_json::to_vec(&wrapped)?)?;
        let mut row = self.store.note(id)?;
        if wrapped.version > row.key_version {
            row.key_version = wrapped.version;
            self.store.put_note(&row)?;
        }
        self.mirror_note(id)
    }

    /// The note's current key, for sync and sharing.
    pub fn note_key(&self, id: &str) -> Result<NoteKey> {
        let (_, raw) = self
            .store
            .note_keys(id)?
            .pop()
            .ok_or_else(|| CoreError::NotFound(format!("key for note {id}")))?;
        let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)?;
        Ok(wrapped.unwrap(&self.mk)?)
    }

    /// Full CRDT state of a note, e.g. for a first sync.
    pub fn note_snapshot(&mut self, id: &str) -> Result<Vec<u8>> {
        self.doc(id)?.snapshot()
    }

    /// The encrypted database, for code that reads it directly.
    pub fn store(&self) -> &Store {
        &self.store
    }

    // --------------------------------------------------------------- internal

    /// Loads a note's document from the store (its snapshot, then its
    /// updates), failing first if the note is not there. Keeps nothing.
    pub(crate) fn load_doc(&self, id: &str) -> Result<NoteDoc> {
        self.store.note(id)?;
        let snapshot = self.store.snapshot(id)?;
        let updates: Vec<Vec<u8>> = self
            .store
            .updates(id)?
            .into_iter()
            .map(|u| u.data)
            .collect();
        NoteDoc::load(self.peer, snapshot.as_deref(), &updates)
    }

    /// A note's document, loaded from its snapshot and updates the first
    /// time and kept in memory after.
    pub(crate) fn doc(&mut self, id: &str) -> Result<&NoteDoc> {
        if !self.docs.contains_key(id) {
            let doc = self.load_doc(id)?;
            self.docs.insert(id.to_owned(), doc);
        }
        Ok(self.docs.get(id).expect("inserted above"))
    }

    /// Reads a note's document without keeping it in memory afterwards,
    /// for a pass over many notes (an export, an import's duplicate check)
    /// that would otherwise leave every one of them decrypted and cached.
    /// A note already open is read from the cache.
    pub(crate) fn peek_doc<R>(&mut self, id: &str, f: impl FnOnce(&NoteDoc) -> R) -> Result<R> {
        if let Some(doc) = self.docs.get(id) {
            return Ok(f(doc));
        }
        let doc = self.load_doc(id)?;
        Ok(f(&doc))
    }

    /// Stores a change to a note, refreshes its title and excerpt, and folds
    /// old updates when there are many (a failed fold is tried again later).
    /// A save with nothing new still remakes a title owed by an earlier
    /// save whose change was kept but whose title could not be made.
    pub(crate) fn after_change(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
    ) -> Result<NoteSummary> {
        let stored = self.store_change(id, update)?.is_some();
        if !stored && !self.summaries_owed.contains(id) {
            return Ok(self.store.note(id)?.into());
        }
        let summary = self.owed_summary(id)?;
        // Folding old updates is only tidying, done again next time.
        if stored {
            let _ = self.maybe_compact(id);
        }
        Ok(summary)
    }

    /// Stores a change to a note like `after_change`, but counts it done
    /// once it is stored: a title, excerpt or search text that could not be
    /// remade stays owed (the next save remakes it) instead of failing a
    /// write that already landed. For a write other work hangs on, such as
    /// a PDF mark whose note is already made: reporting it as failed would
    /// undo that work while the mark stays. Gives the summary it remade,
    /// none when there was nothing to remake or remaking it failed (it is
    /// then still owed): the caller reads it again only then.
    pub(crate) fn after_change_kept(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
    ) -> Result<Option<NoteSummary>> {
        self.after_change_kept_with(id, update, None)
    }

    /// Like `after_change_kept`, with `also` written in the same
    /// transaction as the change (a debt the change creates, such as
    /// forgetting a deleted version's text): both land or neither does.
    pub(crate) fn after_change_kept_with(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
        also: Option<&StoreHook<'_>>,
    ) -> Result<Option<NoteSummary>> {
        let stored = self.store_change_marked(id, update, true, also)?.is_some();
        let made = if stored || self.summaries_owed.contains(id) {
            self.owed_summary(id).ok()
        } else {
            None
        };
        // Folding old updates is only tidying, done again next time.
        if stored {
            let _ = self.maybe_compact(id);
        }
        Ok(made)
    }

    /// The summary of note `id` after a kept write, or `before` (read
    /// before the write) when it cannot be read again just now: the
    /// change landed, so a failed reading must not report it as refused.
    /// Like a receipt printed from the till's copy when the printer jams:
    /// the sale is made either way.
    pub(crate) fn summary_after_kept(&mut self, id: &str, before: NoteSummary) -> NoteSummary {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_kept_reread) {
            return before;
        }
        self.store.note(id).map(Into::into).unwrap_or(before)
    }

    /// Remakes a note's title, excerpt and search text after a stored
    /// change, keeping it owed when that fails so the next save tries again.
    fn owed_summary(&mut self, id: &str) -> Result<NoteSummary> {
        let made = self.refresh_summary(id);
        self.mark_owed(id, made.is_err());
        made
    }

    /// Notes whose title is owed, kept in the store's meta too (one id a
    /// line), so a note whose change was kept but whose title could not be
    /// made is remade when the vault next opens, even if no save of it
    /// ever comes (a full matrix row, a PDF mark never touched again).
    pub(crate) const OWED_KEY: &'static str = "summaries_owed";

    /// Marks note `id`'s title as owed or settled, in memory and in the
    /// store. Writing the list here is best-effort: a kept write already
    /// put its note on the stored list together with the change (see
    /// `store_change_kept`), so a failed write here at worst leaves a
    /// settled title on the list, made once more at the next open.
    pub(crate) fn mark_owed(&mut self, id: &str, owed: bool) {
        let changed = if owed {
            self.summaries_owed.insert(id.to_owned())
        } else {
            // Its search text was just made again from what it may show.
            // Its vectors were left out of memory while it was held out:
            // read again at the next search, since the store may hold
            // ones that fit its text again (nothing new to read then).
            if self.search_withheld.remove(id) {
                self.vectors = None;
            }
            self.summaries_owed.remove(id)
        };
        #[cfg(test)]
        if self.fail_owed_writes {
            return;
        }
        if changed {
            let list = self.owed_list_with("");
            let _ = self.store.set_meta(Self::OWED_KEY, list.as_bytes());
        }
    }

    /// The owed list as kept in the store (sorted ids, one a line), with
    /// `extra` added when it is not empty and not already there.
    fn owed_list_with(&self, extra: &str) -> String {
        let mut ids: Vec<&str> = self.summaries_owed.iter().map(String::as_str).collect();
        if !extra.is_empty() && !self.summaries_owed.contains(extra) {
            ids.push(extra);
        }
        ids.sort_unstable();
        ids.join("\n")
    }

    /// On open, remakes the titles owed when the vault last closed. One
    /// that still cannot be made (or whose note is gone) is kept owed or
    /// dropped; nothing here stops the vault from opening.
    fn settle_owed_summaries(&mut self) {
        let Ok(Some(list)) = self.store.meta(Self::OWED_KEY) else {
            return;
        };
        let ids: Vec<String> = String::from_utf8_lossy(&list)
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        self.summaries_owed.extend(ids.iter().cloned());
        for id in ids {
            let still_owed = self.store.note(&id).is_ok() && self.summarize(&id, false).is_err();
            if still_owed {
                // A failed load must not be cached as if it were the note.
                self.docs.remove(&id);
            }
            self.mark_owed(&id, still_owed);
        }
    }

    /// Stores a change to a note and nothing else; returns where it was
    /// stored, or `None` when there was nothing to store.
    pub(crate) fn store_change(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
    ) -> Result<Option<i64>> {
        self.store_change_marked(id, update, false, None)
    }

    /// Stores a change to a note like `store_change`, and in the same
    /// transaction puts the note on the owed list kept in the store, for a
    /// write counted done once it is stored (its title, excerpt and search
    /// text are best effort). The mark is cleared when the title is made;
    /// if the vault closes first, or clearing it fails, the next open makes
    /// the title again. Change and mark land together or not at all, so a
    /// kept change never leaves a stale title that only memory knew about.
    pub(crate) fn store_change_kept(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
    ) -> Result<Option<i64>> {
        self.store_change_marked(id, update, true, None)
    }

    /// The write behind `store_change` and `store_change_kept`, with
    /// `also` (if any) written in the same transaction as the change.
    fn store_change_marked(
        &mut self,
        id: &str,
        update: Option<Vec<u8>>,
        mark_owed: bool,
        also: Option<&StoreHook<'_>>,
    ) -> Result<Option<i64>> {
        let Some(update) = update else {
            return Ok(None);
        };
        let written = if mark_owed || also.is_some() {
            let list = mark_owed.then(|| self.owed_list_with(id));
            #[cfg(test)]
            let fail = self.fail_owed_writes;
            self.store.transaction(|s| {
                let kept = s.append_update(id, &update, false, None)?;
                if let Some(list) = &list {
                    #[cfg(test)]
                    if fail {
                        return Err(qn_store::StoreError::Invalid("test: owed list".into()));
                    }
                    s.set_meta(Self::OWED_KEY, list.as_bytes())?;
                }
                if let Some(also) = also {
                    also(s)?;
                }
                Ok(kept)
            })
        } else {
            self.store.append_update(id, &update, false, None)
        };
        match written {
            Ok(kept) => {
                if mark_owed {
                    self.summaries_owed.insert(id.to_owned());
                }
                Ok(Some(kept.expect("a fresh random id is new")))
            }
            Err(e) => {
                // Not stored: the copy in memory already holds the change,
                // so it goes and is read again from the store. The change
                // is then gone everywhere and can be made again.
                self.docs.remove(id);
                Err(e.into())
            }
        }
    }

    /// The title, the excerpt and the tidying that follow a stored change.
    /// The change is kept whatever happens here, so nothing is reported:
    /// the next change does them again.
    pub(crate) fn after_stored_change(&mut self, id: &str) {
        let _ = self.owed_summary(id);
        let _ = self.maybe_compact(id);
    }

    /// After a change nobody typed (a conversation forgetting a deleted
    /// note): folds old updates, which is only tidying. The title and
    /// excerpt are the caller's to make again, without moving the note in
    /// the list.
    pub(crate) fn after_quiet_change(&mut self, id: &str) {
        let _ = self.maybe_compact(id);
    }

    /// Makes the note's title, excerpt and search text again from its text.
    fn refresh_summary(&mut self, id: &str) -> Result<NoteSummary> {
        self.summarize(id, true)
    }

    /// Every board's title, search text and links are made again once,
    /// from its elements, with the current rule, without moving it in the
    /// list: nothing in it changed. Boards saved before v0.7.5 took their
    /// title from the first element in id order (could be an arrow's label
    /// or a deleted text); boards an older device indexed before v0.10.2
    /// kept no links for their note cards, so those cards were missing from
    /// the references and the graph until the board changed again; and
    /// before v0.10.3 no board's arrows between cards linked their notes.
    fn backfill_board_index(&mut self) -> Result<()> {
        // The meta value is "1" once every board is done; until then it is
        // the ids still to do, one per line. A board that cannot be read
        // now (its data damaged or not all here yet) stays on the list and
        // is tried again on the next open, so no board keeps the old index
        // just because the first try failed. The key's version goes up each
        // time the rule changes ("board_titles_v2" was the one before cards).
        const KEY: &str = "board_index_v4";
        const DONE: &[u8] = b"1";
        let todo: Vec<String> = match self.store.meta(KEY)? {
            Some(v) if v == DONE => return Ok(()),
            Some(v) => String::from_utf8_lossy(&v)
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            None => self.store.all_note_ids()?,
        };
        let mut left = Vec::new();
        for id in todo {
            let Ok(row) = self.store.note(&id) else {
                continue;
            };
            if row.kind == NoteKind::Canvas && self.summarize(&id, false).is_err() {
                // A failed load must not be cached as if it were the board.
                self.docs.remove(&id);
                left.push(id);
            }
        }
        if left.is_empty() {
            self.store.set_meta(KEY, DONE)?;
        } else {
            self.store.set_meta(KEY, left.join("\n").as_bytes())?;
        }
        Ok(())
    }

    /// Recomputes a note's title, excerpt and search text. `touch` marks it
    /// as changed now; without it, it keeps its place in the list. When a
    /// text note's title changes, the notes that link to it write its new
    /// title in their own title and excerpt too (see `retitle_linkers`).
    pub(crate) fn summarize(&mut self, id: &str, touch: bool) -> Result<NoteSummary> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_summarize) {
            return Err(CoreError::Invalid("test: summarize".into()));
        }
        #[cfg(test)]
        if self.fail_summarize_of.as_deref() == Some(id) {
            self.fail_summarize_of = None;
            return Err(CoreError::Invalid("test: summarize".into()));
        }
        let mut row = self.store.note(id)?;
        self.doc(id)?;
        let doc = self.docs.get(id).expect("loaded above");
        let IndexParts {
            title,
            excerpt,
            body: index_body,
            drawn,
        } = self.index_parts(row.kind, doc);
        let retitled = row.title != title;
        row.title = title;
        row.excerpt = excerpt;
        if touch {
            row.updated_at = now_ms();
        }
        if row.kind.is_note() {
            // Only a board draws links; it keeps them up to date here.
            let drawn = (row.kind == NoteKind::Canvas).then_some(drawn.as_slice());
            self.store_note_text(&row, &index_body, drawn)?;
            if retitled {
                self.retitle_linkers(id);
            }
        } else {
            self.store.put_note(&row)?;
            // Conversations, memories and the task list are never searched.
            self.store.unindex(id)?;
        }
        Ok(row.into())
    }

    /// A note's title, excerpt, search text and the links it draws (a
    /// board's arrows between cards), read from its document `doc` the way
    /// a note of kind `kind` keeps them. `summarize` stores them; the
    /// references panel builds the search text here when the stored one is
    /// owed, so a board's passages still hold its cards.
    pub(crate) fn index_parts(&self, kind: NoteKind, doc: &NoteDoc) -> IndexParts {
        let (title, excerpt, body) = match kind {
            NoteKind::Doc => {
                let body = doc.text();
                let (t, e) = self.doc_summary(&body);
                (t, e, body)
            }
            NoteKind::Canvas => {
                let board = BoardIndex::read(&doc.canvas_elements());
                let title = board
                    .texts
                    .first()
                    .and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()))
                    .unwrap_or_default();
                return IndexParts {
                    title: title.chars().take(80).collect(),
                    excerpt: String::new(),
                    body: board.body(),
                    drawn: board.arrows,
                };
            }
            NoteKind::Table => crate::table::table_summary(&doc.canvas_elements()),
            NoteKind::Mindmap => crate::mindmap::mindmap_summary(&doc.canvas_elements()),
            NoteKind::Dashboard => crate::dashboard::dashboard_summary(&doc.canvas_elements()),
            NoteKind::Matrix => {
                crate::matrix::matrix_summary(&doc.canvas_elements(), |n| self.article_guarded(n))
            }
            NoteKind::Screening => crate::screening::screening_summary(&doc.canvas_elements()),
            NoteKind::Manuscript => crate::manuscript::manuscript_summary(
                &doc.canvas_elements_where(crate::manuscript::wanted),
            ),
            NoteKind::Code => crate::code::code_summary(&doc.canvas_elements(), &doc.text()),
            NoteKind::Memory => {
                let body = doc.text();
                (one_line(&body, 120), String::new(), String::new())
            }
            NoteKind::Chat => {
                let messages = crate::memory::chat_messages_of(doc);
                let (first, last) = chat_title_and_excerpt(&messages);
                (first, last, String::new())
            }
            // The task list has no title of its own: the Tasks tab shows
            // its tasks, never the document.
            NoteKind::Tasks => (String::new(), String::new(), String::new()),
        };
        IndexParts {
            title,
            excerpt,
            body,
            drawn: Vec::new(),
        }
    }

    /// A text note's title and excerpt from its text. In the list, a link
    /// reads as the title of the note it points to (as it is now), not as
    /// an id; the search text keeps the id, which the link index reads.
    fn doc_summary(&self, body: &str) -> (String, String) {
        if body.contains(crate::links::LINK_OPEN) {
            title_and_excerpt(&self.titled_links(body.to_owned()))
        } else {
            title_and_excerpt(body)
        }
    }

    /// Stores note `row` (a note, not a conversation or a memory) with its
    /// search text `index_body`: the word index, its links and the
    /// fingerprint its passages are checked against. As one step: a write
    /// that fails half way leaves the note as it was, row and search entry
    /// alike, never a new row the search cannot find. `drawn`, for a
    /// board, replaces the links its arrows draw between notes; `None`
    /// leaves them as they are (a note whose text alone is redone).
    fn store_note_text(
        &self,
        row: &NoteRow,
        index_body: &str,
        drawn: Option<&[(String, String)]>,
    ) -> Result<()> {
        let links = crate::links::link_targets(index_body);
        let hash = qn_semantic::chunk::text_hash(&row.title, index_body);
        Ok(self.store.savepoint(|st| {
            st.put_note(row)?;
            st.index_text(&row.id, &row.title, index_body)?;
            st.set_links(&row.id, crate::links::FROM_TEXT, &links)?;
            if let Some(pairs) = drawn {
                st.set_board_links(&row.id, pairs)?;
            }
            st.set_text_hash(&row.id, &hash)
        })?)
    }

    /// Writes again the title and excerpt of each text note that links to
    /// note `id`, after its title changed, from the text already kept (no
    /// note is opened), keeping their place in the list: nothing in them
    /// was edited. One step only, so two notes naming each other in their
    /// titles never chase each other. Best effort: the change to `id` is
    /// kept either way, and a note not redone now shows the new title
    /// after its next change.
    fn retitle_linkers(&self, id: &str) {
        let redo = || -> Result<()> {
            let linkers: Vec<String> = self
                .store
                .text_links_to(id)?
                .into_iter()
                .filter(|src| src != id)
                .collect();
            // In batches, as the backfill reads them (`crate::links`).
            for batch in linkers.chunks(500) {
                for (src, _, body) in self.store.indexed_texts(batch)? {
                    let mut row = self.store.note(&src)?;
                    if row.kind != NoteKind::Doc {
                        continue;
                    }
                    let (title, excerpt) = self.doc_summary(&body);
                    if title != row.title || excerpt != row.excerpt {
                        row.title = title;
                        row.excerpt = excerpt;
                        self.store_note_text(&row, &body, None)?;
                    }
                }
            }
            Ok(())
        };
        if let Err(e) = redo() {
            eprintln!("could not write a renamed note's title where it is linked: {e}");
        }
    }

    /// Whether this vault ever synced to a server. Paused sync counts: its
    /// changes not sent yet are still owed to that server once sync is back
    /// on, which uploads nothing else (only a first server, or a new one,
    /// gets the whole vault, see [`Workspace::seed_sync`]).
    pub(crate) fn sync_set_up(&self) -> Result<bool> {
        Ok(self.store.meta("sync_server")?.is_some())
    }

    /// Folds a note's stored updates into one snapshot once there are many,
    /// forgetting what the note no longer shows (see
    /// [`Workspace::scrub_note_history`]); for a note of ours that syncs,
    /// the server's copy is owed the same fold in the same transaction,
    /// so the count that triggers it is never spent without the request.
    /// Should the scrub fail, the updates are folded as they are, so the
    /// store never grows without bound, and the note is owed the scrub
    /// (and, if ours, the fold) again, in the same transaction.
    fn maybe_compact(&mut self, id: &str) -> Result<()> {
        let updates = self.store.updates(id)?;
        let set_up = self.sync_set_up()?;
        if foldable(&updates, set_up) < COMPACT_AFTER {
            return Ok(());
        }
        if let Err(e) = self.scrub_note_history(id, true) {
            eprintln!("could not forget a note's earlier versions, folded as it is: {e}");
            let fold = self.server_history_ours(id)?;
            let last = self.sent_unless_syncing(&updates, set_up)?;
            let snapshot = self.doc(id)?.snapshot()?;
            self.store.transaction(|st| {
                st.compact(id, &snapshot, last)?;
                crate::history::owe_scrubs(st, [id])?;
                if fold {
                    crate::history::owe_folds(st, [id])?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

impl Workspace {
    // ---------------------------------------------------------------- manifest

    /// Records a change to the folder/note list in the manifest.
    pub(crate) fn write_manifest(
        &mut self,
        f: impl FnOnce(&Self, &Manifest) -> Result<()>,
    ) -> Result<()> {
        self.write_manifest_with(f, |_| Ok(()))
    }

    /// [`Workspace::write_manifest`], with `with` writing to the store in
    /// the same transaction as the change: both are stored, or neither.
    /// `with` runs only when the change changed something.
    pub(crate) fn write_manifest_with(
        &mut self,
        f: impl FnOnce(&Self, &Manifest) -> Result<()>,
        with: impl FnOnce(&qn_store::Store) -> qn_store::Result<()>,
    ) -> Result<()> {
        if self.manifest_stale {
            self.reload_manifest()?;
        }
        // The change lands in memory before it is stored. When it cannot be
        // stored, the manifest is read again from the store, so a second
        // try makes the same change again instead of finding it done.
        let before = self.manifest.frontiers();
        let stored = self.manifest.change(|m| f(self, m)).and_then(|update| {
            let Some(update) = update else {
                return Ok(None);
            };
            let id: [u8; 16] = qn_crypto::random_bytes()?;
            // An entry gone: the scrub that forgets its values is owed, in
            // the same transaction, so a crash cannot lose the debt.
            let removed = self.manifest.take_removed();
            self.store.transaction(|st| {
                st.append_manifest_update(&update, false, &id)?;
                if removed {
                    st.set_meta(MANIFEST_SCRUB, b"1")?;
                }
                with(st)
            })?;
            Ok(Some(removed))
        });
        match stored {
            // Once stored, the change is made. Folding old updates is only
            // tidying: if it fails, a later change tries again (the debt is
            // stored), and the caller is not told the change failed.
            Ok(Some(removed)) => {
                let _ = self.maybe_compact_manifest(removed);
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => {
                // If reading it again fails too, the next change reads it
                // first; the first error is the one that matters here.
                // Meanwhile the copy in memory goes back to how it was
                // before this change, which is what the store still holds,
                // so nothing reads a change that was never stored.
                if self.reload_manifest().is_err()
                    && let Ok(m) = self.manifest.at(self.peer, &before)
                {
                    self.manifest = m;
                }
                Err(e)
            }
        }
    }

    /// Reads the manifest again from the store; until that works, no
    /// change is made to it.
    pub(crate) fn reload_manifest(&mut self) -> Result<()> {
        self.manifest_stale = true;
        #[cfg(test)]
        if std::mem::take(&mut self.fail_manifest_reload) {
            return Err(CoreError::Invalid("test: manifest reload".into()));
        }
        self.manifest = stored_manifest(&self.store, self.peer)?;
        self.manifest_stale = false;
        Ok(())
    }

    /// Folds the manifest's stored updates into one scrubbed snapshot (see
    /// [`Manifest::scrubbed_snapshot`]) once there are many, when an entry
    /// just left the manifest (`removed`), or when a scrub is owed (one that
    /// failed, or was cut short by a crash); with sync never set up they
    /// count as sent first. The copy in memory is read again from it, so the history
    /// forgotten on disk is forgotten there too. With sync on, the server's
    /// copy is owed the same fold.
    pub(crate) fn maybe_compact_manifest(&mut self, removed: bool) -> Result<()> {
        let owed = self.store.meta(MANIFEST_SCRUB)?.is_some();
        let updates = self.store.manifest_updates()?;
        let sync = self.sync_set_up()?;
        if !removed && !owed && foldable(&updates, sync) < COMPACT_AFTER {
            return Ok(());
        }
        if !sync {
            self.store.mark_all_synced()?;
        }
        let last = updates.last().map(|u| u.seq).unwrap_or(0);
        // Our changes not sent yet stay apart until the server has them,
        // scrubbed too (else they would hold what the snapshot forgot).
        // With sync never set up, all of them were just marked as sent.
        let unsent: Vec<_> = if sync {
            updates.into_iter().filter(|u| !u.synced).collect()
        } else {
            Vec::new()
        };
        let data: Vec<Vec<u8>> = unsent.iter().map(|u| u.data.clone()).collect();
        let (snapshot, again) = self.manifest.scrubbed(&data)?;
        let token: [u8; 16] = qn_crypto::random_bytes()?;
        self.store.transaction(|st| {
            st.compact_manifest(&snapshot, last)?;
            for (u, data) in unsent.iter().zip(&again) {
                st.replace_manifest_update(u.seq, data)?;
            }
            st.delete_meta(MANIFEST_SCRUB)?;
            if sync {
                st.set_meta(MANIFEST_FOLD, &token)?;
                // Remembered for good: a server that comes back from a
                // backup taken before the fold is owed it again (v0.9.67).
                st.set_meta(crate::sync::MANIFEST_FOLD_DONE, b"1")?;
            }
            Ok(())
        })?;
        self.reload_manifest()
    }

    /// The manifest entry for a note, with its newest key the server has
    /// confirmed.
    pub(crate) fn manifest_note(&self, id: &str) -> Result<ManifestNote> {
        let row = self.store.note(id)?;
        let mut keys = self.store.note_keys(id)?;
        // Only keys the server confirmed: a key change of ours still queued
        // may yet be turned back (see `unconfirmed_key_from`).
        if let Some(from) = self.unconfirmed_key_from(id)? {
            keys.retain(|(v, _)| *v < from);
        }
        let (_, key) = keys
            .pop()
            .ok_or_else(|| CoreError::NotFound(format!("key for note {id}")))?;
        let old_keys = keys
            .into_iter()
            .filter_map(|(_, k)| String::from_utf8(k).ok())
            .collect();
        Ok(ManifestNote {
            id: row.id,
            kind: row.kind.as_str().into(),
            folder: row.folder_id,
            pinned: row.pinned,
            sensitive: row.sensitive,
            trashed: row.trashed_at,
            created: row.created_at,
            key: String::from_utf8(key)
                .map_err(|_| CoreError::Invalid("stored key is not JSON".into()))?,
            owner: self
                .store
                .note_owner(id)?
                .map(|o| qn_sync_proto::Fixed(o).to_hex()),
            old_keys,
            signed_from: self.signed_from(id)?,
            edits_pq_from: self.edits_pq_from(id)?,
            pass: self.editor_pass_text(id)?,
        })
    }

    /// Writes a note's current entry into the manifest.
    pub(crate) fn mirror_note(&mut self, id: &str) -> Result<()> {
        let n = self.manifest_note(id)?;
        #[cfg(test)]
        if n.trashed.is_some() && self.fail_trash_mirror > 0 {
            self.fail_trash_mirror -= 1;
            return Err(CoreError::Invalid("test: trash mirror".into()));
        }
        self.write_manifest(|_, m| m.put_note(&n))
    }

    /// Records in the manifest each folder guarded here that the manifest
    /// no longer lists, unless the device that deleted it already did, so
    /// the guard it gave its notes outlives the folder (phase 20, 8b).
    fn keep_guards_of_folders_gone(
        &mut self,
        known: &std::collections::HashSet<String>,
    ) -> Result<()> {
        let said = self.manifest.guarded_gone();
        let unsaid: Vec<String> = self
            .store
            .guarded_folders()?
            .into_iter()
            .filter(|id| !known.contains(id) && !said.contains(id))
            .collect();
        if unsaid.is_empty() {
            return Ok(());
        }
        self.write_manifest(|_, m| unsaid.iter().try_for_each(|id| m.mark_guarded_gone(id)))
    }

    /// Makes the local tables match the manifest after it changed on
    /// another device. The one thing written back to the manifest is that
    /// a folder deleted elsewhere was guarded here (see below).
    pub(crate) fn project_manifest(&mut self) -> Result<std::collections::BTreeSet<String>> {
        let folders = self.manifest.folders();
        let parents: HashMap<String, Option<String>> = sane_parents(&folders).into_iter().collect();
        let notes = self.manifest.notes();
        let known_folders: std::collections::HashSet<String> =
            folders.iter().map(|f| f.id.clone()).collect();
        // A note or folder put, on another device, in a guarded folder
        // deleted here meanwhile: it lands at the top level, and keeps the
        // guard by taking the mark itself. The folder counts as guarded if
        // the device that deleted it said so. A device on a version before
        // the mark deletes it without saying so; then this device, which
        // still has the folder guarded, says so in the manifest before the
        // folder leaves its tables, so later projections (and the other
        // devices) keep the guard instead of reading it only this once.
        self.keep_guards_of_folders_gone(&known_folders)?;
        let gone = self.manifest.guarded_gone();
        let lost_guard = |parent: &Option<String>| {
            parent
                .as_ref()
                .is_some_and(|p| !known_folders.contains(p) && gone.contains(p))
        };
        let local_folders = self.store.folders()?;
        let local_notes = self.store.all_note_ids()?;
        let manifest_notes: std::collections::HashSet<&str> =
            notes.iter().map(|n| n.id.as_str()).collect();
        // The text of each memory forgotten on another device, read before
        // it is erased here: it finds the "remember" exchanges saved here
        // before they named their memory. A memory that cannot be read
        // stops the projection, since erasing it without its text would
        // leave those exchanges behind for good; the next sync tries again.
        let mut fact_texts: HashMap<String, String> = HashMap::new();
        for id in local_notes
            .iter()
            .filter(|id| !manifest_notes.contains(id.as_str()))
        {
            if self.store.note(id)?.kind != NoteKind::Memory {
                continue;
            }
            let text = self.memory_text(id)?;
            fact_texts.insert(id.clone(), text);
        }
        self.store.transaction(|st| {
            // Folders in two passes so a child never points at a parent
            // that is not there yet.
            for f in &folders {
                let parent = local_folders
                    .iter()
                    .find(|l| l.id == f.id)
                    .and_then(|l| l.parent_id.clone())
                    .filter(|p| known_folders.contains(p));
                st.put_folder(&folder_row(f, parent, lost_guard(&f.parent)))?;
            }
            for f in &folders {
                let parent = parents.get(&f.id).cloned().flatten();
                st.put_folder(&folder_row(f, parent, lost_guard(&f.parent)))?;
            }
            for l in &local_folders {
                if !known_folders.contains(&l.id) {
                    st.delete_folder(&l.id)?;
                }
            }
            for n in &notes {
                let folder = n.folder.clone().filter(|f| known_folders.contains(f));
                let kind = NoteKind::parse(&n.kind);
                let wrapped: WrappedNoteKey = match serde_json::from_str(&n.key) {
                    Ok(w) => w,
                    Err(_) => continue,
                };
                // A row new here comes from another device: its content
                // follows when its document is read (see `notes_awaiting`).
                let (row, fresh) = match st.note(&n.id) {
                    Ok(mut row) => {
                        row.folder_id = folder;
                        row.pinned = n.pinned;
                        row.sensitive = n.sensitive || lost_guard(&n.folder);
                        row.trashed_at = n.trashed;
                        (row, false)
                    }
                    Err(_) => (
                        NoteRow {
                            id: n.id.clone(),
                            folder_id: folder,
                            kind,
                            title: String::new(),
                            excerpt: String::new(),
                            pinned: n.pinned,
                            created_at: n.created,
                            updated_at: n.created,
                            trashed_at: n.trashed,
                            key_version: wrapped.version,
                            sensitive: n.sensitive || lost_guard(&n.folder),
                            guarded: false,
                        },
                        true,
                    ),
                };
                let mut row = row;
                row.key_version = row.key_version.max(wrapped.version);
                st.put_note(&row)?;
                if fresh {
                    st.set_note_awaiting(&n.id)?;
                }
                // Never over a key already here: one taken from the note's
                // log is the authority for its version (see `accept_epoch`).
                st.add_note_key(&n.id, wrapped.version, n.key.as_bytes())?;
                for old in &n.old_keys {
                    if let Ok(w) = serde_json::from_str::<WrappedNoteKey>(old) {
                        st.add_note_key(&n.id, w.version, old.as_bytes())?;
                    }
                }
                if let Some(owner) = n
                    .owner
                    .as_deref()
                    .and_then(qn_sync_proto::Fixed::<16>::from_hex)
                {
                    st.set_note_owner(&n.id, &owner.0)?;
                }
            }
            let gone: Vec<&str> = local_notes
                .iter()
                .map(String::as_str)
                .filter(|id| !manifest_notes.contains(id))
                .collect();
            // Deleted on another device: the conversations here owe
            // forgetting it, from the transaction that erases it here (that
            // device rewrote its own conversations too).
            crate::memory::owe_chat_forgets(
                st,
                gone.iter().map(|id| (*id, fact_texts.get(*id).cloned())),
            )?;
            for id in gone {
                st.purge_note(id)?;
            }
            Ok(())
        })?;
        let mut erased = std::collections::BTreeSet::new();
        for id in local_notes {
            if !manifest_notes.contains(id.as_str()) {
                self.docs.remove(&id);
                self.forget_vectors(&id);
                erased.insert(id);
            }
        }
        // What another of our devices learned about signed edits: from
        // which key a note takes only signed edits, and our pass to edit a
        // note shared with us. Both are checked again here.
        for n in &notes {
            if erased.contains(&n.id) || self.store.note(&n.id).is_err() {
                continue;
            }
            if let Some(v) = n.signed_from {
                self.lower_signed_from(&n.id, v)?;
            }
            // Before the pass, as when an invite is read.
            if let Some(v) = n.edits_pq_from {
                self.lower_edits_pq_from(&n.id, v)?;
            }
            if let Some(p) = &n.pass {
                self.take_editor_pass_text(&n.id, p)?;
            }
        }
        self.retype_from_manifest()?;
        // Also what an earlier rewrite left owed, not only what this
        // projection erased: with nothing owed it is one read.
        self.settle_chat_forgets_or_say();
        // Marks, folders and erased notes from another device change what
        // a matrix may be found by (phase 20, 8b2b3).
        self.matrices_follow_guards();
        Ok(erased)
    }

    /// Makes the local files match the manifest after it changed on another
    /// device: a file it no longer lists is erased here, what came for a
    /// file it no longer lists is dropped, and a file whose pieces are all
    /// here (and whose note now is) is kept. Returns the notes whose files
    /// changed; a file that could not be kept is reported in `errors`.
    pub(crate) fn project_attachments(
        &mut self,
        errors: &mut Vec<String>,
    ) -> Result<std::collections::BTreeSet<String>> {
        let listed: HashMap<String, crate::manifest::ManifestAttachment> = self
            .manifest
            .attachments()
            .into_iter()
            .map(|a| (a.id.clone(), a))
            .collect();
        let mut changed = std::collections::BTreeSet::new();
        for row in self.store.all_attachments()? {
            if !listed.contains_key(&row.id) {
                self.store.delete_attachment(&row.id)?;
                changed.insert(row.note_id);
            }
        }
        changed.extend(self.finish_inbox(errors)?);
        Ok(changed)
    }

    /// Keeps each file whose pieces are all in the inbox (and whose note is
    /// here), and drops what came for a file the manifest no longer lists,
    /// with the mark that its upload was left unfinished.
    /// Runs when the manifest changes and once per sync session, so a step
    /// that stopped after the last piece came and before the file was kept
    /// is finished without waiting for another device. Returns the notes
    /// whose files changed.
    pub(crate) fn finish_inbox(
        &mut self,
        errors: &mut Vec<String>,
    ) -> Result<std::collections::BTreeSet<String>> {
        let mut changed = std::collections::BTreeSet::new();
        for id in self.store.inbox_attachments()? {
            match self.manifest.attachment(&id) {
                None => self.store.drop_inbox(&id)?,
                Some(entry) => {
                    if let Some(note) = self.finish_received(&entry, errors)? {
                        changed.insert(note);
                    }
                }
            }
        }
        // A file removed before any of it came leaves no inbox, only the
        // mark that its upload was left unfinished.
        for id in self.store.interrupted_uploads()? {
            if self.manifest.attachment(&id).is_none() {
                self.store.clear_upload_interrupted(&id)?;
            }
        }
        Ok(changed)
    }

    /// [`Workspace::finish_attachment`], with a damaged file reported in
    /// `errors` instead of failing the whole sync step.
    pub(crate) fn finish_received(
        &mut self,
        entry: &crate::manifest::ManifestAttachment,
        errors: &mut Vec<String>,
    ) -> Result<Option<String>> {
        match self.finish_attachment(entry) {
            Err(CoreError::Attachment(crate::attachment::AttachmentError::Damaged)) => {
                errors.push(
                    "an attached file from another device did not open as the file it should be and was not kept"
                        .into(),
                );
                Ok(None)
            }
            other => other,
        }
    }

    /// An older version of the app took a chat, a memory or a task list it
    /// did not know for a text note. Once the manifest says what it is, it
    /// leaves the notes, the search and the index of meanings.
    /// Memories, conversations and task lists are always listed in the manifest (the
    /// edit and the new memory reach it in one change; a new conversation
    /// reaches it only once its first messages are kept), so a row of
    /// theirs it does not list was left by a wipe that failed, kept on this
    /// device only. It is wiped here, best effort.
    /// A memory it does not list may also be one forgotten on another
    /// device whose projection failed before the vault was closed: its text
    /// goes to the conversations' debt in the transaction that erases it
    /// (it finds the "remember" exchanges saved before they named their
    /// memory), and one that cannot be read is kept until it can.
    pub(crate) fn drop_unlisted_memories(&mut self) {
        for kind in [NoteKind::Memory, NoteKind::Chat, NoteKind::Tasks] {
            let Ok(mut rows) = self.store.notes_of_kind(kind) else {
                continue;
            };
            rows.retain(|r| !self.manifest.has_note(&r.id));
            for row in rows {
                // A task list is listed before its first task is written
                // (see `crate::tasks`), so one left unlisted holds none.
                if kind != NoteKind::Memory {
                    self.drop_unlisted(&row.id);
                    continue;
                }
                let Ok(text) = self.memory_text(&row.id) else {
                    continue;
                };
                let owed = self.store.transaction(|st| {
                    crate::memory::owe_chat_forgets(st, [(row.id.as_str(), Some(text))])?;
                    st.purge_note(&row.id)
                });
                if owed.is_ok() {
                    self.docs.remove(&row.id);
                    self.forget_vectors(&row.id);
                }
            }
        }
    }

    /// The text of a memory, read before it is erased (see
    /// [`Workspace::project_manifest`] and
    /// [`Workspace::drop_unlisted_memories`]).
    fn memory_text(&mut self, id: &str) -> Result<String> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_fact_read) {
            return Err(CoreError::Invalid("test: fact read".into()));
        }
        Ok(self.doc(id)?.text())
    }

    /// Applies the chat, memory and task-list kinds the manifest gives to
    /// notes kept here under another kind, then makes their titles and search text again.
    pub(crate) fn retype_from_manifest(&mut self) -> Result<()> {
        let mut retyped: Vec<String> = Vec::new();
        let notes = self.manifest.notes();
        self.store.transaction(|st| {
            for n in &notes {
                let kind = NoteKind::parse(&n.kind);
                if kind.is_note() {
                    continue;
                }
                let Ok(mut row) = st.note(&n.id) else {
                    continue;
                };
                if row.kind != kind {
                    row.kind = kind;
                    st.put_note(&row)?;
                    st.unindex(&n.id)?;
                    retyped.push(n.id.clone());
                }
            }
            Ok(())
        })?;
        for id in retyped {
            self.forget_vectors(&id);
            // The title of a chat or a memory is made differently; a
            // body that cannot be read yet is fixed by the next change.
            let _ = self.refresh_summary(&id);
        }
        Ok(())
    }

    /// A note someone shared with us, accepted on this device.
    pub(crate) fn add_shared_note(
        &mut self,
        id: &str,
        kind: NoteKind,
        key: &NoteKey,
        owner: &[u8; 16],
        title: &str,
    ) -> Result<()> {
        let now = now_ms();
        let wrapped = key.wrap(&self.mk, id)?;
        let wrapped_json = serde_json::to_vec(&wrapped)?;
        let row = NoteRow {
            id: id.to_owned(),
            folder_id: None,
            kind,
            title: title.chars().take(120).collect(),
            excerpt: String::new(),
            pinned: false,
            created_at: now,
            updated_at: now,
            trashed_at: None,
            key_version: wrapped.version,
            sensitive: false,
            guarded: false,
        };
        // All or nothing: a note row without its owner would read as one of
        // our own notes, and a retry would find the row and skip this.
        // Its content follows once its document is read (see
        // `notes_awaiting`).
        self.store.transaction(|st| {
            st.put_note(&row)?;
            st.put_note_key(id, wrapped.version, &wrapped_json)?;
            st.set_note_owner(id, owner)?;
            st.set_note_awaiting(id)
        })?;
        self.mirror_note(id)
    }

    /// After sync is turned on (or moved to a new server): everything this
    /// vault holds goes up as one update per note plus the whole manifest.
    pub(crate) fn seed_sync(&mut self) -> Result<()> {
        // A note still owed a scrub goes up with what it no longer shows:
        // the server's copy is owed a fold, asked before it goes up.
        self.owe_folds_for_owed_scrubs()?;
        self.store.mark_all_synced()?;
        // Where the old server put our changes means nothing on the new one.
        self.store.delete_meta(crate::sync::MANIFEST_PUSHED)?;
        self.store.delete_meta(crate::sync::MANIFEST_OWN)?;
        self.store.delete_meta(crate::sync::NOTE_OWN)?;
        let all = self.manifest.export_all()?;
        let id: [u8; 16] = qn_crypto::random_bytes()?;
        self.store.append_manifest_update(&all, false, &id)?;
        // A note's history goes up whole, cut into pieces the server takes
        // when it is larger than one update: two devices that each kept a
        // manuscript version while apart may have merged past the limit
        // either checked alone (see `MAX_MANUSCRIPT_HISTORY`).
        for note in self.store.all_note_ids()? {
            for piece in self.doc(&note)?.export_in_pieces(crate::doc::ONE_UPDATE)? {
                self.store.append_update(&note, &piece, false, None)?;
            }
        }
        Ok(())
    }
}

/// How many of `updates` a fold would take in: all of them with sync never
/// set up (`set_up` false), else only those the server has. Those not sent
/// yet stay apart, so counting them would fold again on every write while
/// sync is paused, and never bring the count down.
fn foldable(updates: &[qn_store::UpdateRow], set_up: bool) -> usize {
    if set_up {
        updates.iter().filter(|u| u.synced).count()
    } else {
        updates.len()
    }
}

/// The manifest as the store keeps it: the last snapshot and every
/// update written after it.
pub(crate) fn stored_manifest(store: &Store, peer: u64) -> Result<Manifest> {
    let snapshot = store.meta("manifest_snapshot")?;
    let updates: Vec<Vec<u8>> = store
        .manifest_updates()?
        .into_iter()
        .map(|u| u.data)
        .collect();
    Manifest::load(peer, snapshot.as_deref(), &updates)
}

/// A folder as the manifest stores it.
fn manifest_folder(f: &Folder) -> ManifestFolder {
    ManifestFolder {
        id: f.id.clone(),
        name: f.name.clone(),
        parent: f.parent_id.clone(),
        sort: f.sort,
        icon: f.icon.clone(),
        color: f.color.clone(),
        sensitive: f.sensitive,
    }
}

/// The folder row for a manifest folder taken in as it is, under
/// `parent_id`: an icon or color this version does not know is dropped.
/// `lost_guard` marks it when the guarded folder it was put in is gone.
fn folder_row(f: &ManifestFolder, parent_id: Option<String>, lost_guard: bool) -> Folder {
    Folder {
        id: f.id.clone(),
        parent_id,
        name: f.name.clone(),
        sort: f.sort,
        icon: f.icon.clone().filter(|i| folder_style::valid_icon(i)),
        color: f.color.clone().filter(|c| folder_style::valid_color(c)),
        sensitive: f.sensitive || lost_guard,
    }
}

/// Trims a folder name, refusing one that is empty or over 120 characters.
fn clean_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 120 {
        return Err(CoreError::Invalid(
            "folder names need 1 to 120 characters".into(),
        ));
    }
    Ok(n.to_owned())
}

/// Title = first non-empty line without Markdown heading marks; excerpt =
/// the readable text that follows, flattened, up to [`EXCERPT_CHARS`].
/// Markup a reader wouldn't see in the preview (list marks, emphasis,
/// fences, table rules, block-call lines) stays out of the excerpt.
/// `s` on one line, cut to `max` characters.
/// A conversation's title (its first question) and excerpt (its last
/// message), each on one line.
pub(crate) fn chat_title_and_excerpt(messages: &[crate::memory::ChatMessage]) -> (String, String) {
    let first = messages
        .iter()
        .find(|m| m.role == crate::memory::Role::User)
        .map(|m| one_line(&m.text, 80))
        .unwrap_or_default();
    // A forgotten answer has no text: the excerpt is the message before it.
    let last = messages
        .iter()
        .rev()
        .find(|m| !m.text.trim().is_empty())
        .map(|m| one_line(&m.text, EXCERPT_CHARS))
        .unwrap_or_default();
    (first, last)
}

/// What a note gives the index (see `Workspace::index_parts`).
pub(crate) struct IndexParts {
    /// The title the note is listed under.
    pub title: String,
    /// The short text shown under the title in lists.
    pub excerpt: String,
    /// The search text, which the link index also reads.
    pub body: String,
    /// The links a board draws (arrows between cards), each `(src, dst)`
    /// once; none for every other kind.
    pub drawn: Vec<(String, String)>,
}

/// What a board gives the index: its live texts in reading order (top to
/// bottom, then left to right), the notes its cards stand for (phase 18,
/// deliverable 4a), each once, in the same order, and the links its arrows
/// draw between cards (deliverable 4b). The first text names the board, so
/// the name follows what the user sees at the top and never the random ids
/// the elements carry; the cards never name it.
struct BoardIndex {
    texts: Vec<String>,
    cards: Vec<String>,
    arrows: Vec<(String, String)>,
}

impl BoardIndex {
    /// Reads every element once. What is a card is decided by the board's
    /// own rule (`qn_canvas::card::card_note_in_json`: a live rectangle
    /// whose `customData.qnNote` is a note id); anything else is not.
    fn read(elements: &[(String, String)]) -> BoardIndex {
        let num = |v: &serde_json::Value, k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_f64)
                .filter(|n| n.is_finite())
                .unwrap_or(0.0)
        };
        // Texts and cards together, each with where it sits, so one sort
        // puts both in reading order.
        enum Found<'a> {
            Text(String),
            Card(&'a str),
        }
        let mut found: Vec<(f64, f64, &str, Found)> = Vec::new();
        let parsed: Vec<(&str, serde_json::Value)> = elements
            .iter()
            .filter_map(|(id, json)| Some((id.as_str(), serde_json::from_str(json).ok()?)))
            .collect();
        for (id, v) in &parsed {
            if v.get("isDeleted").and_then(serde_json::Value::as_bool) == Some(true) {
                continue;
            }
            let (y, x) = (num(v, "y"), num(v, "x"));
            if let Some(text) = v.get("text").and_then(serde_json::Value::as_str)
                && !text.trim().is_empty()
            {
                found.push((y, x, id, Found::Text(text.to_owned())));
            }
            if let Some(note) = qn_canvas::card::card_note_in_json(v) {
                found.push((y, x, id, Found::Card(note)));
            }
        }
        found.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.cmp(b.2))
        });
        let mut index = BoardIndex {
            texts: Vec::new(),
            cards: Vec::new(),
            arrows: board_arrows(&parsed),
        };
        // The same note pinned twice links once.
        let mut pinned = std::collections::HashSet::new();
        for (_, _, _, item) in found {
            match item {
                Found::Text(text) => index.texts.push(text),
                Found::Card(note) if pinned.insert(note) => index.cards.push(note.to_owned()),
                Found::Card(_) => {}
            }
        }
        index
    }

    /// The search text: the texts, then one link per card on a line of
    /// its own, which the link index reads like a link typed in a text.
    fn body(&self) -> String {
        let mut body = self.texts.join("\n");
        for note in &self.cards {
            body.push('\n');
            body.push_str(crate::links::LINK_OPEN);
            body.push_str(note);
            body.push_str("]]");
        }
        body
    }
}

/// The links a board's live arrows draw: an arrow whose two ends hold to
/// live cards of two different notes links them, the way its heads point
/// (an end head, or no head: start to end; a start head alone: end to
/// start; both: each way). Each link once, in a stable order. Which end
/// holds to which card is read by the board's own rule
/// (`qn_canvas::bind::bound_in_json`), so the two always agree.
fn board_arrows(parsed: &[(&str, serde_json::Value)]) -> Vec<(String, String)> {
    use qn_canvas::bind::{End, bound_in_json};
    let cards: HashMap<&str, &str> = parsed
        .iter()
        .filter_map(|(id, v)| Some((*id, qn_canvas::card::card_note_in_json(v)?)))
        .collect();
    let head = |v: &serde_json::Value, k: &str| v.get(k).is_some_and(|h| !h.is_null());
    let mut out = std::collections::BTreeSet::new();
    for (_, v) in parsed {
        let note = |end| bound_in_json(v, end).and_then(|c| cards.get(c).copied());
        let (Some(a), Some(b)) = (note(End::Start), note(End::End)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let (start_head, end_head) = (head(v, "startArrowhead"), head(v, "endArrowhead"));
        if end_head || !start_head {
            out.insert((a.to_owned(), b.to_owned()));
        }
        if start_head {
            out.insert((b.to_owned(), a.to_owned()));
        }
    }
    out.into_iter().collect()
}

/// The text on one line with single spaces, cut to `max` characters with
/// an ellipsis when longer.
pub(crate) fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= max {
        return joined;
    }
    let mut cut: String = joined.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// A text note's first line as the reader sees it, whole: the list keeps
/// the first 120 characters of it, a cover keeps the rest too.
pub(crate) fn full_title(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| unescape(l.trim_start_matches('#').trim_start_matches('!').trim()))
        .unwrap_or_default()
}

/// A note's title (its first line, up to 120 characters) and an excerpt
/// of the plain text after it, skipping code, formula and math blocks
/// (each closed only by its own kind of fence), block calls and table
/// rules.
pub(crate) fn title_and_excerpt(body: &str) -> (String, String) {
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.next();
    let title: String = full_title(body).chars().take(120).collect();
    let mut words = Vec::new();
    let mut fences = crate::fences::Fences::default();
    for line in lines {
        if !fences.prose(line) || is_block_call(line) || is_table_rule(line) {
            continue;
        }
        let text = plain_line(line);
        if !text.is_empty() {
            words.push(text);
        }
        if words.iter().map(String::len).sum::<usize>() > EXCERPT_CHARS * 2 {
            break;
        }
    }
    let excerpt: String = words.join(" ").chars().take(EXCERPT_CHARS).collect();
    (title, excerpt)
}

/// Text without Markdown's backslash escapes: "\\*todos\\*" reads "*todos*",
/// as the note shows it. A backslash before anything else stays.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            out.extend(chars.next());
        } else {
            out.push(c);
        }
    }
    out
}

/// `.box {Hipótese}`, `.var {x} {1}`: a call that opens a line.
fn is_block_call(line: &str) -> bool {
    let mut chars = line.chars();
    chars.next() == Some('.') && chars.next().is_some_and(char::is_alphabetic)
}

/// Whether a line is the `|---|---|` rule under a table's header.
fn is_table_rule(line: &str) -> bool {
    line.starts_with('|') && line.chars().all(|c| "|-: ".contains(c))
}

/// One line without its block marks and inline emphasis.
pub(crate) fn plain_line(line: &str) -> String {
    let mut l = line
        .trim_start_matches('#')
        .trim_start_matches('>')
        .trim_start();
    for mark in [
        "- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "- ", "* ", "+ ",
    ] {
        if let Some(rest) = l.strip_prefix(mark) {
            l = rest;
            break;
        }
    }
    let digits = l.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && l[digits..].starts_with(". ") {
        l = &l[digits + 2..];
    }
    // A call loses its dot before escapes are read, so an escaped dot
    // ("\\.csv") stays. Emphasis marks go; an escaped one ("\\*") is a
    // character and stays.
    l.split_whitespace()
        .map(|w| {
            let w = if is_block_call(w) { &w[1..] } else { w };
            let mut cleaned = String::with_capacity(w.len());
            let mut chars = w.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\\' if chars.peek().is_some_and(char::is_ascii_punctuation) => {
                        cleaned.extend(chars.next());
                    }
                    '*' | '`' | '|' => {}
                    c => cleaned.push(c),
                }
            }
            cleaned
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The header in `dir` now, when it is still the vault `known` came from
/// and no older than it; [`CoreError::StaleVault`] otherwise.
pub(crate) fn header_since(dir: &Path, known: &VaultHeader) -> Result<VaultHeader> {
    let disk = read_header(dir)?;
    if disk.vault_id != known.vault_id || disk.generation < known.generation {
        return Err(CoreError::StaleVault);
    }
    Ok(disk)
}

/// Reads the vault header from `dir`, or [`CoreError::NoVault`] if there is none.
pub(crate) fn read_header(dir: &Path) -> Result<VaultHeader> {
    let path = dir.join(HEADER_FILE);
    if !path.is_file() {
        return Err(CoreError::NoVault);
    }
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// Whether a header write is known to survive a power cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Written {
    /// The rename reached the disk.
    Durable,
    /// The new header is in place, but the folder did not confirm it: after
    /// a power cut the system may bring back the old one.
    Unconfirmed,
}

/// Writes atomically (temp file + rename) so a crash never leaves a
/// half-written header, which would lock the user out.
pub(crate) fn write_header(dir: &Path, header: &VaultHeader) -> Result<Written> {
    use std::io::Write;
    let tmp = dir.join(format!("{HEADER_FILE}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(header)?)?;
    // On disk before the rename, so a power cut cannot leave an empty
    // header in place of the old one.
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, dir.join(HEADER_FILE))?;
    Ok(sync_folder(dir))
}

#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_FOLDER_SYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes the rename itself durable. On Unix a folder is synced like a file,
/// and any failure there leaves the write unconfirmed. Elsewhere, Windows
/// included, nothing here confirms it: flushing a folder handle there is
/// not documented to make an earlier rename survive a power cut, so the
/// write is reported unconfirmed. A header write then leaves the oldest
/// accepted header where it was, and a change of keys or a relink stops
/// before the database is replaced. The Windows port is to bring a rename
/// that is documented to reach the disk (`MoveFileExW` with
/// `MOVEFILE_WRITE_THROUGH`), tested on a Windows runner.
pub(crate) fn sync_folder(dir: &Path) -> Written {
    #[cfg(test)]
    if FAIL_FOLDER_SYNC.with(std::cell::Cell::get) {
        return Written::Unconfirmed;
    }
    #[cfg(unix)]
    {
        match std::fs::File::open(dir).and_then(|d| d.sync_all()) {
            Ok(()) => Written::Durable,
            Err(_) => Written::Unconfirmed,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Written::Unconfirmed
    }
}

#[cfg(test)]
mod tests {
    use super::{FAIL_FOLDER_SYNC, SCRATCH_OWNER, Workspace, scratch_owner, title_and_excerpt};
    use crate::CoreError;
    use qn_crypto::KdfParams;

    const PW: &str = "correct horse battery staple 42";
    const PW2: &str = "another long passphrase here 99";
    const FAST: KdfParams = KdfParams::insecure_fast();

    /// Runs `act` on a disk whose folder never confirms a write.
    fn unconfirmed<T>(act: impl FnOnce() -> T) -> T {
        FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let done = act();
        FAIL_FOLDER_SYNC.with(|f| f.set(false));
        done
    }

    /// A file kept here that the manifest does not list yet (its write
    /// failed, and so did taking the file back) keeps its note too.
    #[test]
    fn a_note_with_an_unlisted_file_is_not_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let id = ws.create_note(None, crate::NoteKind::Doc).unwrap().id;
        let row = qn_store::AttachmentRow {
            id: "a1".into(),
            note_id: id.clone(),
            name: "artigo.pdf".into(),
            mime: "application/pdf".into(),
            size: 1,
            sha256: "00".into(),
            doi: None,
            key: vec![0],
            created_at: 0,
        };
        ws.store.put_attachment(&row, &[]).unwrap();
        assert!(!ws.discard_untouched(&id, None).unwrap());
        assert_eq!(ws.attachments(&id).unwrap().len(), 1);
    }

    /// A change kept while its search text could not be made is found
    /// after the same change is saved again, though nothing new is stored.
    #[test]
    fn saving_the_same_change_again_makes_the_owed_search_text() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let id = ws.create_note(None, crate::NoteKind::Doc).unwrap().id;
        ws.fail_summarize = true;
        assert!(ws.set_note_text(&id, "Glicemia em jejum").is_err());
        assert!(ws.search("glicemia").unwrap().is_empty());
        // The text is already stored: this save has nothing new to keep.
        let summary = ws.set_note_text(&id, "Glicemia em jejum").unwrap();
        assert_eq!(summary.title, "Glicemia em jejum");
        assert_eq!(ws.search("glicemia").unwrap().len(), 1);
        assert!(ws.summaries_owed.is_empty());
    }

    /// A move, pin, trash or restore the manifest cannot take is undone
    /// here too, so the next projection of the manifest finds nothing to
    /// put back and no other device is left believing otherwise.
    #[test]
    fn a_note_change_the_manifest_cannot_take_is_undone_here_too() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let f = ws.create_folder("Clínica", None).unwrap();
        let id = ws.create_note(None, crate::NoteKind::Doc).unwrap().id;
        let gone = ws.create_note(None, crate::NoteKind::Doc).unwrap().id;
        ws.trash_note(&gone).unwrap();
        let rows = |ws: &Workspace| (ws.store.note(&id).unwrap(), ws.store.note(&gone).unwrap());
        let before = rows(&ws);
        ws.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_manifest BEFORE INSERT ON manifest_updates \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(ws.trash_note(&id).is_err());
        assert!(!ws.trashed_everywhere(&id));
        assert!(ws.set_pinned(&id, true).is_err());
        assert!(ws.rename_note_folder(&id, Some(&f.id)).is_err());
        assert!(ws.restore_note(&gone).is_err());
        assert_eq!(rows(&ws), before);
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        // The manifest projected again agrees with the rows kept.
        ws.project_manifest().unwrap();
        assert_eq!(rows(&ws), before);
        assert!(ws.trashed_everywhere(&id));
    }

    /// A credential change whose folder sync failed is in use, but the
    /// header before it still opens if a power cut brings it back.
    #[test]
    fn an_unconfirmed_header_write_does_not_raise_the_floor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let old = std::fs::read(dir.path().join("vault.json")).unwrap();
        unconfirmed(|| ws.change_password(PW, PW2, FAST)).unwrap();
        // The change is in use in this handle, and the floor stayed put.
        let old_generation = serde_json::from_slice::<super::VaultHeader>(&old)
            .unwrap()
            .generation;
        assert!(ws.header.generation > old_generation);
        let seen = ws.store.meta("seen_generation").unwrap().unwrap();
        assert_eq!(seen, old_generation.to_be_bytes());
        drop(ws);
        // The power cut brings the old header back: it still opens.
        std::fs::write(dir.path().join("vault.json"), &old).unwrap();
        drop(Workspace::unlock(dir.path(), PW).unwrap());
    }

    /// New words were typed back, and then a power cut brings back the
    /// header from before them: the paper does not open it, so the vault
    /// asks again instead of taking the words for checked.
    #[test]
    fn words_checked_on_a_header_a_power_cut_undid_are_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let old = std::fs::read(dir.path().join("vault.json")).unwrap();
        let words = unconfirmed(|| ws.replace_unchecked_words(PW)).unwrap();
        ws.check_words(words.expose()).unwrap();
        assert!(!ws.words_unchecked().unwrap());
        drop(ws);
        std::fs::write(dir.path().join("vault.json"), &old).unwrap();
        let ws = Workspace::unlock(dir.path(), PW).unwrap();
        assert!(ws.words_unchecked().unwrap());
    }

    /// A link cut right after its database took the words, before anything
    /// else was kept there: they are not asked for at the next unlock.
    #[test]
    fn a_link_cut_after_its_words_does_not_ask_for_them() {
        let first = tempfile::tempdir().unwrap();
        let (ws, words) = Workspace::create(first.path(), PW, FAST).unwrap();
        let second = tempfile::tempdir().unwrap();
        let dir = second.path().join("vault");
        let linked = Workspace::link(&dir, ws.header().clone(), words.expose(), PW2, FAST).unwrap();
        linked.store.delete_meta("seen_generation").unwrap();
        drop(linked);
        let ws = Workspace::unlock(&dir, PW2).unwrap();
        assert!(!ws.words_unchecked().unwrap());
    }

    /// A floor that cannot be saved after a confirmed write does not undo
    /// what is already on disk: the call succeeds, this handle uses the new
    /// header, and a new recovery phrase reaches the caller. The floor stays
    /// put, like after an unconfirmed write.
    #[test]
    fn a_floor_that_cannot_be_saved_keeps_the_new_header_and_the_new_phrase() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, old_phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let before = ws.store.meta("seen_generation").unwrap();
        ws.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER no_floor_i BEFORE INSERT ON meta \
                 WHEN NEW.key = 'seen_generation' BEGIN SELECT RAISE(ABORT, 'full'); END; \
                 CREATE TEMP TRIGGER no_floor_u BEFORE UPDATE ON meta \
                 WHEN NEW.key = 'seen_generation' BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
            .unwrap();
        ws.change_password(PW, PW2, FAST).unwrap();
        let phrase = ws.rotate_recovery(PW2).unwrap();
        // This handle holds exactly the header on disk.
        let disk: super::VaultHeader =
            serde_json::from_slice(&std::fs::read(dir.path().join("vault.json")).unwrap()).unwrap();
        assert_eq!(ws.header.generation, disk.generation);
        assert_eq!(ws.store.meta("seen_generation").unwrap(), before);
        // A later change on the same handle still goes through.
        ws.change_password(PW2, PW, FAST).unwrap();
        drop(ws);
        // The phrase that came back is the one that recovers the vault.
        drop(Workspace::recover(dir.path(), phrase.expose(), PW2, FAST).unwrap());
        assert!(Workspace::recover(dir.path(), old_phrase.expose(), PW2, FAST).is_err());
    }

    /// The same change with a confirmed write raises the floor at once.
    #[test]
    fn a_confirmed_header_write_raises_the_floor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let old = std::fs::read(dir.path().join("vault.json")).unwrap();
        ws.change_password(PW, PW2, FAST).unwrap();
        let seen = ws.store.meta("seen_generation").unwrap().unwrap();
        assert_eq!(seen, ws.header.generation.to_be_bytes());
        drop(ws);
        std::fs::write(dir.path().join("vault.json"), &old).unwrap();
        assert!(matches!(
            Workspace::unlock(dir.path(), PW),
            Err(CoreError::StaleVault)
        ));
    }

    #[test]
    fn a_scratch_owner_that_cannot_be_saved_is_an_error_and_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let key = qn_crypto::Key32::from_bytes(qn_crypto::random_bytes().unwrap());
        let store = qn_store::Store::open(&dir.path().join("cofre.db"), &key).unwrap();
        store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_owner BEFORE INSERT ON meta \
                 WHEN NEW.key = 'scratch_owner' BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
            .unwrap();
        assert!(scratch_owner(&store).is_err());
        assert_eq!(store.meta(SCRATCH_OWNER).unwrap(), None);
        store.run_sql_for_tests("DROP TRIGGER fail_owner;").unwrap();
        let first = scratch_owner(&store).unwrap();
        assert_eq!(scratch_owner(&store).unwrap(), first);
        assert_eq!(
            store.meta(SCRATCH_OWNER).unwrap().as_deref(),
            Some(&first[..])
        );
    }

    #[test]
    fn titles_come_from_the_first_line() {
        let (t, e) = title_and_excerpt("\n# Plano  \n\nprimeiro\nsegundo");
        assert_eq!(t, "Plano");
        assert_eq!(e, "primeiro segundo");
        assert_eq!(title_and_excerpt("").0, "");
    }

    #[test]
    fn escaped_marks_read_as_the_note_shows_them() {
        let (t, e) = title_and_excerpt(
            "# \\.pdf para \\*todos\\* p \\< 0,05\n\ncusto \\$5 e **forte** C:\\Users",
        );
        assert_eq!(t, ".pdf para *todos* p < 0,05");
        assert_eq!(e, "custo $5 e forte C:\\Users");
        // An escaped dot stays; only a real call loses its dot.
        let (_, e) = title_and_excerpt("# T\n\nGuardado em \\.csv e .var real");
        assert_eq!(e, "Guardado em .csv e var real");
    }

    #[test]
    fn excerpts_skip_markup_the_reader_does_not_see() {
        let body = "# Aula\n\n.box {Objetivo} type:{tip}\n    Reconhecer **perfis**.\n\n\
                    1. Quente .var e seco\n- [x] frutas\n> nota `x`\n\n```py\ncode()\n```\n\n\
                    | a | b |\n|:--|--:|\n| 1 | 2 |";
        let (t, e) = title_and_excerpt(body);
        assert_eq!(t, "Aula");
        assert_eq!(
            e,
            "Reconhecer perfis. Quente var e seco frutas nota x a b 1 2"
        );
    }
}
