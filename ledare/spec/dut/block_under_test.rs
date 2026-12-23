// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes `ledare.dut.BlockUnderTest` (`ledare/spec/dut/dut.proto`) for the
//! runner of benches and specs as data, in Rust
//! (`docs/proposals/done/block_under_test_in_rust.md`): the shared program that
//! every spec check runs directly, and that custom `dut_module` checks, bench
//! scripts, and tests invoke as a subprocess.
//!
//! Takes the schematic circuit (`--circuit`), parameters and requirements files
//! with their message types and descriptor sets, PDK manifest and estimates,
//! optional layout cells, extraction and LVS report (or `--dut-circuit` for a
//! changed/derived module without LVS, with optional `--attach-schematic` and
//! `--stress-scale`), optional compiled `ledare.spec.ProcessGradients` data
//! (`--process-data`), and optional `--no-cases`, `--no-coupling`, `--no-area`.
//!
//! Serializes `BlockUnderTest` in ascending field-number order: buffa writes
//! fields 1..=14, `dut_records::coupling::coupling_field_bytes` writes field 15
//! (`coupling`, the only map reachable from `BlockUnderTest`) in upb's key
//! order, and buffa writes fields 17..=18.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{Package, module};
use compile_rust_proto::ledare::sim as compile;
use dut_places::{
    Tree, attach_places, place_cards, placed_pins_proto, places_proto, pools, pools_proto, units,
    units_proto,
};
#[cfg(test)]
use dut_records::encode_block_under_test;
use dut_rust_proto::ledare::dut::{BlockCase, BlockUnderTest};
use estimate_part_rust_proto::ledare::{EstimatePart, estimate_part::Fills};
use exceptions_rust_proto::ledare::TakenEstimates;
use extraction_rust_proto::ledare::Extraction;
use ledare_params::{Schema, check_fields, encode_deterministic};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};
use lvs_report_rust_proto::ledare::LvsReport;
use manifest_rust_proto::ledare::PdkManifest;
use pdk_manifest::LoadedManifest;
use pdk_rust_proto::ledare::Pdk;
use process_rust_proto::ledare::spec::ProcessGradients;
use quantity_rust_proto::ledare::Quantity;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_report_rust_proto::ledare::{SpecReport, spec_report};

#[cfg(test)]
#[path = "block_under_test_tests.rs"]
mod tests;

/// Parsed command-line arguments of `block_under_test`.
#[derive(Clone, Debug, PartialEq)]
struct Args {
    circuit: PathBuf,
    dut_circuit: Option<PathBuf>,
    pdk_manifest: PathBuf,
    mismatch_estimates: Vec<String>,
    stress_estimates: Vec<String>,
    stress_scale: Option<f64>,
    block: String,
    parameters_file: PathBuf,
    parameters_type: String,
    requirements_file: PathBuf,
    requirements_type: String,
    descriptors: Vec<PathBuf>,
    cells: Option<PathBuf>,
    extraction: Option<PathBuf>,
    lvs: Option<PathBuf>,
    taken_estimates: Vec<PathBuf>,
    process_data: Option<PathBuf>,
    attach_schematic: bool,
    no_cases: bool,
    no_coupling: bool,
    no_area: bool,
    out: PathBuf,
}

/// Error produced by `block_under_test`, printed to stderr on exit 1.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Error(String);

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<ledare_params::ParamError> for Error {
    fn from(error: ledare_params::ParamError) -> Self {
        Self(error.0)
    }
}

