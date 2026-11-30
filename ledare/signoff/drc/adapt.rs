// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `drc_adapt`, the program of a layout's DRC report action's adapting
//! step (ledare/layout/layout.bzl's `layout_drc`), in Rust
//! (proposals/done/layout_in_rust.md, step 15i):
//!
//!     drc_adapt --report=<path> [--cells=<path>] --drc=<path>
//!         [--run-files=<dir> --files=<dir>]
//!
//! It reads the DRC package's report of the run of its decks (`//third_party/drc:check`'s
//! `--report`) and, where given, the layout's cells, and writes Ledare's
//! DrcReport, binary, as drc_check.py's `adapt` made it (adapter.rs). With
//! `--run-files` and `--files`, it publishes the run's native KLayout
//! databases, each `<deck>.lyrdb` as the package names it, in Ledare's
//! names: the KLayout deck's `klayout_drc.lyrdb` as `drc.lyrdb`, which the
//! DRC test and the table read, and the others as they are.
//!
//! An error that the Python raised ends the program with status 1, its
//! class and its words on stderr as the last line of Python's traceback
//! gives them, `<class>: <words>`. Its command line is read by the sign-off
//! programs' parser (`signoff_command`): each option exactly
//! `--option=value`, once, a path as the system gives it, and `--run-files`
//! and `--files` together; one that it doesn't read ends it with its usage
//! and why, `drc_adapt: error: ...`, and status 2.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{DecodeOptions, Message};
use cell_tree::{Refusal, Tree};
use drc_adapter::Raised;
use report_rust_proto::drc::Report;
use signoff_command::{Arguments, Help, Option_, Program, Refused, Stored, Style, parse_with};

/// The program's options: no subcommand, no help, each option once.
const ADAPT: Program = Program {
    commands: &[],
    options,
};

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--report", true).path().metavar("<path>"),
        Option_::stored("--cells", false).path().metavar("<path>"),
        Option_::stored("--drc", true).path().metavar("<path>"),
        Option_::stored("--run-files", false)
            .path()
            .metavar("<dir>")
            .together("files"),
        Option_::stored("--files", false)
            .path()
            .metavar("<dir>")
            .together("files"),
    ]
}

/// The system's error of the file at `path`, in Rust's `<path>: <error>`
/// wording under its matching Python `OSError` subclass name.
fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    let (class, words) = os_error::os_error(error, path);
    Raised::new(class, words)
}

/// The error of a library that the tree refused, as `from_library` raised
/// it.
fn refused(refusal: Refusal) -> Raised {
    let class = match refusal.kind() {
        "CellError" => "ledare.layout.cell.CellError",
        "DecodeError" => "google.protobuf.message.DecodeError",
        other => other,
    };
    Raised::new(class, refusal.to_string())
}

/// The options of `args` (`signoff_command`), `--run-files` and `--files`
/// together or neither; why not, as the program refuses it.
fn options_of(args: &[OsString]) -> Result<Arguments, Refused> {
    parse_with("drc_adapt", ADAPT, STYLE, args)
}

/// The bytes of the file at `path`, opened directly as given by `OsStr`.
fn read(path: &OsStr) -> Result<Vec<u8>, Raised> {
    let path = Path::new(path);
    std::fs::read(path).map_err(|e| os_error(&e, path))
}

/// The run's databases, each `<deck>.lyrdb`, published in `files` in
/// Ledare's names, in their names' order.
fn publish(run: &OsStr, files: &OsStr) -> Result<(), Raised> {
    let (run, files) = (Path::new(run), Path::new(files));
    std::fs::create_dir_all(files).map_err(|e| os_error(&e, files))?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(run)
        .map_err(|e| os_error(&e, run))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .map_err(|e| os_error(&e, run))?;
    found.sort();
    for path in found {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".lyrdb") {
            continue;
        }
        let published = if name == "klayout_drc.lyrdb" {
            "drc.lyrdb"
        } else {
            name
        };
        std::fs::copy(&path, files.join(published)).map_err(|e| os_error(&e, &path))?;
    }
    Ok(())
}

fn run(args: &[OsString]) -> Result<Result<(), Raised>, Refused> {
    let given = options_of(args)?;
    let option = |name: &str| given.path(&format!("--{name}"));
    Ok((|| {
        // As many elements and unknown fields as protobuf's Python read.
        let report: Report = DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .with_unknown_field_limit(usize::MAX)
            .decode_from_slice(&read(option("report").unwrap_or_default())?)
            .map_err(|_| {
                Raised::new(
                    "google.protobuf.message.DecodeError",
                    "Error parsing message with type 'drc.Report'",
                )
            })?;
        let tree = match option("cells") {
            Some(cells) => Some(Tree::read(read(cells)?).map_err(refused)?),
            None => None,
        };
        let adapted = drc_adapter::adapt(&report, tree.as_ref())?;
        if let (Some(run), Some(files)) = (option("run-files"), option("files")) {
            publish(run, files)?;
        }
        let out = Path::new(option("drc").unwrap_or_default());
        std::fs::write(out, adapted.encode_to_vec()).map_err(|e| os_error(&e, out))
    })())
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(raised)) => {
            eprintln!("{}: {}", raised.class, raised.words);
            ExitCode::from(1)
        }
        Err(refused) => {
            eprint!("{}", refused.printed());
            ExitCode::from(2)
        }
    }
}
