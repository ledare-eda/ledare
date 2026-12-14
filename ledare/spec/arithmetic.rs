// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A Monte Carlo statistic's arithmetic, defined once, which the spec
//! checker and the expectation core both call (decisions/specs.md, "A
//! statistic's arithmetic is defined once, ..."): what a statistic of
//! samples is (`of_samples`); which step each operator takes of a statistic
//! and the operand beside it (`binary`, `unary`, `call`), as Python's
//! operators choose `Estimate`'s methods; and what each step gives of it,
//! its kind, its unit and whether it is a difference, or why it means
//! nothing of it, in the words that both say (`step`, `signed`). A
//! statistic's kind is an arithmetic estimate, a spread or not, or a
//! geometric one, a mean or a spread (`Operand`); a temperature is an
//! absolute one by its unit's kind, `degC`, and a difference by its flag
//! (`Typed::difference`). Each step says too where the statistic's figures
//! stand on its samples' axis (`Axis`), which the run records and the
//! verification view draws them by, and, of a statistic in dB, which ratio
//! it is of, its samples' (`Typed::decibels`), which the view writes its
//! margin as. The checker gives a step what an
//! expression's tree shows of its operand, its kind and unit, and the
//! value of a number or a quantity written in place; the core gives it
//! every operand's value and computes the figures, its estimate and its
//! bounds, alone (ledare/spec/estimates.rs). So the two can't disagree on
//! what a step gives or refuses, which before this module each decided in
//! code of its own and only tests kept in step, and the view reads no
//! expression's text to say what a line's statistic is.

use std::fmt;

use quantity::evaluator::{Binary, Decibels, Unary, decibels_of};

use crate::{GeometricStep, NOTHING_ELSE, geometric_refusal, never_negated};

/// What an operand of a statistic's arithmetic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// A number, as Python reads a float: one written, a figure of a
    /// number's field or the condition's supply scale, and arithmetic of
    /// numbers alone.
    Number,
    /// Any other value, of the unit `1` too.
    Quantity,
    /// A statistic of Monte Carlo samples, in its unit, that is no spread:
    /// a mean, or a statistic shifted.
    Estimate,
    /// A spread of Monte Carlo samples, `sigma(...)`, scaled, multiplied,
    /// divided, converted or its absolute value, which is never negated.
    Spread,
    /// A geometric mean, `geometric_mean(...)`, in its samples' unit, which
    /// takes no arithmetic.
    GeometricMean,
    /// A geometric sigma, `geometric_sigma(...)`, a factor, raised or not,
    /// which takes a power by a positive number alone.
    GeometricSpread,
}

impl Operand {
    /// Whether it is a statistic: an arithmetic one, a spread or not, or a
    /// geometric one.
    pub fn estimated(self) -> bool {
        matches!(
            self,
            Operand::Estimate | Operand::Spread | Operand::GeometricMean | Operand::GeometricSpread
        )
    }

    /// Whether it is a geometric statistic, whose arithmetic is its own.
    pub fn geometric(self) -> bool {
        matches!(self, Operand::GeometricMean | Operand::GeometricSpread)
    }

    /// Whether it is a spread, an arithmetic one or a geometric one, as
    /// `Statistic.spread` says.
    pub fn spread(self) -> bool {
        matches!(self, Operand::Spread | Operand::GeometricSpread)
    }
}

/// What an operator does of a statistic, as spec.py's `Estimate` does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Times a number, either side (`__mul__`, `__rmul__`).
    Scale,
    /// Over a number, as times its reciprocal (`__truediv__`).
    Reciprocal,
    /// Times a quantity, either side, in the product of their units
    /// (`multiplied`).
    Multiply,
    /// Over a quantity, in the quotient of their units (`divided`).
    Divide,
    /// Plus a quantity, either side (`plus`, `__radd__`).
    Plus,
    /// Plus a number, either side, of an estimate of no dimension
    /// (`plus_number`).
    PlusNumber,
    /// Less a quantity (`minus`).
    Minus,
    /// Less a number, as plus its negative (`__sub__`).
    MinusNumber,
    /// Negated (`__neg__`).
    Negate,
    /// `abs` (`__abs__`).
    Absolute,
    /// `to(estimate, "unit")`, converted (`to`).
    Convert,
    /// A geometric sigma to a number's power (`raised`).
    Raise,
}

impl Step {
    /// The step of a geometric statistic's refusal that it is.
    fn geometric(self) -> GeometricStep {
        match self {
            Step::Scale | Step::Reciprocal => GeometricStep::Scale,
            Step::Multiply | Step::Divide => GeometricStep::Product,
            Step::Plus | Step::PlusNumber | Step::Minus | Step::MinusNumber => GeometricStep::Shift,
            Step::Negate => GeometricStep::Negate,
            Step::Absolute => GeometricStep::Absolute,
            Step::Convert => GeometricStep::State,
            Step::Raise => GeometricStep::Power,
        }
    }
}

