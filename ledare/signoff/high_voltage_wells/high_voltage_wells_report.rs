//! The high-voltage wells' check's program, of a block's
//! `:<block>_<pdk>_high_voltage_wells_report` action (ledare/ledare.bzl),
//! which high_voltage_wells_main.py was (proposals/layout_in_rust.md, step
//! 16e), its Python's command line, pool.py's `main` with the cells:
//!
//!     high_voltage_wells_report report --cells=<path> --circuit=<path>
//!         --pdk=sky130A --descriptor=<path> --signoff=<path> --block=<label>
//!         --readings=<path> --pool-answers=<path> --report=<path>
//!         [--pool-part=deferred | --pool=<path>] [--pool-error=<path>]
//!
//! It reads the cells and the circuit that the block's layout action drew,
//! its readings of the block's spec and of the electromigration check's
//! pool, the PDK's descriptor, with the electromigration limits of the
//! pool's programs' answers file, and the PDK's sign-off file, whose answer
//! to the hazard it holds the wells by, and writes the report that the
//! crate `signoff_high_voltage_wells` measures, as pool.py's `main` wrote
//! it of high_voltage_wells.py's; its error names a declined column that
//! would have covered the use. What it fails with it writes to stderr, its
//! class and words, and exits 1 (`fail`).

use std::borrow::Cow;
use std::os::unix::ffi::OsStrExt;

use cell_tree::{Refusal, Tree};
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use signoff_devices::Terminals;
use signoff_high_voltage_wells::{Fault, Late};
use signoff_pool_program::{
    Arguments, Pooled, Takes, arguments, descriptor, fail, limited, message, read, refuse,
    uncovered, write,
};
use signoff_readings::{Class, PoolReadings, Raised, Readings};

/// The program's name, as its usage names it.
const PROGRAM: &str = "high_voltage_wells_report";

/// What the program takes beside what every pool check's does.
const TAKES: Takes = Takes {
    signoff: true,
    answers: false,
    cells: true,
    channels: false,
    records: false,
};

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv, TAKES) {
        Ok(given) => given,
        Err(usage) => refuse(PROGRAM, TAKES, &usage),
    };
    if let Err(raised) = report(&given) {
        fail(&raised);
    }
}

/// The error of a library that the tree refused, as `Library.FromString`
/// or `from_library` raised it.
fn refused_cells(refusal: Refusal) -> Raised {
    let class = match refusal.kind() {
        "DecodeError" => Class::DecodeError,
        "CellError" => Class::CellError,
        "RecursionError" => Class::RecursionError,
        _ => Class::ValueError,
    };
    Raised::new(class, refusal.to_string())
}

/// The cells that the block's layout action drew of `package`, its
/// circuit, as pool.py's `_cells` read them: a ValueError of the cells of
/// another top.
fn cells(given: &Arguments, package: &Package) -> Result<Tree, Raised> {
    let bytes = read(&given.cells)?;
    let library = Tree::decoded(&bytes).map_err(refused_cells)?;
    if library.top != package.top {
        return Err(Raised::new(
            Class::ValueError,
            format!(
                "{} has the cells of {}, not of {}",
                python_os::fs_words(given.cells.as_os_str().as_bytes()),
                library.top,
                package.top
            ),
        ));
    }
    Tree::of(library, bytes).map_err(refused_cells)
}

/// What the action writes of `given`'s files.
fn report(given: &Arguments) -> Result<(), Raised> {
    use buffa::Message;
    let pdk = descriptor(given)?;
    let package: Package = message(&given.circuit)?;
    let limits = limited(pdk, &message::<DescriptorAnswers>(&given.pool_answers)?)?;
    let tree = cells(given, &package)?;
    let readings: PoolReadings = message(&given.readings)?;
    // The PDK's answer to the hazard, of its sign-off file, as signoff.py's
    // `load` gives it.
    let signoff: signoff_rust_proto::ledare::Signoff = message(
        given
            .signoff
            .as_deref()
            .expect("--signoff, which `arguments` requires"),
    )?;
    signoff_file::whole(&limits.pdk, &signoff)?;
    let answer = signoff
        .high_voltage_wells
        .as_option()
        .cloned()
        .unwrap_or_default();
    // The pool's part, read where the check reads it, as the Python read
    // it there and nowhere else.
    let pool = || {
        let (part, source) = match signoff_pool_program::pool(given, &readings)? {
            Pooled::Refused(words) => {
                // What reading the pool in process raised that the check
                // reports, as the Python's `except` took it.
                return Err(Fault::Reported(words));
            }
            Pooled::Read(part, source) => (part, source),
        };
        let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault> {
            Ok(signoff_readings::device(&source, reading, device))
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
    let drawn = signoff_high_voltage_wells::Library {
        tree: &tree,
        package: &package,
    };
    let mut found = signoff_high_voltage_wells::measure_target(
        &drawn,
        &package,
        &limits.pdk,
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
