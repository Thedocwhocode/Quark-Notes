//! Property tests of the sync wire format (phase 10, deliverable 5).
//!
//! Every frame a device or the server receives is decoded here before
//! anything else looks at it, so this is the first wall a hostile peer
//! hits. The rules:
//!
//! - any message survives encode then decode unchanged;
//! - a frame changed anywhere (a flipped bit, a cut, extra bytes) never
//!   panics the decoder, and whatever it decodes to encodes and decodes
//!   back to itself (no half-read state);
//! - a frame that *declares* a huge length or deep nesting in a few bytes
//!   is refused without allocating that length or blowing the stack;
//! - the two helpers that read versions out of sealed data never panic.
//!
//! Analogy: the post office's scanner. Whatever is pushed through the slot
//! (a real letter, a torn one, a parcel labelled "contains 10 tonnes") is
//! either read or rejected at the slot; the label never makes the office
//! clear a warehouse for it.

use proptest::prelude::*;
use qn_sync_proto::*;
use serde_bytes::ByteBuf;

/// Byte strings of up to `max` bytes.
fn bytes(max: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..=max)
}

/// A random 16-byte id (document, account, update or salt).
fn id16() -> impl Strategy<Value = Fixed<16>> {
    any::<[u8; 16]>().prop_map(Fixed)
}

/// A sample of client messages with arbitrary contents: one of each shape
/// that carries data (byte strings, optional fields, lists, fixed keys).
fn client_msg() -> impl Strategy<Value = ClientMsg> {
    prop_oneof![
        (id16(), id16(), bytes(300), 0u8..3).prop_map(|(doc, update, data, k)| {
            ClientMsg::Push {
                doc,
                update,
                data: ByteBuf::from(data),
                kind: [ItemKind::Data, ItemKind::KeyEpoch, ItemKind::Base][k as usize],
            }
        }),
        proptest::collection::vec(
            (id16(), proptest::option::of(id16()), any::<u64>(), 0u8..3),
            0..5
        )
        .prop_map(|subs| ClientMsg::Subscribe {
            docs: subs
                .into_iter()
                .map(|(doc, salt, since, i)| Sub {
                    doc,
                    salt,
                    since,
                    intent: [SubIntent::Plain, SubIntent::Upload, SubIntent::Follow][i as usize],
                })
                .collect(),
        }),
        (id16(), any::<u64>())
            .prop_map(|(doc, reaped_seen)| ClientMsg::Settle { doc, reaped_seen }),
        (any::<[u8; 32]>(), bytes(300), any::<u64>()).prop_map(|(lookup, blob, generation)| {
            ClientMsg::PutHeader {
                lookup: Fixed(lookup),
                blob: ByteBuf::from(blob),
                generation,
            }
        }),
        (
            id16(),
            bytes(300),
            any::<u64>(),
            proptest::option::of(id16()),
            proptest::option::of(any::<u32>())
        )
            .prop_map(|(to, payload, nonce, doc, key_version)| {
                ClientMsg::SendEnvelope {
                    to,
                    payload: ByteBuf::from(payload),
                    nonce,
                    doc,
                    key_version,
                }
            }),
        (id16(), any::<u64>(), id16(), bytes(300)).prop_map(|(doc, covers, update, data)| {
            ClientMsg::Compact {
                doc,
                covers,
                update,
                data: ByteBuf::from(data),
            }
        }),
        (
            id16(),
            id16(),
            any::<bool>(),
            proptest::option::of(any::<u32>()),
            any::<u64>()
        )
            .prop_map(
                |(doc, member, reader, key_version, nonce)| ClientMsg::Grant {
                    doc,
                    member,
                    role: if reader { Role::Reader } else { Role::Editor },
                    key_version,
                    nonce,
                }
            ),
        (any::<[u8; 64]>(), bytes(300)).prop_map(|(s, pq)| ClientMsg::CloseAccount {
            signature: Fixed(s),
            pq_signature: ByteBuf::from(pq),
        }),
        // The ML-DSA-87 fields of protocol 9 (a signature is 4627 bytes).
        (any::<[u8; 32]>(), any::<[u8; 64]>(), bytes(5000)).prop_map(|(d, s, pq)| {
            ClientMsg::RevokeDevice {
                device: Fixed(d),
                signature: Fixed(s),
                pq_signature: ByteBuf::from(pq),
            }
        }),
        (
            any::<[u8; 32]>(),
            any::<[u8; 64]>(),
            any::<[u8; 32]>(),
            bytes(5000)
        )
            .prop_map(|(k, s, n, pq)| ClientMsg::Auth(Auth {
                identity_x25519: Fixed(k),
                identity_ed25519: Fixed(n),
                device: Fixed(k),
                cert: Fixed(s),
                client_nonce: Fixed(n),
                signature: Fixed(s),
                cert_pq: ByteBuf::from(pq),
            })),
        // The deletion receipt of protocol 12, when there is one.
        (id16(), proptest::option::of(bytes(128))).prop_map(|(doc, r)| ClientMsg::DeleteDoc {
            doc,
            receipt: r.map(ByteBuf::from),
        }),
        Just(ClientMsg::Ping),
    ]
}

