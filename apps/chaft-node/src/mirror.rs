use std::{
    collections::{BTreeSet, HashMap},
    error::Error as StdError,
    fmt, fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, bail};
use chaft_core::WorkspaceState;
use chaft_identity::verify_self_contained_event;
use chaft_media::BlobStore;
use chaft_net::{ChaftTransport, NetError, PeerAddress, PeerId};
use chaft_net_direct::BlobSyncTransport;
use chaft_net_iroh::IrohTransport;
use chaft_store::{EventStore, WorkspaceEventStorageHealth, WorkspaceEventStorageRepair};
use chaft_sync::{PullSyncReport, pull_workspace_from_peer_with_inventory};
use chaft_types::{
    EventBody, PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, PEER_ENDPOINT_MAX_BYTES,
    PEER_ENDPOINT_TRANSPORT_MAX_BYTES, ReplicaStorageClass, SignedEvent, WorkspaceId,
    direct_tcp_peer_listen_address_is_valid, peer_endpoint_hint_is_supported,
    peer_endpoint_hint_transport_is_consistent, validate_workspace_id_str,
};
use serde_json::json;

use crate::*;

pub(crate) fn mirror_peer_addresses(peer_endpoints: Vec<String>) -> Result<Vec<PeerAddress>> {
    let peer_endpoints = deduplicate_normalized_peer_endpoints(peer_endpoints)?;
    if peer_endpoints.len() > PEER_ENDPOINT_LIST_MAX_ITEMS {
        bail!(
            "mirror peer endpoint list is too large ({} endpoints, max {})",
            peer_endpoints.len(),
            PEER_ENDPOINT_LIST_MAX_ITEMS
        );
    }
    let peers = peer_endpoints
        .into_iter()
        .map(|peer_endpoint| PeerAddress {
            peer_id: PeerId(peer_endpoint.clone()),
            endpoint: peer_endpoint,
        })
        .collect::<Vec<_>>();
    if peers.is_empty() {
        bail!("mirror-workspace requires at least one --peer endpoint");
    }
    Ok(peers)
}

pub(crate) fn deduplicate_normalized_peer_endpoints(
    peer_endpoints: Vec<String>,
) -> Result<Vec<String>> {
    let mut endpoints = Vec::new();
    let mut seen = BTreeSet::new();
    for peer_endpoint in peer_endpoints {
        let peer_endpoint = normalize_mirror_peer_endpoint(peer_endpoint)?;
        if seen.insert(peer_endpoint.clone()) {
            endpoints.push(peer_endpoint);
        }
    }
    Ok(endpoints)
}

pub(crate) fn normalize_mirror_peer_endpoint(endpoint: String) -> Result<String> {
    let endpoint = normalize_peer_endpoint(endpoint, "mirror peer endpoint")?;
    if !peer_endpoint_hint_is_supported(&endpoint) {
        bail!("mirror peer endpoint must be a direct TCP or native Iroh direct route");
    }
    Ok(endpoint)
}

pub(crate) fn normalize_listen_endpoint(endpoint: String, label: &str) -> Result<String> {
    let endpoint = normalize_peer_endpoint(endpoint, label)?;
    if !direct_tcp_peer_listen_address_is_valid(&endpoint) {
        bail!("{label} must be host:port with numeric port");
    }
    Ok(endpoint)
}

pub(crate) fn normalize_peer_endpoint(endpoint: String, label: &str) -> Result<String> {
    let endpoint = endpoint.trim().to_owned();
    if endpoint.is_empty() {
        bail!("{label} cannot be empty");
    }
    if endpoint.len() > PEER_ENDPOINT_MAX_BYTES {
        bail!(
            "{label} is too large ({} bytes, max {})",
            endpoint.len(),
            PEER_ENDPOINT_MAX_BYTES
        );
    }
    Ok(endpoint)
}

pub(crate) fn workspace_id_arg(value: String) -> Result<WorkspaceId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        bail!("workspace ID cannot be empty");
    }
    validate_workspace_id_str(&value).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(WorkspaceId(value))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorPeerSet {
    pub(crate) configured: Vec<PeerAddress>,
    pub(crate) discovered: Vec<PeerAddress>,
    pub(crate) active: Vec<PeerAddress>,
}

pub(crate) fn mirror_peer_set(
    configured_peers: &[PeerAddress],
    store: &EventStore,
    workspace_id: &WorkspaceId,
    discover_peers: bool,
    hosted_endpoint: Option<&MirrorHostedEndpoint>,
    now_unix_ms: u64,
) -> Result<MirrorPeerSet> {
    let mut active = Vec::new();
    let mut discovered = Vec::new();
    let mut seen = BTreeSet::new();
    let hosted_endpoint = hosted_endpoint.map(|endpoint| endpoint.endpoint.as_str());

    for peer in configured_peers {
        if hosted_endpoint == Some(peer.endpoint.as_str()) {
            continue;
        }
        if seen.insert(peer.endpoint.clone()) {
            active.push(peer.clone());
        }
    }

    if discover_peers {
        for peer in discovered_peer_addresses(store, workspace_id, now_unix_ms)? {
            if hosted_endpoint == Some(peer.endpoint.as_str()) {
                continue;
            }
            if seen.insert(peer.endpoint.clone()) {
                active.push(peer.clone());
                discovered.push(peer);
            }
        }
    }

    if active.is_empty() {
        bail!("mirror-workspace has no usable peer endpoints");
    }

    Ok(MirrorPeerSet {
        configured: configured_peers.to_vec(),
        discovered,
        active,
    })
}

