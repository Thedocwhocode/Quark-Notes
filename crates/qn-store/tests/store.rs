use qn_crypto::Key32;
use qn_store::*;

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
    }
}

fn mem() -> Store {
    Store::open_in_memory(&Key32::random().unwrap()).unwrap()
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
    let a = s.append_update("n", b"a", false).unwrap();
    let b = s.append_update("n", b"b", false).unwrap();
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
    assert_eq!(s.unsynced().unwrap().len(), 1);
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
