use super::*;

#[test]
fn runtime_claimable_workspace_invite_ffi_round_trips_over_direct_transport() {
    runtime_claimable_workspace_invite_ffi_round_trips_over_transport(false);
}

#[test]
fn runtime_claimable_workspace_invite_ffi_round_trips_over_iroh_transport() {
    runtime_claimable_workspace_invite_ffi_round_trips_over_transport(true);
}

fn runtime_claimable_workspace_invite_ffi_round_trips_over_transport(use_iroh: bool) {
    let admin_dir = tempfile::tempdir().unwrap();
    let invitee_dir = tempfile::tempdir().unwrap();
    let admin_dir_c = CString::new(admin_dir.path().to_string_lossy().as_bytes()).unwrap();
    let invitee_dir_c = CString::new(invitee_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_name = CString::new("Chaft FFI Secure Invite").unwrap();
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
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap().to_owned();
    let workspace_id_c = CString::new(workspace_id.clone()).unwrap();

    let listen = CString::new("127.0.0.1:0").unwrap();
    let admin_peer_json = unsafe {
        if use_iroh {
            take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
                admin_dir_c.as_ptr(),
                std::ptr::null(),
            ))
        } else {
            take_ffi_string(chaft_runtime_start_direct_peer_result_json(
                admin_dir_c.as_ptr(),
                std::ptr::null(),
                listen.as_ptr(),
            ))
        }
    };
    let admin_peer = serde_json::from_str::<Value>(&admin_peer_json).unwrap();
    assert_eq!(admin_peer["ok"], true);
    let admin_peer_id = admin_peer["value"]["peerId"].as_str().unwrap().to_owned();
    let admin_endpoint = admin_peer["value"]["endpoint"].as_str().unwrap().to_owned();
    assert_eq!(admin_endpoint.starts_with("iroh://"), use_iroh);
    let admin_endpoint_c = CString::new(admin_endpoint.clone()).unwrap();

    let invitee_peer_json = unsafe {
        if use_iroh {
            take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
                invitee_dir_c.as_ptr(),
                std::ptr::null(),
            ))
        } else {
            take_ffi_string(chaft_runtime_start_direct_peer_result_json(
                invitee_dir_c.as_ptr(),
                std::ptr::null(),
                listen.as_ptr(),
            ))
        }
    };
    let invitee_peer = serde_json::from_str::<Value>(&invitee_peer_json).unwrap();
    assert_eq!(invitee_peer["ok"], true);
    let invitee_peer_id = invitee_peer["value"]["peerId"].as_str().unwrap().to_owned();
    let invitee_endpoint = invitee_peer["value"]["endpoint"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(invitee_endpoint.starts_with("iroh://"), use_iroh);
    let invitee_endpoint_c = CString::new(invitee_endpoint.clone()).unwrap();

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
            admin_endpoint_c.as_ptr(),
            sync_expectation.as_ptr(),
        ))
    };
    let invite = serde_json::from_str::<Value>(&invite_json).unwrap();
    assert_eq!(invite["ok"], true);
    let artifact = invite["value"]["artifact"].clone();
    assert_eq!(artifact["kind"], "chaft.workspace-invite.v2");
    assert_eq!(artifact["workspaceId"], workspace_id);
    assert_eq!(artifact["peerEndpoint"], admin_endpoint);
    let artifact_text = serde_json::to_string(&artifact).unwrap();
    assert!(!artifact_text.contains("workspaceKey"));
    assert!(!artifact_text.contains("aes256GcmSivKey"));

    let artifact_c = CString::new(artifact_text).unwrap();
    let invitee_name = CString::new("Bob Rivera").unwrap();
    let note = CString::new("Joining from a second device").unwrap();
    let claim_json = unsafe {
        take_ffi_string(chaft_runtime_prepare_workspace_invite_claim_result_json(
            invitee_dir_c.as_ptr(),
            std::ptr::null(),
            artifact_c.as_ptr(),
            invitee_name.as_ptr(),
            note.as_ptr(),
            invitee_endpoint_c.as_ptr(),
        ))
    };
    let claim = serde_json::from_str::<Value>(&claim_json).unwrap();
    assert_eq!(claim["ok"], true);
    let claim_value = claim["value"].clone();
    assert_eq!(claim_value["kind"], "chaft.workspace-invite-claim.v1");
    let delivery_endpoint = claim_value["deliveryPeerEndpoint"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(delivery_endpoint, admin_endpoint);
    assert_eq!(claim_value["responsePeerEndpoint"], invitee_endpoint);
    assert!(!claim_value["deviceSignature"].as_str().unwrap().is_empty());
    assert!(
        !claim_value["capabilitySignature"]
            .as_str()
            .unwrap()
            .is_empty()
    );
    let request_id = claim_value["requestId"].as_str().unwrap().to_owned();
    let invite_id = claim_value["inviteId"].as_str().unwrap().to_owned();
    let invitee_device_id = claim_value["deviceId"].as_str().unwrap().to_owned();
    let request_id_c = CString::new(request_id.clone()).unwrap();
    let claim_text = serde_json::to_string(&claim_value).unwrap();
    let claim_text_c = CString::new(claim_text).unwrap();
    let delivery_endpoint_c = CString::new(delivery_endpoint.clone()).unwrap();

    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_request_outbox_result_json(
            invitee_dir_c.as_ptr(),
            delivery_endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            claim_text_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], true);
    assert_eq!(queued["value"]["entry"]["entryId"], request_id);
    assert_eq!(queued["value"]["entry"]["status"], "pending");

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_request_outbox_result_json(
            invitee_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 1);

    let submitted_json = unsafe {
        take_ffi_string(
            chaft_runtime_submit_join_request_outbox_entry_direct_result_json(
                invitee_dir_c.as_ptr(),
                request_id_c.as_ptr(),
            ),
        )
    };
    let submitted = serde_json::from_str::<Value>(&submitted_json).unwrap();
    assert_eq!(submitted["ok"], true);
    assert_eq!(submitted["value"]["entry"]["status"], "delivered");
    assert_eq!(submitted["value"]["entry"]["attemptCount"], 1);
    assert!(
        submitted["value"]["entry"]
            .get("nextAttemptAfterUnixMs")
            .is_none()
    );
    assert_eq!(submitted["value"]["entry"]["peerEndpoint"], admin_endpoint);

    let inbox_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_inbox_result_json(
            admin_dir_c.as_ptr(),
            10,
        ))
    };
    let inbox = serde_json::from_str::<Value>(&inbox_json).unwrap();
    assert_eq!(inbox["ok"], true);
    let inbox_entries = inbox["value"]["entries"].as_array().unwrap();
    assert_eq!(inbox_entries.len(), 1);
    assert_eq!(inbox_entries[0]["entryId"], request_id);
    let request_text = inbox_entries[0]["requestText"].as_str().unwrap();
    let request_value = serde_json::from_str::<Value>(request_text).unwrap();
    assert_eq!(request_value, claim_value);
    let response_endpoint = request_value["responsePeerEndpoint"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(response_endpoint, invitee_endpoint);
    let response_endpoint_c = CString::new(response_endpoint.clone()).unwrap();

    let received_claim_c = CString::new(request_text).unwrap();
    let claimed_json = unsafe {
        take_ffi_string(chaft_runtime_claim_workspace_invite_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            received_claim_c.as_ptr(),
        ))
    };
    let claimed = serde_json::from_str::<Value>(&claimed_json).unwrap();
    assert_eq!(claimed["ok"], true);
    assert_eq!(claimed["value"]["workspaceId"], workspace_id);
    assert_eq!(claimed["value"]["inviteId"], invite_id);
    assert_eq!(claimed["value"]["requestId"], request_id);
    assert_eq!(claimed["value"]["inviteeDeviceId"], invitee_device_id);
    assert_eq!(claimed["value"]["role"], "member");

    let members_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspace_member_page_result_json(
            admin_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            0,
            10,
        ))
    };
    let members = serde_json::from_str::<Value>(&members_json).unwrap();
    assert_eq!(members["ok"], true);
    assert!(
        members["value"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .any(|member| {
                member["deviceId"].as_str() == Some(invitee_device_id.as_str())
                    && member["role"].as_str() == Some("member")
            })
    );

    let response_value = claimed["value"]["response"].clone();
    assert_eq!(response_value["kind"], "chaft.workspace-invite-response.v1");
    assert_eq!(response_value["requestId"], request_id);
    assert_eq!(response_value["inviteeDeviceId"], invitee_device_id);
    let response_text = serde_json::to_string(&response_value).unwrap();
    assert!(!response_text.contains("aes256GcmSivKey"));
    let response_text_c = CString::new(response_text).unwrap();

    let response_queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            admin_dir_c.as_ptr(),
            response_endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            response_text_c.as_ptr(),
        ))
    };
    let response_queued = serde_json::from_str::<Value>(&response_queued_json).unwrap();
    assert_eq!(response_queued["ok"], true);
    assert_eq!(response_queued["value"]["entry"]["entryId"], request_id);

    let response_submitted_json = unsafe {
        take_ffi_string(
            chaft_runtime_submit_join_response_outbox_entry_direct_result_json(
                admin_dir_c.as_ptr(),
                request_id_c.as_ptr(),
            ),
        )
    };
    let response_submitted = serde_json::from_str::<Value>(&response_submitted_json).unwrap();
    assert_eq!(response_submitted["ok"], true);
    assert_eq!(response_submitted["value"]["entry"]["status"], "delivered");
    assert_eq!(
        response_submitted["value"]["entry"]["peerEndpoint"],
        response_endpoint
    );

    let response_inbox_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_result_json(
            invitee_dir_c.as_ptr(),
            10,
        ))
    };
    let response_inbox = serde_json::from_str::<Value>(&response_inbox_json).unwrap();
    assert_eq!(response_inbox["ok"], true);
    let response_entries = response_inbox["value"]["entries"].as_array().unwrap();
    assert_eq!(response_entries.len(), 1);
    assert_eq!(response_entries[0]["entryId"], request_id);
    let delivered_response_text = response_entries[0]["responseText"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(delivered_response_text).unwrap(),
        response_value
    );

    let delivered_response_c = CString::new(delivered_response_text).unwrap();
    let imported_json = unsafe {
        take_ffi_string(chaft_runtime_import_workspace_invite_response_result_json(
            invitee_dir_c.as_ptr(),
            std::ptr::null(),
            delivered_response_c.as_ptr(),
        ))
    };
    let imported = serde_json::from_str::<Value>(&imported_json).unwrap();
    assert_eq!(imported["ok"], true);
    assert_eq!(imported["value"]["workspaceId"], workspace_id);
    assert_eq!(imported["value"]["inviteId"], invite_id);
    assert_eq!(imported["value"]["requestId"], request_id);
    assert_eq!(imported["value"]["importerDeviceId"], invitee_device_id);

    fn assert_acknowledged(
        data_dir: *const c_char,
        entry_id: *const c_char,
        ack: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char,
        expected_entry_id: &str,
    ) {
        let acked_json = unsafe { take_ffi_string(ack(data_dir, entry_id)) };
        let acked = serde_json::from_str::<Value>(&acked_json).unwrap();
        assert_eq!(acked["ok"], true);
        assert_eq!(acked["value"]["entryId"], expected_entry_id);
    }
    assert_acknowledged(
        admin_dir_c.as_ptr(),
        request_id_c.as_ptr(),
        chaft_runtime_ack_join_request_inbox_entry_result_json,
        &request_id,
    );
    assert_acknowledged(
        invitee_dir_c.as_ptr(),
        request_id_c.as_ptr(),
        chaft_runtime_ack_join_request_outbox_entry_result_json,
        &request_id,
    );
    assert_acknowledged(
        invitee_dir_c.as_ptr(),
        request_id_c.as_ptr(),
        chaft_runtime_ack_join_response_inbox_entry_result_json,
        &request_id,
    );
    assert_acknowledged(
        admin_dir_c.as_ptr(),
        request_id_c.as_ptr(),
        chaft_runtime_ack_join_response_outbox_entry_result_json,
        &request_id,
    );

    let request_outbox_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_outbox_result_json(
            invitee_dir_c.as_ptr(),
            10,
        ))
    };
    let request_outbox = serde_json::from_str::<Value>(&request_outbox_json).unwrap();
    assert_eq!(request_outbox["ok"], true);
    assert!(
        request_outbox["value"]["entries"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let response_inbox_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_result_json(
            invitee_dir_c.as_ptr(),
            10,
        ))
    };
    let response_inbox = serde_json::from_str::<Value>(&response_inbox_json).unwrap();
    assert_eq!(response_inbox["ok"], true);
    assert!(
        response_inbox["value"]["entries"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    for peer_id in [invitee_peer_id, admin_peer_id] {
        let peer_id_c = CString::new(peer_id).unwrap();
        let stopped_json = unsafe {
            take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
                peer_id_c.as_ptr(),
            ))
        };
        let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
        assert_eq!(stopped["ok"], true);
    }
}

