#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use std::{
    collections::{BTreeSet, HashMap},
    error::Error as StdError,
    fmt, fs,
    future::Future,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, bail};
use chaft_core::WorkspaceState;
use chaft_identity::verify_self_contained_event;
use chaft_media::BlobStore;
use chaft_net::{ChaftTransport, PeerAddress, PeerId};
#[cfg(test)]
use chaft_net_direct::DirectTransport;
use chaft_net_direct::{
    BlobSyncTransport, DirectPeerServer, JoinRequestInbox, JoinResponseInbox,
    MAX_ACTIVE_DIRECT_CONNECTIONS, SyncPeerStore,
};
use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig};
use chaft_store::{EventStore, WorkspaceEventStorageHealth, WorkspaceEventStorageRepair};
use chaft_sync::pull_workspace_from_peer_with_inventory;
use chaft_types::{
    EventBody, PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, PEER_ENDPOINT_MAX_BYTES,
    PEER_ENDPOINT_TRANSPORT_MAX_BYTES, ReplicaStorageClass, SignedEvent, WorkspaceId,
    direct_tcp_peer_listen_address_is_valid, peer_endpoint_hint_is_supported,
    peer_endpoint_hint_transport_is_consistent, validate_workspace_id_str,
};
use clap::{Parser, Subcommand};
use serde_json::json;
use tokio::{
    sync::oneshot,
    time::{Duration, sleep},
};

use crate::{inboxes::*, mirror::*};
use std::{sync::Barrier, thread};

use chaft_crypto::{
    ContentKey, encrypted_blob_ref_from_payload, seal_attachment_blob, seal_message_markdown,
};
use chaft_identity::DeviceIdentity;
use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, EncryptedBlobRef, EventId, MessageId, SignableEvent,
    WORKSPACE_ID_MAX_BYTES,
};

use super::*;

fn signed(event: SignableEvent) -> SignedEvent {
    SignedEvent::from_signed_bytes(event, vec![1, 2, 3])
}

fn unused_direct_endpoint() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().to_string()
}

fn workspace_root(identity: &DeviceIdentity, workspace_id: WorkspaceId) -> SignedEvent {
    identity.sign_event(SignableEvent::new(
        workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Mirror Source".to_owned(),
        },
    ))
}

fn test_content_key() -> ContentKey {
    ContentKey::from_bytes([31; 32])
}

fn sealed_attachment_fixture(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    plaintext: &[u8],
) -> (Vec<u8>, EncryptedBlobRef) {
    let sealed = seal_attachment_blob(
        "test-key",
        &test_content_key(),
        workspace_id,
        channel_id,
        message_id,
        0,
        plaintext,
    )
    .unwrap();
    let encrypted = encrypted_blob_ref_from_payload(&sealed, plaintext.len() as u64).unwrap();
    (sealed.bytes, encrypted)
}

fn encrypted_attachment_ref(
    blob_hash: &str,
    ciphertext_byte_len: u64,
    encryption: EncryptedBlobRef,
) -> AttachmentRef {
    AttachmentRef {
        blob_hash: blob_hash.to_owned(),
        media_type: "text/plain".to_owned(),
        byte_len: ciphertext_byte_len,
        display_name: "note.txt".to_owned(),
        attachment_id: String::new(),
        encryption: Some(encryption),
    }
}

fn encrypted_message_body(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: MessageId,
    attachment: Option<AttachmentRef>,
) -> EventBody {
    let sealed_markdown = seal_message_markdown(
        "test-key",
        &test_content_key(),
        workspace_id,
        channel_id,
        &message_id,
        "node mirror message",
    )
    .unwrap();
    EventBody::MessageCreatedEncrypted {
        message_id,
        sealed_markdown,
        attachments: attachment.into_iter().collect(),
    }
}

fn insert_corrupt_event_json(store_path: &Path, workspace_id: &WorkspaceId, event_id: &str) {
    let connection = rusqlite::Connection::open(store_path).unwrap();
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
                workspace_id.0.as_str(),
                "dev_corrupt",
                1_i64,
                0_i64,
                1_i64,
                b"not valid signed event json".as_slice()
            ],
        )
        .unwrap();
}

fn set_signature_valid_metadata(store_path: &Path, event_id: &EventId, signature_valid: bool) {
    let connection = rusqlite::Connection::open(store_path).unwrap();
    connection
        .execute(
            "
            UPDATE events
            SET self_contained_signature_valid = ?2
            WHERE event_id = ?1
            ",
            rusqlite::params![event_id.0.as_str(), if signature_valid { 1_i64 } else { 0 }],
        )
        .unwrap();
}

fn mirror_status_temp_artifacts_under(root: &Path) -> Vec<PathBuf> {
    let mut artifacts = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_temp_artifact = path
                .file_name()
                .and_then(|value| value.to_str())
                .map(|name| name.contains("mirror-status.json.tmp"))
                .unwrap_or(false);
            if is_temp_artifact {
                artifacts.push(path);
            }
        }
    }
    artifacts.sort();
    artifacts
}

mod suite_01;
mod suite_02;
mod suite_03;
