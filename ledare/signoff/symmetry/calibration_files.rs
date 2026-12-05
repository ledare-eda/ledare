// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry calibration's programs in Rust, its pool's planner
//! (plan_rust.rs) and its readings' writer (read_rust.rs), read of their
//! command lines and of their files, each as plan.py and read.py read
//! theirs, a file named by its path: the block's target, the PDK by its
//! name, its descriptor and its simulator's configuration, the circuit that
//! the layout action drew, the
//! extracted netlist, a block's extraction's typed result or a fixture's
//! text (`extracted`), the block's parameters, its spec of data's hooks and
//! its use's requirements, together; Ledare's estimates of a mismatch on
//! the process, each the part that programs read, and the block's
//! extraction's file of what it takes of them (`TakenEstimates`), the names
//! of those that it declines and its own figures; the coefficients of the PDK's
//! estimates of each finger's stress, each its estimate's part; and the
//! pool's results.

use std::path::PathBuf;

use circuit_rust_proto::ledare::Package;
use estimate_part_rust_proto::ledare::EstimatePart;
use exceptions_rust_proto::ledare::TakenEstimates;
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::CombinedSession;
use signoff_command::{Arguments, Option_};
use signoff_pool_program as program;
use signoff_prepared::{Cells, Fault, Process, cells, decoded, value_error};
use simulation_rust_proto::ledare::Simulation;
use spec_decode::results::Results;
use symmetry_measure::symmetry_plan::{Given, text};

/// The options that both programs take, of the block and its pool's
/// results.
pub fn block_options() -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        Option_::stored("--block", true).nonempty(),
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--simulation", true),
        path("--extraction", false).one_of("extracted"),
        path("--extracted", false).one_of("extracted"),
        path("--circuit", true),
        path("--parameters-file", true),
        path("--spec-file", false).together("spec"),
        path("--requirements-file", false).together("spec"),
        Option_::appended("--estimate").path(),
        Option_::appended("--taken-estimates").path(),
        Option_::appended("--stress-coefficients").path(),
        Option_::appended("--simulation-results").path(),
        Option_::appended("--simulation-mismatch-results").path(),
    ]
}

/// The netlist extracted from the layout, as a command line names it: a
/// block's extraction's typed result (`--extraction`), or a fixture's text
/// (`--extracted`), which a test writes until its fixtures are typed too
/// (proposals/pdk_packages.md, step 3).
#[derive(Clone, Debug, PartialEq)]
pub enum Extracted {
    Extraction(PathBuf),
    Text(PathBuf),
}

impl Default for Extracted {
    fn default() -> Extracted {
        Extracted::Text(PathBuf::new())
    }
}

/// The files and the words that `block_options` reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub block: String,
    pub pdk: String,
    pub descriptor: PathBuf,
    pub simulation: PathBuf,
    pub extracted: Extracted,
    pub circuit: PathBuf,
    pub parameters: PathBuf,
    pub spec: Option<PathBuf>,
    pub requirements: Option<PathBuf>,
    pub estimates: Vec<PathBuf>,
    pub taken: Vec<PathBuf>,
    pub stress: Vec<PathBuf>,
    pub results: Vec<PathBuf>,
    pub mismatch_results: Vec<PathBuf>,
}

