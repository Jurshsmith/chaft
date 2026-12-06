use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU64},
};

use anyhow::{Result, bail};
use chaft_media::BlobStore;
use chaft_net::PeerAddress;
use chaft_net_direct::{DirectPeerServer, MAX_ACTIVE_DIRECT_CONNECTIONS, SyncPeerStore};
use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig};
use chaft_store::EventStore;
use chaft_types::WorkspaceId;
use clap::{Parser, Subcommand};
use tokio::{
    sync::oneshot,
    time::{Duration, sleep},
};

pub(crate) const MAX_DISCOVERED_MIRROR_PEERS: usize = 32;
pub(crate) const MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS: usize = 64;
pub(crate) const MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS: usize = 64;
pub(crate) const MAX_MIRROR_STATUS_ERROR_BYTES: usize = 2048;
pub(crate) const MIRROR_STATUS_FILE_MAX_BYTES: usize = 1024 * 1024;
pub(crate) const NODE_PATH_MAX_BYTES: usize = 64 * 1024;
pub(crate) const STATUS_TRUNCATED_SUFFIX: &str = "...";
pub(crate) const ACCESS_ENVELOPE_ENTRY_MAX_BYTES: usize = 512 * 1024;
pub(crate) const JOIN_REQUEST_INBOX_DIR: &str = "join-request-inbox";
pub(crate) const JOIN_RESPONSE_INBOX_DIR: &str = "join-response-inbox";

pub(crate) static MIRROR_STATUS_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
pub(crate) static ACCESS_ENVELOPE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
mod inboxes;
mod mirror;
use inboxes::*;
use mirror::*;

#[derive(Debug, Parser)]
#[command(name = "chaft-node", version)]
#[command(about = "Headless encrypted replica node for Chaft")]
pub(crate) struct Args {
    #[arg(long, default_value = "./data/chaft-node")]
    data_dir: PathBuf,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    #[command(about = "Serve this node's encrypted event/blob store over direct TCP")]
    Serve {
        #[arg(long, default_value = "127.0.0.1:0", help = "Direct TCP bind address")]
        listen: String,

        #[arg(long, help = "Serve a single direct TCP connection, then exit")]
        once: bool,

        #[arg(long, default_value_t = MAX_ACTIVE_DIRECT_CONNECTIONS)]
        max_active_connections: usize,
    },
    #[command(about = "Serve this node's encrypted event/blob store over native Iroh QUIC")]
    ServeIroh,
    #[command(about = "Mirror one workspace from one or more peers into this encrypted replica")]
    MirrorWorkspace {
        #[arg(long)]
        workspace_id: String,

        #[arg(
            long = "peer",
            required = true,
            value_name = "ENDPOINT",
            help = "Upstream peer endpoint; repeat to merge from multiple peers"
        )]
        peers: Vec<String>,

        #[arg(long, help = "Also serve the mirrored store over direct TCP")]
        listen: Option<String>,

        #[arg(long, help = "Also serve the mirrored store over native Iroh QUIC")]
        listen_iroh: bool,

        #[arg(long, default_value_t = MAX_ACTIVE_DIRECT_CONNECTIONS)]
        max_active_connections: usize,

        #[arg(long, default_value_t = 60)]
        interval_seconds: u64,

        #[arg(
            long,
            value_name = "PATH",
            help = "Write mirror health/status JSON; defaults to <data-dir>/mirror-status.json"
        )]
        status_file: Option<PathBuf>,

        #[arg(long)]
        once: bool,

        #[arg(
            long,
            help = "Disable learning additional upstream peers from signed workspace endpoint hints"
        )]
        no_discover_peers: bool,
    },
    #[command(about = "Print this node's mirror health/status summary")]
    Status {
        #[arg(
            long,
            value_name = "PATH",
            help = "Read mirror health/status JSON; defaults to <data-dir>/mirror-status.json"
        )]
        status_file: Option<PathBuf>,

        #[arg(long, help = "Print the raw status JSON instead of a one-line summary")]
        json: bool,

        #[arg(long, help = "Exit with an error unless mirror health is healthy")]
        require_healthy: bool,

        #[arg(
            long,
            value_name = "SECONDS",
            help = "Exit with an error if checkedAtUnixMs is older than this many seconds"
        )]
        max_age_seconds: Option<u64>,
    },
    #[command(about = "Repair this node's local workspace storage metadata")]
    RepairStorageMetadata {
        #[arg(long)]
        workspace_id: String,
    },
}

