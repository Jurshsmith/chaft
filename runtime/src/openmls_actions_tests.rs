use std::{fs, path::Path};

use chaft_types::{ChannelId, WorkspaceRole};

use super::*;

fn copy_workspace_events(source: &LocalRuntime, target: &LocalRuntime, workspace_id: &WorkspaceId) {
    for event in source.workspace_events(workspace_id).unwrap() {
        target.store.append_event(&event).unwrap();
    }
}

fn record_device_key_package_event(
    runtime: &LocalRuntime,
    workspace_id: &WorkspaceId,
    protocol: &str,
    key_package: Vec<u8>,
) -> DeviceKeyPackageId {
    let context = runtime.workspace_write_context(workspace_id).unwrap();
    let key_package_id = DeviceKeyPackageId::new();
    let mut event = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.device_id().clone(),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: key_package_id.clone(),
            protocol: protocol.to_owned(),
            key_package,
        },
    );
    event.parents = context.head_event_ids;
    runtime
        .sign_authorize_and_append_with_history(event, &context.events)
        .unwrap();
    key_package_id
}

fn assert_group_member_count(path: &Path, expected: usize) {
    let bytes = fs::read(path).unwrap();
    let validated = chaft_mls::validate_private_workspace_group_state(&bytes).unwrap();
    assert_eq!(validated.member_count, expected);
}

#[test]
fn generic_openmls_publish_rejects_malformed_and_copied_packages() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let other = LocalRuntime::open(other_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Package binding", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let initial_event_count = runtime.workspace_events(&workspace_id).unwrap().len();

    let legacy = runtime
        .publish_device_key_package(workspace_id.clone(), "openmls/key-package", vec![9, 8, 7])
        .unwrap();
    assert_eq!(legacy.protocol, "openmls/key-package");

    assert!(matches!(
        runtime.publish_device_key_package(
            workspace_id.clone(),
            OPENMLS_KEY_PACKAGE_PROTOCOL,
            vec![1, 2, 3],
        ),
        Err(RuntimeError::Mls(_))
    ));

    let copied = chaft_mls::generate_device_key_package(&other.device_id().0).unwrap();
    let error = runtime
        .publish_device_key_package(
            workspace_id.clone(),
            OPENMLS_KEY_PACKAGE_PROTOCOL,
            copied.key_package.clone(),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        RuntimeError::OpenMlsKeyPackagePublisherMismatch {
            publisher_device_id,
            package_identity,
        } if publisher_device_id == *runtime.device_id()
            && package_identity == other.device_id().0
    ));
    assert_eq!(
        runtime.workspace_events(&workspace_id).unwrap().len(),
        initial_event_count + 1
    );
}

#[test]
fn openmls_group_add_revalidates_recorded_package_protocol_identity_and_bytes() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Recorded package", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let private = alice
        .create_channel(workspace_id.clone(), "private", true)
        .unwrap();
    let channel_id = ChannelId(private.channel_id);
    if !alice.openmls_workspace_group_path(&workspace_id).exists() {
        alice
            .create_openmls_workspace_group(workspace_id.clone())
            .unwrap();
    }
    if !alice
        .openmls_channel_group_path(&workspace_id, &channel_id)
        .exists()
    {
        alice
            .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
            .unwrap();
    }

    let copied = chaft_mls::generate_device_key_package(&bob.device_id().0).unwrap();
    let copied_id = record_device_key_package_event(
        &alice,
        &workspace_id,
        OPENMLS_KEY_PACKAGE_PROTOCOL,
        copied.key_package.clone(),
    );
    for result in [
        alice
            .add_openmls_workspace_group_member(workspace_id.clone(), copied_id.clone())
            .map(|_| ()),
        alice
            .add_openmls_channel_group_member(workspace_id.clone(), channel_id.clone(), copied_id)
            .map(|_| ()),
    ] {
        assert!(matches!(
            result,
            Err(RuntimeError::OpenMlsKeyPackagePublisherMismatch {
                publisher_device_id,
                package_identity,
            }) if publisher_device_id == *alice.device_id()
                && package_identity == bob.device_id().0
        ));
    }

    let valid_but_wrong_protocol =
        chaft_mls::generate_device_key_package(&alice.device_id().0).unwrap();
    let wrong_protocol_id = record_device_key_package_event(
        &alice,
        &workspace_id,
        "openmls/key-package",
        valid_but_wrong_protocol.key_package.clone(),
    );
    assert!(matches!(
        alice.add_openmls_workspace_group_member(
            workspace_id.clone(),
            wrong_protocol_id.clone(),
        ),
        Err(RuntimeError::OpenMlsKeyPackageProtocolMismatch {
            key_package_id,
            ..
        }) if key_package_id == wrong_protocol_id
    ));

    let malformed_id = record_device_key_package_event(
        &alice,
        &workspace_id,
        OPENMLS_KEY_PACKAGE_PROTOCOL,
        vec![4, 5, 6],
    );
    assert!(matches!(
        alice.add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            malformed_id,
        ),
        Err(RuntimeError::Mls(_))
    ));
    assert_group_member_count(&alice.openmls_workspace_group_path(&workspace_id), 1);
    assert_group_member_count(
        &alice.openmls_channel_group_path(&workspace_id, &channel_id),
        1,
    );
}

