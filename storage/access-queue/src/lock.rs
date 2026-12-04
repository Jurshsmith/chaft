use std::{
    collections::HashMap,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock, Weak},
};

use crate::{
    error::AccessQueueError,
    fs_util::{ensure_private_dir, reject_symlink_or_non_file},
};

struct KeyedLock {
    held: Mutex<bool>,
    cvar: Condvar,
}

impl KeyedLock {
    fn new() -> Self {
        Self {
            held: Mutex::new(false),
            cvar: Condvar::new(),
        }
    }

    fn lock(self: &Arc<Self>, context: &'static str) -> Result<InProcessGuard, AccessQueueError> {
        let mut held = self
            .held
            .lock()
            .map_err(|_| AccessQueueError::LockUnavailable { context })?;
        while *held {
            held = self
                .cvar
                .wait(held)
                .map_err(|_| AccessQueueError::LockUnavailable { context })?;
        }
        *held = true;
        Ok(InProcessGuard {
            lock: Arc::clone(self),
        })
    }
}

struct InProcessGuard {
    lock: Arc<KeyedLock>,
}

impl Drop for InProcessGuard {
    fn drop(&mut self) {
        if let Ok(mut held) = self.lock.held.lock() {
            *held = false;
            self.lock.cvar.notify_one();
        }
    }
}

static IN_PROCESS_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Weak<KeyedLock>>>> = OnceLock::new();

fn acquire_in_process_lock(
    key: PathBuf,
    context: &'static str,
) -> Result<InProcessGuard, AccessQueueError> {
    let registry = IN_PROCESS_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let keyed = {
        let mut map = registry
            .lock()
            .map_err(|_| AccessQueueError::LockUnavailable { context })?;
        if map.len() > 256 {
            map.retain(|_, weak| weak.strong_count() > 0);
        }
        if let Some(existing) = map.get(&key).and_then(Weak::upgrade) {
            existing
        } else {
            let created = Arc::new(KeyedLock::new());
            map.insert(key, Arc::downgrade(&created));
            created
        }
    };
    keyed.lock(context)
}

/// Exclusive per-key lock combining an in-process mutex and a cross-process `flock`.
pub(crate) struct FileLockGuard {
    file: Option<File>,
    lock_path: PathBuf,
    in_process: Option<InProcessGuard>,
}

impl FileLockGuard {
    /// Acquires an exclusive in-process and cross-process advisory lock at `locks_dir/{lock_name}.lock`.
    pub(crate) fn acquire(locks_dir: &Path, lock_name: &str) -> Result<Self, AccessQueueError> {
        ensure_private_dir(locks_dir, "create access queue lock directory")?;
        let canonical_dir = fs::canonicalize(locks_dir).unwrap_or_else(|_| locks_dir.to_path_buf());
        let file_name = format!("{lock_name}.lock");
        let lock_key = canonical_dir.join(&file_name);
        let lock_path = locks_dir.join(&file_name);

        let in_process = acquire_in_process_lock(lock_key, "acquire in-process queue lock")?;

        loop {
            ensure_private_dir(locks_dir, "ensure access queue lock directory")?;
            let _ = reject_symlink_or_non_file(&lock_path, "inspect access queue lock file")?;

            let file = open_lock_file(&lock_path)?;
            flock_exclusive(&file)?;

            if same_inode(&file, &lock_path)? {
                return Ok(Self {
                    file: Some(file),
                    lock_path,
                    in_process: Some(in_process),
                });
            }
            // Another process unlinked the lock inode while we waited on `flock`; retry.
        }
    }

    /// Unlinks the lock file while holding the lock, then releases the file descriptor and mutex.
    pub(crate) fn remove_and_release(self) {
        #[cfg(not(unix))]
        let mut guard = self;
        #[cfg(not(unix))]
        {
            // Release the OS file handle before unlinking on Windows so open-handle delete succeeds.
            drop(guard.file.take());
        }
        #[cfg(unix)]
        let guard = self;
        let _ = fs::remove_file(&guard.lock_path);
        drop(guard);
    }
}

impl Drop for FileLockGuard {
    fn drop(&mut self) {
        drop(self.file.take());
        drop(self.in_process.take());
    }
}

fn open_lock_file(path: &Path) -> Result<File, AccessQueueError> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        let fd = open(
            path,
            OFlags::RDWR | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|errno| {
            if errno == rustix::io::Errno::LOOP {
                AccessQueueError::SymlinkRejected {
                    path: path.to_path_buf(),
                }
            } else {
                AccessQueueError::Io {
                    context: "open access queue lock file",
                    source: std::io::Error::from_raw_os_error(errno.raw_os_error()),
                }
            }
        })?;
        Ok(File::from(fd))
    }
    #[cfg(not(unix))]
    {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|source| AccessQueueError::Io {
                context: "open access queue lock file",
                source,
            })
    }
}

fn flock_exclusive(file: &File) -> Result<(), AccessQueueError> {
    #[cfg(unix)]
    {
        loop {
            match rustix::fs::flock(file, rustix::fs::FlockOperation::LockExclusive) {
                Ok(()) => return Ok(()),
                Err(errno) if errno == rustix::io::Errno::INTR => continue,
                Err(errno) => {
                    return Err(AccessQueueError::Io {
                        context: "acquire cross-process flock",
                        source: std::io::Error::from_raw_os_error(errno.raw_os_error()),
                    });
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        loop {
            match file.lock() {
                Ok(()) => return Ok(()),
                Err(source) if source.kind() == ErrorKind::Interrupted => continue,
                Err(source) => {
                    return Err(AccessQueueError::Io {
                        context: "acquire cross-process lock",
                        source,
                    });
                }
            }
        }
    }
}

fn same_inode(file: &File, lock_path: &Path) -> Result<bool, AccessQueueError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let fd_meta = file.metadata().map_err(|source| AccessQueueError::Io {
            context: "inspect locked file metadata",
            source,
        })?;
        match fs::symlink_metadata(lock_path) {
            Ok(path_meta) => {
                if path_meta.file_type().is_symlink() {
                    return Err(AccessQueueError::SymlinkRejected {
                        path: lock_path.to_path_buf(),
                    });
                }
                Ok(fd_meta.dev() == path_meta.dev() && fd_meta.ino() == path_meta.ino())
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
            Err(source) => Err(AccessQueueError::Io {
                context: "inspect lock path metadata",
                source,
            }),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        Ok(lock_path.exists())
    }
}
