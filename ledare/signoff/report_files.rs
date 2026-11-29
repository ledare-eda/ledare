//! The files of the tests of a layout's checks (proposals/layout_in_rust.md,
//! steps 16i-10 and 19d-2): the reports that their actions wrote and the files
//! that their arguments name, by their paths in the runfiles (`runfile`, via
//! `@rules_rust//rust/runfiles`); where a test writes what it read, for people
//! (`undeclared_outputs`, creating a private `0o700` directory under
//! `TEST_TMPDIR` or `std::env::temp_dir()` when `TEST_UNDECLARED_OUTPUTS_DIR`
//! is unset); a report as text, as Python's protobuf writes it (`text`,
//! `write_report`); and the refusal of a report that names no cell
//! (`unnamed`). The tests' two programs, the reading program
//! (signoff/reading_tests) and the answers program, use it, and neither
//! contains the other (decisions/verification.md, "The tests of a layout's
//! checks whose verdicts read the PDK's sign-off answers have a program of
//! their own, ..."); its binding went with report_files.py, which gave it
//! (16i-15k).
//!
//! A report is written by the descriptors of its own message, which its
//! caller gives, the Python's of its message's files, a program's of those
//! it compiles in: so that the crate holds no report's descriptors, and the
//! program of the tests whose verdicts don't read the PDK's sign-off
//! answers carries none of signoff.proto's (`reading_signoff_imports_test`).
//! The text is the spec's runner's (`reports::text_format`), which its
//! tests hold to Python's protobuf on messages of every kind of field.

use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasher, Hasher};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buffa::DecodeOptions;
use buffa_descriptor::{DescriptorPool, DynamicMessage, MessageIndex};

#[cfg(test)]
#[path = "report_files_tests.rs"]
mod tests;

