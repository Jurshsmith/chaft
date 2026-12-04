use super::*;

#[tokio::test]
async fn runtime_direct_publish_skips_unmaterialized_gap_events_and_their_blobs() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice.create_workspace("Gap Publish", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "publish materialized only",
        )
        .unwrap();

    let gap_blob_hash = "f".repeat(64);
    let missing_parent_id = EventId("evt_missing_parent".to_owned());
    let mut gap_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        alice.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: PayloadEncryption::DevelopmentPlaintext,
                key_id: "gap-key".to_owned(),
                nonce: Vec::new(),
                aad: Vec::new(),
                bytes: b"stored but incomplete".to_vec(),
            },
            attachments: vec![AttachmentRef {
                blob_hash: gap_blob_hash.clone(),
                media_type: "text/plain".to_owned(),
                byte_len: 5,
                display_name: "gap.txt".to_owned(),
                attachment_id: String::new(),
                encryption: None,
            }],
        },
    );
    gap_message.parents = vec![missing_parent_id.clone()];
    let gap_message = alice.identity.sign_event(gap_message);
    alice.store.append_event(&gap_message).unwrap();
    insert_corrupt_event_json(
        alice_dir.path(),
        &workspace_id,
        "evt_corrupt_publish_queue_tripwire",
    );
    assert!(
        alice
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let queue = alice.workspace_publish_queue(workspace_id.clone()).unwrap();

    assert_eq!(queue.workspace_id, workspace_id.0);
    assert_eq!(queue.publishable_event_ids.len(), 3);
    assert_eq!(queue.backup_event_ids.len(), 1);
    assert!(queue.available_blob_hashes.is_empty());
    assert!(queue.missing_blob_hashes.is_empty());
    assert!(!queue.missing_blob_hashes.contains(&gap_blob_hash));
    assert_eq!(queue.summary.publishable_event_count, 3);
    assert_eq!(queue.summary.backup_event_count, 1);
    assert_eq!(queue.summary.available_blob_count, 0);
    assert_eq!(queue.summary.missing_blob_count, 0);
    assert_eq!(queue.summary.skipped_gap_count, 1);
    assert_eq!(queue.summary.queued_message_event_count, 1);
    assert_eq!(queue.summary.queued_attachment_blob_count, 0);
    assert!(!queue.summary.has_missing_local_blobs);
    assert!(queue.summary.has_skipped_gaps);
    assert!(!queue.summary.is_complete);
    assert!(queue.summary.oldest_event_physical_ms.is_some());
    assert!(queue.summary.newest_event_physical_ms.is_some());
    let message_channel_summary = queue
        .summary
        .channels
        .iter()
        .find(|summary| summary.channel_id.as_deref() == Some(channel_id.0.as_str()))
        .unwrap();
    assert_eq!(message_channel_summary.publishable_event_count, 1);
    assert_eq!(message_channel_summary.backup_event_count, 1);
    assert_eq!(message_channel_summary.queued_message_event_count, 1);
    assert_eq!(message_channel_summary.queued_attachment_blob_count, 0);
    assert_eq!(message_channel_summary.missing_blob_count, 0);
    assert_eq!(
        queue.skipped_gaps,
        vec![PulledWorkspaceGap {
            event_id: gap_message.event_id.0.clone(),
            missing_parent_ids: vec![missing_parent_id.0.clone()],
        }]
    );

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let inventory = transport
        .fetch_workspace_inventory(&peer, &workspace_id)
        .await
        .unwrap();

    assert_eq!(published.published_event_ids.len(), 3);
    assert!(
        !published
            .published_event_ids
            .contains(&gap_message.event_id.0)
    );
    assert!(published.missing_blob_hashes.is_empty());
    assert!(!published.missing_blob_hashes.contains(&gap_blob_hash));
    assert_eq!(
        published.skipped_gaps,
        vec![PulledWorkspaceGap {
            event_id: gap_message.event_id.0.clone(),
            missing_parent_ids: vec![missing_parent_id.0],
        }]
    );
    assert_eq!(inventory.len(), 3);
    assert!(!inventory.contains(&gap_message.event_id));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[test]
fn runtime_publish_queue_caps_samples_and_preserves_summary_counts() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Queue Cap", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    let queued_message_count = MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS + 5;
    let missing_blob_count = MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS + 3;
    let skipped_gap_count = MAX_PUBLISH_QUEUE_SKIPPED_GAP_SAMPLE_ROWS + 2;

    for index in 0..queued_message_count {
        let attachment = (index < missing_blob_count).then(|| AttachmentRef {
            blob_hash: format!("{index:064x}"),
            media_type: "application/octet-stream".to_owned(),
            byte_len: 8,
            display_name: format!("missing-{index}.bin"),
            attachment_id: String::new(),
            encryption: Some(EncryptedBlobRef {
                mode: PayloadEncryption::Aes256GcmSiv,
                key_id: "test-key".to_owned(),
                nonce: vec![0; 12],
                aad: Vec::new(),
                plaintext_byte_len: 8,
            }),
        });
        let event = runtime.identity.sign_event(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            runtime.device_id().clone(),
            EventBody::MessageCreatedEncrypted {
                message_id: MessageId::new(),
                sealed_markdown: SealedPayload {
                    mode: PayloadEncryption::Aes256GcmSiv,
                    key_id: "test-key".to_owned(),
                    nonce: vec![0; 12],
                    aad: Vec::new(),
                    bytes: b"ciphertext".to_vec(),
                },
                attachments: attachment.into_iter().collect(),
            },
        ));
        runtime.store.append_event(&event).unwrap();
    }

    for index in 0..skipped_gap_count {
        let mut gap = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            runtime.device_id().clone(),
            EventBody::MessageCreatedEncrypted {
                message_id: MessageId::new(),
                sealed_markdown: SealedPayload {
                    mode: PayloadEncryption::Aes256GcmSiv,
                    key_id: "test-key".to_owned(),
                    nonce: vec![0; 12],
                    aad: Vec::new(),
                    bytes: b"gap-ciphertext".to_vec(),
                },
                attachments: Vec::new(),
            },
        );
        gap.parents = vec![EventId(format!("evt_missing_parent_{index:03}"))];
        let gap = runtime.identity.sign_event(gap);
        runtime.store.append_event(&gap).unwrap();
    }

    let queue = runtime.workspace_publish_queue(workspace_id).unwrap();

    assert_eq!(
        queue.publishable_event_ids.len(),
        MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(
        queue.backup_event_ids.len(),
        MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(
        queue.missing_blob_hashes.len(),
        MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(
        queue.skipped_gaps.len(),
        MAX_PUBLISH_QUEUE_SKIPPED_GAP_SAMPLE_ROWS
    );
    assert!(queue.available_blob_hashes.is_empty());
    assert!(queue.summary.publishable_event_count > queue.publishable_event_ids.len());
    assert!(queue.summary.backup_event_count > queue.backup_event_ids.len());
    assert_eq!(queue.summary.missing_blob_count, missing_blob_count);
    assert_eq!(queue.summary.skipped_gap_count, skipped_gap_count);
    assert!(queue.summary.has_missing_local_blobs);
    assert!(queue.summary.has_skipped_gaps);
    assert!(!queue.summary.is_complete);
}

#[tokio::test]
async fn invited_member_can_publish_encrypted_reply_to_replica() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Invited", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();

    let node_store_path = node_dir.path().join("events.db");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_to_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(published.workspace_id, workspace_id.0);
    assert_eq!(published.published_event_ids.len(), 3);

    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    bob.send_message(workspace_id.clone(), channel_id, "invited member reply")
        .unwrap();

    let bob_published = bob
        .publish_workspace_to_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(bob_published.workspace_id, workspace_id.0);
    assert_eq!(bob_published.published_event_ids.len(), 8);

    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert_eq!(inventory.len(), 8);
    assert_eq!(snapshot.timeline[0].body, "invited member reply");
    assert!(snapshot.timeline[0].encrypted);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();

    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_events_json = serde_json::to_string(
        &node_store
            .list_events_for_workspace(&workspace_id.0)
            .unwrap(),
    )
    .unwrap();
    assert!(!node_events_json.contains("invited member reply"));
}

#[tokio::test]
async fn invited_member_private_channel_reply_is_rejected_by_local_runtime() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Private Channel", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "owner private secret",
        )
        .unwrap();
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();

    let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", alice_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("alice".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    bob.send_message(workspace_id.clone(), public_channel_id, "public reply")
        .unwrap();
    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id.clone(), "owner private secret")
        .unwrap();
    let error = bob
        .send_message(workspace_id.clone(), private_channel_id, "private reply")
        .unwrap_err();
    let events = bob.workspace_events(&workspace_id).unwrap();

    assert_eq!(snapshot.channels.len(), 1);
    assert_eq!(snapshot.channels[0].name, "general");
    assert!(
        !snapshot
            .timeline
            .iter()
            .any(|item| item.body == "owner private secret")
    );
    assert!(search.hits.is_empty());
    assert!(
        error
            .to_string()
            .contains("not authorized for private channel")
    );
    assert_eq!(events.len(), 10);
    assert_eq!(
        events
            .iter()
            .filter(|event| {
                event.event.author_device_id == *bob.device_id()
                    && matches!(
                        &event.event.body,
                        EventBody::DeviceKeyPackagePublished { protocol, .. }
                            if protocol == OPENMLS_KEY_PACKAGE_PROTOCOL
                    )
            })
            .count(),
        AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT
    );
    assert!(
        !serde_json::to_string(&events)
            .unwrap()
            .contains("private reply")
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[test]
fn removed_workspace_member_cannot_append_future_messages() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Removed", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(exported_key).unwrap();
    bob.send_message(
        workspace_id.clone(),
        channel_id.clone(),
        "before workspace removal",
    )
    .unwrap();

    let removed = alice
        .remove_member(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    let removal_event = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == removed.event_id)
        .unwrap();
    bob.store.append_event(&removal_event).unwrap();

    let error = bob
        .send_message(workspace_id.clone(), channel_id, "after workspace removal")
        .unwrap_err();
    let snapshot = bob.workspace_snapshot(workspace_id).unwrap();
    let events_json = serde_json::to_string(&bob.store.list_events().unwrap()).unwrap();

    assert_eq!(removed.removed_device_id, bob.device_id().0);
    assert!(error.to_string().contains("not a workspace member"));
    assert!(
        !snapshot
            .members
            .iter()
            .any(|member| member.device_id == bob.device_id().0)
    );
    assert!(!events_json.contains("after workspace removal"));
}

