use std::collections::{BTreeMap, HashMap, HashSet};

use chaft_core::WorkspaceState;
use chaft_mls::{ExpectedMlsCommitOperation, ForkCommitCandidate, RecoveredMlsProposal};
use chaft_types::{
    ChannelId, DeviceId, DeviceKeyPackageId, EventBody, EventId, SignedEvent, WorkspaceId,
    WorkspaceRole,
};

use super::{
    AppliedOpenMlsChannelGroupCommits, AppliedOpenMlsWorkspaceGroupCommits, actor_privilege_rank,
    verify_monotonic_epoch_write, warn_if_mls_content_keys_pruned,
};
use crate::{
    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP, LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
    LocalRuntime, OpenMlsAutoProvisionIndex, RuntimeError, channel_openmls_commit_event,
    remove_secret_file, workspace_openmls_commit_event,
};

enum CommitSpecKind {
    Add {
        invitee_identity: String,
        invitee_key_package_ref: String,
        authorized_committers: Vec<String>,
    },
    Remove {
        removed_identity: String,
        authorized_committers: Vec<String>,
    },
    SelfUpdate,
}

struct CommitSpec {
    event_id: String,
    epoch: u64,
    author_device_id: String,
    precedence_rank: (u8, u8, i64, u32),
    commit: Vec<u8>,
    kind: CommitSpecKind,
}

impl CommitSpec {
    fn expected(&self) -> ExpectedMlsCommitOperation<'_> {
        match &self.kind {
            CommitSpecKind::Add {
                invitee_identity,
                invitee_key_package_ref,
                authorized_committers,
            } => ExpectedMlsCommitOperation::AddMember {
                expected_sender: &self.author_device_id,
                invitee_identity,
                invitee_key_package_ref: Some(invitee_key_package_ref),
                authorized_committers: Some(authorized_committers),
            },
            CommitSpecKind::Remove {
                removed_identity,
                authorized_committers,
            } => ExpectedMlsCommitOperation::RemoveMemberOrAlreadyAbsent {
                expected_sender: &self.author_device_id,
                removed_identity,
                authorized_committers: Some(authorized_committers),
            },
            CommitSpecKind::SelfUpdate => ExpectedMlsCommitOperation::SelfUpdate {
                expected_sender: &self.author_device_id,
            },
        }
    }
}

fn collect_authorized_committers(
    state: &WorkspaceState,
    target_device_id: Option<&DeviceId>,
) -> Vec<String> {
    let target_is_privileged = target_device_id
        .and_then(|id| state.members.get(id))
        .is_some_and(|m| matches!(m.role, WorkspaceRole::Owner | WorkspaceRole::Admin));
    let mut committers = state
        .members
        .iter()
        .filter(|(_, member)| {
            if target_is_privileged {
                member.role == WorkspaceRole::Owner
            } else {
                matches!(member.role, WorkspaceRole::Owner | WorkspaceRole::Admin)
            }
        })
        .map(|(device_id, _)| device_id.0.clone())
        .collect::<Vec<_>>();
    committers.sort();
    committers
}

