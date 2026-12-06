use chaft_crypto::seal_message_markdown;
use chaft_types::{
    ChannelId, DEVICE_DISPLAY_NAME_MAX_BYTES, DeviceId, EventBody, MessageId,
    PEER_ENDPOINT_MAX_BYTES, REACTION_TEXT_MAX_BYTES, SignableEvent,
    WORKSPACE_ACCESS_POLICY_MAX_BYTES, WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
    WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES, WORKSPACE_INVITE_ID_MAX_BYTES,
    WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES, WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
    WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES, WorkspaceAccessPolicy, WorkspaceId,
    WorkspaceInviteResolution, WorkspaceJoinRequestResolution, WorkspaceRole,
};

use crate::{
    LocalRuntime, PendingAttachment, RuntimeError,
    runtime_validation::{validate_device_id_reference, validate_metadata_field_size},
    validate_channel_id_reference, validate_message_id_reference, validate_message_markdown_size,
    validate_workspace_id_reference,
};

use super::*;

impl LocalRuntime {
    pub fn invite_member(
        &self,
        workspace_id: WorkspaceId,
        invitee_device_id: DeviceId,
        role: WorkspaceRole,
    ) -> Result<InvitedMember, RuntimeError> {
        validate_device_id_reference(&invitee_device_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut invite = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::MemberInvited {
                invitee_device_id: invitee_device_id.clone(),
                role,
            },
        );
        invite.parents = context.head_event_ids.clone();
        let invite = self.sign_authorize_and_append_with_history(invite, &context.events)?;
        let openmls =
            self.auto_add_openmls_workspace_member_if_ready(&workspace_id, &invitee_device_id);

        Ok(InvitedMember {
            workspace_id: workspace_id.0,
            invitee_device_id: invitee_device_id.0,
            role,
            event_id: invite.event_id.0,
            openmls_member_add_event_id: openmls.as_ref().map(|added| added.event_id.clone()),
            openmls_epoch: openmls.as_ref().map(|added| added.epoch),
            openmls_member_count: openmls.as_ref().map(|added| added.member_count),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_workspace_join_request(
        &self,
        workspace_id: WorkspaceId,
        request_id: String,
        requester_device_id: DeviceId,
        display_name: String,
        note: String,
        source_type: String,
        source_invite_id: String,
        source_display_name: String,
        source_approval_policy: String,
    ) -> Result<RecordedWorkspaceJoinRequest, RuntimeError> {
        self.record_workspace_join_request_with_response_route(
            workspace_id,
            request_id,
            requester_device_id,
            display_name,
            note,
            source_type,
            source_invite_id,
            source_display_name,
            source_approval_policy,
            String::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_workspace_join_request_with_response_route(
        &self,
        workspace_id: WorkspaceId,
        request_id: String,
        requester_device_id: DeviceId,
        display_name: String,
        note: String,
        source_type: String,
        source_invite_id: String,
        source_display_name: String,
        source_approval_policy: String,
        response_peer_endpoint: String,
    ) -> Result<RecordedWorkspaceJoinRequest, RuntimeError> {
        validate_device_id_reference(&requester_device_id)?;
        let request_id = request_id.trim().to_owned();
        let display_name = display_name.trim().to_owned();
        let note = note.trim().to_owned();
        let source_type = source_type.trim().to_owned();
        let source_invite_id = source_invite_id.trim().to_owned();
        let source_display_name = source_display_name.trim().to_owned();
        let source_approval_policy = source_approval_policy.trim().to_owned();
        let response_peer_endpoint = response_peer_endpoint.trim().to_owned();
        if request_id.is_empty() {
            return Err(RuntimeError::MetadataFieldRequired {
                field: "join request ID",
            });
        }
        if display_name.is_empty() {
            return Err(RuntimeError::DisplayNameRequired);
        }
        validate_metadata_field_size(
            "join request ID",
            &request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
        validate_metadata_field_size(
            "join request note",
            &note,
            WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "join request source",
            &source_type,
            WORKSPACE_ACCESS_POLICY_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "source invite ID",
            &source_invite_id,
            WORKSPACE_INVITE_ID_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "source display name",
            &source_display_name,
            DEVICE_DISPLAY_NAME_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "source approval policy",
            &source_approval_policy,
            WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "join request response peer endpoint",
            &response_peer_endpoint,
            PEER_ENDPOINT_MAX_BYTES,
        )?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut request = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceJoinRequestRecorded {
                request_id: request_id.clone(),
                requester_device_id: requester_device_id.clone(),
                display_name: display_name.clone(),
                note: note.clone(),
                source_type: source_type.clone(),
                source_invite_id: source_invite_id.clone(),
                source_display_name: source_display_name.clone(),
                source_approval_policy: source_approval_policy.clone(),
                response_peer_endpoint: response_peer_endpoint.clone(),
            },
        );
        request.parents = context.head_event_ids.clone();
        let request = self.sign_authorize_and_append_with_history(request, &context.events)?;

        Ok(RecordedWorkspaceJoinRequest {
            workspace_id: workspace_id.0,
            request_id,
            requester_device_id: requester_device_id.0,
            display_name,
            note,
            source_type,
            source_invite_id,
            source_display_name,
            source_approval_policy,
            event_id: request.event_id.0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_workspace_invite(
        &self,
        workspace_id: WorkspaceId,
        invite_id: String,
        invitee_device_id: DeviceId,
        display_name: String,
        role: WorkspaceRole,
        request_id: Option<String>,
        expires_at: String,
        approval_policy: String,
        sync_expectation: String,
    ) -> Result<RecordedWorkspaceInvite, RuntimeError> {
        validate_device_id_reference(&invitee_device_id)?;
        let invite_id = invite_id.trim().to_owned();
        let display_name = display_name.trim().to_owned();
        let request_id = request_id
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let expires_at = expires_at.trim().to_owned();
        let approval_policy = approval_policy.trim().to_owned();
        let sync_expectation = sync_expectation.trim().to_owned();
        if invite_id.is_empty() {
            return Err(RuntimeError::MetadataFieldRequired { field: "invite ID" });
        }
        validate_metadata_field_size("invite ID", &invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
        validate_metadata_field_size("display name", &display_name, DEVICE_DISPLAY_NAME_MAX_BYTES)?;
        if let Some(request_id) = request_id.as_ref() {
            validate_metadata_field_size(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )?;
        }
        validate_metadata_field_size(
            "invite expiry",
            &expires_at,
            WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "invite approval policy",
            &approval_policy,
            WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
        )?;
        validate_metadata_field_size(
            "invite sync expectation",
            &sync_expectation,
            WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
        )?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut invite = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceInviteRecorded {
                invite_id: invite_id.clone(),
                invitee_device_id: invitee_device_id.clone(),
                display_name: display_name.clone(),
                role,
                request_id: request_id.clone(),
                expires_at: expires_at.clone(),
                approval_policy: approval_policy.clone(),
                sync_expectation: sync_expectation.clone(),
            },
        );
        invite.parents = context.head_event_ids.clone();
        let invite = self.sign_authorize_and_append_with_history(invite, &context.events)?;

        Ok(RecordedWorkspaceInvite {
            workspace_id: workspace_id.0,
            invite_id,
            invitee_device_id: invitee_device_id.0,
            display_name,
            role,
            request_id,
            expires_at,
            approval_policy,
            sync_expectation,
            event_id: invite.event_id.0,
        })
    }

    pub fn resolve_workspace_invite(
        &self,
        workspace_id: WorkspaceId,
        invite_id: String,
        resolution: WorkspaceInviteResolution,
    ) -> Result<ResolvedWorkspaceInvite, RuntimeError> {
        let invite_id = invite_id.trim().to_owned();
        if invite_id.is_empty() {
            return Err(RuntimeError::MetadataFieldRequired { field: "invite ID" });
        }
        validate_metadata_field_size("invite ID", &invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;

        let expected_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut invite = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceInviteResolved {
                invite_id: invite_id.clone(),
                resolution,
            },
        );
        invite.parents = context.head_event_ids.clone();
        let invite = self.identity.sign_event(invite);
        chaft_core::authorize_event_with_history(&context.events, &invite)?;
        if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_ids {
            return Err(chaft_store::StoreError::WorkspaceHistoryChanged.into());
        }
        if let Some(record) = context.state.invites.get(&invite_id) {
            self.revoke_coordinated_invite(
                &workspace_id,
                &invite_id,
                &record.created_by_device_id,
                &record.sync_expectation,
            )?;
        }
        self.store
            .append_events_atomically_if_workspace_history_matches(
                &workspace_id.0,
                &expected_ids,
                std::slice::from_ref(&invite),
            )?;

        Ok(ResolvedWorkspaceInvite {
            workspace_id: workspace_id.0,
            invite_id,
            resolution,
            event_id: invite.event_id.0,
        })
    }

    pub fn resolve_workspace_join_request(
        &self,
        workspace_id: WorkspaceId,
        request_id: String,
        resolution: WorkspaceJoinRequestResolution,
    ) -> Result<ResolvedWorkspaceJoinRequest, RuntimeError> {
        let request_id = request_id.trim().to_owned();
        if request_id.is_empty() {
            return Err(RuntimeError::MetadataFieldRequired {
                field: "join request ID",
            });
        }
        validate_metadata_field_size(
            "join request ID",
            &request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        )?;

        let context = self.workspace_write_context(&workspace_id)?;
        let mut request = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceJoinRequestResolved {
                request_id: request_id.clone(),
                resolution,
            },
        );
        request.parents = context.head_event_ids.clone();
        let request = self.sign_authorize_and_append_with_history(request, &context.events)?;

        Ok(ResolvedWorkspaceJoinRequest {
            workspace_id: workspace_id.0,
            request_id,
            resolution,
            event_id: request.event_id.0,
        })
    }

    pub fn update_member_role(
        &self,
        workspace_id: WorkspaceId,
        member_device_id: DeviceId,
        role: WorkspaceRole,
    ) -> Result<UpdatedMemberRole, RuntimeError> {
        validate_device_id_reference(&member_device_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut update = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::MemberRoleUpdated {
                member_device_id: member_device_id.clone(),
                role,
            },
        );
        update.parents = context.head_event_ids.clone();
        let update = self.sign_authorize_and_append_with_history(update, &context.events)?;

        Ok(UpdatedMemberRole {
            workspace_id: workspace_id.0,
            member_device_id: member_device_id.0,
            role,
            event_id: update.event_id.0,
        })
    }

    pub fn update_workspace_access_policy(
        &self,
        workspace_id: WorkspaceId,
        access_policy: WorkspaceAccessPolicy,
    ) -> Result<UpdatedWorkspaceAccessPolicy, RuntimeError> {
        let context = self.workspace_write_context(&workspace_id)?;
        let mut update = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::WorkspaceAccessPolicyUpdated {
                policy: access_policy,
            },
        );
        update.parents = context.head_event_ids.clone();
        let update = self.sign_authorize_and_append_with_history(update, &context.events)?;

        Ok(UpdatedWorkspaceAccessPolicy {
            workspace_id: workspace_id.0,
            access_policy,
            event_id: update.event_id.0,
        })
    }

    pub fn remove_member(
        &self,
        workspace_id: WorkspaceId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedMember, RuntimeError> {
        validate_device_id_reference(&removed_device_id)?;
        let openmls_index = self.openmls_removal_index(&workspace_id)?;
        if openmls_index.has_forked_workspace_group()
            || openmls_index.workspace_group_has_device(&removed_device_id)
        {
            return Err(RuntimeError::OpenMlsWorkspaceRevocationPending {
                workspace_id,
                device_id: removed_device_id,
            });
        }
        if let Some(channel_id) = openmls_index.first_forked_channel_id().or_else(|| {
            openmls_index
                .channel_group_ids_for_device(&removed_device_id)
                .into_iter()
                .next()
        }) {
            return Err(RuntimeError::OpenMlsChannelRevocationPending {
                workspace_id,
                channel_id,
                device_id: removed_device_id,
            });
        }
        let context = self.workspace_write_context(&workspace_id)?;
        let mut removal = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::MemberRemoved {
                removed_device_id: removed_device_id.clone(),
            },
        );
        removal.parents = context.head_event_ids.clone();
        let removal = self.sign_authorize_and_append_with_history(removal, &context.events)?;

        Ok(RemovedMember {
            workspace_id: workspace_id.0,
            removed_device_id: removed_device_id.0,
            event_id: removal.event_id.0,
        })
    }

    pub fn remove_member_with_openmls(
        &self,
        workspace_id: WorkspaceId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedMemberWithOpenMls, RuntimeError> {
        self.require_member_removal_authorized(&workspace_id, &removed_device_id)?;
        let openmls_index = self.openmls_removal_index(&workspace_id)?;
        if openmls_index.has_forked_workspace_group() {
            return Err(RuntimeError::OpenMlsWorkspaceRevocationPending {
                workspace_id,
                device_id: removed_device_id,
            });
        }
        if let Some(channel_id) = openmls_index.first_forked_channel_id() {
            return Err(RuntimeError::OpenMlsChannelRevocationPending {
                workspace_id,
                channel_id,
                device_id: removed_device_id,
            });
        }
        let workspace_group_ids = openmls_index.workspace_group_ids_for_device(&removed_device_id);
        let has_workspace_openmls_access = !workspace_group_ids.is_empty();
        let channel_ids = openmls_index.channel_group_ids_for_device(&removed_device_id);

        if has_workspace_openmls_access {
            let Some(local_group_id) = self.local_openmls_workspace_group_id(&workspace_id)? else {
                return Err(RuntimeError::OpenMlsWorkspaceGroupMissing { workspace_id });
            };
            if workspace_group_ids.len() != 1 || workspace_group_ids[0] != local_group_id {
                return Err(RuntimeError::OpenMlsWorkspaceRevocationPending {
                    workspace_id,
                    device_id: removed_device_id,
                });
            }
        }
        for channel_id in &channel_ids {
            let Some(local_group_id) =
                self.local_openmls_channel_group_id(&workspace_id, channel_id)?
            else {
                return Err(RuntimeError::OpenMlsChannelGroupMissing {
                    workspace_id,
                    channel_id: channel_id.clone(),
                });
            };
            let active_group_ids = openmls_index
                .channel_group_ids_for_device_in_channel(channel_id, &removed_device_id);
            if active_group_ids.len() != 1 || active_group_ids[0] != local_group_id {
                return Err(RuntimeError::OpenMlsChannelRevocationPending {
                    workspace_id,
                    channel_id: channel_id.clone(),
                    device_id: removed_device_id,
                });
            }
        }

        // A workspace can contain both MLS state and legacy manually shared
        // keys. Rotate every local manual key before changing logical
        // membership so a partially replicated removal never leaves the old
        // encryption path usable for future messages.
        let manual_key_rotation = self
            .workspace_key_path(&workspace_id)
            .exists()
            .then(|| self.rotate_workspace_manual_keys(workspace_id.clone()))
            .transpose()?;

        let mut channel_openmls_event_ids = Vec::with_capacity(channel_ids.len());
        for channel_id in channel_ids {
            channel_openmls_event_ids.push(
                self.remove_openmls_channel_group_member(
                    workspace_id.clone(),
                    channel_id,
                    removed_device_id.clone(),
                )?
                .event_id,
            );
        }
        let openmls = has_workspace_openmls_access
            .then(|| {
                self.remove_openmls_workspace_group_member(
                    workspace_id.clone(),
                    removed_device_id.clone(),
                )
            })
            .transpose()?;
        let removal = self.remove_member(workspace_id, removed_device_id)?;

        Ok(RemovedMemberWithOpenMls {
            workspace_id: removal.workspace_id,
            removed_device_id: removal.removed_device_id,
            openmls_event_id: openmls.as_ref().map(|removed| removed.event_id.clone()),
            removal_event_id: removal.event_id,
            openmls_epoch: openmls.as_ref().map(|removed| removed.epoch),
            openmls_member_count: openmls.as_ref().map(|removed| removed.member_count),
            openmls_private_group_state_path: openmls
                .map(|removed| removed.private_group_state_path),
            channel_openmls_removal_count: channel_openmls_event_ids.len(),
            channel_openmls_event_ids,
            manual_key_rotation,
        })
    }

    pub fn remove_member_with_key_rotation(
        &self,
        workspace_id: WorkspaceId,
        removed_device_id: DeviceId,
    ) -> Result<RemovedMemberWithKeyRotation, RuntimeError> {
        self.require_member_removal_authorized(&workspace_id, &removed_device_id)?;
        let key_rotations = self.rotate_workspace_manual_keys(workspace_id.clone())?;
        let removal = self.remove_member(workspace_id, removed_device_id)?;

        Ok(RemovedMemberWithKeyRotation {
            workspace_id: removal.workspace_id,
            removed_device_id: removal.removed_device_id,
            removal_event_id: removal.event_id,
            workspace_key_rotation: key_rotations.workspace_key_rotation,
            channel_key_rotation_count: key_rotations.channel_key_rotation_count,
            channel_key_rotations: key_rotations.channel_key_rotations,
        })
    }

    fn require_member_removal_authorized(
        &self,
        workspace_id: &WorkspaceId,
        removed_device_id: &DeviceId,
    ) -> Result<(), RuntimeError> {
        validate_device_id_reference(removed_device_id)?;
        let context = self.workspace_write_context(workspace_id)?;
        context
            .state
            .access_index()
            .authorize_member_removal(self.identity.device_id(), removed_device_id)?;
        Ok(())
    }

    pub fn add_channel_member(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        member_device_id: DeviceId,
    ) -> Result<AddedChannelMember, RuntimeError> {
        validate_device_id_reference(&member_device_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut grant = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelMemberAdded {
                channel_id: channel_id.clone(),
                member_device_id: member_device_id.clone(),
            },
        );
        grant.parents = context.head_event_ids.clone();
        let grant = self.sign_authorize_and_append_with_history(grant, &context.events)?;
        let provisioning = self.reconcile_channel_provisioning_outcome(
            &workspace_id,
            &channel_id,
            &member_device_id,
        );

        Ok(AddedChannelMember {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            member_device_id: member_device_id.0,
            event_id: grant.event_id.0,
            openmls_member_add_event_id: provisioning.event_id,
            openmls_epoch: provisioning.openmls_epoch,
            openmls_member_count: provisioning.openmls_member_count,
            provisioning_state: provisioning.provisioning_state,
            provisioning_error: provisioning.provisioning_error,
        })
    }

    pub fn remove_channel_member(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        member_device_id: DeviceId,
    ) -> Result<RemovedChannelMember, RuntimeError> {
        validate_device_id_reference(&member_device_id)?;
        let openmls_index = self.openmls_removal_index(&workspace_id)?;
        if openmls_index.channel_has_forked_group(&channel_id)
            || openmls_index.channel_group_has_device(&channel_id, &member_device_id)
        {
            return Err(RuntimeError::OpenMlsChannelRevocationPending {
                workspace_id,
                channel_id,
                device_id: member_device_id,
            });
        }
        let context = self.workspace_write_context(&workspace_id)?;
        let mut removal = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ChannelMemberRemoved {
                channel_id: channel_id.clone(),
                member_device_id: member_device_id.clone(),
            },
        );
        removal.parents = context.head_event_ids.clone();
        let removal = self.sign_authorize_and_append_with_history(removal, &context.events)?;

        Ok(RemovedChannelMember {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            member_device_id: member_device_id.0,
            event_id: removal.event_id.0,
        })
    }

    pub fn remove_channel_member_with_openmls(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        member_device_id: DeviceId,
    ) -> Result<RemovedChannelMemberWithOpenMls, RuntimeError> {
        validate_device_id_reference(&member_device_id)?;
        let openmls_index = self.openmls_removal_index(&workspace_id)?;
        if openmls_index.channel_has_forked_group(&channel_id) {
            return Err(RuntimeError::OpenMlsChannelRevocationPending {
                workspace_id,
                channel_id,
                device_id: member_device_id,
            });
        }
        let active_group_ids =
            openmls_index.channel_group_ids_for_device_in_channel(&channel_id, &member_device_id);
        if !active_group_ids.is_empty() {
            let Some(local_group_id) =
                self.local_openmls_channel_group_id(&workspace_id, &channel_id)?
            else {
                return Err(RuntimeError::OpenMlsChannelGroupMissing {
                    workspace_id,
                    channel_id,
                });
            };
            if active_group_ids.len() != 1 || active_group_ids[0] != local_group_id {
                return Err(RuntimeError::OpenMlsChannelRevocationPending {
                    workspace_id,
                    channel_id,
                    device_id: member_device_id,
                });
            }
        }
        let manual_key_rotation = self
            .channel_key_path(&workspace_id, &channel_id)
            .exists()
            .then(|| self.rotate_channel_key(workspace_id.clone(), channel_id.clone()))
            .transpose()?;
        let openmls = (!active_group_ids.is_empty())
            .then(|| {
                self.remove_openmls_channel_group_member(
                    workspace_id.clone(),
                    channel_id.clone(),
                    member_device_id.clone(),
                )
            })
            .transpose()?;
        let removal = self.remove_channel_member(workspace_id, channel_id, member_device_id)?;

        Ok(RemovedChannelMemberWithOpenMls {
            workspace_id: removal.workspace_id,
            channel_id: removal.channel_id,
            member_device_id: removal.member_device_id,
            openmls_event_id: openmls.as_ref().map(|removed| removed.event_id.clone()),
            removal_event_id: removal.event_id,
            openmls_epoch: openmls.as_ref().map(|removed| removed.epoch),
            openmls_member_count: openmls.as_ref().map(|removed| removed.member_count),
            openmls_private_group_state_path: openmls
                .map(|removed| removed.private_group_state_path),
            manual_key_rotation,
        })
    }

    pub fn remove_channel_member_with_key_rotation(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        member_device_id: DeviceId,
    ) -> Result<RemovedChannelMemberWithKeyRotation, RuntimeError> {
        validate_device_id_reference(&member_device_id)?;
        let channel_key_rotation =
            self.rotate_channel_key(workspace_id.clone(), channel_id.clone())?;
        let removal = self.remove_channel_member(workspace_id, channel_id, member_device_id)?;

        Ok(RemovedChannelMemberWithKeyRotation {
            workspace_id: removal.workspace_id,
            channel_id: removal.channel_id,
            member_device_id: removal.member_device_id,
            removal_event_id: removal.event_id,
            channel_key_rotation,
        })
    }

    pub fn send_message(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        markdown: impl AsRef<str>,
    ) -> Result<CreatedMessage, RuntimeError> {
        self.send_message_with_attachments(workspace_id, channel_id, markdown, None, Vec::new())
    }

    pub fn send_message_reply(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        reply_to_message_id: MessageId,
        markdown: impl AsRef<str>,
    ) -> Result<CreatedMessage, RuntimeError> {
        self.send_message_with_attachments(
            workspace_id,
            channel_id,
            markdown,
            Some(reply_to_message_id),
            Vec::new(),
        )
    }

    pub(crate) fn send_message_with_attachments(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        markdown: impl AsRef<str>,
        reply_to_message_id: Option<MessageId>,
        pending_attachments: Vec<PendingAttachment>,
    ) -> Result<CreatedMessage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_channel_id_reference(&channel_id)?;
        if let Some(reply_to_message_id) = reply_to_message_id.as_ref() {
            validate_message_id_reference(reply_to_message_id)?;
        }
        let markdown = markdown.as_ref().to_owned();
        validate_message_markdown_size(&markdown)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let content_key = self.content_key_for_local_write_in_state(
            &workspace_id,
            &channel_id,
            &context.state,
            &context.events,
        )?;
        let message_id = MessageId::new();
        let _blob_gc_read_guard =
            crate::blob_transfer_runtime::BlobGcReadGuard::acquire(&self.paths.data_dir)?;
        let (attachments, _blob_pins) = self.seal_and_store_attachments_pinned(
            &workspace_id,
            &channel_id,
            &message_id,
            &content_key,
            pending_attachments,
        )?;
        let sealed_markdown = seal_message_markdown(
            content_key.key_id(),
            content_key.content_key(),
            &workspace_id,
            &channel_id,
            &message_id,
            &markdown,
        )?;
        let mut message = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            match reply_to_message_id.clone() {
                Some(reply_to_message_id) => EventBody::MessageReplyCreatedEncrypted {
                    message_id: message_id.clone(),
                    reply_to_message_id,
                    sealed_markdown,
                    attachments,
                },
                None => EventBody::MessageCreatedEncrypted {
                    message_id: message_id.clone(),
                    sealed_markdown,
                    attachments,
                },
            },
        );
        message.parents = context.head_event_ids.clone();
        let message = self.sign_authorize_and_append_with_history(message, &context.events)?;
        let _ = self.index_message_plaintext(
            &workspace_id,
            &channel_id,
            &message_id,
            &message.event_id,
            message.event.timestamp.physical_ms,
            &markdown,
        );

        Ok(CreatedMessage {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            message_id: message_id.0,
            reply_to_message_id: reply_to_message_id.map(|message_id| message_id.0),
            event_id: message.event_id.0,
            encrypted: true,
            attachment_count: match &message.event.body {
                EventBody::MessageCreatedEncrypted { attachments, .. }
                | EventBody::MessageReplyCreatedEncrypted { attachments, .. } => attachments.len(),
                _ => 0,
            },
        })
    }

    pub fn edit_message(
        &self,
        workspace_id: WorkspaceId,
        message_id: MessageId,
        markdown: impl AsRef<str>,
    ) -> Result<EditedMessage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_message_id_reference(&message_id)?;
        let markdown = markdown.as_ref().to_owned();
        validate_message_markdown_size(&markdown)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let message_view =
            Self::message_view_from_state(&context.state, &workspace_id, &message_id)?;
        let channel_id = message_view.channel_id.clone();
        let indexed_event_id = message_view.author_event_id.clone();
        let indexed_physical_ms = context
            .events
            .iter()
            .find(|event| event.event_id == indexed_event_id)
            .map(|event| event.event.timestamp.physical_ms)
            .unwrap_or_default();
        let content_key = self.content_key_for_local_write_in_state(
            &workspace_id,
            &channel_id,
            &context.state,
            &context.events,
        )?;
        let sealed_markdown = seal_message_markdown(
            content_key.key_id(),
            content_key.content_key(),
            &workspace_id,
            &channel_id,
            &message_id,
            &markdown,
        )?;
        let mut message = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::MessageEditedEncrypted {
                message_id: message_id.clone(),
                sealed_markdown,
            },
        );
        message.parents = context.head_event_ids.clone();
        let message = self.sign_authorize_and_append_with_history(message, &context.events)?;
        let _ = self.index_message_plaintext(
            &workspace_id,
            &channel_id,
            &message_id,
            &indexed_event_id,
            indexed_physical_ms,
            &markdown,
        );

        Ok(EditedMessage {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            message_id: message_id.0,
            event_id: message.event_id.0,
            encrypted: true,
        })
    }

    pub fn delete_message(
        &self,
        workspace_id: WorkspaceId,
        message_id: MessageId,
    ) -> Result<DeletedMessage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_message_id_reference(&message_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let message_view =
            Self::message_view_from_state(&context.state, &workspace_id, &message_id)?;
        let channel_id = message_view.channel_id.clone();
        let mut message = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::MessageDeleted {
                message_id: message_id.clone(),
            },
        );
        message.parents = context.head_event_ids.clone();
        let message = self.sign_authorize_and_append_with_history(message, &context.events)?;
        let _ = self.remove_message_from_search(&workspace_id, &message_id);

        Ok(DeletedMessage {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            message_id: message_id.0,
            event_id: message.event_id.0,
        })
    }

    pub fn add_reaction(
        &self,
        workspace_id: WorkspaceId,
        message_id: MessageId,
        reaction: impl AsRef<str>,
    ) -> Result<AddedReaction, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_message_id_reference(&message_id)?;
        let reaction = reaction.as_ref().trim().to_owned();
        if reaction.is_empty() {
            return Err(RuntimeError::ReactionRequired);
        }
        validate_metadata_field_size("reaction", &reaction, REACTION_TEXT_MAX_BYTES)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let channel_id =
            Self::message_channel_id_from_state(&context.state, &workspace_id, &message_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: reaction.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(AddedReaction {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            message_id: message_id.0,
            reaction,
            event_id: event.event_id.0,
        })
    }

    pub fn remove_reaction(
        &self,
        workspace_id: WorkspaceId,
        message_id: MessageId,
        reaction: impl AsRef<str>,
    ) -> Result<RemovedReaction, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_message_id_reference(&message_id)?;
        let reaction = reaction.as_ref().trim().to_owned();
        if reaction.is_empty() {
            return Err(RuntimeError::ReactionRequired);
        }
        validate_metadata_field_size("reaction", &reaction, REACTION_TEXT_MAX_BYTES)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let channel_id =
            Self::message_channel_id_from_state(&context.state, &workspace_id, &message_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::ReactionRemoved {
                message_id: message_id.clone(),
                reaction: reaction.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(RemovedReaction {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            message_id: message_id.0,
            reaction,
            event_id: event.event_id.0,
        })
    }

    pub fn mark_channel_read(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    ) -> Result<MarkedChannelRead, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_channel_id_reference(&channel_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let read_through_event_id =
            Self::latest_channel_read_event_id_from_context(&context, &workspace_id, &channel_id)?;
        if Self::channel_is_read_through_in_state(
            &context.state,
            self.identity.device_id(),
            &channel_id,
            &read_through_event_id,
        ) {
            return Ok(MarkedChannelRead {
                workspace_id: workspace_id.0,
                channel_id: channel_id.0,
                read_through_event_id: read_through_event_id.0,
                marker_event_id: None,
                already_read: true,
            });
        }

        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            self.identity.device_id().clone(),
            EventBody::ReadMarkerUpdated {
                channel_id: channel_id.clone(),
                event_id: read_through_event_id.clone(),
            },
        );
        event.parents = context.head_event_ids.clone();
        let event = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(MarkedChannelRead {
            workspace_id: workspace_id.0,
            channel_id: channel_id.0,
            read_through_event_id: read_through_event_id.0,
            marker_event_id: Some(event.event_id.0),
            already_read: false,
        })
    }
}