/// Parses command-line arguments (excluding `argv[0]`).
fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Args, Error> {
    let mut circuit: Option<PathBuf> = None;
    let mut dut_circuit: Option<PathBuf> = None;
    let mut pdk_manifest: Option<PathBuf> = None;
    let mut mismatch_estimates: Vec<String> = Vec::new();
    let mut stress_estimates: Vec<String> = Vec::new();
    let mut stress_scale: Option<f64> = None;
    let mut block: Option<String> = None;
    let mut parameters_file: Option<PathBuf> = None;
    let mut parameters_type: Option<String> = None;
    let mut requirements_file: Option<PathBuf> = None;
    let mut requirements_type: Option<String> = None;
    let mut descriptors: Vec<PathBuf> = Vec::new();
    let mut cells: Option<PathBuf> = None;
    let mut extraction: Option<PathBuf> = None;
    let mut lvs: Option<PathBuf> = None;
    let mut taken_estimates: Vec<PathBuf> = Vec::new();
    let mut process_data: Option<PathBuf> = None;
    let mut attach_schematic = false;
    let mut no_cases = false;
    let mut no_coupling = false;
    let mut no_area = false;
    let mut out: Option<PathBuf> = None;

    let mut iter = args.into_iter().peekable();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (arg.as_str(), None),
        };
        // A flag followed by another flag has no value, as Python's argparse
        // says of the flag that lacks it, rather than taking the next flag as
        // its value.
        let value = |iter: &mut std::iter::Peekable<I::IntoIter>| -> Result<String, Error> {
            if inline.is_none() && iter.peek().is_some_and(|next| next.starts_with("--")) {
                return Err(Error::new(format!("{flag} requires a value")));
            }
            next_flag_value(flag, inline, iter).map_err(Error::from)
        };
        match flag {
            "--circuit" => circuit = Some(PathBuf::from(value(&mut iter)?)),
            "--dut-circuit" => dut_circuit = Some(PathBuf::from(value(&mut iter)?)),
            "--pdk-manifest" => pdk_manifest = Some(PathBuf::from(value(&mut iter)?)),
            "--mismatch-estimate" => mismatch_estimates.push(value(&mut iter)?),
            "--stress-estimate" => stress_estimates.push(value(&mut iter)?),
            "--stress-scale" => {
                let raw = value(&mut iter)?;
                let parsed: f64 = raw
                    .parse()
                    .map_err(|_| Error::new(format!("--stress-scale: invalid float {raw:?}")))?;
                if !parsed.is_finite() || parsed < 0.0 {
                    return Err(Error::new(format!(
                        "--stress-scale must be finite and non-negative, got {raw:?}"
                    )));
                }
                stress_scale = Some(parsed);
            }
            "--block" => block = Some(value(&mut iter)?),
            "--parameters-file" => parameters_file = Some(PathBuf::from(value(&mut iter)?)),
            "--parameters-type" => parameters_type = Some(value(&mut iter)?),
            "--requirements-file" => requirements_file = Some(PathBuf::from(value(&mut iter)?)),
            "--requirements-type" => requirements_type = Some(value(&mut iter)?),
            "--descriptors" => descriptors.push(PathBuf::from(value(&mut iter)?)),
            "--cells" => cells = Some(PathBuf::from(value(&mut iter)?)),
            "--extraction" => extraction = Some(PathBuf::from(value(&mut iter)?)),
            "--lvs" => lvs = Some(PathBuf::from(value(&mut iter)?)),
            "--taken-estimates" => taken_estimates.push(PathBuf::from(value(&mut iter)?)),
            "--process-data" => process_data = Some(PathBuf::from(value(&mut iter)?)),
            "--attach-schematic" => {
                if inline.is_some() {
                    return Err(Error::new("--attach-schematic takes no value"));
                }
                attach_schematic = true;
            }
            "--no-cases" => {
                if inline.is_some() {
                    return Err(Error::new("--no-cases takes no value"));
                }
                no_cases = true;
            }
            "--no-coupling" => {
                if inline.is_some() {
                    return Err(Error::new("--no-coupling takes no value"));
                }
                no_coupling = true;
            }
            "--no-area" => {
                if inline.is_some() {
                    return Err(Error::new("--no-area takes no value"));
                }
                no_area = true;
            }
            "--out" => out = Some(PathBuf::from(value(&mut iter)?)),
            other => return Err(Error::new(format!("unknown argument: {other}"))),
        }
    }

    let require = |slot: Option<PathBuf>, flag: &str| -> Result<PathBuf, Error> {
        slot.ok_or_else(|| Error::new(format!("{flag} is required")))
    };
    let require_str = |slot: Option<String>, flag: &str| -> Result<String, Error> {
        slot.ok_or_else(|| Error::new(format!("{flag} is required")))
    };

    let circuit = require(circuit, "--circuit")?;
    let pdk_manifest = require(pdk_manifest, "--pdk-manifest")?;
    let block = require_str(block, "--block")?;
    let parameters_file = require(parameters_file, "--parameters-file")?;
    let parameters_type = require_str(parameters_type, "--parameters-type")?;
    let requirements_file = require(requirements_file, "--requirements-file")?;
    let requirements_type = require_str(requirements_type, "--requirements-type")?;
    let out = require(out, "--out")?;

    if descriptors.is_empty() {
        return Err(Error::new("--descriptors is required"));
    }
    if dut_circuit.is_some() && extraction.is_some() {
        return Err(Error::new(
            "--dut-circuit and --extraction are mutually exclusive",
        ));
    }
    if dut_circuit.is_some() && lvs.is_some() {
        return Err(Error::new("--dut-circuit and --lvs are mutually exclusive"));
    }
    if extraction.is_some() != lvs.is_some() {
        return Err(Error::new("--extraction and --lvs go together"));
    }
    if stress_scale.is_some() && dut_circuit.is_none() && extraction.is_none() {
        return Err(Error::new(
            "--stress-scale requires --dut-circuit or --extraction",
        ));
    }
    if stress_scale.is_some() && !stress_estimates.is_empty() {
        return Err(Error::new(
            "--stress-scale and --stress-estimate are mutually exclusive",
        ));
    }
    if attach_schematic && dut_circuit.is_none() {
        return Err(Error::new("--attach-schematic requires --dut-circuit"));
    }

    Ok(Args {
        circuit,
        dut_circuit,
        pdk_manifest,
        mismatch_estimates,
        stress_estimates,
        stress_scale,
        block,
        parameters_file,
        parameters_type,
        requirements_file,
        requirements_type,
        descriptors,
        cells,
        extraction,
        lvs,
        taken_estimates,
        process_data,
        attach_schematic,
        no_cases,
        no_coupling,
        no_area,
        out,
    })
}

