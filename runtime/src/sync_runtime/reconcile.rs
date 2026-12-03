use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io::Read,
    path::Path,
    time::UNIX_EPOCH,
};

use chaft_core::WorkspaceState;
use chaft_media::BlobAvailability;
use chaft_net::{NetError, PeerAddress};
use chaft_net_direct::BlobSyncTransport;
use chaft_types::{EventId, SignedEvent, WorkspaceId};

use crate::{
    BlobTransferAttempt, BlobTransferMode, BlobTransferStatus, DIRECT_BLOB_CHUNK_SIZE,
    DIRECT_WHOLE_BLOB_SYNC_LIMIT, LocalRuntime, OpenMlsAutoProvisionIndex, PublishedWorkspace,
    PulledOpenMlsCatchup, PulledOpenMlsChannelCatchup, RuntimeError, attachment_blob_hashes,
    planned_chunk_upload, read_local_metadata_file_with_limit, validate_workspace_id_reference,
    write_derived_cache_file,
};

use super::*;

impl LocalRuntime {
    pub fn reconcile_openmls_access(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<PulledOpenMlsCatchup, RuntimeError> {
        self.reconcile_openmls_access_with_membership_hint(workspace_id, None)
    }

    pub(super) fn reconcile_openmls_access_with_membership_hint(
        &self,
        workspace_id: WorkspaceId,
        local_membership_hint: Option<bool>,
    ) -> Result<PulledOpenMlsCatchup, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let start_snapshot = self.openmls_reconcile_snapshot(&workspace_id);
        if start_snapshot.as_ref().is_some_and(|snapshot| {
            self.openmls_reconcile_checkpoint_matches(&workspace_id, snapshot)
        }) {
            return Ok(PulledOpenMlsCatchup::default());
        }

        let catchup =
            self.reconcile_openmls_access_uncached(workspace_id.clone(), local_membership_hint)?;
        if catchup.provisioning_errors.is_empty()
            && self.openmls_workspace_auto_provisioning_is_stable(&workspace_id)
            && let (Some(start_snapshot), Some(end_snapshot)) = (
                start_snapshot,
                self.openmls_reconcile_snapshot(&workspace_id),
            )
        {
            let generated_event_ids = openmls_reconcile_generated_event_ids(&catchup);
            // Reconciliation legitimately mutates MLS secret state while
            // joining, applying, or provisioning. Cache only a stable
            // secret snapshot; the next pass after such work can record
            // it. This also prevents a concurrent, unprocessed secret
            // change from being accepted as reconciled.
            if start_snapshot.local_secret_fingerprint == end_snapshot.local_secret_fingerprint
                && openmls_reconcile_end_inventory_is_expected(
                    &start_snapshot.event_ids,
                    &end_snapshot.event_ids,
                    &generated_event_ids,
                )
            {
                self.record_openmls_reconcile_checkpoint(&workspace_id, &end_snapshot);
            }
        }
        Ok(catchup)
    }

    pub(super) fn openmls_workspace_auto_provisioning_is_stable(
        &self,
        workspace_id: &WorkspaceId,
    ) -> bool {
        if !self.openmls_workspace_group_path(workspace_id).exists() {
            return true;
        }
        let Ok(events) = self.materialized_workspace_events(workspace_id) else {
            return false;
        };
        let mut state = WorkspaceState::new(workspace_id.clone());
        if state.apply_batch(&events).is_err() {
            return false;
        }
        let is_admin = matches!(
            state
                .members
                .get(self.identity.device_id())
                .map(|member| member.role),
            Some(chaft_types::WorkspaceRole::Owner | chaft_types::WorkspaceRole::Admin)
        );
        if !is_admin {
            return true;
        }
        let Ok(Some(local_group_id)) = self.local_openmls_workspace_group_id(workspace_id) else {
            return false;
        };
        let index = OpenMlsAutoProvisionIndex::from_events(&events);
        !state.members.keys().any(|device_id| {
            device_id != self.identity.device_id()
                && !index.workspace_device_is_revoked(device_id)
                && !index.workspace_group_has_device_in_group(&local_group_id, device_id)
                && index
                    .latest_unused_key_package_id_for_device(device_id)
                    .is_some()
        })
    }

