use super::*;

#[test]
fn person_profile_requires_self_signed_device_link() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let other = DeviceId("dev_other".to_owned());
    let person_id = PersonId("person_owner".to_owned());
    let other_person_id = PersonId("person_other".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite_other = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let bad_link = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        other.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: owner.clone(),
        },
    ));
    let profile_without_link = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PersonProfileUpdated {
            person_id: person_id.clone(),
            display_name: "Ayo".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let link = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: owner.clone(),
        },
    ));
    let other_claims_owner_person = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        other.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: other.clone(),
        },
    ));
    let owner_relinks_to_other_person = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PersonDeviceLinked {
            person_id: other_person_id.clone(),
            device_id: owner.clone(),
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PersonProfileUpdated {
            person_id: person_id.clone(),
            display_name: "Ayo".to_owned(),
            avatar_id: String::new(),
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root.clone(), invite_other.clone()], &bad_link),
        Err(AuthorizationError::PersonDeviceLinkDenied {
            device_id: other.clone(),
            linked_device_id: owner.clone(),
        })
    );
    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &profile_without_link),
        Err(AuthorizationError::PersonProfileUpdateDenied {
            person_id: person_id.clone(),
            device_id: owner.clone(),
        })
    );
    assert!(authorize_event_with_history(&[root.clone(), link.clone()], &profile).is_ok());
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), invite_other.clone(), link.clone()],
            &other_claims_owner_person
        ),
        Err(AuthorizationError::PersonAlreadyLinked {
            person_id: person_id.clone(),
            existing_device_id: owner.clone(),
            requested_device_id: other.clone(),
        })
    );
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), link.clone()],
            &owner_relinks_to_other_person
        ),
        Err(AuthorizationError::PersonDeviceAlreadyLinked {
            device_id: owner.clone(),
            existing_person_id: person_id.clone(),
            requested_person_id: other_person_id,
        })
    );

    let mut state = WorkspaceState::new(workspace_id.clone());
    state
        .apply_batch(&[root.clone(), link.clone(), profile.clone()])
        .unwrap();
    assert_eq!(
        state
            .person_device_links
            .get(&owner)
            .map(|link| link.person_id.clone()),
        Some(person_id.clone())
    );
    assert_eq!(
        state
            .person_profiles
            .get(&person_id)
            .map(|profile| profile.display_name.as_str()),
        Some("Ayo")
    );

    let (snapshot, _) =
        trust_snapshot_for_event_from_events(workspace_id, &[root, link], &profile).unwrap();
    assert_eq!(snapshot.person_device_links.len(), 1);
    assert!(authorize_event_with_trust_snapshot(&snapshot, &profile).is_ok());

    let mut duplicate_person_snapshot = sample_trust_snapshot();
    duplicate_person_snapshot.person_device_links = vec![
        TrustSnapshotPersonDeviceLink {
            person_id: PersonId("person_shared".to_owned()),
            device_id: duplicate_person_snapshot.root_author_device_id.clone(),
        },
        TrustSnapshotPersonDeviceLink {
            person_id: PersonId("person_shared".to_owned()),
            device_id: DeviceId("dev_member".to_owned()),
        },
    ];
    assert!(matches!(
        WorkspaceAccessIndex::from_trust_snapshot(&duplicate_person_snapshot),
        Err(AuthorizationError::InvalidTrustSnapshot)
    ));
}

#[test]
fn member_removal_revokes_future_workspace_authorization() {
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
    let removal = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberRemoved {
            removed_device_id: member.clone(),
        },
    ));
    let member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "after removal".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let mut state = WorkspaceState::new(workspace_id.clone());
    let history = vec![
        root.clone(),
        invite.clone(),
        channel.clone(),
        removal.clone(),
    ];

    state.apply(&root).unwrap();
    state.apply(&invite).unwrap();
    state.apply(&channel).unwrap();
    assert!(state.members.contains_key(&member));
    state.apply(&removal).unwrap();

    assert!(!state.members.contains_key(&member));
    assert_eq!(
        authorize_event_with_history(&history, &member_message),
        Err(AuthorizationError::NotAMember {
            device_id: member.clone()
        })
    );

    let (snapshot, _) = trust_snapshot_from_events(workspace_id, &history).unwrap();
    assert!(!snapshot.roles.iter().any(|role| role.device_id == member));
}

