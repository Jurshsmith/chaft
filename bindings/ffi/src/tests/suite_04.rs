use super::*;

#[test]
fn runtime_publish_peer_endpoint_ffi_rejects_invalid_hint_policy_before_append() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Endpoint Policy", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_id = CString::new("desktop").unwrap();
    let unsupported_endpoint = CString::new("relay://relay.example.invalid/device").unwrap();
    let unsupported_transport = CString::new("iroh-relay").unwrap();
    let mismatched_endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let mismatched_transport = CString::new("iroh").unwrap();
    let before_event_count = EventStore::open(tempdir.path().join("events.db"))
        .unwrap()
        .list_events()
        .unwrap()
        .len();

    let unsupported_json = unsafe {
        take_ffi_string(chaft_runtime_publish_peer_endpoint_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            endpoint_id.as_ptr(),
            unsupported_endpoint.as_ptr(),
            unsupported_transport.as_ptr(),
            true,
            false,
            0,
        ))
    };
    let unsupported = serde_json::from_str::<Value>(&unsupported_json).unwrap();
    assert_eq!(unsupported["ok"], false);
    assert_eq!(unsupported["error"]["code"], "peer_endpoint_unsupported");

    let mismatched_json = unsafe {
        take_ffi_string(chaft_runtime_publish_peer_endpoint_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            endpoint_id.as_ptr(),
            mismatched_endpoint.as_ptr(),
            mismatched_transport.as_ptr(),
            true,
            false,
            0,
        ))
    };
    let mismatched = serde_json::from_str::<Value>(&mismatched_json).unwrap();
    assert_eq!(mismatched["ok"], false);
    assert_eq!(
        mismatched["error"]["code"],
        "peer_endpoint_transport_mismatch"
    );

    let after_event_count = EventStore::open(tempdir.path().join("events.db"))
        .unwrap()
        .list_events()
        .unwrap()
        .len();
    assert_eq!(after_event_count, before_event_count);
}

#[test]
fn runtime_publish_peer_endpoint_ffi_accepts_replica_capability_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Replica Capability", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_id = CString::new("desktop-replica").unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let transport = CString::new("direct-tcp").unwrap();
    let storage_class = CString::new("full-history-with-blobs").unwrap();
    let retention_hint = CString::new(" 30d ").unwrap();

    let published_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                endpoint_id.as_ptr(),
                endpoint.as_ptr(),
                transport.as_ptr(),
                true,
                true,
                1_700_000_600_000,
                storage_class.as_ptr(),
                retention_hint.as_ptr(),
            ),
        )
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();
    assert_eq!(published["ok"], true);
    assert_eq!(published["value"]["endpointId"], "desktop-replica");
    assert_eq!(
        published["value"]["replicaStorageClass"],
        "full_history_with_blobs"
    );
    assert_eq!(published["value"]["replicaRetentionHint"], "30d");

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["replicaStorageClass"],
        "full_history_with_blobs"
    );
    assert_eq!(
        snapshot["value"]["peerEndpoints"][0]["replicaRetentionHint"],
        "30d"
    );

    let unsupported_class = CString::new("central-server").unwrap();
    let rejected_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                endpoint_id.as_ptr(),
                endpoint.as_ptr(),
                transport.as_ptr(),
                true,
                false,
                0,
                unsupported_class.as_ptr(),
                std::ptr::null(),
            ),
        )
    };
    let rejected = serde_json::from_str::<Value>(&rejected_json).unwrap();
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        rejected["error"]["code"],
        "replica_storage_class_unsupported"
    );
}

