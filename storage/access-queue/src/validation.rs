use std::path::{Component, Path};

use chaft_types::validate_workspace_id_str;

use crate::error::AccessQueueError;

/// Default maximum byte length for a queue entry ID.
pub const DEFAULT_MAX_ENTRY_ID_BYTES: usize = 128;

/// Validates an entry ID used as a queue filename stem (`[A-Za-z0-9_-]`).
pub fn validate_entry_id(entry_id: &str, max_bytes: usize) -> Result<(), AccessQueueError> {
    if entry_id.is_empty() {
        return Err(AccessQueueError::EmptyEntryId);
    }
    // `_queue` is reserved for the directory-level coordination lock (`_queue.lock`).
    if entry_id == "_queue"
        || entry_id.len() > max_bytes
        || !entry_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(AccessQueueError::InvalidEntryId);
    }
    Ok(())
}

/// Validates a `workspace_id` against emptiness, oversized bounds, control chars,
/// path separators, and traversal segments (`..`).
pub fn validate_workspace_id(workspace_id: &str) -> Result<(), AccessQueueError> {
    let trimmed = workspace_id.trim();
    if trimmed.is_empty() || trimmed != workspace_id {
        return Err(AccessQueueError::InvalidWorkspaceId);
    }
    if validate_workspace_id_str(trimmed).is_err() {
        return Err(AccessQueueError::InvalidWorkspaceId);
    }
    if trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.bytes().any(|b| b == 0 || b.is_ascii_control())
    {
        return Err(AccessQueueError::InvalidWorkspaceId);
    }
    Ok(())
}

/// Validates a queue subdirectory name (single normal component, no traversal/separators).
pub(crate) fn validate_queue_dir_name(dir_name: &str) -> Result<(), AccessQueueError> {
    if dir_name.is_empty()
        || dir_name == "."
        || dir_name == ".."
        || dir_name.contains('/')
        || dir_name.contains('\\')
        || dir_name.bytes().any(|b| b == 0 || b.is_ascii_control())
    {
        return Err(AccessQueueError::UnsafePath {
            path: Path::new(dir_name).to_path_buf(),
        });
    }
    Ok(())
}

/// Validates a base `data_dir` path against empty paths, NUL bytes, and parent-dir traversal (`..`).
pub(crate) fn validate_base_dir(base_dir: &Path) -> Result<(), AccessQueueError> {
    if base_dir.as_os_str().is_empty() {
        return Err(AccessQueueError::UnsafePath {
            path: base_dir.to_path_buf(),
        });
    }
    if base_dir.to_string_lossy().as_bytes().contains(&0) {
        return Err(AccessQueueError::UnsafePath {
            path: base_dir.to_path_buf(),
        });
    }
    if base_dir
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(AccessQueueError::UnsafePath {
            path: base_dir.to_path_buf(),
        });
    }
    Ok(())
}
