use super::*;

#[test]
fn snapshot_can_render_local_plaintext_override_for_encrypted_message() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = test_device("dev_test");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));
    let body_overrides = HashMap::from([(message.event_id.0.clone(), "locally opened".to_owned())]);

    let snapshot = WorkspaceSnapshot::from_events_with_body_overrides(
        workspace_id,
        &[workspace, channel, message],
        &body_overrides,
    )
    .unwrap();

    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::EncryptedMessage
    );
    assert_eq!(snapshot.timeline[0].body, "locally opened");
    assert!(snapshot.timeline[0].encrypted);
}

#[test]
fn snapshot_includes_reaction_counts_on_message_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = test_device("dev_test");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let duplicate_reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let removal = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id.clone(),
        EventBody::ReactionRemoved {
            message_id,
            reaction: "+1".to_owned(),
        },
    ));

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id.clone(),
        &[
            workspace.clone(),
            channel.clone(),
            message.clone(),
            reaction.clone(),
            duplicate_reaction.clone(),
        ],
    )
    .unwrap();

    assert_eq!(snapshot.timeline[0].reactions.get("+1"), Some(&1));
    assert_eq!(snapshot.timeline[0].reaction_count, 1);
    assert!(snapshot.timeline[0].my_reactions.is_empty());

    let device_snapshot = WorkspaceSnapshot::from_events_for_device(
        workspace_id.clone(),
        &[
            workspace.clone(),
            channel.clone(),
            message.clone(),
            reaction.clone(),
            duplicate_reaction.clone(),
        ],
        &device_id,
    )
    .unwrap();
    assert_eq!(
        device_snapshot.timeline[0].my_reactions,
        vec!["+1".to_owned()]
    );
    assert_eq!(device_snapshot.timeline[0].reaction_count, 1);

    let device_snapshot_after_removal = WorkspaceSnapshot::from_events_for_device(
        workspace_id.clone(),
        &[
            workspace.clone(),
            channel.clone(),
            message.clone(),
            reaction.clone(),
            duplicate_reaction.clone(),
            removal.clone(),
        ],
        &device_id,
    )
    .unwrap();
    assert!(
        device_snapshot_after_removal.timeline[0]
            .my_reactions
            .is_empty()
    );

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[
            workspace,
            channel,
            message,
            reaction,
            duplicate_reaction,
            removal,
        ],
    )
    .unwrap();
    assert_eq!(snapshot.timeline[0].reactions.get("+1"), None);
    assert_eq!(snapshot.timeline[0].reaction_count, 0);
}

#[test]
fn snapshot_caps_reaction_rows_and_preserves_count() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let owner = test_device("dev_owner");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "reaction fanout".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let local_reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "zz-local".to_owned(),
        },
    ));
    let remote_reaction_count = MAX_TIMELINE_REACTION_SNAPSHOT_ROWS + 4;
    let mut events = vec![workspace, channel, message, local_reaction];
    for index in 0..remote_reaction_count {
        let peer = test_device(&format!("dev_peer_{index:02}"));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: peer.clone(),
                role: WorkspaceRole::Member,
            },
        )));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            peer,
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: format!("r_{index:02}"),
            },
        )));
    }

    let snapshot =
        WorkspaceSnapshot::from_events_for_device(workspace_id, &events, &owner).unwrap();
    let row = &snapshot.timeline[0];

    assert_eq!(
        row.reaction_count,
        remote_reaction_count + 1,
        "full distinct reaction count should be preserved"
    );
    assert_eq!(row.reactions.len(), MAX_TIMELINE_REACTION_SNAPSHOT_ROWS);
    assert_eq!(row.my_reactions, vec!["zz-local".to_owned()]);
    assert!(row.reactions.contains_key("zz-local"));
    assert!(!row.reactions.contains_key("r_11"));
}

