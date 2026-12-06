use chaft_types::{
    AttachmentRef, ChannelId, ContentKeyScope, DeviceId, DeviceKeyPackageId, EncryptedBlobRef,
    EventBody, EventId, MessageId, PayloadEncryption, PersonId, ReplicaStorageClass, SealedPayload,
    SignableEvent, SignedEvent, SignedTrustSnapshot, ThresholdGovernanceAction, TrustSnapshot,
    TrustSnapshotChannel, TrustSnapshotEventChannel, TrustSnapshotMessage,
    TrustSnapshotPersonDeviceLink, TrustSnapshotRole, TrustSnapshotThresholdPolicy,
    TrustSnapshotThresholdProposal, TrustSnapshotThresholdRecovery, TrustSnapshotThresholdShare,
    WorkspaceAccessPolicy, WorkspaceId, WorkspaceInviteResolution, WorkspaceJoinRequestResolution,
    WorkspaceRole,
};
use prost::Message as _;

use super::*;

fn message_created_body(markdown: impl Into<String>) -> EventBody {
    EventBody::MessageCreated {
        message_id: MessageId("msg_wire".to_owned()),
        markdown: markdown.into(),
        attachments: Vec::new(),
    }
}

fn signed_with_body(body: EventBody) -> SignedEvent {
    let event = SignableEvent::new(
        WorkspaceId("wrk_wire".to_owned()),
        Some(ChannelId("chn_wire".to_owned())),
        DeviceId("dev_test".to_owned()),
        body,
    );
    SignedEvent::from_signed_bytes(event, vec![1, 2, 3])
}

fn sample_signed_trust_snapshot() -> SignedTrustSnapshot {
    let workspace_id = WorkspaceId("wrk_snapshot".to_owned());
    let root_author_device_id = DeviceId("dev_root".to_owned());
    let root_event = SignedEvent::from_author_signature(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            root_author_device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "Snapshot Workspace".to_owned(),
            },
        ),
        vec![9, 8, 7],
        vec![6, 5, 4],
    );

    SignedTrustSnapshot {
        snapshot: TrustSnapshot {
            schema_version: 1,
            workspace_id,
            root_event_id: root_event.event_id.clone(),
            root_author_device_id,
            roles: vec![
                TrustSnapshotRole {
                    device_id: DeviceId("dev_admin".to_owned()),
                    role: WorkspaceRole::Admin,
                },
                TrustSnapshotRole {
                    device_id: DeviceId("dev_member".to_owned()),
                    role: WorkspaceRole::Member,
                },
            ],
            channels: vec![TrustSnapshotChannel {
                channel_id: ChannelId("chn_private".to_owned()),
                is_private: true,
                creator_device_id: DeviceId("dev_admin".to_owned()),
                member_device_ids: vec![
                    DeviceId("dev_admin".to_owned()),
                    DeviceId("dev_member".to_owned()),
                ],
            }],
            messages: vec![TrustSnapshotMessage {
                message_id: MessageId("msg_snapshot".to_owned()),
                channel_id: ChannelId("chn_private".to_owned()),
                author_device_id: Some(DeviceId("dev_member".to_owned())),
            }],
            event_channels: vec![TrustSnapshotEventChannel {
                event_id: EventId("evt_snapshot".to_owned()),
                channel_id: ChannelId("chn_private".to_owned()),
            }],
            person_device_links: vec![TrustSnapshotPersonDeviceLink {
                person_id: PersonId("person_member".to_owned()),
                device_id: DeviceId("dev_member".to_owned()),
            }],
            invites: Vec::new(),
            join_requests: Vec::new(),
            removed_device_ids: Vec::new(),
            effective_root_owner_device_id: None,
            snapshot_sequence: None,
            threshold_governance_epoch: None,
            threshold_governance_policy: None,
            threshold_governance_proposals: Vec::new(),
            threshold_recovery_authorizations: Vec::new(),
        },
        root_event,
        author_public_key: vec![9, 8, 7],
        signature: vec![3, 2, 1],
    }
}

fn sample_encrypted_blob_ref() -> EncryptedBlobRef {
    EncryptedBlobRef {
        mode: PayloadEncryption::Aes256GcmSiv,
        key_id: "key_wire".to_owned(),
        nonce: vec![1, 2, 3],
        aad: vec![4, 5, 6],
        plaintext_byte_len: 128,
    }
}

fn sample_sealed_payload() -> SealedPayload {
    SealedPayload {
        mode: PayloadEncryption::Aes256GcmSiv,
        key_id: "key_wire".to_owned(),
        nonce: vec![7, 8, 9],
        aad: vec![10, 11, 12],
        bytes: vec![13, 14, 15],
    }
}

fn sample_attachment() -> AttachmentRef {
    AttachmentRef {
        blob_hash: "blob_wire".to_owned(),
        media_type: "text/plain".to_owned(),
        byte_len: 32,
        display_name: "note.txt".to_owned(),
        attachment_id: "att_wire_0".to_owned(),
        encryption: Some(sample_encrypted_blob_ref()),
    }
}

