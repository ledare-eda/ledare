// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A statistic of Monte Carlo samples, and its arithmetic by kind
//! (decisions/specs.md, "A statistic is of quantities, of their values in one
//! unit, ..." and "An expression of a Monte Carlo statistic is the
//! estimate's arithmetic, ..."): its estimate and its one-sided bounds,
//! scaled and divided by a number, multiplied and divided by a quantity in
//! the product and the quotient of their units, converted into a unit of its
//! dimension, shifted by a quantity, or by a number where it is of no
//! dimension, and its absolute value, each as spec.py's `Estimate` computed
//! it, in its order and its words. What each step gives of a statistic's
//! kind, its unit and its flags, and what it refuses and in which words, is
//! the one definition that the checker calls too (`bounds::arithmetic`,
//! decisions/specs.md, "A statistic's arithmetic is defined once, ..."):
//! each method here takes that decision from it, of its operand's value
//! too (`arithmetic::signed`), and computes the figures, which no statistic
//! that isn't finite is made of (`not_finite`). A geometric statistic, of
//! the samples' logarithms (`Statistic.geometric`), is in dB and a level
//! too, and takes its own list there, a geometric sigma's power by a
//! positive number, its bounds raised alike (`raised`). spec.py's
//! `Estimate`, a frozen dataclass of the same fields but `geometric`, as
//! Python computes no geometric statistic, makes one of its fields for each
//! operation and takes the result's fields back (layout_library.md, "A
//! value type's data may be in both languages, ...", its logic here alone),
//! and the statistics make them (`statistics`).

use std::fmt;

use bounds::arithmetic::{self, Axis, Fault, Gives, Operand, Step, Typed, Undefined, With};
use buffa::EnumValue;
use expectations_rust_proto::ledare::Statistic;
use measurement_rust_proto::ledare::{DecibelRatio, SampleAxis};
use quantity::evaluator::{Decibels, Ratio};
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

/// The shared definition's refusal, of the kind that Python raises it as.
impl From<Undefined> for Refusal {
    fn from(undefined: Undefined) -> Refusal {
        match undefined {
            Undefined::Type(words) => Refusal::Type(words),
            Undefined::Value(words) => Refusal::Value(words),
            Undefined::Quantity(words) => Refusal::Quantity(words),
            Undefined::ZeroDivision => Refusal::ZeroDivision,
        }
    }
}

/// The shared definition's refusal, wherever it stands.
impl From<Fault> for Refusal {
    fn from(fault: Fault) -> Refusal {
        fault.undefined().into()
    }
}

/// What a statistic is to its arithmetic, by its flags: a geometric
/// statistic, a spread (`geometric_sigma`) or a mean, or an arithmetic one,
/// a spread or not.
pub fn operand_of(statistic: &Statistic) -> Operand {
    match (statistic.geometric, statistic.spread) {
        (true, true) => Operand::GeometricSpread,
        (true, false) => Operand::GeometricMean,
        (false, true) => Operand::Spread,
        (false, false) => Operand::Estimate,
    }
}

/// Where a statistic's figures stand on its samples' axis, as it, or a
/// measurement of it, records it (`Statistic.axis`, `Sampled.axis`); off it
/// of one that records none, as one that spec.py made, or none that this
/// crate knows.
pub fn axis_of(recorded: &EnumValue<SampleAxis>) -> Axis {
    match recorded.as_known() {
        Some(SampleAxis::POINT) => Axis::Point,
        Some(SampleAxis::MIRRORED) => Axis::Mirrored,
        Some(SampleAxis::DISTANCE) => Axis::Distance,
        Some(SampleAxis::FACTOR) => Axis::Factor,
        Some(SampleAxis::OFF_AXIS | SampleAxis::SAMPLE_AXIS_UNSPECIFIED) | None => Axis::Off,
    }
}

/// `axis` as a statistic and a measurement record it.
pub fn recorded_axis(axis: Axis) -> EnumValue<SampleAxis> {
    EnumValue::from(match axis {
        Axis::Off => SampleAxis::OFF_AXIS,
        Axis::Point => SampleAxis::POINT,
        Axis::Mirrored => SampleAxis::MIRRORED,
        Axis::Distance => SampleAxis::DISTANCE,
        Axis::Factor => SampleAxis::FACTOR,
    })
}

