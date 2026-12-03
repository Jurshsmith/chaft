use std::{collections::HashMap, sync::RwLock};

use openmls::prelude::{
    BasicCredential, GroupId, MlsGroup, MlsMessageIn, OpenMlsCrypto, OpenMlsProvider,
    ProcessedMessageContent,
};
use openmls_rust_crypto::{MemoryStorage, OpenMlsRustCrypto};

use crate::{
    MlsError,
    codec::{
        base64_decode, base64_encode, ciphersuite_label, group_id_matches_protocol,
        group_protocol_supported, hex_decode, hex_lower, tls_deserialize_exact,
        validate_payload_size,
    },
    commit_policy::{
        ExpectedMlsCommitOperation, credential_identity, group_member_identities,
        verify_and_extract_staged_commit,
    },
    types::{
        ExportedMlsWorkspaceContentKey, MAX_RETAINED_BRANCH_SNAPSHOTS,
        MAX_RETAINED_COMMIT_EVENT_IDS, MAX_RETAINED_MLS_CONTENT_KEYS, MlsGroupSnapshotMetadata,
        PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V1, PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2,
        PersistedMlsBranchSnapshot, PersistedMlsContentKey, PersistedMlsWorkspaceGroupState,
        PersistedOpenMlsStorageEntry, RecoveredMlsProposal, ResolvedMlsFork,
        ValidatedMlsWorkspaceGroup, content_key_protocol_for_group, derived_content_key_id,
    },
};
use chaft_types::{OPENMLS_COMMIT_MAX_BYTES, OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES};

const OPENMLS_WORKSPACE_CONTENT_KEY_LABEL: &str = "chaft workspace content key v1";
const OPENMLS_WORKSPACE_CONTENT_KEY_CONTEXT: &[u8] =
    b"chaft:v1:workspace-message-and-attachment-content-key";
pub(crate) const OPENMLS_WORKSPACE_CONTENT_KEY_LEN: usize = 32;

pub struct ForkCommitCandidate<'a> {
    pub event_id: &'a str,
    pub epoch: u64,
    pub precedence_rank: (u8, u8, i64, u32),
    pub commit: &'a [u8],
    pub expected: ExpectedMlsCommitOperation<'a>,
}

pub(crate) fn compute_group_context_hash(
    provider: &OpenMlsRustCrypto,
    group: &MlsGroup,
) -> Result<String, MlsError> {
    let mut input = Vec::new();
    input.extend_from_slice(group.group_id().as_slice());
    input.extend_from_slice(&group.epoch().as_u64().to_be_bytes());
    input.extend_from_slice(group.epoch_authenticator().as_slice());
    let digest = provider
        .crypto()
        .hash(group.ciphersuite().hash_algorithm(), &input)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    Ok(hex_lower(&digest))
}

