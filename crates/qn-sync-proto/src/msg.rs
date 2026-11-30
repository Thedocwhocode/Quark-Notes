use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use crate::{AccountId, DocId, Fixed, Salt, UpdateId};

/// Login proof. The identity key certifies a per-device key, and the device
/// key signs this connection's transcript. Losing a device never exposes the
/// identity key, which stays derived from the vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auth {
    pub identity_x25519: Fixed<32>,
    pub identity_ed25519: Fixed<32>,
    pub device: Fixed<32>,
    /// Identity signature over [`crate::device_cert_bytes`].
    pub cert: Fixed<64>,
    pub client_nonce: Fixed<32>,
    /// Device signature over [`crate::auth_transcript`].
    pub signature: Fixed<64>,
}

/// Interest in a document from `since` (exclusive). With `salt`, the
/// document is created for the caller if it does not exist yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sub {
    pub doc: DocId,
    pub salt: Option<Salt>,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMsg {
    /// Allowed before login: fetch the vault header to link a new device.
    FetchHeader {
        lookup: Fixed<32>,
    },
    Auth(Auth),
    /// Store this account's encrypted vault header under `lookup`.
    PutHeader {
        lookup: Fixed<32>,
        blob: ByteBuf,
    },
    Subscribe {
        docs: Vec<Sub>,
    },
    Push {
        doc: DocId,
        update: UpdateId,
        data: ByteBuf,
    },
    /// Owner only: let another account read and write the document.
    Grant {
        doc: DocId,
        member: AccountId,
    },
    Revoke {
        doc: DocId,
        member: AccountId,
    },
    /// Drop a sealed share envelope in another account's inbox.
    SendEnvelope {
        to: AccountId,
        payload: ByteBuf,
    },
    AckEnvelope {
        id: u64,
    },
    Ping,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub seq: u64,
    pub data: ByteBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    BadRequest,
    Unauthenticated,
    AuthFailed,
    Forbidden,
    NotFound,
    TooLarge,
    Unsupported,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMsg {
    Challenge {
        protocol: u16,
        server_name: String,
        nonce: Fixed<32>,
    },
    Header {
        blob: Option<ByteBuf>,
    },
    Welcome {
        account: AccountId,
    },
    /// The server stored the update as `seq`. `duplicate` = it already had it.
    Ack {
        doc: DocId,
        update: UpdateId,
        seq: u64,
        duplicate: bool,
    },
    /// Updates in order. `live` = pushed by someone just now, not catch-up.
    Updates {
        doc: DocId,
        items: Vec<Item>,
        live: bool,
    },
    Subscribed {
        doc: DocId,
        head: u64,
    },
    Granted {
        doc: DocId,
        member: AccountId,
    },
    Revoked {
        doc: DocId,
        member: AccountId,
    },
    /// The envelope was stored for `to`.
    Sent {
        to: AccountId,
    },
    Envelope {
        id: u64,
        from: AccountId,
        payload: ByteBuf,
    },
    Error {
        code: ErrorCode,
        message: String,
        doc: Option<DocId>,
    },
    Pong,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode};

    #[test]
    fn messages_roundtrip_as_compact_cbor() {
        let msgs = vec![
            ClientMsg::Ping,
            ClientMsg::Push {
                doc: Fixed([1; 16]),
                update: Fixed([2; 16]),
                data: ByteBuf::from(vec![9; 100]),
            },
            ClientMsg::Subscribe {
                docs: vec![Sub {
                    doc: Fixed([3; 16]),
                    salt: None,
                    since: 7,
                }],
            },
            ClientMsg::Auth(Auth {
                identity_x25519: Fixed([1; 32]),
                identity_ed25519: Fixed([2; 32]),
                device: Fixed([3; 32]),
                cert: Fixed([4; 64]),
                client_nonce: Fixed([5; 32]),
                signature: Fixed([6; 64]),
            }),
        ];
        for m in msgs {
            let bytes = encode(&m).unwrap();
            assert_eq!(decode::<ClientMsg>(&bytes).unwrap(), m);
        }
        // Byte strings, not integer arrays: 100 bytes of data cost ~100 bytes.
        let push = encode(&ClientMsg::Push {
            doc: Fixed([1; 16]),
            update: Fixed([2; 16]),
            data: ByteBuf::from(vec![9; 100]),
        })
        .unwrap();
        assert!(push.len() < 170, "{}", push.len());
    }

    #[test]
    fn wrong_lengths_and_garbage_are_rejected() {
        // A Push whose doc id is 15 bytes long.
        #[derive(Serialize)]
        enum Bad {
            Push {
                doc: ByteBuf,
                update: ByteBuf,
                data: ByteBuf,
            },
        }
        let bad = encode(&Bad::Push {
            doc: ByteBuf::from(vec![0; 15]),
            update: ByteBuf::from(vec![0; 16]),
            data: ByteBuf::new(),
        })
        .unwrap();
        assert!(decode::<ClientMsg>(&bad).is_err());
        assert!(decode::<ClientMsg>(&[0xff, 0x00, 0x13]).is_err());
        assert!(decode::<ServerMsg>(&[]).is_err());
    }
}
