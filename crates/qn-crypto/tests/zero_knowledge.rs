//! End-to-end properties of the key hierarchy. Each test states one promise
//! the product makes to the user.

use qn_crypto::*;

const FAST: KdfParams = KdfParams::insecure_fast();

#[test]
fn password_unlocks_and_wrong_password_does_not() {
    let (header, mk, _phrase) = Vault::create("correct horse", FAST).unwrap();
    assert_eq!(Vault::unlock(&header, "correct horse", 0).unwrap(), mk);
    assert_eq!(
        Vault::unlock(&header, "wrong horse", 0),
        Err(CryptoError::Decrypt)
    );
}

#[test]
fn recovery_phrase_restores_the_same_keys() {
    let (header, mk, phrase) = Vault::create("pw", FAST).unwrap();
    assert_eq!(phrase.words().len(), 24);
    // The user types it back with odd spacing and capitals.
    let typed = format!("  {}  ", phrase.expose().to_uppercase().replace(' ', "   "));
    let parsed = RecoveryPhrase::parse(&typed).unwrap();
    assert_eq!(Vault::recover(&header, &parsed, 0).unwrap(), mk);
}

#[test]
fn invalid_recovery_phrase_is_rejected() {
    assert_eq!(
        RecoveryPhrase::parse("abandon abandon abandon").unwrap_err(),
        CryptoError::InvalidRecoveryPhrase
    );
    let (_, _, phrase) = Vault::create("pw", FAST).unwrap();
    let mut words = phrase.words();
    words.swap(0, 1);
    // A swap almost always breaks the checksum; if not, it must not unlock.
    if let Ok(p) = RecoveryPhrase::parse(&words.join(" ")) {
        let (header, _, _) = Vault::create("pw", FAST).unwrap();
        assert!(Vault::recover(&header, &p, 0).is_err());
    }
}

#[test]
fn changing_password_keeps_master_key() {
    let (header, mk, phrase) = Vault::create("old", FAST).unwrap();
    let next = Vault::change_password(&header, &mk, "new", FAST).unwrap();
    assert_eq!(Vault::unlock(&next, "new", 0).unwrap(), mk);
    assert!(Vault::unlock(&next, "old", 0).is_err());
    assert_eq!(Vault::recover(&next, &phrase, 0).unwrap(), mk);
}

#[test]
fn rotating_recovery_keeps_the_password() {
    let (header, mk, _) = Vault::create("pw", FAST).unwrap();
    let (next, _) = Vault::rotate_recovery(&header, &mk, "pw").unwrap();
    assert_eq!(Vault::unlock(&next, "pw", next.generation).unwrap(), mk);
    // And it keeps working through a second rotation and a password change.
    let (next, _) = Vault::rotate_recovery(&next, &mk, "pw").unwrap();
    let next = Vault::change_password(&next, &mk, "nova", FAST).unwrap();
    let (next, _) = Vault::rotate_recovery(&next, &mk, "nova").unwrap();
    assert_eq!(Vault::unlock(&next, "nova", 0).unwrap(), mk);
}

#[test]
fn rotating_recovery_refuses_a_wrong_password() {
    let (header, mk, _) = Vault::create("pw", FAST).unwrap();
    assert!(matches!(
        Vault::rotate_recovery(&header, &mk, "outra"),
        Err(CryptoError::Decrypt)
    ));
}

#[test]
fn rotating_recovery_revokes_the_old_phrase() {
    let (header, mk, old) = Vault::create("pw", FAST).unwrap();
    let (next, new) = Vault::rotate_recovery(&header, &mk, "pw").unwrap();
    assert_eq!(Vault::recover(&next, &new, 0).unwrap(), mk);
    assert!(Vault::recover(&next, &old, 0).is_err());
}

