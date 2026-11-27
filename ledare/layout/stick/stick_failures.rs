//! stick_layout's failures, as ledare/layout/stick/stick_layout.py's steps
//! failed and its `main` printed them, which the programs that take its
//! place fail and print alike (proposals/layout_in_rust.md, steps 6 and
//! 8c): the drawing program, its `draw` step's (ledare/layout/draw), and
//! `stick_steps`, its declarations and expansion steps' (stick_steps.rs).
//!
//! A failure is a `SystemExit`'s words alone; a ValueError or a LayoutError
//! after the banner that names the block, its PDK, what it can't be drawn
//! from and the step (`banner`); or an error that the Python didn't catch,
//! which ended it in a traceback, as the input that failed, the error's
//! class and its words (`Raised`). Each exits 1. Beside them, what every
//! step reads as the Python read it, each refusal of it in its words: a
//! file's bytes, a message decoded from them, the diagram that `--diagram`
//! names (a directory's derived source) and the header of the parameters'
//! text.
//!
//! Each path is opened as `pathlib` holds it (`python_text::path`), and
//! each written as the Python wrote it, a `Path`'s as `pathlib` writes it,
//! each byte of no UTF-8 as its lone surrogate.

use buffa::{DecodeOptions, Message, MessageName};
use part_rust_proto::ledare::stick::Part;
use python_text::{decode_error, path as python_path, printed, printed_os, repr};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use stick_arguments::{Arguments, Refused};

#[cfg(test)]
#[path = "stick_failures_tests.rs"]
mod tests;

/// Why a program doesn't run its step, as the Python's step failed: its
/// `SystemExit`, whose words it printed alone; a ValueError or a
/// LayoutError, which its `main` printed after its banner; or an error that
/// it didn't catch, which ended it with a traceback, here the input that
/// failed, the error's class and its words, each part apart (`Raised`) or,
/// of an error that no part names, its words whole (`Unread`). Each exits 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Exit(String),
    Refused(String),
    Unread(String),
    Raised(Box<Raised>),
}

/// An error that the Python's step didn't catch, each part apart, as a
/// caller in a tool's process raises it again (draw_failure.proto, Sol's
/// review of !1379): what it failed of, `at`, the input's path as
/// `pathlib` holds it or the program's; its class, as Python names it; its
/// words, as its `str()` gives them, a KeyError's its key's repr; and an
/// OSError's errno, strerror and filename, as `open` raised it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Raised {
    pub at: Vec<u8>,
    pub class: String,
    pub words: String,
    pub errno: Option<i32>,
    pub strerror: Option<String>,
    pub filename: Option<Vec<u8>>,
}

impl Failure {
    /// Its words, as a program prints them: a SystemExit's alone, a
    /// refusal's without the banner, and a raised error's after the
    /// program's name (`draw: `, `stick_steps: `).
    pub fn said(&self) -> String {
        match self {
            Failure::Exit(words) | Failure::Refused(words) | Failure::Unread(words) => {
                words.clone()
            }
            Failure::Raised(raised) => raised.said(),
        }
    }
}

impl Raised {
    /// The error of `class` and `words` of what it failed of, `at`.
    pub fn new(at: impl Into<Vec<u8>>, class: impl Into<String>, words: impl Into<String>) -> Self {
        Raised {
            at: at.into(),
            class: class.into(),
            words: words.into(),
            ..Raised::default()
        }
    }

    /// Its words as the step's traceback ended, which the program prints:
    /// `<at>: <class>: <str()>`, or `<class>: <str()>` of no `at`.
    pub fn said(&self) -> String {
        if self.at.is_empty() {
            return format!("{}: {}", self.class, self.words);
        }
        format!("{}: {}: {}", printed(&self.at), self.class, self.words)
    }
}

/// The error of `class` and `words` that the Python's step raised of
/// what it failed of, `at`, and didn't catch: a traceback, which a caller
/// in a tool's process raises again of its class (Sol's second re-check of
/// !1379).
pub fn raised(
    at: impl Into<Vec<u8>>,
    class: impl Into<String>,
    words: impl Into<String>,
) -> Failure {
    Failure::Raised(Box::new(Raised::new(at, class, words)))
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Failure {
        match refused {
            Refused::Usage(words) | Refused::Step(words) | Refused::Exit(words) => {
                Failure::Exit(words)
            }
        }
    }
}

