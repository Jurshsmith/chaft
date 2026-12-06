use std::net::{Ipv6Addr, SocketAddr};

use serde::{Deserialize, Serialize};

use crate::ids::{IROH_ENDPOINT_ID_BASE32_BYTES, IROH_ENDPOINT_ID_HEX_BYTES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportedPeerEndpointHintRoute {
    DirectTcp,
    NativeIrohDirect,
    NativeIrohRelay,
    NativeIrohDiscovery,
}

impl SupportedPeerEndpointHintRoute {
    pub fn primary_transport_label(self) -> &'static str {
        match self {
            Self::DirectTcp => "direct-tcp",
            Self::NativeIrohDirect => "iroh-direct",
            Self::NativeIrohRelay => "iroh-relay",
            Self::NativeIrohDiscovery => "iroh-discovery",
        }
    }

    pub fn allows_transport_label(self, transport: &str) -> bool {
        let transport = transport.trim();
        match self {
            Self::DirectTcp => transport == "direct-tcp",
            Self::NativeIrohDirect => matches!(transport, "iroh" | "iroh-direct"),
            Self::NativeIrohRelay => matches!(transport, "iroh" | "iroh-relay"),
            Self::NativeIrohDiscovery => matches!(transport, "iroh" | "iroh-discovery"),
        }
    }
}

pub fn supported_peer_endpoint_hint_route(
    endpoint: &str,
) -> Option<SupportedPeerEndpointHintRoute> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return None;
    }

    if let Some(address) = endpoint.strip_prefix("direct+tcp://") {
        return supported_direct_tcp_hint_route(address);
    }
    if let Some(address) = endpoint.strip_prefix("tcp://") {
        return supported_direct_tcp_hint_route(address);
    }
    if endpoint.starts_with("iroh://") {
        return supported_native_iroh_hint_route(endpoint);
    }
    if endpoint.contains("://") {
        return None;
    }

    supported_direct_tcp_hint_route(endpoint)
}

pub fn peer_endpoint_hint_is_supported(endpoint: &str) -> bool {
    supported_peer_endpoint_hint_route(endpoint).is_some()
}

pub fn peer_endpoint_hint_transport_is_consistent(endpoint: &str, transport: &str) -> bool {
    supported_peer_endpoint_hint_route(endpoint)
        .is_some_and(|route| route.allows_transport_label(transport))
}

fn supported_direct_tcp_hint_route(address: &str) -> Option<SupportedPeerEndpointHintRoute> {
    if !direct_tcp_peer_endpoint_address_is_valid(address) {
        return None;
    }
    Some(SupportedPeerEndpointHintRoute::DirectTcp)
}

pub fn direct_tcp_peer_endpoint_address_is_valid(address: &str) -> bool {
    direct_tcp_address_is_valid(address, false)
}

pub fn direct_tcp_peer_listen_address_is_valid(address: &str) -> bool {
    direct_tcp_address_is_valid(address, true)
}

fn direct_tcp_address_is_valid(address: &str, allow_zero_port: bool) -> bool {
    let address = address.trim();
    if address.is_empty() || address.bytes().any(|byte| byte.is_ascii_whitespace()) {
        return false;
    }

    let (host, port, bracketed_ipv6) = if let Some(rest) = address.strip_prefix('[') {
        let Some((host, after_host)) = rest.split_once("]:") else {
            return false;
        };
        (host, after_host, true)
    } else {
        let Some((host, port)) = address.rsplit_once(':') else {
            return false;
        };
        if host.contains(':') {
            return false;
        }
        (host, port, false)
    };

    let host_is_valid = if bracketed_ipv6 {
        host.parse::<Ipv6Addr>().is_ok()
    } else {
        direct_tcp_host_is_valid(host)
    };
    host_is_valid && valid_tcp_port(port, allow_zero_port)
}

