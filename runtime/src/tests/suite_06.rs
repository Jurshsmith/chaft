use super::*;

#[test]
fn workspace_recovery_bundle_imports_legacy_blake3_kdf_bundle() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Legacy Recovery", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "legacy bundle plaintext",
        )
        .unwrap();
    let plaintext = WorkspaceRecoveryBundlePlaintext {
        schema_version: RECOVERY_BUNDLE_SCHEMA_VERSION,
        workspace_key: alice.export_workspace_key(workspace_id.clone()).unwrap(),
        channel_keys: Vec::new(),
    };
    let plaintext = serde_json::to_vec(&plaintext).unwrap();
    let kdf = WorkspaceRecoveryBundleKdf {
        name: RECOVERY_BUNDLE_KDF_BLAKE3_DERIVE_KEY.to_owned(),
        context: RECOVERY_BUNDLE_KDF_CONTEXT.to_owned(),
        salt: vec![9; RECOVERY_BUNDLE_SALT_LEN],
        memory_cost_kib: 0,
        time_cost: 0,
        parallelism: 0,
        output_len: 0,
    };
    let exporter_device_id = alice.device_id().clone();
    let wrapping_key = derive_recovery_bundle_key("legacy passphrase", &kdf).unwrap();
    let sealed_payload = seal_aes_256_gcm_siv(
        recovery_bundle_key_id(&workspace_id),
        &wrapping_key,
        &plaintext,
        &recovery_bundle_aad(
            &workspace_id,
            &exporter_device_id,
            kdf.name.as_str(),
            kdf.context.as_str(),
            &kdf.salt,
        ),
    )
    .unwrap();
    let bundle = WorkspaceRecoveryBundle {
        schema_version: RECOVERY_BUNDLE_SCHEMA_VERSION,
        workspace_id: workspace_id.0.clone(),
        exporter_device_id: exporter_device_id.0,
        kdf,
        sealed_payload,
    };

    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let imported = bob
        .import_workspace_recovery_bundle(bundle, "legacy passphrase")
        .unwrap();
    let decrypted = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(imported.imported_channel_count, 0);
    assert_eq!(imported.imported_channel_ids, Vec::<String>::new());
    assert_eq!(decrypted.timeline[0].body, "legacy bundle plaintext");
}

#[test]
fn workspace_recovery_bundle_wrong_passphrase_does_not_install_keys() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Recovery Failure", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "unavailable without key",
        )
        .unwrap();
    let bundle = alice
        .export_workspace_recovery_bundle(workspace_id.clone(), "right passphrase")
        .unwrap();

    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let error = bob
        .import_workspace_recovery_bundle(bundle, "wrong passphrase")
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::Crypto(CryptoError::OpenFailed)
    ));
    assert!(bob.decrypted_workspace_snapshot(workspace_id).is_err());
}

#[test]
fn workspace_rotation_keeps_old_attachments_savable() {
    const ATTACHMENT_TEXT: &str = "attachment from prior epoch";
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("epoch-one.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Attachment Epochs", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "old attachment",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let events_before_rotation = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } =
        &events_before_rotation[2].event.body
    else {
        panic!("expected encrypted message event");
    };
    let old_attachment = attachments[0].clone();

    runtime.rotate_workspace_key(workspace_id.clone()).unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "new key message",
        )
        .unwrap();
    let saved_path = tempdir.path().join("saved-old-attachment.txt");
    runtime
        .save_attachment_to_file(
            workspace_id,
            MessageId(sent.message_id),
            old_attachment.blob_hash,
            &saved_path,
        )
        .unwrap();

    assert_eq!(fs::read_to_string(saved_path).unwrap(), ATTACHMENT_TEXT);
}