#[test]
fn runtime_publish_peer_endpoint_ffi_rejects_replica_capability_on_non_backup_peer() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Replica Policy", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_id = CString::new("desktop-member").unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let transport = CString::new("direct-tcp").unwrap();
    let storage_class = CString::new("full-history").unwrap();
    let retention_hint = CString::new("30d").unwrap();

    let rejected_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                endpoint_id.as_ptr(),
                endpoint.as_ptr(),
                transport.as_ptr(),
                false,
                false,
                0,
                storage_class.as_ptr(),
                retention_hint.as_ptr(),
            ),
        )
    };
    let rejected = serde_json::from_str::<Value>(&rejected_json).unwrap();
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        rejected["error"]["code"],
        "replica_capability_requires_backup_peer"
    );

    let event_count = EventStore::open(tempdir.path().join("events.db"))
        .unwrap()
        .list_events()
        .unwrap()
        .len();
    assert_eq!(event_count, 2);
}

#[test]
fn runtime_action_ffi_rejects_oversized_device_key_package_file_before_publish() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Key Package Limits").unwrap();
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
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();
    let workspace_id_c = CString::new(workspace_id).unwrap();
    let protocol = CString::new("openmls/key-package").unwrap();
    let key_package_path = tempdir.path().join("oversized-key-package.bin");
    let key_package_file = std::fs::File::create(&key_package_path).unwrap();
    key_package_file
        .set_len(DEVICE_KEY_PACKAGE_FILE_MAX_BYTES + 1)
        .unwrap();
    drop(key_package_file);
    let key_package_file_c = CString::new(key_package_path.to_string_lossy().as_bytes()).unwrap();

    let published_json = unsafe {
        take_ffi_string(chaft_runtime_publish_device_key_package_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            protocol.as_ptr(),
            key_package_file_c.as_ptr(),
        ))
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();
    let store = EventStore::open(tempdir.path().join("events.db")).unwrap();
    let events = store.list_events_for_workspace(workspace_id).unwrap();

    assert_eq!(published["ok"], false);
    assert_eq!(
        published["error"]["code"],
        "runtime_publish_device_key_package_failed"
    );
    assert!(
        published["error"]["message"]
            .as_str()
            .unwrap()
            .contains("device key package is too large")
    );
    assert_eq!(events.len(), 2);
}

#[test]
fn runtime_action_ffi_rejects_oversized_key_and_recovery_import_json_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let oversized_key_json = CString::new("x".repeat(KEY_TRANSFER_JSON_MAX_BYTES + 1)).unwrap();
    let oversized_recovery_json =
        CString::new("x".repeat(RECOVERY_BUNDLE_JSON_MAX_BYTES + 1)).unwrap();
    let passphrase = CString::new("correct horse battery staple").unwrap();

    let workspace_key_json = unsafe {
        take_ffi_string(chaft_runtime_import_workspace_key_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            oversized_key_json.as_ptr(),
        ))
    };
    let workspace_key = serde_json::from_str::<Value>(&workspace_key_json).unwrap();
    let channel_key_json = unsafe {
        take_ffi_string(chaft_runtime_import_channel_key_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            oversized_key_json.as_ptr(),
        ))
    };
    let channel_key = serde_json::from_str::<Value>(&channel_key_json).unwrap();
    let recovery_json = unsafe {
        take_ffi_string(chaft_runtime_import_recovery_bundle_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            oversized_recovery_json.as_ptr(),
            passphrase.as_ptr(),
        ))
    };
    let recovery = serde_json::from_str::<Value>(&recovery_json).unwrap();

    assert_eq!(workspace_key["ok"], false);
    assert_eq!(
        workspace_key["error"]["code"],
        "workspace_key_json_too_large"
    );
    assert!(
        workspace_key["error"]["message"]
            .as_str()
            .unwrap()
            .contains("workspace key JSON is too large")
    );
    assert_eq!(channel_key["ok"], false);
    assert_eq!(channel_key["error"]["code"], "channel_key_json_too_large");
    assert!(
        channel_key["error"]["message"]
            .as_str()
            .unwrap()
            .contains("channel key JSON is too large")
    );
    assert_eq!(recovery["ok"], false);
    assert_eq!(recovery["error"]["code"], "recovery_bundle_json_too_large");
    assert!(
        recovery["error"]["message"]
            .as_str()
            .unwrap()
            .contains("recovery bundle JSON is too large")
    );
}

