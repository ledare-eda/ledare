//! `drc_adapt`, the program of a layout's DRC report action's adapting
//! step (ledare/layout/layout.bzl's `layout_drc`), in Rust
//! (proposals/layout_in_rust.md, step 15i):
//!
//!     drc_adapt --report=<path> [--cells=<path>] --drc=<path>
//!         [--run-files=<dir> --files=<dir>]
//!
//! It reads the DRC package's report of the run of its decks (`//drc:check`'s
//! `--report`) and, where given, the layout's cells, and writes Ledare's
//! DrcReport, binary, as drc_check.py's `adapt` made it (adapter.rs). With
//! `--run-files` and `--files`, it publishes the run's native KLayout
//! databases, each `<deck>.lyrdb` as the package names it, in Ledare's
//! names: the KLayout deck's `klayout_drc.lyrdb` as `drc.lyrdb`, which the
//! DRC test and the table read, and the others as they are.
//!
//! An error that the Python raised ends the program with status 1, its
//! class and its words on stderr as the last line of Python's traceback
//! gives them, `<class>: <words>`; a command line that it doesn't read, with
//! status 2.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{DecodeOptions, Message};
use cell_tree::{Refusal, Tree};
use drc_adapter::Raised;
use report_rust_proto::drc::Report;

const USAGE: &str = "usage: drc_adapt --report=<path> [--cells=<path>] --drc=<path> \
                     [--run-files=<dir> --files=<dir>]";

/// The system's error of the file at `path`, in Python's class and words
/// (`python_os::os_error`), as the Python's `Path.read_bytes` raised it.
fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    let (class, words) = python_os::os_error(error, path);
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

/// The options of `args`, each `--name=value`, each at most once, of the
/// names that the program reads, each value as the system gave it.
fn options(args: &[OsString]) -> Result<Vec<(String, OsString)>, String> {
    const NAMES: [&str; 5] = ["report", "cells", "drc", "run-files", "files"];
    let mut found: Vec<(String, OsString)> = Vec::new();
    for arg in args {
        let bytes = arg.as_bytes();
        let unread = || format!("unrecognized argument: {}", python_os::fs_words(bytes));
        let at = bytes.iter().position(|&b| b == b'=').ok_or_else(unread)?;
        let name = std::str::from_utf8(&bytes[..at])
            .ok()
            .and_then(|name| name.strip_prefix("--"))
            .filter(|name| NAMES.contains(name))
            .ok_or_else(unread)?;
        if found.iter().any(|(n, _)| n == name) {
            return Err(format!("--{name} given twice"));
        }
        found.push((
            name.to_owned(),
            OsString::from_vec(bytes[at + 1..].to_vec()),
        ));
    }
    for name in ["report", "drc"] {
        if !found.iter().any(|(n, _)| n == name) {
            return Err(format!("the following arguments are required: --{name}"));
        }
    }
    if found.iter().any(|(n, _)| n == "run-files") != found.iter().any(|(n, _)| n == "files") {
        return Err("--run-files and --files go together".to_string());
    }
    Ok(found)
}

/// The bytes of the file at `path`, as `Path(path).read_bytes()` read them.
fn read(path: &OsStr) -> Result<Vec<u8>, Raised> {
    let path = python_os::pathlib(path);
    std::fs::read(&path).map_err(|e| os_error(&e, &path))
}

/// The run's databases, each `<deck>.lyrdb`, published in `files` in
/// Ledare's names, in their names' order.
fn publish(run: &OsStr, files: &OsStr) -> Result<(), Raised> {
    let (run, files) = (python_os::pathlib(run), python_os::pathlib(files));
    std::fs::create_dir_all(&files).map_err(|e| os_error(&e, &files))?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(&run)
        .map_err(|e| os_error(&e, &run))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .map_err(|e| os_error(&e, &run))?;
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

fn run(args: &[OsString]) -> Result<Result<(), Raised>, String> {
    let given = options(args)?;
    let option = |name: &str| {
        given
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_os_str())
    };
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
        let out = python_os::pathlib(option("drc").unwrap_or_default());
        std::fs::write(&out, adapted.encode_to_vec()).map_err(|e| os_error(&e, &out))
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
        Err(usage) => {
            eprintln!("{USAGE}\ndrc_adapt: error: {usage}");
            ExitCode::from(2)
        }
    }
}
