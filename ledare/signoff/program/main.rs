//! `signoff`, the sign-off checks' program, the program of a layout's
//! `:<block>_<pdk>_signoff_report` action (ledare/layout/layout.bzl), in
//! Rust (proposals/layout_in_rust.md, step 15g6):
//!
//!     signoff report --cells=<path> --circuit=<path> --pdk=gf180mcuD
//!         --answers=<path> --report=<path>
//!     signoff circuit --circuit=<path> --pdk=gf180mcuD --answers=<path>
//!         --report=<path>
//!
//! `report` writes the SignoffReport of a layout's cells and circuit,
//! binary, as main.py wrote it; `circuit` that of a circuit alone, for a
//! sweep that draws no layout, as main.py's `measure_circuit` gave it. The
//! PDK's descriptor and its models' bins are the program's runfiles, every
//! PDK's, as main.py found them by rules_python's runfiles library: the
//! descriptor by the command line's name, the bins by the name that the
//! descriptor gives (`files::runfile`). Its answers file is the catalogue
//! filled from Ledare's estimates (ledare/pdk/answers.bzl). Each path is
//! taken as `pathlib.Path` took it, its bytes as the system gave them,
//! and its error is Python's (`files`).
//!
//!     signoff cells --cells=<path> --circuit=<path>
//!
//! `cells` reads and refuses the cells and the circuit alone, as `report`
//! does before it reads the PDK's files, and writes nothing, for a caller
//! that refuses them before its answers' fill (measuring.py).
//!
//! `report` and `circuit` take `--descriptor=<path>` and `--bins=<path>`, a PDK's
//! descriptor and its models' bins as files, in place of its runfiles', as
//! a caller that measures a PDK of its own gives them (measuring.py).
//!
//! An error that main.py let through ends the program with status 1, its
//! class and its words on stderr as the last line of Python's traceback
//! gives them, `<class>: <words>`, the words to the end and one line's end
//! after them; a command line that
//! it doesn't read, with status 2.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use signoff_program::files::{self, Runfiles, fs_words};
use signoff_program::{Files, Raised};

const USAGE: &str = "usage: signoff report --cells=<path> --circuit=<path> \
                     (--pdk=<name> | --descriptor=<path>) --answers=<path> --report=<path> \
                     [--bins=<path>]\n       \
                     signoff circuit --circuit=<path> (--pdk=<name> | --descriptor=<path>) \
                     --answers=<path> --report=<path> [--bins=<path>]\n       \
                     signoff cells --cells=<path> --circuit=<path>";

/// The file of the program's runfiles at `path`, as pdk.py's `_runfile`
/// located it, where no variable names the runfiles by the program's own,
/// as the action runs it.
fn located(runfiles: &Runfiles, path: &OsStr) -> Result<PathBuf, Raised> {
    files::runfile(runfiles, path, |path| {
        runfiles::Runfiles::create()
            .ok()?
            .rlocation(Path::new(path))
    })
}

/// The bytes of the file of the program's runfiles at `path`, as pdk.py's
/// `_runfile` found it and `Path.read_bytes` read it.
fn runfile(runfiles: &Runfiles, path: &OsStr) -> Result<Vec<u8>, Raised> {
    files::read(located(runfiles, path)?.as_os_str())
}

/// The path, under the runfiles' root, of the PDK's file named `name`
/// followed by `suffix`.
fn pdk_file(name: &[u8], suffix: &str) -> OsString {
    let mut path = b"_main/ledare/pdk/".to_vec();
    path.extend_from_slice(name);
    path.extend_from_slice(suffix.as_bytes());
    OsString::from_vec(path)
}

/// What a command line asks: a command and its options' values, by their
/// names; the help; or a line that the parser refuses, why.
enum Asked {
    Run(&'static str, Vec<(&'static str, OsString)>),
    Help,
    Refused(String),
}

/// One reading of an option of a command line, as argparse's
/// `_parse_optional` gives it: the option, whether a separator came before
/// an explicit value (`=`, or none of a short option's tail), and the value.
struct Reading<'a> {
    option: &'static str,
    separated: bool,
    explicit: Option<&'a [u8]>,
}

/// The help's option strings, argparse's `-h` and `--help`.
const HELP: [&str; 2] = ["-h", "--help"];

/// Each command's option strings, in argparse's order: the help's, then
/// each option's, each required but the `OPTIONAL`.
const COMMANDS: [(&str, &[&str]); 3] = [
    (
        "report",
        &[
            "-h",
            "--help",
            "--cells",
            "--circuit",
            "--pdk",
            "--answers",
            "--report",
            "--descriptor",
            "--bins",
        ],
    ),
    (
        "circuit",
        &[
            "-h",
            "--help",
            "--circuit",
            "--pdk",
            "--answers",
            "--report",
            "--descriptor",
            "--bins",
        ],
    ),
    ("cells", &["-h", "--help", "--cells", "--circuit"]),
];

