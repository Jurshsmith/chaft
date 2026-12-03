use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use chaft_core::DeviceKeyPackageView;
use chaft_mls::{MlsError, OPENMLS_KEY_PACKAGE_PROTOCOL};
use chaft_types::{DeviceId, DeviceKeyPackageId, WorkspaceId};

use crate::{LocalRuntime, RuntimeError};

const OPENMLS_GROUP_LOCK_FILE: &str = ".openmls-group.lock";

#[derive(Default)]
struct InProcessLockState {
    locked: bool,
    waiters: usize,
}

#[derive(Default)]
struct InProcessLockEntry {
    state: Mutex<InProcessLockState>,
    cvar: Condvar,
}

fn in_process_openmls_locks() -> &'static Mutex<HashMap<PathBuf, Arc<InProcessLockEntry>>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<InProcessLockEntry>>>> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct InProcessOpenMlsGuard {
    key: PathBuf,
    entry: Arc<InProcessLockEntry>,
}

impl InProcessOpenMlsGuard {
    fn acquire(data_dir: &Path) -> Self {
        let key = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        let entry = {
            let mut map = in_process_openmls_locks()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            Arc::clone(
                map.entry(key.clone())
                    .or_insert_with(|| Arc::new(InProcessLockEntry::default())),
            )
        };
        let mut state = entry
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.waiters += 1;
        while state.locked {
            state = entry
                .cvar
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        state.waiters -= 1;
        state.locked = true;
        drop(state);
        Self { key, entry }
    }
}

impl Drop for InProcessOpenMlsGuard {
    fn drop(&mut self) {
        let mut map = in_process_openmls_locks()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut state = self
            .entry
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.locked = false;
        if state.waiters > 0 {
            self.entry.cvar.notify_one();
        } else if map
            .get(&self.key)
            .is_some_and(|existing| Arc::ptr_eq(existing, &self.entry))
        {
            map.remove(&self.key);
        }
    }
}

pub(crate) struct OpenMlsGroupLockGuard {
    file: fs::File,
    _in_process: InProcessOpenMlsGuard,
}

impl OpenMlsGroupLockGuard {
    pub(crate) fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        fs::create_dir_all(data_dir)?;
        let in_process = InProcessOpenMlsGuard::acquire(data_dir);
        let lock_path = data_dir.join(OPENMLS_GROUP_LOCK_FILE);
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

impl Drop for OpenMlsGroupLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub(crate) fn verify_monotonic_epoch_write(
    runtime: &LocalRuntime,
    target_path: &Path,
    secret_kind: &str,
    new_bytes: &[u8],
    allow_same_epoch_fork_resolution: bool,
) -> Result<(), RuntimeError> {
    let Some(existing_bytes) =
        runtime.read_optional_openmls_secret_file(target_path, secret_kind)?
    else {
        return Ok(());
    };
    let disk_meta = chaft_mls::inspect_group_state_metadata(&existing_bytes)?;
    let new_meta = chaft_mls::inspect_group_state_metadata(new_bytes)?;
    if new_meta.group_id != disk_meta.group_id {
        return Err(MlsError::PersistedWorkspaceGroupMismatch.into());
    }
    let valid = if allow_same_epoch_fork_resolution {
        new_meta.epoch > disk_meta.epoch
            || (new_meta.epoch == disk_meta.epoch
                && new_meta.active_commit_event_id != disk_meta.active_commit_event_id)
    } else {
        new_meta.epoch > disk_meta.epoch
    };
    if !valid {
        return Err(MlsError::StaleEpoch {
            current_epoch: disk_meta.epoch,
            attempted_epoch: new_meta.epoch,
        }
        .into());
    }
    Ok(())
}

pub(crate) fn validate_openmls_key_package_for_publisher(
    publisher_device_id: &DeviceId,
    key_package: &[u8],
) -> Result<chaft_mls::ValidatedMlsKeyPackage, RuntimeError> {
    let validated = chaft_mls::validate_key_package(key_package)?;
    if validated.identity != publisher_device_id.0 {
        return Err(RuntimeError::OpenMlsKeyPackagePublisherMismatch {
            publisher_device_id: publisher_device_id.clone(),
            package_identity: validated.identity,
        });
    }
    Ok(validated)
}

pub(crate) fn validate_openmls_key_package_view(
    workspace_id: &WorkspaceId,
    key_package_id: &DeviceKeyPackageId,
    key_package: &DeviceKeyPackageView,
) -> Result<chaft_mls::ValidatedMlsKeyPackage, RuntimeError> {
    if key_package.protocol != OPENMLS_KEY_PACKAGE_PROTOCOL {
        return Err(RuntimeError::OpenMlsKeyPackageProtocolMismatch {
            workspace_id: workspace_id.clone(),
            key_package_id: key_package_id.clone(),
            actual_protocol: key_package.protocol.clone(),
        });
    }
    validate_openmls_key_package_for_publisher(&key_package.device_id, &key_package.key_package)
}

pub(crate) fn warn_if_mls_content_keys_pruned(group_id: &str, epoch: u64, pruned_count: usize) {
    if pruned_count > 0 {
        tracing::warn!(
            group_id = %group_id,
            epoch,
            pruned_count,
            max_retained = chaft_mls::MAX_RETAINED_MLS_CONTENT_KEYS,
            "pruned oldest retained OpenMLS content keys; historical messages from pruned epochs may require backup recovery"
        );
    }
}