fn all_event_body_variants() -> Vec<EventBody> {
    vec![
        EventBody::WorkspaceCreated {
            name: "Wire Workspace".to_owned(),
        },
        EventBody::WorkspaceDetailsUpdated {
            name: "Wire Workspace · 更新".to_owned(),
        },
        EventBody::WorkspaceDeleted {},
        EventBody::MemberInvited {
            invitee_device_id: DeviceId("dev_invitee".to_owned()),
            role: WorkspaceRole::Admin,
        },
        EventBody::MemberRoleUpdated {
            member_device_id: DeviceId("dev_invitee".to_owned()),
            role: WorkspaceRole::Member,
        },
        EventBody::WorkspaceAccessPolicyUpdated {
            policy: WorkspaceAccessPolicy::RequestAccess,
        },
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_wire".to_owned(),
            requester_device_id: DeviceId("dev_requester".to_owned()),
            display_name: "Mina Requester".to_owned(),
            note: "Joining the launch room".to_owned(),
            source_type: "approval_invite".to_owned(),
            source_invite_id: "inv_wire_source".to_owned(),
            source_display_name: "Mira Admin".to_owned(),
            source_approval_policy: "admin_required".to_owned(),
            response_peer_endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
        },
        EventBody::WorkspaceJoinRequestResolved {
            request_id: "req_wire".to_owned(),
            resolution: WorkspaceJoinRequestResolution::Approved,
        },
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_wire".to_owned(),
            invitee_device_id: DeviceId("dev_invitee".to_owned()),
            display_name: "Mina Invitee".to_owned(),
            role: WorkspaceRole::Member,
            request_id: Some("req_wire".to_owned()),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "preapproved".to_owned(),
            sync_expectation: "auto_fetch_from_invite_source".to_owned(),
        },
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id: "inv_wire_capability".to_owned(),
            display_name: "Launch team".to_owned(),
            role: WorkspaceRole::Member,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            capability_public_key: "capability-key".to_owned(),
            sync_expectation: "manual".to_owned(),
            max_claims: Some(3),
        },
        EventBody::WorkspaceInviteClaimed {
            invite_id: "inv_wire_capability".to_owned(),
            invitee_device_id: DeviceId("dev_claimant".to_owned()),
            request_id: "req_wire_claim".to_owned(),
        },
        EventBody::WorkspacePeerInviteCreated {
            invite_id: "inv_wire_peer".to_owned(),
            display_name: "Peer invitation".to_owned(),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            capability_public_key: "peer-capability-key".to_owned(),
        },
        EventBody::WorkspacePeerInviteRedeemed {
            invite_id: "inv_wire_peer".to_owned(),
            request_id: "req_wire_peer".to_owned(),
            invitee_device_id: DeviceId("dev_peer_claimant".to_owned()),
            redeemed_at_ms: 1_782_802_801_005,
            proof_json: "{}".to_owned(),
        },
        EventBody::WorkspaceInviteResolved {
            invite_id: "inv_wire".to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
        EventBody::MemberRemoved {
            removed_device_id: DeviceId("dev_removed".to_owned()),
        },
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_created".to_owned()),
            name: "wire".to_owned(),
            is_private: true,
        },
        EventBody::DirectMessageChannelCreated {
            channel_id: ChannelId("chn_dm".to_owned()),
            name: "Mina".to_owned(),
            participant_device_ids: vec![
                DeviceId("dev_test".to_owned()),
                DeviceId("dev_mina".to_owned()),
            ],
        },
        EventBody::ChannelDetailsUpdated {
            channel_id: ChannelId("chn_created".to_owned()),
            name: Some("renamed".to_owned()),
            topic: Some("Launch planning".to_owned()),
            archived: Some(true),
        },
        EventBody::ChannelMemberAdded {
            channel_id: ChannelId("chn_created".to_owned()),
            member_device_id: DeviceId("dev_member".to_owned()),
        },
        EventBody::ChannelMemberRemoved {
            channel_id: ChannelId("chn_created".to_owned()),
            member_device_id: DeviceId("dev_member".to_owned()),
        },
        EventBody::DeviceProfileUpdated {
            display_name: "Wire Tester".to_owned(),
            avatar_id: "relay-v1:g07:p04:c09".to_owned(),
        },
        EventBody::PersonDeviceLinked {
            person_id: PersonId("person_wire".to_owned()),
            device_id: DeviceId("dev_test".to_owned()),
        },
        EventBody::PersonProfileUpdated {
            person_id: PersonId("person_wire".to_owned()),
            display_name: "Wire Person".to_owned(),
            avatar_id: "relay-v1:g03:p02:c11".to_owned(),
        },
        EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId("dkp_wire".to_owned()),
            protocol: "openmls".to_owned(),
            key_package: vec![1, 2, 3],
        },
        EventBody::PeerEndpointPublished {
            endpoint_id: "wire-lan".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: Some(1_700_000_600_000),
            replica_storage_class: Some(ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some("30d".to_owned()),
        },
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: DeviceId("dev_invitee".to_owned()),
            invitee_key_package_id: DeviceKeyPackageId("dkp_invitee".to_owned()),
            invitee_key_package_ref: "ref_invitee".to_owned(),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_workspace".to_owned(),
            epoch: 2,
            commit: vec![1],
            welcome: vec![2],
            ratchet_tree: vec![3],
        },
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id: DeviceId("dev_removed".to_owned()),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_workspace".to_owned(),
            epoch: 3,
            commit: vec![4],
            ratchet_tree: vec![5],
        },
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id: ChannelId("chn_created".to_owned()),
            invitee_device_id: DeviceId("dev_invitee".to_owned()),
            invitee_key_package_id: DeviceKeyPackageId("dkp_invitee".to_owned()),
            invitee_key_package_ref: "ref_invitee".to_owned(),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_channel".to_owned(),
            epoch: 4,
            commit: vec![6],
            welcome: vec![7],
            ratchet_tree: vec![8],
        },
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id: ChannelId("chn_created".to_owned()),
            removed_device_id: DeviceId("dev_removed".to_owned()),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_channel".to_owned(),
            epoch: 5,
            commit: vec![9],
            ratchet_tree: vec![10],
        },
        EventBody::OpenMlsWorkspaceGroupSelfUpdated {
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_workspace".to_owned(),
            epoch: 6,
            commit: vec![11],
            ratchet_tree: vec![12],
        },
        EventBody::OpenMlsChannelGroupSelfUpdated {
            channel_id: ChannelId("chn_created".to_owned()),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_channel".to_owned(),
            epoch: 7,
            commit: vec![13],
            ratchet_tree: vec![14],
        },
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            epoch: 8,
            key_id: "key_current".to_owned(),
            previous_key_id: Some("key_previous".to_owned()),
            algorithm: "AES-256-GCM-SIV".to_owned(),
        },
        EventBody::MessageCreated {
            message_id: MessageId("msg_created".to_owned()),
            markdown: "hello typed wire".to_owned(),
            attachments: vec![sample_attachment()],
        },
        EventBody::MessageReplyCreated {
            message_id: MessageId("msg_reply_created".to_owned()),
            reply_to_message_id: MessageId("msg_created".to_owned()),
            markdown: "reply typed wire".to_owned(),
            attachments: vec![sample_attachment()],
        },
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId("msg_created_encrypted".to_owned()),
            sealed_markdown: sample_sealed_payload(),
            attachments: vec![sample_attachment()],
        },
        EventBody::MessageReplyCreatedEncrypted {
            message_id: MessageId("msg_reply_created_encrypted".to_owned()),
            reply_to_message_id: MessageId("msg_created_encrypted".to_owned()),
            sealed_markdown: sample_sealed_payload(),
            attachments: vec![sample_attachment()],
        },
        EventBody::MessageEdited {
            message_id: MessageId("msg_created".to_owned()),
            markdown: "edited typed wire".to_owned(),
        },
        EventBody::MessageEditedEncrypted {
            message_id: MessageId("msg_created_encrypted".to_owned()),
            sealed_markdown: sample_sealed_payload(),
        },
        EventBody::MessageDeleted {
            message_id: MessageId("msg_deleted".to_owned()),
        },
        EventBody::ReactionAdded {
            message_id: MessageId("msg_created".to_owned()),
            reaction: "ship".to_owned(),
        },
        EventBody::ReactionRemoved {
            message_id: MessageId("msg_created".to_owned()),
            reaction: "ship".to_owned(),
        },
        EventBody::ReadMarkerUpdated {
            channel_id: ChannelId("chn_created".to_owned()),
            event_id: EventId("evt_read".to_owned()),
        },
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id: "pol_wire".to_owned(),
            threshold: 2,
            guardian_device_ids: vec![
                DeviceId("dev_g1".to_owned()),
                DeviceId("dev_g2".to_owned()),
                DeviceId("dev_g3".to_owned()),
            ],
            group_verifying_key: vec![1; 32],
            guardian_public_shares: vec![vec![2; 32], vec![3; 32], vec![4; 32]],
            governance_epoch: 1,
        },
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: "prop_wire_1".to_owned(),
            action: chaft_types::ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: DeviceId("dev_g2".to_owned()),
            },
            governance_epoch: 1,
            expires_at_ms: 1_800_000_000_000,
        },
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: "prop_wire_1".to_owned(),
            guardian_device_id: DeviceId("dev_g1".to_owned()),
            commitment_and_share: vec![7; 96],
            governance_epoch: 1,
        },
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: "prop_wire_2".to_owned(),
            action: chaft_types::ThresholdGovernanceAction::EmergencyGuardianRecovery {
                target_device_id: DeviceId("dev_root".to_owned()),
                recovery_public_key: vec![8; 32],
            },
            aggregate_signature: vec![9; 64],
            governance_epoch: 1,
        },
    ]
}

