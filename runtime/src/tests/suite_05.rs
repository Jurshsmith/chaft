use super::*;

#[test]
fn runtime_rejects_blank_attachment_output_path_before_file_write() {
    assert_required_metadata_field_error(
        write_attachment_export_file(Path::new(""), b"bytes"),
        "attachment output path",
    );
}

#[test]
fn runtime_rejects_oversized_attachment_output_path_before_file_write() {
    assert_oversized_runtime_path_error(
        write_attachment_export_file(
            &PathBuf::from("o".repeat(RUNTIME_PATH_MAX_BYTES + 1)),
            b"bytes",
        ),
        "attachment output path",
    );
}

#[test]
fn runtime_attachment_export_ignores_invalid_signature_messages() {
    const ATTACHMENT_TEXT: &[u8] = b"forged encrypted attachment bytes";
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Invalid Attachment", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let context = runtime.workspace_write_context(&workspace_id).unwrap();
    let content_key = runtime
        .content_key_for_local_write_in_state(
            &workspace_id,
            &channel_id,
            &context.state,
            &context.events,
        )
        .unwrap();
    let forged_message_id = MessageId::new();
    let sealed_markdown = seal_message_markdown(
        content_key.key_id(),
        content_key.content_key(),
        &workspace_id,
        &channel_id,
        &forged_message_id,
        "forged encrypted attachment",
    )
    .unwrap();
    let attachments = runtime
        .seal_and_store_attachments(
            &workspace_id,
            &channel_id,
            &forged_message_id,
            &content_key,
            vec![PendingAttachment {
                display_name: "forged.txt".to_owned(),
                media_type: "text/plain".to_owned(),
                plaintext: ATTACHMENT_TEXT.to_vec(),
            }],
        )
        .unwrap();
    let forged_blob_hash = attachments[0].blob_hash.clone();
    let mut forged_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        runtime.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: forged_message_id.clone(),
            sealed_markdown,
            attachments,
        },
    );
    forged_message.parents = context.head_event_ids;
    let mut forged_message = runtime.identity.sign_event(forged_message);
    forged_message.signature[0] ^= 1;
    let forged_event_id = forged_message.event_id.clone();
    runtime.store.append_event(&forged_message).unwrap();

    let output_path = tempdir.path().join("forged-output.txt");
    let error = runtime
        .save_attachment_to_file(
            workspace_id.clone(),
            forged_message_id.clone(),
            &forged_blob_hash,
            &output_path,
        )
        .unwrap_err();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    match error {
        RuntimeError::MessageNotFound {
            workspace_id: missing_workspace_id,
            message_id: missing_message_id,
        } => {
            assert_eq!(missing_workspace_id, workspace_id);
            assert_eq!(missing_message_id, forged_message_id);
        }
        other => panic!("expected forged message to be ignored, got {other:?}"),
    }
    assert!(!output_path.exists());
    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, forged_event_id.0);
    assert!(
        !snapshot
            .timeline
            .iter()
            .any(|item| item.kind == chaft_app::TimelineItemKind::EncryptedMessage)
    );
}

#[test]
fn runtime_infers_attachment_media_type_when_not_supplied() {
    let tempdir = tempfile::tempdir().unwrap();
    let markdown_path = tempdir.path().join("readme.MD");
    let unknown_path = tempdir.path().join("payload.unknown");
    fs::write(&markdown_path, "# attachment metadata").unwrap();
    fs::write(&unknown_path, "opaque bytes").unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Attachment Media", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let inferred = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "inferred",
            &markdown_path,
            "",
        )
        .unwrap();
    let fallback = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "fallback",
            &unknown_path,
            "",
        )
        .unwrap();
    let explicit = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "explicit",
            &markdown_path,
            "application/x-chaft-test",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(
        attachment_media_type_for_message(&events, &inferred.event_id),
        "text/markdown"
    );
    assert_eq!(
        attachment_media_type_for_message(&events, &fallback.event_id),
        "application/octet-stream"
    );
    assert_eq!(
        attachment_media_type_for_message(&events, &explicit.event_id),
        "application/x-chaft-test"
    );
}

