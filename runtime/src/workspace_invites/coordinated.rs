use std::{io::Read, time::Duration};

use chaft_identity::{
    verify_coordination_admission, verify_coordination_claim, verify_coordination_registration,
};
use chaft_types::{
    CoordinationAdmission, CoordinationClaim, CoordinationClaimFields, CoordinationPermit,
    CoordinationRegistration, CoordinationRegistrationFields, CoordinationRevocation,
    CoordinationRevocationFields,
};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde::de::DeserializeOwned;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::*;

const MAX_COORDINATION_RESULT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatedWorkspaceInvite {
    pub registration: CoordinationRegistration,
    pub peers: Vec<WorkspaceInviteBootstrapRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_event: Option<chaft_types::SignedEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatedWorkspaceClaim {
    pub registration: CoordinationRegistration,
    pub claim: CoordinationClaim,
    pub peers: Vec<WorkspaceInviteBootstrapRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_event: Option<chaft_types::SignedEvent>,
}

pub(super) fn expiry_ms(expires_at: &str) -> Result<u64, RuntimeError> {
    OffsetDateTime::parse(expires_at, &Rfc3339)
        .ok()
        .and_then(|time| u64::try_from(time.unix_timestamp_nanos() / 1_000_000).ok())
        .ok_or(RuntimeError::InvalidWorkspaceInviteClaim)
}

fn coordinator_url(value: &str) -> Result<Url, RuntimeError> {
    let url = Url::parse(value).map_err(|_| RuntimeError::InviteRedemptionUnavailable)?;
    let is_loopback = url.host_str().is_some_and(|host| {
        host.trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
    });
    if (url.scheme() != "https" && !(url.scheme() == "http" && is_loopback))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err(RuntimeError::InviteRedemptionUnavailable);
    }
    Ok(url)
}

fn request<T: Serialize + Sync, R: DeserializeOwned + Send>(
    service: &str,
    path: &str,
    data: &T,
) -> Result<R, RuntimeError> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| request_blocking(service, path, data))
            .join()
            .unwrap_or(Err(RuntimeError::InviteRedemptionUnavailable))
    })
}

fn request_blocking<T: Serialize, R: DeserializeOwned>(
    service: &str,
    path: &str,
    data: &T,
) -> Result<R, RuntimeError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let url = coordinator_url(service)?
        .join(path)
        .map_err(|_| RuntimeError::InviteRedemptionUnavailable)?;
    let result = Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(Policy::none())
        .build()
        .and_then(|client| client.post(url).json(data).send())
        .map_err(|_| RuntimeError::InviteRedemptionUnavailable)?;
    if !result.status().is_success() {
        let status = result.status().as_u16();
        return Err(if status >= 500 {
            RuntimeError::InviteRedemptionUnavailable
        } else {
            RuntimeError::InviteRedemptionRejected { status }
        });
    }
    let mut bytes = Vec::new();
    result
        .take((MAX_COORDINATION_RESULT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| RuntimeError::InviteRedemptionUnavailable)?;
    if bytes.len() > MAX_COORDINATION_RESULT_BYTES {
        return Err(RuntimeError::InviteRedemptionUnavailable);
    }
    serde_json::from_slice(&bytes).map_err(|_| RuntimeError::InviteRedemptionUnavailable)
}

fn configured_coordinator() -> Result<Option<(String, String)>, RuntimeError> {
    let url = std::env::var("CHAFT_INVITE_REDEMPTION_URL").ok();
    let key = std::env::var("CHAFT_INVITE_REDEMPTION_PUBLIC_KEY").ok();
    match (url, key) {
        (None, None) => Ok(None),
        (Some(url), Some(key)) if decode_hex_32(&key).is_ok() => {
            Ok(Some((coordinator_url(&url)?.to_string(), key)))
        }
        _ => Err(RuntimeError::InviteRedemptionUnavailable),
    }
}