#[test]
fn root_workspace_owner_cannot_be_removed() {
    let workspace_id = WorkspaceId::new();
    let root_owner = DeviceId("dev_root_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let other_admin = DeviceId("dev_other_admin".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        root_owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        root_owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let invite_other_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        root_owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other_admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let remove_root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberRemoved {
            removed_device_id: root_owner.clone(),
        },
    ));
    let remove_other_admin_by_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::MemberRemoved {
            removed_device_id: other_admin.clone(),
        },
    ));
    let remove_admin_by_owner = signed(SignableEvent::new(
        workspace_id,
        None,
        root_owner.clone(),
        EventBody::MemberRemoved {
            removed_device_id: other_admin,
        },
    ));

    assert_eq!(
        authorize_event_with_history(
            &[
                root.clone(),
                invite_admin.clone(),
                invite_other_admin.clone()
            ],
            &remove_root
        ),
        Err(AuthorizationError::WorkspaceRootCannotBeRemoved {
            device_id: root_owner.clone()
        })
    );
    assert_eq!(
        authorize_event_with_history(
            &[
                root.clone(),
                invite_admin.clone(),
                invite_other_admin.clone()
            ],
            &remove_other_admin_by_admin
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Admin,
            action: "manage_privileged_roles"
        })
    );
    assert!(
        authorize_event_with_history(
            &[root, invite_admin, invite_other_admin],
            &remove_admin_by_owner
        )
        .is_ok()
    );
}

#[test]
fn channel_member_removal_revokes_future_private_channel_access() {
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
            name: "strategy".to_owned(),
            is_private: true,
        },
    ));
    let grant = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let removal = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelMemberRemoved {
            channel_id: channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let member_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "after channel removal".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let history = vec![root, invite, channel, grant, removal];

    assert_eq!(
        authorize_event_with_history(&history, &member_message),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: channel_id.clone(),
            device_id: member.clone()
        })
    );

    let (snapshot, _) = trust_snapshot_from_events(workspace_id, &history).unwrap();
    let channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id)
        .unwrap();
    assert!(!channel.member_device_ids.contains(&member));
}

#[test]
fn trust_snapshot_matches_history_for_removed_private_channel_creator() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let invite_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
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
    let grant_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: admin.clone(),
        },
    ));
    let remove_owner_from_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::ChannelMemberRemoved {
            channel_id: channel_id.clone(),
            member_device_id: owner.clone(),
        },
    ));
    let owner_message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "after channel removal".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let history = vec![
        root,
        invite_admin,
        channel,
        grant_admin,
        remove_owner_from_channel,
    ];

    assert_eq!(
        authorize_event_with_history(&history, &owner_message),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id: channel_id.clone(),
            device_id: owner.clone()
        })
    );

    let (snapshot, _) = trust_snapshot_from_events(workspace_id, &history).unwrap();
    let channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id)
        .unwrap();
    assert!(!channel.member_device_ids.contains(&owner));
    assert_eq!(
        authorize_event_with_trust_snapshot(&snapshot, &owner_message),
        Err(AuthorizationError::PrivateChannelAccessDenied {
            channel_id,
            device_id: owner,
        })
    );
}

#[test]
fn trust_snapshot_for_event_omits_unrelated_channels_messages_and_roles() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let author = DeviceId("dev_author".to_owned());
    let bystander = DeviceId("dev_bystander".to_owned());
    let target_channel_id = ChannelId("chn_target".to_owned());
    let unrelated_channel_id = ChannelId("chn_unrelated".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_author = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: author.clone(),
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
    let target_channel = public_channel(&workspace_id, &owner, &target_channel_id);
    let unrelated_channel = public_channel(&workspace_id, &owner, &unrelated_channel_id);
    let target_message = plaintext_message(
        &workspace_id,
        &target_channel_id,
        &author,
        &MessageId("msg_target".to_owned()),
    );
    let unrelated_message = plaintext_message(
        &workspace_id,
        &unrelated_channel_id,
        &bystander,
        &MessageId("msg_unrelated".to_owned()),
    );
    let history = vec![
        root.clone(),
        invite_author,
        invite_bystander,
        target_channel,
        unrelated_channel,
        unrelated_message.clone(),
    ];

    let (snapshot, root_event) =
        trust_snapshot_for_event_from_events(workspace_id, &history, &target_message).unwrap();

    assert_eq!(root_event.event_id, root.event_id);
    assert_eq!(snapshot.roles.len(), 1);
    assert_eq!(snapshot.roles[0].device_id, author);
    assert_eq!(snapshot.channels.len(), 1);
    assert_eq!(snapshot.channels[0].channel_id, target_channel_id);
    assert!(snapshot.messages.is_empty());
    assert!(snapshot.event_channels.is_empty());
    assert!(authorize_event_with_trust_snapshot(&snapshot, &target_message).is_ok());
    assert!(authorize_event_with_trust_snapshot(&snapshot, &unrelated_message).is_err());
}

