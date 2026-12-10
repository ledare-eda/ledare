// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expressions of quantities (decisions/specs.md, "Quantities and units"): a
//! tree of numbers, quantities, names, operators and calls, which the parser
//! of a file that holds expressions builds, as a spec's limits will be
//! written, `0.95 * vdd` or `requirements.load * vdd ** 2`. The crate has no
//! parser of expressions: a format's parser builds the tree, with the
//! locations that it reports errors at, as `//ledare/quantity:from_python`
//! converts Ruff's tree of Python's expression syntax.
//!
//! Two steps. `check` types a tree against the units of its names, before
//! anything is evaluated: it gives a `Checked` tree, each node's unit
//! resolved and the conversions that its operators need, or every error that
//! the tree has, each with the units and locations of the operands that it
//! names. `evaluate` takes a `Checked` tree alone and the values of its
//! names, and fails only where a value is out of an operation's domain (a
//! logarithm of 0, a negative value as a level), where a result isn't finite,
//! or where its scope lacks a name's value or gives one that doesn't convert
//! to the unit that the name was checked in. The one value that isn't finite
//! and is given is -inf dB, of a ratio of 0 (below).
//!
//! What arithmetic means depends on each operand's kind:
//!
//! - **Linear** values, as `V`, `K`, `V/V` and `1`: `+` and `-` take one
//!   dimension and give the left operand's unit, the right one converted
//!   into it; `*` and `/` combine units as expressions, as the crate's
//!   `product` and `quotient` do, without reducing them (`A*ohm`, `V/V`); a
//!   number, in `1`, scales a value without changing its unit.
//! - **Levels** of a reference, as `dBm`, `dBV` and `dBm/Hz`, and the
//!   **absolute temperature** `degC`: each shifts by a difference of its
//!   unit (`dBm + dB` is in dBm, `degC + K` in degC), and less a value of its
//!   dimension is a difference (`dBm - dBm` is in dB, `degC - degC` in K);
//!   nothing else, no sum of two, no scale, product, quotient, power or
//!   absolute value.
//! - **Differences of levels,** a quantity in `dB`, as a gain, a margin or a
//!   spread: they add and subtract among themselves, shift a level, scale by
//!   a number, divide by a linear unit into a slope (`dB/K`) and by each
//!   other into a number.
//! - **Slopes,** as `dB/K`: they add among themselves, scale, and times their
//!   denominator's dimension are a difference in dB.
//!
//! `to(x, "m")`, `Node::Convert`, states a value in a unit of its dimension,
//! converted as the crate's `convert` converts: a computed value is in the
//! unit that its operators give, `V/(V/m)` of a voltage over a gradient, and
//! a writer who wants it in `m` says so.
//!
//! Four functions convert between a ratio and its level in `dB`, each
//! naming what no unit says, whether the ratio is of amplitudes or of
//! powers: `amplitude_db(x)` and `power_db(x)` give 20 log10 and 10 log10 of
//! a ratio, a number or a quantity of a ratio's unit (`1`, `%`, `V/V`,
//! `F/F`), whatever that unit's own power degree, and `amplitude_ratio(g)`
//! and `power_ratio(g)` give the ratio, in `1`, of a value in `dB`. A ratio
//! of 0 is -inf dB, which a comparison takes: a conversion to dB gives it,
//! a name of a value in dB, as a derived value, holds it, and of the
//! operations only those that order, `min` and `max`, and `amplitude_ratio`
//! and `power_ratio`, whose ratio it is, take it, in an evaluation that
//! carries what isn't finite too (`is_zero_ratio`, `zero_ratio_refusal`).
//! A negative ratio has no level.
//!
//! A power's exponent is a number; a dimensioned base's exponent is a
//! constant, numbers, dimensionless quantities and arithmetic of them, read
//! exactly as a fraction, so that its unit is known before anything is
//! evaluated: `vdd ** 2` is in `V^2`, `Hz ** (1/2)` in `Hz^(1/2)`, and
//! `x ** 0.5` and `x ** 50 %` as `x ** (1/2)`.
//!
//! `check` refuses a node deeper than `MOST_DEPTH`, so that neither it nor
//! `evaluate` recurses deeply, and a tree of any depth drops without
//! recursing.

use std::collections::BTreeMap;
use std::fmt;

use crate::rational::Rational;
use crate::registry::registry;
use crate::unit::{Conversion, Kind};
use crate::{conversion, parse, power, product, quotient};

