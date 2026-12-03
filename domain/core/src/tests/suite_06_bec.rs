use super::*;

#[test]
fn dom01_member_invited_cannot_demote_or_overwrite_existing_owner_or_admin() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let mut admin_demotes_owner = SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::MemberInvited {
            invitee_device_id: owner.clone(),
            role: WorkspaceRole::Guest,
        },
    );
    admin_demotes_owner.parents = vec![invite_admin.event_id.clone()];
    let admin_demotes_owner = signed(admin_demotes_owner);

    let history = [root.clone(), invite_admin.clone()];
    assert_eq!(
        authorize_event_with_history(&history, &admin_demotes_owner),
        Err(AuthorizationError::MemberAlreadyExists {
            device_id: owner.clone(),
        })
    );

    let mut state = WorkspaceState::new(workspace_id);
    let report = state
        .apply_batch(&[root, invite_admin, admin_demotes_owner.clone()])
        .unwrap();
    assert_eq!(state.members[&owner].role, WorkspaceRole::Owner);
    assert!(
        report
            .gaps
            .iter()
            .any(|gap| gap.event_id == admin_demotes_owner.event_id)
    );
}

#[test]
fn dom01_trust_snapshot_from_events_does_not_resurrect_removed_member_in_out_of_order_slice() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let bob = DeviceId("dev_bob".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let mut remove_bob = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberRemoved {
            removed_device_id: bob.clone(),
        },
    );
    remove_bob.parents = vec![invite_bob.event_id.clone()];
    let remove_bob = signed(remove_bob);

    // Raw input slice places MemberRemoved BEFORE MemberInvited.
    let out_of_order = vec![root, channel, remove_bob, invite_bob];
    let bob_post = plaintext_message(&workspace_id, &channel_id, &bob, &MessageId::new());

    assert_eq!(
        authorize_event_with_history(&out_of_order, &bob_post),
        Err(AuthorizationError::NotAMember {
            device_id: bob.clone(),
        })
    );

    let (snapshot, _) = trust_snapshot_from_events(workspace_id, &out_of_order).unwrap();
    assert!(snapshot.roles.is_empty());
    assert_eq!(snapshot.removed_device_ids, vec![bob.clone()]);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snapshot, &bob_post),
        Err(AuthorizationError::NotAMember { device_id: bob })
    );
}

#[test]
fn dom02_pruned_snapshot_blocks_duplicate_channel_message_person_invite_and_request() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId("chn_existing".to_owned());
    let message_id = MessageId("msg_existing".to_owned());
    let person_id = PersonId("person_existing".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let bob = DeviceId("dev_bob".to_owned());
    let carol = DeviceId("dev_carol".to_owned());

    let root = workspace_root(&workspace_id, &owner);
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let invite_carol = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: carol.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "secret".to_owned(),
            is_private: true,
        },
    ));
    let msg = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let link_carol = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        carol.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: carol.clone(),
        },
    ));
    let invite_rec = capability_invite(&workspace_id, &owner, "inv_existing", Some(1));
    let join_req = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_existing".to_owned(),
            requester_device_id: bob.clone(),
            display_name: "Bob".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let history = vec![
        root,
        invite_bob,
        invite_carol,
        channel,
        msg,
        link_carol,
        invite_rec,
        join_req,
    ];

    let dup_channel = public_channel(&workspace_id, &owner, &channel_id);
    let (snap_ch, _) =
        trust_snapshot_for_event_from_events(workspace_id.clone(), &history, &dup_channel).unwrap();
    assert_eq!(snap_ch.channels.len(), 1);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snap_ch, &dup_channel),
        Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        })
    );

    let dup_msg = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let (snap_msg, _) =
        trust_snapshot_for_event_from_events(workspace_id.clone(), &history, &dup_msg).unwrap();
    assert_eq!(snap_msg.messages.len(), 1);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snap_msg, &dup_msg),
        Err(AuthorizationError::MessageAlreadyCreated { message_id })
    );

    let dup_person = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        bob.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: bob.clone(),
        },
    ));
    let (snap_person, _) =
        trust_snapshot_for_event_from_events(workspace_id.clone(), &history, &dup_person).unwrap();
    assert_eq!(snap_person.person_device_links.len(), 1);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snap_person, &dup_person),
        Err(AuthorizationError::PersonAlreadyLinked {
            person_id,
            existing_device_id: carol,
            requested_device_id: bob,
        })
    );

    let dup_invite = capability_invite(&workspace_id, &owner, "inv_existing", Some(1));
    let (snap_inv, _) =
        trust_snapshot_for_event_from_events(workspace_id.clone(), &history, &dup_invite).unwrap();
    assert_eq!(snap_inv.invites.len(), 1);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snap_inv, &dup_invite),
        Err(AuthorizationError::InviteAlreadyCreated {
            invite_id: "inv_existing".to_owned(),
        })
    );

    let dup_req = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_existing".to_owned(),
            requester_device_id: DeviceId("dev_other".to_owned()),
            display_name: "Other".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let (snap_req, _) =
        trust_snapshot_for_event_from_events(workspace_id, &history, &dup_req).unwrap();
    assert_eq!(snap_req.join_requests.len(), 1);
    assert_eq!(
        authorize_event_with_trust_snapshot(&snap_req, &dup_req),
        Err(AuthorizationError::JoinRequestAlreadyCreated {
            request_id: "req_existing".to_owned(),
        })
    );
}

