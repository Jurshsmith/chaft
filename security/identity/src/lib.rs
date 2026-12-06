mod kdf_cache;
mod peer_invites;
mod persistence;
mod verification;

#[cfg(test)]
mod tests;

use std::{fmt, fs, path::Path};

use chaft_crypto::CryptoError;
use chaft_types::{DeviceId, SignableEvent, SignedEvent, SignedTrustSnapshot, TrustSnapshot};
use ed25519_dalek::{Signer, SigningKey};
use getrandom::SysRng;
use rand_core::UnwrapErr;
use thiserror::Error;
use zeroize::Zeroizing;

pub use crate::kdf_cache::clear_identity_kdf_cache;
pub use crate::peer_invites::{validate_peer_invite_capability_key, verify_peer_invite_claim};
pub use crate::verification::{
    detached_signing_bytes_v2, ed25519_verifying_key_from_seed, event_signing_bytes_v2,
    generate_ed25519_keypair, sign_raw_ed25519, trust_snapshot_signing_bytes_v2,
    verify_detached_signature, verify_detached_signature_v2, verify_device_detached_signature,
    verify_device_detached_signature_v2, verify_event, verify_event_v1_or_v2, verify_event_v2,
    verify_raw_ed25519_strict, verify_self_contained_event, verify_self_contained_event_v2,
    verify_self_contained_trust_snapshot, verify_self_contained_trust_snapshot_v2,
};

use crate::{
    kdf_cache::{
        ENCRYPTED_IDENTITY_STORAGE, EncryptedStorageProbe, PersistedDeviceIdentity,
        PersistedEncryptedDeviceIdentity, decrypt_persisted_identity, encrypt_persisted_identity,
    },
    persistence::{
        decode_hex_32, encode_hex, read_identity_file, validate_identity_passphrase,
        validate_identity_path, write_identity_file, write_new_identity_file,
    },
    verification::{validate_trust_snapshot_root, validate_trust_snapshot_root_v2},
};

#[derive(Debug, Error)]
pub enum IdentityError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("identity serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("invalid signing key")]
    InvalidSigningKey,
    #[error("invalid verifying key")]
    InvalidVerifyingKey,
    #[error("invalid signature")]
    InvalidSignature,
    #[error("event id does not match event content and signature")]
    EventIdMismatch,
    #[error("author public key does not match author device id")]
    DeviceIdMismatch,
    #[error("persisted identity device id does not match signing key")]
    PersistedDeviceIdMismatch,
    #[error("trust snapshot root event is invalid")]
    InvalidTrustSnapshotRoot,
    #[error("trust snapshot signer does not match workspace root owner")]
    TrustSnapshotSignerMismatch,
    #[error("encrypted identity passphrase is required")]
    EncryptedIdentityPassphraseRequired,
    #[error(
        "plaintext device identity file is not allowed when an encryption passphrase is provided"
    )]
    PlaintextIdentityNotAllowedWithPassphrase,
    #[error("encrypted identity passphrase is too large ({actual_bytes} bytes, max {max_bytes})")]
    EncryptedIdentityPassphraseTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("encrypted identity schema or KDF is unsupported")]
    UnsupportedEncryptedIdentity,
    #[error("encrypted identity contents do not match metadata")]
    InvalidEncryptedIdentity,
    #[error("identity encryption error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("identity KDF failed: {0}")]
    Kdf(String),
    #[error("identity file is too large ({actual_bytes} bytes, max {max_bytes})")]
    IdentityFileTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("identity file path is required")]
    IdentityPathRequired,
    #[error("identity file path is too large ({actual_bytes} bytes, max {max_bytes})")]
    IdentityPathTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
}

#[derive(Clone)]
pub struct DeviceIdentity {
    device_id: DeviceId,
    signing_key: SigningKey,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceIdentity")
            .field("device_id", &self.device_id)
            .field("signing_key", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone)]
pub struct InvitationCapability {
    signing_key: SigningKey,
}