pub(crate) fn discovered_peer_addresses(
    store: &EventStore,
    workspace_id: &WorkspaceId,
    now_unix_ms: u64,
) -> Result<Vec<PeerAddress>> {
    let events = verified_node_events(store.list_parseable_events_for_workspace(&workspace_id.0)?)
        .into_iter()
        .filter(peer_endpoint_hint_metadata_is_bounded)
        .collect::<Vec<_>>();
    if events.is_empty() {
        return Ok(Vec::new());
    }

    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&events)?;
    let mut endpoints = state
        .peer_endpoints
        .values()
        .filter(|endpoint| {
            endpoint
                .expires_at_ms
                .is_none_or(|expires_at_ms| expires_at_ms > now_unix_ms as i64)
        })
        .filter(|endpoint| !endpoint.endpoint.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>();
    endpoints.sort_by(|left, right| {
        discovered_peer_rank(left.is_backup_peer, left.replica_storage_class)
            .cmp(&discovered_peer_rank(
                right.is_backup_peer,
                right.replica_storage_class,
            ))
            .then_with(|| right.physical_ms.cmp(&left.physical_ms))
            .then_with(|| left.endpoint.cmp(&right.endpoint))
    });

    let mut peers = Vec::new();
    let mut seen = BTreeSet::new();
    for endpoint in endpoints {
        let peer_endpoint = endpoint.endpoint.trim();
        if peer_endpoint.is_empty() || peer_endpoint.len() > PEER_ENDPOINT_MAX_BYTES {
            continue;
        }
        if !peer_endpoint_hint_is_supported(peer_endpoint) {
            continue;
        }
        let peer_endpoint = peer_endpoint.to_owned();
        if seen.insert(peer_endpoint.clone()) {
            peers.push(PeerAddress {
                peer_id: PeerId(peer_endpoint.clone()),
                endpoint: peer_endpoint,
            });
            if peers.len() >= MAX_DISCOVERED_MIRROR_PEERS {
                break;
            }
        }
    }
    Ok(peers)
}

pub(crate) fn discovered_peer_rank(
    is_backup_peer: bool,
    replica_storage_class: Option<ReplicaStorageClass>,
) -> u8 {
    if !is_backup_peer {
        return 6;
    }
    match replica_storage_class {
        Some(ReplicaStorageClass::FullHistoryWithBlobs) => 0,
        Some(ReplicaStorageClass::FullHistory) => 1,
        None => 2,
        Some(ReplicaStorageClass::PartialHistory) => 3,
        Some(ReplicaStorageClass::MetadataIndex) => 4,
        Some(ReplicaStorageClass::EphemeralPeer) => 5,
    }
}

pub(crate) fn peer_endpoint_hint_metadata_is_bounded(event: &SignedEvent) -> bool {
    match &event.event.body {
        EventBody::PeerEndpointPublished {
            endpoint_id,
            endpoint,
            transport,
            ..
        } => {
            !endpoint_id.trim().is_empty()
                && !endpoint.trim().is_empty()
                && !transport.trim().is_empty()
                && endpoint_id.len() <= PEER_ENDPOINT_ID_MAX_BYTES
                && endpoint.len() <= PEER_ENDPOINT_MAX_BYTES
                && transport.len() <= PEER_ENDPOINT_TRANSPORT_MAX_BYTES
                && peer_endpoint_hint_is_supported(endpoint)
                && peer_endpoint_hint_transport_is_consistent(endpoint, transport)
        }
        _ => true,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorWorkspaceAttemptReport {
    pub(crate) peer_endpoint: String,
    pub(crate) report: MirrorWorkspaceReport,
    pub(crate) peer_failures: Vec<MirrorPeerFailure>,
    pub(crate) successful_peer_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorPeerFailure {
    pub(crate) peer_endpoint: String,
    pub(crate) error: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorWorkspaceAttemptError {
    pub(crate) peer_failures: Vec<MirrorPeerFailure>,
}

impl fmt::Display for MirrorWorkspaceAttemptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "all mirror peers failed: ")?;
        for (index, failure) in self.peer_failures.iter().enumerate() {
            if index > 0 {
                write!(formatter, "; ")?;
            }
            write!(formatter, "{}: {}", failure.peer_endpoint, failure.error)?;
        }
        Ok(())
    }
}

impl StdError for MirrorWorkspaceAttemptError {}

pub(crate) fn current_unix_millis() -> u64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    elapsed.as_millis().min(u128::from(u64::MAX)) as u64
}

pub(crate) fn write_mirror_success_status(
    status_file: Option<&Path>,
    workspace_id: &WorkspaceId,
    peer_set: &MirrorPeerSet,
    hosted_endpoint: Option<&MirrorHostedEndpoint>,
    checked_at_unix_ms: u64,
    storage_health: &serde_json::Value,
    attempt: &MirrorWorkspaceAttemptReport,
) {
    let report = &attempt.report;
    let partial = report.missing_blob_count > 0
        || report.gap_count > 0
        || mirror_storage_health_has_issue(storage_health);
    let status = json!({
        "schemaVersion": 1,
        "workspaceId": workspace_id.0,
        "configuredPeers": mirror_status_peer_endpoints(&peer_set.configured),
        "discoveredPeers": mirror_status_peer_endpoints(&peer_set.discovered),
        "activePeers": mirror_status_peer_endpoints(&peer_set.active),
        "hostedEndpoint": mirror_status_hosted_endpoint(hosted_endpoint),
        "checkedAtUnixMs": checked_at_unix_ms,
        "lastResult": "success",
        "health": if partial { "partial" } else { "healthy" },
        "partial": partial,
        "lastSuccessfulPeer": attempt.peer_endpoint,
        "lastError": null,
        "peerFailures": mirror_status_peer_failures(&attempt.peer_failures),
        "storageHealth": storage_health,
        "lastReport": {
            "successfulPeerCount": attempt.successful_peer_count,
            "requestedEventCount": report.requested_event_count,
            "fetchedEventCount": report.fetched_event_count,
            "fetchedBlobCount": report.fetched_blob_count,
            "missingBlobCount": report.missing_blob_count,
            "missingBlobHashes": mirror_status_missing_blob_hashes(&report.missing_blob_hashes),
            "ignoredEventCount": report.ignored_event_count,
            "gapCount": report.gap_count,
            "gaps": mirror_status_gaps(&report.gaps),
        },
    });
    write_mirror_status_file(status_file, &status);
}

