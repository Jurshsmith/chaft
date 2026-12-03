//! Bounded persistent access-envelope inbox and outbox queues with
//! per-entry advisory locking (`flock` + in-process mutex), atomic persistence,
//! symlink/path-traversal defenses, and FFI-01 state-machine invariants.

mod error;
mod fs_util;
mod inbox;
mod lock;
mod outbox;
mod validation;

pub use error::AccessQueueError;
pub use inbox::{AccessInbox, AccessInboxConfig, InboxRecord};
pub use outbox::{
    AccessOutbox, AccessOutboxConfig, OutboxEntryWithGen, OutboxRecord, OutboxStatus,
};
pub use validation::{DEFAULT_MAX_ENTRY_ID_BYTES, validate_entry_id, validate_workspace_id};

#[cfg(test)]
mod tests;
