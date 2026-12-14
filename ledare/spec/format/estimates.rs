// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec's expressions of Monte Carlo statistics, as the checker types
//! them (decisions/specs.md, "An expression of a Monte Carlo statistic is
//! the estimate's arithmetic, ..." and "A statistic's arithmetic is defined
//! once, ..."): which operands of an expression are numbers, as Python
//! reads a float (`number`); and, of an expression that reads a statistic,
//! what it is, its kind, its unit and whether it is a difference, or where
//! an operator first takes what means nothing of it, and why (`typed`).
//! What each operator takes of a statistic, and what each step gives or
//! refuses, is the one definition that the expectation core calls too
//! (`bounds::arithmetic`), so that the checker refuses before anything
//! simulates what the run would refuse, in its words, and types what the
//! run gives in its unit: this module walks the tree and gives each step
//! what the tree shows of its operand, its kind, its unit, which the
//! quantity crate types of a part of the expression that reads no
//! statistic, and the value of a number or a quantity written in place,
//! whose sign alone can be known before the run. A number is one written,
//! a figure of a number's field or the condition's supply scale, as Python
//! reads a float, and arithmetic of numbers alone, but a conversion between
//! a ratio and dB; a quantity is any other value, of the unit `1` too, or
//! of a ratio of like units, which is of `1`'s dimension, as like units
//! cancel, and which its unit can't tell from a number: whether a value is
//! a number is read from the tree, never from a unit. A sensitivity to a
//! gradient is a quantity, as `Sensitivity.worst` is.

use std::collections::{BTreeMap, BTreeSet};

use bounds::arithmetic::{self, Axis, Fault, Gives, Operand, Step, Typed, With};
use quantity::evaluator::{DECIBEL_CONVERSIONS, Expr, Node, Unary, check};
use quantity_from_python::Location;

/// Whether `expr`, which reads no statistic, is a number: a number
/// written, a name of `numbers`, by its path's parts, and arithmetic and
/// calls of numbers alone, but a conversion between a ratio and dB, whose
/// value is a quantity, in dB or in 1, as `to(...)`'s is.
pub fn number(expr: &Expr<Location>, numbers: &BTreeSet<Vec<String>>) -> bool {
    match &expr.node {
        Node::Number(_) => true,
        Node::Quantity { .. } | Node::Convert(..) => false,
        Node::Name(path) => numbers.contains(path),
        Node::Unary(_, operand) => number(operand, numbers),
        Node::Binary(_, left, right) => number(left, numbers) && number(right, numbers),
        Node::Call(function, args) => {
            !DECIBEL_CONVERSIONS.contains(&function.as_str())
                && args.iter().all(|arg| number(arg, numbers))
        }
    }
}

/// Whether the run gives `expr`, which reads no statistic, in the unit
/// that the checker types it in, across every condition: where every leaf
/// outside `to(..., "<unit>")` and a conversion between a ratio and dB is
/// exact, a literal or a name that `fixed` says is, a constant, a number,
/// the condition's own figure, a single-unit fixed table, or a measure's
/// result's non-length figure, as the checker gives them.
pub fn expression_exact(expr: &Expr<Location>, fixed: &BTreeMap<Vec<String>, bool>) -> bool {
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } | Node::Convert(_, _) => true,
        Node::Call(name, _) if DECIBEL_CONVERSIONS.contains(&name.as_str()) => true,
        Node::Name(path) => fixed.get(path).copied().unwrap_or(false),
        Node::Unary(_, operand) => expression_exact(operand, fixed),
        Node::Binary(_, left, right) => {
            expression_exact(left, fixed) && expression_exact(right, fixed)
        }
        Node::Call(_, args) => args.iter().all(|arg| expression_exact(arg, fixed)),
    }
}

/// The value of `expr` where it is a number or a quantity written in place,
/// `-3`, `q("-1 mA")`, `0`, as it stands: so that what its value refuses,
/// its sign or a divisor of zero, is refused before a run where the tree
/// shows it (`arithmetic::signed`).
fn written(expr: &Expr<Location>) -> Option<f64> {
    match &expr.node {
        Node::Number(value) | Node::Quantity { value, .. } => Some(*value),
        Node::Unary(Unary::Minus, operand) => written(operand).map(|value| -value),
        Node::Unary(Unary::Plus, operand) => written(operand),
        _ => None,
    }
}

/// Where an expression's typing failed, and why, each in the order of its
/// tree.
pub type Refusals = Vec<(Location, String)>;

/// What a statistic is to the checker: what its arithmetic gives
/// (`Typed`), and whether the run gives it in that unit (`exact`), as the
/// checker's `fixed` says of a quantity, where it knows its operands' units
/// so: else the run's is of the same dimension, as a statistic over a
/// requirement declared in `ohm` and stated in `mohm` is in `V/ohm` to the
/// checker and `V/mohm` to the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub typed: Typed,
    pub exact: bool,
}

/// What `expr` is, which reads a statistic of `statistics`, by its path's
/// parts, each what it is (`Found`; a marker of a statistic, or a derived
/// value that holds one): of each node, of the parts that read no statistic
/// their units, which the quantity crate types of `units`, a number where
/// it reads `numbers` alone (`number`), exact where `fixed` makes it
/// (`expression_exact`); of each step of a statistic, what the one
/// definition gives and refuses, of a number or a quantity written in place
/// beside it its value too, in the one order of both (`arithmetic::take`),
/// each refusal at its node, and one of a value at the value, and its unit
/// exact as what it is made of is (`arithmetic::UnitOf`). Every part's
/// units are typed before a node takes them, as the run evaluates them, and
/// a node whose operand fails says nothing more. Of a tree that the
/// quantity crate holds in depth.
pub fn typed(
    expr: &Expr<Location>,
    statistics: &BTreeMap<Vec<String>, Found>,
    units: &BTreeMap<Vec<String>, String>,
    numbers: &BTreeSet<Vec<String>>,
    fixed: &BTreeMap<Vec<String>, bool>,
) -> Result<Found, Refusals> {
    Walk {
        statistics,
        units,
        numbers,
        fixed,
    }
    .of(expr)
}

