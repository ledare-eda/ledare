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
//! logarithm of 0, a negative value as a level, a division by 0), where a
//! result isn't finite, or where its scope lacks a name's value or gives one
//! that doesn't convert to the unit that the name was checked in. The one
//! value that isn't finite and is given is -inf, of a value in dB or of a
//! level, the level of 0 (below).
//!
//! Two values compare by their difference or by their ratio, and what
//! arithmetic means depends on each operand's kind (decisions/specs.md,
//! "Arithmetic on quantities follows its operands' kinds, ..."):
//!
//! - **Linear** values, as `V`, `K`, `V/V` and `1`, take both: `+` and `-`
//!   take one dimension and give the left operand's unit, the right one
//!   converted into it; `*` and `/` combine units as expressions, as the
//!   crate's `product` and `quotient` do, without reducing them (`A*ohm`,
//!   `V/V`); a number, in `1`, scales a value without changing its unit.
//! - **The absolute temperature** `degC` shifts by a difference, in `K`
//!   (`degC + K` is in degC), and less a value of its dimension is a
//!   difference (`degC - degC` is in K); nothing else, no sum of two, no
//!   scale, product, quotient, power or absolute value.
//! - **A value in `dB`**, a ratio written as its logarithm, takes the ratio's
//!   arithmetic alone: `*` of two is their dB added, `/` their dB
//!   subtracted, and `** n` n times its dB. No `+`, `-`, negation, `abs`, and
//!   no scale by a number, which could mean a fraction of its dB, of its
//!   amplitude or of its power.
//! - **A level** against a reference, as `dBm` or `dBV`, takes three
//!   operations: `level * gain` and `level / gain`, a gain in dB, each a
//!   level, and `level / level`, of one dimension, a gain in dB, the right
//!   one converted into the left's unit. Nothing else, no sum, scale, power
//!   or product of two.
//! - **A compound unit with a logarithmic part,** a slope, as `dB/K`, or a
//!   density, as `dBm/Hz` or `dB/Hz`, takes no arithmetic, and no
//!   arithmetic makes one: a gain in dB over a temperature is refused.
//!
//! `min` and `max` only order their arguments, and take each kind. A value
//! in dB and a linear value share no operation, as `dB` converts to no
//! linear unit; a level and a linear value of its dimension meet in `min`,
//! `max` and `to()`, converted.
//!
//! `to(x, "m")`, `Node::Convert`, states a value in a unit of its dimension,
//! converted as the crate's `convert` converts: a computed value is in the
//! unit that its operators give, `V/(V/m)` of a voltage over a gradient, and
//! a writer who wants it in `m` says so.
//!
//! Four functions convert between a ratio and its level in `dB`, each
//! naming what no unit says, whether the ratio is of amplitudes or of
//! powers: `amplitude_db(x)` and `power_db(x)` give 20 log10 and 10 log10 of
//! a ratio, a number or a quantity of no dimension (`1`, `%`, `V/V`, `A/A`,
//! `F/F`, which are one dimension, as like units cancel), whatever its unit
//! is written as, and `amplitude_ratio(g)` and `power_ratio(g)` give the
//! ratio, in `1`, of a value in `dB`. A
//! negative ratio has no level. A ratio of 0 is -inf dB, and a magnitude of
//! 0 a level of -inf, which compare and compose as the 0 that they are:
//! times or over a finite value, or to a positive power, the result is
//! -inf; a quotient by one is a division by 0, refused as a linear one is,
//! as is one to a power of 0 or less.
//!
//! A value in dB carries beside its unit which ratio it is of where a word
//! says so (`Ratio`, `Decibels`; decisions/specs.md, "A value in dB carries
//! the ratio that its word says it is of, ..."): `check` decides it of each
//! node, once, from its operation and its operands' (`Checked::ratio`), and
//! `evaluate` gives it with the value (`Value::ratio`), so that a reader of
//! a value or of its record never reads an expression's text for it. It is
//! said of a value, never checked against it, takes no part in a value's
//! equality, and changes nothing that an expression computes or refuses.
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
//!
//! A look's column is a second walk of a checked tree, over a plot's rows
//! (`rows`; proposals/done/looks.md, step 13): its names are a plot's vectors,
//! each row's value, and the scope's values, which every row reads alike.
//! An AC plot's vectors are complex, which a scope's `Units::complex` says
//! of a name and the checked tree carries of each node (`Checked::complex`):
//! `+`, `-`, `*`, `/`, a whole power and a scale's conversion take a
//! complex value and give one; `abs(x)` gives its magnitude and three words
//! that a look's columns alone call, `phase(x)`, `real(x)` and `imag(x)`
//! (`PARTS`), its phase in degrees and its parts; every other function, a
//! level and a conversion that isn't a scale refuse one, `sqrt` before it
//! is lowered to a power. A real value is a complex one of no imaginary
//! part to those three words. One dispatch of each function, `dispatch`,
//! serves both walks, which each hold their own domains: `evaluate` refuses
//! a value out of an operation's domain, and the row walk gives that row
//! what IEEE arithmetic gives it, as numpy does.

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

    /// Whether the name's value is complex, as an AC plot's vector is,
    /// which only a look's column reads (`rows`): never, unless a scope
    /// says so.
    fn complex(&self, _name: &[String]) -> bool {
        false
    }

    /// Of a name whose value is in dB, the ratio that it is of, as the
    /// expression that gave it says (`Ratio`): unsaid, unless a scope says
    /// otherwise, as of a requirement or a literal.
    fn ratio(&self, _name: &[String]) -> Ratio {
        Ratio::Unsaid
    }
}

/// The values of the names that an evaluation reads, by their paths. None
/// for a name that it lacks.
pub trait Values {
    fn value(&self, name: &[String]) -> Option<Value>;
}

/// A value and its unit: what an evaluation gives, and a scope's values;
/// and of a value in dB, the ratio that the expression that gave it says
/// that it is of (`Ratio`), unsaid of a value that `new` makes.
#[derive(Clone, Debug)]
pub struct Value {
    pub value: f64,
    pub unit: String,
    pub ratio: Ratio,
}

impl Value {
    pub fn new(value: f64, unit: &str) -> Value {
        Value {
            value,
            unit: unit.to_string(),
            ratio: Ratio::Unsaid,
        }
    }
}

/// Two values are equal where their numbers and their units are, whatever
/// ratio each says that it is of: a ratio is said of a value, never part of
/// what it is, so that `q("0 dB")` and `amplitude_db(1)` are one value, as
/// a limit of one at each condition is one figure (decisions/specs.md, "A
/// value in dB carries the ratio that its word says it is of, ...").
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        self.value == other.value && self.unit == other.unit
    }
}

/// Units by their dotted paths, `requirements.load`.
impl Units for BTreeMap<String, String> {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.get(&name.join(".")).cloned()
    }
}

