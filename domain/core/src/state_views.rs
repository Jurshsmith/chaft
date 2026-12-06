use std::collections::{BTreeMap, HashMap, HashSet};

use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, DeviceKeyPackageId, EventId, MessageId, PersonId,
    ReplicaStorageClass, SealedPayload, ThresholdGovernanceAction, WorkspaceJoinRequestResolution,
    WorkspaceRole,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelView {
    pub channel_id: ChannelId,
    pub name: String,
    pub topic: String,
    pub archived: bool,
    pub is_private: bool,
    pub member_device_ids: Vec<DeviceId>,
    pub direct_message: bool,
    pub direct_message_participant_device_ids: Vec<DeviceId>,
    pub(crate) personal_notes_owner: Option<DeviceId>,
    pub(crate) direct_message_audience_expanded: bool,
}

impl ChannelView {
    pub fn is_one_to_one_direct_message(&self) -> bool {
        self.direct_message
            && !self.direct_message_audience_expanded
            && self.direct_message_participant_device_ids.len() == 2
            && self.member_device_ids.len() == 2
            && self
                .member_device_ids
                .iter()
                .all(|device| self.direct_message_participant_device_ids.contains(device))
    }

    pub fn is_personal_notes_for(&self, device_id: &DeviceId) -> bool {
        self.personal_notes_owner.as_ref() == Some(device_id)
            && self.member_device_ids.as_slice() == std::slice::from_ref(device_id)
    }

