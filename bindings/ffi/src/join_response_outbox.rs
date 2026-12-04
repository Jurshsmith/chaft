use std::{
    ffi::c_char,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_access_queue::{
    AccessOutbox, AccessOutboxConfig, AccessQueueError, OutboxRecord, OutboxStatus,
};
use chaft_net_direct::MAX_JOIN_RESPONSE_SUBMISSION_BYTES;
use chaft_net_iroh::IrohTransport;
use chaft_types::WorkspaceId;
use serde::{Deserialize, Serialize};

use crate::{
    envelope::{FfiError, FfiResult, ffi_error, result_envelope},
    id_args::direct_workspace_id_arg,
    input::{
        KEY_TRANSFER_JSON_MAX_BYTES, optional_c_string, read_c_string, read_c_string_with_max_bytes,
    },
    join_response_inbox::{
        JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES, validate_join_response_entry_id,
        validate_join_response_payload,
    },
    peer_endpoint::direct_peer_address,
    worker::{run_network_future, run_on_worker_thread},
};

const JOIN_RESPONSE_OUTBOX_DIR: &str = "join-response-outbox";
const JOIN_RESPONSE_OUTBOX_SCHEMA_VERSION: u32 = 1;
const JOIN_RESPONSE_OUTBOX_ENTRY_MAX_BYTES: usize = KEY_TRANSFER_JSON_MAX_BYTES + 4096;
const JOIN_RESPONSE_OUTBOX_ERROR_MAX_BYTES: usize = 512;
const JOIN_RESPONSE_OUTBOX_LIST_MAX_ENTRIES: usize = 100;
const JOIN_RESPONSE_OUTBOX_MAX_ENTRIES: usize = 1024;
const JOIN_RESPONSE_OUTBOX_MAX_RETRY_DELAY_MS: u64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinResponseOutboxEntry {
    schema_version: u32,
    entry_id: String,
    request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    peer_endpoint: String,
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
    response_text: String,
}

impl OutboxRecord for JoinResponseOutboxEntry {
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
        is_join_response_outbox_entry_due(self, now_unix_ms)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QueuedJoinResponseOutboxEntry {
    entry: JoinResponseOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinResponseOutboxEntries {
    entries: Vec<JoinResponseOutboxEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarkedJoinResponseOutboxEntry {
    entry: JoinResponseOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SubmittedJoinResponseOutboxEntry {
    entry: JoinResponseOutboxEntry,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AcknowledgedJoinResponseOutboxEntry {
    entry_id: String,
}

pub(crate) fn runtime_queue_join_response_outbox_result(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    response_json: *const c_char,
) -> FfiResult<QueuedJoinResponseOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let peer_endpoint = read_c_string(peer_endpoint, "peer_endpoint")?
            .trim()
            .to_owned();
        direct_peer_address(peer_endpoint.clone())?;
        let workspace_id = optional_c_string(workspace_id, "workspace_id")?
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(direct_workspace_id_arg)
            .transpose()?;
        let response_text = read_c_string_with_max_bytes(
            response_json,
            "response_json",
            MAX_JOIN_RESPONSE_SUBMISSION_BYTES,
            "join_response_too_large",
            "join response",
        )?;
        let metadata = validate_join_response_payload(&response_text)?;
        let workspace_id = match (workspace_id, metadata.workspace_id) {
            (Some(expected), Some(payload)) if expected != payload => {
                return Err(ffi_error(
                    "join_response_outbox_workspace_id_mismatch",
                    "join response payload workspace ID does not match outbox workspace ID",
                ));
            }
            (Some(id), _) | (None, Some(id)) => Some(direct_workspace_id_arg(id)?),
            (None, None) => None,
        };
        let entry = queue_join_response_outbox_entry(
            &data_dir,
            peer_endpoint,
            workspace_id,
            metadata.request_id,
            response_text,
        )?;
        Ok(QueuedJoinResponseOutboxEntry { entry })
    })
}

pub(crate) fn runtime_list_join_response_outbox_result(
    data_dir: *const c_char,
    max_entries: usize,
) -> FfiResult<JoinResponseOutboxEntries> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let max_entries = if max_entries == 0 {
            JOIN_RESPONSE_OUTBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_RESPONSE_OUTBOX_LIST_MAX_ENTRIES)
        };
        let outbox = open_join_response_outbox(&data_dir, "join_response_outbox_read_failed")?;
        let entries = outbox
            .list(max_entries, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_response_outbox_read_failed"))?;
        Ok(JoinResponseOutboxEntries { entries })
    })
}

pub(crate) fn runtime_list_due_join_response_outbox_result(
    data_dir: *const c_char,
    max_entries: usize,
) -> FfiResult<JoinResponseOutboxEntries> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let max_entries = if max_entries == 0 {
            JOIN_RESPONSE_OUTBOX_LIST_MAX_ENTRIES
        } else {
            max_entries.min(JOIN_RESPONSE_OUTBOX_LIST_MAX_ENTRIES)
        };
        let now = current_unix_ms();
        let outbox = open_join_response_outbox(&data_dir, "join_response_outbox_read_failed")?;
        let entries = outbox
            .list_due(now, max_entries, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_response_outbox_read_failed"))?;
        Ok(JoinResponseOutboxEntries { entries })
    })
}

