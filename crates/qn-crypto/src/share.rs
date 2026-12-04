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
    /// Signed context chosen by the sender (role, envelope id, time, hash of
    /// the sealed title). The server can neither read it apart from the
    /// envelope nor change it without breaking the signature.
    #[serde(default, with = "crate::b64")]
    pub context: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

impl ShareEnvelope {
    /// The exact bytes the sender signs: every field but `signature`, with
    /// `context` left out entirely when it is empty, so a protocol-1
    /// envelope (no context) still verifies against the bytes it was
    /// signed over.
    fn signed_bytes(&self) -> Vec<u8> {
        let version = self.version.to_be_bytes();
        let mut fields: Vec<&[u8]> = vec![
            self.note_id.as_bytes(),
            &version,
            &self.sender.x25519,
            &self.sender.ed25519,
            &self.recipient_x25519,
            &self.ephemeral,
            &self.sealed,
        ];
        // An envelope without context (protocol 1) keeps the transcript its
        // sender signed. Removing the context of a newer one does not help
        // anyone: the signature covered it, so the shorter transcript fails.
        if !self.context.is_empty() {
            fields.push(&self.context);
        }
        aad("share/sig", &fields)
    }

    /// Checks the sender's signature over every field of the envelope,
    /// without opening it. [`open_share`] runs it first; a key epoch runs
    /// it for every envelope it carries, so a changed envelope addressed
    /// to someone else is caught by everyone, not only by its recipient.
    pub(crate) fn check_signature(&self) -> Result<(), CryptoError> {
        self.sender.verify(&self.signed_bytes(), &self.signature)
    }

    /// Binds the sealed note key to its note and key version.
    fn key_aad(&self) -> Vec<u8> {
        aad(
            "share/key",
            &[self.note_id.as_bytes(), &self.version.to_be_bytes()],
        )
    }
}

/// Two DH results feed the KEK: ephemeral-static (confidentiality) and
/// static-static (authenticates the sender, like HPKE's Auth mode). Only the
/// real sender and the recipient can compute the second one.
fn kdf(eph_dh: &[u8; 32], auth_dh: &[u8; 32], env: &ShareEnvelope) -> Key32 {
    let mut ikm = zeroize::Zeroizing::new([0u8; 64]);
    ikm[..32].copy_from_slice(eph_dh);
    ikm[32..].copy_from_slice(auth_dh);
    let mut info = b"share/kek".to_vec();
    info.extend_from_slice(&env.ephemeral);
    info.extend_from_slice(&env.sender.x25519);
    info.extend_from_slice(&env.sender.ed25519);
    info.extend_from_slice(&env.recipient_x25519);
    let mut out = zeroize::Zeroizing::new([0u8; 32]);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(b"quark-notes/hkdf/v1"), ikm.as_slice())
        .expand(&info, out.as_mut_slice())
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    Key32::from_bytes(*out)
}

/// Seals a note key for one recipient, from one sender, and signs it.
/// `context` is metadata chosen by the sender and covered by the signature;
/// [`open_share`] does not compare it with anything, so the caller reads and
/// checks it after opening.
pub fn seal_share(
    sender: &Identity,
    recipient: &PublicIdentity,
    note_id: &str,
    key: &NoteKey,
    context: &[u8],
) -> Result<ShareEnvelope, CryptoError> {
    let eph = StaticSecret::from(random_bytes::<32>()?);
    let eph_pub = PublicKey::from(&eph).to_bytes();
    let recipient_pk = PublicKey::from(recipient.x25519);
    let eph_dh = eph.diffie_hellman(&recipient_pk);
    let auth_dh = sender.dh.diffie_hellman(&recipient_pk);
    if !eph_dh.was_contributory() || !auth_dh.was_contributory() {
        return Err(CryptoError::Format("recipient key is a low-order point"));
    }
    let mut env = ShareEnvelope {
        note_id: note_id.to_owned(),
        version: key.version,
        sender: sender.public(),
        recipient_x25519: recipient.x25519,
        ephemeral: eph_pub,
        sealed: Vec::new(),
        context: context.to_vec(),
        signature: Vec::new(),
    };
    let kek = kdf(eph_dh.as_bytes(), auth_dh.as_bytes(), &env);
    env.sealed = seal(&kek, &env.key_aad(), key.key.expose())?;
    env.signature = sender.sign(&env.signed_bytes()).to_vec();
    Ok(env)
}

/// Opens an envelope addressed to `me`. The caller must name the sender it
/// trusts (a pinned contact, checked by fingerprint, or the note's owner from
/// a signed member list). The server can never inject a key of its own.
pub fn open_share(
    me: &Identity,
    env: &ShareEnvelope,
    expected_sender: &PublicIdentity,
) -> Result<NoteKey, CryptoError> {
    if expected_sender != &env.sender {
        return Err(CryptoError::Signature);
    }
    env.check_signature()?;
    if env.recipient_x25519 != me.public().x25519 {
        return Err(CryptoError::Decrypt);
    }
    let eph_dh = me.dh.diffie_hellman(&PublicKey::from(env.ephemeral));
    let auth_dh = me.dh.diffie_hellman(&PublicKey::from(env.sender.x25519));
    if !eph_dh.was_contributory() || !auth_dh.was_contributory() {
        return Err(CryptoError::Decrypt);
    }
    let kek = kdf(eph_dh.as_bytes(), auth_dh.as_bytes(), env);
    let raw = zeroize::Zeroizing::new(open(&kek, &env.key_aad(), &env.sealed)?);
    NoteKey::from_raw(&raw, env.version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Identity, Identity, NoteKey) {
        (
            Identity::from_master(&crate::MasterKey::generate().unwrap()),
            Identity::from_master(&crate::MasterKey::generate().unwrap()),
            NoteKey::generate().unwrap(),
        )
    }

    #[test]
    fn protocol_one_envelope_still_opens() {
        let (alice, bob, key) = pair();
        let mut env = seal_share(&alice, &bob.public(), "n1", &key, &[]).unwrap();
        // Signed the way protocol 1 did: seven fields, no context at all.
        let version = env.version.to_be_bytes();
        let v1 = aad(
            "share/sig",
            &[
                env.note_id.as_bytes(),
                &version,
                &env.sender.x25519,
                &env.sender.ed25519,
                &env.recipient_x25519,
                &env.ephemeral,
                &env.sealed,
            ],
        );
        env.signature = alice.sign(&v1).to_vec();
        let got = open_share(&bob, &env, &alice.public()).unwrap();
        assert_eq!(got.key.expose(), key.key.expose());
    }

    #[test]
    fn context_cannot_be_changed_or_removed() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &bob.public(), "n1", &key, b"role=reader").unwrap();
        let mut changed = env.clone();
        changed.context = b"role=editor".to_vec();
        assert!(open_share(&bob, &changed, &alice.public()).is_err());
        let mut removed = env.clone();
        removed.context.clear();
        assert!(open_share(&bob, &removed, &alice.public()).is_err());
        assert!(open_share(&bob, &env, &alice.public()).is_ok());
    }
}
