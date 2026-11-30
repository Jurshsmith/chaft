use chaft_types::{
    AttachmentRef, ChannelId, ContentKeyScope, DeviceId, DeviceKeyPackageId, EncryptedBlobRef,
    EventBody, EventId, HybridTimestamp, MessageId, PayloadEncryption, PersonId,
    ReplicaStorageClass, SealedPayload, SignableEvent, SignedEvent, SignedTrustSnapshot,
    TrustSnapshot, TrustSnapshotChannel, TrustSnapshotEventChannel, TrustSnapshotMessage,
    TrustSnapshotPersonDeviceLink, TrustSnapshotRole, WorkspaceAccessPolicy, WorkspaceId,
    WorkspaceInviteResolution, WorkspaceJoinRequestResolution, WorkspaceRole,
};
use prost::Message;

use crate::{SYNC_FRAME_MAX_BYTES, WireError, messages::*};

fn role_to_wire(role: WorkspaceRole) -> i32 {
    match role {
        WorkspaceRole::Owner => WireWorkspaceRole::Owner as i32,
        WorkspaceRole::Admin => WireWorkspaceRole::Admin as i32,
        WorkspaceRole::Member => WireWorkspaceRole::Member as i32,
        WorkspaceRole::Guest => WireWorkspaceRole::Guest as i32,
    }
}

fn role_from_wire(role: i32) -> Result<WorkspaceRole, WireError> {
    match WireWorkspaceRole::try_from(role).map_err(|_| WireError::WorkspaceRole(role))? {
        WireWorkspaceRole::Owner => Ok(WorkspaceRole::Owner),
        WireWorkspaceRole::Admin => Ok(WorkspaceRole::Admin),
        WireWorkspaceRole::Member => Ok(WorkspaceRole::Member),
        WireWorkspaceRole::Guest => Ok(WorkspaceRole::Guest),
        WireWorkspaceRole::Unspecified => Err(WireError::WorkspaceRole(role)),
    }
}

fn access_policy_to_wire(policy: WorkspaceAccessPolicy) -> i32 {
    match policy {
        WorkspaceAccessPolicy::InviteOnly => WireWorkspaceAccessPolicy::InviteOnly as i32,
        WorkspaceAccessPolicy::RequestAccess => WireWorkspaceAccessPolicy::RequestAccess as i32,
        WorkspaceAccessPolicy::Discoverable => WireWorkspaceAccessPolicy::Discoverable as i32,
    }
}

fn access_policy_from_wire(policy: i32) -> Result<WorkspaceAccessPolicy, WireError> {
    match WireWorkspaceAccessPolicy::try_from(policy)
        .map_err(|_| WireError::WorkspaceAccessPolicy(policy))?
    {
        WireWorkspaceAccessPolicy::InviteOnly => Ok(WorkspaceAccessPolicy::InviteOnly),
        WireWorkspaceAccessPolicy::RequestAccess => Ok(WorkspaceAccessPolicy::RequestAccess),
        WireWorkspaceAccessPolicy::Discoverable => Ok(WorkspaceAccessPolicy::Discoverable),
        WireWorkspaceAccessPolicy::Unspecified => Err(WireError::WorkspaceAccessPolicy(policy)),
    }
}

fn invite_resolution_to_wire(resolution: WorkspaceInviteResolution) -> i32 {
    match resolution {
        WorkspaceInviteResolution::Revoked => WireWorkspaceInviteResolution::Revoked as i32,
    }
}

fn invite_resolution_from_wire(resolution: i32) -> Result<WorkspaceInviteResolution, WireError> {
    match WireWorkspaceInviteResolution::try_from(resolution)
        .map_err(|_| WireError::WorkspaceInviteResolution(resolution))?
    {
        WireWorkspaceInviteResolution::Revoked => Ok(WorkspaceInviteResolution::Revoked),
        WireWorkspaceInviteResolution::Unspecified => {
            Err(WireError::WorkspaceInviteResolution(resolution))
        }
    }
}

fn join_request_resolution_to_wire(resolution: WorkspaceJoinRequestResolution) -> i32 {
    match resolution {
        WorkspaceJoinRequestResolution::Approved => {
            WireWorkspaceJoinRequestResolution::Approved as i32
        }
        WorkspaceJoinRequestResolution::Declined => {
            WireWorkspaceJoinRequestResolution::Declined as i32
        }
        WorkspaceJoinRequestResolution::Revoked => {
            WireWorkspaceJoinRequestResolution::Revoked as i32
        }
    }
}