#[test]
fn dom03_message_uniqueness_and_self_reply_and_invite_join_request_invariants() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let bob = DeviceId("dev_bob".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let message_id = MessageId("msg_unique".to_owned());
    let alice_msg = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let bob_hijack = plaintext_message(&workspace_id, &channel_id, &bob, &message_id);
    let self_reply_id = MessageId("msg_self_reply".to_owned());
    let self_reply = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageReplyCreated {
            message_id: self_reply_id.clone(),
            reply_to_message_id: self_reply_id.clone(),
            markdown: "self".to_owned(),
            attachments: Vec::new(),
        },
    ));

    let history = vec![root.clone(), invite_bob, channel, alice_msg.clone()];
    assert_eq!(
        authorize_event_with_history(&history, &bob_hijack),
        Err(AuthorizationError::MessageAlreadyCreated {
            message_id: message_id.clone(),
        })
    );
    assert_eq!(
        authorize_event_with_history(&history, &self_reply),
        Err(AuthorizationError::SelfReplyNotAllowed {
            message_id: self_reply_id.clone(),
        })
    );
    assert_eq!(
        WorkspaceState::new(workspace_id.clone())
            .apply_batch(&[root.clone(), self_reply])
            .unwrap_err(),
        CoreError::Authorization(AuthorizationError::SelfReplyNotAllowed {
            message_id: self_reply_id,
        })
    );

    let targeted_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_targeted".to_owned(),
            invitee_device_id: bob.clone(),
            display_name: "Bob".to_owned(),
            role: WorkspaceRole::Member,
            request_id: None,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "manual".to_owned(),
        },
    ));
    let wrong_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_targeted",
        "dev_mallory",
        "req_wrong",
    );
    assert_eq!(
        authorize_event_with_history(&[root.clone(), targeted_invite.clone()], &wrong_claim),
        Err(AuthorizationError::InviteTargetMismatch {
            invite_id: "inv_targeted".to_owned(),
            expected_device_id: bob.clone(),
            actual_device_id: DeviceId("dev_mallory".to_owned()),
        })
    );

    let cap_invite = capability_invite(&workspace_id, &owner, "inv_multi", Some(2));
    let first_claim =
        capability_invite_claim(&workspace_id, &owner, "inv_multi", "dev_bob", "req_1");
    let dup_device_claim =
        capability_invite_claim(&workspace_id, &owner, "inv_multi", "dev_bob", "req_2");
    assert_eq!(
        authorize_event_with_history(&[root.clone(), cap_invite, first_claim], &dup_device_claim),
        Err(AuthorizationError::InviteAlreadyClaimed {
            invite_id: "inv_multi".to_owned(),
            invitee_device_id: bob.clone(),
            request_id: "req_2".to_owned(),
        })
    );

    let join_req = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_one_way".to_owned(),
            requester_device_id: bob,
            display_name: "Bob".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let resolve_approve = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceJoinRequestResolved {
            request_id: "req_one_way".to_owned(),
            resolution: WorkspaceJoinRequestResolution::Approved,
        },
    ));
    let resolve_decline = signed(SignableEvent::new(
        workspace_id,
        None,
        owner,
        EventBody::WorkspaceJoinRequestResolved {
            request_id: "req_one_way".to_owned(),
            resolution: WorkspaceJoinRequestResolution::Declined,
        },
    ));
    assert_eq!(
        authorize_event_with_history(&[root, join_req, resolve_approve], &resolve_decline),
        Err(AuthorizationError::JoinRequestAlreadyResolved {
            request_id: "req_one_way".to_owned(),
        })
    );
}

