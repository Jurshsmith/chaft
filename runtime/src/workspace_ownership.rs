use chaft_core::{AuthorizationError, authorize_event_with_history};
use chaft_identity::verify_device_detached_signature_v2;
use chaft_types::{
    DeviceId, EventBody, EventId, SignableEvent, SignedEvent, WorkspaceId, WorkspaceRole,
};
use serde::{Deserialize, Serialize};

use crate::{
    LocalRuntime, RuntimeError, WorkspaceWriteContext,
    runtime_validation::{
        validate_device_id_reference, validate_event_id_reference, validate_workspace_id_reference,
    },
    verified_local_events_for_runtime,
};

mod departure;
mod root_transfer;
pub use root_transfer::{WorkspaceRootTransfer, WorkspaceRootTransferStatus};

const RECEIPT_DOMAIN: &str = "workspace.co-owner-acknowledgement";
const RECEIPT_NAMESPACE: &str = "workspace-co-owner-acknowledgements";
const RECEIPT_VERSION: u32 = 1;
const RECEIPT_MAX_BYTES: usize = 4096;

#[derive(Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceOwnershipCommand {
    Status,
    Grant {
        device_id: DeviceId,
        expected_membership_event_id: EventId,
    },
    Acknowledge {
        grant_event_id: EventId,
    },
    Verify {
        device_id: DeviceId,
        grant_event_id: EventId,
        receipt: String,
    },
    ProposePrimaryTransfer {
        device_id: DeviceId,
        grant_event_id: EventId,
    },
    FinalizePrimaryTransfer {
        device_id: DeviceId,
        grant_event_id: EventId,
        proposal_id: String,
        proposal_event_id: EventId,
    },
    PrepareDeparture,
    ReviewDeparture {
        request: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceOwnershipResult {
    Status {
        primary_owner_device_id: Option<DeviceId>,
        incoming: Option<WorkspaceOwnerGrant>,
        outgoing: Vec<WorkspaceOwnerGrant>,
        primary_transfer: Option<WorkspaceRootTransferStatus>,
    },
    Grant {
        grant: WorkspaceOwnerGrant,
    },
    Acknowledge {
        receipt: String,
        grant: WorkspaceOwnerGrant,
    },
    Verify {
        grant: WorkspaceOwnerGrant,
    },
    ProposePrimaryTransfer {
        proposal: WorkspaceRootTransfer,
        created: bool,
    },
    FinalizePrimaryTransfer {
        primary_owner_device_id: DeviceId,
        event_id: EventId,
    },
    PrepareDeparture {
        request: String,
        primary_owner_device_id: DeviceId,
    },
    ReviewDeparture {
        device_id: DeviceId,
        membership_event_id: EventId,
    },
    AccessRemoved,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOwnerGrant {
    pub device_id: DeviceId,
    pub granted_by_device_id: DeviceId,
    pub grant_event_id: EventId,
    pub acknowledgement_verified: bool,
}

// Signatures cover the re-serialized payload, so inner signed fields must remain closed.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReceiptPayload {
    workspace_id: WorkspaceId,
    grant_event_id: EventId,
    device_id: DeviceId,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnershipReceipt {
    version: u32,
    payload: ReceiptPayload,
    public_key: [u8; 32],
    signature: Vec<u8>,
}

impl LocalRuntime {
    pub fn workspace_ownership(
        &self,
        workspace_id: WorkspaceId,
        command: WorkspaceOwnershipCommand,
    ) -> Result<WorkspaceOwnershipResult, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let local_device_id = self.identity.device_id();
        let expected_history = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let context = Self::workspace_write_context_from_materialized_events(
            &workspace_id,
            verified_local_events_for_runtime(&events),
        )?;
        let access = context.state.access_index();
        if matches!(command, WorkspaceOwnershipCommand::Status)
            && access.role_for(local_device_id).is_none()
            && context.events.iter().any(|event| {
                matches!(&event.event.body, EventBody::MemberRemoved { removed_device_id }
                    if removed_device_id == local_device_id)
            })
        {
            return Ok(WorkspaceOwnershipResult::AccessRemoved);
        }
        let local_role =
            access
                .role_for(local_device_id)
                .ok_or_else(|| AuthorizationError::NotAMember {
                    device_id: local_device_id.clone(),
                })?;
        match command {
            WorkspaceOwnershipCommand::Status => {
                let mut incoming = None;
                let mut outgoing = Vec::new();
                if local_role == WorkspaceRole::Owner {
                    for event in context.events.iter().rev() {
                        let Some(mut grant) = active_owner_grant(&context, event) else {
                            continue;
                        };
                        if grant.device_id == *local_device_id
                            && grant.granted_by_device_id != *local_device_id
                        {
                            incoming = Some(grant);
                        } else if grant.granted_by_device_id == *local_device_id {
                            grant.acknowledgement_verified =
                                self.saved_co_owner_acknowledgement(&workspace_id, &grant)?;
                            outgoing.push(grant);
                        }
                    }
                }
                let primary_owner_device_id = access.effective_root_owner_device_id().cloned();
                let primary_transfer = if primary_owner_device_id.as_ref() == Some(local_device_id)
                {
                    Some(Self::workspace_root_transfer_status(
                        &workspace_id,
                        &context,
                        &outgoing,
                    ))
                } else {
                    None
                };
                Ok(WorkspaceOwnershipResult::Status {
                    primary_owner_device_id,
                    incoming,
                    outgoing,
                    primary_transfer,
                })
            }
            WorkspaceOwnershipCommand::Grant {
                device_id,
                expected_membership_event_id,
            } => {
                require_owner(local_role)?;
                validate_device_id_reference(&device_id)?;
                validate_event_id_reference(&expected_membership_event_id)?;
                let current_member = context.state.members.get(&device_id);
                if device_id == *local_device_id
                    || !current_member.is_some_and(|member| {
                        member.role != WorkspaceRole::Owner
                            && member.membership_event_id == expected_membership_event_id
                    })
                {
                    return Err(RuntimeError::WorkspaceOwnerCandidateChanged);
                }
                let mut event = SignableEvent::new(
                    workspace_id.clone(),
                    None,
                    local_device_id.clone(),
                    EventBody::MemberRoleUpdated {
                        member_device_id: device_id.clone(),
                        role: WorkspaceRole::Owner,
                    },
                );
                event.parents = context.head_event_ids;
                let signed = self.identity.sign_event(event);
                authorize_event_with_history(&context.events, &signed)?;
                self.store
                    .append_events_atomically_if_workspace_history_matches(
                        &workspace_id.0,
                        &expected_history,
                        std::slice::from_ref(&signed),
                    )?;
                Ok(WorkspaceOwnershipResult::Grant {
                    grant: WorkspaceOwnerGrant {
                        device_id,
                        grant_event_id: signed.event_id,
                        granted_by_device_id: local_device_id.clone(),
                        acknowledgement_verified: false,
                    },
                })
            }
            WorkspaceOwnershipCommand::Acknowledge { grant_event_id } => {
                require_owner(local_role)?;
                let grant = find_owner_grant(&context, &grant_event_id, local_device_id)?;
                if grant.granted_by_device_id == *local_device_id {
                    return Err(RuntimeError::WorkspaceOwnerGrantUnavailable);
                }
                let payload = receipt_payload(&workspace_id, &grant);
                let signature = self
                    .identity
                    .sign_detached_v2(RECEIPT_DOMAIN, &serde_json::to_vec(&payload)?);
                let receipt = serde_json::to_string(&OwnershipReceipt {
                    version: RECEIPT_VERSION,
                    payload,
                    public_key: self.identity.verifying_key_bytes(),
                    signature,
                })?;
                Ok(WorkspaceOwnershipResult::Acknowledge { receipt, grant })
            }
            WorkspaceOwnershipCommand::Verify {
                device_id,
                grant_event_id,
                receipt,
            } => {
                require_owner(local_role)?;
                validate_device_id_reference(&device_id)?;
                let mut grant = find_owner_grant(&context, &grant_event_id, &device_id)?;
                if grant.granted_by_device_id != *local_device_id {
                    return Err(RuntimeError::WorkspaceOwnerGrantUnavailable);
                }
                if !verify_ownership_receipt(&workspace_id, &grant, receipt.as_bytes()) {
                    return Err(RuntimeError::WorkspaceOwnerReceiptInvalid);
                }
                self.store
                    .append_events_and_local_state_atomically_if_workspace_history_matches(
                        &workspace_id.0,
                        &expected_history,
                        &[],
                        Some((
                            RECEIPT_NAMESPACE,
                            &grant_event_id.0,
                            RECEIPT_VERSION,
                            receipt.as_bytes(),
                        )),
                    )?;
                grant.acknowledgement_verified = true;
                Ok(WorkspaceOwnershipResult::Verify { grant })
            }
            WorkspaceOwnershipCommand::ProposePrimaryTransfer {
                device_id,
                grant_event_id,
            } => self.propose_workspace_root_transfer(
                workspace_id,
                &context,
                &expected_history,
                &device_id,
                &grant_event_id,
            ),
            WorkspaceOwnershipCommand::FinalizePrimaryTransfer {
                device_id,
                grant_event_id,
                proposal_id,
                proposal_event_id,
            } => self.complete_workspace_root_transfer(
                workspace_id,
                &context,
                &expected_history,
                root_transfer::ExpectedPrimaryTransfer {
                    device_id,
                    grant_event_id,
                    proposal_id,
                    proposal_event_id,
                },
            ),
            WorkspaceOwnershipCommand::PrepareDeparture => {
                self.prepare_workspace_departure(&workspace_id, &context)
            }
            WorkspaceOwnershipCommand::ReviewDeparture { request } => {
                self.review_workspace_departure(&workspace_id, &context, &request)
            }
        }
    }

    fn saved_co_owner_acknowledgement(
        &self,
        workspace_id: &WorkspaceId,
        grant: &WorkspaceOwnerGrant,
    ) -> Result<bool, RuntimeError> {
        Ok(self
            .store
            .get_local_state_entry(RECEIPT_NAMESPACE, &grant.grant_event_id.0)?
            .is_some_and(|(version, receipt)| {
                version == RECEIPT_VERSION
                    && verify_ownership_receipt(workspace_id, grant, &receipt)
            }))
    }
}

fn require_owner(role: WorkspaceRole) -> Result<(), RuntimeError> {
    if role != WorkspaceRole::Owner {
        return Err(AuthorizationError::InsufficientRole {
            role,
            action: "manage workspace ownership",
        }
        .into());
    }
    Ok(())
}

fn active_owner_grant(
    context: &WorkspaceWriteContext,
    event: &SignedEvent,
) -> Option<WorkspaceOwnerGrant> {
    let EventBody::MemberRoleUpdated {
        member_device_id,
        role: WorkspaceRole::Owner,
    } = &event.event.body
    else {
        return None;
    };
    let member = context.state.members.get(member_device_id)?;
    if member.role != WorkspaceRole::Owner
        || member.membership_event_id != event.event_id
        || event.event.author_device_id == *member_device_id
    {
        return None;
    }
    Some(WorkspaceOwnerGrant {
        device_id: member_device_id.clone(),
        grant_event_id: event.event_id.clone(),
        granted_by_device_id: event.event.author_device_id.clone(),
        acknowledgement_verified: false,
    })
}

fn find_owner_grant(
    context: &WorkspaceWriteContext,
    grant_event_id: &EventId,
    device_id: &DeviceId,
) -> Result<WorkspaceOwnerGrant, RuntimeError> {
    validate_event_id_reference(grant_event_id)?;
    context
        .events
        .iter()
        .find(|event| event.event_id == *grant_event_id)
        .and_then(|event| active_owner_grant(context, event))
        .filter(|grant| grant.device_id == *device_id)
        .ok_or(RuntimeError::WorkspaceOwnerGrantUnavailable)
}

fn receipt_payload(workspace_id: &WorkspaceId, grant: &WorkspaceOwnerGrant) -> ReceiptPayload {
    ReceiptPayload {
        workspace_id: workspace_id.clone(),
        grant_event_id: grant.grant_event_id.clone(),
        device_id: grant.device_id.clone(),
    }
}

fn verify_ownership_receipt(
    workspace_id: &WorkspaceId,
    grant: &WorkspaceOwnerGrant,
    bytes: &[u8],
) -> bool {
    if bytes.len() > RECEIPT_MAX_BYTES {
        return false;
    }
    let Ok(receipt) = serde_json::from_slice::<OwnershipReceipt>(bytes) else {
        return false;
    };
    if receipt.version != RECEIPT_VERSION || receipt.payload != receipt_payload(workspace_id, grant)
    {
        return false;
    }
    let Ok(payload) = serde_json::to_vec(&receipt.payload) else {
        return false;
    };
    verify_device_detached_signature_v2(
        &receipt.payload.device_id,
        &receipt.public_key,
        RECEIPT_DOMAIN,
        &payload,
        &receipt.signature,
    )
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_events(source: &LocalRuntime, destination: &LocalRuntime, workspace_id: &WorkspaceId) {
        let events = source
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)
            .unwrap();
        for event in events {
            destination.store.append_event(&event).unwrap();
        }
    }

    #[test]
    fn workspace_departure_review_requires_the_current_primary_owner_and_membership() {
        let owner_dir = tempfile::tempdir().unwrap();
        let member_dir = tempfile::tempdir().unwrap();
        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let member = LocalRuntime::open(member_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(
            owner
                .create_workspace("Studio", "general")
                .unwrap()
                .workspace_id,
        );
        let other_workspace_id = WorkspaceId(
            owner
                .create_workspace("Other", "general")
                .unwrap()
                .workspace_id,
        );
        let device_id = member.identity.device_id().clone();
        let invited = owner
            .invite_member(
                workspace_id.clone(),
                device_id.clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        copy_events(&owner, &member, &workspace_id);

        assert!(matches!(
            owner.workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::PrepareDeparture
            ),
            Err(RuntimeError::WorkspacePrimaryOwnerCannotDepart)
        ));
        let prepare = serde_json::from_str(r#"{"action":"prepareDeparture"}"#).unwrap();
        let WorkspaceOwnershipResult::PrepareDeparture {
            request,
            primary_owner_device_id,
        } = member
            .workspace_ownership(workspace_id.clone(), prepare)
            .unwrap()
        else {
            panic!("expected a signed departure request");
        };
        assert_eq!(&primary_owner_device_id, owner.identity.device_id());
        let review = || {
            serde_json::from_value(serde_json::json!({
                "action": "reviewDeparture",
                "request": request,
            }))
            .unwrap()
        };
        assert!(matches!(
            member.workspace_ownership(workspace_id.clone(), review()),
            Err(RuntimeError::WorkspaceDepartureOwnerRequired)
        ));
        assert!(matches!(
            owner.workspace_ownership(other_workspace_id, review()),
            Err(RuntimeError::WorkspaceDepartureInvalid)
        ));

        let count = owner
            .store
            .count_events_for_workspace(&workspace_id.0)
            .unwrap();
        let reviewed = owner
            .workspace_ownership(workspace_id.clone(), review())
            .unwrap();
        assert_eq!(
            serde_json::to_value(reviewed).unwrap(),
            serde_json::json!({
                "action": "reviewDeparture",
                "deviceId": device_id,
                "membershipEventId": invited.event_id,
            })
        );
        assert_eq!(
            owner
                .store
                .count_events_for_workspace(&workspace_id.0)
                .unwrap(),
            count
        );

        owner
            .update_member_role(workspace_id.clone(), device_id, WorkspaceRole::Owner)
            .unwrap();
        copy_events(&owner, &member, &workspace_id);
        assert!(matches!(
            member.workspace_ownership(workspace_id.clone(), review()),
            Err(RuntimeError::WorkspaceDepartureOwnerRequired)
        ));
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), review()),
            Err(RuntimeError::WorkspaceDepartureChanged)
        ));
        owner
            .remove_member(workspace_id.clone(), member.identity.device_id().clone())
            .unwrap();
        copy_events(&owner, &member, &workspace_id);
        assert!(matches!(
            member.workspace_ownership(workspace_id.clone(), WorkspaceOwnershipCommand::Status),
            Ok(WorkspaceOwnershipResult::AccessRemoved)
        ));
        assert!(matches!(
            member.workspace_ownership(workspace_id, WorkspaceOwnershipCommand::PrepareDeparture),
            Err(RuntimeError::Authorization(
                AuthorizationError::NotAMember { .. }
            ))
        ));
    }

    #[test]
    fn workspace_ownership_receipt_requires_the_current_grant_and_recipient() {
        let owner_dir = tempfile::tempdir().unwrap();
        let recipient_dir = tempfile::tempdir().unwrap();
        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let recipient = LocalRuntime::open(recipient_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(
            owner
                .create_workspace("Studio", "general")
                .unwrap()
                .workspace_id,
        );
        let other_workspace_id = WorkspaceId(
            owner
                .create_workspace("Other", "general")
                .unwrap()
                .workspace_id,
        );
        let owner_id = owner.identity.device_id().clone();
        let recipient_id = recipient.identity.device_id().clone();
        let invited = owner
            .invite_member(
                workspace_id.clone(),
                recipient_id.clone(),
                WorkspaceRole::Admin,
            )
            .unwrap();
        copy_events(&owner, &recipient, &workspace_id);

        let attempted_grant = recipient.workspace_ownership(
            workspace_id.clone(),
            WorkspaceOwnershipCommand::Grant {
                device_id: owner_id.clone(),
                expected_membership_event_id: EventId(invited.event_id.clone()),
            },
        );
        assert!(matches!(
            attempted_grant,
            Err(RuntimeError::Authorization(
                AuthorizationError::InsufficientRole { .. }
            ))
        ));
        let stale_grant = owner.workspace_ownership(
            workspace_id.clone(),
            WorkspaceOwnershipCommand::Grant {
                device_id: recipient_id.clone(),
                expected_membership_event_id: EventId("obsolete".into()),
            },
        );
        assert!(matches!(
            stale_grant,
            Err(RuntimeError::WorkspaceOwnerCandidateChanged)
        ));

        let WorkspaceOwnershipResult::Grant { grant } = owner
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Grant {
                    device_id: recipient_id.clone(),
                    expected_membership_event_id: EventId(invited.event_id),
                },
            )
            .unwrap()
        else {
            panic!("expected a durable grant");
        };
        let acknowledge = || WorkspaceOwnershipCommand::Acknowledge {
            grant_event_id: grant.grant_event_id.clone(),
        };
        let verify = |receipt| WorkspaceOwnershipCommand::Verify {
            device_id: recipient_id.clone(),
            grant_event_id: grant.grant_event_id.clone(),
            receipt,
        };
        assert!(
            recipient
                .workspace_ownership(workspace_id.clone(), acknowledge())
                .is_err()
        );
        assert!(
            owner
                .workspace_ownership(workspace_id.clone(), acknowledge())
                .is_err()
        );

        copy_events(&owner, &recipient, &workspace_id);
        let WorkspaceOwnershipResult::Acknowledge { receipt, .. } = recipient
            .workspace_ownership(workspace_id.clone(), acknowledge())
            .unwrap()
        else {
            panic!("expected a signed receipt after sync");
        };
        let mut tampered: OwnershipReceipt = serde_json::from_str(&receipt).unwrap();
        tampered.signature[0] ^= 1;
        assert!(matches!(
            owner.workspace_ownership(
                workspace_id.clone(),
                verify(serde_json::to_string(&tampered).unwrap())
            ),
            Err(RuntimeError::WorkspaceOwnerReceiptInvalid)
        ));
        assert!(
            owner
                .workspace_ownership(other_workspace_id, verify(receipt.clone()))
                .is_err()
        );
        assert!(
            owner
                .workspace_ownership(
                    workspace_id.clone(),
                    WorkspaceOwnershipCommand::Verify {
                        device_id: owner_id.clone(),
                        grant_event_id: grant.grant_event_id.clone(),
                        receipt: receipt.clone(),
                    }
                )
                .is_err()
        );
        assert!(
            recipient
                .update_member_role(
                    workspace_id.clone(),
                    owner_id.clone(),
                    WorkspaceRole::Member
                )
                .is_err()
        );
        owner
            .workspace_ownership(workspace_id.clone(), verify(receipt.clone()))
            .unwrap();
        drop(owner);

        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let WorkspaceOwnershipResult::Status {
            primary_owner_device_id,
            outgoing,
            ..
        } = owner
            .workspace_ownership(workspace_id.clone(), WorkspaceOwnershipCommand::Status)
            .unwrap()
        else {
            panic!("expected ownership status after reopening");
        };
        assert_eq!(primary_owner_device_id, Some(owner_id));
        assert!(outgoing[0].acknowledgement_verified);

        let mut extended_receipt: serde_json::Value =
            serde_json::from_str(&receipt).unwrap();
        extended_receipt["futureReceiptExtension"] = serde_json::json!({ "v": 2 });
        assert!(
            owner
                .workspace_ownership(
                    workspace_id.clone(),
                    verify(serde_json::to_string(&extended_receipt).unwrap())
                )
                .is_ok()
        );

        owner
            .update_member_role(
                workspace_id.clone(),
                recipient_id.clone(),
                WorkspaceRole::Admin,
            )
            .unwrap();
        assert!(
            owner
                .workspace_ownership(workspace_id, verify(receipt))
                .is_err()
        );
    }
}
