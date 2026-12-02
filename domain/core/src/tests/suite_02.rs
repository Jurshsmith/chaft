use super::*;

#[test]
fn apply_batch_gap_excludes_parents_applied_later_in_the_batch() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let parent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "available parent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let first_missing_parent = EventId("evt_first_missing_parent".to_owned());
    let second_missing_parent = EventId("evt_second_missing_parent".to_owned());
    let mut child = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "still incomplete".to_owned(),
            attachments: Vec::new(),
        },
    );
    child.parents = vec![
        first_missing_parent.clone(),
        parent.event_id.clone(),
        second_missing_parent.clone(),
    ];
    let child = signed(child);
    let mut state = WorkspaceState::new(workspace_id);
    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();

    let report = state.apply_batch(&[child.clone(), parent.clone()]).unwrap();

    assert_eq!(report.applied_events, vec![parent.event_id]);
    assert_eq!(
        report.gaps,
        vec![MissingHistoryGap {
            event_id: child.event_id,
            missing_parent_ids: vec![first_missing_parent, second_missing_parent],
        }]
    );
}

#[test]
fn apply_batch_reports_gaps_without_applying_incomplete_events() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let message_id = MessageId::new();
    let missing_parent_id = EventId("evt_missing_parent".to_owned());
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "hidden until gap fills".to_owned(),
            attachments: Vec::new(),
        },
    );
    message.parents = vec![missing_parent_id.clone()];
    let message = signed(message);
    let mut state = WorkspaceState::new(workspace_id);

    let report = state.apply_batch(std::slice::from_ref(&message)).unwrap();

    assert!(report.applied_events.is_empty());
    assert_eq!(
        report.gaps,
        vec![MissingHistoryGap {
            event_id: message.event_id,
            missing_parent_ids: vec![missing_parent_id],
        }]
    );
    assert!(!state.messages.contains_key(&message_id));
}

#[test]
fn workspace_root_establishes_owner_role() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let mut index = WorkspaceAccessIndex::new(workspace_id);

    index.authorize_and_apply(&root).unwrap();

    assert_eq!(index.role_for(&owner), Some(WorkspaceRole::Owner));
}

#[test]
fn invited_member_can_message() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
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
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id,
        Some(channel_id),
        member,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "authorized".to_owned(),
            attachments: Vec::new(),
        },
    ));

    assert!(authorize_event_with_history(&[root, invite, channel], &message).is_ok());
}

#[test]
fn invited_member_can_publish_device_key_package() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let key_package_id = DeviceKeyPackageId::new();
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
    let package = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: key_package_id.clone(),
            protocol: "openmls/key-package".to_owned(),
            key_package: vec![1, 2, 3, 4],
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);

    let report = state
        .apply_batch(&[root.clone(), invite.clone(), package.clone()])
        .unwrap();

    assert_eq!(report.applied_events.len(), 3);
    assert!(authorize_event_with_history(&[root, invite], &package).is_ok());
    let materialized = state.key_packages.get(&key_package_id).unwrap();
    assert_eq!(materialized.device_id, member);
    assert_eq!(materialized.protocol, "openmls/key-package");
    assert_eq!(materialized.key_package, vec![1, 2, 3, 4]);
    assert_eq!(materialized.published_event_id, package.event_id);
}

