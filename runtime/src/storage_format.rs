use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use chaft_search::SEARCH_INDEX_SCHEMA_VERSION;
use chaft_store::{EVENT_STORE_SCHEMA_VERSION, EventStore};
use serde::{Deserialize, Serialize};

use crate::{
    RuntimeError, RuntimePaths,
    local_file_io::{
        read_local_metadata_file_with_limit, sync_directory_tree, sync_secret_parent_directory,
        write_secret_file,
    },
    pending_commit::WorkspaceCommitLock,
};

pub const STORAGE_FORMAT_ENVELOPE_VERSION: u32 = 1;
pub const CURRENT_STORAGE_FORMAT_VERSION: u32 = 2;
pub const CURRENT_MIN_READER_STORAGE_FORMAT_VERSION: u32 = 1;
pub const CURRENT_OPENMLS_STORAGE_VERSION: u32 = 1;
pub const MAX_RETAINED_PRE_UPGRADE_SNAPSHOTS: usize = 3;
const STORAGE_FORMAT_FILE_MAX_BYTES: usize = 64 * 1024;
const PRE_UPGRADE_SNAPSHOT_PREFIX: &str = "pre-v";
const SNAPSHOT_HASH_BUFFER_BYTES: usize = 64 * 1024;

pub(crate) const EXTRA_STATE_DIRS: &[&str] = &[
    "invite-claims",
    "invite-response-receipts",
    "invite-profile-finalization",
    "join-request-inbox",
    "join-request-outbox",
    "join-response-inbox",
    "join-response-outbox",
];