/// An expression, at the location that its parser gives it: any type that
/// displays as a reader finds it, as `3:9` or `spec.txtpb:3:9`.
#[derive(Clone, PartialEq, Debug)]
pub struct Expr<L> {
    pub at: L,
    pub node: Node<L>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Node<L> {
    /// A number, in `1`.
    Number(f64),
    /// A quantity, as a file states one: a value and a unit expression.
    Quantity {
        value: f64,
        unit: String,
    },
    /// A name, or an attribute path, `requirements.load` being
    /// `["requirements", "load"]`, which the scope resolves.
    Name(Vec<String>),
    Unary(Unary, Box<Expr<L>>),
    Binary(Binary, Box<Expr<L>>, Box<Expr<L>>),
    /// A call of one of the functions, `FUNCTIONS`, by its name.
    Call(String, Vec<Expr<L>>),
    /// An operand's value stated in a unit of its dimension, as a file
    /// writes `to(x, "m")`: converted as `crate::convert` converts, so that
    /// a computed value is in the unit that its writer states rather than
    /// in the one that its operators give.
    Convert(Box<Expr<L>>, String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unary {
    Plus,
    Minus,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// `**`.
    Power,
}

impl<L> Expr<L> {
    pub fn number(at: L, value: f64) -> Expr<L> {
        Expr {
            at,
            node: Node::Number(value),
        }
    }

    pub fn quantity(at: L, value: f64, unit: &str) -> Expr<L> {
        Expr {
            at,
            node: Node::Quantity {
                value,
                unit: unit.to_string(),
            },
        }
    }

    /// The name or path `dotted`, `requirements.load`.
    pub fn name(at: L, dotted: &str) -> Expr<L> {
        Expr {
            at,
            node: Node::Name(dotted.split('.').map(str::to_string).collect()),
        }
    }

    pub fn unary(at: L, op: Unary, operand: Expr<L>) -> Expr<L> {
        Expr {
            at,
            node: Node::Unary(op, Box::new(operand)),
        }
    }

    pub fn binary(at: L, op: Binary, left: Expr<L>, right: Expr<L>) -> Expr<L> {
        Expr {
            at,
            node: Node::Binary(op, Box::new(left), Box::new(right)),
        }
    }

    pub fn call(at: L, function: &str, args: Vec<Expr<L>>) -> Expr<L> {
        Expr {
            at,
            node: Node::Call(function.to_string(), args),
        }
    }

    /// `operand` stated in `unit`.
    pub fn to(at: L, operand: Expr<L>, unit: &str) -> Expr<L> {
        Expr {
            at,
            node: Node::Convert(Box::new(operand), unit.to_string()),
        }
    }
}

/// A tree is dropped node by node, from a stack, so that dropping one of any
/// depth, as a caller may build, doesn't recurse.
impl<L> Drop for Expr<L> {
    fn drop(&mut self) {
        let mut stack = Vec::new();
        children(&mut self.node, &mut stack);
        while let Some(mut expr) = stack.pop() {
            children(&mut expr.node, &mut stack);
        }
    }
}

/// `node`'s operands, moved onto `stack`, and `node` left a leaf.
fn children<L>(node: &mut Node<L>, stack: &mut Vec<Expr<L>>) {
    match std::mem::replace(node, Node::Number(0.0)) {
        Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(*operand),
        Node::Binary(_, left, right) => {
            stack.push(*left);
            stack.push(*right);
        }
        Node::Call(_, args) => stack.extend(args),
        Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
    }
}

/// The units of the names that a check resolves, by their paths: a
/// requirement's unit as its file states it, or a measurement's dimension,
/// as a unit. None for a name that it lacks.
pub trait Units {
    fn unit(&self, name: &[String]) -> Option<String>;
}

/// The values of the names that an evaluation reads, by their paths. None
/// for a name that it lacks.
pub trait Values {
    fn value(&self, name: &[String]) -> Option<Value>;
}

/// A value and its unit: what an evaluation gives, and a scope's values.
#[derive(Clone, PartialEq, Debug)]
pub struct Value {
    pub value: f64,
    pub unit: String,
}

impl Value {
    pub fn new(value: f64, unit: &str) -> Value {
        Value {
            value,
            unit: unit.to_string(),
        }
    }
}

/// Units by their dotted paths, `requirements.load`.
impl Units for BTreeMap<String, String> {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.get(&name.join(".")).cloned()
    }
}

/// Values by their dotted paths, `requirements.load`.
impl Values for BTreeMap<String, Value> {
    fn value(&self, name: &[String]) -> Option<Value> {
        self.get(&name.join(".")).cloned()
    }
}

/// Units by their paths' parts, which keep each part apart, so that two
/// paths whose keys join alike, `m["a"].x["b].x.[c"]` and
/// `m["a].x.[b"].x["c"]`, read their own.
impl Units for BTreeMap<Vec<String>, String> {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.get(name).cloned()
    }
}

/// Values by their paths' parts, as `Units` of them.
impl Values for BTreeMap<Vec<String>, Value> {
    fn value(&self, name: &[String]) -> Option<Value> {
        self.get(name).cloned()
    }
}

/// Why an expression doesn't check or evaluate, at the node where it fails;
/// its message names each operand's unit and location, and what to write
/// instead where there is an obvious fix.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error<L> {
    pub at: L,
    pub message: String,
}

impl<L: fmt::Display> fmt::Display for Error<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.message)
    }
}

impl<L: fmt::Display + fmt::Debug> std::error::Error for Error<L> {}

/// An expression that checks: each node with its unit, and the conversions
/// that its operators apply to their operands' values. Only `check` makes
/// one, and only `evaluate` reads its values.
#[derive(Clone, PartialEq, Debug)]
pub struct Checked<L> {
    at: L,
    unit: String,
    step: Step<L>,
}

impl<L> Checked<L> {
    /// The unit of the expression's value.
    pub fn unit(&self) -> &str {
        &self.unit
    }

    /// Where the expression is.
    pub fn at(&self) -> &L {
        &self.at
    }

