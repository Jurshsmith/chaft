use std::sync::Mutex;

use chaft_core::{WorkspaceInviteStatus, authorize_event_with_history};
use chaft_crypto::{SealedPayload, open_aes_256_gcm_siv_with_aad, seal_aes_256_gcm_siv};
use chaft_identity::{
    InvitationCapability, verify_detached_signature, verify_device_detached_signature,
};
use chaft_store::StoreError;
use chaft_types::{
    DEVICE_DISPLAY_NAME_MAX_BYTES, DEVICE_ID_MAX_BYTES, DeviceId, EventBody, SignableEvent,
    WORKSPACE_ID_MAX_BYTES, WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES,
    WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES, WORKSPACE_INVITE_ID_MAX_BYTES,
    WORKSPACE_INVITE_LABEL_MAX_BYTES, WORKSPACE_INVITE_MAX_CLAIMS,
    WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES, WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
    WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES, WorkspaceId, WorkspaceRole,
    effective_workspace_invite_max_claims,
};
use getrandom::SysRng;
use rand_core::UnwrapErr;
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};

use crate::{
    LocalRuntime, RuntimeError, WorkspaceKeyExport, WorkspaceWriteContext,
    runtime_validation::{
        validate_metadata_field_size, validate_peer_endpoint_input, validate_workspace_id_reference,
    },
};

mod bootstrap_routes;
pub use bootstrap_routes::WorkspaceInviteBootstrapRoute;
use bootstrap_routes::{InviteBootstrapRoutes, InviteWorkspaceKeyGrant, invite_bootstrap_routes};
mod coordinated;
use chaft_identity::verify_coordination_admission;
use chaft_types::{CoordinationAdmission, CoordinationClaim, CoordinationRegistrationFields};
pub use coordinated::{
    CoordinatedWorkspaceClaim, CoordinatedWorkspaceInvite, VerifiedWorkspaceInviteDenial,
    WorkspaceInviteDenial,
};
use coordinated::{bind_claim_fields, coordinated_marker, expiry_ms};
mod persistence;
use persistence::*;

pub const WORKSPACE_INVITE_ARTIFACT_KIND: &str = "chaft.workspace-invite.v2";
pub const WORKSPACE_INVITE_CLAIM_KIND: &str = "chaft.workspace-invite-claim.v1";
pub const WORKSPACE_INVITE_RESPONSE_KIND: &str = "chaft.workspace-invite-response.v1";
pub(crate) const WORKSPACE_INVITE_SCHEMA_VERSION: u32 = 2;
pub(crate) const WORKSPACE_INVITE_CLAIM_SCHEMA_VERSION: u32 = 1;
pub(crate) const WORKSPACE_INVITE_RESPONSE_SCHEMA_VERSION: u32 = 1;
pub(crate) const RESPONSE_KEY_CONTEXT: &str = "Chaft workspace invite response key v1";
pub(crate) const RESPONSE_IDENTITY_KEY_CONTEXT: &str =
    "Chaft workspace invite response identity key v1";
pub(crate) const CAPABILITY_SECRET_BYTES: usize = 32;
pub(crate) const INVITE_CLAIM_RECEIPT_MAX_BYTES: usize = 8 * 1024;
pub(crate) const INVITE_PROFILE_FINALIZATION_KIND: &str =
    "chaft.workspace-invite-profile-finalization.v1";
pub(crate) const INVITE_PROFILE_FINALIZATION_SCHEMA_VERSION: u32 = 1;
pub(crate) const INVITE_PROFILE_FINALIZATION_MAX_BYTES: usize = 8 * 1024;
pub(crate) const INVITE_RESPONSE_RECEIPT_KIND: &str = "chaft.workspace-invite-response-receipt.v1";
pub(crate) const INVITE_RESPONSE_RECEIPT_SCHEMA_VERSION: u32 = 1;
pub(crate) const INVITE_RESPONSE_RECEIPT_MAX_BYTES: usize = 64 * 1024;

pub(crate) static INVITE_RESPONSE_RECEIPT_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static INVITE_RESPONSE_IMPORT_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static INVITE_CLAIM_MUTATION_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static INVITE_PROFILE_FINALIZATION_LOCK: Mutex<()> = Mutex::new(());
pub(crate) const INVITE_CLAIM_HISTORY_RETRY_LIMIT: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteArtifact {
    pub kind: String,
    pub schema_version: u32,
    pub workspace_id: String,
    pub workspace_name: String,
    pub invite_id: String,
    /// Inviter-defined metadata. The historical Rust and signed-wire name is retained for
    /// compatibility; it must never be interpreted as the claimant's member display name.
    pub display_name: String,
    pub role: WorkspaceRole,
    pub expires_at: String,
    pub capability_secret: String,
    pub capability_public_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_claims: Option<u32>,
    pub inviter_device_id: String,
    pub inviter_display_name: String,
    pub inviter_public_key: String,
    pub inviter_signature: String,
    pub peer_endpoint: String,
    pub sync_expectation: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordination: Option<CoordinatedWorkspaceInvite>,
}

