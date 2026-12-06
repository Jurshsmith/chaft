use std::collections::HashSet;

use chaft_types::PEER_INVITE_CLAIM_MAX_BYTES;

use chaft_types::{
    ATTACHMENT_BLOB_HASH_MAX_BYTES, ATTACHMENT_CIPHERTEXT_MAX_BYTES,
    ATTACHMENT_DISPLAY_NAME_MAX_BYTES, ATTACHMENT_ID_MAX_BYTES, ATTACHMENT_KEY_ID_MAX_BYTES,
    ATTACHMENT_MEDIA_TYPE_MAX_BYTES, ATTACHMENT_PLAINTEXT_MAX_BYTES, AVATAR_ID_MAX_BYTES,
    AttachmentRef, CHANNEL_ID_MAX_BYTES, CHANNEL_NAME_MAX_BYTES, CHANNEL_TOPIC_MAX_BYTES,
    CONTENT_KEY_ALGORITHM_MAX_BYTES, CONTENT_KEY_ID_MAX_BYTES, ChannelId, ContentKeyScope,
    DEVICE_DISPLAY_NAME_MAX_BYTES, DEVICE_ID_MAX_BYTES, DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES, DeviceId, DeviceKeyPackageId,
    EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES, EVENT_ID_MAX_BYTES, EVENT_PARENTS_MAX_COUNT,
    EVENT_SIGNATURE_MAX_BYTES, EventBody, EventId, MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION,
    MESSAGE_ATTACHMENT_MAX_COUNT, MESSAGE_ID_MAX_BYTES, MESSAGE_MARKDOWN_MAX_BYTES, MessageId,
    OPENMLS_CIPHERSUITE_MAX_BYTES, OPENMLS_COMMIT_MAX_BYTES, OPENMLS_GROUP_ID_MAX_BYTES,
    OPENMLS_KEY_PACKAGE_MAX_BYTES, OPENMLS_KEY_PACKAGE_REF_MAX_BYTES, OPENMLS_PROTOCOL_MAX_BYTES,
    OPENMLS_RATCHET_TREE_MAX_BYTES, OPENMLS_WELCOME_MAX_BYTES, PEER_ENDPOINT_ID_MAX_BYTES,
    PEER_ENDPOINT_MAX_BYTES, PEER_ENDPOINT_TRANSPORT_MAX_BYTES, PERSON_ID_MAX_BYTES, PersonId,
    REACTION_TEXT_MAX_BYTES, REPLICA_RETENTION_HINT_MAX_BYTES, SEALED_MESSAGE_MARKDOWN_MAX_BYTES,
    SEALED_PAYLOAD_AAD_MAX_BYTES, SEALED_PAYLOAD_KEY_ID_MAX_BYTES, SEALED_PAYLOAD_NONCE_MAX_BYTES,
    SIGNABLE_EVENT_SCHEMA_VERSION_V2, SealedPayload, SignedEvent, StrictIdValidationError,
    THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES, THRESHOLD_GOVERNANCE_MAX_GUARDIANS,
    THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES, THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
    THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES, THRESHOLD_GOVERNANCE_SIGNATURE_BYTES,
    ThresholdGovernanceAction, TrustSnapshot, WORKSPACE_ACCESS_POLICY_MAX_BYTES,
    WORKSPACE_ID_MAX_BYTES, WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
    WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES, WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
    WORKSPACE_INVITE_ID_MAX_BYTES, WORKSPACE_INVITE_LABEL_MAX_BYTES, WORKSPACE_INVITE_MAX_CLAIMS,
    WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES, WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
    WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES, WORKSPACE_NAME_MAX_BYTES, WorkspaceId, WorkspaceRole,
    effective_workspace_invite_max_claims, peer_endpoint_hint_is_supported,
    peer_endpoint_hint_transport_is_consistent, validate_avatar_id_str,
    validate_strict_signed_event_ids,
};

use crate::AuthorizationError;

pub(crate) fn is_fatal_batch_authorization_error(error: &AuthorizationError) -> bool {
    matches!(
        error,
        AuthorizationError::EventPayloadTooLarge { .. }
            | AuthorizationError::EventPayloadRequired { .. }
            | AuthorizationError::EventItemCountTooLarge { .. }
            | AuthorizationError::InvalidIdentifier { .. }
            | AuthorizationError::InvalidSchemaVersion { .. }
            | AuthorizationError::InvalidAvatarId
            | AuthorizationError::UnsupportedPeerEndpoint
            | AuthorizationError::PeerEndpointTransportMismatch
            | AuthorizationError::ReplicaCapabilityRequiresBackupPeer
            | AuthorizationError::PersonDeviceLinkDenied { .. }
            | AuthorizationError::SelfReplyNotAllowed { .. }
    )
}

pub(crate) fn require_event_channel(event: &SignedEvent) -> Result<&ChannelId, AuthorizationError> {
    event
        .event
        .channel_id
        .as_ref()
        .ok_or(AuthorizationError::MissingChannelContext)
}