#[test]
fn runtime_marks_missing_local_attachment_blobs_in_snapshot() {
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("note.txt");
    fs::write(&attachment_path, "cached attachment").unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Blob Availability", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "see attached",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let blob_hash = attachments[0].blob_hash.clone();
    let blob_store = BlobStore::open(runtime.paths().blob_store.clone()).unwrap();
    let ciphertext = blob_store.get_bytes(&blob_hash).unwrap().unwrap();
    let available_snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let blob_path = runtime
        .paths()
        .blob_store
        .join(&blob_hash[..2])
        .join(&blob_hash);

    fs::remove_file(blob_path).unwrap();
    let missing_snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let descriptor = blob_store.put_bytes_chunked(&ciphertext, 8).unwrap();
    let chunked_snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let saved_path = tempdir.path().join("saved-from-chunks.txt");
    runtime
        .save_attachment_to_file(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            blob_hash.clone(),
            &saved_path,
        )
        .unwrap();
    let first_chunk_path = runtime
        .paths()
        .blob_store
        .join("chunks")
        .join(&descriptor.chunk_hashes[0][..2])
        .join(&descriptor.chunk_hashes[0]);

    fs::remove_file(first_chunk_path).unwrap();
    let partial_chunk_snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(sent.attachment_count, 1);
    assert_eq!(descriptor.hash, blob_hash);
    assert_eq!(
        available_snapshot.timeline[0].attachments[0].local_blob_available,
        Some(true)
    );
    assert_eq!(
        missing_snapshot.timeline[0].attachments[0].local_blob_available,
        Some(false)
    );
    assert_eq!(
        chunked_snapshot.timeline[0].attachments[0].local_blob_available,
        Some(true)
    );
    assert_eq!(fs::read_to_string(saved_path).unwrap(), "cached attachment");
    assert_eq!(
        partial_chunk_snapshot.timeline[0].attachments[0].local_blob_available,
        Some(false)
    );
}

#[test]
fn runtime_prunes_unreferenced_local_blob_cache() {
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("note.txt");
    fs::write(&attachment_path, "kept attachment").unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Blob Retention", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "see attached",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let kept_blob_hash = attachments[0].blob_hash.clone();
    let blob_store = BlobStore::open(runtime.paths().blob_store.clone()).unwrap();
    let orphan = blob_store.put_bytes(b"orphan ciphertext").unwrap();
    let stale_temp_path = runtime.paths().blob_store.join(".orphan.tmp.999999.0");
    fs::write(&stale_temp_path, b"stale temp").unwrap();
    let old_mtime = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
    fs::OpenOptions::new()
        .write(true)
        .open(&stale_temp_path)
        .unwrap()
        .set_modified(old_mtime)
        .unwrap();

    let pruned = runtime.prune_unreferenced_blobs().unwrap();

    assert_eq!(sent.attachment_count, 1);
    assert_eq!(pruned.workspace_ids, vec![workspace_id.0]);
    assert_eq!(pruned.referenced_blob_hashes, vec![kept_blob_hash.clone()]);
    assert_eq!(pruned.removed_blob_hashes, vec![orphan.hash.clone()]);
    assert_eq!(pruned.removed_temp_file_count, 1);
    assert_eq!(
        pruned.removed_temp_file_paths,
        vec![".orphan.tmp.999999.0".to_owned()]
    );
    assert!(blob_store.has_blob(&kept_blob_hash).unwrap());
    assert!(!blob_store.has_blob(&orphan.hash).unwrap());
    assert!(!stale_temp_path.exists());
}

#[test]
fn runtime_edits_encrypted_message_and_rebuilds_search() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Edits", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "original needle")
        .unwrap();
    let original = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert_eq!(original.timeline[0].event_id, sent.event_id);
    assert!(original.timeline[0].edit_event_id.is_none());

    let first_edit = runtime
        .edit_message(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            "intermediate edit",
        )
        .unwrap();
    let edited = runtime
        .edit_message(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            "edited needle",
        )
        .unwrap();
    assert_ne!(first_edit.event_id, edited.event_id);
    drop(runtime);
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let original_hits = runtime
        .search_workspace_messages(workspace_id.clone(), "original")
        .unwrap();
    let edited_hits = runtime
        .search_workspace_messages(workspace_id.clone(), "edited")
        .unwrap();
    let events_json =
        serde_json::to_string(&runtime.workspace_events(&workspace_id).unwrap()).unwrap();

    assert_eq!(edited.channel_id, created.channel_id);
    assert_eq!(edited.message_id, sent.message_id);
    assert!(edited.encrypted);
    assert_eq!(decrypted.timeline[0].event_id, sent.event_id);
    assert_eq!(
        decrypted.timeline[0].edit_event_id.as_deref(),
        Some(edited.event_id.as_str())
    );
    assert_eq!(decrypted.timeline[0].body, "edited needle");
    assert_eq!(original_hits.hits.len(), 0);
    assert_eq!(edited_hits.hits.len(), 1);
    assert_eq!(edited_hits.hits[0].body, "edited needle");
    assert_eq!(edited_hits.hits[0].event_id, sent.event_id);
    assert_eq!(edited_hits.hits[0].message_id, sent.message_id);
    assert!(!events_json.contains("original needle"));
    assert!(!events_json.contains("intermediate edit"));
    assert!(!events_json.contains("edited needle"));
}

