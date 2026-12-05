//! Sharing a note = sealing its key to the recipient's X25519 public key with
//! an ephemeral key pair, signed by the sender's Ed25519 key. The server
//! relays the envelope but cannot open it nor forge one.
//!
//! A hybrid envelope ([`SUITE_HYBRID`]) also encapsulates a secret to the
//! recipient's ML-KEM-1024 key, from their signed [`crate::KemCard`], and
//! feeds it to the same KDF as the two X25519 results (the idea of X-Wing):
//! the sealed key stays closed unless both X25519 and ML-KEM are broken.

use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{
    CryptoError, Identity, KEM_CT_LEN, Key32, NoteKey, PublicIdentity, Recipient, SUITE_CLASSIC,
    SUITE_HYBRID, aad, open, random_bytes, seal,
};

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
    /// Algorithm id: [`SUITE_CLASSIC`] (X25519 alone, every envelope made
    /// before entrega 8) or [`SUITE_HYBRID`]. Left out of the JSON when
    /// classic, so a classic envelope is written exactly as before.
    #[serde(default, skip_serializing_if = "is_classic")]
    pub suite: u16,
    /// Hybrid only: [`crate::KemKey::digest`] of the recipient's ML-KEM key.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub recipient_kem: Vec<u8>,
    /// Hybrid only: the ML-KEM-1024 ciphertext (1568 bytes).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub kem_ct: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

/// Serde helper: a classic envelope leaves its suite out of the JSON.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
fn is_classic(suite: &u16) -> bool {
    *suite == SUITE_CLASSIC
}