pub(crate) fn write_mirror_failure_status(
    status_file: Option<&Path>,
    workspace_id: &WorkspaceId,
    peer_set: &MirrorPeerSet,
    hosted_endpoint: Option<&MirrorHostedEndpoint>,
    checked_at_unix_ms: u64,
    storage_health: &serde_json::Value,
    error: &MirrorWorkspaceAttemptError,
) {
    let status = json!({
        "schemaVersion": 1,
        "workspaceId": workspace_id.0,
        "configuredPeers": mirror_status_peer_endpoints(&peer_set.configured),
        "discoveredPeers": mirror_status_peer_endpoints(&peer_set.discovered),
        "activePeers": mirror_status_peer_endpoints(&peer_set.active),
        "hostedEndpoint": mirror_status_hosted_endpoint(hosted_endpoint),
        "checkedAtUnixMs": checked_at_unix_ms,
        "lastResult": "failed",
        "health": "unreachable",
        "partial": true,
        "lastSuccessfulPeer": null,
        "lastError": mirror_status_attempt_error(error),
        "peerFailures": mirror_status_peer_failures(&error.peer_failures),
        "storageHealth": storage_health,
        "lastReport": null,
    });
    write_mirror_status_file(status_file, &status);
}

pub(crate) fn mirror_status_storage_health(
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> serde_json::Value {
    match store.workspace_event_storage_health(&workspace_id.0) {
        Ok(health) => mirror_status_storage_health_value(&health),
        Err(error) => json!({
            "workspaceId": workspace_id.0,
            "error": error.to_string(),
        }),
    }
}

pub(crate) fn mirror_status_storage_health_value(
    health: &WorkspaceEventStorageHealth,
) -> serde_json::Value {
    json!({
        "workspaceId": health.workspace_id.as_str(),
        "totalEventCount": health.total_event_count,
        "parseableEventCount": health.parseable_event_count,
        "corruptEventCount": health.corrupt_event_count,
        "signatureValidMetadataCount": health.signature_valid_metadata_count,
        "servableEventCount": health.servable_event_count,
        "poisonedServableMetadataCount": health.poisoned_servable_metadata_count,
        "promotableServableMetadataCount": health.promotable_servable_metadata_count,
        "nonServableParseableEventCount": health.non_servable_parseable_event_count,
    })
}

pub(crate) fn repair_storage_metadata_report(
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> Result<serde_json::Value> {
    let repair = store.repair_workspace_event_storage_metadata(&workspace_id.0)?;
    let health = store.workspace_event_storage_health(&workspace_id.0)?;
    Ok(json!({
        "workspaceId": workspace_id.0.as_str(),
        "repair": mirror_status_storage_repair_value(&repair),
        "storageHealth": mirror_status_storage_health_value(&health),
    }))
}

pub(crate) fn mirror_status_storage_repair_value(
    repair: &WorkspaceEventStorageRepair,
) -> serde_json::Value {
    json!({
        "workspaceId": repair.workspace_id.as_str(),
        "totalEventCount": repair.total_event_count,
        "parseableEventCount": repair.parseable_event_count,
        "corruptEventCount": repair.corrupt_event_count,
        "signatureValidMetadataBeforeCount": repair.signature_valid_metadata_before_count,
        "signatureValidMetadataAfterCount": repair.signature_valid_metadata_after_count,
        "repairedMetadataCount": repair.repaired_metadata_count,
        "promotedServableMetadataCount": repair.promoted_servable_metadata_count,
        "clearedUnservableMetadataCount": repair.cleared_unservable_metadata_count,
    })
}

pub(crate) fn mirror_storage_health_has_issue(storage_health: &serde_json::Value) -> bool {
    storage_health
        .get("error")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|error| !error.is_empty())
        || status_u64(storage_health, "corruptEventCount").unwrap_or(0) > 0
        || status_u64(storage_health, "poisonedServableMetadataCount").unwrap_or(0) > 0
        || status_u64(storage_health, "promotableServableMetadataCount").unwrap_or(0) > 0
        || status_u64(storage_health, "nonServableParseableEventCount").unwrap_or(0) > 0
}

pub(crate) fn mirror_status_peer_endpoints(peers: &[PeerAddress]) -> Vec<String> {
    peers.iter().map(|peer| peer.endpoint.clone()).collect()
}

pub(crate) fn mirror_status_hosted_endpoint(
    hosted_endpoint: Option<&MirrorHostedEndpoint>,
) -> serde_json::Value {
    match hosted_endpoint {
        Some(hosted_endpoint) => json!({
            "endpoint": hosted_endpoint.endpoint,
            "transport": hosted_endpoint.transport,
        }),
        None => serde_json::Value::Null,
    }
}

pub(crate) fn mirror_status_peer_failures(
    peer_failures: &[MirrorPeerFailure],
) -> Vec<serde_json::Value> {
    peer_failures
        .iter()
        .map(|failure| {
            json!({
                "peerEndpoint": failure.peer_endpoint,
                "error": bounded_mirror_status_text(&failure.error),
            })
        })
        .collect()
}

pub(crate) fn mirror_status_attempt_error(error: &MirrorWorkspaceAttemptError) -> String {
    let mut message = String::from("all mirror peers failed");
    for (index, failure) in error.peer_failures.iter().enumerate() {
        let separator = if index == 0 { ": " } else { "; " };
        let next = format!("{separator}{}: {}", failure.peer_endpoint, failure.error);
        if message.len().saturating_add(next.len()) > MAX_MIRROR_STATUS_ERROR_BYTES {
            message.push_str(STATUS_TRUNCATED_SUFFIX);
            return bounded_mirror_status_text(&message);
        }
        message.push_str(&next);
    }
    bounded_mirror_status_text(&message)
}

pub(crate) fn bounded_mirror_status_text(value: &str) -> String {
    bounded_utf8_text(value, MAX_MIRROR_STATUS_ERROR_BYTES)
}

pub(crate) fn bounded_utf8_text(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_owned();
    }
    if max_bytes <= STATUS_TRUNCATED_SUFFIX.len() {
        return STATUS_TRUNCATED_SUFFIX[..max_bytes].to_owned();
    }

    let mut end = max_bytes - STATUS_TRUNCATED_SUFFIX.len();
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    let mut bounded = value[..end].to_owned();
    bounded.push_str(STATUS_TRUNCATED_SUFFIX);
    bounded
}

