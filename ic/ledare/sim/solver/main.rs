//! Simulates one solver session (`solver_kernel::execute`), as every
//! `LedareSimulate` action (ic/ledare/spec/simulation.bzl) and
//! `kernel.execute` (ic/ledare/sim/kernel.py) run it; see
//! `solver_kernel::Arguments` for its command line. It reads a
//! SessionRequest and writes its SessionResult.
//!
//! It prints why it fails on stderr, and exits with a status that says
//! which failure it was, which `kernel.execute` raises as its own: 1 where
//! the session failed (`SimulationError`), 3 where ngspice ran past its
//! deadline (`SimulationTimeout`), 4 where the kernel's own I/O failed
//! (`OSError`), as where it can't make the session's directory, write its
//! files, start ngspice or find it in its runfiles, and 2 where its command
//! line is wrong.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use prost::Message;
use session_proto::ledare::sim::SessionRequest;
use solver_kernel::{Error, Solver};

/// //tools/ngspice's launcher, in the kernel's runfiles.
const NGSPICE: &str = "_main/tools/ngspice/ngspice";

/// The exit status where the session failed: ngspice failed, or what it
/// wrote is wrong.
const FAILED: u8 = 1;

/// The exit status where the command line is wrong.
const USAGE: u8 = 2;

/// The exit status where ngspice ran past its deadline.
const TIMEOUT: u8 = 3;

/// The exit status where the kernel's own I/O failed, not the session.
const IO: u8 = 4;

/// The ngspice of the kernel's runfiles, and the environment in which its
/// launcher finds its files: an absolute RUNFILES_DIR, as ngspice runs in
/// the session's directory.
fn bundled() -> Result<(PathBuf, Vec<(OsString, OsString)>), String> {
    // The launcher finds ngspice's files in a directory of runfiles, which a
    // manifest isn't, and `find_runfiles_dir` asserts where one is named.
    if std::env::var_os("RUNFILES_MANIFEST_FILE").is_some_and(|value| !value.is_empty()) {
        return Err(format!(
            "ngspice is not in the runfiles: RUNFILES_MANIFEST_FILE names a \
             manifest, and ngspice's launcher ({NGSPICE}) needs a directory \
             of runfiles; give the kernel --ngspice"
        ));
    }
    let found = runfiles::find_runfiles_dir()
        .map_err(|cause| format!("ngspice is not in the runfiles: {cause}"))?;
    let directory = std::env::current_dir()
        .map_err(|cause| format!("no working directory: {cause}"))?
        .join(found);
    let ngspice = directory.join(NGSPICE);
    if !ngspice.is_file() {
        return Err(format!("ngspice is not in the runfiles ({NGSPICE})"));
    }
    Ok((ngspice, vec![("RUNFILES_DIR".into(), directory.into())]))
}

fn run() -> Result<(), (Error, u8)> {
    let usage = |message: String| (Error::Failed(message), USAGE);
    let given = solver_kernel::arguments(std::env::args_os().skip(1)).map_err(usage)?;
    let io = |message: String| (Error::Io(message), IO);
    let (ngspice, environment) = match given.ngspice {
        Some(ngspice) => (ngspice, given.environment),
        None => bundled().map_err(io)?,
    };
    let solver = Solver {
        ngspice,
        environment,
        deadline: given.deadline,
    };
    let bytes = std::fs::read(&given.request)
        .map_err(|cause| io(format!("can't read {}: {cause}", given.request.display())))?;
    let request = SessionRequest::decode(bytes.as_slice()).map_err(|cause| {
        let message = format!("can't decode {}: {cause}", given.request.display());
        (Error::Failed(message), FAILED)
    })?;
    let result = solver_kernel::execute(&request, &given.model_root, &solver).map_err(|error| {
        let status = match error {
            Error::Failed(_) => FAILED,
            Error::Timeout(_) => TIMEOUT,
            Error::Io(_) => IO,
        };
        (error, status)
    })?;
    std::fs::write(&given.output, result.encode_to_vec())
        .map_err(|cause| io(format!("can't write {}: {cause}", given.output.display())))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((error, status)) => {
            eprintln!("{error}");
            ExitCode::from(status)
        }
    }
}
