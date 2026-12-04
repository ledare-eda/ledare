// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The solver kernel: a session's instructions and models in, its
//! directory of results out (proposals/done/arrow_waveforms.md, "Results"). Every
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
//! ngspice printed an error (`reported_error`) or reported a transient
//! operating-point fallback on stderr (`transient_op_fallback`), even if
//! ngspice exited 0 and wrote its outputs.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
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

/// The line ngspice prints on stderr when `CKTop` falls back to its transient
/// operating-point solver (`OPtran`, `src/spicelib/analysis/optran.c`).
const TRANSIENT_OP_STARTED: &str = "Note: Transient op started";

/// Maximum number of node names listed per category in an operating-point
/// failure message before summarizing the rest as `(and N more)`.
const MAX_REPORTED_NODES: usize = 10;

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
    /// it wrote (`OSError`, as the Python kernel raised, which no cache keeps:
    /// neither session_cache, which Ledare's tests share, nor Bazel's).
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

/// What the kernel retains of a binary raw plot's header, read a byte at a
/// time ([`read_header`]): of each field that it uses, the last line's, as
/// a later line's field replaced an earlier one's in the Python's dict of
/// them, what it uses of it, the plot's name, whether its flags say
/// complex, and its two counts as numbers; and each variable's name and
/// kind, of the lines that begin with a tab or a space, as many as the
/// header declares and the file's length can hold. Of a variable's line it
/// keeps its name and its kind alone, and of any other line, the title,
/// the date, the command, a blank line or anything else, nothing, however
/// long the line.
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
    /// Past the first colon, of a field that the kernel uses.
    Used,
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

/// A count's value as Python's `int` reads the stripped bytes: an optional
/// sign, then decimal digits that single underscores may separate, read a
/// byte at a time; one beyond i128 saturates, as `python_int` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Count {
    /// Before its first byte, past leading whitespace.
    Lead,
    /// Past its sign, before its first digit.
    Signed(bool),
    /// In its digits: its sign, its magnitude, and whether its last byte
    /// was an underscore.
    Digits(bool, i128, bool),
    /// Past its digits, in the whitespace after them: its value.
    Trailing(i128),
    /// Not a count.
    Invalid,
}

impl Count {
    fn take(self, byte: u8) -> Count {
        match self {
            Count::Lead if space(byte) => Count::Lead,
            Count::Lead | Count::Signed(_) if byte.is_ascii_digit() => {
                let negative = self == Count::Signed(true);
                Count::Digits(negative, i128::from(byte - b'0'), false)
            }
            Count::Lead if byte == b'+' || byte == b'-' => Count::Signed(byte == b'-'),
            Count::Digits(negative, value, _) if byte.is_ascii_digit() => Count::Digits(
                negative,
                value
                    .saturating_mul(10)
                    .saturating_add(i128::from(byte - b'0')),
                false,
            ),
            Count::Digits(negative, value, false) if byte == b'_' => {
                Count::Digits(negative, value, true)
            }
            Count::Digits(negative, value, false) if space(byte) => {
                Count::Trailing(if negative { -value } else { value })
            }
            Count::Trailing(value) if space(byte) => Count::Trailing(value),
            _ => Count::Invalid,
        }
    }

    fn value(self) -> Option<i128> {
        match self {
            Count::Digits(negative, value, false) => Some(if negative { -value } else { value }),
            Count::Trailing(value) => Some(value),
            _ => None,
        }
    }
}

/// What the kernel reads of a field that it uses, past its colon.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    /// The plot's name, stripped: its bytes, and the whitespace since its
    /// last other byte, by runs of a byte, which is its own only where
    /// another byte follows.
    Name(Vec<u8>, Vec<(u8, u64)>),
    /// Whether the flags hold `complex`, of their last bytes.
    Flags([u8; 7], bool),
    /// A count, `No. Variables` (true) or `No. Points`.
    Count(bool, Count),
}

impl Value {
    /// What it reads of the value of `key`, one of [`KEYS`].
    fn of(key: &[u8]) -> Value {
        match key {
            NAME => Value::Name(Vec::new(), Vec::new()),
            FLAGS => Value::Flags([0; 7], false),
            _ => Value::Count(key == VARIABLES, Count::Lead),
        }
    }

    fn take(&mut self, byte: u8) {
        match self {
            Value::Name(bytes, gap) if space(byte) => {
                if !bytes.is_empty() {
                    match gap.last_mut() {
                        Some((last, run)) if *last == byte => *run += 1,
                        _ => gap.push((byte, 1)),
                    }
                }
            }
            Value::Name(bytes, gap) => {
                for (space, run) in gap.drain(..) {
                    bytes.extend(std::iter::repeat_n(space, run as usize));
                }
                bytes.push(byte);
            }
            Value::Flags(tail, found) => {
                tail.copy_within(1.., 0);
                tail[6] = byte;
                *found |= tail == b"complex";
            }
            Value::Count(_, count) => *count = count.take(byte),
        }
    }
}

/// The words of a line that lists a variable, as `String::from_utf8_lossy`
/// and `str::split_whitespace` split it, read a byte at a time, which keeps
/// of them the second, the variable's name, and the third, its kind, as
/// their bytes, and counts the others to the second.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Words {
    /// The bytes of a character not yet complete, and the range of its
    /// next byte.
    pending: Vec<u8>,
    next: (u8, u8),
    /// The bytes that it still needs.
    needs: usize,
    /// Whether it is in a word, and the words that it began, to four.
    within: bool,
    begun: u8,
    name: Vec<u8>,
    kind: Vec<u8>,
}