fn join_request_resolution_from_wire(
    resolution: i32,
) -> Result<WorkspaceJoinRequestResolution, WireError> {
    match WireWorkspaceJoinRequestResolution::try_from(resolution)
        .map_err(|_| WireError::WorkspaceJoinRequestResolution(resolution))?
    {
        WireWorkspaceJoinRequestResolution::Approved => {
            Ok(WorkspaceJoinRequestResolution::Approved)
        }
        WireWorkspaceJoinRequestResolution::Declined => {
            Ok(WorkspaceJoinRequestResolution::Declined)
        }
        WireWorkspaceJoinRequestResolution::Revoked => Ok(WorkspaceJoinRequestResolution::Revoked),
        WireWorkspaceJoinRequestResolution::Unspecified => {
            Err(WireError::WorkspaceJoinRequestResolution(resolution))
        }
    }
}

fn encryption_to_wire(mode: &PayloadEncryption) -> i32 {
    match mode {
        PayloadEncryption::DevelopmentPlaintext => {
            WirePayloadEncryption::DevelopmentPlaintext as i32
        }
        PayloadEncryption::Aes256GcmSiv => WirePayloadEncryption::Aes256GcmSiv as i32,
        PayloadEncryption::OpenMlsPending => WirePayloadEncryption::OpenMlsPending as i32,
    }
}

fn encryption_from_wire(mode: i32) -> Result<PayloadEncryption, WireError> {
    match WirePayloadEncryption::try_from(mode).map_err(|_| WireError::PayloadEncryption(mode))? {
        WirePayloadEncryption::DevelopmentPlaintext => Ok(PayloadEncryption::DevelopmentPlaintext),
        WirePayloadEncryption::Aes256GcmSiv => Ok(PayloadEncryption::Aes256GcmSiv),
        WirePayloadEncryption::OpenMlsPending => Ok(PayloadEncryption::OpenMlsPending),
        WirePayloadEncryption::Unspecified => Err(WireError::PayloadEncryption(mode)),
    }
}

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

fn encode_event_body(body: &EventBody) -> WireEventBody {
    use wire_event_body::Kind;

    let kind = match body {
        EventBody::WorkspaceCreated { name } => {
            Kind::WorkspaceCreated(WireWorkspaceCreated { name: name.clone() })
        }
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
    };

    WireEventBody { kind: Some(kind) }
}

fn decode_event_body(body: WireEventBody) -> Result<EventBody, WireError> {
    use wire_event_body::Kind;

    match body.kind.ok_or(WireError::EventBodyKindMissing)? {
        Kind::WorkspaceCreated(body) => Ok(EventBody::WorkspaceCreated { name: body.name }),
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
            let replica_storage_class = body
                .replica_storage_class
                .filter(|value| !value.trim().is_empty())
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
                replica_retention_hint: body
                    .replica_retention_hint
                    .filter(|value| !value.trim().is_empty()),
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
                    .ok_or(WireError::EventBodyKindMissing)?,
            )?,
            attachments: decode_attachments(body.attachments)?,
        }),
        Kind::MessageReplyCreatedEncrypted(body) => Ok(EventBody::MessageReplyCreatedEncrypted {
            message_id: MessageId(body.message_id),
            reply_to_message_id: MessageId(body.reply_to_message_id),
            sealed_markdown: decode_sealed_payload(
                body.sealed_markdown
                    .ok_or(WireError::EventBodyKindMissing)?,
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
                    .ok_or(WireError::EventBodyKindMissing)?,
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
    }
}

pub fn encode_event_envelope(event: &SignedEvent) -> WireEventEnvelope {
    WireEventEnvelope {
        event_id: event.event_id.0.clone(),
        workspace_id: event.event.workspace_id.0.clone(),
        channel_id: event.event.channel_id.as_ref().map(|id| id.0.clone()),
        author_device_id: event.event.author_device_id.0.clone(),
        physical_ms: event.event.timestamp.physical_ms,
        logical: event.event.timestamp.logical,
        parent_ids: event
            .event
            .parents
            .iter()
            .map(|id| id.0.as_bytes().to_vec())
            .collect(),
        body_json: Vec::new(),
        signature: event.signature.clone(),
        author_public_key: event.author_public_key.clone(),
        body: Some(encode_event_body(&event.event.body)),
        schema_version: (event.event.schema_version != 1).then_some(event.event.schema_version),
        raw_signable_bytes: None,
    }
}

pub fn encode_event(event: &SignedEvent) -> Vec<u8> {
    encode_event_envelope(event).encode_to_vec()
}

pub fn decode_wire_envelope(bytes: &[u8]) -> Result<WireEventEnvelope, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireEventEnvelope::decode(bytes)?)
}

