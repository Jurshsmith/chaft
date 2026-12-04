use super::*;

#[test]
fn runtime_access_inboxes_filter_workspace_before_limit_and_keep_newest_first() {
    fn request_payload(request_id: &str, workspace_id: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "deviceId": "dev_bounded_inbox"
        }))
        .unwrap()
    }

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

    fn request_ids(payloads: Vec<Vec<u8>>) -> Vec<String> {
        payloads
            .into_iter()
            .map(|payload| {
                serde_json::from_slice::<Value>(&payload).unwrap()["requestId"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    let request_dir = tempfile::tempdir().unwrap();
    let request_inbox = FileJoinRequestInbox::new(request_dir.path());
    request_inbox
        .submit_join_request(
            Some("wrk_bounded_target"),
            request_payload("req_aaa_target_old", "wrk_bounded_target"),
        )
        .unwrap();
    for index in 0..101 {
        request_inbox
            .submit_join_request(
                Some("wrk_bounded_noise"),
                request_payload(&format!("req_zzz_noise_{index:03}"), "wrk_bounded_noise"),
            )
            .unwrap();
    }
    request_inbox
        .submit_join_request(
            Some("wrk_bounded_target"),
            request_payload("req_aab_target_new", "wrk_bounded_target"),
        )
        .unwrap();
    assert_eq!(
        request_ids(
            request_inbox
                .list_join_requests("wrk_bounded_target", 2)
                .unwrap()
        ),
        ["req_aab_target_new", "req_aaa_target_old"]
    );

    let response_dir = tempfile::tempdir().unwrap();
    let response_inbox = FileJoinResponseInbox::new(response_dir.path());
    response_inbox
        .submit_join_response(
            Some("wrk_bounded_target"),
            response_payload("req_aaa_response_old", "wrk_bounded_target"),
        )
        .unwrap();
    for index in 0..101 {
        response_inbox
            .submit_join_response(
                Some("wrk_bounded_noise"),
                response_payload(
                    &format!("req_zzz_response_noise_{index:03}"),
                    "wrk_bounded_noise",
                ),
            )
            .unwrap();
    }
    response_inbox
        .submit_join_response(
            Some("wrk_bounded_target"),
            response_payload("req_aab_response_new", "wrk_bounded_target"),
        )
        .unwrap();
    assert_eq!(
        request_ids(
            response_inbox
                .list_join_responses("wrk_bounded_target", 2)
                .unwrap()
        ),
        ["req_aab_response_new", "req_aaa_response_old"]
    );
}

#[test]
fn runtime_scoped_access_inbox_ffi_filters_before_limit_and_enforces_response_scope() {
    fn request_payload(request_id: &str, workspace_id: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "deviceId": "dev_scoped_requester"
        }))
        .unwrap()
    }

    fn join_response_payload(request_id: &str, workspace_id: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-response.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "resolution": "declined"
        }))
        .unwrap()
    }

    fn invite_response_payload(
        request_id: &str,
        workspace_id: &str,
        invitee_device_id: &str,
    ) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-invite.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "inviteId": format!("inv_{request_id}"),
            "inviteeDeviceId": invitee_device_id,
            "role": "member"
        }))
        .unwrap()
    }

    fn secure_invite_response_payload(
        request_id: &str,
        workspace_id: &str,
        invitee_device_id: &str,
    ) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-invite-response.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": workspace_id,
            "workspaceName": "Scoped workspace",
            "inviteId": format!("inv_{request_id}"),
            "inviteeDeviceId": invitee_device_id,
            "role": "member",
            "expiresAt": "",
            "responderDeviceId": "dev_scoped_responder",
            "responderPublicKey": "responder-public-key",
            "senderEphemeralPublicKey": "ephemeral-public-key",
            "sealedWorkspaceKey": {
                "mode": "aes256_gcm_siv",
                "key_id": "workspace-key",
                "nonce": [0, 1, 2],
                "aad": [],
                "bytes": [3, 4, 5]
            },
            "peerEndpoint": "",
            "createdAt": "",
            "responderSignature": "responder-signature"
        }))
        .unwrap()
    }

    let request_dir = tempfile::tempdir().unwrap();
    let request_inbox = FileJoinRequestInbox::new(request_dir.path());
    request_inbox
        .submit_join_request(
            Some("wrk_scoped_target"),
            request_payload("req_scoped_target", "wrk_scoped_target"),
        )
        .unwrap();
    for index in 0..101 {
        request_inbox
            .submit_join_request(
                Some("wrk_scoped_foreign"),
                request_payload(
                    &format!("req_scoped_foreign_{index:03}"),
                    "wrk_scoped_foreign",
                ),
            )
            .unwrap();
    }
    let request_dir_c = CString::new(request_dir.path().to_string_lossy().as_bytes()).unwrap();
    let target_workspace_c = CString::new("wrk_scoped_target").unwrap();
    let scoped_requests_json = unsafe {
        take_ffi_string(
            chaft_runtime_list_join_request_inbox_for_workspace_result_json(
                request_dir_c.as_ptr(),
                target_workspace_c.as_ptr(),
                1,
            ),
        )
    };
    let scoped_requests = serde_json::from_str::<Value>(&scoped_requests_json).unwrap();
    assert_eq!(scoped_requests["ok"], true);
    assert_eq!(
        scoped_requests["value"]["entries"][0]["entryId"],
        "req_scoped_target"
    );

    let response_dir = tempfile::tempdir().unwrap();
    let response_inbox = FileJoinResponseInbox::new(response_dir.path());
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            join_response_payload("req_scoped_pending", "wrk_scoped_response"),
        )
        .unwrap();
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            secure_invite_response_payload(
                "req_scoped_secure_local_pending",
                "wrk_scoped_response",
                "dev_scoped_local",
            ),
        )
        .unwrap();
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            secure_invite_response_payload(
                "req_scoped_secure_foreign_pending",
                "wrk_scoped_response",
                "dev_scoped_foreign",
            ),
        )
        .unwrap();
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            invite_response_payload(
                "req_scoped_local_pending",
                "wrk_scoped_response",
                "dev_scoped_local",
            ),
        )
        .unwrap();
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            invite_response_payload(
                "req_scoped_local_unrelated",
                "wrk_scoped_response",
                "dev_scoped_local",
            ),
        )
        .unwrap();
    response_inbox
        .submit_join_response(
            Some("wrk_scoped_response"),
            invite_response_payload(
                "req_scoped_foreign_pending",
                "wrk_scoped_response",
                "dev_scoped_foreign",
            ),
        )
        .unwrap();
    for index in 0..101 {
        response_inbox
            .submit_join_response(
                Some("wrk_scoped_response"),
                invite_response_payload(
                    &format!("req_scoped_foreign_response_{index:03}"),
                    "wrk_scoped_response",
                    "dev_scoped_foreign",
                ),
            )
            .unwrap();
    }
    let response_dir_c = CString::new(response_dir.path().to_string_lossy().as_bytes()).unwrap();
    let local_device_c = CString::new("dev_scoped_local").unwrap();
    let pending_ids_c = CString::new(
        r#"["req_scoped_pending","req_scoped_local_pending","req_scoped_foreign_pending","req_scoped_secure_local_pending","req_scoped_secure_foreign_pending"]"#,
    )
    .unwrap();
    let scoped_responses_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_response_inbox_scoped_result_json(
            response_dir_c.as_ptr(),
            local_device_c.as_ptr(),
            pending_ids_c.as_ptr(),
            3,
        ))
    };
    let scoped_responses = serde_json::from_str::<Value>(&scoped_responses_json).unwrap();
    assert_eq!(scoped_responses["ok"], true);
    let entries = scoped_responses["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    let entry_ids = entries
        .iter()
        .map(|entry| entry["entryId"].as_str().unwrap())
        .collect::<HashSet<_>>();
    assert!(entry_ids.contains("req_scoped_pending"));
    assert!(entry_ids.contains("req_scoped_local_pending"));
    assert!(entry_ids.contains("req_scoped_secure_local_pending"));
    assert!(!entry_ids.contains("req_scoped_local_unrelated"));
    assert!(!entry_ids.contains("req_scoped_foreign_pending"));
    assert!(!entry_ids.contains("req_scoped_secure_foreign_pending"));
}