#[test]
fn private_channel_messages_use_channel_key_not_workspace_key() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Private Keys", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "channel scoped secret",
        )
        .unwrap();

    let workspace_key = WorkspaceKey::load(&runtime.workspace_key_path(&workspace_id)).unwrap();
    let channel_key =
        ChannelKey::load(&runtime.channel_key_path(&workspace_id, &private_channel_id)).unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        message_id,
        sealed_markdown,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted private message event");
    };

    assert_eq!(sealed_markdown.key_id, channel_key.key_id);
    assert_ne!(sealed_markdown.key_id, workspace_key.key_id);
    assert!(
        open_message_markdown(
            &workspace_key.content_key,
            sealed_markdown,
            &workspace_id,
            &private_channel_id,
            message_id,
        )
        .is_err()
    );
    let opened = open_message_markdown(
        &channel_key.content_key,
        sealed_markdown,
        &workspace_id,
        &private_channel_id,
        message_id,
    )
    .unwrap();

    assert_eq!(opened, "channel scoped secret");
}

#[test]
fn runtime_rotates_private_channel_key_independently() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Private Key Epochs", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private first epoch",
        )
        .unwrap();
    let rotated = runtime
        .rotate_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private second epoch",
        )
        .unwrap();

    let workspace_key = WorkspaceKey::load(&runtime.workspace_key_path(&workspace_id)).unwrap();
    let channel_key =
        ChannelKey::load(&runtime.channel_key_path(&workspace_id, &private_channel_id)).unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let rotation_event = events
        .iter()
        .find(|event| event.event_id.0 == rotated.event_id)
        .unwrap();
    let encrypted_messages = events
        .iter()
        .filter_map(|event| match &event.event.body {
            EventBody::MessageCreatedEncrypted {
                message_id,
                sealed_markdown,
                ..
            } if event.event.channel_id.as_ref() == Some(&private_channel_id) => {
                Some((message_id, sealed_markdown))
            }
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(rotated.epoch, 2);
    assert_eq!(rotated.key_id, channel_key.key_id);
    assert_eq!(encrypted_messages[0].1.key_id, rotated.previous_key_id);
    assert_eq!(encrypted_messages[1].1.key_id, rotated.key_id);
    assert!(matches!(
        &rotation_event.event.body,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel { channel_id },
            epoch: 2,
            key_id,
            previous_key_id,
            algorithm,
        } if channel_id == &private_channel_id
            && key_id == &rotated.key_id
            && previous_key_id.as_deref() == Some(rotated.previous_key_id.as_str())
            && algorithm == CONTENT_KEY_ALGORITHM_AES_256_GCM_SIV
    ));
    assert!(
        workspace_key
            .resolve_content_key(&encrypted_messages[0].1.key_id)
            .is_none()
    );

    let first_key = channel_key
        .resolve_content_key(&encrypted_messages[0].1.key_id)
        .unwrap();
    let second_key = channel_key
        .resolve_content_key(&encrypted_messages[1].1.key_id)
        .unwrap();
    let first_opened = open_message_markdown(
        first_key.content_key(),
        encrypted_messages[0].1,
        &workspace_id,
        &private_channel_id,
        encrypted_messages[0].0,
    )
    .unwrap();
    let second_opened = open_message_markdown(
        second_key.content_key(),
        encrypted_messages[1].1,
        &workspace_id,
        &private_channel_id,
        encrypted_messages[1].0,
    )
    .unwrap();
    let decrypted = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(first_opened, "private first epoch");
    assert_eq!(second_opened, "private second epoch");
    assert!(
        decrypted
            .timeline
            .iter()
            .any(|item| item.body == "private first epoch")
    );
    assert!(
        decrypted
            .timeline
            .iter()
            .any(|item| item.body == "private second epoch")
    );
}

