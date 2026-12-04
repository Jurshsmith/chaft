use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use crate::{
    RuntimeError,
    local_file_io::{sync_directory_tree, sync_secret_parent_directory},
};

static RESTORE_STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) struct RestoreStagingGuard {
    path: Option<PathBuf>,
}

impl RestoreStagingGuard {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    pub(super) fn path(&self) -> &Path {
        self.path.as_deref().unwrap_or_else(|| Path::new(""))
    }

    pub(super) fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for RestoreStagingGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

pub(super) fn is_regular_file_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_file())
}

pub(super) fn is_directory_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_dir())
}

fn private_dir_builder() -> DirBuilder {
    let mut builder = DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}

pub(super) fn is_same_or_inside(candidate: &Path, target: &Path) -> bool {
    candidate == target || candidate.starts_with(target)
}

/// Validates a single relative backup path segment against `BackupAndPathSafety.lean` `isSafeSegment`.
pub(super) fn is_safe_backup_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment
            .chars()
            .any(|ch| ch == '/' || ch == '\\' || ch == '\0' || ch == ':' || ch.is_control())
}

pub(super) fn safe_restore_path(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty()
        || relative.starts_with('/')
        || relative.ends_with('/')
        || relative.contains("//")
        || relative.contains('\\')
        || relative.contains('\0')
    {
        return None;
    }
    if !relative.split('/').all(is_safe_backup_segment) {
        return None;
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return None;
    }
    let mut out = root.to_path_buf();
    let mut component_count = 0usize;
    for component in candidate.components() {
        match component {
            Component::Normal(part) => {
                out.push(part);
                component_count += 1;
            }
            _ => return None,
        }
    }
    (component_count > 0).then_some(out)
}

pub(super) fn create_restore_staging_dir(
    normalized_target: &Path,
) -> Result<RestoreStagingGuard, RuntimeError> {
    let parent = normalized_target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "backup restore target directory must have a parent directory",
            ))
        })?;
    fs::create_dir_all(parent)?;
    let canonical_parent = fs::canonicalize(parent)?;
    let canonical_target = fs::canonicalize(normalized_target).ok();
    for _ in 0..64 {
        let seq = RESTORE_STAGING_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            canonical_parent.join(format!(".chaft-restore-staging-{}-{seq}", process::id()));
        if is_same_or_inside(&candidate, normalized_target)
            || canonical_target
                .as_ref()
                .is_some_and(|target| is_same_or_inside(&candidate, target))
        {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "restore staging directory must be strictly outside target directory",
            )));
        }
        match private_dir_builder().create(&candidate) {
            Ok(()) => {
                #[cfg(unix)]
                fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700))?;
                let canonical_staging = fs::canonicalize(&candidate)?;
                if is_same_or_inside(&canonical_staging, normalized_target)
                    || canonical_target
                        .as_ref()
                        .is_some_and(|target| is_same_or_inside(&canonical_staging, target))
                {
                    let _ = fs::remove_dir(&candidate);
                    return Err(RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "restore staging directory must be strictly outside target directory",
                    )));
                }
                return Ok(RestoreStagingGuard::new(candidate));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique restore staging directory",
    )))
}

pub(super) fn create_private_subdir_all(root: &Path, dir: &Path) -> Result<(), RuntimeError> {
    let relative = dir.strip_prefix(root).map_err(|_| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "restore subdirectory escaped staging root",
        ))
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err(RuntimeError::InvalidEncryptedBackup);
        };
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                    return Err(RuntimeError::InvalidEncryptedBackup);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                private_dir_builder().create(&current)?;
                #[cfg(unix)]
                fs::set_permissions(&current, fs::Permissions::from_mode(0o700))?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub(super) fn write_private_new_file(path: &Path, bytes: &[u8]) -> Result<(), RuntimeError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

fn fallback_swap_empty_target_with_staging(
    staging_path: &Path,
    target_data_dir: &Path,
    canonical_parent: &Path,
) -> Result<(), RuntimeError> {
    let mut empty_backup = None;
    for _ in 0..64 {
        let seq = RESTORE_STAGING_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            canonical_parent.join(format!(".chaft-restore-empty-{}-{seq}", process::id()));
        if fs::symlink_metadata(&candidate)
            .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
        {
            empty_backup = Some(candidate);
            break;
        }
    }
    let empty_backup = empty_backup.ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not allocate unique backup swap path",
        ))
    })?;
    fs::rename(target_data_dir, &empty_backup)?;
    let empty_confirmed = fs::read_dir(&empty_backup)
        .map(|mut iter| iter.next().is_none())
        .unwrap_or(false);
    if !empty_confirmed {
        let _ = fs::rename(&empty_backup, target_data_dir);
        return Err(RuntimeError::BackupRestoreTargetNotEmpty);
    }
    if let Err(rename_error) = fs::rename(staging_path, target_data_dir) {
        let _ = fs::rename(&empty_backup, target_data_dir);
        return Err(rename_error.into());
    }
    let _ = fs::remove_dir(&empty_backup);
    Ok(())
}

