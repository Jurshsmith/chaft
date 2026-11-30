use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, DirBuilder, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Component, Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{
    ContentKey, PayloadEncryption, SealedPayload, open_aes_256_gcm_siv_with_aad,
    seal_aes_256_gcm_siv,
};
use chaft_store::EventStore;
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    LocalRuntime, RuntimeError, RuntimePaths,
    local_file_io::write_secret_bytes_exact,
    paths::{RUNTIME_PASSPHRASE_MAX_BYTES, validate_runtime_path},
    storage_format::{
        CURRENT_STORAGE_FORMAT_VERSION, EXTRA_STATE_DIRS, read_storage_format_envelope,
    },
};

pub const FULL_BACKUP_KIND: &str = "chaft.backup.v1";
pub const FULL_BACKUP_SCHEMA_VERSION: u32 = 1;
const FULL_BACKUP_MAGIC: &[u8; 8] = b"CHFTBK01";
const FULL_BACKUP_ALGORITHM: &str = "aes-256-gcm-siv";
const FULL_BACKUP_KDF_ARGON2ID: &str = "argon2id";
const FULL_BACKUP_KDF_CONTEXT: &str = "Chaft full encrypted backup v1";
const FULL_BACKUP_SALT_LEN: usize = 16;
const FULL_BACKUP_NONCE_LEN: usize = 12;
const FULL_BACKUP_KEY_LEN: usize = 32;
const FULL_BACKUP_ARGON2_MEMORY_COST_KIB: u32 = 64 * 1024;
const FULL_BACKUP_ARGON2_TIME_COST: u32 = 3;
const FULL_BACKUP_ARGON2_PARALLELISM: u32 = 1;
const FULL_BACKUP_MAX_HEADER_BYTES: usize = 64 * 1024;
const FULL_BACKUP_MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
const FULL_BACKUP_MAX_ARCHIVE_BYTES: usize = 512 * 1024 * 1024;
const FULL_BACKUP_MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;
const FULL_BACKUP_MAX_ENTRIES: usize = 65_536;
const FULL_BACKUP_PREALLOC_CAP_BYTES: usize = 64 * 1024;

static RESTORE_STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    salt: String,
    memory_cost_kib: u32,
    time_cost: u32,
    parallelism: u32,
    output_len: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullBackupHeader {
    kind: String,
    schema_version: u32,
    storage_format_version: u32,
    app_version: String,
    created_at_ms: u64,
    includes_blobs: bool,
    kdf: FullBackupKdf,
    algorithm: String,
    nonce_hex: String,
    ciphertext_len: u64,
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

struct RestoreStagingGuard {
    path: Option<PathBuf>,
}

impl RestoreStagingGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn path(&self) -> &Path {
        self.path.as_deref().unwrap_or_else(|| Path::new(""))
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for RestoreStagingGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn now_unix_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    millis.min(u128::from(u64::MAX)) as u64
}

fn validate_backup_passphrase(passphrase: &str) -> Result<(), RuntimeError> {
    if passphrase.len() > RUNTIME_PASSPHRASE_MAX_BYTES {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field: "backup passphrase",
            actual_bytes: passphrase.len(),
            max_bytes: RUNTIME_PASSPHRASE_MAX_BYTES,
        });
    }
    if passphrase.trim().is_empty() {
        return Err(RuntimeError::RecoveryBundlePassphraseRequired);
    }
    Ok(())
}

fn is_regular_file_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_file())
}

fn is_directory_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_dir())
}

