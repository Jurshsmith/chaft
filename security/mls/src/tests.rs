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

#[test]
fn sec01_apply_group_commit_with_policy_rejects_mismatched_sender_and_proposals() {
    let alice_group = create_workspace_group("dev_alice", "wrk_sec01").unwrap();
    let bob_kp = generate_device_key_package("dev_bob").unwrap();
    let carol_kp = generate_device_key_package("dev_carol").unwrap();

    let added_bob =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_kp.key_package)
            .unwrap();
    let bob_joined = join_workspace_group_from_welcome(
        &bob_kp.private_bundle,
        &added_bob.welcome,
        &added_bob.ratchet_tree,
    )
    .unwrap();

    // Bob generates a legitimate self-update commit, then we validate it with wrong expected sender.
    let bob_update = update_own_leaf_in_group(&bob_joined.private_group_state).unwrap();
    let mismatch_sender = apply_group_commit_with_policy(
        &added_bob.updated_private_group_state,
        &bob_update.commit,
        Some("evt_bob_upd"),
        ExpectedMlsCommitOperation::SelfUpdate {
            expected_sender: "dev_alice",
        },
    )
    .unwrap_err();
    assert!(matches!(mismatch_sender, MlsError::CommitAuthorization(_)));

    // Alice adds Carol; validating as RemoveMember or wrong Add invitee must fail.
    let alice_add_carol = add_member_to_workspace_group(
        &added_bob.updated_private_group_state,
        &carol_kp.key_package,
    )
    .unwrap();
    let mismatch_invitee = apply_group_commit_with_policy(
        &bob_joined.private_group_state,
        &alice_add_carol.commit,
        Some("evt_add_carol"),
        ExpectedMlsCommitOperation::AddMember {
            expected_sender: "dev_alice",
            invitee_identity: "dev_eve",
            invitee_key_package_ref: None,
            authorized_committers: None,
        },
    )
    .unwrap_err();
    assert!(matches!(mismatch_invitee, MlsError::CommitAuthorization(_)));

    let unauthorized_committer = apply_group_commit_with_policy(
        &bob_joined.private_group_state,
        &alice_add_carol.commit,
        Some("evt_add_carol"),
        ExpectedMlsCommitOperation::AddMember {
            expected_sender: "dev_alice",
            invitee_identity: "dev_carol",
            invitee_key_package_ref: Some(&carol_kp.key_package_ref),
            authorized_committers: Some(&["dev_owner_only".to_owned()]),
        },
    )
    .unwrap_err();
    assert!(matches!(
        unauthorized_committer,
        MlsError::CommitAuthorization(_)
    ));

    // Valid matching policy succeeds.
    let ok = apply_group_commit_with_policy(
        &bob_joined.private_group_state,
        &alice_add_carol.commit,
        Some("evt_add_carol"),
        ExpectedMlsCommitOperation::AddMember {
            expected_sender: "dev_alice",
            invitee_identity: "dev_carol",
            invitee_key_package_ref: Some(&carol_kp.key_package_ref),
            authorized_committers: Some(&["dev_alice".to_owned()]),
        },
    )
    .unwrap();
    assert_eq!(ok.epoch, 2);
    assert_eq!(ok.member_count, 3);
}