/// Finding 8: a new Master Key under the same password. Nothing of the
/// old tree opens the new header, and the new one derives other keys.
#[test]
fn rotating_the_master_key_replaces_the_whole_tree() {
    let (header, mk, old_phrase) = Vault::create("pw", FAST).unwrap();
    let (next, new_mk, new_phrase) = Vault::rotate_master(&header, &mk, "pw").unwrap();
    assert_ne!(new_mk, mk);
    assert_eq!(next.vault_id, header.vault_id);
    assert_eq!(next.generation, header.generation + 1);
    assert_ne!(next.salt, header.salt);
    // The password opens the new header to the new key, as does the new
    // phrase; the old phrase opens nothing there.
    assert_eq!(Vault::unlock(&next, "pw", next.generation).unwrap(), new_mk);
    assert_eq!(Vault::recover(&next, &new_phrase, 0).unwrap(), new_mk);
    assert!(Vault::recover(&next, &old_phrase, 0).is_err());
    assert_ne!(new_phrase.expose(), old_phrase.expose());
    // A device that saw the new header refuses the old one, which the old
    // phrase still opens.
    assert!(Vault::unlock(&header, "pw", next.generation).is_err());
    // Everything below the Master Key changes with it.
    assert_ne!(new_mk.database_key(), mk.database_key());
    assert_ne!(
        Identity::from_master(&new_mk).public(),
        Identity::from_master(&mk).public()
    );
    assert_ne!(
        Vault::link_secret(&next, &new_mk)
            .unwrap()
            .unwrap()
            .lookup(),
        Vault::link_secret(&header, &mk).unwrap().unwrap().lookup()
    );
    // The old key cannot pass the new header off as its own.
    let mut forged = next;
    forged.mac = header.mac;
    assert!(Vault::unlock(&forged, "pw", 0).is_err());
}

#[test]
fn rotating_the_master_key_refuses_a_wrong_password_or_key() {
    let (header, mk, _) = Vault::create("pw", FAST).unwrap();
    assert!(matches!(
        Vault::rotate_master(&header, &mk, "outra"),
        Err(CryptoError::Decrypt)
    ));
    let other = MasterKey::generate().unwrap();
    assert!(matches!(
        Vault::rotate_master(&header, &other, "pw"),
        Err(CryptoError::Decrypt)
    ));
}

#[test]
fn weakening_kdf_params_in_the_header_breaks_unlock() {
    let (mut header, _, _) = Vault::create("pw", FAST).unwrap();
    header.kdf.t += 1;
    assert_eq!(Vault::unlock(&header, "pw", 0), Err(CryptoError::Decrypt));
}

#[test]
fn header_survives_json_and_holds_no_secret() {
    let (header, mk, phrase) = Vault::create("pw", FAST).unwrap();
    let json = serde_json::to_string(&header).unwrap();
    let back: VaultHeader = serde_json::from_str(&json).unwrap();
    assert_eq!(back, header);
    assert_eq!(Vault::unlock(&back, "pw", 0).unwrap(), mk);
    assert!(!json.contains(phrase.expose()));
}

#[test]
fn identity_is_recoverable_and_distinct_per_user() {
    let (_, mk, _) = Vault::create("pw", FAST).unwrap();
    let (_, other, _) = Vault::create("pw", FAST).unwrap();
    assert_eq!(
        Identity::from_master(&mk).public(),
        Identity::from_master(&mk).public()
    );
    assert_ne!(
        Identity::from_master(&mk).public(),
        Identity::from_master(&other).public()
    );
    let fp = Identity::from_master(&mk).public().fingerprint();
    assert_eq!(fp.len(), 35);
    assert_eq!(fp.split(' ').count(), 6);
}

#[test]
fn note_content_is_bound_to_note_kind_and_version() {
    let k = NoteKey::generate().unwrap();
    let ct = k.encrypt("note-a", ContentKind::Update, b"body").unwrap();
    assert_eq!(
        k.decrypt("note-a", ContentKind::Update, &ct).unwrap(),
        b"body"
    );
    assert!(k.decrypt("note-b", ContentKind::Update, &ct).is_err());
    assert!(k.decrypt("note-a", ContentKind::Snapshot, &ct).is_err());
    let rotated = k.rotate().unwrap();
    assert_eq!(rotated.version, 2);
    assert!(rotated.decrypt("note-a", ContentKind::Update, &ct).is_err());
}

