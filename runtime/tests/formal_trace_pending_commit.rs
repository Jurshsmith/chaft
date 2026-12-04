#![cfg(feature = "formal-trace")]

use std::{fs, path::PathBuf, thread};

use chaft_runtime::LocalRuntime;
use chaft_types::WorkspaceId;

fn trace_output_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHAFT_FORMAL_TRACE_OUT_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/formal-traces")
}

#[test]
fn formal_trace_pending_commit_emits_valid_green_trace() -> Result<(), Box<dyn std::error::Error>> {
    let trace_path = trace_output_dir().join("pending_commit.jsonl");
    chaft_runtime::formal_trace::set_output_path(&trace_path)?;

    let tempdir = tempfile::tempdir()?;
    let runtime = LocalRuntime::open(tempdir.path(), None)?;
    let created = runtime.create_workspace("Formal Trace", "general")?;
    let workspace_id = WorkspaceId(created.workspace_id);

    // Op 1 (w1): successful key rotation + SQLite append + durable marker commit.
    let rot1 = runtime.rotate_workspace_key(workspace_id.clone())?;
    assert_eq!(rot1.epoch, 2);

    // Op 2 (w1): simulated SQLite append failure triggers RollbackGuard restoring epoch 2.
    {
        let conn = rusqlite::Connection::open(&runtime.paths().event_store)?;
        conn.execute_batch(
            "CREATE TRIGGER formal_trace_fail_append BEFORE INSERT ON events \
             BEGIN SELECT RAISE(ABORT, 'simulated append failure'); END;",
        )?;
    }
    let failed_rot = runtime.rotate_workspace_key(workspace_id.clone());
    assert!(failed_rot.is_err());
    {
        let conn = rusqlite::Connection::open(&runtime.paths().event_store)?;
        conn.execute_batch("DROP TRIGGER formal_trace_fail_append;")?;
    }

    // Op 3 (w2): second writer thread performs a clean rotation after rollback.
    let data_dir = tempdir.path().to_path_buf();
    let ws_for_w2 = workspace_id.clone();
    let w2_handle = thread::spawn(move || -> Result<u64, String> {
        let rt2 = LocalRuntime::open(&data_dir, None).map_err(|e| e.to_string())?;
        let rot3 = rt2
            .rotate_workspace_key(ws_for_w2)
            .map_err(|e| e.to_string())?;
        Ok(rot3.epoch)
    });
    let w2_epoch = w2_handle
        .join()
        .map_err(|_| "writer thread panicked")?
        .map_err(|e| format!("writer thread failed: {e}"))?;
    assert_eq!(w2_epoch, 3);

    // Op 4: simulated crash after WriteKeyFile before SQLite append, then reboot reconciliation.
    let crashed_epoch =
        runtime.formal_trace_simulate_uncommitted_rotation_crash(workspace_id.clone())?;
    assert_eq!(crashed_epoch, 4);
    let recovered_rt = LocalRuntime::open(tempdir.path(), None)?;
    let recovered_epoch = recovered_rt
        .formal_trace_workspace_key_epoch(&workspace_id)?
        .ok_or("missing recovered workspace key")?;
    assert_eq!(recovered_epoch, 3);

    chaft_runtime::formal_trace::flush();
    let contents = fs::read_to_string(&trace_path)?;
    let lines: Vec<&str> = contents.lines().collect();
    assert_eq!(lines.len(), 17);
    assert!(contents.contains("\"Crash\""));
    assert!(contents.contains("\"ReconcileMarker\""));
    assert!(contents.contains("\"FinishReconcile\""));
    Ok(())
}
