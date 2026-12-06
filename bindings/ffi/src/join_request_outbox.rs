use std::{
    ffi::c_char,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_access_queue::{
    AccessOutbox, AccessOutboxConfig, AccessQueueError, OutboxRecord, OutboxStatus,
};
use chaft_net_direct::MAX_JOIN_REQUEST_SUBMISSION_BYTES;
use chaft_net_iroh::IrohTransport;
use chaft_runtime::WorkspaceInviteClaim;
use chaft_types::{DEVICE_DISPLAY_NAME_MAX_BYTES, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{
    envelope::{FfiError, FfiResult, ffi_error, result_envelope},
    id_args::direct_workspace_id_arg,
    input::{optional_c_string, read_c_string, read_c_string_with_max_bytes},
    peer_endpoint::direct_peer_address,
    worker::{run_network_future, run_on_worker_thread},
};

const JOIN_REQUEST_OUTBOX_DIR: &str = "join-request-outbox";
const JOIN_REQUEST_OUTBOX_SCHEMA_VERSION: u32 = 1;
const JOIN_REQUEST_OUTBOX_ENTRY_MAX_BYTES: usize = 48 * 1024;
const JOIN_REQUEST_OUTBOX_ENTRY_ID_MAX_BYTES: usize = 128;
const JOIN_REQUEST_OUTBOX_ERROR_MAX_BYTES: usize = 512;
const JOIN_REQUEST_OUTBOX_LIST_MAX_ENTRIES: usize = 100;
const JOIN_REQUEST_OUTBOX_MAX_ENTRIES: usize = 1024;
const JOIN_REQUEST_OUTBOX_MAX_RETRY_DELAY_MS: u64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinRequestOutboxEntry {
    schema_version: u32,
    entry_id: String,
    request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    peer_endpoint: Option<String>,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_attempt_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delivered_at_unix_ms: Option<u64>,
    #[serde(default)]
    attempt_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_attempt_after_unix_ms: Option<u64>,
    status: OutboxStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    request_text: String,
}

impl OutboxRecord for JoinRequestOutboxEntry {
    fn entry_id(&self) -> &str {
        &self.entry_id
    }

    fn status(&self) -> OutboxStatus {
        self.status
    }

    fn set_status(&mut self, status: OutboxStatus) {
        self.status = status;
    }

    fn created_at_unix_ms(&self) -> u64 {
        self.created_at_unix_ms
    }

    fn updated_at_unix_ms(&self) -> u64 {
        self.updated_at_unix_ms
    }

    fn is_due(&self, now_unix_ms: u64) -> bool {
        is_join_request_outbox_entry_due(self, now_unix_ms)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QueuedJoinRequestOutboxEntry {
    entry: JoinRequestOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinRequestOutboxEntries {
    entries: Vec<JoinRequestOutboxEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarkedJoinRequestOutboxEntry {
    entry: JoinRequestOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SubmittedJoinRequestOutboxEntry {
    entry: JoinRequestOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AcknowledgedJoinRequestOutboxEntry {
    entry_id: String,
}

pub(crate) fn runtime_queue_join_request_outbox_result(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    request_json: *const c_char,
) -> FfiResult<QueuedJoinRequestOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let peer_endpoint = optional_c_string(peer_endpoint, "peer_endpoint")?
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if let Some(peer_endpoint) = &peer_endpoint {
            direct_peer_address(peer_endpoint.clone())?;
        }
        let workspace_id = optional_c_string(workspace_id, "workspace_id")?
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(direct_workspace_id_arg)
            .transpose()?;
        let request_text = read_c_string_with_max_bytes(
            request_json,
            "request_json",
            MAX_JOIN_REQUEST_SUBMISSION_BYTES,
            "join_request_too_large",
            "join request",
        )?;
        let metadata = validated_join_request_metadata(&request_text)?;
        if workspace_id.is_some()
            && metadata.workspace_id.is_some()
            && workspace_id != metadata.workspace_id
        {
            return Err(ffi_error(
                "join_request_workspace_id_mismatch",
                "join request payload workspace ID must match the requested workspace",
            ));
        }
        let workspace_id = workspace_id
            .or(metadata.workspace_id)
            .map(direct_workspace_id_arg)
            .transpose()?;
        let entry = queue_join_request_outbox_entry(
            &data_dir,
            peer_endpoint,
            workspace_id,
            metadata.request_id,
            request_text,
        )?;
        Ok(QueuedJoinRequestOutboxEntry { entry })
    })
}

pub(crate) fn runtime_list_join_request_outbox_result(
    data_dir: *const c_char,
    max_entries: usize,
) -> FfiResult<JoinRequestOutboxEntries> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let max_entries = if max_entries == 0 {
            JOIN_REQUEST_OUTBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_REQUEST_OUTBOX_LIST_MAX_ENTRIES)
        };
        let outbox = open_join_request_outbox(&data_dir, "join_request_outbox_read_failed")?;
        let entries = outbox
            .list(max_entries, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_request_outbox_read_failed"))?;
        Ok(JoinRequestOutboxEntries { entries })
    })
}

pub(crate) fn runtime_list_due_join_request_outbox_result(
    data_dir: *const c_char,
    max_entries: usize,
) -> FfiResult<JoinRequestOutboxEntries> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let max_entries = if max_entries == 0 {
            JOIN_REQUEST_OUTBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_REQUEST_OUTBOX_LIST_MAX_ENTRIES)
        };
        let now = current_unix_ms();
        let outbox = open_join_request_outbox(&data_dir, "join_request_outbox_read_failed")?;
        let entries = outbox
            .list_due(now, max_entries, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_request_outbox_read_failed"))?;
        Ok(JoinRequestOutboxEntries { entries })
    })
}

