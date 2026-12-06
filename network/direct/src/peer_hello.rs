use chaft_net::{
    CURRENT_SYNC_PROTOCOL_VERSION, MIN_SUPPORTED_SYNC_PROTOCOL_VERSION, NetError, PeerCapabilities,
};
use chaft_store::EVENT_STORE_SCHEMA_VERSION;
use chaft_types::MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION;
use chaft_wire::{WirePeerCapabilities, WireSyncRequest, WireSyncRequestKind, WireSyncResponse};

use crate::client_wire::{AllowedResponseFields, validate_response_shape};
use crate::framing::response_error;

const MAX_PEER_HELLO_APP_VERSION_BYTES: usize = 64;
const MAX_PEER_HELLO_CAPABILITIES: usize = 32;
const MAX_PEER_HELLO_CAPABILITY_BYTES: usize = 64;

/// Returns the local node's advertised wire capabilities for `PeerHello`.
pub fn local_peer_capabilities() -> WirePeerCapabilities {
    WirePeerCapabilities {
        protocol_version: CURRENT_SYNC_PROTOCOL_VERSION,
        min_supported_protocol_version: MIN_SUPPORTED_SYNC_PROTOCOL_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        max_event_schema_version: MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION,
        storage_format_version: EVENT_STORE_SCHEMA_VERSION,
        capabilities: vec![
            "event-v2".to_owned(),
            "mls-rfc9420-x25519".to_owned(),
            "peer-hello-v1".to_owned(),
            "rbsr-v1".to_owned(),
            "workspace-rename-read-v1".to_owned(),
        ],
    }
}

/// Validates bounded syntax and invariants of a wire `PeerCapabilities` payload.
pub fn validate_peer_capabilities(
    raw: &WirePeerCapabilities,
) -> Result<PeerCapabilities, NetError> {
    if raw.protocol_version < 1 {
        return Err(NetError::Protocol(
            "peer capabilities protocol_version must be >= 1".to_owned(),
        ));
    }
    if raw.min_supported_protocol_version < 1
        || raw.min_supported_protocol_version > raw.protocol_version
    {
        return Err(NetError::Protocol(
            "peer capabilities min_supported_protocol_version must be in 1..=protocol_version"
                .to_owned(),
        ));
    }
    if raw.max_event_schema_version < 1 {
        return Err(NetError::Protocol(
            "peer capabilities max_event_schema_version must be >= 1".to_owned(),
        ));
    }
    if raw.app_version.is_empty()
        || raw.app_version.len() > MAX_PEER_HELLO_APP_VERSION_BYTES
        || !raw
            .app_version
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte))
    {
        return Err(NetError::Protocol(
            "peer capabilities app_version must be 1..=64 printable non-whitespace ASCII bytes"
                .to_owned(),
        ));
    }
    if raw.capabilities.len() > MAX_PEER_HELLO_CAPABILITIES {
        return Err(NetError::Protocol(format!(
            "peer capabilities count {} exceeds max {}",
            raw.capabilities.len(),
            MAX_PEER_HELLO_CAPABILITIES
        )));
    }
    for cap in &raw.capabilities {
        let valid_chars = (1..=MAX_PEER_HELLO_CAPABILITY_BYTES).contains(&cap.len())
            && cap.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_' | b'-')
            });
        if !valid_chars {
            return Err(NetError::Protocol(format!(
                "peer capabilities contains invalid capability token: {cap}"
            )));
        }
    }

    Ok(PeerCapabilities {
        protocol_version: raw.protocol_version,
        min_supported_protocol_version: raw.min_supported_protocol_version,
        app_version: raw.app_version.clone(),
        max_event_schema_version: raw.max_event_schema_version,
        storage_format_version: raw.storage_format_version,
        capabilities: raw.capabilities.clone(),
    })
}

/// Builds a `PeerHello` sync request carrying local capabilities.
pub fn peer_hello_request() -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::PeerHello as i32,
        peer_capabilities: Some(local_peer_capabilities()),
        ..Default::default()
    }
}

/// Validates and checks compatibility of a `PeerHello` response, returning `Ok(None)`
/// if the remote peer is an older build that does not recognize `PeerHello`.
pub fn parse_peer_hello_response(
    mut response: WireSyncResponse,
) -> Result<Option<PeerCapabilities>, NetError> {
    if let Some(ref err_msg) = response.error
        && (err_msg.contains("unknown sync request kind")
            || err_msg.contains("unsupported sync request kind"))
    {
        return Ok(None);
    }

    response_error(response.error.take())?;
    validate_response_shape(
        &response,
        "peer-hello",
        AllowedResponseFields {
            peer_capabilities: true,
            ..AllowedResponseFields::empty()
        },
    )?;

    let raw = response.peer_capabilities.ok_or_else(|| {
        NetError::Protocol("peer-hello response omitted peer_capabilities".to_owned())
    })?;
    let caps = validate_peer_capabilities(&raw)?;
    caps.check_compatibility()?;
    Ok(Some(caps))
}