pub(crate) fn mirror_status_missing_blob_hashes(missing_blob_hashes: &[String]) -> Vec<String> {
    missing_blob_hashes
        .iter()
        .take(MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS)
        .cloned()
        .collect()
}

pub(crate) fn mirror_status_gaps(gaps: &[MirrorWorkspaceGap]) -> Vec<serde_json::Value> {
    gaps.iter()
        .take(MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS)
        .map(|gap| {
            json!({
                "eventId": gap.event_id,
                "missingParentIds": gap.missing_parent_ids,
            })
        })
        .collect()
}

pub(crate) fn write_mirror_status_file(status_file: Option<&Path>, status: &serde_json::Value) {
    let Some(status_file) = status_file else {
        return;
    };
    if let Err(error) = write_mirror_status_file_result(status_file, status) {
        eprintln!(
            "failed to write mirror status {}: {error}",
            status_file.display()
        );
    }
}

pub(crate) fn write_mirror_status_file_result(
    status_file: &Path,
    status: &serde_json::Value,
) -> Result<()> {
    validate_node_path(status_file, "mirror status file")?;
    let parent = status_file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }

    remove_legacy_mirror_status_temp_file(status_file)?;
    let (temp_file, mut file) = create_unique_mirror_status_temp_file(status_file)?;
    let result = (|| -> Result<()> {
        let status_bytes = serde_json::to_vec_pretty(status)?;
        if status_bytes.len() > MIRROR_STATUS_FILE_MAX_BYTES {
            bail!(
                "mirror status JSON is too large ({} bytes, max {})",
                status_bytes.len(),
                MIRROR_STATUS_FILE_MAX_BYTES
            );
        }
        file.write_all(&status_bytes)?;
        file.sync_all()?;
        drop(file);
        replace_mirror_status_file(&temp_file, status_file)?;
        if let Some(parent) = parent {
            sync_mirror_status_parent_directory(parent)?;
        }
        Ok(())
    })();

    if result.is_err() {
        match fs::remove_file(&temp_file) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => {}
        }
    }
    result
}

pub(crate) fn create_unique_mirror_status_temp_file(
    status_file: &Path,
) -> Result<(PathBuf, fs::File)> {
    let file_name = status_file
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| anyhow::anyhow!("mirror status path has no file name"))?;

    for _ in 0..32 {
        let counter = MIRROR_STATUS_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_file =
            status_file.with_file_name(format!(".{file_name}.tmp.{}.{}", process::id(), counter));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_file)
        {
            Ok(file) => return Ok((temp_file, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }

    Err(anyhow::anyhow!(
        "could not create unique mirror status temp file"
    ))
}

pub(crate) fn legacy_mirror_status_temp_file(status_file: &Path) -> Option<PathBuf> {
    let mut temp_file_name = status_file.file_name()?.to_os_string();
    temp_file_name.push(".tmp");
    Some(status_file.with_file_name(temp_file_name))
}

pub(crate) fn remove_legacy_mirror_status_temp_file(status_file: &Path) -> Result<()> {
    let Some(temp_file) = legacy_mirror_status_temp_file(status_file) else {
        return Ok(());
    };
    match fs::remove_file(temp_file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn sync_mirror_status_parent_directory(parent: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
    }
    Ok(())
}

pub(crate) fn replace_mirror_status_file(temp_file: &Path, status_file: &Path) -> Result<()> {
    for _ in 0..32 {
        match fs::rename(temp_file, status_file) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                match fs::remove_file(status_file) {
                    Ok(()) => {}
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    Err(error) => {
                        let _ = fs::remove_file(temp_file);
                        return Err(error.into());
                    }
                }
            }
            Err(error) => {
                let _ = fs::remove_file(temp_file);
                return Err(error.into());
            }
        }
    }

    let _ = fs::remove_file(temp_file);
    Err(anyhow::anyhow!("could not replace mirror status file"))
}

pub(crate) fn read_mirror_status_file(status_file: &Path) -> Result<serde_json::Value> {
    let bytes = read_mirror_status_file_bytes(status_file)?;
    serde_json::from_slice(&bytes).map_err(|error| {
        anyhow::anyhow!(
            "failed to parse mirror status {}: {error}",
            status_file.display()
        )
    })
}

