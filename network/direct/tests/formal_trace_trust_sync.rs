#![cfg(feature = "formal-trace")]

use std::{fs, path::PathBuf};

use chaft_crypto::{ContentKey, seal_message_markdown};
use chaft_identity::DeviceIdentity;
use chaft_net::{PeerAddress, PeerId};
use chaft_net_direct::{
    DirectPeerServer, DirectTransport, RbsrClientSession, RbsrTransport, formal_trace,
};
use chaft_store::EventStore;
use chaft_types::{
    ChannelId, EventBody, MessageId, SignableEvent, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};
use tokio::sync::oneshot;

fn trace_output_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHAFT_FORMAL_TRACE_OUT_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/formal-traces")
}

#[tokio::test]
async fn formal_trace_trust_sync_emits_valid_green_trace() -> Result<(), Box<dyn std::error::Error>>
{
    let trace_path = trace_output_dir().join("trust_sync.jsonl");
    formal_trace::set_output_path(&trace_path)?;

    let owner = DeviceIdentity::generate();
    let member = DeviceIdentity::generate();
    let attacker = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let key = ContentKey::from_bytes([17; 32]);

    let root = owner.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Trust Trace".to_owned(),
        },
    ));
    let mut invite_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberInvited {
            invitee_device_id: member.device_id().clone(),
            role: WorkspaceRole::Member,
        },
    );
    invite_signable.parents = vec![root.event_id.clone()];
    let invite = owner.sign_event(invite_signable);

    let mut channel_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel_signable.parents = vec![invite.event_id.clone()];
    let channel = owner.sign_event(channel_signable);

    // Owner mints a legit snapshot BEFORE removing member (stale snapshot for NET-02 check).
    let stale_snapshot = owner.sign_trust_snapshot(
        TrustSnapshot {
            schema_version: 1,
            workspace_id: workspace_id.clone(),
            root_event_id: root.event_id.clone(),
            root_author_device_id: owner.device_id().clone(),
            roles: vec![TrustSnapshotRole {
                device_id: member.device_id().clone(),
                role: WorkspaceRole::Member,
            }],
            channels: vec![TrustSnapshotChannel {
                channel_id: channel_id.clone(),
                is_private: false,
                creator_device_id: owner.device_id().clone(),
                member_device_ids: vec![member.device_id().clone()],
            }],
            messages: Vec::new(),
            event_channels: Vec::new(),
            person_device_links: Vec::new(),
            invites: Vec::new(),
            join_requests: Vec::new(),
            removed_device_ids: Vec::new(),
            effective_root_owner_device_id: None,
            snapshot_sequence: None,
            threshold_governance_epoch: None,
            threshold_governance_policy: None,
            threshold_governance_proposals: Vec::new(),
            threshold_recovery_authorizations: Vec::new(),
        },
        root.clone(),
    )?;

    let store = EventStore::open_in_memory()?;
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await?;
    let peer = PeerAddress {
        peer_id: PeerId("trust-server".to_owned()),
        endpoint: server.local_addr()?.to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let transport = DirectTransport;
    transport
        .publish_events_with_authorization(
            &peer,
            vec![root.clone(), invite.clone(), channel.clone()],
            Vec::new(),
            Vec::new(),
        )
        .await?;

    // 1. Owner revokes MemberM -> emits OwnerRevokesMemberM.
    let mut remove_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::MemberRemoved {
            removed_device_id: member.device_id().clone(),
        },
    );
    remove_signable.parents = vec![channel.event_id.clone()];
    let remove = owner.sign_event(remove_signable);
    transport
        .publish_events_with_authorization(&peer, vec![remove.clone()], Vec::new(), Vec::new())
        .await?;

    // 2. Attacker forges a self-consistent TrustSnapshot with forged root and tries to publish ->
    //    emits AttackerForgesSnapshot during decoding, then server rejects with root mismatch (NET-01).
    let forged_root = attacker.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        attacker.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Forged Root".to_owned(),
        },
    ));
    let forged_snapshot = attacker.sign_trust_snapshot(
        TrustSnapshot {
            schema_version: 1,
            workspace_id: workspace_id.clone(),
            root_event_id: forged_root.event_id.clone(),
            root_author_device_id: attacker.device_id().clone(),
            roles: vec![TrustSnapshotRole {
                device_id: attacker.device_id().clone(),
                role: WorkspaceRole::Owner,
            }],
            channels: vec![TrustSnapshotChannel {
                channel_id: channel_id.clone(),
                is_private: false,
                creator_device_id: attacker.device_id().clone(),
                member_device_ids: vec![attacker.device_id().clone()],
            }],
            messages: Vec::new(),
            event_channels: Vec::new(),
            person_device_links: Vec::new(),
            invites: Vec::new(),
            join_requests: Vec::new(),
            removed_device_ids: Vec::new(),
            effective_root_owner_device_id: None,
            snapshot_sequence: None,
            threshold_governance_epoch: None,
            threshold_governance_policy: None,
            threshold_governance_proposals: Vec::new(),
            threshold_recovery_authorizations: Vec::new(),
        },
        forged_root,
    )?;
    let atk_msg_id = MessageId::new();
    let atk_msg = attacker.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        attacker.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: atk_msg_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &atk_msg_id,
                "forged publish",
            )?,
            attachments: Vec::new(),
        },
    ));
    let atk_res = transport
        .publish_events_with_authorization(
            &peer,
            vec![atk_msg.clone()],
            Vec::new(),
            vec![forged_snapshot],
        )
        .await;
    assert!(atk_res.is_err());

    // 3. Revoked MemberM tries to publish using stale pre-removal snapshot -> rejected (NET-02).
    let rev_msg_id = MessageId::new();
    let rev_msg = member.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        member.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: rev_msg_id.clone(),
            sealed_markdown: seal_message_markdown(
                "wk-1",
                &key,
                &workspace_id,
                &channel_id,
                &rev_msg_id,
                "revoked publish",
            )?,
            attachments: Vec::new(),
        },
    ));
    let rev_res = transport
        .publish_events_with_authorization(
            &peer,
            vec![rev_msg.clone()],
            Vec::new(),
            vec![stale_snapshot],
        )
        .await;
    assert!(rev_res.is_err());

    // Line 237 (`fetch_workspace_inventory`) exercises paged inventory -> emits FetchNextPage.
    let inventory = transport
        .fetch_workspace_inventory(&peer, &workspace_id)
        .await?;
    assert!(!inventory.contains(&atk_msg.event_id));
    assert!(!inventory.contains(&rev_msg.event_id));
    assert_eq!(inventory.len(), 4);

    // 4. Exercise RBSR reconciliation step -> emits RbsrStep.
    let mut rbsr_session = RbsrClientSession::new(Vec::new());
    let batch = rbsr_session
        .next_batch()?
        .ok_or("missing initial RBSR batch")?;
    let rbsr_results = transport
        .reconcile_rbsr_ranges(&peer, Some(&workspace_id), batch)
        .await?;
    assert_eq!(rbsr_results.len(), 1);

    let _ = shutdown_tx.send(());
    server_task.await??;

    formal_trace::flush();
    let contents = fs::read_to_string(&trace_path)?;
    assert_eq!(contents.lines().count(), 6);
    assert!(contents.contains("\"OwnerRevokesMemberM\""));
    assert!(contents.contains("\"AttackerForgesSnapshot\""));
    assert!(contents.contains("\"RejectForgedPublish\""));
    assert!(contents.contains("\"RejectRevokedPublish\""));
    assert!(contents.contains("\"FetchNextPage\""));
    assert!(contents.contains("\"RbsrStep\""));
    Ok(())
}
