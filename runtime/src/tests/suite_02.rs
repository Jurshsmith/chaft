use super::*;

#[test]
fn runtime_encrypts_manual_key_files_when_identity_passphrase_is_supplied() {
    let tempdir = tempfile::tempdir().unwrap();
    let mut runtime =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("key pass"))
            .unwrap();
    let created = runtime
        .create_workspace("Encrypted Key Files", "general")
        .unwrap();
    let private_channel = runtime
        .create_channel(WorkspaceId(created.workspace_id.clone()), "strategy", true)
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel_id = ChannelId(private_channel.channel_id.clone());
    let workspace_key_path = runtime.workspace_key_path(&workspace_id);
    let channel_key_path = runtime.channel_key_path(&workspace_id, &private_channel_id);
    let workspace_key_json = fs::read_to_string(&workspace_key_path).unwrap();
    let channel_key_json = fs::read_to_string(&channel_key_path).unwrap();

    assert!(workspace_key_json.contains(LOCAL_SECRET_STORAGE));
    assert!(workspace_key_json.contains(LOCAL_SECRET_KIND_WORKSPACE_KEY));
    assert!(!workspace_key_json.contains("aes_256_gcm_siv_key"));
    assert!(channel_key_json.contains(LOCAL_SECRET_STORAGE));
    assert!(channel_key_json.contains(LOCAL_SECRET_KIND_CHANNEL_KEY));
    assert!(!channel_key_json.contains("aes_256_gcm_siv_key"));

    let mut reopened =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("key pass"))
            .unwrap();
    let exported = reopened.export_workspace_key(workspace_id.clone()).unwrap();
    assert_eq!(exported.workspace_id, workspace_id.0);
    let exported_channel = reopened
        .export_channel_key(workspace_id.clone(), private_channel_id.clone())
        .unwrap();
    assert_eq!(exported_channel.channel_id, private_channel_id.0);

    assert!(matches!(
        LocalRuntime::open(tempdir.path(), None),
        Err(RuntimeError::Identity(
            IdentityError::EncryptedIdentityPassphraseRequired
        ))
    ));
    assert!(matches!(
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("wrong pass")),
        Err(RuntimeError::Identity(IdentityError::Crypto(
            CryptoError::OpenFailed
        )))
    ));

    reopened.identity_passphrase = None;
    assert!(matches!(
        reopened.export_workspace_key(workspace_id.clone()),
        Err(RuntimeError::LocalSecretPassphraseRequired)
    ));
    reopened.identity_passphrase = Some(Zeroizing::new("wrong pass".to_owned()));
    assert!(matches!(
        reopened.export_workspace_key(workspace_id),
        Err(RuntimeError::Crypto(CryptoError::OpenFailed))
    ));
    runtime.identity_passphrase = None;
    assert!(matches!(
        runtime.export_channel_key(WorkspaceId(created.workspace_id), private_channel_id),
        Err(RuntimeError::LocalSecretPassphraseRequired)
    ));
}

#[test]
fn runtime_rejects_passphrase_for_plaintext_identity_file() {
    let tempdir = tempfile::tempdir().unwrap();
    LocalRuntime::open(tempdir.path(), None).unwrap();
    assert!(matches!(
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("key pass")),
        Err(RuntimeError::Identity(
            IdentityError::PlaintextIdentityNotAllowedWithPassphrase
        ))
    ));
}

#[test]
fn runtime_rejects_oversized_local_secret_file_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Oversized Local Secret", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let workspace_key_path = runtime.workspace_key_path(&workspace_id);
    let file = fs::File::create(&workspace_key_path).unwrap();
    file.set_len(LOCAL_SECRET_FILE_MAX_BYTES as u64 + 1)
        .unwrap();

    assert_oversized_metadata_file_error(
        runtime.export_workspace_key(workspace_id),
        "local secret file",
        LOCAL_SECRET_FILE_MAX_BYTES,
    );
}

