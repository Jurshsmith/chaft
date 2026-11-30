#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use chaft_core::CoreError;
use chaft_identity::IdentityError;
use chaft_mls::MlsError;
use chaft_net::NetError;
use chaft_store::StoreError;
use chaft_types::DeviceKeyPackageId;

use std::{
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicUsize, Ordering as AtomicOrdering},
    },
    thread,
};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use async_trait::async_trait;
use chaft_crypto::{
    CryptoError, PayloadEncryption, SealedPayload, open_attachment_blob, open_message_markdown,
    seal_aes_256_gcm_siv, sealed_payload_from_encrypted_blob_ref,
};
use chaft_media::{BlobDescriptor, BlobStore, blob_hash, describe_blob};
use chaft_net::{ChaftTransport, PeerAddress, PeerId};
use chaft_net_direct::{DirectPeerServer, DirectTransport};
use chaft_net_iroh::IrohTransport;
use chaft_store::EventStore;
use chaft_types::{
    ATTACHMENT_BLOB_HASH_MAX_BYTES, CHANNEL_NAME_MAX_BYTES, ContentKeyScope,
    DEVICE_DISPLAY_NAME_MAX_BYTES, DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES, EncryptedBlobRef,
    EventBody, PEER_ENDPOINT_TRANSPORT_MAX_BYTES, PersonId, SignedTrustSnapshot,
    WORKSPACE_ID_MAX_BYTES, WORKSPACE_NAME_MAX_BYTES,
};
use tokio::sync::oneshot;

use super::*;

fn secret_temp_artifacts_under(root: &Path) -> Vec<PathBuf> {
    let mut artifacts = Vec::new();
    collect_secret_temp_artifacts(root, &mut artifacts);
    artifacts.sort();
    artifacts
}

fn collect_secret_temp_artifacts(root: &Path, artifacts: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_secret_temp_artifacts(&path, artifacts);
            continue;
        }
        if path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name.contains(".tmp."))
        {
            artifacts.push(path);
        }
    }
}

#[derive(Clone)]
struct CapturedBackupPublish {
    events: Vec<SignedEvent>,
    snapshot: SignedTrustSnapshot,
}

#[derive(Clone, Default)]
struct CapturingBackupTransport {
    publishes: Arc<Mutex<Vec<CapturedBackupPublish>>>,
}

impl CapturingBackupTransport {
    fn publishes(&self) -> Vec<CapturedBackupPublish> {
        self.publishes.lock().unwrap().clone()
    }
}

#[async_trait]
impl ChaftTransport for CapturingBackupTransport {
    async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
        Ok(())
    }

    async fn fetch_inventory(&self, _peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        Ok(Vec::new())
    }

    async fn publish_event(
        &self,
        _peer: &PeerAddress,
        _event: SignedEvent,
    ) -> Result<(), NetError> {
        Err(NetError::Protocol(
            "unexpected legacy publish in capture transport".to_owned(),
        ))
    }

    async fn fetch_events(
        &self,
        _peer: &PeerAddress,
        _event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl AuthorizedPublishTransport for CapturingBackupTransport {
    async fn publish_events_with_authorization(
        &self,
        _peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
        mut authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError> {
        assert!(!events.is_empty());
        assert!(events.len() <= MAX_PUBLISH_EVENTS_PER_REQUEST);
        assert!(authorization_events.is_empty());
        assert_eq!(authorization_snapshots.len(), 1);
        self.publishes.lock().unwrap().push(CapturedBackupPublish {
            events,
            snapshot: authorization_snapshots.remove(0),
        });
        Ok(())
    }
}

#[async_trait]
impl BlobSyncTransport for CapturingBackupTransport {
    async fn put_blobs(
        &self,
        _peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        assert!(blobs.is_empty());
        Ok(Vec::new())
    }

    async fn fetch_blobs(
        &self,
        _peer: &PeerAddress,
        _hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        Ok(HashMap::new())
    }

    async fn fetch_blob_availabilities(
        &self,
        _peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        assert!(hashes.is_empty());
        Ok(HashMap::new())
    }

    async fn put_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _bytes: Vec<u8>,
        _chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        Err(NetError::Protocol(
            "unexpected chunked blob upload in capture transport".to_owned(),
        ))
    }

    async fn fetch_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        Ok(None)
    }
}

struct RemoteInventoryPublishTransport {
    inventory: Vec<EventId>,
    publish_count: AtomicUsize,
}

impl RemoteInventoryPublishTransport {
    fn new(inventory: Vec<EventId>) -> Self {
        Self {
            inventory,
            publish_count: AtomicUsize::new(0),
        }
    }