pub fn decode_event_envelope(wire: WireEventEnvelope) -> Result<SignedEvent, WireError> {
    let body = match wire.body {
        Some(body) => decode_event_body(body)?,
        None => serde_json::from_slice::<EventBody>(&wire.body_json)?,
    };
    let event = SignableEvent {
        schema_version: wire.schema_version.unwrap_or(1),
        workspace_id: WorkspaceId(wire.workspace_id),
        channel_id: wire.channel_id.map(ChannelId),
        author_device_id: DeviceId(wire.author_device_id),
        timestamp: HybridTimestamp {
            physical_ms: wire.physical_ms,
            logical: wire.logical,
        },
        parents: wire
            .parent_ids
            .into_iter()
            .map(|id| EventId(String::from_utf8_lossy(&id).into_owned()))
            .collect(),
        body,
    };
    let recomputed =
        SignedEvent::from_author_signature(event, wire.author_public_key, wire.signature);
    if recomputed.event_id.0 != wire.event_id {
        return Err(WireError::EventIdMismatch {
            expected: wire.event_id,
            actual: recomputed.event_id.0,
        });
    }

    Ok(recomputed)
}

pub fn decode_event(bytes: &[u8]) -> Result<SignedEvent, WireError> {
    decode_event_envelope(decode_wire_envelope(bytes)?)
}

fn encode_trust_snapshot_role(role: &TrustSnapshotRole) -> WireTrustSnapshotRole {
    WireTrustSnapshotRole {
        device_id: role.device_id.0.clone(),
        role: role_to_wire(role.role),
    }
}

fn decode_trust_snapshot_role(role: WireTrustSnapshotRole) -> Result<TrustSnapshotRole, WireError> {
    Ok(TrustSnapshotRole {
        device_id: DeviceId(role.device_id),
        role: role_from_wire(role.role)?,
    })
}

fn encode_trust_snapshot_channel(channel: &TrustSnapshotChannel) -> WireTrustSnapshotChannel {
    WireTrustSnapshotChannel {
        channel_id: channel.channel_id.0.clone(),
        is_private: channel.is_private,
        creator_device_id: channel.creator_device_id.0.clone(),
        member_device_ids: channel
            .member_device_ids
            .iter()
            .map(|device_id| device_id.0.clone())
            .collect(),
    }
}

fn decode_trust_snapshot_channel(channel: WireTrustSnapshotChannel) -> TrustSnapshotChannel {
    TrustSnapshotChannel {
        channel_id: ChannelId(channel.channel_id),
        is_private: channel.is_private,
        creator_device_id: DeviceId(channel.creator_device_id),
        member_device_ids: channel
            .member_device_ids
            .into_iter()
            .map(DeviceId)
            .collect(),
    }
}

fn encode_trust_snapshot_message(message: &TrustSnapshotMessage) -> WireTrustSnapshotMessage {
    WireTrustSnapshotMessage {
        message_id: message.message_id.0.clone(),
        channel_id: message.channel_id.0.clone(),
        author_device_id: message
            .author_device_id
            .as_ref()
            .map(|device_id| device_id.0.clone()),
    }
}

fn decode_trust_snapshot_message(message: WireTrustSnapshotMessage) -> TrustSnapshotMessage {
    TrustSnapshotMessage {
        message_id: MessageId(message.message_id),
        channel_id: ChannelId(message.channel_id),
        author_device_id: message.author_device_id.map(DeviceId),
    }
}

fn encode_trust_snapshot_event_channel(
    event_channel: &TrustSnapshotEventChannel,
) -> WireTrustSnapshotEventChannel {
    WireTrustSnapshotEventChannel {
        event_id: event_channel.event_id.0.clone(),
        channel_id: event_channel.channel_id.0.clone(),
    }
}

fn decode_trust_snapshot_event_channel(
    event_channel: WireTrustSnapshotEventChannel,
) -> TrustSnapshotEventChannel {
    TrustSnapshotEventChannel {
        event_id: EventId(event_channel.event_id),
        channel_id: ChannelId(event_channel.channel_id),
    }
}

fn encode_trust_snapshot_person_device_link(
    link: &TrustSnapshotPersonDeviceLink,
) -> WireTrustSnapshotPersonDeviceLink {
    WireTrustSnapshotPersonDeviceLink {
        person_id: link.person_id.0.clone(),
        device_id: link.device_id.0.clone(),
    }
}

fn decode_trust_snapshot_person_device_link(
    link: WireTrustSnapshotPersonDeviceLink,
) -> TrustSnapshotPersonDeviceLink {
    TrustSnapshotPersonDeviceLink {
        person_id: PersonId(link.person_id),
        device_id: DeviceId(link.device_id),
    }
}

