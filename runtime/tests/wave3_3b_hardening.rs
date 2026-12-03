#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::Path,
    sync::{Arc, Barrier},
};

use chaft_identity::DeviceIdentity;
use chaft_mls::{
    DEFAULT_OPENMLS_CIPHERSUITE, MlsError, OPENMLS_KEY_PACKAGE_PROTOCOL,
    OPENMLS_WORKSPACE_GROUP_PROTOCOL,
};
use chaft_runtime::{LocalRuntime, RuntimeError};
use chaft_store::EventStore;
use chaft_types::{
    ChannelId, DeviceKeyPackageId, EventBody, EventId, MessageId, SignableEvent, SignedEvent,
    WorkspaceId, WorkspaceRole,
};

fn sync_events(source: &LocalRuntime, target: &LocalRuntime, workspace_id: &WorkspaceId) {
    let target_store = EventStore::open(&target.paths().event_store).unwrap();
    for event in source.workspace_events(workspace_id).unwrap() {
        target_store.append_event(&event).unwrap();
    }
}

fn openmls_workspace_group_file(runtime: &LocalRuntime, workspace_id: &WorkspaceId) -> Vec<u8> {
    fs::read(
        runtime
            .paths()
            .workspace_keys_dir
            .join(&workspace_id.0)
            .join("mls-groups")
            .join("workspace.json"),
    )
    .unwrap()
}

fn openmls_channel_group_file(
    runtime: &LocalRuntime,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
) -> Vec<u8> {
    fs::read(
        runtime
            .paths()
            .workspace_keys_dir
            .join(&workspace_id.0)
            .join("mls-groups")
            .join("channels")
            .join(format!("{}.json", channel_id.0)),
    )
    .unwrap()
}

fn openmls_key_packages_dir(
    runtime: &LocalRuntime,
    workspace_id: &WorkspaceId,
) -> std::path::PathBuf {
    runtime
        .paths()
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("mls-key-packages")
}

#[test]
fn sec01_runtime_rejects_mismatched_inner_mls_commit_sender_and_proposals() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let charlie_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();

    let created = alice
        .create_workspace("SEC-01 Hardening", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Admin,
        )
        .unwrap();
    alice
        .invite_member(
            workspace_id.clone(),
            charlie.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);
    sync_events(&alice, &charlie, &workspace_id);

    let bob_kp = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let charlie_kp = charlie
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    sync_events(&bob, &alice, &workspace_id);
    sync_events(&charlie, &alice, &workspace_id);

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let bob_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_kp.key_package_id),
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(bob_added.event_id)))
        .unwrap();

    // Bob generates a legitimate MLS commit adding Charlie, but outer event claims Alice authored it
    // (or claims a different invitee). Charlie is added by Bob into Bob's group state.
    let bob_group_bytes = openmls_workspace_group_file(&bob, &workspace_id);
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let charlie_kp_bytes = alice_events
        .iter()
        .find_map(|event| match &event.event.body {
            EventBody::DeviceKeyPackagePublished {
                key_package_id,
                key_package,
                ..
            } if key_package_id.0 == charlie_kp.key_package_id => Some(key_package.clone()),
            _ => None,
        })
        .unwrap();
    let forged_inner =
        chaft_mls::add_member_to_workspace_group(&bob_group_bytes, &charlie_kp_bytes).unwrap();

    // Construct an outer event signed by Alice's identity whose inner MLS commit was signed by Bob.
    let alice_identity = DeviceIdentity::load_from_file(&alice.paths().identity_file).unwrap();
    let mut forged_outer = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.device_id().clone(),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: charlie.device_id().clone(),
            invitee_key_package_id: DeviceKeyPackageId(charlie_kp.key_package_id),
            invitee_key_package_ref: forged_inner.invitee_key_package_ref.clone(),
            protocol: OPENMLS_WORKSPACE_GROUP_PROTOCOL.to_owned(),
            ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
            group_id: forged_inner.group_id.clone(),
            epoch: forged_inner.epoch,
            commit: forged_inner.commit.clone(),
            welcome: forged_inner.welcome.clone(),
            ratchet_tree: forged_inner.ratchet_tree.clone(),
        },
    );
    forged_outer.parents = vec![alice_events.last().unwrap().event_id.clone()];
    let signed_forged = alice_identity.sign_event(forged_outer);
    let alice_store = EventStore::open(&alice.paths().event_store).unwrap();
    alice_store.append_event(&signed_forged).unwrap();

    let err = alice
        .apply_openmls_workspace_group_commits(workspace_id, None)
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::Mls(MlsError::CommitAuthorization(_))
    ));
}