pub(crate) fn runtime_mark_join_response_outbox_entry_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
    status: *const c_char,
    error: *const c_char,
) -> FfiResult<MarkedJoinResponseOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_join_response_entry_id(&entry_id)?;
        let status = outbox_status_arg(&read_c_string(status, "status")?)?;
        let error = optional_outbox_error(error)?;
        let entry = mark_join_response_outbox_entry(&data_dir, &entry_id, None, status, error)?;
        Ok(MarkedJoinResponseOutboxEntry { entry })
    })
}

pub(crate) fn runtime_submit_join_response_outbox_entry_direct_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> FfiResult<SubmittedJoinResponseOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_join_response_entry_id(&entry_id)?;
        let outbox = open_join_response_outbox(&data_dir, "join_response_outbox_read_failed")?;
        let with_gen = outbox
            .read_with_gen(&entry_id, validate_for_queue)
            .map_err(|error| map_queue_error(error, "join_response_outbox_read_failed"))?;
        let entry = with_gen.entry;
        let payload_gen = with_gen.payload_gen;
        if entry.status == OutboxStatus::Acknowledged {
            return Err(ffi_error(
                "join_response_outbox_entry_acknowledged",
                "join response outbox entry is already acknowledged",
            ));
        }
        let peer = direct_peer_address(entry.peer_endpoint.clone())?;
        let workspace_id = entry.workspace_id.clone().map(WorkspaceId);
        let response_bytes = entry.response_text.clone().into_bytes();

        run_on_worker_thread(move || {
            let transport = IrohTransport::shared_from_environment();
            let submit_result = run_network_future(transport.submit_join_response(
                &peer,
                workspace_id.as_ref(),
                response_bytes,
            ))?;
            let entry = match submit_result {
                Ok(()) => mark_join_response_outbox_entry(
                    &data_dir,
                    &entry_id,
                    Some(payload_gen),
                    OutboxStatus::Delivered,
                    None,
                )?,
                Err(error) => {
                    let message = error.to_string();
                    let _ = mark_join_response_outbox_entry(
                        &data_dir,
                        &entry_id,
                        Some(payload_gen),
                        OutboxStatus::Failed,
                        Some(message.clone()),
                    );
                    return Err(ffi_error("runtime_submit_join_response_failed", message));
                }
            };
            Ok(SubmittedJoinResponseOutboxEntry { entry })
        })
    })
}

pub(crate) fn runtime_ack_join_response_outbox_entry_result(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> FfiResult<AcknowledgedJoinResponseOutboxEntry> {
    result_envelope(|| {
        let data_dir = PathBuf::from(read_c_string(data_dir, "data_dir")?);
        let entry_id = read_c_string(entry_id, "entry_id")?;
        validate_join_response_entry_id(&entry_id)?;
        let outbox = open_join_response_outbox(&data_dir, "join_response_outbox_ack_failed")?;
        outbox
            .ack(&entry_id)
            .map_err(|error| map_queue_error(error, "join_response_outbox_ack_failed"))?;
        Ok(AcknowledgedJoinResponseOutboxEntry { entry_id })
    })
}

fn open_join_response_outbox(
    data_dir: &Path,
    io_code: &'static str,
) -> Result<AccessOutbox, FfiError> {
    AccessOutbox::new(
        data_dir,
        AccessOutboxConfig {
            dir_name: JOIN_RESPONSE_OUTBOX_DIR,
            max_entries: JOIN_RESPONSE_OUTBOX_MAX_ENTRIES,
            max_entry_bytes: JOIN_RESPONSE_OUTBOX_ENTRY_MAX_BYTES,
            max_entry_id_bytes: JOIN_RESPONSE_INBOX_ENTRY_ID_MAX_BYTES,
            quarantine_invalid: true,
        },
    )
    .map_err(|error| map_queue_error(error, io_code))
}

fn queue_join_response_outbox_entry(
    data_dir: &Path,
    peer_endpoint: String,
    workspace_id: Option<String>,
    request_id: String,
    response_text: String,
) -> Result<JoinResponseOutboxEntry, FfiError> {
    validate_join_response_entry_id(&request_id)?;
    let outbox = open_join_response_outbox(data_dir, "join_response_outbox_write_failed")?;
    let now = current_unix_ms();
    let queued = outbox
        .queue(
            &request_id,
            |existing| {
                Ok(JoinResponseOutboxEntry {
                    schema_version: JOIN_RESPONSE_OUTBOX_SCHEMA_VERSION,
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
                    response_text,
                })
            },
            validate_for_queue,
        )
        .map_err(|error| map_queue_error(error, "join_response_outbox_write_failed"))?;
    Ok(queued.entry)
}

fn mark_join_response_outbox_entry(
    data_dir: &Path,
    entry_id: &str,
    expected_gen: Option<u64>,
    status: OutboxStatus,
    error: Option<String>,
) -> Result<JoinResponseOutboxEntry, FfiError> {
    let outbox = open_join_response_outbox(data_dir, "join_response_outbox_write_failed")?;
    let now = current_unix_ms();
    let marked = outbox
        .mark(
            entry_id,
            expected_gen,
            |entry: &mut JoinResponseOutboxEntry| {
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
                        Some(now.saturating_add(join_response_retry_delay_ms(entry.attempt_count)));
                    entry.error = error;
                } else {
                    entry.next_attempt_after_unix_ms = None;
                    entry.error = None;
                }
                Ok(())
            },
            validate_for_queue,
        )
        .map_err(|error| map_queue_error(error, "join_response_outbox_write_failed"))?;
    Ok(marked.entry)
}

