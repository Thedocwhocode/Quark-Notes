use qn_crypto::Key32;
use qn_store::*;

/// The type of an attached PDF.
const PDF: &str = "application/pdf";
/// The type of an attached image.
const PNG: &str = "image/png";

fn note(id: &str, folder: Option<&str>, updated: i64) -> NoteRow {
    NoteRow {
        id: id.into(),
        folder_id: folder.map(Into::into),
        kind: NoteKind::Doc,
        title: format!("title {id}"),
        excerpt: String::new(),
        pinned: false,
        created_at: 1,
        updated_at: updated,
        trashed_at: None,
        key_version: 1,
        sensitive: false,
        guarded: false,
    }
}

fn mem() -> Store {
    Store::open_in_memory(&Key32::random().unwrap()).unwrap()
}

/// A vault in memory with one note, `n1`, holding the file `a1` made of
/// these pieces, none on the server yet.
fn mem_with_file(pieces: &[&[u8]]) -> Store {
    let mut s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    let pieces: Vec<Vec<u8>> = pieces.iter().map(|p| p.to_vec()).collect();
    s.put_attachment(&attachment("a1", "n1", "h1", None, 1), &pieces)
        .unwrap();
    s
}

/// Runs `sql` straight on the encrypted vault file at `path`, past the
/// store: how a test builds a vault as an older version left it.
fn run_raw(path: &std::path::Path, key: &Key32, sql: &str) {
    let conn = rusqlite::Connection::open(path).unwrap();
    let hex: String = key.expose().iter().map(|b| format!("{b:02x}")).collect();
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\";"))
        .unwrap();
    conn.execute_batch(sql).unwrap();
}

/// Finding 8: the copy under a new key holds everything, opens only with
/// that key, and leaves the original as it was.
#[test]
fn export_rekeyed_copies_everything_under_the_new_key_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.db");
    let copy = dir.path().join("notes.db.next");
    let old = Key32::random().unwrap();
    let new = Key32::random().unwrap();
    let s = Store::open(&path, &old).unwrap();
    s.put_note(&note("n1", None, 1)).unwrap();
    s.index_text("n1", "Segredo", "PALAVRA-UNICA-QUE-NAO-PODE-VAZAR")
        .unwrap();
    s.put_note_key("n1", 1, b"wrapped-1").unwrap();
    s.put_note_key("n1", 2, b"wrapped-2").unwrap();
    s.set_meta("seen_generation", b"7").unwrap();
    s.export_rekeyed(&copy, &new).unwrap();
    // A second export onto the same file is refused, not merged.
    assert!(s.export_rekeyed(&copy, &new).is_err());
    drop(s);

    let raw = std::fs::read(&copy).unwrap();
    assert!(!raw.windows(13).any(|w| w == b"PALAVRA-UNICA"));
    assert!(matches!(
        Store::open(&copy, &old),
        Err(StoreError::WrongKey)
    ));
    let c = Store::open(&copy, &new).unwrap();
    assert_eq!(c.note("n1").unwrap().title, "title n1");
    assert_eq!(
        c.all_note_keys().unwrap(),
        vec![
            ("n1".to_owned(), 1, b"wrapped-1".to_vec()),
            ("n1".to_owned(), 2, b"wrapped-2".to_vec()),
        ]
    );
    assert_eq!(c.meta("seen_generation").unwrap().unwrap(), b"7");
    assert!(!c.search("PALAVRA", 5).unwrap().is_empty());
    drop(c);
    // The original still opens with its own key, untouched.
    let o = Store::open(&path, &old).unwrap();
    assert_eq!(o.note("n1").unwrap().title, "title n1");
    assert!(matches!(
        Store::open(&path, &new),
        Err(StoreError::WrongKey)
    ));
    drop(o);
    // The schema version came along, so opening the copy migrated nothing.
    let ver = |p: &std::path::Path, k: &Key32| {
        let s = Store::open(p, k).unwrap();
        s.schema_version().unwrap()
    };
    assert_eq!(ver(&copy, &new), ver(&path, &old));
}

/// The stand-in a vault's handle holds while its database file is swapped
/// refuses every write, so nothing written to it is lost in silence.
#[test]
fn a_closed_store_refuses_every_write() {
    let s = Store::closed().unwrap();
    assert!(s.put_note(&note("n1", None, 1)).is_err());
    assert!(s.set_meta("k", b"v").is_err());
    assert!(s.note("n1").is_err());
}

#[test]
fn file_on_disk_is_encrypted_and_needs_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let key = Key32::random().unwrap();
    {
        let s = Store::open(&path, &key).unwrap();
        s.put_note(&note("n1", None, 1)).unwrap();
        s.index_text("n1", "Segredo", "PALAVRA-UNICA-QUE-NAO-PODE-VAZAR")
            .unwrap();
    }
    let raw = std::fs::read(&path).unwrap();
    let needle = b"PALAVRA-UNICA";
    assert!(!raw.windows(needle.len()).any(|w| w == needle));
    assert!(!raw.starts_with(b"SQLite format 3"));

    assert!(matches!(
        Store::open(&path, &Key32::random().unwrap()),
        Err(StoreError::WrongKey)
    ));
    let s = Store::open(&path, &key).unwrap();
    assert_eq!(s.note("n1").unwrap().title, "title n1");
}

#[test]
fn listing_orders_pinned_then_recent_and_hides_trash() {
    let s = mem();
    s.put_note(&note("old", None, 1)).unwrap();
    s.put_note(&note("new", None, 5)).unwrap();
    let mut pinned = note("pin", None, 0);
    pinned.pinned = true;
    s.put_note(&pinned).unwrap();
    let mut gone = note("gone", None, 9);
    gone.trashed_at = Some(10);
    s.put_note(&gone).unwrap();
    let ids: Vec<_> = s.notes(None).unwrap().into_iter().map(|n| n.id).collect();
    assert_eq!(ids, ["pin", "new", "old"]);
    assert_eq!(s.trashed().unwrap()[0].id, "gone");
    s.purge_note("gone").unwrap();
    assert!(s.trashed().unwrap().is_empty());
}

#[test]
fn deleting_a_folder_never_loses_notes() {
    let s = mem();
    let f = |id: &str, parent: Option<&str>| Folder {
        id: id.into(),
        parent_id: parent.map(Into::into),
        name: id.into(),
        sort: 0,
        icon: None,
        color: None,
        sensitive: false,
    };
    s.put_folder(&f("work", None)).unwrap();
    s.put_folder(&f("proj", Some("work"))).unwrap();
    s.put_note(&note("n1", Some("work"), 1)).unwrap();
    s.put_note(&note("n2", Some("proj"), 1)).unwrap();
    s.delete_folder("work").unwrap();
    assert_eq!(s.note("n1").unwrap().folder_id, None);
    assert_eq!(s.note("n2").unwrap().folder_id.as_deref(), Some("proj"));
    let proj = s
        .folders()
        .unwrap()
        .into_iter()
        .find(|x| x.id == "proj")
        .unwrap();
    assert_eq!(proj.parent_id, None);
    assert_eq!(s.notes(Some("")).unwrap().len(), 1);
    assert!(matches!(
        s.delete_folder("nope"),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn compaction_keeps_unsynced_updates() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    let a = s.append_update("n", b"a", false, None).unwrap().unwrap();
    let b = s.append_update("n", b"b", false, None).unwrap().unwrap();
    s.mark_synced(&[a]).unwrap();
    s.compact("n", b"snap", b).unwrap();
    assert_eq!(s.snapshot("n").unwrap().as_deref(), Some(&b"snap"[..]));
    let left: Vec<_> = s
        .updates("n")
        .unwrap()
        .into_iter()
        .map(|u| u.data)
        .collect();
    assert_eq!(left, [b"b".to_vec()]);
    assert_eq!(s.unsynced(100).unwrap().len(), 1);
}

#[test]
fn received_updates_are_stored_once_and_pushes_are_marked_by_id() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    let id = [9u8; 16];
    assert!(
        s.append_update("n", b"x", true, Some(id))
            .unwrap()
            .is_some()
    );
    assert!(
        s.append_update("n", b"x", true, Some(id))
            .unwrap()
            .is_none()
    );
    s.append_update("n", b"local", false, None).unwrap();
    let pending = s.unsynced(100).unwrap();
    assert_eq!(pending.len(), 1);
    let local_id = pending[0].1.update_id.unwrap();
    s.mark_pushed(&local_id).unwrap();
    assert!(s.unsynced(100).unwrap().is_empty());

    assert!(s.append_manifest_update(b"m1", false, &[1; 16]).unwrap());
    assert!(!s.append_manifest_update(b"m1", false, &[1; 16]).unwrap());
    assert_eq!(s.unsynced_manifest(10).unwrap().len(), 1);
    s.mark_pushed(&[1; 16]).unwrap();
    assert!(s.unsynced_manifest(10).unwrap().is_empty());
    s.compact_manifest(b"snap", 99).unwrap();
    assert!(s.manifest_updates().unwrap().is_empty());
    assert_eq!(
        s.meta("manifest_snapshot").unwrap().as_deref(),
        Some(&b"snap"[..])
    );
}

#[test]
fn cursors_only_move_forward() {
    let s = mem();
    let doc = [3u8; 16];
    assert_eq!(s.cursor(&doc).unwrap(), 0);
    s.advance_cursor(&doc, 5).unwrap();
    s.advance_cursor(&doc, 2).unwrap();
    assert_eq!(s.cursor(&doc).unwrap(), 5);
    // Only a reset takes it back to the start, and only for that document.
    let other = [4u8; 16];
    s.advance_cursor(&other, 7).unwrap();
    s.reset_cursor(&doc).unwrap();
    assert_eq!(s.cursor(&doc).unwrap(), 0);
    assert_eq!(s.cursor(&other).unwrap(), 7);
}

#[test]
fn shares_members_and_inbox() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    s.set_note_owner("n", &[4; 16]).unwrap();
    assert_eq!(s.note_owner("n").unwrap(), Some([4; 16]));
    assert_eq!(
        s.shared_notes().unwrap(),
        vec![("n".to_string(), [4u8; 16])]
    );
    s.add_member_with_role("n", &[5; 16], "qn1:abc", "editor")
        .unwrap();
    assert_eq!(
        s.members("n").unwrap(),
        vec![([5u8; 16], "qn1:abc".to_string())]
    );
    s.remove_member("n", &[5; 16]).unwrap();
    assert!(s.members("n").unwrap().is_empty());

    assert!(s.put_incoming_share(7, &[6; 16], b"sealed", 10).unwrap());
    assert!(!s.put_incoming_share(7, &[6; 16], b"sealed", 11).unwrap());
    s.answer_incoming_share(7, "accept").unwrap();
    let inbox = s.incoming_shares().unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].answer.as_deref(), Some("accept"));
    s.drop_incoming_share(7).unwrap();
    assert!(s.incoming_shares().unwrap().is_empty());
    assert!(s.answer_incoming_share(7, "decline").is_err());

    // Purging a note drops what hangs off it.
    s.purge_note("n").unwrap();
    assert!(s.shared_notes().unwrap().is_empty());
}