#[test]
fn encodes_and_decodes_event_envelope() {
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        DeviceId("dev_test".to_owned()),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "wire hello".to_owned(),
            attachments: Vec::new(),
        },
    );
    let signed = SignedEvent::from_signed_bytes(event, vec![1, 2, 3]);

    let decoded = decode_wire_envelope(&encode_event(&signed)).unwrap();

    assert_eq!(decoded.event_id, signed.event_id.0);
    assert_eq!(decoded.signature, vec![1, 2, 3]);
}

#[test]
fn event_encoding_uses_typed_protobuf_body() {
    let signed = signed_with_body(message_created_body("typed wire hello"));

    let decoded = decode_wire_envelope(&encode_event(&signed)).unwrap();

    assert!(decoded.body.is_some());
    assert!(decoded.body_json.is_empty());
}

#[test]
fn legacy_json_body_still_decodes() {
    let signed = signed_with_body(message_created_body("legacy wire hello"));
    let wire = WireEventEnvelope {
        event_id: signed.event_id.0.clone(),
        workspace_id: signed.event.workspace_id.0.clone(),
        channel_id: signed.event.channel_id.as_ref().map(|id| id.0.clone()),
        author_device_id: signed.event.author_device_id.0.clone(),
        physical_ms: signed.event.timestamp.physical_ms,
        logical: signed.event.timestamp.logical,
        parent_ids: signed
            .event
            .parents
            .iter()
            .map(|id| id.0.as_bytes().to_vec())
            .collect(),
        body_json: serde_json::to_vec(&signed.event.body).unwrap(),
        signature: signed.signature.clone(),
        author_public_key: signed.author_public_key.clone(),
        body: None,
        schema_version: None,
        raw_signable_bytes: None,
        author_seq: None,
        author_prev_event_id: None,
    };

    let decoded = decode_event(&wire.encode_to_vec()).unwrap();

    assert_eq!(decoded, signed);
}

