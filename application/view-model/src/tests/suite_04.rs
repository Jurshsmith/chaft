use super::*;

#[test]
fn snapshot_json_uses_qml_friendly_camel_case_fields() {
    let snapshot = WorkspaceSnapshot {
        workspace_id: "wrk_test".to_owned(),
        name: "Chaft".to_owned(),
        access_policy: WorkspaceAccessPolicy::InviteOnly,
        deleted: false,
        channels: vec![ChannelSnapshot {
            channel_id: "chn_general".to_owned(),
            name: "general".to_owned(),
            topic: "Workspace updates and daily coordination".to_owned(),
            archived: false,
            is_private: false,
            local_content_ready: true,
            access_state: "ready".to_owned(),
            member_count: 1,
            member_device_ids: Vec::new(),
            direct_message: false,
            direct_message_participant_device_ids: Vec::new(),
            personal_notes: false,
            unread_count: 3,
            unread_notification_events: Vec::new(),
            latest_activity: None,
            access_history: vec![ChannelAccessHistorySnapshot {
                event_id: "evt_access".to_owned(),
                kind: "added".to_owned(),
                actor_device_id: "dev_test".to_owned(),
                actor_display_name: Some("Mira".to_owned()),
                actor_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
                target_device_id: Some("dev_invitee".to_owned()),
                target_display_name: Some("Rina".to_owned()),
                target_avatar_id: "relay-v1:g01:p01:c01".to_owned(),
                physical_ms: 1_700_000_000_030,
                title: "Room membership added".to_owned(),
                detail: "Rina is allowed to join this room. Message access may still be preparing."
                    .to_owned(),
            }],
        }],
        profiles: vec![DeviceProfileSnapshot {
            device_id: "dev_test".to_owned(),
            display_name: "Mira".to_owned(),
            avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            updated_event_id: "evt_device_profile".to_owned(),
        }],
        person_profiles: vec![PersonProfileSnapshot {
            person_id: "person_mira".to_owned(),
            display_name: "Mira Chen".to_owned(),
            avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            updated_event_id: "evt_person_profile".to_owned(),
            updated_by_device_id: "dev_test".to_owned(),
        }],
        person_device_links: vec![PersonDeviceLinkSnapshot {
            person_id: "person_mira".to_owned(),
            person_display_name: Some("Mira Chen".to_owned()),
            person_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            device_id: "dev_test".to_owned(),
            device_display_name: Some("Mira".to_owned()),
            device_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            linked_event_id: "evt_person_link".to_owned(),
        }],
        members: vec![WorkspaceMemberSnapshot {
            device_id: "dev_test".to_owned(),
            role: WorkspaceRole::Owner,
            display_name: Some("Mira".to_owned()),
            avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            profile_event_id: Some("evt_profile".to_owned()),
            membership_event_id: "evt_workspace".to_owned(),
        }],
        invites: vec![WorkspaceInviteSnapshot {
            invite_id: "inv_test".to_owned(),
            invitee_device_id: "dev_invitee".to_owned(),
            invitee_display_name: Some("Rina".to_owned()),
            invitee_avatar_id: "relay-v1:g01:p01:c01".to_owned(),
            display_name: "Rina".to_owned(),
            invite_label: String::new(),
            role: WorkspaceRole::Member,
            request_id: Some("req_test".to_owned()),
            expires_at: "2026-07-14T12:00:00Z".to_owned(),
            approval_policy: "invite_file".to_owned(),
            sync_expectation: "endpoint_bootstrap".to_owned(),
            capability_public_key: String::new(),
            peer_delegated: false,
            max_claims: 1,
            claim_count: 0,
            remaining_claims: 1,
            claimable: false,
            status: "invited".to_owned(),
            created_event_id: "evt_invite".to_owned(),
            created_by_device_id: "dev_test".to_owned(),
            created_by_display_name: Some("Mira".to_owned()),
            created_by_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            created_physical_ms: 1_700_000_000_010,
            accepted_event_id: None,
            accepted_physical_ms: None,
            resolved_event_id: None,
            resolved_by_device_id: None,
            resolved_by_display_name: None,
            resolved_by_avatar_id: String::new(),
            resolved_physical_ms: None,
        }],
        join_requests: vec![WorkspaceJoinRequestSnapshot {
            request_id: "req_test".to_owned(),
            requester_device_id: "dev_requester".to_owned(),
            requester_display_name: Some("Rina".to_owned()),
            requester_avatar_id: "relay-v1:g01:p01:c01".to_owned(),
            display_name: "Rina".to_owned(),
            note: "Design team".to_owned(),
            source_type: "workspace_card".to_owned(),
            source_invite_id: String::new(),
            source_display_name: "Mira".to_owned(),
            source_approval_policy: String::new(),
            response_peer_endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            status: "waiting".to_owned(),
            requested_event_id: "evt_request".to_owned(),
            requested_by_device_id: "dev_test".to_owned(),
            requested_by_display_name: Some("Mira".to_owned()),
            requested_by_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            requested_physical_ms: 1_700_000_000_015,
            resolved_event_id: None,
            resolved_by_device_id: None,
            resolved_by_display_name: None,
            resolved_by_avatar_id: String::new(),
            resolved_physical_ms: None,
        }],
        key_packages: vec![DeviceKeyPackageSnapshot {
            device_id: "dev_test".to_owned(),
            key_package_id: "dkp_test".to_owned(),
            protocol: "openmls/key-package".to_owned(),
            byte_len: 42,
            published_event_id: "evt_key_package".to_owned(),
            physical_ms: 1_700_000_000_025,
        }],
        peer_endpoints: vec![PeerEndpointSnapshot {
            device_id: "dev_test".to_owned(),
            display_name: Some("Mira".to_owned()),
            avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            endpoint_id: "desktop".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7777".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: Some(1_700_000_600_000),
            replica_storage_class: Some("full_history".to_owned()),
            replica_retention_hint: Some("best-effort".to_owned()),
            published_event_id: "evt_peer_endpoint".to_owned(),
            physical_ms: 1_700_000_000_050,
        }],
        channel_count: 1,
        profile_count: 1,
        person_profile_count: 1,
        person_device_link_count: 1,
        member_count: 1,
        invite_count: 1,
        join_request_count: 1,
        key_package_count: 1,
        peer_endpoint_count: 1,
        timeline_channel_id: None,
        timeline_window: TimelineWindowSnapshot {
            start_index: 0,
            item_count: 1,
            total_count: 1,
            has_more_before: false,
            has_more_after: false,
        },
        timeline: vec![TimelineItem {
            kind: TimelineItemKind::EncryptedMessage,
            event_id: "evt_test".to_owned(),
            edit_event_id: None,
            message_id: Some("msg_test".to_owned()),
            reply_to_message_id: None,
            reply_preview: None,
            thread_reply_count: 0,
            thread_latest_reply: None,
            thread_reply_previews: Vec::new(),
            channel_id: Some("chn_general".to_owned()),
            author_device_id: Some("dev_test".to_owned()),
            author_display_name: Some("Mira".to_owned()),
            author_avatar_id: "relay-v1:g00:p00:c00".to_owned(),
            physical_ms: Some(1_700_000_000_000),
            body: "Encrypted message".to_owned(),
            attachment_count: 0,
            attachments: Vec::new(),
            reaction_count: 0,
            reactions: BTreeMap::new(),
            my_reactions: Vec::new(),
            encrypted: true,
            deleted: false,
            missing_parent_ids: Vec::new(),
            grouped_with_previous: true,
            day_boundary: false,
            body_decrypted: false,
            can_edit: true,
            can_delete: true,
        }],
        gap_count: 1,
        gaps: vec![MissingHistorySnapshot {
            event_id: "evt_gap".to_owned(),
            missing_parent_ids: vec!["evt_parent".to_owned()],
        }],
        invalid_signature_count: 1,
        invalid_signatures: vec![InvalidSignatureSnapshot {
            event_id: "evt_bad_sig".to_owned(),
            channel_id: Some("chn_general".to_owned()),
            author_device_id: "dev_test".to_owned(),
            physical_ms: 1_700_000_000_100,
            reason: "invalid signature".to_owned(),
        }],
    };

    let value = serde_json::to_value(snapshot).unwrap();

    assert_eq!(value["workspaceId"], "wrk_test");
    assert_eq!(value["accessPolicy"], "invite_only");
    assert_eq!(value["channelCount"], 1);
    assert_eq!(value["profileCount"], 1);
    assert_eq!(value["personProfileCount"], 1);
    assert_eq!(value["personDeviceLinkCount"], 1);
    assert_eq!(value["memberCount"], 1);
    assert_eq!(value["inviteCount"], 1);
    assert_eq!(value["joinRequestCount"], 1);
    assert_eq!(value["keyPackageCount"], 1);
    assert_eq!(value["peerEndpointCount"], 1);
    assert_eq!(value["channels"][0]["channelId"], "chn_general");
    assert_eq!(
        value["channels"][0]["topic"],
        "Workspace updates and daily coordination"
    );
    assert_eq!(value["channels"][0]["isPrivate"], false);
    assert_eq!(value["channels"][0]["memberCount"], 1);
    assert_eq!(value["personProfiles"][0]["personId"], "person_mira");
    assert_eq!(value["personProfiles"][0]["displayName"], "Mira Chen");
    assert_eq!(
        value["personProfiles"][0]["avatarId"],
        "relay-v1:g00:p00:c00"
    );
    assert_eq!(value["personDeviceLinks"][0]["personId"], "person_mira");
    assert_eq!(
        value["personDeviceLinks"][0]["personDisplayName"],
        "Mira Chen"
    );
    assert_eq!(value["personDeviceLinks"][0]["deviceId"], "dev_test");
    assert_eq!(value["personDeviceLinks"][0]["deviceDisplayName"], "Mira");
    assert_eq!(value["joinRequests"][0]["requestId"], "req_test");
    assert_eq!(value["joinRequests"][0]["requesterDisplayName"], "Rina");
    assert_eq!(value["joinRequests"][0]["requestedByDisplayName"], "Mira");
    assert_eq!(value["joinRequests"][0]["sourceType"], "workspace_card");
    assert_eq!(value["joinRequests"][0]["sourceDisplayName"], "Mira");
    assert_eq!(value["joinRequests"][0]["status"], "waiting");
    assert_eq!(
        value["channels"][0]["memberDeviceIds"],
        serde_json::Value::Array(Vec::new())
    );
    assert_eq!(value["channels"][0]["unreadCount"], 3);
    assert_eq!(
        value["channels"][0]["accessHistory"][0]["eventId"],
        "evt_access"
    );
    assert_eq!(value["channels"][0]["accessHistory"][0]["kind"], "added");
    assert_eq!(
        value["channels"][0]["accessHistory"][0]["actorDisplayName"],
        "Mira"
    );
    assert_eq!(
        value["channels"][0]["accessHistory"][0]["targetDisplayName"],
        "Rina"
    );
    assert_eq!(
        value["channels"][0]["accessHistory"][0]["physicalMs"],
        1_700_000_000_030_i64
    );
    assert_eq!(value["timeline"][0]["eventId"], "evt_test");
    assert_eq!(value["timeline"][0]["messageId"], "msg_test");
    assert_eq!(value["timeline"][0]["threadReplyCount"], 0);
    assert_eq!(
        value["timeline"][0]["threadLatestReply"],
        serde_json::Value::Null
    );
    assert_eq!(
        value["timeline"][0]["threadReplyPreviews"],
        serde_json::json!([])
    );
    assert_eq!(value["timeline"][0]["authorDeviceId"], "dev_test");
    assert_eq!(value["timeline"][0]["authorDisplayName"], "Mira");
    assert_eq!(
        value["timeline"][0]["authorAvatarId"],
        "relay-v1:g00:p00:c00"
    );
    assert_eq!(value["timeline"][0]["canEdit"], true);
    assert_eq!(value["timeline"][0]["canDelete"], true);
    assert_eq!(value["timeline"][0]["physicalMs"], 1_700_000_000_000_i64);
    assert_eq!(value["timeline"][0]["groupedWithPrevious"], true);
    assert_eq!(value["timeline"][0]["dayBoundary"], false);
    assert_eq!(value["profiles"][0]["deviceId"], "dev_test");
    assert_eq!(value["profiles"][0]["displayName"], "Mira");
    assert_eq!(value["profiles"][0]["avatarId"], "relay-v1:g00:p00:c00");
    assert_eq!(value["profiles"][0]["updatedEventId"], "evt_device_profile");
    assert_eq!(value["members"][0]["deviceId"], "dev_test");
    assert_eq!(value["members"][0]["role"], "owner");
    assert_eq!(value["members"][0]["displayName"], "Mira");
    assert_eq!(value["members"][0]["avatarId"], "relay-v1:g00:p00:c00");
    assert_eq!(value["members"][0]["profileEventId"], "evt_profile");
    assert_eq!(value["members"][0]["membershipEventId"], "evt_workspace");
    assert_eq!(value["invites"][0]["inviteId"], "inv_test");
    assert_eq!(value["invites"][0]["inviteeDeviceId"], "dev_invitee");
    assert_eq!(value["invites"][0]["inviteeDisplayName"], "Rina");
    assert_eq!(value["invites"][0]["displayName"], "Rina");
    assert_eq!(value["invites"][0]["inviteLabel"], "");
    assert_eq!(value["invites"][0]["role"], "member");
    assert_eq!(value["invites"][0]["requestId"], "req_test");
    assert_eq!(value["invites"][0]["expiresAt"], "2026-07-14T12:00:00Z");
    assert_eq!(value["invites"][0]["approvalPolicy"], "invite_file");
    assert_eq!(value["invites"][0]["syncExpectation"], "endpoint_bootstrap");
    assert_eq!(value["invites"][0]["maxClaims"], 1);
    assert_eq!(value["invites"][0]["claimCount"], 0);
    assert_eq!(value["invites"][0]["remainingClaims"], 1);
    assert_eq!(value["invites"][0]["status"], "invited");
    assert_eq!(value["invites"][0]["createdEventId"], "evt_invite");
    assert_eq!(value["invites"][0]["createdByDisplayName"], "Mira");
    assert_eq!(value["keyPackages"][0]["deviceId"], "dev_test");
    assert_eq!(value["keyPackages"][0]["keyPackageId"], "dkp_test");
    assert_eq!(value["keyPackages"][0]["protocol"], "openmls/key-package");
    assert_eq!(value["keyPackages"][0]["byteLen"], 42);
    assert_eq!(
        value["keyPackages"][0]["publishedEventId"],
        "evt_key_package"
    );
    assert_eq!(value["keyPackages"][0]["physicalMs"], 1_700_000_000_025_i64);
    assert_eq!(value["peerEndpoints"][0]["deviceId"], "dev_test");
    assert_eq!(value["peerEndpoints"][0]["displayName"], "Mira");
    assert_eq!(value["peerEndpoints"][0]["endpointId"], "desktop");
    assert_eq!(
        value["peerEndpoints"][0]["endpoint"],
        "direct+tcp://127.0.0.1:7777"
    );
    assert_eq!(value["peerEndpoints"][0]["transport"], "direct-tcp");
    assert_eq!(value["peerEndpoints"][0]["isBackupPeer"], true);
    assert_eq!(
        value["peerEndpoints"][0]["expiresAtMs"],
        1_700_000_600_000_i64
    );
    assert_eq!(
        value["peerEndpoints"][0]["publishedEventId"],
        "evt_peer_endpoint"
    );
    assert_eq!(
        value["peerEndpoints"][0]["physicalMs"],
        1_700_000_000_050_i64
    );
    assert_eq!(value["timelineWindow"]["startIndex"], 0);
    assert_eq!(value["timelineWindow"]["itemCount"], 1);
    assert_eq!(value["timelineWindow"]["totalCount"], 1);
    assert_eq!(value["timelineWindow"]["hasMoreBefore"], false);
    assert_eq!(value["timelineWindow"]["hasMoreAfter"], false);
    assert_eq!(value["timeline"][0]["attachments"], serde_json::json!([]));
    assert_eq!(value["timeline"][0]["reactionCount"], 0);
    assert_eq!(value["timeline"][0]["reactions"], serde_json::json!({}));
    assert_eq!(value["timeline"][0]["myReactions"], serde_json::json!([]));
    assert_eq!(
        value["timeline"][0]["missingParentIds"],
        serde_json::json!([])
    );
    assert_eq!(value["gapCount"], 1);
    assert_eq!(value["gaps"][0]["missingParentIds"][0], "evt_parent");
    assert_eq!(value["invalidSignatureCount"], 1);
    assert_eq!(
        value["invalidSignatures"][0]["physicalMs"],
        1_700_000_000_100_i64
    );
    assert_eq!(value["invalidSignatures"][0]["eventId"], "evt_bad_sig");
    assert_eq!(value["invalidSignatures"][0]["channelId"], "chn_general");
    assert!(value.get("workspace_id").is_none());
}

