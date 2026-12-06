#![allow(clippy::unwrap_used, clippy::panic)]

use std::process::{Command, Stdio};

#[test]
fn node_version_flags_report_package_version_without_creating_data_dir() {
    let temp = tempfile::tempdir().unwrap();
    let missing_data_dir = temp.path().join("uncreated-node-data-dir");

    for flag in ["--version", "-V"] {
        let output = Command::new(env!("CARGO_BIN_EXE_chaft-node"))
            .arg("--data-dir")
            .arg(&missing_data_dir)
            .arg(flag)
            .stdin(Stdio::null())
            .output()
            .expect("node subprocess should run");
        assert!(
            output.status.success(),
            "expected {flag} to succeed: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
        assert!(
            stdout.contains("chaft-node"),
            "expected {flag} stdout {stdout:?} to mention chaft-node"
        );
        assert!(
            stdout.contains(env!("CARGO_PKG_VERSION")),
            "expected {flag} stdout {stdout:?} to contain {}",
            env!("CARGO_PKG_VERSION")
        );
        assert!(
            !missing_data_dir.exists(),
            "{flag} must not create missing data dir"
        );
    }
}
