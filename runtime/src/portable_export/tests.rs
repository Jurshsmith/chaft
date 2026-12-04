#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]
use std::io::{Read, Write};

use chaft_crypto::{PayloadEncryption, SealedPayload};
use chaft_types::{DeviceId, SignableEvent, WorkspaceRole};
use serde_json::json;
use tempfile::tempdir;
use zip::ZipArchive;

use super::*;

#[test]
fn safe_components_never_create_archive_paths() {
    assert_eq!(safe_component("../../A room", "room", 64), "a-room");
    assert_eq!(safe_component(" \\ / ", "attachment", 64), "attachment");
    assert!(
        !attachment_archive_path(
            &ChannelId("../channel".to_owned()),
            &MessageId("../message".to_owned()),
            0,
            &AttachmentRef {
                blob_hash: "a".repeat(64),
                media_type: "text/plain".to_owned(),
                byte_len: 1,
                display_name: "../../secret.txt".to_owned(),
                attachment_id: String::new(),
                encryption: None,
            },
        )
        .contains("..")
    );
}

#[test]
fn attachment_export_ids_and_paths_do_not_trust_source_ids() {
    let channel_id = ChannelId("channel".to_owned());
    let first_message_id = MessageId("first-message".to_owned());
    let second_message_id = MessageId("second-message".to_owned());
    let attachment = AttachmentRef {
        blob_hash: "a".repeat(64),
        media_type: "application/pdf".to_owned(),
        byte_len: 1,
        display_name: "Quarterly report.pdf".to_owned(),
        attachment_id: "duplicated-source-id".to_owned(),
        encryption: None,
    };

    let first_id = portable_attachment_id(&channel_id, &first_message_id, 0);
    let second_id = portable_attachment_id(&channel_id, &second_message_id, 0);
    let first_path = attachment_archive_path(&channel_id, &first_message_id, 0, &attachment);
    let second_path = attachment_archive_path(&channel_id, &second_message_id, 0, &attachment);

    assert_ne!(first_id, second_id);
    assert!(first_id.starts_with("att_"));
    assert_eq!(first_id.len(), 68);
    assert_ne!(first_path, second_path);
    assert!(first_path.ends_with("quarterly-report.pdf"));
}

#[test]
fn archive_builder_rejects_duplicate_and_reserved_entries() {
    let output_dir = tempdir().unwrap();
    let output_path = output_dir.path().join("duplicate.zip");
    let file = fs::File::create(&output_path).unwrap();
    let mut archive = ArchiveBuilder::new(file);
    archive
        .write_bytes("data/messages.jsonl", b"first", CompressionMethod::Stored)
        .unwrap();

    let duplicate = archive
        .write_bytes("data/messages.jsonl", b"second", CompressionMethod::Stored)
        .unwrap_err();
    assert!(matches!(
        duplicate,
        RuntimeError::Io(error) if error.kind() == std::io::ErrorKind::InvalidData
    ));
    let reserved = archive
        .write_bytes("SHA256SUMS", b"forged", CompressionMethod::Stored)
        .unwrap_err();
    assert!(matches!(
        reserved,
        RuntimeError::Io(error) if error.kind() == std::io::ErrorKind::InvalidData
    ));
    archive.finish().unwrap();

    assert_eq!(
        archive_entry_names(&output_path)
            .iter()
            .filter(|name| name.as_str() == "data/messages.jsonl")
            .count(),
        1
    );
}

#[test]
fn html_escaping_blocks_markup_and_attribute_injection() {
    assert_eq!(
        html_escape("<script data-x=\"1\">'&"),
        "&lt;script data-x=&quot;1&quot;&gt;&#39;&amp;"
    );
}

#[test]
fn event_inventory_fingerprint_covers_content_and_ignores_row_order() {
    let runtime_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Fingerprint", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let events = runtime.workspace_events(&workspace_id).unwrap();
    let mut reversed = events.clone();
    reversed.reverse();
    let mut changed = events.clone();
    let EventBody::WorkspaceCreated { name } = &mut changed[0].event.body else {
        panic!("first event should create the workspace");
    };
    *name = "Same id, changed content".to_owned();

    assert_eq!(
        event_inventory_fingerprint(&events).unwrap(),
        event_inventory_fingerprint(&reversed).unwrap()
    );
    assert_ne!(
        event_inventory_fingerprint(&events).unwrap(),
        event_inventory_fingerprint(&changed).unwrap()
    );
}