#[test]
fn snapshot_reports_missing_history_as_timeline_gap() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let missing_parent_id = EventId("evt_missing".to_owned());
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        test_device("dev_test"),
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    );
    message.parents = vec![missing_parent_id.clone()];
    let message = signed(message);

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, std::slice::from_ref(&message)).unwrap();

    assert!(snapshot.channels.is_empty());
    assert_eq!(snapshot.gaps.len(), 1);
    assert_eq!(snapshot.gaps[0].event_id, message.event_id.0);
    assert_eq!(
        snapshot.gaps[0].missing_parent_ids,
        vec![missing_parent_id.0]
    );
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::MissingHistoryGap
    );
}

#[test]
fn snapshot_reports_unauthorized_ready_event_as_gap_without_rendering_message() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = test_device("dev_owner");
    let outsider = test_device("dev_outsider");
    let message_id = MessageId::new();
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        outsider,
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, channel, message]).unwrap();

    assert_eq!(snapshot.timeline.len(), 1);
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::MissingHistoryGap
    );
    assert_eq!(
        snapshot.timeline[0].body,
        "Chaft needs earlier access history before this can be shown."
    );
    assert!(snapshot.timeline[0].missing_parent_ids.is_empty());
}

#[test]
fn snapshot_reports_invalid_signature_without_rendering_forged_message() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let identity = DeviceIdentity::generate();
    let owner = register_identity(&identity);
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));
    forged.signature[0] ^= 1;
    let forged_event_id = forged.event_id.0.clone();

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, channel, forged]).unwrap();

    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, forged_event_id);
    assert_eq!(
        snapshot.invalid_signatures[0].channel_id,
        Some(channel_id.0)
    );
    assert_eq!(snapshot.invalid_signatures[0].author_device_id, owner.0);
    assert_eq!(snapshot.timeline.len(), 1);
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::InvalidSignature
    );
    assert_eq!(
        snapshot.timeline[0].body,
        "Chaft could not verify this message. Ask an admin before trusting it."
    );
    assert!(snapshot.timeline[0].attachments.is_empty());
}

