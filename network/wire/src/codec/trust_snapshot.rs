use chaft_types::{
    ChannelId, DeviceId, EventId, MessageId, PersonId, SignedTrustSnapshot, TrustSnapshot,
    TrustSnapshotChannel, TrustSnapshotEventChannel, TrustSnapshotInvite, TrustSnapshotJoinRequest,
    TrustSnapshotMessage, TrustSnapshotPersonDeviceLink, TrustSnapshotRole, WorkspaceId,
};
use prost::Message;

use super::{
    enums::{
        join_request_resolution_from_wire, join_request_resolution_to_wire, role_from_wire,
        role_to_wire,
    },
    envelope::{decode_event_envelope, encode_event_envelope, verify_signed_event_id},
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
            if signed.root_event.event.schema_version == 0 {
                return Err(WireError::InvalidSchemaVersion(0));
            }
            verify_signed_event_id(&signed.root_event)?;
            Ok(signed)
        }
    }
}