#[test]
fn runtime_join_request_inbox_capacity_prunes_oldest_valid_entry() {
    let request_dir = tempfile::tempdir().unwrap();
    let inbox_dir = request_dir.path().join("join-request-inbox");
    std::fs::create_dir_all(&inbox_dir).unwrap();
    for index in 0..JOIN_REQUEST_INBOX_MAX_ENTRIES {
        let request_id = format!("req_capacity_{index:04}");
        let request_text = serde_json::to_string(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": "wrk_capacity",
            "deviceId": "dev_capacity"
        }))
        .unwrap();
        let entry = json!({
            "schemaVersion": 1,
            "entryId": request_id,
            "workspaceId": "wrk_capacity",
            "receivedAtUnixMs": index,
            "requestText": request_text
        });
        std::fs::write(
            inbox_dir.join(format!("req_capacity_{index:04}.json")),
            serde_json::to_vec(&entry).unwrap(),
        )
        .unwrap();
    }

    let oldest_path = inbox_dir.join("req_capacity_0000.json");
    let oldest_entry =
        serde_json::from_slice::<Value>(&std::fs::read(&oldest_path).unwrap()).unwrap();
    FileJoinRequestInbox::new(request_dir.path())
        .submit_join_request(
            Some("wrk_capacity"),
            oldest_entry["requestText"]
                .as_str()
                .unwrap()
                .as_bytes()
                .to_vec(),
        )
        .unwrap();
    assert!(oldest_path.exists());

    let newest_id = "req_capacity_newest";
    let newest_payload = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": newest_id,
        "workspaceId": "wrk_capacity",
        "deviceId": "dev_capacity"
    }))
    .unwrap();
    FileJoinRequestInbox::new(request_dir.path())
        .submit_join_request(Some("wrk_capacity"), newest_payload)
        .unwrap();

    assert!(!oldest_path.exists());
    assert!(inbox_dir.join(format!("{newest_id}.json")).exists());
    assert_eq!(
        std::fs::read_dir(&inbox_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .count(),
        JOIN_REQUEST_INBOX_MAX_ENTRIES
    );
}

