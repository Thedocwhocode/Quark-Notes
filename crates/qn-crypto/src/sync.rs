//! Keys and envelopes for sync.
//!
//! Analogy: the identity key is a passport, a device key is a visa stamped
//! into it. Each device logs in with its own visa, so a lost laptop can be
//! revoked without issuing a new passport.
//!
//! Every update leaves the device as `key version ‖ update id ‖ ciphertext`.
//! The AAD binds note id, key version and update id, so the server can
//! neither move an update to another note nor pass it off under another id.

use ed25519_dalek::{Signer, SigningKey};
use qn_sync_proto::{
    AccountId, DocId, MAX_BASE, MAX_UPDATE, UpdateId, account_close_bytes, account_delete_bytes,
    account_id, auth_transcript, device_cert_bytes, device_revoke_bytes,
};

use crate::pad::{open_padded, seal_padded, seal_padded_after};
use crate::{
    CryptoError, Identity, Key32, MasterKey, NONCE_LEN, NoteKey, PublicIdentity, TAG_LEN, aad, aead,
};

const HEADER_LEN: usize = 4 + 16;

/// What a synced blob adds around its plaintext: the clear header, the
/// nonce and the tag.
const BLOB_OVERHEAD: usize = HEADER_LEN + NONCE_LEN + TAG_LEN;

/// How far padding may grow a synced plaintext of `len` bytes: up to the
/// server's limit for an update when it fitted one unpadded, otherwise up
/// to the limit for a base (a fold of a long history). Padding never pushes
/// a blob the server would have taken over the limit it fell under; content
/// with no room left for the marker is sealed unpadded (see `seal_padded`).
fn sync_ceiling(len: usize) -> usize {
    if len + BLOB_OVERHEAD <= MAX_UPDATE {
        MAX_UPDATE - BLOB_OVERHEAD
    } else {
        MAX_BASE - BLOB_OVERHEAD
    }
}

impl PublicIdentity {
    /// The account id the sync server knows this identity by.
    pub fn account_id(&self) -> AccountId {
        account_id(&self.x25519, &self.ed25519)
    }
}

impl Identity {
    /// The account id of this identity's public half.
    pub fn account_id(&self) -> AccountId {
        self.public().account_id()
    }

    /// Signs a device key into this account (the "visa").
    pub fn certify_device(&self, device: &[u8; 32]) -> [u8; 64] {
        self.sign(&device_cert_bytes(&self.account_id(), device))
    }

    /// Signs the revocation of one of this account's devices.
    pub fn sign_device_revoke(&self, device: &[u8; 32]) -> [u8; 64] {
        self.sign(&device_revoke_bytes(&self.account_id(), device))
    }

    /// Signs the closing of this account, for good, once its keys were
    /// changed: the old passport is handed in and cancelled.
    pub fn sign_account_close(&self) -> [u8; 64] {
        self.sign(&account_close_bytes(&self.account_id()))
    }

    /// Signs the deletion of this account and of what the server keeps of
    /// it (protocol 23): the passport is cancelled and its record shredded.
    pub fn sign_account_delete(&self) -> [u8; 64] {
        self.sign(&account_delete_bytes(&self.account_id()))
    }

    /// The ML-DSA-87 twin of [`Identity::certify_device`], over the same
    /// bytes: the second stamp on the visa, which the sync server requires
    /// once it pinned this account's ML-DSA key (protocol 9).
    pub fn certify_device_pq(&self, device: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        self.sign_pq(&device_cert_bytes(&self.account_id(), device))
    }

    /// The ML-DSA-87 twin of [`Identity::sign_device_revoke`].
    pub fn sign_device_revoke_pq(&self, device: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        self.sign_pq(&device_revoke_bytes(&self.account_id(), device))
    }

    /// The ML-DSA-87 twin of [`Identity::sign_account_close`].
    pub fn sign_account_close_pq(&self) -> Result<Vec<u8>, CryptoError> {
        self.sign_pq(&account_close_bytes(&self.account_id()))
    }

    /// The ML-DSA-87 twin of [`Identity::sign_account_delete`].
    pub fn sign_account_delete_pq(&self) -> Result<Vec<u8>, CryptoError> {
        self.sign_pq(&account_delete_bytes(&self.account_id()))
    }
}