/// The files of `given`, a command line of `block_options`.
pub fn files(given: &Arguments) -> Files {
    let path = |name: &str| given.path(name).map(PathBuf::from);
    let paths = |name: &str| given.paths(name).into_iter().map(PathBuf::from).collect();
    Files {
        block: given.one("--block").to_string(),
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor").unwrap_or_default(),
        simulation: path("--simulation").unwrap_or_default(),
        extracted: match path("--extraction") {
            Some(found) => Extracted::Extraction(found),
            None => Extracted::Text(path("--extracted").unwrap_or_default()),
        },
        circuit: path("--circuit").unwrap_or_default(),
        parameters: path("--parameters-file").unwrap_or_default(),
        spec: path("--spec-file"),
        requirements: path("--requirements-file"),
        estimates: paths("--estimate"),
        taken: paths("--taken-estimates"),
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

/// The PDK of `files`, its descriptor with its simulator's configuration,
/// and the bytes of each, as read: of the PDK that it names, else the
/// FileNotFoundError of pdk.py's `load`.
pub fn pdk(files: &Files) -> Result<(Process, Vec<u8>, Vec<u8>), Fault> {
    let found: Pdk = program::descriptor(&program::Arguments {
        pdk: files.pdk.clone(),
        descriptor: files.descriptor.clone(),
        ..Default::default()
    })
    .map_err(Fault::Raised)?;
    let simulation_bytes = read(&files.simulation)?;
    let simulation: Simulation = decoded(&simulation_bytes)?;
    Ok((
        Process::new(found, simulation),
        read(&files.descriptor)?,
        simulation_bytes,
    ))
}

/// The circuit that the layout action drew, and its bytes, as read.
pub fn circuit(files: &Files) -> Result<(Package, Vec<u8>), Fault> {
    let bytes = read(&files.circuit)?;
    Ok((decoded(&bytes)?, bytes))
}

/// The netlist extracted from the layout of `files`, as the programs read
/// it: its text, why it doesn't name its nets as the schematic does, where
/// it doesn't, and of a block, the extraction's typed result. Of a block's
/// extraction (`--extraction`), the text is the card writer's of the
/// message (`extraction_cards::text`), the bytes of the SPICE text that the
/// extraction writes of it, which the pool's identity binds, and the
/// problem is the message's `naming_problem`, its lines as the marks'
/// reader reads them of the text; of a fixture's text (`--extracted`), the
/// reading of its marks (`naming_error`).
pub fn extracted(files: &Files) -> Result<(String, Option<String>, Option<Extraction>), Fault> {
    match &files.extracted {
        Extracted::Extraction(path) => {
            let message: Extraction = decoded(&read(path)?)?;
            let spice = extraction_cards::text(&message).map_err(|found| value_error(found.0))?;
            let lines = python_format::splitlines(&message.naming_problem);
            let problem = (!lines.is_empty()).then(|| lines.join("\n"));
            Ok((spice, problem, Some(message)))
        }
        Extracted::Text(path) => {
            let spice = text(&read(path)?)?;
            let problem = naming_error(&spice);
            Ok((spice, problem, None))
        }
    }
}

/// Why a fixture's extracted netlist, `text`, doesn't name its nets as the
/// schematic does: the lines of its marks of the problem after its first
/// line, each without its mark (the card writer's `marks::UNNAMED`), as
/// extracted_marks.py's `naming_error` reads them; None where it does. A
/// block's extraction gives the problem as a field of its typed result,
/// which the card writer writes these lines of.
pub fn naming_error(text: &str) -> Option<String> {
    let problem: Vec<&str> = (python_format::splitlines(text).into_iter())
        .skip(1)
        .filter_map(|line| line.strip_prefix(extraction_cards::marks::UNNAMED))
        .collect();
    (!problem.is_empty()).then(|| problem.join("\n"))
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

/// What the pool is of, of `files`, whose descriptor, simulator's
/// configuration, circuit and extracted netlist are `pdk`, `simulation`,
/// `circuit` and `spice`, and of a block, its extraction, `extraction`,
/// which `spice` is the text of.
pub fn given(
    files: &Files,
    pdk: Vec<u8>,
    simulation: Vec<u8>,
    circuit: Vec<u8>,
    spice: &str,
    extraction: Option<Extraction>,
) -> Result<Given, Fault> {
    let (declined, overrides) = taken(&files.taken)?;
    Ok(Given {
        block: files.block.clone(),
        pdk,
        simulation,
        circuit,
        extracted: spice.to_string(),
        extraction,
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
/// `combined`.
///
/// # Safety
///
/// As `Results::new`'s: no file under `files`' results' directories may be
/// modified or truncated while what this returns, or anything read of it,
/// lives.
pub unsafe fn results(files: &Files, combined: &[CombinedSession]) -> Results {
    // SAFETY: this function's own contract.
    unsafe {
        Results::new(
            files.results.clone(),
            files.mismatch_results.clone(),
            combined,
        )
    }
}