/// What a function of the crate raised, as `<class>: <words>`.
pub type Raised = (&'static str, String);

/// Rejects empty, backslash-rooted, or unnormalized runfiles paths (`.`, `..`,
/// or `//`) so directory-based lookups cannot traverse out of the runfiles
/// root.
pub fn check_rlocation(path: &OsStr) -> Result<(), Raised> {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return Err(("ValueError", "empty runfiles path".to_string()));
    }
    if bytes.starts_with(b"\\") {
        return Err((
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
        return Err((
            "ValueError",
            format!("path is not normalized: \"{}\"", path.to_string_lossy()),
        ));
    }
    Ok(())
}

/// Whether `path` exists on disk, ignoring ENOENT, EBADF, ENOTDIR, and ELOOP
/// and reporting other stat errors (such as EACCES).
pub fn exists(path: &Path) -> Result<bool, Raised> {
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
        Err(e) => Err(python_os::os_error(&e, path)),
    }
}

/// Maps a `@rules_rust//rust/runfiles` creation error to `(class, words)`.
fn runfiles_error(error: runfiles::RunfilesError, path: &OsStr) -> Raised {
    match error {
        runfiles::RunfilesError::RunfilesDirNotFound => (
            "FileNotFoundError",
            format!("{} is not in the runfiles", path.to_string_lossy()),
        ),
        runfiles::RunfilesError::RunfilesManifestIoError(io_err)
        | runfiles::RunfilesError::RunfilesDirIoError(io_err)
        | runfiles::RunfilesError::RepoMappingIoError(io_err)
        | runfiles::RunfilesError::RunfileIoError(io_err) => {
            let class = io_err
                .raw_os_error()
                .map(python_os::os_class)
                .unwrap_or("OSError");
            (class, format!("runfiles: {io_err}"))
        }
        runfiles::RunfilesError::RunfilesManifestInvalidFormat => (
            "ValueError",
            "runfiles: manifest could not be parsed".to_string(),
        ),
        runfiles::RunfilesError::RepoMappingNotFound => (
            "FileNotFoundError",
            "runfiles: repo mapping file was not found".to_string(),
        ),
        runfiles::RunfilesError::RepoMappingInvalidFormat => (
            "ValueError",
            "runfiles: repo mapping file could not be parsed".to_string(),
        ),
        runfiles::RunfilesError::RunfileNotFound(missing_path) => (
            "FileNotFoundError",
            format!("runfiles: {} was not found", missing_path.display()),
        ),
    }
}

/// Creates the process's `Runfiles`, honoring `RUNFILES_MANIFEST_FILE` first,
/// then using directory mode directly for an existing `RUNFILES_DIR` or
/// `TEST_SRCDIR` directory so a stale `MANIFEST` inside it is not preferred
/// over the directory itself, and falling back to `Runfiles::create()`
/// otherwise.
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

/// Resolves `path` in `runfiles` in one pass over valid-UTF-8 component
/// prefixes (applying `_repo_mapping` via `rlocation_from` even when a later
/// component is non-UTF-8, and matching parent directory entries in a manifest
/// such as Bazel TreeArtifacts). Only falls back to unmapped `rlocation` when
/// the first component itself is non-UTF-8 (and thus cannot be in
/// `_repo_mapping` or a manifest).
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

/// Looks up `path` in the process's runfiles without checking whether the
/// target exists on disk (used by callers that need to inspect `metadata`
/// errors directly). Absolute paths are validated and returned without
/// requiring a runfiles source.
pub fn rlocation(path: &OsStr) -> Result<Option<PathBuf>, Raised> {
    rlocation_with(path, create_runfiles)
}

fn rlocation_with(
    path: &OsStr,
    create: impl FnOnce() -> runfiles::Result<runfiles::Runfiles>,
) -> Result<Option<PathBuf>, Raised> {
    if path.as_bytes().starts_with(b"/") {
        check_rlocation(path)?;
        return Ok(Some(PathBuf::from(path)));
    }
    let runfiles = create().map_err(|e| runfiles_error(e, path))?;
    check_rlocation(path)?;
    Ok(lookup_in(&runfiles, Path::new(path)))
}

/// The file at `path`, its path in the runfiles (`runfile`), resolved through
/// `@rules_rust//rust/runfiles`: returns `FileNotFoundError` when absent.
/// Absolute paths are validated and checked on disk without requiring runfiles.
pub fn runfile(path: &str) -> Result<PathBuf, Raised> {
    runfile_with(path, create_runfiles)
}

fn runfile_with(
    path: &str,
    create: impl FnOnce() -> runfiles::Result<runfiles::Runfiles>,
) -> Result<PathBuf, Raised> {
    if path.starts_with('/') {
        check_rlocation(OsStr::new(path))?;
        let absolute = PathBuf::from(path);
        return if exists(&absolute)? {
            Ok(absolute)
        } else {
            Err((
                "FileNotFoundError",
                format!("{path} is not in the runfiles"),
            ))
        };
    }
    let runfiles = create().map_err(|e| runfiles_error(e, OsStr::new(path)))?;
    runfile_in(&runfiles, path)
}

/// `runfile` resolved against an explicit `runfiles` instance.
fn runfile_in(runfiles: &runfiles::Runfiles, path: &str) -> Result<PathBuf, Raised> {
    let missing = || {
        (
            "FileNotFoundError",
            format!("{path} is not in the runfiles"),
        )
    };
    check_rlocation(OsStr::new(path))?;
    match lookup_in(runfiles, Path::new(path)) {
        Some(located) if exists(&located)? => Ok(located),
        _ => Err(missing()),
    }
}

/// Creates a private (`0o700`) temporary directory under `base`.
fn mkdtemp_in(base: &Path) -> Result<PathBuf, Raised> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    const MAX_ATTEMPTS: u64 = 10_000;
    let state = std::collections::hash_map::RandomState::new();
    for attempt in 0..MAX_ATTEMPTS {
        let mut hasher = state.build_hasher();
        hasher.write_u64(attempt);
        let mut bits = hasher.finish();
        let mut name = String::from("tmp");
        for _ in 0..8 {
            name.push(char::from(CHARS[(bits % CHARS.len() as u64) as usize]));
            bits /= CHARS.len() as u64;
        }
        let path = base.join(&name);
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(python_os::os_error(&e, &path)),
        }
    }
    Err((
        "FileExistsError",
        format!("could not create temporary directory in {}", base.display()),
    ))
}

/// Where a test writes its report for people (`undeclared_outputs`):
/// `TEST_UNDECLARED_OUTPUTS_DIR` as given when set and non-empty, else a new
/// private (`0o700`) directory under `TEST_TMPDIR` (when set and non-empty) or
/// `std::env::temp_dir()`.
pub fn undeclared_outputs() -> Result<PathBuf, Raised> {
    undeclared_outputs_of(&|name| std::env::var_os(name))
}