#[tokio::main]
pub(crate) async fn main() -> Result<()> {
    let args = Args::parse();

    let data_dir = checked_node_path_arg(args.data_dir, "data directory")?;
    let store_path = checked_node_child_path(&data_dir, "events.db", "event store path")?;
    let blob_path = checked_node_child_path(&data_dir, "blobs", "blob store path")?;

    match args.command {
        Some(Command::Serve {
            listen,
            once,
            max_active_connections,
        }) => {
            let listen = normalize_listen_endpoint(listen, "listen endpoint")?;
            let max_active_connections =
                max_active_connections_arg(max_active_connections, "max active connections")?;
            let (store, blob_store) =
                open_node_store_with_blobs(&data_dir, &store_path, &blob_path)?;
            let server = DirectPeerServer::bind_with_blobs_and_access_envelope_inboxes(
                &listen,
                store,
                blob_store,
                Arc::new(NodeJoinRequestInbox::new(data_dir.clone())),
                Arc::new(NodeJoinResponseInbox::new(data_dir.clone())),
            )
            .await?;
            println!(
                "chaft-node serving {} from {}",
                server.local_addr()?,
                store_path.display()
            );

            if once {
                server.serve_one().await?;
            } else {
                let (shutdown_tx, shutdown_rx) = oneshot::channel();
                tokio::spawn(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    let _ = shutdown_tx.send(());
                });
                server
                    .serve_until_shutdown_with_max_connections(shutdown_rx, max_active_connections)
                    .await?;
            }
        }
        Some(Command::ServeIroh) => {
            let (store, blob_store) =
                open_node_store_with_blobs(&data_dir, &store_path, &blob_path)?;
            let sync_store = SyncPeerStore::with_blobs(store, blob_store);
            let server =
                IrohSyncPeer::bind(sync_store, IrohTransportConfig::from_environment()).await?;
            println!(
                "chaft-node serving {} from {}",
                server.endpoint_url(),
                store_path.display()
            );
            tokio::signal::ctrl_c().await?;
            server.close().await?;
        }
        Some(Command::MirrorWorkspace {
            workspace_id,
            peers,
            listen,
            listen_iroh,
            max_active_connections,
            interval_seconds,
            status_file,
            once,
            no_discover_peers,
        }) => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let configured_peers = mirror_peer_addresses(peers)?;
            let listen = normalize_mirror_listen_options(listen, listen_iroh)?;
            let max_active_connections = max_active_connections_arg(
                max_active_connections,
                "mirror max active connections",
            )?;
            let status_file = mirror_status_file_path(&data_dir, status_file)?;
            let (store, blob_store) =
                open_node_store_with_blobs(&data_dir, &store_path, &blob_path)?;
            let hosted_mirror = start_mirror_server(
                listen,
                listen_iroh,
                store_path.as_path(),
                blob_path.as_path(),
                max_active_connections,
            )
            .await?;
            let mirror_options =
                MirrorWorkspaceRunOptions::new(interval_seconds, once, Some(status_file))
                    .with_hosted_endpoint(
                        hosted_mirror
                            .as_ref()
                            .map(HostedMirrorServer::status_endpoint),
                    )
                    .with_peer_discovery(!no_discover_peers);
            let mirror_result = if once {
                mirror_workspace_with_configured_peers(
                    store,
                    blob_store,
                    workspace_id,
                    configured_peers,
                    mirror_options,
                )
                .await
            } else {
                mirror_workspace_until_shutdown_with_configured_peers(
                    store,
                    blob_store,
                    workspace_id,
                    configured_peers,
                    mirror_options,
                    async {
                        if let Err(error) = tokio::signal::ctrl_c().await {
                            eprintln!("failed to listen for Ctrl+C: {error}");
                        }
                    },
                )
                .await
            };
            let stop_result = match hosted_mirror {
                Some(hosted_mirror) => hosted_mirror.stop().await,
                None => Ok(()),
            };
            if let Err(error) = mirror_result {
                if let Err(stop_error) = stop_result {
                    eprintln!("failed to stop hosted mirror after mirror error: {stop_error}");
                }
                return Err(error);
            }
            stop_result?;
        }
        Some(Command::Status {
            status_file,
            json: emit_json,
            require_healthy,
            max_age_seconds,
        }) => {
            let status_file = mirror_status_file_path(&data_dir, status_file)?;
            let status = read_mirror_status_file(&status_file)?;
            if emit_json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                println!("{}", mirror_status_summary_text(&status));
            }
            if require_healthy {
                ensure_mirror_status_healthy(&status)?;
            }
            if let Some(max_age_seconds) = max_age_seconds {
                ensure_mirror_status_fresh(&status, max_age_seconds, current_unix_millis())?;
            }
        }
        Some(Command::RepairStorageMetadata { workspace_id }) => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let store = open_node_store(&data_dir, &store_path)?;
            let report = repair_storage_metadata_report(&store, &workspace_id)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        None => {
            let (_store, _blob_store) =
                open_node_store_with_blobs(&data_dir, &store_path, &blob_path)?;
            println!(
                "chaft-node initialized at {} with blobs at {}",
                store_path.display(),
                blob_path.display()
            );
        }
    }

    Ok(())
}