pub(crate) fn read_mirror_status_file_bytes(status_file: &Path) -> Result<Vec<u8>> {
    validate_node_path(status_file, "mirror status file")?;
    let metadata = fs::metadata(status_file).map_err(|error| {
        anyhow::anyhow!(
            "failed to stat mirror status {}: {error}",
            status_file.display()
        )
    })?;
    if metadata.len() > MIRROR_STATUS_FILE_MAX_BYTES as u64 {
        bail!(
            "mirror status file {} is too large ({} bytes, max {})",
            status_file.display(),
            metadata.len(),
            MIRROR_STATUS_FILE_MAX_BYTES
        );
    }

    let file = fs::File::open(status_file).map_err(|error| {
        anyhow::anyhow!(
            "failed to read mirror status {}: {error}",
            status_file.display()
        )
    })?;
    let mut limited_file = file.take(MIRROR_STATUS_FILE_MAX_BYTES as u64 + 1);
    let mut bytes =
        Vec::with_capacity(metadata.len().min(MIRROR_STATUS_FILE_MAX_BYTES as u64) as usize);
    limited_file.read_to_end(&mut bytes).map_err(|error| {
        anyhow::anyhow!(
            "failed to read mirror status {}: {error}",
            status_file.display()
        )
    })?;
    if bytes.len() > MIRROR_STATUS_FILE_MAX_BYTES {
        bail!(
            "mirror status file {} is too large ({} bytes, max {})",
            status_file.display(),
            bytes.len(),
            MIRROR_STATUS_FILE_MAX_BYTES
        );
    }
    Ok(bytes)
}

pub(crate) fn mirror_status_summary_text(status: &serde_json::Value) -> String {
    mirror_status_summary_text_at(status, current_unix_millis())
}

pub(crate) fn mirror_status_summary_text_at(
    status: &serde_json::Value,
    now_unix_ms: u64,
) -> String {
    let workspace_id = status_string(status, "workspaceId").unwrap_or("unknown");
    let health = mirror_status_health(status);
    let last_result = status_string(status, "lastResult").unwrap_or("unknown");
    let checked_at_ms = status_u64(status, "checkedAtUnixMs");
    let checked_at = checked_at_ms
        .map(|value| value.to_string())
        .unwrap_or_else(|| "unknown".to_owned());
    let age_ms = checked_at_ms
        .map(|checked_at| now_unix_ms.saturating_sub(checked_at).to_string())
        .unwrap_or_else(|| "unknown".to_owned());
    let configured_peers = status_array_len(status, "configuredPeers");
    let discovered_peers = status_array_len(status, "discoveredPeers");
    let active_peers = status_array_len(status, "activePeers");
    let peer_failures = status_array_len(status, "peerFailures");
    let hosted_endpoint = status
        .get("hostedEndpoint")
        .and_then(|value| value.get("endpoint"))
        .and_then(serde_json::Value::as_str)
        .filter(|endpoint| !endpoint.is_empty())
        .unwrap_or("none");
    let hosted_transport = status
        .get("hostedEndpoint")
        .and_then(|value| value.get("transport"))
        .and_then(serde_json::Value::as_str)
        .filter(|transport| !transport.is_empty())
        .unwrap_or("none");
    let last_successful_peer = status_string(status, "lastSuccessfulPeer").unwrap_or("none");
    let last_report = status.get("lastReport").unwrap_or(&serde_json::Value::Null);
    let successful_peer_count = status_u64(last_report, "successfulPeerCount").unwrap_or(0);
    let requested_event_count = status_u64(last_report, "requestedEventCount").unwrap_or(0);
    let fetched_event_count = status_u64(last_report, "fetchedEventCount").unwrap_or(0);
    let fetched_blob_count = status_u64(last_report, "fetchedBlobCount").unwrap_or(0);
    let missing_blob_count = status_u64(last_report, "missingBlobCount").unwrap_or(0);
    let gap_count = status_u64(last_report, "gapCount").unwrap_or(0);
    let storage_health = status
        .get("storageHealth")
        .unwrap_or(&serde_json::Value::Null);
    let storage_total_count = status_u64(storage_health, "totalEventCount").unwrap_or(0);
    let storage_corrupt_count = status_u64(storage_health, "corruptEventCount").unwrap_or(0);
    let storage_poisoned_count =
        status_u64(storage_health, "poisonedServableMetadataCount").unwrap_or(0);
    let storage_promotable_count =
        status_u64(storage_health, "promotableServableMetadataCount").unwrap_or(0);
    let storage_non_servable_count =
        status_u64(storage_health, "nonServableParseableEventCount").unwrap_or(0);

    format!(
        "workspace={workspace_id} health={health} result={last_result} checkedAtUnixMs={checked_at} ageMs={age_ms} hostedEndpoint={hosted_endpoint} hostedTransport={hosted_transport} lastSuccessfulPeer={last_successful_peer} configuredPeers={configured_peers} discoveredPeers={discovered_peers} activePeers={active_peers} successfulPeers={successful_peer_count} requested={requested_event_count} fetched={fetched_event_count} blobs={fetched_blob_count} missingBlobs={missing_blob_count} gaps={gap_count} failures={peer_failures} storageRows={storage_total_count} storageCorrupt={storage_corrupt_count} storagePoisoned={storage_poisoned_count} storagePromotable={storage_promotable_count} storageNonServable={storage_non_servable_count}"
    )
}

pub(crate) fn ensure_mirror_status_healthy(status: &serde_json::Value) -> Result<()> {
    let health = mirror_status_health(status);
    if health == "healthy" {
        return Ok(());
    }
    bail!("mirror health is {health}");
}

