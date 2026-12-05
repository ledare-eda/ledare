// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program of a block's symmetry readings action in Rust, one program
//! for every block and PDK (proposals/done/measurement_api.md, step 7, 7d),
//! which read.py is, of the crate `symmetry_measure`: it writes what the
//! symmetry check's report reads (symmetry_readings.proto's
//! `SymmetryReadings`) in place of the block's spec, its extracted netlist
//! and its pool:
//!
//!     read_rust --block=<target> --pdk=<name> --descriptor=<path>
//!         (--extraction=<path> | --extracted=<path>) --circuit=<path>
//!         --parameters-file=<path>
//!         [--spec-file=<path> --requirements-file=<path>]
//!         [--estimate=<path> ...] [--taken-estimates=<path> ...]
//!         [--stress-coefficients=<path> ...]
//!         --simulation-manifest=<path> [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...] --readings=<path>
//!
//! The netlist extracted from the layout is a block's extraction's typed
//! result (`--extraction`), or a test's fixture's text (`--extracted`). It
//! refuses an extracted netlist that doesn't name its nets as the
//! schematic does, as the pool's planning does (plan_rust.rs); reduces the
//! calibration that the pool measured, from its terminal plan,
//! `--simulation-manifest`, and its results, each session held to what it
//! read back; records what the spec says of its typical DC state; and
//! records the netlist, a block's extraction's cards or a fixture's text
//! parsed with the PDK's vocabulary, in read.py's order (the crate's
//! `written`). What it fails with it writes to stderr,
//! `<class>: <words>`, and exits 1; a command line that it doesn't read,
//! its usage, exiting 2.

mod calibration_files;

/// What the readings say of an extracted netlist that doesn't name its nets
/// as the schematic does, before why (symmetry_readings_test.py's
/// `NamingErrorTest`'s words).
const UNNAMED: &str = "The extracted netlist doesn't name its nets as the schematic does: ";

use std::ffi::OsString;
use std::path::PathBuf;

use buffa::Message;
use calibration_files::{Files, block_options, files};
use preparation_rust_proto::ledare::spec::Preparation;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_prepared::{Fault, decoded, value_error};
use symmetry_measure::symmetry_plan::Calibration;
use symmetry_measure::symmetry_readings::written;

/// The program's options: the block's and its pool's (`block_options`),
/// the pool's terminal plan and where the readings go.
const READ: Program = Program {
    commands: &[],
    options,
};

/// No help; each stored option once.
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str| Option_::stored(name, true).path();
    let mut found = block_options();
    found.extend([path("--simulation-manifest"), path("--readings")]);
    found
}

/// The command line's files, the pool's terminal plan's and the readings'.
#[derive(Debug, Default, PartialEq)]
struct Given {
    files: Files,
    manifest: PathBuf,
    readings: PathBuf,
}

/// The options of `argv`; why not, its two lines.
fn arguments(argv: &[OsString]) -> Result<Given, Refused> {
    let given = parse_with("read_rust", READ, STYLE, argv)?;
    let path = |name: &str| given.path(name).map(PathBuf::from).unwrap_or_default();
    Ok(Given {
        files: files(&given),
        manifest: path("--simulation-manifest"),
        readings: path("--readings"),
    })
}

/// What the action writes of `given`'s files, in read.py's order: the PDK,
/// the extracted netlist and its naming, the circuit, the calibration and
/// its catalog, the pool's plan, then the readings (`written`).
fn read(given: &Given) -> Result<(), Fault> {
    let files = &given.files;
    let (pdk, pdk_bytes, simulation_bytes) = calibration_files::pdk(files)?;
    let (spice, unnamed, extraction) = calibration_files::extracted(files)?;
    if let Some(problem) = unnamed {
        return Err(value_error(format!("{UNNAMED}{problem}")));
    }
    let (package, circuit) = calibration_files::circuit(files)?;
    let found = calibration_files::given(
        files,
        pdk_bytes,
        simulation_bytes,
        circuit,
        &spice,
        extraction,
    )?;
    let calibration = Calibration::new(&found, pdk.clone(), package, spice)?;
    let planned: Preparation = decoded(&calibration_files::read(&given.manifest)?)?;
    // SAFETY: the results' directories that the command line names are the
    // action's inputs, the solver target's outputs, which no build modifies
    // or truncates while the action runs.
    let mut results = unsafe { calibration_files::results(files, &planned.combined) };
    let cells = calibration_files::coefficients(files, &pdk)?;
    let readings = written(&calibration, &found, &planned, &mut results, &cells)?;
    std::fs::write(&given.readings, readings.encode_to_vec())
        .map_err(|error| Fault::Io(format!("{}: {error}", given.readings.display())))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    if let Err(fault) = read(&given) {
        eprintln!("{fault}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "read_rust_tests.rs"]
mod tests;
