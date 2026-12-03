use super::*;

#[test]
fn oversized_event_signature_material_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let mut oversized_public_key = workspace_root(&workspace_id, &owner);
    oversized_public_key.author_public_key = vec![0; EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES + 1];
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        &[],
        std::slice::from_ref(&oversized_public_key),
        &oversized_public_key,
        "author public key",
        EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES + 1,
        EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES,
    );

    let mut oversized_signature = workspace_root(&workspace_id, &owner);
    oversized_signature.signature = vec![0; EVENT_SIGNATURE_MAX_BYTES + 1];
    assert_payload_rejected_before_materialization(
        workspace_id,
        &[],
        std::slice::from_ref(&oversized_signature),
        &oversized_signature,
        "event signature",
        EVENT_SIGNATURE_MAX_BYTES + 1,
        EVENT_SIGNATURE_MAX_BYTES,
    );
}

#[test]
fn oversized_event_body_ids_are_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let oversized_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("c".repeat(CHANNEL_ID_MAX_BYTES + 1)),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_channel.clone()],
        &oversized_channel,
        "channel ID",
        CHANNEL_ID_MAX_BYTES + 1,
        CHANNEL_ID_MAX_BYTES,
    );

    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let oversized_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId("m".repeat(MESSAGE_ID_MAX_BYTES + 1)),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id,
        &[root.clone(), channel.clone()],
        &[root, channel, oversized_message.clone()],
        &oversized_message,
        "message ID",
        MESSAGE_ID_MAX_BYTES + 1,
        MESSAGE_ID_MAX_BYTES,
    );
}

#[test]
fn oversized_trust_snapshot_ids_are_rejected_before_indexing() {
    let mut oversized_root_event_id = sample_trust_snapshot();
    oversized_root_event_id.root_event_id = EventId("e".repeat(EVENT_ID_MAX_BYTES + 1));
    assert_payload_too_large(
        WorkspaceAccessIndex::from_trust_snapshot(&oversized_root_event_id).unwrap_err(),
        "trust snapshot root event ID",
        EVENT_ID_MAX_BYTES + 1,
        EVENT_ID_MAX_BYTES,
    );

    let mut oversized_role_device_id = sample_trust_snapshot();
    oversized_role_device_id.roles[0].device_id = DeviceId("d".repeat(DEVICE_ID_MAX_BYTES + 1));
    assert_payload_too_large(
        WorkspaceAccessIndex::from_trust_snapshot(&oversized_role_device_id).unwrap_err(),
        "trust snapshot role device ID",
        DEVICE_ID_MAX_BYTES + 1,
        DEVICE_ID_MAX_BYTES,
    );

    let mut oversized_message_id = sample_trust_snapshot();
    oversized_message_id.messages[0].message_id = MessageId("m".repeat(MESSAGE_ID_MAX_BYTES + 1));
    assert_payload_too_large(
        WorkspaceAccessIndex::from_trust_snapshot(&oversized_message_id).unwrap_err(),
        "trust snapshot message ID",
        MESSAGE_ID_MAX_BYTES + 1,
        MESSAGE_ID_MAX_BYTES,
    );
}

#[test]
fn invited_member_can_publish_peer_endpoint_hint() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let first_endpoint = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "laptop-lan".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: Some(1_700_000_600_000),
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));
    let second_endpoint = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "laptop-lan".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:8888".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: Some(ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some("30d".to_owned()),
        },
    ));
    let removal = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberRemoved {
            removed_device_id: member.clone(),
        },
    ));
    let after_removal = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "removed".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:9999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);

    let report = state
        .apply_batch(&[
            root.clone(),
            invite.clone(),
            first_endpoint.clone(),
            second_endpoint.clone(),
        ])
        .unwrap();

    assert_eq!(report.applied_events.len(), 4);
    assert!(authorize_event_with_history(&[root.clone(), invite.clone()], &first_endpoint).is_ok());
    let materialized = state
        .peer_endpoints
        .get(&(member.clone(), "laptop-lan".to_owned()))
        .unwrap();
    assert_eq!(materialized.endpoint, "direct+tcp://127.0.0.1:8888");
    assert_eq!(materialized.transport, "direct-tcp");
    assert!(materialized.is_backup_peer);
    assert_eq!(materialized.expires_at_ms, None);
    assert_eq!(
        materialized.replica_storage_class,
        Some(ReplicaStorageClass::FullHistoryWithBlobs)
    );
    assert_eq!(materialized.replica_retention_hint.as_deref(), Some("30d"));
    assert_eq!(materialized.published_event_id, second_endpoint.event_id);

    assert_eq!(
        authorize_event_with_history(&[root, invite, removal], &after_removal),
        Err(AuthorizationError::NotAMember { device_id: member })
    );
}

