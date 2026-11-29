// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block's arguments say it takes of Ledare's estimates, its own
//! figures for its devices' transients and the checks that its listings
//! and its children's opt out of (`reading arguments`;
//! proposals/done/layout_in_rust.md, step 16i-14), read as listing.py's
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
//! UTF-8 string, so that a value may be longer than a command line holds,
//! or hold a NUL, which none may (`Values`). What it writes holds UTF-8
//! strings too. Each kind in the order that its arguments give it, written
//! to `--out` as a `ListingArguments` (listing_arguments.proto); a refusal
//! listing.py's, in its class and words, written there too, with the
//! exception that listing.py raised it from, where it did, as well as to
//! stderr, so that a caller raises it as listing.py did, of whatever lines.

use std::io::Write;
use std::path::Path;

use buffa::Message;
use listing::{Dict, Failure, Unread};
use listing_arguments_rust_proto::ledare::{
    ChildOptedOut, DeclinedEstimate, GivenArguments, GivenTransientFigure, ListedEntry,
    ListingArguments, OptedOut, OverriddenEstimate, Refusal,
};
use tests_program::command::{Arguments, Option_, Program};
use tests_program::files::{Raised, an_os_error};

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
/// and what it raised it from, where it did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub class: String,
    pub words: String,
    pub cause: Option<Box<Cause>>,
}

/// What listing.py raised a refusal from: an OSError of its class and words,
/// or protobuf's DecodeError.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cause {
    pub class: String,
    pub words: String,
}

impl Cause {
    fn of(raised: Raised) -> Box<Cause> {
        Box::new(Cause {
            class: raised.class,
            words: raised.words,
        })
    }
}

impl Refused {
    fn of(raised: Raised) -> Refused {
        Refused {
            class: raised.class,
            words: raised.words,
            cause: None,
        }
    }
}

/// listing.py's ValueError of `said`.
fn refused(said: String, cause: Option<Box<Cause>>) -> Refused {
    Refused {
        class: "ValueError".into(),
        words: said,
        cause,
    }
}