#[test]
fn sec02_duplicate_identity_is_rejected_and_legacy_duplicates_are_all_removed() {
    let alice_group = create_workspace_group("dev_alice", "wrk_sec02").unwrap();
    let bob_kp1 = generate_device_key_package("dev_bob").unwrap();
    let bob_kp2 = generate_device_key_package("dev_bob").unwrap();

    let added1 =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_kp1.key_package)
            .unwrap();
    let dup_err =
        add_member_to_workspace_group(&added1.updated_private_group_state, &bob_kp2.key_package)
            .unwrap_err();
    assert!(matches!(
        dup_err,
        MlsError::MemberAlreadyInGroup { ref identity } if identity == "dev_bob"
    ));

    // Construct a legacy state containing two leaves for "dev_bob" via direct OpenMLS add_members.
    let (mut persisted, provider, mut group) =
        fork_resolution::load_persisted_workspace_group(&added1.updated_private_group_state)
            .unwrap();
    let kp2 = codec::tls_deserialize_exact::<openmls::prelude::KeyPackageIn>(
        &bob_kp2.key_package,
        "key package",
    )
    .unwrap()
    .validate(
        openmls::prelude::OpenMlsProvider::crypto(&provider),
        openmls::prelude::ProtocolVersion::Mls10,
    )
    .unwrap();
    let (_commit, _welcome, _) = group
        .add_members(
            &provider,
            &persisted.signature_key_pair,
            std::slice::from_ref(&kp2),
        )
        .unwrap();
    group.merge_pending_commit(&provider).unwrap();
    let (legacy_dup_bytes, _) =
        fork_resolution::persist_workspace_group_state(&mut persisted, &provider, &group).unwrap();
    assert_eq!(
        validate_private_workspace_group_state(&legacy_dup_bytes)
            .unwrap()
            .member_count,
        3
    );

    // remove_member_from_group must remove ALL leaves matching "dev_bob".
    let removed = remove_member_from_group(&legacy_dup_bytes, "dev_bob").unwrap();
    assert_eq!(removed.member_count, 1);
    let meta = inspect_group_state_metadata(&removed.updated_private_group_state).unwrap();
    assert_eq!(meta.member_identities, vec!["dev_alice".to_owned()]);
}

#[test]
fn sec03_dmls_concurrent_commit_fork_resolution_and_branch_key_retention() {
    let alice_group = create_workspace_group("dev_alice", "wrk_sec03").unwrap();
    let bob_kp = generate_device_key_package("dev_bob").unwrap();
    let carol_kp = generate_device_key_package("dev_carol").unwrap();
    let dave_kp = generate_device_key_package("dev_dave").unwrap();

    let added_bob =
        add_member_to_workspace_group(&alice_group.private_group_state, &bob_kp.key_package)
            .unwrap();
    let alice_e1 = bind_commit_event_id(&added_bob.updated_private_group_state, "evt_1").unwrap();
    let bob_e1 = bind_commit_event_id(
        &join_workspace_group_from_welcome(
            &bob_kp.private_bundle,
            &added_bob.welcome,
            &added_bob.ratchet_tree,
        )
        .unwrap()
        .private_group_state,
        "evt_1",
    )
    .unwrap();

    // Concurrent commits at epoch 2: Alice adds Carol (evt_2_a), Bob self-updates (evt_2_b).
    let alice_add_carol = add_member_to_workspace_group(&alice_e1, &carol_kp.key_package).unwrap();
    let alice_e2 =
        bind_commit_event_id(&alice_add_carol.updated_private_group_state, "evt_2_a").unwrap();
    let bob_update = update_own_leaf_in_group(&bob_e1).unwrap();
    let bob_e2 = bind_commit_event_id(&bob_update.updated_private_group_state, "evt_2_b").unwrap();

    let bob_branch_key_before_rollback =
        export_group_content_key_for_epoch_and_commit(&bob_e2, 2, "evt_2_b")
            .unwrap()
            .unwrap();

    let candidates = [
        ForkCommitCandidate {
            event_id: "evt_2_a",
            epoch: 2,
            precedence_rank: (3, 0, 100, 0),
            commit: &alice_add_carol.commit,
            expected: ExpectedMlsCommitOperation::AddMember {
                expected_sender: "dev_alice",
                invitee_identity: "dev_carol",
                invitee_key_package_ref: Some(&carol_kp.key_package_ref),
                authorized_committers: None,
            },
        },
        ForkCommitCandidate {
            event_id: "evt_2_b",
            epoch: 2,
            precedence_rank: (3, 1, 100, 0),
            commit: &bob_update.commit,
            expected: ExpectedMlsCommitOperation::SelfUpdate {
                expected_sender: "dev_bob",
            },
        },
    ];

    // Bob was on losing branch evt_2_b -> rolls back to epoch 1, applies winner evt_2_a, recovers SelfUpdate.
    let bob_resolved = resolve_concurrent_commits(&bob_e2, &candidates).unwrap();
    assert_eq!(bob_resolved.winner_event_id, "evt_2_a");
    assert!(bob_resolved.rolled_back);
    assert_eq!(bob_resolved.epoch, 2);
    assert_eq!(bob_resolved.member_count, 3);
    assert_eq!(
        bob_resolved.recovered_proposals,
        vec![RecoveredMlsProposal::SelfUpdate {
            sender_identity: "dev_bob".to_owned(),
        }]
    );

    // Losing branch key (2, evt_2_b) is STILL retained alongside winning branch key (2, evt_2_a)!
    let bob_retained_losing_key = export_group_content_key_for_epoch_and_commit(
        &bob_resolved.updated_private_group_state,
        2,
        "evt_2_b",
    )
    .unwrap();
    assert_eq!(
        bob_retained_losing_key,
        Some(bob_branch_key_before_rollback)
    );
    let bob_winning_key = export_group_content_key_for_epoch_and_commit(
        &bob_resolved.updated_private_group_state,
        2,
        "evt_2_a",
    )
    .unwrap()
    .unwrap();
    let alice_winning_key = export_group_content_key_for_epoch_and_commit(&alice_e2, 2, "evt_2_a")
        .unwrap()
        .unwrap();
    assert_eq!(bob_winning_key, alice_winning_key);

    // Bob re-applies his SelfUpdate onto the winning branch (epoch 3), Alice adds Dave after applying.
    let bob_e3_raw = update_own_leaf_in_group(&bob_resolved.updated_private_group_state).unwrap();
    let bob_e3_state =
        bind_commit_event_id(&bob_e3_raw.updated_private_group_state, "evt_3").unwrap();
    let alice_e3 = apply_group_commit_with_policy(
        &alice_e2,
        &bob_e3_raw.commit,
        Some("evt_3"),
        ExpectedMlsCommitOperation::SelfUpdate {
            expected_sender: "dev_bob",
        },
    )
    .unwrap();
    assert_eq!(
        export_workspace_content_key(&bob_e3_state).unwrap(),
        export_workspace_content_key(&alice_e3.updated_private_group_state).unwrap()
    );
    let _ = dave_kp;
}

