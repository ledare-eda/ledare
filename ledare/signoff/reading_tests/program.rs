//! What the tests' programs share (proposals/layout_in_rust.md, steps 16i-11
//! and 16i-12), reading.py's and answers_reading.py's in Rust, the crate
//! `tests_program`: a command line as argparse reads it (`command`), of a
//! program's parsers, its files of arguments read in place as the sign-off
//! table reads its (the crate `argument_files`); the files that a test reads and
//! writes, and its words (`files`); and its stdout, held and written as
//! CPython 3.12's `sys.stdout` holds and writes it (`Stdout`), and flushed
//! as CPython flushes it when its program ends, before what it raised is
//! written, what fails ignored, then again at exit, a failure there in
//! Python's words, exiting 120. It holds no check, so that an edit of one
//! program's check changes no other program's bytes.

use std::io::Write;
use std::path::PathBuf;

pub mod command;
pub mod files;

use argument_files::expanded;

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;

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

pub fn raised(raised: &files::Raised, stdout: Vec<u8>) -> Ended {
    Ended {
        status: 1,
        stdout,
        stderr: format!("{}\n", raised.line()).into_bytes(),
    }
}

/// A tests' program's command line, `argv` without its name, of the
/// program named `prog` and its Python's parsers, `program`, as
/// ledare/arguments.py's `parse` read it: an argument that isn't UTF-8
/// refused; a bare `@` refused, then each file of arguments found, then
/// read, a line that names another refused; then parsed; and refused of a
/// command that the program doesn't judge, of its own words, `unjudged`.
/// How the program ends where it ends before its command's test.
pub fn command_line(
    prog: &str,
    program: command::Program,
    judged: &[&str],
    unjudged: &dyn Fn(&str) -> String,
    argv: &[std::ffi::OsString],
) -> Result<command::Arguments, Ended> {
    let refuse = |words: String| refused(&command::refused(prog, program, words));
    let mut given = Vec::with_capacity(argv.len());
    for argument in argv {
        match argument.to_str() {
            Some(text) => given.push(text.to_string()),
            None => {
                return Err(refuse(format!(
                    "an argument isn't UTF-8: {}",
                    python_os::fs_words(argument.as_encoded_bytes())
                )));
            }
        }
    }
    if given.iter().any(|argument| argument == "@") {
        return Err(refuse(
            "@ names no file of arguments: give its path, @<rlocation>".to_string(),
        ));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for argument in &given {
        if let Some(rlocation) = argument.strip_prefix('@') {
            match report_files::runfile(rlocation) {
                Ok(path) => files.push((rlocation.to_string(), path)),
                Err(error) => return Err(raised(&error.into(), Vec::new())),
            }
        }
    }
    let find = |rlocation: &str| {
        files
            .iter()
            .find(|(named, _)| named == rlocation)
            .map(|(_, path)| path.clone())
    };
    let arguments = expanded(&given, &find).map_err(refuse)?;
    if let Some(nested) = arguments.iter().find(|argument| argument.starts_with('@')) {
        return Err(refuse(format!(
            "{nested}: a file of arguments names no other in this program"
        )));
    }
    let args = command::parse(prog, program, &arguments).map_err(|refusal| refused(&refusal))?;
    if !judged.contains(&args.command.as_str()) {
        return Err(refuse(unjudged(&args.command)));
    }
    Ok(args)
}

/// How a test ends of its verdict: 0 where it passes, else 1, and of what
/// it raised, 1 with its error, after what it printed.
pub fn ended(judged: Result<bool, files::Raised>, stdout: Vec<u8>) -> Ended {
    match judged {
        Ok(passed) => Ended {
            status: if passed { 0 } else { 1 },
            stdout,
            stderr: Vec::new(),
        },
        Err(error) => raised(&error, stdout),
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

/// Each `write_all` a write of the wrapper's, as `files::print` makes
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
    files::os_error_of(error).line()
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

/// A tests' program on its arguments, printing to the stdout that it's
/// given: its exit status, and what it writes to stderr (`run_into`).
pub type RunInto = fn(&[std::ffi::OsString], &mut dyn Write) -> (i32, Vec<u8>);

/// A tests' program on the process's arguments, `argv` without its name,
/// that `run_into` runs, of an environment that CPython would start of
/// (`startup_of`): its stdout held as `sys.stdout` holds it
/// (`Stdout`), flushed when it ends, what fails ignored (`flush_io`), then
/// what it raised written to stderr, then flushed again as Python's
/// finalization flushes it, and of a failure there, Python's words, and the
/// status 120. Its exit status.
pub fn main_with(argv: &[std::ffi::OsString], run_into: RunInto) -> i32 {
    use std::os::unix::ffi::OsStrExt;
    let variable = |name: &str| std::env::var_os(name).map(|value| value.as_bytes().to_vec());
    if let Err((status, said)) = startup_of(&variable, stdout_encoding) {
        let _ = std::io::stderr().write_all(said.as_bytes());
        return status;
    }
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

/// Whether `name`, a codec's name, is UTF-8's, as Python's codecs look it
/// up: its letters and digits, each other run of characters but a `.` one
/// `_`, lower-cased (`encodings.normalize_encoding`), `utf_8` or one of its
/// aliases.
pub fn is_utf8(name: &str) -> bool {
    let mut normal = String::new();
    let mut gap = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            if gap && !normal.is_empty() {
                normal.push('_');
            }
            gap = false;
            normal.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    matches!(
        normal.as_str(),
        "utf_8" | "u8" | "utf" | "utf8" | "utf8_ucs2" | "utf8_ucs4" | "cp65001"
    )
}

/// What Python 3.12's stdout would be encoded as, of the environment
/// (`env`) and the locale, as CPython works it out, refused where it isn't
/// UTF-8, which alone this program writes (a departure, as a refusal):
/// `PYTHONIOENCODING`'s encoding where it names one; else UTF-8 where
/// `PYTHONUTF8` is 1, or where it isn't 0 and the LC_CTYPE locale
/// (`ctype`) is C or POSIX, which UTF-8 mode takes; else, of a C or POSIX
/// locale that `PYTHONCOERCECLOCALE` doesn't forbid coercing, UTF-8 where
/// the coercion finds a UTF-8 locale (`coerced`); else the locale's
/// codeset (`codeset`). A `PYTHONUTF8` of another value, which Python
/// refuses to start of, refused too.
pub fn stdout_encoding_of(
    env: &dyn Fn(&str) -> Option<String>,
    ctype: &dyn Fn() -> String,
    coerced: &dyn Fn() -> bool,
    codeset: &dyn Fn() -> String,
) -> Result<(), String> {
    let refused = |encoding: &str, source: &str| {
        Err(format!(
            "this program writes its stdout as UTF-8 alone, where Python's would be \
             {encoding} ({source}): give it a UTF-8 locale, or PYTHONIOENCODING=utf-8"
        ))
    };
    if let Some(given) = env("PYTHONIOENCODING").filter(|given| !given.is_empty()) {
        let encoding = given.split(':').next().unwrap_or_default();
        if !encoding.is_empty() {
            return if is_utf8(encoding) {
                Ok(())
            } else {
                refused(encoding, &format!("PYTHONIOENCODING={given}"))
            };
        }
    }
    let utf8_mode = match env("PYTHONUTF8").as_deref() {
        None | Some("") => None,
        Some("1") => Some(true),
        Some("0") => Some(false),
        Some(other) => {
            return Err(format!(
                "PYTHONUTF8={other} isn't 0 or 1, which Python refuses to start of"
            ));
        }
    };
    if utf8_mode == Some(true) {
        return Ok(());
    }
    let locale = ctype();
    let legacy = locale == "C" || locale == "POSIX";
    if legacy && utf8_mode.is_none() {
        return Ok(());
    }
    if legacy && env("PYTHONCOERCECLOCALE").as_deref() != Some("0") && coerced() {
        return Ok(());
    }
    let found = codeset();
    if is_utf8(&found) {
        Ok(())
    } else {
        refused(&found, &format!("the locale {locale}"))
    }
}

/// `stdout_encoding_of` of the process's environment and locale, the
/// locale set as Python sets it (`setlocale(LC_CTYPE, "")`) and restored
/// after.
pub fn stdout_encoding() -> Result<(), String> {
    use std::ffi::{CStr, CString};
    let env = |name: &str| std::env::var(name).ok();
    // SAFETY: setlocale of a NUL-ended name, or of none to ask the current
    // one, and nl_langinfo, each read before the next call, on the
    // program's one thread before it runs anything.
    unsafe {
        let current = |category| {
            let found = libc::setlocale(category, std::ptr::null());
            (!found.is_null()).then(|| CStr::from_ptr(found).to_owned())
        };
        let saved = current(libc::LC_CTYPE);
        libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
        let ctype = || {
            current(libc::LC_CTYPE)
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let coerced = || {
            ["C.UTF-8", "C.utf8", "UTF-8"].iter().any(|name| {
                let name = CString::new(*name).unwrap_or_default();
                !libc::setlocale(libc::LC_CTYPE, name.as_ptr()).is_null()
            })
        };
        let codeset = || {
            let found = libc::nl_langinfo(libc::CODESET);
            if found.is_null() {
                String::new()
            } else {
                CStr::from_ptr(found).to_string_lossy().into_owned()
            }
        };
        let found = stdout_encoding_of(&env, &ctype, &coerced, &codeset);
        if let Some(saved) = saved {
            libc::setlocale(libc::LC_CTYPE, saved.as_ptr());
        }
        found
    }
}

/// The C library's `isspace` of the C locale, which `strtol` skips.
fn c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Python 3.12's limit of the digits that `int` reads of a str,
/// `sys.get_int_max_str_digits()`, 0 for none, of `PYTHONINTMAXSTRDIGITS`'s
/// value, `given`, as CPython reads it when it starts
/// (`config_init_int_max_str_digits`, `_Py_str_to_int`): unset or empty,
/// 4300; else a C `int` as `strtol` reads it in base 10, after spaces and
/// of a sign, nothing after its digits, of 0 or at least 640. Else Python
/// refuses to start of it (`startup_of`).
pub fn int_max_str_digits_of(given: Option<&[u8]>) -> Option<usize> {
    let Some(given) = given.filter(|given| !given.is_empty()) else {
        return Some(signoff_items::DEFAULT_MAX_DIGITS);
    };
    let refused = || None;
    let start = given
        .iter()
        .position(|&b| !c_space(b))
        .unwrap_or(given.len());
    let rest = &given[start..];
    let (negative, digits) = match rest.split_first() {
        Some((b'-', digits)) => (true, digits),
        Some((b'+', digits)) => (false, digits),
        _ => (false, rest),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return refused();
    }
    let mut value: i64 = 0;
    for &digit in digits {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
    }
    let value = if negative { -value } else { value };
    match usize::try_from(value) {
        Ok(limit) if limit == 0 || (640..=i32::MAX as usize).contains(&limit) => Some(limit),
        _ => refused(),
    }
}

/// What CPython 3.12 writes to stderr of a `PYTHONUTF8` that it refuses to
/// start of, exiting 1 (`preconfig_init_utf8_mode`).
pub const UTF8_MODE_REFUSED: &str = "Fatal Python error: preconfig_init_utf8_mode: invalid \
                                     PYTHONUTF8 environment variable value\nPython runtime \
                                     state: preinitializing\n\n";

/// What CPython 3.12 writes to stderr of a `PYTHONINTMAXSTRDIGITS` that it
/// refuses to start of, exiting 1 (`config_init_int_max_str_digits`).
pub const DIGITS_REFUSED: &str = "Fatal Python error: config_init_int_max_str_digits: \
                                  PYTHONINTMAXSTRDIGITS: invalid limit; must be >= 640 or 0 \
                                  for unlimited.\nPython runtime state: preinitialized\n\n";

/// Whether a tests' program starts of the environment, `variable` giving
/// each variable's bytes, as CPython 3.12 starts, in its order: a
/// `PYTHONUTF8` but empty, 0 or 1 refused as CPython refuses it, exiting 1,
/// in its words (`UTF8_MODE_REFUSED`); then a `PYTHONINTMAXSTRDIGITS` that
/// it refuses (`int_max_str_digits_of`, `DIGITS_REFUSED`); then a stdout
/// that Python's wouldn't encode as UTF-8 (`encoding`, `stdout_encoding`),
/// which this program refuses, exiting 2 (a departure, as a refusal). Each
/// refusal its status and what it writes to stderr.
pub fn startup_of(
    variable: &dyn Fn(&str) -> Option<Vec<u8>>,
    encoding: impl FnOnce() -> Result<(), String>,
) -> Result<(), (i32, String)> {
    if variable("PYTHONUTF8").is_some_and(|mode| !matches!(mode.as_slice(), b"" | b"0" | b"1")) {
        return Err((1, UTF8_MODE_REFUSED.to_string()));
    }
    if int_max_str_digits_of(variable("PYTHONINTMAXSTRDIGITS").as_deref()).is_none() {
        return Err((1, DIGITS_REFUSED.to_string()));
    }
    encoding().map_err(|words| (2, format!("error: {words}\n")))
}

/// `int_max_str_digits_of` of the process's environment.
fn int_max_str_digits_given() -> Option<usize> {
    use std::os::unix::ffi::OsStrExt;
    int_max_str_digits_of(
        std::env::var_os("PYTHONINTMAXSTRDIGITS")
            .as_deref()
            .map(std::ffi::OsStr::as_bytes),
    )
}

/// Python's limit of the digits that `int` reads of a str, of the
/// process's environment (`int_max_str_digits_of`): of a value that Python
/// refuses to start of, which `main_with` refuses before the program runs,
/// the default.
pub fn int_max_str_digits() -> usize {
    int_max_str_digits_given().unwrap_or(signoff_items::DEFAULT_MAX_DIGITS)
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