#[test]
fn uninvited_device_cannot_publish_device_key_package() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let stranger = DeviceId("dev_stranger".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let package = signed(SignableEvent::new(
        workspace_id,
        None,
        stranger.clone(),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId::new(),
            protocol: "openmls/key-package".to_owned(),
            key_package: vec![1, 2, 3, 4],
        },
    ));

    assert!(matches!(
        authorize_event_with_history(&[root], &package),
        Err(AuthorizationError::NotAMember { device_id }) if device_id == stranger
    ));
}

#[test]
fn workspace_key_epoch_rotation_requires_admin_or_owner() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let rotation = signed(SignableEvent::new(
        workspace_id,
        None,
        member,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            epoch: 2,
            key_id: "workspace-key-v2".to_owned(),
            previous_key_id: Some("workspace-key-v1".to_owned()),
            algorithm: "aes-256-gcm-siv".to_owned(),
        },
    ));

    assert!(matches!(
        authorize_event_with_history(&[root, invite], &rotation),
        Err(AuthorizationError::InsufficientRole { action, .. })
            if action == "rotate_content_key"
    ));
}

#[test]
fn channel_id_cannot_be_redefined_to_change_privacy() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let private_message_id = MessageId::new();
    let member_message_id = MessageId::new();
    let root = workspace_root(&workspace_id, &owner);
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let private_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let private_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: private_message_id.clone(),
            markdown: "private roadmap".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let public_redefinition = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: member_message_id.clone(),
            markdown: "must stay unauthorized".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let history = [
        root.clone(),
        invite.clone(),
        private_channel.clone(),
        private_message.clone(),
    ];

    assert_eq!(
        authorize_event_with_history(&history, &public_redefinition),
        Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        })
    );

    let mut state = WorkspaceState::new(workspace_id);
    for event in history {
        state.apply(&event).unwrap();
    }
    assert_eq!(
        state.apply(&public_redefinition),
        Err(CoreError::Authorization(
            AuthorizationError::ChannelAlreadyCreated {
                channel_id: channel_id.clone(),
            }
        ))
    );

    let channel = state.channels.get(&channel_id).unwrap();
    assert!(channel.is_private);
    assert_eq!(channel.name, "strategy");
    assert_eq!(channel.member_device_ids, vec![owner]);
    assert_eq!(
        state.messages[&private_message_id].markdown,
        "private roadmap"
    );
    assert!(!state.channel_accessible_to(&channel_id, &member));
    assert_eq!(
        state.apply(&member_message),
        Err(CoreError::Authorization(
            AuthorizationError::PrivateChannelAccessDenied {
                channel_id,
                device_id: member,
            }
        ))
    );
    assert!(!state.messages.contains_key(&member_message_id));
}

#[test]
fn channel_ids_share_one_namespace_across_standard_and_direct_channels() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));

    let standard_first_id = ChannelId::new();
    let standard_first = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: standard_first_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let duplicate_dm = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: standard_first_id.clone(),
            name: "Owner and member".to_owned(),
            participant_device_ids: vec![owner.clone(), member.clone()],
        },
    ));

    let mut standard_first_state = WorkspaceState::new(workspace_id.clone());
    standard_first_state
        .apply_batch(&[root.clone(), invite.clone(), standard_first])
        .unwrap();
    assert_eq!(
        standard_first_state.apply(&duplicate_dm),
        Err(CoreError::Authorization(
            AuthorizationError::ChannelAlreadyCreated {
                channel_id: standard_first_id,
            }
        ))
    );

    let dm_first_id = ChannelId::new();
    let dm_first = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: dm_first_id.clone(),
            name: "Owner and member".to_owned(),
            participant_device_ids: vec![owner.clone(), member],
        },
    ));
    let duplicate_standard = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: dm_first_id.clone(),
            name: "not a DM".to_owned(),
            is_private: false,
        },
    ));

    let mut dm_first_state = WorkspaceState::new(workspace_id);
    dm_first_state
        .apply_batch(&[root, invite, dm_first])
        .unwrap();
    assert_eq!(
        dm_first_state.apply(&duplicate_standard),
        Err(CoreError::Authorization(
            AuthorizationError::ChannelAlreadyCreated {
                channel_id: dm_first_id,
            }
        ))
    );
}

