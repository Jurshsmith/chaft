use super::*;

#[test]
fn runtime_updates_signed_person_profile_after_self_link() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let person_id = PersonId::new();
    let updated = runtime
        .update_person_profile(workspace_id.clone(), person_id.clone(), " Mira Chen ")
        .unwrap();

    let events = runtime.workspace_events(&workspace_id).unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(updated.workspace_id, created.workspace_id);
    assert_eq!(updated.person_id, person_id.0.as_str());
    assert_eq!(updated.device_id, runtime.device_id().0);
    assert_eq!(updated.display_name, "Mira Chen");
    assert_eq!(events.len(), 4);
    assert_eq!(
        updated.link_event_id.as_deref(),
        Some(events[2].event_id.0.as_str())
    );
    assert_eq!(updated.profile_event_id, events[3].event_id.0.as_str());
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);
    assert_eq!(events[3].event.parents, vec![events[2].event_id.clone()]);
    assert!(matches!(
        &events[2].event.body,
        EventBody::PersonDeviceLinked {
            person_id: linked_person_id,
            device_id,
        } if linked_person_id == &person_id && device_id == runtime.device_id()
    ));
    assert!(matches!(
        &events[3].event.body,
        EventBody::PersonProfileUpdated {
            person_id: profile_person_id,
            display_name,
            ..
        } if profile_person_id == &person_id && display_name == "Mira Chen"
    ));
    assert_eq!(snapshot.person_profile_count, 1);
    assert_eq!(snapshot.person_device_link_count, 1);
    assert_eq!(snapshot.person_profiles[0].person_id, person_id.0.as_str());
    assert_eq!(snapshot.person_profiles[0].display_name, "Mira Chen");
    assert_eq!(
        snapshot.person_profiles[0].updated_event_id,
        updated.profile_event_id
    );
    assert_eq!(
        snapshot.person_profiles[0].updated_by_device_id,
        runtime.device_id().0
    );
    assert_eq!(
        snapshot.person_device_links[0].person_id,
        person_id.0.as_str()
    );
    assert_eq!(
        snapshot.person_device_links[0].device_id,
        runtime.device_id().0
    );
    assert_eq!(
        snapshot.person_device_links[0]
            .person_display_name
            .as_deref(),
        Some("Mira Chen")
    );
    assert_eq!(
        snapshot.person_device_links[0].linked_event_id,
        updated.link_event_id.unwrap()
    );

    let updated_again = runtime
        .update_person_profile(workspace_id.clone(), person_id.clone(), "Mira C.")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(updated_again.link_event_id, None);
    assert_eq!(events.len(), 5);
    assert_eq!(events[4].event.parents, vec![events[3].event_id.clone()]);
    assert!(matches!(
        &events[4].event.body,
        EventBody::PersonProfileUpdated {
            person_id: profile_person_id,
            display_name,
            ..
        } if profile_person_id == &person_id && display_name == "Mira C."
    ));
}

#[test]
fn runtime_updates_local_person_profile_with_stable_self_link() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let updated = runtime
        .update_local_person_profile(workspace_id.clone(), " Mira ")
        .unwrap();
    let updated_again = runtime
        .update_local_person_profile(workspace_id.clone(), "Mira C.")
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert!(updated.person_id.starts_with("person_"));
    assert_eq!(updated.display_name, "Mira");
    assert!(updated.link_event_id.is_some());
    assert_eq!(updated_again.person_id, updated.person_id.as_str());
    assert_eq!(updated_again.display_name, "Mira C.");
    assert_eq!(updated_again.link_event_id, None);
    assert_eq!(snapshot.person_profile_count, 1);
    assert_eq!(snapshot.person_device_link_count, 1);
    assert_eq!(
        snapshot.person_profiles[0].person_id,
        updated.person_id.as_str()
    );
    assert_eq!(snapshot.person_profiles[0].display_name, "Mira C.");
    assert_eq!(
        snapshot.person_device_links[0].person_id,
        updated.person_id.as_str()
    );
    assert_eq!(
        events
            .iter()
            .filter(|stored| matches!(stored.event.body, EventBody::PersonDeviceLinked { .. }))
            .count(),
        1
    );
}