#[test]
fn remove_member_with_key_rotation_rekeys_workspace_and_private_channels() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob_id = DeviceId("dev_removed_member".to_owned());
    let created = alice
        .create_workspace("Rotated Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    alice
        .invite_member(workspace_id.clone(), bob_id.clone(), WorkspaceRole::Member)
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob_id.clone(),
        )
        .unwrap();
    let old_workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let old_channel_key = alice
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();

    let removed = alice
        .remove_member_with_key_rotation(workspace_id.clone(), bob_id.clone())
        .unwrap();
    let public_message = alice
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "after rotated workspace removal",
        )
        .unwrap();
    let private_message = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "after rotated private removal",
        )
        .unwrap();
    let events = alice.workspace_events(&workspace_id).unwrap();
    let removal_index = events
        .iter()
        .position(|event| event.event_id.0 == removed.removal_event_id)
        .unwrap();
    let workspace_rotation_index = events
        .iter()
        .position(|event| event.event_id.0 == removed.workspace_key_rotation.event_id)
        .unwrap();
    let channel_rotation_index = events
        .iter()
        .position(|event| event.event_id.0 == removed.channel_key_rotations[0].event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: public_sealed,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == public_message.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted public message");
    };
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: private_sealed,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == private_message.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted private message");
    };

    assert_eq!(removed.removed_device_id, bob_id.0);
    assert_eq!(
        removed.workspace_key_rotation.previous_key_id,
        old_workspace_key.key_id
    );
    assert_eq!(removed.channel_key_rotations.len(), 1);
    assert_eq!(
        removed.channel_key_rotations[0].previous_key_id,
        old_channel_key.key_id
    );
    // Rekey while the author is still authorized, then remove logical
    // membership. The removed device never receives the new key bytes.
    assert!(workspace_rotation_index < channel_rotation_index);
    assert!(channel_rotation_index < removal_index);
    assert_eq!(public_sealed.key_id, removed.workspace_key_rotation.key_id);
    assert_eq!(
        private_sealed.key_id,
        removed.channel_key_rotations[0].key_id
    );
}