#[test]
fn version_one_databases_migrate() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v1.db");
    let key = Key32::random().unwrap();
    // Build a v1 database by hand: schema 1 only (its word index too, which
    // migration 15 maps, and its snapshots, which migration 26 reads), one
    // old update.
    run_raw(
        &path,
        &key,
        "CREATE TABLE folders (id TEXT PRIMARY KEY, parent_id TEXT REFERENCES folders(id) ON DELETE SET NULL, name TEXT NOT NULL, sort INTEGER NOT NULL DEFAULT 0);
             INSERT INTO folders (id, name) VALUES ('f', 'Antiga');
             CREATE TABLE notes (id TEXT PRIMARY KEY, folder_id TEXT, kind TEXT NOT NULL DEFAULT 'doc', title TEXT NOT NULL DEFAULT '', excerpt TEXT NOT NULL DEFAULT '', pinned INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, trashed_at INTEGER, key_version INTEGER NOT NULL DEFAULT 1);
             CREATE TABLE note_updates (seq INTEGER PRIMARY KEY AUTOINCREMENT, note_id TEXT NOT NULL, data BLOB NOT NULL, synced INTEGER NOT NULL DEFAULT 0);
             INSERT INTO notes (id, created_at, updated_at) VALUES ('n', 1, 1);
             INSERT INTO note_updates (note_id, data) VALUES ('n', x'01');
             CREATE TABLE note_snapshots (note_id TEXT PRIMARY KEY, data BLOB NOT NULL);
             CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
             CREATE VIRTUAL TABLE notes_fts USING fts5(note_id UNINDEXED, title, body, tokenize = 'unicode61 remove_diacritics 2');
             PRAGMA user_version = 1;",
    );
    let s = Store::open(&path, &key).unwrap();
    let pending = s.unsynced(10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].1.update_id, None);
    let id = s.ensure_update_id(pending[0].1.seq).unwrap();
    assert_eq!(s.ensure_update_id(pending[0].1.seq).unwrap(), id);
    // A folder from version 1 comes through with no icon or color.
    let folders = s.folders().unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(
        (folders[0].icon.as_deref(), folders[0].color.as_deref()),
        (None, None)
    );
}

#[test]
fn search_finds_prefixes_and_ignores_accents_and_trash() {
    let s = mem();
    s.put_note(&note("a", None, 1)).unwrap();
    s.put_note(&note("b", None, 1)).unwrap();
    s.index_text("a", "Reunião", "Pauta da reunião sobre o Quark")
        .unwrap();
    s.index_text("b", "Lista", "pão, café").unwrap();
    assert_eq!(s.search("quar", 10).unwrap()[0].0, "a");
    assert_eq!(s.search("reuniao", 10).unwrap()[0].0, "a");
    assert_eq!(s.search("cafe", 10).unwrap()[0].0, "b");
    assert!(
        s.search("\"); DROP TABLE notes; --", 10)
            .unwrap()
            .is_empty()
    );
    let mut trashed = note("b", None, 1);
    trashed.trashed_at = Some(2);
    s.put_note(&trashed).unwrap();
    assert!(s.search("cafe", 10).unwrap().is_empty());
}

#[test]
fn a_word_with_punctuation_is_found_and_the_texts_own_brackets_are_not_taken_for_a_match() {
    let s = mem();
    s.put_note(&note("a", None, 1)).unwrap();
    s.put_note(&note("b", None, 1)).unwrap();
    s.index_text("a", "Pandemia", "Casos de COVID-19 e de IL-6 alta")
        .unwrap();
    s.index_text(
        "b",
        "Leitura",
        "Veja [o guia](https://x.org) sobre sepse [12]",
    )
    .unwrap();
    // The text was indexed as "covid" and "19": the typed word matches it.
    assert_eq!(s.search("COVID-19", 10).unwrap()[0].0, "a");
    assert_eq!(s.search("il-6", 10).unwrap()[0].0, "a");
    // The words must still come in that order.
    assert!(s.search("19-covid", 10).unwrap().is_empty());
    let hit = &s.search("sepse", 10).unwrap()[0];
    assert_eq!(hit.0, "b");
    assert!(hit.1.contains("[sepse]"), "{}", hit.1);
    assert!(
        hit.1.contains("(o guia)") && hit.1.contains("(12)"),
        "{}",
        hit.1
    );
    assert_eq!(hit.1.matches('[').count(), 1, "{}", hit.1);
}

#[test]
fn a_word_typed_with_a_separate_accent_or_a_hyphen_finds_the_word_as_indexed() {
    let s = mem();
    s.put_note(&note("a", None, 1)).unwrap();
    // "followup" is how a PDF's "follow-" at the end of a line and "up"
    // on the next are kept once joined.
    s.index_text("a", "Coorte", "Lactato sérico no followup")
        .unwrap();
    // The accent typed as its own mark, as some keyboards and PDFs do.
    assert_eq!(s.search("se\u{301}rico", 10).unwrap()[0].0, "a");
    assert_eq!(s.search("follow-up", 10).unwrap()[0].0, "a");
    assert_eq!(s.search("lactato follow-up", 10).unwrap()[0].0, "a");
    assert!(s.search("follow-down", 10).unwrap().is_empty());
}

#[test]
fn transaction_rolls_back_on_error() {
    let mut s = mem();
    let r: Result<()> = s.transaction(|s| {
        s.put_note(&note("n", None, 1))?;
        Err(StoreError::NotFound("boom".into()))
    });
    assert!(r.is_err());
    assert!(s.notes(None).unwrap().is_empty());
}

#[test]
fn note_keys_and_meta_roundtrip() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    s.put_note_key("n", 1, b"w1").unwrap();
    s.put_note_key("n", 2, b"w2").unwrap();
    assert_eq!(
        s.note_keys("n").unwrap(),
        vec![(1, b"w1".to_vec()), (2, b"w2".to_vec())]
    );
    s.set_meta("k", b"v").unwrap();
    assert_eq!(s.meta("k").unwrap().as_deref(), Some(&b"v"[..]));
    assert_eq!(s.meta("missing").unwrap(), None);
}

/// A key from the manifest never replaces one already here (the one read
/// from the note's log is the authority for its version); forgetting a
/// version takes only that one; a new server forgets which epochs it saw.
#[test]
fn a_key_is_added_only_where_none_is_and_forgotten_by_version() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    s.put_note_key("n", 1, b"w1").unwrap();
    s.put_note_key("n", 2, b"do log").unwrap();
    s.add_note_key("n", 2, b"do manifesto").unwrap();
    s.add_note_key("n", 3, b"w3").unwrap();
    assert_eq!(
        s.note_keys("n").unwrap(),
        vec![
            (1, b"w1".to_vec()),
            (2, b"do log".to_vec()),
            (3, b"w3".to_vec())
        ]
    );
    s.delete_note_key("n", 3).unwrap();
    assert_eq!(s.note_keys("n").unwrap().len(), 2);
    s.raise_meta_u32("epoch_seen:n", 3).unwrap();
    s.raise_meta_u32("epoch_seenxn", 3).unwrap();
    // The pauses kept for a full account were about the old account.
    s.set_meta("sync_quota_pauses", b"{}").unwrap();
    s.clear_sync_state().unwrap();
    assert_eq!(s.meta("epoch_seen:n").unwrap(), None);
    assert_eq!(s.meta("sync_quota_pauses").unwrap(), None);
    assert!(
        s.meta("epoch_seenxn").unwrap().is_some(),
        "_ is not a wildcard"
    );
}