#[test]
fn snapshot_groups_same_author_rows_within_five_minutes() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let author = test_device("dev_author");
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &author);
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "first",
        1_700_000_000_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "second",
        1_700_000_000_000 + MAX_GROUPED_TIMELINE_ROW_GAP_MS,
    ));

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert!(!snapshot.timeline[0].grouped_with_previous);
    assert!(snapshot.timeline[0].day_boundary);
    assert!(snapshot.timeline[1].grouped_with_previous);
    assert!(!snapshot.timeline[1].day_boundary);
}

#[test]
fn snapshot_breaks_row_grouping_on_author_change() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = test_device("dev_owner");
    let other = test_device("dev_other");
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &owner);
    events.push(signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberInvited {
            invitee_device_id: other.clone(),
            role: WorkspaceRole::Member,
        },
    )));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "owner message",
        1_700_000_000_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &other,
        "other message",
        1_700_000_001_000,
    ));

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert!(!snapshot.timeline[1].grouped_with_previous);
    assert!(!snapshot.timeline[1].day_boundary);
}

#[test]
fn snapshot_breaks_row_grouping_after_five_minute_gap() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let author = test_device("dev_author");
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &author);
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "first",
        1_700_000_000_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "too late",
        1_700_000_000_000 + MAX_GROUPED_TIMELINE_ROW_GAP_MS + 1,
    ));

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert!(!snapshot.timeline[1].grouped_with_previous);
    assert!(!snapshot.timeline[1].day_boundary);
}

