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
