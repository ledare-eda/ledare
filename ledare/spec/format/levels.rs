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
//!   number, where every argument is; in whatever unit the call gives it,
//!   its first argument's, a linear one too, which converts the difference
//!   (`found` gives the argument's own node, whose value, in `dB`, the run
//!   gives as the call's), where the call is the whole value, the operand of
//!   `to(...)` or of another `min` or `max`; an operation that reads it in a
//!   linear unit, as a gain, the run refuses (`converted`);
//! - a name where what it names is: a formula, a table's case, a dict by
//!   key's entry and a derived value by their expressions; a measure's
//!   figure, the framework's and a file's field never;
//! - a literal, `q("40 dB")`, never, nor a number of decibels times one,
//!   `20 * log10(x) * q("1 dB")`, a gain; nor a value stated in another
//!   unit, `to(..., "V/V")`, which its writer reads as a gain; nor a power, a
//!   root, a logarithm or an exponential, which give no value in `dB`.
//!
//! A reduction's figure is one as its members are, as its runner and
//! checker read them, each member in the first's unit: a greatest or a
//! least where the member that it gives is one, as itself, its own value in
//! `dB`, as of `min` and `max`, and where it gives none, as of a member that
//! is no number, where every member is; in `dB`, a sum where a member is
//! one, and a peak to peak, a greatest less a least, of levels, `dB` too
//! (`spread_of_levels`); in a linear unit, a sum and a peak to peak take no
//! member that is one, which they would read as a gain, and the run
//! refuses them.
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

/// The node of `expr`, as `checked` types it in the units that the run
/// gives its names, whose own value, in `dB`, is a difference of levels,
/// where `expr` is one: each name that `named` says is one so, and of `min`
/// and `max` the argument that `chosen` gives of the call, or every argument
/// where it gives none. It is `checked` itself where `expr` is in `dB`; of a
/// call of `min` or `max` in another unit, its first argument's, a linear one
/// that the call converts the difference into, the argument's own node, in
/// whose value the run gives the call's.
pub fn found<'c, L>(
    expr: &Expr<L>,
    checked: &'c Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    chosen: &dyn Fn(&Checked<L>) -> Option<usize>,
) -> Option<&'c Checked<L>> {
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
    difference(expr, checked, named, &How::Check(exact)).is_some()
}

/// Of `expr`, as `checked` types it in the units that the run gives its
/// names, a call of `min` or `max` that converts a difference of levels
/// that it gives into another unit than `dB`, its first argument's, and
/// whose value an operation reads as a value of that unit, a gain's, not
/// the whole expression, `to(...)` or another `min` or `max`: where the
/// call stands and why it is refused. Of `named` and `chosen` as `found`
/// reads them.
pub fn converted<'e, L>(
    expr: &'e Expr<L>,
    checked: &Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    chosen: &dyn Fn(&Checked<L>) -> Option<usize>,
) -> Option<(&'e L, String)> {
    read_converted(expr, checked, named, chosen, false)
}

/// `converted` of `expr`, whose value an operation reads as a value of its
/// unit where `read` says.
fn read_converted<'e, L>(
    expr: &'e Expr<L>,
    checked: &Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    chosen: &dyn Fn(&Checked<L>) -> Option<usize>,
    read: bool,
) -> Option<(&'e L, String)> {
    let operands = checked.operands();
    let within = |at: usize, operand: &'e Expr<L>, read: bool| {
        operands
            .get(at)
            .and_then(|typed| read_converted(operand, typed, named, chosen, read))
    };
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => None,
        // `+x` is typed as `x` itself.
        Node::Unary(Unary::Plus, operand) => read_converted(operand, checked, named, chosen, read),
        Node::Unary(Unary::Minus, operand) => within(0, operand, true),
        Node::Convert(operand, _) => within(0, operand, false),
        Node::Binary(_, left, right) => within(0, left, true).or_else(|| match operands.len() {
            2 => within(1, right, true),
            _ => None,
        }),
        Node::Call(function, args) => {
            let several = matches!(function.as_str(), "min" | "max");
            if several
                && read
                && !in_decibels(checked.unit())
                && let Some(own) = found(expr, checked, named, chosen)
            {
                let unit = checked.unit();
                let difference = own.unit();
                return Some((
                    &expr.at,
                    format!(
                        "{function}(...) gives a difference of levels, in {difference}, in {unit}, its first argument's unit, and an operation reads it as a value of {unit}, as a gain: hold the call alone, or state the difference in {unit}, to(..., \"{unit}\")"
                    ),
                ));
            }
            args.iter()
                .enumerate()
                .find_map(|(at, arg)| within(at, arg, !several))
        }
    }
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

/// The node whose own value is the difference of levels that `expr` is,
/// where it is one (`found`).
fn difference<'c, L>(
    expr: &Expr<L>,
    checked: &'c Checked<L>,
    named: &dyn Fn(&[String]) -> bool,
    how: &How<L>,
) -> Option<&'c Checked<L>> {
    let operands = checked.operands();
    let of = |at: usize, operand: &Expr<L>| {
        operands
            .get(at)
            .and_then(|typed| difference(operand, *typed, named, how))
    };
    // `+x` is typed as `x` itself.
    if let Node::Unary(Unary::Plus, operand) = &expr.node {
        return difference(operand, checked, named, how);
    }
    let in_db = in_decibels(checked.unit());
    // A call of `min` or `max` gives its argument's value in its first
    // argument's unit, which may be a linear one that a difference of
    // levels converts into: the argument is one, in its own unit, still.
    if let Node::Call(function, args) = &expr.node
        && matches!(function.as_str(), "min" | "max")
    {
        return match how.chosen(checked) {
            Some(at) => args
                .get(at)
                .and_then(|arg| of(at, arg))
                .map(|own| if in_db { checked } else { own }),
            None => (in_db
                && args
                    .iter()
                    .enumerate()
                    .all(|(at, arg)| of(at, arg).is_some()))
            .then_some(checked),
        };
    }
    if !in_db {
        return None;
    }
    let slope = |at: usize| {
        operands
            .get(at)
            .is_some_and(|typed| quantity::kind(typed.unit()) == Ok("slope"))
    };
    let is = |yes: bool| yes.then_some(checked);
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } => None,
        Node::Name(path) => is(named(path)),
        Node::Unary(Unary::Plus, _) => unreachable!("read above"),
        Node::Unary(Unary::Minus, operand) | Node::Convert(operand, _) => {
            is(of(0, operand).is_some())
        }
        Node::Binary(Binary::Subtract, left, _) => is(how.exact(left)),
        Node::Binary(Binary::Add, left, right) => {
            is(of(0, left).is_some() || (of(1, right).is_some() && how.exact(left)))
        }
        Node::Binary(Binary::Multiply, left, right) => {
            is(slope(0) || slope(1) || of(0, left).is_some() || of(1, right).is_some())
        }
        Node::Binary(Binary::Divide, left, _) => is(of(0, left).is_some()),
        Node::Binary(Binary::Power, _, _) => None,
        Node::Call(function, args) => match function.as_str() {
            "abs" => is(args.first().is_some_and(|arg| of(0, arg).is_some())),
            _ => None,
        },
    }
}

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;
