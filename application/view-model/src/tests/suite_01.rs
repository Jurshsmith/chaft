use super::*;

#[test]
fn snapshot_contains_channels_and_encrypted_timeline_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));
    let message_physical_ms = message.event.timestamp.physical_ms;

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, channel, message]).unwrap();

    assert_eq!(snapshot.name, "Chaft Labs");
    assert_eq!(snapshot.channels[0].name, "general");
    let latest_activity = snapshot.channels[0].latest_activity.as_ref().unwrap();
    assert_eq!(latest_activity.event_id, snapshot.timeline[0].event_id);
    assert_eq!(latest_activity.message_id, snapshot.timeline[0].message_id);
    assert_eq!(latest_activity.preview, "Encrypted message");
    assert_eq!(snapshot.timeline.len(), 1);
    assert_eq!(snapshot.timeline[0].physical_ms, Some(message_physical_ms));
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::EncryptedMessage
    );
    assert_eq!(snapshot.timeline[0].body, "Encrypted message");
    assert!(snapshot.timeline[0].encrypted);
    assert!(snapshot.gaps.is_empty());
}

#[test]
fn snapshot_includes_reply_context_on_timeline_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let parent_message_id = MessageId::new();
    let reply_message_id = MessageId::new();
    let device_id = DeviceId("dev_mira".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: "relay-v1:g02:p03:c04".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let parent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: parent_message_id.clone(),
            markdown: "parent message with enough context".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let reply = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageReplyCreated {
            message_id: reply_message_id.clone(),
            reply_to_message_id: parent_message_id.clone(),
            markdown: "reply body".to_owned(),
            attachments: Vec::new(),
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, profile, channel, parent, reply])
            .unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].thread_reply_count, 1);
    let latest_thread_reply = snapshot.timeline[0].thread_latest_reply.as_ref().unwrap();
    assert_eq!(latest_thread_reply.message_id, reply_message_id.0);
    assert_eq!(
        latest_thread_reply.author_display_name.as_deref(),
        Some("Mira")
    );
    assert_eq!(latest_thread_reply.author_avatar_id, "relay-v1:g02:p03:c04");
    assert_eq!(latest_thread_reply.body, "reply body");
    assert_eq!(snapshot.timeline[0].thread_reply_previews.len(), 1);
    assert_eq!(
        snapshot.timeline[0].thread_reply_previews[0].message_id,
        reply_message_id.0
    );
    assert_eq!(
        snapshot.timeline[1].reply_to_message_id.as_deref(),
        Some(parent_message_id.0.as_str())
    );
    let reply_preview = snapshot.timeline[1].reply_preview.as_ref().unwrap();
    assert_eq!(reply_preview.message_id, parent_message_id.0);
    assert_eq!(reply_preview.author_display_name.as_deref(), Some("Mira"));
    assert_eq!(reply_preview.author_avatar_id, "relay-v1:g02:p03:c04");
    assert_eq!(reply_preview.body, "parent message with enough context");
    assert!(!reply_preview.deleted);
}

