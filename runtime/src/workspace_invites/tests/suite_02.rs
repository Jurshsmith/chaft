use super::*;

#[test]
fn two_distinct_invites_add_two_devices_to_one_workspace() {
    let admin_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let charlie_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let charlie = LocalRuntime::open(charlie_dir.path(), None).unwrap();
    let created = admin.create_workspace("Three people", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let mut invite_ids = Vec::new();

    for (invitee, display_name) in [(&bob, "Bob"), (&charlie, "Charlie")] {
        let invite = admin
            .create_workspace_invite(
                workspace_id.clone(),
                display_name.to_owned(),
                WorkspaceRole::Member,
                String::new(),
                String::new(),
                "history_after_claim".to_owned(),
            )
            .unwrap();
        invite_ids.push(invite.invite_id.clone());
        let claim = invitee
            .prepare_workspace_invite_claim(
                invite.artifact,
                display_name.to_owned(),
                String::new(),
                String::new(),
            )
            .unwrap();
        let claimed = admin.claim_workspace_invite(claim).unwrap();
        let imported = invitee
            .import_workspace_invite_response(claimed.response)
            .unwrap();
        assert_eq!(imported.workspace_id, workspace_id.0);
        assert_eq!(imported.importer_device_id, invitee.identity.device_id().0);
    }

    assert_ne!(invite_ids[0], invite_ids[1]);
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    assert_eq!(state.members.len(), 3);
    assert!(state.members.contains_key(bob.identity.device_id()));
    assert!(state.members.contains_key(charlie.identity.device_id()));
    for invite_id in invite_ids {
        assert_eq!(
            state.invites.get(&invite_id).unwrap().status,
            WorkspaceInviteStatus::Accepted
        );
    }
}

#[test]
fn claimable_invite_rejects_tampered_admin_routing_metadata() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin.create_workspace("Signed invite", "general").unwrap();
    let mut artifact = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    artifact.inviter_device_id = invitee.identity.device_id().0.clone();

    assert!(matches!(
        invitee.prepare_workspace_invite_claim(
            artifact,
            "Bob".to_owned(),
            String::new(),
            String::new(),
        ),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
}

#[test]
fn claimable_invite_claim_is_bound_to_its_delivery_device() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin.create_workspace("Bound inviter", "general").unwrap();
    let artifact = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    let capability_secret = decode_hex_32(&artifact.capability_secret).unwrap();
    let capability = InvitationCapability::from_secret_bytes(capability_secret);
    let mut claim = invitee
        .prepare_workspace_invite_claim(artifact, "Bob".to_owned(), String::new(), String::new())
        .unwrap();

    claim.payload.delivery_device_id = invitee.identity.device_id().0.clone();
    let signing_bytes = serde_json::to_vec(&claim.payload).unwrap();
    claim.device_signature = encode_hex(&invitee.identity.sign_bytes(&signing_bytes));
    claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));

    assert!(matches!(
        admin.claim_workspace_invite(claim),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
}

#[test]
fn malformed_response_key_does_not_consume_invite_or_add_member() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin
        .create_workspace("Reject malformed response key", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let artifact = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    let invite_id = artifact.invite_id.clone();
    let capability = InvitationCapability::from_secret_bytes(
        decode_hex_32(&artifact.capability_secret).unwrap(),
    );
    let mut claim = invitee
        .prepare_workspace_invite_claim(artifact, "Bob".to_owned(), String::new(), String::new())
        .unwrap();

    claim.payload.response_encryption_public_key = "00".to_owned();
    let signing_bytes = serde_json::to_vec(&claim.payload).unwrap();
    claim.device_signature = encode_hex(&invitee.identity.sign_bytes(&signing_bytes));
    claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));

    assert!(matches!(
        admin.claim_workspace_invite(claim),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
    let state = admin.workspace_write_context(&workspace_id).unwrap().state;
    assert_eq!(state.members.len(), 1);
    assert!(state.join_requests.is_empty());
    assert_eq!(
        state.invites.get(&invite_id).unwrap().status,
        WorkspaceInviteStatus::Invited
    );
}

#[test]
fn claimable_invite_can_only_be_processed_by_its_creating_device() {
    let admin_dir = tempdir().unwrap();
    let invitee_dir = tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let other_admin_identity = admin_dir.path().join("other-admin-identity.json");
    let other_admin = LocalRuntime::open(admin_dir.path(), Some(other_admin_identity)).unwrap();
    let created = admin.create_workspace("Bound creator", "general").unwrap();
    let artifact = admin
        .create_workspace_invite(
            WorkspaceId(created.workspace_id),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    let capability_secret = decode_hex_32(&artifact.capability_secret).unwrap();
    let capability = InvitationCapability::from_secret_bytes(capability_secret);
    let mut claim = invitee
        .prepare_workspace_invite_claim(artifact, "Bob".to_owned(), String::new(), String::new())
        .unwrap();

    claim.payload.delivery_device_id = other_admin.identity.device_id().0.clone();
    let signing_bytes = serde_json::to_vec(&claim.payload).unwrap();
    claim.device_signature = encode_hex(&invitee.identity.sign_bytes(&signing_bytes));
    claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));

    assert!(matches!(
        other_admin.claim_workspace_invite(claim),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
}

#[test]
fn invite_response_rejects_mismatched_sealed_workspace_key_aad() {
    let admin_dir = tempfile::tempdir().unwrap();
    let invitee_dir = tempfile::tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let invitee = LocalRuntime::open(invitee_dir.path(), None).unwrap();
    let created = admin.create_workspace("AAD Binding", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let artifact = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Bob".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap()
        .artifact;
    let claim = invitee
        .prepare_workspace_invite_claim(artifact, "Bob".to_owned(), String::new(), String::new())
        .unwrap();
    let mut response = admin
        .claim_workspace_invite(claim.clone())
        .unwrap()
        .response;

    // Re-seal the same workspace key under a mismatched AAD, then re-sign the payload
    // as the responder to simulate context-binding tampering.
    let recipient_public_key = X25519PublicKey::from(
        decode_hex_32(&claim.payload.response_encryption_public_key).unwrap(),
    );
    let mut rng = UnwrapErr(SysRng);
    let sender_secret = StaticSecret::random_from_rng(&mut rng);
    let sender_public_key = X25519PublicKey::from(&sender_secret);
    let shared = sender_secret.diffie_hellman(&recipient_public_key);
    let key = response_content_key(shared.as_bytes());
    let workspace_key = admin.export_workspace_key(workspace_id).unwrap();
    let forged_aad = response_aad(
        &response.payload.workspace_id,
        &response.payload.invite_id,
        &response.payload.invitee_device_id,
        "req_wrong_context",
    );
    response.payload.sender_ephemeral_public_key = encode_hex(sender_public_key.as_bytes());
    response.payload.sealed_workspace_key = seal_aes_256_gcm_siv(
        format!("invite-response:{}", response.payload.invite_id),
        &key,
        &serde_json::to_vec(&workspace_key).unwrap(),
        &forged_aad,
    )
    .unwrap();
    response.responder_signature = encode_hex(
        &admin
            .identity
            .sign_bytes(&serde_json::to_vec(&response.payload).unwrap()),
    );

    assert!(matches!(
        invitee.import_workspace_invite_response(response),
        Err(RuntimeError::InvalidWorkspaceInviteResponse)
    ));
}