#[test]
fn unresolved_message_events_are_not_treated_as_workspace_scoped() {
    let state = WorkspaceState::new(WorkspaceId("wrk_scope_test".to_owned()));
    assert_eq!(
        portable_event_body_scope(
            &EventBody::MessageDeleted {
                message_id: MessageId("msg_orphan".to_owned()),
            },
            &state,
        ),
        PortableEventScope::UnresolvedChannel
    );
    assert_eq!(
        portable_event_body_scope(
            &EventBody::WorkspaceCreated {
                name: "Workspace".to_owned(),
            },
            &state,
        ),
        PortableEventScope::Workspace
    );
}

#[test]
fn channel_event_scope_reconciliation_fails_closed() {
    let runtime_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Scope", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let public_channel_id = ChannelId(created.channel_id);
    let reader_device_id = DeviceId("dev_scope_reader".to_owned());
    runtime
        .invite_member(
            workspace_id.clone(),
            reader_device_id.clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let private = runtime
        .create_channel(workspace_id.clone(), "private", true)
        .unwrap();
    let private_channel_id = ChannelId(private.channel_id);
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            private_channel_id.clone(),
            "private body",
        )
        .unwrap();
    let message_id = MessageId(sent.message_id);
    let context = runtime.workspace_write_context(&workspace_id).unwrap();
    let signed_reaction = |channel_id| {
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            channel_id,
            runtime.device_id().clone(),
            EventBody::ReactionAdded {
                message_id: message_id.clone(),
                reaction: "+1".to_owned(),
            },
        );
        event.parents = context.head_event_ids.clone();
        runtime.identity.sign_event(event)
    };
    let matching = signed_reaction(Some(private_channel_id.clone()));
    let mismatched = signed_reaction(Some(public_channel_id.clone()));
    let missing_envelope = signed_reaction(None);
    let unexpected_workspace_envelope = runtime.identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(public_channel_id),
        runtime.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "unexpected".to_owned(),
        },
    ));

    let events = runtime.workspace_events(&workspace_id).unwrap();
    let verified = crate::verified_local_events_for_runtime(&events);
    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&verified).unwrap();

    assert_eq!(
        portable_event_scope(&matching, &state),
        PortableEventScope::Channel(private_channel_id)
    );
    assert_eq!(
        portable_event_scope(&mismatched, &state),
        PortableEventScope::UnresolvedChannel
    );
    assert_eq!(
        portable_event_scope(&missing_envelope, &state),
        PortableEventScope::UnresolvedChannel
    );
    assert_eq!(
        portable_event_scope(&unexpected_workspace_envelope, &state),
        PortableEventScope::UnresolvedChannel
    );

    let base =
        authorized_event_inventory_fingerprint(&events, &workspace_id, &reader_device_id).unwrap();
    for malformed in [mismatched, missing_envelope] {
        let mut with_malformed = events.clone();
        with_malformed.push(malformed);
        assert_eq!(
            authorized_event_inventory_fingerprint(
                &with_malformed,
                &workspace_id,
                &reader_device_id,
            )
            .unwrap(),
            base
        );
    }
}

#[test]
fn portable_format_fixtures_preserve_v1_and_validate_v2_dispatch() {
    let schema = portable_export_json_schema();
    let legacy = serde_json::from_str::<serde_json::Value>(include_str!(
        "../../tests/fixtures/portable-workspace-v1.json"
    ))
    .unwrap();
    let current = serde_json::from_str::<serde_json::Value>(include_str!(
        "../../tests/fixtures/portable-workspace-v2.json"
    ))
    .unwrap();

    assert_eq!(legacy["manifest"]["schemaVersion"], 1);
    assert_eq!(legacy["manifest"]["kind"], "chaft.portable-workspace.v1");
    assert!(legacy["manifest"]["completeness"]["corruptEventCount"].is_number());
    assert_eq!(
        legacy["attachments"][0]["attachmentId"],
        "legacy_fixture_attachment"
    );
    assert!(legacy["attachments"][0].get("sourceAttachmentId").is_none());
    assert!(legacy["members"][0].get("actorId").is_none());

    assert_eq!(current["manifest"]["schemaVersion"], 2);
    assert_eq!(current["manifest"]["kind"], PORTABLE_EXPORT_KIND);
    assert_matches_portable_schema(&schema, None, &current["manifest"]);
    assert_matches_portable_schema(&schema, Some("workspace"), &current["workspace"]);
    assert_matches_portable_schema(&schema, Some("completeness"), &current["completeness"]);
    for (collection, definition) in [
        ("channels", "channel"),
        ("members", "member"),
        ("messages", "message"),
        ("attachments", "attachment"),
    ] {
        for record in current[collection].as_array().unwrap() {
            assert_matches_portable_schema(&schema, Some(definition), record);
        }
    }
}