#[test]
fn snapshot_marks_day_boundary_on_utc_day_change() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let author = test_device("dev_author");
    let utc_midnight_ms = 19_676 * MS_PER_UTC_DAY;
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &author);
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "yesterday first",
        utc_midnight_ms - 120_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "yesterday second",
        utc_midnight_ms - 60_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "today",
        utc_midnight_ms + 60_000,
    ));

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 3);
    assert!(snapshot.timeline[0].day_boundary);
    assert!(!snapshot.timeline[1].day_boundary);
    assert!(snapshot.timeline[1].grouped_with_previous);
    assert!(snapshot.timeline[2].day_boundary);
    assert!(!snapshot.timeline[2].grouped_with_previous);
}

#[test]
fn snapshot_never_groups_gap_or_invalid_signature_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let identity = DeviceIdentity::generate();
    let owner = register_identity(&identity);
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &owner);
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "first",
        1_700_000_000_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "second",
        1_700_000_001_000,
    ));
    let mut forged = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged".to_owned(),
            attachments: Vec::new(),
        },
    );
    forged.timestamp = HybridTimestamp {
        physical_ms: 1_700_000_002_000,
        logical: 0,
    };
    let mut forged = identity.sign_event(forged);
    forged.signature[0] ^= 1;
    let mut gap = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "gap".to_owned(),
            attachments: Vec::new(),
        },
    );
    gap.timestamp = HybridTimestamp {
        physical_ms: 1_700_000_003_000,
        logical: 0,
    };
    gap.parents = vec![EventId("evt_missing_parent".to_owned())];
    events.push(signed(gap));
    events.push(forged);

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 4);
    assert!(snapshot.timeline[1].grouped_with_previous);
    assert_eq!(
        snapshot.timeline[2].kind,
        TimelineItemKind::MissingHistoryGap
    );
    assert!(!snapshot.timeline[2].grouped_with_previous);
    assert!(!snapshot.timeline[2].day_boundary);
    assert_eq!(
        snapshot.timeline[3].kind,
        TimelineItemKind::InvalidSignature
    );
    assert!(!snapshot.timeline[3].grouped_with_previous);
    assert!(!snapshot.timeline[3].day_boundary);
}