    fn publish_count(&self) -> usize {
        self.publish_count.load(AtomicOrdering::SeqCst)
    }
}

#[async_trait]
impl ChaftTransport for RemoteInventoryPublishTransport {
    async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
        Ok(())
    }

    async fn fetch_inventory(&self, _peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        Ok(self.inventory.clone())
    }

    async fn publish_event(
        &self,
        _peer: &PeerAddress,
        _event: SignedEvent,
    ) -> Result<(), NetError> {
        Err(NetError::Protocol(
            "unexpected legacy publish in remote inventory transport".to_owned(),
        ))
    }

    async fn fetch_events(
        &self,
        _peer: &PeerAddress,
        _event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl AuthorizedPublishTransport for RemoteInventoryPublishTransport {
    async fn publish_events_with_authorization(
        &self,
        _peer: &PeerAddress,
        _events: Vec<SignedEvent>,
        _authorization_events: Vec<SignedEvent>,
        _authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError> {
        self.publish_count.fetch_add(1, AtomicOrdering::SeqCst);
        Ok(())
    }
}

#[async_trait]
impl BlobSyncTransport for RemoteInventoryPublishTransport {
    async fn put_blobs(
        &self,
        _peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        assert!(blobs.is_empty());
        Ok(Vec::new())
    }

    async fn fetch_blobs(
        &self,
        _peer: &PeerAddress,
        _hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        Ok(HashMap::new())
    }

    async fn fetch_blob_availabilities(
        &self,
        _peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        assert!(hashes.is_empty());
        Ok(HashMap::new())
    }

    async fn put_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _bytes: Vec<u8>,
        _chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        Err(NetError::Protocol(
            "unexpected chunked blob upload in remote inventory transport".to_owned(),
        ))
    }

    async fn fetch_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        Ok(None)
    }
}

struct CountingCompleteAvailabilityTransport {
    blob_hash: String,
    fetch_count: AtomicUsize,
    error_message: Option<String>,
}

impl CountingCompleteAvailabilityTransport {
    fn new(blob_hash: String) -> Self {
        Self {
            blob_hash,
            fetch_count: AtomicUsize::new(0),
            error_message: None,
        }
    }

    fn failing(blob_hash: String, error_message: String) -> Self {
        Self {
            error_message: Some(error_message),
            ..Self::new(blob_hash)
        }
    }

    fn fetch_count(&self) -> usize {
        self.fetch_count.load(AtomicOrdering::SeqCst)
    }
}

#[async_trait]
impl ChaftTransport for CountingCompleteAvailabilityTransport {
    async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
        Ok(())
    }

    async fn fetch_inventory(&self, _peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        Ok(Vec::new())
    }

    async fn publish_event(
        &self,
        _peer: &PeerAddress,
        _event: SignedEvent,
    ) -> Result<(), NetError> {
        Err(NetError::Protocol(
            "unexpected legacy publish in complete availability transport".to_owned(),
        ))
    }

    async fn fetch_events(
        &self,
        _peer: &PeerAddress,
        _event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl BlobSyncTransport for CountingCompleteAvailabilityTransport {
    async fn put_blobs(
        &self,
        _peer: &PeerAddress,
        _blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        Err(NetError::Protocol(
            "unexpected whole blob upload in complete availability transport".to_owned(),
        ))
    }

    async fn fetch_blobs(
        &self,
        _peer: &PeerAddress,
        _hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        Ok(HashMap::new())
    }

    async fn fetch_blob_availabilities(
        &self,
        _peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        self.fetch_count.fetch_add(1, AtomicOrdering::SeqCst);
        assert_eq!(hashes, vec![self.blob_hash.clone()]);
        if let Some(error_message) = &self.error_message {
            return Err(NetError::Protocol(error_message.clone()));
        }
        Ok(HashMap::from([(
            self.blob_hash.clone(),
            BlobAvailability {
                hash: self.blob_hash.clone(),
                has_whole_blob: true,
                descriptor: None,
                available_chunk_hashes: Vec::new(),
                missing_chunk_hashes: Vec::new(),
            },
        )]))
    }

    async fn put_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _bytes: Vec<u8>,
        _chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        Err(NetError::Protocol(
            "unexpected chunked blob upload in complete availability transport".to_owned(),
        ))
    }

    async fn fetch_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        Ok(None)
    }
}

struct CountingWholeBlobUploadTransport {
    blob_hash: String,
    fetch_count: AtomicUsize,
    upload_count: AtomicUsize,
    fail_uploads: bool,
}

impl CountingWholeBlobUploadTransport {
    fn new(blob_hash: String) -> Self {
        Self {
            blob_hash,
            fetch_count: AtomicUsize::new(0),
            upload_count: AtomicUsize::new(0),
            fail_uploads: false,
        }
    }

