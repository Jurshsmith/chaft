use thiserror::Error;

mod codec;
mod messages;

pub use codec::*;
pub use messages::*;

pub const SYNC_FRAME_MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum WireError {
    #[error("protobuf decode failed: {0}")]
    Decode(#[from] prost::DecodeError),
    #[error("sync frame length {len} exceeds max {max}")]
    SyncFrameTooLarge { len: usize, max: usize },
    #[error("event body decode failed: {0}")]
    EventBody(#[from] serde_json::Error),
    #[error("event body protobuf kind missing")]
    EventBodyKindMissing,
    #[error("content key scope missing")]
    ContentKeyScopeMissing,
    #[error("unknown payload encryption mode {0}")]
    PayloadEncryption(i32),
    #[error("unknown workspace role {0}")]
    WorkspaceRole(i32),
    #[error("unknown workspace access policy {0}")]
    WorkspaceAccessPolicy(i32),
    #[error("unknown workspace invite resolution {0}")]
    WorkspaceInviteResolution(i32),
    #[error("unknown workspace join request resolution {0}")]
    WorkspaceJoinRequestResolution(i32),
    #[error("unknown replica storage class {0}")]
    ReplicaStorageClass(String),
    #[error("event id mismatch: expected {expected}, recomputed {actual}")]
    EventIdMismatch { expected: String, actual: String },
    #[error("trust snapshot protobuf field missing: {0}")]
    TrustSnapshotFieldMissing(&'static str),
    #[error("trust snapshot decode failed: {0}")]
    TrustSnapshot(#[source] serde_json::Error),
}

#[cfg(test)]
mod tests;
