use super::*;

#[test]
fn admin_can_record_and_resolve_join_request_but_member_cannot() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let requester = DeviceId("dev_requester".to_owned());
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
        owner,
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let request = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_test".to_owned(),
            requester_device_id: requester.clone(),
            display_name: "Rina".to_owned(),
            note: "Joining launch".to_owned(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let member_request = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_member".to_owned(),
            requester_device_id: requester,
            display_name: "Rina".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let member_resolve = signed(SignableEvent::new(
        workspace_id,
        None,
        member,
        EventBody::WorkspaceJoinRequestResolved {
            request_id: "req_test".to_owned(),
            resolution: WorkspaceJoinRequestResolution::Declined,
        },
    ));

    assert!(authorize_event_with_history(&[root.clone(), admin_invite.clone()], &request).is_ok());
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), admin_invite.clone(), member_invite.clone()],
            &member_request
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_join_requests"
        })
    );
    assert_eq!(
        authorize_event_with_history(
            &[root, admin_invite, member_invite, request],
            &member_resolve
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_join_requests"
        })
    );
}

#[test]
fn join_request_recorded_after_invite_materializes_as_approved() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let requester = DeviceId("dev_requester".to_owned());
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
            invitee_device_id: requester.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let request = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_after_invite".to_owned(),
            requester_device_id: requester,
            display_name: "Rina".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let mut state = WorkspaceState::new(workspace_id);
    state.apply_batch(&[root, invite.clone(), request]).unwrap();

    let request = state
        .join_requests
        .get("req_after_invite")
        .expect("join request should materialize");
    assert_eq!(request.status, WorkspaceJoinRequestStatus::Approved);
    assert_eq!(request.resolved_event_id, Some(invite.event_id));
}

#[test]
fn workspace_invite_record_materializes_join_request_as_approved() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let requester = DeviceId("dev_requester".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let request = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceJoinRequestRecorded {
            request_id: "req_invite_record".to_owned(),
            requester_device_id: requester.clone(),
            display_name: "Rina".to_owned(),
            note: String::new(),
            source_type: String::new(),
            source_invite_id: String::new(),
            source_display_name: String::new(),
            source_approval_policy: String::new(),
            response_peer_endpoint: String::new(),
        },
    ));
    let invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_invite_record".to_owned(),
            invitee_device_id: requester,
            display_name: "Rina".to_owned(),
            role: WorkspaceRole::Member,
            request_id: Some("req_invite_record".to_owned()),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "endpoint_bootstrap".to_owned(),
        },
    ));

    let mut request_first_state = WorkspaceState::new(workspace_id.clone());
    request_first_state
        .apply_batch(&[root.clone(), request.clone(), invite.clone()])
        .unwrap();
    let request_first = request_first_state
        .join_requests
        .get("req_invite_record")
        .expect("join request should materialize");
    assert_eq!(request_first.status, WorkspaceJoinRequestStatus::Approved);
    assert_eq!(
        request_first.resolved_event_id,
        Some(invite.event_id.clone())
    );
    assert_eq!(request_first.resolved_by_device_id, Some(owner.clone()));
    assert_eq!(
        request_first.resolved_physical_ms,
        Some(invite.event.timestamp.physical_ms)
    );

    let mut invite_first_state = WorkspaceState::new(workspace_id);
    invite_first_state
        .apply_batch(&[root, invite.clone(), request])
        .unwrap();
    let invite_first = invite_first_state
        .join_requests
        .get("req_invite_record")
        .expect("join request should materialize");
    assert_eq!(invite_first.status, WorkspaceJoinRequestStatus::Approved);
    assert_eq!(invite_first.resolved_event_id, Some(invite.event_id));
    assert_eq!(invite_first.resolved_by_device_id, Some(owner));
    assert_eq!(
        invite_first.resolved_physical_ms,
        Some(invite.event.timestamp.physical_ms)
    );
}

