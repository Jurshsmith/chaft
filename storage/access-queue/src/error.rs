use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by bounded persistent access-envelope queues.
#[derive(Debug, Error)]
pub enum AccessQueueError {
    /// Entry ID was empty or whitespace-only.
    #[error("access queue entry ID is required")]
    EmptyEntryId,

    /// Entry ID failed strict path-safety or byte-length validation.
    #[error("access queue entry ID is invalid")]
    InvalidEntryId,

    /// Workspace ID failed path-safety or byte-length validation.
    #[error("access queue workspace ID is invalid")]
    InvalidWorkspaceId,

    /// Queue root or subdirectory failed path-safety validation.
    #[error("unsafe access queue path: {path}")]
    UnsafePath { path: PathBuf },

    /// Symlink encountered at a queue directory, lock file, or entry path.
    #[error("symbolic link rejected at access queue path: {path}")]
    SymlinkRejected { path: PathBuf },

    /// Requested entry does not exist on disk.
    #[error("access queue entry {entry_id} was not found")]
    EntryNotFound { entry_id: String },

    /// Submitted entry conflicts with a distinct existing entry sharing the same ID.
    #[error("access queue entry {entry_id} conflicts with an existing entry")]
    EntryConflict { entry_id: String },

    /// Serialized or on-disk entry exceeds the configured byte budget.
    #[error("access queue entry is too large ({actual_bytes} bytes, max {max_bytes})")]
    EntryTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },

    /// Entry was already acknowledged and cannot be transitioned back by `mark`.
    #[error("access queue entry {entry_id} is already acknowledged and cannot be resurrected")]
    EntryAlreadyAcknowledged { entry_id: String },

    /// Entry was superseded or re-queued at a newer generation before `mark` acquired the lock.
    #[error(
        "access queue entry {entry_id} generation mismatch (expected {expected}, actual {actual})"
    )]
    StaleGeneration {
        entry_id: String,
        expected: u64,
        actual: u64,
    },

    /// Outbox or inbox is full of active entries that cannot be evicted.
    #[error("access queue is full (max {max_entries} entries)")]
    QueueFull { max_entries: usize },

    /// Entry failed domain or schema validation.
    #[error("{message}")]
    InvalidEntry { code: &'static str, message: String },

    /// Lock coordination failed.
    #[error("access queue lock unavailable ({context})")]
    LockUnavailable { context: &'static str },

    /// Filesystem I/O failure.
    #[error("{context}: {source}")]
    Io {
        context: &'static str,
        #[source]
        source: std::io::Error,
    },

    /// JSON encoding or decoding failure.
    #[error("{context}: {source}")]
    Codec {
        context: &'static str,
        #[source]
        source: serde_json::Error,
    },
}