#[test]
fn composite_member_removal_revokes_openmls_before_workspace_membership() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Composite Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let bob_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(added.event_id)))
        .unwrap();

    let removed = alice
        .remove_member_with_openmls(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    let openmls_event_id = removed.openmls_event_id.clone().unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let openmls_index = alice_events
        .iter()
        .position(|event| event.event_id.0 == openmls_event_id)
        .unwrap();
    let removal_index = alice_events
        .iter()
        .position(|event| event.event_id.0 == removed.removal_event_id)
        .unwrap();
    for event in &alice_events {
        bob.store.append_event(event).unwrap();
    }

    let send_error = bob
        .send_message(
            workspace_id.clone(),
            channel_id,
            "after composite workspace removal",
        )
        .unwrap_err();
    let applied = bob
        .apply_openmls_workspace_group_commits(
            workspace_id.clone(),
            Some(EventId(openmls_event_id.clone())),
        )
        .unwrap();
    let snapshot = bob.workspace_snapshot(workspace_id).unwrap();

    assert_eq!(removed.removed_device_id, bob.device_id().0);
    assert!(openmls_index < removal_index);
    assert!(matches!(
        alice_events[openmls_index].event.body,
        EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
    ));
    assert!(matches!(
        alice_events[removal_index].event.body,
        EventBody::MemberRemoved { .. }
    ));
    assert!(send_error.to_string().contains("not a workspace member"));
    assert!(applied.self_removed);
    assert_eq!(applied.applied_event_ids, vec![openmls_event_id]);
    assert!(
        !snapshot
            .members
            .iter()
            .any(|member| member.device_id == bob.device_id().0)
    );
}