#[test]
fn authorization_history_tolerates_a_replayed_channel_creation_event() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let message = plaintext_message(&workspace_id, &channel_id, &owner, &MessageId::new());
    let history = vec![channel.clone(), root, channel];

    assert!(authorize_event_with_history(&history, &message).is_ok());

    let mut state = WorkspaceState::new(workspace_id);
    let report = state.apply_batch(&history).unwrap();
    assert!(report.gaps.is_empty());
    assert!(state.channels.contains_key(&channel_id));
}

#[test]
fn standard_and_direct_channel_conflicts_fail_closed_in_any_order() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let standard = public_channel(&workspace_id, &owner, &channel_id);
    let direct = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: channel_id.clone(),
            name: "Owner and member".to_owned(),
            participant_device_ids: vec![owner.clone(), member],
        },
    ));
    let message = plaintext_message(&workspace_id, &channel_id, &owner, &MessageId::new());

    for history in [
        vec![
            root.clone(),
            invite.clone(),
            standard.clone(),
            direct.clone(),
        ],
        vec![
            root.clone(),
            invite.clone(),
            direct.clone(),
            standard.clone(),
        ],
    ] {
        assert_eq!(
            authorize_event_with_history(&history, &message),
            Err(AuthorizationError::ChannelAlreadyCreated {
                channel_id: channel_id.clone(),
            })
        );
    }

    for batch in [
        vec![
            root.clone(),
            invite.clone(),
            standard.clone(),
            direct.clone(),
        ],
        vec![
            root.clone(),
            invite.clone(),
            direct.clone(),
            standard.clone(),
        ],
    ] {
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&batch).unwrap();
        assert!(!state.channels.contains_key(&channel_id));
        assert!(
            report
                .gaps
                .iter()
                .any(|gap| gap.event_id == standard.event_id)
        );
        assert!(
            report
                .gaps
                .iter()
                .any(|gap| gap.event_id == direct.event_id)
        );
    }
}

#[test]
fn channel_conflicts_do_not_block_unrelated_history_authorization() {
    let workspace_id = WorkspaceId::new();
    let conflicted_channel_id = ChannelId::new();
    let unrelated_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let peer = DeviceId("dev_peer".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_peer = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: peer.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let standard = public_channel(&workspace_id, &owner, &conflicted_channel_id);
    let direct = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: conflicted_channel_id.clone(),
            name: "conflicting direct message".to_owned(),
            participant_device_ids: vec![owner.clone(), peer],
        },
    ));
    let unrelated_channel = public_channel(&workspace_id, &owner, &unrelated_channel_id);
    let unrelated_message = plaintext_message(
        &workspace_id,
        &unrelated_channel_id,
        &owner,
        &MessageId::new(),
    );
    let unrelated_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Still authorized".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let history = vec![
        direct,
        unrelated_channel,
        standard.clone(),
        invite_peer,
        root,
    ];

    assert!(authorize_event_with_history(&history, &unrelated_message).is_ok());
    assert!(authorize_event_with_history(&history, &unrelated_profile).is_ok());

    let mut conflict_descendant = SignableEvent::new(
        workspace_id,
        None,
        owner,
        EventBody::DeviceProfileUpdated {
            display_name: "Causally conflicted".to_owned(),
            avatar_id: String::new(),
        },
    );
    conflict_descendant.parents = vec![standard.event_id];
    let conflict_descendant = signed(conflict_descendant);
    assert_eq!(
        authorize_event_with_history(&history, &conflict_descendant),
        Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: conflicted_channel_id,
        })
    );
}

