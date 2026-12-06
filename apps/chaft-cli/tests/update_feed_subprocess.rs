#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

fn run_cli(data_dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_chaft-cli"))
        .arg("--data-dir")
        .arg(data_dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("CLI subprocess should run")
}

#[test]
fn update_feed_key_ceremony_sign_verify_and_tamper_detection_succeed_without_data_dir() {
    let temp = tempfile::tempdir().unwrap();
    let missing_data_dir = temp.path().join("uncreated-data-dir");

    let root_key_path = temp.path().join("root-1.json");
    let feed_key_path = temp.path().join("feed-signer.json");
    let trust_store_path = temp.path().join("root-trust-anchors.json");
    let delegation_path = temp.path().join("delegation.json");
    let raw_feed_path = temp.path().join("stable-feed-raw.json");
    let signed_feed_path = temp.path().join("stable.v2.json");

    // 1. init-key root
    let out_root = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "init-key",
            "--out",
            root_key_path.to_str().unwrap(),
            "--label",
            "Root 1",
        ],
    );
    assert!(
        out_root.status.success(),
        "init-key root failed: {}",
        String::from_utf8_lossy(&out_root.stderr)
    );
    let root_anchor: serde_json::Value = serde_json::from_slice(&out_root.stdout).unwrap();

    // 2. init-key feed signer
    let out_signer = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "init-key",
            "--out",
            feed_key_path.to_str().unwrap(),
            "--label",
            "CI Signer",
        ],
    );
    assert!(out_signer.status.success());
    let signer_anchor: serde_json::Value = serde_json::from_slice(&out_signer.stdout).unwrap();

    let trust_store = serde_json::json!({
        "schemaVersion": 2,
        "threshold": 1,
        "ceremonyPending": false,
        "roots": [root_anchor],
    });
    fs::write(
        &trust_store_path,
        serde_json::to_vec_pretty(&trust_store).unwrap(),
    )
    .unwrap();

    let now: i64 = 1_800_000_000;
    let now_str = now.to_string();

    // 3. delegate
    let out_delegate = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "delegate",
            "--root-key",
            root_key_path.to_str().unwrap(),
            "--delegation-version",
            "1",
            "--min-feed-sequence",
            "1",
            "--signer-pub",
            signer_anchor["publicKeyHex"].as_str().unwrap(),
            "--channels",
            "stable,canary",
            "--valid-days",
            "30",
            "--not-before-unix-secs",
            &now_str,
            "--out",
            delegation_path.to_str().unwrap(),
        ],
    );
    assert!(
        out_delegate.status.success(),
        "delegate failed: {}",
        String::from_utf8_lossy(&out_delegate.stderr)
    );

    // 4. write raw UpdateFeedV2 JSON and sign
    let raw_feed = serde_json::json!({
        "schemaVersion": 2,
        "feedType": "chaft.update-feed.v2",
        "channel": "stable",
        "sequence": 2,
        "publishedAt": "2027-01-15T08:00:00Z",
        "expiresAt": "2027-02-14T08:00:00Z",
        "storageFormatVersion": 2,
        "protocolVersion": 1,
        "policy": {
            "minimumSupportedVersion": "0.1.0",
            "recommendedVersion": "0.1.0",
            "deprecatedRanges": [],
            "revokedVersions": [],
            "rollout": { "percentage": 100, "seed": "v0.1.0" }
        },
        "targets": {
            "macos-arm64": {
                "version": "0.1.0",
                "bundleVersion": "100900",
                "tag": "v0.1.0",
                "publishedAt": "2027-01-15T08:00:00Z",
                "signingStatus": "notarized",
                "minimumOsVersion": "12.0",
                "filename": "Chaft-0.1.0-macOS-arm64.dmg",
                "downloadUrl": "https://chaft.ai/releases/download/v0.1.0/Chaft-0.1.0-macOS-arm64.dmg",
                "releasePageUrl": "https://chaft.ai/releases/0.1.0/",
                "sha256": "a".repeat(64),
                "sizeBytes": 44000000,
                "storageFormatVersion": 2,
                "minReaderStorageFormatVersion": 1,
                "protocolVersion": 1
            }
        }
    });
    fs::write(
        &raw_feed_path,
        serde_json::to_vec_pretty(&raw_feed).unwrap(),
    )
    .unwrap();

    let out_sign = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "sign",
            "--signer-key",
            feed_key_path.to_str().unwrap(),
            "--delegation",
            delegation_path.to_str().unwrap(),
            "--feed",
            raw_feed_path.to_str().unwrap(),
            "--out",
            signed_feed_path.to_str().unwrap(),
        ],
    );
    assert!(
        out_sign.status.success(),
        "sign failed: {}",
        String::from_utf8_lossy(&out_sign.stderr)
    );

    // 5. verify passes
    let out_verify = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "verify",
            "--trust-store",
            trust_store_path.to_str().unwrap(),
            "--channel",
            "stable",
            "--feed",
            signed_feed_path.to_str().unwrap(),
            "--min-delegation-version",
            "1",
            "--min-sequence",
            "2",
            "--now-unix-secs",
            &now_str,
        ],
    );
    assert!(
        out_verify.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&out_verify.stderr)
    );
    let verified: serde_json::Value = serde_json::from_slice(&out_verify.stdout).unwrap();
    assert_eq!(verified["delegationVersion"], 1);
    assert_eq!(verified["feed"]["sequence"], 2);
    assert!(!missing_data_dir.exists());

    // 6. tamper and confirm verify fails non-zero
    let mut tampered: serde_json::Value =
        serde_json::from_slice(&fs::read(&signed_feed_path).unwrap()).unwrap();
    tampered["signatureBase64"] = serde_json::json!("A".repeat(86) + "==");
    fs::write(
        &signed_feed_path,
        serde_json::to_vec_pretty(&tampered).unwrap(),
    )
    .unwrap();
    let out_tampered = run_cli(
        &missing_data_dir,
        &[
            "update-feed",
            "verify",
            "--trust-store",
            trust_store_path.to_str().unwrap(),
            "--channel",
            "stable",
            "--feed",
            signed_feed_path.to_str().unwrap(),
            "--now-unix-secs",
            &now_str,
        ],
    );
    assert!(!out_tampered.status.success());
}