impl LocalRuntime {
    /// Exports a complete, passphrase-encrypted, integrity-checked backup (`chaft.backup.v1`)
    /// containing `storage-format.json`, `device.json`, a WAL-consistent `VACUUM INTO` copy of
    /// `events.db`, all `keys/**`, invite/join state directories, desktop config files, and
    /// optionally `blobs/**`.
    pub fn export_encrypted_backup(
        &self,
        destination: impl AsRef<Path>,
        passphrase: &str,
        include_blobs: bool,
    ) -> Result<EncryptedBackupExportSummary, RuntimeError> {
        let destination = destination.as_ref();
        let reported_destination = destination.to_path_buf();
        validate_runtime_path(destination, "encrypted backup destination")?;
        validate_backup_passphrase(passphrase)?;
        self.validate_backup_destination_before_create(destination)?;
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let resolved_destination = self.validate_backup_destination(destination, parent)?;

        let staging_dir = tempfile::tempdir()?;
        let snapshot_db = staging_dir.path().join("events.db");
        self.store.snapshot_vacuum_into(&snapshot_db)?;

        let mut payload_plan = BackupPayloadPlan::new(
            FULL_BACKUP_MAX_ARCHIVE_BYTES,
            FULL_BACKUP_MAX_EXTRACTED_BYTES,
            FULL_BACKUP_MAX_ENTRIES - 1,
        );
        payload_plan.add_file("events.db".to_owned(), snapshot_db)?;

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
            if is_regular_file_no_follow(src) {
                payload_plan.add_file((*rel).to_owned(), src.to_path_buf())?;
            }
        }
        for optional_name in ["desktop.json", "workspace-invite-artifacts.json"] {
            let src = self.paths.data_dir.join(optional_name);
            if is_regular_file_no_follow(&src) {
                payload_plan.add_file(optional_name.to_owned(), src)?;
            }
        }
        if is_directory_no_follow(&self.paths.workspace_keys_dir) {
            payload_plan.add_dir_recursively(&self.paths.workspace_keys_dir, "keys")?;
        }
        for dir_name in EXTRA_STATE_DIRS {
            let src_dir = self.paths.data_dir.join(dir_name);
            if is_directory_no_follow(&src_dir) {
                payload_plan.add_dir_recursively(&src_dir, dir_name)?;
            }
        }
        if include_blobs && is_directory_no_follow(&self.paths.blob_store) {
            payload_plan.add_dir_recursively(&self.paths.blob_store, "blobs")?;
        }