/// Decodes a binary protobuf message of type `M` from `path`.
fn read_proto<M: Message + Default>(path: &Path, label: &str) -> Result<M, Error> {
    let bytes = read_bytes(path, label)?;
    build_decode::decode(&bytes)
        .map_err(|error| Error::new(format!("{}: invalid {label}: {error}", path.display())))
}

/// Loads each estimate named in `names` (sorted) that `manifest.estimate_read_files`
/// carries, matching `estimates.py`'s `load(..., EstimatePart)`.
fn load_estimates(
    pdk_name: &str,
    loaded: &LoadedManifest,
    manifest: &PdkManifest,
    names: &[String],
) -> Result<Vec<EstimatePart>, Error> {
    let mut ordered = names.to_vec();
    ordered.sort();
    let mut parts = Vec::with_capacity(ordered.len());
    for name in ordered {
        let Some(raw) = manifest.estimate_read_files.get(&name) else {
            continue;
        };
        let path = loaded
            .resolve(raw, "estimate_read_files")
            .map_err(|error| Error::new(error.to_string()))?;
        let bytes = read_bytes(&path, "estimate")?;
        let part =
            estimates::parsed(pdk_name, &bytes).map_err(|error| Error::new(error.to_string()))?;
        parts.push(part);
    }
    Ok(parts)
}

/// Reads `--taken-estimates` files (`TakenEstimates`), refusing duplicate names
/// across files in `taken_estimates.py`'s exact words.
fn read_taken_estimates(
    paths: &[PathBuf],
) -> Result<(BTreeSet<String>, BTreeMap<String, f64>), Error> {
    let mut declined = BTreeSet::new();
    let mut overrides = BTreeMap::new();
    for path in paths {
        let found: TakenEstimates = read_proto(path, "TakenEstimates")?;
        let display = path.display();
        for name in found.declined {
            if declined.contains(&name) || overrides.contains_key(&name) {
                return Err(Error::new(format!("{display} takes {name} more than once")));
            }
            declined.insert(name);
        }
        for entry in found.overridden {
            if declined.contains(&entry.estimate) || overrides.contains_key(&entry.estimate) {
                return Err(Error::new(format!(
                    "{display} takes {} more than once",
                    entry.estimate
                )));
            }
            overrides.insert(entry.estimate, entry.value);
        }
    }
    Ok((declined, overrides))
}