static PRE_UPGRADE_SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageFormatEnvelope {
    pub envelope_version: u32,
    pub storage_format_version: u32,
    pub min_reader_version: u32,
    pub last_writer_app_version: String,
    pub sqlite_events_schema_version: u32,
    pub sqlite_search_schema_version: u32,
    pub openmls_storage_version: u32,
    pub created_at_ms: u64,
    pub last_migrated_at_ms: u64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreUpgradeSnapshotFileEntry {
    pub relative_path: String,
    pub byte_len: u64,
    pub blake3_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreUpgradeSnapshotManifest {
    pub schema_version: u32,
    pub from_storage_format_version: u32,
    pub to_storage_format_version: u32,
    pub from_sqlite_events_schema_version: u32,
    pub to_sqlite_events_schema_version: u32,
    pub app_version: String,
    pub created_at_ms: u64,
    pub files: Vec<PreUpgradeSnapshotFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageFormatStatus {
    pub storage_format_version: u32,
    pub min_reader_version: u32,
    pub sqlite_events_schema_version: u32,
    pub sqlite_search_schema_version: u32,
    pub openmls_storage_version: u32,
    pub last_writer_app_version: String,
    pub pre_upgrade_snapshot_count: usize,
    pub latest_pre_upgrade_snapshot: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PreparedStorageFormat {
    pub(crate) existing: Option<StorageFormatEnvelope>,
    pub(crate) upgraded_from_version: Option<u32>,
}

struct SnapshotStagingGuard {
    path: Option<PathBuf>,
}

impl SnapshotStagingGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for SnapshotStagingGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

impl RuntimePaths {
    pub fn storage_format_file(&self) -> PathBuf {
        self.data_dir.join("storage-format.json")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    pub fn pending_commits_dir(&self) -> PathBuf {
        self.data_dir.join("pending-commits")
    }
}

fn now_unix_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    millis.min(u128::from(u64::MAX)) as u64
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

fn private_dir_builder(recursive: bool) -> DirBuilder {
    let mut builder = DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}

fn ensure_private_dir(path: &Path) -> Result<(), RuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                return Err(RuntimeError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "refusing to use symlink or non-directory as private directory: {}",
                        path.display()
                    ),
                )));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            private_dir_builder(true).create(path)?;
            let metadata = fs::symlink_metadata(path)?;
            if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                return Err(RuntimeError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "refusing to use symlink or non-directory as private directory: {}",
                        path.display()
                    ),
                )));
            }
        }
        Err(error) => return Err(error.into()),
    }
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn create_exclusive_private_dir(path: &Path) -> Result<(), RuntimeError> {
    private_dir_builder(false).create(path)?;
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn copy_private_file(src: &Path, dst: &Path) -> Result<(), RuntimeError> {
    let mut reader = fs::File::open(src)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut writer = options.open(dst)?;
    io::copy(&mut reader, &mut writer)?;
    writer.sync_all()?;
    drop(writer);
    #[cfg(unix)]
    fs::set_permissions(dst, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

pub(crate) fn read_storage_format_envelope(
    paths: &RuntimePaths,
) -> Result<Option<StorageFormatEnvelope>, RuntimeError> {
    let format_path = paths.storage_format_file();
    let Some(bytes) = read_local_metadata_file_with_limit(
        &format_path,
        STORAGE_FORMAT_FILE_MAX_BYTES,
        "storage format envelope",
    )?
    else {
        return Ok(None);
    };
    let envelope: StorageFormatEnvelope = serde_json::from_slice(&bytes)?;
    Ok(Some(envelope))
}

/// Validates on-disk format compatibility before opening SQLite or writing any files.
///
/// - If `storage-format.json` declares a `min_reader_version` newer than this build supports,
///   returns `RuntimeError::NewerStorageFormat` without mutating any byte on disk.
/// - If an existing `events.db` predates `CURRENT_STORAGE_FORMAT_VERSION` or
///   `EVENT_STORE_SCHEMA_VERSION`, captures a WAL-safe `VACUUM INTO` snapshot plus keys and
///   desktop config files under `data_dir/backups/` before migrations run.
pub(crate) fn prepare_and_guard_data_dir(
    paths: &RuntimePaths,
) -> Result<PreparedStorageFormat, RuntimeError> {
    let existing = read_storage_format_envelope(paths)?;
    if let Some(envelope) = &existing {
        if envelope.envelope_version == 0
            || envelope.storage_format_version < envelope.min_reader_version
        {
            return Err(RuntimeError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "corrupt storage-format.json envelope versions",
            )));
        }
        if envelope.min_reader_version > CURRENT_STORAGE_FORMAT_VERSION {
            tracing::warn!(
                found_format_version = envelope.storage_format_version,
                min_reader_version = envelope.min_reader_version,
                max_supported_version = CURRENT_STORAGE_FORMAT_VERSION,
                last_writer_app_version = %envelope.last_writer_app_version,
                "refusing to open data directory written by newer Chaft format"
            );
            return Err(RuntimeError::NewerStorageFormat {
                found_format_version: envelope.storage_format_version,
                min_reader_version: envelope.min_reader_version,
                max_supported_version: CURRENT_STORAGE_FORMAT_VERSION,
                last_writer_app_version: envelope.last_writer_app_version.clone(),
            });
        }
    }

    let db_exists = match fs::symlink_metadata(&paths.event_store) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
                return Err(RuntimeError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "refusing to open symlink or non-regular event store: {}",
                        paths.event_store.display()
                    ),
                )));
            }
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    let prior_db_schema = if db_exists {
        EventStore::read_file_schema_version_without_migration(&paths.event_store)?
    } else {
        0
    };
    if db_exists && prior_db_schema > EVENT_STORE_SCHEMA_VERSION {
        return Err(RuntimeError::NewerStorageFormat {
            found_format_version: existing
                .as_ref()
                .map_or(prior_db_schema, |env| env.storage_format_version),
            min_reader_version: prior_db_schema,
            max_supported_version: CURRENT_STORAGE_FORMAT_VERSION,
            last_writer_app_version: existing.as_ref().map_or_else(
                || "newer Chaft release".to_owned(),
                |env| env.last_writer_app_version.clone(),
            ),
        });
    }

    let prior_format_version = existing
        .as_ref()
        .map_or(if db_exists { 1 } else { 0 }, |env| {
            env.storage_format_version
        });
    let needs_upgrade_snapshot = db_exists
        && (prior_format_version < CURRENT_STORAGE_FORMAT_VERSION
            || prior_db_schema < EVENT_STORE_SCHEMA_VERSION);

    if needs_upgrade_snapshot {
        // Desktop startup can open the same profile on concurrent workers. Keep the
        // lookup and creation together, and keep key+event writes out of the snapshot.
        let _snapshot_lock = WorkspaceCommitLock::acquire(&paths.data_dir)?;
        if let Some(existing_snapshot) = find_active_pre_upgrade_snapshot(
            paths,
            CURRENT_STORAGE_FORMAT_VERSION,
            EVENT_STORE_SCHEMA_VERSION,
        )? {
            tracing::info!(
                from_format = prior_format_version,
                to_format = CURRENT_STORAGE_FORMAT_VERSION,
                from_schema = prior_db_schema,
                to_schema = EVENT_STORE_SCHEMA_VERSION,
                snapshot = %existing_snapshot.display(),
                "preserving existing genuine pre-upgrade storage snapshot across retry"
            );
        } else {
            let snapshot_dir = create_pre_upgrade_snapshot(
                paths,
                prior_format_version,
                CURRENT_STORAGE_FORMAT_VERSION,
                prior_db_schema,
                EVENT_STORE_SCHEMA_VERSION,
            )?;
            tracing::info!(
                from_format = prior_format_version,
                to_format = CURRENT_STORAGE_FORMAT_VERSION,
                from_schema = prior_db_schema,
                to_schema = EVENT_STORE_SCHEMA_VERSION,
                snapshot = %snapshot_dir.display(),
                "created pre-upgrade storage snapshot"
            );
            prune_old_pre_upgrade_snapshots(
                paths,
                MAX_RETAINED_PRE_UPGRADE_SNAPSHOTS,
                Some((CURRENT_STORAGE_FORMAT_VERSION, EVENT_STORE_SCHEMA_VERSION)),
            )?;
        }
    }

    Ok(PreparedStorageFormat {
        existing,
        upgraded_from_version: needs_upgrade_snapshot.then_some(prior_format_version),
    })
}

