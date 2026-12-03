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

#[test]
fn peer_endpoint_parsing_and_classification_supports_iroh_and_direct_tcp() {
    let hex_iroh = format!("iroh://{}?addr=127.0.0.1:7777", "a".repeat(64));
    let base32_iroh = format!("iroh://{}?addr=127.0.0.1:7778", "a".repeat(52));

    let tcp_peer = peer_address("  127.0.0.1:7777  ".to_owned()).unwrap();
    assert_eq!(tcp_peer.endpoint, "127.0.0.1:7777");
    assert!(matches!(
        classify_cli_peer_route(&tcp_peer.endpoint).unwrap(),
        chaft_net_iroh::IrohEndpointRoute::DirectTcp { .. }
    ));

    let direct_tcp_peer = peer_address("direct+tcp://127.0.0.1:7777".to_owned()).unwrap();
    assert!(matches!(
        classify_cli_peer_route(&direct_tcp_peer.endpoint).unwrap(),
        chaft_net_iroh::IrohEndpointRoute::DirectTcp { .. }
    ));

    for iroh_endpoint in [&hex_iroh, &base32_iroh] {
        let iroh_peer = peer_address(format!("  {iroh_endpoint}  ")).unwrap();
        assert_eq!(iroh_peer.endpoint, *iroh_endpoint);
        assert!(matches!(
            classify_cli_peer_route(&iroh_peer.endpoint).unwrap(),
            chaft_net_iroh::IrohEndpointRoute::NativeIroh { .. }
        ));
    }

    let (endpoint_id, endpoint, transport) = normalize_peer_endpoint_hint_inputs(
        " laptop-iroh ".to_owned(),
        format!(" {hex_iroh} "),
        " auto ".to_owned(),
    )
    .unwrap();
    assert_eq!(endpoint_id, "laptop-iroh");
    assert_eq!(endpoint, hex_iroh);
    assert_eq!(transport, "iroh");
}

#[test]
fn cli_parses_join_and_sync_commands_with_iroh_and_tcp_endpoints() {
    let iroh_endpoint = format!("iroh://{}?addr=127.0.0.1:7777", "b".repeat(64));
    for endpoint in ["127.0.0.1:7777", iroh_endpoint.as_str()] {
        let submit_req = Cli::try_parse_from([
            "chaft",
            "submit-join-request",
            "--peer",
            endpoint,
            "--workspace-id",
            "wrk_cli_test",
            "--request-file",
            "request.json",
        ])
        .unwrap();
        assert!(matches!(
            submit_req.command,
            Command::SubmitJoinRequest { .. }
        ));

        let submit_resp = Cli::try_parse_from([
            "chaft",
            "submit-join-response",
            "--peer",
            endpoint,
            "--workspace-id",
            "wrk_cli_test",
            "--response-file",
            "response.json",
        ])
        .unwrap();
        assert!(matches!(
            submit_resp.command,
            Command::SubmitJoinResponse { .. }
        ));

        let fetch_reqs = Cli::try_parse_from([
            "chaft",
            "fetch-join-requests",
            "--workspace-id",
            "wrk_cli_test",
            "--peer",
            endpoint,
        ])
        .unwrap();
        assert!(matches!(
            fetch_reqs.command,
            Command::FetchJoinRequests { .. }
        ));

        let fetch_resps = Cli::try_parse_from([
            "chaft",
            "fetch-join-responses",
            "--workspace-id",
            "wrk_cli_test",
            "--peer",
            endpoint,
        ])
        .unwrap();
        assert!(matches!(
            fetch_resps.command,
            Command::FetchJoinResponses { .. }
        ));

        let sync = Cli::try_parse_from([
            "chaft",
            "sync-workspace",
            "--workspace-id",
            "wrk_cli_test",
            "--peer",
            endpoint,
        ])
        .unwrap();
        assert!(matches!(sync.command, Command::SyncWorkspace { .. }));
    }
}

type RecordedJoinEnvelope = (String, Option<String>, Vec<u8>);

#[derive(Default)]
struct RecordingCliTransport {
    submitted_requests: std::sync::Mutex<Vec<RecordedJoinEnvelope>>,
    submitted_responses: std::sync::Mutex<Vec<RecordedJoinEnvelope>>,
    fetched_requests_from: std::sync::Mutex<Vec<(String, String, usize)>>,
    fetched_responses_from: std::sync::Mutex<Vec<(String, String, usize)>>,
    inventory_peers: std::sync::Mutex<Vec<String>>,
    published_sample_peers: std::sync::Mutex<Vec<(String, usize)>>,
}

type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