pub(crate) fn open_node_store(data_dir: &Path, store_path: &Path) -> Result<EventStore> {
    validate_node_path(data_dir, "data directory")?;
    validate_node_path(store_path, "event store path")?;
    fs::create_dir_all(data_dir)?;
    EventStore::open(store_path).map_err(Into::into)
}

pub(crate) fn open_node_store_with_blobs(
    data_dir: &Path,
    store_path: &Path,
    blob_path: &Path,
) -> Result<(EventStore, BlobStore)> {
    validate_node_path(data_dir, "data directory")?;
    validate_node_path(store_path, "event store path")?;
    validate_node_path(blob_path, "blob store path")?;
    fs::create_dir_all(data_dir)?;
    let store = EventStore::open(store_path)?;
    let blob_store = BlobStore::open(blob_path)?;
    Ok((store, blob_store))
}

pub(crate) fn checked_node_path_arg(path: PathBuf, label: &str) -> Result<PathBuf> {
    validate_node_path(&path, label)?;
    Ok(path)
}

pub(crate) fn checked_node_child_path(parent: &Path, child: &str, label: &str) -> Result<PathBuf> {
    let path = parent.join(child);
    validate_node_path(&path, label)?;
    Ok(path)
}

pub(crate) fn mirror_status_file_path(
    data_dir: &Path,
    status_file: Option<PathBuf>,
) -> Result<PathBuf> {
    match status_file {
        Some(path) => checked_node_path_arg(path, "mirror status file"),
        None => checked_node_child_path(data_dir, "mirror-status.json", "mirror status file"),
    }
}

pub(crate) fn validate_node_path(path: &Path, label: &str) -> Result<()> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() {
        bail!("{label} cannot be empty");
    }
    if bytes.len() > NODE_PATH_MAX_BYTES {
        bail!(
            "{label} is too large ({} bytes, max {})",
            bytes.len(),
            NODE_PATH_MAX_BYTES
        );
    }
    Ok(())
}

pub(crate) struct HostedMirrorServer {
    endpoint: String,
    transport: &'static str,
    inner: HostedMirrorServerInner,
}

pub(crate) enum HostedMirrorServerInner {
    Direct {
        shutdown_tx: oneshot::Sender<()>,
        task: tokio::task::JoinHandle<Result<(), chaft_net::NetError>>,
    },
    Iroh {
        server: IrohSyncPeer,
    },
}

impl HostedMirrorServer {
    fn status_endpoint(&self) -> MirrorHostedEndpoint {
        MirrorHostedEndpoint {
            endpoint: self.endpoint.clone(),
            transport: self.transport.to_owned(),
        }
    }

    async fn stop(self) -> Result<()> {
        match self.inner {
            HostedMirrorServerInner::Direct { shutdown_tx, task } => {
                let _ = shutdown_tx.send(());
                task.await??;
            }
            HostedMirrorServerInner::Iroh { server } => {
                server.close().await?;
            }
        }
        Ok(())
    }
}

pub(crate) fn normalize_mirror_listen_options(
    listen: Option<String>,
    listen_iroh: bool,
) -> Result<Option<String>> {
    if listen.is_some() && listen_iroh {
        bail!("use either --listen for direct TCP or --listen-iroh for native Iroh, not both");
    }
    listen
        .map(|listen| normalize_listen_endpoint(listen, "mirror listen endpoint"))
        .transpose()
}

