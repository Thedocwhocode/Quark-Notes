//! Penetration tests of the key hierarchy.
//!
//! `zero_knowledge.rs` states what the product promises. This file plays
//! the attacker: someone who holds the server, the database or the network
//! and tries to read, forge, replay, roll back or downgrade. Each test names
//! the attack it tries and asserts that it fails closed, with an error and
//! never a panic.

use std::collections::HashSet;

use qn_crypto::*;
use qn_sync_proto::Fixed;

const FAST: KdfParams = KdfParams::insecure_fast();

fn person() -> Identity {
    Identity::from_master(&MasterKey::generate().unwrap())
}

/// Small deterministic generator for the fuzz loops, so a failure can be
/// replayed from its seed. Not for keys.
struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let seed = u64::from_le_bytes(random_bytes().unwrap()) | 1;
        eprintln!("fuzz seed: {seed:#x}");
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let len = (self.next() as usize) % (max + 1);
        (0..len).map(|_| self.next() as u8).collect()
    }
}

// ------------------------------------------------------------------- AEAD

#[test]
fn flipping_any_single_bit_of_a_sealed_blob_is_detected() {
    let key = Key32::random().unwrap();
    let sealed = seal(&key, b"ctx", &[0x5a; 64]).unwrap();
    for i in 0..sealed.len() {
        for bit in 0..8 {
            let mut bad = sealed.clone();
            bad[i] ^= 1 << bit;
            assert_eq!(
                open(&key, b"ctx", &bad),
                Err(CryptoError::Decrypt),
                "byte {i} bit {bit} (nonce < {NONCE_LEN}, tag in the last {TAG_LEN})"
            );
        }
    }
}

#[test]
fn truncating_or_extending_a_sealed_blob_is_detected() {
    let key = Key32::random().unwrap();
    let sealed = seal(&key, b"ctx", b"conteudo da nota").unwrap();
    for len in 0..sealed.len() {
        assert_eq!(
            open(&key, b"ctx", &sealed[..len]),
            Err(CryptoError::Decrypt)
        );
    }
    let mut longer = sealed.clone();
    longer.push(0);
    assert_eq!(open(&key, b"ctx", &longer), Err(CryptoError::Decrypt));
    // Nonce reused from another message with this message's body.
    let other = seal(&key, b"ctx", b"conteudo da nota").unwrap();
    let mut spliced = other[..NONCE_LEN].to_vec();
    spliced.extend_from_slice(&sealed[NONCE_LEN..]);
    assert_eq!(open(&key, b"ctx", &spliced), Err(CryptoError::Decrypt));
}

#[test]
fn nonces_do_not_repeat_across_many_messages() {
    let key = Key32::random().unwrap();
    let mut seen = HashSet::new();
    for _ in 0..20_000 {
        let sealed = seal(&key, b"", b"x").unwrap();
        assert!(seen.insert(sealed[..NONCE_LEN].to_vec()), "nonce reused");
    }
}

#[test]
fn ciphertext_leaks_nothing_but_the_length() {
    let key = Key32::random().unwrap();
    let secret = b"senha do banco: segredo-segredo-segredo";
    let sealed = seal(&key, b"", secret).unwrap();
    assert_eq!(sealed.len(), secret.len() + NONCE_LEN + TAG_LEN);
    assert!(
        !sealed.windows(7).any(|w| w == b"segredo"),
        "plaintext visible in the ciphertext"
    );
    // The same plaintext twice gives unrelated bytes.
    let again = seal(&key, b"", secret).unwrap();
    let same = sealed.iter().zip(&again).filter(|(a, b)| a == b).count();
    assert!(
        same < sealed.len() / 4,
        "{same} equal bytes out of {}",
        sealed.len()
    );
}

// ------------------------------------------------------------------ notes