impl chaft_net::ChaftTransport for RecordingCliTransport {
    fn connect<'life0, 'async_trait>(
        &'life0 self,
        _peer: chaft_net::PeerAddress,
    ) -> BoxFuture<'async_trait, Result<(), chaft_net::NetError>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(()) })
    }

    fn fetch_inventory<'life0, 'life1, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
    ) -> BoxFuture<'async_trait, Result<Vec<chaft_types::EventId>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        Box::pin(async move {
            self.inventory_peers.lock().unwrap().push(endpoint);
            Ok(vec![chaft_types::EventId(format!(
                "evt_{}",
                "a".repeat(64)
            ))])
        })
    }

    fn fetch_workspace_inventory<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        _peer: &'life1 chaft_net::PeerAddress,
        _workspace_id: &'life2 chaft_types::WorkspaceId,
    ) -> BoxFuture<'async_trait, Result<Vec<chaft_types::EventId>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn publish_event<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _peer: &'life1 chaft_net::PeerAddress,
        _event: chaft_types::SignedEvent,
    ) -> BoxFuture<'async_trait, Result<(), chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(()) })
    }

    fn fetch_events<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _peer: &'life1 chaft_net::PeerAddress,
        _event_ids: Vec<chaft_types::EventId>,
    ) -> BoxFuture<'async_trait, Result<Vec<chaft_types::SignedEvent>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(Vec::new()) })
    }
}

impl chaft_net_direct::AuthorizedPublishTransport for RecordingCliTransport {
    fn publish_events_with_authorization<'life0, 'life1, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
        events: Vec<chaft_types::SignedEvent>,
        _authorization_events: Vec<chaft_types::SignedEvent>,
        _authorization_snapshots: Vec<chaft_types::SignedTrustSnapshot>,
    ) -> BoxFuture<'async_trait, Result<(), chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        let count = events.len();
        Box::pin(async move {
            self.published_sample_peers
                .lock()
                .unwrap()
                .push((endpoint, count));
            Ok(())
        })
    }
}

impl chaft_net_direct::AccessEnvelopeTransport for RecordingCliTransport {
    fn submit_join_request<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
        workspace_id: Option<&'life2 chaft_types::WorkspaceId>,
        request: Vec<u8>,
    ) -> BoxFuture<'async_trait, Result<(), chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        let ws = workspace_id.map(|id| id.0.clone());
        Box::pin(async move {
            self.submitted_requests
                .lock()
                .unwrap()
                .push((endpoint, ws, request));
            Ok(())
        })
    }

    fn submit_join_response<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
        workspace_id: Option<&'life2 chaft_types::WorkspaceId>,
        response_package: Vec<u8>,
    ) -> BoxFuture<'async_trait, Result<(), chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        let ws = workspace_id.map(|id| id.0.clone());
        Box::pin(async move {
            self.submitted_responses
                .lock()
                .unwrap()
                .push((endpoint, ws, response_package));
            Ok(())
        })
    }

    fn fetch_join_requests<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
        workspace_id: &'life2 chaft_types::WorkspaceId,
        max_entries: usize,
    ) -> BoxFuture<'async_trait, Result<Vec<Vec<u8>>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        let ws = workspace_id.0.clone();
        Box::pin(async move {
            self.fetched_requests_from
                .lock()
                .unwrap()
                .push((endpoint, ws, max_entries));
            Ok(vec![
                br#"{"kind":"chaft.workspace-invite-claim.v1","requestId":"req_1"}"#.to_vec(),
            ])
        })
    }

    fn fetch_join_responses<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        peer: &'life1 chaft_net::PeerAddress,
        workspace_id: &'life2 chaft_types::WorkspaceId,
        max_entries: usize,
    ) -> BoxFuture<'async_trait, Result<Vec<Vec<u8>>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        let endpoint = peer.endpoint.clone();
        let ws = workspace_id.0.clone();
        Box::pin(async move {
            self.fetched_responses_from
                .lock()
                .unwrap()
                .push((endpoint, ws, max_entries));
            Ok(vec![
                br#"{"kind":"chaft.workspace-invite-response.v1","requestId":"req_1"}"#.to_vec(),
            ])
        })
    }

    fn fetch_join_responses_for_requests<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        _peer: &'life1 chaft_net::PeerAddress,
        _workspace_id: &'life2 chaft_types::WorkspaceId,
        _request_ids: Vec<String>,
        _max_entries: usize,
    ) -> BoxFuture<'async_trait, Result<Vec<Vec<u8>>, chaft_net::NetError>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(Vec::new()) })
    }
}