#[test]
fn composite_member_removal_authorizes_before_changing_encryption_keys() {
    let owner_dir = tempfile::tempdir().unwrap();
    let admin_dir = tempfile::tempdir().unwrap();
    let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let created = owner
        .create_workspace("Removal authority", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let owner_id = owner.device_id().clone();
    let admin_id = admin.device_id().clone();
    owner
        .invite_member(workspace_id.clone(), admin_id.clone(), WorkspaceRole::Admin)
        .unwrap();
    admin
        .import_workspace_key(owner.export_workspace_key(workspace_id.clone()).unwrap())
        .unwrap();
    for event in owner.workspace_events(&workspace_id).unwrap() {
        admin.store.append_event(&event).unwrap();
    }

    let events = owner.workspace_events(&workspace_id).unwrap();
    let owner_key = owner.export_workspace_key(workspace_id.clone()).unwrap();
    let admin_key = admin.export_workspace_key(workspace_id.clone()).unwrap();
    assert!(matches!(
        owner.remove_member_with_openmls(workspace_id.clone(), owner_id.clone()),
        Err(RuntimeError::Authorization(
            AuthorizationError::WorkspaceRootCannotBeRemoved { .. }
        ))
    ));
    assert!(matches!(
        owner.remove_member_with_key_rotation(workspace_id.clone(), owner_id),
        Err(RuntimeError::Authorization(
            AuthorizationError::WorkspaceRootCannotBeRemoved { .. }
        ))
    ));
    assert!(matches!(
        admin.remove_member_with_openmls(workspace_id.clone(), admin_id.clone()),
        Err(RuntimeError::Authorization(
            AuthorizationError::InsufficientRole { .. }
        ))
    ));
    assert!(matches!(
        admin.remove_member_with_key_rotation(workspace_id.clone(), admin_id),
        Err(RuntimeError::Authorization(
            AuthorizationError::InsufficientRole { .. }
        ))
    ));
    let admin_events = admin.workspace_events(&workspace_id).unwrap();
    assert_eq!(
        owner.workspace_events(&workspace_id).unwrap().len(),
        events.len()
    );
    assert_eq!(admin_events.len(), events.len());
    assert!(owner.export_workspace_key(workspace_id.clone()).unwrap() == owner_key);
    assert!(admin.export_workspace_key(workspace_id).unwrap() == admin_key);
}

#[tokio::test]
async fn channel_member_grant_allows_private_channel_reply_after_pull() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Private Grant", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let added = alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "owner private note",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let exported_channel_key = alice
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();

    let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", alice_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("alice".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    let keyless_snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let keyless_search = bob
        .search_workspace_messages(workspace_id.clone(), "owner private note")
        .unwrap();
    let keyless_send_error = bob
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "missing key reply",
        )
        .unwrap_err();

    assert_eq!(keyless_snapshot.timeline[0].body, "Encrypted message");
    assert!(keyless_search.hits.is_empty());
    assert!(matches!(
        keyless_send_error,
        RuntimeError::ChannelKeyMissing { .. }
    ));

    bob.import_channel_key(exported_channel_key).unwrap();
    bob.send_message(
        workspace_id.clone(),
        private_channel_id.clone(),
        "authorized private reply",
    )
    .unwrap();
    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id.clone(), "owner private note")
        .unwrap();

    assert_eq!(added.member_device_id, bob.device_id().0);
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|item| item.body == "owner private note")
    );
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|item| item.body == "authorized private reply")
    );
    assert_eq!(search.hits.len(), 1);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[test]
