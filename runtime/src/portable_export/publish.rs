use std::{
    ffi::OsString,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process,
    sync::atomic::Ordering,
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[cfg(not(unix))]
use std::fs::OpenOptions;

use sha2::{Digest, Sha256};

use crate::RuntimeError;

use super::*;

pub(crate) fn resolve_path_from_existing_ancestor(path: &Path) -> Result<PathBuf, RuntimeError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }

    let mut existing = normalized.as_path();
    let mut missing_components = Vec::<OsString>::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = existing.file_name().ok_or_else(|| {
                    RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "portable export path has no existing ancestor",
                    ))
                })?;
                missing_components.push(name.to_os_string());
                existing = existing.parent().ok_or_else(|| {
                    RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "portable export path has no parent",
                    ))
                })?;
            }
            Err(error) => return Err(error.into()),
        }
    }

    let mut resolved = fs::canonicalize(existing)?;
    for component in missing_components.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

pub(crate) fn portable_export_temp_name(file_name: &std::ffi::OsStr, counter: u64) -> OsString {
    let mut temp_name = OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(".tmp.{}.{}", process::id(), counter));
    temp_name
}

#[cfg(unix)]
pub(crate) fn create_portable_export_temp_file(
    path: &Path,
) -> Result<(PortableExportPublication, fs::File), RuntimeError> {
    let file_name = path.file_name().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no file name",
        ))
    })?;
    let parent_path = path.parent().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no parent",
        ))
    })?;
    let parent_fd = rustix::fs::open(
        parent_path,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::CLOEXEC
            | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::empty(),
    )
    .map_err(std::io::Error::from)?;
    let parent_dir = fs::File::from(parent_fd);
    let parent_metadata = parent_dir.metadata()?;
    let reopened_parent_path = fs::canonicalize(parent_path)?;
    let reopened_parent_metadata = fs::metadata(&reopened_parent_path)?;
    if reopened_parent_path != parent_path
        || reopened_parent_metadata.dev() != parent_metadata.dev()
        || reopened_parent_metadata.ino() != parent_metadata.ino()
    {
        return Err(RuntimeError::PortableExportDestinationUnsafe);
    }
    for _ in 0..32 {
        let counter = PORTABLE_EXPORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_name = portable_export_temp_name(file_name, counter);
        match rustix::fs::openat(
            &parent_dir,
            &temp_name,
            rustix::fs::OFlags::RDWR
                | rustix::fs::OFlags::CREATE
                | rustix::fs::OFlags::EXCL
                | rustix::fs::OFlags::CLOEXEC
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        ) {
            Ok(file) => {
                let file = fs::File::from(file);
                let temp_metadata = file.metadata()?;
                return Ok((
                    PortableExportPublication {
                        parent_path: parent_path.to_path_buf(),
                        parent_device: parent_metadata.dev(),
                        parent_inode: parent_metadata.ino(),
                        parent_dir,
                        temp_name,
                        temp_device: temp_metadata.dev(),
                        temp_inode: temp_metadata.ino(),
                        output_name: file_name.to_os_string(),
                    },
                    file,
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(std::io::Error::from(error).into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique portable export temporary file",
    )))
}

#[cfg(not(unix))]
pub(crate) fn create_portable_export_temp_file(
    path: &Path,
) -> Result<(PortableExportPublication, fs::File), RuntimeError> {
    let file_name = path.file_name().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no file name",
        ))
    })?;
    for _ in 0..32 {
        let counter = PORTABLE_EXPORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = path.with_file_name(portable_export_temp_name(file_name, counter));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => {
                return Ok((
                    PortableExportPublication {
                        output_path: path.to_path_buf(),
                        temp_path,
                    },
                    file,
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique portable export temporary file",
    )))
}

impl PortableExportPublication {
    #[cfg(unix)]
    fn ensure_parent_identity(&self) -> Result<(), RuntimeError> {
        let metadata = fs::metadata(&self.parent_path)?;
        if metadata.dev() != self.parent_device || metadata.ino() != self.parent_inode {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn ensure_temp_identity(&self, completed_file: &fs::File) -> Result<(), RuntimeError> {
        let reopened = rustix::fs::openat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        )
        .map_err(std::io::Error::from)?;
        let reopened = fs::File::from(reopened);
        let expected = completed_file.metadata()?;
        let actual = reopened.metadata()?;
        if expected.dev() != self.temp_device
            || expected.ino() != self.temp_inode
            || actual.dev() != self.temp_device
            || actual.ino() != self.temp_inode
            || expected.len() != actual.len()
        {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(super) fn publish(&self, completed_file: &fs::File) -> Result<(), RuntimeError> {
        self.ensure_parent_identity()?;
        self.ensure_temp_identity(completed_file)?;
        #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
        rustix::fs::renameat_with(
            &self.parent_dir,
            &self.temp_name,
            &self.parent_dir,
            &self.output_name,
            rustix::fs::RenameFlags::NOREPLACE,
        )
        .map_err(std::io::Error::from)?;
        #[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
        {
            rustix::fs::linkat(
                &self.parent_dir,
                &self.temp_name,
                &self.parent_dir,
                &self.output_name,
                rustix::fs::AtFlags::empty(),
            )
            .map_err(std::io::Error::from)?;
            rustix::fs::unlinkat(
                &self.parent_dir,
                &self.temp_name,
                rustix::fs::AtFlags::empty(),
            )
            .map_err(std::io::Error::from)?;
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub(super) fn publish(&self) -> Result<(), RuntimeError> {
        tempfile::TempPath::try_from_path(self.temp_path.clone())?
            .persist_noclobber(&self.output_path)
            .map_err(|error| RuntimeError::Io(error.error))?;
        Ok(())
    }

    #[cfg(unix)]
    pub(super) fn cleanup_temp(&self) -> Result<(), RuntimeError> {
        let reopened = match rustix::fs::openat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        ) {
            Ok(file) => fs::File::from(file),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(std::io::Error::from(error).into()),
        };
        let metadata = reopened.metadata()?;
        if metadata.dev() != self.temp_device || metadata.ino() != self.temp_inode {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        drop(reopened);
        match rustix::fs::unlinkat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::AtFlags::empty(),
        ) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(std::io::Error::from(error).into()),
        }
    }

    #[cfg(not(unix))]
    pub(super) fn cleanup_temp(&self) -> Result<(), RuntimeError> {
        match fs::remove_file(&self.temp_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    #[cfg(unix)]
    pub(super) fn sync_parent(&self) -> Result<(), RuntimeError> {
        self.parent_dir.sync_all()?;
        Ok(())
    }

    #[cfg(not(unix))]
    pub(super) fn sync_parent(&self) -> Result<(), RuntimeError> {
        let parent = self.output_path.parent().unwrap_or_else(|| Path::new("."));
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
        Ok(())
    }
}

pub(crate) fn hash_open_file(file: &mut fs::File) -> Result<String, RuntimeError> {
    let original_position = file.stream_position()?;
    file.seek(SeekFrom::Start(0))?;
    let mut buffer = [0_u8; 64 * 1024];
    let mut hasher = Sha256::new();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    file.seek(SeekFrom::Start(original_position))?;
    Ok(lower_hex(&hasher.finalize()))
}

pub(crate) fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    lower_hex(&hasher.finalize())
}

pub(crate) fn lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    encoded
}