#[test]
fn bec_revocation_dominates_concurrent_messages_across_all_permutations() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let bob = DeviceId("dev_bob".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let remove_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberRemoved {
            removed_device_id: bob.clone(),
        },
    ));
    // Give bob's message an earlier physical timestamp than remove_bob; BEC priority class 1
    // (MemberRemoved) must still precede and block class 4 (MessageCreated) across all orders.
    let mut bob_msg_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        bob.clone(),
        EventBody::MessageCreated {
            message_id: MessageId("msg_concurrent_bob".to_owned()),
            markdown: "should be blocked".to_owned(),
            attachments: Vec::new(),
        },
    );
    bob_msg_signable.parents = vec![invite_bob.event_id.clone(), channel.event_id.clone()];
    bob_msg_signable.timestamp = HybridTimestamp {
        physical_ms: 1,
        logical: 0,
    };
    let bob_msg = signed(bob_msg_signable);

    let events = [root, channel, invite_bob, remove_bob, bob_msg.clone()];
    let mut baseline_state = WorkspaceState::new(workspace_id.clone());
    let baseline_report = baseline_state.apply_batch(&events).unwrap();
    assert!(!baseline_state.members.contains_key(&bob));
    assert!(
        !baseline_state
            .messages
            .contains_key(&MessageId("msg_concurrent_bob".to_owned()))
    );
    assert_eq!(baseline_report.gaps.len(), 1);
    assert_eq!(baseline_report.gaps[0].event_id, bob_msg.event_id);

    let mut order = (0..events.len()).collect::<Vec<_>>();
    loop {
        let perm = order
            .iter()
            .map(|idx| events[*idx].clone())
            .collect::<Vec<_>>();
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&perm).unwrap();
        assert_eq!(report, baseline_report, "order {order:?}");
        assert_eq!(state.applied_events, baseline_state.applied_events);
        assert_eq!(state.messages, baseline_state.messages);
        if !advance_permutation(&mut order) {
            break;
        }
    }
}

#[test]
fn public_channel_member_grant_rejects_guest_and_checks_outer_channel_id() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let other_channel_id = ChannelId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let guest = DeviceId("dev_guest".to_owned());
    let member = DeviceId("dev_member".to_owned());

    let root = workspace_root(&workspace_id, &owner);
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let invite_guest = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: guest.clone(),
            role: WorkspaceRole::Guest,
        },
    ));
    let invite_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let guest_adds_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        guest.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member.clone(),
        },
    ));
    let mismatched_outer_channel = signed(SignableEvent::new(
        workspace_id,
        Some(other_channel_id.clone()),
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: channel_id.clone(),
            member_device_id: member,
        },
    ));
    let history = [root, channel, invite_guest, invite_member];

    assert_eq!(
        authorize_event_with_history(&history, &guest_adds_member),
        Err(AuthorizationError::ChannelMemberGrantDenied {
            channel_id: channel_id.clone(),
            device_id: guest,
        })
    );
    assert_eq!(
        authorize_event_with_history(&history, &mismatched_outer_channel),
        Err(AuthorizationError::ChannelMismatch {
            expected: channel_id,
            actual: other_channel_id,
        })
    );
}

#[test]
fn author_sequence_chain_detects_equivocation_and_prev_mismatch_in_any_order() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(1, None),
    );
    let seq2_a = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Name A".to_owned(),
                avatar_id: String::new(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(2, Some(root.event_id.clone())),
    );
    let seq2_b = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Name B".to_owned(),
                avatar_id: String::new(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(2, Some(root.event_id.clone())),
    );

    let mut state_a = WorkspaceState::new(workspace_id.clone());
    state_a
        .apply_batch(&[root.clone(), seq2_a.clone(), seq2_b.clone()])
        .unwrap();
    let mut state_b = WorkspaceState::new(workspace_id.clone());
    state_b
        .apply_batch(&[seq2_b, seq2_a.clone(), root.clone()])
        .unwrap();

    assert!(state_a.is_author_equivocating(&owner));
    assert_eq!(state_a.equivocations.len(), 1);
    assert_eq!(state_a.equivocations, state_b.equivocations);

    let bad_prev = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Bad prev".to_owned(),
                avatar_id: String::new(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(3, Some(root.event_id.clone())),
    );
    let mut state_c = WorkspaceState::new(workspace_id);
    state_c.apply_batch(&[root, seq2_a, bad_prev]).unwrap();
    assert!(state_c.is_author_equivocating(&owner));
    assert_eq!(state_c.equivocations.len(), 1);
}