#[test]
fn snapshot_bounds_thread_reply_previews_to_latest_rows() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let parent_message_id = MessageId::new();
    let device_id = DeviceId("dev_mira".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let parent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: parent_message_id.clone(),
            markdown: "parent".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let mut events = vec![workspace, profile, channel, parent];
    let mut reply_message_ids = Vec::new();
    for index in 0..6 {
        let reply_message_id = MessageId::new();
        let mut reply = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageReplyCreated {
                message_id: reply_message_id.clone(),
                reply_to_message_id: parent_message_id.clone(),
                markdown: format!("reply {index}"),
                attachments: Vec::new(),
            },
        );
        reply.timestamp = HybridTimestamp {
            physical_ms: 2_000 + i64::from(index),
            logical: 0,
        };
        reply_message_ids.push(reply_message_id);
        events.push(signed(reply));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let parent_row = snapshot
        .timeline
        .iter()
        .find(|item| item.message_id.as_deref() == Some(parent_message_id.0.as_str()))
        .unwrap();

    assert_eq!(parent_row.thread_reply_count, 6);
    assert_eq!(parent_row.thread_reply_previews.len(), 5);
    assert_eq!(
        parent_row
            .thread_reply_previews
            .iter()
            .map(|preview| preview.body.as_str())
            .collect::<Vec<_>>(),
        vec!["reply 1", "reply 2", "reply 3", "reply 4", "reply 5"]
    );
    assert_eq!(
        parent_row
            .thread_reply_previews
            .iter()
            .map(|preview| preview.message_id.as_str())
            .collect::<Vec<_>>(),
        reply_message_ids[1..]
            .iter()
            .map(|message_id| message_id.0.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        parent_row.thread_latest_reply.as_ref().unwrap().body,
        "reply 5"
    );

    let windowed_snapshot = WorkspaceSnapshot::from_events_with_options(
        WorkspaceId(snapshot.workspace_id.clone()),
        &events,
        &WorkspaceSnapshotOptions::window(0, 1),
    )
    .unwrap();
    assert_eq!(windowed_snapshot.timeline.len(), 1);
    assert_eq!(windowed_snapshot.timeline[0].thread_reply_count, 6);
    assert_eq!(
        windowed_snapshot.timeline[0]
            .thread_reply_previews
            .last()
            .unwrap()
            .body,
        "reply 5"
    );
}

#[test]
fn body_override_selection_bounds_thread_preview_plaintext() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let parent_message_id = MessageId::new();
    let device_id = DeviceId("dev_mira".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let parent = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: parent_message_id.clone(),
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));
    let parent_event_id = parent.event_id.clone();
    let mut events = vec![workspace, channel, parent];
    let mut reply_event_ids = Vec::new();
    for index in 0..6 {
        let mut reply = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageReplyCreatedEncrypted {
                message_id: MessageId::new(),
                reply_to_message_id: parent_message_id.clone(),
                sealed_markdown: sealed_payload(),
                attachments: Vec::new(),
            },
        );
        reply.timestamp = HybridTimestamp {
            physical_ms: 2_000 + i64::from(index),
            logical: 0,
        };
        let reply = signed(reply);
        reply_event_ids.push(reply.event_id.clone());
        events.push(reply);
    }
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(&events).unwrap();

    let selected = body_override_event_ids_for_snapshot_window(
        &state,
        &report,
        &events,
        &device_id,
        &WorkspaceSnapshotOptions::window(0, 1),
    );

    assert!(selected.contains(&parent_event_id));
    assert!(!selected.contains(&reply_event_ids[0]));
    for reply_event_id in &reply_event_ids[1..] {
        assert!(selected.contains(reply_event_id));
    }
}

#[test]
fn snapshot_sorts_channels_by_latest_activity_and_includes_preview() {
    let workspace_id = WorkspaceId::new();
    let alpha_id = ChannelId::new();
    let beta_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Activity".to_owned(),
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: alpha_id.clone(),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: beta_id.clone(),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let mut alpha_message = SignableEvent::new(
        workspace_id.clone(),
        Some(alpha_id),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "older alpha message".to_owned(),
            attachments: Vec::new(),
        },
    );
    alpha_message.timestamp = HybridTimestamp {
        physical_ms: 1_000,
        logical: 0,
    };
    let mut beta_message = SignableEvent::new(
        workspace_id.clone(),
        Some(beta_id),
        device_id,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "newer beta message with preview".to_owned(),
            attachments: Vec::new(),
        },
    );
    beta_message.timestamp = HybridTimestamp {
        physical_ms: 2_000,
        logical: 0,
    };

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[
            workspace,
            alpha,
            beta,
            signed(alpha_message),
            signed(beta_message),
        ],
    )
    .unwrap();

    assert_eq!(snapshot.channels[0].name, "beta");
    assert_eq!(snapshot.channels[1].name, "alpha");
    let latest_activity = snapshot.channels[0].latest_activity.as_ref().unwrap();
    assert_eq!(latest_activity.preview, "newer beta message with preview");
    assert_eq!(latest_activity.physical_ms, 2_000);
}