    fn failing(blob_hash: String) -> Self {
        Self {
            fail_uploads: true,
            ..Self::new(blob_hash)
        }
    }

    fn fetch_count(&self) -> usize {
        self.fetch_count.load(AtomicOrdering::SeqCst)
    }

    fn upload_count(&self) -> usize {
        self.upload_count.load(AtomicOrdering::SeqCst)
    }
}

#[async_trait]
impl ChaftTransport for CountingWholeBlobUploadTransport {
    async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
        Ok(())
    }

    async fn fetch_inventory(&self, _peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        Ok(Vec::new())
    }

    async fn publish_event(
        &self,
        _peer: &PeerAddress,
        _event: SignedEvent,
    ) -> Result<(), NetError> {
        Err(NetError::Protocol(
            "unexpected legacy publish in whole blob upload transport".to_owned(),
        ))
    }

    async fn fetch_events(
        &self,
        _peer: &PeerAddress,
        _event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl BlobSyncTransport for CountingWholeBlobUploadTransport {
    async fn put_blobs(
        &self,
        _peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        self.upload_count.fetch_add(1, AtomicOrdering::SeqCst);
        assert_eq!(blobs.len(), 1);
        assert_eq!(blob_hash(&blobs[0]), self.blob_hash);
        if self.fail_uploads {
            return Err(NetError::Protocol(
                "forced whole blob upload failure".to_owned(),
            ));
        }
        Ok(vec![self.blob_hash.clone()])
    }

    async fn fetch_blobs(
        &self,
        _peer: &PeerAddress,
        _hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        Ok(HashMap::new())
    }

    async fn fetch_blob_availabilities(
        &self,
        _peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        self.fetch_count.fetch_add(1, AtomicOrdering::SeqCst);
        assert_eq!(hashes, vec![self.blob_hash.clone()]);
        Ok(HashMap::new())
    }

    async fn put_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _bytes: Vec<u8>,
        _chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        Err(NetError::Protocol(
            "unexpected chunked blob upload in whole blob upload transport".to_owned(),
        ))
    }

    async fn fetch_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        Ok(None)
    }
}

struct ChurnyWholeBlobRepairTransport {
    blob_hash: String,
    failing_endpoint: String,
    fetch_count: AtomicUsize,
    upload_count: AtomicUsize,
}

impl ChurnyWholeBlobRepairTransport {
    fn new(blob_hash: String, failing_endpoint: String) -> Self {
        Self {
            blob_hash,
            failing_endpoint,
            fetch_count: AtomicUsize::new(0),
            upload_count: AtomicUsize::new(0),
        }
    }

    fn fetch_count(&self) -> usize {
        self.fetch_count.load(AtomicOrdering::SeqCst)
    }

    fn upload_count(&self) -> usize {
        self.upload_count.load(AtomicOrdering::SeqCst)
    }
}

#[async_trait]
impl ChaftTransport for ChurnyWholeBlobRepairTransport {
    async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
        Ok(())
    }

    async fn fetch_inventory(&self, _peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        Ok(Vec::new())
    }

    async fn publish_event(
        &self,
        _peer: &PeerAddress,
        _event: SignedEvent,
    ) -> Result<(), NetError> {
        Err(NetError::Protocol(
            "unexpected legacy publish in churny repair transport".to_owned(),
        ))
    }

    async fn fetch_events(
        &self,
        _peer: &PeerAddress,
        _event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl BlobSyncTransport for ChurnyWholeBlobRepairTransport {
    async fn put_blobs(
        &self,
        peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        self.upload_count.fetch_add(1, AtomicOrdering::SeqCst);
        assert_ne!(peer.endpoint, self.failing_endpoint);
        assert_eq!(blobs.len(), 1);
        assert_eq!(blob_hash(&blobs[0]), self.blob_hash);
        Ok(vec![self.blob_hash.clone()])
    }

    async fn fetch_blobs(
        &self,
        _peer: &PeerAddress,
        _hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        Ok(HashMap::new())
    }

    async fn fetch_blob_availabilities(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        self.fetch_count.fetch_add(1, AtomicOrdering::SeqCst);
        assert_eq!(hashes, vec![self.blob_hash.clone()]);
        if peer.endpoint == self.failing_endpoint {
            return Err(NetError::Protocol(
                "peer closed repair availability stream".to_owned(),
            ));
        }
        Ok(HashMap::new())
    }

    async fn put_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _bytes: Vec<u8>,
        _chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        Err(NetError::Protocol(
            "unexpected chunked blob upload in churny repair transport".to_owned(),
        ))
    }

    async fn fetch_blob_chunked(
        &self,
        _peer: &PeerAddress,
        _hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        Ok(None)
    }
}