#[test]
fn runtime_encrypts_openmls_private_state_when_identity_passphrase_is_supplied() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("mls pass"))
            .unwrap();
    let created = runtime
        .create_workspace("Encrypted OpenMLS State", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let package = runtime
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    let group = runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let private_bundle_path =
        runtime.openmls_key_package_path(&workspace_id, &package.key_package_ref);
    let private_group_path = runtime.openmls_workspace_group_path(&workspace_id);
    let private_bundle_json = fs::read_to_string(&private_bundle_path).unwrap();
    let private_group_json = fs::read_to_string(&private_group_path).unwrap();

    assert!(private_bundle_json.contains(LOCAL_SECRET_STORAGE));
    assert!(private_bundle_json.contains(LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE));
    assert!(!private_bundle_json.contains("signatureKeyPair"));
    assert!(!private_bundle_json.contains("keyPackageBundle"));
    assert!(private_group_json.contains(LOCAL_SECRET_STORAGE));
    assert!(private_group_json.contains(LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP));
    assert!(!private_group_json.contains("signatureKeyPair"));
    assert!(!private_group_json.contains("storageEntries"));

    let mut reopened =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("mls pass"))
            .unwrap();
    let updated = reopened
        .update_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    assert_eq!(updated.workspace_id, workspace_id.0);

    assert!(matches!(
        LocalRuntime::open(tempdir.path(), None),
        Err(RuntimeError::Identity(
            IdentityError::EncryptedIdentityPassphraseRequired
        ))
    ));
    assert!(matches!(
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("wrong pass")),
        Err(RuntimeError::Identity(IdentityError::Crypto(
            CryptoError::OpenFailed
        )))
    ));

    reopened.identity_passphrase = None;
    assert!(matches!(
        reopened.update_openmls_workspace_group(workspace_id.clone()),
        Err(RuntimeError::LocalSecretPassphraseRequired)
    ));
    reopened.identity_passphrase = Some(Zeroizing::new("wrong pass".to_owned()));
    assert!(matches!(
        reopened.update_openmls_workspace_group(workspace_id),
        Err(RuntimeError::Crypto(CryptoError::OpenFailed))
    ));
    assert_eq!(group.epoch, 0);
}

#[test]
fn runtime_lists_local_workspaces_for_desktop_switching() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let first = runtime
        .create_workspace("First Workspace", "general")
        .unwrap();
    let second = runtime.create_workspace("Second Workspace", "ops").unwrap();
    runtime
        .send_message(
            WorkspaceId(first.workspace_id.clone()),
            ChannelId(first.channel_id),
            "first message",
        )
        .unwrap();

    let summaries = runtime.list_workspaces().unwrap();

    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].workspace_id, first.workspace_id);
    assert_eq!(summaries[0].name, "First Workspace");
    assert_eq!(summaries[0].channel_count, 1);
    assert_eq!(summaries[0].member_count, 1);
    assert_eq!(summaries[0].event_count, 3);
    assert!(summaries[0].has_workspace_key);
    assert_eq!(summaries[0].unread_count, 0);
    assert!(summaries[0].unread_channels.is_empty());
    assert_eq!(summaries[1].workspace_id, second.workspace_id);
    assert_eq!(summaries[1].name, "Second Workspace");
    assert_eq!(summaries[1].channel_count, 1);
    assert_eq!(summaries[1].event_count, 2);
    assert_eq!(summaries[1].unread_count, 0);
    assert!(summaries[1].unread_channels.is_empty());
}

#[test]
fn runtime_workspace_summary_reports_unread_channels_for_reader() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Unread Workspace", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let general_channel_id = ChannelId(created.channel_id.clone());
    let peer = DeviceIdentity::generate();
    let invited = runtime
        .invite_member(
            workspace_id.clone(),
            peer.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();

    let mut first_message = SignableEvent::new(
        workspace_id.clone(),
        Some(general_channel_id.clone()),
        peer.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "first message already read".to_owned(),
            attachments: Vec::new(),
        },
    );
    first_message.parents = vec![EventId(invited.event_id)];
    let first_message = peer.sign_event(first_message);
    runtime.store.append_event(&first_message).unwrap();
    let read_marker = runtime
        .mark_channel_read(workspace_id.clone(), general_channel_id.clone())
        .unwrap();

    let mut second_message = SignableEvent::new(
        workspace_id.clone(),
        Some(general_channel_id.clone()),
        peer.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "second message unread".to_owned(),
            attachments: Vec::new(),
        },
    );
    second_message.parents = vec![EventId(
        read_marker
            .marker_event_id
            .expect("first read mark should write a marker event"),
    )];
    let second_message = peer.sign_event(second_message);
    runtime.store.append_event(&second_message).unwrap();

    let archived = runtime
        .create_channel(workspace_id.clone(), "old-room", false)
        .unwrap();
    let archived_channel_id = ChannelId(archived.channel_id.clone());
    let mut archived_message = SignableEvent::new(
        workspace_id.clone(),
        Some(archived_channel_id.clone()),
        peer.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "archived room unread".to_owned(),
            attachments: Vec::new(),
        },
    );
    archived_message.parents = vec![EventId(archived.event_id)];
    let archived_message = peer.sign_event(archived_message);
    runtime.store.append_event(&archived_message).unwrap();
    runtime
        .update_channel_archive(workspace_id.clone(), archived_channel_id.clone(), true)
        .unwrap();

    let summaries = runtime.list_workspaces().unwrap();
    let summary = summaries
        .iter()
        .find(|summary| summary.workspace_id == created.workspace_id)
        .unwrap();
    let general_unread = summary
        .unread_channels
        .iter()
        .find(|channel| channel.channel_id == general_channel_id.0)
        .unwrap();
    let archived_unread = summary
        .unread_channels
        .iter()
        .find(|channel| channel.channel_id == archived_channel_id.0)
        .unwrap();

    assert_eq!(summary.unread_count, 1);
    assert_eq!(summary.unread_channels.len(), 2);
    assert_eq!(general_unread.unread_count, 1);
    assert!(!general_unread.archived);
    assert_eq!(archived_unread.unread_count, 1);
    assert!(archived_unread.archived);
}