fn removed_channel_member_keeps_workspace_access_but_loses_private_channel() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Private Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id);

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let channel_key = alice
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(workspace_key).unwrap();
    bob.import_channel_key(channel_key).unwrap();
    bob.send_message(
        workspace_id.clone(),
        private_channel_id.clone(),
        "before channel removal",
    )
    .unwrap();

    let removed = alice
        .remove_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let removal_event = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == removed.event_id)
        .unwrap();
    bob.store.append_event(&removal_event).unwrap();

    let private_error = bob
        .send_message(
            workspace_id.clone(),
            private_channel_id,
            "after channel removal",
        )
        .unwrap_err();
    bob.send_message(
        workspace_id.clone(),
        public_channel_id,
        "public still allowed",
    )
    .unwrap();
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();
    let events_json = serde_json::to_string(&bob.store.list_events().unwrap()).unwrap();

    assert_eq!(removed.member_device_id, bob.device_id().0);
    assert!(
        private_error
            .to_string()
            .contains("not authorized for private channel")
    );
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|item| item.body == "public still allowed")
    );
    assert!(!events_json.contains("after channel removal"));
}

#[test]
fn remove_channel_member_with_key_rotation_rekeys_private_channel() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob_id = DeviceId("dev_removed_channel_member".to_owned());
    let created = alice
        .create_workspace("Rotated Channel Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    alice
        .invite_member(workspace_id.clone(), bob_id.clone(), WorkspaceRole::Member)
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob_id.clone(),
        )
        .unwrap();
    let old_channel_key = alice
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();

    let removed = alice
        .remove_channel_member_with_key_rotation(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob_id.clone(),
        )
        .unwrap();
    let private_message = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id,
            "after rotated channel removal",
        )
        .unwrap();
    let events = alice.workspace_events(&workspace_id).unwrap();
    let removal_index = events
        .iter()
        .position(|event| event.event_id.0 == removed.removal_event_id)
        .unwrap();
    let rotation_index = events
        .iter()
        .position(|event| event.event_id.0 == removed.channel_key_rotation.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown, ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == private_message.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted private message");
    };

    assert_eq!(removed.member_device_id, bob_id.0);
    assert_eq!(
        removed.channel_key_rotation.previous_key_id,
        old_channel_key.key_id
    );
    // Rekey while the author is still authorized, then remove logical
    // channel access. The removed device never receives the new key bytes.
    assert!(rotation_index < removal_index);
    assert_eq!(sealed_markdown.key_id, removed.channel_key_rotation.key_id);
}

#[test]
fn composite_channel_member_removal_revokes_openmls_before_channel_access() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Composite Channel Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(workspace_key).unwrap();
    let bob_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    let added = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.join_openmls_channel_group(
        workspace_id.clone(),
        private_channel_id.clone(),
        Some(EventId(added.event_id)),
    )
    .unwrap();

    let removed = alice
        .remove_channel_member_with_openmls(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let openmls_event_id = removed.openmls_event_id.clone().unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let openmls_index = alice_events
        .iter()
        .position(|event| event.event_id.0 == openmls_event_id)
        .unwrap();
    let removal_index = alice_events
        .iter()
        .position(|event| event.event_id.0 == removed.removal_event_id)
        .unwrap();
    for event in &alice_events {
        bob.store.append_event(event).unwrap();
    }

    let private_error = bob
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "after composite channel removal",
        )
        .unwrap_err();
    bob.send_message(
        workspace_id.clone(),
        public_channel_id,
        "public after composite channel removal",
    )
    .unwrap();
    let applied = bob
        .apply_openmls_channel_group_commits(
            workspace_id.clone(),
            private_channel_id,
            Some(EventId(openmls_event_id.clone())),
        )
        .unwrap();

    assert_eq!(removed.member_device_id, bob.device_id().0);
    assert!(openmls_index < removal_index);
    assert!(matches!(
        alice_events[openmls_index].event.body,
        EventBody::OpenMlsChannelGroupMemberRemoved { .. }
    ));
    assert!(matches!(
        alice_events[removal_index].event.body,
        EventBody::ChannelMemberRemoved { .. }
    ));
    assert!(
        private_error
            .to_string()
            .contains("not authorized for private channel")
    );
    assert!(applied.self_removed);
    assert_eq!(applied.applied_event_ids, vec![openmls_event_id]);
}

