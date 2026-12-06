use super::*;

#[test]
fn snapshot_from_events_returns_result_envelope() {
    let (workspace_id, events) = sample_events();
    let workspace_id = CString::new(workspace_id.0).unwrap();
    let events_json = CString::new(serde_json::to_string(&events).unwrap()).unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["name"], "Chaft FFI");
    assert_eq!(value["value"]["channels"][0]["channelId"], "chn_general");
    assert_eq!(value["value"]["timeline"][0]["kind"], "encrypted_message");
    assert!(value["error"].is_null());
}

#[test]
fn snapshot_from_events_reports_invalid_json() {
    let workspace_id = CString::new("wrk_test").unwrap();
    let events_json = CString::new("not-json").unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "invalid_events_json");
}

#[test]
fn snapshot_from_events_rejects_oversized_events_json_before_parse() {
    let workspace_id = CString::new("wrk_test").unwrap();
    let events_json = CString::new("x".repeat(WORKSPACE_EVENTS_JSON_MAX_BYTES + 1)).unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "events_json_too_large");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("events JSON is too large")
    );
}

#[test]
fn ffi_reader_rejects_oversized_identifier_fields() {
    let cases = [
        (
            "workspace_id",
            WORKSPACE_ID_MAX_BYTES,
            "workspace_id_too_large",
        ),
        ("channel_id", CHANNEL_ID_MAX_BYTES, "channel_id_too_large"),
        ("message_id", MESSAGE_ID_MAX_BYTES, "message_id_too_large"),
        (
            "reply_to_message_id",
            MESSAGE_ID_MAX_BYTES,
            "message_id_too_large",
        ),
        ("event_id", EVENT_ID_MAX_BYTES, "event_id_too_large"),
        ("source_event_id", EVENT_ID_MAX_BYTES, "event_id_too_large"),
        ("device_id", DEVICE_ID_MAX_BYTES, "device_id_too_large"),
        (
            "key_package_id",
            DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
            "key_package_id_too_large",
        ),
    ];

    for (field_name, max_bytes, expected_code) in cases {
        let value = CString::new("x".repeat(max_bytes + 1)).unwrap();
        let error = read_c_string(value.as_ptr(), field_name).unwrap_err();
        assert_eq!(error.code, expected_code);
        assert!(
            error
                .message
                .contains(&format!("{} bytes, max {}", max_bytes + 1, max_bytes)),
            "unexpected error message for {field_name}: {}",
            error.message
        );
    }
}

#[test]
fn ffi_id_args_trim_required_values() {
    let canonical_event_id = format!("evt_{}", "1".repeat(64));

    assert_eq!(
        ffi_workspace_id_arg("  wrk_ffi  ".to_owned()).unwrap(),
        "wrk_ffi"
    );
    assert_eq!(
        ffi_channel_id_arg("  chn_ffi  ".to_owned()).unwrap(),
        "chn_ffi"
    );
    assert_eq!(
        ffi_message_id_arg("  msg_ffi  ".to_owned()).unwrap(),
        "msg_ffi"
    );
    assert_eq!(
        ffi_device_id_arg("  dev_ffi  ".to_owned()).unwrap(),
        "dev_ffi"
    );
    assert_eq!(
        ffi_device_key_package_id_arg("  dkp_ffi  ".to_owned()).unwrap(),
        "dkp_ffi"
    );
    assert_eq!(
        ffi_event_id_arg(format!("  {canonical_event_id}  ")).unwrap(),
        canonical_event_id
    );
}

#[test]
fn ffi_id_args_reject_blank_required_values() {
    let cases = [
        (
            ffi_workspace_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "workspace_id_required",
        ),
        (
            ffi_channel_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "channel_id_required",
        ),
        (
            ffi_message_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "message_id_required",
        ),
        (
            ffi_device_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "device_id_required",
        ),
        (
            ffi_device_key_package_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "key_package_id_required",
        ),
        (
            ffi_event_id_arg(" \t\n ".to_owned()).unwrap_err(),
            "event_id_required",
        ),
    ];

    for (error, expected_code) in cases {
        assert_eq!(error.code, expected_code);
    }
}

#[test]
fn ffi_optional_id_args_apply_selector_rules() {
    let canonical_event_id = format!("evt_{}", "2".repeat(64));

    assert!(ffi_optional_message_id_arg(None).unwrap().is_none());
    assert!(
        ffi_optional_message_id_arg(Some(" \t\n ".to_owned()))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        ffi_optional_message_id_arg(Some("  msg_reply  ".to_owned()))
            .unwrap()
            .unwrap()
            .0,
        "msg_reply"
    );

    assert!(ffi_optional_event_id_arg(None).unwrap().is_none());
    assert_eq!(
        ffi_optional_event_id_arg(Some(format!("  {canonical_event_id}  ")))
            .unwrap()
            .unwrap()
            .0,
        canonical_event_id
    );
    assert_eq!(
        ffi_optional_event_id_arg(Some("evt_NOT_CANONICAL".to_owned()))
            .unwrap_err()
            .code,
        "event_id_not_canonical"
    );
    assert_eq!(
        ffi_optional_event_id_arg(Some(" \t\n ".to_owned()))
            .unwrap_err()
            .code,
        "event_id_required"
    );
}

