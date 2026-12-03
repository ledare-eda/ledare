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
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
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

/// `data`'s lines, as Python's `bytes.splitlines` splits them: at `\n`,
/// `\r\n` and `\r`, with no empty line after a last separator.
fn byte_lines(data: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < data.len() {
        match data[at] {
            b'\n' => {
                lines.push(&data[start..at]);
                start = at + 1;
            }
            b'\r' => {
                lines.push(&data[start..at]);
                if data.get(at + 1) == Some(&b'\n') {
                    at += 1;
                }
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < data.len() {
        lines.push(&data[start..]);
    }
    lines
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

/// The longest line of a raw plot's header that the kernel reads, newline
/// aside: 64 KiB. ngspice writes a header's lines of the plot's title (the
/// deck's first line, a comment that names the bench), its date, its name,
/// its flags, its counts, its command (ngspice's version and the deck's
/// path, which a path's limit of 4 KiB bounds) and a line for each vector
/// (its index, its name and its kind), whose name the deck's `save` gives;
/// none of Ledare's comes near 1 KiB.
pub const HEADER_LINE_LIMIT: usize = 64 * 1024;

/// The most bytes of a raw plot's header that the kernel reads: 64 MiB. A
/// header is a few fixed lines and a line for each vector, so its size is in
/// proportion to the plot's vectors: the largest of Ledare's plots, the
/// prototype's of 810 vectors (proposals/arrow_waveforms.md), has a header
/// of about 30 KB, and 64 MiB holds a million vectors' lines of 64 bytes.
/// What the kernel holds of a file that passes it is at most about twice
/// it, as the header's buffer grows by doubling, whatever the file's size.
pub const HEADER_LIMIT: usize = 64 * 1024 * 1024;

/// A raw plot's header, the bytes before its first `Binary:\n`, read from
/// `input` a line at a time, which it leaves at the plot's first value; none
/// where the file has no `Binary:\n`, as ngspice's text plots haven't, or
/// none before a line longer than [`HEADER_LINE_LIMIT`] or a header longer
/// than [`HEADER_LIMIT`], which no binary plot of ngspice's has: so that
/// what it holds of a file that isn't a binary plot, a text plot of any
/// length or a line without end, is bounded, and it reads no further.
fn read_header(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut header = Vec::new();
    loop {
        // A line, of at most the limit and its newline: one that doesn't
        // end by then is longer than the limit.
        let read = input
            .by_ref()
            .take(HEADER_LINE_LIMIT as u64 + 1)
            .read_until(b'\n', &mut header)?;
        // A line without its newline is longer than the limit, or the
        // file's last: no `Binary:\n` follows either.
        if read == 0 || !header.ends_with(b"\n") || header.len() > HEADER_LIMIT {
            return Ok(None);
        }
        // `Binary:\n` ends at a newline, so its first occurrence is where
        // the header first ends with it after a line is read.
        if header.ends_with(BINARY) {
            header.truncate(header.len() - BINARY.len());
            return Ok(Some(header));
        }
    }
}

/// The plot that a binary raw plot's `header` describes, as the Python
/// kernel checked it, and its points, of a plot whose values are `payload`
/// bytes and whose name begins with `prefix` in lower case: its name, its
/// flags, and its vectors, each of a line of the header that begins with a
/// tab or a space, its name the line's second word in lower case and its
/// kind its third, as ngspice writes them ("\t0\tv(out)\tvoltage", the kind
/// maybe followed by "dims=1" or "grid=3"), as `raw_plot` reads them. A
/// later line's field replaces an earlier one's, as in a Python dict.
pub fn plot_header(header: &[u8], payload: u64, prefix: &str) -> Result<(Plot, usize), String> {
    let lines = byte_lines(header);
    let mut fields: HashMap<&[u8], &[u8]> = HashMap::new();
    for line in &lines {
        if let Some(colon) = line.iter().position(|&byte| byte == b':') {
            fields.insert(strip(&line[..colon]), strip(&line[colon + 1..]));
        }
    }
    let invalid = || "invalid raw plot header".to_string();
    let number = |key: &[u8]| fields.get(key).and_then(|value| python_int(value));
    let count = number(b"No. Variables").ok_or_else(invalid)?;
    let points = number(b"No. Points").ok_or_else(invalid)?;
    let name = fields
        .get(b"Plotname".as_slice())
        .filter(|value| value.is_ascii())
        .map(|value| String::from_utf8_lossy(value).into_owned())
        .ok_or_else(invalid)?;
    if !name.to_ascii_lowercase().starts_with(prefix) || count < 1 || points < 1 {
        return Err(format!(
            "expected {}, received {}",
            python_repr(prefix),
            python_repr(&name)
        ));
    }
    let flags = fields.get(b"Flags".as_slice()).copied().unwrap_or(b"");
    let complex = flags.windows(7).any(|window| window == b"complex");
    let width: u128 = if complex { 16 } else { 8 };
    let length = (count as u128)
        .checked_mul(points as u128)
        .and_then(|values| values.checked_mul(width));
    if length != Some(u128::from(payload)) {
        return Err("raw plot has an invalid binary payload length".to_string());
    }
    let variables: Vec<&[u8]> = lines
        .into_iter()
        .filter(|line| line.starts_with(b"\t") || line.starts_with(b" "))
        .collect();
    if variables.len() as i128 != count {
        return Err("raw plot has an invalid variable count".to_string());
    }
    let mut vectors = Vec::with_capacity(variables.len());
    for line in variables {
        let line = String::from_utf8_lossy(line);
        let words: Vec<&str> = line.split_whitespace().collect();
        let [_, name, rest @ ..] = words.as_slice() else {
            return Err("raw plot has an invalid variable line".to_string());
        };
        vectors.push(Vector {
            name: name.to_ascii_lowercase(),
            kind: rest.first().copied().unwrap_or("").to_string(),
        });
    }
    // The payload's length, which a file holds, bounds the points.
    let points = usize::try_from(points).map_err(|_| invalid())?;
    Ok((
        Plot {
            name,
            complex,
            vectors,
        },
        points,
    ))
}

/// Checks the binary raw plot at `path` (`plot_header`), whose name begins
/// with `prefix`, and writes its Arrow file at `staged`, which becomes
/// `target` ([`Staged`]), a batch of its points at a time
/// (`waveforms_write::write_points`), holding its header, the batch that it
/// reads and the batch that it writes. A plot that doesn't check fails the
/// session, in the Python kernel's words; what the file system fails to
/// give or take is the kernel's, in words that name `target`.
fn convert(path: &Path, prefix: &str, staged: &Path, target: &Path) -> Result<(), PlotError> {
    let file = File::open(path).map_err(PlotError::Io)?;
    let length = file.metadata().map_err(PlotError::Io)?.len();
    let mut input = BufReader::new(file);
    let header = read_header(&mut input)
        .map_err(PlotError::Io)?
        .ok_or_else(|| PlotError::Failed("ngspice did not write a binary raw plot".to_string()))?;
    let payload = length.saturating_sub(header.len() as u64 + BINARY.len() as u64);
    let (plot, points) = plot_header(&header, payload, prefix).map_err(PlotError::Failed)?;
    let output = File::create(staged).map_err(|cause| {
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

/// A session's files as the kernel writes them: each under a name of its
/// own beside its final one ([`Staged::stage`]), hidden and of this process,
/// and, once every one is written, renamed into place in the order staged,
/// the session's protobuf last ([`Staged::publish`]). Where the session
/// fails before then, dropping it removes the files that it staged and
/// nothing else, so that a session's files that an earlier run wrote in
/// the same directory stay as they were.
///
/// What a reader of a session's directory may assume: each file in it is
/// whole, of this run or of an earlier one; and a `session.binpb` there was
/// renamed into place after every plot of its run, so that each plot that
/// it names is there, whole. A run that fails leaves the directory as it
/// found it, but for plots that its renames replaced before one of them
/// failed (where the file system fails as it publishes), each a whole file
/// of the same request's plot.
struct Staged(Vec<(PathBuf, PathBuf)>);

impl Staged {
    /// The name, beside `target`, at which it writes `target` until it
    /// publishes it.
    fn stage(&mut self, target: &Path) -> PathBuf {
        let name = target
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let staged = target.with_file_name(format!(".{name}.{}.partial", std::process::id()));
        self.0.push((staged.clone(), target.to_path_buf()));
        staged
    }

    /// Renames each staged file into place, in the order staged; where a
    /// rename fails, the files that it hasn't renamed stay its own, which
    /// dropping it removes.
    fn publish(mut self) -> Result<(), Error> {
        while !self.0.is_empty() {
            let (staged, target) = self.0.remove(0);
            if let Err(cause) = fs::rename(&staged, &target) {
                let _ = fs::remove_file(&staged);
                return Err(Error::Io(format!(
                    "can't write {}: {cause}",
                    target.display()
                )));
            }
        }
        Ok(())
    }
}

impl Drop for Staged {
    /// Removes what it staged and didn't publish.
    fn drop(&mut self) {
        for (staged, _) in self.0.drain(..) {
            let _ = fs::remove_file(staged);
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
    /// The files of the request's plots, by their outputs' names, where
    /// `self.plots` are those of the request's plot outputs, `plots`, each
    /// once, every one in the session's directory, and no other.
    fn of(&self, plots: &[&str]) -> Result<HashMap<String, PathBuf>, Error> {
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
/// session's files where `files` says: each plot output's Arrow file, its
/// raw plot checked (`plot_header`), a batch of its points at a time
/// (`convert`), and then the protobuf of its digest and its text outputs,
/// each under a name of its own, and only when every one is written renames
/// them into place, the protobuf last ([`Staged`]): so that a session's
/// protobuf is there only where its plots are, and a session that fails
/// leaves what the directory held as it was.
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
    let mut staged = Staged(Vec::new());
    let result = outputs(request, directory, &targets, &log, &mut staged)?;
    fs::write(staged.stage(&files.session), result.encode_to_vec())
        .map_err(|cause| Error::Io(format!("can't write {}: {cause}", files.session.display())))?;
    staged.publish()
}

/// The session's protobuf of `request`'s outputs in `directory`, where
/// ngspice wrote them, in the request's order: each text output's bytes,
/// where they are UTF-8, and each plot's Arrow file written, staged, for
/// its target in `targets` (`staged`); or why the session fails, `log` the
/// end of what ngspice printed.
fn outputs(
    request: &SessionRequest,
    directory: &Path,
    targets: &HashMap<String, PathBuf>,
    log: &str,
    staged: &mut Staged,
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
        let at = staged.stage(target);
        convert(&path, &output.plot_prefix, &at, target).map_err(|error| match error {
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
