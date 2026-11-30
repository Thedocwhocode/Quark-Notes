//! Sharing a note = sealing its key to the recipient's X25519 public key with
//! an ephemeral key pair, signed by the sender's Ed25519 key. The server
//! relays the envelope but cannot open it nor forge one.

use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{CryptoError, Identity, Key32, NoteKey, PublicIdentity, aad, open, random_bytes, seal};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareEnvelope {
    pub note_id: String,
    pub version: u32,
    pub sender: PublicIdentity,
    #[serde(with = "crate::b64::arr32")]
    pub recipient_x25519: [u8; 32],
    #[serde(with = "crate::b64::arr32")]
    pub ephemeral: [u8; 32],
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

impl ShareEnvelope {
    fn signed_bytes(&self) -> Vec<u8> {
        aad(
            "share/sig",
            &[
                self.note_id.as_bytes(),
                &self.version.to_be_bytes(),
                &self.sender.x25519,
                &self.sender.ed25519,
                &self.recipient_x25519,
                &self.ephemeral,
                &self.sealed,
            ],
        )
    }

    fn key_aad(&self) -> Vec<u8> {
        aad(
            "share/key",
            &[self.note_id.as_bytes(), &self.version.to_be_bytes()],
        )
    }
}

fn kdf(shared: [u8; 32], ephemeral: &[u8; 32], recipient: &[u8; 32]) -> Key32 {
    let mut info = b"share/kek".to_vec();
    info.extend_from_slice(ephemeral);
    info.extend_from_slice(recipient);
    Key32::from_bytes(shared).derive_bytes(&info)
}

pub fn seal_share(
    sender: &Identity,
    recipient: &PublicIdentity,
    note_id: &str,
    key: &NoteKey,
) -> Result<ShareEnvelope, CryptoError> {
    let eph = StaticSecret::from(random_bytes::<32>()?);
    let eph_pub = PublicKey::from(&eph).to_bytes();
    let shared = eph.diffie_hellman(&PublicKey::from(recipient.x25519));
    if !shared.was_contributory() {
        return Err(CryptoError::Format("recipient key is a low-order point"));
    }
    let kek = kdf(shared.to_bytes(), &eph_pub, &recipient.x25519);
    let mut env = ShareEnvelope {
        note_id: note_id.to_owned(),
        version: key.version,
        sender: sender.public(),
        recipient_x25519: recipient.x25519,
        ephemeral: eph_pub,
        sealed: Vec::new(),
        signature: Vec::new(),
    };
    env.sealed = seal(&kek, &env.key_aad(), key.key.expose())?;
    env.signature = sender.sign(&env.signed_bytes()).to_vec();
    Ok(env)
}

/// Opens an envelope addressed to `me`. When `expected_sender` is given (the
/// key the user verified by fingerprint), any other signer is rejected.
pub fn open_share(
    me: &Identity,
    env: &ShareEnvelope,
    expected_sender: Option<&PublicIdentity>,
) -> Result<NoteKey, CryptoError> {
    if let Some(expected) = expected_sender
        && expected != &env.sender
    {
        return Err(CryptoError::Signature);
    }
    env.sender.verify(&env.signed_bytes(), &env.signature)?;
    if env.recipient_x25519 != me.public().x25519 {
        return Err(CryptoError::Decrypt);
    }
    let shared = me.dh.diffie_hellman(&PublicKey::from(env.ephemeral));
    if !shared.was_contributory() {
        return Err(CryptoError::Decrypt);
    }
    let kek = kdf(shared.to_bytes(), &env.ephemeral, &env.recipient_x25519);
    let raw = zeroize::Zeroizing::new(open(&kek, &env.key_aad(), &env.sealed)?);
    NoteKey::from_raw(&raw, env.version)
}
