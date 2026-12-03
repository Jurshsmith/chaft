use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    future::Future,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use iroh::endpoint::Connection;
use tokio::sync::{Notify, Semaphore};

static ACQUIRE_GATE_SEQ: AtomicU64 = AtomicU64::new(0);
static ASYNC_CANCEL_SEQ: AtomicU64 = AtomicU64::new(0);
static ACQUIRE_GATE_NOTIFY: OnceLock<Notify> = OnceLock::new();
static ASYNC_CANCEL_NOTIFY: OnceLock<Notify> = OnceLock::new();

fn acquire_gate_notify() -> &'static Notify {
    ACQUIRE_GATE_NOTIFY.get_or_init(Notify::new)
}

fn async_cancel_notify() -> &'static Notify {
    ASYNC_CANCEL_NOTIFY.get_or_init(Notify::new)
}

pub fn acquire_gate_count() -> u64 {
    ACQUIRE_GATE_SEQ.load(Ordering::Acquire)
}

pub async fn wait_next_acquire_gate(prev: u64) {
    loop {
        let notified = acquire_gate_notify().notified();
        if ACQUIRE_GATE_SEQ.load(Ordering::Acquire) > prev {
            return;
        }
        notified.await;
    }
}

pub fn async_cancel_count() -> u64 {
    ASYNC_CANCEL_SEQ.load(Ordering::Acquire)
}

pub async fn wait_next_async_cancel(prev: u64) {
    loop {
        let notified = async_cancel_notify().notified();
        if ASYNC_CANCEL_SEQ.load(Ordering::Acquire) > prev {
            return;
        }
        notified.await;
    }
}

tokio::task_local! {
    static TRACE_TASK_ID: String;
}

pub struct TraceConnectionHandle {
    pub(crate) conn: Connection,
    pub(crate) sem: Arc<Semaphore>,
    pub(crate) endpoint: String,
}

impl TraceConnectionHandle {
    pub fn endpoint_key(&self) -> &str {
        &self.endpoint
    }

    pub fn stable_id(&self) -> usize {
        self.conn.stable_id()
    }
}

pub async fn scope_task<F: Future>(task_id: &str, fut: F) -> F::Output {
    TRACE_TASK_ID.scope(task_id.to_owned(), fut).await
}

pub(crate) fn current_task_id() -> String {
    TRACE_TASK_ID
        .try_with(Clone::clone)
        .unwrap_or_else(|_| "t1".to_owned())
}

struct TraceState {
    initialized_from_env: bool,
    writer: Option<BufWriter<File>>,
    endpoints: HashMap<String, String>,
    conn_ids: HashMap<usize, u64>,
    conn_endpoints: HashMap<usize, String>,
    next_conn_id: u64,
}

impl TraceState {
    fn new() -> Self {
        Self {
            initialized_from_env: false,
            writer: None,
            endpoints: HashMap::new(),
            conn_ids: HashMap::new(),
            conn_endpoints: HashMap::new(),
            next_conn_id: 1,
        }
    }

    fn ensure_env_initialized(&mut self) {
        if self.initialized_from_env {
            return;
        }
        self.initialized_from_env = true;
        if let Some(raw_path) = std::env::var_os("CHAFT_FORMAL_TRACE_PATH")
            && !raw_path.is_empty()
        {
            let path = PathBuf::from(raw_path);
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
                self.writer = Some(BufWriter::new(file));
            }
        }
    }

    fn map_ep_locked(&mut self, raw: &str) -> String {
        if let Some(existing) = self.endpoints.get(raw) {
            return existing.clone();
        }
        let label = format!("ep{}", self.endpoints.len() + 1);
        self.endpoints.insert(raw.to_owned(), label.clone());
        label
    }
}

static TRACE_STATE: OnceLock<Mutex<TraceState>> = OnceLock::new();

fn trace_state() -> &'static Mutex<TraceState> {
    TRACE_STATE.get_or_init(|| Mutex::new(TraceState::new()))
}

pub fn set_output_path(path: impl AsRef<Path>) -> std::io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.initialized_from_env = true;
    guard.writer = Some(BufWriter::new(file));
    guard.endpoints.clear();
    guard.conn_ids.clear();
    guard.conn_endpoints.clear();
    guard.next_conn_id = 1;
    Ok(())
}

pub fn flush() {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(writer) = guard.writer.as_mut() {
        let _ = writer.flush();
    }
}