pub(crate) fn runtime_mark_join_request_outbox_entry_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
    status: *const c_char,
    error: *const c_char,
) -> FfiResult<MarkedJoinRequestOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_outbox_entry_id(&entry_id)?;
        let status = outbox_status_arg(&read_c_string(status, "status")?)?;
        let error = optional_outbox_error(error)?;
        let entry = mark_join_request_outbox_entry(&data_dir, &entry_id, None, status, error)?;
        Ok(MarkedJoinRequestOutboxEntry { entry })
    })
}

pub(crate) fn runtime_submit_join_request_outbox_entry_direct_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> FfiResult<SubmittedJoinRequestOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_outbox_entry_id(&entry_id)?;
        let outbox = open_join_request_outbox(&data_dir, "join_request_outbox_read_failed")?;
        let with_gen = outbox
            .read_with_gen(&entry_id, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_request_outbox_read_failed"))?;
        let entry = with_gen.entry;
        let payload_gen = with_gen.payload_gen;
        if entry.status == OutboxStatus::Acknowledged {
            return Err(ffi_error(
                "join_request_outbox_entry_acknowledged",
                "join request outbox entry is already acknowledged",
            ));
        }
        let now = current_unix_ms();
        let parsed_invite = serde_json::from_str::<WorkspaceInviteClaim>(&entry.request_text).ok();
        let peers = if let Some(routes) = parsed_invite
            .as_ref()
            .and_then(WorkspaceInviteClaim::peer_sharing_routes)
        {
            let mut endpoints = std::collections::BTreeSet::new();
            let peers = routes
                .iter()
                .take(8)
                .filter(|route| u64::try_from(route.expires_at_ms).is_ok_and(|expiry| expiry > now))
                .filter(|route| endpoints.insert(route.endpoint.as_str()))
                .filter_map(|route| direct_peer_address(route.endpoint.clone()).ok())
                .collect::<Vec<_>>();
            if peers.is_empty() {
                return Err(ffi_error(
                    "join_request_outbox_peer_endpoint_required",
                    "No current teammate address is available for this invite.",
                ));
            }
            peers
        } else {
            vec![direct_peer_address(
                entry.peer_endpoint.clone().ok_or_else(|| {
                    ffi_error(
                        "join_request_outbox_peer_endpoint_required",
                        "queued join request has no peer endpoint",
                    )
                })?,
            )?]
        };
        let workspace_id = entry.workspace_id.clone().map(WorkspaceId);
        let request_bytes = entry.request_text.into_bytes();

        run_on_worker_thread(move || {
            let submit_result = run_network_future(async move {
                let mut submissions = tokio::task::JoinSet::new();
                for peer in peers {
                    let transport = IrohTransport::shared_from_environment();
                    let workspace_id = workspace_id.clone();
                    let request_bytes = request_bytes.clone();
                    submissions.spawn(async move {
                        transport
                            .submit_join_request(&peer, workspace_id.as_ref(), request_bytes)
                            .await
                            .map_err(|error| error.to_string())
                    });
                }
                // A transport acknowledgement only means that a peer stored the
                // request. Let all candidate peers finish so a non-authorizing
                // peer can't keep an otherwise reachable workspace from joining.
                let mut delivered = false;
                let mut message = "No reachable teammate accepted delivery.".to_owned();
                while let Some(result) = submissions.join_next().await {
                    match result {
                        Ok(Ok(())) => delivered = true,
                        Ok(Err(error)) => message = error,
                        Err(error) => message = error.to_string(),
                    }
                }
                if delivered { Ok(()) } else { Err(message) }
            })?;
            let entry = match submit_result {
                Ok(()) => mark_join_request_outbox_entry(
                    &data_dir,
                    &entry_id,
                    Some(payload_gen),
                    OutboxStatus::Delivered,
                    None,
                )?,
                Err(error) => {
                    let message = error.to_string();
                    let _ = mark_join_request_outbox_entry(
                        &data_dir,
                        &entry_id,
                        Some(payload_gen),
                        OutboxStatus::Failed,
                        Some(message.clone()),
                    );
                    return Err(ffi_error("runtime_submit_join_request_failed", message));
                }
            };
            Ok(SubmittedJoinRequestOutboxEntry { entry })
        })
    })
}

