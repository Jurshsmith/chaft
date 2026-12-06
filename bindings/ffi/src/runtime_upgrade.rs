use std::{
    ffi::c_char,
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_runtime::{
    EncryptedBackupExportSummary, EncryptedBackupRestoreSummary, LocalRuntime, RootTrustStore,
    StorageFormatStatus, UpdatePolicyEvaluationInput, VerifiedUpdatePolicyResult,
    evaluate_update_policy, verify_signed_update_feed,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{
    envelope::{FfiResult, ffi_error, result_envelope},
    input::{FFI_PASSPHRASE_MAX_BYTES, FFI_PATH_MAX_BYTES, read_c_string_with_max_bytes},
    open_runtime_from_ffi,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpgradeShutdownPrepared {
    pub(crate) checkpointed: bool,
}

pub(crate) fn runtime_storage_format_status_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> FfiResult<StorageFormatStatus> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        runtime
            .storage_format_status()
            .map_err(|error| ffi_error("runtime_storage_format_status_failed", error.to_string()))
    })
}

pub(crate) fn runtime_prepare_for_upgrade_shutdown_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> FfiResult<UpgradeShutdownPrepared> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let checkpointed = runtime.prepare_for_upgrade_shutdown().map_err(|error| {
            ffi_error(
                "runtime_prepare_for_upgrade_shutdown_failed",
                error.to_string(),
            )
        })?;
        Ok(UpgradeShutdownPrepared { checkpointed })
    })
}

pub(crate) fn runtime_export_encrypted_backup_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    destination_path: *const c_char,
    passphrase: *const c_char,
    include_blobs: bool,
) -> FfiResult<EncryptedBackupExportSummary> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let destination_path = read_c_string_with_max_bytes(
            destination_path,
            "destination_path",
            FFI_PATH_MAX_BYTES,
            "path_too_large",
            "destination path",
        )?;
        let passphrase = Zeroizing::new(read_c_string_with_max_bytes(
            passphrase,
            "passphrase",
            FFI_PASSPHRASE_MAX_BYTES,
            "passphrase_too_large",
            "passphrase",
        )?);
        runtime
            .export_encrypted_backup(&destination_path, passphrase.as_str(), include_blobs)
            .map_err(|error| ffi_error("runtime_export_encrypted_backup_failed", error.to_string()))
    })
}

pub(crate) fn runtime_restore_encrypted_backup_result(
    backup_path: *const c_char,
    target_data_dir: *const c_char,
    passphrase: *const c_char,
) -> FfiResult<EncryptedBackupRestoreSummary> {
    result_envelope(|| {
        let backup_path = read_c_string_with_max_bytes(
            backup_path,
            "backup_path",
            FFI_PATH_MAX_BYTES,
            "path_too_large",
            "backup path",
        )?;
        let target_data_dir = read_c_string_with_max_bytes(
            target_data_dir,
            "target_data_dir",
            FFI_PATH_MAX_BYTES,
            "path_too_large",
            "target data directory",
        )?;
        let passphrase = Zeroizing::new(read_c_string_with_max_bytes(
            passphrase,
            "passphrase",
            FFI_PASSPHRASE_MAX_BYTES,
            "passphrase_too_large",
            "passphrase",
        )?);
        LocalRuntime::restore_encrypted_backup(&backup_path, &target_data_dir, passphrase.as_str())
            .map_err(|error| {
                ffi_error("runtime_restore_encrypted_backup_failed", error.to_string())
            })
    })
}

const FFI_UPDATE_FEED_REQUEST_MAX_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerifyUpdateFeedV2Request {
    envelope_json: String,
    trust_store_json: String,
    expected_channel: String,
    current_version: String,
    target: String,
    #[serde(default)]
    current_os_version: Option<String>,
    #[serde(default)]
    install_bucket: Option<String>,
    #[serde(default)]
    now_unix_secs: Option<i64>,
    #[serde(default)]
    min_seen_delegation_version: u64,
    #[serde(default)]
    min_seen_feed_sequence: u64,
}

pub(crate) fn verify_update_feed_v2_result(
    request_json: *const c_char,
) -> FfiResult<VerifiedUpdatePolicyResult> {
    result_envelope(|| {
        let raw_request = read_c_string_with_max_bytes(
            request_json,
            "request_json",
            FFI_UPDATE_FEED_REQUEST_MAX_BYTES,
            "update_feed_request_too_large",
            "512 KiB",
        )?;
        let req: VerifyUpdateFeedV2Request = serde_json::from_str(&raw_request)
            .map_err(|err| ffi_error("invalid_update_feed_request", err.to_string()))?;
        let trust_store: RootTrustStore = serde_json::from_str(&req.trust_store_json)
            .map_err(|err| ffi_error("invalid_update_trust_store", err.to_string()))?;
        let now_secs = req.now_unix_secs.unwrap_or_else(|| {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            i64::try_from(secs).unwrap_or(i64::MAX)
        });
        let verified = verify_signed_update_feed(
            req.envelope_json.as_bytes(),
            &trust_store,
            &req.expected_channel,
            now_secs,
            req.min_seen_delegation_version,
            req.min_seen_feed_sequence,
        )
        .map_err(|err| ffi_error("update_feed_verification_failed", err.to_string()))?;
        let decision = evaluate_update_policy(
            &verified.feed,
            &UpdatePolicyEvaluationInput {
                current_version: req.current_version,
                target: req.target,
                current_os_version: req.current_os_version,
                install_bucket: req.install_bucket,
                now_unix_secs: Some(now_secs),
            },
        )
        .map_err(|err| ffi_error("update_policy_evaluation_failed", err.to_string()))?;
        Ok(VerifiedUpdatePolicyResult { verified, decision })
    })
}