/// The ratio that a value in dB is of, as a statistic or a measurement
/// records it (`Statistic.decibels`, `Measurement.decibels`): of words that
/// disagree a conflict; unsaid of one that records none, or none that this
/// crate knows.
pub fn ratio_of(recorded: &EnumValue<DecibelRatio>) -> Ratio {
    match recorded.as_known() {
        Some(DecibelRatio::AMPLITUDE_RATIO) => Ratio::Of(Decibels::Amplitude),
        Some(DecibelRatio::POWER_RATIO) => Ratio::Of(Decibels::Power),
        Some(DecibelRatio::CONFLICTING_RATIOS) => Ratio::Conflict,
        Some(DecibelRatio::DECIBEL_RATIO_UNSPECIFIED) | None => Ratio::Unsaid,
    }
}

/// `ratio` as a statistic and a measurement record it.
pub fn recorded_ratio(ratio: Ratio) -> EnumValue<DecibelRatio> {
    EnumValue::from(match ratio {
        Ratio::Of(Decibels::Amplitude) => DecibelRatio::AMPLITUDE_RATIO,
        Ratio::Of(Decibels::Power) => DecibelRatio::POWER_RATIO,
        Ratio::Conflict => DecibelRatio::CONFLICTING_RATIOS,
        Ratio::Unsaid => DecibelRatio::DECIBEL_RATIO_UNSPECIFIED,
    })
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
/// bounds, in its unit; whether it is a spread, a standard deviation scaled,
/// multiplied, divided or converted or its absolute value, which is never
/// negative; and whether it is a difference of values in its unit.
#[derive(Clone, Debug)]
pub struct Estimate(pub Statistic);

/// Two estimates are equal where their statistics are, whatever ratio each
/// says that it is of (`Statistic.decibels`), as two values are
/// (`quantity::evaluator::Value`): a ratio is said of a figure, never part of
/// what it is (decisions/specs.md, "A value in dB carries the ratio that its
/// word says it is of, ...").
impl PartialEq for Estimate {
    fn eq(&self, other: &Estimate) -> bool {
        let unsaid = |estimate: &Estimate| Statistic {
            decibels: EnumValue::default(),
            ..estimate.0.clone()
        };
        unsaid(self) == unsaid(other)
    }
}

impl Estimate {
    /// What it is to its arithmetic, by its flags (`operand_of`).
    pub fn operand(&self) -> Operand {
        operand_of(&self.0)
    }

    /// Where its figures stand on its samples' axis (`axis_of`).
    pub fn axis(&self) -> Axis {
        axis_of(&self.0.axis)
    }

    /// Of a statistic in dB or a level, the ratio that it is of (`ratio_of`).
    pub fn ratio(&self) -> Ratio {
        ratio_of(&self.0.decibels)
    }

    /// It as its arithmetic reads it: its kind, unit, difference, place on
    /// its samples' axis and, in dB, ratio.
    fn typed(&self) -> Typed {
        Typed {
            operand: self.operand(),
            unit: self.0.unit.clone(),
            difference: self.0.difference,
            axis: self.axis(),
            ratio: self.ratio(),
        }
    }

    /// Where `gives` puts its figures on its samples' axis, as it records
    /// it: of a statistic that records none, as spec.py's make none, none
    /// still, so that no step makes an unrecorded axis look recorded.
    fn carried(&self, gives: &Gives) -> EnumValue<SampleAxis> {
        match self.0.axis.as_known() {
            Some(SampleAxis::SAMPLE_AXIS_UNSPECIFIED) | None => self.0.axis,
            Some(_) => recorded_axis(gives.typed.axis),
        }
    }

    /// It as `gives` says, its figures its own: as `abs(...)` leaves one
    /// that is never negative and `to(...)` one in its own unit.
    fn kept(&self, gives: &Gives) -> Estimate {
        Estimate(Statistic {
            axis: self.carried(gives),
            ..self.0.clone()
        })
    }

    /// What kind of value it is, its unit's kind (`arithmetic::kind`),
    /// "absolute" (degC) or "linear"; refused of an estimate in dB, a level
    /// or a compound unit with a logarithmic part, and of one of no unit.
    pub fn kind(&self) -> Result<&'static str, Refusal> {
        Ok(arithmetic::kind(&self.0.unit)?)
    }

    /// What `step` with `with` gives of it, of its operand's value `value`
    /// where it reads one, a quantity's in its own unit, or why it means
    /// nothing of it, as the one definition says, in its order
    /// (`arithmetic::take`).
    fn take(&self, step: Step, with: With<'_>, value: Option<f64>) -> Result<Gives, Refusal> {
        Ok(arithmetic::take(step, &self.typed(), with, value)?)
    }

    /// The statistic that `gives` says, of the figures `low`, `high` and
    /// `estimate`, its bounds the less and the greater of `low` and `high`,
    /// as Python's `min` and `max` pick them, as `what` gives it; refused
    /// where any of the three isn't finite, before they are ordered, as
    /// `min` and `max` would drop a NaN (`not_finite`).
    fn made(
        &self,
        gives: &Gives,
        [low, high, estimate]: [f64; 3],
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        let typed = &gives.typed;
        if ![low, high, estimate]
            .iter()
            .all(|figure| figure.is_finite())
        {
            return Err(Refusal::Value(not_finite(
                &what(),
                estimate,
                &typed.unit,
                low,
                high,
            )));
        }
        Ok(Estimate(Statistic {
            estimate,
            lower: python_min(low, high),
            upper: python_max(low, high),
            unit: typed.unit.clone(),
            spread: typed.operand.spread(),
            geometric: typed.operand.geometric(),
            difference: typed.difference,
            axis: self.carried(gives),
            decibels: recorded_ratio(typed.ratio),
            ..self.0.clone()
        }))
    }

    /// Refused where its own estimate or a bound isn't finite, as `what`
    /// takes it (`not_finite`).
    fn finite(&self, what: impl FnOnce() -> String) -> Result<(), Refusal> {
        let s = &self.0;
        if [s.estimate, s.lower, s.upper]
            .iter()
            .all(|figure| figure.is_finite())
        {
            return Ok(());
        }
        Err(Refusal::Value(not_finite(
            &what(),
            s.estimate,
            &s.unit,
            s.lower,
            s.upper,
        )))
    }

    /// Its figures times `factor`, its bounds with it, of any sign, as
    /// `gives` says, as `what` gives it (`made`).
    fn times(
        &self,
        factor: f64,
        gives: &Gives,
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        let s = &self.0;
        self.made(
            gives,
            [s.lower * factor, s.upper * factor, s.estimate * factor],
            what,
        )
    }

    /// Its figures shifted by `offset`, its bounds with it, as `gives`
    /// says, as `what` gives it (`made`).
    fn moved(
        &self,
        offset: f64,
        gives: &Gives,
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        let s = &self.0;
        self.made(
            gives,
            [s.lower + offset, s.upper + offset, s.estimate + offset],
            what,
        )
    }

    /// Scaled by `factor`, a number, its bounds with it, keeping its unit;
    /// refused of an absolute temperature, of a spread by a negative
    /// number, and where it isn't finite (`made`).
    pub fn scaled(&self, factor: f64) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Scale, With::Number, Some(factor))?;
        self.times(factor, &gives, || {
            format!("a statistic times {}", python_format::format_g(factor))
        })
    }

    /// Divided by `divisor`, a number, as times its reciprocal, as Python's
    /// `self * (1 / divisor)`: a divisor of zero is refused as Python's
    /// `1 / 0.0` is, before anything scales; and of a spread, a negative one.
    pub fn over(&self, divisor: f64) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Reciprocal, With::Number, Some(divisor))?;
        self.times(1.0 / divisor, &gives, || {
            format!("a statistic over {}", python_format::format_g(divisor))
        })
    }

    /// Negated, as times -1; refused of a geometric statistic, in its
    /// words, of a spread, which is never negated, and of an absolute
    /// temperature, which takes no scale.
    pub fn negated(&self) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Negate, With::Nothing, None)?;
        self.times(-1.0, &gives, || {
            format!("a statistic times {}", python_format::format_g(-1.0))
        })
    }

    /// Times `factor`, a quantity, as `*` multiplies two quantities: in the
    /// product of their units, its figures times the quantity's value as it
    /// stands, so that its product with a spread in V by a gain in V/V is
    /// in V. Defined of a linear estimate by a linear quantity; refused of
    /// an absolute temperature, by a value in dB, a level, an absolute
    /// temperature or a compound unit with a logarithmic part, of a spread
    /// by a negative quantity, and where it isn't finite (`made`). It stays
    /// a spread, or a difference, where it is one.
    pub fn multiplied(&self, factor: &Quantity) -> Result<Estimate, Refusal> {
        let unit = unit_of(factor);
        let value = quantity::value_in(factor, unit)?;
        let gives = self.take(Step::Multiply, With::Quantity(unit), Some(value))?;
        self.times(value, &gives, || {
            format!(
                "a statistic times {} {unit}",
                python_format::format_g(value)
            )
        })
    }

    /// Divided by `divisor`, a quantity, as by a target: over a quantity of
    /// its own dimension, their ratio, of no dimension, in `1`, the divisor
    /// converted into its unit; over one of another, in the quotient of
    /// their units, its figures over the divisor's value as it stands, so
    /// that a spread in V over a resistance in mohm is in V/mohm, which
    /// converts to A whatever the resistance's prefix. Each is as times the
    /// divisor's reciprocal, as Python's `1 / divisor` scaled. Defined of a
    /// linear estimate by a linear quantity, as `multiplied`; a divisor of
    /// zero is refused as Python's `1 / 0.0` is, of a spread a negative
    /// one, and a quotient that isn't finite (`made`).
    pub fn divided(&self, divisor: &Quantity) -> Result<Estimate, Refusal> {
        let divisor_unit = unit_of(divisor);
        let value = quantity::value_in(divisor, divisor_unit)?;
        let gives = self.take(Step::Divide, With::Quantity(divisor_unit), Some(value))?;
        // A divisor that converts to zero in the statistic's unit, past the
        // doubles' range, which only its value converted shows.
        let by = quantity::value_in(divisor, reads(&gives))?;
        if by == 0.0 {
            return Err(Refusal::ZeroDivision);
        }
        self.times(1.0 / by, &gives, || {
            format!(
                "a statistic over {} {divisor_unit}",
                python_format::format_g(value)
            )
        })
    }

    /// It in `unit`, converted as a quantity converts (`quantity::convert`),
    /// its bounds with it, `to(statistic, "unit")`: of a spread in a unit of
    /// no dimension, 0.02 in `%` is 2 %. Refused into a unit of another
    /// dimension, in the crate `quantity`'s words, and into one in dB, a
    /// level or a compound unit with a logarithmic part
    /// (`bounds::converted_unit`), which a statistic's linear arithmetic
    /// isn't in. Into its own unit's text it is as it was, to the bit. One
    /// that isn't finite is refused (`finite`).
    pub fn converted(&self, unit: &str) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Convert, With::Unit(unit), None)?;
        let what = || format!("a statistic in {unit}");
        if unit == self.0.unit {
            self.finite(what)?;
            return Ok(self.kept(&gives));
        }
        let from = &self.0.unit;
        let convert = |figure: f64| quantity::convert(figure, from, unit);
        let s = &self.0;
        self.made(
            &gives,
            [convert(s.lower)?, convert(s.upper)?, convert(s.estimate)?],
            what,
        )
    }

    /// Shifted by `offset`, a quantity, plus it or less it, as `step` says:
    /// by a difference of its unit, keeping its unit; or, of an absolute
    /// temperature, less a value of its unit, a difference, in the unit of
    /// its differences, as `mean(temperatures) - target` is. A shift makes
    /// it no spread; anything else has no meaning, as a spread in V plus a
    /// gain in V/V, or a temperature plus a temperature, and is refused.
    fn shift(&self, offset: &Quantity, step: Step) -> Result<Estimate, Refusal> {
        let offset_unit = unit_of(offset);
        let gives = self.take(step, With::Quantity(offset_unit), None)?;
        let by = quantity::value_in(offset, reads(&gives))?;
        let less = step == Step::Minus;
        let what = || {
            let by = quantity::value_in(offset, offset_unit).unwrap_or(f64::NAN);
            let by_or_less = if less { "less" } else { "plus" };
            format!(
                "a statistic {by_or_less} {} {offset_unit}",
                python_format::format_g(by)
            )
        };
        self.moved(if less { -by } else { by }, &gives, what)
    }

    /// Plus `offset`, a quantity (`shift`).
    pub fn plus(&self, offset: &Quantity) -> Result<Estimate, Refusal> {
        self.shift(offset, Step::Plus)
    }

    /// Less `offset`, a quantity (`shift`).
    pub fn minus(&self, offset: &Quantity) -> Result<Estimate, Refusal> {
        self.shift(offset, Step::Minus)
    }

    /// Plus `offset`, a number: of a linear estimate of no dimension alone,
    /// by the quantity that the number is in `1`, converted into its unit,
    /// so that 1 shifts an estimate in `%` by 100 %; no longer a spread, and
    /// refused where it isn't finite (`made`). An estimate of a dimension
    /// shifts by a quantity.
    pub fn plus_number(&self, offset: f64) -> Result<Estimate, Refusal> {
        self.number_shift(Step::PlusNumber, offset)
    }

    /// Less `offset`, a number, as plus its negative, which Python's
    /// `self + -offset` is (`plus_number`): the step of a number's
    /// subtraction (`Step::MinusNumber`), whose negation is the figures'.
    pub fn minus_number(&self, offset: f64) -> Result<Estimate, Refusal> {
        self.number_shift(Step::MinusNumber, offset)
    }

    /// Shifted by `offset`, a number, of `step`, `Step::PlusNumber` or
    /// `Step::MinusNumber`, which negates it before it converts.
    fn number_shift(&self, step: Step, offset: f64) -> Result<Estimate, Refusal> {
        let gives = self.take(step, With::Number, None)?;
        let by = if step == Step::MinusNumber {
            -offset
        } else {
            offset
        };
        let shifted = quantity::convert(by, "1", reads(&gives))?;
        self.moved(shifted, &gives, || {
            format!("a statistic plus {}", python_format::format_g(by))
        })
    }

    /// |x|: an interval about 0 gives 0 to the larger of its ends' sizes
    /// (its upper bound holds at the confidence, as each side's does);
    /// refused of an absolute temperature. A spread's is itself.
    pub fn absolute(&self) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Absolute, With::Nothing, None)?;
        let what = || "the statistic under abs(...)".to_string();
        self.finite(what)?;
        let s = &self.0;
        if s.lower >= 0.0 {
            Ok(self.kept(&gives))
        } else if s.upper <= 0.0 {
            self.times(-1.0, &gives, what)
        } else {
            Ok(Estimate(Statistic {
                estimate: s.estimate.abs(),
                lower: 0.0,
                upper: python_max(-s.lower, s.upper),
                ..self.kept(&gives).0
            }))
        }
    }

    /// A geometric sigma to the power `power`, a positive finite number,
    /// its bounds raised alike, `geometric_sigma(x) ** 3` three sigma: a
    /// factor of linear samples, in `1`, raised in its logarithms
    /// (`Statistic.log_estimate`, ...); one in dB, of samples in dB or of
    /// levels, times `power`, which is its power as a ratio. Whether its
    /// samples spread was decided when it was computed, and a power keeps
    /// it (`Statistic.unspread`). Refused of any other estimate: a geometric
    /// mean, which takes no arithmetic, and an arithmetic statistic, whose
    /// list holds no power; and where it isn't finite (`made`).
    pub fn raised(&self, power: f64) -> Result<Estimate, Refusal> {
        let gives = self.take(Step::Raise, With::Number, Some(power))?;
        let s = &self.0;
        let what = || {
            format!(
                "a geometric sigma to the power {}",
                python_format::format_g(power)
            )
        };
        if quantity::kind(&s.unit) == Ok("level") {
            let raise = |figure: f64| figure * power;
            return self.made(
                &gives,
                [raise(s.lower), raise(s.upper), raise(s.estimate)],
                what,
            );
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
        let mut raised = self.made(
            &gives,
            [
                (log_lower * power).exp(),
                (log_upper * power).exp(),
                (log_estimate * power).exp(),
            ],
            what,
        )?;
        raised.0.log_estimate = log_estimate * power;
        raised.0.log_lower = log_lower * power;
        raised.0.log_upper = log_upper * power;
        Ok(raised)
    }
}

/// The unit that a step reads its operand's value in, which a step that
/// reads one gives (`Gives::reads`).
fn reads(gives: &Gives) -> &str {
    gives
        .reads
        .as_deref()
        .expect("a step of an operand's value reads it in a unit")
}

/// Why a statistic, `what` gives, of the estimate `estimate` and the bounds
/// `low` and `high` in `unit`, of which one isn't finite, is refused: no
/// limit holds one, as one that isn't a number would pass or fail it by
/// accident and an infinite bound would pass a limit on its side
/// (decisions/specs.md, "An expression of a Monte Carlo statistic is the
/// estimate's arithmetic, ..."). The estimate's arithmetic refuses one
/// where it computes it, and an expectation where it takes one
/// (`recording`).
pub fn not_finite(what: &str, estimate: f64, unit: &str, low: f64, high: f64) -> String {
    let g = python_format::format_g;
    format!(
        "{what} is {} {unit}, from {} to {}, which isn't finite: no limit holds a statistic that \
         isn't, as one that isn't a number would pass or fail it by accident, and an infinite \
         bound would pass a limit on its side",
        g(estimate),
        g(low),
        g(high)
    )
}

#[cfg(test)]
#[path = "estimates_tests.rs"]
mod tests;
