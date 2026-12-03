use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    process,
    sync::{
        Mutex, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard,
        atomic::{AtomicU64, Ordering},
    },
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use chaft_net::PeerAddress;
use serde::{Deserialize, Serialize};

use crate::{
    BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES, BLOB_TRANSFER_ATTEMPT_ID_MAX_BYTES,
    BLOB_TRANSFER_LEDGER_MAX_BYTES, BLOB_TRANSFER_LEDGER_MAX_ENTRIES,
    BLOB_TRANSFER_LEDGER_SCHEMA_VERSION, BlobTransferAttempt, BlobTransferLedger, BlobTransferMode,
    BlobTransferStatus, LocalRuntime, RuntimeError, now_unix_ms,
    read_local_metadata_file_with_limit, truncate_string_bytes, truncate_string_option_bytes,
    validate_peer_address, write_secret_file,
};

const BLOB_GC_PINS_FILE: &str = "blob-gc-pins.json";
const BLOB_GC_LOCK_FILE: &str = ".blob-gc.lock";
const BLOB_GC_PIN_LOCK_FILE: &str = ".blob-gc-pins.lock";
const BLOB_GC_PINS_SCHEMA_VERSION: u32 = 1;
const BLOB_GC_PINS_MAX_BYTES: usize = 1024 * 1024;
const BLOB_GC_PINS_MAX_ENTRIES: usize = 4_096;
const BLOB_GC_PIN_LEASE_TTL_MS: u64 = 15 * 60 * 1_000;

static BLOB_TRANSFER_LEDGER_LOCK: Mutex<()> = Mutex::new(());
static BLOB_GC_PIN_FILE_LOCK: Mutex<()> = Mutex::new(());
static BLOB_GC_LEASE_SEQ: AtomicU64 = AtomicU64::new(0);
pub(crate) static BLOB_GC_COORDINATION_LOCK: RwLock<()> = RwLock::new(());

struct CrossProcessLockFile {
    file: fs::File,
}

impl CrossProcessLockFile {
    fn open(dir: &Path, name: &str) -> Result<fs::File, RuntimeError> {
        fs::create_dir_all(dir)?;
        let path = dir.join(name);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let file = options.open(&path)?;
        #[cfg(unix)]
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }

    fn acquire_shared(dir: &Path, name: &str) -> Result<Self, RuntimeError> {
        let file = Self::open(dir, name)?;
        file.lock_shared()?;
        Ok(Self { file })
    }

    fn acquire_exclusive(dir: &Path, name: &str) -> Result<Self, RuntimeError> {
        let file = Self::open(dir, name)?;
        file.lock()?;
        Ok(Self { file })
    }
}

impl Drop for CrossProcessLockFile {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub(crate) struct BlobGcReadGuard {
    _cross_process: CrossProcessLockFile,
    _in_process: RwLockReadGuard<'static, ()>,
}

impl BlobGcReadGuard {
    pub(crate) fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        let in_process = BLOB_GC_COORDINATION_LOCK
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cross_process = CrossProcessLockFile::acquire_shared(data_dir, BLOB_GC_LOCK_FILE)?;
        Ok(Self {
            _cross_process: cross_process,
            _in_process: in_process,
        })
    }
}

pub(crate) struct BlobGcWriteGuard {
    _cross_process: CrossProcessLockFile,
    _in_process: RwLockWriteGuard<'static, ()>,
}

impl BlobGcWriteGuard {
    pub(crate) fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        let in_process = BLOB_GC_COORDINATION_LOCK
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cross_process = CrossProcessLockFile::acquire_exclusive(data_dir, BLOB_GC_LOCK_FILE)?;
        Ok(Self {
            _cross_process: cross_process,
            _in_process: in_process,
        })
    }
}

type ActiveBlobPinsMap = Mutex<BTreeMap<(PathBuf, String), usize>>;
static ACTIVE_BLOB_GC_PINS: OnceLock<ActiveBlobPinsMap> = OnceLock::new();

