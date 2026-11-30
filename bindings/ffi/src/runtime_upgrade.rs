use std::ffi::c_char;

use chaft_runtime::{
    EncryptedBackupExportSummary, EncryptedBackupRestoreSummary, LocalRuntime, StorageFormatStatus,
};
use serde::Serialize;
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
