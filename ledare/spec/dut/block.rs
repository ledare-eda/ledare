// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a spec check records of its block (`ledare/spec/dut/block.py`,
//! `ledare/sim/stress.py`'s `fingers`, and `ledare/spec/dut/dut.py`'s
//! `chosen_mismatch`, `taken`, and `stress_coefficients`):
//!
//! - The scale of Ledare's estimate of each finger's diffusion stress
//!   ([`with_stress`], [`stress_scale`], [`chosen_stress`]), the fingers
//!   shifted on typed cards ([`stress_fingers`], [`stress_uses`]), and the
//!   stress coefficients by cell ([`stress_coefficients`]).
//! - What the netlist rests on ([`WITHOUT_STRESS`], [`ohms`],
//!   [`estimated_squares`], [`own_fill`], [`stress_words`], [`record_resting`])
//!   and the stress records ([`record_stressed`]).
//! - The mismatch choices and records ([`mismatch_choices`],
//!   [`chosen_mismatch`], [`chosen_mismatches`], [`taken_mismatches`]).
//! - The layout's bounding-box size ([`nm_to_m`], [`LayoutSize`],
//!   [`layout_size`], [`layout_size_of_tree`], [`check_library_top`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::cards::card;
use circuit_rust_proto::ledare::{Module, Package, device, module};
use dut_rust_proto::ledare::dut::StressCoefficients;
use estimate_part_rust_proto::ledare::{EstimatePart, estimate_part::Fills};
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use simulations_rust_proto::ledare::sim::TakenEstimate;
use spec_report_rust_proto::ledare::{ChosenMismatch, ChosenStress, SpecReport, spec_report};

use crate::extracted::{EstimatedSquares, Extracted, OwnFill};

/// What a schematic's netlist with MOSFETs rests on when the PDK's own models
/// include diffusion stress (`block.py`'s `WITHOUT_STRESS`).
pub const WITHOUT_STRESS: &str = "without the PDK's stress from the diffusion's length";

