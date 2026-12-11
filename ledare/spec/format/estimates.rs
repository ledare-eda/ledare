// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec's expressions of Monte Carlo statistics, as spec.py's `Estimate`
//! combines one with Python's numbers and quantities (decisions/specs.md,
//! "An expression of a Monte Carlo statistic is the estimate's arithmetic,
//! ..."): which operands of an expression are numbers, quantities,
//! estimates in their units, or estimates of a number, whose unit a
//! division by a quantity cleared; which step of the estimate each operator
//! takes of them, as Python's operators choose `Estimate`'s methods; and
//! what each step gives. The checker refuses what Python raised before
//! anything simulates; the runner takes each step as the expectation core's
//! estimate does (ledare/spec/estimates.rs), which refuses in its words
//! what means nothing of an estimate's unit, so that both read an
//! expression alike. A
//! number is one written, a figure of a number's field or the condition's
//! supply scale, as Python reads a float, and arithmetic of numbers
//! alone, but a conversion between a ratio and dB; a quantity is any other
//! value, of the unit `1` too, or of a ratio of like units, which is of
//! `1`'s dimension, as like units cancel, and which its unit can't tell from
//! a number: the analysis reads the tree, never a unit. A sensitivity to a
//! gradient is a quantity, as `Sensitivity.worst` is. A geometric statistic,
//! of the samples' logarithms, is an estimate of a kind of its own, whose
//! arithmetic is a list of its own that the core holds alike
//! (decisions/specs.md, "A geometric statistic is the mean or the standard
//! deviation of its samples' logarithms, ..."): a geometric sigma's power by
//! a positive number, `geometric_sigma(x) ** 3`, which is one still, and
//! nothing else of either, each other step refused in the words that the
//! core's refusal shares (`bounds::geometric_refusal`). A later step that
//! widens the arithmetic statistics' list keeps this one.

use std::collections::{BTreeMap, BTreeSet};

use bounds::{GeometricStep, geometric_refusal};
use quantity::evaluator::{Binary, DECIBEL_CONVERSIONS, Expr, Node, Unary};
use quantity_from_python::Location;

/// What an operand of an expression is, to the estimate's arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Number,
    Quantity,
    /// A statistic of Monte Carlo samples, in its unit.
    Estimate,
    /// An estimate of a number, whose unit a division by a quantity
    /// cleared, which `to(...)` states (`Estimate.stated`).
    OfNumber,
    /// A geometric mean, `geometric_mean(...)`, in its samples' unit, which
    /// takes no arithmetic.
    GeometricMean,
    /// A geometric sigma, `geometric_sigma(...)`, a factor, raised or not,
    /// which takes a power by a positive number alone.
    GeometricSpread,
}

impl Operand {
    /// Whether it is an estimate, of its unit, of a number or a geometric
    /// one.
    pub fn estimated(self) -> bool {
        matches!(
            self,
            Operand::Estimate
                | Operand::OfNumber
                | Operand::GeometricMean
                | Operand::GeometricSpread
        )
    }

    /// Whether it is a geometric statistic, whose arithmetic is its own.
    pub fn geometric(self) -> bool {
        matches!(self, Operand::GeometricMean | Operand::GeometricSpread)
    }

    /// What a statistic of the function `name` is: a geometric mean or
    /// spread, else an arithmetic estimate.
    pub fn of_statistic(name: &str) -> Operand {
        match name {
            bounds::GEOMETRIC_MEAN => Operand::GeometricMean,
            bounds::GEOMETRIC_SIGMA => Operand::GeometricSpread,
            _ => Operand::Estimate,
        }
    }
}

/// What an operator does of an estimate, as spec.py's `Estimate` does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Times a number, either side (`__mul__`, `__rmul__`).
    Scale,
    /// Over a number, as times its reciprocal (`__truediv__`).
    Reciprocal,
    /// Over a quantity (`divided`).
    Divide,
    /// Plus a quantity, either side (`plus`, `__radd__`).
    Plus,
    /// Plus a number, either side (`plus_number`).
    PlusNumber,
    /// Less a quantity (`minus`).
    Minus,
    /// Less a number, as plus its negative (`__sub__`).
    MinusNumber,
    /// Negated, as times -1 (`__neg__`).
    Negate,
    /// `abs` (`__abs__`).
    Absolute,
    /// `to(estimate, "unit")`, its unit stated (`stated`).
    State,
    /// A geometric sigma to a number's power (`raised`), which the run
    /// holds positive.
    Raise,
}

impl Step {
    /// The step of a geometric statistic's refusal that it is.
    fn geometric(self) -> GeometricStep {
        match self {
            Step::Scale | Step::Reciprocal => GeometricStep::Scale,
            Step::Divide => GeometricStep::Product,
            Step::Plus | Step::PlusNumber | Step::Minus | Step::MinusNumber => GeometricStep::Shift,
            Step::Negate => GeometricStep::Negate,
            Step::Absolute => GeometricStep::Absolute,
            Step::State => GeometricStep::State,
            Step::Raise => GeometricStep::Power,
        }
    }
}