#[test]
fn sec02_runtime_rejects_duplicate_device_add_in_workspace_and_channel_groups() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("SEC-02 Runtime", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let priv_chan = alice
        .create_channel(workspace_id.clone(), "secret", true)
        .unwrap();
    let channel_id = ChannelId(priv_chan.channel_id);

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
    sync_events(&alice, &bob, &workspace_id);

    let bob_kps = bob
        .ensure_openmls_device_key_packages(workspace_id.clone())
        .unwrap();
    sync_events(&bob, &alice, &workspace_id);

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_kps[0].key_package_id.clone()),
        )
        .unwrap();
    let dup_ws = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_kps[1].key_package_id.clone()),
        )
        .unwrap_err();
    assert!(matches!(
        dup_ws,
        RuntimeError::Mls(MlsError::MemberAlreadyInGroup { .. })
    ));

    if !alice
        .paths()
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("mls-groups")
        .join("channels")
        .join(format!("{}.json", channel_id.0))
        .exists()
    {
        alice
            .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
            .unwrap();
    }
    let _ = alice.add_openmls_channel_group_member(
        workspace_id.clone(),
        channel_id.clone(),
        DeviceKeyPackageId(bob_kps[2].key_package_id.clone()),
    );
    let dup_ch = alice
        .add_openmls_channel_group_member(
            workspace_id,
            channel_id,
            DeviceKeyPackageId(bob_kps[3].key_package_id.clone()),
        )
        .unwrap_err();
    assert!(matches!(
        dup_ch,
        RuntimeError::Mls(MlsError::MemberAlreadyInGroup { .. })
    ));
}

#[test]
fn sec03_non_creator_admin_provisions_and_concurrent_commits_converge_deterministically() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let carol_dir = tempfile::tempdir().unwrap();
    let dave_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let carol = LocalRuntime::open(carol_dir.path(), None).unwrap();
    let dave = LocalRuntime::open(dave_dir.path(), None).unwrap();

    let created = alice.create_workspace("SEC-03 DMLS", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let public_channel_id = ChannelId(created.channel_id);

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Admin,
        )
        .unwrap();
    alice
        .invite_member(
            workspace_id.clone(),
            carol.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .invite_member(
            workspace_id.clone(),
            dave.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);
    sync_events(&alice, &carol, &workspace_id);
    sync_events(&alice, &dave, &workspace_id);

    let bob_kp = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let carol_kp = carol
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let dave_kp = dave
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    sync_events(&bob, &alice, &workspace_id);
    sync_events(&carol, &alice, &workspace_id);
    sync_events(&dave, &alice, &workspace_id);
    sync_events(&carol, &bob, &workspace_id);
    sync_events(&dave, &bob, &workspace_id);

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let bob_added = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(bob_kp.key_package_id),
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);
    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(bob_added.event_id)))
        .unwrap();

    // Non-creator Bob does a PCS self-update concurrently with Owner Alice adding Carol at epoch 2!
    let bob_self_upd = bob
        .update_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    assert_eq!(bob_self_upd.epoch, 2);
    let _alice_add_carol = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(carol_kp.key_package_id),
        )
        .unwrap();

    // Encrypt a message on Bob's pre-resolution epoch 2 branch.
    let pre_resolution_msg = bob
        .send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "sent before fork resolution",
        )
        .unwrap();
    assert!(!pre_resolution_msg.event_id.is_empty());

    // Exchange concurrent epoch 2 commits between Alice and Bob.
    sync_events(&alice, &bob, &workspace_id);
    sync_events(&bob, &alice, &workspace_id);

    // Bob reconciles: rolls back his losing branch, applies winner, and re-applies his SelfUpdate at epoch 3!
    let bob_applied = bob
        .apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();
    assert!(bob_applied.epoch >= 3);

    // Alice syncs Bob's re-applied epoch 3 commit and reconciles.
    sync_events(&bob, &alice, &workspace_id);
    let alice_applied = alice
        .apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();
    assert_eq!(alice_applied.epoch, bob_applied.epoch);

    let alice_key = chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(
        &alice,
        &workspace_id,
    ))
    .unwrap();
    let bob_key =
        chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(&bob, &workspace_id))
            .unwrap();
    assert_eq!(alice_key, bob_key);

    // Non-creator Admin Bob can also add Dave without Alice (no creator SPOF!).
    let dave_added_by_bob = bob
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(dave_kp.key_package_id),
        )
        .unwrap();
    assert_eq!(dave_added_by_bob.epoch, bob_applied.epoch + 1);
    sync_events(&bob, &alice, &workspace_id);
    alice
        .apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();

    let alice_key_after = chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(
        &alice,
        &workspace_id,
    ))
    .unwrap();
    let bob_key_after =
        chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(&bob, &workspace_id))
            .unwrap();
    assert_eq!(alice_key_after, bob_key_after);

    // Verify Bob can still decrypt his pre-resolution branch message!
    let bob_snapshot = bob.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(
        bob_snapshot
            .timeline
            .iter()
            .any(|row| row.body == "sent before fork resolution")
    );
}