/// The input `given` that ended the Python in a traceback of `class`: its
/// path, as `pathlib` holds it, the class and its words, `detail`, as the
/// error's `str()` gives them: a KeyError's the repr of the words that it
/// was made of, as `KeyError(words)` gives its key's.
pub fn unread(given: &OsStr, class: &str, detail: impl std::fmt::Display) -> Failure {
    let detail = detail.to_string();
    let words = if class == "KeyError" {
        repr(detail.as_bytes())
    } else {
        detail
    };
    Failure::Raised(Box::new(Raised::new(
        python_path(given).as_bytes(),
        class,
        words,
    )))
}

/// The input `given` that ended the Python in an OSError of `error`, at the
/// file `path`: of its class by its errno, in its words, `[Errno <n>]
/// <strerror>: '<path>'`, its path as `pathlib` holds it; and of a file
/// that the step writes, `given` and `path` both its flag's.
pub fn os_unread(given: &OsStr, path: &OsStr, error: &std::io::Error) -> Failure {
    let named = python_path(path);
    let Some(errno) = error.raw_os_error() else {
        return unread(given, os_error(error), error);
    };
    let said = std::io::Error::from_raw_os_error(errno).to_string();
    let strerror = said
        .strip_suffix(&format!(" (os error {errno})"))
        .unwrap_or(&said)
        .to_string();
    Failure::Raised(Box::new(Raised {
        errno: Some(errno),
        filename: Some(named.as_bytes().to_vec()),
        words: format!("[Errno {errno}] {strerror}: {}", repr(named.as_bytes())),
        strerror: Some(strerror),
        ..Raised::new(python_path(given).as_bytes(), os_error(error), "")
    }))
}

/// The diagram, or the script, that the step draws from: its file, a
/// directory's derived source for the block's own layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Diagram(PathBuf),
    Script(PathBuf),
}

impl Source {
    /// Its path, as `pathlib` holds it.
    pub fn path(&self) -> &Path {
        match self {
            Source::Diagram(path) | Source::Script(path) => path,
        }
    }

    /// Its file's name, as `Path.name` gives it.
    pub fn name(&self) -> String {
        printed_os(&python_text::name(self.path().as_os_str()))
    }

    /// What it is, in an error's words.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Diagram(_) => "stick diagram",
            Source::Script(_) => "procedural layout",
        }
    }
}

