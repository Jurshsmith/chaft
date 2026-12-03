use std::collections::BTreeSet;

use chaft_identity::verify_self_contained_event;
use chaft_types::{DeviceId, SignedEvent};
use serde::{Deserialize, Serialize};

use crate::{
    content_keys::RotatedWorkspaceManualKeys, openmls_actions::UpdatedWorkspaceOpenMlsGroups,
};

pub(crate) const COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE: &str =
    "invalid_self_contained_signature";
pub(crate) const COMPROMISE_SIGNAL_SEVERITY_SUSPECTED: &str = "suspected";
pub(crate) const COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE: &str =
    "rotate_workspace_for_suspected_compromise";
pub(crate) const COMPROMISE_ACTION_REVIEW_INVALID_SIGNATURES: &str = "review_invalid_signatures";
pub(crate) const COMPROMISE_RESPONSE_SKIPPED_NO_SIGNALS: &str = "no_signals";
pub(crate) const COMPROMISE_RESPONSE_SKIPPED_REMOTE_SIGNALS_REQUIRE_REVIEW: &str =
    "remote_signals_require_review";
pub(crate) const COMPROMISE_RESPONSE_SKIPPED_LOCAL_SIGNALS_ALREADY_HANDLED: &str =
    "local_signals_already_handled";
pub(crate) const COMPROMISE_RESPONSE_SKIPPED_LOCAL_SECRET_STATE_MISSING: &str =
    "local_secret_state_missing";

const COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION_V1: u32 = 1;
const COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION: u32 = 2;
const COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES: usize = 512;
pub(crate) const COMPROMISE_RESPONSE_LEDGER_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotatedWorkspaceForSuspectedCompromise {
    pub workspace_id: String,
    pub openmls_updates: Option<UpdatedWorkspaceOpenMlsGroups>,
    pub manual_key_rotation: Option<RotatedWorkspaceManualKeys>,
    #[serde(default)]
    pub rotated_event_count: usize,
    pub rotated_event_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCompromiseReport {
    pub workspace_id: String,
    pub has_signals: bool,
    pub signal_count: usize,
    pub invalid_signature_count: usize,
    pub local_device_signal_count: usize,
    pub should_rotate_local_secret_state: bool,
    pub recommended_action: Option<String>,
    pub signals: Vec<WorkspaceCompromiseSignal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCompromiseSignal {
    pub kind: String,
    pub severity: String,
    pub event_id: String,
    pub channel_id: Option<String>,
    pub author_device_id: String,
    pub local_device: bool,
    pub physical_ms: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCompromiseResponse {
    pub workspace_id: String,
    pub report: WorkspaceCompromiseReport,
    pub action_taken: Option<String>,
    pub rotated_local_secret_state: bool,
    pub skipped_reason: Option<String>,
    #[serde(default)]
    pub responded_signal_count: usize,
    pub responded_signal_event_ids: Vec<String>,
    #[serde(default)]
    pub already_handled_signal_count: usize,
    pub already_handled_signal_event_ids: Vec<String>,
    pub rotation: Option<RotatedWorkspaceForSuspectedCompromise>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompromiseEventWatermark {
    pub(crate) physical_ms: i64,
    pub(crate) logical: u32,
    pub(crate) event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceCompromiseWatermarkState {
    pub(crate) workspace_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) watermark: Option<CompromiseEventWatermark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) recent_signal_event_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompromiseResponseLedger {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    watermarks: Vec<WorkspaceCompromiseWatermarkState>,
    #[serde(default)]
    entries: Vec<CompromiseResponseLedgerEntry>,
}

impl Default for CompromiseResponseLedger {
    fn default() -> Self {
        Self {
            schema_version: COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION,
            watermarks: Vec::new(),
            entries: Vec::new(),
        }
    }
}

impl CompromiseResponseLedger {
    pub(crate) fn into_current_schema(mut self) -> Self {
        if self.schema_version == COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION {
            self
        } else if self.schema_version == COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION_V1 {
            let mut watermarks: Vec<WorkspaceCompromiseWatermarkState> = Vec::new();
            for entry in &self.entries {
                let state = if let Some(existing) = watermarks
                    .iter_mut()
                    .find(|item| item.workspace_id == entry.workspace_id)
                {
                    existing
                } else {
                    watermarks.push(WorkspaceCompromiseWatermarkState {
                        workspace_id: entry.workspace_id.clone(),
                        watermark: None,
                        recent_signal_event_ids: Vec::new(),
                    });
                    let last_idx = watermarks.len() - 1;
                    &mut watermarks[last_idx]
                };
                for signal_id in &entry.signal_event_ids {
                    push_bounded_recent_id(&mut state.recent_signal_event_ids, signal_id);
                }
            }
            self.schema_version = COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION;
            self.watermarks = watermarks;
            self
        } else {
            Self::default()
        }
    }

    pub(crate) fn is_signal_handled(
        &self,
        workspace_id: &str,
        physical_ms: i64,
        logical: u32,
        event_id: &str,
    ) -> bool {
        if let Some(state) = self
            .watermarks
            .iter()
            .find(|item| item.workspace_id == workspace_id)
        {
            if state
                .recent_signal_event_ids
                .iter()
                .any(|existing| existing == event_id)
            {
                return true;
            }
            if let Some(wm) = &state.watermark
                && (physical_ms, logical, event_id)
                    <= (wm.physical_ms, wm.logical, wm.event_id.as_str())
            {
                return true;
            }
        }
        self.entries.iter().any(|entry| {
            entry.workspace_id == workspace_id
                && entry
                    .signal_event_ids
                    .iter()
                    .any(|existing| existing == event_id)
        })
    }

    #[allow(dead_code)]
    pub(crate) fn watermark_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Option<&CompromiseEventWatermark> {
        self.watermarks
            .iter()
            .find(|item| item.workspace_id == workspace_id)
            .and_then(|item| item.watermark.as_ref())
    }

    #[allow(dead_code)]
    pub(crate) fn handled_signal_event_ids_for_workspace(
        self,
        workspace_id: &str,
    ) -> BTreeSet<String> {
        let mut ids = self
            .watermarks
            .into_iter()
            .filter(|item| item.workspace_id == workspace_id)
            .flat_map(|item| item.recent_signal_event_ids)
            .collect::<BTreeSet<_>>();
        ids.extend(
            self.entries
                .into_iter()
                .filter(|entry| entry.workspace_id == workspace_id)
                .flat_map(|entry| entry.signal_event_ids),
        );
        ids
    }

    pub(crate) fn record_response_with_watermark(
        &mut self,
        workspace_id: String,
        responded_signals: &[(i64, u32, String)],
        rotated_event_ids: Vec<String>,
        responded_at_unix_ms: u64,
    ) {
        self.schema_version = COMPROMISE_RESPONSE_LEDGER_SCHEMA_VERSION;
        let state = if let Some(existing) = self
            .watermarks
            .iter_mut()
            .find(|item| item.workspace_id == workspace_id)
        {
            existing
        } else {
            self.watermarks.push(WorkspaceCompromiseWatermarkState {
                workspace_id: workspace_id.clone(),
                watermark: None,
                recent_signal_event_ids: Vec::new(),
            });
            let last_idx = self.watermarks.len() - 1;
            &mut self.watermarks[last_idx]
        };

        for (physical_ms, logical, event_id) in responded_signals {
            let candidate = CompromiseEventWatermark {
                physical_ms: *physical_ms,
                logical: *logical,
                event_id: event_id.clone(),
            };
            match &state.watermark {
                Some(current) if &candidate <= current => {}
                _ => state.watermark = Some(candidate),
            }
            push_bounded_recent_id(&mut state.recent_signal_event_ids, event_id);
        }

        let signal_event_ids = responded_signals
            .iter()
            .map(|(_, _, event_id)| event_id.clone())
            .collect();
        self.entries.push(CompromiseResponseLedgerEntry {
            workspace_id,
            signal_event_ids,
            rotated_event_ids,
            responded_at_unix_ms,
        });
        if self.entries.len() > COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES {
            let remove_count = self.entries.len() - COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES;
            self.entries.drain(..remove_count);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn record_response(
        &mut self,
        workspace_id: String,
        signal_event_ids: Vec<String>,
        rotated_event_ids: Vec<String>,
        responded_at_unix_ms: u64,
    ) {
        let responded = signal_event_ids
            .into_iter()
            .map(|event_id| (0i64, 0u32, event_id))
            .collect::<Vec<_>>();
        self.record_response_with_watermark(
            workspace_id,
            &responded,
            rotated_event_ids,
            responded_at_unix_ms,
        );
    }
}

fn push_bounded_recent_id(ring: &mut Vec<String>, event_id: &str) {
    if let Some(pos) = ring.iter().position(|existing| existing == event_id) {
        ring.remove(pos);
    }
    ring.push(event_id.to_owned());
    if ring.len() > COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES {
        let excess = ring.len() - COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES;
        ring.drain(..excess);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompromiseResponseLedgerEntry {
    workspace_id: String,
    signal_event_ids: Vec<String>,
    rotated_event_ids: Vec<String>,
    responded_at_unix_ms: u64,
}

pub(crate) fn workspace_compromise_signal_from_event(
    event: &SignedEvent,
    local_device_id: &DeviceId,
) -> Option<WorkspaceCompromiseSignal> {
    if event.author_public_key.is_empty() {
        return None;
    }

    verify_self_contained_event(event)
        .err()
        .map(|error| WorkspaceCompromiseSignal {
            kind: COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE.to_owned(),
            severity: COMPROMISE_SIGNAL_SEVERITY_SUSPECTED.to_owned(),
            event_id: event.event_id.0.clone(),
            channel_id: event
                .event
                .channel_id
                .as_ref()
                .map(|channel_id| channel_id.0.clone()),
            author_device_id: event.event.author_device_id.0.clone(),
            local_device: &event.event.author_device_id == local_device_id,
            physical_ms: event.event.timestamp.physical_ms,
            reason: error.to_string(),
        })
}
