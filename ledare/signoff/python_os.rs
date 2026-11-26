//! A program's paths and files as Python's took them, which the sign-off
//! program (ledare/signoff/program, files.rs) and the pool checks'
//! programs (pool_program.rs) share: a path of the command line as
//! `pathlib.Path` keeps it, its bytes as `os.fsdecode` decodes them, and an
//! error of the system's in the class, by the name that Python's traceback
//! gives it, and the words that Python raised, `(class, words)`.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "python_os_tests.rs"]
mod tests;

/// `bytes` as Python's `os.fsdecode` decodes them, written as Python writes
/// the str to stderr: each byte that isn't UTF-8, which it decodes as a
/// lone surrogate (`surrogateescape`), as `\udcXX` (`backslashreplace`).
pub fn fs_words(bytes: &[u8]) -> String {
    let mut written = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        written.push_str(chunk.valid());
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written
}

/// Python's `repr` of `bytes` as `os.fsdecode` decodes them: that of
/// `python_format::repr`, each byte that isn't UTF-8, a lone surrogate, as
/// `\udcXX`, the quote chosen by the characters decoded.
pub fn fs_repr(bytes: &[u8]) -> String {
    let decoded: String = bytes.utf8_chunks().map(|c| c.valid()).collect();
    let quote = if decoded.contains('\'') && !decoded.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut written = String::with_capacity(bytes.len() + 2);
    written.push(quote);
    for chunk in bytes.utf8_chunks() {
        let shown = python_format::repr(chunk.valid());
        let inner = &shown[1..shown.len() - 1];
        // A part of a single quote and no double one is quoted double on its
        // own, its single quotes as they are, where the whole's are escaped.
        if quote == '\'' && shown.starts_with('"') {
            written.push_str(&inner.replace('\'', "\\'"));
        } else {
            written.push_str(inner);
        }
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written.push(quote);
    written
}

/// `path` as `pathlib.PurePosixPath` keeps it: its parts, but the empty
/// ones and `.`, under its root, `//` where it begins with two slashes and
/// no third, and `.` where it has none.
pub fn pathlib(path: &OsStr) -> PathBuf {
    let bytes = path.as_bytes();
    let root: &[u8] = if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
        b"//"
    } else if bytes.starts_with(b"/") {
        b"/"
    } else {
        b""
    };
    let parts: Vec<&[u8]> = bytes
        .split(|&b| b == b'/')
        .filter(|part| !part.is_empty() && *part != b".")
        .collect();
    let mut kept = root.to_vec();
    kept.extend(parts.join(&b'/'));
    if kept.is_empty() {
        kept.push(b'.');
    }
    PathBuf::from(OsString::from_vec(kept))
}

/// The subclass of `OSError` that Python raises of the system's error
/// `code`, Linux's (Objects/exceptions.c's `errnomap`).
pub fn os_class(code: i32) -> &'static str {
    match code {
        1 | 13 => "PermissionError",
        2 => "FileNotFoundError",
        3 => "ProcessLookupError",
        4 => "InterruptedError",
        10 => "ChildProcessError",
        11 | 114 | 115 => "BlockingIOError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        32 | 108 => "BrokenPipeError",
        103 => "ConnectionAbortedError",
        104 => "ConnectionResetError",
        110 => "TimeoutError",
        111 => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// Python's `OSError` of `error`, of the file at `path`, as `open` raises
/// it: its class by the error's code, and `[Errno N] <strerror>: <path>`.
pub fn os_error(error: &std::io::Error, path: &Path) -> (&'static str, String) {
    let Some(code) = error.raw_os_error() else {
        return ("OSError", error.to_string());
    };
    let words = std::io::Error::from_raw_os_error(code).to_string();
    let words = words.split(" (os error").next().unwrap_or_default();
    (
        os_class(code),
        format!(
            "[Errno {code}] {words}: {}",
            fs_repr(path.as_os_str().as_bytes())
        ),
    )
}