#[test]
fn portable_archive_contains_readable_and_structured_records() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Export <Team>", "general")
        .unwrap();
    let sent = runtime
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id.clone()),
            "Hello <script>alert(1)</script>",
        )
        .unwrap();
    runtime
        .add_reaction(
            WorkspaceId(created.workspace_id.clone()),
            MessageId(sent.message_id),
            "+1",
        )
        .unwrap();
    let output_path = output_dir.path().join("workspace.zip");

    let report = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id), &output_path)
        .unwrap();

    assert_eq!(report.schema_version, 2);
    assert_eq!(report.kind, PORTABLE_EXPORT_KIND);
    assert_eq!(report.message_count, 1);
    assert_eq!(report.warning_count, 0);
    assert!(report.archive_bytes > 0);
    assert_eq!(report.archive_sha256.len(), 64);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&output_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let file = fs::File::open(&output_path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    for required in [
        "index.html",
        "manifest.json",
        "completeness.json",
        "SHA256SUMS",
        "data/workspace.json",
        "data/channels.jsonl",
        "data/members.jsonl",
        "data/messages.jsonl",
        "data/attachments.jsonl",
        PORTABLE_EXPORT_SCHEMA_PATH,
    ] {
        let entry = archive
            .by_name(required)
            .unwrap_or_else(|_| panic!("missing {required}"));
        assert_eq!(entry.unix_mode().unwrap() & 0o777, 0o600);
    }

    let mut index = String::new();
    archive
        .by_name("index.html")
        .unwrap()
        .read_to_string(&mut index)
        .unwrap();
    assert!(index.contains("Export &lt;Team&gt;"));
    assert!(!index.contains("<script>"));

    let mut messages = String::new();
    archive
        .by_name("data/messages.jsonl")
        .unwrap()
        .read_to_string(&mut messages)
        .unwrap();
    let row = serde_json::from_str::<serde_json::Value>(messages.trim()).unwrap();
    assert_eq!(row["markdown"], "Hello <script>alert(1)</script>");
    assert_eq!(row["bodyState"], "available");
    assert_eq!(row["author"]["actorKind"], "device");
    assert_eq!(row["author"]["actorId"], runtime.device_id().0.as_str());
    assert_eq!(row["reactions"][0]["value"], "+1");
    assert_eq!(row["reactions"][0]["count"], 1);
    assert_eq!(
        row["reactions"][0]["actorDeviceIds"][0],
        runtime.device_id().0.as_str()
    );

    let member = serde_json::from_str::<serde_json::Value>(
        String::from_utf8(read_zip_entry(&output_path, "data/members.jsonl"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(member["actorKind"], "device");
    assert_eq!(member["actorId"], runtime.device_id().0.as_str());
    assert_eq!(member["role"], "owner");
    assert_eq!(member["active"], true);

    let manifest =
        serde_json::from_slice::<serde_json::Value>(&read_zip_entry(&output_path, "manifest.json"))
            .unwrap();
    assert_eq!(
        manifest["selection"]["coverageScope"],
        "local_device_snapshot"
    );
    assert_eq!(manifest["selection"]["syncCompleteness"], "not_assessed");
    assert!(manifest["completeness"]["corruptEventCount"].is_null());
    assert_eq!(
        manifest["completeness"]["storageIntegrityAssessment"],
        "not_assessed_for_privacy"
    );

    let schema = serde_json::from_slice::<serde_json::Value>(&read_zip_entry(
        &output_path,
        PORTABLE_EXPORT_SCHEMA_PATH,
    ))
    .unwrap();
    assert_eq!(
        schema["$defs"]["attachment"]["properties"]["sourceAttachmentId"]["type"],
        json!(["string", "null"])
    );
    assert_eq!(
        schema["properties"]["selection"]["properties"]["coverageScope"]["const"],
        "local_device_snapshot"
    );
    jsonschema::draft202012::meta::validate(&schema)
        .expect("portable export schema must satisfy the Draft 2020-12 meta-schema");
    assert_matches_portable_schema(&schema, None, &manifest);
    let workspace = serde_json::from_slice::<serde_json::Value>(&read_zip_entry(
        &output_path,
        "data/workspace.json",
    ))
    .unwrap();
    assert_matches_portable_schema(&schema, Some("workspace"), &workspace);
    let completeness = serde_json::from_slice::<serde_json::Value>(&read_zip_entry(
        &output_path,
        "completeness.json",
    ))
    .unwrap();
    assert_matches_portable_schema(&schema, Some("completeness"), &completeness);
    for (entry, definition) in [
        ("data/channels.jsonl", "channel"),
        ("data/members.jsonl", "member"),
        ("data/messages.jsonl", "message"),
        ("data/attachments.jsonl", "attachment"),
    ] {
        let rows = String::from_utf8(read_zip_entry(&output_path, entry)).unwrap();
        for row in rows.lines() {
            let value = serde_json::from_str::<serde_json::Value>(row).unwrap();
            assert_matches_portable_schema(&schema, Some(definition), &value);
        }
    }

    let checksums = read_zip_entry(&output_path, "SHA256SUMS");
    let checksums = String::from_utf8(checksums).unwrap();
    for line in checksums.lines() {
        let (expected, path) = line.split_once("  ").expect("strict sha256sum row");
        assert_eq!(expected.len(), 64);
        assert!(expected.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(!path.contains("  #"));
        assert_eq!(sha256_bytes(&read_zip_entry(&output_path, path)), expected);
    }
}

#[test]
fn readable_archive_applies_private_scope_options_and_preserves_legacy_defaults() {
    let runtime_dir = tempdir().unwrap();
    let participant_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let participant = LocalRuntime::open(participant_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Scope", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    runtime
        .invite_member(
            workspace_id.clone(),
            participant.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let direct = runtime
        .create_direct_message_channel(
            workspace_id.clone(),
            "Private conversation",
            participant.device_id().clone(),
        )
        .unwrap();
    for (channel, caption, file_name) in [
        (created.channel_id, "Public room caption", "room-proof.txt"),
        (
            direct.channel_id,
            "Direct message caption",
            "direct-proof.txt",
        ),
    ] {
        let path = output_dir.path().join(file_name);
        fs::write(&path, format!("{file_name} content")).unwrap();
        runtime
            .send_message_with_attachment_file(
                workspace_id.clone(),
                ChannelId(channel),
                caption,
                &path,
                "text/plain",
            )
            .unwrap();
    }

    for (file_name, directs, files) in [
        ("legacy.zip", true, true),
        ("rooms.zip", false, false),
        ("messages.zip", true, false),
        ("room-files.zip", false, true),
    ] {
        let path = output_dir.path().join(file_name);
        let report = if file_name == "legacy.zip" {
            runtime.export_portable_workspace_archive(workspace_id.clone(), &path)
        } else {
            runtime.export_portable_workspace_archive_with_options(
                workspace_id.clone(),
                &path,
                PortableWorkspaceExportOptions {
                    include_direct_messages: directs,
                    include_attachments: files,
                },
            )
        }
        .unwrap();

        let channel_count = 1 + usize::from(directs);
        assert_eq!(report.channel_count, channel_count);
        assert_eq!(report.message_count, channel_count);
        assert_eq!(report.attachment_count, channel_count * usize::from(files));
        assert_eq!(report.included_attachment_count, report.attachment_count);
        assert_eq!(report.missing_attachment_count, 0);
        let manifest: serde_json::Value =
            serde_json::from_slice(&read_zip_entry(&path, "manifest.json")).unwrap();
        assert_eq!(manifest["selection"]["includesDirectMessages"], directs);
        assert_eq!(manifest["selection"]["includesAttachments"], files);
        let entries = archive_entry_names(&path);
        let channels = String::from_utf8(read_zip_entry(&path, "data/channels.jsonl")).unwrap();
        let messages = String::from_utf8(read_zip_entry(&path, "data/messages.jsonl")).unwrap();
        let attachments =
            String::from_utf8(read_zip_entry(&path, "data/attachments.jsonl")).unwrap();
        let index = String::from_utf8(read_zip_entry(&path, "index.html")).unwrap();
        assert!(messages.contains("Public room caption"));
        assert_eq!(channels.contains("Private conversation"), directs);
        assert_eq!(messages.contains("Direct message caption"), directs);
        assert_eq!(index.contains("Private conversation"), directs);
        assert_eq!(attachments.contains("room-proof.txt"), files);
        assert_eq!(attachments.contains("direct-proof.txt"), directs && files);
        assert_eq!(entries.iter().any(|name| name.starts_with("files/")), files);
        if !files {
            assert!(attachments.is_empty());
            for message in messages.lines() {
                let row: serde_json::Value = serde_json::from_str(message).unwrap();
                assert_eq!(row["attachmentIds"], json!([]));
            }
        }
    }
}

#[test]
fn portable_export_does_not_overwrite_an_existing_destination() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime.create_workspace("No clobber", "general").unwrap();
    let output_path = output_dir.path().join("workspace.zip");
    fs::write(&output_path, b"keep this file").unwrap();

    let error = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id.clone()), &output_path)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::Io(error) if error.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(fs::read(&output_path).unwrap(), b"keep this file");
    assert!(fs::read_dir(output_dir.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp.")
    }));
}

#[test]
fn portable_export_final_publish_does_not_clobber_a_raced_destination() {
    let output_dir = tempdir().unwrap();
    let output_path = fs::canonicalize(output_dir.path())
        .unwrap()
        .join("workspace.zip");
    let (publication, mut temp_file) = create_portable_export_temp_file(&output_path).unwrap();
    temp_file.write_all(b"new archive").unwrap();
    temp_file.sync_all().unwrap();
    fs::write(&output_path, b"file created while export was running").unwrap();

    #[cfg(unix)]
    let error = publication.publish(&temp_file).unwrap_err();
    #[cfg(not(unix))]
    let error = {
        drop(temp_file);
        publication.publish().unwrap_err()
    };

    assert!(matches!(
        error,
        RuntimeError::Io(error) if error.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(
        fs::read(&output_path).unwrap(),
        b"file created while export was running"
    );
    publication.cleanup_temp().unwrap();
    assert!(fs::read_dir(output_dir.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp.")
    }));
}

#[cfg(unix)]
#[test]
fn portable_export_rejects_replaced_parent_directory_before_publish() {
    let root = tempdir().unwrap();
    let original_parent = root.path().join("destination");
    let moved_parent = root.path().join("original-destination");
    fs::create_dir(&original_parent).unwrap();
    let output_path = fs::canonicalize(&original_parent)
        .unwrap()
        .join("workspace.zip");
    let (publication, mut temp_file) = create_portable_export_temp_file(&output_path).unwrap();
    temp_file.write_all(b"completed archive").unwrap();
    temp_file.sync_all().unwrap();
    let temp_name = publication.temp_name.clone();

    fs::rename(&original_parent, &moved_parent).unwrap();
    fs::create_dir(&original_parent).unwrap();
    fs::write(original_parent.join(&temp_name), b"substitute").unwrap();

    let error = publication.publish(&temp_file).unwrap_err();
    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationUnsafe
    ));
    assert!(!original_parent.join("workspace.zip").exists());
    assert!(!moved_parent.join("workspace.zip").exists());

    publication.cleanup_temp().unwrap();
    assert!(!moved_parent.join(&temp_name).exists());
    assert_eq!(
        fs::read(original_parent.join(&temp_name)).unwrap(),
        b"substitute"
    );
}

#[cfg(unix)]
#[test]
fn portable_export_rejects_substituted_temp_file_before_publish() {
    let output_dir = tempdir().unwrap();
    let output_path = fs::canonicalize(output_dir.path())
        .unwrap()
        .join("workspace.zip");
    let (publication, mut temp_file) = create_portable_export_temp_file(&output_path).unwrap();
    temp_file.write_all(b"completed archive").unwrap();
    temp_file.sync_all().unwrap();
    let temp_path = output_dir.path().join(&publication.temp_name);
    fs::remove_file(&temp_path).unwrap();
    fs::write(&temp_path, b"substitute").unwrap();

    let error = publication.publish(&temp_file).unwrap_err();
    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationUnsafe
    ));
    assert!(!output_path.exists());
    assert!(matches!(
        publication.cleanup_temp().unwrap_err(),
        RuntimeError::PortableExportDestinationUnsafe
    ));
    assert_eq!(fs::read(temp_path).unwrap(), b"substitute");
}

