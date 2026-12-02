use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

use zeroize::Zeroizing;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use crate::IdentityError;

pub(crate) const DEVICE_IDENTITY_FILE_MAX_BYTES: usize = 64 * 1024;
pub(crate) const DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES: usize = 16 * 1024;
pub(crate) const DEVICE_IDENTITY_PATH_MAX_BYTES: usize = 64 * 1024;

static IDENTITY_FILE_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn validate_identity_path(path: &Path) -> Result<(), IdentityError> {
    let actual_bytes = path.as_os_str().as_encoded_bytes().len();
    if actual_bytes == 0 {
        return Err(IdentityError::IdentityPathRequired);
    }
    if actual_bytes > DEVICE_IDENTITY_PATH_MAX_BYTES {
        return Err(IdentityError::IdentityPathTooLarge {
            actual_bytes,
            max_bytes: DEVICE_IDENTITY_PATH_MAX_BYTES,
        });
    }
    Ok(())
}

pub(crate) fn validate_identity_passphrase(passphrase: Option<&str>) -> Result<(), IdentityError> {
    if let Some(passphrase) = passphrase {
        if passphrase.trim().is_empty() {
            return Err(IdentityError::EncryptedIdentityPassphraseRequired);
        }
        if passphrase.len() > DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES {
            return Err(IdentityError::EncryptedIdentityPassphraseTooLarge {
                actual_bytes: passphrase.len(),
                max_bytes: DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES,
            });
        }
    }
    Ok(())
}

pub(crate) fn read_identity_file(path: &Path) -> Result<Zeroizing<Vec<u8>>, IdentityError> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > DEVICE_IDENTITY_FILE_MAX_BYTES as u64 {
        return Err(IdentityError::IdentityFileTooLarge {
            actual_bytes: usize::try_from(metadata.len()).unwrap_or(usize::MAX),
            max_bytes: DEVICE_IDENTITY_FILE_MAX_BYTES,
        });
    }

    let file = fs::File::open(path)?;
    let mut limited_file = file.take(DEVICE_IDENTITY_FILE_MAX_BYTES as u64 + 1);
    let mut bytes = Zeroizing::new(Vec::with_capacity(
        metadata.len().min(DEVICE_IDENTITY_FILE_MAX_BYTES as u64) as usize,
    ));
    limited_file.read_to_end(&mut bytes)?;
    if bytes.len() > DEVICE_IDENTITY_FILE_MAX_BYTES {
        return Err(IdentityError::IdentityFileTooLarge {
            actual_bytes: bytes.len(),
            max_bytes: DEVICE_IDENTITY_FILE_MAX_BYTES,
        });
    }
    Ok(bytes)
}

pub(crate) fn write_identity_file(path: &Path, bytes: &[u8]) -> Result<(), IdentityError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }

    let (temp_path, mut file) = create_unique_identity_temp_file(path)?;
    let result = (|| -> Result<(), IdentityError> {
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600))?;
        fs::rename(&temp_path, path)?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            sync_identity_parent_directory(parent)?;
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

pub(crate) fn write_new_identity_file(path: &Path, bytes: &[u8]) -> Result<bool, IdentityError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }

    let (temp_path, mut file) = create_unique_identity_temp_file(path)?;
    let result = (|| -> Result<bool, IdentityError> {
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);

        #[cfg(unix)]
        fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600))?;

        let created = match fs::hard_link(&temp_path, path) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
            Err(error) => return Err(error.into()),
        };
        fs::remove_file(&temp_path)?;
        if created
            && let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
        {
            sync_identity_parent_directory(parent)?;
        }
        Ok(created)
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

fn create_unique_identity_temp_file(path: &Path) -> Result<(PathBuf, fs::File), IdentityError> {
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| {
            IdentityError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "identity file path has no file name",
            ))
        })?;

    for _ in 0..32 {
        let counter = IDENTITY_FILE_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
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

    Err(IdentityError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique identity temp file",
    )))
}

fn sync_identity_parent_directory(parent: &Path) -> Result<(), IdentityError> {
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

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn decode_hex_32(input: &str) -> Result<Zeroizing<[u8; 32]>, IdentityError> {
    if input.len() != 64 {
        return Err(IdentityError::InvalidSigningKey);
    }

    let mut out = Zeroizing::new([0u8; 32]);
    for (index, chunk) in input.as_bytes().chunks_exact(2).enumerate() {
        out[index] = (decode_hex_nibble(chunk[0])? << 4) | decode_hex_nibble(chunk[1])?;
    }
    Ok(out)
}

fn decode_hex_nibble(byte: u8) -> Result<u8, IdentityError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(IdentityError::InvalidSigningKey),
    }
}
