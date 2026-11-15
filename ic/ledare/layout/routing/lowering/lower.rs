//! The lowering as a program, in Rust (proposals/lowering_in_rust.md, "The
//! program"), which replaces lower.py at the swap: it reads a request
//! (lowering.proto's `LoweringRequest`), lowers it, and writes its result
//! (`Result`):
//!
//!     bazel run //ic/ledare/layout/routing/lowering:lower_rust -- \
//!         [--trace=<dir>] <request> <result>
//!
//! Each is a binary protobuf file, its path relative to where `bazel run`
//! was invoked, or `-` for stdin or stdout, as lower.py takes them. With
//! `--trace`, each request of the lowering writes its trace (trace.proto) to
//! `<dir>/<n>.<entry>.binpb`, numbered in the order in which they began, its
//! header first and each event appended as it happens (`traces::Events`),
//! so that a trace cut short decodes as its events so far.
//!
//! During the port it lowers each request as far as the port goes (the
//! crate `passes`): it reads the request, refuses a malformed one as
//! lower.py does, in its words, begins the request's trace, and writes its
//! result, a drawing, a decision, a room, none, or the failure that it meets
//! on the way, the Python's; past what is ported, a matched device's first
//! cut (step 8b), it stops, saying `lower: <entry> not yet ported`, exit 3,
//! which the comparison (compare.py) counts by entry. That line and its
//! handling go at the swap (lowering_in_rust.md, step 10).
//!
//! Its exit status is lower.py's:
//!
//! - 0: the result is written, a failure among them;
//! - 1: the request is malformed: its bytes don't decode, its kind is
//!   unset, or its conversion refuses it, naming the field, which stderr
//!   says;
//! - 2: the command line is wrong;
//! - 3: a bug, a panic, whose message stderr gives, and no result is
//!   written, as where the result holds what no message may; during the
//!   port, a request that it can't lower yet;
//! - 4: its own I/O failed: it couldn't read the request, or write the
//!   result or a trace.
//!
//! It writes a result whole or not at all: to a file beside the result's,
//! which replaces it once closed, so that a write that fails leaves what
//! was there (lower.py's `written`). As CPython does, it ignores SIGXFSZ, so
//! that a write past the file-size limit fails, and it exits 4, rather
//! than the signal ending it. Its paths are the command line's bytes, as
//! the system gives them, which needn't be UTF-8.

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
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request as Kind;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::result::Result as Given;
use passes::Lowered;
use trace_rust_proto::ledare::routing::{Event, Trace};
use traces::Events;

/// The exit statuses (the module's documentation).
const MALFORMED: u8 = 1;
const USAGE: u8 = 2;
const BUG: u8 = 3;
const IO: u8 = 4;

const USAGE_LINE: &str = "usage: lower [-h] [--trace TRACE] request result";

const HELP: &str = "\
usage: lower [-h] [--trace TRACE] request result

Lower a LoweringRequest's file into its Result's (lower.rs).

positional arguments:
  request        the LoweringRequest's file, or -
  result         the Result's file, or -

options:
  -h, --help     show this help message and exit
  --trace TRACE  a directory for each request's trace
";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Lower {
        request: OsString,
        result: OsString,
        trace: Option<OsString>,
    },
    Help,
    /// Wrong, for the reason given.
    Wrong(String),
}

/// The command line `argv`, in its documented forms, as lower.py's
/// argparse reads them, with `--trace` beside: two paths, `-` among them,
/// options anywhere before `--`, no abbreviation. Beyond those forms it
/// may read otherwise than argparse (lowering_in_rust.md, "Exactness").
fn asked(argv: &[OsString]) -> Asked {
    let mut paths: Vec<OsString> = Vec::new();
    let mut trace: Option<OsString> = None;
    let mut given = argv.iter();
    let mut options = true;
    while let Some(arg) = given.next() {
        let bytes = arg.as_bytes();
        if options && arg == "--" {
            options = false;
        } else if options && (arg == "-h" || arg == "--help") {
            return Asked::Help;
        } else if options && arg == "--trace" {
            match given.next() {
                Some(dir) if dir == "-" || !dir.as_bytes().starts_with(b"-") => {
                    trace = Some(dir.clone())
                }
                _ => return Asked::Wrong("argument --trace: expected one argument".into()),
            }
        } else if let Some(dir) = bytes.strip_prefix(b"--trace=").filter(|_| options) {
            trace = Some(OsStr::from_bytes(dir).to_os_string());
        } else if options && bytes.len() > 1 && bytes.starts_with(b"-") {
            return Asked::Wrong(format!("unrecognized arguments: {}", shown(arg)));
        } else {
            paths.push(arg.clone());
        }
    }
    match <[OsString; 2]>::try_from(paths) {
        Ok([request, result]) => Asked::Lower {
            request,
            result,
            trace,
        },
        Err(paths) if paths.len() > 2 => {
            let more: Vec<String> = paths[2..].iter().map(|p| shown(p)).collect();
            Asked::Wrong(format!("unrecognized arguments: {}", more.join(" ")))
        }
        Err(paths) => {
            let missing = ["request", "result"][paths.len()..].join(", ");
            Asked::Wrong(format!("the following arguments are required: {missing}"))
        }
    }
}

