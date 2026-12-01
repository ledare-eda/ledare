// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A statistic of Monte Carlo samples, and its arithmetic by kind
//! (decisions/specs.md, "A statistic is of quantities, of their values in one
//! unit, ..."): its estimate and its one-sided bounds, scaled by a number,
//! shifted by a quantity or a number, divided by either, stated in a unit, and
//! its absolute value, each as spec.py's `Estimate` computed it, in its order
//! and its words. What each means depends on the estimate's kind, a
//! difference of levels or its unit's (`quantity::kind`), never on a
//! spelling. spec.py's `Estimate`, a frozen dataclass of the same fields,
//! makes one of its fields for each operation and takes the result's fields
//! back (layout_library.md, "A value type's data may be in both languages,
//! ...", its logic here alone), and the statistics make them (`statistics`).

use std::fmt;

use expectations_rust_proto::ledare::Statistic;
use quantity_rust_proto::ledare::Quantity;

use crate::order::python_min;

/// Why an estimate's arithmetic, or a statistic of samples, is refused, as
/// spec.py raised it: an operand of the wrong kind, as a number added to an
/// estimate in V, a TypeError; arithmetic that means nothing of the
/// estimate's kind, or too few or too many samples, a ValueError; a unit
/// that the registry doesn't read or a value that doesn't convert, the
/// crate `quantity`'s words, which Python raises as its `QuantityError`; and
/// a division by zero, Python's `ZeroDivisionError` of a float.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    Type(String),
    Value(String),
    Quantity(String),
    ZeroDivision,
}

impl From<quantity::Error> for Refusal {
    fn from(error: quantity::Error) -> Refusal {
        Refusal::Quantity(error.to_string())
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Type(words) | Refusal::Value(words) | Refusal::Quantity(words) => {
                f.write_str(words)
            }
            Refusal::ZeroDivision => f.write_str("float division by zero"),
        }
    }
}

impl std::error::Error for Refusal {}

/// Python's `max(a, b)` of two floats: `b` where it is greater than `a`,
/// else `a`, so that of a NaN and a number it is the first, and of 0 and -0
/// the first.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// The unit of a quantity, as Python reads an unset one: "".
fn unit_of(quantity: &Quantity) -> &str {
    quantity.unit.as_deref().unwrap_or("")
}

/// A statistic of a population that its samples estimate, as
/// expectations.proto's `Statistic` holds it: its point estimate and its
/// bounds, in its unit, of no unit, "", where it was divided by a quantity
/// and its unit isn't yet stated; whether it is a spread, a standard
/// deviation scaled or its absolute value, and one negated an odd number of
/// times; and whether it is a difference of values in its unit.
#[derive(Clone, PartialEq, Debug)]
pub struct Estimate(pub Statistic);

