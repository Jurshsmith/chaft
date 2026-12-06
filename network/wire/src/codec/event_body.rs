use chaft_types::{
    AttachmentRef, ChannelId, ContentKeyScope, DeviceId, DeviceKeyPackageId, EncryptedBlobRef,
    EventBody, EventId, MessageId, PersonId, ReplicaStorageClass, SealedPayload,
    ThresholdGovernanceAction,
};

use super::enums::{
    access_policy_from_wire, access_policy_to_wire, encryption_from_wire, encryption_to_wire,
    invite_resolution_from_wire, invite_resolution_to_wire, join_request_resolution_from_wire,
    join_request_resolution_to_wire, role_from_wire, role_to_wire,
};
use crate::{WireError, messages::*};

fn encode_content_key_scope(scope: &ContentKeyScope) -> WireContentKeyScope {
    let kind = match scope {
        ContentKeyScope::Workspace => {
            wire_content_key_scope::Kind::Workspace(WireWorkspaceScope {})
        }
        ContentKeyScope::Channel { channel_id } => {
            wire_content_key_scope::Kind::ChannelId(channel_id.0.clone())
        }
    };
    WireContentKeyScope { kind: Some(kind) }
}

fn decode_content_key_scope(scope: WireContentKeyScope) -> Result<ContentKeyScope, WireError> {
    match scope.kind.ok_or(WireError::ContentKeyScopeMissing)? {
        wire_content_key_scope::Kind::Workspace(_) => Ok(ContentKeyScope::Workspace),
        wire_content_key_scope::Kind::ChannelId(channel_id) => Ok(ContentKeyScope::Channel {
            channel_id: ChannelId(channel_id),
        }),
    }
}

fn encode_encrypted_blob_ref(encryption: &EncryptedBlobRef) -> WireEncryptedBlobRef {
    WireEncryptedBlobRef {
        mode: encryption_to_wire(&encryption.mode),
        key_id: encryption.key_id.clone(),
        nonce: encryption.nonce.clone(),
        aad: encryption.aad.clone(),
        plaintext_byte_len: encryption.plaintext_byte_len,
    }
}

fn decode_encrypted_blob_ref(
    encryption: WireEncryptedBlobRef,
) -> Result<EncryptedBlobRef, WireError> {
    Ok(EncryptedBlobRef {
        mode: encryption_from_wire(encryption.mode)?,
        key_id: encryption.key_id,
        nonce: encryption.nonce,
        aad: encryption.aad,
        plaintext_byte_len: encryption.plaintext_byte_len,
    })
}

fn encode_sealed_payload(payload: &SealedPayload) -> WireSealedPayload {
    WireSealedPayload {
        mode: encryption_to_wire(&payload.mode),
        key_id: payload.key_id.clone(),
        nonce: payload.nonce.clone(),
        aad: payload.aad.clone(),
        bytes: payload.bytes.clone(),
    }
}

fn decode_sealed_payload(payload: WireSealedPayload) -> Result<SealedPayload, WireError> {
    Ok(SealedPayload {
        mode: encryption_from_wire(payload.mode)?,
        key_id: payload.key_id,
        nonce: payload.nonce,
        aad: payload.aad,
        bytes: payload.bytes,
    })
}

fn encode_attachment(attachment: &AttachmentRef) -> WireAttachmentRef {
    WireAttachmentRef {
        blob_hash: attachment.blob_hash.clone(),
        media_type: attachment.media_type.clone(),
        byte_len: attachment.byte_len,
        display_name: attachment.display_name.clone(),
        encryption: attachment
            .encryption
            .as_ref()
            .map(encode_encrypted_blob_ref),
        attachment_id: attachment.attachment_id.clone(),
    }
}

fn decode_attachment(attachment: WireAttachmentRef) -> Result<AttachmentRef, WireError> {
    Ok(AttachmentRef {
        blob_hash: attachment.blob_hash,
        media_type: attachment.media_type,
        byte_len: attachment.byte_len,
        display_name: attachment.display_name,
        attachment_id: attachment.attachment_id,
        encryption: attachment
            .encryption
            .map(decode_encrypted_blob_ref)
            .transpose()?,
    })
}

fn encode_attachments(attachments: &[AttachmentRef]) -> Vec<WireAttachmentRef> {
    attachments.iter().map(encode_attachment).collect()
}

