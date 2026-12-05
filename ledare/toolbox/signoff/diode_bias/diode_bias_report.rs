// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias check's program, of a block's
//! `:<block>_<pdk>_diode_bias_report` action (ledare/signoff_reports.bzl):
//!
//!     diode_bias_report report --circuit=<path> --pdk=<pdk>
//!         --descriptor=<path> --block=<label> --readings=<path>
//!         --pool-answers=<path> --config=<diode_bias.binpb>
//!         --config=<voltages_config.binpb> --report=<path>
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!         [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!         [--unrecorded=<k> [--unrecorded-error=<k>:<path>]]... [--in-process]
//!
//! An activity's period that names its plot's rows (readings.proto's
//! `Stored`) is read of the pool's results directories that the action
//! gives it, in the order that the readings action was given them, and of
//! no other plot.
//!
//! It reads the check's `DiodeBias` configuration (first `--config`) and
//! `VoltagesConfig` (second `--config`) in place of the whole sign-off
//! catalogue and `DescriptorAnswers`, and writes the report that the crate
//! `signoff_diode_bias` measures. What it fails with it writes to stderr, its
//! class and words, and exits 1 (`fail`).

use std::borrow::Cow;
use std::path::Path;

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use signoff_diode_bias::Fault;
use signoff_pool_program::{
    Arguments, Pooled, Takes, descriptor, fail, limited, message, refuse, uncovered, write,
};
use signoff_readings::{Class, Plots, PoolReadings, Raised, Readings};
use signoff_rust_proto::ledare::DiodeBias;
use signoff_voltages::{Filled, Late, Terminals};
use toolbox_pool_config::{arguments_with_config, held_kind};
use voltages_config_rust_proto::ledare::VoltagesConfig;

/// What the program takes beside what every pool check's does and `--config`.
const TAKES: Takes = Takes {
    signoff: false,
    answers: false,
    cells: false,
    channels: false,
    records: true,
    limits: false,
    periods: true,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (given, configs) = match arguments_with_config("diode_bias_report", &argv, TAKES, 2) {
        Ok(parsed) => parsed,
        Err(usage) => refuse(&usage),
    };
    // SAFETY: the results directories that the action gives are its
    // inputs, which no build modifies or truncates while it runs, and what
    // `report` reads of them is gone when it returns.
    let plots = unsafe { signoff_pool_program::plots(&given) };
    if let Err(raised) = report(&given, &configs[0], &configs[1], &plots) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files, its readings' periods
/// read of `plots`, the pool's results that they name.
fn report(
    given: &Arguments,
    diode_bias_path: &Path,
    voltages_path: &Path,
    plots: &Plots,
) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: PoolReadings = message(&given.readings)?;
    // Readings of the check's own kind alone (`held_kind`).
    held_kind("diode_bias", &readings.kind)?;
    let answer: DiodeBias = message(diode_bias_path)?;
    let voltages: VoltagesConfig = message(voltages_path)?;
    let empty = pdk_rust_proto::ledare::Voltages::default();
    let filled = Filled {
        own: voltages.own.as_option().unwrap_or(&empty),
        answers: voltages.answers.as_option().unwrap_or(&empty),
        fills: voltages.fills.iter().collect(),
    };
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
            Ok(signoff_readings::device(&source, plots, reading, device)?)
        };
        Ok((part, fetch))
    };
    // A file's readings and configuration: its block under test, and its
    // fills' records whole.
    let late = Late {
        pool,
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Borrowed(Readings(&readings).dut()?))
        },
        // The fill's record, where the check asks for it: the config
        // file's, or what making it in process raised (`unrecorded`).
        record: |k: usize| -> Result<EstimatedFigure, Fault> {
            match signoff_pool_program::unrecorded(given, k)? {
                Some(words) => Err(Fault::Reported(words)),
                None => Ok(filled.fills[k].clone()),
            }
        },
    };
    let mut found = signoff_diode_bias::measure_target(
        &package,
        &limits.pdk,
        &answer,
        &readings,
        late,
        &given.block,
        Some(&filled),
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
