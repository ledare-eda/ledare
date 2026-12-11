// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A statistic of Monte Carlo samples, and its arithmetic by kind
//! (decisions/specs.md, "A statistic is of quantities, of their values in one
//! unit, ..."): its estimate and its one-sided bounds, scaled by a number,
//! shifted by a quantity or a number, divided by either, stated in a unit, and
//! its absolute value, each as spec.py's `Estimate` computed it, in its order
//! and its words. What each means depends on its unit's kind
//! (`quantity::kind`), linear or an absolute temperature, never on a
//! spelling; no statistic is in dB, a level or a compound unit with a
//! logarithmic part (`bounds::statistic_unit`), and an estimate in one takes
//! no arithmetic. A geometric statistic, of the samples' logarithms
//! (`Statistic.geometric`), is in dB and a level too, and has an arithmetic
//! of its own, a list that the checker holds alike (spec_format's
//! `estimates`): a geometric sigma's power by a positive number, its bounds
//! raised alike (`raised`), and nothing else, each other operation refused
//! in words that end with that list (`bounds::geometric_refusal`).
//! spec.py's `Estimate`, a frozen dataclass of the same fields but
//! `geometric`, as Python computes no geometric statistic, makes one of its
//! fields for each operation and takes the result's fields back
//! (layout_library.md, "A value type's data may be in both languages,
//! ...", its logic here alone), and the statistics make them (`statistics`).

use std::fmt;

