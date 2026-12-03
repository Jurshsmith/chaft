use super::*;

#[test]
fn unmaterialized_public_channel_create_gap_stays_visible_while_private_stays_hidden() {
    let workspace_id = WorkspaceId("wrk_vm03_unmat_create".to_owned());
    let public_ch = ChannelId("chn_pub_unmat".to_owned());
    let private_ch = ChannelId("chn_priv_unmat".to_owned());
    let alice_identity = DeviceIdentity::generate();
    let alice = register_identity(&alice_identity);
    let bob = test_device("bob_vm03_unmat");

    let workspace = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::WorkspaceCreated {
            name: "VM03 Unmaterialized".to_owned(),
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
    let mut pub_create_gap = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: public_ch,
            name: "incomplete-public".to_owned(),
            is_private: false,
        },
    );
    pub_create_gap.parents = vec![EventId("evt_missing_pub_parent".to_owned())];
    let pub_create_gap = signed(pub_create_gap);

    let mut priv_create_gap = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: private_ch.clone(),
            name: "incomplete-private".to_owned(),
            is_private: true,
        },
    );
    priv_create_gap.parents = vec![EventId("evt_missing_priv_parent".to_owned())];
    let priv_create_gap = signed(priv_create_gap);

    let mut priv_create_inv = alice_identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice,
        EventBody::ChannelCreated {
            channel_id: private_ch,
            name: "forged-private".to_owned(),
            is_private: true,
        },
    ));
    priv_create_inv.signature[0] ^= 0xff;

    let bob_snap = WorkspaceSnapshot::from_events_for_device(
        workspace_id,
        &[
            workspace,
            invite_bob,
            pub_create_gap.clone(),
            priv_create_gap,
            priv_create_inv,
        ],
        &bob,
    )
    .unwrap();

    assert_eq!(bob_snap.gap_count, 1);
    assert_eq!(bob_snap.gaps[0].event_id, pub_create_gap.event_id.0);
    assert_eq!(bob_snap.invalid_signature_count, 0);
}

#[test]
fn net_r08_deleted_message_redacts_attachments_and_reactions_and_non_member_fails_closed() {
    let workspace_id = WorkspaceId("wrk_net_r08".to_owned());
    let channel_id = ChannelId("chn_pub".to_owned());
    let alice = test_device("alice_r08");
    let outsider = test_device("outsider_r08");
    let message_id = MessageId("msg_deleted_secret".to_owned());

    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::WorkspaceCreated {
            name: "NET-R08".to_owned(),
        },
    ));
    let channel = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    ));
    let msg = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        alice.clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "secret text".to_owned(),
            attachments: vec![AttachmentRef {
                blob_hash: "a".repeat(64),
                attachment_id: "att_1".to_owned(),
                media_type: "image/png".to_owned(),
                byte_len: 128,
                display_name: "secret.png".to_owned(),
                encryption: None,
            }],
        },
    ));
    let reaction = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        alice.clone(),
        EventBody::ReactionAdded {
            message_id: message_id.clone(),
            reaction: "+1".to_owned(),
        },
    ));
    let deleted = signed(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        alice.clone(),
        EventBody::MessageDeleted { message_id },
    ));
    let mut outsider_pub_gap = SignableEvent::new(
        workspace_id.clone(),
        None,
        alice.clone(),
        EventBody::ChannelCreated {
            channel_id: ChannelId("chn_gap_pub".to_owned()),
            name: "gap-public".to_owned(),
            is_private: false,
        },
    );
    outsider_pub_gap.parents = vec![EventId("evt_missing_parent".to_owned())];
    let outsider_pub_gap = signed(outsider_pub_gap);

    let alice_snap = WorkspaceSnapshot::from_events_for_device(
        workspace_id.clone(),
        &[
            root.clone(),
            channel.clone(),
            msg.clone(),
            reaction.clone(),
            deleted.clone(),
        ],
        &alice,
    )
    .unwrap();
    let msg_item = alice_snap
        .timeline
        .iter()
        .find(|item| item.event_id == msg.event_id.0)
        .unwrap();
    assert!(msg_item.deleted);
    assert_eq!(msg_item.body, "Message deleted");
    assert_eq!(msg_item.attachment_count, 0);
    assert!(msg_item.attachments.is_empty());
    assert_eq!(msg_item.reaction_count, 0);
    assert!(msg_item.reactions.is_empty());
    assert!(msg_item.my_reactions.is_empty());

    let outsider_snap = WorkspaceSnapshot::from_events_for_device(
        workspace_id,
        &[root, channel, msg, reaction, deleted, outsider_pub_gap],
        &outsider,
    )
    .unwrap();
    assert_eq!(outsider_snap.gap_count, 0);
    assert!(outsider_snap.gaps.is_empty());
    assert!(outsider_snap.timeline.is_empty());
}