#[test]
fn runtime_action_ffi_sends_reply_and_projects_context() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Replies").unwrap();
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

    let workspace_id = CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let channel_id = CString::new(created["value"]["channelId"].as_str().unwrap()).unwrap();
    let parent_text = CString::new("ffi parent body").unwrap();
    let parent_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            channel_id.as_ptr(),
            parent_text.as_ptr(),
        ))
    };
    let parent = serde_json::from_str::<Value>(&parent_json).unwrap();
    assert_eq!(parent["ok"], true);

    let reply_to = CString::new(parent["value"]["messageId"].as_str().unwrap()).unwrap();
    let reply_text = CString::new("ffi reply body").unwrap();
    let reply_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_reply_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            channel_id.as_ptr(),
            reply_to.as_ptr(),
            reply_text.as_ptr(),
        ))
    };
    let reply = serde_json::from_str::<Value>(&reply_json).unwrap();
    assert_eq!(reply["ok"], true);
    assert_eq!(
        reply["value"]["replyToMessageId"],
        parent["value"]["messageId"]
    );

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    assert_eq!(
        snapshot["value"]["timeline"][1]["replyToMessageId"],
        parent["value"]["messageId"]
    );
    assert_eq!(
        snapshot["value"]["timeline"][1]["replyPreview"]["body"],
        "ffi parent body"
    );
    assert_eq!(snapshot["value"]["timeline"][0]["threadReplyCount"], 1);
    assert_eq!(
        snapshot["value"]["timeline"][0]["threadLatestReply"]["body"],
        "ffi reply body"
    );
    assert_eq!(
        snapshot["value"]["timeline"][0]["threadReplyPreviews"][0]["body"],
        "ffi reply body"
    );
}

#[test]
fn runtime_reconcile_openmls_access_ffi_returns_stable_result_and_error_envelopes() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("FFI OpenMLS Reconcile", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let first = parse_ffi_json(unsafe {
        chaft_runtime_reconcile_openmls_access_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        )
    });
    assert_eq!(first["ok"], true);
    assert_eq!(
        first["value"]["publishedKeyPackageEventIds"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert!(first["value"]["channelProvisioningOutcomes"].is_array());

    let second = parse_ffi_json(unsafe {
        chaft_runtime_reconcile_openmls_access_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        )
    });
    assert_eq!(second["ok"], true);
    assert_eq!(second["value"]["eventCount"], 0);
    assert_eq!(second["value"]["publishedKeyPackageEventIds"], json!([]));

    let empty_workspace_id = CString::new("").unwrap();
    let invalid = parse_ffi_json(unsafe {
        chaft_runtime_reconcile_openmls_access_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            empty_workspace_id.as_ptr(),
        )
    });
    assert_eq!(invalid["ok"], false);
    assert_eq!(invalid["error"]["code"], "workspace_id_required");
}

