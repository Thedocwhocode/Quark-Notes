//! Property tests of everything that opens data from outside the device
//! (phase 10, deliverable 5).
//!
//! `ataques.rs` plays out named attacks one by one. This file states rules
//! that must hold for *every* input and lets proptest look for the input
//! that breaks them: hostile bytes from the server, a vault header edited on
//! disk, an envelope changed in transit. When a rule breaks, proptest shrinks
//! the input to the smallest one that still breaks it and keeps it under
//! `proptest-regressions/`, so the failure replays on the next run.
//!
//! Analogy: a lock tested not only with the five picks a locksmith knows,
//! but with thousands of random keys, each a little different from a real
//! one; any key that turns is filed down to its essential shape.
//!
//! The rules come in two kinds:
//!
//! - **never panics**: arbitrary bytes into a parser or an opener give an
//!   error, never a crash (a crash on hostile input is a denial of service);
//! - **every change is caught**: a valid blob with any one change (a flipped
//!   bit, a cut, extra bytes) never opens, unless the change left a value
//!   that is, field for field, the original one.

use proptest::prelude::*;
use qn_crypto::*;
use qn_sync_proto::Fixed;

const FAST: KdfParams = KdfParams::insecure_fast();

/// A fresh identity, as a device makes from its Master Key.
fn person() -> Identity {
    Identity::from_master(&MasterKey::generate().unwrap())
}

/// Byte strings of up to `max` bytes: what a hostile server or file hands
/// over.
fn bytes(max: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..=max)
}

/// One change to a valid blob. Every variant yields bytes different from
/// the input, so "the change was caught" is always the expected outcome.
#[derive(Clone, Debug)]
enum Change {
    /// Flips one bit (position taken modulo the length).
    Flip { at: usize, bit: u8 },
    /// Keeps only the first `n` bytes (modulo the length, so always shorter).
    Cut(usize),
    /// Appends bytes at the end.
    Grow(Vec<u8>),
    /// Inserts one byte anywhere.
    Insert { at: usize, byte: u8 },
}

/// Any of the four changes, with positions spread over the whole blob.
fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        (any::<usize>(), 0u8..8).prop_map(|(at, bit)| Change::Flip { at, bit }),
        any::<usize>().prop_map(Change::Cut),
        proptest::collection::vec(any::<u8>(), 1..=16).prop_map(Change::Grow),
        (any::<usize>(), any::<u8>()).prop_map(|(at, byte)| Change::Insert { at, byte }),
    ]
}

/// Applies `change` to a copy of `good` (which must not be empty).
fn apply(good: &[u8], change: &Change) -> Vec<u8> {
    let mut out = good.to_vec();
    match change {
        Change::Flip { at, bit } => {
            let i = at % out.len();
            out[i] ^= 1 << bit;
        }
        Change::Cut(n) => out.truncate(n % out.len()),
        Change::Grow(extra) => out.extend_from_slice(extra),
        Change::Insert { at, byte } => out.insert(at % (out.len() + 1), *byte),
    }
    out
}