/// What an operator takes of an estimate, none of the others' meaning.
pub const NOTHING_ELSE: &str = "an estimate scales by a number, divides by a number or a quantity, shifts by either, takes its absolute value, and of a number states its unit, to(..., \"<unit>\"): nothing else of it means anything";

/// Why a quantity scales no estimate, spec.py's `Estimate.__mul__`'s words.
pub const BY_HAND: &str = "an estimate scales by a number; no arithmetic carries units, so a product with a quantity is made by hand where the spec computes it";

/// What `step` gives of `estimate`, of a unit or of a number; or why it
/// means nothing of it, as the expectation core refuses it.
pub fn gives(step: Step, estimate: Operand) -> Result<Operand, String> {
    if estimate.geometric() {
        return match (step, estimate) {
            (Step::Raise, Operand::GeometricSpread) => Ok(Operand::GeometricSpread),
            _ => Err(geometric_refusal(
                step.geometric(),
                estimate == Operand::GeometricSpread,
            )),
        };
    }
    let of_number = estimate == Operand::OfNumber;
    let given = match step {
        Step::Scale | Step::Reciprocal | Step::Negate | Step::Absolute => estimate,
        Step::Divide if of_number => {
            return Err("an estimate of a number divides by a number: state its unit first, to(..., \"<unit>\"), then divide it by a quantity".to_string());
        }
        Step::Divide => Operand::OfNumber,
        Step::Plus | Step::Minus if of_number => {
            return Err("an estimate of a number shifts by a number, not by a quantity: state its unit first, to(..., \"<unit>\")".to_string());
        }
        Step::Plus | Step::Minus => Operand::Estimate,
        Step::PlusNumber | Step::MinusNumber if of_number => Operand::OfNumber,
        Step::PlusNumber | Step::MinusNumber => {
            return Err("an estimate in a unit shifts by a quantity, not by a number".to_string());
        }
        Step::State if of_number => Operand::Estimate,
        Step::State => {
            return Err("to(...) of an estimate states the unit of an estimate of a number, which a division by a quantity leaves, and this one is in its unit".to_string());
        }
        Step::Raise => return Err(NOTHING_ELSE.to_string()),
    };
    Ok(given)
}

