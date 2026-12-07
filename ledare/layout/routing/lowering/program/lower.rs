// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering as a program (proposals/done/lowering_in_rust.md, "The
//! program"; docs/internal/lowering.md, "Lowering a request"): it reads a request
//! (lowering.proto's `LoweringRequest`), lowers it, and writes its result
//! (`Result`):
//!
//!     bazel run //ledare/layout/routing/lowering/program:lower -- \
//!         [--trace=<dir>] [--work-limit=<units>] [--conflict-limit=<n>] \
//!         [--budget=<units>] [--workers=<n>] <request> <result>
//!
//! Each is a binary protobuf file, its path relative to where `bazel run`
//! was invoked, or `-` for stdin or stdout. It is the lowering's interface
//! for every caller, `Layout`'s own process among them, which runs it as a
//! process of its own on each request, the request on stdin and the result
//! on stdout (routing/lowered.py). With `--trace`, each request of the
//! lowering writes its trace (trace.proto) to `<dir>/<n>.<entry>.binpb`,
//! numbered in the order in which they began, its header first and each
//! event appended as it happens (`traces::Events`), so that a trace cut
//! short decodes as its events so far.
//!
//! Its solves are held to the limits (`metric::Limits`;
//! decisions/routing.md, "Budget the metric solve's work in
//! CP-SAT's deterministic time and its conflicts, ..."): the deterministic
//! time, in CP-SAT's units, that one solve may take (`--work-limit`), the
//! conflicts that one solve may take (`--conflict-limit`), the
//! deterministic time that a metric's solves may take in all (`--budget`),
//! and the CP-SAT workers for branching solves (`--workers`), each a
//! build's where the flag is left out. They are flags, never a field
//! of the request, so that no build raises them: the caller's side gives
//! them only as the drawing program's own flags, which a tool or a test
//! gives it and no build's line does. Every result
//! names the limits that it was solved at (`Result.limits`), so that a
//! tool's is never taken for a build's. A limit below a build's is a
//! limit as well, a quicker answer that proves less.
//!
//! It reads the request, refuses a malformed one in the words of the
//! messages' conversion, begins the request's trace, lowers it (the crate
//! `passes`), and writes its result, a drawing, a decision, a room, none,
//! or the failure that it meets on the way, with the limits.
//!
//! Its exit status is numbered as the solver's kernel numbers its own:
//!
//! - 0: the result is written, a failure among them;
//! - 1: the request is malformed: its bytes don't decode, its kind is
//!   unset, or its conversion refuses it, naming the field, which stderr
//!   says;
//! - 2: the command line is wrong, as a limit that isn't a positive, finite
//!   double, or a conflict limit that isn't a whole number from 1 to
//!   2^63 - 1;
//! - 3: a bug, a panic, whose message stderr gives, and no result is
//!   written, as where the result holds what no message may;
//! - 4: its own I/O failed: it couldn't read the request, or write the
//!   result or a trace.
//!
//! It writes a result whole or not at all: to a file beside the result's,
//! which replaces it once closed, so that a write that fails leaves what
//! was there. It ignores SIGXFSZ, so that a write past the file-size limit
//! fails, and it exits 4, rather than the signal ending it. Options are
//! parsed with `lexopt` strictly as `--flag=value` (with `--` ending option
//! parsing before paths beginning with `-`, and `-h`/`--help` printing help
//! and exiting 0); its paths (`<request>`, `<result>`, `--trace`) are the
//! command line's bytes, as the system gives them, which needn't be UTF-8.

use std::ffi::{OsStr, OsString, c_int};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use buffa::Message;
use lexopt::Arg;
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request as Kind;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::result::Result as Given;
use metric::Limits;
use passes::Lowered;
use trace_rust_proto::ledare::routing::{Event, Trace};
use traces::Events;

/// The exit statuses (the module's documentation).
const MALFORMED: u8 = 1;
const USAGE: u8 = 2;
const BUG: u8 = 3;
const IO: u8 = 4;

const USAGE_LINES: &str = "usage: lower [-h] [--trace=TRACE] [--work-limit=UNITS] \
                           [--conflict-limit=CONFLICTS] [--budget=UNITS] [--workers=WORKERS] \
                           request result";

