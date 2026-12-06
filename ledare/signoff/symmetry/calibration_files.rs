// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry calibration's programs in Rust, its pool's planner
//! (plan_rust.rs) and its readings' writer (read_rust.rs), read of their
//! command lines and of their files, each as plan.py and read.py read
//! theirs, a file named by its path: the block's target, the PDK by its
//! name, its descriptor and what Ledare's planning reads of its simulator
//! (`SimulatorFacts`), the circuit that the layout action drew, the
//! extraction's typed result (`extracted`), the block's parameters, its spec
//! of data's hooks and
//! its use's requirements, together; Ledare's estimates of a mismatch on
//! the process, each the part that programs read, and the block's
//! extraction's file of what it takes of them (`TakenEstimates`), the names
//! of those that it declines and its own figures; the coefficients of the PDK's
//! estimates of each finger's stress, each its estimate's part; and of the
//! pool's stages so far, each index and file of simulations and each set's
//! results.

use std::path::PathBuf;

use circuit_rust_proto::ledare::Package;
use estimate_part_rust_proto::ledare::EstimatePart;
use exceptions_rust_proto::ledare::TakenEstimates;
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::CombinedSession;
use signoff_command::{Arguments, Option_};
use signoff_pool_program as program;
use signoff_prepared::{Cells, Fault, Process, cells, decoded};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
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
        path("--facts", true),
        path("--extraction", true),
        path("--circuit", true),
        path("--parameters-file", true),
        path("--spec-file", false).together("spec"),
        path("--requirements-file", false).together("spec"),
        Option_::appended("--estimate").path(),
        Option_::appended("--taken-estimates").path(),
        Option_::appended("--stress-coefficients").path(),
        Option_::appended("--simulation-compiled").path(),
        Option_::appended("--simulation-simulations").path(),
        Option_::appended("--simulation-results").nonempty(),
    ]
}

/// The files and the words that `block_options` reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub block: String,
    pub pdk: String,
    pub descriptor: PathBuf,
    pub facts: PathBuf,
    /// The extraction's typed result, a block's or a fixture's.
    pub extraction: PathBuf,
    pub circuit: PathBuf,
    pub parameters: PathBuf,
    pub spec: Option<PathBuf>,
    pub requirements: Option<PathBuf>,
    pub estimates: Vec<PathBuf>,
    pub taken: Vec<PathBuf>,
    pub stress: Vec<PathBuf>,
    /// Of the pool's stages so far, each index and file of simulations, in
    /// order, and each set's results directories, `<set>=<directory>`, the
    /// sets in the simulator's order, each set's in the stages'.
    pub compiled: Vec<PathBuf>,
    pub simulations: Vec<PathBuf>,
    pub results: Vec<String>,
}

/// The files of `given`, a command line of `block_options`.
pub fn files(given: &Arguments) -> Files {
    let path = |name: &str| given.path(name).map(PathBuf::from);
    let paths = |name: &str| given.paths(name).into_iter().map(PathBuf::from).collect();
    Files {
        block: given.one("--block").to_string(),
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor").unwrap_or_default(),
        facts: path("--facts").unwrap_or_default(),
        extraction: path("--extraction").unwrap_or_default(),
        circuit: path("--circuit").unwrap_or_default(),
        parameters: path("--parameters-file").unwrap_or_default(),
        spec: path("--spec-file"),
        requirements: path("--requirements-file"),
        estimates: paths("--estimate"),
        taken: paths("--taken-estimates"),
        stress: paths("--stress-coefficients"),
        compiled: paths("--simulation-compiled"),
        simulations: paths("--simulation-simulations"),
        results: given
            .paths("--simulation-results")
            .into_iter()
            .map(|found| found.to_string_lossy().into_owned())
            .collect(),
    }
}

/// The bytes of the file at `path`, the system's error where it can't be
/// read, under the name of Python's `OSError` of it.
pub fn read(path: &std::path::Path) -> Result<Vec<u8>, Fault> {
    program::read(path).map_err(Fault::Raised)
}

