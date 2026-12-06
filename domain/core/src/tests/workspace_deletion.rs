use super::*;

fn event(
    workspace_id: &WorkspaceId,
    author: &DeviceId,
    body: EventBody,
    parents: &[&SignedEvent],
) -> SignedEvent {
    let mut event = SignableEvent::new(workspace_id.clone(), None, author.clone(), body);
    event.parents = parents.iter().map(|event| event.event_id.clone()).collect();
    signed(event)
}

#[test]
fn workspace_deletion_requires_primary_owner_scope_and_complete_history() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_primary".to_owned());
    let other_owner = DeviceId("dev_other_owner".to_owned());
    let admin = DeviceId("dev_admin".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let grant = |invitee_device_id, role| {
        event(
            &workspace_id,
            &owner,
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            },
            &[&root],
        )
    };
    let roles = [
        root.clone(),
        grant(other_owner.clone(), WorkspaceRole::Owner),
        grant(admin.clone(), WorkspaceRole::Admin),
    ];
    for actor in [other_owner, admin] {
        let delete = event(
            &workspace_id,
            &actor,
            EventBody::WorkspaceDeleted {},
            &[&root],
        );
        assert_eq!(
            authorize_event_with_history(&roles, &delete),
            Err(AuthorizationError::WorkspaceDeletionPrimaryOwnerRequired)
        );
    }
    let delete = event(
        &workspace_id,
        &owner,
        EventBody::WorkspaceDeleted {},
        &[&root],
    );
    authorize_event_with_history(&roles, &delete).unwrap();
    let missing_parent = event(&workspace_id, &owner, EventBody::WorkspaceDeleted {}, &[]);
    assert_eq!(
        authorize_event_with_history(&roles, &missing_parent),
        Err(AuthorizationError::EventPayloadRequired {
            label: "workspace deletion parent event ID",
        })
    );

    let mut wrong_scope = delete.event.clone();
    wrong_scope.channel_id = Some(ChannelId::new());
    assert_eq!(
        authorize_event_with_history(&roles, &signed(wrong_scope)),
        Err(AuthorizationError::WorkspaceDeletionChannelContext)
    );
    assert_eq!(
        authorize_event_with_history(
            &roles[..1],
            &event(
                &workspace_id,
                &owner,
                EventBody::WorkspaceDeleted {},
                &[&roles[1]],
            )
        ),
        Err(AuthorizationError::WorkspaceDeletionHistoryRequired)
    );
    let mut state = WorkspaceState::new(workspace_id);
    state.apply_batch(&roles).unwrap();
    let compact = state.access_index().to_trust_snapshot().unwrap();
    assert_eq!(
        authorize_event_with_trust_snapshot(&compact, &delete),
        Err(AuthorizationError::WorkspaceDeletionHistoryRequired)
    );
}

#[test]
fn workspace_deletion_keeps_pre_delete_history_and_blocks_mutations_after_replay() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let target = DeviceId("dev_joiner".to_owned());
    let root = workspace_root(&workspace_id, &owner);
    let rename = event(
        &workspace_id,
        &owner,
        EventBody::WorkspaceDetailsUpdated {
            name: "Archived name".to_owned(),
        },
        &[&root],
    );
    let independent_change = event(
        &workspace_id,
        &owner,
        EventBody::WorkspaceAccessPolicyUpdated {
            policy: WorkspaceAccessPolicy::InviteOnly,
        },
        &[&root],
    );
    let delete = event(
        &workspace_id,
        &owner,
        EventBody::WorkspaceDeleted {},
        &[&rename],
    );
    let post_delete_invite = event(
        &workspace_id,
        &owner,
        EventBody::MemberInvited {
            invitee_device_id: target.clone(),
            role: WorkspaceRole::Member,
        },
        &[&delete],
    );
    let mut out_of_order = [
        post_delete_invite.clone(),
        delete.clone(),
        root,
        independent_change.clone(),
        rename.clone(),
    ];
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(&out_of_order).unwrap();
    assert!(state.deleted);
    assert_eq!(state.deleted_event_id.as_ref(), Some(&delete.event_id));
    assert_eq!(state.name.as_deref(), Some("Archived name"));
    assert!(report.applied_events.contains(&rename.event_id));
    assert!(report.applied_events.contains(&independent_change.event_id));
    assert!(!report.applied_events.contains(&post_delete_invite.event_id));
    assert!(!state.members.contains_key(&target));
    assert_eq!(
        state.access_index().role_for(&owner),
        Some(WorkspaceRole::Owner)
    );
    assert!(matches!(
        state.access_index().to_trust_snapshot(),
        Err(AuthorizationError::WorkspaceDeleted)
    ));
    assert!(matches!(
        state.apply(&post_delete_invite),
        Err(CoreError::Authorization(
            AuthorizationError::WorkspaceDeleted
        ))
    ));

    out_of_order.reverse();
    let mut reversed = WorkspaceState::new(workspace_id);
    assert_eq!(
        reversed.apply_batch(&out_of_order).unwrap().applied_events,
        report.applied_events
    );
    assert_eq!(reversed.deleted_event_id, state.deleted_event_id);
}