#[test]
fn runtime_join_response_outbox_ffi_queues_marks_and_acks_entries() {
    let outbox_dir = tempfile::tempdir().unwrap();
    let outbox_dir_c = CString::new(outbox_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let workspace_id = CString::new("wrk_response_outbox_123").unwrap();
    let response_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-invite.v1",
        "schemaVersion": 1,
        "requestId": "req_response_outbox_123",
        "workspaceId": "wrk_response_outbox_123",
        "inviteId": "inv_response_outbox_123",
        "inviteeDeviceId": "dev_response_outbox_123",
        "role": "member"
    }))
    .unwrap();
    let response_payload_c = CString::new(response_payload).unwrap();

    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            response_payload_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], true);
    assert_eq!(
        queued["value"]["entry"]["entryId"],
        "req_response_outbox_123"
    );
    assert_eq!(queued["value"]["entry"]["status"], "pending");
    assert_eq!(queued["value"]["entry"]["attemptCount"], 0);

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    let entries = listed["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["requestId"], "req_response_outbox_123");

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 1);

    let entry_id = CString::new("req_response_outbox_123").unwrap();
    let failed = CString::new("failed").unwrap();
    let error = CString::new("requester offline").unwrap();
    let marked_json = unsafe {
        take_ffi_string(chaft_runtime_mark_join_response_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
            failed.as_ptr(),
            error.as_ptr(),
        ))
    };
    let marked = serde_json::from_str::<Value>(&marked_json).unwrap();
    assert_eq!(marked["ok"], true);
    assert_eq!(marked["value"]["entry"]["status"], "failed");
    assert_eq!(marked["value"]["entry"]["error"], "requester offline");
    assert_eq!(marked["value"]["entry"]["attemptCount"], 1);
    let last_attempt_at = marked["value"]["entry"]["lastAttemptAtUnixMs"]
        .as_u64()
        .unwrap();
    let next_attempt_after = marked["value"]["entry"]["nextAttemptAfterUnixMs"]
        .as_u64()
        .unwrap();
    assert!(next_attempt_after > last_attempt_at);

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 0);

    let acked_json = unsafe {
        take_ffi_string(chaft_runtime_ack_join_response_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
        ))
    };
    let acked = serde_json::from_str::<Value>(&acked_json).unwrap();
    assert_eq!(acked["ok"], true);
    assert_eq!(acked["value"]["entryId"], "req_response_outbox_123");

    let relisted_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let relisted = serde_json::from_str::<Value>(&relisted_json).unwrap();
    assert_eq!(relisted["ok"], true);
    assert_eq!(relisted["value"]["entries"].as_array().unwrap().len(), 0);
}

