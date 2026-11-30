use super::*;

#[test]
fn workspace_channel_page_containing_channel_returns_sorted_window() {
    let workspace_id = WorkspaceId("wrk_channel_page_containing".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_beta".to_owned()),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_alpha".to_owned()),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let gamma = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_gamma".to_owned()),
            name: "gamma".to_owned(),
            is_private: false,
        },
    ));

    let page = WorkspaceChannelPage::from_events_containing_channel(
        workspace_id.clone(),
        &[
            workspace.clone(),
            beta.clone(),
            alpha.clone(),
            gamma.clone(),
        ],
        &ChannelId("chn_gamma".to_owned()),
        2,
    )
    .unwrap()
    .unwrap();

    assert_eq!(page.start_index, 2);
    assert_eq!(page.item_count, 1);
    assert_eq!(page.total_count, 3);
    assert!(page.has_more_before);
    assert!(!page.has_more_after);
    assert_eq!(page.channels[0].channel_id, "chn_gamma");

    let zero_limit_page = WorkspaceChannelPage::from_events_containing_channel(
        workspace_id.clone(),
        &[
            workspace.clone(),
            beta.clone(),
            alpha.clone(),
            gamma.clone(),
        ],
        &ChannelId("chn_beta".to_owned()),
        0,
    )
    .unwrap()
    .unwrap();
    assert_eq!(zero_limit_page.item_count, 1);
    assert_eq!(zero_limit_page.channels[0].channel_id, "chn_beta");

    let missing = WorkspaceChannelPage::from_events_containing_channel(
        workspace_id,
        &[workspace, beta, alpha, gamma],
        &ChannelId("chn_missing".to_owned()),
        2,
    )
    .unwrap();
    assert!(missing.is_none());
}

#[test]
fn workspace_channel_search_filters_sorted_channels_with_bound() {
    let workspace_id = WorkspaceId("wrk_channel_search".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_beta".to_owned()),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_alpha".to_owned()),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let gamma = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_gamma".to_owned()),
            name: "gamma".to_owned(),
            is_private: false,
        },
    ));
    let events = [workspace, beta, alpha, gamma];
    let (events, _) = verified_events_for_snapshot(&events);
    let mut state = WorkspaceState::new(workspace_id);
    let report = state.apply_batch(&events).unwrap();

    let search = WorkspaceChannelSearch::from_state_report_for_device_and_body_overrides(
        &state,
        &report,
        &events,
        &DeviceId("dev_owner".to_owned()),
        &HashMap::new(),
        "a",
        2,
    );

    assert_eq!(search.query, "a");
    assert_eq!(search.item_count, 2);
    assert_eq!(search.total_count, 3);
    assert_eq!(
        search
            .channels
            .iter()
            .map(|channel| channel.channel_id.as_str())
            .collect::<Vec<_>>(),
        vec!["chn_alpha", "chn_beta"]
    );

    let count_only = WorkspaceChannelSearch::from_state_report_for_device_and_body_overrides(
        &state,
        &report,
        &events,
        &DeviceId("dev_owner".to_owned()),
        &HashMap::new(),
        "a",
        0,
    );
    assert_eq!(count_only.item_count, 0);
    assert_eq!(count_only.total_count, 3);
    assert!(count_only.channels.is_empty());
}