#[test]
fn snapshot_breaks_row_grouping_across_deleted_message_tombstones() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let author = test_device("dev_author");
    let deleted_message_id = MessageId::new();
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &author);
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "first",
        1_700_000_000_000,
    ));
    let mut tombstone = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        author.clone(),
        EventBody::MessageCreated {
            message_id: deleted_message_id.clone(),
            markdown: "soon deleted".to_owned(),
            attachments: Vec::new(),
        },
    );
    tombstone.timestamp = HybridTimestamp {
        physical_ms: 1_700_000_001_000,
        logical: 0,
    };
    events.push(signed(tombstone));
    events.push(signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        author.clone(),
        EventBody::MessageDeleted {
            message_id: deleted_message_id,
        },
    )));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &author,
        "after tombstone",
        1_700_000_002_000,
    ));

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.timeline.len(), 3);
    assert!(!snapshot.timeline[0].grouped_with_previous);
    assert!(snapshot.timeline[1].deleted);
    assert!(!snapshot.timeline[1].grouped_with_previous);
    assert!(!snapshot.timeline[2].grouped_with_previous);
    assert!(!snapshot.timeline[2].day_boundary);
}

#[test]
fn snapshot_window_pages_group_against_row_before_window() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let author = test_device("dev_author");
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &author);
    for index in 0..4 {
        events.push(timestamped_message(
            &workspace_id,
            &channel_id,
            &author,
            &format!("message {index}"),
            1_700_000_000_000 + i64::from(index) * 1_000,
        ));
    }

    let first_page = WorkspaceSnapshot::from_events_with_options(
        workspace_id.clone(),
        &events,
        &WorkspaceSnapshotOptions::window(0, 2),
    )
    .unwrap();
    let later_page = WorkspaceSnapshot::from_events_with_options(
        workspace_id.clone(),
        &events,
        &WorkspaceSnapshotOptions::window(2, 2),
    )
    .unwrap();
    let latest_page = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &events,
        &WorkspaceSnapshotOptions::latest(2),
    )
    .unwrap();

    assert_eq!(first_page.timeline.len(), 2);
    assert!(!first_page.timeline[0].grouped_with_previous);
    assert!(first_page.timeline[0].day_boundary);
    assert_eq!(later_page.timeline.len(), 2);
    assert!(later_page.timeline[0].grouped_with_previous);
    assert!(!later_page.timeline[0].day_boundary);
    assert!(later_page.timeline[1].grouped_with_previous);
    assert_eq!(latest_page.timeline.len(), 2);
    assert!(latest_page.timeline[0].grouped_with_previous);
    assert!(!latest_page.timeline[0].day_boundary);
}