#[test]
fn legacy_capability_invite_is_single_use_and_replays_as_exhausted() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = capability_invite(&workspace_id, &owner, "inv_legacy", None);
    let first_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_legacy",
        "dev_first",
        "req_first",
    );
    let second_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_legacy",
        "dev_second",
        "req_second",
    );

    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root.clone(), invite.clone(), first_claim.clone()])
        .unwrap();

    let materialized = state.invites.get("inv_legacy").unwrap();
    assert_eq!(materialized.max_claims, 1);
    assert_eq!(materialized.claim_count, 1);
    assert_eq!(materialized.status, WorkspaceInviteStatus::Accepted);
    let expected = Err(AuthorizationError::InviteExhausted {
        invite_id: "inv_legacy".to_owned(),
    });
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), invite.clone(), first_claim.clone()],
            &second_claim,
        ),
        expected
    );
    assert_eq!(
        authorize_event_with_history(&[first_claim, invite, root], &second_claim),
        expected
    );
}

#[test]
fn legacy_direct_invite_activity_exhausts_authorization_capacity() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let invitee = DeviceId("dev_invitee".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let membership = signed(SignableEvent::new(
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
        owner.clone(),
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_direct".to_owned(),
            invitee_device_id: invitee.clone(),
            display_name: "Invitee".to_owned(),
            role: WorkspaceRole::Member,
            request_id: None,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "manual".to_owned(),
        },
    ));
    let activity = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        invitee,
        EventBody::DeviceProfileUpdated {
            display_name: "Joined".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_direct",
        "dev_other",
        "req_other",
    );

    assert_eq!(
        authorize_event_with_history(&[root, membership, invite, activity], &claim),
        Err(AuthorizationError::InviteExhausted {
            invite_id: "inv_direct".to_owned(),
        })
    );
}

#[test]
fn two_claim_capability_invite_stays_open_then_exhausts() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = capability_invite(&workspace_id, &owner, "inv_team", Some(2));
    let first_claim =
        capability_invite_claim(&workspace_id, &owner, "inv_team", "dev_first", "req_first");
    let second_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_team",
        "dev_second",
        "req_second",
    );
    let third_claim =
        capability_invite_claim(&workspace_id, &owner, "inv_team", "dev_third", "req_third");
    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root.clone(), invite.clone(), first_claim.clone()])
        .unwrap();

    let partially_claimed = state.invites.get("inv_team").unwrap();
    assert_eq!(partially_claimed.max_claims, 2);
    assert_eq!(partially_claimed.claim_count, 1);
    assert_eq!(partially_claimed.status, WorkspaceInviteStatus::Invited);
    assert_eq!(partially_claimed.accepted_event_id, None);

    state.apply(&second_claim).unwrap();
    let exhausted = state.invites.get("inv_team").unwrap();
    assert_eq!(exhausted.claim_count, 2);
    assert_eq!(exhausted.status, WorkspaceInviteStatus::Accepted);
    assert_eq!(
        exhausted.accepted_event_id.as_ref(),
        Some(&second_claim.event_id)
    );
    assert_eq!(
        authorize_event_with_history(&[root, invite, first_claim, second_claim], &third_claim,),
        Err(AuthorizationError::InviteExhausted {
            invite_id: "inv_team".to_owned(),
        })
    );
}

#[test]
fn revoked_capability_invite_rejects_remaining_claims() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = capability_invite(&workspace_id, &owner, "inv_revoked", Some(2));
    let first_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_revoked",
        "dev_first",
        "req_first",
    );
    let revoked = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceInviteResolved {
            invite_id: "inv_revoked".to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
    ));
    let second_claim = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_revoked",
        "dev_second",
        "req_second",
    );

    assert_eq!(
        authorize_event_with_history(&[root, invite, first_claim, revoked], &second_claim),
        Err(AuthorizationError::InviteRevoked {
            invite_id: "inv_revoked".to_owned(),
        })
    );
}

#[test]
fn capability_invite_claim_limit_accepts_100_and_rejects_101() {
    assert_eq!(WORKSPACE_INVITE_MAX_CLAIMS, 100);

    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let accepted = capability_invite(
        &workspace_id,
        &owner,
        "inv_maximum",
        Some(WORKSPACE_INVITE_MAX_CLAIMS),
    );
    let rejected = capability_invite(
        &workspace_id,
        &owner,
        "inv_too_many",
        Some(WORKSPACE_INVITE_MAX_CLAIMS + 1),
    );

    authorize_event_with_history(std::slice::from_ref(&root), &accepted).unwrap();
    assert_item_count_too_large(
        authorize_event_with_history(&[root], &rejected).unwrap_err(),
        "invite claims",
        (WORKSPACE_INVITE_MAX_CLAIMS + 1) as usize,
        WORKSPACE_INVITE_MAX_CLAIMS as usize,
    );
}

