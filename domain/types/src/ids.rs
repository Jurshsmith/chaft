use std::error::Error as StdError;
use std::fmt::{self, Display};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const WORKSPACE_ID_MAX_BYTES: usize = 128;
pub const CHANNEL_ID_MAX_BYTES: usize = 128;
pub const MESSAGE_ID_MAX_BYTES: usize = 128;
pub const DEVICE_KEY_PACKAGE_ID_MAX_BYTES: usize = 128;
pub const EVENT_ID_MAX_BYTES: usize = 68;
pub const EVENT_ID_PREFIX: &str = "evt_";
pub const EVENT_ID_HASH_HEX_BYTES: usize = 64;
pub const EVENT_PARENTS_MAX_COUNT: usize = 2048;
pub const HLC_MAX_FORWARD_DRIFT_MS: i64 = 5 * 60 * 1_000;
pub const DEVICE_ID_MAX_BYTES: usize = 512;
pub const EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES: usize = 32;
pub const EVENT_SIGNATURE_MAX_BYTES: usize = 64;
pub const WORKSPACE_NAME_MAX_BYTES: usize = 128;
pub const CHANNEL_NAME_MAX_BYTES: usize = 128;
pub const CHANNEL_TOPIC_MAX_BYTES: usize = 512;
pub const DEVICE_DISPLAY_NAME_MAX_BYTES: usize = 128;
pub const AVATAR_ID_MAX_BYTES: usize = 64;
pub const RELAY_AVATAR_GROUP_COUNT: u8 = 16;
pub const RELAY_AVATAR_PATTERN_COUNT: u8 = 8;
pub const RELAY_AVATAR_COLOR_COUNT: u8 = 12;
pub const PERSON_ID_MAX_BYTES: usize = 128;
pub const PERSON_ID_PREFIX: &str = "person_";
pub const WORKSPACE_INVITE_ID_MAX_BYTES: usize = 128;
pub const WORKSPACE_INVITE_LABEL_MAX_BYTES: usize = 128;
pub const WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES: usize = 64;
pub const WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES: usize = 32;
pub const WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES: usize = 64;
pub const WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES: usize = 64;
pub const WORKSPACE_INVITE_MAX_CLAIMS: u32 = 100;
pub const WORKSPACE_ACCESS_POLICY_MAX_BYTES: usize = 32;
pub const WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES: usize = 128;
pub const WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES: usize = 512;
pub const DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES: usize = 128;
pub const PEER_ENDPOINT_ID_MAX_BYTES: usize = 2304;
pub const PEER_ENDPOINT_MAX_BYTES: usize = 2048;
pub const PEER_ENDPOINT_LIST_MAX_ITEMS: usize = 33;
pub const PEER_ENDPOINT_TRANSPORT_MAX_BYTES: usize = 64;
pub const REPLICA_RETENTION_HINT_MAX_BYTES: usize = 128;
pub const IROH_ENDPOINT_ID_HEX_BYTES: usize = 64;
pub const IROH_ENDPOINT_ID_BASE32_BYTES: usize = 52;
pub const REACTION_TEXT_MAX_BYTES: usize = 64;
pub const CONTENT_KEY_ID_MAX_BYTES: usize = 512;
pub const CONTENT_KEY_ALGORITHM_MAX_BYTES: usize = 128;
pub const MESSAGE_MARKDOWN_MAX_BYTES: usize = 64 * 1024;
pub const SEALED_MESSAGE_MARKDOWN_MAX_BYTES: usize = MESSAGE_MARKDOWN_MAX_BYTES + 16;
pub const SEALED_PAYLOAD_KEY_ID_MAX_BYTES: usize = CONTENT_KEY_ID_MAX_BYTES;
pub const SEALED_PAYLOAD_NONCE_MAX_BYTES: usize = 12;
pub const SEALED_PAYLOAD_AAD_MAX_BYTES: usize = 512;
pub const MESSAGE_ATTACHMENT_MAX_COUNT: usize = 16;
pub const ATTACHMENT_BLOB_HASH_MAX_BYTES: usize = 128;
pub const ATTACHMENT_MEDIA_TYPE_MAX_BYTES: usize = 128;
pub const ATTACHMENT_DISPLAY_NAME_MAX_BYTES: usize = 256;
pub const ATTACHMENT_ID_MAX_BYTES: usize = 256;
pub const ATTACHMENT_KEY_ID_MAX_BYTES: usize = 512;
pub const ATTACHMENT_PLAINTEXT_MAX_BYTES: u64 = 128 * 1024 * 1024;
pub const ATTACHMENT_CIPHERTEXT_MAX_BYTES: u64 = ATTACHMENT_PLAINTEXT_MAX_BYTES + 16;
pub const OPENMLS_KEY_PACKAGE_MAX_BYTES: usize = 64 * 1024;
pub const OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES: usize = 512 * 1024;
pub const OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const OPENMLS_WELCOME_MAX_BYTES: usize = 1024 * 1024;
pub const OPENMLS_COMMIT_MAX_BYTES: usize = 1024 * 1024;
pub const OPENMLS_RATCHET_TREE_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const OPENMLS_PROTOCOL_MAX_BYTES: usize = 128;
pub const OPENMLS_CIPHERSUITE_MAX_BYTES: usize = 128;
pub const OPENMLS_GROUP_ID_MAX_BYTES: usize = 512;
pub const OPENMLS_KEY_PACKAGE_REF_MAX_BYTES: usize = 256;
pub const THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES: usize = 128;
pub const THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES: usize = 128;
pub const THRESHOLD_GOVERNANCE_MAX_GUARDIANS: usize = 64;
pub const THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES: usize = 32;
pub const THRESHOLD_GOVERNANCE_SIGNATURE_BYTES: usize = 64;
pub const THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES: usize = 16 * 1024;

