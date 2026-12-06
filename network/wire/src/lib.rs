use thiserror::Error;

mod codec;
mod messages;

pub use codec::*;
pub use messages::*;

pub const SYNC_FRAME_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const TRUST_SNAPSHOT_WIRE_MAGIC: &[u8; 8] = b"CHFTTS01";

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
    #[error("sealed markdown payload missing")]
    SealedPayloadMissing,
    #[error("event envelope has both typed body and non-empty legacy body_json")]
    ConflictingEventBody,
    #[error("unsupported event envelope schema_version {0} (supported: 1..=2)")]
    InvalidSchemaVersion(u32),
    #[error("event parent_id is not valid UTF-8: {0}")]
    InvalidParentIdUtf8(#[from] std::str::Utf8Error),
    #[error("event envelope has {actual} parents, exceeding max {max}")]
    TooManyParents { actual: usize, max: usize },
    #[error("invalid raw_signable_bytes: {0}")]
    InvalidRawSignableBytes(String),
    #[error("content key scope missing")]
    ContentKeyScopeMissing,
    #[error("threshold governance action missing")]
    ThresholdGovernanceActionMissing,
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