#[test]
fn member_removal_stays_pending_when_recorded_openmls_state_is_missing() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Pending MLS Revocation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let channel_id = ChannelId(private_channel.channel_id);
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let packages = bob
        .ensure_openmls_device_key_packages(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(packages[0].key_package_id.clone()),
        )
        .unwrap();
    alice
        .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
        .unwrap();
    alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(packages[1].key_package_id.clone()),
        )
        .unwrap();

    let openmls_index = OpenMlsAutoProvisionIndex::from_events(
        &alice.materialized_workspace_events(&workspace_id).unwrap(),
    );
    assert!(openmls_index.workspace_group_has_device(alice.device_id()));
    assert!(openmls_index.workspace_group_has_device(bob.device_id()));
    assert!(openmls_index.channel_group_has_device(&channel_id, alice.device_id()));
    assert!(openmls_index.channel_group_has_device(&channel_id, bob.device_id()));

    fs::remove_file(alice.openmls_workspace_group_path(&workspace_id)).unwrap();
    fs::remove_file(alice.openmls_channel_group_path(&workspace_id, &channel_id)).unwrap();

    assert!(matches!(
        alice.remove_channel_member_with_key_rotation(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        ),
        Err(RuntimeError::OpenMlsChannelRevocationPending { .. })
    ));
    assert!(matches!(
        alice.remove_channel_member_with_openmls(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        ),
        Err(RuntimeError::OpenMlsChannelGroupMissing { .. })
    ));
    assert!(matches!(
        alice.remove_member_with_key_rotation(workspace_id.clone(), bob.device_id().clone(),),
        Err(RuntimeError::OpenMlsWorkspaceRevocationPending { .. })
    ));
    assert!(matches!(
        alice.remove_member_with_openmls(workspace_id.clone(), bob.device_id().clone()),
        Err(RuntimeError::OpenMlsWorkspaceGroupMissing { .. })
    ));

    let snapshot = alice.workspace_snapshot(workspace_id.clone()).unwrap();
    assert!(
        snapshot
            .members
            .iter()
            .any(|member| member.device_id == bob.device_id().0)
    );
    assert!(
        snapshot
            .channels
            .iter()
            .find(|channel| channel.channel_id == channel_id.0)
            .unwrap()
            .member_device_ids
            .contains(&bob.device_id().0)
    );
    assert!(
        alice
            .workspace_events(&workspace_id)
            .unwrap()
            .iter()
            .all(|event| !matches!(
                event.event.body,
                EventBody::MemberRemoved { .. } | EventBody::ChannelMemberRemoved { .. }
            ))
    );
}

#[test]
fn member_removal_revokes_channel_only_openmls_access_without_workspace_group() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Channel-only MLS Removal", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let channel_id = ChannelId(private_channel.channel_id);
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .add_channel_member(workspace_id.clone(), channel_id, bob.device_id().clone())
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.ensure_openmls_device_key_packages(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    let provisioned = alice
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(provisioned.created_channel_group_ids.len(), 1);
    assert!(!alice.openmls_workspace_group_path(&workspace_id).exists());

    let removed = alice
        .remove_member_with_openmls(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    assert!(removed.openmls_event_id.is_none());
    assert_eq!(removed.channel_openmls_removal_count, 1);
    assert_eq!(removed.channel_openmls_event_ids.len(), 1);
    assert!(removed.manual_key_rotation.is_some());
    assert!(
        !alice
            .workspace_snapshot(workspace_id)
            .unwrap()
            .members
            .iter()
            .any(|member| member.device_id == bob.device_id().0)
    );
}
