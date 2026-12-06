use super::*;

#[test]
fn decrypted_channel_snapshot_from_runtime_loads_channel_windows() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Channel Runtime", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let general_id = ChannelId(created.channel_id);
    let beta = runtime
        .create_channel(workspace_id.clone(), "beta", false)
        .unwrap();
    let beta_id = ChannelId(beta.channel_id.clone());
    runtime
        .send_message(workspace_id.clone(), general_id, "general first")
        .unwrap();
    for body in ["beta first", "beta second", "beta third"] {
        runtime
            .send_message(workspace_id.clone(), beta_id.clone(), body)
            .unwrap();
    }
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let beta_id = CString::new(beta.channel_id).unwrap();
    let latest_json = unsafe {
        take_ffi_string(
            chaft_decrypted_workspace_channel_snapshot_from_runtime_latest_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                beta_id.as_ptr(),
                2,
            ),
        )
    };
    let latest = serde_json::from_str::<Value>(&latest_json).unwrap();
    assert_eq!(latest["ok"], true);
    assert_eq!(
        latest["value"]["timelineChannelId"],
        beta_id.as_c_str().to_str().unwrap()
    );
    assert_eq!(latest["value"]["timeline"][0]["body"], "beta second");
    assert_eq!(latest["value"]["timeline"][1]["body"], "beta third");
    assert_eq!(latest["value"]["timelineWindow"]["startIndex"], 1);
    assert_eq!(latest["value"]["timelineWindow"]["totalCount"], 3);
    assert_eq!(latest["value"]["timelineWindow"]["hasMoreBefore"], true);

    let window_json = unsafe {
        take_ffi_string(
            chaft_decrypted_workspace_channel_snapshot_from_runtime_window_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                beta_id.as_ptr(),
                0,
                2,
            ),
        )
    };
    let window = serde_json::from_str::<Value>(&window_json).unwrap();
    assert_eq!(window["ok"], true);
    assert_eq!(window["value"]["timeline"][0]["body"], "beta first");
    assert_eq!(window["value"]["timeline"][1]["body"], "beta second");
    assert_eq!(window["value"]["timelineWindow"]["startIndex"], 0);
    assert_eq!(window["value"]["timelineWindow"]["hasMoreAfter"], true);
}

