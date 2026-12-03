use std::{collections::BTreeMap, path::Path};

use chaft_core::WorkspaceState;
use chaft_types::{ChannelId, DeviceId, EventBody, WorkspaceId};

use crate::*;

impl LocalRuntime {
    pub(crate) fn local_openmls_workspace_group_id(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<String>, RuntimeError> {
        let path = self.openmls_workspace_group_path(workspace_id);
        if !path.exists() {
            return Ok(None);
        }
        let bytes =
            self.read_openmls_secret_file(&path, LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP)?;
        Ok(Some(
            chaft_mls::validate_private_workspace_group_state(&bytes)?.group_id,
        ))
    }

    pub(crate) fn local_openmls_channel_group_id(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<Option<String>, RuntimeError> {
        let path = self.openmls_channel_group_path(workspace_id, channel_id);
        if !path.exists() {
            return Ok(None);
        }
        let bytes =
            self.read_openmls_secret_file(&path, LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP)?;
        Ok(Some(
            chaft_mls::validate_private_workspace_group_state(&bytes)?.group_id,
        ))
    }

    pub fn ensure_openmls_device_key_packages(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<Vec<PublishedOpenMlsKeyPackage>, RuntimeError> {
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        if !state.members.contains_key(self.identity.device_id()) {
            return Ok(Vec::new());
        }

        let index = OpenMlsAutoProvisionIndex::from_events(&events);
        let pending_join_key_package_refs =
            self.pending_join_key_package_refs(&workspace_id, &events);
        let pending_private_group_count = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && state.channel_accessible_to(&channel.channel_id, self.identity.device_id())
                    && private_channel_creator_device_id_from_events(&events, &channel.channel_id)
                        .as_ref()
                        != Some(self.identity.device_id())
                    && !index
                        .channel_group_has_device(&channel.channel_id, self.identity.device_id())
            })
            .count();
        let desired_unused = AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT
            .saturating_add(pending_private_group_count)
            .min(AUTO_OPENMLS_KEY_PACKAGE_MAX_UNUSED);

        let usable_unused = events
            .iter()
            .filter_map(|event| match &event.event.body {
                EventBody::DeviceKeyPackagePublished {
                    key_package_id,
                    protocol,
                    key_package,
                } if event.event.author_device_id == *self.identity.device_id()
                    && protocol == OPENMLS_KEY_PACKAGE_PROTOCOL =>
                {
                    if index.key_package_is_used(key_package_id) {
                        if let Ok(public) = chaft_mls::validate_key_package(key_package)
                            && !pending_join_key_package_refs.contains(&public.key_package_ref)
                        {
                            let used_path = self
                                .openmls_key_package_path(&workspace_id, &public.key_package_ref);
                            if used_path.exists() {
                                let _ = remove_secret_file(&used_path);
                            }
                        }
                        None
                    } else {
                        Some(key_package)
                    }
                }
                _ => None,
            })
            .filter(|key_package| {
                let Ok(public) = chaft_mls::validate_key_package(key_package) else {
                    return false;
                };
                if public.identity != self.identity.device_id().0 {
                    return false;
                }
                let private_bundle_path =
                    self.openmls_key_package_path(&workspace_id, &public.key_package_ref);
                let Ok(private_bundle) = self.read_openmls_secret_file(
                    &private_bundle_path,
                    LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
                ) else {
                    return false;
                };
                let Ok(private) = chaft_mls::validate_private_key_package_bundle(&private_bundle)
                else {
                    return false;
                };
                private == public
            })
            .count();

        let mut published = Vec::with_capacity(desired_unused.saturating_sub(usable_unused));
        for _ in usable_unused..desired_unused {
            published.push(self.publish_openmls_device_key_package(workspace_id.clone())?);
        }
        Ok(published)
    }

    pub(crate) fn auto_add_openmls_workspace_member_if_ready(
        &self,
        workspace_id: &WorkspaceId,
        device_id: &DeviceId,
    ) -> Option<AddedOpenMlsWorkspaceGroupMember> {
        let events = self.materialized_workspace_events(workspace_id).ok()?;
        let mut index = OpenMlsAutoProvisionIndex::from_events(&events);
        self.auto_add_openmls_workspace_member_if_ready_with_index(
            workspace_id,
            device_id,
            &mut index,
        )
    }

    pub(crate) fn auto_add_openmls_workspace_member_if_ready_with_index(
        &self,
        workspace_id: &WorkspaceId,
        device_id: &DeviceId,
        index: &mut OpenMlsAutoProvisionIndex,
    ) -> Option<AddedOpenMlsWorkspaceGroupMember> {
        if device_id == self.identity.device_id() {
            return None;
        }
        if index.workspace_device_is_revoked(device_id) {
            return None;
        }
        let local_group_id = self.local_openmls_workspace_group_id(workspace_id).ok()??;
        if index.workspace_group_has_device_in_group(&local_group_id, device_id) {
            return None;
        }

        let key_package_id = index.latest_unused_key_package_id_for_device(device_id)?;
        let added = self
            .add_openmls_workspace_group_member(workspace_id.clone(), key_package_id)
            .ok()?;
        index.mark_workspace_group_member_added(
            &added.group_id,
            &added.invitee_device_id,
            &added.invitee_key_package_id,
        );
        Some(added)
    }

    pub(crate) fn openmls_channel_member_provisioning_outcome_with_index(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        device_id: &DeviceId,
        index: &mut OpenMlsAutoProvisionIndex,
    ) -> ChannelAccessProvisioningOutcome {
        let mut outcome = ChannelAccessProvisioningOutcome {
            channel_id: channel_id.0.clone(),
            member_device_id: device_id.0.clone(),
            provisioning_state: ChannelAccessProvisioningState::Ready,
            event_id: None,
            openmls_epoch: None,
            openmls_member_count: None,
            provisioning_error: None,
        };
        if device_id == self.identity.device_id() {
            return outcome;
        }
        if index.channel_device_is_revoked(channel_id, device_id) {
            outcome.provisioning_state = ChannelAccessProvisioningState::RevocationPending;
            return outcome;
        }
        let local_group_id = match self.local_openmls_channel_group_id(workspace_id, channel_id) {
            Ok(Some(group_id)) => group_id,
            Ok(None) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::GroupPending;
                return outcome;
            }
            Err(error) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::Failed;
                outcome.provisioning_error = Some(error.to_string());
                return outcome;
            }
        };
        if index.channel_group_has_device_in_group(channel_id, &local_group_id, device_id) {
            return outcome;
        }
        if !self
            .openmls_channel_group_path(workspace_id, channel_id)
            .exists()
        {
            outcome.provisioning_state = ChannelAccessProvisioningState::GroupPending;
            return outcome;
        }