#[test]
fn run02_key_package_cleanup_and_revocation_without_deadlock_on_missing_branch_member() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("RUN-02 Test", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let priv_chan = alice
        .create_channel(workspace_id.clone(), "priv", true)
        .unwrap();
    let channel_id = ChannelId(priv_chan.channel_id);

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
    sync_events(&alice, &bob, &workspace_id);

    let kp_ws = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let kp_ch = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    assert!(Path::new(&kp_ws.private_bundle_path).exists());
    assert!(Path::new(&kp_ch.private_bundle_path).exists());
    sync_events(&bob, &alice, &workspace_id);

    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let added_ws = alice
        .add_openmls_workspace_group_member(
            workspace_id.clone(),
            DeviceKeyPackageId(kp_ws.key_package_id),
        )
        .unwrap();
    if !alice
        .paths()
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("mls-groups")
        .join("channels")
        .join(format!("{}.json", channel_id.0))
        .exists()
    {
        alice
            .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
            .unwrap();
    }
    let added_ch = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(kp_ch.key_package_id),
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);

    bob.join_openmls_workspace_group(workspace_id.clone(), Some(EventId(added_ws.event_id)))
        .unwrap();
    bob.join_openmls_channel_group(
        workspace_id.clone(),
        channel_id.clone(),
        Some(EventId(added_ch.event_id)),
    )
    .unwrap();

    // Consumed KeyPackage private bundles must be removed cleanly after join.
    assert!(!Path::new(&kp_ws.private_bundle_path).exists());
    assert!(!Path::new(&kp_ch.private_bundle_path).exists());
    let remaining_kps = fs::read_dir(openmls_key_packages_dir(&bob, &workspace_id))
        .unwrap()
        .count();
    assert_eq!(remaining_kps, 0);

    // Failed publish (e.g. invalid workspace id) must leave zero leaked KeyPackage files.
    let bad_ws = WorkspaceId("nonexistent-ws".to_owned());
    let _ = bob.publish_openmls_device_key_package(bad_ws.clone());
    assert!(!openmls_key_packages_dir(&bob, &bad_ws).exists());

    // Revocation on a group where target is missing from local branch snapshot must NOT deadlock.
    let carol_dir = tempfile::tempdir().unwrap();
    let carol = LocalRuntime::open(carol_dir.path(), None).unwrap();
    alice
        .invite_member(
            workspace_id.clone(),
            carol.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let removed_carol = alice
        .remove_openmls_workspace_group_member(workspace_id.clone(), carol.device_id().clone())
        .unwrap();
    assert!(removed_carol.epoch >= 2);
    sync_events(&alice, &bob, &workspace_id);
    let bob_applied = bob
        .apply_openmls_workspace_group_commits(workspace_id.clone(), None)
        .unwrap();
    assert_eq!(bob_applied.epoch, removed_carol.epoch);
    assert_eq!(
        chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(
            &alice,
            &workspace_id
        ))
        .unwrap(),
        chaft_mls::export_workspace_content_key(&openmls_workspace_group_file(&bob, &workspace_id))
            .unwrap()
    );
    let _ = openmls_channel_group_file(&bob, &workspace_id, &channel_id);
    let _ = OPENMLS_KEY_PACKAGE_PROTOCOL;
}

