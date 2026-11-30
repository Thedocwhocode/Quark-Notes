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
    /// `generation` is the header's own counter, in clear: the server refuses
    /// one lower than it holds, so a stolen device cannot roll it back.
    PutHeader {
        lookup: Fixed<32>,
        blob: ByteBuf,
        #[serde(default)]
        generation: u64,
    },
    Subscribe {
        docs: Vec<Sub>,
    },
    Push {
        doc: DocId,
        update: UpdateId,
        data: ByteBuf,
        /// What the item is ([`ItemKind`]). Only the owner may push key
        /// epochs and bases.
        #[serde(default)]
        kind: ItemKind,
    },
    /// Owner only: let another account read (and, as an editor, write) the
    /// document. Granting again changes the role.
    Grant {
        doc: DocId,
        member: AccountId,
        #[serde(default)]
        role: Role,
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
    /// This account's devices.
    ListDevices,
    /// Stops a device of this account from logging in, and drops its live
    /// sessions. `signature` is the identity key's signature over
    /// [`crate::device_revoke_bytes`], so the server cannot forge one.
    RevokeDevice {
        device: Fixed<32>,
        signature: Fixed<64>,
    },
    /// Owner only: replace everything up to `covers` with one base item
    /// (a sealed snapshot). Old edits are deleted on the server.
    Compact {
        doc: DocId,
        covers: u64,
        update: UpdateId,
        data: ByteBuf,
    },
    Ping,
}

/// What an item in a document's log holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// An edit (a sealed CRDT update).
    #[default]
    Data,
    /// A new note key, sealed to each member and signed by the owner.
    KeyEpoch,
    /// A sealed snapshot that replaces the edits before it.
    Base,
}

impl ItemKind {
    pub fn code(self) -> i16 {
        match self {
            Self::Data => 0,
            Self::KeyEpoch => 1,
            Self::Base => 2,
        }
    }

    pub fn from_code(code: i16) -> Self {
        match code {
            1 => Self::KeyEpoch,
            2 => Self::Base,
            _ => Self::Data,
        }
    }
}

/// What a member may do with a shared document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    #[default]
    Editor,
    Reader,
}

impl Role {
    pub fn code(self) -> i16 {
        match self {
            Self::Editor => 1,
            Self::Reader => 2,
        }
    }

    /// An unknown code reads as the safer role.
    pub fn from_code(code: i16) -> Self {
        if code == 1 {
            Self::Editor
        } else {
            Self::Reader
        }
    }
}

/// One device of an account, as the server knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device: Fixed<32>,
    pub created_at: i64,
    pub last_seen: i64,
    pub revoked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub seq: u64,
    pub data: ByteBuf,
    #[serde(default)]
    pub kind: ItemKind,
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
    /// `writable` = this account may push edits (owner or editor).
    Subscribed {
        doc: DocId,
        head: u64,
        #[serde(default = "yes")]
        writable: bool,
    },
    Granted {
        doc: DocId,
        member: AccountId,
        #[serde(default)]
        role: Role,
    },
    /// The owner changed this account's role on a document it follows.
    Access {
        doc: DocId,
        writable: bool,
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
    Devices {
        items: Vec<DeviceInfo>,
    },
    /// A device of this account was revoked (maybe this one).
    DeviceRevoked {
        device: Fixed<32>,
    },
    /// The server replaced the edits up to `covers` with the base at `seq`.
    Compacted {
        doc: DocId,
        seq: u64,
    },
    Error {
        code: ErrorCode,
        message: String,
        doc: Option<DocId>,
    },
    Pong,
}

fn yes() -> bool {
    true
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
                kind: ItemKind::KeyEpoch,
            },
            ClientMsg::Grant {
                doc: Fixed([1; 16]),
                member: Fixed([2; 16]),
                role: Role::Reader,
            },
            ClientMsg::RevokeDevice {
                device: Fixed([7; 32]),
                signature: Fixed([8; 64]),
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
            kind: ItemKind::Data,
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