#[test]
fn oversized_device_key_package_event_is_rejected_before_authorization_apply() {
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
    let package = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member,
        EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId::new(),
            protocol: "openmls/key-package".to_owned(),
            key_package: vec![0; OPENMLS_KEY_PACKAGE_MAX_BYTES + 1],
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), invite.clone()], &package).unwrap_err(),
        "OpenMLS key package",
        OPENMLS_KEY_PACKAGE_MAX_BYTES + 1,
        OPENMLS_KEY_PACKAGE_MAX_BYTES,
    );
    match state.apply_batch(&[root, invite, package]).unwrap_err() {
        CoreError::Authorization(error) => assert_payload_too_large(
            error,
            "OpenMLS key package",
            OPENMLS_KEY_PACKAGE_MAX_BYTES + 1,
            OPENMLS_KEY_PACKAGE_MAX_BYTES,
        ),
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn oversized_openmls_event_artifacts_are_rejected_before_authorization_apply() {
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
    let openmls_add = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: member,
            invitee_key_package_id: DeviceKeyPackageId::new(),
            invitee_key_package_ref: "ref".to_owned(),
            protocol: "openmls/workspace-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group".to_owned(),
            epoch: 1,
            commit: vec![1, 2, 3],
            welcome: vec![0; OPENMLS_WELCOME_MAX_BYTES + 1],
            ratchet_tree: vec![4, 5, 6],
        },
    ));

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), invite.clone()], &openmls_add).unwrap_err(),
        "OpenMLS welcome",
        OPENMLS_WELCOME_MAX_BYTES + 1,
        OPENMLS_WELCOME_MAX_BYTES,
    );
    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, invite, openmls_add])
        .unwrap_err()
    {
        CoreError::Authorization(error) => assert_payload_too_large(
            error,
            "OpenMLS welcome",
            OPENMLS_WELCOME_MAX_BYTES + 1,
            OPENMLS_WELCOME_MAX_BYTES,
        ),
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn active_admins_can_commit_openmls_membership_and_any_member_can_self_update() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let admin_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let admin_grant = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: admin.clone(),
        },
    ));
    let member_grant = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let history = vec![
        root,
        admin_invite,
        member_invite,
        channel,
        admin_grant,
        member_grant,
    ];
    let admin_workspace_commit = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: member.clone(),
            invitee_key_package_id: DeviceKeyPackageId::new(),
            invitee_key_package_ref: "ref-workspace".to_owned(),
            protocol: "openmls/workspace-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group-workspace".to_owned(),
            epoch: 1,
            commit: vec![1],
            welcome: vec![2],
            ratchet_tree: vec![3],
        },
    ));
    let admin_channel_commit = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        admin,
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id: channel_id.clone(),
            invitee_device_id: member.clone(),
            invitee_key_package_id: DeviceKeyPackageId::new(),
            invitee_key_package_ref: "ref-channel".to_owned(),
            protocol: "openmls/channel-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group-channel".to_owned(),
            epoch: 1,
            commit: vec![1],
            welcome: vec![2],
            ratchet_tree: vec![3],
        },
    ));
    let member_workspace_commit = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: member.clone(),
            invitee_key_package_id: DeviceKeyPackageId::new(),
            invitee_key_package_ref: "ref-workspace-member".to_owned(),
            protocol: "openmls/workspace-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group-workspace".to_owned(),
            epoch: 1,
            commit: vec![1],
            welcome: vec![2],
            ratchet_tree: vec![3],
        },
    ));
    let member_workspace_self_update = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::OpenMlsWorkspaceGroupSelfUpdated {
            protocol: "openmls/workspace-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group-workspace".to_owned(),
            epoch: 2,
            commit: vec![4],
            ratchet_tree: vec![5],
        },
    ));
    let member_channel_self_update = signed(SignableEvent::new(
        workspace_id,
        Some(channel_id.clone()),
        member,
        EventBody::OpenMlsChannelGroupSelfUpdated {
            channel_id,
            protocol: "openmls/channel-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "group-channel".to_owned(),
            epoch: 2,
            commit: vec![4],
            ratchet_tree: vec![5],
        },
    ));

    assert!(authorize_event_with_history(&history, &admin_workspace_commit).is_ok());
    assert!(authorize_event_with_history(&history, &admin_channel_commit).is_ok());
    assert_eq!(
        authorize_event_with_history(&history, &member_workspace_commit),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_openmls_group",
        })
    );
    assert!(authorize_event_with_history(&history, &member_workspace_self_update).is_ok());
    assert!(authorize_event_with_history(&history, &member_channel_self_update).is_ok());
}