#[test]
fn runtime_rotates_workspace_manual_keys_for_suspected_compromise() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Manual Compromise Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "public before compromise rotation",
        )
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private before compromise rotation",
        )
        .unwrap();
    let old_workspace_key = runtime.export_workspace_key(workspace_id.clone()).unwrap();
    let old_channel_key = runtime
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();

    let rotated = runtime
        .rotate_workspace_manual_keys(workspace_id.clone())
        .unwrap();
    let public_after = runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "public after compromise rotation",
        )
        .unwrap();
    let private_after = runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private after compromise rotation",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let workspace_rotation_index = events
        .iter()
        .position(|event| event.event_id.0 == rotated.workspace_key_rotation.event_id)
        .unwrap();
    let channel_rotation_index = events
        .iter()
        .position(|event| event.event_id.0 == rotated.channel_key_rotations[0].event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: public_sealed,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == public_after.event_id)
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
        .find(|event| event.event_id.0 == private_after.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted private message");
    };
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let timeline_bodies = decrypted
        .timeline
        .iter()
        .map(|item| item.body.as_str())
        .collect::<Vec<_>>();

    assert_eq!(rotated.workspace_id, workspace_id.0);
    assert_eq!(
        rotated.workspace_key_rotation.previous_key_id,
        old_workspace_key.key_id
    );
    assert_eq!(rotated.workspace_key_rotation.epoch, 2);
    assert_eq!(rotated.channel_key_rotations.len(), 1);
    assert_eq!(
        rotated.channel_key_rotations[0].previous_key_id,
        old_channel_key.key_id
    );
    assert_eq!(rotated.channel_key_rotations[0].epoch, 2);
    assert_eq!(
        rotated.rotated_event_ids,
        vec![
            rotated.workspace_key_rotation.event_id.clone(),
            rotated.channel_key_rotations[0].event_id.clone()
        ]
    );
    assert!(workspace_rotation_index < channel_rotation_index);
    assert_eq!(public_sealed.key_id, rotated.workspace_key_rotation.key_id);
    assert_eq!(
        private_sealed.key_id,
        rotated.channel_key_rotations[0].key_id
    );
    assert!(timeline_bodies.contains(&"public before compromise rotation"));
    assert!(timeline_bodies.contains(&"private before compromise rotation"));
    assert!(timeline_bodies.contains(&"public after compromise rotation"));
    assert!(timeline_bodies.contains(&"private after compromise rotation"));
    assert!(matches!(
        &events[workspace_rotation_index].event.body,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            epoch: 2,
            key_id,
            previous_key_id,
            algorithm,
        } if key_id == &rotated.workspace_key_rotation.key_id
            && previous_key_id.as_deref()
                == Some(rotated.workspace_key_rotation.previous_key_id.as_str())
            && algorithm == CONTENT_KEY_ALGORITHM_AES_256_GCM_SIV
    ));
    assert!(matches!(
        &events[channel_rotation_index].event.body,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel { channel_id },
            epoch: 2,
            key_id,
            previous_key_id,
            algorithm,
        } if channel_id == &private_channel_id
            && key_id == &rotated.channel_key_rotations[0].key_id
            && previous_key_id.as_deref()
                == Some(rotated.channel_key_rotations[0].previous_key_id.as_str())
            && algorithm == CONTENT_KEY_ALGORITHM_AES_256_GCM_SIV
    ));
}

#[test]
fn runtime_creates_additional_channel_with_causal_parent() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let channel = runtime
        .create_channel(WorkspaceId(created.workspace_id.clone()), "ops", true)
        .unwrap();
    let snapshot = runtime
        .workspace_snapshot(WorkspaceId(created.workspace_id.clone()))
        .unwrap();
    let events = runtime
        .workspace_events(&WorkspaceId(created.workspace_id))
        .unwrap();

    assert_eq!(channel.workspace_id, snapshot.workspace_id);
    assert!(
        snapshot
            .channels
            .iter()
            .any(|channel| channel.name == "ops")
    );
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);
}

#[test]
fn runtime_new_events_join_concurrent_workspace_heads() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Concurrent", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let shared_parent = events[1].event_id.clone();

    let mut ops_channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_ops".to_owned()),
            name: "ops".to_owned(),
            is_private: false,
        },
    );
    ops_channel.parents = vec![shared_parent.clone()];
    let ops_channel = runtime.identity.sign_event(ops_channel);
    runtime.store.append_event(&ops_channel).unwrap();

    let mut design_channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_design".to_owned()),
            name: "design".to_owned(),
            is_private: false,
        },
    );
    design_channel.parents = vec![shared_parent];
    let design_channel = runtime.identity.sign_event(design_channel);
    runtime.store.append_event(&design_channel).unwrap();

    let sent = runtime
        .send_message(workspace_id.clone(), channel_id, "joins both heads")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let sent_event = events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();

    let mut expected_parents = vec![
        design_channel.event_id.clone(),
        ops_channel.event_id.clone(),
    ];
    expected_parents.sort();

    assert_eq!(sent_event.event.parents, expected_parents);
}

