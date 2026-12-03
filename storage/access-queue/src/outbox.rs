use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    error::AccessQueueError,
    fs_util::{
        atomic_write_private_file, dir_exists_real, ensure_private_dir, read_bounded_file,
        reject_symlink_or_non_file, remove_file_and_sync_dir, sync_dir,
    },
    lock::FileLockGuard,
    validation::{validate_base_dir, validate_entry_id, validate_queue_dir_name},
};

const NEXT_GEN_FILE: &str = "_next_gen";
const QUEUE_LOCK_NAME: &str = "_queue";
const LOCKS_SUBDIR: &str = ".locks";

/// Lifecycle status of a persistent outbox entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Delivered,
    Failed,
    Acknowledged,
}

impl OutboxStatus {
    /// Returns `true` when the entry has reached a terminal delivery/ack state.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Delivered | Self::Acknowledged)
    }
}

/// Trait implemented by domain outbox entry payloads persisted by [`AccessOutbox`].
pub trait OutboxRecord: Clone + Serialize + DeserializeOwned {
    fn entry_id(&self) -> &str;
    fn status(&self) -> OutboxStatus;
    fn set_status(&mut self, status: OutboxStatus);
    fn created_at_unix_ms(&self) -> u64;
    fn updated_at_unix_ms(&self) -> u64;
    fn is_due(&self, now_unix_ms: u64) -> bool;
}

/// Configuration for a bounded persistent [`AccessOutbox`].
#[derive(Debug, Clone, Copy)]
pub struct AccessOutboxConfig {
    pub dir_name: &'static str,
    pub max_entries: usize,
    pub max_entry_bytes: usize,
    pub max_entry_id_bytes: usize,
    pub quarantine_invalid: bool,
}

/// Outbox entry paired with its monotonic generation counter.
#[derive(Debug, Clone)]
pub struct OutboxEntryWithGen<T> {
    pub entry: T,
    pub payload_gen: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskOutboxEntry<T> {
    #[serde(default)]
    payload_gen: u64,
    #[serde(flatten)]
    inner: T,
}

/// Bounded persistent outbox with per-entry advisory locking, atomic writes,
/// monotonic payload generations, and terminal-first eviction.
#[derive(Debug, Clone)]
pub struct AccessOutbox {
    queue_dir: PathBuf,
    locks_dir: PathBuf,
    config: AccessOutboxConfig,
}

impl AccessOutbox {
    /// Opens an outbox rooted at `base_dir / config.dir_name`.
    pub fn new(base_dir: &Path, config: AccessOutboxConfig) -> Result<Self, AccessQueueError> {
        validate_base_dir(base_dir)?;
        validate_queue_dir_name(config.dir_name)?;
        let queue_dir = base_dir.join(config.dir_name);
        let locks_dir = queue_dir.join(LOCKS_SUBDIR);
        Ok(Self {
            queue_dir,
            locks_dir,
            config,
        })
    }

    /// Returns the directory path backing this outbox.
    pub fn dir(&self) -> &Path {
        &self.queue_dir
    }

    /// Reads an outbox entry under its per-entry lock.
    pub fn read_with_gen<T, V>(
        &self,
        entry_id: &str,
        validate: V,
    ) -> Result<OutboxEntryWithGen<T>, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        if !dir_exists_real(&self.queue_dir, "inspect access outbox directory")? {
            return Err(AccessQueueError::EntryNotFound {
                entry_id: entry_id.to_owned(),
            });
        }
        let _entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;
        let path = self.entry_path(entry_id);
        let disk: DiskOutboxEntry<T> =
            self.read_disk_entry(&path, &validate)?.ok_or_else(|| {
                AccessQueueError::EntryNotFound {
                    entry_id: entry_id.to_owned(),
                }
            })?;
        Ok(OutboxEntryWithGen {
            entry: disk.inner,
            payload_gen: disk.payload_gen,
        })
    }

    /// Queues or re-queues an outbox entry under lock.
    ///
    /// Re-queueing an existing entry ALWAYS resets its status to [`OutboxStatus::Pending`]
    /// and bumps its strictly monotonic `payload_gen`.
    pub fn queue<T, F, V>(
        &self,
        entry_id: &str,
        build_entry: F,
        validate: V,
    ) -> Result<OutboxEntryWithGen<T>, AccessQueueError>
    where
        T: OutboxRecord,
        F: FnOnce(Option<&T>) -> Result<T, AccessQueueError>,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        ensure_private_dir(&self.queue_dir, "create access outbox directory")?;

        let _queue_lock = FileLockGuard::acquire(&self.locks_dir, QUEUE_LOCK_NAME)?;
        let _entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;