#[test]
fn wrapped_note_key_needs_the_master_key_and_its_note_id() {
    let (_, mk, _) = Vault::create("pw", FAST).unwrap();
    let (_, other, _) = Vault::create("pw", FAST).unwrap();
    let k = NoteKey::generate().unwrap();
    let mut w = k.wrap(&mk, "n1").unwrap();
    assert_eq!(w.unwrap(&mk).unwrap(), k);
    assert!(w.unwrap(&other).is_err());
    w.note_id = "n2".into();
    assert!(w.unwrap(&mk).is_err());
}

fn user() -> Identity {
    let (_, mk, _) = Vault::create("pw", FAST).unwrap();
    Identity::from_master(&mk)
}

#[test]
fn sharing_delivers_the_key_only_to_the_recipient() {
    let (alice, bob, eve) = (user(), user(), user());
    let k = NoteKey::generate().unwrap();
    let env = seal_share(&alice, &bob.public().into(), "n1", &k, b"").unwrap();
    assert_eq!(open_share(&bob, &env, &alice.public()).unwrap(), k);
    assert!(open_share(&eve, &env, &alice.public()).is_err());
    let json = serde_json::to_string(&env).unwrap();
    let back: ShareEnvelope = serde_json::from_str(&json).unwrap();
    assert_eq!(open_share(&bob, &back, &alice.public()).unwrap(), k);
}

#[test]
fn a_server_cannot_forge_or_swap_a_share() {
    let (alice, bob, mallory) = (user(), user(), user());
    let k = NoteKey::generate().unwrap();
    let env = seal_share(&alice, &bob.public().into(), "n1", &k, b"").unwrap();

    // Mallory re-signs Alice's envelope as herself.
    let forged = seal_share(&mallory, &bob.public().into(), "n1", &k, b"").unwrap();
    assert_eq!(
        open_share(&bob, &forged, &alice.public()),
        Err(CryptoError::Signature)
    );

    // Claims Alice sent it, but the signature is Mallory's.
    let mut swapped = forged;
    swapped.sender = alice.public();
    assert_eq!(
        open_share(&bob, &swapped, &alice.public()),
        Err(CryptoError::Signature)
    );

    // Moves Alice's key to another note.
    let mut moved = env.clone();
    moved.note_id = "n2".into();
    assert_eq!(
        open_share(&bob, &moved, &alice.public()),
        Err(CryptoError::Signature)
    );

    // Flips a ciphertext byte.
    let mut flipped = env;
    flipped.sealed[30] ^= 1;
    assert!(open_share(&bob, &flipped, &alice.public()).is_err());
}

#[test]
fn low_order_recipient_key_is_refused() {
    let alice = user();
    let bogus = PublicIdentity {
        x25519: [0; 32],
        ed25519: alice.public().ed25519,
    };
    assert!(
        seal_share(
            &alice,
            &bogus.into(),
            "n",
            &NoteKey::generate().unwrap(),
            b""
        )
        .is_err()
    );
}

#[test]
fn default_kdf_is_strong() {
    let d = KdfParams::default();
    assert!(d.m_kib >= 64 * 1024 && d.t >= 3);
}

#[test]
fn re_signing_someone_elses_envelope_does_not_open() {
    // Mallory takes Alice's envelope to Bob, claims it and re-signs it.
    let (alice, bob, mallory) = (user(), user(), user());
    let k = NoteKey::generate().unwrap();
    let env = seal_share(&alice, &bob.public().into(), "n1", &k, b"").unwrap();
    let mallory_env = seal_share(
        &mallory,
        &bob.public().into(),
        "n1",
        &NoteKey::generate().unwrap(),
        b"",
    )
    .unwrap();
    let mut stolen = env;
    stolen.sender = mallory.public();
    stolen.signature = mallory_env.signature;
    assert!(open_share(&bob, &stolen, &mallory.public()).is_err());
    // Even a valid signature over the stolen envelope would not help: the KEK
    // depends on Alice's static key.
    stolen.signature = Vec::new();
    assert!(open_share(&bob, &stolen, &mallory.public()).is_err());
}

