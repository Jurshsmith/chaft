use chaft_mls::{MlsError, OPENMLS_CHANNEL_GROUP_PROTOCOL};
use chaft_types::{
    ChannelId, DeviceId, DeviceKeyPackageId, EventBody, EventId, SignableEvent, WorkspaceId,
};

use crate::{
    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP, LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE, LocalRuntime,
    OpenMlsAutoProvisionIndex, RuntimeError, private_channel_creator_device_id_from_events,
    remove_secret_file, validate_channel_id_reference, validate_device_key_package_id_reference,
    validate_workspace_id_reference,
};

use super::{
    AddedOpenMlsChannelGroupMember, AppliedOpenMlsChannelGroupCommits, CreatedOpenMlsChannelGroup,
    JoinedOpenMlsChannelGroup, OpenMlsGroupLockGuard, RemovedOpenMlsChannelGroupMember,
    UpdatedOpenMlsChannelGroup, UpdatedWorkspaceOpenMlsGroups, validate_openmls_key_package_view,
    verify_monotonic_epoch_write, warn_if_mls_content_keys_pruned,
};

impl LocalRuntime {
    pub fn create_openmls_channel_group(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    ) -> Result<CreatedOpenMlsChannelGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.require_local_channel_access(&workspace_id, &channel_id)?;
        let events = self.materialized_workspace_events(&workspace_id)?;
        if private_channel_creator_device_id_from_events(&events, &channel_id).as_ref()
            != Some(self.identity.device_id())
        {
            return Err(RuntimeError::OpenMlsChannelGroupCreatorRequired {
                workspace_id,
                channel_id,
            });
        }
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupAlreadyExists {
                workspace_id,
                channel_id,
            });
        }
        if OpenMlsAutoProvisionIndex::from_events(&events).channel_group_has_events(&channel_id) {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id,
                channel_id,
            });
        }

        let created = chaft_mls::create_channel_group(
            &self.identity.device_id().0,
            &workspace_id.0,
            &channel_id.0,
        )?;
        debug_assert_eq!(created.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);
        self.write_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
            &created.private_group_state,
        )?;

        Ok(CreatedOpenMlsChannelGroup {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: created.protocol,
            ciphersuite: created.ciphersuite,
            group_id: created.group_id,
            epoch: created.epoch,
            member_count: created.member_count,
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
        })
    }

    pub fn add_openmls_channel_group_member(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        key_package_id: DeviceKeyPackageId,
    ) -> Result<AddedOpenMlsChannelGroupMember, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.add_openmls_channel_group_member_locked(workspace_id, channel_id, key_package_id)
    }

    pub(crate) fn add_openmls_channel_group_member_locked(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        key_package_id: DeviceKeyPackageId,
    ) -> Result<AddedOpenMlsChannelGroupMember, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_channel_id_reference(&channel_id)?;
        validate_device_key_package_id_reference(&key_package_id)?;
        let context = self.materialized_workspace_write_context(&workspace_id)?;
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        let key_package = context
            .state
            .key_packages
            .get(&key_package_id)
            .ok_or_else(|| RuntimeError::DeviceKeyPackageNotFound {
                workspace_id: workspace_id.clone(),
                key_package_id: key_package_id.clone(),
            })?;
        let validated_key_package =
            validate_openmls_key_package_view(&workspace_id, &key_package_id, key_package)?;
        let private_group_state = self.read_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
        )?;
        let added = chaft_mls::add_member_to_workspace_group(
            &private_group_state,
            &key_package.key_package,
        )?;
        warn_if_mls_content_keys_pruned(
            &added.group_id,
            added.epoch,
            added.pruned_previous_content_keys,
        );
        if added.invitee_identity != validated_key_package.identity
            || added.invitee_key_package_ref != validated_key_package.key_package_ref
        {
            return Err(RuntimeError::OpenMlsKeyPackageValidationMismatch {
                key_package_id: key_package_id.clone(),
            });
        }
        debug_assert_eq!(added.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::OpenMlsChannelGroupMemberAdded {
                channel_id: channel_id.clone(),
                invitee_device_id: key_package.device_id.clone(),
                invitee_key_package_id: key_package_id.clone(),
                invitee_key_package_ref: added.invitee_key_package_ref.clone(),
                protocol: added.protocol.clone(),
                ciphersuite: added.ciphersuite.clone(),
                group_id: added.group_id.clone(),
                epoch: added.epoch,
                commit: added.commit.clone(),
                welcome: added.welcome.clone(),
                ratchet_tree: added.ratchet_tree.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_save_key_and_append_with_history(
            event,
            &context.events,
            &private_group_state_path,
            |runtime| {
                verify_monotonic_epoch_write(
                    runtime,
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &added.updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &added.updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&added.updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                &bound_state,
            );
        }

        Ok(AddedOpenMlsChannelGroupMember {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            invitee_device_id: key_package.device_id.0.clone(),
            invitee_key_package_id: key_package_id.0,
            invitee_key_package_ref: added.invitee_key_package_ref,
            protocol: added.protocol,
            ciphersuite: added.ciphersuite,
            group_id: added.group_id,
            epoch: added.epoch,
            member_count: added.member_count,
            commit_byte_len: added.commit.len(),
            welcome_byte_len: added.welcome.len(),
            ratchet_tree_byte_len: added.ratchet_tree.len(),
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
            event_id: event.event_id.0,
        })
    }

    pub fn remove_openmls_channel_group_member(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedOpenMlsChannelGroupMember, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.remove_openmls_channel_group_member_locked(workspace_id, channel_id, removed_device_id)
    }

    pub(crate) fn remove_openmls_channel_group_member_locked(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedOpenMlsChannelGroupMember, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }
        let _ = self.apply_channel_commits_locked(workspace_id.clone(), channel_id.clone(), None);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        let context = self.materialized_workspace_write_context(&workspace_id)?;
        self.require_local_channel_access_in_state(&context.state, &channel_id)?;

        let private_group_state = self.read_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
        )?;
        let (
            protocol,
            ciphersuite,
            group_id,
            epoch,
            member_count,
            commit,
            ratchet_tree,
            updated_private_group_state,
            pruned_previous_content_keys,
        ) = match chaft_mls::remove_member_from_group(&private_group_state, &removed_device_id.0) {
            Ok(removed) => (
                removed.protocol,
                removed.ciphersuite,
                removed.group_id,
                removed.epoch,
                removed.member_count,
                removed.commit,
                removed.ratchet_tree,
                removed.updated_private_group_state,
                removed.pruned_previous_content_keys,
            ),
            Err(MlsError::GroupMemberNotFound { .. }) => {
                let updated = chaft_mls::update_own_leaf_in_group(&private_group_state)?;
                (
                    updated.protocol,
                    updated.ciphersuite,
                    updated.group_id,
                    updated.epoch,
                    updated.member_count,
                    updated.commit,
                    updated.ratchet_tree,
                    updated.updated_private_group_state,
                    updated.pruned_previous_content_keys,
                )
            }
            Err(error) => return Err(error.into()),
        };
        warn_if_mls_content_keys_pruned(&group_id, epoch, pruned_previous_content_keys);
        debug_assert_eq!(protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::OpenMlsChannelGroupMemberRemoved {
                channel_id: channel_id.clone(),
                removed_device_id: removed_device_id.clone(),
                protocol: protocol.clone(),
                ciphersuite: ciphersuite.clone(),
                group_id: group_id.clone(),
                epoch,
                commit: commit.clone(),
                ratchet_tree: ratchet_tree.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_save_key_and_append_with_history(
            event,
            &context.events,
            &private_group_state_path,
            |runtime| {
                verify_monotonic_epoch_write(
                    runtime,
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                &bound_state,
            );
        }

        Ok(RemovedOpenMlsChannelGroupMember {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            removed_device_id: removed_device_id.0,
            protocol,
            ciphersuite,
            group_id,
            epoch,
            member_count,
            commit_byte_len: commit.len(),
            ratchet_tree_byte_len: ratchet_tree.len(),
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
            event_id: event.event_id.0,
        })
    }

    pub fn join_openmls_channel_group(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        source_event_id: Option<EventId>,
    ) -> Result<JoinedOpenMlsChannelGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupAlreadyExists {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        let events = self.materialized_workspace_events(&workspace_id)?;
        let last_self_removal_index = events.iter().rposition(|event| {
            matches!(
                &event.event.body,
                EventBody::OpenMlsChannelGroupMemberRemoved {
                    channel_id: event_channel_id,
                    removed_device_id,
                    ..
                } if event_channel_id == &channel_id
                    && removed_device_id == self.identity.device_id()
            )
        });
        let selected = events.iter().enumerate().rev().find_map(|(index, event)| {
            if last_self_removal_index.is_some_and(|removal_index| index <= removal_index) {
                return None;
            }
            if source_event_id
                .as_ref()
                .is_some_and(|source_event_id| source_event_id != &event.event_id)
            {
                return None;
            }
            match &event.event.body {
                EventBody::OpenMlsChannelGroupMemberAdded {
                    channel_id: event_channel_id,
                    invitee_device_id,
                    invitee_key_package_ref,
                    welcome,
                    ratchet_tree,
                    ..
                } if event_channel_id == &channel_id
                    && invitee_device_id == self.identity.device_id() =>
                {
                    Some((
                        event.event_id.clone(),
                        invitee_key_package_ref.clone(),
                        welcome.clone(),
                        ratchet_tree.clone(),
                    ))
                }
                _ => None,
            }
        });
        let Some((event_id, key_package_ref, welcome, ratchet_tree)) = selected else {
            return Err(RuntimeError::OpenMlsChannelGroupInviteNotFound {
                workspace_id,
                channel_id,
                device_id: self.identity.device_id().clone(),
            });
        };

        let private_bundle_path = self.openmls_key_package_path(&workspace_id, &key_package_ref);
        if !private_bundle_path.exists() {
            return Err(RuntimeError::OpenMlsPrivateKeyPackageMissing {
                workspace_id,
                key_package_ref,
            });
        }

        let joined = chaft_mls::join_channel_group_from_welcome(
            &self.read_openmls_secret_file(
                &private_bundle_path,
                LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
            )?,
            &welcome,
            &ratchet_tree,
        )?;
        debug_assert_eq!(joined.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);
        let bound_state =
            chaft_mls::bind_commit_event_id(&joined.private_group_state, &event_id.0)?;
        self.write_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
            &bound_state,
        )?;
        let _ = remove_secret_file(&private_bundle_path);

        Ok(JoinedOpenMlsChannelGroup {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: joined.protocol,
            ciphersuite: joined.ciphersuite,
            group_id: joined.group_id,
            epoch: joined.epoch,
            member_count: joined.member_count,
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
            source_event_id: event_id.0,
        })
    }

    pub fn update_openmls_channel_group(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    ) -> Result<UpdatedOpenMlsChannelGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.update_openmls_channel_group_locked(workspace_id, channel_id)
    }

    pub(crate) fn update_openmls_channel_group_locked(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    ) -> Result<UpdatedOpenMlsChannelGroup, RuntimeError> {
        let context = self.materialized_workspace_write_context(&workspace_id)?;
        self.require_local_channel_access_in_state(&context.state, &channel_id)?;
        let private_group_state_path = self.openmls_channel_group_path(&workspace_id, &channel_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsChannelGroupMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        let private_group_state = self.read_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
        )?;
        let updated = chaft_mls::update_own_leaf_in_group(&private_group_state)?;
        warn_if_mls_content_keys_pruned(
            &updated.group_id,
            updated.epoch,
            updated.pruned_previous_content_keys,
        );
        debug_assert_eq!(updated.protocol, OPENMLS_CHANNEL_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::OpenMlsChannelGroupSelfUpdated {
                channel_id: channel_id.clone(),
                protocol: updated.protocol.clone(),
                ciphersuite: updated.ciphersuite.clone(),
                group_id: updated.group_id.clone(),
                epoch: updated.epoch,
                commit: updated.commit.clone(),
                ratchet_tree: updated.ratchet_tree.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_save_key_and_append_with_history(
            event,
            &context.events,
            &private_group_state_path,
            |runtime| {
                verify_monotonic_epoch_write(
                    runtime,
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &updated.updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                    &updated.updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&updated.updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP,
                &bound_state,
            );
        }

        Ok(UpdatedOpenMlsChannelGroup {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: updated.protocol,
            ciphersuite: updated.ciphersuite,
            group_id: updated.group_id,
            epoch: updated.epoch,
            member_count: updated.member_count,
            commit_byte_len: updated.commit.len(),
            ratchet_tree_byte_len: updated.ratchet_tree.len(),
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
            event_id: event.event_id.0,
        })
    }

    pub fn update_workspace_openmls_groups(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<UpdatedWorkspaceOpenMlsGroups, RuntimeError> {
        let has_workspace_group = self.openmls_workspace_group_path(&workspace_id).exists();
        let channel_ids = self.local_updatable_openmls_channel_group_ids(&workspace_id)?;
        if !has_workspace_group && channel_ids.is_empty() {
            return Err(RuntimeError::OpenMlsLocalGroupMissing {
                workspace_id: workspace_id.clone(),
            });
        }

        let workspace_update = if has_workspace_group {
            Some(self.update_openmls_workspace_group(workspace_id.clone())?)
        } else {
            None
        };
        let mut channel_updates = Vec::with_capacity(channel_ids.len());
        for channel_id in channel_ids {
            channel_updates
                .push(self.update_openmls_channel_group(workspace_id.clone(), channel_id)?);
        }

        let mut updated_event_ids = Vec::with_capacity(
            if workspace_update.is_some() { 1 } else { 0 } + channel_updates.len(),
        );
        if let Some(workspace_update) = &workspace_update {
            updated_event_ids.push(workspace_update.event_id.clone());
        }
        updated_event_ids.extend(channel_updates.iter().map(|update| update.event_id.clone()));

        Ok(UpdatedWorkspaceOpenMlsGroups {
            workspace_id: workspace_id.0,
            workspace_update,
            channel_update_count: channel_updates.len(),
            channel_updates,
            updated_event_count: updated_event_ids.len(),
            updated_event_ids,
        })
    }

    pub fn apply_openmls_channel_group_commits(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        source_event_id: Option<EventId>,
    ) -> Result<AppliedOpenMlsChannelGroupCommits, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.apply_channel_commits_locked(workspace_id, channel_id, source_event_id)
    }
}
