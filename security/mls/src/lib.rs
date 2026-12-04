mod codec;
mod commit_policy;
mod fork_resolution;
#[cfg(feature = "formal-trace")]
pub mod formal_trace;
mod types;

use openmls::prelude::{
    BasicCredential, Ciphersuite, CredentialWithKey, GroupId, KeyPackage, KeyPackageIn,
    LeafNodeParameters, MlsGroup, MlsGroupCreateConfig, MlsGroupJoinConfig, MlsMessageBodyIn,
    MlsMessageIn, OpenMlsProvider, ProtocolVersion, RatchetTreeIn, StagedWelcome,
    tls_codec::Serialize,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::storage::StorageProvider;

pub use chaft_types::{
    OPENMLS_COMMIT_MAX_BYTES, OPENMLS_KEY_PACKAGE_MAX_BYTES, OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES, OPENMLS_RATCHET_TREE_MAX_BYTES,
    OPENMLS_WELCOME_MAX_BYTES,
};

pub use codec::{
    DEFAULT_OPENMLS_CIPHERSUITE, OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL,
    OPENMLS_CHANNEL_GROUP_PROTOCOL, OPENMLS_KEY_PACKAGE_PROTOCOL,
    OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL, OPENMLS_WORKSPACE_GROUP_PROTOCOL,
};
pub use commit_policy::ExpectedMlsCommitOperation;
pub use fork_resolution::{
    ForkCommitCandidate, apply_group_commit_with_policy, bind_commit_event_id,
    export_group_content_key_for_epoch_and_commit, inspect_commit_proposals,
    inspect_group_state_metadata, resolve_concurrent_commits, rollback_group_to_epoch,
    select_canonical_winning_commit,
};
pub use types::{
    AddedMlsWorkspaceGroupMember, AppliedMlsWorkspaceGroupCommit, CreatedMlsWorkspaceGroup,
    ExportedMlsWorkspaceContentKey, GeneratedMlsKeyPackage, JoinedMlsWorkspaceGroup,
    MAX_RETAINED_BRANCH_SNAPSHOTS, MAX_RETAINED_MLS_CONTENT_KEYS, MlsError,
    MlsGroupSnapshotMetadata, RecoveredMlsProposal, RemovedMlsWorkspaceGroupMember,
    ResolvedMlsFork, UpdatedMlsWorkspaceGroup, ValidatedMlsKeyPackage, ValidatedMlsWorkspaceGroup,
};

use codec::{
    ciphersuite_label, default_ciphersuite, encode_channel_group_id_bytes,
    encode_workspace_group_id_bytes, group_id_matches_protocol, hex_lower, tls_deserialize_exact,
    validate_payload_size,
};
use commit_policy::{credential_identity, group_member_indices_by_identity, key_package_ref_hex};
#[cfg(test)]
use fork_resolution::{OPENMLS_WORKSPACE_CONTENT_KEY_LEN, append_previous_content_key};
use fork_resolution::{
    append_previous_content_key_with_commit, compute_group_context_hash,
    export_loaded_group_content_key, load_persisted_workspace_group, persist_workspace_group_state,
    record_pre_commit_snapshot, storage_entries_v2, validate_loaded_group_state,
};
use types::{
    PERSISTED_KEY_PACKAGE_SCHEMA_VERSION, PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2,
    PersistedMlsKeyPackageBundle, PersistedMlsWorkspaceGroupState, canonical_content_key_id,
};

pub fn generate_device_key_package(
    identity: impl AsRef<str>,
) -> Result<GeneratedMlsKeyPackage, MlsError> {
    let identity = identity.as_ref().to_owned();
    let ciphersuite = default_ciphersuite();
    let provider = OpenMlsRustCrypto::default();
    let (credential_with_key, signature_key_pair) =
        credential_with_signer(&identity, &provider, ciphersuite)?;
    let key_package_bundle = KeyPackage::builder()
        .build(
            ciphersuite,
            &provider,
            &signature_key_pair,
            credential_with_key,
        )
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    let key_package = key_package_bundle
        .key_package()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size("key package", &key_package, OPENMLS_KEY_PACKAGE_MAX_BYTES)?;
    let key_package_ref = key_package_ref_hex(key_package_bundle.key_package(), &provider)?;
    let persisted = PersistedMlsKeyPackageBundle {
        schema_version: PERSISTED_KEY_PACKAGE_SCHEMA_VERSION,
        protocol: OPENMLS_KEY_PACKAGE_PROTOCOL.to_owned(),
        ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
        key_package_ref: key_package_ref.clone(),
        identity: identity.clone(),
        key_package: key_package.clone(),
        signature_key_pair,
        key_package_bundle,
    };
    let private_bundle = serde_json::to_vec_pretty(&persisted)?;
    validate_payload_size(
        "private key package bundle",
        &private_bundle,
        OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES,
    )?;

    Ok(GeneratedMlsKeyPackage {
        protocol: OPENMLS_KEY_PACKAGE_PROTOCOL.to_owned(),
        ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
        key_package_ref,
        identity,
        key_package,
        private_bundle,
    })
}

pub fn create_workspace_group(
    identity: impl AsRef<str>,
    workspace_id: impl AsRef<str>,
) -> Result<CreatedMlsWorkspaceGroup, MlsError> {
    let group_id_bytes = encode_workspace_group_id_bytes(workspace_id.as_ref())?;
    create_group(identity, OPENMLS_WORKSPACE_GROUP_PROTOCOL, group_id_bytes)
}

pub fn create_channel_group(
    identity: impl AsRef<str>,
    workspace_id: impl AsRef<str>,
    channel_id: impl AsRef<str>,
) -> Result<CreatedMlsWorkspaceGroup, MlsError> {
    let group_id_bytes = encode_channel_group_id_bytes(workspace_id.as_ref(), channel_id.as_ref())?;
    create_group(identity, OPENMLS_CHANNEL_GROUP_PROTOCOL, group_id_bytes)
}

fn create_group(
    identity: impl AsRef<str>,
    protocol: &str,
    group_id_bytes: Vec<u8>,
) -> Result<CreatedMlsWorkspaceGroup, MlsError> {
    let identity = identity.as_ref().to_owned();
    let ciphersuite = default_ciphersuite();
    let provider = OpenMlsRustCrypto::default();
    let (credential_with_key, signature_key_pair) =
        credential_with_signer(&identity, &provider, ciphersuite)?;
    let group_id = GroupId::from_slice(&group_id_bytes);
    let group_config = MlsGroupCreateConfig::builder()
        .ciphersuite(ciphersuite)
        .build();
    let group = MlsGroup::new_with_group_id(
        &provider,
        &signature_key_pair,
        &group_config,
        group_id,
        credential_with_key,
    )
    .map_err(|error| MlsError::Group(error.to_string()))?;
    let group_id = hex_lower(group.group_id().as_slice());
    #[cfg(feature = "formal-trace")]
    if protocol == OPENMLS_WORKSPACE_GROUP_PROTOCOL {
        crate::formal_trace::record_creator(&group_id, &identity);
    }
    let epoch = group.epoch().as_u64();
    let member_count = group.members().count();
    let group_context_hash = compute_group_context_hash(&provider, &group)?;
    let storage_entries = storage_entries_v2(provider.storage())?;
    let persisted = PersistedMlsWorkspaceGroupState {
        schema_version: PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2,
        protocol: protocol.to_owned(),
        ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
        group_id: group_id.clone(),
        epoch,
        identity: identity.clone(),
        signature_key_pair,
        group_context_hash,
        active_commit_event_id: None,
        applied_commit_event_ids: Vec::new(),
        resolved_commit_event_ids: Vec::new(),
        previous_content_keys: Vec::new(),
        branch_snapshots: Vec::new(),
        storage_entries,
    };
    let private_group_state = serde_json::to_vec(&persisted)?;
    validate_payload_size(
        "private group state",
        &private_group_state,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    )?;

    Ok(CreatedMlsWorkspaceGroup {
        protocol: protocol.to_owned(),
        ciphersuite: DEFAULT_OPENMLS_CIPHERSUITE.to_owned(),
        group_id,
        epoch,
        identity,
        member_count,
        private_group_state,
    })
}

pub fn validate_key_package(bytes: &[u8]) -> Result<ValidatedMlsKeyPackage, MlsError> {
    validate_payload_size("key package", bytes, OPENMLS_KEY_PACKAGE_MAX_BYTES)?;
    let byte_len = bytes.len();
    let provider = OpenMlsRustCrypto::default();
    let key_package_in = tls_deserialize_exact::<KeyPackageIn>(bytes, "key package")?;
    let key_package = key_package_in
        .validate(provider.crypto(), ProtocolVersion::Mls10)
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    let ciphersuite = key_package.ciphersuite();
    let credential = BasicCredential::try_from(key_package.leaf_node().credential().clone())
        .map_err(|error| MlsError::Credential(error.to_string()))?;
    let identity = String::from_utf8(credential.identity().to_vec())?;
    let key_package_ref = key_package_ref_hex(&key_package, &provider)?;

    Ok(ValidatedMlsKeyPackage {
        protocol: OPENMLS_KEY_PACKAGE_PROTOCOL.to_owned(),
        ciphersuite: ciphersuite_label(ciphersuite).to_owned(),
        key_package_ref,
        identity,
        signature_public_key: key_package.leaf_node().signature_key().as_slice().to_vec(),
        byte_len,
    })
}

pub fn validate_private_key_package_bundle(
    bytes: &[u8],
) -> Result<ValidatedMlsKeyPackage, MlsError> {
    validate_payload_size(
        "private key package bundle",
        bytes,
        OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES,
    )?;
    let persisted: PersistedMlsKeyPackageBundle = serde_json::from_slice(bytes)?;
    if persisted.schema_version != PERSISTED_KEY_PACKAGE_SCHEMA_VERSION {
        return Err(MlsError::UnsupportedPersistedSchema);
    }
    let public = validate_key_package(&persisted.key_package)?;
    let bundled_key_package = persisted
        .key_package_bundle
        .key_package()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;

    if persisted.protocol != public.protocol
        || persisted.ciphersuite != public.ciphersuite
        || persisted.key_package_ref != public.key_package_ref
        || persisted.identity != public.identity
        || persisted.key_package != bundled_key_package
    {
        return Err(MlsError::PersistedBundleMismatch);
    }

    Ok(public)
}

pub fn validate_private_workspace_group_state(
    bytes: &[u8],
) -> Result<ValidatedMlsWorkspaceGroup, MlsError> {
    let (persisted, _, group) = load_persisted_workspace_group(bytes)?;
    validate_loaded_group_state(&persisted, &group)
}

pub fn add_member_to_workspace_group(
    private_group_state: &[u8],
    invitee_key_package: &[u8],
) -> Result<AddedMlsWorkspaceGroupMember, MlsError> {
    let (mut persisted, provider, mut group) = load_persisted_workspace_group(private_group_state)?;
    let previous_content_key = export_loaded_group_content_key(&persisted, &provider, &group)?;
    let previous_commit_event_id = persisted.active_commit_event_id.clone();
    validate_payload_size(
        "key package",
        invitee_key_package,
        OPENMLS_KEY_PACKAGE_MAX_BYTES,
    )?;
    let invitee_key_package =
        tls_deserialize_exact::<KeyPackageIn>(invitee_key_package, "key package")?
            .validate(provider.crypto(), ProtocolVersion::Mls10)
            .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    let invitee_key_package_ref = key_package_ref_hex(&invitee_key_package, &provider)?;
    let invitee_identity = credential_identity(invitee_key_package.leaf_node().credential())?;

    if !group_member_indices_by_identity(&group, &invitee_identity)?.is_empty() {
        return Err(MlsError::MemberAlreadyInGroup {
            identity: invitee_identity,
        });
    }

    let pending_tag = format!("pending:add:{}", group.epoch().as_u64() + 1);
    let sender_identity = persisted.identity.clone();
    let serialized_kp = invitee_key_package
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    record_pre_commit_snapshot(
        &mut persisted,
        &provider,
        &group,
        &pending_tag,
        Some(RecoveredMlsProposal::Add {
            sender_identity,
            invitee_identity: invitee_identity.clone(),
            invitee_key_package_ref: invitee_key_package_ref.clone(),
            key_package: serialized_kp,
        }),
    )?;

    let (commit, welcome, _) = group
        .add_members(
            &provider,
            &persisted.signature_key_pair,
            std::slice::from_ref(&invitee_key_package),
        )
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let commit = commit
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    let welcome = welcome
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size("commit", &commit, OPENMLS_COMMIT_MAX_BYTES)?;
    validate_payload_size("welcome", &welcome, OPENMLS_WELCOME_MAX_BYTES)?;

    group
        .merge_pending_commit(&provider)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let ratchet_tree = group
        .export_ratchet_tree()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size(
        "ratchet tree",
        &ratchet_tree,
        OPENMLS_RATCHET_TREE_MAX_BYTES,
    )?;
    let count_pruned = append_previous_content_key_with_commit(
        &mut persisted,
        previous_content_key,
        previous_commit_event_id,
    );
    persisted.active_commit_event_id = Some(pending_tag);
    let (updated_private_group_state, size_pruned) =
        persist_workspace_group_state(&mut persisted, &provider, &group)?;
    #[cfg(feature = "formal-trace")]
    crate::formal_trace::emit(&serde_json::json!({
        "action": "AddMlsMember",
        "actor": persisted.identity,
        "target": invitee_identity,
        "epoch": persisted.epoch,
        "memberCount": group.members().count(),
    }));

    Ok(AddedMlsWorkspaceGroupMember {
        protocol: persisted.protocol,
        ciphersuite: persisted.ciphersuite,
        group_id: persisted.group_id,
        epoch: persisted.epoch,
        member_count: group.members().count(),
        invitee_identity,
        invitee_key_package_ref,
        commit,
        welcome,
        ratchet_tree,
        updated_private_group_state,
        pruned_previous_content_keys: count_pruned.saturating_add(size_pruned),
    })
}

pub fn remove_member_from_group(
    private_group_state: &[u8],
    removed_identity: impl AsRef<str>,
) -> Result<RemovedMlsWorkspaceGroupMember, MlsError> {
    let removed_identity = removed_identity.as_ref().to_owned();
    let (mut persisted, provider, mut group) = load_persisted_workspace_group(private_group_state)?;
    let previous_content_key = export_loaded_group_content_key(&persisted, &provider, &group)?;
    let previous_commit_event_id = persisted.active_commit_event_id.clone();
    let removed_indices = group_member_indices_by_identity(&group, &removed_identity)?;
    if removed_indices.is_empty() {
        return Err(MlsError::GroupMemberNotFound {
            identity: removed_identity,
        });
    }

    let pending_tag = format!("pending:remove:{}", group.epoch().as_u64() + 1);
    let sender_identity = persisted.identity.clone();
    record_pre_commit_snapshot(
        &mut persisted,
        &provider,
        &group,
        &pending_tag,
        Some(RecoveredMlsProposal::Remove {
            sender_identity,
            removed_identity: removed_identity.clone(),
        }),
    )?;

    let (commit, _, _) = group
        .remove_members(&provider, &persisted.signature_key_pair, &removed_indices)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let commit = commit
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size("commit", &commit, OPENMLS_COMMIT_MAX_BYTES)?;

    group
        .merge_pending_commit(&provider)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    if !group_member_indices_by_identity(&group, &removed_identity)?.is_empty() {
        return Err(MlsError::CommitAuthorization(format!(
            "failed to remove all leaves for {removed_identity}"
        )));
    }
    let ratchet_tree = group
        .export_ratchet_tree()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size(
        "ratchet tree",
        &ratchet_tree,
        OPENMLS_RATCHET_TREE_MAX_BYTES,
    )?;
    let count_pruned = append_previous_content_key_with_commit(
        &mut persisted,
        previous_content_key,
        previous_commit_event_id,
    );
    persisted.active_commit_event_id = Some(pending_tag);
    let (updated_private_group_state, size_pruned) =
        persist_workspace_group_state(&mut persisted, &provider, &group)?;
    #[cfg(feature = "formal-trace")]
    {
        let remaining_leaves = group
            .members()
            .filter(|member| {
                credential_identity(&member.credential).ok().as_deref()
                    == Some(removed_identity.as_str())
            })
            .count();
        crate::formal_trace::emit(&serde_json::json!({
            "action": "RemoveMember",
            "actor": persisted.identity,
            "target": removed_identity,
            "epoch": persisted.epoch,
            "removedLeaves": removed_indices.len(),
            "remainingLeaves": remaining_leaves,
        }));
    }

    Ok(RemovedMlsWorkspaceGroupMember {
        protocol: persisted.protocol,
        ciphersuite: persisted.ciphersuite,
        group_id: persisted.group_id,
        epoch: persisted.epoch,
        member_count: group.members().count(),
        removed_identity,
        commit,
        ratchet_tree,
        updated_private_group_state,
        pruned_previous_content_keys: count_pruned.saturating_add(size_pruned),
    })
}

pub fn join_workspace_group_from_welcome(
    private_key_package_bundle: &[u8],
    welcome: &[u8],
    ratchet_tree: &[u8],
) -> Result<JoinedMlsWorkspaceGroup, MlsError> {
    join_group_from_welcome(
        private_key_package_bundle,
        welcome,
        ratchet_tree,
        OPENMLS_WORKSPACE_GROUP_PROTOCOL,
    )
}

pub fn join_channel_group_from_welcome(
    private_key_package_bundle: &[u8],
    welcome: &[u8],
    ratchet_tree: &[u8],
) -> Result<JoinedMlsWorkspaceGroup, MlsError> {
    join_group_from_welcome(
        private_key_package_bundle,
        welcome,
        ratchet_tree,
        OPENMLS_CHANNEL_GROUP_PROTOCOL,
    )
}

fn join_group_from_welcome(
    private_key_package_bundle: &[u8],
    welcome: &[u8],
    ratchet_tree: &[u8],
    group_protocol: &str,
) -> Result<JoinedMlsWorkspaceGroup, MlsError> {
    validate_payload_size(
        "private key package bundle",
        private_key_package_bundle,
        OPENMLS_PRIVATE_KEY_PACKAGE_BUNDLE_MAX_BYTES,
    )?;
    validate_payload_size("welcome", welcome, OPENMLS_WELCOME_MAX_BYTES)?;
    validate_payload_size("ratchet tree", ratchet_tree, OPENMLS_RATCHET_TREE_MAX_BYTES)?;
    let persisted_bundle: PersistedMlsKeyPackageBundle =
        serde_json::from_slice(private_key_package_bundle)?;
    if persisted_bundle.schema_version != PERSISTED_KEY_PACKAGE_SCHEMA_VERSION {
        return Err(MlsError::UnsupportedPersistedSchema);
    }

    let provider = OpenMlsRustCrypto::default();
    persisted_bundle
        .signature_key_pair
        .store(provider.storage())
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    let key_package_ref = persisted_bundle
        .key_package_bundle
        .key_package()
        .hash_ref(provider.crypto())
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    provider
        .storage()
        .write_key_package(&key_package_ref, &persisted_bundle.key_package_bundle)
        .map_err(|error| MlsError::Storage(error.to_string()))?;

    let welcome = tls_deserialize_exact::<MlsMessageIn>(welcome, "welcome")?;
    let welcome = match welcome.extract() {
        MlsMessageBodyIn::Welcome(welcome) => welcome,
        _ => return Err(MlsError::ExpectedWelcomeMessage),
    };
    let ratchet_tree = tls_deserialize_exact::<RatchetTreeIn>(ratchet_tree, "ratchet tree")?;
    let staged_join = StagedWelcome::new_from_welcome(
        &provider,
        &MlsGroupJoinConfig::default(),
        welcome,
        Some(ratchet_tree),
    )
    .map_err(|error| MlsError::Group(error.to_string()))?;
    let group = staged_join
        .into_group(&provider)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    if !group_id_matches_protocol(group.group_id().as_slice(), group_protocol) {
        return Err(MlsError::ProtocolGroupMismatch);
    }
    commit_policy::ensure_unique_member_identities(&group)?;

    let group_id = hex_lower(group.group_id().as_slice());
    let epoch = group.epoch().as_u64();
    let member_count = group.members().count();
    let ciphersuite = ciphersuite_label(group.ciphersuite()).to_owned();
    let group_context_hash = compute_group_context_hash(&provider, &group)?;
    let persisted = PersistedMlsWorkspaceGroupState {
        schema_version: PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2,
        protocol: group_protocol.to_owned(),
        ciphersuite: ciphersuite.clone(),
        group_id: group_id.clone(),
        epoch,
        identity: persisted_bundle.identity.clone(),
        signature_key_pair: persisted_bundle.signature_key_pair,
        group_context_hash,
        active_commit_event_id: None,
        applied_commit_event_ids: Vec::new(),
        resolved_commit_event_ids: Vec::new(),
        previous_content_keys: Vec::new(),
        branch_snapshots: Vec::new(),
        storage_entries: storage_entries_v2(provider.storage())?,
    };
    let private_group_state = serde_json::to_vec(&persisted)?;
    validate_payload_size(
        "private group state",
        &private_group_state,
        OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES,
    )?;

    Ok(JoinedMlsWorkspaceGroup {
        protocol: group_protocol.to_owned(),
        ciphersuite,
        group_id,
        epoch,
        identity: persisted_bundle.identity,
        member_count,
        private_group_state,
    })
}

pub fn update_own_leaf_in_group(
    private_group_state: &[u8],
) -> Result<UpdatedMlsWorkspaceGroup, MlsError> {
    let (mut persisted, provider, mut group) = load_persisted_workspace_group(private_group_state)?;
    let previous_content_key = export_loaded_group_content_key(&persisted, &provider, &group)?;
    let previous_commit_event_id = persisted.active_commit_event_id.clone();

    let pending_tag = format!("pending:update:{}", group.epoch().as_u64() + 1);
    let sender_identity = persisted.identity.clone();
    record_pre_commit_snapshot(
        &mut persisted,
        &provider,
        &group,
        &pending_tag,
        Some(RecoveredMlsProposal::SelfUpdate { sender_identity }),
    )?;

    let bundle = group
        .self_update(
            &provider,
            &persisted.signature_key_pair,
            LeafNodeParameters::default(),
        )
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let commit = bundle
        .into_commit()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size("commit", &commit, OPENMLS_COMMIT_MAX_BYTES)?;

    group
        .merge_pending_commit(&provider)
        .map_err(|error| MlsError::Group(error.to_string()))?;
    let ratchet_tree = group
        .export_ratchet_tree()
        .tls_serialize_detached()
        .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    validate_payload_size(
        "ratchet tree",
        &ratchet_tree,
        OPENMLS_RATCHET_TREE_MAX_BYTES,
    )?;
    let count_pruned = append_previous_content_key_with_commit(
        &mut persisted,
        previous_content_key,
        previous_commit_event_id,
    );
    persisted.active_commit_event_id = Some(pending_tag);
    let (updated_private_group_state, size_pruned) =
        persist_workspace_group_state(&mut persisted, &provider, &group)?;
    #[cfg(feature = "formal-trace")]
    if !crate::formal_trace::is_creator(&persisted.group_id, &persisted.identity) {
        crate::formal_trace::emit(&serde_json::json!({
            "action": "NonCreatorSelfUpdate",
            "actor": persisted.identity,
            "epoch": persisted.epoch,
        }));
    }

    Ok(UpdatedMlsWorkspaceGroup {
        protocol: persisted.protocol,
        ciphersuite: persisted.ciphersuite,
        group_id: persisted.group_id,
        epoch: persisted.epoch,
        member_count: group.members().count(),
        commit,
        ratchet_tree,
        updated_private_group_state,
        pruned_previous_content_keys: count_pruned.saturating_add(size_pruned),
    })
}

pub fn apply_group_commit(
    private_group_state: &[u8],
    commit: &[u8],
) -> Result<AppliedMlsWorkspaceGroupCommit, MlsError> {
    apply_group_commit_with_policy(
        private_group_state,
        commit,
        None,
        ExpectedMlsCommitOperation::AnyAuthorized {
            authorized_committers: None,
        },
    )
}

pub fn export_workspace_content_key(
    private_group_state: &[u8],
) -> Result<ExportedMlsWorkspaceContentKey, MlsError> {
    export_group_content_key(private_group_state)
}

pub fn export_group_content_key(
    private_group_state: &[u8],
) -> Result<ExportedMlsWorkspaceContentKey, MlsError> {
    let (persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    export_loaded_group_content_key(&persisted, &provider, &group)
}

pub fn export_group_content_key_for_key_id(
    private_group_state: &[u8],
    key_id: &str,
) -> Result<Option<ExportedMlsWorkspaceContentKey>, MlsError> {
    let (persisted, provider, group) = load_persisted_workspace_group(private_group_state)?;
    let current = export_loaded_group_content_key(&persisted, &provider, &group)?;
    if current.key_id == key_id {
        return Ok(Some(current));
    }

    if let Some(previous) = persisted
        .previous_content_keys
        .iter()
        .rev()
        .find(|previous| previous.key_id == key_id)
    {
        return Ok(Some(ExportedMlsWorkspaceContentKey {
            protocol: previous.protocol.clone(),
            ciphersuite: previous.ciphersuite.clone(),
            group_id: previous.group_id.clone(),
            epoch: previous.epoch,
            key_id: previous.key_id.clone(),
            content_key: previous.content_key.clone(),
        }));
    }

    if key_id == canonical_content_key_id(&current.protocol, &current.group_id, current.epoch) {
        return Ok(Some(current));
    }

    Ok(persisted
        .previous_content_keys
        .iter()
        .rev()
        .find(|previous| {
            key_id
                == canonical_content_key_id(&previous.protocol, &previous.group_id, previous.epoch)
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

pub fn workspace_content_key_id(group_id: &str, epoch: u64) -> String {
    canonical_content_key_id(OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL, group_id, epoch)
}

pub fn channel_content_key_id(group_id: &str, epoch: u64) -> String {
    canonical_content_key_id(OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL, group_id, epoch)
}

fn credential_with_signer(
    identity: &str,
    provider: &OpenMlsRustCrypto,
    ciphersuite: Ciphersuite,
) -> Result<(CredentialWithKey, SignatureKeyPair), MlsError> {
    let credential = BasicCredential::new(identity.as_bytes().to_vec());
    let signature_key_pair = SignatureKeyPair::new(ciphersuite.signature_algorithm())
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    signature_key_pair
        .store(provider.storage())
        .map_err(|error| MlsError::KeyPackage(error.to_string()))?;
    let credential_with_key = CredentialWithKey {
        credential: credential.into(),
        signature_key: signature_key_pair.to_public_vec().into(),
    };

    Ok((credential_with_key, signature_key_pair))
}

#[cfg(test)]
mod tests;