pub(crate) fn commit_storage_format_envelope(
    paths: &RuntimePaths,
    prepared: &PreparedStorageFormat,
) -> Result<StorageFormatEnvelope, RuntimeError> {
    let on_disk_existing = read_storage_format_envelope(paths)?;
    if let Some(on_disk) = &on_disk_existing
        && on_disk.min_reader_version > CURRENT_STORAGE_FORMAT_VERSION
    {
        return Err(RuntimeError::NewerStorageFormat {
            found_format_version: on_disk.storage_format_version,
            min_reader_version: on_disk.min_reader_version,
            max_supported_version: CURRENT_STORAGE_FORMAT_VERSION,
            last_writer_app_version: on_disk.last_writer_app_version.clone(),
        });
    }

    let now = now_unix_ms();
    let baseline = on_disk_existing.as_ref().or(prepared.existing.as_ref());
    let merged_existing = match (prepared.existing.as_ref(), on_disk_existing.as_ref()) {
        (Some(prep), Some(disk)) => Some(StorageFormatEnvelope {
            envelope_version: prep.envelope_version.max(disk.envelope_version),
            storage_format_version: prep.storage_format_version.max(disk.storage_format_version),
            min_reader_version: prep.min_reader_version.max(disk.min_reader_version),
            last_writer_app_version: disk.last_writer_app_version.clone(),
            sqlite_events_schema_version: prep
                .sqlite_events_schema_version
                .max(disk.sqlite_events_schema_version),
            sqlite_search_schema_version: prep
                .sqlite_search_schema_version
                .max(disk.sqlite_search_schema_version),
            openmls_storage_version: prep
                .openmls_storage_version
                .max(disk.openmls_storage_version),
            created_at_ms: prep.created_at_ms.min(disk.created_at_ms),
            last_migrated_at_ms: prep.last_migrated_at_ms.max(disk.last_migrated_at_ms),
            extra: {
                let mut merged = prep.extra.clone();
                merged.extend(disk.extra.clone());
                merged
            },
        }),
        (Some(prep), None) => Some(prep.clone()),
        (None, Some(disk)) => Some(disk.clone()),
        (None, None) => None,
    };

    let created_at_ms = merged_existing
        .as_ref()
        .map_or(now, |envelope| envelope.created_at_ms);
    let last_migrated_at_ms =
        if prepared.upgraded_from_version.is_some() || merged_existing.is_none() {
            now
        } else {
            merged_existing
                .as_ref()
                .map_or(now, |envelope| envelope.last_migrated_at_ms)
        };
    let envelope = StorageFormatEnvelope {
        envelope_version: merged_existing
            .as_ref()
            .map_or(STORAGE_FORMAT_ENVELOPE_VERSION, |env| {
                env.envelope_version.max(STORAGE_FORMAT_ENVELOPE_VERSION)
            }),
        storage_format_version: merged_existing.as_ref().map_or(
            CURRENT_STORAGE_FORMAT_VERSION,
            |env| {
                env.storage_format_version
                    .max(CURRENT_STORAGE_FORMAT_VERSION)
            },
        ),
        min_reader_version: merged_existing.as_ref().map_or(
            CURRENT_MIN_READER_STORAGE_FORMAT_VERSION,
            |env| {
                env.min_reader_version
                    .max(CURRENT_MIN_READER_STORAGE_FORMAT_VERSION)
            },
        ),
        last_writer_app_version: env!("CARGO_PKG_VERSION").to_owned(),
        sqlite_events_schema_version: merged_existing.as_ref().map_or(
            EVENT_STORE_SCHEMA_VERSION,
            |env| {
                env.sqlite_events_schema_version
                    .max(EVENT_STORE_SCHEMA_VERSION)
            },
        ),
        sqlite_search_schema_version: merged_existing.as_ref().map_or(
            SEARCH_INDEX_SCHEMA_VERSION,
            |env| {
                env.sqlite_search_schema_version
                    .max(SEARCH_INDEX_SCHEMA_VERSION)
            },
        ),
        openmls_storage_version: merged_existing.as_ref().map_or(
            CURRENT_OPENMLS_STORAGE_VERSION,
            |env| {
                env.openmls_storage_version
                    .max(CURRENT_OPENMLS_STORAGE_VERSION)
            },
        ),
        created_at_ms,
        last_migrated_at_ms,
        extra: merged_existing
            .as_ref()
            .map(|env| env.extra.clone())
            .unwrap_or_default(),
    };

    let should_write = baseline != Some(&envelope);
    if should_write {
        let bytes = serde_json::to_vec_pretty(&envelope)?;
        write_secret_file(&paths.storage_format_file(), &bytes)?;
    }
    Ok(envelope)
}