#[test]
fn note_ciphertext_cannot_be_moved_between_notes_kinds_or_keys() {
    let key = NoteKey::generate().unwrap();
    let sealed = key
        .encrypt("nota-a", ContentKind::Snapshot, b"diagnostico")
        .unwrap();
    assert!(
        key.decrypt("nota-a", ContentKind::Snapshot, &sealed)
            .is_ok()
    );
    // Server copies note A's body into note B.
    assert_eq!(
        key.decrypt("nota-b", ContentKind::Snapshot, &sealed),
        Err(CryptoError::Decrypt)
    );
    // Server presents a snapshot as metadata, an asset or a canvas.
    for kind in [
        ContentKind::Update,
        ContentKind::Meta,
        ContentKind::Asset,
        ContentKind::Canvas,
    ] {
        assert_eq!(
            key.decrypt("nota-a", kind, &sealed),
            Err(CryptoError::Decrypt)
        );
    }
    // A removed member keeps the old key; the rotated key does not open
    // content sealed under it, and the old key does not open new content.
    let rotated = key.rotate().unwrap();
    assert!(
        rotated
            .decrypt("nota-a", ContentKind::Snapshot, &sealed)
            .is_err()
    );
    let fresh = rotated
        .encrypt("nota-a", ContentKind::Snapshot, b"depois")
        .unwrap();
    assert!(
        key.decrypt("nota-a", ContentKind::Snapshot, &fresh)
            .is_err()
    );
}

#[test]
fn a_wrapped_note_key_cannot_be_relabelled_or_opened_by_another_vault() {
    let mk = MasterKey::generate().unwrap();
    let key = NoteKey::generate().unwrap();
    let wrapped = key.wrap(&mk, "nota-a").unwrap();
    assert_eq!(wrapped.unwrap(&mk).unwrap(), key);

    let mut moved = wrapped.clone();
    moved.note_id = "nota-b".into();
    assert_eq!(moved.unwrap(&mk), Err(CryptoError::Decrypt));

    let mut bumped = wrapped.clone();
    bumped.version += 1;
    assert_eq!(bumped.unwrap(&mk), Err(CryptoError::Decrypt));

    let stranger = MasterKey::generate().unwrap();
    assert_eq!(wrapped.unwrap(&stranger), Err(CryptoError::Decrypt));
}

#[test]
fn sync_blobs_content_and_manifest_live_in_separate_domains() {
    let mk = MasterKey::generate().unwrap();
    let key = NoteKey::generate().unwrap();
    let id = Fixed([9; 16]);
    let blob = key.seal_update("nota-a", &id, b"loro").unwrap();
    let (_, _, inner) = split_update(&blob).unwrap();
    // The inner sealed part of an update is not a valid note body.
    for kind in [ContentKind::Update, ContentKind::Snapshot] {
        assert!(key.decrypt("nota-a", kind, inner).is_err());
    }
    // A note body dressed as an update does not open either.
    let body = key.encrypt("nota-a", ContentKind::Update, b"loro").unwrap();
    let mut dressed = 1u32.to_be_bytes().to_vec();
    dressed.extend_from_slice(&id.0);
    dressed.extend_from_slice(&body);
    assert!(key.open_update("nota-a", &dressed).is_err());
    // An update relabelled as the manifest (version 0) does not open with
    // the manifest key, and the manifest does not open as an update.
    let mut as_manifest = blob.clone();
    as_manifest[..4].copy_from_slice(&0u32.to_be_bytes());
    assert!(mk.manifest_key().open(&as_manifest).is_err());
    let manifest = mk.manifest_key().seal(&id, b"pastas").unwrap();
    assert!(key.open_update("nota-a", &manifest).is_err());
}

#[test]
fn updates_cannot_be_replayed_into_another_note_or_relabelled() {
    let key = NoteKey::generate().unwrap();
    let id = Fixed([3; 16]);
    let blob = key.seal_update("nota-a", &id, b"loro").unwrap();
    assert!(key.open_update("nota-b", &blob).is_err());
    // Any change to the clear header (version or update id) breaks it.
    for i in 0..20 {
        let mut bad = blob.clone();
        bad[i] ^= 0x80;
        assert!(key.open_update("nota-a", &bad).is_err(), "header byte {i}");
    }
    // Replaying the very same update to the same note gives the same bytes;
    // the CRDT and the server's update-id dedupe make that a no-op.
    assert_eq!(key.open_update("nota-a", &blob).unwrap(), b"loro");
}

// ------------------------------------------------------------------ vault