#[test]
fn event_round_trip_preserves_signed_event() {
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        DeviceId("dev_test".to_owned()),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "wire hello".to_owned(),
            attachments: Vec::new(),
        },
    );
    let signed = SignedEvent::from_signed_bytes(event, vec![1, 2, 3]);

    let decoded = decode_event(&encode_event(&signed)).unwrap();

    assert_eq!(decoded, signed);
}

#[test]
fn event_body_round_trips_all_typed_variants() {
    for body in all_event_body_variants() {
        let signed = signed_with_body(body);
        let decoded = decode_event(&encode_event(&signed)).unwrap();

        assert_eq!(decoded, signed);
    }
}

#[test]
fn workspace_details_preserve_existing_workspace_created_wire_bytes() {
    let assert_wire_body = |body, expected_bytes: &[u8]| {
        let signed = signed_with_body(body);
        let mut envelope = encode_event_envelope(&signed);
        assert_eq!(
            envelope.body.as_ref().unwrap().encode_to_vec(),
            expected_bytes
        );
        envelope.body = Some(WireEventBody::decode(expected_bytes).unwrap());
        assert_eq!(decode_event_envelope(envelope).unwrap(), signed);
    };
    assert_wire_body(
        EventBody::WorkspaceCreated {
            name: "Legacy".to_owned(),
        },
        b"\x0a\x08\x0a\x06Legacy",
    );
    assert_wire_body(
        EventBody::WorkspaceDetailsUpdated {
            name: "Renamed".to_owned(),
        },
        b"\xda\x02\x09\x0a\x07Renamed",
    );
}

#[test]
fn legacy_profile_wire_preserves_missing_avatar_id() {
    let bodies = [
        EventBody::DeviceProfileUpdated {
            display_name: "Legacy Device".to_owned(),
            avatar_id: String::new(),
        },
        EventBody::PersonProfileUpdated {
            person_id: PersonId("person_legacy".to_owned()),
            display_name: "Legacy Person".to_owned(),
            avatar_id: String::new(),
        },
    ];

    for body in bodies {
        let signed = signed_with_body(body);
        let envelope = encode_event_envelope(&signed);
        match envelope
            .body
            .as_ref()
            .and_then(|body| body.kind.as_ref())
            .expect("typed event body")
        {
            wire_event_body::Kind::DeviceProfileUpdated(body) => {
                assert!(body.avatar_id.is_empty());
            }
            wire_event_body::Kind::PersonProfileUpdated(body) => {
                assert!(body.avatar_id.is_empty());
            }
            _ => panic!("unexpected event body"),
        }

        assert_eq!(decode_event_envelope(envelope).unwrap(), signed);
    }
}

#[test]
fn legacy_capability_invite_wire_preserves_missing_max_claims() {
    let signed = signed_with_body(EventBody::WorkspaceInviteCapabilityCreated {
        invite_id: "inv_legacy".to_owned(),
        display_name: "Legacy invite".to_owned(),
        role: WorkspaceRole::Member,
        expires_at: "2026-07-14T12:00:00Z".to_owned(),
        capability_public_key: "capability-key".to_owned(),
        sync_expectation: "manual".to_owned(),
        max_claims: None,
    });
    let mut envelope = encode_event_envelope(&signed);
    let kind = envelope
        .body
        .as_mut()
        .and_then(|body| body.kind.as_mut())
        .expect("typed event body");
    match kind {
        wire_event_body::Kind::WorkspaceInviteCapabilityCreated(body) => {
            assert_eq!(body.max_claims, None);
        }
        _ => panic!("unexpected event body"),
    }

    let decoded = decode_event_envelope(envelope).unwrap();

    assert_eq!(decoded, signed);
    assert!(matches!(
        decoded.event.body,
        EventBody::WorkspaceInviteCapabilityCreated {
            max_claims: None,
            ..
        }
    ));
}