/// One device's login key. Random, kept inside the encrypted database.
pub struct DeviceKey(SigningKey);

impl DeviceKey {
    /// A new random signing key for this device.
    pub fn generate() -> Result<Self, CryptoError> {
        let mut raw = zeroize::Zeroizing::new(crate::random_bytes::<32>()?);
        let key = SigningKey::from_bytes(&raw);
        zeroize::Zeroize::zeroize(&mut *raw);
        Ok(Self(key))
    }

    /// Loads a stored device key, refusing any length but 32 bytes.
    pub fn from_bytes(raw: &[u8]) -> Result<Self, CryptoError> {
        let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
            raw.try_into()
                .map_err(|_| CryptoError::Format("device key length"))?,
        );
        Ok(Self(SigningKey::from_bytes(&arr)))
    }

    /// The raw device key for storage; it is wiped when dropped.
    pub fn to_bytes(&self) -> zeroize::Zeroizing<[u8; 32]> {
        zeroize::Zeroizing::new(self.0.to_bytes())
    }

    /// The device's public key, which the account certifies.
    pub fn public(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }

    /// Signs this connection's login transcript.
    pub fn sign_auth(
        &self,
        server_name: &str,
        server_nonce: &[u8; 32],
        client_nonce: &[u8; 32],
        account: &AccountId,
    ) -> [u8; 64] {
        let msg = auth_transcript(
            server_name,
            server_nonce,
            client_nonce,
            account,
            &self.public(),
        );
        self.0.sign(&msg).to_bytes()
    }
}

impl std::fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeviceKey(<redacted>)")
    }
}

/// Splits a synced blob into `(key version, update id, ciphertext)`.
pub fn split_update(blob: &[u8]) -> Result<(u32, UpdateId, &[u8]), CryptoError> {
    if blob.len() < HEADER_LEN {
        return Err(CryptoError::Decrypt);
    }
    let version = u32::from_be_bytes(blob[..4].try_into().expect("4 bytes"));
    let id = UpdateId::try_from(&blob[4..HEADER_LEN]).map_err(|_| CryptoError::Decrypt)?;
    Ok((version, id, &blob[HEADER_LEN..]))
}

/// Prefixes sealed bytes with the key version and update id, the header
/// that `split_update` reads back.
fn join(version: u32, id: &UpdateId, sealed: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + sealed.len());
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&id.0);
    out.extend_from_slice(&sealed);
    out
}

impl NoteKey {
    /// Binds a sealed update to its note, key version and update id, under
    /// `domain`: `sync/update/padded` for what is sealed now, `sync/update`
    /// for what apps before padding sealed.
    fn sync_aad(domain: &str, note_id: &str, version: u32, id: &UpdateId) -> Vec<u8> {
        aad(domain, &[note_id.as_bytes(), &version.to_be_bytes(), &id.0])
    }

    /// Seals a CRDT update for the server.
    pub fn seal_update(
        &self,
        note_id: &str,
        id: &UpdateId,
        data: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        self.seal_update_after(note_id, id, data, 0)
    }

    /// Seals a signed edit for the server, its first `fixed` bytes (the
    /// signatures and pass, the same size whatever the edit says) left out
    /// of the padding's rounding, so short edits still share one size (see
    /// [`crate::pad_after`]). Opens with [`NoteKey::open_update`] as any.
    pub fn seal_update_after(
        &self,
        note_id: &str,
        id: &UpdateId,
        data: &[u8],
        fixed: usize,
    ) -> Result<Vec<u8>, CryptoError> {
        let sealed = seal_padded_after(
            &self.key,
            &Self::sync_aad("sync/update/padded", note_id, self.version, id),
            &Self::sync_aad("sync/update", note_id, self.version, id),
            data,
            fixed,
            sync_ceiling(data.len()),
        )?;
        Ok(join(self.version, id, sealed))
    }

    /// Opens a blob from [`NoteKey::seal_update`]. The caller picks the key
    /// whose version matches [`split_update`].
    pub fn open_update(&self, note_id: &str, blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (version, id, sealed) = split_update(blob)?;
        if version != self.version {
            return Err(CryptoError::Decrypt);
        }
        open_padded(
            &self.key,
            &Self::sync_aad("sync/update/padded", note_id, version, &id),
            &Self::sync_aad("sync/update", note_id, version, &id),
            sealed,
        )
    }
}