/// What listing.py raised of `failure`, as its `_raised` raised it: the
/// ValueError of its words, of a listing that couldn't be read from the
/// reader's OSError, of one that doesn't decode from protobuf's
/// DecodeError; or what the reader raised that isn't an OSError.
fn failed(failure: Failure<Box<Cause>>) -> Refused {
    match failure {
        Failure::Value(said) => refused(said, None),
        Failure::Unreadable { words, cause, .. } => refused(words, Some(cause)),
        Failure::Corrupt { words, decode, .. } => refused(
            words,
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

/// The OSError that `error`, of `path`, is, in Rust's wording under its
/// matching Python `OSError` subclass name.
fn os_cause(error: &std::io::Error, path: &Path) -> Box<Cause> {
    Cause::of(Raised::from(report_files::os_error(error, path)))
}

/// The reader of a listing's file at an rlocation, as listing.py's reads
/// it (`_reader`, `_runfile`): its path found by the runfiles as
/// rules_python's library finds it, else the FileNotFoundError of one that
/// the runfiles don't hold; then read, of what the read raised its class
/// and words.
fn read_listing(rlocation: &str) -> Result<listing::Read, Unread<Box<Cause>>> {
    let unread = |cause: Box<Cause>| {
        let words = an_os_error(&cause.class).then(|| cause.words.clone());
        Unread { cause, words }
    };
    let missing = || {
        unread(Cause::of(Raised::new(
            "FileNotFoundError",
            format!("{rlocation} is not in the runfiles"),
        )))
    };
    let located = report_files::rlocation(std::ffi::OsStr::new(rlocation))
        .map_err(|raised| unread(Cause::of(Raised::from(raised))))?;
    let Some(path) = located else {
        return Err(missing());
    };
    // Use the path as given (no pathlib normalization); ignore ENOENT, EBADF,
    // ENOTDIR, and ELOOP and report other stat errors.
    match std::fs::metadata(&path) {
        Ok(_) => {}
        Err(error)
            if error.raw_os_error().is_none_or(|code| {
                matches!(
                    code,
                    libc::ENOENT | libc::EBADF | libc::ENOTDIR | libc::ELOOP
                )
            }) =>
        {
            return Err(missing());
        }
        Err(error) => return Err(unread(os_cause(&error, &path))),
    }
    let bytes = std::fs::read(&path).map_err(|error| unread(os_cause(&error, &path)))?;
    Ok((path.display().to_string(), bytes))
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
/// `alone` gives no value beside, the file's.
struct Values<'a> {
    args: &'a Arguments,
    given: GivenArguments,
}

impl Values<'_> {
    fn all(&self, option: &str) -> Vec<&str> {
        let mut found: Vec<&str> = self.args.all(option);
        found.extend(
            self.given
                .arguments
                .iter()
                .filter(|given| given.option == option)
                .map(|given| given.value.as_str()),
        );
        found
    }
}

/// The kinds of values that the mode reads, in the order that it reads
/// them of a command line: the declines, the overrides, the figures, the
/// listings, then the children's.
const KINDS: [&str; 5] = [
    "--declined-estimate",
    "--estimate-override",
    "--transient-figure",
    "--listed",
    "--listed-child",
];

/// The kinds in the order that `given`, the file of arguments, gives their
/// first values, so that a caller that reads several kinds in one run reads
/// them in its order, as it read them one call at a time; then the others,
/// in `KINDS`' order.
fn kinds(given: &GivenArguments) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    for argument in &given.arguments {
        if let Some(kind) = KINDS.iter().find(|kind| **kind == argument.option)
            && !found.contains(kind)
        {
            found.push(kind);
        }
    }
    let rest: Vec<&'static str> = KINDS
        .iter()
        .copied()
        .filter(|kind| !found.contains(kind))
        .collect();
    found.extend(rest);
    found
}

/// The `--in` file's arguments, none of no file: what reading it raised, as
/// `Path.read_bytes` and protobuf's `FromString` raise it.
fn given(args: &Arguments) -> Result<GivenArguments, Refused> {
    let Some(path) = args.all("--in").last().copied() else {
        return Ok(GivenArguments::default());
    };
    let path = Path::new(path);
    let bytes = std::fs::read(path)
        .map_err(|error| Refused::of(Raised::from(report_files::os_error(&error, path))))?;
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
    let checks = values.all("--check");
    let mut read = read_listing;
    let mut declined = Dict::new();
    let mut overridden = Dict::new();
    let mut figures = Dict::new();
    let (mut entries, mut opted_out) = (Dict::new(), Dict::new());
    let mut child_opted_out = Dict::new();
    // Each kind in turn, refused before the next is read, as the Python read
    // them one call at a time, in the order of the kinds' first values in the
    // file of arguments (`kinds`).
    for kind in kinds(&values.given) {
        match kind {
            "--declined-estimate" => {
                declined =
                    listing::declined(&values.all(kind)).map_err(|said| refused(said, None))?;
            }
            "--estimate-override" => {
                overridden =
                    listing::overridden(&values.all(kind)).map_err(|said| refused(said, None))?;
            }
            "--transient-figure" => {
                figures = listing::transient_figures(&values.all(kind))
                    .map_err(|said| refused(said, None))?;
            }
            "--listed" => {
                (entries, opted_out) =
                    listing::listed(&values.all(kind), &checks, &mut read).map_err(failed)?;
            }
            _ => {
                (_, child_opted_out) =
                    listing::listed_children(&values.all(kind), &checks, &mut read)
                        .map_err(failed)?;
            }
        }
    }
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
        listed_entries: entries
            .items
            .iter()
            .flat_map(|(check, by)| {
                by.items.iter().map(move |(name, entry)| ListedEntry {
                    check: check.clone(),
                    name: name.clone(),
                    why: entry.why.clone(),
                    at_most: entry.at_most,
                    ..Default::default()
                })
            })
            .collect(),
        opted_out: opted_out
            .items
            .iter()
            .map(|(check, why)| OptedOut {
                check: check.clone(),
                why: why.clone(),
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
                    why: why.clone(),
                    ..Default::default()
                })
            })
            .collect(),
        ..Default::default()
    })
}

/// The file's `Refusal` of a refusal's class and words.
fn refusal(class: &str, words: &str) -> Refusal {
    Refusal {
        class_name: class.into(),
        words: words.into(),
        ..Default::default()
    }
}

/// The file's `Refusal` of a cause.
fn cause_refusal(cause: &Cause) -> Refusal {
    refusal(&cause.class, &cause.words)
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
            Some(Raised::new(&refused.class, refused.words)),
        ),
    };
    write_whole(out, &found.encode_to_vec())
        .map_err(|error| Raised::from(report_files::os_error(&error, out)))?;
    raised.map_or(Ok(true), Err)
}
