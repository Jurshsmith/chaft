use super::*;

#[test]
fn version_is_static_c_string() {
    let version = unsafe { CStr::from_ptr(chaft_core_version()) }
        .to_str()
        .unwrap();

    assert_eq!(version, "0.1.0");
}

#[test]
fn ffi_export_contract_matches_declared_symbols() {
    assert_eq!(
        actual_ffi_export_symbols(),
        contracted_ffi_export_symbols(),
        "update bindings/ffi/ffi-exports.txt for intentional desktop ABI changes"
    );
}

#[test]
fn ffi_json_contract_snapshot_matches_declared_shapes() {
    let mut contract = Map::new();
    let (workspace_id, events) = sample_events();
    let workspace_id_c = CString::new(workspace_id.0).unwrap();
    let events_json = CString::new(serde_json::to_string(&events).unwrap()).unwrap();

    insert_contract_shape(
        &mut contract,
        "chaft_demo_workspace_snapshot_json",
        parse_ffi_json(chaft_demo_workspace_snapshot_json()),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_workspace_snapshot_from_events_result_json.ok",
        parse_ffi_json(unsafe {
            chaft_workspace_snapshot_from_events_result_json(
                workspace_id_c.as_ptr(),
                events_json.as_ptr(),
            )
        }),
    );
    let invalid_events_json = CString::new("not-json").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_workspace_snapshot_from_events_result_json.error",
        parse_ffi_json(unsafe {
            chaft_workspace_snapshot_from_events_result_json(
                workspace_id_c.as_ptr(),
                invalid_events_json.as_ptr(),
            )
        }),
    );

    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let draft_payload = c"{\"text\":{\"wrk_demo::chn_general\":\"Private draft\"}}";
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_save_desktop_drafts_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_save_desktop_drafts_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                draft_payload.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_load_desktop_drafts_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_load_desktop_drafts_result_json(data_dir.as_ptr(), std::ptr::null())
        }),
    );
    let workspace_name = CString::new("FFI Contract Workspace").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created = parse_ffi_json(unsafe {
        chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        )
    });
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_create_workspace_result_json",
        created.clone(),
    );
    let policy_tempdir = tempfile::tempdir().unwrap();
    let policy_data_dir = CString::new(policy_tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let request_access_policy = CString::new("request_access").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_create_workspace_with_access_policy_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_create_workspace_with_access_policy_result_json(
                policy_data_dir.as_ptr(),
                std::ptr::null(),
                workspace_name.as_ptr(),
                channel_name.as_ptr(),
                request_access_policy.as_ptr(),
            )
        }),
    );
    let runtime_workspace_id =
        CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let runtime_channel_id = CString::new(created["value"]["channelId"].as_str().unwrap()).unwrap();
    let portable_export_dir = tempfile::tempdir().unwrap();
    let portable_export_path = portable_export_dir.path().join("workspace-copy.zip");
    let portable_export_path_c =
        CString::new(portable_export_path.to_string_lossy().as_bytes()).unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_export_portable_workspace_archive",
        parse_ffi_json(unsafe {
            chaft_export_portable_workspace_archive(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                portable_export_path_c.as_ptr(),
            )
        }),
    );
    let scoped_path = portable_export_dir.path().join("room-messages.zip");
    let scoped_path_c = CString::new(scoped_path.to_string_lossy().as_bytes()).unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_export_portable_workspace_archive_with_options",
        parse_ffi_json(unsafe {
            chaft_export_portable_workspace_archive_with_options(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                scoped_path_c.as_ptr(),
                false,
                false,
            )
        }),
    );

    insert_contract_shape(
        &mut contract,
        "chaft_runtime_device_id_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_device_id_result_json(data_dir.as_ptr(), std::ptr::null())
        }),
    );
    let display_name = CString::new("Contract Device").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_update_device_profile_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_update_device_profile_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                display_name.as_ptr(),
            )
        }),
    );
    let avatar_id = CString::new("relay-v1:g00:p00:c00").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_update_device_profile_with_avatar_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_update_device_profile_with_avatar_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                display_name.as_ptr(),
                avatar_id.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_update_local_person_profile_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_update_local_person_profile_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                display_name.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_update_local_person_profile_with_avatar_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_update_local_person_profile_with_avatar_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                display_name.as_ptr(),
                avatar_id.as_ptr(),
            )
        }),
    );
    let discoverable_policy = CString::new("discoverable").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_update_workspace_access_policy_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_update_workspace_access_policy_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                discoverable_policy.as_ptr(),
            )
        }),
    );
    let message_text = CString::new("contract message search-token").unwrap();
    let sent = parse_ffi_json(unsafe {
        chaft_runtime_send_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            runtime_workspace_id.as_ptr(),
            runtime_channel_id.as_ptr(),
            message_text.as_ptr(),
        )
    });
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_send_message_result_json",
        sent.clone(),
    );
    let reply_to = CString::new(sent["value"]["messageId"].as_str().unwrap()).unwrap();
    let reply_text = CString::new("contract reply").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_send_message_reply_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_send_message_reply_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                runtime_channel_id.as_ptr(),
                reply_to.as_ptr(),
                reply_text.as_ptr(),
            )
        }),
    );
    let ops_channel_name = CString::new("contract-ops").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_create_channel_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_create_channel_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                ops_channel_name.as_ptr(),
                false,
            )
        }),
    );

    insert_contract_shape(
        &mut contract,
        "chaft_runtime_list_workspaces_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_list_workspaces_result_json(data_dir.as_ptr(), std::ptr::null())
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_list_workspace_page_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_list_workspace_page_result_json(data_dir.as_ptr(), std::ptr::null(), 0, 8)
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_list_workspace_member_page_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_list_workspace_member_page_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                0,
                8,
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_list_workspace_channel_page_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_list_workspace_channel_page_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                0,
                8,
            )
        }),
    );
    let channel_query = CString::new("contract").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_search_workspace_channels_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_search_workspace_channels_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                channel_query.as_ptr(),
                8,
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json",
        parse_ffi_json(unsafe {
            chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                8,
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_decrypted_workspace_snapshot_from_runtime_window_result_json",
        parse_ffi_json(unsafe {
            chaft_decrypted_workspace_snapshot_from_runtime_window_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                0,
                8,
            )
        }),
    );
    let search_query = CString::new("search-token").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_search_workspace_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_search_workspace_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                search_query.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_workspace_publish_queue_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_workspace_publish_queue_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_workspace_storage_health_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_workspace_storage_health_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
            )
        }),
    );
    let peer_endpoint_id = CString::new("contract-desktop").unwrap();
    let peer_endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let peer_transport = CString::new("direct-tcp").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_publish_peer_endpoint_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_publish_peer_endpoint_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                peer_endpoint_id.as_ptr(),
                peer_endpoint.as_ptr(),
                peer_transport.as_ptr(),
                true,
                false,
                0,
            )
        }),
    );
    let capability_endpoint_id = CString::new("contract-replica").unwrap();
    let replica_storage_class = CString::new("full_history_with_blobs").unwrap();
    let replica_retention_hint = CString::new("30d").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                capability_endpoint_id.as_ptr(),
                peer_endpoint.as_ptr(),
                peer_transport.as_ptr(),
                true,
                false,
                0,
                replica_storage_class.as_ptr(),
                replica_retention_hint.as_ptr(),
            )
        }),
    );
    let unsupported_peer = CString::new("central://example.invalid").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_backup_workspace_direct_result_json.error",
        parse_ffi_json(unsafe {
            chaft_runtime_backup_workspace_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                unsupported_peer.as_ptr(),
            )
        }),
    );
    let direct_event_id = CString::new(sent["value"]["eventId"].as_str().unwrap()).unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_publish_event_with_trust_snapshot_direct_result_json.error",
        parse_ffi_json(unsafe {
            chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                direct_event_id.as_ptr(),
                unsupported_peer.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_publish_workspace_direct_result_json.error",
        parse_ffi_json(unsafe {
            chaft_runtime_publish_workspace_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                unsupported_peer.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_pull_workspace_direct_result_json.error",
        parse_ffi_json(unsafe {
            chaft_runtime_pull_workspace_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                unsupported_peer.as_ptr(),
            )
        }),
    );
    let retry_peers = CString::new("127.0.0.1:7777;127.0.0.1:7778").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_retry_blob_transfers_direct_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_retry_blob_transfers_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                retry_peers.as_ptr(),
            )
        }),
    );
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_direct_peer = parse_ffi_json(unsafe {
        chaft_runtime_start_direct_peer_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            listen.as_ptr(),
        )
    });
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_start_direct_peer_result_json",
        started_direct_peer.clone(),
    );
    let hosted_endpoint = CString::new(
        started_direct_peer["value"]["endpoint"]
            .as_str()
            .unwrap_or_else(|| panic!("failed to start contract peer: {started_direct_peer}")),
    )
    .unwrap();
    let contract_join_request = CString::new(
        serde_json::to_string(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": "req_contract_direct",
            "workspaceId": runtime_workspace_id.to_str().unwrap(),
            "deviceId": "dev_contract_joiner",
            "displayName": "Contract Joiner"
        }))
        .unwrap(),
    )
    .unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_submit_join_request_direct_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_submit_join_request_direct_result_json(
                hosted_endpoint.as_ptr(),
                runtime_workspace_id.as_ptr(),
                contract_join_request.as_ptr(),
            )
        }),
    );
    let hosted_peer_id =
        CString::new(started_direct_peer["value"]["peerId"].as_str().unwrap()).unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_stop_direct_peer_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_stop_direct_peer_result_json(hosted_peer_id.as_ptr())
        }),
    );
    let inbox_dir = tempdir.path().join("join-request-inbox");
    std::fs::create_dir_all(&inbox_dir).unwrap();
    std::fs::write(
        inbox_dir.join("req_contract_file.json"),
        serde_json::to_vec_pretty(&json!({
            "schemaVersion": 1,
            "entryId": "req_contract_file",
            "workspaceId": runtime_workspace_id.to_str().unwrap(),
            "receivedAtUnixMs": 1_700_000_000_000_u64,
            "requestText": serde_json::to_string(&json!({
                "kind": "chaft.workspace-join-request.v1",
                "schemaVersion": 1,
                "requestId": "req_contract_file",
                "workspaceId": runtime_workspace_id.to_str().unwrap(),
                "deviceId": "dev_contract_joiner",
                "displayName": "Contract Joiner"
            })).unwrap()
        }))
        .unwrap(),
    )
    .unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_list_join_request_inbox_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_list_join_request_inbox_result_json(data_dir.as_ptr(), 10)
        }),
    );
    let inbox_entry_id = CString::new("req_contract_file").unwrap();
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_ack_join_request_inbox_entry_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_ack_join_request_inbox_entry_result_json(
                data_dir.as_ptr(),
                inbox_entry_id.as_ptr(),
            )
        }),
    );
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_sync_workspace_direct_result_json.error",
        parse_ffi_json(unsafe {
            chaft_runtime_sync_workspace_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                unsupported_peer.as_ptr(),
            )
        }),
    );

    let reaction = c"✅";
    let added_reaction = parse_ffi_json(unsafe {
        chaft_runtime_add_reaction_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            runtime_workspace_id.as_ptr(),
            reply_to.as_ptr(),
            reaction.as_ptr(),
        )
    });
    assert_eq!(added_reaction["ok"], true);
    insert_contract_shape(
        &mut contract,
        "chaft_runtime_workspace_message_reactions_result_json",
        parse_ffi_json(unsafe {
            chaft_runtime_workspace_message_reactions_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                runtime_workspace_id.as_ptr(),
                runtime_channel_id.as_ptr(),
                reply_to.as_ptr(),
                0,
            )
        }),
    );

    let actual = Value::Object(contract);
    if std::env::var_os("CHAFT_UPDATE_FFI_JSON_CONTRACT").is_some() {
        let snapshot_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ffi-json-contract.snapshot.json");
        std::fs::write(
            snapshot_path,
            format!("{}\n", serde_json::to_string_pretty(&actual).unwrap()),
        )
        .unwrap();
        return;
    }
    let expected =
        serde_json::from_str::<Value>(include_str!("../../ffi-json-contract.snapshot.json"))
            .unwrap();
    if actual != expected {
        panic!(
            "FFI JSON contract changed; update bindings/ffi/ffi-json-contract.snapshot.json for intentional desktop API changes\n{}",
            serde_json::to_string_pretty(&actual).unwrap()
        );
    }
}