pub(crate) fn runtime_ack_join_request_outbox_entry_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> FfiResult<AcknowledgedJoinRequestOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_outbox_entry_id(&entry_id)?;
        let outbox = open_join_request_outbox(&data_dir, "join_request_outbox_ack_failed")?;
        outbox
            .ack(&entry_id)
            .map_err(|error| map_queue_error(error, "join_request_outbox_ack_failed"))?;
        Ok(AcknowledgedJoinRequestOutboxEntry { entry_id })
    })
}

fn open_join_request_outbox(
    data_dir: &Path,
    io_code: &'static str,
) -> Result<AccessOutbox, FfiError> {
    AccessOutbox::new(
        data_dir,
        AccessOutboxConfig {
            dir_name: JOIN_REQUEST_OUTBOX_DIR,
            max_entries: JOIN_REQUEST_OUTBOX_MAX_ENTRIES,
            max_entry_bytes: JOIN_REQUEST_OUTBOX_ENTRY_MAX_BYTES,
            max_entry_id_bytes: JOIN_REQUEST_OUTBOX_ENTRY_ID_MAX_BYTES,
            quarantine_invalid: true,
        },
    )
    .map_err(|error| map_queue_error(error, io_code))
}

fn queue_join_request_outbox_entry(
    data_dir: &Path,
    peer_endpoint: Option<String>,
    workspace_id: Option<String>,
    request_id: String,
    request_text: String,
) -> Result<JoinRequestOutboxEntry, FfiError> {
    validate_outbox_entry_id(&request_id)?;
    let outbox = open_join_request_outbox(data_dir, "join_request_outbox_write_failed")?;
    let now = current_unix_ms();
    let queued = outbox
        .queue(
            &request_id,
            |existing| {
                Ok(JoinRequestOutboxEntry {
                    schema_version: JOIN_REQUEST_OUTBOX_SCHEMA_VERSION,
                    entry_id: request_id.clone(),
                    request_id: request_id.clone(),
                    workspace_id,
                    peer_endpoint,
                    created_at_unix_ms: existing
                        .map(|entry| entry.created_at_unix_ms)
                        .unwrap_or(now),
                    updated_at_unix_ms: now,
                    last_attempt_at_unix_ms: None,
                    delivered_at_unix_ms: None,
                    attempt_count: 0,
                    next_attempt_after_unix_ms: None,
                    status: OutboxStatus::Pending,
                    error: None,
                    request_text,
                })
            },
            validate_for_queue,
        )
        .map_err(|error| map_queue_error(error, "join_request_outbox_write_failed"))?;
    Ok(queued.entry)
}