#[test]
fn runtime_pages_workspace_summaries_without_materializing_every_workspace() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let first = runtime
        .create_workspace("First Workspace", "general")
        .unwrap();
    let second = runtime.create_workspace("Second Workspace", "ops").unwrap();
    let third = runtime
        .create_workspace("Third Workspace", "design")
        .unwrap();

    let page = runtime.list_workspace_page(1, 1).unwrap();

    assert_eq!(page.start_index, 1);
    assert_eq!(page.item_count, 1);
    assert_eq!(page.total_count, 3);
    assert!(page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(page.workspaces.len(), 1);
    assert_eq!(page.workspaces[0].workspace_id, second.workspace_id);
    assert_eq!(page.workspaces[0].name, "Second Workspace");

    let empty_tail = runtime.list_workspace_page(10, 2).unwrap();
    assert_eq!(empty_tail.start_index, 3);
    assert_eq!(empty_tail.item_count, 0);
    assert_eq!(empty_tail.total_count, 3);
    assert!(empty_tail.has_more_before);
    assert!(!empty_tail.has_more_after);
    assert!(empty_tail.workspaces.is_empty());

    let full = runtime.list_workspaces().unwrap();
    assert_eq!(
        full.into_iter()
            .map(|summary| summary.workspace_id)
            .collect::<Vec<_>>(),
        vec![first.workspace_id, second.workspace_id, third.workspace_id]
    );
}

#[test]
fn runtime_caps_workspace_summary_page_limit_but_full_list_remains_complete() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let workspace_count = MAX_WORKSPACE_SUMMARY_PAGE_ROWS + 2;
    let mut workspace_ids = Vec::new();
    for index in 0..workspace_count {
        let created = runtime
            .create_workspace(format!("Summary Page Cap {index:03}"), "general")
            .unwrap();
        workspace_ids.push(created.workspace_id);
    }

    let page = runtime.list_workspace_page(0, usize::MAX).unwrap();

    assert_eq!(page.start_index, 0);
    assert_eq!(page.item_count, MAX_WORKSPACE_SUMMARY_PAGE_ROWS);
    assert_eq!(page.total_count, workspace_count);
    assert!(!page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(page.workspaces.len(), MAX_WORKSPACE_SUMMARY_PAGE_ROWS);
    assert_eq!(page.workspaces[0].workspace_id, workspace_ids[0]);
    assert_eq!(
        page.workspaces
            .last()
            .map(|summary| summary.workspace_id.as_str()),
        Some(workspace_ids[MAX_WORKSPACE_SUMMARY_PAGE_ROWS - 1].as_str())
    );

    let tail = runtime
        .list_workspace_page(MAX_WORKSPACE_SUMMARY_PAGE_ROWS, usize::MAX)
        .unwrap();
    assert_eq!(tail.start_index, MAX_WORKSPACE_SUMMARY_PAGE_ROWS);
    assert_eq!(tail.item_count, 2);
    assert_eq!(tail.total_count, workspace_count);
    assert!(tail.has_more_before);
    assert!(!tail.has_more_after);

    let full = runtime.list_workspaces().unwrap();
    assert_eq!(full.len(), workspace_count);
}

#[test]
fn runtime_workspace_summary_page_ignores_corrupt_nonservable_rows() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let first = runtime
        .create_workspace("First Workspace", "general")
        .unwrap();
    let second = runtime.create_workspace("Second Workspace", "ops").unwrap();
    let third = runtime
        .create_workspace("Third Workspace", "design")
        .unwrap();

    insert_corrupt_event_json(
        tempdir.path(),
        &WorkspaceId(first.workspace_id.clone()),
        "evt_corrupt_first_off_page",
    );
    insert_corrupt_event_json(
        tempdir.path(),
        &WorkspaceId(second.workspace_id.clone()),
        "evt_corrupt_second_visible_page",
    );
    insert_corrupt_event_json(
        tempdir.path(),
        &WorkspaceId(third.workspace_id.clone()),
        "evt_corrupt_third_off_page",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&second.workspace_id)
            .is_err()
    );

    let page = runtime.list_workspace_page(1, 1).unwrap();

    assert_eq!(page.start_index, 1);
    assert_eq!(page.item_count, 1);
    assert_eq!(page.total_count, 3);
    assert!(page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(page.workspaces[0].workspace_id, second.workspace_id);
    assert_eq!(page.workspaces[0].name, "Second Workspace");
    assert_eq!(page.workspaces[0].event_count, 3);

    let full = runtime.list_workspaces().unwrap();
    assert_eq!(full.len(), 3);
    assert_eq!(full[0].event_count, 3);
    assert_eq!(full[1].event_count, 3);
    assert_eq!(full[2].event_count, 3);
}

