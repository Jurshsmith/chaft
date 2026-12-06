use chaft_identity::{verify_peer_invite_claim, verify_self_contained_event};
use chaft_types::{PeerInviteClaim, PeerInviteClaimFields, SignedEvent};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::*;

pub(super) const MODE: &str = "peer_shareable";
pub(super) const MAX_ARTIFACT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerSharing {
    pub routes: Vec<WorkspaceInviteBootstrapRoute>,
    pub creation_event: SignedEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerSharingClaim {
    pub routes: Vec<WorkspaceInviteBootstrapRoute>,
    pub creation_event: SignedEvent,
    pub proof: PeerInviteClaim,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PeerSharingReceipt {
    pub responders: Vec<String>,
    pub proof: PeerInviteClaim,
    pub expires_at: String,
}

pub(super) fn eligible_responder_role(role: WorkspaceRole) -> bool {
    matches!(
        role,
        WorkspaceRole::Owner | WorkspaceRole::Admin | WorkspaceRole::Member
    )
}

pub(super) fn uses_openmls(context: &WorkspaceWriteContext) -> bool {
    context.events.iter().any(|event| {
        matches!(
            event.event.body,
            EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
                | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
                | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        )
    })
}

fn expiry_ms(expires_at: &str) -> Result<i64, RuntimeError> {
    let expires = OffsetDateTime::parse(expires_at, &Rfc3339)
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
    i64::try_from(expires.unix_timestamp_nanos().div_euclid(1_000_000))
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)
}

pub(super) fn future_expiry(expires_at: &str) -> Result<i64, RuntimeError> {
    let expires = expiry_ms(expires_at)?;
    if expires <= i64::try_from(crate::now_unix_ms()).unwrap_or(i64::MAX) {
        return Err(RuntimeError::InvalidWorkspaceInviteClaim);
    }
    Ok(expires)
}

pub(super) fn claim_fields(
    payload: &WorkspaceInviteClaimPayload,
    bytes: &[u8],
) -> PeerInviteClaimFields {
    PeerInviteClaimFields {
        workspace_id: payload.workspace_id.clone(),
        invite_id: payload.invite_id.clone(),
        request_id: payload.request_id.clone(),
        claimant_device_id: payload.device_id.clone(),
        claimant_public_key: payload.device_public_key.clone(),
        response_public_key: payload.response_encryption_public_key.clone(),
        request_digest: blake3::hash(bytes).to_hex().to_string(),
    }
}

pub(super) fn validate_artifact_sharing(
    artifact: &WorkspaceInviteArtifact,
) -> Result<(), RuntimeError> {
    let Some(sharing) = &artifact.peer_sharing else {
        return if artifact.sync_expectation == MODE {
            Err(RuntimeError::InvalidWorkspaceInviteClaim)
        } else {
            Ok(())
        };
    };
    let event = &sharing.creation_event;
    let EventBody::WorkspacePeerInviteCreated {
        invite_id,
        display_name,
        expires_at,
        capability_public_key,
    } = &event.event.body
    else {
        return Err(RuntimeError::InvalidWorkspaceInviteClaim);
    };
    if artifact.sync_expectation != MODE
        || artifact.role != WorkspaceRole::Member
        || artifact.max_claims.is_some()
        || event.event.channel_id.is_some()
        || event.event.workspace_id.0 != artifact.workspace_id
        || event.event.author_device_id.0 != artifact.inviter_device_id
        || invite_id != &artifact.invite_id
        || display_name != &artifact.display_name
        || expires_at != &artifact.expires_at
        || capability_public_key != &artifact.capability_public_key
        || event.author_public_key
            != decode_hex(&artifact.inviter_public_key)
                .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?
    {
        return Err(RuntimeError::InvalidWorkspaceInviteClaim);
    }
    validate_routes(
        &sharing.routes,
        &artifact.inviter_device_id,
        expiry_ms(expires_at)?,
    )?;
    verify_self_contained_event(event)?;
    Ok(())
}

fn validate_routes(
    routes: &[WorkspaceInviteBootstrapRoute],
    issuer: &str,
    expiry: i64,
) -> Result<(), RuntimeError> {
    if routes.len() > bootstrap_routes::MAX_PEER_SHAREABLE_ROUTES {
        return Err(RuntimeError::InvalidWorkspaceInviteClaim);
    }
    for route in routes {
        validate_safe_invite_claim_identifier(&route.device_id, DEVICE_ID_MAX_BYTES)?;
        validate_peer_endpoint_input(&route.endpoint)?;
        if route.expires_at_ms != expiry
            || (route.device_id != issuer
                && !bootstrap_routes::usable_bootstrap_endpoint(&route.endpoint))
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
    }
    Ok(())
}

impl LocalRuntime {
    pub(super) fn redeem_peer_invite(
        &self,
        claim: &WorkspaceInviteClaim,
        sharing: &PeerSharingClaim,
    ) -> Result<ClaimedWorkspaceInvite, RuntimeError> {
        let payload = &claim.payload;
        let creation = &sharing.creation_event;
        let EventBody::WorkspacePeerInviteCreated {
            invite_id,
            expires_at,
            capability_public_key,
            ..
        } = &creation.event.body
        else {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        };
        let workspace_id = WorkspaceId(payload.workspace_id.clone());
        let invitee = DeviceId(payload.device_id.clone());
        validate_workspace_id_reference(&workspace_id)?;
        validate_safe_invite_claim_identifier(
            &payload.request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        validate_safe_invite_claim_identifier(invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
        validate_workspace_invite_claim_record_fields(claim, &invitee)?;
        if payload.kind != WORKSPACE_INVITE_CLAIM_KIND
            || payload.schema_version != WORKSPACE_INVITE_CLAIM_SCHEMA_VERSION
            || creation.event.workspace_id != workspace_id
            || creation.event.channel_id.is_some()
            || payload.delivery_device_id != creation.event.author_device_id.0
            || invite_id != &payload.invite_id
            || payload.source_type != "invite_claim"
            || payload.source_invite_id != *invite_id
            || payload.source_approval_policy != "preapproved"
            || sharing.proof.fields != claim_fields(payload, &serde_json::to_vec(payload)?)
            || !verify_peer_invite_claim(capability_public_key, &sharing.proof)
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        validate_routes(
            &sharing.routes,
            &payload.delivery_device_id,
            expiry_ms(expires_at)?,
        )?;
        verify_self_contained_event(creation)?;

        let expected_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let context = self.workspace_write_context(&workspace_id)?;
        if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_ids {
            return Err(StoreError::WorkspaceHistoryChanged.into());
        }
        if uses_openmls(&context)
            || self
                .local_openmls_workspace_group_id(&workspace_id)?
                .is_some()
        {
            return Err(RuntimeError::WorkspacePeerInviteUnsupported);
        }
        if !context
            .state
            .members
            .get(self.identity.device_id())
            .is_some_and(|member| eligible_responder_role(member.role))
            || (payload.delivery_device_id != self.identity.device_id().0
                && !sharing
                    .routes
                    .iter()
                    .any(|route| route.device_id == self.identity.device_id().0))
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let mut history = context.events;
        let mut append = Vec::new();
        let revoked = if let Some(invite) = context.state.invites.get(invite_id) {
            if !invite.peer_delegated || !history.iter().any(|event| event == creation) {
                return Err(RuntimeError::InvalidWorkspaceInviteClaim);
            }
            invite.status == WorkspaceInviteStatus::Revoked
        } else {
            authorize_event_with_history(&history, creation)?;
            history.push(creation.clone());
            append.push(creation.clone());
            false
        };
        let existing = context.state.members.get(&invitee).and_then(|membership| {
            history
                .iter()
                .find(|event| event.event_id == membership.membership_event_id)
        });
        let existing_id = existing.and_then(|event| {
            exact_redemption(event, invite_id, &invitee, &sharing.proof)
                .then(|| event.event_id.0.clone())
        });
        if existing_id.is_none() && (context.state.members.contains_key(&invitee) || history.iter().any(|event| {
            matches!(&event.event.body, EventBody::MemberRemoved { removed_device_id } if removed_device_id == &invitee)
        })) {
            return Err(RuntimeError::WorkspaceInviteAlreadyClaimed { invite_id: invite_id.clone() });
        }
        // An exact retry only delivers the key for an active grant already
        // committed in history. Revoking the link blocks new memberships.
        if existing_id.is_none() && revoked {
            return Err(RuntimeError::WorkspaceInviteNotClaimable {
                invite_id: invite_id.clone(),
            });
        }
        if existing_id.is_none() && invite_is_expired(expires_at)? {
            return Err(RuntimeError::WorkspaceInviteExpired {
                invite_id: invite_id.clone(),
            });
        }
        let workspace_key = self.export_workspace_key(workspace_id.clone())?;
        let response = self.seal_workspace_invite_response(
            claim,
            WorkspaceRole::Member,
            expires_at,
            workspace_key,
        )?;
        let member_event_id = if let Some(existing_id) = existing_id {
            if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_ids {
                return Err(StoreError::WorkspaceHistoryChanged.into());
            }
            existing_id
        } else {
            let mut admission = SignableEvent::new(
                workspace_id.clone(),
                None,
                self.identity.device_id().clone(),
                EventBody::WorkspacePeerInviteRedeemed {
                    invite_id: invite_id.clone(),
                    request_id: payload.request_id.clone(),
                    invitee_device_id: invitee.clone(),
                    redeemed_at_ms: 0,
                    proof_json: serde_json::to_string(&sharing.proof)?,
                },
            );
            if let EventBody::WorkspacePeerInviteRedeemed { redeemed_at_ms, .. } =
                &mut admission.body
            {
                *redeemed_at_ms = u64::try_from(admission.timestamp.physical_ms)
                    .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
            }
            admission.parents = context.head_event_ids;
            if !admission.parents.contains(&creation.event_id) {
                admission.parents.push(creation.event_id.clone());
            }
            let admission = self.identity.sign_event(admission);
            authorize_event_with_history(&history, &admission)?;
            let member_event_id = admission.event_id.0.clone();
            append.push(admission);
            self.store
                .append_events_atomically_if_workspace_history_matches(
                    &workspace_id.0,
                    &expected_ids,
                    &append,
                )?;
            member_event_id
        };
        let response = self.workspace_invite_response_receipt_or_store(
            claim,
            WorkspaceRole::Member,
            expires_at,
            Some(response),
        )?;
        Ok(ClaimedWorkspaceInvite {
            workspace_id: workspace_id.0,
            invite_id: invite_id.clone(),
            request_id: payload.request_id.clone(),
            invitee_device_id: invitee.0,
            role: WorkspaceRole::Member,
            member_event_id: member_event_id.clone(),
            claim_event_id: member_event_id,
            response,
        })
    }

    pub(super) fn canonical_peer_invite_claim(
        &self,
        receipt: &WorkspaceInviteClaimReceipt,
        sharing: &PeerSharingReceipt,
        context: &WorkspaceWriteContext,
    ) -> Option<CanonicalWorkspaceInviteClaim> {
        let invite = context.state.invites.get(&receipt.invite_id)?;
        if !invite.peer_delegated
            || invite.created_by_device_id.0 != receipt.expected_responder_device_id
            || invite.capability_public_key != receipt.capability_public_key
            || receipt.display_name.trim().is_empty()
        {
            return None;
        }
        let membership = context.state.members.get(self.identity.device_id())?;
        let event = context
            .events
            .iter()
            .find(|event| event.event_id == membership.membership_event_id)?;
        if !receipt.accepts_responder(&event.event.author_device_id.0)
            || !exact_redemption(
                event,
                &receipt.invite_id,
                self.identity.device_id(),
                &sharing.proof,
            )
        {
            return None;
        }
        Some(CanonicalWorkspaceInviteClaim {
            display_name: receipt.display_name.clone(),
            member_event_id: event.event_id.0.clone(),
        })
    }
}

fn exact_redemption(
    event: &SignedEvent,
    invite_id: &str,
    invitee: &DeviceId,
    proof: &PeerInviteClaim,
) -> bool {
    matches!(&event.event.body, EventBody::WorkspacePeerInviteRedeemed {
        invite_id: seen_invite, request_id, invitee_device_id, proof_json, ..
    } if seen_invite == invite_id && request_id == &proof.fields.request_id && invitee_device_id == invitee
        && serde_json::from_str::<PeerInviteClaim>(proof_json).as_ref().is_ok_and(|seen| seen == proof))
}