/// Why computing a block's records, stress, estimates, or layout size failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// An estimate's firmness, basis, or structure is invalid or unsupported.
    Estimate(String),
    /// An error from `estimates::stress_cells` (missing PDK class, bad
    /// polarity, duplicate cell, or bad quantity dimension).
    PdkEstimate(estimates::Error),
    /// A quantity failed conversion via `quantity::value_in`.
    Quantity(String),
    /// A stress calculation error (multiple stress estimates, missing `sa`/`sb`,
    /// or non-numeric card parameter).
    Stress(String),
    /// A package lacks its top module.
    MissingTop(String),
    /// A layout library's top cell or bounding box is invalid.
    Cell(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Estimate(words)
            | Error::Quantity(words)
            | Error::Stress(words)
            | Error::MissingTop(words)
            | Error::Cell(words) => f.write_str(words),
            Error::PdkEstimate(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

/// `value` ohms to two significant figures, in the unit that keeps one to three
/// digits before the point (`block.py`'s `_ohms`): `0.0523 -> "52 mΩ"`,
/// `7.24 -> "7.2 Ω"`.
#[must_use]
pub fn ohms(value: f64) -> String {
    let rounded: f64 = python_format::format_general(value, 2)
        .parse()
        .expect("format_general produces a parseable float");
    let (scale, unit) = if rounded >= 1e3 {
        (1e3, "kΩ")
    } else if rounded >= 1.0 {
        (1.0, "Ω")
    } else if rounded >= 1e-3 {
        (1e-3, "mΩ")
    } else {
        (1e-6, "µΩ")
    };
    let scaled = rounded / scale;
    if scaled >= 10.0 {
        format!("{} {unit}", python_format::format_fixed(scaled, 0))
    } else {
        format!("{} {unit}", python_format::format_fixed(scaled, 1))
    }
}

/// The words of the extraction's estimate of the `nrs` and `nrd` of
/// `counted.estimated` of its `counted.total` transistors, with the most that
/// it adds to a terminal (`block.py`'s `estimated_squares`).
#[must_use]
pub fn estimated_squares(counted: EstimatedSquares) -> String {
    let which = if counted.total == 1 {
        "its transistor".to_string()
    } else {
        format!("{} of its {} transistors", counted.estimated, counted.total)
    };
    format!(
        "with Ledare's rough estimate of the diffusion's resistance where a source's or a \
         drain's contacts don't span its width, in {which}, adding at most {} a terminal",
        ohms(counted.ohms),
    )
}

/// The words of the block's own fill as counted by the extraction
/// (`block.py`'s `own_fill`).
#[must_use]
pub fn own_fill(pdk: &Pdk, found: OwnFill) -> Vec<String> {
    let mut words = Vec::new();
    if found.squares != 0 {
        let (square, add, it) = if found.squares == 1 {
            ("square", "adds", "it")
        } else {
            ("squares", "add", "they")
        };
        let fill_reading = pdk
            .verification
            .as_option()
            .and_then(|v| v.fill.as_option())
            .map_or("", |f| f.reading.as_str());
        words.push(format!(
            "with its own fill, {} {square} of {fill_reading}, extracted as floating metal and \
             taken out exactly as the couplings that {it} {add}",
            found.squares,
        ));
    }
    let reading = pdk
        .layout
        .as_option()
        .map_or("", |l| l.stated_fill_exclusions_reading.as_str());
    if found.stated != 0 && !reading.is_empty() {
        let area = if found.stated == 1 { "area" } else { "areas" };
        words.push(format!(
            "its fill kept out of {} stated {area} by {reading}",
            found.stated,
        ));
    }
    words
}

/// Whether any netlist module of `source` contains a MOSFET device
/// (`block.py`'s `_has_mosfets`).
#[must_use]
pub fn has_mosfets(source: &Package) -> bool {
    source.modules.iter().any(|module| {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return false;
        };
        netlist
            .devices
            .iter()
            .any(|device| matches!(device.kind, Some(device::Kind::Mosfet(_))))
    })
}

/// How many fingers of `module`, an extracted module of typed cards, an
/// estimate of `cells` shifts (or would shift): each `X` device card whose
/// cell is in `cells` and whose `sa` and `sb` parameters are above 0
/// (`ledare/sim/stress.py`'s `fingers`).
///
/// # Errors
///
/// Returns [`Error::Stress`] if a matching `X` device card omits `sa` or `sb`
/// or has a non-numeric value for either.
pub fn stress_fingers(module: &Module, cells: &HashSet<String>) -> Result<usize, Error> {
    let Some(module::Body::Cards(cards)) = &module.body else {
        return Ok(0);
    };
    let mut found = 0usize;
    for card in &cards.cards {
        let Some(card::Element::Device(device)) = &card.element else {
            continue;
        };
        if !card.name.starts_with('X') || !cells.contains(&device.cell) {
            continue;
        }
        // Match Python's `{p.name: p.value for p in card.device.parameters}` (last wins).
        let mut params: HashMap<&str, &str> = HashMap::with_capacity(device.parameters.len());
        for parameter in &device.parameters {
            params.insert(parameter.name.as_str(), parameter.value.as_str());
        }
        let read = |key: &str| -> Result<f64, Error> {
            let value = params.get(key).copied().ok_or_else(|| {
                Error::Stress(format!(
                    "{}: {} has no {}",
                    module.name,
                    card.name,
                    ledare_literals::quoted(key),
                ))
            })?;
            circuit_cards::number(value, 0).map_err(|error| Error::Stress(error.0))
        };
        let sa = read("sa")?;
        let sb = read("sb")?;
        if sa > 0.0 && sb > 0.0 {
            found += 1;
        }
    }
    Ok(found)
}

/// The scale of an estimate of a finger's stress written on each extracted
/// finger's instance (`block.py`'s `stress_scale`): `0.0` where declined,
/// `chosen.own_scale` where non-zero, else `1.0`.
#[must_use]
pub fn stress_scale(chosen: &ChosenStress) -> f64 {
    if chosen.declined {
        return 0.0;
    }
    if chosen.own_scale == 0.0 {
        1.0
    } else {
        chosen.own_scale
    }
}

/// The `ChosenStress` record of `estimate`, for `fingers` shifted fingers and
/// the block's choices `declined` and `overrides` (`block.py`'s `chosen_stress`).
///
/// # Errors
///
/// Returns [`Error::Estimate`] if `estimate` lacks a known firmness or basis,
/// or [`Error::Stress`] if `fingers` exceeds `i32::MAX`.
pub fn chosen_stress(
    estimate: &EstimatePart,
    fingers: usize,
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<ChosenStress, Error> {
    let firmness = estimates::firmness_words(estimate.firmness).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ))
    })?;
    let estimated = estimates::estimated_words(estimate.firmness).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ))
    })?;
    let basis = planned_estimates::basis_words(estimate.basis).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no basis, which its words name",
            estimate.name
        ))
    })?;
    let fingers = i32::try_from(fingers)
        .map_err(|_| Error::Stress(format!("finger count {fingers} exceeds i32")))?;
    Ok(ChosenStress {
        estimate: estimate.name.clone(),
        phrase: estimate.phrase.clone(),
        firmness: firmness.to_string(),
        estimated: estimated.to_string(),
        basis: basis.to_string(),
        source: estimate.source.clone(),
        missing: estimate.missing.clone(),
        fingers,
        declined: declined.contains(&estimate.name),
        own_scale: overrides.get(&estimate.name).copied().unwrap_or(0.0),
        ..Default::default()
    })
}

