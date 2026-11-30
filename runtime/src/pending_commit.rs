use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use chaft_store::EventStore;
use chaft_types::EventId;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{
    RuntimeError, RuntimePaths,
    local_file_io::{
        read_local_metadata_file_with_limit, write_secret_bytes_exact, write_secret_file,
    },
};

const PENDING_COMMIT_SCHEMA_VERSION: u32 = 1;
const PENDING_COMMIT_MAX_BYTES: usize = 8 * 1024 * 1024;
const PENDING_COMMIT_LOCK_FILE: &str = ".pending-commits.lock";

type InProcessLockTable = Mutex<HashMap<PathBuf, Arc<(Mutex<bool>, Condvar)>>>;
static PENDING_COMMIT_IN_PROCESS_LOCKS: OnceLock<InProcessLockTable> = OnceLock::new();

struct InProcessDataDirGuard {
    state: Arc<(Mutex<bool>, Condvar)>,
}

impl InProcessDataDirGuard {
    fn acquire(data_dir: &Path) -> Self {
        let key = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        let table = PENDING_COMMIT_IN_PROCESS_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
        let state = {
            let mut guard = table
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            Arc::clone(
                guard
                    .entry(key)
                    .or_insert_with(|| Arc::new((Mutex::new(false), Condvar::new()))),
            )
        };
        let (lock, cvar) = &*state;
        let mut held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        while *held {
            held = cvar
                .wait(held)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *held = true;
        drop(held);
        Self { state }
    }
}

impl Drop for InProcessDataDirGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        let mut held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *held = false;
        cvar.notify_one();
    }
}

struct PendingCommitLockGuard {
    file: fs::File,
    _in_process: InProcessDataDirGuard,
}

impl PendingCommitLockGuard {
    fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        fs::create_dir_all(data_dir)?;
        let in_process = InProcessDataDirGuard::acquire(data_dir);
        let lock_path = data_dir.join(PENDING_COMMIT_LOCK_FILE);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let file = options.open(&lock_path)?;
        #[cfg(unix)]
        fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o600))?;
        file.lock()?;
        Ok(Self {
            file,
            _in_process: in_process,
        })
    }
}

impl Drop for PendingCommitLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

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
/// - Holds both an in-process per-`data_dir` lock and a cross-process exclusive lock on
///   `data_dir/.pending-commits.lock` for the full duration of the key+event mutation so a
///   concurrent `LocalRuntime::open` never rolls back an in-flight write.
/// - If `store.append_event(&signed)` fails, `rollback()` immediately restores the target file
///   to its exact previous bytes (or removes it if newly created) and deletes the intent record
///   only if restoration succeeds.
/// - If the process crashes between mutating the key file and committing `events.db`,
///   `reconcile_pending_key_commits()` runs on the next `LocalRuntime::open`:
///   - If `event_id` is present in `events.db`, the mutated key file is kept and the record removed.
///   - If `event_id` is absent from `events.db`, the target file is rolled back to `previous_bytes`.
pub(crate) struct PendingKeyCommitGuard {
    record_path: PathBuf,
    target_path: PathBuf,
    previous_bytes: Option<Zeroizing<Vec<u8>>>,
    committed: bool,
    _lock: PendingCommitLockGuard,
}