#[test]
fn ffi_env_identity_passphrase_uses_passphrase_budget() {
    assert!(!env_identity_passphrase_is_usable(""));
    assert!(!env_identity_passphrase_is_usable(" \t\n "));
    assert!(env_identity_passphrase_is_usable("valid passphrase"));
    assert!(env_identity_passphrase_is_usable(
        &"p".repeat(FFI_PASSPHRASE_MAX_BYTES)
    ));
    assert!(!env_identity_passphrase_is_usable(
        &"p".repeat(FFI_PASSPHRASE_MAX_BYTES + 1)
    ));
}

#[test]
fn ffi_reader_rejects_oversized_bounded_payload_fields() {
    let cases = [
        ("data_dir", FFI_PATH_MAX_BYTES, "data_dir_too_large"),
        (
            "identity_file",
            FFI_PATH_MAX_BYTES,
            "identity_file_too_large",
        ),
        ("store_path", FFI_PATH_MAX_BYTES, "store_path_too_large"),
        ("file_path", FFI_PATH_MAX_BYTES, "file_path_too_large"),
        ("output_path", FFI_PATH_MAX_BYTES, "output_path_too_large"),
        (
            "key_package_file",
            FFI_PATH_MAX_BYTES,
            "key_package_file_too_large",
        ),
        (
            "passphrase",
            FFI_PASSPHRASE_MAX_BYTES,
            "passphrase_too_large",
        ),
        (
            "role",
            WORKSPACE_ROLE_TEXT_MAX_BYTES,
            "workspace_role_too_large",
        ),
        ("name", WORKSPACE_NAME_MAX_BYTES, "name_too_large"),
        (
            "default_channel_name",
            CHANNEL_NAME_MAX_BYTES,
            "channel_name_too_large",
        ),
        (
            "display_name",
            DEVICE_DISPLAY_NAME_MAX_BYTES,
            "display_name_too_large",
        ),
        (
            "protocol",
            DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
            "key_package_protocol_too_large",
        ),
        (
            "text",
            MESSAGE_MARKDOWN_MAX_BYTES,
            "message_markdown_too_large",
        ),
        ("reaction", REACTION_TEXT_MAX_BYTES, "reaction_too_large"),
        ("query", SEARCH_QUERY_MAX_BYTES, "search_query_too_large"),
        (
            "media_type",
            ATTACHMENT_MEDIA_TYPE_MAX_BYTES,
            "attachment_media_type_too_large",
        ),
        (
            "blob_hash",
            ATTACHMENT_ID_MAX_BYTES,
            "attachment_selector_too_large",
        ),
        (
            "endpoint",
            PEER_ENDPOINT_MAX_BYTES,
            "peer_endpoint_too_large",
        ),
        (
            "peer_endpoint",
            PEER_ENDPOINT_MAX_BYTES,
            "peer_endpoint_too_large",
        ),
        (
            "transport",
            PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
            "peer_endpoint_transport_too_large",
        ),
        (
            "bundle_json",
            RECOVERY_BUNDLE_JSON_MAX_BYTES,
            "recovery_bundle_json_too_large",
        ),
    ];

    for (field_name, max_bytes, expected_code) in cases {
        let value = CString::new("x".repeat(max_bytes + 1)).unwrap();
        let error = read_c_string(value.as_ptr(), field_name).unwrap_err();
        assert_eq!(error.code, expected_code);
        assert!(
            error
                .message
                .contains(&format!("{} bytes, max {}", max_bytes + 1, max_bytes)),
            "unexpected error message for {field_name}: {}",
            error.message
        );
    }
}

#[test]
fn bounded_ffi_reader_rejects_after_limit_without_waiting_for_nul() {
    let bytes = [b'x' as c_char; 4];
    let error =
        read_c_string_with_max_bytes(bytes.as_ptr(), "field", 3, "field_too_large", "field")
            .unwrap_err();

    assert_eq!(error.code, "field_too_large");
    assert!(error.message.contains("4 bytes, max 3"));
}