#[test]
fn runtime_desktop_read_paths_skip_corrupt_rows_and_keep_invalid_signature_rows() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Desktop Corrupt Read", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "desktop searchable message",
        )
        .unwrap();
    let mut forged_event = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged Profile".to_owned(),
            avatar_id: String::new(),
        },
    );
    forged_event.parents = vec![EventId(sent.event_id.clone())];
    let mut forged = runtime.identity.sign_event(forged_event);
    forged.signature[0] ^= 1;
    runtime.store.append_event(&forged).unwrap();
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_desktop_read_path",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let snapshot = runtime.workspace_snapshot(workspace_id.clone()).unwrap();
    let decrypted = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let member_page = runtime
        .list_workspace_member_page(workspace_id.clone(), 0, 10)
        .unwrap();
    let channel_page = runtime
        .list_workspace_channel_page(workspace_id.clone(), 0, 10)
        .unwrap();
    let channel_search = runtime
        .search_workspace_channels(workspace_id.clone(), "general", 10)
        .unwrap();
    let message_search = runtime
        .search_workspace_messages(workspace_id.clone(), "desktop searchable")
        .unwrap();

    assert_eq!(snapshot.invalid_signatures.len(), 1);
    assert_eq!(snapshot.invalid_signatures[0].event_id, forged.event_id.0);
    assert_eq!(snapshot.invalid_signature_count, 1);
    assert_eq!(snapshot.channels.len(), 1);
    assert_eq!(member_page.total_count, 1);
    assert_eq!(channel_page.total_count, 1);
    assert_eq!(channel_search.total_count, 1);
    assert_eq!(message_search.hits.len(), 1);
    assert_eq!(message_search.hits[0].message_id, sent.message_id);
    assert!(decrypted.timeline.iter().any(|item| {
        item.message_id.as_deref() == Some(sent.message_id.as_str())
            && item.body == "desktop searchable message"
    }));
}

#[test]
fn runtime_workspace_storage_health_reports_corrupt_rows() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Storage Health", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let mut forged_event = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged Profile".to_owned(),
            avatar_id: String::new(),
        },
    );
    forged_event.parents = vec![EventId(created.channel_event_id)];
    let mut forged = runtime.identity.sign_event(forged_event);
    forged.signature[0] ^= 1;
    runtime.store.append_event(&forged).unwrap();
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_storage_health_tripwire",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let health = runtime
        .workspace_storage_health(workspace_id.clone())
        .unwrap();

    assert_eq!(health.workspace_id, workspace_id.0);
    assert_eq!(health.total_event_count, 4);
    assert_eq!(health.parseable_event_count, 3);
    assert_eq!(health.corrupt_event_count, 1);
    assert_eq!(health.signature_valid_metadata_count, 3);
    assert_eq!(health.servable_event_count, 2);
    assert_eq!(health.poisoned_servable_metadata_count, 1);
    assert_eq!(health.promotable_servable_metadata_count, 0);
    assert_eq!(health.non_servable_parseable_event_count, 1);
}

#[test]
fn runtime_repairs_workspace_storage_metadata() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Storage Repair", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_storage_repair_tripwire",
    );
    assert_eq!(
        runtime
            .workspace_storage_health(workspace_id.clone())
            .unwrap()
            .poisoned_servable_metadata_count,
        1
    );

    let repaired = runtime
        .repair_workspace_storage_metadata(workspace_id.clone())
        .unwrap();
    let health = runtime.workspace_storage_health(workspace_id).unwrap();

    assert_eq!(repaired.workspace_id, created.workspace_id);
    assert_eq!(repaired.total_event_count, 3);
    assert_eq!(repaired.corrupt_event_count, 1);
    assert_eq!(repaired.signature_valid_metadata_before_count, 3);
    assert_eq!(repaired.signature_valid_metadata_after_count, 2);
    assert_eq!(repaired.repaired_metadata_count, 1);
    assert_eq!(repaired.promoted_servable_metadata_count, 0);
    assert_eq!(repaired.cleared_unservable_metadata_count, 1);
    assert_eq!(health.corrupt_event_count, 1);
    assert_eq!(health.poisoned_servable_metadata_count, 0);
    assert_eq!(health.promotable_servable_metadata_count, 0);
    assert_eq!(health.servable_event_count, 2);
}

