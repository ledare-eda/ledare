// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The planner of the symmetry check's pool in Rust, one program for every
//! block and PDK (proposals/done/measurement_api.md, step 7, 7d), which plan.py
//! is, of the crate `symmetry_measure`:
//!
//!     plan_rust --block=<target> --pdk=<name> --descriptor=<path>
//!         --facts=<path> --extraction=<path> --circuit=<path>
//!         --parameters-file=<path>
//!         [--spec-file=<path> --requirements-file=<path>]
//!         [--estimate=<path> ...] [--taken-estimates=<path> ...]
//!         [--stress-coefficients=<path> ...]
//!         --simulation-plan-out=<path> --simulation-simulations-out=<path>
//!         [--simulation-previous=<path>] [--simulation-compiled=<path> ...]
//!         [--simulation-simulations=<path> ...]
//!         [--simulation-results=<set>=<path> ...]
//!         [--simulation-stage=<n>] [--simulation-stages=<n>]
//!         [--simulation-final]
//!
//! The netlist extracted from the layout is the extraction's typed result
//! (`--extraction`), a block's or a test's fixture's (calibration_files.rs,
//! `extracted`). It plans a stage of the calibration
//! of the drops at the typical DC state that the block's spec of data
//! declares, and of the passive units of its groups of resistors and
//! capacitors, whose samples deal Ledare's
//! estimates of a mismatch as the block takes them, after the stage before,
//! `--simulation-previous`, whose results it reads, each session held to
//! what it read back of Ledare's estimate of each finger's stress by the
//! coefficients of the PDK's estimates of it; it writes the stage's plan and
//! its simulations, which the PDK's compile program compiles.
//! At the last stage, `--simulation-final`, it refuses a calibration that
//! isn't done. It reads the PDK's descriptor, which its action gives, so
//! that the program carries none. What it fails with it writes to stderr,
//! `<class>: <words>`, and exits 1; a command line that it doesn't read,
//! its usage, exiting 2.

mod calibration_files;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::Message;
use calibration_files::{Files, block_options, files};
use preparation_rust_proto::ledare::spec::Preparation;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with, refusal};
use signoff_prepared::{Fault, decoded, last_stage, plan_stage, value_error, write_simulations};
use symmetry_measure::symmetry_plan::{Calibration, MAX_STAGES};

/// The program's options: the block's and its pool's (`block_options`),
/// and the stage's.
const PLAN: Program = Program {
    commands: &[],
    options,
};

/// No help; each stored option once.
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    let mut found = block_options();
    found.extend([
        path("--simulation-plan-out", true),
        path("--simulation-simulations-out", true),
        path("--simulation-previous", false),
        Option_::stored("--simulation-stage", false),
        Option_::stored("--simulation-stages", false),
        Option_::flag("--simulation-final"),
    ]);
    found
}

/// The command line's files, and the stage's: where its plan and its
/// simulations go, the plan of the stage before, the stage's number, the
/// stages that the pool allows a measurement, and whether this is the last.
#[derive(Debug, Default, PartialEq)]
struct Given {
    files: Files,
    plan: PathBuf,
    simulations: PathBuf,
    previous: Option<PathBuf>,
    stage: u32,
    stages: u32,
    last: bool,
}

/// The options of `argv`; why not, its two lines.
fn arguments(argv: &[OsString]) -> Result<Given, Refused> {
    let given = parse_with("plan_rust", PLAN, STYLE, argv)?;
    let path = |name: &str| given.path(name).map(PathBuf::from);
    let stages = match given.one("--simulation-stages") {
        "" => MAX_STAGES,
        words => words.parse().map_err(|_| {
            refusal(
                "plan_rust",
                PLAN,
                STYLE,
                "",
                format!("--simulation-stages={words:?} isn't a number of stages"),
            )
        })?,
    };
    let stage = match given.one("--simulation-stage") {
        "" => 0,
        words => words.parse().map_err(|_| {
            refusal(
                "plan_rust",
                PLAN,
                STYLE,
                "",
                format!("--simulation-stage={words:?} isn't a stage's number"),
            )
        })?,
    };
    Ok(Given {
        files: files(&given),
        plan: path("--simulation-plan-out").unwrap_or_default(),
        simulations: path("--simulation-simulations-out").unwrap_or_default(),
        previous: path("--simulation-previous"),
        stage,
        stages,
        last: given.given("--simulation-final"),
    })
}

/// Writes `data` to the file at `path`, the system's error where it can't.
fn write(path: &Path, data: &[u8]) -> Result<(), Fault> {
    std::fs::write(path, data).map_err(|error| Fault::Io(format!("{}: {error}", path.display())))
}

/// What the planner says where its last stage would plan more.
const EXCEEDED: &str = "symmetry calibration exceeded its allocated stages";

/// What the action writes of `given`'s files, in plan.py's order: the PDK,
/// the circuit, the extracted netlist and its naming, the calibration and
/// its catalog, then the stage after the previous one.
fn plan(given: &Given) -> Result<(), Fault> {
    let files = &given.files;
    let (pdk, pdk_bytes, facts_bytes) = calibration_files::pdk(files)?;
    let (package, circuit) = calibration_files::circuit(files)?;
    let (unnamed, extraction, extraction_bytes) = calibration_files::extracted(files)?;
    if let Some(problem) = unnamed {
        return Err(value_error(problem));
    }
    let found = calibration_files::given(
        files,
        pdk_bytes,
        facts_bytes,
        circuit,
        (extraction, extraction_bytes),
    )?;
    let calibration = Calibration::new(&found, pdk.clone(), package)?;
    let previous: Option<Preparation> = match &given.previous {
        Some(path) => Some(decoded(&calibration_files::read(path)?)?),
        None => None,
    };
    // SAFETY: the results' directories that the command line names are the
    // action's inputs, the solver target's outputs, which no build modifies
    // or truncates while the action runs.
    let mut results = unsafe {
        calibration_files::results(
            files,
            previous
                .as_ref()
                .map_or(&[][..], |found| &found.combined[..]),
        )?
    };
    let cells = calibration_files::coefficients(files, &pdk)?;
    // A passive unit's samples deal the block's choices of the simulator's
    // estimates, and a MOSFET unit's none (`Calibration::samples_of`).
    let stage = plan_stage(
        &calibration,
        &calibration.identity,
        &calibration.taken()?,
        previous.as_ref(),
        &mut results,
        &cells,
        given.stages,
        given.stage,
    )?;
    if given.last {
        last_stage(&stage, EXCEEDED)?;
    }
    write_simulations(&stage.simulations, &given.simulations)?;
    write(&given.plan, &stage.plan.encode_to_vec())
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
    if let Err(fault) = plan(&given) {
        eprintln!("{fault}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "plan_rust_tests.rs"]
mod tests;
