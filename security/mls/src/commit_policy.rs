use std::collections::BTreeSet;

use openmls::prelude::{
    BasicCredential, Credential, KeyPackage, LeafNodeIndex, MlsGroup, OpenMlsProvider, Proposal,
    Sender, StagedCommit, tls_codec::Serialize,
};
use openmls_rust_crypto::OpenMlsRustCrypto;

use crate::{MlsError, codec::hex_lower, types::RecoveredMlsProposal};

#[derive(Debug, Clone, Copy)]
pub enum ExpectedMlsCommitOperation<'a> {
    AnyAuthorized {
        authorized_committers: Option<&'a [String]>,
    },
    AddMember {
        expected_sender: &'a str,
        invitee_identity: &'a str,
        invitee_key_package_ref: Option<&'a str>,
        authorized_committers: Option<&'a [String]>,
    },
    RemoveMember {
        expected_sender: &'a str,
        removed_identity: &'a str,
        authorized_committers: Option<&'a [String]>,
    },
    RemoveMemberOrAlreadyAbsent {
        expected_sender: &'a str,
        removed_identity: &'a str,
        authorized_committers: Option<&'a [String]>,
    },
    SelfUpdate {
        expected_sender: &'a str,
    },
}

pub(crate) fn credential_identity(credential: &Credential) -> Result<String, MlsError> {
    let basic = BasicCredential::try_from(credential.clone())
        .map_err(|error| MlsError::Credential(error.to_string()))?;
    Ok(String::from_utf8(basic.identity().to_vec())?)
}

pub(crate) fn key_package_ref_hex(
    key_package: &KeyPackage,
    provider: &OpenMlsRustCrypto,
) -> Result<String, MlsError> {
    key_package
        .hash_ref(provider.crypto())
        .map(|reference| hex_lower(reference.as_slice()))
        .map_err(|error| MlsError::KeyPackage(error.to_string()))
}

pub(crate) fn group_member_indices_by_identity(
    group: &MlsGroup,
    identity: &str,
) -> Result<Vec<LeafNodeIndex>, MlsError> {
    let mut indices = Vec::new();
    for member in group.members() {
        let member_identity = credential_identity(&member.credential)?;
        if member_identity == identity {
            indices.push(member.index);
        }
    }
    Ok(indices)
}

pub(crate) fn group_member_identities(group: &MlsGroup) -> Result<Vec<String>, MlsError> {
    let mut identities = BTreeSet::new();
    for member in group.members() {
        identities.insert(credential_identity(&member.credential)?);
    }
    Ok(identities.into_iter().collect())
}

pub(crate) fn ensure_unique_member_identities(group: &MlsGroup) -> Result<(), MlsError> {
    let mut identities = BTreeSet::new();
    for member in group.members() {
        let identity = credential_identity(&member.credential)?;
        if !identities.insert(identity.clone()) {
            return Err(MlsError::MemberAlreadyInGroup { identity });
        }
    }
    Ok(())
}

fn member_identity_at_leaf(
    group: &MlsGroup,
    leaf_index: LeafNodeIndex,
) -> Result<String, MlsError> {
    let member = group
        .members()
        .find(|member| member.index == leaf_index)
        .ok_or_else(|| {
            MlsError::CommitAuthorization(format!(
                "leaf index {:?} is not an active group member",
                leaf_index
            ))
        })?;
    credential_identity(&member.credential)
}

struct AddedProposalInfo {
    invitee_identity: String,
    invitee_key_package_ref: String,
    key_package_bytes: Vec<u8>,
}

struct RemovedProposalInfo {
    leaf_index: LeafNodeIndex,
    removed_identity: String,
}