/// The scale of Ledare's estimate of a finger's stress that `dut` carries
/// (`block.py`'s `with_stress`): `None` for a schematic or when `stressed` is
/// empty, otherwise the scale of the single stress estimate.
///
/// # Errors
///
/// Returns [`Error::Stress`] if `dut` has cards and `stressed` contains more
/// than one estimate, [`Error::MissingTop`] if `dut` lacks its top module, or
/// [`Error::Estimate`] if the estimate lacks firmness or basis.
pub fn with_stress(
    dut: &Package,
    pdk: &Pdk,
    stressed: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<Option<f64>, Error> {
    let module = crate::top_module(dut).map_err(Error::MissingTop)?;
    if !matches!(module.body, Some(module::Body::Cards(_))) || stressed.is_empty() {
        return Ok(None);
    }
    if stressed.len() != 1 {
        return Err(Error::Stress(format!(
            "{} has {} estimates of a finger's stress, but its subcircuits take one scale",
            pdk.name,
            stressed.len()
        )));
    }
    let chosen = chosen_stress(&stressed[0], 0, declined, overrides)?;
    Ok(Some(stress_scale(&chosen)))
}

/// Each stress estimate in `stressed` (in input order) that shifts at least one
/// finger of `dut`, or that the block declines or overrides (`block.py`'s
/// `stress_uses`).
///
/// Returns an empty list for a schematic (a module without `Cards`) or when
/// `stressed` is empty.
///
/// # Errors
///
/// Returns [`Error::MissingTop`], [`Error::PdkEstimate`], or [`Error::Stress`].
pub fn stress_uses<'a>(
    dut: &Package,
    pdk: &Pdk,
    stressed: &'a [EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<Vec<(&'a EstimatePart, usize)>, Error> {
    let module = crate::top_module(dut).map_err(Error::MissingTop)?;
    if !matches!(module.body, Some(module::Body::Cards(_))) || stressed.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for estimate in stressed {
        let map = estimates::stresses(std::slice::from_ref(estimate));
        let cells: HashSet<String> = estimates::stress_cells(pdk, &map)
            .map_err(Error::PdkEstimate)?
            .into_iter()
            .map(|(cell, _, _)| cell)
            .collect();
        let count = stress_fingers(module, &cells)?;
        if count > 0 || declined.contains(&estimate.name) || overrides.contains_key(&estimate.name)
        {
            found.push((estimate, count));
        }
    }
    Ok(found)
}

