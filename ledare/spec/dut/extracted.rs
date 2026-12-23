// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extraction held to its layout (`ledare/layout/extracted.py`):
//! LVS passing, the report's cell, the GDS's hash, the extraction's
//! `naming_problem`, the subcircuit's name and ports, the validated module of
//! cards (`circuit_cards::of_extraction`), and the metadata carried beside it
//! (`Extracted`).

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use buffa::EnumValue;
use circuit_rust_proto::ledare::{Module, Package, module};
use extraction_rust_proto::ledare::{Extraction, extraction};
use lvs_report_rust_proto::ledare::LvsReport;

/// How many of an extracted netlist's transistors rest on Ledare's estimate of
/// their diffusion squares, of how many, and the most resistance in ohms that
/// it adds to a terminal (`extracted_marks.EstimatedSquares`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimatedSquares {
    /// Transistors whose `nrs` or `nrd` differs from the wide-contact reading.
    pub estimated: u64,
    /// Total transistors in the extracted netlist.
    pub total: u64,
    /// Most resistance added to a terminal, in ohms, rounded to six
    /// significant figures as Python's `float(f"{ohms:.6g}")`.
    pub ohms: f64,
}

/// How many squares of the block's own fill the extraction took out as floating
/// conductors, and how many areas the block's cells state fill-sensitive
/// (`extracted_marks.OwnFill`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnFill {
    /// Floating fill squares removed by extraction.
    pub squares: u64,
    /// Fill-sensitive exclusion areas stated by the block's cells.
    pub stated: u64,
}

/// A validated block built from an extraction's typed result together with the
/// fields that the block under test reads from it (`extracted.Extracted`).
#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    /// Validated single-module `Package` named `<schematic top>_extracted`, of
    /// kind `MANUFACTURABLE`, with the schematic's ports in their order and
    /// `Cards` body from `circuit_cards::of_extraction`.
    pub package: Package,
    /// A point of each transistor's channel, in nm, by device card name.
    pub points: BTreeMap<String, (i64, i64)>,
    /// Each extracted passive's `(width_nm, length_nm)` by card name, where
    /// the extraction recorded `Device.size`.
    pub sizes: BTreeMap<String, (i64, i64)>,
    /// Each extracted diode's `(area_nm2, perimeter_nm)` by card name, where
    /// the extraction recorded `Device.junction`.
    pub junctions: BTreeMap<String, (i64, i64)>,
    /// A point of each passive's card whose device Magic wrote again, in nm,
    /// by card name (`Extraction.passives`).
    pub passives: BTreeMap<String, (i64, i64)>,
    /// Where each placed block's pin is in the netlist (`Extraction.pins`),
    /// in its order.
    pub pins: Vec<extraction::Pin>,
    /// Ledare's estimate of the transistors' diffusion squares, with `ohms`
    /// rounded to six significant figures (`format_general(ohms, 6)`), or
    /// `None` when unset on the extraction.
    pub estimated_squares: Option<EstimatedSquares>,
    /// The block's own fill counts (`0, 0` when unset).
    pub own_fill: OwnFill,
}

/// Why an extraction does not fit its schematic (`ExtractedError`,
/// `UnverifiedError`, card element error, or circuit validation error).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// `UnverifiedError`: the layout doesn't pass LVS, or the LVS report is of
    /// another layout or GDS.
    Unverified {
        /// The error message, matching `UnverifiedError`'s words.
        message: String,
        /// The LVS report checked, matching `UnverifiedError.lvs`.
        lvs: Box<LvsReport>,
    },
    /// `ExtractedError`: the extraction's nets, subcircuit name, or ports do
    /// not match the schematic.
    Extracted(String),
    /// A card in `extraction.cards` has no element (`circuit_cards::of_extraction`).
    Cards(String),
    /// The schematic package has no top module matching `schematic.top`.
    MissingTop(String),
    /// The constructed extracted package failed `circuit::validate::validate`.
    Circuit(circuit::validate::Failure),
}