#[test]
fn sec04_domain_isolation_exact_tls_compact_v2_8192_keys_and_redacted_debug() {
    // 1. Disjoint group IDs prevent "/channel/" collision.
    let ws_collision = create_workspace_group("dev_alice", "wrk/channel/chn").unwrap();
    let ch_collision = create_channel_group("dev_alice", "wrk", "chn").unwrap();
    assert_ne!(ws_collision.group_id, ch_collision.group_id);

    // 2. Cross-protocol Welcome confusion is rejected.
    let bob_kp = generate_device_key_package("dev_bob").unwrap();
    let ch_added =
        add_member_to_workspace_group(&ch_collision.private_group_state, &bob_kp.key_package)
            .unwrap();
    let cross_err = join_workspace_group_from_welcome(
        &bob_kp.private_bundle,
        &ch_added.welcome,
        &ch_added.ratchet_tree,
    )
    .unwrap_err();
    assert!(matches!(cross_err, MlsError::ProtocolGroupMismatch));

    let ws_added =
        add_member_to_workspace_group(&ws_collision.private_group_state, &bob_kp.key_package)
            .unwrap();
    let cross_err2 = join_channel_group_from_welcome(
        &bob_kp.private_bundle,
        &ws_added.welcome,
        &ws_added.ratchet_tree,
    )
    .unwrap_err();
    assert!(matches!(cross_err2, MlsError::ProtocolGroupMismatch));

    // 3. Trailing TLS bytes rejected on KeyPackage, Welcome, RatchetTree, and Commit.
    let mut trailing_kp = bob_kp.key_package.clone();
    trailing_kp.push(0xAA);
    assert!(matches!(
        validate_key_package(&trailing_kp),
        Err(MlsError::TrailingTlsBytes {
            label: "key package",
            trailing_bytes: 1,
        })
    ));

    let mut trailing_welcome = ws_added.welcome.clone();
    trailing_welcome.extend_from_slice(&[1, 2]);
    assert!(matches!(
        join_workspace_group_from_welcome(
            &bob_kp.private_bundle,
            &trailing_welcome,
            &ws_added.ratchet_tree,
        ),
        Err(MlsError::TrailingTlsBytes {
            label: "welcome",
            trailing_bytes: 2,
        })
    ));

    let mut trailing_tree = ws_added.ratchet_tree.clone();
    trailing_tree.push(0xFF);
    assert!(matches!(
        join_workspace_group_from_welcome(
            &bob_kp.private_bundle,
            &ws_added.welcome,
            &trailing_tree,
        ),
        Err(MlsError::TrailingTlsBytes {
            label: "ratchet tree",
            trailing_bytes: 1,
        })
    ));

    let mut trailing_commit = ws_added.commit.clone();
    trailing_commit.push(0x00);
    assert!(matches!(
        apply_group_commit(&ws_collision.private_group_state, &trailing_commit),
        Err(MlsError::TrailingTlsBytes {
            label: "commit",
            trailing_bytes: 1,
        })
    ));

    // 4. Tampered persisted metadata rejected on load.
    let mut tampered_json: serde_json::Value =
        serde_json::from_slice(&ws_collision.private_group_state).unwrap();
    tampered_json["identity"] = serde_json::Value::String("dev_attacker".to_owned());
    let tampered_bytes = serde_json::to_vec(&tampered_json).unwrap();
    assert!(matches!(
        update_own_leaf_in_group(&tampered_bytes),
        Err(MlsError::PersistedWorkspaceGroupMismatch)
    ));

    // 5. All 8,192 compact v2 retained content keys persist well under 4 MiB with 0 pruned!
    let (mut persisted, provider, group) =
        fork_resolution::load_persisted_workspace_group(&ws_collision.private_group_state).unwrap();
    let compact_group_id = persisted.group_id.clone();
    for epoch in 0..(MAX_RETAINED_MLS_CONTENT_KEYS as u64) {
        let commit_evt = format!("evt_{epoch:08x}");
        let _ = fork_resolution::append_previous_content_key_with_commit(
            &mut persisted,
            ExportedMlsWorkspaceContentKey {
                protocol: OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL.to_owned(),
                ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
                group_id: compact_group_id.clone(),
                epoch,
                key_id: types::derived_content_key_id(
                    OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL,
                    &compact_group_id,
                    epoch,
                    Some(&commit_evt),
                ),
                content_key: vec![0x5A; OPENMLS_WORKSPACE_CONTENT_KEY_LEN],
            },
            Some(commit_evt),
        );
    }
    let (compact_bytes, size_pruned) =
        fork_resolution::persist_workspace_group_state(&mut persisted, &provider, &group).unwrap();
    assert_eq!(size_pruned, 0);
    assert!(
        compact_bytes.len() < 1_500_000,
        "got {} bytes",
        compact_bytes.len()
    );
    let loaded_key =
        export_group_content_key_for_epoch_and_commit(&compact_bytes, 0, "evt_00000000").unwrap();
    assert!(loaded_key.is_some());

    // 6. Manual redacted Debug hides private bytes.
    let kp_debug = format!("{bob_kp:?}");
    let grp_debug = format!("{ws_collision:?}");
    let add_debug = format!("{ws_added:?}");
    assert!(kp_debug.contains("[REDACTED]"));
    assert!(grp_debug.contains("[REDACTED]"));
    assert!(add_debug.contains("[REDACTED]"));
    assert!(!kp_debug.contains("signatureKeyPair"));

    // 7. Legacy v1 JSON (hex storage_entries + integer-array contentKey) loads seamlessly and upgrades to v2.
    let v1_key_bytes: Vec<u8> = vec![0x7B; OPENMLS_WORKSPACE_CONTENT_KEY_LEN];
    let v1_group = create_workspace_group("dev_legacy", "wrk_legacy").unwrap();
    let v1_group_e1 = update_own_leaf_in_group(&v1_group.private_group_state).unwrap();
    let (persisted_v2, provider_v2, group_v2) =
        fork_resolution::load_persisted_workspace_group(&v1_group_e1.updated_private_group_state)
            .unwrap();
    let mut v1_json = serde_json::to_value(&persisted_v2).unwrap();
    v1_json["schemaVersion"] = serde_json::json!(1);
    let legacy_entries = provider_v2
        .storage()
        .values
        .read()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            serde_json::json!({
                "key": codec::hex_lower(k),
                "value": codec::hex_lower(v),
            })
        })
        .collect::<Vec<_>>();
    v1_json["storageEntries"] = serde_json::Value::Array(legacy_entries);
    let v1_key_id = workspace_content_key_id(&persisted_v2.group_id, 0);
    v1_json["previousContentKeys"] = serde_json::json!([{
        "protocol": OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL,
        "ciphersuite": DEFAULT_OPENMLS_CIPHERSUITE,
        "groupId": persisted_v2.group_id,
        "epoch": 0,
        "keyId": v1_key_id,
        "contentKey": v1_key_bytes,
    }]);
    let v1_bytes = serde_json::to_vec(&v1_json).unwrap();
    let exported_legacy = export_group_content_key_for_key_id(&v1_bytes, &v1_key_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        exported_legacy.content_key,
        vec![0x7B; OPENMLS_WORKSPACE_CONTENT_KEY_LEN]
    );
    let upgraded = update_own_leaf_in_group(&v1_bytes).unwrap();
    assert_eq!(
        export_group_content_key_for_key_id(&upgraded.updated_private_group_state, &v1_key_id)
            .unwrap()
            .unwrap()
            .content_key,
        vec![0x7B; OPENMLS_WORKSPACE_CONTENT_KEY_LEN]
    );
    let _ = group_v2;
}