#[test]
fn unsynced_pages_past_rows_a_caller_skips() {
    let s = mem();
    s.put_note(&note("old", None, 1)).unwrap();
    s.put_note(&note("new", None, 2)).unwrap();
    for i in 0..5u8 {
        s.append_update("old", &[i], false, None).unwrap();
    }
    s.append_update("new", b"x", false, None).unwrap();
    let first = s.unsynced(3).unwrap();
    assert!(first.iter().all(|(n, _)| n == "old"));
    let last = first.last().unwrap().1.seq;
    let rest = s.unsynced_after(last, 3).unwrap();
    assert_eq!(rest.len(), 3);
    assert_eq!(rest.last().unwrap().0, "new");
    assert!(
        s.unsynced_after(rest.last().unwrap().1.seq, 3)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn semantic_vectors_follow_the_text_and_never_save_stale_work() {
    let mut s = mem();
    s.put_note(&note("a", None, 2)).unwrap();
    s.put_note(&note("b", None, 1)).unwrap();
    s.index_text("a", "Consulta", "pressão alta").unwrap();
    s.index_text("b", "Bolo", "cenoura").unwrap();
    // A vault from before semantic search: fingerprints are filled once.
    let missing = s.texts_without_hash().unwrap();
    assert_eq!(missing.len(), 2);
    s.set_text_hash("a", "h1").unwrap();
    s.set_text_hash("b", "g1").unwrap();
    s.set_text_hash("ghost", "x").unwrap(); // no such note: ignored
    assert!(s.texts_without_hash().unwrap().is_empty());

    let pending = s.semantic_pending("m", 10).unwrap();
    assert_eq!(
        pending,
        vec![("a".into(), "h1".into()), ("b".into(), "g1".into())]
    );
    let texts = s.indexed_texts(&["a".into()]).unwrap();
    assert_eq!(
        texts,
        vec![("a".into(), "Consulta".into(), "pressão alta".into())]
    );

    let vecs = vec![("Consulta\npressão alta".to_string(), vec![0u8, 0, 128, 63])];
    assert!(s.save_chunks("a", "m", "h1", &vecs).unwrap());
    assert_eq!(s.semantic_pending("m", 10).unwrap().len(), 1);
    assert_eq!(s.semantic_progress("m").unwrap(), (1, 2));
    assert_eq!(
        s.chunk_vectors("m").unwrap(),
        vec![("a".into(), 0, vec![0, 0, 128, 63])]
    );
    assert_eq!(
        s.chunk_text("a", "m", 0).unwrap().as_deref(),
        Some("Consulta\npressão alta")
    );

    // Edited while its vectors were being made: the save is refused.
    s.set_text_hash("b", "g2").unwrap();
    assert!(!s.save_chunks("b", "m", "g1", &vecs).unwrap());
    // Edited after: pending again. Another model: everything pending.
    s.set_text_hash("a", "h2").unwrap();
    assert_eq!(s.semantic_pending("m", 10).unwrap().len(), 2);
    assert!(s.save_chunks("a", "m", "h2", &vecs).unwrap());
    assert_eq!(s.semantic_pending("other", 10).unwrap().len(), 2);

    // Trashed notes are not indexed; purged notes lose their vectors.
    let mut t = note("b", None, 1);
    t.trashed_at = Some(3);
    s.put_note(&t).unwrap();
    assert_eq!(s.semantic_progress("m").unwrap(), (1, 1));
    s.purge_note("a").unwrap();
    assert!(s.chunk_vectors("m").unwrap().is_empty());
}

/// Finding 5 of PR 147: each model keeps what it made, so switching back
/// re-embeds nothing; a note edited since loses the other models' old
/// passages, so the words deleted do not stay behind.
#[test]
fn each_model_keeps_its_vectors_and_an_edit_drops_the_old_text_everywhere() {
    let mut s = mem();
    s.put_note(&note("a", None, 1)).unwrap();
    s.index_text("a", "Consulta", "pressão alta").unwrap();
    s.set_text_hash("a", "h1").unwrap();
    let vecs = |text: &str| vec![(text.to_string(), vec![0u8, 0, 128, 63])];

    assert!(s.save_chunks("a", "e5", "h1", &vecs("antes")).unwrap());
    assert!(s.save_chunks("a", "gemma", "h1", &vecs("antes")).unwrap());
    // Back to e5: nothing to do, its vectors and passage are there.
    assert!(s.semantic_pending("e5", 10).unwrap().is_empty());
    assert!(s.semantic_current("a", "e5").unwrap());
    assert_eq!(s.semantic_progress("e5").unwrap(), (1, 1));
    assert_eq!(s.chunk_vectors("e5").unwrap().len(), 1);
    assert_eq!(
        s.chunk_text("a", "e5", 0).unwrap().as_deref(),
        Some("antes")
    );

    // Edited and read again by gemma: e5's passage of the old text goes.
    s.set_text_hash("a", "h2").unwrap();
    assert_eq!(s.semantic_stale("e5").unwrap(), vec!["a".to_string()]);
    assert!(s.save_chunks("a", "gemma", "h2", &vecs("depois")).unwrap());
    assert!(s.chunk_vectors("e5").unwrap().is_empty());
    assert_eq!(s.chunk_text("a", "e5", 0).unwrap(), None);
    assert_eq!(
        s.chunk_text("a", "gemma", 0).unwrap().as_deref(),
        Some("depois")
    );
    assert_eq!(s.semantic_pending("e5", 10).unwrap().len(), 1);
    assert_eq!(s.semantic_progress("gemma").unwrap(), (1, 1));

    // Taken out of the index: nothing of either model is left.
    assert!(s.save_chunks("a", "e5", "h2", &vecs("depois")).unwrap());
    s.unindex("a").unwrap();
    assert!(s.chunk_vectors("e5").unwrap().is_empty());
    assert!(s.chunk_vectors("gemma").unwrap().is_empty());
}

/// Migration 18 keeps what each vault had: a note's passages and state
/// under the model that made them, a PDF's passages with their row numbers
/// (so their words are still found, by a word index made again over
/// them), and triggers that keep that index in step.
#[test]
fn a_vault_from_before_keeps_its_passages_under_their_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v12-sem.db");
    let key = Key32::random().unwrap();
    // Version 12 as recorded (`fixtures/cofre-v12.sql`), with rows in its
    // own columns: one note indexed by e5, one never read, and a PDF.
    run_raw(
        &path,
        &key,
        &(include_str!("fixtures/cofre-v12.sql").to_owned()
            + "PRAGMA user_version = 12;
         INSERT INTO notes (id, created_at, updated_at) VALUES ('n1', 1, 1), ('n2', 1, 1);
         INSERT INTO note_semantic (note_id, text_hash, model, indexed_hash)
             VALUES ('n1', 'h1', 'e5', 'h1'), ('n2', 'g1', NULL, NULL);
         INSERT INTO note_chunks (note_id, seq, model, text, vec)
             VALUES ('n1', 0, 'e5', 'pressão alta', x'0000803f');
         INSERT INTO attachments (id, note_id, name, mime, size, sha256, key, created_at)
             VALUES ('a1', 'n1', 'a.pdf', 'application/pdf', 1, 'h1', x'00', 1);
         INSERT INTO attachment_semantic (attachment_id, model) VALUES ('a1', 'e5');
         INSERT INTO attachment_chunks (id, attachment_id, seq, page, model, text, vec)
             VALUES (7, 'a1', 0, 2, 'e5', 'O lactato subiu', x'0000803f');"),
    );
    let mut s = Store::open(&path, &key).unwrap();
    assert_eq!(s.semantic_progress("e5").unwrap(), (1, 2));
    assert_eq!(
        s.semantic_pending("e5", 10).unwrap(),
        vec![("n2".to_string(), "g1".to_string())]
    );
    assert_eq!(
        s.chunk_text("n1", "e5", 0).unwrap().as_deref(),
        Some("pressão alta")
    );
    assert!(s.file_semantic_pending(PDF, "e5", 8).unwrap().is_empty());
    assert_eq!(s.file_semantic_progress(PDF, "gemma").unwrap(), (0, 1));
    assert_eq!(
        s.pdf_chunk("a1", "e5", 0).unwrap(),
        Some((2, "O lactato subiu".into()))
    );
    assert_eq!(
        s.pdf_word_hits("lactato", 10, Guarded::Searched)
            .unwrap()
            .len(),
        1
    );
    // The triggers came back: a second model's passages are found by
    // their words too, and erasing the file leaves no words behind.
    let more = vec![(2, "O lactato subiu".to_string(), vec![0u8; 4])];
    assert!(s.save_pdf_chunks("a1", "gemma", &more).unwrap());
    assert_eq!(s.pdf_chunk_vectors("e5").unwrap().len(), 1);
    assert_eq!(s.pdf_word_rows().unwrap(), 2);
    s.delete_attachment("a1").unwrap();
    assert_eq!(s.pdf_word_rows().unwrap(), 0);
}

#[test]
fn passages_are_not_readable_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.db");
    let key = Key32::random().unwrap();
    {
        let mut s = Store::open(&path, &key).unwrap();
        s.put_note(&note("a", None, 1)).unwrap();
        s.index_text("a", "t", "x").unwrap();
        s.set_text_hash("a", "h").unwrap();
        let vec = 0.123_456_7f32.to_le_bytes().repeat(384);
        s.save_chunks(
            "a",
            "m",
            "h",
            &[("hipertensão arterial sistêmica".into(), vec)],
        )
        .unwrap();
    }
    let raw = std::fs::read(&path).unwrap();
    let needle = b"arterial sist";
    assert!(!raw.windows(needle.len()).any(|w| w == needle));
    let pattern = 0.123_456_7f32.to_le_bytes().repeat(4);
    assert!(!raw.windows(pattern.len()).any(|w| w == pattern.as_slice()));
}

#[test]
fn the_assistants_conversations_and_memories_stay_out_of_the_notes() {
    let s = mem();
    s.put_note(&note("doc", None, 1)).unwrap();
    let mut chat = note("chat", None, 3);
    chat.kind = NoteKind::Chat;
    s.put_note(&chat).unwrap();
    let mut fact = note("fact", None, 2);
    fact.kind = NoteKind::Memory;
    s.put_note(&fact).unwrap();
    let mut old_fact = note("old-fact", None, 1);
    old_fact.kind = NoteKind::Memory;
    s.put_note(&old_fact).unwrap();
    // Even if one reached the word index, a search would not show it.
    s.index_text("doc", "Café", "coado").unwrap();
    s.index_text("fact", "Café", "sem açúcar").unwrap();

    let ids = |rows: Vec<NoteRow>| rows.into_iter().map(|n| n.id).collect::<Vec<_>>();
    assert_eq!(ids(s.notes(None).unwrap()), ["doc"]);
    assert_eq!(ids(s.notes(Some("")).unwrap()), ["doc"]);
    assert_eq!(
        ids(s.notes_of_kind(NoteKind::Memory).unwrap()),
        ["fact", "old-fact"]
    );
    assert_eq!(ids(s.notes_of_kind(NoteKind::Chat).unwrap()), ["chat"]);
    let found: Vec<_> = s
        .search("café", 10)
        .unwrap()
        .into_iter()
        .map(|h| h.0)
        .collect();
    assert_eq!(found, ["doc"]);

    s.unindex("fact").unwrap();
    assert!(s.indexed_texts(&["fact".into()]).unwrap().is_empty());

    let mut trashed_chat = s.note("chat").unwrap();
    trashed_chat.trashed_at = Some(9);
    s.put_note(&trashed_chat).unwrap();
    assert!(s.trashed().unwrap().is_empty());
}

#[test]
fn note_kinds_round_trip_and_unknown_ones_read_as_text() {
    for k in NoteKind::ALL {
        assert_eq!(NoteKind::parse(k.as_str()), k);
    }
    assert_eq!(NoteKind::parse("something-newer"), NoteKind::Doc);
    assert!(NoteKind::Doc.is_note() && NoteKind::Canvas.is_note() && NoteKind::Table.is_note());
    assert!(
        NoteKind::Mindmap.is_note() && NoteKind::Dashboard.is_note() && NoteKind::Code.is_note()
    );
    assert!(NoteKind::Matrix.is_note() && NoteKind::Screening.is_note());
    assert!(NoteKind::Manuscript.is_note());
    assert!(!NoteKind::Chat.is_note() && !NoteKind::Memory.is_note());
}

#[test]
fn a_folder_keeps_its_icon_and_color() {
    let s = mem();
    let mut f = Folder {
        id: "cardio".into(),
        parent_id: None,
        name: "Cardio".into(),
        sort: 0,
        icon: Some("health:heart-organ".into()),
        color: Some("red".into()),
        sensitive: false,
    };
    s.put_folder(&f).unwrap();
    assert_eq!(s.folders().unwrap(), vec![f.clone()]);
    f.icon = None;
    f.color = Some("#1a2b3c".into());
    s.put_folder(&f).unwrap();
    assert_eq!(s.folders().unwrap(), vec![f]);
}

fn attachment(id: &str, note: &str, sha: &str, doi: Option<&str>, at: i64) -> AttachmentRow {
    AttachmentRow {
        id: id.into(),
        note_id: note.into(),
        name: format!("{id}.pdf"),
        mime: "application/pdf".into(),
        size: 3,
        sha256: sha.into(),
        doi: doi.map(Into::into),
        key: vec![1, 2, 3],
        created_at: at,
    }
}

#[test]
fn an_attachment_keeps_its_pieces_in_order_and_goes_with_its_note() {
    let mut s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    let a = attachment("a1", "n1", "h1", Some("10.1/x"), 5);
    s.put_attachment(&a, &[b"one".to_vec(), b"two".to_vec(), b"three".to_vec()])
        .unwrap();
    assert_eq!(s.attachment("a1").unwrap(), a);
    assert_eq!(s.attachments("n1").unwrap(), vec![a.clone()]);
    assert_eq!(
        s.attachment_pieces("a1").unwrap(),
        vec![b"one".to_vec(), b"two".to_vec(), b"three".to_vec()]
    );
    assert_eq!(s.attachment_by_sha256("h1").unwrap(), Some(a.clone()));
    assert_eq!(s.attachment_by_doi("10.1/x").unwrap(), Some(a));
    assert_eq!(s.attachment_by_sha256("h2").unwrap(), None);

    s.purge_note("n1").unwrap();
    assert!(s.attachment("a1").is_err());
    assert!(s.attachment_pieces("a1").unwrap().is_empty());
}

#[test]
fn the_same_file_is_never_kept_twice_and_a_refused_one_leaves_nothing() {
    let mut s = mem_with_file(&[b"x"]);
    assert!(
        s.put_attachment(&attachment("a2", "n1", "h1", None, 2), &[b"y".to_vec()])
            .is_err()
    );
    assert!(s.attachment("a2").is_err());
    assert!(s.attachment_pieces("a2").unwrap().is_empty());
}

#[test]
fn deleting_an_attachment_drops_its_pieces() {
    let s = mem_with_file(&[b"x"]);
    s.delete_attachment("a1").unwrap();
    assert!(s.attachments("n1").unwrap().is_empty());
    assert!(s.attachment_pieces("a1").unwrap().is_empty());
}

#[test]
fn pieces_go_up_once_and_a_received_file_waits_in_the_inbox_until_kept() {
    let mut s = mem_with_file(&[b"x", b"y"]);
    assert_eq!(s.attachments_to_push().unwrap(), vec!["a1".to_string()]);
    assert_eq!(
        s.unpushed_pieces(10).unwrap(),
        vec![("a1".to_string(), 0, 2), ("a1".to_string(), 1, 2)]
    );
    assert_eq!(s.attachment_piece("a1", 1).unwrap(), b"y".to_vec());
    assert!(s.attachment_piece("a1", 2).is_err());
    assert_eq!(s.unpushed_pieces(1).unwrap().len(), 1);
    s.mark_piece_pushed("a1", 0).unwrap();
    assert_eq!(
        s.unpushed_pieces(10).unwrap(),
        vec![("a1".to_string(), 1, 2)]
    );
    s.mark_piece_pushed("a1", 1).unwrap();
    assert!(s.unpushed_pieces(10).unwrap().is_empty());
    assert!(s.attachments_to_push().unwrap().is_empty());

    // Moving to another server: everything goes up again, and an upload
    // left unfinished on the old one is no longer marked.
    s.put_inbox_piece("b1", 0, 1, b"z").unwrap();
    s.mark_upload_interrupted("b1", 9).unwrap();
    assert_eq!(s.upload_interrupted("b1").unwrap(), Some(9));
    s.clear_sync_state().unwrap();
    assert_eq!(s.unpushed_pieces(10).unwrap().len(), 2);
    assert!(s.inbox_attachments().unwrap().is_empty());
    assert_eq!(s.upload_interrupted("b1").unwrap(), None);
    s.mark_upload_interrupted("b1", 3).unwrap();
    assert_eq!(s.interrupted_uploads().unwrap(), vec!["b1".to_string()]);

    // A file from another device: pieces wait, once each, until it is kept.
    assert!(s.put_inbox_piece("b1", 1, 2, b"q").unwrap());
    assert!(!s.put_inbox_piece("b1", 1, 2, b"other").unwrap());
    assert_eq!(s.inbox_count("b1").unwrap(), 1);
    assert!(s.put_inbox_piece("b1", 0, 2, b"p").unwrap());
    assert_eq!(s.inbox_count("b1").unwrap(), 2);
    assert_eq!(
        s.inbox_pieces("b1").unwrap(),
        vec![(0, 2, b"p".to_vec()), (1, 2, b"q".to_vec())]
    );
    assert_eq!(s.inbox_attachments().unwrap(), vec!["b1".to_string()]);
    s.put_received_attachment(
        &attachment("b1", "n1", "h2", None, 2),
        &[b"p".to_vec(), b"q".to_vec()],
    )
    .unwrap();
    assert!(s.inbox_pieces("b1").unwrap().is_empty());
    assert_eq!(s.inbox_count("b1").unwrap(), 0);
    assert_eq!(s.upload_interrupted("b1").unwrap(), None, "here at last");
    // Its pieces are on the server already.
    assert!(!s.attachments_to_push().unwrap().contains(&"b1".to_string()));
    assert_eq!(s.all_attachments().unwrap().len(), 2);

    s.put_inbox_piece("c1", 0, 1, b"r").unwrap();
    s.mark_upload_interrupted("c1", 2).unwrap();
    s.drop_inbox("c1").unwrap();
    assert!(s.inbox_attachments().unwrap().is_empty());
    assert_eq!(s.upload_interrupted("c1").unwrap(), None);
}

#[test]
fn a_pdf_is_pending_until_indexed_and_its_words_are_found_with_their_page() {
    let mut s = mem_with_file(&[b"x"]);
    assert_eq!(
        s.file_semantic_pending(PDF, "m", 8).unwrap(),
        vec!["a1".to_string()]
    );
    assert_eq!(s.file_semantic_progress(PDF, "m").unwrap(), (0, 1));

    let chunks = vec![
        (1, "Introdução ao estudo".to_string(), vec![0u8; 4]),
        (
            3,
            "O lactato sérico subiu na sepse".to_string(),
            vec![1u8; 4],
        ),
    ];
    assert!(s.save_pdf_chunks("a1", "m", &chunks).unwrap());
    assert!(s.file_semantic_pending(PDF, "m", 8).unwrap().is_empty());
    assert_eq!(s.file_semantic_progress(PDF, "m").unwrap(), (1, 1));
    // Another model starts over.
    assert_eq!(
        s.file_semantic_pending(PDF, "outro", 8).unwrap(),
        vec!["a1".to_string()]
    );

    let hits = s.pdf_word_hits("lactato", 10, Guarded::Searched).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].0.as_str(), hits[0].1.as_str(), hits[0].2),
        ("a1", "n1", 3)
    );
    assert!(hits[0].3.contains("[lactato]"));
    // Accents do not matter, and a word is matched as a prefix.
    assert_eq!(
        s.pdf_word_hits("serico lact", 10, Guarded::Searched)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        s.pdf_chunk("a1", "m", 1).unwrap(),
        Some((3, "O lactato sérico subiu na sepse".into()))
    );
    assert_eq!(s.pdf_chunk_vectors("m").unwrap().len(), 2);

    // Saving again replaces the passages and their words.
    let again = vec![(2, "Só a dengue".to_string(), vec![2u8; 4])];
    assert!(s.save_pdf_chunks("a1", "m", &again).unwrap());
    assert!(
        s.pdf_word_hits("lactato", 10, Guarded::Searched)
            .unwrap()
            .is_empty()
    );
    assert_eq!(s.pdf_word_rows().unwrap(), 1);
    // A file erased meanwhile is not saved.
    assert!(!s.save_pdf_chunks("gone", "m", &again).unwrap());
}