#[test]
fn run04_concurrent_compromise_rotates_once_and_watermark_survives_over_512_signals() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path().to_path_buf();
    let runtime = LocalRuntime::open(&data_dir, None).unwrap();
    let created = runtime
        .create_workspace("RUN-04 Compromise", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();

    let sent = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "base message")
        .unwrap();
    let base_event = runtime
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let store = EventStore::open(&runtime.paths().event_store).unwrap();

    // Append 1 local invalid-signature compromise event and race 4 threads concurrently.
    let mut forged = base_event.clone();
    forged.signature[0] ^= 0x55;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    store.append_event(&forged).unwrap();
    drop(store);
    drop(runtime);

    let barrier = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let dir = data_dir.clone();
        let ws = workspace_id.clone();
        let sync_barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let rt = LocalRuntime::open(&dir, None).unwrap();
            sync_barrier.wait();
            rt.respond_to_workspace_compromise_signals(ws).unwrap()
        }));
    }
    let responses = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect::<Vec<_>>();
    let rotation_count = responses
        .iter()
        .filter(|resp| resp.rotated_local_secret_state)
        .count();
    assert_eq!(
        rotation_count, 1,
        "concurrent callers must rotate exactly once"
    );

    let runtime = LocalRuntime::open(&data_dir, None).unwrap();
    let store = EventStore::open(&runtime.paths().event_store).unwrap();

    // Verify OpenMLS epoch advanced strictly once (epoch 0 -> 1) with zero fork!
    let mls_meta = chaft_mls::inspect_group_state_metadata(&openmls_workspace_group_file(
        &runtime,
        &workspace_id,
    ))
    .unwrap();
    assert_eq!(mls_meta.epoch, 1);

    // Now inject 600 (> 512 FIFO cap!) distinct local invalid-signature compromise events.
    for idx in 0..600u32 {
        let mut ev = base_event.event.clone();
        ev.timestamp.physical_ms += i64::from(idx) + 1;
        ev.timestamp.logical = idx;
        ev.body = EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: format!("compromise signal {idx}"),
            attachments: Vec::new(),
        };
        let mut sig = base_event.signature.clone();
        sig[0] ^= ((idx % 250) as u8) + 1;
        let bad = SignedEvent::from_author_signature(ev, base_event.author_public_key.clone(), sig);
        store.append_event(&bad).unwrap();
    }

    let batch_resp = runtime
        .respond_to_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(batch_resp.rotated_local_secret_state);
    assert_eq!(batch_resp.responded_signal_count, 600);

    // Calling respond_to_workspace_compromise_signals again MUST NOT re-rotate any of the 601 events!
    let repeat_resp = runtime
        .respond_to_workspace_compromise_signals(workspace_id)
        .unwrap();
    assert!(!repeat_resp.rotated_local_secret_state);
    assert_eq!(repeat_resp.responded_signal_count, 0);
    assert_eq!(repeat_resp.already_handled_signal_count, 601);
}

