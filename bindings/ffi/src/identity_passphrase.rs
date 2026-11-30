use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use zeroize::Zeroizing;

use crate::{
    envelope::{FfiError, ffi_error},
    input::FFI_PASSPHRASE_MAX_BYTES,
};

static RUNTIME_IDENTITY_PASSPHRASES: OnceLock<Mutex<HashMap<String, Zeroizing<String>>>> =
    OnceLock::new();

pub(crate) fn identity_passphrase_from_env() -> Option<Zeroizing<String>> {
    std::env::var("CHAFT_IDENTITY_PASSPHRASE")
        .ok()
        .filter(|passphrase| env_identity_passphrase_is_usable(passphrase))
        .map(Zeroizing::new)
}

pub(crate) fn env_identity_passphrase_is_usable(passphrase: &str) -> bool {
    !passphrase.trim().is_empty() && passphrase.len() <= FFI_PASSPHRASE_MAX_BYTES
}

pub(crate) fn set_runtime_identity_passphrase(
    data_dir: &Path,
    passphrase: Zeroizing<String>,
) -> Result<(), FfiError> {
    if passphrase.trim().is_empty() {
        return Err(ffi_error(
            "runtime_passphrase_required",
            "passphrase is required",
        ));
    }

    runtime_identity_passphrase_registry()
        .lock()
        .map_err(|_| ffi_error("runtime_passphrase_registry_failed", "registry poisoned"))?
        .insert(runtime_passphrase_key(data_dir), passphrase);
    chaft_runtime::clear_kdf_caches();
    Ok(())
}

pub(crate) fn clear_runtime_identity_passphrase(data_dir: &Path) -> Result<(), FfiError> {
    runtime_identity_passphrase_registry()
        .lock()
        .map_err(|_| ffi_error("runtime_passphrase_registry_failed", "registry poisoned"))?
        .remove(&runtime_passphrase_key(data_dir));
    chaft_runtime::clear_kdf_caches();
    Ok(())
}

pub(crate) fn runtime_identity_passphrase_for_path(data_dir: &Path) -> Option<Zeroizing<String>> {
    runtime_identity_passphrase_registry()
        .lock()
        .ok()
        .and_then(|passphrases| passphrases.get(&runtime_passphrase_key(data_dir)).cloned())
}

fn runtime_identity_passphrase_registry() -> &'static Mutex<HashMap<String, Zeroizing<String>>> {
    RUNTIME_IDENTITY_PASSPHRASES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn runtime_passphrase_key(data_dir: &Path) -> String {
    let canonical = canonicalize_with_nonexistent_tail(data_dir);
    canonical.to_string_lossy().into_owned()
}

/// Resolves symlinks on the deepest existing ancestor of `path` and appends any
/// remaining lexical segments, ensuring `/var/folders/.../new` and
/// `/private/var/folders/.../new` — as well as relative paths before and after
/// directory creation — map to the exact same key.
fn canonicalize_with_nonexistent_tail(path: &Path) -> PathBuf {
    let anchored = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    let normalized = lexical_normalize(&anchored);
    if let Ok(canonical) = fs::canonicalize(&normalized) {
        return canonical;
    }

    let mut tail = Vec::new();
    let mut current = normalized.clone();
    while !current.exists() {
        let Some(name) = current.file_name().map(|value| value.to_os_string()) else {
            break;
        };
        tail.push(name);
        if !current.pop() {
            break;
        }
    }

    if current.as_os_str().is_empty() {
        return normalized;
    }
    let Ok(mut base) = fs::canonicalize(&current) else {
        return normalized;
    };
    for segment in tail.into_iter().rev() {
        base.push(segment);
    }
    base
}

pub(crate) fn lexical_normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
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
