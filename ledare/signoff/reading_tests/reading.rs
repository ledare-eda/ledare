//! The tests of a block's layout's checks, reading.py's program in Rust
//! (proposals/layout_in_rust.md, step 16i-11): each reads the report that
//! its check's action wrote and judges it by what the block lists, in a
//! program that no action's program contains, so that an edit of how a
//! test judges reruns tests alone (decisions/verification.md, "No action's
//! program contains a test's judging code"). The tests whose verdicts read
//! the PDK's sign-off answers run answers_reading.py instead, whose code
//! this program doesn't carry.
//!
//! ```text
//! reading lvs --report=<rlocation> --netgen_report=<rlocation>
//! reading electromigration --report=<rlocation> --block=<label>
//!     [--listed=electromigration|<rlocation>]
//!     [--listed-child=<target>|electromigration|<rlocation> ...]
//!     [--declined-estimate=<estimate>|<why> ...]
//!     [--estimate-override=<pdk>|<estimate>|<why> ...]
//!     [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
//! reading poly_currents|narrow_poly|hot_carriers --report=<rlocation>
//!     --block=<label> [--listed=<check>|<rlocation>]
//!     [--declined-estimate=...] [--estimate-override=...]
//!     [--estimate-figure=...]
//! ```
//!
//! Its command line is reading.py's, all twelve of its commands, as
//! argparse reads it (`command`), and an argument `@<rlocation>` a file of
//! arguments, one a line, by its path in the runfiles, as
//! ledare/arguments.py's `parse` reads it. Of the commands, this step's
//! judge their reports (`checks`): `lvs`, `electromigration`,
//! `poly_currents`, `narrow_poly` and `hot_carriers`; the others' tests run
//! reading.py until steps 16i-11b and 16i-11c port them, and this program
//! refuses them. Each prints what its report says, writes it as textproto
//! to Bazel's undeclared outputs, with netgen's LVS report, and exits 1 if
//! the layout doesn't pass. What the Python raised, it raises in the class
//! and the words of the last line of Python's traceback, `<class>:
//! <words>`, exiting 1, after what the Python printed before it; what
//! argparse refused, it refuses in argparse's words, exiting 2. Its stdout
//! is held and written as CPython 3.12's `sys.stdout` holds and writes it
//! (`Stdout`), and flushed as CPython flushes it when its program ends,
//! before what it raised is written, what fails ignored, then again at
//! exit, a failure there in Python's words, exiting 120.
//!
//! Where it departs from reading.py, it refuses: the help of `-h`; an
//! argument, or a file of arguments, that isn't UTF-8; a file of
//! arguments' line that names another (`@`), which the rule's file never
//! holds; and the commands that it doesn't yet judge. Its usage names it
//! `reading`, where Python named its module's file, `reading.py`.

use std::io::Write;
use std::path::PathBuf;

pub mod checks;
pub mod command;
mod expanded;

use expanded::expanded;

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;

/// The program's name in its usage and its refusals.
pub const PROG: &str = "reading";

/// The commands that this program judges, of `command::COMMANDS`.
pub const JUDGED: [&str; 5] = [
    "lvs",
    "electromigration",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
];

/// How the program ends: its exit status, with what it writes to stdout and
/// to stderr, the latter once what stdout holds is flushed, as Python's
/// traceback is written.
#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

fn refused(refusal: &command::Refused) -> Ended {
    Ended {
        status: 2,
        stdout: Vec::new(),
        stderr: refusal.printed().into_bytes(),
    }
}

fn raised(raised: &checks::Raised, stdout: Vec<u8>) -> Ended {
    Ended {
        status: 1,
        stdout,
        stderr: format!("{}\n", raised.line()).into_bytes(),
    }
}

/// The program on its arguments, `argv` without its name, as reading.py's
/// `main` runs: its files of arguments read, its command line parsed, and
/// its command's test run.
pub fn run(argv: &[std::ffi::OsString]) -> Ended {
    let mut stdout = Vec::new();
    let (status, stderr) = run_into(argv, &mut stdout);
    Ended {
        status,
        stdout,
        stderr,
    }
}

/// `run`, printing to `out`: its exit status, and what it writes to
/// stderr, which it writes where the Python's traceback would be.
pub fn run_into(argv: &[std::ffi::OsString], out: &mut dyn Write) -> (i32, Vec<u8>) {
    let ended = run_printing(argv, out);
    (ended.status, ended.stderr)
}