pub const fn default_workspace_invite_max_claims() -> u32 {
    1
}

pub const fn normalize_workspace_invite_max_claims(max_claims: u32) -> u32 {
    if max_claims == 0 {
        default_workspace_invite_max_claims()
    } else {
        max_claims
    }
}

pub const fn effective_workspace_invite_max_claims(max_claims: Option<u32>) -> u32 {
    match max_claims {
        Some(max_claims) => normalize_workspace_invite_max_claims(max_claims),
        None => default_workspace_invite_max_claims(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EventId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChannelId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceKeyPackageId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PersonId(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdValidationError {
    pub field: &'static str,
    pub actual_bytes: usize,
    pub max_bytes: usize,
}

impl Display for IdValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is too large ({} bytes, max {})",
            self.field, self.actual_bytes, self.max_bytes
        )
    }
}

impl StdError for IdValidationError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrictIdValidationError {
    Empty {
        field: &'static str,
    },
    TooLarge {
        field: &'static str,
        actual_bytes: usize,
        max_bytes: usize,
    },
    InvalidCharacters {
        field: &'static str,
    },
}

impl Display for StrictIdValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty { field } => write!(f, "{field} must not be empty"),
            Self::TooLarge {
                field,
                actual_bytes,
                max_bytes,
            } => write!(
                f,
                "{field} is too large ({actual_bytes} bytes, max {max_bytes})"
            ),
            Self::InvalidCharacters { field } => write!(
                f,
                "{field} contains forbidden whitespace, control characters, ':', or '/channel/'"
            ),
        }
    }
}

impl StdError for StrictIdValidationError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvatarIdValidationError {
    TooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    InvalidCharacters,
    InvalidRelayV1,
}

impl Display for AvatarIdValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge {
                actual_bytes,
                max_bytes,
            } => write!(
                f,
                "avatar ID is too large ({actual_bytes} bytes, max {max_bytes})"
            ),
            Self::InvalidCharacters => f.write_str(
                "avatar ID may contain only lowercase ASCII letters, digits, colons, underscores, and hyphens",
            ),
            Self::InvalidRelayV1 => {
                f.write_str("relay-v1 avatar ID must match relay-v1:gNN:pNN:cNN")
            }
        }
    }
}

impl StdError for AvatarIdValidationError {}

pub fn validate_id_bytes(
    field: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), IdValidationError> {
    let actual_bytes = value.len();
    if actual_bytes > max_bytes {
        return Err(IdValidationError {
            field,
            actual_bytes,
            max_bytes,
        });
    }
    Ok(())
}

/// Validates a newly authored identifier against empty values, byte budgets, and
/// delimiter/control characters (`whitespace`, control characters, `:`, and `"/channel/"`).
pub fn validate_strict_id_str(
    field: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), StrictIdValidationError> {
    if value.is_empty() {
        return Err(StrictIdValidationError::Empty { field });
    }
    let actual_bytes = value.len();
    if actual_bytes > max_bytes {
        return Err(StrictIdValidationError::TooLarge {
            field,
            actual_bytes,
            max_bytes,
        });
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || ch == ':')
        || value.contains("/channel/")
    {
        return Err(StrictIdValidationError::InvalidCharacters { field });
    }
    Ok(())
}

pub fn validate_workspace_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("workspace ID", value, WORKSPACE_ID_MAX_BYTES)
}

pub fn validate_channel_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("channel ID", value, CHANNEL_ID_MAX_BYTES)
}

pub fn validate_message_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("message ID", value, MESSAGE_ID_MAX_BYTES)
}

pub fn validate_device_key_package_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes(
        "device key package ID",
        value,
        DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    )
}

pub fn validate_event_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("event ID", value, EVENT_ID_MAX_BYTES)
}

pub fn validate_device_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("device ID", value, DEVICE_ID_MAX_BYTES)
}

pub fn validate_person_id_str(value: &str) -> Result<(), IdValidationError> {
    validate_id_bytes("person ID", value, PERSON_ID_MAX_BYTES)
}