#[test]
fn the_limit_on_pdf_words_counts_notes_not_passages() {
    let mut s = mem();
    for (n, a) in [("n1", "a1"), ("n2", "a2"), ("n3", "a3")] {
        s.put_note(&note(n, None, 1)).unwrap();
        s.put_attachment(
            &attachment(a, n, &format!("h{a}"), None, 1),
            &[b"x".to_vec()],
        )
        .unwrap();
    }
    // Two PDFs say "sepse" in every passage; the third says it once.
    let many: Vec<_> = (1..=20)
        .map(|p| (p, "sepse sepse sepse grave".to_string(), vec![0u8; 4]))
        .collect();
    assert!(s.save_pdf_chunks("a1", "m", &many).unwrap());
    assert!(s.save_pdf_chunks("a2", "m", &many).unwrap());
    let once = vec![(
        7,
        "um caso de sepse [3, 4] na enfermaria".to_string(),
        vec![0u8; 4],
    )];
    assert!(s.save_pdf_chunks("a3", "m", &once).unwrap());

    let hits = s.pdf_word_hits("sepse", 3, Guarded::Searched).unwrap();
    let mut notes: Vec<&str> = hits.iter().map(|h| h.1.as_str()).collect();
    notes.sort();
    assert_eq!(notes, ["n1", "n2", "n3"]);
    let third = hits.iter().find(|h| h.1 == "n3").unwrap();
    assert_eq!(third.2, 7);
    // The citation's brackets are not a match.
    assert!(
        third.3.contains("[sepse]") && third.3.contains("(3, 4)"),
        "{}",
        third.3
    );
    assert_eq!(third.3.matches('[').count(), 1, "{}", third.3);
    assert_eq!(
        s.pdf_word_hits("sepse", 1, Guarded::Searched)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_pdf_in_the_trash_is_neither_pending_nor_found() {
    let mut s = mem();
    let mut gone = note("n1", None, 1);
    gone.trashed_at = Some(5);
    s.put_note(&gone).unwrap();
    s.put_attachment(&attachment("a1", "n1", "h1", None, 1), &[b"x".to_vec()])
        .unwrap();
    assert!(s.file_semantic_pending(PDF, "m", 8).unwrap().is_empty());
    assert_eq!(s.file_semantic_progress(PDF, "m").unwrap(), (0, 0));
    s.save_pdf_chunks("a1", "m", &[(1, "lactato".into(), vec![0u8; 4])])
        .unwrap();
    assert!(
        s.pdf_word_hits("lactato", 10, Guarded::Searched)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        s.files_of(PDF).unwrap(),
        vec![("a1".into(), "n1".into(), true)]
    );
}

/// Phase 20, deliverable 3c: an image is pending for a model until its
/// vector is saved (or it is marked done with none), is kept apart from
/// the PDFs, and its vector goes with it.
#[test]
fn an_image_is_pending_until_its_vector_is_saved_and_goes_with_its_note() {
    let mut s = mem_with_file(&[b"x"]);
    let mut img = attachment("i1", "n1", "hi1", None, 2);
    img.mime = PNG.into();
    s.put_attachment(&img, &[b"y".to_vec()]).unwrap();
    let mut unreadable = attachment("i2", "n1", "hi2", None, 3);
    unreadable.mime = PNG.into();
    s.put_attachment(&unreadable, &[b"z".to_vec()]).unwrap();

    assert_eq!(
        s.file_semantic_pending(PNG, "m+img", 8).unwrap(),
        vec!["i2".to_string(), "i1".to_string()],
        "newest first, and only the images"
    );
    assert_eq!(s.file_semantic_progress(PNG, "m+img").unwrap(), (0, 2));
    assert_eq!(s.file_semantic_progress(PDF, "m+img").unwrap(), (0, 1));

    assert!(
        s.save_image_vector("i1", "m+img", Some(&[1, 2, 3, 4]))
            .unwrap()
    );
    assert!(s.save_image_vector("i2", "m+img", None).unwrap());
    assert!(s.file_semantic_pending(PNG, "m+img", 8).unwrap().is_empty());
    assert_eq!(s.file_semantic_progress(PNG, "m+img").unwrap(), (2, 2));
    assert_eq!(
        s.image_vectors("m+img").unwrap(),
        vec![("i1".to_string(), vec![1, 2, 3, 4])],
        "a picture that would not read is done with no vector"
    );
    // Saving again replaces the vector; another model starts over.
    assert!(s.save_image_vector("i1", "m+img", Some(&[9])).unwrap());
    assert_eq!(s.image_vectors("m+img").unwrap()[0].1, vec![9]);
    assert!(s.image_vectors("outro").unwrap().is_empty());
    assert_eq!(s.file_semantic_pending(PNG, "outro", 8).unwrap().len(), 2);
    assert_eq!(s.files_of(PNG).unwrap().len(), 2);
    // An image erased meanwhile is not saved.
    assert!(!s.save_image_vector("gone", "m+img", Some(&[1])).unwrap());

    s.purge_note("n1").unwrap();
    assert!(s.image_vectors("m+img").unwrap().is_empty());
    assert!(s.files_of(PNG).unwrap().is_empty());
}

#[test]
fn a_pdf_s_figures_are_pending_apart_from_its_text_and_go_with_its_note() {
    // One PDF, read for its text by one model and for its figures by the
    // image model: each reading keeps its own mark.
    let mut s = mem_with_file(&[b"x"]);
    assert_eq!(s.file_semantic_progress(PDF, "m+img").unwrap(), (0, 1));
    assert!(
        s.save_figure_vectors("a1", "m+img", &[(2, vec![1, 2]), (5, vec![3, 4])])
            .unwrap()
    );
    assert_eq!(s.file_semantic_progress(PDF, "m+img").unwrap(), (1, 1));
    assert_eq!(s.file_semantic_progress(PDF, "m").unwrap(), (0, 1));
    let mut vectors = s.figure_vectors("m+img").unwrap();
    vectors.sort();
    assert_eq!(
        vectors,
        vec![
            ("a1".to_string(), 2, vec![1, 2]),
            ("a1".to_string(), 5, vec![3, 4])
        ]
    );
    // Saving again replaces every page; a PDF with no figure keeps none
    // and is still done; another model starts over.
    assert!(
        s.save_figure_vectors("a1", "m+img", &[(3, vec![9])])
            .unwrap()
    );
    assert_eq!(
        s.figure_vectors("m+img").unwrap(),
        vec![("a1".to_string(), 3, vec![9])]
    );
    assert!(s.save_figure_vectors("a1", "m+img", &[]).unwrap());
    assert!(s.figure_vectors("m+img").unwrap().is_empty());
    assert_eq!(s.file_semantic_progress(PDF, "m+img").unwrap(), (1, 1));
    assert!(s.figure_vectors("outro").unwrap().is_empty());
    // A PDF erased meanwhile is not saved.
    assert!(
        !s.save_figure_vectors("gone", "m+img", &[(1, vec![1])])
            .unwrap()
    );

    assert!(
        s.save_figure_vectors("a1", "m+img", &[(1, vec![1])])
            .unwrap()
    );
    s.purge_note("n1").unwrap();
    assert!(s.figure_vectors("m+img").unwrap().is_empty());
}

#[test]
fn erasing_a_pdf_or_its_note_leaves_none_of_its_words_behind() {
    let mut s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    s.put_note(&note("n2", None, 1)).unwrap();
    s.put_attachment(&attachment("a1", "n1", "h1", None, 1), &[b"x".to_vec()])
        .unwrap();
    s.put_attachment(&attachment("a2", "n2", "h2", None, 1), &[b"y".to_vec()])
        .unwrap();
    s.save_pdf_chunks("a1", "m", &[(1, "lactato".into(), vec![0u8; 4])])
        .unwrap();
    s.save_pdf_chunks(
        "a2",
        "m",
        &[
            (1, "dengue".into(), vec![0u8; 4]),
            (2, "zika".into(), vec![0u8; 4]),
        ],
    )
    .unwrap();
    assert_eq!(s.pdf_word_rows().unwrap(), 3);

    s.delete_attachment("a1").unwrap();
    assert_eq!(s.pdf_word_rows().unwrap(), 2);
    s.purge_note("n2").unwrap();
    assert_eq!(s.pdf_word_rows().unwrap(), 0);
    assert!(s.pdf_chunk_vectors("m").unwrap().is_empty());
}

#[test]
fn a_raised_counter_never_goes_back() {
    let s = mem();
    let read = |s: &Store| s.meta_u32("c").unwrap();
    assert_eq!(read(&s), None);
    s.raise_meta_u32("c", 3).unwrap();
    assert_eq!(read(&s), Some(3));
    s.raise_meta_u32("c", 2).unwrap();
    assert_eq!(read(&s), Some(3));
    // Byte order, not text order: 256 is bigger than 255.
    s.raise_meta_u32("c", 255).unwrap();
    s.raise_meta_u32("c", 256).unwrap();
    assert_eq!(read(&s), Some(256));
    s.raise_meta_u32("c", u32::MAX).unwrap();
    s.raise_meta_u32("c", 1).unwrap();
    assert_eq!(read(&s), Some(u32::MAX));
    // Something that is not a four-byte counter is replaced.
    s.set_meta("c", b"junk!").unwrap();
    assert_eq!(read(&s), None, "not a counter");
    s.raise_meta_u32("c", 1).unwrap();
    assert_eq!(read(&s), Some(1));
}

#[test]
fn a_lowered_boundary_keeps_the_earliest_version() {
    let s = mem();
    let read = |s: &Store| s.meta_u32("b").unwrap();
    // Zero means unset: never written.
    s.lower_meta_u32("b", 0).unwrap();
    assert_eq!(read(&s), None);
    s.lower_meta_u32("b", 5).unwrap();
    assert_eq!(read(&s), Some(5));
    s.lower_meta_u32("b", 9).unwrap();
    assert_eq!(read(&s), Some(5), "never raised");
    s.lower_meta_u32("b", 4).unwrap();
    assert_eq!(read(&s), Some(4));
    s.lower_meta_u32("b", 0).unwrap();
    assert_eq!(read(&s), Some(4), "zero is not a version");
    // Byte order, not text order: 255 is below 256.
    s.lower_meta_u32("c", 256).unwrap();
    s.lower_meta_u32("c", 255).unwrap();
    assert_eq!(s.meta_u32("c").unwrap(), Some(255));
    // A stored zero, or something that is not four bytes, is replaced.
    s.set_meta("b", &0u32.to_be_bytes()).unwrap();
    s.lower_meta_u32("b", 7).unwrap();
    assert_eq!(read(&s), Some(7));
    s.set_meta("b", b"junk!").unwrap();
    s.lower_meta_u32("b", 8).unwrap();
    assert_eq!(read(&s), Some(8));
}

#[test]
fn a_member_keeps_the_key_version_they_got_first() {
    let s = mem();
    s.put_note(&note("n", None, 1)).unwrap();
    s.add_member_since("n", &[5; 16], "qn1:a", "editor", 3)
        .unwrap();
    // A role change keeps it; sharing again under a newer key too (they
    // hold the older one); under an older key lowers it.
    s.add_member_with_role("n", &[5; 16], "qn1:a", "reader")
        .unwrap();
    s.add_member_since("n", &[5; 16], "qn1:a", "editor", 4)
        .unwrap();
    assert_eq!(
        s.members_since("n").unwrap(),
        vec![([5u8; 16], "qn1:a".to_string(), 3)]
    );
    s.add_member_since("n", &[5; 16], "qn1:a", "editor", 2)
        .unwrap();
    assert_eq!(s.members_since("n").unwrap()[0].2, 2);
    assert_eq!(s.members_with_roles("n").unwrap()[0].2, "editor");
    // Taken off and shared again: counts from the new key.
    s.remove_member("n", &[5; 16]).unwrap();
    s.add_member_since("n", &[5; 16], "qn1:a", "editor", 6)
        .unwrap();
    assert_eq!(s.members_since("n").unwrap()[0].2, 6);
}

#[test]
fn members_from_before_count_from_zero_and_read_epochs_carry_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v9.db");
    let key = Key32::random().unwrap();
    // A version 9 vault: no `since`, epochs read kept as `epoch_seen`. Its
    // schema is migrations 1 to 9 as recorded before migration 13
    // (`fixtures/cofre-v12.sql`, cut before its migration 10), not today's
    // schema taken back down, and its rows are written in its own columns.
    let v12 = include_str!("fixtures/cofre-v12.sql");
    let v9 = &v12[..v12.find("\n-- 10\n").expect("migration 10 is marked")];
    run_raw(
        &path,
        &key,
        &(v9.to_owned()
            + &format!(
                "
             INSERT INTO notes (id, created_at, updated_at, key_version) VALUES ('n', 1, 1, 4);
             INSERT INTO note_members (note_id, account, code, role)
                 VALUES ('n', x'{}', 'qn1:a', 'editor');
             -- Epoch 4, kept as four big-endian bytes.
             INSERT INTO meta (key, value) VALUES ('epoch_seen:n', x'00000004');
             PRAGMA user_version = 9;",
                "05".repeat(16)
            )),
    );
    let s = Store::open(&path, &key).unwrap();
    assert_eq!(
        s.members_since("n").unwrap(),
        vec![([5u8; 16], "qn1:a".to_string(), 0)]
    );
    assert_eq!(
        s.meta("epoch_read:n").unwrap().as_deref(),
        Some(4u32.to_be_bytes().as_slice())
    );
    // Moving to another server forgets both.
    s.clear_sync_state().unwrap();
    assert!(s.meta("epoch_read:n").unwrap().is_none());
    assert!(s.meta("epoch_seen:n").unwrap().is_none());
}

#[test]
fn a_vault_opens_with_memory_wiping_and_a_small_cache() {
    // Finding 14: every allocation SQLCipher frees is wiped, and fewer
    // decrypted pages sit in the cache.
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(&d.path().join("db"), &Key32::from_bytes([3; 32])).unwrap();
    // The value agreed in the review, written here and not read from the
    // constant a change could edit.
    assert!(s.memory_security().unwrap());
    assert_eq!(s.cache_kib().unwrap(), 512);
    assert_eq!(CACHE_KIB, 512);
    let s = mem();
    assert!(s.memory_security().unwrap());
    assert_eq!(s.cache_kib().unwrap(), 512);
}

/// Pieces of a listed copy wait until the server has each one, are put
/// again whole, and a move to another server forgets them (they are sealed
/// again for it).
#[test]
fn copies_of_listed_files_wait_until_sent() {
    let s = mem();
    assert!(s.copies_to_push().unwrap().is_empty());
    s.put_copy_pieces("b", &[b"p0".to_vec(), b"p1".to_vec(), b"p2".to_vec()])
        .unwrap();
    s.put_copy_pieces("a", &[b"q0".to_vec()]).unwrap();
    assert_eq!(s.copies_to_push().unwrap(), vec!["a", "b"]);
    assert!(s.has_copies("b").unwrap() && !s.has_copies("c").unwrap());
    assert_eq!(
        s.copy_pieces(3).unwrap(),
        vec![("a".into(), 0, 1), ("b".into(), 0, 3), ("b".into(), 1, 3)]
    );
    assert_eq!(s.copy_piece("b", 2).unwrap(), b"p2");
    s.drop_copy_piece("b", 0).unwrap();
    // The count stays the file's, not what is left of it.
    assert_eq!(s.copy_pieces(10).unwrap()[1], ("b".into(), 1, 3));
    assert!(matches!(s.copy_piece("b", 0), Err(StoreError::NotFound(_))));
    // Put again, it replaces what was there.
    s.put_copy_pieces("b", &[b"r0".to_vec()]).unwrap();
    assert_eq!(s.copy_pieces(10).unwrap()[1], ("b".into(), 0, 1));
    s.drop_copies("a").unwrap();
    assert_eq!(s.copies_to_push().unwrap(), vec!["b"]);
    s.clear_sync_state().unwrap();
    assert!(s.copies_to_push().unwrap().is_empty());
}

/// Protocol 13: a file added here, received or queued as a copy owes the
/// server a settle once all its pieces are there; an emptying the server
/// reports sends them all again and is named by the settle; the settle
/// goes once taken, or with the file; a move to another server owes one
/// for every file kept here again.
#[test]
fn settles_wait_for_every_piece_and_follow_emptyings() {
    let mut s = mem_with_file(&[b"x", b"y"]);
    s.put_received_attachment(&attachment("a2", "n1", "h2", None, 2), &[b"z".to_vec()])
        .unwrap();
    s.put_copy_pieces("c1", &[b"q".to_vec()]).unwrap();
    // The received file's pieces are on the server already; the others
    // wait for theirs.
    assert_eq!(s.settles_ready(10).unwrap(), vec![("a2".into(), 0)]);
    s.mark_piece_pushed("a1", 0).unwrap();
    assert_eq!(s.settles_ready(10).unwrap().len(), 1);
    s.mark_piece_pushed("a1", 1).unwrap();
    s.drop_copy_piece("c1", 0).unwrap();
    assert_eq!(
        s.settles_ready(10).unwrap(),
        vec![("a1".into(), 0), ("a2".into(), 0), ("c1".into(), 0)]
    );
    assert_eq!(s.settles_ready(1).unwrap().len(), 1);
    // Emptied at 7: every piece goes again, and the settle names 7.
    s.reaped("a1", 7).unwrap();
    assert_eq!(s.unsettled_reaped_seen("a1").unwrap(), Some(7));
    assert_eq!(s.unpushed_pieces(10).unwrap().len(), 2);
    assert!(
        !s.settles_ready(10)
            .unwrap()
            .iter()
            .any(|(id, _)| id == "a1")
    );
    // An older emptying said late never lowers it.
    s.reaped("a1", 3).unwrap();
    assert_eq!(s.unsettled_reaped_seen("a1").unwrap(), Some(7));
    s.mark_piece_pushed("a1", 0).unwrap();
    s.mark_piece_pushed("a1", 1).unwrap();
    // A settle that named an older emptying takes nothing off.
    s.settled("a1", 0).unwrap();
    assert_eq!(s.unsettled_reaped_seen("a1").unwrap(), Some(7));
    s.settled("a1", 7).unwrap();
    assert_eq!(s.unsettled_reaped_seen("a1").unwrap(), None);
    // The settle goes with its file, and with a dropped copy.
    s.delete_attachment("a2").unwrap();
    s.drop_copies("c1").unwrap();
    assert!(s.settles_ready(10).unwrap().is_empty());
    // A move to another server: every file kept here owes one again.
    s.clear_sync_state().unwrap();
    assert_eq!(s.unsettled_reaped_seen("a1").unwrap(), Some(0));
    assert!(s.settles_ready(10).unwrap().is_empty());
}

/// A vault from before protocol 13 owes a settle only for what it still
/// has to send: files with pieces not on the server, and queued copies.
/// Files sent before are settled already (the server keeps documents from
/// before protocol 13 as they are).
#[test]
fn a_vault_from_before_settles_only_what_it_still_sends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v12.db");
    let key = Key32::random().unwrap();
    // The vault as version 12 left it: its schema as recorded from before
    // migration 13 (`fixtures/cofre-v12.sql`, not today's migrations), and
    // rows written in its own columns (not with today's writers): a file
    // all sent, one half sent, and a copy queued.
    run_raw(
        &path,
        &key,
        &(include_str!("fixtures/cofre-v12.sql").to_owned()
            + "PRAGMA user_version = 12;
         INSERT INTO notes (id, created_at, updated_at) VALUES ('n1', 1, 1);
         INSERT INTO attachments (id, note_id, name, mime, size, sha256, key, created_at)
             VALUES ('sent', 'n1', 'a.pdf', 'application/pdf', 1, 'h1', x'00', 1),
                    ('half', 'n1', 'b.pdf', 'application/pdf', 2, 'h2', x'00', 2);
         INSERT INTO attachment_pieces (attachment_id, seq, data, pushed)
             VALUES ('sent', 0, x'78', 1), ('half', 0, x'78', 1), ('half', 1, x'79', 0);
         INSERT INTO attachment_copies (attachment_id, seq, total, data)
             VALUES ('copy', 0, 1, x'71');"),
    );
    let s = Store::open(&path, &key).unwrap();
    assert_eq!(s.unsettled_reaped_seen("sent").unwrap(), None);
    assert_eq!(s.unsettled_reaped_seen("half").unwrap(), Some(0));
    assert_eq!(s.unsettled_reaped_seen("copy").unwrap(), Some(0));
    // The trigger came with the table: a file erased takes its settle.
    s.delete_attachment("half").unwrap();
    assert_eq!(s.unsettled_reaped_seen("half").unwrap(), None);
}

/// Finding 5: erasing a note also drops what waited to go to the server for
/// it (its queued key changes) and the notes kept about it in `meta` under
/// `<what>:<note id>`, and leaves every other note's rows alone, including a
/// note whose id ends with the erased one's.
#[test]
fn purging_a_note_drops_its_queue_and_its_meta_only() {
    let s = mem();
    for id in ["n1", "xn1", "n2"] {
        s.put_note(&note(id, None, 1)).unwrap();
    }
    s.put_outbox(&[1; 16], "n1", 0, b"epoch of n1", 1).unwrap();
    s.put_outbox(&[2; 16], "n2", 0, b"epoch of n2", 2).unwrap();
    s.put_outbox(&[3; 16], "xn1", 0, b"epoch of xn1", 3)
        .unwrap();
    let gone = [
        "seen_epoch:n1",
        "pass:n1",
        "signed-from/n1",
        "edits-pq-from/n1",
        "editor-pass/n1",
    ];
    let kept = [
        "seen_epoch:xn1",
        "pass:n2",
        "signed-from/xn1",
        "edits-pq-from/xn1",
        "editor-pass/n2",
        // A change of keys under way clears its own.
        "carry_note/n1",
        "n1",
    ];
    for key in gone.iter().chain(&kept) {
        s.set_meta(key, b"kept").unwrap();
    }

    s.purge_note("n1").unwrap();

    let left: Vec<String> = s.outbox().unwrap().into_iter().map(|r| r.1).collect();
    assert_eq!(left, ["n2", "xn1"]);
    for key in gone {
        assert!(s.meta(key).unwrap().is_none(), "{key} was kept");
    }
    for key in kept {
        assert!(s.meta(key).unwrap().is_some(), "{key} was dropped");
    }
}

/// A purge that fails half way changes nothing: the note, its queue and
/// its notes all stay, here and inside a caller's transaction.
#[test]
fn a_purge_that_fails_half_way_keeps_everything() {
    let mut s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    s.put_outbox(&[1; 16], "n1", 0, b"epoch of n1", 1).unwrap();
    s.set_meta("pass:n1", b"kept").unwrap();
    // The last delete fails, after the note and its queue went.
    s.run_sql_for_tests(
        "CREATE TEMP TRIGGER no_meta_delete BEFORE DELETE ON meta
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .unwrap();
    assert!(s.purge_note("n1").is_err());
    let around = s.transaction(|st| {
        st.set_meta("other", b"x")?;
        assert!(st.purge_note("n1").is_err());
        Ok(())
    });
    assert!(around.is_ok(), "the caller's transaction goes on");
    assert!(s.note("n1").is_ok(), "the note went");
    assert_eq!(s.outbox().unwrap().len(), 1, "its queue went");
    assert!(s.meta("pass:n1").unwrap().is_some());
    assert!(s.meta("other").unwrap().is_some());
}

/// A contact's key card is pinned the first time and never replaced, so a
/// server that later hands a different card cannot swap it.
#[test]
fn a_contacts_key_card_is_pinned_once() {
    let s = mem();
    let bia = [7u8; 16];
    assert!(
        !s.pin_contact_card(&bia, b"card").unwrap(),
        "no contact yet"
    );
    s.remember_contact(&bia, "code", 1).unwrap();
    assert_eq!(s.contact_card(&bia).unwrap(), None);
    assert!(s.pin_contact_card(&bia, b"card").unwrap());
    assert!(!s.pin_contact_card(&bia, b"other").unwrap());
    assert_eq!(s.contact_card(&bia).unwrap(), Some(b"card".to_vec()));
    assert_eq!(s.contact_card(&[8; 16]).unwrap(), None);
    // An upgrade takes the pinned card's place only while it is still the
    // one the caller read.
    assert!(!s.upgrade_contact_card(&bia, b"other", b"card2").unwrap());
    assert!(s.upgrade_contact_card(&bia, b"card", b"card2").unwrap());
    assert_eq!(s.contact_card(&bia).unwrap(), Some(b"card2".to_vec()));
    assert!(!s.upgrade_contact_card(&bia, b"card", b"card3").unwrap());
    assert!(!s.upgrade_contact_card(&[8; 16], b"card", b"card3").unwrap());
}

/// A key card that arrives looks up, in one query, only our own notes the
/// account is on, with its role there: a note someone else owns, or one
/// they are not on, is left out.
#[test]
fn our_notes_with_member_lists_only_our_notes_they_are_on() {
    let s = mem();
    for id in ["a", "b", "c"] {
        s.put_note(&note(id, None, 1)).unwrap();
    }
    s.add_member_since("a", &[5; 16], "qn1:x", "editor", 1)
        .unwrap();
    s.add_member_since("b", &[5; 16], "qn1:x", "reader", 1)
        .unwrap();
    s.add_member_since("c", &[6; 16], "qn1:y", "editor", 1)
        .unwrap();
    s.set_note_owner("b", &[7; 16]).unwrap();
    assert_eq!(
        s.our_notes_with_member(&[5; 16]).unwrap(),
        vec![("a".to_owned(), "editor".to_owned())]
    );
    assert!(s.our_notes_with_member(&[8; 16]).unwrap().is_empty());
}

/// Migration 15: a vault whose word index was looked up by note id gets
/// the map from note to index row, keeping one row per note (its newest),
/// and from then on a note's text is replaced, read and dropped by that row.
#[test]
fn the_word_index_finds_a_note_by_its_row_after_the_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v12.db");
    let key = Key32::random().unwrap();
    run_raw(
        &path,
        &key,
        &(include_str!("fixtures/cofre-v12.sql").to_owned()
            + "PRAGMA user_version = 12;
         INSERT INTO notes (id, created_at, updated_at) VALUES ('n1', 1, 1), ('n2', 2, 2);
         INSERT INTO notes_fts (note_id, title, body) VALUES
             ('n1', 'velho', 'texto antigo'),
             ('n1', 'novo', 'texto atual'),
             ('n2', 'outra', 'segunda nota');"),
    );
    let s = Store::open(&path, &key).unwrap();
    let mut texts = s.indexed_texts(&["n1".into(), "n2".into()]).unwrap();
    texts.sort();
    assert_eq!(
        texts,
        vec![
            ("n1".into(), "novo".into(), "texto atual".into()),
            ("n2".into(), "outra".into(), "segunda nota".into()),
        ]
    );
    assert!(s.search("antigo", 5).unwrap().is_empty());
    // Written again, a note keeps one row; erased, it leaves none.
    s.index_text("n1", "novo", "texto refeito").unwrap();
    assert!(s.search("atual", 5).unwrap().is_empty());
    assert_eq!(s.search("refeito", 5).unwrap().len(), 1);
    s.purge_note("n2").unwrap();
    assert!(s.search("segunda", 5).unwrap().is_empty());
    assert!(s.indexed_texts(&["n2".into()]).unwrap().is_empty());
    s.unindex("n1").unwrap();
    assert!(s.search("refeito", 5).unwrap().is_empty());
}

/// The candidates for a note's unlinked mentions: text notes outside the
/// trash whose text holds the title's words in a row, case and accents
/// aside, never one that only shares the title.
#[test]
fn notes_naming_a_phrase_are_found_by_their_text() {
    let s = mem();
    let put = |id: &str, kind: NoteKind, title: &str, body: &str, trashed: Option<i64>| {
        s.put_note(&NoteRow {
            id: id.into(),
            folder_id: None,
            kind,
            title: title.into(),
            excerpt: String::new(),
            pinned: false,
            created_at: 1,
            updated_at: 1,
            trashed_at: trashed,
            key_version: 1,
            sensitive: false,
            guarded: false,
        })
        .unwrap();
        s.index_text(id, title, body).unwrap();
    };
    put("a", NoteKind::Doc, "A", "o Ciclo de KREBS produz", None);
    put("b", NoteKind::Doc, "B", "ciclo e krebs separados", None);
    put("c", NoteKind::Doc, "Ciclo de Krebs", "nada aqui", None);
    put("d", NoteKind::Canvas, "D", "ciclo de krebs", None);
    put("e", NoteKind::Doc, "E", "ciclo de krebs", Some(5));
    put("f", NoteKind::Doc, "F", "o ciclo dé krebs", None);
    let mut found = s.text_notes_with_phrase("Ciclo de Krebs").unwrap();
    found.sort();
    assert_eq!(found, vec!["a".to_owned(), "f".to_owned()]);
    assert!(s.text_notes_with_phrase("\"--\"").unwrap().is_empty());
    assert!(s.text_notes_with_phrase("  ").unwrap().is_empty());
    // The phrase is cut into words by the index's own tokenizer, which
    // keeps a private-use character inside its word.
    put("g", NoteKind::Doc, "G", "o abc\u{E000}def aqui", None);
    assert_eq!(
        s.text_notes_with_phrase("abc\u{E000}def").unwrap(),
        vec!["g".to_owned()]
    );
}

/// All of `source`'s kept sound for meeting `id`, read piece by piece.
fn meeting_sound(s: &Store, id: &str, source: u8) -> Vec<u8> {
    let (mut out, mut from) = (Vec::new(), 0);
    while let Some((seq, piece)) = s.meeting_sound_next(id, source, from).unwrap() {
        out.extend_from_slice(&piece);
        from = seq + 1;
    }
    out
}

/// A meeting row as the app writes it when a recording starts.
/// The speakers' names of meeting `id` as (source, name).
fn speakers(s: &Store, id: &str) -> Vec<(u8, u8, String)> {
    s.meeting_speakers(id)
        .unwrap()
        .iter()
        .map(|r| (r.source, r.speaker, r.name.clone()))
        .collect()
}

fn meeting(id: &str, started_at: i64, keep: bool) -> MeetingRow {
    MeetingRow {
        id: id.into(),
        started_at,
        ended_at: None,
        rate: 16_000,
        sources: 0b11,
        consent: r#"{"explained":true,"system":true}"#.into(),
        keep,
        delete_after: None,
        kept: [0, 0],
        lines: 0,
        transcript_missing: false,
        text_delete_after: None,
        text_kept: true,
    }
}

#[test]
fn a_kept_meeting_keeps_its_sound_in_order_per_source() {
    let mut s = mem();
    s.meeting_begin(&meeting("m1", 1_000, true)).unwrap();
    // Pieces may arrive out of order; they are read back by their number.
    assert!(s.meeting_sound_put("m1", 0, 2, &[3, 0, 4, 0]).unwrap());
    assert!(s.meeting_sound_put("m1", 0, 0, &[1, 0, 2, 0]).unwrap());
    assert!(s.meeting_sound_put("m1", 1, 0, &[9, 0]).unwrap());
    assert_eq!(meeting_sound(&s, "m1", 0), vec![1, 0, 2, 0, 3, 0, 4, 0]);
    assert_eq!(meeting_sound(&s, "m1", 1), vec![9, 0]);
    // A missing number is skipped over, not a stop.
    assert_eq!(
        s.meeting_sound_next("m1", 0, 1).unwrap().map(|(n, _)| n),
        Some(2)
    );
    assert!(
        s.meeting_sound_next("m1", 0, 3).unwrap().is_none(),
        "after the last"
    );
    let m = s.meeting("m1").unwrap().expect("the meeting");
    assert_eq!(m.kept, [4, 1], "samples per source");
    assert_eq!(m.ended_at, None, "still recording");
    assert!(s.meeting_end("m1", 5_000, Some(99_000), None).unwrap());
    let m = s.meeting("m1").unwrap().expect("the meeting");
    assert_eq!((m.ended_at, m.delete_after), (Some(5_000), Some(99_000)));
    assert_eq!(
        m.consent, r#"{"explained":true,"system":true}"#,
        "consent kept as written"
    );
}

#[test]
fn a_discarded_meeting_keeps_no_sound_and_no_deadline() {
    let mut s = mem();
    s.meeting_begin(&meeting("m1", 1_000, false)).unwrap();
    assert!(
        !s.meeting_sound_put("m1", 0, 0, &[1, 0]).unwrap(),
        "nothing kept"
    );
    assert!(meeting_sound(&s, "m1", 0).is_empty());
    assert!(s.meeting_end("m1", 2_000, Some(9_000), None).unwrap());
    let m = s
        .meeting("m1")
        .unwrap()
        .expect("the record of the meeting stays");
    assert_eq!(
        (m.ended_at, m.delete_after, m.kept),
        (Some(2_000), None, [0, 0])
    );
}

#[test]
fn deleting_a_meeting_erases_its_sound_and_refuses_late_pieces() {
    let mut s = mem();
    s.meeting_begin(&meeting("m1", 1_000, true)).unwrap();
    s.meeting_begin(&meeting("m2", 2_000, true)).unwrap();
    assert!(s.meeting_sound_put("m1", 0, 0, &[1, 0]).unwrap());
    assert!(s.meeting_sound_put("m2", 0, 0, &[2, 0]).unwrap());
    assert!(s.meeting_delete("m1").unwrap());
    assert!(!s.meeting_delete("m1").unwrap(), "already gone");
    assert!(s.meeting("m1").unwrap().is_none());
    assert!(
        meeting_sound(&s, "m1", 0).is_empty(),
        "its sound went with it"
    );
    assert!(
        !s.meeting_sound_put("m1", 0, 1, &[3, 0]).unwrap(),
        "a late piece is dropped"
    );
    assert!(!s.meeting_end("m1", 3_000, None, None).unwrap());
    let ids: Vec<_> = s.meetings().unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(ids, ["m2"], "the other meeting is untouched");
}

/// `l`, as spoken by voice `speaker` of its source.
fn voice(speaker: u8, mut l: MeetingLineRow) -> MeetingLineRow {
    l.speaker = speaker;
    l
}

/// A line of transcript from `source` at `start_ms`.
fn line(source: u8, start_ms: u64, text: &str) -> MeetingLineRow {
    MeetingLineRow {
        source,
        speaker: 0,
        start_ms,
        end_ms: start_ms + 1_000,
        text: text.into(),
    }
}

#[test]
fn a_meetings_transcript_reads_in_the_order_it_was_said_and_goes_with_it() {
    let mut s = mem();
    s.meeting_begin(&meeting("m1", 1_000, false)).unwrap();
    s.meeting_begin(&meeting("m2", 2_000, false)).unwrap();
    // The system's channel can be written before the microphone's lines
    // that came earlier: each source has its own worker.
    assert!(
        s.meeting_lines_put(
            "m1",
            &[line(1, 3_000, "três"), voice(2, line(1, 1_000, "um"))]
        )
        .unwrap()
    );
    assert!(
        s.meeting_lines_put(
            "m1",
            &[line(0, 1_000, "eu primeiro"), line(0, 2_000, "dois")]
        )
        .unwrap()
    );
    assert!(s.meeting_lines_put("m2", &[line(0, 0, "outra")]).unwrap());
    let said: Vec<_> = s
        .meeting_lines("m1")
        .unwrap()
        .into_iter()
        .map(|l| (l.source, l.speaker, l.text.clone()))
        .collect();
    assert_eq!(
        said,
        [
            (0, 0, "eu primeiro".to_owned()),
            (1, 2, "um".to_owned()),
            (0, 0, "dois".to_owned()),
            (1, 0, "três".to_owned())
        ]
    );
    assert_eq!(s.meeting("m1").unwrap().unwrap().lines, 4);

    assert!(s.meeting_speaker_set("m1", 1, 0, Some("Ana")).unwrap());
    assert!(
        s.meeting_speaker_set("m1", 1, 0, Some("Ana Lúcia"))
            .unwrap()
    );
    assert!(s.meeting_speaker_set("m1", 0, 0, Some("Eu")).unwrap());
    assert!(s.meeting_speaker_set("m1", 1, 2, Some("Dr. Rui")).unwrap());
    assert_eq!(
        speakers(&s, "m1"),
        [
            (0, 0, "Eu".to_owned()),
            (1, 0, "Ana Lúcia".to_owned()),
            (1, 2, "Dr. Rui".to_owned())
        ]
    );
    assert!(
        s.meeting_speaker_set("m1", 0, 0, Some("")).unwrap(),
        "an empty name takes it away"
    );
    assert!(s.meeting_speaker_set("m1", 1, 2, None).unwrap());
    assert_eq!(speakers(&s, "m1"), [(1, 0, "Ana Lúcia".to_owned())]);

    assert!(s.meeting_delete("m1").unwrap());
    assert!(
        s.meeting_lines("m1").unwrap().is_empty(),
        "the lines went with it"
    );
    assert!(
        s.meeting_speakers("m1").unwrap().is_empty(),
        "and the names"
    );
    assert!(
        !s.meeting_lines_put("m1", &[line(0, 5_000, "tarde")])
            .unwrap(),
        "a line heard after the delete is dropped"
    );
    assert!(!s.meeting_speaker_set("m1", 0, 0, Some("Eu")).unwrap());
    assert!(s.meeting_lines("m1").unwrap().is_empty());
    assert_eq!(
        s.meeting_lines("m2").unwrap().len(),
        1,
        "the other meeting is untouched"
    );
}

#[test]
fn meetings_are_listed_newest_first() {
    let mut s = mem();
    s.meeting_begin(&meeting("old", 1_000, false)).unwrap();
    s.meeting_begin(&meeting("new", 3_000, false)).unwrap();
    s.meeting_begin(&meeting("mid", 2_000, false)).unwrap();
    let ids: Vec<_> = s.meetings().unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(ids, ["new", "mid", "old"]);
}

#[test]
fn tidying_erases_expired_sound_and_closes_meetings_left_open() {
    let mut s = mem();
    // Kept until 10 s: its time runs out at the tidy below.
    s.meeting_begin(&meeting("expired", 1_000, true)).unwrap();
    assert!(s.meeting_sound_put("expired", 0, 0, &[1, 0]).unwrap());
    assert!(s.meeting_end("expired", 2_000, Some(10_000), None).unwrap());
    // Kept until later: stays.
    s.meeting_begin(&meeting("later", 1_500, true)).unwrap();
    assert!(s.meeting_sound_put("later", 0, 0, &[1, 0]).unwrap());
    assert!(s.meeting_end("later", 2_500, Some(50_000), None).unwrap());
    // Left open by an app that stopped: 32,000 samples of the mic and
    // 16,000 of the system at 16 kHz, so it ends 2 s after it started.
    s.meeting_begin(&meeting("crashed", 3_000, true)).unwrap();
    assert!(
        s.meeting_sound_put("crashed", 0, 0, &vec![0; 64_000])
            .unwrap()
    );
    assert!(
        s.meeting_sound_put("crashed", 1, 0, &vec![0; 32_000])
            .unwrap()
    );
    // Being recorded right now: stays open.
    s.meeting_begin(&meeting("live", 4_000, true)).unwrap();

    assert_eq!(s.meetings_tidy(10_000, Some("live")).unwrap(), 1);

    let e = s.meeting("expired").unwrap().expect("the record stays");
    assert!(!e.keep, "its sound is no longer kept");
    assert_eq!(
        (e.delete_after, e.kept),
        (Some(10_000), [0, 0]),
        "deadline kept as the record"
    );
    assert!(meeting_sound(&s, "expired", 0).is_empty());
    assert!(
        !s.meeting_sound_put("expired", 0, 1, &[1, 0]).unwrap(),
        "nothing more is kept"
    );

    let l = s.meeting("later").unwrap().expect("kept");
    assert!(l.keep);
    assert_eq!(l.kept, [1, 0]);

    let c = s.meeting("crashed").unwrap().expect("closed");
    assert_eq!(c.ended_at, Some(5_000), "ends with its longest kept sound");

    assert_eq!(s.meeting("live").unwrap().expect("live").ended_at, None);
    // A second tidy finds nothing new.
    assert_eq!(s.meetings_tidy(10_000, Some("live")).unwrap(), 0);
}

#[test]
fn a_meeting_left_open_counts_its_days_from_its_end_and_the_live_one_is_never_cut() {
    let mut s = mem();
    // Kept "one day" (here 10 s) counted from the start until it stops:
    // its deadline is 11 s. The app stopped after 2 s of sound.
    s.meeting_begin(&MeetingRow {
        delete_after: Some(11_000),
        ..meeting("crashed", 1_000, true)
    })
    .unwrap();
    assert!(
        s.meeting_sound_put("crashed", 0, 0, &vec![0; 64_000])
            .unwrap()
    );
    // Being recorded, with a deadline already past by the clock below:
    // what it has so far is not cut while it records.
    s.meeting_begin(&MeetingRow {
        delete_after: Some(5_000),
        ..meeting("live", 2_000, true)
    })
    .unwrap();
    assert!(s.meeting_sound_put("live", 0, 0, &[1, 0]).unwrap());

    // At 12 s the start-counted deadline has passed, but the promised day
    // runs from the end (3 s), to 13 s: nothing is erased yet.
    assert_eq!(s.meetings_tidy(12_000, Some("live")).unwrap(), 0);
    let c = s.meeting("crashed").unwrap().expect("closed");
    assert_eq!(
        (c.ended_at, c.delete_after, c.keep),
        (Some(3_000), Some(13_000), true)
    );
    assert_eq!(s.meeting("live").unwrap().expect("live").kept, [1, 0]);

    // At 13 s its day is over.
    assert_eq!(s.meetings_tidy(13_000, Some("live")).unwrap(), 1);
    assert!(meeting_sound(&s, "crashed", 0).is_empty());
    assert_eq!(s.meeting("live").unwrap().expect("live").kept, [1, 0]);
}

#[test]
fn a_meeting_left_open_with_no_sound_ends_where_it_began() {
    let mut s = mem();
    s.meeting_begin(&meeting("m1", 7_000, false)).unwrap();
    s.meetings_tidy(8_000, None).unwrap();
    assert_eq!(s.meeting("m1").unwrap().expect("m1").ended_at, Some(7_000));
}

#[test]
fn a_transcript_pending_when_the_app_stopped_is_closed_as_incomplete() {
    let mut s = mem();
    for id in ["left", "live", "stopped"] {
        s.meeting_begin(&meeting(id, 1_000, false)).unwrap();
        assert!(s.meeting_transcript_pending(id).unwrap());
    }
    assert!(s.meeting_end("stopped", 2_000, None, None).unwrap());
    s.meetings_tidy(3_000, Some("live")).unwrap();
    let missing = |s: &Store, id: &str| s.meeting(id).unwrap().expect(id).transcript_missing;
    assert!(missing(&s, "left"), "the app stopped with pieces unwritten");
    assert!(!missing(&s, "live"), "still being recorded");
    assert!(!missing(&s, "stopped"), "settled when it ended");
    // Ended now, its pending mark goes with the end: a later round leaves
    // it as it is.
    assert!(s.meeting_end("live", 4_000, None, None).unwrap());
    s.meetings_tidy(5_000, None).unwrap();
    assert!(!missing(&s, "live"));
    assert!(!s.meeting_transcript_pending("gone").unwrap());
}

/// A folder of this test's tree, marked sensitive or not.
fn marked_folder(id: &str, parent: Option<&str>, sensitive: bool) -> Folder {
    Folder {
        id: id.into(),
        parent_id: parent.map(Into::into),
        name: id.into(),
        sort: 0,
        icon: None,
        color: None,
        sensitive,
    }
}

/// A store with the marked folder "saude" and the folder "exames" inside it.
fn health_tree() -> Store {
    let s = mem();
    s.put_folder(&marked_folder("saude", None, true)).unwrap();
    s.put_folder(&marked_folder("exames", Some("saude"), false))
        .unwrap();
    s
}

/// A note is guarded by its own mark or by a marked folder at any depth
/// above it, never by a folder beside or below it; the mark it carries is
/// kept, and a guard that is only worked out is never written back.
#[test]
fn a_note_is_guarded_by_its_mark_or_a_marked_folder_above_it() {
    let s = health_tree();
    s.put_folder(&marked_folder("aulas", None, false)).unwrap();
    s.put_note(&note("deep", Some("exames"), 1)).unwrap();
    s.put_note(&note("open", Some("aulas"), 1)).unwrap();
    let mut own = note("own", Some("aulas"), 1);
    own.sensitive = true;
    s.put_note(&own).unwrap();
    let guard = |id: &str| s.note(id).unwrap().guarded;
    assert!(guard("deep") && guard("own") && !guard("open"));
    assert!(s.note("own").unwrap().sensitive && !s.note("deep").unwrap().sensitive);
    let folders = s.guarded_folders().unwrap();
    assert!(folders.contains("saude") && folders.contains("exames") && !folders.contains("aulas"));
    // Every list reads the guard the same way.
    let listed = s.notes(Some("exames")).unwrap();
    assert!(listed[0].guarded);
    // A row read back and written again does not turn its guard into a mark.
    let mut row = s.note("deep").unwrap();
    row.pinned = true;
    s.put_note(&row).unwrap();
    assert!(!s.note("deep").unwrap().sensitive);
    s.put_folder(&marked_folder("saude", None, false)).unwrap();
    assert!(!guard("deep") && guard("own"));
}

/// Deleting a guarded folder leaves nothing open: its notes take the mark
/// as they go to the root, and the folders inside a marked one take it as
/// they move up; a folder that only inherits its guard passes it on to its
/// notes, while its sub-folders stay under the marked parent.
#[test]
fn deleting_a_guarded_folder_leaves_its_notes_guarded() {
    let s = health_tree();
    s.put_folder(&marked_folder("lab", Some("exames"), false))
        .unwrap();
    s.put_note(&note("n1", Some("exames"), 1)).unwrap();
    s.put_note(&note("n2", Some("lab"), 1)).unwrap();
    s.put_note(&note("n3", Some("saude"), 1)).unwrap();
    s.delete_folder("exames").unwrap();
    let n1 = s.note("n1").unwrap();
    assert_eq!(
        (n1.folder_id.as_deref(), n1.sensitive, n1.guarded),
        (None, true, true)
    );
    let lab = s
        .folders()
        .unwrap()
        .into_iter()
        .find(|f| f.id == "lab")
        .unwrap();
    assert_eq!(
        (lab.parent_id.as_deref(), lab.sensitive),
        (Some("saude"), false)
    );
    assert!(s.note("n2").unwrap().guarded);
    s.delete_folder("saude").unwrap();
    let lab = s
        .folders()
        .unwrap()
        .into_iter()
        .find(|f| f.id == "lab")
        .unwrap();
    assert_eq!((lab.parent_id, lab.sensitive), (None, true));
    assert!(s.note("n2").unwrap().guarded && s.note("n3").unwrap().sensitive);
    // An unmarked folder takes nothing away and adds no mark.
    s.put_folder(&marked_folder("aulas", None, false)).unwrap();
    s.put_note(&note("n4", Some("aulas"), 1)).unwrap();
    s.delete_folder("aulas").unwrap();
    let n4 = s.note("n4").unwrap();
    assert!(!n4.sensitive && !n4.guarded);
}

/// A search decides on the guarded notes before its limit (phase 20, 8b2):
/// left out, they never take an open note's place; found by their title
/// alone, a word that only their text holds never finds them, nor does a
/// word inside the title that does not start a word of it, and they come
/// with no passage.
#[test]
fn a_search_treats_the_guarded_notes_before_its_limit() {
    let s = health_tree();
    // Five guarded notes whose text says the word over and over: by bm25
    // they come before the open note that says it once.
    for i in 0..5 {
        let id = format!("g{i}");
        s.put_note(&note(&id, Some("exames"), 1)).unwrap();
        s.index_text(
            &id,
            &format!("Consulta {i}"),
            "pressão pressão pressão de Silva",
        )
        .unwrap();
    }
    s.put_note(&note("titled", Some("exames"), 1)).unwrap();
    s.index_text("titled", "Pressão arterial", "medidas da semana")
        .unwrap();
    s.put_note(&note("diario", Some("saude"), 1)).unwrap();
    s.index_text("diario", "Diário", "Rio de Janeiro").unwrap();
    s.put_note(&note("open", None, 1)).unwrap();
    s.index_text("open", "Receita", "a pressão da panela")
        .unwrap();
    let ids = |q: &str, limit: u32, g: Guarded| -> Vec<String> {
        s.search_scoped(q, limit, g)
            .unwrap()
            .into_iter()
            .map(|h| h.0)
            .collect()
    };

    // Open: the guarded notes fill the limit first.
    assert!(!ids("pressao", 3, Guarded::Searched).contains(&"open".to_owned()));
    // Left out before the limit: the open note is found.
    assert_eq!(ids("pressao", 1, Guarded::Left), ["open"]);
    // By title: a guarded note whose text alone holds the word takes no
    // place; the one whose title holds it comes, with no passage.
    let hits = s.search_scoped("pressao", 2, Guarded::ByTitle).unwrap();
    let found: Vec<&str> = hits.iter().map(|h| h.0.as_str()).collect();
    assert_eq!(found.len(), 2);
    assert!(
        found.contains(&"titled") && found.contains(&"open"),
        "{found:?}"
    );
    let titled = hits.iter().find(|h| h.0 == "titled").unwrap();
    assert!(titled.1.is_empty(), "{}", titled.1);
    // "rio" is in Diário's text, and inside its title's word.
    assert!(ids("rio", 10, Guarded::ByTitle).is_empty());
    assert_eq!(ids("rio", 10, Guarded::Searched), ["diario"]);
    assert_eq!(ids("diar", 10, Guarded::ByTitle), ["diario"]);
    // The question's lookup leaves them out before its limit too.
    let asked: Vec<String> = s
        .search_question("qual a pressão", 1, Guarded::Left)
        .unwrap()
        .into_iter()
        .map(|h| h.0)
        .collect();
    assert_eq!(asked, ["open"]);
    let guarded = s.guarded_note_ids().unwrap();
    assert_eq!(guarded.len(), 7);
    assert!(!guarded.contains("open"));
}

/// More notes match than the search keeps: the passage is cut only for
/// the ones kept, after the ranking, and each kept note shows its own
/// passage, never a neighbour's.
#[test]
fn each_kept_hit_shows_its_own_passage_when_more_notes_match_than_are_kept() {
    let s = mem();
    for i in 0..60 {
        let id = format!("n{i}");
        s.put_note(&note(&id, None, 1)).unwrap();
        s.index_text(
            &id,
            &format!("Nota {i}"),
            &format!("texto palavra marca{i}x"),
        )
        .unwrap();
    }
    let hits = s.search("palavra", 50).unwrap();
    assert_eq!(hits.len(), 50);
    for (id, passage) in &hits {
        let own = format!("marca{}x", &id[1..]);
        assert!(passage.contains("[palavra]"), "{id}: {passage}");
        assert!(passage.contains(&own), "{id}: {passage}");
    }
}

/// Found by its title alone, a guarded note's place tells nothing of its
/// text (phase 20, 8b2): it comes after the notes searched in full, in
/// title order, and keeps that place when its text grows, as bm25 (which
/// weighs a match by the length of the whole row) would not.
#[test]
fn a_guarded_note_found_by_its_title_keeps_its_place_whatever_its_text() {
    let s = health_tree();
    // Titles that sort opposite to the ids, so the order seen is the
    // titles' and not the ids'.
    let titled = |id: &str, title: &str| NoteRow {
        title: title.into(),
        ..note(id, Some("exames"), 1)
    };
    s.put_note(&titled("b", "Pressão A")).unwrap();
    s.index_text("b", "Pressão A", "um dois três quatro cinco")
        .unwrap();
    s.put_note(&titled("a", "Pressão B")).unwrap();
    s.index_text("a", "Pressão B", "um dois três quatro cinco")
        .unwrap();
    s.put_note(&note("open", None, 1)).unwrap();
    s.index_text("open", "Receita", "a pressão da panela, pressão alta")
        .unwrap();
    let ids = || -> Vec<String> {
        s.search_scoped("pressao", 10, Guarded::ByTitle)
            .unwrap()
            .into_iter()
            .map(|h| h.0)
            .collect()
    };
    // Recorded before the change, to compare with after it.
    let before = ids();
    assert_eq!(before, ["open", "b", "a"]);

    s.index_text(
        "b",
        "Pressão A",
        "um dois três quatro cinco seis sete oito nove dez",
    )
    .unwrap();
    assert_eq!(ids(), before, "the guarded text moved its note");
}

/// A note waiting for its content stays listed until its content is said
/// to be here, and goes from the list with its note (phase 20, 8d).
#[test]
fn a_note_waits_for_its_content_until_told_and_never_after_its_purge() {
    let s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    s.put_note(&note("n2", None, 2)).unwrap();
    assert!(!s.note_awaiting("n1").unwrap());
    s.set_note_awaiting("n1").unwrap();
    s.set_note_awaiting("n1").unwrap();
    s.set_note_awaiting("n2").unwrap();
    assert!(s.note_awaiting("n1").unwrap() && s.note_awaiting("n2").unwrap());
    // An update of the row's details is not its content.
    s.put_note(&note("n1", None, 3)).unwrap();
    assert!(s.note_awaiting("n1").unwrap());
    s.clear_note_awaiting("n1").unwrap();
    assert!(!s.note_awaiting("n1").unwrap());
    s.purge_note("n2").unwrap();
    assert!(!s.note_awaiting("n2").unwrap());
    // A note made again under the same id starts with its content here.
    s.put_note(&note("n2", None, 4)).unwrap();
    assert!(!s.note_awaiting("n2").unwrap());
    // Only a note the vault has can wait.
    assert!(s.set_note_awaiting("nunca").is_err());
}

/// A note with an update that did not open stays waiting when its log is
/// read to its end, also when it is listed as waiting again, until its log
/// is read again from the start.
#[test]
fn a_note_missing_part_of_its_content_waits_until_read_again() {
    let s = mem();
    s.put_note(&note("n1", None, 1)).unwrap();
    s.set_note_missing("n1").unwrap();
    s.set_note_awaiting("n1").unwrap();
    s.clear_note_awaiting("n1").unwrap();
    assert!(s.note_awaiting("n1").unwrap());
    s.retry_note_content("n1").unwrap();
    assert!(s.note_awaiting("n1").unwrap());
    s.clear_note_awaiting("n1").unwrap();
    assert!(!s.note_awaiting("n1").unwrap());
    // Missing marks a note waiting even when it was not listed before.
    s.set_note_missing("n1").unwrap();
    assert!(s.note_awaiting("n1").unwrap());
    // And a note already waiting for its content.
    s.put_note(&note("n2", None, 2)).unwrap();
    s.set_note_awaiting("n2").unwrap();
    s.set_note_missing("n2").unwrap();
    s.clear_note_awaiting("n2").unwrap();
    assert!(s.note_awaiting("n2").unwrap());
    assert!(s.notes_owing_reread().unwrap().is_empty());
    // A reading from the start owed (as migration 26 leaves a shared note)
    // stays owed through an update that did not open and a reading to the
    // end, and goes once the log is read again from the start.
    s.put_note(&note("n3", None, 3)).unwrap();
    s.run_sql_for_tests("INSERT INTO notes_awaiting (note_id, missing) VALUES ('n3', 2)")
        .unwrap();
    s.set_note_missing("n3").unwrap();
    s.clear_note_awaiting("n3").unwrap();
    assert_eq!(s.notes_owing_reread().unwrap(), ["n3"]);
    s.retry_note_content("n3").unwrap();
    assert!(s.notes_owing_reread().unwrap().is_empty());
    s.clear_note_awaiting("n3").unwrap();
    assert!(!s.note_awaiting("n3").unwrap());
}
