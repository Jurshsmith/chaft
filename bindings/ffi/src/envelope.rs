use std::{
    ffi::{CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
};

use serde::Serialize;
use zeroize::Zeroizing;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FfiResult<T>
where
    T: Serialize,
{
    ok: bool,
    value: Option<T>,
    error: Option<FfiError>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FfiError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

pub(crate) fn result_envelope<T, F>(build: F) -> FfiResult<T>
where
    T: Serialize,
    F: FnOnce() -> Result<T, FfiError>,
{
    match catch_unwind(AssertUnwindSafe(build)) {
        Ok(Ok(value)) => FfiResult {
            ok: true,
            value: Some(value),
            error: None,
        },
        Ok(Err(error)) => FfiResult {
            ok: false,
            value: None,
            error: Some(error),
        },
        Err(_) => FfiResult {
            ok: false,
            value: None,
            error: Some(ffi_error(
                "ffi_panic",
                "internal panic intercepted at FFI boundary",
            )),
        },
    }
}

pub(crate) fn ffi_error(code: &'static str, message: impl Into<String>) -> FfiError {
    FfiError {
        code,
        message: message.into(),
    }
}

pub(crate) fn ffi_catch_bool(f: impl FnOnce() -> bool) -> bool {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(false)
}

pub(crate) fn ffi_catch_c_string(f: impl FnOnce() -> *mut c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| into_c_string(&FfiResult::<()>::panic_error()))
}

impl<T: Serialize> FfiResult<T> {
    fn panic_error() -> Self {
        Self {
            ok: false,
            value: None,
            error: Some(ffi_error(
                "ffi_panic",
                "internal panic intercepted at FFI boundary",
            )),
        }
    }
}

pub(crate) fn into_c_string<T>(value: &T) -> *mut c_char
where
    T: Serialize,
{
    catch_unwind(AssertUnwindSafe(|| {
        let Some(json) = serde_json::to_string(value).ok().map(Zeroizing::new) else {
            return ptr::null_mut();
        };
        match CString::new(json.as_str()).ok() {
            Some(value) => value.into_raw(),
            None => ptr::null_mut(),
        }
    }))
    .unwrap_or(ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_envelope_intercepts_panics_without_unwinding() {
        let envelope: FfiResult<()> = result_envelope(|| -> Result<(), FfiError> {
            panic!("simulated internal failure");
        });
        assert!(!envelope.ok);
        assert_eq!(
            envelope.error.as_ref().map(|error| error.code),
            Some("ffi_panic")
        );
    }

    #[test]
    fn ffi_catch_bool_returns_false_on_panic() {
        assert!(!ffi_catch_bool(|| panic!("simulated bool panic")));
    }
}
