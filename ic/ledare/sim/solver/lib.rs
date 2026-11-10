//! The solver kernel: a session's instructions and models in, its raw plots
//! out. Every solver action runs it alone (ic/ledare/spec/simulation.bzl),
//! so its binary and its runfiles are in every solver action's key, and a
//! change to a byte of it reruns every simulation of every block
//! (//ic/ledare/sim:kernel_closure_test pins its closure). Keep it
//! independent of circuits, benches, specs and waveform analysis.
//!
//! It writes the bytes that the Python kernel that it replaced wrote, to the
//! bit (kernel_test.py), and fails where it failed, with its messages: a
//! result's encoding is prost's, which is protobuf's deterministic one for
//! these messages (no maps, no packed fields, each message's fields
//! declared in the order of their numbers), and the parts of a raw plot's
//! header that the Python read with Python's semantics (`int`, `repr`,
//! `splitlines`) are read with them here.
//!
//! Beside them, which the Python had none of: it returns a text output as
//! it is, where it is UTF-8 (`Output.text`); and it fails a session whose
//! ngspice printed an error, though it exited 0 and wrote its outputs
//! (`reported_error`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Read};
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

#[cfg(test)]
mod tests;

/// The placeholder for the models' directory in a deck (`kernel.MODELS` in
/// ic/ledare/sim/kernel.py).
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
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Failed(message) | Error::Timeout(message) | Error::Io(message) => {
                f.write_str(message)
            }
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

/// Validates one binary plot and removes its volatile headers (its date and
/// command line), so that its bytes are the same wherever and whenever it
/// was simulated.
pub fn normalize_raw(data: &[u8], prefix: &str) -> Result<Vec<u8>, String> {
    const BINARY: &[u8] = b"Binary:\n";
    let at = data
        .windows(BINARY.len())
        .position(|window| window == BINARY)
        .ok_or("ngspice did not write a binary raw plot")?;
    let (header, payload) = (&data[..at], &data[at + BINARY.len()..]);
    let lines = byte_lines(header);
    // A later line's field replaces an earlier one's, as in a Python dict.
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
    if length != Some(payload.len() as u128) {
        return Err("raw plot has an invalid binary payload length".to_string());
    }
    let variables = lines
        .iter()
        .filter(|line| line.starts_with(b"\t") || line.starts_with(b" "))
        .count();
    if variables as i128 != count {
        return Err("raw plot has an invalid variable count".to_string());
    }
    let stable: Vec<&[u8]> = lines
        .into_iter()
        .filter(|line| !line.starts_with(b"Date:") && !line.starts_with(b"Command:"))
        .collect();
    let mut normalized = stable.join(&b"\n"[..]);
    normalized.extend_from_slice(b"\nBinary:\n");
    normalized.extend_from_slice(payload);
    Ok(normalized)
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
    /// The ngspice to run: //tools/ngspice's launcher.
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
            // //tools/ngspice's launcher execs it.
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

/// Simulates `request` with the models in `model_root`, and returns its
/// outputs, each validated and normalized (`normalize_raw`).
pub fn execute(
    request: &SessionRequest,
    model_root: &Path,
    solver: &Solver,
) -> Result<SessionResult, Error> {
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
    let mut result = SessionResult {
        request_digest: digest(request),
        waveforms: Vec::new(),
    };
    for output in &request.outputs {
        let path = directory.join(&output.name);
        if !path.is_file() {
            return failed(format!("missing {}:\n{log}", output.name));
        }
        let data = fs::read(&path).map_err(|cause| failure(&output.name, cause))?;
        let raw = if output.text {
            if std::str::from_utf8(&data).is_err() {
                return failed(format!("{} is not UTF-8 text:\n{log}", output.name));
            }
            data
        } else {
            normalize_raw(&data, &output.plot_prefix)
                .map_err(|error| Error::Failed(format!("{}: {error}\n{log}", output.name)))?
        };
        result.waveforms.push(Waveform {
            name: output.name.clone(),
            raw,
        });
    }
    Ok(result)
}

/// The kernel's command line:
///
///     kernel --request=<path> --output=<path> --model-root=<directory>
///         [--ngspice=<path> [--env=<name>=<value>] ...] [--timeout-s=<seconds>]
///
/// A solver action gives the first three alone, and the kernel runs the
/// ngspice of its runfiles with their environment; an in-process caller
/// (`kernel.execute`) gives its ngspice and environment, and a deadline.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    pub request: PathBuf,
    pub output: PathBuf,
    pub model_root: PathBuf,
    pub ngspice: Option<PathBuf>,
    pub environment: Vec<(OsString, OsString)>,
    pub deadline: Option<u64>,
}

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
    found.output = required(output, "--output")?;
    found.model_root = required(model_root, "--model-root")?;
    Ok(found)
}
