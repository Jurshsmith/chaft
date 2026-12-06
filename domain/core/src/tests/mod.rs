#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::access_index::*;
use crate::authorize::*;
use crate::state::*;
use crate::state_views::*;
use crate::validation::*;
use chaft_types::*;

use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, DeviceKeyPackageId, EventBody, MessageId, SignableEvent,
    SignedEvent, WorkspaceId,
};

use super::*;

fn signed(event: SignableEvent) -> SignedEvent {
    SignedEvent::from_signed_bytes(event, vec![7, 7, 7])
}

fn apply_batch_with_legacy_stable_scans(
    state: &mut WorkspaceState,
    events: &[SignedEvent],
) -> Result<MaterializationReport, CoreError> {
    for event in events {
        validate_signed_event_ids(event)?;
        if event.event.workspace_id != state.workspace_id {
            return Err(CoreError::WrongWorkspace);
        }
    }

    let mut report = MaterializationReport::default();
    let mut pending = events.iter().collect::<Vec<_>>();

    loop {
        let mut progressed = false;
        let mut index = 0;

        while index < pending.len() {
            if state.missing_parent_ids(pending[index])?.is_empty() {
                match state.apply_ready_event(pending[index]) {
                    Ok(()) => {
                        let event = pending.remove(index);
                        report.applied_events.push(event.event_id.clone());
                        progressed = true;
                    }
                    Err(CoreError::Authorization(
                        error @ (AuthorizationError::EventPayloadTooLarge { .. }
                        | AuthorizationError::EventPayloadRequired { .. }
                        | AuthorizationError::EventItemCountTooLarge { .. }
                        | AuthorizationError::UnsupportedPeerEndpoint
                        | AuthorizationError::PeerEndpointTransportMismatch
                        | AuthorizationError::ReplicaCapabilityRequiresBackupPeer),
                    )) => return Err(CoreError::Authorization(error)),
                    Err(CoreError::Authorization(_)) => index += 1,
                    Err(error) => return Err(error),
                }
            } else {
                index += 1;
            }
        }

        if !progressed {
            break;
        }
    }

    for event in pending {
        report.gaps.push(MissingHistoryGap {
            event_id: event.event_id.clone(),
            missing_parent_ids: state.missing_parent_ids(event)?,
        });
    }

    Ok(report)
}

fn advance_permutation(values: &mut [usize]) -> bool {
    if values.len() < 2 {
        return false;
    }
    let Some(pivot) = (0..values.len() - 1).rfind(|&index| values[index] < values[index + 1])
    else {
        return false;
    };
    let swap_index = (pivot + 1..values.len())
        .rfind(|&index| values[pivot] < values[index])
        .expect("a permutation pivot always has a larger suffix value");
    values.swap(pivot, swap_index);
    values[pivot + 1..].reverse();
    true
}

fn assert_payload_too_large(
    error: AuthorizationError,
    expected_label: &'static str,
    expected_actual_bytes: usize,
    expected_max_bytes: usize,
) {
    match error {
        AuthorizationError::EventPayloadTooLarge {
            label,
            actual_bytes,
            max_bytes,
        } => {
            assert_eq!(label, expected_label);
            assert_eq!(actual_bytes, expected_actual_bytes);
            assert_eq!(max_bytes, expected_max_bytes);
        }
        error => panic!("unexpected error: {error}"),
    }
}

fn assert_item_count_too_large(
    error: AuthorizationError,
    expected_label: &'static str,
    expected_actual_count: usize,
    expected_max_count: usize,
) {
    match error {
        AuthorizationError::EventItemCountTooLarge {
            label,
            actual_count,
            max_count,
        } => {
            assert_eq!(label, expected_label);
            assert_eq!(actual_count, expected_actual_count);
            assert_eq!(max_count, expected_max_count);
        }
        error => panic!("unexpected error: {error}"),
    }
}

fn assert_payload_required(error: AuthorizationError, expected_label: &'static str) {
    match error {
        AuthorizationError::EventPayloadRequired { label } => {
            assert_eq!(label, expected_label);
        }
        error => panic!("unexpected error: {error}"),
    }
}

fn assert_payload_rejected_before_materialization(
    workspace_id: WorkspaceId,
    history: &[SignedEvent],
    batch: &[SignedEvent],
    event: &SignedEvent,
    expected_label: &'static str,
    expected_actual_bytes: usize,
    expected_max_bytes: usize,
) {
    assert_payload_too_large(
        authorize_event_with_history(history, event).unwrap_err(),
        expected_label,
        expected_actual_bytes,
        expected_max_bytes,
    );
    match WorkspaceState::new(workspace_id)
        .apply_batch(batch)
        .unwrap_err()
    {
        CoreError::Authorization(error) => assert_payload_too_large(
            error,
            expected_label,
            expected_actual_bytes,
            expected_max_bytes,
        ),
        error => panic!("unexpected error: {error}"),
    }
}

