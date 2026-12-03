use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

use anyhow::{Result, bail};
use chaft_access_queue::{AccessInbox, AccessInboxConfig, AccessQueueError, InboxRecord};
use chaft_net_direct::{JoinRequestInbox, JoinResponseInbox};
use chaft_types::validate_workspace_id_str;
use serde::{Deserialize, Serialize};

use crate::*;

const NODE_ACCESS_INBOX_MAX_ENTRIES: usize = 1024;
const NODE_ACCESS_INBOX_ENTRY_ID_MAX_BYTES: usize = 192;
const NODE_ACCESS_INBOX_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodeJoinRequestInboxEntry {
    schema_version: u32,
    entry_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    received_at_unix_ms: u64,
    request_text: String,
}

impl InboxRecord for NodeJoinRequestInboxEntry {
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
        &self.request_text
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodeJoinResponseInboxEntry {
    schema_version: u32,
    entry_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    received_at_unix_ms: u64,
    response_text: String,
}

impl InboxRecord for NodeJoinResponseInboxEntry {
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

fn node_inbox_dir_name(inbox_dir_name: &str) -> Result<&'static str> {
    if inbox_dir_name == JOIN_REQUEST_INBOX_DIR {
        Ok(JOIN_REQUEST_INBOX_DIR)
    } else if inbox_dir_name == JOIN_RESPONSE_INBOX_DIR {
        Ok(JOIN_RESPONSE_INBOX_DIR)
    } else {
        bail!("unsupported access inbox directory {inbox_dir_name}");
    }
}

fn open_node_access_inbox(data_dir: &Path, dir_name: &'static str) -> Result<AccessInbox> {
    AccessInbox::new(
        data_dir,
        AccessInboxConfig {
            dir_name,
            max_entries: NODE_ACCESS_INBOX_MAX_ENTRIES,
            max_entry_bytes: ACCESS_ENVELOPE_ENTRY_MAX_BYTES,
            max_entry_id_bytes: NODE_ACCESS_INBOX_ENTRY_ID_MAX_BYTES,
        },
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))
}

