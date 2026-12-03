// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration check's program, of a block's
//! `:<block>_<pdk>_electromigration_report` action (ledare/ledare.bzl),
//! which main.py was (proposals/done/layout_in_rust.md, step 16g):
//!
//!     electromigration_report report --cells=<path> --circuit=<path>
//!         --pdk=gf180mcuD --descriptor=<path> --block=<label>
//!         --answers=<path> --readings=<path> --report=<path>
//!         [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!         [--in-process]
//!
//! It reads the cells and the circuit that the block's layout action drew,
//! its readings of the block's spec and of its pool, the PDK's descriptor,
//! and the check's answers file, the PDK's electromigration limits filled
//! from Ledare's estimates as the block takes those that the pool's
//! planning reads (ledare/pdk/answers.bzl), and writes the report that the
//! crate `signoff_electromigration` measures (check.rs), binary, whether or
//! not the layout passes, as main.py wrote it: its error names a declined
//! column above the PDK's hottest that would have covered the use, but of
//! readings built in process (`--in-process`), as a sweep and a test read
//! them, whose error is the check's own, as check.py's `measure_layout`
//! gave it. An activity's period that names its plot's rows is read of the
//! pool's results directories that the action gives it, in the order that
//! the readings action was given them, and of no other plot. What it fails
//! with it writes to stderr, its class and words, and exits 1 (`fail`).

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use signoff_electromigration::{Check, Limits, Measured, currents, measure_target};
use signoff_pool_program::{
    Arguments, Pooled, Takes, arguments, cells, descriptor, fail, limited, message, refuse,
    uncovered, write,
};
use std::collections::HashMap;
use std::rc::Rc;

use signoff_readings::{At, Class, Dict, Failure, Plots, PoolReadings, Raised, Stored};

/// The program's name, as its usage names it.
const PROGRAM: &str = "electromigration_report";

/// What the program takes beside what every pool check's does: the cells,
/// and the check's own answers, which hold the limits in place of the pool's
/// programs'.
const TAKES: Takes = Takes {
    signoff: false,
    answers: true,
    cells: true,
    channels: false,
    records: false,
    limits: true,
    periods: true,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(PROGRAM, &argv, TAKES) {
        Ok(given) => given,
        Err(usage) => refuse(&usage),
    };
    // SAFETY: the results directories that the action gives are its
    // inputs, which no build modifies or truncates while it runs, and what
    // `report` reads of them is gone when it returns.
    let plots = unsafe { signoff_pool_program::plots(&given) };
    if let Err(raised) = report(&given, &plots) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files, read in main.py's order: the
/// PDK, its limits of the answers, its rules, the circuit, the cells and
/// the readings, whose periods are read of `plots`, the pool's results
/// that they name.
fn report(given: &Arguments, plots: &Plots) -> Result<(), Raised> {
    let pdk = descriptor(given)?;
    let answers: DescriptorAnswers = message(&given.answers)?;
    let limits = limited(pdk, &answers)?;
    let fills = Limits::of(&answers)?;
    // A descriptor whose rules don't read refuses every check, as main.py's
    // `Tech` raised it (core_extension.rs's `raised`).
    let tech = tech::Tech::new(limits.pdk.clone()).map_err(|error| {
        let class = match error {
            tech::Error::Rules(_) => Class::TechError,
            tech::Error::NoGrid => Class::ZeroDivisionError,
            tech::Error::Overflow => Class::OverflowError,
            tech::Error::NoStep => Class::IndexError,
        };
        Raised::new(class, error.to_string())
    })?;
    let package: Package = message(&given.circuit)?;
    let tree = cells(given, &package)?;
    let readings: PoolReadings = message(&given.readings)?;
    // The pool's part, read where the check reads it, as the Python read
    // it there and nowhere else.
    let pool = || -> Result<Dict<At, Measured>, Failure> {
        match signoff_pool_program::pool(given, &readings)? {
            // What reading the pool in process raised that the check
            // reports, as the Python's `except` took it.
            Pooled::Refused(words) => Err(Failure::Reported(words)),
            Pooled::Read(part, source) => {
                // One `Stored` of each period of values, which the readings
                // that share it share, so that the check measures it once.
                let mut shared: HashMap<usize, Rc<Stored>> = HashMap::new();
                currents(
                    &part,
                    |reading, device| {
                        signoff_readings::current_device(&source, plots, reading, device)
                    },
                    |reading| {
                        let holder = signoff_readings::holder(&source.currents, reading)?;
                        let stored = signoff_readings::stored(&source.currents, holder)?;
                        Ok(shared
                            .entry(holder)
                            .or_insert_with(|| Rc::new(stored.clone()))
                            .clone())
                    },
                )
            }
        }
    };
    let check = Check {
        tree: &tree,
        package: &package,
        pdk: &limits.pdk,
        tech: &tech,
        readings: &readings,
        plots,
        target: &given.block,
        limits: Some(&fills),
    };
    // The action's error names a declined column that would have covered
    // the use, as main.py's `measure_target` named it; a sweep's and a
    // test's is the check's own.
    let found = measure_target(&check, pool, |words| {
        if given.in_process {
            Ok(words.to_string())
        } else {
            uncovered(words, &limits)
        }
    })?;
    write(&given.report, &found.encode_to_vec())
}
