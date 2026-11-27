//! The files of the tests of a layout's checks (report_files.py;
//! proposals/layout_in_rust.md, step 16i-10): the reports that their actions
//! wrote and the files that their arguments name, by their paths in the
//! runfiles (`runfile`); where a test writes what it read, for people
//! (`undeclared_outputs`); a report as text, as Python's protobuf writes it
//! (`text`, `write_report`); and the refusal of a report that names no
//! cell (`unnamed`). What their files' lookups raise is Python's class and
//! words (`Raised`), the runfiles found as rules_python's library finds
//! them and a temporary directory made as `tempfile` makes one, by
//! python_runfiles.rs's ports of them. The tests' two programs, reading.py's and
//! answers_reading.py's, use it, and neither contains the other
//! (decisions/verification.md, "The tests of a layout's checks whose
//! verdicts read the PDK's sign-off answers have a program of their own,
//! ..."); its binding, `ledare.signoff._report_files`, report_files.py
//! gives until the tests' programs are Rust (16i-15).
//!
//! A report is written by the descriptors of its own message, which its
//! caller gives, the Python's of its message's files, a program's of those
//! it compiles in: so that the crate holds no report's descriptors, and the
//! program of the tests whose verdicts don't read the PDK's sign-off
//! answers carries none of signoff.proto's (`reading_signoff_imports_test`).
//! The text is the spec's runner's (`reports::text_format`), which its
//! tests hold to Python's protobuf on messages of every kind of field.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buffa::DecodeOptions;
use buffa_descriptor::{DescriptorPool, DynamicMessage};
use python_runfiles::Runfiles;

#[cfg(test)]
#[path = "report_files_tests.rs"]
mod tests;

/// What a function of the crate raised, as Python raised it: its class, by
/// the name that Python's traceback gives it, and its words.
pub type Raised = (&'static str, String);

/// The file at `path`, its path in the runfiles (`runfile`), as
/// report_files.py's `runfile` found it by rules_python's library
/// (python_runfiles.rs's `located`), of the environment's runfiles, as a
/// `Path` keeps it: what the lookup raised, and the FileNotFoundError where
/// the runfiles don't hold it, or the environment names none, as
/// `runfiles.Create` then gives none, of any path.
pub fn runfile(path: &str) -> Result<PathBuf, Raised> {
    runfile_of(&Runfiles::of(|name| std::env::var_os(name)), path)
}

/// `runfile` of `runfiles`.
fn runfile_of(runfiles: &Runfiles, path: &str) -> Result<PathBuf, Raised> {
    let missing = || {
        (
            "FileNotFoundError",
            format!("{path} is not in the runfiles"),
        )
    };
    if matches!(runfiles, Runfiles::Found) {
        return Err(missing());
    }
    python_runfiles::located(runfiles, OsStr::new(path), python_runfiles::MAIN, |_| None)?
        .ok_or_else(missing)
}

/// Where a test writes its report for people (`undeclared_outputs`): its
/// undeclared outputs, else a new directory of the system's temporary
/// ones, as `tempfile.mkdtemp` makes one (python_runfiles.rs's `mkdtemp`), each
/// as a `Path` keeps it; what making it raised.
pub fn undeclared_outputs() -> Result<PathBuf, Raised> {
    undeclared_outputs_of(&|name| std::env::var_os(name), &std::env::current_dir)
}

/// `undeclared_outputs` of the environment's `variable` and the working
/// directory, `cwd`.
fn undeclared_outputs_of(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &dyn Fn() -> std::io::Result<PathBuf>,
) -> Result<PathBuf, Raised> {
    let directory = match variable("TEST_UNDECLARED_OUTPUTS_DIR") {
        Some(directory) if !directory.is_empty() => PathBuf::from(directory),
        _ => python_runfiles::mkdtemp(variable, cwd)?,
    };
    Ok(python_os::pathlib(directory.as_os_str()))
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