#[test]
fn workspace_channel_search_ignores_termless_queries() {
    assert!(!query_has_channel_search_terms(""));
    assert!(!query_has_channel_search_terms(" \t --- ___ "));
    assert!(query_has_channel_search_terms("gen"));
    assert!(query_has_channel_search_terms("general-2"));
    assert!(query_has_channel_search_terms("こんにちは"));

    let workspace_id = WorkspaceId("wrk_channel_termless_search".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let general = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_general".to_owned()),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let events = [workspace, general];
    let (events, _) = verified_events_for_snapshot(&events);
    let mut state = WorkspaceState::new(workspace_id);
    let report = state.apply_batch(&events).unwrap();

    let search = WorkspaceChannelSearch::from_state_report_for_device_and_body_overrides(
        &state,
        &report,
        &events,
        &DeviceId("dev_owner".to_owned()),
        &HashMap::new(),
        " \t --- ___ ",
        10,
    );

    assert_eq!(search.query, "--- ___");
    assert_eq!(search.item_count, 0);
    assert_eq!(search.total_count, 0);
    assert!(search.channels.is_empty());
}

#[test]
fn snapshot_caps_profile_rows_after_sorting_while_preserving_total_count() {
    let workspace_id = WorkspaceId("wrk_capped_profiles".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let total_profile_count = MAX_PROFILE_SNAPSHOT_ROWS + 3;
    let mut events = vec![workspace];

    for index in 0..total_profile_count {
        let profile_device_id = DeviceId(format!("dev_profile_{index:03}"));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: profile_device_id.clone(),
                role: WorkspaceRole::Member,
            },
        )));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            profile_device_id,
            EventBody::DeviceProfileUpdated {
                display_name: format!("Member {index:03}"),
                avatar_id: String::new(),
            },
        )));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let expected_last_display_name = format!("Member {:03}", MAX_PROFILE_SNAPSHOT_ROWS - 1);

    assert_eq!(snapshot.profile_count, total_profile_count);
    assert_eq!(snapshot.profiles.len(), MAX_PROFILE_SNAPSHOT_ROWS);
    assert_eq!(
        snapshot
            .profiles
            .first()
            .map(|profile| profile.display_name.as_str()),
        Some("Member 000")
    );
    assert_eq!(
        snapshot
            .profiles
            .last()
            .map(|profile| profile.display_name.as_str()),
        Some(expected_last_display_name.as_str())
    );
}

#[test]
fn reader_snapshot_keeps_local_profile_when_profile_rows_are_capped() {
    let workspace_id = WorkspaceId("wrk_reader_capped_profiles".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let reader = DeviceId("dev_reader".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let total_remote_profile_count = MAX_PROFILE_SNAPSHOT_ROWS + 3;
    let mut events = vec![workspace];

    for index in 0..total_remote_profile_count {
        let profile_device_id = DeviceId(format!("dev_profile_{index:03}"));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: profile_device_id.clone(),
                role: WorkspaceRole::Member,
            },
        )));
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            profile_device_id,
            EventBody::DeviceProfileUpdated {
                display_name: format!("Member {index:03}"),
                avatar_id: String::new(),
            },
        )));
    }
    events.push(signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: reader.clone(),
            role: WorkspaceRole::Member,
        },
    )));
    events.push(signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        reader.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Zzz Local".to_owned(),
            avatar_id: String::new(),
        },
    )));

    let snapshot =
        WorkspaceSnapshot::from_events_for_device(workspace_id, &events, &reader).unwrap();
    let replaced_profile_device_id = format!("dev_profile_{:03}", MAX_PROFILE_SNAPSHOT_ROWS - 1);

    assert_eq!(snapshot.profile_count, total_remote_profile_count + 1);
    assert_eq!(snapshot.profiles.len(), MAX_PROFILE_SNAPSHOT_ROWS);
    assert!(
        snapshot
            .profiles
            .iter()
            .any(|profile| profile.device_id == reader.0.as_str())
    );
    assert!(
        !snapshot
            .profiles
            .iter()
            .any(|profile| profile.device_id == replaced_profile_device_id.as_str())
    );
}

#[test]
fn snapshot_caps_member_rows_after_sorting_while_preserving_total_count() {
    let workspace_id = WorkspaceId("wrk_capped_members".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let total_member_count = MAX_MEMBER_SNAPSHOT_ROWS + 3;
    let mut events = vec![workspace];

    for index in 0..(total_member_count - 1) {
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: DeviceId(format!("dev_member_{index:03}")),
                role: WorkspaceRole::Member,
            },
        )));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let expected_last_member_id = format!("dev_member_{:03}", MAX_MEMBER_SNAPSHOT_ROWS - 2);

    assert_eq!(snapshot.member_count, total_member_count);
    assert_eq!(snapshot.members.len(), MAX_MEMBER_SNAPSHOT_ROWS);
    assert_eq!(
        snapshot
            .members
            .first()
            .map(|member| member.device_id.as_str()),
        Some("dev_owner")
    );
    assert_eq!(
        snapshot
            .members
            .last()
            .map(|member| member.device_id.as_str()),
        Some(expected_last_member_id.as_str())
    );
}

