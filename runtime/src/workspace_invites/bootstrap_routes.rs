use std::{collections::HashSet, net::IpAddr};

use chaft_core::WorkspaceState;
use chaft_types::{SupportedPeerEndpointHintRoute, supported_peer_endpoint_hint_route};

use super::*;

const MAX_INVITE_BOOTSTRAP_ROUTES: usize = 4;
pub(super) const MAX_PEER_SHAREABLE_ROUTES: usize = 8;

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
    claim: &WorkspaceInviteClaim,
) -> Vec<WorkspaceInviteBootstrapRoute> {
    recent_member_routes(
        state,
        &claim.payload.delivery_device_id,
        &claim.payload.device_id,
        &claim.payload.delivery_peer_endpoint,
        MAX_INVITE_BOOTSTRAP_ROUTES,
    )
}

pub(super) fn peer_shareable_invite_routes(
    state: &WorkspaceState,
    issuer: &DeviceId,
    issuer_endpoint: &str,
    expires_at_ms: i64,
) -> Vec<WorkspaceInviteBootstrapRoute> {
    let mut routes = recent_member_routes(
        state,
        &issuer.0,
        "",
        issuer_endpoint,
        MAX_PEER_SHAREABLE_ROUTES - 1,
    );
    // The short announcement TTL determines whether an endpoint may be
    // selected now. A signed invite may retry the selected address for its
    // own lifetime. Device authentication is still required after connecting.
    for route in &mut routes {
        route.expires_at_ms = expires_at_ms;
    }
    if !issuer_endpoint.is_empty() {
        routes.insert(
            0,
            WorkspaceInviteBootstrapRoute {
                device_id: issuer.0.clone(),
                endpoint: issuer_endpoint.to_owned(),
                expires_at_ms,
            },
        );
    }
    // Leave room for the signed creation event, the claim and its proofs.
    let mut bytes_left = 4096_usize;
    routes.retain(|route| {
        let Ok(encoded) = serde_json::to_vec(route) else {
            return false;
        };
        let Some(remaining) = bytes_left.checked_sub(encoded.len() + 1) else {
            return false;
        };
        bytes_left = remaining;
        true
    });
    routes
}

fn recent_member_routes(
    state: &WorkspaceState,
    issuer: &str,
    recipient: &str,
    primary_endpoint: &str,
    limit: usize,
) -> Vec<WorkspaceInviteBootstrapRoute> {
    let now = current_time_ms();
    let mut candidates = state
        .peer_endpoints
        .values()
        .filter(|peer| {
            !peer.is_backup_peer
                && peer.device_id.0 != issuer
                && peer.device_id.0 != recipient
                && peer.endpoint != primary_endpoint
                && peer.expires_at_ms.is_some_and(|expires| expires > now)
                && state
                    .members
                    .get(&peer.device_id)
                    .is_some_and(|member| peer_sharing::eligible_responder_role(member.role))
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
        .take(limit)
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

pub(super) fn usable_bootstrap_endpoint(endpoint: &str) -> bool {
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