pub(crate) fn storage_entries_v2(
    storage: &MemoryStorage,
) -> Result<Vec<PersistedOpenMlsStorageEntry>, MlsError> {
    let values = storage
        .values
        .read()
        .map_err(|error| MlsError::Storage(error.to_string()))?;
    let mut entries = values
        .iter()
        .map(|(key, value)| PersistedOpenMlsStorageEntry {
            key: base64_encode(key),
            value: base64_encode(value),
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(entries)
}

pub(crate) fn storage_from_entries(
    entries: &[PersistedOpenMlsStorageEntry],
    schema_version: u32,
) -> Result<MemoryStorage, MlsError> {
    let decode = if schema_version == PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V1 {
        hex_decode
    } else {
        base64_decode
    };
    let values = entries
        .iter()
        .map(|entry| Ok((decode(&entry.key)?, decode(&entry.value)?)))
        .collect::<Result<HashMap<_, _>, MlsError>>()?;

    Ok(MemoryStorage {
        values: RwLock::new(values),
    })
}

pub(crate) fn validate_loaded_group_state(
    persisted: &PersistedMlsWorkspaceGroupState,
    group: &MlsGroup,
) -> Result<ValidatedMlsWorkspaceGroup, MlsError> {
    if !group_protocol_supported(&persisted.protocol) {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }
    if !group_id_matches_protocol(group.group_id().as_slice(), &persisted.protocol) {
        return Err(MlsError::ProtocolGroupMismatch);
    }
    let credential = group
        .credential()
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let credential = BasicCredential::try_from(credential.clone())
        .map_err(|error| MlsError::Credential(error.to_string()))?;
    let identity = String::from_utf8(credential.identity().to_vec())?;
    let signature_public_key = group
        .own_leaf_node()
        .ok_or(MlsError::PersistedWorkspaceGroupMismatch)?
        .signature_key()
        .as_slice()
        .to_vec();

    if persisted.ciphersuite != ciphersuite_label(group.ciphersuite())
        || persisted.group_id != hex_lower(group.group_id().as_slice())
        || persisted.epoch != group.epoch().as_u64()
        || persisted.identity != identity
        || persisted.signature_key_pair.to_public_vec() != signature_public_key
    {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }
    let member_identities = group_member_identities(group)?;
    if !member_identities.contains(&identity) {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }

    Ok(ValidatedMlsWorkspaceGroup {
        protocol: persisted.protocol.clone(),
        ciphersuite: persisted.ciphersuite.clone(),
        group_id: persisted.group_id.clone(),
        epoch: persisted.epoch,
        identity,
        member_count: group.members().count(),
        storage_entry_count: persisted.storage_entries.len(),
    })
}

pub(crate) fn load_persisted_workspace_group(
    private_group_state: &[u8],
) -> Result<(PersistedMlsWorkspaceGroupState, OpenMlsRustCrypto, MlsGroup), MlsError> {
    validate_payload_size(
        "private group state",
        private_group_state,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    )?;
    let persisted: PersistedMlsWorkspaceGroupState = serde_json::from_slice(private_group_state)?;
    if persisted.schema_version != PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V1
        && persisted.schema_version != PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2
    {
        return Err(MlsError::UnsupportedPersistedWorkspaceGroupSchema);
    }
    if !group_protocol_supported(&persisted.protocol) {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }
    let group_id_bytes = hex_decode(&persisted.group_id)?;
    if !group_id_matches_protocol(&group_id_bytes, &persisted.protocol) {
        return Err(MlsError::ProtocolGroupMismatch);
    }
    let group_id = GroupId::from_slice(&group_id_bytes);
    let provider = OpenMlsRustCrypto::default();
    let loaded_storage =
        storage_from_entries(&persisted.storage_entries, persisted.schema_version)?;
    let values = loaded_storage
        .values
        .into_inner()
        .map_err(|error| MlsError::Storage(error.to_string()))?;
    *provider
        .storage()
        .values
        .write()
        .map_err(|error| MlsError::Storage(error.to_string()))? = values;
    let group = MlsGroup::load(provider.storage(), &group_id)
        .map_err(|error| MlsError::Storage(error.to_string()))?
        .ok_or(MlsError::PersistedWorkspaceGroupMissing)?;

    validate_loaded_group_state(&persisted, &group)?;

    Ok((persisted, provider, group))
}

pub(crate) fn persist_workspace_group_state(
    persisted: &mut PersistedMlsWorkspaceGroupState,
    provider: &OpenMlsRustCrypto,
    group: &MlsGroup,
) -> Result<(Vec<u8>, usize), MlsError> {
    if !group_protocol_supported(&persisted.protocol) {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }
    if !group_id_matches_protocol(group.group_id().as_slice(), &persisted.protocol) {
        return Err(MlsError::ProtocolGroupMismatch);
    }
    persisted.schema_version = PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2;
    persisted.ciphersuite = ciphersuite_label(group.ciphersuite()).to_owned();
    persisted.group_id = hex_lower(group.group_id().as_slice());
    persisted.epoch = group.epoch().as_u64();
    persisted.group_context_hash = compute_group_context_hash(provider, group)?;
    persisted.storage_entries = storage_entries_v2(provider.storage())?;

    let mut private_group_state = serde_json::to_vec(persisted)?;
    while private_group_state.len() > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES
        && !persisted.branch_snapshots.is_empty()
    {
        persisted.branch_snapshots.remove(0);
        private_group_state = serde_json::to_vec(persisted)?;
    }

    let mut size_pruned = 0usize;
    while private_group_state.len() > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES
        && !persisted.previous_content_keys.is_empty()
    {
        let drop_count = (persisted.previous_content_keys.len() / 8).max(1);
        persisted.previous_content_keys.drain(..drop_count);
        size_pruned = size_pruned.saturating_add(drop_count);
        private_group_state = serde_json::to_vec(persisted)?;
    }
    validate_payload_size(
        "private group state",
        &private_group_state,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    )?;
    Ok((private_group_state, size_pruned))
}

pub(crate) fn export_loaded_group_content_key(
    persisted: &PersistedMlsWorkspaceGroupState,
    provider: &OpenMlsRustCrypto,
    group: &MlsGroup,
) -> Result<ExportedMlsWorkspaceContentKey, MlsError> {
    let group_id = hex_lower(group.group_id().as_slice());
    let epoch = group.epoch().as_u64();
    let content_key = group
        .export_secret(
            provider.crypto(),
            OPENMLS_WORKSPACE_CONTENT_KEY_LABEL,
            OPENMLS_WORKSPACE_CONTENT_KEY_CONTEXT,
            OPENMLS_WORKSPACE_CONTENT_KEY_LEN,
        )
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let protocol = content_key_protocol_for_group(&persisted.protocol);
    let key_id = derived_content_key_id(
        protocol,
        &group_id,
        epoch,
        persisted.active_commit_event_id.as_deref(),
    );

    Ok(ExportedMlsWorkspaceContentKey {
        protocol: protocol.to_owned(),
        ciphersuite: ciphersuite_label(group.ciphersuite()).to_owned(),
        group_id,
        epoch,
        key_id,
        content_key,
    })
}

#[cfg(test)]
pub(crate) fn append_previous_content_key(
    persisted: &mut PersistedMlsWorkspaceGroupState,
    previous: ExportedMlsWorkspaceContentKey,
) -> usize {
    append_previous_content_key_with_commit(persisted, previous, None)
}

pub(crate) fn append_previous_content_key_with_commit(
    persisted: &mut PersistedMlsWorkspaceGroupState,
    previous: ExportedMlsWorkspaceContentKey,
    commit_event_id: Option<String>,
) -> usize {
    let already_present = persisted.previous_content_keys.iter().any(|existing| {
        if let (Some(existing_commit), Some(new_commit)) =
            (&existing.commit_event_id, &commit_event_id)
        {
            existing.epoch == previous.epoch && existing_commit == new_commit
        } else if existing.commit_event_id.is_none() && commit_event_id.is_none() {
            existing.key_id == previous.key_id
        } else {
            false
        }
    });
    if already_present {
        return 0;
    }

    persisted
        .previous_content_keys
        .push(PersistedMlsContentKey {
            protocol: previous.protocol.clone(),
            ciphersuite: previous.ciphersuite.clone(),
            group_id: previous.group_id.clone(),
            epoch: previous.epoch,
            commit_event_id,
            key_id: previous.key_id.clone(),
            content_key: previous.content_key.clone(),
        });
    persisted.previous_content_keys.sort_by(|left, right| {
        left.epoch
            .cmp(&right.epoch)
            .then_with(|| left.commit_event_id.cmp(&right.commit_event_id))
    });
    if persisted.previous_content_keys.len() > MAX_RETAINED_MLS_CONTENT_KEYS {
        let excess = persisted.previous_content_keys.len() - MAX_RETAINED_MLS_CONTENT_KEYS;
        persisted.previous_content_keys.drain(..excess);
        excess
    } else {
        0
    }
}

pub(crate) fn record_pre_commit_snapshot(
    persisted: &mut PersistedMlsWorkspaceGroupState,
    provider: &OpenMlsRustCrypto,
    group: &MlsGroup,
    commit_event_id: &str,
    own_proposal: Option<RecoveredMlsProposal>,
) -> Result<(), MlsError> {
    let epoch = group.epoch().as_u64();
    let group_context_hash = compute_group_context_hash(provider, group)?;
    let snapshot_entries = storage_entries_v2(provider.storage())?;

    if let Some(pos) = persisted.branch_snapshots.iter().position(|snap| {
        snap.group_context_hash == group_context_hash && snap.commit_event_id == commit_event_id
    }) {
        persisted.branch_snapshots.remove(pos);
    }
    persisted.branch_snapshots.push(PersistedMlsBranchSnapshot {
        epoch,
        group_context_hash,
        commit_event_id: commit_event_id.to_owned(),
        active_commit_event_id: persisted.active_commit_event_id.clone(),
        own_proposal,
        storage_entries: snapshot_entries,
    });
    if persisted.branch_snapshots.len() > MAX_RETAINED_BRANCH_SNAPSHOTS {
        let excess = persisted.branch_snapshots.len() - MAX_RETAINED_BRANCH_SNAPSHOTS;
        persisted.branch_snapshots.drain(..excess);
    }
    Ok(())
}

pub(crate) fn push_bounded_event_id(ring: &mut Vec<String>, event_id: &str) {
    if let Some(pos) = ring.iter().position(|existing| existing == event_id) {
        ring.remove(pos);
    }
    ring.push(event_id.to_owned());
    if ring.len() > MAX_RETAINED_COMMIT_EVENT_IDS {
        let excess = ring.len() - MAX_RETAINED_COMMIT_EVENT_IDS;
        ring.drain(..excess);
    }
}

pub fn bind_commit_event_id(
    private_group_state: &[u8],
    commit_event_id: &str,
) -> Result<Vec<u8>, MlsError> {
    let (mut persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    let previous_active = persisted.active_commit_event_id.take();
    persisted.active_commit_event_id = Some(commit_event_id.to_owned());
    push_bounded_event_id(&mut persisted.applied_commit_event_ids, commit_event_id);

    if let Some(last_snapshot) = persisted.branch_snapshots.last_mut()
        && last_snapshot.commit_event_id.starts_with("pending:")
    {
        last_snapshot.commit_event_id = commit_event_id.to_owned();
    }
    if let Some(prev) = previous_active
        && prev.starts_with("pending:")
        && let Some(prev_key) = persisted
            .previous_content_keys
            .iter_mut()
            .rev()
            .find(|k| k.commit_event_id.as_deref() == Some(prev.as_str()))
    {
        prev_key.commit_event_id = Some(commit_event_id.to_owned());
    }

    let (bytes, _) = persist_workspace_group_state(&mut persisted, &provider, &group)?;
    Ok(bytes)
}

pub fn export_group_content_key_for_epoch_and_commit(
    private_group_state: &[u8],
    epoch: u64,
    commit_event_id: &str,
) -> Result<Option<ExportedMlsWorkspaceContentKey>, MlsError> {
    let (persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    let current = export_loaded_group_content_key(&persisted, &provider, &group)?;
    if current.epoch == epoch
        && persisted.active_commit_event_id.as_deref() == Some(commit_event_id)
    {
        return Ok(Some(current));
    }

    Ok(persisted
        .previous_content_keys
        .iter()
        .rev()
        .find(|previous| {
            previous.epoch == epoch && previous.commit_event_id.as_deref() == Some(commit_event_id)
        })
        .map(|previous| ExportedMlsWorkspaceContentKey {
            protocol: previous.protocol.clone(),
            ciphersuite: previous.ciphersuite.clone(),
            group_id: previous.group_id.clone(),
            epoch: previous.epoch,
            key_id: previous.key_id.clone(),
            content_key: previous.content_key.clone(),
        }))
}

pub fn inspect_group_state_metadata(
    private_group_state: &[u8],
) -> Result<MlsGroupSnapshotMetadata, MlsError> {
    let (persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    let group_context_hash = compute_group_context_hash(&provider, &group)?;
    let branch_snapshot_epochs = persisted
        .branch_snapshots
        .iter()
        .map(|snapshot| snapshot.epoch)
        .collect();
    Ok(MlsGroupSnapshotMetadata {
        protocol: persisted.protocol,
        group_id: persisted.group_id,
        epoch: persisted.epoch,
        group_context_hash,
        active_commit_event_id: persisted.active_commit_event_id,
        applied_commit_event_ids: persisted.applied_commit_event_ids,
        resolved_commit_event_ids: persisted.resolved_commit_event_ids,
        branch_snapshot_epochs,
        member_identities: group_member_identities(&group)?,
    })
}

pub fn rollback_group_to_epoch(
    private_group_state: &[u8],
    target_epoch: u64,
) -> Result<Vec<u8>, MlsError> {
    let (mut persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    let current_key = export_loaded_group_content_key(&persisted, &provider, &group)?;
    let current_commit_id = persisted.active_commit_event_id.clone();
    let _ = append_previous_content_key_with_commit(&mut persisted, current_key, current_commit_id);

    let snapshot_pos = persisted
        .branch_snapshots
        .iter()
        .rposition(|snap| snap.epoch == target_epoch)
        .ok_or(MlsError::BranchSnapshotNotFound {
            epoch: target_epoch,
        })?;
    let snapshot = persisted.branch_snapshots[snapshot_pos].clone();

    let group_id_bytes = hex_decode(&persisted.group_id)?;
    let group_id = GroupId::from_slice(&group_id_bytes);
    let restored_provider = OpenMlsRustCrypto::default();
    let restored_storage = storage_from_entries(
        &snapshot.storage_entries,
        PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2,
    )?;
    let values = restored_storage
        .values
        .into_inner()
        .map_err(|error| MlsError::Storage(error.to_string()))?;
    *restored_provider
        .storage()
        .values
        .write()
        .map_err(|error| MlsError::Storage(error.to_string()))? = values;

    let restored_group = MlsGroup::load(restored_provider.storage(), &group_id)
        .map_err(|error| MlsError::Storage(error.to_string()))?
        .ok_or(MlsError::PersistedWorkspaceGroupMissing)?;
    if restored_group.epoch().as_u64() != target_epoch {
        return Err(MlsError::PersistedWorkspaceGroupMismatch);
    }

    let dead_commit_ids: Vec<String> = persisted.branch_snapshots[snapshot_pos..]
        .iter()
        .map(|snap| snap.commit_event_id.clone())
        .collect();
    persisted.branch_snapshots.truncate(snapshot_pos);
    persisted.active_commit_event_id = snapshot.active_commit_event_id.clone();
    if let Some(target_commit) = persisted.active_commit_event_id.as_deref() {
        if let Some(pos) = persisted
            .applied_commit_event_ids
            .iter()
            .rposition(|id| id == target_commit)
        {
            persisted.applied_commit_event_ids.truncate(pos + 1);
        } else {
            persisted
                .applied_commit_event_ids
                .retain(|id| !dead_commit_ids.contains(id));
        }
    } else {
        persisted.applied_commit_event_ids.clear();
    }
    let (bytes, _) =
        persist_workspace_group_state(&mut persisted, &restored_provider, &restored_group)?;
    Ok(bytes)
}

pub fn inspect_commit_proposals(
    pre_commit_group_state: &[u8],
    commit: &[u8],
    expected: ExpectedMlsCommitOperation<'_>,
) -> Result<Vec<RecoveredMlsProposal>, MlsError> {
    let (_persisted, provider, mut group) = load_persisted_workspace_group(pre_commit_group_state)?;
    validate_payload_size("commit", commit, OPENMLS_COMMIT_MAX_BYTES)?;
    let commit_msg = tls_deserialize_exact::<MlsMessageIn>(commit, "commit")?
        .try_into_protocol_message()
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let processed = group
        .process_message(&provider, commit_msg)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let processed_sender = processed.sender().clone();
    let processed_credential = processed.credential().clone();
    let ProcessedMessageContent::StagedCommitMessage(staged_commit) = processed.into_content()
    else {
        return Err(MlsError::ExpectedCommitMessage);
    };
    verify_and_extract_staged_commit(
        &provider,
        &group,
        &processed_sender,
        &processed_credential,
        &staged_commit,
        expected,
    )
}

pub fn select_canonical_winning_commit<'a>(
    candidates: &'a [ForkCommitCandidate<'a>],
) -> Option<&'a ForkCommitCandidate<'a>> {
    candidates.iter().min_by(|left, right| {
        left.epoch
            .cmp(&right.epoch)
            .then_with(|| left.precedence_rank.cmp(&right.precedence_rank))
            .then_with(|| left.event_id.cmp(right.event_id))
    })
}

fn sorted_fork_candidates<'a>(
    candidates: &'a [ForkCommitCandidate<'a>],
) -> Vec<&'a ForkCommitCandidate<'a>> {
    let mut ordered = candidates.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        left.epoch
            .cmp(&right.epoch)
            .then_with(|| left.precedence_rank.cmp(&right.precedence_rank))
            .then_with(|| left.event_id.cmp(right.event_id))
    });
    ordered
}