#[test]
fn trust_snapshot_for_event_keeps_message_and_event_targets() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let channel_id = ChannelId("chn_general".to_owned());
    let message_id = MessageId("msg_original".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let original_message = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let read_marker = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: channel_id.clone(),
            event_id: original_message.event_id.clone(),
        },
    ));
    let history = vec![
        root,
        channel,
        original_message.clone(),
        reaction.clone(),
        read_marker.clone(),
    ];

    let (reaction_snapshot, _) =
        trust_snapshot_for_event_from_events(workspace_id.clone(), &history, &reaction).unwrap();
    assert_eq!(reaction_snapshot.channels.len(), 1);
    assert_eq!(reaction_snapshot.channels[0].channel_id, channel_id);
    assert_eq!(reaction_snapshot.messages.len(), 1);
    assert_eq!(reaction_snapshot.messages[0].message_id, message_id);
    assert!(reaction_snapshot.event_channels.is_empty());
    assert!(authorize_event_with_trust_snapshot(&reaction_snapshot, &reaction).is_ok());

    let (read_snapshot, _) =
        trust_snapshot_for_event_from_events(workspace_id, &history, &read_marker).unwrap();
    assert_eq!(read_snapshot.channels.len(), 1);
    assert_eq!(read_snapshot.event_channels.len(), 1);
    assert_eq!(
        read_snapshot.event_channels[0].event_id,
        original_message.event_id
    );
    assert!(read_snapshot.messages.is_empty());
    assert!(authorize_event_with_trust_snapshot(&read_snapshot, &read_marker).is_ok());
}

#[test]
fn trust_snapshot_for_private_channel_event_keeps_author_membership() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId("chn_strategy".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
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
    let grant_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let member_message = plaintext_message(
        &workspace_id,
        &channel_id,
        &member,
        &MessageId("msg_private".to_owned()),
    );
    let history = vec![root, invite_member, private_channel, grant_member];

    let (snapshot, _) =
        trust_snapshot_for_event_from_events(workspace_id, &history, &member_message).unwrap();

    assert_eq!(snapshot.roles.len(), 1);
    assert_eq!(snapshot.roles[0].device_id, member);
    assert_eq!(snapshot.channels.len(), 1);
    assert!(snapshot.channels[0].is_private);
    assert!(snapshot.channels[0].member_device_ids.contains(&member));
    assert!(authorize_event_with_trust_snapshot(&snapshot, &member_message).is_ok());
}

