//! Postgres (and pgrust) storage.
//!
//! The SQL sticks to the plain core every Postgres-compatible engine has:
//! no ON CONFLICT, no RETURNING, no writable CTEs, no SKIP LOCKED. pgrust is
//! young (v0.4-beta) and this keeps us on ground it is most likely to cover.
//! Races are not resolved in SQL: the server already serialises appends per
//! document, and the few global counters here are guarded by a mutex.

use std::str::FromStr;

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use qn_sync_proto::{
    AccountId, DSA_KEY_PINNED, DeviceInfo, DocId, Fixed, ItemKind, Role, SubIntent, UpdateId,
};
use tokio_postgres::NoTls;

use crate::limits::{Ceiling, passed};
use crate::repo::{
    Access, Appended, ClosedAccount, DOC_DELETED, DeletedAccount, Deletion, DeviceId, EnvelopeCaps,
    INBOX_FULL, MAX_DEVICES, Repo, RepoError, RepoResult, SENT_FULL, Settling, StoredEnvelope,
    StoredItem, now,
};

/// Ordered migrations. Never edit one that shipped; append a new one.
const MIGRATIONS: &[&[&str]] = &[
    &[
        "CREATE TABLE IF NOT EXISTS qn_accounts (
        id BYTEA PRIMARY KEY,
        identity BYTEA NOT NULL,
        created_at BIGINT NOT NULL
    )",
        "CREATE TABLE IF NOT EXISTS qn_devices (
        id BYTEA PRIMARY KEY,
        account BYTEA NOT NULL REFERENCES qn_accounts(id),
        cert BYTEA NOT NULL,
        revoked BOOLEAN NOT NULL DEFAULT FALSE,
        created_at BIGINT NOT NULL
    )",
        "CREATE TABLE IF NOT EXISTS qn_headers (
        lookup BYTEA PRIMARY KEY,
        account BYTEA NOT NULL REFERENCES qn_accounts(id),
        blob BYTEA NOT NULL,
        updated_at BIGINT NOT NULL
    )",
        "CREATE TABLE IF NOT EXISTS qn_docs (
        id BYTEA PRIMARY KEY,
        owner BYTEA NOT NULL REFERENCES qn_accounts(id),
        head BIGINT NOT NULL DEFAULT 0,
        created_at BIGINT NOT NULL
    )",
        "CREATE TABLE IF NOT EXISTS qn_members (
        doc BYTEA NOT NULL REFERENCES qn_docs(id),
        account BYTEA NOT NULL,
        PRIMARY KEY (doc, account)
    )",
        "CREATE TABLE IF NOT EXISTS qn_updates (
        doc BYTEA NOT NULL REFERENCES qn_docs(id),
        seq BIGINT NOT NULL,
        device BYTEA NOT NULL,
        update_id BYTEA NOT NULL,
        data BYTEA NOT NULL,
        created_at BIGINT NOT NULL,
        PRIMARY KEY (doc, seq),
        UNIQUE (doc, device, update_id)
    )",
        "CREATE TABLE IF NOT EXISTS qn_envelopes (
        id BIGINT PRIMARY KEY,
        recipient BYTEA NOT NULL,
        sender BYTEA NOT NULL,
        payload BYTEA NOT NULL,
        created_at BIGINT NOT NULL
    )",
        "CREATE INDEX IF NOT EXISTS qn_envelopes_by_recipient ON qn_envelopes (recipient, id)",
        "CREATE TABLE IF NOT EXISTS qn_counters (name TEXT PRIMARY KEY, value BIGINT NOT NULL)",
    ],
    &[
        // Protocol 2: member roles, typed log items, device revocation by the
        // account itself, and header generations against rollback.
        "ALTER TABLE qn_members ADD COLUMN role SMALLINT NOT NULL DEFAULT 1",
        "ALTER TABLE qn_updates ADD COLUMN kind SMALLINT NOT NULL DEFAULT 0",
        "ALTER TABLE qn_devices ADD COLUMN revoke_sig BYTEA",
        "ALTER TABLE qn_devices ADD COLUMN last_seen BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE qn_headers ADD COLUMN generation BIGINT NOT NULL DEFAULT 0",
    ],
    &[
        // Protocol 3: the log's head at each member's latest grant, so a
        // removal sent after a key epoch cannot undo a later share.
        "ALTER TABLE qn_members ADD COLUMN granted_at BIGINT NOT NULL DEFAULT 0",
    ],
    &[
        // The writer's generation: each claim of the database raises it,
        // and every write checks it (see `PgRepo::claim_sole_writer`). A
        // restore of a copy made before this step creates the table itself,
        // already above the generation of before (deploy/backup/restore.sh),
        // so the first row goes in only when there is none: one row, always.
        "CREATE TABLE IF NOT EXISTS qn_writer (generation BIGINT NOT NULL)",
        "INSERT INTO qn_writer (generation) SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM qn_writer)",
    ],
    &[
        // Protocol 4: an account closed for good (0 while it is open).
        "ALTER TABLE qn_accounts ADD COLUMN closed_at BIGINT NOT NULL DEFAULT 0",
    ],
    &[
        // Protocol 5: documents deleted for good, whose ids are never used
        // again, and the document a share's envelope hands over, so deleting
        // the document takes the envelope too.
        "CREATE TABLE IF NOT EXISTS qn_deleted_docs (
        id BYTEA PRIMARY KEY,
        owner BYTEA NOT NULL
    )",
        "ALTER TABLE qn_envelopes ADD COLUMN doc BYTEA",
        "CREATE INDEX IF NOT EXISTS qn_envelopes_by_doc ON qn_envelopes (doc)",
    ],
    &[
        // Protocol 7: each account's ML-KEM card, opaque to the server
        // (each app checks it against the identity it pinned).
        "ALTER TABLE qn_accounts ADD COLUMN kem_card BYTEA",
    ],
    &[
        // Protocol 9: each account's ML-DSA-87 key, pinned from the first
        // card that carries one and never changed or dropped after.
        "ALTER TABLE qn_accounts ADD COLUMN dsa_key BYTEA",
    ],
    &[
        // Protocol 12: what each account's documents keep, against its
        // ceilings (phase 14, deliverable 1). Kept up to date in the same
        // step as every write to a log, and counted once here from what is
        // already stored.
        "ALTER TABLE qn_accounts ADD COLUMN used_bytes BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE qn_accounts ADD COLUMN used_items BIGINT NOT NULL DEFAULT 0",
        RECOUNT_USAGE,
        // And the owner's sealed receipt of a deletion, for the owner's
        // devices that still list the note (none for documents deleted
        // before it).
        "ALTER TABLE qn_deleted_docs ADD COLUMN receipt BYTEA",
        // And what each sender has waiting, counted at every envelope.
        "CREATE INDEX IF NOT EXISTS qn_envelopes_by_sender ON qn_envelopes (sender)",
    ],
    &[
        // Protocol 13: a document kept only until its device settles it
        // (an attached file's pieces while they upload), when it was last
        // written to or followed to send to, and the head at which an
        // untouched one was last emptied (phase 14, deliverable 1).
        // Documents from before stay kept for good: the server cannot tell
        // which were uploads that never finished.
        "ALTER TABLE qn_docs ADD COLUMN provisional BOOLEAN NOT NULL DEFAULT FALSE",
        "ALTER TABLE qn_docs ADD COLUMN touched_at BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE qn_docs ADD COLUMN reaped_head BIGINT NOT NULL DEFAULT 0",
        // A plain index (no partial one, which pgrust may not take): the
        // emptying pass reads provisional documents by when they were
        // touched.
        "CREATE INDEX IF NOT EXISTS qn_docs_provisional ON qn_docs (provisional, touched_at)",
    ],
    &[
        // Protocol 14: the log's generation (phase 14, deliverable 7b), one
        // row made the first time a device logs in. The nightly backup
        // leaves this table's row out, so data brought back from it gets a
        // new generation, and every device sends again what was lost.
        "CREATE TABLE IF NOT EXISTS qn_log_generation (value BYTEA NOT NULL)",
    ],
];

/// Counts what each account's documents keep from the logs themselves:
/// once when protocol 12 adds the counters, and in tests to check that
/// the counters kept step by step agree with a fresh count.
const RECOUNT_USAGE: &str = "UPDATE qn_accounts SET
            used_bytes = COALESCE((SELECT SUM(octet_length(u.data)) FROM qn_updates u
                JOIN qn_docs d ON d.id = u.doc WHERE d.owner = qn_accounts.id), 0),
            used_items = (SELECT COUNT(*) FROM qn_updates u
                JOIN qn_docs d ON d.id = u.doc WHERE d.owner = qn_accounts.id)";

const TABLES: &[&str] = &[
    "qn_log_generation",
    "qn_deleted_docs",
    "qn_envelopes",
    "qn_updates",
    "qn_members",
    "qn_docs",
    "qn_headers",
    "qn_devices",
    "qn_accounts",
    "qn_counters",
    "qn_writer",
    "qn_schema",
];

/// A database error as a [`RepoError::Db`] with its message.
fn db(e: impl std::fmt::Display) -> RepoError {
    RepoError::Db(e.to_string())
}

