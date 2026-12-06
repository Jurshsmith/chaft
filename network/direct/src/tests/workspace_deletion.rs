use super::*;
use std::collections::HashSet;

#[test]
fn deletion_persists_its_needed_proofs_and_blocks_stale_snapshot_writes() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let before = small_signed_trust_snapshot(&owner, &workspace_id);
    let root = &before.root_event;
    let sign = |body, parent: &SignedEvent| {
        let mut event =
            SignableEvent::new(workspace_id.clone(), None, owner.device_id().clone(), body);
        event.parents.push(parent.event_id.clone());
        owner.sign_event(event)
    };
    let history = sign(
        EventBody::WorkspaceDetailsUpdated {
            name: "Archived".to_owned(),
        },
        root,
    );
    let unrelated = sign(
        EventBody::WorkspaceDetailsUpdated {
            name: "Unrelated".to_owned(),
        },
        root,
    );
    let delete = sign(EventBody::WorkspaceDeleted {}, &history);
    let test_publish = |proof_events, publish_events| {
        authorize_publish_batch_in_memory(
            &workspace_id,
            std::slice::from_ref(root),
            proof_events,
            &[],
            publish_events,
            &HashSet::new(),
        )
    };
    assert!(test_publish(Vec::new(), vec![delete.clone()]).is_err());
    assert!(test_publish(vec![history.clone(), delete.clone()], Vec::new()).is_err());
    let (promoted, _) =
        test_publish(vec![unrelated, history.clone()], vec![delete.clone()]).unwrap();
    assert_eq!(promoted, vec![history.clone(), delete.clone()]);
    let durable = [root.clone(), history, delete.clone()];

    let legacy_rename = sign(
        EventBody::WorkspaceDetailsUpdated {
            name: "Attempt".to_owned(),
        },
        root,
    );
    assert!(authorize_event_with_trust_snapshot(&before.snapshot, &legacy_rename).is_ok());
    let err = authorize_publish_batch_in_memory(
        &workspace_id,
        &durable,
        Vec::new(),
        &[before],
        vec![legacy_rename],
        &HashSet::new(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("workspace has been deleted"));
    let (duplicate, _) = authorize_publish_batch_in_memory(
        &workspace_id,
        &durable,
        Vec::new(),
        &[],
        vec![delete],
        &HashSet::new(),
    )
    .unwrap();
    assert!(duplicate.is_empty());
}

#[test]
fn deletion_rejects_a_batch_with_a_post_deletion_child() {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let before = small_signed_trust_snapshot(&owner, &workspace_id);
    let sign = |body, parent: &SignedEvent| {
        let mut event =
            SignableEvent::new(workspace_id.clone(), None, owner.device_id().clone(), body);
        event.parents.push(parent.event_id.clone());
        owner.sign_event(event)
    };
    let delete = sign(EventBody::WorkspaceDeleted {}, &before.root_event);
    let child = sign(
        EventBody::WorkspaceDetailsUpdated {
            name: "After deletion".to_owned(),
        },
        &delete,
    );
    let err = authorize_publish_batch_in_memory(
        &workspace_id,
        std::slice::from_ref(&before.root_event),
        Vec::new(),
        &[],
        vec![delete, child],
        &HashSet::new(),
    )
    .unwrap_err();
    assert!(matches!(err, NetError::Protocol(_)));
}