impl WorkspaceInviteArtifact {
    /// Returns the inviter-defined label using its unambiguous product meaning.
    pub fn invite_label(&self) -> &str {
        &self.display_name
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedWorkspaceInvite {
    pub workspace_id: String,
    pub invite_id: String,
    pub event_id: String,
    pub artifact: WorkspaceInviteArtifact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteClaimPayload {
    pub kind: String,
    pub schema_version: u32,
    pub request_id: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub invite_id: String,
    pub device_id: String,
    pub device_public_key: String,
    pub response_encryption_public_key: String,
    pub display_name: String,
    pub note: String,
    pub delivery_device_id: String,
    pub delivery_display_name: String,
    pub delivery_peer_endpoint: String,
    pub response_peer_endpoint: String,
    pub source_type: String,
    pub source_invite_id: String,
    pub source_display_name: String,
    pub source_approval_policy: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteClaim {
    #[serde(flatten)]
    pub payload: WorkspaceInviteClaimPayload,
    pub device_signature: String,
    pub capability_signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordination: Option<CoordinatedWorkspaceClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceInviteResponsePayload {
    kind: String,
    schema_version: u32,
    request_id: String,
    workspace_id: String,
    workspace_name: String,
    invite_id: String,
    invitee_device_id: String,
    role: WorkspaceRole,
    expires_at: String,
    responder_device_id: String,
    responder_public_key: String,
    sender_ephemeral_public_key: String,
    sealed_workspace_key: SealedPayload,
    peer_endpoint: String,
    created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    coordination: Option<CoordinationAdmission>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteResponse {
    #[serde(flatten)]
    payload: WorkspaceInviteResponsePayload,
    pub responder_signature: String,
}

impl WorkspaceInviteResponse {
    pub fn request_id(&self) -> &str {
        &self.payload.request_id
    }

    pub fn workspace_id(&self) -> &str {
        &self.payload.workspace_id
    }

    pub fn invitee_device_id(&self) -> &str {
        &self.payload.invitee_device_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimedWorkspaceInvite {
    pub workspace_id: String,
    pub invite_id: String,
    pub request_id: String,
    pub invitee_device_id: String,
    pub role: WorkspaceRole,
    pub member_event_id: String,
    pub claim_event_id: String,
    pub response: WorkspaceInviteResponse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum WorkspaceInviteClaimOutcome {
    Granted(Box<ClaimedWorkspaceInvite>),
    Denied { denial: Box<WorkspaceInviteDenial> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedWorkspaceInviteResponse {
    pub workspace_id: String,
    pub invite_id: String,
    pub request_id: String,
    pub importer_device_id: String,
    pub key_id: String,
    pub bootstrap_routes: Vec<WorkspaceInviteBootstrapRoute>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceInviteClaimReceipt {
    workspace_id: String,
    invite_id: String,
    request_id: String,
    expected_responder_device_id: String,
    capability_public_key: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    profile_pending: bool,
    #[serde(default)]
    profile_finalized: bool,
    #[serde(default)]
    profile_event_ids: Vec<String>,
    #[serde(default)]
    response_imported: bool,
    #[serde(default)]
    imported_response_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    coordination: Option<CoordinatedWorkspaceClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PendingWorkspaceInviteProfileFinalization {
    kind: String,
    schema_version: u32,
    workspace_id: String,
    invite_id: String,
    request_id: String,
}

#[derive(Debug)]
pub(crate) struct StoredWorkspaceInviteClaimReceipt {
    receipt: WorkspaceInviteClaimReceipt,
    path: std::path::PathBuf,
}

#[derive(Debug)]
pub(crate) struct CanonicalWorkspaceInviteClaim {
    display_name: String,
    member_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceInviteResponseReceipt {
    kind: String,
    schema_version: u32,
    response: WorkspaceInviteResponse,
    #[serde(default)]
    claim_digest: String,
}

impl LocalRuntime {
    pub fn create_workspace_invite(
        &self,
        workspace_id: WorkspaceId,
        invite_label: String,
        role: WorkspaceRole,
        expires_at: String,
        peer_endpoint: String,
        sync_expectation: String,
    ) -> Result<CreatedWorkspaceInvite, RuntimeError> {
        self.create_workspace_invite_with_max_claims(
            workspace_id,
            invite_label,
            role,
            1,
            expires_at,
            peer_endpoint,
            sync_expectation,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_workspace_invite_with_max_claims(
        &self,
        workspace_id: WorkspaceId,
        invite_label: String,
        role: WorkspaceRole,
        max_claims: u32,
        expires_at: String,
        peer_endpoint: String,
        sync_expectation: String,
    ) -> Result<CreatedWorkspaceInvite, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let max_claims = effective_workspace_invite_max_claims(Some(max_claims));
        if max_claims > WORKSPACE_INVITE_MAX_CLAIMS {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "workspace invite claims",
                actual_bytes: max_claims as usize,
                max_bytes: WORKSPACE_INVITE_MAX_CLAIMS as usize,
            });
        }
        let invite_label = invite_label.trim().to_owned();
        validate_metadata_field_size(
            "invite label",
            &invite_label,
            WORKSPACE_INVITE_LABEL_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "invite expiry",
            &expires_at,
            WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
        )?;
        if !peer_endpoint.is_empty() {
            validate_peer_endpoint_input(&peer_endpoint)?;
        }
        validate_metadata_field_size(
            "invite sync expectation",
            &sync_expectation,
            WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
        )?;

        let context = self.workspace_write_context(&workspace_id)?;
        let capability = InvitationCapability::generate();
        let capability_public_key = encode_hex(&capability.verifying_key_bytes());
        validate_metadata_field_size(
            "invite capability public key",
            &capability_public_key,
            WORKSPACE_INVITE_CAPABILITY_PUBLIC_KEY_MAX_BYTES,
        )?;
        let invite_id = generated_id("inv", capability.verifying_key_bytes().as_slice());
        validate_metadata_field_size("invite ID", &invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;

        let invite_through_teammates = sync_expectation == "coordinated_shareable";
        if invite_through_teammates && (role != WorkspaceRole::Member || expires_at.is_empty()) {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let bundled = std::env::var("CHAFT_BUNDLED_INVITE_REDEMPTION").as_deref() == Ok("1");
        let mut coordination =
            if role == WorkspaceRole::Member && (invite_through_teammates || !bundled) {
                self.configured_invite_coordinator()?
                    .map(|(coordinator_url, coordinator_public_key)| {
                        let peers = invite_bootstrap_routes(
                            &context.state,
                            self.identity.device_id().0.as_str(),
                            "",
                            &peer_endpoint,
                        );
                        self.register_coordinated_invite(
                            CoordinationRegistrationFields {
                                workspace_id: workspace_id.0.clone(),
                                invite_id: invite_id.clone(),
                                issuer_device_id: self.identity.device_id().0.clone(),
                                issuer_public_key: encode_hex(&self.identity.verifying_key_bytes()),
                                capability_public_key: capability_public_key.clone(),
                                max_claims,
                                expires_at_ms: expiry_ms(&expires_at)?,
                                coordinator_public_key,
                                coordinator_url,
                            },
                            peers,
                        )
                    })
                    .transpose()?
            } else {
                None
            };
        if invite_through_teammates && coordination.is_none() {
            return Err(RuntimeError::InviteRedemptionUnavailable);
        }
        let published_sync_expectation = coordination
            .as_ref()
            .map(|coordinated| {
                coordinated
                    .registration
                    .fields
                    .coordinator_public_key
                    .clone()
            })
            .unwrap_or_else(|| sync_expectation.clone());
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id: invite_id.clone(),
                display_name: invite_label.clone(),
                role,
                expires_at: expires_at.clone(),
                capability_public_key: capability_public_key.clone(),
                sync_expectation: published_sync_expectation,
                max_claims: Some(max_claims),
            },
        );
        event.parents = context.head_event_ids;
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;
        if let Some(coordinated) = &mut coordination {
            coordinated.creation_event = Some(event.clone());
        }
        let inviter_display_name = context
            .state
            .profiles
            .get(self.identity.device_id())
            .map(|profile| profile.display_name.clone())
            .unwrap_or_default();
        let mut artifact = WorkspaceInviteArtifact {
            kind: WORKSPACE_INVITE_ARTIFACT_KIND.to_owned(),
            schema_version: WORKSPACE_INVITE_SCHEMA_VERSION,
            workspace_id: workspace_id.0.clone(),
            workspace_name: context.state.name.unwrap_or_default(),
            invite_id: invite_id.clone(),
            display_name: invite_label,
            role,
            expires_at,
            capability_secret: encode_hex(&capability.secret_bytes()),
            capability_public_key,
            max_claims: Some(max_claims),
            inviter_device_id: self.identity.device_id().0.clone(),
            inviter_display_name,
            inviter_public_key: encode_hex(&self.identity.verifying_key_bytes()),
            inviter_signature: String::new(),
            peer_endpoint,
            sync_expectation,
            created_at: current_timestamp(),
            coordination,
        };
        artifact.inviter_signature = encode_hex(
            &self
                .identity
                .sign_bytes(&workspace_invite_artifact_signing_bytes(&artifact)?),
        );
        Ok(CreatedWorkspaceInvite {
            workspace_id: workspace_id.0,
            invite_id,
            event_id: event.event_id.0,
            artifact,
        })
    }

    pub fn prepare_workspace_invite_claim(
        &self,
        artifact: WorkspaceInviteArtifact,
        display_name: String,
        note: String,
        response_peer_endpoint: String,
    ) -> Result<WorkspaceInviteClaim, RuntimeError> {
        validate_invite_artifact(&artifact)?;
        let display_name = display_name.trim().to_owned();
        if display_name.is_empty() {
            return Err(RuntimeError::DisplayNameRequired);
        }
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
        let note = note.trim().to_owned();
        validate_metadata_field_size(
            "join request note",
            &note,
            WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
        )?;
        let capability_secret = decode_hex_32(&artifact.capability_secret)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        let capability = InvitationCapability::from_secret_bytes(capability_secret);
        if encode_hex(&capability.verifying_key_bytes()) != artifact.capability_public_key {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        if !response_peer_endpoint.is_empty() {
            validate_peer_endpoint_input(&response_peer_endpoint)?;
        }
        let request_id = generated_id("req", &random_bytes());
        validate_metadata_field_size(
            "join request ID",
            &request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        let response_secret = self.invite_response_secret();
        let response_public_key = X25519PublicKey::from(&response_secret);
        let expected_responder_device_id = artifact.inviter_device_id.clone();
        let capability_public_key = artifact.capability_public_key.clone();
        let payload = WorkspaceInviteClaimPayload {
            kind: WORKSPACE_INVITE_CLAIM_KIND.to_owned(),
            schema_version: WORKSPACE_INVITE_CLAIM_SCHEMA_VERSION,
            request_id,
            workspace_id: artifact.workspace_id,
            workspace_name: artifact.workspace_name,
            invite_id: artifact.invite_id.clone(),
            device_id: self.identity.device_id().0.clone(),
            device_public_key: encode_hex(&self.identity.verifying_key_bytes()),
            response_encryption_public_key: encode_hex(response_public_key.as_bytes()),
            display_name,
            note,
            delivery_device_id: artifact.inviter_device_id,
            delivery_display_name: artifact.inviter_display_name.clone(),
            delivery_peer_endpoint: artifact.peer_endpoint,
            response_peer_endpoint,
            source_type: "invite_claim".to_owned(),
            source_invite_id: artifact.invite_id,
            source_display_name: artifact.inviter_display_name,
            source_approval_policy: "preapproved".to_owned(),
            created_at: current_timestamp(),
        };
        let signing_bytes = serde_json::to_vec(&payload)?;
        let coordination = artifact
            .coordination
            .map(|configuration| -> Result<_, RuntimeError> {
                let fields = bind_claim_fields(&payload)?;
                let message = fields.signing_bytes()?;
                Ok(CoordinatedWorkspaceClaim {
                    registration: configuration.registration,
                    claim: CoordinationClaim {
                        fields,
                        device_signature: encode_hex(&self.identity.sign_bytes(&message)),
                        capability_signature: encode_hex(&capability.sign(&message)),
                    },
                    peers: configuration.peers,
                    creation_event: configuration.creation_event,
                })
            })
            .transpose()?;
        let claim = WorkspaceInviteClaim {
            device_signature: encode_hex(&self.identity.sign_bytes(&signing_bytes)),
            capability_signature: encode_hex(&capability.sign(&signing_bytes)),
            payload,
            coordination: coordination.clone(),
        };
        let receipt = WorkspaceInviteClaimReceipt {
            workspace_id: claim.payload.workspace_id.clone(),
            invite_id: claim.payload.invite_id.clone(),
            request_id: claim.payload.request_id.clone(),
            expected_responder_device_id,
            capability_public_key,
            display_name: claim.payload.display_name.clone(),
            profile_pending: false,
            profile_finalized: false,
            profile_event_ids: Vec::new(),
            response_imported: false,
            imported_response_digest: String::new(),
            coordination,
        };
        let receipt_path =
            self.workspace_invite_claim_receipt_path(&receipt.invite_id, &receipt.request_id);
        if self
            .read_checked_invite_metadata_file(
                &receipt_path,
                INVITE_CLAIM_RECEIPT_MAX_BYTES,
                "workspace invite claim receipt",
            )?
            .is_some()
        {
            return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                invite_id: receipt.invite_id,
            });
        }
        self.write_workspace_invite_claim_receipt(&receipt_path, &receipt)?;
        Ok(claim)
    }

    pub fn claim_workspace_invite(
        &self,
        claim: WorkspaceInviteClaim,
    ) -> Result<ClaimedWorkspaceInvite, RuntimeError> {
        match self.claim_workspace_invite_outcome(claim)? {
            WorkspaceInviteClaimOutcome::Granted(grant) => Ok(*grant),
            WorkspaceInviteClaimOutcome::Denied { denial } => {
                Err(RuntimeError::InviteRedemptionRejected {
                    status: denial.http_status(),
                })
            }
        }
    }

    pub fn claim_workspace_invite_outcome(
        &self,
        claim: WorkspaceInviteClaim,
    ) -> Result<WorkspaceInviteClaimOutcome, RuntimeError> {
        let _claim_guard = INVITE_CLAIM_MUTATION_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(submitted) = &claim.coordination {
            for _ in 0..INVITE_CLAIM_HISTORY_RETRY_LIMIT {
                let result = self
                    .install_coordinated_invite_event(&claim, submitted)
                    .and_then(|_| self.verify_workspace_invite_claim(&claim))
                    .and_then(|_| self.redeem_coordinated_invite(&claim, submitted));
                match result {
                    Err(RuntimeError::Store(StoreError::WorkspaceHistoryChanged)) => continue,
                    result => return result,
                }
            }
            return Err(StoreError::WorkspaceHistoryChanged.into());
        }
        self.verify_workspace_invite_claim(&claim)?;
        let workspace_id = WorkspaceId(claim.payload.workspace_id.clone());

        for _ in 0..INVITE_CLAIM_HISTORY_RETRY_LIMIT {
            let expected_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
            let context = self.workspace_write_context(&workspace_id)?;
            if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_event_ids {
                continue;
            }
            match self.claim_workspace_invite_against_history(
                &claim,
                &workspace_id,
                context,
                &expected_event_ids,
            ) {
                Err(RuntimeError::Store(StoreError::WorkspaceHistoryChanged)) => continue,
                result => {
                    return result
                        .map(|grant| WorkspaceInviteClaimOutcome::Granted(Box::new(grant)));
                }
            }
        }

        Err(StoreError::WorkspaceHistoryChanged.into())
    }

    fn claim_workspace_invite_against_history(
        &self,
        claim: &WorkspaceInviteClaim,
        workspace_id: &WorkspaceId,
        context: WorkspaceWriteContext,
        expected_event_ids: &[chaft_types::EventId],
    ) -> Result<ClaimedWorkspaceInvite, RuntimeError> {
        let invite = context
            .state
            .invites
            .get(&claim.payload.invite_id)
            .cloned()
            .ok_or_else(|| RuntimeError::WorkspaceInviteNotFound {
                invite_id: claim.payload.invite_id.clone(),
            })?;
        if invite.capability_public_key.is_empty() {
            return Err(RuntimeError::WorkspaceInviteNotClaimable {
                invite_id: invite.invite_id,
            });
        }
        let invitee_device_id = DeviceId(claim.payload.device_id.clone());

        // The materialized invite view intentionally retains only the latest
        // claim. Use persisted history to make an older exact retry idempotent
        // and to keep device/request IDs unique across all claims.
        let existing_claim = context
            .events
            .iter()
            .enumerate()
            .find_map(|(index, event)| match &event.event.body {
                EventBody::WorkspaceInviteClaimed {
                    invite_id,
                    invitee_device_id: claimed_device_id,
                    request_id,
                } if invite_id == &claim.payload.invite_id
                    && claimed_device_id == &invitee_device_id
                    && request_id == &claim.payload.request_id =>
                {
                    Some((index, event.event_id.0.clone()))
                }
                _ => None,
            });
        let has_claim_collision = context.events.iter().any(|event| match &event.event.body {
            EventBody::WorkspaceInviteClaimed {
                invite_id,
                invitee_device_id: claimed_device_id,
                request_id,
            } => {
                let exact = invite_id == &claim.payload.invite_id
                    && claimed_device_id == &invitee_device_id
                    && request_id == &claim.payload.request_id;
                !exact
                    && ((invite_id == &claim.payload.invite_id
                        && claimed_device_id == &invitee_device_id)
                        || request_id == &claim.payload.request_id)
            }
            _ => false,
        });
        let has_join_request_collision =
            context.events.iter().any(|event| match &event.event.body {
                EventBody::WorkspaceJoinRequestRecorded {
                    request_id,
                    requester_device_id,
                    source_type,
                    source_invite_id,
                    ..
                } if request_id == &claim.payload.request_id => {
                    existing_claim.is_none()
                        || requester_device_id != &invitee_device_id
                        || source_type != "invite_claim"
                        || source_invite_id != &claim.payload.invite_id
                }
                _ => false,
            });
        if has_claim_collision || has_join_request_collision {
            return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                invite_id: invite.invite_id,
            });
        }

        if let Some((claim_index, claim_event_id)) = existing_claim {
            let current_member =
                context
                    .state
                    .members
                    .get(&invitee_device_id)
                    .ok_or_else(|| RuntimeError::WorkspaceInviteAlreadyClaimed {
                        invite_id: invite.invite_id.clone(),
                    })?;
            let member_event_id = context.events[..claim_index]
                .iter()
                .rev()
                .find_map(|event| match &event.event.body {
                    EventBody::MemberInvited {
                        invitee_device_id: member_device_id,
                        ..
                    } if member_device_id == &invitee_device_id => Some(event.event_id.0.clone()),
                    _ => None,
                })
                .ok_or_else(|| RuntimeError::WorkspaceInviteAlreadyClaimed {
                    invite_id: invite.invite_id.clone(),
                })?;
            if current_member.membership_event_id.0 != member_event_id {
                return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                    invite_id: invite.invite_id,
                });
            }
            let matching_join_request = context.events[..claim_index].iter().rev().any(|event| {
                matches!(
                    &event.event.body,
                    EventBody::WorkspaceJoinRequestRecorded {
                        request_id,
                        requester_device_id,
                        display_name,
                        note,
                        source_type,
                        source_invite_id,
                        source_display_name,
                        source_approval_policy,
                        response_peer_endpoint,
                    } if request_id == &claim.payload.request_id
                        && requester_device_id == &invitee_device_id
                        && source_type == "invite_claim"
                        && source_invite_id == &claim.payload.invite_id
                        && source_approval_policy == "preapproved"
                        && display_name.trim() == claim.payload.display_name.trim()
                        && note.trim() == claim.payload.note.trim()
                        && source_display_name.trim() == claim.payload.source_display_name.trim()
                        && response_peer_endpoint.trim()
                            == claim.payload.response_peer_endpoint.trim()
                )
            });
            if !matching_join_request {
                return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                    invite_id: invite.invite_id,
                });
            }
            let response = self.workspace_invite_response_receipt_or_store(
                claim,
                invite.role,
                &invite.expires_at,
                None,
            )?;
            return Ok(ClaimedWorkspaceInvite {
                workspace_id: workspace_id.0.clone(),
                invite_id: claim.payload.invite_id.clone(),
                request_id: claim.payload.request_id.clone(),
                invitee_device_id: invitee_device_id.0,
                role: invite.role,
                member_event_id,
                claim_event_id,
                response,
            });
        }

        if invite_is_expired(&invite.expires_at)? {
            return Err(RuntimeError::WorkspaceInviteExpired {
                invite_id: invite.invite_id,
            });
        }
        if invite.status == WorkspaceInviteStatus::Revoked {
            return Err(RuntimeError::WorkspaceInviteNotClaimable {
                invite_id: invite.invite_id,
            });
        }
        if invite.claim_count >= invite.max_claims
            || invite.status == WorkspaceInviteStatus::Accepted
            || context.state.members.contains_key(&invitee_device_id)
        {
            return Err(RuntimeError::WorkspaceInviteAlreadyClaimed {
                invite_id: invite.invite_id,
            });
        }
        validate_workspace_invite_claim_record_fields(claim, &invitee_device_id)?;

        // Build the encrypted handoff before recording any membership changes.
        // A structurally valid, correctly signed claim can still contain an
        // unusable response key; accepting it first would consume one use and
        // leave a member without credentials.
        let workspace_key = self.export_workspace_key(workspace_id.clone())?;
        let response = self.seal_workspace_invite_response(
            claim,
            invite.role,
            &invite.expires_at,
            workspace_key,
            None,
        )?;

        let mut history = context.events;
        let mut request = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceJoinRequestRecorded {
                request_id: claim.payload.request_id.clone(),
                requester_device_id: invitee_device_id.clone(),
                display_name: claim.payload.display_name.trim().to_owned(),
                note: claim.payload.note.trim().to_owned(),
                source_type: "invite_claim".to_owned(),
                source_invite_id: claim.payload.invite_id.clone(),
                source_display_name: claim.payload.source_display_name.trim().to_owned(),
                source_approval_policy: "preapproved".to_owned(),
                response_peer_endpoint: claim.payload.response_peer_endpoint.trim().to_owned(),
            },
        );
        request.parents = context.head_event_ids;
        let request = self.identity.sign_event(request);
        authorize_event_with_history(&history, &request)?;
        history.push(request.clone());

        let mut member = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::MemberInvited {
                invitee_device_id: invitee_device_id.clone(),
                role: invite.role,
            },
        );
        member.parents = vec![request.event_id.clone()];
        let member = self.identity.sign_event(member);
        authorize_event_with_history(&history, &member)?;
        history.push(member.clone());

        let mut claimed = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceInviteClaimed {
                invite_id: claim.payload.invite_id.clone(),
                invitee_device_id: invitee_device_id.clone(),
                request_id: claim.payload.request_id.clone(),
            },
        );
        claimed.parents = vec![member.event_id.clone()];
        let claimed = self.identity.sign_event(claimed);
        authorize_event_with_history(&history, &claimed)?;

        self.store
            .append_events_atomically_if_workspace_history_matches(
                &workspace_id.0,
                expected_event_ids,
                &[request, member.clone(), claimed.clone()],
            )?;
        let _ = self.auto_add_openmls_workspace_member_if_ready(workspace_id, &invitee_device_id);
        let response = self.workspace_invite_response_receipt_or_store(
            claim,
            invite.role,
            &invite.expires_at,
            Some(response),
        )?;

        Ok(ClaimedWorkspaceInvite {
            workspace_id: workspace_id.0.clone(),
            invite_id: claim.payload.invite_id.clone(),
            request_id: claim.payload.request_id.clone(),
            invitee_device_id: invitee_device_id.0,
            role: invite.role,
            member_event_id: member.event_id.0,
            claim_event_id: claimed.event_id.0,
            response,
        })
    }

    pub fn import_workspace_invite_response(
        &self,
        response: WorkspaceInviteResponse,
    ) -> Result<ImportedWorkspaceInviteResponse, RuntimeError> {
        if response.payload.kind != WORKSPACE_INVITE_RESPONSE_KIND
            || response.payload.schema_version != WORKSPACE_INVITE_RESPONSE_SCHEMA_VERSION
            || response.payload.invitee_device_id != self.identity.device_id().0
        {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        validate_safe_invite_response_identifier(
            &response.payload.workspace_id,
            WORKSPACE_ID_MAX_BYTES,
        )?;
        validate_safe_invite_response_identifier(
            &response.payload.invite_id,
            WORKSPACE_INVITE_ID_MAX_BYTES,
        )?;
        validate_safe_invite_response_identifier(
            &response.payload.request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        validate_safe_invite_response_identifier(
            &response.payload.invitee_device_id,
            DEVICE_ID_MAX_BYTES,
        )?;
        validate_safe_invite_response_identifier(
            &response.payload.responder_device_id,
            DEVICE_ID_MAX_BYTES,
        )?;

        let _import_guard = INVITE_RESPONSE_IMPORT_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let receipt = self.workspace_invite_claim_receipt(
            &response.payload.invite_id,
            &response.payload.request_id,
        )?;
        if receipt.workspace_id != response.payload.workspace_id
            || receipt.invite_id != response.payload.invite_id
            || receipt.request_id != response.payload.request_id
            || receipt.response_imported
        {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        match (&receipt.coordination, &response.payload.coordination) {
            (None, None)
                if receipt.expected_responder_device_id == response.payload.responder_device_id => {
            }
            (Some(local), Some(admission))
                if local.registration == admission.registration
                    && local.claim == admission.claim
                    && verify_coordination_admission(admission)
                    && (receipt.expected_responder_device_id
                        == response.payload.responder_device_id
                        || local.peers.iter().any(|peer| {
                            peer.device_id == response.payload.responder_device_id
                        })) => {}
            _ => return Err(RuntimeError::InvalidWorkspaceInviteResponse),
        }
        let responder_public_key = decode_hex_32(&response.payload.responder_public_key)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        let response_signature = decode_hex(&response.responder_signature)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        let signing_bytes = serde_json::to_vec(&response.payload)?;
        verify_device_detached_signature(
            &DeviceId(response.payload.responder_device_id.clone()),
            &responder_public_key,
            &signing_bytes,
            &response_signature,
        )
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        let sender_public_key = X25519PublicKey::from(
            decode_hex_32(&response.payload.sender_ephemeral_public_key)
                .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?,
        );
        let shared = self
            .invite_response_secret()
            .diffie_hellman(&sender_public_key);
        if !shared.was_contributory() {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        let key = response_content_key(shared.as_bytes());
        let expected_aad = response_aad(
            &response.payload.workspace_id,
            &response.payload.invite_id,
            &response.payload.invitee_device_id,
            &response.payload.request_id,
        );
        let workspace_key_bytes = zeroize::Zeroizing::new(
            open_aes_256_gcm_siv_with_aad(
                &key,
                &response.payload.sealed_workspace_key,
                &expected_aad,
            )
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?,
        );
        let workspace_key: WorkspaceKeyExport = serde_json::from_slice(&workspace_key_bytes)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        if workspace_key.workspace_id != response.payload.workspace_id {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        let bootstrap_routes =
            serde_json::from_slice::<InviteBootstrapRoutes>(&workspace_key_bytes)
                .map(|routes| routes.usable_for_response(&response))
                .unwrap_or_default();
        let response_digest = blake3::hash(&serde_json::to_vec(&response)?)
            .to_hex()
            .to_string();
        // Persist recovery intent before the key write. A process crash after
        // the key becomes durable must never leave the joiner's profile with no
        // discoverable finalization work. Finalization independently requires
        // the workspace key, so a failed key import cannot create profile data.
        self.mark_workspace_invite_profile_pending(
            &response.payload.workspace_id,
            &response.payload.invite_id,
            &response.payload.request_id,
        )?;
        let imported = self.import_workspace_key(workspace_key)?;
        self.mark_workspace_invite_response_imported(
            &response.payload.workspace_id,
            &response.payload.invite_id,
            &response.payload.request_id,
            &response_digest,
        )?;
        // Manual/history-first transfers can already have the signed membership
        // chain locally when the sealed key response arrives. Finalize now in
        // that case; a normal response-first join simply keeps its pending
        // marker until the first history pull. Any generated events are part of
        // the local store and the next sync's initial publish sends them.
        let _ = self.finalize_pending_workspace_invite_profile(&WorkspaceId(
            response.payload.workspace_id.clone(),
        ))?;
        Ok(ImportedWorkspaceInviteResponse {
            workspace_id: imported.workspace_id,
            invite_id: response.payload.invite_id,
            request_id: response.payload.request_id,
            importer_device_id: imported.importer_device_id,
            key_id: imported.key_id,
            bootstrap_routes,
        })
    }

    fn verify_workspace_invite_claim(
        &self,
        claim: &WorkspaceInviteClaim,
    ) -> Result<(), RuntimeError> {
        if claim.payload.kind != WORKSPACE_INVITE_CLAIM_KIND
            || claim.payload.schema_version != WORKSPACE_INVITE_CLAIM_SCHEMA_VERSION
            || claim.payload.workspace_id.is_empty()
            || claim.payload.invite_id.is_empty()
            || claim.payload.request_id.is_empty()
            || claim.payload.device_id.is_empty()
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        validate_safe_invite_claim_identifier(&claim.payload.workspace_id, WORKSPACE_ID_MAX_BYTES)?;
        validate_safe_invite_claim_identifier(
            &claim.payload.invite_id,
            WORKSPACE_INVITE_ID_MAX_BYTES,
        )?;
        validate_safe_invite_claim_identifier(
            &claim.payload.request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        validate_safe_invite_claim_identifier(&claim.payload.device_id, DEVICE_ID_MAX_BYTES)?;
        validate_safe_invite_claim_identifier(
            &claim.payload.delivery_device_id,
            DEVICE_ID_MAX_BYTES,
        )?;
        let response_public_key_bytes =
            decode_hex_32(&claim.payload.response_encryption_public_key)
                .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        if !is_contributory_x25519_public_key(&X25519PublicKey::from(response_public_key_bytes)) {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let signing_bytes = serde_json::to_vec(&claim.payload)?;
        let device_public_key = decode_hex_32(&claim.payload.device_public_key)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        let device_signature = decode_hex(&claim.device_signature)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        verify_device_detached_signature(
            &DeviceId(claim.payload.device_id.clone()),
            &device_public_key,
            &signing_bytes,
            &device_signature,
        )
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        let context =
            self.workspace_write_context(&WorkspaceId(claim.payload.workspace_id.clone()))?;
        let invite = context
            .state
            .invites
            .get(&claim.payload.invite_id)
            .ok_or_else(|| RuntimeError::WorkspaceInviteNotFound {
                invite_id: claim.payload.invite_id.clone(),
            })?;
        let issuer_addressed = claim.payload.delivery_device_id == invite.created_by_device_id.0;
        let valid_redeemer = if claim.coordination.is_some() {
            coordinated_marker(&invite.sync_expectation)
                && context
                    .state
                    .members
                    .contains_key(self.identity.device_id())
        } else {
            !coordinated_marker(&invite.sync_expectation)
                && invite.created_by_device_id == *self.identity.device_id()
        };
        if !issuer_addressed
            || !valid_redeemer
            || claim.payload.source_type != "invite_claim"
            || claim.payload.source_invite_id != claim.payload.invite_id
            || claim.payload.source_approval_policy != "preapproved"
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let capability_public_key = decode_hex_32(&invite.capability_public_key).map_err(|_| {
            RuntimeError::WorkspaceInviteNotClaimable {
                invite_id: invite.invite_id.clone(),
            }
        })?;
        let capability_signature = decode_hex(&claim.capability_signature)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
        verify_detached_signature(
            &capability_public_key,
            &signing_bytes,
            &capability_signature,
        )
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)
    }

    fn seal_workspace_invite_response(
        &self,
        claim: &WorkspaceInviteClaim,
        role: WorkspaceRole,
        expires_at: &str,
        workspace_key: WorkspaceKeyExport,
        coordination: Option<CoordinationAdmission>,
    ) -> Result<WorkspaceInviteResponse, RuntimeError> {
        let recipient_public_key = X25519PublicKey::from(
            decode_hex_32(&claim.payload.response_encryption_public_key)
                .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?,
        );
        let mut rng = UnwrapErr(SysRng);
        let sender_secret = StaticSecret::random_from_rng(&mut rng);
        let sender_public_key = X25519PublicKey::from(&sender_secret);
        let shared = sender_secret.diffie_hellman(&recipient_public_key);
        if !shared.was_contributory() {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
        let key = response_content_key(shared.as_bytes());
        let aad = response_aad(
            &claim.payload.workspace_id,
            &claim.payload.invite_id,
            &claim.payload.device_id,
            &claim.payload.request_id,
        );
        let context =
            self.workspace_write_context(&WorkspaceId(claim.payload.workspace_id.clone()))?;
        let grant_json = zeroize::Zeroizing::new(serde_json::to_vec(&InviteWorkspaceKeyGrant {
            workspace_key: &workspace_key,
            bootstrap_routes: invite_bootstrap_routes(
                &context.state,
                self.identity.device_id().0.as_str(),
                &claim.payload.device_id,
                &claim.payload.delivery_peer_endpoint,
            ),
        })?);
        let sealed_workspace_key = seal_aes_256_gcm_siv(
            format!("invite-response:{}", claim.payload.invite_id),
            &key,
            &grant_json,
            &aad,
        )?;
        let payload = WorkspaceInviteResponsePayload {
            kind: WORKSPACE_INVITE_RESPONSE_KIND.to_owned(),
            schema_version: WORKSPACE_INVITE_RESPONSE_SCHEMA_VERSION,
            request_id: claim.payload.request_id.clone(),
            workspace_id: claim.payload.workspace_id.clone(),
            workspace_name: context.state.name.unwrap_or_default(),
            invite_id: claim.payload.invite_id.clone(),
            invitee_device_id: claim.payload.device_id.clone(),
            role,
            expires_at: expires_at.to_owned(),
            responder_device_id: self.identity.device_id().0.clone(),
            responder_public_key: encode_hex(&self.identity.verifying_key_bytes()),
            sender_ephemeral_public_key: encode_hex(sender_public_key.as_bytes()),
            sealed_workspace_key,
            peer_endpoint: if coordination.is_none()
                || self.identity.device_id().0 == claim.payload.delivery_device_id
            {
                claim.payload.delivery_peer_endpoint.clone()
            } else {
                let now = i64::try_from(crate::now_unix_ms()).unwrap_or(i64::MAX);
                context
                    .state
                    .peer_endpoints
                    .values()
                    .filter(|peer| {
                        peer.device_id == *self.identity.device_id()
                            && !peer.is_backup_peer
                            && peer.expires_at_ms.is_some_and(|expiry| expiry > now)
                    })
                    .max_by_key(|peer| peer.physical_ms)
                    .map(|peer| peer.endpoint.clone())
                    .unwrap_or_default()
            },
            created_at: current_timestamp(),
            coordination,
        };
        let signature = self.identity.sign_bytes(&serde_json::to_vec(&payload)?);
        Ok(WorkspaceInviteResponse {
            payload,
            responder_signature: encode_hex(&signature),
        })
    }

    fn workspace_invite_response_receipt_or_store(
        &self,
        claim: &WorkspaceInviteClaim,
        role: WorkspaceRole,
        expires_at: &str,
        candidate: Option<WorkspaceInviteResponse>,
    ) -> Result<WorkspaceInviteResponse, RuntimeError> {
        let _receipt_guard = INVITE_RESPONSE_RECEIPT_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.workspace_invite_response_receipt_path(
            &claim.payload.invite_id,
            &claim.payload.request_id,
        );
        let claim_digest = claim_payload_digest(claim)?;
        if let Some(bytes) = self.read_checked_invite_metadata_file(
            &path,
            INVITE_RESPONSE_RECEIPT_MAX_BYTES,
            "workspace invite response receipt",
        )? {
            let receipt = serde_json::from_slice::<WorkspaceInviteResponseReceipt>(&bytes)
                .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
            self.validate_workspace_invite_response_receipt(
                &receipt,
                claim,
                &claim_digest,
                role,
                expires_at,
            )?;
            return Ok(receipt.response);
        }

        let response = match candidate {
            Some(response) => response,
            None => {
                let workspace_key =
                    self.export_workspace_key(WorkspaceId(claim.payload.workspace_id.clone()))?;
                self.seal_workspace_invite_response(claim, role, expires_at, workspace_key, None)?
            }
        };
        let receipt = WorkspaceInviteResponseReceipt {
            kind: INVITE_RESPONSE_RECEIPT_KIND.to_owned(),
            schema_version: INVITE_RESPONSE_RECEIPT_SCHEMA_VERSION,
            response: response.clone(),
            claim_digest: claim_digest.clone(),
        };
        self.validate_workspace_invite_response_receipt(
            &receipt,
            claim,
            &claim_digest,
            role,
            expires_at,
        )?;
        let bytes = serde_json::to_vec(&receipt)?;
        if bytes.len().saturating_add(1) > INVITE_RESPONSE_RECEIPT_MAX_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "workspace invite response receipt",
                actual_bytes: bytes.len().saturating_add(1),
                max_bytes: INVITE_RESPONSE_RECEIPT_MAX_BYTES,
            });
        }
        self.write_checked_invite_metadata_file(&path, &bytes)?;
        Ok(response)
    }

    fn validate_workspace_invite_response_receipt(
        &self,
        receipt: &WorkspaceInviteResponseReceipt,
        claim: &WorkspaceInviteClaim,
        expected_claim_digest: &str,
        role: WorkspaceRole,
        expires_at: &str,
    ) -> Result<(), RuntimeError> {
        let response = &receipt.response;
        if receipt.kind != INVITE_RESPONSE_RECEIPT_KIND
            || receipt.schema_version != INVITE_RESPONSE_RECEIPT_SCHEMA_VERSION
            || (!receipt.claim_digest.is_empty() && receipt.claim_digest != expected_claim_digest)
            || response.payload.kind != WORKSPACE_INVITE_RESPONSE_KIND
            || response.payload.schema_version != WORKSPACE_INVITE_RESPONSE_SCHEMA_VERSION
            || response.payload.workspace_id != claim.payload.workspace_id
            || response.payload.invite_id != claim.payload.invite_id
            || response.payload.request_id != claim.payload.request_id
            || response.payload.invitee_device_id != claim.payload.device_id
            || response.payload.role != role
            || response.payload.expires_at != expires_at
            || response.payload.responder_device_id != self.identity.device_id().0
            || response.payload.responder_public_key
                != encode_hex(&self.identity.verifying_key_bytes())
            || decode_hex_32(&response.payload.sender_ephemeral_public_key).is_err()
        {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        let signature = decode_hex(&response.responder_signature)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        let signing_bytes = serde_json::to_vec(&response.payload)?;
        verify_device_detached_signature(
            self.identity.device_id(),
            &self.identity.verifying_key_bytes(),
            &signing_bytes,
            &signature,
        )
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)
    }
}

fn is_contributory_x25519_public_key(public_key: &X25519PublicKey) -> bool {
    let mut rng = UnwrapErr(SysRng);
    let probe_secret = StaticSecret::random_from_rng(&mut rng);
    probe_secret.diffie_hellman(public_key).was_contributory()
}

fn claim_payload_digest(claim: &WorkspaceInviteClaim) -> Result<String, RuntimeError> {
    let bytes = serde_json::to_vec(&claim.payload)?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

#[cfg(test)]
mod tests;