#[test]
fn maximum_capacity_invite_stays_open_until_the_100th_claim() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = capability_invite(
        &workspace_id,
        &owner,
        "inv_maximum",
        Some(WORKSPACE_INVITE_MAX_CLAIMS),
    );
    let mut history = vec![root, invite];
    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&history).unwrap();

    for index in 0..WORKSPACE_INVITE_MAX_CLAIMS {
        let invitee_device_id = DeviceId(format!("dev_invitee_{index:03}"));
        let member = signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: invitee_device_id.clone(),
                role: WorkspaceRole::Member,
            },
        ));
        authorize_event_with_history(&history, &member).unwrap();
        state.apply(&member).unwrap();
        history.push(member);

        let claim = capability_invite_claim(
            &workspace_id,
            &owner,
            "inv_maximum",
            &invitee_device_id.0,
            &format!("req_invitee_{index:03}"),
        );
        authorize_event_with_history(&history, &claim).unwrap();
        state.apply(&claim).unwrap();
        history.push(claim);

        let projected = state.invites.get("inv_maximum").unwrap();
        assert_eq!(projected.claim_count, index + 1);
        assert_eq!(
            projected.status,
            if index + 1 == WORKSPACE_INVITE_MAX_CLAIMS {
                WorkspaceInviteStatus::Accepted
            } else {
                WorkspaceInviteStatus::Invited
            }
        );
    }

    assert_eq!(
        state.members.len(),
        WORKSPACE_INVITE_MAX_CLAIMS as usize + 1
    );
    let overflow = capability_invite_claim(
        &workspace_id,
        &owner,
        "inv_maximum",
        "dev_invitee_overflow",
        "req_invitee_overflow",
    );
    assert_eq!(
        authorize_event_with_history(&history, &overflow),
        Err(AuthorizationError::InviteExhausted {
            invite_id: "inv_maximum".to_owned(),
        })
    );
}

#[test]
fn workspace_invite_records_require_permission_and_track_lifecycle() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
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
        owner,
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let invite_record = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_test".to_owned(),
            invitee_device_id: member.clone(),
            display_name: "Rina".to_owned(),
            role: WorkspaceRole::Member,
            request_id: Some("req_test".to_owned()),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "endpoint_bootstrap".to_owned(),
        },
    ));
    let member_invite_record = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::WorkspaceInviteRecorded {
            invite_id: "inv_member".to_owned(),
            invitee_device_id: guest,
            display_name: "Guest".to_owned(),
            role: WorkspaceRole::Member,
            request_id: None,
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "endpoint_bootstrap".to_owned(),
        },
    ));
    let member_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member,
        EventBody::DeviceProfileUpdated {
            display_name: "Rina Cole".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let invite_resolved = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::WorkspaceInviteResolved {
            invite_id: "inv_test".to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
    ));

    assert!(
        authorize_event_with_history(
            &[root.clone(), admin_invite.clone(), member_invite.clone()],
            &invite_record
        )
        .is_ok()
    );
    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), admin_invite.clone(), member_invite.clone()],
            &member_invite_record
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "invite_member"
        })
    );

    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root, admin_invite, member_invite, invite_record.clone()])
        .unwrap();
    let invite = state.invites.get("inv_test").expect("invite should exist");
    assert_eq!(invite.status, WorkspaceInviteStatus::Invited);
    assert_eq!(invite.created_event_id, invite_record.event_id);
    assert_eq!(invite.request_id.as_deref(), Some("req_test"));

    state
        .apply_batch(std::slice::from_ref(&member_profile))
        .unwrap();
    let invite = state.invites.get("inv_test").expect("invite should exist");
    assert_eq!(invite.status, WorkspaceInviteStatus::Accepted);
    assert_eq!(invite.accepted_event_id, Some(member_profile.event_id));

    let resolve_report = state
        .apply_batch(std::slice::from_ref(&invite_resolved))
        .unwrap();
    assert!(resolve_report.applied_events.is_empty());
    assert_eq!(resolve_report.gaps.len(), 1);
    let invite = state.invites.get("inv_test").expect("invite should exist");
    assert_eq!(invite.status, WorkspaceInviteStatus::Accepted);
    assert_eq!(invite.resolved_event_id, None);
}