#[cfg(unix)]
#[test]
fn portable_export_rejects_ancestor_redirect_before_parent_open() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let selected_ancestor = root.path().join("selected");
    let selected_parent = selected_ancestor.join("destination");
    let moved_ancestor = root.path().join("moved-selected");
    let redirected_ancestor = root.path().join("redirected");
    let redirected_parent = redirected_ancestor.join("destination");
    fs::create_dir_all(&selected_parent).unwrap();
    fs::create_dir_all(&redirected_parent).unwrap();
    let validated_output = fs::canonicalize(&selected_parent)
        .unwrap()
        .join("workspace.zip");

    fs::rename(&selected_ancestor, &moved_ancestor).unwrap();
    symlink(&redirected_ancestor, &selected_ancestor).unwrap();

    let error = match create_portable_export_temp_file(&validated_output) {
        Ok(_) => panic!("redirected ancestor must not receive an export temporary file"),
        Err(error) => error,
    };
    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationUnsafe
    ));
    assert!(fs::read_dir(&redirected_parent).unwrap().next().is_none());
    assert!(
        fs::read_dir(moved_ancestor.join("destination"))
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn portable_export_rejects_runtime_owned_destinations() {
    let runtime_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Runtime destination", "general")
        .unwrap();
    let output_path = runtime_dir.path().join("workspace.zip");

    let error = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id.clone()), &output_path)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationInsideRuntime
    ));
    assert!(!output_path.exists());

    let nested_parent = runtime_dir.path().join("must-not-be-created");
    let nested_output = nested_parent.join("workspace.zip");
    let error = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id), &nested_output)
        .unwrap_err();
    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationInsideRuntime
    ));
    assert!(!nested_parent.exists());
}

