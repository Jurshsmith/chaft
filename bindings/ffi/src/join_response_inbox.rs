use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_access_queue::{AccessInbox, AccessInboxConfig, AccessQueueError, InboxRecord};
use chaft_net::NetError;
use chaft_net_direct::{JoinResponseInbox, MAX_JOIN_RESPONSE_SUBMISSION_BYTES};
use chaft_runtime::{WorkspaceInviteDenial, WorkspaceInviteResponse};
use chaft_types::COORDINATION_DENIAL_KIND;
use serde::{Deserialize, Serialize};

use crate::{
    envelope::{FfiError, FfiResult, ffi_error, result_envelope},
    id_args::{direct_workspace_id_arg, ffi_device_id_arg},
    input::{KEY_TRANSFER_JSON_MAX_BYTES, read_c_string, read_c_string_with_max_bytes},
};

const JOIN_RESPONSE_INBOX_DIR: &str = "join-response-inbox";
const JOIN_RESPONSE_INBOX_SCHEMA_VERSION: u32 = 1;
pub(crate) const JOIN_RESPONSE_INBOX_ENTRY_MAX_BYTES: usize = KEY_TRANSFER_JSON_MAX_BYTES + 4096;
pub(crate) const JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES: usize = 128;
const JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES: usize = 100;
pub(crate) const JOIN_RESPONSE_INBOX_MAX_ENTRIES: usize = 1024;
const JOIN_RESPONSE_INBOX_SCOPE_MAX_REQUEST_IDS: usize = JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES;
const JOIN_RESPONSE_INBOX_SCOPE_JSON_MAX_BYTES: usize =
    JOIN_RESPONSE_INBOX_SCOPE_MAX_REQUEST_IDS * (JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES + 3) + 2;

#[derive(Debug, Clone)]
pub(crate) struct FileJoinResponseInbox {
    data_dir: PathBuf,
}

impl FileJoinResponseInbox {
    pub(crate) fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }
}

impl JoinResponseInbox for FileJoinResponseInbox {
    fn submit_join_response(
        &self,
        workspace_id: Option<&str>,
        response: Vec<u8>,
    ) -> Result<(), NetError> {
        let response_text = String::from_utf8(response).map_err(|_| {
            NetError::Protocol("join response payload must be UTF-8 JSON".to_owned())
        })?;
        validate_join_response_payload(&response_text)
            .map_err(|error| NetError::Protocol(error.message))?;
        write_join_response_inbox_entry(&self.data_dir, workspace_id, &response_text)
            .map(|_| ())
            .map_err(|error| NetError::Protocol(error.message))
    }

    fn list_join_responses(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let entries = list_join_response_inbox_entries(
            &self.data_dir,
            Some(workspace_id),
            max_entries.min(JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES),
        )
        .map_err(|error| NetError::Protocol(error.message))?;
        Ok(entries
            .into_iter()
            .map(|entry| entry.response_text.into_bytes())
            .collect())
    }

