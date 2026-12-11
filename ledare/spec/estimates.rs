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
//! it, in its order and its words. What each means depends on its unit's
//! kind (`quantity::kind`), linear or an absolute temperature, never on a
//! spelling; no statistic is in dB, a level or a compound unit with a
//! logarithmic part (`bounds::statistic_unit`), and an estimate in one takes
//! no arithmetic. A spread is never negated (`bounds::never_negated`), and
//! no statistic that isn't finite is made (`not_finite`). A geometric
//! statistic, of the samples' logarithms (`Statistic.geometric`), is in dB
//! and a level too, and has an arithmetic of its own, a list that the
//! checker holds alike (spec_format's `estimates`): a geometric sigma's power
//! by a positive number, its bounds raised alike (`raised`), and nothing
//! else, each other operation refused, before any of the arithmetic
//! statistics' own, in words that end with that list
//! (`bounds::geometric_refusal`). spec.py's `Estimate`, a frozen dataclass
//! of the same fields but `geometric`, as Python computes no geometric
//! statistic, makes one of its fields for each operation and takes the
//! result's fields back (layout_library.md, "A value type's data may be in
//! both languages, ...", its logic here alone), and the statistics make
//! them (`statistics`).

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

/// The unit of a product of two linear values, in `left` and `right`, as
/// the quantity crate's evaluator gives `*` of them, their values multiplied
/// as they stand: `right` where `left` is `1`, `left` where `right` is, else
/// their product as written (`quantity::product`), so that a statistic's
/// product is in the unit that the checker types it in.
fn linear_product(left: &str, right: &str) -> Result<String, Refusal> {
    Ok(match (left, right) {
        ("1", _) => right.to_string(),
        (_, "1") => left.to_string(),
        _ => quantity::product(left, right)?,
    })
}

/// The unit of a quotient of two linear values, as the evaluator gives `/`
/// of them: `left` where `right` is `1`, else their quotient as written
/// (`quantity::quotient`), as `linear_product`.
fn linear_quotient(left: &str, right: &str) -> Result<String, Refusal> {
    Ok(match right {
        "1" => left.to_string(),
        _ => quantity::quotient(left, right)?,
    })
}

/// A product or a quotient with a quantity, which a refusal names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Composed {
    Product,
    Quotient,
}

impl Composed {
    /// The operation with what it takes, as a refusal names it.
    fn name(self) -> &'static str {
        match self {
            Composed::Product => "product with",
            Composed::Quotient => "quotient by",
        }
    }
}

/// A statistic of a population that its samples estimate, as
/// expectations.proto's `Statistic` holds it: its point estimate and its
/// bounds, in its unit; whether it is a spread, a standard deviation scaled,
/// multiplied, divided or converted or its absolute value, which is never
/// negative; and whether it is a difference of values in its unit.
#[derive(Clone, PartialEq, Debug)]
pub struct Estimate(pub Statistic);

impl Estimate {
    /// What kind of value it is, its unit's kind (`quantity::kind`),
    /// "absolute" (degC) or "linear", a spread in V or K among the last, as
    /// a difference in a linear unit is a value of it. Refused of an
    /// estimate in dB, a level or a compound unit with a logarithmic part,
    /// which no statistic is (`bounds::statistic_unit`), so that one made by
    /// hand takes no arithmetic, and of one of no unit, as only one made by
    /// hand is, in the crate `quantity`'s words.
    pub fn kind(&self) -> Result<&'static str, Refusal> {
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
    /// `what`, a scale, a product, a quotient or an absolute value, means
    /// nothing of: 2 times 25 degC isn't 50 degC.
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

    /// Refused where it is a spread and `negative` says that what takes it
    /// would negate it, `what` (`bounds::never_negated`).
    fn unnegated(&self, negative: bool, what: impl FnOnce() -> String) -> Result<(), Refusal> {
        if self.0.spread && negative {
            return Err(Refusal::Value(bounds::never_negated(&what())));
        }
        Ok(())
    }