fn direct_tcp_host_is_valid(host: &str) -> bool {
    !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

fn valid_tcp_port(port: &str, allow_zero_port: bool) -> bool {
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port
            .parse::<u16>()
            .is_ok_and(|port| allow_zero_port || port > 0)
}

fn supported_native_iroh_hint_route(endpoint: &str) -> Option<SupportedPeerEndpointHintRoute> {
    let endpoint = endpoint.strip_prefix("iroh://")?;
    let (endpoint_id, query_and_fragment) = endpoint
        .split_once('?')
        .map(|(endpoint_id, query)| (endpoint_id, Some(query)))
        .unwrap_or((endpoint, None));
    if !native_iroh_endpoint_id_syntax_is_valid(endpoint_id) {
        return None;
    }

    let Some(query_and_fragment) = query_and_fragment else {
        return Some(SupportedPeerEndpointHintRoute::NativeIrohDiscovery);
    };

    let query = query_and_fragment
        .split_once('#')
        .map(|(query, _fragment)| query)
        .unwrap_or(query_and_fragment);
    let mut has_direct_addr = false;
    let mut has_relay = false;
    let mut has_reserved = false;
    let mut reserved_ext_count = 0usize;
    for parameter in query.split('&') {
        let (key, value) = parameter
            .split_once('=')
            .map(|(key, value)| (key.trim(), value.trim()))
            .unwrap_or((parameter.trim(), ""));
        match key {
            "addr" if native_iroh_direct_addr_is_valid(value) => {
                has_direct_addr = true;
            }
            "addr" => return None,
            "relay" if native_iroh_relay_url_is_valid(value) => {
                has_relay = true;
            }
            "relay" => return None,
            other => match validate_reserved_native_iroh_query_param(
                other,
                value,
                &mut reserved_ext_count,
            ) {
                Some(Ok(())) => {
                    has_reserved = true;
                }
                Some(Err(_)) | None => return None,
            },
        }
    }

    if has_relay {
        Some(SupportedPeerEndpointHintRoute::NativeIrohRelay)
    } else if has_direct_addr {
        Some(SupportedPeerEndpointHintRoute::NativeIrohDirect)
    } else {
        has_reserved.then_some(SupportedPeerEndpointHintRoute::NativeIrohDiscovery)
    }
}

pub fn validate_reserved_native_iroh_query_param(
    key: &str,
    value: &str,
    ext_count: &mut usize,
) -> Option<Result<(), &'static str>> {
    match key {
        "v" => {
            let valid = !value.is_empty()
                && !value.starts_with('0')
                && value.bytes().all(|byte| byte.is_ascii_digit())
                && value
                    .parse::<u16>()
                    .is_ok_and(|version| (1..=9999).contains(&version));
            Some(if valid {
                Ok(())
            } else {
                Err("invalid native iroh version query value")
            })
        }
        "alpn" => {
            let valid = (1..=64).contains(&value.len())
                && value.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'.' | b'_' | b'-')
                });
            Some(if valid {
                Ok(())
            } else {
                Err("invalid native iroh ALPN query value")
            })
        }
        other if other.starts_with("x-") => {
            *ext_count = ext_count.saturating_add(1);
            let key_valid = (3..=32).contains(&other.len())
                && other.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'.' | b'_' | b'-')
                });
            let value_valid = (1..=128).contains(&value.len())
                && value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
                });
            Some(if *ext_count <= 8 && key_valid && value_valid {
                Ok(())
            } else {
                Err("invalid native iroh extension query parameter")
            })
        }
        _ => None,
    }
}

fn native_iroh_relay_url_is_valid(value: &str) -> bool {
    let Some(authority_and_path) = value.strip_prefix("https://") else {
        return false;
    };
    let authority = authority_and_path.split('/').next().unwrap_or_default();
    !authority.is_empty()
        && !authority.contains('@')
        && !value.bytes().any(|byte| byte.is_ascii_whitespace())
}

fn native_iroh_direct_addr_is_valid(address: &str) -> bool {
    address
        .parse::<SocketAddr>()
        .is_ok_and(|address| address.port() > 0)
}

fn native_iroh_endpoint_id_syntax_is_valid(endpoint_id: &str) -> bool {
    if endpoint_id.len() == IROH_ENDPOINT_ID_HEX_BYTES {
        return endpoint_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'));
    }
    endpoint_id.len() == IROH_ENDPOINT_ID_BASE32_BYTES
        && endpoint_id
            .bytes()
            .all(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'2'..=b'7'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplicaStorageClass {
    EphemeralPeer,
    MetadataIndex,
    PartialHistory,
    FullHistory,
    FullHistoryWithBlobs,
}

impl ReplicaStorageClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EphemeralPeer => "ephemeral_peer",
            Self::MetadataIndex => "metadata_index",
            Self::PartialHistory => "partial_history",
            Self::FullHistory => "full_history",
            Self::FullHistoryWithBlobs => "full_history_with_blobs",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "ephemeral_peer" => Some(Self::EphemeralPeer),
            "metadata_index" => Some(Self::MetadataIndex),
            "partial_history" => Some(Self::PartialHistory),
            "full_history" => Some(Self::FullHistory),
            "full_history_with_blobs" => Some(Self::FullHistoryWithBlobs),
            _ => None,
        }
    }

    pub fn supported_wire_values() -> &'static [&'static str] {
        &[
            "ephemeral_peer",
            "metadata_index",
            "partial_history",
            "full_history",
            "full_history_with_blobs",
        ]
    }
}
