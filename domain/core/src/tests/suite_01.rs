use super::*;

#[test]
fn materializes_channel_and_message_events() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let message_id = MessageId::new();
    let mut state = WorkspaceState::new(workspace_id.clone());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));

    state.apply(&root).unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        )))
        .unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id),
            device_id,
            EventBody::MessageCreated {
                message_id: message_id.clone(),
                markdown: "hello".to_owned(),
                attachments: Vec::new(),
            },
        )))
        .unwrap();

    assert_eq!(state.channels.len(), 1);
    assert_eq!(state.messages[&message_id].markdown, "hello");
}

#[test]
fn materializes_channel_details_updates() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let private_channel_id = ChannelId::new();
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
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let rename = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::ChannelDetailsUpdated {
            channel_id: channel_id.clone(),
            name: Some("launch-room".to_owned()),
            topic: Some("Launch planning and decisions".to_owned()),
            archived: None,
        },
    ));
    let private_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: private_channel_id.clone(),
            name: "private".to_owned(),
            is_private: true,
        },
    ));
    let private_rename = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::ChannelDetailsUpdated {
            channel_id: private_channel_id.clone(),
            name: Some("blocked".to_owned()),
            topic: None,
            archived: None,
        },
    ));
    let empty_update = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelDetailsUpdated {
            channel_id: channel_id.clone(),
            name: None,
            topic: None,
            archived: None,
        },
    ));
    let archive = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::ChannelDetailsUpdated {
            channel_id: channel_id.clone(),
            name: None,
            topic: None,
            archived: Some(true),
        },
    ));

    assert!(
        authorize_event_with_history(&[root.clone(), invite.clone(), channel.clone()], &rename)
            .is_ok()
    );
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), invite.clone(), private_channel.clone()],
            &private_rename
        ),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: private_channel_id,
            device_id: member,
        })
    );
    assert_payload_required(
        authorize_event_with_history(&[root.clone(), channel.clone()], &empty_update).unwrap_err(),
        "channel details",
    );
    assert!(
        authorize_event_with_history(
            &[
                root.clone(),
                invite.clone(),
                channel.clone(),
                rename.clone()
            ],
            &archive
        )
        .is_ok()
    );

    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root, invite, channel, rename, archive])
        .unwrap();
    let channel = state.channels.get(&channel_id).unwrap();
    assert_eq!(channel.name, "launch-room");
    assert_eq!(channel.topic, "Launch planning and decisions");
    assert!(channel.archived);
}

