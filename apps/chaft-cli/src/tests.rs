#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]
use std::path::PathBuf;

use super::*;
use chaft_types::{
    CHANNEL_ID_MAX_BYTES, DEVICE_ID_MAX_BYTES, DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    MESSAGE_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, REPLICA_RETENTION_HINT_MAX_BYTES,
    ReplicaStorageClass, WORKSPACE_ID_MAX_BYTES,
};

#[test]
fn cli_accepts_new_identity_passphrase_sources_and_rejects_conflicts() {
    for arguments in [
        vec!["chaft", "--identity-passphrase-prompt", "device-id"],
        vec!["chaft", "--identity-passphrase-stdin", "device-id"],
        vec![
            "chaft",
            "--identity-passphrase-file",
            "identity.secret",
            "device-id",
        ],
    ] {
        Cli::try_parse_from(arguments).unwrap();
    }

    let error = Cli::try_parse_from([
        "chaft",
        "--identity-passphrase-prompt",
        "--identity-passphrase-stdin",
        "device-id",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);

    let legacy_conflict = Cli::try_parse_from([
        "chaft",
        "--identity-passphrase",
        "legacy-secret",
        "--identity-passphrase-file",
        "identity.secret",
        "device-id",
    ])
    .unwrap_err();
    assert_eq!(
        legacy_conflict.kind(),
        clap::error::ErrorKind::ArgumentConflict
    );
    assert!(!legacy_conflict.to_string().contains("legacy-secret"));
}

#[test]
fn recovery_passphrase_defaults_to_prompt_and_rejects_explicit_source_conflicts() {
    let cli = Cli::try_parse_from([
        "chaft",
        "export-recovery-bundle",
        "--workspace-id",
        "wrk_cli_local",
    ])
    .unwrap();
    match cli.command {
        Command::ExportRecoveryBundle {
            passphrase,
            passphrase_stdin,
            passphrase_file,
            ..
        } => {
            assert!(passphrase.is_none());
            assert!(!passphrase_stdin);
            assert!(passphrase_file.is_none());
        }
        command => panic!("unexpected command: {command:?}"),
    }

    let error = Cli::try_parse_from([
        "chaft",
        "import-recovery-bundle",
        "--bundle-file",
        "bundle.json",
        "--passphrase-stdin",
        "--passphrase-file",
        "recovery.secret",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);

    let legacy_conflict = Cli::try_parse_from([
        "chaft",
        "export-recovery-bundle",
        "--workspace-id",
        "wrk_cli_local",
        "--passphrase",
        "legacy-secret",
        "--passphrase-stdin",
    ])
    .unwrap_err();
    assert_eq!(
        legacy_conflict.kind(),
        clap::error::ErrorKind::ArgumentConflict
    );
    assert!(!legacy_conflict.to_string().contains("legacy-secret"));
}

#[test]
fn cli_rejects_using_stdin_for_identity_and_recovery_together() {
    let cli = Cli::try_parse_from([
        "chaft",
        "--identity-passphrase-stdin",
        "import-recovery-bundle",
        "--bundle-file",
        "bundle.json",
        "--passphrase-stdin",
    ])
    .unwrap();

    let error = validate_secret_source_selection(&cli).unwrap_err();

    assert!(error.to_string().contains("cannot supply both"));
}

#[test]
fn legacy_direct_secret_arguments_remain_accepted_but_debug_redacted() {
    let identity_secret = "identity-should-never-appear";
    let recovery_secret = "recovery-should-never-appear";
    let cli = Cli::try_parse_from([
        "chaft",
        "--identity-passphrase",
        identity_secret,
        "export-recovery-bundle",
        "--workspace-id",
        "wrk_cli_local",
        "--passphrase",
        recovery_secret,
    ])
    .unwrap();

    let debug = format!("{cli:?}");

    assert!(!debug.contains(identity_secret));
    assert!(!debug.contains(recovery_secret));
    assert!(debug.contains("[REDACTED]"));
}

#[test]
fn legacy_direct_secret_arguments_are_hidden_from_help() {
    let root_help = Cli::try_parse_from(["chaft", "--help"])
        .unwrap_err()
        .to_string();
    assert!(!root_help.contains("--identity-passphrase <"));
    assert!(root_help.contains("--identity-passphrase-prompt"));
    assert!(root_help.contains("--identity-passphrase-stdin"));
    assert!(root_help.contains("--identity-passphrase-file"));

    let recovery_help = Cli::try_parse_from(["chaft", "export-recovery-bundle", "--help"])
        .unwrap_err()
        .to_string();
    assert!(!recovery_help.contains("--passphrase <"));
    assert!(recovery_help.contains("--passphrase-stdin"));
    assert!(recovery_help.contains("--passphrase-file"));
}

#[test]
fn portable_workspace_export_command_accepts_workspace_and_output() {
    let cli = Cli::try_parse_from([
        "chaft",
        "export-portable-workspace",
        "--workspace-id",
        "wrk_cli_local",
        "--output",
        "workspace-copy.zip",
    ])
    .unwrap();

    match cli.command {
        Command::ExportPortableWorkspace {
            workspace_id,
            output,
        } => {
            assert_eq!(workspace_id, "wrk_cli_local");
            assert_eq!(output, PathBuf::from("workspace-copy.zip"));
        }
        command => panic!("unexpected command: {command:?}"),
    }
}

#[test]
fn workspace_id_arg_trims_values() {
    let workspace_id = workspace_id_arg("  wrk_cli_local  ".to_owned()).unwrap();

    assert_eq!(workspace_id.0, "wrk_cli_local");
}

#[test]
fn workspace_id_arg_rejects_blank_values() {
    let error = workspace_id_arg("   ".to_owned()).unwrap_err();

    assert!(error.to_string().contains("workspace ID is required"));
}

#[test]
fn workspace_id_arg_rejects_oversized_values() {
    let error = workspace_id_arg("w".repeat(WORKSPACE_ID_MAX_BYTES + 1)).unwrap_err();

    assert!(error.to_string().contains("workspace ID is too large"));
}

#[test]
fn cli_path_args_reject_blank_paths() {
    let error = checked_cli_path_arg(PathBuf::new(), "data directory").unwrap_err();

    assert!(error.to_string().contains("data directory cannot be empty"));
}

#[test]
fn cli_path_args_reject_oversized_paths() {
    let error = checked_cli_path_arg(
        PathBuf::from("d".repeat(CLI_PATH_MAX_BYTES + 1)),
        "data directory",
    )
    .unwrap_err();

    assert!(error.to_string().contains("data directory is too large"));
}

#[test]
fn cli_optional_path_args_reject_oversized_paths() {
    let error = checked_optional_cli_path_arg(
        Some(PathBuf::from("i".repeat(CLI_PATH_MAX_BYTES + 1))),
        "identity file",
    )
    .unwrap_err();

    assert!(error.to_string().contains("identity file is too large"));
}

#[test]
fn cli_runtime_paths_reject_oversized_derived_paths() {
    let data_dir = PathBuf::from("d".repeat(CLI_PATH_MAX_BYTES));
    let error = checked_runtime_paths(&data_dir, None).unwrap_err();

    assert!(error.to_string().contains("identity file is too large"));
}

#[test]
fn cli_file_reads_reject_oversized_paths_before_stat() {
    let error = read_file_with_limit(
        &PathBuf::from("k".repeat(CLI_PATH_MAX_BYTES + 1)),
        KEY_TRANSFER_JSON_FILE_MAX_BYTES,
        "key transfer JSON",
    )
    .unwrap_err();

    assert!(error.to_string().contains("key transfer JSON is too large"));
}

#[test]
fn channel_id_arg_trims_and_rejects_invalid_values() {
    assert_eq!(
        channel_id_arg("  chn_cli_local  ".to_owned()).unwrap().0,
        "chn_cli_local"
    );

    let blank = channel_id_arg(" \n\t ".to_owned()).unwrap_err();
    assert!(blank.to_string().contains("channel ID is required"));

    let oversized = channel_id_arg("c".repeat(CHANNEL_ID_MAX_BYTES + 1)).unwrap_err();
    assert!(oversized.to_string().contains("channel ID is too large"));
}

#[test]
fn message_id_arg_trims_and_rejects_invalid_values() {
    assert_eq!(
        message_id_arg("  msg_cli_local  ".to_owned()).unwrap().0,
        "msg_cli_local"
    );

    let blank = message_id_arg(" \n\t ".to_owned()).unwrap_err();
    assert!(blank.to_string().contains("message ID is required"));

    let oversized = message_id_arg("m".repeat(MESSAGE_ID_MAX_BYTES + 1)).unwrap_err();
    assert!(oversized.to_string().contains("message ID is too large"));
}

#[test]
fn event_id_arg_requires_canonical_event_ids() {
    let canonical = format!("evt_{}", "0".repeat(64));
    assert_eq!(event_id_arg(canonical.clone()).unwrap().0, canonical);
    assert_eq!(
        event_id_arg(format!("  {canonical}  ")).unwrap().0,
        canonical
    );

    let blank = event_id_arg("   ".to_owned()).unwrap_err();
    assert!(blank.to_string().contains("event ID is required"));

    let non_canonical = event_id_arg("evt_NOT_CANONICAL".to_owned()).unwrap_err();
    assert!(
        non_canonical
            .to_string()
            .contains("event ID must be canonical")
    );
}

#[test]
fn source_event_id_arg_uses_canonical_event_id_rules() {
    let canonical = format!("evt_{}", "1".repeat(64));
    assert_eq!(
        source_event_id_arg(Some(format!("  {canonical}  ")))
            .unwrap()
            .unwrap()
            .0,
        canonical
    );
    assert!(source_event_id_arg(None).unwrap().is_none());

    let non_canonical = source_event_id_arg(Some("evt_NOT_CANONICAL".to_owned())).unwrap_err();
    assert!(
        non_canonical
            .to_string()
            .contains("event ID must be canonical")
    );
}

#[test]
fn device_id_arg_trims_and_rejects_invalid_values() {
    assert_eq!(
        device_id_arg("  dev_cli_local  ".to_owned()).unwrap().0,
        "dev_cli_local"
    );

    let blank = device_id_arg(" \n\t ".to_owned()).unwrap_err();
    assert!(blank.to_string().contains("device ID is required"));

    let oversized = device_id_arg("d".repeat(DEVICE_ID_MAX_BYTES + 1)).unwrap_err();
    assert!(oversized.to_string().contains("device ID is too large"));
}

#[test]
fn device_key_package_id_arg_trims_and_rejects_invalid_values() {
    assert_eq!(
        device_key_package_id_arg("  dkp_cli_local  ".to_owned())
            .unwrap()
            .0,
        "dkp_cli_local"
    );

    let blank = device_key_package_id_arg(" \n\t ".to_owned()).unwrap_err();
    assert!(
        blank
            .to_string()
            .contains("device key package ID is required")
    );

    let oversized =
        device_key_package_id_arg("k".repeat(DEVICE_KEY_PACKAGE_ID_MAX_BYTES + 1)).unwrap_err();
    assert!(
        oversized
            .to_string()
            .contains("device key package ID is too large")
    );
}

#[test]
fn peer_addresses_deduplicate_retry_peers_before_limit() {
    let endpoints = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| {
            if index % 2 == 0 {
                " 127.0.0.1:7001 ".to_owned()
            } else {
                "127.0.0.1:7002".to_owned()
            }
        })
        .collect::<Vec<_>>();

    let peers = peer_addresses(endpoints).unwrap();

    assert_eq!(peers.len(), 2);
    assert_eq!(peers[0].endpoint, "127.0.0.1:7001");
    assert_eq!(peers[1].endpoint, "127.0.0.1:7002");
}

#[test]
fn peer_addresses_reject_oversized_unique_retry_peer_lists() {
    let endpoints = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| format!("127.0.0.1:{}", 10_000 + index))
        .collect::<Vec<_>>();

    let error = peer_addresses(endpoints).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("peer endpoint list is too large")
    );
}

