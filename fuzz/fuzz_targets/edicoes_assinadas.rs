//! Fuzz target: the plaintext of a synced edit after it was opened, which
//! another member of a shared note wrote, read by the signature check, and
//! an editor's pass read from its bytes.
//!
//! Rules: nothing panics; no input passes the signature check. The bytes
//! name their own author, so a real attacker can sign as themselves (who
//! may write is checked later, against the note's member list); but the
//! fuzzer cannot produce a valid Ed25519 signature, so an input that comes
//! back as a signed edit means the parser skipped the check.
#![no_main]

use libfuzzer_sys::fuzz_target;
use qn_crypto::{EditorPass, PASS_LEN, SIGNED_MAGIC, Signed, open_signed};
use qn_sync_proto::Fixed;

fuzz_target!(|data: &[u8]| {
    let id = Fixed([3; 16]);
    // Without the magic the bytes may read as an edit from before signing,
    // which is how old history is told apart; never as a signed one.
    if let Ok(Signed::Edit { .. }) = open_signed("n1", 7, &id, data) {
        panic!("bytes with no valid signature passed as a signed edit");
    }
    let mut forged = SIGNED_MAGIC.to_vec();
    forged.extend_from_slice(data);
    assert!(open_signed("n1", 7, &id, &forged).is_err());
    assert!(EditorPass::from_bytes(data).is_err() || data.len() == PASS_LEN);
});
