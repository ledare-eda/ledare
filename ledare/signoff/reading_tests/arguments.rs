//! What a block's arguments say it takes of Ledare's estimates, its own
//! figures for its devices' transients and the checks that its listings
//! and its children's opt out of (`reading arguments`;
//! proposals/layout_in_rust.md, step 16i-14), read as listing.py's
//! `declined`, `overridden`, `transient_figures`, `listed` and
//! `listed_children` read them, for the Python that reads them, the
//! qualification table, the sweep and the children test, which run this
//! program as a process (Decided 18):
//!
//! ```text
//! reading arguments --out=<path> [--in=<path>]
//!     [--declined-estimate=<estimate>|<why> ...]
//!     [--estimate-override=<pdk>|<estimate>|<why> ...]
//!     [--transient-figure=<pdk>|<class>|<peak>|<duty>|<why> ...]
//!     [--check=<check> ...] [--listed=<check>|<rlocation> ...]
//!     [--listed-child=<target>|<check>|<rlocation> ...]
//! ```
//!
//! An `--in` a file of the arguments, a `GivenArguments`, given alone,
//! once, and with no option's value beside it (`alone`), each value a
//! str's code points, so that a value may be longer than a command line
//! holds, or hold a NUL, which none may, or a lone surrogate, which
//! listing.py read as any other code point (`Values`); a listing's path the
//! OS's bytes of its code points, as `os.fsencode` makes them. What it
//! writes holds code points too. Each kind in the order that its arguments give
//! it, written to `--out` as a `ListingArguments` (listing_arguments.proto);
//! a refusal listing.py's, in its class and words, written there too, with
//! the exception that listing.py raised it from, where it did, as well as
//! to stderr, so that a caller raises it as listing.py did, of whatever
//! lines.

use std::io::Write;
use std::path::Path;

use buffa::Message;
use listing::{Bytes, Failure, Unread};
use listing_arguments_rust_proto::ledare::{
    ChildOptedOut, DeclinedEstimate, GivenArguments, GivenTransientFigure, ListingArguments,
    OptedOut, OverriddenEstimate, Refusal,
};
use tests_program::command::{Arguments, Option_, Program};
use tests_program::files::{Raised, an_os_error, os_error_of, words};

#[cfg(test)]
#[path = "arguments_tests.rs"]
mod tests;

/// The mode's command, which reading.py has none of.
pub const COMMAND: &str = "arguments";

/// The mode's parser, apart from reading.py's.
pub const ARGUMENTS: Program = Program {
    commands: &[COMMAND],
    options,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::help(),
        Option_::stored("--out", true),
        Option_::appended("--in"),
        Option_::appended("--declined-estimate"),
        Option_::appended("--estimate-override"),
        Option_::appended("--transient-figure"),
        Option_::appended("--check"),
        Option_::appended("--listed"),
        Option_::appended("--listed-child"),
    ]
}

/// What the mode refused: listing.py's exception, its class and its words,
/// a str's code points, and what it raised it from, where it did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub class: String,
    pub words: Bytes,
    pub cause: Option<Box<Cause>>,
}

/// What listing.py raised a refusal from: an OSError, of its errno, its
/// words and its file where the read gave them, as `OSError(errno,
/// strerror, filename)` makes it, else of its words alone; or protobuf's
/// DecodeError.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cause {
    pub class: String,
    pub words: Bytes,
    pub errno: Option<i32>,
    pub strerror: String,
    pub filename: Option<Bytes>,
}

impl Cause {
    fn of(raised: Raised) -> Box<Cause> {
        Box::new(Cause {
            class: raised.class,
            words: raised.words.into_bytes(),
            errno: None,
            strerror: String::new(),
            filename: None,
        })
    }
}

impl Refused {
    fn of(raised: Raised) -> Refused {
        Refused {
            class: raised.class,
            words: raised.words.into_bytes(),
            cause: None,
        }
    }
}

/// listing.py's ValueError of `said`.
fn refused(said: &[u8], cause: Option<Box<Cause>>) -> Refused {
    Refused {
        class: "ValueError".into(),
        words: said.to_vec(),
        cause,
    }
}