#[test]
fn snapshot_includes_attachment_metadata_on_message_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = test_device("dev_test");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: vec![AttachmentRef {
                blob_hash: "b".repeat(64),
                media_type: "text/plain".to_owned(),
                byte_len: 42,
                display_name: "note.txt".to_owned(),
                attachment_id: "att_snapshot_0".to_owned(),
                encryption: Some(EncryptedBlobRef {
                    mode: PayloadEncryption::Aes256GcmSiv,
                    key_id: "workspace-key-1".to_owned(),
                    nonce: vec![1; 12],
                    aad: b"attachment aad".to_vec(),
                    plaintext_byte_len: 17,
                }),
            }],
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, channel, message]).unwrap();

    assert_eq!(snapshot.timeline[0].attachments.len(), 1);
    assert_eq!(snapshot.timeline[0].attachment_count, 1);
    assert_eq!(
        snapshot.timeline[0].attachments[0].attachment_id,
        "att_snapshot_0"
    );
    assert_eq!(snapshot.timeline[0].attachments[0].display_name, "note.txt");
    assert_eq!(snapshot.timeline[0].attachments[0].media_type, "text/plain");
    assert_eq!(snapshot.timeline[0].attachments[0].byte_len, 42);
    assert!(snapshot.timeline[0].attachments[0].encrypted);
    assert_eq!(
        snapshot.timeline[0].attachments[0].local_blob_available,
        None
    );
}

#[test]
fn snapshot_caps_timeline_attachment_rows_and_preserves_count() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = test_device("dev_test");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
    let attachment_count = MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS + 3;
    let attachments = (0..attachment_count)
        .map(|index| AttachmentRef {
            blob_hash: format!("{index:064x}"),
            media_type: "application/octet-stream".to_owned(),
            byte_len: u64::try_from(index).unwrap_or(u64::MAX),
            display_name: format!("file-{index:02}.bin"),
            attachment_id: format!("att_capped_{index:02}"),
            encryption: None,
        })
        .collect::<Vec<_>>();
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id,
            markdown: "many files".to_owned(),
            attachments,
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, channel, message]).unwrap();

    assert_eq!(snapshot.timeline[0].attachment_count, attachment_count);
    assert_eq!(
        snapshot.timeline[0].attachments.len(),
        MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS
    );
    assert_eq!(
        snapshot.timeline[0].attachments[0].attachment_id,
        "att_capped_00"
    );
    assert_eq!(
        snapshot.timeline[0].attachments[MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS - 1].attachment_id,
        format!(
            "att_capped_{:02}",
            MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS - 1
        )
    );
}

#[test]
fn snapshot_counts_unread_messages_for_reader_device() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let reader = test_device("dev_reader");
    let peer = test_device("dev_peer");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let invite_peer = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::MemberInvited {
            invitee_device_id: peer.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let first_peer_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        peer.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "first unread".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let read_marker = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        reader.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: channel_id.clone(),
            event_id: first_peer_message.event_id.clone(),
        },
    ));
    let second_peer_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        peer,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "second unread".to_owned(),
            attachments: Vec::new(),
        },
    ));

    let keyless = WorkspaceSnapshot::from_events(
        workspace_id.clone(),
        &[
            workspace.clone(),
            channel.clone(),
            invite_peer.clone(),
            first_peer_message.clone(),
            second_peer_message.clone(),
        ],
    )
    .unwrap();
    let unread_before_marker = WorkspaceSnapshot::from_events_for_device(
        workspace_id.clone(),
        &[
            workspace.clone(),
            channel.clone(),
            invite_peer.clone(),
            first_peer_message.clone(),
            second_peer_message.clone(),
        ],
        &reader,
    )
    .unwrap();
    let unread_after_marker = WorkspaceSnapshot::from_events_for_device(
        workspace_id,
        &[
            workspace,
            channel,
            invite_peer,
            first_peer_message,
            read_marker,
            second_peer_message,
        ],
        &reader,
    )
    .unwrap();

    assert_eq!(keyless.channels[0].unread_count, 0);
    assert_eq!(unread_before_marker.channels[0].unread_count, 2);
    assert_eq!(unread_after_marker.channels[0].unread_count, 1);
}