    pub(super) fn reconcile_openmls_access_uncached(
        &self,
        workspace_id: WorkspaceId,
        local_membership_hint: Option<bool>,
    ) -> Result<PulledOpenMlsCatchup, RuntimeError> {
        let has_local_group_state = self.openmls_workspace_group_path(&workspace_id).exists()
            || !self
                .local_openmls_channel_group_ids(&workspace_id)?
                .is_empty();
        if local_membership_hint == Some(false) && !has_local_group_state {
            return Ok(PulledOpenMlsCatchup::default());
        }

        // A replica or pre-authorization runtime cannot publish packages,
        // join groups, or provision members. Detect that once up front so a
        // pull does not repeatedly materialize the same history through each
        // reconciliation helper.
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        if !state.members.contains_key(self.identity.device_id()) && !has_local_group_state {
            return Ok(PulledOpenMlsCatchup::default());
        }

        let published_key_package_event_ids = self
            .ensure_openmls_device_key_packages(workspace_id.clone())?
            .into_iter()
            .map(|published| published.event_id)
            .collect();
        let mut catchup = PulledOpenMlsCatchup {
            published_key_package_event_ids,
            ..PulledOpenMlsCatchup::default()
        };

        if !self.openmls_workspace_group_path(&workspace_id).exists() {
            match self.join_openmls_workspace_group(workspace_id.clone(), None) {
                Ok(joined) => catchup.workspace_joined_event_id = Some(joined.source_event_id),
                Err(RuntimeError::OpenMlsWorkspaceGroupAlreadyExists { .. })
                | Err(RuntimeError::OpenMlsWorkspaceGroupInviteNotFound { .. })
                | Err(RuntimeError::OpenMlsPrivateKeyPackageMissing { .. }) => {}
                Err(error) => return Err(error),
            }
        }

        if self.openmls_workspace_group_path(&workspace_id).exists() {
            match self.apply_openmls_workspace_group_commits(workspace_id.clone(), None) {
                Ok(applied) => {
                    catchup.workspace_applied_event_ids = applied.applied_event_ids;
                    catchup.workspace_self_removed = applied.self_removed;
                }
                Err(RuntimeError::OpenMlsWorkspaceGroupMissing { .. }) => {}
                Err(error) => return Err(error),
            }
        }

        for channel_id in self.joinable_openmls_channel_group_ids(&workspace_id)? {
            match self.join_openmls_channel_group(workspace_id.clone(), channel_id.clone(), None) {
                Ok(joined) => {
                    catchup.channel_groups.push(PulledOpenMlsChannelCatchup {
                        channel_id: channel_id.0,
                        event_count: 0,
                        joined_event_id: Some(joined.source_event_id),
                        applied_event_ids: Vec::new(),
                        provisioned_event_ids: Vec::new(),
                        self_removed: false,
                    });
                }
                Err(RuntimeError::OpenMlsChannelGroupAlreadyExists { .. })
                | Err(RuntimeError::OpenMlsChannelGroupInviteNotFound { .. })
                | Err(RuntimeError::OpenMlsPrivateKeyPackageMissing { .. }) => {}
                Err(error) => return Err(error),
            }
        }

        for channel_id in self.local_openmls_channel_group_ids(&workspace_id)? {
            match self.apply_openmls_channel_group_commits(
                workspace_id.clone(),
                channel_id.clone(),
                None,
            ) {
                Ok(applied) => {
                    let channel_id_string = channel_id.0;
                    let Some(existing) = catchup
                        .channel_groups
                        .iter_mut()
                        .find(|group| group.channel_id == channel_id_string)
                    else {
                        if applied.applied_event_ids.is_empty() && !applied.self_removed {
                            continue;
                        }
                        catchup.channel_groups.push(PulledOpenMlsChannelCatchup {
                            channel_id: channel_id_string,
                            event_count: 0,
                            joined_event_id: None,
                            applied_event_ids: applied.applied_event_ids,
                            provisioned_event_ids: Vec::new(),
                            self_removed: applied.self_removed,
                        });
                        continue;
                    };
                    existing.applied_event_ids = applied.applied_event_ids;
                    existing.self_removed |= applied.self_removed;
                }
                Err(RuntimeError::OpenMlsChannelGroupMissing { .. }) => {}
                Err(error) => return Err(error),
            }
        }

        catchup.workspace_provisioned_event_ids =
            self.auto_provision_openmls_workspace_members(&workspace_id);
        let (created_channel_group_ids, provisioned_channel_members) =
            self.auto_provision_openmls_channel_members(&workspace_id, &events)?;
        catchup.created_channel_group_ids = created_channel_group_ids;
        for provisioned in provisioned_channel_members {
            catchup
                .channel_provisioning_outcomes
                .extend(provisioned.outcomes.clone());
            catchup.provisioning_errors.extend(
                provisioned
                    .outcomes
                    .iter()
                    .filter_map(|outcome| outcome.provisioning_error.clone()),
            );
            let Some(existing) = catchup
                .channel_groups
                .iter_mut()
                .find(|group| group.channel_id == provisioned.channel_id)
            else {
                catchup.channel_groups.push(PulledOpenMlsChannelCatchup {
                    channel_id: provisioned.channel_id,
                    event_count: 0,
                    joined_event_id: None,
                    applied_event_ids: Vec::new(),
                    provisioned_event_ids: provisioned.event_ids,
                    self_removed: false,
                });
                continue;
            };
            existing.provisioned_event_ids.extend(provisioned.event_ids);
        }

        catchup.refresh_counts();
        Ok(catchup)
    }

