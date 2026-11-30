//! End-to-end properties of the key hierarchy. Each test states one promise
//! the product makes to the user.

use qn_crypto::*;

const FAST: KdfParams = KdfParams::insecure_fast();

#[test]
fn password_unlocks_and_wrong_password_does_not() {
    let (header, mk, _phrase) = Vault::create("correct horse", FAST).unwrap();
    assert_eq!(Vault::unlock(&header, "correct horse").unwrap(), mk);
    assert_eq!(
        Vault::unlock(&header, "wrong horse"),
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
    assert_eq!(Vault::recover(&header, &parsed).unwrap(), mk);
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
        assert!(Vault::recover(&header, &p).is_err());
    }
}

#[test]
fn changing_password_keeps_master_key() {
    let (header, mk, phrase) = Vault::create("old", FAST).unwrap();
    let next = Vault::change_password(&header, &mk, "new", FAST).unwrap();
    assert_eq!(Vault::unlock(&next, "new").unwrap(), mk);
    assert!(Vault::unlock(&next, "old").is_err());
    assert_eq!(Vault::recover(&next, &phrase).unwrap(), mk);
}

#[test]
fn rotating_recovery_revokes_the_old_phrase() {
    let (header, mk, old) = Vault::create("pw", FAST).unwrap();
    let (next, new) = Vault::rotate_recovery(&header, &mk).unwrap();
    assert_eq!(Vault::recover(&next, &new).unwrap(), mk);
    assert!(Vault::recover(&next, &old).is_err());
}

#[test]
fn weakening_kdf_params_in_the_header_breaks_unlock() {
    let (mut header, _, _) = Vault::create("pw", FAST).unwrap();
    header.kdf.t += 1;
    assert_eq!(Vault::unlock(&header, "pw"), Err(CryptoError::Decrypt));
}

#[test]
fn header_survives_json_and_holds_no_secret() {
    let (header, mk, phrase) = Vault::create("pw", FAST).unwrap();
    let json = serde_json::to_string(&header).unwrap();
    let back: VaultHeader = serde_json::from_str(&json).unwrap();
    assert_eq!(back, header);
    assert_eq!(Vault::unlock(&back, "pw").unwrap(), mk);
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
    assert_eq!(fp.len(), 23);
    assert_eq!(fp.split(' ').count(), 4);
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
    let env = seal_share(&alice, &bob.public(), "n1", &k).unwrap();
    assert_eq!(open_share(&bob, &env, Some(&alice.public())).unwrap(), k);
    assert!(open_share(&eve, &env, None).is_err());
    let json = serde_json::to_string(&env).unwrap();
    let back: ShareEnvelope = serde_json::from_str(&json).unwrap();
    assert_eq!(open_share(&bob, &back, None).unwrap(), k);
}

#[test]
fn a_server_cannot_forge_or_swap_a_share() {
    let (alice, bob, mallory) = (user(), user(), user());
    let k = NoteKey::generate().unwrap();
    let env = seal_share(&alice, &bob.public(), "n1", &k).unwrap();

    // Mallory re-signs Alice's envelope as herself.
    let forged = seal_share(&mallory, &bob.public(), "n1", &k).unwrap();
    assert_eq!(
        open_share(&bob, &forged, Some(&alice.public())),
        Err(CryptoError::Signature)
    );

    // Claims Alice sent it, but the signature is Mallory's.
    let mut swapped = forged.clone();
    swapped.sender = alice.public();
    assert_eq!(
        open_share(&bob, &swapped, None),
        Err(CryptoError::Signature)
    );

    // Moves Alice's key to another note.
    let mut moved = env.clone();
    moved.note_id = "n2".into();
    assert_eq!(open_share(&bob, &moved, None), Err(CryptoError::Signature));

    // Flips a ciphertext byte.
    let mut flipped = env.clone();
    flipped.sealed[30] ^= 1;
    assert!(open_share(&bob, &flipped, None).is_err());
}

#[test]
fn low_order_recipient_key_is_refused() {
    let alice = user();
    let bogus = PublicIdentity {
        x25519: [0; 32],
        ed25519: alice.public().ed25519,
    };
    assert!(seal_share(&alice, &bogus, "n", &NoteKey::generate().unwrap()).is_err());
}

#[test]
fn default_kdf_is_strong() {
    let d = KdfParams::default();
    assert!(d.m_kib >= 64 * 1024 && d.t >= 3);
}
