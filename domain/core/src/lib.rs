use chaft_types::{ChannelId, DeviceId, EventId, MessageId, PersonId, WorkspaceRole};
use thiserror::Error;

mod access_index;
mod authorize;
mod bec;
mod state;
mod state_views;
mod threshold_governance;
mod validation;

pub use access_index::WorkspaceAccessIndex;
pub use authorize::{
    authorize_event_with_history, authorize_event_with_trust_snapshot,
    authorize_event_with_trust_snapshot_and_history, trust_snapshot_for_event_from_events,
    trust_snapshot_for_events_from_events, trust_snapshot_from_events,
};
pub use state::{WorkspaceState, workspace_deletion_history};
pub use state_views::{
    ChannelView, DeviceKeyPackageView, DeviceProfileView, EquivocationEvidence,
    MaterializationReport, MessageView, MissingHistoryGap, PeerEndpointView, PersonDeviceLinkView,
    PersonProfileView, ThresholdGovernancePolicyView, ThresholdGovernanceProposalView,
    WorkspaceInviteStatus, WorkspaceInviteView, WorkspaceJoinRequestStatus,
    WorkspaceJoinRequestView, WorkspaceMemberView,
};

/// The private channel name used by existing device-scoped Notes histories.
pub const PERSONAL_NOTES_CHANNEL_NAME: &str = "dm-you";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("event belongs to another workspace")]
    WrongWorkspace,
    #[error("channel is required for this event")]
    MissingChannel,
    #[error("workspace authorization error: {0}")]
    Authorization(#[from] AuthorizationError),
    #[error("event {event_id} is missing causal parents")]
    MissingParents {
        event_id: EventId,
        missing_parent_ids: Vec<EventId>,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthorizationError {
    #[error("event belongs to another workspace")]
    WrongWorkspace,
    #[error("workspace has no trusted root event")]
    MissingWorkspaceRoot,
    #[error("workspace root already exists")]
    WorkspaceAlreadyCreated,
    #[error("workspace details update must not specify a channel")]
    WorkspaceDetailsChannelContext,
    #[error("workspace has been deleted")]
    WorkspaceDeleted,
    #[error("workspace deletion must not specify a channel")]
    WorkspaceDeletionChannelContext,
    #[error("workspace deletion requires the effective primary owner")]
    WorkspaceDeletionPrimaryOwnerRequired,
    #[error("workspace deletion requires complete rooted event history")]
    WorkspaceDeletionHistoryRequired,
    #[error("device {device_id:?} is already a workspace member")]
    MemberAlreadyExists { device_id: DeviceId },
    #[error("event is missing a channel context")]
    MissingChannelContext,
    #[error("channel {channel_id:?} is not authorized by workspace history")]
    ChannelNotFound { channel_id: ChannelId },
    #[error("channel {channel_id:?} is already defined by workspace history")]
    ChannelAlreadyCreated { channel_id: ChannelId },
    #[error("device {device_id:?} is not authorized for private channel {channel_id:?}")]
    PrivateChannelAccessDenied {
        channel_id: ChannelId,
        device_id: DeviceId,
    },
    #[error("device {device_id:?} cannot add members to channel {channel_id:?}")]
    ChannelMemberGrantDenied {
        channel_id: ChannelId,
        device_id: DeviceId,
    },
    #[error("message {message_id:?} is not authorized by workspace history")]
    MessageNotFound { message_id: MessageId },
    #[error("message {message_id:?} is already defined by workspace history")]
    MessageAlreadyCreated { message_id: MessageId },
    #[error("message {message_id:?} cannot reply to itself")]
    SelfReplyNotAllowed { message_id: MessageId },
    #[error(
        "device {device_id:?} cannot modify message {message_id:?} authored by {author_device_id:?}"
    )]
    MessageMutationDenied {
        message_id: MessageId,
        device_id: DeviceId,
        author_device_id: DeviceId,
    },
    #[error("message {message_id:?} has no trusted author metadata")]
    MessageAuthorUnknown { message_id: MessageId },
    #[error("event channel {actual:?} does not match expected channel {expected:?}")]
    ChannelMismatch {
        expected: ChannelId,
        actual: ChannelId,
    },
    #[error("read marker target event {event_id:?} is not authorized by workspace history")]
    ReadMarkerTargetNotFound { event_id: EventId },
    #[error("join request {request_id:?} is not authorized by workspace history")]
    JoinRequestNotFound { request_id: String },
    #[error("join request {request_id:?} is already defined by workspace history")]
    JoinRequestAlreadyCreated { request_id: String },
    #[error("join request {request_id:?} has already been resolved")]
    JoinRequestAlreadyResolved { request_id: String },
    #[error("invite {invite_id:?} is not authorized by workspace history")]
    InviteNotFound { invite_id: String },
    #[error("invite {invite_id:?} is already defined by workspace history")]
    InviteAlreadyCreated { invite_id: String },
    #[error("invite {invite_id:?} has been revoked")]
    InviteRevoked { invite_id: String },
    #[error("peer invite {invite_id:?} requires verified creation history")]
    PeerInviteHistoryRequired { invite_id: String },
    #[error("peer invite {invite_id:?} has invalid authority or proof")]
    InvalidPeerInvite { invite_id: String },
    #[error("peer invite {invite_id:?} has expired")]
    PeerInviteExpired { invite_id: String },
    #[error("invite {invite_id:?} has already been accepted")]
    InviteAlreadyAccepted { invite_id: String },
    #[error("invite {invite_id:?} has no claims remaining")]
    InviteExhausted { invite_id: String },
    #[error("invite {invite_id:?} is targeted at {expected_device_id:?}, not {actual_device_id:?}")]
    InviteTargetMismatch {
        invite_id: String,
        expected_device_id: DeviceId,
        actual_device_id: DeviceId,
    },
    #[error(
        "invite {invite_id:?} was already claimed by device {invitee_device_id:?} or request {request_id:?}"
    )]
    InviteAlreadyClaimed {
        invite_id: String,
        invitee_device_id: DeviceId,
        request_id: String,
    },
    #[error("device {device_id:?} is not a workspace member")]
    NotAMember { device_id: DeviceId },
    #[error("device {device_id:?} cannot edit person profile {person_id:?}")]
    PersonProfileUpdateDenied {
        person_id: PersonId,
        device_id: DeviceId,
    },
    #[error("device {device_id:?} cannot link device {linked_device_id:?} to a person")]
    PersonDeviceLinkDenied {
        device_id: DeviceId,
        linked_device_id: DeviceId,
    },
    #[error(
        "device {device_id:?} is already linked to person {existing_person_id:?}, not {requested_person_id:?}"
    )]
    PersonDeviceAlreadyLinked {
        device_id: DeviceId,
        existing_person_id: PersonId,
        requested_person_id: PersonId,
    },
    #[error(
        "person {person_id:?} is already linked to device {existing_device_id:?}, not {requested_device_id:?}"
    )]
    PersonAlreadyLinked {
        person_id: PersonId,
        existing_device_id: DeviceId,
        requested_device_id: DeviceId,
    },
    #[error("workspace root device {device_id:?} cannot be removed")]
    WorkspaceRootCannotBeRemoved { device_id: DeviceId },
    #[error("workspace root device {device_id:?} must remain an owner")]
    WorkspaceRootRoleCannotBeChanged { device_id: DeviceId },
    #[error("role {role:?} cannot perform {action}")]
    InsufficientRole {
        role: WorkspaceRole,
        action: &'static str,
    },
    #[error("trust snapshot is invalid for this authorization check")]
    InvalidTrustSnapshot,
    #[error("event {label} is too large ({actual_bytes} bytes, max {max_bytes})")]
    EventPayloadTooLarge {
        label: &'static str,
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("event {label} is required")]
    EventPayloadRequired { label: &'static str },
    #[error("event {field} has invalid identifier characters ({reason})")]
    InvalidIdentifier {
        field: &'static str,
        reason: &'static str,
    },
    #[error("event schema version {version} is invalid")]
    InvalidSchemaVersion { version: u32 },
    #[error("event avatar ID is invalid")]
    InvalidAvatarId,
    #[error("event peer endpoint uses an unsupported P2P route")]
    UnsupportedPeerEndpoint,
    #[error("event peer endpoint transport does not match its route")]
    PeerEndpointTransportMismatch,
    #[error("event replica capability metadata requires a backup peer endpoint")]
    ReplicaCapabilityRequiresBackupPeer,
    #[error("event {label} has too many items ({actual_count}, max {max_count})")]
    EventItemCountTooLarge {
        label: &'static str,
        actual_count: usize,
        max_count: usize,
    },
    #[error("no active threshold governance policy is configured")]
    ThresholdGovernancePolicyMissing,
    #[error("invalid threshold {threshold} for {guardian_count} guardians")]
    ThresholdGovernanceInvalidThreshold {
        threshold: u32,
        guardian_count: usize,
    },
    #[error("duplicate guardian device {device_id:?} in threshold governance policy")]
    ThresholdGovernanceDuplicateGuardian { device_id: DeviceId },
    #[error("invalid threshold governance cryptographic material: {label}")]
    ThresholdGovernanceInvalidCryptographicMaterial { label: &'static str },
    #[error(
        "threshold governance epoch {actual} is invalid or stale (expected {expected_min_or_exact})"
    )]
    ThresholdGovernanceEpochStaleOrInvalid {
        expected_min_or_exact: u64,
        actual: u64,
    },
    #[error("device {device_id:?} is not authorized for this threshold governance action")]
    ThresholdGovernanceUnauthorizedActor { device_id: DeviceId },
    #[error("threshold governance proposal {proposal_id:?} already exists")]
    ThresholdGovernanceProposalAlreadyExists { proposal_id: String },
    #[error("threshold governance proposal {proposal_id:?} was not found")]
    ThresholdGovernanceProposalNotFound { proposal_id: String },
    #[error("threshold governance proposal {proposal_id:?} is already finalized")]
    ThresholdGovernanceProposalAlreadyFinalized { proposal_id: String },
    #[error("threshold governance proposal {proposal_id:?} has expired or has invalid expiry")]
    ThresholdGovernanceProposalExpired { proposal_id: String },
    #[error("threshold governance proposal {proposal_id:?} action does not match creation")]
    ThresholdGovernanceProposalActionMismatch { proposal_id: String },
    #[error(
        "guardian {guardian_device_id:?} already submitted a share for proposal {proposal_id:?}"
    )]
    ThresholdGovernanceDuplicateShare {
        proposal_id: String,
        guardian_device_id: DeviceId,
    },
    #[error("threshold governance proposal {proposal_id:?} has {actual} shares, needs {required}")]
    ThresholdGovernanceInsufficientShares {
        proposal_id: String,
        actual: usize,
        required: u32,
    },
    #[error("threshold governance aggregate signature is invalid for proposal {proposal_id:?}")]
    ThresholdGovernanceInvalidAggregateSignature { proposal_id: String },
}

#[cfg(test)]
mod tests;
