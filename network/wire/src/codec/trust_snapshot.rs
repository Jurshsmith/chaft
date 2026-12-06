use chaft_types::{
    ChannelId, DeviceId, EventId, MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION, MessageId,
    PersonId, SignedTrustSnapshot, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotEventChannel, TrustSnapshotInvite, TrustSnapshotJoinRequest,
    TrustSnapshotMessage, TrustSnapshotPersonDeviceLink, TrustSnapshotRole,
    TrustSnapshotThresholdPolicy, TrustSnapshotThresholdProposal, TrustSnapshotThresholdRecovery,
    TrustSnapshotThresholdShare, WorkspaceId,
};
use prost::Message;

use super::{
    enums::{
        join_request_resolution_from_wire, join_request_resolution_to_wire, role_from_wire,
        role_to_wire,
    },
    envelope::{decode_event_envelope, encode_event_envelope, verify_signed_event_id},
    event_body::{decode_threshold_governance_action, encode_threshold_governance_action},
    validate_sync_frame_len,
};
use crate::{TRUST_SNAPSHOT_WIRE_MAGIC, WireError, messages::*};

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

fn encode_trust_snapshot_invite(invite: &TrustSnapshotInvite) -> WireTrustSnapshotInvite {
    WireTrustSnapshotInvite {
        invite_id: invite.invite_id.clone(),
        max_claims: invite.max_claims,
        claim_count: invite.claim_count,
        revoked: invite.revoked,
        invitee_device_id: invite
            .invitee_device_id
            .as_ref()
            .map(|device_id| device_id.0.clone()),
        claimed_device_ids: invite
            .claimed_device_ids
            .iter()
            .map(|device_id| device_id.0.clone())
            .collect(),
        claimed_request_ids: invite.claimed_request_ids.clone(),
    }
}

fn decode_trust_snapshot_invite(invite: WireTrustSnapshotInvite) -> TrustSnapshotInvite {
    TrustSnapshotInvite {
        invite_id: invite.invite_id,
        max_claims: invite.max_claims,
        claim_count: invite.claim_count,
        revoked: invite.revoked,
        invitee_device_id: invite.invitee_device_id.map(DeviceId),
        claimed_device_ids: invite
            .claimed_device_ids
            .into_iter()
            .map(DeviceId)
            .collect(),
        claimed_request_ids: invite.claimed_request_ids,
    }
}

fn encode_trust_snapshot_join_request(
    request: &TrustSnapshotJoinRequest,
) -> WireTrustSnapshotJoinRequest {
    WireTrustSnapshotJoinRequest {
        request_id: request.request_id.clone(),
        requester_device_id: request.requester_device_id.0.clone(),
        resolved: request.resolved.map(join_request_resolution_to_wire),
    }
}

fn decode_trust_snapshot_join_request(
    request: WireTrustSnapshotJoinRequest,
) -> Result<TrustSnapshotJoinRequest, WireError> {
    Ok(TrustSnapshotJoinRequest {
        request_id: request.request_id,
        requester_device_id: DeviceId(request.requester_device_id),
        resolved: request
            .resolved
            .map(join_request_resolution_from_wire)
            .transpose()?,
    })
}

fn encode_trust_snapshot_threshold_policy(
    policy: &TrustSnapshotThresholdPolicy,
) -> WireTrustSnapshotThresholdPolicy {
    WireTrustSnapshotThresholdPolicy {
        policy_id: policy.policy_id.clone(),
        threshold: policy.threshold,
        guardian_device_ids: policy
            .guardian_device_ids
            .iter()
            .map(|id| id.0.clone())
            .collect(),
        group_verifying_key: policy.group_verifying_key.clone(),
        guardian_public_shares: policy.guardian_public_shares.clone(),
    }
}

fn decode_trust_snapshot_threshold_policy(
    policy: WireTrustSnapshotThresholdPolicy,
) -> TrustSnapshotThresholdPolicy {
    TrustSnapshotThresholdPolicy {
        policy_id: policy.policy_id,
        threshold: policy.threshold,
        guardian_device_ids: policy
            .guardian_device_ids
            .into_iter()
            .map(DeviceId)
            .collect(),
        group_verifying_key: policy.group_verifying_key,
        guardian_public_shares: policy.guardian_public_shares,
    }
}

fn encode_trust_snapshot_threshold_share(
    share: &TrustSnapshotThresholdShare,
) -> WireTrustSnapshotThresholdShare {
    WireTrustSnapshotThresholdShare {
        guardian_device_id: share.guardian_device_id.0.clone(),
        commitment_and_share: share.commitment_and_share.clone(),
    }
}

fn decode_trust_snapshot_threshold_share(
    share: WireTrustSnapshotThresholdShare,
) -> TrustSnapshotThresholdShare {
    TrustSnapshotThresholdShare {
        guardian_device_id: DeviceId(share.guardian_device_id),
        commitment_and_share: share.commitment_and_share,
    }
}

fn encode_trust_snapshot_threshold_proposal(
    proposal: &TrustSnapshotThresholdProposal,
) -> WireTrustSnapshotThresholdProposal {
    WireTrustSnapshotThresholdProposal {
        proposal_id: proposal.proposal_id.clone(),
        action: Some(encode_threshold_governance_action(&proposal.action)),
        governance_epoch: proposal.governance_epoch,
        expires_at_ms: proposal.expires_at_ms,
        submitted_shares: proposal
            .submitted_shares
            .iter()
            .map(encode_trust_snapshot_threshold_share)
            .collect(),
        finalized: proposal.finalized,
    }
}

