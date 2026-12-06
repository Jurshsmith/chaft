use super::*;

#[test]
fn rfc7748_invite_response_key_agreement_is_stable() {
    const ALICE_PRIVATE_KEY: [u8; 32] = [
        0x77, 0x07, 0x6d, 0x0a, 0x73, 0x18, 0xa5, 0x7d, 0x3c, 0x16, 0xc1, 0x72, 0x51, 0xb2, 0x66,
        0x45, 0xdf, 0x4c, 0x2f, 0x87, 0xeb, 0xc0, 0x99, 0x2a, 0xb1, 0x77, 0xfb, 0xa5, 0x1d, 0xb9,
        0x2c, 0x2a,
    ];
    const ALICE_PUBLIC_KEY: [u8; 32] = [
        0x85, 0x20, 0xf0, 0x09, 0x89, 0x30, 0xa7, 0x54, 0x74, 0x8b, 0x7d, 0xdc, 0xb4, 0x3e, 0xf7,
        0x5a, 0x0d, 0xbf, 0x3a, 0x0d, 0x26, 0x38, 0x1a, 0xf4, 0xeb, 0xa4, 0xa9, 0x8e, 0xaa, 0x9b,
        0x4e, 0x6a,
    ];
    const BOB_PRIVATE_KEY: [u8; 32] = [
        0x5d, 0xab, 0x08, 0x7e, 0x62, 0x4a, 0x8a, 0x4b, 0x79, 0xe1, 0x7f, 0x8b, 0x83, 0x80, 0x0e,
        0xe6, 0x6f, 0x3b, 0xb1, 0x29, 0x26, 0x18, 0xb6, 0xfd, 0x1c, 0x2f, 0x8b, 0x27, 0xff, 0x88,
        0xe0, 0xeb,
    ];
    const BOB_PUBLIC_KEY: [u8; 32] = [
        0xde, 0x9e, 0xdb, 0x7d, 0x7b, 0x7d, 0xc1, 0xb4, 0xd3, 0x5b, 0x61, 0xc2, 0xec, 0xe4, 0x35,
        0x37, 0x3f, 0x83, 0x43, 0xc8, 0x5b, 0x78, 0x67, 0x4d, 0xad, 0xfc, 0x7e, 0x14, 0x6f, 0x88,
        0x2b, 0x4f,
    ];
    const SHARED_SECRET: [u8; 32] = [
        0x4a, 0x5d, 0x9d, 0x5b, 0xa4, 0xce, 0x2d, 0xe1, 0x72, 0x8e, 0x3b, 0xf4, 0x80, 0x35, 0x0f,
        0x25, 0xe0, 0x7e, 0x21, 0xc9, 0x47, 0xd1, 0x9e, 0x33, 0x76, 0xf0, 0x9b, 0x3c, 0x1e, 0x16,
        0x17, 0x42,
    ];

    fn assert_zeroize_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    assert_zeroize_on_drop::<StaticSecret>();
    assert_zeroize_on_drop::<x25519_dalek::SharedSecret>();

    let alice_secret = StaticSecret::from(ALICE_PRIVATE_KEY);
    let bob_secret = StaticSecret::from(BOB_PRIVATE_KEY);
    let alice_public = X25519PublicKey::from(&alice_secret);
    let bob_public = X25519PublicKey::from(&bob_secret);

    assert_eq!(alice_secret.to_bytes(), ALICE_PRIVATE_KEY);
    assert_eq!(bob_secret.to_bytes(), BOB_PRIVATE_KEY);
    assert_eq!(alice_public.to_bytes(), ALICE_PUBLIC_KEY);
    assert_eq!(bob_public.to_bytes(), BOB_PUBLIC_KEY);

    let alice_shared = alice_secret.diffie_hellman(&bob_public);
    let bob_shared = bob_secret.diffie_hellman(&alice_public);
    assert_eq!(alice_shared.as_bytes(), &SHARED_SECRET);
    assert_eq!(bob_shared.as_bytes(), &SHARED_SECRET);
    assert_eq!(
        response_content_key(alice_shared.as_bytes()).as_bytes(),
        response_content_key(bob_shared.as_bytes()).as_bytes()
    );
}