#[test]
fn workspace_member_page_returns_exact_sorted_window() {
    let workspace_id = WorkspaceId("wrk_member_page".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: DeviceId("dev_admin".to_owned()),
            role: WorkspaceRole::Admin,
        },
    ));
    let member_a = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: DeviceId("dev_a".to_owned()),
            role: WorkspaceRole::Member,
        },
    ));
    let member_b = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: DeviceId("dev_b".to_owned()),
            role: WorkspaceRole::Member,
        },
    ));

    let page = WorkspaceMemberPage::from_events(
        workspace_id,
        &[workspace, member_b, member_a, admin],
        1,
        2,
    )
    .unwrap();

    assert_eq!(page.start_index, 1);
    assert_eq!(page.item_count, 2);
    assert_eq!(page.total_count, 4);
    assert!(page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(
        page.members
            .iter()
            .map(|member| member.device_id.as_str())
            .collect::<Vec<_>>(),
        vec!["dev_admin", "dev_a"]
    );
}

#[test]
fn snapshot_includes_workspace_members_with_roles_and_profile_names() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let member = DeviceId("dev_member".to_owned());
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
        owner,
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member,
        EventBody::DeviceProfileUpdated {
            display_name: "Nia".to_owned(),
            avatar_id: String::new(),
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, invite, profile]).unwrap();

    assert_eq!(snapshot.members.len(), 2);
    assert_eq!(snapshot.members[0].device_id, "dev_owner");
    assert_eq!(snapshot.members[0].role, WorkspaceRole::Owner);
    assert_eq!(snapshot.members[0].display_name, None);
    assert_eq!(snapshot.members[1].device_id, "dev_member");
    assert_eq!(snapshot.members[1].role, WorkspaceRole::Admin);
    assert_eq!(snapshot.members[1].display_name.as_deref(), Some("Nia"));
    assert!(snapshot.members[1].profile_event_id.is_some());
}

#[test]
fn snapshot_includes_workspace_join_requests() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let requester = DeviceId("dev_requester".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let request = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_snapshot".to_owned(),
            requester_device_id: requester,
            display_name: "Rina".to_owned(),
            note: "Product team".to_owned(),
            source_type: "approval_invite".to_owned(),
            source_invite_id: "inv_snapshot".to_owned(),
            source_display_name: "Ada".to_owned(),
            source_approval_policy: "admin_required".to_owned(),
            response_peer_endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
        },
    ));
    let owner_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::DeviceProfileUpdated {
            display_name: "Ada".to_owned(),
            avatar_id: String::new(),
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, request, owner_profile]).unwrap();

    assert_eq!(snapshot.join_request_count, 1);
    assert_eq!(snapshot.join_requests.len(), 1);
    assert_eq!(snapshot.join_requests[0].request_id, "req_snapshot");
    assert_eq!(snapshot.join_requests[0].display_name, "Rina");
    assert_eq!(
        snapshot.join_requests[0].requester_display_name.as_deref(),
        Some("Rina")
    );
    assert_eq!(snapshot.join_requests[0].note, "Product team");
    assert_eq!(snapshot.join_requests[0].source_type, "approval_invite");
    assert_eq!(snapshot.join_requests[0].source_invite_id, "inv_snapshot");
    assert_eq!(snapshot.join_requests[0].source_display_name, "Ada");
    assert_eq!(
        snapshot.join_requests[0].source_approval_policy,
        "admin_required"
    );
    assert_eq!(
        snapshot.join_requests[0].response_peer_endpoint,
        "direct+tcp://127.0.0.1:7777"
    );
    assert_eq!(snapshot.join_requests[0].status, "waiting");
    assert_eq!(
        snapshot.join_requests[0]
            .requested_by_display_name
            .as_deref(),
        Some("Ada")
    );
}

