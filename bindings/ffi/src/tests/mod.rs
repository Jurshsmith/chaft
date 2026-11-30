#![allow(clippy::undocumented_unsafe_blocks)]

use std::{
    collections::HashSet,
    ffi::CStr,
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

use chaft_crypto::{ContentKey, seal_message_markdown};
use chaft_identity::DeviceIdentity;
use chaft_net_direct::{
    DirectPeerServer, JoinRequestInbox, JoinResponseInbox, MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
};
use chaft_runtime::{
    BlobTransferAttempt, BlobTransferMode, BlobTransferPeerError, BlobTransferStatus,
    PulledOpenMlsChannelCatchup, PulledWorkspaceGap, RotatedWorkspaceForSuspectedCompromise,
    WorkspaceCompromiseSignal,
};
use chaft_store::EventStore;
use chaft_types::{
    ChannelId, DEVICE_DISPLAY_NAME_MAX_BYTES, DeviceId, EventBody, MessageId, PayloadEncryption,
    SealedPayload, SignableEvent,
};
use serde_json::{Map, Value, json};
use tokio::sync::oneshot;

use super::*;
use crate::{
    join_request_inbox::{FileJoinRequestInbox, JOIN_REQUEST_INBOX_MAX_ENTRIES},
    join_response_inbox::{FileJoinResponseInbox, JOIN_RESPONSE_INBOX_MAX_ENTRIES},
    runtime_actions::DEVICE_KEY_PACKAGE_FILE_MAX_BYTES,
};

fn signed(event: SignableEvent) -> SignedEvent {
    SignedEvent::from_signed_bytes(event, vec![1, 2, 3])
}

fn sealed_payload() -> SealedPayload {
    SealedPayload {
        mode: PayloadEncryption::Aes256GcmSiv,
        key_id: "workspace-key-1".to_owned(),
        nonce: vec![1; 12],
        aad: b"message aad".to_vec(),
        bytes: b"ciphertext".to_vec(),
    }
}

fn actual_ffi_export_symbols() -> Vec<&'static str> {
    let mut symbols = Vec::new();
    let sources = [
        include_str!("../lib.rs"),
        include_str!("../exports_snapshot.rs"),
        include_str!("../exports_workspace.rs"),
        include_str!("../exports_messaging.rs"),
        include_str!("../exports_access.rs"),
        include_str!("../exports_security.rs"),
        include_str!("../exports_sync.rs"),
    ];

    for source in sources {
        let mut previous_nonempty = "";
        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(index) = trimmed.find("extern \"C\" fn ")
                && previous_nonempty == "#[unsafe(no_mangle)]"
            {
                let name = trimmed[index + "extern \"C\" fn ".len()..]
                    .split_once('(')
                    .map(|(name, _)| name)
                    .unwrap_or("");
                if name.starts_with("chaft_") {
                    symbols.push(name);
                }
            }
            if !trimmed.is_empty() {
                previous_nonempty = trimmed;
            }
        }
    }

    symbols
}

fn contracted_ffi_export_symbols() -> Vec<&'static str> {
    include_str!("../../ffi-exports.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn sample_strings(prefix: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("{prefix}_{index:03}"))
        .collect()
}

fn sample_blob_transfer_attempt(index: usize) -> BlobTransferAttempt {
    let chunk_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 3;
    let planned_chunk_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 5;
    let remote_available_chunk_count = MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 7;
    BlobTransferAttempt {
        attempt_id: format!("attempt_{index:03}"),
        workspace_id: "wrk_sample".to_owned(),
        peer_id: "peer_sample".to_owned(),
        peer_endpoint: "direct+tcp://127.0.0.1:1".to_owned(),
        blob_hash: format!("blob_{index:03}"),
        mode: BlobTransferMode::ChunkedBlob,
        status: BlobTransferStatus::Succeeded,
        attempt_count: 1,
        total_byte_len: 128,
        chunk_size: Some(32),
        chunk_count,
        chunk_hashes: sample_strings(&format!("chunk_{index:03}"), chunk_count),
        planned_chunk_count,
        planned_chunk_hashes: sample_strings(
            &format!("chunk_planned_{index:03}"),
            planned_chunk_count,
        ),
        remote_available_chunk_count,
        remote_available_chunk_hashes: sample_strings(
            &format!("chunk_remote_{index:03}"),
            remote_available_chunk_count,
        ),
        started_at_unix_ms: 1_700_000_000_000 + index as u64,
        finished_at_unix_ms: Some(1_700_000_000_010 + index as u64),
        error: None,
    }
}

fn assert_sampled_blob_transfer_attempt_chunks(attempt: &BlobTransferAttempt) {
    assert_eq!(attempt.chunk_count, MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 3);
    assert_eq!(attempt.chunk_hashes.len(), MAX_RESULT_BLOB_HASH_SAMPLE_ROWS);
    assert_eq!(
        attempt.planned_chunk_count,
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 5
    );
    assert_eq!(
        attempt.planned_chunk_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(
        attempt.remote_available_chunk_count,
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS + 7
    );
    assert_eq!(
        attempt.remote_available_chunk_hashes.len(),
        MAX_RESULT_BLOB_HASH_SAMPLE_ROWS
    );
}

fn sample_workspace_gap(index: usize) -> PulledWorkspaceGap {
    PulledWorkspaceGap {
        event_id: format!("evt_gap_{index:03}"),
        missing_parent_ids: vec![format!("evt_missing_parent_{index:03}")],
    }
}

fn insert_corrupt_event_json(data_dir: &std::path::Path, workspace_id: &str, event_id: &str) {
    let connection = rusqlite::Connection::open(data_dir.join("events.db")).unwrap();
    connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7)
            ",
            rusqlite::params![
                event_id,
                workspace_id,
                "dev_corrupt",
                1_i64,
                0_i64,
                1_i64,
                b"not valid signed event json".as_slice()
            ],
        )
        .unwrap();
}

