use super::*;

#[test]
fn runtime_updates_all_local_openmls_groups_for_suspected_compromise() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("OpenMLS Local Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    runtime
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "public before MLS compromise rotation",
        )
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private before MLS compromise rotation",
        )
        .unwrap();

    let updated = runtime
        .update_workspace_openmls_groups(workspace_id.clone())
        .unwrap();
    let public_after = runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "public after MLS compromise rotation",
        )
        .unwrap();
    let private_after = runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id,
            "private after MLS compromise rotation",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let workspace_update = updated.workspace_update.as_ref().unwrap();
    let workspace_update_index = events
        .iter()
        .position(|event| event.event_id.0 == workspace_update.event_id)
        .unwrap();
    let channel_update_index = events
        .iter()
        .position(|event| event.event_id.0 == updated.channel_updates[0].event_id)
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
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(updated.workspace_id, workspace_id.0);
    assert_eq!(workspace_update.epoch, 1);
    assert_eq!(updated.channel_updates.len(), 1);
    assert_eq!(updated.channel_updates[0].epoch, 1);
    assert_eq!(
        updated.updated_event_ids,
        vec![
            workspace_update.event_id.clone(),
            updated.channel_updates[0].event_id.clone()
        ]
    );
    assert!(workspace_update_index < channel_update_index);
    assert!(matches!(
        events[workspace_update_index].event.body,
        EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
    ));
    assert!(matches!(
        events[channel_update_index].event.body,
        EventBody::OpenMlsChannelGroupSelfUpdated { .. }
    ));
    assert!(public_sealed.key_id.starts_with("openmls:workspace:"));
    assert!(public_sealed.key_id.ends_with(":content:v1"));
    assert!(private_sealed.key_id.starts_with("openmls:channel:"));
    assert!(private_sealed.key_id.ends_with(":content:v1"));
    assert_eq!(snapshot.timeline.len(), 4);
    assert_eq!(
        snapshot.timeline[2].body,
        "public after MLS compromise rotation"
    );
    assert_eq!(
        snapshot.timeline[3].body,
        "private after MLS compromise rotation"
    );
}

#[test]
fn runtime_suspected_compromise_policy_rotates_openmls_and_manual_keys() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Comprehensive Compromise Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    let openmls_private_channel = runtime
        .create_channel(workspace_id.clone(), "mls-private", true)
        .unwrap();
    let openmls_private_channel_id = ChannelId(openmls_private_channel.channel_id.clone());
    let manual_private_channel = runtime
        .create_channel(workspace_id.clone(), "manual-private", true)
        .unwrap();
    let manual_private_channel_id = ChannelId(manual_private_channel.channel_id.clone());

    runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    runtime
        .create_openmls_channel_group(workspace_id.clone(), openmls_private_channel_id.clone())
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "public before comprehensive rotation",
        )
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            openmls_private_channel_id.clone(),
            "mls private before comprehensive rotation",
        )
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            manual_private_channel_id.clone(),
            "manual private before comprehensive rotation",
        )
        .unwrap();

    let rotated = runtime
        .rotate_workspace_for_suspected_compromise(workspace_id.clone())
        .unwrap();
    let public_after = runtime
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "public after comprehensive rotation",
        )
        .unwrap();
    let openmls_private_after = runtime
        .send_message(
            workspace_id.clone(),
            openmls_private_channel_id.clone(),
            "mls private after comprehensive rotation",
        )
        .unwrap();
    let manual_private_after = runtime
        .send_message(
            workspace_id.clone(),
            manual_private_channel_id.clone(),
            "manual private after comprehensive rotation",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let openmls_updates = rotated.openmls_updates.as_ref().unwrap();
    let manual_rotation = rotated.manual_key_rotation.as_ref().unwrap();
    let manual_private_rotation = manual_rotation
        .channel_key_rotations
        .iter()
        .find(|rotation| rotation.channel_id == manual_private_channel_id.0)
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
        sealed_markdown: openmls_private_sealed,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == openmls_private_after.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted OpenMLS private message");
    };
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: manual_private_sealed,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == manual_private_after.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted manual private message");
    };
    let expected_event_ids = openmls_updates
        .updated_event_ids
        .iter()
        .chain(manual_rotation.rotated_event_ids.iter())
        .cloned()
        .collect::<Vec<_>>();
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(rotated.workspace_id, workspace_id.0);
    assert_eq!(rotated.rotated_event_ids, expected_event_ids);
    assert_eq!(openmls_updates.workspace_update.as_ref().unwrap().epoch, 1);
    assert_eq!(openmls_updates.channel_updates.len(), 1);
    assert_eq!(openmls_updates.channel_updates[0].epoch, 1);
    assert_eq!(manual_rotation.workspace_key_rotation.epoch, 2);
    assert_eq!(manual_rotation.channel_key_rotations.len(), 2);
    assert!(public_sealed.key_id.starts_with("openmls:workspace:"));
    assert!(public_sealed.key_id.ends_with(":content:v1"));
    assert!(
        openmls_private_sealed
            .key_id
            .starts_with("openmls:channel:")
    );
    assert!(openmls_private_sealed.key_id.ends_with(":content:v1"));
    assert_eq!(manual_private_sealed.key_id, manual_private_rotation.key_id);
    assert!(
        decrypted
            .timeline
            .iter()
            .any(|item| item.body == "manual private after comprehensive rotation")
    );
}