#[test]
fn portable_export_rejects_an_external_runtime_identity_path() {
    let runtime_dir = tempdir().unwrap();
    let identity_dir = tempdir().unwrap();
    let identity_path = identity_dir.path().join("external-device.json");
    let runtime = LocalRuntime::open(runtime_dir.path(), Some(identity_path.clone())).unwrap();
    let created = runtime
        .create_workspace("External identity", "general")
        .unwrap();

    let error = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id), &identity_path)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationInsideRuntime
    ));
    assert!(identity_path.exists());
}

#[cfg(unix)]
#[test]
fn portable_export_rejects_a_symbolic_link_destination() {
    use std::os::unix::fs::symlink;

    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Symlink destination", "general")
        .unwrap();
    let target_path = output_dir.path().join("target.zip");
    let output_path = output_dir.path().join("workspace.zip");
    symlink(&target_path, &output_path).unwrap();

    let error = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id), &output_path)
        .unwrap_err();

    assert!(matches!(
        error,
        RuntimeError::PortableExportDestinationUnsafe
    ));
    assert!(!target_path.exists());
}

#[cfg(unix)]
#[test]
fn portable_export_uses_the_resolved_parent_for_archive_creation() {
    use std::os::unix::fs::symlink;

    let runtime_dir = tempdir().unwrap();
    let output_root = tempdir().unwrap();
    let real_parent = output_root.path().join("real");
    let linked_parent = output_root.path().join("linked");
    fs::create_dir(&real_parent).unwrap();
    symlink(&real_parent, &linked_parent).unwrap();
    let requested_path = linked_parent.join("workspace.zip");
    let resolved_path = fs::canonicalize(&real_parent)
        .unwrap()
        .join("workspace.zip");
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Resolved destination", "general")
        .unwrap();

    let report = runtime
        .export_portable_workspace_archive(WorkspaceId(created.workspace_id), &requested_path)
        .unwrap();

    assert_eq!(PathBuf::from(report.output_path), requested_path);
    assert!(resolved_path.exists());
    assert!(archive_entry_names(&resolved_path).contains(&"manifest.json".to_owned()));
}