#[test]
fn trust_snapshot_encoding_uses_typed_protobuf_body() {
    let signed = sample_signed_trust_snapshot();
    let encoded = encode_trust_snapshot(&signed);

    assert!(encoded.starts_with(TRUST_SNAPSHOT_WIRE_MAGIC));
    let payload = &encoded[TRUST_SNAPSHOT_WIRE_MAGIC.len()..];
    let decoded = WireSignedTrustSnapshot::decode(payload).unwrap();

    assert_ne!(encoded.first(), Some(&b'{'));
    assert!(decoded.snapshot.is_some());
    assert!(decoded.root_event.is_some());
}

#[test]
fn trust_snapshot_round_trip_preserves_signed_snapshot() {
    let signed = sample_signed_trust_snapshot();

    let decoded = decode_trust_snapshot(&encode_trust_snapshot(&signed)).unwrap();

    assert_eq!(decoded, signed);
}

#[test]
fn legacy_trust_snapshot_wire_preserves_missing_message_author() {
    let mut signed = sample_signed_trust_snapshot();
    signed.snapshot.messages[0].author_device_id = None;

    let envelope = encode_trust_snapshot_envelope(&signed);
    assert_eq!(
        envelope
            .snapshot
            .as_ref()
            .unwrap()
            .messages
            .first()
            .unwrap()
            .author_device_id,
        None
    );

    let decoded = decode_trust_snapshot(&envelope.encode_to_vec()).unwrap();

    assert_eq!(decoded, signed);
}

#[test]
fn legacy_json_trust_snapshot_still_decodes() {
    let signed = sample_signed_trust_snapshot();
    let legacy = serde_json::to_vec(&signed).unwrap();

    let decoded = decode_trust_snapshot(&legacy).unwrap();

    assert_eq!(decoded, signed);
}

#[test]
fn sync_request_round_trip_preserves_event_ids() {
    let request = WireSyncRequest {
        kind: WireSyncRequestKind::FetchEvents as i32,
        event_ids: vec!["evt_a".to_owned(), "evt_b".to_owned()],
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: Some("wrk_a".to_owned()),
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: Some(32),
        inventory_limit: Some(128),
        inventory_after_rowid: Some(900),
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    };

    let decoded = decode_sync_request(&encode_sync_request(&request)).unwrap();

    assert_eq!(decoded.event_ids, request.event_ids);
    assert_eq!(decoded.kind, WireSyncRequestKind::FetchEvents as i32);
    assert_eq!(decoded.workspace_id, request.workspace_id);
    assert_eq!(decoded.inventory_start_index, request.inventory_start_index);
    assert_eq!(decoded.inventory_limit, request.inventory_limit);
}

#[test]
fn sync_request_decode_rejects_oversized_payload_before_prost() {
    let oversized = vec![0; SYNC_FRAME_MAX_BYTES + 1];

    let error = decode_sync_request(&oversized).unwrap_err();

    assert!(matches!(
        error,
        WireError::SyncFrameTooLarge {
            len,
            max: SYNC_FRAME_MAX_BYTES
        } if len == SYNC_FRAME_MAX_BYTES + 1
    ));
}

#[test]
fn sync_response_decode_rejects_oversized_payload_before_prost() {
    let oversized = vec![0; SYNC_FRAME_MAX_BYTES + 1];

    let error = decode_sync_response(&oversized).unwrap_err();

    assert!(matches!(
        error,
        WireError::SyncFrameTooLarge {
            len,
            max: SYNC_FRAME_MAX_BYTES
        } if len == SYNC_FRAME_MAX_BYTES + 1
    ));
}

#[test]
fn sync_request_round_trip_preserves_typed_event_envelopes() {
    let signed = signed_with_body(message_created_body("typed sync batch"));
    let snapshot = sample_signed_trust_snapshot();
    let request = WireSyncRequest {
        kind: WireSyncRequestKind::PublishEvents as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes: vec![encode_event_envelope(&signed)],
        authorization_event_envelopes: vec![encode_event_envelope(&snapshot.root_event)],
        authorization_snapshot_envelopes: vec![encode_trust_snapshot_envelope(&snapshot)],
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    };

    let decoded = decode_sync_request(&encode_sync_request(&request)).unwrap();

    assert!(decoded.events.is_empty());
    assert_eq!(decoded.event_envelopes.len(), 1);
    assert_eq!(
        decode_event_envelope(decoded.event_envelopes.into_iter().next().unwrap()).unwrap(),
        signed
    );
    assert_eq!(decoded.authorization_event_envelopes.len(), 1);
    assert_eq!(decoded.authorization_snapshot_envelopes.len(), 1);
}