/// The step that `op` takes of `left` and `right` where one is a geometric
/// statistic, which its list says: a geometric sigma to a number's power;
/// or why it takes none, in the words that end with the list.
fn geometric_binary(op: Binary, left: Operand, right: Operand) -> Result<Step, String> {
    use Operand::{GeometricSpread, Number};
    let (estimate, other) = if left.geometric() {
        (left, right)
    } else {
        (right, left)
    };
    let spread = estimate == GeometricSpread;
    let step = match (op, left, right) {
        (Binary::Power, GeometricSpread, Number) => return Ok(Step::Raise),
        _ if other.estimated() => GeometricStep::Combine,
        (Binary::Multiply, _, _) if other == Number => GeometricStep::Scale,
        (Binary::Divide, _, Number) => GeometricStep::Scale,
        (Binary::Multiply | Binary::Divide, _, _) => GeometricStep::Product,
        (Binary::Add | Binary::Subtract, _, _) => GeometricStep::Shift,
        (Binary::Power, _, _) if right.geometric() => GeometricStep::Exponent,
        (Binary::Power, _, _) => GeometricStep::Power,
    };
    Err(geometric_refusal(step, spread))
}

/// The step that `op` takes of `left` and `right`, one of them a statistic,
/// as Python's operators choose `Estimate`'s methods; or why none means
/// anything, as Python raises a TypeError. Of a geometric statistic, its
/// own list (`geometric_binary`).
pub fn binary(op: Binary, left: Operand, right: Operand) -> Result<Step, String> {
    use Operand::{Number, Quantity};
    if left.geometric() || right.geometric() {
        return geometric_binary(op, left, right);
    }
    Ok(match (op, left, right) {
        (Binary::Multiply, e, Number) | (Binary::Multiply, Number, e) if e.estimated() => {
            Step::Scale
        }
        (Binary::Multiply, e, Quantity) | (Binary::Multiply, Quantity, e) if e.estimated() => {
            Step::Multiply
        }
        (Binary::Divide, e, Number) if e.estimated() => Step::Reciprocal,
        (Binary::Divide, e, Quantity) if e.estimated() => Step::Divide,
        (Binary::Add, e, Number) | (Binary::Add, Number, e) if e.estimated() => Step::PlusNumber,
        (Binary::Add, e, Quantity) | (Binary::Add, Quantity, e) if e.estimated() => Step::Plus,
        (Binary::Subtract, e, Number) if e.estimated() => Step::MinusNumber,
        (Binary::Subtract, e, Quantity) if e.estimated() => Step::Minus,
        _ => return Err(NOTHING_ELSE.to_string()),
    })
}

/// The step that `op` takes of a statistic.
pub fn unary(op: Unary) -> Result<Step, String> {
    match op {
        Unary::Minus => Ok(Step::Negate),
        Unary::Plus => Err(NOTHING_ELSE.to_string()),
    }
}

/// The step that a call of `function` takes of `args`, one a statistic:
/// `abs` of it alone, and no other function, a geometric statistic's
/// refusal in its own words.
pub fn call(function: &str, args: &[Operand]) -> Result<Step, String> {
    match args {
        [_] if function == "abs" => Ok(Step::Absolute),
        _ => match args.iter().find(|arg| arg.geometric()) {
            Some(geometric) => Err(geometric_refusal(
                GeometricStep::Call,
                *geometric == Operand::GeometricSpread,
            )),
            None => Err(NOTHING_ELSE.to_string()),
        },
    }
}

/// Where a statistic's figures, its estimate, its bounds and the limit
/// that holds them, stand on the axis of its samples' figure, on which the
/// verification view draws its samples: a statistic of samples stands on
/// it as its name says (`of_samples`), and each step of its arithmetic
/// keeps it there or takes it off (`on_axis`). Its kind alone doesn't say
/// so: `mean(x)` and `mean(x) - q("5 mV")` are both a statistic in the
/// samples' unit that isn't a spread, but a limit of 3 mV of the second
/// stands at 8 mV of x; and `2 * sigma(x)` and `sigma(x) * q("2 V/A")` are
/// both spreads, but the second is no distance of x's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    /// At none of its points: a statistic shifted, a mean scaled,
    /// multiplied, divided or negated, a spread multiplied or divided by a
    /// quantity of a dimension, and a value that is no statistic.
    #[default]
    Off,
    /// At its point, as a mean's, `mean(x)`, or a geometric mean's,
    /// converted or not.
    Point,
    /// Either side of 0, as the absolute value of a mean's, `abs(mean(x))`:
    /// its bound on the samples' mean's side.
    Mirrored,
    /// A distance either side of the samples' mean, as a standard
    /// deviation's, `sigma(x)`, scaled or divided by a number, multiplied
    /// or divided by a quantity of no dimension, converted or its absolute
    /// value: `3 * sigma(x)` and `sigma(x) / 2`.
    Distance,
    /// A factor either side of the samples' geometric mean, over and times
    /// it, or less and plus it in dB of samples in dB or of levels, as a
    /// geometric sigma's, `geometric_sigma(x) ** 3`.
    Factor,
}

