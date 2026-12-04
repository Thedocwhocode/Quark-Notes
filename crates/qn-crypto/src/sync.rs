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
    AccountId, UpdateId, account_close_bytes, account_id, auth_transcript, device_cert_bytes,
    device_revoke_bytes,
};

use crate::{CryptoError, Identity, Key32, MasterKey, NoteKey, PublicIdentity, aad, open, seal};

const HEADER_LEN: usize = 4 + 16;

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
    /// Binds a sealed update to its note, key version and update id.
    fn sync_aad(note_id: &str, version: u32, id: &UpdateId) -> Vec<u8> {
        aad(
            "sync/update",
            &[note_id.as_bytes(), &version.to_be_bytes(), &id.0],
        )
    }

    /// Seals a CRDT update for the server.
    pub fn seal_update(
        &self,
        note_id: &str,
        id: &UpdateId,
        data: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let sealed = seal(&self.key, &Self::sync_aad(note_id, self.version, id), data)?;
        Ok(join(self.version, id, sealed))
    }

    /// Opens a blob from [`NoteKey::seal_update`]. The caller picks the key
    /// whose version matches [`split_update`].
    pub fn open_update(&self, note_id: &str, blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (version, id, sealed) = split_update(blob)?;
        if version != self.version {
            return Err(CryptoError::Decrypt);
        }
        open(&self.key, &Self::sync_aad(note_id, version, &id), sealed)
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
    /// Binds a sealed manifest entry to its update id.
    fn aad(id: &UpdateId) -> Vec<u8> {
        aad("sync/manifest", &[&id.0])
    }

    /// Seals one manifest entry under its update id (key version 0).
    pub fn seal(&self, id: &UpdateId, data: &[u8]) -> Result<Vec<u8>, CryptoError> {
        Ok(join(0, id, seal(&self.0, &Self::aad(id), data)?))
    }

    /// Opens a manifest entry, refusing anything not sealed as one.
    pub fn open(&self, blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (version, id, sealed) = split_update(blob)?;
        if version != 0 {
            return Err(CryptoError::Decrypt);
        }
        open(&self.0, &Self::aad(&id), sealed)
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
    fn manifest_needs_the_same_master_key() {
        let mk = MasterKey::generate().unwrap();
        let blob = mk.manifest_key().seal(&Fixed([1; 16]), b"m").unwrap();
        assert_eq!(mk.manifest_key().open(&blob).unwrap(), b"m");
        let other = MasterKey::generate().unwrap();
        assert!(other.manifest_key().open(&blob).is_err());
    }
}