proptest! {
    // ---------------------------------------------------------- padding

    /// Padding then unpadding gives back exactly what went in, for any
    /// content and any ceiling; the padded size never passes the ceiling
    /// when the content with its marker fits under it.
    #[test]
    fn padding_round_trips(plain in bytes(20_000), room in 0usize..40_000) {
        let ceiling = plain.len() + room;
        let padded = pad(&plain, ceiling);
        prop_assert!(padded.len() > plain.len());
        if plain.len() < ceiling {
            prop_assert!(padded.len() <= ceiling);
        }
        prop_assert_eq!(unpad(padded).unwrap(), plain);
    }

    /// The padded size is never smaller than the content, never shrinks as
    /// the content grows, and above 4 KiB wastes at most the 12% that
    /// `docs/METADADOS.md` promises.
    #[test]
    fn padded_sizes_grow_with_the_content_and_waste_little(n in 1usize..(64 << 20)) {
        let p = padded_len(n);
        prop_assert!(p >= n);
        prop_assert!(p >= PAD_FLOOR);
        prop_assert!(padded_len(n + 1) >= p);
        if n > 4096 {
            prop_assert!((p - n) * 100 <= n * 12, "{} -> {}", n, p);
        }
    }

    /// Unpadding arbitrary bytes never panics, and what it returns is a
    /// prefix of its input.
    #[test]
    fn unpadding_arbitrary_bytes_never_panics(junk in bytes(2_000)) {
        if let Ok(plain) = unpad(junk.clone()) {
            prop_assert!(junk.starts_with(&plain));
        }
    }

    // ------------------------------------------------------------- AEAD

    /// Any change to a sealed blob is caught by the tag.
    #[test]
    fn any_change_to_a_sealed_blob_is_caught(plain in bytes(600), change in change()) {
        let key = Key32::random().unwrap();
        let sealed = seal(&key, b"ctx", &plain).unwrap();
        let bad = apply(&sealed, &change);
        prop_assert_eq!(open(&key, b"ctx", &bad), Err(CryptoError::Decrypt));
    }

    // ------------------------------------------------------------- sync

    /// Arbitrary bytes never open as an edit, the manifest, a note's
    /// content, a vault header from the server, a wrapped key or an older
    /// key; splitting them never panics. (This replaces the random loop
    /// that used to live in `ataques.rs`, now with shrinking.)
    #[test]
    fn arbitrary_bytes_never_open(junk in bytes(1_200), version in 0u32..4) {
        let key = Key32::random().unwrap();
        let mk = MasterKey::generate().unwrap();
        let note = NoteKey::generate().unwrap().rotate().unwrap();
        let (_, _, phrase) = Vault::create("pw", FAST).unwrap();
        let link = phrase.link_secret().unwrap();
        prop_assert!(open(&key, b"", &junk).is_err());
        let _ = split_update(&junk);
        let _ = split_piece(&junk);
        prop_assert!(note.open_update("n", &junk).is_err());
        prop_assert!(mk.manifest_key().open(&junk).is_err());
        prop_assert!(link.open_header(&junk).is_err());
        prop_assert!(note.decrypt("n", ContentKind::Meta, &junk).is_err());
        prop_assert!(note.open_older("n", version, &junk).is_err());
        let wrapped = WrappedNoteKey { note_id: "n".into(), version: 1, sealed: junk.clone() };
        prop_assert!(wrapped.unwrap(&mk).is_err());
        prop_assert!(EditorPass::from_bytes(&junk).is_err() || junk.len() == PASS_LEN);
        let _ = RecoveryPhrase::parse(&String::from_utf8_lossy(&junk));
        // In the rare case the bytes parse as JSON, the result still never
        // unlocks, opens or verifies.
        if let Ok(h) = serde_json::from_slice::<VaultHeader>(&junk) {
            prop_assert!(Vault::unlock(&h, "pw", 0).is_err());
        }
        let (me, owner) = (person(), person());
        if let Ok(e) = serde_json::from_slice::<ShareEnvelope>(&junk) {
            prop_assert!(open_share(&me, &e, &e.sender.clone()).is_err());
            prop_assert!(open_invite(&me, &e, &e.sender.clone()).is_err());
        }
        if let Ok(e) = serde_json::from_slice::<KeyEpoch>(&junk) {
            prop_assert!(e.verify(&owner.public()).is_err());
        }
    }

    /// Any change to a sealed edit, manifest or note content is caught, and
    /// none of them opens as another note.
    #[test]
    fn any_change_to_synced_data_is_caught(data in bytes(5_000), change in change()) {
        let note = NoteKey::generate().unwrap();
        let mk = MasterKey::generate().unwrap();
        let id = Fixed([7; 16]);

        let update = note.seal_update("n1", &id, &data).unwrap();
        prop_assert_eq!(&note.open_update("n1", &update).unwrap(), &data);
        prop_assert!(note.open_update("n2", &update).is_err());
        prop_assert!(note.open_update("n1", &apply(&update, &change)).is_err());

        let manifest = mk.manifest_key().seal(&id, &data).unwrap();
        prop_assert!(mk.manifest_key().open(&apply(&manifest, &change)).is_err());

        let content = note.encrypt("n1", ContentKind::Update, &data).unwrap();
        prop_assert!(note.decrypt("n1", ContentKind::Update, &apply(&content, &change)).is_err());
        prop_assert!(note.decrypt("n1", ContentKind::Meta, &content).is_err());
    }

    /// Any change to any piece of a file is caught, and pieces never move
    /// between files or positions.
    #[test]
    fn any_change_to_a_file_piece_is_caught(
        file in bytes(3 * 1024),
        which in any::<usize>(),
        change in change(),
    ) {
        let key = AssetKey::generate().unwrap();
        let pieces = key.seal_file("a1", &file).unwrap();
        prop_assert_eq!(key.open_file("a1", &pieces).unwrap(), file);
        prop_assert!(key.open_file("a2", &pieces).is_err());
        let mut bad = pieces;
        let i = which % bad.len();
        bad[i] = apply(&bad[i], &change);
        prop_assert!(key.open_file("a1", &bad).is_err());
    }

    // -------------------------------------------------------- envelopes

    /// A share envelope changed anywhere in its JSON either stops parsing,
    /// parses back to the very same envelope, or fails to open. Nothing in
    /// between: no changed field ever opens. Run on classic envelopes and on
    /// hybrid ones (X25519 + ML-KEM-1024), where a change to the suite, the
    /// ML-KEM key digest or the ciphertext must not open either; and on
    /// invites whose note id and context are hidden (entrega 8b2), where a
    /// change to the hidden part must not open nor name another note.
    #[test]
    fn a_changed_share_envelope_never_opens(
        change in change(),
        context in bytes(64),
        hybrid in any::<bool>(),
        invite in any::<bool>(),
    ) {
        let (sender, me) = (person(), person());
        let key = NoteKey::generate().unwrap();
        let to = if hybrid {
            me.kem_card().unwrap().verify(&me.public()).unwrap()
        } else {
            me.public().into()
        };
        let env = if invite {
            let inside = InviteInside {
                note_id: "nota",
                context: &context,
            };
            seal_invite(&sender, &to, &key, inside).unwrap()
        } else {
            seal_share(&sender, &to, "nota", &key, &context).unwrap()
        };
        let json = serde_json::to_vec(&env).unwrap();
        let bad = apply(&json, &change);
        if let Ok(parsed) = serde_json::from_slice::<ShareEnvelope>(&bad) {
            // An invite opens only through open_invite, which also gives
            // back the note and the context it hid. It is checked as a
            // reader who knows the sender's ML-DSA key from their card does,
            // so its ML-DSA signature counts too. An envelope sealed for an
            // epoch carries no ML-DSA signature of its own (the epoch's
            // covers it), so it is checked with the identity alone.
            let (id, dsa) = (sender.public(), sender.dsa_key());
            let opened = if invite {
                open_invite(&me, &parsed, Signatory::hybrid(&id, &dsa)).map(|o| {
                    assert_eq!((o.note_id.as_str(), o.context.as_slice()), ("nota", context.as_slice()));
                    o.key
                })
            } else {
                open_share(&me, &parsed, &sender.public())
            };
            if parsed == env {
                prop_assert_eq!(opened.unwrap(), key);
            } else {
                prop_assert!(opened.is_err(), "a changed envelope opened: {:?}", parsed);
            }
        }
    }

    /// A key epoch changed anywhere in its JSON is refused by the owner's
    /// signature unless it parses back to the original epoch.
    #[test]
    fn a_changed_key_epoch_is_refused(change in change()) {
        let (owner, member) = (person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let to = [owner.public(), member.public()].map(Recipient::from);
        let epoch = KeyEpoch::create(&owner, "n1", &old, &new, &to).unwrap();
        let json = serde_json::to_vec(&epoch).unwrap();
        let bad = apply(&json, &change);
        if let Ok(parsed) = serde_json::from_slice::<KeyEpoch>(&bad) {
            // Checked as a member who knows the owner's ML-DSA key from
            // their card, so both signatures count.
            let (id, dsa) = (owner.public(), owner.dsa_key());
            let verified = parsed.verify(Signatory::hybrid(&id, &dsa));
            if serde_json::to_vec(&parsed).unwrap() == json {
                prop_assert!(verified.is_ok());
            } else {
                prop_assert!(verified.is_err());
            }
        }
    }

    /// Bytes behind the signed-edit magic never open, and one flipped bit
    /// after the magic is always caught, with or without an editor's pass.
    /// (Moved here from the random loop in `ataques.rs`.)
    #[test]
    fn signed_edits_fail_closed(junk in bytes(400), at in any::<usize>(), bit in 0u8..8) {
        let (owner, editor) = (person(), person());
        let id = Fixed([3; 16]);
        let pass = EditorPass::issue(&owner, "n1", 7, &editor.public());
        let with_pass = sign_edit(&editor, "n1", 7, &id, Some(&pass), b"loro-update-bytes");
        let without = sign_edit(&owner, "n1", 7, &id, None, b"loro-update-bytes");
        let mut forged = SIGNED_MAGIC.to_vec();
        forged.extend_from_slice(&junk);
        prop_assert!(open_signed("n1", 7, &id, &forged).is_err());
        for good in [&with_pass, &without] {
            let mut bad = good.clone();
            let i = SIGNED_MAGIC.len() + at % (bad.len() - SIGNED_MAGIC.len());
            bad[i] ^= 1 << bit;
            prop_assert!(open_signed("n1", 7, &id, &bad).is_err());
        }
    }

    /// The same for a hybrid edit (ML-DSA part c3) carrying a hybrid pass:
    /// one flipped bit after the magic is always caught, by `open_signed`
    /// or else by one of the two ML-DSA checks it leaves to the caller (the
    /// editor's signature on the edit, the owner's on the pass).
    #[test]
    fn hybrid_edits_fail_closed(at in any::<usize>(), bit in 0u8..8) {
        let (owner, editor) = (person(), person());
        let id = Fixed([3; 16]);
        let pass =
            EditorPass::issue_hybrid(&owner, "n1", 7, &editor.public(), Some(&editor.dsa_key()))
                .unwrap();
        let good =
            sign_edit_hybrid(&editor, "n1", 7, &id, Some(&pass), b"loro-update-bytes").unwrap();
        let mut bad = good;
        let i = SIGNED_MAGIC.len() + at % (bad.len() - SIGNED_MAGIC.len());
        bad[i] ^= 1 << bit;
        let caught = match open_signed("n1", 7, &id, &bad) {
            Err(_) => true,
            Ok(Signed::Edit { pass: Some(p), pq: Some(pq), .. }) => {
                pq.verify(&editor.dsa_key()).is_err()
                    || p.verify_pq("n1", 7, &editor.public(), &owner.dsa_key()).is_err()
            }
            Ok(_) => false,
        };
        prop_assert!(caught, "bit {bit} at {i} slipped through");
    }

    // ------------------------------------------------------ vault header

    /// A vault header changed anywhere in its JSON (on disk or by the
    /// server) never unlocks, with the password or the phrase, unless it
    /// parses back to the original header.
    #[test]
    fn a_changed_vault_header_never_unlocks(change in change()) {
        let (header, _, phrase) = Vault::create("pw", FAST).unwrap();
        let json = serde_json::to_vec(&header).unwrap();
        let bad = apply(&json, &change);
        if let Ok(parsed) = serde_json::from_slice::<VaultHeader>(&bad) {
            let by_password = Vault::unlock(&parsed, "pw", 0);
            let by_phrase = Vault::recover(&parsed, &phrase, 0);
            if parsed == header {
                prop_assert!(by_password.is_ok() && by_phrase.is_ok());
            } else {
                prop_assert!(by_password.is_err(), "changed header unlocked: {:?}", parsed);
                prop_assert!(by_phrase.is_err(), "changed header recovered: {:?}", parsed);
            }
        }
    }

    /// Key-derivation settings above the ceiling are refused before any
    /// work, so a forged header cannot make the device allocate gigabytes
    /// or spin for minutes. Each field is pushed over on its own.
    #[test]
    fn derivation_settings_above_the_ceiling_are_refused(
        field in 0usize..3,
        over in 1u32..=u32::MAX / 2,
    ) {
        let (mut header, _, _) = Vault::create("pw", FAST).unwrap();
        // The ceiling (`KdfParams::MAX`): 1 GiB, 16 passes, 8 lanes.
        match field {
            0 => header.kdf.m_kib = 1024 * 1024 + over,
            1 => header.kdf.t = 16u32.saturating_add(over),
            _ => header.kdf.p = 8u32.saturating_add(over),
        }
        let started = std::time::Instant::now();
        prop_assert!(Vault::unlock(&header, "pw", 0).is_err());
        prop_assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