#[test]
fn demo_snapshot_returns_plain_workspace_snapshot_json() {
    let json = unsafe { take_ffi_string(chaft_demo_workspace_snapshot_json()) };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["workspaceId"], "wrk_demo");
    assert_eq!(value["channelCount"], 4);
    assert_eq!(value["profileCount"], 1);
    assert_eq!(value["memberCount"], 1);
    assert_eq!(value["keyPackageCount"], 1);
    assert_eq!(value["peerEndpointCount"], 0);
    assert_eq!(value["channels"][0]["channelId"], "chn_general");
    assert_eq!(value["members"][0]["displayName"], "Mira");
    assert_eq!(value["timeline"][0]["kind"], "encrypted_message");
}

#[test]
fn runtime_detect_compromise_ffi_reports_local_rotation_trigger() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Signals", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "ffi signal before tamper",
        )
        .unwrap();
    let mut forged = runtime
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    let event_store_path = runtime.paths().event_store.clone();
    drop(runtime);

    EventStore::open(event_store_path)
        .unwrap()
        .append_event(&forged)
        .unwrap();

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id).unwrap();
    let report_json = unsafe {
        take_ffi_string(chaft_runtime_detect_compromise_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let report = serde_json::from_str::<Value>(&report_json).unwrap();
    assert_eq!(report["ok"], true);
    assert_eq!(report["value"]["hasSignals"], true);
    assert_eq!(report["value"]["signalCount"], 1);
    assert_eq!(report["value"]["localDeviceSignalCount"], 1);
    assert_eq!(report["value"]["shouldRotateLocalSecretState"], true);
    assert_eq!(
        report["value"]["recommendedAction"],
        "rotate_workspace_for_suspected_compromise"
    );
    assert_eq!(report["value"]["signals"][0]["eventId"], forged.event_id.0);

    let response_json = unsafe {
        take_ffi_string(chaft_runtime_respond_compromise_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let response = serde_json::from_str::<Value>(&response_json).unwrap();
    assert_eq!(response["ok"], true);
    assert_eq!(response["value"]["rotatedLocalSecretState"], true);
    assert_eq!(
        response["value"]["actionTaken"],
        "rotate_workspace_for_suspected_compromise"
    );
    assert_eq!(
        response["value"]["respondedSignalEventIds"],
        Value::Array(vec![Value::String(forged.event_id.0.clone())])
    );

    let second_response_json = unsafe {
        take_ffi_string(chaft_runtime_respond_compromise_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let second_response = serde_json::from_str::<Value>(&second_response_json).unwrap();
    assert_eq!(second_response["ok"], true);
    assert_eq!(second_response["value"]["rotatedLocalSecretState"], false);
    assert_eq!(
        second_response["value"]["skippedReason"],
        "local_signals_already_handled"
    );
}

#[test]
fn runtime_identity_passphrase_ffi_cache_unlocks_without_environment() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let passphrase = CString::new("cache unlock passphrase").unwrap();
    let wrong_passphrase = CString::new("wrong cache unlock passphrase").unwrap();
    let workspace_name = CString::new("Chaft Locked Runtime").unwrap();
    let channel_name = CString::new("general").unwrap();

    assert!(unsafe {
        chaft_runtime_set_identity_passphrase(data_dir.as_ptr(), passphrase.as_ptr())
    });

    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);

    let direct_open_error = LocalRuntime::open(tempdir.path(), None)
        .err()
        .expect("encrypted runtime should require a passphrase");
    assert!(
        direct_open_error
            .to_string()
            .contains("encrypted identity passphrase is required")
    );

    assert!(unsafe { chaft_runtime_clear_identity_passphrase(data_dir.as_ptr()) });
    assert!(unsafe {
        chaft_runtime_set_identity_passphrase(data_dir.as_ptr(), wrong_passphrase.as_ptr())
    });

    let wrong_device_json = unsafe {
        take_ffi_string(chaft_runtime_device_id_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let wrong_device = serde_json::from_str::<Value>(&wrong_device_json).unwrap();
    assert_eq!(wrong_device["ok"], false);
    assert!(
        wrong_device["error"]["message"]
            .as_str()
            .unwrap()
            .contains("authenticated decryption failed")
    );

    assert!(unsafe {
        chaft_runtime_set_identity_passphrase(data_dir.as_ptr(), passphrase.as_ptr())
    });

    let device_json = unsafe {
        take_ffi_string(chaft_runtime_device_id_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let device = serde_json::from_str::<Value>(&device_json).unwrap();
    assert_eq!(device["ok"], true);
    assert!(
        device["value"]["deviceId"]
            .as_str()
            .unwrap()
            .starts_with("dev_")
    );

    assert!(unsafe { chaft_runtime_clear_identity_passphrase(data_dir.as_ptr()) });
    let cleared_device_json = unsafe {
        take_ffi_string(chaft_runtime_device_id_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
        ))
    };
    let cleared_device = serde_json::from_str::<Value>(&cleared_device_json).unwrap();
    assert_eq!(cleared_device["ok"], false);
    assert!(
        cleared_device["error"]["message"]
            .as_str()
            .unwrap()
            .contains("encrypted identity passphrase is required")
    );
}

#[test]
fn runtime_bounded_workspace_invite_ffi_exposes_capacity_and_preserves_safe_defaults() {
    assert_eq!(chaft_types::WORKSPACE_INVITE_MAX_CLAIMS, 100);

    let admin_dir = tempfile::tempdir().unwrap();
    let admin_dir_c = CString::new(admin_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Bounded FFI Workspace").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();
    let workspace_id_c = CString::new(workspace_id).unwrap();
    let invite_label = CString::new("Launch team").unwrap();
    let role = CString::new("member").unwrap();
    let empty = CString::new("").unwrap();

    let bounded_json = unsafe {
        take_ffi_string(
            chaft_runtime_create_workspace_invite_with_max_claims_result_json(
                admin_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                invite_label.as_ptr(),
                role.as_ptr(),
                chaft_types::WORKSPACE_INVITE_MAX_CLAIMS,
                empty.as_ptr(),
                empty.as_ptr(),
                empty.as_ptr(),
            ),
        )
    };
    let bounded = serde_json::from_str::<Value>(&bounded_json).unwrap();
    assert_eq!(bounded["ok"], true);
    assert_eq!(
        bounded["value"]["artifact"]["maxClaims"],
        chaft_types::WORKSPACE_INVITE_MAX_CLAIMS
    );
    let bounded_invite_id = bounded["value"]["inviteId"].as_str().unwrap();

    let snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
    assert_eq!(snapshot["ok"], true);
    let bounded_snapshot = snapshot["value"]["invites"]
        .as_array()
        .unwrap()
        .iter()
        .find(|invite| invite["inviteId"].as_str() == Some(bounded_invite_id))
        .unwrap();
    assert_eq!(
        bounded_snapshot["maxClaims"],
        chaft_types::WORKSPACE_INVITE_MAX_CLAIMS
    );
    assert_eq!(bounded_snapshot["claimCount"], 0);
    assert_eq!(
        bounded_snapshot["remainingClaims"],
        chaft_types::WORKSPACE_INVITE_MAX_CLAIMS
    );
    assert_eq!(bounded_snapshot["claimable"], true);

    let one_use_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_invite_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            invite_label.as_ptr(),
            role.as_ptr(),
            empty.as_ptr(),
            empty.as_ptr(),
            empty.as_ptr(),
        ))
    };
    let one_use = serde_json::from_str::<Value>(&one_use_json).unwrap();
    assert_eq!(one_use["ok"], true);
    assert_eq!(one_use["value"]["artifact"]["maxClaims"], 1);

    let normalized_json = unsafe {
        take_ffi_string(
            chaft_runtime_create_workspace_invite_with_max_claims_result_json(
                admin_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                invite_label.as_ptr(),
                role.as_ptr(),
                0,
                empty.as_ptr(),
                empty.as_ptr(),
                empty.as_ptr(),
            ),
        )
    };
    let normalized = serde_json::from_str::<Value>(&normalized_json).unwrap();
    assert_eq!(normalized["ok"], true);
    assert_eq!(normalized["value"]["artifact"]["maxClaims"], 1);

    let excessive_json = unsafe {
        take_ffi_string(
            chaft_runtime_create_workspace_invite_with_max_claims_result_json(
                admin_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                invite_label.as_ptr(),
                role.as_ptr(),
                chaft_types::WORKSPACE_INVITE_MAX_CLAIMS + 1,
                empty.as_ptr(),
                empty.as_ptr(),
                empty.as_ptr(),
            ),
        )
    };
    let excessive = serde_json::from_str::<Value>(&excessive_json).unwrap();
    assert_eq!(excessive["ok"], false);
    assert_eq!(
        excessive["error"]["code"],
        "runtime_create_workspace_invite_failed"
    );
    assert!(
        excessive["error"]["message"]
            .as_str()
            .unwrap()
            .contains("workspace invite claims")
    );
}

#[test]
fn runtime_claimable_workspace_invite_ffi_round_trips_device_bound_access() {
    let admin_dir = tempfile::tempdir().unwrap();
    let invitee_dir = tempfile::tempdir().unwrap();
    let admin_dir_c = CString::new(admin_dir.path().to_string_lossy().as_bytes()).unwrap();
    let invitee_dir_c = CString::new(invitee_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Claimable FFI Workspace").unwrap();
    let channel_name = CString::new("general").unwrap();

    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap();

    let workspace_id_c = CString::new(workspace_id).unwrap();
    let invite_label = CString::new("Bob").unwrap();
    let role = CString::new("member").unwrap();
    let empty = CString::new("").unwrap();
    let sync_expectation = CString::new("history_after_claim").unwrap();
    let invite_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_invite_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            invite_label.as_ptr(),
            role.as_ptr(),
            empty.as_ptr(),
            empty.as_ptr(),
            sync_expectation.as_ptr(),
        ))
    };
    let invite = serde_json::from_str::<Value>(&invite_json).unwrap();
    assert_eq!(invite["ok"], true);
    let artifact = invite["value"]["artifact"].clone();
    assert_eq!(artifact["kind"], "chaft.workspace-invite.v2");
    let artifact_text = serde_json::to_string(&artifact).unwrap();
    assert!(!artifact_text.contains("workspaceKey"));
    assert!(!artifact_text.contains("aes256GcmSivKey"));

    let artifact_c = CString::new(artifact_text).unwrap();
    let invitee_name = CString::new("Bob Rivera").unwrap();
    let claim_json = unsafe {
        take_ffi_string(chaft_runtime_prepare_workspace_invite_claim_result_json(
            invitee_dir_c.as_ptr(),
            std::ptr::null(),
            artifact_c.as_ptr(),
            invitee_name.as_ptr(),
            empty.as_ptr(),
            empty.as_ptr(),
        ))
    };
    let claim = serde_json::from_str::<Value>(&claim_json).unwrap();
    assert_eq!(claim["ok"], true);
    assert_eq!(claim["value"]["kind"], "chaft.workspace-invite-claim.v1");

    let claim_c = CString::new(serde_json::to_string(&claim["value"]).unwrap()).unwrap();
    let claimed_json = unsafe {
        take_ffi_string(chaft_runtime_claim_workspace_invite_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            claim_c.as_ptr(),
        ))
    };
    let claimed = serde_json::from_str::<Value>(&claimed_json).unwrap();
    assert_eq!(claimed["ok"], true);
    assert_eq!(
        claimed["value"]["response"]["kind"],
        "chaft.workspace-invite-response.v1"
    );

    let response_c =
        CString::new(serde_json::to_string(&claimed["value"]["response"]).unwrap()).unwrap();
    let imported_json = unsafe {
        take_ffi_string(chaft_runtime_import_workspace_invite_response_result_json(
            invitee_dir_c.as_ptr(),
            std::ptr::null(),
            response_c.as_ptr(),
        ))
    };
    let imported = serde_json::from_str::<Value>(&imported_json).unwrap();
    assert_eq!(imported["ok"], true);
    assert_eq!(imported["value"]["workspaceId"], workspace_id);
}

#[test]
fn runtime_two_claim_invite_delivers_post_join_message_to_both_invitees_direct() {
    runtime_two_claim_invite_delivers_post_join_message_to_both_invitees(false);
}

#[test]
fn runtime_two_claim_invite_delivers_post_join_message_to_both_invitees_iroh() {
    runtime_two_claim_invite_delivers_post_join_message_to_both_invitees(true);
}

fn runtime_two_claim_invite_delivers_post_join_message_to_both_invitees(use_iroh: bool) {
    let owner_dir = tempfile::tempdir().unwrap();
    let first_invitee_dir = tempfile::tempdir().unwrap();
    let second_invitee_dir = tempfile::tempdir().unwrap();
    let owner_dir_c = CString::new(owner_dir.path().to_string_lossy().as_bytes()).unwrap();
    let first_invitee_dir_c =
        CString::new(first_invitee_dir.path().to_string_lossy().as_bytes()).unwrap();
    let second_invitee_dir_c =
        CString::new(second_invitee_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Three-device FFI Workspace").unwrap();
    let channel_name = CString::new("general").unwrap();

    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            owner_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap().to_owned();
    let channel_id = created["value"]["channelId"].as_str().unwrap().to_owned();
    let workspace_id_c = CString::new(workspace_id.clone()).unwrap();
    let channel_id_c = CString::new(channel_id.clone()).unwrap();
    let invite_label = CString::new("Development teammates").unwrap();
    let role = CString::new("member").unwrap();
    let empty = CString::new("").unwrap();
    let sync_expectation = CString::new("history_after_claim").unwrap();

    let invite_json = unsafe {
        take_ffi_string(
            chaft_runtime_create_workspace_invite_with_max_claims_result_json(
                owner_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                invite_label.as_ptr(),
                role.as_ptr(),
                2,
                empty.as_ptr(),
                empty.as_ptr(),
                sync_expectation.as_ptr(),
            ),
        )
    };
    let invite = serde_json::from_str::<Value>(&invite_json).unwrap();
    assert_eq!(invite["ok"], true);
    assert_eq!(invite["value"]["artifact"]["maxClaims"], 2);
    let artifact_text = serde_json::to_string(&invite["value"]["artifact"]).unwrap();

    let invitees = [
        (&first_invitee_dir_c, "Second device"),
        (&second_invitee_dir_c, "Third device"),
    ];
    let mut invitee_device_ids = Vec::new();
    for &(invitee_dir, display_name) in &invitees {
        let artifact_c = CString::new(artifact_text.clone()).unwrap();
        let display_name_c = CString::new(display_name).unwrap();
        let claim_json = unsafe {
            take_ffi_string(chaft_runtime_prepare_workspace_invite_claim_result_json(
                invitee_dir.as_ptr(),
                std::ptr::null(),
                artifact_c.as_ptr(),
                display_name_c.as_ptr(),
                empty.as_ptr(),
                empty.as_ptr(),
            ))
        };
        let claim = serde_json::from_str::<Value>(&claim_json).unwrap();
        assert_eq!(claim["ok"], true);
        assert_eq!(claim["value"]["kind"], "chaft.workspace-invite-claim.v1");
        invitee_device_ids.push(claim["value"]["deviceId"].as_str().unwrap().to_owned());

        let claim_c = CString::new(serde_json::to_string(&claim["value"]).unwrap()).unwrap();
        let approved_json = unsafe {
            take_ffi_string(chaft_runtime_claim_workspace_invite_result_json(
                owner_dir_c.as_ptr(),
                std::ptr::null(),
                claim_c.as_ptr(),
            ))
        };
        let approved = serde_json::from_str::<Value>(&approved_json).unwrap();
        assert_eq!(approved["ok"], true);
        assert_eq!(approved["value"]["workspaceId"], workspace_id);

        let response_c =
            CString::new(serde_json::to_string(&approved["value"]["response"]).unwrap()).unwrap();
        let imported_json = unsafe {
            take_ffi_string(chaft_runtime_import_workspace_invite_response_result_json(
                invitee_dir.as_ptr(),
                std::ptr::null(),
                response_c.as_ptr(),
            ))
        };
        let imported = serde_json::from_str::<Value>(&imported_json).unwrap();
        assert_eq!(imported["ok"], true);
        assert_eq!(imported["value"]["workspaceId"], workspace_id);
    }

    let message_text = "post-join message for every invited device";
    let message_text_c = CString::new(message_text).unwrap();
    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            owner_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            message_text_c.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();
    assert_eq!(sent["ok"], true);
    let message_id = sent["value"]["messageId"].as_str().unwrap().to_owned();

    let listen = CString::new("127.0.0.1:0").unwrap();
    let peer_json = unsafe {
        if use_iroh {
            take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
                owner_dir_c.as_ptr(),
                std::ptr::null(),
            ))
        } else {
            take_ffi_string(chaft_runtime_start_direct_peer_result_json(
                owner_dir_c.as_ptr(),
                std::ptr::null(),
                listen.as_ptr(),
            ))
        }
    };
    let peer = serde_json::from_str::<Value>(&peer_json).unwrap();
    assert_eq!(peer["ok"], true);
    let peer_id = peer["value"]["peerId"].as_str().unwrap().to_owned();
    let peer_endpoint = peer["value"]["endpoint"].as_str().unwrap().to_owned();
    assert_eq!(peer_endpoint.starts_with("iroh://"), use_iroh);
    let peer_endpoint_c = CString::new(peer_endpoint).unwrap();

    for (index, &(invitee_dir, display_name)) in invitees.iter().enumerate() {
        let synced_json = unsafe {
            take_ffi_string(chaft_runtime_sync_workspace_direct_result_json(
                invitee_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                peer_endpoint_c.as_ptr(),
            ))
        };
        let synced = serde_json::from_str::<Value>(&synced_json).unwrap();
        assert_eq!(synced["ok"], true);
        assert!(
            synced["value"]["pulled"]["fetchedEventCount"]
                .as_u64()
                .unwrap()
                > 0
        );
        assert_eq!(
            synced["value"]["pulled"]["inviteProfileEventCount"], 3,
            "each FFI call reopens the runtime, so this also covers restart-before-pull durability"
        );
        assert_eq!(
            synced["value"]["pulled"]["inviteProfileEventIds"]
                .as_array()
                .unwrap()
                .len(),
            3
        );

        let snapshot_json = unsafe {
            take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
                invitee_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
            ))
        };
        let snapshot = serde_json::from_str::<Value>(&snapshot_json).unwrap();
        assert_eq!(snapshot["ok"], true);
        assert!(
            snapshot["value"]["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .any(|profile| {
                    profile["deviceId"].as_str() == Some(invitee_device_ids[index].as_str())
                        && profile["displayName"].as_str() == Some(display_name)
                })
        );
        assert!(
            snapshot["value"]["members"]
                .as_array()
                .unwrap()
                .iter()
                .any(|member| {
                    member["deviceId"].as_str() == Some(invitee_device_ids[index].as_str())
                        && member["displayName"].as_str() == Some(display_name)
                })
        );
        assert!(
            snapshot["value"]["timeline"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| {
                    item["messageId"].as_str() == Some(message_id.as_str())
                        && item["channelId"].as_str() == Some(channel_id.as_str())
                        && item["body"].as_str() == Some(message_text)
                })
        );
    }

    let named_message = "message from the named second device";
    let named_message_c = CString::new(named_message).unwrap();
    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            first_invitee_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            channel_id_c.as_ptr(),
            named_message_c.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();
    assert_eq!(sent["ok"], true);
    let named_message_id = sent["value"]["messageId"].as_str().unwrap().to_owned();

    for invitee_dir in [&first_invitee_dir_c, &second_invitee_dir_c] {
        let synced_json = unsafe {
            take_ffi_string(chaft_runtime_sync_workspace_direct_result_json(
                invitee_dir.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                peer_endpoint_c.as_ptr(),
            ))
        };
        let synced = serde_json::from_str::<Value>(&synced_json).unwrap();
        assert_eq!(synced["ok"], true);
        assert_eq!(
            synced["value"]["pulled"]["inviteProfileEventCount"], 0,
            "profile finalization must be idempotent"
        );
    }

    let third_snapshot_json = unsafe {
        take_ffi_string(chaft_decrypted_workspace_snapshot_from_runtime_result_json(
            second_invitee_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
        ))
    };
    let third_snapshot = serde_json::from_str::<Value>(&third_snapshot_json).unwrap();
    assert_eq!(third_snapshot["ok"], true);
    let named_timeline_item = third_snapshot["value"]["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["messageId"].as_str() == Some(named_message_id.as_str()))
        .expect("third device receives the second device's message");
    assert_eq!(named_timeline_item["body"], named_message);
    assert_eq!(named_timeline_item["authorDeviceId"], invitee_device_ids[0]);
    assert_eq!(named_timeline_item["authorDisplayName"], "Second device");

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
}
