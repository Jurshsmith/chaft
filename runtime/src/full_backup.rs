use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{
    ContentKey, SealedPayload, open_aes_256_gcm_siv_with_aad, seal_aes_256_gcm_siv,
};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    LocalRuntime, RuntimeError, RuntimePaths,
    local_file_io::write_secret_file,
    storage_format::{CURRENT_STORAGE_FORMAT_VERSION, read_storage_format_envelope},
};

pub const FULL_BACKUP_KIND: &str = "chaft.backup.v1";
pub const FULL_BACKUP_SCHEMA_VERSION: u32 = 1;
const FULL_BACKUP_KDF_ARGON2ID: &str = "argon2id";
const FULL_BACKUP_KDF_CONTEXT: &str = "Chaft full encrypted backup v1";
const FULL_BACKUP_SALT_LEN: usize = 16;
const FULL_BACKUP_KEY_LEN: usize = 32;
const FULL_BACKUP_ARGON2_MEMORY_COST_KIB: u32 = 64 * 1024;
const FULL_BACKUP_ARGON2_TIME_COST: u32 = 3;
const FULL_BACKUP_ARGON2_PARALLELISM: u32 = 1;
const FULL_BACKUP_MAX_ARCHIVE_BYTES: usize = 512 * 1024 * 1024;
const FULL_BACKUP_MAX_ENTRIES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedBackupExportSummary {
    pub kind: String,
    pub schema_version: u32,
    pub output_path: PathBuf,
    pub file_count: usize,
    pub includes_blobs: bool,
    pub ciphertext_bytes: usize,
    pub archive_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedBackupRestoreSummary {
    pub kind: String,
    pub schema_version: u32,
    pub target_data_dir: PathBuf,
    pub restored_file_count: usize,
    pub includes_blobs: bool,
    pub source_storage_format_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullBackupKdf {
    name: String,
    context: String,
    salt: Vec<u8>,
    memory_cost_kib: u32,
    time_cost: u32,
    parallelism: u32,
    output_len: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullBackupEnvelope {
    kind: String,
    schema_version: u32,
    storage_format_version: u32,
    app_version: String,
    created_at_ms: u64,
    includes_blobs: bool,
    kdf: FullBackupKdf,
    sealed_archive: SealedPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullBackupManifestEntry {
    relative_path: String,
    byte_len: u64,
    blake3_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullBackupInnerManifest {
    schema_version: u32,
    storage_format_version: u32,
    includes_blobs: bool,
    files: Vec<FullBackupManifestEntry>,
}

fn now_unix_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    millis.min(u128::from(u64::MAX)) as u64
}

impl LocalRuntime {
    /// Exports a complete, passphrase-encrypted, integrity-checked backup (`chaft.backup.v1`)
    /// containing `storage-format.json`, `device.json`, a WAL-consistent `VACUUM INTO` copy of
    /// `events.db`, all `keys/**`, desktop config files, and optionally `blobs/**`.
    pub fn export_encrypted_backup(
        &self,
        destination: impl AsRef<Path>,
        passphrase: &str,
        include_blobs: bool,
    ) -> Result<EncryptedBackupExportSummary, RuntimeError> {
        let destination = destination.as_ref();
        if passphrase.trim().is_empty() {
            return Err(RuntimeError::RecoveryBundlePassphraseRequired);
        }

        let staging_dir = tempfile::tempdir()?;
        let snapshot_db = staging_dir.path().join("events.db");
        self.store.snapshot_vacuum_into(&snapshot_db)?;

        let mut payload_files = BTreeMap::<String, Vec<u8>>::new();
        payload_files.insert("events.db".to_owned(), fs::read(&snapshot_db)?);

        let single_files: &[(&Path, &str)] = &[
            (&self.paths.identity_file, "device.json"),
            (&self.paths.storage_format_file(), "storage-format.json"),
            (
                &self.paths.blob_transfer_ledger,
                "blob-transfer-ledger.json",
            ),
            (
                &self.paths.compromise_response_ledger,
                "compromise-response-ledger.json",
            ),
        ];
        for (src, rel) in single_files {
            if src.is_file() {
                payload_files.insert((*rel).to_owned(), fs::read(src)?);
            }
        }
        for optional_name in ["desktop.json", "workspace-invite-artifacts.json"] {
            let src = self.paths.data_dir.join(optional_name);
            if src.is_file() {
                payload_files.insert(optional_name.to_owned(), fs::read(&src)?);
            }
        }
        if self.paths.workspace_keys_dir.is_dir() {
            collect_dir_bytes(&self.paths.workspace_keys_dir, "keys", &mut payload_files)?;
        }
        if include_blobs && self.paths.blob_store.is_dir() {
            collect_dir_bytes(&self.paths.blob_store, "blobs", &mut payload_files)?;
        }

        let storage_format_version = read_storage_format_envelope(&self.paths)?
            .map_or(CURRENT_STORAGE_FORMAT_VERSION, |env| {
                env.storage_format_version
            });

        let manifest = FullBackupInnerManifest {
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            storage_format_version,
            includes_blobs: include_blobs,
            files: payload_files
                .iter()
                .map(|(relative_path, bytes)| FullBackupManifestEntry {
                    relative_path: relative_path.clone(),
                    byte_len: bytes.len() as u64,
                    blake3_hex: blake3::hash(bytes).to_hex().to_string(),
                })
                .collect(),
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest)?;

        let mut zip_buffer = Zeroizing::new(Vec::new());
        {
            let cursor = Cursor::new(&mut *zip_buffer);
            let mut zip = ZipWriter::new(cursor);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .unix_permissions(0o600);
            zip.start_file("backup-manifest.json", options)?;
            zip.write_all(&manifest_json)?;
            for (rel_path, bytes) in &payload_files {
                zip.start_file(rel_path, options)?;
                zip.write_all(bytes)?;
            }
            zip.finish()?;
        }

        let mut salt = [0u8; FULL_BACKUP_SALT_LEN];
        UnwrapErr(SysRng).fill_bytes(&mut salt);
        let kdf = FullBackupKdf {
            name: FULL_BACKUP_KDF_ARGON2ID.to_owned(),
            context: FULL_BACKUP_KDF_CONTEXT.to_owned(),
            salt: salt.to_vec(),
            memory_cost_kib: FULL_BACKUP_ARGON2_MEMORY_COST_KIB,
            time_cost: FULL_BACKUP_ARGON2_TIME_COST,
            parallelism: FULL_BACKUP_ARGON2_PARALLELISM,
            output_len: FULL_BACKUP_KEY_LEN as u32,
        };
        let key = derive_full_backup_key(passphrase, &kdf)?;
        let aad = full_backup_aad(storage_format_version, include_blobs, &kdf);
        let sealed_archive = seal_aes_256_gcm_siv("chaft-full-backup-v1", &key, &zip_buffer, &aad)?;

        let envelope = FullBackupEnvelope {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            storage_format_version,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_at_ms: now_unix_ms(),
            includes_blobs: include_blobs,
            kdf,
            sealed_archive,
        };
        let encoded = serde_json::to_vec_pretty(&envelope)?;
        let archive_blake3 = blake3::hash(&encoded).to_hex().to_string();
        write_secret_file(destination, &encoded)?;

        Ok(EncryptedBackupExportSummary {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            output_path: destination.to_path_buf(),
            file_count: payload_files.len(),
            includes_blobs: include_blobs,
            ciphertext_bytes: encoded.len(),
            archive_blake3,
        })
    }

    /// Verifies and restores a `chaft.backup.v1` encrypted backup into an empty target directory.
    pub fn restore_encrypted_backup(
        backup_file: impl AsRef<Path>,
        target_data_dir: impl AsRef<Path>,
        passphrase: &str,
    ) -> Result<EncryptedBackupRestoreSummary, RuntimeError> {
        let backup_file = backup_file.as_ref();
        let target_data_dir = target_data_dir.as_ref();
        if passphrase.trim().is_empty() {
            return Err(RuntimeError::RecoveryBundlePassphraseRequired);
        }
        if target_data_dir.exists() && fs::read_dir(target_data_dir)?.next().is_some() {
            return Err(RuntimeError::BackupRestoreTargetNotEmpty);
        }

        let metadata = fs::metadata(backup_file)?;
        if metadata.len() > FULL_BACKUP_MAX_ARCHIVE_BYTES as u64 {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup file",
                actual_bytes: usize::try_from(metadata.len()).unwrap_or(usize::MAX),
                max_bytes: FULL_BACKUP_MAX_ARCHIVE_BYTES,
            });
        }
        let raw = fs::read(backup_file)?;
        let envelope: FullBackupEnvelope = serde_json::from_slice(&raw)?;
        if envelope.kind != FULL_BACKUP_KIND
            || envelope.schema_version != FULL_BACKUP_SCHEMA_VERSION
        {
            return Err(RuntimeError::UnsupportedEncryptedBackup);
        }
        if envelope.storage_format_version > CURRENT_STORAGE_FORMAT_VERSION {
            return Err(RuntimeError::NewerStorageFormat {
                found_format_version: envelope.storage_format_version,
                min_reader_version: envelope.storage_format_version,
                max_supported_version: CURRENT_STORAGE_FORMAT_VERSION,
                last_writer_app_version: envelope.app_version,
            });
        }

        let key = derive_full_backup_key(passphrase, &envelope.kdf)?;
        let aad = full_backup_aad(
            envelope.storage_format_version,
            envelope.includes_blobs,
            &envelope.kdf,
        );
        let zip_bytes = Zeroizing::new(open_aes_256_gcm_siv_with_aad(
            &key,
            &envelope.sealed_archive,
            &aad,
        )?);

        let mut archive = ZipArchive::new(Cursor::new(zip_bytes.as_slice()))?;
        if archive.len() > FULL_BACKUP_MAX_ENTRIES {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        let manifest: FullBackupInnerManifest = {
            let mut manifest_file = archive
                .by_name("backup-manifest.json")
                .map_err(|_| RuntimeError::InvalidEncryptedBackup)?;
            let mut buf = Vec::new();
            manifest_file.read_to_end(&mut buf)?;
            serde_json::from_slice(&buf)?
        };
        if manifest.schema_version != FULL_BACKUP_SCHEMA_VERSION {
            return Err(RuntimeError::UnsupportedEncryptedBackup);
        }

        let expected: BTreeMap<String, &FullBackupManifestEntry> = manifest
            .files
            .iter()
            .map(|entry| (entry.relative_path.clone(), entry))
            .collect();

        fs::create_dir_all(target_data_dir)?;
        let mut restored_count = 0usize;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let name = entry.name().to_owned();
            if name == "backup-manifest.json" {
                continue;
            }
            let Some(manifest_entry) = expected.get(&name) else {
                return Err(RuntimeError::InvalidEncryptedBackup);
            };
            let dest = safe_restore_path(target_data_dir, &name)
                .ok_or(RuntimeError::InvalidEncryptedBackup)?;
            let mut buf = Vec::with_capacity(manifest_entry.byte_len as usize);
            entry.read_to_end(&mut buf)?;
            if buf.len() as u64 != manifest_entry.byte_len {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            if blake3::hash(&buf).to_hex().as_str() != manifest_entry.blake3_hex {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dest, &buf)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o600));
            }
            restored_count += 1;
        }
        if restored_count != expected.len() {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        // Verify the restored directory opens cleanly through the standard guard and migrations.
        let paths = RuntimePaths::new(target_data_dir, None);
        if !paths.event_store.is_file() || !paths.identity_file.is_file() {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        Ok(EncryptedBackupRestoreSummary {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            target_data_dir: target_data_dir.to_path_buf(),
            restored_file_count: restored_count,
            includes_blobs: manifest.includes_blobs,
            source_storage_format_version: manifest.storage_format_version,
        })
    }
}

fn collect_dir_bytes(
    dir: &Path,
    prefix: &str,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), RuntimeError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        let rel = format!("{prefix}/{}", name.to_string_lossy());
        if file_type.is_dir() {
            collect_dir_bytes(&entry.path(), &rel, out)?;
        } else if file_type.is_file() {
            out.insert(rel, fs::read(entry.path())?);
        }
    }
    Ok(())
}