#[test]
fn snapshot_counts_unread_messages_across_channels() {
    let workspace_id = WorkspaceId::new();
    let alpha_channel_id = ChannelId::new();
    let beta_channel_id = ChannelId::new();
    let reader = test_device("dev_reader");
    let peer = test_device("dev_peer");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::ChannelCreated {
            channel_id: alpha_channel_id.clone(),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::ChannelCreated {
            channel_id: beta_channel_id.clone(),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let invite_peer = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::MemberInvited {
            invitee_device_id: peer.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let first_alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(alpha_channel_id.clone()),
        peer.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "read alpha".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let first_beta = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(beta_channel_id.clone()),
        peer.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "unread beta one".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let alpha_marker = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(alpha_channel_id.clone()),
        reader.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: alpha_channel_id.clone(),
            event_id: first_alpha.event_id.clone(),
        },
    ));
    let second_alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(alpha_channel_id),
        peer.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "unread alpha".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let own_beta = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(beta_channel_id.clone()),
        reader.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "own beta".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let second_beta = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(beta_channel_id),
        peer,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "unread beta two".to_owned(),
            attachments: Vec::new(),
        },
    ));

    let expected_events = [
        vec![second_alpha.event_id.0.clone()],
        vec![
            first_beta.event_id.0.clone(),
            second_beta.event_id.0.clone(),
        ],
    ];
    let snapshot = WorkspaceSnapshot::from_events_for_device(
        workspace_id,
        &[
            workspace,
            alpha,
            beta,
            invite_peer,
            first_alpha,
            first_beta,
            alpha_marker,
            second_alpha,
            own_beta,
            second_beta,
        ],
        &reader,
    )
    .unwrap();
    let unread_by_name = snapshot
        .channels
        .iter()
        .map(|channel| (channel.name.as_str(), channel.unread_count))
        .collect::<HashMap<_, _>>();
    let latest_preview_by_name = snapshot
        .channels
        .iter()
        .map(|channel| {
            (
                channel.name.as_str(),
                channel
                    .latest_activity
                    .as_ref()
                    .map(|activity| activity.preview.as_str()),
            )
        })
        .collect::<HashMap<_, _>>();

    for (name, expected) in ["alpha", "beta"].into_iter().zip(expected_events) {
        let channel = snapshot
            .channels
            .iter()
            .find(|channel| channel.name == name)
            .unwrap();
        let events = channel
            .unread_notification_events
            .iter()
            .map(|event| event.event_id.clone())
            .collect::<Vec<_>>();
        assert_eq!(events, expected);
    }
    assert_eq!(unread_by_name.get("alpha"), Some(&1));
    assert_eq!(unread_by_name.get("beta"), Some(&2));
    assert_eq!(
        latest_preview_by_name.get("alpha"),
        Some(&Some("unread alpha"))
    );
    assert_eq!(
        latest_preview_by_name.get("beta"),
        Some(&Some("unread beta two"))
    );
}

#[test]
fn reader_snapshot_hides_private_channel_until_granted() {
    let workspace_id = WorkspaceId::new();
    let public_channel_id = ChannelId::new();
    let private_channel_id = ChannelId::new();
    let owner = test_device("dev_owner");
    let member = test_device("dev_member");
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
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
    let private_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "private plan".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let grant = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));

    let hidden = WorkspaceSnapshot::from_events_for_device(
        workspace_id.clone(),
        &[
            workspace.clone(),
            invite.clone(),
            public_channel.clone(),
            private_channel.clone(),
            private_message.clone(),
        ],
        &member,
    )
    .unwrap();
    let visible = WorkspaceSnapshot::from_events_for_device(
        workspace_id,
        &[
            workspace,
            invite,
            public_channel,
            private_channel,
            grant,
            private_message,
        ],
        &member,
    )
    .unwrap();

    assert_eq!(hidden.channels.len(), 1);
    assert_eq!(hidden.channels[0].channel_id, public_channel_id.0);
    assert_eq!(hidden.channels[0].member_count, 2);
    assert!(hidden.timeline.is_empty());
    assert_eq!(visible.channels.len(), 2);
    let visible_private = visible
        .channels
        .iter()
        .find(|channel| channel.channel_id == private_channel_id.0)
        .expect("private channel should be visible after grant");
    assert!(visible_private.is_private);
    assert_eq!(visible_private.member_count, 2);
    assert!(visible_private.member_device_ids.contains(&owner.0));
    assert!(visible_private.member_device_ids.contains(&member.0));
    assert_eq!(visible.timeline[0].body, "private plan");
}

