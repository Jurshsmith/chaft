use super::*;

#[test]
fn key_pending_channel_member_can_be_removed_without_an_openmls_leaf() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Pending Access Removal", "general")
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
    let added = alice
        .add_channel_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    assert_eq!(
        added.provisioning_state,
        ChannelAccessProvisioningState::KeyPackagePending
    );

    let removed = alice
        .remove_channel_member_with_openmls(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();

    assert!(removed.openmls_event_id.is_none());
    assert!(removed.manual_key_rotation.is_some());
    assert!(
        !alice
            .workspace_snapshot(workspace_id)
            .unwrap()
            .channels
            .into_iter()
            .find(|channel| channel.channel_id == channel_id.0)
            .unwrap()
            .member_device_ids
            .contains(&bob.device_id().0)
    );
}

#[test]
fn openmls_member_removal_rotates_manual_keys_and_blocks_stale_hybrid_writes() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let charlie_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = alice.create_workspace("Hybrid Removal", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let public_channel_id = ChannelId(created.channel_id);
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id);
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
    let old_workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let old_channel_key = alice
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        charlie.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(old_workspace_key.clone()).unwrap();
    charlie.import_workspace_key(old_workspace_key).unwrap();
    charlie.import_channel_key(old_channel_key).unwrap();

    let workspace_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let channel_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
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
            DeviceKeyPackageId(workspace_package.key_package_id),
        )
        .unwrap();
    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            DeviceKeyPackageId(channel_package.key_package_id),
        )
        .unwrap();

    let removed = alice
        .remove_member_with_openmls(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    let manual_rotation = removed.manual_key_rotation.unwrap();
    assert_eq!(manual_rotation.channel_key_rotation_count, 1);
    for event in alice.workspace_events(&workspace_id).unwrap() {
        charlie.store.append_event(&event).unwrap();
    }

    assert!(matches!(
        charlie.send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "stale public manual key",
        ),
        Err(RuntimeError::InvalidWorkspaceKey)
    ));
    assert!(matches!(
        charlie.send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "stale private manual key",
        ),
        Err(RuntimeError::ChannelKeyMissing { .. })
    ));
    alice
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "public after complete removal",
        )
        .unwrap();
    alice
        .send_message(
            workspace_id,
            private_channel_id,
            "private after complete removal",
        )
        .unwrap();
}

#[test]
fn membership_removal_fails_closed_across_forked_openmls_groups() {
    let alice_dir = tempfile::tempdir().unwrap();
    let replica_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Fork-safe MLS Removal", "general")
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
    let replica = LocalRuntime::open(
        replica_dir.path(),
        Some(alice.paths().identity_file.clone()),
    )
    .unwrap();
    assert_eq!(replica.device_id(), alice.device_id());
    for event in alice.workspace_events(&workspace_id).unwrap() {
        replica.store.append_event(&event).unwrap();
        bob.store.append_event(&event).unwrap();
    }

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    replica
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
        .unwrap();
    replica
        .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
        .unwrap();
    let packages = bob
        .ensure_openmls_device_key_packages(workspace_id.clone())
        .unwrap();
    assert!(packages.len() >= 4);
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
        replica.store.append_event(&event).unwrap();
    }

    alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(packages[0].key_package_id.clone()),
        )
        .unwrap();
    replica
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(packages[1].key_package_id.clone()),
        )
        .unwrap();
    alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(packages[2].key_package_id.clone()),
        )
        .unwrap();
    replica
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(packages[3].key_package_id.clone()),
        )
        .unwrap();
    for event in replica.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }

    let raw_events = alice
        .store
        .list_parseable_events_for_workspace(&workspace_id.0)
        .unwrap();
    let index =
        OpenMlsAutoProvisionIndex::from_events(&verified_local_events_for_runtime(&raw_events));
    assert_eq!(
        index.workspace_group_ids_for_device(bob.device_id()).len(),
        1
    );
    let workspace_group_id = index.workspace_group_ids_for_device(bob.device_id())[0].clone();
    assert!(index.workspace_group_is_forked(&workspace_group_id));
    assert_eq!(
        index
            .channel_group_ids_for_device_in_channel(&channel_id, bob.device_id())
            .len(),
        1
    );
    let channel_group_id =
        index.channel_group_ids_for_device_in_channel(&channel_id, bob.device_id())[0].clone();
    assert!(index.channel_group_is_forked(&channel_id, &channel_group_id));
    assert!(matches!(
        alice.remove_channel_member_with_openmls(
            workspace_id.clone(),
            channel_id,
            bob.device_id().clone(),
        ),
        Err(RuntimeError::OpenMlsChannelRevocationPending { .. })
    ));
    assert!(matches!(
        alice.remove_member_with_openmls(workspace_id.clone(), bob.device_id().clone()),
        Err(RuntimeError::OpenMlsWorkspaceRevocationPending { .. })
    ));
    assert!(
        alice
            .workspace_events(&workspace_id)
            .unwrap()
            .iter()
            .all(|event| !matches!(
                event.event.body,
                EventBody::MemberRemoved { .. }
                    | EventBody::ChannelMemberRemoved { .. }
                    | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
                    | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
            ))
    );
}