#[test]
fn snapshot_latest_window_keeps_tail_rows_and_reports_total() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Windowed".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let first = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "first".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let second = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "second".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let third = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "third".to_owned(),
            attachments: Vec::new(),
        },
    ));

    let snapshot = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &[workspace, channel, first, second, third],
        &WorkspaceSnapshotOptions::latest(2),
    )
    .unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "second");
    assert_eq!(snapshot.timeline[1].body, "third");
    assert_eq!(snapshot.timeline_window.start_index, 1);
    assert_eq!(snapshot.timeline_window.item_count, 2);
    assert_eq!(snapshot.timeline_window.total_count, 3);
    assert!(snapshot.timeline_window.has_more_before);
    assert!(!snapshot.timeline_window.has_more_after);
}

#[test]
fn snapshot_options_cap_explicit_timeline_windows() {
    let channel_id = ChannelId::new();

    assert_eq!(
        WorkspaceSnapshotOptions::latest(usize::MAX).timeline_limit,
        Some(MAX_TIMELINE_WINDOW_ROWS)
    );
    assert_eq!(
        WorkspaceSnapshotOptions::window(0, usize::MAX).timeline_limit,
        Some(MAX_TIMELINE_WINDOW_ROWS)
    );
    assert_eq!(
        WorkspaceSnapshotOptions::latest_for_channel(channel_id.clone(), usize::MAX).timeline_limit,
        Some(MAX_TIMELINE_WINDOW_ROWS)
    );
    assert_eq!(
        WorkspaceSnapshotOptions::window_for_channel(channel_id, 0, usize::MAX).timeline_limit,
        Some(MAX_TIMELINE_WINDOW_ROWS)
    );
    assert_eq!(WorkspaceSnapshotOptions::full().timeline_limit, None);
}

#[test]
fn snapshot_window_keeps_requested_rows_and_reports_edges() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Windowed".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut events = vec![workspace, channel];
    for body in ["first", "second", "third", "fourth"] {
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: body.to_owned(),
                attachments: Vec::new(),
            },
        )));
    }

    let snapshot = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &events,
        &WorkspaceSnapshotOptions::window(1, 2),
    )
    .unwrap();

    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(snapshot.timeline[0].body, "second");
    assert_eq!(snapshot.timeline[1].body, "third");
    assert_eq!(snapshot.timeline_window.start_index, 1);
    assert_eq!(snapshot.timeline_window.item_count, 2);
    assert_eq!(snapshot.timeline_window.total_count, 4);
    assert!(snapshot.timeline_window.has_more_before);
    assert!(snapshot.timeline_window.has_more_after);
}

#[test]
fn snapshot_empty_timeline_windows_preserve_total_counts() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Empty Windows".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let mut events = vec![workspace, channel];
    for body in ["first", "second", "third"] {
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: body.to_owned(),
                attachments: Vec::new(),
            },
        )));
    }

    let latest_empty = WorkspaceSnapshot::from_events_with_options(
        workspace_id.clone(),
        &events,
        &WorkspaceSnapshotOptions::latest(0),
    )
    .unwrap();
    assert!(latest_empty.timeline.is_empty());
    assert_eq!(latest_empty.timeline_window.start_index, 3);
    assert_eq!(latest_empty.timeline_window.item_count, 0);
    assert_eq!(latest_empty.timeline_window.total_count, 3);
    assert!(latest_empty.timeline_window.has_more_before);
    assert!(!latest_empty.timeline_window.has_more_after);

    let out_of_range = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &events,
        &WorkspaceSnapshotOptions::window(99, 5),
    )
    .unwrap();
    assert!(out_of_range.timeline.is_empty());
    assert_eq!(out_of_range.timeline_window.start_index, 3);
    assert_eq!(out_of_range.timeline_window.item_count, 0);
    assert_eq!(out_of_range.timeline_window.total_count, 3);
    assert!(out_of_range.timeline_window.has_more_before);
    assert!(!out_of_range.timeline_window.has_more_after);
}