#[test]
fn owner_controls_admin_roles_and_admins_manage_regular_roles() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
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
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let guest_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: guest.clone(),
            role: WorkspaceRole::Guest,
        },
    ));
    let admin_promotes_guest_to_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: guest.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let admin_demotes_member_to_guest = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Guest,
        },
    ));
    let admin_promotes_member_to_admin = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let mut owner_promotes_member_to_admin_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Admin,
        },
    );
    owner_promotes_member_to_admin_signable.parents =
        vec![admin_demotes_member_to_guest.event_id.clone()];
    let owner_promotes_member_to_admin = signed(owner_promotes_member_to_admin_signable);
    let admin_demotes_admin_to_member = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let mut owner_demotes_admin_to_member_signable = SignableEvent::new(
        workspace_id,
        None,
        owner,
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    );
    owner_demotes_admin_to_member_signable.parents =
        vec![owner_promotes_member_to_admin.event_id.clone()];
    let owner_demotes_admin_to_member = signed(owner_demotes_admin_to_member_signable);

    let base_history = [
        root.clone(),
        admin_invite.clone(),
        member_invite.clone(),
        guest_invite.clone(),
    ];
    assert!(authorize_event_with_history(&base_history, &admin_promotes_guest_to_member).is_ok());
    assert!(authorize_event_with_history(&base_history, &admin_demotes_member_to_guest).is_ok());
    assert_eq!(
        authorize_event_with_history(&base_history, &admin_promotes_member_to_admin),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Admin,
            action: "manage_privileged_roles"
        })
    );
    assert!(authorize_event_with_history(&base_history, &owner_promotes_member_to_admin).is_ok());
    assert_eq!(
        authorize_event_with_history(
            &[
                root.clone(),
                admin_invite.clone(),
                member_invite.clone(),
                guest_invite.clone(),
                admin_demotes_member_to_guest.clone(),
                owner_promotes_member_to_admin.clone(),
            ],
            &admin_demotes_admin_to_member,
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Admin,
            action: "manage_privileged_roles"
        })
    );

    let mut state = WorkspaceState::new(root.event.workspace_id.clone());
    state
        .apply_batch(&[
            root,
            admin_invite,
            member_invite,
            guest_invite,
            admin_promotes_guest_to_member,
            admin_demotes_member_to_guest,
            owner_promotes_member_to_admin,
            owner_demotes_admin_to_member,
        ])
        .unwrap();

    assert_eq!(state.members[&member].role, WorkspaceRole::Member);
    assert_eq!(state.members[&guest].role, WorkspaceRole::Member);
}

#[test]
fn member_cannot_update_roles_or_change_root_owner_role() {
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
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let member_promotes_self = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        member.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: member.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let demote_root = signed(SignableEvent::new(
        workspace_id,
        None,
        owner.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: owner.clone(),
            role: WorkspaceRole::Admin,
        },
    ));

    assert_eq!(
        authorize_event_with_history(
            &[root.clone(), member_invite.clone()],
            &member_promotes_self
        ),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_privileged_roles"
        })
    );
    assert_eq!(
        authorize_event_with_history(&[root, member_invite], &demote_root),
        Err(AuthorizationError::WorkspaceRootRoleCannotBeChanged { device_id: owner })
    );
}

#[test]
fn admins_can_update_workspace_access_policy() {
    let workspace_id = WorkspaceId::new();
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
    let admin_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: admin.clone(),
            role: WorkspaceRole::Admin,
        },
    ));
    let policy_update = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        admin,
        EventBody::WorkspaceAccessPolicyUpdated {
            policy: WorkspaceAccessPolicy::RequestAccess,
        },
    ));

    let mut state = WorkspaceState::new(workspace_id);
    state
        .apply_batch(&[root, admin_invite, policy_update])
        .unwrap();

    assert_eq!(state.access_policy, WorkspaceAccessPolicy::RequestAccess);
}

#[test]
fn members_cannot_update_workspace_access_policy() {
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
    let member_invite = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::MemberInvited {
            invitee_device_id: member.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let policy_update = signed(SignableEvent::new(
        workspace_id,
        None,
        member,
        EventBody::WorkspaceAccessPolicyUpdated {
            policy: WorkspaceAccessPolicy::Discoverable,
        },
    ));

    assert_eq!(
        authorize_event_with_history(&[root, member_invite], &policy_update),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_workspace_settings"
        })
    );
}
