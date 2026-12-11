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

use bounds::arithmetic::{self, Operand, Step, Typed, With};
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

/// The value of `expr` where it is a number or a quantity written in place,
/// `-3`, `q("-1 mA")`, as it stands, with a quantity's unit: so that what
/// its sign refuses is refused before a run where the tree shows it
/// (`arithmetic::signed`).
fn written(expr: &Expr<Location>) -> Option<(f64, Option<&str>)> {
    match &expr.node {
        Node::Number(value) => Some((*value, None)),
        Node::Quantity { value, unit } => Some((*value, Some(unit.as_str()))),
        Node::Unary(Unary::Minus, operand) => written(operand).map(|(value, unit)| (-value, unit)),
        Node::Unary(Unary::Plus, operand) => written(operand),
        _ => None,
    }
}

/// Where an expression's typing failed, and why, each in the order of its
/// tree.
pub type Refusals = Vec<(Location, String)>;

/// What `expr` is, which reads a statistic of `statistics`, by its path's
/// parts, each what it is (`Typed`; a marker of a statistic, or a derived
/// value that holds one): of each node, of the parts that read no statistic
/// their units, which the quantity crate types of `units`, a number where
/// it reads `numbers` alone (`number`); of each step of a statistic, what
/// the one definition gives (`arithmetic::step`), of a number or a quantity
/// written in place beside it its sign too (`arithmetic::signed`), each
/// refusal at its node, and one of a sign at the value. Every part's units
/// are typed before a node takes them, as the run evaluates them, and a
/// node whose operand fails says nothing more. Of a tree that the quantity
/// crate holds in depth.
pub fn typed(
    expr: &Expr<Location>,
    statistics: &BTreeMap<Vec<String>, Typed>,
    units: &BTreeMap<Vec<String>, String>,
    numbers: &BTreeSet<Vec<String>>,
) -> Result<Typed, Refusals> {
    Walk {
        statistics,
        units,
        numbers,
    }
    .of(expr)
}

/// What `typed` reads an expression by.
struct Walk<'a> {
    statistics: &'a BTreeMap<Vec<String>, Typed>,
    units: &'a BTreeMap<Vec<String>, String>,
    numbers: &'a BTreeSet<Vec<String>>,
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

    fn of(&self, expr: &Expr<Location>) -> Result<Typed, Refusals> {
        let at = |why: String| vec![(expr.at, why)];
        if !self.reads(expr) {
            let checked = check(expr, self.units).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| (error.at, error.message))
                    .collect::<Refusals>()
            })?;
            return Ok(Typed {
                operand: if number(expr, self.numbers) {
                    Operand::Number
                } else {
                    Operand::Quantity
                },
                unit: checked.unit().to_string(),
                difference: false,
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
                let step = arithmetic::binary(*op, left.operand, right.operand).map_err(at)?;
                if left.operand.estimated() {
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
                let operands: Vec<Operand> = found.iter().map(|arg| arg.operand).collect();
                let step = arithmetic::call(function, &operands).map_err(at)?;
                self.step(expr, step, &found[0], None)
            }
            Node::Convert(operand, unit) => {
                let found = self.of(operand)?;
                arithmetic::step(Step::Convert, &found, With::Unit(unit))
                    .map(|gives| gives.typed)
                    .map_err(|why| at(why.to_string()))
            }
            Node::Number(_) | Node::Quantity { .. } => unreachable!("it reads a statistic"),
        }
    }

    /// What `step` of `of`, beside `other`, typed and as written, gives at
    /// `expr`; a refusal of the value written in place beside it at that
    /// value.
    fn step(
        &self,
        expr: &Expr<Location>,
        step: Step,
        of: &Typed,
        other: Option<(&Typed, &Expr<Location>)>,
    ) -> Result<Typed, Refusals> {
        let with = match (step, other) {
            (Step::Multiply | Step::Divide | Step::Plus | Step::Minus, Some((other, _))) => {
                With::Quantity(&other.unit)
            }
            (_, Some(_)) => With::Number,
            (_, None) => With::Nothing,
        };
        let gives =
            arithmetic::step(step, of, with).map_err(|why| vec![(expr.at, why.to_string())])?;
        if let Some((_, other_expr)) = other
            && let Some((value, unit)) = written(other_expr)
        {
            arithmetic::signed(step, of.operand, value, unit)
                .map_err(|why| vec![(other_expr.at, why.to_string())])?;
        }
        Ok(gives.typed)
    }
}