#[test]
fn runtime_join_response_inbox_capacity_prunes_oldest_valid_entry() {
    let response_dir = tempfile::tempdir().unwrap();
    let inbox_dir = response_dir.path().join("join-response-inbox");
    std::fs::create_dir_all(&inbox_dir).unwrap();
    for index in 0..JOIN_RESPONSE_INBOX_MAX_ENTRIES {
        let request_id = format!("req_response_capacity_{index:04}");
        let response_text = serde_json::to_string(&json!({
            "kind": "chaft.workspace-invite.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": "wrk_response_capacity",
            "inviteId": format!("inv_response_capacity_{index:04}"),
            "inviteeDeviceId": "dev_response_capacity",
            "role": "member"
        }))
        .unwrap();
        let entry = json!({
            "schemaVersion": 1,
            "entryId": request_id,
            "requestId": request_id,
            "workspaceId": "wrk_response_capacity",
            "receivedAtUnixMs": index,
            "responseText": response_text
        });
        std::fs::write(
            inbox_dir.join(format!("req_response_capacity_{index:04}.json")),
            serde_json::to_vec(&entry).unwrap(),
        )
        .unwrap();
    }

    let oldest_path = inbox_dir.join("req_response_capacity_0000.json");
    let oldest_entry =
        serde_json::from_slice::<Value>(&std::fs::read(&oldest_path).unwrap()).unwrap();
    FileJoinResponseInbox::new(response_dir.path())
        .submit_join_response(
            Some("wrk_response_capacity"),
            oldest_entry["responseText"]
                .as_str()
                .unwrap()
                .as_bytes()
                .to_vec(),
        )
        .unwrap();
    assert!(oldest_path.exists());

    let newest_id = "req_response_capacity_newest";
    let newest_payload = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-invite.v1",
        "schemaVersion": 1,
        "requestId": newest_id,
        "workspaceId": "wrk_response_capacity",
        "inviteId": "inv_response_capacity_newest",
        "inviteeDeviceId": "dev_response_capacity",
        "role": "member"
    }))
    .unwrap();
    FileJoinResponseInbox::new(response_dir.path())
        .submit_join_response(Some("wrk_response_capacity"), newest_payload)
        .unwrap();

    assert!(!oldest_path.exists());
    assert!(inbox_dir.join(format!("{newest_id}.json")).exists());
    assert_eq!(
        std::fs::read_dir(&inbox_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .count(),
        JOIN_RESPONSE_INBOX_MAX_ENTRIES
    );
}

#[test]
fn runtime_access_inboxes_reject_conflicting_duplicate_request_ids() {
    let request_dir = tempfile::tempdir().unwrap();
    let request_inbox = FileJoinRequestInbox::new(request_dir.path());
    let request = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_duplicate_request",
        "deviceId": "dev_duplicate_request",
        "note": "original"
    }))
    .unwrap();
    request_inbox
        .submit_join_request(Some("wrk_duplicate_one"), request.clone())
        .unwrap();
    request_inbox
        .submit_join_request(Some("wrk_duplicate_one"), request.clone())
        .unwrap();
    let conflicting_request = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_duplicate_request",
        "deviceId": "dev_duplicate_request",
        "note": "changed"
    }))
    .unwrap();
    assert!(
        request_inbox
            .submit_join_request(Some("wrk_duplicate_one"), conflicting_request)
            .unwrap_err()
            .to_string()
            .contains("conflicts with an existing request")
    );
    assert!(
        request_inbox
            .submit_join_request(Some("wrk_duplicate_two"), request.clone())
            .unwrap_err()
            .to_string()
            .contains("conflicts with an existing request")
    );
    assert_eq!(
        request_inbox
            .list_join_requests("wrk_duplicate_one", 10)
            .unwrap(),
        [request]
    );

    let response_dir = tempfile::tempdir().unwrap();
    let response_inbox = FileJoinResponseInbox::new(response_dir.path());
    let response = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-response.v1",
        "schemaVersion": 1,
        "requestId": "req_duplicate_response",
        "workspaceId": "wrk_duplicate_one",
        "resolution": "declined",
        "message": "original"
    }))
    .unwrap();
    response_inbox
        .submit_join_response(Some("wrk_duplicate_one"), response.clone())
        .unwrap();
    response_inbox
        .submit_join_response(Some("wrk_duplicate_one"), response.clone())
        .unwrap();
    let conflicting_response = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-response.v1",
        "schemaVersion": 1,
        "requestId": "req_duplicate_response",
        "workspaceId": "wrk_duplicate_one",
        "resolution": "declined",
        "message": "changed"
    }))
    .unwrap();
    assert!(
        response_inbox
            .submit_join_response(Some("wrk_duplicate_one"), conflicting_response)
            .unwrap_err()
            .to_string()
            .contains("conflicts with an existing response")
    );
    let response_for_other_workspace = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-response.v1",
        "schemaVersion": 1,
        "requestId": "req_duplicate_response",
        "workspaceId": "wrk_duplicate_two",
        "resolution": "declined",
        "message": "original"
    }))
    .unwrap();
    assert!(
        response_inbox
            .submit_join_response(Some("wrk_duplicate_two"), response_for_other_workspace)
            .unwrap_err()
            .to_string()
            .contains("conflicts with an existing response")
    );
    assert_eq!(
        response_inbox
            .list_join_responses("wrk_duplicate_one", 10)
            .unwrap(),
        [response]
    );
}