#[test]
fn runtime_updates_channel_openmls_groups_without_workspace_group() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("OpenMLS Channel Only Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    runtime
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id)
        .unwrap();
    let updated = runtime
        .update_workspace_openmls_groups(workspace_id.clone())
        .unwrap();

    assert_eq!(updated.workspace_id, workspace_id.0);
    assert!(updated.workspace_update.is_none());
    assert_eq!(updated.channel_updates.len(), 1);
    assert_eq!(updated.channel_updates[0].epoch, 1);
    assert_eq!(
        updated.updated_event_ids,
        vec![updated.channel_updates[0].event_id.clone()]
    );
}

#[test]
fn runtime_applies_openmls_channel_remove_commit() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let charlie_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Channel Remove", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    for device_id in [bob.device_id(), charlie.device_id()] {
        alice
            .invite_member(
                workspace_id.clone(),
                device_id.clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        alice
            .add_channel_member(
                workspace_id.clone(),
                private_channel_id.clone(),
                device_id.clone(),
            )
            .unwrap();
    }
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }

    let bob_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let charlie_package = charlie
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    for event in charlie.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }

    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    let bob_added = alice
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
        Some(EventId(bob_added.event_id)),
    )
    .unwrap();

    let charlie_added = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            DeviceKeyPackageId(charlie_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }
    bob.apply_openmls_channel_group_commits(workspace_id.clone(), private_channel_id.clone(), None)
        .unwrap();
    charlie
        .join_openmls_channel_group(
            workspace_id.clone(),
            private_channel_id.clone(),
            Some(EventId(charlie_added.event_id)),
        )
        .unwrap();

    let before_removal = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "channel remove commit epoch two",
        )
        .unwrap();
    let removed = alice
        .remove_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }

    let bob_applied = bob
        .apply_openmls_channel_group_commits(
            workspace_id.clone(),
            private_channel_id.clone(),
            Some(EventId(removed.event_id.clone())),
        )
        .unwrap();
    let charlie_applied = charlie
        .apply_openmls_channel_group_commits(
            workspace_id.clone(),
            private_channel_id.clone(),
            Some(EventId(removed.event_id.clone())),
        )
        .unwrap();
    let after_removal = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id,
            "channel remove commit epoch three",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: before_sealed,
        ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == before_removal.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: after_sealed,
        ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == after_removal.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    let before_key_id = before_sealed.key_id.clone();
    let after_key_id = after_sealed.key_id.clone();
    for event in alice_events {
        charlie.store.append_event(&event).unwrap();
    }
    let snapshot = charlie.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(removed.removed_device_id, bob.device_id().0);
    assert_eq!(removed.epoch, 3);
    assert_eq!(removed.member_count, 2);
    assert!(bob_applied.self_removed);
    assert_eq!(charlie_applied.applied_event_ids, vec![removed.event_id]);
    assert_eq!(charlie_applied.epoch, 3);
    assert!(before_key_id.starts_with("openmls:channel:"));
    assert!(before_key_id.ends_with(":content:v2"));
    assert!(after_key_id.starts_with("openmls:channel:"));
    assert!(after_key_id.ends_with(":content:v3"));
    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "channel remove commit epoch two");
    assert_eq!(
        snapshot.timeline[1].body,
        "channel remove commit epoch three"
    );
}

