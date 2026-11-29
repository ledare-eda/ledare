// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Maps Rust `std::io::Error` values to Python's PEP 3151 `OSError` subclass
//! names and Rust's native `<path>: <error>` / `<error>` wording so Ledare's
//! Rust programs report consistent `<Class>: <words>` diagnostics across the
//! Python process boundary.

use std::io::ErrorKind;
use std::path::Path;

/// Maps a POSIX errno value to Python's matching PEP 3151 `OSError` subclass
/// name (or `"OSError"` when no subclass applies).
pub fn errno_class(code: i32) -> &'static str {
    if code == libc::EWOULDBLOCK {
        return "BlockingIOError";
    }
    match code {
        libc::EACCES | libc::EPERM => "PermissionError",
        libc::ENOENT => "FileNotFoundError",
        libc::ESRCH => "ProcessLookupError",
        libc::EINTR => "InterruptedError",
        libc::ECHILD => "ChildProcessError",
        libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS => "BlockingIOError",
        libc::EEXIST => "FileExistsError",
        libc::ENOTDIR => "NotADirectoryError",
        libc::EISDIR => "IsADirectoryError",
        libc::EPIPE | libc::ESHUTDOWN => "BrokenPipeError",
        libc::ECONNABORTED => "ConnectionAbortedError",
        libc::ECONNRESET => "ConnectionResetError",
        libc::ETIMEDOUT => "TimeoutError",
        libc::ECONNREFUSED => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// Maps a Rust `std::io::Error` to Python's matching PEP 3151 `OSError`
/// subclass name: checks `raw_os_error()` first so POSIX errnos without a
/// dedicated `ErrorKind` (such as `EINPROGRESS`, `EALREADY`, `ESHUTDOWN`,
/// `ECHILD`, and `ESRCH`) keep their Python subclass, and falls back to
/// `ErrorKind` when the error carries no raw OS error code.
pub fn os_class(error: &std::io::Error) -> &'static str {
    if let Some(code) = error.raw_os_error() {
        return errno_class(code);
    }
    match error.kind() {
        ErrorKind::PermissionDenied => "PermissionError",
        ErrorKind::NotFound => "FileNotFoundError",
        ErrorKind::Interrupted => "InterruptedError",
        ErrorKind::WouldBlock => "BlockingIOError",
        ErrorKind::AlreadyExists => "FileExistsError",
        ErrorKind::NotADirectory => "NotADirectoryError",
        ErrorKind::IsADirectory => "IsADirectoryError",
        ErrorKind::BrokenPipe => "BrokenPipeError",
        ErrorKind::ConnectionAborted => "ConnectionAbortedError",
        ErrorKind::ConnectionReset => "ConnectionResetError",
        ErrorKind::TimedOut => "TimeoutError",
        ErrorKind::ConnectionRefused => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// Formats an `io::Error` for `path` as `(class, "<path>: <error>")`, using
/// lossy UTF-8 display for `path` (no surrogate escapes) and Rust's native
/// `io::Error` wording.
pub fn os_error(error: &std::io::Error, path: &Path) -> (&'static str, String) {
    (os_class(error), format!("{}: {error}", path.display()))
}

/// Formats an `io::Error` with no associated path as `(class, "<error>")`.
pub fn os_error_of(error: &std::io::Error) -> (&'static str, String) {
    (os_class(error), error.to_string())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    #[test]
    fn pep_3151_errno_table_maps_every_subclass() {
        for (code, expected) in [
            (libc::EPERM, "PermissionError"),
            (libc::EACCES, "PermissionError"),
            (libc::ENOENT, "FileNotFoundError"),
            (libc::ESRCH, "ProcessLookupError"),
            (libc::EINTR, "InterruptedError"),
            (libc::ECHILD, "ChildProcessError"),
            (libc::EAGAIN, "BlockingIOError"),
            (libc::EWOULDBLOCK, "BlockingIOError"),
            (libc::EALREADY, "BlockingIOError"),
            (libc::EINPROGRESS, "BlockingIOError"),
            (libc::EEXIST, "FileExistsError"),
            (libc::ENOTDIR, "NotADirectoryError"),
            (libc::EISDIR, "IsADirectoryError"),
            (libc::EPIPE, "BrokenPipeError"),
            (libc::ESHUTDOWN, "BrokenPipeError"),
            (libc::ECONNABORTED, "ConnectionAbortedError"),
            (libc::ECONNRESET, "ConnectionResetError"),
            (libc::ETIMEDOUT, "TimeoutError"),
            (libc::ECONNREFUSED, "ConnectionRefusedError"),
            (libc::EIO, "OSError"),
            (libc::EINVAL, "OSError"),
            (libc::ENAMETOOLONG, "OSError"),
        ] {
            let err = std::io::Error::from_raw_os_error(code);
            assert_eq!(errno_class(code), expected, "errno {code}");
            assert_eq!(os_class(&err), expected, "io::Error for errno {code}");
        }
    }

    #[test]
    fn error_kind_fallback_maps_non_raw_errors() {
        for (kind, expected) in [
            (ErrorKind::PermissionDenied, "PermissionError"),
            (ErrorKind::NotFound, "FileNotFoundError"),
            (ErrorKind::Interrupted, "InterruptedError"),
            (ErrorKind::WouldBlock, "BlockingIOError"),
            (ErrorKind::AlreadyExists, "FileExistsError"),
            (ErrorKind::NotADirectory, "NotADirectoryError"),
            (ErrorKind::IsADirectory, "IsADirectoryError"),
            (ErrorKind::BrokenPipe, "BrokenPipeError"),
            (ErrorKind::ConnectionAborted, "ConnectionAbortedError"),
            (ErrorKind::ConnectionReset, "ConnectionResetError"),
            (ErrorKind::TimedOut, "TimeoutError"),
            (ErrorKind::ConnectionRefused, "ConnectionRefusedError"),
            (ErrorKind::Other, "OSError"),
            (ErrorKind::InvalidData, "OSError"),
        ] {
            let err = std::io::Error::new(kind, "synthetic");
            assert_eq!(err.raw_os_error(), None);
            assert_eq!(os_class(&err), expected, "kind {kind:?}");
        }
    }

    #[test]
    fn os_error_formats_path_lossily_and_keeps_rust_wording() {
        let missing = std::io::Error::from_raw_os_error(libc::ENOENT);
        assert_eq!(
            os_error(&missing, Path::new(OsStr::from_bytes(b"/tmp/bad-\xff"))),
            (
                "FileNotFoundError",
                "/tmp/bad-\u{fffd}: No such file or directory (os error 2)".to_string()
            )
        );
        let pipe = std::io::Error::from_raw_os_error(libc::ESHUTDOWN);
        assert_eq!(os_error_of(&pipe), ("BrokenPipeError", pipe.to_string()));
    }
}