pub(crate) fn validate_signed_event_ids(event: &SignedEvent) -> Result<(), AuthorizationError> {
    let schema_version = event.event.schema_version;
    if schema_version == 0 || schema_version > MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION {
        return Err(AuthorizationError::InvalidSchemaVersion {
            version: schema_version,
        });
    }
    if matches!(event.event.body, EventBody::WorkspaceDetailsUpdated { .. }) {
        if event.event.channel_id.is_some() {
            return Err(AuthorizationError::WorkspaceDetailsChannelContext);
        }
        if event.event.parents.is_empty() {
            return Err(AuthorizationError::EventPayloadRequired {
                label: "workspace details update parent event ID",
            });
        }
    }
    if matches!(event.event.body, EventBody::WorkspaceDeleted { .. }) {
        if event.event.channel_id.is_some() {
            return Err(AuthorizationError::WorkspaceDeletionChannelContext);
        }
        if event.event.parents.is_empty() {
            return Err(AuthorizationError::EventPayloadRequired {
                label: "workspace deletion parent event ID",
            });
        }
    }
    if event.event.parents.len() > EVENT_PARENTS_MAX_COUNT {
        return Err(AuthorizationError::EventItemCountTooLarge {
            label: "event parents",
            actual_count: event.event.parents.len(),
            max_count: EVENT_PARENTS_MAX_COUNT,
        });
    }
    if let Some(author_seq) = event.event.author_seq
        && (author_seq == 0 || (author_seq == 1 && event.event.author_prev_event_id.is_some()))
    {
        return Err(AuthorizationError::InvalidIdentifier {
            field: "author sequence",
            reason: "author_seq must be >= 1 and seq == 1 must not specify author_prev_event_id",
        });
    }
    if event.event.schema_version == SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
        validate_strict_signed_event_ids(event).map_err(|err| match err {
            StrictIdValidationError::Empty { field } => {
                AuthorizationError::EventPayloadRequired { label: field }
            }
            StrictIdValidationError::TooLarge {
                field,
                actual_bytes,
                max_bytes,
            } => AuthorizationError::EventPayloadTooLarge {
                label: field,
                actual_bytes,
                max_bytes,
            },
            StrictIdValidationError::InvalidCharacters { field } => {
                AuthorizationError::InvalidIdentifier {
                    field,
                    reason: "contains whitespace, control chars, ':', or '/channel/'",
                }
            }
        })?;
        validate_event_payload_size(
            "author public key",
            &event.author_public_key,
            EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES,
        )?;
        validate_event_payload_size(
            "event signature",
            &event.signature,
            EVENT_SIGNATURE_MAX_BYTES,
        )?;
        return Ok(());
    }
    validate_workspace_id_size("workspace ID", &event.event.workspace_id)?;
    if let Some(channel_id) = &event.event.channel_id {
        validate_channel_id_size("event channel ID", channel_id)?;
    }
    validate_device_id_size("author device ID", &event.event.author_device_id)?;
    validate_event_id_size("event ID", &event.event_id)?;
    validate_event_payload_size(
        "author public key",
        &event.author_public_key,
        EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES,
    )?;
    validate_event_payload_size(
        "event signature",
        &event.signature,
        EVENT_SIGNATURE_MAX_BYTES,
    )?;
    for parent_id in &event.event.parents {
        validate_event_id_size("parent event ID", parent_id)?;
    }
    if let Some(prev_event_id) = &event.event.author_prev_event_id {
        validate_event_id_size("author previous event ID", prev_event_id)?;
    }
    validate_event_body_ids(&event.event.body)
}

