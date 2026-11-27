//! A file of a program's runfiles as rules_python's runfiles library finds
//! it (`Runfiles`, `rlocation`, `exists`), and a new temporary directory as
//! `tempfile.mkdtemp` makes one (`mkdtemp`), each failure in the class, by
//! the name that Python's traceback gives it, and the words that Python
//! raised, `(class, words)`, which the sign-off program (program/files.rs)
//! and the tests' files (report_files.rs) share. A crate apart from
//! python_os.rs, which the checks' programs link, so that their programs
//! are as they were.
//!
//! `manifest`, `linked`, `mapping` and `rlocation` are derived from
//! rules_python 1.7.0's python/runfiles/runfiles.py
//! (`_ManifestBased._LoadRunfiles` and `RlocationChecked`,
//! `_RepositoryMapping`, `Runfiles.Create` and `Rlocation`), Copyright 2018
//! The Bazel Authors. All rights reserved; under the Apache License,
//! Version 2.0, as third_party/licenses/README.md says. Changed: translated
//! into Rust, of a path's bytes; the manifest's lines decoded a chunk at a
//! time as `io.TextIOWrapper` decodes them, with CPython's errors; the
//! caller's repository given by the caller (`Caller`), where rules_python
//! finds it of the caller's frame (`CurrentRepository`). `normpath`, `temporary_directory` and
//! `mkdtemp` are derived from CPython 3.12's Lib/posixpath.py (`normpath`,
//! `abspath`) and Lib/tempfile.py (`_candidate_tempdir_list`,
//! `_get_default_tempdir`, `mkdtemp`), Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says. Changed: translated into Rust, of a
//! path's bytes; the names drawn from the standard library's randomly
//! seeded hasher; Windows' places and a caller's `dir`, `prefix` and
//! `suffix` left out.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use python_os::{fs_repr, fs_words, os_class, os_error, pathlib};

#[cfg(test)]
#[path = "python_runfiles_tests.rs"]
mod tests;

/// Python's `OSError` of `error`, of no file, as `os.getcwd` raises it:
/// its class by the error's code, and `[Errno N] <strerror>`.
fn os_error_of_none(error: &std::io::Error) -> (&'static str, String) {
    let Some(code) = error.raw_os_error() else {
        return ("OSError", error.to_string());
    };
    let words = std::io::Error::from_raw_os_error(code).to_string();
    let words = words.split(" (os error").next().unwrap_or_default();
    (os_class(code), format!("[Errno {code}] {words}"))
}

/// Where the runfiles are, as rules_python's `runfiles.Create` took them of
/// the environment: a manifest, the file `RUNFILES_MANIFEST_FILE` names,
/// else the directory `RUNFILES_DIR` names, else none, where the program
/// finds its own.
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
fn undecodable(input: &[u8], at: usize, length: Option<usize>) -> (&'static str, String) {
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
    ("UnicodeDecodeError", words)
}

/// A runfiles' manifest's links to their targets, each a path's bytes.
type Links = HashMap<Vec<u8>, Vec<u8>>;