#[test]
fn runtime_join_response_outbox_ffi_rejects_invalid_resolution() {
    let outbox_dir = tempfile::tempdir().unwrap();
    let outbox_dir_c = CString::new(outbox_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let workspace_id = CString::new("wrk_response_invalid_resolution_123").unwrap();
    let response_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-join-response.v1",
        "schemaVersion": 1,
        "requestId": "req_response_invalid_resolution_123",
        "workspaceId": "wrk_response_invalid_resolution_123",
        "resolution": "ignored"
    }))
    .unwrap();
    let response_payload_c = CString::new(response_payload).unwrap();

    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            response_payload_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], false);
    assert_eq!(queued["error"]["code"], "join_response_resolution_invalid");
}

#[test]
fn runtime_join_response_outbox_ffi_submits_queued_entry_directly() {
    let requester_dir = tempfile::tempdir().unwrap();
    let admin_dir = tempfile::tempdir().unwrap();
    let requester = LocalRuntime::open(requester_dir.path(), None).unwrap();
    let created = requester
        .create_workspace("Chaft FFI Response Receiver", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    drop(requester);

    let requester_dir_c = CString::new(requester_dir.path().to_string_lossy().as_bytes()).unwrap();
    let admin_dir_c = CString::new(admin_dir.path().to_string_lossy().as_bytes()).unwrap();
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            requester_dir_c.as_ptr(),
            std::ptr::null(),
            listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap().to_owned();

    let response_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-invite.v1",
        "schemaVersion": 1,
        "requestId": "req_response_direct_123",
        "workspaceId": workspace_id.0,
        "inviteId": "inv_response_direct_123",
        "inviteeDeviceId": "dev_response_direct_123",
        "role": "member"
    }))
    .unwrap();
    let endpoint_c = CString::new(endpoint.clone()).unwrap();
    let workspace_id_c = CString::new(workspace_id.0.clone()).unwrap();
    let response_payload_c = CString::new(response_payload).unwrap();
    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            admin_dir_c.as_ptr(),
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            response_payload_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], true);
    assert_eq!(queued["value"]["entry"]["status"], "pending");

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_response_outbox_result_json(
            admin_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 1);

    let entry_id = CString::new("req_response_direct_123").unwrap();
    let submitted_json = unsafe {
        take_ffi_string(
            chaft_runtime_submit_join_response_outbox_entry_direct_result_json(
                admin_dir_c.as_ptr(),
                entry_id.as_ptr(),
            ),
        )
    };
    let submitted = serde_json::from_str::<Value>(&submitted_json).unwrap();
    assert_eq!(submitted["ok"], true);
    assert_eq!(submitted["value"]["entry"]["status"], "delivered");
    assert_eq!(submitted["value"]["entry"]["attemptCount"], 1);
    assert!(
        submitted["value"]["entry"]
            .get("nextAttemptAfterUnixMs")
            .is_none()
    );
    assert_eq!(submitted["value"]["entry"]["peerEndpoint"], endpoint);

    let inbox_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_result_json(
            requester_dir_c.as_ptr(),
            10,
        ))
    };
    let inbox = serde_json::from_str::<Value>(&inbox_json).unwrap();
    assert_eq!(inbox["ok"], true);
    let inbox_entries = inbox["value"]["entries"].as_array().unwrap();
    assert_eq!(inbox_entries.len(), 1);
    assert_eq!(inbox_entries[0]["workspaceId"], workspace_id.0);
    assert_eq!(inbox_entries[0]["entryId"], "req_response_direct_123");
    let response_text = inbox_entries[0]["responseText"].as_str().unwrap();
    let response_value = serde_json::from_str::<Value>(response_text).unwrap();
    assert_eq!(response_value["inviteId"], "inv_response_direct_123");
    assert_eq!(response_value["inviteeDeviceId"], "dev_response_direct_123");

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_response_outbox_result_json(
            admin_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 0);

    let response_entry_id = CString::new(inbox_entries[0]["entryId"].as_str().unwrap()).unwrap();
    let acked_json = unsafe {
        take_ffi_string(chaft_runtime_ack_join_response_inbox_entry_result_json(
            requester_dir_c.as_ptr(),
            response_entry_id.as_ptr(),
        ))
    };
    let acked = serde_json::from_str::<Value>(&acked_json).unwrap();
    assert_eq!(acked["ok"], true);

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
}