pub(crate) fn verify_and_extract_staged_commit(
    provider: &OpenMlsRustCrypto,
    group: &MlsGroup,
    processed_sender: &Sender,
    processed_credential: &Credential,
    staged_commit: &StagedCommit,
    expected: ExpectedMlsCommitOperation<'_>,
) -> Result<Vec<RecoveredMlsProposal>, MlsError> {
    let Sender::Member(sender_leaf) = processed_sender else {
        return Err(MlsError::CommitAuthorization(
            "commit sender is not a current group member".to_owned(),
        ));
    };

    let sender_identity = credential_identity(processed_credential)?;
    let leaf_identity = member_identity_at_leaf(group, *sender_leaf)?;
    if leaf_identity != sender_identity {
        return Err(MlsError::CommitAuthorization(format!(
            "commit sender credential {sender_identity} does not match group leaf {leaf_identity}"
        )));
    }

    match expected {
        ExpectedMlsCommitOperation::AnyAuthorized {
            authorized_committers,
        } => {
            check_authorized_committer(&sender_identity, authorized_committers)?;
        }
        ExpectedMlsCommitOperation::AddMember {
            expected_sender,
            authorized_committers,
            ..
        }
        | ExpectedMlsCommitOperation::RemoveMember {
            expected_sender,
            authorized_committers,
            ..
        }
        | ExpectedMlsCommitOperation::RemoveMemberOrAlreadyAbsent {
            expected_sender,
            authorized_committers,
            ..
        } => {
            if sender_identity != expected_sender {
                return Err(MlsError::CommitAuthorization(format!(
                    "expected commit sender {expected_sender}, got {sender_identity}"
                )));
            }
            check_authorized_committer(&sender_identity, authorized_committers)?;
        }
        ExpectedMlsCommitOperation::SelfUpdate { expected_sender } => {
            if sender_identity != expected_sender {
                return Err(MlsError::CommitAuthorization(format!(
                    "expected self-update commit sender {expected_sender}, got {sender_identity}"
                )));
            }
        }
    }

    if let Some(update_path_leaf) = staged_commit.update_path_leaf_node() {
        let update_leaf_identity = credential_identity(update_path_leaf.credential())?;
        if update_leaf_identity != sender_identity {
            return Err(MlsError::CommitAuthorization(format!(
                "commit update path credential {update_leaf_identity} does not match sender {sender_identity}"
            )));
        }
    }

    let existing_identities = group_member_identities(group)?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut added: Vec<AddedProposalInfo> = Vec::new();
    let mut seen_added_identities = BTreeSet::new();
    let mut removed: Vec<RemovedProposalInfo> = Vec::new();
    let mut updated_count = 0usize;

    for queued in staged_commit.queued_proposals() {
        let Sender::Member(prop_leaf) = queued.sender() else {
            return Err(MlsError::CommitAuthorization(
                "queued proposal sender is not a current group member".to_owned(),
            ));
        };
        let prop_sender_identity = member_identity_at_leaf(group, *prop_leaf)?;
        if prop_sender_identity != sender_identity {
            return Err(MlsError::CommitAuthorization(format!(
                "queued proposal sender {prop_sender_identity} does not match commit sender {sender_identity}"
            )));
        }

        match queued.proposal() {
            Proposal::Add(add_prop) => {
                let kp = add_prop.key_package();
                let invitee_identity = credential_identity(kp.leaf_node().credential())?;
                if existing_identities.contains(&invitee_identity) {
                    return Err(MlsError::MemberAlreadyInGroup {
                        identity: invitee_identity,
                    });
                }
                if !seen_added_identities.insert(invitee_identity.clone()) {
                    return Err(MlsError::MemberAlreadyInGroup {
                        identity: invitee_identity,
                    });
                }
                let invitee_key_package_ref = key_package_ref_hex(kp, provider)?;
                let key_package_bytes = kp
                    .tls_serialize_detached()
                    .map_err(|error| MlsError::TlsCodec(error.to_string()))?;
                added.push(AddedProposalInfo {
                    invitee_identity,
                    invitee_key_package_ref,
                    key_package_bytes,
                });
            }
            Proposal::Remove(rem_prop) => {
                let leaf_index = rem_prop.removed();
                let removed_identity = member_identity_at_leaf(group, leaf_index)?;
                removed.push(RemovedProposalInfo {
                    leaf_index,
                    removed_identity,
                });
            }
            Proposal::Update(upd_prop) => {
                let upd_identity = credential_identity(upd_prop.leaf_node().credential())?;
                if upd_identity != sender_identity {
                    return Err(MlsError::CommitAuthorization(format!(
                        "update proposal credential {upd_identity} does not match sender {sender_identity}"
                    )));
                }
                updated_count += 1;
            }
            _ => {
                return Err(MlsError::CommitAuthorization(
                    "commit contains unsupported MLS proposal type".to_owned(),
                ));
            }
        }
    }

    match expected {
        ExpectedMlsCommitOperation::AnyAuthorized { .. } => {
            if !added.is_empty() && !removed.is_empty() {
                return Err(MlsError::CommitAuthorization(
                    "commit cannot mix Add and Remove proposals".to_owned(),
                ));
            }
            if added.len() > 1 {
                return Err(MlsError::CommitAuthorization(
                    "commit contains multiple Add proposals".to_owned(),
                ));
            }
            if !removed.is_empty() {
                let unique_removed = removed
                    .iter()
                    .map(|item| item.removed_identity.as_str())
                    .collect::<BTreeSet<_>>();
                if unique_removed.len() != 1 {
                    return Err(MlsError::CommitAuthorization(
                        "commit removes multiple distinct identities".to_owned(),
                    ));
                }
                let target_identity = &removed[0].removed_identity;
                verify_all_leaves_removed(group, target_identity, &removed)?;
            }
        }
        ExpectedMlsCommitOperation::AddMember {
            invitee_identity,
            invitee_key_package_ref,
            ..
        } => {
            if !removed.is_empty() || updated_count > 0 || added.len() != 1 {
                return Err(MlsError::CommitAuthorization(
                    "add-member commit must contain exactly one Add proposal and no Remove/Update proposals"
                        .to_owned(),
                ));
            }
            let add_info = &added[0];
            if add_info.invitee_identity != invitee_identity {
                return Err(MlsError::CommitAuthorization(format!(
                    "expected Add proposal for {invitee_identity}, got {}",
                    add_info.invitee_identity
                )));
            }
            if let Some(expected_ref) = invitee_key_package_ref
                && add_info.invitee_key_package_ref != expected_ref
            {
                return Err(MlsError::CommitAuthorization(format!(
                    "expected KeyPackage ref {expected_ref}, got {}",
                    add_info.invitee_key_package_ref
                )));
            }
        }
        ExpectedMlsCommitOperation::RemoveMember {
            removed_identity, ..
        } => {
            verify_remove_operation(group, removed_identity, &added, &removed, updated_count)?;
        }
        ExpectedMlsCommitOperation::RemoveMemberOrAlreadyAbsent {
            removed_identity, ..
        } => {
            let target_leaves = group_member_indices_by_identity(group, removed_identity)?;
            if target_leaves.is_empty() {
                if !added.is_empty()
                    || !removed.is_empty()
                    || staged_commit.update_path_leaf_node().is_none()
                {
                    return Err(MlsError::CommitAuthorization(
                        "already-absent removal commit must be a pure epoch-advancing self-update"
                            .to_owned(),
                    ));
                }
            } else {
                verify_remove_operation(group, removed_identity, &added, &removed, updated_count)?;
            }
        }
        ExpectedMlsCommitOperation::SelfUpdate { .. } => {
            if !added.is_empty() || !removed.is_empty() {
                return Err(MlsError::CommitAuthorization(
                    "self-update commit cannot contain Add or Remove proposals".to_owned(),
                ));
            }
            if staged_commit.update_path_leaf_node().is_none() && updated_count == 0 {
                return Err(MlsError::CommitAuthorization(
                    "self-update commit missing update path or Update proposal".to_owned(),
                ));
            }
        }
    }

    let mut recovered = Vec::new();
    for add_info in added {
        recovered.push(RecoveredMlsProposal::Add {
            sender_identity: sender_identity.clone(),
            invitee_identity: add_info.invitee_identity,
            invitee_key_package_ref: add_info.invitee_key_package_ref,
            key_package: add_info.key_package_bytes,
        });
    }
    if let Some(first_removed) = removed.first() {
        recovered.push(RecoveredMlsProposal::Remove {
            sender_identity: sender_identity.clone(),
            removed_identity: first_removed.removed_identity.clone(),
        });
    }
    if recovered.is_empty()
        && (staged_commit.update_path_leaf_node().is_some() || updated_count > 0)
    {
        recovered.push(RecoveredMlsProposal::SelfUpdate { sender_identity });
    }

    Ok(recovered)
}