    /// Its operands, the arguments of a call, each with its unit.
    pub fn operands(&self) -> Vec<&Checked<L>> {
        match &self.step {
            Step::Constant(_) | Step::Name(_) => Vec::new(),
            Step::Negate(operand) | Step::Convert { operand, .. } => vec![operand],
            Step::Binary { left, right, .. } => vec![left, right],
            Step::Power { base, exponent, .. } => match exponent {
                Exponent::Constant(_) => vec![base],
                Exponent::Evaluated(exponent, _) => vec![base, exponent],
            },
            Step::Call { args, .. } => args.iter().map(|(arg, _)| arg).collect(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Step<L> {
    Constant(f64),
    Name(Vec<String>),
    Negate(Box<Checked<L>>),
    /// `+`, `-`, `*` or `/`, of the operands' values converted.
    Binary {
        op: Binary,
        left: Box<Checked<L>>,
        right: Box<Checked<L>>,
        convert: [Conversion; 2],
    },
    Power {
        base: Box<Checked<L>>,
        convert: Conversion,
        exponent: Exponent<L>,
    },
    Call {
        function: Function,
        args: Vec<(Checked<L>, Conversion)>,
    },
    /// An operand's value converted to the node's unit.
    Convert {
        operand: Box<Checked<L>>,
        convert: Conversion,
    },
}

#[derive(Clone, PartialEq, Debug)]
enum Exponent<L> {
    /// Read exactly as a fraction where the check could, as it is of a
    /// dimensioned base, so that the value is raised to what its unit is.
    Constant(Rational),
    /// Of a number's power alone, its value converted to `1`.
    Evaluated(Box<Checked<L>>, Conversion),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Function {
    Log10,
    Ln,
    Exp,
    Abs,
    Min,
    Max,
    /// `amplitude_db` and `power_db`: a ratio's level in dB.
    ToDecibels(Of),
    /// `amplitude_ratio` and `power_ratio`: the ratio of a value in dB.
    FromDecibels(Of),
}

/// What a ratio that a conversion names is of, which no unit says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of {
    Amplitudes,
    Powers,
}

impl Of {
    /// Decibels a decade of a ratio of them.
    fn multiplier(self) -> f64 {
        match self {
            Of::Amplitudes => 20.0,
            Of::Powers => 10.0,
        }
    }
}

/// The deepest that a node of an expression stands, which `check` holds
/// every tree to, so that no recursion of checking or evaluating is deep.
pub const MOST_DEPTH: usize = 64;

/// The functions that convert between a ratio and its level in `dB`, whose
/// units are their own whatever their arguments', as `to`'s are.
pub const DECIBEL_CONVERSIONS: &[&str] =
    &["amplitude_db", "amplitude_ratio", "power_db", "power_ratio"];

/// The functions that a call names.
pub const FUNCTIONS: &[&str] = &[
    "abs",
    "amplitude_db",
    "amplitude_ratio",
    "exp",
    "ln",
    "log10",
    "max",
    "min",
    "power_db",
    "power_ratio",
    "sqrt",
];

/// What arithmetic on a value means (the module's documentation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Linear,
    /// A level of a reference, alone or of a density, and `dB/Hz`.
    Level,
    /// `degC` alone.
    Absolute,
    /// `dB`, a difference of levels.
    Difference,
    Slope,
}

fn class(unit: &str) -> Class {
    let parsed = parse(unit).expect("a checked unit parses");
    match parsed.kind {
        Kind::Linear(_) => Class::Linear,
        Kind::Absolute(_) => Class::Absolute,
        Kind::Slope(_) => Class::Slope,
        Kind::Level(_) => {
            if matches!(
                conversion(unit, &registry().ratio_level),
                Ok(Conversion::Identity)
            ) {
                Class::Difference
            } else {
                Class::Level
            }
        }
    }
}

/// The conversion from `from` to `to`, where a value of the one converts to
/// the other.
fn converts(from: &str, to: &str) -> Option<Conversion> {
    conversion(from, to).ok()
}

/// Whether `unit` is linear of no dimension: `1`, `%` or `ppm`, not `V/V`.
fn dimensionless(unit: &str) -> bool {
    converts(unit, "1").is_some()
}

/// The unit of differences of `unit`'s values (`crate::difference_unit`).
fn differences(unit: &str) -> String {
    crate::difference_unit(unit).expect("a checked unit parses")
}

/// A level's linear unit, which its values add in, or "its linear unit"
/// where it has none that the registry writes.
fn linear_of(unit: &str) -> String {
    crate::normative(unit).unwrap_or_else(|_| "its linear unit".to_string())
}

/// An operand as a message names it: its unit and where it is.
fn side<L: fmt::Display>(operand: &Checked<L>) -> String {
    format!("{} (at {})", operand.unit, operand.at)
}

/// `value` written as an exact fraction, as its shortest decimal reads: 0.5
/// is 1/2, 2 is 2; None past `i64`.
fn fraction(value: f64) -> Option<Rational> {
    if !value.is_finite() {
        return None;
    }
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e')?;
    let exponent: i64 = exponent.parse().ok()?;
    let (whole, decimals) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits: i64 = format!("{whole}{decimals}").parse().ok()?;
    let shift = exponent.checked_sub(i64::try_from(decimals.len()).ok()?)?;
    let ten = |n: i64| 10i64.checked_pow(u32::try_from(n).ok()?);
    if shift >= 0 {
        Rational::new(digits.checked_mul(ten(shift)?)?, 1)
    } else {
        Rational::new(digits, ten(-shift)?)
    }
}

/// `expr`'s value as an exact fraction, where it is a constant: numbers,
/// dimensionless quantities by their exact scales, `50 %` being 1/2, and
/// `+`, `-`, `*` and `/` of them.
fn constant<L>(expr: &Expr<L>) -> Option<Rational> {
    match &expr.node {
        Node::Number(value) => fraction(*value),
        Node::Quantity { value, unit } if dimensionless(unit) => {
            let scale = fraction(crate::convert(1.0, unit, "1").ok()?)?;
            fraction(*value)?.checked_mul(scale)
        }
        Node::Unary(Unary::Plus, operand) => constant(operand),
        Node::Unary(Unary::Minus, operand) => Some(-constant(operand)?),
        Node::Binary(op, left, right) => {
            let (a, b) = (constant(left)?, constant(right)?);
            match op {
                Binary::Add => a.checked_add(b),
                Binary::Subtract => a.checked_sub(b),
                Binary::Multiply => a.checked_mul(b),
                Binary::Divide => a.checked_div(b),
                Binary::Power => None,
            }
        }
        _ => None,
    }
}

/// `expr` checked against the units of its names: a `Checked` tree, or
/// every error that it has, each once, in the order of the tree; a node
/// whose operand fails reports nothing more of its own.
pub fn check<L: Clone + fmt::Display>(
    expr: &Expr<L>,
    units: &impl Units,
) -> Result<Checked<L>, Vec<Error<L>>> {
    let mut checker = Checker {
        units,
        errors: Vec::new(),
        depth: 0,
        too_deep: false,
    };
    let checked = checker.check(expr);
    match checked {
        Some(checked) if checker.errors.is_empty() => Ok(checked),
        _ => Err(checker.errors),
    }
}

struct Checker<'a, U, L> {
    units: &'a U,
    errors: Vec<Error<L>>,
    /// The nodes above the one checked.
    depth: usize,
    /// Whether a node was too deep, which the tree's error says once.
    too_deep: bool,
}

/// What a value of `class` is, as a message names it.
fn what(class: Class) -> &'static str {
    match class {
        Class::Level => "a level",
        Class::Absolute => "an absolute temperature",
        Class::Difference => "a difference of levels",
        Class::Slope => "a slope",
        Class::Linear => "a linear value",
    }
}

/// Why `unit`, a level or an absolute temperature, takes no scale, nor
/// stands in a product or a quotient; `by_number` where the other operand is
/// dimensionless.
fn unscaled(unit: &str, class: Class, by_number: bool) -> String {
    match (class, by_number) {
        (Class::Level, true) => format!(
            "a level takes no scale, as 2 times 10 dBm isn't 20 dBm: shift it by a difference \
             in dB, or scale its value in {}",
            linear_of(unit)
        ),
        (Class::Level, false) => format!(
            "a level stands in no product or quotient: compute with its value in {}",
            linear_of(unit)
        ),
        (_, true) => format!(
            "an absolute temperature takes no scale: scale a difference, in {}, as {unit} - \
             {unit}",
            differences(unit)
        ),
        (_, false) => format!(
            "an absolute temperature stands in no product or quotient: compute with a \
             difference, in {}",
            differences(unit)
        ),
    }
}

impl<U: Units, L: Clone + fmt::Display> Checker<'_, U, L> {
    fn fail(&mut self, at: &L, message: String) -> Option<Checked<L>> {
        self.errors.push(Error {
            at: at.clone(),
            message,
        });
        None
    }

    /// `expr` checked, where it stands at most `MOST_DEPTH` nodes deep, so
    /// that the check's recursion and the evaluation's are bounded; a deeper
    /// node is refused, unchecked, at the first such place alone.
    fn check(&mut self, expr: &Expr<L>) -> Option<Checked<L>> {
        if self.depth == MOST_DEPTH {
            if std::mem::replace(&mut self.too_deep, true) {
                return None;
            }
            return self.fail(
                &expr.at,
                format!(
                    "an expression nests at most {MOST_DEPTH} operations deep: compute a part \
                     of it apart"
                ),
            );
        }
        self.depth += 1;
        let checked = self.node(expr);
        self.depth -= 1;
        checked
    }

