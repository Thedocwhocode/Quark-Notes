use rusqlite::Connection;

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
];

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current: usize =
        conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        conn.execute_batch(&format!(
            "BEGIN; {sql}; PRAGMA user_version = {}; COMMIT;",
            i + 1
        ))?;
    }
    Ok(())
}