#[test]
fn runtime_openmls_member_add_ffi_round_trips_welcome() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let bob_dir_c = CString::new(bob_dir.path().to_string_lossy().as_bytes()).unwrap();
    let created;
    let bob_device_id;

    {
        let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
        let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
        created = alice
            .create_workspace("Chaft FFI OpenMLS", "general")
            .unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        bob_device_id = bob.device_id().0.clone();
        alice
            .invite_member(
                workspace_id.clone(),
                bob.device_id().clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        let bob_store = EventStore::open(bob_dir.path().join("events.db")).unwrap();
        for event in alice.workspace_events(&workspace_id).unwrap() {
            bob_store.append_event(&event).unwrap();
        }
    }

    let workspace_id_c = CString::new(created.workspace_id.as_str()).unwrap();
    let bob_package_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_openmls_device_key_package_result_json(
                bob_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
            ),
        )
    };
    let bob_package = serde_json::from_str::<Value>(&bob_package_json).unwrap();
    assert_eq!(bob_package["ok"], true);
    let key_package_id_c =
        CString::new(bob_package["value"]["keyPackageId"].as_str().unwrap()).unwrap();

    {
        let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
        for event in bob.workspace_events(&workspace_id).unwrap() {
            alice_store.append_event(&event).unwrap();
        }
    }

    let group_json = unsafe {
        take_ffi_string(chaft_runtime_create_openmls_workspace_group_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let group = serde_json::from_str::<Value>(&group_json).unwrap();
    assert_eq!(group["ok"], true);
    assert_eq!(group["value"]["memberCount"], 1);

    let added_json = unsafe {
        take_ffi_string(
            chaft_runtime_add_openmls_workspace_group_member_result_json(
                alice_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                key_package_id_c.as_ptr(),
            ),
        )
    };
    let added = serde_json::from_str::<Value>(&added_json).unwrap();
    assert_eq!(added["ok"], true);
    assert_eq!(added["value"]["inviteeDeviceId"], bob_device_id);
    assert_eq!(added["value"]["epoch"], 1);
    assert_eq!(added["value"]["memberCount"], 2);
    assert!(added["value"]["welcomeByteLen"].as_u64().unwrap() > 0);
    let source_event_id_c = CString::new(added["value"]["eventId"].as_str().unwrap()).unwrap();

    {
        let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        let bob_store = EventStore::open(bob_dir.path().join("events.db")).unwrap();
        for event in alice.workspace_events(&workspace_id).unwrap() {
            bob_store.append_event(&event).unwrap();
        }
    }

    let joined_json = unsafe {
        take_ffi_string(chaft_runtime_join_openmls_workspace_group_result_json(
            bob_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            source_event_id_c.as_ptr(),
        ))
    };
    let joined = serde_json::from_str::<Value>(&joined_json).unwrap();
    assert_eq!(joined["ok"], true);
    assert_eq!(joined["value"]["deviceId"], bob_device_id);
    assert_eq!(joined["value"]["sourceEventId"], added["value"]["eventId"]);
    assert_eq!(joined["value"]["groupId"], added["value"]["groupId"]);
    assert_eq!(joined["value"]["epoch"], 1);
    assert_eq!(joined["value"]["memberCount"], 2);
}

#[test]
fn runtime_openmls_channel_group_ffi_round_trips_welcome() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let bob_dir_c = CString::new(bob_dir.path().to_string_lossy().as_bytes()).unwrap();
    let created;
    let private_channel;
    let bob_device_id;

    {
        let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
        let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
        created = alice
            .create_workspace("Chaft FFI OpenMLS Channel", "general")
            .unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        private_channel = alice
            .create_channel(workspace_id.clone(), "strategy", true)
            .unwrap();
        bob_device_id = bob.device_id().0.clone();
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
                ChannelId(private_channel.channel_id.clone()),
                bob.device_id().clone(),
            )
            .unwrap();
        let bob_store = EventStore::open(bob_dir.path().join("events.db")).unwrap();
        for event in alice.workspace_events(&workspace_id).unwrap() {
            bob_store.append_event(&event).unwrap();
        }
    }

    let workspace_id_c = CString::new(created.workspace_id.as_str()).unwrap();
    let channel_id_c = CString::new(private_channel.channel_id.as_str()).unwrap();
    let bob_package_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_openmls_device_key_package_result_json(
                bob_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
            ),
        )
    };
    let bob_package = serde_json::from_str::<Value>(&bob_package_json).unwrap();
    assert_eq!(bob_package["ok"], true);
    let key_package_id_c =
        CString::new(bob_package["value"]["keyPackageId"].as_str().unwrap()).unwrap();

    {
        let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
        for event in bob.workspace_events(&workspace_id).unwrap() {
            alice_store.append_event(&event).unwrap();
        }
    }

    let group_json = unsafe {
        take_ffi_string(chaft_runtime_create_openmls_channel_group_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
        ))
    };
    let group = serde_json::from_str::<Value>(&group_json).unwrap();
    assert_eq!(group["ok"], true);
    assert_eq!(group["value"]["channelId"], private_channel.channel_id);
    assert_eq!(group["value"]["memberCount"], 1);

    let added_json = unsafe {
        take_ffi_string(chaft_runtime_add_openmls_channel_group_member_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            key_package_id_c.as_ptr(),
        ))
    };
    let added = serde_json::from_str::<Value>(&added_json).unwrap();
    assert_eq!(added["ok"], true);
    assert_eq!(added["value"]["channelId"], private_channel.channel_id);
    assert_eq!(added["value"]["inviteeDeviceId"], bob_device_id);
    assert_eq!(added["value"]["epoch"], 1);
    assert_eq!(added["value"]["memberCount"], 2);
    assert!(added["value"]["welcomeByteLen"].as_u64().unwrap() > 0);
    let source_event_id_c = CString::new(added["value"]["eventId"].as_str().unwrap()).unwrap();

    {
        let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(created.workspace_id.clone());
        let bob_store = EventStore::open(bob_dir.path().join("events.db")).unwrap();
        for event in alice.workspace_events(&workspace_id).unwrap() {
            bob_store.append_event(&event).unwrap();
        }
    }

    let joined_json = unsafe {
        take_ffi_string(chaft_runtime_join_openmls_channel_group_result_json(
            bob_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            source_event_id_c.as_ptr(),
        ))
    };
    let joined = serde_json::from_str::<Value>(&joined_json).unwrap();
    assert_eq!(joined["ok"], true);
    assert_eq!(joined["value"]["channelId"], private_channel.channel_id);
    assert_eq!(joined["value"]["deviceId"], bob_device_id);
    assert_eq!(joined["value"]["sourceEventId"], added["value"]["eventId"]);
    assert_eq!(joined["value"]["groupId"], added["value"]["groupId"]);
    assert_eq!(joined["value"]["epoch"], 1);
    assert_eq!(joined["value"]["memberCount"], 2);
}