/// `run`, its stdout `out`'s, the `Ended`'s stdout empty.
fn run_printing(argv: &[std::ffi::OsString], out: &mut dyn Write) -> Ended {
    let mut given = Vec::with_capacity(argv.len());
    for argument in argv {
        match argument.to_str() {
            Some(text) => given.push(text.to_string()),
            None => {
                return refused(&command::refused(
                    PROG,
                    format!(
                        "an argument isn't UTF-8: {}",
                        python_os::fs_words(argument.as_encoded_bytes())
                    ),
                ));
            }
        }
    }
    // ledare/arguments.py's `parse`: a bare `@` refused, then each file of
    // arguments found, then read by argparse.
    if given.iter().any(|argument| argument == "@") {
        return refused(&command::refused(
            PROG,
            "@ names no file of arguments: give its path, @<rlocation>".to_string(),
        ));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for argument in &given {
        if let Some(rlocation) = argument.strip_prefix('@') {
            match report_files::runfile(rlocation) {
                Ok(path) => files.push((rlocation.to_string(), path)),
                Err(error) => return raised(&error.into(), Vec::new()),
            }
        }
    }
    let find = |rlocation: &str| {
        files
            .iter()
            .find(|(named, _)| named == rlocation)
            .map(|(_, path)| path.clone())
    };
    let arguments = match expanded(&given, &find) {
        Ok(arguments) => arguments,
        Err(words) => return refused(&command::refused(PROG, words)),
    };
    if let Some(nested) = arguments.iter().find(|argument| argument.starts_with('@')) {
        return refused(&command::refused(
            PROG,
            format!("{nested}: a file of arguments names no other in this program"),
        ));
    }
    let args = match command::parse(PROG, &arguments) {
        Ok(args) => args,
        Err(refusal) => return refused(&refusal),
    };
    if !JUDGED.contains(&args.command.as_str()) {
        return refused(&command::refused(
            PROG,
            format!(
                "{}'s test runs ledare/signoff/reading.py, not this program, until \
                 proposals/layout_in_rust.md's step 16i-11 ports it",
                args.command
            ),
        ));
    }
    let outputs = match checks::undeclared_outputs() {
        Ok(outputs) => outputs,
        Err(error) => return raised(&error, Vec::new()),
    };
    let judged = match args.command.as_str() {
        "lvs" => checks::lvs(&args, &outputs, out),
        "electromigration" => checks::electromigration(&args, &outputs, out),
        "hot_carriers" => checks::hot_carriers(&args, &outputs, out),
        _ => checks::poly_currents(&args, &outputs, out),
    };
    match judged {
        Ok(passed) => Ended {
            status: if passed { 0 } else { 1 },
            stdout: Vec::new(),
            stderr: Vec::new(),
        },
        Err(error) => raised(&error, Vec::new()),
    }
}

/// How many bytes CPython's `sys.stdout` holds before it writes them to
/// its buffer (`TextIOWrapper`'s `chunk_size`).
const CHUNK: usize = 8192;

/// The size of stdout's buffer where its descriptor gives no block of more
/// than a byte (`io.DEFAULT_BUFFER_SIZE`).
const DEFAULT_BUFFER_SIZE: usize = 8192;

/// The program's stdout as CPython 3.12's `sys.stdout` holds it, a
/// `TextIOWrapper` over a `BufferedWriter` of the descriptor's block size:
/// what each write gives held by the wrapper, after what it holds, but of
/// 8,192 bytes or more, which first gives what is held to the buffer, then
/// is held alone; and given to the buffer once 8,192 bytes are held, or at
/// each write of a line where `sink` is a terminal (`line_buffering`),
/// which then writes the buffer too. The buffer holds
/// what fits in it, and of more first writes what it holds, then all of it
/// but the last that fits in it. Unbuffered (`PYTHONUNBUFFERED`), each write
/// written alone (`write_through`, to a raw `FileIO`). What fails a write
/// fails the print that made it, as an OSError: what the wrapper held
/// dropped, and what the buffer held kept for the next flush, where it
/// fails again (`flush_python`).
pub struct Stdout<W: Write> {
    sink: W,
    pending: Option<Vec<u8>>,
    held: Vec<u8>,
    size: Option<usize>,
    line_buffering: bool,
}

/// One write of `bytes` to `sink`, `FileIO.write`'s, again where a signal
/// interrupts it: how many it wrote.
fn raw<W: Write>(sink: &mut W, bytes: &[u8]) -> std::io::Result<usize> {
    loop {
        match sink.write(bytes) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) if !bytes.is_empty() => return Err(std::io::ErrorKind::WriteZero.into()),
            done => return done,
        }
    }
}

impl<W: Write> Stdout<W> {
    /// Of `sink`, a terminal where `terminal` is, its buffer of `size`
    /// bytes, or unbuffered where it is None.
    pub fn new(sink: W, terminal: bool, size: Option<usize>) -> Stdout<W> {
        Stdout {
            sink,
            pending: None,
            held: Vec::new(),
            size,
            // Unbuffered, CPython buffers no lines; each write is written
            // anyway, and its buffer holds nothing.
            line_buffering: terminal,
        }
    }

    /// The buffer's flush: what it holds written, and kept where a write
    /// fails.
    fn buffer_flush(&mut self) -> std::io::Result<()> {
        while !self.held.is_empty() {
            let written = raw(&mut self.sink, &self.held)?;
            self.held.drain(..written);
        }
        Ok(())
    }

