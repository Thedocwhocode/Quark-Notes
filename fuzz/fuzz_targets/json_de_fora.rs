//! Fuzz target: JSON that comes from someone else, read the way the app
//! reads it: a vault header (from the disk or the server), a share
//! envelope (an invitation, classic or hybrid, with or without its hidden
//! part), a key epoch (a key change in a shared note, read from the wire
//! without its note id), an ML-KEM card (someone's post-quantum key) and a
//! recovery phrase typed or pasted in.
//!
//! Rules: nothing panics; a parsed envelope never opens, a parsed epoch
//! never verifies and a parsed card never passes for the owner's, since the
//! input cannot carry the right signatures.
//! Unlocking a parsed header is left to the property tests: a header under
//! the derivation ceiling can still make one unlock take seconds by design,
//! which libFuzzer would report as a timeout, not a fault.
#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use qn_crypto::{
    Identity, KemCard, KeyEpoch, MasterKey, RecoveryPhrase, ShareEnvelope, VaultHeader,
    open_invite, open_share,
};

/// The receiver and the note's owner, made once for every run.
fn people() -> &'static (Identity, Identity) {
    static PEOPLE: OnceLock<(Identity, Identity)> = OnceLock::new();
    PEOPLE.get_or_init(|| {
        let person = || Identity::from_master(&MasterKey::generate().expect("master key"));
        (person(), person())
    })
}

fuzz_target!(|data: &[u8]| {
    let (me, owner) = people();
    let _ = serde_json::from_slice::<VaultHeader>(data);
    if let Ok(e) = serde_json::from_slice::<ShareEnvelope>(data) {
        assert!(open_share(me, &e, &e.sender).is_err());
        assert!(open_share(me, &e, &owner.public()).is_err());
        assert!(open_invite(me, &e, &e.sender).is_err());
    }
    if let Ok(e) = KeyEpoch::from_wire(data, "n1") {
        assert!(e.verify(&owner.public()).is_err());
    }
    if let Ok(c) = serde_json::from_slice::<KemCard>(data) {
        assert!(c.verify(&owner.public()).is_err());
        assert!(c.verify(&me.public()).is_err());
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = RecoveryPhrase::parse(text);
    }
});