/// Reads, validates (`parameters.read_binary`), and deterministically encodes a
/// binary parameters or requirements proto.
fn read_checked_message(
    schema: &Schema,
    path: &Path,
    message_type: &str,
    label: &str,
) -> Result<Vec<u8>, Error> {
    let source = path.display().to_string();
    let bytes = read_bytes(path, label)?;
    let msg = schema
        .decode_message(message_type, &bytes)
        .map_err(|error| Error::new(format!("{source}: {error}")))?;
    check_fields(schema, &msg, &source)?;
    Ok(encode_deterministic(schema, &msg)?)
}

/// Resolves the stress coefficients for `BlockUnderTest.cells`, matching
/// `dut.py`'s `stress_estimates.coefficients(pdk, stressed or None)`.
fn resolve_stress_coefficients(
    pdk: &Pdk,
    loaded: &LoadedManifest,
    manifest: &PdkManifest,
    stressed: &[EstimatePart],
) -> Result<Vec<dut_rust_proto::ledare::dut::StressCoefficients>, Error> {
    if !stressed.is_empty() {
        return dut_records::block::stress_coefficients(pdk, stressed)
            .map_err(|error| Error::new(error.to_string()));
    }
    let mut fallback = Vec::with_capacity(manifest.stress_coefficients.len());
    let mut keys: Vec<&String> = manifest.stress_coefficients.keys().collect();
    keys.sort();
    for name in keys {
        let raw = &manifest.stress_coefficients[name];
        let path = loaded
            .resolve(raw, "stress_coefficients")
            .map_err(|error| Error::new(error.to_string()))?;
        let part: EstimatePart = read_proto(&path, "EstimatePart")?;
        fallback.push(part);
    }
    dut_records::block::stress_coefficients(pdk, &fallback)
        .map_err(|error| Error::new(error.to_string()))
}

/// Reads the assumed die gradients for `pdk_name` from `ProcessGradients`,
/// returning `(threshold_gradient in V/m, current_factor_gradient in %/mm)`.
fn read_gradients(path: &Path, pdk_name: &str) -> Result<(Quantity, Quantity), Error> {
    let gradients: ProcessGradients = read_proto(path, "ProcessGradients")?;
    let entry = gradients.pdks.get(pdk_name).ok_or_else(|| {
        Error::new(format!(
            "{}: no gradients for PDK {pdk_name}",
            path.display()
        ))
    })?;
    let threshold = quantity::value_in(&entry.threshold_gradient, "V/m")
        .map_err(|error| Error::new(format!("{}: threshold_gradient: {error}", path.display())))?;
    let current_factor =
        quantity::value_in(&entry.current_factor_gradient, "%/mm").map_err(|error| {
            Error::new(format!(
                "{}: current_factor_gradient: {error}",
                path.display()
            ))
        })?;
    Ok((
        Quantity {
            value: Some(threshold),
            unit: Some("V/m".to_string()),
            ..Default::default()
        },
        Quantity {
            value: Some(current_factor),
            unit: Some("%/mm".to_string()),
            ..Default::default()
        },
    ))
}

