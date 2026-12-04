use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use chaft_types::WorkspaceId;

use crate::{
    COMPROMISE_ACTION_REVIEW_INVALID_SIGNATURES,
    COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE,
    COMPROMISE_RESPONSE_LEDGER_MAX_BYTES, COMPROMISE_RESPONSE_SKIPPED_LOCAL_SECRET_STATE_MISSING,
    COMPROMISE_RESPONSE_SKIPPED_LOCAL_SIGNALS_ALREADY_HANDLED,
    COMPROMISE_RESPONSE_SKIPPED_NO_SIGNALS,
    COMPROMISE_RESPONSE_SKIPPED_REMOTE_SIGNALS_REQUIRE_REVIEW,
    COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE, CompromiseResponseLedger, LocalRuntime,
    RotatedWorkspaceForSuspectedCompromise, RuntimeError, WorkspaceCompromiseReport,
    WorkspaceCompromiseResponse, now_unix_ms, read_local_metadata_file_with_limit,
    workspace_compromise_signal_from_event, write_secret_file,
};

#[derive(Default)]
struct InProcessCompromiseLockState {
    locked: bool,
    waiters: usize,
}

#[derive(Default)]
struct InProcessCompromiseLockEntry {
    state: Mutex<InProcessCompromiseLockState>,
    cvar: Condvar,
}

type CompromiseLockKey = (PathBuf, String);
type CompromiseLockMap = Mutex<HashMap<CompromiseLockKey, Arc<InProcessCompromiseLockEntry>>>;
type CompromiseSignalRowids = HashMap<String, i64>;

fn in_process_compromise_locks() -> &'static CompromiseLockMap {
    static LOCKS: OnceLock<CompromiseLockMap> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct InProcessCompromiseGuard {
    key: CompromiseLockKey,
    entry: Arc<InProcessCompromiseLockEntry>,
}