#[test]
fn snapshot_channel_window_counts_only_selected_channel_rows() {
    let workspace_id = WorkspaceId::new();
    let alpha_id = ChannelId("chn_alpha".to_owned());
    let beta_id = ChannelId("chn_beta".to_owned());
    let device_id = DeviceId("dev_test".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Channel Windowed".to_owned(),
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: alpha_id.clone(),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: beta_id.clone(),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let mut events = vec![workspace, alpha, beta];
    for (channel_id, body) in [
        (&alpha_id, "alpha first"),
        (&beta_id, "beta first"),
        (&alpha_id, "alpha second"),
        (&beta_id, "beta second"),
        (&alpha_id, "alpha third"),
    ] {
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: body.to_owned(),
                attachments: Vec::new(),
            },
        )));
    }

    let latest = WorkspaceSnapshot::from_events_with_options(
        workspace_id.clone(),
        &events,
        &WorkspaceSnapshotOptions::latest_for_channel(alpha_id.clone(), 2),
    )
    .unwrap();

    assert_eq!(latest.timeline_channel_id.as_deref(), Some("chn_alpha"));
    assert_eq!(latest.channels.len(), 2);
    assert_eq!(
        latest
            .timeline
            .iter()
            .map(|item| item.body.as_str())
            .collect::<Vec<_>>(),
        vec!["alpha second", "alpha third"]
    );
    assert_eq!(latest.timeline_window.start_index, 1);
    assert_eq!(latest.timeline_window.item_count, 2);
    assert_eq!(latest.timeline_window.total_count, 3);
    assert!(latest.timeline_window.has_more_before);
    assert!(!latest.timeline_window.has_more_after);

    let first_page = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &events,
        &WorkspaceSnapshotOptions::window_for_channel(alpha_id, 0, 2),
    )
    .unwrap();

    assert_eq!(
        first_page
            .timeline
            .iter()
            .map(|item| item.body.as_str())
            .collect::<Vec<_>>(),
        vec!["alpha first", "alpha second"]
    );
    assert_eq!(first_page.timeline_window.start_index, 0);
    assert_eq!(first_page.timeline_window.item_count, 2);
    assert_eq!(first_page.timeline_window.total_count, 3);
    assert!(!first_page.timeline_window.has_more_before);
    assert!(first_page.timeline_window.has_more_after);
}

#[test]
fn snapshot_window_counts_messages_gaps_and_invalid_signatures() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let identity = DeviceIdentity::generate();
    let owner = identity.device_id().clone();
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Mixed Window".to_owned(),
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
    let first = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "first".to_owned(),
            attachments: Vec::new(),
        },
    ));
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
    gap.parents = vec![EventId("evt_missing_parent".to_owned())];
    let gap = signed(gap);
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        owner,
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged".to_owned(),
            attachments: Vec::new(),
        },
    ));
    forged.signature[0] ^= 1;

    let snapshot = WorkspaceSnapshot::from_events_with_options(
        workspace_id,
        &[workspace, channel, first, gap, forged],
        &WorkspaceSnapshotOptions::window(1, 2),
    )
    .unwrap();

    assert_eq!(snapshot.gap_count, 1);
    assert_eq!(snapshot.invalid_signature_count, 1);
    assert_eq!(snapshot.gaps.len(), 1);
    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.timeline.len(), 2);
    assert_eq!(
        snapshot.timeline[0].kind,
        TimelineItemKind::MissingHistoryGap
    );
    assert_eq!(
        snapshot.timeline[1].kind,
        TimelineItemKind::InvalidSignature
    );
    assert_eq!(snapshot.timeline_window.start_index, 1);
    assert_eq!(snapshot.timeline_window.item_count, 2);
    assert_eq!(snapshot.timeline_window.total_count, 3);
    assert!(snapshot.timeline_window.has_more_before);
    assert!(!snapshot.timeline_window.has_more_after);
}