#[test]
fn access_history_excludes_unapplied_gaps_and_invalid_signature_events() {
    let workspace_id = WorkspaceId("wrk_vm01_access_history".to_owned());
    let private_channel_id = ChannelId("chn_priv_vm01".to_owned());
    let public_channel_id = ChannelId("chn_pub_vm01".to_owned());
    let owner_identity = DeviceIdentity::generate();
    let owner = register_identity(&owner_identity);
    let mallory_identity = DeviceIdentity::generate();
    let mallory = register_identity(&mallory_identity);

    let workspace = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "VM01".to_owned(),
            },
        ),
        1_000,
    );
    let invite_mallory = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::MemberInvited {
                invitee_device_id: mallory.clone(),
                role: WorkspaceRole::Member,
            },
        ),
        1_050,
    );
    let public_channel = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: public_channel_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        ),
        1_075,
    );
    let private_channel = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: private_channel_id.clone(),
                name: "secret".to_owned(),
                is_private: true,
            },
        ),
        1_100,
    );

    // Same physical_ms, distinct logical counters to verify logical tie-breaking.
    let mut key_epoch_0 = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel {
                channel_id: private_channel_id.clone(),
            },
            epoch: 1,
            key_id: "k1".to_owned(),
            previous_key_id: None,
            algorithm: "xchacha20poly1305".to_owned(),
        },
    );
    key_epoch_0.timestamp = HybridTimestamp {
        physical_ms: 1_200,
        logical: 1,
    };
    let key_epoch_0 = signed(key_epoch_0);

    let mut key_epoch_1 = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel {
                channel_id: private_channel_id.clone(),
            },
            epoch: 2,
            key_id: "k2".to_owned(),
            previous_key_id: Some("k1".to_owned()),
            algorithm: "xchacha20poly1305".to_owned(),
        },
    );
    key_epoch_1.timestamp = HybridTimestamp {
        physical_ms: 1_200,
        logical: 2,
    };
    let key_epoch_1 = signed(key_epoch_1);

    // Unapplied gap access event (missing parent) must NEVER appear in access_history.
    let mut gap_grant = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: mallory.clone(),
        },
    );
    gap_grant.parents = vec![EventId("evt_missing_parent".to_owned())];
    gap_grant.timestamp = HybridTimestamp {
        physical_ms: 1_300,
        logical: 0,
    };
    let gap_grant = signed(gap_grant);

    // Forged invalid-signature access event must NEVER appear in access_history.
    let mut forged_grant = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        owner,
        EventBody::ChannelMemberAdded {
            channel_id: private_channel_id.clone(),
            member_device_id: mallory,
        },
    );
    forged_grant.timestamp = HybridTimestamp {
        physical_ms: 1_400,
        logical: 0,
    };
    let mut forged_grant = owner_identity.sign_event(forged_grant);
    forged_grant.signature[0] ^= 0xff;

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[
            workspace,
            invite_mallory,
            public_channel,
            private_channel,
            key_epoch_0.clone(),
            key_epoch_1.clone(),
            gap_grant.clone(),
            forged_grant.clone(),
        ],
    )
    .unwrap();

    let priv_snap = snapshot
        .channels
        .iter()
        .find(|ch| ch.channel_id == private_channel_id.0)
        .unwrap();
    let pub_snap = snapshot
        .channels
        .iter()
        .find(|ch| ch.channel_id == public_channel_id.0)
        .unwrap();

    assert!(pub_snap.access_history.is_empty());
    let history_ids = priv_snap
        .access_history
        .iter()
        .map(|row| row.event_id.as_str())
        .collect::<Vec<_>>();
    assert!(!history_ids.contains(&gap_grant.event_id.0.as_str()));
    assert!(!history_ids.contains(&forged_grant.event_id.0.as_str()));
    // Highest logical (2) comes before logical (1) when physical_ms ties at 1_200.
    assert_eq!(history_ids[0], key_epoch_1.event_id.0);
    assert_eq!(history_ids[1], key_epoch_0.event_id.0);
}

#[test]
fn from_state_report_filters_invalid_signatures_from_applied_events() {
    let workspace_id = WorkspaceId("wrk_vm01_raw_report".to_owned());
    let channel_id = ChannelId("chn_priv_raw".to_owned());
    let owner_identity = DeviceIdentity::generate();
    let owner = register_identity(&owner_identity);

    let workspace = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::WorkspaceCreated {
                name: "Raw Report".to_owned(),
            },
        ),
        1_000,
    );
    let channel = timestamped_event(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: "secret".to_owned(),
                is_private: true,
            },
        ),
        1_100,
    );
    let valid_msg = timestamped_message(&workspace_id, &channel_id, &owner, "legitimate", 1_200);
    let mut forged_msg = owner_identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged applied".to_owned(),
            attachments: Vec::new(),
        },
    ));
    forged_msg.signature[0] ^= 0xff;

    // Even if a caller passes raw events AND a permissive state/report that included forged_msg:
    let raw_events = vec![workspace, channel, valid_msg.clone(), forged_msg.clone()];
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(&raw_events).unwrap();

    let snapshot = WorkspaceSnapshot::from_state_report_for_device_and_body_overrides(
        workspace_id,
        &state,
        &report,
        &raw_events,
        &owner,
        &HashMap::new(),
    );

    assert_eq!(snapshot.invalid_signature_count, 1);
    assert_eq!(
        snapshot.invalid_signatures[0].event_id,
        forged_msg.event_id.0
    );
    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].kind, TimelineItemKind::Message);
    assert_eq!(snapshot.timeline[0].body, "legitimate");
    assert_eq!(
        snapshot.timeline[1].kind,
        TimelineItemKind::InvalidSignature
    );
    assert_eq!(snapshot.timeline[1].event_id, forged_msg.event_id.0);
}

