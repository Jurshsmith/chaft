#![allow(unsafe_code)]

use std::{
    ffi::{CString, c_char},
    fmt, slice,
};

#[cfg(not(kani))]
use zeroize::Zeroize;

/// Errors returned when validating and reading a bounded C string at the FFI boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CAbiStringError {
    NullPointer,
    TooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    InvalidUtf8(std::str::Utf8Error),
}

impl fmt::Display for CAbiStringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullPointer => f.write_str("null pointer"),
            Self::TooLarge {
                actual_bytes,
                max_bytes,
            } => write!(
                f,
                "string is too large ({actual_bytes} bytes, max {max_bytes})"
            ),
            Self::InvalidUtf8(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for CAbiStringError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidUtf8(err) => Some(err),
            Self::NullPointer | Self::TooLarge { .. } => None,
        }
    }
}

/// Reads a bounded NUL-terminated UTF-8 C string, scanning at most `max_bytes + 1` bytes.
///
/// Returns [`CAbiStringError::NullPointer`] if `value` is null,
/// [`CAbiStringError::TooLarge`] if no NUL byte appears within `0..=max_bytes`,
/// or [`CAbiStringError::InvalidUtf8`] if the NUL-terminated prefix is not valid UTF-8.
///
/// # Safety
///
/// If `value` is non-null, it must be valid for reads up to `max_bytes.saturating_add(1)` bytes
/// or up to and including the first NUL byte if one appears earlier, and the underlying memory
/// must remain immutable for the duration of this call.
pub unsafe fn read_c_string_with_max_bytes(
    value: *const c_char,
    max_bytes: usize,
) -> Result<String, CAbiStringError> {
    if value.is_null() {
        return Err(CAbiStringError::NullPointer);
    }

    for actual_bytes in 0..=max_bytes {
        // SAFETY: `value` is non-null and the caller guarantees readability up to
        // `max_bytes + 1` bytes or the first NUL byte. Stopping immediately on NUL
        // ensures we never read past `max_bytes + 1` bytes.
        let byte = unsafe { *value.add(actual_bytes) };
        if byte == 0 {
            // SAFETY: Bytes `0..actual_bytes` were already scanned above and found non-NUL,
            // so `value` points to `actual_bytes` readable, initialized bytes.
            let bytes = unsafe { slice::from_raw_parts(value.cast::<u8>(), actual_bytes) };
            let text = std::str::from_utf8(bytes).map_err(CAbiStringError::InvalidUtf8)?;
            return Ok(text.to_owned());
        }
    }

    Err(CAbiStringError::TooLarge {
        actual_bytes: max_bytes.saturating_add(1),
        max_bytes,
    })
}

/// Reads an optional bounded NUL-terminated UTF-8 C string, returning `Ok(None)` if `value` is null.
///
/// # Safety
///
/// Same safety preconditions as [`read_c_string_with_max_bytes`].
pub unsafe fn optional_c_string_with_max_bytes(
    value: *const c_char,
    max_bytes: usize,
) -> Result<Option<String>, CAbiStringError> {
    if value.is_null() {
        return Ok(None);
    }

    // SAFETY: `value` is non-null and the caller upholds `read_c_string_with_max_bytes`.
    unsafe { read_c_string_with_max_bytes(value, max_bytes) }.map(Some)
}

/// Allocates a NUL-terminated raw C string from `text`, returning `None` if `text` contains an
/// interior NUL byte.
///
/// Any `Some(ptr)` returned by this function must eventually be freed via
/// [`free_zeroized_c_string`].
pub fn into_raw_c_string(text: &str) -> Option<*mut c_char> {
    CString::new(text).ok().map(CString::into_raw)
}