#[test]
fn peer_address_rejects_unsupported_routes() {
    for endpoint in [
        "https://central.example.invalid/sync",
        "wss://central.example.invalid/sync",
        "relay://relay.example.invalid/device",
        "discovery://workspace",
    ] {
        let error = peer_address(endpoint.to_owned()).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("direct TCP or native Iroh direct route"),
            "unexpected error for {endpoint}: {error}"
        );
    }
}

#[test]
fn peer_addresses_reject_malformed_retry_peer_routes() {
    for endpoint in [
        "direct+tcp://127.0.0.1:0",
        "tcp://127.0.0.1:0",
        "127.0.0.1:0",
        "127.0.0.1:not-a-port",
        "direct+tcp://127.0.0.1",
    ] {
        let error = peer_addresses(vec![endpoint.to_owned()]).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("direct TCP or native Iroh direct route"),
            "unexpected error for {endpoint}: {error}"
        );
    }
}

#[test]
fn peer_endpoint_hint_inputs_trim_infer_and_validate_policy() {
    let (endpoint_id, endpoint, transport) = normalize_peer_endpoint_hint_inputs(
        " desktop ".to_owned(),
        " direct+tcp://127.0.0.1:7777 ".to_owned(),
        " auto ".to_owned(),
    )
    .unwrap();

    assert_eq!(endpoint_id, "desktop");
    assert_eq!(endpoint, "direct+tcp://127.0.0.1:7777");
    assert_eq!(transport, "direct-tcp");
}