#[test]
fn runtime_access_inboxes_atomically_reject_concurrent_conflicting_duplicates() {
    fn race<T, F>(inbox: T, first: Vec<u8>, second: Vec<u8>, submit: F) -> Vec<Result<(), String>>
    where
        T: Clone + Send + 'static,
        F: Fn(T, Vec<u8>) -> Result<(), String> + Copy + Send + 'static,
    {
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        [first, second]
            .into_iter()
            .map(|payload| {
                let barrier = barrier.clone();
                let inbox = inbox.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    submit(inbox, payload)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    }

    let request_dir = tempfile::tempdir().unwrap();
    let request_inbox = FileJoinRequestInbox::new(request_dir.path());
    let request_results = race(
        request_inbox.clone(),
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": "req_concurrent_conflict",
            "workspaceId": "wrk_concurrent_conflict",
            "deviceId": "dev_concurrent_one"
        }))
        .unwrap(),
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": "req_concurrent_conflict",
            "workspaceId": "wrk_concurrent_conflict",
            "deviceId": "dev_concurrent_two"
        }))
        .unwrap(),
        |inbox, payload| {
            inbox
                .submit_join_request(Some("wrk_concurrent_conflict"), payload)
                .map_err(|error| error.to_string())
        },
    );
    assert_eq!(
        request_results
            .iter()
            .filter(|result| result.is_ok())
            .count(),
        1
    );
    assert_eq!(
        request_results
            .iter()
            .filter(|result| result
                .as_ref()
                .is_err_and(|error| error.contains("conflicts with an existing request")))
            .count(),
        1
    );
    assert_eq!(
        request_inbox
            .list_join_requests("wrk_concurrent_conflict", 10)
            .unwrap()
            .len(),
        1
    );

    let response_dir = tempfile::tempdir().unwrap();
    let response_inbox = FileJoinResponseInbox::new(response_dir.path());
    let response_results = race(
        response_inbox.clone(),
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-response.v1",
            "schemaVersion": 1,
            "requestId": "req_concurrent_response",
            "workspaceId": "wrk_concurrent_conflict",
            "resolution": "declined",
            "message": "first"
        }))
        .unwrap(),
        serde_json::to_vec(&json!({
            "kind": "chaft.workspace-join-response.v1",
            "schemaVersion": 1,
            "requestId": "req_concurrent_response",
            "workspaceId": "wrk_concurrent_conflict",
            "resolution": "declined",
            "message": "second"
        }))
        .unwrap(),
        |inbox, payload| {
            inbox
                .submit_join_response(Some("wrk_concurrent_conflict"), payload)
                .map_err(|error| error.to_string())
        },
    );
    assert_eq!(
        response_results
            .iter()
            .filter(|result| result.is_ok())
            .count(),
        1
    );
    assert_eq!(
        response_results
            .iter()
            .filter(|result| result
                .as_ref()
                .is_err_and(|error| error.contains("conflicts with an existing response")))
            .count(),
        1
    );
    assert_eq!(
        response_inbox
            .list_join_responses("wrk_concurrent_conflict", 10)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn runtime_access_inboxes_reject_incomplete_or_unsupported_secure_envelopes() {
    let request_dir = tempfile::tempdir().unwrap();
    let request_inbox = FileJoinRequestInbox::new(request_dir.path());
    let incomplete_claim = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-invite-claim.v1",
        "schemaVersion": 1,
        "requestId": "req_incomplete_claim",
        "workspaceId": "wrk_secure_ingress",
        "inviteId": "inv_incomplete_claim",
        "deviceId": "dev_incomplete_claim",
        "displayName": "Incomplete Claimant"
    }))
    .unwrap();
    assert!(
        request_inbox
            .submit_join_request(Some("wrk_secure_ingress"), incomplete_claim.clone())
            .unwrap_err()
            .to_string()
            .contains("invite claim payload is incomplete")
    );

    let unsupported_request = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-request.v2",
        "schemaVersion": 1,
        "requestId": "req_unsupported",
        "deviceId": "dev_unsupported"
    }))
    .unwrap();
    assert!(
        request_inbox
            .submit_join_request(Some("wrk_secure_ingress"), unsupported_request)
            .unwrap_err()
            .to_string()
            .contains("kind is unsupported")
    );

    let missing_device = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_missing_device"
    }))
    .unwrap();
    assert!(
        request_inbox
            .submit_join_request(Some("wrk_secure_ingress"), missing_device)
            .unwrap_err()
            .to_string()
            .contains("must include deviceId")
    );

    let outbox_dir_c = CString::new(request_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let workspace_id = CString::new("wrk_secure_ingress").unwrap();
    let incomplete_claim_c = CString::new(incomplete_claim).unwrap();
    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            incomplete_claim_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], false);
    assert_eq!(queued["error"]["code"], "join_request_payload_invalid");

    let response_dir = tempfile::tempdir().unwrap();
    let response_inbox = FileJoinResponseInbox::new(response_dir.path());
    let missing_schema = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-invite.v1",
        "requestId": "req_missing_schema",
        "workspaceId": "wrk_secure_ingress",
        "inviteId": "inv_missing_schema",
        "inviteeDeviceId": "dev_missing_schema",
        "role": "member"
    }))
    .unwrap();
    assert!(
        response_inbox
            .submit_join_response(Some("wrk_secure_ingress"), missing_schema)
            .unwrap_err()
            .to_string()
            .contains("schema version must be 1")
    );
    let missing_legacy_role = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-invite.v1",
        "schemaVersion": 1,
        "requestId": "req_missing_role",
        "workspaceId": "wrk_secure_ingress",
        "inviteId": "inv_missing_role",
        "inviteeDeviceId": "dev_missing_role"
    }))
    .unwrap();
    assert!(
        response_inbox
            .submit_join_response(Some("wrk_secure_ingress"), missing_legacy_role)
            .unwrap_err()
            .to_string()
            .contains("must include role")
    );
    let incomplete_response = serde_json::to_vec(&json!({
        "kind": "chaft.workspace-invite-response.v1",
        "schemaVersion": 1,
        "requestId": "req_incomplete_response",
        "workspaceId": "wrk_secure_ingress",
        "inviteeDeviceId": "dev_incomplete_response"
    }))
    .unwrap();
    assert!(
        response_inbox
            .submit_join_response(Some("wrk_secure_ingress"), incomplete_response)
            .unwrap_err()
            .to_string()
            .contains("secure invite response payload is incomplete")
    );
}