/// A value as a statistic's arithmetic reads and gives it: its kind, its
/// unit, whether it is a difference of values in its unit, a spread or a
/// statistic less a value of its unit, which a refusal names, where its
/// figures stand on its samples' axis (`Axis`), off it of a value that is
/// no statistic, and of one in dB or a level the ratio that it is of, as
/// the quantity crate says of a value (`quantity::evaluator::Decibels`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub operand: Operand,
    pub unit: String,
    pub difference: bool,
    pub axis: Axis,
    pub decibels: Option<Decibels>,
}

/// What a step takes beside the statistic: nothing, a number, a quantity in
/// its unit, or the unit that `to(...)` states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With<'a> {
    Nothing,
    Number,
    Quantity(&'a str),
    Unit(&'a str),
}

/// What a statistic's unit is made of, which says whether one who knows the
/// units of its operands as the run gives them knows its own so, as the
/// checker knows a field's declared unit where a file may state another of
/// its dimension: of kinds and dimensions alone (`Fixed`), as a ratio over
/// a divisor of its dimension is in `1` and a statistic of linear samples
/// in their normative unit; of the statistic's own unit, or its samples'
/// (`Own`); or of the statistic's and its operand's (`Both`), as a product
/// with a quantity is in the product of their units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitOf {
    Fixed,
    Own,
    Both,
}

impl UnitOf {
    /// Whether the unit made so is the run's, where the statistic's own,
    /// or its samples', is (`own`) and the operand's is (`other`).
    pub fn exact(self, own: bool, other: bool) -> bool {
        match self {
            UnitOf::Fixed => true,
            UnitOf::Own => own,
            UnitOf::Both => own && other,
        }
    }
}

/// What a step gives: the statistic that it makes, what its unit is made
/// of (`UnitOf`), and, of a step that reads its operand's value, the unit
/// that it reads the value in before it scales or shifts the figures by it:
/// a factor's own; a divisor's own, or the statistic's, of a divisor of its
/// dimension, whose quotient is their ratio; an offset in the unit of the
/// statistic's differences, or in its unit, of an absolute temperature less
/// a value of its unit; and a number's shift, as a quantity in `1`, in the
/// statistic's unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gives {
    pub typed: Typed,
    pub unit_of: UnitOf,
    pub reads: Option<String>,
}

/// Why a step means nothing of a statistic, in the words that the checker
/// and the core share: an operand of the wrong kind, as Python's TypeError
/// of a number added to an estimate in V; what means nothing of its kind,
/// Python's ValueError; a unit that the registry doesn't read or a value
/// that doesn't convert, the crate `quantity`'s words, as Python's
/// `QuantityError`; and a divisor of zero, Python's `ZeroDivisionError` of
/// a float.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undefined {
    Type(String),
    Value(String),
    Quantity(String),
    ZeroDivision,
}

impl From<quantity::Error> for Undefined {
    fn from(error: quantity::Error) -> Undefined {
        Undefined::Quantity(error.to_string())
    }
}

impl fmt::Display for Undefined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Undefined::Type(words) | Undefined::Value(words) | Undefined::Quantity(words) => {
                f.write_str(words)
            }
            Undefined::ZeroDivision => f.write_str("float division by zero"),
        }
    }
}

impl std::error::Error for Undefined {}