#[test]
fn runtime_new_events_ignore_incomplete_history_heads() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Partial Heads", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let first = runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "complete local head",
        )
        .unwrap();

    let mut incomplete_channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_incomplete_slice".to_owned()),
            name: "incomplete-slice".to_owned(),
            is_private: false,
        },
    );
    incomplete_channel.parents = vec![EventId("evt_missing_parent".to_owned())];
    let incomplete_channel = runtime.identity.sign_event(incomplete_channel);
    runtime.store.append_event(&incomplete_channel).unwrap();

    let second = runtime
        .send_message(workspace_id.clone(), channel_id, "after partial gap")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let second_event = events
        .iter()
        .find(|event| event.event_id.0 == second.event_id)
        .unwrap();
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(
        second_event.event.parents,
        vec![EventId(first.event_id.clone())]
    );
    assert!(
        !second_event
            .event
            .parents
            .contains(&incomplete_channel.event_id)
    );
    let message_bodies = snapshot
        .timeline
        .iter()
        .filter(|item| item.kind == chaft_app::TimelineItemKind::EncryptedMessage)
        .map(|item| item.body.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        message_bodies,
        vec!["complete local head", "after partial gap"]
    );
    assert_eq!(snapshot.gaps.len(), 1);
}

#[test]
fn runtime_new_events_ignore_invalid_signature_heads() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Invalid Signature Heads", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let first = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "valid local head")
        .unwrap();

    let mut forged_head = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        runtime.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged local head".to_owned(),
            attachments: Vec::new(),
        },
    );
    forged_head.parents = vec![EventId(first.event_id.clone())];
    let mut forged_head = runtime.identity.sign_event(forged_head);
    forged_head.signature[0] ^= 1;
    let forged_head_event_id = forged_head.event_id.clone();
    runtime.store.append_event(&forged_head).unwrap();

    let second = runtime
        .send_message(workspace_id.clone(), channel_id, "after forged head")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let second_event = events
        .iter()
        .find(|event| event.event_id.0 == second.event_id)
        .unwrap();
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(
        second_event.event.parents,
        vec![EventId(first.event_id.clone())]
    );
    assert!(!second_event.event.parents.contains(&forged_head_event_id));
    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(
        snapshot.invalid_signatures[0].event_id,
        forged_head_event_id.0
    );
    let message_bodies = snapshot
        .timeline
        .iter()
        .filter(|item| item.kind == chaft_app::TimelineItemKind::EncryptedMessage)
        .map(|item| item.body.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        message_bodies,
        vec!["valid local head", "after forged head"]
    );
}