#[test]
fn runtime_rejects_invalid_device_key_package_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("MLS Prep", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    assert!(matches!(
        runtime.publish_device_key_package(workspace_id.clone(), " ", vec![1]),
        Err(RuntimeError::DeviceKeyPackageProtocolRequired)
    ));
    assert!(matches!(
        runtime.publish_device_key_package(workspace_id.clone(), "openmls/key-package", vec![]),
        Err(RuntimeError::DeviceKeyPackageRequired)
    ));
    assert!(matches!(
        runtime.publish_device_key_package(
            workspace_id,
            "openmls/key-package",
            vec![1; DEVICE_KEY_PACKAGE_MAX_LEN + 1],
        ),
        Err(RuntimeError::DeviceKeyPackageTooLarge)
    ));
}

#[test]
fn runtime_rejects_oversized_workspace_channel_profile_and_key_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();

    let oversized_workspace_name = "w".repeat(WORKSPACE_NAME_MAX_BYTES + 1);
    assert!(matches!(
        runtime.create_workspace(oversized_workspace_name, "general"),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "workspace name",
            actual_bytes,
            max_bytes: WORKSPACE_NAME_MAX_BYTES,
        }) if actual_bytes == WORKSPACE_NAME_MAX_BYTES + 1
    ));
    assert_eq!(runtime.store.list_events().unwrap().len(), 0);

    let oversized_default_channel = "c".repeat(CHANNEL_NAME_MAX_BYTES + 1);
    assert!(matches!(
        runtime.create_workspace("Metadata Limits", oversized_default_channel),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "default channel name",
            actual_bytes,
            max_bytes: CHANNEL_NAME_MAX_BYTES,
        }) if actual_bytes == CHANNEL_NAME_MAX_BYTES + 1
    ));
    assert_eq!(runtime.store.list_events().unwrap().len(), 0);

    let created = runtime
        .create_workspace("Metadata Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let oversized_channel = "c".repeat(CHANNEL_NAME_MAX_BYTES + 1);
    assert!(matches!(
        runtime.create_channel(workspace_id.clone(), oversized_channel, false),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "channel name",
            actual_bytes,
            max_bytes: CHANNEL_NAME_MAX_BYTES,
        }) if actual_bytes == CHANNEL_NAME_MAX_BYTES + 1
    ));

    let oversized_display_name = "d".repeat(DEVICE_DISPLAY_NAME_MAX_BYTES + 1);
    assert!(matches!(
        runtime.update_device_profile(workspace_id.clone(), oversized_display_name),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "display name",
            actual_bytes,
            max_bytes: DEVICE_DISPLAY_NAME_MAX_BYTES,
        }) if actual_bytes == DEVICE_DISPLAY_NAME_MAX_BYTES + 1
    ));

    let oversized_avatar_id = "a".repeat(AVATAR_ID_MAX_BYTES + 1);
    assert!(matches!(
        runtime.update_device_profile_with_avatar(
            workspace_id.clone(),
            "Mira",
            oversized_avatar_id,
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "avatar ID",
            actual_bytes,
            max_bytes: AVATAR_ID_MAX_BYTES,
        }) if actual_bytes == AVATAR_ID_MAX_BYTES + 1
    ));
    assert!(matches!(
        runtime.update_device_profile_with_avatar(
            workspace_id.clone(),
            "Mira",
            "Relay-V1:g00:p00:c00",
        ),
        Err(RuntimeError::InvalidAvatarId)
    ));

    let oversized_protocol = "p".repeat(DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES + 1);
    assert!(matches!(
        runtime.publish_device_key_package(workspace_id.clone(), oversized_protocol, vec![1]),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "device key package protocol",
            actual_bytes,
            max_bytes: DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
        }) if actual_bytes == DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES + 1
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 2);
}

#[test]
fn runtime_rejects_oversized_workspace_identifier_before_store_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let workspace_id = WorkspaceId("w".repeat(chaft_types::WORKSPACE_ID_MAX_BYTES + 1));

    assert_oversized_identifier_error(
        runtime.workspace_snapshot(workspace_id),
        "workspace ID",
        chaft_types::WORKSPACE_ID_MAX_BYTES,
    );
}

