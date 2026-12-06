use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{
    ContentKey, SealedPayload, encode_length_prefixed_aad, open_aes_256_gcm_siv_with_aad_zeroizing,
    seal_aes_256_gcm_siv,
};
use chaft_types::{
    CHANNEL_ID_MAX_BYTES, DEVICE_ID_MAX_BYTES, DeviceId, WORKSPACE_ID_MAX_BYTES, WorkspaceId,
};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    ChannelKey, ChannelKeyExport, LocalRuntime, RuntimeError, WORKSPACE_KEY_LEN, WorkspaceKey,
    WorkspaceKeyExport, paths::RUNTIME_PASSPHRASE_MAX_BYTES,
};

pub(crate) const RECOVERY_BUNDLE_SCHEMA_VERSION: u32 = 1;
pub(crate) const RECOVERY_BUNDLE_SALT_LEN: usize = 16;
pub(crate) const RECOVERY_BUNDLE_KDF_ARGON2ID: &str = "argon2id";
pub(crate) const RECOVERY_BUNDLE_KDF_BLAKE3_DERIVE_KEY: &str = "blake3-derive-key";
pub(crate) const RECOVERY_BUNDLE_KDF_CONTEXT: &str = "Chaft workspace recovery bundle v1";
pub(crate) const RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB: u32 = 64 * 1024;
pub(crate) const RECOVERY_BUNDLE_ARGON2_TIME_COST: u32 = 3;
pub(crate) const RECOVERY_BUNDLE_ARGON2_PARALLELISM: u32 = 1;
pub(crate) const RECOVERY_BUNDLE_KDF_OUTPUT_LEN: u32 = WORKSPACE_KEY_LEN as u32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRecoveryBundleKdf {
    pub name: String,
    pub context: String,
    pub salt: Vec<u8>,
    #[serde(default)]
    pub memory_cost_kib: u32,
    #[serde(default)]
    pub time_cost: u32,
    #[serde(default)]
    pub parallelism: u32,
    #[serde(default)]
    pub output_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRecoveryBundle {
    pub schema_version: u32,
    pub workspace_id: String,
    pub exporter_device_id: String,
    pub kdf: WorkspaceRecoveryBundleKdf,
    pub sealed_payload: SealedPayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedWorkspaceRecoveryBundle {
    pub workspace_id: String,
    pub workspace_key_id: String,
    #[serde(default)]
    pub imported_channel_count: usize,
    pub imported_channel_ids: Vec<String>,
    pub importer_device_id: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceRecoveryBundlePlaintext {
    pub(crate) schema_version: u32,
    pub(crate) workspace_key: WorkspaceKeyExport,
    #[serde(default)]
    pub(crate) channel_keys: Vec<ChannelKeyExport>,
}

impl std::fmt::Debug for WorkspaceRecoveryBundlePlaintext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspaceRecoveryBundlePlaintext")
            .field("schema_version", &self.schema_version)
            .field("workspace_key", &self.workspace_key)
            .field("channel_keys", &self.channel_keys)
            .finish()
    }
}

impl WorkspaceRecoveryBundlePlaintext {
    fn zeroize_secret_material(&mut self) {
        self.workspace_key.aes_256_gcm_siv_key.zeroize();
        for previous_key in &mut self.workspace_key.previous_keys {
            previous_key.aes_256_gcm_siv_key.zeroize();
        }
        for channel_key in &mut self.channel_keys {
            channel_key.aes_256_gcm_siv_key.zeroize();
            for previous_key in &mut channel_key.previous_keys {
                previous_key.aes_256_gcm_siv_key.zeroize();
            }
        }
    }
}

impl LocalRuntime {
    pub fn export_workspace_recovery_bundle(
        &self,
        workspace_id: WorkspaceId,
        passphrase: &str,
    ) -> Result<WorkspaceRecoveryBundle, RuntimeError> {
        validate_recovery_bundle_passphrase(passphrase)?;
        validate_recovery_bundle_identifier(
            "workspace ID",
            &workspace_id.0,
            WORKSPACE_ID_MAX_BYTES,
        )?;

        let workspace_key = self.export_workspace_key(workspace_id.clone())?;
        let channel_keys = self
            .local_private_channel_key_ids(&workspace_id)?
            .into_iter()
            .map(|channel_id| self.export_channel_key(workspace_id.clone(), channel_id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut plaintext = WorkspaceRecoveryBundlePlaintext {
            schema_version: RECOVERY_BUNDLE_SCHEMA_VERSION,
            workspace_key,
            channel_keys,
        };
        let serialized_plaintext = serde_json::to_vec(&plaintext);
        plaintext.zeroize_secret_material();
        let plaintext = Zeroizing::new(serialized_plaintext?);
        let mut salt = vec![0; RECOVERY_BUNDLE_SALT_LEN];
        UnwrapErr(SysRng).fill_bytes(&mut salt);
        let kdf = WorkspaceRecoveryBundleKdf {
            name: RECOVERY_BUNDLE_KDF_ARGON2ID.to_owned(),
            context: RECOVERY_BUNDLE_KDF_CONTEXT.to_owned(),
            salt,
            memory_cost_kib: RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB,
            time_cost: RECOVERY_BUNDLE_ARGON2_TIME_COST,
            parallelism: RECOVERY_BUNDLE_ARGON2_PARALLELISM,
            output_len: RECOVERY_BUNDLE_KDF_OUTPUT_LEN,
        };
        let wrapping_key = derive_recovery_bundle_key(passphrase, &kdf)?;
        let sealed_payload = seal_aes_256_gcm_siv(
            recovery_bundle_key_id(&workspace_id),
            &wrapping_key,
            &plaintext,
            &recovery_bundle_aad_v2(&workspace_id, self.identity.device_id(), &kdf),
        )?;

        Ok(WorkspaceRecoveryBundle {
            schema_version: RECOVERY_BUNDLE_SCHEMA_VERSION,
            workspace_id: workspace_id.0,
            exporter_device_id: self.identity.device_id().0.clone(),
            kdf,
            sealed_payload,
        })
    }

    pub fn import_workspace_recovery_bundle(
        &self,
        bundle: WorkspaceRecoveryBundle,
        passphrase: &str,
    ) -> Result<ImportedWorkspaceRecoveryBundle, RuntimeError> {
        validate_recovery_bundle_passphrase(passphrase)?;
        if bundle.schema_version != RECOVERY_BUNDLE_SCHEMA_VERSION {
            return Err(RuntimeError::UnsupportedWorkspaceRecoveryBundle);
        }
        validate_recovery_bundle_identifier(
            "workspace ID",
            &bundle.workspace_id,
            WORKSPACE_ID_MAX_BYTES,
        )?;
        validate_recovery_bundle_identifier(
            "exporter device ID",
            &bundle.exporter_device_id,
            DEVICE_ID_MAX_BYTES,
        )?;
        if self
            .identity_passphrase
            .as_deref()
            .is_some_and(|local_passphrase| local_passphrase.trim().is_empty())
        {
            return Err(RuntimeError::LocalSecretPassphraseRequired);
        }

        let workspace_id = WorkspaceId(bundle.workspace_id.clone());
        let exporter_device_id = DeviceId(bundle.exporter_device_id.clone());
        let wrapping_key = derive_recovery_bundle_key(passphrase, &bundle.kdf)?;
        let aad_v2 = recovery_bundle_aad_v2(&workspace_id, &exporter_device_id, &bundle.kdf);
        let aad_v1 = recovery_bundle_aad(
            &workspace_id,
            &exporter_device_id,
            bundle.kdf.name.as_str(),
            bundle.kdf.context.as_str(),
            &bundle.kdf.salt,
        );
        let aad = if bundle.sealed_payload.aad == aad_v2 {
            aad_v2
        } else if bundle.sealed_payload.aad == aad_v1 {
            aad_v1
        } else {
            return Err(RuntimeError::InvalidWorkspaceRecoveryBundle);
        };
        let mut plaintext = {
            let plaintext = open_aes_256_gcm_siv_with_aad_zeroizing(
                &wrapping_key,
                &bundle.sealed_payload,
                &aad,
            )?;
            serde_json::from_slice::<WorkspaceRecoveryBundlePlaintext>(&plaintext)?
        };
        if plaintext.schema_version != RECOVERY_BUNDLE_SCHEMA_VERSION
            || plaintext.workspace_key.workspace_id != bundle.workspace_id
            || plaintext
                .channel_keys
                .iter()
                .any(|channel_key| channel_key.workspace_id != bundle.workspace_id)
            || validate_recovery_bundle_identifier(
                "workspace ID",
                &plaintext.workspace_key.workspace_id,
                WORKSPACE_ID_MAX_BYTES,
            )
            .is_err()
            || validate_recovery_bundle_identifier(
                "exporter device ID",
                &plaintext.workspace_key.exporter_device_id,
                DEVICE_ID_MAX_BYTES,
            )
            .is_err()
            || plaintext.channel_keys.iter().any(|channel_key| {
                validate_recovery_bundle_identifier(
                    "channel ID",
                    &channel_key.channel_id,
                    CHANNEL_ID_MAX_BYTES,
                )
                .is_err()
                    || validate_recovery_bundle_identifier(
                        "exporter device ID",
                        &channel_key.exporter_device_id,
                        DEVICE_ID_MAX_BYTES,
                    )
                    .is_err()
            })
        {
            plaintext.zeroize_secret_material();
            return Err(RuntimeError::InvalidWorkspaceRecoveryBundle);
        }

        let workspace_key = WorkspaceKey::from_export(plaintext.workspace_key)?;
        let channel_keys = plaintext
            .channel_keys
            .into_iter()
            .map(ChannelKey::from_export)
            .collect::<Result<Vec<_>, _>>()?;
        let imported = ImportedWorkspaceRecoveryBundle {
            workspace_id: workspace_key.workspace_id.0.clone(),
            workspace_key_id: workspace_key.key_id.clone(),
            imported_channel_count: channel_keys.len(),
            imported_channel_ids: channel_keys
                .iter()
                .map(|channel_key| channel_key.channel_id.0.clone())
                .collect(),
            importer_device_id: self.identity.device_id().0.clone(),
        };

        self.save_workspace_key(&workspace_key)?;
        for channel_key in channel_keys {
            self.save_channel_key(&channel_key)?;
        }
        let _ = self.reindex_workspace_search(WorkspaceId(imported.workspace_id.clone()));
        Ok(imported)
    }
}

fn validate_recovery_bundle_passphrase(passphrase: &str) -> Result<(), RuntimeError> {
    if passphrase.len() > RUNTIME_PASSPHRASE_MAX_BYTES {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field: "recovery bundle passphrase",
            actual_bytes: passphrase.len(),
            max_bytes: RUNTIME_PASSPHRASE_MAX_BYTES,
        });
    }
    if passphrase.trim().is_empty() {
        return Err(RuntimeError::RecoveryBundlePassphraseRequired);
    }
    Ok(())
}

fn validate_recovery_bundle_identifier(
    field: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), RuntimeError> {
    if value.is_empty() {
        return Err(RuntimeError::InvalidWorkspaceRecoveryBundle);
    }
    if value.len() > max_bytes {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes: value.len(),
            max_bytes,
        });
    }
    if value == "."
        || value == ".."
        || value.contains("..")
        || value.contains('/')
        || value.contains('\\')
        || value.contains('\0')
        || value.contains(':')
        || value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(RuntimeError::InvalidWorkspaceRecoveryBundle);
    }
    Ok(())
}