#[tokio::test]
async fn runtime_pulls_workspace_from_peer_and_ignores_other_workspaces() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let primary = alice.create_workspace("Primary", "general").unwrap();
    alice
        .invite_member(
            WorkspaceId(primary.workspace_id.clone()),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .send_message(
            WorkspaceId(primary.workspace_id.clone()),
            ChannelId(primary.channel_id.clone()),
            "bob should not receive plaintext",
        )
        .unwrap();
    let other = alice.create_workspace("Other", "random").unwrap();
    drop(alice);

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
    let pulled = bob
        .pull_workspace_from_peer(&transport, &peer, WorkspaceId(primary.workspace_id.clone()))
        .await
        .unwrap();

    assert_eq!(pulled.workspace_id, primary.workspace_id);
    assert_eq!(pulled.fetched_event_ids.len(), 4);
    assert!(pulled.ignored_event_ids.is_empty());
    assert!(pulled.gaps.is_empty());

    let snapshot = bob
        .workspace_snapshot(WorkspaceId(primary.workspace_id.clone()))
        .unwrap();
    assert_eq!(snapshot.name, "Primary");
    assert_eq!(snapshot.channels[0].name, "general");
    assert_eq!(
        snapshot.timeline[0].kind,
        chaft_app::TimelineItemKind::EncryptedMessage
    );
    assert_eq!(snapshot.timeline[0].body, "Encrypted message");

    let primary_events = bob
        .workspace_events(&WorkspaceId(primary.workspace_id.clone()))
        .unwrap();
    let other_events = bob
        .workspace_events(&WorkspaceId(other.workspace_id))
        .unwrap();
    let primary_json = serde_json::to_string(&primary_events).unwrap();
    assert_eq!(primary_events.len(), 8);
    assert_eq!(
        primary_events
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
    assert!(other_events.is_empty());
    assert!(!primary_json.contains("bob should not receive plaintext"));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[test]
fn runtime_exports_root_signed_trust_snapshot_from_materialized_history() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Trust Snapshot", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();

    let snapshot = runtime.export_trust_snapshot(workspace_id.clone()).unwrap();

    assert_eq!(snapshot.snapshot.workspace_id, workspace_id);
    assert_eq!(
        snapshot.root_event.event_id,
        snapshot.snapshot.root_event_id
    );
    assert_eq!(
        snapshot.snapshot.root_author_device_id,
        runtime.device_id().clone()
    );
    assert!(
        snapshot
            .snapshot
            .channels
            .iter()
            .any(|channel| channel.channel_id.0 == created.channel_id && !channel.is_private)
    );
    assert!(snapshot.snapshot.channels.iter().any(|channel| {
        channel.channel_id.0 == private_channel.channel_id && channel.is_private
    }));
}

#[tokio::test]
async fn runtime_publishes_single_event_with_trust_snapshot_to_partial_replica() {
    let alice_dir = tempfile::tempdir().unwrap();
    let replica_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Partial Snapshot Publish", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "later slice with compact proof",
        )
        .unwrap();

    let replica_store = EventStore::open(replica_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", replica_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_event_direct_with_trust_snapshot(
            &transport,
            &peer,
            workspace_id,
            EventId(sent.event_id.clone()),
        )
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(published.published_event_ids, vec![sent.event_id.clone()]);
    assert_eq!(inventory, vec![EventId(sent.event_id)]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_backs_up_content_slices_with_trust_snapshot() {
    let alice_dir = tempfile::tempdir().unwrap();
    let replica_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Partial Snapshot Backup", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    let profile = alice
        .update_device_profile(workspace_id.clone(), "Replica Mira")
        .unwrap();
    let sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "backup slice with compact proof",
        )
        .unwrap();
    let reaction = alice
        .add_reaction(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            "+1",
        )
        .unwrap();

    let replica_store = EventStore::open(replica_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", replica_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-backup".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let repeated = alice
        .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id)
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(
        published.published_event_ids,
        vec![
            profile.event_id.clone(),
            sent.event_id.clone(),
            reaction.event_id.clone()
        ]
    );
    assert!(repeated.published_event_ids.is_empty());
    assert_eq!(
        inventory,
        vec![
            EventId(profile.event_id),
            EventId(sent.event_id),
            EventId(reaction.event_id)
        ]
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_backup_chunks_large_slices_with_chunk_scoped_trust_snapshots() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chunked Snapshot Backup", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let general_channel_id = ChannelId(created.channel_id.clone());
    let mut expected_event_ids = Vec::new();

    for index in 0..MAX_PUBLISH_EVENTS_PER_REQUEST {
        let sent = alice
            .send_message(
                workspace_id.clone(),
                general_channel_id.clone(),
                format!("general backup event {index}"),
            )
            .unwrap();
        expected_event_ids.push(sent.event_id);
    }

    let overflow_channel = alice
        .create_channel(workspace_id.clone(), "overflow", false)
        .unwrap();
    let overflow_channel_id = ChannelId(overflow_channel.channel_id.clone());
    let overflow = alice
        .send_message(
            workspace_id.clone(),
            overflow_channel_id.clone(),
            "overflow backup event",
        )
        .unwrap();
    expected_event_ids.push(overflow.event_id);

    let transport = CapturingBackupTransport::default();
    let peer = PeerAddress {
        peer_id: PeerId("captured-backup".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };

    let published = alice
        .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let publishes = transport.publishes();
    let captured_event_ids = publishes
        .iter()
        .flat_map(|publish| publish.events.iter().map(|event| event.event_id.0.clone()))
        .collect::<Vec<_>>();

    assert_eq!(published.published_event_ids, expected_event_ids);
    assert_eq!(captured_event_ids, published.published_event_ids);
    assert_eq!(publishes.len(), 2);
    assert_eq!(publishes[0].events.len(), MAX_PUBLISH_EVENTS_PER_REQUEST);
    assert_eq!(publishes[1].events.len(), 1);
    assert_eq!(publishes[0].snapshot.snapshot.channels.len(), 1);
    assert_eq!(
        publishes[0].snapshot.snapshot.channels[0].channel_id,
        general_channel_id
    );
    assert_eq!(publishes[1].snapshot.snapshot.channels.len(), 1);
    assert_eq!(
        publishes[1].snapshot.snapshot.channels[0].channel_id,
        overflow_channel_id
    );
    for publish in publishes {
        chaft_identity::verify_self_contained_trust_snapshot(&publish.snapshot).unwrap();
        for event in &publish.events {
            assert!(
                chaft_core::authorize_event_with_trust_snapshot(&publish.snapshot.snapshot, event)
                    .is_ok()
            );
        }
    }
}

#[tokio::test]
async fn runtime_backup_repairs_blobs_for_already_backed_up_events() {
    const ATTACHMENT_TEXT: &str = "backup repair attachment secret";
    let alice_dir = tempfile::tempdir().unwrap();
    let replica_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("repair.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Partial Blob Backup Repair", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "backup should repair this blob",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let message_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .cloned()
        .expect("sent attachment event should exist");
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &message_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();

    let replica_store = EventStore::open(replica_dir.path().join("events.db")).unwrap();
    replica_store.append_event(&message_event).unwrap();
    let replica_blob_path = replica_dir.path().join("blobs");
    let replica_blobs = BlobStore::open(&replica_blob_path).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", replica_store, replica_blobs)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-blob-backup".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let repaired = alice
        .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id)
        .await
        .unwrap();

    assert!(repaired.published_event_ids.is_empty());
    assert_eq!(
        repaired.published_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(repaired.missing_blob_hashes.is_empty());
    assert_eq!(
        transport
            .fetch_blob(&peer, &attachment.blob_hash)
            .await
            .unwrap(),
        BlobStore::open(alice.paths().blob_store.clone())
            .unwrap()
            .get_bytes(&attachment.blob_hash)
            .unwrap()
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_backup_includes_openmls_update_slices() {
    let alice_dir = tempfile::tempdir().unwrap();
    let replica_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Backup Slices", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id);

    let key_package = alice
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id)
        .unwrap();
    let updated = alice
        .update_workspace_openmls_groups(workspace_id.clone())
        .unwrap();

    let replica_store = EventStore::open(replica_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", replica_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-openmls-backup".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id)
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let expected_event_ids = std::iter::once(key_package.event_id.clone())
        .chain(updated.updated_event_ids.clone())
        .collect::<Vec<_>>();

    assert_eq!(published.published_event_ids, expected_event_ids);
    assert_eq!(
        inventory,
        published
            .published_event_ids
            .into_iter()
            .map(EventId)
            .collect::<Vec<_>>()
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_direct_pull_uses_workspace_scoped_inventory() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let primary = alice.create_workspace("Primary", "general").unwrap();
    alice
        .send_message(
            WorkspaceId(primary.workspace_id.clone()),
            ChannelId(primary.channel_id.clone()),
            "bob should receive only this workspace",
        )
        .unwrap();
    let other = alice.create_workspace("Other", "random").unwrap();
    alice
        .send_message(
            WorkspaceId(other.workspace_id.clone()),
            ChannelId(other.channel_id.clone()),
            "unrelated workspace event",
        )
        .unwrap();
    drop(alice);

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

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let transport = DirectTransport;
    let pulled = bob
        .pull_workspace_direct(&transport, &peer, WorkspaceId(primary.workspace_id.clone()))
        .await
        .unwrap();

    assert_eq!(pulled.workspace_id, primary.workspace_id);
    assert_eq!(pulled.fetched_event_ids.len(), 3);
    assert!(pulled.ignored_event_ids.is_empty());
    assert!(pulled.gaps.is_empty());
    assert!(
        bob.workspace_events(&WorkspaceId(other.workspace_id))
            .unwrap()
            .is_empty()
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}
