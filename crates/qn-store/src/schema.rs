use rusqlite::Connection;

use crate::{Result, StoreError};

/// Ordered migrations. Never edit one that shipped; append a new one.
const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    "CREATE TABLE folders (
        id TEXT PRIMARY KEY,
        parent_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
        name TEXT NOT NULL,
        sort INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE notes (
        id TEXT PRIMARY KEY,
        folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
        kind TEXT NOT NULL DEFAULT 'doc',
        title TEXT NOT NULL DEFAULT '',
        excerpt TEXT NOT NULL DEFAULT '',
        pinned INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        trashed_at INTEGER,
        key_version INTEGER NOT NULL DEFAULT 1
    );
    CREATE INDEX notes_by_folder ON notes(folder_id, updated_at);
    CREATE TABLE note_keys (
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        version INTEGER NOT NULL,
        wrapped BLOB NOT NULL,
        PRIMARY KEY (note_id, version)
    );
    CREATE TABLE note_updates (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        data BLOB NOT NULL,
        synced INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX updates_by_note ON note_updates(note_id, seq);
    CREATE TABLE note_snapshots (
        note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
        data BLOB NOT NULL
    );
    CREATE VIRTUAL TABLE notes_fts USING fts5(note_id UNINDEXED, title, body, tokenize = 'unicode61 remove_diacritics 2');
    CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);",
    // 2: sync. Every stored CRDT update gets a random id so a retried push
    // is recognised by the server; the manifest (the encrypted list of
    // folders and notes) gets its own update log.
    "ALTER TABLE note_updates ADD COLUMN update_id BLOB;
    CREATE UNIQUE INDEX updates_by_id ON note_updates(update_id);
    CREATE TABLE manifest_updates (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        data BLOB NOT NULL,
        synced INTEGER NOT NULL DEFAULT 0,
        update_id BLOB NOT NULL UNIQUE
    );
    CREATE TABLE sync_cursors (doc BLOB PRIMARY KEY, cursor INTEGER NOT NULL);
    CREATE TABLE shared_notes (
        note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
        owner BLOB NOT NULL
    );
    CREATE TABLE note_members (
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        account BLOB NOT NULL,
        code TEXT NOT NULL,
        PRIMARY KEY (note_id, account)
    );
    CREATE TABLE incoming_shares (
        id INTEGER PRIMARY KEY,
        sender BLOB NOT NULL,
        payload BLOB NOT NULL,
        received_at INTEGER NOT NULL,
        answer TEXT
    );",
    // 3: protocol 2. Roles on both sides of a share, a note's access as the
    // server last stated it, known people (trust on first use), shares
    // already answered (so a replayed invite is ignored), and an outbox
    // for typed items such as key epochs, pushed before the note's edits.
    "ALTER TABLE shared_notes ADD COLUMN role TEXT NOT NULL DEFAULT 'editor';
    ALTER TABLE shared_notes ADD COLUMN revoked INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE note_members ADD COLUMN role TEXT NOT NULL DEFAULT 'editor';
    CREATE TABLE contacts (
        account BLOB PRIMARY KEY,
        code TEXT NOT NULL,
        first_seen INTEGER NOT NULL,
        verified INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE share_seen (envelope_id BLOB PRIMARY KEY, seen_at INTEGER NOT NULL);
    CREATE TABLE outbox (
        id BLOB PRIMARY KEY,
        note_id TEXT NOT NULL,
        kind INTEGER NOT NULL,
        data BLOB NOT NULL,
        created_at INTEGER NOT NULL
    );",
    // 4: a name the user gives a contact, kept only in this vault.
    "ALTER TABLE contacts ADD COLUMN name TEXT NOT NULL DEFAULT ''",
    // 5: semantic search. A note's current text fingerprint, which model
    // and text its vectors were made from, and the passages with their
    // vectors (little-endian f32). All inside the encrypted file.
    "CREATE TABLE note_semantic (
        note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
        text_hash TEXT NOT NULL,
        model TEXT,
        indexed_hash TEXT
    );
    CREATE TABLE note_chunks (
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        model TEXT NOT NULL,
        text TEXT NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (note_id, seq)
    );",
    // 6: a folder's icon (`set:name`) and color (palette name or #rrggbb).
    "ALTER TABLE folders ADD COLUMN icon TEXT;
    ALTER TABLE folders ADD COLUMN color TEXT;",
    // 7: files attached to a note (an article's PDF). Each has its own key,
    // wrapped by the Master Key, and is kept as sealed pieces. `sha256` is
    // the plain file's hash and `doi` the article's DOI in lowercase, so
    // the same file or article is never kept twice.
    "CREATE TABLE attachments (
        id TEXT PRIMARY KEY,
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        mime TEXT NOT NULL,
        size INTEGER NOT NULL,
        sha256 TEXT NOT NULL UNIQUE,
        doi TEXT,
        key BLOB NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX attachments_by_note ON attachments(note_id, created_at);
    CREATE INDEX attachments_by_doi ON attachments(doi);
    CREATE TABLE attachment_pieces (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );",
    // 8: attachments travel to the account's other devices. `pushed` marks a
    // piece the sync server has; `attachment_inbox` holds the sealed pieces
    // of a file still on its way here, until all of them have come and the
    // file opens as the one its device kept.
    "ALTER TABLE attachment_pieces ADD COLUMN pushed INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE attachment_inbox (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );",
    // 9: search inside the PDFs. Which model a PDF's passages were made
    // with (a PDF never changes, so no fingerprint), and the passages with
    // the page each is printed on and its vector. `attachment_fts` indexes the
    // passages' words without keeping a second copy of them; the triggers
    // keep it in step, also when a passage goes because its file or note
    // was erased (the cascade fires them). `id` is declared so that a
    // VACUUM cannot renumber the rows the word index points at.
    "CREATE TABLE attachment_semantic (
        attachment_id TEXT PRIMARY KEY REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL
    );
    CREATE TABLE attachment_chunks (
        id INTEGER PRIMARY KEY,
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        page INTEGER NOT NULL,
        model TEXT NOT NULL,
        text TEXT NOT NULL,
        vec BLOB NOT NULL,
        UNIQUE (attachment_id, seq)
    );
    CREATE VIRTUAL TABLE attachment_fts USING fts5(
        text, content = 'attachment_chunks', content_rowid = 'id',
        tokenize = 'unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER attachment_chunks_in AFTER INSERT ON attachment_chunks BEGIN
        INSERT INTO attachment_fts (rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER attachment_chunks_out AFTER DELETE ON attachment_chunks BEGIN
        INSERT INTO attachment_fts (attachment_fts, rowid, text) VALUES ('delete', old.id, old.text);
    END;",
    // 10: which key version each member got first (`since`), so a key
    // change made on another of the owner's devices that leaves out
    // someone listed here before that key takes them off this list too.
    // Members kept from before count from 0: they were there before any
    // key change. `epoch_read:<note>` is the newest key epoch this device
    // read from the note's log (or the server stored for it); until now
    // `epoch_seen` meant just that.
    "ALTER TABLE note_members ADD COLUMN since INTEGER NOT NULL DEFAULT 0;
    INSERT OR IGNORE INTO meta (key, value)
        SELECT 'epoch_read:' || substr(key, 12), value FROM meta
        WHERE key LIKE 'epoch\\_seen:%' ESCAPE '\\';",
    // 11: the same file added on two devices at once is listed twice but
    // kept here once, under one of its ids. A server or account that never
    // had the other id's pieces gets them from here: they are sealed again
    // under that id's own key and wait in `attachment_copies` until the
    // server has each one, then go (they are never read here).
    "CREATE TABLE attachment_copies (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );",
    // 12: each contact's ML-KEM card (sync protocol 7), pinned the first
    // time one checks against their identity, so a different card offered
    // later (by a server that swapped it) is never used.
    "ALTER TABLE contacts ADD COLUMN kem_card BLOB",
    // 13: files whose document this device still owes the server a
    // settle for (sync protocol 13). The server keeps the document of a
    // file on its way provisional, and empties one nobody touched for a
    // month: the pieces of an upload whose device never came back. A row
    // here goes once the server says the document is settled. Each file
    // added here, received from another device or queued as a copy gets
    // one (see `Store::settles_ready`); `reaped_seen` is the head the
    // server last said it emptied the document at, so a settle that
    // crosses a newer emptying is answered with it, not taken. Files with
    // pieces still to send, and copies queued, owe one now; files sent
    // before this version are settled already (the server keeps documents
    // from before protocol 13 as they are).
    "CREATE TABLE attachment_unsettled (
        attachment_id TEXT PRIMARY KEY,
        reaped_seen INTEGER NOT NULL DEFAULT 0
    );
    INSERT OR IGNORE INTO attachment_unsettled (attachment_id)
        SELECT DISTINCT attachment_id FROM attachment_pieces WHERE pushed = 0;
    INSERT OR IGNORE INTO attachment_unsettled (attachment_id)
        SELECT DISTINCT attachment_id FROM attachment_copies;
    CREATE TRIGGER attachment_unsettled_gone AFTER DELETE ON attachments
    BEGIN
        DELETE FROM attachment_unsettled WHERE attachment_id = OLD.id;
    END",
    // 14: links between notes (phase 18). Who points to whom, worked out
    // on this device from each note's text and never sent anywhere: a row
    // says note `src` links to note `dst` at place `pos` (0 for its first
    // link), found in its text (`origin` 'text') or, later, in a board.
    // `dst` has no foreign key: a link may name a note this device does
    // not have (in a note shared with us) or one erased since. The index
    // by `dst` serves the backlinks. Filled for notes already here when
    // the vault next opens (qn-core's `Workspace::backfill_links`).
    "CREATE TABLE note_links (
        src TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        dst TEXT NOT NULL,
        origin TEXT NOT NULL,
        pos INTEGER NOT NULL,
        PRIMARY KEY (src, origin, dst)
    );
    CREATE INDEX links_by_dst ON note_links(dst, src)",
    // 15: which row of the word index holds each note's text. The index
    // cannot look a note up by `note_id` (an unindexed column: every
    // lookup read the whole index, so each save and each list of
    // passages grew with the vault); its row number it finds at once.
    // FTS5 keeps row numbers in an INTEGER PRIMARY KEY, so a VACUUM never
    // renumbers them. A note indexed twice (never written so, but cheap
    // to make sure of) keeps its newest row.
    "DELETE FROM notes_fts
        WHERE rowid NOT IN (SELECT MAX(rowid) FROM notes_fts GROUP BY note_id);
    CREATE TABLE notes_fts_rows (
        note_id TEXT PRIMARY KEY,
        fts_row INTEGER NOT NULL UNIQUE
    );
    INSERT INTO notes_fts_rows (note_id, fts_row) SELECT note_id, rowid FROM notes_fts",
    // 16: links drawn on a board (phase 18, deliverable 4b): an arrow from
    // the card of note `src` to the card of note `dst` on board `board`
    // links the two notes, worked out on this device from the board and
    // never sent anywhere. Kept apart from `note_links` (whose `src` is the
    // note that writes the link, and must be here) because neither note
    // here writes it: the board does, and erasing the board erases them.
    // `src` and `dst` have no foreign key, like `note_links.dst`: a card
    // may stand for a note this device does not hold. Filled for boards
    // already here when the vault next opens (qn-core's board backfill).
    "CREATE TABLE board_links (
        board TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        src TEXT NOT NULL,
        dst TEXT NOT NULL,
        PRIMARY KEY (board, src, dst)
    );
    CREATE INDEX board_links_by_dst ON board_links(dst, src)",
    // 17: link suggestions set aside (phase 18, deliverable 5): a row says
    // that, on this device, note `other` is no longer suggested as a link
    // for note `note`. Kept on this device only, like the link index, and
    // gone with the note. `other` has no foreign key: the note set aside
    // may be erased later, and the row then simply matches nothing.
    "CREATE TABLE link_dismissals (
        note TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        other TEXT NOT NULL,
        PRIMARY KEY (note, other)
    )",
    // 18: passages and their state kept per model (phase 20, deliverable
    // 2b). With two models to choose from, indexing a note with one no
    // longer throws away what the other made, so switching back finds its
    // vectors waiting. `note_fingerprints` keeps each note's current text
    // fingerprint; `note_indexed` says, for each model, from which text its
    // passages were made; `note_passages` and `pdf_passages` have the model
    // in their key. The PDF passages keep their row numbers, and their word
    // index is made again over the new table. Built as new tables, without
    // ALTER TABLE: each ALTER makes SQLite read the whole schema again,
    // which tripled the time to create a vault.
    "CREATE TABLE note_fingerprints (
        note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
        text_hash TEXT NOT NULL
    );
    INSERT INTO note_fingerprints (note_id, text_hash)
        SELECT note_id, text_hash FROM note_semantic;
    CREATE TABLE note_indexed (
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        indexed_hash TEXT NOT NULL,
        PRIMARY KEY (note_id, model)
    );
    INSERT INTO note_indexed (note_id, model, indexed_hash)
        SELECT note_id, model, indexed_hash FROM note_semantic
        WHERE model IS NOT NULL AND indexed_hash IS NOT NULL;
    DROP TABLE note_semantic;
    CREATE TABLE note_passages (
        note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        seq INTEGER NOT NULL,
        text TEXT NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (note_id, model, seq)
    );
    INSERT INTO note_passages (note_id, model, seq, text, vec)
        SELECT note_id, model, seq, text, vec FROM note_chunks;
    DROP TABLE note_chunks;
    CREATE TABLE attachment_indexed (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        PRIMARY KEY (attachment_id, model)
    );
    INSERT INTO attachment_indexed (attachment_id, model)
        SELECT attachment_id, model FROM attachment_semantic;
    DROP TABLE attachment_semantic;
    DROP TRIGGER attachment_chunks_in;
    DROP TRIGGER attachment_chunks_out;
    DROP TABLE attachment_fts;
    CREATE TABLE pdf_passages (
        id INTEGER PRIMARY KEY,
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        seq INTEGER NOT NULL,
        page INTEGER NOT NULL,
        text TEXT NOT NULL,
        vec BLOB NOT NULL,
        UNIQUE (attachment_id, model, seq)
    );
    INSERT INTO pdf_passages (id, attachment_id, model, seq, page, text, vec)
        SELECT id, attachment_id, model, seq, page, text, vec FROM attachment_chunks;
    DROP TABLE attachment_chunks;
    CREATE VIRTUAL TABLE pdf_fts USING fts5(
        text, content = 'pdf_passages', content_rowid = 'id',
        tokenize = 'unicode61 remove_diacritics 2'
    );
    INSERT INTO pdf_fts (pdf_fts) VALUES ('rebuild');
    CREATE TRIGGER pdf_passages_in AFTER INSERT ON pdf_passages BEGIN
        INSERT INTO pdf_fts (rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER pdf_passages_out AFTER DELETE ON pdf_passages BEGIN
        INSERT INTO pdf_fts (pdf_fts, rowid, text) VALUES ('delete', old.id, old.text);
    END",
    // 19: the images' vectors for the search by meaning (phase 20,
    // deliverable 3c), one per image and model, gone with the image. An
    // image is marked done in `attachment_indexed` as a PDF is; a picture
    // that would not read is done with no row here.
    "CREATE TABLE image_vectors (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (attachment_id, model)
    )",
    // 20: the vectors of the PDF pages that have a figure (phase 20,
    // deliverable 3d), one per page and model, gone with the PDF. A PDF
    // whose figures were read is marked in `attachment_indexed` under the
    // image model, which is not the text model, so the two readings of one
    // PDF keep their own marks; a PDF with no figure is done with no row.
    "CREATE TABLE pdf_figure_vectors (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        page INTEGER NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (attachment_id, model, page)
    )",
    // 21: the meetings recorded on this device (phase 20, deliverable 5).
    // A meeting keeps who agreed to what (`consent`, JSON) and, only when
    // the person chose to keep it, its sound in pieces, one row per piece
    // and source (0 the microphone, 1 the system's sound), 16-bit samples
    // at `rate`. `delete_after` is when the kept sound goes by itself.
    // Nothing here is synced: the sound stays on the device that heard it.
    "CREATE TABLE meetings (
        id TEXT PRIMARY KEY,
        started_at INTEGER NOT NULL,
        ended_at INTEGER,
        rate INTEGER NOT NULL,
        sources INTEGER NOT NULL,
        consent TEXT NOT NULL,
        keep INTEGER NOT NULL,
        delete_after INTEGER
    );
    CREATE TABLE meeting_sound (
        meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        source INTEGER NOT NULL,
        seq INTEGER NOT NULL,
        pcm BLOB NOT NULL,
        PRIMARY KEY (meeting_id, source, seq)
    )",
    // 22: a meeting's transcript, written while it is recorded (phase 20,
    // deliverable 6), one row per line with its source (0 the microphone,
    // 1 the system's sound) and its time from the start, and the names the
    // person gave each source. Gone with the meeting; never synced. A
    // meeting whose transcript lost lines (a slow or failing model, the
    // vault closed mid-way) is marked, so the list says so later. A meeting
    // being transcribed is marked pending until it ends: one the app never
    // got to stop is closed later with its transcript marked incomplete,
    // since pieces it had heard were never written.
    "ALTER TABLE meetings ADD COLUMN transcript_missing INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE meetings ADD COLUMN transcript_pending INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE meeting_lines (
        meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        source INTEGER NOT NULL,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        text TEXT NOT NULL
    );
    CREATE INDEX meeting_lines_by_time ON meeting_lines (meeting_id, start_ms);
    CREATE TABLE meeting_speakers (
        meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        source INTEGER NOT NULL,
        name TEXT NOT NULL,
        PRIMARY KEY (meeting_id, source)
    )",
    // 23: the voices told apart on one source (phase 20, deliverable 6b).
    // Each line says which voice of its source spoke it (0 for the source
    // as a whole, as before), and the person can name each voice. The
    // names table is rebuilt to key on the voice too; the names already
    // given move over as names of whole sources.
    "ALTER TABLE meeting_lines ADD COLUMN speaker INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE meeting_voices (
        meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        source INTEGER NOT NULL,
        speaker INTEGER NOT NULL,
        name TEXT NOT NULL,
        PRIMARY KEY (meeting_id, source, speaker)
    );
    INSERT INTO meeting_voices (meeting_id, source, speaker, name)
        SELECT meeting_id, source, 0, name FROM meeting_speakers;
    DROP TABLE meeting_speakers;
    ALTER TABLE meeting_voices RENAME TO meeting_speakers",
    // 24: a note or a folder the person marked sensitive (phase 20,
    // deliverable 8b). A note is guarded when it carries the mark or sits
    // in a folder that does, at any depth; a guarded note opens only after
    // the password is asked again. The mark travels in the manifest, so it
    // holds on every device of the account.
    "ALTER TABLE notes ADD COLUMN sensitive INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE folders ADD COLUMN sensitive INTEGER NOT NULL DEFAULT 0",
    // 25: the access diary (phase 20, deliverable 8c): one line each time a
    // sensitive note is opened, exported, shared, unmarked or deleted here,
    // each with a hash chained to the line before it (see `access.rs`).
    // Lines are only added: the table refuses a change or a removal.
    // Never synced.
    "CREATE TABLE access_log (
        seq INTEGER PRIMARY KEY,
        at INTEGER NOT NULL,
        action TEXT NOT NULL,
        target TEXT NOT NULL,
        title TEXT NOT NULL,
        detail TEXT NOT NULL,
        hash BLOB NOT NULL
    );
    CREATE TRIGGER access_log_no_update BEFORE UPDATE ON access_log
        BEGIN SELECT RAISE(ABORT, 'the access diary is only added to'); END;
    CREATE TRIGGER access_log_no_delete BEFORE DELETE ON access_log
        BEGIN SELECT RAISE(ABORT, 'the access diary is only added to'); END",
    // 26: notes whose content may not all be here yet (phase 20,
    // deliverable 8d): a row the manifest or a share brought from another
    // device is listed until its document has been read to its end here,
    // and an export writes it with what is here and names it as maybe
    // incomplete. `missing` marks a note whose log had updates that could
    // not be opened (a key not here): reading the log to its end does not
    // clear it, only reading it again from the start does. Never synced;
    // goes with its note. In a vault that has synced before, every note is
    // listed: whether its document was read to its end before this version
    // cannot be told from what is stored (updates kept from a first batch
    // look the same as a whole catch-up), and the next connection reads
    // each one to its end and clears it. A note someone else shared may
    // also have had an update skipped before this version (an invite from
    // an older app brought only the newest key) with the cursor already
    // past it: it gets `missing = 2`, a reading from the start owed, which
    // the next sync does before anything clears it.
    "CREATE TABLE notes_awaiting (
        note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
        missing INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO notes_awaiting (note_id, missing)
        SELECT n.id,
               CASE WHEN EXISTS (SELECT 1 FROM shared_notes s WHERE s.note_id = n.id)
                    THEN 2 ELSE 0 END
        FROM notes n
        WHERE EXISTS (SELECT 1 FROM meta WHERE key = 'sync_server')
           OR EXISTS (SELECT 1 FROM sync_cursors)",
    // 27: a meeting's own keys (phase 20, deliverable 8e). The kept sound
    // is sealed with `sound_key`, the transcript lines and the names given
    // to its speakers with `text_key`, each a random 256-bit key of that
    // meeting alone, on top of the vault's own encryption. Erasing a part
    // drops its key first: whatever of it a deleted page, the write-ahead
    // log or an old disk block still holds can no longer be read, even with
    // the vault's password. NULL is a meeting written before this, sealed
    // when the vault next opens; an empty key is a part already erased.
    // `samples` keeps the length of each piece of sound, since its sealed
    // bytes are longer. `n` numbers a meeting's lines from 1, in the order
    // written, so each line is sealed to its own place: two lines said at
    // the same moment cannot trade texts. (The row number would not do: a
    // VACUUM or a change of password may renumber it.)
    "ALTER TABLE meetings ADD COLUMN sound_key BLOB;
    ALTER TABLE meetings ADD COLUMN text_key BLOB;
    ALTER TABLE meeting_sound ADD COLUMN samples INTEGER NOT NULL DEFAULT 0;
    UPDATE meeting_sound SET samples = length(pcm) / 2;
    ALTER TABLE meeting_lines ADD COLUMN n INTEGER NOT NULL DEFAULT 0",
    // 28: a deadline for a meeting's transcript too (phase 20, deliverable
    // 8e, second part). `text_delete_after` is when the transcript lines
    // and the speakers' names go by themselves, with `text_key`; NULL keeps
    // them until the person deletes the meeting. It stays after they went,
    // as the record of when.
    "ALTER TABLE meetings ADD COLUMN text_delete_after INTEGER",
];