#[test]
fn package_pool_replenishes_corrupt_and_missing_private_bundles() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Package pool", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let first = runtime
        .ensure_openmls_device_key_packages(workspace_id.clone())
        .unwrap();
    assert!(first.len() >= 4);
    fs::write(&first[0].private_bundle_path, b"corrupt private bundle").unwrap();
    fs::remove_file(&first[1].private_bundle_path).unwrap();
    fs::copy(&first[3].private_bundle_path, &first[2].private_bundle_path).unwrap();

    let replenished = runtime
        .ensure_openmls_device_key_packages(workspace_id)
        .unwrap();
    assert_eq!(replenished.len(), 3);
    assert!(replenished.iter().all(|package| {
        package.key_package_ref != first[0].key_package_ref
            && package.key_package_ref != first[1].key_package_ref
            && package.key_package_ref != first[2].key_package_ref
    }));
}

#[test]
fn workspace_self_removal_deletes_state_and_rejoin_uses_only_new_welcome() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Workspace rejoin", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let first_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    copy_workspace_events(&bob, &alice, &workspace_id);
    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let first_add = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(first_package.key_package_id),
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    bob.join_openmls_workspace_group(
        workspace_id.clone(),
        Some(EventId(first_add.event_id.clone())),
    )
    .unwrap();

    let removed = alice
        .remove_openmls_workspace_group_member(workspace_id.clone(), bob.device_id().clone())
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let applied = bob
        .apply_openmls_workspace_group_commits(
            workspace_id.clone(),
            Some(EventId(removed.event_id)),
        )
        .unwrap();
    let bob_group_path = bob.openmls_workspace_group_path(&workspace_id);
    assert!(applied.self_removed);
    assert!(!bob_group_path.exists());

    drop(bob);
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    assert!(!bob_group_path.exists());
    assert!(matches!(
        bob.join_openmls_workspace_group(workspace_id.clone(), None),
        Err(RuntimeError::OpenMlsWorkspaceGroupInviteNotFound { .. })
    ));
    assert!(matches!(
        bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(first_add.event_id)),),
        Err(RuntimeError::OpenMlsWorkspaceGroupInviteNotFound { .. })
    ));

    let second_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    copy_workspace_events(&bob, &alice, &workspace_id);
    let second_add = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(second_package.key_package_id),
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let joined = bob
        .join_openmls_workspace_group(
            workspace_id.clone(),
            Some(EventId(second_add.event_id.clone())),
        )
        .unwrap();
    assert_eq!(joined.source_event_id, second_add.event_id);

    alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "readable after workspace rejoin",
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|message| message.body == "readable after workspace rejoin")
    );
}

#[test]
fn channel_self_removal_deletes_state_and_rejoin_uses_only_new_welcome() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Channel rejoin", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let private = alice
        .create_channel(workspace_id.clone(), "private", true)
        .unwrap();
    let channel_id = ChannelId(private.channel_id);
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
    copy_workspace_events(&alice, &bob, &workspace_id);
    let first_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    copy_workspace_events(&bob, &alice, &workspace_id);
    if !alice
        .openmls_channel_group_path(&workspace_id, &channel_id)
        .exists()
    {
        alice
            .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
            .unwrap();
    }
    let first_add = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(first_package.key_package_id),
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    bob.join_openmls_channel_group(
        workspace_id.clone(),
        channel_id.clone(),
        Some(EventId(first_add.event_id.clone())),
    )
    .unwrap();

    let removed = alice
        .remove_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let applied = bob
        .apply_openmls_channel_group_commits(
            workspace_id.clone(),
            channel_id.clone(),
            Some(EventId(removed.event_id)),
        )
        .unwrap();
    let bob_group_path = bob.openmls_channel_group_path(&workspace_id, &channel_id);
    assert!(applied.self_removed);
    assert!(!bob_group_path.exists());

    drop(bob);
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    assert!(!bob_group_path.exists());
    assert!(matches!(
        bob.join_openmls_channel_group(workspace_id.clone(), channel_id.clone(), None,),
        Err(RuntimeError::OpenMlsChannelGroupInviteNotFound { .. })
    ));
    assert!(matches!(
        bob.join_openmls_channel_group(
            workspace_id.clone(),
            channel_id.clone(),
            Some(EventId(first_add.event_id)),
        ),
        Err(RuntimeError::OpenMlsChannelGroupInviteNotFound { .. })
    ));

    let second_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    copy_workspace_events(&bob, &alice, &workspace_id);
    let second_add = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(second_package.key_package_id),
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let joined = bob
        .join_openmls_channel_group(
            workspace_id.clone(),
            channel_id.clone(),
            Some(EventId(second_add.event_id.clone())),
        )
        .unwrap();
    assert_eq!(joined.source_event_id, second_add.event_id);

    alice
        .send_message(
            workspace_id.clone(),
            channel_id,
            "readable after channel rejoin",
        )
        .unwrap();
    copy_workspace_events(&alice, &bob, &workspace_id);
    let snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|message| message.body == "readable after channel rejoin")
    );
}