/// The class of the OSError that Python raised of `error`, by its errno, as
/// its `OSError` picks a subclass of Linux's errnos (PEP 3151).
fn os_error(error: &std::io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(2) => "FileNotFoundError",
        Some(20) => "NotADirectoryError",
        Some(21) => "IsADirectoryError",
        Some(1 | 13) => "PermissionError",
        Some(17) => "FileExistsError",
        Some(3) => "ProcessLookupError",
        Some(4) => "InterruptedError",
        Some(10) => "ChildProcessError",
        Some(11 | 114 | 115) => "BlockingIOError",
        Some(32 | 108) => "BrokenPipeError",
        Some(103) => "ConnectionAbortedError",
        Some(104) => "ConnectionResetError",
        Some(110) => "TimeoutError",
        Some(111) => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// The bytes of the file `given`, `Path(given).read_bytes()`.
pub fn read_bytes(given: &OsStr) -> Result<Vec<u8>, Failure> {
    std::fs::read(python_path(given)).map_err(|error| os_unread(given, given, &error))
}

/// `bytes` decoded as protobuf decodes them, to its depth, with no bound
/// of buffa's own on their unknown fields or elements (as `Tree::decoded`).
pub fn decode<M: Message>(bytes: &[u8]) -> Result<M, buffa::DecodeError> {
    DecodeOptions::new()
        .with_recursion_limit(100)
        .with_unknown_field_limit(usize::MAX)
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
}

/// The message in the file `given`, `M.FromString(Path(given).read_bytes())`:
/// refused in protobuf's DecodeError's words, of the message's type.
pub fn decoded<M: Message + MessageName>(given: &OsStr) -> Result<M, Failure> {
    decode(&read_bytes(given)?).map_err(|_| undecoded(given, M::FULL_NAME))
}

/// The input `given` that protobuf refused to decode as the message `name`,
/// in its DecodeError's words.
pub fn undecoded(given: &OsStr, name: &str) -> Failure {
    unread(
        given,
        "DecodeError",
        format!("Error parsing message with type '{name}'"),
    )
}

/// The diagram that `--diagram` names: the file, or, of the block's own
/// layout, the directory of its derived source, which holds it alone
/// (`diagram.derived_source`): its one file, of the directory's entries
/// sorted; a directory of more or none refused in its words, which the
/// Python's `main` named again in its handler and so ended in a
/// traceback.
pub fn diagram_of(given: &OsStr) -> Result<PathBuf, Failure> {
    let at = PathBuf::from(python_path(given));
    if !is_dir(given, &at)? {
        return Ok(at);
    }
    let unlisted = |error: std::io::Error| os_unread(given, given, &error);
    // Each entry as `Path.iterdir` gives it, `at / name`, of which the
    // current directory's is its name alone, as `Path(".") / name` is.
    let joined = |name: &OsStr| {
        if at == Path::new(".") {
            PathBuf::from(name)
        } else {
            at.join(name)
        }
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(&at)
        .map_err(unlisted)?
        .map(|entry| entry.map(|entry| joined(&entry.file_name())))
        .collect::<Result<_, _>>()
        .map_err(unlisted)?;
    // Sorted as `sorted` sorts Paths: by their parts' strs, whose bytes'
    // order, of one directory's names, is theirs.
    found.sort();
    if found.len() != 1 {
        return Err(unread(
            given,
            "ValueError",
            format!(
                "{}: the block's own layout's derived source is its one file, not {}",
                printed_os(&python_path(given)),
                found.len()
            ),
        ));
    }
    Ok(found.remove(0))
}

/// Whether the file `path`, which `given` named, is a directory, as
/// pathlib's `is_dir` answers: of a missing file, a file in the path's
/// middle, a bad descriptor or a loop, no, as it ignores them; of any other
/// error of its stat, that OSError, as it raised it, which ended the
/// Python's step in a traceback (Sol's review of !1455).
pub fn is_dir(given: &OsStr, path: &Path) -> Result<bool, Failure> {
    match std::fs::metadata(path) {
        Ok(found) => Ok(found.is_dir()),
        Err(error) if matches!(error.raw_os_error(), Some(2 | 9 | 20 | 40)) => Ok(false),
        Err(error) => Err(os_unread(given, path.as_os_str(), &error)),
    }
}

/// What CPython 3.12 writes to stderr where its shutdown can't flush
/// stdout, of `error`, before it exits 120 (`flush_std_files`).
pub fn unflushed(error: &std::io::Error) -> String {
    format!(
        "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>\n{}\n",
        os_line(error)
    )
}

/// Python's OSError of `error`, of no file, as a traceback's last line
/// gives it: its class, by its errno, and `[Errno <n>] <strerror>`.
pub fn os_line(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(errno) => {
            let said = std::io::Error::from_raw_os_error(errno).to_string();
            let strerror = said
                .strip_suffix(&format!(" (os error {errno})"))
                .unwrap_or(&said);
            format!("{}: [Errno {errno}] {strerror}", os_error(error))
        }
        None => format!("{}: {error}", os_error(error)),
    }
}

/// The full name of the parameters' message, from the header of their
/// text, the file `given`, which `named` names in a refusal
/// (`diagram.message_of`): refused where the text isn't UTF-8, in the
/// UnicodeDecodeError's words, or has no header.
pub fn header(given: &OsStr, named: &str) -> Result<String, Failure> {
    let bytes = read_bytes(given)?;
    if let Some(words) = decode_error(&bytes) {
        return Err(Failure::Refused(words));
    }
    let text = String::from_utf8(bytes).map_err(|error| unread(given, "ValueError", error))?;
    stated_parameters::message_of(&text, named).map_err(Failure::Refused)
}

/// `stick_layout`'s `main`'s words for a refusal of its step, `words`: the
/// block, its PDK, what it can't be drawn from, its subcell, its own layout
/// apart from its subcells, or its diagram's or script's file, which it
/// named again as `run` had read them, and the step.
pub fn banner(arguments: &Arguments, words: &str) -> String {
    let script = arguments.script();
    let kind = if script {
        "procedural layout"
    } else {
        "stick diagram"
    };
    // Read again as the step read it (`decode`), of no bound of buffa's own.
    let part = arguments.get("--part").and_then(|path| {
        let bytes = std::fs::read(python_path(path)).ok()?;
        decode::<Part>(&bytes).ok()
    });
    let source = if script {
        Source::Script(python_path(arguments.get("--script").unwrap_or_default()).into())
    } else {
        let given = arguments.get("--diagram").unwrap_or_default();
        Source::Diagram(diagram_of(given).unwrap_or_else(|_| python_path(given).into()))
    };
    let file = source.name();
    let what = match part {
        Some(part) => format!("its {kind}'s subcell {}", part.name),
        None if file == "layout" => format!("its {kind}'s own layout, apart from its subcells"),
        None => format!("its {kind}, {file}"),
    };
    format!(
        "The layout of {} on {} can't be drawn from {what} (step {}): nothing that reads the \
         layout can be built until it can.\n{words}",
        arguments.printed("--block"),
        arguments.printed("--pdk"),
        printed(arguments.step()),
    )
}