#[test]
fn runtime_write_paths_skip_corrupt_local_event_json() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Corrupt Write Context", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    insert_corrupt_event_json(
        tempdir.path(),
        &workspace_id,
        "evt_corrupt_write_context_tripwire",
    );
    assert!(
        runtime
            .store
            .list_events_for_workspace(&workspace_id.0)
            .is_err()
    );

    let profile = runtime
        .update_device_profile(workspace_id.clone(), "Local Writer")
        .unwrap();
    let invited = runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_invited_after_corrupt".to_owned()),
            WorkspaceRole::Member,
        )
        .unwrap();
    let created_channel = runtime
        .create_channel(workspace_id.clone(), "after-corrupt", false)
        .unwrap();
    let rotated = runtime.rotate_workspace_key(workspace_id.clone()).unwrap();
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            channel_id,
            "message after corrupt write context",
        )
        .unwrap();
    let indexed = runtime
        .reindex_workspace_search(workspace_id.clone())
        .unwrap();
    let search = runtime
        .search_workspace_messages(workspace_id.clone(), "corrupt write")
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();

    assert_eq!(profile.display_name, "Local Writer");
    assert_eq!(invited.invitee_device_id, "dev_invited_after_corrupt");
    assert_eq!(created_channel.workspace_id, workspace_id.0);
    assert_eq!(rotated.workspace_id, workspace_id.0);
    assert_eq!(sent.workspace_id, workspace_id.0);
    assert_eq!(indexed.indexed_message_count, 1);
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].message_id, sent.message_id);
    assert!(snapshot.timeline.iter().any(|item| {
        item.message_id.as_deref() == Some(sent.message_id.as_str())
            && item.body == "message after corrupt write context"
    }));
}

#[test]
fn runtime_pages_workspace_members_for_desktop_management() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Member Page", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_admin".to_owned()),
            WorkspaceRole::Admin,
        )
        .unwrap();
    runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_a".to_owned()),
            WorkspaceRole::Member,
        )
        .unwrap();
    runtime
        .invite_member(
            workspace_id.clone(),
            DeviceId("dev_b".to_owned()),
            WorkspaceRole::Member,
        )
        .unwrap();

    let page = runtime
        .list_workspace_member_page(workspace_id.clone(), 1, 2)
        .unwrap();

    assert_eq!(page.start_index, 1);
    assert_eq!(page.item_count, 2);
    assert_eq!(page.total_count, 4);
    assert!(page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(
        page.members
            .iter()
            .map(|member| member.device_id.as_str())
            .collect::<Vec<_>>(),
        vec!["dev_admin", "dev_a"]
    );

    let empty_tail = runtime
        .list_workspace_member_page(workspace_id, 10, 2)
        .unwrap();
    assert_eq!(empty_tail.start_index, 4);
    assert_eq!(empty_tail.item_count, 0);
    assert_eq!(empty_tail.total_count, 4);
    assert!(empty_tail.has_more_before);
    assert!(!empty_tail.has_more_after);
    assert!(empty_tail.members.is_empty());
}

#[test]
fn runtime_pages_workspace_channels_for_desktop_sidebar() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Channel Page", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .create_channel(workspace_id.clone(), "alpha", false)
        .unwrap();
    let beta = runtime
        .create_channel(workspace_id.clone(), "beta", false)
        .unwrap();
    let gamma = runtime
        .create_channel(workspace_id.clone(), "gamma", false)
        .unwrap();
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(beta.channel_id.clone()),
            "beta latest",
        )
        .unwrap();
    runtime
        .edit_message(
            workspace_id.clone(),
            MessageId(sent.message_id),
            "beta edited",
        )
        .unwrap();

    let page = runtime
        .list_workspace_channel_page(workspace_id.clone(), 0, 2)
        .unwrap();

    assert_eq!(page.start_index, 0);
    assert_eq!(page.item_count, 2);
    assert_eq!(page.total_count, 4);
    assert!(!page.has_more_before);
    assert!(page.has_more_after);
    assert_eq!(page.channels[0].channel_id, beta.channel_id);
    assert_eq!(
        page.channels[0]
            .latest_activity
            .as_ref()
            .map(|activity| activity.preview.as_str()),
        Some("Edited: beta edited")
    );
    assert_eq!(page.channels[1].name, "alpha");

    let containing_page = runtime
        .list_workspace_channel_page_containing(
            workspace_id.clone(),
            ChannelId(gamma.channel_id.clone()),
            2,
        )
        .unwrap();
    assert_eq!(containing_page.start_index, 2);
    assert_eq!(containing_page.item_count, 2);
    assert_eq!(containing_page.total_count, 4);
    assert!(containing_page.has_more_before);
    assert!(!containing_page.has_more_after);
    assert_eq!(containing_page.channels[0].channel_id, gamma.channel_id);

    let gamma_sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(gamma.channel_id.clone()),
            "gamma search latest",
        )
        .unwrap();
    runtime
        .edit_message(
            workspace_id.clone(),
            MessageId(gamma_sent.message_id),
            "gamma search edited",
        )
        .unwrap();
    let channel_search = runtime
        .search_workspace_channels(workspace_id.clone(), "gam", 2)
        .unwrap();
    assert_eq!(channel_search.query, "gam");
    assert_eq!(channel_search.item_count, 1);
    assert_eq!(channel_search.total_count, 1);
    assert_eq!(channel_search.channels[0].channel_id, gamma.channel_id);
    assert_eq!(
        channel_search.channels[0]
            .latest_activity
            .as_ref()
            .map(|activity| activity.preview.as_str()),
        Some("Edited: gamma search edited")
    );

    let missing = runtime
        .list_workspace_channel_page_containing(
            workspace_id.clone(),
            ChannelId("chn_missing".to_owned()),
            2,
        )
        .unwrap_err();
    assert!(matches!(
        missing,
        RuntimeError::ChannelNotFound { channel_id, .. }
            if channel_id == ChannelId("chn_missing".to_owned())
    ));

    let empty_tail = runtime
        .list_workspace_channel_page(workspace_id, 10, 2)
        .unwrap();
    assert_eq!(empty_tail.start_index, 4);
    assert_eq!(empty_tail.item_count, 0);
    assert_eq!(empty_tail.total_count, 4);
    assert!(empty_tail.has_more_before);
    assert!(!empty_tail.has_more_after);
    assert!(empty_tail.channels.is_empty());
}