#[test]
fn fatal_errors_agree_between_apply_batch_and_authorize_event_with_history() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let other = DeviceId("dev_other".to_owned());
    let root = workspace_root(&workspace_id, &owner);

    let invalid_avatar = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Owner".to_owned(),
            avatar_id: "BadAvatar".to_owned(),
        },
    ));
    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &invalid_avatar),
        Err(AuthorizationError::InvalidAvatarId)
    );
    assert_eq!(
        WorkspaceState::new(workspace_id.clone())
            .apply_batch(&[root.clone(), invalid_avatar])
            .unwrap_err(),
        CoreError::Authorization(AuthorizationError::InvalidAvatarId)
    );

    let bad_link = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PersonDeviceLinked {
            person_id: PersonId::new(),
            device_id: other.clone(),
        },
    ));
    assert_eq!(
        authorize_event_with_history(std::slice::from_ref(&root), &bad_link),
        Err(AuthorizationError::PersonDeviceLinkDenied {
            device_id: owner.clone(),
            linked_device_id: other.clone(),
        })
    );
    assert_eq!(
        WorkspaceState::new(workspace_id.clone())
            .apply_batch(&[root.clone(), bad_link])
            .unwrap_err(),
        CoreError::Authorization(AuthorizationError::PersonDeviceLinkDenied {
            device_id: owner.clone(),
            linked_device_id: other,
        })
    );

    let strict_v2_bad_id = signed(
        SignableEvent::new(
            workspace_id.clone(),
            Some(ChannelId("chn/channel/bad".to_owned())),
            owner,
            EventBody::ChannelCreated {
                channel_id: ChannelId("chn/channel/bad".to_owned()),
                name: "bad".to_owned(),
                is_private: false,
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2),
    );
    assert!(matches!(
        authorize_event_with_history(std::slice::from_ref(&root), &strict_v2_bad_id),
        Err(AuthorizationError::InvalidIdentifier { .. })
    ));
    assert!(matches!(
        WorkspaceState::new(workspace_id).apply_batch(&[root, strict_v2_bad_id]),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidIdentifier { .. }
        ))
    ));
}

#[test]
fn trust_snapshot_excludes_already_materialized_targets_while_blocking_hijacks() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let bob = DeviceId("dev_bob".to_owned());
    let channel_id = ChannelId("chn_general".to_owned());
    let message_id = MessageId("msg_backup_target".to_owned());

    let root = workspace_root(&workspace_id, &owner);
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let channel = public_channel(&workspace_id, &owner, &channel_id);
    let msg = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let history = vec![root, invite_bob, channel, msg.clone(), reaction.clone()];

    // When `msg` and `reaction` are already in `events`, publishing them as a slice
    // produces a pre-slice snapshot allowing `msg` first and `reaction` after `msg`.
    let targets = vec![msg.clone(), reaction.clone()];
    let (scoped, _) =
        trust_snapshot_for_events_from_events(workspace_id.clone(), &history, &targets).unwrap();
    assert!(scoped.messages.is_empty());
    assert!(authorize_event_with_trust_snapshot_and_history(&scoped, &[], &msg).is_ok());
    assert!(
        authorize_event_with_trust_snapshot_and_history(
            &scoped,
            std::slice::from_ref(&msg),
            &reaction
        )
        .is_ok()
    );

    // A hijacking duplicate message_id with a different event_id (in-batch or subsequent)
    // must still be rejected as MessageAlreadyCreated.
    let hijack = plaintext_message(&workspace_id, &channel_id, &owner, &message_id);
    assert_eq!(
        authorize_event_with_trust_snapshot_and_history(
            &scoped,
            std::slice::from_ref(&msg),
            &hijack
        ),
        Err(AuthorizationError::MessageAlreadyCreated { message_id })
    );
}