#[test]
fn runtime_pull_join_responses_direct_ffi_fails_closed_without_request_ids() {
    let relay_dir = tempfile::tempdir().unwrap();
    let local_dir = tempfile::tempdir().unwrap();
    let admin_dir = tempfile::tempdir().unwrap();
    let relay = LocalRuntime::open(relay_dir.path(), None).unwrap();
    let created = relay
        .create_workspace("Chaft FFI Join Response Relay", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    drop(relay);

    let relay_dir_c = CString::new(relay_dir.path().to_string_lossy().as_bytes()).unwrap();
    let local_dir_c = CString::new(local_dir.path().to_string_lossy().as_bytes()).unwrap();
    let admin_dir_c = CString::new(admin_dir.path().to_string_lossy().as_bytes()).unwrap();
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            relay_dir_c.as_ptr(),
            std::ptr::null(),
            listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap().to_owned();

    let response_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-join-response.v1",
        "schemaVersion": 1,
        "requestId": "req_pull_response_123",
        "workspaceId": workspace_id.0,
        "resolution": "declined",
        "message": "Try again later"
    }))
    .unwrap();
    let endpoint_c = CString::new(endpoint.clone()).unwrap();
    let workspace_id_c = CString::new(workspace_id.0.clone()).unwrap();
    let response_payload_c = CString::new(response_payload).unwrap();
    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            admin_dir_c.as_ptr(),
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            response_payload_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], true);

    let entry_id = CString::new("req_pull_response_123").unwrap();
    let submitted_json = unsafe {
        take_ffi_string(
            chaft_runtime_submit_join_response_outbox_entry_direct_result_json(
                admin_dir_c.as_ptr(),
                entry_id.as_ptr(),
            ),
        )
    };
    let submitted = serde_json::from_str::<Value>(&submitted_json).unwrap();
    assert_eq!(submitted["ok"], true);

    let pulled_json = unsafe {
        take_ffi_string(chaft_runtime_pull_join_responses_direct_result_json(
            local_dir_c.as_ptr(),
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            10,
        ))
    };
    let pulled = serde_json::from_str::<Value>(&pulled_json).unwrap();
    assert_eq!(pulled["ok"], false, "{pulled_json}");
    assert_eq!(
        pulled["error"]["code"],
        "runtime_pull_join_responses_failed"
    );
    assert!(
        pulled["error"]["message"]
            .as_str()
            .unwrap()
            .contains("requires at least one request id")
    );

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_result_json(
            local_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    let entries = listed["value"]["entries"].as_array().unwrap();
    assert!(entries.is_empty());

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
}