        let final_path = self.entry_path(entry_id);
        let existing = match self.read_disk_entry::<T, _>(&final_path, &validate) {
            Ok(disk) => disk,
            Err(
                err @ (AccessQueueError::SymlinkRejected { .. }
                | AccessQueueError::UnsafePath { .. }
                | AccessQueueError::EntryTooLarge { .. }),
            ) => return Err(err),
            Err(_) => None,
        };

        if existing.is_none() {
            let count = self.json_entry_count()?;
            if count >= self.config.max_entries {
                let needed = count
                    .saturating_sub(self.config.max_entries)
                    .saturating_add(1);
                let _ = self.prune_terminal_locked::<T, _>(&validate, Some(needed))?;
                let remaining = self.json_entry_count()?;
                if remaining >= self.config.max_entries {
                    return Err(AccessQueueError::QueueFull {
                        max_entries: self.config.max_entries,
                    });
                }
            }
        }

        let min_gen = existing
            .as_ref()
            .map_or(1, |disk| disk.payload_gen.saturating_add(1).max(1));
        let payload_gen = self.allocate_next_gen(min_gen)?;

        let mut entry = build_entry(existing.as_ref().map(|disk| &disk.inner))?;
        // FFI-01 invariant: re-queueing must NEVER preserve a stale terminal status.
        entry.set_status(OutboxStatus::Pending);
        validate(&entry)?;

        let disk = DiskOutboxEntry {
            payload_gen,
            inner: entry.clone(),
        };
        let bytes = self.encode_disk_entry(&disk)?;
        atomic_write_private_file(
            &self.queue_dir,
            &final_path,
            entry_id,
            &bytes,
            "write access outbox entry",
        )?;

