use super::*;

#[tokio::test]
async fn retry_pending_blob_transfers_caps_peer_error_messages() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"oversized peer error retry blob".to_vec();
    let attachment_path = alice_dir.path().join("oversized-peer-error.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Oversized Retry Peer Error", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry oversized peer error attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("oversized-error-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("needs retry".to_owned()),
        )
        .unwrap();
    let transport = CountingCompleteAvailabilityTransport::failing(
        attachment.blob_hash.clone(),
        "é".repeat(BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES),
    );

    let retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id, std::slice::from_ref(&peer))
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(retry.peer_errors.len(), 1);
    assert_eq!(
        retry.peer_errors[0].message.len(),
        BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES
    );
    assert!(
        retry.peer_errors[0]
            .message
            .is_char_boundary(retry.peer_errors[0].message.len())
    );
    assert!(retry.peer_errors[0].suspect_protocol_error);
    assert!(retry.blob_transfer_attempts.is_empty());
}

#[tokio::test]
async fn retry_pending_blob_transfers_reconciles_failed_attempt_from_fallback_peer() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"fallback already has blob".to_vec();
    let attachment_path = alice_dir.path().join("fallback-recovered.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Fallback Reconcile Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry fallback recovered attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    node_blob_store
        .put_bytes_with_hash(&attachment.blob_hash, &ciphertext)
        .unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let stale_peer = PeerAddress {
        peer_id: PeerId("offline-node".to_owned()),
        endpoint: "127.0.0.1:1".to_owned(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let failed = alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("offline peer".to_owned()),
        )
        .unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let retry_peers = vec![fallback_peer.clone(), stale_peer.clone()];
    let retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id.clone(), &retry_peers)
        .await
        .unwrap();

    assert_eq!(retry.pending_attempt_ids, vec![failed.attempt_id.clone()]);
    assert!(retry.retried_blob_hashes.is_empty());
    assert_eq!(retry.reconciled_blob_hashes, vec![attachment.blob_hash]);
    assert!(retry.missing_blob_hashes.is_empty());
    assert!(retry.skipped_blob_hashes.is_empty());
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 1);
    let reconciled = &retry.blob_transfer_attempts[0];
    assert_eq!(reconciled.attempt_id, failed.attempt_id);
    assert_eq!(reconciled.peer_endpoint, stale_peer.endpoint);
    assert_eq!(reconciled.status, BlobTransferStatus::Succeeded);
    assert!(reconciled.finished_at_unix_ms.is_some());
    assert!(reconciled.error.is_none());
    assert_eq!(
        alice.blob_transfer_ledger().unwrap().entries,
        vec![reconciled.clone()]
    );

    let second_retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id, &[fallback_peer])
        .await
        .unwrap();
    assert!(second_retry.pending_attempt_ids.is_empty());
    assert!(second_retry.reconciled_blob_hashes.is_empty());
    assert!(second_retry.blob_transfer_attempts.is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn retry_pending_blob_transfers_continues_after_churned_peer() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"repair survives churned first peer".to_vec();
    let attachment_path = alice_dir.path().join("churned-peer-repair.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Churned Peer Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry should survive churned peer",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let churned_peer = PeerAddress {
        peer_id: PeerId("churned-node".to_owned()),
        endpoint: "127.0.0.1:7011".to_owned(),
    };
    let historical_peer = PeerAddress {
        peer_id: PeerId("historical-node".to_owned()),
        endpoint: "127.0.0.1:7010".to_owned(),
    };
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: "127.0.0.1:7012".to_owned(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &historical_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let failed = alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("churned peer".to_owned()),
        )
        .unwrap();
    let transport = ChurnyWholeBlobRepairTransport::new(
        attachment.blob_hash.clone(),
        churned_peer.endpoint.clone(),
    );

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id,
            &[churned_peer.clone(), fallback_peer.clone()],
        )
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 2);
    assert_eq!(transport.upload_count(), 1);
    assert_eq!(retry.pending_attempt_ids, vec![failed.attempt_id.clone()]);
    assert_eq!(
        retry.retried_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert_eq!(
        retry.reconciled_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert_eq!(retry.peer_errors.len(), 1);
    assert_eq!(retry.peer_errors[0].peer_endpoint, churned_peer.endpoint);
    assert_eq!(retry.peer_errors[0].blob_hash, attachment.blob_hash);
    assert!(retry.peer_errors[0].suspect_protocol_error);
    assert_eq!(retry.blob_transfer_attempts.len(), 2);
    let upload_attempt = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.peer_endpoint == fallback_peer.endpoint)
        .unwrap();
    assert_eq!(upload_attempt.status, BlobTransferStatus::Succeeded);
    let reconciled = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.attempt_id == failed.attempt_id)
        .unwrap();
    assert_eq!(reconciled.peer_endpoint, historical_peer.endpoint);
    assert_eq!(reconciled.status, BlobTransferStatus::Succeeded);
    assert!(reconciled.error.is_none());
    assert!(
        alice
            .blob_transfer_ledger()
            .unwrap()
            .entries
            .iter()
            .all(|attempt| attempt.status == BlobTransferStatus::Succeeded)
    );
}