/// Key for the manifest: the encrypted list of a person's folders and notes
/// (with their wrapped keys) that lets a new device rebuild the vault.
pub struct ManifestKey(Key32);

impl MasterKey {
    /// The key that seals this account's private manifest on the server.
    pub fn manifest_key(&self) -> ManifestKey {
        ManifestKey(self.derive("sync/manifest"))
    }
}

impl ManifestKey {
    /// Binds a sealed manifest entry to its update id, under `domain`
    /// (`sync/manifest/padded` now, `sync/manifest` before padding).
    fn aad(domain: &str, id: &UpdateId) -> Vec<u8> {
        aad(domain, &[&id.0])
    }

    /// Seals one manifest entry under its update id (key version 0),
    /// padded so its size says less about what changed.
    pub fn seal(&self, id: &UpdateId, data: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let sealed = seal_padded(
            &self.0,
            &Self::aad("sync/manifest/padded", id),
            &Self::aad("sync/manifest", id),
            data,
            sync_ceiling(data.len()),
        )?;
        Ok(join(0, id, sealed))
    }

    /// Opens a manifest entry, refusing anything not sealed as one.
    pub fn open(&self, blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (version, id, sealed) = split_update(blob)?;
        if version != 0 {
            return Err(CryptoError::Decrypt);
        }
        open_padded(
            &self.0,
            &Self::aad("sync/manifest/padded", &id),
            &Self::aad("sync/manifest", &id),
            sealed,
        )
    }
}

impl ManifestKey {
    /// The AAD of a deletion receipt: the document it speaks for, under a
    /// domain no manifest entry uses.
    fn receipt_aad(doc: &DocId) -> Vec<u8> {
        aad("sync/manifest/deleted", &[&doc.0])
    }

    /// A deletion receipt for `doc`: proof, for this account's other
    /// devices, that one of them deleted the document for good. The server
    /// keeps it with the deleted id and hands it to the owner's devices that
    /// still follow the note. Only a holder of the account's master key can
    /// make one, so neither the server nor a member of a shared note can
    /// make a device drop a note that was never deleted.
    pub fn seal_receipt(&self, doc: &DocId) -> Result<Vec<u8>, CryptoError> {
        aead::seal(&self.0, &Self::receipt_aad(doc), &[])
    }

    /// Whether `receipt` is this account's deletion receipt for `doc` (see
    /// [`ManifestKey::seal_receipt`]).
    pub fn opens_receipt(&self, doc: &DocId, receipt: &[u8]) -> bool {
        aead::open(&self.0, &Self::receipt_aad(doc), receipt).is_ok_and(|plain| plain.is_empty())
    }
}