#[test]
fn generic_ffi_reader_fallback_is_bounded() {
    let bytes = vec![b'x' as c_char; FFI_GENERIC_STRING_MAX_BYTES + 1];
    let error = read_c_string(bytes.as_ptr(), "future_field").unwrap_err();

    assert_eq!(error.code, "ffi_string_too_large");
    assert!(error.message.contains(&format!(
        "{} bytes, max {}",
        FFI_GENERIC_STRING_MAX_BYTES + 1,
        FFI_GENERIC_STRING_MAX_BYTES
    )));
}

#[test]
fn snapshot_from_events_rejects_oversized_workspace_id_before_parse() {
    let workspace_id = CString::new("x".repeat(WORKSPACE_ID_MAX_BYTES + 1)).unwrap();
    let events_json = CString::new("not-json").unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "workspace_id_too_large");
}

#[test]
fn snapshot_from_events_rejects_blank_workspace_id_before_parse() {
    let workspace_id = CString::new(" \t\n ").unwrap();
    let events_json = CString::new("not-json").unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "workspace_id_required");
}

#[test]
fn snapshot_from_events_trims_workspace_id() {
    let (workspace_id, events) = sample_events();
    let workspace_id = CString::new(format!("  {}  ", workspace_id.0)).unwrap();
    let events_json = CString::new(serde_json::to_string(&events).unwrap()).unwrap();

    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_events_result_json(
            workspace_id.as_ptr(),
            events_json.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["name"], "Chaft FFI");
}

