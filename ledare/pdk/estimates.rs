// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ledare's estimates as a block takes them, the crate `estimates`: the one
//! implementation of what estimates.py's `taken`, `own_figure` and `dealt`
//! do, which estimates.py calls through `ledare.pdk._estimates`
//! (estimates_extension.rs), so that a spec check's pool, through
//! ledare/spec/dut, and sign-off's symmetry calibration in Rust deal one
//! block's choices alike; and the words in which a result says that it
//! rests on a mismatch of Ledare's choosing (`resting_words`), which the
//! spec checks' words (ledare/spec/words.rs) give, and of a passive unit of
//! the symmetry calibration (`resting_of_cell`, as operating_point.py's
//! `resting`) (proposals/measurement_api.md, "Passive units' estimates";
//! decisions/pdks_and_tools.md, "Estimates").
//!
//! It reads an estimate as the part that programs read (estimate_part.proto)
//! and judges nothing, so that a planner may link it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use buffa::EnumValue;
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{EstimatePart, Firmness};
use pdk_rust_proto::ledare::Pdk;
use pdk_rust_proto::ledare::mismatch_cell::Form;
use python_format::float_repr;

/// Why what a block takes of Ledare's estimates can't be dealt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Of the block's choices, or of an estimate that a run can't deal: a
    /// ValueError in estimates.py.
    Estimate(String),
    /// Of an estimate's figure, a quantity that doesn't convert to its
    /// unit: quantity.py's QuantityError.
    Quantity(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Estimate(words) | Error::Quantity(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Error {}

/// The unit in which a block or a sweep gives its own figure in place of
/// a mismatch's coefficient.
pub const OWN_MISMATCH_UNIT: &str = "%*um";

/// Ok unless what a block takes of `estimated`, the estimates that a run
/// loaded, is of them: each of `declined`, the estimates that it declines,
/// and of `overrides`, its own figures in place of others', in each one's
/// unit, one of them, none both, and each figure above 0, as the BUILD
/// file holds them (ledare/listing.bzl, `estimate_problems`). It refuses,
/// in this order, the names that the run didn't load, those both declined
/// and overridden (`taken_names`), then each override's figure in the order
/// of their names (`taken_figure`).
pub fn taken(
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<(), Error> {
    taken_names(estimated, declined, &overrides.keys().cloned().collect())?;
    for (name, &value) in overrides {
        taken_figure(name, value)?;
    }
    Ok(())
}

/// Ok unless the names of what a block takes of `estimated` are of them:
/// each of `declined` and of `overridden`, the estimates that it gives its
/// own figures for, one of them, none both; `taken`'s checks before any of
/// its figures, which a caller that converts each figure as it reaches it
/// runs first (estimates_extension.rs).
pub fn taken_names(
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overridden: &BTreeSet<String>,
) -> Result<(), Error> {
    let names: BTreeSet<&str> = estimated.iter().map(|e| e.name.as_str()).collect();
    let unknown: BTreeSet<&str> = declined
        .iter()
        .chain(overridden)
        .map(String::as_str)
        .filter(|name| !names.contains(name))
        .collect();
    if !unknown.is_empty() {
        // "none" where the words are empty, as of an estimate named "" too.
        let loaded = match joined(&names) {
            words if words.is_empty() => "none".to_string(),
            words => words,
        };
        return Err(Error::Estimate(format!(
            "{} is no estimate that the run loaded; it loaded {loaded}",
            joined(&unknown)
        )));
    }
    let both: BTreeSet<&str> = declined
        .intersection(overridden)
        .map(String::as_str)
        .collect();
    if !both.is_empty() {
        return Err(Error::Estimate(format!(
            "{} is both declined and overridden",
            joined(&both)
        )));
    }
    Ok(())
}

/// Ok unless `value`, a block's own figure for the estimate `name`, isn't
/// above 0, NaN too, which is above nothing; refused in the words of
/// Python's `repr` of the float.
pub fn taken_figure(name: &str, value: f64) -> Result<(), Error> {
    let above = value > 0.0;
    if above {
        return Ok(());
    }
    Err(Error::Estimate(format!(
        "{name}'s own figure is {}, not above 0",
        float_repr(value)
    )))
}

fn joined(names: &BTreeSet<&str>) -> String {
    names.iter().copied().collect::<Vec<_>>().join(", ")
}

/// The figure of `estimate` in the unit in which a block or a sweep gives
/// its own in its place: a mismatch's coefficient, in % um, and a finger's
/// stress's scale of its coefficients, 1. An own figure equal to it would
/// change nothing. Refuses an estimate of neither.
pub fn own_figure(estimate: &EstimatePart) -> Result<f64, Error> {
    match &estimate.fills {
        Some(Fills::Mismatch(form)) => {
            quantity::value_in(&form.coefficient, OWN_MISMATCH_UNIT).map_err(quantity_error)
        }
        Some(Fills::Stress(_)) => Ok(1.0),
        _ => Err(Error::Estimate(format!(
            "{} is no mismatch or stress that a run deals",
            estimate.name
        ))),
    }
}

fn quantity_error(error: quantity::Error) -> Error {
    Error::Quantity(error.to_string())
}

/// An estimate of a mismatch as a Monte Carlo sample's netlist deals it
/// (ledare/sim/mismatch.py's `Estimated`, compile.proto's `Estimate`): the
/// cell's `parameter` varied by `scale` times a unit's standard normal
/// value, `parallel` counting the units; `scale` None where the block
/// declines the estimate, whose units the netlist leaves at their nominal
/// values.
#[derive(Clone, Debug, PartialEq)]
pub struct Dealt {
    pub name: String,
    pub cell: String,
    pub parameter: String,
    pub parallel: String,
    pub scale: Option<f64>,
}

/// `estimated`, estimates of a mismatch, as a Monte Carlo sample's netlist
/// deals them, in their order: each one's coefficient in the netlists' unit
/// of length, `length_unit_m` (the PDK's `Simulation.length_unit_m`), or,
/// where the block gives its own in its place (`overrides`, in % um), the
/// block's; or none of those that it declines (`declined`). Refuses first
/// what `taken` refuses, then, estimate by estimate, one of no mismatch, or
/// any where the unit isn't above 0, and a coefficient that doesn't convert.
pub fn dealt(
    length_unit_m: f64,
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<Vec<Dealt>, Error> {
    taken(estimated, declined, overrides)?;
    // A NaN unit passes, as `unit <= 0` didn't refuse it.
    let unitless = length_unit_m <= 0.0;
    let mut found = Vec::with_capacity(estimated.len());
    for estimate in estimated {
        let form = match &estimate.fills {
            Some(Fills::Mismatch(form)) if !unitless => form,
            _ => {
                return Err(Error::Estimate(format!(
                    "{} is no mismatch that a netlist deals",
                    estimate.name
                )));
            }
        };
        let scale = if declined.contains(&estimate.name) {
            None
        } else {
            let coefficient = match overrides.get(&estimate.name) {
                Some(&own) => own,
                None => quantity::value_in(&form.coefficient, OWN_MISMATCH_UNIT)
                    .map_err(quantity_error)?,
            };
            // A percent of a micrometre, in the netlists' unit of length.
            Some(coefficient / 100.0 * 1e-6 / length_unit_m)
        };
        found.push(Dealt {
            name: estimate.name.clone(),
            cell: form.cell.clone(),
            parameter: form.parameter.clone(),
            parallel: form.parallel.clone(),
            scale,
        });
    }
    Ok(found)
}

/// How far to trust an estimate, in the words that the results quote of
/// the estimate (estimates.py's `FIRMNESS`): "Ledare's estimate" of a
/// measured figure, "Ledare's rough estimate" of any other; None where the
/// estimate states neither.
pub fn firmness_words(firmness: EnumValue<Firmness>) -> Option<&'static str> {
    match firmness.as_known() {
        Some(Firmness::MEASURED) => Some("Ledare's estimate"),
        Some(Firmness::ROUGH) => Some("Ledare's rough estimate"),
        _ => None,
    }
}

/// How far to trust an estimate, in the words that the results quote
/// before its phrase (estimates.py's `ESTIMATED`): "Ledare's estimated
/// resistor mismatch"; None where the estimate states neither.
pub fn estimated_words(firmness: EnumValue<Firmness>) -> Option<&'static str> {
    match firmness.as_known() {
        Some(Firmness::MEASURED) => Some("Ledare's estimated"),
        Some(Firmness::ROUGH) => Some("Ledare's roughly estimated"),
        _ => None,
    }
}

/// A mismatch of Ledare's choosing that a result rests on, with the words
/// that its phrase needs, as the run took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resting<'a> {
    /// Ledare's reading of the PDK's documented matching, of a cell whose
    /// models draw none, by the device class that has the cell.
    Documented { device_class: &'a str },
    /// Ledare's estimate, dealt: its `estimated` words and its phrase.
    Dealt { estimated: &'a str, phrase: &'a str },
    /// Ledare's estimate, which the block declines.
    Declined { estimated: &'a str, phrase: &'a str },
    /// The block's own figure in place of Ledare's estimate, of the
    /// estimate's firmness.
    Own { phrase: &'a str, firmness: &'a str },
}

/// The words in which a result says what it rests on, as the sign-off
/// table's spec line and the symmetry check's passive units say it: "with
/// Ledare's estimated resistor mismatch", "without Ledare's estimated
/// resistor mismatch", "with the block's own resistor mismatch, in place of
/// Ledare's estimate", or "with the `mim` mismatch that Ledare reads from
/// the PDK's documented matching".
pub fn resting_words(resting: Resting<'_>) -> String {
    match resting {
        Resting::Documented { device_class } => format!(
            "with the `{device_class}` mismatch that Ledare reads from the PDK's documented matching"
        ),
        Resting::Dealt { estimated, phrase } => format!("with {estimated} {phrase}"),
        Resting::Declined { estimated, phrase } => format!("without {estimated} {phrase}"),
        Resting::Own { phrase, firmness } => {
            format!("with the block's own {phrase}, in place of {firmness}")
        }
    }
}

/// Where a unit of `cell`'s spread rests on a mismatch of Ledare's choosing,
/// as the symmetry calibration's passive units say it (estimates.py's
/// `resting`), cells compared without their case: the first of `estimated`
/// of the cell, as the block takes it, declined where `declined` holds it,
/// its own figure where `overridden`, the names of the estimates that it
/// gives its own figures for, holds it; else Ledare's
/// reading of the PDK's documented matching where `pdk` adds the cell's
/// mismatch, named by the first capacitor class of the cell, or by the cell
/// where none is; empty where the PDK's models alone deal it. Refuses an
/// estimate of the cell that states no firmness.
pub fn resting_of_cell(
    pdk: &Pdk,
    cell: &str,
    estimated: &[EstimatePart],
    declined: &BTreeSet<String>,
    overridden: &BTreeSet<String>,
) -> Result<String, Error> {
    let lower = cell.to_lowercase();
    for estimate in estimated {
        // An estimate of no mismatch is of the empty cell, as its unset
        // form's is.
        let estimated_cell = match &estimate.fills {
            Some(Fills::Mismatch(form)) => form.cell.as_str(),
            _ => "",
        };
        if estimated_cell.to_lowercase() != lower {
            continue;
        }
        let phrase = estimate.phrase.as_str();
        let unstated = || {
            Error::Estimate(format!(
                "{} states no firmness, which its words name",
                estimate.name
            ))
        };
        let resting = if declined.contains(&estimate.name) {
            Resting::Declined {
                estimated: estimated_words(estimate.firmness).ok_or_else(unstated)?,
                phrase,
            }
        } else if overridden.contains(&estimate.name) {
            Resting::Own {
                phrase,
                firmness: firmness_words(estimate.firmness).ok_or_else(unstated)?,
            }
        } else {
            Resting::Dealt {
                estimated: estimated_words(estimate.firmness).ok_or_else(unstated)?,
                phrase,
            }
        };
        return Ok(resting_words(resting));
    }
    for found in &pdk.simulation.mismatch_cells {
        if found.cell.to_lowercase() == lower && matches!(found.form, Some(Form::Added(_))) {
            let device_class = pdk
                .capacitor_classes
                .iter()
                .find(|class| class.cell.to_lowercase() == lower)
                .map_or(cell, |class| class.name.as_str());
            return Ok(resting_words(Resting::Documented { device_class }));
        }
    }
    Ok(String::new())
}

#[cfg(test)]
#[path = "estimates_tests.rs"]
mod tests;