impl std::fmt::Debug for ManifestKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ManifestKey(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, VerifyingKey};
    use qn_sync_proto::Fixed;

    /// A deletion receipt speaks for one document of one account: another
    /// document, another account or a forged blob does not pass.
    #[test]
    fn a_deletion_receipt_speaks_for_one_document_of_one_account() {
        let mine = MasterKey::generate().unwrap().manifest_key();
        let theirs = MasterKey::generate().unwrap().manifest_key();
        let (doc, other) = (Fixed([1; 16]), Fixed([2; 16]));
        let receipt = mine.seal_receipt(&doc).unwrap();
        assert!(receipt.len() <= qn_sync_proto::MAX_DELETE_RECEIPT);
        assert!(mine.opens_receipt(&doc, &receipt));
        assert!(!mine.opens_receipt(&other, &receipt));
        assert!(!theirs.opens_receipt(&doc, &receipt));
        assert!(!mine.opens_receipt(&doc, &[0; 40]));
        assert!(!mine.opens_receipt(&doc, &[]));
    }

    /// The ML-DSA-87 twins sign the very bytes their Ed25519 originals
    /// sign, each under its own tag, so one never passes for another, and
    /// only this identity's ML-DSA key checks them.
    #[test]
    fn the_ml_dsa_twins_sign_the_same_bytes() {
        let id = Identity::from_master(&MasterKey::generate().unwrap());
        let other = Identity::from_master(&MasterKey::generate().unwrap());
        let (dsa, account, dev) = (id.dsa_key(), id.account_id(), [7u8; 32]);
        let cert = id.certify_device_pq(&dev).unwrap();
        let revoke = id.sign_device_revoke_pq(&dev).unwrap();
        let close = id.sign_account_close_pq().unwrap();
        let delete = id.sign_account_delete_pq().unwrap();
        let cert_bytes = device_cert_bytes(&account, &dev);
        let revoke_bytes = device_revoke_bytes(&account, &dev);
        let close_bytes = account_close_bytes(&account);
        dsa.verify(&cert_bytes, &cert).unwrap();
        dsa.verify(&revoke_bytes, &revoke).unwrap();
        dsa.verify(&close_bytes, &close).unwrap();
        let delete_bytes = account_delete_bytes(&account);
        dsa.verify(&delete_bytes, &delete).unwrap();
        // A close does not pass for a deletion, nor the other way.
        assert!(dsa.verify(&delete_bytes, &close).is_err());
        assert!(dsa.verify(&close_bytes, &delete).is_err());
        // A certificate does not pass for a revocation, nor the other way.
        assert!(dsa.verify(&revoke_bytes, &cert).is_err());
        assert!(dsa.verify(&cert_bytes, &revoke).is_err());
        assert!(dsa.verify(&close_bytes, &cert).is_err());
        // Another device, or another identity's key, does not check.
        assert!(
            dsa.verify(&device_cert_bytes(&account, &[8; 32]), &cert)
                .is_err()
        );
        assert!(other.dsa_key().verify(&cert_bytes, &cert).is_err());
    }

    #[test]
    fn device_cert_and_auth_verify_with_public_keys_only() {
        let mk = MasterKey::generate().unwrap();
        let id = Identity::from_master(&mk);
        let dev = DeviceKey::generate().unwrap();
        let account = id.account_id();
        let cert = id.certify_device(&dev.public());
        let vk = VerifyingKey::from_bytes(&id.public().ed25519).unwrap();
        vk.verify_strict(
            &device_cert_bytes(&account, &dev.public()),
            &Signature::from_bytes(&cert),
        )
        .unwrap();
        let sig = dev.sign_auth("srv", &[1; 32], &[2; 32], &account);
        let dvk = VerifyingKey::from_bytes(&dev.public()).unwrap();
        let msg = auth_transcript("srv", &[1; 32], &[2; 32], &account, &dev.public());
        dvk.verify_strict(&msg, &Signature::from_bytes(&sig))
            .unwrap();
        // Same transcript for another server fails.
        let other = auth_transcript("evil", &[1; 32], &[2; 32], &account, &dev.public());
        assert!(
            dvk.verify_strict(&other, &Signature::from_bytes(&sig))
                .is_err()
        );
        // The device key survives a round trip through storage.
        let again = DeviceKey::from_bytes(&*dev.to_bytes()).unwrap();
        assert_eq!(again.public(), dev.public());
    }

    #[test]
    fn updates_are_bound_to_note_and_id() {
        let key = NoteKey::generate().unwrap();
        let id = Fixed([7; 16]);
        let blob = key.seal_update("n1", &id, b"loro bytes").unwrap();
        let (v, got_id, _) = split_update(&blob).unwrap();
        assert_eq!((v, got_id), (1, id));
        assert_eq!(key.open_update("n1", &blob).unwrap(), b"loro bytes");
        assert!(key.open_update("n2", &blob).is_err());
        // Swapping the update id in the clear prefix breaks the AAD.
        let mut swapped = blob.clone();
        swapped[4] ^= 1;
        assert!(key.open_update("n1", &swapped).is_err());
        let rotated = key.rotate().unwrap();
        assert!(rotated.open_update("n1", &blob).is_err());
        assert!(split_update(&blob[..10]).is_err());
    }

    #[test]
    fn synced_blobs_are_padded_and_older_unpadded_ones_still_open() {
        let key = NoteKey::generate().unwrap();
        let id = Fixed([7; 16]);
        // A one-letter edit and a paragraph seal to the same size.
        let short = key.seal_update("n1", &id, b"a").unwrap();
        let long = key.seal_update("n1", &id, &[b'x'; 400]).unwrap();
        assert_eq!(short.len(), long.len());
        assert_eq!(short.len(), BLOB_OVERHEAD + crate::PAD_FLOOR);
        assert_eq!(key.open_update("n1", &long).unwrap(), vec![b'x'; 400]);
        // The manifest too.
        let mk = MasterKey::generate().unwrap();
        assert_eq!(
            mk.manifest_key().seal(&id, b"m").unwrap().len(),
            BLOB_OVERHEAD + crate::PAD_FLOOR
        );
    }

    /// Blobs sealed by v0.9.40 (merge base 88020e2, before padding), with
    /// fixed keys, recorded once and pasted here: the reference does not go
    /// through the helpers this change edits.
    mod sealed_before_padding {
        /// `NoteKey { key: [7; 32], version: 3 }.seal_update("n1", [7; 16], "antes")`.
        pub const UPDATE: &str = "AAAAAwcHBwcHBwcHBwcHBwcHBwfBU++8Izn8/PulW0w9eErMjDJTfpmNnZgS3lyQ0UyykwhEcCFD7FXt5szbFQw=";
        /// `MasterKey([8; 32]).manifest_key().seal([7; 16], "m")`.
        pub const MANIFEST: &str =
            "AAAAAAcHBwcHBwcHBwcHBwcHBwcpNT4DVsrHiKN6XI1UMMfw6Z3JI+kF1ktjbmzBjcXyd4+g91LrEMKlpA==";
    }

    /// Decodes a fixture.
    fn b64(s: &str) -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(s).unwrap()
    }

    #[test]
    fn blobs_sealed_before_padding_still_open() {
        let key = NoteKey {
            key: Key32::from_bytes([7; 32]),
            version: 3,
        };
        let update = b64(sealed_before_padding::UPDATE);
        assert_eq!(key.open_update("n1", &update).unwrap(), b"antes");
        assert!(key.open_update("n2", &update).is_err());
        let manifest = MasterKey(Key32::from_bytes([8; 32])).manifest_key();
        assert_eq!(
            manifest
                .open(&b64(sealed_before_padding::MANIFEST))
                .unwrap(),
            b"m"
        );
    }

    #[test]
    fn padding_never_pushes_a_blob_over_the_limit_it_fell_under() {
        let key = NoteKey::generate().unwrap();
        let seal_len = |len: usize| {
            let blob = key
                .seal_update("n1", &Fixed([1; 16]), &vec![0u8; len])
                .unwrap();
            assert_eq!(key.open_update("n1", &blob).unwrap().len(), len);
            blob.len()
        };
        // Just under the update limit: padding stops at the limit.
        let len = MAX_UPDATE - BLOB_OVERHEAD - 10;
        assert_eq!(sync_ceiling(len), MAX_UPDATE - BLOB_OVERHEAD);
        assert_eq!(seal_len(len), MAX_UPDATE);
        // Exactly the largest update the server took before padding: no
        // room for the marker, so it goes unpadded and stays at the limit.
        let len = MAX_UPDATE - BLOB_OVERHEAD;
        assert_eq!(sync_ceiling(len), MAX_UPDATE - BLOB_OVERHEAD);
        assert_eq!(seal_len(len), MAX_UPDATE);
        // A base bigger than an update pads up to the base limit at most,
        // and the largest base the server took still fits.
        assert_eq!(sync_ceiling(MAX_UPDATE), MAX_BASE - BLOB_OVERHEAD);
        assert_eq!(seal_len(MAX_BASE - BLOB_OVERHEAD - 5), MAX_BASE);
        assert_eq!(seal_len(MAX_BASE - BLOB_OVERHEAD), MAX_BASE);
    }

    #[test]
    fn manifest_needs_the_same_master_key() {
        let mk = MasterKey::generate().unwrap();
        let blob = mk.manifest_key().seal(&Fixed([1; 16]), b"m").unwrap();
        assert_eq!(mk.manifest_key().open(&blob).unwrap(), b"m");
        let other = MasterKey::generate().unwrap();
        assert!(other.manifest_key().open(&blob).is_err());
    }
}