    /// The buffer's write of `bytes`, or of a raw `FileIO` one write.
    fn buffer_write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let Some(size) = self.size else {
            raw(&mut self.sink, bytes)?;
            return Ok(());
        };
        if bytes.len() <= size.saturating_sub(self.held.len()) {
            self.held.extend_from_slice(bytes);
            return Ok(());
        }
        self.buffer_flush()?;
        let mut rest = bytes;
        while rest.len() > size {
            let written = raw(&mut self.sink, rest)?;
            rest = &rest[written..];
        }
        self.held.extend_from_slice(rest);
        Ok(())
    }

    /// What the wrapper holds, given to the buffer, and dropped where that
    /// fails (`_textiowrapper_writeflush`).
    fn writeflush(&mut self) -> std::io::Result<()> {
        match self.pending.take() {
            Some(pending) => self.buffer_write(&pending),
            None => Ok(()),
        }
    }

    /// `sys.stdout.flush()`: what the wrapper holds given to the buffer,
    /// then the buffer's written.
    pub fn flush_python(&mut self) -> std::io::Result<()> {
        self.writeflush()?;
        self.buffer_flush()
    }

    /// The wrapper's write of `bytes`, of a str that print gives it.
    fn text_write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let line = self.line_buffering && bytes.iter().any(|&b| b == b'\n' || b == b'\r');
        if bytes.len() >= CHUNK {
            self.writeflush()?;
            self.pending = Some(bytes.to_vec());
        } else {
            self.pending
                .get_or_insert_with(Vec::new)
                .extend_from_slice(bytes);
        }
        let pending = self.pending.as_ref().map_or(0, Vec::len);
        if pending >= CHUNK || line || self.size.is_none() {
            self.writeflush()?;
        }
        if line {
            self.buffer_flush()?;
        }
        Ok(())
    }
}

/// Each `write_all` a write of the wrapper's, as `checks::print` makes
/// print's, an empty one too.
impl<W: Write> Write for Stdout<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.text_write(bytes)?;
        Ok(bytes.len())
    }

    fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.text_write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The words that CPython writes of a failed flush of stdout at exit,
/// after which it exits 120.
pub fn unflushed(error: &std::io::Error) -> String {
    format!(
        "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>\n{}\n",
        files_line(error)
    )
}

/// Python's OSError of `error`, of no file, as its traceback's last line.
fn files_line(error: &std::io::Error) -> String {
    checks::printed_line(error)
}

/// The size of the buffer of stdout of the block size `block`, as `FileIO`
/// takes it (`_blksize`): it, where it is more than a byte.
pub fn buffer_size(block: libc::blksize_t) -> usize {
    match usize::try_from(block) {
        Ok(block) if block > 1 => block,
        _ => DEFAULT_BUFFER_SIZE,
    }
}

/// A descriptor that each write is one write(2) of, as `FileIO.write`'s.
struct Descriptor(libc::c_int);

impl Write for Descriptor {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // SAFETY: the bytes are `bytes`, of their length.
        let written = unsafe { libc::write(self.0, bytes.as_ptr().cast(), bytes.len()) };
        usize::try_from(written).map_err(|_| std::io::Error::last_os_error())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The program on the process's arguments, its stdout and its stderr, as
/// CPython ran reading.py: its stdout held as `sys.stdout` holds it
/// (`Stdout`), flushed when it ends, what fails ignored (`flush_io`), then
/// what it raised written to stderr, then flushed again as Python's
/// finalization flushes it, and of a failure there, Python's words, and the
/// status 120. Its exit status.
pub fn main_of(argv: &[std::ffi::OsString]) -> i32 {
    // SAFETY: isatty, fcntl and fstat read the state of a descriptor
    // alone, into a stat of their own.
    let (terminal, open, block) = unsafe {
        let mut stat: libc::stat = std::mem::zeroed();
        let block = if libc::fstat(1, &mut stat) == 0 {
            stat.st_blksize
        } else {
            0
        };
        (
            libc::isatty(1) == 1,
            libc::fcntl(1, libc::F_GETFD) != -1,
            block,
        )
    };
    let unbuffered = std::env::var_os("PYTHONUNBUFFERED").is_some_and(|value| !value.is_empty());
    let size = buffer_size(block);
    let sink: Box<dyn Write> = if open {
        Box::new(Descriptor(1))
    } else {
        // No stdout, as Python's is None: what is printed goes nowhere.
        Box::new(std::io::sink())
    };
    let mut out = Stdout::new(sink, terminal, (!unbuffered).then_some(size));
    let (status, stderr) = run_into(argv, &mut out);
    ended_with(&mut out, status, &stderr, &mut std::io::stderr())
}

/// How a program whose stdout is `out` ends, of `status` and of what it
/// raised, `stderr`, as CPython ends: stdout flushed, what fails ignored
/// (`flush_io`), then `stderr` written to `errors`, then stdout flushed
/// again (`flush_std_files`), and of a failure there, Python's words and
/// the status 120.
pub fn ended_with<W: Write>(
    out: &mut Stdout<W>,
    status: i32,
    stderr: &[u8],
    errors: &mut dyn Write,
) -> i32 {
    let _ = out.flush_python();
    let _ = errors.write_all(stderr);
    match out.flush_python() {
        Ok(()) => status,
        Err(error) => {
            let _ = errors.write_all(unflushed(&error).as_bytes());
            120
        }
    }
}