#[tokio::test]
async fn cli_peer_transport_helpers_dispatch_join_and_sync_for_iroh_and_tcp_peers() {
    let transport = RecordingCliTransport::default();
    let workspace_id = chaft_types::WorkspaceId("wrk_cli_dispatch".to_owned());
    let tcp_peer = peer_address("127.0.0.1:7777".to_owned()).unwrap();
    let iroh_peer = peer_address(format!("iroh://{}?addr=127.0.0.1:7778", "c".repeat(64))).unwrap();
    let identity = chaft_identity::DeviceIdentity::generate();

    for peer in [&tcp_peer, &iroh_peer] {
        let req_json = submit_join_request_with_transport(
            &transport,
            peer,
            Some(&workspace_id),
            br#"{"requestId":"req_1"}"#.to_vec(),
        )
        .await
        .unwrap();
        assert_eq!(req_json["submitted"].as_bool(), Some(true));
        assert_eq!(req_json["peer"].as_str(), Some(peer.endpoint.as_str()));

        let resp_json = submit_join_response_with_transport(
            &transport,
            peer,
            Some(&workspace_id),
            br#"{"requestId":"req_1","approved":true}"#.to_vec(),
        )
        .await
        .unwrap();
        assert_eq!(resp_json["submitted"].as_bool(), Some(true));
        assert_eq!(resp_json["peer"].as_str(), Some(peer.endpoint.as_str()));

        let reqs_json = fetch_join_requests_with_transport(&transport, peer, &workspace_id, 15)
            .await
            .unwrap();
        assert_eq!(reqs_json["count"].as_u64(), Some(1));
        assert_eq!(reqs_json["peer"].as_str(), Some(peer.endpoint.as_str()));

        let resps_json = fetch_join_responses_with_transport(&transport, peer, &workspace_id, 15)
            .await
            .unwrap();
        assert_eq!(resps_json["count"].as_u64(), Some(1));
        assert_eq!(resps_json["peer"].as_str(), Some(peer.endpoint.as_str()));

        let sample_ids = publish_sample_with_transport(&transport, peer, &identity)
            .await
            .unwrap();
        assert_eq!(sample_ids.len(), 3);

        let inventory = fetch_inventory_with_transport(&transport, peer)
            .await
            .unwrap();
        assert_eq!(inventory.len(), 1);
    }

    assert_eq!(transport.submitted_requests.lock().unwrap().len(), 2);
    assert_eq!(transport.submitted_responses.lock().unwrap().len(), 2);
    assert_eq!(transport.fetched_requests_from.lock().unwrap().len(), 2);
    assert_eq!(transport.fetched_responses_from.lock().unwrap().len(), 2);
    assert_eq!(transport.inventory_peers.lock().unwrap().len(), 2);
    assert_eq!(transport.published_sample_peers.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn unified_cli_transport_routes_tcp_join_requests_and_validates_iroh_route_policy() {
    use tokio::io::AsyncReadExt;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let accept_task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let frame_len = stream.read_u32().await.unwrap();
        assert!(frame_len > 0);
    });

    let tcp_peer = peer_address(addr.to_string()).unwrap();
    let transport = cli_peer_transport();
    let workspace_id = chaft_types::WorkspaceId("wrk_cli_tcp_probe".to_owned());
    let request = br#"{"kind":"chaft.workspace-invite-claim.v1","requestId":"req_tcp_1"}"#.to_vec();
    let err = submit_join_request_with_transport(
        &transport,
        &tcp_peer,
        Some(&workspace_id),
        request.clone(),
    )
    .await
    .unwrap_err();
    assert!(!err.to_string().is_empty());
    accept_task.await.unwrap();

    // Verify native Iroh route does not fall back to direct TCP and enforces endpoint validation.
    let iroh_only_config = chaft_net_iroh::IrohTransportConfig {
        allow_direct_tcp_bridge: false,
        ..Default::default()
    };
    let iroh_only_transport = chaft_net_iroh::IrohTransport::new(iroh_only_config);
    let tcp_disabled_err = submit_join_request_with_transport(
        &iroh_only_transport,
        &tcp_peer,
        Some(&workspace_id),
        request.clone(),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(tcp_disabled_err.contains("direct TCP bridge is disabled"));

    let invalid_iroh_peer =
        peer_address(format!("iroh://{}?addr=127.0.0.1:9", "0".repeat(64))).unwrap();
    let iroh_route_err = submit_join_request_with_transport(
        &iroh_only_transport,
        &invalid_iroh_peer,
        Some(&workspace_id),
        request,
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(!iroh_route_err.contains("direct TCP bridge is disabled"));
}