#[test]
fn runtime_rejects_oversized_message_markdown_before_append() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Message Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let oversized = "x".repeat(MESSAGE_MARKDOWN_MAX_BYTES + 1);

    let error = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            &oversized,
        )
        .unwrap_err();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert!(matches!(
        error,
        RuntimeError::MessageMarkdownTooLarge {
            actual_bytes,
            max_bytes
        } if actual_bytes == MESSAGE_MARKDOWN_MAX_BYTES + 1
            && max_bytes == MESSAGE_MARKDOWN_MAX_BYTES
    ));
    assert_eq!(events.len(), 2);
}

#[test]
fn runtime_rejects_oversized_message_edit_without_reindexing() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Edit Limits", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(workspace_id.clone(), channel_id, "original searchable")
        .unwrap();
    let oversized = "x".repeat(MESSAGE_MARKDOWN_MAX_BYTES + 1);

    let error = runtime
        .edit_message(
            workspace_id.clone(),
            MessageId(sent.message_id.clone()),
            &oversized,
        )
        .unwrap_err();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let hits = runtime
        .search_workspace_messages(workspace_id.clone(), "original")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert!(matches!(
        error,
        RuntimeError::MessageMarkdownTooLarge {
            actual_bytes,
            max_bytes
        } if actual_bytes == MESSAGE_MARKDOWN_MAX_BYTES + 1
            && max_bytes == MESSAGE_MARKDOWN_MAX_BYTES
    ));
    assert_eq!(snapshot.timeline[0].body, "original searchable");
    assert_eq!(hits.hits.len(), 1);
    assert_eq!(hits.hits[0].message_id, sent.message_id);
    assert_eq!(events.len(), 3);
}

#[test]
fn runtime_deletes_message_and_removes_it_from_search() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Deletes", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "deleted needle",
        )
        .unwrap();
    let kept = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "deleted needle kept",
        )
        .unwrap();

    let deleted = runtime
        .delete_message(workspace_id.clone(), MessageId(sent.message_id.clone()))
        .unwrap();
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let hits = runtime
        .search_workspace_messages(workspace_id.clone(), "deleted")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(deleted.channel_id, created.channel_id);
    assert_eq!(deleted.message_id, sent.message_id);
    assert_eq!(decrypted.timeline[0].body, "Message deleted");
    assert!(decrypted.timeline[0].deleted);
    assert_eq!(hits.hits.len(), 1);
    assert_eq!(hits.hits[0].message_id, kept.message_id);
    assert_eq!(events.len(), 5);
}

#[test]
fn runtime_marks_channel_read_idempotently() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Read Markers", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "read marker target",
        )
        .unwrap();

    let first = runtime
        .mark_channel_read(workspace_id.clone(), channel_id.clone())
        .unwrap();
    let second = runtime
        .mark_channel_read(workspace_id.clone(), channel_id.clone())
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();

    assert_eq!(first.channel_id, created.channel_id);
    assert_eq!(first.read_through_event_id, sent.event_id);
    assert!(first.marker_event_id.is_some());
    assert!(!first.already_read);
    assert_eq!(second.marker_event_id, None);
    assert!(second.already_read);
    assert_eq!(events.len(), 4);
}

