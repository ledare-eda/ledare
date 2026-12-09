// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A value that an expectation holds to its limit, as a statement gives it:
//! a quantity, a quantity that an expression made a difference of levels
//! (spec_format's `levels`), or a statistic of Monte Carlo samples of
//! quantities (`Statistic`, expectations.proto); and that value converted
//! into its
//! limit's unit, where the limit compares it and the measurement records it
//! (decisions/specs.md, "A measurement's figures reach the core as
//! quantities, ..." and "A statistic is of quantities, ..."), as spec.py's
//! `_converted` converted it. Every conversion and every answer about a
//! unit is the crate `quantity`'s, whose errors these give as they are.

use expectations_rust_proto::ledare::Statistic;
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::Limit;
use quantity_rust_proto::ledare::Quantity;

use crate::limits::Figure;

/// A value as a statement gives it, unchecked: a quantity; a quantity that
/// is a difference of levels, as a spec's `to(a, "dBV") - to(b, "dBV")` is,
/// which a limit holds in its own unit alone (spec_format's `levels`); or a
/// statistic.
#[derive(Clone, PartialEq, Debug)]
pub enum Given {
    Quantity(Quantity),
    Difference(Quantity),
    Statistic(Statistic),
}

/// A value that an expectation holds: a quantity's value in its unit,
/// checked whole (`whole`), and whether it was given as a difference of
/// levels; or a statistic, in its own unit.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Quantity {
        value: f64,
        unit: String,
        difference: bool,
    },
    Statistic(Statistic),
}

/// A value as a limit holds it, in the limit's unit, or as a check of what
/// the limit holds reads it: a number, or a statistic.
#[derive(Clone, PartialEq, Debug)]
pub enum Held {
    Number(f64),
    Statistic(Statistic),
}

/// `quantity`'s value and unit, where it has both and the registry reads
/// the unit, as quantity.py's `value_in` of it in its own unit checks it:
/// else the crate `quantity`'s error, "a quantity without its value", its
/// unit's after it.
pub fn whole(quantity: &Quantity) -> Result<(f64, String), quantity::Error> {
    let unit = quantity.unit.clone().unwrap_or_default();
    quantity::value_in(quantity, &unit)?;
    Ok((quantity.value.unwrap_or_default(), unit))
}

impl Value {
    /// Its value checked whole: a quantity's value and unit, where it has
    /// both and the registry reads the unit; a statistic as it is.
    pub fn of(given: Given) -> Result<Value, quantity::Error> {
        Ok(match given {
            Given::Quantity(quantity) => {
                let (value, unit) = whole(&quantity)?;
                Value::Quantity {
                    value,
                    unit,
                    difference: false,
                }
            }
            Given::Difference(quantity) => {
                let (value, unit) = whole(&quantity)?;
                Value::Quantity {
                    value,
                    unit,
                    difference: true,
                }
            }
            Given::Statistic(statistic) => Value::Statistic(statistic),
        })
    }

    /// Its unit: the quantity's, or the statistic's.
    pub fn unit(&self) -> &str {
        match self {
            Value::Quantity { unit, .. } => unit,
            Value::Statistic(statistic) => &statistic.unit,
        }
    }

    /// It as it is, in its own unit: a quantity's value, or the statistic.
    pub fn held(&self) -> Held {
        match self {
            Value::Quantity { value, .. } => Held::Number(*value),
            Value::Statistic(statistic) => Held::Statistic(statistic.clone()),
        }
    }

    /// Whether it is a difference of levels, a quantity given as one or a
    /// statistic that is a difference, in a level's unit, as a spread in dB
    /// is, which a limit holds in its own unit alone, never converted as a
    /// level (spec.py's `Estimate.difference`). An error of a unit that the
    /// registry doesn't read.
    pub fn is_difference_of_levels(&self) -> Result<bool, quantity::Error> {
        match self {
            Value::Quantity {
                unit,
                difference: true,
                ..
            } => Ok(quantity::kind(unit)? == "level"),
            Value::Statistic(statistic) if !statistic.unit.is_empty() => {
                let kind = quantity::kind(&statistic.unit)?;
                Ok(statistic.difference && kind == "level")
            }
            _ => Ok(false),
        }
    }

    /// It in `unit`, held to `limit`: a quantity's value, or a statistic's
    /// estimate and the bounds that the limit checks (`limits::bound`), the
    /// lower for `at_least`, the upper for `at_most` and both for a range,
    /// each converted, which keeps their order, as every conversion
    /// increases with its value. A bound that it doesn't check is converted
    /// where it can be, and else, as a negative bound has no level, is
    /// unbounded on its side, -inf below or +inf above: the mean of 1 and
    /// 100 V/V is at most 363 V/V at 95 %, so at most 60 dB, though its
    /// lower bound, -262 V/V, has no level. With no `limit`, both bounds
    /// are converted. The estimate is converted first, then the lower bound
    /// and the upper, and the first that can't be gives its error.
    pub fn converted(&self, unit: &str, limit: Option<&Limit>) -> Result<Held, quantity::Error> {
        let statistic = match self {
            Value::Quantity {
                value, unit: from, ..
            } => {
                return quantity::convert(*value, from, unit).map(Held::Number);
            }
            Value::Statistic(statistic) => statistic,
        };
        let (lower_checked, upper_checked) = match limit.and_then(|limit| limit.kind.as_ref()) {
            Some(Kind::AtLeast(_)) => (true, false),
            Some(Kind::AtMost(_)) => (false, true),
            _ => (true, true),
        };
        let from = &statistic.unit;
        let bound = |figure: f64, checked: bool, unbounded: f64| match quantity::convert(
            figure, from, unit,
        ) {
            Err(_) if !checked => Ok(unbounded),
            converted => converted,
        };
        let estimate = quantity::convert(statistic.estimate, from, unit)?;
        let lower = bound(statistic.lower, lower_checked, f64::NEG_INFINITY)?;
        let upper = bound(statistic.upper, upper_checked, f64::INFINITY)?;
        Ok(Held::Statistic(Statistic {
            estimate,
            lower,
            upper,
            unit: unit.to_string(),
            ..statistic.clone()
        }))
    }
}

impl Held {
    /// What a limit checks of it: the number, or the statistic's bounds,
    /// of which it checks the one towards it.
    pub fn figure(&self) -> Figure {
        match self {
            Held::Number(value) => Figure::Value(*value),
            Held::Statistic(statistic) => Figure::Bounds {
                lower: statistic.lower,
                upper: statistic.upper,
            },
        }
    }
}

#[cfg(test)]
#[path = "values_tests.rs"]
mod tests;