#[test]
fn runtime_caps_member_channel_and_channel_search_page_limits() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Runtime Page Caps", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let extra_count = MAX_WORKSPACE_CHANNEL_PAGE_ROWS + 2;
    let mut channel_ids = Vec::new();
    for index in 0..extra_count {
        let channel = runtime
            .create_channel(workspace_id.clone(), format!("channel-{index:03}"), false)
            .unwrap();
        channel_ids.push(channel.channel_id);
        runtime
            .invite_member(
                workspace_id.clone(),
                DeviceId(format!("dev_{index:03}")),
                WorkspaceRole::Member,
            )
            .unwrap();
    }

    let member_page = runtime
        .list_workspace_member_page(workspace_id.clone(), 0, usize::MAX)
        .unwrap();
    assert_eq!(member_page.start_index, 0);
    assert_eq!(member_page.item_count, MAX_WORKSPACE_MEMBER_PAGE_ROWS);
    assert_eq!(member_page.total_count, extra_count + 1);
    assert!(member_page.has_more_after);
    assert_eq!(member_page.members.len(), MAX_WORKSPACE_MEMBER_PAGE_ROWS);

    let member_tail = runtime
        .list_workspace_member_page(
            workspace_id.clone(),
            MAX_WORKSPACE_MEMBER_PAGE_ROWS,
            usize::MAX,
        )
        .unwrap();
    assert_eq!(member_tail.start_index, MAX_WORKSPACE_MEMBER_PAGE_ROWS);
    assert_eq!(member_tail.item_count, 3);
    assert_eq!(member_tail.total_count, extra_count + 1);
    assert!(!member_tail.has_more_after);

    let channel_page = runtime
        .list_workspace_channel_page(workspace_id.clone(), 0, usize::MAX)
        .unwrap();
    assert_eq!(channel_page.start_index, 0);
    assert_eq!(channel_page.item_count, MAX_WORKSPACE_CHANNEL_PAGE_ROWS);
    assert_eq!(channel_page.total_count, extra_count + 1);
    assert!(channel_page.has_more_after);
    assert_eq!(channel_page.channels.len(), MAX_WORKSPACE_CHANNEL_PAGE_ROWS);

    let target_channel_id = ChannelId(channel_ids[MAX_WORKSPACE_CHANNEL_PAGE_ROWS + 1].clone());
    let containing_page = runtime
        .list_workspace_channel_page_containing(
            workspace_id.clone(),
            target_channel_id.clone(),
            usize::MAX,
        )
        .unwrap();
    assert_eq!(containing_page.start_index, MAX_WORKSPACE_CHANNEL_PAGE_ROWS);
    assert_eq!(containing_page.item_count, 3);
    assert_eq!(containing_page.total_count, extra_count + 1);
    assert!(!containing_page.has_more_after);
    assert!(
        containing_page
            .channels
            .iter()
            .any(|channel| channel.channel_id == target_channel_id.0)
    );

    let channel_search = runtime
        .search_workspace_channels(workspace_id, "channel-", usize::MAX)
        .unwrap();
    assert_eq!(channel_search.item_count, MAX_WORKSPACE_CHANNEL_SEARCH_ROWS);
    assert_eq!(channel_search.total_count, extra_count);
    assert_eq!(
        channel_search.channels.len(),
        MAX_WORKSPACE_CHANNEL_SEARCH_ROWS
    );
}

#[test]
fn runtime_channel_search_skips_termless_queries_without_opening_local_keys() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let key_path = runtime.workspace_key_path(&workspace_id);
    assert!(key_path.exists());
    fs::remove_file(&key_path).unwrap();

    let search = runtime
        .search_workspace_channels(workspace_id.clone(), " \t--- ___ ", 10)
        .unwrap();

    assert_eq!(search.query, "--- ___");
    assert_eq!(search.item_count, 0);
    assert_eq!(search.total_count, 0);
    assert!(search.channels.is_empty());
    assert!(!key_path.exists());
}