#[test]
fn runtime_indexes_sent_messages_in_private_search_database() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Searchable", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .update_device_profile(workspace_id.clone(), "Mira")
        .unwrap();
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "needle lives only in the local search index",
        )
        .unwrap();

    let hits = runtime
        .search_workspace_messages(workspace_id.clone(), "needle")
        .unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let sent_event_physical_ms = events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap()
        .event
        .timestamp
        .physical_ms;
    let events_json = serde_json::to_string(&events).unwrap();
    let device_id = runtime.device_id().0.clone();
    drop(runtime);

    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    let reopened_hits = reopened
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(hits.hits.len(), 1);
    assert_eq!(
        hits.hits[0].body,
        "needle lives only in the local search index"
    );
    assert_eq!(hits.hits[0].author_device_id, device_id);
    assert_eq!(hits.hits[0].author_display_name.as_deref(), Some("Mira"));
    assert_eq!(hits.hits[0].channel_name, "general");
    assert_eq!(hits.hits[0].physical_ms, sent_event_physical_ms);
    assert_eq!(reopened_hits.hits.len(), 1);
    assert_eq!(reopened_hits.hits[0].channel_name, "general");
    assert_eq!(
        reopened_hits.hits[0].author_device_id,
        hits.hits[0].author_device_id
    );
    assert_eq!(
        reopened_hits.hits[0].author_display_name.as_deref(),
        Some("Mira")
    );
    assert_eq!(reopened_hits.hits[0].physical_ms, sent_event_physical_ms);
    assert!(!events_json.contains("needle lives only in the local search index"));
    assert!(tempdir.path().join("search.db").exists());
}

#[test]
fn runtime_search_skips_termless_queries_without_opening_index() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Empty Query", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let search_path = tempdir.path().join("search.db");
    assert!(!search_path.exists());

    let search = runtime
        .search_workspace_messages(workspace_id.clone(), " \t!!! --- ")
        .unwrap();

    assert_eq!(search.workspace_id, workspace_id.0);
    assert_eq!(search.query, "!!! ---");
    assert!(search.hits.is_empty());
    assert!(!search_path.exists());
}

#[test]
fn runtime_search_rejects_oversized_query_before_opening_index_or_history() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Query Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let search_path = tempdir.path().join("search.db");
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_oversized_search_tripwire",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );
    assert!(!search_path.exists());
    let oversized_query = "!".repeat(SEARCH_QUERY_MAX_BYTES + 1);

    let error = runtime
        .search_workspace_messages(workspace_id, oversized_query)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::SearchQueryTooLarge {
            actual_bytes,
            max_bytes
        } if actual_bytes == SEARCH_QUERY_MAX_BYTES + 1
            && max_bytes == SEARCH_QUERY_MAX_BYTES
    ));
    assert!(!search_path.exists());
}

#[test]
fn runtime_search_skips_history_materialization_when_index_has_no_hits() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search No Raw Hits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    insert_corrupt_event_json(tempdir.path(), &workspace_id, "evt_corrupt_no_hit_tripwire");
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let search = runtime
        .search_workspace_messages(workspace_id.clone(), "definitelyabsent")
        .unwrap();

    assert_eq!(search.workspace_id, workspace_id.0);
    assert_eq!(search.query, "definitelyabsent");
    assert!(search.hits.is_empty());
    assert!(tempdir.path().join("search.db").exists());
}

#[test]
fn runtime_search_skips_history_materialization_when_raw_hits_are_stale() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Stale Raw Hits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let index = runtime.open_search_index().unwrap();
    index
        .index_message(
            &workspace_id,
            &ChannelId(created.channel_id),
            &MessageId("msg_stale_only".to_owned()),
            &EventId("evt_stale_only".to_owned()),
            1_000,
            "staleonly raw hit",
        )
        .unwrap();
    index.mark_workspace_indexed(&workspace_id).unwrap();
    drop(index);
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_stale_hit_tripwire",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let search = runtime
        .search_workspace_messages(workspace_id.clone(), "staleonly")
        .unwrap();

    assert_eq!(search.workspace_id, workspace_id.0);
    assert_eq!(search.query, "staleonly");
    assert!(search.hits.is_empty());
}

#[test]
fn runtime_search_returns_newest_hits_first() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Search Order", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "needle older result",
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    runtime
        .send_message(workspace_id.clone(), channel_id, "needle newer result")
        .unwrap();

    let search = runtime
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(search.hits.len(), 2);
    assert_eq!(search.hits[0].body, "needle newer result");
    assert_eq!(search.hits[1].body, "needle older result");
    assert!(search.hits[0].physical_ms > search.hits[1].physical_ms);
}

