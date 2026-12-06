//! Sharing a note = sealing its key to the recipient's X25519 public key with
//! an ephemeral key pair, signed by the sender's Ed25519 key. The server
//! relays the envelope but cannot open it nor forge one.
//!
//! A hybrid envelope ([`SUITE_HYBRID`]) also encapsulates a secret to the
//! recipient's ML-KEM-1024 key, from their signed [`crate::KemCard`], and
//! feeds it to the same KDF as the two X25519 results (the idea of X-Wing):
//! the sealed key stays closed unless both X25519 and ML-KEM are broken.
//!
//! An invite ([`seal_invite`], entrega 8b2) also seals the note id and the
//! sender's context (role, time, editor pass, identity handover) under the
//! same key-encryption key, padded, so the envelope the server stores
//! shows none of them. Think of a letter whose subject line moved from the
//! outside of the envelope to the first line inside it. A key epoch keeps
//! the plain shape: its note id travels in clear in the epoch anyway.
//!
//! From the ML-DSA delivery on, an invite also carries the sender's
//! ML-DSA-87 signature (`pq_signature`, see [`crate::dsa`]). An epoch's
//! envelopes do not need one: the epoch's own ML-DSA signature covers them.

use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::pad::{pad_to, padded_len, unpad};
use crate::{
    CryptoError, Identity, KEM_CT_LEN, Key32, NoteKey, PublicIdentity, Recipient, SUITE_CLASSIC,
    SUITE_HYBRID, Signatory, aad, open, random_bytes, seal,
};

/// The hidden part of an invite is padded to at least this many bytes: it
/// fits the largest context the app writes (an editor's pass and an
/// identity handover together, with the handover's two ML-DSA-87
/// signatures since v0.9.53, and the pass hybrid since v0.9.55, carrying
/// the editor's ML-DSA-87 key and the owner's ML-DSA-87 signature in hex:
/// about 28 KiB with the note id), so the
/// hidden part of a reader's invite and an editor's, with or without a
/// handover, has the same size (a hybrid envelope is still larger than a
/// classic one by its ML-KEM fields, and its suite shows in clear). A test
/// in `qn-core` fails if the context outgrows it. It was
/// 1 KiB before the handover carried ML-DSA signatures, and 16 KiB before
/// the hybrid pass; the size is only padding, so an app from before opens
/// the bigger part as it opens the smaller one.
pub const HIDDEN_FLOOR: usize = 32 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareEnvelope {
    /// The note the key is for. Empty in an invite from entrega 8b2 on (the
    /// id is in `hidden`) and in an epoch's envelope on the wire (the epoch
    /// gives it back, see [`crate::KeyEpoch::from_wire`]); left out of the
    /// JSON when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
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
    /// Invites from entrega 8b2 on: the note id and the context, sealed
    /// under the key-encryption key and padded to [`HIDDEN_FLOOR`] bytes or
    /// more. `note_id` and `context` are then empty. Left out of the JSON
    /// when empty, so every other envelope is written exactly as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub hidden: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
    /// Invites from the ML-DSA delivery on: the sender's ML-DSA-87
    /// signature over the same bytes as `signature`. Left out of the JSON
    /// when empty (an epoch's envelopes, and every envelope made before).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub pq_signature: Vec<u8>,
}