fn decode_attachments(
    attachments: Vec<WireAttachmentRef>,
) -> Result<Vec<AttachmentRef>, WireError> {
    attachments.into_iter().map(decode_attachment).collect()
}

pub(crate) fn encode_threshold_governance_action(
    action: &ThresholdGovernanceAction,
) -> WireThresholdGovernanceAction {
    let kind = match action {
        ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id,
        } => wire_threshold_governance_action::Kind::TransferRootOwnership(
            WireTransferRootOwnershipAction {
                new_owner_device_id: new_owner_device_id.0.clone(),
            },
        ),
        ThresholdGovernanceAction::EmergencyGuardianRecovery {
            target_device_id,
            recovery_public_key,
        } => wire_threshold_governance_action::Kind::EmergencyGuardianRecovery(
            WireEmergencyGuardianRecoveryAction {
                target_device_id: target_device_id.0.clone(),
                recovery_public_key: recovery_public_key.clone(),
            },
        ),
    };
    WireThresholdGovernanceAction { kind: Some(kind) }
}

pub(crate) fn decode_threshold_governance_action(
    action: Option<WireThresholdGovernanceAction>,
) -> Result<ThresholdGovernanceAction, WireError> {
    let action = action.ok_or(WireError::ThresholdGovernanceActionMissing)?;
    match action
        .kind
        .ok_or(WireError::ThresholdGovernanceActionMissing)?
    {
        wire_threshold_governance_action::Kind::TransferRootOwnership(inner) => {
            Ok(ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: DeviceId(inner.new_owner_device_id),
            })
        }
        wire_threshold_governance_action::Kind::EmergencyGuardianRecovery(inner) => {
            Ok(ThresholdGovernanceAction::EmergencyGuardianRecovery {
                target_device_id: DeviceId(inner.target_device_id),
                recovery_public_key: inner.recovery_public_key,
            })
        }
    }
}