use bounds::{GeometricStep, geometric_refusal};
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
    /// What kind of value it is, its unit's kind (`quantity::kind`),
    /// "absolute" (degC) or "linear", a spread in V or K among the last, as
    /// a difference in a linear unit is a value of it; "" of a number, an
    /// estimate divided by a quantity. Refused of an estimate in dB, a level
    /// or a compound unit with a logarithmic part, which no statistic is
    /// (`bounds::statistic_unit`), so that one made by hand takes no
    /// arithmetic.
    pub fn kind(&self) -> Result<&'static str, Refusal> {
        if self.0.unit.is_empty() {
            return Ok("");
        }
        let kind = quantity::kind(&self.0.unit)?;
        if matches!(kind, "level" | "slope") {
            return Err(Refusal::Value(format!(
                "an estimate in {}, which composes by ratio or takes no arithmetic, is no \
                 statistic's: no statistic is in dB, a level or a compound unit with a \
                 logarithmic part",
                self.0.unit
            )));
        }
        Ok(kind)
    }

    /// Refused where it is a geometric statistic, whose arithmetic is its
    /// own list, which takes `step` of neither kind: a geometric sigma's
    /// power by a positive number alone (`raised`).
    fn arithmetic(&self, step: GeometricStep) -> Result<(), Refusal> {
        if self.0.geometric {
            return Err(Refusal::Value(geometric_refusal(step, self.0.spread)));
        }
        Ok(())
    }

    /// Refused where it is an absolute temperature, not a difference, which
    /// `what`, a scale or an absolute value, means nothing of: 2 times 25
    /// degC isn't 50 degC.
    fn takes(&self, what: &str) -> Result<(), Refusal> {
        if self.kind()? == "absolute" {
            let unit = &self.0.unit;
            return Err(Refusal::Value(format!(
                "an estimate in {unit}, an absolute temperature, takes no {what}: take it of a \
                 difference, the estimate less a quantity in {unit}"
            )));
        }
        Ok(())
    }

    /// It with `estimate`, and its bounds the less and the greater of `low`
    /// and `high`, as Python's `min` and `max` pick them; both no number
    /// where either is none, which Python's would drop for the other, as of
    /// a bound of +inf scaled by 0, so that a bound that isn't a number never
    /// passes a limit as the other's figure (decisions/specs.md, "A
    /// statistic of samples that don't spread is refused").
    fn mapped(&self, low: f64, high: f64, estimate: f64) -> Estimate {
        let (lower, upper) = if low.is_nan() || high.is_nan() {
            (f64::NAN, f64::NAN)
        } else {
            (python_min(low, high), python_max(low, high))
        };
        Estimate(Statistic {
            estimate,
            lower,
            upper,
            ..self.0.clone()
        })
    }

    /// Scaled by `factor`, its bounds with it, keeping its unit; refused of
    /// a level or an absolute temperature. A spread scaled by a negative
    /// number is negated, and negated again undone.
    pub fn scaled(&self, factor: f64) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Scale)?;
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
    /// of another (in the estimate's unit over the quantity's); an absolute
    /// temperature divides by nothing, nor anything by a level or a value in
    /// dB. A divisor of zero is refused as Python's `1 / 0.0` is. (A divisor
    /// that is a number, spec.py divides by as Python does, and scales by its
    /// reciprocal.)
    pub fn divided(&self, divisor: &Quantity) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Product)?;
        let unit = &self.0.unit;
        let divisor_unit = unit_of(divisor);
        if unit.is_empty() {
            return Err(Refusal::Type(format!(
                "an estimate of a number divides by a number: one whose unit isn't known can't \
                 be converted to a quantity's unit, so state its unit first, .stated(...), then \
                 divide by a quantity in {divisor_unit}"
            )));
        }
        let by = if self.kind()? != "linear" || quantity::kind(divisor_unit)? != "linear" {
            return Err(Refusal::Value(format!(
                "an estimate in {unit} has no ratio to a quantity in {divisor_unit}: only a \
                 linear value divides by a linear one"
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
    /// degC is refused, as its unit is K. Refused for an estimate that has a
    /// unit, which a unit stated by hand would replace, and for a unit in dB,
    /// a level or a compound unit with a logarithmic part, as an estimate of
    /// a number is linear, which none of them states.
    pub fn stated(&self, unit: &str) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::State)?;
        if !self.0.unit.is_empty() {
            return Err(Refusal::Value(format!(
                "an estimate in {} has its unit, which {} would replace: a unit is stated of an \
                 estimate of a number",
                self.0.unit,
                ledare_literals::quoted(unit)
            )));
        }
        quantity::check_unit(unit)?;
        bounds::stated_unit(unit).map_err(|why| Refusal::Value(why.to_string()))?;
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

    /// Whether `offset` is a difference of its unit: in a unit of the
    /// unit of its differences' kind and dimension (`difference_unit`), K or
    /// mK of degC, mV of V; never an absolute temperature nor a level.
    fn of_differences(&self, offset: &Quantity) -> Result<bool, Refusal> {
        let difference = quantity::difference_unit(&self.0.unit)?;
        let unit = unit_of(offset);
        Ok(quantity::kind(unit)? == quantity::kind(&difference)?
            && quantity::same_dimension(unit, &difference)?)
    }

    /// Shifted by `offset` times `sign`: by a difference of its unit,
    /// keeping its unit; or, of an absolute temperature, less a value of its
    /// unit, a difference, in the unit of its differences, as
    /// `mean(temperatures) - target` is. Anything else has no meaning, as a
    /// spread in V plus a gain in V/V, or a temperature plus a temperature,
    /// and is refused.
    fn shift(&self, offset: &Quantity, sign: f64) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Shift)?;
        let unit = &self.0.unit;
        if unit.is_empty() {
            return Err(Refusal::Type(
                "an estimate of a number shifts by a number, not by a quantity: the spec states \
                 its unit first (`stated`)"
                    .to_string(),
            ));
        }
        let kind = self.kind()?;
        let difference = quantity::difference_unit(unit)?;
        let offset_unit = unit_of(offset);
        if sign < 0.0 && kind == "absolute" && quantity::same_dimension(offset_unit, unit)? {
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
        let or_less = if kind == "absolute" {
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
        self.arithmetic(GeometricStep::Shift)?;
        if !self.0.unit.is_empty() {
            return Err(Refusal::Type(format!(
                "an estimate in {} shifts by a quantity, not by a number",
                self.0.unit
            )));
        }
        Ok(self.moved(offset, String::new(), false))
    }

    /// |x|: an interval about 0 gives 0 to the larger of its ends' sizes
    /// (its upper bound holds at the confidence, as each side's does); bounds
    /// of which one isn't a number are both none; no longer negated; refused
    /// of a level or an absolute temperature.
    pub fn absolute(&self) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Absolute)?;
        self.takes("absolute value")?;
        let s = &self.0;
        let mut absolute = if s.lower.is_nan() || s.upper.is_nan() {
            // A bound that isn't a number stays none, both of them, rather
            // than a lower bound of 0 that `at_least` of 0 would pass.
            Estimate(Statistic {
                estimate: s.estimate.abs(),
                lower: f64::NAN,
                upper: f64::NAN,
                ..s.clone()
            })
        } else if s.lower >= 0.0 {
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

    /// Negated, as times -1 (`scaled`); refused of a geometric statistic,
    /// in its words.
    pub fn negated(&self) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Negate)?;
        self.scaled(-1.0)
    }

    /// A geometric sigma to the power `power`, a positive finite number,
    /// its bounds raised alike, `geometric_sigma(x) ** 3` three sigma: a
    /// factor of linear samples, in `1`, raised in its logarithms
    /// (`Statistic.log_estimate`, ...); one in dB, of samples in dB or of
    /// levels, times `power`, which is its power as a ratio. Whether its
    /// samples spread was decided when it was computed, and a power keeps
    /// it (`Statistic.unspread`). Refused
    /// of any other estimate: a geometric mean, which takes no arithmetic,
    /// and an arithmetic statistic, whose list holds no power.
    pub fn raised(&self, power: f64) -> Result<Estimate, Refusal> {
        let s = &self.0;
        if !s.geometric {
            return Err(Refusal::Value(format!(
                "an estimate in {} takes no power: {}",
                if s.unit.is_empty() {
                    "no unit"
                } else {
                    &s.unit
                },
                NOTHING_ELSE
            )));
        }
        if !s.spread {
            return Err(Refusal::Value(geometric_refusal(
                GeometricStep::Power,
                false,
            )));
        }
        if !(power.is_finite() && power > 0.0) {
            return Err(Refusal::Value(geometric_refusal(
                GeometricStep::NotPositive,
                true,
            )));
        }
        if quantity::kind(&s.unit) == Ok("level") {
            let raise = |figure: f64| figure * power;
            return Ok(self.mapped(raise(s.lower), raise(s.upper), raise(s.estimate)));
        }
        // A factor of linear samples is raised in its logarithms, which it
        // keeps, and then exponentiated, so that one past the doubles' range
        // to a small power is one within it; of one made without them, the
        // logarithms of its figures.
        let kept = s.log_estimate != 0.0 || s.log_lower != 0.0 || s.log_upper != 0.0;
        let (log_estimate, log_lower, log_upper) = if kept {
            (s.log_estimate, s.log_lower, s.log_upper)
        } else {
            (s.estimate.ln(), s.lower.ln(), s.upper.ln())
        };
        let mut raised = self.mapped(
            (log_lower * power).exp(),
            (log_upper * power).exp(),
            (log_estimate * power).exp(),
        );
        raised.0.log_estimate = log_estimate * power;
        raised.0.log_lower = log_lower * power;
        raised.0.log_upper = log_upper * power;
        Ok(raised)
    }
}

/// What an arithmetic estimate's arithmetic takes, as the checker says it
/// (spec_format's `estimates::NOTHING_ELSE`).
const NOTHING_ELSE: &str = "an estimate scales by a number, divides by a number or a quantity, shifts by either, takes its absolute value, and of a number states its unit, to(..., \"<unit>\"): nothing else of it means anything";

#[cfg(test)]
#[path = "estimates_tests.rs"]
mod tests;
