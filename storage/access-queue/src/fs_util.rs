use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::error::AccessQueueError;

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Ensures `dir` exists as a private real directory (not a symbolic link).
pub(crate) fn ensure_private_dir(
    dir: &Path,
    context: &'static str,
) -> Result<(), AccessQueueError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(AccessQueueError::SymlinkRejected {
                    path: dir.to_path_buf(),
                });
            }
            if !meta.file_type().is_dir() {
                return Err(AccessQueueError::UnsafePath {
                    path: dir.to_path_buf(),
                });
            }
            return Ok(());
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(source) => return Err(AccessQueueError::Io { context, source }),
    }

    fs::create_dir_all(dir).map_err(|source| AccessQueueError::Io { context, source })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|source| AccessQueueError::Io { context, source })?;
    }

    let meta =
        fs::symlink_metadata(dir).map_err(|source| AccessQueueError::Io { context, source })?;
    if meta.file_type().is_symlink() {
        return Err(AccessQueueError::SymlinkRejected {
            path: dir.to_path_buf(),
        });
    }
    if !meta.file_type().is_dir() {
        return Err(AccessQueueError::UnsafePath {
            path: dir.to_path_buf(),
        });
    }
    Ok(())
}

/// Checks `symlink_metadata(dir)` without creating `dir`.
/// Returns `Ok(false)` if `dir` does not exist, `Ok(true)` if it is a real directory,
/// or an error if it is a symlink or non-directory.
pub(crate) fn dir_exists_real(dir: &Path, context: &'static str) -> Result<bool, AccessQueueError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(AccessQueueError::SymlinkRejected {
                    path: dir.to_path_buf(),
                });
            }
            if !meta.file_type().is_dir() {
                return Err(AccessQueueError::UnsafePath {
                    path: dir.to_path_buf(),
                });
            }
            Ok(true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(source) => Err(AccessQueueError::Io { context, source }),
    }
}

/// Verifies that `path` (if present) is a regular file and not a symbolic link.
pub(crate) fn reject_symlink_or_non_file(
    path: &Path,
    context: &'static str,
) -> Result<Option<fs::Metadata>, AccessQueueError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(AccessQueueError::SymlinkRejected {
                    path: path.to_path_buf(),
                });
            }
            if !meta.file_type().is_file() {
                return Err(AccessQueueError::UnsafePath {
                    path: path.to_path_buf(),
                });
            }
            Ok(Some(meta))
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(AccessQueueError::Io { context, source }),
    }
}

/// Opens a regular file for reading without following symlinks on the final component.
fn open_no_follow_read(
    path: &Path,
    context: &'static str,
) -> Result<Option<fs::File>, AccessQueueError> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        match open(
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        ) {
            Ok(fd) => Ok(Some(fs::File::from(fd))),
            Err(errno) if errno == rustix::io::Errno::NOENT => Ok(None),
            Err(errno) if errno == rustix::io::Errno::LOOP => {
                Err(AccessQueueError::SymlinkRejected {
                    path: path.to_path_buf(),
                })
            }
            Err(errno) => Err(AccessQueueError::Io {
                context,
                source: std::io::Error::from_raw_os_error(errno.raw_os_error()),
            }),
        }
    }
    #[cfg(not(unix))]
    {
        match fs::File::open(path) {
            Ok(file) => Ok(Some(file)),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(source) => Err(AccessQueueError::Io { context, source }),
        }
    }
}

/// Reads a UTF-8 file up to `max_bytes`, rejecting symlinks and oversized files.
/// Returns `Ok(None)` if the file does not exist.
pub(crate) fn read_bounded_file(
    path: &Path,
    max_bytes: usize,
    context: &'static str,
) -> Result<Option<String>, AccessQueueError> {
    let Some(meta) = reject_symlink_or_non_file(path, context)? else {
        return Ok(None);
    };
    if meta.len() > max_bytes as u64 {
        let actual_bytes = usize::try_from(meta.len()).unwrap_or(usize::MAX);
        return Err(AccessQueueError::EntryTooLarge {
            actual_bytes,
            max_bytes,
        });
    }

    let Some(file) = open_no_follow_read(path, context)? else {
        return Ok(None);
    };
    let mut limited = file.take((max_bytes as u64).saturating_add(1));
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(|source| AccessQueueError::Io { context, source })?;
    if bytes.len() > max_bytes {
        return Err(AccessQueueError::EntryTooLarge {
            actual_bytes: bytes.len(),
            max_bytes,
        });
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|err| AccessQueueError::InvalidEntry {
            code: "access_queue_invalid_utf8",
            message: format!("access queue entry is not valid UTF-8: {err}"),
        })
}

