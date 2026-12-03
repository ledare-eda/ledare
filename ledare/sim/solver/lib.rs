// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The solver kernel: a session's instructions and models in, its
//! directory of results out (proposals/arrow_waveforms.md, "Results"). Every
//! solver action runs it alone (ledare/spec/simulation.bzl), so its binary
//! and its runfiles are in every solver action's key, and a change to a
//! byte of it reruns every simulation of every block
//! (//ledare/sim:kernel_closure_test pins its closure). Keep it
//! independent of circuits, benches, specs and waveform analysis.
//!
//! A session's directory holds its protobuf, `session.binpb` ([`SESSION`]):
//! the request's digest and its text outputs; and an Arrow file of each of
//! its plots, the output's name with `.raw` replaced by `.arrow`
//! ([`plot_file`]), which the crate `waveforms_write` writes a batch of
//! points at a time from ngspice's raw plot, so that the kernel holds about
//! two batches of a plot and never a whole one. It links the writer and no
//! reader (decisions/netlists_and_simulation.md, "ngspice's raw plots are
//! read ..."). It checks a plot's header as the Python kernel did, and
//! fails with its words (kernel_test.py), reading the header's fields with
//! Python's `int`, `repr` and `splitlines` semantics. Prost encodes the
//! protobuf deterministically, with no maps or packed fields and each
//! message's fields in number order.
//!
//! It returns UTF-8 text unchanged (`Output.text`) and fails a session if
//! ngspice printed an error, even if ngspice exited 0 and wrote its outputs
//! (`reported_error`).