#[test]
fn failed_key_import_keeps_pending_intent_but_history_alone_cannot_finalize_profile() {
    let owner_dir = tempdir().unwrap();
    let joiner_dir = tempdir().unwrap();
    let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();
    let created = owner
        .create_workspace("Failed key import", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = owner
        .create_workspace_invite(
            workspace_id.clone(),
            "Failed key import".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let expires_at = invite.artifact.expires_at.clone();
    let claim = joiner
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Pending Joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let retained_claim = claim.clone();
    owner.claim_workspace_invite(claim).unwrap();
    for event in owner.workspace_write_context(&workspace_id).unwrap().events {
        joiner.store.append_event(&event).unwrap();
    }

    let invalid_response = owner
        .seal_workspace_invite_response(
            &retained_claim,
            WorkspaceRole::Member,
            &expires_at,
            WorkspaceKeyExport {
                schema_version: crate::CONTENT_KEY_EXPORT_SCHEMA_VERSION,
                workspace_id: workspace_id.0.clone(),
                epoch: 1,
                key_id: "invalid-key-id".to_owned(),
                exporter_device_id: owner.identity.device_id().0.clone(),
                aes_256_gcm_siv_key: vec![0; 32],
                previous_keys: Vec::new(),
            },
            None,
        )
        .unwrap();
    assert!(matches!(
        joiner.import_workspace_invite_response(invalid_response),
        Err(RuntimeError::InvalidWorkspaceKey)
    ));

    let receipt = joiner
        .workspace_invite_claim_receipt(
            &retained_claim.payload.invite_id,
            &retained_claim.payload.request_id,
        )
        .unwrap();
    assert!(receipt.profile_pending);
    assert!(!receipt.profile_finalized);
    assert!(
        joiner
            .workspace_invite_profile_finalization_path(
                &workspace_id.0,
                &retained_claim.payload.invite_id,
                &retained_claim.payload.request_id,
            )
            .is_file()
    );
    assert!(joiner.load_workspace_key(&workspace_id).unwrap().is_none());
    assert!(
        joiner
            .finalize_pending_workspace_invite_profile(&workspace_id)
            .unwrap()
            .is_empty()
    );
    let snapshot = joiner.workspace_snapshot(workspace_id).unwrap();
    assert!(snapshot.profiles.is_empty());
    assert!(snapshot.person_profiles.is_empty());
    assert!(snapshot.person_device_links.is_empty());
}

#[test]
fn pending_invite_profile_repairs_blank_existing_device_and_person_profiles() {
    let owner_dir = tempdir().unwrap();
    let joiner_dir = tempdir().unwrap();
    let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();
    let created = owner.create_workspace("Blank profiles", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = owner
        .create_workspace_invite(
            workspace_id.clone(),
            "Blank profile repair".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claim = joiner
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Canonical Invite Name".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claimed = owner.claim_workspace_invite(claim).unwrap();
    joiner
        .import_workspace_invite_response(claimed.response)
        .unwrap();
    for event in owner.workspace_write_context(&workspace_id).unwrap().events {
        joiner.store.append_event(&event).unwrap();
    }

    let person_id = chaft_types::PersonId::new();
    let avatar_id = "relay-v1:g07:p06:c05";
    joiner
        .update_device_profile_with_avatar(workspace_id.clone(), "Temporary Device Name", avatar_id)
        .unwrap();
    joiner
        .update_person_profile_with_avatar(
            workspace_id.clone(),
            person_id.clone(),
            "Temporary Name",
            avatar_id,
        )
        .unwrap();
    let context = joiner.workspace_write_context(&workspace_id).unwrap();
    let mut blank_device = SignableEvent::new(
        workspace_id.clone(),
        None,
        joiner.identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "   ".to_owned(),
            avatar_id: String::new(),
        },
    );
    blank_device.parents = context.head_event_ids;
    let blank_device = joiner
        .sign_authorize_and_append_with_history(blank_device, &context.events)
        .unwrap();
    let mut history = context.events;
    history.push(blank_device.clone());
    let mut blank_person = SignableEvent::new(
        workspace_id.clone(),
        None,
        joiner.identity.device_id().clone(),
        EventBody::PersonProfileUpdated {
            person_id: person_id.clone(),
            display_name: "\t".to_owned(),
            avatar_id: String::new(),
        },
    );
    blank_person.parents = vec![blank_device.event_id];
    joiner
        .sign_authorize_and_append_with_history(blank_person, &history)
        .unwrap();

    let before = joiner.workspace_write_context(&workspace_id).unwrap();
    assert!(
        before
            .state
            .profiles
            .get(joiner.identity.device_id())
            .is_some_and(|profile| profile.display_name.trim().is_empty())
    );
    assert!(
        before
            .state
            .person_profiles
            .get(&person_id)
            .is_some_and(|profile| profile.display_name.trim().is_empty())
    );

    let repaired = joiner
        .finalize_pending_workspace_invite_profile(&workspace_id)
        .unwrap();
    assert_eq!(repaired.len(), 2);
    let after = joiner.workspace_write_context(&workspace_id).unwrap();
    assert_eq!(
        after
            .state
            .profiles
            .get(joiner.identity.device_id())
            .map(|profile| profile.display_name.as_str()),
        Some("Canonical Invite Name")
    );
    assert_eq!(
        after
            .state
            .profiles
            .get(joiner.identity.device_id())
            .map(|profile| profile.avatar_id.as_str()),
        Some(avatar_id)
    );
    assert_eq!(
        after
            .state
            .person_profiles
            .get(&person_id)
            .map(|profile| profile.avatar_id.as_str()),
        Some(avatar_id)
    );
    assert_eq!(
        after
            .state
            .person_profiles
            .get(&person_id)
            .map(|profile| profile.display_name.as_str()),
        Some("Canonical Invite Name")
    );
}

#[test]
fn claimable_invite_grants_membership_only_after_a_signed_claim() {
    let alice_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Claimable", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let invite = alice
        .create_workspace_invite(
            workspace_id.clone(),
            "  Design team  ".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            "history_after_claim".to_owned(),
        )
        .unwrap();
    let before_claim = alice.workspace_write_context(&workspace_id).unwrap();
    assert_eq!(before_claim.state.members.len(), 1);
    let pending = before_claim.state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(pending.status, WorkspaceInviteStatus::Invited);
    assert!(pending.invitee_device_id.0.is_empty());
    assert_eq!(pending.display_name, "Design team");
    assert_eq!(pending.invite_label, "Design team");
    assert_eq!(pending.invitee_display_name, None);
    assert_eq!(invite.artifact.invite_label(), "Design team");
    let artifact_json = serde_json::to_string(&invite.artifact).unwrap();
    let artifact_value = serde_json::from_str::<serde_json::Value>(&artifact_json).unwrap();
    assert_eq!(artifact_value["displayName"], "Design team");
    assert!(artifact_value.get("inviteLabel").is_none());
    assert!(!artifact_json.contains("workspaceKey"));
    assert!(!artifact_json.contains("aes256GcmSivKey"));

    let claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claimed = alice.claim_workspace_invite(claim).unwrap();
    assert_eq!(claimed.invitee_device_id, bob.identity.device_id().0);

    let after_claim = alice.workspace_write_context(&workspace_id).unwrap();
    assert!(
        after_claim
            .state
            .members
            .contains_key(bob.identity.device_id())
    );
    let accepted = after_claim.state.invites.get(&claimed.invite_id).unwrap();
    assert_eq!(accepted.status, WorkspaceInviteStatus::Accepted);
    assert_eq!(accepted.invitee_device_id, *bob.identity.device_id());
    assert_eq!(accepted.display_name, "Design team");
    assert_eq!(accepted.invite_label, "Design team");
    assert_eq!(accepted.invitee_display_name, None);

    let imported = bob
        .import_workspace_invite_response(claimed.response)
        .unwrap();
    assert_eq!(imported.workspace_id, workspace_id.0);
    assert_eq!(imported.importer_device_id, bob.identity.device_id().0);
}

#[test]
fn claimable_invite_is_single_use_and_response_is_device_bound() {
    let alice_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = alice.create_workspace("Single use", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = alice
        .create_workspace_invite(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_eq!(invite.artifact.max_claims, Some(1));
    let bob_claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claimed = alice.claim_workspace_invite(bob_claim).unwrap();
    assert!(matches!(
        charlie.import_workspace_invite_response(claimed.response.clone()),
        Err(RuntimeError::InvalidWorkspaceInviteResponse)
    ));

    let charlie_claim = charlie
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert!(matches!(
        alice.claim_workspace_invite(charlie_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));
    let state = alice.workspace_write_context(&workspace_id).unwrap().state;
    let exhausted = state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(exhausted.max_claims, 1);
    assert_eq!(exhausted.claim_count, 1);
}

#[test]
fn bounded_invite_admits_two_devices_and_replays_an_older_claim() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let dana_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let dana = LocalRuntime::open(dana_dir.path(), None).unwrap();
    let created = admin.create_workspace("Bounded invite", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            "Launch team".to_owned(),
            WorkspaceRole::Member,
            2,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_eq!(invite.artifact.max_claims, Some(2));
    let bob_claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let bob_claimed = admin.claim_workspace_invite(bob_claim.clone()).unwrap();
    let after_bob = admin.workspace_write_context(&workspace_id).unwrap().state;
    let partially_used = after_bob.invites.get(&invite.invite_id).unwrap();
    assert_eq!(partially_used.status, WorkspaceInviteStatus::Invited);
    assert_eq!(partially_used.claim_count, 1);
    assert_eq!(partially_used.max_claims, 2);

    let charlie_claim = charlie
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let charlie_claimed = admin.claim_workspace_invite(charlie_claim).unwrap();
    let dana_claim = dana
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Dana".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert!(matches!(
        admin.claim_workspace_invite(dana_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));

    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    let exhausted = state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(exhausted.status, WorkspaceInviteStatus::Accepted);
    assert_eq!(exhausted.claim_count, 2);
    assert_eq!(state.members.len(), 3);
    assert!(state.members.contains_key(bob.identity.device_id()));
    assert!(state.members.contains_key(charlie.identity.device_id()));
    assert!(!state.members.contains_key(dana.identity.device_id()));
    assert_eq!(bob_claimed.response.payload.role, WorkspaceRole::Member);
    assert_eq!(charlie_claimed.response.payload.role, WorkspaceRole::Member);

    drop(admin);
    let reopened = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob_retry = reopened.claim_workspace_invite(bob_claim).unwrap();
    assert_eq!(bob_retry.claim_event_id, bob_claimed.claim_event_id);
    assert_eq!(bob_retry.member_event_id, bob_claimed.member_event_id);
    assert_eq!(bob_retry.response, bob_claimed.response);
}

#[test]
fn bounded_invite_admits_only_two_of_three_simultaneous_claims() {
    let admin_dir = tempdir().unwrap();
    let invitee_dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitees = invitee_dirs
        .iter()
        .map(|dir| LocalRuntime::open(dir.path(), None).unwrap())
        .collect::<Vec<_>>();
    let created = admin
        .create_workspace("Concurrent claims", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            "Launch team".to_owned(),
            WorkspaceRole::Member,
            2,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claims = invitees
        .iter()
        .enumerate()
        .map(|(index, invitee)| {
            invitee
                .prepare_workspace_invite_claim(
                    invite.artifact.clone(),
                    format!("Invitee {index}"),
                    String::new(),
                    String::new(),
                )
                .unwrap()
        })
        .collect::<Vec<_>>();
    let admin_runtimes = (0..claims.len())
        .map(|_| LocalRuntime::open(admin_dir.path(), None).unwrap())
        .collect::<Vec<_>>();
    let barrier = Arc::new(Barrier::new(claims.len() + 1));
    let handles = admin_runtimes
        .into_iter()
        .zip(claims)
        .map(|(runtime, claim)| {
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                runtime.claim_workspace_invite(claim)
            })
        })
        .collect::<Vec<_>>();

    barrier.wait();
    let results = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 2);
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(
                result,
                Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
            ))
            .count(),
        1
    );
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    let exhausted = state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(exhausted.claim_count, 2);
    assert_eq!(state.members.len(), 3);
    assert_eq!(state.join_requests.len(), 2);
}

#[test]
fn atomic_claim_batch_failure_leaves_no_member_request_or_consumed_claim() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin.create_workspace("Atomic claim", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let connection = rusqlite::Connection::open(&admin.paths().event_store).unwrap();
    connection
        .execute_batch(
            "
            CREATE TRIGGER fail_workspace_invite_claim_insert
            BEFORE INSERT ON events
            WHEN CAST(NEW.event_json AS TEXT) LIKE '%workspace_invite_claimed%'
            BEGIN
                SELECT RAISE(ABORT, 'injected claim append failure');
            END;
            ",
        )
        .unwrap();
    drop(connection);

    assert!(matches!(
        admin.claim_workspace_invite(claim),
        Err(RuntimeError::Store(StoreError::Sqlite(_)))
    ));
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    assert_eq!(state.members.len(), 1);
    assert!(state.join_requests.is_empty());
    let open = state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(open.claim_count, 0);
    assert_eq!(open.status, WorkspaceInviteStatus::Invited);
}

#[test]
fn accepted_claim_replay_survives_later_revocation_and_expiry() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Replay recovery", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let revoked_invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            "Revoked later".to_owned(),
            WorkspaceRole::Member,
            2,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let bob_claim = bob
        .prepare_workspace_invite_claim(
            revoked_invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let bob_first = admin.claim_workspace_invite(bob_claim.clone()).unwrap();
    admin
        .resolve_workspace_invite(
            workspace_id.clone(),
            revoked_invite.invite_id,
            chaft_types::WorkspaceInviteResolution::Revoked,
        )
        .unwrap();
    let bob_retry = admin.claim_workspace_invite(bob_claim).unwrap();
    assert_eq!(bob_retry.member_event_id, bob_first.member_event_id);
    assert_eq!(bob_retry.claim_event_id, bob_first.claim_event_id);
    assert_eq!(bob_retry.response, bob_first.response);

    let expires_at = (OffsetDateTime::now_utc() + time::Duration::seconds(1))
        .format(&Rfc3339)
        .unwrap();
    let expiring_invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id,
            "Expires later".to_owned(),
            WorkspaceRole::Member,
            2,
            expires_at,
            String::new(),
            String::new(),
        )
        .unwrap();
    let charlie_claim = charlie
        .prepare_workspace_invite_claim(
            expiring_invite.artifact,
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let charlie_first = admin.claim_workspace_invite(charlie_claim.clone()).unwrap();
    thread::sleep(StdDuration::from_millis(1_100));
    let charlie_retry = admin.claim_workspace_invite(charlie_claim).unwrap();
    assert_eq!(charlie_retry.member_event_id, charlie_first.member_event_id);
    assert_eq!(charlie_retry.claim_event_id, charlie_first.claim_event_id);
    assert_eq!(charlie_retry.response, charlie_first.response);
}

#[test]
fn legacy_artifact_without_max_claims_keeps_one_use_signing_semantics() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = admin.create_workspace("Legacy invite", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id,
            String::new(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let mut legacy_artifact = invite.artifact;
    legacy_artifact.max_claims = None;
    legacy_artifact.inviter_signature = encode_hex(
        &admin
            .identity
            .sign_bytes(&workspace_invite_artifact_signing_bytes(&legacy_artifact).unwrap()),
    );
    let legacy_signing_bytes = workspace_invite_artifact_signing_bytes(&legacy_artifact).unwrap();
    let legacy_json = serde_json::to_string(&legacy_artifact).unwrap();
    assert!(!legacy_json.contains("maxClaims"));
    let round_tripped = serde_json::from_str::<WorkspaceInviteArtifact>(&legacy_json).unwrap();
    assert_eq!(round_tripped.max_claims, None);
    assert_eq!(
        workspace_invite_artifact_signing_bytes(&round_tripped).unwrap(),
        legacy_signing_bytes
    );

    let bob_claim = bob
        .prepare_workspace_invite_claim(
            round_tripped.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    admin.claim_workspace_invite(bob_claim).unwrap();
    let charlie_claim = charlie
        .prepare_workspace_invite_claim(
            round_tripped,
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert!(matches!(
        admin.claim_workspace_invite(charlie_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));
}

#[test]
fn frozen_pre_label_signed_artifact_still_deserializes_and_validates() {
    let artifact =
        serde_json::from_str::<WorkspaceInviteArtifact>(FROZEN_PRE_LABEL_INVITE_ARTIFACT_JSON)
            .unwrap();

    assert_eq!(artifact.display_name, "Design team");
    assert_eq!(artifact.invite_label(), "Design team");
    assert_eq!(artifact.max_claims, None);
    assert!(FROZEN_PRE_LABEL_INVITE_ARTIFACT_JSON.contains("\"displayName\""));
    assert!(!FROZEN_PRE_LABEL_INVITE_ARTIFACT_JSON.contains("inviteLabel"));
    assert_eq!(
        serde_json::to_string(&artifact).unwrap(),
        FROZEN_PRE_LABEL_INVITE_ARTIFACT_JSON
    );
    validate_invite_artifact(&artifact).unwrap();

    let mut tampered = artifact;
    tampered.display_name = "Different label".to_owned();
    assert!(matches!(
        validate_invite_artifact(&tampered),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
}

#[test]
fn signed_invite_artifact_rejects_an_oversized_invite_label() {
    let admin_dir = tempdir().unwrap();
    let joiner_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Oversized invite label", "general")
        .unwrap();
    let mut artifact = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            String::new(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    artifact.display_name = "x".repeat(WORKSPACE_INVITE_LABEL_MAX_BYTES + 1);
    artifact.inviter_signature = encode_hex(
        &admin
            .identity
            .sign_bytes(&workspace_invite_artifact_signing_bytes(&artifact).unwrap()),
    );

    let error = joiner
        .prepare_workspace_invite_claim(artifact, "Joiner".to_owned(), String::new(), String::new())
        .unwrap_err();
    assert!(matches!(
        error,
        RuntimeError::MetadataFieldTooLarge {
            field: "invite label",
            ..
        }
    ));
}

#[test]
fn bounded_invite_rejects_device_and_request_id_collisions() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Claim collisions", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            2,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let first_bob_claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let second_bob_claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let used_request_id = first_bob_claim.payload.request_id.clone();
    admin.claim_workspace_invite(first_bob_claim).unwrap();
    assert!(matches!(
        admin.claim_workspace_invite(second_bob_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));

    let capability = InvitationCapability::from_secret_bytes(
        decode_hex_32(&invite.artifact.capability_secret).unwrap(),
    );
    let mut colliding_charlie_claim = charlie
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    colliding_charlie_claim.payload.request_id = used_request_id;
    let signing_bytes = serde_json::to_vec(&colliding_charlie_claim.payload).unwrap();
    colliding_charlie_claim.device_signature =
        encode_hex(&charlie.identity.sign_bytes(&signing_bytes));
    colliding_charlie_claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));
    assert!(matches!(
        admin.claim_workspace_invite(colliding_charlie_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));

    let valid_charlie_claim = charlie
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    admin.claim_workspace_invite(valid_charlie_claim).unwrap();
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    let exhausted = state.invites.get(&invite.invite_id).unwrap();
    assert_eq!(exhausted.claim_count, 2);
    assert_eq!(state.members.len(), 3);
}

#[test]
fn partially_used_bounded_invite_cannot_be_claimed_after_revocation() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = admin.create_workspace("Revoked invite", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            2,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let bob_claim = bob
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let charlie_claim = charlie
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Charlie".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    admin.claim_workspace_invite(bob_claim).unwrap();
    admin
        .resolve_workspace_invite(
            workspace_id.clone(),
            invite.invite_id.clone(),
            chaft_types::WorkspaceInviteResolution::Revoked,
        )
        .unwrap();

    assert!(matches!(
        admin.claim_workspace_invite(charlie_claim),
        Err(RuntimeError::WorkspaceInviteNotClaimable { .. })
    ));
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    assert_eq!(state.invites.get(&invite.invite_id).unwrap().claim_count, 1);
    assert!(!state.members.contains_key(charlie.identity.device_id()));
}

#[test]
fn workspace_invite_claim_limit_accepts_100_rejects_101_and_defaults_to_one() {
    assert_eq!(WORKSPACE_INVITE_MAX_CLAIMS, 100);

    let admin_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let created = admin.create_workspace("Invite limits", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let defaulted = admin
        .create_workspace_invite(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_eq!(defaulted.artifact.max_claims, Some(1));

    let maximum = admin
        .create_workspace_invite_with_max_claims(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            WORKSPACE_INVITE_MAX_CLAIMS,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_eq!(
        maximum.artifact.max_claims,
        Some(WORKSPACE_INVITE_MAX_CLAIMS)
    );

    let excessive = admin.create_workspace_invite_with_max_claims(
        workspace_id.clone(),
        String::new(),
        WorkspaceRole::Member,
        WORKSPACE_INVITE_MAX_CLAIMS + 1,
        String::new(),
        String::new(),
        String::new(),
    );
    assert!(matches!(
        excessive,
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "workspace invite claims",
            actual_bytes,
            max_bytes,
        }) if actual_bytes == (WORKSPACE_INVITE_MAX_CLAIMS + 1) as usize
            && max_bytes == WORKSPACE_INVITE_MAX_CLAIMS as usize
    ));
    let normalized = admin
        .create_workspace_invite_with_max_claims(
            workspace_id,
            String::new(),
            WorkspaceRole::Member,
            0,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_eq!(normalized.artifact.max_claims, Some(1));
}

#[test]
fn preparing_a_retry_does_not_overwrite_the_original_claim_receipt() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin.create_workspace("Retry receipt", "general").unwrap();
    let invite = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let first_claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let retry_claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert_ne!(
        first_claim.payload.request_id,
        retry_claim.payload.request_id
    );

    let claimed = admin.claim_workspace_invite(first_claim).unwrap();
    let imported = invitee
        .import_workspace_invite_response(claimed.response)
        .unwrap();
    assert_eq!(imported.request_id, claimed.request_id);
}

#[test]
fn accepted_claim_retry_returns_the_identical_response_after_reopen() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Stable response", "general")
        .unwrap();
    let invite = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();

    let first = admin.claim_workspace_invite(claim.clone()).unwrap();
    let first_bytes = serde_json::to_vec(&first.response).unwrap();
    let immediate_retry = admin.claim_workspace_invite(claim.clone()).unwrap();
    assert_eq!(immediate_retry.response, first.response);
    assert_eq!(
        serde_json::to_vec(&immediate_retry.response).unwrap(),
        first_bytes
    );

    drop(admin);
    let reopened = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let reopened_retry = reopened.claim_workspace_invite(claim).unwrap();
    assert_eq!(reopened_retry.response, first.response);
    assert_eq!(
        serde_json::to_vec(&reopened_retry.response).unwrap(),
        first_bytes
    );
}

#[test]
fn accepted_claim_without_a_response_receipt_is_stabilized_once() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Recovered response", "general")
        .unwrap();
    let invite = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    admin.claim_workspace_invite(claim.clone()).unwrap();
    let receipt_path = admin.workspace_invite_response_receipt_path(
        &claim.payload.invite_id,
        &claim.payload.request_id,
    );
    std::fs::remove_file(&receipt_path).unwrap();

    let recovered = admin.claim_workspace_invite(claim.clone()).unwrap();
    assert!(receipt_path.is_file());
    drop(admin);

    let reopened = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let retry = reopened.claim_workspace_invite(claim).unwrap();
    assert_eq!(retry.response, recovered.response);
}

#[test]
fn accepted_claim_retry_is_denied_after_removal_even_if_the_device_is_reinvited() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Removed invitee", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claim = invitee
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    admin.claim_workspace_invite(claim.clone()).unwrap();
    let receipt_path = admin.workspace_invite_response_receipt_path(
        &claim.payload.invite_id,
        &claim.payload.request_id,
    );
    std::fs::remove_file(&receipt_path).unwrap();
    admin
        .remove_member(workspace_id.clone(), invitee.identity.device_id().clone())
        .unwrap();

    assert!(matches!(
        admin.claim_workspace_invite(claim.clone()),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));
    admin
        .invite_member(
            workspace_id,
            invitee.identity.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    assert!(matches!(
        admin.claim_workspace_invite(claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));
    assert!(!receipt_path.exists());
}