/// An argument as stderr shows it, each byte that isn't UTF-8 replaced.
fn shown(arg: &OsStr) -> String {
    arg.to_string_lossy().into_owned()
}

/// A request converted back, by its entry, as the lowering's library takes
/// it (lower.py's `_entry`).
enum Converted {
    First(Box<request::Request>),
    Drawing(Box<request::Drawing>),
    Room(Box<request::RoomRequest>),
    NeededRoom(Box<request::Request>),
}

impl Converted {
    /// The entry's name, as a trace names it (tracing.py's `ENTRIES`).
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
/// it, naming the field (lower.py's `Malformed`).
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

/// Why a request wasn't lowered: an entry that isn't ported yet as far
/// as the request goes, by its name; its trace that couldn't be written;
/// or a result that no message holds, in the encoder's words (lower.py's
/// traceback, exit 3).
enum Stopped {
    NotYet(&'static str),
    Trace(io::Error),
    Unwritable(String),
}

/// The result of lowering `request`, its traces written to `traces`: what
/// its entry gave, or the failure that it met (lower.py's `lowered`). During
/// the port an entry stops past what is ported.
fn lowered(request: Converted, traces: &mut Option<Traces>) -> Result<lowering::Result, Stopped> {
    let entry = request.entry();
    let mut tracing = Tracing {
        file: match traces {
            Some(traces) => Some(traces.begin(entry).map_err(Stopped::Trace)?),
            None => None,
        },
        failed: None,
    };
    let found = match &request {
        Converted::First(first) => passes::first(first, &mut tracing),
        Converted::Drawing(drawing) => passes::drawing(drawing, &mut tracing),
        Converted::Room(room) => passes::room_of(room, &mut tracing),
        Converted::NeededRoom(needed) => passes::needed_room(needed, &mut tracing),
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
        Err(passes::Stopped::NotYet) => return Err(Stopped::NotYet(entry)),
    };
    Ok(lowering::Result {
        result: Some(given),
        ..Default::default()
    })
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
    let (request_path, result_path, trace) = match asked(argv) {
        Asked::Lower {
            request,
            result,
            trace,
        } => (request, result, trace),
        Asked::Help => {
            let _ = out.write_all(HELP.as_bytes());
            return 0;
        }
        Asked::Wrong(why) => {
            let _ = writeln!(err, "{USAGE_LINE}\nlower: error: {why}");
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
    let request = match lowering::LoweringRequest::decode_from_slice(&data) {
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
    let result = match lowered(request, &mut traces) {
        Ok(result) => result,
        Err(Stopped::NotYet(entry)) => {
            let _ = writeln!(err, "lower: {entry} not yet ported");
            return BUG;
        }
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
/// that fails leaves what was there (lower.py's `written`).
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

/// What `mkstemp` makes a name of: eight of these, at random.
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";

/// How many names `mkstemp` tries before it gives up (`os.TMP_MAX`).
const TMP_MAX: u32 = 238_328;

/// A new file in `parent` beside `name`'s, `.<name>.<eight>.partial`, as
/// lower.py's `mkstemp` names it, so that a name that its temporary's
/// length allows the one allows the other; made only where none is there.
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
    // As CPython does at its start: a write past the file-size limit then
    // fails with EFBIG, which the program reports (exit 4), rather than the
    // signal ending it with a partial file left behind.
    // SAFETY: setting a signal's disposition to ignored, before any thread
    // starts, runs no handler.
    unsafe {
        signal(SIGXFSZ, SIG_IGN);
    }
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let here = PathBuf::from(std::env::var("BUILD_WORKING_DIRECTORY").unwrap_or(".".into()));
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