#[test]
fn runtime_pull_join_requests_direct_ffi_fails_closed_when_remote_listing_is_disabled() {
    let relay_dir = tempfile::tempdir().unwrap();
    let local_dir = tempfile::tempdir().unwrap();
    let relay = LocalRuntime::open(relay_dir.path(), None).unwrap();
    let created = relay
        .create_workspace("Chaft FFI Join Request Relay", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    drop(relay);

    let relay_dir_c = CString::new(relay_dir.path().to_string_lossy().as_bytes()).unwrap();
    let local_dir_c = CString::new(local_dir.path().to_string_lossy().as_bytes()).unwrap();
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

    let request_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_pull_joiner_123",
        "workspaceId": workspace_id.0,
        "deviceId": "dev_pull_joiner_123",
        "displayName": "Pull Joiner"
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

    let pulled_json = unsafe {
        take_ffi_string(chaft_runtime_pull_join_requests_direct_result_json(
            local_dir_c.as_ptr(),
            endpoint_c.as_ptr(),
            workspace_id_c.as_ptr(),
            10,
        ))
    };
    let pulled = serde_json::from_str::<Value>(&pulled_json).unwrap();
    assert_eq!(pulled["ok"], false, "{pulled_json}");
    assert_eq!(pulled["error"]["code"], "runtime_pull_join_requests_failed");
    assert!(
        pulled["error"]["message"]
            .as_str()
            .unwrap()
            .contains("remote join request listing is disabled")
    );

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_inbox_result_json(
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
fn runtime_join_request_outbox_ffi_queues_marks_and_acks_entries() {
    let outbox_dir = tempfile::tempdir().unwrap();
    let outbox_dir_c = CString::new(outbox_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let workspace_id = CString::new("wrk_outbox_123").unwrap();
    let request_payload = serde_json::to_string(&json!({
        "kind": "chaft.workspace-join-request.v1",
        "schemaVersion": 1,
        "requestId": "req_outbox_123",
        "workspaceId": "wrk_outbox_123",
        "deviceId": "dev_outbox_123",
        "displayName": "Outbox Person"
    }))
    .unwrap();
    let request_payload_c = CString::new(request_payload).unwrap();

    let queued_json = unsafe {
        take_ffi_string(chaft_runtime_queue_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            request_payload_c.as_ptr(),
        ))
    };
    let queued = serde_json::from_str::<Value>(&queued_json).unwrap();
    assert_eq!(queued["ok"], true);
    assert_eq!(queued["value"]["entry"]["entryId"], "req_outbox_123");
    assert_eq!(queued["value"]["entry"]["status"], "pending");
    assert_eq!(queued["value"]["entry"]["attemptCount"], 0);

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    let entries = listed["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["requestId"], "req_outbox_123");

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 1);

    let entry_id = CString::new("req_outbox_123").unwrap();
    let failed = CString::new("failed").unwrap();
    let error = CString::new("peer offline").unwrap();
    let marked_json = unsafe {
        take_ffi_string(chaft_runtime_mark_join_request_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
            failed.as_ptr(),
            error.as_ptr(),
        ))
    };
    let marked = serde_json::from_str::<Value>(&marked_json).unwrap();
    assert_eq!(marked["ok"], true);
    assert_eq!(marked["value"]["entry"]["status"], "failed");
    assert_eq!(marked["value"]["entry"]["error"], "peer offline");
    assert_eq!(marked["value"]["entry"]["attemptCount"], 1);
    let last_attempt_at = marked["value"]["entry"]["lastAttemptAtUnixMs"]
        .as_u64()
        .unwrap();
    let next_attempt_after = marked["value"]["entry"]["nextAttemptAfterUnixMs"]
        .as_u64()
        .unwrap();
    assert!(next_attempt_after > last_attempt_at);

    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 0);

    let acked_json = unsafe {
        take_ffi_string(chaft_runtime_ack_join_request_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
        ))
    };
    let acked = serde_json::from_str::<Value>(&acked_json).unwrap();
    assert_eq!(acked["ok"], true);
    assert_eq!(acked["value"]["entryId"], "req_outbox_123");

    let relisted_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let relisted = serde_json::from_str::<Value>(&relisted_json).unwrap();
    assert_eq!(relisted["ok"], true);
    assert_eq!(relisted["value"]["entries"].as_array().unwrap().len(), 0);
}

