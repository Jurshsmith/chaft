#![allow(clippy::unwrap_used, clippy::panic)]

use chaft_core::WorkspaceState;
use chaft_crypto::{ContentKey, seal_message_markdown};
use chaft_identity::DeviceIdentity;
use chaft_net::{ChaftTransport, PeerAddress, PeerId};
use chaft_net_direct::{DirectPeerServer, DirectTransport};
use chaft_store::EventStore;
use chaft_types::{
    ChannelId, EventBody, EventId, MessageId, SignableEvent, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};
use tokio::sync::oneshot;

#[tokio::test]
async fn partial_replica_accepts_message_with_authorization_proof_without_storing_proof() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([6; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "authorized by proof",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;
    transport
        .publish_event_with_proof(&peer, message.clone(), vec![channel, invite, root])
        .await
        .unwrap();

    let inventory = transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(inventory, vec![message.event_id]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn partial_replica_rejects_plaintext_message_in_authorization_proof() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let plaintext_message_id = MessageId::new();
    let encrypted_message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([15; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let plaintext_proof = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreated {
            message_id: plaintext_message_id,
            markdown: "proof slices must not leak plaintext".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: encrypted_message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &encrypted_message_id,
                "authorized without plaintext proof",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;
    let error = transport
        .publish_event_with_proof(&peer, message, vec![root, invite, channel, plaintext_proof])
        .await
        .unwrap_err();

    assert!(error.to_string().contains("encrypted message payloads"));
    assert!(transport.fetch_inventory(&peer).await.unwrap().is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn partial_replica_accepts_message_with_compact_trust_snapshot() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([13; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let trust_snapshot = owner
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: root.event_id.clone(),
                root_author_device_id: owner.device_id().clone(),
                roles: vec![TrustSnapshotRole {
                    device_id: member.device_id().clone(),
                    role: WorkspaceRole::Member,
                }],
                channels: vec![TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: false,
                    creator_device_id: owner.device_id().clone(),
                    member_device_ids: Vec::new(),
                }],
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
            root,
        )
        .unwrap();
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "authorized by compact trust snapshot",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;
    transport
        .publish_event_with_trust_snapshot(&peer, message.clone(), trust_snapshot)
        .await
        .unwrap();

    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let fetched = transport
        .fetch_events(&peer, inventory.clone())
        .await
        .unwrap();

    assert_eq!(inventory, vec![message.event_id.clone()]);
    assert_eq!(fetched, vec![message]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn partial_replica_rejects_forged_compact_trust_snapshot() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([14; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let mut trust_snapshot = owner
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: root.event_id.clone(),
                root_author_device_id: owner.device_id().clone(),
                roles: vec![TrustSnapshotRole {
                    device_id: member.device_id().clone(),
                    role: WorkspaceRole::Member,
                }],
                channels: vec![TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: false,
                    creator_device_id: owner.device_id().clone(),
                    member_device_ids: Vec::new(),
                }],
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
            root,
        )
        .unwrap();
    trust_snapshot.snapshot.roles.clear();
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "forged snapshot should fail",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;

    assert!(
        transport
            .publish_event_with_trust_snapshot(&peer, message, trust_snapshot)
            .await
            .is_err()
    );
    assert!(transport.fetch_inventory(&peer).await.unwrap().is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn partial_replica_accepts_private_channel_message_with_member_grant_proof() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([12; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let grant = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member.device_id().clone(),
        },
    ));
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "authorized by private channel proof",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;
    transport
        .publish_event_with_proof(&peer, message.clone(), vec![grant, channel, invite, root])
        .await
        .unwrap();

    let inventory = transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(inventory, vec![message.event_id]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn client_reports_missing_history_for_partial_replica_event() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let missing_parent_id = EventId("evt_missing_history_slice".to_owned());
    let content_key = ContentKey::from_bytes([10; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut message_event = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "later encrypted slice",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    );
    message_event.parents = vec![missing_parent_id.clone()];
    let message = member.sign_event(message_event);

    let transport = DirectTransport;
    transport
        .publish_event_with_proof(&peer, message.clone(), vec![root, invite, channel])
        .await
        .unwrap();

    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let fetched = transport.fetch_events(&peer, inventory).await.unwrap();
    let mut state = WorkspaceState::new(workspace_id);
    let report = state.apply_batch(&fetched).unwrap();

    assert!(report.applied_events.is_empty());
    assert_eq!(report.gaps.len(), 1);
    assert_eq!(report.gaps[0].event_id, message.event_id);
    assert_eq!(report.gaps[0].missing_parent_ids, vec![missing_parent_id]);
    assert!(!state.messages.contains_key(&message_id));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn partial_replica_rejects_message_when_proof_does_not_invite_author() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let outsider = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::from_bytes([7; 32]);
    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite_someone_else = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: outsider.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "not authorized by proof",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let transport = DirectTransport;

    assert!(
        transport
            .publish_event_with_proof(&peer, message, vec![root, invite_someone_else, channel])
            .await
            .is_err()
    );
    assert!(transport.fetch_inventory(&peer).await.unwrap().is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn net_r02_allows_historical_invite_then_removal_proof_and_full_replica_reinvite_but_blocks_partial_resurrection()
 {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member_m = DeviceIdentity::generate();
    let member_n = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let content_key = ContentKey::from_bytes([19; 32]);

    let mut root_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    );
    root_s.timestamp.physical_ms = 100;
    let root = owner.sign_event(root_s);

    let mut channel_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel_s.timestamp.physical_ms = 110;
    let channel = owner.sign_event(channel_s);

    let mut invite_m_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member_m.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    );
    invite_m_s.timestamp.physical_ms = 120;
    let invite_m = owner.sign_event(invite_m_s);

    let mut remove_m_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberRemoved {
            removed_device_id: member_m.device_id().clone(),
        },
    );
    remove_m_s.timestamp.physical_ms = 200;
    let remove_m = owner.sign_event(remove_m_s);

    let mut invite_n_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member_n.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    );
    invite_n_s.timestamp.physical_ms = 210;
    let invite_n = owner.sign_event(invite_n_s);

    let message_id = MessageId::new();
    let mut msg_n_s = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member_n.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &message_id,
                "valid member after M removal",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    );
    msg_n_s.timestamp.physical_ms = 220;
    let msg_n = member_n.sign_event(msg_n_s);

    let transport = DirectTransport;
    // Historical proof chain containing MemberInvited(M) -> MemberRemoved(M) succeeds for member_n!
    transport
        .publish_event_with_proof(
            &peer,
            msg_n,
            vec![
                root.clone(),
                channel.clone(),
                invite_m.clone(),
                remove_m.clone(),
                invite_n.clone(),
            ],
        )
        .await
        .unwrap();

    // Even with M now pinned as revoked on the partial replica, replaying the historical chain
    // in proof_events plus a new message from N must succeed without resurrecting M.
    let msg_n2_id = MessageId::new();
    let mut msg_n2_s = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member_n.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: msg_n2_id.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &msg_n2_id,
                "second message with historical proof",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    );
    msg_n2_s.timestamp.physical_ms = 230;
    let msg_n2 = member_n.sign_event(msg_n2_s);
    transport
        .publish_event_with_proof(
            &peer,
            msg_n2,
            vec![
                root.clone(),
                channel.clone(),
                invite_m.clone(),
                remove_m.clone(),
                invite_n.clone(),
            ],
        )
        .await
        .unwrap();

    // Partial replica MUST reject re-inviting M in publish_events even when root is in proof_events.
    let mut reinvite_m_s = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member_m.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    );
    reinvite_m_s.timestamp.physical_ms = 300;
    let reinvite_m = owner.sign_event(reinvite_m_s);
    assert!(
        transport
            .publish_event_with_proof(&peer, reinvite_m.clone(), vec![root.clone()])
            .await
            .is_err()
    );

    // Full replica (root stored locally) MUST allow authorized re-invite after removal.
    let full_store = EventStore::open_in_memory().unwrap();
    let full_server = DirectPeerServer::bind("127.0.0.1:0", full_store)
        .await
        .unwrap();
    let full_peer = PeerAddress {
        peer_id: PeerId("full-replica".to_owned()),
        endpoint: full_server.local_addr().unwrap().to_string(),
    };
    let (full_shutdown_tx, full_shutdown_rx) = oneshot::channel();
    let full_task =
        tokio::spawn(async move { full_server.serve_until_shutdown(full_shutdown_rx).await });
    transport
        .publish_events_with_authorization(
            &full_peer,
            vec![root, channel, invite_m, remove_m],
            Vec::new(),
            Vec::new(),
        )
        .await
        .unwrap();
    transport
        .publish_event(&full_peer, reinvite_m)
        .await
        .unwrap();

    full_shutdown_tx.send(()).unwrap();
    full_task.await.unwrap().unwrap();
    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn net_r04_and_r11_reject_snapshot_sequence_rollback_and_corrupt_persisted_pin() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("pin-monotonic".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let content_key = ContentKey::from_bytes([21; 32]);

    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let snapshot_seq2 = owner
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: root.event_id.clone(),
                root_author_device_id: owner.device_id().clone(),
                roles: vec![TrustSnapshotRole {
                    device_id: member.device_id().clone(),
                    role: WorkspaceRole::Member,
                }],
                channels: vec![TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: false,
                    creator_device_id: owner.device_id().clone(),
                    member_device_ids: Vec::new(),
                }],
                messages: Vec::new(),
                event_channels: Vec::new(),
                person_device_links: Vec::new(),
                invites: Vec::new(),
                join_requests: Vec::new(),
                removed_device_ids: Vec::new(),
                effective_root_owner_device_id: None,
                snapshot_sequence: Some(2),
                threshold_governance_epoch: Some(1),
                threshold_governance_policy: None,
                threshold_governance_proposals: Vec::new(),
                threshold_recovery_authorizations: Vec::new(),
            },
            root.clone(),
        )
        .unwrap();
    let snapshot_seq1 = owner
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: root.event_id.clone(),
                root_author_device_id: owner.device_id().clone(),
                roles: vec![TrustSnapshotRole {
                    device_id: member.device_id().clone(),
                    role: WorkspaceRole::Member,
                }],
                channels: vec![TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: false,
                    creator_device_id: owner.device_id().clone(),
                    member_device_ids: Vec::new(),
                }],
                messages: Vec::new(),
                event_channels: Vec::new(),
                person_device_links: Vec::new(),
                invites: Vec::new(),
                join_requests: Vec::new(),
                removed_device_ids: Vec::new(),
                effective_root_owner_device_id: None,
                snapshot_sequence: Some(1),
                threshold_governance_epoch: Some(1),
                threshold_governance_policy: None,
                threshold_governance_proposals: Vec::new(),
                threshold_recovery_authorizations: Vec::new(),
            },
            root,
        )
        .unwrap();

    let msg_id_1 = MessageId::new();
    let msg1 = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: msg_id_1.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &msg_id_1,
                "seq 2 message",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));
    let transport = DirectTransport;
    transport
        .publish_event_with_trust_snapshot(&peer, msg1, snapshot_seq2)
        .await
        .unwrap();

    let msg_id_2 = MessageId::new();
    let msg2 = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: msg_id_2.clone(),
            sealed_markdown: seal_message_markdown(
                "workspace-key-1",
                &content_key,
                &workspace_id,
                &channel_id,
                &msg_id_2,
                "stale rollback snapshot",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));
    let err = transport
        .publish_event_with_trust_snapshot(&peer, msg2.clone(), snapshot_seq1)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("sequence regression"));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();

    // NET-R11: corrupt persisted trust pin row fails closed.
    let corrupt_store = EventStore::open_in_memory().unwrap();
    corrupt_store
        .put_local_state_entry("direct_trust_pins_v1", &workspace_id.0, 1, b"{not-json")
        .unwrap();
    let corrupt_server = DirectPeerServer::bind("127.0.0.1:0", corrupt_store)
        .await
        .unwrap();
    let corrupt_peer = PeerAddress {
        peer_id: PeerId("corrupt-pin".to_owned()),
        endpoint: corrupt_server.local_addr().unwrap().to_string(),
    };
    let (corrupt_tx, corrupt_rx) = oneshot::channel();
    let corrupt_task =
        tokio::spawn(async move { corrupt_server.serve_until_shutdown(corrupt_rx).await });
    let corrupt_err = transport
        .publish_event(&corrupt_peer, msg2)
        .await
        .unwrap_err();
    assert!(
        corrupt_err
            .to_string()
            .contains("corrupt persisted trust pin")
    );

    corrupt_tx.send(()).unwrap();
    corrupt_task.await.unwrap().unwrap();
}