        let payload_files = payload_plan.read_all_bounded()?;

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
        let manifest_json = Zeroizing::new(serde_json::to_vec(&manifest)?);
        if manifest_json.len() > FULL_BACKUP_MAX_MANIFEST_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup manifest",
                actual_bytes: manifest_json.len(),
                max_bytes: FULL_BACKUP_MAX_MANIFEST_BYTES,
            });
        }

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
            salt: encode_hex(&salt),
            memory_cost_kib: FULL_BACKUP_ARGON2_MEMORY_COST_KIB,
            time_cost: FULL_BACKUP_ARGON2_TIME_COST,
            parallelism: FULL_BACKUP_ARGON2_PARALLELISM,
            output_len: FULL_BACKUP_KEY_LEN as u32,
        };
        let app_version = env!("CARGO_PKG_VERSION").to_owned();
        let created_at_ms = now_unix_ms();
        let key = derive_full_backup_key(passphrase, &kdf)?;
        let aad = full_backup_aad(
            FULL_BACKUP_KIND,
            FULL_BACKUP_SCHEMA_VERSION,
            storage_format_version,
            &app_version,
            created_at_ms,
            include_blobs,
            FULL_BACKUP_ALGORITHM,
            &kdf,
        );
        let sealed_archive = seal_aes_256_gcm_siv("chaft-full-backup-v1", &key, &zip_buffer, &aad)?;

        let header = FullBackupHeader {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            storage_format_version,
            app_version,
            created_at_ms,
            includes_blobs: include_blobs,
            kdf,
            algorithm: FULL_BACKUP_ALGORITHM.to_owned(),
            nonce_hex: encode_hex(&sealed_archive.nonce),
            ciphertext_len: sealed_archive.bytes.len() as u64,
        };
        let header_json = serde_json::to_vec(&header)?;
        if header_json.len() > FULL_BACKUP_MAX_HEADER_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup header",
                actual_bytes: header_json.len(),
                max_bytes: FULL_BACKUP_MAX_HEADER_BYTES,
            });
        }
        let header_len =
            u32::try_from(header_json.len()).map_err(|_| RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup header",
                actual_bytes: header_json.len(),
                max_bytes: FULL_BACKUP_MAX_HEADER_BYTES,
            })?;

        let total_len = FULL_BACKUP_MAGIC
            .len()
            .saturating_add(4)
            .saturating_add(header_json.len())
            .saturating_add(sealed_archive.bytes.len());
        if total_len > FULL_BACKUP_MAX_ARCHIVE_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup file",
                actual_bytes: total_len,
                max_bytes: FULL_BACKUP_MAX_ARCHIVE_BYTES,
            });
        }

        let mut encoded = Vec::with_capacity(total_len);
        encoded.extend_from_slice(FULL_BACKUP_MAGIC);
        encoded.extend_from_slice(&header_len.to_be_bytes());
        encoded.extend_from_slice(&header_json);
        encoded.extend_from_slice(&sealed_archive.bytes);

        let archive_blake3 = blake3::hash(&encoded).to_hex().to_string();
        write_secret_bytes_exact(&resolved_destination, &encoded)?;

        Ok(EncryptedBackupExportSummary {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            output_path: reported_destination,
            file_count: payload_files.len(),
            includes_blobs: include_blobs,
            ciphertext_bytes: encoded.len(),
            archive_blake3,
        })
    }

    /// Verifies and atomically restores a `chaft.backup.v1` encrypted backup into an empty target
    /// directory. On any verification or extraction failure, no partial files are left in
    /// `target_data_dir`.
    pub fn restore_encrypted_backup(
        backup_file: impl AsRef<Path>,
        target_data_dir: impl AsRef<Path>,
        passphrase: &str,
    ) -> Result<EncryptedBackupRestoreSummary, RuntimeError> {
        let backup_file = backup_file.as_ref();
        let target_data_dir = target_data_dir.as_ref();
        validate_runtime_path(backup_file, "encrypted backup file")?;
        validate_runtime_path(target_data_dir, "backup restore target directory")?;
        validate_backup_passphrase(passphrase)?;
        let normalized_target = normalize_restore_target_path(target_data_dir)?;

        let target_existed = match fs::symlink_metadata(&normalized_target) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(RuntimeError::BackupRestoreTargetNotEmpty);
            }
            Ok(_) => {
                if fs::read_dir(&normalized_target)?.next().is_some() {
                    return Err(RuntimeError::BackupRestoreTargetNotEmpty);
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(error.into()),
        };

        let raw = read_backup_archive_bounded(backup_file)?;
        let (header, ciphertext) = parse_backup_container(&raw)?;
        if header.kind != FULL_BACKUP_KIND
            || header.schema_version != FULL_BACKUP_SCHEMA_VERSION
            || header.algorithm != FULL_BACKUP_ALGORITHM
        {
            return Err(RuntimeError::UnsupportedEncryptedBackup);
        }
        if header.storage_format_version > CURRENT_STORAGE_FORMAT_VERSION {
            return Err(RuntimeError::NewerStorageFormat {
                found_format_version: header.storage_format_version,
                min_reader_version: header.storage_format_version,
                max_supported_version: CURRENT_STORAGE_FORMAT_VERSION,
                last_writer_app_version: header.app_version,
            });
        }
        if ciphertext.len() as u64 != header.ciphertext_len {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }
        let nonce = decode_hex(&header.nonce_hex)?;
        if nonce.len() != FULL_BACKUP_NONCE_LEN {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        let key = derive_full_backup_key(passphrase, &header.kdf)?;
        let aad = full_backup_aad(
            &header.kind,
            header.schema_version,
            header.storage_format_version,
            &header.app_version,
            header.created_at_ms,
            header.includes_blobs,
            &header.algorithm,
            &header.kdf,
        );
        let sealed_archive = SealedPayload {
            mode: PayloadEncryption::Aes256GcmSiv,
            key_id: "chaft-full-backup-v1".to_owned(),
            nonce,
            aad: aad.clone(),
            bytes: ciphertext.to_vec(),
        };
        let zip_bytes = Zeroizing::new(open_aes_256_gcm_siv_with_aad(&key, &sealed_archive, &aad)?);

        let mut archive = ZipArchive::new(Cursor::new(zip_bytes.as_slice()))?;
        if archive.len() > FULL_BACKUP_MAX_ENTRIES {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        let manifest: FullBackupInnerManifest = {
            let manifest_file = archive
                .by_name("backup-manifest.json")
                .map_err(|_| RuntimeError::InvalidEncryptedBackup)?;
            let mut limited = manifest_file.take(FULL_BACKUP_MAX_MANIFEST_BYTES as u64 + 1);
            let mut buf = Zeroizing::new(Vec::new());
            limited.read_to_end(&mut buf)?;
            if buf.len() > FULL_BACKUP_MAX_MANIFEST_BYTES {
                return Err(RuntimeError::MetadataFieldTooLarge {
                    field: "encrypted backup manifest",
                    actual_bytes: buf.len(),
                    max_bytes: FULL_BACKUP_MAX_MANIFEST_BYTES,
                });
            }
            serde_json::from_slice(&buf).map_err(|_| RuntimeError::InvalidEncryptedBackup)?
        };
        if manifest.schema_version != FULL_BACKUP_SCHEMA_VERSION {
            return Err(RuntimeError::UnsupportedEncryptedBackup);
        }
        if manifest.storage_format_version != header.storage_format_version
            || manifest.includes_blobs != header.includes_blobs
        {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }
        if manifest.files.len() > FULL_BACKUP_MAX_ENTRIES {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        let mut expected = BTreeMap::<String, &FullBackupManifestEntry>::new();
        for entry in &manifest.files {
            if entry.relative_path == "backup-manifest.json"
                || safe_restore_path(Path::new("."), &entry.relative_path).is_none()
                || expected
                    .insert(entry.relative_path.clone(), entry)
                    .is_some()
            {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
        }

        let mut staging_guard = create_restore_staging_dir(&normalized_target)?;
        let staging_root = staging_guard.path().to_path_buf();

        let mut restored_paths = BTreeSet::<String>::new();
        let mut saw_manifest = false;
        let mut cumulative_bytes = 0u64;
        for index in 0..archive.len() {
            let entry = archive.by_index(index)?;
            let name = entry.name().to_owned();
            if name == "backup-manifest.json" {
                if saw_manifest {
                    return Err(RuntimeError::InvalidEncryptedBackup);
                }
                saw_manifest = true;
                continue;
            }
            if !restored_paths.insert(name.clone()) {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            let Some(manifest_entry) = expected.get(&name) else {
                return Err(RuntimeError::InvalidEncryptedBackup);
            };
            let dest = safe_restore_path(&staging_root, &name)
                .ok_or(RuntimeError::InvalidEncryptedBackup)?;
            let entry_limit = manifest_entry
                .byte_len
                .min(FULL_BACKUP_MAX_ARCHIVE_BYTES as u64);
            let mut limited = entry.take(entry_limit.saturating_add(1));
            let mut buf = Zeroizing::new(Vec::with_capacity(
                manifest_entry
                    .byte_len
                    .min(FULL_BACKUP_PREALLOC_CAP_BYTES as u64) as usize,
            ));
            limited.read_to_end(&mut buf)?;
            if buf.len() as u64 != manifest_entry.byte_len || buf.len() as u64 > entry_limit {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            cumulative_bytes = cumulative_bytes
                .checked_add(buf.len() as u64)
                .ok_or(RuntimeError::InvalidEncryptedBackup)?;
            if cumulative_bytes > FULL_BACKUP_MAX_EXTRACTED_BYTES {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            if blake3::hash(&buf).to_hex().as_str() != manifest_entry.blake3_hex {
                return Err(RuntimeError::InvalidEncryptedBackup);
            }
            if let Some(parent) = dest.parent() {
                create_private_subdir_all(&staging_root, parent)?;
            }
            write_private_new_file(&dest, &buf)?;
        }
        if !saw_manifest || restored_paths.len() != expected.len() {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }

        // Verify the staged directory contains required files and opens cleanly through SQLite
        // quick_check + schema validation BEFORE touching target_data_dir.
        let staged_paths = RuntimePaths::new(&staging_root, None);
        if !is_regular_file_no_follow(&staged_paths.event_store)
            || !is_regular_file_no_follow(&staged_paths.identity_file)
        {
            return Err(RuntimeError::InvalidEncryptedBackup);
        }
        {
            let verified_store = EventStore::open(&staged_paths.event_store)?;
            let _ = verified_store.checkpoint_truncate()?;
        }

        finalize_restore_staging_dir(&mut staging_guard, &normalized_target, target_existed)?;

        Ok(EncryptedBackupRestoreSummary {
            kind: FULL_BACKUP_KIND.to_owned(),
            schema_version: FULL_BACKUP_SCHEMA_VERSION,
            target_data_dir: normalized_target,
            restored_file_count: restored_paths.len(),
            includes_blobs: manifest.includes_blobs,
            source_storage_format_version: manifest.storage_format_version,
        })
    }

    fn validate_backup_destination_before_create(
        &self,
        destination: &Path,
    ) -> Result<(), RuntimeError> {
        if destination.file_name().is_none() {
            return Err(RuntimeError::BackupDestinationUnsafe);
        }
        match fs::symlink_metadata(destination) {
            Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_dir() => {
                return Err(RuntimeError::BackupDestinationUnsafe);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let resolved_dest = resolve_path_from_existing_ancestor(destination)?;
        let canonical_data_dir = fs::canonicalize(&self.paths.data_dir)?;
        if resolved_dest.starts_with(&canonical_data_dir) {
            return Err(RuntimeError::BackupDestinationInsideRuntime);
        }
        let resolved_identity = resolve_path_from_existing_ancestor(&self.paths.identity_file)?;
        if resolved_dest == resolved_identity {
            return Err(RuntimeError::BackupDestinationInsideRuntime);
        }
        Ok(())
    }

    fn validate_backup_destination(
        &self,
        destination: &Path,
        parent: &Path,
    ) -> Result<PathBuf, RuntimeError> {
        let file_name = destination
            .file_name()
            .ok_or(RuntimeError::BackupDestinationUnsafe)?;
        let canonical_parent = fs::canonicalize(parent)?;
        let resolved_dest = canonical_parent.join(file_name);
        let canonical_data_dir = fs::canonicalize(&self.paths.data_dir)?;
        if resolved_dest.starts_with(&canonical_data_dir) {
            return Err(RuntimeError::BackupDestinationInsideRuntime);
        }
        let identity_parent = self
            .paths
            .identity_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if let Ok(canonical_identity_parent) = fs::canonicalize(identity_parent)
            && self
                .paths
                .identity_file
                .file_name()
                .is_some_and(|identity_name| {
                    resolved_dest == canonical_identity_parent.join(identity_name)
                })
        {
            return Err(RuntimeError::BackupDestinationInsideRuntime);
        }
        match fs::symlink_metadata(&resolved_dest) {
            Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_dir() => {
                Err(RuntimeError::BackupDestinationUnsafe)
            }
            Ok(_) => Ok(resolved_dest),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(resolved_dest),
            Err(error) => Err(error.into()),
        }
    }
}

fn read_backup_archive_bounded(path: &Path) -> Result<Vec<u8>, RuntimeError> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > FULL_BACKUP_MAX_ARCHIVE_BYTES as u64 {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field: "encrypted backup file",
            actual_bytes: usize::try_from(metadata.len()).unwrap_or(usize::MAX),
            max_bytes: FULL_BACKUP_MAX_ARCHIVE_BYTES,
        });
    }
    let file = fs::File::open(path)?;
    let mut limited = file.take(FULL_BACKUP_MAX_ARCHIVE_BYTES as u64 + 1);
    let mut raw =
        Vec::with_capacity(metadata.len().min(FULL_BACKUP_PREALLOC_CAP_BYTES as u64) as usize);
    limited.read_to_end(&mut raw)?;
    if raw.len() > FULL_BACKUP_MAX_ARCHIVE_BYTES {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field: "encrypted backup file",
            actual_bytes: raw.len(),
            max_bytes: FULL_BACKUP_MAX_ARCHIVE_BYTES,
        });
    }
    Ok(raw)
}

fn parse_backup_container(raw: &[u8]) -> Result<(FullBackupHeader, &[u8]), RuntimeError> {
    let prefix_len = FULL_BACKUP_MAGIC.len() + 4;
    if raw.len() < prefix_len || &raw[..FULL_BACKUP_MAGIC.len()] != FULL_BACKUP_MAGIC {
        return Err(RuntimeError::UnsupportedEncryptedBackup);
    }
    let header_len = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    if header_len == 0 || header_len > FULL_BACKUP_MAX_HEADER_BYTES {
        return Err(RuntimeError::InvalidEncryptedBackup);
    }
    let body_offset = prefix_len
        .checked_add(header_len)
        .ok_or(RuntimeError::InvalidEncryptedBackup)?;
    if body_offset > raw.len() {
        return Err(RuntimeError::InvalidEncryptedBackup);
    }
    let header: FullBackupHeader = serde_json::from_slice(&raw[prefix_len..body_offset])
        .map_err(|_| RuntimeError::InvalidEncryptedBackup)?;
    Ok((header, &raw[body_offset..]))
}

fn private_dir_builder() -> DirBuilder {
    let mut builder = DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}

fn is_same_or_inside(candidate: &Path, target: &Path) -> bool {
    candidate == target || candidate.starts_with(target)
}

fn create_restore_staging_dir(
    normalized_target: &Path,
) -> Result<RestoreStagingGuard, RuntimeError> {
    let parent = normalized_target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "backup restore target directory must have a parent directory",
            ))
        })?;
    fs::create_dir_all(parent)?;
    let canonical_parent = fs::canonicalize(parent)?;
    let canonical_target = fs::canonicalize(normalized_target).ok();
    for _ in 0..64 {
        let seq = RESTORE_STAGING_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            canonical_parent.join(format!(".chaft-restore-staging-{}-{seq}", process::id()));
        if is_same_or_inside(&candidate, normalized_target)
            || canonical_target
                .as_ref()
                .is_some_and(|target| is_same_or_inside(&candidate, target))
        {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "restore staging directory must be strictly outside target directory",
            )));
        }
        match private_dir_builder().create(&candidate) {
            Ok(()) => {
                #[cfg(unix)]
                fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700))?;
                let canonical_staging = fs::canonicalize(&candidate)?;
                if is_same_or_inside(&canonical_staging, normalized_target)
                    || canonical_target
                        .as_ref()
                        .is_some_and(|target| is_same_or_inside(&canonical_staging, target))
                {
                    let _ = fs::remove_dir(&candidate);
                    return Err(RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "restore staging directory must be strictly outside target directory",
                    )));
                }
                return Ok(RestoreStagingGuard::new(candidate));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique restore staging directory",
    )))
}