fn validate_for_queue(entry: &JoinResponseOutboxEntry) -> Result<(), AccessQueueError> {
    validate_join_response_outbox_entry(entry).map_err(|error| AccessQueueError::InvalidEntry {
        code: error.code,
        message: error.message,
    })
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
        AccessQueueError::EntryNotFound { .. } => ffi_error(
            "join_response_outbox_read_failed",
            "join response outbox entry was not found",
        ),
        AccessQueueError::EntryAlreadyAcknowledged { .. } => ffi_error(
            "join_response_outbox_entry_acknowledged",
            "join response outbox entry is already acknowledged",
        ),
        AccessQueueError::StaleGeneration { .. } => ffi_error(
            "join_response_outbox_entry_stale",
            "join response outbox entry was superseded before delivery completed",
        ),
        AccessQueueError::QueueFull { .. } => ffi_error(
            "join_response_outbox_full",
            "join response outbox is full of active entries",
        ),
        AccessQueueError::EntryTooLarge { actual_bytes, .. } => ffi_error(
            "join_response_outbox_entry_too_large",
            format!("join response outbox entry is too large: {actual_bytes} bytes"),
        ),
        AccessQueueError::InvalidEntry { code, message } => ffi_error(code, message),
        other => ffi_error(default_code, other.to_string()),
    }
}

fn validate_join_response_outbox_entry(entry: &JoinResponseOutboxEntry) -> Result<(), FfiError> {
    if entry.schema_version != JOIN_RESPONSE_OUTBOX_SCHEMA_VERSION {
        return Err(ffi_error(
            "join_response_outbox_schema_unsupported",
            format!(
                "join response outbox entry schema {} is unsupported",
                entry.schema_version
            ),
        ));
    }
    validate_join_response_entry_id(&entry.entry_id)?;
    validate_join_response_entry_id(&entry.request_id)?;
    if entry.entry_id != entry.request_id {
        return Err(ffi_error(
            "join_response_outbox_entry_id_mismatch",
            "join response outbox entry ID must match request ID",
        ));
    }
    if let Some(workspace_id) = &entry.workspace_id {
        direct_workspace_id_arg(workspace_id.clone())?;
    }
    direct_peer_address(entry.peer_endpoint.clone())?;
    if let Some(error) = &entry.error {
        validate_outbox_error(error)?;
    }
    let metadata = validate_join_response_payload(&entry.response_text)?;
    if let (Some(expected), Some(payload)) = (&entry.workspace_id, &metadata.workspace_id)
        && expected != payload
    {
        return Err(ffi_error(
            "join_response_outbox_workspace_id_mismatch",
            "join response payload workspace ID must match the outbox entry",
        ));
    }
    if metadata.request_id != entry.request_id {
        return Err(ffi_error(
            "join_response_outbox_payload_id_mismatch",
            "join response payload request ID must match the outbox entry",
        ));
    }
    Ok(())
}

fn join_response_retry_delay_ms(attempt_count: u32) -> u64 {
    let exponent = attempt_count.saturating_sub(1).min(5);
    15_000u64
        .saturating_mul(1u64 << exponent)
        .min(JOIN_RESPONSE_OUTBOX_MAX_RETRY_DELAY_MS)
}

fn is_join_response_outbox_entry_due(entry: &JoinResponseOutboxEntry, now_unix_ms: u64) -> bool {
    if entry.peer_endpoint.trim().is_empty() {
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

fn outbox_status_arg(status: &str) -> Result<OutboxStatus, FfiError> {
    match status.trim() {
        "pending" => Ok(OutboxStatus::Pending),
        "delivered" => Ok(OutboxStatus::Delivered),
        "failed" => Ok(OutboxStatus::Failed),
        "acknowledged" => Ok(OutboxStatus::Acknowledged),
        _ => Err(ffi_error(
            "join_response_outbox_status_invalid",
            "join response outbox status must be pending, delivered, failed, or acknowledged",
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
    if error.len() > JOIN_RESPONSE_OUTBOX_ERROR_MAX_BYTES {
        return Err(ffi_error(
            "join_response_outbox_error_too_large",
            "join response outbox error is too large",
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