    fn node(&mut self, expr: &Expr<L>) -> Option<Checked<L>> {
        let at = &expr.at;
        let made = |unit: String, step: Step<L>| Checked {
            at: at.clone(),
            unit,
            step,
        };
        match &expr.node {
            Node::Number(value) => {
                if !value.is_finite() {
                    return self.fail(at, format!("{value} is no number: a number is finite"));
                }
                Some(made("1".to_string(), Step::Constant(*value)))
            }
            Node::Quantity { value, unit } => {
                if let Err(error) = crate::check_unit(unit) {
                    return self.fail(at, format!("{value} {unit} is no quantity: {error}"));
                }
                if !value.is_finite() {
                    return self.fail(
                        at,
                        format!("{value} {unit} is no quantity: a value is finite"),
                    );
                }
                Some(made(unit.clone(), Step::Constant(*value)))
            }
            Node::Name(path) => self.name(at, path),
            Node::Unary(op, operand) => {
                let checked = self.check(operand)?;
                let literal = matches!(operand.node, Node::Number(_) | Node::Quantity { .. });
                match (op, class(&checked.unit)) {
                    (Unary::Plus, _) => Some(checked),
                    // A negative literal, as -10 dBm, is a value, not a
                    // level's negation.
                    (Unary::Minus, class @ (Class::Level | Class::Absolute)) if !literal => {
                        let message = format!(
                            "can't negate {}: {}",
                            side(&checked),
                            unscaled(&checked.unit, class, true)
                        );
                        self.fail(at, message)
                    }
                    (Unary::Minus, _) => {
                        Some(made(checked.unit.clone(), Step::Negate(Box::new(checked))))
                    }
                }
            }
            Node::Binary(op, left, right) => {
                let (left_checked, right_checked) = (self.check(left), self.check(right));
                let (left_checked, right_checked) = (left_checked?, right_checked?);
                match op {
                    Binary::Add | Binary::Subtract => {
                        self.shift(at, *op, left_checked, right_checked)
                    }
                    Binary::Multiply => self.product(at, left_checked, right_checked),
                    Binary::Divide => self.quotient(at, left_checked, right_checked),
                    Binary::Power => self.power(at, left_checked, right_checked, constant(right)),
                }
            }
            Node::Call(name, args) => self.call(at, name, args),
            Node::Convert(operand, unit) => self.to(at, operand, unit),
        }
    }

    /// `operand` stated in `unit`, a unit of its dimension, to which its
    /// value converts as `crate::convert` converts it.
    fn to(&mut self, at: &L, operand: &Expr<L>, unit: &str) -> Option<Checked<L>> {
        let checked = self.check(operand);
        if let Err(error) = crate::check_unit(unit) {
            return self.fail(
                at,
                format!("to(...) states a value in a unit, and {unit:?} is none: {error}"),
            );
        }
        let checked = checked?;
        match conversion(&checked.unit, unit) {
            Ok(convert) => Some(Checked {
                at: at.clone(),
                unit: unit.to_string(),
                step: Step::Convert {
                    operand: Box::new(checked),
                    convert,
                },
            }),
            Err(error) => {
                let parsed = parse(&checked.unit).expect("a checked unit parses");
                let target = parse(unit).expect("a checked unit parses");
                let hint = if Conversion::ratio_to_level(&parsed, 20.0).is_some()
                    && Conversion::level_to_ratio(&target, 20.0).is_some()
                {
                    "; amplitude_db(x) or power_db(x) states a ratio in dB, of amplitudes or of powers"
                } else if Conversion::level_to_ratio(&parsed, 20.0).is_some()
                    && Conversion::ratio_to_level(&target, 20.0).is_some()
                {
                    "; amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio, of \
                     amplitudes or of powers"
                } else {
                    ""
                };
                let message = format!(
                    "can't state {} in {unit}: {error}; to(...) states a value in a unit of its own dimension{hint}",
                    side(&checked)
                );
                self.fail(at, message)
            }
        }
    }

    fn name(&mut self, at: &L, path: &[String]) -> Option<Checked<L>> {
        let dotted = path.join(".");
        if path.is_empty() || path.iter().any(String::is_empty) {
            return self.fail(
                at,
                format!("{dotted:?} is no name: a path has no empty part"),
            );
        }
        let made = |unit: String, step: Step<L>| Checked {
            at: at.clone(),
            unit,
            step,
        };
        match self.units.unit(path) {
            None => self.fail(at, format!("nothing is named {dotted} here")),
            Some(unit) => match crate::check_unit(&unit) {
                Ok(()) => Some(made(unit, Step::Name(path.to_vec()))),
                Err(error) => self.fail(
                    at,
                    format!("{dotted}'s unit, as its scope gives it, is none: {error}"),
                ),
            },
        }
    }

    /// `left + right` or `left - right`: of one dimension, in `left`'s
    /// unit; a level or an absolute temperature shifted by a difference of
    /// its unit, or less a value of its dimension, a difference.
    fn shift(
        &mut self,
        at: &L,
        op: Binary,
        left: Checked<L>,
        right: Checked<L>,
    ) -> Option<Checked<L>> {
        let subtract = op == Binary::Subtract;
        let (lc, rc) = (class(&left.unit), class(&right.unit));
        if subtract
            && matches!(lc, Class::Level | Class::Absolute)
            && let Some(convert) = converts(&right.unit, &left.unit)
        {
            let unit = differences(&left.unit);
            return Some(binary(
                at,
                op,
                unit,
                left,
                right,
                [Conversion::Identity, convert],
            ));
        }
        let by = differences(&left.unit);
        let takes = match lc {
            Class::Linear | Class::Absolute => rc == Class::Linear,
            Class::Slope => rc == Class::Slope,
            Class::Level | Class::Difference => rc == Class::Difference,
        };
        if takes && let Some(convert) = converts(&right.unit, &by) {
            let unit = left.unit.clone();
            return Some(binary(
                at,
                op,
                unit,
                left,
                right,
                [Conversion::Identity, convert],
            ));
        }
        let (l, r) = (&left.unit, &right.unit);
        let one = |of: &str| converts(r, of).is_some();
        let operation = if subtract {
            "a subtraction"
        } else {
            "an addition"
        };
        let reason = match (lc, rc) {
            (Class::Linear, Class::Level | Class::Difference) if one(l) => format!(
                "{l} is linear and {r} a level of its dimension: state both in {l}, or both as \
                 levels"
            ),
            (Class::Linear, Class::Absolute)
                if !subtract && converts(l, &differences(r)).is_some() =>
            {
                format!("an absolute temperature shifts by a difference: write it first, {r} + {l}")
            }
            (Class::Difference, Class::Level) if !subtract => {
                format!("a level shifts by a difference: write it first, {r} + {l}")
            }
            (Class::Level, Class::Level) if one(l) => format!(
                "two levels have no sum: a level shifts by a difference in {by}, their difference \
                 is one, and their values add in {}",
                linear_of(l)
            ),
            (Class::Level, Class::Linear) if one(l) => format!(
                "a level shifts by a difference in {by}, not by a linear value: state {r} as a \
                 level, or compute in {}",
                linear_of(l)
            ),
            (Class::Level, _) => format!("a level shifts by a difference in {by}"),
            (Class::Difference, _) => {
                format!("a difference of levels, in {by}, adds to a difference of levels")
            }
            (Class::Absolute, Class::Absolute) => format!(
                "two absolute temperatures have no sum: {l} shifts by a difference in {by}, and \
                 {l} - {l} is one"
            ),
            (Class::Absolute, _) => {
                format!("an absolute temperature shifts by a difference in {by}")
            }
            _ => format!("{operation}'s operands are of one dimension"),
        };
        let message = if subtract {
            format!(
                "can't subtract {} from {}: {reason}",
                side(&right),
                side(&left)
            )
        } else {
            format!("can't add {} to {}: {reason}", side(&left), side(&right))
        };
        self.fail(at, message)
    }