pub(crate) fn validate_event_body_ids(body: &EventBody) -> Result<(), AuthorizationError> {
    match body {
        EventBody::WorkspaceCreated { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::WorkspaceDeleted { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PeerEndpointPublished { .. } => Ok(()),
        EventBody::PersonDeviceLinked {
            person_id,
            device_id,
        } => {
            validate_person_id_size("person ID", person_id)?;
            validate_device_id_size("linked device ID", device_id)
        }
        EventBody::PersonProfileUpdated { person_id, .. } => {
            validate_person_id_size("person ID", person_id)
        }
        EventBody::MemberInvited {
            invitee_device_id, ..
        } => validate_device_id_size("invitee device ID", invitee_device_id),
        EventBody::MemberRoleUpdated {
            member_device_id, ..
        } => validate_device_id_size("member device ID", member_device_id),
        EventBody::WorkspaceInviteRecorded {
            invitee_device_id, ..
        } => validate_device_id_size("invitee device ID", invitee_device_id),
        EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspacePeerInviteCreated { .. } => Ok(()),
        EventBody::WorkspaceInviteClaimed {
            invitee_device_id, ..
        }
        | EventBody::WorkspacePeerInviteRedeemed {
            invitee_device_id, ..
        } => validate_device_id_size("invitee device ID", invitee_device_id),
        EventBody::WorkspaceInviteResolved { .. } => Ok(()),
        EventBody::WorkspaceJoinRequestRecorded {
            requester_device_id,
            ..
        } => validate_device_id_size("requester device ID", requester_device_id),
        EventBody::WorkspaceJoinRequestResolved { .. } => Ok(()),
        EventBody::MemberRemoved { removed_device_id } => {
            validate_device_id_size("removed device ID", removed_device_id)
        }
        EventBody::ChannelCreated { channel_id, .. } => {
            validate_channel_id_size("channel ID", channel_id)
        }
        EventBody::DirectMessageChannelCreated {
            channel_id,
            participant_device_ids,
            ..
        } => {
            validate_channel_id_size("channel ID", channel_id)?;
            for participant_device_id in participant_device_ids {
                validate_device_id_size(
                    "direct message participant device ID",
                    participant_device_id,
                )?;
            }
            Ok(())
        }
        EventBody::ChannelDetailsUpdated { channel_id, .. } => {
            validate_channel_id_size("channel ID", channel_id)
        }
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        }
        | EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => {
            validate_channel_id_size("channel ID", channel_id)?;
            validate_device_id_size("member device ID", member_device_id)
        }
        EventBody::DeviceKeyPackagePublished { key_package_id, .. } => {
            validate_device_key_package_id_size("device key package ID", key_package_id)
        }
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id,
            invitee_key_package_id,
            ..
        } => {
            validate_device_id_size("invitee device ID", invitee_device_id)?;
            validate_device_key_package_id_size(
                "invitee device key package ID",
                invitee_key_package_id,
            )
        }
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id, ..
        } => validate_device_id_size("removed device ID", removed_device_id),
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            invitee_key_package_id,
            ..
        } => {
            validate_channel_id_size("channel ID", channel_id)?;
            validate_device_id_size("invitee device ID", invitee_device_id)?;
            validate_device_key_package_id_size(
                "invitee device key package ID",
                invitee_key_package_id,
            )
        }
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            ..
        } => {
            validate_channel_id_size("channel ID", channel_id)?;
            validate_device_id_size("removed device ID", removed_device_id)
        }
        EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => Ok(()),
        EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
            validate_channel_id_size("channel ID", channel_id)
        }
        EventBody::ContentKeyEpochPublished { scope, .. } => validate_content_key_scope_ids(scope),
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. } => {
            validate_message_id_size("message ID", message_id)
        }
        EventBody::MessageReplyCreated {
            message_id,
            reply_to_message_id,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            message_id,
            reply_to_message_id,
            ..
        } => {
            validate_message_id_size("message ID", message_id)?;
            validate_message_id_size("reply target message ID", reply_to_message_id)
        }
        EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => {
            validate_message_id_size("message ID", message_id)
        }
        EventBody::ReadMarkerUpdated {
            channel_id,
            event_id,
        } => {
            validate_channel_id_size("channel ID", channel_id)?;
            validate_event_id_size("read marker target event ID", event_id)
        }
        EventBody::ThresholdGovernancePolicyConfigured {
            guardian_device_ids,
            ..
        } => {
            for guardian_device_id in guardian_device_ids {
                validate_device_id_size("guardian device ID", guardian_device_id)?;
            }
            Ok(())
        }
        EventBody::ThresholdGovernanceProposalCreated { action, .. }
        | EventBody::ThresholdGovernanceFinalized { action, .. } => match action {
            ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id,
            } => validate_device_id_size("new owner device ID", new_owner_device_id),
            ThresholdGovernanceAction::EmergencyGuardianRecovery {
                target_device_id, ..
            } => validate_device_id_size("recovery target device ID", target_device_id),
        },
        EventBody::ThresholdGovernanceShareSubmitted {
            guardian_device_id, ..
        } => validate_device_id_size("guardian device ID", guardian_device_id),
    }
}

pub(crate) fn validate_content_key_scope_ids(
    scope: &ContentKeyScope,
) -> Result<(), AuthorizationError> {
    match scope {
        ContentKeyScope::Workspace => Ok(()),
        ContentKeyScope::Channel { channel_id } => {
            validate_channel_id_size("channel ID", channel_id)
        }
    }
}

