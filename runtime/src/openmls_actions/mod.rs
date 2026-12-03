mod channel_groups;
mod commit_sync;
mod lock_and_epoch;

pub(crate) use lock_and_epoch::{
    OpenMlsGroupLockGuard, validate_openmls_key_package_for_publisher,
    validate_openmls_key_package_view, verify_monotonic_epoch_write,
    warn_if_mls_content_keys_pruned,
};

use chaft_mls::{MlsError, OPENMLS_KEY_PACKAGE_PROTOCOL, OPENMLS_WORKSPACE_GROUP_PROTOCOL};
use chaft_types::{DeviceId, DeviceKeyPackageId, EventBody, EventId, SignableEvent, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{
    LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE, LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP, LocalRuntime,
    OpenMlsAutoProvisionIndex, RuntimeError, remove_secret_file,
    validate_device_key_package_id_reference, validate_workspace_id_reference,
    workspace_creator_device_id_from_events,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedOpenMlsKeyPackage {
    pub workspace_id: String,
    pub device_id: String,
    pub key_package_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub key_package_ref: String,
    pub byte_len: usize,
    pub private_bundle_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedOpenMlsWorkspaceGroup {
    pub workspace_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub private_group_state_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedOpenMlsWorkspaceGroupMember {
    pub workspace_id: String,
    pub device_id: String,
    pub invitee_device_id: String,
    pub invitee_key_package_id: String,
    pub invitee_key_package_ref: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub welcome_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedOpenMlsWorkspaceGroupMember {
    pub workspace_id: String,
    pub device_id: String,
    pub removed_device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinedOpenMlsWorkspaceGroup {
    pub workspace_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub private_group_state_path: String,
    pub source_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedOpenMlsWorkspaceGroup {
    pub workspace_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedOpenMlsWorkspaceGroupCommits {
    pub workspace_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub applied_event_count: usize,
    pub applied_event_ids: Vec<String>,
    pub self_removed: bool,
    pub private_group_state_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedOpenMlsChannelGroup {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub private_group_state_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedOpenMlsChannelGroupMember {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub invitee_device_id: String,
    pub invitee_key_package_id: String,
    pub invitee_key_package_ref: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub welcome_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedOpenMlsChannelGroupMember {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub removed_device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinedOpenMlsChannelGroup {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub private_group_state_path: String,
    pub source_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedOpenMlsChannelGroup {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub commit_byte_len: usize,
    pub ratchet_tree_byte_len: usize,
    pub private_group_state_path: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedWorkspaceOpenMlsGroups {
    pub workspace_id: String,
    pub workspace_update: Option<UpdatedOpenMlsWorkspaceGroup>,
    #[serde(default)]
    pub channel_update_count: usize,
    pub channel_updates: Vec<UpdatedOpenMlsChannelGroup>,
    #[serde(default)]
    pub updated_event_count: usize,
    pub updated_event_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedOpenMlsChannelGroupCommits {
    pub workspace_id: String,
    pub channel_id: String,
    pub device_id: String,
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub member_count: usize,
    pub applied_event_count: usize,
    pub applied_event_ids: Vec<String>,
    pub self_removed: bool,
    pub private_group_state_path: String,
}

impl LocalRuntime {
    pub fn publish_openmls_device_key_package(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<PublishedOpenMlsKeyPackage, RuntimeError> {
        let generated = chaft_mls::generate_device_key_package(&self.identity.device_id().0)?;
        debug_assert_eq!(generated.protocol, OPENMLS_KEY_PACKAGE_PROTOCOL);
        let key_package_id = DeviceKeyPackageId::new();
        let private_bundle_path =
            self.openmls_key_package_path(&workspace_id, &generated.key_package_ref);
        let existed_before = private_bundle_path.exists();
        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::DeviceKeyPackagePublished {
                key_package_id: key_package_id.clone(),
                protocol: generated.protocol.clone(),
                key_package: generated.key_package.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = match self.sign_authorize_save_key_and_append_with_history(
            event,
            &context.events,
            &private_bundle_path,
            |runtime| {
                runtime.write_openmls_secret_file(
                    &private_bundle_path,
                    LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
                    &generated.private_bundle,
                )
            },
        ) {
            Ok(event) => event,
            Err(error) => {
                if !existed_before {
                    let _ = remove_secret_file(&private_bundle_path);
                }
                return Err(error);
            }
        };

        Ok(PublishedOpenMlsKeyPackage {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            key_package_id: key_package_id.0,
            protocol: generated.protocol,
            ciphersuite: generated.ciphersuite,
            key_package_ref: generated.key_package_ref,
            byte_len: generated.key_package.len(),
            private_bundle_path: private_bundle_path.to_string_lossy().into_owned(),
            event_id: event.event_id.0,
        })
    }

    pub fn create_openmls_workspace_group(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<CreatedOpenMlsWorkspaceGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.require_workspace_admin(&workspace_id, "create_openmls_workspace_group")?;
        let events = self.materialized_workspace_events(&workspace_id)?;
        if workspace_creator_device_id_from_events(&events).as_ref()
            != Some(self.identity.device_id())
        {
            return Err(RuntimeError::OpenMlsWorkspaceGroupCreatorRequired { workspace_id });
        }
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupAlreadyExists { workspace_id });
        }
        if OpenMlsAutoProvisionIndex::from_events(&events).workspace_group_has_events() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing { workspace_id });
        }

        let created =
            chaft_mls::create_workspace_group(&self.identity.device_id().0, &workspace_id.0)?;
        debug_assert_eq!(created.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
        self.write_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
            &created.private_group_state,
        )?;

        Ok(CreatedOpenMlsWorkspaceGroup {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            protocol: created.protocol,
            ciphersuite: created.ciphersuite,
            group_id: created.group_id,
            epoch: created.epoch,
            member_count: created.member_count,
            private_group_state_path: private_group_state_path.to_string_lossy().into_owned(),
        })
    }

    pub fn add_openmls_workspace_group_member(
        &self,
        workspace_id: WorkspaceId,
        key_package_id: DeviceKeyPackageId,
    ) -> Result<AddedOpenMlsWorkspaceGroupMember, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.add_openmls_workspace_group_member_locked(workspace_id, key_package_id)
    }

    pub(crate) fn add_openmls_workspace_group_member_locked(
        &self,
        workspace_id: WorkspaceId,
        key_package_id: DeviceKeyPackageId,
    ) -> Result<AddedOpenMlsWorkspaceGroupMember, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_device_key_package_id_reference(&key_package_id)?;
        let context = self.materialized_workspace_write_context(&workspace_id)?;
        self.require_workspace_admin_in_state(
            &context.state,
            "add_openmls_workspace_group_member",
        )?;
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing {
                workspace_id: workspace_id.clone(),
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
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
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
        debug_assert_eq!(added.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::OpenMlsWorkspaceGroupMemberAdded {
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
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &added.updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &added.updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&added.updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                &bound_state,
            );
        }

        Ok(AddedOpenMlsWorkspaceGroupMember {
            workspace_id: workspace_id.0,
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

    pub fn remove_openmls_workspace_group_member(
        &self,
        workspace_id: WorkspaceId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedOpenMlsWorkspaceGroupMember, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.remove_openmls_workspace_group_member_locked(workspace_id, removed_device_id)
    }

    pub(crate) fn remove_openmls_workspace_group_member_locked(
        &self,
        workspace_id: WorkspaceId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedOpenMlsWorkspaceGroupMember, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing {
                workspace_id: workspace_id.clone(),
            });
        }
        // Catch up any pending or concurrent commits first so revocation sees the canonical branch.
        let _ = self.apply_workspace_commits_locked(workspace_id.clone(), None);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing {
                workspace_id: workspace_id.clone(),
            });
        }

        let context = self.materialized_workspace_write_context(&workspace_id)?;
        self.require_workspace_admin_in_state(
            &context.state,
            "remove_openmls_workspace_group_member",
        )?;

        let private_group_state = self.read_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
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
                // RUN-02: if the target has 0 leaves in the resolved local branch snapshot,
                // rotate the group epoch key instead of deadlocking revocation.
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
        debug_assert_eq!(protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::OpenMlsWorkspaceGroupMemberRemoved {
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
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                &bound_state,
            );
        }

        Ok(RemovedOpenMlsWorkspaceGroupMember {
            workspace_id: workspace_id.0,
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

    pub fn join_openmls_workspace_group(
        &self,
        workspace_id: WorkspaceId,
        source_event_id: Option<EventId>,
    ) -> Result<JoinedOpenMlsWorkspaceGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupAlreadyExists {
                workspace_id: workspace_id.clone(),
            });
        }

        let events = self.materialized_workspace_events(&workspace_id)?;
        let last_self_removal_index = events.iter().rposition(|event| {
            matches!(
                &event.event.body,
                EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                    removed_device_id,
                    ..
                } if removed_device_id == self.identity.device_id()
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
                EventBody::OpenMlsWorkspaceGroupMemberAdded {
                    invitee_device_id,
                    invitee_key_package_ref,
                    welcome,
                    ratchet_tree,
                    ..
                } if invitee_device_id == self.identity.device_id() => Some((
                    event.event_id.clone(),
                    invitee_key_package_ref.clone(),
                    welcome.clone(),
                    ratchet_tree.clone(),
                )),
                _ => None,
            }
        });
        let Some((event_id, key_package_ref, welcome, ratchet_tree)) = selected else {
            return Err(RuntimeError::OpenMlsWorkspaceGroupInviteNotFound {
                workspace_id,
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

        let joined = chaft_mls::join_workspace_group_from_welcome(
            &self.read_openmls_secret_file(
                &private_bundle_path,
                LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
            )?,
            &welcome,
            &ratchet_tree,
        )?;
        debug_assert_eq!(joined.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);
        let bound_state =
            chaft_mls::bind_commit_event_id(&joined.private_group_state, &event_id.0)?;
        self.write_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
            &bound_state,
        )?;
        // RUN-02: delete consumed KeyPackage private bundle cleanly after joining.
        let _ = remove_secret_file(&private_bundle_path);

        Ok(JoinedOpenMlsWorkspaceGroup {
            workspace_id: workspace_id.0,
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

    pub fn update_openmls_workspace_group(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<UpdatedOpenMlsWorkspaceGroup, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.update_openmls_workspace_group_locked(workspace_id)
    }

    pub(crate) fn update_openmls_workspace_group_locked(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<UpdatedOpenMlsWorkspaceGroup, RuntimeError> {
        let context = self.materialized_workspace_write_context(&workspace_id)?;
        let private_group_state_path = self.openmls_workspace_group_path(&workspace_id);
        if !private_group_state_path.exists() {
            return Err(RuntimeError::OpenMlsWorkspaceGroupMissing {
                workspace_id: workspace_id.clone(),
            });
        }

        let private_group_state = self.read_openmls_secret_file(
            &private_group_state_path,
            LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
        )?;
        let updated = chaft_mls::update_own_leaf_in_group(&private_group_state)?;
        warn_if_mls_content_keys_pruned(
            &updated.group_id,
            updated.epoch,
            updated.pruned_previous_content_keys,
        );
        debug_assert_eq!(updated.protocol, OPENMLS_WORKSPACE_GROUP_PROTOCOL);

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::OpenMlsWorkspaceGroupSelfUpdated {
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
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &updated.updated_private_group_state,
                    false,
                )?;
                runtime.write_openmls_secret_file(
                    &private_group_state_path,
                    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                    &updated.updated_private_group_state,
                )
            },
        )?;
        if let Ok(bound_state) =
            chaft_mls::bind_commit_event_id(&updated.updated_private_group_state, &event.event_id.0)
        {
            let _ = self.write_openmls_secret_file(
                &private_group_state_path,
                LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP,
                &bound_state,
            );
        }

        Ok(UpdatedOpenMlsWorkspaceGroup {
            workspace_id: workspace_id.0,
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

    pub fn apply_openmls_workspace_group_commits(
        &self,
        workspace_id: WorkspaceId,
        source_event_id: Option<EventId>,
    ) -> Result<AppliedOpenMlsWorkspaceGroupCommits, RuntimeError> {
        let _lock = OpenMlsGroupLockGuard::acquire(&self.paths.data_dir)?;
        self.apply_workspace_commits_locked(workspace_id, source_event_id)
    }
}

#[cfg(test)]
#[path = "../openmls_actions_tests.rs"]
mod hardening_tests;