#[test]
fn materializes_reactions_once_per_author_device() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let message_id = MessageId::new();
    let mut state = WorkspaceState::new(workspace_id.clone());

    for event in [
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: member.clone(),
                role: WorkspaceRole::Member,
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::MessageCreated {
                message_id: message_id.clone(),
                markdown: "reactable".to_owned(),
                attachments: Vec::new(),
            },
        ),
    ] {
        state.apply(&signed(event)).unwrap();
    }

    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    assert_eq!(state.messages[&message_id].reactions.get("+1"), Some(&1));
    assert_eq!(
        state.messages[&message_id].reactions_for_device(&owner),
        vec!["+1".to_owned()]
    );
    assert!(
        state.messages[&message_id]
            .reactions_for_device(&member)
            .is_empty()
    );

    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            member.clone(),
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    assert_eq!(state.messages[&message_id].reactions.get("+1"), Some(&2));
    assert_eq!(
        state.messages[&message_id].reactions_for_device(&member),
        vec!["+1".to_owned()]
    );

    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::ReactionRemoved {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::ReactionRemoved {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    assert_eq!(state.messages[&message_id].reactions.get("+1"), Some(&1));
    assert!(
        state.messages[&message_id]
            .reactions_for_device(&owner)
            .is_empty()
    );
    assert_eq!(
        state.messages[&message_id].reactions_for_device(&member),
        vec!["+1".to_owned()]
    );

    state
        .apply(&signed(SignableEvent::new(
            workspace_id,
            Some(channel_id),
            member.clone(),
            EventBody::ReactionRemoved {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        )))
        .unwrap();
    assert_eq!(state.messages[&message_id].reactions.get("+1"), None);
    assert!(
        state.messages[&message_id]
            .reactions_for_device(&member)
            .is_empty()
    );
}

#[test]
fn only_the_original_author_can_edit_or_delete_a_message() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let message_id = MessageId::new();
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
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let message = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let history = [
        root.clone(),
        invite.clone(),
        channel.clone(),
        message.clone(),
    ];

    let member_edit = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageEdited {
            message_id: message_id.clone(),
            markdown: "not mine".to_owned(),
        },
    ));
    let member_encrypted_edit = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageEditedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: SealedPayload {
                mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
                key_id: "key".to_owned(),
                nonce: vec![1; 12],
                aad: Vec::new(),
                bytes: vec![2; 16],
            },
        },
    ));
    let member_delete = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageDeleted {
            message_id: message_id.clone(),
        },
    ));

    for mutation in [&member_edit, &member_encrypted_edit, &member_delete] {
        assert_eq!(
            authorize_event_with_history(&history, mutation),
            Err(AuthorizationError::MessageMutationDenied {
                message_id: message_id.clone(),
                device_id: member.clone(),
                author_device_id: owner.clone(),
            })
        );
    }

    let owner_edit = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageEdited {
            message_id: message_id.clone(),
            markdown: "updated".to_owned(),
        },
    ));
    let owner_delete = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner,
        EventBody::MessageDeleted {
            message_id: message_id.clone(),
        },
    ));
    let member_reaction = signed(SignableEvent::new(
        workspace_id,
        Some(channel_id),
        member,
        EventBody::ReactionAdded {
            message_id,
            reaction: "+1".to_owned(),
        },
    ));
    assert!(authorize_event_with_history(&history, &owner_edit).is_ok());
    assert!(authorize_event_with_history(&history, &owner_delete).is_ok());
    assert!(authorize_event_with_history(&history, &member_reaction).is_ok());
}

#[test]
fn empty_avatar_profile_updates_preserve_the_existing_selection() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let person_id = PersonId::new();
    let mut state = WorkspaceState::new(workspace_id.clone());
    let events = [
        workspace_root(&workspace_id, &owner),
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Mira".to_owned(),
                avatar_id: "relay-v1:g01:p02:c03".to_owned(),
            },
        )),
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Mira Chen".to_owned(),
                avatar_id: String::new(),
            },
        )),
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::PersonDeviceLinked {
                person_id: person_id.clone(),
                device_id: owner.clone(),
            },
        )),
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::PersonProfileUpdated {
                person_id: person_id.clone(),
                display_name: "Mira".to_owned(),
                avatar_id: "relay-v1:g04:p05:c06".to_owned(),
            },
        )),
        signed(SignableEvent::new(
            workspace_id,
            None,
            owner,
            EventBody::PersonProfileUpdated {
                person_id: person_id.clone(),
                display_name: "Mira Chen".to_owned(),
                avatar_id: String::new(),
            },
        )),
    ];
    state.apply_batch(&events).unwrap();

    let device_profile = state.profiles.values().next().unwrap();
    assert_eq!(device_profile.display_name, "Mira Chen");
    assert_eq!(device_profile.avatar_id, "relay-v1:g01:p02:c03");
    let person_profile = state.person_profiles.get(&person_id).unwrap();
    assert_eq!(person_profile.display_name, "Mira Chen");
    assert_eq!(person_profile.avatar_id, "relay-v1:g04:p05:c06");
}

#[test]
fn materializes_encrypted_message_without_plaintext() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let message_id = MessageId::new();
    let sealed_markdown = SealedPayload {
        mode: chaft_types::PayloadEncryption::Aes256GcmSiv,
        key_id: "workspace-key-1".to_owned(),
        nonce: vec![1; 12],
        aad: b"message context".to_vec(),
        bytes: b"ciphertext only".to_vec(),
    };
    let mut state = WorkspaceState::new(workspace_id.clone());

    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        )))
        .unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        )))
        .unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id,
            Some(channel_id),
            device_id,
            EventBody::MessageCreatedEncrypted {
                message_id: message_id.clone(),
                sealed_markdown: sealed_markdown.clone(),
                attachments: Vec::new(),
            },
        )))
        .unwrap();

    let message = &state.messages[&message_id];

    assert!(message.markdown.is_empty());
    assert_eq!(message.sealed_markdown, Some(sealed_markdown));
}