fn check_authorized_committer(
    sender_identity: &str,
    authorized_committers: Option<&[String]>,
) -> Result<(), MlsError> {
    if let Some(allowed) = authorized_committers
        && !allowed.iter().any(|candidate| candidate == sender_identity)
    {
        return Err(MlsError::CommitAuthorization(format!(
            "sender {sender_identity} is not an authorized committer"
        )));
    }
    Ok(())
}

fn verify_remove_operation(
    group: &MlsGroup,
    removed_identity: &str,
    added: &[AddedProposalInfo],
    removed: &[RemovedProposalInfo],
    updated_count: usize,
) -> Result<(), MlsError> {
    if !added.is_empty() || updated_count > 0 || removed.is_empty() {
        return Err(MlsError::CommitAuthorization(
            "remove-member commit must contain only Remove proposals".to_owned(),
        ));
    }
    for item in removed {
        if item.removed_identity != removed_identity {
            return Err(MlsError::CommitAuthorization(format!(
                "expected Remove proposal for {removed_identity}, got {}",
                item.removed_identity
            )));
        }
    }
    verify_all_leaves_removed(group, removed_identity, removed)
}

fn verify_all_leaves_removed(
    group: &MlsGroup,
    target_identity: &str,
    removed: &[RemovedProposalInfo],
) -> Result<(), MlsError> {
    let expected_leaves = group_member_indices_by_identity(group, target_identity)?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let actual_leaves = removed
        .iter()
        .map(|item| item.leaf_index)
        .collect::<BTreeSet<_>>();
    if expected_leaves.is_empty() || expected_leaves != actual_leaves {
        return Err(MlsError::CommitAuthorization(format!(
            "remove-member commit did not remove all leaves for {target_identity}"
        )));
    }
    Ok(())
}