#[test]
fn oversized_plaintext_message_markdown_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "x".repeat(MESSAGE_MARKDOWN_MAX_BYTES + 1),
            attachments: Vec::new(),
        },
    ));

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), channel.clone()], &message).unwrap_err(),
        "message markdown",
        MESSAGE_MARKDOWN_MAX_BYTES + 1,
        MESSAGE_MARKDOWN_MAX_BYTES,
    );
    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, channel, message])
        .unwrap_err()
    {
        CoreError::Authorization(error) => assert_payload_too_large(
            error,
            "message markdown",
            MESSAGE_MARKDOWN_MAX_BYTES + 1,
            MESSAGE_MARKDOWN_MAX_BYTES,
        ),
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn oversized_sealed_message_payload_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let oversized_ciphertext = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
                key_id: "key".to_owned(),
                nonce: vec![0; SEALED_PAYLOAD_NONCE_MAX_BYTES],
                aad: b"message aad".to_vec(),
                bytes: vec![0; SEALED_MESSAGE_MARKDOWN_MAX_BYTES + 1],
            },
            attachments: Vec::new(),
        },
    ));
    let oversized_aad = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
                key_id: "key".to_owned(),
                nonce: vec![0; SEALED_PAYLOAD_NONCE_MAX_BYTES],
                aad: vec![0; SEALED_PAYLOAD_AAD_MAX_BYTES + 1],
                bytes: vec![0; 16],
            },
            attachments: Vec::new(),
        },
    ));

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), channel.clone()], &oversized_ciphertext)
            .unwrap_err(),
        "sealed message ciphertext",
        SEALED_MESSAGE_MARKDOWN_MAX_BYTES + 1,
        SEALED_MESSAGE_MARKDOWN_MAX_BYTES,
    );
    match WorkspaceState::new(workspace_id).apply_batch(&[
        root.clone(),
        channel.clone(),
        oversized_ciphertext,
    ]) {
        Err(CoreError::Authorization(error)) => assert_payload_too_large(
            error,
            "sealed message ciphertext",
            SEALED_MESSAGE_MARKDOWN_MAX_BYTES + 1,
            SEALED_MESSAGE_MARKDOWN_MAX_BYTES,
        ),
        result => panic!("unexpected result: {result:?}"),
    }
    assert_payload_too_large(
        authorize_event_with_history(&[root, channel], &oversized_aad).unwrap_err(),
        "sealed message aad",
        SEALED_PAYLOAD_AAD_MAX_BYTES + 1,
        SEALED_PAYLOAD_AAD_MAX_BYTES,
    );
}

#[test]
fn oversized_message_attachment_count_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "with too many attachments".to_owned(),
            attachments: (0..=MESSAGE_ATTACHMENT_MAX_COUNT)
                .map(bounded_attachment)
                .collect(),
        },
    ));

    assert_item_count_too_large(
        authorize_event_with_history(&[root.clone(), channel.clone()], &message).unwrap_err(),
        "message attachments",
        MESSAGE_ATTACHMENT_MAX_COUNT + 1,
        MESSAGE_ATTACHMENT_MAX_COUNT,
    );
    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, channel, message])
        .unwrap_err()
    {
        CoreError::Authorization(error) => assert_item_count_too_large(
            error,
            "message attachments",
            MESSAGE_ATTACHMENT_MAX_COUNT + 1,
            MESSAGE_ATTACHMENT_MAX_COUNT,
        ),
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn oversized_message_attachment_metadata_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut oversized_display_name = bounded_attachment(0);
    oversized_display_name.display_name = "x".repeat(ATTACHMENT_DISPLAY_NAME_MAX_BYTES + 1);
    let display_name_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "with oversized metadata".to_owned(),
            attachments: vec![oversized_display_name],
        },
    ));
    let mut oversized_aad = bounded_attachment(1);
    oversized_aad
        .encryption
        .as_mut()
        .expect("bounded attachment is encrypted")
        .aad = vec![0; SEALED_PAYLOAD_AAD_MAX_BYTES + 1];
    let aad_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
                key_id: "key".to_owned(),
                nonce: vec![0; SEALED_PAYLOAD_NONCE_MAX_BYTES],
                aad: b"message aad".to_vec(),
                bytes: vec![0; 16],
            },
            attachments: vec![oversized_aad],
        },
    ));

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), channel.clone()], &display_name_message)
            .unwrap_err(),
        "attachment display name",
        ATTACHMENT_DISPLAY_NAME_MAX_BYTES + 1,
        ATTACHMENT_DISPLAY_NAME_MAX_BYTES,
    );
    match WorkspaceState::new(workspace_id.clone()).apply_batch(&[
        root.clone(),
        channel.clone(),
        display_name_message,
    ]) {
        Err(CoreError::Authorization(error)) => assert_payload_too_large(
            error,
            "attachment display name",
            ATTACHMENT_DISPLAY_NAME_MAX_BYTES + 1,
            ATTACHMENT_DISPLAY_NAME_MAX_BYTES,
        ),
        result => panic!("unexpected result: {result:?}"),
    }

    assert_payload_too_large(
        authorize_event_with_history(&[root.clone(), channel.clone()], &aad_message).unwrap_err(),
        "attachment encryption aad",
        SEALED_PAYLOAD_AAD_MAX_BYTES + 1,
        SEALED_PAYLOAD_AAD_MAX_BYTES,
    );
    match WorkspaceState::new(workspace_id).apply_batch(&[root, channel, aad_message]) {
        Err(CoreError::Authorization(error)) => assert_payload_too_large(
            error,
            "attachment encryption aad",
            SEALED_PAYLOAD_AAD_MAX_BYTES + 1,
            SEALED_PAYLOAD_AAD_MAX_BYTES,
        ),
        result => panic!("unexpected result: {result:?}"),
    }
}

