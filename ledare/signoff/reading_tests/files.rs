//! The files of a tests' program, as report_files.py and listing.py read
//! and wrote them, and what reading them raised, of its Python class and
//! words (`Raised`): the reports by their known fields and the descriptors
//! of the program's own, written as textproto, the files that a test's
//! arguments name, netgen's report copied, and the listings' files read
//! as listing.py's reader read them.

use std::io::Write;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, Message};
use listing::{Bytes, Failure, Read, Unread};
use python_os::{fs_repr, os_class, os_error, pathlib};

use crate::command::Arguments;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

/// What the program raised, as the Python raised it: its class, by the
/// name that Python's traceback gives it, and its words. The program
/// writes it as the last line of a traceback and exits 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_string(),
            words: words.into(),
        }
    }

    /// The line that a traceback ends with, `<class>: <words>`, or the class
    /// alone of no words.
    pub fn line(&self) -> String {
        if self.words.is_empty() {
            self.class.clone()
        } else {
            format!("{}: {}", self.class, self.words)
        }
    }
}

impl From<(&'static str, String)> for Raised {
    fn from((class, words): (&'static str, String)) -> Raised {
        Raised::new(class, words)
    }
}

/// The words of `bytes`, a str's code points, which the program's strs,
/// of UTF-8, are.
pub fn words(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether Python raises `class` as an OSError, of its subclasses.
pub fn an_os_error(class: &str) -> bool {
    class == "OSError" || (1..=200).any(|code| os_class(code) == class)
}

/// The file at `rlocation`, as report_files.py's `runfile` gives it.
pub fn runfile(rlocation: &str) -> Result<PathBuf, Raised> {
    report_files::runfile(rlocation).map_err(Raised::from)
}

/// The bytes of the file at `path`, as `Path.read_bytes` reads them.
pub fn bytes_of(path: &Path) -> Result<Vec<u8>, Raised> {
    std::fs::read(path).map_err(|error| os_error(&error, path).into())
}

/// The report of `name`, of the package `ledare`, at `rlocation`, as
/// report_files.py's `read_report` reads it: the FileNotFoundError of one
/// that the runfiles don't hold, the OSError of one that can't be read,
/// protobuf's DecodeError of bytes that aren't one, its fields of a number
/// that it doesn't know or of another wire type than their own unknown,
/// as Python's protobuf reads them (`report_files::known_fields`), and the
/// ValueError of
/// one that names no cell, `cell` reading its cell.
pub fn read_report<M: Message + Default>(
    descriptors: &[u8],
    rlocation: &str,
    name: &str,
    cell: impl Fn(&M) -> &str,
) -> Result<M, Raised> {
    let bytes = bytes_of(&runfile(rlocation)?)?;
    let refused = || {
        Raised::new(
            "google.protobuf.message.DecodeError",
            format!("Error parsing message with type 'ledare.{name}'"),
        )
    };
    // Its known fields, as Python's protobuf reads them: a field of
    // another wire type than its own is unknown, not a refusal.
    let known = report_files::known_fields(descriptors, &format!("ledare.{name}"), &bytes)
        .map_err(|_| refused())?;
    let report: M = DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known)
        .map_err(|_| refused())?;
    if cell(&report).is_empty() {
        return Err(Raised::new(
            "ValueError",
            report_files::unnamed(rlocation, name),
        ));
    }
    Ok(report)
}

/// Writes `report`, of the message `name`, to `path` as textproto, saying
/// where (`write_report`).
pub fn write_report<M: Message>(
    descriptors: &[u8],
    report: &M,
    name: &str,
    path: &Path,
    out: &mut dyn Write,
) -> Result<(), Raised> {
    let text = report_files::text(
        descriptors,
        &format!("ledare.{name}"),
        &report.encode_to_vec(),
    )
    .map_err(|why| Raised::new("ValueError", why))?;
    std::fs::write(path, text).map_err(|error| Raised::from(os_error(&error, path)))?;
    print(out, &format!("Report: {}", path.display()))
}

/// Python's `print(text)` to `out`: the text, then its newline, each a
/// write of its own, as print writes them to `sys.stdout`
/// (`reading::Stdout`), an empty text too.
pub fn print(out: &mut dyn Write, text: &str) -> Result<(), Raised> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .map_err(printed)
}

/// What printing to stdout raised.
pub fn printed(error: std::io::Error) -> Raised {
    os_error_of(&error)
}