fn encode_trust_snapshot_inner(snapshot: &TrustSnapshot) -> WireTrustSnapshot {
    WireTrustSnapshot {
        schema_version: snapshot.schema_version,
        workspace_id: snapshot.workspace_id.0.clone(),
        root_event_id: snapshot.root_event_id.0.clone(),
        root_author_device_id: snapshot.root_author_device_id.0.clone(),
        roles: snapshot
            .roles
            .iter()
            .map(encode_trust_snapshot_role)
            .collect(),
        channels: snapshot
            .channels
            .iter()
            .map(encode_trust_snapshot_channel)
            .collect(),
        messages: snapshot
            .messages
            .iter()
            .map(encode_trust_snapshot_message)
            .collect(),
        event_channels: snapshot
            .event_channels
            .iter()
            .map(encode_trust_snapshot_event_channel)
            .collect(),
        person_device_links: snapshot
            .person_device_links
            .iter()
            .map(encode_trust_snapshot_person_device_link)
            .collect(),
    }
}

fn decode_trust_snapshot_inner(snapshot: WireTrustSnapshot) -> Result<TrustSnapshot, WireError> {
    Ok(TrustSnapshot {
        schema_version: snapshot.schema_version,
        workspace_id: WorkspaceId(snapshot.workspace_id),
        root_event_id: EventId(snapshot.root_event_id),
        root_author_device_id: DeviceId(snapshot.root_author_device_id),
        roles: snapshot
            .roles
            .into_iter()
            .map(decode_trust_snapshot_role)
            .collect::<Result<Vec<_>, _>>()?,
        channels: snapshot
            .channels
            .into_iter()
            .map(decode_trust_snapshot_channel)
            .collect(),
        messages: snapshot
            .messages
            .into_iter()
            .map(decode_trust_snapshot_message)
            .collect(),
        event_channels: snapshot
            .event_channels
            .into_iter()
            .map(decode_trust_snapshot_event_channel)
            .collect(),
        person_device_links: snapshot
            .person_device_links
            .into_iter()
            .map(decode_trust_snapshot_person_device_link)
            .collect(),
    })
}

fn looks_like_json(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| *byte == b'{')
}

pub fn encode_trust_snapshot(snapshot: &SignedTrustSnapshot) -> Vec<u8> {
    encode_trust_snapshot_envelope(snapshot).encode_to_vec()
}

pub fn encode_trust_snapshot_envelope(snapshot: &SignedTrustSnapshot) -> WireSignedTrustSnapshot {
    WireSignedTrustSnapshot {
        snapshot: Some(encode_trust_snapshot_inner(&snapshot.snapshot)),
        root_event: Some(encode_event_envelope(&snapshot.root_event)),
        author_public_key: snapshot.author_public_key.clone(),
        signature: snapshot.signature.clone(),
    }
}

pub fn decode_trust_snapshot_envelope(
    wire: WireSignedTrustSnapshot,
) -> Result<SignedTrustSnapshot, WireError> {
    Ok(SignedTrustSnapshot {
        snapshot: decode_trust_snapshot_inner(
            wire.snapshot
                .ok_or(WireError::TrustSnapshotFieldMissing("snapshot"))?,
        )?,
        root_event: decode_event_envelope(
            wire.root_event
                .ok_or(WireError::TrustSnapshotFieldMissing("root_event"))?,
        )?,
        author_public_key: wire.author_public_key,
        signature: wire.signature,
    })
}

pub fn decode_trust_snapshot(bytes: &[u8]) -> Result<SignedTrustSnapshot, WireError> {
    validate_sync_frame_len(bytes.len())?;
    if looks_like_json(bytes) {
        return serde_json::from_slice(bytes).map_err(WireError::TrustSnapshot);
    }

    decode_trust_snapshot_envelope(WireSignedTrustSnapshot::decode(bytes)?)
}

pub fn encode_sync_request(request: &WireSyncRequest) -> Vec<u8> {
    request.encode_to_vec()
}

pub fn decode_sync_request(bytes: &[u8]) -> Result<WireSyncRequest, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireSyncRequest::decode(bytes)?)
}

pub fn encode_sync_response(response: &WireSyncResponse) -> Vec<u8> {
    response.encode_to_vec()
}

pub fn decode_sync_response(bytes: &[u8]) -> Result<WireSyncResponse, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireSyncResponse::decode(bytes)?)
}

fn validate_sync_frame_len(len: usize) -> Result<(), WireError> {
    if len <= SYNC_FRAME_MAX_BYTES {
        return Ok(());
    }

    Err(WireError::SyncFrameTooLarge {
        len,
        max: SYNC_FRAME_MAX_BYTES,
    })
}