    pub(super) fn openmls_reconcile_snapshot(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Option<OpenMlsReconcileSnapshot> {
        let event_ids = self
            .store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .ok()?;
        let event_inventory_fingerprint = event_inventory_fingerprint(&event_ids);
        let workspace_keys_dir = self.paths.workspace_keys_dir.join(&workspace_id.0);
        let local_secret_fingerprint = openmls_reconcile_secret_fingerprint(&workspace_keys_dir)?;
        Some(OpenMlsReconcileSnapshot {
            event_ids,
            event_inventory_fingerprint,
            local_secret_fingerprint,
        })
    }

    pub(super) fn openmls_reconcile_checkpoint_matches(
        &self,
        workspace_id: &WorkspaceId,
        snapshot: &OpenMlsReconcileSnapshot,
    ) -> bool {
        let _guard = OPENMLS_RECONCILE_CHECKPOINT_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let ledger = self
            .read_openmls_reconcile_checkpoint_ledger()
            .unwrap_or_default();
        ledger.entries.iter().any(|entry| {
            entry.workspace_id == workspace_id.0
                && entry.device_id == self.identity.device_id().0
                && entry.event_inventory_fingerprint == snapshot.event_inventory_fingerprint
                && entry.local_secret_fingerprint == snapshot.local_secret_fingerprint
        })
    }

    pub(super) fn record_openmls_reconcile_checkpoint(
        &self,
        workspace_id: &WorkspaceId,
        snapshot: &OpenMlsReconcileSnapshot,
    ) {
        let _guard = OPENMLS_RECONCILE_CHECKPOINT_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ledger = self
            .read_openmls_reconcile_checkpoint_ledger()
            .unwrap_or_default();
        ledger.entries.retain(|entry| {
            entry.workspace_id != workspace_id.0 || entry.device_id != self.identity.device_id().0
        });
        if ledger.entries.len() >= OPENMLS_RECONCILE_CHECKPOINT_MAX_ENTRIES {
            let remove_count = ledger.entries.len() + 1 - OPENMLS_RECONCILE_CHECKPOINT_MAX_ENTRIES;
            ledger.entries.drain(0..remove_count);
        }
        ledger.entries.push(OpenMlsReconcileCheckpointEntry {
            workspace_id: workspace_id.0.clone(),
            device_id: self.identity.device_id().0.clone(),
            event_inventory_fingerprint: snapshot.event_inventory_fingerprint.clone(),
            local_secret_fingerprint: snapshot.local_secret_fingerprint.clone(),
        });
        // This checkpoint only suppresses repeatable derived work. A corrupt,
        // oversized, or unwritable cache must leave reconciliation enabled.
        let _ = self.write_openmls_reconcile_checkpoint_ledger(&ledger);
    }

    pub(super) fn read_openmls_reconcile_checkpoint_ledger(
        &self,
    ) -> Result<OpenMlsReconcileCheckpointLedger, RuntimeError> {
        let path = self.paths.data_dir.join(OPENMLS_RECONCILE_CHECKPOINT_FILE);
        let Some(bytes) = read_local_metadata_file_with_limit(
            &path,
            OPENMLS_RECONCILE_CHECKPOINT_MAX_BYTES,
            "OpenMLS reconcile checkpoint",
        )?
        else {
            return Ok(OpenMlsReconcileCheckpointLedger::default());
        };
        let Ok(mut ledger) = serde_json::from_slice::<OpenMlsReconcileCheckpointLedger>(&bytes)
        else {
            return Ok(OpenMlsReconcileCheckpointLedger::default());
        };
        if ledger.schema_version != OPENMLS_RECONCILE_CHECKPOINT_SCHEMA_VERSION {
            return Ok(OpenMlsReconcileCheckpointLedger::default());
        }
        if ledger.entries.len() > OPENMLS_RECONCILE_CHECKPOINT_MAX_ENTRIES {
            let remove_count = ledger.entries.len() - OPENMLS_RECONCILE_CHECKPOINT_MAX_ENTRIES;
            ledger.entries.drain(0..remove_count);
        }
        Ok(ledger)
    }

    pub(super) fn write_openmls_reconcile_checkpoint_ledger(
        &self,
        ledger: &OpenMlsReconcileCheckpointLedger,
    ) -> Result<(), RuntimeError> {
        let path = self.paths.data_dir.join(OPENMLS_RECONCILE_CHECKPOINT_FILE);
        let bytes = serde_json::to_vec(ledger)?;
        write_derived_cache_file(&path, &bytes)
    }

    pub(super) async fn retry_blob_transfer_to_peer<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: &str,
        blob_hash: &str,
        bytes: Vec<u8>,
        remote_availability: Option<&BlobAvailability>,
    ) -> Result<(BlobTransferAttempt, bool), RuntimeError>
    where
        T: BlobSyncTransport,
    {
        if bytes.len() > DIRECT_WHOLE_BLOB_SYNC_LIMIT {
            let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
                planned_chunk_upload(&bytes, remote_availability);
            let attempt = self.record_blob_transfer_started(
                workspace_id,
                peer,
                blob_hash,
                BlobTransferMode::ChunkedBlob,
                bytes.len() as u64,
                Some(chunk_size),
                chunk_hashes,
                planned_chunk_hashes,
                remote_available_chunk_hashes,
            )?;
            return match transport
                .put_blob_chunked(peer, bytes, DIRECT_BLOB_CHUNK_SIZE)
                .await
            {
                Ok(_) => self
                    .record_blob_transfer_finished(&attempt, BlobTransferStatus::Succeeded, None)
                    .map(|attempt| (attempt, false)),
                Err(error) => {
                    let suspect_protocol_error = matches!(error, NetError::Protocol(_));
                    self.record_blob_transfer_finished(
                        &attempt,
                        BlobTransferStatus::Failed,
                        Some(error.to_string()),
                    )
                    .map(|attempt| (attempt, suspect_protocol_error))
                }
            };
        }

        let attempt = self.record_blob_transfer_started(
            workspace_id,
            peer,
            blob_hash,
            BlobTransferMode::WholeBlob,
            bytes.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )?;
        match transport.put_blobs(peer, vec![bytes]).await {
            Ok(_) => self
                .record_blob_transfer_finished(&attempt, BlobTransferStatus::Succeeded, None)
                .map(|attempt| (attempt, false)),
            Err(error) => {
                let suspect_protocol_error = matches!(error, NetError::Protocol(_));
                self.record_blob_transfer_finished(
                    &attempt,
                    BlobTransferStatus::Failed,
                    Some(error.to_string()),
                )
                .map(|attempt| (attempt, suspect_protocol_error))
            }
        }
    }