/// Zeroizes the buffer (including the trailing NUL byte) and frees a C string allocated by
/// `CString::into_raw`. Null pointers are ignored.
///
/// # Safety
///
/// `value` must be either null or a pointer previously returned by `CString::into_raw` (for
/// example via [`into_raw_c_string`]) and not yet freed.
pub unsafe fn free_zeroized_c_string(value: *mut c_char) {
    if value.is_null() {
        return;
    }

    #[cfg(not(kani))]
    {
        // SAFETY: Caller contract requires `value` to be a pointer previously allocated via
        // `CString::into_raw`, freed at most once. `CString::from_raw` recovers the exact
        // allocation length by scanning to the terminating NUL; `into_bytes_with_nul` transfers
        // ownership of that same heap buffer without copying so `zeroize()` overwrites every
        // byte via volatile writes before the buffer is dropped and freed.
        let mut bytes = unsafe { CString::from_raw(value) }.into_bytes_with_nul();
        bytes.zeroize();
    }

    #[cfg(kani)]
    {
        // Under Kani/CBMC, `CString::from_raw` calls foreign `libc::strlen` and `zeroize`'s
        // optimization barrier emits inline `asm!`, neither of which CBMC lowers natively.
        // Reclaim the exact `Box<[u8]>` buffer allocated by `CString::into_raw` via an explicit
        // NUL scan and overwrite every byte (including trailing NUL) with `write_volatile`
        // before dropping.
        // SAFETY: Caller contract requires `value` to be a pointer previously allocated via
        // `CString::into_raw`, freed at most once.
        unsafe {
            let mut len = 0usize;
            while *value.add(len) != 0 {
                len += 1;
            }
            let slice = slice::from_raw_parts_mut(value.cast::<u8>(), len + 1);
            let mut boxed: Box<[u8]> = Box::from_raw(slice);
            for byte in &mut *boxed {
                std::ptr::write_volatile(byte, 0);
            }
            drop(boxed);
        }
    }
}

#[cfg(test)]
mod miri_tests {
    use super::*;

    #[test]
    fn miri_read_c_string_rejects_null() {
        // SAFETY: Null pointer is explicitly permitted and rejected.
        let err = unsafe { read_c_string_with_max_bytes(std::ptr::null(), 16) }
            .expect_err("null pointer must fail");
        assert_eq!(err, CAbiStringError::NullPointer);
    }

    #[test]
    fn miri_read_c_string_accepts_exact_boundary() {
        let exact = CString::new("abcd").expect("cstring");
        // SAFETY: `exact` is NUL-terminated with 4 payload bytes (5 bytes total).
        let parsed = unsafe { read_c_string_with_max_bytes(exact.as_ptr(), 4) }
            .expect("exact boundary must succeed");
        assert_eq!(parsed, "abcd");
    }

    #[test]
    fn miri_read_c_string_never_reads_past_max_bytes_plus_one() {
        // Exact length `max_bytes + 1` = 5 with no NUL terminator. Under Miri, reading
        // index 5 would immediately fail with out-of-bounds UB.
        let unterminated = [b'a' as c_char; 5];
        // SAFETY: `unterminated` is valid for 5 bytes = `max_bytes + 1` for `max_bytes = 4`.
        let err = unsafe { read_c_string_with_max_bytes(unterminated.as_ptr(), 4) }
            .expect_err("unterminated buffer of length max_bytes + 1 must fail");
        assert_eq!(
            err,
            CAbiStringError::TooLarge {
                actual_bytes: 5,
                max_bytes: 4,
            }
        );
    }

    #[test]
    fn miri_read_c_string_rejects_invalid_utf8() {
        let bad_utf8: [u8; 3] = [0xff, 0xfe, 0x00];
        // SAFETY: `bad_utf8` is a valid NUL-terminated 3-byte buffer.
        let err = unsafe { read_c_string_with_max_bytes(bad_utf8.as_ptr().cast::<c_char>(), 8) }
            .expect_err("invalid UTF-8 must fail");
        assert!(matches!(err, CAbiStringError::InvalidUtf8(_)));
    }