pub(super) fn coordinated_marker(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn bind_claim_fields(
    payload: &WorkspaceInviteClaimPayload,
) -> Result<CoordinationClaimFields, RuntimeError> {
    Ok(CoordinationClaimFields {
        workspace_id: payload.workspace_id.clone(),
        invite_id: payload.invite_id.clone(),
        request_id: payload.request_id.clone(),
        claimant_device_id: payload.device_id.clone(),
        claimant_public_key: payload.device_public_key.clone(),
        response_public_key: payload.response_encryption_public_key.clone(),
        request_digest: blake3::hash(&serde_json::to_vec(payload)?)
            .to_hex()
            .to_string(),
    })
}

impl LocalRuntime {
    pub(super) fn register_coordinated_invite(
        &self,
        fields: CoordinationRegistrationFields,
        peers: Vec<WorkspaceInviteBootstrapRoute>,
    ) -> Result<CoordinatedWorkspaceInvite, RuntimeError> {
        let issuer_signature = encode_hex(&self.identity.sign_bytes(&fields.signing_bytes()?));
        let registration = CoordinationRegistration {
            fields,
            issuer_signature,
        };
        if !verify_coordination_registration(&registration) {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let _: serde_json::Value = request(
            &registration.fields.coordinator_url,
            "v1/register",
            &registration,
        )?;
        Ok(CoordinatedWorkspaceInvite {
            registration,
            peers,
            creation_event: None,
        })
    }

    pub(super) fn configured_invite_coordinator(
        &self,
    ) -> Result<Option<(String, String)>, RuntimeError> {
        configured_coordinator()
    }

    pub(crate) fn revoke_coordinated_invite(
        &self,
        workspace_id: &WorkspaceId,
        invite_id: &str,
        issuer_device_id: &DeviceId,
        coordinator_key: &str,
    ) -> Result<(), RuntimeError> {
        if !coordinated_marker(coordinator_key) {
            return Ok(());
        }
        if self.identity.device_id() != issuer_device_id {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let Some((coordinator_url, configured_key)) = configured_coordinator()? else {
            return Err(RuntimeError::InviteRedemptionUnavailable);
        };
        if configured_key != coordinator_key {
            return Err(RuntimeError::InviteRedemptionUnavailable);
        }
        let fields = CoordinationRevocationFields {
            workspace_id: workspace_id.0.clone(),
            invite_id: invite_id.to_owned(),
            issuer_device_id: issuer_device_id.0.clone(),
        };
        let issuer_signature = encode_hex(&self.identity.sign_bytes(&fields.signing_bytes()?));
        let _: serde_json::Value = request(
            &coordinator_url,
            "v1/revoke",
            &CoordinationRevocation {
                fields,
                issuer_signature,
            },
        )?;
        Ok(())
    }

    pub(super) fn install_coordinated_invite_event(
        &self,
        claim: &WorkspaceInviteClaim,
        submitted: &CoordinatedWorkspaceClaim,
    ) -> Result<(), RuntimeError> {
        let registered = &submitted.registration.fields;
        if !verify_coordination_registration(&submitted.registration)
            || !verify_coordination_claim(&submitted.registration, &submitted.claim)
            || bind_claim_fields(&claim.payload)? != submitted.claim.fields
            || configured_coordinator()?.as_ref()
                != Some(&(
                    registered.coordinator_url.clone(),
                    registered.coordinator_public_key.clone(),
                ))
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let workspace_id = WorkspaceId(registered.workspace_id.clone());
        let expected_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let context = self.workspace_write_context(&workspace_id)?;
        if context.state.invites.contains_key(&registered.invite_id) {
            return Ok(());
        }
        let event = submitted.creation_event.as_ref().ok_or_else(|| {
            RuntimeError::WorkspaceInviteNotFound {
                invite_id: registered.invite_id.clone(),
            }
        })?;
        let EventBody::WorkspaceInviteCapabilityCreated {
            invite_id,
            role,
            expires_at,
            capability_public_key,
            sync_expectation,
            max_claims,
            ..
        } = &event.event.body
        else {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        };
        if event.event.workspace_id != workspace_id
            || event.event.author_device_id.0 != registered.issuer_device_id
            || invite_id != &registered.invite_id
            || *role != WorkspaceRole::Member
            || expiry_ms(expires_at)? != registered.expires_at_ms
            || capability_public_key != &registered.capability_public_key
            || sync_expectation != &registered.coordinator_public_key
            || effective_workspace_invite_max_claims(*max_claims) != registered.max_claims
            || event.event.parents.iter().any(|parent| {
                !context
                    .events
                    .iter()
                    .any(|applied| &applied.event_id == parent)
            })
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        chaft_identity::verify_self_contained_event(event)?;
        authorize_event_with_history(&context.events, event)?;
        self.store
            .append_events_atomically_if_workspace_history_matches(
                &workspace_id.0,
                &expected_event_ids,
                std::slice::from_ref(event),
            )?;
        Ok(())
    }

    pub(super) fn redeem_coordinated_invite(
        &self,
        claim: &WorkspaceInviteClaim,
        submitted: &CoordinatedWorkspaceClaim,
    ) -> Result<ClaimedWorkspaceInvite, RuntimeError> {
        if !verify_coordination_registration(&submitted.registration)
            || !verify_coordination_claim(&submitted.registration, &submitted.claim)
            || submitted.claim.fields != bind_claim_fields(&claim.payload)?
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let registered = &submitted.registration.fields;
        // Only a locally configured service can receive peer claims. An invite
        // file or inbound peer request cannot instruct a host to dial a new URL.
        if configured_coordinator()?.as_ref()
            != Some(&(
                registered.coordinator_url.clone(),
                registered.coordinator_public_key.clone(),
            ))
        {
            return Err(RuntimeError::InviteRedemptionUnavailable);
        }
        let workspace_id = WorkspaceId(claim.payload.workspace_id.clone());
        let expected_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let context = self.workspace_write_context(&workspace_id)?;
        if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_event_ids {
            return Err(StoreError::WorkspaceHistoryChanged.into());
        }
        let invite = context
            .state
            .invites
            .get(&claim.payload.invite_id)
            .ok_or_else(|| RuntimeError::WorkspaceInviteNotFound {
                invite_id: claim.payload.invite_id.clone(),
            })?;
        let invitee = DeviceId(claim.payload.device_id.clone());
        if invite.created_by_device_id.0 != registered.issuer_device_id
            || invite.capability_public_key != registered.capability_public_key
            || invite.role != WorkspaceRole::Member
            || invite.max_claims != registered.max_claims
            || expiry_ms(&invite.expires_at)? != registered.expires_at_ms
            || invite.sync_expectation != registered.coordinator_public_key
            || !context
                .state
                .members
                .get(self.identity.device_id())
                .is_some_and(|member| {
                    matches!(
                        member.role,
                        WorkspaceRole::Owner | WorkspaceRole::Admin | WorkspaceRole::Member
                    )
                })
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        if invite.status == WorkspaceInviteStatus::Revoked {
            return Err(RuntimeError::WorkspaceInviteNotClaimable {
                invite_id: invite.invite_id.clone(),
            });
        }
        validate_workspace_invite_claim_record_fields(claim, &invitee)?;
        let existing = context.events.iter().find(|event| matches!(
            &event.event.body,
            EventBody::WorkspaceInviteRedeemed { invite_id, request_id, invitee_device_id, .. }
                if invite_id == &claim.payload.invite_id && request_id == &claim.payload.request_id
                    && invitee_device_id == &invitee
        ));
        let active_membership = context.state.members.get(&invitee);
        let exact_active_retry = existing.is_some_and(|event| {
            if !active_membership.is_some_and(|member| member.membership_event_id == event.event_id)
            {
                return false;
            }
            let EventBody::WorkspaceInviteRedeemed { proof_json, .. } = &event.event.body else {
                return false;
            };
            serde_json::from_str::<CoordinationAdmission>(proof_json).is_ok_and(|admission| {
                admission.registration == submitted.registration
                    && admission.claim == submitted.claim
                    && verify_coordination_admission(&admission)
            })
        });
        if (existing.is_some() && !exact_active_retry)
            || (existing.is_none()
                && (active_membership.is_some()
                    || context.events.iter().any(|event| {
                        matches!(&event.event.body, EventBody::MemberRemoved { removed_device_id }
                    if removed_device_id == &invitee)
                    })))
        {
            return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                invite_id: invite.invite_id.clone(),
            });
        }
        let workspace_key = self.export_workspace_key(workspace_id.clone())?;
        let permit: CoordinationPermit =
            request(&registered.coordinator_url, "v1/redeem", &submitted.claim)?;
        let admission = CoordinationAdmission {
            registration: submitted.registration.clone(),
            claim: submitted.claim.clone(),
            permit,
        };
        if !verify_coordination_admission(&admission) {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let response = self.seal_workspace_invite_response(
            claim,
            invite.role,
            &invite.expires_at,
            workspace_key,
            Some(admission.clone()),
        )?;
        let member_event_id = if let Some(event) = existing {
            if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_event_ids {
                return Err(StoreError::WorkspaceHistoryChanged.into());
            }
            event.event_id.0.clone()
        } else {
            let mut event = SignableEvent::new(
                workspace_id.clone(),
                None,
                self.identity.device_id().clone(),
                EventBody::WorkspaceInviteRedeemed {
                    invite_id: claim.payload.invite_id.clone(),
                    request_id: claim.payload.request_id.clone(),
                    invitee_device_id: invitee.clone(),
                    proof_json: serde_json::to_string(&admission)?,
                },
            );
            event.parents = context.head_event_ids;
            let event = self.identity.sign_event(event);
            authorize_event_with_history(&context.events, &event)?;
            self.store
                .append_events_atomically_if_workspace_history_matches(
                    &workspace_id.0,
                    &expected_event_ids,
                    std::slice::from_ref(&event),
                )?;
            event.event_id.0
        };
        let _ = self.auto_add_openmls_workspace_member_if_ready(&workspace_id, &invitee);
        let response = self.workspace_invite_response_receipt_or_store(
            claim,
            invite.role,
            &invite.expires_at,
            Some(response),
        )?;
        Ok(ClaimedWorkspaceInvite {
            workspace_id: workspace_id.0,
            invite_id: claim.payload.invite_id.clone(),
            request_id: claim.payload.request_id.clone(),
            invitee_device_id: invitee.0,
            role: invite.role,
            claim_event_id: member_event_id.clone(),
            member_event_id,
            response,
        })
    }
}