pub(crate) fn validate_trust_snapshot_ids(
    snapshot: &TrustSnapshot,
) -> Result<(), AuthorizationError> {
    validate_workspace_id_size("trust snapshot workspace ID", &snapshot.workspace_id)?;
    validate_event_id_size("trust snapshot root event ID", &snapshot.root_event_id)?;
    validate_device_id_size(
        "trust snapshot root author device ID",
        &snapshot.root_author_device_id,
    )?;
    for role in &snapshot.roles {
        validate_device_id_size("trust snapshot role device ID", &role.device_id)?;
    }
    for channel in &snapshot.channels {
        validate_channel_id_size("trust snapshot channel ID", &channel.channel_id)?;
        validate_device_id_size(
            "trust snapshot channel creator device ID",
            &channel.creator_device_id,
        )?;
        for member_device_id in &channel.member_device_ids {
            validate_device_id_size("trust snapshot channel member device ID", member_device_id)?;
        }
    }
    for message in &snapshot.messages {
        validate_message_id_size("trust snapshot message ID", &message.message_id)?;
        validate_channel_id_size("trust snapshot message channel ID", &message.channel_id)?;
        if let Some(author_device_id) = &message.author_device_id {
            validate_device_id_size("trust snapshot message author device ID", author_device_id)?;
        }
    }
    for event_channel in &snapshot.event_channels {
        validate_event_id_size("trust snapshot event ID", &event_channel.event_id)?;
        validate_channel_id_size("trust snapshot event channel ID", &event_channel.channel_id)?;
    }
    for link in &snapshot.person_device_links {
        validate_person_id_size("trust snapshot person ID", &link.person_id)?;
        validate_device_id_size("trust snapshot person device ID", &link.device_id)?;
    }
    for invite in &snapshot.invites {
        validate_event_text_required("trust snapshot invite ID", &invite.invite_id)?;
        validate_event_text_size(
            "trust snapshot invite ID",
            &invite.invite_id,
            WORKSPACE_INVITE_ID_MAX_BYTES,
        )?;
        if let Some(invitee_device_id) = &invite.invitee_device_id {
            validate_device_id_size("trust snapshot invitee device ID", invitee_device_id)?;
        }
        for device_id in &invite.claimed_device_ids {
            validate_device_id_size("trust snapshot claimed device ID", device_id)?;
        }
        for request_id in &invite.claimed_request_ids {
            validate_event_text_required("trust snapshot claimed request ID", request_id)?;
            validate_event_text_size(
                "trust snapshot claimed request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )?;
        }
    }
    for join_request in &snapshot.join_requests {
        validate_event_text_required("trust snapshot join request ID", &join_request.request_id)?;
        validate_event_text_size(
            "trust snapshot join request ID",
            &join_request.request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        validate_device_id_size(
            "trust snapshot requester device ID",
            &join_request.requester_device_id,
        )?;
    }
    for removed_device_id in &snapshot.removed_device_ids {
        validate_device_id_size("trust snapshot removed device ID", removed_device_id)?;
    }
    if let Some(effective_root) = &snapshot.effective_root_owner_device_id {
        validate_device_id_size(
            "trust snapshot effective root owner device ID",
            effective_root,
        )?;
    }
    if let Some(policy) = &snapshot.threshold_governance_policy {
        validate_event_text_required("trust snapshot policy ID", &policy.policy_id)?;
        validate_event_text_size(
            "trust snapshot policy ID",
            &policy.policy_id,
            THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES,
        )?;
        if policy.guardian_device_ids.len() > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
            return Err(AuthorizationError::EventItemCountTooLarge {
                label: "trust snapshot threshold guardians",
                actual_count: policy.guardian_device_ids.len(),
                max_count: THRESHOLD_GOVERNANCE_MAX_GUARDIANS,
            });
        }
        for guardian in &policy.guardian_device_ids {
            validate_device_id_size("trust snapshot threshold guardian ID", guardian)?;
        }
    }
    for proposal in &snapshot.threshold_governance_proposals {
        validate_event_text_required("trust snapshot proposal ID", &proposal.proposal_id)?;
        validate_event_text_size(
            "trust snapshot proposal ID",
            &proposal.proposal_id,
            THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
        )?;
        for share in &proposal.submitted_shares {
            validate_device_id_size(
                "trust snapshot share guardian ID",
                &share.guardian_device_id,
            )?;
            validate_event_payload_size(
                "trust snapshot commitment_and_share",
                &share.commitment_and_share,
                THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES,
            )?;
        }
    }
    for rec in &snapshot.threshold_recovery_authorizations {
        validate_device_id_size("trust snapshot recovery target ID", &rec.target_device_id)?;
        validate_event_payload_size(
            "trust snapshot recovery public key",
            &rec.recovery_public_key,
            THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
        )?;
    }
    Ok(())
}

pub(crate) fn validate_workspace_id_size(
    label: &'static str,
    value: &WorkspaceId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, WORKSPACE_ID_MAX_BYTES)
}

pub(crate) fn validate_channel_id_size(
    label: &'static str,
    value: &ChannelId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, CHANNEL_ID_MAX_BYTES)
}

pub(crate) fn validate_message_id_size(
    label: &'static str,
    value: &MessageId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, MESSAGE_ID_MAX_BYTES)
}

pub(crate) fn validate_device_key_package_id_size(
    label: &'static str,
    value: &DeviceKeyPackageId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, DEVICE_KEY_PACKAGE_ID_MAX_BYTES)
}

pub(crate) fn validate_event_id_size(
    label: &'static str,
    value: &EventId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, EVENT_ID_MAX_BYTES)
}

pub(crate) fn validate_device_id_size(
    label: &'static str,
    value: &DeviceId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, DEVICE_ID_MAX_BYTES)
}

pub(crate) fn validate_person_id_size(
    label: &'static str,
    value: &PersonId,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(label, &value.0, PERSON_ID_MAX_BYTES)
}