/// What listing.py raised of `failure`, as its `_raised` raised it: the
/// ValueError of its words, of a listing that couldn't be read from the
/// reader's OSError, of one that doesn't decode from protobuf's
/// DecodeError; or what the reader raised that isn't an OSError.
fn failed(failure: Failure<Box<Cause>>) -> Refused {
    match failure {
        Failure::Value(said) => refused(&said, None),
        Failure::Unreadable { words, cause, .. } => refused(&words, Some(cause)),
        Failure::Corrupt { words, decode, .. } => refused(
            &words,
            Some(Cause::of(Raised::new(
                "google.protobuf.message.DecodeError",
                decode,
            ))),
        ),
        Failure::Raised(cause) => Refused {
            class: cause.class.clone(),
            words: cause.words.clone(),
            cause: None,
        },
    }
}

/// `code_points`, a str's, as the OS's bytes, as `os.fsencode` makes them
/// of a UTF-8 file system: each code point's UTF-8, but a surrogate of
/// U+DC80 to U+DCFF the byte that it escapes; else the position of the
/// first other surrogate, which no OS's path holds, and the surrogate.
fn fs_bytes(code_points: &[u8]) -> Result<Vec<u8>, (usize, u32)> {
    let mut found = Vec::with_capacity(code_points.len());
    for (at, point) in listing::code_points(code_points).into_iter().enumerate() {
        match char::from_u32(point) {
            Some(c) => found.extend(c.to_string().as_bytes()),
            None if (0xDC80..=0xDCFF).contains(&point) => found.push((point - 0xDC00) as u8),
            None => return Err((at, point)),
        }
    }
    Ok(found)
}

/// The str's code points of the OS's `bytes`, as `os.fsdecode` decodes
/// them: UTF-8, each byte that isn't the surrogate that escapes it.
fn fs_code_points(bytes: &[u8]) -> Bytes {
    let mut found = Vec::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        found.extend(chunk.valid().as_bytes());
        for &byte in chunk.invalid() {
            let point = 0xDC00 + u32::from(byte);
            found.extend([
                0xE0 | (point >> 12) as u8,
                0x80 | ((point >> 6) & 0x3F) as u8,
                0x80 | (point & 0x3F) as u8,
            ]);
        }
    }
    found
}

/// The reader of a listing's file at an rlocation, a str's code points, as
/// listing.py's reads it (`_reader`, `_runfile`): its path found by the
/// runfiles as rules_python's library finds it, of the OS's bytes of the
/// rlocation (`fs_bytes`), else the FileNotFoundError of one that the
/// runfiles don't hold; then read, of what the read raised its errno, its
/// words and its file, as `Path.read_bytes` raised it. Of an rlocation of a
/// surrogate that escapes no byte, the runfiles' refusal of a path that isn't
/// normalized, else the FileNotFoundError, as `Path.exists` finds no file of
/// a path that doesn't encode.
fn read_listing(rlocation: &[u8]) -> Result<listing::Read, Unread<Box<Cause>>> {
    use std::os::unix::ffi::OsStrExt;
    let unread = |cause: Box<Cause>| {
        let words = an_os_error(&cause.class).then(|| cause.words.clone());
        Unread { cause, words }
    };
    let missing = || {
        let mut cause = Cause::of(Raised::new("FileNotFoundError", ""));
        cause.words = [rlocation, b" is not in the runfiles"].concat();
        unread(cause)
    };
    let runfiles = python_runfiles::Runfiles::of(|name| std::env::var_os(name));
    let fs = match fs_bytes(rlocation) {
        Ok(fs) => fs,
        Err(_) => {
            // A surrogate that escapes no byte, which no OS's path holds:
            // the runfiles' checks of it, which read its ASCII alone, of its
            // code points, a refusal's words its str's; then no file, as
            // `Path.exists` finds none of a path that doesn't encode.
            let checked = python_runfiles::located(
                &runfiles,
                std::ffi::OsStr::from_bytes(rlocation),
                python_runfiles::MAIN,
                |_| None,
            );
            return Err(match checked {
                Err((class, said)) => {
                    let mut cause = Cause::of(Raised::new(class, said.clone()));
                    if let Some(at) = said.find(": \"").filter(|_| said.starts_with("path is ")) {
                        cause.words = [&said.as_bytes()[..at + 3], rlocation, b"\""].concat();
                    }
                    unread(cause)
                }
                Ok(_) => missing(),
            });
        }
    };
    let located = python_runfiles::located(
        &runfiles,
        std::ffi::OsStr::from_bytes(&fs),
        python_runfiles::MAIN,
        |_| None,
    )
    .map_err(|raised| unread(Cause::of(Raised::from(raised))))?;
    let Some(path) = located else {
        return Err(missing());
    };
    let bytes = std::fs::read(&path).map_err(|error| {
        let (class, said) = python_os::os_error(&error, &path);
        let strerror = os_error_of(&error).words;
        let strerror = strerror
            .split_once("] ")
            .map_or(strerror.as_str(), |(_, after)| after)
            .to_string();
        unread(Box::new(Cause {
            class: class.into(),
            words: said.into_bytes(),
            errno: error.raw_os_error(),
            strerror,
            filename: Some(path.as_os_str().as_bytes().to_vec()),
        }))
    })?;
    Ok((fs_code_points(path.as_os_str().as_bytes()), bytes))
}