    pub(super) async fn publish_materialized_event_blobs_direct<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        events: &[SignedEvent],
        published: &mut PublishedWorkspace,
    ) -> Result<(), RuntimeError>
    where
        T: BlobSyncTransport,
    {
        let blob_hashes = attachment_blob_hashes(events)
            .into_iter()
            .filter(|hash| {
                let valid = chaft_media::is_canonical_blob_hash(hash);
                if !valid {
                    tracing::warn!("skipping non-canonical attachment blob hash during publish");
                }
                valid
            })
            .collect::<Vec<_>>();
        if blob_hashes.is_empty() {
            return Ok(());
        }

        let blob_store = self.open_blob_store()?;
        let remote_blob_availability = transport
            .fetch_blob_availabilities(peer, blob_hashes.clone())
            .await?;
        let mut blobs_to_publish = Vec::new();
        let mut chunked_blobs_to_publish = Vec::new();

        for blob_hash in blob_hashes {
            if remote_blob_availability
                .get(&blob_hash)
                .is_some_and(|availability| availability.is_complete())
            {
                published.blob_transfer_attempts.extend(
                    self.reconcile_completed_blob_transfer_attempts(
                        &published.workspace_id,
                        peer,
                        &blob_hash,
                    )?,
                );
                continue;
            }
            match blob_store.get_complete_bytes(&blob_hash)? {
                Some(bytes) if bytes.len() > DIRECT_WHOLE_BLOB_SYNC_LIMIT => {
                    chunked_blobs_to_publish.push((blob_hash, bytes));
                }
                Some(bytes) => blobs_to_publish.push((blob_hash, bytes)),
                None => published.missing_blob_hashes.push(blob_hash),
            }
        }
        if !blobs_to_publish.is_empty() {
            let attempts = blobs_to_publish
                .iter()
                .map(|(blob_hash, bytes)| {
                    self.record_blob_transfer_started(
                        &published.workspace_id,
                        peer,
                        blob_hash,
                        BlobTransferMode::WholeBlob,
                        bytes.len() as u64,
                        None,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            match transport
                .put_blobs(
                    peer,
                    blobs_to_publish
                        .iter()
                        .map(|(_, bytes)| bytes.clone())
                        .collect(),
                )
                .await
            {
                Ok(_) => {
                    for attempt in &attempts {
                        let finished = self.record_blob_transfer_finished(
                            attempt,
                            BlobTransferStatus::Succeeded,
                            None,
                        )?;
                        published.blob_transfer_attempts.push(finished);
                    }
                }
                Err(error) => {
                    let message = error.to_string();
                    for attempt in &attempts {
                        let finished = self.record_blob_transfer_finished(
                            attempt,
                            BlobTransferStatus::Failed,
                            Some(message.clone()),
                        )?;
                        published.blob_transfer_attempts.push(finished);
                    }
                    return Err(error.into());
                }
            }
            published
                .published_blob_hashes
                .extend(blobs_to_publish.into_iter().map(|(hash, _)| hash));
        }
        for (blob_hash, bytes) in chunked_blobs_to_publish {
            let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
                planned_chunk_upload(&bytes, remote_blob_availability.get(&blob_hash));
            let attempt = self.record_blob_transfer_started(
                &published.workspace_id,
                peer,
                &blob_hash,
                BlobTransferMode::ChunkedBlob,
                bytes.len() as u64,
                Some(chunk_size),
                chunk_hashes,
                planned_chunk_hashes,
                remote_available_chunk_hashes,
            )?;
            match transport
                .put_blob_chunked(peer, bytes, DIRECT_BLOB_CHUNK_SIZE)
                .await
            {
                Ok(_) => {
                    let finished = self.record_blob_transfer_finished(
                        &attempt,
                        BlobTransferStatus::Succeeded,
                        None,
                    )?;
                    published.blob_transfer_attempts.push(finished);
                }
                Err(error) => {
                    let message = error.to_string();
                    let finished = self.record_blob_transfer_finished(
                        &attempt,
                        BlobTransferStatus::Failed,
                        Some(message),
                    )?;
                    published.blob_transfer_attempts.push(finished);
                    return Err(error.into());
                }
            }
            published.published_blob_hashes.push(blob_hash);
        }

        Ok(())
    }
}

pub(crate) fn valid_blob_hash_for_repair_ledger(hash: &str) -> bool {
    hash.len() == blake3::OUT_LEN * 2
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn event_inventory_fingerprint(event_ids: &[EventId]) -> String {
    let mut hasher = blake3::Hasher::new();
    for event_id in event_ids {
        hasher.update(&(event_id.0.len() as u64).to_le_bytes());
        hasher.update(event_id.0.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

pub(crate) fn openmls_reconcile_generated_event_ids(
    catchup: &PulledOpenMlsCatchup,
) -> Vec<EventId> {
    catchup
        .published_key_package_event_ids
        .iter()
        .chain(catchup.workspace_provisioned_event_ids.iter())
        .chain(
            catchup
                .channel_groups
                .iter()
                .flat_map(|group| group.provisioned_event_ids.iter()),
        )
        .cloned()
        .map(EventId)
        .collect()
}

pub(crate) fn openmls_reconcile_end_inventory_is_expected(
    start_event_ids: &[EventId],
    end_event_ids: &[EventId],
    generated_event_ids: &[EventId],
) -> bool {
    if !end_event_ids.starts_with(start_event_ids) {
        return false;
    }

    let start_ids = start_event_ids.iter().collect::<BTreeSet<_>>();
    if start_ids.len() != start_event_ids.len() {
        return false;
    }
    let generated_ids = generated_event_ids.iter().collect::<BTreeSet<_>>();
    if generated_ids.len() != generated_event_ids.len()
        || generated_ids
            .iter()
            .any(|event_id| start_ids.contains(event_id))
        || end_event_ids.len() != start_event_ids.len() + generated_event_ids.len()
    {
        return false;
    }

    let end_ids = end_event_ids.iter().collect::<BTreeSet<_>>();
    end_ids.len() == end_event_ids.len()
        && end_ids == start_ids.union(&generated_ids).copied().collect()
}

pub(crate) fn openmls_reconcile_secret_fingerprint(workspace_keys_dir: &Path) -> Option<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"chaft-openmls-reconcile-secret-fingerprint-v1");
    let mut file_count = 0usize;
    let mut total_bytes = 0usize;

    hash_openmls_secret_directory(
        &mut hasher,
        b"key-packages",
        &workspace_keys_dir.join("mls-key-packages"),
        &mut file_count,
        &mut total_bytes,
    )?;
    hash_openmls_secret_file_slot(
        &mut hasher,
        b"workspace-group",
        &workspace_keys_dir.join("mls-groups").join("workspace.json"),
        &mut file_count,
        &mut total_bytes,
    )?;
    hash_openmls_secret_directory(
        &mut hasher,
        b"channel-groups",
        &workspace_keys_dir.join("mls-groups").join("channels"),
        &mut file_count,
        &mut total_bytes,
    )?;

    Some(hasher.finalize().to_hex().to_string())
}

pub(crate) fn hash_openmls_secret_directory(
    hasher: &mut blake3::Hasher,
    label: &[u8],
    directory: &Path,
    file_count: &mut usize,
    total_bytes: &mut usize,
) -> Option<()> {
    hash_framed_bytes(hasher, label);
    let before = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            hasher.update(&[0]);
            return Some(());
        }
        Err(_) => return None,
    };
    if !before.file_type().is_dir() {
        return None;
    }
    let before_modified = metadata_modified_stamp(&before)?;
    hasher.update(&[1]);
    hash_metadata_stamp(hasher, &before, before_modified);

    let mut paths = fs::read_dir(directory)
        .ok()?
        .map(|entry| entry.map(|entry| entry.path()).ok())
        .collect::<Option<Vec<_>>>()?;
    paths.sort();
    if file_count.saturating_add(paths.len()) > OPENMLS_RECONCILE_SECRET_MAX_FILES {
        return None;
    }
    for path in paths {
        let name = path.file_name()?.as_encoded_bytes();
        hash_framed_bytes(hasher, name);
        hash_openmls_secret_file(hasher, &path, file_count, total_bytes)?;
    }

    let after = fs::symlink_metadata(directory).ok()?;
    if !after.file_type().is_dir()
        || metadata_modified_stamp(&after)? != before_modified
        || after.len() != before.len()
    {
        return None;
    }
    Some(())
}

pub(crate) fn hash_openmls_secret_file_slot(
    hasher: &mut blake3::Hasher,
    label: &[u8],
    path: &Path,
    file_count: &mut usize,
    total_bytes: &mut usize,
) -> Option<()> {
    hash_framed_bytes(hasher, label);
    match fs::symlink_metadata(path) {
        Ok(_) => {
            hasher.update(&[1]);
            hash_openmls_secret_file(hasher, path, file_count, total_bytes)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            hasher.update(&[0]);
            Some(())
        }
        Err(_) => None,
    }
}

pub(crate) fn hash_openmls_secret_file(
    hasher: &mut blake3::Hasher,
    path: &Path,
    file_count: &mut usize,
    total_bytes: &mut usize,
) -> Option<()> {
    let before = fs::symlink_metadata(path).ok()?;
    if !before.file_type().is_file() {
        return None;
    }
    let before_modified = metadata_modified_stamp(&before)?;
    let expected_len = usize::try_from(before.len()).ok()?;
    if file_count.saturating_add(1) > OPENMLS_RECONCILE_SECRET_MAX_FILES
        || total_bytes.saturating_add(expected_len) > OPENMLS_RECONCILE_SECRET_MAX_TOTAL_BYTES
    {
        return None;
    }

    hash_metadata_stamp(hasher, &before, before_modified);
    let mut file = File::open(path).ok()?;
    let mut read_len = 0usize;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        read_len = read_len.checked_add(count)?;
        if read_len > expected_len {
            return None;
        }
        hasher.update(&buffer[..count]);
    }
    if read_len != expected_len {
        return None;
    }

    let after = fs::symlink_metadata(path).ok()?;
    if !after.file_type().is_file()
        || after.len() != before.len()
        || metadata_modified_stamp(&after)? != before_modified
    {
        return None;
    }
    *file_count += 1;
    *total_bytes += read_len;
    Some(())
}

pub(crate) fn metadata_modified_stamp(metadata: &Metadata) -> Option<(u64, u32)> {
    let duration = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((duration.as_secs(), duration.subsec_nanos()))
}

pub(crate) fn hash_metadata_stamp(
    hasher: &mut blake3::Hasher,
    metadata: &Metadata,
    modified: (u64, u32),
) {
    hasher.update(&metadata.len().to_le_bytes());
    hasher.update(&modified.0.to_le_bytes());
    hasher.update(&modified.1.to_le_bytes());
}

pub(crate) fn hash_framed_bytes(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}