pub(crate) fn derive_recovery_bundle_key(
    passphrase: &str,
    kdf: &WorkspaceRecoveryBundleKdf,
) -> Result<ContentKey, RuntimeError> {
    validate_recovery_bundle_passphrase(passphrase)?;
    match kdf.name.as_str() {
        RECOVERY_BUNDLE_KDF_ARGON2ID => derive_recovery_bundle_key_argon2id(passphrase, kdf),
        RECOVERY_BUNDLE_KDF_BLAKE3_DERIVE_KEY => derive_recovery_bundle_key_blake3(passphrase, kdf),
        _ => Err(RuntimeError::UnsupportedWorkspaceRecoveryBundle),
    }
}

fn derive_recovery_bundle_key_argon2id(
    passphrase: &str,
    kdf: &WorkspaceRecoveryBundleKdf,
) -> Result<ContentKey, RuntimeError> {
    if kdf.context != RECOVERY_BUNDLE_KDF_CONTEXT
        || kdf.salt.len() != RECOVERY_BUNDLE_SALT_LEN
        || kdf.memory_cost_kib < RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB
        || kdf.memory_cost_kib > 512 * 1024
        || kdf.time_cost < RECOVERY_BUNDLE_ARGON2_TIME_COST
        || kdf.time_cost > 32
        || kdf.parallelism < 1
        || kdf.parallelism > 16
        || kdf.output_len != RECOVERY_BUNDLE_KDF_OUTPUT_LEN
    {
        return Err(RuntimeError::UnsupportedWorkspaceRecoveryBundle);
    }

    let params = Params::new(
        kdf.memory_cost_kib,
        kdf.time_cost,
        kdf.parallelism,
        Some(WORKSPACE_KEY_LEN),
    )
    .map_err(|error| RuntimeError::RecoveryBundleKdf(format!("{error:?}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut bytes = Zeroizing::new([0; WORKSPACE_KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), &kdf.salt, &mut *bytes)
        .map_err(|error| RuntimeError::RecoveryBundleKdf(format!("{error:?}")))?;
    Ok(ContentKey::from_bytes(*bytes))
}

fn derive_recovery_bundle_key_blake3(
    passphrase: &str,
    kdf: &WorkspaceRecoveryBundleKdf,
) -> Result<ContentKey, RuntimeError> {
    if kdf.context != RECOVERY_BUNDLE_KDF_CONTEXT || kdf.salt.len() != RECOVERY_BUNDLE_SALT_LEN {
        return Err(RuntimeError::UnsupportedWorkspaceRecoveryBundle);
    }
    let mut input = Zeroizing::new(Vec::with_capacity(kdf.salt.len() + passphrase.len()));
    input.extend_from_slice(&kdf.salt);
    input.extend_from_slice(passphrase.as_bytes());
    Ok(ContentKey::from_bytes(blake3::derive_key(
        RECOVERY_BUNDLE_KDF_CONTEXT,
        input.as_slice(),
    )))
}

pub(crate) fn recovery_bundle_key_id(workspace_id: &WorkspaceId) -> String {
    format!(
        "{}:recovery:v{}",
        workspace_id.0, RECOVERY_BUNDLE_SCHEMA_VERSION
    )
}

pub(crate) fn recovery_bundle_aad_v2(
    workspace_id: &WorkspaceId,
    exporter_device_id: &DeviceId,
    kdf: &WorkspaceRecoveryBundleKdf,
) -> Vec<u8> {
    let schema = RECOVERY_BUNDLE_SCHEMA_VERSION.to_le_bytes();
    let salt_hash = blake3::hash(&kdf.salt);
    let mem = kdf.memory_cost_kib.to_le_bytes();
    let time = kdf.time_cost.to_le_bytes();
    let par = kdf.parallelism.to_le_bytes();
    let out = kdf.output_len.to_le_bytes();
    encode_length_prefixed_aad(
        b"chaft:v2:workspace_recovery_bundle",
        &[
            workspace_id.0.as_bytes(),
            exporter_device_id.0.as_bytes(),
            &schema,
            kdf.name.as_bytes(),
            kdf.context.as_bytes(),
            salt_hash.as_bytes(),
            &mem,
            &time,
            &par,
            &out,
        ],
    )
}

pub(crate) fn recovery_bundle_aad(
    workspace_id: &WorkspaceId,
    exporter_device_id: &DeviceId,
    kdf_name: &str,
    kdf_context: &str,
    salt: &[u8],
) -> Vec<u8> {
    let salt_hash = blake3::hash(salt);
    format!(
        "chaft:v1:workspace_recovery_bundle:{}:{}:{}:{}:{}",
        workspace_id.0, exporter_device_id.0, RECOVERY_BUNDLE_SCHEMA_VERSION, kdf_name, kdf_context
    )
    .into_bytes()
    .into_iter()
    .chain(salt_hash.as_bytes().iter().copied())
    .collect()
}

#[cfg(test)]
mod tests {
    use chaft_crypto::seal_development_plaintext;

    use super::*;

    fn assert_oversized_recovery_passphrase_error<T>(result: Result<T, RuntimeError>) {
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("expected oversized recovery bundle passphrase error"),
        };
        let rendered = error.to_string();
        assert!(matches!(
            error,
            RuntimeError::MetadataFieldTooLarge {
                field: "recovery bundle passphrase",
                actual_bytes,
                max_bytes: RUNTIME_PASSPHRASE_MAX_BYTES,
            } if actual_bytes == RUNTIME_PASSPHRASE_MAX_BYTES + 1
        ));
        assert!(!rendered.contains(&"p".repeat(RUNTIME_PASSPHRASE_MAX_BYTES + 1)));
    }

    fn bundle_that_must_not_reach_kdf() -> WorkspaceRecoveryBundle {
        WorkspaceRecoveryBundle {
            schema_version: RECOVERY_BUNDLE_SCHEMA_VERSION,
            workspace_id: "workspace_oversized_passphrase".to_owned(),
            exporter_device_id: "device_oversized_passphrase".to_owned(),
            kdf: WorkspaceRecoveryBundleKdf {
                name: RECOVERY_BUNDLE_KDF_ARGON2ID.to_owned(),
                context: RECOVERY_BUNDLE_KDF_CONTEXT.to_owned(),
                salt: vec![7; RECOVERY_BUNDLE_SALT_LEN],
                memory_cost_kib: RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB,
                time_cost: RECOVERY_BUNDLE_ARGON2_TIME_COST,
                parallelism: RECOVERY_BUNDLE_ARGON2_PARALLELISM,
                output_len: RECOVERY_BUNDLE_KDF_OUTPUT_LEN,
            },
            sealed_payload: seal_development_plaintext(Vec::new()),
        }
    }

    #[test]
    fn recovery_bundle_export_and_import_reject_oversized_passphrase_before_kdf() {
        let tempdir = tempfile::tempdir().unwrap();
        let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
        let passphrase = "p".repeat(RUNTIME_PASSPHRASE_MAX_BYTES + 1);

        assert_oversized_recovery_passphrase_error(runtime.export_workspace_recovery_bundle(
            WorkspaceId("workspace_that_does_not_exist".to_owned()),
            &passphrase,
        ));
        assert_oversized_recovery_passphrase_error(
            runtime.import_workspace_recovery_bundle(bundle_that_must_not_reach_kdf(), &passphrase),
        );
    }

    #[test]
    fn recovery_bundle_passphrase_validation_preserves_blank_and_whitespace_semantics() {
        assert!(matches!(
            validate_recovery_bundle_passphrase(" \t\r\n "),
            Err(RuntimeError::RecoveryBundlePassphraseRequired)
        ));

        let kdf = WorkspaceRecoveryBundleKdf {
            name: RECOVERY_BUNDLE_KDF_BLAKE3_DERIVE_KEY.to_owned(),
            context: RECOVERY_BUNDLE_KDF_CONTEXT.to_owned(),
            salt: vec![3; RECOVERY_BUNDLE_SALT_LEN],
            memory_cost_kib: 0,
            time_cost: 0,
            parallelism: 0,
            output_len: 0,
        };
        let padded = derive_recovery_bundle_key("  significant passphrase \t", &kdf).unwrap();
        let unpadded = derive_recovery_bundle_key("significant passphrase", &kdf).unwrap();

        assert!(padded != unpadded);
    }

    #[test]
    fn recovery_bundle_kdf_accepts_stronger_bounded_params_and_rejects_out_of_bounds() {
        let valid = WorkspaceRecoveryBundleKdf {
            name: RECOVERY_BUNDLE_KDF_ARGON2ID.to_owned(),
            context: RECOVERY_BUNDLE_KDF_CONTEXT.to_owned(),
            salt: vec![0x44; RECOVERY_BUNDLE_SALT_LEN],
            memory_cost_kib: RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB,
            time_cost: 4,
            parallelism: 2,
            output_len: RECOVERY_BUNDLE_KDF_OUTPUT_LEN,
        };
        assert!(derive_recovery_bundle_key("recovery-pass", &valid).is_ok());

        for bad in [
            WorkspaceRecoveryBundleKdf {
                memory_cost_kib: 32 * 1024,
                ..valid.clone()
            },
            WorkspaceRecoveryBundleKdf {
                time_cost: 2,
                ..valid.clone()
            },
            WorkspaceRecoveryBundleKdf {
                parallelism: 0,
                ..valid.clone()
            },
            WorkspaceRecoveryBundleKdf {
                memory_cost_kib: 512 * 1024 + 1,
                ..valid.clone()
            },
            WorkspaceRecoveryBundleKdf {
                time_cost: 33,
                ..valid.clone()
            },
            WorkspaceRecoveryBundleKdf {
                parallelism: 17,
                ..valid
            },
        ] {
            assert!(matches!(
                derive_recovery_bundle_key("recovery-pass", &bad),
                Err(RuntimeError::UnsupportedWorkspaceRecoveryBundle)
            ));
        }
    }
}
