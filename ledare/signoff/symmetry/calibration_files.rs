// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry calibration's programs in Rust, its pool's planner
//! (plan_rust.rs) and its readings' writer (read_rust.rs), read of their
//! command lines and of their files, each as plan.py and read.py read
//! theirs, a file named by its path: the block's target, the PDK by its
//! name and its descriptor, the circuit that the layout action drew, the
//! extracted netlist, the block's parameters, its spec of data's hooks and
//! its use's requirements, together; Ledare's estimates of a mismatch on
//! the process, each the part that programs read, the names of those that
//! the block declines and its own figures; the coefficients of the PDK's
//! estimates of each finger's stress, each its estimate's part; and the
//! pool's results.

use std::path::PathBuf;

use circuit_rust_proto::ledare::Package;
use estimate_part_rust_proto::ledare::EstimatePart;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::CombinedSession;
use signoff_command::{Arguments, Option_};
use signoff_pool_program as program;
use signoff_prepared::{Cells, Fault, cells, decoded};
use spec_decode::results::Results;
use symmetry_measure::symmetry_plan::Given;

/// The options that both programs take, of the block and its pool's
/// results.
pub fn block_options() -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        Option_::stored("--block", true).nonempty(),
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--extracted", true),
        path("--circuit", true),
        path("--parameters-file", true),
        path("--spec-file", false).together("spec"),
        path("--requirements-file", false).together("spec"),
        Option_::appended("--estimate").path(),
        Option_::appended("--declined-estimate"),
        Option_::appended("--estimate-override"),
        Option_::appended("--stress-coefficients").path(),
        Option_::appended("--simulation-results").path(),
        Option_::appended("--simulation-mismatch-results").path(),
    ]
}

/// The files and the words that `block_options` reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub block: String,
    pub pdk: String,
    pub descriptor: PathBuf,
    pub extracted: PathBuf,
    pub circuit: PathBuf,
    pub parameters: PathBuf,
    pub spec: Option<PathBuf>,
    pub requirements: Option<PathBuf>,
    pub estimates: Vec<PathBuf>,
    pub declined: Vec<String>,
    pub overrides: Vec<String>,
    pub stress: Vec<PathBuf>,
    pub results: Vec<PathBuf>,
    pub mismatch_results: Vec<PathBuf>,
}

/// The files of `given`, a command line of `block_options`.
pub fn files(given: &Arguments) -> Files {
    let path = |name: &str| given.path(name).map(PathBuf::from);
    let paths = |name: &str| given.paths(name).into_iter().map(PathBuf::from).collect();
    let words = |name: &str| given.all(name).into_iter().map(str::to_string).collect();
    Files {
        block: given.one("--block").to_string(),
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor").unwrap_or_default(),
        extracted: path("--extracted").unwrap_or_default(),
        circuit: path("--circuit").unwrap_or_default(),
        parameters: path("--parameters-file").unwrap_or_default(),
        spec: path("--spec-file"),
        requirements: path("--requirements-file"),
        estimates: paths("--estimate"),
        declined: words("--declined-estimate"),
        overrides: words("--estimate-override"),
        stress: paths("--stress-coefficients"),
        results: paths("--simulation-results"),
        mismatch_results: paths("--simulation-mismatch-results"),
    }
}

/// The bytes of the file at `path`, the system's error where it can't be
/// read, under the name of Python's `OSError` of it.
pub fn read(path: &std::path::Path) -> Result<Vec<u8>, Fault> {
    program::read(path).map_err(Fault::Raised)
}

/// The PDK's descriptor of `files` and its bytes, as read: of the PDK that
/// it names, else the FileNotFoundError of pdk.py's `load`.
pub fn pdk(files: &Files) -> Result<(Pdk, Vec<u8>), Fault> {
    let found = program::descriptor(&program::Arguments {
        pdk: files.pdk.clone(),
        descriptor: files.descriptor.clone(),
        ..Default::default()
    })
    .map_err(Fault::Raised)?;
    Ok((found, read(&files.descriptor)?))
}

/// The circuit that the layout action drew, and its bytes, as read.
pub fn circuit(files: &Files) -> Result<(Package, Vec<u8>), Fault> {
    let bytes = read(&files.circuit)?;
    Ok((decoded(&bytes)?, bytes))
}

/// What the pool is of, of `files`, whose descriptor, circuit and
/// extracted netlist are `pdk`, `circuit` and `spice`.
pub fn given(files: &Files, pdk: Vec<u8>, circuit: Vec<u8>, spice: &str) -> Result<Given, Fault> {
    Ok(Given {
        block: files.block.clone(),
        pdk,
        circuit,
        extracted: spice.to_string(),
        spec: files.spec.as_deref().map(read).transpose()?,
        parameters: read(&files.parameters)?,
        requirements: files.requirements.as_deref().map(read).transpose()?,
        estimates: files
            .estimates
            .iter()
            .map(|path| read(path))
            .collect::<Result<_, _>>()?,
        declined: files.declined.clone(),
        overrides: files.overrides.clone(),
    })
}

/// The coefficients of the PDK's estimates of each finger's stress, of the
/// parts that `files` names, on `pdk`, by the cells that they shift
/// (`signoff_prepared::cells`, the crate `estimates`' lookup); none where it
/// names none, which a session that reads back the stress then fails, as
/// the sign-off pools' planners load them (layout_pool.rs's `Given::read`).
pub fn coefficients(files: &Files, pdk: &Pdk) -> Result<Cells, Fault> {
    if files.stress.is_empty() {
        return Ok(Cells(None));
    }
    let mut parts = Vec::with_capacity(files.stress.len());
    for path in &files.stress {
        parts.push(decoded::<EstimatePart>(&read(path)?)?);
    }
    Ok(Cells(Some(cells(pdk, &parts)?)))
}

/// The pool's results of `files`, whose plan names its sessions of several
/// `combined`.
pub fn results(files: &Files, combined: &[CombinedSession]) -> Results {
    Results::new(
        files.results.clone(),
        files.mismatch_results.clone(),
        combined,
    )
}
