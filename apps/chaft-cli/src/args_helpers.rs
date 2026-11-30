use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use anyhow::{Result, anyhow};
use chaft_crypto::{ContentKey, seal_message_markdown};
use chaft_identity::DeviceIdentity;
use chaft_net::{PeerAddress, PeerId};
use chaft_runtime::{LocalRuntime, RuntimePaths};
use chaft_types::{
    ChannelId, DeviceId, DeviceKeyPackageId, EventBody, EventId, MessageId,
    PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, PEER_ENDPOINT_MAX_BYTES,
    PEER_ENDPOINT_TRANSPORT_MAX_BYTES, REPLICA_RETENTION_HINT_MAX_BYTES, ReplicaStorageClass,
    SignableEvent, SignedEvent, WorkspaceId, is_canonical_event_id_str,
    peer_endpoint_hint_is_supported, peer_endpoint_hint_transport_is_consistent,
    validate_channel_id_str, validate_device_id_str, validate_device_key_package_id_str,
    validate_event_id_str, validate_message_id_str, validate_workspace_id_str,
};

pub(crate) const DEVICE_KEY_PACKAGE_FILE_MAX_BYTES: u64 = 64 * 1024;
pub(crate) const KEY_TRANSFER_JSON_FILE_MAX_BYTES: u64 = 256 * 1024;
pub(crate) const RECOVERY_BUNDLE_JSON_FILE_MAX_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const CLI_PATH_MAX_BYTES: usize = 64 * 1024;

use crate::cli_args::*;

pub(crate) fn validate_secret_source_selection(cli: &Cli) -> Result<()> {
    let recovery_uses_stdin = matches!(
        &cli.command,
        Command::ExportRecoveryBundle {
            passphrase_stdin: true,
            ..
        } | Command::ImportRecoveryBundle {
            passphrase_stdin: true,
            ..
        }
    );
    if cli.identity_passphrase_stdin && recovery_uses_stdin {
        return Err(anyhow!(
            "standard input cannot supply both the identity and recovery passphrases in one invocation"
        ));
    }
    Ok(())
}

pub(crate) fn open_runtime(
    data_dir: &Path,
    identity_file: Option<PathBuf>,
    identity_passphrase: Option<&str>,
) -> Result<LocalRuntime> {
    validate_runtime_paths(data_dir, identity_file.clone())?;
    LocalRuntime::open_with_identity_passphrase(data_dir, identity_file, identity_passphrase)
        .map_err(Into::into)
}

pub(crate) fn checked_cli_path_arg(path: PathBuf, label: &str) -> Result<PathBuf> {
    validate_cli_path(&path, label)?;
    Ok(path)
}

pub(crate) fn checked_optional_cli_path_arg(
    path: Option<PathBuf>,
    label: &str,
) -> Result<Option<PathBuf>> {
    path.map(|path| checked_cli_path_arg(path, label))
        .transpose()
}

pub(crate) fn checked_runtime_paths(
    data_dir: &Path,
    identity_file: Option<PathBuf>,
) -> Result<RuntimePaths> {
    let paths = RuntimePaths::new(data_dir, identity_file);
    validate_runtime_path_set(&paths)?;
    Ok(paths)
}

pub(crate) fn validate_runtime_paths(
    data_dir: &Path,
    identity_file: Option<PathBuf>,
) -> Result<()> {
    checked_runtime_paths(data_dir, identity_file).map(|_| ())
}

pub(crate) fn validate_runtime_path_set(paths: &RuntimePaths) -> Result<()> {
    validate_cli_path(&paths.data_dir, "data directory")?;
    validate_cli_path(&paths.identity_file, "identity file")?;
    validate_cli_path(&paths.event_store, "event store path")?;
    validate_cli_path(&paths.search_index, "search index path")?;
    validate_cli_path(&paths.blob_store, "blob store path")?;
    validate_cli_path(&paths.workspace_keys_dir, "workspace keys path")?;
    validate_cli_path(&paths.blob_transfer_ledger, "blob transfer ledger path")?;
    validate_cli_path(
        &paths.compromise_response_ledger,
        "compromise response ledger path",
    )?;
    Ok(())
}

pub(crate) fn validate_cli_path(path: &Path, label: &str) -> Result<()> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() {
        return Err(anyhow!("{label} cannot be empty"));
    }
    if bytes.len() > CLI_PATH_MAX_BYTES {
        return Err(anyhow!(
            "{label} is too large ({} bytes, max {})",
            bytes.len(),
            CLI_PATH_MAX_BYTES
        ));
    }
    Ok(())
}

pub(crate) fn read_device_key_package_file(path: &Path) -> Result<Vec<u8>> {
    read_file_with_limit(
        path,
        DEVICE_KEY_PACKAGE_FILE_MAX_BYTES,
        "device key package",
    )
}

