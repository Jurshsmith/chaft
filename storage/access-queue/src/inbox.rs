use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    error::AccessQueueError,
    fs_util::{
        atomic_write_private_file, dir_exists_real, ensure_private_dir, read_bounded_file,
        remove_file_and_sync_dir,
    },
    lock::FileLockGuard,
    validation::{
        validate_base_dir, validate_entry_id, validate_queue_dir_name, validate_workspace_id,
    },
};

const QUEUE_LOCK_NAME: &str = "_queue";
const LOCKS_SUBDIR: &str = ".locks";

/// Trait implemented by domain inbox entry payloads persisted by [`AccessInbox`].
pub trait InboxRecord: Clone + Serialize + DeserializeOwned {
    fn entry_id(&self) -> &str;
    fn workspace_id(&self) -> Option<&str>;
    fn received_at_unix_ms(&self) -> u64;
    fn payload_text(&self) -> &str;
}

/// Configuration for a bounded persistent [`AccessInbox`].
#[derive(Debug, Clone, Copy)]
pub struct AccessInboxConfig {
    pub dir_name: &'static str,
    pub max_entries: usize,
    pub max_entry_bytes: usize,
    pub max_entry_id_bytes: usize,
}

/// Bounded persistent inbox with per-entry advisory locking, atomic writes,
/// duplicate conflict detection, and oldest-valid eviction.
#[derive(Debug, Clone)]
pub struct AccessInbox {
    queue_dir: PathBuf,
    locks_dir: PathBuf,
    config: AccessInboxConfig,
}

impl AccessInbox {
    /// Opens an inbox rooted at `base_dir / config.dir_name`.
    pub fn new(base_dir: &Path, config: AccessInboxConfig) -> Result<Self, AccessQueueError> {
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

    /// Returns the directory path backing this inbox.
    pub fn dir(&self) -> &Path {
        &self.queue_dir
    }

    /// Submits an entry to the inbox under lock.
    ///
    /// If an entry with `entry_id` already exists with identical `(workspace_id, payload_text)`,
    /// returns it idempotently. If the existing entry differs, returns [`AccessQueueError::EntryConflict`].
    pub fn submit<T, F, V>(
        &self,
        entry_id: &str,
        workspace_id: Option<&str>,
        payload_text: &str,
        build_entry: F,
        validate: V,
    ) -> Result<T, AccessQueueError>
    where
        T: InboxRecord,
        F: FnOnce() -> Result<T, AccessQueueError>,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        if let Some(workspace_id) = workspace_id {
            validate_workspace_id(workspace_id)?;
        }
        ensure_private_dir(&self.queue_dir, "create access inbox directory")?;

        let _queue_lock = FileLockGuard::acquire(&self.locks_dir, QUEUE_LOCK_NAME)?;
        let _entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;

        let final_path = self.entry_path(entry_id);
        if let Some(existing) = self.read_entry::<T, _>(&final_path, &validate)? {
            if existing.workspace_id() == workspace_id && existing.payload_text() == payload_text {
                return Ok(existing);
            }
            return Err(AccessQueueError::EntryConflict {
                entry_id: entry_id.to_owned(),
            });
        }

        let entry = build_entry()?;
        validate(&entry)?;
        let bytes = self.encode_entry(&entry)?;

        let count = self.json_entry_count()?;
        if count >= self.config.max_entries {
            let prune_count = count
                .saturating_sub(self.config.max_entries)
                .saturating_add(1);
            for _ in 0..prune_count {
                self.prune_oldest_valid_locked::<T, _>(&validate)?;
            }
        }

        atomic_write_private_file(
            &self.queue_dir,
            &final_path,
            entry_id,
            &bytes,
            "write access inbox entry",
        )?;
        Ok(entry)
    }

    /// Acknowledges and removes an inbox entry under its per-entry lock.
    pub fn ack(&self, entry_id: &str) -> Result<(), AccessQueueError> {
        validate_entry_id(entry_id, self.config.max_entry_id_bytes)?;
        if !dir_exists_real(&self.queue_dir, "inspect access inbox directory")? {
            return Ok(());
        }
        let entry_lock = FileLockGuard::acquire(&self.locks_dir, entry_id)?;
        let final_path = self.entry_path(entry_id);
        let _ = remove_file_and_sync_dir(&self.queue_dir, &final_path, "ack access inbox entry")?;
        entry_lock.remove_and_release();
        Ok(())
    }