#[test]
fn runtime_channel_search_rejects_oversized_query_before_opening_local_keys() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let key_path = runtime.workspace_key_path(&workspace_id);
    assert!(key_path.exists());
    fs::remove_file(&key_path).unwrap();
    let oversized_query = "q".repeat(SEARCH_QUERY_MAX_BYTES + 1);

    let error = runtime
        .search_workspace_channels(workspace_id, oversized_query, 10)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::SearchQueryTooLarge {
            actual_bytes,
            max_bytes
        } if actual_bytes == SEARCH_QUERY_MAX_BYTES + 1
            && max_bytes == SEARCH_QUERY_MAX_BYTES
    ));
    assert!(!key_path.exists());
}

#[test]
fn runtime_workspace_summary_ignores_invalid_self_contained_signature_events() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Summary Integrity", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let forged_channel_id = ChannelId::new();
    let mut forged_event = SignableEvent::new(
        workspace_id.clone(),
        None,
        runtime.identity.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: forged_channel_id,
            name: "forged".to_owned(),
            is_private: false,
        },
    );
    forged_event.parents = vec![EventId(created.channel_event_id.clone())];
    let mut forged = runtime.identity.sign_event(forged_event);
    forged.signature[0] ^= 1;
    runtime.store.append_event(&forged).unwrap();

    let summaries = runtime.list_workspaces().unwrap();
    let snapshot = runtime.workspace_snapshot(workspace_id).unwrap();

    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].name, "Summary Integrity");
    assert_eq!(summaries[0].channel_count, 1);
    assert_eq!(summaries[0].event_count, 3);
    assert_eq!(snapshot.channels.len(), 1);
    assert_eq!(snapshot.invalid_signatures.len(), 1);
}

#[test]
fn decrypted_runtime_snapshot_shows_plaintext_without_leaking_store() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "local plaintext view",
        )
        .unwrap();

    let placeholder = runtime.workspace_snapshot(workspace_id.clone()).unwrap();
    let decrypted = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();
    let events_json = serde_json::to_string(
        &runtime
            .workspace_events(&WorkspaceId(created.workspace_id))
            .unwrap(),
    )
    .unwrap();

    assert_eq!(placeholder.timeline[0].body, "Encrypted message");
    assert_eq!(decrypted.timeline[0].body, "local plaintext view");
    assert!(decrypted.timeline[0].encrypted);
    assert!(!events_json.contains("local plaintext view"));
}

#[test]
fn decrypted_latest_snapshot_skips_off_window_ciphertext() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Windowed Decrypt", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let workspace_key = WorkspaceKey::load(&runtime.workspace_key_path(&workspace_id)).unwrap();
    let stale_message_id = MessageId::new();
    let mut stale_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        runtime.identity.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: stale_message_id,
            sealed_markdown: SealedPayload {
                mode: PayloadEncryption::Aes256GcmSiv,
                key_id: workspace_key.key_id,
                nonce: vec![0; 12],
                aad: b"invalid sealed message aad".to_vec(),
                bytes: vec![0; 16],
            },
            attachments: Vec::new(),
        },
    );
    stale_message.parents = vec![EventId(created.channel_event_id)];
    let stale_message = runtime.identity.sign_event(stale_message);
    runtime.store.append_event(&stale_message).unwrap();
    runtime
        .send_message(workspace_id.clone(), channel_id, "visible latest")
        .unwrap();

    let latest = runtime
        .decrypted_workspace_snapshot_with_options(
            workspace_id.clone(),
            &WorkspaceSnapshotOptions::latest(1),
        )
        .unwrap();
    let full = runtime.decrypted_workspace_snapshot(workspace_id);

    assert_eq!(latest.timeline.len(), 1);
    assert_eq!(latest.timeline[0].body, "visible latest");
    assert_eq!(latest.timeline_window.total_count, 2);
    assert!(latest.timeline_window.has_more_before);
    assert!(matches!(
        full,
        Err(RuntimeError::Crypto(CryptoError::AssociatedDataMismatch))
    ));
}

#[test]
fn decrypted_channel_snapshot_windows_only_selected_channel() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Channel Windowed", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let general_id = ChannelId(created.channel_id);
    let beta = runtime
        .create_channel(workspace_id.clone(), "beta", false)
        .unwrap();
    let beta_id = ChannelId(beta.channel_id.clone());
    runtime
        .send_message(workspace_id.clone(), general_id.clone(), "general first")
        .unwrap();
    runtime
        .send_message(workspace_id.clone(), beta_id.clone(), "beta first")
        .unwrap();
    runtime
        .send_message(workspace_id.clone(), general_id.clone(), "general second")
        .unwrap();
    runtime
        .send_message(workspace_id.clone(), beta_id.clone(), "beta second")
        .unwrap();
    runtime
        .send_message(workspace_id.clone(), beta_id.clone(), "beta third")
        .unwrap();

    let latest = runtime
        .decrypted_workspace_channel_snapshot_latest(workspace_id.clone(), beta_id.clone(), 2)
        .unwrap();

    assert_eq!(
        latest.timeline_channel_id.as_deref(),
        Some(beta.channel_id.as_str())
    );
    assert_eq!(
        latest
            .timeline
            .iter()
            .map(|item| item.body.as_str())
            .collect::<Vec<_>>(),
        vec!["beta second", "beta third"]
    );
    assert_eq!(latest.timeline_window.start_index, 1);
    assert_eq!(latest.timeline_window.item_count, 2);
    assert_eq!(latest.timeline_window.total_count, 3);
    assert!(latest.timeline_window.has_more_before);
    assert!(!latest.timeline_window.has_more_after);

    let first_page = runtime
        .decrypted_workspace_channel_snapshot_window(workspace_id, beta_id, 0, 2)
        .unwrap();
    assert_eq!(
        first_page
            .timeline
            .iter()
            .map(|item| item.body.as_str())
            .collect::<Vec<_>>(),
        vec!["beta first", "beta second"]
    );
    assert!(!first_page.timeline_window.has_more_before);
    assert!(first_page.timeline_window.has_more_after);
}