impl Words {
    fn take(&mut self, byte: u8) {
        if self.needs > 0 {
            if (self.next.0..=self.next.1).contains(&byte) {
                self.pending.push(byte);
                self.next = (0x80, 0xbf);
                self.needs -= 1;
                if self.needs == 0 {
                    let pending = std::mem::take(&mut self.pending);
                    let space = std::str::from_utf8(&pending)
                        .ok()
                        .and_then(|text| text.chars().next())
                        .is_some_and(char::is_whitespace);
                    self.character(&pending, space);
                }
                return;
            }
            // A sequence cut short is one replacement character, then the
            // byte is read anew.
            self.finish();
        }
        let (needs, next) = match byte {
            0x00..=0x7f => {
                self.character(&[byte], char::from(byte).is_whitespace());
                return;
            }
            0xc2..=0xdf => (1, (0x80, 0xbf)),
            0xe0 => (2, (0xa0, 0xbf)),
            0xed => (2, (0x80, 0x9f)),
            0xe1..=0xef => (2, (0x80, 0xbf)),
            0xf0 => (3, (0x90, 0xbf)),
            0xf4 => (3, (0x80, 0x8f)),
            0xf1..=0xf3 => (3, (0x80, 0xbf)),
            _ => {
                self.character(&[byte], false);
                return;
            }
        };
        self.pending.push(byte);
        self.needs = needs;
        self.next = next;
    }

    /// Ends a character cut short, a replacement character, not a space.
    fn finish(&mut self) {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            self.needs = 0;
            self.character(&pending, false);
        }
    }

    /// Takes a character of `bytes`, a space or not.
    fn character(&mut self, bytes: &[u8], space: bool) {
        if space {
            self.within = false;
            return;
        }
        if !self.within {
            self.within = true;
            self.begun = (self.begun + 1).min(4);
        }
        match self.begun {
            2 => self.name.extend_from_slice(bytes),
            3 => self.kind.extend_from_slice(bytes),
            _ => {}
        }
    }
}

/// A line of a header as it is read: what it keeps of it. Its last seven
/// bytes are held back until it is known whether they are `Binary:`, which
/// ends the header and is none of its lines', so that none of what it reads
/// of a line takes them.
struct Line {
    /// The bytes that it read.
    length: u64,
    /// Its last bytes, to seven, not yet read.
    held: Vec<u8>,
    /// Its first bytes, to seven, for `Values:`.
    start: Vec<u8>,
    /// Whether it lists a variable, its first byte a tab or a space.
    variable: bool,
    /// Its words, where it lists a variable whose vector is kept.
    words: Option<Words>,
    /// Where it is in the key of a field.
    key: Key,
    /// What it reads of the value of the field that the kernel uses.
    value: Option<Value>,
}

impl Line {
    fn new() -> Line {
        Line {
            length: 0,
            held: Vec::with_capacity(7),
            start: Vec::with_capacity(7),
            variable: false,
            words: None,
            key: Key::Lead,
            value: None,
        }
    }

    /// Takes `byte`, not a line's end, holding the line's last seven back;
    /// `keep` says whether, where the line lists a variable, its vector is
    /// kept.
    fn push(&mut self, byte: u8, keep: bool) {
        if self.held.len() == 7 {
            let first = self.held.remove(0);
            self.read(first, keep);
        }
        self.held.push(byte);
    }

    /// Reads the bytes that it held back: the line has ended.
    fn flush(&mut self, keep: bool) {
        for byte in std::mem::take(&mut self.held) {
            self.read(byte, keep);
        }
    }

    /// Whether the bytes that it holds back are `Binary:`.
    fn holds_binary(&self) -> bool {
        self.held == b"Binary:"
    }

    fn read(&mut self, byte: u8, keep: bool) {
        if self.length == 0 {
            self.variable = byte == b'\t' || byte == b' ';
            if self.variable && keep {
                self.words = Some(Words::default());
            }
        }
        self.length += 1;
        if self.start.len() < 7 {
            self.start.push(byte);
        }
        if let Some(words) = &mut self.words {
            words.take(byte);
        }
        self.key = match self.key {
            Key::Lead if space(byte) => Key::Lead,
            Key::Lead if byte == b':' => Key::Unused,
            Key::Lead => {
                let mut bytes = [0; KEY_MOST];
                bytes[0] = byte;
                Key::Name(bytes, 1, Gap::None)
            }
            Key::Name(bytes, length, _) if byte == b':' => {
                match KEYS.iter().find(|key| **key == &bytes[..length]) {
                    Some(key) => {
                        self.value = Some(Value::of(key));
                        Key::Used
                    }
                    None => Key::Unused,
                }
            }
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
            Key::Used => {
                if let Some(value) = &mut self.value {
                    value.take(byte);
                }
                Key::Used
            }
            Key::Unused => Key::Unused,
        };
    }