fn mark_join_request_outbox_entry(
    data_dir: &Path,
    entry_id: &str,
    expected_gen: Option<u64>,
    status: OutboxStatus,
    error: Option<String>,
) -> Result<JoinRequestOutboxEntry, FfiError> {
    let outbox = open_join_request_outbox(data_dir, "join_request_outbox_write_failed")?;
    let now = current_unix_ms();
    let marked = outbox
        .mark(
            entry_id,
            expected_gen,
            |entry: &mut JoinRequestOutboxEntry| {
                entry.status = status;
                entry.updated_at_unix_ms = now;
                if matches!(status, OutboxStatus::Delivered | OutboxStatus::Failed) {
                    entry.attempt_count = entry.attempt_count.saturating_add(1);
                    entry.last_attempt_at_unix_ms = Some(now);
                }
                if status == OutboxStatus::Delivered {
                    entry.delivered_at_unix_ms = Some(now);
                    entry.next_attempt_after_unix_ms = None;
                    entry.error = None;
                } else if status == OutboxStatus::Failed {
                    entry.next_attempt_after_unix_ms =
                        Some(now.saturating_add(join_request_retry_delay_ms(entry.attempt_count)));
                    entry.error = error;
                } else {
                    entry.next_attempt_after_unix_ms = None;
                    entry.error = None;
                }
                Ok(())
            },
            validate_for_queue,
        )
        .map_err(|error| map_queue_error(error, "join_request_outbox_write_failed"))?;
    Ok(marked.entry)
}

fn validate_for_queue(entry: &JoinRequestOutboxEntry) -> Result<(), AccessQueueError> {
    validate_join_request_outbox_entry(entry).map_err(|error| AccessQueueError::InvalidEntry {
        code: error.code,
        message: error.message,
    })
}

fn map_queue_error(error: AccessQueueError, default_code: &'static str) -> FfiError {
    match error {
        AccessQueueError::EmptyEntryId => ffi_error(
            "join_request_outbox_entry_id_required",
            "join request outbox entry ID is required",
        ),
        AccessQueueError::InvalidEntryId => ffi_error(
            "join_request_outbox_entry_id_invalid",
            "join request outbox entry ID is invalid",
        ),
        AccessQueueError::EntryNotFound { .. } => ffi_error(
            "join_request_outbox_read_failed",
            "join request outbox entry was not found",
        ),
        AccessQueueError::EntryAlreadyAcknowledged { .. } => ffi_error(
            "join_request_outbox_entry_acknowledged",
            "join request outbox entry is already acknowledged",
        ),
        AccessQueueError::StaleGeneration { .. } => ffi_error(
            "join_request_outbox_entry_stale",
            "join request outbox entry was superseded before delivery completed",
        ),
        AccessQueueError::QueueFull { .. } => ffi_error(
            "join_request_outbox_full",
            "join request outbox is full of active entries",
        ),
        AccessQueueError::EntryTooLarge { actual_bytes, .. } => ffi_error(
            "join_request_outbox_entry_too_large",
            format!("join request outbox entry is too large: {actual_bytes} bytes"),
        ),
        AccessQueueError::InvalidEntry { code, message } => ffi_error(code, message),
        other => ffi_error(default_code, other.to_string()),
    }
}