fn decode_trust_snapshot_threshold_proposal(
    proposal: WireTrustSnapshotThresholdProposal,
) -> Result<TrustSnapshotThresholdProposal, WireError> {
    Ok(TrustSnapshotThresholdProposal {
        proposal_id: proposal.proposal_id,
        action: decode_threshold_governance_action(proposal.action)?,
        governance_epoch: proposal.governance_epoch,
        expires_at_ms: proposal.expires_at_ms,
        submitted_shares: proposal
            .submitted_shares
            .into_iter()
            .map(decode_trust_snapshot_threshold_share)
            .collect(),
        finalized: proposal.finalized,
    })
}

fn encode_trust_snapshot_threshold_recovery(
    recovery: &TrustSnapshotThresholdRecovery,
) -> WireTrustSnapshotThresholdRecovery {
    WireTrustSnapshotThresholdRecovery {
        target_device_id: recovery.target_device_id.0.clone(),
        recovery_public_key: recovery.recovery_public_key.clone(),
    }
}

fn decode_trust_snapshot_threshold_recovery(
    recovery: WireTrustSnapshotThresholdRecovery,
) -> TrustSnapshotThresholdRecovery {
    TrustSnapshotThresholdRecovery {
        target_device_id: DeviceId(recovery.target_device_id),
        recovery_public_key: recovery.recovery_public_key,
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
        invites: snapshot
            .invites
            .iter()
            .map(encode_trust_snapshot_invite)
            .collect(),
        join_requests: snapshot
            .join_requests
            .iter()
            .map(encode_trust_snapshot_join_request)
            .collect(),
        removed_device_ids: snapshot
            .removed_device_ids
            .iter()
            .map(|device_id| device_id.0.clone())
            .collect(),
        effective_root_owner_device_id: snapshot
            .effective_root_owner_device_id
            .as_ref()
            .map(|id| id.0.clone()),
        snapshot_sequence: snapshot.snapshot_sequence,
        threshold_governance_epoch: snapshot.threshold_governance_epoch,
        threshold_governance_policy: snapshot
            .threshold_governance_policy
            .as_ref()
            .map(encode_trust_snapshot_threshold_policy),
        threshold_governance_proposals: snapshot
            .threshold_governance_proposals
            .iter()
            .map(encode_trust_snapshot_threshold_proposal)
            .collect(),
        threshold_recovery_authorizations: snapshot
            .threshold_recovery_authorizations
            .iter()
            .map(encode_trust_snapshot_threshold_recovery)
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
        invites: snapshot
            .invites
            .into_iter()
            .map(decode_trust_snapshot_invite)
            .collect(),
        join_requests: snapshot
            .join_requests
            .into_iter()
            .map(decode_trust_snapshot_join_request)
            .collect::<Result<Vec<_>, _>>()?,
        removed_device_ids: snapshot
            .removed_device_ids
            .into_iter()
            .map(DeviceId)
            .collect(),
        effective_root_owner_device_id: snapshot.effective_root_owner_device_id.map(DeviceId),
        snapshot_sequence: snapshot.snapshot_sequence,
        threshold_governance_epoch: snapshot.threshold_governance_epoch,
        threshold_governance_policy: snapshot
            .threshold_governance_policy
            .map(decode_trust_snapshot_threshold_policy),
        threshold_governance_proposals: snapshot
            .threshold_governance_proposals
            .into_iter()
            .map(decode_trust_snapshot_threshold_proposal)
            .collect::<Result<Vec<_>, _>>()?,
        threshold_recovery_authorizations: snapshot
            .threshold_recovery_authorizations
            .into_iter()
            .map(decode_trust_snapshot_threshold_recovery)
            .collect(),
    })
}

pub fn encode_trust_snapshot(snapshot: &SignedTrustSnapshot) -> Vec<u8> {
    let payload = encode_trust_snapshot_envelope(snapshot).encode_to_vec();
    let mut framed = Vec::with_capacity(TRUST_SNAPSHOT_WIRE_MAGIC.len() + payload.len());
    framed.extend_from_slice(TRUST_SNAPSHOT_WIRE_MAGIC);
    framed.extend_from_slice(&payload);
    framed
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

    if let Some(payload) = bytes.strip_prefix(TRUST_SNAPSHOT_WIRE_MAGIC) {
        return decode_trust_snapshot_envelope(WireSignedTrustSnapshot::decode(payload)?);
    }

    match WireSignedTrustSnapshot::decode(bytes) {
        Ok(wire) => decode_trust_snapshot_envelope(wire),
        Err(_) => {
            let signed: SignedTrustSnapshot =
                serde_json::from_slice(bytes).map_err(WireError::TrustSnapshot)?;
            let schema_version = signed.root_event.event.schema_version;
            if schema_version == 0 || schema_version > MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION {
                return Err(WireError::InvalidSchemaVersion(schema_version));
            }
            verify_signed_event_id(&signed.root_event)?;
            Ok(signed)
        }
    }
}
