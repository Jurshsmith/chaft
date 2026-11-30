use super::*;

#[test]
fn generated_device_key_package_is_valid_openmls_tls() {
    let generated = generate_device_key_package("dev_alice").unwrap();
    let validated = validate_key_package(&generated.key_package).unwrap();

    assert_eq!(generated.protocol, OPENMLS_KEY_PACKAGE_PROTOCOL);
    assert_eq!(generated.ciphersuite, DEFAULT_OPENMLS_CIPHERSUITE);
    assert_eq!(generated.identity, "dev_alice");
    assert_eq!(generated.key_package_ref, validated.key_package_ref);
    assert_eq!(validated.identity, "dev_alice");
    assert_eq!(validated.byte_len, generated.key_package.len());
    assert!(!generated.private_bundle.is_empty());
    assert!(generated.key_package.len() <= OPENMLS_KEY_PACKAGE_MAX_BYTES);
    assert!(generated.private_bundle.len() <= OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES);
}

#[test]
fn persisted_private_bundle_matches_public_key_package() {
    let generated = generate_device_key_package("dev_bob").unwrap();
    let validated = validate_private_key_package_bundle(&generated.private_bundle).unwrap();

    assert_eq!(validated.identity, "dev_bob");
    assert_eq!(validated.key_package_ref, generated.key_package_ref);
}