/// The options that a command line may leave out: a PDK's descriptor and
/// its models' bins given as files, in place of its runfiles', as a caller
/// that measures a PDK of its own gives them; and the PDK's name where its
/// descriptor's file is given, whose name the program reads, as a name in
/// a descriptor may be one that no command line holds (`run`).
const OPTIONAL: [&str; 3] = ["--descriptor", "--bins", "--pdk"];

/// `arg` split at its first `=`, as `str.partition` splits it.
fn partition(arg: &[u8]) -> (&[u8], Option<&[u8]>) {
    match arg.iter().position(|&b| b == b'=') {
        Some(at) => (&arg[..at], Some(&arg[at + 1..])),
        None => (arg, None),
    }
}

/// Whether `arg` is argparse's negative number, `^-\d+$|^-\d*\.\d+$` of a
/// `str`, `\d` a Unicode decimal digit and `$` before a last newline too.
fn negative_number(arg: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(arg) else {
        return false;
    };
    let text = text.strip_suffix('\n').unwrap_or(text);
    let Some(number) = text.strip_prefix('-') else {
        return false;
    };
    let digits = |part: &str| {
        use signoff_items::Digits;
        part.chars()
            .all(|c| signoff_items::Unicode.decimal(c).is_some())
    };
    match number.split_once('.') {
        None => !number.is_empty() && digits(number),
        Some((whole, part)) => digits(whole) && !part.is_empty() && digits(part),
    }
}

/// How argparse reads `arg` among the option strings `options`
/// (`_parse_optional`): an argument, None; else an option's readings, by
/// an option string itself, by it before an `=`, or by the options that it
/// begins (`_get_option_tuples`, `allow_abbrev`), none where it is no
/// option's.
fn reading<'a>(arg: &'a [u8], options: &[&'static str]) -> Option<Vec<Reading<'a>>> {
    if arg.first() != Some(&b'-') {
        return None;
    }
    let found = |name: &[u8]| options.iter().copied().find(|o| o.as_bytes() == name);
    if let Some(option) = found(arg) {
        return Some(vec![Reading {
            option,
            separated: false,
            explicit: None,
        }]);
    }
    if arg.len() == 1 {
        return None;
    }
    let (name, explicit) = partition(arg);
    if let (Some(option), Some(_)) = (found(name), explicit) {
        return Some(vec![Reading {
            option,
            separated: true,
            explicit,
        }]);
    }
    let mut readings = Vec::new();
    for &option in options {
        if arg[1] != b'-' && option.as_bytes() == &arg[..2] {
            // A short option, its tail the value.
            readings.push(Reading {
                option,
                separated: false,
                explicit: Some(&arg[2..]),
            });
        } else if option.as_bytes().starts_with(name) {
            readings.push(Reading {
                option,
                separated: explicit.is_some(),
                explicit,
            });
        }
    }
    if !readings.is_empty() {
        return Some(readings);
    }
    if negative_number(arg) || arg.contains(&b' ') {
        return None;
    }
    Some(readings)
}

/// What one option asks, as argparse's `consume_optional` takes it: the
/// help, at its turn; a value, explicit or the next argument, where that is
/// an argument; or the line refused, as argparse's errors refuse it.
enum Taken<'a> {
    Help,
    Value(&'static str, &'a [u8], usize),
    Unknown,
}

fn taken<'a>(
    readings: Vec<Reading<'a>>,
    arg: &[u8],
    next: Option<&'a [u8]>,
    options: &[&'static str],
) -> Result<Taken<'a>, String> {
    if readings.len() > 1 {
        let names: Vec<&str> = readings.iter().map(|r| r.option).collect();
        return Err(format!(
            "ambiguous option: {} could match {}",
            fs_words(arg),
            names.join(", ")
        ));
    }
    let Some(Reading {
        option,
        mut separated,
        mut explicit,
    }) = readings.into_iter().next()
    else {
        return Ok(Taken::Unknown);
    };
    if !HELP.contains(&option) {
        return match explicit {
            Some(value) => Ok(Taken::Value(option, value, 1)),
            None => match next {
                Some(value) if value != b"--" && reading(value, options).is_none() => {
                    Ok(Taken::Value(option, value, 2))
                }
                _ => Err(format!("argument {option}: expected one argument")),
            },
        };
    }
    // The help takes no value: a short option's tail is read as more short
    // options, `-hh`, a tail of no option ending them, and the help is
    // given after them, where none is refused.
    let mut short = option == "-h";
    while let Some(tail) = explicit {
        if !short || tail.is_empty() || separated || tail[0] == b'-' {
            return Err(format!(
                "argument -h/--help: ignored explicit argument {}",
                files::fs_repr(tail)
            ));
        }
        if tail[0] != b'h' {
            break;
        }
        let rest = &tail[1..];
        (separated, explicit) = match rest.first() {
            None => (false, None),
            Some(b'=') => (true, Some(&rest[1..])),
            Some(_) => (false, Some(rest)),
        };
        short = true;
    }
    Ok(Taken::Help)
}

