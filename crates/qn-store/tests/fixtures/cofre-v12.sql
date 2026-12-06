-- O esquema do cofre na versão 12, gravado do commit e718462
-- (crates/qn-store/src/schema.rs, migrações 1 a 12) antes da migração 13.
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
    CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);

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
    );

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
    );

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
    );

-- 6
ALTER TABLE folders ADD COLUMN icon TEXT;
    ALTER TABLE folders ADD COLUMN color TEXT;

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
    );

-- 8
ALTER TABLE attachment_pieces ADD COLUMN pushed INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE attachment_inbox (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );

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
    END;

-- 10
ALTER TABLE note_members ADD COLUMN since INTEGER NOT NULL DEFAULT 0;
    INSERT OR IGNORE INTO meta (key, value)
        SELECT 'epoch_read:' || substr(key, 12), value FROM meta
        WHERE key LIKE 'epoch\_seen:%' ESCAPE '\';

-- 11
CREATE TABLE attachment_copies (
        attachment_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        total INTEGER NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (attachment_id, seq)
    );

-- 12
ALTER TABLE contacts ADD COLUMN kem_card BLOB;