#[test]
fn message_reply_requires_target_in_same_channel() {
    let workspace_id = WorkspaceId::new();
    let general_id = ChannelId::new();
    let random_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let parent_message_id = MessageId::new();
    let reply_message_id = MessageId::new();
    let mut state = WorkspaceState::new(workspace_id.clone());

    for event in [
        SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::ChannelCreated {
                channel_id: general_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::ChannelCreated {
                channel_id: random_id.clone(),
                name: "random".to_owned(),
                is_private: false,
            },
        ),
        SignableEvent::new(
            workspace_id.clone(),
            Some(general_id),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: parent_message_id.clone(),
                markdown: "parent".to_owned(),
                attachments: Vec::new(),
            },
        ),
    ] {
        state.apply(&signed(event)).unwrap();
    }

    let error = state
        .apply(&signed(SignableEvent::new(
            workspace_id,
            Some(random_id.clone()),
            device_id,
            EventBody::MessageReplyCreated {
                message_id: reply_message_id,
                reply_to_message_id: parent_message_id,
                markdown: "cross-channel reply".to_owned(),
                attachments: Vec::new(),
            },
        )))
        .unwrap_err();

    assert!(matches!(
        error,
        CoreError::Authorization(AuthorizationError::ChannelMismatch { actual, .. })
            if actual == random_id
    ));
}

#[test]
fn materializes_read_marker_per_device_and_channel() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_reader".to_owned());
    let message_id = MessageId::new();
    let mut state = WorkspaceState::new(workspace_id.clone());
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
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id,
            markdown: "read through".to_owned(),
            attachments: Vec::new(),
        },
    ));

    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();
    state.apply(&message).unwrap();
    state
        .apply(&signed(SignableEvent::new(
            workspace_id,
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::ReadMarkerUpdated {
                channel_id: channel_id.clone(),
                event_id: message.event_id.clone(),
            },
        )))
        .unwrap();

    assert_eq!(
        state
            .read_markers
            .get(&device_id)
            .and_then(|channels| channels.get(&channel_id)),
        Some(&message.event_id)
    );
}

#[test]
fn apply_rejects_event_with_missing_causal_parent() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let message_id = MessageId::new();
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id,
            markdown: "partial history".to_owned(),
            attachments: Vec::new(),
        },
    );
    message.parents = vec![EventId("evt_missing_parent".to_owned())];
    let message = signed(message);
    let mut state = WorkspaceState::new(workspace_id);

    assert_eq!(
        state.apply(&message),
        Err(CoreError::MissingParents {
            event_id: message.event_id,
            missing_parent_ids: vec![EventId("evt_missing_parent".to_owned())],
        })
    );
}

#[test]
fn apply_batch_orders_ready_events_before_children() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let message_id = MessageId::new();
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let channel_event = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "child event".to_owned(),
            attachments: Vec::new(),
        },
    );
    message.parents = vec![channel_event.event_id.clone()];
    let message = signed(message);
    let mut state = WorkspaceState::new(workspace_id);

    let report = state
        .apply_batch(&[message.clone(), channel_event.clone(), channel.clone()])
        .unwrap();

    assert!(report.gaps.is_empty());
    assert_eq!(
        report.applied_events,
        vec![channel.event_id, channel_event.event_id, message.event_id]
    );
    assert_eq!(state.messages[&message_id].markdown, "child event");
}

#[test]
fn apply_batch_preserves_stable_order_across_dependency_waves() {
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
            markdown: "parent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let mut child_before = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "child before parent".to_owned(),
            attachments: Vec::new(),
        },
    );
    child_before.parents = vec![parent.event_id.clone()];
    let child_before = signed(child_before);
    let mut child_after = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "child after parent".to_owned(),
            attachments: Vec::new(),
        },
    );
    child_after.parents = vec![parent.event_id.clone()];
    let child_after = signed(child_after);
    let independent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "independent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);
    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();

    let report = state
        .apply_batch(&[
            child_before.clone(),
            parent.clone(),
            child_after.clone(),
            independent.clone(),
        ])
        .unwrap();

    assert!(report.gaps.is_empty());
    assert_eq!(
        report.applied_events,
        vec![
            parent.event_id,
            child_before.event_id,
            child_after.event_id,
            independent.event_id,
        ]
    );
}

