use super::*;

#[test]
fn fetch_blobs_response_rejects_more_blobs_than_requested_before_hashing() {
    let requested = BTreeSet::from(["0".repeat(64)]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: vec![
            WireBlobEnvelope {
                hash: "not-a-hash".to_owned(),
                bytes: Vec::new(),
            },
            WireBlobEnvelope {
                hash: "also-not-a-hash".to_owned(),
                bytes: Vec::new(),
            },
        ],
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-blobs blob count 2 exceeds requested limit 1"));
}

#[test]
fn fetch_blobs_response_rejects_duplicate_descriptors() {
    let descriptor = describe_blob(b"duplicate returned descriptor", 4);
    let requested = BTreeSet::from([
        descriptor.hash.clone(),
        blob_hash(b"other requested descriptor"),
    ]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: vec![
            descriptor_to_wire(&descriptor),
            descriptor_to_wire(&descriptor),
        ],
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned duplicate blob descriptor"));
}

#[test]
fn fetch_blobs_response_rejects_more_descriptors_than_requested_before_conversion() {
    let requested = BTreeSet::from(["0".repeat(64)]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: vec![
            WireBlobDescriptor {
                hash: "not-a-hash".to_owned(),
                byte_len: 0,
                chunk_size: 0,
                chunk_hashes: Vec::new(),
            },
            WireBlobDescriptor {
                hash: "also-not-a-hash".to_owned(),
                byte_len: 0,
                chunk_size: 0,
                chunk_hashes: Vec::new(),
            },
        ],
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-blobs descriptor count 2 exceeds requested limit 1"));
}

#[test]
fn fetch_blob_availability_response_rejects_duplicate_entries() {
    let hash = blob_hash(b"duplicate returned availability");
    let requested = BTreeSet::from([hash.clone(), blob_hash(b"other requested availability")]);
    let availability = BlobAvailability {
        hash,
        has_whole_blob: true,
        descriptor: None,
        available_chunk_hashes: Vec::new(),
        missing_chunk_hashes: Vec::new(),
    };
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: vec![
            availability_to_wire(&availability),
            availability_to_wire(&availability),
        ],
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blob_availability_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned duplicate blob availability"));
}

#[test]
fn fetch_blob_availability_response_rejects_more_entries_than_requested_before_conversion() {
    let requested = BTreeSet::from(["0".repeat(64)]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: vec![
            WireBlobAvailability {
                hash: "not-a-hash".to_owned(),
                has_whole_blob: false,
                descriptor: None,
                available_chunk_hashes: Vec::new(),
                missing_chunk_hashes: Vec::new(),
            },
            WireBlobAvailability {
                hash: "also-not-a-hash".to_owned(),
                has_whole_blob: false,
                descriptor: None,
                available_chunk_hashes: Vec::new(),
                missing_chunk_hashes: Vec::new(),
            },
        ],
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blob_availability_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(
        error.contains("fetch-blob-availability availability count 2 exceeds requested limit 1")
    );
}

#[test]
fn fetch_blobs_response_rejects_more_availability_than_requested_before_conversion() {
    let requested = BTreeSet::from(["0".repeat(64)]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: vec![
            WireBlobAvailability {
                hash: "not-a-hash".to_owned(),
                has_whole_blob: false,
                descriptor: None,
                available_chunk_hashes: Vec::new(),
                missing_chunk_hashes: Vec::new(),
            },
            WireBlobAvailability {
                hash: "also-not-a-hash".to_owned(),
                has_whole_blob: false,
                descriptor: None,
                available_chunk_hashes: Vec::new(),
                missing_chunk_hashes: Vec::new(),
            },
        ],
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-blobs availability count 2 exceeds requested limit 1"));
}

#[test]
fn fetch_blobs_response_rejects_noncanonical_availability_available_chunk_hash() {
    let descriptor = describe_blob(b"availability available chunk case", 8);
    let requested = BTreeSet::from([descriptor.hash.clone()]);
    let mut available_chunk_hash = descriptor.chunk_hashes[0].clone();
    available_chunk_hash.make_ascii_uppercase();
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: vec![WireBlobAvailability {
            hash: descriptor.hash.clone(),
            has_whole_blob: false,
            descriptor: Some(descriptor_to_wire(&descriptor)),
            available_chunk_hashes: vec![available_chunk_hash],
            missing_chunk_hashes: descriptor.chunk_hashes[1..].to_vec(),
        }],
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("blob availability available chunk non-canonical blob hash"));
}

#[test]
fn fetch_blob_availability_response_rejects_noncanonical_missing_chunk_hash() {
    let descriptor = describe_blob(b"availability missing chunk case", 8);
    let requested = BTreeSet::from([descriptor.hash.clone()]);
    let mut missing_chunk_hash = descriptor.chunk_hashes[1].clone();
    missing_chunk_hash.make_ascii_uppercase();
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: vec![WireBlobAvailability {
            hash: descriptor.hash.clone(),
            has_whole_blob: false,
            descriptor: Some(descriptor_to_wire(&descriptor)),
            available_chunk_hashes: vec![descriptor.chunk_hashes[0].clone()],
            missing_chunk_hashes: vec![missing_chunk_hash],
        }],
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blob_availability_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("blob availability missing chunk non-canonical blob hash"));
}

#[test]
fn blob_put_request_does_not_require_event_store_lock() {
    let store = Arc::new(Mutex::new(EventStore::open_in_memory().unwrap()));
    let poisoned_store = Arc::clone(&store);
    let _ = std::thread::spawn(move || {
        let _guard = poisoned_store.lock().unwrap();
        panic!("poison event store lock");
    })
    .join();

    let blob_dir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(blob_dir.path().join("blobs")).unwrap();
    let bytes = b"blob-only request should not touch the event store".to_vec();
    let hash = blob_hash(&bytes);

    let response = handle_request(
        WireSyncRequest {
            kind: WireSyncRequestKind::PutBlobs as i32,
            event_ids: Vec::new(),
            events: Vec::new(),
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: vec![WireBlobEnvelope {
                hash: hash.clone(),
                bytes: bytes.clone(),
            }],
            blob_descriptors: Vec::new(),
            workspace_id: None,
            event_envelopes: Vec::new(),
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        },
        store,
        Some(Arc::new(blob_store.clone())),
    )
    .unwrap();

    assert!(response.error.is_none());
    assert_eq!(blob_store.get_bytes(&hash).unwrap(), Some(bytes));
}

#[test]
fn malformed_publish_is_rejected_before_event_store_lock() {
    let store = Arc::new(Mutex::new(EventStore::open_in_memory().unwrap()));
    let poisoned_store = Arc::clone(&store);
    let _ = std::thread::spawn(move || {
        let _guard = poisoned_store.lock().unwrap();
        panic!("poison event store lock");
    })
    .join();

    let error = handle_request(
        WireSyncRequest {
            kind: WireSyncRequestKind::PublishEvents as i32,
            event_ids: Vec::new(),
            events: vec![vec![0xff]],
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            workspace_id: None,
            event_envelopes: Vec::new(),
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        },
        store,
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("protocol error"));
    assert!(!error.contains("event store lock poisoned"));
}

#[tokio::test]
async fn read_frame_rejects_short_body_without_preallocating_full_declared_len() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&(MAX_FRAME_LEN as u32).to_be_bytes());
    raw.extend_from_slice(b"short");
    let mut cursor = std::io::Cursor::new(raw);
    let error = read_frame_with_timeout(&mut cursor, Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(matches!(error, NetError::Io(_)));
}

#[tokio::test]
async fn truncated_frame_header_and_body_are_distinguished_from_clean_eof() {
    let mut eof_cursor = std::io::Cursor::new(Vec::<u8>::new());
    let eof_err = read_frame_with_timeout(&mut eof_cursor, Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(eof_err.to_string().contains("early eof"));
    assert!(response_error_may_be_oversized_response(&eof_err));

    let mut short_hdr_cursor = std::io::Cursor::new(vec![0u8, 0u8]);
    let hdr_err = read_frame_with_timeout(&mut short_hdr_cursor, Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(
        hdr_err
            .to_string()
            .contains("truncated sync frame length header"),
        "unexpected error: {hdr_err}"
    );
    assert!(!response_error_may_be_oversized_response(&hdr_err));

    let mut short_body = Vec::new();
    short_body.extend_from_slice(&(32u32).to_be_bytes());
    short_body.extend_from_slice(b"abc");
    let mut short_body_cursor = std::io::Cursor::new(short_body);
    let body_err = read_frame_with_timeout(&mut short_body_cursor, Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(
        body_err
            .to_string()
            .contains("unexpected EOF while reading sync frame body"),
        "unexpected error: {body_err}"
    );
    assert!(!response_error_may_be_oversized_response(&body_err));
}

#[test]
fn conflicting_blob_manifest_overwrite_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let blob_store = Arc::new(BlobStore::open(dir.path()).unwrap());
    let store = Arc::new(Mutex::new(EventStore::open_in_memory().unwrap()));

    let bytes_a = b"alpha-chunked-blob".to_vec();
    let desc_a = chaft_media::describe_blob(&bytes_a, 6);
    let mut conflicting_desc = desc_a.clone();
    conflicting_desc.chunk_hashes.reverse();

    let first_req = WireSyncRequest {
        kind: WireSyncRequestKind::PutBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: vec![WireBlobDescriptor {
            hash: desc_a.hash.clone(),
            byte_len: desc_a.byte_len,
            chunk_size: desc_a.chunk_size as u64,
            chunk_hashes: desc_a.chunk_hashes.clone(),
        }],
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    };
    let first_resp = handle_request(first_req, store.clone(), Some(blob_store.clone())).unwrap();
    assert_eq!(first_resp.error, None);

    let conflict_req = WireSyncRequest {
        kind: WireSyncRequestKind::PutBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: vec![WireBlobDescriptor {
            hash: conflicting_desc.hash.clone(),
            byte_len: conflicting_desc.byte_len,
            chunk_size: conflicting_desc.chunk_size as u64,
            chunk_hashes: conflicting_desc.chunk_hashes,
        }],
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    };
    let err = handle_request(conflict_req, store, Some(blob_store))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("conflicting blob manifest"),
        "unexpected error: {err}"
    );
}

#[test]
fn fetch_join_responses_skips_malformed_poison_entries() {
    let entries = vec![
        b"{not valid json".to_vec(),
        br#"{"requestId":"req-1","payload":"ok"}"#.to_vec(),
    ];
    let requested = BTreeSet::from(["req-1".to_owned()]);
    let filtered = crate::validation::filter_join_responses_for_requests(
        entries,
        &requested,
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )
    .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(
        filtered[0],
        br#"{"requestId":"req-1","payload":"ok"}"#.to_vec()
    );
}