pub(crate) fn read_key_transfer_json_file(path: &Path) -> Result<Vec<u8>> {
    read_file_with_limit(path, KEY_TRANSFER_JSON_FILE_MAX_BYTES, "key transfer JSON")
}

pub(crate) fn read_recovery_bundle_json_file(path: &Path) -> Result<Vec<u8>> {
    read_file_with_limit(
        path,
        RECOVERY_BUNDLE_JSON_FILE_MAX_BYTES,
        "recovery bundle JSON",
    )
}

pub(crate) fn read_file_with_limit(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>> {
    validate_cli_path(path, label)?;
    let metadata = fs::metadata(path)?;
    if metadata.len() > max_bytes {
        return Err(anyhow!(
            "{} is too large ({} bytes, max {})",
            label,
            metadata.len(),
            max_bytes
        ));
    }

    let file = fs::File::open(path)?;
    let mut limited_file = file.take(max_bytes + 1);
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes) as usize);
    limited_file.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(anyhow!(
            "{} is too large ({} bytes, max {})",
            label,
            bytes.len(),
            max_bytes
        ));
    }
    Ok(bytes)
}

pub(crate) fn resolve_identity(
    data_dir: &Path,
    identity_file: Option<&Path>,
    identity_passphrase: Option<&str>,
) -> Result<DeviceIdentity> {
    let identity_path = identity_file
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("device.json"));
    validate_cli_path(&identity_path, "identity file")?;
    DeviceIdentity::load_or_generate_with_passphrase(identity_path, identity_passphrase)
        .map_err(Into::into)
}

pub(crate) fn signed_sample_events(identity: &DeviceIdentity) -> Result<Vec<SignedEvent>> {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let content_key = ContentKey::generate();
    let sealed_markdown = seal_message_markdown(
        "dev-sample-workspace-key",
        &content_key,
        &workspace_id,
        &channel_id,
        &message_id,
        "hello from an encrypted signed local-first event",
    )?;

    let workspace = SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Local".to_owned(),
        },
    );
    let channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    let message = SignableEvent::new(
        workspace_id,
        Some(channel_id),
        identity.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown,
            attachments: Vec::new(),
        },
    );

    Ok(vec![
        identity.sign_event(workspace),
        identity.sign_event(channel),
        identity.sign_event(message),
    ])
}

pub(crate) fn workspace_id_arg(value: String) -> Result<WorkspaceId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("workspace ID is required"));
    }
    validate_workspace_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    Ok(WorkspaceId(value))
}

pub(crate) fn optional_workspace_id_arg(value: Option<String>) -> Result<Option<WorkspaceId>> {
    value.map(workspace_id_arg).transpose()
}

pub(crate) fn channel_id_arg(value: String) -> Result<ChannelId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("channel ID is required"));
    }
    validate_channel_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    Ok(ChannelId(value))
}

pub(crate) fn message_id_arg(value: String) -> Result<MessageId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("message ID is required"));
    }
    validate_message_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    Ok(MessageId(value))
}

pub(crate) fn event_id_arg(value: String) -> Result<EventId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("event ID is required"));
    }
    validate_event_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    if !is_canonical_event_id_str(&value) {
        return Err(anyhow!("event ID must be canonical"));
    }
    Ok(EventId(value))
}

pub(crate) fn source_event_id_arg(value: Option<String>) -> Result<Option<EventId>> {
    value.map(event_id_arg).transpose()
}

pub(crate) fn device_id_arg(value: String) -> Result<DeviceId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("device ID is required"));
    }
    validate_device_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    Ok(DeviceId(value))
}

pub(crate) fn device_key_package_id_arg(value: String) -> Result<DeviceKeyPackageId> {
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(anyhow!("device key package ID is required"));
    }
    validate_device_key_package_id_str(&value).map_err(|error| anyhow!(error.to_string()))?;
    Ok(DeviceKeyPackageId(value))
}

pub(crate) fn peer_address(endpoint: String) -> Result<PeerAddress> {
    let endpoint = normalize_peer_endpoint(endpoint)?;
    Ok(PeerAddress {
        peer_id: PeerId(endpoint.clone()),
        endpoint,
    })
}

pub(crate) fn normalize_peer_endpoint(endpoint: String) -> Result<String> {
    let endpoint = endpoint.trim().to_owned();
    if endpoint.is_empty() {
        return Err(anyhow!("peer endpoint is required"));
    }
    if endpoint.len() > PEER_ENDPOINT_MAX_BYTES {
        return Err(anyhow!(
            "peer endpoint is too large ({} bytes, max {})",
            endpoint.len(),
            PEER_ENDPOINT_MAX_BYTES
        ));
    }
    if !peer_endpoint_hint_is_supported(&endpoint) {
        return Err(anyhow!(
            "peer endpoint must be a direct TCP or native Iroh direct route"
        ));
    }
    Ok(endpoint)
}