#[test]
fn snapshot_caps_diagnostic_arrays_and_preserves_total_counts() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let identity = DeviceIdentity::generate();
    let owner = identity.device_id().clone();
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Capped Diagnostics".to_owned(),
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
    let total_gap_count = MAX_MISSING_HISTORY_SNAPSHOT_ROWS + 3;
    let total_invalid_signature_count = MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS + 5;
    let mut events = vec![workspace, channel];
    let mut gap_event_ids = Vec::new();
    let mut invalid_event_ids = Vec::new();

    for index in 0..total_gap_count {
        let mut gap = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: format!("gap {index}"),
                attachments: Vec::new(),
            },
        );
        gap.timestamp = HybridTimestamp {
            physical_ms: index as i64,
            logical: 0,
        };
        gap.parents = vec![EventId(format!("evt_missing_parent_{index:03}"))];
        let gap = signed(gap);
        gap_event_ids.push(gap.event_id.0.clone());
        events.push(gap);
    }

    for index in 0..total_invalid_signature_count {
        let mut invalid = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            owner.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: format!("invalid {index}"),
                attachments: Vec::new(),
            },
        );
        invalid.timestamp = HybridTimestamp {
            physical_ms: 10_000 + index as i64,
            logical: 0,
        };
        let mut invalid = identity.sign_event(invalid);
        invalid.signature[0] ^= 1;
        invalid_event_ids.push(invalid.event_id.0.clone());
        events.push(invalid);
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();

    assert_eq!(snapshot.gap_count, total_gap_count);
    assert_eq!(
        snapshot.invalid_signature_count,
        total_invalid_signature_count
    );
    assert_eq!(snapshot.gaps.len(), MAX_MISSING_HISTORY_SNAPSHOT_ROWS);
    assert_eq!(
        snapshot.invalid_signatures.len(),
        MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS
    );
    assert_eq!(
        snapshot.gaps.first().map(|gap| gap.event_id.as_str()),
        Some(gap_event_ids[total_gap_count - 1].as_str())
    );
    assert_eq!(
        snapshot.gaps.last().map(|gap| gap.event_id.as_str()),
        Some(gap_event_ids[total_gap_count - MAX_MISSING_HISTORY_SNAPSHOT_ROWS].as_str())
    );
    assert_eq!(
        snapshot
            .invalid_signatures
            .first()
            .map(|invalid| invalid.event_id.as_str()),
        Some(invalid_event_ids[total_invalid_signature_count - 1].as_str())
    );
    assert_eq!(
        snapshot
            .invalid_signatures
            .last()
            .map(|invalid| invalid.event_id.as_str()),
        Some(
            invalid_event_ids[total_invalid_signature_count - MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS]
                .as_str()
        )
    );
}

#[test]
fn snapshot_projects_device_profiles_onto_timeline_authors() {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let device_id = DeviceId("dev_mira".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let message = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        device_id,
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: sealed_payload(),
            attachments: Vec::new(),
        },
    ));

    let snapshot =
        WorkspaceSnapshot::from_events(workspace_id, &[workspace, profile, channel, message])
            .unwrap();

    assert_eq!(snapshot.profiles.len(), 1);
    assert_eq!(snapshot.profiles[0].display_name, "Mira");
    assert_eq!(snapshot.members.len(), 1);
    assert_eq!(snapshot.members[0].role, WorkspaceRole::Owner);
    assert_eq!(snapshot.members[0].display_name.as_deref(), Some("Mira"));
    assert_eq!(
        snapshot.timeline[0].author_display_name.as_deref(),
        Some("Mira")
    );
}