#[test]
fn partial_openmls_revocation_is_not_auto_readded_before_logical_removal() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Partial MLS Revocation", "general")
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

    alice
        .remove_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    alice
        .remove_openmls_workspace_group_member(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    let added_count_before = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .iter()
        .filter(|event| {
            matches!(
                event.event.body,
                EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
                    | EventBody::OpenMlsChannelGroupMemberAdded { .. }
            )
        })
        .count();

    let partial = alice
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert!(partial.workspace_provisioned_event_ids.is_empty());
    assert!(partial.channel_provisioning_outcomes.iter().any(|outcome| {
        outcome.channel_id == channel_id.0
            && outcome.member_device_id == bob.device_id().0
            && outcome.provisioning_state == ChannelAccessProvisioningState::RevocationPending
    }));
    let added_count_after = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .iter()
        .filter(|event| {
            matches!(
                event.event.body,
                EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
                    | EventBody::OpenMlsChannelGroupMemberAdded { .. }
            )
        })
        .count();
    assert_eq!(added_count_after, added_count_before);

    alice
        .remove_channel_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    alice
        .remove_member(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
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
    alice
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    let restored_added_count = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .iter()
        .filter(|event| {
            matches!(
                event.event.body,
                EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
                    | EventBody::OpenMlsChannelGroupMemberAdded { .. }
            )
        })
        .count();
    assert_eq!(restored_added_count, added_count_before + 2);
}

#[test]
fn add_channel_member_auto_provisions_openmls_channel_member_when_key_package_exists() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Auto Channel MLS Provision", "general")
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
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }

    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    let added = alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let openmls_event_id = added.openmls_member_add_event_id.clone().unwrap();

    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    let joined = bob
        .join_openmls_channel_group(
            workspace_id,
            private_channel_id,
            Some(EventId(openmls_event_id.clone())),
        )
        .unwrap();

    assert_eq!(added.member_device_id, bob.device_id().0);
    assert_eq!(added.openmls_epoch, Some(1));
    assert_eq!(added.openmls_member_count, Some(2));
    assert_eq!(joined.source_event_id, openmls_event_id);
}