/// What [`open_invite`] gives back: the note the invite is for, the
/// sender's signed context and the note key it hands over.
#[derive(Debug)]
pub struct OpenedInvite {
    pub note_id: String,
    pub context: Vec<u8>,
    pub key: NoteKey,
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
        // An invite with a hidden part signs its ciphertext after a marker,
        // so it can never share a transcript with a plain envelope.
        if !self.hidden.is_empty() {
            fields.extend([b"hidden".as_slice(), &self.hidden]);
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
    ///
    /// `sender` is the envelope's sender, with their ML-DSA key when their
    /// card is known; the ML-DSA signature is then required too.
    pub(crate) fn check_signature(&self, sender: Signatory<'_>) -> Result<(), CryptoError> {
        if sender.identity != &self.sender {
            return Err(CryptoError::Signature);
        }
        if self.suite == SUITE_CLASSIC && !(self.recipient_kem.is_empty() && self.kem_ct.is_empty())
        {
            return Err(CryptoError::Signature);
        }
        // An envelope names its note in one place only: a hidden part next
        // to a note id or a context in clear would let the two disagree.
        if !self.hidden.is_empty() && !(self.note_id.is_empty() && self.context.is_empty()) {
            return Err(CryptoError::Format("an invite names its note twice"));
        }
        sender.verify(&self.signed_bytes(), &self.signature, &self.pq_signature)
    }

    /// Binds the sealed hidden part to the envelope's key version and
    /// suite (the KEK already binds both parties' keys and the ML-KEM
    /// exchange).
    fn hidden_aad(&self) -> Vec<u8> {
        aad(
            "share/hidden",
            &[
                &self.version.to_be_bytes(),
                &self.suite.to_be_bytes(),
                &self.recipient_kem,
            ],
        )
    }
}

/// Binds a sealed note key to its note and key version. For an invite, the
/// note id is the hidden one, so the key opens only for the note the
/// hidden part names.
fn key_aad(note_id: &str, version: u32) -> Vec<u8> {
    aad("share/key", &[note_id.as_bytes(), &version.to_be_bytes()])
}

/// The hidden part before padding: the note id and the context, each with
/// its length in front (4 bytes, big-endian).
fn frame_hidden(note_id: &str, context: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + note_id.len() + context.len());
    for field in [note_id.as_bytes(), context] {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

/// Reads what [`frame_hidden`] wrote. Anything else, or a note id that is
/// empty or not UTF-8, is refused; nothing may follow the two fields.
fn unframe_hidden(bytes: &[u8]) -> Result<(String, Vec<u8>), CryptoError> {
    const BAD: CryptoError = CryptoError::Format("the invite's hidden part is malformed");
    let mut rest = bytes;
    let mut take = || -> Result<Vec<u8>, CryptoError> {
        let (len, tail) = rest.split_first_chunk::<4>().ok_or(BAD)?;
        let len = u32::from_be_bytes(*len) as usize;
        if tail.len() < len {
            return Err(BAD);
        }
        let (field, tail) = tail.split_at(len);
        rest = tail;
        Ok(field.to_vec())
    };
    let note_id = String::from_utf8(take()?).map_err(|_| BAD)?;
    let context = take()?;
    if note_id.is_empty() || !rest.is_empty() {
        return Err(BAD);
    }
    Ok((note_id, context))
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

/// Seals a note key for one recipient, from one sender, and signs it, with
/// the note id and `context` in clear (a key epoch's envelopes; see
/// [`seal_invite`] for an invite). A recipient built from a checked card
/// gets a hybrid envelope; one built from an identity alone, a classic one.
/// `context` is metadata chosen by the sender and covered by the
/// signature; [`open_share`] does not compare it with anything, so the
/// caller reads and checks it after opening.
pub fn seal_share(
    sender: &Identity,
    recipient: &Recipient,
    note_id: &str,
    key: &NoteKey,
    context: &[u8],
) -> Result<ShareEnvelope, CryptoError> {
    seal_envelope(sender, recipient, note_id, key, context, false)
}

/// What an invite carries in its hidden part: the note it is for and the
/// sender's context (role, time, pass), both chosen by the sender.
#[derive(Clone, Copy, Debug)]
pub struct InviteInside<'a> {
    pub note_id: &'a str,
    pub context: &'a [u8],
}

/// Seals an invite: like [`seal_share`], but the note id and the context go
/// inside, sealed under the same key-encryption key and padded, and the
/// envelope shows neither. Open it with [`open_invite`].
pub fn seal_invite(
    sender: &Identity,
    to: &Recipient,
    key: &NoteKey,
    inside: InviteInside<'_>,
) -> Result<ShareEnvelope, CryptoError> {
    seal_envelope(sender, to, inside.note_id, key, inside.context, true)
}

/// The sealing both [`seal_share`] and [`seal_invite`] share; `hide` puts
/// the note id and the context in the hidden part.
fn seal_envelope(
    sender: &Identity,
    recipient: &Recipient,
    note_id: &str,
    key: &NoteKey,
    context: &[u8],
    hide: bool,
) -> Result<ShareEnvelope, CryptoError> {
    if hide && note_id.is_empty() {
        return Err(CryptoError::Format("an invite needs a note id"));
    }
    let to = recipient.identity();
    let eph = StaticSecret::from(random_bytes::<32>()?);
    let eph_pub = PublicKey::from(&eph).to_bytes();
    let recipient_pk = PublicKey::from(to.x25519);
    let eph_dh = eph.diffie_hellman(&recipient_pk);
    let auth_dh = sender.dh.diffie_hellman(&recipient_pk);
    if !eph_dh.was_contributory() || !auth_dh.was_contributory() {
        return Err(CryptoError::Format("recipient key is a low-order point"));
    }
    let (clear_id, clear_context) = if hide {
        (String::new(), Vec::new())
    } else {
        (note_id.to_owned(), context.to_vec())
    };
    let mut env = ShareEnvelope {
        note_id: clear_id,
        version: key.version,
        sender: sender.public(),
        recipient_x25519: to.x25519,
        ephemeral: eph_pub,
        sealed: Vec::new(),
        context: clear_context,
        suite: SUITE_CLASSIC,
        recipient_kem: Vec::new(),
        kem_ct: Vec::new(),
        hidden: Vec::new(),
        signature: Vec::new(),
        pq_signature: Vec::new(),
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
    if hide {
        let framed = zeroize::Zeroizing::new(frame_hidden(note_id, context));
        let target = padded_len((framed.len() + 1).max(HIDDEN_FLOOR));
        let padded = zeroize::Zeroizing::new(pad_to(&framed, target));
        env.hidden = seal(&kek, &env.hidden_aad(), &padded)?;
    }
    env.sealed = seal(&kek, &key_aad(note_id, key.version), key.key.expose())?;
    let msg = env.signed_bytes();
    env.signature = sender.sign(&msg).to_vec();
    // Only an invite stands alone; an epoch's envelope is covered by the
    // epoch's ML-DSA signature (see the module docs).
    if hide {
        env.pq_signature = sender.sign_pq(&msg)?;
    }
    Ok(env)
}

/// Opens an envelope addressed to `me`, with its note id in clear (a key
/// epoch's; an invite from entrega 8b2 on goes through [`open_invite`]).
/// The caller must name the sender it trusts (a pinned contact, checked by
/// fingerprint, or the note's owner from a signed member list). The server
/// can never inject a key of its own. Such an envelope carries no ML-DSA
/// signature of its own (an epoch's is covered by the epoch's, see the
/// module docs), so only the sender's identity is asked for: a sender's
/// ML-DSA key here could only refuse every envelope.
pub fn open_share(
    me: &Identity,
    env: &ShareEnvelope,
    expected_sender: &PublicIdentity,
) -> Result<NoteKey, CryptoError> {
    if !env.hidden.is_empty() {
        return Err(CryptoError::Format("an invite opens with open_invite"));
    }
    let kek = envelope_kek(me, env, expected_sender)?;
    let raw = zeroize::Zeroizing::new(open(
        &kek,
        &key_aad(&env.note_id, env.version),
        &env.sealed,
    )?);
    NoteKey::from_raw(&raw, env.version)
}

/// Opens an invite addressed to `me`: one from entrega 8b2 on, whose note
/// id and context are hidden, or an older one that shows them in clear
/// (it was sealed before and still waits in someone's inbox). The checks
/// on the sender are those of [`open_share`]; give the sender's ML-DSA key
/// ([`Signatory::hybrid`]) once their card is known, so an invite without
/// the ML-DSA signature is refused.
pub fn open_invite<'a>(
    me: &Identity,
    env: &ShareEnvelope,
    expected_sender: impl Into<Signatory<'a>>,
) -> Result<OpenedInvite, CryptoError> {
    let kek = envelope_kek(me, env, expected_sender)?;
    let (note_id, context) = if env.hidden.is_empty() {
        (env.note_id.clone(), env.context.clone())
    } else {
        let padded = open(&kek, &env.hidden_aad(), &env.hidden)?;
        let framed = zeroize::Zeroizing::new(unpad(padded)?);
        unframe_hidden(&framed)?
    };
    let raw = zeroize::Zeroizing::new(open(&kek, &key_aad(&note_id, env.version), &env.sealed)?);
    Ok(OpenedInvite {
        key: NoteKey::from_raw(&raw, env.version)?,
        note_id,
        context,
    })
}

/// Everything both openings check before decrypting, and the
/// key-encryption key: the sender is the one expected and signed every
/// field, the envelope is addressed to `me` (and, hybrid, to `me`'s current
/// ML-KEM key), and both DH results are contributory.
fn envelope_kek<'a>(
    me: &Identity,
    env: &ShareEnvelope,
    expected_sender: impl Into<Signatory<'a>>,
) -> Result<Key32, CryptoError> {
    env.check_signature(expected_sender.into())?;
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
    Ok(kdf(
        eph_dh.as_bytes(),
        auth_dh.as_bytes(),
        kem_ss.as_deref(),
        env,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An envelope the app wrote before entrega 8 (v0.9.47), frozen as
    /// text. Alice is `MasterKey([1; 32])`, Bob is `MasterKey([2; 32])` and
    /// the note key is `[3; 32]`, version 1.
    const V0_9_47: &str = r#"{"note_id":"n1","version":1,"sender":{"x25519":"uCmcqshESbIqlZUdblTDawCtGKAzDCCqkALyp6epVzI=","ed25519":"birmM2/6cQ2YWT7v+ivW0SeBVjAvOszsbfx4SecmL+0="},"recipient_x25519":"6QSd3vY8WPjF0NxOaAnFPHciJUSBxHUyucSKABgJuXc=","ephemeral":"FrDaZ2dqhga+EWxPuChWBOCqrThNz4iJaICQIX9/UD8=","sealed":"7TUF9h7M8rMRxdWM5yJwpjfL2V8NvOniYaL8+CXcx2vPdP2AV6LIg/NIDexwuyGsT2ebxR6sVCpAFgxss0WCQNSertE09gw1","context":"Y3R4","signature":"3aK9qsyK5ZU21EEYKTTYMTz4ZhWeOQyboF2K3HFco49rpbLYJHy/oEhpcNvNLgco3rMmB5a71Ojxm2XGb5XyDw=="}"#;

    /// An invite's hidden part, for the tests.
    fn inside<'a>(note_id: &'a str, context: &'a [u8]) -> InviteInside<'a> {
        InviteInside { note_id, context }
    }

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
        bob.kem_card().unwrap().verify(&bob.public()).unwrap()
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

    /// An invite shows neither its note id nor its context: both travel in
    /// the hidden part, and only the recipient gets them back.
    #[test]
    fn an_invite_hides_its_note_and_context() {
        let (alice, bob, key) = pair();
        let note = "0190f3c2-7d1e-7a00-8000-123456789abc";
        let ctx = br#"{"role":"reader","issued_at":1733370000000}"#;
        let env = seal_invite(&alice, &hybrid(&bob), &key, inside(note, ctx)).unwrap();
        assert!(env.note_id.is_empty() && env.context.is_empty());
        let json = serde_json::to_string(&env).unwrap();
        for leak in [note, "reader", "issued_at", "role"] {
            assert!(!json.contains(leak), "{leak} in the envelope");
        }
        let opened = open_invite(&bob, &env, &alice.public()).unwrap();
        assert_eq!(opened.note_id, note);
        assert_eq!(opened.context, ctx);
        assert_eq!(opened.key, key);
        // It survives JSON, and the plain opening refuses it outright.
        let back: ShareEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(
            open_invite(&bob, &back, &alice.public()).unwrap().note_id,
            note
        );
        assert_eq!(
            open_share(&bob, &env, &alice.public()),
            Err(CryptoError::Format("an invite opens with open_invite"))
        );
        // A classic invite (sealed again for someone with no card) hides
        // them too.
        let classic = seal_invite(&alice, &bob.public().into(), &key, inside(note, ctx)).unwrap();
        assert_eq!(classic.suite, SUITE_CLASSIC);
        assert!(!serde_json::to_string(&classic).unwrap().contains(note));
        assert_eq!(
            open_invite(&bob, &classic, &alice.public())
                .unwrap()
                .context,
            ctx
        );
        let carol = Identity::from_master(&crate::MasterKey::generate().unwrap());
        assert!(open_invite(&carol, &env, &alice.public()).is_err());
    }

    /// An invite's ML-DSA signature: required once the sender's ML-DSA key
    /// is known, so stripping it (to fall back on Ed25519) or checking
    /// with someone else's key is refused; without the key it is ignored.
    /// A plain envelope (an epoch's) carries none, which costs no
    /// protection: the epoch's own ML-DSA signature covers it.
    #[test]
    fn an_invite_carries_a_required_ml_dsa_signature() {
        let (alice, bob, key) = pair();
        let mallory = Identity::from_master(&crate::MasterKey::generate().unwrap());
        let env = seal_invite(&alice, &hybrid(&bob), &key, inside("n1", b"{}")).unwrap();
        assert_eq!(env.pq_signature.len(), crate::DSA_SIG_LEN);
        let (id, dsa, wrong) = (alice.public(), alice.dsa_key(), mallory.dsa_key());
        assert!(open_invite(&bob, &env, Signatory::hybrid(&id, &dsa)).is_ok());
        assert!(open_invite(&bob, &env, &id).is_ok());
        assert!(open_invite(&bob, &env, Signatory::hybrid(&id, &wrong)).is_err());
        let mut stripped = env.clone();
        stripped.pq_signature.clear();
        assert!(open_invite(&bob, &stripped, Signatory::hybrid(&id, &dsa)).is_err());
        assert!(open_invite(&bob, &stripped, &id).is_ok());
        let mut flipped = env.clone();
        flipped.pq_signature[100] ^= 1;
        assert!(open_invite(&bob, &flipped, Signatory::hybrid(&id, &dsa)).is_err());
        // It survives JSON.
        let back: ShareEnvelope =
            serde_json::from_str(&serde_json::to_string(&env).unwrap()).unwrap();
        assert!(open_invite(&bob, &back, Signatory::hybrid(&id, &dsa)).is_ok());
        let plain = seal_share(&alice, &hybrid(&bob), "n1", &key, b"{}").unwrap();
        assert!(plain.pq_signature.is_empty());
        assert!(
            !serde_json::to_string(&plain)
                .unwrap()
                .contains("pq_signature")
        );
    }

    /// A reader's invite and an editor's, whose context carries a pass and
    /// maybe a handover, have hidden parts of the same size: the length
    /// does not tell the role.
    #[test]
    fn the_hidden_part_has_one_size_for_every_role() {
        let (alice, bob, key) = pair();
        let size = |ctx: &[u8]| {
            seal_invite(&alice, &hybrid(&bob), &key, inside("n1", ctx))
                .unwrap()
                .hidden
                .len()
        };
        let small = size(b"{}");
        assert_eq!(small, size(&[b'x'; 900]));
        assert_eq!(small, size(&[b'x'; HIDDEN_FLOOR - 64]));
        assert_eq!(small, HIDDEN_FLOOR + crate::NONCE_LEN + crate::TAG_LEN);
        // Past the floor it still grows, in padded steps, never failing.
        assert!(size(&[b'x'; HIDDEN_FLOOR * 2]) > small);
    }

    /// Every change to an invite's hidden part, or an attempt to show its
    /// note in clear next to it, is refused.
    #[test]
    fn a_changed_hidden_part_is_refused() {
        let (alice, bob, key) = pair();
        let env = seal_invite(&alice, &hybrid(&bob), &key, inside("n1", b"ctx")).unwrap();
        let mut flipped = env.clone();
        flipped.hidden[40] ^= 1;
        assert_eq!(
            open_invite(&bob, &flipped, &alice.public()).unwrap_err(),
            CryptoError::Signature
        );
        // Dropping the hidden part and naming the note in clear needs a new
        // signature, which only Alice can make.
        let mut plain = env.clone();
        plain.hidden.clear();
        plain.note_id = "n1".into();
        assert_eq!(
            open_invite(&bob, &plain, &alice.public()).unwrap_err(),
            CryptoError::Signature
        );
        // Even signed, a note id in clear next to a hidden part is refused.
        let mut both = env.clone();
        both.note_id = "n2".into();
        both.signature = alice.sign(&both.signed_bytes()).to_vec();
        assert_eq!(
            open_invite(&bob, &both, &alice.public()).unwrap_err(),
            CryptoError::Format("an invite names its note twice")
        );
        let mut ctx = env;
        ctx.context = b"role=editor".to_vec();
        ctx.signature = alice.sign(&ctx.signed_bytes()).to_vec();
        assert!(open_invite(&bob, &ctx, &alice.public()).is_err());
    }

    /// The note key opens only for the note the hidden part names: a
    /// hidden part rewritten for another note, under the right KEK and
    /// signed again by the sender, still fails, because the sealed key is
    /// bound to the first note.
    #[test]
    fn the_key_is_bound_to_the_hidden_note() {
        let (alice, bob, key) = pair();
        let mut env = seal_invite(&alice, &hybrid(&bob), &key, inside("n1", b"ctx")).unwrap();
        let kek = envelope_kek(&bob, &env, &alice.public()).unwrap();
        let framed = frame_hidden("n2", b"ctx");
        env.hidden = seal(&kek, &env.hidden_aad(), &pad_to(&framed, HIDDEN_FLOOR)).unwrap();
        env.signature = alice.sign(&env.signed_bytes()).to_vec();
        assert_eq!(
            open_invite(&bob, &env, &alice.public()).unwrap_err(),
            CryptoError::Decrypt
        );
    }

    /// Invites sealed before entrega 8b2, with the note in clear, still
    /// open through [`open_invite`]: the frozen v0.9.47 one and a plain one
    /// sealed now.
    #[test]
    fn open_invite_reads_an_older_plain_invite() {
        let (alice, bob, key) = pair();
        let env = seal_share(&alice, &hybrid(&bob), "n1", &key, b"ctx").unwrap();
        let opened = open_invite(&bob, &env, &alice.public()).unwrap();
        assert_eq!(
            (opened.note_id.as_str(), opened.context.as_slice()),
            ("n1", &b"ctx"[..])
        );
        assert_eq!(opened.key, key);
        let master = |b| crate::keys::MasterKey(crate::keys::Key32::from_bytes([b; 32]));
        let old: ShareEnvelope = serde_json::from_str(V0_9_47).unwrap();
        let opened = open_invite(
            &Identity::from_master(&master(2)),
            &old,
            &Identity::from_master(&master(1)).public(),
        )
        .unwrap();
        assert_eq!(opened.note_id, "n1");
        assert_eq!(opened.context, b"ctx");
        assert_eq!(opened.key.key.expose(), &[3u8; 32]);
    }

    #[test]
    fn a_malformed_hidden_part_is_refused() {
        let good = frame_hidden("n1", b"ctx");
        assert_eq!(
            unframe_hidden(&good).unwrap(),
            ("n1".to_owned(), b"ctx".to_vec())
        );
        let mut trailing = good.clone();
        trailing.push(0);
        let truncated = &good[..good.len() - 1];
        let empty_id = frame_hidden("", b"ctx");
        let mut not_utf8 = frame_hidden("n1", b"");
        not_utf8[4] = 0xff;
        for bad in [&trailing[..], truncated, &empty_id, &not_utf8, &[0, 0, 0]] {
            assert!(unframe_hidden(bad).is_err());
        }
        // Sealing refuses an invite with no note.
        let (alice, bob, key) = pair();
        assert!(seal_invite(&alice, &hybrid(&bob), &key, inside("", b"")).is_err());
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