#[tokio::test]
async fn retry_pending_blob_transfers_prioritizes_unfailed_fallback_peer() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"repair avoids recently failed peer".to_vec();
    let attachment_path = alice_dir.path().join("planned-fallback-repair.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Planned Fallback Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry should skip recently failed peer",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let failed_peer = PeerAddress {
        peer_id: PeerId("failed-node".to_owned()),
        endpoint: "127.0.0.1:7021".to_owned(),
    };
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: "127.0.0.1:7022".to_owned(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &failed_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let failed = alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("recently failed peer".to_owned()),
        )
        .unwrap();
    let transport = ChurnyWholeBlobRepairTransport::new(
        attachment.blob_hash.clone(),
        failed_peer.endpoint.clone(),
    );

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id,
            &[failed_peer.clone(), fallback_peer.clone()],
        )
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(transport.upload_count(), 1);
    assert_eq!(retry.pending_attempt_ids, vec![failed.attempt_id.clone()]);
    assert_eq!(
        retry.retried_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert_eq!(
        retry.reconciled_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 2);
    let upload_attempt = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.peer_endpoint == fallback_peer.endpoint)
        .unwrap();
    assert_eq!(upload_attempt.status, BlobTransferStatus::Succeeded);
    let reconciled = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.attempt_id == failed.attempt_id)
        .unwrap();
    assert_eq!(reconciled.peer_endpoint, failed_peer.endpoint);
    assert_eq!(reconciled.status, BlobTransferStatus::Succeeded);
    assert!(reconciled.error.is_none());
}

#[tokio::test]
async fn retry_pending_blob_transfers_reconciles_duplicate_blob_attempts_once() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"duplicate attempts already recovered".to_vec();
    let attachment_path = alice_dir.path().join("duplicate-recovered.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Duplicate Reconcile Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry duplicate recovered attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let first_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-a".to_owned()),
        endpoint: "127.0.0.1:1".to_owned(),
    };
    let second_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-b".to_owned()),
        endpoint: "127.0.0.1:2".to_owned(),
    };
    let first_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &first_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let first_failed = alice
        .record_blob_transfer_finished(
            &first_started,
            BlobTransferStatus::Failed,
            Some("offline peer a".to_owned()),
        )
        .unwrap();
    let second_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &second_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let second_failed = alice
        .record_blob_transfer_finished(
            &second_started,
            BlobTransferStatus::Failed,
            Some("offline peer b".to_owned()),
        )
        .unwrap();
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let transport = CountingCompleteAvailabilityTransport::new(attachment.blob_hash.clone());

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id.clone(),
            std::slice::from_ref(&fallback_peer),
        )
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(
        retry.pending_attempt_ids,
        vec![
            first_failed.attempt_id.clone(),
            second_failed.attempt_id.clone()
        ]
    );
    assert!(retry.retried_blob_hashes.is_empty());
    assert_eq!(
        retry.reconciled_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 2);
    assert_eq!(
        retry
            .blob_transfer_attempts
            .iter()
            .map(|attempt| attempt.attempt_id.clone())
            .collect::<Vec<_>>(),
        vec![first_failed.attempt_id.clone(), second_failed.attempt_id]
    );
    assert!(
        retry
            .blob_transfer_attempts
            .iter()
            .all(|attempt| attempt.status == BlobTransferStatus::Succeeded
                && attempt.error.is_none()
                && attempt.finished_at_unix_ms.is_some())
    );
    assert!(
        alice
            .blob_transfer_ledger()
            .unwrap()
            .entries
            .iter()
            .all(|attempt| attempt.status == BlobTransferStatus::Succeeded)
    );

    let second_retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id, &[fallback_peer])
        .await
        .unwrap();
    assert!(second_retry.pending_attempt_ids.is_empty());
    assert_eq!(transport.fetch_count(), 1);
}