/// The runfiles' manifest of `bytes`, its links to their targets, as
/// rules_python's `_LoadRunfiles` read it, by the lines of a file opened
/// `encoding="utf-8", newline="\n"`: each line read once it is decoded, and
/// its bytes decoded a chunk at a time, as `io.TextIOWrapper` reads them,
/// 8,192 bytes, a sequence cut by a chunk's end kept for the next, so that
/// a line's error comes before a later chunk's bytes that aren't UTF-8,
/// whose error is CPython's, of its place in what was decoded.
fn manifest(bytes: &[u8]) -> Result<Links, (&'static str, String)> {
    const CHUNK: usize = 8192;
    let mut links = HashMap::new();
    let mut add = |line: &str| -> Result<(), (&'static str, String)> {
        let unpacked = || {
            (
                "ValueError",
                "not enough values to unpack (expected 2, got 1)".to_string(),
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
fn linked(links: &Links, path: &[u8]) -> Option<Vec<u8>> {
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

/// A repository mapping of apparent repositories' names to their canonical
/// ones, as rules_python's `_RepositoryMapping` holds it: its exact entries,
/// by their source and their apparent name, and its prefixed ones, of a
/// source's prefix (`*`), in the order of their first lines, each its
/// last's.
#[derive(Default)]
struct Mapping {
    exact: HashMap<Key, Vec<u8>>,
    prefixed: Vec<(Key, Vec<u8>)>,
}

/// A mapping's entry's key: its source, or its source's prefix, and its
/// apparent name.
type Key = (Vec<u8>, Vec<u8>);

impl Mapping {
    /// Whether it maps nothing (`is_empty`).
    fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.prefixed.is_empty()
    }

    /// The canonical name of `apparent` to the repository `source`
    /// (`lookup`): its exact entry's, else the first prefixed one's whose
    /// prefix begins `source`.
    fn lookup(&self, source: &[u8], apparent: &[u8]) -> Option<&Vec<u8>> {
        self.exact
            .get(&(source.to_vec(), apparent.to_vec()))
            .or_else(|| {
                self.prefixed
                    .iter()
                    .find(|((prefix, named), _)| named == apparent && source.starts_with(prefix))
                    .map(|(_, canonical)| canonical)
            })
    }
}

/// The repository of a lookup's caller, as rules_python's
/// `CurrentRepository` finds it of the caller's file, which `Rlocation`
/// asks of a mapping that maps anything: its canonical name, "" of the main
/// repository's; or, of a file outside the runfiles tree, the file and the
/// tree's root, of whose ValueError such a lookup fails. The tests' files
/// and the sign-off program are the main repository's, as report_files.py
/// and pdk.py were in the tree (`MAIN`).
#[derive(Clone, Copy, Debug)]
pub enum Caller<'a> {
    Repository(&'a [u8]),
    Outside { file: &'a [u8], root: &'a [u8] },
}

/// The main repository's caller.
pub const MAIN: Caller<'static> = Caller::Repository(b"");

/// The repository mapping at `path`, as `create_from_file` reads it: none
/// where `path` is none or no file is there; else its lines, as
/// `str.splitlines` splits the file's text, each three names parted by
/// commas, a source, an apparent name and a canonical one, the source a
/// prefix where it ends with `*`; the OSError of a file that can't be read,
/// as `open` raises it, the UnicodeDecodeError of one that isn't UTF-8, and
/// the ValueError of a line of another number of names.
fn mapping(path: Option<Vec<u8>>) -> Result<Mapping, (&'static str, String)> {
    let Some(path) = path.filter(|path| !path.is_empty()) else {
        return Ok(Mapping::default());
    };
    if path.contains(&0) {
        return Err(("ValueError", "embedded null byte".to_string()));
    }
    let path = PathBuf::from(OsString::from_vec(path));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.raw_os_error() == Some(2) => return Ok(Mapping::default()),
        Err(e) => return Err(os_error(&e, &path)),
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|e| undecodable(&bytes, e.valid_up_to(), e.error_len()))?;
    let mut found = Mapping::default();
    for line in python_format::splitlines(text) {
        let names: Vec<&str> = line.split(',').collect();
        let [source, apparent, canonical] = names[..] else {
            return Err((
                "ValueError",
                if names.len() < 3 {
                    format!(
                        "not enough values to unpack (expected 3, got {})",
                        names.len()
                    )
                } else {
                    "too many values to unpack (expected 3)".to_string()
                },
            ));
        };
        let canonical = canonical.as_bytes().to_vec();
        match source.strip_suffix('*') {
            Some(prefix) => {
                let key = (prefix.as_bytes().to_vec(), apparent.as_bytes().to_vec());
                match found.prefixed.iter_mut().find(|(at, _)| *at == key) {
                    Some((_, held)) => *held = canonical,
                    None => found.prefixed.push((key, canonical)),
                }
            }
            None => {
                found.exact.insert(
                    (source.as_bytes().to_vec(), apparent.as_bytes().to_vec()),
                    canonical,
                );
            }
        }
    }
    Ok(found)
}

/// `root` and `path` joined, as `posixpath.join` joins them: a path from
/// the root as it is.
fn under(root: &[u8], path: &[u8]) -> Vec<u8> {
    if path.starts_with(b"/") {
        return path.to_vec();
    }
    let mut joined = root.to_vec();
    if !joined.is_empty() && !joined.ends_with(b"/") {
        joined.push(b'/');
    }
    joined.extend_from_slice(path);
    joined
}

/// Where the runfiles have `path`, a path under their root, as
/// `runfiles.Create().Rlocation(path)` gave it (`rlocation`): the manifest
/// and the repository mapping read first, of the manifest's
/// `_repo_mapping` or the directory's, as `Create` read them, whose errors
/// are raised before any path is looked up; then `path` refused where
/// `Rlocation` refuses it, empty (a ValueError of no words), not
/// normalized, or absolute without a drive letter; an absolute path as it
/// is; else, where the mapping maps anything, of the caller's repository
/// (`Caller`), the ValueError of a caller outside the runfiles tree, and its
/// first name mapped where the mapping maps it and a name follows; and its
/// file by the manifest or under the directory, a path from the root as
/// it is, None where the manifest has none. `found` locates it where the
/// program finds its own runfiles (`Runfiles::Found`), of no mapping. Whether the file is
/// there is the caller's to ask (`exists`, `located`), as `Rlocation`
/// doesn't ask it.
pub fn rlocation(
    runfiles: &Runfiles,
    path: &OsStr,
    caller: Caller<'_>,
    found: impl FnOnce(&OsStr) -> Option<PathBuf>,
) -> Result<Option<PathBuf>, (&'static str, String)> {
    let links = match runfiles {
        Runfiles::Manifest(file) => {
            // Opened by its name as given, as `open` opens it, not as a
            // `Path` keeps it.
            let text = std::fs::read(file).map_err(|e| os_error(&e, Path::new(file)))?;
            Some(manifest(&text)?)
        }
        _ => None,
    };
    let mapped = match runfiles {
        Runfiles::Manifest(_) => mapping(
            links
                .as_ref()
                .and_then(|links| linked(links, b"_repo_mapping")),
        )?,
        Runfiles::Directory(root) => mapping(Some(under(root.as_bytes(), b"_repo_mapping")))?,
        Runfiles::Found => Mapping::default(),
    };
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return Err(("ValueError", String::new()));
    }
    let words = fs_words(bytes);
    let within = |part: &[u8]| bytes.windows(part.len()).any(|w| w == part);
    if bytes.starts_with(b"../")
        || within(b"/..")
        || bytes.starts_with(b"./")
        || within(b"/./")
        || bytes.ends_with(b"/.")
        || within(b"//")
    {
        return Err(("ValueError", format!("path is not normalized: \"{words}\"")));
    }
    if bytes.starts_with(b"\\") {
        return Err((
            "ValueError",
            format!("path is absolute without a drive letter: \"{words}\""),
        ));
    }
    if bytes.starts_with(b"/") {
        return Ok(Some(PathBuf::from(path)));
    }
    // The caller's repository, asked of a mapping that maps anything.
    let source: Option<&[u8]> = if mapped.is_empty() {
        None
    } else {
        match caller {
            Caller::Repository(name) => Some(name),
            Caller::Outside { file, root } => {
                return Err((
                    "ValueError",
                    format!(
                        "{} does not lie under the runfiles root {}",
                        fs_words(file),
                        fs_words(root)
                    ),
                ));
            }
        }
    };
    let (repository, remainder) = match bytes.iter().position(|&b| b == b'/') {
        Some(slash) => (&bytes[..slash], &bytes[slash + 1..]),
        None => (bytes, &b""[..]),
    };
    let canonical = source.and_then(|source| mapped.lookup(source, repository));
    let checked: Vec<u8> = match canonical {
        Some(canonical) if !remainder.is_empty() => {
            [canonical.as_slice(), b"/", remainder].concat()
        }
        _ => bytes.to_vec(),
    };
    Ok(match runfiles {
        Runfiles::Manifest(_) => links
            .as_ref()
            .and_then(|links| linked(links, &checked))
            .map(|found| PathBuf::from(OsString::from_vec(found))),
        Runfiles::Directory(root) => Some(PathBuf::from(OsString::from_vec(under(
            root.as_bytes(),
            &checked,
        )))),
        Runfiles::Found => found(path),
    })
}

/// The file of the runfiles at `path`, as `Path(located)` keeps it where
/// `Path(located).exists()` finds it (`exists`), `located` where they have
/// it (`rlocation`); None where they don't, or no file is there; what the
/// lookup raised.
pub fn located(
    runfiles: &Runfiles,
    path: &OsStr,
    caller: Caller<'_>,
    found: impl FnOnce(&OsStr) -> Option<PathBuf>,
) -> Result<Option<PathBuf>, (&'static str, String)> {
    match rlocation(runfiles, path, caller, found)? {
        Some(located) if exists(&located)? => Ok(Some(pathlib(located.as_os_str()))),
        _ => Ok(None),
    }
}

/// Whether the file at `path` exists, as `Path(path).exists()` asks it of
/// the path as a `Path` keeps it: not where the system's error is one that
/// it ignores, ENOENT, ENOTDIR, EBADF or ELOOP, or the path isn't one; the
/// OSError of another.
pub fn exists(path: &Path) -> Result<bool, (&'static str, String)> {
    let kept = pathlib(path.as_os_str());
    match std::fs::metadata(&kept) {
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
        Err(e) => Err(os_error(&e, &kept)),
    }
}

/// `path` as `os.path.normpath` keeps it: its parts but the empty ones and
/// `.`, each `..` taking the part before it but another `..`, and of the
/// root, where there is one; `//` where it begins with two slashes and no
/// third; `.` where nothing is left.
pub fn normpath(path: &[u8]) -> Vec<u8> {
    if path.is_empty() {
        return b".".to_vec();
    }
    let slashes = if path.starts_with(b"//") && !path.starts_with(b"///") {
        2
    } else if path.starts_with(b"/") {
        1
    } else {
        0
    };
    let mut parts: Vec<&[u8]> = Vec::new();
    for part in path.split(|&b| b == b'/') {
        if part.is_empty() || part == b"." {
            continue;
        }
        if part != b".." || (slashes == 0 && parts.is_empty()) || parts.last() == Some(&&b".."[..])
        {
            parts.push(part);
        } else if !parts.is_empty() {
            parts.pop();
        }
    }
    let mut kept = vec![b'/'; slashes];
    kept.extend(parts.join(&b'/'));
    if kept.is_empty() {
        kept.push(b'.');
    }
    kept
}

/// `path` as `os.path.abspath` gives it: joined to the working directory,
/// `cwd`, where it is relative, and normalized (`normpath`); the OSError of
/// the working directory where it has none.
fn abspath(
    path: &[u8],
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
) -> Result<Vec<u8>, (&'static str, String)> {
    if path.starts_with(b"/") {
        return Ok(normpath(path));
    }
    let mut joined = cwd()
        .map_err(|e| os_error_of_none(&e))?
        .into_os_string()
        .into_vec();
    if !joined.ends_with(b"/") {
        joined.push(b'/');
    }
    joined.extend_from_slice(path);
    Ok(normpath(&joined))
}

/// `name` in `directory`, as `os.path.join` joins them.
fn joined(directory: &[u8], name: &str) -> Vec<u8> {
    let mut joined = directory.to_vec();
    if !joined.is_empty() && !joined.ends_with(b"/") {
        joined.push(b'/');
    }
    joined.extend_from_slice(name.as_bytes());
    joined
}

/// Names of eight characters of `tempfile`'s, each new, of the standard
/// library's randomly seeded hasher, as `_RandomNameSequence` draws them
/// of a seeded generator.
fn names() -> impl Iterator<Item = String> {
    const CHARACTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let state = std::collections::hash_map::RandomState::new();
    (0u64..).map(move |count| {
        let mut hasher = state.build_hasher();
        hasher.write_u64(count);
        let mut drawn = hasher.finish();
        (0..8)
            .map(|_| {
                let index = (drawn % CHARACTERS.len() as u64) as usize;
                drawn /= CHARACTERS.len() as u64;
                char::from(CHARACTERS[index])
            })
            .collect()
    })
}

/// The directory of a program's temporary files, as `tempfile.gettempdir`
/// finds it (`_get_default_tempdir`): the first of `TMPDIR`, `TEMP` and
/// `TMP`, each where `variable` gives it set, then `/tmp`, `/var/tmp` and
/// `/usr/tmp`, then the working directory, `cwd` (`.` where it has none),
/// in which a new file can be made and written, each but `.` made absolute;
/// the FileNotFoundError of none. Found once a process, as `tempfile`
/// keeps what it found (`tempfile.tempdir`), so that a variable set later
/// moves nothing; a search that found none is made again.
pub fn temporary_directory(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
) -> Result<Vec<u8>, (&'static str, String)> {
    static FOUND: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    if let Some(found) = FOUND.get() {
        return Ok(found.clone());
    }
    let found = temporary_directory_in(variable, cwd, PLACES)?;
    Ok(FOUND.get_or_init(|| found).clone())
}

/// The system's places of temporary files, as `tempfile` lists them.
const PLACES: &[&[u8]] = &[b"/tmp", b"/var/tmp", b"/usr/tmp"];

/// `temporary_directory` of the system's `places`.
fn temporary_directory_in(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
    places: &[&[u8]],
) -> Result<Vec<u8>, (&'static str, String)> {
    let mut candidates: Vec<Vec<u8>> = ["TMPDIR", "TEMP", "TMP"]
        .iter()
        .filter_map(|name| variable(name).filter(|value| !value.is_empty()))
        .map(OsString::into_vec)
        .collect();
    candidates.extend(places.iter().map(|place| place.to_vec()));
    candidates.push(cwd().map_or_else(|_| b".".to_vec(), |at| at.into_os_string().into_vec()));
    let mut drawn = names();
    for candidate in &candidates {
        let directory = if candidate == b"." {
            candidate.clone()
        } else {
            abspath(candidate, cwd)?
        };
        // A few names in each, as `_get_default_tempdir` tries them.
        for _ in 0..100 {
            let name = drawn.next().unwrap_or_default();
            let file = PathBuf::from(OsString::from_vec(joined(&directory, &name)));
            let opened = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&file);
            let written = opened.and_then(|mut made| {
                let wrote = made.write_all(b"blat");
                drop(made);
                let removed = std::fs::remove_file(&file);
                wrote.and(removed)
            });
            // Another name where one is taken; the next directory where
            // the system refuses another way, as it would refuse any name.
            match written {
                Ok(()) => return Ok(directory),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => break,
            }
        }
    }
    Err(unusable_words(&candidates))
}

/// The FileNotFoundError of no usable temporary directory, of the
/// `candidates` as Python's list of strs writes them.
fn unusable_words(candidates: &[Vec<u8>]) -> (&'static str, String) {
    let listed: Vec<String> = candidates.iter().map(|c| fs_repr(c)).collect();
    (
        "FileNotFoundError",
        format!(
            "[Errno 2] No usable temporary directory found in [{}]",
            listed.join(", ")
        ),
    )
}

/// A new directory that its maker alone may read, write and search, as
/// `tempfile.mkdtemp()` makes one, in the temporary directory
/// (`temporary_directory`), `tmp` and a new name, made at once of mode
/// 0700, and its absolute path; the OSError of the directory that can't be
/// made.
pub fn mkdtemp(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
) -> Result<PathBuf, (&'static str, String)> {
    made_in(&temporary_directory(variable, cwd)?, cwd)
}

/// `mkdtemp` of the system's `places` (`temporary_directory_in`), searched
/// again.
#[cfg(test)]
fn mkdtemp_in(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
    places: &[&[u8]],
) -> Result<PathBuf, (&'static str, String)> {
    made_in(&temporary_directory_in(variable, cwd, places)?, cwd)
}

/// A new directory in `directory`, as `mkdtemp` makes it.
fn made_in(
    directory: &[u8],
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
) -> Result<PathBuf, (&'static str, String)> {
    // Linux's `os.TMP_MAX`, as many names as `mkdtemp` tries.
    const TMP_MAX: usize = 238_328;
    for name in names().take(TMP_MAX) {
        let file = joined(directory, &format!("tmp{name}"));
        let path = PathBuf::from(OsString::from_vec(file.clone()));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => {
                return Ok(PathBuf::from(OsString::from_vec(abspath(&file, cwd)?)));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(os_error(&e, &path)),
        }
    }
    Err((
        "FileExistsError",
        "[Errno 17] No usable temporary directory name found".to_string(),
    ))
}
