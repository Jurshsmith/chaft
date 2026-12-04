use super::*;

fn rename(
    workspace_id: &WorkspaceId,
    author: &DeviceId,
    name: &str,
    parents: &[&SignedEvent],
    physical_ms: i64,
) -> SignableEvent {
    let mut event = SignableEvent::new(
        workspace_id.clone(),
        None,
        author.clone(),
        EventBody::WorkspaceDetailsUpdated {
            name: name.to_owned(),
        },
    );
    event.parents = parents.iter().map(|event| event.event_id.clone()).collect();
    event.timestamp = HybridTimestamp {
        physical_ms,
        logical: 0,
    };
    event
}

#[test]
fn workspace_details_require_workspace_scope_parent_and_a_valid_name() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let history = std::slice::from_ref(&root);
    let mut renamed = rename(&workspace_id, &owner, "New name", &[&root], 100);
    renamed.channel_id = Some(ChannelId::new());
    assert_eq!(
        authorize_event_with_history(history, &signed(renamed)),
        Err(AuthorizationError::WorkspaceDetailsChannelContext)
    );
    let missing_parent = signed(rename(&workspace_id, &owner, "New name", &[], 100));
    assert_eq!(
        authorize_event_with_history(history, &missing_parent),
        Err(AuthorizationError::EventPayloadRequired {
            label: "workspace details update parent event ID",
        })
    );

    let blank = signed(rename(&workspace_id, &owner, " \t ", &[&root], 100));
    assert_eq!(
        authorize_event_with_history(history, &blank),
        Err(AuthorizationError::EventPayloadRequired {
            label: "workspace name",
        })
    );
    let maximum_name = "é".repeat(WORKSPACE_NAME_MAX_BYTES / 2);
    let accepted = signed(rename(&workspace_id, &owner, &maximum_name, &[&root], 100));
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(&[root.clone(), accepted]).unwrap();
    assert_eq!(report.applied_events.len(), 2);
    assert_eq!(state.name.as_deref(), Some(maximum_name.as_str()));

    let oversized = signed(rename(
        &workspace_id,
        &owner,
        &format!("{maximum_name}a"),
        &[&root],
        101,
    ));
    assert_eq!(
        authorize_event_with_history(history, &oversized),
        Err(AuthorizationError::EventPayloadTooLarge {
            label: "workspace name",
            actual_bytes: WORKSPACE_NAME_MAX_BYTES + 1,
            max_bytes: WORKSPACE_NAME_MAX_BYTES,
        })
    );
}

#[test]
fn workspace_details_replay_is_causal_and_independent_of_event_order() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let member = DeviceId("dev_member".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let invite = |device_id, role| {
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: device_id,
                role,
            },
        );
        event.parents.push(root.event_id.clone());
        signed(event)
    };
    let invite_admin = invite(admin.clone(), WorkspaceRole::Admin);
    let invite_member = invite(member.clone(), WorkspaceRole::Member);
    let history = [root.clone(), invite_admin.clone(), invite_member.clone()];

    let member_update = signed(rename(
        &workspace_id,
        &member,
        "Denied",
        &[&invite_member],
        500,
    ));
    assert_eq!(
        authorize_event_with_history(&history, &member_update),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Member,
            action: "manage_workspace_settings",
        })
    );
    let owner_update = signed(rename(
        &workspace_id,
        &owner,
        "Owner choice",
        &[&invite_admin],
        300,
    ));
    let admin_update = signed(rename(
        &workspace_id,
        &admin,
        "Admin choice",
        &[&invite_admin],
        300,
    ));
    let mut fork = history.to_vec();
    fork.extend([owner_update.clone(), admin_update.clone()]);
    let mut forward = WorkspaceState::new(workspace_id.clone());
    let report = forward.apply_batch(&fork).unwrap();
    fork.reverse();
    let mut reversed = WorkspaceState::new(workspace_id.clone());
    let reversed_report = reversed.apply_batch(&fork).unwrap();
    assert_eq!(reversed_report.applied_events, report.applied_events);
    assert_eq!(forward.name.as_deref(), Some("Admin choice"));
    assert_eq!(reversed.name, forward.name);

    let mut demotion = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberRoleUpdated {
            member_device_id: admin,
            role: WorkspaceRole::Member,
        },
    );
    demotion.parents.push(invite_admin.event_id.clone());
    let mut demoted = WorkspaceState::new(workspace_id.clone());
    let report = demoted
        .apply_batch(&[
            admin_update.clone(),
            signed(demotion),
            invite_admin,
            root.clone(),
        ])
        .unwrap();
    assert!(!report.applied_events.contains(&admin_update.event_id));
    assert_eq!(demoted.name.as_deref(), Some("Chaft"));

    let reconciling_update = signed(rename(
        &workspace_id,
        &owner,
        "Reconciled name",
        &[&owner_update, &admin_update],
        100,
    ));
    fork.insert(0, reconciling_update.clone());
    let mut reconciled = WorkspaceState::new(workspace_id.clone());
    let reconciled_report = reconciled.apply_batch(&fork).unwrap();
    assert!(reconciled_report.gaps.is_empty());
    assert_eq!(
        reconciled_report.applied_events.last(),
        Some(&reconciling_update.event_id)
    );
    assert_eq!(reconciled.name.as_deref(), Some("Reconciled name"));

    let mut incomplete = WorkspaceState::new(workspace_id);
    let missing = incomplete.apply_batch(&[root, reconciling_update]).unwrap();
    assert_eq!(missing.gaps.len(), 1);
    assert_eq!(missing.gaps[0].missing_parent_ids.len(), 2);
}