/// The words of an extracted netlist's fingers shifted by `estimate`, declined,
/// or scaled by the block's own factor (`block.py`'s `stress_words`).
///
/// # Errors
///
/// Returns [`Error::Estimate`] if firmness is required and unset.
pub fn stress_words(
    estimate: &EstimatePart,
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<String, Error> {
    if declined.contains(&estimate.name) {
        let estimated = estimates::estimated_words(estimate.firmness).ok_or_else(|| {
            Error::Estimate(format!(
                "{} states no firmness, which its words name",
                estimate.name
            ))
        })?;
        return Ok(format!("without {estimated} {}", estimate.phrase));
    }
    if let Some(&scale) = overrides.get(&estimate.name) {
        return Ok(format!(
            "with the block's own {}, {} times the coefficients, in place of Ledare's estimate",
            estimate.phrase,
            python_format::format_g(scale),
        ));
    }
    let firmness = estimates::firmness_words(estimate.firmness).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ))
    })?;
    Ok(format!(
        "with {firmness} of the {}, from {}",
        estimate.phrase, estimate.source,
    ))
}

/// Records in `report.resting` what `dut`'s netlist on `pdk` rests on that the
/// PDK does not publish or leaves out of its models (`block.py`'s
/// `record_resting`).
///
/// `schematic` is the source schematic for an extracted block (`None` when
/// `dut` is itself the schematic).
///
/// # Errors
///
/// Returns any error from [`stress_uses`], [`stress_words`], or an estimate
/// lacking firmness.
#[allow(clippy::too_many_arguments)]
pub fn record_resting(
    dut: &Package,
    schematic: Option<&Package>,
    pdk: &Pdk,
    report: &mut SpecReport,
    stressed: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
    extracted: Option<&Extracted>,
) -> Result<(), Error> {
    report.resting.clear();
    let source = schematic.unwrap_or(dut);
    let mosfets = has_mosfets(source);
    if report.netlist == EnumValue::from(spec_report::Netlist::EXTRACTED) {
        if let Some(ext) = extracted {
            if let Some(counted) = ext.estimated_squares
                && counted.estimated != 0
            {
                report.resting.push(estimated_squares(counted));
            }
            report.resting.extend(own_fill(pdk, ext.own_fill));
        }
        for (estimate, _) in stress_uses(dut, pdk, stressed, declined, overrides)? {
            report
                .resting
                .push(stress_words(estimate, declined, overrides)?);
        }
    } else if mosfets {
        if pdk.diffusion_stress {
            report.resting.push(WITHOUT_STRESS.to_string());
        }
        for estimate in stressed {
            if !declined.contains(&estimate.name) {
                let firmness = estimates::firmness_words(estimate.firmness).ok_or_else(|| {
                    Error::Estimate(format!(
                        "{} states no firmness, which its words name",
                        estimate.name
                    ))
                })?;
                report
                    .resting
                    .push(format!("without {firmness} of the {}", estimate.phrase));
            }
        }
    }
    Ok(())
}

