//! The program's files as main.py read and wrote them: a path of the
//! command line as `pathlib.Path` took it, its bytes as Python decoded them
//! (`os.fsdecode`), an error of the system's in the class and the words
//! that Python raised, and a file of the program's runfiles, as pdk.py's
//! `_runfile` found it by rules_python's runfiles library.
//!
//! `manifest`, `linked` and `runfile`'s check that a path is normalized
//! are derived from rules_python 1.7.0's python/runfiles/runfiles.py
//! (`_ManifestBased._LoadRunfiles` and `RlocationChecked`,
//! `Runfiles.Rlocation`), Copyright 2018 The Bazel Authors. All rights
//! reserved; under the Apache License, Version 2.0, as
//! third_party/licenses/README.md says. Changed: translated into Rust, of
//! a path's bytes; the manifest's lines decoded a chunk at a time as
//! `io.TextIOWrapper` decodes them, with CPython's errors; a source
//! repository's mapping left out.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::Raised;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

pub use python_os::{fs_repr, fs_words, os_class, pathlib};

/// Python's `OSError` of `error`, of the file at `path`, as `open` raises
/// it (python_os.rs's, which the pool checks' programs share).
pub fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    python_os::os_error(error, path).into()
}

/// The bytes of the file at `path`, as `Path(path).read_bytes()` read them.
pub fn read(path: &OsStr) -> Result<Vec<u8>, Raised> {
    let path = pathlib(path);
    std::fs::read(&path).map_err(|e| os_error(&e, &path))
}

/// `bytes` written to the file at `path`, as `Path(path).write_bytes()`
/// wrote them.
pub fn write(path: &OsStr, bytes: &[u8]) -> Result<(), Raised> {
    let path = pathlib(path);
    std::fs::write(&path, bytes).map_err(|e| os_error(&e, &path))
}

/// Where the runfiles are, as rules_python's `runfiles.Create` took them of
/// the environment: a manifest, the file `RUNFILES_MANIFEST_FILE` names,
/// else the directory `RUNFILES_DIR` names, else none, where the program
/// finds its own as the action runs it.
pub enum Runfiles {
    Manifest(OsString),
    Directory(OsString),
    Found,
}

impl Runfiles {
    /// Of the environment, `variable` giving each variable's value.
    pub fn of(variable: impl Fn(&str) -> Option<OsString>) -> Runfiles {
        let set = |name: &str| variable(name).filter(|value| !value.is_empty());
        if let Some(manifest) = set("RUNFILES_MANIFEST_FILE") {
            Runfiles::Manifest(manifest)
        } else if let Some(directory) = set("RUNFILES_DIR") {
            Runfiles::Directory(directory)
        } else {
            Runfiles::Found
        }
    }
}

/// CPython's UnicodeDecodeError of the UTF-8 decoder's `input`, refused at
/// `at`: the bytes of a sequence that isn't UTF-8, `length` of them, or one
/// cut short by the end.
fn undecodable(input: &[u8], at: usize, length: Option<usize>) -> Raised {
    let (end, reason) = match length {
        Some(length) if (0xC2..=0xF4).contains(&input[at]) => {
            (at + length, "invalid continuation byte")
        }
        Some(length) => (at + length, "invalid start byte"),
        None => (input.len(), "unexpected end of data"),
    };
    let words = if end - at == 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {at}: {reason}",
            input[at]
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {at}-{}: {reason}",
            end - 1
        )
    };
    Raised::new("UnicodeDecodeError", words)
}

/// The runfiles' manifest of `bytes`, its links to their targets, as
/// rules_python's `_LoadRunfiles` read it, by the lines of a file opened
/// `encoding="utf-8", newline="\n"`: each line read once it is decoded, and
/// its bytes decoded a chunk at a time, as `io.TextIOWrapper` reads them,
/// 8,192 bytes, a sequence cut by a chunk's end kept for the next, so that
/// a line's error comes before a later chunk's bytes that aren't UTF-8,
/// whose error is CPython's, of its place in what was decoded.
fn manifest(bytes: &[u8]) -> Result<HashMap<Vec<u8>, Vec<u8>>, Raised> {
    const CHUNK: usize = 8192;
    let mut links = HashMap::new();
    let mut add = |line: &str| -> Result<(), Raised> {
        let unpacked = || {
            Raised::new(
                "ValueError",
                "not enough values to unpack (expected 2, got 1)",
            )
        };
        let (link, target) = if let Some(escaped) = line.strip_prefix(' ') {
            let (link, target) = escaped.split_once(' ').ok_or_else(unpacked)?;
            let link = link
                .replace("\\s", " ")
                .replace("\\n", "\n")
                .replace("\\b", "\\");
            let target = target.replace("\\n", "\n").replace("\\b", "\\");
            (link, target)
        } else {
            let (link, target) = line.split_once(' ').ok_or_else(unpacked)?;
            (link.to_owned(), target.to_owned())
        };
        let target = if target.is_empty() {
            link.clone()
        } else {
            target
        };
        links.insert(link.into_bytes(), target.into_bytes());
        Ok(())
    };
    // What is decoded and not yet read as a line, and the bytes that the
    // decoder keeps of a sequence that a chunk cut.
    let mut text = String::new();
    let mut kept: Vec<u8> = Vec::new();
    let mut at = 0;
    loop {
        let chunk = &bytes[at..(at + CHUNK).min(bytes.len())];
        at += chunk.len();
        let end = chunk.is_empty();
        let mut input = std::mem::take(&mut kept);
        input.extend_from_slice(chunk);
        let valid = match std::str::from_utf8(&input) {
            Ok(_) => input.len(),
            Err(cut) if cut.error_len().is_none() && !end => {
                kept = input[cut.valid_up_to()..].to_vec();
                cut.valid_up_to()
            }
            Err(refused) => {
                return Err(undecodable(
                    &input,
                    refused.valid_up_to(),
                    refused.error_len(),
                ));
            }
        };
        text.push_str(std::str::from_utf8(&input[..valid]).unwrap_or_default());
        let mut read = 0;
        while let Some(newline) = text[read..].find('\n') {
            add(&text[read..read + newline])?;
            read += newline + 1;
        }
        text.drain(..read);
        if end {
            if !text.is_empty() {
                add(&text)?;
            }
            return Ok(links);
        }
    }
}