/// Runs the migrations this database has not had yet, each with its version bump in one
/// transaction, so a crash leaves it at a known version.
///
/// A vault already at a version past the last one here was opened by a newer app, and is
/// refused with [`StoreError::NewerVault`] before anything is read or written: this app
/// would read the newer shape with its older rules and could write over what it does not
/// know (migration 23, for one, keys the meeting names by voice; an older app clearing one
/// name would clear them all). Like a library that will not shelve a book by a
/// classification it never learnt, it hands it back instead.
pub fn migrate(conn: &Connection) -> Result<()> {
    let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let current = usize::try_from(found)
        .ok()
        .filter(|v| *v <= MIGRATIONS.len())
        .ok_or(StoreError::NewerVault {
            found,
            known: MIGRATIONS.len(),
        })?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        conn.execute_batch(&format!(
            "BEGIN; {sql}; PRAGMA user_version = {}; COMMIT;",
            i + 1
        ))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault a newer app moved past the last migration here is handed
    /// back untouched, its version and tables as they were; a negative
    /// version (not one any app writes) is refused the same way.
    #[test]
    fn a_vault_from_a_newer_app_is_refused_and_left_as_it_was() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let newer = MIGRATIONS.len() as i64 + 1;
        conn.execute_batch(&format!("PRAGMA user_version = {newer};"))
            .unwrap();
        let tables = |c: &Connection| -> i64 {
            c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
                .unwrap()
        };
        let before = tables(&conn);
        assert!(matches!(
            migrate(&conn),
            Err(StoreError::NewerVault { found, known })
                if found == newer && known == MIGRATIONS.len()
        ));
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!((version, tables(&conn)), (newer, before));
        conn.execute_batch("PRAGMA user_version = -1;").unwrap();
        assert!(matches!(
            migrate(&conn),
            Err(StoreError::NewerVault { found: -1, .. })
        ));
    }

    /// Migration 26 lists every note of a vault that has synced, with
    /// content stored or not (a first batch looks like a whole catch-up),
    /// a note someone else shared owing a reading from the start, and lists
    /// nothing in a vault that never synced (its notes were all made here).
    #[test]
    fn every_note_waits_only_in_a_vault_that_synced() {
        for synced in [false, true] {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            // Version 25 as recorded before this migration
            // (`tests/fixtures/cofre-v25.sql`), not today's migrations, which
            // the same change could edit.
            conn.execute_batch(include_str!("../tests/fixtures/cofre-v25.sql"))
                .unwrap();
            conn.execute_batch("PRAGMA user_version = 25;").unwrap();
            conn.execute_batch(
                "INSERT INTO notes (id, kind, title, excerpt, pinned, created_at, updated_at, key_version)
                     VALUES ('cheia', 'doc', '', '', 0, 1, 1, 1),
                            ('vazia', 'doc', '', '', 0, 1, 1, 1),
                            ('alheia', 'doc', '', '', 0, 1, 1, 1);
                 INSERT INTO note_updates (note_id, data, synced) VALUES ('cheia', x'01', 1);
                 INSERT INTO shared_notes (note_id, owner) VALUES ('alheia', x'07');",
            )
            .unwrap();
            if synced {
                conn.execute_batch("INSERT INTO sync_cursors (doc, cursor) VALUES (x'00', 3);")
                    .unwrap();
            }
            migrate(&conn).unwrap();
            let waiting: Vec<(String, i64)> = conn
                .prepare("SELECT note_id, missing FROM notes_awaiting ORDER BY note_id")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<std::result::Result<_, _>>()
                .unwrap();
            let waiting: Vec<(&str, i64)> = waiting.iter().map(|(n, m)| (n.as_str(), *m)).collect();
            let expected: &[(&str, i64)] = if synced {
                &[("alheia", 2), ("cheia", 0), ("vazia", 0)]
            } else {
                &[]
            };
            assert_eq!(waiting, expected, "synced: {synced}");
        }
    }

    /// Migration 23 keeps the names a vault already had, as names of whole
    /// sources, and its lines, as spoken by the source as a whole; a voice
    /// told apart can then be named beside them, and still goes with its
    /// meeting.
    #[test]
    fn names_and_lines_from_before_the_voices_are_kept() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        // Version 22 as recorded before this migration
        // (`tests/fixtures/cofre-v22.sql`), not today's migrations, which
        // the same change could edit.
        conn.execute_batch(include_str!("../tests/fixtures/cofre-v22.sql"))
            .unwrap();
        conn.execute_batch("PRAGMA user_version = 22;").unwrap();
        conn.execute_batch(
            "INSERT INTO meetings (id, started_at, rate, sources, consent, keep)
                 VALUES ('m1', 1, 16000, 3, '{}', 0);
             INSERT INTO meeting_lines (meeting_id, source, start_ms, end_ms, text)
                 VALUES ('m1', 1, 0, 900, 'bom dia');
             INSERT INTO meeting_speakers (meeting_id, source, name) VALUES ('m1', 1, 'Equipe');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let line: (u8, u8, String) = conn
            .query_row("SELECT source, speaker, text FROM meeting_lines", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(line, (1, 0, "bom dia".to_owned()));
        conn.execute(
            "INSERT INTO meeting_speakers (meeting_id, source, speaker, name)
                 VALUES ('m1', 1, 2, 'Dra. Ana')",
            [],
        )
        .unwrap();
        let names: Vec<(u8, u8, String)> = conn
            .prepare("SELECT source, speaker, name FROM meeting_speakers ORDER BY speaker")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            names,
            [(1, 0, "Equipe".to_owned()), (1, 2, "Dra. Ana".to_owned())]
        );
        conn.execute("DELETE FROM meetings WHERE id = 'm1'", [])
            .unwrap();
        let left: i64 = conn
            .query_row("SELECT count(*) FROM meeting_speakers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "the names still go with their meeting");
    }
}