fn build_commit_specs(
    workspace_id: &WorkspaceId,
    events: &[SignedEvent],
    expected_group_id: &str,
    channel_filter: Option<&ChannelId>,
) -> Vec<CommitSpec> {
    let mut state = WorkspaceState::new(workspace_id.clone());
    let mut specs = Vec::new();
    for event in events {
        let author_role = state
            .members
            .get(&event.event.author_device_id)
            .map(|member| member.role);
        let precedence_rank = (
            3u8,
            actor_privilege_rank(author_role),
            event.event.timestamp.physical_ms,
            event.event.timestamp.logical,
        );

        let maybe_spec = match channel_filter {
            None => {
                if let Some((group_id, epoch, commit)) = workspace_openmls_commit_event(event)
                    && group_id == expected_group_id
                {
                    let kind = match &event.event.body {
                        EventBody::OpenMlsWorkspaceGroupMemberAdded {
                            invitee_device_id,
                            invitee_key_package_ref,
                            ..
                        } => CommitSpecKind::Add {
                            invitee_identity: invitee_device_id.0.clone(),
                            invitee_key_package_ref: invitee_key_package_ref.clone(),
                            authorized_committers: collect_authorized_committers(&state, None),
                        },
                        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                            removed_device_id, ..
                        } => CommitSpecKind::Remove {
                            removed_identity: removed_device_id.0.clone(),
                            authorized_committers: collect_authorized_committers(
                                &state,
                                Some(removed_device_id),
                            ),
                        },
                        EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {
                            CommitSpecKind::SelfUpdate
                        }
                        _ => unreachable!(),
                    };
                    Some((epoch, commit.to_vec(), kind))
                } else {
                    None
                }
            }
            Some(expected_channel_id) => {
                if let Some((group_id, epoch, commit)) =
                    channel_openmls_commit_event(event, expected_channel_id)
                    && group_id == expected_group_id
                {
                    let kind = match &event.event.body {
                        EventBody::OpenMlsChannelGroupMemberAdded {
                            invitee_device_id,
                            invitee_key_package_ref,
                            ..
                        } => CommitSpecKind::Add {
                            invitee_identity: invitee_device_id.0.clone(),
                            invitee_key_package_ref: invitee_key_package_ref.clone(),
                            authorized_committers: collect_authorized_committers(&state, None),
                        },
                        EventBody::OpenMlsChannelGroupMemberRemoved {
                            removed_device_id, ..
                        } => CommitSpecKind::Remove {
                            removed_identity: removed_device_id.0.clone(),
                            authorized_committers: collect_authorized_committers(&state, None),
                        },
                        EventBody::OpenMlsChannelGroupSelfUpdated { .. } => {
                            CommitSpecKind::SelfUpdate
                        }
                        _ => unreachable!(),
                    };
                    Some((epoch, commit.to_vec(), kind))
                } else {
                    None
                }
            }
        };

        if let Some((epoch, commit, kind)) = maybe_spec {
            specs.push(CommitSpec {
                event_id: event.event_id.0.clone(),
                epoch,
                author_device_id: event.event.author_device_id.0.clone(),
                precedence_rank,
                commit,
                kind,
            });
        }
        let _ = state.apply(event);
    }
    specs
}

fn event_ancestors_map(events: &[SignedEvent]) -> HashMap<String, HashSet<String>> {
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();
    for event in events {
        let mut ancestors = HashSet::new();
        ancestors.insert(event.event_id.0.clone());
        for parent in &event.event.parents {
            if let Some(parent_ancestors) = map.get(&parent.0) {
                ancestors.extend(parent_ancestors.iter().cloned());
            } else {
                ancestors.insert(parent.0.clone());
            }
        }
        map.insert(event.event_id.0.clone(), ancestors);
    }
    map
}

fn fork_already_merged_in_events(
    fork_epoch: u64,
    winner_event_id: &str,
    losing_event_id: &str,
    commits_by_epoch: &BTreeMap<u64, Vec<CommitSpec>>,
    ancestors: &HashMap<String, HashSet<String>>,
) -> bool {
    commits_by_epoch
        .range((fork_epoch + 1)..)
        .any(|(_, later_specs)| {
            later_specs.iter().any(|spec| {
                ancestors.get(&spec.event_id).is_some_and(|set| {
                    set.contains(winner_event_id) && set.contains(losing_event_id)
                })
            })
        })
}

struct SyncedCommitResult {
    protocol: String,
    ciphersuite: String,
    group_id: String,
    epoch: u64,
    member_count: usize,
    applied_event_ids: Vec<String>,
    self_removed: bool,
    recovered_proposals: Vec<RecoveredMlsProposal>,
}