fn validate_join_request_outbox_entry(entry: &JoinRequestOutboxEntry) -> Result<(), FfiError> {
    if entry.schema_version != JOIN_REQUEST_OUTBOX_SCHEMA_VERSION {
        return Err(ffi_error(
            "join_request_outbox_schema_unsupported",
            format!(
                "join request outbox entry schema {} is unsupported",
                entry.schema_version
            ),
        ));
    }
    validate_outbox_entry_id(&entry.entry_id)?;
    validate_outbox_entry_id(&entry.request_id)?;
    if entry.entry_id != entry.request_id {
        return Err(ffi_error(
            "join_request_outbox_entry_id_mismatch",
            "join request outbox entry ID must match request ID",
        ));
    }
    if let Some(workspace_id) = &entry.workspace_id {
        direct_workspace_id_arg(workspace_id.clone())?;
    }
    if let Some(peer_endpoint) = &entry.peer_endpoint {
        direct_peer_address(peer_endpoint.clone())?;
    }
    if let Some(error) = &entry.error {
        validate_outbox_error(error)?;
    }
    let metadata = validated_join_request_metadata(&entry.request_text)?;
    if metadata.request_id != entry.request_id {
        return Err(ffi_error(
            "join_request_outbox_payload_id_mismatch",
            "join request payload request ID must match the outbox entry",
        ));
    }
    if metadata.workspace_id != entry.workspace_id {
        return Err(ffi_error(
            "join_request_outbox_payload_workspace_mismatch",
            "join request payload workspace must match the outbox entry",
        ));
    }
    Ok(())
}

fn join_request_retry_delay_ms(attempt_count: u32) -> u64 {
    let exponent = attempt_count.saturating_sub(1).min(5);
    15_000u64
        .saturating_mul(1u64 << exponent)
        .min(JOIN_REQUEST_OUTBOX_MAX_RETRY_DELAY_MS)
}

fn is_join_request_outbox_entry_due(entry: &JoinRequestOutboxEntry, now_unix_ms: u64) -> bool {
    if entry
        .peer_endpoint
        .as_ref()
        .map(|endpoint| endpoint.trim().is_empty())
        .unwrap_or(true)
    {
        return false;
    }
    if entry.status.is_terminal() {
        return false;
    }
    entry
        .next_attempt_after_unix_ms
        .map(|next_attempt_after| next_attempt_after <= now_unix_ms)
        .unwrap_or(true)
}

pub(crate) struct JoinRequestMetadata {
    pub(crate) request_id: String,
    pub(crate) workspace_id: Option<String>,
}