#[test]
fn oversized_workspace_channel_and_profile_metadata_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let oversized_root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "w".repeat(WORKSPACE_NAME_MAX_BYTES + 1),
        },
    ));

    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        &[],
        std::slice::from_ref(&oversized_root),
        &oversized_root,
        "workspace name",
        WORKSPACE_NAME_MAX_BYTES + 1,
        WORKSPACE_NAME_MAX_BYTES,
    );

    let root = workspace_root(&workspace_id, &owner);
    let oversized_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "c".repeat(CHANNEL_NAME_MAX_BYTES + 1),
            is_private: false,
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_channel.clone()],
        &oversized_channel,
        "channel name",
        CHANNEL_NAME_MAX_BYTES + 1,
        CHANNEL_NAME_MAX_BYTES,
    );

    let oversized_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "d".repeat(DEVICE_DISPLAY_NAME_MAX_BYTES + 1),
            avatar_id: String::new(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_profile.clone()],
        &oversized_profile,
        "display name",
        DEVICE_DISPLAY_NAME_MAX_BYTES + 1,
        DEVICE_DISPLAY_NAME_MAX_BYTES,
    );

    let oversized_avatar = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: "a".repeat(AVATAR_ID_MAX_BYTES + 1),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_avatar.clone()],
        &oversized_avatar,
        "avatar ID",
        AVATAR_ID_MAX_BYTES + 1,
        AVATAR_ID_MAX_BYTES,
    );

    let invalid_avatar = signed(SignableEvent::new(
        workspace_id,
        None,
        owner,
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: "Relay-V1:g00:p00:c00".to_owned(),
        },
    ));
    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &invalid_avatar),
        Err(AuthorizationError::InvalidAvatarId)
    );
}

#[test]
fn oversized_endpoint_reaction_and_content_key_metadata_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let message = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);

    let oversized_endpoint = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "endpoint".to_owned(),
            endpoint: "e".repeat(PEER_ENDPOINT_MAX_BYTES + 1),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_endpoint.clone()],
        &oversized_endpoint,
        "peer endpoint",
        PEER_ENDPOINT_MAX_BYTES + 1,
        PEER_ENDPOINT_MAX_BYTES,
    );

    let oversized_reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "r".repeat(REACTION_TEXT_MAX_BYTES + 1),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        &[root.clone(), channel.clone(), message.clone()],
        &[
            root.clone(),
            channel.clone(),
            message.clone(),
            oversized_reaction.clone(),
        ],
        &oversized_reaction,
        "reaction",
        REACTION_TEXT_MAX_BYTES + 1,
        REACTION_TEXT_MAX_BYTES,
    );

    let oversized_content_key = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            epoch: 2,
            key_id: "k".repeat(CONTENT_KEY_ID_MAX_BYTES + 1),
            previous_key_id: None,
            algorithm: "aes-256-gcm-siv".to_owned(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id,
        std::slice::from_ref(&root),
        &[root.clone(), oversized_content_key.clone()],
        &oversized_content_key,
        "content key ID",
        CONTENT_KEY_ID_MAX_BYTES + 1,
        CONTENT_KEY_ID_MAX_BYTES,
    );
}

#[test]
fn blank_peer_endpoint_metadata_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);

    for (label, endpoint_id, endpoint, transport) in [
        (
            "peer endpoint ID",
            " ",
            "direct+tcp://127.0.0.1:7777",
            "direct-tcp",
        ),
        ("peer endpoint", "desktop", " ", "direct-tcp"),
        (
            "peer endpoint transport",
            "desktop",
            "direct+tcp://127.0.0.1:7777",
            " ",
        ),
    ] {
        let endpoint_event = signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: endpoint_id.to_owned(),
                endpoint: endpoint.to_owned(),
                transport: transport.to_owned(),
                is_backup_peer: true,
                expires_at_ms: None,
                replica_storage_class: None,
                replica_retention_hint: None,
            },
        ));
        assert_required_payload_rejected_before_materialization(
            workspace_id.clone(),
            std::slice::from_ref(&root),
            &[root.clone(), endpoint_event.clone()],
            &endpoint_event,
            label,
        );
    }
}

