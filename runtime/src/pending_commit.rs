use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use chaft_store::EventStore;
use chaft_types::{EventId, SignedEvent};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    RuntimeError, RuntimePaths,
    local_file_io::{
        read_local_metadata_file_with_limit, remove_secret_file, write_secret_bytes_exact,
        write_secret_file,
    },
};

const PENDING_COMMIT_SCHEMA_VERSION: u32 = 1;
const PENDING_COMMIT_MAX_BYTES: usize = 8 * 1024 * 1024;
const PENDING_COMMIT_LOCK_FILE: &str = ".pending-commits.lock";

struct InProcessLockState {
    locked: bool,
    waiters: usize,
}

struct InProcessLockEntry {
    state: Mutex<InProcessLockState>,
    cvar: Condvar,
}

type InProcessLockTable = Mutex<HashMap<PathBuf, Arc<InProcessLockEntry>>>;
static PENDING_COMMIT_IN_PROCESS_LOCKS: OnceLock<InProcessLockTable> = OnceLock::new();

fn in_process_lock_table() -> &'static InProcessLockTable {
    PENDING_COMMIT_IN_PROCESS_LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct InProcessDataDirGuard {
    key: PathBuf,
    entry: Arc<InProcessLockEntry>,
}

impl InProcessDataDirGuard {
    fn acquire(data_dir: &Path) -> Self {
        let key = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        let table = in_process_lock_table();
        let mut map = table
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = Arc::clone(map.entry(key.clone()).or_insert_with(|| {
            Arc::new(InProcessLockEntry {
                state: Mutex::new(InProcessLockState {
                    locked: false,
                    waiters: 0,
                }),
                cvar: Condvar::new(),
            })
        }));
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
}

impl Drop for InProcessDataDirGuard {
    fn drop(&mut self) {
        let table = in_process_lock_table();
        let mut map = table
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

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingKeyCommitRecord {
    schema_version: u32,
    event_id: String,
    target_relative_path: String,
    #[serde(default, with = "previous_bytes_codec")]
    previous_bytes: Option<Vec<u8>>,
}

mod previous_bytes_codec {
    use serde::{Deserializer, Serializer, de};

    const BASE64_TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub(super) fn serialize<S>(value: &Option<Vec<u8>>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(bytes) => serializer.serialize_some(&encode_base64(bytes)),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptVisitor;
        impl<'de> de::Visitor<'de> for OptVisitor {
            type Value = Option<Vec<u8>>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("null, base64 string, or legacy byte array")
            }

            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_some<D2: Deserializer<'de>>(
                self,
                deserializer: D2,
            ) -> Result<Self::Value, D2::Error> {
                deserializer.deserialize_any(BytesVisitor).map(Some)
            }
        }

        struct BytesVisitor;
        impl<'de> de::Visitor<'de> for BytesVisitor {
            type Value = Vec<u8>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("base64 string or byte sequence")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                decode_base64(value).map_err(E::custom)
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(byte) = seq.next_element::<u8>()? {
                    out.push(byte);
                }
                Ok(out)
            }
        }

        deserializer.deserialize_option(OptVisitor)
    }