/// Records in `report.stressed` each stress estimate that `dut` uses, declines,
/// or scales, sorted by estimate name (`block.py`'s `record_stressed`).
///
/// # Errors
///
/// Returns any error from [`stress_uses`] or [`chosen_stress`].
pub fn record_stressed(
    dut: &Package,
    pdk: &Pdk,
    report: &mut SpecReport,
    stressed: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<(), Error> {
    report.stressed.clear();
    let mut uses = stress_uses(dut, pdk, stressed, declined, overrides)?;
    uses.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    for (estimate, count) in uses {
        report
            .stressed
            .push(chosen_stress(estimate, count, declined, overrides)?);
    }
    Ok(())
}

/// Filters `declined` and `overrides` down to those named in `estimated`
/// (`block.py`'s `mismatch_choices`).
#[must_use]
pub fn mismatch_choices(
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> (BTreeSet<String>, BTreeMap<String, f64>) {
    let names: HashSet<&str> = estimated.iter().map(|e| e.name.as_str()).collect();
    let chosen_declined = declined
        .iter()
        .filter(|name| names.contains(name.as_str()))
        .cloned()
        .collect();
    let chosen_overrides = overrides
        .iter()
        .filter(|(name, _)| names.contains(name.as_str()))
        .map(|(name, &value)| (name.clone(), value))
        .collect();
    (chosen_declined, chosen_overrides)
}

/// The `ChosenMismatch` record of a mismatch estimate and the block's choices
/// (`dut.py`'s `chosen_mismatch`).
///
/// # Errors
///
/// Returns [`Error::Estimate`] if firmness or basis is unset, or
/// [`Error::Quantity`] if the mismatch coefficient fails conversion to `"%*um"`.
pub fn chosen_mismatch(
    estimate: &EstimatePart,
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<ChosenMismatch, Error> {
    let firmness = estimates::firmness_words(estimate.firmness).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ))
    })?;
    let estimated = estimates::estimated_words(estimate.firmness).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ))
    })?;
    let basis = planned_estimates::basis_words(estimate.basis).ok_or_else(|| {
        Error::Estimate(format!(
            "{} states no basis, which its words name",
            estimate.name
        ))
    })?;
    let (cell, coefficient_percent_um) = match &estimate.fills {
        Some(Fills::Mismatch(m)) => (
            m.cell.clone(),
            quantity::value_in(&m.coefficient, estimates::OWN_MISMATCH_UNIT)
                .map_err(|error| Error::Quantity(error.to_string()))?,
        ),
        _ => (
            String::new(),
            quantity::value_in(&Quantity::default(), estimates::OWN_MISMATCH_UNIT)
                .map_err(|error| Error::Quantity(error.to_string()))?,
        ),
    };
    Ok(ChosenMismatch {
        estimate: estimate.name.clone(),
        phrase: estimate.phrase.clone(),
        firmness: firmness.to_string(),
        estimated: estimated.to_string(),
        basis: basis.to_string(),
        source: estimate.source.clone(),
        missing: estimate.missing.clone(),
        cell,
        coefficient_percent_um,
        declined: declined.contains(&estimate.name),
        own_percent_um: overrides.get(&estimate.name).copied().unwrap_or(0.0),
        ..Default::default()
    })
}

