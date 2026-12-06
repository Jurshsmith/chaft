use std::collections::{HashMap, HashSet};

use chaft_types::{
    ChannelId, DeviceId, DeviceKeyPackageId, EventBody, EventId, MessageId, PersonId, SignedEvent,
    ThresholdGovernanceAction, WorkspaceAccessPolicy, WorkspaceId, WorkspaceInviteResolution,
    WorkspaceRole, effective_workspace_invite_max_claims,
};

use crate::{
    CoreError, PERSONAL_NOTES_CHANNEL_NAME,
    access_index::WorkspaceAccessIndex,
    bec::{analyze_authorized_channel_conflicts, bec_materialize, canonicalize_candidates},
    state_views::{
        ChannelView, DeviceKeyPackageView, DeviceProfileView, EquivocationEvidence,
        MaterializationReport, MessageView, MissingHistoryGap, PeerEndpointView,
        PersonDeviceLinkView, PersonProfileView, ThresholdGovernancePolicyView,
        ThresholdGovernanceProposalView, WorkspaceInviteStatus, WorkspaceInviteView,
        WorkspaceJoinRequestStatus, WorkspaceJoinRequestView, WorkspaceMemberView,
        join_request_status_for_resolution,
    },
    validation::validate_signed_event_ids,
};

/// Returns the tombstone and its causal history from a materialized, topological stream.
pub fn workspace_deletion_history<'a>(
    events: impl DoubleEndedIterator<Item = &'a SignedEvent>,
) -> Option<HashSet<EventId>> {
    let mut events = events.rev();
    let tombstone =
        events.find(|event| matches!(event.event.body, EventBody::WorkspaceDeleted {}))?;
    let mut required = HashSet::from([tombstone.event_id.clone()]);
    required.extend(tombstone.event.parents.iter().cloned());
    for event in events {
        if required.contains(&event.event_id) {
            required.extend(event.event.parents.iter().cloned());
        }
    }
    Some(required)
}

#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub workspace_id: WorkspaceId,
    pub name: Option<String>,
    pub deleted: bool,
    pub deleted_event_id: Option<EventId>,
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
    pub threshold_governance_epoch: u64,
    pub threshold_governance_policy: Option<ThresholdGovernancePolicyView>,
    pub threshold_governance_proposals: HashMap<String, ThresholdGovernanceProposalView>,
    pub threshold_recovery_keys: HashMap<DeviceId, Vec<u8>>,
    pub applied_events: Vec<EventId>,
    pub equivocations: Vec<EquivocationEvidence>,
    pub equivocating_authors: HashSet<DeviceId>,
    applied_event_ids: HashSet<EventId>,
    author_seq_index: HashMap<(DeviceId, u64), EventId>,
    author_prev_by_seq: HashMap<(DeviceId, u64), Option<EventId>>,
    last_author_seq: HashMap<DeviceId, (u64, EventId)>,
    approved_invite_request_pairs: HashMap<(DeviceId, String), (EventId, DeviceId, i64)>,
    access_index: WorkspaceAccessIndex,
}

impl WorkspaceState {
    pub fn new(workspace_id: WorkspaceId) -> Self {
        Self {
            workspace_id: workspace_id.clone(),
            name: None,
            deleted: false,
            deleted_event_id: None,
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
            threshold_governance_epoch: 0,
            threshold_governance_policy: None,
            threshold_governance_proposals: HashMap::new(),
            threshold_recovery_keys: HashMap::new(),
            applied_events: Vec::new(),
            equivocations: Vec::new(),
            equivocating_authors: HashSet::new(),
            applied_event_ids: HashSet::new(),
            author_seq_index: HashMap::new(),
            author_prev_by_seq: HashMap::new(),
            last_author_seq: HashMap::new(),
            approved_invite_request_pairs: HashMap::new(),
            access_index: WorkspaceAccessIndex::new(workspace_id),
        }
    }

    pub fn access_index(&self) -> &WorkspaceAccessIndex {
        &self.access_index
    }

    pub fn is_author_equivocating(&self, device_id: &DeviceId) -> bool {
        self.equivocating_authors.contains(device_id)
    }

