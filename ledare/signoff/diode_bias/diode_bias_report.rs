//! The diode bias check's program, of a block's
//! `:<block>_<pdk>_diode_bias_report` action (ledare/ledare.bzl), which
//! diode_bias_main.py was (proposals/layout_in_rust.md, step 16d):
//!
//!     diode_bias_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --signoff=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --answers=<path>
//!         --report=<path> [--pool-part=deferred]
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
    Arguments, arguments, columns, defer, descriptor, fail, limited, message, refuse, refused,
    uncovered, write,
};
use signoff_readings::{Class, PoolPart, PoolReadings, Raised, Readings};
use signoff_voltages::{Filled, Late, Terminals};

/// The descriptor's answers that a sign-off file mustn't answer, as
/// pdk.py's `IN_DESCRIPTOR` names them, and whether `found` answers each.
fn in_descriptor(found: &signoff_rust_proto::ledare::Signoff) -> [(&'static str, bool); 4] {
    [
        ("tap_distance", found.tap_distance.is_set()),
        ("voltages", found.voltages.is_set()),
        ("electromigration", found.electromigration.is_set()),
        ("matched_cuts", found.matched_cuts.is_set()),
    ]
}

/// `answers`, a PDK's sign-off file, refused as signoff.py's `whole`
/// refuses one that answers a hazard that the descriptor holds, of
/// `descriptor`'s PDK: a PdkError.
fn whole(
    descriptor: &pdk_rust_proto::ledare::Pdk,
    answers: &signoff_rust_proto::ledare::Signoff,
) -> Result<(), Raised> {
    let misplaced: Vec<String> = in_descriptor(answers)
        .into_iter()
        .filter(|(_, set)| *set)
        .map(|(field, _)| {
            format!(
                "{name}_signoff.txtpb answers {field}, which programs that draw or simulate \
                 read: answer it in {name}.txtpb",
                name = descriptor.name
            )
        })
        .collect();
    if misplaced.is_empty() {
        Ok(())
    } else {
        Err(Raised::new(Class::PdkError, misplaced.join("; ")))
    }
}

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv, true) {
        Ok(given) => given,
        Err(usage) => refuse("diode_bias_report", true, &usage),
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
    // The PDK's answer to the hazard, of its sign-off file, as signoff.py's
    // `load` gives it, then the check's answers.
    let signoff: signoff_rust_proto::ledare::Signoff = message(
        given
            .signoff
            .as_deref()
            .expect("--signoff, which `arguments` requires"),
    )?;
    whole(&limits.pdk, &signoff)?;
    let answer = signoff.diode_bias.as_option().cloned().unwrap_or_default();
    let answers: DescriptorAnswers = message(&given.answers)?;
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
        let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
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
    if !found.error.is_empty() {
        found.error = uncovered(&found.error, &limits)?;
    }
    write(&given.report, &found.encode_to_vec())
}
