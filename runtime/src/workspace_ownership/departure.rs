use chaft_identity::verify_device_detached_signature_v2;
use chaft_types::{DeviceId, EventId, WorkspaceId};
use serde::{Deserialize, Serialize};

use super::WorkspaceOwnershipResult;
use crate::{LocalRuntime, RuntimeError, WorkspaceWriteContext, now_unix_ms};

const DEPARTURE_DOMAIN: &str = "workspace.device-departure-request.v1";
const DEPARTURE_VERSION: u32 = 1;
const DEPARTURE_MAX_BYTES: usize = 4096;
const DEPARTURE_LIFETIME_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const MAX_CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;

// Signatures cover the re-serialized payload, so inner signed fields must remain closed.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DeparturePayload {
    workspace_id: WorkspaceId,
    primary_owner_device_id: DeviceId,
    device_id: DeviceId,
    membership_event_id: EventId,
    issued_at_ms: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DepartureRequest {
    version: u32,
    payload: DeparturePayload,
    public_key: [u8; 32],
    signature: Vec<u8>,
}

impl LocalRuntime {
    pub(super) fn prepare_workspace_departure(
        &self,
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
    ) -> Result<WorkspaceOwnershipResult, RuntimeError> {
        let device_id = self.identity.device_id();
        let access = context.state.access_index();
        let primary_owner_device_id = access
            .effective_root_owner_device_id()
            .ok_or(RuntimeError::WorkspaceDepartureChanged)?;
        if primary_owner_device_id == device_id {
            return Err(RuntimeError::WorkspacePrimaryOwnerCannotDepart);
        }
        let member = context
            .state
            .members
            .get(device_id)
            .ok_or(RuntimeError::WorkspaceDepartureChanged)?;
        let payload = DeparturePayload {
            workspace_id: workspace_id.clone(),
            primary_owner_device_id: primary_owner_device_id.clone(),
            device_id: device_id.clone(),
            membership_event_id: member.membership_event_id.clone(),
            issued_at_ms: now_unix_ms(),
        };
        let signature = self
            .identity
            .sign_detached_v2(DEPARTURE_DOMAIN, &serde_json::to_vec(&payload)?);
        let request = serde_json::to_string(&DepartureRequest {
            version: DEPARTURE_VERSION,
            payload,
            public_key: self.identity.verifying_key_bytes(),
            signature,
        })?;
        if request.len() > DEPARTURE_MAX_BYTES {
            return Err(RuntimeError::WorkspaceDepartureInvalid);
        }
        Ok(WorkspaceOwnershipResult::PrepareDeparture {
            request,
            primary_owner_device_id: primary_owner_device_id.clone(),
        })
    }

    pub(super) fn review_workspace_departure(
        &self,
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        request: &str,
    ) -> Result<WorkspaceOwnershipResult, RuntimeError> {
        let local_device_id = self.identity.device_id();
        let access = context.state.access_index();
        if access.effective_root_owner_device_id() != Some(local_device_id) {
            return Err(RuntimeError::WorkspaceDepartureOwnerRequired);
        }
        let payload = verify_departure_request(workspace_id, request)?;
        if payload.primary_owner_device_id != *local_device_id
            || payload.device_id == *local_device_id
            || !context
                .state
                .members
                .get(&payload.device_id)
                .is_some_and(|member| member.membership_event_id == payload.membership_event_id)
        {
            return Err(RuntimeError::WorkspaceDepartureChanged);
        }
        access.authorize_member_removal(local_device_id, &payload.device_id)?;
        Ok(WorkspaceOwnershipResult::ReviewDeparture {
            device_id: payload.device_id,
            membership_event_id: payload.membership_event_id,
        })
    }
}

fn verify_departure_request(
    workspace_id: &WorkspaceId,
    request: &str,
) -> Result<DeparturePayload, RuntimeError> {
    if request.len() > DEPARTURE_MAX_BYTES {
        return Err(RuntimeError::WorkspaceDepartureInvalid);
    }
    let request: DepartureRequest =
        serde_json::from_str(request).map_err(|_| RuntimeError::WorkspaceDepartureInvalid)?;
    let payload = request.payload;
    if request.version != DEPARTURE_VERSION || payload.workspace_id != *workspace_id {
        return Err(RuntimeError::WorkspaceDepartureInvalid);
    }
    verify_device_detached_signature_v2(
        &payload.device_id,
        &request.public_key,
        DEPARTURE_DOMAIN,
        &serde_json::to_vec(&payload)?,
        &request.signature,
    )
    .map_err(|_| RuntimeError::WorkspaceDepartureInvalid)?;
    let now = now_unix_ms();
    if payload.issued_at_ms > now.saturating_add(MAX_CLOCK_SKEW_MS)
        || now.saturating_sub(payload.issued_at_ms) > DEPARTURE_LIFETIME_MS
    {
        return Err(RuntimeError::WorkspaceDepartureExpired);
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn departure_requests_reject_tampering_and_out_of_window_signatures() {
        let directory = tempfile::tempdir().unwrap();
        let runtime = LocalRuntime::open(directory.path(), None).unwrap();
        let workspace_id = WorkspaceId("wrk_studio".into());
        let now = now_unix_ms();
        let mut request = DepartureRequest {
            version: DEPARTURE_VERSION,
            payload: DeparturePayload {
                workspace_id: workspace_id.clone(),
                primary_owner_device_id: DeviceId("dev_primary".into()),
                device_id: runtime.identity.device_id().clone(),
                membership_event_id: EventId("evt_membership".into()),
                issued_at_ms: now,
            },
            public_key: runtime.identity.verifying_key_bytes(),
            signature: Vec::new(),
        };
        let sign = |request: &mut DepartureRequest| {
            request.signature = runtime.identity.sign_detached_v2(
                DEPARTURE_DOMAIN,
                &serde_json::to_vec(&request.payload).unwrap(),
            );
        };
        let verify = |request: &DepartureRequest| {
            verify_departure_request(&workspace_id, &serde_json::to_string(request).unwrap())
        };
        sign(&mut request);
        assert!(verify(&request).is_ok());
        let mut with_outer_extension = serde_json::to_value(&request).unwrap();
        with_outer_extension["futureEnvelopeHint"] = serde_json::json!("v2-hint");
        assert!(
            verify_departure_request(
                &workspace_id,
                &serde_json::to_string(&with_outer_extension).unwrap(),
            )
            .is_ok()
        );
        request.payload.primary_owner_device_id = DeviceId("dev_other".into());
        assert!(matches!(
            verify(&request),
            Err(RuntimeError::WorkspaceDepartureInvalid)
        ));

        request.payload.issued_at_ms = now.saturating_sub(DEPARTURE_LIFETIME_MS + 1000);
        sign(&mut request);
        assert!(matches!(
            verify(&request),
            Err(RuntimeError::WorkspaceDepartureExpired)
        ));

        request.payload.issued_at_ms = now + MAX_CLOCK_SKEW_MS + 1000;
        sign(&mut request);
        assert!(matches!(
            verify(&request),
            Err(RuntimeError::WorkspaceDepartureExpired)
        ));
        assert!(matches!(
            verify_departure_request(&workspace_id, &" ".repeat(DEPARTURE_MAX_BYTES + 1)),
            Err(RuntimeError::WorkspaceDepartureInvalid)
        ));
    }
}