#[test]
fn runtime_rejects_local_person_relink_without_link_flow() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let updated = runtime
        .update_local_person_profile(workspace_id.clone(), "Mira")
        .unwrap();
    let other_person_id = PersonId::new();
    let error = runtime
        .update_person_profile(workspace_id, other_person_id.clone(), "Mira Alt")
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::Authorization(AuthorizationError::PersonDeviceAlreadyLinked {
            device_id,
            existing_person_id,
            requested_person_id,
        }) if &device_id == runtime.device_id()
            && existing_person_id.0.as_str() == updated.person_id
            && requested_person_id == other_person_id
    ));
}

#[test]
fn runtime_publishes_signed_device_key_package_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("MLS Prep", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let published = runtime
        .publish_device_key_package(
            workspace_id.clone(),
            " openmls/key-package ",
            vec![9, 8, 7, 6],
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(published.workspace_id, created.workspace_id);
    assert_eq!(published.device_id, runtime.device_id().0);
    assert!(published.key_package_id.starts_with("dkp_"));
    assert_eq!(published.protocol, "openmls/key-package");
    assert_eq!(published.byte_len, 4);
    assert_eq!(events.len(), 3);
    assert_eq!(events[2].event_id.0, published.event_id);
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);
    assert!(matches!(
        &events[2].event.body,
        EventBody::DeviceKeyPackagePublished {
            protocol,
            key_package,
            ..
        } if protocol == "openmls/key-package" && key_package == &vec![9, 8, 7, 6]
    ));
}

#[test]
fn runtime_publishes_signed_peer_endpoint_hint() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("P2P Prep", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .update_device_profile(workspace_id.clone(), "Mira")
        .unwrap();

    let published = runtime
        .publish_peer_endpoint_with_replica_capability(PublishPeerEndpointRequest {
            workspace_id: workspace_id.clone(),
            endpoint_id: " desktop ".to_owned(),
            endpoint: " direct+tcp://127.0.0.1:7777 ".to_owned(),
            transport: " direct-tcp ".to_owned(),
            is_backup_peer: true,
            expires_at_ms: Some(1_700_000_600_000),
            replica_storage_class: Some(chaft_types::ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some(" 30d ".to_owned()),
        })
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(published.workspace_id, created.workspace_id);
    assert_eq!(published.device_id, runtime.device_id().0);
    assert_eq!(published.endpoint_id, "desktop");
    assert_eq!(published.endpoint, "direct+tcp://127.0.0.1:7777");
    assert_eq!(published.transport, "direct-tcp");
    assert!(published.is_backup_peer);
    assert_eq!(published.expires_at_ms, Some(1_700_000_600_000));
    assert_eq!(
        published.replica_storage_class,
        Some(chaft_types::ReplicaStorageClass::FullHistoryWithBlobs)
    );
    assert_eq!(published.replica_retention_hint.as_deref(), Some("30d"));
    assert_eq!(events.len(), 4);
    assert_eq!(events[3].event_id.0, published.event_id);
    assert_eq!(events[3].event.parents, vec![events[2].event_id.clone()]);
    assert!(matches!(
        &events[3].event.body,
        EventBody::PeerEndpointPublished {
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            expires_at_ms,
            replica_storage_class,
            replica_retention_hint,
        } if endpoint_id == "desktop"
            && endpoint == "direct+tcp://127.0.0.1:7777"
            && transport == "direct-tcp"
            && *is_backup_peer
            && *expires_at_ms == Some(1_700_000_600_000)
            && *replica_storage_class == Some(chaft_types::ReplicaStorageClass::FullHistoryWithBlobs)
            && replica_retention_hint.as_deref() == Some("30d")
    ));
    assert_eq!(snapshot.peer_endpoints.len(), 1);
    assert_eq!(
        snapshot.peer_endpoints[0].display_name.as_deref(),
        Some("Mira")
    );
    assert_eq!(
        snapshot.peer_endpoints[0].endpoint,
        "direct+tcp://127.0.0.1:7777"
    );
    assert!(snapshot.peer_endpoints[0].is_backup_peer);
    assert_eq!(
        snapshot.peer_endpoints[0].replica_storage_class.as_deref(),
        Some("full_history_with_blobs")
    );
    assert_eq!(
        snapshot.peer_endpoints[0].replica_retention_hint.as_deref(),
        Some("30d")
    );
}

#[test]
fn runtime_rejects_replica_capability_on_non_backup_peer() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Replica Policy", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    assert!(matches!(
        runtime.publish_peer_endpoint_with_replica_capability(PublishPeerEndpointRequest {
            workspace_id: workspace_id.clone(),
            endpoint_id: "member-route".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: Some(chaft_types::ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some("30d".to_owned()),
        }),
        Err(RuntimeError::ReplicaCapabilityRequiresBackupPeer)
    ));
    assert_eq!(runtime.workspace_events(&workspace_id).unwrap().len(), 2);
}