impl PendingKeyCommitGuard {
    pub(crate) fn begin(
        paths: &RuntimePaths,
        event_id: &EventId,
        target_path: &Path,
    ) -> Result<Self, RuntimeError> {
        let relative = target_path
            .strip_prefix(&paths.data_dir)
            .map_err(|_| {
                RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "pending key commit target path must be inside data directory",
                ))
            })?
            .to_string_lossy()
            .replace('\\', "/");
        if resolve_safe_relative_path(&paths.data_dir, &relative).is_none() {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "pending key commit target path is not a safe relative path",
            )));
        }

        let lock = PendingCommitLockGuard::acquire(&paths.data_dir)?;
        let previous_bytes = match fs::read(target_path) {
            Ok(bytes) => Some(Zeroizing::new(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let record_name = format!("{}.json", blake3::hash(event_id.0.as_bytes()).to_hex());
        let record_path = paths.pending_commits_dir().join(record_name);
        let record = PendingKeyCommitRecord {
            schema_version: PENDING_COMMIT_SCHEMA_VERSION,
            event_id: event_id.0.clone(),
            target_relative_path: relative,
            previous_bytes: previous_bytes
                .as_ref()
                .map(|bytes| bytes.as_slice().to_vec()),
        };
        let encoded = Zeroizing::new(serde_json::to_vec(&record)?);
        write_secret_file(&record_path, &encoded)?;
        Ok(Self {
            record_path,
            target_path: target_path.to_path_buf(),
            previous_bytes,
            committed: false,
            _lock: lock,
        })
    }

    pub(crate) fn commit(mut self) {
        self.committed = true;
        let _ = fs::remove_file(&self.record_path);
    }

    pub(crate) fn rollback(mut self) {
        self.committed = true;
        if restore_target_bytes(
            &self.target_path,
            self.previous_bytes.as_deref().map(Vec::as_slice),
        )
        .is_ok()
        {
            let _ = fs::remove_file(&self.record_path);
        }
    }
}

impl Drop for PendingKeyCommitGuard {
    fn drop(&mut self) {
        if !self.committed
            && restore_target_bytes(
                &self.target_path,
                self.previous_bytes.as_deref().map(Vec::as_slice),
            )
            .is_ok()
        {
            let _ = fs::remove_file(&self.record_path);
        }
    }
}

pub(crate) fn reconcile_pending_key_commits(
    paths: &RuntimePaths,
    store: &EventStore,
) -> Result<usize, RuntimeError> {
    let _lock = PendingCommitLockGuard::acquire(&paths.data_dir)?;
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
        let bytes = Zeroizing::new(bytes);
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
    if relative.is_empty() || relative.contains('\\') || relative.contains('\0') {
        return None;
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return None;
    }
    let mut out = base.to_path_buf();
    let mut component_count = 0usize;
    for component in candidate.components() {
        match component {
            std::path::Component::Normal(part) => {
                out.push(part);
                component_count += 1;
            }
            _ => return None,
        }
    }
    (component_count > 0).then_some(out)
}

fn restore_target_bytes(target_path: &Path, previous: Option<&[u8]>) -> Result<(), RuntimeError> {
    match previous {
        Some(bytes) => {
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent)?;
            }
            write_secret_bytes_exact(target_path, bytes)
        }
        None => match fs::remove_file(target_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use chaft_types::{DeviceId, EventBody, SignableEvent, WorkspaceId};

    use super::*;
    use crate::LocalRuntime;

    #[test]
    fn resolve_safe_relative_path_rejects_empty_and_traversal() {
        let base = Path::new("/tmp/chaft-base");
        assert_eq!(resolve_safe_relative_path(base, ""), None);
        assert_eq!(resolve_safe_relative_path(base, "."), None);
        assert_eq!(resolve_safe_relative_path(base, "../outside"), None);
        assert_eq!(resolve_safe_relative_path(base, "/abs/path"), None);
        assert_eq!(resolve_safe_relative_path(base, "keys\\foo"), None);
        assert_eq!(
            resolve_safe_relative_path(base, "keys/workspace.json"),
            Some(base.join("keys").join("workspace.json"))
        );
    }

    #[test]
    fn begin_rejects_target_outside_data_dir() {
        let tempdir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::new(tempdir.path(), None);
        let outside_target = outside.path().join("outside-key.json");
        let err = PendingKeyCommitGuard::begin(
            &paths,
            &EventId("evt_outside".to_owned()),
            &outside_target,
        );
        assert!(err.is_err());
    }

    #[test]
    fn rollback_restores_exact_bytes_without_trailing_newline() {
        let tempdir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::new(tempdir.path(), None);
        let key_path = paths.workspace_keys_dir.join("exact.bin");
        fs::create_dir_all(&paths.workspace_keys_dir).unwrap();
        let original = b"exact-binary-bytes-no-newline".to_vec();
        fs::write(&key_path, &original).unwrap();

        let guard =
            PendingKeyCommitGuard::begin(&paths, &EventId("evt_exact".to_owned()), &key_path)
                .unwrap();
        fs::write(&key_path, b"mutated-bytes").unwrap();
        guard.rollback();

        assert_eq!(fs::read(&key_path).unwrap(), original);
    }

    #[test]
    fn concurrent_local_runtime_open_waits_for_active_pending_commit_guard() {
        let tempdir = tempfile::tempdir().unwrap();
        let data_dir = tempdir.path().to_path_buf();
        let runtime = LocalRuntime::open(&data_dir, None).unwrap();
        let key_path = runtime.paths().workspace_keys_dir.join("active-key.json");
        let old_bytes = b"{\"epoch\":1}";
        let new_bytes = b"{\"epoch\":2}";
        fs::write(&key_path, old_bytes).unwrap();

        let signed = runtime.identity.sign_event(SignableEvent::new(
            WorkspaceId::new(),
            None,
            DeviceId(runtime.device_id().0.clone()),
            EventBody::WorkspaceCreated {
                name: "Concurrent Guard".to_owned(),
            },
        ));
        let guard =
            PendingKeyCommitGuard::begin(runtime.paths(), &signed.event_id, &key_path).unwrap();
        fs::write(&key_path, new_bytes).unwrap();

        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let open_dir = data_dir.clone();
        let opener = thread::spawn(move || {
            started_tx.send(()).unwrap();
            let opened = LocalRuntime::open(&open_dir, None).unwrap();
            done_tx.send(opened.device_id().0.clone()).unwrap();
        });

        started_rx.recv().unwrap();
        // Give the concurrent LocalRuntime::open thread time to reach reconcile_pending_key_commits.
        thread::sleep(Duration::from_millis(80));
        // It must still be blocked on the pending-commit lock and must NOT have rolled back key_path.
        assert!(done_rx.try_recv().is_err());
        assert_eq!(fs::read(&key_path).unwrap(), new_bytes);

        runtime.store.append_event(&signed).unwrap();
        guard.commit();

        let opened_device_id = done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        opener.join().unwrap();
        assert_eq!(opened_device_id, runtime.device_id().0);
        // The committed key mutation must still be intact.
        assert_eq!(fs::read(&key_path).unwrap(), new_bytes);
    }
}