pub fn apply_group_commit_with_policy(
    private_group_state: &[u8],
    commit: &[u8],
    commit_event_id: Option<&str>,
    expected: ExpectedMlsCommitOperation<'_>,
) -> Result<crate::AppliedMlsWorkspaceGroupCommit, MlsError> {
    let (mut persisted, provider, mut group) = load_persisted_workspace_group(private_group_state)?;
    let previous_content_key = export_loaded_group_content_key(&persisted, &provider, &group)?;
    let previous_commit_event_id = persisted.active_commit_event_id.clone();
    validate_payload_size("commit", commit, OPENMLS_COMMIT_MAX_BYTES)?;

    // Capture the pre-commit snapshot BEFORE `process_message` mutates OpenMLS storage.
    let snapshot_tag = commit_event_id
        .map(str::to_owned)
        .unwrap_or_else(|| format!("epoch:{}", group.epoch().as_u64()));
    let pre_commit_epoch = group.epoch().as_u64();
    let pre_commit_context_hash = compute_group_context_hash(&provider, &group)?;
    let pre_commit_entries = storage_entries_v2(provider.storage())?;
    let pre_commit_snapshot = PersistedMlsBranchSnapshot {
        epoch: pre_commit_epoch,
        group_context_hash: pre_commit_context_hash,
        commit_event_id: snapshot_tag,
        active_commit_event_id: previous_commit_event_id.clone(),
        own_proposal: None,
        storage_entries: pre_commit_entries,
    };

    let commit_msg = tls_deserialize_exact::<MlsMessageIn>(commit, "commit")?
        .try_into_protocol_message()
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let processed = group
        .process_message(&provider, commit_msg)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let processed_sender = processed.sender().clone();
    let processed_credential = processed.credential().clone();
    let ProcessedMessageContent::StagedCommitMessage(staged_commit) = processed.into_content()
    else {
        return Err(MlsError::ExpectedCommitMessage);
    };

    #[cfg(feature = "formal-trace")]
    let trace_inner_sender = credential_identity(&processed_credential).ok();

    verify_and_extract_staged_commit(
        &provider,
        &group,
        &processed_sender,
        &processed_credential,
        &staged_commit,
        expected,
    )
    .inspect_err(|_| {
        #[cfg(feature = "formal-trace")]
        if let Ok(inner_sender) = credential_identity(&processed_credential) {
            let (outer_author, target) = match expected {
                ExpectedMlsCommitOperation::AddMember {
                    expected_sender,
                    invitee_identity,
                    ..
                } => (expected_sender, invitee_identity),
                ExpectedMlsCommitOperation::RemoveMember {
                    expected_sender,
                    removed_identity,
                    ..
                }
                | ExpectedMlsCommitOperation::RemoveMemberOrAlreadyAbsent {
                    expected_sender,
                    removed_identity,
                    ..
                } => (expected_sender, removed_identity),
                ExpectedMlsCommitOperation::SelfUpdate { expected_sender } => {
                    (expected_sender, inner_sender.as_str())
                }
                ExpectedMlsCommitOperation::AnyAuthorized { .. } => {
                    (inner_sender.as_str(), inner_sender.as_str())
                }
            };
            if outer_author != inner_sender {
                crate::formal_trace::emit(&serde_json::json!({
                    "action": "PublishMismatchedCommit",
                    "outerAuthor": outer_author,
                    "innerSender": inner_sender,
                    "target": target,
                }));
                crate::formal_trace::emit(&serde_json::json!({
                    "action": "ApplyGroupCommit",
                    "reader": persisted.identity,
                    "accepted": false,
                    "epoch": persisted.epoch,
                }));
            }
        }
    })?;

    if let Some(pos) = persisted.branch_snapshots.iter().position(|snap| {
        snap.group_context_hash == pre_commit_snapshot.group_context_hash
            && snap.commit_event_id == pre_commit_snapshot.commit_event_id
    }) {
        persisted.branch_snapshots.remove(pos);
    }
    persisted.branch_snapshots.push(pre_commit_snapshot);
    if persisted.branch_snapshots.len() > MAX_RETAINED_BRANCH_SNAPSHOTS {
        let excess = persisted.branch_snapshots.len() - MAX_RETAINED_BRANCH_SNAPSHOTS;
        persisted.branch_snapshots.drain(..excess);
    }

    let self_removed = staged_commit.self_removed();
    group
        .merge_staged_commit(&provider, *staged_commit)
        .map_err(|error| MlsError::Group(error.to_string()))?;

    let member_count = group.members().count();
    let count_pruned = append_previous_content_key_with_commit(
        &mut persisted,
        previous_content_key,
        previous_commit_event_id,
    );
    persisted.active_commit_event_id = commit_event_id.map(str::to_owned);
    if let Some(event_id) = commit_event_id {
        push_bounded_event_id(&mut persisted.applied_commit_event_ids, event_id);
    }

    let (updated_private_group_state, size_pruned) =
        persist_workspace_group_state(&mut persisted, &provider, &group)?;

    #[cfg(feature = "formal-trace")]
    if !crate::formal_trace::apply_commit_suppressed() {
        crate::formal_trace::emit(&serde_json::json!({
            "action": "ApplyGroupCommit",
            "reader": persisted.identity,
            "sender": trace_inner_sender.as_deref().unwrap_or(persisted.identity.as_str()),
            "accepted": true,
            "epoch": persisted.epoch,
        }));
    }

    Ok(crate::AppliedMlsWorkspaceGroupCommit {
        protocol: persisted.protocol,
        ciphersuite: persisted.ciphersuite,
        group_id: persisted.group_id,
        epoch: persisted.epoch,
        identity: persisted.identity,
        member_count,
        self_removed,
        updated_private_group_state,
        pruned_previous_content_keys: count_pruned.saturating_add(size_pruned),
    })
}