#[test]
fn created_workspace_group_persists_loadable_private_state() {
    let created = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let validated = validate_private_workspace_group_state(&created.private_group_state).unwrap();

    assert_eq!(created.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(created.ciphersuite, DEFAULT_OPENMLS_CIPHERSUITE);
    assert_eq!(created.identity, "dev_alice");
    assert_eq!(created.epoch, 0);
    assert_eq!(created.member_count, 1);
    assert_eq!(validated.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(validated.group_id, created.group_id);
    assert_eq!(validated.identity, "dev_alice");
    assert_eq!(validated.member_count, 1);
    assert!(validated.storage_entry_count > 0);
    assert!(created.private_group_state.len() <= OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES);
}

#[test]
fn oversized_openmls_payloads_are_rejected_before_parsing() {
    assert_payload_too_large(
        validate_key_package(&vec![0; OPENMLS_KEY_PACKAGE_MAX_BYTES + 1]).unwrap_err(),
        "key package",
        OPENMLS_KEY_PACKAGE_MAX_BYTES + 1,
        OPENMLS_KEY_PACKAGE_MAX_BYTES,
    );
    assert_payload_too_large(
        validate_private_key_package_bundle(&vec![
            0;
            OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES + 1
        ])
        .unwrap_err(),
        "private key package bundle",
        OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES,
    );
    assert_payload_too_large(
        validate_private_workspace_group_state(&vec![0; OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1])
            .unwrap_err(),
        "private group state",
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    );

    let generated = generate_device_key_package("dev_limit").unwrap();
    let group = create_workspace_group("dev_limit", "wrk_limit").unwrap();

    assert_payload_too_large(
        add_member_to_workspace_group(
            &group.private_group_state,
            &vec![0; OPENMLS_KEY_PACKAGE_MAX_BYTES + 1],
        )
        .unwrap_err(),
        "key package",
        OPENMLS_KEY_PACKAGE_MAX_BYTES + 1,
        OPENMLS_KEY_PACKAGE_MAX_BYTES,
    );
    assert_payload_too_large(
        join_workspace_group_from_welcome(
            &generated.private_bundle,
            &vec![0; OPENMLS_WELCOME_MAX_BYTES + 1],
            &[],
        )
        .unwrap_err(),
        "welcome",
        OPENMLS_WELCOME_MAX_BYTES + 1,
        OPENMLS_WELCOME_MAX_BYTES,
    );
    assert_payload_too_large(
        join_workspace_group_from_welcome(
            &generated.private_bundle,
            &[],
            &vec![0; OPENMLS_RATCHET_TREE_MAX_BYTES + 1],
        )
        .unwrap_err(),
        "ratchet tree",
        OPENMLS_RATCHET_TREE_MAX_BYTES + 1,
        OPENMLS_RATCHET_TREE_MAX_BYTES,
    );
    assert_payload_too_large(
        apply_group_commit(
            &group.private_group_state,
            &vec![0; OPENMLS_COMMIT_MAX_BYTES + 1],
        )
        .unwrap_err(),
        "commit",
        OPENMLS_COMMIT_MAX_BYTES + 1,
        OPENMLS_COMMIT_MAX_BYTES,
    );
}

#[test]
fn group_state_operations_reject_oversized_private_state_before_parsing() {
    let oversized = vec![0; OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1];

    assert_payload_too_large(
        add_member_to_workspace_group(&oversized, &[]).unwrap_err(),
        "private group state",
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    );
    assert_payload_too_large(
        update_own_leaf_in_group(&oversized).unwrap_err(),
        "private group state",
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    );
    assert_payload_too_large(
        apply_group_commit(&oversized, &[]).unwrap_err(),
        "private group state",
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    );
    assert_payload_too_large(
        export_group_content_key(&oversized).unwrap_err(),
        "private group state",
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES + 1,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    );
}

#[test]
fn workspace_group_add_member_welcome_can_be_joined() {
    let alice_group = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let alice_validated =
        validate_private_workspace_group_state(&added.updated_private_group_state).unwrap();

    assert_eq!(added.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(added.epoch, 1);
    assert_eq!(added.member_count, 2);
    assert_eq!(added.invitee_identity, "dev_bob");
    assert_eq!(added.invitee_key_package_ref, bob_package.key_package_ref);
    assert_eq!(alice_validated.group_id, alice_group.group_id);
    assert_eq!(alice_validated.epoch, 1);
    assert_eq!(alice_validated.member_count, 2);
    assert!(!added.commit.is_empty());
    assert!(!added.welcome.is_empty());
    assert!(!added.ratchet_tree.is_empty());
    assert_group_artifacts_within_limits(&added.commit, Some(&added.welcome), &added.ratchet_tree);

    let joined = join_workspace_group_from_welcome(
        &bob_package.private_bundle,
        &added.welcome,
        &added.ratchet_tree,
    )
    .unwrap();
    let bob_validated =
        validate_private_workspace_group_state(&joined.private_group_state).unwrap();

    assert_eq!(joined.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
    assert_eq!(joined.identity, "dev_bob");
    assert_eq!(joined.group_id, added.group_id);
    assert_eq!(joined.epoch, 1);
    assert_eq!(joined.member_count, 2);
    assert_eq!(bob_validated.identity, "dev_bob");
    assert_eq!(bob_validated.member_count, 2);
}

#[test]
fn workspace_content_key_export_matches_after_member_join() {
    let alice_group = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let joined = join_workspace_group_from_welcome(
        &bob_package.private_bundle,
        &added.welcome,
        &added.ratchet_tree,
    )
    .unwrap();

    let alice_key = export_workspace_content_key(&added.updated_private_group_state).unwrap();
    let bob_key = export_workspace_content_key(&joined.private_group_state).unwrap();

    assert_eq!(alice_key.protocol, OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL);
    assert_eq!(alice_key.group_id, added.group_id);
    assert_eq!(alice_key.epoch, 1);
    assert_eq!(
        alice_key.key_id,
        workspace_content_key_id(&added.group_id, 1)
    );
    assert_eq!(
        alice_key.content_key.len(),
        OPENMLS_WORKSPACE_CONTENT_KEY_LEN
    );
    assert_eq!(alice_key, bob_key);
}

#[test]
fn channel_group_content_key_export_matches_after_member_join() {
    let alice_group = create_channel_group("dev_alice", "wrk_alpha", "chn_private").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let joined = join_channel_group_from_welcome(
        &bob_package.private_bundle,
        &added.welcome,
        &added.ratchet_tree,
    )
    .unwrap();

    let alice_key = export_group_content_key(&added.updated_private_group_state).unwrap();
    let bob_key = export_group_content_key(&joined.private_group_state).unwrap();

    assert_eq!(alice_group.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);
    assert_eq!(added.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);
    assert_eq!(joined.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);
    assert_eq!(alice_key.protocol, OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL);
    assert_eq!(alice_key.group_id, added.group_id);
    assert_eq!(alice_key.epoch, 1);
    assert_eq!(alice_key.key_id, channel_content_key_id(&added.group_id, 1));
    assert_eq!(
        alice_key.content_key.len(),
        OPENMLS_WORKSPACE_CONTENT_KEY_LEN
    );
    assert_eq!(alice_key, bob_key);
}

#[test]
fn group_content_key_export_matches_after_self_update_commit_is_applied() {
    let alice_group = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let bob_joined = join_workspace_group_from_welcome(
        &bob_package.private_bundle,
        &added.welcome,
        &added.ratchet_tree,
    )
    .unwrap();
    let epoch_one_key = export_workspace_content_key(&added.updated_private_group_state).unwrap();

    let alice_updated = update_own_leaf_in_group(&added.updated_private_group_state).unwrap();
    let bob_applied =
        apply_group_commit(&bob_joined.private_group_state, &alice_updated.commit).unwrap();
    let alice_key =
        export_workspace_content_key(&alice_updated.updated_private_group_state).unwrap();
    let bob_key = export_workspace_content_key(&bob_applied.updated_private_group_state).unwrap();
    let alice_epoch_one_key = export_group_content_key_for_key_id(
        &alice_updated.updated_private_group_state,
        &epoch_one_key.key_id,
    )
    .unwrap();
    let bob_epoch_one_key = export_group_content_key_for_key_id(
        &bob_applied.updated_private_group_state,
        &epoch_one_key.key_id,
    )
    .unwrap();

    assert_eq!(alice_updated.epoch, 2);
    assert_eq!(bob_applied.epoch, 2);
    assert!(!alice_updated.commit.is_empty());
    assert!(!alice_updated.ratchet_tree.is_empty());
    assert_group_artifacts_within_limits(&alice_updated.commit, None, &alice_updated.ratchet_tree);
    assert_eq!(alice_key, bob_key);
    assert_eq!(alice_epoch_one_key, Some(epoch_one_key.clone()));
    assert_eq!(bob_epoch_one_key, Some(epoch_one_key));
}

#[test]
fn existing_member_applies_add_commit_for_later_invitee() {
    let alice_group = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let bob_added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let bob_joined = join_workspace_group_from_welcome(
        &bob_package.private_bundle,
        &bob_added.welcome,
        &bob_added.ratchet_tree,
    )
    .unwrap();
    let charlie_package = generate_device_key_package("dev_charlie").unwrap();

    let charlie_added = add_member_to_workspace_group(
        &bob_added.updated_private_group_state,
        &charlie_package.key_package,
    )
    .unwrap();
    let charlie_joined = join_workspace_group_from_welcome(
        &charlie_package.private_bundle,
        &charlie_added.welcome,
        &charlie_added.ratchet_tree,
    )
    .unwrap();
    let epoch_one_key = export_workspace_content_key(&bob_joined.private_group_state).unwrap();
    let bob_applied =
        apply_group_commit(&bob_joined.private_group_state, &charlie_added.commit).unwrap();

    let alice_key =
        export_workspace_content_key(&charlie_added.updated_private_group_state).unwrap();
    let bob_key = export_workspace_content_key(&bob_applied.updated_private_group_state).unwrap();
    let charlie_key = export_workspace_content_key(&charlie_joined.private_group_state).unwrap();
    let alice_epoch_one_key = export_group_content_key_for_key_id(
        &charlie_added.updated_private_group_state,
        &epoch_one_key.key_id,
    )
    .unwrap();
    let bob_epoch_one_key = export_group_content_key_for_key_id(
        &bob_applied.updated_private_group_state,
        &epoch_one_key.key_id,
    )
    .unwrap();
    let charlie_epoch_one_key = export_group_content_key_for_key_id(
        &charlie_joined.private_group_state,
        &epoch_one_key.key_id,
    )
    .unwrap();

    assert_eq!(charlie_added.epoch, 2);
    assert_eq!(bob_applied.epoch, 2);
    assert_eq!(bob_applied.member_count, 3);
    assert_eq!(alice_key, bob_key);
    assert_eq!(alice_key, charlie_key);
    assert_eq!(alice_epoch_one_key, Some(epoch_one_key.clone()));
    assert_eq!(bob_epoch_one_key, Some(epoch_one_key));
    assert_eq!(charlie_epoch_one_key, None);
}

#[test]
fn surviving_member_applies_remove_commit_and_keeps_prior_epoch_readable() {
    let alice_group = create_workspace_group("dev_alice", "wrk_alpha").unwrap();
    let bob_package = generate_device_key_package("dev_bob").unwrap();
    let bob_added =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_package.key_package)
            .unwrap();
    let bob_joined = join_workspace_group_from_welcome(
        &bob_package.private_bundle,
        &bob_added.welcome,
        &bob_added.ratchet_tree,
    )
    .unwrap();
    let charlie_package = generate_device_key_package("dev_charlie").unwrap();
    let charlie_added = add_member_to_workspace_group(
        &bob_added.updated_private_group_state,
        &charlie_package.key_package,
    )
    .unwrap();
    let bob_at_epoch_two =
        apply_group_commit(&bob_joined.private_group_state, &charlie_added.commit).unwrap();
    let charlie_joined = join_workspace_group_from_welcome(
        &charlie_package.private_bundle,
        &charlie_added.welcome,
        &charlie_added.ratchet_tree,
    )
    .unwrap();
    let epoch_two_key =
        export_workspace_content_key(&charlie_added.updated_private_group_state).unwrap();

    let bob_removed =
        remove_member_from_group(&charlie_added.updated_private_group_state, "dev_bob").unwrap();
    let charlie_applied =
        apply_group_commit(&charlie_joined.private_group_state, &bob_removed.commit).unwrap();
    let bob_applied = apply_group_commit(
        &bob_at_epoch_two.updated_private_group_state,
        &bob_removed.commit,
    )
    .unwrap();
    let alice_key = export_workspace_content_key(&bob_removed.updated_private_group_state).unwrap();
    let charlie_key =
        export_workspace_content_key(&charlie_applied.updated_private_group_state).unwrap();
    let alice_epoch_two_key = export_group_content_key_for_key_id(
        &bob_removed.updated_private_group_state,
        &epoch_two_key.key_id,
    )
    .unwrap();
    let charlie_epoch_two_key = export_group_content_key_for_key_id(
        &charlie_applied.updated_private_group_state,
        &epoch_two_key.key_id,
    )
    .unwrap();

    assert_eq!(bob_removed.removed_identity, "dev_bob");
    assert_eq!(bob_removed.epoch, 3);
    assert_eq!(bob_removed.member_count, 2);
    assert_eq!(charlie_applied.epoch, 3);
    assert_eq!(charlie_applied.member_count, 2);
    assert!(bob_applied.self_removed);
    assert_group_artifacts_within_limits(&bob_removed.commit, None, &bob_removed.ratchet_tree);
    assert_eq!(alice_key, charlie_key);
    assert_eq!(alice_epoch_two_key, Some(epoch_two_key.clone()));
    assert_eq!(charlie_epoch_two_key, Some(epoch_two_key));
}

#[test]
fn tampered_key_package_is_rejected() {
    let mut generated = generate_device_key_package("dev_eve").unwrap();
    let last = generated.key_package.last_mut().unwrap();
    *last ^= 0x80;

    assert!(validate_key_package(&generated.key_package).is_err());
}

#[test]
fn previous_content_key_retention_keeps_up_to_max_and_reports_pruned_count() {
    assert_eq!(MAX_RETAINED_MLS_CONTENT_KEYS, 8_192);
    let created = create_workspace_group("dev_alice", "wrk_retention").unwrap();
    let (mut persisted, _, _) =
        load_persisted_workspace_group(&created.private_group_state).unwrap();
    let group_id = persisted.group_id.clone();

    for epoch in 0..(MAX_RETAINED_MLS_CONTENT_KEYS as u64) {
        let pruned = append_previous_content_key(
            &mut persisted,
            ExportedMlsWorkspaceContentKey {
                protocol: OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL.to_owned(),
                ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
                group_id: group_id.clone(),
                epoch,
                key_id: workspace_content_key_id(&group_id, epoch),
                content_key: vec![0x42; OPENMLS_WORKSPACE_CONTENT_KEY_LEN],
            },
        );
        assert_eq!(pruned, 0);
    }
    assert_eq!(
        persisted.previous_content_keys.len(),
        MAX_RETAINED_MLS_CONTENT_KEYS
    );

    let pruned = append_previous_content_key(
        &mut persisted,
        ExportedMlsWorkspaceContentKey {
            protocol: OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL.to_owned(),
            ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
            group_id: group_id.clone(),
            epoch: MAX_RETAINED_MLS_CONTENT_KEYS as u64,
            key_id: workspace_content_key_id(&group_id, MAX_RETAINED_MLS_CONTENT_KEYS as u64),
            content_key: vec![0x43; OPENMLS_WORKSPACE_CONTENT_KEY_LEN],
        },
    );
    assert_eq!(pruned, 1);
    assert_eq!(
        persisted.previous_content_keys.len(),
        MAX_RETAINED_MLS_CONTENT_KEYS
    );
    assert_eq!(persisted.previous_content_keys[0].epoch, 1);
    assert_eq!(
        persisted.previous_content_keys.last().unwrap().epoch,
        MAX_RETAINED_MLS_CONTENT_KEYS as u64
    );
}

fn assert_payload_too_large(
    error: MlsError,
    expected_label: &'static str,
    expected_actual_bytes: usize,
    expected_max_bytes: usize,
) {
    match error {
        MlsError::PayloadTooLarge {
            label,
            actual_bytes,
            max_bytes,
        } => {
            assert_eq!(label, expected_label);
            assert_eq!(actual_bytes, expected_actual_bytes);
            assert_eq!(max_bytes, expected_max_bytes);
        }
        error => panic!("unexpected error: {error}"),
    }
}

fn assert_group_artifacts_within_limits(
    commit: &[u8],
    welcome: Option<&[u8]>,
    ratchet_tree: &[u8],
) {
    assert!(commit.len() <= OPENMLS_COMMIT_MAX_BYTES);
    if let Some(welcome) = welcome {
        assert!(welcome.len() <= OPENMLS_WELCOME_MAX_BYTES);
    }
    assert!(ratchet_tree.len() <= OPENMLS_RATCHET_TREE_MAX_BYTES);
}