/// What the statistic `name` of samples in `unit` is, the unit that it
/// reads them in (`samples_unit`), and what its unit is made of: a mean,
/// `mean` and `geometric_mean`, in it, at its point of the samples' axis; a
/// standard deviation, `sigma`, a spread and a difference, in the unit of
/// its differences, `K` of temperatures in `degC`, a distance either side
/// of their mean; and a geometric sigma a factor, in `1` of linear samples
/// and in dB of samples in dB or of levels, never in their unit, either
/// side of their geometric mean (decisions/specs.md, "A statistic is of
/// quantities, ..." and "A geometric statistic is the mean or the standard
/// deviation of its samples' logarithms, ..."). Of a statistic in dB or a
/// level, the ratio that the samples are of: of samples in dB `decibels`,
/// as their typing says, and of levels their unit's, which a geometric
/// sigma of levels in `dBm`, in dB, keeps; none of one in another unit
/// (`said`).
pub fn of_samples(name: &str, unit: &str, decibels: Option<Decibels>) -> Result<Gives, Undefined> {
    let (typed, unit_of) = match name {
        "sigma" => (
            Typed {
                operand: Operand::Spread,
                unit: quantity::difference_unit(unit)?,
                difference: true,
                axis: Axis::Distance,
                decibels: None,
            },
            UnitOf::Own,
        ),
        crate::GEOMETRIC_SIGMA => (
            Typed {
                operand: Operand::GeometricSpread,
                unit: if quantity::kind(unit)? == "level" {
                    quantity::difference_unit(unit)?
                } else {
                    "1".to_string()
                },
                difference: false,
                axis: Axis::Factor,
                decibels: None,
            },
            UnitOf::Fixed,
        ),
        crate::GEOMETRIC_MEAN => (
            Typed {
                operand: Operand::GeometricMean,
                unit: unit.to_string(),
                difference: false,
                axis: Axis::Point,
                decibels: None,
            },
            UnitOf::Own,
        ),
        _ => (
            Typed {
                operand: Operand::Estimate,
                unit: unit.to_string(),
                difference: false,
                axis: Axis::Point,
                decibels: None,
            },
            UnitOf::Own,
        ),
    };
    Ok(Gives {
        typed: said(typed, decibels_of(unit, decibels)),
        unit_of,
        reads: None,
    })
}

/// `typed` of the ratio that `decibels` says, which its unit keeps where it
/// is in dB, a level's its unit's (`quantity::evaluator::decibels_of`).
fn said(typed: Typed, decibels: Option<Decibels>) -> Typed {
    Typed {
        decibels: decibels_of(&typed.unit, decibels),
        ..typed
    }
}

/// What samples are to a statistic, by their first's kind: linear values,
/// ratios written in dB, or levels against a reference, the last two of
/// which a geometric statistic alone takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Linear,
    Decibels,
    Level,
}

/// The unit that a statistic reads its samples in, what they are (`Mode`),
/// and what that unit is made of (`UnitOf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samples {
    pub unit: String,
    pub mode: Mode,
    pub unit_of: UnitOf,
}

/// Why samples' units give the statistic `statistic` no unit to read them
/// in, in the words that the checker, the runner and the core say alike
/// (`Display`): none of their units, `units`, each once in their order,
/// has a normative unit, as of one whose normative spelling passes the
/// grammar's bounds, `g^34`; or their normative units, `normative`,
/// disagree, as V's and A's do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unitless {
    None {
        statistic: String,
        units: Vec<String>,
    },
    Disagree {
        statistic: String,
        units: Vec<String>,
        normative: Vec<String>,
    },
}

impl fmt::Display for Unitless {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unitless::None { statistic, units } => {
                let shown = units.join(", ");
                // Of units that the registry reads, of a dimension whose
                // normative spelling the grammar's bounds don't hold.
                let bounded = !units.is_empty()
                    && units.iter().all(|unit| {
                        quantity::check_unit(unit).is_ok()
                            && quantity::normative(unit).is_err()
                            && quantity::unspecified_ratio_level(unit) == Ok(false)
                    });
                if bounded {
                    let subject = if units.len() == 1 { "its" } else { "their" };
                    write!(
                        f,
                        "{statistic}: samples in {shown} establish no normative unit: {subject} \
                         normative spelling exceeds the unit grammar's bounds"
                    )
                } else {
                    write!(
                        f,
                        "{statistic}: samples in {shown} establish no normative unit"
                    )
                }
            }
            Unitless::Disagree {
                statistic,
                units,
                normative,
            } => write!(
                f,
                "{statistic}: samples in {} disagree on their normative unit, {}",
                units.join(", "),
                normative.join(" or ")
            ),
        }
    }
}

impl std::error::Error for Unitless {}

/// A unit's refusal, as Python's `QuantityError`.
impl From<Unitless> for Undefined {
    fn from(unitless: Unitless) -> Undefined {
        Undefined::Quantity(unitless.to_string())
    }
}