#[tokio::test]
async fn retry_pending_blob_transfers_reconciles_duplicate_blob_attempts_after_upload() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"duplicate attempts need one upload".to_vec();
    let attachment_path = alice_dir.path().join("duplicate-upload.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Duplicate Upload Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry duplicate upload attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let first_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-a".to_owned()),
        endpoint: "127.0.0.1:1".to_owned(),
    };
    let second_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-b".to_owned()),
        endpoint: "127.0.0.1:2".to_owned(),
    };
    let first_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &first_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let first_failed = alice
        .record_blob_transfer_finished(
            &first_started,
            BlobTransferStatus::Failed,
            Some("offline peer a".to_owned()),
        )
        .unwrap();
    let second_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &second_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let second_failed = alice
        .record_blob_transfer_finished(
            &second_started,
            BlobTransferStatus::Failed,
            Some("offline peer b".to_owned()),
        )
        .unwrap();
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let transport = CountingWholeBlobUploadTransport::new(attachment.blob_hash.clone());

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id.clone(),
            std::slice::from_ref(&fallback_peer),
        )
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(transport.upload_count(), 1);
    assert_eq!(
        retry.pending_attempt_ids,
        vec![
            first_failed.attempt_id.clone(),
            second_failed.attempt_id.clone()
        ]
    );
    assert_eq!(
        retry.retried_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert_eq!(
        retry.reconciled_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 3);
    let upload_attempt = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.peer_endpoint == fallback_peer.endpoint)
        .unwrap();
    assert_eq!(upload_attempt.status, BlobTransferStatus::Succeeded);
    assert_eq!(upload_attempt.blob_hash, attachment.blob_hash);
    let reconciled_attempt_ids = retry
        .blob_transfer_attempts
        .iter()
        .filter(|attempt| attempt.peer_endpoint != fallback_peer.endpoint)
        .map(|attempt| attempt.attempt_id.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        reconciled_attempt_ids,
        BTreeSet::from([first_failed.attempt_id, second_failed.attempt_id])
    );
    assert!(
        alice
            .blob_transfer_ledger()
            .unwrap()
            .entries
            .iter()
            .all(|attempt| attempt.status == BlobTransferStatus::Succeeded)
    );

    let second_retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id, &[fallback_peer])
        .await
        .unwrap();
    assert!(second_retry.pending_attempt_ids.is_empty());
    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(transport.upload_count(), 1);
}

#[tokio::test]
async fn retry_pending_blob_transfers_deduplicates_failed_duplicate_blob_attempts() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"duplicate attempts still failing".to_vec();
    let attachment_path = alice_dir.path().join("duplicate-failed-upload.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Duplicate Failed Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry duplicate failed attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let first_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-a".to_owned()),
        endpoint: "127.0.0.1:1".to_owned(),
    };
    let second_stale_peer = PeerAddress {
        peer_id: PeerId("offline-node-b".to_owned()),
        endpoint: "127.0.0.1:2".to_owned(),
    };
    let first_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &first_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let first_failed = alice
        .record_blob_transfer_finished(
            &first_started,
            BlobTransferStatus::Failed,
            Some("offline peer a".to_owned()),
        )
        .unwrap();
    let second_started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &second_stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let second_failed = alice
        .record_blob_transfer_finished(
            &second_started,
            BlobTransferStatus::Failed,
            Some("offline peer b".to_owned()),
        )
        .unwrap();
    let fallback_peer = PeerAddress {
        peer_id: PeerId("fallback-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let transport = CountingWholeBlobUploadTransport::failing(attachment.blob_hash.clone());

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id,
            std::slice::from_ref(&fallback_peer),
        )
        .await
        .unwrap();

    assert_eq!(transport.fetch_count(), 1);
    assert_eq!(transport.upload_count(), 1);
    assert_eq!(
        retry.pending_attempt_ids,
        vec![first_failed.attempt_id, second_failed.attempt_id]
    );
    assert!(retry.retried_blob_hashes.is_empty());
    assert!(retry.reconciled_blob_hashes.is_empty());
    assert_eq!(retry.peer_errors.len(), 1);
    assert!(retry.peer_errors[0].suspect_protocol_error);
    assert_eq!(retry.blob_transfer_attempts.len(), 1);
    assert_eq!(
        retry.blob_transfer_attempts[0].peer_endpoint,
        fallback_peer.endpoint
    );
    assert_eq!(
        retry.blob_transfer_attempts[0].status,
        BlobTransferStatus::Failed
    );

    let ledger = alice.blob_transfer_ledger().unwrap();
    assert_eq!(
        ledger
            .entries
            .iter()
            .filter(|attempt| attempt.blob_hash == attachment.blob_hash
                && attempt.status == BlobTransferStatus::Failed)
            .count(),
        3
    );
}