#[test]
fn runtime_join_request_outbound_ffi_rejects_invalid_identity_and_workspace_before_delivery() {
    let outbox_dir = tempfile::tempdir().unwrap();
    let outbox_dir_c = CString::new(outbox_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:1").unwrap();
    let workspace_id = CString::new("wrk_outbound_validation").unwrap();

    let queue_request = |request: Value, workspace_id: &CString| {
        let request = CString::new(serde_json::to_string(&request).unwrap()).unwrap();
        let result_json = unsafe {
            take_ffi_string(chaft_runtime_queue_join_request_outbox_result_json(
                outbox_dir_c.as_ptr(),
                endpoint.as_ptr(),
                workspace_id.as_ptr(),
                request.as_ptr(),
            ))
        };
        serde_json::from_str::<Value>(&result_json).unwrap()
    };
    let submit_request = |request: Value, workspace_id: &CString| {
        let request = CString::new(serde_json::to_string(&request).unwrap()).unwrap();
        let result_json = unsafe {
            take_ffi_string(chaft_runtime_submit_join_request_direct_result_json(
                endpoint.as_ptr(),
                workspace_id.as_ptr(),
                request.as_ptr(),
            ))
        };
        serde_json::from_str::<Value>(&result_json).unwrap()
    };
    let join_request = |request_id: &str, display_name: String, payload_workspace_id: &str| {
        json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": request_id,
            "workspaceId": payload_workspace_id,
            "deviceId": "dev_outbound_validation",
            "displayName": display_name
        })
    };

    let blank_name = join_request(
        "req_outbound_blank_name",
        " \t\n ".to_owned(),
        "wrk_outbound_validation",
    );
    let queued_blank = queue_request(blank_name.clone(), &workspace_id);
    assert_eq!(queued_blank["ok"], false);
    assert_eq!(
        queued_blank["error"]["code"],
        "join_request_display_name_required"
    );
    let submitted_blank = submit_request(blank_name, &workspace_id);
    assert_eq!(submitted_blank["ok"], false);
    assert_eq!(
        submitted_blank["error"]["code"],
        "join_request_display_name_required"
    );

    let oversized_name = join_request(
        "req_outbound_oversized_name",
        "a".repeat(DEVICE_DISPLAY_NAME_MAX_BYTES + 1),
        "wrk_outbound_validation",
    );
    let queued_oversized = queue_request(oversized_name.clone(), &workspace_id);
    assert_eq!(queued_oversized["ok"], false);
    assert_eq!(
        queued_oversized["error"]["code"],
        "join_request_display_name_too_large"
    );
    let submitted_oversized = submit_request(oversized_name, &workspace_id);
    assert_eq!(submitted_oversized["ok"], false);
    assert_eq!(
        submitted_oversized["error"]["code"],
        "join_request_display_name_too_large"
    );

    let mismatched_workspace = join_request(
        "req_outbound_workspace_mismatch",
        "Outbound Person".to_owned(),
        "wrk_other",
    );
    let queued_mismatch = queue_request(mismatched_workspace.clone(), &workspace_id);
    assert_eq!(queued_mismatch["ok"], false);
    assert_eq!(
        queued_mismatch["error"]["code"],
        "join_request_workspace_id_mismatch"
    );
    let submitted_mismatch = submit_request(mismatched_workspace, &workspace_id);
    assert_eq!(submitted_mismatch["ok"], false);
    assert_eq!(
        submitted_mismatch["error"]["code"],
        "join_request_workspace_id_mismatch"
    );

    let listed_json = unsafe {
        take_ffi_string(chaft_runtime_list_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let listed = serde_json::from_str::<Value>(&listed_json).unwrap();
    assert_eq!(listed["ok"], true);
    assert!(listed["value"]["entries"].as_array().unwrap().is_empty());

    let legacy_outbox_dir = outbox_dir.path().join("join-request-outbox");
    std::fs::create_dir_all(&legacy_outbox_dir).unwrap();
    let persist_legacy_entry = |entry_id: &str, entry_workspace_id: &str, request: Value| {
        std::fs::write(
            legacy_outbox_dir.join(format!("{entry_id}.json")),
            serde_json::to_vec_pretty(&json!({
                "schemaVersion": 1,
                "entryId": entry_id,
                "requestId": entry_id,
                "workspaceId": entry_workspace_id,
                "peerEndpoint": "direct+tcp://127.0.0.1:1",
                "createdAtUnixMs": 1,
                "updatedAtUnixMs": 1,
                "attemptCount": 0,
                "status": "pending",
                "requestText": serde_json::to_string(&request).unwrap()
            }))
            .unwrap(),
        )
        .unwrap();
    };
    let submit_legacy_entry = |entry_id: &str| {
        let entry_id = CString::new(entry_id).unwrap();
        let result_json = unsafe {
            take_ffi_string(
                chaft_runtime_submit_join_request_outbox_entry_direct_result_json(
                    outbox_dir_c.as_ptr(),
                    entry_id.as_ptr(),
                ),
            )
        };
        serde_json::from_str::<Value>(&result_json).unwrap()
    };

    let legacy_blank_id = "req_legacy_blank_name";
    persist_legacy_entry(
        legacy_blank_id,
        "wrk_outbound_validation",
        join_request(legacy_blank_id, "  ".to_owned(), "wrk_outbound_validation"),
    );
    let legacy_blank = submit_legacy_entry(legacy_blank_id);
    assert_eq!(legacy_blank["ok"], false);
    assert_eq!(
        legacy_blank["error"]["code"],
        "join_request_display_name_required"
    );

    let legacy_mismatch_id = "req_legacy_workspace_mismatch";
    persist_legacy_entry(
        legacy_mismatch_id,
        "wrk_outbound_validation",
        join_request(legacy_mismatch_id, "Legacy Person".to_owned(), "wrk_other"),
    );
    let legacy_mismatch = submit_legacy_entry(legacy_mismatch_id);
    assert_eq!(legacy_mismatch["ok"], false);
    assert_eq!(
        legacy_mismatch["error"]["code"],
        "join_request_outbox_payload_workspace_mismatch"
    );

    let valid_after_legacy = join_request(
        "req_valid_after_legacy",
        "Valid Person".to_owned(),
        "wrk_outbound_validation",
    );
    let queued_valid = queue_request(valid_after_legacy, &workspace_id);
    assert_eq!(queued_valid["ok"], true);
    let due_json = unsafe {
        take_ffi_string(chaft_runtime_list_due_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            10,
        ))
    };
    let due = serde_json::from_str::<Value>(&due_json).unwrap();
    assert_eq!(due["ok"], true);
    let due_entries = due["value"]["entries"].as_array().unwrap();
    assert_eq!(due_entries.len(), 1);
    assert_eq!(due_entries[0]["entryId"], "req_valid_after_legacy");
    assert!(
        legacy_outbox_dir
            .join(format!("{legacy_blank_id}.invalid"))
            .exists()
    );
    assert!(
        legacy_outbox_dir
            .join(format!("{legacy_mismatch_id}.invalid"))
            .exists()
    );
}

