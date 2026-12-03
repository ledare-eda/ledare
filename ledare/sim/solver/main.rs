// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Simulates one solver session (`solver_kernel::execute`) for
//! `LedareSimulate` (ledare/spec/simulation.bzl) and `kernel.execute`
//! (ledare/sim/kernel.py). See `solver_kernel::Arguments` for the command
//! line. It reads a SessionRequest and writes the session's files: a
//! SessionResult of its digest and text outputs, and each plot's Arrow file.
//!
//! On failure it prints the reason to stderr. Its exit status lets
//! `kernel.execute` raise `SimulationError` (1) for a failed session,
//! `SimulationTimeout` (3) for an ngspice deadline, or `OSError` (4) if
//! the kernel could not create the session, write files, start ngspice, or
//! find it in the runfiles, where two of the session's files are one file
//! on its filesystem, or where a file that it published doesn't open at the
//! path that it was given. A bad command line exits 2, and so do a flag
//! given more than once (but `--plot` and `--env`, whose names are each
//! given once), files to write at other paths than those that the kernel
//! derives, two of their names equal ignoring ASCII case, and a session's
//! directory that isn't absent or empty (`solver_kernel::Arguments`).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use prost::Message;
use session_proto::ledare::sim::SessionRequest;
use solver_kernel::{Error, Solver};

/// //third_party/ngspice's launcher, in the kernel's runfiles.
const NGSPICE: &str = env!("NGSPICE_RLOCATION");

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
    solver_kernel::execute(&request, &given.model_root, &solver, &given.files).map_err(|error| {
        let status = match error {
            Error::Failed(_) => FAILED,
            Error::Timeout(_) => TIMEOUT,
            Error::Io(_) => IO,
            Error::Usage(_) => USAGE,
        };
        (error, status)
    })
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