/// Where the manifest `links` has `path`: its own link, else that of the
/// nearest directory above it that has one, as rules_python's
/// `_ManifestBased.RlocationChecked` found it, by bytes, which a path's
/// characters, of none but its last searched for a slash, are.
fn linked(links: &HashMap<Vec<u8>, Vec<u8>>, path: &[u8]) -> Option<Vec<u8>> {
    if let Some(target) = links.get(path).filter(|t| !t.is_empty()) {
        return Some(target.clone());
    }
    let mut end = path.len();
    loop {
        // The directories above, each searched for before the character
        // before the last found (`rfind("/", 0, end - 1)`).
        let before = end.checked_sub(1)?;
        end = path[..before].iter().rposition(|&b| b == b'/')?;
        if let Some(target) = links.get(&path[..end]).filter(|t| !t.is_empty()) {
            let mut joined = target.clone();
            joined.push(b'/');
            joined.extend_from_slice(&path[end + 1..]);
            return Some(joined);
        }
    }
}

/// The file of the runfiles at `path`, a path under the runfiles' root,
/// as pdk.py's `_runfile` located it: the manifest read first, as
/// `runfiles.Create` read it, then `path` refused where `Rlocation`
/// refuses it as not normalized, and missing where the runfiles don't have
/// it or `Path.exists()` finds no file. `found` locates it where the program finds its
/// own runfiles (`Runfiles::Found`).
pub fn runfile(
    runfiles: &Runfiles,
    path: &OsStr,
    found: impl FnOnce(&OsStr) -> Option<PathBuf>,
) -> Result<PathBuf, Raised> {
    let links = match runfiles {
        Runfiles::Manifest(file) => {
            // Opened by its name as given, as `open` opens it, not as a
            // `Path` keeps it.
            let text = std::fs::read(file).map_err(|e| os_error(&e, Path::new(file)))?;
            Some(manifest(&text)?)
        }
        _ => None,
    };
    let bytes = path.as_bytes();
    let words = fs_words(bytes);
    let within = |part: &[u8]| bytes.windows(part.len()).any(|w| w == part);
    // `path` begins with its repository's name, so that it is never
    // absolute, as `Rlocation` checks next.
    if bytes.starts_with(b"../")
        || within(b"/..")
        || bytes.starts_with(b"./")
        || within(b"/./")
        || bytes.ends_with(b"/.")
        || within(b"//")
    {
        return Err(Raised::new(
            "ValueError",
            format!("path is not normalized: \"{words}\""),
        ));
    }
    let missing = || {
        Raised::new(
            "FileNotFoundError",
            format!("{words} is not in the runfiles; is the PDK a dependency?"),
        )
    };
    let located = match runfiles {
        Runfiles::Manifest(_) => links
            .as_ref()
            .and_then(|links| linked(links, bytes))
            .map(|found| PathBuf::from(OsString::from_vec(found))),
        Runfiles::Directory(root) => {
            let mut joined = root.as_bytes().to_vec();
            if !joined.ends_with(b"/") {
                joined.push(b'/');
            }
            joined.extend_from_slice(bytes);
            Some(PathBuf::from(OsString::from_vec(joined)))
        }
        Runfiles::Found => found(path),
    };
    let Some(located) = located else {
        return Err(missing());
    };
    // Whether it exists as `Path.exists()` asked it of the path as a `Path`
    // keeps it: missing where the system's error is one that it ignores,
    // ENOENT, ENOTDIR, EBADF or ELOOP, or the path isn't one, and another
    // error raised.
    let kept = pathlib(located.as_os_str());
    match std::fs::metadata(&kept) {
        Ok(_) => Ok(located),
        Err(e)
            if e.raw_os_error()
                .is_none_or(|code| matches!(code, 2 | 9 | 20 | 40)) =>
        {
            Err(missing())
        }
        Err(e) => Err(os_error(&e, &kept)),
    }
}