#[test]
fn runtime_outbox_ffi_requeue_resets_terminal_status_and_mark_refuses_ack_resurrection() {
    let outbox_dir = tempfile::tempdir().unwrap();
    let outbox_dir_c = CString::new(outbox_dir.path().to_string_lossy().as_bytes()).unwrap();
    let endpoint = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let workspace_id = CString::new("wrk_ffi01_requeue").unwrap();
    let entry_id = CString::new("req_ffi01_requeue").unwrap();
    let delivered = CString::new("delivered").unwrap();

    let req_payload = CString::new(
        serde_json::to_string(&json!({
            "kind": "chaft.workspace-join-request.v1",
            "schemaVersion": 1,
            "requestId": "req_ffi01_requeue",
            "workspaceId": "wrk_ffi01_requeue",
            "deviceId": "dev_ffi01_requeue",
            "displayName": "FFI01 Person"
        }))
        .unwrap(),
    )
    .unwrap();

    let queued = parse_ffi_json(unsafe {
        chaft_runtime_queue_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            req_payload.as_ptr(),
        )
    });
    assert_eq!(queued["ok"], true);
    assert_eq!(queued["value"]["entry"]["status"], "pending");

    let marked = parse_ffi_json(unsafe {
        chaft_runtime_mark_join_request_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
            delivered.as_ptr(),
            std::ptr::null(),
        )
    });
    assert_eq!(marked["ok"], true);
    assert_eq!(marked["value"]["entry"]["status"], "delivered");

    // Re-queueing after Delivered must reset status back to Pending (FFI-01).
    let requeued = parse_ffi_json(unsafe {
        chaft_runtime_queue_join_request_outbox_result_json(
            outbox_dir_c.as_ptr(),
            endpoint.as_ptr(),
            workspace_id.as_ptr(),
            req_payload.as_ptr(),
        )
    });
    assert_eq!(requeued["ok"], true);
    assert_eq!(requeued["value"]["entry"]["status"], "pending");

    let due = parse_ffi_json(unsafe {
        chaft_runtime_list_due_join_request_outbox_result_json(outbox_dir_c.as_ptr(), 10)
    });
    assert_eq!(due["ok"], true);
    assert_eq!(due["value"]["entries"].as_array().unwrap().len(), 1);

    // Ack removes entry; subsequent mark must fail and must NOT resurrect it.
    let acked = parse_ffi_json(unsafe {
        chaft_runtime_ack_join_request_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
        )
    });
    assert_eq!(acked["ok"], true);

    let resurrected = parse_ffi_json(unsafe {
        chaft_runtime_mark_join_request_outbox_entry_result_json(
            outbox_dir_c.as_ptr(),
            entry_id.as_ptr(),
            delivered.as_ptr(),
            std::ptr::null(),
        )
    });
    assert_eq!(resurrected["ok"], false);

    let listed = parse_ffi_json(unsafe {
        chaft_runtime_list_join_request_outbox_result_json(outbox_dir_c.as_ptr(), 10)
    });
    assert_eq!(listed["ok"], true);
    assert!(listed["value"]["entries"].as_array().unwrap().is_empty());
}