    fn product(&mut self, at: &L, left: Checked<L>, right: Checked<L>) -> Option<Checked<L>> {
        match product_of(&left.unit, &right.unit) {
            Ok((unit, convert)) => Some(binary(at, Binary::Multiply, unit, left, right, convert)),
            Err(reason) => {
                let message = format!(
                    "can't multiply {} by {}: {reason}",
                    side(&left),
                    side(&right)
                );
                self.fail(at, message)
            }
        }
    }

    fn quotient(&mut self, at: &L, left: Checked<L>, right: Checked<L>) -> Option<Checked<L>> {
        match quotient_of(&left.unit, &right.unit) {
            Ok((unit, convert)) => Some(binary(at, Binary::Divide, unit, left, right, convert)),
            Err(reason) => {
                let message = format!("can't divide {} by {}: {reason}", side(&left), side(&right));
                self.fail(at, message)
            }
        }
    }

    /// `base ** exponent`: a number's to any number; a linear value's to a
    /// constant, `constant`, the exponent read exactly.
    fn power(
        &mut self,
        at: &L,
        base: Checked<L>,
        exponent: Checked<L>,
        constant: Option<Rational>,
    ) -> Option<Checked<L>> {
        let Some(to_one) = converts(&exponent.unit, "1") else {
            let message = format!(
                "can't raise {} to {}: an exponent is a number, of unit 1",
                side(&base),
                side(&exponent)
            );
            return self.fail(at, message);
        };
        if dimensionless(&base.unit) {
            let convert = converts(&base.unit, "1").expect("a dimensionless unit converts to 1");
            return Some(Checked {
                at: at.clone(),
                unit: "1".to_string(),
                step: Step::Power {
                    base: Box::new(base),
                    convert,
                    exponent: Exponent::Evaluated(Box::new(exponent), to_one),
                },
            });
        }
        let Some(constant) = constant else {
            let message = format!(
                "can't raise {} to the exponent at {}, which isn't constant: a dimensioned \
                 value's exponent is a number or arithmetic of numbers, as 2 or (1/2), so that \
                 its unit is known before anything is evaluated",
                side(&base),
                exponent.at
            );
            return self.fail(at, message);
        };
        let exponent_at = exponent.at.clone();
        self.raised(at, base, constant, Some(&exponent_at))
    }

    /// `base`, of a dimension, to the power `exponent`, written at
    /// `exponent_at` where the expression writes it.
    fn raised(
        &mut self,
        at: &L,
        base: Checked<L>,
        exponent: Rational,
        exponent_at: Option<&L>,
    ) -> Option<Checked<L>> {
        let class = class(&base.unit);
        if class != Class::Linear {
            let message = format!(
                "can't raise {} to a power: {} has none",
                side(&base),
                what(class)
            );
            return self.fail(at, message);
        }
        match power(&base.unit, exponent) {
            Ok(unit) => Some(Checked {
                at: at.clone(),
                unit,
                step: Step::Power {
                    base: Box::new(base),
                    convert: Conversion::Identity,
                    exponent: Exponent::Constant(exponent),
                },
            }),
            Err(error) => {
                let written = exponent_at.map_or(String::new(), |at| format!(" (at {at})"));
                let message = format!(
                    "can't raise {} to the power {exponent}{written}: {error}; an exponent of a \
                     dimensioned value is a fraction of whole numbers up to 99, as (1/3)",
                    side(&base)
                );
                self.fail(at, message)
            }
        }
    }

    fn call(&mut self, at: &L, name: &str, args: &[Expr<L>]) -> Option<Checked<L>> {
        let checked: Vec<Option<Checked<L>>> = args.iter().map(|arg| self.check(arg)).collect();
        let function = match name {
            "log10" => Some(Function::Log10),
            "ln" => Some(Function::Ln),
            "exp" => Some(Function::Exp),
            "abs" => Some(Function::Abs),
            "min" => Some(Function::Min),
            "max" => Some(Function::Max),
            "amplitude_db" => Some(Function::ToDecibels(Of::Amplitudes)),
            "power_db" => Some(Function::ToDecibels(Of::Powers)),
            "amplitude_ratio" => Some(Function::FromDecibels(Of::Amplitudes)),
            "power_ratio" => Some(Function::FromDecibels(Of::Powers)),
            "sqrt" => None,
            _ => {
                return self.fail(
                    at,
                    format!(
                        "no function is named {name}: the functions are {}",
                        FUNCTIONS.join(", ")
                    ),
                );
            }
        };
        let several = matches!(function, Some(Function::Min | Function::Max));
        if several && args.len() < 2 {
            return self.fail(
                at,
                format!("{name} takes two arguments or more, not {}", args.len()),
            );
        }
        if !several && args.len() != 1 {
            return self.fail(at, format!("{name} takes one argument, not {}", args.len()));
        }
        let mut args: Vec<Checked<L>> = checked.into_iter().collect::<Option<_>>()?;
        let made =
            |unit: String, function: Function, args: Vec<(Checked<L>, Conversion)>| Checked {
                at: at.clone(),
                unit,
                step: Step::Call { function, args },
            };
        let Some(function) = function else {
            let arg = args.remove(0);
            if dimensionless(&arg.unit) {
                let convert = converts(&arg.unit, "1").expect("a dimensionless unit converts to 1");
                return Some(Checked {
                    at: at.clone(),
                    unit: "1".to_string(),
                    step: Step::Power {
                        base: Box::new(arg),
                        convert,
                        exponent: Exponent::Constant(Rational::HALF),
                    },
                });
            }
            return self.raised(at, arg, Rational::HALF, None);
        };
        match function {
            Function::Log10 | Function::Ln | Function::Exp => {
                let arg = args.remove(0);
                let Some(convert) = converts(&arg.unit, "1") else {
                    // A ratio's logarithm is its level; its exponential is
                    // nothing that a conversion gives.
                    let hint = if function != Function::Exp && ratio(&arg.unit) {
                        format!(
                            ": a ratio's logarithm is its level, in {}, which amplitude_db(x) or \
                             power_db(x) states, of amplitudes or of powers",
                            registry().ratio_level
                        )
                    } else {
                        String::new()
                    };
                    let message = format!(
                        "{name} takes a number, of unit 1, % or ppm, not {}{hint}",
                        side(&arg)
                    );
                    return self.fail(at, message);
                };
                Some(made("1".to_string(), function, vec![(arg, convert)]))
            }
            Function::Abs => {
                let arg = args.remove(0);
                let class = class(&arg.unit);
                if matches!(class, Class::Level | Class::Absolute) {
                    let message = format!(
                        "can't take abs of {}: {} has no absolute value; take it of a \
                         difference, in {}",
                        side(&arg),
                        what(class),
                        differences(&arg.unit)
                    );
                    return self.fail(at, message);
                }
                let unit = arg.unit.clone();
                Some(made(unit, function, vec![(arg, Conversion::Identity)]))
            }
            Function::Min | Function::Max => {
                // Every argument converts to every other, not to the
                // first alone: dB converts to V/V and to W/W, which are
                // two dimensions.
                let first = args[0].unit.clone();
                let mut converted: Vec<(Checked<L>, Conversion)> = Vec::new();
                let mut failed = false;
                for arg in args {
                    let other = converted
                        .iter()
                        .map(|(earlier, _)| earlier)
                        .find(|earlier| converts(&arg.unit, &earlier.unit).is_none());
                    match (other, converts(&arg.unit, &first)) {
                        (None, Some(convert)) => converted.push((arg, convert)),
                        (other, _) => {
                            let other = other.unwrap_or(&converted[0].0);
                            let message = format!(
                                "can't take {name} of {} and {}: its arguments are of one \
                                 dimension",
                                side(other),
                                side(&arg)
                            );
                            self.fail(at, message);
                            failed = true;
                        }
                    }
                }
                if failed {
                    return None;
                }
                Some(made(first, function, converted))
            }
            Function::ToDecibels(of) => {
                let arg = args.remove(0);
                let parsed = parse(&arg.unit).expect("a checked unit parses");
                let Some(convert) = Conversion::ratio_to_level(&parsed, of.multiplier()) else {
                    let message = format!(
                        "can't take {name} of {}: {}",
                        side(&arg),
                        no_ratio(name, &arg.unit)
                    );
                    return self.fail(at, message);
                };
                let unit = registry().ratio_level.clone();
                Some(made(unit, function, vec![(arg, convert)]))
            }
            Function::FromDecibels(of) => {
                let arg = args.remove(0);
                let parsed = parse(&arg.unit).expect("a checked unit parses");
                let Some(convert) = Conversion::level_to_ratio(&parsed, of.multiplier()) else {
                    let message = format!(
                        "can't take {name} of {}: {}",
                        side(&arg),
                        no_level(&arg.unit)
                    );
                    return self.fail(at, message);
                };
                Some(made("1".to_string(), function, vec![(arg, convert)]))
            }
        }
    }
}

