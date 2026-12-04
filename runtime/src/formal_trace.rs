use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    thread::ThreadId,
};

struct TraceState {
    initialized_from_env: bool,
    writer: Option<BufWriter<File>>,
    next_op: u64,
    writers: HashMap<ThreadId, String>,
    base_epoch_by_target: HashMap<PathBuf, u64>,
    event_ops: HashMap<String, u64>,
}

impl TraceState {
    fn new() -> Self {
        Self {
            initialized_from_env: false,
            writer: None,
            next_op: 1,
            writers: HashMap::new(),
            base_epoch_by_target: HashMap::new(),
            event_ops: HashMap::new(),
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
    guard.next_op = 1;
    guard.writers.clear();
    guard.base_epoch_by_target.clear();
    guard.event_ops.clear();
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

pub(crate) fn current_writer_id() -> String {
    let tid = std::thread::current().id();
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(existing) = guard.writers.get(&tid) {
        return existing.clone();
    }
    let label = format!("w{}", guard.writers.len() + 1);
    guard.writers.insert(tid, label.clone());
    label
}

pub(crate) fn next_op_id() -> u64 {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let op = guard.next_op;
    guard.next_op = guard.next_op.saturating_add(1);
    op
}

pub(crate) fn normalize_epoch_for_target(target: &Path, raw_epoch: u64) -> u64 {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let base = *guard
        .base_epoch_by_target
        .entry(target.to_path_buf())
        .or_insert_with(|| raw_epoch.saturating_sub(1));
    raw_epoch.saturating_sub(base)
}

pub(crate) fn record_event_op(event_id: &str, op_id: u64) {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.event_ops.insert(event_id.to_owned(), op_id);
}

pub(crate) fn lookup_event_op(event_id: &str) -> Option<u64> {
    let guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.event_ops.get(event_id).copied()
}

pub(crate) fn emit(value: &serde_json::Value) {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.ensure_env_initialized();
    let Some(writer) = guard.writer.as_mut() else {
        return;
    };
    if let Ok(line) = serde_json::to_string(value) {
        let _ = writer.write_all(line.as_bytes());
        let _ = writer.write_all(b"\n");
        let _ = writer.flush();
    }
}