pub(crate) fn ensure_mirror_status_fresh(
    status: &serde_json::Value,
    max_age_seconds: u64,
    now_unix_ms: u64,
) -> Result<()> {
    let checked_at_ms = status_u64(status, "checkedAtUnixMs")
        .ok_or_else(|| anyhow::anyhow!("mirror status is missing checkedAtUnixMs"))?;
    let age_ms = now_unix_ms.saturating_sub(checked_at_ms);
    let max_age_ms = max_age_seconds.saturating_mul(1_000);
    if age_ms <= max_age_ms {
        return Ok(());
    }
    bail!("mirror status is stale: ageMs={age_ms}, maxAgeMs={max_age_ms}");
}

pub(crate) fn mirror_status_health(status: &serde_json::Value) -> &str {
    status_string(status, "health").unwrap_or("unknown")
}

pub(crate) fn status_string<'a>(status: &'a serde_json::Value, field: &str) -> Option<&'a str> {
    status
        .get(field)
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
}

pub(crate) fn status_u64(status: &serde_json::Value, field: &str) -> Option<u64> {
    status.get(field).and_then(serde_json::Value::as_u64)
}

pub(crate) fn status_array_len(status: &serde_json::Value, field: &str) -> usize {
    status
        .get(field)
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len)
}

struct EventPullPass {
    reachable_peers: Vec<PeerAddress>,
    last_successful_peer: Option<String>,
    successful_peer_count: usize,
    peer_failures: Vec<MirrorPeerFailure>,
    requested_event_count: usize,
    fetched_event_count: usize,
    ignored_event_count: usize,
}

impl EventPullPass {
    fn new() -> Self {
        Self {
            reachable_peers: Vec::new(),
            last_successful_peer: None,
            successful_peer_count: 0,
            peer_failures: Vec::new(),
            requested_event_count: 0,
            fetched_event_count: 0,
            ignored_event_count: 0,
        }
    }

    fn merge(&mut self, other: Self) {
        self.reachable_peers.extend(other.reachable_peers);
        if let Some(peer_endpoint) = other.last_successful_peer {
            self.last_successful_peer = Some(peer_endpoint);
        }
        self.successful_peer_count += other.successful_peer_count;
        self.peer_failures.extend(other.peer_failures);
        self.requested_event_count += other.requested_event_count;
        self.fetched_event_count += other.fetched_event_count;
        self.ignored_event_count += other.ignored_event_count;
    }
}