fn sync_commits_with_dmls(
    runtime: &LocalRuntime,
    events: &[SignedEvent],
    private_group_state_path: &std::path::Path,
    secret_kind: &str,
    workspace_id: &WorkspaceId,
    channel_id: Option<&ChannelId>,
    source_event_id: Option<&EventId>,
) -> Result<SyncedCommitResult, RuntimeError> {
    let mut private_group_state =
        runtime.read_openmls_secret_file(private_group_state_path, secret_kind)?;
    let mut validated = chaft_mls::validate_private_workspace_group_state(&private_group_state)?;
    let specs = build_commit_specs(
        workspace_id,
        events,
        &validated.group_id,
        channel_filter_opt(channel_id),
    );

    if let Some(target_event_id) = source_event_id {
        if !events
            .iter()
            .any(|event| &event.event_id == target_event_id)
        {
            return Err(RuntimeError::EventNotFound {
                workspace_id: workspace_id.clone(),
                event_id: target_event_id.clone(),
            });
        }
        let mut applied_event_ids = Vec::new();
        let mut self_removed = false;
        if let Some(spec) = specs.iter().find(|spec| spec.event_id == target_event_id.0)
            && spec.epoch > validated.epoch
        {
            let applied = chaft_mls::apply_group_commit_with_policy(
                &private_group_state,
                &spec.commit,
                Some(&spec.event_id),
                spec.expected(),
            )?;
            warn_if_mls_content_keys_pruned(
                &applied.group_id,
                applied.epoch,
                applied.pruned_previous_content_keys,
            );
            private_group_state = applied.updated_private_group_state.clone();
            self_removed = applied.self_removed;
            applied_event_ids.push(spec.event_id.clone());
            validated.protocol = applied.protocol.clone();
            validated.ciphersuite = applied.ciphersuite.clone();
            validated.group_id = applied.group_id.clone();
            validated.epoch = applied.epoch;
            validated.member_count = applied.member_count;
            if self_removed {
                remove_secret_file(private_group_state_path)?;
            } else {
                verify_monotonic_epoch_write(
                    runtime,
                    private_group_state_path,
                    secret_kind,
                    &private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    private_group_state_path,
                    secret_kind,
                    &private_group_state,
                )?;
            }
        }
        return Ok(SyncedCommitResult {
            protocol: validated.protocol,
            ciphersuite: validated.ciphersuite,
            group_id: validated.group_id,
            epoch: validated.epoch,
            member_count: validated.member_count,
            applied_event_ids,
            self_removed,
            recovered_proposals: Vec::new(),
        });
    }

    let mut commits_by_epoch: BTreeMap<u64, Vec<CommitSpec>> = BTreeMap::new();
    for spec in specs {
        commits_by_epoch.entry(spec.epoch).or_default().push(spec);
    }
    let ancestors = event_ancestors_map(events);
    let mut applied_event_ids = Vec::new();
    let mut self_removed = false;
    let mut state_modified = false;
    let mut first_skipped_error: Option<RuntimeError> = None;
    let mut pending_recovered = Vec::new();
    let epoch_keys = commits_by_epoch.keys().copied().collect::<Vec<_>>();

    for target_epoch in epoch_keys {
        let Some(epoch_specs) = commits_by_epoch.get(&target_epoch) else {
            continue;
        };
        let meta = chaft_mls::inspect_group_state_metadata(&private_group_state)?;
        if target_epoch > meta.epoch + 1 {
            continue;
        }

        if epoch_specs.len() == 1 {
            let spec = &epoch_specs[0];
            if target_epoch <= meta.epoch {
                continue;
            }
            let applied = match chaft_mls::apply_group_commit_with_policy(
                &private_group_state,
                &spec.commit,
                Some(&spec.event_id),
                spec.expected(),
            ) {
                Ok(applied) => applied,
                Err(error) => {
                    tracing::warn!(
                        group_id = %validated.group_id,
                        epoch = target_epoch,
                        event_id = %spec.event_id,
                        %error,
                        "skipping invalid or orphaned OpenMLS commit during catch-up"
                    );
                    if first_skipped_error.is_none() {
                        first_skipped_error = Some(error.into());
                    }
                    continue;
                }
            };
            warn_if_mls_content_keys_pruned(
                &applied.group_id,
                applied.epoch,
                applied.pruned_previous_content_keys,
            );
            private_group_state = applied.updated_private_group_state.clone();
            state_modified = true;
            self_removed |= applied.self_removed;
            applied_event_ids.push(spec.event_id.clone());
            validated.protocol = applied.protocol.clone();
            validated.ciphersuite = applied.ciphersuite.clone();
            validated.group_id = applied.group_id.clone();
            validated.epoch = applied.epoch;
            validated.member_count = applied.member_count;
            if applied.self_removed {
                break;
            }
            continue;
        }

        let all_handled = target_epoch <= meta.epoch
            && epoch_specs.iter().all(|spec| {
                meta.applied_commit_event_ids.contains(&spec.event_id)
                    || meta.resolved_commit_event_ids.contains(&spec.event_id)
            });
        if all_handled {
            continue;
        }

        let candidates = epoch_specs
            .iter()
            .map(|spec| ForkCommitCandidate {
                event_id: &spec.event_id,
                epoch: spec.epoch,
                precedence_rank: spec.precedence_rank,
                commit: &spec.commit,
                expected: spec.expected(),
            })
            .collect::<Vec<_>>();
        let resolved =
            match chaft_mls::resolve_concurrent_commits(&private_group_state, &candidates) {
                Ok(resolved) => resolved,
                Err(error) => {
                    tracing::warn!(
                        group_id = %validated.group_id,
                        epoch = target_epoch,
                        candidate_count = candidates.len(),
                        %error,
                        "skipping unresolvable OpenMLS fork epoch during catch-up"
                    );
                    if first_skipped_error.is_none() {
                        first_skipped_error = Some(error.into());
                    }
                    continue;
                }
            };
        private_group_state = resolved.updated_private_group_state.clone();
        state_modified = true;
        if resolved.rolled_back || !applied_event_ids.contains(&resolved.winner_event_id) {
            applied_event_ids.push(resolved.winner_event_id.clone());
        }
        validated.epoch = resolved.epoch;
        validated.member_count = resolved.member_count;
        if resolved.self_removed {
            self_removed = true;
            break;
        }

        for proposal in &resolved.recovered_proposals {
            let sender_id = match proposal {
                RecoveredMlsProposal::Add {
                    sender_identity, ..
                }
                | RecoveredMlsProposal::Remove {
                    sender_identity, ..
                }
                | RecoveredMlsProposal::SelfUpdate { sender_identity } => sender_identity,
            };
            let needs_reapply = resolved.resolved_losing_event_ids.iter().any(|losing_id| {
                epoch_specs.iter().any(|spec| {
                    spec.event_id == *losing_id
                        && &spec.author_device_id == sender_id
                        && !fork_already_merged_in_events(
                            target_epoch,
                            &resolved.winner_event_id,
                            losing_id,
                            &commits_by_epoch,
                            &ancestors,
                        )
                })
            });
            if needs_reapply {
                pending_recovered.push(proposal.clone());
            }
        }
    }

    if self_removed {
        remove_secret_file(private_group_state_path)?;
    } else if state_modified {
        verify_monotonic_epoch_write(
            runtime,
            private_group_state_path,
            secret_kind,
            &private_group_state,
            true,
        )?;
        runtime.write_openmls_secret_file(
            private_group_state_path,
            secret_kind,
            &private_group_state,
        )?;
        let reloaded = chaft_mls::validate_private_workspace_group_state(&private_group_state)?;
        validated.protocol = reloaded.protocol;
        validated.ciphersuite = reloaded.ciphersuite;
        validated.group_id = reloaded.group_id;
        validated.epoch = reloaded.epoch;
        validated.member_count = reloaded.member_count;
    } else if let Some(error) = first_skipped_error {
        return Err(error);
    }

    Ok(SyncedCommitResult {
        protocol: validated.protocol,
        ciphersuite: validated.ciphersuite,
        group_id: validated.group_id,
        epoch: validated.epoch,
        member_count: validated.member_count,
        applied_event_ids,
        self_removed,
        recovered_proposals: pending_recovered,
    })
}