impl Estimate {
    /// What kind of value it is: "difference" of a difference of levels, as
    /// a spread in dB is; else its unit's kind (`quantity::kind`), "level",
    /// "absolute" (degC), "slope" or "linear", a spread in V or K among the
    /// last, as a difference in a linear unit is a value of it; "" of a
    /// number, an estimate divided by a quantity.
    pub fn kind(&self) -> Result<&'static str, Refusal> {
        if self.0.unit.is_empty() {
            return Ok("");
        }
        let kind = quantity::kind(&self.0.unit)?;
        Ok(if self.0.difference && kind == "level" {
            "difference"
        } else {
            kind
        })
    }

    /// Refused where it is a level or an absolute temperature, not a
    /// difference, which `what`, a scale or an absolute value, means nothing
    /// of: 2 times 40 dB isn't 80 dB, nor 2 times 25 degC 50 degC.
    fn takes(&self, what: &str) -> Result<(), Refusal> {
        let kind = self.kind()?;
        if kind == "level" || kind == "absolute" {
            let unit = &self.0.unit;
            let what_it_is = if kind == "level" {
                "a level"
            } else {
                "an absolute temperature"
            };
            return Err(Refusal::Value(format!(
                "an estimate in {unit}, {what_it_is}, takes no {what}: take it of a difference, \
                 the estimate less a quantity in {unit}"
            )));
        }
        Ok(())
    }

    /// It with `estimate`, and its bounds the less and the greater of `low`
    /// and `high`, as Python's `min` and `max` pick them.
    fn mapped(&self, low: f64, high: f64, estimate: f64) -> Estimate {
        Estimate(Statistic {
            estimate,
            lower: python_min(low, high),
            upper: python_max(low, high),
            ..self.0.clone()
        })
    }

    /// Scaled by `factor`, its bounds with it, keeping its unit; refused of
    /// a level or an absolute temperature. A spread scaled by a negative
    /// number is negated, and negated again undone.
    pub fn scaled(&self, factor: f64) -> Result<Estimate, Refusal> {
        self.takes("scale")?;
        let s = &self.0;
        let mut scaled = self.mapped(s.lower * factor, s.upper * factor, s.estimate * factor);
        scaled.0.negated = s.spread && s.negated != (factor < 0.0);
        Ok(scaled)
    }

    /// Divided by `divisor`, a quantity, as by a target: an estimate of a
    /// number, of no unit, which the spec states (`stated`). Defined where
    /// it means something: an estimate in a linear unit by a linear
    /// quantity, of its dimension (their ratio, the quantity in its unit) or
    /// of another (in the estimate's unit over the quantity's), and a
    /// difference of levels by a difference in dB, their ratio; a level, a
    /// slope or an absolute temperature divides by nothing, nor anything by
    /// a level, as a spread in dB by 10 dBm. A divisor of zero is refused as
    /// Python's `1 / 0.0` is. (A divisor that is a number, spec.py divides
    /// by as Python does, and scales by its reciprocal.)
    pub fn divided(&self, divisor: &Quantity) -> Result<Estimate, Refusal> {
        let unit = &self.0.unit;
        let divisor_unit = unit_of(divisor);
        if unit.is_empty() {
            return Err(Refusal::Type(format!(
                "an estimate of a number divides by a number: one whose unit isn't known can't \
                 be converted to a quantity's unit, so state its unit first, .stated(...), then \
                 divide by a quantity in {divisor_unit}"
            )));
        }
        let by = if self.kind()? == "difference" {
            if !self.of_differences(divisor)? {
                return Err(Refusal::Value(format!(
                    "an estimate that is a difference, in {unit}, divides by a difference of its \
                     unit, not by a value in {divisor_unit}"
                )));
            }
            quantity::value_in(divisor, unit)?
        } else if self.kind()? != "linear" || quantity::kind(divisor_unit)? != "linear" {
            return Err(Refusal::Value(format!(
                "an estimate in {unit} has no ratio to a quantity in {divisor_unit}: only a \
                 linear value divides by a linear one, and a difference by a difference of its \
                 unit"
            )));
        } else if quantity::same_dimension(divisor_unit, unit)? {
            quantity::value_in(divisor, unit)?
        } else {
            quantity::value_in(divisor, divisor_unit)?
        };
        if by == 0.0 {
            return Err(Refusal::ZeroDivision);
        }
        let mut divided = self.scaled(1.0 / by)?;
        divided.0.unit = String::new();
        divided.0.difference = false;
        Ok(divided)
    }

    /// It, an estimate of a number, in `unit`, which the spec states where
    /// it computes it, as it makes a computed limit a quantity by hand: a
    /// spread, so divided, is a difference, stated in the unit of its
    /// differences and recorded as one (`difference`), so that one stated in
    /// degC or dBm is refused, as its unit is K or dB. Refused for an
    /// estimate that has a unit, which a unit stated by hand would replace.
    pub fn stated(&self, unit: &str) -> Result<Estimate, Refusal> {
        if !self.0.unit.is_empty() {
            return Err(Refusal::Value(format!(
                "an estimate in {} has its unit, which {} would replace: a unit is stated of an \
                 estimate of a number",
                self.0.unit,
                ledare_literals::quoted(unit)
            )));
        }
        quantity::check_unit(unit)?;
        let mut stated = self.0.clone();
        stated.unit = unit.to_string();
        if !self.0.spread {
            return Ok(Estimate(stated));
        }
        let difference = quantity::difference_unit(unit)?;
        if difference != unit {
            return Err(Refusal::Value(format!(
                "a spread is a difference, whose unit is {difference}, not {unit}: state it in \
                 {difference}"
            )));
        }
        stated.difference = true;
        Ok(Estimate(stated))
    }

    /// Shifted by `offset`, its bounds with it, in `unit`, a difference
    /// where `difference` says: a shift makes it no spread.
    fn moved(&self, offset: f64, unit: String, difference: bool) -> Estimate {
        let s = &self.0;
        let mut moved = self.mapped(s.lower + offset, s.upper + offset, s.estimate + offset);
        moved.0.spread = false;
        moved.0.negated = false;
        moved.0.unit = unit;
        moved.0.difference = difference;
        moved
    }

    /// Whether `offset` is a difference of its unit: in the unit of its
    /// differences (`difference_unit`), dB of a level, or of that unit's
    /// kind and dimension otherwise, K or mK of degC, mV of V; never an
    /// absolute temperature nor a level of another reference.
    fn of_differences(&self, offset: &Quantity) -> Result<bool, Refusal> {
        let difference = quantity::difference_unit(&self.0.unit)?;
        let unit = unit_of(offset);
        if quantity::kind(&difference)? == "level" {
            return Ok(unit == difference);
        }
        Ok(quantity::kind(unit)? == quantity::kind(&difference)?
            && quantity::same_dimension(unit, &difference)?)
    }

    /// Shifted by `offset` times `sign`: by a difference of its unit,
    /// keeping its unit; or, of a level or an absolute temperature, less a
    /// value of its unit, a difference, in the unit of its differences, as
    /// `mean(levels) - 40 dB` and `mean(temperatures) - target` are. A
    /// difference shifts by a difference alone. Anything else has no
    /// meaning, as a spread in dB plus a gain in V/V, or a temperature plus
    /// a temperature, and is refused.
    fn shift(&self, offset: &Quantity, sign: f64) -> Result<Estimate, Refusal> {
        let unit = &self.0.unit;
        if unit.is_empty() {
            return Err(Refusal::Type(
                "an estimate of a number shifts by a number, not by a quantity: the spec states \
                 its unit first (`stated`)"
                    .to_string(),
            ));
        }
        let difference = quantity::difference_unit(unit)?;
        let offset_unit = unit_of(offset);
        if sign < 0.0
            && matches!(self.kind()?, "level" | "absolute")
            && quantity::same_dimension(offset_unit, unit)?
        {
            let by = quantity::value_in(offset, unit)?;
            return Ok(self.moved(-by, difference, true));
        }
        if self.of_differences(offset)? {
            let by = quantity::value_in(offset, &difference)?;
            return Ok(self.moved(sign * by, unit.clone(), self.0.difference));
        }
        let a_difference = if self.0.difference {
            ", a difference,"
        } else {
            ""
        };
        let or_less = if matches!(self.kind()?, "level" | "absolute") {
            format!(", or less a value in {unit}")
        } else {
            String::new()
        };
        let by_or_less = if sign > 0.0 { "by" } else { "less" };
        Err(Refusal::Value(format!(
            "an estimate in {unit}{a_difference} shifts by a difference of its unit, in \
             {difference}{or_less}, not {by_or_less} a value in {offset_unit}"
        )))
    }

    /// Plus `offset`, a quantity (`shift`).
    pub fn plus(&self, offset: &Quantity) -> Result<Estimate, Refusal> {
        self.shift(offset, 1.0)
    }

    /// Less `offset`, a quantity (`shift`).
    pub fn minus(&self, offset: &Quantity) -> Result<Estimate, Refusal> {
        self.shift(offset, -1.0)
    }

    /// Plus `offset`, a number: of an estimate of a number alone, which
    /// stays one and is no longer a spread; one in a unit shifts by a
    /// quantity.
    pub fn plus_number(&self, offset: f64) -> Result<Estimate, Refusal> {
        if !self.0.unit.is_empty() {
            return Err(Refusal::Type(format!(
                "an estimate in {} shifts by a quantity, not by a number",
                self.0.unit
            )));
        }
        Ok(self.moved(offset, String::new(), false))
    }

    /// |x|: an interval about 0 gives 0 to the larger of its ends' sizes
    /// (its upper bound holds at the confidence, as each side's does); no
    /// longer negated; refused of a level or an absolute temperature.
    pub fn absolute(&self) -> Result<Estimate, Refusal> {
        self.takes("absolute value")?;
        let s = &self.0;
        let mut absolute = if s.lower >= 0.0 {
            self.clone()
        } else if s.upper <= 0.0 {
            self.scaled(-1.0)?
        } else {
            Estimate(Statistic {
                estimate: s.estimate.abs(),
                lower: 0.0,
                upper: python_max(-s.lower, s.upper),
                ..s.clone()
            })
        };
        absolute.0.negated = false;
        Ok(absolute)
    }
}

#[cfg(test)]
#[path = "estimates_tests.rs"]
mod tests;