pub(crate) fn inspect_storage_format_status(
    paths: &RuntimePaths,
) -> Result<StorageFormatStatus, RuntimeError> {
    let envelope = read_storage_format_envelope(paths)?.unwrap_or(StorageFormatEnvelope {
        envelope_version: STORAGE_FORMAT_ENVELOPE_VERSION,
        storage_format_version: CURRENT_STORAGE_FORMAT_VERSION,
        min_reader_version: CURRENT_MIN_READER_STORAGE_FORMAT_VERSION,
        last_writer_app_version: env!("CARGO_PKG_VERSION").to_owned(),
        sqlite_events_schema_version: EVENT_STORE_SCHEMA_VERSION,
        sqlite_search_schema_version: SEARCH_INDEX_SCHEMA_VERSION,
        openmls_storage_version: CURRENT_OPENMLS_STORAGE_VERSION,
        created_at_ms: 0,
        last_migrated_at_ms: 0,
        extra: BTreeMap::new(),
    });
    let snapshots = list_pre_upgrade_snapshots(paths)?;
    let latest_pre_upgrade_snapshot = snapshots
        .last()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    Ok(StorageFormatStatus {
        storage_format_version: envelope.storage_format_version,
        min_reader_version: envelope.min_reader_version,
        sqlite_events_schema_version: envelope.sqlite_events_schema_version,
        sqlite_search_schema_version: envelope.sqlite_search_schema_version,
        openmls_storage_version: envelope.openmls_storage_version,
        last_writer_app_version: envelope.last_writer_app_version,
        pre_upgrade_snapshot_count: snapshots.len(),
        latest_pre_upgrade_snapshot,
    })
}

