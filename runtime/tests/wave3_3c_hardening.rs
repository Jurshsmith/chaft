#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;

use chaft_crypto::{ContentKey, seal_message_markdown};
use chaft_identity::DeviceIdentity;
use chaft_net::{ChaftTransport, NetError, PeerAddress, PeerId};
use chaft_net_direct::{
    DirectPeerServer, DirectTransport, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE, SyncPeerStore,
    load_sorted_rbsr_items_from_store, reconcile_rbsr_with_transport,
};
use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig};
use chaft_runtime::LocalRuntime;
use chaft_store::EventStore;
use chaft_sync::pull_workspace_from_peer;
use chaft_types::{
    ChannelId, EventBody, MessageId, SignableEvent, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};
use tokio::sync::oneshot;

async fn spawn_direct_server(
    store: EventStore,
    peer_id: &str,
) -> (
    PeerAddress,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<Result<(), NetError>>,
) {
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId(peer_id.to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    (peer, shutdown_tx, task)
}

#[tokio::test]
async fn net01_direct_server_pins_workspace_root_and_rejects_forged_root_snapshot() {
    let db_dir = tempfile::tempdir().unwrap();
    let db_path = db_dir.path().join("events.db");

    let owner = DeviceIdentity::generate();
    let attacker = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();

    let legit_root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Pinned Workspace".to_owned(),
        },
    ));
    let legit_channel = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));

    let store = EventStore::open(&db_path).unwrap();
    store.append_event(&legit_root).unwrap();
    store.append_event(&legit_channel).unwrap();

    let (peer, shutdown_tx, task) = spawn_direct_server(store, "pin-server").await;
    let transport = DirectTransport;

    // Attacker mints a self-consistent TrustSnapshot claiming Attacker created `workspace_id`
    // under a distinct forged root event.
    let forged_root = attacker.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        attacker.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Forged Workspace".to_owned(),
        },
    ));
    let forged_snapshot = attacker
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: forged_root.event_id.clone(),
                root_author_device_id: attacker.device_id().clone(),
                roles: vec![TrustSnapshotRole {
                    device_id: attacker.device_id().clone(),
                    role: WorkspaceRole::Owner,
                }],
                channels: vec![TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: false,
                    creator_device_id: attacker.device_id().clone(),
                    member_device_ids: vec![attacker.device_id().clone()],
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
            forged_root.clone(),
        )
        .unwrap();

    let message_id = MessageId::new();
    let key = ContentKey::from_bytes([11; 32]);
    let forged_msg = attacker.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        attacker.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &message_id,
                "injected via forged root snapshot",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let err = transport
        .publish_events_with_authorization(
            &peer,
            vec![forged_msg.clone()],
            Vec::new(),
            vec![forged_snapshot.clone()],
        )
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("root mismatch"),
        "expected root pinning rejection, got: {err}"
    );
    assert!(
        !transport
            .fetch_workspace_inventory(&peer, &workspace_id)
            .await
            .unwrap()
            .contains(&forged_msg.event_id)
    );

    // Also reject publishing a conflicting second WorkspaceCreated event directly.
    let err2 = transport
        .publish_event(&peer, forged_root)
        .await
        .unwrap_err();
    assert!(err2.to_string().contains("root mismatch"));

    shutdown_tx.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn net02_direct_server_enforces_monotonic_revocation_across_stale_snapshots() {
    let db_dir = tempfile::tempdir().unwrap();
    let db_path = db_dir.path().join("events.db");

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let key = ContentKey::from_bytes([22; 32]);

    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Monotonic Revocation".to_owned(),
        },
    ));
    let mut invite_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    );
    invite_signable.parents = vec![root.event_id.clone()];
    let invite = owner.sign_event(invite_signable);

    let mut channel_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel_signable.parents = vec![invite.event_id.clone()];
    let channel = owner.sign_event(channel_signable);

    // Owner mints snapshot BEFORE removing member (stale snapshot).
    let stale_snapshot = owner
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
                    member_device_ids: vec![member.device_id().clone()],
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
            root.clone(),
        )
        .unwrap();

    // Newer snapshot records removal, even on a partial replica without full history.
    let newer_revoking_snapshot = owner
        .sign_trust_snapshot(
            TrustSnapshot {
                schema_version: 1,
                workspace_id: workspace_id.clone(),
                root_event_id: root.event_id.clone(),
                root_author_device_id: owner.device_id().clone(),
                roles: Vec::new(),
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
                removed_device_ids: vec![member.device_id().clone()],
                effective_root_owner_device_id: None,
                snapshot_sequence: None,
                threshold_governance_epoch: None,
                threshold_governance_policy: None,
                threshold_governance_proposals: Vec::new(),
                threshold_recovery_authorizations: Vec::new(),
            },
            root.clone(),
        )
        .unwrap();

    // Partial-replica store starts empty!
    let store = EventStore::open(&db_path).unwrap();
    let (peer, shutdown_tx, task) = spawn_direct_server(store, "revocation-server").await;
    let transport = DirectTransport;

    // Owner publishes an authorized message with the newer revoking snapshot,
    // persisting both root pin and monotonic revocation into EventStore local state.
    let owner_msg_id = MessageId::new();
    let owner_msg = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: owner_msg_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &owner_msg_id,
                "owner msg after revocation",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));
    transport
        .publish_events_with_authorization(
            &peer,
            vec![owner_msg],
            Vec::new(),
            vec![newer_revoking_snapshot],
        )
        .await
        .unwrap();

    // Restart server on the same DB to prove persisted trust pin state survives restart.
    shutdown_tx.send(()).unwrap();
    task.await.unwrap().unwrap();
    let restarted_store = EventStore::open(&db_path).unwrap();
    let (peer2, shutdown_tx2, task2) =
        spawn_direct_server(restarted_store, "revocation-server-2").await;

    let rev_msg_id = MessageId::new();
    let revoked_msg = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: rev_msg_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &rev_msg_id,
                "stale snapshot replay by revoked device",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    ));

    let err = transport
        .publish_events_with_authorization(
            &peer2,
            vec![revoked_msg.clone()],
            Vec::new(),
            vec![stale_snapshot],
        )
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("revoked"),
        "expected monotonic revocation rejection, got: {err}"
    );
    assert!(
        !transport
            .fetch_workspace_inventory(&peer2, &workspace_id)
            .await
            .unwrap()
            .contains(&revoked_msg.event_id)
    );

    // Owner also cannot publish an event attempting to re-authorize the revoked device.
    let re_invite = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let _ = channel;
    let err2 = transport
        .publish_events_with_authorization(&peer2, vec![re_invite], vec![root, invite], Vec::new())
        .await
        .unwrap_err();
    assert!(err2.to_string().contains("revoked"));

    shutdown_tx2.send(()).unwrap();
    task2.await.unwrap().unwrap();
}