pub(crate) fn peer_addresses(endpoints: Vec<String>) -> Result<Vec<PeerAddress>> {
    let endpoints = deduplicate_normalized_peer_endpoints(endpoints)?;
    if endpoints.len() > PEER_ENDPOINT_LIST_MAX_ITEMS {
        return Err(anyhow!(
            "peer endpoint list is too large ({} endpoints, max {})",
            endpoints.len(),
            PEER_ENDPOINT_LIST_MAX_ITEMS
        ));
    }
    Ok(endpoints
        .into_iter()
        .map(|endpoint| PeerAddress {
            peer_id: PeerId(endpoint.clone()),
            endpoint,
        })
        .collect())
}

pub(crate) fn join_envelope_texts(envelopes: Vec<Vec<u8>>, label: &str) -> Result<Vec<String>> {
    envelopes
        .into_iter()
        .map(|envelope| {
            String::from_utf8(envelope)
                .map_err(|_| anyhow!("{label} envelope response was not UTF-8 JSON"))
        })
        .collect()
}

pub(crate) fn deduplicate_normalized_peer_endpoints(endpoints: Vec<String>) -> Result<Vec<String>> {
    let mut deduplicated = Vec::new();
    let mut seen = BTreeSet::new();
    for endpoint in endpoints {
        let endpoint = normalize_peer_endpoint(endpoint)?;
        if seen.insert(endpoint.clone()) {
            deduplicated.push(endpoint);
        }
    }
    Ok(deduplicated)
}

pub(crate) fn normalize_peer_endpoint_hint_inputs(
    endpoint_id: String,
    endpoint: String,
    transport: String,
) -> Result<(String, String, String)> {
    let endpoint_id = endpoint_id.trim().to_owned();
    if endpoint_id.is_empty() {
        return Err(anyhow!("peer endpoint ID is required"));
    }
    if endpoint_id.len() > PEER_ENDPOINT_ID_MAX_BYTES {
        return Err(anyhow!(
            "peer endpoint ID is too large ({} bytes, max {})",
            endpoint_id.len(),
            PEER_ENDPOINT_ID_MAX_BYTES
        ));
    }

    let endpoint = normalize_peer_endpoint(endpoint)?;
    if !peer_endpoint_hint_is_supported(&endpoint) {
        return Err(anyhow!(
            "peer endpoint must be a direct TCP or native Iroh direct route"
        ));
    }

    let transport = infer_peer_endpoint_transport(&endpoint, &transport);
    if transport.is_empty() {
        return Err(anyhow!("peer endpoint transport is required"));
    }
    if transport.len() > PEER_ENDPOINT_TRANSPORT_MAX_BYTES {
        return Err(anyhow!(
            "peer endpoint transport is too large ({} bytes, max {})",
            transport.len(),
            PEER_ENDPOINT_TRANSPORT_MAX_BYTES
        ));
    }
    if !peer_endpoint_hint_transport_is_consistent(&endpoint, &transport) {
        return Err(anyhow!(
            "peer endpoint transport does not match the endpoint route"
        ));
    }

    Ok((endpoint_id, endpoint, transport))
}

pub(crate) fn parse_optional_replica_storage_class(
    value: Option<String>,
) -> Result<Option<ReplicaStorageClass>> {
    value
        .map(|value| {
            let normalized = value.trim().replace('-', "_");
            ReplicaStorageClass::from_wire(&normalized).ok_or_else(|| {
                anyhow!(
                    "replica storage class must be one of: {}",
                    ReplicaStorageClass::supported_wire_values().join(", ")
                )
            })
        })
        .transpose()
}

pub(crate) fn normalize_optional_replica_retention_hint(
    value: Option<String>,
) -> Result<Option<String>> {
    value
        .map(|value| {
            let value = value.trim().to_owned();
            if value.is_empty() {
                return Err(anyhow!("replica retention hint is required when provided"));
            }
            if value.len() > REPLICA_RETENTION_HINT_MAX_BYTES {
                return Err(anyhow!(
                    "replica retention hint is too large ({} bytes, max {})",
                    value.len(),
                    REPLICA_RETENTION_HINT_MAX_BYTES
                ));
            }
            Ok(value)
        })
        .transpose()
}

pub(crate) fn infer_peer_endpoint_transport(endpoint: &str, transport: &str) -> String {
    let transport = transport.trim();
    if !transport.eq_ignore_ascii_case("auto") {
        return transport.to_owned();
    }
    if endpoint.trim_start().starts_with("iroh://") {
        "iroh".to_owned()
    } else {
        "direct-tcp".to_owned()
    }
}