fn sample_123_byte_signed_trust_snapshot() -> SignedTrustSnapshot {
    // Construct a real SignedTrustSnapshot whose inner WireTrustSnapshot encodes to exactly 123 (0x7B)
    // bytes so unprefixed protobuf begins with `[0x0A, 0x7B, ...]`.
    // schema_version=1 (2 bytes) + workspace_id (2+20=22 bytes) + root_event_id (2+68=70 bytes)
    // + root_author_device_id (2+27=29 bytes) = 123 bytes.
    let workspace_id = WorkspaceId("wrk_1234567890123456".to_owned());
    let root_author_device_id = DeviceId("dev_12345678901234567890123".to_owned());
    let root_event = SignedEvent::from_author_signature(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            root_author_device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "123 Byte Snapshot".to_owned(),
            },
        ),
        vec![9, 8, 7],
        vec![6, 5, 4],
    );
    assert_eq!(root_event.event_id.0.len(), 68);

    SignedTrustSnapshot {
        snapshot: TrustSnapshot {
            schema_version: 1,
            workspace_id,
            root_event_id: root_event.event_id.clone(),
            root_author_device_id,
            roles: Vec::new(),
            channels: Vec::new(),
            messages: Vec::new(),
            event_channels: Vec::new(),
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
        },
        root_event,
        author_public_key: vec![9, 8, 7],
        signature: vec![3, 2, 1],
    }
}

#[test]
fn trust_snapshot_123_byte_0x0a_0x7b_round_trips_with_and_without_magic() {
    let signed = sample_123_byte_signed_trust_snapshot();
    let unprefixed = encode_trust_snapshot_envelope(&signed).encode_to_vec();
    assert_eq!(&unprefixed[..2], &[0x0A, 0x7B]);

    let decoded_legacy = decode_trust_snapshot(&unprefixed).unwrap();
    assert_eq!(decoded_legacy, signed);

    let prefixed = encode_trust_snapshot(&signed);
    assert!(prefixed.starts_with(TRUST_SNAPSHOT_WIRE_MAGIC));
    let decoded_prefixed = decode_trust_snapshot(&prefixed).unwrap();
    assert_eq!(decoded_prefixed, signed);
}

#[test]
fn trust_snapshot_magic_prefix_rejects_json_without_fallback() {
    let signed = sample_signed_trust_snapshot();
    let mut magic_plus_json = TRUST_SNAPSHOT_WIRE_MAGIC.to_vec();
    magic_plus_json.extend_from_slice(&serde_json::to_vec(&signed).unwrap());

    let error = decode_trust_snapshot(&magic_plus_json).unwrap_err();
    assert!(matches!(error, WireError::Decode(_)));
}

#[test]
fn legacy_json_trust_snapshot_verifies_root_event_id_and_schema_version() {
    let mut tampered = sample_signed_trust_snapshot();
    tampered.root_event.event_id = EventId("evt_tampered".to_owned());
    let json = serde_json::to_vec(&tampered).unwrap();
    let error = decode_trust_snapshot(&json).unwrap_err();
    assert!(matches!(error, WireError::EventIdMismatch { .. }));

    let mut zero_schema = sample_signed_trust_snapshot();
    zero_schema.root_event.event.schema_version = 0;
    zero_schema.root_event = SignedEvent::from_author_signature(
        zero_schema.root_event.event,
        zero_schema.root_event.author_public_key,
        zero_schema.root_event.signature,
    );
    let json_zero = serde_json::to_vec(&zero_schema).unwrap();
    let error_zero = decode_trust_snapshot(&json_zero).unwrap_err();
    assert!(matches!(error_zero, WireError::InvalidSchemaVersion(0)));

    let mut v3_schema = sample_signed_trust_snapshot();
    v3_schema.root_event.event.schema_version = 3;
    v3_schema.root_event = SignedEvent::from_author_signature(
        v3_schema.root_event.event,
        v3_schema.root_event.author_public_key,
        v3_schema.root_event.signature,
    );
    let json_v3 = serde_json::to_vec(&v3_schema).unwrap();
    let error_v3 = decode_trust_snapshot(&json_v3).unwrap_err();
    assert!(matches!(error_v3, WireError::InvalidSchemaVersion(3)));
}

#[test]
fn peer_endpoint_published_preserves_raw_strings_without_trim_mutation() {
    let signed = signed_with_body(EventBody::PeerEndpointPublished {
        endpoint_id: "ep_ws".to_owned(),
        endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
        transport: "direct-tcp".to_owned(),
        is_backup_peer: true,
        expires_at_ms: None,
        replica_storage_class: None,
        replica_retention_hint: Some("   ".to_owned()),
    });

    let decoded = decode_event(&encode_event(&signed)).unwrap();
    assert_eq!(decoded, signed);

    let mut wire = encode_event_envelope(&signed);
    if let Some(wire_event_body::Kind::PeerEndpointPublished(ep)) =
        wire.body.as_mut().and_then(|b| b.kind.as_mut())
    {
        ep.replica_storage_class = Some("   ".to_owned());
    }
    let error = decode_event_envelope(wire).unwrap_err();
    assert!(matches!(error, WireError::ReplicaStorageClass(raw) if raw == "   "));
}