#[test]
fn runtime_search_limit_is_applied_after_stale_rows_are_filtered() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Stale Rows", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    runtime
        .reindex_workspace_search(workspace_id.clone())
        .unwrap();
    let index = runtime.open_search_index().unwrap();
    for index_value in 0..60 {
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId(format!("msg_stale_{index_value:03}")),
                &EventId(format!("evt_stale_{index_value:03}")),
                i64::from(index_value),
                "needle stale row",
            )
            .unwrap();
    }
    index.mark_workspace_indexed(&workspace_id).unwrap();
    drop(index);
    runtime
        .send_message(workspace_id.clone(), channel_id, "needle visible result")
        .unwrap();

    let search = runtime
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "needle visible result");
}

#[test]
fn runtime_search_caps_visible_hits_and_preserves_bounded_counts() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Visible Cap", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    for index in 0..(LOCAL_SEARCH_VISIBLE_HIT_LIMIT + 5) {
        runtime
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("needle visible result {index:03}"),
            )
            .unwrap();
    }

    let search = runtime
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(search.item_count, LOCAL_SEARCH_VISIBLE_HIT_LIMIT);
    assert_eq!(search.hits.len(), LOCAL_SEARCH_VISIBLE_HIT_LIMIT);
    assert_eq!(search.hit_count, LOCAL_SEARCH_VISIBLE_HIT_LIMIT + 5);
    assert_eq!(
        search.raw_candidate_count,
        LOCAL_SEARCH_VISIBLE_HIT_LIMIT + 5
    );
    assert_eq!(search.raw_candidate_limit, LOCAL_SEARCH_RAW_HIT_LIMIT);
    assert_eq!(search.visible_hit_limit, LOCAL_SEARCH_VISIBLE_HIT_LIMIT);
    assert!(!search.has_more_hits);
}

#[test]
fn runtime_search_returns_bounded_body_snippets_with_length_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Body Preview", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let long_prefix = (0..120)
        .map(|index| format!("prefix{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let long_suffix = (0..120)
        .map(|index| format!("suffix{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let body = format!("{long_prefix} needle-search-context {long_suffix}");

    runtime
        .send_message(workspace_id.clone(), channel_id, &body)
        .unwrap();

    let search = runtime
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(search.hits.len(), 1);
    assert!(search.hits[0].body.contains("needle-search-context"));
    assert!(search.hits[0].body.len() < body.len());
    assert_eq!(search.hits[0].body_char_count, body.chars().count());
    assert!(search.hits[0].body_truncated);
}

#[test]
fn runtime_search_ignores_invalid_self_contained_signature_events() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Integrity", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let message_id = MessageId::new();
    let mut forged_event = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        runtime.identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "forged searchable needle".to_owned(),
            attachments: Vec::new(),
        },
    );
    forged_event.parents = vec![EventId(created.channel_event_id)];
    let mut forged = runtime.identity.sign_event(forged_event);
    forged.signature[0] ^= 1;
    let forged_event_id = forged.event_id.clone();
    runtime.store.append_event(&forged).unwrap();
    let index = runtime.open_search_index().unwrap();
    index
        .index_message(
            &workspace_id,
            &channel_id,
            &message_id,
            &forged_event_id,
            forged.event.timestamp.physical_ms,
            "forged searchable needle",
        )
        .unwrap();
    index.mark_workspace_indexed(&workspace_id).unwrap();
    drop(index);

    let stale_hits = runtime
        .search_workspace_messages(workspace_id.clone(), "forged")
        .unwrap();
    let indexed = runtime
        .reindex_workspace_search(workspace_id.clone())
        .unwrap();
    let reindexed_hits = runtime
        .search_workspace_messages(workspace_id.clone(), "forged")
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert!(stale_hits.hits.is_empty());
    assert_eq!(indexed.indexed_message_count, 0);
    assert!(reindexed_hits.hits.is_empty());
    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, forged_event_id.0);
    assert_eq!(
        snapshot.timeline[0].body,
        "Chaft could not verify this message. Ask an admin before trusting it."
    );
}