fn create_pre_upgrade_snapshot(
    paths: &RuntimePaths,
    from_format: u32,
    to_format: u32,
    from_sqlite: u32,
    to_sqlite: u32,
) -> Result<PathBuf, RuntimeError> {
    let backups_dir = paths.backups_dir();
    ensure_private_dir(&backups_dir)?;
    let timestamp = now_unix_ms();
    let seq = PRE_UPGRADE_SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir_name = format!(
        "{PRE_UPGRADE_SNAPSHOT_PREFIX}{from_format}-to-v{to_format}-{timestamp}-{}-{seq:06}",
        std::process::id()
    );
    let staging_dir = backups_dir.join(format!(".{dir_name}.staging"));
    let final_dir = backups_dir.join(&dir_name);
    create_exclusive_private_dir(&staging_dir)?;
    let mut staging_guard = SnapshotStagingGuard::new(staging_dir.clone());

    let mut entries = BTreeMap::<String, PreUpgradeSnapshotFileEntry>::new();

    // 1. Consistent SQLite snapshot via read-only VACUUM INTO (safe under active WAL).
    let db_dest = staging_dir.join("events.db");
    EventStore::snapshot_file_without_migration(&paths.event_store, &db_dest)?;
    #[cfg(unix)]
    fs::set_permissions(&db_dest, fs::Permissions::from_mode(0o600))?;
    record_snapshot_entry(&mut entries, "events.db", &db_dest)?;

    // 2. Copy critical top-level metadata, identity, config, and ledger files if present.
    let single_files: &[(&Path, &str)] = &[
        (&paths.identity_file, "device.json"),
        (&paths.storage_format_file(), "storage-format.json"),
        (&paths.blob_transfer_ledger, "blob-transfer-ledger.json"),
        (
            &paths.compromise_response_ledger,
            "compromise-response-ledger.json",
        ),
    ];
    for (src, rel) in single_files {
        if is_regular_file_no_follow(src) {
            let dest = staging_dir.join(rel);
            copy_private_file(src, &dest)?;
            record_snapshot_entry(&mut entries, rel, &dest)?;
        }
    }
    for optional_name in [
        "desktop.json",
        "workspace-invite-artifacts.json",
        crate::desktop_drafts::DRAFT_FILE,
    ] {
        let src = paths.data_dir.join(optional_name);
        if is_regular_file_no_follow(&src) {
            let dest = staging_dir.join(optional_name);
            copy_private_file(&src, &dest)?;
            record_snapshot_entry(&mut entries, optional_name, &dest)?;
        }
    }

    // 3. Copy keys/** recursively (content keys, OpenMLS groups & key packages).
    if is_directory_no_follow(&paths.workspace_keys_dir) {
        copy_dir_recursively(
            &paths.workspace_keys_dir,
            &staging_dir.join("keys"),
            "keys",
            &mut entries,
        )?;
    }

    // 4. Copy invite and join-request/response state directories if present.
    for dir_name in EXTRA_STATE_DIRS {
        let src_dir = paths.data_dir.join(dir_name);
        if is_directory_no_follow(&src_dir) {
            copy_dir_recursively(
                &src_dir,
                &staging_dir.join(dir_name),
                dir_name,
                &mut entries,
            )?;
        }
    }

    let manifest = PreUpgradeSnapshotManifest {
        schema_version: 1,
        from_storage_format_version: from_format,
        to_storage_format_version: to_format,
        from_sqlite_events_schema_version: from_sqlite,
        to_sqlite_events_schema_version: to_sqlite,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_at_ms: timestamp,
        files: entries.into_values().collect(),
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    write_secret_file(&staging_dir.join("snapshot-manifest.json"), &manifest_bytes)?;
    sync_directory_tree(&staging_dir)?;

    fs::rename(&staging_dir, &final_dir)?;
    sync_secret_parent_directory(&backups_dir)?;
    staging_guard.disarm();
    Ok(final_dir)
}

fn copy_dir_recursively(
    source_dir: &Path,
    dest_dir: &Path,
    rel_prefix: &str,
    entries: &mut BTreeMap<String, PreUpgradeSnapshotFileEntry>,
) -> Result<(), RuntimeError> {
    ensure_private_dir(dest_dir)?;
    for entry in fs::read_dir(source_dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let src_path = entry.path();
        let dst_path = dest_dir.join(&name);
        let rel_path = format!("{rel_prefix}/{name_str}");
        if file_type.is_dir() {
            copy_dir_recursively(&src_path, &dst_path, &rel_path, entries)?;
        } else if file_type.is_file() {
            copy_private_file(&src_path, &dst_path)?;
            record_snapshot_entry(entries, &rel_path, &dst_path)?;
        }
    }
    Ok(())
}

fn record_snapshot_entry(
    entries: &mut BTreeMap<String, PreUpgradeSnapshotFileEntry>,
    relative_path: &str,
    file_path: &Path,
) -> Result<(), RuntimeError> {
    let mut file = fs::File::open(file_path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; SNAPSHOT_HASH_BUFFER_BYTES];
    let mut byte_len = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        byte_len = byte_len.saturating_add(read as u64);
    }
    entries.insert(
        relative_path.to_owned(),
        PreUpgradeSnapshotFileEntry {
            relative_path: relative_path.to_owned(),
            byte_len,
            blake3_hex: hasher.finalize().to_hex().to_string(),
        },
    );
    Ok(())
}

