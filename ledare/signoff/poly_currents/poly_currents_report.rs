// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly current check's program, of a block's
//! `:<block>_<pdk>_poly_currents_report` action (ledare/ledare.bzl), which
//! poly_currents_main.py was, and its guideline's, of the
//! `:<block>_<pdk>_narrow_poly_report` action, which narrow_poly_main.py
//! was (proposals/done/layout_in_rust.md, step 16g): this program built of each
//! hazard, `HAZARD`, its field of `Signoff` (BUILD.bazel's `rustc_env`):
//!
//!     poly_currents_report report --cells=<path> --circuit=<path>
//!         --pdk=gf180mcuD --descriptor=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --answers=<path>
//!         --report=<path> [--pool-part=deferred | --pool=<path>]
//!         [--pool-error=<path>] [--unrecorded=<k> [--unrecorded-error=<path>]]
//!         [--in-process]
//!
//! It reads the cells and the circuit that the block's layout action drew,
//! the PDK's descriptor, with the electromigration limits of the pool's
//! programs' answers file, its readings of the block's spec and of the
//! electromigration check's pool, and the PDK's answers of the check filled
//! from Ledare's estimates (`--answers`, signoff_answers.proto), in the
//! Python's order, and writes the report that the crate
//! `signoff_poly_currents` measures, as pool.py's `main` wrote it of
//! poly_currents.py's; its error names a declined column that would have
//! covered the use, but of readings built in process (`--in-process`),
//! whose error is the check's own. What it fails with it writes to stderr,
//! its class and words, and exits 1 (`fail`).

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_poly_currents::{Filled, Late, Target};
use signoff_pool_program::{
    Arguments, Pooled, Takes, arguments, cells, descriptor, fail, limited, message, refuse,
    uncovered, write,
};
use signoff_readings::{Failure, PoolReadings, Raised};

/// The hazard that this program holds, its field of `Signoff`.
const HAZARD: &str = env!("HAZARD");

/// The program's name, as its usage names it.
const PROGRAM: &str = env!("PROGRAM");

/// What the program takes beside what every pool check's does: the cells,
/// and the check's answers, whose fills' records a sweep may not make.
const TAKES: Takes = Takes {
    signoff: false,
    answers: true,
    cells: true,
    channels: false,
    records: true,
    limits: false,
    periods: false,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(PROGRAM, &argv, TAKES) {
        Ok(given) => given,
        Err(usage) => refuse(&usage),
    };
    if let Err(raised) = report(&given) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files, read in pool.py's order: the
/// PDK, the circuit, the pool's limits, the cells, the readings, and the
/// check's answers, as its `measure` read them first.
fn report(given: &Arguments) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let tree = cells(given, &package)?;
    let readings: PoolReadings = message(&given.readings)?;
    let answers: SignoffAnswers = message(&given.answers)?;
    let empty = signoff_rust_proto::ledare::Signoff::default();
    let filled = Filled {
        answers: answers.answers.as_option().unwrap_or(&empty),
        hazards: answers.fills.iter().map(|f| f.hazard.as_str()).collect(),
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
        // The fill's record, where the check asks for it: the answers
        // file's, or what making it in process raised (`unrecorded`).
        record: |k: usize| -> Result<EstimatedFigure, Failure> {
            match signoff_pool_program::unrecorded(given, k)? {
                Some(words) => Err(Failure::Reported(words)),
                None => Ok(answers.fills[k].clone()),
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