/// Whether `unit` is a ratio's: of no dimension, `1` or `%`, or of ratios
/// alone, `V/V` or `F/F`, as `amplitude_db` and `power_db` take.
fn ratio(unit: &str) -> bool {
    let parsed = parse(unit).expect("a checked unit parses");
    Conversion::ratio_to_level(&parsed, 20.0).is_some()
}

/// Whether `unit` is a level against a reference, alone, as `dBm` or `dBV`,
/// which converts to and from its linear unit.
fn level_alone(unit: &str) -> bool {
    let parsed = parse(unit).expect("a checked unit parses");
    matches!(parsed.kind, Kind::Level(_))
        && parsed.kind.per().is_some_and(|per| per.is_none())
        && parsed.kind.level_dimension().is_some()
}

/// Why `amplitude_db` or `power_db`, `name`, takes no value in `unit`, and
/// what does what its writer may mean.
fn no_ratio(name: &str, unit: &str) -> String {
    let ratio_level = &registry().ratio_level;
    if class(unit) == Class::Difference {
        return format!("it is in {ratio_level} already, which {name} would state it in");
    }
    if level_alone(unit) {
        return format!(
            "a level, against a reference, is no ratio, and to(...) converts it, as to(x, \"{}\") \
             to its linear unit",
            linear_of(unit)
        );
    }
    let mut reason = format!(
        "{name} takes a ratio, a number or a quantity of a ratio's unit, as 2, 50 % or 2 V/V"
    );
    let parsed = parse(unit).expect("a checked unit parses");
    if let Kind::Linear(linear) = &parsed.kind
        && let Some(level) = registry().levels_of(&linear.dimension).first()
    {
        reason.push_str(&format!(
            "; to(x, \"{level}\") states a value of {unit}'s dimension as a level against its \
             reference"
        ));
    }
    reason
}

/// Why `amplitude_ratio` or `power_ratio` takes no value in `unit`, which
/// isn't in dB, and what does what its writer may mean.
fn no_level(unit: &str) -> String {
    let ratio_level = &registry().ratio_level;
    if ratio(unit) {
        return format!(
            "it takes a value in {ratio_level}, as q(\"6 {ratio_level}\"), and a number or a \
             quantity of a ratio's unit is a ratio already"
        );
    }
    if level_alone(unit) {
        return format!(
            "a level, against a reference, is no ratio's level, and to(...) converts it, as \
             to(x, \"{}\") to its linear unit",
            linear_of(unit)
        );
    }
    format!("it takes a value in {ratio_level}, as q(\"6 {ratio_level}\")")
}

fn binary<L: Clone>(
    at: &L,
    op: Binary,
    unit: String,
    left: Checked<L>,
    right: Checked<L>,
    convert: [Conversion; 2],
) -> Checked<L> {
    Checked {
        at: at.clone(),
        unit,
        step: Step::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            convert,
        },
    }
}

/// The unit of a product of values in `left` and `right`, and the
/// conversions of their values; or why there is none.
fn product_of(left: &str, right: &str) -> Result<(String, [Conversion; 2]), String> {
    let (lc, rc) = (class(left), class(right));
    for (unit, class, other) in [(left, lc, right), (right, rc, left)] {
        if matches!(class, Class::Level | Class::Absolute) {
            return Err(unscaled(unit, class, dimensionless(other)));
        }
    }
    let same = Conversion::Identity;
    if left == "1" {
        return Ok((right.to_string(), [same, same]));
    }
    if right == "1" {
        return Ok((left.to_string(), [same, same]));
    }
    match (lc, rc) {
        (Class::Difference, _) | (_, Class::Difference) => {
            let (difference, other) = if lc == Class::Difference {
                (left, right)
            } else {
                (right, left)
            };
            let Some(to_one) = converts(other, "1") else {
                return Err(format!(
                    "a difference of levels, in {difference}, scales by a number alone"
                ));
            };
            let convert = if lc == Class::Difference {
                [same, to_one]
            } else {
                [to_one, same]
            };
            Ok((difference.to_string(), convert))
        }
        (Class::Slope, Class::Slope) => Err("two slopes have no product".to_string()),
        (Class::Slope, _) | (_, Class::Slope) => {
            let (slope, by) = if lc == Class::Slope {
                (left, right)
            } else {
                (right, left)
            };
            // A slope times its denominator's dimension is a difference of
            // levels: dB/mK times K, the slope in dB/K.
            let ratio_level = &registry().ratio_level;
            if let Some(convert) = quotient(ratio_level, by)
                .ok()
                .and_then(|per| converts(slope, &per))
            {
                let convert = if lc == Class::Slope {
                    [convert, same]
                } else {
                    [same, convert]
                };
                return Ok((ratio_level.clone(), convert));
            }
            product(left, right)
                .map(|unit| (unit, [same, same]))
                .map_err(|error| error.to_string())
        }
        _ => product(left, right)
            .map(|unit| (unit, [same, same]))
            .map_err(|error| error.to_string()),
    }
}