    #[test]
    fn miri_optional_c_string_handles_null_and_valid() {
        // SAFETY: Null pointer is explicitly permitted.
        let none = unsafe { optional_c_string_with_max_bytes(std::ptr::null(), 8) }
            .expect("null optional is None");
        assert_eq!(none, None);

        let valid = CString::new("hello").expect("cstring");
        // SAFETY: `valid` is a valid NUL-terminated C string.
        let some = unsafe { optional_c_string_with_max_bytes(valid.as_ptr(), 8) }
            .expect("valid optional must succeed");
        assert_eq!(some.as_deref(), Some("hello"));
    }

    #[test]
    fn miri_into_raw_c_string_rejects_interior_nul() {
        assert_eq!(into_raw_c_string("ab\0cd"), None);
    }

    #[test]
    fn miri_into_raw_read_and_free_zeroized_roundtrip_without_leaks() {
        // SAFETY: Null pointer is explicitly permitted by `free_zeroized_c_string`.
        unsafe {
            free_zeroized_c_string(std::ptr::null_mut());
        }

        let raw = into_raw_c_string("sensitive_passphrase_material")
            .expect("valid string allocates raw c_char");
        // SAFETY: `raw` is a valid NUL-terminated C string from `into_raw_c_string`.
        let parsed = unsafe { read_c_string_with_max_bytes(raw, 64) }
            .expect("reading allocated string must succeed");
        assert_eq!(parsed, "sensitive_passphrase_material");

        // SAFETY: `raw` was returned by `into_raw_c_string` and is freed once.
        unsafe {
            free_zeroized_c_string(raw);
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_read_c_string_rejects_null_pointer() {
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 8);
        // SAFETY: Null pointer is explicitly permitted and rejected.
        let result = unsafe { read_c_string_with_max_bytes(std::ptr::null(), max_bytes) };
        assert!(matches!(result, Err(CAbiStringError::NullPointer)));
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_read_c_string_with_max_bytes_bounds_length() {
        let mut buf: [u8; 8] = kani::any();
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 4);
        // Ensure the buffer is NUL-terminated within its allocation so reads up to
        // max_bytes + 1 (at most 5) are always in-bounds.
        buf[7] = 0;
        let ptr = buf.as_ptr().cast::<c_char>();
        // SAFETY: `buf` is 8 bytes long and NUL-terminated with `max_bytes <= 4`.
        if let Ok(parsed) = unsafe { read_c_string_with_max_bytes(ptr, max_bytes) } {
            assert!(parsed.len() <= max_bytes);
        }
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_read_c_string_never_reads_past_bound() {
        let buf: [u8; 5] = kani::any();
        let ptr = buf.as_ptr().cast::<c_char>();
        // SAFETY: `buf` has exact length 5 = `max_bytes + 1` for `max_bytes = 4`.
        let result = unsafe { read_c_string_with_max_bytes(ptr, 4) };
        if let Ok(parsed) = result {
            assert!(parsed.len() <= 4);
        }
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_optional_c_string_handles_null() {
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 8);
        // SAFETY: Null pointer is explicitly permitted.
        let res = unsafe { optional_c_string_with_max_bytes(std::ptr::null(), max_bytes) };
        assert!(matches!(res, Ok(None)));
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_free_zeroized_c_string_handles_null() {
        // SAFETY: Null pointer is explicitly permitted.
        unsafe {
            free_zeroized_c_string(std::ptr::null_mut());
        }
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn kani_into_raw_and_free_zeroized_roundtrip() {
        let raw = into_raw_c_string("ok");
        assert!(raw.is_some());
        if let Some(ptr) = raw {
            // SAFETY: `ptr` was returned by `into_raw_c_string` for `"ok"`.
            let read = unsafe { read_c_string_with_max_bytes(ptr, 4) };
            assert!(matches!(read, Ok(ref text) if text == "ok"));
            // SAFETY: `ptr` was allocated by `CString::into_raw` and is freed once.
            unsafe {
                free_zeroized_c_string(ptr);
            }
        }
    }
}