    fn list_join_responses_for_requests(
        &self,
        workspace_id: &str,
        request_ids: &[String],
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        if request_ids.is_empty() || max_entries == 0 {
            return Ok(Vec::new());
        }
        let workspace_id = direct_workspace_id_arg(workspace_id.to_owned())
            .map_err(|error| NetError::Protocol(error.message))?;
        let request_ids = request_ids
            .iter()
            .map(|request_id| {
                let request_id = request_id.trim().to_owned();
                validate_join_response_entry_id(&request_id)
                    .map_err(|error| NetError::Protocol(error.message))?;
                Ok(request_id)
            })
            .collect::<Result<HashSet<_>, NetError>>()?;
        let entries = list_join_response_inbox_entries_matching(
            &self.data_dir,
            max_entries.min(JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES),
            |entry| {
                Ok(entry.workspace_id.as_deref() == Some(workspace_id.as_str())
                    && request_ids.contains(&entry.request_id))
            },
        )
        .map_err(|error| NetError::Protocol(error.message))?;
        Ok(entries
            .into_iter()
            .map(|entry| entry.response_text.into_bytes())
            .collect())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinResponseInboxEntry {
    schema_version: u32,
    entry_id: String,
    request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    received_at_unix_ms: u64,
    response_text: String,
}

impl InboxRecord for JoinResponseInboxEntry {
    fn entry_id(&self) -> &str {
        &self.entry_id
    }

    fn workspace_id(&self) -> Option<&str> {
        self.workspace_id.as_deref()
    }

    fn received_at_unix_ms(&self) -> u64 {
        self.received_at_unix_ms
    }

    fn payload_text(&self) -> &str {
        &self.response_text
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinResponseInboxEntries {
    entries: Vec<JoinResponseInboxEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AcknowledgedJoinResponseInboxEntry {
    entry_id: String,
}

pub(crate) fn runtime_list_join_response_inbox_result(
    data_dir: *const std::ffi::c_char,
    max_entries: usize,
) -> FfiResult<JoinResponseInboxEntries> {
    result_envelope(|| {
        let data_dir = read_c_string(data_dir, "data_dir")?;
        let max_entries = if max_entries == 0 {
            JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES)
        };
        let entries =
            list_join_response_inbox_entries(&PathBuf::from(data_dir), None, max_entries)?;
        Ok(JoinResponseInboxEntries { entries })
    })
}

pub(crate) fn runtime_list_join_response_inbox_scoped_result(
    data_dir: *const std::ffi::c_char,
    local_device_id: *const std::ffi::c_char,
    pending_request_ids_json: *const std::ffi::c_char,
    max_entries: usize,
) -> FfiResult<JoinResponseInboxEntries> {
    result_envelope(|| {
        let data_dir = read_c_string(data_dir, "data_dir")?;
        let local_device_id = ffi_device_id_arg(read_c_string(local_device_id, "device_id")?)?;
        let pending_request_ids_json = read_c_string_with_max_bytes(
            pending_request_ids_json,
            "pending_request_ids_json",
            JOIN_RESPONSE_INBOX_SCOPE_JSON_MAX_BYTES,
            "join_response_inbox_scope_too_large",
            "pending join response request IDs",
        )?;
        let pending_request_ids =
            parse_pending_join_response_request_ids(&pending_request_ids_json)?;
        let max_entries = if max_entries == 0 {
            JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_RESPONSE_INBOX_LIST_MAX_ENTRIES)
        };
        let entries = list_join_response_inbox_entries_matching(
            &PathBuf::from(data_dir),
            max_entries,
            |entry| {
                if !pending_request_ids.contains(&entry.request_id) {
                    return Ok(false);
                }
                let metadata = validate_join_response_payload(&entry.response_text)?;
                Ok(metadata
                    .invitee_device_id
                    .as_deref()
                    .is_none_or(|invitee_device_id| invitee_device_id == local_device_id))
            },
        )?;
        Ok(JoinResponseInboxEntries { entries })
    })
}

pub(crate) fn runtime_stage_join_response_inbox_result(
    data_dir: *const std::ffi::c_char,
    workspace_id: *const std::ffi::c_char,
    response_json: *const std::ffi::c_char,
) -> FfiResult<JoinResponseInboxEntry> {
    result_envelope(|| {
        let data_dir = read_c_string(data_dir, "data_dir")?;
        let workspace_id = read_c_string(workspace_id, "workspace_id")?;
        let response_json = read_c_string(response_json, "response_json")?;
        write_join_response_inbox_entry(
            &PathBuf::from(data_dir),
            Some(&workspace_id),
            &response_json,
        )
    })
}

pub(crate) fn runtime_ack_join_response_inbox_entry_result(
    data_dir: *const std::ffi::c_char,
    entry_id: *const std::ffi::c_char,
) -> FfiResult<AcknowledgedJoinResponseInboxEntry> {
    result_envelope(|| {
        let data_dir = read_c_string(data_dir, "data_dir")?;
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_join_response_entry_id(&entry_id)?;
        let inbox =
            open_join_response_inbox(Path::new(&data_dir), "join_response_inbox_ack_failed")?;
        inbox
            .ack(&entry_id)
            .map_err(|error| map_queue_error(error, "join_response_inbox_ack_failed"))?;
        Ok(AcknowledgedJoinResponseInboxEntry { entry_id })
    })
}

fn open_join_response_inbox(
    data_dir: &Path,
    io_code: &'static str,
) -> Result<AccessInbox, FfiError> {
    AccessInbox::new(
        data_dir,
        AccessInboxConfig {
            dir_name: JOIN_RESPONSE_INBOX_DIR,
            max_entries: JOIN_RESPONSE_INBOX_MAX_ENTRIES,
            max_entry_bytes: JOIN_RESPONSE_INBOX_ENTRY_MAX_BYTES,
            max_entry_id_bytes: JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES,
        },
    )
    .map_err(|error| map_queue_error(error, io_code))
}

fn write_join_response_inbox_entry(
    data_dir: &Path,
    workspace_id: Option<&str>,
    response_text: &str,
) -> Result<JoinResponseInboxEntry, FfiError> {
    let metadata = validate_join_response_payload(response_text)?;
    let workspace_id = resolve_join_response_workspace_id(workspace_id, metadata.workspace_id)?;
    let entry_id = metadata.entry_id;
    let inbox = open_join_response_inbox(data_dir, "join_response_inbox_write_failed")?;

    inbox
        .submit(
            &entry_id,
            workspace_id.as_deref(),
            response_text,
            || {
                Ok(JoinResponseInboxEntry {
                    schema_version: JOIN_RESPONSE_INBOX_SCHEMA_VERSION,
                    entry_id: entry_id.clone(),
                    request_id: metadata.request_id.clone(),
                    workspace_id: workspace_id.clone(),
                    received_at_unix_ms: current_unix_ms(),
                    response_text: response_text.to_owned(),
                })
            },
            validate_for_queue,
        )
        .map_err(|error| map_write_error(error, &entry_id))
}

fn list_join_response_inbox_entries(
    data_dir: &Path,
    workspace_id: Option<&str>,
    max_entries: usize,
) -> Result<Vec<JoinResponseInboxEntry>, FfiError> {
    let workspace_id = workspace_id.map(str::trim);
    list_join_response_inbox_entries_matching(data_dir, max_entries, |entry| {
        Ok(workspace_id
            .is_none_or(|workspace_id| entry.workspace_id.as_deref() == Some(workspace_id)))
    })
}

fn list_join_response_inbox_entries_matching(
    data_dir: &Path,
    max_entries: usize,
    mut matches: impl FnMut(&JoinResponseInboxEntry) -> Result<bool, FfiError>,
) -> Result<Vec<JoinResponseInboxEntry>, FfiError> {
    if max_entries == 0 {
        return Ok(Vec::new());
    }
    let inbox = open_join_response_inbox(data_dir, "join_response_inbox_read_failed")?;
    inbox
        .list_matching(max_entries, validate_for_queue, |entry| {
            matches(entry).map_err(|error| AccessQueueError::InvalidEntry {
                code: error.code,
                message: error.message,
            })
        })
        .map_err(|error| map_queue_error(error, "join_response_inbox_read_failed"))
}

fn validate_for_queue(entry: &JoinResponseInboxEntry) -> Result<(), AccessQueueError> {
    validate_join_response_inbox_entry(entry).map_err(|error| AccessQueueError::InvalidEntry {
        code: error.code,
        message: error.message,
    })
}

fn map_write_error(error: AccessQueueError, entry_id: &str) -> FfiError {
    match error {
        AccessQueueError::EntryConflict { .. } => ffi_error(
            "join_response_inbox_entry_conflict",
            format!("join response inbox entry {entry_id} conflicts with an existing response"),
        ),
        other => map_queue_error(other, "join_response_inbox_write_failed"),
    }
}

fn map_queue_error(error: AccessQueueError, default_code: &'static str) -> FfiError {
    match error {
        AccessQueueError::EmptyEntryId => ffi_error(
            "join_response_entry_id_required",
            "join response entry ID is required",
        ),
        AccessQueueError::InvalidEntryId => ffi_error(
            "join_response_entry_id_invalid",
            "join response entry ID is invalid",
        ),
        AccessQueueError::EntryTooLarge { actual_bytes, .. } => ffi_error(
            "join_response_inbox_entry_too_large",
            format!("join response inbox entry is too large: {actual_bytes} bytes"),
        ),
        AccessQueueError::QueueFull { .. } => ffi_error(
            "join_response_inbox_full",
            "join response inbox is full and has no valid entry to prune",
        ),
        AccessQueueError::InvalidEntry { code, message } => ffi_error(code, message),
        other => ffi_error(default_code, other.to_string()),
    }
}

fn validate_join_response_inbox_entry(entry: &JoinResponseInboxEntry) -> Result<(), FfiError> {
    if entry.schema_version != JOIN_RESPONSE_INBOX_SCHEMA_VERSION {
        return Err(ffi_error(
            "join_response_inbox_schema_unsupported",
            format!(
                "join response inbox entry schema {} is unsupported",
                entry.schema_version
            ),
        ));
    }
    validate_join_response_entry_id(&entry.entry_id)?;
    validate_join_response_entry_id(&entry.request_id)?;
    if let Some(workspace_id) = &entry.workspace_id {
        direct_workspace_id_arg(workspace_id.clone())?;
    }
    let metadata = validate_join_response_payload(&entry.response_text)?;
    if metadata.request_id != entry.request_id || metadata.entry_id != entry.entry_id {
        return Err(ffi_error(
            "join_response_inbox_payload_id_mismatch",
            "join response payload request ID must match the inbox entry",
        ));
    }
    if metadata.workspace_id != entry.workspace_id {
        return Err(ffi_error(
            "join_response_inbox_payload_workspace_mismatch",
            "join response payload workspace must match the inbox entry",
        ));
    }
    Ok(())
}

pub(crate) struct JoinResponseMetadata {
    pub(crate) request_id: String,
    entry_id: String,
    pub(crate) workspace_id: Option<String>,
    invitee_device_id: Option<String>,
}

pub(crate) fn validate_join_response_payload(
    response_text: &str,
) -> Result<JoinResponseMetadata, FfiError> {
    if response_text.trim().is_empty() {
        return Err(ffi_error(
            "join_response_payload_empty",
            "join response payload is empty",
        ));
    }
    if response_text.len() > MAX_JOIN_RESPONSE_SUBMISSION_BYTES {
        return Err(ffi_error(
            "join_response_payload_too_large",
            format!(
                "join response payload is too large: {} bytes",
                response_text.len()
            ),
        ));
    }
    let value = serde_json::from_str::<serde_json::Value>(response_text).map_err(|error| {
        ffi_error(
            "join_response_payload_invalid",
            format!("join response payload is not valid JSON: {error}"),
        )
    })?;
    let object = value.as_object().ok_or_else(|| {
        ffi_error(
            "join_response_payload_invalid",
            "join response payload must be a JSON object",
        )
    })?;
    let kind = object
        .get("kind")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .ok_or_else(|| {
            ffi_error(
                "join_response_payload_invalid",
                "join response payload kind is required",
            )
        })?;
    if kind != "chaft.workspace-invite.v1"
        && kind != "chaft.workspace-invite-response.v1"
        && kind != "chaft.workspace-join-response.v1"
        && kind != COORDINATION_DENIAL_KIND
    {
        return Err(ffi_error(
            "join_response_payload_invalid",
            "join response payload kind is unsupported",
        ));
    }
    if object.get("schemaVersion").and_then(|value| value.as_u64()) != Some(1) {
        return Err(ffi_error(
            "join_response_payload_invalid",
            "join response payload schema version must be 1",
        ));
    }
    let workspace_id = object
        .get("workspaceId")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ffi_error(
                "join_response_workspace_id_required",
                "join response payload must include workspaceId",
            )
        })?
        .to_owned();
    direct_workspace_id_arg(workspace_id.clone())?;
    let mut invitee_device_id = None;
    let mut denial_entry_id = None;
    if kind == "chaft.workspace-invite.v1" {
        for field in ["inviteId", "inviteeDeviceId", "role"] {
            if object
                .get(field)
                .and_then(|value| value.as_str())
                .map(str::trim)
                .is_none_or(str::is_empty)
            {
                return Err(ffi_error(
                    "join_response_payload_invalid",
                    format!("legacy invite response payload must include {field}"),
                ));
            }
        }
        let invitee = object
            .get("inviteeDeviceId")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ffi_error(
                    "join_response_payload_invalid",
                    "legacy invite response payload must include inviteeDeviceId",
                )
            })?;
        invitee_device_id = Some(ffi_device_id_arg(invitee.to_owned())?);
    }
    if kind == "chaft.workspace-invite-response.v1" {
        let response =
            serde_json::from_value::<WorkspaceInviteResponse>(value.clone()).map_err(|error| {
                ffi_error(
                    "join_response_payload_invalid",
                    format!("secure invite response payload is incomplete: {error}"),
                )
            })?;
        if response.request_id().trim().is_empty()
            || response.workspace_id().trim().is_empty()
            || response.invitee_device_id().trim().is_empty()
            || response.responder_signature.trim().is_empty()
        {
            return Err(ffi_error(
                "join_response_payload_invalid",
                "secure invite response payload is incomplete",
            ));
        }
        invitee_device_id = Some(ffi_device_id_arg(response.invitee_device_id().to_owned())?);
    }
    if kind == COORDINATION_DENIAL_KIND {
        let denial = serde_json::from_value::<WorkspaceInviteDenial>(value.clone())
            .map_err(|_| ffi_error("join_response_payload_invalid", "invalid invite denial"))?;
        let digest = denial.transport_digest().map_err(|_| {
            ffi_error(
                "join_response_payload_invalid",
                "invalid invite denial scope",
            )
        })?;
        invitee_device_id = Some(ffi_device_id_arg(denial.invitee_device_id().to_owned())?);
        // Unverified denial artifacts must not occupy the response slot.
        denial_entry_id = Some(format!("denial-{digest}"));
    }
    if kind == "chaft.workspace-join-response.v1" {
        let resolution = object
            .get("resolution")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ffi_error(
                    "join_response_resolution_required",
                    "join response payload must include resolution",
                )
            })?;
        if !matches!(resolution, "approved" | "declined" | "revoked") {
            return Err(ffi_error(
                "join_response_resolution_invalid",
                "join response payload resolution is unsupported",
            ));
        }
    }
    let request_id = object
        .get("requestId")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ffi_error(
                "join_response_request_id_required",
                "join response payload must include requestId",
            )
        })?
        .to_owned();
    validate_join_response_entry_id(&request_id)?;
    Ok(JoinResponseMetadata {
        entry_id: denial_entry_id.unwrap_or_else(|| request_id.clone()),
        request_id,
        workspace_id: Some(workspace_id),
        invitee_device_id,
    })
}

