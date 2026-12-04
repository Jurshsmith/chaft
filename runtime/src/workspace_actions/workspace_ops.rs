use std::collections::{HashMap, HashSet};

use chaft_core::{PERSONAL_NOTES_CHANNEL_NAME, WorkspaceState, authorize_event_with_history};
use chaft_types::{
    CHANNEL_NAME_MAX_BYTES, CHANNEL_TOPIC_MAX_BYTES, ChannelId, DEVICE_DISPLAY_NAME_MAX_BYTES,
    DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES, DeviceId, DeviceKeyPackageId, EventBody,
    PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_MAX_BYTES, PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
    PERSON_ID_MAX_BYTES, PersonId, REPLICA_RETENTION_HINT_MAX_BYTES, SignableEvent,
    WORKSPACE_NAME_MAX_BYTES, WorkspaceAccessPolicy, WorkspaceId, peer_endpoint_hint_is_supported,
    peer_endpoint_hint_transport_is_consistent,
};

use crate::{
    ChannelAccessProvisioningOutcome, ChannelAccessProvisioningState, DEVICE_KEY_PACKAGE_MAX_LEN,
    LocalRuntime, OpenMlsAutoProvisionIndex, RuntimeError,
    content_keys::{ChannelKey, WorkspaceKey},
    runtime_validation::{validate_device_id_reference, validate_metadata_field_size},
    validate_channel_id_reference, validate_openmls_key_package_for_publisher,
    validate_workspace_id_reference, verified_local_events_for_runtime,
};

use super::*;