impl Error {
    /// Formats `dut.py`'s stderr message when `of_extraction` fails with
    /// [`Error::Unverified`]:
    /// `"Not simulated: {error}. See {block}_{pdk}_lvs for netgen's report."`
    ///
    /// Returns `None` for non-[`Error::Unverified`] errors.
    #[must_use]
    pub fn not_simulated_message(&self, block: &str, pdk: &str) -> Option<String> {
        match self {
            Error::Unverified { message, .. } => Some(not_simulated_message(message, block, pdk)),
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unverified { message, .. } => f.write_str(message),
            Error::Extracted(words) | Error::Cards(words) | Error::MissingTop(words) => {
                f.write_str(words)
            }
            Error::Circuit(failure) => write!(f, "{failure}"),
        }
    }
}

impl std::error::Error for Error {}

/// Formats `dut.py`'s `"Not simulated: ..."` message for an unverified layout.
#[must_use]
pub fn not_simulated_message(error: &str, block: &str, pdk: &str) -> String {
    format!("Not simulated: {error}. See {block}_{pdk}_lvs for netgen's report.")
}

/// Refuses an LVS report unless both netlists and properties match
/// (`extracted.require_lvs`).
///
/// # Errors
///
/// Returns [`Error::Unverified`] with `UnverifiedError`'s words if LVS did not
/// pass.
pub fn require_lvs(lvs: &LvsReport) -> Result<(), Error> {
    if !(lvs.netlists_match && lvs.properties_match) {
        // netgen's result can say the netlists match where the extraction's
        // warnings fail the layout: name the first warning then.
        let why = match lvs.warnings.first() {
            Some(warning) => {
                let more = lvs.warnings.len() - 1;
                if more == 0 {
                    format!("Magic's extraction warns: {}", warning.text)
                } else {
                    format!(
                        "Magic's extraction warns: {} (and {more} more)",
                        warning.text
                    )
                }
            }
            None => lvs.result.clone(),
        };
        return Err(Error::Unverified {
            message: format!(
                "the layout of {} doesn't pass LVS ({why}), so its extracted netlist doesn't \
                 describe the block",
                lvs.cell
            ),
            lvs: Box::new(lvs.clone()),
        });
    }
    Ok(())
}

/// Verifies LVS, cell name, GDS SHA-256, and `naming_problem` (`_verified`).
fn verified(
    schematic_name: &str,
    extracted_from: Option<&str>,
    problem: Option<&str>,
    lvs: &LvsReport,
) -> Result<(), Error> {
    require_lvs(lvs)?;
    if lvs.cell != schematic_name {
        return Err(Error::Unverified {
            message: format!("the LVS report is of {}, not {schematic_name}", lvs.cell),
            lvs: Box::new(lvs.clone()),
        });
    }
    let Some(extracted_from) = extracted_from else {
        return Err(Error::Unverified {
            message: "the extraction doesn't say which GDS it is of; extract it with the PDK's \
                      extraction tool"
                .to_string(),
            lvs: Box::new(lvs.clone()),
        });
    };
    if extracted_from != lvs.gds_sha256 {
        let recorded = if lvs.gds_sha256.is_empty() {
            "not recorded"
        } else {
            lvs.gds_sha256.as_str()
        };
        return Err(Error::Unverified {
            message: format!(
                "the LVS report of {} is of another GDS (sha256 {recorded}) than the extracted \
                 netlist ({extracted_from})",
                lvs.cell
            ),
            lvs: Box::new(lvs.clone()),
        });
    }
    if let Some(problem) = problem {
        return Err(Error::Extracted(format!(
            "the extracted netlist doesn't name its nets as the schematic does: {problem}"
        )));
    }
    Ok(())
}