pub(crate) fn list_pre_upgrade_snapshots(
    paths: &RuntimePaths,
) -> Result<Vec<PathBuf>, RuntimeError> {
    let backups_dir = paths.backups_dir();
    if !backups_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    for entry in fs::read_dir(&backups_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if entry.file_type()?.is_dir()
            && name_str.starts_with(PRE_UPGRADE_SNAPSHOT_PREFIX)
            && !name_str.ends_with(".staging")
        {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn read_snapshot_manifest(snapshot_dir: &Path) -> Option<PreUpgradeSnapshotManifest> {
    let manifest_path = snapshot_dir.join("snapshot-manifest.json");
    let bytes = read_local_metadata_file_with_limit(
        &manifest_path,
        16 * 1024 * 1024,
        "pre-upgrade snapshot manifest",
    )
    .ok()??;
    let manifest: PreUpgradeSnapshotManifest = serde_json::from_slice(&bytes).ok()?;
    if manifest.schema_version != 1 || !is_regular_file_no_follow(&snapshot_dir.join("events.db")) {
        return None;
    }
    Some(manifest)
}

fn snapshot_targets_upgrade(snapshot_dir: &Path, target_format: u32, target_sqlite: u32) -> bool {
    read_snapshot_manifest(snapshot_dir).is_some_and(|manifest| {
        manifest.to_storage_format_version == target_format
            && manifest.to_sqlite_events_schema_version == target_sqlite
            && (manifest.from_storage_format_version < target_format
                || manifest.from_sqlite_events_schema_version < target_sqlite)
    })
}

fn find_active_pre_upgrade_snapshot(
    paths: &RuntimePaths,
    target_format: u32,
    target_sqlite: u32,
) -> Result<Option<PathBuf>, RuntimeError> {
    let snapshots = list_pre_upgrade_snapshots(paths)?;
    Ok(snapshots
        .into_iter()
        .find(|dir| snapshot_targets_upgrade(dir, target_format, target_sqlite)))
}

fn prune_old_pre_upgrade_snapshots(
    paths: &RuntimePaths,
    keep_count: usize,
    pin_target: Option<(u32, u32)>,
) -> Result<(), RuntimeError> {
    let snapshots = list_pre_upgrade_snapshots(paths)?;
    if snapshots.len() <= keep_count {
        return Ok(());
    }
    let mut remove_budget = snapshots.len() - keep_count;
    for candidate in &snapshots {
        if remove_budget == 0 {
            break;
        }
        if let Some((target_format, target_sqlite)) = pin_target
            && snapshot_targets_upgrade(candidate, target_format, target_sqlite)
        {
            continue;
        }
        let _ = fs::remove_dir_all(candidate);
        remove_budget -= 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_private_dir_creates_dir_and_rejects_regular_files() {
        let tempdir = tempfile::tempdir().unwrap();
        let private_dir = tempdir.path().join("private-backups");
        ensure_private_dir(&private_dir).unwrap();
        assert!(is_directory_no_follow(&private_dir));
        #[cfg(unix)]
        {
            let mode = fs::symlink_metadata(&private_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }

        let regular_file = tempdir.path().join("not-a-dir");
        fs::write(&regular_file, b"hello").unwrap();
        assert!(ensure_private_dir(&regular_file).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn ensure_private_dir_rejects_symlinks_without_modifying_target_permissions() {
        use std::os::unix::fs::symlink;

        let tempdir = tempfile::tempdir().unwrap();
        let outside_target = tempdir.path().join("outside-target");
        fs::create_dir(&outside_target).unwrap();
        fs::set_permissions(&outside_target, fs::Permissions::from_mode(0o755)).unwrap();

        let dir_link = tempdir.path().join("backups-link");
        symlink(&outside_target, &dir_link).unwrap();
        assert!(ensure_private_dir(&dir_link).is_err());
        let mode_after = fs::symlink_metadata(&outside_target)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode_after, 0o755);

        let dangling_link = tempdir.path().join("dangling-link");
        symlink(tempdir.path().join("does-not-exist"), &dangling_link).unwrap();
        assert!(ensure_private_dir(&dangling_link).is_err());
    }
}