pub fn resolve_concurrent_commits(
    private_group_state: &[u8],
    candidates: &[ForkCommitCandidate<'_>],
) -> Result<ResolvedMlsFork, MlsError> {
    let ordered = sorted_fork_candidates(candidates);
    let Some(first_candidate) = ordered.first().copied() else {
        return Err(MlsError::CommitAuthorization(
            "no fork commit candidates provided".to_owned(),
        ));
    };
    let target_epoch = first_candidate.epoch;
    if target_epoch == 0 {
        return Err(MlsError::StaleEpoch {
            current_epoch: 0,
            attempted_epoch: 0,
        });
    }
    if ordered
        .iter()
        .any(|candidate| candidate.epoch != target_epoch)
    {
        return Err(MlsError::CommitAuthorization(
            "fork candidates span multiple epochs".to_owned(),
        ));
    }

    let metadata = inspect_group_state_metadata(private_group_state)?;
    let parent_epoch = target_epoch - 1;

    // Pick the first candidate in deterministic precedence order that is either already applied
    // or passes SEC-01 validation against the pre-commit branch snapshot.
    let mut pre_commit_state_opt: Option<Vec<u8>> = None;
    let mut chosen_winner: Option<&ForkCommitCandidate<'_>> = None;
    let mut applied_outcome: Option<crate::AppliedMlsWorkspaceGroupCommit> = None;
    let mut first_error: Option<MlsError> = None;

    for candidate in &ordered {
        let already_applied = metadata
            .applied_commit_event_ids
            .iter()
            .any(|id| id == candidate.event_id)
            || metadata.active_commit_event_id.as_deref() == Some(candidate.event_id);
        if already_applied {
            chosen_winner = Some(*candidate);
            pre_commit_state_opt = match rollback_group_to_epoch(private_group_state, parent_epoch)
            {
                Ok(pre_state) => Some(pre_state),
                Err(MlsError::BranchSnapshotNotFound { .. }) => None,
                Err(error) => return Err(error),
            };
            break;
        }
        let pre_state = match pre_commit_state_opt.as_ref() {
            Some(pre) => pre.clone(),
            None => {
                let pre = if metadata.epoch == parent_epoch {
                    private_group_state.to_vec()
                } else {
                    match rollback_group_to_epoch(private_group_state, parent_epoch) {
                        Ok(pre) => pre,
                        Err(error) => {
                            if first_error.is_none() {
                                first_error = Some(error);
                            }
                            continue;
                        }
                    }
                };
                pre_commit_state_opt = Some(pre.clone());
                pre
            }
        };
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::push_suppress_apply_commit();
        let apply_res = apply_group_commit_with_policy(
            &pre_state,
            candidate.commit,
            Some(candidate.event_id),
            candidate.expected,
        );
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::pop_suppress_apply_commit();
        match apply_res {
            Ok(applied) => {
                chosen_winner = Some(*candidate);
                applied_outcome = Some(applied);
                break;
            }
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }

    let Some(winner) = chosen_winner else {
        return Err(first_error.unwrap_or_else(|| {
            MlsError::CommitAuthorization("no valid fork commit candidate".to_owned())
        }));
    };

    let (state_after_winner, rolled_back, self_removed, epoch, member_count) =
        if let Some(applied) = applied_outcome {
            (
                applied.updated_private_group_state.clone(),
                metadata.epoch >= target_epoch,
                applied.self_removed,
                applied.epoch,
                applied.member_count,
            )
        } else {
            let current_group_meta =
                crate::validate_private_workspace_group_state(private_group_state)?;
            (
                private_group_state.to_vec(),
                false,
                false,
                current_group_meta.epoch,
                current_group_meta.member_count,
            )
        };

    let (initial_persisted, _, _) = load_persisted_workspace_group(private_group_state)?;
    let own_snapshot_proposals = initial_persisted
        .branch_snapshots
        .iter()
        .filter_map(|snap| {
            snap.own_proposal
                .as_ref()
                .map(|prop| (snap.commit_event_id.clone(), prop.clone()))
        })
        .collect::<Vec<_>>();

    let mut recovered_proposals = Vec::new();
    let mut resolved_losing_event_ids = Vec::new();
    let mut rejected_losing_event_ids = Vec::new();

    if let Some(pre_commit_state) = pre_commit_state_opt.as_deref() {
        for candidate in &ordered {
            if candidate.event_id == winner.event_id {
                continue;
            }
            if let Some((_, own_prop)) = own_snapshot_proposals
                .iter()
                .find(|(cid, _)| cid == candidate.event_id)
            {
                recovered_proposals.push(own_prop.clone());
                resolved_losing_event_ids.push(candidate.event_id.to_owned());
                continue;
            }
            match inspect_commit_proposals(pre_commit_state, candidate.commit, candidate.expected) {
                Ok(proposals) => {
                    recovered_proposals.extend(proposals);
                    resolved_losing_event_ids.push(candidate.event_id.to_owned());
                }
                Err(_) => {
                    rejected_losing_event_ids.push(candidate.event_id.to_owned());
                }
            }
        }
    } else {
        for candidate in &ordered {
            if candidate.event_id != winner.event_id {
                resolved_losing_event_ids.push(candidate.event_id.to_owned());
            }
        }
    }

    let updated_private_group_state = if self_removed {
        state_after_winner
    } else {
        let (mut persisted, provider, group) = load_persisted_workspace_group(&state_after_winner)?;
        for event_id in resolved_losing_event_ids
            .iter()
            .chain(rejected_losing_event_ids.iter())
        {
            push_bounded_event_id(&mut persisted.resolved_commit_event_ids, event_id);
        }
        let (bytes, _) = persist_workspace_group_state(&mut persisted, &provider, &group)?;
        bytes
    };

    #[cfg(feature = "formal-trace")]
    {
        let ws_forked = if self_removed {
            false
        } else {
            inspect_group_state_metadata(&updated_private_group_state)
                .map(|meta| meta.active_commit_event_id.as_deref() != Some(winner.event_id))
                .unwrap_or(true)
        };
        crate::formal_trace::emit(&serde_json::json!({
            "action": "ConcurrentCommitsAtSameEpoch",
            "winner": winner.event_id,
            "resolvedEpoch": epoch,
            "wsForked": ws_forked,
        }));
    }

    Ok(ResolvedMlsFork {
        winner_event_id: winner.event_id.to_owned(),
        rolled_back,
        self_removed,
        epoch,
        member_count,
        updated_private_group_state,
        recovered_proposals,
        resolved_losing_event_ids,
        rejected_losing_event_ids,
    })
}

#[allow(dead_code)]
pub(crate) fn own_identity_from_group(group: &MlsGroup) -> Result<String, MlsError> {
    let credential = group
        .credential()
        .map_err(|error| MlsError::Group(error.to_string()))?;
    credential_identity(credential)
}