#[test]
fn runtime_rejects_oversized_channel_and_message_identifiers_before_workspace_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let workspace_id = WorkspaceId("wrk_missing".to_owned());

    assert_oversized_identifier_error(
        runtime.send_message(
            workspace_id.clone(),
            ChannelId("c".repeat(chaft_types::CHANNEL_ID_MAX_BYTES + 1)),
            "hello",
        ),
        "channel ID",
        chaft_types::CHANNEL_ID_MAX_BYTES,
    );
    assert_oversized_identifier_error(
        runtime.edit_message(
            workspace_id,
            MessageId("m".repeat(chaft_types::MESSAGE_ID_MAX_BYTES + 1)),
            "hello",
        ),
        "message ID",
        chaft_types::MESSAGE_ID_MAX_BYTES,
    );
}

#[test]
fn runtime_rejects_invalid_peer_endpoint_hint() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("P2P Prep", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            " ",
            "direct+tcp://127.0.0.1:7777",
            "direct-tcp",
            false,
            None,
        ),
        Err(RuntimeError::PeerEndpointIdRequired)
    ));
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "desktop",
            " ",
            "direct-tcp",
            false,
            None,
        ),
        Err(RuntimeError::PeerEndpointRequired)
    ));
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "desktop",
            "direct+tcp://127.0.0.1:7777",
            " ",
            false,
            None,
        ),
        Err(RuntimeError::PeerEndpointTransportRequired)
    ));
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "bad-label",
            "direct+tcp://127.0.0.1:7777",
            "iroh",
            false,
            None,
        ),
        Err(RuntimeError::PeerEndpointTransportMismatch)
    ));
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "bad-direct",
            "direct+tcp://not-a-socket",
            "direct-tcp",
            false,
            None,
        ),
        Err(RuntimeError::UnsupportedPeerEndpoint)
    ));
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id,
            "centralized-ws",
            "wss://central.example.invalid/sync",
            "wss",
            false,
            None,
        ),
        Err(RuntimeError::UnsupportedPeerEndpoint)
    ));
}

#[test]
fn runtime_rejects_oversized_peer_endpoint_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("P2P Metadata", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let oversized_endpoint_id = "p".repeat(PEER_ENDPOINT_ID_MAX_BYTES + 1);
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            oversized_endpoint_id,
            "direct+tcp://127.0.0.1:7777",
            "direct-tcp",
            false,
            None,
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "peer endpoint ID",
            actual_bytes,
            max_bytes: PEER_ENDPOINT_ID_MAX_BYTES,
        }) if actual_bytes == PEER_ENDPOINT_ID_MAX_BYTES + 1
    ));

    let oversized_endpoint = "e".repeat(PEER_ENDPOINT_MAX_BYTES + 1);
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "desktop",
            oversized_endpoint,
            "direct-tcp",
            false,
            None,
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "peer endpoint",
            actual_bytes,
            max_bytes: PEER_ENDPOINT_MAX_BYTES,
        }) if actual_bytes == PEER_ENDPOINT_MAX_BYTES + 1
    ));

    let oversized_transport = "t".repeat(PEER_ENDPOINT_TRANSPORT_MAX_BYTES + 1);
    assert!(matches!(
        runtime.publish_peer_endpoint(
            workspace_id.clone(),
            "desktop",
            "direct+tcp://127.0.0.1:7777",
            oversized_transport,
            false,
            None,
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "peer endpoint transport",
            actual_bytes,
            max_bytes: PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
        }) if actual_bytes == PEER_ENDPOINT_TRANSPORT_MAX_BYTES + 1
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 2);
}