#[test]
fn timeline_window_pagination_matches_full_slice_across_gaps_and_day_boundaries() {
    let workspace_id = WorkspaceId("wrk_vm02_pagination".to_owned());
    let channel_id = ChannelId("chn_vm02".to_owned());
    let owner_identity = DeviceIdentity::generate();
    let owner = register_identity(&owner_identity);
    let day_1 = 19_700 * MS_PER_UTC_DAY;
    let day_2 = day_1 + MS_PER_UTC_DAY;

    let mut events = workspace_with_channel(&workspace_id, &channel_id, &owner);
    // Day 1 messages
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "day1 a",
        day_1 + 10_000,
    ));
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "day1 b",
        day_1 + 20_000,
    ));
    // Day 2 message
    events.push(timestamped_message(
        &workspace_id,
        &channel_id,
        &owner,
        "day2 c",
        day_2 + 10_000,
    ));
    // Gap row (always ordered after applied messages, physical_ms = None)
    let mut gap = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "gap".to_owned(),
            attachments: Vec::new(),
        },
    );
    gap.parents = vec![EventId("evt_missing".to_owned())];
    gap.timestamp = HybridTimestamp {
        physical_ms: day_1 + 30_000,
        logical: 0,
    };
    events.push(signed(gap));
    // Invalid signature on Day 2 (ordered after gap!)
    let mut forged = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged".to_owned(),
            attachments: Vec::new(),
        },
    );
    forged.timestamp = HybridTimestamp {
        physical_ms: day_2 + 20_000,
        logical: 0,
    };
    let mut forged = owner_identity.sign_event(forged);
    forged.signature[0] ^= 0xff;
    events.push(forged);

    let full = WorkspaceSnapshot::from_events(workspace_id.clone(), &events).unwrap();
    let total = full.timeline.len();
    assert_eq!(total, 5);
    assert_eq!(full.timeline[3].kind, TimelineItemKind::MissingHistoryGap);
    assert!(!full.timeline[3].day_boundary);
    assert_eq!(full.timeline[4].kind, TimelineItemKind::InvalidSignature);
    // Day 2 was already reached at index 2 ("day2 c"), so index 4 (same day 2 after gap) has day_boundary == false!
    assert!(!full.timeline[4].day_boundary);

    for start in 0..=total {
        for limit in 0..=total {
            let page = WorkspaceSnapshot::from_events_with_options(
                workspace_id.clone(),
                &events,
                &WorkspaceSnapshotOptions::window(start, limit),
            )
            .unwrap();
            let end = (start + limit).min(total);
            assert_eq!(
                page.timeline,
                full.timeline[start..end],
                "window({start}, {limit}) diverged from full.timeline[{start}..{end}]"
            );
        }
    }

    for limit in 0..=total {
        let latest = WorkspaceSnapshot::from_events_with_options(
            workspace_id.clone(),
            &events,
            &WorkspaceSnapshotOptions::latest(limit),
        )
        .unwrap();
        let start = total.saturating_sub(limit);
        assert_eq!(
            latest.timeline,
            full.timeline[start..],
            "latest({limit}) diverged from full.timeline[{start}..]"
        );
    }

    // Leading gap only timeline never sets day_boundary = true.
    let ws2 = WorkspaceId("wrk_vm02_leading_gap".to_owned());
    let ch2 = ChannelId("chn_vm02_gap".to_owned());
    let owner2 = test_device("owner_gap_only");
    let mut gap_only_events = workspace_with_channel(&ws2, &ch2, &owner2);
    let mut lead_gap = SignableEvent::new(
        ws2.clone(),
        Some(ch2),
        owner2,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "gap".to_owned(),
            attachments: Vec::new(),
        },
    );
    lead_gap.parents = vec![EventId("evt_missing_lead".to_owned())];
    gap_only_events.push(signed(lead_gap));
    let gap_snap = WorkspaceSnapshot::from_events(ws2, &gap_only_events).unwrap();
    assert_eq!(gap_snap.timeline.len(), 1);
    assert_eq!(
        gap_snap.timeline[0].kind,
        TimelineItemKind::MissingHistoryGap
    );
    assert!(!gap_snap.timeline[0].day_boundary);
}