/// The `ChosenMismatch` records of `estimated`, sorted by estimate name
/// (`dut.py`'s `BlockUnderTest.mismatches`).
///
/// # Errors
///
/// Returns any error from [`chosen_mismatch`].
pub fn chosen_mismatches(
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<Vec<ChosenMismatch>, Error> {
    let mut ordered: Vec<&EstimatePart> = estimated.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    ordered
        .into_iter()
        .map(|estimate| chosen_mismatch(estimate, declined, overrides))
        .collect()
}

/// The block's choices of `estimated`, sorted by estimate name, in `"%*um"`
/// (`dut.py`'s `BlockUnderTest.taken`).
#[must_use]
pub fn taken_mismatches(
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Vec<TakenEstimate> {
    let (chosen_declined, chosen_overrides) = mismatch_choices(estimated, declined, overrides);
    let mut ordered: Vec<&EstimatePart> = estimated.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    ordered
        .into_iter()
        .map(|estimate| {
            let figure = chosen_overrides.get(&estimate.name).map(|&value| Quantity {
                value: Some(value),
                unit: Some(estimates::OWN_MISMATCH_UNIT.to_string()),
                ..Default::default()
            });
            TakenEstimate {
                name: estimate.name.clone(),
                declined: chosen_declined.contains(&estimate.name),
                figure: figure.map_or_else(MessageField::none, MessageField::some),
                ..Default::default()
            }
        })
        .collect()
}

/// The stress coefficients of each MOSFET cell shifted by `parts`, sorted by
/// cell name (`dut.py`'s `BlockUnderTest.cells` via
/// `stress_estimates.coefficients`).
///
/// Unlike `dut.py`'s `stress_estimates.coefficients(pdk, stressed or None)` —
/// which falls back to loading the PDK's own stress-estimate coefficient files
/// when `stressed` is empty — this helper takes resolved parts only and
/// returns an empty vector for an empty slice. The caller assembling
/// `BlockUnderTest` resolves that fallback and passes the PDK's default stress
/// parts when no override list was loaded.
///
/// # Errors
///
/// Returns [`Error::PdkEstimate`] if `estimates::stress_cells` fails.
pub fn stress_coefficients(
    pdk: &Pdk,
    parts: &[EstimatePart],
) -> Result<Vec<StressCoefficients>, Error> {
    let map = estimates::stresses(parts);
    let mut cells = estimates::stress_cells(pdk, &map).map_err(Error::PdkEstimate)?;
    cells.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(cells
        .into_iter()
        .map(|(cell, _, c)| StressCoefficients {
            cell,
            kvth0: c.kvth0,
            ku0: c.ku0,
            wkvth0: c.wkvth0,
            wku0: c.wku0,
            reference: c.reference,
            ..Default::default()
        })
        .collect())
}

/// Converts whole nanometres to metres by dividing by exact `1e9`
/// (`ledare/units.py`'s `nm_to_m`).
#[must_use]
pub fn nm_to_m(value: i128) -> f64 {
    (value as f64) / 1e9
}

/// A cell's bounding-box size in metres (`block.py`'s `LayoutSize`).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutSize {
    /// Width of the cell's bounding box, in `"m"`.
    pub width: Quantity,
    /// Height of the cell's bounding box, in `"m"`.
    pub height: Quantity,
}

impl LayoutSize {
    /// Area in square metres (`width_m * height_m`, unit `"m^2"`).
    #[must_use]
    pub fn area(&self) -> Quantity {
        let w = quantity::value_in(&self.width, "m")
            .unwrap_or_else(|_| self.width.value.unwrap_or(0.0));
        let h = quantity::value_in(&self.height, "m")
            .unwrap_or_else(|_| self.height.value.unwrap_or(0.0));
        Quantity {
            value: Some(w * h),
            unit: Some("m^2".to_string()),
            ..Default::default()
        }
    }
}

/// Checks that `library.top` matches `schematic_name`, matching `dut.py`'s
/// check on `--cells`.
///
/// # Errors
///
/// Returns [`Error::Cell`] with `dut.py`'s words when `library.top` differs.
pub fn check_library_top(
    cells_path: &str,
    library: &Library,
    schematic_name: &str,
) -> Result<(), Error> {
    if library.top != schematic_name {
        return Err(Error::Cell(format!(
            "{cells_path} has the cells of {}, not of the block's schematic, {schematic_name}",
            library.top
        )));
    }
    Ok(())
}

/// The bounding-box size of `tree`'s top cell over every shape, pin and placed
/// block (`block.py`'s `layout_size`), via `dut_places::bbox`.
///
/// # Errors
///
/// Returns [`Error::Cell`] if any visited cell is empty or transforming a
/// placed cell overflows 64 bits.
pub fn layout_size_of_tree(tree: &dut_places::Tree) -> Result<LayoutSize, Error> {
    let bbox = dut_places::bbox(tree).map_err(|error| Error::Cell(error.to_string()))?;
    let width_nm = i128::from(bbox.x1) - i128::from(bbox.x0);
    let height_nm = i128::from(bbox.y1) - i128::from(bbox.y0);
    Ok(LayoutSize {
        width: Quantity {
            value: Some(nm_to_m(width_nm)),
            unit: Some("m".to_string()),
            ..Default::default()
        },
        height: Quantity {
            value: Some(nm_to_m(height_nm)),
            unit: Some("m".to_string()),
            ..Default::default()
        },
    })
}

/// The bounding-box size of `library`'s top cell over every shape, pin and
/// placed block (`block.py`'s `layout_size(read_cell(library))`), reading the
/// library into a `cell_tree::Tree` and delegating to [`layout_size_of_tree`].
///
/// # Errors
///
/// Returns [`Error::Cell`] if `library` fails `cell_tree::Tree::read` or
/// `dut_places::bbox` checks (missing cell, duplicate placement name, cycle,
/// invalid rectangle, empty cell, or 64-bit coordinate overflow).
pub fn layout_size(library: &Library) -> Result<LayoutSize, Error> {
    let tree = dut_places::Tree::read(library.encode_to_vec())
        .map_err(|error| Error::Cell(error.to_string()))?;
    layout_size_of_tree(&tree)
}
