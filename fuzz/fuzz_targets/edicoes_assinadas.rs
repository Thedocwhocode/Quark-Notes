//! Fuzz target: the plaintext of a synced edit after it was opened, which
//! another member of a shared note wrote, read by the signature check, and
//! an editor's pass read from its bytes and checked against the owner's
//! signature. Both kinds: classic, and hybrid (ML-DSA part c3), whose
//! ML-DSA signatures are the caller's to check but whose Ed25519 one is
//! checked here all the same.
//!
//! Rules: nothing panics; no input passes the signature check. The bytes
//! name their own author, so a real attacker can sign as themselves (who
//! may write is checked later, against the note's member list); but the
//! fuzzer cannot produce a valid Ed25519 signature, so an input that comes
//! back as a signed edit, or a pass that verifies, means a check was
//! skipped.
#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use qn_crypto::{
    DSA_SIG_LEN, EditorPass, Identity, MAX_PASS_LEN, MasterKey, PASS_LEN, PublicIdentity,
    SIGNED_MAGIC, Signed, open_signed,
};
use qn_sync_proto::Fixed;

/// The editor every pass is checked for, made once. It is random per run,
/// so no seed pass (issued by the seed generator to its own editor) can be
/// a valid pass for it.
fn editor() -> &'static PublicIdentity {
    static EDITOR: OnceLock<PublicIdentity> = OnceLock::new();
    EDITOR
        .get_or_init(|| Identity::from_master(&MasterKey::generate().expect("master key")).public())
}

fuzz_target!(|data: &[u8]| {
    // A different update id from the seeds' ([5; 16]) on purpose: the
    // seeds' real signatures cover their own id, so here they walk the
    // parser up to the signature check and are refused there.
    let id = Fixed([3; 16]);
    // Without the magic the bytes may read as an edit from before signing,
    // which is how old history is told apart; never as a signed one.
    if let Ok(Signed::Edit { .. }) = open_signed("n1", 7, &id, data) {
        panic!("bytes with no valid signature passed as a signed edit");
    }
    let mut forged = SIGNED_MAGIC.to_vec();
    forged.extend_from_slice(data);
    assert!(open_signed("n1", 7, &id, &forged).is_err());
    // The three lengths a pass may have: classic, hybrid without the
    // editor's ML-DSA key, hybrid with it.
    let lengths = [PASS_LEN, PASS_LEN + 1 + DSA_SIG_LEN, MAX_PASS_LEN];
    match EditorPass::from_bytes(data) {
        Ok(pass) => {
            assert!(lengths.contains(&data.len()));
            assert!(pass.verify("n1", 7, editor()).is_err());
        }
        Err(_) => assert_ne!(data.len(), PASS_LEN),
    }
});