#[test]
fn runtime_ffi_rejects_oversized_inputs_across_newly_bounded_fields() {
    let dir = tempfile::tempdir().unwrap();
    let dir_c = CString::new(dir.path().to_string_lossy().as_bytes()).unwrap();
    let ws_c = CString::new("wrk_bounds").unwrap();

    let oversized_response = CString::new("r".repeat(256 * 1024 + 1)).unwrap();
    let staged = parse_ffi_json(unsafe {
        chaft_runtime_stage_join_response_inbox_result_json(
            dir_c.as_ptr(),
            ws_c.as_ptr(),
            oversized_response.as_ptr(),
        )
    });
    assert_eq!(staged["ok"], false);
    assert_eq!(staged["error"]["code"], "join_response_too_large");

    let oversized_artifact = CString::new("a".repeat(64 * 1024 + 1)).unwrap();
    let name_c = CString::new("Alice").unwrap();
    let note_c = CString::new("hi").unwrap();
    let ep_c = CString::new("direct+tcp://127.0.0.1:7777").unwrap();
    let prep = parse_ffi_json(unsafe {
        chaft_runtime_prepare_workspace_invite_claim_result_json(
            dir_c.as_ptr(),
            std::ptr::null(),
            oversized_artifact.as_ptr(),
            name_c.as_ptr(),
            note_c.as_ptr(),
            ep_c.as_ptr(),
        )
    });
    assert_eq!(prep["ok"], false);
    assert_eq!(prep["error"]["code"], "artifact_json_too_large");
}
