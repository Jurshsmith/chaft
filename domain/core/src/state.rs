use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, HashSet},
};

use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, DeviceKeyPackageId, EventBody, EventId, MessageId,
    PersonId, ReplicaStorageClass, SealedPayload, SignedEvent, WorkspaceAccessPolicy, WorkspaceId,
    WorkspaceInviteResolution, WorkspaceJoinRequestResolution, WorkspaceRole,
    effective_workspace_invite_max_claims,
};

use crate::{AuthorizationError, CoreError, access_index::*, validation::*};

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    pub message_id: MessageId,
    pub channel_id: ChannelId,
    pub author_event_id: EventId,
    pub reply_to_message_id: Option<MessageId>,
    pub markdown: String,
    pub sealed_markdown: Option<SealedPayload>,
    pub attachments: Vec<AttachmentRef>,
    pub reactions: BTreeMap<String, u32>,
    reaction_authors: HashMap<String, HashSet<DeviceId>>,
    pub deleted: bool,
}

impl MessageView {
    fn new(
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
            reply_to_message_id,
            markdown,
            sealed_markdown,
            attachments,
            reactions: BTreeMap::new(),
            reaction_authors: HashMap::new(),
            deleted: false,
        }
    }

    fn add_reaction(&mut self, reaction: &str, author_device_id: &DeviceId) {
        let authors = self
            .reaction_authors
            .entry(reaction.to_owned())
            .or_default();
        if authors.insert(author_device_id.clone()) {
            Self::set_reaction_count(&mut self.reactions, reaction, authors.len());
        }
    }

    fn remove_reaction(&mut self, reaction: &str, author_device_id: &DeviceId) {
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

pub(crate) fn join_request_status_for_resolution(
    resolution: WorkspaceJoinRequestResolution,
) -> WorkspaceJoinRequestStatus {
    match resolution {
        WorkspaceJoinRequestResolution::Approved => WorkspaceJoinRequestStatus::Approved,
        WorkspaceJoinRequestResolution::Declined => WorkspaceJoinRequestStatus::Declined,
        WorkspaceJoinRequestResolution::Revoked => WorkspaceJoinRequestStatus::Revoked,
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub workspace_id: WorkspaceId,
    pub name: Option<String>,
    pub access_policy: WorkspaceAccessPolicy,
    pub channels: HashMap<ChannelId, ChannelView>,
    pub messages: HashMap<MessageId, MessageView>,
    pub members: HashMap<DeviceId, WorkspaceMemberView>,
    pub profiles: HashMap<DeviceId, DeviceProfileView>,
    pub person_profiles: HashMap<PersonId, PersonProfileView>,
    pub person_device_links: HashMap<DeviceId, PersonDeviceLinkView>,
    pub key_packages: HashMap<DeviceKeyPackageId, DeviceKeyPackageView>,
    pub peer_endpoints: HashMap<(DeviceId, String), PeerEndpointView>,
    pub invites: HashMap<String, WorkspaceInviteView>,
    pub join_requests: HashMap<String, WorkspaceJoinRequestView>,
    pub read_markers: HashMap<DeviceId, HashMap<ChannelId, EventId>>,
    pub applied_events: Vec<EventId>,
    applied_event_ids: HashSet<EventId>,
    access_index: WorkspaceAccessIndex,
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

impl WorkspaceState {
    pub fn new(workspace_id: WorkspaceId) -> Self {
        Self {
            workspace_id: workspace_id.clone(),
            name: None,
            access_policy: WorkspaceAccessPolicy::InviteOnly,
            channels: HashMap::new(),
            messages: HashMap::new(),
            members: HashMap::new(),
            profiles: HashMap::new(),
            person_profiles: HashMap::new(),
            person_device_links: HashMap::new(),
            key_packages: HashMap::new(),
            peer_endpoints: HashMap::new(),
            invites: HashMap::new(),
            join_requests: HashMap::new(),
            read_markers: HashMap::new(),
            applied_events: Vec::new(),
            applied_event_ids: HashSet::new(),
            access_index: WorkspaceAccessIndex::new(workspace_id),
        }
    }

    pub fn apply(&mut self, signed: &SignedEvent) -> Result<(), CoreError> {
        validate_signed_event_ids(signed)?;
        if signed.event.workspace_id != self.workspace_id {
            return Err(CoreError::WrongWorkspace);
        }
        let missing_parent_ids = self.missing_parent_ids(signed)?;
        if !missing_parent_ids.is_empty() {
            return Err(CoreError::MissingParents {
                event_id: signed.event_id.clone(),
                missing_parent_ids,
            });
        }

        self.apply_ready_event(signed)
    }

    pub fn apply_batch(
        &mut self,
        events: &[SignedEvent],
    ) -> Result<MaterializationReport, CoreError> {
        for event in events {
            validate_signed_event_ids(event)?;
            if event.event.workspace_id != self.workspace_id {
                return Err(CoreError::WrongWorkspace);
            }
        }

        let mut report = MaterializationReport::default();
        // A channel ID is an immutable identity, not a last-write-wins key. If a
        // replica presents more than one distinct creation event for the same
        // ID, materializing whichever row happened to arrive first would make
        // private/public access depend on storage order. Fail closed by keeping
        // every colliding definition (and therefore its descendants) pending.
        let mut channel_creation_event_ids = HashMap::<ChannelId, EventId>::new();
        let mut conflicting_channel_ids = HashSet::<ChannelId>::new();
        for event in events {
            let channel_id = match &event.event.body {
                EventBody::ChannelCreated { channel_id, .. }
                | EventBody::DirectMessageChannelCreated { channel_id, .. } => channel_id,
                _ => continue,
            };
            if let Some(existing_event_id) = channel_creation_event_ids.get(channel_id) {
                if existing_event_id != &event.event_id {
                    conflicting_channel_ids.insert(channel_id.clone());
                }
            } else {
                channel_creation_event_ids.insert(channel_id.clone(), event.event_id.clone());
            }
        }
        let channel_definition_conflicts = events
            .iter()
            .map(|event| match &event.event.body {
                EventBody::ChannelCreated { channel_id, .. }
                | EventBody::DirectMessageChannelCreated { channel_id, .. } => {
                    conflicting_channel_ids.contains(channel_id)
                }
                _ => false,
            })
            .collect::<Vec<_>>();
        // Index causal dependencies once. The heap is ordered by stable-pass round and original
        // input position, so ready events keep the legacy deterministic order without repeatedly
        // scanning every pending event and every applied event ID. Authorization-dependent
        // retries remain pass-based below because their readiness is semantic rather than causal.
        let candidate_event_ids = events
            .iter()
            .map(|event| &event.event_id)
            .collect::<HashSet<_>>();
        let mut pending = vec![true; events.len()];
        let mut missing_parent_counts = vec![0_usize; events.len()];
        let mut earliest_ready_rounds = vec![0_usize; events.len()];
        let mut waiting_by_parent = HashMap::<&EventId, Vec<usize>>::new();
        let mut initially_ready_events = Vec::with_capacity(events.len());
        let mut unique_parent_ids = HashSet::<&EventId>::new();

        for (event_index, event) in events.iter().enumerate() {
            unique_parent_ids.clear();
            for parent_id in &event.event.parents {
                if !unique_parent_ids.insert(parent_id)
                    || self.applied_event_ids.contains(parent_id)
                {
                    continue;
                }
                missing_parent_counts[event_index] += 1;
                if candidate_event_ids.contains(parent_id) {
                    waiting_by_parent
                        .entry(parent_id)
                        .or_default()
                        .push(event_index);
                }
            }
            if missing_parent_counts[event_index] == 0 && !channel_definition_conflicts[event_index]
            {
                initially_ready_events.push(event_index);
            }
        }

        // Initial and authorization-deferred events are already in stable input order, so scan
        // them linearly. Only events newly unblocked by a parent need a heap for ordered merging.
        // This keeps a no-progress pass O(N), even when unrelated events contain history gaps.
        let mut stable_ready_events = initially_ready_events;
        let mut dynamically_ready_events = BinaryHeap::<Reverse<usize>>::new();
        let mut next_round_ready_events = BinaryHeap::<Reverse<usize>>::new();
        let mut authorization_deferred = Vec::<usize>::new();
        let mut current_round = 0_usize;
        loop {
            let mut progressed = false;
            authorization_deferred.clear();
            let mut stable_ready_index = 0_usize;

            loop {
                let stable_event_index = stable_ready_events.get(stable_ready_index).copied();
                let dynamic_event_index = dynamically_ready_events
                    .peek()
                    .map(|Reverse(event_index)| *event_index);
                let event_index = match (stable_event_index, dynamic_event_index) {
                    (Some(stable), Some(dynamic)) if stable <= dynamic => {
                        stable_ready_index += 1;
                        stable
                    }
                    (Some(_), Some(_)) | (None, Some(_)) => {
                        dynamically_ready_events
                            .pop()
                            .expect("peeked dynamic ready event")
                            .0
                    }
                    (Some(stable), None) => {
                        stable_ready_index += 1;
                        stable
                    }
                    (None, None) => break,
                };
                if !pending[event_index] {
                    continue;
                }

                let event = &events[event_index];
                let event_id = &event.event_id;
                if self.applied_event_ids.contains(event_id) {
                    pending[event_index] = false;
                    continue;
                }
                match self.apply_ready_event(event) {
                    Ok(()) => {
                        pending[event_index] = false;
                        report.applied_events.push(event.event_id.clone());
                        progressed = true;

                        if let Some(waiting_events) = waiting_by_parent.remove(event_id) {
                            for waiting_event_index in waiting_events {
                                missing_parent_counts[waiting_event_index] -= 1;

                                // Match the previous stable-pass ordering: a child later in
                                // the input can run in this pass, while a child whose slot was
                                // already visited waits for the next pass.
                                let ready_round =
                                    current_round + usize::from(event_index >= waiting_event_index);
                                earliest_ready_rounds[waiting_event_index] =
                                    earliest_ready_rounds[waiting_event_index].max(ready_round);

                                if missing_parent_counts[waiting_event_index] == 0
                                    && !channel_definition_conflicts[waiting_event_index]
                                {
                                    if earliest_ready_rounds[waiting_event_index] == current_round {
                                        dynamically_ready_events.push(Reverse(waiting_event_index));
                                    } else {
                                        next_round_ready_events.push(Reverse(waiting_event_index));
                                    }
                                }
                            }
                        }
                    }
                    Err(CoreError::Authorization(
                        error @ (AuthorizationError::EventPayloadTooLarge { .. }
                        | AuthorizationError::EventPayloadRequired { .. }
                        | AuthorizationError::EventItemCountTooLarge { .. }
                        | AuthorizationError::UnsupportedPeerEndpoint
                        | AuthorizationError::PeerEndpointTransportMismatch
                        | AuthorizationError::ReplicaCapabilityRequiresBackupPeer),
                    )) => return Err(CoreError::Authorization(error)),
                    Err(CoreError::Authorization(_)) => {
                        authorization_deferred.push(event_index);
                    }
                    Err(error) => return Err(error),
                }
            }

            if !progressed {
                break;
            }
            stable_ready_events.clear();
            std::mem::swap(&mut stable_ready_events, &mut authorization_deferred);
            std::mem::swap(&mut dynamically_ready_events, &mut next_round_ready_events);
            if stable_ready_events.is_empty() && dynamically_ready_events.is_empty() {
                break;
            }
            current_round += 1;
        }

        for (event_index, event) in events.iter().enumerate() {
            if !pending[event_index] {
                continue;
            }
            report.gaps.push(MissingHistoryGap {
                event_id: event.event_id.clone(),
                missing_parent_ids: event
                    .event
                    .parents
                    .iter()
                    .filter(|parent_id| !self.applied_event_ids.contains(parent_id))
                    .cloned()
                    .collect(),
            });
        }

        Ok(report)
    }

    pub fn missing_parent_ids(&self, signed: &SignedEvent) -> Result<Vec<EventId>, CoreError> {
        validate_signed_event_ids(signed)?;
        if signed.event.workspace_id != self.workspace_id {
            return Err(CoreError::WrongWorkspace);
        }
        Ok(signed
            .event
            .parents
            .iter()
            .filter(|parent_id| !self.has_applied_event(parent_id))
            .cloned()
            .collect())
    }

    fn has_applied_event(&self, event_id: &EventId) -> bool {
        self.applied_event_ids.contains(event_id)
    }

    pub fn channel_accessible_to(&self, channel_id: &ChannelId, device_id: &DeviceId) -> bool {
        self.access_index
            .channel_accessible_to(channel_id, device_id)
    }

    fn approve_join_request_from_invite(
        &mut self,
        request_id: &str,
        invitee_device_id: &DeviceId,
        resolved_event_id: EventId,
        resolved_by_device_id: DeviceId,
        resolved_physical_ms: i64,
    ) {
        if let Some(request) = self.join_requests.get_mut(request_id)
            && request.requester_device_id == *invitee_device_id
            && request.status == WorkspaceJoinRequestStatus::Waiting
        {
            request.status = WorkspaceJoinRequestStatus::Approved;
            request.resolved_event_id = Some(resolved_event_id);
            request.resolved_by_device_id = Some(resolved_by_device_id);
            request.resolved_physical_ms = Some(resolved_physical_ms);
        }
    }

    pub(crate) fn apply_ready_event(&mut self, signed: &SignedEvent) -> Result<(), CoreError> {
        if signed.event.workspace_id != self.workspace_id {
            return Err(CoreError::WrongWorkspace);
        }
        self.access_index.authorize_and_apply(signed)?;
        self.mark_invites_accepted_by_event(signed);

        match &signed.event.body {
            EventBody::WorkspaceCreated { name } => {
                self.name = Some(name.clone());
                let device_id = signed.event.author_device_id.clone();
                self.members.insert(
                    device_id.clone(),
                    WorkspaceMemberView {
                        device_id,
                        role: WorkspaceRole::Owner,
                        membership_event_id: signed.event_id.clone(),
                    },
                );
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                self.members.insert(
                    invitee_device_id.clone(),
                    WorkspaceMemberView {
                        device_id: invitee_device_id.clone(),
                        role: *role,
                        membership_event_id: signed.event_id.clone(),
                    },
                );
                for request in self.join_requests.values_mut() {
                    if request.requester_device_id == *invitee_device_id
                        && request.status == WorkspaceJoinRequestStatus::Waiting
                    {
                        request.status = WorkspaceJoinRequestStatus::Approved;
                        request.resolved_event_id = Some(signed.event_id.clone());
                        request.resolved_by_device_id = Some(signed.event.author_device_id.clone());
                        request.resolved_physical_ms = Some(signed.event.timestamp.physical_ms);
                    }
                }
            }
            EventBody::MemberRoleUpdated {
                member_device_id,
                role,
            } => {
                if let Some(member) = self.members.get_mut(member_device_id) {
                    member.role = *role;
                    member.membership_event_id = signed.event_id.clone();
                }
            }
            EventBody::WorkspaceAccessPolicyUpdated { policy } => {
                self.access_policy = *policy;
            }
            EventBody::WorkspaceInviteRecorded {
                invite_id,
                invitee_device_id,
                display_name,
                role,
                request_id,
                expires_at,
                approval_policy,
                sync_expectation,
            } => {
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteView {
                        invite_id: invite_id.clone(),
                        invitee_device_id: invitee_device_id.clone(),
                        display_name: display_name.clone(),
                        invitee_display_name: (!display_name.trim().is_empty())
                            .then(|| display_name.clone()),
                        invite_label: String::new(),
                        role: *role,
                        request_id: request_id.clone(),
                        expires_at: expires_at.clone(),
                        approval_policy: approval_policy.clone(),
                        sync_expectation: sync_expectation.clone(),
                        capability_public_key: String::new(),
                        max_claims: 1,
                        claim_count: 0,
                        created_event_id: signed.event_id.clone(),
                        created_by_device_id: signed.event.author_device_id.clone(),
                        created_physical_ms: signed.event.timestamp.physical_ms,
                        status: WorkspaceInviteStatus::Invited,
                        accepted_event_id: None,
                        accepted_physical_ms: None,
                        resolved_event_id: None,
                        resolved_by_device_id: None,
                        resolved_physical_ms: None,
                    },
                );
                if let Some(request_id) = request_id {
                    self.approve_join_request_from_invite(
                        request_id,
                        invitee_device_id,
                        signed.event_id.clone(),
                        signed.event.author_device_id.clone(),
                        signed.event.timestamp.physical_ms,
                    );
                }
            }
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id,
                display_name,
                role,
                expires_at,
                capability_public_key,
                sync_expectation,
                max_claims,
            } => {
                let max_claims = effective_workspace_invite_max_claims(*max_claims);
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteView {
                        invite_id: invite_id.clone(),
                        invitee_device_id: DeviceId(String::new()),
                        display_name: display_name.clone(),
                        invitee_display_name: None,
                        invite_label: display_name.clone(),
                        role: *role,
                        request_id: None,
                        expires_at: expires_at.clone(),
                        approval_policy: "preapproved".to_owned(),
                        sync_expectation: sync_expectation.clone(),
                        capability_public_key: capability_public_key.clone(),
                        max_claims,
                        claim_count: 0,
                        created_event_id: signed.event_id.clone(),
                        created_by_device_id: signed.event.author_device_id.clone(),
                        created_physical_ms: signed.event.timestamp.physical_ms,
                        status: WorkspaceInviteStatus::Invited,
                        accepted_event_id: None,
                        accepted_physical_ms: None,
                        resolved_event_id: None,
                        resolved_by_device_id: None,
                        resolved_physical_ms: None,
                    },
                );
            }
            EventBody::WorkspaceInviteClaimed {
                invite_id,
                invitee_device_id,
                request_id,
            } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    invite.invitee_device_id = invitee_device_id.clone();
                    invite.request_id = Some(request_id.clone());
                    invite.claim_count = invite.claim_count.saturating_add(1);
                    if invite.claim_count >= invite.max_claims {
                        invite.status = WorkspaceInviteStatus::Accepted;
                        invite.accepted_event_id = Some(signed.event_id.clone());
                        invite.accepted_physical_ms = Some(signed.event.timestamp.physical_ms);
                        invite.resolved_event_id = Some(signed.event_id.clone());
                        invite.resolved_by_device_id = Some(signed.event.author_device_id.clone());
                        invite.resolved_physical_ms = Some(signed.event.timestamp.physical_ms);
                    }
                }
                self.approve_join_request_from_invite(
                    request_id,
                    invitee_device_id,
                    signed.event_id.clone(),
                    signed.event.author_device_id.clone(),
                    signed.event.timestamp.physical_ms,
                );
            }
            EventBody::WorkspaceInviteResolved {
                invite_id,
                resolution,
            } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    match resolution {
                        WorkspaceInviteResolution::Revoked => {
                            invite.status = WorkspaceInviteStatus::Revoked;
                        }
                    }
                    invite.resolved_event_id = Some(signed.event_id.clone());
                    invite.resolved_by_device_id = Some(signed.event.author_device_id.clone());
                    invite.resolved_physical_ms = Some(signed.event.timestamp.physical_ms);
                }
            }
            EventBody::WorkspaceJoinRequestRecorded {
                request_id,
                requester_device_id,
                display_name,
                note,
                source_type,
                source_invite_id,
                source_display_name,
                source_approval_policy,
                response_peer_endpoint,
            } => {
                let existing_member = self.members.get(requester_device_id);
                let existing_invite = self
                    .invites
                    .values()
                    .find(|invite| {
                        invite.request_id.as_deref() == Some(request_id.as_str())
                            && invite.invitee_device_id == *requester_device_id
                    })
                    .map(|invite| {
                        (
                            invite.created_event_id.clone(),
                            invite.created_by_device_id.clone(),
                            invite.created_physical_ms,
                        )
                    });
                let status = if existing_member.is_some() || existing_invite.is_some() {
                    WorkspaceJoinRequestStatus::Approved
                } else {
                    WorkspaceJoinRequestStatus::Waiting
                };
                self.join_requests.insert(
                    request_id.clone(),
                    WorkspaceJoinRequestView {
                        request_id: request_id.clone(),
                        requester_device_id: requester_device_id.clone(),
                        display_name: display_name.clone(),
                        note: note.clone(),
                        source_type: source_type.clone(),
                        source_invite_id: source_invite_id.clone(),
                        source_display_name: source_display_name.clone(),
                        source_approval_policy: source_approval_policy.clone(),
                        response_peer_endpoint: response_peer_endpoint.clone(),
                        requested_event_id: signed.event_id.clone(),
                        requested_by_device_id: signed.event.author_device_id.clone(),
                        requested_physical_ms: signed.event.timestamp.physical_ms,
                        status,
                        resolved_event_id: existing_member
                            .map(|member| member.membership_event_id.clone())
                            .or_else(|| {
                                existing_invite
                                    .as_ref()
                                    .map(|(event_id, _, _)| event_id.clone())
                            }),
                        resolved_by_device_id: existing_invite
                            .as_ref()
                            .map(|(_, device_id, _)| device_id.clone()),
                        resolved_physical_ms: existing_invite
                            .as_ref()
                            .map(|(_, _, physical_ms)| *physical_ms),
                    },
                );
            }
            EventBody::WorkspaceJoinRequestResolved {
                request_id,
                resolution,
            } => {
                if let Some(request) = self.join_requests.get_mut(request_id) {
                    request.status = join_request_status_for_resolution(*resolution);
                    request.resolved_event_id = Some(signed.event_id.clone());
                    request.resolved_by_device_id = Some(signed.event.author_device_id.clone());
                    request.resolved_physical_ms = Some(signed.event.timestamp.physical_ms);
                }
            }
            EventBody::MemberRemoved { removed_device_id } => {
                self.members.remove(removed_device_id);
                self.person_device_links.remove(removed_device_id);
                for channel in self.channels.values_mut() {
                    channel
                        .member_device_ids
                        .retain(|device_id| device_id != removed_device_id);
                }
            }
            EventBody::ChannelCreated {
                channel_id,
                name,
                is_private,
            } => {
                let member_device_ids = if *is_private {
                    vec![signed.event.author_device_id.clone()]
                } else {
                    Vec::new()
                };
                self.channels.insert(
                    channel_id.clone(),
                    ChannelView {
                        channel_id: channel_id.clone(),
                        name: name.clone(),
                        topic: String::new(),
                        archived: false,
                        is_private: *is_private,
                        member_device_ids,
                        direct_message: false,
                        direct_message_participant_device_ids: Vec::new(),
                    },
                );
            }
            EventBody::DirectMessageChannelCreated {
                channel_id,
                name,
                participant_device_ids,
            } => {
                let mut member_device_ids = participant_device_ids.clone();
                if !member_device_ids.contains(&signed.event.author_device_id) {
                    member_device_ids.push(signed.event.author_device_id.clone());
                }
                member_device_ids.sort_by(|left, right| left.0.cmp(&right.0));
                member_device_ids.dedup();
                self.channels.insert(
                    channel_id.clone(),
                    ChannelView {
                        channel_id: channel_id.clone(),
                        name: name.clone(),
                        topic: String::new(),
                        archived: false,
                        is_private: true,
                        member_device_ids,
                        direct_message: true,
                        direct_message_participant_device_ids: participant_device_ids.clone(),
                    },
                );
            }
            EventBody::ChannelDetailsUpdated {
                channel_id,
                name,
                topic,
                archived,
            } => {
                if let Some(channel) = self.channels.get_mut(channel_id) {
                    if let Some(name) = name {
                        channel.name.clone_from(name);
                    }
                    if let Some(topic) = topic {
                        channel.topic.clone_from(topic);
                    }
                    if let Some(archived) = archived {
                        channel.archived = *archived;
                    }
                }
            }
            EventBody::DeviceProfileUpdated {
                display_name,
                avatar_id,
            } => {
                let device_id = signed.event.author_device_id.clone();
                let avatar_id = if avatar_id.trim().is_empty() {
                    self.profiles
                        .get(&device_id)
                        .map(|profile| profile.avatar_id.clone())
                        .unwrap_or_default()
                } else {
                    avatar_id.clone()
                };
                self.profiles.insert(
                    device_id.clone(),
                    DeviceProfileView {
                        device_id,
                        display_name: display_name.clone(),
                        avatar_id,
                        updated_event_id: signed.event_id.clone(),
                    },
                );
            }
            EventBody::PersonDeviceLinked {
                person_id,
                device_id,
            } => {
                self.person_device_links.insert(
                    device_id.clone(),
                    PersonDeviceLinkView {
                        person_id: person_id.clone(),
                        device_id: device_id.clone(),
                        linked_event_id: signed.event_id.clone(),
                    },
                );
            }
            EventBody::PersonProfileUpdated {
                person_id,
                display_name,
                avatar_id,
            } => {
                let avatar_id = if avatar_id.trim().is_empty() {
                    self.person_profiles
                        .get(person_id)
                        .map(|profile| profile.avatar_id.clone())
                        .unwrap_or_default()
                } else {
                    avatar_id.clone()
                };
                self.person_profiles.insert(
                    person_id.clone(),
                    PersonProfileView {
                        person_id: person_id.clone(),
                        display_name: display_name.clone(),
                        avatar_id,
                        updated_event_id: signed.event_id.clone(),
                        updated_by_device_id: signed.event.author_device_id.clone(),
                    },
                );
            }
            EventBody::DeviceKeyPackagePublished {
                key_package_id,
                protocol,
                key_package,
            } => {
                self.key_packages.insert(
                    key_package_id.clone(),
                    DeviceKeyPackageView {
                        device_id: signed.event.author_device_id.clone(),
                        key_package_id: key_package_id.clone(),
                        protocol: protocol.clone(),
                        key_package: key_package.clone(),
                        published_event_id: signed.event_id.clone(),
                        physical_ms: signed.event.timestamp.physical_ms,
                    },
                );
            }
            EventBody::PeerEndpointPublished {
                endpoint_id,
                endpoint,
                transport,
                is_backup_peer,
                expires_at_ms,
                replica_storage_class,
                replica_retention_hint,
            } => {
                let device_id = signed.event.author_device_id.clone();
                self.peer_endpoints.insert(
                    (device_id.clone(), endpoint_id.clone()),
                    PeerEndpointView {
                        device_id,
                        endpoint_id: endpoint_id.clone(),
                        endpoint: endpoint.clone(),
                        transport: transport.clone(),
                        is_backup_peer: *is_backup_peer,
                        expires_at_ms: *expires_at_ms,
                        replica_storage_class: *replica_storage_class,
                        replica_retention_hint: replica_retention_hint.clone(),
                        published_event_id: signed.event_id.clone(),
                        physical_ms: signed.event.timestamp.physical_ms,
                    },
                );
            }
            EventBody::OpenMlsWorkspaceGroupMemberAdded { .. } => {}
            EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. } => {}
            EventBody::OpenMlsChannelGroupMemberAdded { .. } => {}
            EventBody::OpenMlsChannelGroupMemberRemoved { .. } => {}
            EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {}
            EventBody::OpenMlsChannelGroupSelfUpdated { .. } => {}
            EventBody::ContentKeyEpochPublished { .. } => {}
            EventBody::MessageCreated {
                message_id,
                markdown,
                attachments,
            } => {
                let channel_id = signed
                    .event
                    .channel_id
                    .clone()
                    .ok_or(CoreError::MissingChannel)?;
                self.messages.insert(
                    message_id.clone(),
                    MessageView::new(
                        message_id.clone(),
                        channel_id,
                        signed.event_id.clone(),
                        None,
                        markdown.clone(),
                        None,
                        attachments.clone(),
                    ),
                );
            }
            EventBody::MessageReplyCreated {
                message_id,
                reply_to_message_id,
                markdown,
                attachments,
            } => {
                let channel_id = signed
                    .event
                    .channel_id
                    .clone()
                    .ok_or(CoreError::MissingChannel)?;
                self.messages.insert(
                    message_id.clone(),
                    MessageView::new(
                        message_id.clone(),
                        channel_id,
                        signed.event_id.clone(),
                        Some(reply_to_message_id.clone()),
                        markdown.clone(),
                        None,
                        attachments.clone(),
                    ),
                );
            }
            EventBody::MessageCreatedEncrypted {
                message_id,
                sealed_markdown,
                attachments,
            } => {
                let channel_id = signed
                    .event
                    .channel_id
                    .clone()
                    .ok_or(CoreError::MissingChannel)?;
                self.messages.insert(
                    message_id.clone(),
                    MessageView::new(
                        message_id.clone(),
                        channel_id,
                        signed.event_id.clone(),
                        None,
                        String::new(),
                        Some(sealed_markdown.clone()),
                        attachments.clone(),
                    ),
                );
            }
            EventBody::MessageReplyCreatedEncrypted {
                message_id,
                reply_to_message_id,
                sealed_markdown,
                attachments,
            } => {
                let channel_id = signed
                    .event
                    .channel_id
                    .clone()
                    .ok_or(CoreError::MissingChannel)?;
                self.messages.insert(
                    message_id.clone(),
                    MessageView::new(
                        message_id.clone(),
                        channel_id,
                        signed.event_id.clone(),
                        Some(reply_to_message_id.clone()),
                        String::new(),
                        Some(sealed_markdown.clone()),
                        attachments.clone(),
                    ),
                );
            }
            EventBody::MessageEdited {
                message_id,
                markdown,
            } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.markdown = markdown.clone();
                    message.sealed_markdown = None;
                }
            }
            EventBody::MessageEditedEncrypted {
                message_id,
                sealed_markdown,
            } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.markdown.clear();
                    message.sealed_markdown = Some(sealed_markdown.clone());
                }
            }
            EventBody::MessageDeleted { message_id } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.deleted = true;
                }
            }
            EventBody::ReactionAdded {
                message_id,
                reaction,
            } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.add_reaction(reaction, &signed.event.author_device_id);
                }
            }
            EventBody::ReactionRemoved {
                message_id,
                reaction,
            } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.remove_reaction(reaction, &signed.event.author_device_id);
                }
            }
            EventBody::ReadMarkerUpdated {
                channel_id,
                event_id,
            } => {
                self.read_markers
                    .entry(signed.event.author_device_id.clone())
                    .or_default()
                    .insert(channel_id.clone(), event_id.clone());
            }
            EventBody::ChannelMemberAdded {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = self.channels.get_mut(channel_id)
                    && !channel.member_device_ids.contains(member_device_id)
                {
                    channel.member_device_ids.push(member_device_id.clone());
                    channel
                        .member_device_ids
                        .sort_by(|left, right| left.0.cmp(&right.0));
                }
            }
            EventBody::ChannelMemberRemoved {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = self.channels.get_mut(channel_id) {
                    channel
                        .member_device_ids
                        .retain(|device_id| device_id != member_device_id);
                }
            }
        }

        self.applied_events.push(signed.event_id.clone());
        self.applied_event_ids.insert(signed.event_id.clone());
        Ok(())
    }

    fn mark_invites_accepted_by_event(&mut self, signed: &SignedEvent) {
        if matches!(
            signed.event.body,
            EventBody::WorkspaceInviteRecorded { .. }
                | EventBody::WorkspaceInviteCapabilityCreated { .. }
                | EventBody::WorkspaceInviteClaimed { .. }
                | EventBody::WorkspaceInviteResolved { .. }
        ) {
            return;
        }
        for invite in self.invites.values_mut() {
            if invite.invitee_device_id == signed.event.author_device_id
                && invite.status == WorkspaceInviteStatus::Invited
                && invite.capability_public_key.is_empty()
            {
                invite.status = WorkspaceInviteStatus::Accepted;
                invite.claim_count = invite.max_claims;
                invite.accepted_event_id = Some(signed.event_id.clone());
                invite.accepted_physical_ms = Some(signed.event.timestamp.physical_ms);
            }
        }
    }
}