impl ShareEnvelope {
    /// The exact bytes the sender signs: every field but `signature`, with
    /// `context` left out entirely when it is empty, so a protocol-1
    /// envelope (no context) still verifies against the bytes it was
    /// signed over. A hybrid envelope adds a marker, its suite, the
    /// recipient's ML-KEM key digest and the ciphertext before the context;
    /// a classic one keeps the transcript it always had. Every field is
    /// length-prefixed, so the two shapes can never give the same bytes,
    /// and turning a hybrid envelope into a classic one (or back) breaks
    /// the signature.
    fn signed_bytes(&self) -> Vec<u8> {
        let version = self.version.to_be_bytes();
        let suite = self.suite.to_be_bytes();
        let mut fields: Vec<&[u8]> = vec![
            self.note_id.as_bytes(),
            &version,
            &self.sender.x25519,
            &self.sender.ed25519,
            &self.recipient_x25519,
            &self.ephemeral,
            &self.sealed,
        ];
        if self.suite != SUITE_CLASSIC {
            fields.extend([
                b"suite".as_slice(),
                &suite,
                &self.recipient_kem,
                &self.kem_ct,
            ]);
        }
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
    ///
    /// The classic transcript does not cover the two hybrid fields, so a
    /// classic envelope carrying either of them is refused here: no one can
    /// add bytes to an envelope that its signature does not vouch for.
    pub(crate) fn check_signature(&self) -> Result<(), CryptoError> {
        if self.suite == SUITE_CLASSIC && !(self.recipient_kem.is_empty() && self.kem_ct.is_empty())
        {
            return Err(CryptoError::Signature);
        }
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
///
/// A hybrid envelope adds the ML-KEM shared secret to the input and binds
/// the suite, the recipient's ML-KEM key and a hash of the ciphertext in
/// `info` (as X-Wing binds its ciphertexts and keys), so the KEK depends on
/// every public value of both exchanges. The classic KDF is unchanged, or
/// old envelopes would stop opening.
fn kdf(
    eph_dh: &[u8; 32],
    auth_dh: &[u8; 32],
    kem_ss: Option<&[u8; 32]>,
    env: &ShareEnvelope,
) -> Key32 {
    let mut ikm = zeroize::Zeroizing::new(Vec::with_capacity(96));
    ikm.extend_from_slice(eph_dh);
    ikm.extend_from_slice(auth_dh);
    let mut info = b"share/kek".to_vec();
    if let Some(ss) = kem_ss {
        ikm.extend_from_slice(ss);
        info.extend_from_slice(b"/hybrid");
        info.extend_from_slice(&env.suite.to_be_bytes());
    }
    info.extend_from_slice(&env.ephemeral);
    info.extend_from_slice(&env.sender.x25519);
    info.extend_from_slice(&env.sender.ed25519);
    info.extend_from_slice(&env.recipient_x25519);
    if kem_ss.is_some() {
        info.extend_from_slice(&env.recipient_kem);
        info.extend_from_slice(&<sha2::Sha256 as sha2::Digest>::digest(&env.kem_ct));
    }
    let mut out = zeroize::Zeroizing::new([0u8; 32]);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(b"quark-notes/hkdf/v1"), ikm.as_slice())
        .expand(&info, out.as_mut_slice())
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    Key32::from_bytes(*out)
}

/// Seals a note key for one recipient, from one sender, and signs it.
/// A recipient built from a checked card gets a hybrid envelope; one built
/// from an identity alone, a classic one. `context` is metadata chosen by
/// the sender and covered by the signature; [`open_share`] does not compare
/// it with anything, so the caller reads and checks it after opening.
pub fn seal_share(
    sender: &Identity,
    recipient: &Recipient,
    note_id: &str,
    key: &NoteKey,
    context: &[u8],
) -> Result<ShareEnvelope, CryptoError> {
    let to = recipient.identity();
    let eph = StaticSecret::from(random_bytes::<32>()?);
    let eph_pub = PublicKey::from(&eph).to_bytes();
    let recipient_pk = PublicKey::from(to.x25519);
    let eph_dh = eph.diffie_hellman(&recipient_pk);
    let auth_dh = sender.dh.diffie_hellman(&recipient_pk);
    if !eph_dh.was_contributory() || !auth_dh.was_contributory() {
        return Err(CryptoError::Format("recipient key is a low-order point"));
    }
    let mut env = ShareEnvelope {
        note_id: note_id.to_owned(),
        version: key.version,
        sender: sender.public(),
        recipient_x25519: to.x25519,
        ephemeral: eph_pub,
        sealed: Vec::new(),
        context: context.to_vec(),
        suite: SUITE_CLASSIC,
        recipient_kem: Vec::new(),
        kem_ct: Vec::new(),
        signature: Vec::new(),
    };
    let kem_ss = recipient.kem().map(|kem| {
        let (ct, ss) = kem.encapsulate();
        env.suite = SUITE_HYBRID;
        env.recipient_kem = kem.digest().to_vec();
        env.kem_ct = ct;
        ss
    });
    let kek = kdf(
        eph_dh.as_bytes(),
        auth_dh.as_bytes(),
        kem_ss.as_deref(),
        &env,
    );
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
    let kem_ss = match env.suite {
        SUITE_CLASSIC => None,
        // Sealed to another (older) ML-KEM key of ours, or cut short: not
        // ours to open.
        SUITE_HYBRID
            if env.recipient_kem != me.kem_key().digest() || env.kem_ct.len() != KEM_CT_LEN =>
        {
            return Err(CryptoError::Decrypt);
        }
        SUITE_HYBRID => Some(me.kem.decapsulate(&env.kem_ct)?),
        _ => return Err(CryptoError::Format("unknown envelope suite")),
    };
    let eph_dh = me.dh.diffie_hellman(&PublicKey::from(env.ephemeral));
    let auth_dh = me.dh.diffie_hellman(&PublicKey::from(env.sender.x25519));
    if !eph_dh.was_contributory() || !auth_dh.was_contributory() {
        return Err(CryptoError::Decrypt);
    }
    let kek = kdf(
        eph_dh.as_bytes(),
        auth_dh.as_bytes(),
        kem_ss.as_deref(),
        env,
    );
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
        let mut env = seal_share(&alice, &bob.public().into(), "n1", &key, &[]).unwrap();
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
        let env = seal_share(&alice, &bob.public().into(), "n1", &key, b"role=reader").unwrap();
        let mut changed = env.clone();
        changed.context = b"role=editor".to_vec();
        assert!(open_share(&bob, &changed, &alice.public()).is_err());
        let mut removed = env.clone();
        removed.context.clear();
        assert!(open_share(&bob, &removed, &alice.public()).is_err());
        assert!(open_share(&bob, &env, &alice.public()).is_ok());
    }

    /// Bob's recipient for the hybrid envelope, from his checked card.
    fn hybrid(bob: &Identity) -> Recipient {
        bob.kem_card().verify(&bob.public()).unwrap()
    }

    #[test]
    fn a_hybrid_envelope_opens_only_for_its_recipient() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        assert_eq!(env.suite, SUITE_HYBRID);
        assert_eq!(env.kem_ct.len(), KEM_CT_LEN);
        assert_eq!(env.recipient_kem, bob.kem_key().digest());
        let got = open_share(&bob, &env, &alice.public()).unwrap();
        assert_eq!(got.key.expose(), key.key.expose());
        // Alice cannot open what she sealed to Bob, nor can anyone else.
        let carol = Identity::from_master(&crate::MasterKey::generate().unwrap());
        assert!(open_share(&carol, &env, &alice.public()).is_err());
        // It survives JSON both ways.
        let json = serde_json::to_vec(&env).unwrap();
        let back: ShareEnvelope = serde_json::from_slice(&json).unwrap();
        assert_eq!(open_share(&bob, &back, &alice.public()).unwrap(), key);
    }

