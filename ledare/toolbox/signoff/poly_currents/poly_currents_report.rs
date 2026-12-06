// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly current check's program, of a block's
//! `:<block>_<pdk>_poly_currents_report` action (ledare/signoff_reports.bzl),
//! and its guideline's, of the `:<block>_<pdk>_narrow_poly_report` action:
//! this program built of each hazard, `HAZARD` (BUILD.bazel's `rustc_env`):
//!
//!     poly_currents_report report --cells=<path> --circuit=<path>
//!         --pdk=<pdk> --descriptor=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --config=<path>
//!         --report=<path> [--pool-part=deferred | --pool=<path>]
//!         [--pool-error=<path>] [--unrecorded=<k> [--unrecorded-error=<path>]]
//!         [--in-process]
//!
//! It reads the cells and the circuit that the block's layout action drew,
//! the PDK's descriptor, with the electromigration limits of the pool's
//! programs' answers file, its readings of the block's spec and of the
//! electromigration check's pool, and the tool's own compiled
//! `PolyCurrentsConfig` (`--config`, poly_currents_config.proto), and writes
//! the report that the crate `signoff_poly_currents` measures; its error names
//! a declined column that would have covered the use, but of readings built in
//! process (`--in-process`), whose error is the check's own. What it fails
//! with it writes to stderr, its class and words, and exits 1 (`fail`).

use std::path::Path;

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use poly_currents_config_rust_proto::ledare::PolyCurrentsConfig;
use signoff_poly_currents::{Filled, Late, Target};
use signoff_pool_program::{
    Arguments, Pooled, Takes, cells, descriptor, fail, limited, message, refuse, uncovered, write,
};
use signoff_readings::{Failure, PoolReadings, Raised};
use toolbox_pool_config::{arguments_with_config, held_kind};

/// The hazard that this program holds, its field of `HazardAnswers`.
const HAZARD: &str = env!("HAZARD");

/// The program's name, as its usage names it.
const PROGRAM: &str = env!("PROGRAM");

/// What the program takes beside what every pool check's does and `--config`:
/// the cells, and unrecorded fills that a sweep may not make.
const TAKES: Takes = Takes {
    signoff: false,
    answers: false,
    cells: true,
    channels: false,
    records: true,
    limits: false,
    periods: false,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (given, configs) = match arguments_with_config(PROGRAM, &argv, TAKES, 1) {
        Ok(parsed) => parsed,
        Err(usage) => refuse(&usage),
    };
    if let Err(raised) = report(&given, &configs[0]) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files: the PDK, the circuit, the pool's
/// limits, the cells, the readings, and the check's compiled configuration.
fn report(given: &Arguments, config_path: &Path) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let tree = cells(given, &package)?;
    let readings: PoolReadings = message(&given.readings)?;
    // Readings of the check's own kind alone (`held_kind`).
    held_kind(HAZARD, &readings.kind)?;
    let config: PolyCurrentsConfig = message(config_path)?;
    let empty_answer = signoff_rust_proto::ledare::PolyCurrents::default();
    let empty_resistance = pdk_rust_proto::ledare::LayerResistance::default();
    let filled = Filled {
        answer: config.answers.as_option().unwrap_or(&empty_answer),
        poly_resistance: config
            .poly_resistance
            .as_option()
            .unwrap_or(&empty_resistance),
        hazards: config.fills.iter().map(|f| f.hazard.as_str()).collect(),
    };
    let late = Late {
        // The pool's part, read where the check reads it, as the Python
        // read it there and nowhere else.
        pool: || match signoff_pool_program::pool(given, &readings)? {
            // What reading the pool in process raised that the check
            // reports, as the Python's `except` took it.
            Pooled::Refused(words) => Err(Failure::Reported(words)),
            Pooled::Read(part, _) => signoff_poly_currents::currents(part),
        },
        // The fill's record, where the check asks for it: the config
        // file's, or what making it in process raised (`unrecorded`).
        record: |k: usize| -> Result<EstimatedFigure, Failure> {
            match signoff_pool_program::unrecorded(given, k)? {
                Some(words) => Err(Failure::Reported(words)),
                None => Ok(config.fills[k].clone()),
            }
        },
    };
    let target = Target {
        tree: &tree,
        package: &package,
        pdk: &limits.pdk,
        readings: &readings,
        target: &given.block,
    };
    let mut found = signoff_poly_currents::measure_target(&target, HAZARD, &filled, late)?;
    // The action's error names a declined column that would have covered
    // the use, as pool.py's `main` named it; a sweep's is the check's own,
    // as its Python's `measure` gave it in process.
    if !found.error.is_empty() && !given.in_process {
        found.error = uncovered(&found.error, &limits)?;
    }
    write(&given.report, &found.encode_to_vec())
}
