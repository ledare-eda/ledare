//! The voltage check's program, of a block's `:<block>_<pdk>_voltages_report`
//! action (ledare/ledare.bzl), which voltages_main.py was
//! (proposals/layout_in_rust.md, step 16d):
//!
//!     voltages_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --block=<label> --readings=<path>
//!         --pool-answers=<path> --answers=<path> --report=<path> [--pool-part=deferred]
//!
//! It reads the circuit that the block's layout action drew, its readings
//! of the block's spec and of the electromigration check's pool, the PDK's
//! descriptor, with the electromigration limits of the
//! pool's programs' answers file, and the check's own answers, and writes
//! the report that the crate `signoff_voltages` measures, binary, whether
//! or not the block passes, as pool.py's `main` wrote it of voltages.py's;
//! its error names a declined column that would have covered the use. What
//! it fails with it writes to stderr, its class and words, and exits 1, for
//! ledare/signoff/programs.py's helper to raise (`fail`).

use std::borrow::Cow;

use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use signoff_pool_program::{
    Arguments, arguments, columns, defer, descriptor, fail, limited, message, refuse, refused,
    uncovered, write,
};
use signoff_readings::{Class, PoolPart, PoolReadings, Raised, Readings};
use signoff_voltages::{Fault, Filled, Late};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv, false) {
        Ok(given) => given,
        Err(usage) => refuse("voltages_report", false, &usage),
    };
    if let Err(raised) = report(&given) {
        fail(&raised);
    }
}

/// What the action writes of `given`'s files.
fn report(given: &Arguments) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let readings: PoolReadings = message(&given.readings)?;
    let answers: DescriptorAnswers = message(&given.answers)?;
    // What descriptor_answers.py's `of` refuses of the check's answers.
    columns(&answers)?;
    let empty = pdk_rust_proto::ledare::DescriptorSignoff::default();
    let filled = Filled {
        answers: answers.answers.as_option().unwrap_or(&empty),
        fills: answers.fills.iter().collect(),
    };
    let pool_error = refused(given)?;
    let pool = || {
        if given.deferred {
            defer();
        }
        if let Some(words) = &pool_error {
            // What reading the pool in process raised that the check
            // reports, as the Python's `except` took it.
            return Err(Fault::Reported(words.clone()));
        }
        let part = PoolPart::of(&readings);
        let fetch = |reading: usize, device: usize| -> Result<signoff_voltages::Terminals, Fault> {
            Ok(signoff_readings::device(&readings, reading, device))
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
        record: |k: usize| -> Result<EstimatedFigure, Fault> { Ok(filled.fills[k].clone()) },
    };
    let mut found = signoff_voltages::measure_target(
        &package,
        &limits.pdk,
        &readings,
        late,
        &given.block,
        Some(&filled),
    )
    .map_err(|fault| match fault {
        Fault::Raised(raised) => raised,
        Fault::Voltages(words) | Fault::Reported(words) => Raised::new(Class::ValueError, words),
        Fault::Pool(never) => match never {},
    })?;
    if !found.error.is_empty() {
        found.error = uncovered(&found.error, &limits)?;
    }
    write(&given.report, &found.encode_to_vec())
}