#[test]
fn deleted_attachment_metadata_is_retained_without_plaintext() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Deleted attachment", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let input_path = output_dir.path().join("private-note.txt");
    fs::write(&input_path, b"must not survive deletion").unwrap();
    let sent = runtime
        .send_message_with_attachment_file(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "deleted file",
            &input_path,
            "text/plain",
        )
        .unwrap();
    runtime
        .delete_message(workspace_id.clone(), MessageId(sent.message_id))
        .unwrap();
    let output_path = output_dir.path().join("deleted.zip");

    let report = runtime
        .export_portable_workspace_archive(workspace_id, &output_path)
        .unwrap();

    assert_eq!(report.attachment_count, 1);
    assert_eq!(report.included_attachment_count, 0);
    assert_eq!(report.missing_attachment_count, 0);
    let attachments =
        String::from_utf8(read_zip_entry(&output_path, "data/attachments.jsonl")).unwrap();
    let record = serde_json::from_str::<serde_json::Value>(attachments.trim()).unwrap();
    assert_eq!(record["availability"], "excluded_deleted");
    assert!(record["archivePath"].is_null());
    assert!(record["plaintextSha256"].is_null());
    assert!(
        archive_entry_names(&output_path)
            .iter()
            .all(|name| !name.starts_with("files/"))
    );
}

#[test]
fn duplicate_source_attachment_ids_remain_distinct_in_export() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Duplicate source attachments", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let context = runtime.workspace_write_context(&workspace_id).unwrap();
    let message_id = MessageId::new();
    let duplicate_source_id = "legacy-attachment-id";
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        runtime.device_id().clone(),
        EventBody::MessageCreated {
            message_id: message_id.clone(),
            markdown: "two legacy attachments".to_owned(),
            attachments: vec![
                AttachmentRef {
                    blob_hash: "a".repeat(64),
                    media_type: "text/plain".to_owned(),
                    byte_len: 1,
                    display_name: "first.txt".to_owned(),
                    attachment_id: duplicate_source_id.to_owned(),
                    encryption: None,
                },
                AttachmentRef {
                    blob_hash: "b".repeat(64),
                    media_type: "text/plain".to_owned(),
                    byte_len: 1,
                    display_name: "second.txt".to_owned(),
                    attachment_id: duplicate_source_id.to_owned(),
                    encryption: None,
                },
            ],
        },
    );
    message.parents = context.head_event_ids.clone();
    runtime
        .sign_authorize_and_append_with_history(message, &context.events)
        .unwrap();
    let output_path = output_dir.path().join("duplicate-source-ids.zip");

    let report = runtime
        .export_portable_workspace_archive(workspace_id, &output_path)
        .unwrap();

    assert_eq!(report.attachment_count, 2);
    assert_eq!(report.missing_attachment_count, 2);
    let attachments =
        String::from_utf8(read_zip_entry(&output_path, "data/attachments.jsonl")).unwrap();
    let rows = attachments
        .lines()
        .map(|row| serde_json::from_str::<serde_json::Value>(row).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["sourceAttachmentId"], duplicate_source_id);
    assert_eq!(rows[1]["sourceAttachmentId"], duplicate_source_id);
    assert_ne!(rows[0]["attachmentId"], rows[1]["attachmentId"]);

    let messages = String::from_utf8(read_zip_entry(&output_path, "data/messages.jsonl")).unwrap();
    let row = serde_json::from_str::<serde_json::Value>(messages.trim()).unwrap();
    assert_eq!(row["messageId"], message_id.0);
    assert_eq!(row["attachmentIds"].as_array().unwrap().len(), 2);
    assert_ne!(row["attachmentIds"][0], row["attachmentIds"][1]);
}