/// Validates an optional stable avatar identifier.
///
/// An empty value means that no explicit avatar was selected. Non-empty values
/// are deliberately restricted to a small, URL-safe lowercase ASCII alphabet
/// so future avatar families can be introduced without accepting arbitrary
/// user-authored text. The built-in relay-v1 family has a stricter fixed shape
/// and catalog range.
pub fn validate_avatar_id_str(value: &str) -> Result<(), AvatarIdValidationError> {
    if value.len() > AVATAR_ID_MAX_BYTES {
        return Err(AvatarIdValidationError::TooLarge {
            actual_bytes: value.len(),
            max_bytes: AVATAR_ID_MAX_BYTES,
        });
    }
    if !value
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b':' | b'_' | b'-'))
    {
        return Err(AvatarIdValidationError::InvalidCharacters);
    }
    if value.starts_with("relay-v1:") && parse_relay_avatar_id(value).is_none() {
        return Err(AvatarIdValidationError::InvalidRelayV1);
    }
    Ok(())
}

/// Returns the stable identifier for one built-in Chaft relay avatar.
pub fn relay_avatar_id(group: u8, pattern: u8, color: u8) -> Option<String> {
    if group >= RELAY_AVATAR_GROUP_COUNT
        || pattern >= RELAY_AVATAR_PATTERN_COUNT
        || color >= RELAY_AVATAR_COLOR_COUNT
    {
        return None;
    }
    Some(format!("relay-v1:g{group:02}:p{pattern:02}:c{color:02}"))
}

fn parse_relay_avatar_id(value: &str) -> Option<(u8, u8, u8)> {
    let mut parts = value.strip_prefix("relay-v1:")?.split(':');
    let group = parse_relay_avatar_component(parts.next()?, b'g')?;
    let pattern = parse_relay_avatar_component(parts.next()?, b'p')?;
    let color = parse_relay_avatar_component(parts.next()?, b'c')?;
    if parts.next().is_some()
        || group >= RELAY_AVATAR_GROUP_COUNT
        || pattern >= RELAY_AVATAR_PATTERN_COUNT
        || color >= RELAY_AVATAR_COLOR_COUNT
    {
        return None;
    }
    Some((group, pattern, color))
}

fn parse_relay_avatar_component(value: &str, prefix: u8) -> Option<u8> {
    let bytes = value.as_bytes();
    if bytes.len() != 3
        || bytes[0] != prefix
        || !bytes[1].is_ascii_digit()
        || !bytes[2].is_ascii_digit()
    {
        return None;
    }
    Some((bytes[1] - b'0') * 10 + bytes[2] - b'0')
}

pub fn validate_workspace_id(value: &WorkspaceId) -> Result<(), IdValidationError> {
    validate_workspace_id_str(&value.0)
}

pub fn validate_channel_id(value: &ChannelId) -> Result<(), IdValidationError> {
    validate_channel_id_str(&value.0)
}

pub fn validate_message_id(value: &MessageId) -> Result<(), IdValidationError> {
    validate_message_id_str(&value.0)
}

pub fn validate_device_key_package_id(value: &DeviceKeyPackageId) -> Result<(), IdValidationError> {
    validate_device_key_package_id_str(&value.0)
}

pub fn validate_event_id(value: &EventId) -> Result<(), IdValidationError> {
    validate_event_id_str(&value.0)
}

pub fn validate_device_id(value: &DeviceId) -> Result<(), IdValidationError> {
    validate_device_id_str(&value.0)
}

pub fn is_canonical_event_id_str(value: &str) -> bool {
    let Some(hash) = value.strip_prefix(EVENT_ID_PREFIX) else {
        return false;
    };

    hash.len() == EVENT_ID_HASH_HEX_BYTES
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl WorkspaceId {
    pub fn new() -> Self {
        Self(format!("wrk_{}", Uuid::new_v4().simple()))
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelId {
    pub fn new() -> Self {
        Self(format!("chn_{}", Uuid::new_v4().simple()))
    }
}

impl Default for ChannelId {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageId {
    pub fn new() -> Self {
        Self(format!("msg_{}", Uuid::new_v4().simple()))
    }
}

impl Default for MessageId {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceKeyPackageId {
    pub fn new() -> Self {
        Self(format!("dkp_{}", Uuid::new_v4().simple()))
    }
}

impl Default for DeviceKeyPackageId {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceId {
    pub fn from_public_key_bytes(bytes: &[u8]) -> Self {
        let hash = blake3::hash(bytes);
        Self(format!("dev_{}", hash.to_hex()))
    }
}

impl PersonId {
    pub fn new() -> Self {
        Self(format!("{}{}", PERSON_ID_PREFIX, Uuid::new_v4().simple()))
    }
}

impl Default for PersonId {
    fn default() -> Self {
        Self::new()
    }
}

impl Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