fn sample_blob_transfer_peer_error(index: usize) -> BlobTransferPeerError {
    BlobTransferPeerError {
        peer_id: format!("peer_{index:03}"),
        peer_endpoint: format!("direct+tcp://127.0.0.1:{}", 10_000 + index),
        blob_hash: format!("blob_error_{index:03}"),
        message: "é".repeat(MAX_RESULT_PEER_ERROR_MESSAGE_BYTES),
        suspect_protocol_error: index.is_multiple_of(2),
    }
}

fn sample_compromise_signal(index: usize) -> WorkspaceCompromiseSignal {
    WorkspaceCompromiseSignal {
        kind: "invalidSelfContainedSignature".to_owned(),
        severity: "critical".to_owned(),
        event_id: format!("evt_signal_{index:03}"),
        channel_id: Some("chn_general".to_owned()),
        author_device_id: "dev_sample".to_owned(),
        local_device: true,
        physical_ms: 1_700_000_000_000 + index as i64,
        reason: "sample".to_owned(),
    }
}

fn sample_workspace_key_rotation(index: usize) -> RotatedWorkspaceKey {
    RotatedWorkspaceKey {
        workspace_id: "wrk_sample".to_owned(),
        previous_key_id: format!("wrk_key_prev_{index:03}"),
        key_id: format!("wrk_key_{index:03}"),
        epoch: index as u64 + 1,
        event_id: format!("evt_workspace_key_{index:03}"),
    }
}

fn sample_channel_key_rotation(index: usize) -> RotatedChannelKey {
    RotatedChannelKey {
        workspace_id: "wrk_sample".to_owned(),
        channel_id: format!("chn_{index:03}"),
        previous_key_id: format!("chn_key_prev_{index:03}"),
        key_id: format!("chn_key_{index:03}"),
        epoch: index as u64 + 1,
        event_id: format!("evt_channel_key_{index:03}"),
    }
}

fn sample_openmls_workspace_update(index: usize) -> UpdatedOpenMlsWorkspaceGroup {
    UpdatedOpenMlsWorkspaceGroup {
        workspace_id: "wrk_sample".to_owned(),
        device_id: "dev_sample".to_owned(),
        protocol: "openmls".to_owned(),
        ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
        group_id: format!("mls_workspace_{index:03}"),
        epoch: index as u64 + 1,
        member_count: 2,
        commit_byte_len: 128,
        ratchet_tree_byte_len: 256,
        private_group_state_path: format!("/tmp/workspace_group_{index:03}.bin"),
        event_id: format!("evt_openmls_workspace_{index:03}"),
    }
}

fn sample_openmls_channel_update(index: usize) -> UpdatedOpenMlsChannelGroup {
    UpdatedOpenMlsChannelGroup {
        workspace_id: "wrk_sample".to_owned(),
        channel_id: format!("chn_{index:03}"),
        device_id: "dev_sample".to_owned(),
        protocol: "openmls".to_owned(),
        ciphersuite: "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519".to_owned(),
        group_id: format!("mls_channel_{index:03}"),
        epoch: index as u64 + 1,
        member_count: 2,
        commit_byte_len: 128,
        ratchet_tree_byte_len: 256,
        private_group_state_path: format!("/tmp/channel_group_{index:03}.bin"),
        event_id: format!("evt_openmls_channel_{index:03}"),
    }
}

fn sample_events() -> (WorkspaceId, Vec<SignedEvent>) {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId("chn_general".to_owned());
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft FFI".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));

    (workspace_id, vec![workspace, channel, message])
}

unsafe fn take_ffi_string(value: *mut c_char) -> String {
    assert!(!value.is_null());
    let text = unsafe { CStr::from_ptr(value) }
        .to_str()
        .unwrap()
        .to_owned();
    unsafe {
        chaft_string_free(value);
    }
    text
}

fn parse_ffi_json(value: *mut c_char) -> Value {
    let json = unsafe { take_ffi_string(value) };
    serde_json::from_str::<Value>(&json).unwrap()
}

fn json_contract_shape(value: &Value) -> Value {
    match value {
        Value::Null => Value::String("null".to_owned()),
        Value::Bool(_) => Value::String("bool".to_owned()),
        Value::Number(_) => Value::String("number".to_owned()),
        Value::String(_) => Value::String("string".to_owned()),
        Value::Array(items) => json!({
            "arrayOf": items
                .first()
                .map(json_contract_shape)
                .unwrap_or_else(|| Value::String("empty".to_owned()))
        }),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(field, value)| (field.clone(), json_contract_shape(value)))
                .collect(),
        ),
    }
}

fn insert_contract_shape(contract: &mut Map<String, Value>, export: &str, value: Value) {
    contract.insert(export.to_owned(), json_contract_shape(&value));
}

mod suite_01;
mod suite_02;
mod suite_03;
mod suite_04;
mod suite_05;
mod suite_06;
mod suite_07;
mod suite_08;