fn parse_pending_join_response_request_ids(value: &str) -> Result<HashSet<String>, FfiError> {
    let request_ids = serde_json::from_str::<Vec<String>>(value).map_err(|error| {
        ffi_error(
            "join_response_inbox_scope_invalid",
            format!("pending join response request IDs must be a JSON string array: {error}"),
        )
    })?;
    if request_ids.len() > JOIN_RESPONSE_INBOX_SCOPE_MAX_REQUEST_IDS {
        return Err(ffi_error(
            "join_response_inbox_scope_too_many_request_ids",
            format!(
                "pending join response request IDs exceed the maximum of {JOIN_RESPONSE_INBOX_SCOPE_MAX_REQUEST_IDS}"
            ),
        ));
    }
    request_ids
        .into_iter()
        .map(|request_id| {
            let request_id = request_id.trim().to_owned();
            validate_join_response_entry_id(&request_id)?;
            Ok(request_id)
        })
        .collect()
}

fn resolve_join_response_workspace_id(
    transport_workspace_id: Option<&str>,
    payload_workspace_id: Option<String>,
) -> Result<Option<String>, FfiError> {
    let transport_workspace_id = transport_workspace_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .map(direct_workspace_id_arg)
        .transpose()?;
    if let (Some(transport_workspace_id), Some(payload_workspace_id)) =
        (&transport_workspace_id, &payload_workspace_id)
        && transport_workspace_id != payload_workspace_id
    {
        return Err(ffi_error(
            "join_response_workspace_id_mismatch",
            "join response transport workspace does not match its payload",
        ));
    }
    Ok(transport_workspace_id.or(payload_workspace_id))
}