/// The PDK of `files`, its descriptor with what Ledare's planning reads of
/// its simulator, and the bytes of each, as read: of the PDK that it names,
/// else the FileNotFoundError of pdk.py's `load`.
pub fn pdk(files: &Files) -> Result<(Process, Vec<u8>, Vec<u8>), Fault> {
    let found: Pdk = program::descriptor(&program::Arguments {
        pdk: files.pdk.clone(),
        descriptor: files.descriptor.clone(),
        ..Default::default()
    })
    .map_err(Fault::Raised)?;
    let facts_bytes = read(&files.facts)?;
    let facts: SimulatorFacts = decoded(&facts_bytes)?;
    Ok((
        Process::new(found, facts),
        read(&files.descriptor)?,
        facts_bytes,
    ))
}

/// The circuit that the layout action drew, and its bytes, as read.
pub fn circuit(files: &Files) -> Result<(Package, Vec<u8>), Fault> {
    let bytes = read(&files.circuit)?;
    Ok((decoded(&bytes)?, bytes))
}

/// The netlist extracted from the layout of `files`, as the programs read
/// it: why it doesn't name its nets as the schematic does, where it doesn't,
/// the message's `naming_problem`, its lines as the marks' reader read them,
/// the extraction's typed result, and its bytes, which the pool's identity
/// binds (symmetry_plan.rs's `identity_digest`).
pub fn extracted(files: &Files) -> Result<(Option<String>, Extraction, Vec<u8>), Fault> {
    let bytes = read(&files.extraction)?;
    let message: Extraction = decoded(&bytes)?;
    let lines = python_format::splitlines(&message.naming_problem);
    let problem = (!lines.is_empty()).then(|| lines.join("\n"));
    Ok((problem, message, bytes))
}

/// What the block takes of Ledare's estimates, of the extraction's files
/// at `paths`: the names that they decline and the block's own figures,
/// each "<estimate>|<value>", its value as Rust writes a float, which reads
/// back the same, as the pool's planning reads them (`Given`).
pub fn taken(paths: &[PathBuf]) -> Result<(Vec<String>, Vec<String>), Fault> {
    let mut declined = Vec::new();
    let mut overrides = Vec::new();
    for path in paths {
        let found: TakenEstimates = decoded(&read(path)?)?;
        declined.extend(found.declined.iter().cloned());
        overrides.extend(
            found
                .overridden
                .iter()
                .map(|taken| format!("{}|{}", taken.estimate, taken.value)),
        );
    }
    Ok((declined, overrides))
}

/// What the pool is of, of `files`, whose descriptor, simulator's facts,
/// circuit and extraction are `pdk`, `facts`, `circuit` and `extraction`,
/// the last with its bytes.
pub fn given(
    files: &Files,
    pdk: Vec<u8>,
    facts: Vec<u8>,
    circuit: Vec<u8>,
    extraction: (Extraction, Vec<u8>),
) -> Result<Given, Fault> {
    let (declined, overrides) = taken(&files.taken)?;
    Ok(Given {
        block: files.block.clone(),
        pdk,
        facts,
        circuit,
        extraction: extraction.0,
        extraction_bytes: extraction.1,
        spec: files.spec.as_deref().map(read).transpose()?,
        parameters: read(&files.parameters)?,
        requirements: files.requirements.as_deref().map(read).transpose()?,
        estimates: files
            .estimates
            .iter()
            .map(|path| read(path))
            .collect::<Result<_, _>>()?,
        declined,
        overrides,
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
/// `combined`, as the readers of sessions by request read them, the first
/// set's directories and the other sets', until they read each stage's
/// index; refused where a directory isn't `<set>=<directory>`.
///
/// # Safety
///
/// As `Results::new`'s: no file under `files`' results' directories may be
/// modified or truncated while what this returns, or anything read of it,
/// lives.
pub unsafe fn results(files: &Files, combined: &[CombinedSession]) -> Result<Results, Fault> {
    let mut named: Vec<(String, PathBuf)> = Vec::new();
    for value in &files.results {
        let (set, directory) = value.split_once('=').ok_or_else(|| {
            signoff_prepared::value_error(format!(
                "--simulation-results={value} isn't <set>=<directory>"
            ))
        })?;
        named.push((set.to_string(), PathBuf::from(directory)));
    }
    let first = named.first().map(|(set, _)| set.clone());
    let (ordinary, others): (Vec<_>, Vec<_>) =
        named.into_iter().partition(|(set, _)| Some(set) == first.as_ref());
    // SAFETY: this function's own contract.
    Ok(unsafe {
        Results::new(
            ordinary.into_iter().map(|(_, directory)| directory).collect(),
            others.into_iter().map(|(_, directory)| directory).collect(),
            combined,
        )
    })
}