    /// It with `estimate`, its bounds the less and the greater of `low` and
    /// `high`, as Python's `min` and `max` pick them, in `unit`, as `what`
    /// gives it; refused where any of the three isn't finite, before they
    /// are ordered, as `min` and `max` would drop a NaN (`not_finite`).
    fn mapped(
        &self,
        [low, high, estimate]: [f64; 3],
        unit: &str,
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        if ![low, high, estimate]
            .iter()
            .all(|figure| figure.is_finite())
        {
            return Err(Refusal::Value(not_finite(
                &what(),
                estimate,
                unit,
                low,
                high,
            )));
        }
        Ok(Estimate(Statistic {
            estimate,
            lower: python_min(low, high),
            upper: python_max(low, high),
            unit: unit.to_string(),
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

    /// Its figures times `factor`, its bounds with it, of any sign, in
    /// `unit`, as `what` gives it (`mapped`).
    fn times(
        &self,
        factor: f64,
        unit: &str,
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        let s = &self.0;
        self.mapped(
            [s.lower * factor, s.upper * factor, s.estimate * factor],
            unit,
            what,
        )
    }

    /// Scaled by `factor`, a number, its bounds with it, keeping its unit;
    /// refused of an absolute temperature, of a spread by a negative
    /// number, and where it isn't finite (`mapped`).
    pub fn scaled(&self, factor: f64) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Scale)?;
        self.takes("scale")?;
        self.unnegated(factor < 0.0, || {
            format!("a negative number, {},", python_format::format_g(factor))
        })?;
        self.times(factor, &self.0.unit, || {
            format!("a statistic times {}", python_format::format_g(factor))
        })
    }

    /// Divided by `divisor`, a number, as times its reciprocal, as Python's
    /// `self * (1 / divisor)`: a divisor of zero is refused as Python's
    /// `1 / 0.0` is, before anything scales; and of a spread, a negative one.
    pub fn over(&self, divisor: f64) -> Result<Estimate, Refusal> {
        if divisor == 0.0 {
            return Err(Refusal::ZeroDivision);
        }
        self.arithmetic(GeometricStep::Scale)?;
        self.takes("scale")?;
        self.unnegated(divisor < 0.0, || {
            format!("a negative number, {},", python_format::format_g(divisor))
        })?;
        self.times(1.0 / divisor, &self.0.unit, || {
            format!("a statistic over {}", python_format::format_g(divisor))
        })
    }

    /// Negated, as times -1; refused of a geometric statistic, in its
    /// words, of a spread, which is never negated, and of an absolute
    /// temperature, which takes no scale.
    pub fn negated(&self) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Negate)?;
        self.unnegated(true, || "its negation".to_string())?;
        self.scaled(-1.0)
    }