#[test]
fn runtime_search_raw_limit_prefers_newest_indexed_rows() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Search Raw Ordering", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    runtime
        .reindex_workspace_search(workspace_id.clone())
        .unwrap();
    let index = runtime.open_search_index().unwrap();
    for index_value in 0..LOCAL_SEARCH_RAW_HIT_LIMIT {
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId(format!("msg_stale_{index_value:03}")),
                &EventId(format!("evt_stale_{index_value:03}")),
                i64::from(index_value as u32),
                "needle stale row",
            )
            .unwrap();
    }
    index.mark_workspace_indexed(&workspace_id).unwrap();
    drop(index);
    let first_visible = runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "needle visible older",
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    let second_visible = runtime
        .send_message(workspace_id.clone(), channel_id, "needle visible newer")
        .unwrap();

    let search = runtime
        .search_workspace_messages(workspace_id, "needle")
        .unwrap();

    assert_eq!(search.hits.len(), 2);
    assert_eq!(search.item_count, 2);
    assert_eq!(search.hit_count, 2);
    assert_eq!(search.raw_candidate_count, LOCAL_SEARCH_RAW_HIT_LIMIT);
    assert!(search.has_more_hits);
    assert_eq!(search.hits[0].event_id, second_visible.event_id);
    assert_eq!(search.hits[0].body, "needle visible newer");
    assert_eq!(search.hits[1].event_id, first_visible.event_id);
    assert_eq!(search.hits[1].body, "needle visible older");
}

#[test]
fn runtime_reuses_workspace_key_for_messages_after_restart() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "first encrypted body",
        )
        .unwrap();
    drop(runtime);

    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    reopened
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "second encrypted body",
        )
        .unwrap();

    let workspace_key = WorkspaceKey::load(&reopened.workspace_key_path(&workspace_id)).unwrap();
    let events = reopened.workspace_events(&workspace_id).unwrap();
    let encrypted_messages = events
        .iter()
        .filter_map(|event| match &event.event.body {
            EventBody::MessageCreatedEncrypted {
                message_id,
                sealed_markdown,
                ..
            } => Some((message_id, sealed_markdown)),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(encrypted_messages.len(), 2);
    for (_message_id, sealed_markdown) in &encrypted_messages {
        assert_eq!(sealed_markdown.mode, PayloadEncryption::Aes256GcmSiv);
        assert_eq!(sealed_markdown.key_id, workspace_key.key_id());
    }

    let first_plaintext = open_message_markdown(
        workspace_key.content_key(),
        encrypted_messages[0].1,
        &workspace_id,
        &channel_id,
        encrypted_messages[0].0,
    )
    .unwrap();
    let second_plaintext = open_message_markdown(
        workspace_key.content_key(),
        encrypted_messages[1].1,
        &workspace_id,
        &channel_id,
        encrypted_messages[1].0,
    )
    .unwrap();

    assert_eq!(first_plaintext, "first encrypted body");
    assert_eq!(second_plaintext, "second encrypted body");
}

#[test]
fn runtime_rotates_workspace_key_and_keeps_prior_ciphertext_readable() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Rotating Keys", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    let first = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "before rotation")
        .unwrap();
    let rotated = runtime.rotate_workspace_key(workspace_id.clone()).unwrap();
    let second = runtime
        .send_message(workspace_id.clone(), channel_id.clone(), "after rotation")
        .unwrap();

    let workspace_key = WorkspaceKey::load(&runtime.workspace_key_path(&workspace_id)).unwrap();
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let rotation_event = events
        .iter()
        .find(|event| event.event_id.0 == rotated.event_id)
        .unwrap();
    let encrypted_messages = events
        .iter()
        .filter_map(|event| match &event.event.body {
            EventBody::MessageCreatedEncrypted {
                message_id,
                sealed_markdown,
                ..
            } => Some((event.event_id.0.as_str(), message_id, sealed_markdown)),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(rotated.epoch, 2);
    assert_eq!(rotated.previous_key_id, encrypted_messages[0].2.key_id);
    assert_eq!(rotated.key_id, workspace_key.key_id());
    assert_eq!(encrypted_messages[1].2.key_id, rotated.key_id);
    assert!(matches!(
        &rotation_event.event.body,
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            epoch: 2,
            key_id,
            previous_key_id,
            algorithm,
        } if key_id == &rotated.key_id
            && previous_key_id.as_deref() == Some(rotated.previous_key_id.as_str())
            && algorithm == CONTENT_KEY_ALGORITHM_AES_256_GCM_SIV
    ));

    let first_key = workspace_key
        .resolve_content_key(&encrypted_messages[0].2.key_id)
        .unwrap();
    let second_key = workspace_key
        .resolve_content_key(&encrypted_messages[1].2.key_id)
        .unwrap();
    let first_opened = open_message_markdown(
        first_key.content_key(),
        encrypted_messages[0].2,
        &workspace_id,
        &channel_id,
        encrypted_messages[0].1,
    )
    .unwrap();
    let second_opened = open_message_markdown(
        second_key.content_key(),
        encrypted_messages[1].2,
        &workspace_id,
        &channel_id,
        encrypted_messages[1].1,
    )
    .unwrap();
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(encrypted_messages[0].0, first.event_id);
    assert_eq!(encrypted_messages[1].0, second.event_id);
    assert_eq!(first_opened, "before rotation");
    assert_eq!(second_opened, "after rotation");
    assert_eq!(decrypted.timeline[0].body, "before rotation");
    assert_eq!(decrypted.timeline[1].body, "after rotation");
}

#[test]
fn exported_rotated_workspace_key_includes_history_for_imported_devices() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Shared Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "first shared epoch",
        )
        .unwrap();
    alice.rotate_workspace_key(workspace_id.clone()).unwrap();
    alice
        .send_message(workspace_id.clone(), channel_id, "second shared epoch")
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }

    assert_eq!(
        exported_key.schema_version,
        CONTENT_KEY_EXPORT_SCHEMA_VERSION
    );
    assert_eq!(exported_key.epoch, 2);
    assert_eq!(exported_key.previous_keys.len(), 1);
    assert!(
        bob.decrypted_workspace_snapshot(workspace_id.clone())
            .is_err()
    );

    bob.import_workspace_key(exported_key).unwrap();
    let decrypted = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(decrypted.timeline.len(), 2);
    assert_eq!(decrypted.timeline[0].body, "first shared epoch");
    assert_eq!(decrypted.timeline[1].body, "second shared epoch");
}

