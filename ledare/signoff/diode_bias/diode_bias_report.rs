// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias check's program, of a block's
//! `:<block>_<pdk>_diode_bias_report` action (ledare/ledare.bzl), which
//! diode_bias_main.py was (proposals/done/layout_in_rust.md, step 16d):
//!
//!     diode_bias_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --signoff=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --answers=<path>
//!         --report=<path> [--pool-part=deferred | --pool=<path>]
//!         [--pool-error=<path>]
//!         [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!         [--unrecorded=<k> [--unrecorded-error=<k>:<path>]]... [--in-process]
//!
//! An activity's period that names its plot's rows (readings.proto's
//! `Stored`) is read of the pool's results directories that the action
//! gives it, in the order that the readings action was given them, and of
//! no other plot.
//!
//! It reads what the voltage check's program reads, and the PDK's sign-off
//! file (`--signoff`), whose answer to the hazard it holds the diodes
//! by, and writes the report that the crate `signoff_diode_bias` measures,
//! as pool.py's `main` wrote it of diode_bias.py's. What it fails with it
//! writes to stderr, its class and words, and exits 1 (`fail`).

use std::borrow::Cow;

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use signoff_diode_bias::Fault;
use signoff_pool_program::{
    Arguments, Pooled, Takes, arguments, columns, descriptor, fail, limited, message, refuse,
    uncovered, write,
};
use signoff_readings::{Class, Plots, PoolReadings, Raised, Readings};
use signoff_voltages::{Filled, Late, Terminals};

/// What the program takes beside what every pool check's does.
const TAKES: Takes = Takes {
    signoff: true,
    answers: true,
    cells: false,
    channels: false,
    records: true,
    limits: false,
    periods: true,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments("diode_bias_report", &argv, TAKES) {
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

/// What the action writes of `given`'s files, its readings' periods
/// read of `plots`, the pool's results that they name.
fn report(given: &Arguments, plots: &Plots) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: PoolReadings = message(&given.readings)?;
    // The PDK's answer to the hazard, of its sign-off file, as signoff.py's
    // `load` gives it, then the check's answers.
    let signoff: signoff_rust_proto::ledare::Signoff = message(
        given
            .signoff
            .as_deref()
            .expect("--signoff, which `arguments` requires"),
    )?;
    signoff_file::whole(&limits.pdk, &signoff)?;
    let answer = signoff.diode_bias.as_option().cloned().unwrap_or_default();
    let answers: DescriptorAnswers = message(&given.answers)?;
    columns(&answers)?;
    let empty = pdk_rust_proto::ledare::DescriptorSignoff::default();
    let filled = Filled {
        answers: answers.answers.as_option().unwrap_or(&empty),
        fills: answers.fills.iter().collect(),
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
    // A file's readings and answers: its block under test, and its fills'
    // records whole.
    let late = Late {
        pool,
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Borrowed(Readings(&readings).dut()?))
        },
        // The fill's record, where the check asks for it: the answers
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