/// Why the command line is refused of an `--in`, which the helper gives
/// alone: given twice, or beside an option's value; none of another.
pub fn alone(args: &Arguments) -> Option<String> {
    let given = args.all("--in").len();
    if given > 1 {
        return Some(format!("--in given {given} times, where it takes one file"));
    }
    let beside = [
        "--declined-estimate",
        "--estimate-override",
        "--transient-figure",
        "--check",
        "--listed",
        "--listed-child",
    ]
    .into_iter()
    .find(|option| !args.all(option).is_empty());
    match beside {
        Some(option) if given == 1 => Some(format!(
            "--in given beside {option}, where its file gives every value"
        )),
        _ => None,
    }
}

/// The values of each option: the command line's, or, of an `--in`, which
/// `alone` gives no value beside, the file's, each a str's code points.
struct Values<'a> {
    args: &'a Arguments,
    given: GivenArguments,
}

impl Values<'_> {
    fn all(&self, option: &str) -> Vec<Bytes> {
        let mut found: Vec<Bytes> = self
            .args
            .all(option)
            .iter()
            .map(|value| value.as_bytes().to_vec())
            .collect();
        found.extend(
            self.given
                .arguments
                .iter()
                .filter(|given| given.option == option)
                .map(|given| given.value.clone()),
        );
        found
    }
}

/// `values` as the crates take them.
fn slices(values: &[Bytes]) -> Vec<&[u8]> {
    values.iter().map(Vec::as_slice).collect()
}

/// The `--in` file's arguments, none of no file: what reading it raised, as
/// `Path.read_bytes` and protobuf's `FromString` raise it.
fn given(args: &Arguments) -> Result<GivenArguments, Refused> {
    let Some(path) = args.all("--in").last().copied() else {
        return Ok(GivenArguments::default());
    };
    let path = Path::new(path);
    let bytes = std::fs::read(path)
        .map_err(|error| Refused::of(Raised::from(python_os::os_error(&error, path))))?;
    buffa::DecodeOptions::new()
        .decode_from_slice(&bytes)
        .map_err(|_| {
            Refused::of(Raised::new(
                "google.protobuf.message.DecodeError",
                "Error parsing message with type 'ledare.GivenArguments'",
            ))
        })
}

