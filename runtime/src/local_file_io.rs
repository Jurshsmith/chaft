use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::RuntimeError;

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

static SECRET_FILE_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn open_regular_file_no_follow(path: &Path) -> Result<Option<fs::File>, RuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
                return Err(RuntimeError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "refusing to read symlink or non-regular file: {}",
                        path.display()
                    ),
                )));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }

    #[cfg(unix)]
    {
        match rustix::fs::open(
            path,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) {
            Ok(fd) => {
                let file = fs::File::from(fd);
                let metadata = file.metadata()?;
                if !metadata.file_type().is_file() {
                    return Err(RuntimeError::Io(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("refusing to read non-regular file: {}", path.display()),
                    )));
                }
                Ok(Some(file))
            }
            Err(errno) if errno == rustix::io::Errno::NOENT => Ok(None),
            Err(errno) => Err(io::Error::from(errno).into()),
        }
    }
    #[cfg(not(unix))]
    {
        match fs::File::open(path) {
            Ok(file) => Ok(Some(file)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

pub(crate) fn read_local_metadata_file_with_limit(
    path: &Path,
    max_bytes: usize,
    field: &'static str,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    let Some(file) = open_regular_file_no_follow(path)? else {
        return Ok(None);
    };
    let metadata = file.metadata()?;
    if metadata.len() > max_bytes as u64 {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes: usize::try_from(metadata.len()).unwrap_or(usize::MAX),
            max_bytes,
        });
    }

    let mut limited_file = file.take(max_bytes as u64 + 1);
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes as u64) as usize);
    limited_file.read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes: bytes.len(),
            max_bytes,
        });
    }
    Ok(Some(bytes))
}

pub(crate) fn write_secret_file(path: &Path, bytes: &[u8]) -> Result<(), RuntimeError> {
    write_secret_file_inner(path, bytes, true)
}

pub(crate) fn write_secret_bytes_exact(path: &Path, bytes: &[u8]) -> Result<(), RuntimeError> {
    write_secret_file_inner(path, bytes, false)
}

fn write_secret_file_inner(
    path: &Path,
    bytes: &[u8],
    append_newline: bool,
) -> Result<(), RuntimeError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }

    let (temp_path, mut file) = create_unique_secret_temp_file(path)?;
    let result = (|| -> Result<(), RuntimeError> {
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        if append_newline {
            file.write_all(b"\n")?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            sync_secret_parent_directory(parent)?;
        }
        Ok(())
    })();

    if result.is_err() {
        match fs::remove_file(&temp_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {}
        }
    }
    result
}

/// Atomically replaces a reconstructible local cache without forcing the
/// payload and parent directory to stable storage. Derived sync hints are
/// always validated and fail open, so crash durability here only adds latency
/// to the user-visible sync path without protecting source-of-truth data.
pub(crate) fn write_derived_cache_file(path: &Path, bytes: &[u8]) -> Result<(), RuntimeError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }

    let (temp_path, mut file) = create_unique_secret_temp_file(path)?;
    let result = (|| -> Result<(), RuntimeError> {
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        drop(file);
        fs::rename(&temp_path, path)?;
        Ok(())
    })();

    if result.is_err() {
        match fs::remove_file(&temp_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {}
        }
    }
    result
}

pub(crate) fn remove_secret_file(path: &Path) -> Result<(), RuntimeError> {
    match fs::remove_file(path) {
        Ok(()) => {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                sync_secret_parent_directory(parent)?;
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn create_unique_secret_temp_file(path: &Path) -> Result<(PathBuf, fs::File), RuntimeError> {
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "secret file path has no file name",
            ))
        })?;

    for _ in 0..32 {
        let counter = SECRET_FILE_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path =
            path.with_file_name(format!(".{file_name}.tmp.{}.{}", process::id(), counter));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&temp_path) {
            Ok(file) => return Ok((temp_path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }

    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique secret temp file",
    )))
}

pub(crate) fn sync_secret_parent_directory(parent: &Path) -> Result<(), RuntimeError> {
    #[cfg(unix)]
    {
        fs::File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
    }
    Ok(())
}

pub(crate) fn sync_directory_tree(dir: &Path) -> Result<(), RuntimeError> {
    let metadata = fs::symlink_metadata(dir)?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
        return Err(RuntimeError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "refusing to sync symlink or non-directory: {}",
                dir.display()
            ),
        )));
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(RuntimeError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "unexpected symlink in staging tree: {}",
                    entry.path().display()
                ),
            )));
        }
        if file_type.is_dir() {
            sync_directory_tree(&entry.path())?;
        }
    }
    sync_secret_parent_directory(dir)
}

pub(crate) fn resolve_path_from_existing_ancestor(path: &Path) -> Result<PathBuf, RuntimeError> {
    use std::ffi::OsString;
    use std::path::Component;

    if path.as_os_str().is_empty() {
        return Err(RuntimeError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path must not be empty",
        )));
    }

    let mut cur = if path.is_absolute() {
        PathBuf::new()
    } else {
        fs::canonicalize(std::env::current_dir()?)?
    };
    let mut missing = Vec::<OsString>::new();

    fn push_and_resolve(
        cur: &mut PathBuf,
        missing: &mut Vec<OsString>,
        component: Component<'_>,
        depth: usize,
    ) -> Result<(), RuntimeError> {
        if depth > 32 {
            return Err(RuntimeError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "symlink resolution exceeded maximum depth",
            )));
        }
        match component {
            Component::Prefix(prefix) => {
                if missing.is_empty() {
                    cur.push(prefix.as_os_str());
                }
            }
            Component::RootDir => {
                if missing.is_empty() {
                    cur.push(Component::RootDir.as_os_str());
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !missing.is_empty() {
                    missing.pop();
                } else {
                    let parent = cur.join("..");
                    *cur = match fs::canonicalize(&parent) {
                        Ok(resolved) => resolved,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {
                            let mut next = cur.clone();
                            next.pop();
                            next
                        }
                        Err(error) => return Err(error.into()),
                    };
                }
            }
            Component::Normal(part) => {
                if !missing.is_empty() {
                    missing.push(part.to_os_string());
                    return Ok(());
                }
                let next = cur.join(part);
                match fs::symlink_metadata(&next) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() {
                            match fs::canonicalize(&next) {
                                Ok(resolved) => *cur = resolved,
                                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                                    let target = fs::read_link(&next)?;
                                    if target.is_absolute() {
                                        *cur = PathBuf::new();
                                    }
                                    for sym_component in target.components() {
                                        push_and_resolve(cur, missing, sym_component, depth + 1)?;
                                    }
                                }
                                Err(error) => return Err(error.into()),
                            }
                        } else {
                            *cur = fs::canonicalize(&next)?;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        missing.push(part.to_os_string());
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(())
    }

    for component in path.components() {
        push_and_resolve(&mut cur, &mut missing, component, 0)?;
    }
    for part in missing {
        cur.push(part);
    }
    Ok(cur)
}