pub(crate) fn validated_join_request_metadata(
    request_text: &str,
) -> Result<JoinRequestMetadata, FfiError> {
    if request_text.trim().is_empty() {
        return Err(ffi_error(
            "join_request_payload_empty",
            "join request payload is empty",
        ));
    }
    if request_text.len() > MAX_JOIN_REQUEST_SUBMISSION_BYTES {
        return Err(ffi_error(
            "join_request_payload_too_large",
            format!(
                "join request payload is too large: {} bytes",
                request_text.len()
            ),
        ));
    }
    let value = serde_json::from_str::<serde_json::Value>(request_text).map_err(|error| {
        ffi_error(
            "join_request_payload_invalid",
            format!("join request payload is not valid JSON: {error}"),
        )
    })?;
    let object = value.as_object().ok_or_else(|| {
        ffi_error(
            "join_request_payload_invalid",
            "join request payload must be a JSON object",
        )
    })?;
    let kind = object
        .get("kind")
        .and_then(|value| value.as_str())
        .map(str::trim);
    if !matches!(
        kind,
        Some("chaft.workspace-join-request.v1" | "chaft.workspace-invite-claim.v1")
    ) {
        return Err(ffi_error(
            "join_request_payload_invalid",
            "join request payload kind is unsupported",
        ));
    }
    if object.get("schemaVersion").and_then(|value| value.as_u64()) != Some(1) {
        return Err(ffi_error(
            "join_request_payload_invalid",
            "join request payload schema version must be 1",
        ));
    }
    let display_name = object
        .get("displayName")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ffi_error(
                "join_request_display_name_required",
                "join request payload must include the joiner's display name",
            )
        })?;
    if display_name.len() > DEVICE_DISPLAY_NAME_MAX_BYTES {
        return Err(ffi_error(
            "join_request_display_name_too_large",
            format!(
                "join request display name is too large: {} bytes",
                display_name.len()
            ),
        ));
    }
    if kind == Some("chaft.workspace-invite-claim.v1") {
        let claim =
            serde_json::from_value::<WorkspaceInviteClaim>(value.clone()).map_err(|error| {
                ffi_error(
                    "join_request_payload_invalid",
                    format!("invite claim payload is incomplete: {error}"),
                )
            })?;
        if claim.payload.schema_version != 1
            || claim.payload.request_id.trim().is_empty()
            || claim.payload.workspace_id.trim().is_empty()
            || claim.payload.invite_id.trim().is_empty()
            || claim.payload.device_id.trim().is_empty()
            || claim.payload.device_public_key.trim().is_empty()
            || claim.payload.delivery_device_id.trim().is_empty()
            || claim
                .payload
                .response_encryption_public_key
                .trim()
                .is_empty()
            || claim.payload.source_type != "invite_claim"
            || claim.payload.source_invite_id != claim.payload.invite_id
            || claim.payload.source_approval_policy != "preapproved"
            || claim.device_signature.trim().is_empty()
            || claim.capability_signature.trim().is_empty()
        {
            return Err(ffi_error(
                "join_request_payload_invalid",
                "invite claim payload is incomplete",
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
                "join_request_id_required",
                "join request payload must include requestId",
            )
        })?
        .to_owned();
    validate_outbox_entry_id(&request_id)?;
    let workspace_id = object
        .get("workspaceId")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ffi_error(
                "join_request_workspace_id_required",
                "join request payload must include workspaceId",
            )
        })?
        .to_owned();
    direct_workspace_id_arg(workspace_id.clone())?;
    Ok(JoinRequestMetadata {
        request_id,
        workspace_id: Some(workspace_id),
    })
}

fn outbox_status_arg(status: &str) -> Result<OutboxStatus, FfiError> {
    match status.trim() {
        "pending" => Ok(OutboxStatus::Pending),
        "delivered" => Ok(OutboxStatus::Delivered),
        "failed" => Ok(OutboxStatus::Failed),
        "acknowledged" => Ok(OutboxStatus::Acknowledged),
        _ => Err(ffi_error(
            "join_request_outbox_status_invalid",
            "join request outbox status must be pending, delivered, failed, or acknowledged",
        )),
    }
}

fn optional_outbox_error(error: *const c_char) -> Result<Option<String>, FfiError> {
    let error = optional_c_string(error, "error")?
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if let Some(error) = &error {
        validate_outbox_error(error)?;
    }
    Ok(error)
}

fn validate_outbox_error(error: &str) -> Result<(), FfiError> {
    if error.len() > JOIN_REQUEST_OUTBOX_ERROR_MAX_BYTES {
        return Err(ffi_error(
            "join_request_outbox_error_too_large",
            "join request outbox error is too large",
        ));
    }
    Ok(())
}

fn validate_outbox_entry_id(entry_id: &str) -> Result<(), FfiError> {
    if entry_id.is_empty() {
        return Err(ffi_error(
            "join_request_outbox_entry_id_required",
            "join request outbox entry ID is required",
        ));
    }
    if entry_id.len() > JOIN_REQUEST_OUTBOX_ENTRY_ID_MAX_BYTES
        || !entry_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(ffi_error(
            "join_request_outbox_entry_id_invalid",
            "join request outbox entry ID is invalid",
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