pub(crate) async fn mirror_workspace_from_peer_set_once(
    transport: &IrohTransport,
    peer_set: &MirrorPeerSet,
    store: &EventStore,
    blob_store: &BlobStore,
    workspace_id: &WorkspaceId,
    options: &MirrorWorkspaceRunOptions,
) -> std::result::Result<MirrorWorkspaceAttemptReport, MirrorWorkspaceAttemptError> {
    let mut pass =
        pull_workspace_events_from_peers(transport, &peer_set.active, store, workspace_id).await;
    if pass.successful_peer_count == 0 {
        return Err(MirrorWorkspaceAttemptError {
            peer_failures: pass.peer_failures,
        });
    }

    if options.discover_peers {
        let refreshed_peer_set = mirror_peer_set(
            &peer_set.configured,
            store,
            workspace_id,
            true,
            options.hosted_endpoint.as_ref(),
            current_unix_millis(),
        )
        .map_err(|error| MirrorWorkspaceAttemptError {
            peer_failures: vec![MirrorPeerFailure {
                peer_endpoint: "discovered-peers".to_owned(),
                error: bounded_mirror_status_text(&error.to_string()),
            }],
        })?;

        let active = peer_set
            .active
            .iter()
            .map(|peer| peer.endpoint.as_str())
            .collect::<BTreeSet<_>>();
        let newly_discovered = refreshed_peer_set
            .active
            .into_iter()
            .filter(|peer| !active.contains(peer.endpoint.as_str()))
            .collect::<Vec<_>>();
        if !newly_discovered.is_empty() {
            let discovered_pass =
                pull_workspace_events_from_peers(transport, &newly_discovered, store, workspace_id)
                    .await;
            pass.merge(discovered_pass);
        }
    }

    finalize_mirror_workspace_pass(transport, pass, store, blob_store, workspace_id)
        .await
        .map_err(|error| MirrorWorkspaceAttemptError {
            peer_failures: vec![MirrorPeerFailure {
                peer_endpoint: "local-store".to_owned(),
                error: bounded_mirror_status_text(&error.to_string()),
            }],
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorWorkspaceReport {
    pub(crate) requested_event_count: usize,
    pub(crate) fetched_event_count: usize,
    pub(crate) fetched_blob_count: usize,
    pub(crate) missing_blob_count: usize,
    pub(crate) missing_blob_hashes: Vec<String>,
    pub(crate) ignored_event_count: usize,
    pub(crate) gap_count: usize,
    pub(crate) gaps: Vec<MirrorWorkspaceGap>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorWorkspaceGap {
    pub(crate) event_id: String,
    pub(crate) missing_parent_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct LocalWorkspaceMaterialization {
    pub(crate) applied_events: Vec<SignedEvent>,
    pub(crate) gaps: Vec<MirrorWorkspaceGap>,
}

async fn pull_workspace_events_from_peers(
    transport: &IrohTransport,
    peers: &[PeerAddress],
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> EventPullPass {
    let mut pass = EventPullPass::new();
    for peer in peers {
        match pull_workspace_events_from_peer(transport, peer, store, workspace_id).await {
            Ok(report) => {
                pass.successful_peer_count += 1;
                pass.last_successful_peer = Some(peer.endpoint.clone());
                pass.reachable_peers.push(peer.clone());
                pass.requested_event_count += report.requested_event_ids.len();
                pass.fetched_event_count += report.fetched_event_ids.len();
                pass.ignored_event_count += report.ignored_event_ids.len();
            }
            Err(error) => pass.peer_failures.push(MirrorPeerFailure {
                peer_endpoint: peer.endpoint.clone(),
                error: bounded_mirror_status_text(&error.to_string()),
            }),
        }
    }
    pass
}

async fn pull_workspace_events_from_peer(
    transport: &IrohTransport,
    peer: &PeerAddress,
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> Result<PullSyncReport> {
    let remote_event_ids = transport
        .fetch_workspace_inventory(peer, workspace_id)
        .await?;
    pull_workspace_from_peer_with_inventory(
        transport,
        peer,
        store,
        workspace_id.clone(),
        remote_event_ids,
    )
    .await
    .map_err(Into::into)
}

async fn finalize_mirror_workspace_pass(
    transport: &IrohTransport,
    mut pass: EventPullPass,
    store: &EventStore,
    blob_store: &BlobStore,
    workspace_id: &WorkspaceId,
) -> Result<MirrorWorkspaceAttemptReport> {
    let peer_endpoint = pass
        .last_successful_peer
        .take()
        .ok_or_else(|| anyhow::anyhow!("no reachable mirror peers succeeded"))?;
    let materialized = materialize_local_workspace(store, workspace_id)?;
    let mut missing_local_blob_hashes = Vec::new();
    for blob_hash in attachment_blob_hashes(&materialized.applied_events) {
        if !chaft_media::is_canonical_blob_hash(&blob_hash) {
            continue;
        }
        if blob_store.has_complete_blob(&blob_hash)? {
            continue;
        }
        missing_local_blob_hashes.push(blob_hash);
    }

    let (fetched_blob_count, missing_blob_hashes) = if missing_local_blob_hashes.is_empty() {
        (0, Vec::new())
    } else {
        reconcile_missing_blobs_across_peers(
            transport,
            &pass.reachable_peers,
            blob_store,
            &missing_local_blob_hashes,
            &mut pass.peer_failures,
        )
        .await?
    };

    let gaps = materialized.gaps;
    Ok(MirrorWorkspaceAttemptReport {
        peer_endpoint,
        report: MirrorWorkspaceReport {
            requested_event_count: pass.requested_event_count,
            fetched_event_count: pass.fetched_event_count,
            fetched_blob_count,
            missing_blob_count: missing_blob_hashes.len(),
            missing_blob_hashes,
            ignored_event_count: pass.ignored_event_count,
            gap_count: gaps.len(),
            gaps,
        },
        peer_failures: pass.peer_failures,
        successful_peer_count: pass.successful_peer_count,
    })
}

async fn reconcile_missing_blobs_across_peers(
    transport: &IrohTransport,
    peers: &[PeerAddress],
    blob_store: &BlobStore,
    missing_local_blob_hashes: &[String],
    peer_failures: &mut Vec<MirrorPeerFailure>,
) -> Result<(usize, Vec<String>)> {
    let mut fetched_blob_count = 0;

    for peer in peers {
        let mut still_missing = Vec::new();
        for blob_hash in missing_local_blob_hashes {
            if !chaft_media::is_canonical_blob_hash(blob_hash) {
                continue;
            }
            if !blob_store.has_complete_blob(blob_hash)? {
                still_missing.push(blob_hash.clone());
            }
        }
        if still_missing.is_empty() {
            break;
        }

        let (fetched_blobs, batch_fetch_error) =
            match transport.fetch_blobs(peer, still_missing.clone()).await {
                Ok(blobs) => (blobs, None),
                Err(error) => (HashMap::new(), Some(error)),
            };
        let mut recovered_any_via_chunked = false;

        for blob_hash in still_missing {
            if let Some(bytes) = fetched_blobs.get(&blob_hash) {
                match blob_store.put_bytes_with_hash(&blob_hash, bytes) {
                    Ok(()) => {
                        fetched_blob_count += 1;
                        continue;
                    }
                    Err(error) => {
                        record_peer_failure_once(peer_failures, peer, &error.to_string());
                        continue;
                    }
                }
            }

            match transport.fetch_blob_chunked(peer, &blob_hash).await {
                Ok(Some(bytes)) => match blob_store.put_bytes_with_hash(&blob_hash, &bytes) {
                    Ok(()) => {
                        fetched_blob_count += 1;
                        recovered_any_via_chunked = true;
                    }
                    Err(error) => {
                        record_peer_failure_once(peer_failures, peer, &error.to_string());
                    }
                },
                Ok(None) => {
                    if pull_available_blob_chunks_from_peer(
                        transport,
                        peer,
                        blob_store,
                        &blob_hash,
                        peer_failures,
                    )
                    .await?
                    {
                        fetched_blob_count += 1;
                        recovered_any_via_chunked = true;
                    }
                }
                Err(error) => {
                    record_non_fatal_blob_peer_error(peer_failures, peer, &error);
                }
            }
        }

        if let Some(error) = batch_fetch_error
            && !(recovered_any_via_chunked
                && chaft_net_direct::response_error_may_be_oversized_response(&error))
        {
            record_non_fatal_blob_peer_error(peer_failures, peer, &error);
        }
    }

    let mut remaining_missing = Vec::new();
    for blob_hash in missing_local_blob_hashes {
        if !chaft_media::is_canonical_blob_hash(blob_hash) {
            continue;
        }
        if !blob_store.has_complete_blob(blob_hash)? {
            remaining_missing.push(blob_hash.clone());
        }
    }
    Ok((fetched_blob_count, remaining_missing))
}

async fn pull_available_blob_chunks_from_peer(
    transport: &IrohTransport,
    peer: &PeerAddress,
    blob_store: &BlobStore,
    blob_hash: &str,
    peer_failures: &mut Vec<MirrorPeerFailure>,
) -> Result<bool> {
    let availabilities = match transport
        .fetch_blob_availabilities(peer, vec![blob_hash.to_owned()])
        .await
    {
        Ok(availabilities) => availabilities,
        Err(error) => {
            record_non_fatal_blob_peer_error(peer_failures, peer, &error);
            return Ok(false);
        }
    };
    let Some(availability) = availabilities.get(blob_hash) else {
        return Ok(false);
    };
    let Some(descriptor) = availability.descriptor.as_ref() else {
        return Ok(false);
    };
    if descriptor.hash != blob_hash {
        record_peer_failure_once(peer_failures, peer, "mismatched blob descriptor hash");
        return Ok(false);
    }
    if let Err(error) = chaft_media::validate_blob_descriptor(descriptor) {
        record_peer_failure_once(peer_failures, peer, &error.to_string());
        return Ok(false);
    }

    let available_chunks = availability
        .available_chunk_hashes
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let needed_chunks = blob_store
        .missing_chunks(descriptor)?
        .into_iter()
        .filter(|chunk_hash| available_chunks.contains(chunk_hash.as_str()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if needed_chunks.is_empty() {
        match blob_store.verify_and_put_manifest(descriptor) {
            Ok(verified) => return Ok(verified),
            Err(error) => {
                record_peer_failure_once(peer_failures, peer, &error.to_string());
                return Ok(false);
            }
        }
    }

    let fetched_chunks = match transport.fetch_blobs(peer, needed_chunks).await {
        Ok(chunks) => chunks,
        Err(error) => {
            record_non_fatal_blob_peer_error(peer_failures, peer, &error);
            return Ok(false);
        }
    };
    for (chunk_hash, chunk_bytes) in fetched_chunks {
        if let Err(error) = blob_store.put_chunk_with_hash(&chunk_hash, &chunk_bytes) {
            record_peer_failure_once(peer_failures, peer, &error.to_string());
        }
    }

    match blob_store.verify_and_put_manifest(descriptor) {
        Ok(verified) => Ok(verified),
        Err(error) => {
            record_peer_failure_once(peer_failures, peer, &error.to_string());
            Ok(false)
        }
    }
}

fn is_blob_store_unavailable_error(error: &NetError) -> bool {
    matches!(error, NetError::Protocol(message) if message.contains("blob store unavailable"))
}

fn record_non_fatal_blob_peer_error(
    peer_failures: &mut Vec<MirrorPeerFailure>,
    peer: &PeerAddress,
    error: &NetError,
) {
    if !is_blob_store_unavailable_error(error) {
        record_peer_failure_once(peer_failures, peer, &error.to_string());
    }
}

fn record_peer_failure_once(
    peer_failures: &mut Vec<MirrorPeerFailure>,
    peer: &PeerAddress,
    error_message: &str,
) {
    let bounded = bounded_mirror_status_text(error_message);
    if !peer_failures
        .iter()
        .any(|existing| existing.peer_endpoint == peer.endpoint && existing.error == bounded)
    {
        peer_failures.push(MirrorPeerFailure {
            peer_endpoint: peer.endpoint.clone(),
            error: bounded,
        });
    }
}

pub(crate) fn attachment_blob_hashes(events: &[SignedEvent]) -> Vec<String> {
    let mut hashes = BTreeSet::new();
    for event in events {
        let attachments = match &event.event.body {
            EventBody::MessageCreated { attachments, .. }
            | EventBody::MessageCreatedEncrypted { attachments, .. }
            | EventBody::MessageReplyCreated { attachments, .. }
            | EventBody::MessageReplyCreatedEncrypted { attachments, .. } => attachments,
            _ => continue,
        };
        for attachment in attachments {
            hashes.insert(attachment.blob_hash.clone());
        }
    }
    hashes.into_iter().collect()
}

pub(crate) fn materialize_local_workspace(
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> Result<LocalWorkspaceMaterialization> {
    let events = verified_node_events(store.list_parseable_events_for_workspace(&workspace_id.0)?);
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(&events)?;
    let mut events_by_id = events
        .into_iter()
        .map(|event| (event.event_id.clone(), event))
        .collect::<HashMap<_, _>>();

    let applied_events = report
        .applied_events
        .into_iter()
        .filter_map(|event_id| events_by_id.remove(&event_id))
        .collect();
    let gaps = report
        .gaps
        .into_iter()
        .map(|gap| MirrorWorkspaceGap {
            event_id: gap.event_id.0,
            missing_parent_ids: gap
                .missing_parent_ids
                .into_iter()
                .map(|parent_id| parent_id.0)
                .collect(),
        })
        .collect();

    Ok(LocalWorkspaceMaterialization {
        applied_events,
        gaps,
    })
}

#[cfg(test)]
pub(crate) fn materialized_workspace_events(
    store: &EventStore,
    workspace_id: &WorkspaceId,
) -> Result<Vec<SignedEvent>> {
    Ok(materialize_local_workspace(store, workspace_id)?.applied_events)
}

pub(crate) fn verified_node_events(events: Vec<SignedEvent>) -> Vec<SignedEvent> {
    events
        .into_iter()
        .filter(|event| {
            event.author_public_key.is_empty() || verify_self_contained_event(event).is_ok()
        })
        .collect()
}