pub(crate) fn validate_join_response_entry_id(entry_id: &str) -> Result<(), FfiError> {
    if entry_id.is_empty() {
        return Err(ffi_error(
            "join_response_entry_id_required",
            "join response entry ID is required",
        ));
    }
    if entry_id.len() > JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES
        || !entry_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(ffi_error(
            "join_response_entry_id_invalid",
            "join response entry ID is invalid",
        ));
    }
    Ok(())
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_denial_does_not_occupy_the_grant_response_slot() {
        let profile = tempfile::tempdir().unwrap();
        let workspace_id = "workspace-unit";
        let request_id = "request-unit";
        let proof = serde_json::json!({
            "kind": COORDINATION_DENIAL_KIND,
            "schemaVersion": 1,
            "reason": "revoked",
            "deniedAtMs": 1,
            "coordinatorSignature": "unverified",
            "claim": {
                "workspaceId": workspace_id,
                "requestId": request_id,
                "inviteId": "invite-unit",
                "claimantDeviceId": "device-unit",
                "claimantPublicKey": "",
                "responsePublicKey": "",
                "requestDigest": "",
            },
        });
        let denial = serde_json::json!({
            "kind": COORDINATION_DENIAL_KIND,
            "schemaVersion": 1,
            "workspaceId": workspace_id,
            "requestId": request_id,
            "inviteId": "invite-unit",
            "inviteeDeviceId": "device-unit",
            "createdAt": "1970-01-01T00:00:00.001Z",
            "proof": proof,
        });
        let approval = serde_json::json!({
            "kind": "chaft.workspace-join-response.v1",
            "schemaVersion": 1,
            "workspaceId": workspace_id,
            "requestId": request_id,
            "resolution": "approved",
        });
        let inbox = FileJoinResponseInbox::new(profile.path());
        inbox
            .submit_join_response(Some(workspace_id), denial.to_string().into_bytes())
            .unwrap();
        inbox
            .submit_join_response(Some(workspace_id), approval.to_string().into_bytes())
            .unwrap();

        let responses = inbox
            .list_join_responses_for_requests(workspace_id, &[request_id.to_owned()], 2)
            .unwrap();
        assert_eq!(responses.len(), 2);
        assert!(responses.contains(&denial.to_string().into_bytes()));
        assert!(responses.contains(&approval.to_string().into_bytes()));
    }
}