/// Builds and validates the extracted module's package (`_block`).
fn build_package(schematic: &Package, extraction: &Extraction) -> Result<Package, Error> {
    if extraction.subcircuit != schematic.top {
        return Err(Error::Extracted(format!(
            "the extracted subcircuit is {}, not {}",
            extraction.subcircuit, schematic.top
        )));
    }
    let schematic_module = crate::top_module(schematic).map_err(Error::MissingTop)?;
    // Match `{port.name: port for port in schematic.module.ports}`: unique port
    // names in insertion order.
    let mut port_order: Vec<&str> = Vec::with_capacity(schematic_module.ports.len());
    let mut seen: HashSet<&str> = HashSet::with_capacity(schematic_module.ports.len());
    for port in &schematic_module.ports {
        if seen.insert(port.name.as_str()) {
            port_order.push(port.name.as_str());
        }
    }
    let mut expected_sorted = port_order.clone();
    expected_sorted.sort_unstable();
    let mut got_sorted: Vec<&str> = extraction.ports.iter().map(String::as_str).collect();
    got_sorted.sort_unstable();
    if got_sorted != expected_sorted {
        return Err(Error::Extracted(format!(
            "{} has pins {}, but the schematic has ports {}",
            extraction.subcircuit,
            extraction.ports.join(" "),
            port_order.join(" ")
        )));
    }
    let cards = circuit_cards::of_extraction(extraction).map_err(Error::Cards)?;
    let name = format!("{}_extracted", schematic.top);
    let module = Module {
        name: name.clone(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: schematic_module.ports.clone(),
        body: Some(module::Body::Cards(Box::new(cards))),
        ..Default::default()
    };
    let package = Package {
        top: name,
        modules: vec![module],
        ..Default::default()
    };
    circuit::validate::validate(&package).map_err(Error::Circuit)?;
    Ok(package)
}

/// Builds a validated [`Extracted`] block from `extraction`, verified against
/// `schematic` and passing LVS report `lvs` (`extracted.of_extraction`).
///
/// # Errors
///
/// Returns [`Error::Unverified`] if LVS did not pass, is for another cell, or
/// has a different or missing GDS SHA-256; [`Error::Extracted`] for a
/// `naming_problem`, mismatched subcircuit name, or mismatched ports;
/// [`Error::Cards`] if a card has no element; [`Error::MissingTop`] if
/// `schematic` lacks its top module; or [`Error::Circuit`] if validation fails.
pub fn of_extraction(
    schematic: &Package,
    extraction: &Extraction,
    lvs: &LvsReport,
) -> Result<Extracted, Error> {
    let lines = python_format::splitlines(&extraction.naming_problem);
    let problem = (!lines.is_empty()).then(|| lines.join("\n"));
    let extracted_from =
        (!extraction.gds_sha256.is_empty()).then_some(extraction.gds_sha256.as_str());
    verified(&schematic.top, extracted_from, problem.as_deref(), lvs)?;
    let package = build_package(schematic, extraction)?;
    let points = dut_places::points_of(extraction);
    let sizes = dut_places::sizes_of(extraction);
    let junctions = dut_places::junctions_of(extraction);
    let passives = dut_places::passive_points_of(extraction);
    let estimated_squares = extraction.estimated_squares.as_option().map(|squares| {
        // Round to six significant figures as Python's `float(f"{squares.ohms:.6g}")`
        // so downstream two-figure rounding in `block::ohms` matches the extraction mark.
        let rounded: f64 = python_format::format_general(squares.ohms, 6)
            .parse()
            .expect("format_general produces a parseable float");
        EstimatedSquares {
            estimated: squares.estimated,
            total: squares.transistors,
            ohms: rounded,
        }
    });
    let own_fill = match extraction.own_fill.as_option() {
        Some(fill) => OwnFill {
            squares: fill.squares,
            stated: fill.stated_exclusions,
        },
        None => OwnFill::default(),
    };
    Ok(Extracted {
        package,
        points,
        sizes,
        junctions,
        passives,
        pins: extraction.pins.clone(),
        estimated_squares,
        own_fill,
    })
}
