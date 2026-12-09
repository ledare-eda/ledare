// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether a value in `dB` that an expression computes is a difference of
//! levels, which an expectation holds to a limit in `dB` alone, never
//! converted as a gain would be (decisions/specs.md, "A computed value in
//! `dB` is a difference of levels where its expression makes one, ..."):
//! `to(a, "dBV") - to(b, "dBV")` held to a limit in V/V would read 0 dB as
//! 1 V/V. The expectation core refuses one so held
//! (ledare/spec/recording.rs), as it refuses a spread of levels, a statistic
//! that is a difference (`Estimate.difference`).
//!
//! A value is one where it is in `dB`, the level of a ratio, and its
//! expression makes it one:
//!
//! - a subtraction in `dB` is one: a level less a value of its dimension,
//!   `dBV - dBV`, and `dB - dB`;
//! - a slope times its denominator's dimension is one, `0.02 dB/K * 100 K`,
//!   as a slope's numerator is a difference;
//! - a sum is one where either operand is; a negation, an absolute value
//!   and `to(..., "dB")` where their operand is; a product of one and a
//!   dimensionless value, a number or a `%`, either way, and a quotient of
//!   one by such a value, where it is;
//! - of `min` and `max`, where the argument whose value the call gives is,
//!   the first of those that tie, and where none is, as of a value that is no
//!   number, where every argument is;
//! - a name where what it names is: a formula, a table's case, a dict by
//!   key's entry and a derived value by their expressions; a measure's
//!   figure, the framework's and a file's field never;
//! - a literal, `q("40 dB")`, never, nor a number of decibels times one,
//!   `20 * log10(x) * q("1 dB")`, a gain; nor a value stated in another
//!   unit, `to(..., "V/V")`, which its writer reads as a gain; nor a power, a
//!   root, a logarithm or an exponential, which give no value in `dB`.
//!
//! A reduction's figure is one as its members are, as its runner and
//! checker read them: a sum where a member is one; a greatest or a least
//! where the member that it gives is one, and where it gives none, as of a
//! member that is no number, where every member is; a peak to peak, a
//! greatest less a least, where its members are levels, `dB` too
//! (`spread_of_levels`).
//!
//! The runner reads it so of each value that it computes (`found`), in the
//! units that the run gives its names. The checker reads it of an
//! expression's typing (`certain`) where it is one for every unit that the
//! run could give a name that it doesn't give in its typed unit, a file's
//! field or a swept axis: the same rules, but of `min` and `max` where
//! every argument is one, and of a subtraction, and of a sum by its right
//! operand, where the run gives the left operand in its typed unit
//! (`exact`), which keeps it in `dB` or a level.

use quantity::evaluator::{Binary, Checked, Expr, Node, Unary};

/// Whether a value in `unit` is in `dB`, the level of a ratio, a
/// difference of levels where an expression makes it one (the evaluator's
/// difference of levels): not a level of a reference, `dBm`, nor a density,
/// `dB/Hz`.
pub fn in_decibels(unit: &str) -> bool {
    quantity::kind(unit) == Ok("level")
        && quantity::difference_unit(unit)
            .is_ok_and(|difference| quantity::same_dimension(unit, &difference) == Ok(true))
}

/// Whether a spread of values in `unit`, the greatest less the least,
/// `peak_to_peak(...)`, is a difference of levels: of levels, `dB` too,
/// whose differences are in `dB`.
pub fn spread_of_levels(unit: &str) -> bool {
    quantity::kind(unit) == Ok("level")
}

/// Whether `expr`, as `checked` types it in the units that the run gives
/// its names, is a difference of levels: each name that `named` says is one
/// so, and of `min` and `max` the argument that `chosen` gives of the call,
/// or every argument where it gives none.
pub fn found<L>(
    expr: &Expr<L>,
    checked: &Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    chosen: &dyn Fn(&Checked<L>) -> Option<usize>,
) -> bool {
    difference(expr, checked, named, &How::Run(chosen))
}

/// Whether `expr`, as a check types it, `checked`, is a difference of
/// levels for every unit that the run could give its names: each name
/// that `named` says is certainly one so, of `min` and `max` every
/// argument, and of a subtraction, and of a sum by its right operand,
/// where `exact` says that the run gives the left operand in its typed
/// unit.
pub fn certain<L>(
    expr: &Expr<L>,
    checked: &Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    exact: &dyn Fn(&Expr<L>) -> bool,
) -> bool {
    difference(expr, checked, named, &How::Check(exact))
}

/// What a reading knows beside an expression's units: at a run, the
/// argument that a call of `min` or `max` gives; at a check, which operands
/// the run gives in their typed units.
enum How<'a, L> {
    Run(&'a dyn Fn(&Checked<L>) -> Option<usize>),
    Check(&'a dyn Fn(&Expr<L>) -> bool),
}

impl<L> How<'_, L> {
    /// Whether the run gives `expr` in its typed unit: always of a run's.
    fn exact(&self, expr: &Expr<L>) -> bool {
        match self {
            How::Run(_) => true,
            How::Check(exact) => exact(expr),
        }
    }

    /// The argument that `call`, of `min` or `max`, gives: none of a
    /// check's, which reads every argument.
    fn chosen(&self, call: &Checked<L>) -> Option<usize> {
        match self {
            How::Run(chosen) => chosen(call),
            How::Check(_) => None,
        }
    }
}

fn difference<L>(
    expr: &Expr<L>,
    checked: &Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    how: &How<L>,
) -> bool {
    if !in_decibels(checked.unit()) {
        return false;
    }
    let operands = checked.operands();
    let of = |at: usize, operand: &Expr<L>| {
        operands
            .get(at)
            .is_some_and(|typed| difference(operand, typed, named, how))
    };
    let slope = |at: usize| {
        operands
            .get(at)
            .is_some_and(|typed| quantity::kind(typed.unit()) == Ok("slope"))
    };
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } => false,
        Node::Name(path) => named(path),
        // `+x` is typed as `x` itself.
        Node::Unary(Unary::Plus, operand) => difference(operand, checked, named, how),
        Node::Unary(Unary::Minus, operand) | Node::Convert(operand, _) => of(0, operand),
        Node::Binary(Binary::Subtract, left, _) => how.exact(left),
        Node::Binary(Binary::Add, left, right) => of(0, left) || (of(1, right) && how.exact(left)),
        Node::Binary(Binary::Multiply, left, right) => {
            slope(0) || slope(1) || of(0, left) || of(1, right)
        }
        Node::Binary(Binary::Divide, left, _) => of(0, left),
        Node::Binary(Binary::Power, _, _) => false,
        Node::Call(function, args) => match function.as_str() {
            "abs" => args.first().is_some_and(|arg| of(0, arg)),
            "min" | "max" => match how.chosen(checked) {
                Some(at) => args.get(at).is_some_and(|arg| of(at, arg)),
                None => args.iter().enumerate().all(|(at, arg)| of(at, arg)),
            },
            _ => false,
        },
    }
}

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;