        let Some(key_package_id) = index.latest_unused_key_package_id_for_device(device_id) else {
            outcome.provisioning_state = ChannelAccessProvisioningState::KeyPackagePending;
            return outcome;
        };
        match self.add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            key_package_id,
        ) {
            Ok(added) => {
                index.mark_channel_group_member_added(
                    &added.channel_id,
                    &added.group_id,
                    &added.invitee_device_id,
                    &added.invitee_key_package_id,
                );
                outcome.provisioning_state = ChannelAccessProvisioningState::MlsWelcomePublished;
                outcome.event_id = Some(added.event_id);
                outcome.openmls_epoch = Some(added.epoch);
                outcome.openmls_member_count = Some(added.member_count);
            }
            Err(error) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::Failed;
                outcome.provisioning_error = Some(error.to_string());
            }
        }
        outcome
    }

    pub(crate) fn auto_provision_openmls_workspace_members(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Vec<String> {
        if !self.openmls_workspace_group_path(workspace_id).exists() {
            return Vec::new();
        }

        let Ok(events) = self.materialized_workspace_events(workspace_id) else {
            return Vec::new();
        };
        let mut state = WorkspaceState::new(workspace_id.clone());
        if state.apply_batch(&events).is_err() {
            return Vec::new();
        }
        let Some(member) = state.members.get(self.identity.device_id()) else {
            return Vec::new();
        };
        if !matches!(
            member.role,
            chaft_types::WorkspaceRole::Owner | chaft_types::WorkspaceRole::Admin
        ) {
            return Vec::new();
        }

        let mut provision_index = OpenMlsAutoProvisionIndex::from_events(&events);
        let mut device_ids = state.members.keys().cloned().collect::<Vec<_>>();
        device_ids.sort_by(|left, right| left.0.cmp(&right.0));

        device_ids
            .into_iter()
            .filter_map(|device_id| {
                self.auto_add_openmls_workspace_member_if_ready_with_index(
                    workspace_id,
                    &device_id,
                    &mut provision_index,
                )
                .map(|added| added.event_id)
            })
            .collect()
    }

    pub(crate) fn auto_provision_openmls_channel_members(
        &self,
        workspace_id: &WorkspaceId,
        events: &[SignedEvent],
    ) -> Result<(Vec<String>, Vec<ProvisionedOpenMlsChannelMembers>), RuntimeError> {
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(events)?;
        let mut provision_index = OpenMlsAutoProvisionIndex::from_events(events);
        let is_workspace_admin = state
            .members
            .get(self.identity.device_id())
            .is_some_and(|m| {
                matches!(
                    m.role,
                    chaft_types::WorkspaceRole::Owner | chaft_types::WorkspaceRole::Admin
                )
            });
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| channel.is_private)
            .map(|channel| channel.channel_id.clone())
            .filter(|channel_id| {
                let local_is_creator =
                    private_channel_creator_device_id_from_events(events, channel_id).as_ref()
                        == Some(self.identity.device_id());
                let has_local_group = self
                    .openmls_channel_group_path(workspace_id, channel_id)
                    .exists();
                (local_is_creator || (has_local_group && is_workspace_admin))
                    && state.channel_accessible_to(channel_id, self.identity.device_id())
            })
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));

        let mut created_channel_group_ids = Vec::new();
        let mut provisioned = Vec::new();
        for channel_id in channel_ids {
            let mut device_ids =
                current_private_channel_member_ids_from_events(events, &channel_id)
                    .into_iter()
                    .map(DeviceId)
                    .filter(|device_id| device_id != self.identity.device_id())
                    .collect::<Vec<_>>();
            device_ids.sort_by(|left, right| left.0.cmp(&right.0));

            let group_path = self.openmls_channel_group_path(workspace_id, &channel_id);
            if device_ids.is_empty() {
                if !group_path.exists() && !provision_index.channel_group_has_events(&channel_id) {
                    self.create_openmls_channel_group(workspace_id.clone(), channel_id.clone())?;
                    created_channel_group_ids.push(channel_id.0.clone());
                }
                continue;
            }

            if !group_path.exists() {
                if provision_index.channel_group_has_events(&channel_id) {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state: ChannelAccessProvisioningState::Failed,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: Some(
                                    "local private-room MLS state is missing".to_owned(),
                                ),
                            })
                            .collect(),
                    });
                    continue;
                }

                let missing_package_device_ids = device_ids
                    .iter()
                    .filter(|device_id| {
                        provision_index
                            .latest_unused_key_package_id_for_device(device_id)
                            .is_none()
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                if !missing_package_device_ids.is_empty() {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: missing_package_device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state:
                                    ChannelAccessProvisioningState::KeyPackagePending,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: None,
                            })
                            .collect(),
                    });
                    continue;
                }

                if let Err(error) =
                    self.create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
                {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state: ChannelAccessProvisioningState::Failed,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: Some(error.to_string()),
                            })
                            .collect(),
                    });
                    continue;
                }
                created_channel_group_ids.push(channel_id.0.clone());
            }

            let outcomes = device_ids
                .into_iter()
                .map(|device_id| {
                    self.openmls_channel_member_provisioning_outcome_with_index(
                        workspace_id,
                        &channel_id,
                        &device_id,
                        &mut provision_index,
                    )
                })
                .collect::<Vec<_>>();
            let event_ids = outcomes
                .iter()
                .filter_map(|outcome| outcome.event_id.clone())
                .collect::<Vec<_>>();

            if !outcomes.is_empty() {
                provisioned.push(ProvisionedOpenMlsChannelMembers {
                    channel_id: channel_id.0,
                    event_ids,
                    outcomes,
                });
            }
        }

        Ok((created_channel_group_ids, provisioned))
    }

    pub(crate) fn materialized_workspace_events(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<SignedEvent>, RuntimeError> {
        Ok(self
            .materialized_workspace_events_with_gaps(workspace_id)?
            .0)
    }

    pub(crate) fn materialized_workspace_events_with_gaps(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<(Vec<SignedEvent>, Vec<PulledWorkspaceGap>), RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        let mut events_by_id = events
            .iter()
            .cloned()
            .map(|event| (event.event_id.clone(), event))
            .collect::<HashMap<_, _>>();

        let applied_events = report
            .applied_events
            .into_iter()
            .filter_map(|event_id| events_by_id.remove(&event_id))
            .collect();
        let gaps = report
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
            .collect();

        Ok((applied_events, gaps))
    }

    pub(crate) fn content_key_for_local_write_in_state(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        state: &WorkspaceState,
        events: &[SignedEvent],
    ) -> Result<ResolvedContentKey, RuntimeError> {
        let channel = state.channels.get(channel_id).ok_or_else(|| {
            RuntimeError::Authorization(AuthorizationError::ChannelNotFound {
                channel_id: channel_id.clone(),
            })
        })?;

        if channel.is_private {
            if !state.channel_accessible_to(channel_id, self.identity.device_id()) {
                return Err(RuntimeError::Authorization(
                    AuthorizationError::PrivateChannelAccessDenied {
                        channel_id: channel_id.clone(),
                        device_id: self.identity.device_id().clone(),
                    },
                ));
            }
            if let Some(content_key) = self.openmls_channel_content_key(workspace_id, channel_id)? {
                return Ok(content_key);
            }
            let channel_key = self.load_channel_key(workspace_id, channel_id)?;
            let channel_key = channel_key.ok_or_else(|| RuntimeError::ChannelKeyMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            })?;
            if latest_manual_content_key_id(events, Some(channel_id))
                .is_some_and(|key_id| key_id != channel_key.key_id)
            {
                return Err(RuntimeError::ChannelKeyMissing {
                    workspace_id: workspace_id.clone(),
                    channel_id: channel_id.clone(),
                });
            }
            return Ok(channel_key.into());
        }

        if let Some(content_key) = self.openmls_workspace_content_key(workspace_id)? {
            return Ok(content_key);
        }
        let workspace_key = self
            .load_workspace_key(workspace_id)?
            .ok_or(RuntimeError::InvalidWorkspaceKey)?;
        if latest_manual_content_key_id(events, None)
            .is_some_and(|key_id| key_id != workspace_key.key_id)
        {
            return Err(RuntimeError::InvalidWorkspaceKey);
        }
        Ok(workspace_key.into())
    }

    pub(crate) fn content_key_for_materialized_payload(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        state: &WorkspaceState,
        workspace_key: Option<&WorkspaceKey>,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(channel) = state.channels.get(channel_id) else {
            return Ok(None);
        };
        if channel.is_private {
            if let Some(openmls_key) =
                self.openmls_channel_content_key_for_key_id(workspace_id, channel_id, key_id)?
            {
                return Ok(Some(openmls_key));
            }
            return self
                .load_channel_key(workspace_id, channel_id)
                .map(|key| key.and_then(|key| key.resolve_content_key(key_id)));
        }

        if let Some(openmls_key) =
            self.openmls_workspace_content_key_for_key_id(workspace_id, key_id)?
        {
            return Ok(Some(openmls_key));
        }

        Ok(workspace_key.and_then(|key| key.resolve_content_key(key_id)))
    }

    pub(crate) fn openmls_workspace_content_key(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(workspace_id);
        self.openmls_group_content_key(&private_group_state_path)
    }

    pub(crate) fn openmls_channel_content_key(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(workspace_id, channel_id);
        self.openmls_group_content_key(&private_group_state_path)
    }

    pub(crate) fn openmls_workspace_content_key_for_key_id(
        &self,
        workspace_id: &WorkspaceId,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(workspace_id);
        self.openmls_group_content_key_for_key_id(&private_group_state_path, key_id)
    }

    pub(crate) fn openmls_channel_content_key_for_key_id(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(workspace_id, channel_id);
        self.openmls_group_content_key_for_key_id(&private_group_state_path, key_id)
    }

    pub(crate) fn openmls_group_content_key(
        &self,
        private_group_state_path: &Path,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(private_group_state) = self.read_optional_openmls_secret_file(
            private_group_state_path,
            openmls_group_secret_kind(private_group_state_path),
        )?
        else {
            return Ok(None);
        };
        let exported = chaft_mls::export_group_content_key(&private_group_state)?;
        let content_key = content_key_from_mls_export(&exported.content_key)?;

        Ok(Some(ResolvedContentKey::new(
            exported.key_id.clone(),
            content_key,
        )))
    }

    pub(crate) fn openmls_group_content_key_for_key_id(
        &self,
        private_group_state_path: &Path,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(private_group_state) = self.read_optional_openmls_secret_file(
            private_group_state_path,
            openmls_group_secret_kind(private_group_state_path),
        )?
        else {
            return Ok(None);
        };
        let Some(exported) =
            chaft_mls::export_group_content_key_for_key_id(&private_group_state, key_id)?
        else {
            return Ok(None);
        };
        let content_key = content_key_from_mls_export(&exported.content_key)?;

        Ok(Some(ResolvedContentKey::new(
            exported.key_id.clone(),
            content_key,
        )))
    }

    pub(crate) fn has_openmls_group_state(&self, workspace_id: &WorkspaceId) -> bool {
        self.openmls_workspace_group_path(workspace_id).exists()
            || self
                .openmls_channel_groups_dir(workspace_id)
                .read_dir()
                .map(|mut entries| entries.next().is_some())
                .unwrap_or(false)
    }

    pub(crate) fn local_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let channel_groups_dir = self.openmls_channel_groups_dir(workspace_id);
        if !channel_groups_dir.exists() {
            return Ok(Vec::new());
        }

        let mut channel_ids = Vec::new();
        for entry in channel_groups_dir.read_dir()? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let path = entry.path();
            let Some(file_stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if file_stem.is_empty() {
                continue;
            }
            channel_ids.push(ChannelId(file_stem.to_owned()));
        }
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        channel_ids.dedup_by(|left, right| left.0 == right.0);
        Ok(channel_ids)
    }

    pub(crate) fn local_updatable_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && state.channel_accessible_to(&channel.channel_id, self.identity.device_id())
                    && self
                        .openmls_channel_group_path(workspace_id, &channel.channel_id)
                        .exists()
            })
            .map(|channel| channel.channel_id.clone())
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(channel_ids)
    }

    pub(crate) fn joinable_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut channel_ids = BTreeSet::new();
        for event in events {
            let EventBody::OpenMlsChannelGroupMemberAdded {
                channel_id,
                invitee_device_id,
                ..
            } = event.event.body
            else {
                continue;
            };
            if invitee_device_id != *self.identity.device_id() {
                continue;
            }
            if self
                .openmls_channel_group_path(workspace_id, &channel_id)
                .exists()
            {
                continue;
            }
            channel_ids.insert(channel_id.0);
        }
        Ok(channel_ids.into_iter().map(ChannelId).collect())
    }

    pub(crate) fn local_private_channel_key_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && self
                        .channel_key_path(workspace_id, &channel.channel_id)
                        .exists()
            })
            .map(|channel| channel.channel_id.clone())
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(channel_ids)
    }

    fn pending_join_key_package_refs(
        &self,
        workspace_id: &WorkspaceId,
        events: &[SignedEvent],
    ) -> BTreeSet<String> {
        let mut pending = BTreeSet::new();
        let own_device_id = self.identity.device_id();
        let mut pending_ws_ref: Option<String> = None;
        let mut pending_chan_refs: BTreeMap<String, Option<String>> = BTreeMap::new();

        for event in events {
            match &event.event.body {
                EventBody::OpenMlsWorkspaceGroupMemberAdded {
                    invitee_device_id,
                    invitee_key_package_ref,
                    ..
                } if invitee_device_id == own_device_id => {
                    pending_ws_ref = Some(invitee_key_package_ref.clone());
                }
                EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                    removed_device_id, ..
                } if removed_device_id == own_device_id => {
                    pending_ws_ref = None;
                }
                EventBody::OpenMlsChannelGroupMemberAdded {
                    channel_id,
                    invitee_device_id,
                    invitee_key_package_ref,
                    ..
                } if invitee_device_id == own_device_id => {
                    pending_chan_refs
                        .insert(channel_id.0.clone(), Some(invitee_key_package_ref.clone()));
                }
                EventBody::OpenMlsChannelGroupMemberRemoved {
                    channel_id,
                    removed_device_id,
                    ..
                } if removed_device_id == own_device_id => {
                    pending_chan_refs.insert(channel_id.0.clone(), None);
                }
                _ => {}
            }
        }

        if !self.openmls_workspace_group_path(workspace_id).exists()
            && let Some(ws_ref) = pending_ws_ref
        {
            pending.insert(ws_ref);
        }
        for (channel_id, maybe_ref) in pending_chan_refs {
            if let Some(chan_ref) = maybe_ref
                && !self
                    .openmls_channel_group_path(workspace_id, &ChannelId(channel_id))
                    .exists()
            {
                pending.insert(chan_ref);
            }
        }
        pending
    }
}