fn create_private_subdir_all(root: &Path, dir: &Path) -> Result<(), RuntimeError> {
    let relative = dir.strip_prefix(root).map_err(|_| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "restore subdirectory escaped staging root",
        ))
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err(RuntimeError::InvalidEncryptedBackup);
        };
        current.push(part);
        if !current.exists() {
            private_dir_builder().create(&current)?;
            #[cfg(unix)]
            fs::set_permissions(&current, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

fn write_private_new_file(path: &Path, bytes: &[u8]) -> Result<(), RuntimeError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

fn finalize_restore_staging_dir(
    staging_guard: &mut RestoreStagingGuard,
    target_data_dir: &Path,
    target_existed: bool,
) -> Result<(), RuntimeError> {
    let staging_path = staging_guard.path().to_path_buf();
    if target_existed {
        match fs::symlink_metadata(target_data_dir) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(RuntimeError::BackupRestoreTargetNotEmpty);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::rename(&staging_path, target_data_dir)?;
                staging_guard.disarm();
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        }
        // `remove_dir` atomically refuses non-empty directories.
        fs::remove_dir(target_data_dir).map_err(|error| {
            if error.kind() == std::io::ErrorKind::DirectoryNotEmpty {
                RuntimeError::BackupRestoreTargetNotEmpty
            } else {
                RuntimeError::Io(error)
            }
        })?;
        if let Err(rename_error) = fs::rename(&staging_path, target_data_dir) {
            let _ = fs::create_dir(target_data_dir);
            return Err(rename_error.into());
        }
    } else {
        match fs::symlink_metadata(target_data_dir) {
            Ok(_) => return Err(RuntimeError::BackupRestoreTargetNotEmpty),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::rename(&staging_path, target_data_dir)?;
    }
    staging_guard.disarm();
    Ok(())
}

fn normalize_path_with_base(path: &Path, base_dir: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                } else if !matches!(
                    normalized.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    normalized.push(component.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn normalize_restore_target_path(target_data_dir: &Path) -> Result<PathBuf, RuntimeError> {
    let normalized = if target_data_dir.is_absolute() {
        normalize_path_with_base(target_data_dir, Path::new(""))
    } else {
        normalize_path_with_base(target_data_dir, &std::env::current_dir()?)
    };
    if normalized
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .is_none()
    {
        return Err(RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "backup restore target directory must have a parent directory",
        )));
    }
    Ok(normalized)
}

fn resolve_path_from_existing_ancestor(path: &Path) -> Result<PathBuf, RuntimeError> {
    let normalized = if path.is_absolute() {
        normalize_path_with_base(path, Path::new(""))
    } else {
        normalize_path_with_base(path, &std::env::current_dir()?)
    };

    let mut existing = normalized.as_path();
    let mut missing_components = Vec::<OsString>::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = existing
                    .file_name()
                    .ok_or(RuntimeError::BackupDestinationUnsafe)?;
                missing_components.push(name.to_os_string());
                existing = existing
                    .parent()
                    .ok_or(RuntimeError::BackupDestinationUnsafe)?;
            }
            Err(error) => return Err(error.into()),
        }
    }

    let mut resolved = fs::canonicalize(existing)?;
    for component in missing_components.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

