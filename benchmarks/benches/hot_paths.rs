#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    ffi::{CStr, CString},
    hint::black_box,
    os::raw::c_char,
};

use chaft_app::{WorkspaceSnapshot, WorkspaceSnapshotOptions};
use chaft_core::WorkspaceState;
use chaft_ffi::{
    chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json, chaft_string_free,
};
use chaft_media::BlobStore;
use chaft_net::{PeerAddress, PeerId};
use chaft_net_direct::{DirectPeerServer, DirectTransport};
use chaft_runtime::LocalRuntime;
use chaft_store::EventStore;
use chaft_types::{
    ChannelId, DeviceId, EventBody, MessageId, SignableEvent, SignedEvent, WorkspaceId,
};
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use tempfile::TempDir;
use tokio::{runtime::Runtime, sync::oneshot, task::JoinHandle};

const BASE_MESSAGE_COUNT: usize = 128;
const SNAPSHOT_MESSAGE_COUNT: usize = 256;
const SYNC_MESSAGE_COUNT: usize = 96;
const BLOB_BYTES: usize = 256 * 1024;
const MATERIALIZATION_EVENT_COUNT: usize = 512;

struct RuntimeFixture {
    _temp_dir: TempDir,
    runtime: LocalRuntime,
    workspace_id: WorkspaceId,
    channel_id: ChannelId,
}

struct DirectSyncFixture {
    _temp_dir: TempDir,
    target: LocalRuntime,
    workspace_id: WorkspaceId,
    peer: PeerAddress,
    shutdown: Option<oneshot::Sender<()>>,
    server_task: JoinHandle<()>,
}

struct MaterializationFixture {
    workspace_id: WorkspaceId,
    root: SignedEvent,
    channel: SignedEvent,
    reverse_causal_chain: Vec<SignedEvent>,
}

impl DirectSyncFixture {
    async fn shutdown(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        let _ = self.server_task.await;
    }
}

fn runtime_fixture(messages: usize) -> RuntimeFixture {
    let temp_dir = TempDir::new().expect("create benchmark temp dir");
    let runtime =
        LocalRuntime::open(temp_dir.path().join("runtime"), None).expect("open benchmark runtime");
    let created = runtime
        .create_workspace("Bench Workspace", "general")
        .expect("create benchmark workspace");
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    for index in 0..messages {
        runtime
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("benchmark message {index:04} search-token"),
            )
            .expect("append benchmark message");
    }

    RuntimeFixture {
        _temp_dir: temp_dir,
        runtime,
        workspace_id,
        channel_id,
    }
}

fn attachment_file(temp_dir: &TempDir, bytes: usize) -> std::path::PathBuf {
    let path = temp_dir.path().join("attachment.bin");
    let mut body = Vec::with_capacity(bytes);
    while body.len() < bytes {
        body.extend_from_slice(b"chaft benchmark attachment payload\n");
    }
    body.truncate(bytes);
    std::fs::write(&path, body).expect("write benchmark attachment");
    path
}

fn runtime_events_fixture(messages: usize) -> (RuntimeFixture, Vec<SignedEvent>) {
    let fixture = runtime_fixture(messages);
    let events = fixture
        .runtime
        .workspace_events(&fixture.workspace_id)
        .expect("read benchmark workspace events");
    (fixture, events)
}

fn signed(event: SignableEvent) -> SignedEvent {
    SignedEvent::from_signed_bytes(event, vec![7, 7, 7])
}

fn materialization_fixture(event_count: usize) -> MaterializationFixture {
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_benchmark".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Bench Workspace".to_owned(),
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
    let mut reverse_causal_chain = Vec::with_capacity(event_count);
    let mut parent_id = channel.event_id.clone();
    for index in 0..event_count {
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            Some(channel_id.clone()),
            device_id.clone(),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: format!("materialization benchmark message {index:04}"),
                attachments: Vec::new(),
            },
        );
        event.parents = vec![parent_id];
        let event = signed(event);
        parent_id = event.event_id.clone();
        reverse_causal_chain.push(event);
    }
    reverse_causal_chain.reverse();

    MaterializationFixture {
        workspace_id,
        root,
        channel,
        reverse_causal_chain,
    }
}