fn mutations(h: &VaultHeader) -> Vec<(&'static str, VaultHeader)> {
    let mut out = Vec::new();
    let mut m = h.clone();
    m.version ^= 1;
    out.push(("version", m));
    let mut m = h.clone();
    m.vault_id[0] ^= 1;
    out.push(("vault_id", m));
    let mut m = h.clone();
    m.generation += 1;
    out.push(("generation", m));
    let mut m = h.clone();
    m.kdf.t += 1;
    out.push(("kdf", m));
    let mut m = h.clone();
    m.salt[15] ^= 1;
    out.push(("salt", m));
    let mut m = h.clone();
    m.password_wrap[30] ^= 1;
    out.push(("password_wrap", m));
    let mut m = h.clone();
    m.recovery_wrap[30] ^= 1;
    out.push(("recovery_wrap", m));
    let mut m = h.clone();
    m.mac[0] ^= 1;
    out.push(("mac", m));
    let mut m = h.clone();
    m.mac.clear();
    out.push(("mac removed", m));
    let mut m = h.clone();
    m.link_wrap[30] ^= 1;
    out.push(("link_wrap", m));
    let mut m = h.clone();
    m.link_wrap.clear();
    out.push(("link_wrap removed", m));
    out
}

#[test]
fn every_field_of_the_vault_header_is_authenticated() {
    let (header, mk, phrase) = Vault::create("senha certa", FAST).unwrap();
    assert_eq!(Vault::unlock(&header, "senha certa", 0).unwrap(), mk);
    for (field, bad) in mutations(&header) {
        assert!(
            Vault::unlock(&bad, "senha certa", 0).is_err(),
            "password unlock accepted a header with a changed {field}"
        );
        assert!(
            Vault::recover(&bad, &phrase, 0).is_err(),
            "phrase recovery accepted a header with a changed {field}"
        );
    }
}

#[test]
fn a_server_cannot_roll_the_header_back_to_an_old_password() {
    let (v1, mk, phrase) = Vault::create("senha vazada", FAST).unwrap();
    let v2 = Vault::change_password(&v1, &mk, "senha nova", FAST).unwrap();
    // The device remembers generation 2; the server serves generation 1,
    // which the leaked old password still opens.
    assert!(Vault::unlock(&v1, "senha vazada", v2.generation).is_err());
    assert!(Vault::recover(&v1, &phrase, v2.generation).is_err());
    // Splicing the old password wrap into the new header does not work.
    let mut spliced = v2.clone();
    spliced.password_wrap = v1.password_wrap.clone();
    spliced.salt = v1.salt;
    assert!(Vault::unlock(&spliced, "senha vazada", v2.generation).is_err());
}

#[test]
fn a_rotated_recovery_phrase_cannot_be_spliced_back() {
    let (v1, mk, old) = Vault::create("pw", FAST).unwrap();
    let (v2, _new) = Vault::rotate_recovery(&v1, &mk, "pw").unwrap();
    let mut spliced = v2.clone();
    spliced.recovery_wrap = v1.recovery_wrap.clone();
    assert!(Vault::recover(&spliced, &old, v2.generation).is_err());
    assert!(Vault::recover(&v1, &old, v2.generation).is_err());
}

#[test]
fn weakening_the_kdf_in_the_header_only_breaks_the_unlock() {
    let strong = KdfParams {
        m_kib: 256,
        t: 2,
        p: 1,
    };
    let (header, _mk, _) = Vault::create("pw", strong).unwrap();
    let mut weak = header.clone();
    weak.kdf = FAST;
    assert!(Vault::unlock(&weak, "pw", 0).is_err());
}

