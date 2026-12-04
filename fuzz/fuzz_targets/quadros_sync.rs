//! Fuzz target: bytes as they arrive from the Sync connection, read by both
//! sides' decoders and by the two helpers the server uses to read a key
//! version in clear.
//!
//! Rules: nothing panics, aborts or allocates what a hostile length asks
//! for; a frame that decodes encodes back to a frame that decodes to the
//! same message.
#![no_main]

use libfuzzer_sys::fuzz_target;
use qn_sync_proto::{ClientMsg, ServerMsg, decode, encode, key_epoch_version, sealed_key_version};

/// Decodes `frame` as `T` and, when it decodes, checks it round-trips.
fn round_trips<T>(frame: &[u8])
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    if let Ok(msg) = decode::<T>(frame) {
        let again = encode(&msg).expect("a decoded message encodes");
        assert_eq!(decode::<T>(&again).expect("its encoding decodes"), msg);
    }
}

fuzz_target!(|data: &[u8]| {
    round_trips::<ClientMsg>(data);
    round_trips::<ServerMsg>(data);
    assert_eq!(sealed_key_version(data).is_some(), data.len() >= 4);
    let _ = key_epoch_version(data);
});