#[test]
fn trust_snapshot_for_events_scopes_batch_dependencies() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let author = DeviceId("dev_author".to_owned());
    let bystander = DeviceId("dev_bystander".to_owned());
    let target_channel_id = ChannelId("chn_target".to_owned());
    let unrelated_channel_id = ChannelId("chn_unrelated".to_owned());
    let target_message_id = MessageId("msg_target".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_author = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: author.clone(),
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
    let target_channel = public_channel(&workspace_id, &owner, &target_channel_id);
    let unrelated_channel = public_channel(&workspace_id, &owner, &unrelated_channel_id);
    let target_message = plaintext_message(
        &workspace_id,
        &target_channel_id,
        &author,
        &target_message_id,
    );
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(target_channel_id.clone()),
        author.clone(),
        EventBody::ReactionAdded {
            message_id: target_message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let read_marker = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(target_channel_id.clone()),
        author.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: target_channel_id.clone(),
            event_id: target_message.event_id.clone(),
        },
    ));
    let unrelated_message = plaintext_message(
        &workspace_id,
        &unrelated_channel_id,
        &bystander,
        &MessageId("msg_unrelated".to_owned()),
    );
    let new_target_message = plaintext_message(
        &workspace_id,
        &target_channel_id,
        &author,
        &MessageId("msg_new_target".to_owned()),
    );
    let history = vec![
        root,
        invite_author,
        invite_bystander,
        target_channel,
        unrelated_channel,
        target_message.clone(),
        reaction.clone(),
        read_marker.clone(),
        unrelated_message.clone(),
    ];
    let targets = vec![new_target_message, reaction, read_marker];

    let (snapshot, _) =
        trust_snapshot_for_events_from_events(workspace_id, &history, &targets).unwrap();

    assert_eq!(snapshot.roles.len(), 1);
    assert_eq!(snapshot.roles[0].device_id, author);
    assert_eq!(snapshot.channels.len(), 1);
    assert_eq!(snapshot.channels[0].channel_id, target_channel_id);
    assert_eq!(snapshot.messages.len(), 1);
    assert_eq!(snapshot.messages[0].message_id, target_message_id);
    assert_eq!(snapshot.event_channels.len(), 1);
    assert_eq!(snapshot.event_channels[0].event_id, target_message.event_id);
    for target in targets {
        assert!(authorize_event_with_trust_snapshot(&snapshot, &target).is_ok());
    }
    assert!(authorize_event_with_trust_snapshot(&snapshot, &unrelated_message).is_err());
}

#[test]
fn trust_snapshot_rejects_duplicate_or_root_role_entries() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.roles.push(snapshot.roles[0].clone());
    assert_invalid_trust_snapshot(snapshot);

    let mut snapshot = sample_trust_snapshot();
    snapshot.roles.push(TrustSnapshotRole {
        device_id: snapshot.root_author_device_id.clone(),
        role: WorkspaceRole::Guest,
    });
    assert_invalid_trust_snapshot(snapshot);
}

#[test]
fn trust_snapshot_rejects_duplicate_snapshot_indexes() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.channels.push(snapshot.channels[0].clone());
    assert_invalid_trust_snapshot(snapshot);

    let mut snapshot = sample_trust_snapshot();
    snapshot.messages.push(snapshot.messages[0].clone());
    assert_invalid_trust_snapshot(snapshot);

    let mut snapshot = sample_trust_snapshot();
    snapshot
        .event_channels
        .push(snapshot.event_channels[0].clone());
    assert_invalid_trust_snapshot(snapshot);
}

#[test]
fn trust_snapshot_rejects_unknown_references() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.messages[0].channel_id = ChannelId("chn_missing".to_owned());
    assert_invalid_trust_snapshot(snapshot);

    let mut snapshot = sample_trust_snapshot();
    snapshot.event_channels[0].channel_id = ChannelId("chn_missing".to_owned());
    assert_invalid_trust_snapshot(snapshot);
}

#[test]
fn legacy_trust_snapshot_messages_allow_reactions_but_deny_mutation() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.messages[0].author_device_id = None;
    let index = WorkspaceAccessIndex::from_trust_snapshot(&snapshot).unwrap();
    let member = snapshot.roles[0].device_id.clone();
    let channel_id = snapshot.messages[0].channel_id.clone();
    let message_id = snapshot.messages[0].message_id.clone();

    let reaction = signed(SignableEvent::new(
        snapshot.workspace_id.clone(),
        Some(channel_id.clone()),
        member.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    assert!(index.authorize(&reaction).is_ok());

    let edit = signed(SignableEvent::new(
        snapshot.workspace_id,
        Some(channel_id),
        member,
        EventBody::MessageEdited {
            message_id: message_id.clone(),
            markdown: "legacy author unknown".to_owned(),
        },
    ));
    assert_eq!(
        index.authorize(&edit),
        Err(AuthorizationError::MessageAuthorUnknown { message_id })
    );
}

#[test]
fn trust_snapshot_accepts_historical_message_authors_who_are_no_longer_members() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.messages[0].author_device_id =
        Some(DeviceId("dev_removed_historical_author".to_owned()));
    assert!(WorkspaceAccessIndex::from_trust_snapshot(&snapshot).is_ok());
}