fn active_blob_gc_pins_map() -> &'static ActiveBlobPinsMap {
    ACTIVE_BLOB_GC_PINS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedBlobGcPin {
    lease_id: String,
    blob_hash: String,
    pid: u32,
    expires_at_unix_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedBlobGcPins {
    schema_version: u32,
    entries: Vec<PersistedBlobGcPin>,
}

impl Default for PersistedBlobGcPins {
    fn default() -> Self {
        Self {
            schema_version: BLOB_GC_PINS_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

pub(crate) struct BlobGcPinGuard {
    store_root: PathBuf,
    pins_file_path: PathBuf,
    blob_hash: String,
    lease_id: String,
}

impl Drop for BlobGcPinGuard {
    fn drop(&mut self) {
        {
            let mut pins = active_blob_gc_pins_map()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let key = (self.store_root.clone(), self.blob_hash.clone());
            if let Some(count) = pins.get_mut(&key) {
                if *count <= 1 {
                    pins.remove(&key);
                } else {
                    *count -= 1;
                }
            }
        }
        let _file_guard = BLOB_GC_PIN_FILE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _cross_pin_lock = self
            .pins_file_path
            .parent()
            .and_then(|dir| CrossProcessLockFile::acquire_exclusive(dir, BLOB_GC_PIN_LOCK_FILE).ok());
        if let Ok(mut persisted) = read_persisted_blob_gc_pins(&self.pins_file_path) {
            let before = persisted.entries.len();
            let now = now_unix_ms();
            persisted
                .entries
                .retain(|entry| entry.lease_id != self.lease_id && entry.expires_at_unix_ms > now);
            if persisted.entries.len() != before {
                let _ = write_persisted_blob_gc_pins(&self.pins_file_path, &persisted);
            }
        }
    }
}

impl LocalRuntime {
    pub fn blob_transfer_ledger(&self) -> Result<BlobTransferLedger, RuntimeError> {
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.read_blob_transfer_ledger()
    }

    pub(crate) fn read_blob_transfer_ledger(&self) -> Result<BlobTransferLedger, RuntimeError> {
        ensure_regular_or_absent_file(&self.paths.blob_transfer_ledger, "blob transfer ledger")?;
        let Some(bytes) = read_local_metadata_file_with_limit(
            &self.paths.blob_transfer_ledger,
            BLOB_TRANSFER_LEDGER_MAX_BYTES,
            "blob transfer ledger",
        )?
        else {
            return Ok(BlobTransferLedger::default());
        };
        let mut ledger = serde_json::from_slice::<BlobTransferLedger>(&bytes)?;
        if ledger.schema_version != BLOB_TRANSFER_LEDGER_SCHEMA_VERSION {
            ledger = BlobTransferLedger::default();
        } else {
            trim_blob_transfer_ledger(&mut ledger.entries);
            for entry in &mut ledger.entries {
                entry.normalize_after_read();
            }
        }
        Ok(ledger)
    }

    pub(crate) fn write_blob_transfer_ledger(
        &self,
        ledger: &BlobTransferLedger,
    ) -> Result<(), RuntimeError> {
        ensure_regular_or_absent_file(&self.paths.blob_transfer_ledger, "blob transfer ledger")?;
        let bytes = serde_json::to_vec_pretty(ledger)?;
        write_secret_file(&self.paths.blob_transfer_ledger, &bytes)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_blob_transfer_started(
        &self,
        workspace_id: &str,
        peer: &PeerAddress,
        blob_hash: &str,
        mode: BlobTransferMode,
        total_byte_len: u64,
        chunk_size: Option<u64>,
        chunk_hashes: Vec<String>,
        planned_chunk_hashes: Vec<String>,
        remote_available_chunk_hashes: Vec<String>,
    ) -> Result<BlobTransferAttempt, RuntimeError> {
        validate_peer_address(peer)?;
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_blob_transfer_ledger()?;
        let attempt_count = ledger
            .entries
            .iter()
            .filter(|entry| {
                entry.workspace_id == workspace_id
                    && entry.peer_id == peer.peer_id.0
                    && entry.peer_endpoint == peer.endpoint
                    && entry.blob_hash == blob_hash
            })
            .count() as u32
            + 1;
        let started_at_unix_ms = now_unix_ms();
        let mut attempt_id = format!(
            "{}:{}:{}:{}",
            started_at_unix_ms, attempt_count, peer.peer_id.0, blob_hash
        );
        truncate_string_bytes(&mut attempt_id, BLOB_TRANSFER_ATTEMPT_ID_MAX_BYTES);
        let attempt = BlobTransferAttempt {
            attempt_id,
            workspace_id: workspace_id.to_owned(),
            peer_id: peer.peer_id.0.clone(),
            peer_endpoint: peer.endpoint.clone(),
            blob_hash: blob_hash.to_owned(),
            mode,
            status: BlobTransferStatus::InProgress,
            attempt_count,
            total_byte_len,
            chunk_size,
            chunk_count: chunk_hashes.len(),
            chunk_hashes,
            planned_chunk_count: planned_chunk_hashes.len(),
            planned_chunk_hashes,
            remote_available_chunk_count: remote_available_chunk_hashes.len(),
            remote_available_chunk_hashes,
            started_at_unix_ms,
            finished_at_unix_ms: None,
            error: None,
        };
        ledger.entries.push(attempt.clone());
        trim_blob_transfer_ledger(&mut ledger.entries);
        self.write_blob_transfer_ledger(&ledger)?;
        Ok(attempt)
    }

    pub(crate) fn record_blob_transfer_finished(
        &self,
        started: &BlobTransferAttempt,
        status: BlobTransferStatus,
        error: Option<String>,
    ) -> Result<BlobTransferAttempt, RuntimeError> {
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_blob_transfer_ledger()?;
        let mut finished = started.clone();
        finished.status = status;
        finished.finished_at_unix_ms = Some(now_unix_ms());
        finished.error = error;
        truncate_string_option_bytes(&mut finished.error, BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES);

        if let Some(entry) = ledger
            .entries
            .iter_mut()
            .find(|entry| entry.attempt_id == started.attempt_id)
        {
            *entry = finished.clone();
        } else {
            ledger.entries.push(finished.clone());
        }
        trim_blob_transfer_ledger(&mut ledger.entries);
        self.write_blob_transfer_ledger(&ledger)?;
        Ok(finished)
    }

    pub(crate) fn reconcile_completed_blob_transfer_attempts(
        &self,
        workspace_id: &str,
        peer: &PeerAddress,
        blob_hash: &str,
    ) -> Result<Vec<BlobTransferAttempt>, RuntimeError> {
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_blob_transfer_ledger()?;
        let finished_at_unix_ms = now_unix_ms();
        let mut reconciled = Vec::new();

        for entry in &mut ledger.entries {
            if entry.workspace_id == workspace_id
                && entry.peer_id == peer.peer_id.0
                && entry.peer_endpoint == peer.endpoint
                && entry.blob_hash == blob_hash
                && entry.status != BlobTransferStatus::Succeeded
            {
                entry.status = BlobTransferStatus::Succeeded;
                entry.finished_at_unix_ms = Some(finished_at_unix_ms);
                entry.error = None;
                reconciled.push(entry.clone());
            }
        }

        if !reconciled.is_empty() {
            self.write_blob_transfer_ledger(&ledger)?;
        }
        Ok(reconciled)
    }

    pub(crate) fn reconcile_satisfied_blob_transfer_attempts(
        &self,
        workspace_id: &str,
        blob_hash: &str,
    ) -> Result<Vec<BlobTransferAttempt>, RuntimeError> {
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_blob_transfer_ledger()?;
        let finished_at_unix_ms = now_unix_ms();
        let mut reconciled = Vec::new();

        for entry in &mut ledger.entries {
            if entry.workspace_id == workspace_id
                && entry.blob_hash == blob_hash
                && entry.status != BlobTransferStatus::Succeeded
            {
                entry.status = BlobTransferStatus::Succeeded;
                entry.finished_at_unix_ms = Some(finished_at_unix_ms);
                entry.error = None;
                reconciled.push(entry.clone());
            }
        }

        if !reconciled.is_empty() {
            self.write_blob_transfer_ledger(&ledger)?;
        }
        Ok(reconciled)
    }

    pub(crate) fn in_flight_blob_transfer_hashes(&self) -> Result<BTreeSet<String>, RuntimeError> {
        let _guard = BLOB_TRANSFER_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let ledger = self.read_blob_transfer_ledger()?;
        Ok(ledger
            .entries
            .into_iter()
            .filter(|entry| {
                entry.status == BlobTransferStatus::InProgress
                    && is_valid_blob_hash(&entry.blob_hash)
            })
            .map(|entry| entry.blob_hash)
            .collect())
    }

    pub(crate) fn pin_blob_for_gc(&self, blob_hash: &str) -> Result<BlobGcPinGuard, RuntimeError> {
        if !is_valid_blob_hash(blob_hash) {
            return Err(chaft_media::MediaError::InvalidHash.into());
        }
        let store_root = self.canonical_or_raw_blob_store_root();
        let pins_file_path = self.paths.data_dir.join(BLOB_GC_PINS_FILE);
        let seq = BLOB_GC_LEASE_SEQ.fetch_add(1, Ordering::Relaxed);
        let lease_id = format!("{}:{}:{}", process::id(), now_unix_ms(), seq);
        {
            let mut pins = active_blob_gc_pins_map()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let entry = pins
                .entry((store_root.clone(), blob_hash.to_owned()))
                .or_insert(0);
            *entry += 1;
        }
        let persist_result = {
            let _file_guard = BLOB_GC_PIN_FILE_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _cross_pin_lock = CrossProcessLockFile::acquire_exclusive(
                &self.paths.data_dir,
                BLOB_GC_PIN_LOCK_FILE,
            )?;
            let now = now_unix_ms();
            let mut persisted = read_persisted_blob_gc_pins(&pins_file_path).unwrap_or_default();
            persisted
                .entries
                .retain(|entry| entry.expires_at_unix_ms > now);
            persisted.entries.push(PersistedBlobGcPin {
                lease_id: lease_id.clone(),
                blob_hash: blob_hash.to_owned(),
                pid: process::id(),
                expires_at_unix_ms: now.saturating_add(BLOB_GC_PIN_LEASE_TTL_MS),
            });
            if persisted.entries.len() > BLOB_GC_PINS_MAX_ENTRIES {
                let remove_count = persisted.entries.len() - BLOB_GC_PINS_MAX_ENTRIES;
                persisted.entries.drain(0..remove_count);
            }
            write_persisted_blob_gc_pins(&pins_file_path, &persisted)
        };
        if let Err(error) = persist_result {
            let mut pins = active_blob_gc_pins_map()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let key = (store_root, blob_hash.to_owned());
            if let Some(count) = pins.get_mut(&key) {
                if *count <= 1 {
                    pins.remove(&key);
                } else {
                    *count -= 1;
                }
            }
            return Err(error);
        }
        Ok(BlobGcPinGuard {
            store_root,
            pins_file_path,
            blob_hash: blob_hash.to_owned(),
            lease_id,
        })
    }

    pub(crate) fn active_blob_gc_pin_hashes(&self) -> Result<BTreeSet<String>, RuntimeError> {
        let store_root = self.canonical_or_raw_blob_store_root();
        let mut hashes = BTreeSet::new();
        {
            let pins = active_blob_gc_pins_map()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for ((pinned_root, blob_hash), count) in pins.iter() {
                if *count > 0 && pinned_root == &store_root && is_valid_blob_hash(blob_hash) {
                    hashes.insert(blob_hash.clone());
                }
            }
        }
        let pins_file_path = self.paths.data_dir.join(BLOB_GC_PINS_FILE);
        let _file_guard = BLOB_GC_PIN_FILE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _cross_pin_lock =
            CrossProcessLockFile::acquire_exclusive(&self.paths.data_dir, BLOB_GC_PIN_LOCK_FILE)?;
        let now = now_unix_ms();
        let persisted = read_persisted_blob_gc_pins(&pins_file_path)?;
        for entry in persisted.entries {
            if entry.expires_at_unix_ms > now && is_valid_blob_hash(&entry.blob_hash) {
                hashes.insert(entry.blob_hash);
            }
        }
        Ok(hashes)
    }

    fn canonical_or_raw_blob_store_root(&self) -> PathBuf {
        fs::canonicalize(&self.paths.blob_store).unwrap_or_else(|_| self.paths.blob_store.clone())
    }
}

fn trim_blob_transfer_ledger(entries: &mut Vec<BlobTransferAttempt>) {
    while entries.len() > BLOB_TRANSFER_LEDGER_MAX_ENTRIES {
        if let Some(pos) = entries
            .iter()
            .position(|entry| entry.status != BlobTransferStatus::InProgress)
        {
            entries.remove(pos);
        } else {
            entries.remove(0);
        }
    }
}

fn is_valid_blob_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn ensure_regular_or_absent_file(path: &Path, label: &str) -> Result<(), RuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
                return Err(RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("{label} cannot be a symbolic link or directory"),
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn read_persisted_blob_gc_pins(path: &Path) -> Result<PersistedBlobGcPins, RuntimeError> {
    ensure_regular_or_absent_file(path, "blob GC pin ledger")?;
    let Some(bytes) =
        read_local_metadata_file_with_limit(path, BLOB_GC_PINS_MAX_BYTES, "blob GC pin ledger")?
    else {
        return Ok(PersistedBlobGcPins::default());
    };
    let persisted = serde_json::from_slice::<PersistedBlobGcPins>(&bytes)?;
    if persisted.schema_version != BLOB_GC_PINS_SCHEMA_VERSION {
        return Ok(PersistedBlobGcPins::default());
    }
    Ok(persisted)
}

fn write_persisted_blob_gc_pins(
    path: &Path,
    persisted: &PersistedBlobGcPins,
) -> Result<(), RuntimeError> {
    ensure_regular_or_absent_file(path, "blob GC pin ledger")?;
    let bytes = serde_json::to_vec(persisted)?;
    if bytes.len().saturating_add(1) > BLOB_GC_PINS_MAX_BYTES {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field: "blob GC pin ledger",
            actual_bytes: bytes.len().saturating_add(1),
            max_bytes: BLOB_GC_PINS_MAX_BYTES,
        });
    }
    write_secret_file(path, &bytes)
}