pub(crate) fn validate_event_body_payload_sizes(
    body: &EventBody,
) -> Result<(), AuthorizationError> {
    match body {
        EventBody::WorkspaceCreated { name } => {
            validate_event_text_size("workspace name", name, WORKSPACE_NAME_MAX_BYTES)
        }
        EventBody::WorkspaceDetailsUpdated { name } => {
            validate_event_text_required("workspace name", name)?;
            validate_event_text_size("workspace name", name, WORKSPACE_NAME_MAX_BYTES)
        }
        EventBody::WorkspaceAccessPolicyUpdated { .. } | EventBody::WorkspaceDeleted { .. } => {
            Ok(())
        }
        EventBody::ChannelCreated { name, .. } => {
            validate_event_text_size("channel name", name, CHANNEL_NAME_MAX_BYTES)
        }
        EventBody::DirectMessageChannelCreated {
            name,
            participant_device_ids,
            ..
        } => {
            validate_event_text_size("direct message name", name, CHANNEL_NAME_MAX_BYTES)?;
            if participant_device_ids.len() != 2 {
                return Err(AuthorizationError::EventItemCountTooLarge {
                    label: "direct message participants",
                    actual_count: participant_device_ids.len(),
                    max_count: 2,
                });
            }
            let distinct_participant_count =
                participant_device_ids.iter().collect::<HashSet<_>>().len();
            if distinct_participant_count != 2 {
                return Err(AuthorizationError::EventPayloadRequired {
                    label: "direct message distinct participants",
                });
            }
            Ok(())
        }
        EventBody::ChannelDetailsUpdated {
            name,
            topic,
            archived,
            ..
        } => {
            if name.is_none() && topic.is_none() && archived.is_none() {
                return Err(AuthorizationError::EventPayloadRequired {
                    label: "channel details",
                });
            }
            if let Some(name) = name {
                validate_event_text_size("channel name", name, CHANNEL_NAME_MAX_BYTES)?;
            }
            if let Some(topic) = topic {
                validate_event_text_size("channel topic", topic, CHANNEL_TOPIC_MAX_BYTES)?;
            }
            Ok(())
        }
        EventBody::DeviceProfileUpdated {
            display_name,
            avatar_id,
        } => {
            validate_event_text_size("display name", display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
            validate_event_text_size("avatar ID", avatar_id, AVATAR_ID_MAX_BYTES)?;
            validate_avatar_id_str(avatar_id).map_err(|_| AuthorizationError::InvalidAvatarId)
        }
        EventBody::PersonDeviceLinked { .. } => Ok(()),
        EventBody::PersonProfileUpdated {
            display_name,
            avatar_id,
            ..
        } => {
            validate_event_text_size("display name", display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
            validate_event_text_size("avatar ID", avatar_id, AVATAR_ID_MAX_BYTES)?;
            validate_avatar_id_str(avatar_id).map_err(|_| AuthorizationError::InvalidAvatarId)
        }
        EventBody::WorkspaceInviteRecorded {
            invite_id,
            display_name,
            request_id,
            expires_at,
            approval_policy,
            sync_expectation,
            ..
        } => {
            validate_event_text_required("invite ID", invite_id)?;
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_event_text_size("display name", display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
            if let Some(request_id) = request_id {
                validate_event_text_size(
                    "join request ID",
                    request_id,
                    WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
                )?;
            }
            validate_event_text_size(
                "invite expiry",
                expires_at,
                WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
            )?;
            validate_event_text_size(
                "invite approval policy",
                approval_policy,
                WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
            )?;
            validate_event_text_size(
                "invite sync expectation",
                sync_expectation,
                WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
            )
        }
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id,
            display_name,
            expires_at,
            capability_public_key,
            sync_expectation,
            max_claims,
            ..
        } => {
            let max_claims = effective_workspace_invite_max_claims(*max_claims);
            if max_claims > WORKSPACE_INVITE_MAX_CLAIMS {
                return Err(AuthorizationError::EventItemCountTooLarge {
                    label: "invite claims",
                    actual_count: usize::try_from(max_claims).unwrap_or(usize::MAX),
                    max_count: usize::try_from(WORKSPACE_INVITE_MAX_CLAIMS).unwrap_or(usize::MAX),
                });
            }
            validate_event_text_required("invite ID", invite_id)?;
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_event_text_size(
                "invite label",
                display_name,
                WORKSPACE_INVITE_LABEL_MAX_BYTES,
            )?;
            validate_event_text_size(
                "invite expiry",
                expires_at,
                WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
            )?;
            validate_event_text_required("invite capability public key", capability_public_key)?;
            validate_event_text_size(
                "invite capability public key",
                capability_public_key,
                WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES,
            )?;
            validate_event_text_size(
                "invite sync expectation",
                sync_expectation,
                WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
            )
        }
        EventBody::WorkspaceInviteClaimed {
            invite_id,
            request_id,
            ..
        } => {
            validate_event_text_required("invite ID", invite_id)?;
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_event_text_required("join request ID", request_id)?;
            validate_event_text_size(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )
        }
        EventBody::WorkspacePeerInviteCreated {
            invite_id,
            display_name,
            expires_at,
            capability_public_key,
        } => {
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_event_text_size(
                "invite label",
                display_name,
                WORKSPACE_INVITE_LABEL_MAX_BYTES,
            )?;
            validate_event_text_required("invite expiry", expires_at)?;
            validate_event_text_size(
                "invite expiry",
                expires_at,
                WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
            )?;
            validate_event_text_size(
                "invite capability public key",
                capability_public_key,
                WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES,
            )
        }
        EventBody::WorkspacePeerInviteRedeemed {
            invite_id,
            request_id,
            proof_json,
            ..
        } => {
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_event_text_size(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )?;
            validate_event_text_size("peer invite proof", proof_json, PEER_INVITE_CLAIM_MAX_BYTES)
        }
        EventBody::WorkspaceInviteResolved { invite_id, .. } => {
            validate_event_text_required("invite ID", invite_id)?;
            validate_event_text_size("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)
        }
        EventBody::WorkspaceJoinRequestRecorded {
            request_id,
            display_name,
            note,
            source_type,
            source_invite_id,
            source_display_name,
            source_approval_policy,
            response_peer_endpoint,
            ..
        } => {
            validate_event_text_required("join request ID", request_id)?;
            validate_event_text_size(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )?;
            validate_event_text_size("display name", display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
            validate_event_text_size(
                "join request note",
                note,
                WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
            )?;
            validate_event_text_size(
                "join request source",
                source_type,
                WORKSPACE_ACCESS_POLICY_MAX_BYTES,
            )?;
            validate_event_text_size(
                "source invite ID",
                source_invite_id,
                WORKSPACE_INVITE_ID_MAX_BYTES,
            )?;
            validate_event_text_size(
                "source display name",
                source_display_name,
                DEVICE_DISPLAY_NAME_MAX_BYTES,
            )?;
            validate_event_text_size(
                "source approval policy",
                source_approval_policy,
                WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
            )?;
            validate_event_text_size(
                "join request response peer endpoint",
                response_peer_endpoint,
                PEER_ENDPOINT_MAX_BYTES,
            )
        }
        EventBody::WorkspaceJoinRequestResolved { request_id, .. } => {
            validate_event_text_required("join request ID", request_id)?;
            validate_event_text_size(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )
        }
        EventBody::PeerEndpointPublished {
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            replica_storage_class,
            replica_retention_hint,
            ..
        } => {
            validate_event_text_required("peer endpoint ID", endpoint_id)?;
            validate_event_text_required("peer endpoint", endpoint)?;
            validate_event_text_required("peer endpoint transport", transport)?;
            validate_event_text_size("peer endpoint ID", endpoint_id, PEER_ENDPOINT_ID_MAX_BYTES)?;
            validate_event_text_size("peer endpoint", endpoint, PEER_ENDPOINT_MAX_BYTES)?;
            validate_event_text_size(
                "peer endpoint transport",
                transport,
                PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
            )?;
            if let Some(replica_retention_hint) = replica_retention_hint {
                validate_event_text_required("replica retention hint", replica_retention_hint)?;
                validate_event_text_size(
                    "replica retention hint",
                    replica_retention_hint,
                    REPLICA_RETENTION_HINT_MAX_BYTES,
                )?;
            }
            if !peer_endpoint_hint_is_supported(endpoint) {
                return Err(AuthorizationError::UnsupportedPeerEndpoint);
            }
            if !peer_endpoint_hint_transport_is_consistent(endpoint, transport) {
                return Err(AuthorizationError::PeerEndpointTransportMismatch);
            }
            if !*is_backup_peer
                && (replica_storage_class.is_some() || replica_retention_hint.is_some())
            {
                return Err(AuthorizationError::ReplicaCapabilityRequiresBackupPeer);
            }
            Ok(())
        }
        EventBody::ContentKeyEpochPublished {
            key_id,
            previous_key_id,
            algorithm,
            ..
        } => {
            validate_event_text_size("content key ID", key_id, CONTENT_KEY_ID_MAX_BYTES)?;
            if let Some(previous_key_id) = previous_key_id {
                validate_event_text_size(
                    "previous content key ID",
                    previous_key_id,
                    CONTENT_KEY_ID_MAX_BYTES,
                )?;
            }
            validate_event_text_size(
                "content key algorithm",
                algorithm,
                CONTENT_KEY_ALGORITHM_MAX_BYTES,
            )
        }
        EventBody::MessageCreated {
            markdown,
            attachments,
            ..
        }
        | EventBody::MessageReplyCreated {
            markdown,
            attachments,
            ..
        } => {
            validate_event_text_size("message markdown", markdown, MESSAGE_MARKDOWN_MAX_BYTES)?;
            validate_message_attachments(attachments)
        }
        EventBody::MessageEdited { markdown, .. } => {
            validate_event_text_size("message markdown", markdown, MESSAGE_MARKDOWN_MAX_BYTES)
        }
        EventBody::MessageCreatedEncrypted {
            sealed_markdown,
            attachments,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            sealed_markdown,
            attachments,
            ..
        } => {
            validate_sealed_markdown_payload(sealed_markdown)?;
            validate_message_attachments(attachments)
        }
        EventBody::MessageEditedEncrypted {
            sealed_markdown, ..
        } => validate_sealed_markdown_payload(sealed_markdown),
        EventBody::ReactionAdded { reaction, .. } | EventBody::ReactionRemoved { reaction, .. } => {
            validate_event_text_size("reaction", reaction, REACTION_TEXT_MAX_BYTES)
        }
        EventBody::DeviceKeyPackagePublished {
            protocol,
            key_package,
            ..
        } => {
            validate_event_text_size(
                "device key package protocol",
                protocol,
                DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
            )?;
            validate_event_payload_size(
                "OpenMLS key package",
                key_package,
                OPENMLS_KEY_PACKAGE_MAX_BYTES,
            )
        }
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_key_package_ref,
            protocol,
            ciphersuite,
            group_id,
            commit,
            welcome,
            ratchet_tree,
            ..
        }
        | EventBody::OpenMlsChannelGroupMemberAdded {
            invitee_key_package_ref,
            protocol,
            ciphersuite,
            group_id,
            commit,
            welcome,
            ratchet_tree,
            ..
        } => {
            validate_openmls_group_metadata(
                Some(invitee_key_package_ref.as_str()),
                protocol,
                ciphersuite,
                group_id,
            )?;
            validate_event_payload_size("OpenMLS commit", commit, OPENMLS_COMMIT_MAX_BYTES)?;
            validate_event_payload_size("OpenMLS welcome", welcome, OPENMLS_WELCOME_MAX_BYTES)?;
            validate_event_payload_size(
                "OpenMLS ratchet tree",
                ratchet_tree,
                OPENMLS_RATCHET_TREE_MAX_BYTES,
            )
        }
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            protocol,
            ciphersuite,
            group_id,
            commit,
            ratchet_tree,
            ..
        }
        | EventBody::OpenMlsChannelGroupMemberRemoved {
            protocol,
            ciphersuite,
            group_id,
            commit,
            ratchet_tree,
            ..
        }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated {
            protocol,
            ciphersuite,
            group_id,
            commit,
            ratchet_tree,
            ..
        }
        | EventBody::OpenMlsChannelGroupSelfUpdated {
            protocol,
            ciphersuite,
            group_id,
            commit,
            ratchet_tree,
            ..
        } => {
            validate_openmls_group_metadata(None, protocol, ciphersuite, group_id)?;
            validate_event_payload_size("OpenMLS commit", commit, OPENMLS_COMMIT_MAX_BYTES)?;
            validate_event_payload_size(
                "OpenMLS ratchet tree",
                ratchet_tree,
                OPENMLS_RATCHET_TREE_MAX_BYTES,
            )
        }
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id,
            guardian_device_ids,
            group_verifying_key,
            guardian_public_shares,
            ..
        } => {
            validate_event_text_required("threshold governance policy ID", policy_id)?;
            validate_event_text_size(
                "threshold governance policy ID",
                policy_id,
                THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES,
            )?;
            if guardian_device_ids.len() > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
                return Err(AuthorizationError::EventItemCountTooLarge {
                    label: "threshold governance guardians",
                    actual_count: guardian_device_ids.len(),
                    max_count: THRESHOLD_GOVERNANCE_MAX_GUARDIANS,
                });
            }
            if guardian_public_shares.len() > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
                return Err(AuthorizationError::EventItemCountTooLarge {
                    label: "threshold governance guardian public shares",
                    actual_count: guardian_public_shares.len(),
                    max_count: THRESHOLD_GOVERNANCE_MAX_GUARDIANS,
                });
            }
            validate_event_payload_size(
                "threshold governance group verifying key",
                group_verifying_key,
                THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
            )?;
            for share_pk in guardian_public_shares {
                validate_event_payload_size(
                    "threshold governance guardian public share",
                    share_pk,
                    THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id,
            action,
            ..
        } => {
            validate_event_text_required("threshold governance proposal ID", proposal_id)?;
            validate_event_text_size(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            if let ThresholdGovernanceAction::EmergencyGuardianRecovery {
                recovery_public_key,
                ..
            } = action
            {
                validate_event_payload_size(
                    "threshold governance recovery public key",
                    recovery_public_key,
                    THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id,
            commitment_and_share,
            ..
        } => {
            validate_event_text_required("threshold governance proposal ID", proposal_id)?;
            validate_event_text_size(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            if commitment_and_share.is_empty() {
                return Err(AuthorizationError::EventPayloadRequired {
                    label: "threshold governance commitment_and_share",
                });
            }
            validate_event_payload_size(
                "threshold governance commitment_and_share",
                commitment_and_share,
                THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES,
            )
        }
        EventBody::ThresholdGovernanceFinalized {
            proposal_id,
            action,
            aggregate_signature,
            ..
        } => {
            validate_event_text_required("threshold governance proposal ID", proposal_id)?;
            validate_event_text_size(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            if let ThresholdGovernanceAction::EmergencyGuardianRecovery {
                recovery_public_key,
                ..
            } = action
            {
                validate_event_payload_size(
                    "threshold governance recovery public key",
                    recovery_public_key,
                    THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
                )?;
            }
            validate_event_payload_size(
                "threshold governance aggregate signature",
                aggregate_signature,
                THRESHOLD_GOVERNANCE_SIGNATURE_BYTES,
            )
        }
        _ => Ok(()),
    }
}

pub(crate) fn validate_openmls_group_metadata(
    key_package_ref: Option<&str>,
    protocol: &str,
    ciphersuite: &str,
    group_id: &str,
) -> Result<(), AuthorizationError> {
    if let Some(key_package_ref) = key_package_ref {
        validate_event_text_size(
            "OpenMLS key package ref",
            key_package_ref,
            OPENMLS_KEY_PACKAGE_REF_MAX_BYTES,
        )?;
    }
    validate_event_text_size("OpenMLS protocol", protocol, OPENMLS_PROTOCOL_MAX_BYTES)?;
    validate_event_text_size(
        "OpenMLS ciphersuite",
        ciphersuite,
        OPENMLS_CIPHERSUITE_MAX_BYTES,
    )?;
    validate_event_text_size("OpenMLS group ID", group_id, OPENMLS_GROUP_ID_MAX_BYTES)
}

pub(crate) fn validate_message_attachments(
    attachments: &[AttachmentRef],
) -> Result<(), AuthorizationError> {
    if attachments.len() > MESSAGE_ATTACHMENT_MAX_COUNT {
        return Err(AuthorizationError::EventItemCountTooLarge {
            label: "message attachments",
            actual_count: attachments.len(),
            max_count: MESSAGE_ATTACHMENT_MAX_COUNT,
        });
    }

    for attachment in attachments {
        validate_event_text_size(
            "attachment blob hash",
            &attachment.blob_hash,
            ATTACHMENT_BLOB_HASH_MAX_BYTES,
        )?;
        validate_event_text_size(
            "attachment media type",
            &attachment.media_type,
            ATTACHMENT_MEDIA_TYPE_MAX_BYTES,
        )?;
        validate_event_text_size(
            "attachment display name",
            &attachment.display_name,
            ATTACHMENT_DISPLAY_NAME_MAX_BYTES,
        )?;
        validate_event_text_size(
            "attachment id",
            &attachment.attachment_id,
            ATTACHMENT_ID_MAX_BYTES,
        )?;
        validate_event_u64_size(
            "attachment ciphertext length",
            attachment.byte_len,
            ATTACHMENT_CIPHERTEXT_MAX_BYTES,
        )?;

        if let Some(encryption) = &attachment.encryption {
            validate_event_text_size(
                "attachment encryption key id",
                &encryption.key_id,
                ATTACHMENT_KEY_ID_MAX_BYTES,
            )?;
            validate_event_payload_size(
                "attachment encryption nonce",
                &encryption.nonce,
                SEALED_PAYLOAD_NONCE_MAX_BYTES,
            )?;
            validate_event_payload_size(
                "attachment encryption aad",
                &encryption.aad,
                SEALED_PAYLOAD_AAD_MAX_BYTES,
            )?;
            validate_event_u64_size(
                "attachment plaintext length",
                encryption.plaintext_byte_len,
                ATTACHMENT_PLAINTEXT_MAX_BYTES,
            )?;
        }
    }

    Ok(())
}

pub(crate) fn validate_sealed_markdown_payload(
    payload: &SealedPayload,
) -> Result<(), AuthorizationError> {
    validate_event_text_size(
        "sealed message key ID",
        &payload.key_id,
        SEALED_PAYLOAD_KEY_ID_MAX_BYTES,
    )?;
    validate_event_payload_size(
        "sealed message ciphertext",
        &payload.bytes,
        SEALED_MESSAGE_MARKDOWN_MAX_BYTES,
    )?;
    validate_event_payload_size(
        "sealed message nonce",
        &payload.nonce,
        SEALED_PAYLOAD_NONCE_MAX_BYTES,
    )?;
    validate_event_payload_size(
        "sealed message aad",
        &payload.aad,
        SEALED_PAYLOAD_AAD_MAX_BYTES,
    )
}

pub(crate) fn validate_event_text_size(
    label: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), AuthorizationError> {
    let actual_bytes = value.len();
    if actual_bytes > max_bytes {
        return Err(AuthorizationError::EventPayloadTooLarge {
            label,
            actual_bytes,
            max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn validate_event_text_required(
    label: &'static str,
    value: &str,
) -> Result<(), AuthorizationError> {
    if value.trim().is_empty() {
        return Err(AuthorizationError::EventPayloadRequired { label });
    }
    Ok(())
}

pub(crate) fn validate_event_payload_size(
    label: &'static str,
    bytes: &[u8],
    max_bytes: usize,
) -> Result<(), AuthorizationError> {
    if bytes.len() > max_bytes {
        return Err(AuthorizationError::EventPayloadTooLarge {
            label,
            actual_bytes: bytes.len(),
            max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn validate_event_u64_size(
    label: &'static str,
    actual_bytes: u64,
    max_bytes: u64,
) -> Result<(), AuthorizationError> {
    if actual_bytes > max_bytes {
        return Err(AuthorizationError::EventPayloadTooLarge {
            label,
            actual_bytes: usize::try_from(actual_bytes).unwrap_or(usize::MAX),
            max_bytes: usize::try_from(max_bytes).unwrap_or(usize::MAX),
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Action {
    ManagePrivilegedRoles,
    InviteMember,
    RedeemWorkspacePeerInvite,
    ManageWorkspaceSettings,
    ManageJoinRequests,
    UpdateMemberRole,
    RemoveMember,
    CreateChannel,
    RotateContentKey,
    ManageOpenMlsGroup,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::ManagePrivilegedRoles => "manage_privileged_roles",
            Self::InviteMember => "invite_member",
            Self::RedeemWorkspacePeerInvite => "redeem_workspace_peer_invite",
            Self::ManageWorkspaceSettings => "manage_workspace_settings",
            Self::ManageJoinRequests => "manage_join_requests",
            Self::UpdateMemberRole => "update_member_role",
            Self::RemoveMember => "remove_member",
            Self::CreateChannel => "create_channel",
            Self::RotateContentKey => "rotate_content_key",
            Self::ManageOpenMlsGroup => "manage_openmls_group",
        }
    }
}

pub(crate) fn require_role(role: WorkspaceRole, action: Action) -> Result<(), AuthorizationError> {
    let allowed = match action {
        Action::ManagePrivilegedRoles => role == WorkspaceRole::Owner,
        Action::InviteMember => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
        Action::ManageWorkspaceSettings => {
            matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin)
        }
        Action::ManageJoinRequests => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
        Action::UpdateMemberRole => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
        Action::RemoveMember => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
        Action::CreateChannel | Action::RedeemWorkspacePeerInvite => matches!(
            role,
            WorkspaceRole::Owner | WorkspaceRole::Admin | WorkspaceRole::Member
        ),
        Action::RotateContentKey => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
        Action::ManageOpenMlsGroup => matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin),
    };

    if allowed {
        Ok(())
    } else {
        Err(AuthorizationError::InsufficientRole {
            role,
            action: action.label(),
        })
    }
}