use std::collections::{BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use prost::Message;
use session_proto::ledare::sim::{SessionRequest, SessionResult, Waveform};
use sha2::{Digest, Sha256};
use waveforms_write::{Plot, Vector, write_points};

#[cfg(test)]
mod tests;

/// The placeholder for the models' directory in a deck (`kernel.MODELS` in
/// ledare/sim/kernel.py).
pub const MODELS: &str = "@LEDARE_MODELS@";

/// The placeholder for the directory that a deck writes its outputs to
/// (`kernel.OUTPUT`).
pub const OUTPUT: &str = "@LEDARE_OUTPUT@";

/// What the kernel puts in `OUTPUT`'s place: the session's directory, in
/// which ngspice runs, as a relative path, as ngspice lower-cases the path
/// to which a command's output is sent (`show ... > @LEDARE_OUTPUT@/x`), so
/// that under a temporary directory whose path has a capital letter the
/// file would be lost without a word.
pub const WRITTEN_TO: &str = ".";

/// The end of the line that ngspice prints for a line that it runs as a
/// command and that is none, as a deck that a `.title *ng_script` line makes
/// a script prints for each of its circuit's cards.
const NO_SUCH_COMMAND: &str = "no such command available in ngspice";

/// The file of a session's protobuf in its directory: the request's digest
/// and its text outputs, a `SessionResult`.
pub const SESSION: &str = "session.binpb";

/// The end of a plot output's name, which its file's name replaces with
/// [`ARROW`].
const RAW: &str = ".raw";

/// The end of a plot's file's name.
const ARROW: &str = ".arrow";

/// The name of the file of the plot output `name` in its session's
/// directory: `name` with `.raw` replaced by `.arrow`, `m0_7_0.arrow` of
/// `m0_7_0.raw`; none where it doesn't end with `.raw`, which no plot output's
/// name does.
pub fn plot_file(name: &str) -> Option<String> {
    name.strip_suffix(RAW).map(|stem| format!("{stem}{ARROW}"))
}

/// Why a session failed, which the kernel prints.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// A failed solver invocation or invalid solver output
    /// (`kernel.SimulationError`).
    Failed(String),
    /// ngspice ran past its deadline, and was killed
    /// (`kernel.SimulationTimeout`).
    Timeout(String),
    /// The kernel's own I/O failed, not the session: it couldn't make the
    /// session's directory or write its files, start ngspice or read what
    /// it wrote (`OSError`, as the Python kernel raised, which a sweep's
    /// shared results don't keep).
    Io(String),
    /// The files that its caller gave it to write aren't the request's: a
    /// plot file of no plot output, or a plot output without its file, or a
    /// plot's file outside the session's directory. The template that
    /// declares a session's files and the kernel disagree, which no session
    /// is the cause of.
    Usage(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Failed(message)
            | Error::Timeout(message)
            | Error::Io(message)
            | Error::Usage(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

fn failed<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error::Failed(message.into()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The digest that names `request` (`kernel.digest`): SHA-256 of its
/// deterministic encoding, in lowercase hex.
pub fn digest(request: &SessionRequest) -> String {
    hex(&Sha256::digest(request.encode_to_vec()))
}

/// `data` without the ASCII whitespace at its ends, as Python's
/// `bytes.strip()` strips it.
fn strip(data: &[u8]) -> &[u8] {
    let space = |byte: &u8| b" \t\n\r\x0b\x0c".contains(byte);
    let start = data
        .iter()
        .position(|byte| !space(byte))
        .unwrap_or(data.len());
    let end = data
        .iter()
        .rposition(|byte| !space(byte))
        .map_or(start, |at| at + 1);
    &data[start..end]
}

/// The integer that Python's `int(text)` reads from stripped `text`: an
/// optional sign, then decimal digits that single underscores may separate;
/// None where `int` raises. One beyond i128 saturates, as only its sign and
/// that it matches no payload's length matter.
fn python_int(text: &[u8]) -> Option<i128> {
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || digits[0] == b'_' || digits[digits.len() - 1] == b'_' {
        return None;
    }
    let mut value: i128 = 0;
    let mut underscore = false;
    for &byte in digits {
        if byte == b'_' {
            if underscore {
                return None;
            }
            underscore = true;
            continue;
        }
        underscore = false;
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value
            .saturating_mul(10)
            .saturating_add(i128::from(byte - b'0'));
    }
    Some(if negative { -value } else { value })
}

/// Whether Python's `str.isprintable` holds for non-ASCII `c`, for the
/// characters that a plot's prefix could hold: not the C1 controls nor the
/// separators and format characters that it escapes. (A plot's name is
/// ASCII, and Ledare's prefixes are too.)
fn printable(c: char) -> bool {
    !matches!(
        c,
        '\u{80}'..='\u{a0}'
            | '\u{ad}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200f}'
            | '\u{2028}'..='\u{202f}'
            | '\u{205f}'..='\u{2064}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// `text` as Python's `repr` writes a `str`.
fn python_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut written = String::new();
    written.push(quote);
    for c in text.chars() {
        match c {
            '\\' => written.push_str("\\\\"),
            '\t' => written.push_str("\\t"),
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            c if c == quote => {
                written.push('\\');
                written.push(c);
            }
            c if c < ' ' || c == '\u{7f}' => written.push_str(&format!("\\x{:02x}", c as u32)),
            c if c.is_ascii() || printable(c) => written.push(c),
            c if (c as u32) < 0x100 => written.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) < 0x10000 => written.push_str(&format!("\\u{:04x}", c as u32)),
            c => written.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    written.push(quote);
    written
}

/// The line that ends a binary raw plot's header, before its values.
const BINARY: &[u8] = b"Binary:\n";

/// The line before the values of a plot that ngspice wrote as text.
const VALUES: &[u8] = b"Values:";

/// The keys of the fields of a raw plot's header that the kernel uses, as
/// Python's `bytes.strip` leaves them: the plot's name, its flags and its
/// counts.
const NAME: &[u8] = b"Plotname";
const FLAGS: &[u8] = b"Flags";
const VARIABLES: &[u8] = b"No. Variables";
const POINTS: &[u8] = b"No. Points";
const KEYS: [&[u8]; 4] = [NAME, FLAGS, VARIABLES, POINTS];

/// The longest of [`KEYS`].
const KEY_MOST: usize = 13;

/// Whether `byte` is whitespace that Python's `bytes.strip` strips within a
/// line, whose `\n` and `\r` end it.
fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\x0b' | b'\x0c')
}

/// What the kernel keeps of a binary raw plot's header, read a line at a
/// time ([`read_header`]): the last value of each field that it uses, the
/// plot's name, its flags and its counts, as a later line's field replaced
/// an earlier one's in the Python's dict of them; and each variable's name
/// and kind, of the lines that begin with a tab or a space. Of any other
/// line, the title, the date, the command, a blank line or anything else,
/// it keeps nothing, however long the line. So what it holds is in
/// proportion to the variables that the header lists, as many as the plot's
/// file can hold, which the plot needs anyway.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// The last `Plotname`'s value, stripped.
    name: Option<Vec<u8>>,
    /// Whether the last `Flags`' value holds `complex`.
    complex: bool,
    /// The last `No. Variables`' and `No. Points`' values as Python's
    /// `int` reads them; none where the field is missing or isn't one.
    variables: Option<i128>,
    points: Option<i128>,
    /// The vector of each line that lists a variable, in order, of those
    /// that it keeps (`kept_all`).
    vectors: Vec<Vector>,
    /// The lines that list a variable, each beginning with a tab or a space.
    listed: u64,
    /// Whether one of them had fewer than two words.
    unnamed: bool,
    /// Whether it kept the vector of every line that lists one: it keeps
    /// none past what the header's `No. Variables` declared when the line
    /// came, nor past what the file's length can hold, and none after one
    /// that it didn't keep.
    kept_all: bool,
    /// The header's length in bytes, before its `Binary:\n`.
    length: u64,
}

/// Where a line of a header is in the key of a field: as Python's `bytes.
/// strip` reads the bytes before its first colon, without holding them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    /// Before the key's first byte, past leading whitespace.
    Lead,
    /// In it: the bytes so far, and the whitespace since its last other
    /// byte, none, one space, or other (more, or not a space).
    Name([u8; KEY_MOST], usize, Gap),
    /// Past the first colon, of a field that the kernel uses: which.
    Used(usize),
    /// Of no field that the kernel uses.
    Unused,
}

/// Whitespace within a key since its last other byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gap {
    None,
    Space,
    Other,
}

/// A line of a header as it is read: what it keeps of it.
struct Line {
    /// Its bytes so far.
    length: u64,
    /// Whether it lists a variable, its first byte a tab or a space.
    variable: bool,
    /// The whole line, where it lists a variable whose vector is kept.
    kept: Option<Vec<u8>>,
    /// Where it is in the key of a field.
    key: Key,
    /// The value of the field that the kernel uses, past its colon.
    value: Vec<u8>,
    /// Its last bytes, up to seven, for `Values:` and `Binary:`.
    tail: [u8; 7],
}

impl Line {
    fn new() -> Line {
        Line {
            length: 0,
            variable: false,
            kept: None,
            key: Key::Lead,
            value: Vec::new(),
            tail: [0; 7],
        }
    }

    /// Takes `byte`, not a line's end; `keep` says whether, where it is the
    /// line's first and the line lists a variable, its vector is kept.
    fn take(&mut self, byte: u8, keep: bool) {
        if self.length == 0 {
            self.variable = byte == b'\t' || byte == b' ';
            if self.variable && keep {
                self.kept = Some(Vec::new());
            }
        }
        self.length += 1;
        self.tail.copy_within(1.., 0);
        self.tail[6] = byte;
        if let Some(kept) = &mut self.kept {
            kept.push(byte);
        }
        self.key = match self.key {
            Key::Lead if space(byte) => Key::Lead,
            Key::Lead if byte == b':' => Key::Unused,
            Key::Lead => {
                let mut bytes = [0; KEY_MOST];
                bytes[0] = byte;
                Key::Name(bytes, 1, Gap::None)
            }
            Key::Name(bytes, length, _) if byte == b':' => KEYS
                .iter()
                .position(|key| *key == &bytes[..length])
                .map_or(Key::Unused, Key::Used),
            Key::Name(bytes, length, gap) if space(byte) => {
                let gap = match gap {
                    Gap::None if byte == b' ' => Gap::Space,
                    _ => Gap::Other,
                };
                Key::Name(bytes, length, gap)
            }
            Key::Name(mut bytes, mut length, gap) => {
                // A key's inner whitespace is one space, as each of the
                // keys' is, and it is no longer than the longest.
                let room = KEY_MOST - length;
                match gap {
                    Gap::Other => Key::Unused,
                    Gap::Space if room < 2 => Key::Unused,
                    Gap::None if room < 1 => Key::Unused,
                    _ => {
                        if gap == Gap::Space {
                            bytes[length] = b' ';
                            length += 1;
                        }
                        bytes[length] = byte;
                        Key::Name(bytes, length + 1, Gap::None)
                    }
                }
            }
            Key::Used(key) => {
                self.value.push(byte);
                Key::Used(key)
            }
            Key::Unused => Key::Unused,
        };
    }

    /// Whether its last seven bytes are `word`'s.
    fn ends_with(&self, word: &[u8]) -> bool {
        self.length >= 7 && self.tail == word
    }

    /// Drops its last seven bytes, `Binary:`, which end the header and are
    /// none of its lines'. None of them is a colon of a key that the kernel
    /// uses, as no key ends with `Binary`.
    fn drop_binary(&mut self) {
        self.length -= 7;
        if let Some(kept) = &mut self.kept {
            kept.truncate(kept.len().saturating_sub(7));
        }
        if let Key::Used(_) = self.key {
            self.value.truncate(self.value.len().saturating_sub(7));
        }
    }
}

impl Header {
    /// How many vectors it keeps: the header's `No. Variables` so far, and
    /// no more than the file's `length` holds of values, a value of 8 bytes
    /// at least each, which a plot's payload must hold.
    fn room(&self, length: u64) -> u64 {
        let declared = self
            .variables
            .map_or(0, |count| u64::try_from(count).unwrap_or(0));
        declared.min(length / 8)
    }

    /// Takes the line `line`, which has ended.
    fn end(&mut self, line: &mut Line) {
        if line.variable {
            self.listed += 1;
            match line.kept.take() {
                Some(kept) => {
                    let text = String::from_utf8_lossy(&kept);
                    let words: Vec<&str> = text.split_whitespace().collect();
                    match words.as_slice() {
                        [_, name, rest @ ..] => self.vectors.push(Vector {
                            name: name.to_ascii_lowercase(),
                            kind: rest.first().copied().unwrap_or("").to_string(),
                        }),
                        _ => self.unnamed = true,
                    }
                }
                None => self.kept_all = false,
            }
        }
        if let Key::Used(key) = line.key {
            let value = strip(&line.value);
            match KEYS[key] {
                NAME => self.name = Some(value.to_vec()),
                FLAGS => self.complex = value.windows(7).any(|window| window == b"complex"),
                VARIABLES => self.variables = python_int(value),
                _ => self.points = python_int(value),
            }
        }
        *line = Line::new();
    }

    /// The plot that it describes, as the Python kernel checked a header,
    /// and its points, of a plot whose values are `payload` bytes and whose
    /// name begins with `prefix` in lower case: its name, its flags, and its
    /// vectors, each of a line that begins with a tab or a space, its name
    /// the line's second word in lower case and its kind its third, as
    /// ngspice writes them ("\t0\tv(out)\tvoltage", the kind maybe followed
    /// by "dims=1" or "grid=3"), as `raw_plot` reads them.
    pub fn plot(self, payload: u64, prefix: &str) -> Result<(Plot, usize), String> {
        let invalid = || "invalid raw plot header".to_string();
        let count = self.variables.ok_or_else(invalid)?;
        let points = self.points.ok_or_else(invalid)?;
        let name = self
            .name
            .filter(|value| value.is_ascii())
            .map(|value| String::from_utf8_lossy(&value).into_owned())
            .ok_or_else(invalid)?;
        if !name.to_ascii_lowercase().starts_with(prefix) || count < 1 || points < 1 {
            return Err(format!(
                "expected {}, received {}",
                python_repr(prefix),
                python_repr(&name)
            ));
        }
        let width: u128 = if self.complex { 16 } else { 8 };
        let length = (count as u128)
            .checked_mul(points as u128)
            .and_then(|values| values.checked_mul(width));
        if length != Some(u128::from(payload)) {
            return Err("raw plot has an invalid binary payload length".to_string());
        }
        // A header that lists its variables before it declares how many,
        // or declares fewer and then more, which no plot of ngspice's does,
        // is refused as one that lists another count than it declares, as
        // the vectors past what it had declared weren't kept.
        if i128::from(self.listed) != count || !self.kept_all {
            return Err("raw plot has an invalid variable count".to_string());
        }
        if self.unnamed {
            return Err("raw plot has an invalid variable line".to_string());
        }
        // The payload's length, which a file holds, bounds the points.
        let points = usize::try_from(points).map_err(|_| invalid())?;
        Ok((
            Plot {
                name,
                complex: self.complex,
                vectors: self.vectors,
            },
            points,
        ))
    }
}

/// A raw plot's header, the bytes before its first `Binary:\n`, read from
/// `input` a byte at a time, of at most `length` bytes, the file's, which it
/// leaves at the plot's first value; read as Python's `bytes.splitlines`
/// splits it into lines, at `\n`, `\r\n` and `\r`, with no line after a
/// last separator, and keeping only what it uses of each ([`Header`]).
/// None where the file has no `Binary:\n`, as ngspice's text plots haven't,
/// which it knows of a plot written as text at its `Values:` line and of
/// any other file at its end, having kept nothing of what it read past.
fn read_header(input: &mut impl BufRead, length: u64) -> io::Result<Option<Header>> {
    let mut header = Header {
        kept_all: true,
        ..Header::default()
    };
    let mut line = Line::new();
    // Whether the last byte was a `\r`, whose `\n` ends no other line.
    let mut returned = false;
    let mut read: u64 = 0;
    loop {
        let buffer = input.fill_buf()?;
        let left = usize::try_from(length - read).unwrap_or(usize::MAX);
        let available = &buffer[..buffer.len().min(left)];
        if available.is_empty() {
            return Ok(None);
        }
        for (at, &byte) in available.iter().enumerate() {
            let was_returned = std::mem::replace(&mut returned, false);
            match byte {
                b'\n' if was_returned => {}
                // `Binary:\n` ends at a newline, so its first occurrence
                // ends the line in which it is first read.
                b'\n' if line.ends_with(b"Binary:") => {
                    line.drop_binary();
                    if line.length > 0 {
                        header.end(&mut line);
                    }
                    header.length = read + at as u64 + 1 - BINARY.len() as u64;
                    input.consume(at + 1);
                    return Ok(Some(header));
                }
                b'\n' | b'\r' => {
                    if line.length == VALUES.len() as u64 && line.ends_with(VALUES) {
                        return Ok(None);
                    }
                    header.end(&mut line);
                    returned = byte == b'\r';
                }
                _ => {
                    let keep = header.kept_all && header.listed < header.room(length);
                    line.take(byte, keep);
                }
            }
        }
        let taken = available.len();
        input.consume(taken);
        read += taken as u64;
    }
}

/// The header of a binary raw plot `data`, read as [`read_header`] reads a
/// file's; none where it has no `Binary:\n`.
pub fn parsed_header(data: &[u8]) -> Option<Header> {
    let mut input = data;
    read_header(&mut input, data.len() as u64).unwrap_or(None)
}

/// Checks the binary raw plot at `path` (`Header::plot`), whose name begins
/// with `prefix`, and writes its Arrow file at `written`, the file `target`
/// of the session's directory as the kernel writes it ([`Session`]), a batch
/// of its points at a time (`waveforms_write::write_points`), holding what
/// it keeps of its header, the batch that it reads and the batch that it
/// writes. A plot that doesn't check fails the session, in the Python
/// kernel's words; what the file system fails to give or take is the
/// kernel's, in words that name `target`.
fn convert(path: &Path, prefix: &str, written: &Path, target: &Path) -> Result<(), PlotError> {
    let file = File::open(path).map_err(PlotError::Io)?;
    let length = file.metadata().map_err(PlotError::Io)?.len();
    let mut input = BufReader::new(file);
    let header = read_header(&mut input, length)
        .map_err(PlotError::Io)?
        .ok_or_else(|| PlotError::Failed("ngspice did not write a binary raw plot".to_string()))?;
    let payload = length.saturating_sub(header.length + BINARY.len() as u64);
    let (plot, points) = header.plot(payload, prefix).map_err(PlotError::Failed)?;
    let output = File::create(written).map_err(|cause| {
        PlotError::Io(io::Error::new(
            cause.kind(),
            format!("can't write {}: {cause}", target.display()),
        ))
    })?;
    write_points(&plot, points, input.take(payload), output)
        .map(drop)
        .map_err(|error| PlotError::Io(io::Error::other(error.0)))
}

/// Why a plot wasn't written: it doesn't check, or the file system failed.
enum PlotError {
    Failed(String),
    Io(io::Error),
}

/// A session's directory as the kernel writes it: a directory of its own
/// beside the session's, under a short name of this process's that holds
/// no output's name, `.<pid>-<n>.writing`, which holds each of the
/// session's files under its final name, and which it renames to the
/// session's directory once every one is written ([`Session::publish`]).
/// Where the session fails before then, dropping it removes that directory
/// and nothing else.
///
/// What a reader may assume: a session's directory under its final name
/// holds exactly one run's whole outputs, its plots' Arrow files and its
/// protobuf. A run that fails or is stopped leaves it absent or as it was,
/// never mixed; a reader that finds none has no result. A solver action,
/// whose paths are mapped, runs in a sandbox, whose directories Bazel
/// discards; a run stopped before its rename outside one leaves its
/// directory under its own name, which no solver's template declares and
/// which the removal of stale results (ledare/spec/stale_results) removes
/// as an entry of no current request.
struct Session {
    /// The session's directory.
    target: PathBuf,
    /// The directory that it writes, beside it.
    written: PathBuf,
    /// Whether it published `written`.
    published: bool,
}

/// The number of the next directory that this process names beside a
/// session's.
static NAMED: AtomicU64 = AtomicU64::new(0);

impl Session {
    /// A directory beside `target`, the session's, of this process's own,
    /// named `.<pid>-<n>.<what>`.
    fn beside(target: &Path, what: &str) -> PathBuf {
        let n = NAMED.fetch_add(1, Ordering::Relaxed);
        target.with_file_name(format!(".{}-{n}.{what}", std::process::id()))
    }

    /// The session whose directory is `target`, written beside it.
    fn create(target: &Path) -> Result<Session, Error> {
        let written = Session::beside(target, "writing");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&written)
            .map_err(|cause| Error::Io(format!("can't write {}: {cause}", target.display())))?;
        Ok(Session {
            target: target.to_path_buf(),
            written,
            published: false,
        })
    }

    /// The path at which it writes the file `name` of the session.
    fn file(&self, name: &OsStr) -> PathBuf {
        self.written.join(name)
    }

    /// Renames the directory that it wrote to the session's: over an empty
    /// one, as Bazel makes the parent of an action's outputs, at once; over
    /// one of an earlier run's files, as an in-process caller's retry finds
    /// it, by setting that one aside under another name of its own, renaming
    /// its own in, and then removing the one set aside, or, where its own
    /// doesn't get in, renaming that one back. Its own takes the mode of the
    /// one that it replaces, or a directory's usual one.
    fn publish(mut self) -> Result<(), Error> {
        let io =
            |cause: io::Error| Error::Io(format!("can't write {}: {cause}", self.target.display()));
        let mode = fs::metadata(&self.target).map_or(0o755, |found| found.permissions().mode());
        fs::set_permissions(&self.written, fs::Permissions::from_mode(mode)).map_err(io)?;
        match fs::rename(&self.written, &self.target) {
            Ok(()) => {
                self.published = true;
                return Ok(());
            }
            Err(cause)
                if matches!(
                    cause.kind(),
                    io::ErrorKind::DirectoryNotEmpty | io::ErrorKind::AlreadyExists
                ) => {}
            Err(cause) => return Err(io(cause)),
        }
        let aside = Session::beside(&self.target, "replaced");
        fs::rename(&self.target, &aside).map_err(io)?;
        if let Err(cause) = fs::rename(&self.written, &self.target) {
            let _ = fs::rename(&aside, &self.target);
            return Err(io(cause));
        }
        self.published = true;
        // What it can't remove of the one set aside is an entry of no
        // current request, which the removal of stale results removes.
        let _ = fs::remove_dir_all(&aside);
        Ok(())
    }
}

impl Drop for Session {
    /// Removes the directory that it wrote, where it didn't publish it.
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.written);
        }
    }
}

