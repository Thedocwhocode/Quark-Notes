-- O esquema do cofre na versão 25, gravado do commit b7ccd45
-- (crates/qn-store/src/schema.rs, migrações 1 a 25) antes da migração 26.
-- Não edite: é a referência para o teste de migração.

-- 1
CREATE TABLE folders (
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
    CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);;

-- 2
ALTER TABLE note_updates ADD COLUMN update_id BLOB;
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
    );;

-- 3
ALTER TABLE shared_notes ADD COLUMN role TEXT NOT NULL DEFAULT 'editor';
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
    );;

-- 4
ALTER TABLE contacts ADD COLUMN name TEXT NOT NULL DEFAULT '';

-- 5
CREATE TABLE note_semantic (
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
    );;

-- 6
ALTER TABLE folders ADD COLUMN icon TEXT;
    ALTER TABLE folders ADD COLUMN color TEXT;;

-- 7
CREATE TABLE attachments (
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
    );;

-- 8
ALTER TABLE attachment_pieces ADD COLUMN pushed INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE attachment_inbox (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );;

-- 9
CREATE TABLE attachment_semantic (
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
    END;;

-- 10
ALTER TABLE note_members ADD COLUMN since INTEGER NOT NULL DEFAULT 0;
    INSERT OR IGNORE INTO meta (key, value)
        SELECT 'epoch_read:' || substr(key, 12), value FROM meta
        WHERE key LIKE 'epoch\_seen:%' ESCAPE '\';;

-- 11
CREATE TABLE attachment_copies (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );;

-- 12
ALTER TABLE contacts ADD COLUMN kem_card BLOB;

-- 13
CREATE TABLE attachment_unsettled (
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
    END;

-- 14
CREATE TABLE note_links (
        src TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        dst TEXT NOT NULL,
        origin TEXT NOT NULL,
        pos INTEGER NOT NULL,
        PRIMARY KEY (src, origin, dst)
    );
    CREATE INDEX links_by_dst ON note_links(dst, src);

-- 15
DELETE FROM notes_fts
        WHERE rowid NOT IN (SELECT MAX(rowid) FROM notes_fts GROUP BY note_id);
    CREATE TABLE notes_fts_rows (
        note_id TEXT PRIMARY KEY,
        fts_row INTEGER NOT NULL UNIQUE
    );
    INSERT INTO notes_fts_rows (note_id, fts_row) SELECT note_id, rowid FROM notes_fts;

-- 16
CREATE TABLE board_links (
        board TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        src TEXT NOT NULL,
        dst TEXT NOT NULL,
        PRIMARY KEY (board, src, dst)
    );
    CREATE INDEX board_links_by_dst ON board_links(dst, src);

-- 17
CREATE TABLE link_dismissals (
        note TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        other TEXT NOT NULL,
        PRIMARY KEY (note, other)
    );

-- 18
CREATE TABLE note_fingerprints (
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
    END;

-- 19
CREATE TABLE image_vectors (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (attachment_id, model)
    );

-- 20
CREATE TABLE pdf_figure_vectors (
        attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        page INTEGER NOT NULL,
        vec BLOB NOT NULL,
        PRIMARY KEY (attachment_id, model, page)
    );

-- 21
CREATE TABLE meetings (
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
    );

-- 22
ALTER TABLE meetings ADD COLUMN transcript_missing INTEGER NOT NULL DEFAULT 0;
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
    );

-- 23
ALTER TABLE meeting_lines ADD COLUMN speaker INTEGER NOT NULL DEFAULT 0;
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
    ALTER TABLE meeting_voices RENAME TO meeting_speakers;

-- 24
ALTER TABLE notes ADD COLUMN sensitive INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE folders ADD COLUMN sensitive INTEGER NOT NULL DEFAULT 0;

-- 25
CREATE TABLE access_log (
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
        BEGIN SELECT RAISE(ABORT, 'the access diary is only added to'); END;