#[test]
fn runtime_update_workspace_openmls_groups_ffi_updates_workspace_and_channels() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir =
        CString::new(tempdir.path().join("runtime").to_string_lossy().as_bytes()).unwrap();
    let runtime = LocalRuntime::open(tempdir.path().join("runtime"), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI OpenMLS Rotation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = runtime
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    runtime
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id)
        .unwrap();
    let workspace_id_c = CString::new(created.workspace_id.as_str()).unwrap();

    let updated_json = unsafe {
        take_ffi_string(chaft_runtime_update_workspace_openmls_groups_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let updated = serde_json::from_str::<Value>(&updated_json).unwrap();

    assert_eq!(updated["ok"], true);
    assert_eq!(updated["value"]["workspaceId"], created.workspace_id);
    assert_eq!(updated["value"]["workspaceUpdate"]["epoch"], 1);
    assert_eq!(
        updated["value"]["channelUpdates"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        updated["value"]["channelUpdates"][0]["channelId"],
        private_channel.channel_id
    );
    assert_eq!(updated["value"]["channelUpdates"][0]["epoch"], 1);
    assert_eq!(
        updated["value"]["updatedEventIds"][0],
        updated["value"]["workspaceUpdate"]["eventId"]
    );
    assert_eq!(
        updated["value"]["updatedEventIds"][1],
        updated["value"]["channelUpdates"][0]["eventId"]
    );
}

#[test]
fn runtime_attachment_ffi_sends_encrypted_file_metadata() {
    const ATTACHMENT_TEXT: &str = "ffi attachment plaintext";
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("brief.txt");
    std::fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let data_dir =
        CString::new(tempdir.path().join("runtime").to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Attachments").unwrap();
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
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();
    let channel_id = created["value"]["channelId"].as_str().unwrap();
    let workspace_id_c = CString::new(workspace_id).unwrap();
    let channel_id_c = CString::new(channel_id).unwrap();
    let text = CString::new("see attachment").unwrap();
    let file_path = CString::new(attachment_path.to_string_lossy().as_bytes()).unwrap();
    let media_type = CString::new("text/plain").unwrap();

    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_attachment_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            text.as_ptr(),
            file_path.as_ptr(),
            media_type.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();
    assert_eq!(sent["ok"], true);
    assert_eq!(sent["value"]["attachmentCount"], 1);

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(
        snapshot["value"]["timeline"][0]["attachments"][0]["displayName"],
        "brief.txt"
    );
    assert_eq!(
        snapshot["value"]["timeline"][0]["attachments"][0]["mediaType"],
        "text/plain"
    );
    assert_eq!(
        snapshot["value"]["timeline"][0]["attachments"][0]["encrypted"],
        true
    );
    let message_id = sent["value"]["messageId"].as_str().unwrap().to_owned();
    let attachment_id = snapshot["value"]["timeline"][0]["attachments"][0]["attachmentId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(attachment_id.starts_with("att_"));
    let blob_hash = snapshot["value"]["timeline"][0]["attachments"][0]["blobHash"]
        .as_str()
        .unwrap()
        .to_owned();
    let output_path = tempdir.path().join("saved-brief.txt");
    let message_id_c = CString::new(message_id).unwrap();
    let attachment_id_c = CString::new(attachment_id.as_str()).unwrap();
    let output_path_c = CString::new(output_path.to_string_lossy().as_bytes()).unwrap();
    let preview = parse_ffi_json(unsafe {
        chaft_runtime_attachment_preview_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id_c.as_ptr(),
            attachment_id_c.as_ptr(),
        )
    });
    assert_eq!(
        preview["value"],
        json!({
            "displayName": "brief.txt",
            "mediaType": "text/plain",
            "content": ATTACHMENT_TEXT
        })
    );
    assert!(!output_path.exists());
    let saved_json = unsafe {
        take_ffi_string(chaft_runtime_save_attachment_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            message_id_c.as_ptr(),
            attachment_id_c.as_ptr(),
            output_path_c.as_ptr(),
        ))
    };
    let saved = serde_json::from_str::<Value>(&saved_json).unwrap();
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["value"]["workspaceId"], workspace_id);
    assert_eq!(saved["value"]["blobHash"], blob_hash);
    assert_eq!(saved["value"]["attachmentId"], attachment_id);
    assert_eq!(saved["value"]["displayName"], "brief.txt");
    assert_eq!(
        std::fs::read_to_string(&output_path).unwrap(),
        ATTACHMENT_TEXT
    );

    let blob_store = BlobStore::open(tempdir.path().join("runtime").join("blobs")).unwrap();
    let orphan = blob_store.put_bytes(b"ffi orphan ciphertext").unwrap();
    let pruned_json = unsafe {
        take_ffi_string(chaft_runtime_prune_blobs_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let pruned = serde_json::from_str::<Value>(&pruned_json).unwrap();
    let referenced = pruned["value"]["referencedBlobHashes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>();
    let removed = pruned["value"]["removedBlobHashes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(pruned["ok"], true);
    assert_eq!(pruned["value"]["workspaceCount"], 1);
    assert_eq!(pruned["value"]["referencedBlobCount"], 1);
    assert_eq!(pruned["value"]["removedBlobCount"], 1);
    assert_eq!(pruned["value"]["removedManifestCount"], 0);
    assert_eq!(pruned["value"]["removedChunkCount"], 0);
    assert!(referenced.contains(&blob_hash.as_str()));
    assert_eq!(removed, vec![orphan.hash.as_str()]);
    assert!(blob_store.has_blob(&blob_hash).unwrap());
    assert!(!blob_store.has_blob(&orphan.hash).unwrap());

    let store = EventStore::open(tempdir.path().join("runtime").join("events.db")).unwrap();
    let events_json = serde_json::to_string(
        &store
            .list_events_for_workspace(snapshot["value"]["workspaceId"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert!(!events_json.contains(ATTACHMENT_TEXT));
}

#[test]
fn portable_workspace_export_ffi_writes_archive_directly_to_disk() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let output_dir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(runtime_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Portable FFI Workspace").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created = parse_ffi_json(unsafe {
        chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        )
    });
    let workspace_id = CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let output_path = output_dir.path().join("workspace-copy.zip");
    let output_path_c = CString::new(output_path.to_string_lossy().as_bytes()).unwrap();

    let exported = parse_ffi_json(unsafe {
        chaft_export_portable_workspace_archive(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            output_path_c.as_ptr(),
        )
    });

    assert_eq!(exported["ok"], true, "{exported}");
    assert_eq!(
        exported["value"]["workspaceId"],
        workspace_id.to_str().unwrap()
    );
    assert_eq!(
        exported["value"]["outputPath"],
        output_path.to_string_lossy().as_ref()
    );
    assert_eq!(exported["value"]["schemaVersion"], 2);
    assert_eq!(exported["value"]["kind"], "chaft.portable-workspace.v2");
    assert_eq!(exported["value"]["channelCount"], 1);
    assert_eq!(exported["value"]["memberCount"], 1);
    assert!(exported["value"]["corruptEventCount"].is_null());
    assert_eq!(
        exported["value"]["storageIntegrityAssessment"],
        "not_assessed_for_privacy"
    );
    assert_eq!(
        exported["value"]["archiveSha256"].as_str().unwrap().len(),
        64
    );
    assert!(exported["value"]["archiveBytes"].as_u64().unwrap() > 0);
    let archive = std::fs::read(output_path).unwrap();
    assert!(archive.starts_with(b"PK\x03\x04"));
    assert!(archive.len() > 4);
}

#[test]
fn portable_workspace_export_ffi_rejects_null_output_before_runtime_open() {
    let data_dir = CString::new("unused-runtime").unwrap();
    let workspace_id = CString::new("wrk_portable_ffi").unwrap();

    let exported = parse_ffi_json(unsafe {
        chaft_export_portable_workspace_archive(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            std::ptr::null(),
        )
    });

    assert_eq!(exported["ok"], false);
    assert_eq!(exported["error"]["code"], "output_path");
}

#[test]
fn portable_workspace_export_ffi_maps_runtime_destination_errors() {
    let runtime_dir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(runtime_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Portable FFI Destination").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created = parse_ffi_json(unsafe {
        chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        )
    });
    let workspace_id = CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let output_path = runtime_dir.path().join("must-not-export-here.zip");
    let output_path_c = CString::new(output_path.to_string_lossy().as_bytes()).unwrap();

    let exported = parse_ffi_json(unsafe {
        chaft_export_portable_workspace_archive(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            output_path_c.as_ptr(),
        )
    });

    assert_eq!(exported["ok"], false);
    assert_eq!(
        exported["error"]["code"],
        "portable_export_destination_inside_runtime"
    );
    assert!(!output_path.exists());
}

#[test]
fn runtime_attachment_ffi_rejects_oversized_file() {
    const ATTACHMENT_FILE_MAX_BYTES: u64 = 128 * 1024 * 1024;
    let tempdir = tempfile::tempdir().unwrap();
    let attachment_path = tempdir.path().join("too-large.bin");
    let attachment_file = std::fs::File::create(&attachment_path).unwrap();
    attachment_file
        .set_len(ATTACHMENT_FILE_MAX_BYTES + 1)
        .unwrap();
    drop(attachment_file);
    let data_dir =
        CString::new(tempdir.path().join("runtime").to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Attachment Limits").unwrap();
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
    let channel_id = CString::new(created["value"]["channelId"].as_str().unwrap()).unwrap();
    let text = CString::new("oversized attachment").unwrap();
    let file_path = CString::new(attachment_path.to_string_lossy().as_bytes()).unwrap();
    let media_type = CString::new("application/octet-stream").unwrap();

    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_attachment_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            channel_id.as_ptr(),
            text.as_ptr(),
            file_path.as_ptr(),
            media_type.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();

    assert_eq!(sent["ok"], false);
    assert_eq!(sent["error"]["code"], "runtime_send_attachment_failed");
    assert!(
        sent["error"]["message"]
            .as_str()
            .unwrap()
            .contains("attachment file is too large")
    );
}

#[test]
fn runtime_direct_peer_ffi_hosts_runtime_store_and_blobs() {
    const ATTACHMENT_TEXT: &str = "hosted peer attachment plaintext";
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("hosted.txt");
    std::fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Hosted Peer", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "hosted attachment",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    drop(alice);

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap().to_owned();

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let pulled = runtime
        .block_on(bob.pull_workspace_direct(
            &DirectTransport,
            &PeerAddress {
                peer_id: PeerId(endpoint.clone()),
                endpoint: endpoint.clone(),
            },
            workspace_id.clone(),
        ))
        .unwrap();
    assert_eq!(pulled.fetched_event_ids.len(), 4);
    assert_eq!(pulled.fetched_blob_hashes.len(), 1);

    bob.import_workspace_key(exported_key).unwrap();
    let saved_path = bob_dir.path().join("saved-hosted.txt");
    bob.save_attachment_to_file(
        workspace_id,
        MessageId(sent.message_id),
        &pulled.fetched_blob_hashes[0],
        &saved_path,
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&saved_path).unwrap(),
        ATTACHMENT_TEXT
    );

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
    assert_eq!(stopped["value"]["endpoint"], endpoint);
}

#[test]
fn runtime_direct_peer_ffi_submits_and_persists_join_requests() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Join Request Host", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    drop(alice);

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap().to_owned();

    let request_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_joiner_123",
        "workspaceId": workspace_id.0,
        "deviceId": "dev_joiner_123",
        "displayName": "Joiner Person",
        "message": "Please add me"
    }))
    .unwrap();
    let endpoint_c = CString::new(endpoint.clone()).unwrap();
    let workspace_id_c = CString::new(workspace_id.0.clone()).unwrap();
    let request_payload_c = CString::new(request_payload).unwrap();
    let submitted_json = unsafe {
        take_ffi_string(chaft_runtime_submit_join_request_direct_result_json(
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            request_payload_c.as_ptr(),
        ))
    };
    let submitted = serde_json::from_str::<Value>(&submitted_json).unwrap();
    assert_eq!(submitted["ok"], true);
    assert_eq!(submitted["value"]["workspaceId"], workspace_id.0);
    assert_eq!(submitted["value"]["peerEndpoint"], endpoint);

    let resubmitted_json = unsafe {
        take_ffi_string(chaft_runtime_submit_join_request_direct_result_json(
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            request_payload_c.as_ptr(),
        ))
    };
    let resubmitted = serde_json::from_str::<Value>(&resubmitted_json).unwrap();
    assert_eq!(resubmitted["ok"], true);

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_inbox_result_json(
            alice_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    let entries = listed["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["workspaceId"], workspace_id.0);
    assert_eq!(entries[0]["entryId"], "req_joiner_123");
    let request_text = entries[0]["requestText"].as_str().unwrap();
    let request_value = serde_json::from_str::<Value>(request_text).unwrap();
    assert_eq!(request_value["deviceId"], "dev_joiner_123");
    assert_eq!(request_value["displayName"], "Joiner Person");

    let entry_id = CString::new(entries[0]["entryId"].as_str().unwrap()).unwrap();
    let acked_json = unsafe {
        take_ffi_string(chaft_runtime_ack_join_request_inbox_entry_result_json(
            alice_dir_c.as_ptr(),
            entry_id.as_ptr(),
        ))
    };
    let acked = serde_json::from_str::<Value>(&acked_json).unwrap();
    assert_eq!(acked["ok"], true);
    assert_eq!(
        acked["value"]["entryId"],
        entries[0]["entryId"].as_str().unwrap()
    );

    let relisted_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_inbox_result_json(
            alice_dir_c.as_ptr(),
            10,
        ))
    };
    let relisted = serde_json::from_str::<Value>(&relisted_json).unwrap();
    assert_eq!(relisted["ok"], true);
    assert_eq!(relisted["value"]["entries"].as_array().unwrap().len(), 0);

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
}
