#![allow(clippy::unwrap_used, clippy::panic)]

use std::{fs, io::Read, path::Path};

use chaft_crypto::seal_message_markdown;
use chaft_identity::InvitationCapability;
use chaft_media::BlobStore;
use chaft_runtime::{
    BlobTransferAttempt, BlobTransferLedger, BlobTransferMode, BlobTransferStatus, LocalRuntime,
    RuntimeError, WorkspaceInviteArtifact, WorkspaceInviteClaim, WorkspaceInviteResponse,
    WorkspaceRecoveryBundle,
};
use chaft_store::EventStore;
use chaft_types::{
    AttachmentRef, ChannelId, EncryptedBlobRef, EventBody, EventId, MessageId, PayloadEncryption,
    SignableEvent, WorkspaceId, WorkspaceRole,
};
use zip::ZipArchive;

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex_32(value: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (idx, chunk) in value.as_bytes().chunks_exact(2).enumerate() {
        let hi = match chunk[0] {
            b'0'..=b'9' => chunk[0] - b'0',
            b'a'..=b'f' => chunk[0] - b'a' + 10,
            _ => panic!("invalid hex"),
        };
        let lo = match chunk[1] {
            b'0'..=b'9' => chunk[1] - b'0',
            b'a'..=b'f' => chunk[1] - b'a' + 10,
            _ => panic!("invalid hex"),
        };
        out[idx] = (hi << 4) | lo;
    }
    out
}