    pub fn last_author_seq_for(&self, device_id: &DeviceId) -> Option<(u64, &EventId)> {
        self.last_author_seq
            .get(device_id)
            .map(|(seq, event_id)| (*seq, event_id))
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

        self.apply_ready_event(signed)?;
        self.record_author_sequence(signed);
        Ok(())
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

        let candidates = canonicalize_candidates(events);
        let already_applied = self.applied_event_ids.clone();
        let conflict_analysis = analyze_authorized_channel_conflicts(
            &self.access_index,
            &candidates,
            &already_applied,
        )?;
        let output = bec_materialize(
            self,
            &candidates,
            &already_applied,
            &conflict_analysis.is_conflicting_definition,
            |state, device_id| state.access_index.role_for(device_id),
            |state, event| state.apply_ready_event(event),
        )?;

        let mut seq_ordered = candidates.clone();
        seq_ordered.sort_by(|left, right| {
            (
                &left.event.author_device_id.0,
                left.event.author_seq,
                &left.event_id,
            )
                .cmp(&(
                    &right.event.author_device_id.0,
                    right.event.author_seq,
                    &right.event_id,
                ))
        });
        for event in seq_ordered {
            self.record_author_sequence(event);
        }

        let mut gaps = Vec::new();
        for (cand_idx, event) in candidates.iter().enumerate() {
            if !output.pending[cand_idx] {
                continue;
            }
            gaps.push(MissingHistoryGap {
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
        gaps.sort_by(|left, right| left.event_id.cmp(&right.event_id));

        Ok(MaterializationReport {
            applied_events: output.applied_events,
            gaps,
        })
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

    fn push_equivocation(&mut self, evidence: EquivocationEvidence) {
        self.equivocating_authors
            .insert(evidence.author_device_id.clone());
        if !self.equivocations.contains(&evidence) {
            self.equivocations.push(evidence);
            self.equivocations.sort_by(|left, right| {
                (
                    &left.author_device_id.0,
                    left.author_seq,
                    &left.first_event_id,
                    &left.conflicting_event_id,
                )
                    .cmp(&(
                        &right.author_device_id.0,
                        right.author_seq,
                        &right.first_event_id,
                        &right.conflicting_event_id,
                    ))
            });
        }
    }

    fn record_author_sequence(&mut self, event: &SignedEvent) {
        let Some(author_seq) = event.event.author_seq else {
            return;
        };
        let author = event.event.author_device_id.clone();
        let key = (author.clone(), author_seq);
        let mut should_check_neighbors = false;

        if let Some(existing_event_id) = self.author_seq_index.get(&key).cloned() {
            if existing_event_id != event.event_id {
                let (first_event_id, conflicting_event_id) = if existing_event_id <= event.event_id
                {
                    (existing_event_id.clone(), event.event_id.clone())
                } else {
                    (event.event_id.clone(), existing_event_id)
                };
                self.push_equivocation(EquivocationEvidence {
                    author_device_id: author.clone(),
                    author_seq,
                    first_event_id: first_event_id.clone(),
                    conflicting_event_id,
                });
                if first_event_id == event.event_id {
                    self.author_seq_index
                        .insert(key.clone(), event.event_id.clone());
                    self.author_prev_by_seq
                        .insert(key, event.event.author_prev_event_id.clone());
                    should_check_neighbors = true;
                }
            }
        } else {
            should_check_neighbors = true;
            self.author_seq_index.insert(key, event.event_id.clone());
            self.author_prev_by_seq.insert(
                (author.clone(), author_seq),
                event.event.author_prev_event_id.clone(),
            );
        }

        if should_check_neighbors
            && let Some(prev_seq) = author_seq.checked_sub(1)
            && prev_seq > 0
            && let Some(prev_event_id) = self
                .author_seq_index
                .get(&(author.clone(), prev_seq))
                .cloned()
            && event.event.author_prev_event_id.as_ref() != Some(&prev_event_id)
        {
            self.push_equivocation(EquivocationEvidence {
                author_device_id: author.clone(),
                author_seq,
                first_event_id: prev_event_id,
                conflicting_event_id: event.event_id.clone(),
            });
        }

        if should_check_neighbors
            && let Some(next_seq) = author_seq.checked_add(1)
            && let Some(next_event_id) = self
                .author_seq_index
                .get(&(author.clone(), next_seq))
                .cloned()
            && let Some(recorded_prev) = self
                .author_prev_by_seq
                .get(&(author.clone(), next_seq))
                .cloned()
            && recorded_prev.as_ref() != Some(&event.event_id)
        {
            self.push_equivocation(EquivocationEvidence {
                author_device_id: author.clone(),
                author_seq: next_seq,
                first_event_id: event.event_id.clone(),
                conflicting_event_id: next_event_id,
            });
        }

        match self.last_author_seq.get(&author) {
            Some((last_seq, _)) if *last_seq > author_seq => {}
            Some((last_seq, last_eid))
                if *last_seq == author_seq && last_eid <= &event.event_id => {}
            _ => {
                self.last_author_seq
                    .insert(author, (author_seq, event.event_id.clone()));
            }
        }
    }

    fn approve_join_request_from_invite(
        &mut self,
        request_id: &str,
        invitee_device_id: &DeviceId,
        resolved_event_id: EventId,
        resolved_by_device_id: DeviceId,
        resolved_physical_ms: i64,
    ) {
        self.approved_invite_request_pairs
            .entry((invitee_device_id.clone(), request_id.to_owned()))
            .or_insert_with(|| {
                (
                    resolved_event_id.clone(),
                    resolved_by_device_id.clone(),
                    resolved_physical_ms,
                )
            });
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
            EventBody::WorkspaceDetailsUpdated { name } => {
                self.name = Some(name.clone());
            }
            EventBody::WorkspaceDeleted { .. } => {
                self.deleted = true;
                self.deleted_event_id = Some(signed.event_id.clone());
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
                        peer_delegated: false,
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
                        peer_delegated: false,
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
            EventBody::WorkspacePeerInviteCreated {
                invite_id,
                display_name,
                expires_at,
                capability_public_key,
            } => {
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteView {
                        invite_id: invite_id.clone(),
                        invitee_device_id: DeviceId(String::new()),
                        display_name: display_name.clone(),
                        invitee_display_name: None,
                        invite_label: display_name.clone(),
                        role: WorkspaceRole::Member,
                        request_id: None,
                        expires_at: expires_at.clone(),
                        approval_policy: "preapproved".to_owned(),
                        sync_expectation: "peer_shareable".to_owned(),
                        capability_public_key: capability_public_key.clone(),
                        peer_delegated: true,
                        max_claims: u32::MAX,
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
            EventBody::WorkspacePeerInviteRedeemed {
                invite_id,
                request_id,
                invitee_device_id,
                ..
            } => {
                if let std::collections::hash_map::Entry::Vacant(member) =
                    self.members.entry(invitee_device_id.clone())
                {
                    member.insert(WorkspaceMemberView {
                        device_id: invitee_device_id.clone(),
                        role: WorkspaceRole::Member,
                        membership_event_id: signed.event_id.clone(),
                    });
                    if let Some(invite) = self.invites.get_mut(invite_id) {
                        invite.invitee_device_id = invitee_device_id.clone();
                        invite.request_id = Some(request_id.clone());
                        invite.claim_count = invite.claim_count.saturating_add(1);
                    }
                    self.approve_join_request_from_invite(
                        request_id,
                        invitee_device_id,
                        signed.event_id.clone(),
                        signed.event.author_device_id.clone(),
                        signed.event.timestamp.physical_ms,
                    );
                }
            }
            EventBody::WorkspaceInviteResolved {
                invite_id,
                resolution,
            } => {
                if let Some(invite) = self.invites.get_mut(invite_id)
                    && invite.status == WorkspaceInviteStatus::Invited
                {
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
                    .approved_invite_request_pairs
                    .get(&(requester_device_id.clone(), request_id.clone()))
                    .cloned();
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
                if let Some(request) = self.join_requests.get_mut(request_id)
                    && request.status == WorkspaceJoinRequestStatus::Waiting
                {
                    request.status = join_request_status_for_resolution(*resolution);
                    request.resolved_event_id = Some(signed.event_id.clone());
                    request.resolved_by_device_id = Some(signed.event.author_device_id.clone());
                    request.resolved_physical_ms = Some(signed.event.timestamp.physical_ms);
                }
            }
            EventBody::MemberRemoved { removed_device_id } => {
                self.members.remove(removed_device_id);
                self.person_device_links.remove(removed_device_id);
                self.threshold_recovery_keys.remove(removed_device_id);
                for proposal in self.threshold_governance_proposals.values_mut() {
                    if !proposal.finalized {
                        proposal
                            .submitted_guardian_device_ids
                            .retain(|device_id| device_id != removed_device_id);
                    }
                }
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
                        personal_notes_owner: (*is_private && name == PERSONAL_NOTES_CHANNEL_NAME)
                            .then(|| signed.event.author_device_id.clone()),
                        direct_message_audience_expanded: false,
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
                        personal_notes_owner: None,
                        direct_message_audience_expanded: false,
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
            EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
            | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
            | EventBody::OpenMlsChannelGroupMemberAdded { .. }
            | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
            | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
            | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
            | EventBody::ContentKeyEpochPublished { .. } => {}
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
                    message.edit_event_id = Some(signed.event_id.clone());
                }
            }
            EventBody::MessageEditedEncrypted {
                message_id,
                sealed_markdown,
            } => {
                if let Some(message) = self.messages.get_mut(message_id) {
                    message.markdown.clear();
                    message.sealed_markdown = Some(sealed_markdown.clone());
                    message.edit_event_id = Some(signed.event_id.clone());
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
                    channel.note_device_grant(member_device_id);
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
            EventBody::ThresholdGovernancePolicyConfigured {
                policy_id,
                threshold,
                guardian_device_ids,
                group_verifying_key,
                guardian_public_shares,
                governance_epoch,
            } => {
                self.threshold_governance_epoch = *governance_epoch;
                self.threshold_governance_policy = Some(ThresholdGovernancePolicyView {
                    policy_id: policy_id.clone(),
                    threshold: *threshold,
                    guardian_device_ids: guardian_device_ids.clone(),
                    group_verifying_key: group_verifying_key.clone(),
                    guardian_public_shares: guardian_public_shares.clone(),
                    governance_epoch: *governance_epoch,
                    configured_event_id: signed.event_id.clone(),
                    configured_by_device_id: signed.event.author_device_id.clone(),
                    configured_physical_ms: signed.event.timestamp.physical_ms,
                });
            }
            EventBody::ThresholdGovernanceProposalCreated {
                proposal_id,
                action,
                governance_epoch,
                expires_at_ms,
            } => {
                self.threshold_governance_proposals.insert(
                    proposal_id.clone(),
                    ThresholdGovernanceProposalView {
                        proposal_id: proposal_id.clone(),
                        action: action.clone(),
                        governance_epoch: *governance_epoch,
                        expires_at_ms: *expires_at_ms,
                        created_event_id: signed.event_id.clone(),
                        created_by_device_id: signed.event.author_device_id.clone(),
                        created_physical_ms: signed.event.timestamp.physical_ms,
                        submitted_guardian_device_ids: Vec::new(),
                        finalized: false,
                        finalized_event_id: None,
                        finalized_by_device_id: None,
                        finalized_physical_ms: None,
                    },
                );
            }
            EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id,
                guardian_device_id,
                ..
            } => {
                if let Some(proposal) = self.threshold_governance_proposals.get_mut(proposal_id)
                    && !proposal
                        .submitted_guardian_device_ids
                        .contains(guardian_device_id)
                {
                    proposal
                        .submitted_guardian_device_ids
                        .push(guardian_device_id.clone());
                    proposal
                        .submitted_guardian_device_ids
                        .sort_by(|left, right| left.0.cmp(&right.0));
                }
            }
            EventBody::ThresholdGovernanceFinalized {
                proposal_id,
                action,
                ..
            } => {
                if let Some(proposal) = self.threshold_governance_proposals.get_mut(proposal_id) {
                    proposal.finalized = true;
                    proposal.finalized_event_id = Some(signed.event_id.clone());
                    proposal.finalized_by_device_id = Some(signed.event.author_device_id.clone());
                    proposal.finalized_physical_ms = Some(signed.event.timestamp.physical_ms);
                }
                match action {
                    ThresholdGovernanceAction::TransferRootOwnership {
                        new_owner_device_id,
                    } => {
                        self.members.insert(
                            new_owner_device_id.clone(),
                            WorkspaceMemberView {
                                device_id: new_owner_device_id.clone(),
                                role: WorkspaceRole::Owner,
                                membership_event_id: signed.event_id.clone(),
                            },
                        );
                    }
                    ThresholdGovernanceAction::EmergencyGuardianRecovery {
                        target_device_id,
                        recovery_public_key,
                    } => {
                        self.threshold_recovery_keys
                            .insert(target_device_id.clone(), recovery_public_key.clone());
                    }
                }
                self.threshold_governance_epoch = self.access_index.threshold_governance_epoch();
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
                | EventBody::WorkspacePeerInviteCreated { .. }
                | EventBody::WorkspacePeerInviteRedeemed { .. }
                | EventBody::WorkspaceInviteResolved { .. }
                | EventBody::WorkspaceDeleted { .. }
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