fn channel_filter_opt(channel_id: Option<&ChannelId>) -> Option<&ChannelId> {
    channel_id
}

fn find_key_package_id_for_recovered_add(
    events: &[SignedEvent],
    invitee_identity: &str,
    invitee_key_package_ref: &str,
) -> Option<DeviceKeyPackageId> {
    let index = OpenMlsAutoProvisionIndex::from_events(events);
    for event in events.iter().rev() {
        if let EventBody::DeviceKeyPackagePublished {
            key_package_id,
            key_package,
            ..
        } = &event.event.body
            && event.event.author_device_id.0 == invitee_identity
            && let Ok(validated) = chaft_mls::validate_key_package(key_package)
            && validated.key_package_ref == invitee_key_package_ref
        {
            return Some(key_package_id.clone());
        }
    }
    index.latest_unused_key_package_id_for_device(&DeviceId(invitee_identity.to_owned()))
}

impl LocalRuntime {
    pub(crate) fn apply_workspace_commits_locked(
        &self,
        workspace_id: WorkspaceId,
        source_event_id: Option<EventId>,
    ) -> Result<AppliedOpenMlsWorkspaceGroupCommits, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing {
                workspace_id: workspace_id.clone(),
            });
        }

        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut synced = sync_commits_with_dmls(
            self,
            &events,
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
            &workspace_id,
            None,
            source_event_id.as_ref(),
        )?;

        if !synced.self_removed && source_event_id.is_none() {
            for proposal in synced.recovered_proposals {
                let Some(local_bytes) = self.read_optional_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                )?
                else {
                    break;
                };
                let meta = chaft_mls::inspect_group_state_metadata(&local_bytes)?;
                match proposal {
                    RecoveredMlsProposal::SelfUpdate { sender_identity }
                        if sender_identity == self.identity.device_id().0 =>
                    {
                        if let Ok(updated) =
                            self.update_openmls_workspace_group_locked(workspace_id.clone())
                        {
                            synced.epoch = updated.epoch;
                            synced.member_count = updated.member_count;
                            synced.applied_event_ids.push(updated.event_id);
                        }
                    }
                    RecoveredMlsProposal::Add {
                        sender_identity,
                        invitee_identity,
                        invitee_key_package_ref,
                        ..
                    } if sender_identity == self.identity.device_id().0
                        && !meta.member_identities.contains(&invitee_identity) =>
                    {
                        let latest_events = self.materialized_workspace_events(&workspace_id)?;
                        if let Some(kp_id) = find_key_package_id_for_recovered_add(
                            &latest_events,
                            &invitee_identity,
                            &invitee_key_package_ref,
                        ) && let Ok(added) = self
                            .add_openmls_workspace_group_member_locked(workspace_id.clone(), kp_id)
                        {
                            synced.epoch = added.epoch;
                            synced.member_count = added.member_count;
                            synced.applied_event_ids.push(added.event_id);
                        }
                    }
                    RecoveredMlsProposal::Remove {
                        sender_identity,
                        removed_identity,
                    } if sender_identity == self.identity.device_id().0
                        && meta.member_identities.contains(&removed_identity) =>
                    {
                        if let Ok(removed) = self.remove_openmls_workspace_group_member_locked(
                            workspace_id.clone(),
                            DeviceId(removed_identity),
                        ) {
                            synced.epoch = removed.epoch;
                            synced.member_count = removed.member_count;
                            synced.applied_event_ids.push(removed.event_id);
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(AppliedOpenMlsWorkspaceGroupCommits {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: synced.protocol,
            ciphersuite: synced.ciphersuite,
            group_id: synced.group_id,
            epoch: synced.epoch,
            member_count: synced.member_count,
            applied_event_count: synced.applied_event_ids.len(),
            applied_event_ids: synced.applied_event_ids,
            self_removed: synced.self_removed,
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
        })
    }

    pub(crate) fn apply_channel_commits_locked(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        source_event_id: Option<EventId>,
    ) -> Result<AppliedOpenMlsChannelGroupCommits, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut synced = sync_commits_with_dmls(
            self,
            &events,
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
            &workspace_id,
            Some(&channel_id),
            source_event_id.as_ref(),
        )?;

        if !synced.self_removed && source_event_id.is_none() {
            for proposal in synced.recovered_proposals {
                let Some(local_bytes) = self.read_optional_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                )?
                else {
                    break;
                };
                let meta = chaft_mls::inspect_group_state_metadata(&local_bytes)?;
                match proposal {
                    RecoveredMlsProposal::SelfUpdate { sender_identity }
                        if sender_identity == self.identity.device_id().0 =>
                    {
                        if let Ok(updated) = self.update_openmls_channel_group_locked(
                            workspace_id.clone(),
                            channel_id.clone(),
                        ) {
                            synced.epoch = updated.epoch;
                            synced.member_count = updated.member_count;
                            synced.applied_event_ids.push(updated.event_id);
                        }
                    }
                    RecoveredMlsProposal::Add {
                        sender_identity,
                        invitee_identity,
                        invitee_key_package_ref,
                        ..
                    } if sender_identity == self.identity.device_id().0
                        && !meta.member_identities.contains(&invitee_identity) =>
                    {
                        let latest_events = self.materialized_workspace_events(&workspace_id)?;
                        if let Some(kp_id) = find_key_package_id_for_recovered_add(
                            &latest_events,
                            &invitee_identity,
                            &invitee_key_package_ref,
                        ) && let Ok(added) = self.add_openmls_channel_group_member_locked(
                            workspace_id.clone(),
                            channel_id.clone(),
                            kp_id,
                        ) {
                            synced.epoch = added.epoch;
                            synced.member_count = added.member_count;
                            synced.applied_event_ids.push(added.event_id);
                        }
                    }
                    RecoveredMlsProposal::Remove {
                        sender_identity,
                        removed_identity,
                    } if sender_identity == self.identity.device_id().0
                        && meta.member_identities.contains(&removed_identity) =>
                    {
                        if let Ok(removed) = self.remove_openmls_channel_group_member_locked(
                            workspace_id.clone(),
                            channel_id.clone(),
                            DeviceId(removed_identity),
                        ) {
                            synced.epoch = removed.epoch;
                            synced.member_count = removed.member_count;
                            synced.applied_event_ids.push(removed.event_id);
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(AppliedOpenMlsChannelGroupCommits {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: synced.protocol,
            ciphersuite: synced.ciphersuite,
            group_id: synced.group_id,
            epoch: synced.epoch,
            member_count: synced.member_count,
            applied_event_count: synced.applied_event_ids.len(),
            applied_event_ids: synced.applied_event_ids,
            self_removed: synced.self_removed,
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
        })
    }
}