/// What `typed` reads an expression by.
struct Walk<'a> {
    statistics: &'a BTreeMap<Vec<String>, Found>,
    units: &'a BTreeMap<Vec<String>, String>,
    numbers: &'a BTreeSet<Vec<String>>,
    fixed: &'a BTreeMap<Vec<String>, bool>,
}

impl Walk<'_> {
    /// Whether `expr` reads a statistic.
    fn reads(&self, expr: &Expr<Location>) -> bool {
        match &expr.node {
            Node::Name(path) => self.statistics.contains_key(path),
            Node::Unary(_, operand) | Node::Convert(operand, _) => self.reads(operand),
            Node::Binary(_, left, right) => self.reads(left) || self.reads(right),
            Node::Call(_, args) => args.iter().any(|arg| self.reads(arg)),
            Node::Number(_) | Node::Quantity { .. } => false,
        }
    }

    fn of(&self, expr: &Expr<Location>) -> Result<Found, Refusals> {
        let at = |why: String| vec![(expr.at, why)];
        if !self.reads(expr) {
            let checked = check(expr, self.units).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| (error.at, error.message))
                    .collect::<Refusals>()
            })?;
            return Ok(Found {
                typed: Typed {
                    operand: if number(expr, self.numbers) {
                        Operand::Number
                    } else {
                        Operand::Quantity
                    },
                    unit: checked.unit().to_string(),
                    difference: false,
                    axis: Axis::Off,
                    decibels: checked.decibels(),
                },
                exact: expression_exact(expr, self.fixed),
            });
        }
        match &expr.node {
            Node::Name(path) => Ok(self.statistics[path].clone()),
            Node::Unary(op, operand) => {
                let found = self.of(operand)?;
                let step = arithmetic::unary(*op).map_err(at)?;
                self.step(expr, step, &found, None)
            }
            Node::Binary(op, left_expr, right_expr) => {
                let (left, right) = match (self.of(left_expr), self.of(right_expr)) {
                    (Ok(left), Ok(right)) => (left, right),
                    (Err(mut left), Err(right)) => {
                        left.extend(right);
                        return Err(left);
                    }
                    (Err(refused), _) | (_, Err(refused)) => return Err(refused),
                };
                let step =
                    arithmetic::binary(*op, left.typed.operand, right.typed.operand).map_err(at)?;
                if left.typed.operand.estimated() {
                    self.step(expr, step, &left, Some((&right, right_expr)))
                } else {
                    self.step(expr, step, &right, Some((&left, left_expr)))
                }
            }
            Node::Call(function, args) => {
                let mut found = Vec::new();
                let mut refused = Refusals::new();
                for arg in args {
                    match self.of(arg) {
                        Ok(typed) => found.push(typed),
                        Err(why) => refused.extend(why),
                    }
                }
                if !refused.is_empty() {
                    return Err(refused);
                }
                let operands: Vec<Operand> = found.iter().map(|arg| arg.typed.operand).collect();
                let step = arithmetic::call(function, &operands).map_err(at)?;
                self.step(expr, step, &found[0], None)
            }
            Node::Convert(operand, unit) => {
                let found = self.of(operand)?;
                let with = With::Unit(unit);
                self.given(
                    expr,
                    &found,
                    None,
                    arithmetic::take(Step::Convert, &found.typed, with, None),
                )
            }
            Node::Number(_) | Node::Quantity { .. } => unreachable!("it reads a statistic"),
        }
    }

    /// What `step` of `of`, beside `other`, typed and as written, gives at
    /// `expr`: of a number or a quantity written in place beside it, its
    /// value too.
    fn step(
        &self,
        expr: &Expr<Location>,
        step: Step,
        of: &Found,
        other: Option<(&Found, &Expr<Location>)>,
    ) -> Result<Found, Refusals> {
        let with = match (step, other) {
            (Step::Multiply | Step::Divide | Step::Plus | Step::Minus, Some((other, _))) => {
                With::Quantity(&other.typed.unit)
            }
            (_, Some(_)) => With::Number,
            (_, None) => With::Nothing,
        };
        let value = other.and_then(|(_, other_expr)| written(other_expr));
        let taken = arithmetic::take(step, &of.typed, with, value);
        self.given(expr, of, other, taken)
    }

    /// What `taken`, the step at `expr` of `of` beside `other`, gives: its
    /// statistic, exact as its unit is made of exact units, or its refusal,
    /// at `expr`, or at `other` where its value refused it.
    fn given(
        &self,
        expr: &Expr<Location>,
        of: &Found,
        other: Option<(&Found, &Expr<Location>)>,
        taken: Result<Gives, Fault>,
    ) -> Result<Found, Refusals> {
        match taken {
            Ok(gives) => Ok(Found {
                exact: gives
                    .unit_of
                    .exact(of.exact, other.is_some_and(|(other, _)| other.exact)),
                typed: gives.typed,
            }),
            Err(Fault::Step(why)) => Err(vec![(expr.at, why.to_string())]),
            Err(Fault::Value(why)) => {
                let at = other.map_or(expr.at, |(_, other_expr)| other_expr.at);
                Err(vec![(at, why.to_string())])
            }
        }
    }
}
