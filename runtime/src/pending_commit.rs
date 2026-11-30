use std::{
    fs,
    path::{Path, PathBuf},
};

use chaft_store::EventStore;
use chaft_types::EventId;
use serde::{Deserialize, Serialize};

use crate::{
    RuntimeError, RuntimePaths,
    local_file_io::{read_local_metadata_file_with_limit, write_secret_file},
};

const PENDING_COMMIT_SCHEMA_VERSION: u32 = 1;
const PENDING_COMMIT_MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingKeyCommitRecord {
    schema_version: u32,
    event_id: String,
    target_relative_path: String,
    previous_bytes: Option<Vec<u8>>,
}

/// Captures a crash-recovery intent record before mutating a key/MLS file and appending its
/// corresponding signed event to `events.db`.
///
/// - If `store.append_event(&signed)` fails, `rollback()` immediately restores the target file
///   to its exact previous bytes (or removes it if newly created) and deletes the intent record.
/// - If the process crashes between mutating the key file and committing `events.db`,
///   `reconcile_pending_key_commits()` runs on the next `LocalRuntime::open`:
///   - If `event_id` is present in `events.db`, the mutated key file is kept and the record removed.
///   - If `event_id` is absent from `events.db`, the target file is rolled back to `previous_bytes`.
pub(crate) struct PendingKeyCommitGuard {
    record_path: PathBuf,
    target_path: PathBuf,
    previous_bytes: Option<Vec<u8>>,
    committed: bool,
}

impl PendingKeyCommitGuard {
    pub(crate) fn begin(
        paths: &RuntimePaths,
        event_id: &EventId,
        target_path: &Path,
    ) -> Result<Self, RuntimeError> {
        let relative = target_path
            .strip_prefix(&paths.data_dir)
            .unwrap_or(target_path)
            .to_string_lossy()
            .replace('\\', "/");
        let previous_bytes = match fs::read(target_path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let record_name = format!("{}.json", blake3::hash(event_id.0.as_bytes()).to_hex());
        let record_path = paths.pending_commits_dir().join(record_name);
        let record = PendingKeyCommitRecord {
            schema_version: PENDING_COMMIT_SCHEMA_VERSION,
            event_id: event_id.0.clone(),
            target_relative_path: relative,
            previous_bytes: previous_bytes.clone(),
        };
        let encoded = serde_json::to_vec(&record)?;
        write_secret_file(&record_path, &encoded)?;
        Ok(Self {
            record_path,
            target_path: target_path.to_path_buf(),
            previous_bytes,
            committed: false,
        })
    }

    pub(crate) fn commit(mut self) {
        self.committed = true;
        let _ = fs::remove_file(&self.record_path);
    }

    pub(crate) fn rollback(mut self) {
        self.committed = true;
        let _ = restore_target_bytes(&self.target_path, self.previous_bytes.as_deref());
        let _ = fs::remove_file(&self.record_path);
    }
}

impl Drop for PendingKeyCommitGuard {
    fn drop(&mut self) {
        if !self.committed {
            let _ = restore_target_bytes(&self.target_path, self.previous_bytes.as_deref());
            let _ = fs::remove_file(&self.record_path);
        }
    }
}

pub(crate) fn reconcile_pending_key_commits(
    paths: &RuntimePaths,
    store: &EventStore,
) -> Result<usize, RuntimeError> {
    let dir = paths.pending_commits_dir();
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut reconciled = 0;
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(bytes) =
            read_local_metadata_file_with_limit(&path, PENDING_COMMIT_MAX_BYTES, "pending commit")?
        else {
            continue;
        };
        let Ok(record) = serde_json::from_slice::<PendingKeyCommitRecord>(&bytes) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if record.schema_version != PENDING_COMMIT_SCHEMA_VERSION {
            let _ = fs::remove_file(&path);
            continue;
        }
        let event_present = store.get_event(&EventId(record.event_id))?.is_some();
        if !event_present {
            tracing::warn!(
                target_path = %record.target_relative_path,
                "rolling back uncommitted key mutation after crash before event append"
            );
            let target = resolve_safe_relative_path(&paths.data_dir, &record.target_relative_path);
            if let Some(target) = target {
                restore_target_bytes(&target, record.previous_bytes.as_deref())?;
            }
        } else {
            tracing::debug!(
                target_path = %record.target_relative_path,
                "cleaned up committed pending key commit marker on startup"
            );
        }
        let _ = fs::remove_file(&path);
        reconciled += 1;
    }
    Ok(reconciled)
}

fn resolve_safe_relative_path(base: &Path, relative: &str) -> Option<PathBuf> {
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return None;
    }
    let mut out = base.to_path_buf();
    for component in candidate.components() {
        match component {
            std::path::Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    Some(out)
}

fn restore_target_bytes(target_path: &Path, previous: Option<&[u8]>) -> Result<(), RuntimeError> {
    match previous {
        Some(bytes) => {
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent)?;
            }
            write_secret_file(target_path, bytes)
        }
        None => match fs::remove_file(target_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        },
    }
}