fn direct_sync_fixture(rt: &Runtime, messages: usize, include_blob: bool) -> DirectSyncFixture {
    let temp_dir = TempDir::new().expect("create direct-sync benchmark temp dir");
    let source = LocalRuntime::open(temp_dir.path().join("source"), None)
        .expect("open source benchmark runtime");
    let target = LocalRuntime::open(temp_dir.path().join("target"), None)
        .expect("open target benchmark runtime");
    let created = source
        .create_workspace("Bench Sync", "general")
        .expect("create source workspace");
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    for index in 0..messages {
        source
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("sync message {index:04}"),
            )
            .expect("append source sync message");
    }
    if include_blob {
        let path = attachment_file(&temp_dir, BLOB_BYTES);
        source
            .send_message_with_attachment_file(
                workspace_id.clone(),
                channel_id,
                "blob transfer benchmark",
                path,
                "application/octet-stream",
            )
            .expect("append source attachment message");
    }

    let store = EventStore::open(source.paths().event_store.clone()).expect("open source store");
    let blob_store = BlobStore::open(source.paths().blob_store.clone()).expect("open blob store");
    let server = rt
        .block_on(DirectPeerServer::bind_with_blobs(
            "127.0.0.1:0",
            store,
            blob_store,
        ))
        .expect("bind direct benchmark peer");
    let endpoint = server
        .local_addr()
        .expect("read local benchmark peer address")
        .to_string();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = rt.spawn(async move {
        let _ = server.serve_until_shutdown(shutdown_rx).await;
    });

    DirectSyncFixture {
        _temp_dir: temp_dir,
        target,
        workspace_id,
        peer: PeerAddress {
            peer_id: PeerId("benchmark-source".to_owned()),
            endpoint,
        },
        shutdown: Some(shutdown_tx),
        server_task,
    }
}

#[allow(unsafe_code)]
fn take_ffi_string(value: *mut c_char) -> String {
    assert!(!value.is_null(), "FFI returned null string");
    // SAFETY: `value` was allocated by a Chaft FFI entrypoint returning an owned NUL-terminated string.
    let text = unsafe { CStr::from_ptr(value).to_string_lossy().into_owned() };
    // SAFETY: `value` is owned by this caller and released exactly once via `chaft_string_free`.
    unsafe { chaft_string_free(value) };
    text
}