/// The unit that the statistic `statistic` reads samples in `units` in, in
/// their order, what they are and what that unit is made of (`Samples`): of
/// samples in dB or of levels, by their first's kind, which only a geometric
/// statistic takes, the first's own (`UnitOf::Own`), as two levels against
/// different references compose in the first's; of linear samples, the
/// normative unit that those whose units have one establish, whatever their
/// order, `V` of samples in `1 V` and `500 mV` either way and `1` of gains in
/// `V/V`, the same for every unit of their dimension (`UnitOf::Fixed`); of
/// none, none. Refused where no sample's unit has a normative unit or they
/// disagree (`Unitless`). The checker reads the one unit that it types the
/// samples in, and refuses where it is the run's; the core reads every
/// sample's, and holds their values: of a geometric statistic, each of the
/// first's kind and dimension, finite, and of linear samples positive
/// (`statistics`).
pub fn samples_unit(statistic: &str, units: &[&str]) -> Result<Samples, Unitless> {
    let Some(first) = units.first() else {
        return Ok(Samples {
            unit: String::new(),
            mode: Mode::Linear,
            unit_of: UnitOf::Fixed,
        });
    };
    if quantity::kind(first) == Ok("level") {
        let mode = if quantity::unspecified_ratio_level(first) == Ok(true) {
            Mode::Decibels
        } else {
            Mode::Level
        };
        return Ok(Samples {
            unit: first.to_string(),
            mode,
            unit_of: UnitOf::Own,
        });
    }
    let mut established: Vec<String> = Vec::new();
    for unit in units {
        if let Ok(found) = quantity::normative(unit)
            && !established.contains(&found)
        {
            established.push(found);
        }
    }
    if let [one] = established.as_slice() {
        return Ok(Samples {
            unit: one.clone(),
            mode: Mode::Linear,
            unit_of: UnitOf::Fixed,
        });
    }
    let mut named: Vec<String> = Vec::new();
    for unit in units {
        if !named.iter().any(|seen| seen == unit) {
            named.push(unit.to_string());
        }
    }
    let statistic = statistic.to_string();
    Err(if established.is_empty() {
        Unitless::None {
            statistic,
            units: named,
        }
    } else {
        Unitless::Disagree {
            statistic,
            units: named,
            normative: established,
        }
    })
}

/// What kind of value an estimate in `unit` is (`quantity::kind`),
/// "absolute" (degC) or "linear", a spread in V or K among the last, as a
/// difference in a linear unit is a value of it. Refused of an estimate in
/// dB, a level or a compound unit with a logarithmic part, which no
/// arithmetic statistic is (`statistic_unit`), so that one made by hand
/// takes no arithmetic, and of one of no unit, as only one made by hand is,
/// in the crate `quantity`'s words.
pub fn kind(unit: &str) -> Result<&'static str, Undefined> {
    let kind = quantity::kind(unit)?;
    if matches!(kind, "level" | "slope") {
        return Err(Undefined::Value(format!(
            "an estimate in {unit}, which composes by ratio or takes no arithmetic, is no \
             statistic's: no statistic is in dB, a level or a compound unit with a logarithmic \
             part"
        )));
    }
    Ok(kind)
}

/// Refused where `of` is an absolute temperature, not a difference, which
/// `what`, a scale, a product, a quotient or an absolute value, means
/// nothing of: 2 times 25 degC isn't 50 degC.
fn takes(of: &Typed, what: &str) -> Result<(), Undefined> {
    if kind(&of.unit)? == "absolute" {
        let unit = &of.unit;
        return Err(Undefined::Value(format!(
            "an estimate in {unit}, an absolute temperature, takes no {what}: take it of a \
             difference, the estimate less a quantity in {unit}"
        )));
    }
    Ok(())
}

/// Refused where `of`, a statistic, doesn't take `operation`, a "product
/// with" or a "quotient by", a quantity in `unit`: it an absolute
/// temperature, or the quantity no linear one, a value in dB, a level, an
/// absolute temperature or a compound unit with a logarithmic part.
fn linear_with(of: &Typed, unit: &str, operation: &str) -> Result<(), Undefined> {
    takes(of, &format!("{operation} a quantity"))?;
    if quantity::kind(unit)? != "linear" {
        return Err(Undefined::Value(format!(
            "an estimate in {} takes no {operation} a value in {unit}: a statistic multiplies \
             and divides by a linear quantity alone, not by a value in dB, a level, a \
             temperature in degC or a compound unit with a logarithmic part",
            of.unit
        )));
    }
    Ok(())
}

/// The unit of a product of two linear values, in `left` and `right`, as
/// the quantity crate's evaluator gives `*` of them, their values
/// multiplied as they stand: `right` where `left` is `1`, `left` where
/// `right` is, else their product as written (`quantity::product`).
fn linear_product(left: &str, right: &str) -> Result<String, Undefined> {
    Ok(match (left, right) {
        ("1", _) => right.to_string(),
        (_, "1") => left.to_string(),
        _ => quantity::product(left, right)?,
    })
}

/// The unit of a quotient of two linear values, as the evaluator gives `/`
/// of them: `left` where `right` is `1`, else their quotient as written
/// (`quantity::quotient`), as `linear_product`.
fn linear_quotient(left: &str, right: &str) -> Result<String, Undefined> {
    Ok(match right {
        "1" => left.to_string(),
        _ => quantity::quotient(left, right)?,
    })
}