#[test]
fn runtime_pull_join_responses_for_requests_direct_ffi_filters_before_remote_limit() {
    runtime_pull_join_responses_for_requests_ffi_filters_before_remote_limit(false);
}

#[test]
fn runtime_pull_join_responses_for_requests_iroh_ffi_filters_before_remote_limit() {
    runtime_pull_join_responses_for_requests_ffi_filters_before_remote_limit(true);
}

fn runtime_pull_join_responses_for_requests_ffi_filters_before_remote_limit(use_iroh: bool) {
    fn response_payload(request_id: &str, workspace_id: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-response.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "resolution": "declined"
        }))
        .unwrap()
    }

    let relay_dir = tempfile::tempdir().unwrap();
    let local_dir = tempfile::tempdir().unwrap();
    let relay = LocalRuntime::open(relay_dir.path(), None).unwrap();
    let created = relay
        .create_workspace("Chaft FFI Scoped Response Relay", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    drop(relay);

    let relay_inbox = FileJoinResponseInbox::new(relay_dir.path());
    let target_request_id = "req_scoped_pull_target";
    relay_inbox
        .submit_join_response(
            Some(&workspace_id.0),
            response_payload(target_request_id, &workspace_id.0),
        )
        .unwrap();
    for index in 0..(MAX_FETCH_JOIN_RESPONSES_PER_REQUEST + 5) {
        relay_inbox
            .submit_join_response(
                Some(&workspace_id.0),
                response_payload(
                    &format!("req_zzz_scoped_pull_foreign_{index:03}"),
                    &workspace_id.0,
                ),
            )
            .unwrap();
    }

    let relay_dir_c = CString::new(relay_dir.path().to_string_lossy().as_bytes()).unwrap();
    let local_dir_c = CString::new(local_dir.path().to_string_lossy().as_bytes()).unwrap();
    let listen = CString::new("127.0.0.1:0").unwrap();
    let started_json = unsafe {
        if use_iroh {
            take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
                relay_dir_c.as_ptr(),
                std::ptr::null(),
            ))
        } else {
            take_ffi_string(chaft_runtime_start_direct_peer_result_json(
                relay_dir_c.as_ptr(),
                std::ptr::null(),
                listen.as_ptr(),
            ))
        }
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap();
    assert_eq!(endpoint.starts_with("iroh://"), use_iroh);
    let endpoint_c = CString::new(endpoint).unwrap();
    let workspace_id_c = CString::new(workspace_id.0.clone()).unwrap();
    let request_ids_c = CString::new(format!(r#"["{target_request_id}"]"#)).unwrap();

    let pulled_json = unsafe {
        take_ffi_string(
            chaft_runtime_pull_join_responses_for_requests_direct_result_json(
                local_dir_c.as_ptr(),
                endpoint_c.as_ptr(),
                workspace_id_c.as_ptr(),
                request_ids_c.as_ptr(),
                1,
            ),
        )
    };
    let pulled = serde_json::from_str::<Value>(&pulled_json).unwrap();
    assert_eq!(pulled["ok"], true, "{pulled_json}");
    assert_eq!(pulled["value"]["responseCount"], 1);
    assert_eq!(pulled["value"]["workspaceId"], workspace_id.0);

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_result_json(
            local_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    let entries = listed["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["entryId"], target_request_id);

    let peer_id_c = CString::new(peer_id).unwrap();
    let stopped_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            peer_id_c.as_ptr(),
        ))
    };
    let stopped = serde_json::from_str::<Value>(&stopped_json).unwrap();
    assert_eq!(stopped["ok"], true);
}

