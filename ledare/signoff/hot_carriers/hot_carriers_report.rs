// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's program, of a block's
//! `:<block>_<pdk>_hot_carriers_report` action (ledare/ledare.bzl), which
//! hot_carriers_main.py was (proposals/done/layout_in_rust.md, step 16f), its
//! Python's command line, pool.py's `main` with the check's own readings:
//!
//!     hot_carriers_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --block=<label> --readings=<path>
//!         --pool-answers=<path> --answers=<path> --report=<path>
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!         [--channels-part=deferred | --channels=<path>]
//!         [--channels-error=<path>] [--channel-results=<path> ...]
//!         [--unrecorded=<k> [--unrecorded-error=<path>]] [--in-process]
//!
//! It reads the circuit that the block's layout action drew, its readings
//! of the block's spec, the electromigration check's pool and the check's
//! own pool of channels (channel_readings.proto's `HotCarriersReadings`),
//! the PDK's descriptor, with the electromigration limits of the pool's
//! programs' answers file, and the PDK's answers of the check filled from
//! Ledare's estimates (`--answers`, signoff_answers.proto), and writes the
//! report that the crate `signoff_hot_carriers` measures, as pool.py's
//! `main` wrote it of hot_carriers.py's; its error names a declined column
//! that would have covered the use. Of readings built in process, each
//! pool's part is apart, read where the check reads it, the channels of
//! their arrays' shapes (channels_part.proto), and the fills' records that
//! couldn't be made named (`--unrecorded`); a sweep's error is the check's
//! own (`--in-process`). A period of channels that names its plot's rows is
//! read of the pool of channels' results directories that the action gives
//! it, in the order that the readings action was given them
//! (`--channel-results`), and of no other plot.
//! What it fails with it writes to stderr, its class and words, and exits 1
//! (`fail`).

use std::borrow::Cow;

use channel_readings_rust_proto::ledare::HotCarriersReadings;
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_hot_carriers::{Channels, Fault, Filled, Late, Nd};
use signoff_pool_program::{
    Arguments, Part, Pooled, Takes, arguments, descriptor, fail, limited, message, refuse,
    uncovered, write,
};
use signoff_readings::{At, Class, Dict, Plots, PoolPart, PoolReadings, Raised, Readings};

/// The program's name, as its usage names it.
const PROGRAM: &str = "hot_carriers_report";

/// What the program takes beside what every pool check's does: the check's
/// answers, and its own pool's part apart.
const TAKES: Takes = Takes {
    signoff: false,
    answers: true,
    cells: false,
    channels: true,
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
    // SAFETY: the results directories that the action gives are its
    // inputs, which no build modifies or truncates while it runs, and what
    // `report` reads of them is gone when it returns.
    let plots = unsafe { signoff_pool_program::plots(&given) };
    if let Err(raised) = report(&given, &plots) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files, its channels' periods read
/// of `plots`, the pool of channels' results that they name.
fn report(given: &Arguments, plots: &Plots) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: HotCarriersReadings = message(&given.readings)?;
    // The PDK's answers filled from Ledare's estimates, as the Python's
    // `measure` read them first (signoff_answers.py's `read`).
    let answers: SignoffAnswers = message(&given.answers)?;
    let HotCarriersReadings {
        pool,
        channels,
        failure,
        failure_type,
        ..
    } = readings;
    let pool: PoolReadings = pool.into_option().unwrap_or_default();
    let empty = signoff_rust_proto::ledare::Signoff::default();
    let filled = Filled {
        answers: answers.answers.as_option().unwrap_or(&empty),
        hazards: answers.fills.iter().map(|f| f.hazard.as_str()).collect(),
    };
    // The pool's part, read where the check reads it, as the Python read
    // it there and nowhere else.
    let part = || -> Result<PoolPart, Fault> {
        match signoff_pool_program::pool(given, &pool)? {
            // What reading the pool in process raised that the check
            // reports, as the Python's `except` took it.
            Pooled::Refused(words) => Err(Fault::Reported(words)),
            Pooled::Read(part, _) => Ok(part),
        }
    };
    // The channels, likewise: the readings' own, or apart, each held.
    let channels_read = move || -> Result<(Dict<At, Channels>, _), Fault> {
        let found = match signoff_pool_program::channels(given)? {
            Part::InFile => signoff_hot_carriers::channels::of_file(HotCarriersReadings {
                channels,
                failure,
                failure_type,
                ..Default::default()
            })?,
            Part::Refused(words) => return Err(Fault::Reported(words)),
            Part::Given(path) => signoff_hot_carriers::channels::of_part(message(&path)?)?,
        };
        // Held channels hold every series, and fetch none.
        let fetch = |k: usize| -> Result<Nd<f64>, Fault> {
            Err(Fault::Raised(Raised::new(
                Class::ValueError,
                format!("the channels hold no series {k} to fetch"),
            )))
        };
        Ok((found, fetch))
    };
    let late = Late {
        pool: part,
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(Readings(&pool).dut()?)) },
        channels: channels_read,
        // The fill's record, where the check asks for it: the answers
        // file's, or what making it in process raised (`unrecorded`).
        record: |k: usize| -> Result<EstimatedFigure, Fault> {
            match signoff_pool_program::unrecorded(given, k)? {
                Some(words) => Err(Fault::Reported(words)),
                None => Ok(answers.fills[k].clone()),
            }
        },
    };
    let mut found = signoff_hot_carriers::measure_target(
        &package,
        &limits.pdk,
        &filled,
        &pool,
        late,
        &given.block,
        plots,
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