pub(crate) fn encode_event_body(body: &EventBody) -> WireEventBody {
    use wire_event_body::Kind;

    let kind = match body {
        EventBody::WorkspaceCreated { name } => {
            Kind::WorkspaceCreated(WireWorkspaceCreated { name: name.clone() })
        }
        EventBody::WorkspaceDetailsUpdated { name } => {
            Kind::WorkspaceDetailsUpdated(WireWorkspaceDetailsUpdated { name: name.clone() })
        }
        EventBody::WorkspaceDeleted { .. } => Kind::WorkspaceDeleted(WireWorkspaceDeleted {}),
        EventBody::MemberInvited {
            invitee_device_id,
            role,
        } => Kind::MemberInvited(WireMemberInvited {
            invitee_device_id: invitee_device_id.0.clone(),
            role: role_to_wire(*role),
        }),
        EventBody::MemberRoleUpdated {
            member_device_id,
            role,
        } => Kind::MemberRoleUpdated(WireMemberRoleUpdated {
            member_device_id: member_device_id.0.clone(),
            role: role_to_wire(*role),
        }),
        EventBody::WorkspaceAccessPolicyUpdated { policy } => {
            Kind::WorkspaceAccessPolicyUpdated(WireWorkspaceAccessPolicyUpdated {
                policy: access_policy_to_wire(*policy),
            })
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
        } => Kind::WorkspaceInviteRecorded(WireWorkspaceInviteRecorded {
            invite_id: invite_id.clone(),
            invitee_device_id: invitee_device_id.0.clone(),
            display_name: display_name.clone(),
            role: role_to_wire(*role),
            request_id: request_id.clone(),
            expires_at: expires_at.clone(),
            approval_policy: approval_policy.clone(),
            sync_expectation: sync_expectation.clone(),
        }),
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id,
            display_name,
            role,
            expires_at,
            capability_public_key,
            sync_expectation,
            max_claims,
        } => Kind::WorkspaceInviteCapabilityCreated(WireWorkspaceInviteCapabilityCreated {
            invite_id: invite_id.clone(),
            display_name: display_name.clone(),
            role: role_to_wire(*role),
            expires_at: expires_at.clone(),
            capability_public_key: capability_public_key.clone(),
            sync_expectation: sync_expectation.clone(),
            max_claims: *max_claims,
        }),
        EventBody::WorkspaceInviteClaimed {
            invite_id,
            invitee_device_id,
            request_id,
        } => Kind::WorkspaceInviteClaimed(WireWorkspaceInviteClaimed {
            invite_id: invite_id.clone(),
            invitee_device_id: invitee_device_id.0.clone(),
            request_id: request_id.clone(),
        }),
        EventBody::WorkspacePeerInviteCreated {
            invite_id,
            display_name,
            expires_at,
            capability_public_key,
        } => Kind::WorkspacePeerInviteCreated(WireWorkspacePeerInviteCreated {
            invite_id: invite_id.clone(),
            display_name: display_name.clone(),
            expires_at: expires_at.clone(),
            capability_public_key: capability_public_key.clone(),
        }),
        EventBody::WorkspacePeerInviteRedeemed {
            invite_id,
            request_id,
            invitee_device_id,
            redeemed_at_ms,
            proof_json,
        } => Kind::WorkspacePeerInviteRedeemed(WireWorkspacePeerInviteRedeemed {
            invite_id: invite_id.clone(),
            request_id: request_id.clone(),
            invitee_device_id: invitee_device_id.0.clone(),
            redeemed_at_ms: *redeemed_at_ms,
            proof_json: proof_json.clone(),
        }),
        EventBody::WorkspaceInviteResolved {
            invite_id,
            resolution,
        } => Kind::WorkspaceInviteResolved(WireWorkspaceInviteResolved {
            invite_id: invite_id.clone(),
            resolution: invite_resolution_to_wire(*resolution),
        }),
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
        } => Kind::WorkspaceJoinRequestRecorded(WireWorkspaceJoinRequestRecorded {
            request_id: request_id.clone(),
            requester_device_id: requester_device_id.0.clone(),
            display_name: display_name.clone(),
            note: note.clone(),
            source_type: source_type.clone(),
            source_invite_id: source_invite_id.clone(),
            source_display_name: source_display_name.clone(),
            source_approval_policy: source_approval_policy.clone(),
            response_peer_endpoint: response_peer_endpoint.clone(),
        }),
        EventBody::WorkspaceJoinRequestResolved {
            request_id,
            resolution,
        } => Kind::WorkspaceJoinRequestResolved(WireWorkspaceJoinRequestResolved {
            request_id: request_id.clone(),
            resolution: join_request_resolution_to_wire(*resolution),
        }),
        EventBody::MemberRemoved { removed_device_id } => Kind::MemberRemoved(WireMemberRemoved {
            removed_device_id: removed_device_id.0.clone(),
        }),
        EventBody::ChannelCreated {
            channel_id,
            name,
            is_private,
        } => Kind::ChannelCreated(WireChannelCreated {
            channel_id: channel_id.0.clone(),
            name: name.clone(),
            is_private: *is_private,
        }),
        EventBody::DirectMessageChannelCreated {
            channel_id,
            name,
            participant_device_ids,
        } => Kind::DirectMessageChannelCreated(WireDirectMessageChannelCreated {
            channel_id: channel_id.0.clone(),
            name: name.clone(),
            participant_device_ids: participant_device_ids
                .iter()
                .map(|device_id| device_id.0.clone())
                .collect(),
        }),
        EventBody::ChannelDetailsUpdated {
            channel_id,
            name,
            topic,
            archived,
        } => Kind::ChannelDetailsUpdated(WireChannelDetailsUpdated {
            channel_id: channel_id.0.clone(),
            name: name.clone(),
            topic: topic.clone(),
            archived: *archived,
        }),
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        } => Kind::ChannelMemberAdded(WireChannelMemberChanged {
            channel_id: channel_id.0.clone(),
            member_device_id: member_device_id.0.clone(),
        }),
        EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => Kind::ChannelMemberRemoved(WireChannelMemberChanged {
            channel_id: channel_id.0.clone(),
            member_device_id: member_device_id.0.clone(),
        }),
        EventBody::DeviceProfileUpdated {
            display_name,
            avatar_id,
        } => Kind::DeviceProfileUpdated(WireDeviceProfileUpdated {
            display_name: display_name.clone(),
            avatar_id: avatar_id.clone(),
        }),
        EventBody::PersonDeviceLinked {
            person_id,
            device_id,
        } => Kind::PersonDeviceLinked(WirePersonDeviceLinked {
            person_id: person_id.0.clone(),
            device_id: device_id.0.clone(),
        }),
        EventBody::PersonProfileUpdated {
            person_id,
            display_name,
            avatar_id,
        } => Kind::PersonProfileUpdated(WirePersonProfileUpdated {
            person_id: person_id.0.clone(),
            display_name: display_name.clone(),
            avatar_id: avatar_id.clone(),
        }),
        EventBody::DeviceKeyPackagePublished {
            key_package_id,
            protocol,
            key_package,
        } => Kind::DeviceKeyPackagePublished(WireDeviceKeyPackagePublished {
            key_package_id: key_package_id.0.clone(),
            protocol: protocol.clone(),
            key_package: key_package.clone(),
        }),
        EventBody::PeerEndpointPublished {
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            expires_at_ms,
            replica_storage_class,
            replica_retention_hint,
        } => Kind::PeerEndpointPublished(WirePeerEndpointPublished {
            endpoint_id: endpoint_id.clone(),
            endpoint: endpoint.clone(),
            transport: transport.clone(),
            is_backup_peer: *is_backup_peer,
            expires_at_ms: *expires_at_ms,
            replica_storage_class: replica_storage_class
                .map(|storage_class| storage_class.as_str().to_owned()),
            replica_retention_hint: replica_retention_hint.clone(),
        }),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id,
            invitee_key_package_id,
            invitee_key_package_ref,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            welcome,
            ratchet_tree,
        } => Kind::OpenMlsWorkspaceGroupMemberAdded(WireOpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: invitee_device_id.0.clone(),
            invitee_key_package_id: invitee_key_package_id.0.clone(),
            invitee_key_package_ref: invitee_key_package_ref.clone(),
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            welcome: welcome.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            ratchet_tree,
        } => Kind::OpenMlsWorkspaceGroupMemberRemoved(WireOpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id: removed_device_id.0.clone(),
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            invitee_key_package_id,
            invitee_key_package_ref,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            welcome,
            ratchet_tree,
        } => Kind::OpenMlsChannelGroupMemberAdded(WireOpenMlsChannelGroupMemberAdded {
            channel_id: channel_id.0.clone(),
            invitee_device_id: invitee_device_id.0.clone(),
            invitee_key_package_id: invitee_key_package_id.0.clone(),
            invitee_key_package_ref: invitee_key_package_ref.clone(),
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            welcome: welcome.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            ratchet_tree,
        } => Kind::OpenMlsChannelGroupMemberRemoved(WireOpenMlsChannelGroupMemberRemoved {
            channel_id: channel_id.0.clone(),
            removed_device_id: removed_device_id.0.clone(),
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::OpenMlsWorkspaceGroupSelfUpdated {
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            ratchet_tree,
        } => Kind::OpenMlsWorkspaceGroupSelfUpdated(WireOpenMlsWorkspaceGroupSelfUpdated {
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::OpenMlsChannelGroupSelfUpdated {
            channel_id,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            commit,
            ratchet_tree,
        } => Kind::OpenMlsChannelGroupSelfUpdated(WireOpenMlsChannelGroupSelfUpdated {
            channel_id: channel_id.0.clone(),
            protocol: protocol.clone(),
            ciphersuite: ciphersuite.clone(),
            group_id: group_id.clone(),
            epoch: *epoch,
            commit: commit.clone(),
            ratchet_tree: ratchet_tree.clone(),
        }),
        EventBody::ContentKeyEpochPublished {
            scope,
            epoch,
            key_id,
            previous_key_id,
            algorithm,
        } => Kind::ContentKeyEpochPublished(WireContentKeyEpochPublished {
            scope: Some(encode_content_key_scope(scope)),
            epoch: *epoch,
            key_id: key_id.clone(),
            previous_key_id: previous_key_id.clone(),
            algorithm: algorithm.clone(),
        }),
        EventBody::MessageCreated {
            message_id,
            markdown,
            attachments,
        } => Kind::MessageCreated(WireMessageCreated {
            message_id: message_id.0.clone(),
            markdown: markdown.clone(),
            attachments: encode_attachments(attachments),
        }),
        EventBody::MessageReplyCreated {
            message_id,
            reply_to_message_id,
            markdown,
            attachments,
        } => Kind::MessageReplyCreated(WireMessageReplyCreated {
            message_id: message_id.0.clone(),
            reply_to_message_id: reply_to_message_id.0.clone(),
            markdown: markdown.clone(),
            attachments: encode_attachments(attachments),
        }),
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown,
            attachments,
        } => Kind::MessageCreatedEncrypted(WireMessageCreatedEncrypted {
            message_id: message_id.0.clone(),
            sealed_markdown: Some(encode_sealed_payload(sealed_markdown)),
            attachments: encode_attachments(attachments),
        }),
        EventBody::MessageReplyCreatedEncrypted {
            message_id,
            reply_to_message_id,
            sealed_markdown,
            attachments,
        } => Kind::MessageReplyCreatedEncrypted(WireMessageReplyCreatedEncrypted {
            message_id: message_id.0.clone(),
            reply_to_message_id: reply_to_message_id.0.clone(),
            sealed_markdown: Some(encode_sealed_payload(sealed_markdown)),
            attachments: encode_attachments(attachments),
        }),
        EventBody::MessageEdited {
            message_id,
            markdown,
        } => Kind::MessageEdited(WireMessageEdited {
            message_id: message_id.0.clone(),
            markdown: markdown.clone(),
        }),
        EventBody::MessageEditedEncrypted {
            message_id,
            sealed_markdown,
        } => Kind::MessageEditedEncrypted(WireMessageEditedEncrypted {
            message_id: message_id.0.clone(),
            sealed_markdown: Some(encode_sealed_payload(sealed_markdown)),
        }),
        EventBody::MessageDeleted { message_id } => Kind::MessageDeleted(WireMessageDeleted {
            message_id: message_id.0.clone(),
        }),
        EventBody::ReactionAdded {
            message_id,
            reaction,
        } => Kind::ReactionAdded(WireReactionAdded {
            message_id: message_id.0.clone(),
            reaction: reaction.clone(),
        }),
        EventBody::ReactionRemoved {
            message_id,
            reaction,
        } => Kind::ReactionRemoved(WireReactionRemoved {
            message_id: message_id.0.clone(),
            reaction: reaction.clone(),
        }),
        EventBody::ReadMarkerUpdated {
            channel_id,
            event_id,
        } => Kind::ReadMarkerUpdated(WireReadMarkerUpdated {
            channel_id: channel_id.0.clone(),
            event_id: event_id.0.clone(),
        }),
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id,
            threshold,
            guardian_device_ids,
            group_verifying_key,
            guardian_public_shares,
            governance_epoch,
        } => Kind::ThresholdGovernancePolicyConfigured(WireThresholdGovernancePolicyConfigured {
            policy_id: policy_id.clone(),
            threshold: *threshold,
            guardian_device_ids: guardian_device_ids
                .iter()
                .map(|device_id| device_id.0.clone())
                .collect(),
            group_verifying_key: group_verifying_key.clone(),
            guardian_public_shares: guardian_public_shares.clone(),
            governance_epoch: *governance_epoch,
        }),
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id,
            action,
            governance_epoch,
            expires_at_ms,
        } => Kind::ThresholdGovernanceProposalCreated(WireThresholdGovernanceProposalCreated {
            proposal_id: proposal_id.clone(),
            action: Some(encode_threshold_governance_action(action)),
            governance_epoch: *governance_epoch,
            expires_at_ms: *expires_at_ms,
        }),
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id,
            guardian_device_id,
            commitment_and_share,
            governance_epoch,
        } => Kind::ThresholdGovernanceShareSubmitted(WireThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.clone(),
            guardian_device_id: guardian_device_id.0.clone(),
            commitment_and_share: commitment_and_share.clone(),
            governance_epoch: *governance_epoch,
        }),
        EventBody::ThresholdGovernanceFinalized {
            proposal_id,
            action,
            aggregate_signature,
            governance_epoch,
        } => Kind::ThresholdGovernanceFinalized(WireThresholdGovernanceFinalized {
            proposal_id: proposal_id.clone(),
            action: Some(encode_threshold_governance_action(action)),
            aggregate_signature: aggregate_signature.clone(),
            governance_epoch: *governance_epoch,
        }),
    };

    WireEventBody { kind: Some(kind) }
}