fn bench_runtime_append(c: &mut Criterion) {
    c.bench_function("runtime_append/encrypted_message_after_128_events", |b| {
        b.iter_batched(
            || runtime_fixture(BASE_MESSAGE_COUNT),
            |fixture| {
                let created = fixture
                    .runtime
                    .send_message(
                        fixture.workspace_id,
                        fixture.channel_id,
                        "new benchmark message",
                    )
                    .expect("append benchmark message");
                black_box(created.event_id);
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_core_materialization(c: &mut Criterion) {
    let fixture = materialization_fixture(MATERIALIZATION_EVENT_COUNT);
    c.bench_function(
        "core_materialization/reverse_causal_chain_512_events",
        |b| {
            b.iter_batched(
                || {
                    let mut state = WorkspaceState::new(fixture.workspace_id.clone());
                    state
                        .apply(&fixture.root)
                        .expect("apply benchmark workspace root");
                    state
                        .apply(&fixture.channel)
                        .expect("apply benchmark channel");
                    state
                },
                |mut state| {
                    let report = state
                        .apply_batch(black_box(fixture.reverse_causal_chain.as_slice()))
                        .expect("materialize benchmark causal chain");
                    black_box(report.applied_events.len());
                },
                BatchSize::SmallInput,
            );
        },
    );
}

fn bench_snapshot_hydration(c: &mut Criterion) {
    let fixture = runtime_fixture(SNAPSHOT_MESSAGE_COUNT);
    c.bench_function("snapshot_hydration/decrypted_latest_256_events", |b| {
        b.iter(|| {
            let snapshot = fixture
                .runtime
                .decrypted_workspace_snapshot(black_box(fixture.workspace_id.clone()))
                .expect("hydrate decrypted snapshot");
            black_box(snapshot.timeline.len());
        });
    });
}

fn bench_search(c: &mut Criterion) {
    let fixture = runtime_fixture(SNAPSHOT_MESSAGE_COUNT);
    c.bench_function("search/message_query_256_events", |b| {
        b.iter(|| {
            let hits = fixture
                .runtime
                .search_workspace_messages(
                    black_box(fixture.workspace_id.clone()),
                    black_box("search-token"),
                )
                .expect("search benchmark workspace");
            black_box(hits.hit_count);
        });
    });
}

fn bench_app_projection(c: &mut Criterion) {
    let (fixture, events) = runtime_events_fixture(SNAPSHOT_MESSAGE_COUNT);
    let options = WorkspaceSnapshotOptions::latest(128);
    c.bench_function("app_projection/latest_snapshot_256_events", |b| {
        b.iter(|| {
            let snapshot = WorkspaceSnapshot::from_events_with_options(
                black_box(fixture.workspace_id.clone()),
                black_box(events.as_slice()),
                black_box(&options),
            )
            .expect("project benchmark app snapshot");
            black_box(snapshot.timeline.len());
            black_box(snapshot.channels.len());
        });
    });
}

fn bench_direct_sync(c: &mut Criterion) {
    let rt = Runtime::new().expect("create benchmark tokio runtime");
    c.bench_function("sync_pull/direct_tcp_96_events", |b| {
        b.iter_batched(
            || direct_sync_fixture(&rt, SYNC_MESSAGE_COUNT, false),
            |fixture| {
                rt.block_on(async move {
                    let report = fixture
                        .target
                        .pull_workspace_direct(
                            &DirectTransport,
                            &fixture.peer,
                            fixture.workspace_id.clone(),
                        )
                        .await
                        .expect("pull benchmark workspace");
                    black_box(report.fetched_event_count);
                    fixture.shutdown().await;
                });
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_no_change_direct_sync(c: &mut Criterion) {
    let rt = Runtime::new().expect("create benchmark tokio runtime");
    let mut group = c.benchmark_group("sync_no_change_96_events");

    let optimized = direct_sync_fixture(&rt, SYNC_MESSAGE_COUNT, false);
    rt.block_on(optimized.target.sync_workspace_direct(
        &DirectTransport,
        &optimized.peer,
        optimized.workspace_id.clone(),
    ))
    .expect("prime optimized no-change sync");
    group.bench_function("single_inventory_delta_plan", |b| {
        b.iter(|| {
            let report = rt
                .block_on(optimized.target.sync_workspace_direct(
                    &DirectTransport,
                    &optimized.peer,
                    optimized.workspace_id.clone(),
                ))
                .expect("optimized no-change sync");
            black_box(report.pulled.fetched_event_count);
        });
    });
    rt.block_on(optimized.shutdown());

    let legacy = direct_sync_fixture(&rt, SYNC_MESSAGE_COUNT, false);
    rt.block_on(legacy.target.sync_workspace_direct(
        &DirectTransport,
        &legacy.peer,
        legacy.workspace_id.clone(),
    ))
    .expect("prime composed no-change sync");
    group.bench_function("legacy_publish_then_pull", |b| {
        b.iter(|| {
            let published = rt
                .block_on(legacy.target.publish_workspace_direct(
                    &DirectTransport,
                    &legacy.peer,
                    legacy.workspace_id.clone(),
                ))
                .expect("legacy no-change publish");
            let pulled = rt
                .block_on(legacy.target.pull_workspace_direct(
                    &DirectTransport,
                    &legacy.peer,
                    legacy.workspace_id.clone(),
                ))
                .expect("legacy no-change pull");
            black_box((published.published_event_count, pulled.fetched_event_count));
        });
    });
    rt.block_on(legacy.shutdown());
    group.finish();
}

fn bench_blob_transfer(c: &mut Criterion) {
    let rt = Runtime::new().expect("create benchmark tokio runtime");
    c.bench_function("blob_transfer/direct_pull_256kb_attachment", |b| {
        b.iter_batched(
            || direct_sync_fixture(&rt, 24, true),
            |fixture| {
                rt.block_on(async move {
                    let report = fixture
                        .target
                        .pull_workspace_direct(
                            &DirectTransport,
                            &fixture.peer,
                            fixture.workspace_id.clone(),
                        )
                        .await
                        .expect("pull benchmark attachment");
                    black_box(report.fetched_blob_count);
                    fixture.shutdown().await;
                });
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_ffi_json(c: &mut Criterion) {
    let fixture = runtime_fixture(SNAPSHOT_MESSAGE_COUNT);
    let data_dir = CString::new(
        fixture
            .runtime
            .paths()
            .data_dir
            .to_string_lossy()
            .into_owned(),
    )
    .expect("runtime path has no interior nul");
    let workspace_id =
        CString::new(fixture.workspace_id.0.clone()).expect("workspace ID has no interior nul");
    c.bench_function("ffi_json/decrypted_latest_snapshot_256_events", |b| {
        b.iter(|| {
            #[allow(unsafe_code)]
            // SAFETY: `data_dir` and `workspace_id` are valid NUL-terminated UTF-8 CStrings.
            let json = unsafe {
                chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json(
                    data_dir.as_ptr(),
                    std::ptr::null(),
                    workspace_id.as_ptr(),
                    128,
                )
            };
            black_box(take_ffi_string(json).len());
        });
    });
}

criterion_group!(
    hot_paths,
    bench_core_materialization,
    bench_runtime_append,
    bench_snapshot_hydration,
    bench_search,
    bench_app_projection,
    bench_direct_sync,
    bench_no_change_direct_sync,
    bench_blob_transfer,
    bench_ffi_json
);
criterion_main!(hot_paths);