    fn encode_base64(input: &[u8]) -> String {
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
            let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(BASE64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
            out.push(BASE64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
            if chunk.len() > 1 {
                out.push(BASE64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(BASE64_TABLE[(triple & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
        let bytes = input.as_bytes();
        if !bytes.len().is_multiple_of(4) {
            return Err("invalid base64 length in pending commit record");
        }
        let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
        for chunk in bytes.chunks_exact(4) {
            let a = decode_sextet(chunk[0]).ok_or("invalid base64 byte")?;
            let b = decode_sextet(chunk[1]).ok_or("invalid base64 byte")?;
            let c_pad = chunk[2] == b'=';
            let d_pad = chunk[3] == b'=';
            if c_pad && !d_pad {
                return Err("invalid base64 padding in pending commit record");
            }
            let c = if c_pad {
                0
            } else {
                decode_sextet(chunk[2]).ok_or("invalid base64 byte")?
            };
            let d = if d_pad {
                0
            } else {
                decode_sextet(chunk[3]).ok_or("invalid base64 byte")?
            };
            let triple = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
            out.push(((triple >> 16) & 0xFF) as u8);
            if !c_pad {
                out.push(((triple >> 8) & 0xFF) as u8);
            }
            if !d_pad {
                out.push((triple & 0xFF) as u8);
            }
        }
        Ok(out)
    }

    fn decode_sextet(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
}

impl std::fmt::Debug for PendingKeyCommitRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingKeyCommitRecord")
            .field("schema_version", &self.schema_version)
            .field("event_id", &self.event_id)
            .field("target_relative_path", &self.target_relative_path)
            .field(
                "previous_bytes_len",
                &self.previous_bytes.as_ref().map(Vec::len),
            )
            .finish()
    }
}

impl Zeroize for PendingKeyCommitRecord {
    fn zeroize(&mut self) {
        self.event_id.zeroize();
        self.target_relative_path.zeroize();
        if let Some(bytes) = self.previous_bytes.as_mut() {
            bytes.zeroize();
        }
    }
}

impl Drop for PendingKeyCommitRecord {
    fn drop(&mut self) {
        self.zeroize();
    }
}

/// Exclusive workspace/data-dir commit lock (in-process Condvar + cross-process advisory file
/// lock on `.pending-commits.lock`). Callers MUST acquire this lock BEFORE reading workspace heads,
/// key state, or event history when performing a dual-store (key/MLS + SQLite) mutation.
pub(crate) struct WorkspaceCommitLock {
    _lock: PendingCommitLockGuard,
}

impl WorkspaceCommitLock {
    pub(crate) fn acquire(data_dir: &Path) -> Result<Self, RuntimeError> {
        Ok(Self {
            _lock: PendingCommitLockGuard::acquire(data_dir)?,
        })
    }

    pub(crate) fn begin_key_commit(
        &self,
        paths: &RuntimePaths,
        event_id: &EventId,
        target_path: &Path,
    ) -> Result<LockedPendingKeyCommitGuard<'_>, RuntimeError> {
        let state = PendingKeyCommitState::create(paths, event_id, target_path)?;
        Ok(LockedPendingKeyCommitGuard {
            state,
            committed: false,
            _lock: self,
        })
    }
}

struct PendingKeyCommitState {
    event_id: EventId,
    record_path: PathBuf,
    target_path: PathBuf,
    previous_bytes: Option<Zeroizing<Vec<u8>>>,
    #[cfg(feature = "formal-trace")]
    trace_writer: String,
    #[cfg(feature = "formal-trace")]
    trace_op_id: u64,
}

impl PendingKeyCommitState {
    fn create(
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
        #[cfg(feature = "formal-trace")]
        let (trace_writer, trace_op_id) = {
            let writer = crate::formal_trace::current_writer_id();
            let op_id = crate::formal_trace::next_op_id();
            crate::formal_trace::record_event_op(&event_id.0, op_id);
            crate::formal_trace::emit(&serde_json::json!({
                "action": "AcquireLockReadAndBegin",
                "writer": writer,
                "op": op_id,
                "hasPrevious": previous_bytes.is_some(),
            }));
            (writer, op_id)
        };
        Ok(Self {
            event_id: event_id.clone(),
            record_path,
            target_path: target_path.to_path_buf(),
            previous_bytes,
            #[cfg(feature = "formal-trace")]
            trace_writer,
            #[cfg(feature = "formal-trace")]
            trace_op_id,
        })
    }

    fn commit(&self) {
        let _ = remove_secret_file(&self.record_path);
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::emit(&serde_json::json!({
            "action": "CommitGuard",
            "writer": self.trace_writer,
            "op": self.trace_op_id,
        }));
    }

    fn rollback(&self) {
        if restore_target_bytes(
            &self.target_path,
            self.previous_bytes.as_deref().map(Vec::as_slice),
        )
        .is_ok()
        {
            let _ = remove_secret_file(&self.record_path);
            #[cfg(feature = "formal-trace")]
            crate::formal_trace::emit(&serde_json::json!({
                "action": "RollbackGuard",
                "writer": self.trace_writer,
                "op": self.trace_op_id,
            }));
        }
    }

    fn rollback_if_uncommitted(&self, store: &EventStore) {
        match store.get_event(&self.event_id) {
            Ok(Some(_)) => {
                // SQLite already contains the committed event: disarm instead of rolling back!
                let _ = remove_secret_file(&self.record_path);
                #[cfg(feature = "formal-trace")]
                crate::formal_trace::emit(&serde_json::json!({
                    "action": "CommitGuard",
                    "writer": self.trace_writer,
                    "op": self.trace_op_id,
                }));
            }
            Ok(None) => {
                self.rollback();
            }
            Err(_) => {
                // Leave the journal marker intact for startup reconciliation when store status is
                // ambiguous so neither committed keys nor rollback safety is clobbered.
            }
        }
    }
}

/// Pending key commit guard tied to an already-acquired [`WorkspaceCommitLock`].
pub(crate) struct LockedPendingKeyCommitGuard<'a> {
    state: PendingKeyCommitState,
    committed: bool,
    _lock: &'a WorkspaceCommitLock,
}

impl LockedPendingKeyCommitGuard<'_> {
    pub(crate) fn commit(mut self) {
        self.committed = true;
        self.state.commit();
    }

    pub(crate) fn rollback(mut self) {
        self.committed = true;
        self.state.rollback();
    }

    pub(crate) fn rollback_if_uncommitted(mut self, store: &EventStore) {
        self.committed = true;
        self.state.rollback_if_uncommitted(store);
    }

    #[cfg(feature = "formal-trace")]
    pub(crate) fn trace_context(&self) -> (&str, u64) {
        (&self.state.trace_writer, self.state.trace_op_id)
    }

    #[cfg(feature = "formal-trace")]
    pub(crate) fn disarm_for_crash_trace(mut self) {
        self.committed = true;
    }

    #[allow(dead_code)]
    pub(crate) fn append_events_cas_and_finalize(
        mut self,
        store: &EventStore,
        workspace_id: &str,
        expected_event_ids: &[EventId],
        events: &[SignedEvent],
    ) -> Result<(), RuntimeError> {
        match store.append_events_atomically_if_workspace_history_matches(
            workspace_id,
            expected_event_ids,
            events,
        ) {
            Ok(()) => {
                self.committed = true;
                self.state.commit();
                Ok(())
            }
            Err(error) => {
                let all_committed = !events.is_empty()
                    && events
                        .iter()
                        .all(|event| store.get_event(&event.event_id).ok().flatten().is_some());
                self.committed = true;
                if all_committed {
                    self.state.commit();
                    Ok(())
                } else {
                    self.state.rollback_if_uncommitted(store);
                    Err(error.into())
                }
            }
        }
    }
}

impl Drop for LockedPendingKeyCommitGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.state.rollback();
        }
    }
}