#[tokio::test]
async fn net03_pull_quarantines_unauthorized_and_dependent_events_while_preserving_valid_gaps() {
    let owner = DeviceIdentity::generate();
    let intruder = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let key = ContentKey::from_bytes([33; 32]);

    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Zero Viral Pull".to_owned(),
        },
    ));
    let mut chan_sig = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    chan_sig.parents = vec![root.event_id.clone()];
    let channel = owner.sign_event(chan_sig);

    // Valid gap event from owner whose parent isn't served on Peer B.
    let unpulled_parent = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId::new(),
            name: "unpulled".to_owned(),
            is_private: false,
        },
    ));
    let valid_gap_msg_id = MessageId::new();
    let mut valid_gap_sig = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: valid_gap_msg_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &valid_gap_msg_id,
                "valid missing-parent gap",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    );
    valid_gap_sig.parents = vec![unpulled_parent.event_id.clone()];
    let valid_gap_event = owner.sign_event(valid_gap_sig);

    // Unauthorized event by uninvited `intruder`, PLUS a child event referencing `unauth.event_id`!
    let unauth = intruder.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        intruder.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: intruder.device_id().clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let unauth_child_id = MessageId::new();
    let mut child_sig = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        intruder.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: unauth_child_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &unauth_child_id,
                "child of unauthorized event",
            )
            .unwrap(),
            attachments: Vec::new(),
        },
    );
    child_sig.parents = vec![unauth.event_id.clone()];
    let unauth_child = intruder.sign_event(child_sig);

    // Malicious Peer B stores all events raw in its EventStore.
    let peer_b_store = EventStore::open_in_memory().unwrap();
    peer_b_store.append_event(&root).unwrap();
    peer_b_store.append_event(&channel).unwrap();
    peer_b_store.append_event(&valid_gap_event).unwrap();
    peer_b_store.append_event(&unauth).unwrap();
    peer_b_store.append_event(&unauth_child).unwrap();
    let (peer_b_addr, shutdown_b, task_b) = spawn_direct_server(peer_b_store, "peer-b").await;

    // Honest Peer A pulls from Peer B.
    let peer_a_store = EventStore::open_in_memory().unwrap();
    let transport = DirectTransport;
    let report_a = pull_workspace_from_peer(
        &transport,
        &peer_b_addr,
        &peer_a_store,
        workspace_id.clone(),
    )
    .await
    .unwrap();

    // Unauthorized event and its dependent child MUST be quarantined, NEVER stored in Peer A!
    assert!(report_a.ignored_event_ids.contains(&unauth.event_id));
    assert!(report_a.ignored_event_ids.contains(&unauth_child.event_id));
    let a_servable = peer_a_store
        .list_servable_event_ids_for_workspace(&workspace_id.0)
        .unwrap();
    assert!(a_servable.contains(&root.event_id));
    assert!(a_servable.contains(&channel.event_id));
    assert!(a_servable.contains(&valid_gap_event.event_id));
    assert!(!a_servable.contains(&unauth.event_id));
    assert!(!a_servable.contains(&unauth_child.event_id));
    assert!(peer_a_store.get_event(&unauth.event_id).unwrap().is_none());
    assert!(
        peer_a_store
            .get_event(&unauth_child.event_id)
            .unwrap()
            .is_none()
    );

    // Honest Peer C pulls from Honest Peer A -> zero viral persistence!
    let (peer_a_addr, shutdown_a, task_a) = spawn_direct_server(peer_a_store, "peer-a").await;
    let peer_c_store = EventStore::open_in_memory().unwrap();
    let report_c = pull_workspace_from_peer(
        &transport,
        &peer_a_addr,
        &peer_c_store,
        workspace_id.clone(),
    )
    .await
    .unwrap();
    assert!(report_c.ignored_event_ids.is_empty());
    let c_servable = peer_c_store
        .list_servable_event_ids_for_workspace(&workspace_id.0)
        .unwrap();
    assert!(!c_servable.contains(&unauth.event_id));
    assert!(!c_servable.contains(&unauth_child.event_id));

    shutdown_b.send(()).unwrap();
    shutdown_a.send(()).unwrap();
    task_b.await.unwrap().unwrap();
    task_a.await.unwrap().unwrap();
}