#[test]
fn corrupt_encrypted_message_body_becomes_a_completeness_warning() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Corrupt body export", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let context = runtime.workspace_write_context(&workspace_id).unwrap();
    let content_key = runtime
        .content_key_for_local_write_in_state(
            &workspace_id,
            &channel_id,
            &context.state,
            &context.events,
        )
        .unwrap();
    let message_id = MessageId::new();
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        runtime.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: SealedPayload {
                mode: PayloadEncryption::Aes256GcmSiv,
                key_id: content_key.key_id().to_owned(),
                nonce: vec![0; 12],
                aad: Vec::new(),
                bytes: b"not authenticated ciphertext".to_vec(),
            },
            attachments: Vec::new(),
        },
    );
    message.parents = context.head_event_ids.clone();
    runtime
        .sign_authorize_and_append_with_history(message, &context.events)
        .unwrap();
    let output_path = output_dir.path().join("corrupt-body.zip");

    let report = runtime
        .export_portable_workspace_archive(workspace_id, &output_path)
        .unwrap();

    assert_eq!(report.message_count, 1);
    assert_eq!(report.unavailable_message_body_count, 1);
    let messages = String::from_utf8(read_zip_entry(&output_path, "data/messages.jsonl")).unwrap();
    let message = serde_json::from_str::<serde_json::Value>(messages.trim()).unwrap();
    assert_eq!(message["messageId"], message_id.0);
    assert_eq!(message["bodyState"], "unavailable_encrypted");
    assert_eq!(message["markdown"], "");
    let completeness = serde_json::from_slice::<serde_json::Value>(&read_zip_entry(
        &output_path,
        "completeness.json",
    ))
    .unwrap();
    assert_eq!(
        completeness["unavailableMessageBodies"][0]["reason"],
        "decryption_failed"
    );
}

#[test]
fn unattributable_corrupt_rows_do_not_leak_through_export_diagnostics() {
    let runtime_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Private diagnostics", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let connection = rusqlite::Connection::open(runtime.event_store_path()).unwrap();
    connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7)
            ",
            rusqlite::params![
                "evt_unattributable_corrupt_export_row",
                workspace_id.0.as_str(),
                "dev_corrupt",
                1_i64,
                0_i64,
                1_i64,
                b"not valid signed event json".as_slice()
            ],
        )
        .unwrap();
    drop(connection);
    assert_eq!(
        runtime
            .workspace_storage_health(workspace_id.clone())
            .unwrap()
            .corrupt_event_count,
        1
    );
    let output_path = output_dir.path().join("private-diagnostics.zip");

    let report = runtime
        .export_portable_workspace_archive(workspace_id, &output_path)
        .unwrap();

    assert_eq!(report.corrupt_event_count, None);
    let completeness = serde_json::from_slice::<serde_json::Value>(&read_zip_entry(
        &output_path,
        "completeness.json",
    ))
    .unwrap();
    assert!(completeness["corruptEventCount"].is_null());
    assert_eq!(
        completeness["storageIntegrityAssessment"],
        "not_assessed_for_privacy"
    );
    assert!(
        completeness["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|warning| warning["code"] != "corrupt_events")
    );
}