/// Where the kernel writes a session's files, as its caller gives them: the
/// session's protobuf ([`SESSION`]), and an Arrow file of each plot output
/// of its request, in the protobuf's directory, named by [`plot_file`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub session: PathBuf,
    pub plots: Vec<PathBuf>,
}

impl Files {
    /// The session's directory, its protobuf's, which the kernel replaces
    /// with the one that it writes ([`Session`]).
    fn directory(&self) -> &Path {
        self.session.parent().unwrap_or(Path::new(""))
    }

    /// The files of the request's plots, by their outputs' names, where
    /// `self.plots` are those of the request's plot outputs, `plots`, each
    /// once, every one in the session's directory, and no other; and the
    /// session's directory is one of its own, named.
    fn of(&self, plots: &[&str]) -> Result<HashMap<String, PathBuf>, Error> {
        if !matches!(
            self.directory().components().next_back(),
            Some(Component::Normal(_))
        ) {
            return Err(Error::Usage(format!(
                "{} isn't in a session's directory of its own",
                self.session.display()
            )));
        }
        let directory = self.session.parent();
        let mut given: HashMap<String, PathBuf> = HashMap::new();
        for path in &self.plots {
            let name = path.file_name().map(|name| name.to_string_lossy());
            match name {
                Some(name) if path.parent() == directory => {
                    if given.insert(name.to_string(), path.clone()).is_some() {
                        return Err(Error::Usage(format!("{} is given twice", path.display())));
                    }
                }
                _ => {
                    return Err(Error::Usage(format!(
                        "{} isn't in the session's directory, {}'s",
                        path.display(),
                        self.session.display()
                    )));
                }
            }
        }
        let wanted: BTreeSet<String> = plots.iter().filter_map(|name| plot_file(name)).collect();
        let found: BTreeSet<String> = given.keys().cloned().collect();
        if wanted != found {
            let list =
                |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>().join(", ");
            return Err(Error::Usage(format!(
                "the plots' files given, [{}], aren't the request's, [{}]",
                list(&found),
                list(&wanted)
            )));
        }
        Ok(plots
            .iter()
            .filter_map(|name| Some((name.to_string(), given[&plot_file(name)?].clone())))
            .collect())
    }
}

