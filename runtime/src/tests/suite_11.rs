use super::*;

#[test]
fn workspace_details_rename_appears_in_snapshot_and_summaries_after_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(directory.path(), None).unwrap();
    let workspace_id = WorkspaceId(
        runtime
            .create_workspace("Original", "general")
            .unwrap()
            .workspace_id,
    );
    let untouched_id = WorkspaceId(
        runtime
            .create_workspace("Untouched", "general")
            .unwrap()
            .workspace_id,
    );
    assert_eq!(
        runtime
            .workspace_snapshot(workspace_id.clone())
            .unwrap()
            .name,
        "Original"
    );

    let context = runtime.workspace_write_context(&workspace_id).unwrap();
    let mut event = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.device_id().clone(),
        EventBody::WorkspaceDetailsUpdated {
            name: "Studio · 更新".to_owned(),
        },
    );
    event.parents = context.head_event_ids;
    let signed = runtime.identity.sign_event(event);
    runtime.store.append_event(&signed).unwrap();
    drop(runtime);

    let runtime = LocalRuntime::open(directory.path(), None).unwrap();
    assert_eq!(
        runtime
            .decrypted_workspace_snapshot(workspace_id.clone())
            .unwrap()
            .name,
        "Studio · 更新"
    );
    let summaries = runtime.list_workspaces().unwrap();
    assert!(
        summaries.iter().any(
            |summary| summary.workspace_id == workspace_id.0 && summary.name == "Studio · 更新"
        )
    );
    assert!(
        summaries
            .iter()
            .any(|summary| summary.workspace_id == untouched_id.0 && summary.name == "Untouched")
    );
}

#[tokio::test]
async fn pull_workspace_from_peer_auto_joins_openmls_channel_group() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("OpenMLS Channel Auto Join", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "vault", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }

    let bob_package = bob
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }

    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    let added = alice
        .add_openmls_channel_group_member(
            workspace_id.clone(),
            private_channel_id.clone(),
            DeviceKeyPackageId(bob_package.key_package_id),
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private pull after automatic MLS join",
        )
        .unwrap();

    let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", alice_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("alice".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let pulled = bob
        .pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(pulled.openmls_catchup.channel_groups.len(), 1);
    assert_eq!(
        pulled.openmls_catchup.channel_groups[0].channel_id,
        private_channel_id.0
    );
    assert_eq!(
        pulled.openmls_catchup.channel_groups[0].joined_event_id,
        Some(added.event_id)
    );

    let snapshot = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id, "private pull")
        .unwrap();
    assert_eq!(
        snapshot.timeline[0].body,
        "private pull after automatic MLS join"
    );
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "private pull after automatic MLS join");

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn uninvited_member_reply_is_rejected_by_local_runtime() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("No Invite", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();

    let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", alice_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    let error = bob
        .send_message(workspace_id.clone(), channel_id, "uninvited reply")
        .unwrap_err();
    let events = bob.workspace_events(&workspace_id).unwrap();

    assert!(error.to_string().contains("not a workspace member"));
    assert_eq!(events.len(), 2);
    assert!(
        !serde_json::to_string(&events)
            .unwrap()
            .contains("uninvited reply")
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn workspace_deletion_reaches_a_returning_peer_with_an_unsynced_write() {
    assert_workspace_deletion_reaches_a_returning_peer(true).await;
}

#[tokio::test]
async fn workspace_deletion_reaches_a_returning_peer_using_generic_sync() {
    assert_workspace_deletion_reaches_a_returning_peer(false).await;
}

async fn assert_workspace_deletion_reaches_a_returning_peer(direct_sync: bool) {
    let owner_dir = tempfile::tempdir().unwrap();
    let peer_dir = tempfile::tempdir().unwrap();
    let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let peer = LocalRuntime::open(peer_dir.path(), None).unwrap();
    let created = owner
        .create_workspace("Disposable workspace", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let other_workspace_id = owner
        .create_workspace("Other workspace", "general")
        .unwrap()
        .workspace_id;
    owner
        .invite_member(
            workspace_id.clone(),
            peer.device_id().clone(),
            WorkspaceRole::Admin,
        )
        .unwrap();
    owner
        .send_message(workspace_id.clone(), channel_id.clone(), "Earlier history")
        .unwrap();
    for event in owner.workspace_context(&workspace_id).unwrap().events {
        peer.store.append_event(&event).unwrap();
    }
    peer.import_workspace_key(owner.export_workspace_key(workspace_id.clone()).unwrap())
        .unwrap();
    assert!(matches!(
        peer.delete_workspace(workspace_id.clone()),
        Err(RuntimeError::WorkspaceDeletionPrimaryOwnerRequired)
    ));

    let deletion = owner.delete_workspace(workspace_id.clone()).unwrap();
    assert_eq!(
        owner.delete_workspace(workspace_id.clone()).unwrap(),
        deletion
    );
    assert!(
        owner
            .workspace_snapshot(workspace_id.clone())
            .unwrap()
            .deleted
    );
    assert!(matches!(
        owner.send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "Owner cannot post"
        ),
        Err(RuntimeError::Authorization(
            AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert!(matches!(
        owner.create_workspace_invite(
            workspace_id.clone(),
            String::new(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new()
        ),
        Err(RuntimeError::Authorization(
            AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert!(
        !owner
            .workspace_snapshot(WorkspaceId(other_workspace_id))
            .unwrap()
            .deleted
    );

    // The peer produced a local write before hearing about the deletion.
    peer.send_message(
        workspace_id.clone(),
        channel_id.clone(),
        "Queued while offline",
    )
    .unwrap();
    let server = DirectPeerServer::bind(
        "127.0.0.1:0",
        EventStore::open(&owner.paths().event_store).unwrap(),
    )
    .await
    .unwrap();
    let route = PeerAddress {
        peer_id: PeerId("owner".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;
    let sync = || async {
        if direct_sync {
            peer.sync_workspace_direct(&transport, &route, workspace_id.clone())
                .await
        } else {
            peer.sync_workspace_with_peer(&transport, &route, workspace_id.clone())
                .await
        }
        .unwrap()
    };
    let result = sync().await;
    assert!(result.pulled.deleted);
    assert!(result.pulled.fetched_event_ids.contains(&deletion.event_id));
    assert!(result.pulled.invite_profile_event_ids.is_empty());
    assert_eq!(result.pulled.openmls_catchup.event_count, 0);
    assert!(sync().await.pulled.deleted);

    let _ = shutdown_tx.send(());
    server_task.await.unwrap().unwrap();
    drop(peer);
    let reopened = LocalRuntime::open(peer_dir.path(), None).unwrap();
    let summary = reopened
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|item| item.workspace_id == workspace_id.0)
        .unwrap();
    assert!(summary.deleted);
    assert_eq!(summary.unread_count, 0);
    assert!(summary.has_workspace_key);
    assert!(matches!(
        reopened.send_message(workspace_id.clone(), channel_id, "Cannot post after reopen"),
        Err(RuntimeError::Authorization(
            AuthorizationError::WorkspaceDeleted
        ))
    ));
    assert_eq!(
        reopened
            .workspace_context(&workspace_id)
            .unwrap()
            .state
            .deleted_event_id,
        Some(EventId(deletion.event_id))
    );
}