#[test]
fn unauthorized_channel_conflict_does_not_block_owner_channel() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let guest = DeviceId("dev_guest".to_owned());
    let outsider = DeviceId("dev_outsider".to_owned());
    let channel_id = ChannelId("chn_owned".to_owned());

    let root = workspace_root(&workspace_id, &owner);
    let invite_guest = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: guest.clone(),
            role: WorkspaceRole::Guest,
        },
    ));
    let owner_channel = public_channel(&workspace_id, &owner, &channel_id);
    let guest_spoof = public_channel(&workspace_id, &guest, &channel_id);
    let outsider_spoof = public_channel(&workspace_id, &outsider, &channel_id);
    let msg = plaintext_message(&workspace_id, &channel_id, &owner, &MessageId::new());

    let history = vec![
        outsider_spoof,
        guest_spoof,
        owner_channel.clone(),
        invite_guest,
        root,
    ];
    let mut state = WorkspaceState::new(workspace_id);
    let report = state.apply_batch(&history).unwrap();
    assert!(report.applied_events.contains(&owner_channel.event_id));
    assert!(authorize_event_with_history(&history, &msg).is_ok());
}

#[test]
fn authorize_with_snapshot_and_history_uses_bec_and_pre_target_removal_works() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let channel_id = ChannelId("chn_general".to_owned());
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
    let remove = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberRemoved {
            removed_device_id: member.clone(),
        },
    ));
    let history = vec![root, invite, channel, remove.clone()];
    let (pre_remove_snapshot, _) = trust_snapshot_for_events_from_events(
        workspace_id.clone(),
        &history,
        std::slice::from_ref(&remove),
    )
    .unwrap();
    assert!(!pre_remove_snapshot.removed_device_ids.contains(&member));
    assert!(authorize_event_with_trust_snapshot(&pre_remove_snapshot, &remove).is_ok());

    let msg_during_removal =
        plaintext_message(&workspace_id, &channel_id, &member, &MessageId::new());
    let mut stale_member_msg = SignableEvent::new(
        workspace_id,
        Some(channel_id),
        member.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "after removal".to_owned(),
            attachments: Vec::new(),
        },
    );
    stale_member_msg.parents = vec![];
    let stale_member_msg = signed(stale_member_msg);
    assert_eq!(
        authorize_event_with_trust_snapshot_and_history(
            &pre_remove_snapshot,
            &[remove, msg_during_removal],
            &stale_member_msg,
        ),
        Err(AuthorizationError::NotAMember { device_id: member })
    );
}

#[test]
fn author_sequence_missing_prev_detects_equivocation_symmetrically() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let seq1 = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(1, None),
    );
    let seq2_missing_prev = signed(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: "Missing prev".to_owned(),
                avatar_id: String::new(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(2, None),
    );

    let mut state_forward = WorkspaceState::new(workspace_id.clone());
    state_forward
        .apply_batch(&[seq1.clone(), seq2_missing_prev.clone()])
        .unwrap();
    let mut state_reverse = WorkspaceState::new(workspace_id);
    state_reverse
        .apply_batch(&[seq2_missing_prev, seq1])
        .unwrap();

    assert!(state_forward.is_author_equivocating(&owner));
    assert_eq!(state_forward.equivocations.len(), 1);
    assert_eq!(state_forward.equivocations, state_reverse.equivocations);
}

#[test]
fn multi_claim_capability_invite_approves_delayed_join_request() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let joiner = DeviceId("dev_joiner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let cap_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id: "inv_cap_multi".to_owned(),
            display_name: "Team link".to_owned(),
            role: WorkspaceRole::Member,
            expires_at: String::new(),
            capability_public_key: "pk_cap".to_owned(),
            sync_expectation: "direct".to_owned(),
            max_claims: Some(5),
        },
    ));
    let claimed = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteClaimed {
            invite_id: "inv_cap_multi".to_owned(),
            invitee_device_id: joiner.clone(),
            request_id: "req_delayed".to_owned(),
        },
    ));
    let delayed_req = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_delayed".to_owned(),
            requester_device_id: joiner,
            display_name: "Joiner".to_owned(),
            note: String::new(),
            source_type: "capability".to_owned(),
            source_invite_id: "inv_cap_multi".to_owned(),
            source_display_name: "Team link".to_owned(),
            source_approval_policy: "preapproved".to_owned(),
            response_peer_endpoint: String::new(),
        },
    ));

    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root, cap_invite, claimed, delayed_req])
        .unwrap();
    let req_view = state.join_requests.get("req_delayed").unwrap();
    assert_eq!(req_view.status, WorkspaceJoinRequestStatus::Approved);
}