impl LocalRuntime {
    pub(super) fn openmls_removal_index(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<OpenMlsAutoProvisionIndex, RuntimeError> {
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let raw_events = verified_local_events_for_runtime(&raw_events);
        let mut indexed_events = self.materialized_workspace_events(workspace_id)?;
        let materialized_ids = indexed_events
            .iter()
            .map(|event| event.event_id.0.clone())
            .collect::<HashSet<_>>();
        let events_by_id = raw_events
            .iter()
            .map(|event| (event.event_id.0.as_str(), event))
            .collect::<HashMap<_, _>>();

        for candidate in raw_events.iter() {
            if materialized_ids.contains(candidate.event_id.0.as_str())
                || !matches!(
                    candidate.event.body,
                    EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
                        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
                        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
                        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
                        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
                        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
                )
            {
                continue;
            }

            let mut ancestor_ids = HashSet::new();
            let mut pending = candidate
                .event
                .parents
                .iter()
                .map(|event_id| event_id.0.as_str())
                .collect::<Vec<_>>();
            let mut complete = true;
            while let Some(event_id) = pending.pop() {
                if !ancestor_ids.insert(event_id) {
                    continue;
                }
                let Some(ancestor) = events_by_id.get(event_id) else {
                    complete = false;
                    break;
                };
                pending.extend(
                    ancestor
                        .event
                        .parents
                        .iter()
                        .map(|parent_id| parent_id.0.as_str()),
                );
            }
            if !complete {
                continue;
            }
            let causal_history = raw_events
                .iter()
                .filter(|event| ancestor_ids.contains(event.event_id.0.as_str()))
                .cloned()
                .collect::<Vec<_>>();
            if authorize_event_with_history(&causal_history, candidate).is_ok() {
                indexed_events.push(candidate.clone());
            }
        }
        Ok(OpenMlsAutoProvisionIndex::from_events(&indexed_events))
    }

    pub(super) fn reconcile_channel_provisioning_outcome(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        member_device_id: &DeviceId,
    ) -> ChannelAccessProvisioningOutcome {
        if member_device_id == self.identity.device_id() {
            return ChannelAccessProvisioningOutcome {
                channel_id: channel_id.0.clone(),
                member_device_id: member_device_id.0.clone(),
                provisioning_state: ChannelAccessProvisioningState::Ready,
                event_id: None,
                openmls_epoch: None,
                openmls_member_count: None,
                provisioning_error: None,
            };
        }

        match self
            .materialized_workspace_events(workspace_id)
            .and_then(|events| self.auto_provision_openmls_channel_members(workspace_id, &events))
        {
            Ok((_, provisioned)) => provisioned
                .into_iter()
                .flat_map(|channel| channel.outcomes)
                .find(|outcome| {
                    outcome.channel_id == channel_id.0
                        && outcome.member_device_id == member_device_id.0
                })
                .unwrap_or(ChannelAccessProvisioningOutcome {
                    channel_id: channel_id.0.clone(),
                    member_device_id: member_device_id.0.clone(),
                    provisioning_state: ChannelAccessProvisioningState::GroupPending,
                    event_id: None,
                    openmls_epoch: None,
                    openmls_member_count: None,
                    provisioning_error: None,
                }),
            Err(error) => ChannelAccessProvisioningOutcome {
                channel_id: channel_id.0.clone(),
                member_device_id: member_device_id.0.clone(),
                provisioning_state: ChannelAccessProvisioningState::Failed,
                event_id: None,
                openmls_epoch: None,
                openmls_member_count: None,
                provisioning_error: Some(error.to_string()),
            },
        }
    }

    pub fn create_workspace(
        &self,
        name: impl Into<String>,
        default_channel_name: impl Into<String>,
    ) -> Result<CreatedWorkspace, RuntimeError> {
        self.create_workspace_with_access_policy(
            name,
            default_channel_name,
            WorkspaceAccessPolicy::InviteOnly,
        )
    }

    pub fn create_workspace_with_access_policy(
        &self,
        name: impl Into<String>,
        default_channel_name: impl Into<String>,
        access_policy: WorkspaceAccessPolicy,
    ) -> Result<CreatedWorkspace, RuntimeError> {
        let name = name.into();
        let default_channel_name = default_channel_name.into();
        validate_metadata_field_size("workspace name", &name, WORKSPACE_NAME_MAX_BYTES)?;
        validate_metadata_field_size(
            "default channel name",
            &default_channel_name,
            CHANNEL_NAME_MAX_BYTES,
        )?;

        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let workspace_key = WorkspaceKey::generate(workspace_id.clone());
        self.save_workspace_key(&workspace_key)?;

        let workspace = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceCreated { name },
        );
        let workspace = self.identity.sign_event(workspace);
        self.store.append_event(&workspace)?;

        let access_policy_event_id = if access_policy == WorkspaceAccessPolicy::InviteOnly {
            None
        } else {
            let mut event = SignableEvent::new(
                workspace_id.clone(),
                None,
                self.identity.device_id().clone(),
                EventBody::WorkspaceAccessPolicyUpdated {
                    policy: access_policy,
                },
            );
            event.parents = vec![workspace.event_id.clone()];
            let event = self.sign_authorize_and_append(event)?;
            Some(event.event_id)
        };

        let mut channel = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: default_channel_name,
                is_private: false,
            },
        );
        channel.parents = vec![
            access_policy_event_id
                .clone()
                .unwrap_or_else(|| workspace.event_id.clone()),
        ];
        let channel = self.sign_authorize_and_append(channel)?;

        Ok(CreatedWorkspace {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            owner_device_id: self.identity.device_id().0.clone(),
            access_policy,
            workspace_event_id: workspace.event_id.0,
            access_policy_event_id: access_policy_event_id.map(|event_id| event_id.0),
            channel_event_id: channel.event_id.0,
        })
    }

    pub fn create_channel(
        &self,
        workspace_id: WorkspaceId,
        name: impl Into<String>,
        is_private: bool,
    ) -> Result<CreatedChannel, RuntimeError> {
        let name = name.into();
        validate_metadata_field_size("channel name", &name, CHANNEL_NAME_MAX_BYTES)?;

        let channel_id = ChannelId::new();
        let context = self.workspace_write_context(&workspace_id)?;
        let mut channel = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name,
                is_private,
            },
        );
        channel.parents = context.head_event_ids.clone();
        let channel_key =
            is_private.then(|| ChannelKey::generate(workspace_id.clone(), channel_id.clone()));
        let channel = self.identity.sign_event(channel);
        authorize_event_with_history(&context.events, &channel)?;
        if let Some(channel_key) = channel_key.as_ref() {
            self.save_channel_key(channel_key)?;
        }
        self.store.append_event(&channel)?;

        Ok(CreatedChannel {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            event_id: channel.event_id.0,
            provisioning_state: ChannelAccessProvisioningState::Ready,
            provisioning_error: None,
        })
    }

    pub fn create_direct_message_channel(
        &self,
        workspace_id: WorkspaceId,
        name: impl Into<String>,
        participant_device_id: DeviceId,
    ) -> Result<CreatedChannel, RuntimeError> {
        let name = name.into();
        validate_metadata_field_size("direct message name", &name, CHANNEL_NAME_MAX_BYTES)?;
        validate_device_id_reference(&participant_device_id)?;

        let context = self.workspace_write_context(&workspace_id)?;
        let local_device_id = self.identity.device_id();
        let personal_notes = &participant_device_id == local_device_id;
        let existing = context.events.iter().find_map(|event| {
            let channel_id = match &event.event.body {
                EventBody::ChannelCreated { channel_id, .. } if personal_notes => channel_id,
                EventBody::DirectMessageChannelCreated { channel_id, .. } if !personal_notes => {
                    channel_id
                }
                _ => return None,
            };
            let channel = context.state.channels.get(channel_id)?;
            let matches = if personal_notes {
                channel.is_personal_notes_for(local_device_id)
            } else {
                channel.is_one_to_one_direct_message()
                    && channel.member_device_ids.contains(local_device_id)
                    && channel.member_device_ids.contains(&participant_device_id)
            };
            matches.then_some((channel_id, &event.event_id))
        });
        if let Some((channel_id, event_id)) = existing {
            let provisioning = self.reconcile_channel_provisioning_outcome(
                &workspace_id,
                channel_id,
                &participant_device_id,
            );
            return Ok(CreatedChannel {
                workspace_id: workspace_id.0,
                channel_id: channel_id.0.clone(),
                event_id: event_id.0.clone(),
                provisioning_state: provisioning.provisioning_state,
                provisioning_error: provisioning.provisioning_error,
            });
        }

        if personal_notes {
            let channel_id = ChannelId::new();
            let mut channel = SignableEvent::new(
                workspace_id.clone(),
                None,
                self.identity.device_id().clone(),
                EventBody::ChannelCreated {
                    channel_id: channel_id.clone(),
                    name: PERSONAL_NOTES_CHANNEL_NAME.to_owned(),
                    is_private: true,
                },
            );
            channel.parents = context.head_event_ids.clone();
            let channel_key = ChannelKey::generate(workspace_id.clone(), channel_id.clone());
            let channel = self.identity.sign_event(channel);
            authorize_event_with_history(&context.events, &channel)?;
            self.save_channel_key(&channel_key)?;
            self.store.append_event(&channel)?;

            return Ok(CreatedChannel {
                workspace_id: workspace_id.0,
                channel_id: channel_id.0,
                event_id: channel.event_id.0,
                provisioning_state: ChannelAccessProvisioningState::Ready,
                provisioning_error: None,
            });
        }

        let channel_id = ChannelId::new();
        let mut participant_device_ids = vec![
            self.identity.device_id().clone(),
            participant_device_id.clone(),
        ];
        participant_device_ids.sort_by(|left, right| left.0.cmp(&right.0));
        participant_device_ids.dedup();
        let mut channel = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::DirectMessageChannelCreated {
                channel_id: channel_id.clone(),
                name,
                participant_device_ids,
            },
        );
        channel.parents = context.head_event_ids.clone();
        let channel_key = ChannelKey::generate(workspace_id.clone(), channel_id.clone());
        let channel = self.identity.sign_event(channel);
        authorize_event_with_history(&context.events, &channel)?;
        self.save_channel_key(&channel_key)?;
        self.store.append_event(&channel)?;

        let provisioning = self.reconcile_channel_provisioning_outcome(
            &workspace_id,
            &channel_id,
            &participant_device_id,
        );
        Ok(CreatedChannel {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            event_id: channel.event_id.0,
            provisioning_state: provisioning.provisioning_state,
            provisioning_error: provisioning.provisioning_error,
        })
    }

    pub fn update_channel_details(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        name: Option<String>,
        topic: Option<String>,
    ) -> Result<UpdatedChannelDetails, RuntimeError> {
        validate_channel_id_reference(&channel_id)?;
        if name.is_none() && topic.is_none() {
            return Err(RuntimeError::MetadataFieldRequired {
                field: "channel details",
            });
        }

        let name = name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        if name.is_none() && topic.is_none() {
            return Err(RuntimeError::MetadataFieldRequired {
                field: "channel name",
            });
        }
        if let Some(name) = name.as_ref() {
            validate_metadata_field_size("channel name", name, CHANNEL_NAME_MAX_BYTES)?;
        }
        let topic = topic.map(|topic| topic.trim().to_owned());
        if let Some(topic) = topic.as_ref() {
            validate_metadata_field_size("channel topic", topic, CHANNEL_TOPIC_MAX_BYTES)?;
        }

        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelDetailsUpdated {
                channel_id: channel_id.clone(),
                name: name.clone(),
                topic: topic.clone(),
                archived: None,
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(UpdatedChannelDetails {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            name,
            topic,
            archived: None,
            event_id: event.event_id.0,
        })
    }

    pub fn update_channel_archive(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        archived: bool,
    ) -> Result<UpdatedChannelDetails, RuntimeError> {
        validate_channel_id_reference(&channel_id)?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelDetailsUpdated {
                channel_id: channel_id.clone(),
                name: None,
                topic: None,
                archived: Some(archived),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(UpdatedChannelDetails {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            name: None,
            topic: None,
            archived: Some(archived),
            event_id: event.event_id.0,
        })
    }

    pub fn update_device_profile(
        &self,
        workspace_id: WorkspaceId,
        display_name: impl AsRef<str>,
    ) -> Result<UpdatedDeviceProfile, RuntimeError> {
        self.update_device_profile_fields(workspace_id, display_name.as_ref(), None)
    }

    pub fn update_device_profile_with_avatar(
        &self,
        workspace_id: WorkspaceId,
        display_name: impl AsRef<str>,
        avatar_id: impl AsRef<str>,
    ) -> Result<UpdatedDeviceProfile, RuntimeError> {
        self.update_device_profile_fields(
            workspace_id,
            display_name.as_ref(),
            Some(avatar_id.as_ref()),
        )
    }

    pub(super) fn update_device_profile_fields(
        &self,
        workspace_id: WorkspaceId,
        display_name: &str,
        avatar_id: Option<&str>,
    ) -> Result<UpdatedDeviceProfile, RuntimeError> {
        let display_name = display_name.trim().to_owned();
        if display_name.is_empty() {
            return Err(RuntimeError::DisplayNameRequired);
        }
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&context.events)?;
        let device_id = self.identity.device_id();
        let existing = state.profiles.get(device_id);
        let current_avatar_id = existing
            .map(|profile| profile.avatar_id.as_str())
            .filter(|avatar_id| !avatar_id.trim().is_empty())
            .or_else(|| {
                state
                    .person_device_links
                    .get(device_id)
                    .and_then(|link| state.person_profiles.get(&link.person_id))
                    .map(|profile| profile.avatar_id.as_str())
            })
            .unwrap_or_default();
        let requested_avatar_id = avatar_id
            .filter(|avatar_id| !avatar_id.trim().is_empty())
            .unwrap_or(current_avatar_id);
        let avatar_id = normalize_avatar_id(requested_avatar_id)?;
        if let Some(existing) = existing
            && existing.display_name == display_name
            && existing.avatar_id == avatar_id
        {
            return Ok(UpdatedDeviceProfile {
                workspace_id: workspace_id.0,
                device_id: device_id.0.clone(),
                display_name,
                avatar_id,
                event_id: existing.updated_event_id.0.clone(),
            });
        }
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::DeviceProfileUpdated {
                display_name: display_name.clone(),
                avatar_id: avatar_id.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(UpdatedDeviceProfile {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            display_name,
            avatar_id,
            event_id: event.event_id.0,
        })
    }

    pub fn update_local_person_profile(
        &self,
        workspace_id: WorkspaceId,
        display_name: impl AsRef<str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        self.update_local_person_profile_fields(workspace_id, display_name.as_ref(), None)
    }

    pub fn update_local_person_profile_with_avatar(
        &self,
        workspace_id: WorkspaceId,
        display_name: impl AsRef<str>,
        avatar_id: impl AsRef<str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        self.update_local_person_profile_fields(
            workspace_id,
            display_name.as_ref(),
            Some(avatar_id.as_ref()),
        )
    }

    pub(super) fn update_local_person_profile_fields(
        &self,
        workspace_id: WorkspaceId,
        display_name: &str,
        avatar_id: Option<&str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let display_name = display_name.trim().to_owned();
        if display_name.is_empty() {
            return Err(RuntimeError::DisplayNameRequired);
        }
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&context.events)?;
        let device_id = self.identity.device_id();
        let person_id = state
            .person_device_links
            .get(device_id)
            .map(|link| link.person_id.clone())
            .unwrap_or_default();

        self.update_person_profile_fields(workspace_id, person_id, &display_name, avatar_id)
    }

    pub fn update_person_profile(
        &self,
        workspace_id: WorkspaceId,
        person_id: PersonId,
        display_name: impl AsRef<str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        self.update_person_profile_fields(workspace_id, person_id, display_name.as_ref(), None)
    }

    pub fn update_person_profile_with_avatar(
        &self,
        workspace_id: WorkspaceId,
        person_id: PersonId,
        display_name: impl AsRef<str>,
        avatar_id: impl AsRef<str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        self.update_person_profile_fields(
            workspace_id,
            person_id,
            display_name.as_ref(),
            Some(avatar_id.as_ref()),
        )
    }

    pub(super) fn update_person_profile_fields(
        &self,
        workspace_id: WorkspaceId,
        person_id: PersonId,
        display_name: &str,
        avatar_id: Option<&str>,
    ) -> Result<UpdatedPersonProfile, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_metadata_field_size("person ID", &person_id.0, PERSON_ID_MAX_BYTES)?;
        let display_name = display_name.trim().to_owned();
        if display_name.is_empty() {
            return Err(RuntimeError::DisplayNameRequired);
        }
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&context.events)?;

        let device_id = self.identity.device_id().clone();
        let existing = state.person_profiles.get(&person_id);
        let current_avatar_id = existing
            .map(|profile| profile.avatar_id.as_str())
            .filter(|avatar_id| !avatar_id.trim().is_empty())
            .or_else(|| {
                state
                    .profiles
                    .get(&device_id)
                    .map(|profile| profile.avatar_id.as_str())
            })
            .unwrap_or_default();
        let requested_avatar_id = avatar_id
            .filter(|avatar_id| !avatar_id.trim().is_empty())
            .unwrap_or(current_avatar_id);
        let avatar_id = normalize_avatar_id(requested_avatar_id)?;
        let already_linked = state
            .person_device_links
            .get(&device_id)
            .is_some_and(|link| link.person_id == person_id);
        let mut history = context.events;
        let mut parents = context.head_event_ids;
        let link_event_id = if already_linked {
            None
        } else {
            let mut link = SignableEvent::new(
                workspace_id.clone(),
                None,
                device_id.clone(),
                EventBody::PersonDeviceLinked {
                    person_id: person_id.clone(),
                    device_id: device_id.clone(),
                },
            );
            link.parents = parents;
            let link = self.sign_authorize_and_append_with_history(link, &history)?;
            parents = vec![link.event_id.clone()];
            let link_event_id = link.event_id.0.clone();
            history.push(link);
            Some(link_event_id)
        };

        if let Some(existing) = existing
            && existing.display_name == display_name
            && existing.avatar_id == avatar_id
        {
            return Ok(UpdatedPersonProfile {
                workspace_id: workspace_id.0,
                person_id: person_id.0,
                device_id: device_id.0,
                display_name,
                avatar_id,
                link_event_id,
                profile_event_id: existing.updated_event_id.0.clone(),
            });
        }

        let mut profile = SignableEvent::new(
            workspace_id.clone(),
            None,
            device_id.clone(),
            EventBody::PersonProfileUpdated {
                person_id: person_id.clone(),
                display_name: display_name.clone(),
                avatar_id: avatar_id.clone(),
            },
        );
        profile.parents = parents;
        let profile = self.sign_authorize_and_append_with_history(profile, &history)?;

        Ok(UpdatedPersonProfile {
            workspace_id: workspace_id.0,
            person_id: person_id.0,
            device_id: device_id.0,
            display_name,
            avatar_id,
            link_event_id,
            profile_event_id: profile.event_id.0,
        })
    }

    pub fn publish_device_key_package(
        &self,
        workspace_id: WorkspaceId,
        protocol: impl AsRef<str>,
        key_package: Vec<u8>,
    ) -> Result<PublishedDeviceKeyPackage, RuntimeError> {
        let protocol = protocol.as_ref().trim().to_owned();
        if protocol.is_empty() {
            return Err(RuntimeError::DeviceKeyPackageProtocolRequired);
        }
        validate_metadata_field_size(
            "device key package protocol",
            &protocol,
            DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
        )?;
        if key_package.is_empty() {
            return Err(RuntimeError::DeviceKeyPackageRequired);
        }
        if key_package.len() > DEVICE_KEY_PACKAGE_MAX_LEN {
            return Err(RuntimeError::DeviceKeyPackageTooLarge);
        }
        // Only the canonical RFC 9420 marker opts into OpenMLS semantics. The legacy
        // `openmls/key-package` marker remains an opaque generic access-file protocol and is
        // deliberately excluded from automatic OpenMLS provisioning.
        if protocol == chaft_mls::OPENMLS_KEY_PACKAGE_PROTOCOL {
            validate_openmls_key_package_for_publisher(self.identity.device_id(), &key_package)?;
        }

        let key_package_id = DeviceKeyPackageId::new();
        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::DeviceKeyPackagePublished {
                key_package_id: key_package_id.clone(),
                protocol: protocol.clone(),
                key_package,
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        let byte_len = match &event.event.body {
            EventBody::DeviceKeyPackagePublished { key_package, .. } => key_package.len(),
            _ => 0,
        };

        Ok(PublishedDeviceKeyPackage {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            key_package_id: key_package_id.0,
            protocol,
            byte_len,
            event_id: event.event_id.0,
        })
    }

    pub fn publish_peer_endpoint(
        &self,
        workspace_id: WorkspaceId,
        endpoint_id: impl AsRef<str>,
        endpoint: impl AsRef<str>,
        transport: impl AsRef<str>,
        is_backup_peer: bool,
        expires_at_ms: Option<i64>,
    ) -> Result<PublishedPeerEndpoint, RuntimeError> {
        self.publish_peer_endpoint_with_replica_capability(PublishPeerEndpointRequest {
            workspace_id,
            endpoint_id: endpoint_id.as_ref().to_owned(),
            endpoint: endpoint.as_ref().to_owned(),
            transport: transport.as_ref().to_owned(),
            is_backup_peer,
            expires_at_ms,
            replica_storage_class: None,
            replica_retention_hint: None,
        })
    }

    pub fn publish_peer_endpoint_with_replica_capability(
        &self,
        request: PublishPeerEndpointRequest,
    ) -> Result<PublishedPeerEndpoint, RuntimeError> {
        let PublishPeerEndpointRequest {
            workspace_id,
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            expires_at_ms,
            replica_storage_class,
            replica_retention_hint,
        } = request;

        let endpoint_id = endpoint_id.trim().to_owned();
        if endpoint_id.is_empty() {
            return Err(RuntimeError::PeerEndpointIdRequired);
        }
        validate_metadata_field_size("peer endpoint ID", &endpoint_id, PEER_ENDPOINT_ID_MAX_BYTES)?;
        let endpoint = endpoint.trim().to_owned();
        if endpoint.is_empty() {
            return Err(RuntimeError::PeerEndpointRequired);
        }
        validate_metadata_field_size("peer endpoint", &endpoint, PEER_ENDPOINT_MAX_BYTES)?;
        if !peer_endpoint_hint_is_supported(&endpoint) {
            return Err(RuntimeError::UnsupportedPeerEndpoint);
        }
        let transport = transport.trim().to_owned();
        if transport.is_empty() {
            return Err(RuntimeError::PeerEndpointTransportRequired);
        }
        validate_metadata_field_size(
            "peer endpoint transport",
            &transport,
            PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
        )?;
        if !peer_endpoint_hint_transport_is_consistent(&endpoint, &transport) {
            return Err(RuntimeError::PeerEndpointTransportMismatch);
        }
        let replica_retention_hint = match replica_retention_hint {
            Some(hint) => {
                let hint = hint.trim().to_owned();
                if hint.is_empty() {
                    return Err(RuntimeError::MetadataFieldRequired {
                        field: "replica retention hint",
                    });
                }
                validate_metadata_field_size(
                    "replica retention hint",
                    &hint,
                    REPLICA_RETENTION_HINT_MAX_BYTES,
                )?;
                Some(hint)
            }
            None => None,
        };
        if !is_backup_peer && (replica_storage_class.is_some() || replica_retention_hint.is_some())
        {
            return Err(RuntimeError::ReplicaCapabilityRequiresBackupPeer);
        }

        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: endpoint_id.clone(),
                endpoint: endpoint.clone(),
                transport: transport.clone(),
                is_backup_peer,
                expires_at_ms,
                replica_storage_class,
                replica_retention_hint: replica_retention_hint.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(PublishedPeerEndpoint {
            workspace_id: workspace_id.0,
            device_id: self.identity.device_id().0.clone(),
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            expires_at_ms,
            replica_storage_class,
            replica_retention_hint,
            event_id: event.event_id.0,
        })
    }
}