#[test]
fn snapshot_tracks_workspace_invites_until_invitee_activity_accepts() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let invitee = DeviceId("dev_invitee".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let owner_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Ada".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: invitee.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_snapshot".to_owned(),
            invitee_device_id: invitee.clone(),
            display_name: "Rina".to_owned(),
            role: WorkspaceRole::Member,
            request_id: Some("req_snapshot".to_owned()),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "endpoint_bootstrap".to_owned(),
        },
    ));
    let invitee_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        invitee,
        EventBody::DeviceProfileUpdated {
            display_name: "Rina Cole".to_owned(),
            avatar_id: String::new(),
        },
    ));

    let invited_snapshot = WorkspaceSnapshot::from_events(
        workspace_id.clone(),
        &[
            workspace.clone(),
            owner_profile.clone(),
            member_invite.clone(),
            invite.clone(),
        ],
    )
    .unwrap();
    let accepted_snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[
            workspace,
            owner_profile,
            member_invite,
            invite,
            invitee_profile.clone(),
        ],
    )
    .unwrap();

    assert_eq!(invited_snapshot.invite_count, 1);
    assert_eq!(invited_snapshot.invites.len(), 1);
    let invited = &invited_snapshot.invites[0];
    assert_eq!(invited.invite_id, "inv_snapshot");
    assert_eq!(invited.invitee_device_id, "dev_invitee");
    assert_eq!(invited.invitee_display_name.as_deref(), Some("Rina"));
    assert_eq!(invited.display_name, "Rina");
    assert!(invited.invite_label.is_empty());
    assert_eq!(invited.role, WorkspaceRole::Member);
    assert_eq!(invited.request_id.as_deref(), Some("req_snapshot"));
    assert_eq!(invited.approval_policy, "invite_file");
    assert_eq!(invited.sync_expectation, "endpoint_bootstrap");
    assert_eq!(invited.max_claims, 1);
    assert_eq!(invited.claim_count, 0);
    assert_eq!(invited.remaining_claims, 1);
    assert_eq!(invited.status, "invited");
    assert_eq!(invited.created_by_display_name.as_deref(), Some("Ada"));
    assert_eq!(invited.accepted_event_id, None);

    let accepted = &accepted_snapshot.invites[0];
    assert_eq!(accepted.status, "accepted");
    assert_eq!(accepted.claim_count, 1);
    assert_eq!(accepted.remaining_claims, 0);
    assert_eq!(
        accepted.accepted_event_id.as_deref(),
        Some(invitee_profile.event_id.0.as_str())
    );
    assert_eq!(
        accepted.accepted_physical_ms,
        Some(invitee_profile.event.timestamp.physical_ms)
    );
    assert_eq!(accepted.invitee_display_name.as_deref(), Some("Rina Cole"));
}

#[test]
fn snapshot_keeps_claimable_invite_label_separate_from_claimant_profile() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let invitee = DeviceId("dev_invitee".to_owned());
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
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id: "inv_design".to_owned(),
            display_name: "Design team".to_owned(),
            role: WorkspaceRole::Member,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            capability_public_key: "capability-key".to_owned(),
            sync_expectation: "manual".to_owned(),
            max_claims: Some(1),
        },
    ));
    let claim = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteClaimed {
            invite_id: "inv_design".to_owned(),
            invitee_device_id: invitee.clone(),
            request_id: "req_design".to_owned(),
        },
    ));
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: invitee.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        invitee,
        EventBody::DeviceProfileUpdated {
            display_name: "Sam Rivera".to_owned(),
            avatar_id: String::new(),
        },
    ));

    let pending =
        WorkspaceSnapshot::from_events(workspace_id.clone(), &[workspace.clone(), invite.clone()])
            .unwrap();
    let claimed = WorkspaceSnapshot::from_events(
        workspace_id.clone(),
        &[
            workspace.clone(),
            invite.clone(),
            member_invite.clone(),
            claim.clone(),
        ],
    )
    .unwrap();
    let profiled = WorkspaceSnapshot::from_events(
        workspace_id,
        &[workspace, invite, member_invite, claim, profile],
    )
    .unwrap();

    let pending = &pending.invites[0];
    assert_eq!(pending.invite_label, "Design team");
    assert!(pending.display_name.is_empty());
    assert!(pending.invitee_device_id.is_empty());
    assert_eq!(pending.invitee_display_name, None);

    let claimed = &claimed.invites[0];
    assert_eq!(claimed.invite_label, "Design team");
    assert!(claimed.display_name.is_empty());
    assert_eq!(claimed.invitee_device_id, "dev_invitee");
    assert_eq!(claimed.invitee_display_name, None);

    let profiled = &profiled.invites[0];
    assert_eq!(profiled.invite_label, "Design team");
    assert_eq!(profiled.invitee_device_id, "dev_invitee");
    assert_eq!(profiled.invitee_display_name.as_deref(), Some("Sam Rivera"));
}

