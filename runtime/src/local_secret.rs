use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{
    ContentKey, SealedPayload, encode_length_prefixed_aad, open_aes_256_gcm_siv_with_aad,
    seal_aes_256_gcm_siv,
};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::RuntimeError;

const LOCAL_SECRET_KDF_CACHE_MAX_ENTRIES: usize = 64;
const LOCAL_SECRET_KDF_CACHE_CONTEXT: &str = "dev.chaft.local-secret-kdf-cache.v1";

type LocalSecretKdfCache = Mutex<VecDeque<([u8; 32], Box<Zeroizing<[u8; LOCAL_SECRET_KEY_LEN]>>)>>;
static LOCAL_SECRET_KDF_CACHE: OnceLock<LocalSecretKdfCache> = OnceLock::new();
static LOCAL_SECRET_KDF_CACHE_GEN: AtomicU64 = AtomicU64::new(0);

fn local_secret_kdf_cache() -> &'static LocalSecretKdfCache {
    LOCAL_SECRET_KDF_CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub(crate) fn clear_local_secret_kdf_cache() {
    let mut cache = local_secret_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    LOCAL_SECRET_KDF_CACHE_GEN.fetch_add(1, Ordering::SeqCst);
    cache.clear();
}

fn local_secret_kdf_cache_key(passphrase: &str, kdf: &LocalSecretKdf) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(LOCAL_SECRET_KDF_CACHE_CONTEXT);
    hasher.update(&(passphrase.len() as u64).to_le_bytes());
    hasher.update(passphrase.as_bytes());
    hasher.update(&(kdf.salt.len() as u64).to_le_bytes());
    hasher.update(&kdf.salt);
    hasher.update(&kdf.memory_cost_kib.to_le_bytes());
    hasher.update(&kdf.time_cost.to_le_bytes());
    hasher.update(&kdf.parallelism.to_le_bytes());
    hasher.update(&kdf.output_len.to_le_bytes());
    *hasher.finalize().as_bytes()
}

const LOCAL_SECRET_SCHEMA_VERSION: u32 = 1;
pub(crate) const LOCAL_SECRET_STORAGE: &str = "argon2id-aes-256-gcm-siv";
const LOCAL_SECRET_KDF_ARGON2ID: &str = "argon2id";
const LOCAL_SECRET_KDF_CONTEXT: &str = "Chaft local secret file v1";
const LOCAL_SECRET_SALT_LEN: usize = 16;
const LOCAL_SECRET_KEY_LEN: usize = 32;
const LOCAL_SECRET_ARGON2_MEMORY_COST_KIB: u32 = 64 * 1024;
const LOCAL_SECRET_ARGON2_TIME_COST: u32 = 3;
const LOCAL_SECRET_ARGON2_PARALLELISM: u32 = 1;
const LOCAL_SECRET_KDF_OUTPUT_LEN: u32 = LOCAL_SECRET_KEY_LEN as u32;

