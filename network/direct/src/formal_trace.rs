use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

struct TraceState {
    initialized_from_env: bool,
    writer: Option<BufWriter<File>>,
    workspace_roots: HashMap<String, String>,
}

impl TraceState {
    fn new() -> Self {
        Self {
            initialized_from_env: false,
            writer: None,
            workspace_roots: HashMap::new(),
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
    guard.workspace_roots.clear();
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

pub(crate) fn record_workspace_root(workspace_id: &str, root_event_id: &str) {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .workspace_roots
        .entry(workspace_id.to_owned())
        .or_insert_with(|| root_event_id.to_owned());
}

pub(crate) fn is_forged_root(workspace_id: &str, snapshot_root_event_id: &str) -> bool {
    let guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .workspace_roots
        .get(workspace_id)
        .is_some_and(|canonical_root| canonical_root != snapshot_root_event_id)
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
