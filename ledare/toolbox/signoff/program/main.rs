// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `signoff`, the sign-off checks' program, the toolbox's program of a
//! block's sign-off run (ledare/signoff_reports.bzl), in Rust
//! (proposals/done/layout_in_rust.md, step 15g6):
//!
//!     signoff report --cells=<path> --circuit=<path> --pdk-manifest=<path>
//!         --config=<path> --report=<path> [--bins=<path>]
//!         [--fill_removed=<path>] [--fill_mirrored=<path>]
//!         [--declarations=<path>] [--child=<child>] [--tested=<tested>]
//!     signoff circuit --circuit=<path> --pdk-manifest=<path> --config=<path>
//!         --report=<path> [--bins=<path>]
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
//! PDK's descriptor and its models' bins are resolved from `--pdk-manifest`
//! (a binary `ledare.PdkManifest`), or passed directly via `--descriptor` and
//! `--bins`. Its configuration (`--config`) is the sign-off tool's, its
//! fourteen hazards filled from the PDK package's estimates
//! (ledare/pdk/signoff_tool.proto, ledare/toolbox/signoff/tools.bzl's
//! `signoff_tool`). Each path is opened as given by `OsStr`, and its
//! I/O error is reported as `<path>: <io::Error>` under Python's matching
//! `OSError` subclass (`files`).
//!
//!     signoff cells --cells=<path> --circuit=<path>
//!
//! `cells` reads and refuses the cells and the circuit alone, as `report`
//! does before it reads the PDK's files, and writes nothing, for a caller
//! that refuses them before its answers' fill (measuring.py).
//!
//! `report` and `circuit` take `--descriptor=<path>` and `--bins=<path>`, a PDK's
//! descriptor and its models' bins as files, in place of `--pdk-manifest`, as
//! a caller that measures a PDK of its own gives them (measuring.py).
//!
//! An error that main.py let through ends the program with status 1, its
//! class and its words on stderr as the last line of Python's traceback
//! gives them, `<class>: <words>`, the words to the end and one line's end
//! after them. Its command line is read by the sign-off programs' parser
//! (`signoff_command`): each option exactly `--option=value`, once, a path
//! as the system gives it, and `report` and `circuit` given one of
//! `--pdk-manifest` and `--descriptor`; one that it doesn't read ends it with
//! its usage and why, `signoff ...: error: ...`, and status 2.
//! `-h` and `--help` print its usage, each command's, and end it with
//! status 0.

use std::cell::OnceCell;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::ExitCode;

use pdk_manifest::{Error as ManifestError, LoadedManifest};
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_program::files;
use signoff_program::{ChildInputs, Files, Raised};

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
/// `circuit`'s the PDK, by its manifest (`--pdk-manifest`) or its descriptor's
/// file (`--descriptor`), the sign-off tool's configuration, where the report
/// goes, and its models'
/// bins as a file (`--bins`), `report`'s the cells too. All values are paths.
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
        path("--pdk-manifest", false).nonempty().one_of("pdk"),
        path("--descriptor", false).one_of("pdk"),
        path("--config", true),
        path("--report", true),
        path("--bins", false),
    ]);
    if command == "report" {
        found.push(path("--fill_removed", false));
        found.push(path("--fill_mirrored", false));
        found.push(path("--declarations", false));
        found.push(Option_::appended("--child").path().metavar("<child>"));
        found.push(Option_::appended("--tested").path().metavar("<tested>"));
    }
    found
}

fn parse_child_arg(raw: &OsStr) -> Result<(String, String), Raised> {
    let mut parts = raw.as_bytes().splitn(4, |&b| b == b'|');
    let (Some(field), Some(target), Some(identity), Some(params)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Raised::new(
            "ValueError",
            format!(
                "--child={}: expected <field>|<target>|<generator_identity>|<parameters>",
                raw.to_string_lossy()
            ),
        ));
    };
    let field = std::str::from_utf8(field)
        .map_err(|_| Raised::new("ValueError", "--child field is not UTF-8"))?;
    let target = std::str::from_utf8(target)
        .map_err(|_| Raised::new("ValueError", "--child target is not UTF-8"))?;
    if field.is_empty() || target.is_empty() || identity.is_empty() || params.is_empty() {
        return Err(Raised::new(
            "ValueError",
            format!(
                "--child={}: expected non-empty <field>|<target>|<generator_identity>|<parameters>",
                raw.to_string_lossy()
            ),
        ));
    }
    Ok((field.to_owned(), target.to_owned()))
}