#[test]
fn removed_message_and_reaction_actors_remain_in_member_directory() {
    let alice_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Actor history", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let bob_device_id = bob.device_id().clone();

    alice
        .invite_member(
            workspace_id.clone(),
            bob_device_id.clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let workspace_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }
    bob.import_workspace_key(workspace_key).unwrap();
    let sent = bob
        .send_message(
            workspace_id.clone(),
            channel_id,
            "message from a former member",
        )
        .unwrap();
    bob.add_reaction(
        workspace_id.clone(),
        MessageId(sent.message_id.clone()),
        "+1",
    )
    .unwrap();
    for event in bob.workspace_events(&workspace_id).unwrap() {
        alice.store.append_event(&event).unwrap();
    }
    alice
        .remove_member(workspace_id.clone(), bob_device_id.clone())
        .unwrap();

    let output_path = output_dir.path().join("removed-actor.zip");
    alice
        .export_portable_workspace_archive(workspace_id, &output_path)
        .unwrap();
    let members = String::from_utf8(read_zip_entry(&output_path, "data/members.jsonl"))
        .unwrap()
        .lines()
        .map(|row| serde_json::from_str::<serde_json::Value>(row).unwrap())
        .collect::<Vec<_>>();
    let messages = String::from_utf8(read_zip_entry(&output_path, "data/messages.jsonl"))
        .unwrap()
        .lines()
        .map(|row| serde_json::from_str::<serde_json::Value>(row).unwrap())
        .collect::<Vec<_>>();

    let former_member = members
        .iter()
        .find(|member| member["deviceId"] == bob_device_id.0)
        .expect("former message author remains in actor directory");
    assert_eq!(former_member["role"], "member");
    assert_eq!(former_member["active"], false);

    let message = messages
        .iter()
        .find(|message| message["messageId"] == sent.message_id)
        .unwrap();
    assert_eq!(message["author"]["deviceId"], bob_device_id.0);
    assert_eq!(
        message["reactions"][0]["actorDeviceIds"][0],
        bob_device_id.0
    );

    let directory_device_ids = members
        .iter()
        .map(|member| member["deviceId"].as_str().unwrap())
        .collect::<HashSet<_>>();
    for message in &messages {
        assert!(directory_device_ids.contains(message["author"]["deviceId"].as_str().unwrap()));
        for actor_device_id in message["reactions"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|reaction| reaction["actorDeviceIds"].as_array().unwrap())
        {
            assert!(directory_device_ids.contains(actor_device_id.as_str().unwrap()));
        }
    }
}

#[test]
fn unreadable_private_channel_inventory_is_absent_from_export() {
    let alice_dir = tempdir().unwrap();
    let bob_dir = tempdir().unwrap();
    let output_dir = tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Authorized export", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }

    let before_path = output_dir.path().join("before.zip");
    bob.export_portable_workspace_archive(workspace_id.clone(), &before_path)
        .unwrap();
    let before_manifest =
        serde_json::from_slice::<serde_json::Value>(&read_zip_entry(&before_path, "manifest.json"))
            .unwrap();

    let private = alice
        .create_channel(workspace_id.clone(), "acquisition-secret", true)
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            ChannelId(private.channel_id.clone()),
            "confidential-target.example",
        )
        .unwrap();
    for event in alice.workspace_events(&workspace_id).unwrap() {
        bob.store.append_event(&event).unwrap();
    }

    let after_path = output_dir.path().join("after.zip");
    let report = bob
        .export_portable_workspace_archive(workspace_id, &after_path)
        .unwrap();
    let after_manifest =
        serde_json::from_slice::<serde_json::Value>(&read_zip_entry(&after_path, "manifest.json"))
            .unwrap();

    assert_eq!(report.channel_count, 1);
    assert_eq!(report.message_count, 0);
    for field in [
        "acceptedEventCount",
        "parseableEventCount",
        "appliedEventCount",
        "eventInventoryBlake3",
        "causalFrontierEventIds",
    ] {
        assert_eq!(
            before_manifest["cutoff"][field],
            after_manifest["cutoff"][field]
        );
    }
    let archive_text = archive_entry_names(&after_path)
        .into_iter()
        .map(|name| String::from_utf8_lossy(&read_zip_entry(&after_path, &name)).into_owned())
        .collect::<String>();
    assert!(!archive_text.contains("acquisition-secret"));
    assert!(!archive_text.contains("confidential-target.example"));
    assert!(!archive_text.contains(&private.channel_id));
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

fn assert_matches_portable_schema(
    schema: &serde_json::Value,
    definition: Option<&str>,
    instance: &serde_json::Value,
) {
    let validation_schema = definition.map_or_else(
        || schema.clone(),
        |definition| {
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$defs": schema["$defs"].clone(),
                "$ref": format!("#/$defs/{definition}"),
            })
        },
    );
    let validator = jsonschema::draft202012::new(&validation_schema)
        .expect("portable export schema definition must compile");
    let errors = validator
        .iter_errors(instance)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    assert!(
        errors.is_empty(),
        "portable export record did not satisfy {definition:?}: {errors:#?}\n{instance:#}"
    );
}