fn read_zip_entry(path: &Path, entry_name: &str) -> Vec<u8> {
    let file = fs::File::open(path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name(entry_name)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn archive_entry_names(path: &Path) -> Vec<String> {
    let file = fs::File::open(path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    (0..archive.len())
        .map(|index| {
            archive
                .by_index(index)
                .unwrap()
                .name()
                .unwrap()
                .into_owned()
        })
        .collect()
}

#[test]
fn run03_x25519_rejects_low_order_and_all_zero_keys_in_claim_and_response() {
    let admin_dir = tempfile::tempdir().unwrap();
    let joiner_dir = tempfile::tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();

    let created = admin
        .create_workspace("Contributory DH", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Joiner".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();

    // Known X25519 low-order / non-contributory public keys:
    // - all-zero (order 1)
    // - canonical order-1 point 0x0100..00
    // - order-8 point 0xe0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800
    let low_order_keys: [[u8; 32]; 3] = [
        [0u8; 32],
        {
            let mut k = [0u8; 32];
            k[0] = 1;
            k
        },
        [
            0xe0, 0xeb, 0x7a, 0x7c, 0x3b, 0x41, 0xb8, 0xae, 0x16, 0x56, 0xe3, 0xfa, 0xf1, 0x9f,
            0xc4, 0x6a, 0xda, 0x09, 0x8d, 0xeb, 0x9c, 0x32, 0xb1, 0xfd, 0x86, 0x62, 0x05, 0x16,
            0x5f, 0x49, 0xb8, 0x00,
        ],
    ];

    let capability =
        InvitationCapability::from_secret_bytes(decode_hex_32(&invite.artifact.capability_secret));
    let mut bad_claim: WorkspaceInviteClaim = joiner
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();

    let joiner_identity =
        chaft_identity::DeviceIdentity::load_or_generate(joiner_dir.path().join("device.json"))
            .unwrap();

    for bad_key in low_order_keys {
        bad_claim.payload.response_encryption_public_key = encode_hex(&bad_key);
        let signing_bytes = serde_json::to_vec(&bad_claim.payload).unwrap();
        bad_claim.device_signature = encode_hex(&joiner_identity.sign_bytes(&signing_bytes));
        bad_claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));

        let err = admin.claim_workspace_invite(bad_claim.clone()).unwrap_err();
        assert!(matches!(err, RuntimeError::InvalidWorkspaceInviteClaim));
    }

    // Valid claim succeeds, then tamper senderEphemeralPublicKey to low-order point and re-sign as admin.
    let valid_claim = joiner
        .prepare_workspace_invite_claim(
            invite.artifact,
            "Joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claimed = admin.claim_workspace_invite(valid_claim).unwrap();
    let admin_identity =
        chaft_identity::DeviceIdentity::load_or_generate(admin_dir.path().join("device.json"))
            .unwrap();

    let mut response_json = serde_json::to_value(&claimed.response).unwrap();
    response_json.as_object_mut().unwrap().insert(
        "senderEphemeralPublicKey".to_owned(),
        serde_json::Value::String(encode_hex(&low_order_keys[2])),
    );
    let mut unsigned_payload = response_json.as_object().unwrap().clone();
    unsigned_payload.remove("responderSignature");
    let payload_bytes = serde_json::to_vec(&serde_json::Value::Object(unsigned_payload)).unwrap();
    response_json.as_object_mut().unwrap().insert(
        "responderSignature".to_owned(),
        serde_json::Value::String(encode_hex(&admin_identity.sign_bytes(&payload_bytes))),
    );
    let bad_response: WorkspaceInviteResponse = serde_json::from_value(response_json).unwrap();
    let err = joiner
        .import_workspace_invite_response(bad_response)
        .unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidWorkspaceInviteResponse));

    // Confirm valid response still imports once.
    let imported = joiner
        .import_workspace_invite_response(claimed.response)
        .unwrap();
    assert_eq!(imported.workspace_id, workspace_id.0);
}

#[test]
fn run03_invite_response_replay_and_claim_provenance_swap_are_rejected() {
    let admin_dir = tempfile::tempdir().unwrap();
    let joiner_dir = tempfile::tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();

    let created = admin.create_workspace("Replay Guard", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Joiner".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();

    let claim = joiner
        .prepare_workspace_invite_claim(
            invite.artifact.clone(),
            "Original Joiner".to_owned(),
            String::new(),
            String::new(),
        )
        .unwrap();
    let claimed = admin.claim_workspace_invite(claim.clone()).unwrap();

    // Mutate claim display_name while reusing the same (invite_id, device_id, request_id):
    // must be rejected instead of swapping provenance or re-sealing to a new key.
    let capability =
        InvitationCapability::from_secret_bytes(decode_hex_32(&invite.artifact.capability_secret));
    let joiner_identity =
        chaft_identity::DeviceIdentity::load_or_generate(joiner_dir.path().join("device.json"))
            .unwrap();
    let mut swapped_claim = claim.clone();
    swapped_claim.payload.display_name = "Swapped Joiner".to_owned();
    let signing_bytes = serde_json::to_vec(&swapped_claim.payload).unwrap();
    swapped_claim.device_signature = encode_hex(&joiner_identity.sign_bytes(&signing_bytes));
    swapped_claim.capability_signature = encode_hex(&capability.sign(&signing_bytes));
    assert!(matches!(
        admin.claim_workspace_invite(swapped_claim),
        Err(RuntimeError::WorkspaceInviteAlreadyClaimed { .. })
    ));

    // Import response once -> succeeds.
    joiner
        .import_workspace_invite_response(claimed.response.clone())
        .unwrap();

    // Replay of the exact same response (before and after reopen) -> rejected!
    assert!(matches!(
        joiner.import_workspace_invite_response(claimed.response.clone()),
        Err(RuntimeError::InvalidWorkspaceInviteResponse)
    ));
    drop(joiner);
    let reopened_joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();
    assert!(matches!(
        reopened_joiner.import_workspace_invite_response(claimed.response),
        Err(RuntimeError::InvalidWorkspaceInviteResponse)
    ));
}

#[test]
fn run03_invite_and_recovery_bundle_reject_traversal_and_symlinks() {
    let admin_dir = tempfile::tempdir().unwrap();
    let joiner_dir = tempfile::tempdir().unwrap();
    let outside_dir = tempfile::tempdir().unwrap();
    let admin = LocalRuntime::open(admin_dir.path(), None).unwrap();
    let joiner = LocalRuntime::open(joiner_dir.path(), None).unwrap();

    let created = admin.create_workspace("Path Safety", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let invite = admin
        .create_workspace_invite(
            workspace_id.clone(),
            "Joiner".to_owned(),
            WorkspaceRole::Member,
            String::new(),
            String::new(),
            String::new(),
        )
        .unwrap();

    // 1. Traversal in invite artifact IDs must fail.
    let mut bad_artifact: WorkspaceInviteArtifact = invite.artifact.clone();
    bad_artifact.invite_id = "../escape".to_owned();
    assert!(
        joiner
            .prepare_workspace_invite_claim(
                bad_artifact,
                "Joiner".to_owned(),
                String::new(),
                String::new(),
            )
            .is_err()
    );

    // 2. Traversal in recovery bundle workspace_id / exporter_device_id must fail.
    let bundle: WorkspaceRecoveryBundle = admin
        .export_workspace_recovery_bundle(workspace_id.clone(), "bundle-pass")
        .unwrap();
    let mut bad_bundle = bundle.clone();
    bad_bundle.workspace_id = "../../outside".to_owned();
    assert!(matches!(
        joiner.import_workspace_recovery_bundle(bad_bundle, "bundle-pass"),
        Err(RuntimeError::InvalidWorkspaceRecoveryBundle)
    ));

    // 3. Symlinked invite-claims directory or workspace_keys_dir must be rejected.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let outside_target = outside_dir.path().join("outside-claims");
        fs::create_dir(&outside_target).unwrap();
        let claims_dir = joiner_dir.path().join("invite-claims");
        if claims_dir.exists() {
            fs::remove_dir_all(&claims_dir).unwrap();
        }
        symlink(&outside_target, &claims_dir).unwrap();
        let err = joiner
            .prepare_workspace_invite_claim(
                invite.artifact,
                "Joiner".to_owned(),
                String::new(),
                String::new(),
            )
            .unwrap_err();
        assert!(matches!(err, RuntimeError::Io(_)));
        assert!(fs::read_dir(&outside_target).unwrap().next().is_none());

        // Symlinked key file inside workspace_keys_dir must reject recovery bundle import.
        let outside_key = outside_dir.path().join("outside-key.json");
        fs::write(&outside_key, b"do-not-overwrite").unwrap();
        let ws_key_path = joiner
            .paths()
            .workspace_keys_dir
            .join(format!("{}.json", workspace_id.0));
        symlink(&outside_key, &ws_key_path).unwrap();
        let err = joiner
            .import_workspace_recovery_bundle(bundle, "bundle-pass")
            .unwrap_err();
        assert!(matches!(err, RuntimeError::InvalidLocalSecretFile));
        assert_eq!(fs::read(&outside_key).unwrap(), b"do-not-overwrite");
    }
}

#[test]
fn run05_local_secrets_reject_plaintext_downgrade_when_passphrase_is_set() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("strong pass"))
            .unwrap();
    let created = runtime
        .create_workspace("Strict Secrets", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel = runtime
        .create_channel(workspace_id.clone(), "private-ops", true)
        .unwrap();
    let channel_id = ChannelId(channel.channel_id);

    // Replace encrypted workspace key with plaintext JSON (simulating downgrade tampering).
    let plain_dir = tempfile::tempdir().unwrap();
    let plain_runtime = LocalRuntime::open(plain_dir.path(), None).unwrap();
    let plain_created = plain_runtime.create_workspace("Plain", "general").unwrap();
    let plain_ws_key = fs::read(
        plain_runtime
            .paths()
            .workspace_keys_dir
            .join(format!("{}.json", plain_created.workspace_id)),
    )
    .unwrap();
    let target_ws_key_path = runtime
        .paths()
        .workspace_keys_dir
        .join(format!("{}.json", workspace_id.0));
    fs::write(&target_ws_key_path, &plain_ws_key).unwrap();

    // Must NOT silently read plaintext key when identity_passphrase is set!
    let err = runtime
        .export_workspace_key(workspace_id.clone())
        .unwrap_err();
    assert!(matches!(err, RuntimeError::UnsupportedLocalSecretFile));
    let bundle_err = runtime
        .export_workspace_recovery_bundle(workspace_id.clone(), "bundle-pass")
        .unwrap_err();
    assert!(matches!(
        bundle_err,
        RuntimeError::UnsupportedLocalSecretFile
    ));

    // Also test channel key plaintext downgrade rejection.
    let plain_chan = plain_runtime
        .create_channel(WorkspaceId(plain_created.workspace_id.clone()), "p", true)
        .unwrap();
    let plain_ch_key = fs::read(
        plain_runtime
            .paths()
            .workspace_keys_dir
            .join(&plain_created.workspace_id)
            .join("channels")
            .join(format!("{}.json", plain_chan.channel_id)),
    )
    .unwrap();
    let target_ch_key_path = runtime
        .paths()
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("channels")
        .join(format!("{}.json", channel_id.0));
    fs::write(&target_ch_key_path, &plain_ch_key).unwrap();
    let ch_err = runtime
        .export_channel_key(workspace_id, channel_id)
        .unwrap_err();
    assert!(matches!(ch_err, RuntimeError::UnsupportedLocalSecretFile));
}

#[test]
fn run05_blob_gc_protects_gap_blocked_and_inflight_blobs_while_pruning_orphans() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("Blob GC", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let bob_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    bob.import_workspace_key(bob_key).unwrap();

    // Send root events to bob, then create a gap-blocked attachment event on alice.
    let alice_store = EventStore::open(&alice.paths().event_store).unwrap();
    let bob_store = EventStore::open(&bob.paths().event_store).unwrap();
    for event in alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
    {
        bob_store.append_event(&event).unwrap();
    }

    let missing_parent_msg = alice
        .send_message(workspace_id.clone(), channel_id.clone(), "missing parent")
        .unwrap();
    let attachment_path = alice_dir.path().join("gap-file.txt");
    fs::write(&attachment_path, b"important gap attachment bytes").unwrap();
    let gap_msg = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "message behind gap",
            &attachment_path,
            "text/plain",
        )
        .unwrap();

    let alice_events = alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();
    let gap_event = alice_events
        .into_iter()
        .find(|ev| ev.event_id.0 == gap_msg.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &gap_event.event.body else {
        panic!("expected encrypted message with attachment");
    };
    let gap_blob_hash = attachments[0].blob_hash.clone();
    assert_ne!(missing_parent_msg.event_id, gap_msg.event_id);

    // Bob stores the gap-blocked event AND its blob, WITHOUT the missing parent event.
    let alice_blob_store = BlobStore::open(&alice.paths().blob_store).unwrap();
    let gap_blob_bytes = alice_blob_store
        .get_complete_bytes(&gap_blob_hash)
        .unwrap()
        .unwrap();
    let bob_blob_store = BlobStore::open(&bob.paths().blob_store).unwrap();
    bob_blob_store
        .put_bytes_with_hash(&gap_blob_hash, &gap_blob_bytes)
        .unwrap();
    bob_store.append_event(&gap_event).unwrap();

    // Also create an in-flight transfer entry in bob's blob_transfer_ledger AND an orphan blob.
    let inflight_descriptor = bob_blob_store
        .put_bytes(b"in-flight transfer bytes")
        .unwrap();
    let orphan_descriptor = bob_blob_store.put_bytes(b"true orphan bytes").unwrap();
    let ledger = BlobTransferLedger {
        schema_version: 1,
        entries: vec![BlobTransferAttempt {
            attempt_id: "att_inflight_1".to_owned(),
            workspace_id: workspace_id.0.clone(),
            peer_id: "peer_1".to_owned(),
            peer_endpoint: "127.0.0.1:9000".to_owned(),
            blob_hash: inflight_descriptor.hash.clone(),
            mode: BlobTransferMode::WholeBlob,
            status: BlobTransferStatus::InProgress,
            attempt_count: 1,
            total_byte_len: inflight_descriptor.byte_len,
            chunk_size: None,
            chunk_count: 0,
            chunk_hashes: Vec::new(),
            planned_chunk_count: 0,
            planned_chunk_hashes: Vec::new(),
            remote_available_chunk_count: 0,
            remote_available_chunk_hashes: Vec::new(),
            started_at_unix_ms: 1,
            finished_at_unix_ms: None,
            error: None,
        }],
    };
    fs::write(
        &bob.paths().blob_transfer_ledger,
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    // Run GC: gap-blocked blob and in-flight transfer blob MUST survive; orphan MUST be pruned.
    let pruned = bob.prune_unreferenced_blobs().unwrap();
    assert!(bob_blob_store.has_complete_blob(&gap_blob_hash).unwrap());
    assert!(
        bob_blob_store
            .has_complete_blob(&inflight_descriptor.hash)
            .unwrap()
    );
    assert!(
        !bob_blob_store
            .has_complete_blob(&orphan_descriptor.hash)
            .unwrap()
    );
    assert_eq!(pruned.removed_blob_hashes, vec![orphan_descriptor.hash]);

    // Concurrent send_message_with_attachment_file + prune_unreferenced_blobs across two runtimes
    // sharing Alice's data directory must never prune a blob currently being pinned and committed.
    let concurrent_attachment = alice_dir.path().join("concurrent-send.bin");
    fs::write(&concurrent_attachment, b"concurrent send vs gc pin payload").unwrap();
    let alice_data_dir = alice.paths().data_dir.clone();
    let ws_for_send = workspace_id.clone();
    let ch_for_send = channel_id.clone();
    let attach_for_send = concurrent_attachment.clone();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let send_barrier = std::sync::Arc::clone(&barrier);
    let gc_barrier = std::sync::Arc::clone(&barrier);

    let sender_handle = std::thread::spawn(move || {
        let sender_rt = LocalRuntime::open(&alice_data_dir, None).unwrap();
        send_barrier.wait();
        sender_rt
            .send_message_with_attachment_file(
                ws_for_send,
                ch_for_send,
                "concurrent attachment",
                &attach_for_send,
                "application/octet-stream",
            )
            .unwrap()
    });
    let gc_dir = alice.paths().data_dir.clone();
    let gc_handle = std::thread::spawn(move || {
        let gc_rt = LocalRuntime::open(&gc_dir, None).unwrap();
        gc_barrier.wait();
        for _ in 0..4 {
            let _ = gc_rt.prune_unreferenced_blobs().unwrap();
        }
    });

    let sent_msg = sender_handle.join().unwrap();
    gc_handle.join().unwrap();
    let sent_event = alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
        .into_iter()
        .find(|ev| ev.event_id.0 == sent_msg.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted {
        attachments: sent_attachments,
        ..
    } = &sent_event.event.body
    else {
        panic!("expected encrypted message with attachment");
    };
    assert_eq!(sent_attachments.len(), 1);
    assert!(
        alice_blob_store
            .has_complete_blob(&sent_attachments[0].blob_hash)
            .unwrap()
    );
}

#[test]
fn run05_portable_export_non_interference_across_private_gaps_and_attachments() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("Export NI", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let public_channel_id = ChannelId(created.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    bob.import_workspace_key(alice.export_workspace_key(workspace_id.clone()).unwrap())
        .unwrap();
    alice
        .send_message(workspace_id.clone(), public_channel_id, "public hello")
        .unwrap();

    let alice_store = EventStore::open(&alice.paths().event_store).unwrap();
    let bob_store = EventStore::open(&bob.paths().event_store).unwrap();
    for event in alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
    {
        bob_store.append_event(&event).unwrap();
    }

    let before_zip = out_dir.path().join("before.zip");
    bob.export_portable_workspace_archive(workspace_id.clone(), &before_zip)
        .unwrap();

    // Alice creates an inaccessible private channel with a secret message, attachment, and a gap-blocked event.
    let private_channel = alice
        .create_channel(workspace_id.clone(), "executive-secrets", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    let secret_file = alice_dir.path().join("secret-plan.txt");
    fs::write(&secret_file, b"top secret attachment content").unwrap();
    alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            private_channel_id.clone(),
            "confidential message body",
            &secret_file,
            "text/plain",
        )
        .unwrap();
    // Create a gap-blocked event inside the private channel using a synthetic missing parent.
    let priv_identity =
        chaft_identity::DeviceIdentity::load_or_generate(alice_dir.path().join("device.json"))
            .unwrap();
    let sealed_gap_md = seal_message_markdown(
        "gap-key",
        &chaft_crypto::ContentKey::generate(),
        &workspace_id,
        &private_channel_id,
        &MessageId::new(),
        "gap secret",
    )
    .unwrap();
    let mut gap_signable = SignableEvent::new(
        workspace_id.clone(),
        Some(private_channel_id.clone()),
        alice.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: MessageId::new(),
            sealed_markdown: sealed_gap_md,
            attachments: vec![AttachmentRef {
                blob_hash: "0".repeat(64),
                media_type: "text/plain".to_owned(),
                byte_len: 10,
                display_name: "gap-secret.txt".to_owned(),
                attachment_id: "att_gap".to_owned(),
                encryption: Some(EncryptedBlobRef {
                    mode: PayloadEncryption::Aes256GcmSiv,
                    key_id: "gap-key".to_owned(),
                    nonce: vec![1; 12],
                    aad: vec![2; 4],
                    plaintext_byte_len: 10,
                }),
            }],
        },
    );
    gap_signable.parents = vec![EventId("evt_missing_private_parent".to_owned())];
    let gap_private_event = priv_identity.sign_event(gap_signable);

    for event in alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
    {
        bob_store.append_event(&event).unwrap();
    }
    bob_store.append_event(&gap_private_event).unwrap();

    let after_zip = out_dir.path().join("after.zip");
    let after_report = bob
        .export_portable_workspace_archive(workspace_id, &after_zip)
        .unwrap();

    assert_eq!(after_report.channel_count, 1);
    assert_eq!(after_report.message_count, 1);
    assert_eq!(after_report.attachment_count, 0);
    assert_eq!(after_report.gap_count, 0);

    let before_manifest: serde_json::Value =
        serde_json::from_slice(&read_zip_entry(&before_zip, "manifest.json")).unwrap();
    let after_manifest: serde_json::Value =
        serde_json::from_slice(&read_zip_entry(&after_zip, "manifest.json")).unwrap();
    assert_eq!(
        before_manifest["cutoff"]["eventInventoryBlake3"],
        after_manifest["cutoff"]["eventInventoryBlake3"]
    );
    assert_eq!(before_manifest["counts"], after_manifest["counts"]);

    let all_text = archive_entry_names(&after_zip)
        .into_iter()
        .map(|name| String::from_utf8_lossy(&read_zip_entry(&after_zip, &name)).into_owned())
        .collect::<String>();
    assert!(!all_text.contains("executive-secrets"));
    assert!(!all_text.contains("confidential message body"));
    assert!(!all_text.contains("secret-plan.txt"));
    assert!(!all_text.contains("gap-secret.txt"));
    assert!(!all_text.contains(&private_channel.channel_id));
}

#[test]
fn run05_search_index_invalidates_and_rebuilds_on_peer_edits_and_deletes() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();

    let created = alice.create_workspace("Search Sync", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    bob.import_workspace_key(alice.export_workspace_key(workspace_id.clone()).unwrap())
        .unwrap();

    let first = alice
        .send_message(workspace_id.clone(), channel_id.clone(), "alpha beacon")
        .unwrap();
    let second = alice
        .send_message(workspace_id.clone(), channel_id, "omega doomed")
        .unwrap();

    let alice_store = EventStore::open(&alice.paths().event_store).unwrap();
    let bob_store = EventStore::open(&bob.paths().event_store).unwrap();
    for event in alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
    {
        bob_store.append_event(&event).unwrap();
    }

    // Initial search on Bob indexes both messages.
    assert_eq!(
        bob.search_workspace_messages(workspace_id.clone(), "alpha")
            .unwrap()
            .hits
            .len(),
        1
    );
    assert_eq!(
        bob.search_workspace_messages(workspace_id.clone(), "omega")
            .unwrap()
            .hits
            .len(),
        1
    );

    // Alice edits first and deletes second; replicate events directly into Bob's store (like peer push).
    alice
        .edit_message(
            workspace_id.clone(),
            MessageId(first.message_id),
            "gamma updated",
        )
        .unwrap();
    alice
        .delete_message(workspace_id.clone(), MessageId(second.message_id))
        .unwrap();
    for event in alice_store
        .list_events_for_workspace(&workspace_id.0)
        .unwrap()
    {
        bob_store.append_event(&event).unwrap();
    }

    // Bob's search must invalidate its stale watermark and reflect both edit and delete!
    assert!(
        bob.search_workspace_messages(workspace_id.clone(), "alpha")
            .unwrap()
            .hits
            .is_empty()
    );
    let gamma_hits = bob
        .search_workspace_messages(workspace_id.clone(), "gamma")
        .unwrap();
    assert_eq!(gamma_hits.hits.len(), 1);
    assert_eq!(gamma_hits.hits[0].body, "gamma updated");
    assert!(
        bob.search_workspace_messages(workspace_id, "omega")
            .unwrap()
            .hits
            .is_empty()
    );
}