#[test]
fn conflicting_channel_definitions_fail_closed_in_any_history_order() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let owner_message_id = MessageId::new();
    let member_message_id = MessageId::new();
    let root = workspace_root(&workspace_id, &owner);
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));

    let mut private_channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    );
    private_channel.parents = vec![root.event_id.clone()];
    let private_channel = signed(private_channel);

    let mut public_redefinition = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    public_redefinition.parents = vec![private_channel.event_id.clone()];
    let public_redefinition = signed(public_redefinition);

    let mut owner_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner,
        EventBody::MessageCreated {
            message_id: owner_message_id.clone(),
            markdown: "private history".to_owned(),
            attachments: Vec::new(),
        },
    );
    owner_message.parents = vec![private_channel.event_id.clone()];
    let owner_message = signed(owner_message);

    let mut member_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: member_message_id.clone(),
            markdown: "must stay unauthorized".to_owned(),
            attachments: Vec::new(),
        },
    );
    member_message.parents = vec![private_channel.event_id.clone(), invite.event_id.clone()];
    let member_message = signed(member_message);

    for history in [
        vec![
            public_redefinition.clone(),
            invite.clone(),
            private_channel.clone(),
            root.clone(),
        ],
        vec![
            root.clone(),
            private_channel.clone(),
            invite.clone(),
            public_redefinition.clone(),
        ],
    ] {
        assert_eq!(
            authorize_event_with_history(&history, &member_message),
            Err(AuthorizationError::ChannelAlreadyCreated {
                channel_id: channel_id.clone(),
            })
        );
    }

    for batch in [
        vec![
            public_redefinition.clone(),
            member_message.clone(),
            owner_message.clone(),
            private_channel.clone(),
            invite.clone(),
            root.clone(),
        ],
        vec![
            root.clone(),
            invite.clone(),
            private_channel.clone(),
            owner_message.clone(),
            member_message.clone(),
            public_redefinition.clone(),
        ],
    ] {
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&batch).unwrap();

        assert!(!state.channels.contains_key(&channel_id));
        assert!(!state.messages.contains_key(&owner_message_id));
        assert!(!state.messages.contains_key(&member_message_id));
        for rejected_event_id in [
            &private_channel.event_id,
            &public_redefinition.event_id,
            &owner_message.event_id,
            &member_message.event_id,
        ] {
            assert!(
                report
                    .gaps
                    .iter()
                    .any(|gap| &gap.event_id == rejected_event_id),
                "conflicting definition or descendant must stay unapplied"
            );
        }
    }
}

#[test]
fn private_channel_restricts_invited_member_access_to_creator() {
    let workspace_id = WorkspaceId::new();
    let private_channel_id = ChannelId::new();
    let public_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let private_message_id = MessageId::new();
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let private_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: private_channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let public_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: public_channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let private_owner_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner,
        EventBody::MessageCreated {
            message_id: private_message_id.clone(),
            markdown: "private".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let public_member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(public_channel_id),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "public".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let private_member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "not allowed".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let private_member_reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        member.clone(),
        EventBody::ReactionAdded {
            message_id: private_message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let private_member_read_marker = signed(SignableEvent::new(
        workspace_id,
        Some(private_channel_id.clone()),
        member.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: private_channel_id.clone(),
            event_id: private_owner_message.event_id.clone(),
        },
    ));
    let history = [
        root.clone(),
        invite.clone(),
        private_channel.clone(),
        public_channel,
        private_owner_message.clone(),
    ];

    assert!(
        authorize_event_with_history(
            &[root.clone(), private_channel.clone()],
            &private_owner_message
        )
        .is_ok()
    );
    assert!(authorize_event_with_history(&history, &public_member_message).is_ok());
    assert_eq!(
        authorize_event_with_history(&history, &private_member_message),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: private_channel_id.clone(),
            device_id: member.clone()
        })
    );
    assert_eq!(
        authorize_event_with_history(&history, &private_member_reaction),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: private_channel_id.clone(),
            device_id: member.clone()
        })
    );
    assert_eq!(
        authorize_event_with_history(&history, &private_member_read_marker),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: private_channel_id,
            device_id: member
        })
    );
}