#[tokio::test]
async fn net05_large_publish_batch_validates_incrementally_without_quadratic_stall() {
    let owner = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let key = ContentKey::from_bytes([44; 32]);

    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Large Batch".to_owned(),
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

    let store = EventStore::open_in_memory().unwrap();
    store.append_event(&root).unwrap();
    store.append_event(&channel).unwrap();
    for i in 0..140 {
        let message_id = MessageId::new();
        let ev = owner.sign_event(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.device_id().clone(),
            EventBody::MessageCreatedEncrypted {
                message_id: message_id.clone(),
                sealed_markdown: seal_message_markdown(
                    "wk-1",
                    &key,
                    &workspace_id,
                    &channel_id,
                    &message_id,
                    &format!("history-{i}"),
                )
                .unwrap(),
                attachments: Vec::new(),
            },
        ));
        store.append_event(&ev).unwrap();
    }

    let mut pending = Vec::new();
    for i in 0..140 {
        let message_id = MessageId::new();
        let ev = owner.sign_event(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.device_id().clone(),
            EventBody::MessageCreatedEncrypted {
                message_id: message_id.clone(),
                sealed_markdown: seal_message_markdown(
                    "wk-1",
                    &key,
                    &workspace_id,
                    &channel_id,
                    &message_id,
                    &format!("pending-{i}"),
                )
                .unwrap(),
                attachments: Vec::new(),
            },
        ));
        pending.push(ev);
    }

    let (peer, shutdown_tx, task) = spawn_direct_server(store, "perf-server").await;
    let transport = DirectTransport;
    let started = std::time::Instant::now();
    transport
        .publish_events_with_authorization(&peer, pending, Vec::new(), Vec::new())
        .await
        .unwrap();
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "publish batch took unexpectedly long: {elapsed:?}"
    );
    assert_eq!(
        transport
            .fetch_workspace_inventory(&peer, &workspace_id)
            .await
            .unwrap()
            .len(),
        282
    );

    shutdown_tx.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn keyset_cursor_pagination_handles_multi_page_and_legacy_offset_cleanly() {
    let owner = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let total_events = MAX_INVENTORY_EVENT_IDS_PER_RESPONSE + 50;
    let store = EventStore::open_in_memory().unwrap();
    let mut expected_ids = Vec::with_capacity(total_events);
    for i in 0..total_events {
        let ev = owner.sign_event(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.device_id().clone(),
            EventBody::ChannelCreated {
                channel_id: ChannelId::new(),
                name: format!("c-{i}"),
                is_private: false,
            },
        ));
        expected_ids.push(ev.event_id.clone());
        store.append_event(&ev).unwrap();
    }

    let (peer, shutdown_tx, task) = spawn_direct_server(store, "keyset-server").await;
    let transport = DirectTransport;

    // Keyset multi-page fetch gets all 1074 unique IDs without skips or duplicates.
    let fetched = transport
        .fetch_workspace_inventory(&peer, &workspace_id)
        .await
        .unwrap();
    assert_eq!(fetched, expected_ids);

    // Explicit legacy offset page still succeeds cleanly.
    let legacy_page = DirectTransport::fetch_inventory_page(
        &peer,
        Some(&workspace_id),
        MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
        100,
    )
    .await
    .unwrap();
    assert_eq!(legacy_page.event_ids.len(), 50);

    shutdown_tx.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn frontier_rbsr_converges_diverging_workspaces_over_direct_and_iroh() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let runtime_a = LocalRuntime::open(dir_a.path(), None).unwrap();
    let runtime_b = LocalRuntime::open(dir_b.path(), None).unwrap();

    let created = runtime_a.create_workspace("RBSR Sync", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    runtime_a
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    runtime_a
        .invite_member(
            workspace_id.clone(),
            runtime_b.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();

    // Sync initial workspace state to B via RBSR pull, publish key package, then sync OpenMLS keys.
    let (peer_a_direct, shutdown_a, task_a) = spawn_direct_server(
        EventStore::open(runtime_a.paths().event_store.clone()).unwrap(),
        "peer-a",
    )
    .await;
    runtime_b
        .pull_workspace_direct_rbsr(&DirectTransport, &peer_a_direct, workspace_id.clone())
        .await
        .unwrap();
    runtime_b
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    shutdown_a.send(()).unwrap();
    task_a.await.unwrap().unwrap();

    let (peer_b_direct, shutdown_b, task_b) = spawn_direct_server(
        EventStore::open(runtime_b.paths().event_store.clone()).unwrap(),
        "peer-b-init",
    )
    .await;
    runtime_a
        .sync_workspace_direct_rbsr(&DirectTransport, &peer_b_direct, workspace_id.clone())
        .await
        .unwrap();
    shutdown_b.send(()).unwrap();
    task_b.await.unwrap().unwrap();

    let (peer_a_direct2, shutdown_a2, task_a2) = spawn_direct_server(
        EventStore::open(runtime_a.paths().event_store.clone()).unwrap(),
        "peer-a-2",
    )
    .await;
    runtime_b
        .pull_workspace_direct_rbsr(&DirectTransport, &peer_a_direct2, workspace_id.clone())
        .await
        .unwrap();
    shutdown_a2.send(()).unwrap();
    task_a2.await.unwrap().unwrap();

    // Diverge both sides above RBSR_LEAF_THRESHOLD (64): post 70 messages on A and 70 on B.
    for i in 0..70 {
        runtime_a
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("from-a-{i}"),
            )
            .unwrap();
        runtime_b
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("from-b-{i}"),
            )
            .unwrap();
    }

    // Reconcile A <-> B over native Iroh RBSR!
    let iroh_b = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open(runtime_b.paths().event_store.clone()).unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer_b_iroh = PeerAddress {
        peer_id: PeerId(iroh_b.endpoint_url()),
        endpoint: iroh_b.endpoint_url(),
    };
    let iroh_transport = IrohTransport::default();

    // Check RBSR round count & symmetric diff before syncing.
    let a_items = load_sorted_rbsr_items_from_store(
        &EventStore::open(runtime_a.paths().event_store.clone()).unwrap(),
        Some(&workspace_id.0),
    )
    .unwrap();
    let diff =
        reconcile_rbsr_with_transport(&iroh_transport, &peer_b_iroh, Some(&workspace_id), a_items)
            .await
            .unwrap();
    assert!(diff.rounds >= 2);
    assert_eq!(diff.local_only_event_ids.len(), 70);
    assert_eq!(diff.remote_only_event_ids.len(), 70);

    let synced = runtime_a
        .sync_workspace_direct_rbsr(&iroh_transport, &peer_b_iroh, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(synced.published.published_event_ids.len(), 70);
    assert_eq!(synced.pulled.fetched_event_ids.len(), 70);

    iroh_b.close().await.unwrap();

    let final_a = EventStore::open(runtime_a.paths().event_store.clone())
        .unwrap()
        .list_servable_event_ids_for_workspace(&workspace_id.0)
        .unwrap()
        .into_iter()
        .collect::<BTreeSet<_>>();
    let final_b = EventStore::open(runtime_b.paths().event_store.clone())
        .unwrap()
        .list_servable_event_ids_for_workspace(&workspace_id.0)
        .unwrap()
        .into_iter()
        .collect::<BTreeSet<_>>();
    assert_eq!(final_a, final_b);
    assert!(final_a.len() >= 142);
}