pub fn unreachable_endpoint_url_for_trace() -> String {
    let fake_id = iroh::SecretKey::generate().public();
    format!("iroh://{fake_id}?addr=127.0.0.1:1")
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn emit_line_locked(guard: &mut TraceState, line: &str) {
    guard.ensure_env_initialized();
    let Some(writer) = guard.writer.as_mut() else {
        return;
    };
    let _ = writer.write_all(line.as_bytes());
    let _ = writer.write_all(b"\n");
    let _ = writer.flush();
}

pub(crate) fn emit_start_request(raw_ep: &str, cache_hit: bool) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let line = format!(
        "{{\"action\":\"StartRequest\",\"task\":{},\"ep\":{},\"cacheHit\":{}}}",
        json_escape(&task),
        json_escape(&ep),
        cache_hit
    );
    emit_line_locked(&mut guard, &line);
}

pub(crate) fn emit_acquire_gate(raw_ep: &str, cache_hit: bool) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let line = format!(
        "{{\"action\":\"AcquireGate\",\"task\":{},\"ep\":{},\"cacheHit\":{}}}",
        json_escape(&task),
        json_escape(&ep),
        cache_hit
    );
    emit_line_locked(&mut guard, &line);
    drop(guard);
    ACQUIRE_GATE_SEQ.fetch_add(1, Ordering::Release);
    acquire_gate_notify().notify_waiters();
}

pub(crate) fn emit_connect_success(raw_ep: &str, raw_stable_id: usize, evicted: &[String]) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let cid = if let Some(&existing) = guard.conn_ids.get(&raw_stable_id) {
        existing
    } else {
        let next = guard.next_conn_id;
        guard.next_conn_id = next.saturating_add(1);
        guard.conn_ids.insert(raw_stable_id, next);
        next
    };
    guard.conn_endpoints.insert(raw_stable_id, ep.clone());
    let evicted_ep = evicted
        .first()
        .map(|raw| guard.map_ep_locked(raw))
        .unwrap_or_else(|| "NONE".to_owned());
    let line = format!(
        "{{\"action\":\"ConnectSuccess\",\"task\":{},\"ep\":{},\"connId\":{},\"evictedEp\":{}}}",
        json_escape(&task),
        json_escape(&ep),
        cid,
        json_escape(&evicted_ep)
    );
    emit_line_locked(&mut guard, &line);
}

pub(crate) fn emit_connect_fail(raw_ep: &str) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let line = format!(
        "{{\"action\":\"ConnectFail\",\"task\":{},\"ep\":{}}}",
        json_escape(&task),
        json_escape(&ep)
    );
    emit_line_locked(&mut guard, &line);
}

pub(crate) fn emit_async_cancel(task: &str, raw_ep: &str) {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let line = format!(
        "{{\"action\":\"AsyncCancel\",\"task\":{},\"ep\":{}}}",
        json_escape(task),
        json_escape(&ep)
    );
    emit_line_locked(&mut guard, &line);
    drop(guard);
    ASYNC_CANCEL_SEQ.fetch_add(1, Ordering::Release);
    async_cancel_notify().notify_waiters();
}

pub(crate) fn emit_stream_outcome(raw_stable_id: usize, ok: bool) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(&cid) = guard.conn_ids.get(&raw_stable_id) else {
        return;
    };
    let ep = guard
        .conn_endpoints
        .get(&raw_stable_id)
        .cloned()
        .unwrap_or_else(|| "NONE".to_owned());
    let action = if ok { "StreamSucceed" } else { "StreamFail" };
    let line = format!(
        "{{\"action\":{},\"task\":{},\"ep\":{},\"connId\":{}}}",
        json_escape(action),
        json_escape(&task),
        json_escape(&ep),
        cid
    );
    emit_line_locked(&mut guard, &line);
}

pub(crate) fn emit_remove_if_same(raw_ep: &str, raw_stable_id: usize, removed: bool) {
    let task = current_task_id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ep = guard.map_ep_locked(raw_ep);
    let cid = guard.conn_ids.get(&raw_stable_id).copied().unwrap_or(0);
    let line = format!(
        "{{\"action\":\"RemoveAfterStreamError\",\"task\":{},\"ep\":{},\"connId\":{},\"removed\":{}}}",
        json_escape(&task),
        json_escape(&ep),
        cid,
        removed
    );
    emit_line_locked(&mut guard, &line);
}