pub(crate) const LOCAL_SECRET_FILE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const LOCAL_SECRET_KIND_WORKSPACE_KEY: &str = "workspace-key";
pub(crate) const LOCAL_SECRET_KIND_CHANNEL_KEY: &str = "channel-key";
pub(crate) const LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE: &str = "openmls-key-package";
pub(crate) const LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP: &str = "openmls-workspace-group";
pub(crate) const LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP: &str = "openmls-channel-group";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedEncryptedLocalSecret {
    schema_version: u32,
    storage: String,
    secret_kind: String,
    path_hint: String,
    kdf: LocalSecretKdf,
    sealed_payload: SealedPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LocalSecretKdf {
    name: String,
    context: String,
    salt: Vec<u8>,
    memory_cost_kib: u32,
    time_cost: u32,
    parallelism: u32,
    output_len: u32,
}

pub(crate) fn encrypt_local_secret(
    secret_kind: &str,
    path_hint: &str,
    passphrase: &str,
    plaintext: &[u8],
) -> Result<Vec<u8>, RuntimeError> {
    if passphrase.trim().is_empty() {
        return Err(RuntimeError::LocalSecretPassphraseRequired);
    }
    let mut salt = [0; LOCAL_SECRET_SALT_LEN];
    UnwrapErr(SysRng).fill_bytes(&mut salt);
    let kdf = LocalSecretKdf {
        name: LOCAL_SECRET_KDF_ARGON2ID.to_owned(),
        context: LOCAL_SECRET_KDF_CONTEXT.to_owned(),
        salt: salt.to_vec(),
        memory_cost_kib: LOCAL_SECRET_ARGON2_MEMORY_COST_KIB,
        time_cost: LOCAL_SECRET_ARGON2_TIME_COST,
        parallelism: LOCAL_SECRET_ARGON2_PARALLELISM,
        output_len: LOCAL_SECRET_KDF_OUTPUT_LEN,
    };
    let (wrapping_key, pending_cache_insert) = derive_local_secret_key(passphrase, &kdf)?;
    let aad = local_secret_aad_v2(secret_kind, path_hint, &kdf);
    let sealed_payload = seal_aes_256_gcm_siv(
        local_secret_key_id(secret_kind, path_hint),
        &wrapping_key,
        plaintext,
        &aad,
    )?;
    if let Some((gen_before, cache_key, raw_key)) = pending_cache_insert {
        insert_local_secret_kdf_cache_if_current(gen_before, cache_key, raw_key);
    }

    Ok(serde_json::to_vec_pretty(&PersistedEncryptedLocalSecret {
        schema_version: LOCAL_SECRET_SCHEMA_VERSION,
        storage: LOCAL_SECRET_STORAGE.to_owned(),
        secret_kind: secret_kind.to_owned(),
        path_hint: path_hint.to_owned(),
        kdf,
        sealed_payload,
    })?)
}

pub(crate) fn open_serialized_local_secret(
    bytes: &[u8],
    secret_kind: &str,
    path_hint: &str,
    passphrase: Option<&str>,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    let Ok(encrypted) = serde_json::from_slice::<PersistedEncryptedLocalSecret>(bytes) else {
        return Ok(None);
    };
    if encrypted.storage != LOCAL_SECRET_STORAGE {
        return Err(RuntimeError::UnsupportedLocalSecretFile);
    }
    open_local_secret(encrypted, secret_kind, path_hint, passphrase).map(Some)
}

fn open_local_secret(
    encrypted: PersistedEncryptedLocalSecret,
    secret_kind: &str,
    path_hint: &str,
    passphrase: Option<&str>,
) -> Result<Vec<u8>, RuntimeError> {
    if encrypted.schema_version != LOCAL_SECRET_SCHEMA_VERSION
        || encrypted.storage != LOCAL_SECRET_STORAGE
        || encrypted.secret_kind != secret_kind
    {
        return Err(RuntimeError::UnsupportedLocalSecretFile);
    }
    let normalized_hint = normalize_path_hint(path_hint);
    let stored_hint_matches = encrypted.path_hint == path_hint
        || normalize_path_hint(&encrypted.path_hint) == normalized_hint;
    if !stored_hint_matches {
        return Err(RuntimeError::InvalidLocalSecretFile);
    }
    let Some(passphrase) = passphrase.filter(|passphrase| !passphrase.trim().is_empty()) else {
        return Err(RuntimeError::LocalSecretPassphraseRequired);
    };

    let (wrapping_key, pending_cache_insert) = derive_local_secret_key(passphrase, &encrypted.kdf)?;
    let aad_v2 = local_secret_aad_v2(secret_kind, &encrypted.path_hint, &encrypted.kdf);
    let aad_v1 = local_secret_aad(secret_kind, &encrypted.path_hint, &encrypted.kdf);
    let aad = if encrypted.sealed_payload.aad == aad_v2 {
        aad_v2
    } else if encrypted.sealed_payload.aad == aad_v1 {
        aad_v1
    } else {
        return Err(RuntimeError::InvalidLocalSecretFile);
    };
    let plaintext = open_aes_256_gcm_siv_with_aad(&wrapping_key, &encrypted.sealed_payload, &aad)?;
    if let Some((gen_before, cache_key, raw_key)) = pending_cache_insert {
        insert_local_secret_kdf_cache_if_current(gen_before, cache_key, raw_key);
    }
    Ok(plaintext)
}

fn normalize_path_hint(hint: &str) -> String {
    hint.replace('\\', "/")
}

type PendingLocalSecretCacheInsert = (u64, [u8; 32], Box<Zeroizing<[u8; LOCAL_SECRET_KEY_LEN]>>);

fn derive_local_secret_key(
    passphrase: &str,
    kdf: &LocalSecretKdf,
) -> Result<(ContentKey, Option<PendingLocalSecretCacheInsert>), RuntimeError> {
    if kdf.name != LOCAL_SECRET_KDF_ARGON2ID
        || kdf.context != LOCAL_SECRET_KDF_CONTEXT
        || kdf.salt.len() != LOCAL_SECRET_SALT_LEN
        || kdf.memory_cost_kib < LOCAL_SECRET_ARGON2_MEMORY_COST_KIB
        || kdf.memory_cost_kib > 512 * 1024
        || kdf.time_cost < LOCAL_SECRET_ARGON2_TIME_COST
        || kdf.time_cost > 32
        || kdf.parallelism < 1
        || kdf.parallelism > 16
        || kdf.output_len != LOCAL_SECRET_KDF_OUTPUT_LEN
    {
        return Err(RuntimeError::UnsupportedLocalSecretFile);
    }

    let cache_key = local_secret_kdf_cache_key(passphrase, kdf);
    {
        let cache = local_secret_kdf_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, cached)) = cache.iter().find(|(key, _)| *key == cache_key) {
            return Ok((ContentKey::from_bytes(***cached), None));
        }
    }

    let gen_before = LOCAL_SECRET_KDF_CACHE_GEN.load(Ordering::SeqCst);
    let params = Params::new(
        kdf.memory_cost_kib,
        kdf.time_cost,
        kdf.parallelism,
        Some(kdf.output_len as usize),
    )
    .map_err(|error| RuntimeError::LocalSecretKdf(format!("{error:?}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut bytes = Zeroizing::new([0u8; LOCAL_SECRET_KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), &kdf.salt, &mut *bytes)
        .map_err(|error| RuntimeError::LocalSecretKdf(format!("{error:?}")))?;
    let key = ContentKey::from_bytes(*bytes);
    Ok((key, Some((gen_before, cache_key, Box::new(bytes)))))
}

fn insert_local_secret_kdf_cache_if_current(
    gen_before: u64,
    cache_key: [u8; 32],
    bytes: Box<Zeroizing<[u8; LOCAL_SECRET_KEY_LEN]>>,
) {
    let mut cache = local_secret_kdf_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if LOCAL_SECRET_KDF_CACHE_GEN.load(Ordering::SeqCst) != gen_before {
        return;
    }
    if !cache.iter().any(|(key, _)| *key == cache_key) {
        if cache.len() >= LOCAL_SECRET_KDF_CACHE_MAX_ENTRIES {
            cache.pop_front();
        }
        cache.push_back((cache_key, bytes));
    }
}

fn local_secret_aad_v2(secret_kind: &str, path_hint: &str, kdf: &LocalSecretKdf) -> Vec<u8> {
    let memory_cost = kdf.memory_cost_kib.to_le_bytes();
    let time_cost = kdf.time_cost.to_le_bytes();
    let parallelism = kdf.parallelism.to_le_bytes();
    let output_len = kdf.output_len.to_le_bytes();
    encode_length_prefixed_aad(
        b"chaft:v2:local_secret",
        &[
            secret_kind.as_bytes(),
            path_hint.as_bytes(),
            kdf.name.as_bytes(),
            kdf.context.as_bytes(),
            &kdf.salt,
            &memory_cost,
            &time_cost,
            &parallelism,
            &output_len,
        ],
    )
}

fn local_secret_aad(secret_kind: &str, path_hint: &str, kdf: &LocalSecretKdf) -> Vec<u8> {
    let mut aad = format!(
        "chaft:v1:local_secret:{}:{}:{}:{}:",
        secret_kind, path_hint, kdf.name, kdf.context
    )
    .into_bytes();
    aad.extend_from_slice(&kdf.salt);
    aad
}

fn local_secret_key_id(secret_kind: &str, path_hint: &str) -> String {
    format!("local-secret:{secret_kind}:{path_hint}")
}

pub(crate) fn openmls_group_secret_kind(path: &Path) -> &'static str {
    if path.file_name().and_then(|name| name.to_str()) == Some("workspace.json") {
        LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP
    } else {
        LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_secret_kdf_accepts_stronger_bounded_params_and_rejects_out_of_bounds() {
        let valid = LocalSecretKdf {
            name: LOCAL_SECRET_KDF_ARGON2ID.to_owned(),
            context: LOCAL_SECRET_KDF_CONTEXT.to_owned(),
            salt: vec![0x33; LOCAL_SECRET_SALT_LEN],
            memory_cost_kib: LOCAL_SECRET_ARGON2_MEMORY_COST_KIB,
            time_cost: 4,
            parallelism: 2,
            output_len: LOCAL_SECRET_KDF_OUTPUT_LEN,
        };
        assert!(derive_local_secret_key("secret-pass", &valid).is_ok());

        for bad in [
            LocalSecretKdf {
                memory_cost_kib: 32 * 1024,
                ..valid.clone()
            },
            LocalSecretKdf {
                time_cost: 2,
                ..valid.clone()
            },
            LocalSecretKdf {
                parallelism: 0,
                ..valid.clone()
            },
            LocalSecretKdf {
                memory_cost_kib: 512 * 1024 + 1,
                ..valid.clone()
            },
            LocalSecretKdf {
                time_cost: 33,
                ..valid.clone()
            },
            LocalSecretKdf {
                parallelism: 17,
                ..valid
            },
        ] {
            assert!(matches!(
                derive_local_secret_key("secret-pass", &bad),
                Err(RuntimeError::UnsupportedLocalSecretFile)
            ));
        }
    }
}