#[test]
fn multi_epoch_rollback_prunes_snapshots_and_applied_ids_and_welcome_rejects_dup_identity() {
    let alice = create_workspace_group("dev_alice", "wrk_sec_r01_r04").unwrap();
    let bob_kp1 = generate_device_key_package("dev_bob").unwrap();
    let bob_kp2 = generate_device_key_package("dev_bob").unwrap();
    let carol_kp = generate_device_key_package("dev_carol").unwrap();

    // Advance epoch 0 -> 1 -> 2 -> 3 with bound commit event IDs.
    let s1 =
        add_member_to_workspace_group(&alice.private_group_state, &bob_kp1.key_package).unwrap();
    let e1 = bind_commit_event_id(&s1.updated_private_group_state, "evt_e1").unwrap();
    let s2 = add_member_to_workspace_group(&e1, &carol_kp.key_package).unwrap();
    let e2 = bind_commit_event_id(&s2.updated_private_group_state, "evt_e2").unwrap();
    let s3 = update_own_leaf_in_group(&e2).unwrap();
    let e3 = bind_commit_event_id(&s3.updated_private_group_state, "evt_e3").unwrap();

    // Rolling back across multiple epochs (3 -> 1) must remove ALL dead snapshots >= target
    // and prune ALL applied_commit_event_ids past evt_e1.
    let rolled_back = fork_resolution::rollback_group_to_epoch(&e3, 1).unwrap();
    let meta = inspect_group_state_metadata(&rolled_back).unwrap();
    assert_eq!(meta.epoch, 1);
    assert_eq!(meta.active_commit_event_id.as_deref(), Some("evt_e1"));
    assert_eq!(meta.applied_commit_event_ids, vec!["evt_e1".to_owned()]);
    assert!(meta.branch_snapshot_epochs.iter().all(|&ep| ep < 1));

    // SEC-R13: Welcome from a crafted group with duplicate leaves for "dev_bob" must be rejected.
    let (persisted, provider, mut dup_group) =
        fork_resolution::load_persisted_workspace_group(&s1.updated_private_group_state).unwrap();
    let kp2 = codec::tls_deserialize_exact::<openmls::prelude::KeyPackageIn>(
        &bob_kp2.key_package,
        "key package",
    )
    .unwrap()
    .validate(
        openmls::prelude::OpenMlsProvider::crypto(&provider),
        openmls::prelude::ProtocolVersion::Mls10,
    )
    .unwrap();
    let dave_kp = generate_device_key_package("dev_dave").unwrap();
    let dave_kp_in = codec::tls_deserialize_exact::<openmls::prelude::KeyPackageIn>(
        &dave_kp.key_package,
        "key package",
    )
    .unwrap()
    .validate(
        openmls::prelude::OpenMlsProvider::crypto(&provider),
        openmls::prelude::ProtocolVersion::Mls10,
    )
    .unwrap();
    let (_commit, welcome, _) = dup_group
        .add_members(&provider, &persisted.signature_key_pair, &[kp2, dave_kp_in])
        .unwrap();
    dup_group.merge_pending_commit(&provider).unwrap();
    use openmls::prelude::tls_codec::Serialize as _;
    let welcome_bytes = welcome.tls_serialize_detached().unwrap();
    let tree_bytes = dup_group
        .export_ratchet_tree()
        .tls_serialize_detached()
        .unwrap();
    let err =
        join_workspace_group_from_welcome(&dave_kp.private_bundle, &welcome_bytes, &tree_bytes)
            .unwrap_err();
    assert!(
        matches!(err, MlsError::MemberAlreadyInGroup { ref identity } if identity == "dev_bob")
    );
}
