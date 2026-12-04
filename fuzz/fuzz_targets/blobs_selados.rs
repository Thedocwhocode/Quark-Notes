//! Fuzz target: bytes as the server or the disk hands them over, opened by
//! every reader of sealed data (edits, file pieces, the manifest, a note's
//! content, the vault header kept on the server, a wrapped note key and an
//! older key), plus the padding reader.
//!
//! Rules: nothing panics; nothing opens, since an attacker who does not
//! hold the keys cannot build a blob that passes the tag.
#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use qn_crypto::{
    ContentKind, KdfParams, Key32, LinkSecret, MasterKey, NoteKey, Vault, WrappedNoteKey, open,
    split_piece, split_update, unpad,
};

/// The keys every run tries, made once: generating them per input would
/// spend the fuzzer's time on key generation instead of on the readers.
struct Keys {
    key: Key32,
    mk: MasterKey,
    note: NoteKey,
    link: LinkSecret,
}

/// The shared keys, built on first use.
fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let (_, _, phrase) = Vault::create("pw", KdfParams::insecure_fast()).expect("vault");
        Keys {
            key: Key32::random().expect("key"),
            mk: MasterKey::generate().expect("master key"),
            note: NoteKey::generate()
                .and_then(|k| k.rotate())
                .expect("note key"),
            link: phrase.link_secret().expect("link secret"),
        }
    })
}

fuzz_target!(|data: &[u8]| {
    let k = keys();
    if let Ok(plain) = unpad(data.to_vec()) {
        assert!(
            data.starts_with(&plain),
            "unpad only takes bytes off the end"
        );
    }
    let _ = split_update(data);
    let _ = split_piece(data);
    assert!(open(&k.key, b"", data).is_err());
    assert!(k.note.open_update("n", data).is_err());
    assert!(k.mk.manifest_key().open(data).is_err());
    assert!(k.link.open_header(data).is_err());
    assert!(k.note.decrypt("n", ContentKind::Meta, data).is_err());
    let version = data.first().map_or(0, |b| u32::from(*b % 4));
    assert!(k.note.open_older("n", version, data).is_err());
    let wrapped = WrappedNoteKey {
        note_id: "n".into(),
        version: 1,
        sealed: data.to_vec(),
    };
    assert!(wrapped.unwrap(&k.mk).is_err());
});