/// The command line `args` as main.py's argparse parser read it: before
/// the command, only the help, an unknown option left over; the command;
/// then its options, by `taken`, the last of an option given twice its
/// value, every argument that no option takes left over, and all after a
/// `--`; then each option required, and nothing left over.
fn asked(args: &[OsString]) -> Asked {
    let mut left_over = false;
    let mut at = 0;
    let command = loop {
        let Some(arg) = args.get(at).map(|a| a.as_bytes()) else {
            return Asked::Refused("the following arguments are required: command".into());
        };
        at += 1;
        if arg == b"--" {
            match args.get(at) {
                Some(command) => {
                    at += 1;
                    break command.as_bytes();
                }
                None => {
                    return Asked::Refused("the following arguments are required: command".into());
                }
            }
        }
        let Some(readings) = reading(arg, &HELP) else {
            break arg;
        };
        match taken(readings, arg, None, &HELP) {
            Ok(Taken::Help) => return Asked::Help,
            Ok(_) => left_over = true,
            Err(refused) => return Asked::Refused(refused),
        }
    };
    let Some(&(command, options)) = COMMANDS.iter().find(|(c, _)| c.as_bytes() == command) else {
        let choices: Vec<&str> = COMMANDS.iter().map(|(name, _)| *name).collect();
        return Asked::Refused(format!(
            "argument command: invalid choice: {} (choose from {})",
            files::fs_repr(command),
            choices.join(", ")
        ));
    };
    let wanted = &options[HELP.len()..];
    let rest: Vec<&[u8]> = args[at..].iter().map(|a| a.as_bytes()).collect();
    let mut values: Vec<(&'static str, OsString)> = Vec::new();
    let mut at = 0;
    while let Some(&arg) = rest.get(at) {
        if arg == b"--" {
            left_over = true;
            break;
        }
        let Some(readings) = reading(arg, options) else {
            left_over = true;
            at += 1;
            continue;
        };
        match taken(readings, arg, rest.get(at + 1).copied(), options) {
            Ok(Taken::Help) => return Asked::Help,
            Ok(Taken::Unknown) => {
                left_over = true;
                at += 1;
            }
            Ok(Taken::Value(option, value, count)) => {
                let name = &option[2..];
                values.retain(|(n, _)| *n != name);
                values.push((name, OsString::from_vec(value.to_vec())));
                at += count;
            }
            Err(refused) => return Asked::Refused(refused),
        }
    }
    let missing: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|w| !OPTIONAL.contains(w) && !values.iter().any(|(n, _)| *n == &w[2..]))
        .collect();
    if !missing.is_empty() {
        return Asked::Refused(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        ));
    }
    if left_over {
        return Asked::Refused("unrecognized arguments".into());
    }
    Asked::Run(command, values)
}

fn run(args: &[OsString]) -> Result<Result<(), Raised>, String> {
    let (command, given) = match asked(args) {
        Asked::Run(command, given) => (command, given),
        Asked::Help => {
            println!("{USAGE}");
            return Ok(Ok(()));
        }
        Asked::Refused(why) => return Err(why),
    };
    let option = |name: &str| -> Option<OsString> {
        given
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    };
    let path = |name: &str| option(name).unwrap_or_default();
    let (pdk, cells, circuit, answers, report) = (
        path("pdk"),
        path("cells"),
        path("circuit"),
        path("answers"),
        path("report"),
    );
    let (descriptor, bins) = (option("descriptor"), option("bins"));
    if command != "cells" && descriptor.is_none() && option("pdk").is_none() {
        return Err("the following arguments are required: --pdk".to_string());
    }
    let runfiles = Runfiles::of(|name| std::env::var_os(name));
    let files = Files {
        cells: &|| files::read(&cells),
        circuit: &|| files::read(&circuit),
        descriptor: &|| match &descriptor {
            Some(given) => files::read(given),
            None => runfile(&runfiles, &pdk_file(pdk.as_bytes(), ".binpb")),
        },
        answers: &|| files::read(&answers),
        // By the descriptor's name, as main.py's `model_bins.load` found
        // them, naming their library where the runfiles don't have them.
        bins: &|name| {
            if let Some(given) = &bins {
                return files::read(given);
            }
            let path = pdk_file(name.as_bytes(), "_model_bins.binpb");
            let found = located(&runfiles, &path).map_err(|e| {
                if e.class == "FileNotFoundError" {
                    Raised::new(
                        &e.class,
                        format!(
                            "{} {name}'s model bins are //ledare/pdk:{name}_model_bins'",
                            e.words
                        ),
                    )
                } else {
                    e
                }
            })?;
            files::read(found.as_os_str())
        },
    };
    let found = match command {
        "report" => signoff_program::measure(&files),
        "circuit" => signoff_program::measure_circuit(&files),
        // The cells read and refused alone, with no report.
        _ => return Ok(signoff_program::read_cells(&files)),
    };
    Ok(found.and_then(|found| {
        use buffa::Message;
        files::write(&report, &found.encode_to_vec())
    }))
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(raised)) => {
            eprintln!("{}: {}", raised.class, raised.words);
            ExitCode::from(1)
        }
        Err(usage) => {
            eprintln!("{USAGE}\nsignoff: error: {usage}");
            ExitCode::from(2)
        }
    }
}