/// What `args` say, as listing.rs reads each kind: the declines, the
/// overrides, the figures, the listings' opt-outs, then the children's, each
/// kind refused before the next is read, as the Python reads them one call
/// at a time.
pub fn read(args: &Arguments) -> Result<ListingArguments, Refused> {
    let values = Values {
        args,
        given: given(args)?,
    };
    let declined = listing::declined(&slices(&values.all("--declined-estimate")))
        .map_err(|said| refused(&said, None))?;
    let overridden = listing::overridden(&slices(&values.all("--estimate-override")))
        .map_err(|said| refused(&said, None))?;
    let figures = listing::transient_figures(&slices(&values.all("--transient-figure")))
        .map_err(|said| refused(&said, None))?;
    let checks: Vec<String> = values.all("--check").iter().map(|c| words(c)).collect();
    let checks: Vec<&str> = checks.iter().map(String::as_str).collect();
    let mut read = read_listing;
    let (_, opted_out) =
        listing::listed(&slices(&values.all("--listed")), &checks, &mut read).map_err(failed)?;
    let (_, child_opted_out) =
        listing::listed_children(&slices(&values.all("--listed-child")), &checks, &mut read)
            .map_err(failed)?;
    Ok(ListingArguments {
        declined: declined
            .items
            .iter()
            .map(|(estimate, why)| DeclinedEstimate {
                estimate: estimate.clone(),
                why: why.clone(),
                ..Default::default()
            })
            .collect(),
        overridden: overridden
            .items
            .iter()
            .flat_map(|(pdk, by)| {
                by.items
                    .iter()
                    .map(move |(estimate, why)| OverriddenEstimate {
                        pdk: pdk.clone(),
                        estimate: estimate.clone(),
                        why: why.clone(),
                        ..Default::default()
                    })
            })
            .collect(),
        transient_figures: figures
            .items
            .iter()
            .flat_map(|(pdk, by)| {
                by.items
                    .iter()
                    .map(move |(class, figure)| GivenTransientFigure {
                        pdk: pdk.clone(),
                        device_class: class.clone(),
                        peak: figure.peak,
                        duty: figure.duty,
                        why: figure.why.clone(),
                        ..Default::default()
                    })
            })
            .collect(),
        opted_out: opted_out
            .items
            .iter()
            .map(|(check, why)| OptedOut {
                check: check.clone(),
                why: why.clone().into_bytes(),
                ..Default::default()
            })
            .collect(),
        child_opted_out: child_opted_out
            .items
            .iter()
            .flat_map(|(target, by)| {
                by.items.iter().map(move |(check, why)| ChildOptedOut {
                    target: target.clone(),
                    check: check.clone(),
                    why: why.clone().into_bytes(),
                    ..Default::default()
                })
            })
            .collect(),
        ..Default::default()
    })
}

/// The file's `Refusal` of a refusal's class and words.
fn refusal(class: &str, words: &[u8]) -> Refusal {
    Refusal {
        class_name: class.into(),
        words: words.to_vec(),
        ..Default::default()
    }
}

/// The file's `Refusal` of a cause, of its OSError's fields where it has
/// them.
fn cause_refusal(cause: &Cause) -> Refusal {
    Refusal {
        errno: cause.errno,
        strerror: cause.strerror.clone(),
        filename: cause.filename.clone(),
        ..refusal(&cause.class, &cause.words)
    }
}

/// `bytes` written to `path` whole or not at all: to a file of its own
/// beside it, then renamed to it, the file removed of a failure.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // A short name of its own, of the process, which a long name of the
    // file's can't make longer than a name may be.
    let partial = path.with_file_name(format!(".arguments.{}.partial", std::process::id()));
    let written = std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// The mode (`arguments`): what the arguments say written to `--out`, or
/// what it refused, then raised. It prints nothing.
pub fn arguments(args: &Arguments, _out: &mut dyn Write) -> Result<bool, Raised> {
    let out = Path::new(args.one("--out"));
    let (found, raised) = match read(args) {
        Ok(found) => (found, None),
        Err(refused) => (
            ListingArguments {
                refused: buffa::MessageField::some(refusal(&refused.class, &refused.words)),
                cause: refused
                    .cause
                    .as_ref()
                    .map_or_else(buffa::MessageField::none, |cause| {
                        buffa::MessageField::some(cause_refusal(cause))
                    }),
                ..Default::default()
            },
            Some(Raised::new(&refused.class, words(&refused.words))),
        ),
    };
    write_whole(out, &found.encode_to_vec())
        .map_err(|error| Raised::from(python_os::os_error(&error, out)))?;
    raised.map_or(Ok(true), Err)
}