#[test]
fn snapshot_reports_multi_claim_invite_capacity_and_exhaustion() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let first_invitee = DeviceId("dev_first".to_owned());
    let second_invitee = DeviceId("dev_second".to_owned());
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
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id: "inv_team".to_owned(),
            display_name: "Launch team".to_owned(),
            role: WorkspaceRole::Member,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            capability_public_key: "capability-key".to_owned(),
            sync_expectation: "manual".to_owned(),
            max_claims: Some(2),
        },
    ));
    let first_claim = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteClaimed {
            invite_id: "inv_team".to_owned(),
            invitee_device_id: first_invitee,
            request_id: "req_first".to_owned(),
        },
    ));
    let second_claim = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceInviteClaimed {
            invite_id: "inv_team".to_owned(),
            invitee_device_id: second_invitee,
            request_id: "req_second".to_owned(),
        },
    ));

    let partially_claimed = WorkspaceSnapshot::from_events(
        workspace_id.clone(),
        &[workspace.clone(), invite.clone(), first_claim.clone()],
    )
    .unwrap();
    let exhausted = WorkspaceSnapshot::from_events(
        workspace_id,
        &[workspace, invite, first_claim, second_claim],
    )
    .unwrap();

    let invite = &partially_claimed.invites[0];
    assert_eq!(invite.invite_label, "Launch team");
    assert!(invite.display_name.is_empty());
    assert!(invite.invitee_device_id.is_empty());
    assert_eq!(invite.invitee_display_name, None);
    assert_eq!(invite.request_id, None);
    assert_eq!(invite.max_claims, 2);
    assert_eq!(invite.claim_count, 1);
    assert_eq!(invite.remaining_claims, 1);
    assert_eq!(invite.status, "invited");
    assert!(invite.claimable);
    assert_eq!(invite.accepted_event_id, None);

    let invite = &exhausted.invites[0];
    assert_eq!(invite.invite_label, "Launch team");
    assert!(invite.display_name.is_empty());
    assert!(invite.invitee_device_id.is_empty());
    assert_eq!(invite.invitee_display_name, None);
    assert_eq!(invite.request_id, None);
    assert_eq!(invite.max_claims, 2);
    assert_eq!(invite.claim_count, 2);
    assert_eq!(invite.remaining_claims, 0);
    assert_eq!(invite.status, "accepted");
    assert!(!invite.claimable);
}

