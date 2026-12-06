use std::{
    collections::VecDeque,
    fmt,
    sync::{Mutex, OnceLock},
};

use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{
    ContentKey, SealedPayload, encode_length_prefixed_aad, open_aes_256_gcm_siv_with_aad_zeroizing,
    seal_aes_256_gcm_siv,
};
use chaft_types::DeviceId;
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::{IdentityError, persistence::validate_identity_passphrase};

pub(crate) const ENCRYPTED_IDENTITY_SCHEMA_VERSION: u32 = 1;
pub(crate) const ENCRYPTED_IDENTITY_STORAGE: &str = "argon2id-aes-256-gcm-siv";
const ENCRYPTED_IDENTITY_KDF_ARGON2ID: &str = "argon2id";
const ENCRYPTED_IDENTITY_KDF_CONTEXT: &str = "Chaft device identity file v1";
const ENCRYPTED_IDENTITY_SALT_LEN: usize = 16;
const ENCRYPTED_IDENTITY_KEY_LEN: usize = 32;
const ENCRYPTED_IDENTITY_ARGON2_MEMORY_COST_KIB: u32 = 64 * 1024;
const ENCRYPTED_IDENTITY_ARGON2_TIME_COST: u32 = 3;
const ENCRYPTED_IDENTITY_ARGON2_PARALLELISM: u32 = 1;
const ENCRYPTED_IDENTITY_KDF_OUTPUT_LEN: u32 = ENCRYPTED_IDENTITY_KEY_LEN as u32;

const IDENTITY_KDF_CACHE_MAX_ENTRIES: usize = 32;
const IDENTITY_KDF_CACHE_CONTEXT: &str = "dev.chaft.identity-kdf-cache.v1";

const AAD_DOMAIN_DEVICE_IDENTITY_V2: &[u8] = b"chaft:v2:device_identity";
const AAD_DOMAIN_DEVICE_IDENTITY_V1_PREFIX: &[u8] = b"chaft:v1:device_identity:";

struct IdentityKdfCacheEntry {
    cache_key: Zeroizing<[u8; 32]>,
    wrapping_key: Box<Zeroizing<[u8; ENCRYPTED_IDENTITY_KEY_LEN]>>,
}

struct IdentityKdfCacheState {
    generation: u64,
    entries: VecDeque<IdentityKdfCacheEntry>,
}

type IdentityKdfCache = Mutex<IdentityKdfCacheState>;
static IDENTITY_KDF_CACHE: OnceLock<IdentityKdfCache> = OnceLock::new();

fn identity_kdf_cache() -> &'static IdentityKdfCache {
    IDENTITY_KDF_CACHE.get_or_init(|| {
        Mutex::new(IdentityKdfCacheState {
            generation: 0,
            entries: VecDeque::new(),
        })
    })
}

/// Clears all process-cached Argon2id identity wrapping keys, zeroizes them, and
/// advances the cache generation so any in-flight KDF derivations cannot re-insert stale keys.
pub fn clear_identity_kdf_cache() {
    let mut state = identity_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.generation = state.generation.wrapping_add(1);
    let _dropped = std::mem::take(&mut state.entries);
}

#[cfg(test)]
pub(crate) fn identity_kdf_cache_generation() -> u64 {
    let state = identity_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.generation
}

#[cfg(test)]
pub(crate) fn identity_kdf_cache_contains(passphrase: &str, kdf: &EncryptedIdentityKdf) -> bool {
    let cache_key = identity_kdf_cache_key(passphrase, kdf);
    let state = identity_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state
        .entries
        .iter()
        .any(|entry| *entry.cache_key == *cache_key)
}