fn parse_tested_arg(raw: &OsStr) -> Result<(String, Vec<u8>), Raised> {
    let bytes = raw.as_bytes();
    let Some(bar) = bytes.iter().position(|&b| b == b'|') else {
        return Err(Raised::new(
            "ValueError",
            format!(
                "--tested={}: expected <field>|<cells_binpb>",
                raw.to_string_lossy()
            ),
        ));
    };
    let field = std::str::from_utf8(&bytes[..bar])
        .map_err(|_| Raised::new("ValueError", "--tested field is not UTF-8"))?;
    let path = OsStr::from_bytes(&bytes[bar + 1..]);
    if field.is_empty() || path.is_empty() {
        return Err(Raised::new(
            "ValueError",
            format!(
                "--tested={}: expected non-empty <field>|<cells_binpb>",
                raw.to_string_lossy()
            ),
        ));
    }
    let data = files::read(path)?;
    Ok((field.to_owned(), data))
}

fn manifest_raised(error: ManifestError) -> Raised {
    match error {
        ManifestError::Io(path, io_err) => files::os_error(&io_err, &path),
        ManifestError::Decode(path, words) => Raised::new(
            "google.protobuf.message.DecodeError",
            format!("{}: invalid PdkManifest: {words}", path.display()),
        ),
        ManifestError::MissingField { pdk, field } => Raised::new(
            "FileNotFoundError",
            format!("PDK manifest for '{pdk}' has no {field}"),
        ),
        ManifestError::NotFound(words) => Raised::new("FileNotFoundError", words),
        ManifestError::RunfilesIo(io_err) => {
            Raised::new(files::os_class(&io_err), format!("runfiles: {io_err}"))
        }
        ManifestError::Other(words) => Raised::new("ValueError", words),
    }
}

fn run(args: &[OsString]) -> Result<Result<(), Raised>, Refused> {
    let given = parse_with("signoff", SIGNOFF, STYLE, args)?;
    let command = given.command.as_str();
    let option = |name: &str| given.path(name).map(OsStr::to_os_string);
    let path = |name: &str| option(name).unwrap_or_default();
    let (cells, circuit, config, report) = (
        path("--cells"),
        path("--circuit"),
        path("--config"),
        path("--report"),
    );
    let (pdk_manifest, descriptor, bins) = (
        option("--pdk-manifest"),
        option("--descriptor"),
        option("--bins"),
    );
    let removed = option("--fill_removed");
    let mirrored = option("--fill_mirrored");
    let declarations_path = option("--declarations");
    let child_args: Vec<OsString> = given
        .paths("--child")
        .into_iter()
        .map(OsStr::to_os_string)
        .collect();
    let tested_args: Vec<OsString> = given
        .paths("--tested")
        .into_iter()
        .map(OsStr::to_os_string)
        .collect();
    let manifest_cell: OnceCell<LoadedManifest> = OnceCell::new();
    let load_manifest = || -> Result<&LoadedManifest, Raised> {
        if let Some(loaded) = manifest_cell.get() {
            return Ok(loaded);
        }
        let manifest_path = pdk_manifest
            .as_deref()
            .expect("manifest required when --descriptor is omitted");
        let loaded = LoadedManifest::load(Path::new(manifest_path)).map_err(manifest_raised)?;
        let _ = manifest_cell.set(loaded);
        Ok(manifest_cell.get().expect("just initialized"))
    };
    let files = Files {
        cells: &|| files::read(&cells),
        circuit: &|| files::read(&circuit),
        descriptor: &|| match &descriptor {
            Some(given) => files::read(given),
            None => {
                let manifest = load_manifest()?;
                let desc_path = manifest.descriptor_path().map_err(manifest_raised)?;
                files::read(desc_path.as_os_str())
            }
        },
        config: &|| files::read(&config),
        bins: &|name| {
            if let Some(given) = &bins {
                return files::read(given);
            }
            if pdk_manifest.is_some() {
                let manifest = load_manifest()?;
                let bins_path = manifest.model_bins_path().map_err(manifest_raised)?;
                return files::read(bins_path.as_os_str());
            }
            Err(Raised::new(
                "FileNotFoundError",
                format!("{name}'s model bins were not given (--bins or --pdk-manifest)"),
            ))
        },
    };
    let found = match command {
        "report" => (|| -> Result<_, Raised> {
            let declarations = match &declarations_path {
                Some(p) => Some(files::read(p)?),
                None => None,
            };
            let mut children = Vec::with_capacity(child_args.len());
            for arg in &child_args {
                children.push(parse_child_arg(arg)?);
            }
            let mut tested = Vec::with_capacity(tested_args.len());
            for arg in &tested_args {
                tested.push(parse_tested_arg(arg)?);
            }
            let child_inputs = ChildInputs {
                declarations,
                children,
                tested,
            };
            signoff_program::measure_with_children(&files, &child_inputs)
        })(),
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
