// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Recording a measurement (proposals/done/measurements.md, step 3): an
//! expectation of values (`values`), each quantity checked whole when it is
//! stated, and every value against what its limit holds beside the use's
//! requirement (`holds`); its limit made of quantities, into whose unit
//! its values are converted (`Made`); and the measurement that it records,
//! of the value nearest failing, all but its test and condition, which the
//! recording gives (decisions/specs.md, "A measurement's figures reach
//! the core as quantities, ..."). As spec.py's `Expectation` and
//! `_recorded` did, in their order and their words: of a statement's faults
//! that the crate checks, the first that spec.py checked gives its error.
//! What isn't a quantity, its caller refuses before (spec.py, naming its
//! Python type; the runner of data, its type checker).

use std::collections::HashSet;
use std::fmt;

use buffa::{EnumValue, Enumeration, MessageField};
use expectations_rust_proto::ledare::Statistic;
use holds_rust_proto::ledare::Holds;
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::{Every, EveryMember, Limit, Measurement, Sampled};
use quantity_rust_proto::ledare::Quantity;

use crate::Error;
use crate::limits;
use crate::values::{Given, Held, Value, whole};

/// ngspice's absolute tolerance of a node's voltage, `vntol`, in volts: its
/// default, ledare/sim/tolerances.py's `VNTOL`, to which
/// expectations_extension_test holds it.
const VNTOL: f64 = 1e-6;

/// How far below zero a drop that holds a supply's wiring may come out and
/// still be a drop of zero: ngspice converges each node's voltage to its
/// vntol, so a difference of two, as a drop is, to twice that.
const DROP_NOISE: f64 = 2.0 * VNTOL;

/// Bounds that lie closer together than this fraction of their size or the
/// limit's are the rounding of samples that don't vary, about 1e-16 of
/// them: the blocks' checks' bounds stand 0.66 % of their limits from their
/// estimates at the least.
const UNSPREAD: f64 = 1e-12;

/// Why an expectation can't be stated, as spec.py raised it: of a quantity,
/// one without its value or its unit, a unit that the registry doesn't read
/// or a value that doesn't convert, which Python raises as its
/// `QuantityError`; else a `ValueError`'s words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    Quantity(String),
    Value(Error),
}

impl Refusal {
    /// The crate `quantity`'s error as it is.
    fn unit(error: quantity::Error) -> Refusal {
        Refusal::Quantity(error.to_string())
    }