#[test]
fn direct_message_channel_authorizes_exact_participants() {
    let workspace_id = WorkspaceId::new();
    let dm_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let bystander = DeviceId("dev_bystander".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let invite_bystander = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bystander.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let dm_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: dm_channel_id.clone(),
            name: "Mina".to_owned(),
            participant_device_ids: vec![owner.clone(), member.clone()],
        },
    ));
    let missing_author_dm = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: ChannelId::new(),
            name: "Missing owner".to_owned(),
            participant_device_ids: vec![member.clone(), bystander.clone()],
        },
    ));
    let oversized_dm = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: ChannelId::new(),
            name: "Too many".to_owned(),
            participant_device_ids: vec![owner.clone(), member.clone(), bystander.clone()],
        },
    ));
    let duplicate_participant_dm = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DirectMessageChannelCreated {
            channel_id: ChannelId::new(),
            name: "Duplicate".to_owned(),
            participant_device_ids: vec![owner.clone(), owner.clone()],
        },
    ));
    let member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(dm_channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "member can reply".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let bystander_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(dm_channel_id.clone()),
        bystander.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "bystander cannot reply".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let history = vec![
        root.clone(),
        invite_member.clone(),
        invite_bystander.clone(),
        dm_channel.clone(),
    ];

    assert!(authorize_event_with_history(&history, &member_message).is_ok());
    assert_eq!(
        authorize_event_with_history(&history, &bystander_message),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: dm_channel_id.clone(),
            device_id: bystander
        })
    );
    assert_payload_required(
        authorize_event_with_history(
            &[root.clone(), invite_member, invite_bystander],
            &missing_author_dm,
        )
        .unwrap_err(),
        "direct message author participant",
    );
    assert_item_count_too_large(
        authorize_event_with_history(std::slice::from_ref(&root), &oversized_dm).unwrap_err(),
        "direct message participants",
        3,
        2,
    );
    assert_payload_required(
        authorize_event_with_history(std::slice::from_ref(&root), &duplicate_participant_dm)
            .unwrap_err(),
        "direct message distinct participants",
    );

    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&history).unwrap();
    let channel = state.channels.get(&dm_channel_id).unwrap();
    assert!(channel.is_private);
    assert!(channel.direct_message);
    assert_eq!(
        channel.direct_message_participant_device_ids,
        vec![owner.clone(), member.clone()]
    );

    let (snapshot, _) = trust_snapshot_from_events(workspace_id, &history).unwrap();
    let snapshot_channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == dm_channel_id)
        .unwrap();
    assert!(snapshot_channel.is_private);
    assert!(snapshot_channel.member_device_ids.contains(&owner));
    assert!(snapshot_channel.member_device_ids.contains(&member));
}

#[test]
fn private_channel_member_grant_authorizes_invited_member() {
    let workspace_id = WorkspaceId::new();
    let private_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let other_member = DeviceId("dev_other_member".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let other_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other_member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let private_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: private_channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let grant = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "authorized private reply".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let member_grants_other = signed(SignableEvent::new(
        workspace_id,
        None,
        member.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: other_member,
        },
    ));
    let history = [
        root,
        invite,
        other_invite,
        private_channel.clone(),
        grant.clone(),
    ];

    assert!(authorize_event_with_history(&history, &member_message).is_ok());
    assert_eq!(
        authorize_event_with_history(&history, &member_grants_other),
        Err(AuthorizationError::ChannelMemberGrantDenied {
            channel_id: private_channel_id,
            device_id: member
        })
    );
}

#[test]
fn private_channel_member_can_leave_self_but_not_remove_others() {
    let workspace_id = WorkspaceId::new();
    let private_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let other_member = DeviceId("dev_other_member".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let other_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other_member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let private_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: private_channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let grant_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let grant_other = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: other_member.clone(),
        },
    ));
    let member_leaves = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::ChannelMemberRemoved {
            channel_id: private_channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let member_removes_other = signed(SignableEvent::new(
        workspace_id,
        None,
        member.clone(),
        EventBody::ChannelMemberRemoved {
            channel_id: private_channel_id.clone(),
            member_device_id: other_member,
        },
    ));
    let history = [
        root,
        invite,
        other_invite,
        private_channel,
        grant_member,
        grant_other,
    ];

    assert!(authorize_event_with_history(&history, &member_leaves).is_ok());
    assert_eq!(
        authorize_event_with_history(&history, &member_removes_other),
        Err(AuthorizationError::ChannelMemberGrantDenied {
            channel_id: private_channel_id,
            device_id: member
        })
    );
}