#[test]
fn trust_snapshot_rejects_unknown_or_duplicate_channel_members() {
    let mut snapshot = sample_trust_snapshot();
    snapshot.channels[0]
        .member_device_ids
        .push(DeviceId("dev_unknown".to_owned()));
    assert_invalid_trust_snapshot(snapshot);

    let mut snapshot = sample_trust_snapshot();
    let member = snapshot.channels[0].member_device_ids[0].clone();
    snapshot.channels[0].member_device_ids.push(member);
    assert_invalid_trust_snapshot(snapshot);
}

#[test]
fn authorization_history_is_order_independent() {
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

    assert!(authorize_event_with_history(&[invite, channel, root], &message).is_ok());
}

#[test]
fn authorized_message_requires_existing_channel() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let missing_channel_id = ChannelId::new();
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id,
        Some(missing_channel_id.clone()),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "wrong channel".to_owned(),
            attachments: Vec::new(),
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root], &message),
        Err(AuthorizationError::ChannelNotFound {
            channel_id: missing_channel_id
        })
    );
}

#[test]
fn message_actions_require_existing_message_and_channel_match() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let other_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let message_id = MessageId::new();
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
    let other_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: other_channel_id.clone(),
            name: "other".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "target".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let missing_target_reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReactionAdded {
            message_id: MessageId("msg_missing".to_owned()),
            reaction: "+1".to_owned(),
        },
    ));
    let wrong_channel_reaction = signed(SignableEvent::new(
        workspace_id,
        Some(other_channel_id.clone()),
        owner,
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root.clone(), channel.clone()], &missing_target_reaction),
        Err(AuthorizationError::MessageNotFound {
            message_id: MessageId("msg_missing".to_owned())
        })
    );
    assert_eq!(
        authorize_event_with_history(
            &[root, channel, other_channel, message],
            &wrong_channel_reaction
        ),
        Err(AuthorizationError::ChannelMismatch {
            expected: channel_id,
            actual: other_channel_id,
        })
    );
}

#[test]
fn read_marker_requires_existing_channel_and_target_event() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let other_channel_id = ChannelId::new();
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
    let other_channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: other_channel_id.clone(),
            name: "other".to_owned(),
            is_private: false,
        },
    ));
    let missing_target_marker = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReadMarkerUpdated {
            channel_id: channel_id.clone(),
            event_id: EventId("evt_missing".to_owned()),
        },
    ));
    let wrong_target_marker = signed(SignableEvent::new(
        workspace_id,
        Some(channel_id.clone()),
        owner,
        EventBody::ReadMarkerUpdated {
            channel_id: channel_id.clone(),
            event_id: other_channel.event_id.clone(),
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root.clone(), channel.clone()], &missing_target_marker),
        Err(AuthorizationError::ReadMarkerTargetNotFound {
            event_id: EventId("evt_missing".to_owned())
        })
    );
    assert_eq!(
        authorize_event_with_history(&[root, channel, other_channel], &wrong_target_marker),
        Err(AuthorizationError::ChannelMismatch {
            expected: channel_id,
            actual: other_channel_id,
        })
    );
}

#[test]
fn uninvited_device_cannot_message() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let outsider = DeviceId("dev_outsider".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id,
        Some(ChannelId::new()),
        outsider.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "unauthorized".to_owned(),
            attachments: Vec::new(),
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root], &message),
        Err(AuthorizationError::NotAMember {
            device_id: outsider
        })
    );
}

#[test]
fn admin_can_invite_member_but_member_cannot_invite() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let other_admin = DeviceId("dev_other_admin".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let guest = DeviceId("dev_guest".to_owned());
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
    let member_invite_by_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let admin_invite_by_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other_admin,
            role: WorkspaceRole::Admin,
        },
    ));
    let guest_invite_by_member = signed(SignableEvent::new(
        workspace_id,
        None,
        member,
        EventBody::MemberInvited {
            invitee_device_id: guest,
            role: WorkspaceRole::Guest,
        },
    ));

    assert!(
        authorize_event_with_history(
            &[root.clone(), admin_invite.clone()],
            &member_invite_by_admin
        )
        .is_ok()
    );
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), admin_invite.clone()],
            &admin_invite_by_admin
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Admin,
            action: "manage_privileged_roles"
        })
    );
    assert_eq!(
        authorize_event_with_history(
            &[root, admin_invite, member_invite_by_admin],
            &guest_invite_by_member
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "invite_member"
        })
    );
}
