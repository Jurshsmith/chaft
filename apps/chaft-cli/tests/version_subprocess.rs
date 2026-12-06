#![allow(clippy::unwrap_used, clippy::panic)]

use std::process::{Command, Stdio};

#[test]
fn cli_version_flags_report_package_version_without_opening_data_dir() {
    let temp = tempfile::tempdir().unwrap();
    let missing_data_dir = temp.path().join("uncreated-data-dir");

    for flag in ["--version", "-V"] {
        let output = Command::new(env!("CARGO_BIN_EXE_chaft-cli"))
            .arg("--data-dir")
            .arg(&missing_data_dir)
            .arg(flag)
            .stdin(Stdio::null())
            .output()
            .expect("CLI subprocess should run");
        assert!(
            output.status.success(),
            "expected {flag} to succeed: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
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

#[test]
fn cli_version_subcommand_prints_json_without_creating_data_dir() {
    let temp = tempfile::tempdir().unwrap();
    let missing_data_dir = temp.path().join("uncreated-data-dir");

    let output = Command::new(env!("CARGO_BIN_EXE_chaft-cli"))
        .arg("--data-dir")
        .arg(&missing_data_dir)
        .arg("version")
        .stdin(Stdio::null())
        .output()
        .expect("CLI version subprocess should run");
    assert!(
        output.status.success(),
        "expected `version` subcommand to succeed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !missing_data_dir.exists(),
        "`version` subcommand must not create missing data dir"
    );

    let payload: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("version output should be valid JSON");
    assert_eq!(payload["name"], env!("CARGO_PKG_NAME"));
    assert_eq!(payload["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        payload["storageFormatVersion"],
        u64::from(chaft_runtime::CURRENT_STORAGE_FORMAT_VERSION)
    );
    assert_eq!(
        payload["minReaderStorageFormatVersion"],
        u64::from(chaft_runtime::CURRENT_MIN_READER_STORAGE_FORMAT_VERSION)
    );
    assert_eq!(
        payload["openmlsStorageVersion"],
        u64::from(chaft_runtime::CURRENT_OPENMLS_STORAGE_VERSION)
    );
}