/// Builds `BlockUnderTest` from `args`, following `dut.py`'s exact order of
/// checks and computations.
fn build(args: &Args) -> Result<BlockUnderTest, Error> {
    let manifest: PdkManifest = read_proto(&args.pdk_manifest, "PdkManifest")?;
    let loaded =
        LoadedManifest::load(&args.pdk_manifest).map_err(|error| Error::new(error.to_string()))?;
    let descriptor_path = loaded
        .descriptor_path()
        .map_err(|error| Error::new(error.to_string()))?;
    let pdk: Pdk = read_proto(&descriptor_path, "Pdk")?;
    let facts_path = loaded
        .resolve(&manifest.simulator_facts, "simulator_facts")
        .map_err(|error| Error::new(error.to_string()))?;
    let facts: SimulatorFacts = read_proto(&facts_path, "SimulatorFacts")?;

    let estimated = load_estimates(&pdk.name, &loaded, &manifest, &args.mismatch_estimates)?;
    let stressed = load_estimates(&pdk.name, &loaded, &manifest, &args.stress_estimates)?;

    let (declined, overrides) = (|| -> Result<_, Error> {
        let (declined, overrides) = read_taken_estimates(&args.taken_estimates)?;
        let mut all = Vec::with_capacity(estimated.len() + stressed.len());
        all.extend(estimated.iter().cloned());
        all.extend(stressed.iter().cloned());
        estimates::taken(&all, &declined, &overrides)
            .map_err(|error| Error::new(error.to_string()))?;
        Ok((declined, overrides))
    })()
    .map_err(|error| Error::new(format!("{} on {}: {error}", args.block, pdk.name)))?;

    let descriptor_blobs: Vec<Vec<u8>> = args
        .descriptors
        .iter()
        .map(|path| read_bytes(path, "descriptors").map_err(Error::from))
        .collect::<Result<_, _>>()?;
    let descriptor_slices: Vec<&[u8]> = descriptor_blobs.iter().map(Vec::as_slice).collect();
    let schema = Schema::from_descriptor_sets(&descriptor_slices)?;

    let parameters_bytes = read_checked_message(
        &schema,
        &args.parameters_file,
        &args.parameters_type,
        "parameters",
    )?;
    let schematic: Package = read_proto(&args.circuit, "Package")?;
    let _ = dut_records::top_module(&schematic).map_err(Error::new)?;

    // Decode the Library and check its top cell against the schematic's name
    // now (as dut.py does), leaving `Tree::of` until after extraction and
    // requirements checks so LVS failures report "Not simulated: ..." first.
    let raw_cells = match &args.cells {
        Some(path) => {
            let bytes = read_bytes(path, "cells")?;
            let library = Tree::decoded(&bytes).map_err(|error| Error::new(error.to_string()))?;
            let path_str = path.display().to_string();
            dut_records::block::check_library_top(&path_str, &library, &schematic.top)
                .map_err(|error| Error::new(error.to_string()))?;
            Some((library, bytes))
        }
        None => None,
    };

    let (lvs, extracted_block, dut_override) =
        match (&args.dut_circuit, &args.extraction, &args.lvs) {
            (Some(dut_path), None, None) => {
                let dut_pkg: Package = read_proto(dut_path, "Package")?;
                let _ = dut_records::top_module(&dut_pkg).map_err(Error::new)?;
                (None, None, Some(dut_pkg))
            }
            (None, Some(extraction_path), Some(lvs_path)) => {
                let lvs: LvsReport = read_proto(lvs_path, "LvsReport")?;
                let extraction: Extraction = read_proto(extraction_path, "Extraction")?;
                let extracted =
                    dut_records::extracted::of_extraction(&schematic, &extraction, &lvs).map_err(
                        |error| {
                            if let Some(words) = error.not_simulated_message(&args.block, &pdk.name)
                            {
                                Error::new(words)
                            } else {
                                Error::new(error.to_string())
                            }
                        },
                    )?;
                (Some(lvs), Some(extracted), None)
            }
            (None, None, None) => (None, None, None),
            _ => unreachable!("parse_args checked --dut-circuit, --extraction, and --lvs"),
        };

    let requirements_bytes = read_checked_message(
        &schema,
        &args.requirements_file,
        &args.requirements_type,
        "requirements",
    )?;

    let dut_package = match (&extracted_block, dut_override) {
        (Some(ext), None) => ext.package.clone(),
        (None, Some(pkg)) => pkg,
        (None, None) => schematic.clone(),
        _ => unreachable!("extraction and dut_override are mutually exclusive"),
    };
    let dut_is_cards = matches!(
        dut_records::top_module(&dut_package)
            .map_err(Error::new)?
            .body,
        Some(module::Body::Cards(_))
    );
    if args.stress_scale.is_some() && !dut_is_cards {
        return Err(Error::new("--stress-scale requires a module of cards"));
    }
    let is_extracted = extracted_block.is_some();
    let attach_schematic = is_extracted || args.attach_schematic;
    let resting_schematic = is_extracted.then_some(&schematic);
    let source_schematic = attach_schematic.then_some(&schematic);

    let mut report = SpecReport {
        block: args.block.clone(),
        pdk: pdk.name.clone(),
        module: dut_package.top.clone(),
        netlist: EnumValue::from(if is_extracted {
            spec_report::Netlist::EXTRACTED
        } else {
            spec_report::Netlist::SCHEMATIC
        }),
        lvs: lvs.map_or_else(MessageField::none, MessageField::some),
        ..Default::default()
    };

    let stress_scale = match args.stress_scale {
        Some(scale) => Some(scale),
        None => {
            dut_records::block::with_stress(&dut_package, &pdk, &stressed, &declined, &overrides)
                .map_err(|error| Error::new(error.to_string()))?
        }
    };

    dut_records::block::record_resting(
        &dut_package,
        resting_schematic,
        &pdk,
        &mut report,
        &stressed,
        &declined,
        &overrides,
        extracted_block.as_ref(),
    )
    .map_err(|error| Error::new(error.to_string()))?;
    dut_records::block::record_stressed(
        &dut_package,
        &pdk,
        &mut report,
        &stressed,
        &declined,
        &overrides,
    )
    .map_err(|error| Error::new(error.to_string()))?;

    // The places case stays (dealt to a shard by the runner); the determinism
    // case was dropped in step 2
    // (docs/proposals/done/block_under_test_in_rust.md, "The user's
    // decisions", 4).
    let mut cases = Vec::new();
    if !args.no_cases && is_extracted && raw_cells.is_some() {
        cases.push(BlockCase {
            name: "Places".to_string(),
            test: "places".to_string(),
            ..Default::default()
        });
    }

    let (tree, found_places, found_units) = match raw_cells {
        Some((library, bytes)) => {
            let tree = Tree::of(library, bytes).map_err(|error| Error::new(error.to_string()))?;
            let dut_module = dut_records::top_module(&dut_package).map_err(Error::new)?;
            let places = attach_places(
                dut_module,
                &tree,
                &schematic,
                &pdk.layout,
                extracted_block.as_ref().map(|e| &e.points),
            )
            .map_err(|error| {
                if is_extracted
                    && matches!(
                        error,
                        dut_places::Error::Places(_) | dut_places::Error::Fingers(_)
                    )
                {
                    Error::new(format!(
                        "can't match the extracted transistors to the drawn fingers of {}: {error}",
                        dut_package.top
                    ))
                } else {
                    Error::new(error.to_string())
                }
            })?;
            let estimated_cells: Vec<String> = estimated
                .iter()
                .map(|estimate| match &estimate.fills {
                    Some(Fills::Mismatch(m)) => m.cell.clone(),
                    _ => String::new(),
                })
                .collect();
            let found_units = match &dut_module.body {
                Some(module::Body::Cards(cards)) => Some(
                    units(
                        cards,
                        &schematic,
                        &pdk,
                        &facts,
                        &places,
                        &estimated_cells,
                        extracted_block.as_ref().map(|e| &e.sizes),
                    )
                    .map_err(|error| Error::new(error.to_string()))?,
                ),
                Some(module::Body::Netlist(_)) | None => None,
            };
            (Some(tree), Some(places), found_units)
        }
        None => (None, None, None),
    };

    // Of an extracted block, every PDK passive and diode of its schematic by
    // its key, with the cards of its key, and where each placed block's pin
    // is in its netlist, which a reading of a terminal or a port takes
    // (proposals/done/names_and_terminals.md, "Whose card a passive's is" and
    // "An instance's port"); none of a block that has none, whose annotations
    // are as they were.
    let dut_body = &dut_records::top_module(&dut_package)
        .map_err(Error::new)?
        .body;
    let (mut found_pools, found_pins) = match (&extracted_block, dut_body) {
        (Some(extracted), Some(module::Body::Cards(cards))) => (
            pools(
                cards,
                &schematic,
                &pdk,
                &extracted.sizes,
                &extracted.junctions,
            )
            .map_err(|error| Error::new(error.to_string()))?,
            placed_pins_proto(&extracted.pins),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    // Each card's device by its place: the strip or plate of the drawn
    // cells that holds its point, which a reading of a terminal of a pool of
    // several takes.
    if let (Some(tree), Some(extracted)) = (&tree, &extracted_block) {
        let drawn = dut_places::Drawn::of(tree).map_err(|_| {
            Error::new(format!(
                "a strip or a plate of {} stands past the 64 bits of a length in nm",
                dut_package.top
            ))
        })?;
        place_cards(&mut found_pools, &drawn, &extracted.passives);
    }

    let annotated = compile::Annotated {
        module: dut_package.top.clone(),
        places: found_places
            .as_deref()
            .map(places_proto)
            .map_or_else(MessageField::none, MessageField::some),
        units: found_units
            .as_deref()
            .map(units_proto)
            .map_or_else(MessageField::none, MessageField::some),
        stress_scale,
        schematic: if attach_schematic {
            MessageField::some(schematic.clone())
        } else {
            MessageField::none()
        },
        pools: pools_proto(&found_pools),
        pins: found_pins,
        ..Default::default()
    };
    let has_annotation = annotated.places.is_set()
        || annotated.units.is_set()
        || annotated.stress_scale.is_some()
        || annotated.schematic.is_set()
        || !annotated.pools.is_empty()
        || !annotated.pins.is_empty();
    let fixture = compile::Fixture {
        testbench: MessageField::some(dut_package.clone()),
        annotated: if has_annotation {
            vec![annotated]
        } else {
            Vec::new()
        },
        ..Default::default()
    };

    let mismatches = dut_records::block::chosen_mismatches(&estimated, &declined, &overrides)
        .map_err(|error| Error::new(error.to_string()))?;

    let (area, width) = match (&tree, args.no_area) {
        (Some(tree), false) => {
            let size = dut_records::block::layout_size_of_tree(tree)
                .map_err(|error| Error::new(error.to_string()))?;
            (
                MessageField::some(size.area()),
                MessageField::some(size.width),
            )
        }
        _ => (MessageField::none(), MessageField::none()),
    };

    let coupling = if args.no_coupling {
        BTreeMap::new()
    } else {
        dut_records::coupling::wiring_coupling(&dut_package, source_schematic)
            .map_err(|error| Error::new(error.to_string()))?
    };

    let (threshold_gradient, current_factor_gradient) = match &args.process_data {
        Some(path) => {
            let (threshold, current_factor) = read_gradients(path, &pdk.name)?;
            (
                MessageField::some(threshold),
                MessageField::some(current_factor),
            )
        }
        None => (MessageField::none(), MessageField::none()),
    };

    let taken = dut_records::block::taken_mismatches(&estimated, &declined, &overrides);
    let cells = resolve_stress_coefficients(&pdk, &loaded, &manifest, &stressed)?;

    Ok(BlockUnderTest {
        pdk: MessageField::some(pdk),
        dut: MessageField::some(fixture),
        parameters: parameters_bytes,
        requirements: requirements_bytes,
        cells,
        report: MessageField::some(report),
        mismatches,
        area,
        threshold_gradient,
        current_factor_gradient,
        cases,
        width,
        schematic: MessageField::some(schematic),
        coupling,
        facts: MessageField::some(facts),
        taken,
        ..Default::default()
    })
}

fn run<I: IntoIterator<Item = String>>(argv: I) -> Result<(), Error> {
    let args = parse_args(argv)?;
    let message = build(&args)?;
    let bytes = dut_records::encode_block_under_test(message);
    write_atomic(&args.out, &bytes)?;
    Ok(())
}

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