/// The unit of a quotient of values in `left` and `right`, and the
/// conversions of their values; or why there is none.
fn quotient_of(left: &str, right: &str) -> Result<(String, [Conversion; 2]), String> {
    let (lc, rc) = (class(left), class(right));
    for (unit, class, other) in [(left, lc, right), (right, rc, left)] {
        if matches!(class, Class::Level | Class::Absolute) {
            return Err(unscaled(unit, class, dimensionless(other)));
        }
    }
    let same = Conversion::Identity;
    if right == "1" {
        return Ok((left.to_string(), [same, same]));
    }
    let built = |unit: Result<String, crate::Error>| {
        unit.map(|unit| (unit, [same, same]))
            .map_err(|error| error.to_string())
    };
    match (lc, rc) {
        (Class::Difference, Class::Difference) => {
            let convert = converts(right, left).expect("two differences of levels convert");
            Ok(("1".to_string(), [same, convert]))
        }
        (Class::Difference, Class::Linear) => match converts(right, "1") {
            Some(to_one) => Ok((left.to_string(), [same, to_one])),
            // A difference over a unit: a slope, as dB/K, where the
            // grammar writes one; dB/Hz reads as a density, an absolute
            // level per hertz.
            None => {
                let (unit, convert) = built(quotient(left, right))?;
                if class(&unit) != Class::Slope {
                    return Err(format!(
                        "{unit} would read as a density, an absolute level per unit, where a \
                         difference of levels over a unit is a slope, which no unit writes \
                         over {right}'s dimension"
                    ));
                }
                Ok((unit, convert))
            }
        },
        (_, Class::Difference) => Err(format!(
            "only a difference of levels divides by one, in {right}, into a number"
        )),
        (_, Class::Slope) => Err("nothing divides by a slope".to_string()),
        _ => built(quotient(left, right)),
    }
}

/// `checked`'s value given `values`: in its unit, with nothing to check of
/// units; an error where a value is out of an operation's domain, where a
/// result isn't finite, or where the scope lacks a name's value or gives one
/// that doesn't convert to the unit that the name was checked in, which it is
/// converted to where it does.
pub fn evaluate<L: Clone + fmt::Display>(
    checked: &Checked<L>,
    values: &impl Values,
) -> Result<Value, Error<L>> {
    Ok(Value {
        value: value(checked, values, false)?,
        unit: checked.unit.clone(),
    })
}

/// Like [`evaluate`], but lets non-finite values (`NaN`, `±inf`) propagate
/// through names, conversions and arithmetic instead of refusing them, while
/// still refusing domain errors (division by 0, logarithm of a non-positive
/// value, negative magnitude as a level, negative value to a fractional power,
/// negative power of 0). Used by collection reductions (`greatest`, `least`,
/// `peak_to_peak`), which record a `NaN` member or infinite ends directly.
pub fn evaluate_allowing_nonfinite<L: Clone + fmt::Display>(
    checked: &Checked<L>,
    values: &impl Values,
) -> Result<Value, Error<L>> {
    Ok(Value {
        value: value(checked, values, true)?,
        unit: checked.unit.clone(),
    })
}

fn value<L: Clone + fmt::Display>(
    node: &Checked<L>,
    values: &impl Values,
    allow_nonfinite: bool,
) -> Result<f64, Error<L>> {
    let fail = |message: String| Error {
        at: node.at.clone(),
        message,
    };
    let result = match &node.step {
        Step::Constant(value) => *value,
        Step::Name(path) => {
            let dotted = path.join(".");
            let given = values
                .value(path)
                .ok_or_else(|| fail(format!("no value is named {dotted} here")))?;
            if given.unit == node.unit {
                given.value
            } else {
                let convert = conversion(&given.unit, &node.unit).map_err(|error| {
                    fail(format!(
                        "{dotted} is {} {}, which doesn't convert to {}, its unit as checked: \
                         {error}",
                        given.value, given.unit, node.unit
                    ))
                })?;
                convert.apply(given.value).ok_or_else(|| {
                    fail(format!(
                        "{dotted} is {} {}, which has no level in {}, its unit as checked: a \
                         level is of a magnitude",
                        given.value, given.unit, node.unit
                    ))
                })?
            }
        }
        Step::Negate(operand) => -operand_value(operand, values, allow_nonfinite)?,
        Step::Convert { operand, convert } => {
            converted(operand, *convert, values, allow_nonfinite)?
        }
        Step::Binary {
            op,
            left,
            right,
            convert,
        } => {
            let a = converted(left, convert[0], values, allow_nonfinite)?;
            let b = converted(right, convert[1], values, allow_nonfinite)?;
            match op {
                Binary::Add => a + b,
                Binary::Subtract => a - b,
                Binary::Multiply => a * b,
                Binary::Divide => {
                    if b == 0.0 {
                        return Err(fail(format!("can't divide by {}, which is 0", side(right))));
                    }
                    a / b
                }
                Binary::Power => unreachable!("a power is a step of its own"),
            }
        }
        Step::Power {
            base,
            convert,
            exponent,
        } => {
            let b = converted(base, *convert, values, allow_nonfinite)?;
            let (result, e) = match exponent {
                Exponent::Constant(e) => (raise(b, *e), e.to_f64()),
                Exponent::Evaluated(exponent, convert) => {
                    let e = converted(exponent, *convert, values, allow_nonfinite)?;
                    (b.powf(e), e)
                }
            };
            if result.is_nan() && (!allow_nonfinite || (!b.is_nan() && !e.is_nan())) {
                return Err(fail(format!(
                    "{b} {} has no power {e}: a negative value has no fractional power",
                    base.unit
                )));
            }
            if b == 0.0 && e < 0.0 {
                return Err(fail(format!(
                    "0 {} has no power {e}: a negative power of 0 is infinite",
                    base.unit
                )));
            }
            result
        }
        Step::Call {
            function: Function::ToDecibels(of),
            args,
        } => {
            let (arg, convert) = &args[0];
            let x = value(arg, values, allow_nonfinite)?;
            match convert.apply(x) {
                Some(level) => level,
                None => {
                    let name = match of {
                        Of::Amplitudes => "amplitude_db",
                        Of::Powers => "power_db",
                    };
                    return Err(fail(format!(
                        "can't take {name} of {x} {} (at {}): a ratio's level is of its \
                         magnitude, and a negative ratio has none; take {name}(abs(...)) where \
                         its sign doesn't count",
                        arg.unit, arg.at
                    )));
                }
            }
        }
        Step::Call {
            function: Function::FromDecibels(of),
            args,
        } => {
            // The ratio of -inf dB, too, which is 0; of a finite value, none
            // past the doubles' range, in either evaluation, so that no
            // reduction's member that the evaluation would carry is +inf.
            let (arg, convert) = &args[0];
            let g = value(arg, values, allow_nonfinite)?;
            let ratio = convert.apply(g).expect("a level converts to a ratio");
            if g.is_finite() && !ratio.is_finite() {
                let name = match of {
                    Of::Amplitudes => "amplitude_ratio",
                    Of::Powers => "power_ratio",
                };
                return Err(fail(format!(
                    "can't take {name} of {g} {} (at {}): its ratio is past the doubles' range",
                    arg.unit, arg.at
                )));
            }
            ratio
        }
        Step::Call { function, args } => {
            // `min` and `max` only order their arguments, -inf dB too.
            let ordering = matches!(function, Function::Min | Function::Max);
            let mut xs = Vec::with_capacity(args.len());
            for (arg, convert) in args {
                xs.push(if ordering {
                    ordered(arg, *convert, values, allow_nonfinite, &node.unit)?
                } else {
                    converted(arg, *convert, values, allow_nonfinite)?
                });
            }
            match function {
                Function::Log10 | Function::Ln => {
                    let x = xs[0];
                    if x <= 0.0 {
                        return Err(fail(format!(
                            "{x} {} has no logarithm: a logarithm is of a positive value",
                            args[0].0.unit
                        )));
                    }
                    if *function == Function::Log10 {
                        x.log10()
                    } else {
                        x.ln()
                    }
                }
                Function::Exp => xs[0].exp(),
                Function::Abs => xs[0].abs(),
                Function::Min => {
                    if allow_nonfinite && xs.iter().any(|x| x.is_nan()) {
                        f64::NAN
                    } else {
                        xs.into_iter().fold(f64::INFINITY, f64::min)
                    }
                }
                Function::Max => {
                    if allow_nonfinite && xs.iter().any(|x| x.is_nan()) {
                        f64::NAN
                    } else {
                        xs.into_iter().fold(f64::NEG_INFINITY, f64::max)
                    }
                }
                Function::ToDecibels(_) | Function::FromDecibels(_) => {
                    unreachable!("a conversion is a step of its own")
                }
            }
        }
    };
    let given = result == f64::NEG_INFINITY && zero_ratio(node);
    if !allow_nonfinite && !result.is_finite() && !given {
        return Err(fail(format!(
            "the value is {result} {}, which isn't finite",
            node.unit
        )));
    }
    Ok(result)
}