#[test]
fn runtime_pull_join_responses_for_requests_direct_ffi_bounds_request_ids_before_connecting() {
    let local_dir = tempfile::tempdir().unwrap();
    let local_dir_c = CString::new(local_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint_c = CString::new("127.0.0.1:1").unwrap();
    let workspace_id_c = CString::new("wrk_scoped_response_bound").unwrap();
    let request_ids = (0..=MAX_FETCH_JOIN_RESPONSES_PER_REQUEST)
        .map(|index| format!("req_scoped_response_bound_{index:03}"))
        .collect::<Vec<_>>();
    let request_ids_c = CString::new(serde_json::to_string(&request_ids).unwrap()).unwrap();

    let pulled_json = unsafe {
        take_ffi_string(
            chaft_runtime_pull_join_responses_for_requests_direct_result_json(
                local_dir_c.as_ptr(),
                endpoint_c.as_ptr(),
                workspace_id_c.as_ptr(),
                request_ids_c.as_ptr(),
                MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
            ),
        )
    };
    let pulled = serde_json::from_str::<Value>(&pulled_json).unwrap();
    assert_eq!(pulled["ok"], false, "{pulled_json}");
    assert_eq!(
        pulled["error"]["code"],
        "join_response_request_ids_too_many"
    );
}

#[test]
fn runtime_iroh_peer_ffi_hosts_runtime_store_and_blobs() {
    const ATTACHMENT_TEXT: &str = "hosted iroh peer attachment plaintext";
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("hosted-iroh.txt");
    std::fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Iroh Hosted Peer", "general")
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
            "hosted iroh attachment",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    drop(alice);

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], true);
    let peer_id = started["value"]["peerId"].as_str().unwrap().to_owned();
    let endpoint = started["value"]["endpoint"].as_str().unwrap().to_owned();
    assert!(endpoint.starts_with("iroh://"));

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let transport = IrohTransport::default();
    let pulled = runtime
        .block_on(bob.pull_workspace_direct(
            &transport,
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
    let saved_path = bob_dir.path().join("saved-hosted-iroh.txt");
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

    let restarted_json = unsafe {
        take_ffi_string(chaft_runtime_start_iroh_peer_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
        ))
    };
    let restarted = serde_json::from_str::<Value>(&restarted_json).unwrap();
    assert_eq!(restarted["ok"], true);
    let restarted_peer_id = restarted["value"]["peerId"].as_str().unwrap();
    let restarted_endpoint = restarted["value"]["endpoint"].as_str().unwrap();
    assert_eq!(
        restarted_endpoint.split('?').next(),
        endpoint.split('?').next()
    );

    let restarted_peer_id_c = CString::new(restarted_peer_id).unwrap();
    let stopped_again_json = unsafe {
        take_ffi_string(chaft_runtime_stop_direct_peer_result_json(
            restarted_peer_id_c.as_ptr(),
        ))
    };
    let stopped_again = serde_json::from_str::<Value>(&stopped_again_json).unwrap();
    assert_eq!(stopped_again["ok"], true);
}