/// The units of values by their paths' parts, and the ratio that each in
/// dB is of, as each value says (`Value::ratio`): what an evaluation of
/// the values that it reads checks against.
impl Units for BTreeMap<Vec<String>, Value> {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.get(name).map(|value| value.unit.clone())
    }

    fn ratio(&self, name: &[String]) -> Ratio {
        self.get(name).map_or(Ratio::Unsaid, |value| value.ratio)
    }
}

/// Units of a scope, `units`, with the ratio that the names in `ratios`,
/// by their paths' parts, are of, which a checker that keeps the two apart
/// gives a check.
pub struct Said<'a, U> {
    pub units: &'a U,
    pub ratios: &'a BTreeMap<Vec<String>, Ratio>,
}

impl<U: Units> Units for Said<'_, U> {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.units.unit(name)
    }

    fn complex(&self, name: &[String]) -> bool {
        self.units.complex(name)
    }

    fn ratio(&self, name: &[String]) -> Ratio {
        self.ratios
            .get(name)
            .copied()
            .unwrap_or_else(|| self.units.ratio(name))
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
    /// Whether its value is complex, of a row of an AC plot (`rows`).
    complex: bool,
    /// Of a value in dB or a level, the ratio that it is of, as its
    /// operation says (`said`).
    ratio: Ratio,
    step: Step<L>,
}

impl<L> Checked<L> {
    /// The unit of the expression's value.
    pub fn unit(&self) -> &str {
        &self.unit
    }

    /// Of a value in dB, the ratio that its words say that it is of, of
    /// amplitudes or of powers, or that they disagree; of a level, its
    /// unit's (`level_decibels`); unsaid of any other value, and of one in
    /// dB that nothing says of (`said`).
    pub fn ratio(&self) -> Ratio {
        self.ratio
    }

    /// Whether the expression's value is complex, as a row of an AC plot's
    /// vector is: a look's column writes it as its two parts.
    pub fn complex(&self) -> bool {
        self.complex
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
    /// `+`, `-`, `*` or `/`, of the operands' values converted; of values in
    /// dB and of levels, `logarithmic`, `*` their dB added and `/` their dB
    /// subtracted.
    Binary {
        op: Binary,
        logarithmic: bool,
        left: Box<Checked<L>>,
        right: Box<Checked<L>>,
        convert: [Conversion; 2],
    },
    /// A power; of a value in dB, `logarithmic`, its dB times the exponent.
    Power {
        base: Box<Checked<L>>,
        convert: Conversion,
        exponent: Exponent<L>,
        logarithmic: bool,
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
    ToDecibels(Decibels),
    /// `amplitude_ratio` and `power_ratio`: the ratio of a value in dB.
    FromDecibels(Decibels),
    /// `phase`, `real` and `imag`, which a look's columns alone call
    /// (`PARTS`): a value's phase in degrees, within -180 and 180, its real
    /// part and its imaginary part.
    Phase,
    Real,
    Imag,
}

/// Which ratio a value in dB is of, of amplitudes or of powers, which no
/// unit of dB says and the word that converts a ratio does (decisions/
/// specs.md, "A value in dB carries the ratio that its word says it is of,
/// ..."): `amplitude_db(x)` an amplitude's and `power_db(x)` a power's,
/// and of a level against a reference its linear unit's
/// (`level_decibels`). Nothing reads it of a value but to show it: a
/// margin in dB written as the ratio that it stands for, at 20 or 10 dB a
/// decade.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Decibels {
    Amplitude,
    Power,
}

impl Decibels {
    /// Its decibels a decade: 20 of a ratio of amplitudes, 10 of one of
    /// powers.
    pub fn multiplier(self) -> f64 {
        match self {
            Decibels::Amplitude => 20.0,
            Decibels::Power => 10.0,
        }
    }
}

/// The ratio that levels in `unit`, against a reference, alone or of a
/// density, are of, by their linear unit's power degree: an amplitude's of
/// `dBV`, a power's of `dBm` and of `dBm/Hz`; none of `dB`, which says
/// neither, of `dB/Hz`, of a linear unit and of no unit. The one rule of a
/// level's ratio, which a checked value's and the verification view's
/// read.
pub fn level_decibels(unit: &str) -> Option<Decibels> {
    let referenced =
        crate::kind(unit) == Ok("level") && crate::unspecified_ratio_level(unit) == Ok(false);
    if !referenced {
        return None;
    }
    let degree = crate::power_degree(&crate::normative(unit).ok()?).ok()?;
    if degree == Rational::HALF {
        Some(Decibels::Amplitude)
    } else if degree == Rational::ONE {
        Some(Decibels::Power)
    } else {
        None
    }
}

/// What a value in dB says of the ratio that it is of: nothing, as a
/// literal in dB, a requirement and a linear value; one word's ratio, or a
/// level's, an amplitude's or a power's (`Decibels`); or that words
/// disagree, an amplitude's and a power's, as of `amplitude_db(a) *
/// power_db(b)`, which nothing that composes it after makes either.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Ratio {
    #[default]
    Unsaid,
    Of(Decibels),
    Conflict,
}

impl Ratio {
    /// What `self` and `other`, the operands of one operation or the
    /// members of one reduction, say together: what one says where the
    /// other says nothing, as a literal in dB beside a gain leaves the gain
    /// its word's; one word's of two of it; and a conflict of two words
    /// that differ, or of either a conflict, which nothing after resolves.
    /// It is the same however values are grouped and ordered, so that
    /// `(a * p) * r` and `a * (p * r)` say one thing.
    pub fn with(self, other: Ratio) -> Ratio {
        match (self, other) {
            (Ratio::Unsaid, said) | (said, Ratio::Unsaid) => said,
            (Ratio::Of(a), Ratio::Of(b)) if a == b => Ratio::Of(a),
            _ => Ratio::Conflict,
        }
    }

    /// The ratio that it says, of one word or a level; none where it says
    /// none, and where words disagree.
    pub fn decibels(self) -> Option<Decibels> {
        match self {
            Ratio::Of(said) => Some(said),
            Ratio::Unsaid | Ratio::Conflict => None,
        }
    }
}

/// What values say together of the ratio that they are of, `said` of each,
/// each beside the others (`Ratio::with`): unsaid of none.
pub fn agreed(said: impl IntoIterator<Item = Ratio>) -> Ratio {
    said.into_iter().fold(Ratio::Unsaid, Ratio::with)
}