#[test]
fn channel_snapshot_includes_private_access_history() {
    let workspace_id = WorkspaceId("wrk_access_history".to_owned());
    let private_channel_id = ChannelId("chn_strategy".to_owned());
    let owner = test_device("dev_owner");
    let member = test_device("dev_member");
    let workspace = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft Labs".to_owned(),
            },
        ),
        1_000,
    );
    let owner_profile = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Ayo".to_owned(),
                avatar_id: String::new(),
            },
        ),
        1_100,
    );
    let member_invite = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: member.clone(),
                role: WorkspaceRole::Member,
            },
        ),
        1_200,
    );
    let member_profile = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            member.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Rina".to_owned(),
                avatar_id: String::new(),
            },
        ),
        1_300,
    );
    let private_channel = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: private_channel_id.clone(),
                name: "strategy".to_owned(),
                is_private: true,
            },
        ),
        1_400,
    );
    let grant = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelMemberAdded {
                channel_id: private_channel_id.clone(),
                member_device_id: member.clone(),
            },
        ),
        1_500,
    );
    let mut secure_add_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id: private_channel_id.clone(),
            invitee_device_id: member.clone(),
            invitee_key_package_id: DeviceKeyPackageId("dkp_member".to_owned()),
            invitee_key_package_ref: "ref_member".to_owned(),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_strategy".to_owned(),
            epoch: 2,
            commit: vec![1, 2, 3],
            welcome: vec![4, 5, 6],
            ratchet_tree: vec![7, 8, 9],
        },
    );
    secure_add_signable.parents = vec![grant.event_id.clone()];
    let secure_add = timestamped_event(secure_add_signable, 1_520);
    let mut secure_self_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::OpenMlsChannelGroupSelfUpdated {
            channel_id: private_channel_id.clone(),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_strategy".to_owned(),
            epoch: 3,
            commit: vec![10, 11, 12],
            ratchet_tree: vec![13, 14, 15],
        },
    );
    secure_self_signable.parents = vec![secure_add.event_id.clone()];
    let secure_self = timestamped_event(secure_self_signable, 1_540);
    let mut secure_remove_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id: private_channel_id.clone(),
            removed_device_id: member.clone(),
            protocol: "openmls".to_owned(),
            ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
            group_id: "grp_strategy".to_owned(),
            epoch: 4,
            commit: vec![16, 17, 18],
            ratchet_tree: vec![19, 20, 21],
        },
    );
    secure_remove_signable.parents = vec![secure_self.event_id.clone()];
    let secure_remove = timestamped_event(secure_remove_signable, 1_560);
    let mut rotation_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel {
                channel_id: private_channel_id.clone(),
            },
            epoch: 2,
            key_id: "channel-key-2".to_owned(),
            previous_key_id: Some("channel-key-1".to_owned()),
            algorithm: "xchacha20poly1305".to_owned(),
        },
    );
    rotation_signable.parents = vec![secure_remove.event_id.clone()];
    let rotation = timestamped_event(rotation_signable, 1_600);
    let mut removal_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberRemoved {
            channel_id: private_channel_id.clone(),
            member_device_id: member,
        },
    );
    removal_signable.parents = vec![rotation.event_id.clone()];
    let removal = timestamped_event(removal_signable, 1_700);

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[
            workspace,
            owner_profile,
            member_invite,
            member_profile,
            private_channel,
            grant,
            secure_add,
            secure_self,
            secure_remove,
            rotation,
            removal,
        ],
    )
    .unwrap();

    let private_channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == private_channel_id.0)
        .expect("private channel should be visible to owner snapshot");
    assert!(!private_channel.local_content_ready);
    assert_eq!(private_channel.access_state, "unknown");
    let titles = private_channel
        .access_history
        .iter()
        .map(|row| row.title.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        titles,
        vec![
            "Access removed",
            "Message protection refreshed",
            "Private-room access removed",
            "Private-room access refreshed",
            "Room key prepared",
            "Room membership added",
            "Private room created",
        ]
    );
    assert_eq!(private_channel.access_history[0].kind, "removed");
    assert_eq!(
        private_channel.access_history[0]
            .actor_display_name
            .as_deref(),
        Some("Ayo")
    );
    assert_eq!(
        private_channel.access_history[0]
            .target_display_name
            .as_deref(),
        Some("Rina")
    );
    assert_eq!(
        private_channel.access_history[0].detail,
        "Rina can no longer read new messages after message protection is refreshed."
    );
    assert_eq!(
        private_channel.access_history[1].detail,
        "New private messages use refreshed protection."
    );
    assert_eq!(
        private_channel.access_history[2].detail,
        "Rina was removed from updated private-room access."
    );
    assert_eq!(
        private_channel.access_history[3].detail,
        "This device refreshed its private-room access."
    );
    assert_eq!(
        private_channel.access_history[4].detail,
        "A message key was prepared for Rina's device."
    );
}
