// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor current check's program, of a block's
//! `:<block>_<pdk>_resistor_currents_report` action (ledare/signoff_reports.bzl),
//! and its guideline's, of the `preferred_resistor_currents` action: this
//! program built of each hazard, `HAZARD` (BUILD.bazel's `rustc_env`):
//!
//!     resistor_currents_report report --circuit=<path> --pdk=<pdk>
//!         --descriptor=<path> --config=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --report=<path>
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!         [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!
//! An activity's period that names its plot's rows (readings.proto's
//! `Stored`) is read of the pool's results directories that the action
//! gives it, in the order that the readings action was given them, and of
//! no other plot.
//!
//! It reads the circuit that the block's layout action drew, its readings
//! of the block's spec and of the electromigration check's pool, the PDK's
//! descriptor, with the electromigration limits of the pool's programs'
//! answers file, and the check's `ResistorCurrents` configuration
//! (`--config`), and writes the report that the crate
//! `signoff_resistor_currents` measures; its error names a declined column
//! that would have covered the use. What it fails with it writes to stderr,
//! its class and words, and exits 1 (`fail`).

use std::borrow::Cow;
use std::path::Path;

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use signoff_devices::Terminals;
use signoff_pool_program::{
    Arguments, Pooled, Takes, descriptor, fail, limited, message, refuse, uncovered, write,
};
use signoff_readings::{Class, Plots, PoolReadings, Raised, Readings};
use signoff_resistor_currents::{Fault, Late};
use signoff_rust_proto::ledare::ResistorCurrents;
use toolbox_pool_config::{arguments_with_config, held_kind};

/// The hazard that this program holds, `resistor_currents` or
/// `preferred_resistor_currents`.
const HAZARD: &str = env!("HAZARD");

/// The program's name, as its usage names it.
const PROGRAM: &str = env!("PROGRAM");

/// What the program takes beside what every pool check's does and `--config`.
const TAKES: Takes = Takes {
    signoff: false,
    answers: false,
    cells: false,
    channels: false,
    records: false,
    limits: false,
    periods: true,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (given, configs) = match arguments_with_config(PROGRAM, &argv, TAKES, 1) {
        Ok(parsed) => parsed,
        Err(usage) => refuse(&usage),
    };
    // SAFETY: the results directories that the action gives are its
    // inputs, which no build modifies or truncates while it runs, and what
    // `report` reads of them is gone when it returns.
    let plots = unsafe { signoff_pool_program::plots(&given) };
    if let Err(raised) = report(&given, &configs[0], &plots) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files, its readings' periods
/// read of `plots`, the pool's results that they name.
fn report(given: &Arguments, config_path: &Path, plots: &Plots) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: PoolReadings = message(&given.readings)?;
    // Readings of the check's own kind alone (`held_kind`).
    held_kind(HAZARD, &readings.kind)?;
    let answer: ResistorCurrents = message(config_path)?;
    // The pool's part, read where the check reads it, as the Python read
    // it there and nowhere else.
    let pool = || {
        let (part, source) = match signoff_pool_program::pool(given, &readings)? {
            Pooled::Refused(words) => {
                // What reading the pool in process raised that the check
                // reports, as the Python's `except` took it.
                return Err(Fault::Reported(words));
            }
            Pooled::Read(part, source) => (part.timed(&source, plots)?, source),
        };
        let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault> {
            Ok(signoff_readings::current_device(
                &source, plots, reading, device,
            )?)
        };
        Ok((part, fetch))
    };
    // A file's readings: its block under test.
    let late = Late {
        pool,
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Borrowed(Readings(&readings).dut()?))
        },
    };
    let mut found = signoff_resistor_currents::measure_target(
        &package,
        &limits.pdk,
        HAZARD,
        &answer,
        &readings,
        late,
        &given.block,
    )
    .map_err(|fault| match fault {
        Fault::Raised(raised) => raised,
        Fault::Reported(words) => Raised::new(Class::ValueError, words),
        Fault::Pool(never) => match never {},
    })?;
    // The action's error names a declined column that would have covered
    // the use, as pool.py's `main` named it; a sweep's is the check's own,
    // as its Python's `measure` gave it in process.
    if !found.error.is_empty() && !given.in_process {
        found.error = uncovered(&found.error, &limits)?;
    }
    write(&given.report, &found.encode_to_vec())
}