const HELP: &str = "\
usage: lower [-h] [--trace=TRACE] [--work-limit=UNITS]
             [--conflict-limit=CONFLICTS] [--budget=UNITS] [--workers=WORKERS]
             request result

Lower a LoweringRequest's file into its Result's (lower.rs).

positional arguments:
  request                     the LoweringRequest's file, or - (use -- before
                              paths beginning with -)
  result                      the Result's file, or -

options:
  -h, --help                  show this help message and exit
  --trace=TRACE               a directory for each request's trace
  --work-limit=UNITS          the deterministic time, in CP-SAT's units, that
                              one solve may take (a build's: 50), and a fifth
                              of it one solve of a conflict's narrowing
  --conflict-limit=CONFLICTS  the conflicts that one solve may take (a build's:
                              100000)
  --budget=UNITS              the deterministic time, in CP-SAT's units, that a
                              metric's solves may take in all (a build's: 200)
  --workers=WORKERS           the CP-SAT workers for branching metric solves
                              (a build's: 1)
";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Asked {
    Lower {
        request: OsString,
        result: OsString,
        trace: Option<OsString>,
        limits: Limits,
    },
    Help,
    /// Wrong, for the reason given.
    Wrong(String),
}

/// Parses `argv` (program name excluded) on `lexopt` strictly as
/// `--flag=value`, with `-h`/`--help` returning `Asked::Help`, `--` ending
/// option parsing before positional paths beginning with `-`, and `-` accepted
/// as a positional path. Filesystem paths (`<request>`, `<result>`, `--trace`)
/// keep raw `OsString` bytes; every occurrence of a limit flag is validated as
/// it is parsed, with the last valid value winning.
fn asked(argv: &[OsString]) -> Asked {
    let mut paths: Vec<OsString> = Vec::new();
    let mut trace: Option<OsString> = None;
    let mut limits = Limits::DEFAULT;
    let mut parser = lexopt::Parser::from_args(argv);
    loop {
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) => {
                if parser.optional_value().is_some() {
                    return Asked::Wrong("-h/--help does not take a value".into());
                }
                return Asked::Help;
            }
            Ok(Some(Arg::Long(long_name))) => {
                let flag = match long_name {
                    "trace" => "--trace",
                    "work-limit" => "--work-limit",
                    "conflict-limit" => "--conflict-limit",
                    "budget" => "--budget",
                    "workers" => "--workers",
                    other => {
                        return Asked::Wrong(format!(
                            "unexpected option {:?}",
                            format!("--{other}")
                        ));
                    }
                };
                let Some(value) = parser.optional_value() else {
                    return Asked::Wrong(format!("{flag} requires {flag}=<value>"));
                };
                let read = match flag {
                    "--trace" => {
                        trace = Some(value);
                        Ok(())
                    }
                    "--work-limit" => units(flag, &value).map(|v| limits.work = v),
                    "--conflict-limit" => conflicts(flag, &value).map(|v| limits.conflicts = v),
                    "--budget" => units(flag, &value).map(|v| limits.budget = v),
                    "--workers" => workers(flag, &value).map(|v| limits.workers = v),
                    _ => unreachable!("known flags handled above"),
                };
                if let Err(why) = read {
                    return Asked::Wrong(why);
                }
            }
            Ok(Some(Arg::Short(ch))) => {
                return Asked::Wrong(format!("unexpected option {:?}", format!("-{ch}")));
            }
            Ok(Some(Arg::Value(raw))) => {
                if paths.len() == 2 {
                    return Asked::Wrong(format!(
                        "unexpected argument {:?}",
                        raw.to_string_lossy()
                    ));
                }
                paths.push(raw);
            }
            Err(lexopt::Error::NonUnicodeValue(raw)) => {
                return Asked::Wrong(format!(
                    "invalid UTF-8 in option: {:?}",
                    raw.to_string_lossy()
                ));
            }
            Err(error) => return Asked::Wrong(error.to_string()),
        }
    }
    // The narrowing's solves follow the work limit asked for, in a build's
    // proportion (`Limits::narrow_of`): 10 at a build's 50.
    limits.narrow = Limits::narrow_of(limits.work);
    match <[OsString; 2]>::try_from(paths) {
        Ok([request, result]) => Asked::Lower {
            request,
            result,
            trace,
            limits,
        },
        Err(paths) => {
            let missing = ["request", "result"][paths.len()..].join(", ");
            Asked::Wrong(format!("missing {missing}"))
        }
    }
}