/// What a process wrote, as text, as Python's text mode decodes it: UTF-8,
/// and each `\r\n` and `\r` a `\n`; each invalid sequence replaced, where
/// the Python kernel's text mode raised, so that a session whose ngspice
/// wrote one failed with a traceback (none of the pools' did).
fn text(written: &[u8]) -> String {
    String::from_utf8_lossy(written)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// The last 40 lines of `log`, as Python's `str.splitlines` splits them.
fn tail(log: &str) -> String {
    let separator = |c: char| {
        matches!(
            c,
            '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    };
    let mut lines: Vec<&str> = log.split(separator).collect();
    // As splitlines, no empty line after a last separator.
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines[lines.len().saturating_sub(40)..].join("\n")
}

/// The first line of `log` by which ngspice reported an error: one that
/// begins, after its indentation, as ngspice's messages of an error do
/// (`error_message`), or that ends with `NO_SUCH_COMMAND`. Its warnings, as
/// "Warning: m=xx on .subckt line ...", which every session of GF180MCU's
/// models prints, are none, and so is a line of its tables of nodes, as the
/// initial transient solution's, which begins with a node's name, as
/// "error" or "error_amp" can.
pub fn reported_error(log: &str) -> Option<&str> {
    log.lines()
        .find(|line| error_message(line.trim_start()) || line.trim_end().ends_with(NO_SUCH_COMMAND))
}

/// Whether `line` begins as one of ngspice 47's messages of an error does,
/// in its sources' forms: "error", in any case, then ": " or the line's end
/// ("Error: no such vector", "ERROR: can not handle"), ", " ("ERROR,
/// library file %s not found"), " - " ("ERROR - Unable to ..."), " ("
/// ("Error (Factor) ..."), a bracketed or parenthesized name and ":"
/// ("ERROR[%s]:", "Error(plotit.c--plotit):"), or one or two spaces and a
/// word ("Error on line", "Error in", "ERROR parsing", "ERROR  while
/// parsing"). A table of nodes pads a name to 30 characters and right-aligns
/// its value in 15 (src/spicelib/analysis/dctran.c, "%-30s %15g"), so that
/// a node "error" is followed by spaces and a number, and a longer name by
/// a character of the name.
fn error_message(line: &str) -> bool {
    let Some(rest) = line
        .get(..5)
        .filter(|word| word.eq_ignore_ascii_case("error"))
        .map(|_| &line[5..])
    else {
        return false;
    };
    let named = |open: char, close: char| {
        rest.strip_prefix(open)
            .and_then(|inner| inner.split_once(close))
            .is_some_and(|(name, after)| !name.is_empty() && after.starts_with(':'))
    };
    let word = |after: &str| after.starts_with(|c: char| c.is_ascii_alphabetic());
    rest == ":"
        || rest.starts_with(": ")
        || rest.starts_with(", ")
        || rest.starts_with(" - ")
        || rest.starts_with(" (")
        || named('[', ']')
        || named('(', ')')
        || rest
            .strip_prefix(' ')
            .is_some_and(|after| word(after) || after.strip_prefix(' ').is_some_and(word))
}

/// Whether `name` is a basename, as Python's `Path(name).name == name`
/// holds: no separator, and not ".", whose name is "".
fn basename(name: &str) -> bool {
    !name.contains('/') && name != "."
}

/// `path`, absolute, its symbolic links resolved, as Python's
/// `Path.resolve()` resolves it: what doesn't exist is appended as it is.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = std::env::current_dir()?;
    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => resolved = PathBuf::from("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                let next = resolved.join(name);
                resolved = fs::canonicalize(&next).unwrap_or(next);
            }
        }
    }
    Ok(resolved)
}