/// Captures a crash-recovery intent record before mutating a key/MLS file and appending its
/// corresponding signed event to `events.db`.
///
/// - Holds both an in-process per-`data_dir` lock and a cross-process exclusive lock on
///   `data_dir/.pending-commits.lock` for the full duration of the key+event mutation so a
///   concurrent `LocalRuntime::open` never rolls back an in-flight write.
/// - If `store.append_event(&signed)` fails, `rollback()` immediately restores the target file
///   to its exact previous bytes (or removes it if newly created) and durably deletes the intent
///   record (with parent-directory `fsync`) only if restoration succeeds.
/// - If the process crashes between mutating the key file and committing `events.db`,
///   `reconcile_pending_key_commits()` runs on the next `LocalRuntime::open`:
///   - If `event_id` is present in `events.db`, the mutated key file is kept and the record removed.
///   - If `event_id` is absent from `events.db`, the target file is rolled back to `previous_bytes`.
pub(crate) struct PendingKeyCommitGuard {
    state: PendingKeyCommitState,
    committed: bool,
    _lock: PendingCommitLockGuard,
}

impl PendingKeyCommitGuard {
    pub(crate) fn begin(
        paths: &RuntimePaths,
        event_id: &EventId,
        target_path: &Path,
    ) -> Result<Self, RuntimeError> {
        let lock = PendingCommitLockGuard::acquire(&paths.data_dir)?;
        let state = PendingKeyCommitState::create(paths, event_id, target_path)?;
        Ok(Self {
            state,
            committed: false,
            _lock: lock,
        })
    }

    pub(crate) fn commit(mut self) {
        self.committed = true;
        self.state.commit();
    }

    pub(crate) fn rollback(mut self) {
        self.committed = true;
        self.state.rollback();
    }

    #[allow(dead_code)]
    pub(crate) fn rollback_if_uncommitted(mut self, store: &EventStore) {
        self.committed = true;
        self.state.rollback_if_uncommitted(store);
    }