#[test]
fn event_envelope_rejects_non_utf8_parent_ids() {
    let signed = signed_with_body(message_created_body("utf8 test"));
    let mut wire = encode_event_envelope(&signed);
    wire.parent_ids.push(vec![0xFF, 0xFE, 0xFD]);

    let error = decode_event_envelope(wire).unwrap_err();
    assert!(matches!(error, WireError::InvalidParentIdUtf8(_)));
}

#[test]
fn event_envelope_rejects_conflicting_body_and_zero_schema_version() {
    let signed = signed_with_body(message_created_body("conflict test"));

    let mut conflict = encode_event_envelope(&signed);
    conflict.body_json = serde_json::to_vec(&signed.event.body).unwrap();
    let error = decode_event_envelope(conflict).unwrap_err();
    assert!(matches!(error, WireError::ConflictingEventBody));

    let mut zero_schema = encode_event_envelope(&signed);
    zero_schema.schema_version = Some(0);
    let error_zero = decode_event_envelope(zero_schema).unwrap_err();
    assert!(matches!(error_zero, WireError::InvalidSchemaVersion(0)));

    let mut v3_schema = encode_event_envelope(&signed);
    v3_schema.schema_version = Some(3);
    let error_v3 = decode_event_envelope(v3_schema).unwrap_err();
    assert!(matches!(error_v3, WireError::InvalidSchemaVersion(3)));
}

#[test]
fn event_envelope_preserves_and_validates_raw_signable_bytes() {
    let signed = signed_with_body(message_created_body("raw signable test"));
    let raw = signed.event.signing_bytes();
    let wire = encode_event_envelope_with_raw_signable_bytes(&signed, Some(raw.clone()));
    let encoded = wire.encode_to_vec();

    let decoded_wire = decode_wire_envelope(&encoded).unwrap();
    assert_eq!(
        decoded_wire.raw_signable_bytes.as_deref(),
        Some(raw.as_slice())
    );
    let decoded_event = decode_event_envelope(decoded_wire).unwrap();
    assert_eq!(decoded_event, signed);

    let mut empty_raw = encode_event_envelope(&signed);
    empty_raw.raw_signable_bytes = Some(Vec::new());
    assert!(matches!(
        decode_event_envelope(empty_raw),
        Err(WireError::InvalidRawSignableBytes(_))
    ));

    let other = signed_with_body(message_created_body("other body"));
    let mut mismatched_raw = encode_event_envelope(&signed);
    mismatched_raw.raw_signable_bytes = Some(other.event.signing_bytes());
    assert!(matches!(
        decode_event_envelope(mismatched_raw),
        Err(WireError::InvalidRawSignableBytes(_))
    ));
}

#[test]
fn encrypted_message_without_sealed_markdown_returns_sealed_payload_missing() {
    let signed = signed_with_body(EventBody::MessageCreatedEncrypted {
        message_id: MessageId("msg_enc".to_owned()),
        sealed_markdown: sample_sealed_payload(),
        attachments: Vec::new(),
    });
    let mut wire = encode_event_envelope(&signed);
    if let Some(wire_event_body::Kind::MessageCreatedEncrypted(msg)) =
        wire.body.as_mut().and_then(|b| b.kind.as_mut())
    {
        msg.sealed_markdown = None;
    }

    let error = decode_event_envelope(wire).unwrap_err();
    assert!(matches!(error, WireError::SealedPayloadMissing));
}

#[test]
fn rbsr_sync_request_and_response_round_trip() {
    let bound_low = WireRbsrBound {
        physical_ms: 1_700_000_000_000,
        event_id: "evt_0001".to_owned(),
    };
    let bound_high = WireRbsrBound {
        physical_ms: 1_700_000_100_000,
        event_id: "evt_ffff".to_owned(),
    };
    let range = WireRbsrRange {
        lower_bound: Some(bound_low.clone()),
        upper_bound: Some(bound_high.clone()),
        fingerprint: vec![0xAB; 16],
        count: 42,
    };

    let request = WireSyncRequest {
        kind: WireSyncRequestKind::RbsrReconcile as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: Some("wrk_rbsr".to_owned()),
        authorization_snapshots: Vec::new(),
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: Some(256),
        inventory_after_rowid: Some(1024),
        rbsr_ranges: vec![range.clone()],
        peer_capabilities: None,
    };
    let decoded_req = decode_sync_request(&encode_sync_request(&request)).unwrap();
    assert_eq!(decoded_req, request);

    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: Some(42),
        inventory_next_cursor: Some(1280),
        rbsr_results: vec![WireRbsrRangeResult {
            lower_bound: Some(bound_low),
            upper_bound: Some(bound_high),
            matched: false,
            fingerprint: vec![0xCD; 16],
            count: 2,
            subranges: vec![range],
            event_ids: vec!["evt_a".to_owned(), "evt_b".to_owned()],
        }],
        peer_capabilities: None,
    };
    let decoded_resp = decode_sync_response(&encode_sync_response(&response)).unwrap();
    assert_eq!(decoded_resp, response);
}