#[test]
fn reconcile_openmls_access_converges_private_rooms_and_dm_across_restart() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let mallory_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let mallory = LocalRuntime::open(mallory_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Automatic Private Access", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();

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
            mallory.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let first_room = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let second_room = alice
        .create_channel(workspace_id.clone(), "launch", true)
        .unwrap();
    let first_grant = alice
        .add_channel_member(
            workspace_id.clone(),
            ChannelId(first_room.channel_id.clone()),
            bob.device_id().clone(),
        )
        .unwrap();
    let second_grant = alice
        .add_channel_member(
            workspace_id.clone(),
            ChannelId(second_room.channel_id.clone()),
            bob.device_id().clone(),
        )
        .unwrap();
    let dm = alice
        .create_direct_message_channel(workspace_id.clone(), "Bob", bob.device_id().clone())
        .unwrap();
    assert_eq!(
        first_grant.provisioning_state,
        ChannelAccessProvisioningState::KeyPackagePending
    );
    assert_eq!(
        second_grant.provisioning_state,
        ChannelAccessProvisioningState::KeyPackagePending
    );
    assert_eq!(
        dm.provisioning_state,
        ChannelAccessProvisioningState::KeyPackagePending
    );

    let private_channel_ids = vec![first_room.channel_id, second_room.channel_id, dm.channel_id];
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        mallory.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(workspace_key.clone()).unwrap();
    mallory.import_workspace_key(workspace_key).unwrap();

    let pending_snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    for channel_id in &private_channel_ids {
        let channel = pending_snapshot
            .channels
            .iter()
            .find(|channel| &channel.channel_id == channel_id)
            .unwrap();
        assert!(!channel.local_content_ready);
        assert_eq!(channel.access_state, "key_pending");
    }
    assert!(matches!(
        bob.send_message(
            workspace_id.clone(),
            ChannelId(private_channel_ids[0].clone()),
            "before key readiness",
        ),
        Err(RuntimeError::ChannelKeyMissing { .. })
    ));

    let bob_published = bob.reconcile_openmls_access(workspace_id.clone()).unwrap();
    assert_eq!(
        bob_published.published_key_package_event_ids.len(),
        AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT + private_channel_ids.len()
    );
    let mallory_published = mallory
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(
        mallory_published.published_key_package_event_ids.len(),
        AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT
    );
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    for event in mallory.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }

    let alice_provisioned = alice
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert!(private_channel_ids.iter().all(|channel_id| {
        alice
            .openmls_channel_group_path(&workspace_id, &ChannelId(channel_id.clone()))
            .exists()
    }));
    assert!(
        alice_provisioned
            .channel_provisioning_outcomes
            .iter()
            .all(|outcome| outcome.member_device_id != mallory.device_id().0)
    );
    assert!(
        alice
            .workspace_events(&workspace_id)
            .unwrap()
            .iter()
            .all(|event| !matches!(
                &event.event.body,
                EventBody::OpenMlsChannelGroupMemberAdded {
                    invitee_device_id,
                    ..
                } if invitee_device_id == mallory.device_id()
            ))
    );
    assert_eq!(
        alice_provisioned
            .channel_provisioning_outcomes
            .iter()
            .filter(|outcome| {
                outcome.member_device_id == bob.device_id().0
                    && outcome.provisioning_state
                        == ChannelAccessProvisioningState::MlsWelcomePublished
            })
            .count(),
        private_channel_ids.len()
    );
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
        mallory.store.append_event(&event).unwrap();
    }

    let bob_joined = bob.reconcile_openmls_access(workspace_id.clone()).unwrap();
    assert_eq!(
        bob_joined
            .channel_groups
            .iter()
            .filter(|group| group.joined_event_id.is_some())
            .count(),
        private_channel_ids.len()
    );
    let ready_snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let ready_message_bodies = private_channel_ids
        .iter()
        .map(|channel_id| format!("ready in {channel_id}"))
        .collect::<Vec<_>>();
    for (channel_id, body) in private_channel_ids.iter().zip(&ready_message_bodies) {
        let channel = ready_snapshot
            .channels
            .iter()
            .find(|channel| &channel.channel_id == channel_id)
            .unwrap();
        assert!(channel.local_content_ready);
        assert_eq!(channel.access_state, "ready");
        bob.send_message(workspace_id.clone(), ChannelId(channel_id.clone()), body)
            .unwrap();
    }

    for channel_id in &private_channel_ids {
        assert!(matches!(
            mallory.send_message(
                workspace_id.clone(),
                ChannelId(channel_id.clone()),
                "unauthorized",
            ),
            Err(RuntimeError::Authorization(_))
        ));
    }

    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    for (channel_id, expected_body) in private_channel_ids.iter().zip(&ready_message_bodies) {
        let alice_channel = alice
            .decrypted_workspace_channel_snapshot_latest(
                workspace_id.clone(),
                ChannelId(channel_id.clone()),
                20,
            )
            .unwrap();
        assert!(
            alice_channel
                .timeline
                .iter()
                .any(|item| item.body == *expected_body)
        );
    }

    drop(bob);
    let reopened = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let after_restart = reopened
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert!(after_restart.published_key_package_event_ids.is_empty());
    assert!(after_restart.created_channel_group_ids.is_empty());
    assert!(
        after_restart
            .channel_groups
            .iter()
            .all(|group| group.joined_event_id.is_none()
                && group.applied_event_ids.is_empty()
                && group.provisioned_event_ids.is_empty())
    );
    let reopened_snapshot = reopened.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(
        reopened_snapshot
            .channels
            .iter()
            .filter(|channel| private_channel_ids.contains(&channel.channel_id))
            .all(|channel| channel.local_content_ready && channel.access_state == "ready")
    );
}

#[test]
fn reconcile_openmls_access_repairs_creator_only_private_room_without_manual_key() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Creator-only Access", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "notes", true)
        .unwrap();
    let channel_id = ChannelId(private_channel.channel_id.clone());
    fs::remove_file(runtime.channel_key_path(&workspace_id, &channel_id)).unwrap();

    let pending = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let pending_channel = pending
        .channels
        .iter()
        .find(|channel| channel.channel_id == private_channel.channel_id)
        .unwrap();
    assert!(!pending_channel.local_content_ready);

    let reconciled = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(
        reconciled.created_channel_group_ids,
        vec![private_channel.channel_id.clone()]
    );
    let ready = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let ready_channel = ready
        .channels
        .iter()
        .find(|channel| channel.channel_id == private_channel.channel_id)
        .unwrap();
    assert!(ready_channel.local_content_ready);
    runtime
        .send_message(workspace_id, channel_id, "creator-only MLS ready")
        .unwrap();
}