/// An argument as stderr shows it, each byte that isn't UTF-8 replaced.
fn shown(arg: &OsStr) -> String {
    arg.to_string_lossy().into_owned()
}

fn require_utf8<'a>(name: &str, value: &'a OsStr) -> Result<&'a str, String> {
    value
        .to_str()
        .ok_or_else(|| format!("{name} value is not UTF-8: {:?}", value.to_string_lossy()))
}

/// The option `name`'s `value` as a work limit or a budget, in CP-SAT's
/// units: a positive, finite double, as Rust reads a decimal (`1e2`,
/// `0.5`), which a solve's limit and the budget left must be for CP-SAT to
/// bound by them; or the words that refuse it.
fn units(name: &str, value: &OsStr) -> Result<f64, String> {
    let text = require_utf8(name, value)?;
    match text.parse::<f64>().ok() {
        Some(units) if units > 0.0 && units.is_finite() => Ok(units),
        _ => Err(format!("{name}: {text:?} is not a positive, finite double")),
    }
}

/// The option `name`'s `value` as a conflict limit: a whole number from 1
/// to 2^63 - 1, which CP-SAT's parameter holds; or the words that refuse
/// it.
fn conflicts(name: &str, value: &OsStr) -> Result<i64, String> {
    let text = require_utf8(name, value)?;
    match text.parse::<i64>().ok() {
        Some(conflicts) if conflicts > 0 => Ok(conflicts),
        _ => Err(format!(
            "{name}: {text:?} is not a whole number from 1 to {}",
            i64::MAX
        )),
    }
}

/// The option `name`'s `value` as a CP-SAT worker count: a whole number
/// from 1 to 2^31 - 1, which CP-SAT's parameter holds; or the words that
/// refuse it.
fn workers(name: &str, value: &OsStr) -> Result<i32, String> {
    let text = require_utf8(name, value)?;
    match text.parse::<i32>().ok() {
        Some(workers) if workers > 0 => Ok(workers),
        _ => Err(format!(
            "{name}: {text:?} is not a whole number from 1 to {}",
            i32::MAX
        )),
    }
}

/// A request converted back, by its entry, as the lowering's entries (the
/// crate `passes`) take it.
enum Converted {
    First(Box<request::Request>),
    Drawing(Box<request::Drawing>),
    Room(Box<request::RoomRequest>),
    NeededRoom(Box<request::Request>),
}

impl Converted {
    /// The entry's name, as a trace's header and its file's name give it.
    fn entry(&self) -> &'static str {
        match self {
            Converted::First(_) => "first",
            Converted::Drawing(_) => "drawing",
            Converted::Room(_) => "room_of",
            Converted::NeededRoom(_) => "needed_room",
        }
    }
}

/// `request` converted back, or the words in which its conversion refuses
/// it, naming the field.
fn converted(request: &lowering::LoweringRequest) -> Result<Converted, String> {
    match &request.request {
        Some(Kind::First(first)) => {
            messages::request_of_message(first).map(|r| Converted::First(Box::new(r)))
        }
        Some(Kind::Drawing(drawing)) => {
            messages::drawing_of_message(drawing).map(|d| Converted::Drawing(Box::new(d)))
        }
        Some(Kind::Room(room)) => {
            messages::room_request_of_message(room).map(|r| Converted::Room(Box::new(r)))
        }
        Some(Kind::NeededRoom(needed)) => {
            messages::request_of_message(needed).map(|r| Converted::NeededRoom(Box::new(r)))
        }
        None => Err("request: its kind (first, drawing, room or needed_room) is unset".into()),
    }
}

/// Where the requests' traces go, each to a file of its own, numbered in
/// the order in which the requests began.
struct Traces {
    directory: PathBuf,
    begun: usize,
}

impl Traces {
    /// The trace of a request of `entry` begun: its file made and its
    /// header written, which its events follow.
    fn begin(&mut self, entry: &str) -> io::Result<File> {
        std::fs::create_dir_all(&self.directory)?;
        let path = self.directory.join(format!("{}.{entry}.binpb", self.begun));
        self.begun += 1;
        let mut file = File::create(path)?;
        let header = Trace {
            entry: entry.to_string(),
            ..Default::default()
        };
        file.write_all(&header.encode_to_vec())?;
        file.flush()?;
        Ok(file)
    }
}