/// Whether the account `id` is known and closed, read inside `t`.
async fn account_closed(t: &deadpool_postgres::Transaction<'_>, id: &[u8]) -> RepoResult<bool> {
    Ok(
        t.query_opt("SELECT closed_at FROM qn_accounts WHERE id = $1", &[&id])
            .await
            .map_err(db)?
            .is_some_and(|r| r.get::<_, i64>(0) != 0),
    )
}

/// A count kept in a `BIGINT` column, from a `u64` (ceilings past
/// `i64::MAX` are as good as none).
fn big(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// What the log of document `id` keeps among items that `filter` (SQL on
/// `qn_updates`, after `doc = $1`) selects: bytes and items, read inside
/// `t`.
async fn log_size(
    t: &deadpool_postgres::Transaction<'_>,
    id: &[u8],
    filter: &str,
    params: &[&(dyn tokio_postgres::types::ToSql + Sync)],
) -> RepoResult<(i64, i64)> {
    let sql = format!(
        "SELECT COALESCE(SUM(octet_length(data)), 0), COUNT(*) FROM qn_updates WHERE doc = $1{filter}"
    );
    let mut all: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = vec![&id];
    all.extend_from_slice(params);
    let r = t.query_one(sql.as_str(), &all).await.map_err(db)?;
    Ok((r.get(0), r.get(1)))
}

/// Adds `bytes` and `items` (either may be negative) to what `owner`'s
/// documents keep, inside `t`. With a `ceiling`, and only when the change
/// grows something, the change goes in only if it stays under it; past it,
/// [`RepoError::OverQuota`] names which ceiling and nothing changed (the
/// caller's transaction is dropped). One conditional `UPDATE`, so the
/// check and the count are one step even with two pushes at once.
///
/// A ceiling with its own room (`own_log`, the folder list's small
/// changes) gets a second chance when the account check fails: the change
/// still goes in, counted as usual, if document `doc`'s own log stays
/// within that room once it is in. So a full account can still record a
/// deletion in its folder list, and the list's own log bounds what this
/// lets through (see [`Quotas::manifest_ceiling`](crate::limits::Quotas)).
/// The log's size is read only on that path, never on an accepted push.
async fn add_usage(
    t: &deadpool_postgres::Transaction<'_>,
    owner: &[u8],
    doc: &[u8],
    bytes: i64,
    items: i64,
    ceiling: Option<Ceiling>,
) -> RepoResult<()> {
    let Some(c) = ceiling.filter(|_| bytes > 0 || items > 0) else {
        t.execute(
            "UPDATE qn_accounts SET used_bytes = used_bytes + $2, used_items = used_items + $3 WHERE id = $1",
            &[&owner, &bytes, &items],
        )
        .await
        .map_err(db)?;
        return Ok(());
    };
    let changed = t
        .execute(
            // The casts pin the types: `$2 <= 0` alone would make them int4.
            "UPDATE qn_accounts SET used_bytes = used_bytes + $2::int8, used_items = used_items + $3::int8
             WHERE id = $1 AND ($2::int8 <= 0 OR used_bytes + $2::int8 <= $4)
               AND ($3::int8 <= 0 OR used_items + $3::int8 <= $5)",
            &[&owner, &bytes, &items, &big(c.bytes), &big(c.items)],
        )
        .await
        .map_err(db)?;
    if changed == 1 {
        return Ok(());
    }
    // Refused: say which ceiling, from what the account keeps now
    // (read before the folder list's own room adds the change).
    let used = t
        .query_opt(
            "SELECT used_bytes, used_items FROM qn_accounts WHERE id = $1",
            &[&owner],
        )
        .await
        .map_err(db)?
        .map(|r| (r.get::<_, i64>(0), r.get::<_, i64>(1)))
        .unwrap_or((0, 0));
    // The folder list's own room: its own log, with the change in, within
    // what the ceiling grants it. The count goes in first, which locks the
    // account's row, then the document's row is locked (the order every
    // write takes them), so two pushes to the list cannot both read the old
    // size; if the log has no room, the error drops the transaction and the
    // count with it.
    if let Some((room_bytes, room_items)) = c.own_log {
        t.execute(
            "UPDATE qn_accounts SET used_bytes = used_bytes + $2, used_items = used_items + $3 WHERE id = $1",
            &[&owner, &bytes, &items],
        )
        .await
        .map_err(db)?;
        t.execute("UPDATE qn_docs SET head = head WHERE id = $1", &[&doc])
            .await
            .map_err(db)?;
        let (log_bytes, log_items) = log_size(t, doc, "", &[]).await?;
        let fits = |now: i64, by: i64, room: u64| by <= 0 || now.saturating_add(by) <= big(room);
        if fits(log_bytes, bytes, room_bytes) && fits(log_items, items, room_items) {
            return Ok(());
        }
    }
    // Only a measure that grows can pass its ceiling: a fold that frees
    // items is not refused for the items an account already has.
    let grown = |now: i64, by: i64| {
        if by > 0 {
            now.saturating_add(by).max(0) as u64
        } else {
            0
        }
    };
    let after = (grown(used.0, bytes), grown(used.1, items));
    Err(RepoError::OverQuota(
        passed(after, c).unwrap_or(qn_sync_proto::QuotaLimit::Storage),
    ))
}

/// Closes `account` inside transaction `t` (see [`Repo::close_account`]):
/// logins are refused from then on, its devices revoked and what it owned
/// deleted. `None` if it was already closed. The caller holds the counters
/// mutex and commits.
async fn close_rows(
    t: &deadpool_postgres::Transaction<'_>,
    account: AccountId,
) -> RepoResult<Option<ClosedAccount>> {
    let acc = account.0.as_slice();
    let open = t
        .query_opt("SELECT closed_at FROM qn_accounts WHERE id = $1", &[&acc])
        .await
        .map_err(db)?
        .is_some_and(|r| r.get::<_, i64>(0) == 0);
    if !open {
        return Ok(None);
    }
    // The card goes with the account: no one seals for it again. Its
    // pinned ML-DSA key goes too: a closed account never logs in, so
    // nothing needs it, and a login with a close record from before
    // ML-DSA then hears "closed" (and confirms) instead of a refusal.
    t.execute(
        "UPDATE qn_accounts SET closed_at = $2, kem_card = NULL, dsa_key = NULL WHERE id = $1",
        &[&acc, &now().max(1)],
    )
    .await
    .map_err(db)?;
    let mut out = ClosedAccount::default();
    for r in t
        .query(
            "SELECT id FROM qn_devices WHERE account = $1 ORDER BY id",
            &[&acc],
        )
        .await
        .map_err(db)?
    {
        out.devices.push(fixed(r.get(0))?);
    }
    t.execute(
        "UPDATE qn_devices SET revoked = TRUE WHERE account = $1",
        &[&acc],
    )
    .await
    .map_err(db)?;
    t.execute("DELETE FROM qn_headers WHERE account = $1", &[&acc])
        .await
        .map_err(db)?;
    // Locking the rows waits for an append already writing to one of
    // these documents, and holds back the next until this commits; the
    // deletes below then see every update that made it in.
    let docs = t
        .query(
            "SELECT id FROM qn_docs WHERE owner = $1 ORDER BY id FOR UPDATE",
            &[&acc],
        )
        .await
        .map_err(db)?;
    for r in docs {
        let id: Vec<u8> = r.get(0);
        let members = delete_doc_rows(t, &id, acc).await?;
        out.docs.push((fixed(id)?, members));
    }
    t.execute("DELETE FROM qn_members WHERE account = $1", &[&acc])
        .await
        .map_err(db)?;
    t.execute("DELETE FROM qn_envelopes WHERE recipient = $1", &[&acc])
        .await
        .map_err(db)?;
    t.execute("DELETE FROM qn_deleted_docs WHERE owner = $1", &[&acc])
        .await
        .map_err(db)?;
    Ok(Some(out))
}

/// Deletes one document's log, members and row inside `t`, in the order
/// the foreign keys need, takes what its log kept off its owner's count,
/// and returns the members it had (sorted). Shared by closing an account
/// and deleting one document.
async fn delete_doc_rows(
    t: &deadpool_postgres::Transaction<'_>,
    id: &[u8],
    owner: &[u8],
) -> RepoResult<Vec<AccountId>> {
    let (bytes, items) = log_size(t, id, "", &[]).await?;
    add_usage(t, owner, id, -bytes, -items, None).await?;
    let mut members = Vec::new();
    for m in t
        .query(
            "SELECT account FROM qn_members WHERE doc = $1 ORDER BY account",
            &[&id],
        )
        .await
        .map_err(db)?
    {
        members.push(fixed(m.get(0))?);
    }
    for sql in [
        "DELETE FROM qn_updates WHERE doc = $1",
        "DELETE FROM qn_members WHERE doc = $1",
        "DELETE FROM qn_docs WHERE id = $1",
    ] {
        t.execute(sql, &[&id]).await.map_err(db)?;
    }
    Ok(members)
}

/// A fixed-length id read from a `bytea` column; a `Db` error when its length is wrong.
fn fixed<const N: usize>(v: Vec<u8>) -> RepoResult<Fixed<N>> {
    Fixed::try_from(v.as_slice()).map_err(|_| RepoError::Db("bad id length in database".into()))
}

/// The lock key of [`PgRepo::claim_sole_writer`] ("QNSYNC" in ASCII).
const SOLE_WRITER_LOCK: i64 = 0x514E_5359_4E43;

/// The lock key of the schema ("QNMIGR" in ASCII): held by [`PgRepo::migrate`]
/// while it reads the schema version and runs the steps, and by
/// `deploy/backup/restore.sh` for its whole transaction. So a server started
/// half way through a restore waits for it, then migrates the restored
/// database, instead of reading the version of the database being replaced
/// and skipping the steps an older copy still needs (CodeRabbit on PR 100).
/// A key of its own, not the writer's: a server of the previous version
/// still holding the writer's lock must not stop the new one migrating
/// (each step fences it out, see [`PgRepo::migrate`]).
const SCHEMA_LOCK: i64 = 0x514E_4D49_4752;

/// How long a starting server waits for a restore or another server's
/// migration to end before it gives up.
const SCHEMA_WAIT: &str = "30min";

/// Held while this process is the database's one writer.
pub struct SoleWriter {
    client: deadpool_postgres::ClientWrapper,
    pid: i32,
}

impl SoleWriter {
    /// Whether the session holding the claim is gone (the database closed
    /// it, or the network did): the claim went with it, and another server
    /// may now take the database. Writes are refused by then anyway once
    /// another server claims it (see [`PgRepo::claim_sole_writer`]); the
    /// server stops when it sees this.
    pub fn lost(&self) -> bool {
        self.client.is_closed()
    }

    /// The database session that holds the claim. Tests only.
    #[doc(hidden)]
    pub fn session_for_tests(&self) -> i32 {
        self.pid
    }
}

/// What a server's writes fail with before it claims the database.
const UNCLAIMED: &str = "this Quark Notes sync server has not claimed the database (claim_sole_writer); it does not write to it";

/// What a fenced server's writes fail with.
const FENCED: &str =
    "another Quark Notes sync server took over this database; this one no longer writes to it";

pub struct PgRepo {
    pool: Pool,
    counters: tokio::sync::Mutex<()>,
    /// The writer generation this process claimed (0: none claimed yet;
    /// writes are refused until a claim, see [`PgRepo::fence`]).
    generation: std::sync::atomic::AtomicI64,
    /// Tests that drive the storage or a server directly may write without
    /// a claim ([`PgRepo::writing_without_claim_for_tests`]). Never set in
    /// the server binary.
    unclaimed_writes: bool,
}

/// Opens a transaction named `$t` on a pooled connection and fences it
/// (see [`PgRepo::fence`]): every write in this file starts this way. The
/// connection lives, hidden, until the end of the caller's block.
macro_rules! fenced_tx {
    ($repo:ident, $t:ident) => {
        let mut c = $repo.pool.get().await.map_err(db)?;
        let $t = c.transaction().await.map_err(db)?;
        $repo.fence(&$t).await?;
    };
}

impl PgRepo {
    /// Connects with a `postgres://` URL (or key=value string) and runs the
    /// migrations. TLS to the database is not configured: keep the database
    /// on a private network or a Unix socket next to the server.
    pub async fn connect(url: &str) -> RepoResult<Self> {
        let me = Self::open_pool(url)?;
        me.migrate().await?;
        Ok(me)
    }

    /// Connects for a maintenance command (`apagar-contas`) and claims the
    /// database before anything else: a server that still serves it keeps
    /// it, and the command refuses without touching it. [`PgRepo::connect`]
    /// migrates first, and a migration fences whatever server still writes
    /// (the step a new version takes over with); a command run beside the
    /// live server must not do that. The claim then brings an older copy
    /// up to date itself, with the database already its own.
    ///
    /// > Analogy: the janitor knocks before entering; the new tenant moves
    /// > in with the key.
    pub async fn connect_for_maintenance(url: &str) -> RepoResult<(Self, SoleWriter)> {
        let me = Self::open_pool(url)?;
        let writer = me.claim_sole_writer().await?;
        Ok((me, writer))
    }

    /// The connection pool for `url`, with no migration and no claim.
    fn open_pool(url: &str) -> RepoResult<Self> {
        let cfg = tokio_postgres::Config::from_str(url).map_err(db)?;
        let mgr = Manager::from_config(
            cfg,
            NoTls,
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        let pool = Pool::builder(mgr).max_size(16).build().map_err(db)?;
        let me = Self {
            pool,
            counters: tokio::sync::Mutex::new(()),
            generation: std::sync::atomic::AtomicI64::new(0),
            unclaimed_writes: false,
        };
        Ok(me)
    }

    /// Claims this database for this server process, until the returned
    /// guard is dropped (the server keeps it for as long as it runs).
    ///
    /// One process per database: what keeps key epochs one per version,
    /// edits behind the newest key and grants and removals in order is the
    /// per-document turn and the newest key version each process keeps in
    /// memory. A second process writing to the same database would check
    /// against its own memory and let through what the first one already
    /// turned back. So a second server pointed at a claimed database fails
    /// to start, instead of quietly weakening those checks. The claim is a
    /// session lock in the database: if the process dies, its connection
    /// closes and the claim goes with it.
    ///
    /// The lock alone would not do if its session closed while the process
    /// lived on (the database or the network dropped it): another server
    /// could then claim the database while this one still wrote through its
    /// other connections. So each claim also raises the writer generation,
    /// and every write checks, inside its own transaction and with the row
    /// locked for share, that the generation is still the one it claimed:
    /// once another server has claimed the database, this one's writes
    /// fail. A claim waits for the writes already under way to finish.
    pub async fn claim_sole_writer(&self) -> RepoResult<SoleWriter> {
        // Out of the pool from the start: whatever happens below, dropping
        // this connection closes the session, so a lock taken here never
        // goes back to the pool still held (which would make the next claim
        // see "another server" where there is none).
        let mut c = deadpool_postgres::Object::take(self.pool.get().await.map_err(db)?);
        let held: bool = c
            .query_one("SELECT pg_try_advisory_lock($1)", &[&SOLE_WRITER_LOCK])
            .await
            .map_err(db)?
            .get(0);
        if !held {
            return Err(RepoError::Db(
                "another Quark Notes sync server already uses this database; run one server process per database".into(),
            ));
        }
        let pid: i32 = c
            .query_one("SELECT pg_backend_pid()", &[])
            .await
            .map_err(db)?
            .get(0);
        // A restore that ran between this process's migrations and this
        // claim may have brought back an older copy, with steps it still
        // needs. No restore runs while this lock is held (restore.sh takes
        // it too), so the version read now is the one this server serves.
        let version: i64 = c
            .query_one("SELECT version FROM qn_schema", &[])
            .await
            .map_err(db)?
            .get(0);
        if version < MIGRATIONS.len() as i64 {
            self.migrate().await?;
        }
        let t = c.transaction().await.map_err(db)?;
        t.execute("UPDATE qn_writer SET generation = generation + 1", &[])
            .await
            .map_err(db)?;
        let generation: i64 = t
            .query_one("SELECT generation FROM qn_writer", &[])
            .await
            .map_err(db)?
            .get(0);
        t.commit().await.map_err(db)?;
        self.generation
            .store(generation, std::sync::atomic::Ordering::SeqCst);
        // Dropping the guard closes this connection, which ends the session
        // and releases the lock.
        Ok(SoleWriter { client: c, pid })
    }

    /// Lets this repository write without claiming the database, for tests
    /// that drive the storage or a server directly and start several of
    /// them one after another on the same database. The server binary
    /// never calls this: it claims the database before serving.
    #[doc(hidden)]
    pub fn writing_without_claim_for_tests(mut self) -> Self {
        self.unclaimed_writes = true;
        self
    }

    /// Fails the write in `t` unless this process holds the database's
    /// writer claim: before any claim (a server embedded without
    /// [`PgRepo::claim_sole_writer`] would otherwise write beside the
    /// claimed one, with checks kept in another memory), and once another
    /// server has claimed the database after this one. The row stays
    /// locked for share until `t` ends, so a claim cannot slip in between
    /// this check and the commit.
    async fn fence(&self, t: &deadpool_postgres::Transaction<'_>) -> RepoResult<()> {
        let mine = self.generation.load(std::sync::atomic::Ordering::SeqCst);
        if mine == 0 {
            if self.unclaimed_writes {
                return Ok(());
            }
            tracing::error!("{UNCLAIMED}");
            return Err(RepoError::Db(UNCLAIMED.into()));
        }
        let now: Option<i64> = t
            .query_opt("SELECT generation FROM qn_writer FOR SHARE", &[])
            .await
            .map_err(db)?
            .map(|r| r.get(0));
        if now != Some(mine) {
            tracing::error!("{FENCED}");
            return Err(RepoError::Db(FENCED.into()));
        }
        Ok(())
    }

    /// Runs one write statement in a fenced transaction of its own, under
    /// the same mutex as closing an account and the counters, and returns
    /// how many rows it changed.
    async fn write_locked(
        &self,
        sql: &str,
        params: &[&(dyn tokio_postgres::types::ToSql + Sync)],
    ) -> RepoResult<u64> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let changed = t.execute(sql, params).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(changed)
    }

    /// Runs the migrations this database has not had yet, each with its version bump in
    /// one transaction, under the schema lock (see [`SCHEMA_LOCK`]): a restore or
    /// another server's migration under way is waited for, so the version read
    /// here is the one of the database the steps then change.
    ///
    /// > Analogy: the builder waits for the movers to finish before measuring
    /// > the room; measured mid-move, the plan would fit the old furniture.
    async fn migrate(&self) -> RepoResult<()> {
        // Out of the pool, as in `claim_sole_writer`: dropping it ends the
        // session and the lock with it, so the lock never goes back to the
        // pool still held.
        let mut c = deadpool_postgres::Object::take(self.pool.get().await.map_err(db)?);
        let free: bool = c
            .query_one("SELECT pg_try_advisory_lock($1)", &[&SCHEMA_LOCK])
            .await
            .map_err(db)?
            .get(0);
        if !free {
            tracing::info!("a restore or another server's migration is under way; waiting for it");
            c.batch_execute(&format!("SET statement_timeout = '{SCHEMA_WAIT}'"))
                .await
                .map_err(db)?;
            c.query_one("SELECT pg_advisory_lock($1)", &[&SCHEMA_LOCK])
                .await
                .map_err(|e| {
                    RepoError::Db(format!(
                        "a restore or another server's migration kept the schema busy past {SCHEMA_WAIT}: {e}"
                    ))
                })?;
            c.batch_execute("RESET statement_timeout")
                .await
                .map_err(db)?;
        }
        c.batch_execute("CREATE TABLE IF NOT EXISTS qn_schema (version BIGINT NOT NULL)")
            .await
            .map_err(db)?;
        let rows = c
            .query("SELECT version FROM qn_schema", &[])
            .await
            .map_err(db)?;
        let current = match rows.first() {
            Some(r) => r.get::<_, i64>(0) as usize,
            None => {
                c.execute("INSERT INTO qn_schema (version) VALUES (0)", &[])
                    .await
                    .map_err(db)?;
                0
            }
        };
        // The step that makes the writer table: the ones after it fence.
        let writer_made = MIGRATIONS
            .iter()
            .position(|steps| {
                steps
                    .iter()
                    .any(|q| q.contains("CREATE TABLE IF NOT EXISTS qn_writer"))
            })
            .unwrap_or(usize::MAX);
        for (i, steps) in MIGRATIONS.iter().enumerate().skip(current) {
            let t = c.transaction().await.map_err(db)?;
            // A server of the previous version may still be writing (the
            // new one started before the old one stopped). Raising the
            // writer generation first fences it out for good: this waits
            // for its writes under way (they hold the row for share, see
            // `PgRepo::fence`), holds back the next ones until the step is
            // in, and makes them fail after. So nothing it writes can slip
            // past a step that reads the data, such as the protocol 12
            // count of what each account keeps. The old server keeps its
            // claim (the new one then refuses to start, as for any second
            // server) until it is stopped.
            if i > writer_made {
                t.execute("UPDATE qn_writer SET generation = generation + 1", &[])
                    .await
                    .map_err(db)?;
            }
            for sql in *steps {
                t.batch_execute(sql).await.map_err(db)?;
            }
            t.execute("UPDATE qn_schema SET version = $1", &[&((i + 1) as i64)])
                .await
                .map_err(db)?;
            t.commit().await.map_err(db)?;
        }
        Ok(())
    }

    /// Drops every table and migrates again. Tests only.
    #[doc(hidden)]
    pub async fn reset_for_tests(&self) -> RepoResult<()> {
        let c = self.pool.get().await.map_err(db)?;
        for t in TABLES {
            c.batch_execute(&format!("DROP TABLE IF EXISTS {t}"))
                .await
                .map_err(db)?;
        }
        drop(c);
        self.migrate().await
    }

    /// Counts every account's usage again from the logs, as the protocol 12
    /// migration does, so a test can compare it with the running counters.
    /// Tests only.
    #[doc(hidden)]
    pub async fn recount_usage_for_tests(&self) -> RepoResult<()> {
        self.execute_for_tests(RECOUNT_USAGE).await
    }

    /// Runs one SQL statement on a pooled connection. Tests only.
    #[doc(hidden)]
    pub async fn execute_for_tests(&self, sql: &str) -> RepoResult<()> {
        let c = self.pool.get().await.map_err(db)?;
        c.batch_execute(sql).await.map_err(db)
    }

    /// Ends another database session, as a database restart or a dropped
    /// network would. Tests only.
    #[doc(hidden)]
    pub async fn terminate_session_for_tests(&self, pid: i32) -> RepoResult<()> {
        let c = self.pool.get().await.map_err(db)?;
        c.query_one("SELECT pg_terminate_backend($1)", &[&pid])
            .await
            .map_err(db)?;
        Ok(())
    }

    /// Every byte the database keeps in the server's tables, one piece per
    /// non-null value: byte columns as stored, text as UTF-8, numbers and
    /// flags in decimal. For audits such as the test that searches the
    /// server for anything in clear. Reads whole tables: not for production.
    pub async fn stored_bytes(&self) -> RepoResult<Vec<Vec<u8>>> {
        use tokio_postgres::types::Type;
        let c = self.pool.get().await.map_err(db)?;
        let mut out = Vec::new();
        for t in TABLES {
            for row in c
                .query(&format!("SELECT * FROM {t}"), &[])
                .await
                .map_err(db)?
            {
                for (i, col) in row.columns().iter().enumerate() {
                    let ty = col.type_();
                    let piece: Option<Vec<u8>> = if *ty == Type::BYTEA {
                        row.try_get::<_, Option<Vec<u8>>>(i).map_err(db)?
                    } else if *ty == Type::TEXT || *ty == Type::VARCHAR {
                        row.try_get::<_, Option<String>>(i)
                            .map_err(db)?
                            .map(String::into_bytes)
                    } else if *ty == Type::INT8 {
                        row.try_get::<_, Option<i64>>(i)
                            .map_err(db)?
                            .map(|v| v.to_string().into_bytes())
                    } else if *ty == Type::INT4 {
                        row.try_get::<_, Option<i32>>(i)
                            .map_err(db)?
                            .map(|v| v.to_string().into_bytes())
                    } else if *ty == Type::INT2 {
                        row.try_get::<_, Option<i16>>(i)
                            .map_err(db)?
                            .map(|v| v.to_string().into_bytes())
                    } else if *ty == Type::BOOL {
                        row.try_get::<_, Option<bool>>(i)
                            .map_err(db)?
                            .map(|v| v.to_string().into_bytes())
                    } else {
                        // A column of a type this list does not know would
                        // escape the search: fail loudly instead.
                        return Err(RepoError::Db(format!(
                            "stored_bytes: {t}.{} has type {ty}, add it here",
                            col.name()
                        )));
                    };
                    out.extend(piece);
                }
            }
        }
        Ok(out)
    }

    /// The next value of the named counter (1 for a new one), taken in a transaction
    /// that checks this server still holds the database.
    async fn next_counter(&self, name: &str) -> RepoResult<i64> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let row = t
            .query_opt("SELECT value FROM qn_counters WHERE name = $1", &[&name])
            .await
            .map_err(db)?;
        let next = match row {
            Some(r) => {
                let v = r.get::<_, i64>(0) + 1;
                t.execute(
                    "UPDATE qn_counters SET value = $2 WHERE name = $1",
                    &[&name, &v],
                )
                .await
                .map_err(db)?;
                v
            }
            None => {
                t.execute(
                    "INSERT INTO qn_counters (name, value) VALUES ($1, 1)",
                    &[&name],
                )
                .await
                .map_err(db)?;
                1
            }
        };
        t.commit().await.map_err(db)?;
        Ok(next)
    }
}