#[test]
fn workspace_recovery_bundle_imports_keys_but_not_device_authorization() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Recovery", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id);
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id);

    alice
        .send_message(
            workspace_id.clone(),
            public_channel_id.clone(),
            "recover public note",
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "recover private note",
        )
        .unwrap();
    let bundle = alice
        .export_workspace_recovery_bundle(workspace_id.clone(), "correct horse battery staple")
        .unwrap();
    assert_eq!(bundle.kdf.name, RECOVERY_BUNDLE_KDF_ARGON2ID);
    assert_eq!(
        bundle.kdf.memory_cost_kib,
        RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB
    );
    assert_eq!(bundle.kdf.time_cost, RECOVERY_BUNDLE_ARGON2_TIME_COST);
    assert_eq!(bundle.kdf.parallelism, RECOVERY_BUNDLE_ARGON2_PARALLELISM);
    assert_eq!(bundle.kdf.output_len, RECOVERY_BUNDLE_KDF_OUTPUT_LEN);
    let exporter_device_id = bundle.exporter_device_id.clone();

    let events_before_authorization = alice.workspace_events(&workspace_id).unwrap();
    let event_count_before_authorization = events_before_authorization.len();
    for event in events_before_authorization {
        bob.store.append_event(&event).unwrap();
    }
    assert!(
        bob.decrypted_workspace_snapshot(workspace_id.clone())
            .is_err()
    );

    let imported = bob
        .import_workspace_recovery_bundle(bundle, "correct horse battery staple")
        .unwrap();
    let decrypted_before_authorization = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert!(decrypted_before_authorization.channels.is_empty());
    assert!(decrypted_before_authorization.timeline.is_empty());
    let unauthorized_send = bob
        .send_message(
            workspace_id.clone(),
            public_channel_id,
            "the key kit does not authorize this device",
        )
        .unwrap_err();
    assert!(
        unauthorized_send
            .to_string()
            .contains("not a workspace member")
    );
    assert_eq!(
        bob.workspace_events(&workspace_id).unwrap().len(),
        event_count_before_authorization
    );
    assert_ne!(imported.importer_device_id, exporter_device_id);
    assert_eq!(imported.importer_device_id, bob.device_id().0);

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
    for event in alice
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .skip(event_count_before_authorization)
    {
        bob.store.append_event(&event).unwrap();
    }
    let decrypted = bob.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(imported.imported_channel_count, 1);
    assert_eq!(imported.imported_channel_ids, vec![private_channel_id.0]);
    assert!(
        decrypted
            .timeline
            .iter()
            .any(|item| item.body == "recover public note")
    );
    assert!(
        decrypted
            .timeline
            .iter()
            .any(|item| item.body == "recover private note")
    );
}