#[test]
fn apply_batch_deduplicates_repeated_candidate_parent_dependencies() {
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
            markdown: "parent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let child_message_id = MessageId::new();
    let mut child = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: child_message_id.clone(),
            markdown: "child".to_owned(),
            attachments: Vec::new(),
        },
    );
    child.parents = vec![parent.event_id.clone(), parent.event_id.clone()];
    let child = signed(child);
    let mut state = WorkspaceState::new(workspace_id);
    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();

    let report = state.apply_batch(&[child.clone(), parent.clone()]).unwrap();

    assert!(report.gaps.is_empty());
    assert_eq!(report.applied_events, vec![parent.event_id, child.event_id]);
    assert_eq!(state.messages[&child_message_id].markdown, "child");
}

#[test]
fn apply_batch_preserves_duplicate_absent_parents_in_gap_reports() {
    const ABSENT_PARENT_COUNT: usize = 512;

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
    let available_parent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "available parent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let absent_parents = (0..ABSENT_PARENT_COUNT)
        .flat_map(|index| {
            let parent_id = EventId(format!("evt_absent_parent_{index}"));
            [parent_id.clone(), parent_id]
        })
        .collect::<Vec<_>>();
    let mut child = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "incomplete child".to_owned(),
            attachments: Vec::new(),
        },
    );
    child.parents = absent_parents.clone();
    child.parents.push(available_parent.event_id.clone());
    child.parents.push(available_parent.event_id.clone());
    let child = signed(child);
    let mut state = WorkspaceState::new(workspace_id);
    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();

    let report = state
        .apply_batch(&[child.clone(), available_parent.clone()])
        .unwrap();

    assert_eq!(report.applied_events, vec![available_parent.event_id]);
    assert_eq!(
        report.gaps,
        vec![MissingHistoryGap {
            event_id: child.event_id,
            missing_parent_ids: absent_parents,
        }]
    );
}

#[test]
fn apply_batch_reports_large_all_ready_unauthorized_batch_without_progress() {
    const EVENT_COUNT: usize = 256;

    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let outsider = DeviceId("dev_outsider".to_owned());
    let events = (0..EVENT_COUNT)
        .map(|index| {
            signed(SignableEvent::new(
                workspace_id.clone(),
                Some(channel_id.clone()),
                outsider.clone(),
                EventBody::MessageCreated {
                    message_id: MessageId::new(),
                    markdown: format!("unauthorized {index}"),
                    attachments: Vec::new(),
                },
            ))
        })
        .collect::<Vec<_>>();
    let mut state = WorkspaceState::new(workspace_id);

    let report = state.apply_batch(&events).unwrap();

    assert!(report.applied_events.is_empty());
    assert_eq!(report.gaps.len(), EVENT_COUNT);
    let mut expected_event_ids = events
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<Vec<_>>();
    expected_event_ids.sort();
    assert_eq!(
        report
            .gaps
            .iter()
            .map(|gap| gap.event_id.clone())
            .collect::<Vec<_>>(),
        expected_event_ids
    );
    assert!(
        report
            .gaps
            .iter()
            .all(|gap| gap.missing_parent_ids.is_empty())
    );
    assert!(state.messages.is_empty());
}

#[test]
fn apply_batch_reports_large_unauthorized_batch_alongside_history_gap() {
    const EVENT_COUNT: usize = 256;

    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let outsider = DeviceId("dev_outsider".to_owned());
    let missing_parent_id = EventId("evt_missing_parent".to_owned());
    let mut gapped = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        outsider.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "gapped unauthorized".to_owned(),
            attachments: Vec::new(),
        },
    );
    gapped.parents.push(missing_parent_id.clone());
    let gapped = signed(gapped);
    let gapped_event_id = gapped.event_id.clone();
    let mut events = vec![gapped];
    events.extend((0..EVENT_COUNT).map(|index| {
        signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            outsider.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: format!("unauthorized {index}"),
                attachments: Vec::new(),
            },
        ))
    }));
    let mut state = WorkspaceState::new(workspace_id);

    let report = state.apply_batch(&events).unwrap();

    assert!(report.applied_events.is_empty());
    assert_eq!(report.gaps.len(), EVENT_COUNT + 1);
    let gapped_entry = report
        .gaps
        .iter()
        .find(|gap| gap.event_id == gapped_event_id)
        .expect("gapped event should be reported");
    assert_eq!(gapped_entry.missing_parent_ids, vec![missing_parent_id]);
    assert!(
        report
            .gaps
            .iter()
            .filter(|gap| gap.event_id != gapped_event_id)
            .all(|gap| gap.missing_parent_ids.is_empty())
    );
    assert!(state.messages.is_empty());
}

