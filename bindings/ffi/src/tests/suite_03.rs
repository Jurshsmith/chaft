use super::*;

#[test]
fn decrypted_snapshot_from_runtime_reads_local_workspace_key() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Runtime", "general")
        .unwrap();
    runtime
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id),
            "ffi local plaintext",
        )
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["name"], "Chaft FFI Runtime");
    assert_eq!(value["value"]["timeline"][0]["body"], "ffi local plaintext");
    assert_eq!(value["value"]["timeline"][0]["encrypted"], true);
}

#[test]
fn runtime_action_ffi_lists_bounded_workspace_summary_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let first = runtime
        .create_workspace("First Workspace", "general")
        .unwrap();
    let second = runtime.create_workspace("Second Workspace", "ops").unwrap();
    let third = runtime
        .create_workspace("Third Workspace", "design")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            1,
            1,
        ))
    };
    let page = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(page["ok"], true);
    assert_eq!(page["value"]["startIndex"], 1);
    assert_eq!(page["value"]["itemCount"], 1);
    assert_eq!(page["value"]["totalCount"], 3);
    assert_eq!(page["value"]["hasMoreBefore"], true);
    assert_eq!(page["value"]["hasMoreAfter"], true);
    assert_eq!(page["value"]["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(
        page["value"]["workspaces"][0]["workspaceId"],
        second.workspace_id
    );
    assert_eq!(page["value"]["workspaces"][0]["name"], "Second Workspace");

    let tail_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            3,
            4,
        ))
    };
    let tail = serde_json::from_str::<Value>(&tail_json).unwrap();
    assert_eq!(tail["ok"], true);
    assert_eq!(tail["value"]["startIndex"], 3);
    assert_eq!(tail["value"]["itemCount"], 0);
    assert_eq!(tail["value"]["totalCount"], 3);
    assert_eq!(tail["value"]["hasMoreBefore"], true);
    assert_eq!(tail["value"]["hasMoreAfter"], false);
    assert!(tail["value"]["workspaces"].as_array().unwrap().is_empty());
    assert_ne!(first.workspace_id, third.workspace_id);
}

#[test]
fn runtime_action_ffi_legacy_workspace_list_returns_bounded_first_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let workspace_count = MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS + 2;
    let mut workspace_ids = Vec::new();
    for index in 0..workspace_count {
        let created = runtime
            .create_workspace(format!("Legacy Summary {index:03}"), "general")
            .unwrap();
        workspace_ids.push(created.workspace_id);
    }
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let legacy_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspaces_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let legacy = serde_json::from_str::<Value>(&legacy_json).unwrap();

    assert_eq!(legacy["ok"], true);
    let summaries = legacy["value"].as_array().unwrap();
    assert_eq!(summaries.len(), MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS);
    assert_eq!(summaries[0]["workspaceId"], workspace_ids[0]);
    assert_eq!(
        summaries
            .last()
            .and_then(|summary| summary["workspaceId"].as_str())
            .unwrap(),
        workspace_ids[MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS - 1]
    );

    let tail_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS,
            4,
        ))
    };
    let tail = serde_json::from_str::<Value>(&tail_json).unwrap();

    assert_eq!(tail["ok"], true);
    assert_eq!(
        tail["value"]["startIndex"],
        MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS
    );
    assert_eq!(tail["value"]["itemCount"], 2);
    assert_eq!(tail["value"]["totalCount"], workspace_count);
    assert_eq!(tail["value"]["hasMoreBefore"], true);
    assert_eq!(tail["value"]["hasMoreAfter"], false);
    assert_eq!(tail["value"]["workspaces"].as_array().unwrap().len(), 2);
    assert_eq!(
        tail["value"]["workspaces"][0]["workspaceId"],
        workspace_ids[MAX_RESULT_WORKSPACE_SUMMARY_SAMPLE_ROWS]
    );
}