#[test]
fn runtime_direct_network_ffi_publishes_and_pulls_workspace() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Chaft FFI Sync", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .send_message(
            workspace_id,
            ChannelId(created.channel_id),
            "ffi network plaintext",
        )
        .unwrap();
    drop(alice);
    drop(bob);

    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let node_store_path = node_dir.path().join("events.db");
    let server_thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let node_store = EventStore::open(&node_store_path).unwrap();
            let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
                .await
                .unwrap();
            endpoint_tx
                .send(server.local_addr().unwrap().to_string())
                .unwrap();
            server.serve_until_shutdown(shutdown_rx).await.unwrap();
        });
    });
    let endpoint = format!(
        "direct+tcp://{}",
        endpoint_rx.recv_timeout(Duration::from_secs(5)).unwrap()
    );

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let bob_dir_c = CString::new(bob_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_c = CString::new(endpoint).unwrap();

    let published_json = unsafe {
        take_ffi_string(chaft_runtime_publish_workspace_direct_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            endpoint_c.as_ptr(),
        ))
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();
    assert_eq!(published["ok"], true);
    assert_eq!(published["value"]["workspaceId"], created.workspace_id);
    assert_eq!(published["value"]["publishedEventCount"], 4);
    assert_eq!(
        published["value"]["publishedEventIds"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    let pulled_json = unsafe {
        take_ffi_string(chaft_runtime_pull_workspace_direct_result_json(
            bob_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            endpoint_c.as_ptr(),
        ))
    };
    let pulled = serde_json::from_str::<Value>(&pulled_json).unwrap();
    assert_eq!(pulled["ok"], true);
    assert_eq!(pulled["value"]["workspaceId"], created.workspace_id);
    assert_eq!(pulled["value"]["fetchedEventCount"], 4);
    assert_eq!(
        pulled["value"]["fetchedEventIds"].as_array().unwrap().len(),
        4
    );
    assert_eq!(pulled["value"]["gapCount"], 0);
    assert!(pulled["value"]["gaps"].as_array().unwrap().is_empty());

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let snapshot = bob
        .workspace_snapshot(WorkspaceId(created.workspace_id))
        .unwrap();
    assert_eq!(snapshot.name, "Chaft FFI Sync");
    assert_eq!(snapshot.channels[0].name, "general");
    assert_eq!(snapshot.timeline[0].body, "Encrypted message");

    shutdown_tx.send(()).unwrap();
    server_thread.join().unwrap();
}

#[test]
fn runtime_direct_network_ffi_classifies_peer_protocol_error() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Protocol Error", "general")
        .unwrap();
    drop(runtime);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    let server_thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut len = [0u8; 4];
        stream.read_exact(&mut len).unwrap();
        let request_len = u32::from_be_bytes(len) as usize;
        let mut request = vec![0; request_len];
        stream.read_exact(&mut request).unwrap();
        stream
            .write_all(&((chaft_net_direct::MAX_FRAME_LEN + 1) as u32).to_be_bytes())
            .unwrap();
    });

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let endpoint = CString::new(endpoint).unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_pull_workspace_direct_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            endpoint.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "runtime_peer_protocol_failed");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("frame length")
    );
    server_thread.join().unwrap();
}

#[test]
fn net_r16_join_response_outbox_rejects_workspace_id_mismatch() {
    let tempdir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let peer_endpoint = format!("direct+tcp://{}", listener.local_addr().unwrap());
    drop(listener);

    let data_dir_c = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint_c = CString::new(peer_endpoint).unwrap();
    let ws_a = CString::new("wrk_alpha").unwrap();
    let payload_c = CString::new(
        serde_json::to_string(&json!({
            "kind": "chaft.workspace-invite.v1",
            "schemaVersion": 1,
            "requestId": "req_mismatch_1",
            "workspaceId": "wrk_beta",
            "inviteId": "inv_mismatch_1",
            "inviteeDeviceId": "dev_mismatch_1",
            "role": "member"
        }))
        .unwrap(),
    )
    .unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_response_outbox_result_json(
            data_dir_c.as_ptr(),
            endpoint_c.as_ptr(),
            ws_a.as_ptr(),
            payload_c.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(
        value["error"]["code"],
        "join_response_outbox_workspace_id_mismatch"
    );
}