pub(crate) fn max_active_connections_arg(value: usize, label: &str) -> Result<usize> {
    if value == 0 {
        bail!("{label} must be greater than zero");
    }
    Ok(value)
}

pub(crate) async fn start_mirror_server(
    listen: Option<String>,
    listen_iroh: bool,
    store_path: &Path,
    blob_path: &Path,
    max_active_connections: usize,
) -> Result<Option<HostedMirrorServer>> {
    if listen.is_some() && listen_iroh {
        bail!("use either --listen for direct TCP or --listen-iroh for native Iroh, not both");
    }
    if listen_iroh {
        validate_node_path(store_path, "event store path")?;
        validate_node_path(blob_path, "blob store path")?;
        let server_store = EventStore::open(store_path)?;
        let server_blob_store = BlobStore::open(blob_path)?;
        let sync_store = SyncPeerStore::with_blobs(server_store, server_blob_store);
        let server =
            IrohSyncPeer::bind(sync_store, IrohTransportConfig::from_environment()).await?;
        let endpoint = server.endpoint_url();
        println!(
            "chaft-node mirror serving {endpoint} from {}",
            store_path.display()
        );
        return Ok(Some(HostedMirrorServer {
            endpoint,
            transport: "iroh",
            inner: HostedMirrorServerInner::Iroh { server },
        }));
    }

    let Some(listen) = listen else {
        return Ok(None);
    };
    let listen = normalize_listen_endpoint(listen, "mirror listen endpoint")?;
    let max_active_connections =
        max_active_connections_arg(max_active_connections, "mirror max active connections")?;
    validate_node_path(store_path, "event store path")?;
    validate_node_path(blob_path, "blob store path")?;

    let server_store = EventStore::open(store_path)?;
    let server_blob_store = BlobStore::open(blob_path)?;
    let server =
        DirectPeerServer::bind_with_blobs(&listen, server_store, server_blob_store).await?;
    let local_addr = server.local_addr()?.to_string();
    println!(
        "chaft-node mirror serving {local_addr} from {}",
        store_path.display()
    );
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        server
            .serve_until_shutdown_with_max_connections(shutdown_rx, max_active_connections)
            .await
    });

    Ok(Some(HostedMirrorServer {
        endpoint: local_addr,
        transport: "direct-tcp",
        inner: HostedMirrorServerInner::Direct { shutdown_tx, task },
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MirrorHostedEndpoint {
    endpoint: String,
    transport: String,
}

#[derive(Debug, Clone)]
pub(crate) struct MirrorWorkspaceRunOptions {
    interval_seconds: u64,
    once: bool,
    status_file: Option<PathBuf>,
    hosted_endpoint: Option<MirrorHostedEndpoint>,
    discover_peers: bool,
}

impl MirrorWorkspaceRunOptions {
    fn new(interval_seconds: u64, once: bool, status_file: Option<PathBuf>) -> Self {
        Self {
            interval_seconds,
            once,
            status_file,
            hosted_endpoint: None,
            discover_peers: true,
        }
    }

    fn with_hosted_endpoint(mut self, hosted_endpoint: Option<MirrorHostedEndpoint>) -> Self {
        self.hosted_endpoint = hosted_endpoint;
        self
    }

    fn with_peer_discovery(mut self, discover_peers: bool) -> Self {
        self.discover_peers = discover_peers;
        self
    }
}

#[cfg(test)]
pub(crate) async fn mirror_workspace(
    store: EventStore,
    blob_store: BlobStore,
    workspace_id: WorkspaceId,
    peer_endpoints: Vec<String>,
    options: MirrorWorkspaceRunOptions,
) -> Result<()> {
    let configured_peers = mirror_peer_addresses(peer_endpoints)?;
    mirror_workspace_with_configured_peers(
        store,
        blob_store,
        workspace_id,
        configured_peers,
        options,
    )
    .await
}

pub(crate) async fn mirror_workspace_with_configured_peers(
    store: EventStore,
    blob_store: BlobStore,
    workspace_id: WorkspaceId,
    configured_peers: Vec<PeerAddress>,
    options: MirrorWorkspaceRunOptions,
) -> Result<()> {
    mirror_workspace_until_shutdown_with_configured_peers(
        store,
        blob_store,
        workspace_id,
        configured_peers,
        options,
        std::future::pending(),
    )
    .await
}

#[cfg(test)]
pub(crate) async fn mirror_workspace_until_shutdown<F>(
    store: EventStore,
    blob_store: BlobStore,
    workspace_id: WorkspaceId,
    peer_endpoints: Vec<String>,
    options: MirrorWorkspaceRunOptions,
    shutdown: F,
) -> Result<()>
where
    F: Future<Output = ()>,
{
    let configured_peers = mirror_peer_addresses(peer_endpoints)?;
    mirror_workspace_until_shutdown_with_configured_peers(
        store,
        blob_store,
        workspace_id,
        configured_peers,
        options,
        shutdown,
    )
    .await
}

pub(crate) async fn mirror_workspace_until_shutdown_with_configured_peers<F>(
    store: EventStore,
    blob_store: BlobStore,
    workspace_id: WorkspaceId,
    configured_peers: Vec<PeerAddress>,
    options: MirrorWorkspaceRunOptions,
    shutdown: F,
) -> Result<()>
where
    F: Future<Output = ()>,
{
    if configured_peers.is_empty() {
        bail!("mirror-workspace requires at least one --peer endpoint");
    }
    let transport = IrohTransport::from_environment();
    let interval = Duration::from_secs(options.interval_seconds.max(1));
    tokio::pin!(shutdown);

    loop {
        let peer_set = mirror_peer_set(
            &configured_peers,
            &store,
            &workspace_id,
            options.discover_peers,
            options.hosted_endpoint.as_ref(),
            current_unix_millis(),
        )?;
        let mirror_result = tokio::select! {
            _ = &mut shutdown => return Ok(()),
            result = mirror_workspace_from_peer_set_once(&transport, &peer_set, &store, &blob_store, &workspace_id, &options) => result,
        };
        let checked_at_unix_ms = current_unix_millis();
        let status_peer_set = mirror_peer_set(
            &configured_peers,
            &store,
            &workspace_id,
            options.discover_peers,
            options.hosted_endpoint.as_ref(),
            checked_at_unix_ms,
        )
        .unwrap_or_else(|_| peer_set.clone());
        let storage_health = mirror_status_storage_health(&store, &workspace_id);
        match mirror_result {
            Ok(attempt) => {
                write_mirror_success_status(
                    options.status_file.as_deref(),
                    &workspace_id,
                    &status_peer_set,
                    options.hosted_endpoint.as_ref(),
                    checked_at_unix_ms,
                    &storage_health,
                    &attempt,
                );
                println!(
                    "mirrored workspace={} peer={} configured_peers={} discovered_peers={} active_peers={} successful_peers={} requested={} fetched={} blobs={} missing_blobs={} ignored={} gaps={}",
                    workspace_id.0,
                    attempt.peer_endpoint,
                    status_peer_set.configured.len(),
                    status_peer_set.discovered.len(),
                    status_peer_set.active.len(),
                    attempt.successful_peer_count,
                    attempt.report.requested_event_count,
                    attempt.report.fetched_event_count,
                    attempt.report.fetched_blob_count,
                    attempt.report.missing_blob_count,
                    attempt.report.ignored_event_count,
                    attempt.report.gap_count
                );
                if options.once {
                    return Ok(());
                }
            }
            Err(error) if options.once => {
                write_mirror_failure_status(
                    options.status_file.as_deref(),
                    &workspace_id,
                    &status_peer_set,
                    options.hosted_endpoint.as_ref(),
                    checked_at_unix_ms,
                    &storage_health,
                    &error,
                );
                return Err(error.into());
            }
            Err(error) => {
                write_mirror_failure_status(
                    options.status_file.as_deref(),
                    &workspace_id,
                    &status_peer_set,
                    options.hosted_endpoint.as_ref(),
                    checked_at_unix_ms,
                    &storage_health,
                    &error,
                );
                eprintln!(
                    "mirror workspace={} failed: {error}; retrying in {}s",
                    workspace_id.0,
                    interval.as_secs()
                );
            }
        }
        tokio::select! {
            _ = &mut shutdown => return Ok(()),
            _ = sleep(interval) => {}
        }
    }
}

#[cfg(test)]
mod tests;