#[test]
fn snapshot_includes_device_key_package_metadata() {
    let workspace_id = WorkspaceId("wrk_key_packages".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let key_package_id = DeviceKeyPackageId("dkp_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let mut package = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: key_package_id.clone(),
            protocol: "openmls/key-package".to_owned(),
            key_package: vec![1, 2, 3, 4, 5],
        },
    );
    package.timestamp = HybridTimestamp {
        physical_ms: 1_700_000_000_025,
        logical: 0,
    };
    let package = signed(package);

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, package.clone()]).unwrap();

    assert_eq!(snapshot.key_package_count, 1);
    assert_eq!(snapshot.key_packages.len(), 1);
    assert_eq!(snapshot.key_packages[0].device_id, owner.0);
    assert_eq!(snapshot.key_packages[0].key_package_id, key_package_id.0);
    assert_eq!(snapshot.key_packages[0].protocol, "openmls/key-package");
    assert_eq!(snapshot.key_packages[0].byte_len, 5);
    assert_eq!(
        snapshot.key_packages[0].published_event_id,
        package.event_id.0
    );
    assert_eq!(snapshot.key_packages[0].physical_ms, 1_700_000_000_025);
    assert!(snapshot.timeline.is_empty());
}

#[test]
fn snapshot_caps_key_package_hints_per_device_protocol_after_priority_sorting() {
    let workspace_id = WorkspaceId("wrk_capped_key_packages".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let total_key_package_count = MAX_KEY_PACKAGE_SNAPSHOT_ROWS_PER_DEVICE_PROTOCOL + 3;
    let mut events = vec![workspace];

    for index in 0..total_key_package_count {
        let mut package = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::DeviceKeyPackagePublished {
                key_package_id: DeviceKeyPackageId(format!("dkp-{index:03}")),
                protocol: "openmls/key-package".to_owned(),
                key_package: vec![index as u8],
            },
        );
        package.timestamp = HybridTimestamp {
            physical_ms: index as i64,
            logical: 0,
        };
        events.push(signed(package));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let expected_first_key_package_id = format!("dkp-{:03}", total_key_package_count - 1);
    let expected_last_key_package_id = format!(
        "dkp-{:03}",
        total_key_package_count - MAX_KEY_PACKAGE_SNAPSHOT_ROWS_PER_DEVICE_PROTOCOL
    );

    assert_eq!(
        snapshot.key_packages.len(),
        MAX_KEY_PACKAGE_SNAPSHOT_ROWS_PER_DEVICE_PROTOCOL
    );
    assert_eq!(snapshot.key_package_count, total_key_package_count);
    assert_eq!(
        snapshot
            .key_packages
            .first()
            .map(|package| package.key_package_id.as_str()),
        Some(expected_first_key_package_id.as_str())
    );
    assert_eq!(
        snapshot
            .key_packages
            .last()
            .map(|package| package.key_package_id.as_str()),
        Some(expected_last_key_package_id.as_str())
    );
    assert_eq!(
        snapshot
            .key_packages
            .iter()
            .map(|package| package.physical_ms)
            .collect::<Vec<_>>(),
        vec![6, 5, 4, 3]
    );
}

#[test]
fn snapshot_includes_latest_peer_endpoint_hints() {
    let workspace_id = WorkspaceId("wrk_peer_endpoints".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let first = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "desktop".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: Some(1_700_000_600_000),
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    ));
    let replacement = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "desktop".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:8888".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: Some(chaft_types::ReplicaStorageClass::FullHistoryWithBlobs),
            replica_retention_hint: Some("30d".to_owned()),
        },
    ));
    let replacement_event_id = replacement.event_id.0.clone();

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, profile, first, replacement])
            .unwrap();

    assert_eq!(snapshot.peer_endpoint_count, 1);
    assert_eq!(snapshot.peer_endpoints.len(), 1);
    assert_eq!(snapshot.peer_endpoints[0].device_id, owner.0);
    assert_eq!(
        snapshot.peer_endpoints[0].display_name.as_deref(),
        Some("Mira")
    );
    assert_eq!(snapshot.peer_endpoints[0].endpoint_id, "desktop");
    assert_eq!(
        snapshot.peer_endpoints[0].endpoint,
        "direct+tcp://127.0.0.1:8888"
    );
    assert_eq!(snapshot.peer_endpoints[0].transport, "direct-tcp");
    assert!(snapshot.peer_endpoints[0].is_backup_peer);
    assert_eq!(snapshot.peer_endpoints[0].expires_at_ms, None);
    assert_eq!(
        snapshot.peer_endpoints[0].replica_storage_class.as_deref(),
        Some("full_history_with_blobs")
    );
    assert_eq!(
        snapshot.peer_endpoints[0].replica_retention_hint.as_deref(),
        Some("30d")
    );
    assert_eq!(
        snapshot.peer_endpoints[0].published_event_id,
        replacement_event_id
    );
    assert!(snapshot.timeline.is_empty());
}