pub(super) fn finalize_restore_staging_dir(
    staging_guard: &mut RestoreStagingGuard,
    target_data_dir: &Path,
    target_existed: bool,
) -> Result<(), RuntimeError> {
    let staging_path = staging_guard.path().to_path_buf();
    // Fsync all staged files and directory entries before atomically publishing target_data_dir.
    sync_directory_tree(&staging_path)?;

    let parent = target_data_dir
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "backup restore target directory must have a parent directory",
            ))
        })?;
    let canonical_parent = fs::canonicalize(parent)?;

    if target_existed {
        match fs::symlink_metadata(target_data_dir) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(RuntimeError::BackupRestoreTargetNotEmpty);
            }
            Ok(_) => {
                if fs::read_dir(target_data_dir)?.next().is_some() {
                    return Err(RuntimeError::BackupRestoreTargetNotEmpty);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return finalize_into_nonexistent_target(
                    staging_guard,
                    &staging_path,
                    target_data_dir,
                    &canonical_parent,
                );
            }
            Err(error) => return Err(error.into()),
        }

        #[cfg(unix)]
        {
            let target_name = target_data_dir.file_name().ok_or_else(|| {
                RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "backup restore target directory has no directory name",
                ))
            })?;
            let staging_name = staging_path.file_name().ok_or_else(|| {
                RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "restore staging directory has no directory name",
                ))
            })?;
            let parent_fd = rustix::fs::open(
                &canonical_parent,
                rustix::fs::OFlags::RDONLY
                    | rustix::fs::OFlags::DIRECTORY
                    | rustix::fs::OFlags::CLOEXEC
                    | rustix::fs::OFlags::NOFOLLOW,
                rustix::fs::Mode::empty(),
            )
            .map_err(std::io::Error::from)?;
            match rustix::fs::renameat_with(
                &parent_fd,
                staging_name,
                &parent_fd,
                target_name,
                rustix::fs::RenameFlags::EXCHANGE,
            ) {
                Ok(()) => {
                    // Verify nothing raced into `target_data_dir` before the atomic exchange.
                    let empty_ok = fs::read_dir(&staging_path)
                        .map(|mut iter| iter.next().is_none())
                        .unwrap_or(false);
                    if !empty_ok {
                        let rollback = rustix::fs::renameat_with(
                            &parent_fd,
                            staging_name,
                            &parent_fd,
                            target_name,
                            rustix::fs::RenameFlags::EXCHANGE,
                        );
                        if rollback.is_err() {
                            // Never let staging_guard::drop delete swapped user files if rollback failed.
                            staging_guard.disarm();
                        }
                        return Err(RuntimeError::BackupRestoreTargetNotEmpty);
                    }
                    let _ = fs::remove_dir(&staging_path);
                    sync_secret_parent_directory(&canonical_parent)?;
                    staging_guard.disarm();
                    return Ok(());
                }
                Err(
                    rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL,
                ) => {
                    fallback_swap_empty_target_with_staging(
                        &staging_path,
                        target_data_dir,
                        &canonical_parent,
                    )?;
                }
                Err(errno) => return Err(std::io::Error::from(errno).into()),
            }
        }
        #[cfg(not(unix))]
        {
            fallback_swap_empty_target_with_staging(
                &staging_path,
                target_data_dir,
                &canonical_parent,
            )?;
        }

        sync_secret_parent_directory(&canonical_parent)?;
        staging_guard.disarm();
        Ok(())
    } else {
        finalize_into_nonexistent_target(
            staging_guard,
            &staging_path,
            target_data_dir,
            &canonical_parent,
        )
    }
}

fn finalize_into_nonexistent_target(
    staging_guard: &mut RestoreStagingGuard,
    staging_path: &Path,
    target_data_dir: &Path,
    canonical_parent: &Path,
) -> Result<(), RuntimeError> {
    #[cfg(unix)]
    {
        let target_name = target_data_dir.file_name().ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "backup restore target directory has no directory name",
            ))
        })?;
        let staging_name = staging_path.file_name().ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "restore staging directory has no directory name",
            ))
        })?;
        let parent_fd = rustix::fs::open(
            canonical_parent,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::DIRECTORY
                | rustix::fs::OFlags::CLOEXEC
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        )
        .map_err(std::io::Error::from)?;
        match rustix::fs::renameat_with(
            &parent_fd,
            staging_name,
            &parent_fd,
            target_name,
            rustix::fs::RenameFlags::NOREPLACE,
        ) {
            Ok(()) => {
                sync_secret_parent_directory(canonical_parent)?;
                staging_guard.disarm();
                return Ok(());
            }
            Err(rustix::io::Errno::EXIST | rustix::io::Errno::NOTEMPTY) => {
                return Err(RuntimeError::BackupRestoreTargetNotEmpty);
            }
            Err(
                rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL,
            ) => {}
            Err(errno) => return Err(std::io::Error::from(errno).into()),
        }
    }

    match fs::symlink_metadata(target_data_dir) {
        Ok(_) => return Err(RuntimeError::BackupRestoreTargetNotEmpty),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::rename(staging_path, target_data_dir)?;
    sync_secret_parent_directory(canonical_parent)?;
    staging_guard.disarm();
    Ok(())
}

pub(super) fn normalize_path_with_base(path: &Path, base_dir: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                } else if !matches!(
                    normalized.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    normalized.push(component.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

pub(super) fn normalize_restore_target_path(
    target_data_dir: &Path,
) -> Result<PathBuf, RuntimeError> {
    let normalized = if target_data_dir.is_absolute() {
        normalize_path_with_base(target_data_dir, Path::new(""))
    } else {
        normalize_path_with_base(target_data_dir, &std::env::current_dir()?)
    };
    if normalized
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .is_none()
    {
        return Err(RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "backup restore target directory must have a parent directory",
        )));
    }
    Ok(normalized)
}

pub(super) fn resolve_path_from_existing_ancestor(path: &Path) -> Result<PathBuf, RuntimeError> {
    crate::local_file_io::resolve_path_from_existing_ancestor(path)
}