struct BackupPayloadPlan {
    sources: BTreeMap<String, PathBuf>,
    planned_total_bytes: u64,
    max_entry_bytes: usize,
    max_extracted_bytes: u64,
    max_entries: usize,
}

impl BackupPayloadPlan {
    fn new(max_entry_bytes: usize, max_extracted_bytes: u64, max_entries: usize) -> Self {
        Self {
            sources: BTreeMap::new(),
            planned_total_bytes: 0,
            max_entry_bytes,
            max_extracted_bytes,
            max_entries,
        }
    }

    fn add_file(
        &mut self,
        relative_path: String,
        source_path: PathBuf,
    ) -> Result<(), RuntimeError> {
        let metadata = fs::symlink_metadata(&source_path)?;
        if !metadata.file_type().is_file() {
            return Ok(());
        }
        let next_count = if self.sources.contains_key(&relative_path) {
            self.sources.len()
        } else {
            self.sources.len().saturating_add(1)
        };
        if next_count > self.max_entries {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup entry count",
                actual_bytes: next_count,
                max_bytes: self.max_entries,
            });
        }
        let file_len = metadata.len();
        if file_len > self.max_entry_bytes as u64 {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup entry",
                actual_bytes: usize::try_from(file_len).unwrap_or(usize::MAX),
                max_bytes: self.max_entry_bytes,
            });
        }
        let next_total = self.planned_total_bytes.checked_add(file_len).ok_or(
            RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup extracted payload",
                actual_bytes: usize::MAX,
                max_bytes: usize::try_from(self.max_extracted_bytes).unwrap_or(usize::MAX),
            },
        )?;
        if next_total > self.max_extracted_bytes {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup extracted payload",
                actual_bytes: usize::try_from(next_total).unwrap_or(usize::MAX),
                max_bytes: usize::try_from(self.max_extracted_bytes).unwrap_or(usize::MAX),
            });
        }
        self.planned_total_bytes = next_total;
        self.sources.insert(relative_path, source_path);
        Ok(())
    }

    fn add_dir_recursively(&mut self, dir: &Path, prefix: &str) -> Result<(), RuntimeError> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let name = entry.file_name();
            let rel = format!("{prefix}/{}", name.to_string_lossy());
            if file_type.is_dir() {
                self.add_dir_recursively(&entry.path(), &rel)?;
            } else if file_type.is_file() {
                self.add_file(rel, entry.path())?;
            }
        }
        Ok(())
    }

    fn read_all_bounded(self) -> Result<BTreeMap<String, Zeroizing<Vec<u8>>>, RuntimeError> {
        let mut out = BTreeMap::new();
        let mut cumulative_bytes = 0u64;
        for (relative_path, source_path) in self.sources {
            let metadata = fs::symlink_metadata(&source_path)?;
            if !metadata.file_type().is_file() {
                continue;
            }
            let remaining_cumulative = self.max_extracted_bytes.saturating_sub(cumulative_bytes);
            let read_limit = (self.max_entry_bytes as u64).min(remaining_cumulative);
            let file = fs::File::open(&source_path)?;
            let mut limited = file.take(read_limit.saturating_add(1));
            let mut bytes = Zeroizing::new(Vec::with_capacity(
                metadata
                    .len()
                    .min(read_limit)
                    .min(FULL_BACKUP_PREALLOC_CAP_BYTES as u64) as usize,
            ));
            limited.read_to_end(&mut bytes)?;
            if bytes.len() > self.max_entry_bytes {
                return Err(RuntimeError::MetadataFieldTooLarge {
                    field: "encrypted backup entry",
                    actual_bytes: bytes.len(),
                    max_bytes: self.max_entry_bytes,
                });
            }
            let next_total = cumulative_bytes.checked_add(bytes.len() as u64).ok_or(
                RuntimeError::MetadataFieldTooLarge {
                    field: "encrypted backup extracted payload",
                    actual_bytes: usize::MAX,
                    max_bytes: usize::try_from(self.max_extracted_bytes).unwrap_or(usize::MAX),
                },
            )?;
            if next_total > self.max_extracted_bytes {
                return Err(RuntimeError::MetadataFieldTooLarge {
                    field: "encrypted backup extracted payload",
                    actual_bytes: usize::try_from(next_total).unwrap_or(usize::MAX),
                    max_bytes: usize::try_from(self.max_extracted_bytes).unwrap_or(usize::MAX),
                });
            }
            cumulative_bytes = next_total;
            out.insert(relative_path, bytes);
        }
        Ok(out)
    }
}