#[test]
fn runtime_action_ffi_lists_bounded_workspace_member_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Member Page", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_admin".to_owned()),
            WorkspaceRole::Admin,
        )
        .unwrap();
    runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_a".to_owned()),
            WorkspaceRole::Member,
        )
        .unwrap();
    runtime
        .invite_member(
            workspace_id,
            DeviceId("dev_b".to_owned()),
            WorkspaceRole::Member,
        )
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_member_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            1,
            2,
        ))
    };
    let page = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(page["ok"], true);
    assert_eq!(page["value"]["startIndex"], 1);
    assert_eq!(page["value"]["itemCount"], 2);
    assert_eq!(page["value"]["totalCount"], 4);
    assert_eq!(page["value"]["hasMoreBefore"], true);
    assert_eq!(page["value"]["hasMoreAfter"], true);
    assert_eq!(page["value"]["members"].as_array().unwrap().len(), 2);
    assert_eq!(page["value"]["members"][0]["deviceId"], "dev_admin");
    assert_eq!(page["value"]["members"][1]["deviceId"], "dev_a");

    let tail_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_member_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            10,
            2,
        ))
    };
    let tail = serde_json::from_str::<Value>(&tail_json).unwrap();
    assert_eq!(tail["ok"], true);
    assert_eq!(tail["value"]["startIndex"], 4);
    assert_eq!(tail["value"]["itemCount"], 0);
    assert_eq!(tail["value"]["totalCount"], 4);
    assert_eq!(tail["value"]["hasMoreBefore"], true);
    assert_eq!(tail["value"]["hasMoreAfter"], false);
    assert!(tail["value"]["members"].as_array().unwrap().is_empty());
}

#[test]
fn runtime_action_ffi_lists_bounded_workspace_channel_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Channel Page", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .create_channel(workspace_id.clone(), "alpha", false)
        .unwrap();
    let beta = runtime
        .create_channel(workspace_id.clone(), "beta", false)
        .unwrap();
    let gamma = runtime
        .create_channel(workspace_id.clone(), "gamma", false)
        .unwrap();
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(beta.channel_id.clone()),
            "beta latest",
        )
        .unwrap();
    runtime
        .edit_message(workspace_id, MessageId(sent.message_id), "beta edited")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_channel_page_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            0,
            2,
        ))
    };
    let page = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(page["ok"], true);
    assert_eq!(page["value"]["startIndex"], 0);
    assert_eq!(page["value"]["itemCount"], 2);
    assert_eq!(page["value"]["totalCount"], 4);
    assert_eq!(page["value"]["hasMoreBefore"], false);
    assert_eq!(page["value"]["hasMoreAfter"], true);
    assert_eq!(page["value"]["channels"].as_array().unwrap().len(), 2);
    assert_eq!(page["value"]["channels"][0]["channelId"], beta.channel_id);
    assert_eq!(
        page["value"]["channels"][0]["latestActivity"]["preview"],
        "Edited: beta edited"
    );
    assert_eq!(page["value"]["channels"][1]["name"], "alpha");

    let gamma_id = CString::new(gamma.channel_id.clone()).unwrap();
    let containing_json = unsafe {
        take_ffi_string(
            chaft_runtime_list_workspace_channel_page_containing_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                gamma_id.as_ptr(),
                2,
            ),
        )
    };
    let containing = serde_json::from_str::<Value>(&containing_json).unwrap();
    assert_eq!(containing["ok"], true);
    assert_eq!(containing["value"]["startIndex"], 2);
    assert_eq!(containing["value"]["itemCount"], 2);
    assert_eq!(containing["value"]["totalCount"], 4);
    assert_eq!(containing["value"]["hasMoreBefore"], true);
    assert_eq!(containing["value"]["hasMoreAfter"], false);
    assert_eq!(
        containing["value"]["channels"][0]["channelId"],
        gamma.channel_id
    );

    let query = CString::new("gam").unwrap();
    let search_json = unsafe {
        take_ffi_string(chaft_runtime_search_workspace_channels_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            query.as_ptr(),
            2,
        ))
    };
    let search = serde_json::from_str::<Value>(&search_json).unwrap();
    assert_eq!(search["ok"], true);
    assert_eq!(search["value"]["query"], "gam");
    assert_eq!(search["value"]["itemCount"], 1);
    assert_eq!(search["value"]["totalCount"], 1);
    assert_eq!(
        search["value"]["channels"][0]["channelId"],
        gamma.channel_id
    );
    assert_eq!(search["value"]["channels"][0]["name"], "gamma");
}