#[test]
fn runtime_updates_signed_device_profile_for_timeline_authors() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let updated = runtime
        .update_device_profile(workspace_id.clone(), " Mira ")
        .unwrap();
    runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "profiled plaintext",
        )
        .unwrap();

    let events = runtime.workspace_events(&workspace_id).unwrap();
    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();

    assert_eq!(updated.display_name, "Mira");
    assert_eq!(updated.device_id, runtime.device_id().0);
    assert_eq!(snapshot.profiles[0].display_name, "Mira");
    assert_eq!(
        snapshot.timeline[0].author_display_name.as_deref(),
        Some("Mira")
    );
    assert!(matches!(
        &events[2].event.body,
        EventBody::DeviceProfileUpdated { display_name, .. } if display_name == "Mira"
    ));
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);
}

#[test]
fn avatar_profile_updates_are_atomic_idempotent_and_preserved_by_legacy_saves() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let avatar_id = "relay-v1:g03:p04:c05";

    let updated = runtime
        .update_device_profile_with_avatar(workspace_id.clone(), "Mira", avatar_id)
        .unwrap();
    assert_eq!(updated.avatar_id, avatar_id);
    let event_count = runtime.workspace_events(&workspace_id).unwrap().len();
    let repeated = runtime
        .update_device_profile_with_avatar(workspace_id.clone(), "Mira", avatar_id)
        .unwrap();
    assert_eq!(repeated.event_id, updated.event_id);
    assert_eq!(
        runtime.workspace_events(&workspace_id).unwrap().len(),
        event_count
    );

    let renamed = runtime
        .update_device_profile(workspace_id.clone(), "Mira Chen")
        .unwrap();
    assert_eq!(renamed.avatar_id, avatar_id);
    runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "avatar projection",
        )
        .unwrap();

    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert_eq!(snapshot.profiles[0].avatar_id, avatar_id);
    assert_eq!(snapshot.members[0].avatar_id, avatar_id);
    assert_eq!(snapshot.timeline[0].author_avatar_id, avatar_id);
    assert!(snapshot.timeline[0].can_edit);
    assert!(snapshot.timeline[0].can_delete);
    let search = runtime
        .search_workspace_messages(workspace_id, "projection")
        .unwrap();
    assert_eq!(search.hits[0].author_avatar_id, avatar_id);
}

#[test]
fn person_avatar_is_the_effective_member_avatar_and_survives_name_only_updates() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Chaft", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let avatar_id = "relay-v1:g06:p07:c08";

    let updated = runtime
        .update_local_person_profile_with_avatar(workspace_id.clone(), "Mira", avatar_id)
        .unwrap();
    assert_eq!(updated.avatar_id, avatar_id);
    let renamed = runtime
        .update_local_person_profile(workspace_id.clone(), "Mira Chen")
        .unwrap();
    assert_eq!(renamed.avatar_id, avatar_id);

    let snapshot = runtime.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert_eq!(snapshot.person_profiles[0].avatar_id, avatar_id);
    assert_eq!(snapshot.person_device_links[0].person_avatar_id, avatar_id);
    assert_eq!(snapshot.members[0].avatar_id, avatar_id);
}

#[test]
fn iroh_endpoint_secret_is_stable_per_device_and_domain_separated() {
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let first = LocalRuntime::open(first_dir.path(), None).unwrap();
    let endpoint_secret = first.iroh_endpoint_secret_key_bytes();
    let device_signing_secret = first.identity.signing_key_bytes();
    drop(first);

    let reopened = LocalRuntime::open(first_dir.path(), None).unwrap();
    let second = LocalRuntime::open(second_dir.path(), None).unwrap();

    assert_eq!(reopened.iroh_endpoint_secret_key_bytes(), endpoint_secret);
    assert_ne!(endpoint_secret, device_signing_secret);
    assert_ne!(second.iroh_endpoint_secret_key_bytes(), endpoint_secret);
}
