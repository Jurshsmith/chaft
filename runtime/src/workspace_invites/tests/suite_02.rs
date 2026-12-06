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

#[tokio::test]
async fn sealed_invite_bootstraps_history_from_a_regular_member_with_the_issuer_offline() {
    use chaft_net::{PeerAddress, PeerId};
    use chaft_net_direct::SyncPeerStore;
    use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig};
    use chaft_store::EventStore;
    use chaft_types::ChannelId;

    let issuer_dir = tempdir().unwrap();
    let member_dir = tempdir().unwrap();
    let recipient_dir = tempdir().unwrap();
    let issuer = LocalRuntime::open(issuer_dir.path(), None).unwrap();
    let member = LocalRuntime::open(member_dir.path(), None).unwrap();
    let recipient = LocalRuntime::open(recipient_dir.path(), None).unwrap();
    let created = issuer
        .create_workspace("Shared history", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    issuer
        .invite_member(
            workspace_id.clone(),
            member.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    member
        .import_workspace_key(issuer.export_workspace_key(workspace_id.clone()).unwrap())
        .unwrap();
    issuer
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "History from a regular member",
        )
        .unwrap();

    let config = IrohTransportConfig {
        allow_public_relays: false,
        allow_public_discovery: false,
        allow_direct_tcp_bridge: false,
    };
    let member_store = EventStore::open(&member.paths().event_store).unwrap();
    let server = IrohSyncPeer::bind(SyncPeerStore::new(member_store), config.clone())
        .await
        .unwrap();
    let endpoint = server.endpoint_url();
    let peer = PeerAddress {
        peer_id: PeerId(endpoint.clone()),
        endpoint: endpoint.clone(),
    };
    let transport = IrohTransport::new(config);
    issuer
        .publish_workspace_to_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();

    let expiry = i64::try_from(crate::now_unix_ms()).unwrap() + 120_000;
    member
        .publish_peer_endpoint(
            workspace_id.clone(),
            "member-iroh",
            endpoint.clone(),
            "iroh-direct",
            false,
            Some(expiry),
        )
        .unwrap();
    member
        .publish_peer_endpoint(
            workspace_id.clone(),
            "unreachable-loopback",
            "direct+tcp://127.0.0.1:44944",
            "direct-tcp",
            false,
            Some(expiry),
        )
        .unwrap();
    issuer
        .pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();

    let unavailable_issuer = "direct+tcp://192.0.2.12:44944";
    let invite = issuer
        .create_workspace_invite(
            workspace_id.clone(),
            "Recipient".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            unavailable_issuer.to_owned(),
            "history_after_claim".to_owned(),
        )
        .unwrap();
    let claim = recipient
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Recipient".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let response = issuer.claim_workspace_invite(claim).unwrap().response;
    assert_eq!(response.payload.peer_endpoint, unavailable_issuer);
    let wire = serde_json::to_string(&response).unwrap();
    assert!(!wire.contains("bootstrapRoutes"));
    assert!(!wire.contains(&endpoint));

    let sender_key = X25519PublicKey::from(
        decode_hex_32(&response.payload.sender_ephemeral_public_key).unwrap(),
    );
    let shared = recipient
        .invite_response_secret()
        .diffie_hellman(&sender_key);
    let decrypted = zeroize::Zeroizing::new(
        open_aes_256_gcm_siv_with_aad(
            &response_content_key(shared.as_bytes()),
            &response.payload.sealed_workspace_key,
            &response_aad(
                &response.payload.workspace_id,
                &response.payload.invite_id,
                &response.payload.invitee_device_id,
                &response.payload.request_id,
            ),
        )
        .unwrap(),
    );
    let legacy_read: WorkspaceKeyExport = serde_json::from_slice(&decrypted).unwrap();
    assert_eq!(
        legacy_read,
        issuer.export_workspace_key(workspace_id.clone()).unwrap()
    );
    let legacy_bytes = zeroize::Zeroizing::new(serde_json::to_vec(&legacy_read).unwrap());
    assert!(
        serde_json::from_slice::<InviteBootstrapRoutes>(&legacy_bytes)
            .unwrap()
            .bootstrap_routes
            .is_empty()
    );

    issuer
        .publish_workspace_to_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    drop(issuer);

    let imported = recipient
        .import_workspace_invite_response(response)
        .unwrap();
    assert_eq!(
        imported.bootstrap_routes,
        vec![WorkspaceInviteBootstrapRoute {
            device_id: member.device_id().0.clone(),
            endpoint: endpoint.clone(),
            expires_at_ms: expiry,
        }]
    );
    let selected_peer = PeerAddress {
        peer_id: PeerId(imported.bootstrap_routes[0].endpoint.clone()),
        endpoint: imported.bootstrap_routes[0].endpoint.clone(),
    };
    recipient
        .pull_workspace_from_peer(&transport, &selected_peer, workspace_id.clone())
        .await
        .unwrap();
    let history = recipient
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    assert!(
        history
            .timeline
            .iter()
            .any(|message| message.body == "History from a regular member")
    );
    assert!(
        history
            .members
            .iter()
            .any(|row| row.device_id == recipient.device_id().0)
    );
    server.close().await.unwrap();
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

#[test]
fn peer_shareable_invite_carries_authority_and_keeps_routes_until_link_expiry() {
    use chaft_types::WorkspaceInviteResolution;

    let owner_dir = tempdir().unwrap();
    let member_dir = tempdir().unwrap();
    let joiner_dir = tempdir().unwrap();
    let other_dir = tempdir().unwrap();
    let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let member = LocalRuntime::open(member_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();
    let other = LocalRuntime::open(other_dir.path(), None).unwrap();
    let workspace = WorkspaceId(
        owner
            .create_workspace("Peer workspace", "general")
            .unwrap()
            .workspace_id,
    );
    owner
        .invite_member(
            workspace.clone(),
            member.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    for event in owner.workspace_write_context(&workspace).unwrap().events {
        member.store.append_event(&event).unwrap();
    }
    member
        .import_workspace_key(owner.export_workspace_key(workspace.clone()).unwrap())
        .unwrap();
    let announce_until = i64::try_from(crate::now_unix_ms()).unwrap() + 600_000;
    let member_endpoint = "direct+tcp://192.0.2.40:53242";
    member
        .publish_peer_endpoint(
            workspace.clone(),
            "teammate",
            member_endpoint,
            "direct-tcp",
            false,
            Some(announce_until),
        )
        .unwrap();
    for event in member.workspace_write_context(&workspace).unwrap().events {
        owner.store.append_event(&event).unwrap();
    }
    let expires_at = (OffsetDateTime::now_utc() + time::Duration::hours(48))
        .format(&Rfc3339)
        .unwrap();
    let created = owner
        .create_workspace_invite(
            workspace.clone(),
            "Project members".to_owned(),
            WorkspaceRole::Member,
            expires_at.clone(),
            String::new(),
            peer_sharing::MODE.to_owned(),
        )
        .unwrap();
    let sharing = created.artifact.peer_sharing.as_ref().unwrap();
    assert_eq!(sharing.routes[0].device_id, member.device_id().0);
    assert_eq!(sharing.routes[0].endpoint, member_endpoint);
    assert!(sharing.routes[0].expires_at_ms > announce_until + 86_400_000);
    assert!(
        !member
            .workspace_write_context(&workspace)
            .unwrap()
            .state
            .invites
            .contains_key(&created.invite_id)
    );
    let avatar_id = "relay-v1:g03:p04:c05";
    let claim = joiner
        .prepare_workspace_invite_claim_with_avatar(
            created.artifact.clone(),
            "New member".to_owned(),
            String::new(),
            String::new(),
            avatar_id,
        )
        .unwrap();
    assert!(!serde_json::to_string(&claim).unwrap().contains(avatar_id));
    let mut tampered = claim.clone();
    tampered.payload.response_encryption_public_key = "22".repeat(32);
    assert!(matches!(
        member.claim_workspace_invite(tampered),
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    ));
    let accepted = member.claim_workspace_invite(claim.clone()).unwrap();
    assert_eq!(
        accepted.response.payload.responder_device_id,
        member.device_id().0
    );
    assert_eq!(accepted.response.payload.peer_endpoint, member_endpoint);
    joiner
        .import_workspace_invite_response(accepted.response.clone())
        .unwrap();
    for event in member.workspace_write_context(&workspace).unwrap().events {
        joiner.store.append_event(&event).unwrap();
        owner.store.append_event(&event).unwrap();
    }
    joiner
        .finalize_pending_workspace_invite_profile(&workspace)
        .unwrap();
    let state = joiner.workspace_write_context(&workspace).unwrap().state;
    assert_eq!(
        state.members.get(joiner.device_id()).unwrap().role,
        WorkspaceRole::Member
    );
    assert_eq!(
        state.profiles.get(joiner.device_id()).unwrap().display_name,
        "New member"
    );
    assert_eq!(
        state.profiles.get(joiner.device_id()).unwrap().avatar_id,
        avatar_id
    );
    let link = state.person_device_links.get(joiner.device_id()).unwrap();
    assert_eq!(
        state
            .person_profiles
            .get(&link.person_id)
            .unwrap()
            .avatar_id,
        avatar_id
    );
    assert_eq!(
        state.invites.get(&created.invite_id).unwrap().claim_count,
        1
    );

    owner
        .resolve_workspace_invite(
            workspace.clone(),
            created.invite_id,
            WorkspaceInviteResolution::Revoked,
        )
        .unwrap();
    for event in owner.workspace_write_context(&workspace).unwrap().events {
        member.store.append_event(&event).unwrap();
    }
    assert_eq!(
        member.claim_workspace_invite(claim).unwrap().response,
        accepted.response
    );
    let claim = other
        .prepare_workspace_invite_claim(
            created.artifact,
            "Another joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    assert!(matches!(
        member.claim_workspace_invite(claim),
        Err(RuntimeError::WorkspaceInviteNotClaimable { .. })
    ));
    assert!(
        !member
            .workspace_write_context(&workspace)
            .unwrap()
            .state
            .members
            .contains_key(other.device_id())
    );

    let outstanding = owner
        .create_workspace_invite(
            workspace.clone(),
            "Outstanding invite".to_owned(),
            WorkspaceRole::Member,
            expires_at.clone(),
            String::new(),
            peer_sharing::MODE.to_owned(),
        )
        .unwrap();
    let outstanding_claim = other
        .prepare_workspace_invite_claim(
            outstanding.artifact,
            "Another joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let delayed_dir = tempdir().unwrap();
    let delayed_joiner = LocalRuntime::open(delayed_dir.path(), None).unwrap();
    let delayed_invite = owner
        .create_workspace_invite(
            workspace.clone(),
            "Delayed access response".to_owned(),
            WorkspaceRole::Member,
            expires_at,
            String::new(),
            peer_sharing::MODE.to_owned(),
        )
        .unwrap();
    let delayed_claim = delayed_joiner
        .prepare_workspace_invite_claim(
            delayed_invite.artifact,
            "Delayed joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let delayed_response = owner
        .claim_workspace_invite(delayed_claim)
        .unwrap()
        .response;
    owner.delete_workspace(workspace.clone()).unwrap();
    for event in owner.workspace_context(&workspace).unwrap().events {
        member.store.append_event(&event).unwrap();
        delayed_joiner.store.append_event(&event).unwrap();
    }
    assert!(matches!(
        member.claim_workspace_invite(outstanding_claim.clone()),
        Err(RuntimeError::Authorization(
            chaft_core::AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert!(matches!(
        owner.claim_workspace_invite(outstanding_claim),
        Err(RuntimeError::Authorization(
            chaft_core::AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert!(matches!(
        delayed_joiner.import_workspace_invite_response(delayed_response),
        Err(RuntimeError::Authorization(
            chaft_core::AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert!(!delayed_joiner.workspace_key_path(&workspace).exists());
}