#[test]
fn indexed_apply_batch_is_permutation_invariant_for_all_small_history_permutations() {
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
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let parent_message_id = MessageId::new();
    let mut parent = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: parent_message_id.clone(),
            markdown: "parent".to_owned(),
            attachments: Vec::new(),
        },
    );
    parent.parents = vec![channel.event_id.clone()];
    let parent = signed(parent);
    let reply_message_id = MessageId::new();
    let mut reply = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member,
        EventBody::MessageReplyCreated {
            message_id: reply_message_id,
            reply_to_message_id: parent_message_id.clone(),
            markdown: "reply".to_owned(),
            attachments: Vec::new(),
        },
    );
    reply.parents = vec![parent.event_id.clone()];
    let reply = signed(reply);
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::ReactionAdded {
            message_id: parent_message_id,
            reaction: "✅".to_owned(),
        },
    ));
    let events = [root, invite, channel, parent, reply, reaction];
    let mut baseline_state = WorkspaceState::new(workspace_id.clone());
    let baseline_report = baseline_state.apply_batch(&events).unwrap();
    assert!(baseline_report.gaps.is_empty());
    assert_eq!(baseline_report.applied_events.len(), events.len());

    let mut order = (0..events.len()).collect::<Vec<_>>();

    loop {
        let batch = order
            .iter()
            .map(|event_index| events[*event_index].clone())
            .collect::<Vec<_>>();
        let mut actual_state = WorkspaceState::new(workspace_id.clone());
        let actual_report = actual_state.apply_batch(&batch).unwrap();

        assert_eq!(actual_report, baseline_report, "batch order {order:?}");
        assert_eq!(
            actual_state.applied_events, baseline_state.applied_events,
            "batch order {order:?}"
        );
        assert_eq!(
            actual_state.channels, baseline_state.channels,
            "batch order {order:?}"
        );
        assert_eq!(
            actual_state.messages, baseline_state.messages,
            "batch order {order:?}"
        );
        assert_eq!(
            actual_state.members, baseline_state.members,
            "batch order {order:?}"
        );

        if !advance_permutation(&mut order) {
            break;
        }
    }
}

#[test]
fn apply_batch_materializes_large_reverse_causal_chain() {
    const EVENT_COUNT: usize = 512;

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
    let mut events = Vec::with_capacity(EVENT_COUNT);
    let mut expected_event_ids = Vec::with_capacity(EVENT_COUNT);
    let mut parent_id = channel.event_id.clone();
    for index in 0..EVENT_COUNT {
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: format!("message {index}"),
                attachments: Vec::new(),
            },
        );
        event.parents = vec![parent_id];
        let event = signed(event);
        parent_id = event.event_id.clone();
        expected_event_ids.push(event.event_id.clone());
        events.push(event);
    }
    events.reverse();
    let mut state = WorkspaceState::new(workspace_id);
    state.apply(&root).unwrap();
    state.apply(&channel).unwrap();

    let report = state.apply_batch(&events).unwrap();

    assert!(report.gaps.is_empty());
    assert_eq!(report.applied_events, expected_event_ids);
    assert_eq!(state.messages.len(), EVENT_COUNT);
}

#[test]
fn apply_batch_reports_unauthorized_ready_events_without_rendering_them() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let outsider = DeviceId("dev_outsider".to_owned());
    let message_id = MessageId::new();
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        outsider,
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "do not render".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);

    let report = state.apply_batch(std::slice::from_ref(&message)).unwrap();

    assert!(report.applied_events.is_empty());
    assert_eq!(
        report.gaps,
        vec![MissingHistoryGap {
            event_id: message.event_id,
            missing_parent_ids: Vec::new(),
        }]
    );
    assert!(!state.messages.contains_key(&message_id));
}