pub(crate) fn identity_kdf_cache_key(
    passphrase: &str,
    kdf: &EncryptedIdentityKdf,
) -> Zeroizing<[u8; 32]> {
    let mut hasher = blake3::Hasher::new_derive_key(IDENTITY_KDF_CACHE_CONTEXT);
    hasher.update(&(passphrase.len() as u64).to_le_bytes());
    hasher.update(passphrase.as_bytes());
    hasher.update(&(kdf.name.len() as u64).to_le_bytes());
    hasher.update(kdf.name.as_bytes());
    hasher.update(&(kdf.context.len() as u64).to_le_bytes());
    hasher.update(kdf.context.as_bytes());
    hasher.update(&(kdf.salt.len() as u64).to_le_bytes());
    hasher.update(&kdf.salt);
    hasher.update(&kdf.memory_cost_kib.to_le_bytes());
    hasher.update(&kdf.time_cost.to_le_bytes());
    hasher.update(&kdf.parallelism.to_le_bytes());
    hasher.update(&kdf.output_len.to_le_bytes());
    Zeroizing::new(*hasher.finalize().as_bytes())
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub(crate) struct PersistedDeviceIdentity {
    #[zeroize(skip)]
    pub(crate) schema_version: u32,
    #[zeroize(skip)]
    pub(crate) device_id: DeviceId,
    pub(crate) ed25519_signing_key_hex: String,
}

impl fmt::Debug for PersistedDeviceIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedDeviceIdentity")
            .field("schema_version", &self.schema_version)
            .field("device_id", &self.device_id)
            .field("ed25519_signing_key_hex", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EncryptedStorageProbe {
    pub(crate) storage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PersistedEncryptedDeviceIdentity {
    pub(crate) schema_version: u32,
    pub(crate) storage: String,
    pub(crate) device_id: DeviceId,
    pub(crate) kdf: EncryptedIdentityKdf,
    pub(crate) sealed_payload: SealedPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct EncryptedIdentityKdf {
    pub(crate) name: String,
    pub(crate) context: String,
    pub(crate) salt: Vec<u8>,
    pub(crate) memory_cost_kib: u32,
    pub(crate) time_cost: u32,
    pub(crate) parallelism: u32,
    pub(crate) output_len: u32,
}

pub(crate) fn encrypt_persisted_identity(
    persisted: &PersistedDeviceIdentity,
    passphrase: &str,
) -> Result<PersistedEncryptedDeviceIdentity, IdentityError> {
    let mut salt = [0u8; ENCRYPTED_IDENTITY_SALT_LEN];
    UnwrapErr(SysRng).fill_bytes(&mut salt);
    let kdf = EncryptedIdentityKdf {
        name: ENCRYPTED_IDENTITY_KDF_ARGON2ID.to_owned(),
        context: ENCRYPTED_IDENTITY_KDF_CONTEXT.to_owned(),
        salt: salt.to_vec(),
        memory_cost_kib: ENCRYPTED_IDENTITY_ARGON2_MEMORY_COST_KIB,
        time_cost: ENCRYPTED_IDENTITY_ARGON2_TIME_COST,
        parallelism: ENCRYPTED_IDENTITY_ARGON2_PARALLELISM,
        output_len: ENCRYPTED_IDENTITY_KDF_OUTPUT_LEN,
    };
    let derived = derive_encrypted_identity_key_with_generation(passphrase, &kdf)?;
    let aad = encrypted_identity_aad_v2(
        &persisted.device_id,
        &kdf,
        ENCRYPTED_IDENTITY_SCHEMA_VERSION,
        ENCRYPTED_IDENTITY_STORAGE,
    );
    let plaintext = Zeroizing::new(serde_json::to_vec(persisted)?);
    let sealed_payload = seal_aes_256_gcm_siv(
        encrypted_identity_key_id(&persisted.device_id),
        &derived.wrapping_key,
        &plaintext,
        &aad,
    )?;
    if !derived.from_cache {
        commit_identity_kdf_cache_entry(
            derived.cache_key,
            &derived.wrapping_key,
            derived.start_gen,
        );
    }

    Ok(PersistedEncryptedDeviceIdentity {
        schema_version: ENCRYPTED_IDENTITY_SCHEMA_VERSION,
        storage: ENCRYPTED_IDENTITY_STORAGE.to_owned(),
        device_id: persisted.device_id.clone(),
        kdf,
        sealed_payload,
    })
}

pub(crate) fn decrypt_persisted_identity(
    encrypted: PersistedEncryptedDeviceIdentity,
    passphrase: Option<&str>,
) -> Result<PersistedDeviceIdentity, IdentityError> {
    if encrypted.storage != ENCRYPTED_IDENTITY_STORAGE
        || encrypted.schema_version != ENCRYPTED_IDENTITY_SCHEMA_VERSION
    {
        return Err(IdentityError::UnsupportedEncryptedIdentity);
    }
    validate_identity_passphrase(passphrase)?;
    let Some(passphrase) = passphrase else {
        return Err(IdentityError::EncryptedIdentityPassphraseRequired);
    };

    let derived = derive_encrypted_identity_key_with_generation(passphrase, &encrypted.kdf)?;
    let expected_aad = if encrypted
        .sealed_payload
        .aad
        .starts_with(AAD_DOMAIN_DEVICE_IDENTITY_V1_PREFIX)
    {
        encrypted_identity_aad_v1(
            &encrypted.device_id,
            encrypted.kdf.name.as_str(),
            encrypted.kdf.context.as_str(),
            &encrypted.kdf.salt,
        )
    } else {
        encrypted_identity_aad_v2(
            &encrypted.device_id,
            &encrypted.kdf,
            encrypted.schema_version,
            &encrypted.storage,
        )
    };
    let plaintext = open_aes_256_gcm_siv_with_aad_zeroizing(
        &derived.wrapping_key,
        &encrypted.sealed_payload,
        &expected_aad,
    )?;
    let persisted = serde_json::from_slice::<PersistedDeviceIdentity>(&plaintext)?;
    if persisted.device_id != encrypted.device_id {
        return Err(IdentityError::InvalidEncryptedIdentity);
    }
    if !derived.from_cache {
        commit_identity_kdf_cache_entry(
            derived.cache_key,
            &derived.wrapping_key,
            derived.start_gen,
        );
    }
    Ok(persisted)
}

pub(crate) struct DerivedIdentityKey {
    pub(crate) wrapping_key: ContentKey,
    pub(crate) cache_key: Zeroizing<[u8; 32]>,
    pub(crate) start_gen: u64,
    pub(crate) from_cache: bool,
}

pub(crate) fn derive_encrypted_identity_key_with_generation(
    passphrase: &str,
    kdf: &EncryptedIdentityKdf,
) -> Result<DerivedIdentityKey, IdentityError> {
    if kdf.name != ENCRYPTED_IDENTITY_KDF_ARGON2ID
        || kdf.context != ENCRYPTED_IDENTITY_KDF_CONTEXT
        || kdf.salt.len() != ENCRYPTED_IDENTITY_SALT_LEN
        || kdf.memory_cost_kib < ENCRYPTED_IDENTITY_ARGON2_MEMORY_COST_KIB
        || kdf.memory_cost_kib > 512 * 1024
        || kdf.time_cost < ENCRYPTED_IDENTITY_ARGON2_TIME_COST
        || kdf.time_cost > 32
        || kdf.parallelism < 1
        || kdf.parallelism > 16
        || kdf.output_len != ENCRYPTED_IDENTITY_KDF_OUTPUT_LEN
    {
        return Err(IdentityError::UnsupportedEncryptedIdentity);
    }

    let cache_key = identity_kdf_cache_key(passphrase, kdf);
    let start_gen = {
        let state = identity_kdf_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = state
            .entries
            .iter()
            .find(|entry| *entry.cache_key == *cache_key)
        {
            return Ok(DerivedIdentityKey {
                wrapping_key: ContentKey::from_bytes(**entry.wrapping_key),
                cache_key,
                start_gen: state.generation,
                from_cache: true,
            });
        }
        state.generation
    };

    let params = Params::new(
        kdf.memory_cost_kib,
        kdf.time_cost,
        kdf.parallelism,
        Some(kdf.output_len as usize),
    )
    .map_err(|error| IdentityError::Kdf(format!("{error:?}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut bytes = Zeroizing::new([0u8; ENCRYPTED_IDENTITY_KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), &kdf.salt, &mut *bytes)
        .map_err(|error| IdentityError::Kdf(format!("{error:?}")))?;
    Ok(DerivedIdentityKey {
        wrapping_key: ContentKey::from_bytes(*bytes),
        cache_key,
        start_gen,
        from_cache: false,
    })
}

pub(crate) fn commit_identity_kdf_cache_entry(
    cache_key: Zeroizing<[u8; 32]>,
    wrapping_key: &ContentKey,
    start_gen: u64,
) {
    let mut state = identity_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.generation != start_gen {
        return;
    }
    if !state
        .entries
        .iter()
        .any(|entry| *entry.cache_key == *cache_key)
    {
        if state.entries.len() >= IDENTITY_KDF_CACHE_MAX_ENTRIES {
            state.entries.pop_front();
        }
        state.entries.push_back(IdentityKdfCacheEntry {
            cache_key,
            wrapping_key: Box::new(Zeroizing::new(*wrapping_key.as_bytes())),
        });
    }
}

pub(crate) fn encrypted_identity_aad_v1(
    device_id: &DeviceId,
    kdf_name: &str,
    kdf_context: &str,
    salt: &[u8],
) -> Vec<u8> {
    let mut aad = format!(
        "chaft:v1:device_identity:{}:{}:{}:",
        device_id.0, kdf_name, kdf_context
    )
    .into_bytes();
    aad.extend_from_slice(salt);
    aad
}

pub(crate) fn encrypted_identity_aad_v2(
    device_id: &DeviceId,
    kdf: &EncryptedIdentityKdf,
    schema_version: u32,
    storage: &str,
) -> Vec<u8> {
    let memory_cost = kdf.memory_cost_kib.to_le_bytes();
    let time_cost = kdf.time_cost.to_le_bytes();
    let parallelism = kdf.parallelism.to_le_bytes();
    let output_len = kdf.output_len.to_le_bytes();
    let schema = schema_version.to_le_bytes();
    encode_length_prefixed_aad(
        AAD_DOMAIN_DEVICE_IDENTITY_V2,
        &[
            device_id.0.as_bytes(),
            kdf.name.as_bytes(),
            kdf.context.as_bytes(),
            &kdf.salt,
            &memory_cost,
            &time_cost,
            &parallelism,
            &output_len,
            &schema,
            storage.as_bytes(),
        ],
    )
}

fn encrypted_identity_key_id(device_id: &DeviceId) -> String {
    format!("device-identity:{}", device_id.0)
}