/// The ratio that a value in `unit` is of, where what made it says `said`:
/// of a level against a reference, alone or of a density, its unit's
/// (`level_decibels`), whatever is said; of a value in dB, `said`; of any
/// other value, of a unit that the registry doesn't read too, unsaid.
pub fn decibels_of(unit: &str, said: Ratio) -> Ratio {
    if let Some(level) = level_decibels(unit) {
        return Ratio::Of(level);
    }
    match parse(unit).map(|parsed| crate::FieldKind::of(&parsed.kind)) {
        Ok(crate::FieldKind::Decibel) => said,
        _ => Ratio::Unsaid,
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

/// The functions that only a look's columns call, which `FUNCTIONS`
/// doesn't list, so that a bench's and a spec's expressions refuse them as
/// any name of no function: a value's phase in degrees and its two parts,
/// each of a complex value, as an AC plot's vectors are, or of a real one,
/// a complex value of no imaginary part (proposals/done/looks.md, step 13).
pub const PARTS: &[&str] = &["imag", "phase", "real"];

/// The unit of a phase, `phase(x)`'s.
pub const PHASE_UNIT: &str = "deg";

/// What arithmetic on a value means (the module's documentation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Linear,
    /// `degC` alone.
    Absolute,
    /// `dB`, a ratio written as its logarithm.
    Decibel,
    /// A level against a reference, alone: `dBm`, `dBV`.
    Level,
    /// A compound unit with a logarithmic part: a slope, `dB/K`, or a
    /// density, `dBm/Hz` or `dB/Hz`.
    Compound,
}

/// The class of a value in `unit`, by the kinds that a field states
/// (`crate::FieldKind`), the absolute temperature apart from the linear.
fn class(unit: &str) -> Class {
    let parsed = parse(unit).expect("a checked unit parses");
    if let Kind::Absolute(_) = parsed.kind {
        return Class::Absolute;
    }
    match crate::FieldKind::of(&parsed.kind) {
        crate::FieldKind::Linear => Class::Linear,
        crate::FieldKind::Decibel => Class::Decibel,
        crate::FieldKind::Level => Class::Level,
        crate::FieldKind::Compound => Class::Compound,
    }
}

/// The conversion from `from` to `to`, where a value of the one converts to
/// the other.
fn converts(from: &str, to: &str) -> Option<Conversion> {
    conversion(from, to).ok()
}

/// Whether `unit` is linear of no dimension, a ratio's, as `amplitude_db`
/// and `power_db` take: `1`, `%`, `ppm`, and, as like units cancel, `V/V`
/// and `F/F`.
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
fn what(class: Class) -> String {
    match class {
        Class::Level => "a level".to_string(),
        Class::Absolute => "an absolute temperature".to_string(),
        Class::Decibel => format!("a value in {}", registry().ratio_level),
        Class::Compound => "a compound unit with a logarithmic part".to_string(),
        Class::Linear => "a linear value".to_string(),
    }
}

/// Why a value in `unit`, a compound unit with a logarithmic part, takes no
/// operation, and what a spec does with one.
fn no_arithmetic(unit: &str) -> String {
    format!(
        "{unit} is a compound unit with a logarithmic part, which takes no arithmetic: compare \
         it, or hold it to a limit or a range in its unit"
    )
}

/// Why `unit`, an absolute temperature, takes no scale, nor stands in a
/// product or a quotient; `by_number` where the other operand is
/// dimensionless.
fn unscaled(unit: &str, by_number: bool) -> String {
    if by_number {
        format!(
            "an absolute temperature takes no scale: scale a difference, in {}, as {unit} - \
             {unit}",
            differences(unit)
        )
    } else {
        format!(
            "an absolute temperature stands in no product or quotient: compute with a \
             difference, in {}",
            differences(unit)
        )
    }
}

/// Why a number, or any value of no dimension, never scales a value in dB,
/// and what to write for each of the things that it could mean, and for a
/// ratio that composes with it.
fn no_scale_of_decibels() -> String {
    let db = &registry().ratio_level;
    format!(
        "a number never scales a value in {db}, as 0.9 * x could mean 0.9 of its {db}, 90 % of \
         its amplitude or 90 % of its power: write x ** 0.9 for 0.9 of its {db}, or \
         amplitude_db(0.9 * amplitude_ratio(x)) or power_db(0.9 * power_ratio(x)) for 90 % of \
         its amplitude or of its power; a ratio r composes with it in {db}, amplitude_db(r) * x \
         or power_db(r) * x"
    )
}

/// Why a value in dB and `linear`, a linear unit, share no operation, and
/// what converts between them where `linear` is a ratio's.
fn no_mixing(linear: &str) -> String {
    let db = &registry().ratio_level;
    if dimensionless(linear) {
        format!(
            "a value in {db} and a linear value share no arithmetic: amplitude_db(x) or \
             power_db(x) states a ratio in {db}, and amplitude_ratio(g) or power_ratio(g) a value \
             in {db} as a ratio, of amplitudes or of powers"
        )
    } else {
        format!(
            "a value in {db} and a linear value share no arithmetic: a value in {db} composes \
             with another in {db} or with a level"
        )
    }
}

/// Why a level, in `level`, and a linear value, in `linear`, share no
/// operation of `+`, `-`, `*` or `/`, and how its value computes with it;
/// `by_number` where the linear value is dimensionless.
fn level_and_linear(level: &str, linear: &str, by_number: bool) -> String {
    let db = &registry().ratio_level;
    let of = linear_of(level);
    if by_number {
        format!(
            "a number never scales a level, as 2 times 10 dBm isn't 20 dBm: shift it by a gain \
             in {db}, level * gain, or scale its value in {of}, to(x, \"{of}\")"
        )
    } else if converts(linear, level).is_some() {
        format!(
            "a level composes with a gain in {db} alone, and meets a linear value of its \
             dimension in a comparison and in to(): compute with its value in {of}, to(x, \
             \"{of}\")"
        )
    } else {
        format!(
            "a level composes with a gain in {db} alone, level * gain or level / gain: compute \
             with its value in {of}, to(x, \"{of}\")"
        )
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
        let checked = self.node(expr).map(|mut checked| {
            checked.ratio = decibels_of(&checked.unit, self.said(&checked));
            checked
        });
        self.depth -= 1;
        checked
    }

    /// What `checked`'s operation says of the ratio that its value is of,
    /// which its unit then keeps where it is in dB (`decibels_of`), each
    /// node's once: `amplitude_db(...)` an amplitude's and `power_db(...)` a
    /// power's; a name what its scope says; a literal nothing, of a level
    /// its unit what it says; a sum, a difference, a product, a quotient and
    /// `min` and `max` what their operands say together (`agreed`), so that
    /// values in dB of two words say that they disagree; a power, a
    /// conversion and a sign what their operand says; every other function,
    /// of a value of no dB, nothing.
    fn said(&self, checked: &Checked<L>) -> Ratio {
        match &checked.step {
            Step::Constant(_) => Ratio::Unsaid,
            Step::Name(path) => self.units.ratio(path),
            Step::Negate(operand) | Step::Convert { operand, .. } => operand.ratio,
            Step::Power { base, .. } => base.ratio,
            Step::Binary { left, right, .. } => left.ratio.with(right.ratio),
            Step::Call {
                function: Function::ToDecibels(of),
                ..
            } => Ratio::Of(*of),
            Step::Call {
                function: Function::Min | Function::Max,
                args,
            } => agreed(args.iter().map(|(arg, _)| arg.ratio)),
            Step::Call { .. } => Ratio::Unsaid,
        }
    }

    fn node(&mut self, expr: &Expr<L>) -> Option<Checked<L>> {
        let at = &expr.at;
        let made = |unit: String, step: Step<L>| Checked {
            at: at.clone(),
            unit,
            complex: false,
            ratio: Ratio::Unsaid,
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
                let db = &registry().ratio_level;
                let refusal = match class(&checked.unit) {
                    _ if *op == Unary::Plus => return Some(checked),
                    // A negative literal, as -10 dBm or -3 dB, is a value,
                    // not a negation.
                    _ if literal => None,
                    Class::Linear => None,
                    Class::Absolute => Some(unscaled(&checked.unit, true)),
                    Class::Decibel => Some(format!(
                        "a value in {db} composes by ratio, and has no negation: the inverse \
                         ratio, of its {db} negated, is q(\"0 {db}\") / x"
                    )),
                    Class::Level => Some(format!(
                        "a level has no negation: it composes with a gain in {db}, level * gain \
                         or level / gain"
                    )),
                    Class::Compound => Some(no_arithmetic(&checked.unit)),
                };
                match refusal {
                    Some(why) => {
                        let message = format!("can't negate {}: {why}", side(&checked));
                        self.fail(at, message)
                    }
                    None => {
                        let complex = checked.complex;
                        Some(Checked {
                            complex,
                            ..made(checked.unit.clone(), Step::Negate(Box::new(checked)))
                        })
                    }
                }
            }
            Node::Binary(op, left, right) => {
                let (left_checked, right_checked) = (self.check(left), self.check(right));
                let (left_checked, right_checked) = (left_checked?, right_checked?);
                if *op == Binary::Power {
                    return self.power(at, left_checked, right_checked, constant(right));
                }
                if left_checked.complex || right_checked.complex {
                    return self.complex_binary(at, *op, left_checked, right_checked);
                }
                match op {
                    Binary::Add | Binary::Subtract => {
                        self.shift(at, *op, left_checked, right_checked)
                    }
                    Binary::Multiply => self.product(at, left_checked, right_checked),
                    Binary::Divide => self.quotient(at, left_checked, right_checked),
                    Binary::Power => unreachable!("a power is checked above"),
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
            Ok(convert) if checked.complex && !scales(convert) => {
                let message = format!(
                    "can't state {}, which is complex, in {unit}: {}",
                    side(&checked),
                    COMPLEX_SCALES
                );
                self.fail(at, message)
            }
            Ok(convert) => Some(Checked {
                at: at.clone(),
                unit: unit.to_string(),
                complex: checked.complex,
                ratio: Ratio::Unsaid,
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
                        .to_string()
                } else if Conversion::level_to_ratio(&parsed, 20.0).is_some()
                    && Conversion::ratio_to_level(&target, 20.0).is_some()
                {
                    // A conversion gives a ratio in 1, of every ratio's
                    // dimension, V/V's too, as like units cancel.
                    "; amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio, of \
                     amplitudes or of powers"
                        .to_string()
                } else {
                    String::new()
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
            complex: self.units.complex(path),
            ratio: Ratio::Unsaid,
            step,
        };
        match self.units.unit(path) {
            None => self.fail(at, format!("nothing is named {dotted} here")),
            Some(unit) => match crate::check_unit(&unit) {
                Ok(()) if self.units.complex(path) && class(&unit) != Class::Linear => self.fail(
                    at,
                    format!(
                        "{dotted} is complex in {unit}, which is {}: a complex value is linear",
                        what(class(&unit))
                    ),
                ),
                Ok(()) => Some(made(unit, Step::Name(path.to_vec()))),
                Err(error) => self.fail(
                    at,
                    format!("{dotted}'s unit, as its scope gives it, is none: {error}"),
                ),
            },
        }
    }

    /// `left + right` or `left - right`: of one dimension, in `left`'s
    /// unit; an absolute temperature shifted by a difference of its unit,
    /// either side of `+`, as `+` commutes, in the temperature's unit, or
    /// less a value of its dimension, a difference. A value in dB, a level
    /// and a compound unit with a logarithmic part take neither, each
    /// refusal saying what composes them instead.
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
            && lc == Class::Absolute
            && let Some(convert) = converts(&right.unit, &left.unit)
        {
            let unit = differences(&left.unit);
            return Some(binary(
                at,
                (op, false),
                unit,
                left,
                right,
                [Conversion::Identity, convert],
            ));
        }
        let by = differences(&left.unit);
        let takes = matches!(lc, Class::Linear | Class::Absolute) && rc == Class::Linear;
        if takes && let Some(convert) = converts(&right.unit, &by) {
            let unit = left.unit.clone();
            return Some(binary(
                at,
                (op, false),
                unit,
                left,
                right,
                [Conversion::Identity, convert],
            ));
        }
        // A difference plus an absolute temperature is the temperature
        // shifted, as the sum the other way round is.
        if !subtract
            && lc == Class::Linear
            && rc == Class::Absolute
            && let Some(convert) = converts(&left.unit, &differences(&right.unit))
        {
            let unit = right.unit.clone();
            return Some(binary(
                at,
                (op, false),
                unit,
                left,
                right,
                [convert, Conversion::Identity],
            ));
        }
        let (l, r) = (&left.unit, &right.unit);
        let one = |of: &str| converts(r, of).is_some();
        let db = &registry().ratio_level;
        let operation = if subtract {
            "a subtraction"
        } else {
            "an addition"
        };
        let reason = match (lc, rc) {
            (Class::Compound, _) => no_arithmetic(l),
            (_, Class::Compound) => no_arithmetic(r),
            (Class::Decibel, Class::Decibel) if subtract => format!(
                "values in {db} compose by ratio, and how two differ is their ratio: write a / b, \
                 which subtracts their {db}"
            ),
            (Class::Decibel, Class::Decibel) => {
                format!("values in {db} compose by ratio: write a * b, which adds their {db}")
            }
            (Class::Level, Class::Decibel) if subtract => format!(
                "a level composes with a gain by ratio: write level / gain, which subtracts the \
                 gain's {db}"
            ),
            (Class::Level, Class::Decibel) | (Class::Decibel, Class::Level) if !subtract => {
                format!(
                    "a level composes with a gain by ratio: write level * gain, which adds the \
                     gain's {db}"
                )
            }
            (Class::Decibel, Class::Level) => format!(
                "a level composes with a gain in {db} by ratio, level * gain and level / gain, \
                 each a level"
            ),
            (Class::Level, Class::Level) if one(l) && subtract => format!(
                "how two levels differ is their ratio, a gain in {db}: write a / b, which \
                 subtracts their {db}"
            ),
            (Class::Level, Class::Level) if one(l) => format!(
                "two levels have no sum: their values add in {o}, to(a, \"{o}\") + to(b, \
                 \"{o}\")",
                o = linear_of(l)
            ),
            (Class::Level, Class::Level) => {
                "they are levels of different dimensions, which share no arithmetic".to_string()
            }
            (Class::Level, Class::Linear) => level_and_linear(l, r, false),
            (Class::Linear, Class::Level) => level_and_linear(r, l, false),
            (Class::Decibel, Class::Linear) => no_mixing(r),
            (Class::Linear, Class::Decibel) => no_mixing(l),
            (Class::Decibel, Class::Absolute) | (Class::Level, Class::Absolute) => {
                format!("{} composes by ratio, with a value in {db}", what(lc))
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
            Ok((unit, convert, logarithmic)) => Some(binary(
                at,
                (Binary::Multiply, logarithmic),
                unit,
                left,
                right,
                convert,
            )),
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
            Ok((unit, convert, logarithmic)) => Some(binary(
                at,
                (Binary::Divide, logarithmic),
                unit,
                left,
                right,
                convert,
            )),
            Err(reason) => {
                let message = format!("can't divide {} by {}: {reason}", side(&left), side(&right));
                self.fail(at, message)
            }
        }
    }

    /// `left op right`, `+`, `-`, `*` or `/`, of which one is complex or
    /// both: of linear values alone, as an AC plot's vectors are, combined
    /// as two real values' units are, each converted by a scale, and
    /// complex.
    fn complex_binary(
        &mut self,
        at: &L,
        op: Binary,
        left: Checked<L>,
        right: Checked<L>,
    ) -> Option<Checked<L>> {
        let (first, joined, second) = match op {
            Binary::Add => (&left, "add", &right),
            Binary::Subtract => (&right, "subtract", &left),
            Binary::Multiply => (&left, "multiply", &right),
            _ => (&left, "divide", &right),
        };
        let word = match op {
            Binary::Add => "to",
            Binary::Subtract => "from",
            _ => "by",
        };
        for operand in [&left, &right] {
            let class = class(&operand.unit);
            if class != Class::Linear {
                let message = format!(
                    "can't {joined} {} {word} {}: {} is {}, and a complex value combines with \
                     linear values alone",
                    side(first),
                    side(second),
                    side(operand),
                    what(class)
                );
                return self.fail(at, message);
            }
        }
        let mut checked = match op {
            Binary::Add | Binary::Subtract => self.shift(at, op, left, right),
            Binary::Multiply => self.product(at, left, right),
            _ => self.quotient(at, left, right),
        }?;
        if let Step::Binary { convert, .. } = &checked.step
            && !convert.iter().all(|found| scales(*found))
        {
            return self.fail(at, COMPLEX_SCALES.to_string());
        }
        checked.complex = true;
        Some(checked)
    }

    /// `base ** exponent`: a number's to any number; a linear value's to a
    /// constant, `constant`, the exponent read exactly; a complex value's
    /// to a whole number alone.
    fn power(
        &mut self,
        at: &L,
        base: Checked<L>,
        exponent: Checked<L>,
        constant: Option<Rational>,
    ) -> Option<Checked<L>> {
        if exponent.complex {
            let message = format!(
                "can't raise {} to {}, which is complex: an exponent is a real number, of unit 1",
                side(&base),
                side(&exponent)
            );
            return self.fail(at, message);
        }
        if base.complex {
            return self.complex_power(at, base, exponent, constant);
        }
        let Some(to_one) = converts(&exponent.unit, "1") else {
            let message = format!(
                "can't raise {} to {}: an exponent is a number, of unit 1",
                side(&base),
                side(&exponent)
            );
            return self.fail(at, message);
        };
        // A number's power, and a value in dB's, its dB times the exponent,
        // whose unit no exponent changes.
        let decibels = class(&base.unit) == Class::Decibel;
        if dimensionless(&base.unit) || decibels {
            let (unit, convert) = if decibels {
                (base.unit.clone(), Conversion::Identity)
            } else {
                let convert =
                    converts(&base.unit, "1").expect("a dimensionless unit converts to 1");
                ("1".to_string(), convert)
            };
            return Some(Checked {
                at: at.clone(),
                unit,
                complex: false,
                ratio: Ratio::Unsaid,
                step: Step::Power {
                    base: Box::new(base),
                    convert,
                    exponent: Exponent::Evaluated(Box::new(exponent), to_one),
                    logarithmic: decibels,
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

    /// `base ** exponent` of a complex `base`: to a whole number,
    /// `constant`, alone, which multiplication gives, of a linear value, and
    /// complex.
    fn complex_power(
        &mut self,
        at: &L,
        base: Checked<L>,
        exponent: Checked<L>,
        constant: Option<Rational>,
    ) -> Option<Checked<L>> {
        let whole = constant.filter(|found| found.is_integer());
        let (Some(whole), Some(_)) = (whole, converts(&exponent.unit, "1")) else {
            let message = format!(
                "can't raise {}, which is complex, to the power at {}: a complex value takes a \
                 whole power, written as a number, as 2 or -1",
                side(&base),
                exponent.at
            );
            return self.fail(at, message);
        };
        if let Some(convert) = converts(&base.unit, "1") {
            return Some(Checked {
                at: at.clone(),
                unit: "1".to_string(),
                complex: true,
                ratio: Ratio::Unsaid,
                step: Step::Power {
                    base: Box::new(base),
                    convert,
                    exponent: Exponent::Constant(whole),
                    logarithmic: false,
                },
            });
        }
        let exponent_at = exponent.at.clone();
        let mut checked = self.raised(at, base, whole, Some(&exponent_at))?;
        checked.complex = true;
        Some(checked)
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
        if class == Class::Decibel {
            return Some(Checked {
                at: at.clone(),
                unit: base.unit.clone(),
                complex: false,
                ratio: Ratio::Unsaid,
                step: Step::Power {
                    base: Box::new(base),
                    convert: Conversion::Identity,
                    exponent: Exponent::Constant(exponent),
                    logarithmic: true,
                },
            });
        }
        if class != Class::Linear {
            let why = match class {
                Class::Level => {
                    let of = linear_of(&base.unit);
                    format!(
                        "a level has none, as q(\"0 dBm\") ** 2 would be 0 dBm, and of the same \
                         power written -30 dBW, -60 dBW: raise its value in {of}, to(x, \
                         \"{of}\") ** n"
                    )
                }
                Class::Compound => no_arithmetic(&base.unit),
                _ => format!("{} has none", what(class)),
            };
            let message = format!("can't raise {} to a power: {why}", side(&base));
            return self.fail(at, message);
        }
        match power(&base.unit, exponent) {
            Ok(unit) => Some(Checked {
                at: at.clone(),
                unit,
                complex: false,
                ratio: Ratio::Unsaid,
                step: Step::Power {
                    base: Box::new(base),
                    convert: Conversion::Identity,
                    exponent: Exponent::Constant(exponent),
                    logarithmic: false,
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
            "amplitude_db" => Some(Function::ToDecibels(Decibels::Amplitude)),
            "power_db" => Some(Function::ToDecibels(Decibels::Power)),
            "amplitude_ratio" => Some(Function::FromDecibels(Decibels::Amplitude)),
            "power_ratio" => Some(Function::FromDecibels(Decibels::Power)),
            "phase" => Some(Function::Phase),
            "real" => Some(Function::Real),
            "imag" => Some(Function::Imag),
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
        // Of a complex value, its magnitude, its phase and its parts alone,
        // each real; `sqrt` refuses one before it is lowered to a power.
        let takes_complex = matches!(
            function,
            Some(Function::Abs | Function::Phase | Function::Real | Function::Imag)
        );
        if !takes_complex && let Some(complex) = args.iter().find(|arg| arg.complex) {
            let message = format!(
                "{name} takes a real value, and {} is complex, as an AC plot's vectors are: take \
                 it of abs(x), its magnitude, phase(x), real(x) or imag(x)",
                side(complex)
            );
            return self.fail(at, message);
        }
        let made =
            |unit: String, function: Function, args: Vec<(Checked<L>, Conversion)>| Checked {
                at: at.clone(),
                unit,
                complex: false,
                ratio: Ratio::Unsaid,
                step: Step::Call { function, args },
            };
        let Some(function) = function else {
            let arg = args.remove(0);
            if dimensionless(&arg.unit) {
                let convert = converts(&arg.unit, "1").expect("a dimensionless unit converts to 1");
                return Some(Checked {
                    at: at.clone(),
                    unit: "1".to_string(),
                    complex: false,
                    ratio: Ratio::Unsaid,
                    step: Step::Power {
                        base: Box::new(arg),
                        convert,
                        exponent: Exponent::Constant(Rational::HALF),
                        logarithmic: false,
                    },
                });
            }
            return self.raised(at, arg, Rational::HALF, None);
        };
        match function {
            Function::Log10 | Function::Ln | Function::Exp => {
                let arg = args.remove(0);
                let Some(convert) = converts(&arg.unit, "1") else {
                    let db = &registry().ratio_level;
                    let hint = if class(&arg.unit) == Class::Decibel {
                        format!(
                            ": a value in {db} is a ratio's logarithm already, and \
                             amplitude_ratio(x) or power_ratio(x) states its ratio"
                        )
                    } else {
                        String::new()
                    };
                    let message = format!(
                        "{name} takes a value of no dimension, as 2, 50 % or 2 V/V, not \
                         {}{hint}",
                        side(&arg)
                    );
                    return self.fail(at, message);
                };
                Some(made("1".to_string(), function, vec![(arg, convert)]))
            }
            Function::Abs => {
                let arg = args.remove(0);
                let db = &registry().ratio_level;
                let why = match class(&arg.unit) {
                    Class::Linear => None,
                    Class::Absolute => Some(format!(
                        "an absolute temperature has no absolute value; take it of a \
                         difference, in {}",
                        differences(&arg.unit)
                    )),
                    Class::Decibel => Some(format!(
                        "a value in {db} composes by ratio, and has no absolute value: max(x, \
                         q(\"0 {db}\") / x), the greater of its ratio and its inverse, is its \
                         {db} without their sign"
                    )),
                    Class::Level => Some(
                        "a level has no absolute value: it is a magnitude's already".to_string(),
                    ),
                    Class::Compound => Some(no_arithmetic(&arg.unit)),
                };
                if let Some(why) = why {
                    let message = format!("can't take abs of {}: {why}", side(&arg));
                    return self.fail(at, message);
                }
                let unit = arg.unit.clone();
                Some(made(unit, function, vec![(arg, Conversion::Identity)]))
            }
            Function::Phase | Function::Real | Function::Imag => {
                let arg = args.remove(0);
                let class = class(&arg.unit);
                if class != Class::Linear {
                    let message = format!(
                        "can't take {name} of {}: {} has no phase and no parts, which are of a \
                         linear value's, as an AC plot's vectors are",
                        side(&arg),
                        what(class)
                    );
                    return self.fail(at, message);
                }
                let unit = if function == Function::Phase {
                    PHASE_UNIT.to_string()
                } else {
                    arg.unit.clone()
                };
                Some(made(unit, function, vec![(arg, Conversion::Identity)]))
            }
            Function::Min | Function::Max => {
                // Every argument converts to every other, which the first
                // states: a level to its linear unit, and dB to nothing but
                // dB.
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
                                 dimension{}",
                                side(other),
                                side(&arg),
                                unordered(&other.unit, &arg.unit)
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

/// What converts two arguments of `min` or `max` in `a` and `b`, which
/// don't convert to each other, where a conversion names it: of a value in
/// dB beside a ratio or a number, the four that state one as the other.
fn unordered(a: &str, b: &str) -> &'static str {
    let (a, b) = (
        parse(a).expect("a checked unit parses"),
        parse(b).expect("a checked unit parses"),
    );
    let apart = |x: &crate::unit::Unit, y: &crate::unit::Unit| {
        Conversion::ratio_to_level(x, 20.0).is_some()
            && Conversion::level_to_ratio(y, 20.0).is_some()
    };
    if apart(&a, &b) || apart(&b, &a) {
        "; a value in dB and a linear value aren't ordered: amplitude_db(x) or power_db(x) \
         states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a \
         ratio, of amplitudes or of powers"
    } else {
        ""
    }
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
    if class(unit) == Class::Decibel {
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
        "{name} takes a ratio, a number or a quantity of no dimension, as 2, 50 % or 2 V/V"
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
    if dimensionless(unit) {
        return format!(
            "it takes a value in {ratio_level}, as q(\"6 {ratio_level}\"), and a number or a \
             quantity of no dimension is a ratio already"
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

/// A binary node, `op` of the operands' values, `logarithmic` where it
/// composes values in dB or levels by ratio.
fn binary<L: Clone>(
    at: &L,
    (op, logarithmic): (Binary, bool),
    unit: String,
    left: Checked<L>,
    right: Checked<L>,
    convert: [Conversion; 2],
) -> Checked<L> {
    Checked {
        at: at.clone(),
        unit,
        complex: false,
        ratio: Ratio::Unsaid,
        step: Step::Binary {
            op,
            logarithmic,
            left: Box::new(left),
            right: Box::new(right),
            convert,
        },
    }
}

/// A product's or a quotient's unit, the conversions of its operands'
/// values, and whether it composes values in dB or levels by ratio.
type Composed = (String, [Conversion; 2], bool);

/// Why `left` and `right`, of the classes `lc` and `rc`, of which one is
/// neither linear nor a value in dB, share no product or quotient: a
/// compound unit with a logarithmic part takes none, an absolute
/// temperature none, and a level none but with a gain in dB.
fn no_product(left: &str, lc: Class, right: &str, rc: Class) -> Option<String> {
    for (unit, class, other, other_class) in [(left, lc, right, rc), (right, rc, left, lc)] {
        match class {
            Class::Compound => return Some(no_arithmetic(unit)),
            Class::Absolute => return Some(unscaled(unit, dimensionless(other))),
            Class::Level if other_class == Class::Linear => {
                return Some(level_and_linear(unit, other, dimensionless(other)));
            }
            Class::Level if other_class == Class::Absolute => {
                return Some(unscaled(other, false));
            }
            Class::Decibel if other_class == Class::Linear => {
                return Some(if dimensionless(other) {
                    no_scale_of_decibels()
                } else {
                    no_mixing(other)
                });
            }
            _ => {}
        }
    }
    None
}

/// The unit of a product of values in `left` and `right`, the conversions
/// of their values, and whether it composes by ratio; or why there is none.
/// Of two values in dB, in dB, their dB added; of a level and a gain in dB,
/// in the level's unit, either way round, as the product of a gain and a
/// level is one product.
fn product_of(left: &str, right: &str) -> Result<Composed, String> {
    let (lc, rc) = (class(left), class(right));
    if let Some(why) = no_product(left, lc, right, rc) {
        return Err(why);
    }
    let same = Conversion::Identity;
    match (lc, rc) {
        (Class::Decibel, Class::Decibel) | (Class::Level, Class::Decibel) => {
            Ok((left.to_string(), [same, same], true))
        }
        (Class::Decibel, Class::Level) => Ok((right.to_string(), [same, same], true)),
        (Class::Level, Class::Level) => {
            let of = linear_of(left);
            Err(format!(
                "a product of two levels is nothing, as q(\"0 dBm\") * q(\"0 dBm\") would be 0 \
                 dBm: multiply their values in {of}, to(a, \"{of}\") * to(b, \"{of}\")"
            ))
        }
        _ if left == "1" => Ok((right.to_string(), [same, same], false)),
        _ if right == "1" => Ok((left.to_string(), [same, same], false)),
        _ => product(left, right)
            .map(|unit| (unit, [same, same], false))
            .map_err(|error| error.to_string()),
    }
}

/// The unit of a quotient of values in `left` and `right`, the conversions
/// of their values, and whether it composes by ratio; or why there is none.
/// Of two values in dB, in dB, their dB subtracted; of a level over a gain
/// in dB, in the level's unit; of two levels of one dimension, a gain in
/// dB, the right one converted into the left's unit.
fn quotient_of(left: &str, right: &str) -> Result<Composed, String> {
    let (lc, rc) = (class(left), class(right));
    let db = &registry().ratio_level;
    // Over a unit, a value in dB would be a slope or a density, which no
    // arithmetic makes; over a value of no dimension, it meets a linear
    // value.
    if lc == Class::Decibel && rc == Class::Linear && !dimensionless(right) {
        return Err(format!(
            "{db} over {right} would be a compound unit with a logarithmic part, a slope or a \
             density, which no arithmetic makes"
        ));
    }
    if lc == Class::Linear && rc == Class::Decibel && dimensionless(left) {
        return Err(format!(
            "a number over a value in {db} is nothing: the inverse ratio, of its {db} negated, is \
             q(\"0 {db}\") / x"
        ));
    }
    if let Some(why) = no_product(left, lc, right, rc) {
        return Err(why);
    }
    let same = Conversion::Identity;
    match (lc, rc) {
        (Class::Decibel, Class::Decibel) | (Class::Level, Class::Decibel) => {
            Ok((left.to_string(), [same, same], true))
        }
        (Class::Level, Class::Level) => match converts(right, left) {
            Some(convert) => Ok((db.clone(), [same, convert], true)),
            None => Err("they are levels of different dimensions, which have no ratio".to_string()),
        },
        (Class::Decibel, Class::Level) => Err(format!(
            "a value in {db} over a level is nothing: level / gain is a level, and level / level \
             a gain in {db}"
        )),
        _ if right == "1" => Ok((left.to_string(), [same, same], false)),
        _ => quotient(left, right)
            .map(|unit| (unit, [same, same], false))
            .map_err(|error| error.to_string()),
    }
}

/// `checked`'s value given `values`: in its unit, of the ratio that it says
/// a value in dB is of (`Checked::ratio`), with nothing to check of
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
        ratio: checked.ratio,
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
        ratio: checked.ratio,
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
        Step::Name(path) if node.complex => {
            return Err(fail(format!(
                "{} is complex, and a value's evaluation is of real values: a look's column is \
                 evaluated over its plot's rows",
                path.join(".")
            )));
        }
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
        Step::Negate(operand) => -value(operand, values, allow_nonfinite)?,
        Step::Convert { operand, convert } => {
            converted(operand, *convert, values, allow_nonfinite)?
        }
        Step::Binary {
            op,
            logarithmic,
            left,
            right,
            convert,
        } => {
            let a = converted(left, convert[0], values, allow_nonfinite)?;
            let b = converted(right, convert[1], values, allow_nonfinite)?;
            match (op, logarithmic) {
                (Binary::Add, _) => a + b,
                (Binary::Subtract, _) => a - b,
                // Values in dB and levels compose by ratio: a product adds
                // their dB, -inf, the level of 0, times a finite value
                // still -inf.
                (Binary::Multiply, true) => a + b,
                (Binary::Multiply, false) => a * b,
                // A quotient by the level of 0 is a division by 0, as a
                // linear one is.
                (Binary::Divide, true) => {
                    if b == f64::NEG_INFINITY {
                        return Err(fail(format!(
                            "can't divide by {}, which is -inf {}, the level of 0: a division by 0",
                            side(right),
                            right.unit
                        )));
                    }
                    a - b
                }
                (Binary::Divide, false) => {
                    if b == 0.0 {
                        return Err(fail(format!("can't divide by {}, which is 0", side(right))));
                    }
                    a / b
                }
                (Binary::Power, _) => unreachable!("a power is a step of its own"),
            }
        }
        Step::Power {
            base,
            convert,
            exponent,
            logarithmic: true,
        } => {
            // A value in dB to a power, its dB times the exponent; the
            // level of 0, -inf, to a positive power still -inf, and to none
            // other, as 0 to a power of 0 or less has none.
            let b = converted(base, *convert, values, allow_nonfinite)?;
            let e = match exponent {
                Exponent::Constant(e) => e.to_f64(),
                Exponent::Evaluated(exponent, convert) => {
                    converted(exponent, *convert, values, allow_nonfinite)?
                }
            };
            if b == f64::NEG_INFINITY && !(e > 0.0 || (allow_nonfinite && e.is_nan())) {
                return Err(fail(format!(
                    "{} is -inf {}, the level of 0, which has no power {e}: 0 to a power of 0 or \
                     less has none",
                    side(base),
                    base.unit
                )));
            }
            b * e
        }
        Step::Power {
            base,
            convert,
            exponent,
            logarithmic: false,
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
                        Decibels::Amplitude => "amplitude_db",
                        Decibels::Power => "power_db",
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
                    Decibels::Amplitude => "amplitude_ratio",
                    Decibels::Power => "power_ratio",
                };
                return Err(fail(format!(
                    "can't take {name} of {g} {} (at {}): its ratio is past the doubles' range",
                    arg.unit, arg.at
                )));
            }
            ratio
        }
        Step::Call { function, args } => {
            let mut xs = Vec::with_capacity(args.len());
            for (arg, convert) in args {
                xs.push(converted(arg, *convert, values, allow_nonfinite)?);
            }
            if matches!(function, Function::Log10 | Function::Ln) && xs[0] <= 0.0 {
                return Err(fail(format!(
                    "{} {} has no logarithm: a logarithm is of a positive value",
                    xs[0], args[0].0.unit
                )));
            }
            // A NaN argument of `min` and `max` reaches here only where the
            // evaluation carries what isn't finite.
            dispatch(*function, Arguments::Real(&xs))
        }
    };
    // -inf of a value in dB, of a level or of a density of either is the
    // level of 0, of a ratio or of a magnitude, which a comparison takes,
    // an ordering orders as the least and the operations compose as the 0
    // that it is: `to(q("0 W/Hz"), "dBm/Hz")` too, though no arithmetic
    // takes a density.
    let given = result == f64::NEG_INFINITY && level_of_zero(&node.unit);
    // A slope's -inf, `dB/K`, is no level of 0, and is refused in either
    // evaluation, the one that carries what isn't finite for a reduction's
    // members too, where `least` would take it under every most.
    let slope = result == f64::NEG_INFINITY && is_slope(&node.unit);
    if slope || (!allow_nonfinite && !result.is_finite() && !given) {
        return Err(fail(format!(
            "the value is {result} {}, which isn't finite",
            node.unit
        )));
    }
    Ok(result)
}

/// Whether `value` is -inf of a value in dB, of a level or of a density of
/// either, the level of 0, of a ratio or of a magnitude, which a comparison
/// and an ordering take as it stands (the module's documentation): so that
/// a reduction that only orders its members, as a sample's greatest and
/// least over conditions, takes it as the evaluator's `min` and `max` do.
pub fn is_level_of_zero(value: &Value) -> bool {
    value.value == f64::NEG_INFINITY
        && crate::check_unit(&value.unit).is_ok()
        && level_of_zero(&value.unit)
}

/// Whether `unit` is a slope, a difference in dB over another unit, as
/// `dB/K` or `dB/%`, whose -inf is no level of 0.
fn is_slope(unit: &str) -> bool {
    matches!(
        parse(unit).expect("a checked unit parses").kind,
        Kind::Slope(_)
    )
}

/// Whether -inf in `unit` is the level of 0: of a unit of a level's kind,
/// `dB`, `dBm` or a density of either, `dBm/Hz`; never a slope's, `dB/K`,
/// nor a linear unit's.
fn level_of_zero(unit: &str) -> bool {
    matches!(
        parse(unit).expect("a checked unit parses").kind,
        Kind::Level(_)
    )
}

/// `node`'s value converted by `convert`, as its operator takes it: 0 to a
/// level of -inf, and a negative value refused, as a level is of a
/// magnitude.
fn converted<L: Clone + fmt::Display>(
    node: &Checked<L>,
    convert: Conversion,
    values: &impl Values,
    allow_nonfinite: bool,
) -> Result<f64, Error<L>> {
    let value = value(node, values, allow_nonfinite)?;
    convert.apply(value).ok_or_else(|| Error {
        at: node.at.clone(),
        message: format!(
            "{value} {} has no level: a level is of a magnitude, and a negative value has none",
            node.unit
        ),
    })
}

/// The arguments of a function's call, each converted as its call takes it:
/// real values, or one complex value, its real and its imaginary parts, of
/// a row of an AC plot (`rows`).
#[derive(Clone, Copy)]
enum Arguments<'a> {
    Real(&'a [f64]),
    Complex(f64, f64),
}

/// What `function` gives of `args`, by IEEE arithmetic: the one dispatch of
/// each function that the scalar walk (`evaluate`) and the row walk (`rows`)
/// share, each of which holds its own domain first. A real value is a
/// complex one of no imaginary part to `phase`, `real` and `imag`; the
/// checker gives every other function but `abs` real arguments alone, and
/// `amplitude_db`, `power_db`, `amplitude_ratio` and `power_ratio` are their
/// conversions (`Conversion::apply`).
fn dispatch(function: Function, args: Arguments) -> f64 {
    let (re, im) = match args {
        Arguments::Real(xs) => match function {
            Function::Min if xs.iter().any(|x| x.is_nan()) => return f64::NAN,
            Function::Max if xs.iter().any(|x| x.is_nan()) => return f64::NAN,
            Function::Min => return xs.iter().copied().fold(f64::INFINITY, f64::min),
            Function::Max => return xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            Function::Log10 => return xs[0].log10(),
            Function::Ln => return xs[0].ln(),
            Function::Exp => return xs[0].exp(),
            Function::Abs => return xs[0].abs(),
            _ => (xs[0], 0.0),
        },
        Arguments::Complex(re, im) => (re, im),
    };
    match function {
        Function::Abs => re.hypot(im),
        Function::Phase => im.atan2(re).to_degrees(),
        Function::Real => re,
        Function::Imag => im,
        _ => unreachable!("the checker gives {function:?} real arguments alone"),
    }
}

/// Whether `convert` scales a value, as a complex value's two parts both
/// convert, rather than taking its logarithm or shifting it.
fn scales(convert: Conversion) -> bool {
    matches!(convert, Conversion::Identity | Conversion::Scale(_))
}

/// Why a complex value converts by a scale alone.
const COMPLEX_SCALES: &str = "a complex value converts by a scale alone, as mV to V: take \
                              abs(x), its magnitude, first";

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

#[path = "rows.rs"]
pub mod rows;

#[cfg(test)]
#[path = "evaluator_tests.rs"]
mod tests;