/// The step that `op` takes of `left` and `right` where one is a geometric
/// statistic, which its list says: a geometric sigma to a number's power;
/// or why it takes none, in the words that end with the list.
fn geometric_binary(op: Binary, left: Operand, right: Operand) -> Result<(Step, Operand), String> {
    use Operand::{GeometricSpread, Number};
    let (estimate, other) = if left.geometric() {
        (left, right)
    } else {
        (right, left)
    };
    let spread = estimate == GeometricSpread;
    let step = match (op, left, right) {
        (Binary::Power, GeometricSpread, Number) => return Ok((Step::Raise, GeometricSpread)),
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

/// The step that `op` takes of `left` and `right`, one of them an estimate,
/// as Python's operators choose `Estimate`'s methods, and that estimate; or
/// why none means anything, as Python raises a TypeError.
pub fn binary(op: Binary, left: Operand, right: Operand) -> Result<(Step, Operand), String> {
    use Operand::{Number, Quantity};
    if left.geometric() || right.geometric() {
        return geometric_binary(op, left, right);
    }
    Ok(match (op, left, right) {
        (Binary::Multiply, e, Number) | (Binary::Multiply, Number, e) if e.estimated() => {
            (Step::Scale, e)
        }
        (Binary::Multiply, e, Quantity) | (Binary::Multiply, Quantity, e) if e.estimated() => {
            return Err(BY_HAND.to_string());
        }
        (Binary::Divide, e, Number) if e.estimated() => (Step::Reciprocal, e),
        (Binary::Divide, e, Quantity) if e.estimated() => (Step::Divide, e),
        (Binary::Add, e, Number) | (Binary::Add, Number, e) if e.estimated() => {
            (Step::PlusNumber, e)
        }
        (Binary::Add, e, Quantity) | (Binary::Add, Quantity, e) if e.estimated() => (Step::Plus, e),
        (Binary::Subtract, e, Number) if e.estimated() => (Step::MinusNumber, e),
        (Binary::Subtract, e, Quantity) if e.estimated() => (Step::Minus, e),
        _ => return Err(NOTHING_ELSE.to_string()),
    })
}

/// The step that `op` takes of an estimate.
pub fn unary(op: Unary) -> Result<Step, String> {
    match op {
        Unary::Minus => Ok(Step::Negate),
        Unary::Plus => Err(NOTHING_ELSE.to_string()),
    }
}

/// The step that a call of `function` takes of `args`, one an estimate.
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

/// What an expression is, and where a division by a quantity made it an
/// estimate of a number, where it is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Analysis {
    pub operand: Operand,
    pub cleared: Option<Location>,
}

/// What `expr` is: of its names, those of `estimates` (Monte Carlo
/// statistics' markers) arithmetic estimates and those of `numbers`
/// numbers, by their paths' parts; or where an operator first takes what
/// means nothing of an estimate, and why (`analysis_of`).
pub fn analysis(
    expr: &Expr<Location>,
    estimates: &BTreeSet<Vec<String>>,
    numbers: &BTreeSet<Vec<String>>,
) -> Result<Analysis, (Location, String)> {
    let estimates: BTreeMap<Vec<String>, Operand> = estimates
        .iter()
        .map(|path| (path.clone(), Operand::Estimate))
        .collect();
    analysis_of(expr, &estimates, numbers)
}

/// Whether `expr` is a number written in place that isn't positive and
/// finite, `0`, `-3`, as a geometric sigma's power may not be, which the
/// checker refuses before a run; the run refuses any other.
fn not_positive(expr: &Expr<Location>) -> bool {
    match &expr.node {
        Node::Number(value) => !(value.is_finite() && *value > 0.0),
        Node::Unary(Unary::Minus, operand) => matches!(operand.node, Node::Number(_)),
        _ => false,
    }
}

/// What `expr` is: of its names, those of `estimates` (Monte Carlo
/// statistics' markers, and derived values that hold one) estimates of the
/// kind that each says, and those of `numbers` numbers, by their paths'
/// parts; or where an operator first takes what means nothing of an
/// estimate, and why. Of a tree that the quantity crate checked, whose depth
/// it bounds.
pub fn analysis_of(
    expr: &Expr<Location>,
    estimates: &BTreeMap<Vec<String>, Operand>,
    numbers: &BTreeSet<Vec<String>>,
) -> Result<Analysis, (Location, String)> {
    let of = |operand: &Expr<Location>| analysis_of(operand, estimates, numbers);
    let plain = |operand: Operand| {
        Ok(Analysis {
            operand,
            cleared: None,
        })
    };
    let stepped = |step: Result<Step, String>, estimate: Operand, cleared: Option<Location>| {
        let step = step.map_err(|why| (expr.at, why))?;
        let operand = gives(step, estimate).map_err(|why| (expr.at, why))?;
        let cleared = match (step, operand) {
            (Step::Divide, _) => Some(expr.at),
            (_, Operand::OfNumber) => cleared,
            _ => None,
        };
        Ok(Analysis { operand, cleared })
    };
    match &expr.node {
        Node::Number(_) => plain(Operand::Number),
        Node::Quantity { .. } => plain(Operand::Quantity),
        Node::Name(path) => {
            if let Some(estimate) = estimates.get(path) {
                plain(*estimate)
            } else if numbers.contains(path) {
                plain(Operand::Number)
            } else {
                plain(Operand::Quantity)
            }
        }
        Node::Unary(op, operand) => {
            let found = of(operand)?;
            if found.operand.estimated() {
                stepped(unary(*op), found.operand, found.cleared)
            } else {
                Ok(found)
            }
        }
        Node::Binary(op, left_expr, right_expr) => {
            let (left, right) = (of(left_expr)?, of(right_expr)?);
            if *op == Binary::Power
                && left.operand == Operand::GeometricSpread
                && right.operand == Operand::Number
                && not_positive(right_expr)
            {
                return Err((
                    right_expr.at,
                    geometric_refusal(GeometricStep::NotPositive, true),
                ));
            }
            if left.operand.estimated() || right.operand.estimated() {
                let cleared = left.cleared.or(right.cleared);
                match binary(*op, left.operand, right.operand) {
                    Ok((step, estimate)) => stepped(Ok(step), estimate, cleared),
                    Err(why) => Err((expr.at, why)),
                }
            } else if left.operand == Operand::Number && right.operand == Operand::Number {
                plain(Operand::Number)
            } else {
                plain(Operand::Quantity)
            }
        }
        Node::Call(function, args) => {
            let found = args.iter().map(of).collect::<Result<Vec<_>, _>>()?;
            let operands: Vec<Operand> = found.iter().map(|arg| arg.operand).collect();
            if let Some(estimate) = operands.iter().find(|operand| operand.estimated()) {
                let cleared = found.iter().find_map(|arg| arg.cleared);
                stepped(call(function, &operands), *estimate, cleared)
            } else if DECIBEL_CONVERSIONS.contains(&function.as_str()) {
                // A conversion's value is a quantity, in dB or in 1, of a
                // number too, as `to(...)`'s is.
                plain(Operand::Quantity)
            } else if operands.iter().all(|operand| *operand == Operand::Number) {
                plain(Operand::Number)
            } else {
                plain(Operand::Quantity)
            }
        }
        Node::Convert(operand, unit) => {
            let found = of(operand)?;
            if found.operand.estimated() {
                // A unit that an estimate of a number states is linear, as
                // the core's `stated` holds it (`bounds::stated_unit`).
                if found.operand == Operand::OfNumber
                    && let Err(why) = bounds::stated_unit(unit)
                {
                    return Err((expr.at, why.to_string()));
                }
                stepped(Ok(Step::State), found.operand, found.cleared)
            } else {
                plain(Operand::Quantity)
            }
        }
    }
}