#[tokio::test]
async fn retry_pending_blob_transfers_uploads_missing_chunks_to_fallback_peer() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let large_attachment = vec![11; DIRECT_WHOLE_BLOB_SYNC_LIMIT + 1024];
    let attachment_path = alice_dir.path().join("retry-large.bin");
    fs::write(&attachment_path, &large_attachment).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Retry Blob Transfers", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry pending large attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let descriptor = describe_blob(&ciphertext, DIRECT_BLOB_CHUNK_SIZE);

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_path = node_dir.path().join("blobs");
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    node_blob_store.put_manifest(&descriptor).unwrap();
    node_blob_store
        .put_chunk_with_hash(
            &descriptor.chunk_hashes[0],
            &ciphertext[..descriptor.chunk_size],
        )
        .unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let stale_peer = PeerAddress {
        peer_id: PeerId("offline-node".to_owned()),
        endpoint: "127.0.0.1:1".to_owned(),
    };
    let stale_attempt = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &stale_peer,
            &attachment.blob_hash,
            BlobTransferMode::ChunkedBlob,
            ciphertext.len() as u64,
            Some(DIRECT_BLOB_CHUNK_SIZE as u64),
            descriptor.chunk_hashes.clone(),
            descriptor.chunk_hashes[1..].to_vec(),
            vec![descriptor.chunk_hashes[0].clone()],
        )
        .unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id.clone(),
            std::slice::from_ref(&peer),
        )
        .await
        .unwrap();

    assert_eq!(
        retry.pending_attempt_ids,
        vec![stale_attempt.attempt_id.clone()]
    );
    assert_eq!(
        retry.retried_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert_eq!(
        retry.reconciled_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(retry.missing_blob_hashes.is_empty());
    assert!(retry.skipped_blob_hashes.is_empty());
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 2);
    let retried = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.peer_endpoint == peer.endpoint)
        .unwrap();
    assert_eq!(retried.status, BlobTransferStatus::Succeeded);
    assert_eq!(retried.peer_endpoint, peer.endpoint);
    assert_eq!(retried.attempt_count, 1);
    assert_eq!(retried.blob_hash, attachment.blob_hash);
    assert_eq!(retried.chunk_count, descriptor.chunk_hashes.len());
    assert_eq!(retried.remote_available_chunk_count, 1);
    assert_eq!(
        retried.remote_available_chunk_hashes,
        vec![descriptor.chunk_hashes[0].clone()]
    );
    assert_eq!(
        retried.planned_chunk_count,
        descriptor.chunk_hashes.len() - 1
    );
    assert_eq!(
        retried.planned_chunk_hashes,
        descriptor.chunk_hashes[1..].to_vec()
    );
    let reconciled_stale = retry
        .blob_transfer_attempts
        .iter()
        .find(|attempt| attempt.attempt_id == stale_attempt.attempt_id)
        .unwrap();
    assert_eq!(reconciled_stale.status, BlobTransferStatus::Succeeded);
    assert!(reconciled_stale.error.is_none());
    assert!(reconciled_stale.finished_at_unix_ms.is_some());
    let replica_blobs = BlobStore::open(&node_blob_path).unwrap();
    assert!(
        replica_blobs
            .availability(&attachment.blob_hash)
            .unwrap()
            .unwrap()
            .is_complete()
    );
    let ledger = alice.blob_transfer_ledger().unwrap();
    assert_eq!(ledger.entries.len(), 2);
    assert_eq!(ledger.entries[0].attempt_id, stale_attempt.attempt_id);
    assert_eq!(ledger.entries[0].status, BlobTransferStatus::Succeeded);
    assert_eq!(ledger.entries[1].attempt_id, retried.attempt_id);
    assert_eq!(ledger.entries[1].status, BlobTransferStatus::Succeeded);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_direct_publish_skips_events_the_peer_already_has() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice.create_workspace("Delta Publish", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "publish once",
        )
        .unwrap();

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let first = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let second = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(first.published_event_ids.len(), 3);
    assert!(second.published_event_ids.is_empty());
    assert_eq!(inventory.len(), 3);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_direct_publish_skips_invalid_self_contained_signature_events() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Publish Integrity", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let mut forged_event = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        alice.identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged publish payload".to_owned(),
            attachments: Vec::new(),
        },
    );
    forged_event.parents = vec![EventId(created.channel_event_id.clone())];
    let mut forged = alice.identity.sign_event(forged_event);
    forged.signature[0] ^= 1;
    let forged_event_id = forged.event_id.clone();
    alice.store.append_event(&forged).unwrap();
    insert_corrupt_event_json(
        alice_dir.path(),
        &workspace_id,
        "evt_corrupt_direct_publish_tripwire",
    );
    assert!(
        alice
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let snapshot = alice
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(
        published.published_event_ids,
        vec![created.workspace_event_id, created.channel_event_id]
    );
    assert!(!published.published_event_ids.contains(&forged_event_id.0));
    assert_eq!(
        inventory,
        published
            .published_event_ids
            .into_iter()
            .map(EventId)
            .collect::<Vec<_>>()
    );
    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, forged_event_id.0);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}