/// Atomically writes `bytes` to `final_path` via a unique private (`0o600`) temp file
/// in `dir`, followed by `sync_all`, `rename`, and parent directory `sync_all`.
pub(crate) fn atomic_write_private_file(
    dir: &Path,
    final_path: &Path,
    temp_prefix: &str,
    bytes: &[u8],
    context: &'static str,
) -> Result<(), AccessQueueError> {
    let _ = reject_symlink_or_non_file(final_path, context)?;

    let mut opened: Option<(PathBuf, fs::File)> = None;
    for _ in 0..64 {
        let seq = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".{temp_prefix}.{}.{seq}.tmp", std::process::id()));
        let _ = reject_symlink_or_non_file(&candidate, context)?;
        match create_private_new_file(&candidate, context) {
            Ok(file) => {
                opened = Some((candidate, file));
                break;
            }
            Err(AccessQueueError::Io { source, .. })
                if source.kind() == ErrorKind::AlreadyExists =>
            {
                continue;
            }
            Err(err) => return Err(err),
        }
    }
    let (temp_path, mut file) = opened.ok_or_else(|| AccessQueueError::Io {
        context,
        source: std::io::Error::new(
            ErrorKind::AlreadyExists,
            "could not allocate unique access queue temporary file",
        ),
    })?;

    let write_res = (|| -> Result<(), AccessQueueError> {
        file.write_all(bytes)
            .map_err(|source| AccessQueueError::Io { context, source })?;
        file.sync_all()
            .map_err(|source| AccessQueueError::Io { context, source })?;
        Ok(())
    })();
    if let Err(err) = write_res {
        drop(file);
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    drop(file);

    if let Err(source) = fs::rename(&temp_path, final_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(AccessQueueError::Io { context, source });
    }
    sync_dir(dir, context)
}

pub(crate) fn create_private_new_file(
    path: &Path,
    context: &'static str,
) -> Result<fs::File, AccessQueueError> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        let fd = open(
            path,
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|errno| AccessQueueError::Io {
            context,
            source: std::io::Error::from_raw_os_error(errno.raw_os_error()),
        })?;
        Ok(fs::File::from(fd))
    }
    #[cfg(not(unix))]
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        options
            .open(path)
            .map_err(|source| AccessQueueError::Io { context, source })
    }
}

pub(crate) fn remove_file_and_sync_dir(
    dir: &Path,
    path: &Path,
    context: &'static str,
) -> Result<bool, AccessQueueError> {
    if reject_symlink_or_non_file(path, context)?.is_none() {
        return Ok(false);
    }
    match fs::remove_file(path) {
        Ok(()) => {
            sync_dir(dir, context)?;
            Ok(true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(source) => Err(AccessQueueError::Io { context, source }),
    }
}

pub(crate) fn sync_dir(dir: &Path, context: &'static str) -> Result<(), AccessQueueError> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        let fd = open(
            dir,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|errno| {
            if errno == rustix::io::Errno::LOOP {
                AccessQueueError::SymlinkRejected {
                    path: dir.to_path_buf(),
                }
            } else {
                AccessQueueError::Io {
                    context,
                    source: std::io::Error::from_raw_os_error(errno.raw_os_error()),
                }
            }
        })?;
        fs::File::from(fd)
            .sync_all()
            .map_err(|source| AccessQueueError::Io { context, source })
    }
    #[cfg(not(unix))]
    {
        let _ = (dir, context);
        Ok(())
    }
}