#[test]
fn runtime_action_ffi_creates_workspace_sends_and_decrypts_message() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Actions").unwrap();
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

    let workspace_id_c = CString::new(workspace_id).unwrap();
    let channel_id_c = CString::new(channel_id).unwrap();
    let workspaces_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspaces_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let workspaces = serde_json::from_str::<Value>(&workspaces_json).unwrap();
    assert_eq!(workspaces["ok"], true);
    assert_eq!(workspaces["value"][0]["workspaceId"], workspace_id);
    assert_eq!(workspaces["value"][0]["name"], "Chaft FFI Actions");
    assert_eq!(workspaces["value"][0]["channelCount"], 1);
    assert_eq!(workspaces["value"][0]["memberCount"], 1);
    assert_eq!(workspaces["value"][0]["hasWorkspaceKey"], true);

    let display_name = CString::new("Mira").unwrap();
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
    assert_eq!(profile["value"]["workspaceId"], workspace_id);
    assert_eq!(profile["value"]["displayName"], "Mira");
    assert_eq!(profile["value"]["avatarId"], "");

    let person_profile_json = unsafe {
        take_ffi_string(chaft_runtime_update_local_person_profile_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            display_name.as_ptr(),
        ))
    };
    let person_profile = serde_json::from_str::<Value>(&person_profile_json).unwrap();
    assert_eq!(person_profile["ok"], true);
    assert_eq!(person_profile["value"]["workspaceId"], workspace_id);
    assert_eq!(
        person_profile["value"]["deviceId"],
        profile["value"]["deviceId"]
    );
    assert_eq!(person_profile["value"]["displayName"], "Mira");
    assert_eq!(person_profile["value"]["avatarId"], "");
    assert!(
        person_profile["value"]["personId"]
            .as_str()
            .unwrap()
            .starts_with("person_")
    );
    assert!(person_profile["value"]["linkEventId"].is_string());
    assert!(person_profile["value"]["profileEventId"].is_string());

    let avatar_id = CString::new("relay-v1:g02:p03:c04").unwrap();
    let avatar_profile_json = unsafe {
        take_ffi_string(chaft_runtime_update_device_profile_with_avatar_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            display_name.as_ptr(),
            avatar_id.as_ptr(),
        ))
    };
    let avatar_profile = serde_json::from_str::<Value>(&avatar_profile_json).unwrap();
    assert_eq!(avatar_profile["ok"], true);
    assert_eq!(avatar_profile["value"]["avatarId"], "relay-v1:g02:p03:c04");
    let avatar_person_profile_json = unsafe {
        take_ffi_string(
            chaft_runtime_update_local_person_profile_with_avatar_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                display_name.as_ptr(),
                avatar_id.as_ptr(),
            ),
        )
    };
    let avatar_person_profile = serde_json::from_str::<Value>(&avatar_person_profile_json).unwrap();
    assert_eq!(avatar_person_profile["ok"], true);
    assert_eq!(
        avatar_person_profile["value"]["avatarId"],
        "relay-v1:g02:p03:c04"
    );

    let profile_snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let profile_snapshot = serde_json::from_str::<Value>(&profile_snapshot_json).unwrap();
    assert_eq!(profile_snapshot["ok"], true);
    assert_eq!(profile_snapshot["value"]["personProfileCount"], 1);
    assert_eq!(profile_snapshot["value"]["personDeviceLinkCount"], 1);
    assert_eq!(
        profile_snapshot["value"]["personProfiles"][0]["personId"],
        person_profile["value"]["personId"]
    );
    assert_eq!(
        profile_snapshot["value"]["personProfiles"][0]["displayName"],
        "Mira"
    );
    assert_eq!(
        profile_snapshot["value"]["personProfiles"][0]["avatarId"],
        "relay-v1:g02:p03:c04"
    );
    assert_eq!(
        profile_snapshot["value"]["members"][0]["avatarId"],
        "relay-v1:g02:p03:c04"
    );
    assert_eq!(
        profile_snapshot["value"]["personDeviceLinks"][0]["personDisplayName"],
        "Mira"
    );

    let key_package_path = tempdir.path().join("openmls-key-package.bin");
    std::fs::write(&key_package_path, [1_u8, 2, 3, 4]).unwrap();
    let key_package_protocol = CString::new("openmls/key-package").unwrap();
    let key_package_file = CString::new(key_package_path.to_string_lossy().as_bytes()).unwrap();
    let key_package_json = unsafe {
        take_ffi_string(chaft_runtime_publish_device_key_package_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            key_package_protocol.as_ptr(),
            key_package_file.as_ptr(),
        ))
    };
    let key_package = serde_json::from_str::<Value>(&key_package_json).unwrap();
    assert_eq!(key_package["ok"], true);
    assert_eq!(key_package["value"]["workspaceId"], workspace_id);
    assert_eq!(key_package["value"]["protocol"], "openmls/key-package");
    assert_eq!(key_package["value"]["byteLen"], 4);

    let endpoint_id = CString::new("desktop").unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let transport = CString::new("direct-tcp").unwrap();
    let peer_endpoint_json = unsafe {
        take_ffi_string(chaft_runtime_publish_peer_endpoint_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            endpoint_id.as_ptr(),
            endpoint.as_ptr(),
            transport.as_ptr(),
            true,
            true,
            1_700_000_600_000,
        ))
    };
    let peer_endpoint = serde_json::from_str::<Value>(&peer_endpoint_json).unwrap();
    assert_eq!(peer_endpoint["ok"], true);
    assert_eq!(peer_endpoint["value"]["workspaceId"], workspace_id);
    assert_eq!(peer_endpoint["value"]["endpointId"], "desktop");
    assert_eq!(
        peer_endpoint["value"]["endpoint"],
        "direct+tcp://127.0.0.1:7777"
    );
    assert_eq!(peer_endpoint["value"]["transport"], "direct-tcp");
    assert_eq!(peer_endpoint["value"]["isBackupPeer"], true);
    assert_eq!(peer_endpoint["value"]["expiresAtMs"], 1_700_000_600_000_i64);
    assert_eq!(peer_endpoint["value"]["replicaStorageClass"], Value::Null);
    assert_eq!(peer_endpoint["value"]["replicaRetentionHint"], Value::Null);

    let openmls_key_package_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_openmls_device_key_package_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
            ),
        )
    };
    let openmls_key_package = serde_json::from_str::<Value>(&openmls_key_package_json).unwrap();
    assert_eq!(openmls_key_package["ok"], true);
    assert_eq!(openmls_key_package["value"]["workspaceId"], workspace_id);
    assert_eq!(
        openmls_key_package["value"]["protocol"],
        "openmls/key-package/rfc9420"
    );
    assert!(openmls_key_package["value"]["keyPackageRef"].is_string());
    let private_bundle_path = openmls_key_package["value"]["privateBundlePath"]
        .as_str()
        .unwrap();
    assert!(std::path::Path::new(private_bundle_path).exists());

    let openmls_group_json = unsafe {
        take_ffi_string(chaft_runtime_create_openmls_workspace_group_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let openmls_group = serde_json::from_str::<Value>(&openmls_group_json).unwrap();
    assert_eq!(openmls_group["ok"], true);
    assert_eq!(openmls_group["value"]["workspaceId"], workspace_id);
    assert_eq!(
        openmls_group["value"]["protocol"],
        "openmls/workspace-group/rfc9420"
    );
    assert_eq!(openmls_group["value"]["epoch"], 0);
    assert_eq!(openmls_group["value"]["memberCount"], 1);
    let private_group_state_path = openmls_group["value"]["privateGroupStatePath"]
        .as_str()
        .unwrap();
    assert!(std::path::Path::new(private_group_state_path).exists());

    let private_channel_name = CString::new("strategy").unwrap();
    let private_channel_json = unsafe {
        take_ffi_string(chaft_runtime_create_channel_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            private_channel_name.as_ptr(),
            true,
        ))
    };
    let private_channel = serde_json::from_str::<Value>(&private_channel_json).unwrap();
    assert_eq!(private_channel["ok"], true);

    let device_json = unsafe {
        take_ffi_string(chaft_runtime_device_id_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let device = serde_json::from_str::<Value>(&device_json).unwrap();
    let device_id = CString::new(device["value"]["deviceId"].as_str().unwrap()).unwrap();
    let private_channel_id =
        CString::new(private_channel["value"]["channelId"].as_str().unwrap()).unwrap();
    let channel_member_json = unsafe {
        take_ffi_string(chaft_runtime_add_channel_member_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            private_channel_id.as_ptr(),
            device_id.as_ptr(),
        ))
    };
    let channel_member = serde_json::from_str::<Value>(&channel_member_json).unwrap();
    assert_eq!(channel_member["ok"], true);
    assert_eq!(
        channel_member["value"]["channelId"],
        private_channel["value"]["channelId"]
    );

    let rotated_channel_json = unsafe {
        take_ffi_string(chaft_runtime_rotate_channel_key_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            private_channel_id.as_ptr(),
        ))
    };
    let rotated_channel = serde_json::from_str::<Value>(&rotated_channel_json).unwrap();
    assert_eq!(rotated_channel["ok"], true);
    assert_eq!(rotated_channel["value"]["workspaceId"], workspace_id);
    assert_eq!(
        rotated_channel["value"]["channelId"],
        private_channel["value"]["channelId"]
    );
    assert_eq!(rotated_channel["value"]["epoch"], 2);

    let text = CString::new("ffi action plaintext").unwrap();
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

    let rotated_workspace_json = unsafe {
        take_ffi_string(chaft_runtime_rotate_workspace_key_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let rotated_workspace = serde_json::from_str::<Value>(&rotated_workspace_json).unwrap();
    assert_eq!(rotated_workspace["ok"], true);
    assert_eq!(rotated_workspace["value"]["workspaceId"], workspace_id);
    assert_eq!(rotated_workspace["value"]["epoch"], 2);
    assert!(rotated_workspace["value"]["previousKeyId"].is_string());
    assert!(rotated_workspace["value"]["keyId"].is_string());

    let rotated_manual_json = unsafe {
        take_ffi_string(chaft_runtime_rotate_workspace_manual_keys_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let rotated_manual = serde_json::from_str::<Value>(&rotated_manual_json).unwrap();
    assert_eq!(rotated_manual["ok"], true);
    assert_eq!(rotated_manual["value"]["workspaceId"], workspace_id);
    assert_eq!(rotated_manual["value"]["workspaceKeyRotation"]["epoch"], 3);
    assert_eq!(
        rotated_manual["value"]["channelKeyRotations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        rotated_manual["value"]["channelKeyRotations"][0]["channelId"],
        private_channel["value"]["channelId"]
    );
    assert_eq!(
        rotated_manual["value"]["channelKeyRotations"][0]["epoch"],
        3
    );
    assert_eq!(
        rotated_manual["value"]["rotatedEventIds"][0],
        rotated_manual["value"]["workspaceKeyRotation"]["eventId"]
    );
    assert_eq!(
        rotated_manual["value"]["rotatedEventIds"][1],
        rotated_manual["value"]["channelKeyRotations"][0]["eventId"]
    );

    let compromise_rotation_json = unsafe {
        take_ffi_string(
            chaft_runtime_rotate_workspace_for_suspected_compromise_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
            ),
        )
    };
    let compromise_rotation = serde_json::from_str::<Value>(&compromise_rotation_json).unwrap();
    assert_eq!(compromise_rotation["ok"], true);
    assert_eq!(compromise_rotation["value"]["workspaceId"], workspace_id);
    assert_eq!(
        compromise_rotation["value"]["openmlsUpdates"]["workspaceUpdate"]["epoch"],
        1
    );
    assert_eq!(
        compromise_rotation["value"]["openmlsUpdates"]["updatedEventIds"][0],
        compromise_rotation["value"]["openmlsUpdates"]["workspaceUpdate"]["eventId"]
    );
    assert_eq!(
        compromise_rotation["value"]["manualKeyRotation"]["workspaceKeyRotation"]["epoch"],
        4
    );
    assert_eq!(
        compromise_rotation["value"]["rotatedEventIds"][0],
        compromise_rotation["value"]["openmlsUpdates"]["workspaceUpdate"]["eventId"]
    );
    assert_eq!(
        compromise_rotation["value"]["rotatedEventIds"][1],
        compromise_rotation["value"]["manualKeyRotation"]["workspaceKeyRotation"]["eventId"]
    );

    let trust_snapshot_json = unsafe {
        take_ffi_string(chaft_runtime_export_trust_snapshot_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let trust_snapshot = serde_json::from_str::<Value>(&trust_snapshot_json).unwrap();
    assert_eq!(trust_snapshot["ok"], true);
    assert_eq!(
        trust_snapshot["value"]["snapshot"]["workspace_id"],
        workspace_id
    );
    assert_eq!(
        trust_snapshot["value"]["snapshot"]["root_event_id"],
        created["value"]["workspaceEventId"]
    );
    assert_eq!(
        trust_snapshot["value"]["root_event"]["event_id"],
        created["value"]["workspaceEventId"]
    );

    let message_id = CString::new(sent["value"]["messageId"].as_str().unwrap()).unwrap();
    let reaction_c = CString::new("+1").unwrap();
    let reaction_json = unsafe {
        take_ffi_string(chaft_runtime_add_reaction_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id.as_ptr(),
            reaction_c.as_ptr(),
        ))
    };
    let reaction = serde_json::from_str::<Value>(&reaction_json).unwrap();
    assert_eq!(reaction["ok"], true);
    assert_eq!(reaction["value"]["reaction"], "+1");
    assert_eq!(reaction["value"]["messageId"], sent["value"]["messageId"]);

    let marked_json = unsafe {
        take_ffi_string(chaft_runtime_mark_channel_read_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
        ))
    };
    let marked = serde_json::from_str::<Value>(&marked_json).unwrap();
    assert_eq!(marked["ok"], true);
    assert_eq!(marked["value"]["channelId"], channel_id);
    assert_eq!(
        marked["value"]["readThroughEventId"],
        sent["value"]["eventId"]
    );
    assert_eq!(marked["value"]["alreadyRead"], false);
    assert!(marked["value"]["markerEventId"].is_string());

    let already_marked_json = unsafe {
        take_ffi_string(chaft_runtime_mark_channel_read_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
        ))
    };
    let already_marked = serde_json::from_str::<Value>(&already_marked_json).unwrap();
    assert_eq!(already_marked["ok"], true);
    assert_eq!(already_marked["value"]["alreadyRead"], true);
    assert_eq!(already_marked["value"]["markerEventId"], Value::Null);

    let reindexed_json = unsafe {
        take_ffi_string(chaft_runtime_reindex_workspace_search_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let reindexed = serde_json::from_str::<Value>(&reindexed_json).unwrap();
    assert_eq!(reindexed["ok"], true);
    assert_eq!(reindexed["value"]["workspaceId"], workspace_id);
    assert_eq!(reindexed["value"]["indexedMessageCount"], 1);

    let query = CString::new("action").unwrap();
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
    assert_eq!(search["value"]["workspaceId"], workspace_id);
    assert_eq!(search["value"]["query"], "action");
    assert_eq!(search["value"]["itemCount"], 1);
    assert_eq!(search["value"]["hitCount"], 1);
    assert_eq!(search["value"]["rawCandidateCount"], 1);
    assert!(
        search["value"]["rawCandidateLimit"]
            .as_u64()
            .is_some_and(|limit| limit >= 1)
    );
    assert!(
        search["value"]["visibleHitLimit"]
            .as_u64()
            .is_some_and(|limit| limit >= 1)
    );
    assert_eq!(search["value"]["hasMoreHits"], false);
    assert_eq!(search["value"]["hits"].as_array().unwrap().len(), 1);
    assert_eq!(search["value"]["hits"][0]["body"], "ffi action plaintext");
    assert_eq!(
        search["value"]["hits"][0]["bodyCharCount"],
        "ffi action plaintext".chars().count()
    );
    assert_eq!(search["value"]["hits"][0]["bodyTruncated"], false);
    assert_eq!(search["value"]["hits"][0]["channelId"], channel_id);
    assert_eq!(search["value"]["hits"][0]["channelName"], "general");
    assert_eq!(
        search["value"]["hits"][0]["authorDeviceId"],
        profile["value"]["deviceId"]
    );
    assert_eq!(search["value"]["hits"][0]["authorDisplayName"], "Mira");
    assert!(
        search["value"]["hits"][0]["physicalMs"]
            .as_i64()
            .is_some_and(|physical_ms| physical_ms > 0)
    );
    assert_eq!(
        search["value"]["hits"][0]["eventId"],
        sent["value"]["eventId"]
    );

    let oversized_query = CString::new("q".repeat(600)).unwrap();
    let oversized_search_json = unsafe {
        take_ffi_string(chaft_runtime_search_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            oversized_query.as_ptr(),
        ))
    };
    let oversized_search = serde_json::from_str::<Value>(&oversized_search_json).unwrap();
    assert_eq!(oversized_search["ok"], false);
    assert_eq!(oversized_search["error"]["code"], "search_query_too_large");
    assert!(
        oversized_search["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("search query is too large"))
    );

    let edited_text = CString::new("ffi edited plaintext").unwrap();
    let edited_json = unsafe {
        take_ffi_string(chaft_runtime_edit_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id.as_ptr(),
            edited_text.as_ptr(),
        ))
    };
    let edited = serde_json::from_str::<Value>(&edited_json).unwrap();
    assert_eq!(edited["ok"], true);
    assert_eq!(edited["value"]["messageId"], sent["value"]["messageId"]);
    assert_eq!(edited["value"]["encrypted"], true);

    let edited_query = CString::new("edited").unwrap();
    let edited_search_json = unsafe {
        take_ffi_string(chaft_runtime_search_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            edited_query.as_ptr(),
        ))
    };
    let edited_search = serde_json::from_str::<Value>(&edited_search_json).unwrap();
    assert_eq!(edited_search["ok"], true);
    assert_eq!(
        edited_search["value"]["hits"][0]["body"],
        "ffi edited plaintext"
    );
    assert_eq!(edited_search["value"]["hits"][0]["channelName"], "general");

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    assert_eq!(
        snapshot["value"]["timeline"][0]["body"],
        "ffi edited plaintext"
    );
    assert_eq!(
        snapshot["value"]["timeline"][0]["authorDisplayName"],
        "Mira"
    );
    assert_eq!(snapshot["value"]["profiles"][0]["displayName"], "Mira");
    assert_eq!(
        snapshot["value"]["keyPackages"][0]["keyPackageId"],
        key_package["value"]["keyPackageId"]
    );
    assert_eq!(
        snapshot["value"]["keyPackages"][0]["byteLen"],
        key_package["value"]["byteLen"]
    );
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["endpointId"],
        peer_endpoint["value"]["endpointId"]
    );
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["endpoint"],
        peer_endpoint["value"]["endpoint"]
    );
    assert_eq!(snapshot["value"]["peerEndpoints"][0]["isBackupPeer"], true);
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["replicaStorageClass"],
        Value::Null
    );
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["replicaRetentionHint"],
        Value::Null
    );
    assert_eq!(snapshot["value"]["timeline"][0]["reactions"]["+1"], 1);
    assert_eq!(
        snapshot["value"]["timeline"][0]["myReactions"],
        serde_json::json!(["+1"])
    );
    assert_eq!(snapshot["value"]["timeline"][0]["encrypted"], true);

    let removed_reaction_json = unsafe {
        take_ffi_string(chaft_runtime_remove_reaction_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id.as_ptr(),
            reaction_c.as_ptr(),
        ))
    };
    let removed_reaction = serde_json::from_str::<Value>(&removed_reaction_json).unwrap();
    assert_eq!(removed_reaction["ok"], true);
    assert_eq!(removed_reaction["value"]["reaction"], "+1");
    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    assert_eq!(
        snapshot["value"]["timeline"][0]["reactions"]["+1"],
        Value::Null
    );
    assert_eq!(
        snapshot["value"]["timeline"][0]["myReactions"],
        serde_json::json!([])
    );

    let deleted_json = unsafe {
        take_ffi_string(chaft_runtime_delete_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id.as_ptr(),
        ))
    };
    let deleted = serde_json::from_str::<Value>(&deleted_json).unwrap();
    assert_eq!(deleted["ok"], true);
    assert_eq!(deleted["value"]["messageId"], sent["value"]["messageId"]);

    let deleted_search_json = unsafe {
        take_ffi_string(chaft_runtime_search_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            edited_query.as_ptr(),
        ))
    };
    let deleted_search = serde_json::from_str::<Value>(&deleted_search_json).unwrap();
    assert_eq!(deleted_search["value"]["hits"].as_array().unwrap().len(), 0);

    let deleted_snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let deleted_snapshot = serde_json::from_str::<Value>(&deleted_snapshot_json).unwrap();
    assert_eq!(
        deleted_snapshot["value"]["timeline"][0]["body"],
        "Message deleted"
    );
    assert_eq!(deleted_snapshot["value"]["timeline"][0]["deleted"], true);

    let store = EventStore::open(tempdir.path().join("events.db")).unwrap();
    let events_json = serde_json::to_string(
        &store
            .list_events_for_workspace(snapshot["value"]["workspaceId"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert!(!events_json.contains("ffi action plaintext"));
    assert!(!events_json.contains("ffi edited plaintext"));
}

#[test]
fn ffi_verifies_signed_update_feed_v2_with_cve_block_sync_and_rejects_tamper() {
    let tempdir = tempfile::tempdir().unwrap();
    let root_path = tempdir.path().join("root.json");
    let signer_path = tempdir.path().join("signer.json");
    let root_anchor =
        chaft_runtime::generate_update_signing_key_file(&root_path, "Root 1").unwrap();
    let signer_anchor =
        chaft_runtime::generate_update_signing_key_file(&signer_path, "Feed 1").unwrap();

    let now: i64 = 1_800_000_000;
    let delegation = chaft_runtime::RootDelegationV2 {
        schema_version: 2,
        delegation_version: 1,
        min_feed_sequence: 1,
        not_before: chaft_runtime::format_update_timestamp_utc(now - 60).unwrap(),
        expires_at: chaft_runtime::format_update_timestamp_utc(now + 86_400).unwrap(),
        feed_signing_keys: vec![chaft_runtime::DelegatedFeedKey {
            key_id: signer_anchor.key_id,
            public_key_hex: signer_anchor.public_key_hex,
            channels: vec!["stable".to_owned()],
            not_before: chaft_runtime::format_update_timestamp_utc(now - 60).unwrap(),
            expires_at: chaft_runtime::format_update_timestamp_utc(now + 86_400).unwrap(),
        }],
        revoked_key_ids: Vec::new(),
    };
    let signed_del = chaft_runtime::sign_root_delegation(&[root_path], &delegation).unwrap();
    let mut targets = std::collections::BTreeMap::new();
    targets.insert(
        "macos-arm64".to_owned(),
        chaft_runtime::UpdateFeedTargetV2 {
            version: "0.2.0".to_owned(),
            bundle_version: Some("10200900".to_owned()),
            tag: "v0.2.0".to_owned(),
            published_at: Some(chaft_runtime::format_update_timestamp_utc(now - 60).unwrap()),
            signing_status: "notarized".to_owned(),
            minimum_os_version: Some("12.0".to_owned()),
            filename: "Chaft-0.2.0-macOS-arm64.dmg".to_owned(),
            download_url: "https://chaft.ai/releases/download/v0.2.0/Chaft-0.2.0-macOS-arm64.dmg"
                .to_owned(),
            release_page_url: "https://chaft.ai/releases/0.2.0/".to_owned(),
            sha256: "b".repeat(64),
            size_bytes: 42_000_000,
            storage_format_version: 2,
            min_reader_storage_format_version: Some(1),
            protocol_version: Some(1),
        },
    );
    let feed = chaft_runtime::UpdateFeedV2 {
        schema_version: 2,
        feed_type: chaft_runtime::UPDATE_FEED_V2_TYPE.to_owned(),
        channel: "stable".to_owned(),
        sequence: 2,
        published_at: chaft_runtime::format_update_timestamp_utc(now - 60).unwrap(),
        expires_at: chaft_runtime::format_update_timestamp_utc(now + 86_400).unwrap(),
        storage_format_version: 2,
        protocol_version: 1,
        policy: chaft_runtime::UpdateLifecyclePolicy {
            revoked_versions: vec![chaft_runtime::UpdateRevocationRule {
                version: "0.1.0".to_owned(),
                severity: "critical".to_owned(),
                cve: Some("CVE-2026-9999".to_owned()),
                reason: "Blocked for CVE".to_owned(),
                advisory_url: Some("https://chaft.ai/releases/0.2.0/".to_owned()),
                block_sync: true,
            }],
            ..Default::default()
        },
        targets,
    };
    let envelope = chaft_runtime::sign_update_feed(
        &signer_path,
        signed_del,
        &serde_json::to_vec(&feed).unwrap(),
    )
    .unwrap();
    let trust_store = chaft_runtime::RootTrustStore {
        schema_version: 2,
        threshold: 1,
        ceremony_pending: false,
        roots: vec![root_anchor],
    };

    let req_ok = std::ffi::CString::new(
        serde_json::to_string(&json!({
            "envelopeJson": serde_json::to_string(&envelope).unwrap(),
            "trustStoreJson": serde_json::to_string(&trust_store).unwrap(),
            "expectedChannel": "stable",
            "currentVersion": "0.1.0",
            "target": "macos-arm64",
            "currentOsVersion": "14.5",
            "nowUnixSecs": now,
        }))
        .unwrap(),
    )
    .unwrap();
    let resp_ok_raw =
        unsafe { take_ffi_string(chaft_verify_update_feed_v2_result_json(req_ok.as_ptr())) };
    let resp_ok: Value = serde_json::from_str(&resp_ok_raw).unwrap();
    assert_eq!(resp_ok["ok"], true);
    assert_eq!(resp_ok["value"]["decision"]["state"], "security_required");
    assert_eq!(resp_ok["value"]["decision"]["blockSync"], true);
    assert_eq!(resp_ok["value"]["decision"]["cve"], "CVE-2026-9999");

    let mut tampered = envelope;
    tampered.key_id = "0000000000000000".to_owned();
    let req_bad = std::ffi::CString::new(
        serde_json::to_string(&json!({
            "envelopeJson": serde_json::to_string(&tampered).unwrap(),
            "trustStoreJson": serde_json::to_string(&trust_store).unwrap(),
            "expectedChannel": "stable",
            "currentVersion": "0.1.0",
            "target": "macos-arm64",
            "nowUnixSecs": now,
        }))
        .unwrap(),
    )
    .unwrap();
    let resp_bad_raw =
        unsafe { take_ffi_string(chaft_verify_update_feed_v2_result_json(req_bad.as_ptr())) };
    let resp_bad: Value = serde_json::from_str(&resp_bad_raw).unwrap();
    assert_eq!(resp_bad["ok"], false);
    assert_eq!(resp_bad["error"]["code"], "update_feed_verification_failed");
}