#[test]
fn peer_hello_sync_request_and_response_round_trip() {
    let caps = WirePeerCapabilities {
        protocol_version: 1,
        min_supported_protocol_version: 1,
        app_version: "0.1.0".to_owned(),
        max_event_schema_version: 2,
        storage_format_version: 2,
        capabilities: vec!["event-v2".to_owned(), "peer-hello-v1".to_owned()],
    };
    let request = WireSyncRequest {
        kind: WireSyncRequestKind::PeerHello as i32,
        peer_capabilities: Some(caps.clone()),
        ..Default::default()
    };
    let decoded_req = decode_sync_request(&encode_sync_request(&request)).unwrap();
    assert_eq!(decoded_req, request);

    let response = WireSyncResponse {
        peer_capabilities: Some(caps),
        ..Default::default()
    };
    let decoded_resp = decode_sync_response(&encode_sync_response(&response)).unwrap();
    assert_eq!(decoded_resp, response);
}

#[test]
fn v2_raw_signable_bytes_rejects_missing_prefix_and_non_canonical_json() {
    let signable = SignableEvent::new(
        WorkspaceId("wrk_v2".to_owned()),
        None,
        DeviceId("dev_v2".to_owned()),
        EventBody::WorkspaceCreated {
            name: "Canonical".to_owned(),
        },
    )
    .with_schema_version(2);
    let signed = SignedEvent::from_author_signature(signable.clone(), vec![1; 32], vec![2; 64]);
    let mut env = encode_event_envelope(&signed);

    // Unprefixed JSON must fail for v2.
    env.raw_signable_bytes = Some(serde_json::to_vec(&signable).unwrap());
    assert!(matches!(
        decode_event_envelope(env.clone()),
        Err(WireError::InvalidRawSignableBytes(_))
    ));

    // Non-canonical whitespace JSON with prefix must also fail for v2.
    let mut non_canonical = chaft_types::EVENT_V2_SIGNING_DOMAIN.to_vec();
    non_canonical.extend_from_slice(&serde_json::to_vec_pretty(&signable).unwrap());
    env.raw_signable_bytes = Some(non_canonical);
    assert!(matches!(
        decode_event_envelope(env),
        Err(WireError::InvalidRawSignableBytes(_))
    ));
}

#[test]
fn envelope_with_too_many_parents_is_rejected() {
    let mut signable = SignableEvent::new(
        WorkspaceId("wrk_parents".to_owned()),
        None,
        DeviceId("dev_parents".to_owned()),
        EventBody::WorkspaceCreated {
            name: "TooMany".to_owned(),
        },
    );
    signable.parents = (0..=chaft_types::EVENT_PARENTS_MAX_COUNT)
        .map(|i| EventId(format!("evt_p_{i}")))
        .collect();
    let signed = SignedEvent::from_author_signature(signable, vec![1; 32], vec![2; 64]);
    let env = encode_event_envelope(&signed);
    assert!(matches!(
        decode_event_envelope(env),
        Err(WireError::TooManyParents { .. })
    ));
}

#[test]
fn trust_snapshot_with_threshold_governance_fields_round_trips() {
    let mut signed = sample_signed_trust_snapshot();
    signed.snapshot.effective_root_owner_device_id = Some(DeviceId("dev_admin".to_owned()));
    signed.snapshot.snapshot_sequence = Some(42);
    signed.snapshot.threshold_governance_epoch = Some(3);
    signed.snapshot.threshold_governance_policy = Some(TrustSnapshotThresholdPolicy {
        policy_id: "pol_wire".to_owned(),
        threshold: 2,
        guardian_device_ids: vec![
            DeviceId("dev_admin".to_owned()),
            DeviceId("dev_member".to_owned()),
        ],
        group_verifying_key: vec![0xAA; 32],
        guardian_public_shares: vec![vec![0xBB; 32], vec![0xCC; 32]],
    });
    signed.snapshot.threshold_governance_proposals = vec![TrustSnapshotThresholdProposal {
        proposal_id: "prop_wire".to_owned(),
        action: ThresholdGovernanceAction::EmergencyGuardianRecovery {
            target_device_id: DeviceId("dev_member".to_owned()),
            recovery_public_key: vec![0xDD; 32],
        },
        governance_epoch: 3,
        expires_at_ms: 9_999_999,
        finalized: false,
        submitted_shares: vec![TrustSnapshotThresholdShare {
            guardian_device_id: DeviceId("dev_admin".to_owned()),
            commitment_and_share: vec![1, 2, 3, 4],
        }],
    }];
    signed.snapshot.threshold_recovery_authorizations = vec![TrustSnapshotThresholdRecovery {
        target_device_id: DeviceId("dev_member".to_owned()),
        recovery_public_key: vec![0xEE; 32],
    }];

    let bytes = encode_trust_snapshot(&signed);
    let decoded = decode_trust_snapshot(&bytes).unwrap();
    assert_eq!(decoded, signed);
}
