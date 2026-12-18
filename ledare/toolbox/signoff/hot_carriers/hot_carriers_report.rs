// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's program, of a block's
//! `:<block>_<pdk>_hot_carriers_report` action (ledare/signoff_reports.bzl),
//! which hot_carriers_main.py was (proposals/done/layout_in_rust.md, step
//! 16f), its Python's command line, pool.py's `main` with the check's own
//! readings, and the tool's configuration in place of the answers
//! (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.16):
//!
//!     hot_carriers_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --block=<label> --readings=<path>
//!         --pool-answers=<path> --config=<path> --report=<path>
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!         [--channels-part=deferred | --channels=<path>]
//!         [--channels-error=<path>] [--simulation-results=<set>=<path> ...]
//!         [--model-set=<set> ...]
//!         [--unrecorded=<k> [--unrecorded-error=<path>]] [--in-process]
//!
//! It reads the circuit that the block's layout action drew, its readings
//! of the block's spec and the electromigration check's pool (both DC states
//! and activity channel currents, channel_readings.proto's
//! `HotCarriersReadings`),
//! which it refuses where they state no kind or another check's
//! (`held_kind`), the PDK's descriptor, with the electromigration limits of
//! the pool's programs' answers file, and the tool's configuration, the
//! PDK's answer of the check filled from the PDK package's estimates
//! (`--config`, hot_carriers_config.proto, `hot_carriers_config`), and
//! writes the report that the crate `signoff_hot_carriers` measures, as
//! pool.py's `main` wrote it of hot_carriers.py's; its error names a
//! declined column that would have covered the use. Of readings built in
//! process, each pool's part is apart, read where the check reads it, the
//! channels of their arrays' shapes (channels_part.proto), and the fills'
//! records that couldn't be made named (`--unrecorded`); a sweep's error is
//! the check's own (`--in-process`). A period of channels that names its
//! plot's rows is read of the electromigration pool's results directories
//! that the action gives it, in the order that the readings action was given
//! them (`--simulation-results`), and of no other plot.
//! What it fails with it writes to stderr, its class and words, and exits 1
//! (`fail`).

use std::borrow::Cow;

use std::path::Path;

use channel_readings_rust_proto::ledare::HotCarriersReadings;
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use hot_carriers_config_rust_proto::ledare::HotCarriersConfig;
use signoff_hot_carriers::{Channels, Fault, Filled, Late, Nd};
use signoff_pool_program::{
    Arguments, Part, Pooled, Takes, descriptor, fail, limited, message, refuse, uncovered, write,
};
use signoff_readings::{At, Class, Dict, Plots, PoolPart, PoolReadings, Raised, Readings};
use signoff_rust_proto::ledare::HazardAnswers;
use toolbox_pool_config::{arguments_with_config, held_kind};

/// The program's name, as its usage names it.
const PROGRAM: &str = "hot_carriers_report";

/// The readings that it reads, its tool's `readings`.
const KIND: &str = "hot_carriers";

/// What the program takes beside what every pool check's does and
/// `--config`: the activity channel readings part apart (for in-process
/// callers), the electromigration pool's results directories for stored
/// periods, and the fills' records that couldn't be made in process.
const TAKES: Takes = Takes {
    signoff: false,
    answers: false,
    cells: false,
    channels: true,
    records: true,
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

/// What the action writes of `given`'s files and the tool's configuration
/// at `config_path`, its channels' periods read of `plots`, the pool of
/// channels' results that they name.
fn report(given: &Arguments, config_path: &Path, plots: &Plots) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: HotCarriersReadings = message(&given.readings)?;
    // Readings of the check's own kind alone (`held_kind`).
    held_kind(KIND, &readings.kind)?;
    // The PDK's answer filled from the PDK package's estimates, the tool's
    // configuration, as the Python's `measure` read the answers first.
    let config: HotCarriersConfig = message(config_path)?;
    let HotCarriersReadings {
        pool,
        channels,
        failure,
        failure_type,
        ..
    } = readings;
    let pool: PoolReadings = pool.into_option().unwrap_or_default();
    // The catalogue of the hazard's answer alone, which is all that the
    // crate reads of it.
    let answers = HazardAnswers {
        hot_carriers: config.answers.clone(),
        ..Default::default()
    };
    let filled = Filled {
        answers: &answers,
        hazards: config.fills.iter().map(|f| f.hazard.as_str()).collect(),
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
        // The fill's record, where the check asks for it: the
        // configuration's, or what making it in process raised
        // (`unrecorded`).
        record: |k: usize| -> Result<EstimatedFigure, Fault> {
            match signoff_pool_program::unrecorded(given, k)? {
                Some(words) => Err(Fault::Reported(words)),
                None => Ok(config.fills[k].clone()),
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