#[test]
fn runtime_generates_and_publishes_valid_openmls_device_key_package() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("OpenMLS Prep", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let published = runtime
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::DeviceKeyPackagePublished {
        protocol,
        key_package,
        ..
    } = &events[2].event.body
    else {
        panic!("expected device key package event");
    };
    let public = chaft_mls::validate_key_package(key_package).unwrap();
    let private = chaft_mls::validate_private_key_package_bundle(
        &fs::read(&published.private_bundle_path).unwrap(),
    )
    .unwrap();

    assert_eq!(published.workspace_id, created.workspace_id);
    assert_eq!(published.device_id, runtime.device_id().0);
    assert_eq!(published.protocol, chaft_mls::OPENMLS_KEY_PACKAGE_PROTOCOL);
    assert_eq!(protocol, chaft_mls::OPENMLS_KEY_PACKAGE_PROTOCOL);
    assert_eq!(published.ciphersuite, public.ciphersuite);
    assert_eq!(published.key_package_ref, public.key_package_ref);
    assert_eq!(published.key_package_ref, private.key_package_ref);
    assert_eq!(public.identity, runtime.device_id().0);
    assert_eq!(private.identity, runtime.device_id().0);
    assert_eq!(published.byte_len, key_package.len());
    assert_eq!(events[2].event_id.0, published.event_id);
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);
}

#[test]
fn runtime_creates_private_openmls_workspace_group_state() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("OpenMLS Group", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let group = runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let saved_group_state = fs::read(&group.private_group_state_path).unwrap();
    let validated = chaft_mls::validate_private_workspace_group_state(&saved_group_state).unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(group.workspace_id, created.workspace_id);
    assert_eq!(group.device_id, runtime.device_id().0);
    assert_eq!(group.protocol, chaft_mls::OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(group.ciphersuite, validated.ciphersuite);
    assert_eq!(group.group_id, validated.group_id);
    assert_eq!(group.epoch, 0);
    assert_eq!(group.member_count, 1);
    assert_eq!(validated.identity, runtime.device_id().0);
    assert_eq!(events.len(), 2);
    assert!(matches!(
        runtime.create_openmls_workspace_group(workspace_id),
        Err(RuntimeError::OpenMlsWorkspaceGroupAlreadyExists { .. })
    ));
}

#[test]
fn runtime_adds_and_joins_openmls_workspace_group_member() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Members", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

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
            DeviceKeyPackageId(bob_package.key_package_id.clone()),
        )
        .unwrap();
    let events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::OpenMlsWorkspaceGroupMemberAdded {
        invitee_device_id,
        invitee_key_package_id,
        invitee_key_package_ref,
        protocol,
        epoch,
        commit,
        welcome,
        ratchet_tree,
        ..
    } = &events
        .iter()
        .find(|event| event.event_id.0 == added.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected OpenMLS member-add event");
    };

    assert_eq!(added.workspace_id, created.workspace_id);
    assert_eq!(added.invitee_device_id, bob.device_id().0);
    assert_eq!(added.invitee_key_package_id, bob_package.key_package_id);
    assert_eq!(added.invitee_key_package_ref, bob_package.key_package_ref);
    assert_eq!(added.protocol, chaft_mls::OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(added.epoch, 1);
    assert_eq!(added.member_count, 2);
    assert_eq!(invitee_device_id, bob.device_id());
    assert_eq!(invitee_key_package_id.0, bob_package.key_package_id);
    assert_eq!(invitee_key_package_ref, &bob_package.key_package_ref);
    assert_eq!(protocol, chaft_mls::OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(*epoch, 1);
    assert_eq!(commit.len(), added.commit_byte_len);
    assert_eq!(welcome.len(), added.welcome_byte_len);
    assert_eq!(ratchet_tree.len(), added.ratchet_tree_byte_len);
    assert!(!commit.is_empty());
    assert!(!welcome.is_empty());
    assert!(!ratchet_tree.is_empty());
    let alice_group_state = fs::read(&added.private_group_state_path).unwrap();
    let alice_validated =
        chaft_mls::validate_private_workspace_group_state(&alice_group_state).unwrap();
    assert_eq!(alice_validated.member_count, 2);

    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let joined = bob
        .join_openmls_workspace_group(workspace_id.clone(), Some(EventId(added.event_id.clone())))
        .unwrap();
    let bob_group_state = fs::read(&joined.private_group_state_path).unwrap();
    let bob_validated =
        chaft_mls::validate_private_workspace_group_state(&bob_group_state).unwrap();

    assert_eq!(joined.workspace_id, created.workspace_id);
    assert_eq!(joined.device_id, bob.device_id().0);
    assert_eq!(joined.source_event_id, added.event_id);
    assert_eq!(joined.group_id, added.group_id);
    assert_eq!(joined.epoch, 1);
    assert_eq!(joined.member_count, 2);
    assert_eq!(bob_validated.identity, bob.device_id().0);
    assert_eq!(bob_validated.member_count, 2);
}

#[test]
fn runtime_uses_openmls_workspace_content_key_for_public_messages() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Payloads", "general")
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
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(added.event_id.clone())))
        .unwrap();

    let sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "mls derived plaintext",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown, ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(sealed_markdown.key_id.starts_with("openmls:workspace:"));

    for event in alice_events {
        bob.store.append_event(&event).unwrap();
    }
    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let indexed = bob.reindex_workspace_search(workspace_id.clone()).unwrap();
    let search = bob
        .search_workspace_messages(workspace_id, "derived plaintext")
        .unwrap();

    assert_eq!(snapshot.timeline[0].body, "mls derived plaintext");
    assert_eq!(indexed.indexed_message_count, 1);
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "mls derived plaintext");
}