#[test]
fn returning_peer_never_serves_its_unsent_message_to_a_third_member() {
    use chaft_types::{MessageId, WorkspaceRole};
    use chaft_wire::WireRbsrRange;

    let directory = tempfile::tempdir().unwrap();
    let live_path = directory.path().join("returning.sqlite");
    let backup_path = directory.path().join("restored.sqlite");
    let store = EventStore::open(&live_path).unwrap();
    let workspace = WorkspaceId::new();
    let active_workspace = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let returning_peer = DeviceIdentity::generate();
    let requesting_member = DeviceIdentity::generate();
    let channel = ChannelId::new();
    let sign = |ws: &WorkspaceId,
                identity: &DeviceIdentity,
                channel_id: Option<ChannelId>,
                body,
                parent: Option<&SignedEvent>| {
        let mut event =
            SignableEvent::new(ws.clone(), channel_id, identity.device_id().clone(), body);
        event
            .parents
            .extend(parent.map(|event| event.event_id.clone()));
        identity.sign_event(event)
    };
    let root = sign(
        &workspace,
        &owner,
        None,
        EventBody::WorkspaceCreated {
            name: "Shared workspace".to_owned(),
        },
        None,
    );
    let room = sign(
        &workspace,
        &owner,
        None,
        EventBody::ChannelCreated {
            channel_id: channel.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
        Some(&root),
    );
    let invite = |member: &DeviceIdentity, parent| {
        sign(
            &workspace,
            &owner,
            None,
            EventBody::MemberInvited {
                invitee_device_id: member.device_id().clone(),
                role: WorkspaceRole::Member,
            },
            Some(parent),
        )
    };
    let first_member = invite(&returning_peer, &room);
    let second_member = invite(&requesting_member, &first_member);
    let unsent = sign(
        &workspace,
        &returning_peer,
        Some(channel),
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: SealedPayload {
                mode: PayloadEncryption::Aes256GcmSiv,
                key_id: "test-key".to_owned(),
                nonce: vec![1; 12],
                aad: Vec::new(),
                bytes: vec![2; 32],
            },
            attachments: Vec::new(),
        },
        Some(&second_member),
    );
    let tombstone = sign(
        &workspace,
        &owner,
        None,
        EventBody::WorkspaceDeleted {},
        Some(&second_member),
    );
    let active_root = sign(
        &active_workspace,
        &owner,
        None,
        EventBody::WorkspaceCreated {
            name: "Still open".to_owned(),
        },
        None,
    );
    let unauthorized_tombstone = sign(
        &active_workspace,
        &returning_peer,
        None,
        EventBody::WorkspaceDeleted {},
        Some(&active_root),
    );
    for event in [
        &root,
        &room,
        &first_member,
        &second_member,
        &unsent,
        &active_root,
    ] {
        store.append_event(event).unwrap();
    }
    assert!(
        store
            .workspace_deletion_candidate_ids(None)
            .unwrap()
            .is_empty()
    );
    let mut before_deletion = chaft_core::WorkspaceState::new(workspace.clone());
    assert!(
        before_deletion
            .apply_batch(
                &store
                    .list_servable_events_for_workspace(&workspace.0)
                    .unwrap()
            )
            .unwrap()
            .applied_events
            .contains(&unsent.event_id)
    );
    let expected_ids = store.list_event_ids_for_workspace(&workspace.0).unwrap();
    store
        .append_events_atomically_if_workspace_history_matches(
            &workspace.0,
            &expected_ids,
            std::slice::from_ref(&tombstone),
        )
        .unwrap();
    store.append_event(&unauthorized_tombstone).unwrap();
    assert!(
        store
            .get_servable_event(&unsent.event_id)
            .unwrap()
            .is_some()
    );
    store.snapshot_vacuum_into(&backup_path).unwrap();
    drop(store);
    let restored = EventStore::open(&backup_path).unwrap();
    assert_eq!(
        restored
            .workspace_deletion_candidate_ids(Some(&workspace.0))
            .unwrap(),
        vec![workspace.0.clone()]
    );
    assert_eq!(
        restored
            .workspace_deletion_candidate_ids(Some(&active_workspace.0))
            .unwrap(),
        vec![active_workspace.0.clone()]
    );
    let store = Arc::new(Mutex::new(restored));
    let trust = Arc::new(Mutex::new(
        crate::trust_pins::WorkspaceTrustPinStore::default(),
    ));
    let request = |req| {
        handle_request_with_trust_pins(
            req,
            Arc::clone(&store),
            None,
            None,
            None,
            Arc::clone(&trust),
        )
        .unwrap()
    };
    let expected = [&root, &room, &first_member, &second_member, &tombstone]
        .into_iter()
        .map(|event| event.event_id.0.clone())
        .collect::<Vec<_>>();

    let mut cursor = Some(0);
    let mut advertised = Vec::new();
    while let Some(next) = cursor {
        let mut inventory = empty_sync_request(WireSyncRequestKind::Inventory);
        inventory.workspace_id = Some(workspace.0.clone());
        inventory.inventory_after_rowid = Some(next);
        inventory.inventory_limit = Some(2);
        let response = request(inventory);
        assert_eq!(response.inventory_total_count, Some(expected.len() as u64));
        advertised.extend(response.event_ids);
        cursor = response.inventory_next_cursor;
        assert!(advertised.len() <= expected.len());
    }
    assert_eq!(advertised, expected);

    let mut mixed_inventory = empty_sync_request(WireSyncRequestKind::Inventory);
    mixed_inventory.inventory_start_index = Some(3);
    mixed_inventory.inventory_limit = Some(4);
    let mixed = request(mixed_inventory);
    assert_eq!(mixed.inventory_total_count, Some(7));
    assert_eq!(
        mixed.event_ids,
        [
            second_member.event_id.0.clone(),
            active_root.event_id.0.clone(),
            tombstone.event_id.0.clone(),
            unauthorized_tombstone.event_id.0.clone(),
        ]
    );

    let mut concurrent_write = unsent.event.clone();
    if let EventBody::MessageCreatedEncrypted { message_id, .. } = &mut concurrent_write.body {
        *message_id = MessageId::new();
    }
    let concurrent_write = returning_peer.sign_event(concurrent_write);
    EventStore::open(&backup_path)
        .unwrap()
        .append_event(&concurrent_write)
        .unwrap();
    let mut repeated_inventory = empty_sync_request(WireSyncRequestKind::Inventory);
    repeated_inventory.workspace_id = Some(workspace.0.clone());
    let repeated = request(repeated_inventory);
    assert_eq!(repeated.inventory_total_count, Some(expected.len() as u64));
    assert_eq!(repeated.event_ids, expected);

    let mut fetch = empty_sync_request(WireSyncRequestKind::FetchEvents);
    fetch.event_ids = vec![
        unsent.event_id.0.clone(),
        concurrent_write.event_id.0.clone(),
        tombstone.event_id.0.clone(),
        active_root.event_id.0.clone(),
    ];
    let fetched = request(fetch)
        .event_envelopes
        .into_iter()
        .map(|envelope| decode_event_envelope(envelope).unwrap().event_id)
        .collect::<Vec<_>>();
    assert_eq!(fetched, [tombstone.event_id.clone(), active_root.event_id]);

    let mut reconcile = empty_sync_request(WireSyncRequestKind::RbsrReconcile);
    reconcile.workspace_id = Some(workspace.0);
    reconcile.rbsr_ranges = vec![WireRbsrRange {
        lower_bound: None,
        upper_bound: None,
        fingerprint: Vec::new(),
        count: 0,
    }];
    let reconciled = request(reconcile);
    assert_eq!(reconciled.rbsr_results[0].count, expected.len() as u64);
    assert_eq!(
        reconciled.rbsr_results[0]
            .event_ids
            .iter()
            .collect::<BTreeSet<_>>(),
        expected.iter().collect::<BTreeSet<_>>(),
    );
}