#[test]
fn snapshot_includes_signed_person_identity_evidence() {
    let workspace_id = WorkspaceId::new();
    let device_id = DeviceId("dev_mira".to_owned());
    let person_id = chaft_types::PersonId("person_mira".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft Labs".to_owned(),
        },
    ));
    let device_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mira's laptop".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let person_link = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::PersonDeviceLinked {
            person_id: person_id.clone(),
            device_id: device_id.clone(),
        },
    ));
    let person_profile = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id,
        EventBody::PersonProfileUpdated {
            person_id: person_id.clone(),
            display_name: "Mira Chen".to_owned(),
            avatar_id: String::new(),
        },
    ));

    let snapshot = WorkspaceSnapshot::from_events(
        workspace_id,
        &[workspace, device_profile, person_link, person_profile],
    )
    .unwrap();

    assert_eq!(snapshot.person_profile_count, 1);
    assert_eq!(snapshot.person_device_link_count, 1);
    assert_eq!(snapshot.person_profiles[0].person_id, person_id.0);
    assert_eq!(snapshot.person_profiles[0].display_name, "Mira Chen");
    assert_eq!(
        snapshot.person_device_links[0]
            .person_display_name
            .as_deref(),
        Some("Mira Chen")
    );
    assert_eq!(
        snapshot.person_device_links[0]
            .device_display_name
            .as_deref(),
        Some("Mira's laptop")
    );
}

#[test]
fn snapshot_caps_channel_rows_after_sorting_while_preserving_total_count() {
    let workspace_id = WorkspaceId("wrk_capped_channels".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let total_channel_count = MAX_CHANNEL_SNAPSHOT_ROWS + 3;
    let mut events = vec![workspace];

    for index in 0..total_channel_count {
        events.push(signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.clone(),
            EventBody::ChannelCreated {
                channel_id: ChannelId(format!("chn_{index:03}")),
                name: format!("Channel {index:03}"),
                is_private: false,
            },
        )));
    }

    let snapshot = WorkspaceSnapshot::from_events(workspace_id, &events).unwrap();
    let expected_last_channel_name = format!("Channel {:03}", MAX_CHANNEL_SNAPSHOT_ROWS - 1);

    assert_eq!(snapshot.channel_count, total_channel_count);
    assert_eq!(snapshot.channels.len(), MAX_CHANNEL_SNAPSHOT_ROWS);
    assert_eq!(
        snapshot
            .channels
            .first()
            .map(|channel| channel.name.as_str()),
        Some("Channel 000")
    );
    assert_eq!(
        snapshot
            .channels
            .last()
            .map(|channel| channel.name.as_str()),
        Some(expected_last_channel_name.as_str())
    );
}

#[test]
fn workspace_channel_page_returns_exact_sorted_window() {
    let workspace_id = WorkspaceId("wrk_channel_page".to_owned());
    let owner = DeviceId("dev_owner".to_owned());
    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let beta = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_beta".to_owned()),
            name: "beta".to_owned(),
            is_private: false,
        },
    ));
    let alpha = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_alpha".to_owned()),
            name: "alpha".to_owned(),
            is_private: false,
        },
    ));
    let gamma = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner,
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_gamma".to_owned()),
            name: "gamma".to_owned(),
            is_private: false,
        },
    ));

    let page =
        WorkspaceChannelPage::from_events(workspace_id, &[workspace, beta, alpha, gamma], 1, 2)
            .unwrap();

    assert_eq!(page.start_index, 1);
    assert_eq!(page.item_count, 2);
    assert_eq!(page.total_count, 3);
    assert!(page.has_more_before);
    assert!(!page.has_more_after);
    assert_eq!(
        page.channels
            .iter()
            .map(|channel| channel.channel_id.as_str())
            .collect::<Vec<_>>(),
        vec!["chn_beta", "chn_gamma"]
    );
}