fn validate_node_entry_record<T: InboxRecord>(record: &T) -> Result<(), AccessQueueError> {
    if record.payload_text().trim().is_empty() {
        return Err(AccessQueueError::InvalidEntry {
            code: "access_envelope_empty",
            message: "access envelope payload is empty".to_owned(),
        });
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub(crate) struct NodeJoinRequestInbox {
    data_dir: PathBuf,
}

impl NodeJoinRequestInbox {
    pub(crate) fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }
}

impl JoinRequestInbox for NodeJoinRequestInbox {
    fn submit_join_request(
        &self,
        workspace_id: Option<&str>,
        request: Vec<u8>,
    ) -> Result<(), chaft_net::NetError> {
        let request_text = String::from_utf8(request).map_err(|_| {
            chaft_net::NetError::Protocol("join request payload must be UTF-8 JSON".to_owned())
        })?;
        write_access_envelope_entry(
            &self.data_dir,
            JOIN_REQUEST_INBOX_DIR,
            "requestText",
            workspace_id,
            &request_text,
        )
        .map(|_| ())
        .map_err(|error| chaft_net::NetError::Protocol(error.to_string()))
    }

    fn list_join_requests(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, chaft_net::NetError> {
        list_access_envelope_entries(
            &self.data_dir,
            JOIN_REQUEST_INBOX_DIR,
            "requestText",
            workspace_id,
            max_entries,
        )
        .map_err(|error| chaft_net::NetError::Protocol(error.to_string()))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NodeJoinResponseInbox {
    data_dir: PathBuf,
}

impl NodeJoinResponseInbox {
    pub(crate) fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }
}

impl JoinResponseInbox for NodeJoinResponseInbox {
    fn submit_join_response(
        &self,
        workspace_id: Option<&str>,
        response: Vec<u8>,
    ) -> Result<(), chaft_net::NetError> {
        let response_text = String::from_utf8(response).map_err(|_| {
            chaft_net::NetError::Protocol("join response payload must be UTF-8 JSON".to_owned())
        })?;
        write_access_envelope_entry(
            &self.data_dir,
            JOIN_RESPONSE_INBOX_DIR,
            "responseText",
            workspace_id,
            &response_text,
        )
        .map(|_| ())
        .map_err(|error| chaft_net::NetError::Protocol(error.to_string()))
    }

    fn list_join_responses(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, chaft_net::NetError> {
        list_access_envelope_entries(
            &self.data_dir,
            JOIN_RESPONSE_INBOX_DIR,
            "responseText",
            workspace_id,
            max_entries,
        )
        .map_err(|error| chaft_net::NetError::Protocol(error.to_string()))
    }
}

pub(crate) fn write_access_envelope_entry(
    data_dir: &Path,
    inbox_dir_name: &str,
    text_key: &str,
    workspace_id: Option<&str>,
    envelope_text: &str,
) -> Result<()> {
    if envelope_text.trim().is_empty() {
        bail!("access envelope payload is empty");
    }
    let parsed: serde_json::Value = serde_json::from_str(envelope_text)?;
    let workspace_id = access_envelope_workspace_id(workspace_id, &parsed)?;
    let dir_name = node_inbox_dir_name(inbox_dir_name)?;
    let inbox = open_node_access_inbox(data_dir, dir_name)?;
    let entry_id = access_envelope_entry_id(&workspace_id, &parsed).unwrap_or_else(|| {
        format!(
            "access_{}_{}",
            current_unix_millis(),
            ACCESS_ENVELOPE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        )
    });
    let received_at_unix_ms = current_unix_millis();

    match text_key {
        "requestText" => {
            inbox
                .submit(
                    &entry_id,
                    Some(&workspace_id),
                    envelope_text,
                    || {
                        Ok(NodeJoinRequestInboxEntry {
                            schema_version: NODE_ACCESS_INBOX_SCHEMA_VERSION,
                            entry_id: entry_id.clone(),
                            workspace_id: Some(workspace_id.clone()),
                            received_at_unix_ms,
                            request_text: envelope_text.to_owned(),
                        })
                    },
                    validate_node_entry_record,
                )
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Ok(())
        }
        "responseText" => {
            inbox
                .submit(
                    &entry_id,
                    Some(&workspace_id),
                    envelope_text,
                    || {
                        Ok(NodeJoinResponseInboxEntry {
                            schema_version: NODE_ACCESS_INBOX_SCHEMA_VERSION,
                            entry_id: entry_id.clone(),
                            workspace_id: Some(workspace_id.clone()),
                            received_at_unix_ms,
                            response_text: envelope_text.to_owned(),
                        })
                    },
                    validate_node_entry_record,
                )
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Ok(())
        }
        other => bail!("unsupported access envelope text key {other}"),
    }
}

pub(crate) fn access_envelope_entry_id(
    workspace_id: &str,
    parsed: &serde_json::Value,
) -> Option<String> {
    let request_id = parsed.get("requestId")?.as_str()?.trim();
    if request_id.is_empty() || request_id.len() > 128 {
        return None;
    }
    let hash = blake3::hash(format!("{workspace_id}\0{request_id}").as_bytes());
    let hash_hex = hash.to_hex();
    if request_id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        Some(format!("access_{}_{}", &hash_hex[..16], request_id))
    } else if request_id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        Some(format!("access_{}", &hash_hex[..32]))
    } else {
        None
    }
}

pub(crate) fn access_envelope_workspace_id(
    explicit_workspace_id: Option<&str>,
    parsed: &serde_json::Value,
) -> Result<String> {
    let explicit_workspace_id = explicit_workspace_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let payload_workspace_id = parsed
        .get("workspaceId")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    if let (Some(explicit), Some(payload)) = (&explicit_workspace_id, &payload_workspace_id)
        && explicit != payload
    {
        bail!(
            "access envelope workspace ID mismatch: explicit {explicit} does not match payload {payload}"
        );
    }
    let workspace_id = explicit_workspace_id
        .or(payload_workspace_id)
        .ok_or_else(|| anyhow::anyhow!("access envelope workspace ID is required"))?;
    validate_workspace_id_str(&workspace_id).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(workspace_id)
}

pub(crate) fn list_access_envelope_entries(
    data_dir: &Path,
    inbox_dir_name: &str,
    text_key: &str,
    workspace_id: &str,
    max_entries: usize,
) -> Result<Vec<Vec<u8>>> {
    validate_workspace_id_str(workspace_id).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let dir_name = node_inbox_dir_name(inbox_dir_name)?;
    let inbox = open_node_access_inbox(data_dir, dir_name)?;

    match text_key {
        "requestText" => {
            let entries: Vec<NodeJoinRequestInboxEntry> = inbox
                .list_matching(
                    max_entries,
                    validate_node_entry_record::<NodeJoinRequestInboxEntry>,
                    |entry: &NodeJoinRequestInboxEntry| {
                        Ok(entry.workspace_id.as_deref() == Some(workspace_id))
                    },
                )
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Ok(entries
                .into_iter()
                .map(|entry| entry.request_text.into_bytes())
                .collect())
        }
        "responseText" => {
            let entries: Vec<NodeJoinResponseInboxEntry> = inbox
                .list_matching(
                    max_entries,
                    validate_node_entry_record::<NodeJoinResponseInboxEntry>,
                    |entry: &NodeJoinResponseInboxEntry| {
                        Ok(entry.workspace_id.as_deref() == Some(workspace_id))
                    },
                )
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Ok(entries
                .into_iter()
                .map(|entry| entry.response_text.into_bytes())
                .collect())
        }
        other => bail!("unsupported access envelope text key {other}"),
    }
}