/// A sample of server messages with arbitrary contents.
fn server_msg() -> impl Strategy<Value = ServerMsg> {
    prop_oneof![
        (
            id16(),
            proptest::collection::vec((any::<u64>(), bytes(200)), 0..4),
            any::<bool>()
        )
            .prop_map(|(doc, items, live)| ServerMsg::Updates {
                doc,
                items: items
                    .into_iter()
                    .map(|(seq, data)| Item {
                        seq,
                        data: ByteBuf::from(data),
                        kind: ItemKind::Data,
                    })
                    .collect(),
                live,
            }),
        proptest::option::of(bytes(300)).prop_map(|blob| ServerMsg::Header {
            blob: blob.map(ByteBuf::from)
        }),
        (any::<u64>(), id16(), bytes(300)).prop_map(|(id, from, payload)| {
            ServerMsg::Envelope {
                id,
                from,
                payload: ByteBuf::from(payload),
            }
        }),
        (".{0,40}", proptest::option::of(id16())).prop_map(|(message, doc)| ServerMsg::Error {
            code: ErrorCode::Forbidden,
            message,
            doc,
        }),
        (any::<u16>(), ".{0,40}", any::<[u8; 32]>()).prop_map(|(protocol, server_name, n)| {
            ServerMsg::Challenge {
                protocol,
                server_name,
                nonce: Fixed(n),
            }
        }),
        Just(ServerMsg::AccountClosed),
        (id16(), proptest::option::of(bytes(128))).prop_map(|(doc, r)| ServerMsg::Deleted {
            doc,
            receipt: r.map(ByteBuf::from),
        }),
    ]
}

/// An encoded frame of a client or a server message.
fn frame() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        client_msg().prop_map(|m| encode(&m).unwrap()),
        server_msg().prop_map(|m| encode(&m).unwrap()),
    ]
}

/// One change to a frame (positions taken modulo its length).
fn change(frame: &[u8], kind: u8, at: usize, value: u8, extra: &[u8]) -> Vec<u8> {
    let mut out = frame.to_vec();
    match kind % 4 {
        0 => {
            let i = at % out.len();
            out[i] ^= 1 << (value % 8);
        }
        1 => out.truncate(at % out.len()),
        2 => out.extend_from_slice(extra),
        _ => out.insert(at % (out.len() + 1), value),
    }
    out
}

/// Decodes `frame` as `T`; if it decodes, the result must round-trip.
fn decodes_cleanly<T>(frame: &[u8]) -> Result<(), TestCaseError>
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    if let Ok(msg) = decode::<T>(frame) {
        let again = encode(&msg).unwrap();
        prop_assert_eq!(decode::<T>(&again).unwrap(), msg);
    }
    Ok(())
}