#[test]
fn sec03_private_channel_concurrent_commits_converge_and_allow_removal() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("Channel DMLS", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let priv_chan = alice
        .create_channel(workspace_id.clone(), "ops", true)
        .unwrap();
    let channel_id = ChannelId(priv_chan.channel_id);

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Admin,
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);

    let bob_kp = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    sync_events(&bob, &alice, &workspace_id);

    if !alice
        .paths()
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("mls-groups")
        .join("channels")
        .join(format!("{}.json", channel_id.0))
        .exists()
    {
        alice
            .create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
            .unwrap();
    }
    let bob_added = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            DeviceKeyPackageId(bob_kp.key_package_id),
        )
        .unwrap();
    sync_events(&alice, &bob, &workspace_id);
    bob.join_openmls_channel_group(
        workspace_id.clone(),
        channel_id.clone(),
        Some(EventId(bob_added.event_id)),
    )
    .unwrap();

    // Concurrent self-updates at epoch 2 on the private channel group.
    let alice_upd = alice
        .update_openmls_channel_group(workspace_id.clone(), channel_id.clone())
        .unwrap();
    let bob_upd = bob
        .update_openmls_channel_group(workspace_id.clone(), channel_id.clone())
        .unwrap();
    assert_eq!(alice_upd.epoch, 2);
    assert_eq!(bob_upd.epoch, 2);

    sync_events(&alice, &bob, &workspace_id);
    sync_events(&bob, &alice, &workspace_id);

    let bob_resolved = bob
        .apply_openmls_channel_group_commits(workspace_id.clone(), channel_id.clone(), None)
        .unwrap();
    sync_events(&bob, &alice, &workspace_id);
    let alice_resolved = alice
        .apply_openmls_channel_group_commits(workspace_id.clone(), channel_id.clone(), None)
        .unwrap();
    assert_eq!(alice_resolved.epoch, bob_resolved.epoch);
    assert_eq!(
        chaft_mls::export_group_content_key(&openmls_channel_group_file(
            &alice,
            &workspace_id,
            &channel_id
        ))
        .unwrap(),
        chaft_mls::export_group_content_key(&openmls_channel_group_file(
            &bob,
            &workspace_id,
            &channel_id
        ))
        .unwrap()
    );

    // After DMLS resolution, Bob can be cleanly removed without fork deadlock!
    let removed = alice
        .remove_channel_member_with_openmls(
            workspace_id.clone(),
            channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    assert!(removed.openmls_event_id.is_some());
    sync_events(&alice, &bob, &workspace_id);
    let bob_after_remove = bob
        .apply_openmls_channel_group_commits(workspace_id, channel_id, None)
        .unwrap();
    assert!(bob_after_remove.self_removed);
}

#[test]
fn sec_r05_compromise_ledger_ignores_forged_high_hlc_timestamp() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("SEC-R05 Compromise HLC", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();

    let sent = runtime
        .send_message(workspace_id.clone(), channel_id, "seed")
        .unwrap();
    let base_event = runtime
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let store = EventStore::open(&runtime.paths().event_store).unwrap();

    // Inject first local invalid-signature signal claiming physical_ms = i64::MAX.
    let mut future_event = base_event.event.clone();
    future_event.timestamp.physical_ms = i64::MAX;
    future_event.timestamp.logical = u32::MAX;
    future_event.body = EventBody::MessageCreated {
        message_id: MessageId::new(),
        markdown: "forged future hlc".to_owned(),
        attachments: Vec::new(),
    };
    let mut future_sig = base_event.signature.clone();
    future_sig[0] ^= 0xAA;
    let forged_future = SignedEvent::from_author_signature(
        future_event,
        base_event.author_public_key.clone(),
        future_sig,
    );
    store.append_event(&forged_future).unwrap();

    let first_resp = runtime
        .respond_to_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(first_resp.rotated_local_secret_state);
    assert_eq!(first_resp.responded_signal_count, 1);

    // Inject a second local invalid-signature signal with normal earlier HLC timestamp.
    let mut normal_event = base_event.event.clone();
    normal_event.timestamp.physical_ms += 500;
    normal_event.body = EventBody::MessageCreated {
        message_id: MessageId::new(),
        markdown: "later normal compromise signal".to_owned(),
        attachments: Vec::new(),
    };
    let mut normal_sig = base_event.signature.clone();
    normal_sig[1] ^= 0xBB;
    let second_signal = SignedEvent::from_author_signature(
        normal_event,
        base_event.author_public_key,
        normal_sig,
    );
    store.append_event(&second_signal).unwrap();

    let second_resp = runtime
        .respond_to_workspace_compromise_signals(workspace_id)
        .unwrap();
    assert!(
        second_resp.rotated_local_secret_state,
        "forged i64::MAX HLC must not suppress later newly appended compromise signals"
    );
    assert_eq!(second_resp.responded_signal_count, 1);
    assert_eq!(second_resp.already_handled_signal_count, 1);
}