/// A directory of the session's own, removed with what is in it when
/// dropped, named as Python's `tempfile.TemporaryDirectory(prefix=...)`
/// names one, under `std::env::temp_dir()`.
struct Scratch(PathBuf);

impl Scratch {
    fn create(prefix: &str) -> io::Result<Scratch> {
        use std::hash::{BuildHasher, Hasher};
        const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
        let root = std::env::current_dir()?.join(std::env::temp_dir());
        let mut last = None;
        for attempt in 0u64..100 {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u64(attempt);
            hasher.write_u32(std::process::id());
            let mut random = hasher.finish();
            let mut name = prefix.to_string();
            for _ in 0..8 {
                name.push(LETTERS[(random % LETTERS.len() as u64) as usize] as char);
                random /= LETTERS.len() as u64;
            }
            let path = root.join(name);
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Scratch(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = Some(error),
                Err(error) => return Err(error),
            }
        }
        Err(last.unwrap_or_else(|| io::Error::other("no temporary directory")))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// How the kernel runs ngspice.
pub struct Solver {
    /// The ngspice to run: //third_party/ngspice's launcher.
    pub ngspice: PathBuf,
    /// ngspice's environment, but for its HOME, the session's directory.
    pub environment: Vec<(OsString, OsString)>,
    /// The seconds after which ngspice is killed and the session fails, or
    /// None: an in-process caller's deadline. A solver action has none
    /// (decisions/netlists_and_simulation.md, "A simulation pool's actions
    /// ... have no deadline of their own").
    pub deadline: Option<u64>,
}

/// What ngspice writes on one of its pipes, read in a thread of its own, so
/// that ngspice never waits on a full pipe, and kept as it is read, so that
/// what it wrote by its deadline is there while a process that it started
/// (a deck's `shell` command) holds the pipe open.
struct Drain {
    written: Arc<Mutex<Vec<u8>>>,
    /// Disconnected when the pipe has closed and all of it is read; nothing
    /// is sent on it.
    finished: mpsc::Receiver<()>,
}

impl Drain {
    fn start(source: Option<impl Read + Send + 'static>) -> Drain {
        let written = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&written);
        let (reading, finished) = mpsc::channel();
        thread::spawn(move || {
            let _reading = reading;
            let Some(mut source) = source else {
                return;
            };
            let mut buffer = [0; 1 << 16];
            loop {
                match source.read(&mut buffer) {
                    Ok(0) => return,
                    Ok(count) => kept
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend_from_slice(&buffer[..count]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => return,
                }
            }
        });
        Drain { written, finished }
    }

    /// Whether the pipe has closed by `end`, waiting for it until then, or
    /// for as long as it takes where there is no end.
    fn closed(&self, end: Option<Instant>) -> bool {
        let Some(end) = end else {
            // Nothing is sent, so it returns as the reader ends.
            let _ = self.finished.recv();
            return true;
        };
        let left = end.saturating_duration_since(Instant::now());
        !matches!(
            self.finished.recv_timeout(left),
            Err(RecvTimeoutError::Timeout)
        )
    }

    /// What has been read so far.
    fn written(&self) -> Vec<u8> {
        self.written
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// How a run of ngspice ended: its exit status, or None where it ran past
/// its deadline, and what it wrote on stdout and stderr by then.
struct Ran {
    status: Option<ExitStatus>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// ngspice's exit status, or None where it hadn't exited by `end`, when it
/// is killed, and waited for.
fn wait(child: &mut Child, end: Option<Instant>) -> io::Result<Option<ExitStatus>> {
    let Some(end) = end else {
        return child.wait().map(Some);
    };
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let now = Instant::now();
        if now >= end {
            // The process that the kernel started is ngspice itself, as
            // //third_party/ngspice's launcher execs it.
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep((end - now).min(Duration::from_millis(5)));
    }
}

/// Runs ngspice on `deck`, until it has exited and closed its pipes, or,
/// given a deadline, until then at most, as Python's `subprocess.run` with
/// a timeout did: past it, ngspice is killed and waited for, and the run
/// returns what it read by then, waiting for no process that holds the
/// pipes, which ngspice's end doesn't close.
fn run(solver: &Solver, deck: &Path, directory: &Path) -> io::Result<Ran> {
    // ngspice stays in the kernel's process group, which Bazel kills when it
    // cancels the action.
    let mut child = Command::new(&solver.ngspice)
        .arg("-b")
        .arg(deck)
        .current_dir(directory)
        .env_clear()
        .envs(solver.environment.iter().map(|(key, value)| (key, value)))
        .env("HOME", directory)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let end = solver
        .deadline
        .map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let stdout = Drain::start(child.stdout.take());
    let stderr = Drain::start(child.stderr.take());
    let status = wait(&mut child, end)?.filter(|_| stdout.closed(end) && stderr.closed(end));
    Ok(Ran {
        status,
        stdout: stdout.written(),
        stderr: stderr.written(),
    })
}

/// Simulates `request` with the models in `model_root`, and writes its
/// session's directory where `files` says: each plot output's Arrow file,
/// its raw plot checked (`Header::plot`), a batch of its points at a time
/// (`convert`), and the protobuf of its digest and its text outputs, in a
/// directory of its own beside the session's, which it renames to the
/// session's once every one is written ([`Session`]): so that the session's
/// directory holds one run's whole outputs, or is left absent or as it was.
pub fn execute(
    request: &SessionRequest,
    model_root: &Path,
    solver: &Solver,
    files: &Files,
) -> Result<(), Error> {
    if request.outputs.is_empty() {
        return failed("a simulation must request at least one output");
    }
    let names: Vec<&str> = request
        .outputs
        .iter()
        .map(|output| output.name.as_str())
        .collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != names.len() || !names.iter().all(|name| basename(name)) {
        return failed("simulation output names must be unique basenames");
    }
    if let Some(output) = request
        .outputs
        .iter()
        .find(|output| output.text && !output.plot_prefix.is_empty())
    {
        return failed(format!(
            "{} is a text output, which has no plot prefix",
            output.name
        ));
    }
    let plots: Vec<&str> = request
        .outputs
        .iter()
        .filter(|output| !output.text)
        .map(|output| output.name.as_str())
        .collect();
    if let Some(name) = plots.iter().find(|name| plot_file(name).is_none()) {
        return failed(format!(
            "{name} is a plot, whose output's name ends with .raw"
        ));
    }
    let targets = files.of(&plots)?;
    let failure = |what: &str, cause: io::Error| Error::Io(format!("{what}: {cause}"));
    let scratch = Scratch::create("ledare-sim-")
        .map_err(|cause| failure("can't create a directory", cause))?;
    let directory = &scratch.0;
    let models = resolve(model_root).map_err(|cause| failure("can't resolve the models", cause))?;
    let deck = directory.join("deck.cir");
    let text_of = |path: &Path| path.to_string_lossy().into_owned();
    fs::write(
        &deck,
        request
            .deck
            .replace(MODELS, &text_of(&models))
            .replace(OUTPUT, WRITTEN_TO),
    )
    .map_err(|cause| failure("can't write the deck", cause))?;
    let spiceinit: String = request
        .spiceinit
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(directory.join(".spiceinit"), spiceinit)
        .map_err(|cause| failure("can't write .spiceinit", cause))?;
    let ran = run(solver, &deck, directory).map_err(|cause| failure("can't run ngspice", cause))?;
    let Some(status) = ran.status else {
        let mut written = ran.stdout;
        written.extend_from_slice(&ran.stderr);
        return Err(Error::Timeout(format!(
            "ngspice exceeded its {} second timeout:\n{}",
            solver.deadline.unwrap_or_default(),
            tail(&text(&written))
        )));
    };
    let written = text(&ran.stdout) + &text(&ran.stderr);
    let log = tail(&written);
    if !status.success() {
        return failed(format!("ngspice failed:\n{log}"));
    }
    if let Some(line) = reported_error(&written) {
        return failed(format!("ngspice reported an error: {line}\n{log}"));
    }
    let session = Session::create(files.directory())?;
    let result = outputs(request, directory, &targets, &log, &session)?;
    let protobuf = files.session.file_name().unwrap_or(OsStr::new(SESSION));
    fs::write(session.file(protobuf), result.encode_to_vec())
        .map_err(|cause| Error::Io(format!("can't write {}: {cause}", files.session.display())))?;
    session.publish()
}

/// The session's protobuf of `request`'s outputs in `directory`, where
/// ngspice wrote them, in the request's order: each text output's bytes,
/// where they are UTF-8, and each plot's Arrow file, of its target in
/// `targets`, written in the directory that `session` writes; or why the
/// session fails, `log` the end of what ngspice printed.
fn outputs(
    request: &SessionRequest,
    directory: &Path,
    targets: &HashMap<String, PathBuf>,
    log: &str,
    session: &Session,
) -> Result<SessionResult, Error> {
    let mut result = SessionResult {
        request_digest: digest(request),
        waveforms: Vec::new(),
    };
    for output in &request.outputs {
        let path = directory.join(&output.name);
        if !path.is_file() {
            return failed(format!("missing {}:\n{log}", output.name));
        }
        let io = |cause: io::Error| Error::Io(format!("{}: {cause}", output.name));
        if output.text {
            let data = fs::read(&path).map_err(io)?;
            if std::str::from_utf8(&data).is_err() {
                return failed(format!("{} is not UTF-8 text:\n{log}", output.name));
            }
            result.waveforms.push(Waveform {
                name: output.name.clone(),
                raw: data,
            });
            continue;
        }
        let target = &targets[&output.name];
        let written = session.file(target.file_name().unwrap_or_default());
        convert(&path, &output.plot_prefix, &written, target).map_err(|error| match error {
            PlotError::Failed(error) => Error::Failed(format!("{}: {error}\n{log}", output.name)),
            PlotError::Io(cause) => io(cause),
        })?;
    }
    Ok(result)
}

/// The kernel's command line:
///
///     kernel --request=<path> --output=<directory>/session.binpb
///         [--plot=<directory>/<name>.arrow ...] --model-root=<directory>
///         [--ngspice=<path> [--env=<name>=<value>] ...] [--timeout-s=<seconds>]
///
/// `--output` is the session's protobuf, and each `--plot` the Arrow file of
/// one of the request's plot outputs, beside it ([`Files`]). A solver action
/// gives these and the models alone, each path a file that its template
/// declares, and the kernel runs the ngspice of its runfiles with their
/// environment; an in-process caller (`kernel.execute`) gives its ngspice
/// and environment, and a deadline.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    pub request: PathBuf,
    pub files: Files,
    pub model_root: PathBuf,
    pub ngspice: Option<PathBuf>,
    pub environment: Vec<(OsString, OsString)>,
    pub deadline: Option<u64>,
}

/// The kernel's arguments of its command line, `given`, without the
/// program's name; or why they are wrong.
pub fn arguments(given: impl Iterator<Item = OsString>) -> Result<Arguments, String> {
    let mut found = Arguments::default();
    let (mut request, mut output, mut model_root) = (None, None, None);
    for argument in given {
        let argument = argument
            .into_string()
            .map_err(|argument| format!("{} is not UTF-8", argument.to_string_lossy()))?;
        let Some((flag, value)) = argument.split_once('=') else {
            return Err(format!("{argument} needs a value: {argument}=..."));
        };
        match flag {
            "--request" => request = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            "--plot" => found.files.plots.push(PathBuf::from(value)),
            "--model-root" => model_root = Some(PathBuf::from(value)),
            "--ngspice" => found.ngspice = Some(PathBuf::from(value)),
            "--env" => {
                let (name, value) = value
                    .split_once('=')
                    .ok_or_else(|| format!("--env needs <name>=<value>, not {value}"))?;
                found.environment.push((name.into(), value.into()));
            }
            "--timeout-s" => {
                found.deadline = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|&seconds| seconds > 0)
                        .ok_or_else(|| format!("--timeout-s needs whole seconds, not {value}"))?,
                );
            }
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    if !found.environment.is_empty() && found.ngspice.is_none() {
        return Err("--env is for the ngspice that --ngspice names".to_string());
    }
    let required = |value: Option<PathBuf>, flag: &str| value.ok_or(format!("{flag} is required"));
    found.request = required(request, "--request")?;
    found.files.session = required(output, "--output")?;
    found.model_root = required(model_root, "--model-root")?;
    Ok(found)
}