    #[test]
    fn a_classic_envelope_is_written_exactly_as_before() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &bob.public().into(), "n1", &key, b"ctx").unwrap();
        assert_eq!(env.suite, SUITE_CLASSIC);
        let json = serde_json::to_string(&env).unwrap();
        for field in ["suite", "recipient_kem", "kem_ct"] {
            assert!(!json.contains(field), "{field} in a classic envelope");
        }
        // The JSON round trip keeps every field.
        let back: ShareEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(back, env);
        assert!(open_share(&bob, &back, &alice.public()).is_ok());
    }

    /// An envelope written by the app before entrega 8 (v0.9.47, sealed with
    /// the code of that version and frozen here) still parses, verifies and
    /// gives the same note key. The reference is fixed text, not something
    /// this version's serializer or KDF produced, so a change to either that
    /// breaks old invites fails here. Alice is `MasterKey([1; 32])`, Bob is
    /// `MasterKey([2; 32])` and the note key is `[3; 32]`, version 1.
    #[test]
    fn an_envelope_from_before_entrega_8_still_opens() {
        const V0_9_47: &str = r#"{"note_id":"n1","version":1,"sender":{"x25519":"uCmcqshESbIqlZUdblTDawCtGKAzDCCqkALyp6epVzI=","ed25519":"birmM2/6cQ2YWT7v+ivW0SeBVjAvOszsbfx4SecmL+0="},"recipient_x25519":"6QSd3vY8WPjF0NxOaAnFPHciJUSBxHUyucSKABgJuXc=","ephemeral":"FrDaZ2dqhga+EWxPuChWBOCqrThNz4iJaICQIX9/UD8=","sealed":"7TUF9h7M8rMRxdWM5yJwpjfL2V8NvOniYaL8+CXcx2vPdP2AV6LIg/NIDexwuyGsT2ebxR6sVCpAFgxss0WCQNSertE09gw1","context":"Y3R4","signature":"3aK9qsyK5ZU21EEYKTTYMTz4ZhWeOQyboF2K3HFco49rpbLYJHy/oEhpcNvNLgco3rMmB5a71Ojxm2XGb5XyDw=="}"#;
        let master = |b| crate::keys::MasterKey(crate::keys::Key32::from_bytes([b; 32]));
        let alice = Identity::from_master(&master(1));
        let bob = Identity::from_master(&master(2));
        let env: ShareEnvelope = serde_json::from_str(V0_9_47).unwrap();
        assert_eq!(env.suite, SUITE_CLASSIC);
        let got = open_share(&bob, &env, &alice.public()).unwrap();
        assert_eq!(got.key.expose(), &[3u8; 32]);
        assert_eq!(got.version, 1);
    }

    /// The server (or anyone in the middle) turning a hybrid envelope into a
    /// classic one, so only X25519 stands between it and the key, is caught
    /// by the signature: the suite and both ML-KEM fields are signed.
    #[test]
    fn a_hybrid_envelope_cannot_be_downgraded() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        let mut classic = env.clone();
        classic.suite = SUITE_CLASSIC;
        classic.recipient_kem.clear();
        classic.kem_ct.clear();
        assert_eq!(
            open_share(&bob, &classic, &alice.public()),
            Err(CryptoError::Signature)
        );
        // Only the suite flipped: refused before any decryption.
        let mut flipped = env.clone();
        flipped.suite = SUITE_CLASSIC;
        assert_eq!(
            open_share(&bob, &flipped, &alice.public()),
            Err(CryptoError::Signature)
        );
        // A classic envelope with ML-KEM fields bolted on is refused too,
        // since its signature does not vouch for them.
        let mut bolted = seal_share(&alice, &bob.public().into(), "n1", &key, b"").unwrap();
        bolted.recipient_kem = env.recipient_kem.clone();
        bolted.kem_ct = env.kem_ct;
        assert_eq!(
            open_share(&bob, &bolted, &alice.public()),
            Err(CryptoError::Signature)
        );
    }

    #[test]
    fn a_changed_hybrid_field_is_refused() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        let mut ct = env.clone();
        ct.kem_ct[7] ^= 1;
        assert!(open_share(&bob, &ct, &alice.public()).is_err());
        let mut digest = env.clone();
        digest.recipient_kem[0] ^= 1;
        assert!(open_share(&bob, &digest, &alice.public()).is_err());
        let mut suite = env;
        suite.suite = 7;
        assert!(open_share(&bob, &suite, &alice.public()).is_err());
    }

    /// The KEK really depends on the ML-KEM secret: the same envelope,
    /// re-signed by the real sender after its ciphertext changed, still
    /// fails, because decapsulating a changed ciphertext gives another
    /// secret (implicit rejection) and the sealed key no longer opens.
    #[test]
    fn the_key_depends_on_the_ml_kem_secret() {
        let (alice, bob, key) = pair();
        let mut env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        env.kem_ct[100] ^= 1;
        env.signature = alice.sign(&env.signed_bytes()).to_vec();
        assert_eq!(
            open_share(&bob, &env, &alice.public()),
            Err(CryptoError::Decrypt)
        );
        // Same for an envelope sealed to an older ML-KEM key of Bob's: the
        // digest names another key, so Bob does not even try.
        let mut other = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        let stranger = Identity::from_master(&crate::MasterKey::generate().unwrap());
        other.recipient_kem = stranger.kem_key().digest().to_vec();
        other.signature = alice.sign(&other.signed_bytes()).to_vec();
        assert_eq!(
            open_share(&bob, &other, &alice.public()),
            Err(CryptoError::Decrypt)
        );
    }

    /// Each input of the hybrid KDF changes the KEK on its own: the ML-KEM
    /// secret, the suite, the recipient's ML-KEM key and the ciphertext. A
    /// KDF that dropped any of them would still open honest envelopes, so
    /// only a check this close can tell.
    #[test]
    fn every_hybrid_input_changes_the_kek() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"").unwrap();
        let (a, b, ss) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        let kek = |ss: Option<&[u8; 32]>, env: &ShareEnvelope| kdf(&a, &b, ss, env);
        let base = kek(Some(&ss), &env);
        assert!(base != kek(Some(&[4u8; 32]), &env));
        assert!(base != kek(None, &env));
        let mut suite = env.clone();
        suite.suite = 2;
        assert!(base != kek(Some(&ss), &suite));
        let mut digest = env.clone();
        digest.recipient_kem[0] ^= 1;
        assert!(base != kek(Some(&ss), &digest));
        let mut ct = env;
        ct.kem_ct[0] ^= 1;
        assert!(base != kek(Some(&ss), &ct));
    }

    #[test]
    fn an_unknown_suite_is_refused_even_when_signed() {
        let (alice, bob, key) = pair();
        let mut env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        env.suite = 2;
        env.signature = alice.sign(&env.signed_bytes()).to_vec();
        assert_eq!(
            open_share(&bob, &env, &alice.public()),
            Err(CryptoError::Format("unknown envelope suite"))
        );
    }
}