    pub(crate) fn note_device_grant(&mut self, device_id: &DeviceId) {
        // A later removal does not erase that a former member received access.
        if self
            .personal_notes_owner
            .as_ref()
            .is_some_and(|owner| owner != device_id)
        {
            self.personal_notes_owner = None;
        }
        if self.direct_message
            && !self
                .direct_message_participant_device_ids
                .contains(device_id)
        {
            self.direct_message_audience_expanded = true;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    pub message_id: MessageId,
    pub channel_id: ChannelId,
    pub author_event_id: EventId,
    pub edit_event_id: Option<EventId>,
    pub reply_to_message_id: Option<MessageId>,
    pub markdown: String,
    pub sealed_markdown: Option<SealedPayload>,
    pub attachments: Vec<AttachmentRef>,
    pub reactions: BTreeMap<String, u32>,
    reaction_authors: HashMap<String, HashSet<DeviceId>>,
    pub deleted: bool,
}

impl MessageView {
    pub(crate) fn new(
        message_id: MessageId,
        channel_id: ChannelId,
        author_event_id: EventId,
        reply_to_message_id: Option<MessageId>,
        markdown: String,
        sealed_markdown: Option<SealedPayload>,
        attachments: Vec<AttachmentRef>,
    ) -> Self {
        Self {
            message_id,
            channel_id,
            author_event_id,
            edit_event_id: None,
            reply_to_message_id,
            markdown,
            sealed_markdown,
            attachments,
            reactions: BTreeMap::new(),
            reaction_authors: HashMap::new(),
            deleted: false,
        }
    }

    pub(crate) fn add_reaction(&mut self, reaction: &str, author_device_id: &DeviceId) {
        let authors = self
            .reaction_authors
            .entry(reaction.to_owned())
            .or_default();
        if authors.insert(author_device_id.clone()) {
            Self::set_reaction_count(&mut self.reactions, reaction, authors.len());
        }
    }

    pub(crate) fn remove_reaction(&mut self, reaction: &str, author_device_id: &DeviceId) {
        let Some(authors) = self.reaction_authors.get_mut(reaction) else {
            return;
        };
        if !authors.remove(author_device_id) {
            return;
        }
        if authors.is_empty() {
            self.reaction_authors.remove(reaction);
            self.reactions.remove(reaction);
        } else {
            Self::set_reaction_count(&mut self.reactions, reaction, authors.len());
        }
    }

    fn set_reaction_count(reactions: &mut BTreeMap<String, u32>, reaction: &str, count: usize) {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        reactions.insert(reaction.to_owned(), count);
    }

    pub fn reactions_for_device(&self, device_id: &DeviceId) -> Vec<String> {
        self.reactions
            .keys()
            .filter(|reaction| {
                self.reaction_authors
                    .get(*reaction)
                    .is_some_and(|authors| authors.contains(device_id))
            })
            .cloned()
            .collect()
    }

    pub fn reaction_author_device_ids(&self, reaction: &str) -> Vec<DeviceId> {
        let mut authors = self
            .reaction_authors
            .get(reaction)
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        authors.sort_by(|left, right| left.0.cmp(&right.0));
        authors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceProfileView {
    pub device_id: DeviceId,
    pub display_name: String,
    pub avatar_id: String,
    pub updated_event_id: EventId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonProfileView {
    pub person_id: PersonId,
    pub display_name: String,
    pub avatar_id: String,
    pub updated_event_id: EventId,
    pub updated_by_device_id: DeviceId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonDeviceLinkView {
    pub person_id: PersonId,
    pub device_id: DeviceId,
    pub linked_event_id: EventId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceKeyPackageView {
    pub device_id: DeviceId,
    pub key_package_id: DeviceKeyPackageId,
    pub protocol: String,
    pub key_package: Vec<u8>,
    pub published_event_id: EventId,
    pub physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerEndpointView {
    pub device_id: DeviceId,
    pub endpoint_id: String,
    pub endpoint: String,
    pub transport: String,
    pub is_backup_peer: bool,
    pub expires_at_ms: Option<i64>,
    pub replica_storage_class: Option<ReplicaStorageClass>,
    pub replica_retention_hint: Option<String>,
    pub published_event_id: EventId,
    pub physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMemberView {
    pub device_id: DeviceId,
    pub role: WorkspaceRole,
    pub membership_event_id: EventId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceInviteStatus {
    Invited,
    Accepted,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInviteView {
    pub invite_id: String,
    pub invitee_device_id: DeviceId,
    /// Compatibility projection of the event's historical `display_name` field. For legacy
    /// targeted invites this is the intended recipient name; for capability invites it is the
    /// inviter-defined label. Prefer the semantic fields below in new code.
    pub display_name: String,
    /// The intended recipient name carried by legacy, device-targeted invites.
    pub invitee_display_name: Option<String>,
    /// The inviter-defined label carried by claimable capability invites.
    pub invite_label: String,
    pub role: WorkspaceRole,
    pub request_id: Option<String>,
    pub expires_at: String,
    pub approval_policy: String,
    pub sync_expectation: String,
    pub capability_public_key: String,
    pub peer_delegated: bool,
    pub max_claims: u32,
    pub claim_count: u32,
    pub created_event_id: EventId,
    pub created_by_device_id: DeviceId,
    pub created_physical_ms: i64,
    pub status: WorkspaceInviteStatus,
    pub accepted_event_id: Option<EventId>,
    pub accepted_physical_ms: Option<i64>,
    pub resolved_event_id: Option<EventId>,
    pub resolved_by_device_id: Option<DeviceId>,
    pub resolved_physical_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceJoinRequestStatus {
    Waiting,
    Approved,
    Declined,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceJoinRequestView {
    pub request_id: String,
    pub requester_device_id: DeviceId,
    pub display_name: String,
    pub note: String,
    pub source_type: String,
    pub source_invite_id: String,
    pub source_display_name: String,
    pub source_approval_policy: String,
    pub response_peer_endpoint: String,
    pub requested_event_id: EventId,
    pub requested_by_device_id: DeviceId,
    pub requested_physical_ms: i64,
    pub status: WorkspaceJoinRequestStatus,
    pub resolved_event_id: Option<EventId>,
    pub resolved_by_device_id: Option<DeviceId>,
    pub resolved_physical_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquivocationEvidence {
    pub author_device_id: DeviceId,
    pub author_seq: u64,
    pub first_event_id: EventId,
    pub conflicting_event_id: EventId,
}

pub(crate) fn join_request_status_for_resolution(
    resolution: WorkspaceJoinRequestResolution,
) -> WorkspaceJoinRequestStatus {
    match resolution {
        WorkspaceJoinRequestResolution::Approved => WorkspaceJoinRequestStatus::Approved,
        WorkspaceJoinRequestResolution::Declined => WorkspaceJoinRequestStatus::Declined,
        WorkspaceJoinRequestResolution::Revoked => WorkspaceJoinRequestStatus::Revoked,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingHistoryGap {
    pub event_id: EventId,
    pub missing_parent_ids: Vec<EventId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MaterializationReport {
    pub applied_events: Vec<EventId>,
    pub gaps: Vec<MissingHistoryGap>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThresholdGovernancePolicyView {
    pub policy_id: String,
    pub threshold: u32,
    pub guardian_device_ids: Vec<DeviceId>,
    pub group_verifying_key: Vec<u8>,
    pub guardian_public_shares: Vec<Vec<u8>>,
    pub governance_epoch: u64,
    pub configured_event_id: EventId,
    pub configured_by_device_id: DeviceId,
    pub configured_physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThresholdGovernanceProposalView {
    pub proposal_id: String,
    pub action: ThresholdGovernanceAction,
    pub governance_epoch: u64,
    pub expires_at_ms: i64,
    pub created_event_id: EventId,
    pub created_by_device_id: DeviceId,
    pub created_physical_ms: i64,
    pub submitted_guardian_device_ids: Vec<DeviceId>,
    pub finalized: bool,
    pub finalized_event_id: Option<EventId>,
    pub finalized_by_device_id: Option<DeviceId>,
    pub finalized_physical_ms: Option<i64>,
}