fn attachment_media_type_for_message(events: &[SignedEvent], event_id: &str) -> String {
    let event = events
        .iter()
        .find(|event| event.event_id.0 == event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &event.event.body else {
        panic!("expected encrypted message event");
    };
    attachments[0].media_type.clone()
}

fn insert_corrupt_event_json(
    data_dir: &std::path::Path,
    workspace_id: &WorkspaceId,
    event_id: &str,
) {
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

fn assert_oversized_peer_endpoint_error<T>(result: Result<T, RuntimeError>) {
    match result {
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "peer endpoint",
            actual_bytes,
            max_bytes: PEER_ENDPOINT_MAX_BYTES,
        }) if actual_bytes == PEER_ENDPOINT_MAX_BYTES + 1 => {}
        Ok(_) => panic!("expected oversized peer endpoint error, got ok"),
        Err(error) => panic!("expected oversized peer endpoint error, got {error}"),
    }
}

fn assert_unsupported_peer_endpoint_error<T>(result: Result<T, RuntimeError>) {
    match result {
        Err(RuntimeError::UnsupportedPeerEndpoint) => {}
        Ok(_) => panic!("expected unsupported peer endpoint error, got ok"),
        Err(error) => panic!("expected unsupported peer endpoint error, got {error}"),
    }
}

fn assert_peer_protocol_error_contains<T>(result: Result<T, RuntimeError>, expected: &str) {
    match result {
        Err(error) if error.is_peer_protocol_error() => {
            let message = error
                .peer_protocol_error_message()
                .expect("protocol error message should be present");
            assert!(
                message.contains(expected),
                "expected protocol error containing {expected:?}, got {message:?}"
            );
        }
        Ok(_) => panic!("expected peer protocol error containing {expected:?}, got ok"),
        Err(error) => {
            panic!("expected peer protocol error containing {expected:?}, got {error}")
        }
    }
}

fn assert_oversized_identifier_error<T>(
    result: Result<T, RuntimeError>,
    expected_field: &'static str,
    expected_max_bytes: usize,
) {
    match result {
        Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes,
            max_bytes,
        }) if field == expected_field
            && actual_bytes == expected_max_bytes + 1
            && max_bytes == expected_max_bytes => {}
        Ok(_) => panic!("expected oversized {expected_field} error, got ok"),
        Err(error) => panic!("expected oversized {expected_field} error, got {error}"),
    }
}

fn assert_oversized_metadata_file_error<T>(
    result: Result<T, RuntimeError>,
    expected_field: &'static str,
    expected_max_bytes: usize,
) {
    match result {
        Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes,
            max_bytes,
        }) if field == expected_field
            && actual_bytes == expected_max_bytes + 1
            && max_bytes == expected_max_bytes => {}
        Ok(_) => panic!("expected oversized {expected_field} error, got ok"),
        Err(error) => panic!("expected oversized {expected_field} error, got {error}"),
    }
}

fn assert_required_metadata_field_error<T>(
    result: Result<T, RuntimeError>,
    expected_field: &'static str,
) {
    match result {
        Err(RuntimeError::MetadataFieldRequired { field }) if field == expected_field => {}
        Ok(_) => panic!("expected required {expected_field} error, got ok"),
        Err(error) => panic!("expected required {expected_field} error, got {error}"),
    }
}

fn assert_oversized_runtime_path_error<T>(
    result: Result<T, RuntimeError>,
    expected_field: &'static str,
) {
    match result {
        Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes,
            max_bytes,
        }) if field == expected_field
            && actual_bytes > RUNTIME_PATH_MAX_BYTES
            && max_bytes == RUNTIME_PATH_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized {expected_field} error, got ok"),
        Err(error) => panic!("expected oversized {expected_field} error, got {error}"),
    }
}

fn assert_oversized_runtime_passphrase_error<T>(result: Result<T, RuntimeError>) {
    match result {
        Err(RuntimeError::MetadataFieldTooLarge {
            field,
            actual_bytes,
            max_bytes,
        }) if field == "identity passphrase"
            && actual_bytes > RUNTIME_PASSPHRASE_MAX_BYTES
            && max_bytes == RUNTIME_PASSPHRASE_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized identity passphrase error, got ok"),
        Err(error) => panic!("expected oversized identity passphrase error, got {error}"),
    }
}

mod suite_01;
mod suite_02;
mod suite_03;
mod suite_04;
mod suite_05;
mod suite_06;
mod suite_07;
mod suite_08;
mod suite_09;
mod suite_10;
mod suite_11;