/// Python's OSError of `error`, of no file.
pub fn os_error_of(error: &std::io::Error) -> Raised {
    match error.raw_os_error() {
        Some(code) => {
            let words = std::io::Error::from_raw_os_error(code).to_string();
            let words = words.split(" (os error").next().unwrap_or_default();
            Raised::new(os_class(code), format!("[Errno {code}] {words}"))
        }
        None => Raised::new("OSError", error.to_string()),
    }
}

/// The file at `src` copied to `dst`, as `shutil.copyfile` copies it: the
/// SameFileError of one file, the SpecialFileError of a named pipe, and
/// the OSError of each file that can't be opened, the source's first.
pub fn copyfile(src: &Path, dst: &Path) -> Result<(), Raised> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    if let (Ok(a), Ok(b)) = (std::fs::metadata(src), std::fs::metadata(dst))
        && (a.dev(), a.ino()) == (b.dev(), b.ino())
    {
        return Err(Raised::new(
            "shutil.SameFileError",
            format!(
                "PosixPath({}) and PosixPath({}) are the same file",
                fs_repr(src.as_os_str().as_encoded_bytes()),
                fs_repr(dst.as_os_str().as_encoded_bytes())
            ),
        ));
    }
    for path in [src, dst] {
        if std::fs::metadata(path).is_ok_and(|m| m.file_type().is_fifo()) {
            return Err(Raised::new(
                "shutil.SpecialFileError",
                format!("`{}` is a named pipe", path.display()),
            ));
        }
    }
    let bytes = bytes_of(src)?;
    std::fs::write(dst, bytes).map_err(|error| os_error(&error, dst).into())
}

/// The reader of a listing's file at an rlocation, as listing.py's reads
/// it (`_reader`, `_runfile`): its path, as a `Path` keeps it, and its
/// bytes; or, of what the lookup or the read raised, its words where it is
/// an OSError, which listing.py takes, else none, which it lets through.
pub fn reader() -> impl FnMut(&[u8]) -> Result<Read, Unread<Raised>> {
    |rlocation: &[u8]| {
        let unread = |raised: Raised| {
            let words = an_os_error(&raised.class).then(|| raised.words.clone().into_bytes());
            Unread {
                cause: raised,
                words,
            }
        };
        let path = runfile(&words(rlocation)).map_err(unread)?;
        let bytes = bytes_of(&path).map_err(unread)?;
        Ok((path.display().to_string().into_bytes(), bytes))
    }
}

/// What listing.py raised of `failure`: the ValueError of its words, or
/// what the reader raised that isn't an OSError.
pub fn listing_failure(failure: Failure<Raised>) -> Raised {
    match failure {
        Failure::Value(said)
        | Failure::Unreadable { words: said, .. }
        | Failure::Corrupt { words: said, .. } => Raised::new("ValueError", words(&said)),
        Failure::Raised(raised) => raised,
    }
}

/// The arguments as the crates take them, each a str's code points.
pub fn coded<'a>(arguments: &'a [&'a str]) -> Vec<&'a [u8]> {
    arguments.iter().map(|a| a.as_bytes()).collect()
}

/// What the target takes of Ledare's estimates of the check's figures on
/// `pdk` (reading.py's `_taken`, `listing.taken`).
pub fn taken(args: &Arguments, pdk: &str) -> Result<listing::Taken, Raised> {
    listing::taken(
        &coded(&args.all("--declined-estimate")),
        &coded(&args.all("--estimate-override")),
        &coded(&args.all("--estimate-figure")),
        pdk.as_bytes(),
    )
    .map_err(|said| Raised::new("ValueError", words(&said)))
}

/// Prints the problems that fail a check, under `heading`.
pub fn print_problems(
    out: &mut dyn Write,
    heading: &str,
    problems: &[Bytes],
) -> Result<(), Raised> {
    if problems.is_empty() {
        return Ok(());
    }
    print(out, &format!("\n{heading}"))?;
    for problem in problems {
        print(out, &format!("  {}", words(problem)))?;
    }
    Ok(())
}

/// The undeclared outputs, as report_files.py's `undeclared_outputs` gives
/// them.
pub fn undeclared_outputs() -> Result<PathBuf, Raised> {
    report_files::undeclared_outputs()
        .map(|path| pathlib(path.as_os_str()))
        .map_err(Raised::from)
}