    /// Lists up to `max_entries` matching valid entries ordered newest-first.
    pub fn list_matching<T, V, M>(
        &self,
        max_entries: usize,
        validate: V,
        mut matches: M,
    ) -> Result<Vec<T>, AccessQueueError>
    where
        T: InboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
        M: FnMut(&T) -> Result<bool, AccessQueueError>,
    {
        if max_entries == 0 || !dir_exists_real(&self.queue_dir, "read access inbox directory")? {
            return Ok(Vec::new());
        }
        let paths = self.list_json_paths()?;
        let mut entries = Vec::with_capacity(max_entries.min(self.config.max_entries));
        for path in paths {
            let Some(entry) = self.read_entry::<T, _>(&path, &validate)? else {
                continue;
            };
            if !matches(&entry)? {
                continue;
            }
            entries.push(entry);
            if entries.len() > max_entries {
                sort_newest_first(&mut entries);
                entries.truncate(max_entries);
            }
        }
        sort_newest_first(&mut entries);
        Ok(entries)
    }

    fn prune_oldest_valid_locked<T, V>(&self, validate: &V) -> Result<(), AccessQueueError>
    where
        T: InboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let mut oldest: Option<(u64, String, PathBuf)> = None;
        for path in self.list_json_paths()? {
            let Ok(Some(entry)) = self.read_entry::<T, _>(&path, validate) else {
                continue;
            };
            let replace = oldest.as_ref().is_none_or(|(received_at, entry_id, _)| {
                (entry.received_at_unix_ms(), entry.entry_id()) < (*received_at, entry_id.as_str())
            });
            if replace {
                oldest = Some((
                    entry.received_at_unix_ms(),
                    entry.entry_id().to_owned(),
                    path,
                ));
            }
        }
        let (_, entry_id, path) = oldest.ok_or(AccessQueueError::QueueFull {
            max_entries: self.config.max_entries,
        })?;
        let entry_lock = FileLockGuard::acquire(&self.locks_dir, &entry_id)?;
        if remove_file_and_sync_dir(&self.queue_dir, &path, "prune oldest access inbox entry")? {
            entry_lock.remove_and_release();
        }
        Ok(())
    }

    fn read_entry<T, V>(&self, path: &Path, validate: &V) -> Result<Option<T>, AccessQueueError>
    where
        T: InboxRecord,
        V: Fn(&T) -> Result<(), AccessQueueError>,
    {
        let Some(text) =
            read_bounded_file(path, self.config.max_entry_bytes, "read access inbox entry")?
        else {
            return Ok(None);
        };
        let entry: T = serde_json::from_str(&text).map_err(|source| AccessQueueError::Codec {
            context: "parse access inbox entry",
            source,
        })?;
        validate(&entry)?;
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && entry.entry_id() != stem
        {
            return Err(AccessQueueError::InvalidEntry {
                code: "access_queue_entry_id_mismatch",
                message: format!(
                    "access inbox entry ID '{}' does not match filename stem '{stem}'",
                    entry.entry_id()
                ),
            });
        }
        Ok(Some(entry))
    }

    fn encode_entry<T: Serialize>(&self, entry: &T) -> Result<Vec<u8>, AccessQueueError> {
        let bytes = serde_json::to_vec_pretty(entry).map_err(|source| AccessQueueError::Codec {
            context: "encode access inbox entry",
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

    fn list_json_paths(&self) -> Result<Vec<PathBuf>, AccessQueueError> {
        let entries = match fs::read_dir(&self.queue_dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(AccessQueueError::Io {
                    context: "read access inbox directory",
                    source,
                });
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| AccessQueueError::Io {
                context: "inspect access inbox directory entry",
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

fn sort_newest_first<T: InboxRecord>(entries: &mut [T]) {
    entries.sort_by(|left, right| {
        right
            .received_at_unix_ms()
            .cmp(&left.received_at_unix_ms())
            .then_with(|| right.entry_id().cmp(left.entry_id()))
    });
}