#[test]
fn runtime_rejects_oversized_member_device_id_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Member Metadata", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    let oversized_device_id = DeviceId("d".repeat(DEVICE_ID_REFERENCE_MAX_BYTES + 1));

    assert!(matches!(
        runtime.invite_member(
            workspace_id.clone(),
            oversized_device_id.clone(),
            WorkspaceRole::Member,
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "device ID",
            actual_bytes,
            max_bytes: DEVICE_ID_REFERENCE_MAX_BYTES,
        }) if actual_bytes == DEVICE_ID_REFERENCE_MAX_BYTES + 1
    ));
    assert!(matches!(
        runtime.add_channel_member(
            workspace_id.clone(),
            channel_id,
            oversized_device_id.clone(),
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "device ID",
            actual_bytes,
            max_bytes: DEVICE_ID_REFERENCE_MAX_BYTES,
        }) if actual_bytes == DEVICE_ID_REFERENCE_MAX_BYTES + 1
    ));
    assert!(matches!(
        runtime.remove_member_with_key_rotation(workspace_id.clone(), oversized_device_id),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "device ID",
            actual_bytes,
            max_bytes: DEVICE_ID_REFERENCE_MAX_BYTES,
        }) if actual_bytes == DEVICE_ID_REFERENCE_MAX_BYTES + 1
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 2);
}

#[test]
fn runtime_rejects_message_for_unknown_channel() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let missing_channel_id = ChannelId("chn_missing".to_owned());
    let error = runtime
        .send_message(
            workspace_id.clone(),
            missing_channel_id.clone(),
            "wrong channel",
        )
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::Authorization(AuthorizationError::ChannelNotFound { channel_id })
            if channel_id == missing_channel_id
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 2);
}

#[test]
fn runtime_sends_encrypted_reply_with_snapshot_context() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Replies", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let parent = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "parent body")
        .unwrap();
    let reply = runtime
        .send_message_reply(
            workspace_id.clone(),
            channel_id,
            MessageId(parent.message_id.clone()),
            "reply body",
        )
        .unwrap();

    let events = runtime.workspace_events(&workspace_id).unwrap();
    let reply_event = events
        .iter()
        .find(|event| event.event_id.0 == reply.event_id)
        .unwrap();
    let EventBody::MessageReplyCreatedEncrypted {
        reply_to_message_id,
        ..
    } = &reply_event.event.body
    else {
        panic!("expected encrypted reply event");
    };
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(
        reply.reply_to_message_id.as_deref(),
        Some(parent.message_id.as_str())
    );
    assert_eq!(reply_to_message_id.0, parent.message_id);
    assert_eq!(
        snapshot.timeline[1].reply_to_message_id.as_deref(),
        Some(parent.message_id.as_str())
    );
    assert_eq!(
        snapshot.timeline[1]
            .reply_preview
            .as_ref()
            .map(|preview| preview.body.as_str()),
        Some("parent body")
    );
}

#[test]
fn thread_read_pages_by_exact_reply_within_its_parent_and_room() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Thread paging", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let send = |body| {
        let sent = runtime
            .send_message(workspace_id.clone(), channel_id.clone(), body)
            .unwrap();
        MessageId(sent.message_id)
    };
    let parent_id = send("parent");
    let other_id = send("another parent");
    let long = "A reply with meaningful formatting.\n\n".to_owned() + &"Long detail. ".repeat(12);
    let older = (0..30)
        .map(|i| {
            let body = if i == 0 || i == 29 {
                long.as_str().to_owned()
            } else {
                format!("reply {i}")
            };
            runtime
                .send_message_reply(
                    workspace_id.clone(),
                    channel_id.clone(),
                    parent_id.clone(),
                    &body,
                )
                .unwrap()
        })
        .collect::<Vec<_>>();
    let page = runtime
        .decrypted_workspace_thread_page(
            workspace_id.clone(),
            channel_id.clone(),
            parent_id.clone(),
            MessageId(older[29].message_id.clone()),
        )
        .unwrap();
    assert!(page.has_older);
    assert_eq!(page.replies.len(), 24);
    assert_eq!(page.replies[0].reply.body, "reply 5");
    assert_eq!(page.replies[23].reply.body, "reply 28");

    let earliest = runtime
        .decrypted_workspace_thread_page(
            workspace_id.clone(),
            channel_id.clone(),
            parent_id.clone(),
            MessageId(page.replies[0].reply.message_id.clone()),
        )
        .unwrap();
    assert!(!earliest.has_older);
    assert_eq!(earliest.replies.len(), 5);
    assert_eq!(earliest.replies[0].reply.body, long);

    let latest = runtime
        .decrypted_workspace_thread_page(
            workspace_id.clone(),
            channel_id.clone(),
            parent_id.clone(),
            None,
        )
        .unwrap();
    assert!(latest.has_older);
    assert_eq!(latest.replies.len(), 24);
    assert_eq!(latest.replies[23].reply.body, long);
    assert_eq!(latest.total_count, 30);

    assert!(matches!(
        runtime.decrypted_workspace_thread_page(workspace_id, channel_id, parent_id, other_id),
        Err(RuntimeError::MessageNotFound { .. })
    ));
}