fn safe_restore_path(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() || relative.contains('\\') || relative.contains('\0') {
        return None;
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return None;
    }
    let mut out = root.to_path_buf();
    let mut component_count = 0usize;
    for component in candidate.components() {
        match component {
            Component::Normal(part) => {
                out.push(part);
                component_count += 1;
            }
            _ => return None,
        }
    }
    (component_count > 0).then_some(out)
}

fn derive_full_backup_key(
    passphrase: &str,
    kdf: &FullBackupKdf,
) -> Result<ContentKey, RuntimeError> {
    let salt = decode_hex(&kdf.salt)?;
    if kdf.name != FULL_BACKUP_KDF_ARGON2ID
        || kdf.context != FULL_BACKUP_KDF_CONTEXT
        || salt.len() != FULL_BACKUP_SALT_LEN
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
        .hash_password_into(passphrase.as_bytes(), &salt, &mut *bytes)
        .map_err(|error| RuntimeError::RecoveryBundleKdf(format!("{error:?}")))?;
    Ok(ContentKey::from_bytes(*bytes))
}

fn push_aad_bytes(aad: &mut Vec<u8>, field: &[u8]) {
    aad.extend_from_slice(&(field.len() as u64).to_le_bytes());
    aad.extend_from_slice(field);
}

fn full_backup_aad(
    kind: &str,
    schema_version: u32,
    storage_format_version: u32,
    app_version: &str,
    created_at_ms: u64,
    includes_blobs: bool,
    algorithm: &str,
    kdf: &FullBackupKdf,
) -> Vec<u8> {
    let mut aad = b"chaft:v1:full_backup:".to_vec();
    push_aad_bytes(&mut aad, kind.as_bytes());
    aad.extend_from_slice(&schema_version.to_le_bytes());
    aad.extend_from_slice(&storage_format_version.to_le_bytes());
    push_aad_bytes(&mut aad, app_version.as_bytes());
    aad.extend_from_slice(&created_at_ms.to_le_bytes());
    aad.push(u8::from(includes_blobs));
    push_aad_bytes(&mut aad, algorithm.as_bytes());
    push_aad_bytes(&mut aad, kdf.name.as_bytes());
    push_aad_bytes(&mut aad, kdf.context.as_bytes());
    push_aad_bytes(&mut aad, kdf.salt.as_bytes());
    aad.extend_from_slice(&kdf.memory_cost_kib.to_le_bytes());
    aad.extend_from_slice(&kdf.time_cost.to_le_bytes());
    aad.extend_from_slice(&kdf.parallelism.to_le_bytes());
    aad.extend_from_slice(&kdf.output_len.to_le_bytes());
    aad
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(value: &str) -> Result<Vec<u8>, RuntimeError> {
    if !value.len().is_multiple_of(2) {
        return Err(RuntimeError::InvalidEncryptedBackup);
    }
    let mut out = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().chunks_exact(2) {
        let high = decode_hex_nibble(pair[0])?;
        let low = decode_hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn decode_hex_nibble(byte: u8) -> Result<u8, RuntimeError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(RuntimeError::InvalidEncryptedBackup),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_restore_target_resolves_dot_and_places_staging_outside_target() {
        let parent = tempfile::tempdir().unwrap();
        let target = parent.path().join("restore-target");
        fs::create_dir_all(&target).unwrap();

        let from_dot = normalize_path_with_base(Path::new("."), &target);
        assert_eq!(from_dot, target);
        assert_eq!(
            normalize_path_with_base(&target.join("."), parent.path()),
            target
        );
        assert_eq!(
            normalize_path_with_base(Path::new("restore-target/."), parent.path()),
            target
        );
        assert!(normalize_restore_target_path(Path::new("/")).is_err());

        let staging = create_restore_staging_dir(&from_dot).unwrap();
        let canonical_target = fs::canonicalize(&target).unwrap();
        let canonical_staging = fs::canonicalize(staging.path()).unwrap();
        assert_eq!(canonical_staging.parent(), canonical_target.parent());
        assert!(!is_same_or_inside(&canonical_staging, &canonical_target));
        assert!(fs::read_dir(&target).unwrap().next().is_none());
    }

    #[test]
    fn backup_payload_plan_enforces_per_entry_cumulative_and_growth_caps() {
        let tempdir = tempfile::tempdir().unwrap();
        let small_a = tempdir.path().join("a.bin");
        let small_b = tempdir.path().join("b.bin");
        let large_entry = tempdir.path().join("large.bin");
        fs::write(&small_a, vec![1u8; 64]).unwrap();
        fs::write(&small_b, vec![2u8; 64]).unwrap();
        fs::write(&large_entry, vec![3u8; 81]).unwrap();

        // 1. Per-entry cap rejects a single oversized file before reading.
        let mut entry_cap_plan = BackupPayloadPlan::new(80, 200, 10);
        assert!(matches!(
            entry_cap_plan.add_file("large.bin".to_owned(), large_entry),
            Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup entry",
                actual_bytes: 81,
                max_bytes: 80,
            })
        ));

        // 2. Cumulative cap rejects multiple valid-sized files whose sum exceeds cap.
        let mut cumulative_plan = BackupPayloadPlan::new(80, 100, 10);
        cumulative_plan
            .add_file("a.bin".to_owned(), small_a.clone())
            .unwrap();
        assert!(matches!(
            cumulative_plan.add_file("b.bin".to_owned(), small_b.clone()),
            Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup extracted payload",
                actual_bytes: 128,
                max_bytes: 100,
            })
        ));

        // 3. Pass-2 bounded read still rejects a file that grows beyond the cap after planning.
        let mut growth_plan = BackupPayloadPlan::new(80, 100, 10);
        growth_plan
            .add_file("a.bin".to_owned(), small_a.clone())
            .unwrap();
        fs::write(&small_a, vec![9u8; 85]).unwrap();
        assert!(matches!(
            growth_plan.read_all_bounded(),
            Err(RuntimeError::MetadataFieldTooLarge {
                field: "encrypted backup entry",
                max_bytes: 80,
                ..
            })
        ));
    }
}
