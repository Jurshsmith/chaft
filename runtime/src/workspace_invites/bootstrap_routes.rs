use std::{collections::HashSet, net::IpAddr};

use chaft_core::WorkspaceState;
use chaft_types::{SupportedPeerEndpointHintRoute, supported_peer_endpoint_hint_route};

use super::*;

const MAX_INVITE_BOOTSTRAP_ROUTES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteBootstrapRoute {
    pub device_id: String,
    pub endpoint: String,
    pub expires_at_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InviteWorkspaceKeyGrant<'a> {
    #[serde(flatten)]
    pub workspace_key: &'a WorkspaceKeyExport,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bootstrap_routes: Vec<WorkspaceInviteBootstrapRoute>,
}

// Deserialize only the optional metadata here. The key is read separately
// with WorkspaceKeyExport's zeroizing key-byte deserializer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InviteBootstrapRoutes {
    #[serde(default)]
    pub bootstrap_routes: Vec<WorkspaceInviteBootstrapRoute>,
}

pub(super) fn invite_bootstrap_routes(
    state: &WorkspaceState,
    issuing_device: &str,
    recipient_device: &str,
    primary_endpoint: &str,
) -> Vec<WorkspaceInviteBootstrapRoute> {
    let now = current_time_ms();
    let mut candidates = state
        .peer_endpoints
        .values()
        .filter(|peer| {
            !peer.is_backup_peer
                && peer.device_id.0 != issuing_device
                && peer.device_id.0 != recipient_device
                && peer.endpoint != primary_endpoint
                && peer.expires_at_ms.is_some_and(|expires| expires > now)
                && state.members.contains_key(&peer.device_id)
                && usable_bootstrap_endpoint(&peer.endpoint)
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable_by(|left, right| {
        right
            .physical_ms
            .cmp(&left.physical_ms)
            .then_with(|| left.device_id.0.cmp(&right.device_id.0))
            .then_with(|| left.endpoint_id.cmp(&right.endpoint_id))
    });

    let mut devices = HashSet::new();
    let mut endpoints = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|peer| {
            let expires_at_ms = peer.expires_at_ms?;
            if devices.contains(&peer.device_id) || !endpoints.insert(&peer.endpoint) {
                return None;
            }
            devices.insert(&peer.device_id);
            Some(WorkspaceInviteBootstrapRoute {
                device_id: peer.device_id.0.clone(),
                endpoint: peer.endpoint.clone(),
                expires_at_ms,
            })
        })
        .take(MAX_INVITE_BOOTSTRAP_ROUTES)
        .collect()
}

impl InviteBootstrapRoutes {
    pub(super) fn usable_for_response(
        mut self,
        response: &WorkspaceInviteResponse,
    ) -> Vec<WorkspaceInviteBootstrapRoute> {
        let now = current_time_ms();
        self.bootstrap_routes.retain(|route| {
            route.expires_at_ms > now
                && route.device_id != response.payload.responder_device_id
                && route.device_id != response.payload.invitee_device_id
                && route.endpoint != response.payload.peer_endpoint
                && validate_safe_invite_response_identifier(&route.device_id, DEVICE_ID_MAX_BYTES)
                    .is_ok()
                && usable_bootstrap_endpoint(&route.endpoint)
        });
        self.bootstrap_routes.truncate(MAX_INVITE_BOOTSTRAP_ROUTES);
        self.bootstrap_routes
    }
}

fn current_time_ms() -> i64 {
    i64::try_from(crate::now_unix_ms()).unwrap_or(i64::MAX)
}

fn usable_bootstrap_endpoint(endpoint: &str) -> bool {
    if endpoint.trim() != endpoint || validate_peer_endpoint_input(endpoint).is_err() {
        return false;
    }
    if supported_peer_endpoint_hint_route(endpoint)
        != Some(SupportedPeerEndpointHintRoute::DirectTcp)
    {
        return true;
    }

    let address = endpoint
        .strip_prefix("direct+tcp://")
        .or_else(|| endpoint.strip_prefix("tcp://"))
        .unwrap_or(endpoint);
    let Some((host, _)) = address.rsplit_once(':') else {
        return false;
    };
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    !host.eq_ignore_ascii_case("localhost")
        && !host.parse::<IpAddr>().is_ok_and(|ip| {
            let ip = ip.to_canonical();
            ip.is_loopback() || ip.is_unspecified() || ip.is_multicast()
        })
}