#[test]
fn anchored_history_includes_the_exact_old_message_and_its_room_neighbors() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Message context", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let other_channel = runtime
        .create_channel(workspace_id.clone(), "another room", false)
        .unwrap();
    let other_channel_id = ChannelId(other_channel.channel_id);
    let messages = (0..12)
        .map(|i| {
            let sent = runtime
                .send_message(
                    workspace_id.clone(),
                    channel_id.clone(),
                    &format!("message {i}"),
                )
                .unwrap();
            MessageId(sent.message_id)
        })
        .collect::<Vec<_>>();
    let anchored = runtime
        .decrypted_workspace_channel_snapshot_around_message(
            workspace_id.clone(),
            channel_id,
            messages[3].clone(),
            3,
        )
        .unwrap();
    assert_eq!(
        anchored.timeline[1].message_id.as_deref(),
        Some(messages[3].0.as_str())
    );
    assert_eq!(
        anchored.timeline[0].message_id.as_deref(),
        Some(messages[2].0.as_str())
    );
    assert_eq!(
        anchored.timeline[2].message_id.as_deref(),
        Some(messages[4].0.as_str())
    );
    assert!(anchored.timeline_window.has_more_after);
    assert!(matches!(
        runtime.decrypted_workspace_channel_snapshot_around_message(
            workspace_id,
            other_channel_id,
            messages[3].clone(),
            3,
        ),
        Err(RuntimeError::MessageNotFound { .. })
    ));
}

#[test]
fn member_search_includes_devices_outside_the_loaded_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Member directory", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    for device in ["dev_alpha", "dev_bravo", "dev_target"] {
        runtime
            .invite_member(
                workspace_id.clone(),
                DeviceId(device.to_owned()),
                WorkspaceRole::Member,
            )
            .unwrap();
    }
    let loaded = runtime
        .list_workspace_member_page(workspace_id.clone(), 0, 2)
        .unwrap();
    assert!(
        !loaded
            .members
            .iter()
            .any(|member| member.device_id == "dev_target")
    );
    let found = runtime
        .search_workspace_members(workspace_id, "DEV_ TARGET", 2)
        .unwrap();
    assert_eq!(found.total_count, 1);
    assert_eq!(found.members[0].device_id, "dev_target");
}

#[test]
fn runtime_adds_reaction_to_existing_message() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Reactions", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "reactable message",
        )
        .unwrap();

    let reaction = runtime
        .add_reaction(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            "+1",
        )
        .unwrap();
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(reaction.channel_id, created.channel_id);
    assert_eq!(reaction.message_id, sent.message_id);
    assert_eq!(reaction.reaction, "+1");
    assert_eq!(snapshot.timeline[0].reactions.get("+1"), Some(&1));
    assert_eq!(snapshot.timeline[0].my_reactions, vec!["+1".to_owned()]);

    let duplicate_reaction = runtime
        .add_reaction(
            WorkspaceId(created.workspace_id.clone()),
            MessageId(sent.message_id.clone()),
            "+1",
        )
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(WorkspaceId(created.workspace_id.clone()))
        .unwrap();
    assert_eq!(duplicate_reaction.reaction, "+1");
    assert_eq!(snapshot.timeline[0].reactions.get("+1"), Some(&1));
    assert_eq!(snapshot.timeline[0].my_reactions, vec!["+1".to_owned()]);

    let removed = runtime
        .remove_reaction(
            WorkspaceId(created.workspace_id.clone()),
            MessageId(sent.message_id.clone()),
            "+1",
        )
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(WorkspaceId(created.workspace_id.clone()))
        .unwrap();
    assert_eq!(removed.channel_id, created.channel_id);
    assert_eq!(removed.message_id, sent.message_id);
    assert_eq!(removed.reaction, "+1");
    assert_eq!(snapshot.timeline[0].reactions.get("+1"), None);
    assert!(snapshot.timeline[0].my_reactions.is_empty());

    let duplicate_removal = runtime
        .remove_reaction(
            WorkspaceId(created.workspace_id.clone()),
            MessageId(sent.message_id),
            "+1",
        )
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(WorkspaceId(created.workspace_id))
        .unwrap();
    assert_eq!(duplicate_removal.reaction, "+1");
    assert_eq!(snapshot.timeline[0].reactions.get("+1"), None);
    assert!(snapshot.timeline[0].my_reactions.is_empty());
}