    /// Of `with`, a quantity, that `operation` takes it with: its unit,
    /// where both are linear, it no absolute temperature and the quantity
    /// neither one nor a value in dB, a level or a compound unit with a
    /// logarithmic part; and its value, which of a spread isn't negative.
    fn linear_with<'q>(
        &self,
        with: &'q Quantity,
        operation: Composed,
    ) -> Result<(&'q str, f64), Refusal> {
        let name = operation.name();
        self.takes(&format!("{name} a quantity"))?;
        let unit = unit_of(with);
        if quantity::kind(unit)? != "linear" {
            return Err(Refusal::Value(format!(
                "an estimate in {} takes no {name} a value in {unit}: a statistic multiplies \
                 and divides by a linear quantity alone, not by a value in dB, a level, a \
                 temperature in degC or a compound unit with a logarithmic part",
                self.0.unit
            )));
        }
        let value = quantity::value_in(with, unit)?;
        self.unnegated(value < 0.0, || {
            format!(
                "a negative quantity, {} {unit},",
                python_format::format_g(value)
            )
        })?;
        Ok((unit, value))
    }

    /// Times `factor`, a quantity, as `*` multiplies two quantities: in the
    /// product of their units (`linear_product`), its figures times the
    /// quantity's value as it stands, so that its product with a spread in
    /// V by a gain in V/V is in V. Defined of a linear estimate by a linear
    /// quantity; refused of an absolute temperature, by a value in dB, a
    /// level, an absolute temperature or a compound unit with a logarithmic
    /// part, of a spread by a negative quantity, and where it isn't finite
    /// (`finite`). It stays a spread, or a difference, where it is one.
    pub fn multiplied(&self, factor: &Quantity) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Product)?;
        let (unit, value) = self.linear_with(factor, Composed::Product)?;
        let product = linear_product(&self.0.unit, unit)?;
        self.times(value, &product, || {
            format!(
                "a statistic times {} {unit}",
                python_format::format_g(value)
            )
        })
    }

    /// Divided by `divisor`, a quantity, as by a target: over a quantity of
    /// its own dimension, their ratio, of no dimension, in `1`, the divisor
    /// converted into its unit; over one of another, in the quotient of
    /// their units (`linear_quotient`), its figures over the divisor's value
    /// as it stands, so that a spread in V over a resistance in mohm is in
    /// V/mohm, which converts to A whatever the resistance's prefix. Each is
    /// as times the divisor's reciprocal, as Python's `1 / divisor` scaled.
    /// Defined of a linear estimate by a linear quantity, as `multiplied`;
    /// a divisor of zero is refused as Python's `1 / 0.0` is, of a spread a
    /// negative one, and a quotient that isn't finite (`finite`).
    pub fn divided(&self, divisor: &Quantity) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Product)?;
        let (divisor_unit, value) = self.linear_with(divisor, Composed::Quotient)?;
        let unit = &self.0.unit;
        let (by, quotient) = if quantity::same_dimension(divisor_unit, unit)? {
            (quantity::value_in(divisor, unit)?, "1".to_string())
        } else {
            (
                quantity::value_in(divisor, divisor_unit)?,
                linear_quotient(unit, divisor_unit)?,
            )
        };
        if by == 0.0 {
            return Err(Refusal::ZeroDivision);
        }
        self.times(1.0 / by, &quotient, || {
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
        self.arithmetic(GeometricStep::State)?;
        quantity::check_unit(unit)?;
        bounds::converted_unit(unit).map_err(|why| Refusal::Value(why.to_string()))?;
        self.kind()?;
        let what = || format!("a statistic in {unit}");
        if unit == self.0.unit {
            self.finite(what)?;
            return Ok(self.clone());
        }
        let from = &self.0.unit;
        let convert = |figure: f64| quantity::convert(figure, from, unit);
        let s = &self.0;
        self.mapped(
            [convert(s.lower)?, convert(s.upper)?, convert(s.estimate)?],
            unit,
            what,
        )
    }

    /// Shifted by `offset`, its bounds with it, in `unit`, a difference
    /// where `difference` says, as `what` gives it: a shift makes it no
    /// spread (`mapped`).
    fn moved(
        &self,
        offset: f64,
        unit: &str,
        difference: bool,
        what: impl FnOnce() -> String,
    ) -> Result<Estimate, Refusal> {
        let s = &self.0;
        let mut moved = self.mapped(
            [s.lower + offset, s.upper + offset, s.estimate + offset],
            unit,
            what,
        )?;
        moved.0.spread = false;
        moved.0.difference = difference;
        Ok(moved)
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
        let kind = self.kind()?;
        let difference = quantity::difference_unit(unit)?;
        let offset_unit = unit_of(offset);
        let what = || {
            let by = quantity::value_in(offset, offset_unit).unwrap_or(f64::NAN);
            let by_or_less = if sign > 0.0 { "plus" } else { "less" };
            format!(
                "a statistic {by_or_less} {} {offset_unit}",
                python_format::format_g(by)
            )
        };
        if sign < 0.0 && kind == "absolute" && quantity::same_dimension(offset_unit, unit)? {
            let by = quantity::value_in(offset, unit)?;
            return self.moved(-by, &difference, true, what);
        }
        if self.of_differences(offset)? {
            let by = quantity::value_in(offset, &difference)?;
            return self.moved(sign * by, unit, self.0.difference, what);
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

    /// Plus `offset`, a number: of a linear estimate of no dimension alone,
    /// by the quantity that the number is in `1`, converted into its unit,
    /// so that 1 shifts an estimate in `%` by 100 %; no longer a spread, and
    /// refused where it isn't finite (`finite`). An estimate of a dimension
    /// shifts by a quantity.
    pub fn plus_number(&self, offset: f64) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Shift)?;
        let unit = &self.0.unit;
        if self.kind()? != "linear" || !quantity::same_dimension(unit, "1")? {
            return Err(Refusal::Type(format!(
                "an estimate in {unit} shifts by a quantity, not by a number: a number shifts \
                 an estimate of no dimension"
            )));
        }
        let by = quantity::convert(offset, "1", unit)?;
        self.moved(by, unit, self.0.difference, || {
            format!("a statistic plus {}", python_format::format_g(offset))
        })
    }

    /// |x|: an interval about 0 gives 0 to the larger of its ends' sizes
    /// (its upper bound holds at the confidence, as each side's does);
    /// refused of an absolute temperature. A spread's is itself.
    pub fn absolute(&self) -> Result<Estimate, Refusal> {
        self.arithmetic(GeometricStep::Absolute)?;
        self.takes("absolute value")?;
        let what = || "the statistic under abs(...)".to_string();
        self.finite(what)?;
        let s = &self.0;
        if s.lower >= 0.0 {
            Ok(self.clone())
        } else if s.upper <= 0.0 {
            self.times(-1.0, &s.unit, what)
        } else {
            Ok(Estimate(Statistic {
                estimate: s.estimate.abs(),
                lower: 0.0,
                upper: python_max(-s.lower, s.upper),
                ..s.clone()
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
    /// list holds no power; and where it isn't finite (`mapped`).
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
                bounds::NOTHING_ELSE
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
        let what = || {
            format!(
                "a geometric sigma to the power {}",
                python_format::format_g(power)
            )
        };
        if quantity::kind(&s.unit) == Ok("level") {
            let raise = |figure: f64| figure * power;
            return self.mapped(
                [raise(s.lower), raise(s.upper), raise(s.estimate)],
                &s.unit,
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
        let mut raised = self.mapped(
            [
                (log_lower * power).exp(),
                (log_upper * power).exp(),
                (log_estimate * power).exp(),
            ],
            &s.unit,
            what,
        )?;
        raised.0.log_estimate = log_estimate * power;
        raised.0.log_lower = log_lower * power;
        raised.0.log_upper = log_upper * power;
        Ok(raised)
    }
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