#[test]
fn unsupported_peer_endpoint_route_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let endpoint_event = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "centralized-ws".to_owned(),
            endpoint: "wss://central.example.invalid/sync".to_owned(),
            transport: "wss".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));

    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &endpoint_event),
        Err(AuthorizationError::UnsupportedPeerEndpoint)
    );

    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, endpoint_event])
        .unwrap_err()
    {
        CoreError::Authorization(AuthorizationError::UnsupportedPeerEndpoint) => {}
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn malformed_direct_peer_endpoint_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let endpoint_event = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "bad-direct".to_owned(),
            endpoint: "direct+tcp://not-a-socket".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));

    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &endpoint_event),
        Err(AuthorizationError::UnsupportedPeerEndpoint)
    );

    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, endpoint_event])
        .unwrap_err()
    {
        CoreError::Authorization(AuthorizationError::UnsupportedPeerEndpoint) => {}
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn mismatched_peer_endpoint_transport_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let endpoint_event = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "bad-label".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "iroh".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));

    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &endpoint_event),
        Err(AuthorizationError::PeerEndpointTransportMismatch)
    );

    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, endpoint_event])
        .unwrap_err()
    {
        CoreError::Authorization(AuthorizationError::PeerEndpointTransportMismatch) => {}
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn replica_capability_requires_backup_peer_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let endpoint_event = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "member-route".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: Some(ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some("30d".to_owned()),
        },
    ));

    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &endpoint_event),
        Err(AuthorizationError::ReplicaCapabilityRequiresBackupPeer)
    );

    match WorkspaceState::new(workspace_id)
        .apply_batch(&[root, endpoint_event])
        .unwrap_err()
    {
        CoreError::Authorization(AuthorizationError::ReplicaCapabilityRequiresBackupPeer) => {}
        error => panic!("unexpected error: {error}"),
    }
}

#[test]
fn oversized_openmls_and_sealed_key_metadata_is_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);

    let oversized_protocol = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId::new(),
            protocol: "p".repeat(DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES + 1),
            key_package: vec![0; 16],
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_protocol.clone()],
        &oversized_protocol,
        "device key package protocol",
        DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES + 1,
        DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
    );

    let oversized_group_id = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id: member,
            invitee_key_package_id: DeviceKeyPackageId::new(),
            invitee_key_package_ref: "ref".to_owned(),
            protocol: "openmls/workspace-group/rfc9420".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "g".repeat(OPENMLS_GROUP_ID_MAX_BYTES + 1),
            epoch: 1,
            commit: Vec::new(),
            welcome: Vec::new(),
            ratchet_tree: Vec::new(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        std::slice::from_ref(&root),
        &[root.clone(), oversized_group_id.clone()],
        &oversized_group_id,
        "OpenMLS group ID",
        OPENMLS_GROUP_ID_MAX_BYTES + 1,
        OPENMLS_GROUP_ID_MAX_BYTES,
    );

    let oversized_sealed_key = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
                key_id: "key".repeat(SEALED_PAYLOAD_KEY_ID_MAX_BYTES + 1),
                nonce: vec![0; SEALED_PAYLOAD_NONCE_MAX_BYTES],
                aad: b"message aad".to_vec(),
                bytes: vec![0; 16],
            },
            attachments: Vec::new(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id,
        &[root.clone(), channel.clone()],
        &[root, channel, oversized_sealed_key.clone()],
        &oversized_sealed_key,
        "sealed message key ID",
        ("key".len()) * (SEALED_PAYLOAD_KEY_ID_MAX_BYTES + 1),
        SEALED_PAYLOAD_KEY_ID_MAX_BYTES,
    );
}

#[test]
fn oversized_event_envelope_ids_are_rejected_before_materialization() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let mut oversized_event_id = workspace_root(&workspace_id, &owner);
    oversized_event_id.event_id = EventId("e".repeat(EVENT_ID_MAX_BYTES + 1));
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        &[],
        std::slice::from_ref(&oversized_event_id),
        &oversized_event_id,
        "event ID",
        EVENT_ID_MAX_BYTES + 1,
        EVENT_ID_MAX_BYTES,
    );

    let mut oversized_parent_id = workspace_root(&workspace_id, &owner);
    oversized_parent_id.event.parents = vec![EventId("p".repeat(EVENT_ID_MAX_BYTES + 1))];
    assert_payload_rejected_before_materialization(
        workspace_id.clone(),
        &[],
        std::slice::from_ref(&oversized_parent_id),
        &oversized_parent_id,
        "parent event ID",
        EVENT_ID_MAX_BYTES + 1,
        EVENT_ID_MAX_BYTES,
    );

    let oversized_author = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        DeviceId("d".repeat(DEVICE_ID_MAX_BYTES + 1)),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    assert_payload_rejected_before_materialization(
        workspace_id,
        &[],
        std::slice::from_ref(&oversized_author),
        &oversized_author,
        "author device ID",
        DEVICE_ID_MAX_BYTES + 1,
        DEVICE_ID_MAX_BYTES,
    );
}