#[tokio::test]
async fn sync_workspace_direct_auto_provisions_openmls_workspace_member_after_key_package_pull() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Auto Workspace MLS Provision", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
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
    bob.publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();

    let bob_store = EventStore::open(bob_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", bob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("bob".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let synced = alice
        .sync_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let provisioned_event_id = synced
        .pulled
        .openmls_catchup
        .workspace_provisioned_event_ids
        .first()
        .cloned()
        .unwrap();
    let bob_has_welcome = bob
        .workspace_events(&workspace_id)
        .unwrap()
        .iter()
        .any(|event| event.event_id.0 == provisioned_event_id);
    let joined = bob
        .join_openmls_workspace_group(workspace_id, Some(EventId(provisioned_event_id.clone())))
        .unwrap();

    assert_eq!(
        synced
            .pulled
            .openmls_catchup
            .workspace_provisioned_event_ids,
        vec![provisioned_event_id.clone()]
    );
    assert!(
        synced
            .published
            .published_event_ids
            .contains(&provisioned_event_id)
    );
    assert!(bob_has_welcome);
    assert_eq!(joined.source_event_id, provisioned_event_id);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn sync_workspace_direct_auto_responds_to_local_compromise_signal() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Compromise Auto Response", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "before local compromise signal",
        )
        .unwrap();
    let mut forged = alice
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    alice.store.append_event(&forged).unwrap();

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

    let synced = alice
        .sync_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let compromise_response = synced
        .pulled
        .compromise_response
        .as_ref()
        .expect("local signal should trigger automatic response");
    let rotated_event_ids = compromise_response
        .rotation
        .as_ref()
        .unwrap()
        .rotated_event_ids
        .clone();

    assert!(compromise_response.rotated_local_secret_state);
    assert_eq!(
        compromise_response.responded_signal_event_ids,
        vec![forged.event_id.0.clone()]
    );
    assert!(
        rotated_event_ids
            .iter()
            .all(|event_id| synced.published.published_event_ids.contains(event_id))
    );
    assert!(
        !synced
            .published
            .published_event_ids
            .contains(&forged.event_id.0)
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();

    let node_events = EventStore::open(node_store_path)
        .unwrap()
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();
    let node_event_ids = node_events
        .into_iter()
        .map(|event| event.event_id.0)
        .collect::<BTreeSet<_>>();
    assert!(
        rotated_event_ids
            .iter()
            .all(|event_id| node_event_ids.contains(event_id))
    );
    assert!(!node_event_ids.contains(&forged.event_id.0));
}

#[tokio::test]
async fn sync_workspace_with_peer_publishes_local_and_pulls_remote_events() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Synced", "general").unwrap();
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

    let alice_sync = alice
        .sync_workspace_with_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(alice_sync.workspace_id, workspace_id.0);
    assert_eq!(alice_sync.published.published_event_ids.len(), 7);
    assert_eq!(alice_sync.pulled.fetched_event_ids.len(), 0);
    assert!(!alice_sync.pulled.peer_has_workspace_history);

    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    bob.send_message(workspace_id.clone(), channel_id, "sync reply")
        .unwrap();

    let bob_sync = bob
        .sync_workspace_with_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(bob_sync.published.published_event_ids.len(), 5);
    assert_eq!(bob_sync.pulled.fetched_event_ids.len(), 0);
    assert!(bob_sync.pulled.peer_has_workspace_history);

    let alice_after = alice
        .sync_workspace_with_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    // Alice's initial inventory was already published. A later pull-only
    // delta must not echo those events back to the peer.
    assert!(alice_after.published.published_event_ids.is_empty());
    // Bob publishes four spare OpenMLS key packages during catch-up plus
    // the reply, so Alice receives the complete five-event delta.
    assert_eq!(alice_after.pulled.fetched_event_ids.len(), 5);
    assert!(alice_after.pulled.peer_has_workspace_history);
    let snapshot = alice
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert_eq!(snapshot.timeline[0].body, "sync reply");

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn pull_workspace_from_peer_applies_openmls_workspace_commits_before_reindex() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Auto Pull", "general")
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

    let updated = alice
        .update_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "pulled after automatic MLS catch-up",
        )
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

    let pulled = bob
        .pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        pulled.openmls_catchup.workspace_applied_event_ids,
        vec![updated.event_id]
    );

    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id, "automatic MLS")
        .unwrap();
    assert_eq!(
        snapshot.timeline[0].body,
        "pulled after automatic MLS catch-up"
    );
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "pulled after automatic MLS catch-up");

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn pull_workspace_from_peer_auto_joins_openmls_workspace_group() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Auto Join", "general")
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
    alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "pulled after automatic MLS join",
        )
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

    let pulled = bob
        .pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        pulled.openmls_catchup.workspace_joined_event_id,
        Some(added.event_id)
    );

    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id, "automatic MLS join")
        .unwrap();
    assert_eq!(snapshot.timeline[0].body, "pulled after automatic MLS join");
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "pulled after automatic MLS join");

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}