#[test]
fn snapshot_caps_peer_endpoint_hints_per_kind_after_priority_sorting() {
    let workspace_id = WorkspaceId("wrk_capped_peer_endpoints".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let member_endpoint_count = MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND + 5;
    let backup_endpoint_count = MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND + 7;
    let mut events = vec![workspace];

    for index in 0..member_endpoint_count {
        let mut endpoint = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: format!("desktop-{index:03}"),
                endpoint: format!("direct+tcp://127.0.0.1:{}", 7000 + index),
                transport: "direct-tcp".to_owned(),
                is_backup_peer: false,
                expires_at_ms: None,
                replica_storage_class: None,
                replica_retention_hint: None,
            },
        );
        endpoint.timestamp = HybridTimestamp {
            physical_ms: index as i64,
            logical: 0,
        };
        events.push(signed(endpoint));
    }

    for index in 0..backup_endpoint_count {
        let mut endpoint = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: format!("backup-{index:03}"),
                endpoint: format!("direct+tcp://127.0.0.1:{}", 8000 + index),
                transport: "direct-tcp".to_owned(),
                is_backup_peer: true,
                expires_at_ms: None,
                replica_storage_class: None,
                replica_retention_hint: None,
            },
        );
        endpoint.timestamp = HybridTimestamp {
            physical_ms: 10_000 + index as i64,
            logical: 0,
        };
        events.push(signed(endpoint));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let member_endpoints = snapshot
        .peer_endpoints
        .iter()
        .filter(|endpoint| !endpoint.is_backup_peer)
        .collect::<Vec<_>>();
    let backup_endpoints = snapshot
        .peer_endpoints
        .iter()
        .filter(|endpoint| endpoint.is_backup_peer)
        .collect::<Vec<_>>();

    let expected_first_member = format!(
        "direct+tcp://127.0.0.1:{}",
        7000 + member_endpoint_count - 1
    );
    let expected_last_member = format!(
        "direct+tcp://127.0.0.1:{}",
        7000 + member_endpoint_count - MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND
    );
    let expected_first_backup = format!(
        "direct+tcp://127.0.0.1:{}",
        8000 + backup_endpoint_count - 1
    );
    let expected_last_backup = format!(
        "direct+tcp://127.0.0.1:{}",
        8000 + backup_endpoint_count - MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND
    );

    assert_eq!(
        snapshot.peer_endpoints.len(),
        MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND * 2
    );
    assert_eq!(
        snapshot.peer_endpoint_count,
        member_endpoint_count + backup_endpoint_count
    );
    assert_eq!(
        member_endpoints.len(),
        MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND
    );
    assert_eq!(
        backup_endpoints.len(),
        MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND
    );
    assert!(
        snapshot.peer_endpoints[..MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND]
            .iter()
            .all(|endpoint| !endpoint.is_backup_peer)
    );
    assert!(
        snapshot.peer_endpoints[MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND..]
            .iter()
            .all(|endpoint| endpoint.is_backup_peer)
    );
    assert_eq!(
        member_endpoints
            .first()
            .map(|endpoint| endpoint.endpoint.as_str()),
        Some(expected_first_member.as_str())
    );
    assert_eq!(
        member_endpoints
            .last()
            .map(|endpoint| endpoint.endpoint.as_str()),
        Some(expected_last_member.as_str())
    );
    assert_eq!(
        backup_endpoints
            .first()
            .map(|endpoint| endpoint.endpoint.as_str()),
        Some(expected_first_backup.as_str())
    );
    assert_eq!(
        backup_endpoints
            .last()
            .map(|endpoint| endpoint.endpoint.as_str()),
        Some(expected_last_backup.as_str())
    );
}