#[test]
fn a_hostile_header_cannot_make_the_kdf_exhaust_memory_or_time() {
    let (header, _, _) = Vault::create("pw", FAST).unwrap();
    for kdf in [
        KdfParams {
            m_kib: u32::MAX,
            t: 1,
            p: 1,
        },
        KdfParams {
            m_kib: 8,
            t: u32::MAX,
            p: 1,
        },
        KdfParams {
            m_kib: 8,
            t: 1,
            p: u32::MAX,
        },
    ] {
        let mut bad = header.clone();
        bad.kdf = kdf;
        let started = std::time::Instant::now();
        assert!(matches!(
            Vault::unlock(&bad, "pw", 0),
            Err(CryptoError::Kdf(_))
        ));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}

#[test]
fn the_production_kdf_default_meets_every_owasp_minimum() {
    // OWASP Password Storage Cheat Sheet, Argon2id, as read in December
    // 2026: any one of these (memory in KiB, passes) with one lane. The
    // lines trade memory for passes; the default uses at least the memory
    // of the largest line, with at least its passes, so it meets the table
    // whichever line a reader holds it to.
    let owasp = [
        (47_104, 1),
        (19_456, 2),
        (12_288, 3),
        (9_216, 4),
        (7_168, 5),
    ];
    let d = KdfParams::default();
    assert!(d.p >= 1, "{d:?}");
    let (m, t) = owasp
        .iter()
        .copied()
        .max_by_key(|&(m, _)| m)
        .expect("the table has lines");
    assert!(
        d.m_kib >= m && d.t >= t,
        "{d:?} below the OWASP line ({m}, {t})"
    );
    // RFC 9106's second recommended setting is 64 MiB and three passes;
    // the default matches it (the lanes only spread the same memory).
    assert!(d.m_kib >= 64 * 1024 && d.t >= 3, "{d:?}");
}

#[test]
fn the_linked_header_blob_resists_tampering_and_other_phrases() {
    let (header, _, phrase) = Vault::create("pw", FAST).unwrap();
    let link = phrase.link_secret().unwrap();
    let blob = link.seal_header(&header).unwrap();
    assert_eq!(link.open_header(&blob).unwrap(), header);
    for i in [0, NONCE_LEN, blob.len() - 1] {
        let mut bad = blob.clone();
        bad[i] ^= 1;
        assert!(link.open_header(&bad).is_err());
    }
    let (_, _, other) = Vault::create("pw", FAST).unwrap();
    let wrong = other.link_secret().unwrap();
    assert!(wrong.open_header(&blob).is_err());
    assert_ne!(wrong.lookup(), link.lookup());
}

#[test]
fn recovery_phrases_with_a_wrong_word_or_length_are_refused() {
    let (header, _, phrase) = Vault::create("pw", FAST).unwrap();
    let words: Vec<String> = phrase.words().iter().map(|w| w.to_string()).collect();
    for i in 0..words.len() {
        let mut typo = words.clone();
        typo[i] = if words[i] == "zoo" { "abandon" } else { "zoo" }.into();
        if let Ok(p) = RecoveryPhrase::parse(&typo.join(" ")) {
            // The BIP-39 checksum lets about 1 in 256 through; the wrap
            // still refuses it.
            assert!(Vault::recover(&header, &p, 0).is_err(), "word {i}");
        }
    }
    assert!(RecoveryPhrase::parse(&words[..23].join(" ")).is_err());
    let mut long = words.clone();
    long.push("abandon".into());
    assert!(RecoveryPhrase::parse(&long.join(" ")).is_err());
    // A valid 12-word BIP-39 phrase is still refused (128-bit entropy).
    let twelve = "abandon abandon abandon abandon abandon abandon \
                  abandon abandon abandon abandon abandon about";
    assert!(RecoveryPhrase::parse(twelve).is_err());
}

#[test]
fn passwords_typed_in_different_unicode_forms_open_the_same_vault() {
    let composed = "caf\u{e9}"; // é as one code point
    let decomposed = "cafe\u{301}"; // e + combining acute
    let (header, mk, _) = Vault::create(composed, FAST).unwrap();
    assert_eq!(Vault::unlock(&header, decomposed, 0).unwrap(), mk);
}

// ---------------------------------------------------------------- sharing

#[test]
fn share_envelopes_resist_forgery_redirection_and_relabelling() {
    let alice = person();
    let bob = person();
    let carol = person();
    let mallory = person();
    let key = NoteKey::generate().unwrap();
    let env = seal_share(&alice, &bob.public(), "nota-a", &key, b"role=reader").unwrap();
    assert_eq!(open_share(&bob, &env, &alice.public()).unwrap(), key);

    // The server forwards Bob's envelope to Carol.
    assert!(open_share(&carol, &env, &alice.public()).is_err());
    // Mallory sends her own envelope claiming to be Alice.
    let forged = seal_share(&mallory, &bob.public(), "nota-a", &key, b"role=reader").unwrap();
    assert_eq!(
        open_share(&bob, &forged, &alice.public()),
        Err(CryptoError::Signature)
    );
    let mut claims_alice = forged.clone();
    claims_alice.sender = alice.public();
    assert!(open_share(&bob, &claims_alice, &alice.public()).is_err());

    type Edit<'a> = (&'static str, Box<dyn Fn(&mut ShareEnvelope) + 'a>);
    let edits: Vec<Edit> = vec![
        ("note_id", Box::new(|e| e.note_id = "nota-b".into())),
        ("version", Box::new(|e| e.version += 1)),
        (
            "recipient",
            Box::new(|e| e.recipient_x25519 = carol.public().x25519),
        ),
        ("ephemeral", Box::new(|e| e.ephemeral[0] ^= 1)),
        ("sealed", Box::new(|e| e.sealed[30] ^= 1)),
        ("context", Box::new(|e| e.context = b"role=owner".to_vec())),
        ("signature", Box::new(|e| e.signature[10] ^= 1)),
        ("signature zeroed", Box::new(|e| e.signature = vec![0; 64])),
        ("signature short", Box::new(|e| e.signature.truncate(63))),
    ];
    for (what, edit) in edits {
        let mut bad = env.clone();
        edit(&mut bad);
        assert!(
            open_share(&bob, &bad, &alice.public()).is_err(),
            "accepted an envelope with a changed {what}"
        );
    }
}

#[test]
fn a_low_order_key_cannot_force_a_known_shared_secret() {
    let alice = person();
    let key = NoteKey::generate().unwrap();
    // The all-zero point (and the other small-order points) make X25519
    // output zero, a secret everyone knows.
    let evil = PublicIdentity {
        x25519: [0; 32],
        ed25519: person().public().ed25519,
    };
    assert!(seal_share(&alice, &evil, "nota-a", &key, b"").is_err());
    let mut one = [0u8; 32];
    one[0] = 1;
    let evil = PublicIdentity {
        x25519: one,
        ..evil
    };
    assert!(seal_share(&alice, &evil, "nota-a", &key, b"").is_err());
}

// ---------------------------------------------------------------- epochs

#[test]
fn key_epochs_resist_forgery_splicing_and_relabelling() {
    let owner = person();
    let bob = person();
    let mallory = person();
    let v1 = NoteKey::generate().unwrap();
    let v2 = v1.rotate().unwrap();
    let epoch = KeyEpoch::create(&owner, "nota-a", &v1, &v2, &[bob.public()]).unwrap();
    epoch.verify(&owner.public()).unwrap();

    let mut relabelled = epoch.clone();
    relabelled.note_id = "nota-b".into();
    assert!(relabelled.verify(&owner.public()).is_err());

    let mut bumped = epoch.clone();
    bumped.version = 3;
    assert!(bumped.verify(&owner.public()).is_err());

    let mut prev = epoch.clone();
    prev.prev[30] ^= 1;
    assert!(prev.verify(&owner.public()).is_err());

    // Mallory adds herself with an envelope taken from another epoch.
    let other = KeyEpoch::create(&owner, "nota-a", &v1, &v2, &[mallory.public()]).unwrap();
    let mut spliced = epoch.clone();
    spliced.envelopes.push(other.envelopes[0].clone());
    assert!(spliced.verify(&owner.public()).is_err());

    // A plain share envelope (no epoch context) cannot pose as an epoch one.
    let plain = seal_share(&owner, &mallory.public(), "nota-a", &v2, b"").unwrap();
    let mut posing = epoch.clone();
    posing.envelopes = vec![plain];
    assert!(posing.verify(&owner.public()).is_err());

    // The chain to the old key only opens with the new key of this epoch.
    assert_eq!(epoch.previous(&v2).unwrap(), v1);
    assert!(epoch.previous(&v2.rotate().unwrap()).is_err());
    assert!(epoch.previous(&v1).is_err());
}

#[test]
fn a_replayed_old_epoch_is_authentic_but_carries_its_old_version() {
    // Replay is caught by version, not by signature: the client keeps the
    // highest version it has and refuses an epoch that does not go up
    // (`accept_epoch` in qn-core checks `version <= newest_key_version`).
    let owner = person();
    let bob = person();
    let v1 = NoteKey::generate().unwrap();
    let v2 = v1.rotate().unwrap();
    let v3 = v2.rotate().unwrap();
    let e2 = KeyEpoch::create(&owner, "nota-a", &v1, &v2, &[bob.public()]).unwrap();
    let e3 = KeyEpoch::create(&owner, "nota-a", &v2, &v3, &[bob.public()]).unwrap();
    assert!(e2.verify(&owner.public()).is_ok());
    assert!(e2.version < e3.version);
    assert_eq!(e2.key_for(&bob).unwrap().unwrap().version, 2);
}

// ----------------------------------------------------- secrets in logs

#[test]
fn debug_output_never_prints_secret_material() {
    let mk = MasterKey::generate().unwrap();
    let (_, _, phrase) = Vault::create("pw", FAST).unwrap();
    let first_word = phrase.words()[0].to_string();
    let dev = DeviceKey::generate().unwrap();
    let raw_hex: String = dev.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let printed = [
        format!("{mk:?}"),
        format!("{phrase:?}"),
        format!("{:?}", phrase.link_secret().unwrap()),
        format!("{dev:?}"),
        format!("{:?}", mk.manifest_key()),
        format!("{:?}", mk.database_key()),
    ];
    for p in &printed {
        assert!(p.contains("redacted"), "{p}");
        assert!(!p.contains(&raw_hex[..16]));
        assert!(!p.contains(&format!(" {first_word} ")));
    }
}

// ------------------------------------------------------------------ fuzz

#[test]
fn random_bytes_never_panic_any_parser_or_opener() {
    let mut rng = Rng::new();
    let key = Key32::random().unwrap();
    let mk = MasterKey::generate().unwrap();
    let note = NoteKey::generate().unwrap();
    let me = person();
    let owner = person();
    let (_, _, phrase) = Vault::create("pw", FAST).unwrap();
    let link = phrase.link_secret().unwrap();
    for _ in 0..4_000 {
        let junk = rng.bytes(300);
        assert!(open(&key, b"", &junk).is_err());
        let _ = split_update(&junk);
        assert!(note.open_update("n", &junk).is_err());
        assert!(mk.manifest_key().open(&junk).is_err());
        assert!(link.open_header(&junk).is_err());
        assert!(note.decrypt("n", ContentKind::Meta, &junk).is_err());
        let wrapped = WrappedNoteKey {
            note_id: "n".into(),
            version: 1,
            sealed: junk.clone(),
        };
        assert!(wrapped.unwrap(&mk).is_err());
        let text = String::from_utf8_lossy(&junk);
        let _ = RecoveryPhrase::parse(&text);
        if let Ok(h) = serde_json::from_slice::<VaultHeader>(&junk) {
            assert!(Vault::unlock(&h, "pw", 0).is_err());
        }
        if let Ok(e) = serde_json::from_slice::<ShareEnvelope>(&junk) {
            assert!(open_share(&me, &e, &e.sender.clone()).is_err());
        }
        if let Ok(e) = serde_json::from_slice::<KeyEpoch>(&junk) {
            assert!(e.verify(&owner.public()).is_err());
        }
    }
}

#[test]
fn structured_but_hostile_json_never_panics() {
    let (header, _, _) = Vault::create("pw", FAST).unwrap();
    let good = serde_json::to_value(&header).unwrap();
    let hostile = [
        serde_json::json!({}),
        serde_json::json!(null),
        serde_json::json!({"version": 1}),
        {
            let mut v = good.clone();
            v["salt"] = serde_json::json!("AAAA");
            v
        },
        {
            let mut v = good.clone();
            v["password_wrap"] = serde_json::json!("");
            v
        },
        {
            let mut v = good.clone();
            v["password_wrap"] = serde_json::json!("!!not base64!!");
            v
        },
        {
            let mut v = good.clone();
            v["generation"] = serde_json::json!(u64::MAX);
            v
        },
        {
            let mut v = good.clone();
            v["kdf"] = serde_json::json!({"m_kib": 0, "t": 0, "p": 0});
            v
        },
    ];
    for v in hostile {
        if let Ok(h) = serde_json::from_value::<VaultHeader>(v) {
            assert!(Vault::unlock(&h, "pw", 0).is_err());
        }
    }
    // Generation at the ceiling cannot be bumped into a wrap-around.
    let mut top = header.clone();
    top.generation = u64::MAX;
    let mk = MasterKey::generate().unwrap();
    assert!(Vault::change_password(&top, &mk, "x", FAST).is_err());
}

/// Someone shared after a key change is handed the older keys sealed under
/// the newest (`NoteKey::seal_older`). Whoever holds the server sees those
/// sealed keys; none of them opens without the newest key, as another
/// version, for another note, or after any change to the bytes.
#[test]
fn an_older_key_sealed_under_the_newest_opens_only_as_itself() {
    let v1 = NoteKey::generate().unwrap();
    let v2 = v1.rotate().unwrap();
    let v3 = v2.rotate().unwrap();
    let sealed = v3.seal_older("nota-a", &v1).unwrap();

    // The honest path: the very key, as version 1.
    let opened = v3.open_older("nota-a", 1, &sealed).unwrap();
    assert_eq!(opened, v1);
    let edit = v1
        .encrypt("nota-a", ContentKind::Update, b"antes da troca")
        .unwrap();
    assert_eq!(
        opened
            .decrypt("nota-a", ContentKind::Update, &edit)
            .unwrap(),
        b"antes da troca"
    );

    // Relabelled as another version: v2 would then read edits it never
    // sealed, or the old key would pass for a newer one.
    assert!(v3.open_older("nota-a", 2, &sealed).is_err());
    // Moved to another note.
    assert!(v3.open_older("nota-b", 1, &sealed).is_err());
    // Opened under another key of the same note (the server swapped the
    // sealed keys of two shares).
    assert!(v2.open_older("nota-a", 1, &sealed).is_err());
    // An unrelated key with the same version.
    let stranger = NoteKey::generate()
        .unwrap()
        .rotate()
        .unwrap()
        .rotate()
        .unwrap();
    assert!(stranger.open_older("nota-a", 1, &sealed).is_err());
    // Any flipped bit, and any cut.
    for i in 0..sealed.len() {
        let mut bad = sealed.clone();
        bad[i] ^= 0x01;
        assert!(v3.open_older("nota-a", 1, &bad).is_err());
    }
    for n in 0..sealed.len() {
        assert!(v3.open_older("nota-a", 1, &sealed[..n]).is_err());
    }
    // A sealed note key is not a note: neither an edit nor a title.
    assert!(v3.decrypt("nota-a", ContentKind::Update, &sealed).is_err());
    assert!(v3.decrypt("nota-a", ContentKind::Meta, &sealed).is_err());
    // And no edit opens as a sealed key.
    let newer_edit = v3.encrypt("nota-a", ContentKind::Update, &[7; 32]).unwrap();
    assert!(v3.open_older("nota-a", 1, &newer_edit).is_err());

    // Only older keys: a key never seals itself or a newer one, and a
    // version at or above its own is refused before any decryption.
    assert!(v2.seal_older("nota-a", &v2).is_err());
    assert!(v2.seal_older("nota-a", &v3).is_err());
    assert!(v3.open_older("nota-a", 3, &sealed).is_err());
    assert!(v3.open_older("nota-a", u32::MAX, &sealed).is_err());
}

#[test]
fn random_bytes_never_open_as_an_older_key() {
    let mut rng = Rng::new();
    let v2 = NoteKey::generate().unwrap().rotate().unwrap();
    for _ in 0..2000 {
        let junk = rng.bytes(120);
        let version = (rng.next() as u32) % 4;
        assert!(v2.open_older("nota-a", version, &junk).is_err());
    }
}

// ------------------------------------------------------------ signed edits

#[test]
fn a_reader_holding_the_note_key_cannot_write_as_an_editor() {
    // Readers get the same note key as editors, so a reader (or a server
    // a reader colluded with) can seal bytes the key accepts. What they
    // cannot do is make those bytes carry an editor's name or the owner's
    // pass.
    let (owner, editor, reader) = (person(), person(), person());
    let old = NoteKey::generate().unwrap();
    let key = old.rotate().unwrap();
    let v = key.version;
    let epoch = KeyEpoch::create_signed(
        &owner,
        "n1",
        &old,
        &key,
        &[owner.public(), editor.public(), reader.public()],
        &[editor.public()],
    )
    .unwrap();
    // The reader opens the epoch like everyone else and sees the editor's
    // pass: a pass is only good on the editor's own edits.
    let editor_pass = epoch.editor_passes(&key).unwrap()[0].1;
    let id = Fixed([5; 16]);

    // Signed with their own identity and no pass: it opens, under the
    // reader's name and with no pass, which the app refuses.
    let own = sign_edit(&reader, "n1", v, &id, None, b"loro-forged");
    let blob = key.seal_update("n1", &id, &own).unwrap();
    let plain = key.open_update("n1", &blob).unwrap();
    assert_eq!(
        open_signed("n1", v, &id, &plain).unwrap(),
        Signed::Edit {
            author: reader.public(),
            pass: None,
            data: b"loro-forged",
        }
    );
    // With the editor's pass copied in: the pass names the editor.
    let copied = sign_edit(&reader, "n1", v, &id, Some(&editor_pass), b"loro-forged");
    assert!(open_signed("n1", v, &id, &copied).is_err());
    // The editor's name over the reader's signature does not open.
    let mut borrowed = own.clone();
    let p = editor.public();
    borrowed[5..37].copy_from_slice(&p.x25519);
    borrowed[37..69].copy_from_slice(&p.ed25519);
    assert!(open_signed("n1", v, &id, &borrowed).is_err());
    // A pass the reader cut for themselves opens under the reader's name
    // as its signer, not the owner's.
    let self_made = EditorPass::issue(&reader, "n1", v, &reader.public());
    let edit = sign_edit(&reader, "n1", v, &id, Some(&self_made), b"loro-forged");
    match open_signed("n1", v, &id, &edit).unwrap() {
        Signed::Edit { pass: Some(p), .. } => assert_ne!(p.owner, owner.public()),
        other => panic!("{other:?}"),
    }
    // Nor can they slip their name into the epoch's passes.
    let mine = KeyEpoch::create_signed(
        &owner,
        "n1",
        &old,
        &key,
        &[owner.public(), reader.public()],
        &[reader.public()],
    )
    .unwrap();
    let mut patched = epoch.clone();
    patched.passes = mine.passes;
    assert!(patched.verify(&owner.public()).is_err());
}

#[test]
fn a_real_edit_cannot_be_replayed_under_another_id_note_or_key() {
    // The reader cannot forge, so they try to reuse an edit the editor
    // really wrote: seal it again under a fresh id (to apply it twice or
    // out of order), into another note, or under the next key after the
    // editor lost write access.
    let (owner, editor) = (person(), person());
    let key = NoteKey::generate().unwrap();
    let next = key.rotate().unwrap();
    let pass = EditorPass::issue(&owner, "n1", key.version, &editor.public());
    let id = Fixed([1; 16]);
    let edit = sign_edit(&editor, "n1", key.version, &id, Some(&pass), b"loro-real");
    assert!(open_signed("n1", key.version, &id, &edit).is_ok());
    assert!(open_signed("n1", key.version, &Fixed([2; 16]), &edit).is_err());
    assert!(open_signed("n2", key.version, &id, &edit).is_err());
    assert!(open_signed("n1", next.version, &id, &edit).is_err());
    // The editor themselves, after losing write access, still holds the
    // old pass, and it does not cover the new key.
    let late = sign_edit(&editor, "n1", next.version, &id, Some(&pass), b"loro-late");
    assert!(open_signed("n1", next.version, &id, &late).is_err());
}

#[test]
fn signed_plaintexts_fail_closed_under_fuzz() {
    let mut rng = Rng::new();
    let (owner, editor) = (person(), person());
    let id = Fixed([3; 16]);
    let pass = EditorPass::issue(&owner, "n1", 7, &editor.public());
    let with_pass = sign_edit(&editor, "n1", 7, &id, Some(&pass), b"loro-update-bytes");
    let without = sign_edit(&owner, "n1", 7, &id, None, b"loro-update-bytes");
    for _ in 0..2000 {
        // Random bytes behind the magic never panic and never open.
        let mut junk = SIGNED_MAGIC.to_vec();
        junk.extend(rng.bytes(400));
        assert!(open_signed("n1", 7, &id, &junk).is_err());
        // One flipped bit after the magic is always caught.
        for good in [&with_pass, &without] {
            let mut bad = good.clone();
            let at = SIGNED_MAGIC.len() + (rng.next() as usize) % (bad.len() - SIGNED_MAGIC.len());
            bad[at] ^= 1 << (rng.next() % 8);
            assert!(open_signed("n1", 7, &id, &bad).is_err());
        }
    }
    // A flip in the magic itself turns it into a legacy update, so the app
    // must refuse legacy updates in a note that takes only signed edits.
    // That rule lives in qn-core and is tested there.
    let mut demoted = with_pass.clone();
    demoted[0] ^= 1;
    assert!(matches!(
        open_signed("n1", 7, &id, &demoted).unwrap(),
        Signed::Legacy(_)
    ));
}