    /// The crate `quantity`'s error of what `named` names.
    fn of(named: &str, error: quantity::Error) -> Refusal {
        Refusal::Quantity(format!("{named}: {error}"))
    }
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Refusal {
        Refusal::Value(error)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Quantity(words) => f.write_str(words),
            Refusal::Value(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Refusal {}

/// Checks that a range's bounds are in one unit (`Expectation::between`).
pub fn check_between_units(label: &str, low_unit: &str, high_unit: &str) -> Result<(), Error> {
    if high_unit != low_unit {
        return Err(Error(format!(
            "{label}: a range's bounds are in one unit, not in {low_unit} and {high_unit}"
        )));
    }
    Ok(())
}

/// Checks that `within`'s tolerance is in the unit of its target's differences
/// (`Expectation::within`): `dB` about a level, `K` about `degC`, the target's
/// own else.
pub fn check_within_units(
    label: &str,
    target_unit: &str,
    tolerance_unit: &str,
) -> Result<(), Refusal> {
    let difference = quantity::difference_unit(target_unit).map_err(Refusal::unit)?;
    if tolerance_unit != difference {
        return Err(Error(format!(
            "{label}: a tolerance about a target in {target_unit} is in {difference}, the unit of \
             its differences, not in {tolerance_unit}"
        ))
        .into());
    }
    Ok(())
}

/// Checks that `within_relative`'s target has a true zero
/// (`Expectation::within_relative`): refused about a level or `degC`.
pub fn check_within_relative_target_unit(label: &str, target_unit: &str) -> Result<(), Refusal> {
    if !quantity::has_true_zero(target_unit).map_err(Refusal::unit)? {
        let difference = quantity::difference_unit(target_unit).map_err(Refusal::unit)?;
        return Err(Error(format!(
            "{label}: a tolerance relative to a target in {target_unit} means nothing, as 0 \
             {target_unit} is no zero of the quantity: state it in {difference}, within(target, \
             tolerance)"
        ))
        .into());
    }
    Ok(())
}

/// An expectation labelled `label` of its values, each by its key, of
/// several (`worst`) or of one, named by nothing, waiting for its limit,
/// which holds `holds` beside the use's requirement.
#[derive(Clone, PartialEq, Debug)]
pub struct Expectation {
    label: String,
    every: bool,
    values: Vec<(String, Value)>,
    holds: EnumValue<Holds>,
}

impl Expectation {
    /// The expectation of `values`: each quantity checked whole, its value
    /// and its unit, which the registry reads, an error of one that isn't
    /// naming it, and a difference of levels in dB; then each value checked
    /// against what `holds` says that it holds (`holding`).
    pub fn new(
        label: &str,
        every: bool,
        values: Vec<(String, Given)>,
        holds: EnumValue<Holds>,
    ) -> Result<Expectation, Refusal> {
        let mut expectation = Expectation {
            label: label.to_string(),
            every,
            values: Vec::with_capacity(values.len()),
            holds,
        };
        for (key, given) in values {
            let named = expectation.named(&key);
            let difference = matches!(given, Given::Difference(_));
            let value = Value::of(given).map_err(|e| Refusal::of(&named, e))?;
            // A difference of levels is given in dB, the level of a ratio,
            // as a caller states one that it converted into another unit,
            // so that no limit reads it otherwise.
            if difference
                && !quantity::unspecified_ratio_level(value.unit()).map_err(Refusal::unit)?
            {
                return Err(Refusal::Quantity(format!(
                    "{named}: a difference of levels is given in dB, the level of a ratio, not in {}",
                    value.unit()
                )));
            }
            expectation.values.push((key, value));
        }
        for (key, value) in &expectation.values {
            expectation.check_holding(key, value)?;
        }
        Ok(expectation)
    }

    fn named(&self, key: &str) -> String {
        named(&self.label, self.every, key)
    }

    /// Checks `value` against what the limit holds: one that holds a
    /// supply's wiring read in V where it is of a voltage's dimension, as
    /// it is, in its own unit, else.
    fn check_holding(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        let wiring = self.holds == Holds::SUPPLY_WIRING
            && quantity::same_dimension(value.unit(), "V").map_err(Refusal::unit)?;
        let (held, unit) = if wiring {
            (value.converted("V", None).map_err(Refusal::unit)?, "V")
        } else {
            (value.held(), value.unit())
        };
        Ok(holding(&held, &self.named(key), unit, self.holds)?)
    }

    /// `limit`, a bound of a limit, which is a quantity: its value and its
    /// unit, where it is whole.
    fn stated(&self, limit: &Quantity) -> Result<(f64, String), Refusal> {
        whole(limit).map_err(|e| Refusal::Quantity(format!("{}: its limit is {e}", self.label)))
    }

    /// At least `limit`.
    pub fn at_least(&self, limit: &Quantity) -> Result<Made, Refusal> {
        let (bound, unit) = self.stated(limit)?;
        self.made(limits::at_least(bound), unit)
    }

    /// At most `limit`.
    pub fn at_most(&self, limit: &Quantity) -> Result<Made, Refusal> {
        let (bound, unit) = self.stated(limit)?;
        self.made(limits::at_most(bound), unit)
    }

    /// From `low` to `high`, both in one unit.
    pub fn between(&self, low: &Quantity, high: &Quantity) -> Result<Made, Refusal> {
        let (bottom, unit) = self.stated(low)?;
        let (top, top_unit) = self.stated(high)?;
        check_between_units(&self.label, &unit, &top_unit)?;
        self.made(limits::between(bottom, top)?, unit)
    }

    /// Within `tolerance` of `target`, in absolute terms: a tolerance in
    /// the unit of the target's differences (`difference_unit`), dB about
    /// a level, K about degC, the target's own else.
    pub fn within(&self, target: &Quantity, tolerance: &Quantity) -> Result<Made, Refusal> {
        let (about, unit) = self.stated(target)?;
        let (by, by_unit) = self.stated(tolerance)?;
        check_within_units(&self.label, &unit, &by_unit)?;
        self.made(limits::within(about, by)?, unit)
    }

    /// Within `fraction` of `target`, as 0.05 for ±5 %: refused about a
    /// quantity whose 0 is no quantity, a level or degC.
    pub fn within_relative(&self, target: &Quantity, fraction: f64) -> Result<Made, Refusal> {
        let (about, unit) = self.stated(target)?;
        check_within_relative_target_unit(&self.label, &unit)?;
        self.made(limits::within_relative(about, fraction)?, unit)
    }

    /// `limit`, in `unit`, and the values converted into it, where they are
    /// compared and recorded: refused for a value of another dimension, and
    /// for a difference of levels held in another unit than dB, however
    /// spelled, which would read it as a level.
    fn made(&self, limit: Limit, unit: String) -> Result<Made, Refusal> {
        let mut values = Vec::with_capacity(self.values.len());
        for (key, value) in &self.values {
            let named = self.named(key);
            if !quantity::same_dimension(value.unit(), &unit).map_err(Refusal::unit)? {
                return Err(Refusal::Quantity(format!(
                    "{named}: a value in {} is held to a limit in {unit}, of another dimension",
                    value.unit()
                )));
            }
            // Of the limit's dimension, a level is `dB` alone, however
            // spelled, in which a difference of levels is held as itself.
            if value.is_difference_of_levels().map_err(Refusal::unit)?
                && !quantity::unspecified_ratio_level(&unit).map_err(Refusal::unit)?
            {
                let own = value.unit();
                return Err(Refusal::Quantity(format!(
                    "{named}: a difference of levels, in {own}, as a spread of them is, is held \
                     to a limit in {own}, not in {unit}, which would read it as a level"
                )));
            }
            let held = value
                .converted(&unit, Some(&limit))
                .map_err(|e| Refusal::of(&named, e))?;
            values.push((key.clone(), held));
        }
        // A relative margin is recorded where 0 in the limit's unit is no
        // quantity, which isn't so of a level or degC (decisions/specs.md,
        // "A margin is the signed distance from the value to the bound that
        // applies, ...").
        let relative = quantity::has_true_zero(&unit).map_err(Refusal::unit)?;
        Ok(Made {
            label: self.label.clone(),
            every: self.every,
            holds: self.holds,
            limit,
            unit,
            values,
            quantities: true,
            relative,
        })
    }
}

/// An expectation with its limit, its values in the limit's unit, waiting
/// to be recorded: all of a statement's limits are made, and their values
/// converted, before any is recorded (as spec.py's `Expectations` did).
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    label: String,
    every: bool,
    holds: EnumValue<Holds>,
    limit: Limit,
    unit: String,
    values: Vec<(String, Held)>,
    // Whether its values were quantities, which a table writes with the
    // prefix that the library chooses (`Measurement.quantity`).
    quantities: bool,
    // Whether it records a relative margin, or marks that it records none.
    relative: bool,
}

impl Made {
    /// A functional check labelled `label` of `values`, each 1 (true) or 0
    /// (false), of several (`worst`) or of one: numbers of no unit, held
    /// to at least 1, the one expectation that isn't of quantities, which
    /// records a relative margin always.
    pub fn functional(label: &str, every: bool, values: Vec<(String, f64)>) -> Made {
        Made {
            label: label.to_string(),
            every,
            holds: EnumValue::from(Holds::HOLDS_UNSPECIFIED),
            limit: limits::at_least(1.0),
            unit: String::new(),
            values: values
                .into_iter()
                .map(|(key, value)| (key, Held::Number(value)))
                .collect(),
            quantities: false,
            relative: true,
        }
    }

    /// The measurement that it records, but its test and condition: of the
    /// value nearest failing its limit, which a statistic is by its bound
    /// towards it (`limits::measure`), with its margins, and of several
    /// values (`worst`) which one it is, how many there are, and every
    /// member's key and value (and point estimate for statistics) in the
    /// keys' order. Refused where the limit holds a guideline but has no
    /// upper bound, where the statistic that it records has samples that
    /// don't spread (`spread`), where `worst` names a key twice, and of no
    /// values.
    pub fn record(&self) -> Result<Measurement, Error> {
        let limit = &self.limit;
        if self.holds.to_i32() != 0 && matches!(limit.kind, Some(Kind::AtLeast(_))) {
            return Err(Error(format!(
                "{}: a limit that holds {} bounds it from above (`at_most`, `between`, \
                 `within`), as a budget does",
                self.label,
                holds_name(self.holds)?
            )));
        }
        let figures: Vec<_> = self.values.iter().map(|(_, held)| held.figure()).collect();
        let found = limits::measure(&figures, limit)
            .ok_or_else(|| Error("no figures to measure".to_string()))?;
        let (key, chosen) = &self.values[found.index];
        let mut sampled = MessageField::none();
        if let Held::Statistic(statistic) = chosen {
            spread(statistic, limit, &named(&self.label, self.every, key))?;
            sampled = MessageField::some(Sampled {
                estimate: statistic.estimate,
                samples: statistic.samples,
                confidence: statistic.confidence,
                ..Default::default()
            });
        }
        let every = if self.every {
            let mut seen = HashSet::with_capacity(self.values.len());
            let mut members = Vec::with_capacity(self.values.len());
            for ((member_key, held), figure) in self.values.iter().zip(&figures) {
                if !seen.insert(member_key.as_str()) {
                    return Err(Error(format!(
                        "{}: duplicate key {member_key:?} in `worst`",
                        self.label
                    )));
                }
                let estimate = match held {
                    Held::Number(_) => None,
                    Held::Statistic(statistic) => Some(statistic.estimate),
                };
                members.push(EveryMember {
                    key: member_key.clone(),
                    value: figure.checked(limit),
                    estimate,
                    ..Default::default()
                });
            }
            debug_assert_eq!(members[found.index].key, *key);
            debug_assert_eq!(members[found.index].value.to_bits(), found.value.to_bits());
            debug_assert_eq!(
                members[found.index].estimate.map(f64::to_bits),
                sampled.as_option().map(|s| s.estimate.to_bits())
            );
            MessageField::some(Every {
                key: key.clone(),
                count: i32::try_from(self.values.len()).unwrap_or(i32::MAX),
                members,
                ..Default::default()
            })
        } else {
            MessageField::none()
        };
        let margins = found.margins;
        let mut measurement = Measurement {
            label: self.label.clone(),
            value: found.value,
            unit: self.unit.clone(),
            limit: MessageField::some(limit.clone()),
            passed: margins.passed(),
            margin: margins.margin,
            sampled,
            holds: self.holds,
            every,
            quantity: self.quantities,
            ..Default::default()
        };
        // A measurement that records no relative margin says so, as one
        // that is unset is +0, which proto3 doesn't write.
        if self.relative {
            measurement.relative_margin = margins.relative;
        } else {
            measurement.no_relative_margin = true;
        }
        Ok(measurement)
    }
}

/// `label`, and of several values (`worst`) the key of the one meant:
/// "dnl_3sigma[0]".
fn named(label: &str, every: bool, key: &str) -> String {
    if every {
        format!("{label}[{key}]")
    } else {
        label.to_string()
    }
}

/// The name of `holds`, as protobuf's Python names an enum's value, and
/// its words for one that the enum doesn't define.
fn holds_name(holds: EnumValue<Holds>) -> Result<&'static str, Error> {
    match holds {
        EnumValue::Known(known) => Ok(known.proto_name()),
        EnumValue::Unknown(number) => Err(Error(format!(
            "Enum Holds has no name defined for value {number}"
        ))),
    }
}

/// Refuses `value`, in `unit`, of the expectation `named`, where it can't
/// hold what `holds` says that it holds: a guideline on resistors' size is
/// held by a spread's bound alone (`Statistic.spread`), not by a mean, a
/// shifted statistic or a plain value, and one on a supply's wiring by a
/// value in V, a sanity check of its unit only; and either by a value that
/// isn't negative, which its limit's upper bound bounds: a spread scaled by
/// a negative number, as by a negative target (`Statistic.negated`), or a
/// drop stated from the load's side, would pass any such limit, however
/// large. A drop below zero by no more than the simulator's noise
/// (`DROP_NOISE`) is a drop of zero. The table trusts what a report
/// records.
fn holding(value: &Held, named: &str, unit: &str, holds: EnumValue<Holds>) -> Result<(), Error> {
    let statistic = match value {
        Held::Statistic(statistic) => Some(statistic),
        Held::Number(_) => None,
    };
    if holds == Holds::RESISTOR_SIZE && !statistic.is_some_and(|s| s.spread) {
        return Err(Error(format!(
            "{named}: only a spread of Monte Carlo samples, a standard deviation's bound \
             (`sigma`, scaled or its absolute value), may hold resistors' size \
             (holds=RESISTOR_SIZE), not a mean, a shifted statistic or a plain value, as it \
             says that the limit bounds the spread that the resistors' mismatch gives \
             (decisions/signoff.md, \"A guideline of the PDK's that only a limit of the \
             block's spec can hold ...\")"
        )));
    }
    if holds == Holds::SUPPLY_WIRING && unit != "V" {
        let unit = if unit.is_empty() { "no unit" } else { unit };
        return Err(Error(format!(
            "{named}: only a drop of a supply or ground, in V, may hold a supply's wiring \
             (holds=SUPPLY_WIRING), not a value in {unit}"
        )));
    }
    if holds == Holds::RESISTOR_SIZE && statistic.is_some_and(|s| s.negated) {
        return Err(Error(format!(
            "{named}: a spread that holds resistors' size (holds=RESISTOR_SIZE) isn't negated, \
             as its limit's upper bound bounds it, where one scaled by a negative number, as by \
             a negative target, would pass it however large: take its size, abs(...)"
        )));
    }
    let drop = match value {
        Held::Statistic(statistic) => statistic.estimate,
        Held::Number(value) => *value,
    };
    if holds == Holds::SUPPLY_WIRING && drop < -DROP_NOISE {
        return Err(Error(format!(
            "{named}: a drop that holds a supply's wiring (holds=SUPPLY_WIRING) isn't negative, \
             as its limit's upper bound bounds it, and this is {} V, below zero by more than \
             the simulator's noise, {} V: state it from the supply's side, its port above the \
             load's",
            python_format::format_g(drop),
            python_format::format_g(DROP_NOISE)
        )));
    }
    Ok(())
}

/// Refuses `statistic`, which the expectation `named` records against
/// `limit`, where its samples don't spread: they measure no mismatch, and
/// a check of them would pass measuring nothing (decisions/specs.md, "A
/// statistic of samples that don't spread is refused"), as its bounds lie
/// within `UNSPREAD` of the largest of their sizes and the limit's. A bound
/// or a limit that isn't finite is checked as any other, so that a sample
/// that isn't a number fails the check rather than reading as samples that
/// don't spread.
fn spread(statistic: &Statistic, limit: &Limit, named: &str) -> Result<(), Error> {
    let ends = match &limit.kind {
        Some(Kind::Between(range)) => vec![range.low, range.high],
        Some(Kind::AtLeast(bound) | Kind::AtMost(bound)) => vec![*bound],
        None => vec![],
    };
    let mut figures = vec![statistic.lower, statistic.upper];
    figures.extend(ends);
    if !figures.iter().all(|figure| figure.is_finite()) {
        return Ok(());
    }
    let size = figures
        .iter()
        .map(|figure| figure.abs())
        .fold(0.0, f64::max);
    if statistic.upper - statistic.lower > UNSPREAD * size {
        return Ok(());
    }
    Err(Error(format!(
        "{named}: its {} samples don't spread, so they measure no mismatch, and a check of them \
         would pass measuring nothing: the models vary none of the devices that it depends on, \
         or how it is computed fixes it, as a line through two codes does their errors. Give \
         those devices a mismatch, or leave the statistic out (decisions/specs.md, \"A \
         statistic of samples that don't spread is refused\")",
        statistic.samples
    )))
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