#[test]
fn runtime_applies_openmls_workspace_add_commit_for_existing_member() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let charlie_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Add Catchup", "general")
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
    alice
        .invite_member(
            workspace_id.clone(),
            charlie.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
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
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let bob_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.join_openmls_workspace_group(
        workspace_id.clone(),
        Some(EventId(bob_added.event_id.clone())),
    )
    .unwrap();

    let first_sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "workspace add commit epoch one",
        )
        .unwrap();
    let first_alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: first_sealed_markdown,
        ..
    } = &first_alice_events
        .iter()
        .find(|event| event.event_id.0 == first_sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(first_sealed_markdown.key_id.ends_with(":content:v1"));
    for event in first_alice_events {
        bob.store.append_event(&event).unwrap();
    }

    let charlie_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(charlie_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }
    charlie
        .join_openmls_workspace_group(
            workspace_id.clone(),
            Some(EventId(charlie_added.event_id.clone())),
        )
        .unwrap();

    let applied = bob
        .apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();
    assert_eq!(applied.applied_event_count, 1);
    assert_eq!(applied.applied_event_ids, vec![charlie_added.event_id]);
    assert_eq!(applied.epoch, 2);
    assert_eq!(applied.member_count, 3);

    let sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "workspace add commit epoch two",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown, ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(sealed_markdown.key_id.ends_with(":content:v2"));

    for event in alice_events {
        bob.store.append_event(&event).unwrap();
    }
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "workspace add commit epoch one");
    assert_eq!(snapshot.timeline[1].body, "workspace add commit epoch two");
}

#[test]
fn runtime_applies_openmls_workspace_remove_commit() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let charlie_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Remove Catchup", "general")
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
    alice
        .invite_member(
            workspace_id.clone(),
            charlie.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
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
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let bob_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(bob_added.event_id)))
        .unwrap();

    let charlie_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(charlie_package.key_package_id),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }
    bob.apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();
    charlie
        .join_openmls_workspace_group(workspace_id.clone(), Some(EventId(charlie_added.event_id)))
        .unwrap();

    let before_removal = alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "workspace remove commit epoch two",
        )
        .unwrap();
    let removed = alice
        .remove_openmls_workspace_group_member(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }

    let bob_applied = bob
        .apply_openmls_workspace_group_commits(
            workspace_id.clone(),
            Some(EventId(removed.event_id.clone())),
        )
        .unwrap();
    let charlie_applied = charlie
        .apply_openmls_workspace_group_commits(
            workspace_id.clone(),
            Some(EventId(removed.event_id.clone())),
        )
        .unwrap();
    let after_removal = alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "workspace remove commit epoch three",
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
    assert!(before_key_id.ends_with(":content:v2"));
    assert!(after_key_id.ends_with(":content:v3"));
    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(
        snapshot.timeline[0].body,
        "workspace remove commit epoch two"
    );
    assert_eq!(
        snapshot.timeline[1].body,
        "workspace remove commit epoch three"
    );
}