/// A request's trace being written: its file, each event appended as it
/// happens, as the encoding of a `Trace` of that event alone, so that a
/// trace cut short decodes as its events so far; and the first write that
/// failed, after which it writes none.
struct Tracing {
    file: Option<File>,
    failed: Option<io::Error>,
}

impl Events for Tracing {
    fn event(&mut self, event: Event) {
        let Some(file) = &mut self.file else {
            return;
        };
        if self.failed.is_some() {
            return;
        }
        let appended = Trace {
            events: vec![event],
            ..Default::default()
        };
        if let Err(error) = file
            .write_all(&appended.encode_to_vec())
            .and_then(|()| file.flush())
        {
            self.failed = Some(error);
        }
    }
}

/// Why a request wasn't lowered: its trace that couldn't be written (exit
/// 4); or a result that no message holds, in the encoder's words (exit 3).
enum Stopped {
    Trace(io::Error),
    Unwritable(String),
}

/// The result of lowering `request` at `limits`, its traces written to
/// `traces`: what its entry gave, or the failure that it met, with the
/// limits.
fn lowered(
    request: Converted,
    limits: Limits,
    traces: &mut Option<Traces>,
) -> Result<lowering::Result, Stopped> {
    let entry = request.entry();
    let mut tracing = Tracing {
        file: match traces {
            Some(traces) => Some(traces.begin(entry).map_err(Stopped::Trace)?),
            None => None,
        },
        failed: None,
    };
    let found = match &request {
        Converted::First(first) => passes::first(first, limits, &mut tracing),
        Converted::Drawing(drawing) => passes::drawing(drawing, limits, &mut tracing),
        Converted::Room(room) => passes::room_of(room, limits, &mut tracing),
        Converted::NeededRoom(needed) => passes::needed_room(needed, limits, &mut tracing),
    };
    if let Some(error) = tracing.failed {
        return Err(Stopped::Trace(error));
    }
    let given = match found {
        Ok(Lowered::Drawn(drawn)) => Given::Drawn(Box::new(messages::drawn_message(&drawn))),
        Ok(Lowered::Decision(decision)) => {
            Given::Decision(Box::new(messages::decision_message(&decision)))
        }
        Ok(Lowered::Room(room)) => Given::Room(Box::new(
            messages::room_message(&room).map_err(Stopped::Unwritable)?,
        )),
        Ok(Lowered::NoRoom) => Given::NoRoom(true),
        Err(passes::Stopped::Failed(failure)) => Given::Failure(Box::new(
            messages::failure_message(&failure).map_err(Stopped::Unwritable)?,
        )),
    };
    Ok(lowering::Result {
        result: Some(given),
        limits: buffa::MessageField::some(messages::limits_message(
            limits.work,
            limits.conflicts,
            limits.budget,
            limits.workers,
        )),
        ..Default::default()
    })
}

fn format_usage_error(why: &str) -> String {
    let clean = why.replace('\n', "\\n").replace('\r', "\\r");
    format!("{USAGE_LINES}\nlower: error: {clean}")
}