pub(crate) fn decode_event_body(body: WireEventBody) -> Result<EventBody, WireError> {
    use wire_event_body::Kind;

    match body.kind.ok_or(WireError::EventBodyKindMissing)? {
        Kind::WorkspaceCreated(body) => Ok(EventBody::WorkspaceCreated { name: body.name }),
        Kind::WorkspaceDetailsUpdated(body) => {
            Ok(EventBody::WorkspaceDetailsUpdated { name: body.name })
        }
        Kind::WorkspaceDeleted(_) => Ok(EventBody::WorkspaceDeleted {}),
        Kind::MemberInvited(body) => Ok(EventBody::MemberInvited {
            invitee_device_id: DeviceId(body.invitee_device_id),
            role: role_from_wire(body.role)?,
        }),
        Kind::MemberRoleUpdated(body) => Ok(EventBody::MemberRoleUpdated {
            member_device_id: DeviceId(body.member_device_id),
            role: role_from_wire(body.role)?,
        }),
        Kind::WorkspaceAccessPolicyUpdated(body) => Ok(EventBody::WorkspaceAccessPolicyUpdated {
            policy: access_policy_from_wire(body.policy)?,
        }),
        Kind::WorkspaceInviteRecorded(body) => Ok(EventBody::WorkspaceInviteRecorded {
            invite_id: body.invite_id,
            invitee_device_id: DeviceId(body.invitee_device_id),
            display_name: body.display_name,
            role: role_from_wire(body.role)?,
            request_id: body.request_id,
            expires_at: body.expires_at,
            approval_policy: body.approval_policy,
            sync_expectation: body.sync_expectation,
        }),
        Kind::WorkspaceInviteCapabilityCreated(body) => {
            Ok(EventBody::WorkspaceInviteCapabilityCreated {
                invite_id: body.invite_id,
                display_name: body.display_name,
                role: role_from_wire(body.role)?,
                expires_at: body.expires_at,
                capability_public_key: body.capability_public_key,
                sync_expectation: body.sync_expectation,
                max_claims: body.max_claims,
            })
        }
        Kind::WorkspaceInviteClaimed(body) => Ok(EventBody::WorkspaceInviteClaimed {
            invite_id: body.invite_id,
            invitee_device_id: DeviceId(body.invitee_device_id),
            request_id: body.request_id,
        }),
        Kind::WorkspacePeerInviteCreated(body) => Ok(EventBody::WorkspacePeerInviteCreated {
            invite_id: body.invite_id,
            display_name: body.display_name,
            expires_at: body.expires_at,
            capability_public_key: body.capability_public_key,
        }),
        Kind::WorkspacePeerInviteRedeemed(body) => Ok(EventBody::WorkspacePeerInviteRedeemed {
            invite_id: body.invite_id,
            request_id: body.request_id,
            invitee_device_id: DeviceId(body.invitee_device_id),
            redeemed_at_ms: body.redeemed_at_ms,
            proof_json: body.proof_json,
        }),
        Kind::WorkspaceInviteResolved(body) => Ok(EventBody::WorkspaceInviteResolved {
            invite_id: body.invite_id,
            resolution: invite_resolution_from_wire(body.resolution)?,
        }),
        Kind::WorkspaceJoinRequestRecorded(body) => Ok(EventBody::WorkspaceJoinRequestRecorded {
            request_id: body.request_id,
            requester_device_id: DeviceId(body.requester_device_id),
            display_name: body.display_name,
            note: body.note,
            source_type: body.source_type,
            source_invite_id: body.source_invite_id,
            source_display_name: body.source_display_name,
            source_approval_policy: body.source_approval_policy,
            response_peer_endpoint: body.response_peer_endpoint,
        }),
        Kind::WorkspaceJoinRequestResolved(body) => Ok(EventBody::WorkspaceJoinRequestResolved {
            request_id: body.request_id,
            resolution: join_request_resolution_from_wire(body.resolution)?,
        }),
        Kind::MemberRemoved(body) => Ok(EventBody::MemberRemoved {
            removed_device_id: DeviceId(body.removed_device_id),
        }),
        Kind::ChannelCreated(body) => Ok(EventBody::ChannelCreated {
            channel_id: ChannelId(body.channel_id),
            name: body.name,
            is_private: body.is_private,
        }),
        Kind::DirectMessageChannelCreated(body) => Ok(EventBody::DirectMessageChannelCreated {
            channel_id: ChannelId(body.channel_id),
            name: body.name,
            participant_device_ids: body
                .participant_device_ids
                .into_iter()
                .map(DeviceId)
                .collect(),
        }),
        Kind::ChannelDetailsUpdated(body) => Ok(EventBody::ChannelDetailsUpdated {
            channel_id: ChannelId(body.channel_id),
            name: body.name,
            topic: body.topic,
            archived: body.archived,
        }),
        Kind::ChannelMemberAdded(body) => Ok(EventBody::ChannelMemberAdded {
            channel_id: ChannelId(body.channel_id),
            member_device_id: DeviceId(body.member_device_id),
        }),
        Kind::ChannelMemberRemoved(body) => Ok(EventBody::ChannelMemberRemoved {
            channel_id: ChannelId(body.channel_id),
            member_device_id: DeviceId(body.member_device_id),
        }),
        Kind::DeviceProfileUpdated(body) => Ok(EventBody::DeviceProfileUpdated {
            display_name: body.display_name,
            avatar_id: body.avatar_id,
        }),
        Kind::PersonDeviceLinked(body) => Ok(EventBody::PersonDeviceLinked {
            person_id: PersonId(body.person_id),
            device_id: DeviceId(body.device_id),
        }),
        Kind::PersonProfileUpdated(body) => Ok(EventBody::PersonProfileUpdated {
            person_id: PersonId(body.person_id),
            display_name: body.display_name,
            avatar_id: body.avatar_id,
        }),
        Kind::DeviceKeyPackagePublished(body) => Ok(EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId(body.key_package_id),
            protocol: body.protocol,
            key_package: body.key_package,
        }),
        Kind::PeerEndpointPublished(body) => {
            // Preserve raw optional strings without `.trim().is_empty()` mutation so wire codec
            // round-trips bijectively (`decode(encode(e)) == Ok(e)`).
            let replica_storage_class = body
                .replica_storage_class
                .map(|value| {
                    ReplicaStorageClass::from_wire(&value)
                        .ok_or(WireError::ReplicaStorageClass(value))
                })
                .transpose()?;
            Ok(EventBody::PeerEndpointPublished {
                endpoint_id: body.endpoint_id,
                endpoint: body.endpoint,
                transport: body.transport,
                is_backup_peer: body.is_backup_peer,
                expires_at_ms: body.expires_at_ms,
                replica_storage_class,
                replica_retention_hint: body.replica_retention_hint,
            })
        }
        Kind::OpenMlsWorkspaceGroupMemberAdded(body) => {
            Ok(EventBody::OpenMlsWorkspaceGroupMemberAdded {
                invitee_device_id: DeviceId(body.invitee_device_id),
                invitee_key_package_id: DeviceKeyPackageId(body.invitee_key_package_id),
                invitee_key_package_ref: body.invitee_key_package_ref,
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                welcome: body.welcome,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::OpenMlsWorkspaceGroupMemberRemoved(body) => {
            Ok(EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                removed_device_id: DeviceId(body.removed_device_id),
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::OpenMlsChannelGroupMemberAdded(body) => {
            Ok(EventBody::OpenMlsChannelGroupMemberAdded {
                channel_id: ChannelId(body.channel_id),
                invitee_device_id: DeviceId(body.invitee_device_id),
                invitee_key_package_id: DeviceKeyPackageId(body.invitee_key_package_id),
                invitee_key_package_ref: body.invitee_key_package_ref,
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                welcome: body.welcome,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::OpenMlsChannelGroupMemberRemoved(body) => {
            Ok(EventBody::OpenMlsChannelGroupMemberRemoved {
                channel_id: ChannelId(body.channel_id),
                removed_device_id: DeviceId(body.removed_device_id),
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::OpenMlsWorkspaceGroupSelfUpdated(body) => {
            Ok(EventBody::OpenMlsWorkspaceGroupSelfUpdated {
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::OpenMlsChannelGroupSelfUpdated(body) => {
            Ok(EventBody::OpenMlsChannelGroupSelfUpdated {
                channel_id: ChannelId(body.channel_id),
                protocol: body.protocol,
                ciphersuite: body.ciphersuite,
                group_id: body.group_id,
                epoch: body.epoch,
                commit: body.commit,
                ratchet_tree: body.ratchet_tree,
            })
        }
        Kind::ContentKeyEpochPublished(body) => Ok(EventBody::ContentKeyEpochPublished {
            scope: decode_content_key_scope(body.scope.ok_or(WireError::ContentKeyScopeMissing)?)?,
            epoch: body.epoch,
            key_id: body.key_id,
            previous_key_id: body.previous_key_id,
            algorithm: body.algorithm,
        }),
        Kind::MessageCreated(body) => Ok(EventBody::MessageCreated {
            message_id: MessageId(body.message_id),
            markdown: body.markdown,
            attachments: decode_attachments(body.attachments)?,
        }),
        Kind::MessageReplyCreated(body) => Ok(EventBody::MessageReplyCreated {
            message_id: MessageId(body.message_id),
            reply_to_message_id: MessageId(body.reply_to_message_id),
            markdown: body.markdown,
            attachments: decode_attachments(body.attachments)?,
        }),
        Kind::MessageCreatedEncrypted(body) => Ok(EventBody::MessageCreatedEncrypted {
            message_id: MessageId(body.message_id),
            sealed_markdown: decode_sealed_payload(
                body.sealed_markdown
                    .ok_or(WireError::SealedPayloadMissing)?,
            )?,
            attachments: decode_attachments(body.attachments)?,
        }),
        Kind::MessageReplyCreatedEncrypted(body) => Ok(EventBody::MessageReplyCreatedEncrypted {
            message_id: MessageId(body.message_id),
            reply_to_message_id: MessageId(body.reply_to_message_id),
            sealed_markdown: decode_sealed_payload(
                body.sealed_markdown
                    .ok_or(WireError::SealedPayloadMissing)?,
            )?,
            attachments: decode_attachments(body.attachments)?,
        }),
        Kind::MessageEdited(body) => Ok(EventBody::MessageEdited {
            message_id: MessageId(body.message_id),
            markdown: body.markdown,
        }),
        Kind::MessageEditedEncrypted(body) => Ok(EventBody::MessageEditedEncrypted {
            message_id: MessageId(body.message_id),
            sealed_markdown: decode_sealed_payload(
                body.sealed_markdown
                    .ok_or(WireError::SealedPayloadMissing)?,
            )?,
        }),
        Kind::MessageDeleted(body) => Ok(EventBody::MessageDeleted {
            message_id: MessageId(body.message_id),
        }),
        Kind::ReactionAdded(body) => Ok(EventBody::ReactionAdded {
            message_id: MessageId(body.message_id),
            reaction: body.reaction,
        }),
        Kind::ReactionRemoved(body) => Ok(EventBody::ReactionRemoved {
            message_id: MessageId(body.message_id),
            reaction: body.reaction,
        }),
        Kind::ReadMarkerUpdated(body) => Ok(EventBody::ReadMarkerUpdated {
            channel_id: ChannelId(body.channel_id),
            event_id: EventId(body.event_id),
        }),
        Kind::ThresholdGovernancePolicyConfigured(body) => {
            Ok(EventBody::ThresholdGovernancePolicyConfigured {
                policy_id: body.policy_id,
                threshold: body.threshold,
                guardian_device_ids: body.guardian_device_ids.into_iter().map(DeviceId).collect(),
                group_verifying_key: body.group_verifying_key,
                guardian_public_shares: body.guardian_public_shares,
                governance_epoch: body.governance_epoch,
            })
        }
        Kind::ThresholdGovernanceProposalCreated(body) => {
            Ok(EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: body.proposal_id,
                action: decode_threshold_governance_action(body.action)?,
                governance_epoch: body.governance_epoch,
                expires_at_ms: body.expires_at_ms,
            })
        }
        Kind::ThresholdGovernanceShareSubmitted(body) => {
            Ok(EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id: body.proposal_id,
                guardian_device_id: DeviceId(body.guardian_device_id),
                commitment_and_share: body.commitment_and_share,
                governance_epoch: body.governance_epoch,
            })
        }
        Kind::ThresholdGovernanceFinalized(body) => Ok(EventBody::ThresholdGovernanceFinalized {
            proposal_id: body.proposal_id,
            action: decode_threshold_governance_action(body.action)?,
            aggregate_signature: body.aggregate_signature,
            governance_epoch: body.governance_epoch,
        }),
    }
}