#[test]
fn reader_snapshot_hides_private_channel_gaps_and_invalid_signatures() {
    let workspace_id = WorkspaceId("wrk_vm03_non_interference".to_owned());
    let public_ch = ChannelId("chn_pub_vm03".to_owned());
    let private_ch = ChannelId("chn_priv_vm03".to_owned());
    let alice_identity = DeviceIdentity::generate();
    let alice = register_identity(&alice_identity);
    let bob = test_device("bob_vm03");

    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::WorkspaceCreated {
            name: "VM03".to_owned(),
        },
    ));
    let invite_bob = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::MemberInvited {
            invitee_device_id: bob.clone(),
            role: WorkspaceRole::Member,
        },
    ));
    let pub_create = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: public_ch.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let priv_create = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: private_ch.clone(),
            name: "secret".to_owned(),
            is_private: true,
        },
    ));
    let pub_msg = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(public_ch.clone()),
        alice.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "hello public".to_owned(),
            attachments: Vec::new(),
        },
    ));

    // Private gap via outer channel_id
    let mut priv_outer_gap = SignableEvent::new(
        workspace_id.clone(),
        Some(private_ch.clone()),
        alice.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "secret gap".to_owned(),
            attachments: Vec::new(),
        },
    );
    priv_outer_gap.parents = vec![EventId("evt_missing_priv_outer".to_owned())];
    let priv_outer_gap = signed(priv_outer_gap);

    // Private gap via body-only channel_id (outer channel_id = None!)
    let mut priv_body_gap = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_ch.clone(),
            member_device_id: bob.clone(),
        },
    );
    priv_body_gap.parents = vec![EventId("evt_missing_priv_body".to_owned())];
    let priv_body_gap = signed(priv_body_gap);

    // Private invalid signature with spoofed public outer channel_id and private body channel_id!
    let mut priv_spoofed_inv = alice_identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(public_ch.clone()),
        alice.clone(),
        EventBody::ChannelMemberAdded {
            channel_id: private_ch.clone(),
            member_device_id: bob.clone(),
        },
    ));
    priv_spoofed_inv.signature[0] ^= 0xff;

    // Public gap & public invalid signature
    let mut pub_gap = SignableEvent::new(
        workspace_id.clone(),
        Some(public_ch.clone()),
        alice.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "public gap".to_owned(),
            attachments: Vec::new(),
        },
    );
    pub_gap.parents = vec![EventId("evt_missing_pub".to_owned())];
    let pub_gap = signed(pub_gap);

    let mut pub_inv = alice_identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(public_ch.clone()),
        alice.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "public invalid".to_owned(),
            attachments: Vec::new(),
        },
    ));
    pub_inv.signature[0] ^= 0xff;

    // Workspace-global gap & invalid signature (no channel ID)
    let mut global_gap = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Alice".to_owned(),
            avatar_id: String::new(),
        },
    );
    global_gap.parents = vec![EventId("evt_missing_global".to_owned())];
    let global_gap = signed(global_gap);

    let mut global_inv = alice_identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged".to_owned(),
            avatar_id: String::new(),
        },
    ));
    global_inv.signature[0] ^= 0xff;

    let events = vec![
        workspace,
        invite_bob,
        pub_create,
        priv_create,
        pub_msg,
        priv_outer_gap,
        priv_body_gap,
        priv_spoofed_inv,
        pub_gap.clone(),
        pub_inv.clone(),
        global_gap,
        global_inv,
    ];

    let bob_snap =
        WorkspaceSnapshot::from_events_for_device(workspace_id.clone(), &events, &bob).unwrap();
    assert_eq!(bob_snap.channels.len(), 1);
    assert_eq!(bob_snap.channels[0].channel_id, public_ch.0);
    // Bob sees ONLY public + global gaps/invalid_sigs, NEVER private ones.
    assert_eq!(bob_snap.gap_count, 2);
    assert_eq!(bob_snap.invalid_signature_count, 2);

    // Channel-filtered timeline for #general shows ONLY public items (no global gap/inv, no private).
    let bob_pub_timeline = WorkspaceSnapshot::from_events_for_device_with_options(
        workspace_id.clone(),
        &events,
        &bob,
        &WorkspaceSnapshotOptions::latest_for_channel(public_ch, 50),
    )
    .unwrap();
    assert_eq!(bob_pub_timeline.timeline.len(), 3);
    assert_eq!(bob_pub_timeline.timeline[0].body, "hello public");
    assert_eq!(bob_pub_timeline.timeline[1].event_id, pub_gap.event_id.0);
    assert_eq!(bob_pub_timeline.timeline[2].event_id, pub_inv.event_id.0);

    // Alice (member of private_ch) sees all 4 gaps and 3 invalid signatures.
    let alice_snap =
        WorkspaceSnapshot::from_events_for_device(workspace_id, &events, &alice).unwrap();
    assert_eq!(alice_snap.gap_count, 4);
    assert_eq!(alice_snap.invalid_signature_count, 3);
}

#[test]
fn empty_author_public_key_is_rejected_as_invalid_signature() {
    let workspace_id = WorkspaceId("wrk_vm03_empty_pubkey".to_owned());
    let channel_id = ChannelId("chn_vm03_empty_pubkey".to_owned());
    let owner = test_device("owner_empty_pubkey");
    let mut events = workspace_with_channel(&workspace_id, &channel_id, &owner);
    let unsigned_like = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id),
            owner,
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "empty pubkey".to_owned(),
                attachments: Vec::new(),
            },
        ),
        vec![1, 2, 3],
    );
    let bad_id = unsigned_like.event_id.clone();
    events.push(unsigned_like);

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    assert_eq!(snapshot.invalid_signature_count, 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, bad_id.0);
    assert_eq!(snapshot.timeline.len(), 1);
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::InvalidSignature
    );
}