/// `undeclared_outputs` using `variable` for environment lookup.
fn undeclared_outputs_of(variable: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, Raised> {
    if let Some(directory) = variable("TEST_UNDECLARED_OUTPUTS_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(directory));
    }
    let base = variable("TEST_TMPDIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    mkdtemp_in(&base)
}

/// `message` as text, as Python's protobuf writes it
/// (`text_format.MessageToString`, of its defaults).
pub fn text_of(message: &DynamicMessage) -> String {
    reports::text_format::text(message)
}

/// The message `name`, of the descriptors of `descriptors`, a
/// `FileDescriptorSet`'s bytes that hold its file and those that it
/// imports, whose bytes are `bytes`, as text (`text_of`): the words of why
/// it can't be read, where the descriptors don't decode, hold no such
/// message, or the bytes aren't one.
pub fn text(descriptors: &[u8], name: &str, bytes: &[u8]) -> Result<String, String> {
    let pool = DescriptorPool::decode(descriptors)
        .map_err(|error| format!("the descriptors don't decode: {error}"))?;
    let index = pool
        .message_index(name)
        .ok_or_else(|| format!("the descriptors hold no message {name}"))?;
    let options = DecodeOptions::new().with_element_memory_limit(usize::MAX);
    let message = DynamicMessage::decode_with_options(Arc::new(pool), index, bytes, &options)
        .map_err(|error| format!("the bytes aren't a {name}: {error}"))?;
    Ok(text_of(&message))
}

/// Writes `text`, a report's (`text`), to `path`, saying where, as
/// `write_report` writes it and prints "Report: <path>".
pub fn write_report(text: &str, path: &Path) -> std::io::Result<()> {
    write_report_saying(text, path, &mut std::io::stdout())
}

/// `write_report`, saying where on `said`.
fn write_report_saying(
    text: &str,
    path: &Path,
    said: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    std::fs::write(path, text)?;
    writeln!(said, "Report: {}", path.display())
}

/// The words of the ValueError of a report at `rlocation`, of the message
/// named `name`, that names no cell (`read_report`): an action that writes
/// a report writes it whole, so an empty one is a bug, which no test may
/// read as a pass.
pub fn unnamed(rlocation: &str, name: &str) -> String {
    String::from_utf8(unnamed_of(rlocation.as_bytes(), name.as_bytes()))
        .expect("the words of strs are a str")
}

/// `unnamed` of the code points of strs, as `str.encode("utf-8",
/// "surrogatepass")` writes them, which may hold a lone surrogate, as a
/// path's undecodable byte decodes, and its words so written, for the
/// binding.
pub fn unnamed_of(rlocation: &[u8], name: &[u8]) -> Vec<u8> {
    [rlocation, b" is no ", name, b": it names no cell"].concat()
}

/// The bytes of the message `name`, of the descriptors of `descriptors`,
/// whose bytes are `bytes`, of its known fields alone, at every depth, as
/// Python's protobuf (upb) reads a report (`FromString`) and the judges'
/// crates take it (`listing.known_fields`): a field of a number that the
/// message doesn't know, or in another wire type than its own, is unknown,
/// and left out, as is a map's entry of any field but its key and its
/// value in their own wire types; and the bytes refused where upb refuses
/// them, of a tag of more than five bytes or 32 bits, of field number 0,
/// of wire type 6 or 7, of a group that isn't closed by its own number, of
/// a varint of more than ten bytes, of a length past their end, of a known
/// str that isn't UTF-8, of a packed field that isn't whole, and of
/// messages nested more than 100 deep, a map's entries among them. Each
/// field kept in its shortest encoding, as upb read it, a varint of ten
/// bytes as its 64 bits, so that buffa reads the values that upb did. The
/// words of why they can't be read where they aren't such a message.
pub fn known_fields(descriptors: &[u8], name: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let pool = DescriptorPool::decode(descriptors)
        .map_err(|error| format!("the descriptors don't decode: {error}"))?;
    let index = pool
        .message_index(name)
        .ok_or_else(|| format!("the descriptors hold no message {name}"))?;
    known_of(&pool, index, bytes, 0).ok_or_else(|| format!("the bytes aren't a {name}"))
}

/// How many messages within messages, groups among them, upb reads.
const DEPTH: usize = 100;

/// A varint of `bytes` at `at`, of at most ten bytes, the bits past 64 of
/// the tenth dropped, as upb reads one; `at` moved past it.
fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value: u64 = 0;
    for index in 0..10 {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f).checked_shl(7 * index).unwrap_or(0);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// A tag of `bytes` at `at`, its field's number and its wire type, as upb
/// reads one: of at most five bytes and 32 bits, of a number past 0.
fn tag(bytes: &[u8], at: &mut usize) -> Option<(u32, u8)> {
    let mut value: u64 = 0;
    for index in 0..5 {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            let value = u32::try_from(value).ok()?;
            let (number, wire) = (value >> 3, (value & 7) as u8);
            return (number != 0).then_some((number, wire));
        }
    }
    None
}

/// `value` as a varint.
fn encoded_varint(mut value: u64, into: &mut Vec<u8>) {
    while value >= 0x80 {
        into.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    into.push(value as u8);
}

/// The wire type of a value of `kind`, alone: of a varint 0, of 64 bits 1,
/// of a length 2, of 32 bits 5.
fn wire_of(kind: buffa_descriptor::SingularKind) -> u8 {
    use buffa_descriptor::{ScalarType as S, SingularKind as K};
    match kind {
        K::Message(_) => 2,
        K::Enum(_) => 0,
        K::Scalar(S::Double | S::Fixed64 | S::Sfixed64) => 1,
        K::Scalar(S::Float | S::Fixed32 | S::Sfixed32) => 5,
        K::Scalar(S::String | S::Bytes) => 2,
        K::Scalar(_) => 0,
    }
}

/// A field's value of `bytes` at `at`, of wire type `wire`, of field
/// `number`, skipped as upb skips an unknown one, a group to the end of
/// its own number, `depth` deep: where its payload is, a length's; None
/// where it isn't wire format.
fn skipped(
    bytes: &[u8],
    at: &mut usize,
    number: u32,
    wire: u8,
    depth: usize,
) -> Option<Option<(usize, usize)>> {
    let past = |at: &mut usize, length: usize| -> Option<()> {
        *at = at.checked_add(length).filter(|&end| end <= bytes.len())?;
        Some(())
    };
    match wire {
        0 => {
            varint(bytes, at)?;
        }
        1 => past(at, 8)?,
        2 => {
            let length = usize::try_from(varint(bytes, at)?).ok()?;
            let start = *at;
            past(at, length)?;
            return Some(Some((start, *at)));
        }
        3 => {
            if depth >= DEPTH {
                return None;
            }
            loop {
                let (inner, inner_wire) = tag(bytes, at)?;
                if inner_wire == 4 {
                    return (inner == number).then_some(None);
                }
                skipped(bytes, at, inner, inner_wire, depth + 1)?;
            }
        }
        5 => past(at, 4)?,
        _ => return None,
    }
    Some(None)
}

/// Whether the elements of a packed list of `kind` fill `payload` whole.
fn packed_whole(kind: buffa_descriptor::SingularKind, payload: &[u8]) -> bool {
    match wire_of(kind) {
        1 => payload.len().is_multiple_of(8),
        5 => payload.len().is_multiple_of(4),
        _ => {
            let mut at = 0;
            while at < payload.len() {
                if varint(payload, &mut at).is_none() {
                    return false;
                }
            }
            true
        }
    }
}

/// Whether a value of `kind` holds as upb holds it: a str is UTF-8.
fn holds(kind: buffa_descriptor::SingularKind, payload: &[u8]) -> bool {
    use buffa_descriptor::{ScalarType, SingularKind};
    !matches!(kind, SingularKind::Scalar(ScalarType::String))
        || std::str::from_utf8(payload).is_ok()
}

/// A known field of number `number`, of wire type `wire`, written to `kept`
/// in its shortest encoding, as upb read it, so that buffa, which refuses a
/// varint's tenth byte past 1, reads what upb did: its tag; of a varint its
/// 64 bits, of `value`, its encoded bytes; of a length, it and `payload`;
/// of 64 or 32 bits, `value`'s.
fn canonical(kept: &mut Vec<u8>, number: u32, wire: u8, value: &[u8], payload: Option<&[u8]>) {
    encoded_varint(u64::from(number) << 3 | u64::from(wire), kept);
    match (wire, payload) {
        (0, _) => encoded_varint(varint(value, &mut 0).unwrap_or(0), kept),
        (2, Some(payload)) => {
            encoded_varint(payload.len() as u64, kept);
            kept.extend_from_slice(payload);
        }
        _ => kept.extend_from_slice(value),
    }
}

/// A packed list's varints, of `payload`, whole (`packed_whole`), each in
/// its shortest encoding, as `canonical` writes one.
fn canonical_varints(payload: &[u8]) -> Vec<u8> {
    let mut found = Vec::with_capacity(payload.len());
    let mut at = 0;
    while at < payload.len() {
        let Some(element) = varint(payload, &mut at) else {
            break;
        };
        encoded_varint(element, &mut found);
    }
    found
}

/// A map's entry of `payload`, of the key `key` and the value `value`, as
/// upb reads it, a message `depth` deep: its key and value in their
/// shortest encodings (`canonical`), the value's known fields alone where
/// it is a message, or None where any other field, or a key or value in
/// another wire type, makes upb keep it whole as unknown, which
/// `known_fields` leaves out; refused (`Err`) where it isn't wire format,
/// is nested more than 100 deep, or its key or value doesn't hold
/// (`holds`).
fn map_entry(
    pool: &DescriptorPool,
    key: buffa_descriptor::ScalarType,
    value: buffa_descriptor::SingularKind,
    payload: &[u8],
    depth: usize,
) -> Result<Option<Vec<u8>>, ()> {
    use buffa_descriptor::SingularKind;
    if depth > DEPTH {
        return Err(());
    }
    let mut kept = Vec::with_capacity(payload.len());
    let mut whole = true;
    let mut at = 0;
    while at < payload.len() {
        let (number, wire) = tag(payload, &mut at).ok_or(())?;
        let value_at = at;
        let span = skipped(payload, &mut at, number, wire, depth).ok_or(())?;
        let kind = match number {
            1 => Some(SingularKind::Scalar(key)),
            2 => Some(value),
            _ => None,
        };
        let inner = span.map(|(from, to)| &payload[from..to]);
        match kind {
            Some(kind) if wire == wire_of(kind) => {
                if let (SingularKind::Message(message), Some(inner)) = (kind, inner) {
                    let inner_kept = known_of(pool, message, inner, depth + 1).ok_or(())?;
                    canonical(&mut kept, number, wire, &[], Some(&inner_kept));
                    continue;
                }
                if let Some(inner) = inner
                    && !holds(kind, inner)
                {
                    return Err(());
                }
                canonical(&mut kept, number, wire, &payload[value_at..at], inner);
            }
            _ => whole = false,
        }
    }
    Ok(whole.then_some(kept))
}

/// The fields of the message `index` of `bytes` that it knows in their
/// wire types (`known_fields`), a message's of its own, in their order,
/// `depth` deep; None where upb refuses the bytes.
fn known_of(
    pool: &DescriptorPool,
    index: MessageIndex,
    bytes: &[u8],
    depth: usize,
) -> Option<Vec<u8>> {
    use buffa_descriptor::{FieldKind, SingularKind};
    if depth > DEPTH {
        return None;
    }
    let message = pool.message(index);
    let mut kept = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let (number, wire) = tag(bytes, &mut at)?;
        let value = at;
        let span = skipped(bytes, &mut at, number, wire, depth)?;
        let Some(field) = message.field(number) else {
            continue;
        };
        let payload = span.map(|(from, to)| &bytes[from..to]);
        match (field.kind(), wire, payload) {
            (
                FieldKind::Singular(SingularKind::Message(inner))
                | FieldKind::List(SingularKind::Message(inner)),
                2,
                Some(payload),
            ) => {
                let inner_kept = known_of(pool, inner, payload, depth + 1)?;
                canonical(&mut kept, number, wire, &[], Some(&inner_kept));
            }
            (FieldKind::Map { key, value: held }, 2, Some(payload)) => {
                if let Some(entry) = map_entry(pool, key, held, payload, depth + 1).ok()? {
                    canonical(&mut kept, number, wire, &[], Some(&entry));
                }
            }
            (FieldKind::Singular(kind) | FieldKind::List(kind), wire, payload)
                if wire == wire_of(kind) =>
            {
                if let Some(payload) = payload
                    && !holds(kind, payload)
                {
                    return None;
                }
                canonical(&mut kept, number, wire, &bytes[value..at], payload);
            }
            (FieldKind::List(kind), 2, Some(payload))
                if !matches!(kind, SingularKind::Message(_)) =>
            {
                if !packed_whole(kind, payload) {
                    return None;
                }
                if wire_of(kind) == 0 {
                    canonical(
                        &mut kept,
                        number,
                        wire,
                        &[],
                        Some(&canonical_varints(payload)),
                    );
                } else {
                    canonical(&mut kept, number, wire, &[], Some(payload));
                }
            }
            _ => {}
        }
    }
    Some(kept)
}
