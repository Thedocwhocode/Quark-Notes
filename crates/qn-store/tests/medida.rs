//! The hand-run measurement's switch: a choice is either in place before
//! the first store opens, or refused. Its own test binary, since the switch
//! is one for the whole process.
#![cfg(feature = "medida")]

use qn_crypto::Key32;
use qn_store::{Store, para_medir};

#[test]
fn a_choice_holds_for_every_store_and_cannot_change_once_one_opened() {
    para_medir(false, 64).unwrap();
    assert!(para_medir(true, 512).is_err(), "a second choice went in");
    let key = Key32::from_bytes(qn_crypto::random_bytes().unwrap());
    let store = Store::open_in_memory(&key).unwrap();
    store.set_meta("k", b"v").unwrap();
    assert!(
        para_medir(false, 64).is_err(),
        "a choice went in after a store opened"
    );
}