    /// Whether it is `Values:`, the line before a text plot's values.
    fn is_values(&self) -> bool {
        self.length == VALUES.len() as u64 && self.start == VALUES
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
            match line.words.take() {
                Some(mut words) => {
                    words.finish();
                    if words.begun < 2 {
                        self.unnamed = true;
                    } else {
                        self.vectors.push(Vector {
                            name: String::from_utf8_lossy(&words.name).to_ascii_lowercase(),
                            kind: String::from_utf8_lossy(&words.kind).into_owned(),
                        });
                    }
                }
                None => self.kept_all = false,
            }
        }
        match line.value.take() {
            Some(Value::Name(bytes, _)) => self.name = Some(bytes),
            Some(Value::Flags(_, found)) => self.complex = found,
            Some(Value::Count(true, count)) => self.variables = count.value(),
            Some(Value::Count(false, count)) => self.points = count.value(),
            None => {}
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
/// last separator, and retaining only what it uses of each ([`Header`]).
/// None where the file has no `Binary:\n`, as ngspice's text plots haven't,
/// which it knows of a plot written as text at its `Values:` line and of
/// any other file at its end, having retained nothing of what it read past.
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
            let keep = header.kept_all && header.listed < header.room(length);
            match byte {
                b'\n' if was_returned => {}
                // `Binary:\n` ends at a newline, so its first occurrence
                // ends the line in which it is first read; the line is what
                // came before it.
                b'\n' if line.holds_binary() => {
                    line.held.clear();
                    if line.length > 0 {
                        header.end(&mut line);
                    }
                    header.length = read + at as u64 + 1 - BINARY.len() as u64;
                    input.consume(at + 1);
                    return Ok(Some(header));
                }
                b'\n' | b'\r' => {
                    line.flush(keep);
                    if line.is_values() {
                        return Ok(None);
                    }
                    header.end(&mut line);
                    returned = byte == b'\r';
                }
                _ => line.push(byte, keep),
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
/// with `prefix`, and writes its Arrow file into the file that `output`
/// creates, the plot's of the session's directory as the kernel writes it
/// ([`Session::create_file`]), a batch of its points at a time
/// (`waveforms_write::write_points`), holding what it keeps of its header,
/// the batch that it reads and the batch that it writes. A plot that doesn't
/// check fails the session, in the Python kernel's words; what the file
/// system fails to give or take is the kernel's.
fn convert(
    path: &Path,
    prefix: &str,
    output: impl FnOnce() -> Result<File, Error>,
) -> Result<(), PlotError> {
    let file = File::open(path).map_err(PlotError::Io)?;
    let length = file.metadata().map_err(PlotError::Io)?.len();
    let mut input = BufReader::new(file);
    let header = read_header(&mut input, length)
        .map_err(PlotError::Io)?
        .ok_or_else(|| PlotError::Failed("ngspice did not write a binary raw plot".to_string()))?;
    let payload = length.saturating_sub(header.length + BINARY.len() as u64);
    let (plot, points) = header.plot(payload, prefix).map_err(PlotError::Failed)?;
    let output = output().map_err(PlotError::Kernel)?;
    write_points(&plot, points, input.take(payload), output)
        .map(drop)
        .map_err(|error| PlotError::Io(io::Error::other(error.0)))
}

/// Why a plot wasn't written: it doesn't check, the file system failed to
/// give or take it, or its file couldn't be made ([`Session::create_file`]).
enum PlotError {
    Failed(String),
    Io(io::Error),
    Kernel(Error),
}

/// A session's directory as the kernel writes it: a directory of its own
/// beside the session's, under a short name of this process's that holds
/// no output's name, `.<pid>-<n>.writing`, which it checks, by identity
/// once it has made it, isn't the session's directory
/// ([`Session::numbered`]), and which holds each of the
/// session's files under its final name, and which it renames to the
/// session's directory once every one is written ([`Session::publish`]), by
/// the one rename that is atomic: onto a directory that is absent or empty
/// ([`Session::destination`]), which it never replaces otherwise. Where the
/// session fails before then, dropping it removes that directory and
/// nothing else.
///
/// What a reader may assume: a session's directory is absent, empty, or
/// one run's whole outputs, its plots' Arrow files and its protobuf. A run
/// stopped before its rename leaves the directory that it wrote beside the
/// session's, which no solver's template declares: a solver action, whose
/// paths are mapped, runs in a sandbox, which Bazel discards; where path
/// mapping is off, it stays until the output tree is cleaned, as the
/// removal of stale results (ledare/spec/stale_results) spares it.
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

/// The numbers that the kernel tries for the directory that it writes a
/// session in, each its own name, before it gives up on finding one that
/// isn't taken and isn't the session's directory ([`Session::numbered`]).
const NAMES: u64 = 4;

/// Whether `target` resolves to the directory `written`, by identity, their
/// device and inode as the filesystem finds them, so that a filesystem that
/// takes two names for one, or any other alias, is found where the names'
/// bytes differ. An absent `target` is no directory.
fn one_directory(target: &Path, written: &Path) -> io::Result<bool> {
    let found = match fs::metadata(target) {
        Ok(found) => found,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(cause) => return Err(cause),
    };
    let made = fs::metadata(written)?;
    Ok((found.dev(), found.ino()) == (made.dev(), made.ino()))
}

impl Session {
    /// Whether `target` can be the session's directory: absent, or an empty
    /// directory, as Bazel makes the parent of an action's outputs; anything
    /// else, a directory with entries or a file, is the caller's mistake,
    /// refused before ngspice runs, and left as it is.
    fn destination(target: &Path) -> Result<(), Error> {
        let refused = |what: &str| {
            Err(Error::Usage(format!(
                "{} {what}, where the kernel writes a session's directory, which is absent or \
                 empty",
                target.display()
            )))
        };
        match fs::symlink_metadata(target) {
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(cause) => Err(Error::Io(format!("{}: {cause}", target.display()))),
            Ok(found) if found.is_dir() => {
                let mut entries = fs::read_dir(target)
                    .map_err(|cause| Error::Io(format!("{}: {cause}", target.display())))?;
                match entries.next() {
                    None => Ok(()),
                    Some(_) => refused("holds files"),
                }
            }
            Ok(_) => refused("isn't a directory"),
        }
    }

    /// The session whose directory is `target`, written beside it, in a
    /// directory of its own mode, numbered by this process's count.
    fn create(target: &Path) -> Result<Session, Error> {
        Session::numbered(
            target,
            || NAMED.fetch_add(1, Ordering::Relaxed),
            one_directory,
        )
    }

    /// The session whose directory is `target`, written beside it in a
    /// directory of its own mode, `.<pid>-<n>.writing`, `n` the first of the
    /// numbers that `next` gives whose directory, once made and before
    /// anything is written into it, isn't the one that `target` resolves to
    /// (`one`, [`one_directory`] but in a test): by identity, not by name,
    /// as a filesystem that folds case resolves `.<pid>-0.WRITING` to
    /// `.<pid>-0.writing`. A directory that is `target`'s is removed, as
    /// the empty directory that it is, failing as the machine's where it
    /// can't be, and the next number taken; a name equal to `target`'s own,
    /// byte for byte, is passed over before it is made; and so is a name
    /// that is taken, as by the directory of a stopped run of a process of
    /// the same number, which the removal of stale results spares, which it
    /// leaves as it is, as it never removes nor writes into a directory that
    /// it didn't make. So the directory that it writes is its own and never
    /// the session's, which then appears whole by the rename
    /// ([`Session::publish`]) whatever its name and its aliases; where none
    /// of [`NAMES`] numbers gives one, the session fails as the machine's
    /// (`Error::Io`, exit 4), in words that say why.
    fn numbered(
        target: &Path,
        mut next: impl FnMut() -> u64,
        one: impl Fn(&Path, &Path) -> io::Result<bool>,
    ) -> Result<Session, Error> {
        let process = std::process::id();
        let mut last = PathBuf::new();
        // The names found taken, whose directories it leaves as they are,
        // and the number of those that it made and found the session's.
        let mut taken: Vec<PathBuf> = Vec::new();
        let mut same = 0;
        for _ in 0..NAMES {
            let name = OsString::from(format!(".{process}-{}.writing", next()));
            last = target.with_file_name(&name);
            if target.file_name() == Some(name.as_os_str()) {
                continue;
            }
            match fs::DirBuilder::new().mode(0o755).create(&last) {
                Ok(()) => {}
                Err(cause) if cause.kind() == io::ErrorKind::AlreadyExists => {
                    taken.push(last.clone());
                    continue;
                }
                Err(cause) => {
                    return Err(Error::Io(format!(
                        "can't write {}: {cause}",
                        target.display()
                    )));
                }
            }
            // A directory that it doesn't take, empty, it removes as one,
            // where a removal of all that it holds would have to open it,
            // and fails where it can't.
            let removed = || {
                fs::remove_dir(&last).map_err(|cause| {
                    format!(
                        "can't remove {}, the directory that the kernel made to write the \
                         session in: {cause}",
                        last.display()
                    )
                })
            };
            match one(target, &last) {
                Ok(false) => {
                    return Ok(Session {
                        target: target.to_path_buf(),
                        written: last,
                        published: false,
                    });
                }
                Ok(true) => {
                    removed().map_err(Error::Io)?;
                    same += 1;
                }
                Err(cause) => {
                    let told = format!(
                        "can't tell {} from {}, the directory that the kernel writes the session \
                         in: {cause}",
                        target.display(),
                        last.display()
                    );
                    return Err(Error::Io(match removed() {
                        Ok(()) => told,
                        Err(left) => format!("{told}; and {left}"),
                    }));
                }
            }
        }
        let tried = taken
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        Err(Error::Io(if taken.is_empty() {
            format!(
                "{} and {}, the session's directory and the one that the kernel writes it in, are \
                 one directory on this filesystem, in each of its {NAMES} tries",
                target.display(),
                last.display()
            )
        } else if same == 0 {
            format!(
                "{}: every name that the kernel tried for the directory that it writes the session \
                 in was taken: {tried}",
                target.display()
            )
        } else {
            format!(
                "{}: no name that the kernel tried for the directory that it writes the session in \
                 was free: {tried} were taken, and the others were the session's directory on this \
                 filesystem",
                target.display()
            )
        }))
    }

    /// The path at which it writes the file `name` of the session.
    fn file(&self, name: &OsStr) -> PathBuf {
        self.written.join(name)
    }

    /// The file `name` of the session, created, where no entry of the
    /// directory that it writes holds the name: exclusively, so that no file
    /// of the session is written over another. The directory is new and its
    /// own, so a name found taken is one that the filesystem takes for
    /// another of the session's, as one that ignores case takes `Å` and `å`;
    /// then the session fails as the machine's (`Error::Io`, exit 4), as
    /// whether two names are one is the filesystem's, where the kernel runs,
    /// and not the request's, which a run elsewhere writes, so that no cache
    /// keeps it as the session's failure.
    fn create_file(&self, name: &OsStr) -> Result<File, Error> {
        let path = self.file(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => Ok(file),
            Err(cause) if cause.kind() == io::ErrorKind::AlreadyExists => {
                let other = self.taken(&path).unwrap_or_else(|| name.to_os_string());
                Err(Error::Io(format!(
                    "{} and {}, two of the session's files, are one file on this filesystem",
                    self.target.join(other).display(),
                    self.target.join(name).display()
                )))
            }
            Err(cause) => Err(Error::Io(format!(
                "can't write {}: {cause}",
                self.target.join(name).display()
            ))),
        }
    }

    /// The name of the entry of the directory that it writes that is the
    /// file at `path`, as the filesystem found it.
    fn taken(&self, path: &Path) -> Option<OsString> {
        let found = fs::metadata(path).ok()?;
        fs::read_dir(&self.written)
            .ok()?
            .filter_map(Result::ok)
            .find(|entry| {
                entry
                    .metadata()
                    .is_ok_and(|other| (other.dev(), other.ino()) == (found.dev(), found.ino()))
            })
            .map(|entry| entry.file_name())
    }

    /// Renames the directory that it wrote to the session's, which is
    /// absent or an empty directory, which the rename replaces at once.
    /// Where it isn't by now, what holds it is left as it is.
    fn publish(mut self) -> Result<(), Error> {
        fs::rename(&self.written, &self.target).map_err(|cause| {
            Error::Io(format!("can't write {}: {cause}", self.target.display()))
        })?;
        self.published = true;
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
    /// The session's directory, its protobuf's path as given less its last
    /// separator and [`SESSION`], which the kernel replaces with the one
    /// that it writes ([`Session`]); empty where the protobuf's path isn't
    /// so (`of` refuses it).
    fn directory(&self) -> &Path {
        let given = self.session.as_os_str().as_bytes();
        let directory = given
            .strip_suffix(SESSION.as_bytes())
            .and_then(|rest| rest.strip_suffix(b"/"))
            .unwrap_or_default();
        Path::new(OsStr::from_bytes(directory))
    }

    /// The files of the request's plots, by their outputs' names, where the
    /// paths given are exactly, byte for byte, those that the kernel derives:
    /// the protobuf's, a session's directory's path, one separator and
    /// [`SESSION`]; and the plots', that directory's path, one separator and
    /// each plot output's name with `.raw` replaced by `.arrow`, each once,
    /// and no other. The directory's path is spelled once: not empty, of
    /// names, none `.` or `..`, separated by one separator, a leading one
    /// aside. So that what the kernel writes is at the very paths given; and,
    /// for a message where the plots' names would be one file where case is
    /// ignored, no two of the session's files' names, the protobuf's among
    /// them, are equal ignoring ASCII case. (What holds whatever names a
    /// filesystem takes for one is that each file is created exclusively,
    /// [`Session::create_file`].)
    fn of(&self, plots: &[&str]) -> Result<HashMap<String, PathBuf>, Error> {
        let directory = self.directory().as_os_str().as_bytes();
        let spelled = {
            let names = directory.strip_prefix(b"/").unwrap_or(directory);
            !names.is_empty()
                && names
                    .split(|&byte| byte == b'/')
                    .all(|name| !name.is_empty() && name != b"." && name != b"..")
        };
        if !spelled {
            return Err(Error::Usage(format!(
                "--output={} isn't a session's directory's path, of names, then /{SESSION}",
                self.session.display()
            )));
        }
        // Each plot's path that the kernel derives, by its output's name.
        let mut derived: BTreeMap<Vec<u8>, String> = BTreeMap::new();
        for name in plots {
            if let Some(file) = plot_file(name) {
                let mut path = directory.to_vec();
                path.push(b'/');
                path.extend_from_slice(file.as_bytes());
                derived.insert(path, name.to_string());
            }
        }
        let listed = |paths: &mut dyn Iterator<Item = &Vec<u8>>| {
            paths
                .map(|path| String::from_utf8_lossy(path).into_owned())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut given: HashMap<String, PathBuf> = HashMap::new();
        for path in &self.plots {
            let bytes = path.as_os_str().as_bytes();
            let Some(name) = derived.get(bytes) else {
                return Err(Error::Usage(format!(
                    "--plot={} isn't the path of one of the request's plots' files, [{}]",
                    path.display(),
                    listed(&mut derived.keys())
                )));
            };
            if given.insert(name.clone(), path.clone()).is_some() {
                return Err(Error::Usage(format!(
                    "--plot={} is given twice",
                    path.display()
                )));
            }
        }
        if given.len() != derived.len() {
            let file = |name: &str| plot_file(name).unwrap_or_default();
            let mut found: Vec<String> = given.keys().map(|name| file(name)).collect();
            found.sort();
            let wanted: Vec<String> = derived.values().map(|name| file(name)).collect();
            return Err(Error::Usage(format!(
                "the plots' files given, [{}], aren't the request's, [{}]",
                found.join(", "),
                wanted.join(", ")
            )));
        }
        // The files' names ignoring ASCII case, the protobuf's among them.
        let mut folded: HashMap<String, PathBuf> =
            HashMap::from([(SESSION.to_ascii_lowercase(), self.session.clone())]);
        for path in derived
            .keys()
            .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if let Some(other) = folded.insert(name.to_ascii_lowercase(), path.clone()) {
                return Err(Error::Usage(format!(
                    "{} and {} are one file where case is ignored",
                    other.display(),
                    path.display()
                )));
            }
        }
        Ok(given)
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

/// Whether `stderr` shows that ngspice fell back to its transient
/// operating-point solver (`OPtran`, `src/spicelib/analysis/optran.c`).
/// Matched on `stderr` alone so a deck echoing the line to `stdout` cannot
/// fail a sound session.
pub fn transient_op_fallback(stderr: &str) -> bool {
    stderr
        .lines()
        .any(|line| line.trim() == TRANSIENT_OP_STARTED)
}

/// Whether a reported error line is an ngspice operating-point failure
/// (`cktop.c`, `dctran.c`, `noisean.c`).
fn is_operating_point_error(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed == "Error: The operating point could not be simulated successfully."
        || trimmed.starts_with("Error: Finding the operating point for transient simulation failed")
        || trimmed.starts_with("Error: NOISE operating point failed")
        || trimmed
            .starts_with("Error: AC operating point with variable 'Hertz' for noise sim failed")
        || trimmed.starts_with("Error: Transient op failed")
}

/// Whether `stdout` carries ngspice's operating-point failure banner
/// (`dcop.c`, `dctrcurv.c`, `acan.c`, `span.c`), used when ngspice exits
/// non-zero without a matching `Error:` line.
fn has_operating_point_failure_marker(stdout: &str) -> bool {
    stdout.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "DC solution failed -" || trimmed == "AC operating point failed -"
    })
}

/// Nodes named by ngspice when an operating point fails to converge or hits a
/// singular matrix, read from the full logs so nodes are not lost past
/// [`tail`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OperatingPointNodes {
    /// Whether ngspice printed a `Direct Solve Node Voltages` table
    /// (`CKTncDumpDirect` in `src/spicelib/analysis/cktop.c`). When true,
    /// [`Self::summary`] reports `direct_non_converged` and never presents
    /// `last_attempt_non_converged` as the cause.
    pub has_direct_table: bool,
    /// Nodes flagged with ` *` in ngspice's `Direct Solve Node Voltages` table,
    /// deduplicated in first-seen order.
    pub direct_non_converged: Vec<String>,
    /// Nodes flagged with ` *` in ngspice's `Last Node Voltages` table
    /// (`CKTncDump` in `src/spicelib/analysis/cktncdump.c`), deduplicated in
    /// first-seen order.
    pub last_attempt_non_converged: Vec<String>,
    /// Nodes named in `Warning: singular matrix:  check node(s) ...` on
    /// `stderr` (`src/maths/ni/niiter.c`, `niaciter.c`), deduplicated in
    /// first-seen order.
    pub singular_warnings: Vec<String>,
}

impl OperatingPointNodes {
    /// Formats a bounded, newline-prefixed summary of operating-point node
    /// diagnostics, or an empty string if none were reported.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        if self.has_direct_table {
            if !self.direct_non_converged.is_empty() {
                out.push('\n');
                out.push_str(&format_node_list(
                    "direct-solve non-converged nodes",
                    &self.direct_non_converged,
                ));
            }
        } else if !self.last_attempt_non_converged.is_empty() {
            out.push('\n');
            out.push_str(&format_node_list(
                "last-attempt non-converged nodes",
                &self.last_attempt_non_converged,
            ));
        }
        if !self.singular_warnings.is_empty() {
            out.push('\n');
            out.push_str(&format_node_list(
                "singular matrix warnings printed during session",
                &self.singular_warnings,
            ));
        }
        out
    }
}

fn format_node_list(label: &str, nodes: &[String]) -> String {
    let shown = nodes.len().min(MAX_REPORTED_NODES);
    let listed = nodes[..shown].join(", ");
    let more = nodes.len() - shown;
    if more > 0 {
        format!("{label}: {listed} (and {more} more)")
    } else {
        format!("{label}: {listed}")
    }
}

fn singular_matrix_nodes(line: &str) -> Option<(&str, Option<&str>)> {
    let rest = line
        .trim_start()
        .strip_prefix("Warning: singular matrix:")?
        .trim_start();
    if let Some(node) = rest.strip_prefix("check node ") {
        let name = node.trim();
        if !name.is_empty() && !name.contains(char::is_whitespace) {
            return Some((name, None));
        }
    } else if let Some(pair) = rest.strip_prefix("check nodes ") {
        let (first, second) = pair.split_once(" and ")?;
        let first = first.trim();
        let second = second.trim();
        if !first.is_empty()
            && !second.is_empty()
            && !first.contains(char::is_whitespace)
            && !second.contains(char::is_whitespace)
        {
            return Some((first, Some(second)));
        }
    }
    None
}

/// Extracts direct-solve and last-attempt non-converged nodes from `stdout`
/// (`Direct Solve Node Voltages` and `Last Node Voltages` lines ending in
/// ` *`) and singular-matrix warnings from `stderr`
/// (`Warning: singular matrix:  check node(s) ...`).
pub fn operating_point_nodes(stdout: &str, stderr: &str) -> OperatingPointNodes {
    #[derive(Clone, Copy)]
    enum TableKind {
        Direct,
        LastAttempt,
    }
    enum TableState {
        Idle,
        Header(TableKind, usize),
        Rows(TableKind),
    }

    let table_heading = |line: &str| match line.trim() {
        "Direct Solve Node Voltages" => Some(TableKind::Direct),
        "Last Node Voltages" => Some(TableKind::LastAttempt),
        _ => None,
    };

    let mut has_direct_table = false;
    let mut direct_non_converged = Vec::new();
    let mut seen_direct = HashSet::new();
    let mut last_attempt_non_converged = Vec::new();
    let mut seen_last_attempt = HashSet::new();
    let mut singular_warnings = Vec::new();
    let mut seen_singular = HashSet::new();
    let mut state = TableState::Idle;

    let push_unique = |list: &mut Vec<String>, seen: &mut HashSet<String>, node: &str| {
        if !node.is_empty() && seen.insert(node.to_string()) {
            list.push(node.to_string());
        }
    };

    for line in stdout.lines() {
        match state {
            TableState::Idle => {
                if let Some(kind) = table_heading(line) {
                    state = TableState::Header(kind, 0);
                }
            }
            TableState::Header(kind, seen_lines) => {
                if let Some(next_kind) = table_heading(line) {
                    state = TableState::Header(next_kind, 0);
                    continue;
                }
                let mut cols = line.split_whitespace();
                if matches!(
                    (cols.next(), cols.next(), cols.next(), cols.next()),
                    (
                        Some("----"),
                        Some("------------"),
                        Some("-------------"),
                        None
                    )
                ) {
                    if matches!(kind, TableKind::Direct) {
                        has_direct_table = true;
                    }
                    state = TableState::Rows(kind);
                } else if seen_lines >= 5 {
                    state = TableState::Idle;
                } else {
                    state = TableState::Header(kind, seen_lines + 1);
                }
            }
            TableState::Rows(kind) => {
                if line.trim().is_empty() {
                    state = TableState::Idle;
                    continue;
                }
                if let Some(prefix) = line.strip_suffix(" *") {
                    let mut cols = prefix.split_whitespace();
                    if let (Some(node), Some(_last), Some(_prev), None) =
                        (cols.next(), cols.next(), cols.next(), cols.next())
                    {
                        match kind {
                            TableKind::Direct => {
                                push_unique(&mut direct_non_converged, &mut seen_direct, node);
                            }
                            TableKind::LastAttempt => {
                                push_unique(
                                    &mut last_attempt_non_converged,
                                    &mut seen_last_attempt,
                                    node,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    for line in stderr.lines() {
        if let Some((first, second)) = singular_matrix_nodes(line) {
            push_unique(&mut singular_warnings, &mut seen_singular, first);
            if let Some(node) = second {
                push_unique(&mut singular_warnings, &mut seen_singular, node);
            }
        }
    }

    OperatingPointNodes {
        has_direct_table,
        direct_non_converged,
        last_attempt_non_converged,
        singular_warnings,
    }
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
    Session::destination(files.directory())?;
    let scratch = Scratch::create("ledare-sim-")
        .map_err(|cause| Error::Io(format!("can't create a directory: {cause}")))?;
    let simulated = simulated(request, model_root, solver, &targets, &scratch.0, files);
    // The kernel's last act before it succeeds is to check what it
    // published (`opened`): every cleanup that it does comes first, and
    // nothing that touches the filesystem after, so that the check sees what
    // its caller will find. The directory that it wrote the session in is
    // gone by now, renamed or removed (`Session`), and this removes the one
    // where ngspice ran, which a session's directory given within it goes
    // with.
    drop(scratch);
    simulated?;
    opened(files, |path| File::open(path))
}

/// Runs ngspice on `request`'s deck with the models in `model_root` in
/// `directory`, the kernel's own, and publishes the session's directory
/// where `files` says, its plots' files at `targets` ([`Session`]); or why
/// the session fails.
fn simulated(
    request: &SessionRequest,
    model_root: &Path,
    solver: &Solver,
    targets: &HashMap<String, PathBuf>,
    directory: &Path,
    files: &Files,
) -> Result<(), Error> {
    let failure = |what: &str, cause: io::Error| Error::Io(format!("{what}: {cause}"));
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
    let stdout_text = text(&ran.stdout);
    let stderr_text = text(&ran.stderr);
    let written = format!("{stdout_text}{stderr_text}");
    let log = tail(&written);
    if !status.success() {
        let nodes = if reported_error(&written).is_some_and(is_operating_point_error)
            || has_operating_point_failure_marker(&stdout_text)
        {
            operating_point_nodes(&stdout_text, &stderr_text).summary()
        } else {
            String::new()
        };
        return failed(format!("ngspice failed:{nodes}\n{log}"));
    }
    if let Some(line) = reported_error(&written) {
        let nodes =
            if is_operating_point_error(line) || has_operating_point_failure_marker(&stdout_text) {
                operating_point_nodes(&stdout_text, &stderr_text).summary()
            } else {
                String::new()
            };
        return failed(format!("ngspice reported an error: {line}{nodes}\n{log}"));
    }
    if transient_op_fallback(&stderr_text) {
        let nodes = operating_point_nodes(&stdout_text, &stderr_text).summary();
        return failed(format!(
            "operating point was reached by ngspice's transient fallback, which is not a DC solution:{nodes}\n{log}"
        ));
    }
    let session = Session::create(files.directory())?;
    let result = outputs(request, directory, targets, &log, &session)?;
    published(session, &result)
}

/// Writes `result`, the session's protobuf, into the directory that
/// `session` writes, created as each of its files is
/// ([`Session::create_file`]), and publishes the session.
fn published(session: Session, result: &SessionResult) -> Result<(), Error> {
    let name = OsStr::new(SESSION);
    session
        .create_file(name)?
        .write_all(&result.encode_to_vec())
        .map_err(|cause| {
            Error::Io(format!(
                "can't write {}: {cause}",
                session.target.join(name).display()
            ))
        })?;
    session.publish()
}

/// Checks what the kernel promises of a session that it completes, as its
/// last act before it succeeds, after all of its cleanup ([`execute`]):
/// that each file that it was asked for, `files`, the protobuf and every
/// plot, opens (`open`, `File::open` but in a test) at exactly the path
/// that it was given. One that doesn't fails the session as the machine's
/// (`Error::Io`, exit 4), in words that name the path and the error.
fn opened(files: &Files, open: impl Fn(&Path) -> io::Result<File>) -> Result<(), Error> {
    // Where a file doesn't open, the kernel removes nothing of what it
    // published: where the session's directory still exists it is whole,
    // and it may already be gone, where it was given within a directory
    // that the kernel's cleanup removed. Removing it could fail as the open
    // did, the path being the one that failed (as one too long for the
    // filesystem to open, though the rename beside it took a shorter one),
    // and a caller that the failure tells reads none of it, as Bazel keeps
    // no output of a failed action and an in-process caller gives each
    // execution a fresh directory.
    for path in std::iter::once(&files.session).chain(&files.plots) {
        open(path).map_err(|cause| {
            Error::Io(format!(
                "can't open {}, where the kernel published it: {cause}",
                path.display()
            ))
        })?;
    }
    Ok(())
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
        let name = target.file_name().unwrap_or_default();
        convert(&path, &output.plot_prefix, || session.create_file(name)).map_err(|error| {
            match error {
                PlotError::Failed(error) => {
                    Error::Failed(format!("{}: {error}\n{log}", output.name))
                }
                PlotError::Io(cause) => io(cause),
                PlotError::Kernel(error) => error,
            }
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
/// `--output` is the session's protobuf: byte for byte, the path of the
/// session's directory, then one `/`, then `session.binpb`. The directory's
/// path is spelled once: not empty, of names, none `.` or `..`, each after
/// one `/` but the first, which a leading `/` may come before; the
/// directory is absent or empty. Each `--plot` is the Arrow file of one of
/// the request's plot outputs: byte for byte, the directory's path, then
/// one `/`, then the output's name with `.raw` replaced by `.arrow`; each
/// once, every such path given, and no other; and no two of the session's
/// files' names, the protobuf's among them, equal ignoring ASCII case
/// ([`Files`]). Each flag but `--plot` and `--env` is given at most once,
/// and each name that `--env` gives once. A command line otherwise is
/// wrong, refused before ngspice runs (exit 2). The kernel creates each
/// file of the session exclusively, so that where a filesystem takes two of
/// its names for one, the session fails as the machine's (exit 4),
/// publishing nothing ([`Session::create_file`]).
///
/// The command line is an interface of the kernel's two callers, the
/// solver's action and `kernel.execute`. What the kernel promises of any
/// command line is what it checks itself before it exits 0: the session's
/// directory appears whole, by one rename of the directory that it wrote,
/// which it checked, by identity, not to be the session's directory
/// ([`Session::numbered`]); and, published, each file that it was asked
/// for opens at exactly the path that it was given, which it checks as its
/// last act, after all of its cleanup, where one that doesn't fails it as
/// the machine's (exit 4) ([`opened`]). Then the kernel removes nothing of
/// what it published: where the session's directory still exists it is
/// whole, and it may already be gone, where it was given within a
/// directory that the kernel's cleanup removes. A solver action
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
    // Each flag but `--plot` and `--env` is taken once, and each name that
    // `--env` gives once, so that no value given is dropped for another.
    fn once<T>(slot: &mut Option<T>, value: T, flag: &str) -> Result<(), String> {
        match slot.replace(value) {
            Some(_) => Err(format!("{flag} is given more than once")),
            None => Ok(()),
        }
    }
    for argument in given {
        let argument = argument
            .into_string()
            .map_err(|argument| format!("{} is not UTF-8", argument.to_string_lossy()))?;
        let Some((flag, value)) = argument.split_once('=') else {
            return Err(format!("{argument} needs a value: {argument}=..."));
        };
        match flag {
            "--request" => once(&mut request, PathBuf::from(value), flag)?,
            "--output" => once(&mut output, PathBuf::from(value), flag)?,
            "--plot" => found.files.plots.push(PathBuf::from(value)),
            "--model-root" => once(&mut model_root, PathBuf::from(value), flag)?,
            "--ngspice" => once(&mut found.ngspice, PathBuf::from(value), flag)?,
            "--env" => {
                let (name, value) = value
                    .split_once('=')
                    .ok_or_else(|| format!("--env needs <name>=<value>, not {value}"))?;
                if found.environment.iter().any(|(other, _)| other == name) {
                    return Err(format!("--env gives {name} more than once"));
                }
                found.environment.push((name.into(), value.into()));
            }
            "--timeout-s" => {
                let seconds = value
                    .parse()
                    .ok()
                    .filter(|&seconds| seconds > 0)
                    .ok_or_else(|| format!("--timeout-s needs whole seconds, not {value}"))?;
                once(&mut found.deadline, seconds, flag)?;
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