/// Whether `value` is -inf dB, the level of a ratio of 0, which a comparison
/// and an ordering take as it stands and no other operation takes as an
/// operand (the module's documentation): so that one that a reduction or an
/// estimate's arithmetic reads is refused as the evaluator refuses it.
pub fn is_zero_ratio(value: &Value) -> bool {
    value.value == f64::NEG_INFINITY
        && crate::check_unit(&value.unit).is_ok()
        && class(&value.unit) == Class::Difference
}

/// Why an operation refuses -inf `unit`, a ratio of 0's level, as an
/// operand, `what` saying which: as the evaluator, a reduction and an
/// estimate's arithmetic say it.
pub fn zero_ratio_refusal(unit: &str, what: &str) -> String {
    format!(
        "can't compute with -inf {unit} ({what}), the level of a ratio of 0: a comparison or \
         an ordering, as min, max, greatest and least, takes it as it stands, and so do \
         amplitude_ratio and power_ratio, which give its ratio, 0; no other operation does"
    )
}

/// Whether `node` may give -inf dB, the level of a ratio of 0, which a
/// comparison takes: a conversion to dB, a name of a value in dB, as a
/// derived value that holds one, and `min` and `max` of values in dB.
fn zero_ratio<L>(node: &Checked<L>) -> bool {
    match &node.step {
        Step::Call {
            function: Function::ToDecibels(_),
            ..
        } => true,
        Step::Name(_)
        | Step::Call {
            function: Function::Min | Function::Max,
            ..
        } => class(&node.unit) == Class::Difference,
        _ => false,
    }
}

/// `node`'s value as an operation's operand: refused where it is -inf dB,
/// which a comparison and an ordering take as it stands and no other
/// operation does, but `amplitude_ratio` and `power_ratio`, whose ratio it
/// is; of an evaluation that carries what isn't finite, too, so that no sum
/// or difference with it passes a limit that a value of none would fail.
fn operand_value<L: Clone + fmt::Display>(
    node: &Checked<L>,
    values: &impl Values,
    allow_nonfinite: bool,
) -> Result<f64, Error<L>> {
    let value = value(node, values, allow_nonfinite)?;
    if value == f64::NEG_INFINITY && class(&node.unit) == Class::Difference {
        return Err(Error {
            at: node.at.clone(),
            message: zero_ratio_refusal(&node.unit, &format!("at {}", node.at)),
        });
    }
    Ok(value)
}

/// `node`'s value converted by `convert`, as its operator takes it.
fn converted<L: Clone + fmt::Display>(
    node: &Checked<L>,
    convert: Conversion,
    values: &impl Values,
    allow_nonfinite: bool,
) -> Result<f64, Error<L>> {
    let value = operand_value(node, values, allow_nonfinite)?;
    match convert.apply(value) {
        Some(converted) if allow_nonfinite || converted.is_finite() => Ok(converted),
        _ => Err(no_finite_level(node, value)),
    }
}

/// `node`'s value converted by `convert` into `unit`, as `min` and `max`,
/// which only order their arguments, take it: -inf dB too, which every
/// conversion keeps in its place.
fn ordered<L: Clone + fmt::Display>(
    node: &Checked<L>,
    convert: Conversion,
    values: &impl Values,
    allow_nonfinite: bool,
    unit: &str,
) -> Result<f64, Error<L>> {
    let value = value(node, values, allow_nonfinite)?;
    match convert.apply(value) {
        Some(converted)
            if allow_nonfinite
                || converted.is_finite()
                || (converted == f64::NEG_INFINITY && class(unit) == Class::Difference) =>
        {
            Ok(converted)
        }
        _ => Err(no_finite_level(node, value)),
    }
}

/// Why `node`'s value, `value`, has no level in the unit that its operator
/// converts it to.
fn no_finite_level<L: Clone + fmt::Display>(node: &Checked<L>, value: f64) -> Error<L> {
    Error {
        at: node.at.clone(),
        message: format!(
            "{value} {} has no finite level: a level is of a positive magnitude",
            node.unit
        ),
    }
}

/// `base` to the power `exponent`: a square root exactly, a whole power by
/// multiplication.
fn raise(base: f64, exponent: Rational) -> f64 {
    if exponent == Rational::HALF {
        return base.sqrt();
    }
    match i32::try_from(exponent.num()) {
        Ok(n) if exponent.is_integer() => base.powi(n),
        _ => base.powf(exponent.to_f64()),
    }
}

#[cfg(test)]
#[path = "evaluator_tests.rs"]
mod tests;