proptest! {
    /// Any client message comes back unchanged from encode then decode.
    #[test]
    fn client_messages_round_trip(msg in client_msg()) {
        prop_assert_eq!(decode::<ClientMsg>(&encode(&msg).unwrap()).unwrap(), msg);
    }

    /// Any server message comes back unchanged from encode then decode.
    #[test]
    fn server_messages_round_trip(msg in server_msg()) {
        prop_assert_eq!(decode::<ServerMsg>(&encode(&msg).unwrap()).unwrap(), msg);
    }

    /// A real frame, from either side, changed anywhere never panics
    /// either side's decoder.
    #[test]
    fn changed_frames_decode_cleanly(
        frame in frame(),
        kind in any::<u8>(),
        at in any::<usize>(),
        value in any::<u8>(),
        extra in bytes(16),
    ) {
        let bad = change(&frame, kind, at, value, &extra);
        decodes_cleanly::<ClientMsg>(&bad)?;
        decodes_cleanly::<ServerMsg>(&bad)?;
    }

    /// Arbitrary bytes never panic the decoder.
    #[test]
    fn arbitrary_frames_decode_cleanly(junk in bytes(600)) {
        decodes_cleanly::<ClientMsg>(&junk)?;
        decodes_cleanly::<ServerMsg>(&junk)?;
    }

    /// A frame that announces a huge byte string, text or list in its first
    /// bytes, inside a real message, is refused without trying to allocate
    /// what it announces (an allocation that size would abort the process).
    #[test]
    fn announced_lengths_are_not_trusted(
        major in prop_oneof![Just(0x40u8), Just(0x60u8), Just(0x80u8), Just(0xa0u8)],
        len in (1u64 << 32)..u64::MAX,
        tail in bytes(32),
    ) {
        // A Push whose `data` field is replaced by the hostile header.
        let push = ClientMsg::Push {
            doc: Fixed([1; 16]),
            update: Fixed([2; 16]),
            data: ByteBuf::from(vec![0xAA; 8]),
            kind: ItemKind::Data,
        };
        let frame = encode(&push).unwrap();
        let at = frame.windows(9).position(|w| w == [0x48, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA]).unwrap();
        let mut bad = frame[..at].to_vec();
        bad.push(major | 27);
        bad.extend_from_slice(&len.to_be_bytes());
        bad.extend_from_slice(&tail);
        prop_assert!(decode::<ClientMsg>(&bad).is_err());
        prop_assert!(decode::<ServerMsg>(&bad).is_err());
    }

    /// The two helpers that read a key version out of sealed data, in clear
    /// on the server, never panic on any bytes.
    #[test]
    fn version_readers_never_panic(junk in bytes(300)) {
        let v = sealed_key_version(&junk);
        prop_assert_eq!(v.is_some(), junk.len() >= 4);
        let _ = key_epoch_version(&junk);
    }
}

/// Adds an unknown field `zz` holding `value` to an encoded struct variant
/// (`{"Variant": {fields}}`). Serde skips unknown fields by reading them in
/// full, so the decoder walks `value` before it can accept the message.
fn with_unknown_field(frame: &[u8], value: &[u8]) -> Vec<u8> {
    assert_eq!(frame[0], 0xa1, "a one-entry map: the variant");
    let name_len = usize::from(frame[1] & 0x1f);
    let fields_at = 2 + name_len;
    let fields = frame[fields_at];
    assert_eq!(fields & 0xe0, 0xa0, "the variant's fields are a small map");
    let mut out = frame[..fields_at].to_vec();
    out.push(fields + 1);
    out.extend_from_slice(&[0x62, b'z', b'z']);
    out.extend_from_slice(value);
    out.extend_from_slice(&frame[fields_at + 1..]);
    out
}

/// A field that nests lists or maps thousands deep, inside a message the
/// decoder otherwise accepts, is refused by the decoder's depth limit
/// instead of overflowing the stack. The shallow control shows the field
/// really is read and skipped, so the refusal comes from depth alone.
#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
    let push = ClientMsg::Push {
        doc: Fixed([1; 16]),
        update: Fixed([2; 16]),
        data: ByteBuf::from(vec![7; 8]),
        kind: ItemKind::Data,
    };
    let envelope = ServerMsg::Envelope {
        id: 9,
        from: Fixed([3; 16]),
        payload: ByteBuf::from(vec![7; 8]),
    };
    let (client, server) = (encode(&push).unwrap(), encode(&envelope).unwrap());
    // One level of nesting: a one-item list, or a one-entry map whose key
    // is 0 and whose value is the next level.
    for level in [&[0x81u8][..], &[0xa1, 0x00]] {
        // Ten levels, closed by a plain 0.
        let mut shallow = level.repeat(10);
        shallow.push(0);
        let client_ok = decode::<ClientMsg>(&with_unknown_field(&client, &shallow));
        assert_eq!(client_ok.unwrap(), push);
        let server_ok = decode::<ServerMsg>(&with_unknown_field(&server, &shallow));
        assert_eq!(server_ok.unwrap(), envelope);

        // Closed too, so a well-formed message is refused for its depth
        // alone and not because the rest of the frame was swallowed.
        let mut deep = level.repeat(100_000);
        deep.push(0);
        assert!(decode::<ClientMsg>(&with_unknown_field(&client, &deep)).is_err());
        assert!(decode::<ServerMsg>(&with_unknown_field(&server, &deep)).is_err());
    }
}

/// A frame over the size limit is refused before it is parsed.
#[test]
fn oversized_frames_are_refused_before_parsing() {
    let frame = vec![0u8; MAX_FRAME + 1];
    assert!(matches!(
        decode::<ClientMsg>(&frame),
        Err(ProtoError::TooLarge)
    ));
}