impl Repo for PgRepo {
    async fn register_device(
        &self,
        account: AccountId,
        identity: [u8; 64],
        device: DeviceId,
        cert: [u8; 64],
    ) -> RepoResult<bool> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let acc = account.0.as_slice();
        match t
            .query_opt(
                "SELECT identity, closed_at FROM qn_accounts WHERE id = $1",
                &[&acc],
            )
            .await
            .map_err(db)?
        {
            Some(r) => {
                // Closed first: a deleted account keeps only its id, with
                // no identity to compare (protocol 23).
                if r.get::<_, i64>(1) != 0 {
                    return Err(RepoError::Closed);
                }
                if r.get::<_, Vec<u8>>(0) != identity.as_slice() {
                    return Err(RepoError::Conflict("account id clash"));
                }
            }
            None => {
                t.execute(
                    "INSERT INTO qn_accounts (id, identity, created_at) VALUES ($1, $2, $3)",
                    &[&acc, &identity.as_slice(), &now()],
                )
                .await
                .map_err(db)?;
            }
        }
        let dev = device.0.as_slice();
        let allowed = match t
            .query_opt(
                "SELECT account, revoked FROM qn_devices WHERE id = $1",
                &[&dev],
            )
            .await
            .map_err(db)?
        {
            Some(r) => {
                if r.get::<_, Vec<u8>>(0) != acc {
                    return Err(RepoError::Conflict("device belongs to another account"));
                }
                let ok = !r.get::<_, bool>(1);
                if ok {
                    t.execute(
                        "UPDATE qn_devices SET last_seen = $2 WHERE id = $1",
                        &[&dev, &now()],
                    )
                    .await
                    .map_err(db)?;
                }
                ok
            }
            None => {
                t.execute(
                    "INSERT INTO qn_devices (id, account, cert, revoked, created_at, last_seen) VALUES ($1, $2, $3, FALSE, $4, $4)",
                    &[&dev, &acc, &cert.as_slice(), &now()],
                )
                .await
                .map_err(db)?;
                true
            }
        };
        t.commit().await.map_err(db)?;
        Ok(allowed)
    }

    async fn account_exists(&self, account: AccountId) -> RepoResult<bool> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT 1 FROM qn_accounts WHERE id = $1",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .is_some())
    }

    async fn is_closed(&self, account: AccountId) -> RepoResult<bool> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT closed_at FROM qn_accounts WHERE id = $1",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .is_some_and(|r| r.get::<_, i64>(0) != 0))
    }

    async fn owned_docs(&self, account: AccountId) -> RepoResult<Vec<DocId>> {
        let c = self.pool.get().await.map_err(db)?;
        c.query(
            "SELECT id FROM qn_docs WHERE owner = $1 ORDER BY id",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| fixed(r.get(0)))
        .collect()
    }

    async fn close_account(&self, account: AccountId) -> RepoResult<Option<ClosedAccount>> {
        // Under the same mutex as logins, grants and envelopes, so none of
        // them lands between the check and the deletes.
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let Some(out) = close_rows(&t, account).await? else {
            return Ok(None);
        };
        t.commit().await.map_err(db)?;
        Ok(Some(out))
    }

    async fn delete_account(&self, account: AccountId) -> RepoResult<Option<DeletedAccount>> {
        // The same mutex and transaction as a close: the deletion lands
        // whole or not at all.
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let acc = account.0.as_slice();
        let none = Vec::<u8>::new();
        // Deleted already: closed, with no identity left.
        if t.query_opt(
            "SELECT 1 FROM qn_accounts WHERE id = $1 AND closed_at <> 0 AND identity = $2",
            &[&acc, &none],
        )
        .await
        .map_err(db)?
        .is_some()
        {
            return Ok(None);
        }
        // Open, it is closed first, as a close does. Closed before, or not
        // on record at all, there is nothing open left to close: that is
        // `apagar-contas` on a restored backup, taken after a close or
        // before the account was made (Codex on PR 169).
        let mut closed = close_rows(&t, account).await?.unwrap_or_default();
        // The devices go (a closed account never logs in, so nothing needs
        // their revoked rows), and the envelopes it sent that still wait:
        // invites and handovers from an account that is gone. The devices
        // counted are the rows deleted, so an account closed before still
        // reports its own (CodeRabbit on PR 169).
        closed.devices = t
            .query(
                "SELECT id FROM qn_devices WHERE account = $1 ORDER BY id",
                &[&acc],
            )
            .await
            .map_err(db)?
            .into_iter()
            .map(|r| fixed(r.get(0)))
            .collect::<RepoResult<_>>()?;
        t.execute("DELETE FROM qn_devices WHERE account = $1", &[&acc])
            .await
            .map_err(db)?;
        // Its header too: a close deletes it, but a copy restored from
        // before a close turned headers away could still hold one.
        t.execute("DELETE FROM qn_headers WHERE account = $1", &[&acc])
            .await
            .map_err(db)?;
        let envelopes = t
            .execute("DELETE FROM qn_envelopes WHERE sender = $1", &[&acc])
            .await
            .map_err(db)?;
        // Only the id stays, closed, with nothing else: no identity, no
        // dates, no usage (`closed_at` 1 is "closed", not a time). Its
        // other devices then hear that it is closed instead of making it
        // again and sending their copy back. An id not on record gets that
        // row too: without it, a device still holding the account would
        // make it again at its next login.
        let kept = t
            .execute(
                "UPDATE qn_accounts SET identity = $2, created_at = 0, closed_at = 1, \
                 used_bytes = 0, used_items = 0, kem_card = NULL, dsa_key = NULL WHERE id = $1",
                &[&acc, &none],
            )
            .await
            .map_err(db)?;
        if kept == 0 {
            t.execute(
                "INSERT INTO qn_accounts (id, identity, created_at, closed_at) VALUES ($1, $2, 0, 1)",
                &[&acc, &none],
            )
            .await
            .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        Ok(Some(DeletedAccount { closed, envelopes }))
    }

    async fn delete_doc(
        &self,
        doc: DocId,
        owner: AccountId,
        receipt: Option<&[u8]>,
    ) -> RepoResult<Deletion> {
        // Under the same mutex as grants and envelopes, like closing an account.
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let id = doc.0.as_slice();
        let acc = owner.0.as_slice();
        // The owner's row first, then the document's, in the order every
        // write takes them (append, compact, closing an account), so two of
        // them can never wait on each other. Locking the document's row
        // waits for an append already writing to it.
        t.query_opt(
            "SELECT 1 FROM qn_accounts WHERE id = $1 FOR UPDATE",
            &[&acc],
        )
        .await
        .map_err(db)?;
        let Some(r) = t
            .query_opt("SELECT owner FROM qn_docs WHERE id = $1 FOR UPDATE", &[&id])
            .await
            .map_err(db)?
        else {
            return Ok(Deletion::Missing);
        };
        if r.get::<_, Vec<u8>>(0) != acc {
            return Ok(Deletion::NotOwner);
        }
        delete_doc_rows(&t, id, acc).await?;
        t.execute("DELETE FROM qn_envelopes WHERE doc = $1", &[&id])
            .await
            .map_err(db)?;
        t.execute(
            "INSERT INTO qn_deleted_docs (id, owner, receipt) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO NOTHING",
            &[&id, &acc, &receipt],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Deletion::Gone)
    }

    async fn deletion_receipt(&self, doc: DocId, owner: AccountId) -> RepoResult<Option<Vec<u8>>> {
        let c = self.pool.get().await.map_err(db)?;
        let row = c
            .query_opt(
                "SELECT receipt FROM qn_deleted_docs WHERE id = $1 AND owner = $2",
                &[&doc.0.as_slice(), &owner.0.as_slice()],
            )
            .await
            .map_err(db)?;
        Ok(row.and_then(|r| r.get::<_, Option<Vec<u8>>>(0)))
    }

    async fn identity(&self, account: AccountId) -> RepoResult<Option<[u8; 64]>> {
        let c = self.pool.get().await.map_err(db)?;
        let Some(r) = c
            .query_opt(
                "SELECT identity FROM qn_accounts WHERE id = $1",
                &[&account.0.as_slice()],
            )
            .await
            .map_err(db)?
        else {
            return Ok(None);
        };
        let v: Vec<u8> = r.get(0);
        Ok(v.as_slice().try_into().ok())
    }

    async fn devices(&self, account: AccountId) -> RepoResult<Vec<DeviceInfo>> {
        let c = self.pool.get().await.map_err(db)?;
        let rows = c
            .query(
                "SELECT id, created_at, last_seen, revoked FROM qn_devices WHERE account = $1 ORDER BY created_at, id",
                &[&account.0.as_slice()],
            )
            .await
            .map_err(db)?;
        rows.into_iter()
            .map(|r| {
                Ok(DeviceInfo {
                    device: fixed(r.get(0))?,
                    created_at: r.get(1),
                    last_seen: r.get(2),
                    revoked: r.get(3),
                })
            })
            .collect()
    }

    async fn revoke_device(
        &self,
        account: AccountId,
        device: DeviceId,
        signature: [u8; 64],
    ) -> RepoResult<bool> {
        // Under the same mutex as a device's login: two revocations of
        // devices it never saw, counted at the same time, could both find
        // room under MAX_DEVICES and pass it together, and a login of the
        // same device could insert it between the count and the tombstone
        // (CodeRabbit on PR 100).
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let (dev, acc) = (device.0.as_slice(), account.0.as_slice());
        // A closed account has no devices to revoke, and a deleted one must
        // not get tombstones back (Codex on PR 169).
        if account_closed(&t, acc).await? {
            return Err(RepoError::Closed);
        }
        let n = t
            .execute(
                "UPDATE qn_devices SET revoked = TRUE, revoke_sig = $3 WHERE id = $1 AND account = $2",
                &[&dev, &acc, &signature.as_slice()],
            )
            .await
            .map_err(db)?;
        if n > 0 {
            t.commit().await.map_err(db)?;
            return Ok(true);
        }
        // Not one of the account's devices on record: another account's
        // stays untouched; an unknown one becomes a tombstone (see the
        // trait), with no certificate, never seen.
        let taken = t
            .query_opt("SELECT 1 FROM qn_devices WHERE id = $1", &[&dev])
            .await
            .map_err(db)?
            .is_some();
        let on_record: i64 = t
            .query_one(
                "SELECT count(*) FROM qn_devices WHERE account = $1",
                &[&acc],
            )
            .await
            .map_err(db)?
            .get(0);
        if taken || on_record >= MAX_DEVICES as i64 {
            return Ok(false);
        }
        t.execute(
            "INSERT INTO qn_devices (id, account, cert, revoked, created_at, last_seen, revoke_sig) VALUES ($1, $2, $3, TRUE, $4, 0, $5)",
            &[&dev, &acc, &Vec::<u8>::new(), &now(), &signature.as_slice()],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(true)
    }

    async fn put_kem_card(
        &self,
        account: AccountId,
        card: Vec<u8>,
        dsa: Option<Vec<u8>>,
    ) -> RepoResult<()> {
        // Under the same mutex as closing an account, so a card never lands
        // on an account that is being closed. One statement stores the card
        // and pins the key: it changes no row when the account is closed or
        // when its pinned key differs from the card's (a card without one
        // compares as NULL, so it cannot drop the pin either).
        let acc = account.0.as_slice();
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let changed = t
            .execute(
                "UPDATE qn_accounts SET kem_card = $2, dsa_key = COALESCE(dsa_key, $3)
                 WHERE id = $1 AND closed_at = 0 AND (dsa_key IS NULL OR dsa_key = $3)",
                &[&acc, &card, &dsa],
            )
            .await
            .map_err(db)?;
        if changed == 0 {
            let open = t
                .query_opt("SELECT closed_at FROM qn_accounts WHERE id = $1", &[&acc])
                .await
                .map_err(db)?
                .is_some_and(|r| r.get::<_, i64>(0) == 0);
            return Err(if open {
                RepoError::Conflict(DSA_KEY_PINNED)
            } else {
                RepoError::Closed
            });
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    async fn dsa_key(&self, account: AccountId) -> RepoResult<Option<Vec<u8>>> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT dsa_key FROM qn_accounts WHERE id = $1",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .and_then(|r| r.get(0)))
    }

    async fn pin_dsa_key(&self, account: AccountId, dsa: Vec<u8>) -> RepoResult<()> {
        self.write_locked(
            "UPDATE qn_accounts SET dsa_key = $2 WHERE id = $1 AND closed_at = 0 AND dsa_key IS NULL",
            &[&account.0.as_slice(), &dsa],
        )
        .await?;
        Ok(())
    }

    async fn kem_card(&self, account: AccountId) -> RepoResult<Option<Vec<u8>>> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT kem_card FROM qn_accounts WHERE id = $1 AND closed_at = 0",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .and_then(|r| r.get(0)))
    }

    async fn put_header(
        &self,
        account: AccountId,
        lookup: Fixed<32>,
        blob: Vec<u8>,
        generation: u64,
    ) -> RepoResult<()> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let acc = account.0.as_slice();
        // Checked in the same transaction, under the mutex a close or a
        // deletion takes: a device of the account that sends a header
        // just after can no longer put one back (Codex on PR 169).
        if account_closed(&t, acc).await? {
            return Err(RepoError::Closed);
        }
        let lk = lookup.0.as_slice();
        if let Some(r) = t
            .query_opt("SELECT account FROM qn_headers WHERE lookup = $1", &[&lk])
            .await
            .map_err(db)?
            && r.get::<_, Vec<u8>>(0) != acc
        {
            return Err(RepoError::Conflict("lookup taken"));
        }
        let generation = generation as i64;
        if t.query_opt(
            "SELECT 1 FROM qn_headers WHERE account = $1 AND generation > $2",
            &[&acc, &generation],
        )
        .await
        .map_err(db)?
        .is_some()
        {
            return Err(RepoError::Conflict(qn_sync_proto::HEADER_OLDER));
        }
        t.execute("DELETE FROM qn_headers WHERE account = $1", &[&acc])
            .await
            .map_err(db)?;
        t.execute(
            "INSERT INTO qn_headers (lookup, account, blob, updated_at, generation) VALUES ($1, $2, $3, $4, $5)",
            &[&lk, &acc, &blob, &now(), &generation],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    async fn header(&self, lookup: Fixed<32>) -> RepoResult<Option<Vec<u8>>> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT blob FROM qn_headers WHERE lookup = $1",
            &[&lookup.0.as_slice()],
        )
        .await
        .map_err(db)?
        .map(|r| r.get(0)))
    }

    async fn create_doc(&self, doc: DocId, owner: AccountId, intent: SubIntent) -> RepoResult<()> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        if account_closed(&t, owner.0.as_slice()).await? {
            return Err(RepoError::Closed);
        }
        match t
            .query_opt(
                "SELECT owner FROM qn_docs WHERE id = $1",
                &[&doc.0.as_slice()],
            )
            .await
            .map_err(db)?
        {
            Some(r) if r.get::<_, Vec<u8>>(0) != owner.0.as_slice() => {
                Err(RepoError::Conflict("doc has another owner"))
            }
            // A device that sends a provisional file's pieces keeps it from
            // being taken for abandoned (see `Repo::reap`).
            Some(_) if intent == SubIntent::Upload => {
                t.execute(
                    "UPDATE qn_docs SET touched_at = $2 WHERE id = $1 AND provisional",
                    &[&doc.0.as_slice(), &now()],
                )
                .await
                .map_err(db)?;
                t.commit().await.map_err(db)?;
                Ok(())
            }
            Some(_) => Ok(()),
            None if t
                .query_opt(
                    "SELECT 1 FROM qn_deleted_docs WHERE id = $1",
                    &[&doc.0.as_slice()],
                )
                .await
                .map_err(db)?
                .is_some() =>
            {
                Err(RepoError::Conflict(DOC_DELETED))
            }
            None => {
                t.execute(
                    "INSERT INTO qn_docs (id, owner, head, created_at, provisional, touched_at)
                     VALUES ($1, $2, 0, $3, $4, $3)",
                    &[
                        &doc.0.as_slice(),
                        &owner.0.as_slice(),
                        &now(),
                        &(intent != SubIntent::Plain),
                    ],
                )
                .await
                .map_err(db)?;
                t.commit().await.map_err(db)?;
                Ok(())
            }
        }
    }

    async fn reaped_head(&self, doc: DocId) -> RepoResult<u64> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT reaped_head FROM qn_docs WHERE id = $1 AND provisional",
            &[&doc.0.as_slice()],
        )
        .await
        .map_err(db)?
        .map_or(0, |r| r.get::<_, i64>(0) as u64))
    }

    async fn settle(&self, doc: DocId, owner: AccountId, reaped_seen: u64) -> RepoResult<Settling> {
        fenced_tx!(self, t);
        let id = doc.0.as_slice();
        // Locking the row waits for an emptying under way (`reap`), so a
        // settle never keeps for good a log being emptied.
        let Some(r) = t
            .query_opt(
                "SELECT owner, provisional, reaped_head FROM qn_docs WHERE id = $1 FOR UPDATE",
                &[&id],
            )
            .await
            .map_err(db)?
        else {
            return Ok(Settling::Settled);
        };
        if r.get::<_, Vec<u8>>(0) != owner.0.as_slice() {
            return Ok(Settling::NotOwner);
        }
        let reaped = r.get::<_, i64>(2) as u64;
        if !r.get::<_, bool>(1) {
            return Ok(Settling::Settled);
        }
        if reaped > reaped_seen {
            return Ok(Settling::Reaped(reaped));
        }
        t.execute(
            "UPDATE qn_docs SET provisional = FALSE WHERE id = $1",
            &[&id],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Settling::Settled)
    }

    async fn provisional_before(&self, cutoff: i64, limit: u32) -> RepoResult<Vec<DocId>> {
        let c = self.pool.get().await.map_err(db)?;
        c.query(
            "SELECT id FROM qn_docs WHERE provisional AND touched_at < $1 AND head > reaped_head
             ORDER BY touched_at LIMIT $2",
            &[&cutoff, &i64::from(limit)],
        )
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| fixed(r.get(0)))
        .collect()
    }

    async fn reap(&self, doc: DocId, cutoff: i64) -> RepoResult<Option<u64>> {
        // Under the same mutex as closing an account and deleting a
        // document, which also take a document's log away.
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let id = doc.0.as_slice();
        let Some(owner) = t
            .query_opt("SELECT owner FROM qn_docs WHERE id = $1", &[&id])
            .await
            .map_err(db)?
            .map(|r| r.get::<_, Vec<u8>>(0))
        else {
            return Ok(None);
        };
        // The owner's row first, then the document's, in the order every
        // write takes them (see `delete_doc`); then decided again on the
        // locked row, since a push may have come since it was listed.
        t.query_opt(
            "SELECT 1 FROM qn_accounts WHERE id = $1 FOR UPDATE",
            &[&owner],
        )
        .await
        .map_err(db)?;
        let Some(head) = t
            .query_opt(
                "SELECT head FROM qn_docs WHERE id = $1 AND owner = $2 AND provisional
                   AND touched_at < $3 AND head > reaped_head FOR UPDATE",
                &[&id, &owner, &cutoff],
            )
            .await
            .map_err(db)?
            .map(|r| r.get::<_, i64>(0))
        else {
            return Ok(None);
        };
        // Key epochs stay, as in a fold (see `compact`).
        let epoch = ItemKind::KeyEpoch.code();
        let (bytes, items) = log_size(&t, id, " AND kind <> $2", &[&epoch]).await?;
        add_usage(&t, &owner, id, -bytes, -items, None).await?;
        t.execute(
            "DELETE FROM qn_updates WHERE doc = $1 AND kind <> $2",
            &[&id, &epoch],
        )
        .await
        .map_err(db)?;
        t.execute(
            "UPDATE qn_docs SET reaped_head = head WHERE id = $1",
            &[&id],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Some(head as u64))
    }

    async fn access(&self, doc: DocId, account: AccountId) -> RepoResult<Access> {
        let c = self.pool.get().await.map_err(db)?;
        let Some(r) = c
            .query_opt(
                "SELECT owner FROM qn_docs WHERE id = $1",
                &[&doc.0.as_slice()],
            )
            .await
            .map_err(db)?
        else {
            return Ok(Access::NoDoc);
        };
        if r.get::<_, Vec<u8>>(0) == account.0.as_slice() {
            return Ok(Access::Owner);
        }
        let member = c
            .query_opt(
                "SELECT role FROM qn_members WHERE doc = $1 AND account = $2",
                &[&doc.0.as_slice(), &account.0.as_slice()],
            )
            .await
            .map_err(db)?;
        Ok(match member {
            Some(r) => match Role::from_code(r.get::<_, i16>(0)) {
                Role::Reader => Access::Reader,
                Role::Editor => Access::Editor,
            },
            None => Access::Denied,
        })
    }

    async fn head(&self, doc: DocId) -> RepoResult<u64> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT head FROM qn_docs WHERE id = $1",
            &[&doc.0.as_slice()],
        )
        .await
        .map_err(db)?
        .map(|r| r.get::<_, i64>(0) as u64)
        .unwrap_or(0))
    }

    async fn append(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        kind: ItemKind,
        ceiling: Option<Ceiling>,
    ) -> RepoResult<Appended> {
        fenced_tx!(self, t);
        let d = doc.0.as_slice();
        if let Some(r) = t
            .query_opt(
                "SELECT seq FROM qn_updates WHERE doc = $1 AND device = $2 AND update_id = $3",
                &[&d, &device.0.as_slice(), &update.0.as_slice()],
            )
            .await
            .map_err(db)?
        {
            return Ok(Appended {
                seq: r.get::<_, i64>(0) as u64,
                duplicate: true,
            });
        }
        let owner: Vec<u8> = t
            .query_opt("SELECT owner FROM qn_docs WHERE id = $1", &[&d])
            .await
            .map_err(db)?
            .ok_or(RepoError::Conflict("no such doc"))?
            .get(0);
        // The owner's count before the document's head: the order every
        // write takes the two rows (see `delete_doc`).
        add_usage(&t, &owner, d, data.len() as i64, 1, ceiling).await?;
        let head: i64 = t
            .query_opt("SELECT head FROM qn_docs WHERE id = $1", &[&d])
            .await
            .map_err(db)?
            .ok_or(RepoError::Conflict("no such doc"))?
            .get(0);
        let seq = head + 1;
        // Zero rows: the document was deleted (its account closed) after
        // the head was read. A new item counts as activity on a
        // provisional document (see `Repo::reap`).
        if t.execute(
            "UPDATE qn_docs SET head = $2, touched_at = $3 WHERE id = $1",
            &[&d, &seq, &now()],
        )
        .await
        .map_err(db)?
            == 0
        {
            return Err(RepoError::Conflict("no such doc"));
        }
        t.execute(
            "INSERT INTO qn_updates (doc, seq, device, update_id, data, created_at, kind) VALUES ($1, $2, $3, $4, $5, $6, $7)",
            &[&d, &seq, &device.0.as_slice(), &update.0.as_slice(), &data, &now(), &kind.code()],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Appended {
            seq: seq as u64,
            duplicate: false,
        })
    }

    async fn stored_seq(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
    ) -> RepoResult<Option<u64>> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT seq FROM qn_updates WHERE doc = $1 AND device = $2 AND update_id = $3",
            &[
                &doc.0.as_slice(),
                &device.0.as_slice(),
                &update.0.as_slice(),
            ],
        )
        .await
        .map_err(db)?
        .map(|r| r.get::<_, i64>(0) as u64))
    }

    async fn updates_since(
        &self,
        doc: DocId,
        since: u64,
        exclude: DeviceId,
        limit: u32,
    ) -> RepoResult<Vec<StoredItem>> {
        let c = self.pool.get().await.map_err(db)?;
        let rows = c
            .query(
                "SELECT seq, data, kind FROM qn_updates WHERE doc = $1 AND seq > $2 AND device <> $3 ORDER BY seq LIMIT $4",
                &[
                    &doc.0.as_slice(),
                    &(since as i64),
                    &exclude.0.as_slice(),
                    &(limit as i64),
                ],
            )
            .await
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let kind = ItemKind::from_code(r.get::<_, i16>(2));
                (r.get::<_, i64>(0) as u64, r.get(1), kind)
            })
            .collect())
    }

    async fn newest_key_version(&self, doc: DocId) -> RepoResult<u32> {
        let c = self.pool.get().await.map_err(db)?;
        let rows = c
            .query(
                "SELECT data FROM qn_updates WHERE doc = $1 AND kind = $2",
                &[&doc.0.as_slice(), &ItemKind::KeyEpoch.code()],
            )
            .await
            .map_err(db)?;
        Ok(rows
            .iter()
            .filter_map(|r| qn_sync_proto::key_epoch_version(r.get::<_, &[u8]>(0)))
            .max()
            .unwrap_or(0))
    }

    async fn compact(
        &self,
        doc: DocId,
        covers: u64,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        ceiling: Option<Ceiling>,
    ) -> RepoResult<u64> {
        fenced_tx!(self, t);
        let d = doc.0.as_slice();
        let row = t
            .query_opt("SELECT head, owner FROM qn_docs WHERE id = $1", &[&d])
            .await
            .map_err(db)?
            .ok_or(RepoError::Conflict("no such doc"))?;
        let (head, owner): (i64, Vec<u8>) = (row.get(0), row.get(1));
        let covers = covers as i64;
        if covers > head {
            return Err(RepoError::Conflict("covers more than the log holds"));
        }
        // What the fold takes out (key epochs stay), so the owner's counts
        // move by the difference; the ceiling only holds a fold back on a
        // count it grows (see `add_usage`).
        let (freed, gone) = log_size(
            &t,
            d,
            " AND seq <= $2 AND kind <> $3",
            &[&covers, &ItemKind::KeyEpoch.code()],
        )
        .await?;
        add_usage(&t, &owner, d, data.len() as i64 - freed, 1 - gone, ceiling).await?;
        let seq = head + 1;
        // A new base counts as activity, as a push does (`append`), so a
        // provisional document is not emptied right after it.
        let at = now();
        t.execute(
            "UPDATE qn_docs SET head = $2, touched_at = $3 WHERE id = $1",
            &[&d, &seq, &at],
        )
        .await
        .map_err(db)?;
        t.execute(
            "INSERT INTO qn_updates (doc, seq, device, update_id, data, created_at, kind) VALUES ($1, $2, $3, $4, $5, $6, $7)",
            &[&d, &seq, &device.0.as_slice(), &update.0.as_slice(), &data, &at, &ItemKind::Base.code()],
        )
        .await
        .map_err(db)?;
        // Key epochs stay: a member who comes back after the compaction still
        // needs the chain of keys to open the base.
        t.execute(
            "DELETE FROM qn_updates WHERE doc = $1 AND seq <= $2 AND kind <> $3",
            &[&d, &covers, &ItemKind::KeyEpoch.code()],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(seq as u64)
    }

    /// The bytes and items `account`'s documents keep, from the counters
    /// on the account's row.
    async fn usage(&self, account: AccountId) -> RepoResult<(u64, u64)> {
        let c = self.pool.get().await.map_err(db)?;
        Ok(c.query_opt(
            "SELECT used_bytes, used_items FROM qn_accounts WHERE id = $1",
            &[&account.0.as_slice()],
        )
        .await
        .map_err(db)?
        .map(|r| {
            (
                r.get::<_, i64>(0).max(0) as u64,
                r.get::<_, i64>(1).max(0) as u64,
            )
        })
        .unwrap_or((0, 0)))
    }

    /// Every byte the server keeps in document logs, summed over every
    /// log in the database.
    async fn total_stored(&self) -> RepoResult<u64> {
        let c = self.pool.get().await.map_err(db)?;
        let r = c
            .query_one(
                "SELECT CAST(COALESCE(SUM(used_bytes), 0) AS BIGINT) FROM qn_accounts",
                &[],
            )
            .await
            .map_err(db)?;
        Ok(r.get::<_, i64>(0).max(0) as u64)
    }

    /// Read from its one row; made under the counters' mutex the first
    /// time (after a restore, the backup left the row out), so two logins
    /// at once cannot each make their own.
    async fn log_generation(&self) -> RepoResult<[u8; 16]> {
        const READ: &str = "SELECT value FROM qn_log_generation";
        // Exactly one row of 16 bytes counts; anything else (rows written
        // by hand) is replaced below.
        let stored = |rows: Vec<tokio_postgres::Row>| match rows.as_slice() {
            [r] => <[u8; 16]>::try_from(r.get::<_, Vec<u8>>(0).as_slice()).ok(),
            _ => None,
        };
        {
            let c = self.pool.get().await.map_err(db)?;
            if let Some(g) = stored(c.query(READ, &[]).await.map_err(db)?) {
                return Ok(g);
            }
        }
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        if let Some(g) = stored(t.query(READ, &[]).await.map_err(db)?) {
            return Ok(g);
        }
        t.execute("DELETE FROM qn_log_generation", &[])
            .await
            .map_err(db)?;
        let mut g = [0u8; 16];
        getrandom::fill(&mut g).map_err(|e| RepoError::Db(e.to_string()))?;
        t.execute(
            "INSERT INTO qn_log_generation (value) VALUES ($1)",
            &[&g.as_slice()],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(g)
    }

    async fn set_member(
        &self,
        doc: DocId,
        member: AccountId,
        role: Option<Role>,
    ) -> RepoResult<()> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let d = doc.0.as_slice();
        let m = member.0.as_slice();
        if role.is_some() && account_closed(&t, m).await? {
            return Err(RepoError::Closed);
        }
        let exists = t
            .query_opt(
                "SELECT 1 FROM qn_members WHERE doc = $1 AND account = $2",
                &[&d, &m],
            )
            .await
            .map_err(db)?
            .is_some();
        // The log's head when the grant is made (under the doc's turn, held
        // by the caller), read on its own so the statements stay plain.
        let head: i64 = t
            .query_opt("SELECT head FROM qn_docs WHERE id = $1", &[&d])
            .await
            .map_err(db)?
            .map(|r| r.get(0))
            .unwrap_or(0);
        if let Some(role) = role {
            if exists {
                t.execute(
                    "UPDATE qn_members SET role = $3, granted_at = $4 \
                     WHERE doc = $1 AND account = $2",
                    &[&d, &m, &role.code(), &head],
                )
                .await
                .map_err(db)?;
            } else {
                t.execute(
                    "INSERT INTO qn_members (doc, account, role, granted_at) \
                     VALUES ($1, $2, $3, $4)",
                    &[&d, &m, &role.code(), &head],
                )
                .await
                .map_err(db)?;
            }
        } else if exists {
            t.execute(
                "DELETE FROM qn_members WHERE doc = $1 AND account = $2",
                &[&d, &m],
            )
            .await
            .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    async fn push_envelope(
        &self,
        to: AccountId,
        from: AccountId,
        payload: Vec<u8>,
        doc: Option<DocId>,
        caps: EnvelopeCaps,
    ) -> RepoResult<u64> {
        let id = self.next_counter("envelope").await?;
        // Every envelope is stored under this lock, by the one server that
        // may write (the fence): the count below cannot change before the
        // insert, so sends at once never take an inbox or a sender past
        // its cap.
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        // The sender too: a deleted account's envelopes went with it, and
        // one sent just after must not come back (Codex on PR 169).
        if account_closed(&t, to.0.as_slice()).await?
            || account_closed(&t, from.0.as_slice()).await?
        {
            return Err(RepoError::Closed);
        }
        let waiting = t
            .query_one(
                "SELECT COUNT(*) FROM qn_envelopes WHERE recipient = $1",
                &[&to.0.as_slice()],
            )
            .await
            .map_err(db)?
            .get::<_, i64>(0);
        if usize::try_from(waiting).unwrap_or(usize::MAX) >= caps.inbox {
            return Err(RepoError::Conflict(INBOX_FULL));
        }
        let sent = t
            .query_one(
                "SELECT COALESCE(SUM(length(payload)), 0)::BIGINT FROM qn_envelopes
                 WHERE sender = $1",
                &[&from.0.as_slice()],
            )
            .await
            .map_err(db)?
            .get::<_, i64>(0);
        let sent = u64::try_from(sent).unwrap_or(0);
        if sent.saturating_add(payload.len() as u64) > caps.sent_bytes {
            return Err(RepoError::Conflict(SENT_FULL));
        }
        t.execute(
            "INSERT INTO qn_envelopes (id, recipient, sender, payload, created_at, doc) VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &id,
                &to.0.as_slice(),
                &from.0.as_slice(),
                &payload,
                &now(),
                &doc.as_ref().map(|d| d.0.as_slice()),
            ],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id as u64)
    }

    async fn envelopes(&self, to: AccountId) -> RepoResult<Vec<StoredEnvelope>> {
        let c = self.pool.get().await.map_err(db)?;
        let rows = c
            .query(
                "SELECT id, sender, payload FROM qn_envelopes WHERE recipient = $1 ORDER BY id",
                &[&to.0.as_slice()],
            )
            .await
            .map_err(db)?;
        rows.into_iter()
            .map(|r| {
                Ok(StoredEnvelope {
                    id: r.get::<_, i64>(0) as u64,
                    from: fixed(r.get(1))?,
                    payload: r.get(2),
                })
            })
            .collect()
    }

    async fn remove_member(
        &self,
        doc: DocId,
        member: AccountId,
        before: Option<u64>,
    ) -> RepoResult<bool> {
        let _g = self.counters.lock().await;
        fenced_tx!(self, t);
        let d = doc.0.as_slice();
        let m = member.0.as_slice();
        // The affected-row count says whether the member went: no read
        // follows a delete that worked, so a failed read cannot leave a
        // removal done but unannounced.
        let removed = match before {
            None => t
                .execute(
                    "DELETE FROM qn_members WHERE doc = $1 AND account = $2",
                    &[&d, &m],
                )
                .await
                .map_err(db)?,
            Some(b) => {
                let b = i64::try_from(b).unwrap_or(i64::MAX);
                t.execute(
                    "DELETE FROM qn_members WHERE doc = $1 AND account = $2 AND granted_at < $3",
                    &[&d, &m, &b],
                )
                .await
                .map_err(db)?
            }
        };
        if removed > 0 || before.is_none() {
            t.commit().await.map_err(db)?;
            return Ok(false);
        }
        // Nothing went under the condition: a later grant may be there.
        let still = t
            .query_opt(
                "SELECT 1 FROM qn_members WHERE doc = $1 AND account = $2",
                &[&d, &m],
            )
            .await
            .map_err(db)?
            .is_some();
        t.commit().await.map_err(db)?;
        Ok(still)
    }

    async fn set_role(&self, doc: DocId, member: AccountId, role: Role) -> RepoResult<bool> {
        let changed = self
            .write_locked(
                "UPDATE qn_members SET role = $3 WHERE doc = $1 AND account = $2",
                &[&doc.0.as_slice(), &member.0.as_slice(), &role.code()],
            )
            .await?;
        Ok(changed > 0)
    }

    async fn drop_envelope(&self, to: AccountId, id: u64) -> RepoResult<()> {
        fenced_tx!(self, t);
        t.execute(
            "DELETE FROM qn_envelopes WHERE id = $1 AND recipient = $2",
            &[&(id as i64), &to.0.as_slice()],
        )
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// The restore script (`deploy/backup/restore.sh`) holds this same lock
    /// for its whole transaction, so a server started half way through a
    /// restore cannot claim the database and write before the new writer
    /// generation lands. A key changed on one side only would quietly drop
    /// that guard.
    ///
    /// > Analogy: the "closed for stocktaking" sign and the shop key are
    /// > the same key; change the lock and the sign must change with it.
    #[test]
    fn the_restore_script_holds_the_writer_lock() {
        let script = include_str!("../../../deploy/backup/restore.sh");
        assert!(
            script.contains(&format!("writer_lock={}", super::SOLE_WRITER_LOCK)),
            "restore.sh must take the server's lock key {}",
            super::SOLE_WRITER_LOCK
        );
        assert!(script.contains("pg_try_advisory_xact_lock($writer_lock)"));
        // And the schema's, so a server starting mid-restore waits to
        // migrate the restored database (see `SCHEMA_LOCK`).
        assert!(
            script.contains(&format!("schema_lock={}", super::SCHEMA_LOCK)),
            "restore.sh must take the schema lock key {}",
            super::SCHEMA_LOCK
        );
        assert!(script.contains("pg_try_advisory_xact_lock($schema_lock)"));
        // A copy from before the writer table gets the table from the
        // script, shaped as the migration makes it.
        let made = super::MIGRATIONS
            .iter()
            .flat_map(|steps| steps.iter())
            .find_map(|q| q.strip_prefix("CREATE TABLE IF NOT EXISTS qn_writer "))
            .expect("the writer table's migration");
        assert!(
            script.contains(&format!("CREATE TABLE qn_writer {made}")),
            "restore.sh must create qn_writer as the migration does: {made}"
        );
    }
}