fn safe_restore_path(root: &Path, relative: &str) -> Option<PathBuf> {
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return None;
    }
    let mut out = root.to_path_buf();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    Some(out)
}

fn derive_full_backup_key(
    passphrase: &str,
    kdf: &FullBackupKdf,
) -> Result<ContentKey, RuntimeError> {
    if kdf.name != FULL_BACKUP_KDF_ARGON2ID
        || kdf.context != FULL_BACKUP_KDF_CONTEXT
        || kdf.salt.len() != FULL_BACKUP_SALT_LEN
        || kdf.memory_cost_kib < FULL_BACKUP_ARGON2_MEMORY_COST_KIB
        || kdf.memory_cost_kib > 512 * 1024
        || kdf.time_cost < FULL_BACKUP_ARGON2_TIME_COST
        || kdf.time_cost > 32
        || kdf.parallelism < 1
        || kdf.parallelism > 16
        || kdf.output_len != FULL_BACKUP_KEY_LEN as u32
    {
        return Err(RuntimeError::UnsupportedEncryptedBackup);
    }
    let params = Params::new(
        kdf.memory_cost_kib,
        kdf.time_cost,
        kdf.parallelism,
        Some(kdf.output_len as usize),
    )
    .map_err(|error| RuntimeError::RecoveryBundleKdf(format!("{error:?}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut bytes = Zeroizing::new([0u8; FULL_BACKUP_KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), &kdf.salt, &mut *bytes)
        .map_err(|error| RuntimeError::RecoveryBundleKdf(format!("{error:?}")))?;
    Ok(ContentKey::from_bytes(*bytes))
}

fn full_backup_aad(
    storage_format_version: u32,
    includes_blobs: bool,
    kdf: &FullBackupKdf,
) -> Vec<u8> {
    let mut aad = format!(
        "chaft:v1:full_backup:{}:{}:{}:{}:",
        storage_format_version, includes_blobs, kdf.name, kdf.context
    )
    .into_bytes();
    aad.extend_from_slice(&kdf.salt);
    aad
}
