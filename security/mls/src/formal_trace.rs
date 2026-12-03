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
    group_creators: HashMap<String, String>,
    apply_commit_depth: usize,
}

impl TraceState {
    fn new() -> Self {
        Self {
            initialized_from_env: false,
            writer: None,
            group_creators: HashMap::new(),
            apply_commit_depth: 0,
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
    guard.group_creators.clear();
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

pub(crate) fn record_creator(group_id: &str, creator: &str) {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .group_creators
        .insert(group_id.to_owned(), creator.to_owned());
}

pub(crate) fn is_creator(group_id: &str, identity: &str) -> bool {
    let guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .group_creators
        .get(group_id)
        .is_some_and(|creator| creator == identity)
}

pub(crate) fn push_suppress_apply_commit() {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.apply_commit_depth = guard.apply_commit_depth.saturating_add(1);
}

pub(crate) fn pop_suppress_apply_commit() {
    let mut guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.apply_commit_depth = guard.apply_commit_depth.saturating_sub(1);
}

pub(crate) fn apply_commit_suppressed() -> bool {
    let guard = trace_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.apply_commit_depth > 0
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