impl InProcessCompromiseGuard {
    fn acquire_key(key: CompromiseLockKey) -> Self {
        let mut map = in_process_compromise_locks()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = Arc::clone(
            map.entry(key.clone())
                .or_insert_with(|| Arc::new(InProcessCompromiseLockEntry::default())),
        );
        let mut state = entry
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.locked {
            state.locked = true;
            drop(state);
            drop(map);
            return Self { key, entry };
        }
        state.waiters += 1;
        drop(map);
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

    fn acquire(data_dir: &Path, workspace_id: &WorkspaceId) -> Self {
        let dir_key = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        Self::acquire_key((dir_key, workspace_id.0.clone()))
    }

    fn acquire_ledger(data_dir: &Path) -> Self {
        let dir_key = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        Self::acquire_key((dir_key, "__global_compromise_ledger__".to_owned()))
    }
}

impl Drop for InProcessCompromiseGuard {
    fn drop(&mut self) {
        let mut map = in_process_compromise_locks()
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

struct CompromiseFileLockGuard {
    file: fs::File,
    _in_process: InProcessCompromiseGuard,
}

impl CompromiseFileLockGuard {
    fn open_locked(
        data_dir: &Path,
        lock_name: &str,
        in_process: InProcessCompromiseGuard,
    ) -> Result<Self, RuntimeError> {
        fs::create_dir_all(data_dir)?;
        let lock_path = data_dir.join(lock_name);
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

impl Drop for CompromiseFileLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

struct CompromiseWorkspaceLockGuard {
    _guard: CompromiseFileLockGuard,
}

impl CompromiseWorkspaceLockGuard {
    fn acquire(data_dir: &Path, workspace_id: &WorkspaceId) -> Result<Self, RuntimeError> {
        let in_process = InProcessCompromiseGuard::acquire(data_dir, workspace_id);
        let lock_name = format!(
            ".compromise-{}.lock",
            blake3::hash(workspace_id.0.as_bytes()).to_hex()
        );
        Ok(Self {
            _guard: CompromiseFileLockGuard::open_locked(data_dir, &lock_name, in_process)?,
        })
    }
}

struct CompromiseLedgerLockGuard {
    _guard: CompromiseFileLockGuard,
}

impl CompromiseLedgerLockGuard {
    fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        let in_process = InProcessCompromiseGuard::acquire_ledger(data_dir);
        Ok(Self {
            _guard: CompromiseFileLockGuard::open_locked(
                data_dir,
                ".compromise-ledger.lock",
                in_process,
            )?,
        })
    }
}

impl LocalRuntime {
    pub fn rotate_workspace_for_suspected_compromise(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<RotatedWorkspaceForSuspectedCompromise, RuntimeError> {
        let _lock = CompromiseWorkspaceLockGuard::acquire(&self.paths.data_dir, &workspace_id)?;
        self.rotate_workspace_for_suspected_compromise_locked(workspace_id)
    }

    fn rotate_workspace_for_suspected_compromise_locked(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<RotatedWorkspaceForSuspectedCompromise, RuntimeError> {
        let openmls_updates = match self.update_workspace_openmls_groups(workspace_id.clone()) {
            Ok(updated) => Some(updated),
            Err(RuntimeError::OpenMlsLocalGroupMissing { .. }) => None,
            Err(error) => return Err(error),
        };
        let manual_key_rotation = if self.workspace_key_path(&workspace_id).exists() {
            Some(self.rotate_workspace_manual_keys(workspace_id.clone())?)
        } else {
            None
        };
        if openmls_updates.is_none() && manual_key_rotation.is_none() {
            return Err(RuntimeError::InvalidWorkspaceKey);
        }

        let mut rotated_event_ids = Vec::new();
        if let Some(openmls_updates) = &openmls_updates {
            rotated_event_ids.extend(openmls_updates.updated_event_ids.iter().cloned());
        }
        if let Some(manual_key_rotation) = &manual_key_rotation {
            rotated_event_ids.extend(manual_key_rotation.rotated_event_ids.iter().cloned());
        }

        Ok(RotatedWorkspaceForSuspectedCompromise {
            workspace_id: workspace_id.0,
            openmls_updates,
            manual_key_rotation,
            rotated_event_count: rotated_event_ids.len(),
            rotated_event_ids,
        })
    }

    pub fn detect_workspace_compromise_signals(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<WorkspaceCompromiseReport, RuntimeError> {
        Ok(self
            .detect_workspace_compromise_signals_with_rowids(workspace_id)?
            .0)
    }

    fn detect_workspace_compromise_signals_with_rowids(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<(WorkspaceCompromiseReport, CompromiseSignalRowids), RuntimeError> {
        let events = self
            .store
            .list_parseable_events_with_rowids_for_workspace(&workspace_id.0)?;
        let mut signals = Vec::new();
        let mut rowids_by_event_id = HashMap::new();
        for (rowid, event) in &events {
            if let Some(signal) =
                workspace_compromise_signal_from_event(event, self.identity.device_id())
            {
                rowids_by_event_id.insert(signal.event_id.clone(), *rowid);
                signals.push(signal);
            }
        }
        let local_device_signal_count = signals.iter().filter(|signal| signal.local_device).count();
        let invalid_signature_count = signals
            .iter()
            .filter(|signal| signal.kind == COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE)
            .count();
        let should_rotate_local_secret_state = local_device_signal_count > 0;
        let recommended_action = if should_rotate_local_secret_state {
            Some(COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE.to_owned())
        } else if !signals.is_empty() {
            Some(COMPROMISE_ACTION_REVIEW_INVALID_SIGNATURES.to_owned())
        } else {
            None
        };

        let report = WorkspaceCompromiseReport {
            workspace_id: workspace_id.0,
            has_signals: !signals.is_empty(),
            signal_count: signals.len(),
            invalid_signature_count,
            local_device_signal_count,
            should_rotate_local_secret_state,
            recommended_action,
            signals,
        };
        Ok((report, rowids_by_event_id))
    }

    pub fn respond_to_workspace_compromise_signals(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<WorkspaceCompromiseResponse, RuntimeError> {
        let _lock = CompromiseWorkspaceLockGuard::acquire(&self.paths.data_dir, &workspace_id)?;
        let (report, rowids_by_event_id) =
            self.detect_workspace_compromise_signals_with_rowids(workspace_id.clone())?;
        self.respond_to_workspace_compromise_report_locked(
            workspace_id,
            report,
            &rowids_by_event_id,
        )
    }

    pub(crate) fn automatic_compromise_response_if_needed(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<WorkspaceCompromiseResponse>, RuntimeError> {
        let _lock = CompromiseWorkspaceLockGuard::acquire(&self.paths.data_dir, workspace_id)?;
        let (report, rowids_by_event_id) =
            self.detect_workspace_compromise_signals_with_rowids(workspace_id.clone())?;
        if !report.has_signals {
            return Ok(None);
        }

        self.respond_to_workspace_compromise_report_locked(
            workspace_id.clone(),
            report,
            &rowids_by_event_id,
        )
        .map(Some)
    }

    fn respond_to_workspace_compromise_report_locked(
        &self,
        workspace_id: WorkspaceId,
        report: WorkspaceCompromiseReport,
        rowids_by_event_id: &CompromiseSignalRowids,
    ) -> Result<WorkspaceCompromiseResponse, RuntimeError> {
        let (
            already_handled_signal_event_ids,
            responded_signal_keys,
            mut responded_signal_event_ids,
        ) = {
            let _ledger_lock = CompromiseLedgerLockGuard::acquire(&self.paths.data_dir)?;
            let ledger = self.read_compromise_response_ledger()?;
            let mut already_handled = Vec::new();
            let mut keys = Vec::new();
            let mut ids = Vec::new();
            for signal in report.signals.iter().filter(|signal| signal.local_device) {
                let rowid = rowids_by_event_id.get(&signal.event_id).copied();
                if ledger.is_signal_handled(&workspace_id.0, rowid, &signal.event_id) {
                    already_handled.push(signal.event_id.clone());
                } else {
                    keys.push((rowid, signal.event_id.clone()));
                    ids.push(signal.event_id.clone());
                }
            }
            (already_handled, keys, ids)
        };

        let mut action_taken = None;
        let mut rotated_local_secret_state = false;
        let mut skipped_reason = None;
        let mut rotation = None;

        if responded_signal_event_ids.is_empty() {
            skipped_reason = if !report.has_signals {
                Some(COMPROMISE_RESPONSE_SKIPPED_NO_SIGNALS.to_owned())
            } else if report.local_device_signal_count == 0 {
                Some(COMPROMISE_RESPONSE_SKIPPED_REMOTE_SIGNALS_REQUIRE_REVIEW.to_owned())
            } else {
                Some(COMPROMISE_RESPONSE_SKIPPED_LOCAL_SIGNALS_ALREADY_HANDLED.to_owned())
            };
        } else {
            match self.rotate_workspace_for_suspected_compromise_locked(workspace_id.clone()) {
                Ok(rotated) => {
                    let _ledger_lock = CompromiseLedgerLockGuard::acquire(&self.paths.data_dir)?;
                    let mut ledger = self.read_compromise_response_ledger()?;
                    ledger.record_response_with_watermark(
                        workspace_id.0.clone(),
                        &responded_signal_keys,
                        rotated.rotated_event_ids.clone(),
                        now_unix_ms(),
                    );
                    self.write_compromise_response_ledger(&ledger)?;
                    action_taken = Some(
                        COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE.to_owned(),
                    );
                    rotated_local_secret_state = true;
                    rotation = Some(rotated);
                }
                Err(RuntimeError::InvalidWorkspaceKey) => {
                    responded_signal_event_ids.clear();
                    skipped_reason =
                        Some(COMPROMISE_RESPONSE_SKIPPED_LOCAL_SECRET_STATE_MISSING.to_owned());
                }
                Err(error) => return Err(error),
            }
        }

        Ok(WorkspaceCompromiseResponse {
            workspace_id: workspace_id.0,
            report,
            action_taken,
            rotated_local_secret_state,
            skipped_reason,
            responded_signal_count: responded_signal_event_ids.len(),
            responded_signal_event_ids,
            already_handled_signal_count: already_handled_signal_event_ids.len(),
            already_handled_signal_event_ids,
            rotation,
        })
    }

    pub(crate) fn read_compromise_response_ledger(
        &self,
    ) -> Result<CompromiseResponseLedger, RuntimeError> {
        let Some(bytes) = read_local_metadata_file_with_limit(
            &self.paths.compromise_response_ledger,
            COMPROMISE_RESPONSE_LEDGER_MAX_BYTES,
            "compromise response ledger",
        )?
        else {
            return Ok(CompromiseResponseLedger::default());
        };
        Ok(serde_json::from_slice::<CompromiseResponseLedger>(&bytes)?.into_current_schema())
    }

    pub(crate) fn write_compromise_response_ledger(
        &self,
        ledger: &CompromiseResponseLedger,
    ) -> Result<(), RuntimeError> {
        let bytes = serde_json::to_vec_pretty(ledger)?;
        write_secret_file(&self.paths.compromise_response_ledger, &bytes)
    }

    #[allow(dead_code)]
    pub(crate) fn handled_compromise_signal_event_ids_for_workspace(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<BTreeSet<String>, RuntimeError> {
        Ok(self
            .read_compromise_response_ledger()?
            .handled_signal_event_ids_for_workspace(&workspace_id.0))
    }

    #[allow(dead_code)]
    pub(crate) fn record_compromise_response(
        &self,
        workspace_id: &WorkspaceId,
        signal_event_ids: Vec<String>,
        rotated_event_ids: Vec<String>,
    ) -> Result<(), RuntimeError> {
        let _ledger_lock = CompromiseLedgerLockGuard::acquire(&self.paths.data_dir)?;
        let mut ledger = self.read_compromise_response_ledger()?;
        ledger.record_response(
            workspace_id.0.clone(),
            signal_event_ids,
            rotated_event_ids,
            now_unix_ms(),
        );
        self.write_compromise_response_ledger(&ledger)
    }
}