#[test]
fn runtime_direct_message_ffi_creates_one_personal_channel_for_local_device() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Personal Chat").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    let workspace_id = CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let device_id = CString::new(runtime.device_id().0.as_str()).unwrap();
    drop(runtime);
    let display_name = CString::new("You").unwrap();

    let create_personal_channel = || unsafe {
        take_ffi_string(chaft_runtime_create_direct_message_channel_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            display_name.as_ptr(),
            device_id.as_ptr(),
        ))
    };
    let first = serde_json::from_str::<Value>(&create_personal_channel()).unwrap();
    let second = serde_json::from_str::<Value>(&create_personal_channel()).unwrap();

    assert_eq!(first["ok"], true);
    assert_eq!(second["ok"], true);
    assert_eq!(second["value"]["channelId"], first["value"]["channelId"]);
    assert_eq!(second["value"]["eventId"], first["value"]["eventId"]);

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    let channels = snapshot["value"]["channels"].as_array().unwrap();
    assert_eq!(
        channels
            .iter()
            .filter(|channel| channel["name"] == "dm-you")
            .count(),
        1
    );
}

#[test]
fn runtime_action_ffi_write_paths_skip_corrupt_local_event_json() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Corrupt Writes").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();
    let channel_id = created["value"]["channelId"].as_str().unwrap();
    insert_corrupt_event_json(
        tempdir.path(),
        workspace_id,
        "evt_corrupt_ffi_write_context_tripwire",
    );
    let strict_store = EventStore::open(tempdir.path().join("events.db")).unwrap();
    assert!(
        strict_store
            .list_events_for_workspace(workspace_id)
            .is_err()
    );
    drop(strict_store);

    let workspace_id_c = CString::new(workspace_id).unwrap();
    let channel_id_c = CString::new(channel_id).unwrap();
    let display_name = CString::new("FFI Writer").unwrap();
    let profile_json = unsafe {
        take_ffi_string(chaft_runtime_update_device_profile_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            display_name.as_ptr(),
        ))
    };
    let profile = serde_json::from_str::<Value>(&profile_json).unwrap();
    assert_eq!(profile["ok"], true);
    assert_eq!(profile["value"]["displayName"], "FFI Writer");

    let channel_name = CString::new("after-corrupt").unwrap();
    let channel_json = unsafe {
        take_ffi_string(chaft_runtime_create_channel_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_name.as_ptr(),
            false,
        ))
    };
    let channel = serde_json::from_str::<Value>(&channel_json).unwrap();
    assert_eq!(channel["ok"], true);
    assert_eq!(channel["value"]["workspaceId"], workspace_id);

    let text = CString::new("ffi message after corrupt row").unwrap();
    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            text.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();
    assert_eq!(sent["ok"], true);
    assert_eq!(sent["value"]["encrypted"], true);

    let rotated_json = unsafe {
        take_ffi_string(chaft_runtime_rotate_workspace_key_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let rotated = serde_json::from_str::<Value>(&rotated_json).unwrap();
    assert_eq!(rotated["ok"], true);
    assert_eq!(rotated["value"]["workspaceId"], workspace_id);

    let reindexed_json = unsafe {
        take_ffi_string(chaft_runtime_reindex_workspace_search_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let reindexed = serde_json::from_str::<Value>(&reindexed_json).unwrap();
    assert_eq!(reindexed["ok"], true);
    assert_eq!(reindexed["value"]["indexedMessageCount"], 1);

    let query = CString::new("corrupt row").unwrap();
    let search_json = unsafe {
        take_ffi_string(chaft_runtime_search_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            query.as_ptr(),
        ))
    };
    let search = serde_json::from_str::<Value>(&search_json).unwrap();
    assert_eq!(search["ok"], true);
    assert_eq!(search["value"]["hits"].as_array().unwrap().len(), 1);
    assert_eq!(
        search["value"]["hits"][0]["messageId"],
        sent["value"]["messageId"]
    );

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    assert!(
        snapshot["value"]["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["messageId"] == sent["value"]["messageId"]
                && item["body"] == "ffi message after corrupt row")
    );
}

#[test]
fn runtime_workspace_storage_health_ffi_reports_corrupt_rows() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Storage Health").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();
    insert_corrupt_event_json(
        tempdir.path(),
        workspace_id,
        "evt_corrupt_ffi_storage_health_tripwire",
    );
    let workspace_id = CString::new(workspace_id).unwrap();

    let health_json = unsafe {
        take_ffi_string(chaft_runtime_workspace_storage_health_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let health = serde_json::from_str::<Value>(&health_json).unwrap();

    assert_eq!(health["ok"], true);
    assert_eq!(health["value"]["totalEventCount"], 3);
    assert_eq!(health["value"]["parseableEventCount"], 2);
    assert_eq!(health["value"]["corruptEventCount"], 1);
    assert_eq!(health["value"]["signatureValidMetadataCount"], 3);
    assert_eq!(health["value"]["servableEventCount"], 2);
    assert_eq!(health["value"]["poisonedServableMetadataCount"], 1);
    assert_eq!(health["value"]["promotableServableMetadataCount"], 0);
    assert_eq!(health["value"]["nonServableParseableEventCount"], 0);

    let repair_json = unsafe {
        take_ffi_string(chaft_runtime_repair_workspace_storage_metadata_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let repair = serde_json::from_str::<Value>(&repair_json).unwrap();
    assert_eq!(repair["ok"], true);
    assert_eq!(repair["value"]["totalEventCount"], 3);
    assert_eq!(repair["value"]["repairedMetadataCount"], 1);
    assert_eq!(repair["value"]["clearedUnservableMetadataCount"], 1);
    assert_eq!(repair["value"]["signatureValidMetadataBeforeCount"], 3);
    assert_eq!(repair["value"]["signatureValidMetadataAfterCount"], 2);

    let repaired_health_json = unsafe {
        take_ffi_string(chaft_runtime_workspace_storage_health_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let repaired_health = serde_json::from_str::<Value>(&repaired_health_json).unwrap();
    assert_eq!(repaired_health["ok"], true);
    assert_eq!(repaired_health["value"]["poisonedServableMetadataCount"], 0);
    assert_eq!(
        repaired_health["value"]["promotableServableMetadataCount"],
        0
    );
    assert_eq!(repaired_health["value"]["corruptEventCount"], 1);
    assert_eq!(repaired_health["value"]["servableEventCount"], 2);
}

#[test]
fn decrypted_snapshot_from_runtime_latest_limits_timeline() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Runtime", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    for body in ["first", "second", "third"] {
        runtime
            .send_message(workspace_id.clone(), channel_id.clone(), body)
            .unwrap();
    }
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(
            chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                2,
            ),
        )
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["timeline"].as_array().unwrap().len(), 2);
    assert_eq!(value["value"]["timeline"][0]["body"], "second");
    assert_eq!(value["value"]["timeline"][1]["body"], "third");
    assert_eq!(value["value"]["timelineWindow"]["startIndex"], 1);
    assert_eq!(value["value"]["timelineWindow"]["itemCount"], 2);
    assert_eq!(value["value"]["timelineWindow"]["totalCount"], 3);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreBefore"], true);
}

#[test]
fn decrypted_snapshot_from_runtime_latest_caps_oversized_timeline_limit() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Runtime Cap", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    let message_count = MAX_TIMELINE_WINDOW_ROWS + 2;
    let identity = DeviceIdentity::load_from_file(&runtime.paths().identity_file).unwrap();
    let workspace_key = runtime.export_workspace_key(workspace_id.clone()).unwrap();
    let content_key = ContentKey::from_bytes(
        workspace_key
            .aes_256_gcm_siv_key
            .as_slice()
            .try_into()
            .unwrap(),
    );
    let initial_events = runtime.workspace_events(&workspace_id).unwrap();
    let initial_event_ids = initial_events
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<Vec<_>>();
    let mut parent_event_id = initial_events.last().unwrap().event_id.clone();
    let mut messages = Vec::with_capacity(message_count);

    // Build a production-valid encrypted and signed history in memory. Calling
    // send_message here would rematerialize the growing history for every row,
    // making this boundary fixture quadratic without strengthening the FFI check.
    for index in 0..message_count {
        let message_id = MessageId::new();
        let sealed_markdown = seal_message_markdown(
            workspace_key.key_id.clone(),
            &content_key,
            &workspace_id,
            &channel_id,
            &message_id,
            &format!("message {index:03}"),
        )
        .unwrap();
        let mut message = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            identity.device_id().clone(),
            EventBody::MessageCreatedEncrypted {
                message_id,
                sealed_markdown,
                attachments: Vec::new(),
            },
        );
        message.parents = vec![parent_event_id];
        let message = identity.sign_event(message);
        parent_event_id = message.event_id.clone();
        messages.push(message);
    }
    let event_store_path = runtime.paths().event_store.clone();
    drop(runtime);

    EventStore::open(event_store_path)
        .unwrap()
        .append_events_atomically_if_workspace_history_matches(
            &workspace_id.0,
            &initial_event_ids,
            &messages,
        )
        .unwrap();

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(
            chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                usize::MAX,
            ),
        )
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();
    let timeline = value["value"]["timeline"].as_array().unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(timeline.len(), MAX_TIMELINE_WINDOW_ROWS);
    for (offset, row) in timeline.iter().enumerate() {
        let expected_body = format!("message {:03}", offset + 2);
        assert_eq!(row["body"].as_str(), Some(expected_body.as_str()));
    }
    assert_eq!(timeline[0]["body"], "message 002");
    assert_eq!(
        timeline
            .last()
            .and_then(|row| row["body"].as_str())
            .unwrap(),
        format!("message {:03}", message_count - 1)
    );
    assert_eq!(value["value"]["timelineWindow"]["startIndex"], 2);
    assert_eq!(
        value["value"]["timelineWindow"]["itemCount"],
        MAX_TIMELINE_WINDOW_ROWS
    );
    assert_eq!(
        value["value"]["timelineWindow"]["totalCount"],
        message_count
    );
    assert_eq!(value["value"]["timelineWindow"]["hasMoreBefore"], true);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreAfter"], false);
}

#[test]
fn decrypted_snapshot_from_runtime_window_loads_requested_page() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Runtime", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id);
    for body in ["first", "second", "third", "fourth"] {
        runtime
            .send_message(workspace_id.clone(), channel_id.clone(), body)
            .unwrap();
    }
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(
            chaft_decrypted_workspace_snapshot_from_runtime_window_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                1,
                2,
            ),
        )
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["timeline"].as_array().unwrap().len(), 2);
    assert_eq!(value["value"]["timeline"][0]["body"], "second");
    assert_eq!(value["value"]["timeline"][1]["body"], "third");
    assert_eq!(value["value"]["timelineWindow"]["startIndex"], 1);
    assert_eq!(value["value"]["timelineWindow"]["itemCount"], 2);
    assert_eq!(value["value"]["timelineWindow"]["totalCount"], 4);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreBefore"], true);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreAfter"], true);
}
