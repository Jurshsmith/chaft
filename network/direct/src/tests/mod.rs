#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use crate::client_wire::*;
use crate::{client::*, framing::*, server::*, traits::*, validation::*};
use async_trait::async_trait;
use chaft_core::{authorize_event_with_history, authorize_event_with_trust_snapshot};
use chaft_media::{BlobAvailability, BlobDescriptor, BlobStore, blob_hash, describe_blob};
use chaft_net::{ChaftTransport, NetError, PeerAddress};
use chaft_store::EventStore;
use chaft_types::{AttachmentRef, EventId, PayloadEncryption, SealedPayload, SignedTrustSnapshot};
use chaft_wire::{
    WireBlobAvailability, WireBlobDescriptor, WireBlobEnvelope, WireEventEnvelope,
    WireSignedTrustSnapshot, WireSyncRequest, WireSyncRequestKind, WireSyncResponse, decode_event,
    decode_event_envelope, decode_sync_request, decode_sync_response, decode_trust_snapshot,
    encode_event_envelope, encode_sync_request, encode_sync_response,
    encode_trust_snapshot_envelope,
};
use prost::Message as _;
use std::time::Duration;
use std::{
    collections::{BTreeSet, HashMap},
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use chaft_identity::DeviceIdentity;
use chaft_media::BLOB_CHUNK_FILE_MAX_BYTES;
use chaft_net::PeerId;
use chaft_store::EVENT_JSON_MAX_BYTES;
use chaft_types::{
    ChannelId, DeviceId, DeviceKeyPackageId, EventBody, SignableEvent, SignedEvent, TrustSnapshot,
    WORKSPACE_ID_MAX_BYTES, WorkspaceId,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, duplex},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{sleep, timeout},
};

use super::*;

fn empty_sync_request(kind: WireSyncRequestKind) -> WireSyncRequest {
    WireSyncRequest {
        kind: kind as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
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
    }
}

fn poisoned_event_store() -> Arc<Mutex<EventStore>> {
    let store = Arc::new(Mutex::new(EventStore::open_in_memory().unwrap()));
    let poisoned_store = Arc::clone(&store);
    let _ = std::thread::spawn(move || {
        let _guard = poisoned_store.lock().unwrap();
        panic!("poison event store lock");
    })
    .join();
    store
}

#[derive(Default)]
struct MemoryAccessInbox {
    join_requests: Mutex<Vec<(String, Vec<u8>)>>,
    join_responses: Mutex<Vec<(String, Vec<u8>)>>,
}

impl MemoryAccessInbox {
    fn with_join_requests(entries: Vec<(String, Vec<u8>)>) -> Self {
        Self {
            join_requests: Mutex::new(entries),
            join_responses: Mutex::new(Vec::new()),
        }
    }

    fn with_join_responses(entries: Vec<(String, Vec<u8>)>) -> Self {
        Self {
            join_requests: Mutex::new(Vec::new()),
            join_responses: Mutex::new(entries),
        }
    }
}

impl JoinRequestInbox for MemoryAccessInbox {
    fn submit_join_request(
        &self,
        workspace_id: Option<&str>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        self.join_requests
            .lock()
            .unwrap()
            .push((workspace_id.unwrap_or_default().to_owned(), request));
        Ok(())
    }

    fn list_join_requests(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        Ok(self
            .join_requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(entry_workspace_id, _)| entry_workspace_id == workspace_id)
            .take(max_entries)
            .map(|(_, request)| request.clone())
            .collect())
    }
}

impl JoinResponseInbox for MemoryAccessInbox {
    fn submit_join_response(
        &self,
        workspace_id: Option<&str>,
        response: Vec<u8>,
    ) -> Result<(), NetError> {
        self.join_responses
            .lock()
            .unwrap()
            .push((workspace_id.unwrap_or_default().to_owned(), response));
        Ok(())
    }

    fn list_join_responses(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        Ok(self
            .join_responses
            .lock()
            .unwrap()
            .iter()
            .filter(|(entry_workspace_id, _)| entry_workspace_id == workspace_id)
            .take(max_entries)
            .map(|(_, response)| response.clone())
            .collect())
    }
}

fn large_device_key_package_event(workspace_id: &WorkspaceId, index: usize) -> SignedEvent {
    device_key_package_event(workspace_id, index, MAX_EVENT_UPLOAD_BATCH_BYTES / 2)
}

fn small_device_key_package_event(workspace_id: &WorkspaceId, index: usize) -> SignedEvent {
    device_key_package_event(workspace_id, index, 128)
}

fn small_signed_trust_snapshot(
    identity: &DeviceIdentity,
    workspace_id: &WorkspaceId,
) -> SignedTrustSnapshot {
    let root_event = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Trust Snapshot".to_owned(),
        },
    ));
    let snapshot = TrustSnapshot {
        schema_version: 1,
        workspace_id: workspace_id.clone(),
        root_event_id: root_event.event_id.clone(),
        root_author_device_id: identity.device_id().clone(),
        roles: Vec::new(),
        channels: Vec::new(),
        messages: Vec::new(),
        event_channels: Vec::new(),
        person_device_links: Vec::new(),
        invites: Vec::new(),
        join_requests: Vec::new(),
        removed_device_ids: Vec::new(),
        effective_root_owner_device_id: None,
        snapshot_sequence: None,
        threshold_governance_epoch: None,
        threshold_governance_policy: None,
        threshold_governance_proposals: Vec::new(),
        threshold_recovery_authorizations: Vec::new(),
    };
    identity.sign_trust_snapshot(snapshot, root_event).unwrap()
}

fn device_key_package_event(
    workspace_id: &WorkspaceId,
    index: usize,
    key_package_len: usize,
) -> SignedEvent {
    let event = SignableEvent::new(
        workspace_id.clone(),
        None,
        DeviceId(format!("dev_batch_{index}")),
        EventBody::DeviceKeyPackagePublished {
            key_package_id: DeviceKeyPackageId(format!("dkp_batch_{index}")),
            protocol: "test".to_owned(),
            key_package: vec![index as u8; key_package_len],
        },
    );
    SignedEvent::from_author_signature(event, vec![index as u8; 32], vec![index as u8; 64])
}

mod suite_01;
mod suite_02;
mod suite_03;
mod workspace_deletion;