/// What a shift of `of` by a quantity in `offset`, plus it or, of `less`,
/// less it, gives: by a difference of its unit, it in its unit, its
/// differences' figures read in the unit of its differences; of an
/// absolute temperature less a value of its unit, a difference, in the unit
/// of its differences, as `mean(temperatures) - target` is. A shift makes a
/// spread no longer one. Anything else has no meaning, as a spread in V
/// plus a gain in V/V, or a temperature plus a temperature, and is refused.
fn shift(of: &Typed, offset: &str, less: bool) -> Result<Gives, Undefined> {
    let unit = &of.unit;
    let kind = kind(unit)?;
    let difference = quantity::difference_unit(unit)?;
    if less && kind == "absolute" && quantity::same_dimension(offset, unit)? {
        return Ok(Gives {
            typed: Typed {
                operand: Operand::Estimate,
                unit: difference,
                difference: true,
                axis: Axis::Off,
                decibels: None,
            },
            unit_of: UnitOf::Own,
            reads: Some(unit.clone()),
        });
    }
    if quantity::kind(offset)? == quantity::kind(&difference)?
        && quantity::same_dimension(offset, &difference)?
    {
        return Ok(Gives {
            typed: Typed {
                operand: Operand::Estimate,
                unit: unit.clone(),
                difference: of.difference,
                axis: Axis::Off,
                decibels: None,
            },
            unit_of: UnitOf::Own,
            reads: Some(difference),
        });
    }
    let a_difference = if of.difference { ", a difference," } else { "" };
    let or_less = if kind == "absolute" {
        format!(", or less a value in {unit}")
    } else {
        String::new()
    };
    let by_or_less = if less { "less" } else { "by" };
    Err(Undefined::Value(format!(
        "an estimate in {unit}{a_difference} shifts by a difference of its unit, in \
         {difference}{or_less}, not {by_or_less} a value in {offset}"
    )))
}

/// What `step` with `with` gives of `of`, a statistic: its kind, its unit,
/// whether it is a difference, where its figures stand on its samples'
/// axis (`on_axis`) and, in dB, the ratio that `of` is of (`said`), what
/// its unit is made of, and the unit that it reads its operand's value in
/// (`Gives`); or why it means nothing of it, in the words that the checker
/// and the core share.
pub fn step(step: Step, of: &Typed, with: With<'_>) -> Result<Gives, Undefined> {
    let mut gives = kinds(step, of, with)?;
    gives.typed.axis = on_axis(step, of, with);
    gives.typed = said(gives.typed, of.decibels);
    Ok(gives)
}

/// Where `step` with `with`, which `of` takes, puts its figures on its
/// samples' axis (`Axis`). A spread scaled or divided by a number, a
/// nonnegative one, as `signed` refuses a negative, or multiplied or
/// divided by a quantity of no dimension, is a distance still, in a unit of
/// its
/// samples' dimension: `sigma(x) / 2` as `0.5 * sigma(x)`; by a quantity of
/// a dimension it is a figure of another axis, and over one of its own
/// dimension a ratio. A mean scaled, multiplied, divided or negated stands
/// at no point of it, `2 * mean(x)`. The absolute value of a mean stands
/// either side of 0, and of a spread, or of one that stands so, is where it
/// was. A conversion leaves it where it stands, as a quantity converted is
/// the same quantity, and `step` converts none into another kind of unit.
/// A shift puts it at none, as no figure of the axis says by how much. A
/// geometric sigma's power is a factor still.
fn on_axis(step: Step, of: &Typed, with: With<'_>) -> Axis {
    let unitless = |unit: &str| quantity::same_dimension(unit, "1") == Ok(true);
    match (step, of.axis) {
        (Step::Scale | Step::Reciprocal, Axis::Distance) => Axis::Distance,
        (Step::Multiply | Step::Divide, Axis::Distance) => match with {
            With::Quantity(unit) if unitless(unit) => Axis::Distance,
            _ => Axis::Off,
        },
        (Step::Absolute, Axis::Point | Axis::Mirrored) => Axis::Mirrored,
        (Step::Absolute, Axis::Distance) => Axis::Distance,
        (Step::Convert, axis) => axis,
        (Step::Raise, Axis::Factor) => Axis::Factor,
        _ => Axis::Off,
    }
}