#[test]
fn runtime_applies_openmls_workspace_self_update_commit() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Update Catchup", "general")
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
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(added.event_id.clone())))
        .unwrap();

    let first_sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "workspace self update epoch one",
        )
        .unwrap();
    let first_alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: first_sealed_markdown,
        ..
    } = &first_alice_events
        .iter()
        .find(|event| event.event_id.0 == first_sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(first_sealed_markdown.key_id.ends_with(":content:v1"));
    for event in first_alice_events {
        bob.store.append_event(&event).unwrap();
    }

    let updated = alice
        .update_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    assert_eq!(updated.epoch, 2);
    assert_eq!(updated.member_count, 2);
    assert!(updated.commit_byte_len > 0);
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let applied = bob
        .apply_openmls_workspace_group_commits(
            workspace_id.clone(),
            Some(EventId(updated.event_id.clone())),
        )
        .unwrap();
    assert_eq!(applied.applied_event_count, 1);
    assert_eq!(applied.applied_event_ids, vec![updated.event_id]);
    assert_eq!(applied.epoch, 2);

    let sent = alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "workspace self update epoch two",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown, ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(sealed_markdown.key_id.ends_with(":content:v2"));

    for event in alice_events {
        bob.store.append_event(&event).unwrap();
    }
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "workspace self update epoch one");
    assert_eq!(snapshot.timeline[1].body, "workspace self update epoch two");
}

#[test]
fn runtime_uses_openmls_channel_content_key_for_private_messages() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Private Payloads", "general")
        .unwrap();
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
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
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

    let channel_group = alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    let added = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    assert_eq!(
        channel_group.protocol,
        chaft_mls::OPENMLS_CHANNEL_GROUP_PROTOCOL
    );
    assert_eq!(added.protocol, chaft_mls::OPENMLS_CHANNEL_GROUP_PROTOCOL);

    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let joined = bob
        .join_openmls_channel_group(
            workspace_id.clone(),
            private_channel_id.clone(),
            Some(EventId(added.event_id.clone())),
        )
        .unwrap();
    assert_eq!(joined.protocol, chaft_mls::OPENMLS_CHANNEL_GROUP_PROTOCOL);
    assert_eq!(joined.group_id, added.group_id);

    let sent = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private mls derived plaintext",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown, ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(sealed_markdown.key_id.starts_with("openmls:channel:"));

    for event in alice_events {
        bob.store.append_event(&event).unwrap();
    }
    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let indexed = bob.reindex_workspace_search(workspace_id.clone()).unwrap();
    let search = bob
        .search_workspace_messages(workspace_id, "private mls")
        .unwrap();

    assert_eq!(snapshot.timeline[0].body, "private mls derived plaintext");
    assert_eq!(indexed.indexed_message_count, 1);
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "private mls derived plaintext");
}

#[test]
fn runtime_applies_openmls_channel_self_update_and_keeps_prior_epoch_readable() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Channel Update Catchup", "general")
        .unwrap();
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
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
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
        Some(EventId(added.event_id.clone())),
    )
    .unwrap();

    let first_sent = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "channel self update epoch one",
        )
        .unwrap();
    let first_alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: first_sealed_markdown,
        ..
    } = &first_alice_events
        .iter()
        .find(|event| event.event_id.0 == first_sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(first_sealed_markdown.key_id.starts_with("openmls:channel:"));
    assert!(first_sealed_markdown.key_id.ends_with(":content:v1"));
    for event in first_alice_events {
        bob.store.append_event(&event).unwrap();
    }

    let updated = alice
        .update_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    assert_eq!(updated.epoch, 2);
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let applied = bob
        .apply_openmls_channel_group_commits(
            workspace_id.clone(),
            private_channel_id.clone(),
            Some(EventId(updated.event_id.clone())),
        )
        .unwrap();
    assert_eq!(applied.applied_event_count, 1);
    assert_eq!(applied.epoch, 2);

    let second_sent = alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "channel self update epoch two",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted {
        sealed_markdown: second_sealed_markdown,
        ..
    } = &alice_events
        .iter()
        .find(|event| event.event_id.0 == second_sent.event_id)
        .unwrap()
        .event
        .body
    else {
        panic!("expected encrypted message event");
    };
    assert!(
        second_sealed_markdown
            .key_id
            .starts_with("openmls:channel:")
    );
    assert!(second_sealed_markdown.key_id.ends_with(":content:v2"));

    for event in alice_events {
        bob.store.append_event(&event).unwrap();
    }
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "channel self update epoch one");
    assert_eq!(snapshot.timeline[1].body, "channel self update epoch two");
}