#[test]
fn peer_endpoint_hint_inputs_reject_unsupported_routes() {
    let error = normalize_peer_endpoint_hint_inputs(
        "desktop".to_owned(),
        "relay://relay.example.invalid/device".to_owned(),
        "iroh-relay".to_owned(),
    )
    .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("direct TCP or native Iroh direct route")
    );
}

#[test]
fn peer_endpoint_hint_inputs_reject_transport_mismatches() {
    let error = normalize_peer_endpoint_hint_inputs(
        "desktop".to_owned(),
        "direct+tcp://127.0.0.1:7777".to_owned(),
        "iroh".to_owned(),
    )
    .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("transport does not match the endpoint route")
    );
}

#[test]
fn replica_storage_class_arg_accepts_wire_and_cli_spellings() {
    assert_eq!(
        parse_optional_replica_storage_class(Some(" full_history_with_blobs ".to_owned())).unwrap(),
        Some(ReplicaStorageClass::FullHistoryWithBlobs)
    );
    assert_eq!(
        parse_optional_replica_storage_class(Some("full-history".to_owned())).unwrap(),
        Some(ReplicaStorageClass::FullHistory)
    );
}

#[test]
fn replica_storage_class_arg_rejects_unknown_values() {
    let error =
        parse_optional_replica_storage_class(Some("central-server".to_owned())).unwrap_err();

    assert!(error.to_string().contains("replica storage class"));
}

#[test]
fn replica_retention_hint_arg_trims_and_rejects_blank_or_oversized_values() {
    assert_eq!(
        normalize_optional_replica_retention_hint(Some(" 30d ".to_owned())).unwrap(),
        Some("30d".to_owned())
    );

    let blank = normalize_optional_replica_retention_hint(Some(" ".to_owned())).unwrap_err();
    assert!(blank.to_string().contains("retention hint is required"));

    let oversized = normalize_optional_replica_retention_hint(Some(
        "x".repeat(REPLICA_RETENTION_HINT_MAX_BYTES + 1),
    ))
    .unwrap_err();
    assert!(
        oversized
            .to_string()
            .contains("retention hint is too large")
    );
}