/// What `step` with `with` gives of `of`'s kind, unit and difference, as
/// `step` says. A geometric statistic takes its list alone, a geometric
/// sigma's power by a number; an arithmetic one is refused what means
/// nothing of its unit's kind, never on a spelling: an absolute
/// temperature takes a shift alone, and a statistic multiplies and divides
/// by a linear quantity alone, shifts by a difference of its unit, or by a
/// number where it is of no dimension, and converts as a quantity converts,
/// into no unit in dB, a level or a compound unit with a logarithmic part
/// (`converted_unit`). Over a quantity of its own dimension it is their
/// ratio, in `1`, and a product or another quotient is in the product or
/// the quotient of their units. A shift makes a spread no longer one, and a
/// spread's negation is refused (`never_negated`); what an operand's value
/// refuses, `signed` says, as only a value has a sign or is zero, and
/// `take` takes the two in their one order.
fn kinds(step: Step, of: &Typed, with: With<'_>) -> Result<Gives, Undefined> {
    let same = || Gives {
        typed: of.clone(),
        unit_of: UnitOf::Own,
        reads: None,
    };
    if step == Step::Raise {
        if !of.operand.geometric() {
            return Err(Undefined::Value(format!(
                "an estimate in {} takes no power: {NOTHING_ELSE}",
                if of.unit.is_empty() {
                    "no unit"
                } else {
                    &of.unit
                },
            )));
        }
        if of.operand != Operand::GeometricSpread {
            return Err(Undefined::Value(geometric_refusal(
                GeometricStep::Power,
                false,
            )));
        }
        return Ok(same());
    }
    if of.operand.geometric() {
        return Err(Undefined::Value(geometric_refusal(
            step.geometric(),
            of.operand == Operand::GeometricSpread,
        )));
    }
    let quantity_unit = || match with {
        With::Quantity(unit) => unit,
        _ => panic!("{step:?} takes a quantity"),
    };
    match step {
        Step::Scale | Step::Reciprocal => {
            takes(of, "scale")?;
            Ok(same())
        }
        Step::Negate => {
            if of.operand == Operand::Spread {
                return Err(Undefined::Value(never_negated("its negation")));
            }
            takes(of, "scale")?;
            Ok(same())
        }
        Step::Absolute => {
            takes(of, "absolute value")?;
            Ok(same())
        }
        Step::Multiply => {
            let unit = quantity_unit();
            linear_with(of, unit, "product with")?;
            Ok(Gives {
                typed: Typed {
                    unit: linear_product(&of.unit, unit)?,
                    ..of.clone()
                },
                unit_of: UnitOf::Both,
                reads: Some(unit.to_string()),
            })
        }
        Step::Divide => {
            let unit = quantity_unit();
            linear_with(of, unit, "quotient by")?;
            let (quotient, unit_of, reads) = if quantity::same_dimension(unit, &of.unit)? {
                ("1".to_string(), UnitOf::Fixed, of.unit.clone())
            } else {
                (
                    linear_quotient(&of.unit, unit)?,
                    UnitOf::Both,
                    unit.to_string(),
                )
            };
            Ok(Gives {
                typed: Typed {
                    unit: quotient,
                    ..of.clone()
                },
                unit_of,
                reads: Some(reads),
            })
        }
        Step::Plus => shift(of, quantity_unit(), false),
        Step::Minus => shift(of, quantity_unit(), true),
        Step::PlusNumber | Step::MinusNumber => {
            let unit = &of.unit;
            if kind(unit)? != "linear" || !quantity::same_dimension(unit, "1")? {
                return Err(Undefined::Type(format!(
                    "an estimate in {unit} shifts by a quantity, not by a number: a number \
                     shifts an estimate of no dimension"
                )));
            }
            Ok(Gives {
                typed: Typed {
                    operand: Operand::Estimate,
                    ..of.clone()
                },
                unit_of: UnitOf::Own,
                reads: Some(unit.clone()),
            })
        }
        Step::Convert => {
            let With::Unit(into) = with else {
                panic!("to(...) takes a unit");
            };
            if let Err(error) = quantity::check_unit(into) {
                return Err(Undefined::Quantity(format!(
                    "to(...) states a value in a unit, and {into:?} is none: {error}"
                )));
            }
            crate::converted_unit(into).map_err(|why| Undefined::Value(why.to_string()))?;
            kind(&of.unit)?;
            if into != of.unit {
                quantity::convert(1.0, &of.unit, into)?;
            }
            Ok(Gives {
                typed: Typed {
                    unit: into.to_string(),
                    ..of.clone()
                },
                unit_of: UnitOf::Fixed,
                reads: None,
            })
        }
        Step::Raise => unreachable!("a power is held above"),
    }
}