impl fmt::Debug for InvitationCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InvitationCapability")
            .field("signing_key", &"[REDACTED]")
            .finish()
    }
}

impl InvitationCapability {
    pub fn generate() -> Self {
        let mut rng = UnwrapErr(SysRng);
        Self {
            signing_key: SigningKey::generate(&mut rng),
        }
    }

    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self {
            signing_key: SigningKey::from_bytes(&bytes),
        }
    }

    pub fn secret_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }

    pub fn secret_bytes_zeroizing(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.signing_key.to_bytes())
    }

    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        self.signing_key.sign(bytes).to_bytes().to_vec()
    }
}

impl DeviceIdentity {
    pub fn generate() -> Self {
        let mut rng = UnwrapErr(SysRng);
        let signing_key = SigningKey::generate(&mut rng);
        Self::from_signing_key(signing_key)
    }

    pub fn from_signing_key_bytes(bytes: [u8; 32]) -> Self {
        Self::from_signing_key(SigningKey::from_bytes(&bytes))
    }

    fn from_signing_key(signing_key: SigningKey) -> Self {
        let device_id = DeviceId::from_public_key_bytes(&signing_key.verifying_key().to_bytes());

        Self {
            device_id,
            signing_key,
        }
    }

    pub fn device_id(&self) -> &DeviceId {
        &self.device_id
    }

    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn signing_key_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }

    pub fn signing_key_bytes_zeroizing(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.signing_key.to_bytes())
    }

    pub fn sign_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        self.signing_key.sign(bytes).to_bytes().to_vec()
    }

    pub fn sign_detached_v2(&self, domain: &str, bytes: &[u8]) -> Vec<u8> {
        let message = detached_signing_bytes_v2(domain, bytes);
        self.signing_key.sign(&message).to_bytes().to_vec()
    }

    pub fn load_or_generate(path: impl AsRef<Path>) -> Result<Self, IdentityError> {
        Self::load_or_generate_with_passphrase(path, None)
    }

    pub fn load_or_generate_with_passphrase(
        path: impl AsRef<Path>,
        passphrase: Option<&str>,
    ) -> Result<Self, IdentityError> {
        let path = path.as_ref();
        validate_identity_path(path)?;
        validate_identity_passphrase(passphrase)?;
        if path.exists() {
            Self::load_from_file_with_passphrase(path, passphrase)
        } else {
            let identity = Self::generate();
            let bytes = identity.persisted_bytes(passphrase)?;
            if write_new_identity_file(path, &bytes)? {
                Ok(identity)
            } else {
                Self::load_from_file_with_passphrase(path, passphrase)
            }
        }
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, IdentityError> {
        Self::load_from_file_with_passphrase(path, None)
    }

    pub fn load_from_file_with_passphrase(
        path: impl AsRef<Path>,
        passphrase: Option<&str>,
    ) -> Result<Self, IdentityError> {
        validate_identity_path(path.as_ref())?;
        validate_identity_passphrase(passphrase)?;
        let bytes = read_identity_file(path.as_ref())?;
        if let Ok(probe) = serde_json::from_slice::<EncryptedStorageProbe>(&bytes)
            && let Some(storage) = probe.storage
        {
            if storage != ENCRYPTED_IDENTITY_STORAGE {
                return Err(IdentityError::UnsupportedEncryptedIdentity);
            }
            let encrypted: PersistedEncryptedDeviceIdentity = serde_json::from_slice(&bytes)?;
            return Self::from_encrypted_persisted(encrypted, passphrase);
        }

        let persisted: PersistedDeviceIdentity = serde_json::from_slice(&bytes)?;
        if passphrase.is_some() {
            return Err(IdentityError::PlaintextIdentityNotAllowedWithPassphrase);
        }
        Self::from_persisted(persisted)
    }

    fn from_persisted(persisted: PersistedDeviceIdentity) -> Result<Self, IdentityError> {
        if persisted.schema_version != 1 {
            return Err(IdentityError::InvalidSigningKey);
        }

        let key_bytes = decode_hex_32(&persisted.ed25519_signing_key_hex)?;
        let identity = Self::from_signing_key_bytes(*key_bytes);
        if identity.device_id != persisted.device_id {
            return Err(IdentityError::PersistedDeviceIdMismatch);
        }
        Ok(identity)
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), IdentityError> {
        self.save_to_file_with_passphrase(path, None)
    }

    pub fn save_to_file_with_passphrase(
        &self,
        path: impl AsRef<Path>,
        passphrase: Option<&str>,
    ) -> Result<(), IdentityError> {
        let path = path.as_ref();
        validate_identity_path(path)?;
        validate_identity_passphrase(passphrase)?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }

        let bytes = self.persisted_bytes(passphrase)?;
        write_identity_file(path, &bytes)
    }

    fn persisted_bytes(
        &self,
        passphrase: Option<&str>,
    ) -> Result<Zeroizing<Vec<u8>>, IdentityError> {
        let signing_key_bytes = self.signing_key_bytes_zeroizing();
        let persisted = PersistedDeviceIdentity {
            schema_version: 1,
            device_id: self.device_id.clone(),
            ed25519_signing_key_hex: encode_hex(&*signing_key_bytes),
        };
        Ok(Zeroizing::new(match passphrase {
            Some(passphrase) if !passphrase.trim().is_empty() => {
                serde_json::to_vec_pretty(&encrypt_persisted_identity(&persisted, passphrase)?)?
            }
            Some(_) => return Err(IdentityError::EncryptedIdentityPassphraseRequired),
            None => serde_json::to_vec_pretty(&persisted)?,
        }))
    }

    fn from_encrypted_persisted(
        encrypted: PersistedEncryptedDeviceIdentity,
        passphrase: Option<&str>,
    ) -> Result<Self, IdentityError> {
        let persisted = decrypt_persisted_identity(encrypted, passphrase)?;
        Self::from_persisted(persisted)
    }

    pub fn sign_event(&self, event: SignableEvent) -> SignedEvent {
        let signature = self.signing_key.sign(&event.signing_bytes());
        SignedEvent::from_author_signature(
            event,
            self.verifying_key_bytes().to_vec(),
            signature.to_bytes().to_vec(),
        )
    }

    pub fn sign_event_v2(&self, mut event: SignableEvent) -> SignedEvent {
        if event.schema_version < chaft_types::SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
            event.schema_version = chaft_types::SIGNABLE_EVENT_SCHEMA_VERSION_V2;
        }
        self.sign_event(event)
    }

    pub fn sign_trust_snapshot(
        &self,
        snapshot: TrustSnapshot,
        root_event: SignedEvent,
    ) -> Result<SignedTrustSnapshot, IdentityError> {
        if self.device_id != snapshot.root_author_device_id {
            return Err(IdentityError::TrustSnapshotSignerMismatch);
        }
        validate_trust_snapshot_root(&snapshot, &root_event)?;
        let signature = self.signing_key.sign(&snapshot.signing_bytes());
        Ok(SignedTrustSnapshot {
            snapshot,
            root_event,
            author_public_key: self.verifying_key_bytes().to_vec(),
            signature: signature.to_bytes().to_vec(),
        })
    }

    pub fn sign_trust_snapshot_v2(
        &self,
        snapshot: TrustSnapshot,
        root_event: SignedEvent,
    ) -> Result<SignedTrustSnapshot, IdentityError> {
        if self.device_id != snapshot.root_author_device_id {
            return Err(IdentityError::TrustSnapshotSignerMismatch);
        }
        validate_trust_snapshot_root_v2(&snapshot, &root_event)?;
        let message = trust_snapshot_signing_bytes_v2(&snapshot);
        let signature = self.signing_key.sign(&message);
        Ok(SignedTrustSnapshot {
            snapshot,
            root_event,
            author_public_key: self.verifying_key_bytes().to_vec(),
            signature: signature.to_bytes().to_vec(),
        })
    }
}
