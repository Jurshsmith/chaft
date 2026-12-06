use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use chaft_core::WorkspaceJoinRequestStatus;
use chaft_crypto::ContentKey;
use chaft_identity::verify_device_detached_signature;
use chaft_types::{
    DEVICE_DISPLAY_NAME_MAX_BYTES, DEVICE_ID_MAX_BYTES, DeviceId, EventBody,
    PEER_ENDPOINT_MAX_BYTES, WORKSPACE_ACCESS_POLICY_MAX_BYTES, WORKSPACE_ID_MAX_BYTES,
    WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES, WORKSPACE_INVITE_ID_MAX_BYTES,
    WORKSPACE_INVITE_LABEL_MAX_BYTES, WORKSPACE_INVITE_MAX_CLAIMS,
    WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES, WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES, WorkspaceId,
    effective_workspace_invite_max_claims,
};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use x25519_dalek::StaticSecret;

use crate::{
    LocalRuntime, RuntimeError, WorkspaceWriteContext,
    local_file_io::{read_local_metadata_file_with_limit, write_secret_file},
    runtime_validation::{
        validate_device_id_reference, validate_metadata_field_size, validate_workspace_id_reference,
    },
};

use super::*;

impl LocalRuntime {
    pub(super) fn mark_workspace_invite_profile_pending(
        &self,
        workspace_id: &str,
        invite_id: &str,
        request_id: &str,
    ) -> Result<(), RuntimeError> {
        validate_safe_invite_response_identifier(workspace_id, WORKSPACE_ID_MAX_BYTES)?;
        validate_safe_invite_response_identifier(invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
        validate_safe_invite_response_identifier(request_id, WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES)?;
        let _profile_guard = INVITE_PROFILE_FINALIZATION_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (mut receipt, receipt_path) =
            self.workspace_invite_claim_receipt_with_path(invite_id, request_id)?;
        if receipt.workspace_id != workspace_id
            || receipt.invite_id != invite_id
            || receipt.request_id != request_id
        {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }

        let marker_path =
            self.workspace_invite_profile_finalization_path(workspace_id, invite_id, request_id);
        if receipt.profile_finalized {
            self.remove_checked_local_marker_file(&marker_path)?;
            return Ok(());
        }

        // Markers are per claim. A stale claim from a removed membership must
        // never prevent a later re-invite from recording its own pending work.
        // The marker is written first so a crash cannot leave a pending receipt
        // that later pulls have no deterministic way to discover.
        self.write_workspace_invite_profile_finalization(
            &marker_path,
            &PendingWorkspaceInviteProfileFinalization {
                kind: INVITE_PROFILE_FINALIZATION_KIND.to_owned(),
                schema_version: INVITE_PROFILE_FINALIZATION_SCHEMA_VERSION,
                workspace_id: workspace_id.to_owned(),
                invite_id: invite_id.to_owned(),
                request_id: request_id.to_owned(),
            },
        )?;
        receipt.profile_pending = true;
        self.write_workspace_invite_claim_receipt(&receipt_path, &receipt)
    }

    pub(super) fn mark_workspace_invite_response_imported(
        &self,
        workspace_id: &str,
        invite_id: &str,
        request_id: &str,
        response_digest: &str,
    ) -> Result<(), RuntimeError> {
        let _profile_guard = INVITE_PROFILE_FINALIZATION_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (mut receipt, receipt_path) =
            self.workspace_invite_claim_receipt_with_path(invite_id, request_id)?;
        if receipt.workspace_id != workspace_id
            || receipt.invite_id != invite_id
            || receipt.request_id != request_id
        {
            return Err(RuntimeError::InvalidWorkspaceInviteResponse);
        }
        receipt.response_imported = true;
        receipt.imported_response_digest = response_digest.to_owned();
        self.write_workspace_invite_claim_receipt(&receipt_path, &receipt)
    }

    pub(crate) fn finalize_pending_workspace_invite_profile(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<String>, RuntimeError> {
        let _profile_guard = INVITE_PROFILE_FINALIZATION_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.load_workspace_key(workspace_id)?.is_none() {
            // Response-first and failed-import states may have durable pending
            // intent before the workspace key exists. History alone must never
            // be enough to materialize the joiner's identity.
            return Ok(Vec::new());
        }
        let context = match self.workspace_write_context(workspace_id) {
            Ok(context) => context,
            Err(RuntimeError::WorkspaceHasNoEvents { .. }) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let local_device_id = self.identity.device_id();
        let Some(active_member_event_id) =
            self.active_invite_membership_event_id(&context, local_device_id)
        else {
            // The response can be imported before its membership history arrives.
            // Keep the durable marker so a later pull can finish the identity.
            return Ok(Vec::new());
        };
        let Some((mut stored_receipt, canonical_claim)) =
            self.active_invite_profile_claim(workspace_id, &context, &active_member_event_id)?
        else {
            return Ok(Vec::new());
        };

        // Existing explicit profile data wins over the invite-time default. This
        // keeps finalization idempotent and avoids reverting a user edit that won
        // a race with the pull.
        let linked_person_profile_name = context
            .state
            .person_device_links
            .get(local_device_id)
            .and_then(|link| context.state.person_profiles.get(&link.person_id))
            .map(|profile| profile.display_name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let effective_display_name = context
            .state
            .profiles
            .get(local_device_id)
            .map(|profile| profile.display_name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .or(linked_person_profile_name)
            .unwrap_or(canonical_claim.display_name);

        let mut event_ids = Vec::new();
        let device_profile_missing = context
            .state
            .profiles
            .get(local_device_id)
            .is_none_or(|profile| profile.display_name.trim().is_empty());
        if device_profile_missing {
            let updated =
                self.update_device_profile(workspace_id.clone(), &effective_display_name)?;
            event_ids.push(updated.event_id);
        }

        let refreshed = self.workspace_write_context(workspace_id)?;
        match refreshed.state.person_device_links.get(local_device_id) {
            Some(link)
                if refreshed
                    .state
                    .person_profiles
                    .get(&link.person_id)
                    .is_none_or(|profile| profile.display_name.trim().is_empty()) =>
            {
                let updated = self.update_person_profile(
                    workspace_id.clone(),
                    link.person_id.clone(),
                    &effective_display_name,
                )?;
                if let Some(link_event_id) = updated.link_event_id {
                    event_ids.push(link_event_id);
                }
                event_ids.push(updated.profile_event_id);
            }
            Some(_) => {}
            None => {
                let updated = self
                    .update_local_person_profile(workspace_id.clone(), &effective_display_name)?;
                if let Some(link_event_id) = updated.link_event_id {
                    event_ids.push(link_event_id);
                }
                event_ids.push(updated.profile_event_id);
            }
        }

        stored_receipt.receipt.profile_pending = false;
        stored_receipt.receipt.profile_finalized = true;
        stored_receipt
            .receipt
            .profile_event_ids
            .clone_from(&event_ids);
        self.write_workspace_invite_claim_receipt(&stored_receipt.path, &stored_receipt.receipt)?;
        self.remove_workspace_invite_profile_markers(
            &workspace_id.0,
            &stored_receipt.receipt.invite_id,
            &stored_receipt.receipt.request_id,
        )?;
        Ok(event_ids)
    }

    pub(super) fn active_invite_profile_claim(
        &self,
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        active_member_event_id: &str,
    ) -> Result<
        Option<(
            StoredWorkspaceInviteClaimReceipt,
            CanonicalWorkspaceInviteClaim,
        )>,
        RuntimeError,
    > {
        let Some((invite_id, request_id)) = self.active_invite_claim_coordinates(
            context,
            active_member_event_id,
            self.identity.device_id(),
        ) else {
            return Ok(None);
        };
        let Some(stored) =
            self.workspace_invite_claim_receipt_stored_optional(&invite_id, &request_id)?
        else {
            return Ok(None);
        };
        let receipt = &stored.receipt;
        if receipt.workspace_id != workspace_id.0
            || receipt.invite_id != invite_id
            || receipt.request_id != request_id
            || receipt.profile_finalized
        {
            return Ok(None);
        }
        let Some(canonical) = self.canonical_invite_claim(receipt, context)? else {
            return Ok(None);
        };
        if canonical.member_event_id != active_member_event_id {
            return Ok(None);
        }
        Ok(Some((stored, canonical)))
    }

    pub(super) fn active_invite_claim_coordinates(
        &self,
        context: &WorkspaceWriteContext,
        active_member_event_id: &str,
        local_device_id: &DeviceId,
    ) -> Option<(String, String)> {
        let member_event = context
            .events
            .iter()
            .find(|signed| signed.event_id.0 == active_member_event_id)?;
        if let EventBody::WorkspaceInviteRedeemed {
            invite_id,
            request_id,
            invitee_device_id,
            ..
        } = &member_event.event.body
        {
            return (invitee_device_id == local_device_id)
                .then(|| (invite_id.clone(), request_id.clone()));
        }
        let EventBody::MemberInvited {
            invitee_device_id, ..
        } = &member_event.event.body
        else {
            return None;
        };
        if invitee_device_id != local_device_id {
            return None;
        }
        let [request_event_id] = member_event.event.parents.as_slice() else {
            return None;
        };
        let request_event = context
            .events
            .iter()
            .find(|signed| signed.event_id == *request_event_id)?;
        let EventBody::WorkspaceJoinRequestRecorded {
            request_id,
            requester_device_id,
            source_type,
            source_invite_id,
            ..
        } = &request_event.event.body
        else {
            return None;
        };
        if requester_device_id != local_device_id
            || source_type != "invite_claim"
            || source_invite_id.is_empty()
            || request_id.is_empty()
        {
            return None;
        }
        Some((source_invite_id.clone(), request_id.clone()))
    }

    pub(super) fn canonical_invite_claim(
        &self,
        receipt: &WorkspaceInviteClaimReceipt,
        context: &WorkspaceWriteContext,
    ) -> Result<Option<CanonicalWorkspaceInviteClaim>, RuntimeError> {
        let local_device_id = self.identity.device_id();
        if let Some(local) = &receipt.coordination {
            let Some(member_event_id) =
                self.active_invite_membership_event_id(context, local_device_id)
            else {
                return Ok(None);
            };
            let display_name = receipt.display_name.trim();
            if display_name.is_empty() || !receipt.response_imported {
                return Ok(None);
            }
            validate_metadata_field_size(
                "display name",
                display_name,
                DEVICE_DISPLAY_NAME_MAX_BYTES,
            )?;
            let matches_local_claim = context.events.iter().any(|event| {
                if event.event_id.0 != member_event_id {
                    return false;
                }
                if let EventBody::WorkspaceInviteRedeemed {
                    invite_id,
                    request_id,
                    invitee_device_id,
                    proof_json,
                } = &event.event.body
                {
                    invite_id == &receipt.invite_id
                        && request_id == &receipt.request_id
                        && invitee_device_id == local_device_id
                        && serde_json::from_str::<CoordinationAdmission>(proof_json).is_ok_and(
                            |proof| {
                                proof.registration == local.registration
                                    && proof.claim == local.claim
                                    && verify_coordination_admission(&proof)
                            },
                        )
                } else {
                    false
                }
            });
            return Ok(matches_local_claim.then(|| CanonicalWorkspaceInviteClaim {
                display_name: display_name.to_owned(),
                member_event_id,
            }));
        }
        let request_events = context
            .events
            .iter()
            .filter(|signed| {
                matches!(
                    &signed.event.body,
                    EventBody::WorkspaceJoinRequestRecorded { request_id, .. }
                        if request_id == &receipt.request_id
                )
            })
            .collect::<Vec<_>>();
        let [request_event] = request_events.as_slice() else {
            // Duplicate request IDs make the materialized projection mutable;
            // never derive identity from whichever duplicate happened to win.
            return Ok(None);
        };
        let EventBody::WorkspaceJoinRequestRecorded {
            requester_device_id,
            display_name,
            source_type,
            source_invite_id,
            source_approval_policy,
            ..
        } = &request_event.event.body
        else {
            unreachable!("filtered to workspace join request events")
        };
        let expected_responder = DeviceId(receipt.expected_responder_device_id.clone());
        let canonical_display_name = display_name.trim();
        if requester_device_id != local_device_id
            || request_event.event.author_device_id != expected_responder
            || source_type != "invite_claim"
            || source_invite_id != &receipt.invite_id
            || source_approval_policy != "preapproved"
            || canonical_display_name.is_empty()
        {
            return Ok(None);
        }
        validate_metadata_field_size(
            "display name",
            canonical_display_name,
            DEVICE_DISPLAY_NAME_MAX_BYTES,
        )?;
        let receipt_display_name = receipt.display_name.trim();
        if !receipt_display_name.is_empty() && receipt_display_name != canonical_display_name {
            // Modern receipts remember the locally signed claim name. The
            // inviter's canonical record must agree exactly after normalization.
            return Ok(None);
        }

        let capability_events = context
            .events
            .iter()
            .filter(|signed| {
                matches!(
                    &signed.event.body,
                    EventBody::WorkspaceInviteCapabilityCreated { invite_id, .. }
                        if invite_id == &receipt.invite_id
                )
            })
            .collect::<Vec<_>>();
        let [capability_event] = capability_events.as_slice() else {
            return Ok(None);
        };
        let EventBody::WorkspaceInviteCapabilityCreated {
            capability_public_key,
            ..
        } = &capability_event.event.body
        else {
            unreachable!("filtered to workspace invite capability events")
        };
        if capability_event.event.author_device_id != expected_responder
            || capability_public_key != &receipt.capability_public_key
        {
            return Ok(None);
        }

        let member_events = context
            .events
            .iter()
            .filter(|signed| {
                matches!(
                    &signed.event.body,
                    EventBody::MemberInvited { invitee_device_id, .. }
                        if invitee_device_id == local_device_id
                            && signed.event.parents.as_slice()
                                == std::slice::from_ref(&request_event.event_id)
                )
            })
            .collect::<Vec<_>>();
        let [member_event] = member_events.as_slice() else {
            return Ok(None);
        };
        if member_event.event.author_device_id != expected_responder {
            return Ok(None);
        }

        let claim_events = context
            .events
            .iter()
            .filter(|signed| {
                matches!(
                    &signed.event.body,
                    EventBody::WorkspaceInviteClaimed { request_id, .. }
                        if request_id == &receipt.request_id
                )
            })
            .collect::<Vec<_>>();
        let [claim_event] = claim_events.as_slice() else {
            return Ok(None);
        };
        let EventBody::WorkspaceInviteClaimed {
            invite_id,
            invitee_device_id,
            request_id,
        } = &claim_event.event.body
        else {
            unreachable!("filtered to workspace invite claim events")
        };
        if invite_id != &receipt.invite_id
            || invitee_device_id != local_device_id
            || request_id != &receipt.request_id
            || claim_event.event.author_device_id != expected_responder
            || claim_event.event.parents.as_slice() != std::slice::from_ref(&member_event.event_id)
        {
            return Ok(None);
        }

        let Some(request) = context.state.join_requests.get(&receipt.request_id) else {
            return Ok(None);
        };
        if request.requested_event_id != request_event.event_id
            || request.requester_device_id != *local_device_id
            || request.requested_by_device_id != expected_responder
            || request.display_name.trim() != canonical_display_name
            || request.source_type != "invite_claim"
            || request.source_invite_id != receipt.invite_id
            || request.source_approval_policy != "preapproved"
            || request.status != WorkspaceJoinRequestStatus::Approved
            || request.resolved_event_id.as_ref() != Some(&member_event.event_id)
            || request.resolved_by_device_id.as_ref() != Some(&expected_responder)
        {
            return Ok(None);
        }

        Ok(Some(CanonicalWorkspaceInviteClaim {
            display_name: canonical_display_name.to_owned(),
            member_event_id: member_event.event_id.0.clone(),
        }))
    }

    pub(super) fn active_invite_membership_event_id(
        &self,
        context: &WorkspaceWriteContext,
        local_device_id: &DeviceId,
    ) -> Option<String> {
        context
            .state
            .members
            .get(local_device_id)
            .map(|member| member.membership_event_id.0.clone())
    }

    pub(super) fn invite_response_secret(&self) -> StaticSecret {
        StaticSecret::from(blake3::derive_key(
            RESPONSE_IDENTITY_KEY_CONTEXT,
            &self.identity.signing_key_bytes(),
        ))
    }

    pub(super) fn workspace_invite_claim_receipt_path(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> std::path::PathBuf {
        let file_id = blake3::hash(format!("{invite_id}\0{request_id}").as_bytes()).to_hex();
        self.paths
            .data_dir
            .join("invite-claims")
            .join(format!("{file_id}.json"))
    }

    pub(super) fn workspace_invite_response_receipt_path(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> std::path::PathBuf {
        let file_id = blake3::hash(format!("{invite_id}\0{request_id}").as_bytes()).to_hex();
        self.paths
            .data_dir
            .join("invite-response-receipts")
            .join(format!("{file_id}.json"))
    }

    pub(super) fn workspace_invite_profile_finalization_path(
        &self,
        workspace_id: &str,
        invite_id: &str,
        request_id: &str,
    ) -> std::path::PathBuf {
        let file_id =
            blake3::hash(format!("{workspace_id}\0{invite_id}\0{request_id}").as_bytes()).to_hex();
        self.paths
            .data_dir
            .join("invite-profile-finalization")
            .join(format!("{file_id}.json"))
    }

    pub(super) fn legacy_workspace_invite_profile_finalization_path(
        &self,
        workspace_id: &str,
    ) -> std::path::PathBuf {
        let file_id = blake3::hash(workspace_id.as_bytes()).to_hex();
        self.paths
            .data_dir
            .join("invite-profile-finalization")
            .join(format!("{file_id}.json"))
    }

    pub(super) fn legacy_workspace_invite_claim_receipt_path(
        &self,
        invite_id: &str,
    ) -> std::path::PathBuf {
        let file_id = blake3::hash(invite_id.as_bytes()).to_hex();
        self.paths
            .data_dir
            .join("invite-claims")
            .join(format!("{file_id}.json"))
    }

    pub(super) fn workspace_invite_claim_receipt(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> Result<WorkspaceInviteClaimReceipt, RuntimeError> {
        self.workspace_invite_claim_receipt_with_path(invite_id, request_id)
            .map(|(receipt, _)| receipt)
    }

    pub(super) fn workspace_invite_claim_receipt_with_path(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> Result<(WorkspaceInviteClaimReceipt, std::path::PathBuf), RuntimeError> {
        self.workspace_invite_claim_receipt_stored(invite_id, request_id)
            .map(|stored| (stored.receipt, stored.path))
    }

    pub(super) fn workspace_invite_claim_receipt_stored(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> Result<StoredWorkspaceInviteClaimReceipt, RuntimeError> {
        self.workspace_invite_claim_receipt_stored_optional(invite_id, request_id)?
            .ok_or(RuntimeError::InvalidWorkspaceInviteResponse)
    }

    pub(super) fn workspace_invite_claim_receipt_stored_optional(
        &self,
        invite_id: &str,
        request_id: &str,
    ) -> Result<Option<StoredWorkspaceInviteClaimReceipt>, RuntimeError> {
        let receipt_path = self.workspace_invite_claim_receipt_path(invite_id, request_id);
        let legacy_path = self.legacy_workspace_invite_claim_receipt_path(invite_id);
        let (bytes, path) = match self.read_checked_invite_metadata_file(
            &receipt_path,
            INVITE_CLAIM_RECEIPT_MAX_BYTES,
            "workspace invite claim receipt",
        )? {
            Some(bytes) => (bytes, receipt_path),
            None => match self.read_checked_invite_metadata_file(
                &legacy_path,
                INVITE_CLAIM_RECEIPT_MAX_BYTES,
                "workspace invite claim receipt",
            )? {
                Some(bytes) => (bytes, legacy_path),
                None => return Ok(None),
            },
        };
        self.parse_workspace_invite_claim_receipt(&bytes, path)
            .map(Some)
    }

    pub(super) fn parse_workspace_invite_claim_receipt(
        &self,
        bytes: &[u8],
        path: std::path::PathBuf,
    ) -> Result<StoredWorkspaceInviteClaimReceipt, RuntimeError> {
        let receipt = serde_json::from_slice(bytes)
            .map_err(|_| RuntimeError::InvalidWorkspaceInviteResponse)?;
        Ok(StoredWorkspaceInviteClaimReceipt { receipt, path })
    }

    pub(super) fn write_workspace_invite_claim_receipt(
        &self,
        path: &Path,
        receipt: &WorkspaceInviteClaimReceipt,
    ) -> Result<(), RuntimeError> {
        let bytes = serde_json::to_vec(receipt)?;
        if bytes.len().saturating_add(1) > INVITE_CLAIM_RECEIPT_MAX_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "workspace invite claim receipt",
                actual_bytes: bytes.len().saturating_add(1),
                max_bytes: INVITE_CLAIM_RECEIPT_MAX_BYTES,
            });
        }
        self.write_checked_invite_metadata_file(path, &bytes)
    }

    pub(super) fn remove_workspace_invite_profile_markers(
        &self,
        workspace_id: &str,
        invite_id: &str,
        request_id: &str,
    ) -> Result<(), RuntimeError> {
        self.remove_checked_local_marker_file(&self.workspace_invite_profile_finalization_path(
            workspace_id,
            invite_id,
            request_id,
        ))?;
        // The old implementation keyed one marker by workspace. Only remove it
        // when its embedded coordinates match the claim we just finalized.
        let legacy_path = self.legacy_workspace_invite_profile_finalization_path(workspace_id);
        if let Some(bytes) = self.read_checked_invite_metadata_file(
            &legacy_path,
            INVITE_PROFILE_FINALIZATION_MAX_BYTES,
            "workspace invite profile finalization",
        )? && let Ok(marker) =
            serde_json::from_slice::<PendingWorkspaceInviteProfileFinalization>(&bytes)
            && marker.workspace_id == workspace_id
            && marker.invite_id == invite_id
            && marker.request_id == request_id
        {
            self.remove_checked_local_marker_file(&legacy_path)?;
        }
        Ok(())
    }

    pub(super) fn write_workspace_invite_profile_finalization(
        &self,
        path: &Path,
        marker: &PendingWorkspaceInviteProfileFinalization,
    ) -> Result<(), RuntimeError> {
        let bytes = serde_json::to_vec(marker)?;
        if bytes.len().saturating_add(1) > INVITE_PROFILE_FINALIZATION_MAX_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "workspace invite profile finalization",
                actual_bytes: bytes.len().saturating_add(1),
                max_bytes: INVITE_PROFILE_FINALIZATION_MAX_BYTES,
            });
        }
        self.write_checked_invite_metadata_file(path, &bytes)
    }

    pub(super) fn read_checked_invite_metadata_file(
        &self,
        path: &Path,
        max_bytes: usize,
        field: &'static str,
    ) -> Result<Option<Vec<u8>>, RuntimeError> {
        ensure_safe_invite_storage_path(&self.paths.data_dir, path)?;
        read_local_metadata_file_with_limit(path, max_bytes, field)
    }

    pub(super) fn write_checked_invite_metadata_file(
        &self,
        path: &Path,
        bytes: &[u8],
    ) -> Result<(), RuntimeError> {
        ensure_safe_invite_storage_path(&self.paths.data_dir, path)?;
        write_secret_file(path, bytes)
    }

    pub(super) fn remove_checked_local_marker_file(&self, path: &Path) -> Result<(), RuntimeError> {
        ensure_safe_invite_storage_path(&self.paths.data_dir, path)?;
        remove_local_marker_file(path)
    }
}

pub(crate) fn remove_local_marker_file(path: &Path) -> Result<(), RuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
                return Err(RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "refusing to remove symlink or non-regular invite marker",
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn ensure_safe_invite_storage_path(
    data_dir: &Path,
    path: &Path,
) -> Result<(), RuntimeError> {
    let Ok(relative) = path.strip_prefix(data_dir) else {
        return Err(RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invite storage path escapes runtime data directory",
        )));
    };
    let mut components = relative.components().peekable();
    if components.peek().is_none() {
        return Err(RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invite storage path is empty",
        )));
    }

    match fs::symlink_metadata(data_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                return Err(RuntimeError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "runtime data directory is a symlink or non-directory",
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let mut current = data_dir.to_path_buf();
    let mut deepest_existing_dir: Option<PathBuf> =
        data_dir.is_dir().then(|| data_dir.to_path_buf());
    while let Some(component) = components.next() {
        let Component::Normal(part) = component else {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invite storage path contains non-normal component",
            )));
        };
        if part.to_string_lossy().contains("..") {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invite storage path contains traversal segment",
            )));
        }
        current.push(part);
        let is_leaf = components.peek().is_none();
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "invite storage path traverses a symbolic link",
                    )));
                }
                if is_leaf {
                    if !metadata.file_type().is_file() {
                        return Err(RuntimeError::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "invite storage target is not a regular file",
                        )));
                    }
                } else if !metadata.file_type().is_dir() {
                    return Err(RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "invite storage parent is not a directory",
                    )));
                } else {
                    deepest_existing_dir = Some(current.clone());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }

    if let Some(existing_dir) = deepest_existing_dir
        && data_dir.is_dir()
    {
        let canonical_root = fs::canonicalize(data_dir)?;
        let canonical_dir = fs::canonicalize(existing_dir)?;
        if !canonical_dir.starts_with(&canonical_root) {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invite storage path escapes canonical runtime directory",
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_safe_invite_claim_identifier(
    value: &str,
    max_bytes: usize,
) -> Result<(), RuntimeError> {
    if is_safe_invite_identifier(value, max_bytes) {
        Ok(())
    } else {
        Err(RuntimeError::InvalidWorkspaceInviteClaim)
    }
}

pub(crate) fn validate_safe_invite_response_identifier(
    value: &str,
    max_bytes: usize,
) -> Result<(), RuntimeError> {
    if is_safe_invite_identifier(value, max_bytes) {
        Ok(())
    } else {
        Err(RuntimeError::InvalidWorkspaceInviteResponse)
    }
}

fn is_safe_invite_identifier(value: &str, max_bytes: usize) -> bool {
    if value.is_empty() || value.len() > max_bytes {
        return false;
    }
    value != "."
        && value != ".."
        && !value.contains("..")
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
        && !value.contains(':')
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
}

pub(crate) fn validate_workspace_invite_claim_record_fields(
    claim: &WorkspaceInviteClaim,
    invitee_device_id: &DeviceId,
) -> Result<(), RuntimeError> {
    validate_device_id_reference(invitee_device_id)?;
    if claim.payload.display_name.trim().is_empty() {
        return Err(RuntimeError::DisplayNameRequired);
    }
    validate_metadata_field_size(
        "join request ID",
        &claim.payload.request_id,
        WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "display name",
        claim.payload.display_name.trim(),
        DEVICE_DISPLAY_NAME_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "join request note",
        claim.payload.note.trim(),
        WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "join request source",
        &claim.payload.source_type,
        WORKSPACE_ACCESS_POLICY_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "source invite ID",
        &claim.payload.source_invite_id,
        WORKSPACE_INVITE_ID_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "source display name",
        claim.payload.source_display_name.trim(),
        DEVICE_DISPLAY_NAME_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "source approval policy",
        &claim.payload.source_approval_policy,
        WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
    )?;
    validate_metadata_field_size(
        "join request response peer endpoint",
        claim.payload.response_peer_endpoint.trim(),
        PEER_ENDPOINT_MAX_BYTES,
    )?;
    Ok(())
}

pub(crate) fn validate_invite_artifact(
    artifact: &WorkspaceInviteArtifact,
) -> Result<(), RuntimeError> {
    let max_claims = effective_workspace_invite_max_claims(artifact.max_claims);
    if artifact.kind != WORKSPACE_INVITE_ARTIFACT_KIND
        || artifact.schema_version != WORKSPACE_INVITE_SCHEMA_VERSION
        || artifact.workspace_id.is_empty()
        || artifact.invite_id.is_empty()
        || artifact.capability_secret.len() != CAPABILITY_SECRET_BYTES * 2
        || max_claims > WORKSPACE_INVITE_MAX_CLAIMS
    {
        return Err(RuntimeError::InvalidWorkspaceInviteClaim);
    }
    validate_workspace_id_reference(&WorkspaceId(artifact.workspace_id.clone()))?;
    validate_safe_invite_claim_identifier(&artifact.workspace_id, WORKSPACE_ID_MAX_BYTES)?;
    validate_metadata_field_size(
        "invite ID",
        &artifact.invite_id,
        WORKSPACE_INVITE_ID_MAX_BYTES,
    )?;
    validate_safe_invite_claim_identifier(&artifact.invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
    validate_safe_invite_claim_identifier(&artifact.inviter_device_id, DEVICE_ID_MAX_BYTES)?;
    validate_metadata_field_size(
        "invite label",
        artifact.invite_label(),
        WORKSPACE_INVITE_LABEL_MAX_BYTES,
    )?;
    if invite_is_expired(&artifact.expires_at)? {
        return Err(RuntimeError::WorkspaceInviteExpired {
            invite_id: artifact.invite_id.clone(),
        });
    }
    let inviter_public_key = decode_hex_32(&artifact.inviter_public_key)
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
    let inviter_signature = decode_hex(&artifact.inviter_signature)
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
    verify_device_detached_signature(
        &DeviceId(artifact.inviter_device_id.clone()),
        &inviter_public_key,
        &workspace_invite_artifact_signing_bytes(artifact)?,
        &inviter_signature,
    )
    .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
    if let Some(coordination) = &artifact.coordination {
        let registration = &coordination.registration;
        let fields = &registration.fields;
        if artifact.role != chaft_types::WorkspaceRole::Member
            || fields.workspace_id != artifact.workspace_id
            || fields.invite_id != artifact.invite_id
            || fields.issuer_device_id != artifact.inviter_device_id
            || fields.issuer_public_key != artifact.inviter_public_key
            || fields.capability_public_key != artifact.capability_public_key
            || fields.expires_at_ms != expiry_ms(&artifact.expires_at)?
            || fields.max_claims != max_claims
            || coordination.peers.len() > 4
            || !chaft_identity::verify_coordination_registration(registration)
        {
            return Err(RuntimeError::InvalidWorkspaceInviteClaim);
        }
    }
    Ok(())
}

pub(crate) fn workspace_invite_artifact_signing_bytes(
    artifact: &WorkspaceInviteArtifact,
) -> Result<Vec<u8>, RuntimeError> {
    let mut unsigned = artifact.clone();
    unsigned.inviter_signature.clear();
    Ok(serde_json::to_vec(&unsigned)?)
}

pub(crate) fn invite_is_expired(expires_at: &str) -> Result<bool, RuntimeError> {
    if expires_at.trim().is_empty() {
        return Ok(false);
    }
    let expires = OffsetDateTime::parse(expires_at, &Rfc3339)
        .map_err(|_| RuntimeError::InvalidWorkspaceInviteClaim)?;
    Ok(expires <= OffsetDateTime::now_utc())
}

pub(crate) fn response_content_key(shared: &[u8; 32]) -> ContentKey {
    ContentKey::from_bytes(blake3::derive_key(RESPONSE_KEY_CONTEXT, shared))
}

pub(crate) fn response_aad(
    workspace_id: &str,
    invite_id: &str,
    device_id: &str,
    request_id: &str,
) -> Vec<u8> {
    format!(
        "chaft:v1:workspace-invite-response:{workspace_id}:{invite_id}:{device_id}:{request_id}"
    )
    .into_bytes()
}

pub(crate) fn generated_id(prefix: &str, entropy: &[u8]) -> String {
    let hash = blake3::hash(entropy).to_hex().to_string();
    format!("{prefix}_{}", &hash[..32])
}

pub(crate) fn random_bytes() -> [u8; 32] {
    let mut bytes = [0_u8; 32];
    UnwrapErr(SysRng).fill_bytes(&mut bytes);
    bytes
}

pub(crate) fn current_timestamp() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

pub(crate) fn decode_hex_32(value: &str) -> Result<[u8; 32], ()> {
    decode_hex(value)?.try_into().map_err(|_| ())
}

pub(crate) fn decode_hex(value: &str) -> Result<Vec<u8>, ()> {
    if !value.len().is_multiple_of(2) {
        return Err(());
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok((decode_nibble(pair[0])? << 4) | decode_nibble(pair[1])?))
        .collect()
}

pub(crate) fn decode_nibble(byte: u8) -> Result<u8, ()> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(()),
    }
}