#[test]
fn runtime_publish_queue_ffi_reports_local_publishable_events() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Queue", "general")
        .unwrap();
    runtime
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id),
            "queued local message",
        )
        .unwrap();
    drop(runtime);
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id.clone()).unwrap();

    let json = unsafe {
        take_ffi_string(chaft_runtime_workspace_publish_queue_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["workspaceId"], created.workspace_id);
    assert_eq!(
        value["value"]["publishableEventIds"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        value["value"]["backupEventIds"].as_array().unwrap().len(),
        1
    );
    assert_eq!(value["value"]["summary"]["publishableEventCount"], 3);
    assert_eq!(value["value"]["summary"]["backupEventCount"], 1);
    assert_eq!(value["value"]["summary"]["queuedMessageEventCount"], 1);
    assert_eq!(value["value"]["summary"]["missingBlobCount"], 0);
    assert_eq!(value["value"]["summary"]["skippedGapCount"], 0);
    assert_eq!(value["value"]["summary"]["isComplete"], true);
    assert!(value["value"]["skippedGaps"].as_array().unwrap().is_empty());
}

#[test]
fn openmls_apply_result_ffi_samples_arrays_without_changing_counts() {
    let applied_event_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 13;
    let workspace_report = AppliedOpenMlsWorkspaceGroupCommits {
        workspace_id: "wrk_sample".to_owned(),
        device_id: "dev_sample".to_owned(),
        protocol: "openmls".to_owned(),
        ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
        group_id: "mls_workspace_sample".to_owned(),
        epoch: 42,
        member_count: 3,
        applied_event_count,
        applied_event_ids: sample_strings("evt_openmls_workspace_applied", applied_event_count),
        self_removed: false,
        private_group_state_path: "/tmp/workspace_group.bin".to_owned(),
    };
    let channel_report = AppliedOpenMlsChannelGroupCommits {
        workspace_id: "wrk_sample".to_owned(),
        channel_id: "chn_sample".to_owned(),
        device_id: "dev_sample".to_owned(),
        protocol: "openmls".to_owned(),
        ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
        group_id: "mls_channel_sample".to_owned(),
        epoch: 42,
        member_count: 3,
        applied_event_count,
        applied_event_ids: sample_strings("evt_openmls_channel_applied", applied_event_count),
        self_removed: false,
        private_group_state_path: "/tmp/channel_group.bin".to_owned(),
    };

    let sampled_workspace = sample_applied_openmls_workspace_commits_report(workspace_report);
    let sampled_channel = sample_applied_openmls_channel_commits_report(channel_report);

    assert_eq!(sampled_workspace.applied_event_count, applied_event_count);
    assert_eq!(
        sampled_workspace.applied_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled_channel.applied_event_count, applied_event_count);
    assert_eq!(
        sampled_channel.applied_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
}

#[test]
fn recovery_import_result_ffi_samples_arrays_without_changing_counts() {
    let imported_channel_count = MAX_RESULT_CHANNEL_ID_SAMPLE_ROWS + 17;
    let report = ImportedWorkspaceRecoveryBundle {
        workspace_id: "wrk_sample".to_owned(),
        workspace_key_id: "workspace_key_sample".to_owned(),
        imported_channel_count,
        imported_channel_ids: sample_strings("chn_imported", imported_channel_count),
        importer_device_id: "dev_importer".to_owned(),
    };

    let sampled = sample_imported_workspace_recovery_bundle_report(report);

    assert_eq!(sampled.imported_channel_count, imported_channel_count);
    assert_eq!(
        sampled.imported_channel_ids.len(),
        MAX_RESULT_CHANNEL_ID_SAMPLE_ROWS
    );
}

#[test]
fn openmls_update_result_ffi_samples_arrays_without_changing_counts() {
    let channel_update_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 5;
    let updated_event_count = channel_update_count + 1;
    let report = UpdatedWorkspaceOpenMlsGroups {
        workspace_id: "wrk_sample".to_owned(),
        workspace_update: Some(sample_openmls_workspace_update(0)),
        channel_update_count,
        channel_updates: (0..channel_update_count)
            .map(sample_openmls_channel_update)
            .collect(),
        updated_event_count,
        updated_event_ids: sample_strings("evt_openmls_updated", updated_event_count),
    };

    let sampled = sample_updated_workspace_openmls_groups_report(report);

    assert_eq!(sampled.channel_update_count, channel_update_count);
    assert_eq!(
        sampled.channel_updates.len(),
        MAX_RESULT_OPENMLS_CHANNEL_GROUP_SAMPLE_ROWS
    );
    assert_eq!(sampled.updated_event_count, updated_event_count);
    assert_eq!(
        sampled.updated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
}

#[test]
fn manual_rotation_result_ffi_samples_arrays_without_changing_counts() {
    let channel_key_rotation_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 9;
    let rotated_event_count = channel_key_rotation_count + 1;
    let report = RotatedWorkspaceManualKeys {
        workspace_id: "wrk_sample".to_owned(),
        workspace_key_rotation: sample_workspace_key_rotation(0),
        channel_key_rotation_count,
        channel_key_rotations: (0..channel_key_rotation_count)
            .map(sample_channel_key_rotation)
            .collect(),
        rotated_event_count,
        rotated_event_ids: sample_strings("evt_manual_rotated", rotated_event_count),
    };

    let sampled = sample_rotated_workspace_manual_keys_report(report);

    assert_eq!(
        sampled.channel_key_rotation_count,
        channel_key_rotation_count
    );
    assert_eq!(
        sampled.channel_key_rotations.len(),
        MAX_RESULT_KEY_ROTATION_SAMPLE_ROWS
    );
    assert_eq!(sampled.rotated_event_count, rotated_event_count);
    assert_eq!(
        sampled.rotated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
}

#[test]
fn member_rotation_result_ffi_samples_arrays_without_changing_counts() {
    let channel_key_rotation_count = MAX_RESULT_KEY_ROTATION_SAMPLE_ROWS + 11;
    let report = RemovedMemberWithKeyRotation {
        workspace_id: "wrk_sample".to_owned(),
        removed_device_id: "dev_removed".to_owned(),
        removal_event_id: "evt_removed".to_owned(),
        workspace_key_rotation: sample_workspace_key_rotation(0),
        channel_key_rotation_count,
        channel_key_rotations: (0..channel_key_rotation_count)
            .map(sample_channel_key_rotation)
            .collect(),
    };

    let sampled = sample_removed_member_with_key_rotation_report(report);

    assert_eq!(
        sampled.channel_key_rotation_count,
        channel_key_rotation_count
    );
    assert_eq!(
        sampled.channel_key_rotations.len(),
        MAX_RESULT_KEY_ROTATION_SAMPLE_ROWS
    );
}

#[test]
fn compromise_response_ffi_samples_nested_rotation_without_changing_counts() {
    let signal_count = MAX_RESULT_COMPROMISE_SIGNAL_SAMPLE_ROWS + 5;
    let event_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 7;
    let channel_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 3;
    let response = WorkspaceCompromiseResponse {
        workspace_id: "wrk_sample".to_owned(),
        report: WorkspaceCompromiseReport {
            workspace_id: "wrk_sample".to_owned(),
            has_signals: true,
            signal_count,
            invalid_signature_count: signal_count,
            local_device_signal_count: signal_count,
            should_rotate_local_secret_state: true,
            recommended_action: Some("rotateWorkspaceForSuspectedCompromise".to_owned()),
            signals: (0..signal_count).map(sample_compromise_signal).collect(),
        },
        action_taken: Some("rotateWorkspaceForSuspectedCompromise".to_owned()),
        rotated_local_secret_state: true,
        skipped_reason: None,
        responded_signal_count: event_count,
        responded_signal_event_ids: sample_strings("evt_signal_responded", event_count),
        already_handled_signal_count: event_count,
        already_handled_signal_event_ids: sample_strings("evt_signal_handled", event_count),
        rotation: Some(RotatedWorkspaceForSuspectedCompromise {
            workspace_id: "wrk_sample".to_owned(),
            openmls_updates: Some(UpdatedWorkspaceOpenMlsGroups {
                workspace_id: "wrk_sample".to_owned(),
                workspace_update: Some(sample_openmls_workspace_update(0)),
                channel_update_count: channel_count,
                channel_updates: (0..channel_count)
                    .map(sample_openmls_channel_update)
                    .collect(),
                updated_event_count: event_count,
                updated_event_ids: sample_strings("evt_openmls_updated", event_count),
            }),
            manual_key_rotation: Some(RotatedWorkspaceManualKeys {
                workspace_id: "wrk_sample".to_owned(),
                workspace_key_rotation: sample_workspace_key_rotation(0),
                channel_key_rotation_count: channel_count,
                channel_key_rotations: (0..channel_count)
                    .map(sample_channel_key_rotation)
                    .collect(),
                rotated_event_count: event_count,
                rotated_event_ids: sample_strings("evt_manual_rotated", event_count),
            }),
            rotated_event_count: event_count,
            rotated_event_ids: sample_strings("evt_compromise_rotated", event_count),
        }),
    };

    let sampled = sample_compromise_response_report_with_rotation_samples(response);

    assert_eq!(sampled.report.signal_count, signal_count);
    assert_eq!(
        sampled.report.signals.len(),
        MAX_RESULT_COMPROMISE_SIGNAL_SAMPLE_ROWS
    );
    assert_eq!(sampled.responded_signal_count, event_count);
    assert_eq!(
        sampled.responded_signal_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    let rotation = sampled.rotation.unwrap();
    assert_eq!(rotation.rotated_event_count, event_count);
    assert_eq!(
        rotation.rotated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    let openmls_updates = rotation.openmls_updates.unwrap();
    assert_eq!(openmls_updates.channel_update_count, channel_count);
    assert_eq!(
        openmls_updates.channel_updates.len(),
        MAX_RESULT_OPENMLS_CHANNEL_GROUP_SAMPLE_ROWS
    );
    assert_eq!(openmls_updates.updated_event_count, event_count);
    assert_eq!(
        openmls_updates.updated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    let manual_rotation = rotation.manual_key_rotation.unwrap();
    assert_eq!(manual_rotation.channel_key_rotation_count, channel_count);
    assert_eq!(
        manual_rotation.channel_key_rotations.len(),
        MAX_RESULT_KEY_ROTATION_SAMPLE_ROWS
    );
    assert_eq!(manual_rotation.rotated_event_count, event_count);
    assert_eq!(
        manual_rotation.rotated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
}

#[test]
fn direct_result_ffi_samples_arrays_without_changing_counts() {
    let published_event_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 7;
    let published_blob_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 5;
    let skipped_gap_count = MAX_RESULT_GAP_SAMPLE_ROWS + 3;
    let blob_transfer_attempt_count = MAX_RESULT_BLOB_TRANSFER_ATTEMPT_SAMPLE_ROWS + 4;
    let published = PublishedWorkspace {
        workspace_id: "wrk_sample".to_owned(),
        published_event_count,
        published_event_ids: sample_strings("evt_published", published_event_count),
        published_blob_count,
        published_blob_hashes: sample_strings("blob_published", published_blob_count),
        missing_blob_count: published_blob_count,
        missing_blob_hashes: sample_strings("blob_missing", published_blob_count),
        skipped_gap_count,
        skipped_gaps: (0..skipped_gap_count).map(sample_workspace_gap).collect(),
        blob_transfer_attempt_count,
        blob_transfer_attempts: (0..blob_transfer_attempt_count)
            .map(sample_blob_transfer_attempt)
            .collect(),
    };

    let requested_event_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS + 9;
    let fetched_blob_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 6;
    let gap_count = MAX_RESULT_GAP_SAMPLE_ROWS + 2;
    let openmls_event_count = MAX_RESULT_EVENT_ID_SAMPLE_ROWS * 2 + 5;
    let signal_count = MAX_RESULT_COMPROMISE_SIGNAL_SAMPLE_ROWS + 3;
    let pulled = PulledWorkspace {
        workspace_id: "wrk_sample".to_owned(),
        deleted: false,
        peer_has_workspace_history: true,
        requested_event_count,
        requested_event_ids: sample_strings("evt_requested", requested_event_count),
        fetched_event_count: requested_event_count,
        fetched_event_ids: sample_strings("evt_fetched", requested_event_count),
        fetched_blob_count,
        fetched_blob_hashes: sample_strings("blob_fetched", fetched_blob_count),
        missing_blob_count: fetched_blob_count,
        missing_blob_hashes: sample_strings("blob_pull_missing", fetched_blob_count),
        ignored_event_count: requested_event_count,
        ignored_event_ids: sample_strings("evt_ignored", requested_event_count),
        applied_event_count: requested_event_count,
        applied_event_ids: sample_strings("evt_applied", requested_event_count),
        invite_profile_event_count: requested_event_count,
        invite_profile_event_ids: sample_strings("evt_invite_profile", requested_event_count),
        openmls_catchup: PulledOpenMlsCatchup {
            event_count: openmls_event_count,
            workspace_joined_event_id: Some("evt_workspace_joined".to_owned()),
            workspace_applied_event_ids: sample_strings(
                "evt_mls_workspace_applied",
                openmls_event_count,
            ),
            workspace_provisioned_event_ids: sample_strings(
                "evt_mls_workspace_provisioned",
                openmls_event_count,
            ),
            workspace_self_removed: false,
            published_key_package_event_ids: Vec::new(),
            created_channel_group_ids: Vec::new(),
            channel_provisioning_outcomes: Vec::new(),
            provisioning_errors: Vec::new(),
            channel_groups: (0..(MAX_RESULT_OPENMLS_CHANNEL_GROUP_SAMPLE_ROWS + 2))
                .map(|index| PulledOpenMlsChannelCatchup {
                    channel_id: format!("chn_{index:03}"),
                    event_count: openmls_event_count,
                    joined_event_id: Some(format!("evt_channel_joined_{index:03}")),
                    applied_event_ids: sample_strings(
                        &format!("evt_mls_channel_applied_{index:03}"),
                        openmls_event_count,
                    ),
                    provisioned_event_ids: sample_strings(
                        &format!("evt_mls_channel_provisioned_{index:03}"),
                        openmls_event_count,
                    ),
                    self_removed: false,
                })
                .collect(),
        },
        compromise_response: Some(WorkspaceCompromiseResponse {
            workspace_id: "wrk_sample".to_owned(),
            report: WorkspaceCompromiseReport {
                workspace_id: "wrk_sample".to_owned(),
                has_signals: true,
                signal_count,
                invalid_signature_count: signal_count,
                local_device_signal_count: signal_count,
                should_rotate_local_secret_state: true,
                recommended_action: Some("rotateWorkspaceForSuspectedCompromise".to_owned()),
                signals: (0..signal_count).map(sample_compromise_signal).collect(),
            },
            action_taken: Some("rotateWorkspaceForSuspectedCompromise".to_owned()),
            rotated_local_secret_state: true,
            skipped_reason: None,
            responded_signal_count: requested_event_count,
            responded_signal_event_ids: sample_strings(
                "evt_signal_responded",
                requested_event_count,
            ),
            already_handled_signal_count: requested_event_count,
            already_handled_signal_event_ids: sample_strings(
                "evt_signal_handled",
                requested_event_count,
            ),
            rotation: Some(RotatedWorkspaceForSuspectedCompromise {
                workspace_id: "wrk_sample".to_owned(),
                openmls_updates: None,
                manual_key_rotation: None,
                rotated_event_count: requested_event_count,
                rotated_event_ids: sample_strings("evt_rotated", requested_event_count),
            }),
        }),
        gap_count,
        gaps: (0..gap_count).map(sample_workspace_gap).collect(),
    };

    let sampled = sample_synced_workspace_report(SyncedWorkspace {
        workspace_id: "wrk_sample".to_owned(),
        published,
        pulled,
    });

    assert_eq!(
        sampled.published.published_event_count,
        published_event_count
    );
    assert_eq!(
        sampled.published.published_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.published.published_blob_count, published_blob_count);
    assert_eq!(
        sampled.published.published_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.published.missing_blob_count, published_blob_count);
    assert_eq!(
        sampled.published.missing_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.published.skipped_gap_count, skipped_gap_count);
    assert_eq!(
        sampled.published.skipped_gaps.len(),
        MAX_RESULT_GAP_SAMPLE_ROWS
    );
    assert_eq!(
        sampled.published.blob_transfer_attempt_count,
        blob_transfer_attempt_count
    );
    assert_eq!(
        sampled.published.blob_transfer_attempts.len(),
        MAX_RESULT_BLOB_TRANSFER_ATTEMPT_SAMPLE_ROWS
    );
    assert_sampled_blob_transfer_attempt_chunks(&sampled.published.blob_transfer_attempts[0]);

    assert_eq!(sampled.pulled.requested_event_count, requested_event_count);
    assert_eq!(
        sampled.pulled.requested_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.fetched_event_count, requested_event_count);
    assert_eq!(
        sampled.pulled.fetched_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.fetched_blob_count, fetched_blob_count);
    assert_eq!(
        sampled.pulled.fetched_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.missing_blob_count, fetched_blob_count);
    assert_eq!(
        sampled.pulled.missing_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.ignored_event_count, requested_event_count);
    assert_eq!(
        sampled.pulled.ignored_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.applied_event_count, requested_event_count);
    assert_eq!(
        sampled.pulled.applied_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(
        sampled.pulled.invite_profile_event_count,
        requested_event_count
    );
    assert_eq!(
        sampled.pulled.invite_profile_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.pulled.gap_count, gap_count);
    assert_eq!(sampled.pulled.gaps.len(), MAX_RESULT_GAP_SAMPLE_ROWS);

    assert_eq!(
        sampled.pulled.openmls_catchup.event_count,
        openmls_event_count
    );
    assert_eq!(
        sampled
            .pulled
            .openmls_catchup
            .workspace_applied_event_ids
            .len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(
        sampled.pulled.openmls_catchup.channel_groups.len(),
        MAX_RESULT_OPENMLS_CHANNEL_GROUP_SAMPLE_ROWS
    );
    assert_eq!(
        sampled.pulled.openmls_catchup.channel_groups[0].event_count,
        openmls_event_count
    );
    assert_eq!(
        sampled.pulled.openmls_catchup.channel_groups[0]
            .applied_event_ids
            .len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );

    let compromise = sampled.pulled.compromise_response.unwrap();
    assert_eq!(compromise.report.signal_count, signal_count);
    assert_eq!(
        compromise.report.signals.len(),
        MAX_RESULT_COMPROMISE_SIGNAL_SAMPLE_ROWS
    );
    assert_eq!(compromise.responded_signal_count, requested_event_count);
    assert_eq!(
        compromise.responded_signal_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert_eq!(
        compromise.already_handled_signal_count,
        requested_event_count
    );
    assert_eq!(
        compromise.already_handled_signal_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    let rotation = compromise.rotation.unwrap();
    assert_eq!(rotation.rotated_event_count, requested_event_count);
    assert_eq!(
        rotation.rotated_event_ids.len(),
        MAX_RESULT_EVENT_ID_SAMPLE_ROWS
    );
    assert!(rotation.openmls_updates.is_none());
    assert!(rotation.manual_key_rotation.is_none());
}

#[test]
fn retry_result_ffi_samples_arrays_without_changing_counts() {
    let pending_attempt_count = MAX_RESULT_ATTEMPT_ID_SAMPLE_ROWS + 5;
    let blob_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 7;
    let peer_error_count = MAX_RESULT_PEER_ERROR_SAMPLE_ROWS + 3;
    let blob_transfer_attempt_count = MAX_RESULT_BLOB_TRANSFER_ATTEMPT_SAMPLE_ROWS + 4;
    let report = BlobTransferRetryReport {
        workspace_id: "wrk_sample".to_owned(),
        pending_attempt_count,
        pending_attempt_ids: sample_strings("attempt_pending", pending_attempt_count),
        retried_blob_count: blob_count,
        retried_blob_hashes: sample_strings("blob_retried", blob_count),
        reconciled_blob_count: blob_count,
        reconciled_blob_hashes: sample_strings("blob_reconciled", blob_count),
        missing_blob_count: blob_count,
        missing_blob_hashes: sample_strings("blob_missing", blob_count),
        skipped_blob_count: blob_count,
        skipped_blob_hashes: sample_strings("blob_skipped", blob_count),
        peer_error_count,
        peer_errors: (0..peer_error_count)
            .map(sample_blob_transfer_peer_error)
            .collect(),
        blob_transfer_attempt_count,
        blob_transfer_attempts: (0..blob_transfer_attempt_count)
            .map(sample_blob_transfer_attempt)
            .collect(),
    };

    let sampled = sample_blob_transfer_retry_report(report);

    assert_eq!(sampled.pending_attempt_count, pending_attempt_count);
    assert_eq!(
        sampled.pending_attempt_ids.len(),
        MAX_RESULT_ATTEMPT_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.retried_blob_count, blob_count);
    assert_eq!(
        sampled.retried_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.reconciled_blob_count, blob_count);
    assert_eq!(
        sampled.reconciled_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.missing_blob_count, blob_count);
    assert_eq!(
        sampled.missing_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.skipped_blob_count, blob_count);
    assert_eq!(
        sampled.skipped_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.peer_error_count, peer_error_count);
    assert_eq!(sampled.peer_errors.len(), MAX_RESULT_PEER_ERROR_SAMPLE_ROWS);
    assert_eq!(
        sampled.peer_errors[0].message.len(),
        MAX_RESULT_PEER_ERROR_MESSAGE_BYTES
    );
    assert!(
        sampled.peer_errors[0]
            .message
            .is_char_boundary(sampled.peer_errors[0].message.len())
    );
    assert_eq!(
        sampled.blob_transfer_attempt_count,
        blob_transfer_attempt_count
    );
    assert_eq!(
        sampled.blob_transfer_attempts.len(),
        MAX_RESULT_BLOB_TRANSFER_ATTEMPT_SAMPLE_ROWS
    );
    assert_sampled_blob_transfer_attempt_chunks(&sampled.blob_transfer_attempts[0]);
}

#[test]
fn prune_result_ffi_samples_arrays_without_changing_counts() {
    let workspace_count = MAX_RESULT_WORKSPACE_ID_SAMPLE_ROWS + 4;
    let blob_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 6;
    let report = PrunedBlobCache {
        workspace_count,
        workspace_ids: sample_strings("wrk", workspace_count),
        referenced_blob_count: blob_count,
        referenced_blob_hashes: sample_strings("blob_referenced", blob_count),
        removed_blob_count: blob_count,
        removed_blob_hashes: sample_strings("blob_removed", blob_count),
        removed_manifest_count: blob_count,
        removed_manifest_hashes: sample_strings("manifest_removed", blob_count),
        removed_chunk_count: blob_count,
        removed_chunk_hashes: sample_strings("chunk_removed", blob_count),
        removed_temp_file_count: blob_count,
        removed_temp_file_paths: sample_strings("temp_removed", blob_count),
    };

    let sampled = sample_pruned_blob_cache_report(report);

    assert_eq!(sampled.workspace_count, workspace_count);
    assert_eq!(
        sampled.workspace_ids.len(),
        MAX_RESULT_WORKSPACE_ID_SAMPLE_ROWS
    );
    assert_eq!(sampled.referenced_blob_count, blob_count);
    assert_eq!(
        sampled.referenced_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.removed_blob_count, blob_count);
    assert_eq!(
        sampled.removed_blob_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.removed_manifest_count, blob_count);
    assert_eq!(
        sampled.removed_manifest_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.removed_chunk_count, blob_count);
    assert_eq!(
        sampled.removed_chunk_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(sampled.removed_temp_file_count, blob_count);
    assert_eq!(
        sampled.removed_temp_file_paths.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
}

#[test]
fn snapshot_from_store_reads_only_requested_workspace() {
    let tempdir = tempfile::tempdir().unwrap();
    let store_path = tempdir.path().join("events.db");
    let store = EventStore::open(&store_path).unwrap();
    let (workspace_id, events) = sample_events();
    let other_workspace_id = WorkspaceId::new();
    let other_identity = DeviceIdentity::generate();
    let other_workspace = other_identity.sign_event(SignableEvent::new(
        other_workspace_id,
        None,
        other_identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Other".to_owned(),
        },
    ));

    for event in &events {
        store.append_event(event).unwrap();
    }
    store.append_event(&other_workspace).unwrap();
    drop(store);

    let store_path = CString::new(store_path.to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(workspace_id.0).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_store_result_json(
            store_path.as_ptr(),
            workspace_id.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["name"], "Chaft FFI");
    assert_eq!(value["value"]["channels"].as_array().unwrap().len(), 1);
}

#[test]
fn snapshot_from_store_latest_limits_timeline() {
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

    let store_path = CString::new(
        tempdir
            .path()
            .join("events.db")
            .to_string_lossy()
            .as_bytes(),
    )
    .unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_store_latest_result_json(
            store_path.as_ptr(),
            workspace_id.as_ptr(),
            2,
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["timeline"].as_array().unwrap().len(), 2);
    assert_eq!(value["value"]["timelineWindow"]["startIndex"], 1);
    assert_eq!(value["value"]["timelineWindow"]["itemCount"], 2);
    assert_eq!(value["value"]["timelineWindow"]["totalCount"], 3);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreBefore"], true);
}

#[test]
fn snapshot_from_store_window_loads_requested_page() {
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

    let store_path = CString::new(
        tempdir
            .path()
            .join("events.db")
            .to_string_lossy()
            .as_bytes(),
    )
    .unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_workspace_snapshot_from_store_window_result_json(
            store_path.as_ptr(),
            workspace_id.as_ptr(),
            1,
            2,
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], true);
    assert_eq!(value["value"]["timeline"].as_array().unwrap().len(), 2);
    assert_eq!(value["value"]["timeline"][0]["encrypted"], true);
    assert_eq!(value["value"]["timeline"][1]["encrypted"], true);
    assert_eq!(value["value"]["timelineWindow"]["startIndex"], 1);
    assert_eq!(value["value"]["timelineWindow"]["itemCount"], 2);
    assert_eq!(value["value"]["timelineWindow"]["totalCount"], 4);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreBefore"], true);
    assert_eq!(value["value"]["timelineWindow"]["hasMoreAfter"], true);
}