fn assert_required_payload_rejected_before_materialization(
    workspace_id: WorkspaceId,
    history: &[SignedEvent],
    batch: &[SignedEvent],
    event: &SignedEvent,
    expected_label: &'static str,
) {
    assert_payload_required(
        authorize_event_with_history(history, event).unwrap_err(),
        expected_label,
    );
    match WorkspaceState::new(workspace_id)
        .apply_batch(batch)
        .unwrap_err()
    {
        CoreError::Authorization(error) => assert_payload_required(error, expected_label),
        error => panic!("unexpected error: {error}"),
    }
}

fn bounded_attachment(index: usize) -> AttachmentRef {
    AttachmentRef {
        blob_hash: format!("blob_hash_{index}"),
        media_type: "application/octet-stream".to_owned(),
        byte_len: 16,
        display_name: format!("file_{index}.bin"),
        attachment_id: format!("att_{index}"),
        encryption: Some(chaft_types::EncryptedBlobRef {
            mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
            key_id: "key".to_owned(),
            nonce: vec![0; SEALED_PAYLOAD_NONCE_MAX_BYTES],
            aad: b"attachment aad".to_vec(),
            plaintext_byte_len: 0,
        }),
    }
}

fn workspace_root(workspace_id: &WorkspaceId, owner: &DeviceId) -> SignedEvent {
    signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ))
}

fn capability_invite(
    workspace_id: &WorkspaceId,
    owner: &DeviceId,
    invite_id: &str,
    max_claims: Option<u32>,
) -> SignedEvent {
    signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id: invite_id.to_owned(),
            display_name: "Launch team".to_owned(),
            role: WorkspaceRole::Member,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            capability_public_key: "capability-key".to_owned(),
            sync_expectation: "manual".to_owned(),
            max_claims,
        },
    ))
}

fn capability_invite_claim(
    workspace_id: &WorkspaceId,
    owner: &DeviceId,
    invite_id: &str,
    invitee_device_id: &str,
    request_id: &str,
) -> SignedEvent {
    signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteClaimed {
            invite_id: invite_id.to_owned(),
            invitee_device_id: DeviceId(invitee_device_id.to_owned()),
            request_id: request_id.to_owned(),
        },
    ))
}

fn public_channel(
    workspace_id: &WorkspaceId,
    owner: &DeviceId,
    channel_id: &ChannelId,
) -> SignedEvent {
    signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ))
}

fn plaintext_message(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    owner: &DeviceId,
    message_id: &MessageId,
) -> SignedEvent {
    signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    ))
}

fn sample_trust_snapshot() -> TrustSnapshot {
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let channel_id = ChannelId("chn_general".to_owned());

    TrustSnapshot {
        schema_version: 1,
        workspace_id: WorkspaceId("wrk_snapshot".to_owned()),
        root_event_id: EventId("evt_root".to_owned()),
        root_author_device_id: owner.clone(),
        roles: vec![TrustSnapshotRole {
            device_id: member.clone(),
            role: WorkspaceRole::Member,
        }],
        channels: vec![TrustSnapshotChannel {
            channel_id: channel_id.clone(),
            is_private: false,
            creator_device_id: owner,
            member_device_ids: vec![member.clone()],
        }],
        messages: vec![TrustSnapshotMessage {
            message_id: MessageId("msg_one".to_owned()),
            channel_id: channel_id.clone(),
            author_device_id: Some(member.clone()),
        }],
        event_channels: vec![TrustSnapshotEventChannel {
            event_id: EventId("evt_channel".to_owned()),
            channel_id,
        }],
        person_device_links: Vec::new(),
        invites: Vec::new(),
        join_requests: Vec::new(),
        removed_device_ids: Vec::new(),
        effective_root_owner_device_id: None,
        snapshot_sequence: None,
        threshold_governance_epoch: None,
        threshold_governance_policy: None,
        threshold_governance_proposals: Vec::new(),
        threshold_recovery_authorizations: Vec::new(),
    }
}

fn assert_invalid_trust_snapshot(snapshot: TrustSnapshot) {
    assert!(matches!(
        WorkspaceAccessIndex::from_trust_snapshot(&snapshot),
        Err(AuthorizationError::InvalidTrustSnapshot)
    ));
}

mod peer_invites;
mod suite_01;
mod suite_02;
mod suite_03;
mod suite_04;
mod suite_05;
mod suite_06_bec;
mod suite_07_threshold_governance;
mod workspace_deletion;
mod workspace_details;
