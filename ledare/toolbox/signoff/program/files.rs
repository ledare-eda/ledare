// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program's files (proposals/done/layout_in_rust.md, steps 15g6, 19d-2, and
//! 19d-3b): file reads/writes opened as given by `OsStr` and runfiles lookup
//! via `@rules_rust//rust/runfiles`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub use os_error::os_class;

use crate::Raised;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

/// The system's error of the file at `path`, in Rust's `<path>: <error>`
/// wording under its matching Python `OSError` subclass name.
pub fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    os_error::os_error(error, path).into()
}

/// The bytes of the file at `path`, opened directly as given by `OsStr`.
pub fn read(path: &OsStr) -> Result<Vec<u8>, Raised> {
    let path = Path::new(path);
    std::fs::read(path).map_err(|e| os_error(&e, path))
}

/// `bytes` written to the file at `path`, opened directly as given by `OsStr`.
pub fn write(path: &OsStr, bytes: &[u8]) -> Result<(), Raised> {
    let path = Path::new(path);
    std::fs::write(path, bytes).map_err(|e| os_error(&e, path))
}

fn missing(path: &OsStr) -> Raised {
    Raised::new(
        "FileNotFoundError",
        format!(
            "{} is not in the runfiles; is the PDK a dependency?",
            path.to_string_lossy()
        ),
    )
}

/// Rejects empty, backslash-rooted, or unnormalized runfiles paths (`.`, `..`,
/// or `//`) so directory-based lookups cannot traverse out of the runfiles
/// root.
fn check_rlocation(path: &OsStr) -> Result<(), Raised> {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return Err(Raised::new("ValueError", "empty runfiles path"));
    }
    if bytes.starts_with(b"\\") {
        return Err(Raised::new(
            "ValueError",
            format!(
                "path is absolute without a drive letter: \"{}\"",
                path.to_string_lossy()
            ),
        ));
    }
    let unnormalized = if let Some(rest) = bytes.strip_prefix(b"/") {
        bytes.windows(2).any(|w| w == b"//")
            || rest.split(|&b| b == b'/').any(|p| p == b"." || p == b"..")
    } else {
        bytes
            .split(|&b| b == b'/')
            .any(|p| p.is_empty() || p == b"." || p == b"..")
    };
    if unnormalized {
        return Err(Raised::new(
            "ValueError",
            format!("path is not normalized: \"{}\"", path.to_string_lossy()),
        ));
    }
    Ok(())
}

/// Whether `path` exists on disk, ignoring ENOENT, EBADF, ENOTDIR, and ELOOP
/// and reporting other stat errors (such as EACCES).
fn exists(path: &Path) -> Result<bool, Raised> {
    match std::fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(e)
            if e.raw_os_error().is_none_or(|code| {
                matches!(
                    code,
                    libc::ENOENT | libc::EBADF | libc::ENOTDIR | libc::ELOOP
                )
            }) =>
        {
            Ok(false)
        }
        Err(e) => Err(os_error(&e, path)),
    }
}

fn runfiles_error(error: runfiles::RunfilesError, path: &OsStr) -> Raised {
    match error {
        runfiles::RunfilesError::RunfilesDirNotFound => missing(path),
        runfiles::RunfilesError::RunfilesManifestIoError(io_err)
        | runfiles::RunfilesError::RunfilesDirIoError(io_err)
        | runfiles::RunfilesError::RepoMappingIoError(io_err)
        | runfiles::RunfilesError::RunfileIoError(io_err) => {
            Raised::new(os_class(&io_err), format!("runfiles: {io_err}"))
        }
        runfiles::RunfilesError::RunfilesManifestInvalidFormat => {
            Raised::new("ValueError", "runfiles: manifest could not be parsed")
        }
        runfiles::RunfilesError::RepoMappingNotFound => Raised::new(
            "FileNotFoundError",
            "runfiles: repo mapping file was not found",
        ),
        runfiles::RunfilesError::RepoMappingInvalidFormat => Raised::new(
            "ValueError",
            "runfiles: repo mapping file could not be parsed",
        ),
        runfiles::RunfilesError::RunfileNotFound(missing_path) => Raised::new(
            "FileNotFoundError",
            format!("runfiles: {} was not found", missing_path.display()),
        ),
    }
}

fn create_runfiles() -> runfiles::Result<runfiles::Runfiles> {
    if std::env::var_os("RUNFILES_MANIFEST_FILE")
        .filter(|v| !v.is_empty())
        .is_some()
    {
        return runfiles::Runfiles::create();
    }
    for name in ["RUNFILES_DIR", "TEST_SRCDIR"] {
        if let Some(dir) = std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            return runfiles::Runfiles::builder().directory(dir).build();
        }
    }
    runfiles::Runfiles::create()
}

fn lookup_in(runfiles: &runfiles::Runfiles, path: &Path) -> Option<PathBuf> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if bytes.starts_with(b"/") {
        return Some(path.to_path_buf());
    }
    let utf8_prefix = match std::str::from_utf8(bytes) {
        Ok(whole) => whole,
        Err(error) => {
            let valid = &bytes[..error.valid_up_to()];
            match valid.iter().rposition(|&b| b == b'/') {
                Some(slash) => {
                    std::str::from_utf8(&valid[..slash]).expect("ASCII '/' splits valid UTF-8")
                }
                None => return runfiles.rlocation(path),
            }
        }
    };
    let mut prefix = utf8_prefix;
    loop {
        if let Some(base) = runfiles.rlocation_from(prefix, "") {
            let rest = &bytes[prefix.len()..];
            return Some(match rest.strip_prefix(b"/") {
                Some(tail) if !tail.is_empty() => base.join(OsStr::from_bytes(tail)),
                _ => base,
            });
        }
        prefix = &prefix[..prefix.rfind('/')?];
    }
}

/// Locates `path` in the program's runfiles via `@rules_rust//rust/runfiles`.
/// Absolute paths are validated and checked on disk without requiring runfiles.
pub fn runfile(path: &OsStr) -> Result<PathBuf, Raised> {
    runfile_with(path, create_runfiles)
}

fn runfile_with(
    path: &OsStr,
    create: impl FnOnce() -> runfiles::Result<runfiles::Runfiles>,
) -> Result<PathBuf, Raised> {
    if path.as_bytes().starts_with(b"/") {
        check_rlocation(path)?;
        let absolute = PathBuf::from(path);
        return if exists(&absolute)? {
            Ok(absolute)
        } else {
            Err(missing(path))
        };
    }
    let runfiles = create().map_err(|e| runfiles_error(e, path))?;
    runfile_in(&runfiles, path)
}

/// Locates `path` in an explicit `runfiles` instance.
pub fn runfile_in(runfiles: &runfiles::Runfiles, path: &OsStr) -> Result<PathBuf, Raised> {
    check_rlocation(path)?;
    match lookup_in(runfiles, Path::new(path)) {
        Some(located) if exists(&located)? => Ok(located),
        _ => Err(missing(path)),
    }
}