#[test]
fn runtime_rejects_oversized_reaction_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Reaction Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "reactable message",
        )
        .unwrap();
    let message_id = MessageId(sent.message_id);
    let oversized_reaction = "r".repeat(REACTION_TEXT_MAX_BYTES + 1);

    assert!(matches!(
        runtime.add_reaction(
            workspace_id.clone(),
            message_id.clone(),
            oversized_reaction.clone(),
        ),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "reaction",
            actual_bytes,
            max_bytes: REACTION_TEXT_MAX_BYTES,
        }) if actual_bytes == REACTION_TEXT_MAX_BYTES + 1
    ));
    assert!(matches!(
        runtime.remove_reaction(workspace_id.clone(), message_id, oversized_reaction),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "reaction",
            actual_bytes,
            max_bytes: REACTION_TEXT_MAX_BYTES,
        }) if actual_bytes == REACTION_TEXT_MAX_BYTES + 1
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 3);
}

#[test]
fn runtime_sends_encrypted_attachment_without_plaintext_blob_leak() {
    const ATTACHMENT_TEXT: &str = "private attachment bytes";
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("note.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime.create_workspace("Attachments", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "see attached",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = &attachments[0];
    let blob_store = BlobStore::open(runtime.paths().blob_store.clone()).unwrap();
    let ciphertext = blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let workspace_key = WorkspaceKey::load(&runtime.workspace_key_path(&workspace_id)).unwrap();
    let sealed = sealed_payload_from_encrypted_blob_ref(
        attachment.encryption.as_ref().unwrap(),
        ciphertext.clone(),
    );
    let opened = open_attachment_blob(
        workspace_key.content_key(),
        &sealed,
        &workspace_id,
        &channel_id,
        &MessageId(sent.message_id.clone()),
        0,
    )
    .unwrap();
    let saved_path = tempdir.path().join("saved-note.txt");
    let saved = runtime
        .save_attachment_to_file(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            &attachment.attachment_id,
            &saved_path,
        )
        .unwrap();

    assert_eq!(sent.attachment_count, 1);
    assert_eq!(snapshot.timeline[0].attachments.len(), 1);
    assert_eq!(
        snapshot.timeline[0].attachments[0].attachment_id,
        attachment.attachment_id
    );
    assert_eq!(snapshot.timeline[0].attachments[0].display_name, "note.txt");
    assert_eq!(snapshot.timeline[0].attachments[0].media_type, "text/plain");
    assert!(snapshot.timeline[0].attachments[0].encrypted);
    assert_eq!(
        snapshot.timeline[0].attachments[0].local_blob_available,
        Some(true)
    );
    assert_eq!(attachment.display_name, "note.txt");
    assert_eq!(attachment.media_type, "text/plain");
    assert_eq!(
        attachment.attachment_id,
        format!("att_{}_0", sent.message_id)
    );
    assert_eq!(opened, ATTACHMENT_TEXT.as_bytes());
    assert_eq!(saved.workspace_id, workspace_id.0);
    assert_eq!(saved.channel_id, channel_id.0);
    assert_eq!(saved.message_id, sent.message_id);
    assert_eq!(saved.blob_hash, attachment.blob_hash);
    assert_eq!(saved.attachment_id, attachment.attachment_id);
    assert_eq!(saved.display_name, "note.txt");
    assert_eq!(fs::read_to_string(saved_path).unwrap(), ATTACHMENT_TEXT);
    assert!(!String::from_utf8_lossy(&ciphertext).contains("attachment bytes"));
    assert!(
        !serde_json::to_string(&events)
            .unwrap()
            .contains(ATTACHMENT_TEXT)
    );
}

#[test]
fn runtime_attachment_export_replaces_existing_file_without_temp_artifacts() {
    const ATTACHMENT_TEXT: &str = "replacement attachment bytes";
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("replace-note.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Attachment Replace", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "see replacement",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment_id = attachments[0].attachment_id.clone();
    let export_dir = tempdir.path().join("exports");
    let saved_path = export_dir.join("replace-note.txt");
    fs::create_dir_all(&export_dir).unwrap();
    fs::write(&saved_path, "old bytes").unwrap();

    let saved = runtime
        .save_attachment_to_file(
            workspace_id,
            MessageId(sent.message_id),
            attachment_id,
            &saved_path,
        )
        .unwrap();

    assert_eq!(saved.output_path, saved_path.to_string_lossy());
    assert_eq!(fs::read_to_string(&saved_path).unwrap(), ATTACHMENT_TEXT);
    assert_eq!(
        secret_temp_artifacts_under(&export_dir),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn runtime_attachment_export_cleans_temp_file_when_destination_is_directory() {
    const ATTACHMENT_TEXT: &str = "failed export attachment bytes";
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("failed-note.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Attachment Failure", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "see failed export",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment_id = attachments[0].attachment_id.clone();
    let output_dir = tempdir.path().join("directory-output.txt");
    fs::create_dir_all(&output_dir).unwrap();

    let error = runtime
        .save_attachment_to_file(
            workspace_id,
            MessageId(sent.message_id),
            attachment_id,
            &output_dir,
        )
        .unwrap_err();

    assert!(matches!(error, RuntimeError::Io(_)));
    assert!(output_dir.is_dir());
    assert_eq!(
        secret_temp_artifacts_under(tempdir.path()),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn runtime_rejects_oversized_attachment_file_before_append() {
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("too-large.bin");
    let attachment_file = fs::File::create(&attachment_path).unwrap();
    attachment_file
        .set_len(ATTACHMENT_FILE_MAX_BYTES + 1)
        .unwrap();
    drop(attachment_file);
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Attachment Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let error = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "oversized attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap_err();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert!(matches!(
        error,
        RuntimeError::AttachmentFileTooLarge {
            actual_bytes,
            max_bytes
        } if actual_bytes == ATTACHMENT_FILE_MAX_BYTES + 1
            && max_bytes == ATTACHMENT_FILE_MAX_BYTES
    ));
    assert_eq!(events.len(), 2);
}

#[test]
fn runtime_rejects_blank_attachment_file_path_before_file_stat() {
    assert_required_metadata_field_error(
        read_attachment_file_with_limit(Path::new("")),
        "attachment file path",
    );
}

#[test]
fn runtime_rejects_oversized_attachment_file_path_before_file_stat() {
    assert_oversized_runtime_path_error(
        read_attachment_file_with_limit(&PathBuf::from("a".repeat(RUNTIME_PATH_MAX_BYTES + 1))),
        "attachment file path",
    );
}

#[test]
fn local_attachment_preview_is_bounded_and_ignores_deleted_files() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let sample_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Preview", "general").unwrap();
    let workspace = WorkspaceId(created.workspace_id);
    let channel = ChannelId(created.channel_id);
    let source = sample_dir.path().join("notes.txt");
    let text = b"Local text preview remains plain.";
    std::fs::write(&source, text).unwrap();
    let sent = runtime
        .send_message_with_attachment_file(
            workspace.clone(),
            channel.clone(),
            "Preview",
            &source,
            "text/plain",
        )
        .unwrap();
    let message = MessageId(sent.message_id);
    let selector = format!("att_{}_0", message.0);
    let (_, bytes) = runtime
        .read_local_attachment_preview(&workspace, &message, &selector)
        .unwrap();
    assert_eq!(bytes, text);
    runtime
        .delete_message(workspace.clone(), message.clone())
        .unwrap();
    assert!(matches!(
        runtime.read_local_attachment_preview(&workspace, &message, &selector),
        Err(RuntimeError::AttachmentPreviewUnavailable)
    ));

    std::fs::write(&source, vec![b'x'; 512 * 1024 + 1]).unwrap();
    let oversized = runtime
        .send_message_with_attachment_file(workspace.clone(), channel, "", &source, "text/plain")
        .unwrap();
    let selector = format!("att_{}_0", oversized.message_id);
    assert!(matches!(
        runtime.read_local_attachment_preview(
            &workspace,
            &MessageId(oversized.message_id),
            &selector
        ),
        Err(RuntimeError::AttachmentPreviewUnavailable)
    ));
}