        Ok(OutboxEntryWithGen { entry, payload_gen })
    }

    /// Mutates an existing outbox entry under its per-entry lock.
    ///
    /// Refuses to resurrect missing/acknowledged entries and enforces `expected_gen`
    /// when supplied.
    pub fn mark<T, F, V>(
        &self,
        entry_id: &str,
        expected_gen: Option<u64>,
        mutate: F,
        validate: V,
    ) -> Result<OutboxEntryWithGen<T>, AccessQueueError>
    where
        T: OutboxRecord,
        F: FnOnce(&mut T) -> Result<(), AccessQueueError>,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        if !dir_exists_real(&self.queue_dir, "inspect access outbox directory")? {
            return Err(AccessQueueError::EntryNotFound {
                entry_id: entry_id.to_owned(),
            });
        }

        let _entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;
        let final_path = self.entry_path(entry_id);
        let mut disk: DiskOutboxEntry<T> = self
            .read_disk_entry(&final_path, &validate)?
            .ok_or_else(|| AccessQueueError::EntryNotFound {
                entry_id: entry_id.to_owned(),
            })?;

        if disk.inner.status() == OutboxStatus::Acknowledged {
            return Err(AccessQueueError::EntryAlreadyAcknowledged {
                entry_id: entry_id.to_owned(),
            });
        }
        if let Some(expected) = expected_gen
            && disk.payload_gen != expected
        {
            return Err(AccessQueueError::StaleGeneration {
                entry_id: entry_id.to_owned(),
                expected,
                actual: disk.payload_gen,
            });
        }

        mutate(&mut disk.inner)?;
        validate(&disk.inner)?;

        let bytes = self.encode_disk_entry(&disk)?;
        atomic_write_private_file(
            &self.queue_dir,
            &final_path,
            entry_id,
            &bytes,
            "write access outbox entry",
        )?;

        Ok(OutboxEntryWithGen {
            entry: disk.inner,
            payload_gen: disk.payload_gen,
        })
    }

    /// Acknowledges and deletes an outbox entry under its per-entry lock.
    pub fn ack(&self, entry_id: &str) -> Result<(), AccessQueueError> {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        if !dir_exists_real(&self.queue_dir, "inspect access outbox directory")? {
            return Ok(());
        }
        let entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;
        let final_path = self.entry_path(entry_id);
        let _ = remove_file_and_sync_dir(&self.queue_dir, &final_path, "ack access outbox entry")?;
        entry_lock.remove_and_release();
        Ok(())
    }

    /// Lists up to `max_entries` valid outbox entries ordered oldest-first.
    pub fn list<T, V>(&self, max_entries: usize, validate: V) -> Result<Vec<T>, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        if max_entries == 0 || !dir_exists_real(&self.queue_dir, "read access outbox directory")? {
            return Ok(Vec::new());
        }
        let mut entries = self.scan_valid_entries::<T, _>(&validate, false)?;
        entries.sort_by(|left, right| {
            left.created_at_unix_ms()
                .cmp(&right.created_at_unix_ms())
                .then_with(|| left.entry_id().cmp(right.entry_id()))
        });
        entries.truncate(max_entries);
        Ok(entries)
    }

    /// Cleans up terminal (`Delivered` / `Acknowledged`) entries under lock and
    /// returns up to `max_entries` active entries that are currently due.
    pub fn list_due<T, V>(
        &self,
        now_unix_ms: u64,
        max_entries: usize,
        validate: V,
    ) -> Result<Vec<T>, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        if !dir_exists_real(&self.queue_dir, "read access outbox directory")? {
            return Ok(Vec::new());
        }
        let _queue_lock = FileLockGuard::acquire(&self.locks_dir, QUEUE_LOCK_NAME)?;
        let entries = self.scan_valid_entries::<T, _>(&validate, true)?;

        let mut active = Vec::new();
        for entry in entries {
            if entry.status().is_terminal() {
                let entry_id = entry.entry_id();
                if validate_entry_id(entry_id, self.config.max_entry_id_bytes).is_ok() {
                    let entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;
                    let path = self.entry_path(entry_id);
                    let still_terminal = match self.read_disk_entry::<T, _>(&path, &validate) {
                        Ok(Some(re_read)) => re_read.inner.status().is_terminal(),
                        _ => false,
                    };
                    if still_terminal {
                        let _ = remove_file_and_sync_dir(
                            &self.queue_dir,
                            &path,
                            "remove terminal access outbox entry",
                        )?;
                        entry_lock.remove_and_release();
                    }
                }
                continue;
            }
            active.push(entry);
        }

        if max_entries == 0 {
            return Ok(Vec::new());
        }
        active.sort_by(|left, right| {
            left.created_at_unix_ms()
                .cmp(&right.created_at_unix_ms())
                .then_with(|| left.entry_id().cmp(right.entry_id()))
        });
        let due = active
            .into_iter()
            .filter(|entry| entry.is_due(now_unix_ms))
            .take(max_entries)
            .collect();
        Ok(due)
    }

    /// Prunes all terminal (`Acknowledged` / `Delivered`) entries under lock and
    /// returns the number of entries removed.
    pub fn prune<T, V>(&self, validate: V) -> Result<usize, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        if !dir_exists_real(&self.queue_dir, "inspect access outbox directory")? {
            return Ok(0);
        }
        let _queue_lock = FileLockGuard::acquire(&self.locks_dir, QUEUE_LOCK_NAME)?;
        self.prune_terminal_locked::<T, _>(&validate, None)
    }

    fn prune_terminal_locked<T, V>(
        &self,
        validate: &V,
        max_to_remove: Option<usize>,
    ) -> Result<usize, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let mut candidates = Vec::new();
        for path in self.list_json_paths()? {
            let Ok(Some(disk)) = self.read_disk_entry::<T, _>(&path, validate) else {
                continue;
            };
            let status = disk.inner.status();
            if status.is_terminal() {
                // Prefer pruning Acknowledged before Delivered, oldest updated_at first.
                let tier = u8::from(status != OutboxStatus::Acknowledged);
                candidates.push((
                    tier,
                    disk.inner.updated_at_unix_ms(),
                    disk.inner.entry_id().to_owned(),
                    path,
                ));
            }
        }
        candidates.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));

        let mut removed = 0usize;
        for (_, _, entry_id, path) in candidates {
            if max_to_remove.is_some_and(|limit| removed >= limit) {
                break;
            }
            if validate_entry_id(&entry_id, self.config.max_entry_id_bytes).is_err() {
                continue;
            }
            let entry_lock = FileLockGuard::acquire(&self.locks_dir, &entry_id)?;
            let still_terminal = match self.read_disk_entry::<T, _>(&path, validate) {
                Ok(Some(re_read)) => re_read.inner.status().is_terminal(),
                _ => false,
            };
            if still_terminal
                && remove_file_and_sync_dir(
                    &self.queue_dir,
                    &path,
                    "prune terminal access outbox entry",
                )?
            {
                entry_lock.remove_and_release();
                removed = removed.saturating_add(1);
            }
        }
        Ok(removed)
    }

    fn scan_valid_entries<T, V>(
        &self,
        validate: &V,
        holding_queue_lock: bool,
    ) -> Result<Vec<T>, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let paths = self.list_json_paths()?;
        let mut entries = Vec::new();
        for path in paths {
            match self.read_disk_entry::<T, _>(&path, validate) {
                Ok(Some(disk)) => entries.push(disk.inner),
                Ok(None) => {}
                Err(
                    err @ (AccessQueueError::SymlinkRejected { .. }
                    | AccessQueueError::UnsafePath { .. }),
                ) => return Err(err),
                Err(err) => {
                    if self.config.quarantine_invalid {
                        self.quarantine_invalid_file(&path, holding_queue_lock, validate);
                    } else {
                        return Err(err);
                    }
                }
            }
        }
        Ok(entries)
    }

    fn quarantine_invalid_file<T, V>(&self, path: &Path, holding_queue_lock: bool, validate: &V)
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let stem = path.file_stem().and_then(|s| s.to_str());
        let quarantine_if_still_invalid = || {
            let quarantine_path = path.with_extension("invalid");
            if reject_symlink_or_non_file(&quarantine_path, "inspect quarantine target")
                .is_err()
            {
                return;
            }
            if reject_symlink_or_non_file(path, "quarantine invalid outbox entry")
                .ok()
                .flatten()
                .is_some()
                && !matches!(self.read_disk_entry::<T, _>(path, validate), Ok(Some(_)))
            {
                let _ = fs::rename(path, quarantine_path);
                let _ = sync_dir(&self.queue_dir, "sync outbox dir after quarantine");
            }
        };
        if let Some(stem) = stem
            && validate_entry_id(stem, self.config.max_entry_id_bytes).is_ok()
        {
            if let Ok(entry_lock) = FileLockGuard::acquire(&self.locks_dir, stem) {
                quarantine_if_still_invalid();
                entry_lock.remove_and_release();
            }
            return;
        }
        if holding_queue_lock {
            quarantine_if_still_invalid();
        }
    }

    fn read_disk_entry<T, V>(
        &self,
        path: &Path,
        validate: &V,
    ) -> Result<Option<DiskOutboxEntry<T>>, AccessQueueError>
    where
        T: OutboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let Some(text) = read_bounded_file(
            path,
            self.config.max_entry_bytes,
            "read access outbox entry",
        )?
        else {
            return Ok(None);
        };
        let disk: DiskOutboxEntry<T> =
            serde_json::from_str(&text).map_err(|source| AccessQueueError::Codec {
                context: "parse access outbox entry",
                source,
            })?;
        validate(&disk.inner)?;
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && disk.inner.entry_id() != stem
        {
            return Err(AccessQueueError::InvalidEntry {
                code: "access_queue_entry_id_mismatch",
                message: format!(
                    "access outbox entry ID '{}' does not match filename stem '{stem}'",
                    disk.inner.entry_id()
                ),
            });
        }
        Ok(Some(disk))
    }

    fn encode_disk_entry<T: Serialize>(
        &self,
        disk: &DiskOutboxEntry<T>,
    ) -> Result<Vec<u8>, AccessQueueError> {
        let bytes = serde_json::to_vec_pretty(disk).map_err(|source| AccessQueueError::Codec {
            context: "encode access outbox entry",
            source,
        })?;
        if bytes.len() > self.config.max_entry_bytes {
            return Err(AccessQueueError::EntryTooLarge {
                actual_bytes: bytes.len(),
                max_bytes: self.config.max_entry_bytes,
            });
        }
        Ok(bytes)
    }

    fn allocate_next_gen(&self, min_gen: u64) -> Result<u64, AccessQueueError> {
        ensure_private_dir(&self.locks_dir, "create access outbox lock directory")?;
        let gen_path = self.locks_dir.join(NEXT_GEN_FILE);
        let persisted = match read_bounded_file(&gen_path, 64, "read access outbox generation")? {
            Some(raw) => raw.trim().parse::<u64>().unwrap_or(1),
            None => 1,
        };
        let assigned = persisted.max(min_gen).max(1);
        let next = assigned.saturating_add(1);
        atomic_write_private_file(
            &self.locks_dir,
            &gen_path,
            NEXT_GEN_FILE,
            next.to_string().as_bytes(),
            "persist access outbox generation",
        )?;
        Ok(assigned)
    }

    fn list_json_paths(&self) -> Result<Vec<PathBuf>, AccessQueueError> {
        let entries = match fs::read_dir(&self.queue_dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(AccessQueueError::Io {
                    context: "read access outbox directory",
                    source,
                });
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| AccessQueueError::Io {
                context: "inspect access outbox directory entry",
                source,
            })?;
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                paths.push(path);
            }
        }
        Ok(paths)
    }

    fn json_entry_count(&self) -> Result<usize, AccessQueueError> {
        Ok(self.list_json_paths()?.len())
    }

    fn entry_path(&self, entry_id: &str) -> PathBuf {
        self.queue_dir.join(format!("{entry_id}.json"))
    }
}