#[test]
fn old_header_is_refused_after_password_change() {
    let (header, mk, _) = Vault::create("old", FAST).unwrap();
    let next = Vault::change_password(&header, &mk, "new", FAST).unwrap();
    assert_eq!(next.generation, header.generation + 1);
    // A server replays the old header; the old password still opens it,
    // but this device has already seen generation 2.
    assert!(Vault::unlock(&header, "old", next.generation).is_err());
    assert_eq!(Vault::unlock(&next, "new", next.generation).unwrap(), mk);
}

#[test]
fn mixing_wraps_between_headers_is_detected() {
    let (a, _, phrase_a) = Vault::create("pw", FAST).unwrap();
    let (b, _, _) = Vault::create("pw", FAST).unwrap();
    let mut mixed = b;
    mixed.recovery_wrap = a.recovery_wrap.clone();
    assert!(Vault::recover(&mixed, &phrase_a, 0).is_err());
    let mut bumped = a;
    bumped.generation += 5;
    assert!(Vault::unlock(&bumped, "pw", 0).is_err());
}

#[test]
fn password_unicode_form_does_not_matter() {
    let nfc = "caf\u{e9}";
    let nfd = "cafe\u{301}";
    let (header, mk, _) = Vault::create(nfc, FAST).unwrap();
    assert_eq!(Vault::unlock(&header, nfd, 0).unwrap(), mk);
}

#[test]
fn hostile_kdf_params_are_capped() {
    let (mut header, _, _) = Vault::create("pw", FAST).unwrap();
    header.kdf.m_kib = 64 * 1024 * 1024;
    assert!(matches!(
        Vault::unlock(&header, "pw", 0),
        Err(CryptoError::Kdf(_))
    ));
}

#[test]
fn a_new_device_finds_and_opens_the_header_with_only_the_phrase() {
    let (header, mk, phrase) = Vault::create("senha-forte", KdfParams::insecure_fast()).unwrap();
    // Device 1 (unlocked) publishes the header sealed under the link secret.
    let link = Vault::link_secret(&header, &mk)
        .unwrap()
        .expect("new vaults have one");
    let blob = link.seal_header(&header).unwrap();
    // The blob holds no readable part of the header.
    let json = serde_json::to_string(&header).unwrap();
    assert!(!String::from_utf8_lossy(&blob).contains(&json[..20]));
    // Device 2 knows only the phrase: same lookup, opens the header.
    let link2 = RecoveryPhrase::parse(phrase.expose())
        .unwrap()
        .link_secret()
        .unwrap();
    assert_eq!(link2.lookup(), link.lookup());
    let got = link2.open_header(&blob).unwrap();
    assert_eq!(got, header);
    assert_eq!(Vault::recover(&got, &phrase, 0).unwrap(), mk);
    // Rotating the phrase changes where the header lives.
    let (next, phrase2) = Vault::rotate_recovery(&header, &mk, "senha-forte").unwrap();
    let link3 = Vault::link_secret(&next, &mk).unwrap().unwrap();
    assert_ne!(link3.lookup(), link.lookup());
    assert_eq!(link3.lookup(), phrase2.link_secret().unwrap().lookup());
    assert!(link3.open_header(&blob).is_err());
}

#[test]
fn headers_without_a_link_still_unlock() {
    let (mut header, mk, _) = Vault::create("senha-forte", KdfParams::insecure_fast()).unwrap();
    // Mimic a header from before device linking: no link field, MAC
    // computed without it (changing the password re-seals the MAC).
    header.link_wrap.clear();
    let v: serde_json::Value = serde_json::to_value(&header).unwrap();
    assert!(v.get("link_wrap").is_none());
    let old =
        Vault::change_password(&header, &mk, "outra-senha", KdfParams::insecure_fast()).unwrap();
    assert!(Vault::unlock(&old, "outra-senha", 0).is_ok());
    assert!(Vault::link_secret(&old, &mk).unwrap().is_none());
    // Tampering with the link wrap is caught by the MAC.
    let (mut h2, mk2, _) = Vault::create("senha-forte", KdfParams::insecure_fast()).unwrap();
    h2.link_wrap[30] ^= 1;
    assert!(Vault::unlock(&h2, "senha-forte", 0).is_err());
    assert!(Vault::link_secret(&h2, &mk2).is_err());
}