/// Refused where an operand's value, `value`, a number's or, in `unit`, a
/// quantity's, makes `step` of a statistic of the kind `of` mean nothing,
/// as only a value has a sign or is zero: a negative one that scales,
/// multiplies or divides a spread, which is never negated
/// (`never_negated`); a divisor of zero, a number's or a quantity's, as
/// Python's `1 / 0.0` raises; and a geometric sigma's power that isn't a
/// positive finite number. The checker holds a value written in place to
/// it, and the core every one, in the order that `take` takes it in.
pub fn signed(step: Step, of: Operand, value: f64, unit: Option<&str>) -> Result<(), Undefined> {
    match step {
        Step::Raise if !(value.is_finite() && value > 0.0) => Err(Undefined::Value(
            geometric_refusal(GeometricStep::NotPositive, true),
        )),
        Step::Scale | Step::Reciprocal | Step::Multiply | Step::Divide
            if of == Operand::Spread && value < 0.0 =>
        {
            let shown = python_format::format_g(value);
            let what = match unit {
                Some(unit) => format!("a negative quantity, {shown} {unit},"),
                None => format!("a negative number, {shown},"),
            };
            Err(Undefined::Value(never_negated(&what)))
        }
        _ => divisor(step, value),
    }
}

/// Refused where `value` is `step`'s divisor, a number's or a quantity's,
/// and zero, of either sign, as Python's `1 / 0.0` raises.
fn divisor(step: Step, value: f64) -> Result<(), Undefined> {
    match step {
        Step::Reciprocal | Step::Divide if value == 0.0 => Err(Undefined::ZeroDivision),
        _ => Ok(()),
    }
}

/// Where a step's refusal stands: of the statistic's kind and the
/// operand's, at the step (`Step`), or of the operand's value alone, at the
/// value (`Value`), where the checker places one written in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Step(Undefined),
    Value(Undefined),
}

impl Fault {
    /// Why, wherever it stands.
    pub fn undefined(self) -> Undefined {
        match self {
            Fault::Step(undefined) | Fault::Value(undefined) => undefined,
        }
    }
}

/// What `step` of `of` gives, with `with`, a quantity's unit where it takes
/// one, and, where it is known, the operand's value `value`, in the one
/// order that both the checker and the core take a step's refusals in: a
/// number's divisor of zero first, as Python's `1 / divisor` raises before
/// anything scales; then what the kinds give or refuse (`step`); then what
/// the value refuses (`signed`), a quantity's divisor of zero after its
/// sign. The checker gives the value of a number or a quantity written in
/// place, and none of any other; the core every value, as it stands, of a
/// quantity in its own unit.
pub fn take(step: Step, of: &Typed, with: With<'_>, value: Option<f64>) -> Result<Gives, Fault> {
    if step == Step::Reciprocal
        && let Some(value) = value
    {
        divisor(step, value).map_err(Fault::Value)?;
    }
    let gives = self::step(step, of, with).map_err(Fault::Step)?;
    if let Some(value) = value {
        let unit = match with {
            With::Quantity(unit) => Some(unit),
            _ => None,
        };
        signed(step, of.operand, value, unit).map_err(Fault::Value)?;
    }
    Ok(gives)
}

/// The guideline on resistors' size, as `ledare.Holds` names it.
pub const RESISTOR_SIZE: &str = "RESISTOR_SIZE";

/// The guideline on a supply's wiring, as `ledare.Holds` names it.
pub const SUPPLY_WIRING: &str = "SUPPLY_WIRING";

/// Refuses a value of the expectation `named`, of the kind `operand` and in
/// `unit`, whose limit holds the guideline `holds`, named as `ledare.Holds`
/// names it, where its kind can't hold it (decisions/signoff.md, "A
/// guideline of the PDK's that only a limit of the block's spec can hold
/// ..."): no geometric spread, a factor, holds one, as sign-off reads a
/// guideline of a standard deviation's bound; one on resistors' size an
/// arithmetic spread alone, `sigma(...)` scaled, multiplied, divided,
/// converted or its absolute value, never shifted, which a mean, a shifted
/// statistic and a plain value aren't; and one on a supply's wiring a value
/// of a voltage's dimension, a sanity check of its unit. The checker holds
/// each value that it types to it, and the core each that it records, which
/// alone holds what only a value shows, a drop below zero.
pub fn holds(named: &str, holds: &str, operand: Operand, unit: &str) -> Result<(), String> {
    if operand == Operand::GeometricSpread {
        return Err(format!(
            "{named} holds {holds}, and a geometric spread, geometric_sigma(...), holds no \
             guideline, as sign-off reads a guideline of a standard deviation's bound, sigma(...)"
        ));
    }
    match holds {
        RESISTOR_SIZE if operand != Operand::Spread => Err(format!(
            "{named} holds resistors' size, which only a spread of Monte Carlo samples holds, a \
             standard deviation's bound, sigma(...), scaled, multiplied, divided, converted or its \
             absolute value, and not shifted"
        )),
        SUPPLY_WIRING if quantity::same_dimension(unit, "V") != Ok(true) => {
            let unit = if unit.is_empty() { "no unit" } else { unit };
            Err(format!(
                "{named} holds a supply's wiring, which only a drop of a supply or ground holds, \
                 in V, and this is in {unit}"
            ))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "arithmetic_tests.rs"]
mod tests;
