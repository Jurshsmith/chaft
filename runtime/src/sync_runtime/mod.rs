use std::{collections::BTreeSet, sync::Mutex};

use chaft_net::{ChaftTransport, NetError, PeerAddress};
use chaft_net_direct::{
    AuthorizedPublishTransport, BlobSyncTransport, MAX_PUBLISH_EVENTS_PER_REQUEST,
};
use chaft_sync::{
    PullSyncReport, WorkspaceSyncPlan, plan_workspace_sync, pull_workspace_from_peer,
    pull_workspace_from_peer_with_plan, validate_remote_inventory_event_ids,
};
use chaft_types::{EventId, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{
    BlobTransferRetryReport, BlobTransferStatus, LocalRuntime,
    MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS, MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS,
    MAX_PUBLISH_QUEUE_SKIPPED_GAP_SAMPLE_ROWS, PublishedWorkspace, PulledOpenMlsCatchup,
    PulledWorkspace, PulledWorkspaceGap, RuntimeError, SyncedWorkspace, WorkspacePublishQueue,
    attachment_blob_hashes, blob_transfer_peer_error, is_backup_slice_event,
    merge_published_workspace, now_unix_ms, planned_retry_peers,
    read_local_metadata_file_with_limit, validate_event_id_reference, validate_peer_address,
    validate_peer_addresses, validate_workspace_id_reference, workspace_publish_queue_summary,
    write_derived_cache_file,
};

mod deletion;
use deletion::retain_workspace_deletion_history;
mod rbsr;
mod reconcile;
use reconcile::*;

pub(crate) const INBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION: u32 = 1;
pub(crate) const INBOUND_BLOB_REPAIR_LEDGER_MAX_BYTES: usize = 256 * 1024;
pub(crate) const INBOUND_BLOB_REPAIR_MAX_WORKSPACES: usize = 256;
pub(crate) const INBOUND_BLOB_REPAIR_MAX_HASHES_PER_WORKSPACE: usize = 512;
pub(crate) const INBOUND_BLOB_FULL_REPAIR_INTERVAL_MS: u64 = 60_000;
pub(crate) const INBOUND_BLOB_REPAIR_LEDGER_FILE: &str = "inbound-blob-repair-ledger.json";
pub(crate) const OUTBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION: u32 = 1;
pub(crate) const OUTBOUND_BLOB_REPAIR_LEDGER_MAX_BYTES: usize = 256 * 1024;
pub(crate) const OUTBOUND_BLOB_REPAIR_MAX_PEERS: usize = 512;
pub(crate) const OUTBOUND_BLOB_FULL_REPAIR_INTERVAL_MS: u64 = 60_000;
pub(crate) const OUTBOUND_BLOB_REPAIR_LEDGER_FILE: &str = "outbound-blob-repair-ledger.json";
pub(crate) const OPENMLS_RECONCILE_CHECKPOINT_SCHEMA_VERSION: u32 = 1;
pub(crate) const OPENMLS_RECONCILE_CHECKPOINT_MAX_BYTES: usize = 256 * 1024;
pub(crate) const OPENMLS_RECONCILE_CHECKPOINT_MAX_ENTRIES: usize = 256;
pub(crate) const OPENMLS_RECONCILE_SECRET_MAX_FILES: usize = 2_048;
pub(crate) const OPENMLS_RECONCILE_SECRET_MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const OPENMLS_RECONCILE_CHECKPOINT_FILE: &str = "openmls-reconcile-checkpoint.json";

pub(crate) static INBOUND_BLOB_REPAIR_LEDGER_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static OUTBOUND_BLOB_REPAIR_LEDGER_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static OPENMLS_RECONCILE_CHECKPOINT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InboundBlobRepairWorkspace {
    workspace_id: String,
    last_full_scan_unix_ms: u64,
    pending_blob_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InboundBlobRepairLedger {
    schema_version: u32,
    workspaces: Vec<InboundBlobRepairWorkspace>,
}

impl Default for InboundBlobRepairLedger {
    fn default() -> Self {
        Self {
            schema_version: INBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION,
            workspaces: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutboundBlobRepairPeer {
    workspace_id: String,
    peer_id: String,
    peer_endpoint: String,
    local_inventory_fingerprint: String,
    last_full_scan_unix_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutboundBlobRepairLedger {
    schema_version: u32,
    peers: Vec<OutboundBlobRepairPeer>,
}

impl Default for OutboundBlobRepairLedger {
    fn default() -> Self {
        Self {
            schema_version: OUTBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION,
            peers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenMlsReconcileCheckpointEntry {
    workspace_id: String,
    device_id: String,
    event_inventory_fingerprint: String,
    local_secret_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenMlsReconcileCheckpointLedger {
    schema_version: u32,
    entries: Vec<OpenMlsReconcileCheckpointEntry>,
}

impl Default for OpenMlsReconcileCheckpointLedger {
    fn default() -> Self {
        Self {
            schema_version: OPENMLS_RECONCILE_CHECKPOINT_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenMlsReconcileSnapshot {
    event_ids: Vec<EventId>,
    event_inventory_fingerprint: String,
    local_secret_fingerprint: String,
}

impl LocalRuntime {
    pub fn workspace_publish_queue(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<WorkspacePublishQueue, RuntimeError> {
        let (mut events, skipped_gaps) =
            self.materialized_workspace_events_with_gaps(&workspace_id)?;
        retain_workspace_deletion_history(&mut events);
        let mut publishable_event_ids = events
            .iter()
            .map(|event| event.event_id.0.clone())
            .collect::<Vec<_>>();
        let mut backup_event_ids = events
            .iter()
            .filter(|event| is_backup_slice_event(event))
            .map(|event| event.event_id.0.clone())
            .collect::<Vec<_>>();
        let backup_event_id_set = backup_event_ids.iter().cloned().collect::<BTreeSet<_>>();
        let blob_store = self.open_blob_store()?;
        let mut available_blob_hashes = Vec::new();
        let mut missing_blob_hashes = Vec::new();
        for blob_hash in attachment_blob_hashes(&events) {
            if !chaft_media::is_canonical_blob_hash(&blob_hash) {
                tracing::warn!(workspace_id = %workspace_id.0, "skipping non-canonical attachment blob hash in publish queue");
                continue;
            }
            if blob_store.has_complete_blob(&blob_hash)? {
                available_blob_hashes.push(blob_hash);
            } else {
                missing_blob_hashes.push(blob_hash);
            }
        }
        let summary = workspace_publish_queue_summary(
            &events,
            &backup_event_id_set,
            &available_blob_hashes,
            &missing_blob_hashes,
            &skipped_gaps,
        );
        publishable_event_ids.truncate(MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS);
        backup_event_ids.truncate(MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS);
        available_blob_hashes.truncate(MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS);
        missing_blob_hashes.truncate(MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS);
        let mut skipped_gaps = skipped_gaps;
        skipped_gaps.truncate(MAX_PUBLISH_QUEUE_SKIPPED_GAP_SAMPLE_ROWS);

        Ok(WorkspacePublishQueue {
            workspace_id: workspace_id.0,
            summary,
            publishable_event_ids,
            backup_event_ids,
            available_blob_hashes,
            missing_blob_hashes,
            skipped_gaps,
        })
    }

    pub async fn publish_workspace_to_peer<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: ChaftTransport,
    {
        validate_peer_address(peer)?;
        let (mut events, skipped_gaps) =
            self.materialized_workspace_events_with_gaps(&workspace_id)?;
        retain_workspace_deletion_history(&mut events);
        let mut published_event_ids = Vec::with_capacity(events.len());
        for event in events {
            let event_id = event.event_id.0.clone();
            transport.publish_event(peer, event).await?;
            published_event_ids.push(event_id);
        }

        Ok(PublishedWorkspace::from_parts(
            workspace_id.0,
            published_event_ids,
            Vec::new(),
            Vec::new(),
            skipped_gaps,
            Vec::new(),
        ))
    }

    async fn publish_workspace_to_peer_with_plan<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
        plan: &WorkspaceSyncPlan,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: ChaftTransport,
    {
        debug_assert_eq!(plan.workspace_id(), &workspace_id);
        let publish_event_ids = plan
            .publish_event_ids()
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        if publish_event_ids.is_empty() {
            return Ok(Self::empty_published_workspace(workspace_id));
        }

        let (mut events, skipped_gaps) =
            self.materialized_workspace_events_with_gaps(&workspace_id)?;
        retain_workspace_deletion_history(&mut events);
        let events_to_publish = events
            .into_iter()
            .filter(|event| publish_event_ids.contains(&event.event_id))
            .collect::<Vec<_>>();
        let mut published_event_ids = Vec::with_capacity(events_to_publish.len());
        for event in events_to_publish {
            let event_id = event.event_id.0.clone();
            transport.publish_event(peer, event).await?;
            published_event_ids.push(event_id);
        }

        Ok(PublishedWorkspace::from_parts(
            workspace_id.0,
            published_event_ids,
            Vec::new(),
            Vec::new(),
            skipped_gaps,
            Vec::new(),
        ))
    }

    pub async fn publish_workspace_direct<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
    {
        validate_peer_address(peer)?;
        let remote_event_ids = transport
            .fetch_workspace_inventory(peer, &workspace_id)
            .await?;
        let plan = plan_workspace_sync(&self.store, &workspace_id, remote_event_ids)?;
        let published = self
            .publish_workspace_direct_with_plan(transport, peer, workspace_id.clone(), &plan)
            .await?;
        self.record_outbound_blob_full_repair(&workspace_id, peer, plan.local_event_ids())?;
        Ok(published)
    }

    async fn publish_workspace_direct_with_plan<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
        plan: &WorkspaceSyncPlan,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: AuthorizedPublishTransport + BlobSyncTransport,
    {
        debug_assert_eq!(plan.workspace_id(), &workspace_id);
        let (mut events, skipped_gaps) =
            self.materialized_workspace_events_with_gaps(&workspace_id)?;
        let deleted = retain_workspace_deletion_history(&mut events);
        let publish_event_ids = plan
            .publish_event_ids()
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        let events_to_publish = events
            .iter()
            .filter(|event| publish_event_ids.contains(&event.event_id))
            .cloned()
            .collect::<Vec<_>>();
        let published_event_ids = events_to_publish
            .iter()
            .map(|event| event.event_id.0.clone())
            .collect::<Vec<_>>();
        if !events_to_publish.is_empty() {
            transport
                .publish_events_with_authorization(peer, events_to_publish, Vec::new(), Vec::new())
                .await?;
        }

        let mut published = PublishedWorkspace::from_parts(
            workspace_id.0.clone(),
            published_event_ids,
            Vec::new(),
            Vec::new(),
            skipped_gaps,
            Vec::new(),
        );
        if !deleted {
            self.publish_materialized_event_blobs_direct(transport, peer, &events, &mut published)
                .await?;
        }
        published.refresh_counts();

        Ok(published)
    }

    pub async fn publish_event_direct_with_trust_snapshot<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
        event_id: EventId,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: AuthorizedPublishTransport + BlobSyncTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_event_id_reference(&event_id)?;
        validate_peer_address(peer)?;
        let (events, skipped_gaps) = self.materialized_workspace_events_with_gaps(&workspace_id)?;
        let event = events
            .iter()
            .find(|event| event.event_id == event_id)
            .cloned()
            .ok_or_else(|| RuntimeError::EventNotFound {
                workspace_id: workspace_id.clone(),
                event_id: event_id.clone(),
            })?;
        let trust_snapshot =
            self.sign_trust_snapshot_for_materialized_event(workspace_id.clone(), &events, &event)?;
        transport
            .publish_events_with_authorization(
                peer,
                vec![event.clone()],
                Vec::new(),
                vec![trust_snapshot],
            )
            .await?;

        let mut published = PublishedWorkspace::from_parts(
            workspace_id.0,
            vec![event.event_id.0.clone()],
            Vec::new(),
            Vec::new(),
            skipped_gaps,
            Vec::new(),
        );
        self.publish_materialized_event_blobs_direct(transport, peer, &[event], &mut published)
            .await?;
        published.refresh_counts();
        Ok(published)
    }

    pub async fn backup_workspace_direct_with_trust_snapshot<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PublishedWorkspace, RuntimeError>
    where
        T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
    {
        validate_peer_address(peer)?;
        let (events, skipped_gaps) = self.materialized_workspace_events_with_gaps(&workspace_id)?;
        let remote_event_ids = transport
            .fetch_workspace_inventory(peer, &workspace_id)
            .await?;
        validate_remote_inventory_event_ids(&remote_event_ids)?;
        let remote_event_ids = remote_event_ids.into_iter().collect::<BTreeSet<_>>();
        let backup_events = events
            .iter()
            .filter(|event| is_backup_slice_event(event))
            .cloned()
            .collect::<Vec<_>>();
        let events_to_publish = backup_events
            .iter()
            .filter(|event| !remote_event_ids.contains(&event.event_id))
            .cloned()
            .collect::<Vec<_>>();
        let published_event_ids = events_to_publish
            .iter()
            .map(|event| event.event_id.0.clone())
            .collect::<Vec<_>>();

        for event_chunk in events_to_publish.chunks(MAX_PUBLISH_EVENTS_PER_REQUEST) {
            let trust_snapshot = self.sign_trust_snapshot_for_materialized_event_slice(
                workspace_id.clone(),
                &events,
                event_chunk,
            )?;
            transport
                .publish_events_with_authorization(
                    peer,
                    event_chunk.to_vec(),
                    Vec::new(),
                    vec![trust_snapshot],
                )
                .await?;
        }

        let mut published = PublishedWorkspace::from_parts(
            workspace_id.0,
            published_event_ids,
            Vec::new(),
            Vec::new(),
            skipped_gaps,
            Vec::new(),
        );
        self.publish_materialized_event_blobs_direct(
            transport,
            peer,
            &backup_events,
            &mut published,
        )
        .await?;
        published.refresh_counts();
        Ok(published)
    }

    pub async fn retry_pending_blob_transfers_direct<T>(
        &self,
        transport: &T,
        workspace_id: WorkspaceId,
        peers: &[PeerAddress],
    ) -> Result<BlobTransferRetryReport, RuntimeError>
    where
        T: BlobSyncTransport,
    {
        validate_peer_addresses(peers)?;
        let materialized_blob_hashes =
            attachment_blob_hashes(&self.materialized_workspace_events(&workspace_id)?)
                .into_iter()
                .collect::<BTreeSet<_>>();
        let ledger_entries = self.read_blob_transfer_ledger()?.entries;
        let pending_entries = ledger_entries
            .iter()
            .filter(|entry| {
                entry.workspace_id == workspace_id.0
                    && entry.status != BlobTransferStatus::Succeeded
            })
            .cloned()
            .collect::<Vec<_>>();
        let pending_attempt_ids = pending_entries
            .iter()
            .map(|entry| entry.attempt_id.clone())
            .collect::<Vec<_>>();
        let blob_store = self.open_blob_store()?;
        let mut report = BlobTransferRetryReport {
            workspace_id: workspace_id.0.clone(),
            pending_attempt_count: 0,
            pending_attempt_ids,
            retried_blob_count: 0,
            retried_blob_hashes: Vec::new(),
            reconciled_blob_count: 0,
            reconciled_blob_hashes: Vec::new(),
            missing_blob_count: 0,
            missing_blob_hashes: Vec::new(),
            skipped_blob_count: 0,
            skipped_blob_hashes: Vec::new(),
            peer_error_count: 0,
            peer_errors: Vec::new(),
            blob_transfer_attempt_count: 0,
            blob_transfer_attempts: Vec::new(),
        };
        let mut retried = BTreeSet::new();
        let mut reconciled = BTreeSet::new();
        let mut missing = BTreeSet::new();
        let mut skipped = BTreeSet::new();
        let mut processed = BTreeSet::new();

        for pending in pending_entries {
            if !processed.insert(pending.blob_hash.clone()) {
                continue;
            }
            if reconciled.contains(&pending.blob_hash) {
                continue;
            }
            if !materialized_blob_hashes.contains(&pending.blob_hash) {
                if skipped.insert(pending.blob_hash.clone()) {
                    report.skipped_blob_hashes.push(pending.blob_hash.clone());
                }
                continue;
            }
            let Some(bytes) = blob_store.get_complete_bytes(&pending.blob_hash)? else {
                if missing.insert(pending.blob_hash.clone()) {
                    report.missing_blob_hashes.push(pending.blob_hash.clone());
                }
                continue;
            };

            let retry_peers =
                planned_retry_peers(peers, &ledger_entries, &workspace_id.0, &pending.blob_hash);
            for peer in retry_peers {
                let remote_blob_availability = match transport
                    .fetch_blob_availabilities(peer, vec![pending.blob_hash.clone()])
                    .await
                {
                    Ok(availability) => availability,
                    Err(error) => {
                        let suspect_protocol_error = matches!(error, NetError::Protocol(_));
                        report.peer_errors.push(blob_transfer_peer_error(
                            &peer.peer_id.0,
                            &peer.endpoint,
                            &pending.blob_hash,
                            error.to_string(),
                            suspect_protocol_error,
                        ));
                        continue;
                    }
                };
                if remote_blob_availability
                    .get(&pending.blob_hash)
                    .is_some_and(|availability| availability.is_complete())
                {
                    let reconciled_attempts = self.reconcile_satisfied_blob_transfer_attempts(
                        &workspace_id.0,
                        &pending.blob_hash,
                    )?;
                    if !reconciled_attempts.is_empty()
                        && reconciled.insert(pending.blob_hash.clone())
                    {
                        report
                            .reconciled_blob_hashes
                            .push(pending.blob_hash.clone());
                    }
                    report.blob_transfer_attempts.extend(reconciled_attempts);
                    break;
                }

                let (upload, suspect_protocol_error) = self
                    .retry_blob_transfer_to_peer(
                        transport,
                        peer,
                        &workspace_id.0,
                        &pending.blob_hash,
                        bytes.clone(),
                        remote_blob_availability.get(&pending.blob_hash),
                    )
                    .await?;
                if upload.status == BlobTransferStatus::Succeeded {
                    let upload_blob_hash = upload.blob_hash.clone();
                    if retried.insert(upload_blob_hash.clone()) {
                        report.retried_blob_hashes.push(upload_blob_hash.clone());
                    }
                    report.blob_transfer_attempts.push(upload);
                    let reconciled_attempts = self.reconcile_satisfied_blob_transfer_attempts(
                        &workspace_id.0,
                        &upload_blob_hash,
                    )?;
                    if !reconciled_attempts.is_empty()
                        && reconciled.insert(upload_blob_hash.clone())
                    {
                        report.reconciled_blob_hashes.push(upload_blob_hash);
                    }
                    report.blob_transfer_attempts.extend(reconciled_attempts);
                    break;
                }
                if let Some(message) = upload.error.clone() {
                    report.peer_errors.push(blob_transfer_peer_error(
                        &upload.peer_id,
                        &upload.peer_endpoint,
                        &upload.blob_hash,
                        message,
                        suspect_protocol_error,
                    ));
                }
                report.blob_transfer_attempts.push(upload);
            }
        }

        report.refresh_counts();
        Ok(report)
    }

    pub async fn pull_workspace_from_peer<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PulledWorkspace, RuntimeError>
    where
        T: ChaftTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let report =
            pull_workspace_from_peer(transport, peer, &self.store, workspace_id.clone()).await?;
        self.finish_workspace_pull(workspace_id, report)
    }

    pub async fn pull_workspace_direct<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PulledWorkspace, RuntimeError>
    where
        T: ChaftTransport + BlobSyncTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let remote_event_ids = transport
            .fetch_workspace_inventory(peer, &workspace_id)
            .await?;
        let plan = plan_workspace_sync(&self.store, &workspace_id, remote_event_ids)?;
        self.pull_workspace_direct_with_plan(transport, peer, workspace_id, &plan, true)
            .await
    }

    pub(super) async fn pull_workspace_direct_with_plan<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
        plan: &WorkspaceSyncPlan,
        repair_existing_blobs: bool,
    ) -> Result<PulledWorkspace, RuntimeError>
    where
        T: ChaftTransport + BlobSyncTransport,
    {
        debug_assert_eq!(plan.workspace_id(), &workspace_id);
        let report = pull_workspace_from_peer_with_plan(
            transport,
            peer,
            &self.store,
            workspace_id.clone(),
            plan,
        )
        .await?;
        let fetched_event_delta = report.has_fetched_events();
        let mut pulled = self.finish_workspace_pull(workspace_id.clone(), report)?;
        if pulled.deleted {
            return Ok(pulled);
        }
        if fetched_event_delta || repair_existing_blobs {
            self.reconcile_missing_workspace_blobs(transport, peer, &workspace_id, &mut pulled)
                .await?;
        } else {
            self.reconcile_pending_or_due_workspace_blobs(
                transport,
                peer,
                &workspace_id,
                &mut pulled,
            )
            .await?;
        }
        pulled.refresh_counts();
        Ok(pulled)
    }

    pub(super) fn finish_workspace_pull(
        &self,
        workspace_id: WorkspaceId,
        report: PullSyncReport,
    ) -> Result<PulledWorkspace, RuntimeError> {
        let fetched_event_delta = report.has_fetched_events();
        let local_membership_hint = fetched_event_delta.then(|| {
            report
                .materialized_member_device_ids
                .contains(self.identity.device_id())
        });
        let mut pulled = Self::pulled_workspace_from_report(workspace_id.clone(), report);
        if !fetched_event_delta {
            let health = self.current_workspace_materialization_health(&workspace_id)?;
            pulled.gaps = health.gaps;
            pulled.deleted = health.deleted;
        }
        if pulled.deleted {
            pulled.refresh_counts();
            return Ok(pulled);
        }

        let invite_profile_event_ids =
            self.finalize_pending_workspace_invite_profile(&workspace_id)?;
        let openmls_catchup = self.reconcile_openmls_access_with_membership_hint(
            workspace_id.clone(),
            local_membership_hint,
        )?;
        let compromise_response = self.automatic_compromise_response_if_needed(&workspace_id)?;
        let local_state_changed = !invite_profile_event_ids.is_empty()
            || openmls_catchup.event_count > 0
            || compromise_response
                .as_ref()
                .is_some_and(|response| response.rotated_local_secret_state);
        if fetched_event_delta || local_state_changed {
            let _ = self.reindex_workspace_search_if_key_available(&workspace_id);
        }
        pulled.invite_profile_event_ids = invite_profile_event_ids;
        pulled.openmls_catchup = openmls_catchup;
        pulled.compromise_response = compromise_response;
        if !fetched_event_delta && local_state_changed {
            let health = self.current_workspace_materialization_health(&workspace_id)?;
            pulled.gaps = health.gaps;
            pulled.deleted = health.deleted;
        }
        pulled.refresh_counts();
        Ok(pulled)
    }

    async fn reconcile_missing_workspace_blobs<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        pulled: &mut PulledWorkspace,
    ) -> Result<(), RuntimeError>
    where
        T: BlobSyncTransport,
    {
        let events = self.materialized_workspace_events(workspace_id)?;
        let blob_hashes = attachment_blob_hashes(&events);
        let blob_store = self.open_blob_store()?;
        let mut missing_local_blob_hashes = Vec::new();

        for blob_hash in &blob_hashes {
            if !chaft_media::is_canonical_blob_hash(blob_hash) {
                tracing::warn!(workspace_id = %workspace_id.0, "skipping non-canonical attachment blob hash during workspace blob pull");
                continue;
            }
            if blob_store.has_complete_blob(blob_hash)? {
                continue;
            }
            missing_local_blob_hashes.push(blob_hash.clone());
        }

        let pending_blob_hashes = self
            .fetch_missing_workspace_blobs(transport, peer, missing_local_blob_hashes, pulled)
            .await?;
        self.update_inbound_blob_repair_workspace(
            workspace_id,
            Some(now_unix_ms()),
            pending_blob_hashes,
        )?;
        Ok(())
    }

    async fn reconcile_pending_or_due_workspace_blobs<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        pulled: &mut PulledWorkspace,
    ) -> Result<(), RuntimeError>
    where
        T: BlobSyncTransport,
    {
        let repair = self.inbound_blob_repair_workspace(workspace_id)?;
        let full_scan_due = repair.as_ref().is_none_or(|repair| {
            now_unix_ms().saturating_sub(repair.last_full_scan_unix_ms)
                >= INBOUND_BLOB_FULL_REPAIR_INTERVAL_MS
        });
        if full_scan_due {
            return self
                .reconcile_missing_workspace_blobs(transport, peer, workspace_id, pulled)
                .await;
        }

        let Some(repair) = repair else {
            return Ok(());
        };
        if repair.pending_blob_hashes.is_empty() {
            return Ok(());
        }
        let pending_blob_hashes = self
            .fetch_missing_workspace_blobs(transport, peer, repair.pending_blob_hashes, pulled)
            .await?;
        self.update_inbound_blob_repair_workspace(workspace_id, None, pending_blob_hashes)
    }

    async fn fetch_missing_workspace_blobs<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        blob_hashes: Vec<String>,
        pulled: &mut PulledWorkspace,
    ) -> Result<Vec<String>, RuntimeError>
    where
        T: BlobSyncTransport,
    {
        if blob_hashes.is_empty() {
            return Ok(Vec::new());
        }
        let blob_store = self.open_blob_store()?;
        let mut missing_local_blob_hashes = Vec::new();
        for blob_hash in blob_hashes {
            if !chaft_media::is_canonical_blob_hash(&blob_hash) {
                tracing::warn!("skipping non-canonical attachment blob hash in missing-blob fetch");
                continue;
            }
            if blob_store.has_complete_blob(&blob_hash)? {
                continue;
            }
            missing_local_blob_hashes.push(blob_hash);
        }
        if missing_local_blob_hashes.is_empty() {
            return Ok(Vec::new());
        }
        let fetched_blobs = match transport
            .fetch_blobs(peer, missing_local_blob_hashes.clone())
            .await
        {
            Ok(blobs) => blobs,
            Err(error) if chaft_net_direct::response_error_may_be_oversized_response(&error) => {
                tracing::warn!(
                    reason = %error,
                    "batch fetch_blobs hit oversized response; falling back to per-hash chunked fetch"
                );
                std::collections::HashMap::new()
            }
            Err(error) => return Err(error.into()),
        };
        let mut pending_blob_hashes = Vec::new();
        for blob_hash in missing_local_blob_hashes {
            match fetched_blobs.get(&blob_hash) {
                Some(bytes) => {
                    blob_store.put_bytes_with_hash(&blob_hash, bytes)?;
                    pulled.fetched_blob_hashes.push(blob_hash);
                }
                None => match transport.fetch_blob_chunked(peer, &blob_hash).await? {
                    Some(bytes) => {
                        blob_store.put_bytes_with_hash(&blob_hash, &bytes)?;
                        pulled.fetched_blob_hashes.push(blob_hash);
                    }
                    None => {
                        pulled.missing_blob_hashes.push(blob_hash.clone());
                        pending_blob_hashes.push(blob_hash);
                    }
                },
            }
        }
        Ok(pending_blob_hashes)
    }

    pub(super) fn inbound_blob_repair_workspace(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<InboundBlobRepairWorkspace>, RuntimeError> {
        let _guard = INBOUND_BLOB_REPAIR_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let ledger = self.read_inbound_blob_repair_ledger().unwrap_or_default();
        Ok(ledger
            .workspaces
            .into_iter()
            .find(|workspace| workspace.workspace_id == workspace_id.0))
    }

    pub(super) fn update_inbound_blob_repair_workspace(
        &self,
        workspace_id: &WorkspaceId,
        last_full_scan_unix_ms: Option<u64>,
        pending_blob_hashes: Vec<String>,
    ) -> Result<(), RuntimeError> {
        let _guard = INBOUND_BLOB_REPAIR_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_inbound_blob_repair_ledger().unwrap_or_default();
        let workspace = match ledger
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.workspace_id == workspace_id.0)
        {
            Some(workspace) => workspace,
            None => {
                if ledger.workspaces.len() >= INBOUND_BLOB_REPAIR_MAX_WORKSPACES {
                    ledger.workspaces.remove(0);
                }
                ledger.workspaces.push(InboundBlobRepairWorkspace {
                    workspace_id: workspace_id.0.clone(),
                    ..InboundBlobRepairWorkspace::default()
                });
                ledger
                    .workspaces
                    .last_mut()
                    .expect("workspace was inserted")
            }
        };
        if let Some(last_full_scan_unix_ms) = last_full_scan_unix_ms {
            workspace.last_full_scan_unix_ms = last_full_scan_unix_ms;
        }
        workspace.pending_blob_hashes = pending_blob_hashes
            .into_iter()
            .filter(|hash| valid_blob_hash_for_repair_ledger(hash))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(INBOUND_BLOB_REPAIR_MAX_HASHES_PER_WORKSPACE)
            .collect();
        // This ledger is derived retry-scheduler metadata. A read-only data
        // directory or interrupted cache write must not fail event sync; the
        // next poll safely falls back to a bounded full blob scan.
        let _ = self.write_inbound_blob_repair_ledger(&ledger);
        Ok(())
    }

    pub(super) fn read_inbound_blob_repair_ledger(
        &self,
    ) -> Result<InboundBlobRepairLedger, RuntimeError> {
        let path = self.paths.data_dir.join(INBOUND_BLOB_REPAIR_LEDGER_FILE);
        let Some(bytes) = read_local_metadata_file_with_limit(
            &path,
            INBOUND_BLOB_REPAIR_LEDGER_MAX_BYTES,
            "inbound blob repair ledger",
        )?
        else {
            return Ok(InboundBlobRepairLedger::default());
        };
        let Ok(mut ledger) = serde_json::from_slice::<InboundBlobRepairLedger>(&bytes) else {
            return Ok(InboundBlobRepairLedger::default());
        };
        if ledger.schema_version != INBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION {
            return Ok(InboundBlobRepairLedger::default());
        }
        if ledger.workspaces.len() > INBOUND_BLOB_REPAIR_MAX_WORKSPACES {
            let remove_count = ledger.workspaces.len() - INBOUND_BLOB_REPAIR_MAX_WORKSPACES;
            ledger.workspaces.drain(0..remove_count);
        }
        for workspace in &mut ledger.workspaces {
            workspace
                .pending_blob_hashes
                .retain(|hash| valid_blob_hash_for_repair_ledger(hash));
            workspace
                .pending_blob_hashes
                .truncate(INBOUND_BLOB_REPAIR_MAX_HASHES_PER_WORKSPACE);
        }
        Ok(ledger)
    }

    pub(super) fn write_inbound_blob_repair_ledger(
        &self,
        ledger: &InboundBlobRepairLedger,
    ) -> Result<(), RuntimeError> {
        let path = self.paths.data_dir.join(INBOUND_BLOB_REPAIR_LEDGER_FILE);
        let bytes = serde_json::to_vec(ledger)?;
        write_derived_cache_file(&path, &bytes)
    }

    pub async fn sync_workspace_with_peer<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<SyncedWorkspace, RuntimeError>
    where
        T: ChaftTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let remote_event_ids = transport
            .fetch_workspace_inventory(peer, &workspace_id)
            .await?;
        let initial_plan = plan_workspace_sync(&self.store, &workspace_id, remote_event_ids)?;
        let publication = if initial_plan.publish_event_ids().is_empty() {
            Ok(Self::empty_published_workspace(workspace_id.clone()))
        } else {
            self.publish_workspace_to_peer_with_plan(
                transport,
                peer,
                workspace_id.clone(),
                &initial_plan,
            )
            .await
        };
        let publication = match publication {
            Err(error) if initial_plan.request_event_ids().is_empty() => return Err(error),
            result => result,
        };
        let pull = pull_workspace_from_peer_with_plan(
            transport,
            peer,
            &self.store,
            workspace_id.clone(),
            &initial_plan,
        )
        .await
        .map_err(RuntimeError::from)
        .and_then(|report| self.finish_workspace_pull(workspace_id.clone(), report));
        let (mut published, pulled) = match publication {
            Ok(published) => (published, pull?),
            Err(error) => {
                return Self::closed_sync_after_publish_failure(workspace_id, error, pull);
            }
        };
        if pulled.has_local_generated_events() {
            let followup_plan = self.followup_sync_plan(&workspace_id, &initial_plan)?;
            let followup = self
                .publish_workspace_to_peer_with_plan(
                    transport,
                    peer,
                    workspace_id.clone(),
                    &followup_plan,
                )
                .await?;
            merge_published_workspace(&mut published, followup);
        }
        Ok(SyncedWorkspace {
            workspace_id: workspace_id.0,
            published,
            pulled,
        })
    }

    pub async fn sync_workspace_direct<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<SyncedWorkspace, RuntimeError>
    where
        T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let remote_event_ids = transport
            .fetch_workspace_inventory(peer, &workspace_id)
            .await?;
        let initial_plan = plan_workspace_sync(&self.store, &workspace_id, remote_event_ids)?;
        self.sync_workspace_direct_with_initial_plan(transport, peer, workspace_id, initial_plan)
            .await
    }

    pub(super) async fn sync_workspace_direct_with_initial_plan<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
        initial_plan: WorkspaceSyncPlan,
    ) -> Result<SyncedWorkspace, RuntimeError>
    where
        T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
    {
        let outbound_blob_repair_due =
            self.outbound_blob_full_repair_due(&workspace_id, peer, initial_plan.local_event_ids());
        let ran_outbound_blob_scan =
            !initial_plan.publish_event_ids().is_empty() || outbound_blob_repair_due;
        let mut published = if !ran_outbound_blob_scan {
            Self::empty_published_workspace(workspace_id.clone())
        } else {
            let published = match self
                .publish_workspace_direct_with_plan(
                    transport,
                    peer,
                    workspace_id.clone(),
                    &initial_plan,
                )
                .await
            {
                Ok(published) => published,
                Err(error) if !initial_plan.request_event_ids().is_empty() => {
                    // A returning device can still have an outbound write
                    // after the owner has deleted the workspace. Let it fetch
                    // the signed deletion even if that pending write is refused.
                    let pull = self
                        .pull_workspace_direct_with_plan(
                            transport,
                            peer,
                            workspace_id.clone(),
                            &initial_plan,
                            false,
                        )
                        .await;
                    return Self::closed_sync_after_publish_failure(workspace_id, error, pull);
                }
                Err(error) => return Err(error),
            };
            self.record_outbound_blob_full_repair(
                &workspace_id,
                peer,
                initial_plan.local_event_ids(),
            )?;
            published
        };
        let pulled = self
            .pull_workspace_direct_with_plan(
                transport,
                peer,
                workspace_id.clone(),
                &initial_plan,
                false,
            )
            .await?;
        if pulled.has_local_generated_events() {
            let followup_plan = self.followup_sync_plan(&workspace_id, &initial_plan)?;
            let followup = self
                .publish_workspace_direct_with_plan(
                    transport,
                    peer,
                    workspace_id.clone(),
                    &followup_plan,
                )
                .await?;
            self.record_outbound_blob_full_repair(
                &workspace_id,
                peer,
                followup_plan.local_event_ids(),
            )?;
            merge_published_workspace(&mut published, followup);
        }
        if !pulled.deleted && self.has_pending_outbound_blob_transfers(&workspace_id)? {
            let retry = self
                .retry_pending_blob_transfers_direct(
                    transport,
                    workspace_id.clone(),
                    std::slice::from_ref(peer),
                )
                .await?;
            Self::merge_blob_retry_into_published(&mut published, retry);
        }

        Ok(SyncedWorkspace {
            workspace_id: workspace_id.0,
            published,
            pulled,
        })
    }

    pub(super) fn empty_published_workspace(workspace_id: WorkspaceId) -> PublishedWorkspace {
        PublishedWorkspace::from_parts(
            workspace_id.0,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
    }

    pub(super) fn followup_sync_plan(
        &self,
        workspace_id: &WorkspaceId,
        initial_plan: &WorkspaceSyncPlan,
    ) -> Result<WorkspaceSyncPlan, RuntimeError> {
        // Treat the initial local inventory as already considered by the first
        // publish pass. This makes the follow-up plan contain only events that
        // local pull finalization generated, while still avoiding another
        // remote inventory request.
        let known_remote_event_ids = initial_plan
            .remote_event_ids()
            .iter()
            .chain(initial_plan.local_event_ids())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        plan_workspace_sync(&self.store, workspace_id, known_remote_event_ids).map_err(Into::into)
    }

    pub(super) fn has_pending_outbound_blob_transfers(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<bool, RuntimeError> {
        Ok(self
            .read_blob_transfer_ledger()?
            .entries
            .iter()
            .any(|entry| {
                entry.workspace_id == workspace_id.0
                    && entry.status != BlobTransferStatus::Succeeded
            }))
    }

    pub(super) fn outbound_blob_full_repair_due(
        &self,
        workspace_id: &WorkspaceId,
        peer: &PeerAddress,
        local_event_ids: &[EventId],
    ) -> bool {
        let _guard = OUTBOUND_BLOB_REPAIR_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let ledger = self.read_outbound_blob_repair_ledger().unwrap_or_default();
        let expected_fingerprint = event_inventory_fingerprint(local_event_ids);
        ledger
            .peers
            .iter()
            .find(|entry| {
                entry.workspace_id == workspace_id.0
                    && entry.peer_id == peer.peer_id.0
                    && entry.peer_endpoint == peer.endpoint
            })
            .is_none_or(|entry| {
                entry.local_inventory_fingerprint != expected_fingerprint
                    || now_unix_ms().saturating_sub(entry.last_full_scan_unix_ms)
                        >= OUTBOUND_BLOB_FULL_REPAIR_INTERVAL_MS
            })
    }

    pub(super) fn record_outbound_blob_full_repair(
        &self,
        workspace_id: &WorkspaceId,
        peer: &PeerAddress,
        local_event_ids: &[EventId],
    ) -> Result<(), RuntimeError> {
        let _guard = OUTBOUND_BLOB_REPAIR_LEDGER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self.read_outbound_blob_repair_ledger().unwrap_or_default();
        let entry = match ledger.peers.iter_mut().find(|entry| {
            entry.workspace_id == workspace_id.0
                && entry.peer_id == peer.peer_id.0
                && entry.peer_endpoint == peer.endpoint
        }) {
            Some(entry) => entry,
            None => {
                if ledger.peers.len() >= OUTBOUND_BLOB_REPAIR_MAX_PEERS {
                    ledger.peers.remove(0);
                }
                ledger.peers.push(OutboundBlobRepairPeer {
                    workspace_id: workspace_id.0.clone(),
                    peer_id: peer.peer_id.0.clone(),
                    peer_endpoint: peer.endpoint.clone(),
                    ..OutboundBlobRepairPeer::default()
                });
                ledger.peers.last_mut().expect("peer was inserted")
            }
        };
        entry.local_inventory_fingerprint = event_inventory_fingerprint(local_event_ids);
        entry.last_full_scan_unix_ms = now_unix_ms();
        // This file only schedules a repeatable repair scan. If persistence is
        // unavailable, leave the scan due rather than failing event sync.
        let _ = self.write_outbound_blob_repair_ledger(&ledger);
        Ok(())
    }

    pub(super) fn read_outbound_blob_repair_ledger(
        &self,
    ) -> Result<OutboundBlobRepairLedger, RuntimeError> {
        let path = self.paths.data_dir.join(OUTBOUND_BLOB_REPAIR_LEDGER_FILE);
        let Some(bytes) = read_local_metadata_file_with_limit(
            &path,
            OUTBOUND_BLOB_REPAIR_LEDGER_MAX_BYTES,
            "outbound blob repair ledger",
        )?
        else {
            return Ok(OutboundBlobRepairLedger::default());
        };
        let Ok(mut ledger) = serde_json::from_slice::<OutboundBlobRepairLedger>(&bytes) else {
            return Ok(OutboundBlobRepairLedger::default());
        };
        if ledger.schema_version != OUTBOUND_BLOB_REPAIR_LEDGER_SCHEMA_VERSION {
            return Ok(OutboundBlobRepairLedger::default());
        }
        if ledger.peers.len() > OUTBOUND_BLOB_REPAIR_MAX_PEERS {
            let remove_count = ledger.peers.len() - OUTBOUND_BLOB_REPAIR_MAX_PEERS;
            ledger.peers.drain(0..remove_count);
        }
        Ok(ledger)
    }

    pub(super) fn write_outbound_blob_repair_ledger(
        &self,
        ledger: &OutboundBlobRepairLedger,
    ) -> Result<(), RuntimeError> {
        let path = self.paths.data_dir.join(OUTBOUND_BLOB_REPAIR_LEDGER_FILE);
        let bytes = serde_json::to_vec(ledger)?;
        write_derived_cache_file(&path, &bytes)
    }

    pub(super) fn merge_blob_retry_into_published(
        published: &mut PublishedWorkspace,
        retry: BlobTransferRetryReport,
    ) {
        let mut published_hashes = published
            .published_blob_hashes
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        for blob_hash in retry.retried_blob_hashes {
            if published_hashes.insert(blob_hash.clone()) {
                published.published_blob_hashes.push(blob_hash);
            }
        }
        let mut missing_hashes = published
            .missing_blob_hashes
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        for blob_hash in retry.missing_blob_hashes {
            if missing_hashes.insert(blob_hash.clone()) {
                published.missing_blob_hashes.push(blob_hash);
            }
        }
        published
            .blob_transfer_attempts
            .extend(retry.blob_transfer_attempts);
        published.refresh_counts();
    }

    pub(super) fn pulled_workspace_from_report(
        workspace_id: WorkspaceId,
        report: PullSyncReport,
    ) -> PulledWorkspace {
        let mut pulled = PulledWorkspace {
            workspace_id: workspace_id.0,
            deleted: report.materialized_workspace_deleted,
            peer_has_workspace_history: report.peer_has_workspace_history,
            requested_event_count: 0,
            requested_event_ids: report
                .requested_event_ids
                .into_iter()
                .map(|event_id| event_id.0)
                .collect(),
            fetched_event_count: 0,
            fetched_event_ids: report
                .fetched_event_ids
                .into_iter()
                .map(|event_id| event_id.0)
                .collect(),
            fetched_blob_count: 0,
            fetched_blob_hashes: Vec::new(),
            missing_blob_count: 0,
            missing_blob_hashes: Vec::new(),
            ignored_event_count: 0,
            ignored_event_ids: report
                .ignored_event_ids
                .into_iter()
                .map(|event_id| event_id.0)
                .collect(),
            applied_event_count: 0,
            applied_event_ids: report
                .materialization
                .applied_events
                .into_iter()
                .map(|event_id| event_id.0)
                .collect(),
            invite_profile_event_count: 0,
            invite_profile_event_ids: Vec::new(),
            openmls_catchup: PulledOpenMlsCatchup::default(),
            compromise_response: None,
            gap_count: 0,
            gaps: report
                .materialization
                .gaps
                .into_iter()
                .map(|gap| PulledWorkspaceGap {
                    event_id: gap.event_id.0,
                    missing_parent_ids: gap
                        .missing_parent_ids
                        .into_iter()
                        .map(|event_id| event_id.0)
                        .collect(),
                })
                .collect(),
        };
        pulled.refresh_counts();
        pulled
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod checkpoint_tests;