/// The program on `argv`, with `here` the directory that relative paths
/// name, reading stdin's `input` and writing to `out` and `err`: its exit
/// status.
fn run(
    argv: &[OsString],
    here: &Path,
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (request_path, result_path, trace, limits) = match asked(argv) {
        Asked::Lower {
            request,
            result,
            trace,
            limits,
        } => (request, result, trace, limits),
        Asked::Help => {
            let _ = out.write_all(HELP.as_bytes());
            return 0;
        }
        Asked::Wrong(why) => {
            let _ = writeln!(err, "{}", format_usage_error(&why));
            return USAGE;
        }
    };
    let request_shown = shown(&request_path);
    let mut data = Vec::new();
    let read = if request_path == "-" {
        input.read_to_end(&mut data).map(drop)
    } else {
        std::fs::read(here.join(&request_path)).map(|bytes| data = bytes)
    };
    if let Err(error) = read {
        let _ = writeln!(err, "lower: can't read {request_shown}: {error}");
        return IO;
    }
    let request = match build_decode::decode::<lowering::LoweringRequest>(&data) {
        Ok(request) => request,
        Err(error) => {
            let _ = writeln!(err, "lower: can't decode {request_shown}: {error}");
            return MALFORMED;
        }
    };
    let request = match converted(&request) {
        Ok(request) => request,
        Err(why) => {
            let _ = writeln!(err, "lower: {request_shown} is malformed: {why}");
            return MALFORMED;
        }
    };
    let mut traces = trace.map(|dir| Traces {
        directory: here.join(dir),
        begun: 0,
    });
    let result = match lowered(request, limits, &mut traces) {
        Ok(result) => result,
        Err(Stopped::Trace(error)) => {
            let directory = traces.map(|t| t.directory).unwrap_or_default();
            let _ = writeln!(err, "lower: can't write {}: {error}", directory.display());
            return IO;
        }
        Err(Stopped::Unwritable(why)) => {
            let _ = writeln!(err, "lower: {why}");
            return BUG;
        }
    };
    let data = result.encode_to_vec();
    let wrote = if result_path == "-" {
        out.write_all(&data).and_then(|()| out.flush())
    } else {
        written(&here.join(&result_path), &data)
    };
    if let Err(error) = wrote {
        let _ = writeln!(err, "lower: can't write {}: {error}", shown(&result_path));
        return IO;
    }
    0
}

/// `data` written to `path` whole or not at all: to a file beside it
/// first, made for its owner, group and others as the umask lets, as
/// `open()` makes a file, which replaces it once closed, so that a write
/// that fails leaves what was there.
fn written(path: &Path, data: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let (temporary, mut file) = beside(&parent, name)?;
    let wrote = file
        .write_all(data)
        .and_then(|()| file.flush())
        .and_then(|()| {
            drop(file);
            std::fs::rename(&temporary, path)
        });
    if wrote.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    wrote
}

/// What a temporary's name is made of: eight of these, at random.
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";

/// How many names it tries before it gives up, the C library's `TMP_MAX`.
const TMP_MAX: u32 = 238_328;

/// A new file in `parent` beside `name`'s, `.<name>.<eight>.partial`, 18
/// bytes longer than the name; made only where none is there.
fn beside(parent: &Path, name: &OsStr) -> io::Result<(PathBuf, File)> {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // SplitMix64, seeded by the time and the process: names that another
    // run is unlikely to take, as mkstemp's are.
    let mut state = (started as u64) ^ (u64::from(std::process::id()) << 32);
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    for _ in 0..TMP_MAX {
        let mut temporary = Vec::with_capacity(name.len() + 18);
        temporary.push(b'.');
        temporary.extend_from_slice(name.as_bytes());
        temporary.push(b'.');
        for _ in 0..8 {
            let pick = next() % LETTERS.len() as u64;
            temporary.push(LETTERS[pick as usize]);
        }
        temporary.extend_from_slice(b".partial");
        let temporary = parent.join(OsString::from_vec(temporary));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o666)
            .open(&temporary)
        {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no name free for a file beside it",
    ))
}

// The signal that a write past the file-size limit raises, on Linux, the
// one platform that the build targets, and its disposition that ignores it
// (signal.h's SIGXFSZ and SIG_IGN).
const SIGXFSZ: c_int = 25;
const SIG_IGN: usize = 1;

unsafe extern "C" {
    /// signal(2), from the C library that the standard library links.
    fn signal(signum: c_int, handler: usize) -> usize;
}

/// A bug's panic exits 3; the panic hook writes its message to stderr.
fn guarded(run: impl FnOnce() -> u8) -> u8 {
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or(BUG)
}

fn main() -> ExitCode {
    // SIGXFSZ ignored: a write past the file-size limit then fails with
    // EFBIG, which the program reports (exit 4), rather than the signal
    // ending it with a partial file left behind.
    // SAFETY: setting a signal's disposition to ignored, before any thread
    // starts, runs no handler.
    unsafe {
        signal(SIGXFSZ, SIG_IGN);
    }
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let here = std::env::var_os("BUILD_WORKING_DIRECTORY")
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    // A panic is a bug's: its message, which the panic's hook gives on
    // stderr, and no result.
    let status = guarded(|| {
        run(
            &argv,
            &here,
            &mut io::stdin().lock(),
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )
    });
    ExitCode::from(status)
}

#[cfg(test)]
#[path = "lower_tests.rs"]
mod tests;