    #[cfg(feature = "formal-trace")]
    pub(crate) fn trace_context(&self) -> (&str, u64) {
        (&self.state.trace_writer, self.state.trace_op_id)
    }
}

impl Drop for PendingKeyCommitGuard {
    fn drop(&mut self) {
        if !self.committed {
            self.state.rollback();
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
    #[cfg(feature = "formal-trace")]
    let mut trace_reconciled = false;
    for entry in fs::read_dir(&dir)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let is_file = match entry.file_type() {
            Ok(ft) => ft.is_file(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if !is_file {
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
            let _ = remove_secret_file(&path);
            continue;
        };
        if record.schema_version != PENDING_COMMIT_SCHEMA_VERSION {
            let _ = remove_secret_file(&path);
            continue;
        }
        let event_present = store
            .get_event(&EventId(record.event_id.clone()))?
            .is_some();
        #[cfg(feature = "formal-trace")]
        if let Some(op_id) = crate::formal_trace::lookup_event_op(&record.event_id) {
            trace_reconciled = true;
            crate::formal_trace::emit(&serde_json::json!({
                "action": "ReconcileMarker",
                "op": op_id,
                "eventInWal": event_present,
            }));
        }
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
        remove_secret_file(&path)?;
        reconciled += 1;
    }
    #[cfg(feature = "formal-trace")]
    if trace_reconciled {
        crate::formal_trace::emit(&serde_json::json!({
            "action": "FinishReconcile",
        }));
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
        None => remove_secret_file(target_path),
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

    #[test]
    fn pending_key_commit_record_zeroizes_previous_bytes() {
        let mut record = PendingKeyCommitRecord {
            schema_version: PENDING_COMMIT_SCHEMA_VERSION,
            event_id: "evt_secret".to_owned(),
            target_relative_path: "keys/secret.json".to_owned(),
            previous_bytes: Some(b"super-secret-key-material".to_vec()),
        };
        record.zeroize();
        assert!(record.event_id.is_empty());
        assert!(record.target_relative_path.is_empty());
        assert!(
            record
                .previous_bytes
                .as_ref()
                .unwrap()
                .iter()
                .all(|&byte| byte == 0)
        );
    }

    #[test]
    fn in_process_lock_table_prunes_idle_entries_after_last_waiter_unlocks() {
        let tempdir = tempfile::tempdir().unwrap();
        let canonical = fs::canonicalize(tempdir.path()).unwrap();

        let first_guard = InProcessDataDirGuard::acquire(tempdir.path());
        assert!(
            in_process_lock_table()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains_key(&canonical)
        );

        let (waiting_tx, waiting_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let dir_for_thread = tempdir.path().to_path_buf();
        let waiter = thread::spawn(move || {
            waiting_tx.send(()).unwrap();
            let second_guard = InProcessDataDirGuard::acquire(&dir_for_thread);
            acquired_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            drop(second_guard);
        });

        waiting_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(50));
        // Dropping first_guard hands ownership to waiter; key must remain in map while held.
        drop(first_guard);
        acquired_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            in_process_lock_table()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains_key(&canonical)
        );

        // Once the last waiter unlocks, the idle map entry must be pruned.
        release_tx.send(()).unwrap();
        waiter.join().unwrap();
        assert!(
            !in_process_lock_table()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains_key(&canonical)
        );
    }

    #[test]
    fn previous_bytes_codec_uses_compact_base64_and_reads_legacy_arrays() {
        let payload = b"compact-base64-payload-012345".to_vec();
        let record = PendingKeyCommitRecord {
            schema_version: PENDING_COMMIT_SCHEMA_VERSION,
            event_id: "evt_codec".to_owned(),
            target_relative_path: "keys/test.json".to_owned(),
            previous_bytes: Some(payload.clone()),
        };
        let encoded = serde_json::to_string(&record).unwrap();
        assert!(
            encoded.contains("\"previousBytes\":\""),
            "expected base64 string encoding, got: {encoded}"
        );
        let decoded: PendingKeyCommitRecord = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.previous_bytes.as_deref(), Some(payload.as_slice()));

        let legacy_json = r#"{"schemaVersion":1,"eventId":"evt_legacy","targetRelativePath":"keys/test.json","previousBytes":[1,2,3,255]}"#;
        let legacy: PendingKeyCommitRecord = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(
            legacy.previous_bytes.as_deref(),
            Some(&[1u8, 2, 3, 255][..])
        );
    }
}
