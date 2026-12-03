// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `signoff`, the sign-off checks' program, the program of a layout's
//! `:<block>_<pdk>_signoff_report` action (ledare/layout/layout.bzl), in
//! Rust (proposals/done/layout_in_rust.md, step 15g6):
//!
//!     signoff report --cells=<path> --circuit=<path> --pdk=gf180mcuD
//!         --answers=<path> --report=<path> [--fill_removed=<path>]
//!         [--fill_mirrored=<path>]
//!     signoff circuit --circuit=<path> --pdk=gf180mcuD --answers=<path>
//!         --report=<path>
//!
//! `report` writes the SignoffReport of a layout's cells and circuit,
//! binary, as main.py wrote it, with, where `--fill_removed` names the
//! layout's fill's record of what it left out of its blocks' fill
//! (ledare/layout/fill/fill_removed.proto), each placement that gave some
//! up (`SignoffReport.removed_fill`), and where `--fill_mirrored` names the
//! fill's mirrored-across-middle counts
//! (ledare/layout/fill/fill_mirrored.proto), its entry when `across_middle`
//! holds (`SignoffReport.mirrored_fill`); `circuit` that of a circuit alone, for a
//! sweep that draws no layout, as main.py's `measure_circuit` gave it. The
//! PDK's descriptor and its models' bins are the program's runfiles, every
//! PDK's, as main.py found them by rules_python's runfiles library: the
//! descriptor by the command line's name, the bins by the name that the
//! descriptor gives (`files::runfile`). Its answers file is the catalogue
//! filled from Ledare's estimates (ledare/pdk/answers.bzl). Each path is
//! opened as given by `OsStr`, and its I/O error is reported as
//! `<path>: <io::Error>` under Python's matching `OSError` subclass (`files`).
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
//! after them. Its command line is read by the sign-off programs' parser
//! (`signoff_command`): each option exactly `--option=value`, once, a path
//! as the system gives it and the PDK's name UTF-8, and `report` and
//! `circuit` given one of `--pdk` and `--descriptor`; one that it doesn't read ends
//! it with its usage and why, `signoff ...: error: ...`, and status 2.
//! `-h` and `--help` print its usage, each command's, and end it with
//! status 0.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::process::ExitCode;

use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_program::files;
use signoff_program::{Files, Raised};

/// The program's commands and their options.
const SIGNOFF: Program = Program {
    commands: &["report", "circuit", "cells"],
    options,
};

/// `-h` and `--help` print the usage; each option is given once.
const STYLE: Style = Style {
    help: Help::Offered,
    stored: Stored::Once,
};

/// `command`'s options: `cells`' the cells and the circuit; `report`'s and
/// `circuit`'s the PDK, by its name (`--pdk`) or its descriptor's file
/// (`--descriptor`), which may leave out the name, its answers, where the
/// report goes, and its models' bins as a file (`--bins`), `report`'s the
/// cells too. The paths any bytes, the PDK's name a text.
fn options(command: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| {
        Option_::stored(name, required).path().metavar("<path>")
    };
    let mut found = vec![Option_::help()];
    if command == "cells" {
        found.extend([path("--cells", true), path("--circuit", true)]);
        return found;
    }
    if command == "report" {
        found.push(path("--cells", true));
    }
    found.extend([
        path("--circuit", true),
        Option_::stored("--pdk", false)
            .metavar("<name>")
            .nonempty()
            .one_of("pdk"),
        path("--descriptor", false).one_of("pdk"),
        path("--answers", true),
        path("--report", true),
        path("--bins", false),
    ]);
    if command == "report" {
        found.push(path("--fill_removed", false));
        found.push(path("--fill_mirrored", false));
    }
    found
}

/// The file of the program's runfiles at `path`, resolved through
/// `@rules_rust//rust/runfiles`.
fn located(path: &OsStr) -> Result<PathBuf, Raised> {
    files::runfile(path)
}

/// The bytes of the file of the program's runfiles at `path`.
fn runfile(path: &OsStr) -> Result<Vec<u8>, Raised> {
    files::read(located(path)?.as_os_str())
}

/// The path, under the runfiles' root, of the PDK's file named `name`
/// followed by `suffix`.
fn pdk_file(name: &[u8], suffix: &str) -> OsString {
    let mut path = ledare_runfiles::own_path("ledare/pdk/").into_bytes();
    path.extend_from_slice(name);
    path.extend_from_slice(suffix.as_bytes());
    OsString::from_vec(path)
}

fn run(args: &[OsString]) -> Result<Result<(), Raised>, Refused> {
    let given = parse_with("signoff", SIGNOFF, STYLE, args)?;
    let command = given.command.as_str();
    let option = |name: &str| given.path(name).map(OsStr::to_os_string);
    let path = |name: &str| option(name).unwrap_or_default();
    let (pdk, cells, circuit, answers, report) = (
        path("--pdk"),
        path("--cells"),
        path("--circuit"),
        path("--answers"),
        path("--report"),
    );
    let (descriptor, bins) = (option("--descriptor"), option("--bins"));
    let removed = option("--fill_removed");
    let mirrored = option("--fill_mirrored");
    let files = Files {
        cells: &|| files::read(&cells),
        circuit: &|| files::read(&circuit),
        descriptor: &|| match &descriptor {
            Some(given) => files::read(given),
            None => runfile(&pdk_file(pdk.as_bytes(), ".binpb")),
        },
        answers: &|| files::read(&answers),
        // By the descriptor's name, as main.py's `model_bins.load` found
        // them, naming their library where the runfiles don't have them.
        bins: &|name| {
            if let Some(given) = &bins {
                return files::read(given);
            }
            let path = pdk_file(name.as_bytes(), "_model_bins.binpb");
            let found = located(&path).map_err(|e| {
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
    Ok(found.and_then(|mut found| {
        use buffa::Message;
        if let Some(removed) = &removed {
            signoff_program::with_removed_fill(&mut found, &files::read(removed)?)?;
        }
        if let Some(mirrored) = &mirrored {
            signoff_program::with_mirrored_fill(&mut found, &files::read(mirrored)?)?;
        }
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
        Err(Refused::Helped(text)) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(refused) => {
            eprint!("{}", refused.printed());
            ExitCode::from(2)
        }
    }
}
