// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An expression of the model, its text, made the quantity crate's tree:
//! parsed again by Ruff's parser, as if in parentheses, so that an expression
//! that its file writes over several lines reads as it does there, and
//! converted by `quantity_from_python`, each error at its place in the file.
//!
//! An expression reads the format's words by their fields, each written
//! with its brackets, as Stick's words are (docs/stick_format.md, "Words,
//! keywords and names"): `p().bias_current`, a path whose root is the word
//! with its brackets, `p()`, which no name that a file binds can be
//! (`WORDS`). A bare name is one that the file binds.
//!
//! A spec's expressions may also hold the statistics of a population, as
//! `3 * sigma(offsets.offset)`, which aren't the evaluator's functions: of a
//! population, not of a value. Each becomes a name of the tree that no file
//! can write, its call's text, which the checker gives the unit of, and
//! keeps its argument apart, a figure of the population or an expression of
//! its figures, `sigma(dividers.voltages["out"] / condition().vdd)`, which
//! each sample or case gives a value of. And they read a map of a result by
//! its key, `levels.currents["VDD"]`, a path whose part is the key in
//! brackets (`key_part`). Every expression, a bench's too, reads an axis of
//! the block's own by its name, `condition()["iin"]`, which a test's
//! `sweep("iin", ...)` gives, a path of the condition's word and the key
//! (`axis_of`). What holds none of these is `quantity_from_python`'s alone.
//!
//! A look's columns and formulas are converted in a mode of their own
//! (`look_tree`; proposals/done/looks.md, step 3), which alone admits `v` and
//! `i`: each takes a reference and names a vector of a plot, a net's or a
//! pin's voltage, `v(net("outp"))`, or a source's or a terminal's current,
//! `i(source("VDD"))`. They are no functions of the evaluator's
//! (`FUNCTIONS`), as a statistic is none: each becomes a name of the tree that
//! no file can write, `v()`, `net()` and the name as a key (`vector_of`), so
//! that a spec's and a bench's expressions refuse them as any name of no
//! function. The mode alone admits too the
//! three words of a complex value's, `phase(x)`, `real(x)` and `imag(x)`
//! (`PARTS`; step 13), calls of the evaluator's that `FUNCTIONS` doesn't
//! list.

use circuit_references::INSIDE;
use formulas::reference::{Shape, malformed, shape};
use quantity::evaluator::{Binary, Expr, FUNCTIONS, MOST_DEPTH, Node, PARTS, Unary};
use quantity_from_python::{CONVERT, Location, MOST_LENGTH, MOST_NESTING, QUANTITY, convert};
use reference_kinds::{Given, Kind, Reach, Reference, Wanted};
use ruff_python_ast::{Expr as Py, Operator, UnaryOp};
use ruff_python_parser::Mode;
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::diagnostic::{At, Lines, to_u32};
use crate::model::Expression;
use crate::{print, read};

/// The block's parameters, as an expression reads them: `p().bias_current`.
pub const PARAMETERS: &str = "p()";
/// Its use's requirements: `r().load`.
pub const REQUIREMENTS: &str = "r()";
/// The descriptor of the PDK that the check is on, which a spec's
/// expressions alone read: `pdk().resistor_classes["poly_high"].sheet_resistance`.
pub const PDK: &str = "pdk()";
/// The condition: `condition().vdd`.
pub const CONDITION: &str = "condition()";
/// The block's layout, which a spec's expressions alone read: `layout().area`.
pub const LAYOUT: &str = "layout()";
/// The gradients that every spec assumes, which a spec's expressions alone
/// read: `process().threshold_gradient`.
pub const PROCESS: &str = "process()";
/// The block's source schematic, the circuit that its generator makes of
/// its parameters on the PDK, which a bench's and a spec's expressions read
/// alike, before and after layout: `schematic().mosfets["M0"].multiplier`.
pub const SCHEMATIC: &str = "schematic()";

/// A look's word for a voltage, `v(net("outp"))`, which only a look's
/// columns and formulas read (`look_tree`).
pub const VOLTAGE: &str = "v";
/// A look's word for a current, a voltage source's, `i(source("VDD"))`, or
/// into a device's terminal, `i(term("DUT/M1.d"))`.
pub const CURRENT: &str = "i";

/// The kinds of what `word`, `v` or `i`, reads.
fn read_by(word: &str) -> &'static [Kind] {
    if word == CURRENT {
        &[Kind::Source, Kind::Terminal]
    } else {
        &[
            Kind::Net,
            Kind::Terminal,
            Kind::PartPort,
            Kind::ExtractedNet,
        ]
    }
}

/// A vector that a look reads, `v(net("outp"))` or `i(term("DUT/M1.d"))`: its
/// word and the reference in it. Two kinds of one name are two vectors, as
/// `v(term("DUT/M1.d"))` is the voltage at a drain and
/// `v(extracted_net("DUT/M1.d"))` that of a net.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Vector {
    /// `v` or `i`.
    pub word: &'static str,
    pub kind: Kind,
    /// A name of the fixture's, `outp` or `VDD`, or a path inside the block
    /// under test, `DUT/tail`.
    pub name: String,
}

impl Vector {
    /// The vector as the look writes it: `v(net("outp"))`.
    pub fn written(&self) -> String {
        format!("{}({})", self.word, self.kind.written(&self.name))
    }

    /// Its column's name in a plot's table, which says no kind: `v(outp)`,
    /// `i(VDD)`, `v(DUT/tail)`.
    pub fn column(&self) -> String {
        format!("{}({})", self.word, self.name)
    }

    /// Whether it names a path inside the block under test.
    pub fn inside(&self) -> bool {
        self.name.contains(INSIDE)
    }
}

/// The vector that `path`, a name of a look's tree, names, where it names
/// one: its word and its kind's, each with its brackets, and its name as a
/// key.
pub fn vector_of(path: &[String]) -> Option<Vector> {
    let [root, kind, key] = path else {
        return None;
    };
    let word = [VOLTAGE, CURRENT]
        .into_iter()
        .find(|word| root.strip_suffix("()") == Some(*word))?;
    let name = key_of(key)?;
    Some(Vector {
        word,
        kind: Kind::named(kind.strip_suffix("()")?, name)?,
        name: name.to_string(),
    })
}

/// The words that an expression reads by their fields, each the root of a
/// path, with its brackets.
pub const WORDS: &[&str] = &[
    PARAMETERS,
    REQUIREMENTS,
    CONDITION,
    LAYOUT,
    PROCESS,
    PDK,
    SCHEMATIC,
];

/// The words of `WORDS`, as a message lists them.
pub fn words() -> String {
    crate::diagnostic::listed(WORDS)
}

/// What a statistic reads: the samples of Monte Carlo mismatch, or the
/// cases of gradients across the die.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Population {
    MonteCarlo,
    Gradients,
}

impl Population {
    /// What it is, as a message names it.
    pub fn what(self) -> &'static str {
        match self {
            Population::MonteCarlo => "Monte Carlo samples",
            Population::Gradients => "gradients' cases",
        }
    }

    /// How a test declares a measure of it, of `instance`.
    pub fn declared(self, instance: &str) -> String {
        match self {
            Population::MonteCarlo => format!("monte_carlo(bench().{instance}, samples = 50)"),
            Population::Gradients => format!("gradients(bench().{instance})"),
        }
    }
}

/// A statistic of a population's figure, by its function's name.
#[derive(Debug, PartialEq, Eq)]
pub struct Statistic {
    pub name: &'static str,
    pub population: Population,
    /// The unit that the figure's is divided by: a sensitivity's gradient.
    pub per: Option<&'static str>,
}

/// Every statistic that a spec's expressions may hold: of Monte Carlo
/// samples, their standard deviation and mean, and their logarithms', the
/// geometric statistics, each checked by its confidence bound
/// (decisions/specs.md, "Monte Carlo statistics"); of the gradients' cases,
/// the figure's worst change per unit of a gradient of threshold, in V/m,
/// and of current factor, in %/mm, over the gradient's direction, each
/// polarity's summed (gradients.rs, `Sensitivity::worst`).
pub const STATISTICS: &[Statistic] = &[
    Statistic {
        name: "sigma",
        population: Population::MonteCarlo,
        per: None,
    },
    Statistic {
        name: "mean",
        population: Population::MonteCarlo,
        per: None,
    },
    Statistic {
        name: bounds::GEOMETRIC_SIGMA,
        population: Population::MonteCarlo,
        per: None,
    },
    Statistic {
        name: bounds::GEOMETRIC_MEAN,
        population: Population::MonteCarlo,
        per: None,
    },
    Statistic {
        name: "threshold_sensitivity",
        population: Population::Gradients,
        per: Some("V/m"),
    },
    Statistic {
        name: "current_factor_sensitivity",
        population: Population::Gradients,
        per: Some("%/mm"),
    },
];

/// A statistic as an expression holds it: its function, what it reads of
/// each sample or case, its argument, a figure of the population or an
/// expression of its figures, and where its call stands; its tree's name is
/// `marker`, its call's text.
#[derive(Clone, Debug)]
pub struct Read {
    pub statistic: &'static Statistic,
    pub argument: Expr<Location>,
    pub at: Option<At>,
    pub marker: String,
}

/// An expression's tree, each node at its place in its file where the
/// model was read from one, else in its text, and the statistics that it
/// reads.
#[derive(Clone)]
pub struct Converted {
    pub tree: Expr<Location>,
    pub statistics: Vec<Read>,
}

impl Converted {
    /// Every name that it reads, its tree's (`names`) and then its
    /// statistics' arguments', each a path at its node's location.
    pub fn names(&self) -> Vec<(&[String], &Location)> {
        let mut found = names(&self.tree);
        for read in &self.statistics {
            found.extend(names(&read.argument));
        }
        found
    }
}

/// Where `location`, a node's of a converted tree, stands in the file; none
/// where the model was read from no file.
pub fn at(expression: &Expression, location: &Location) -> Option<At> {
    At::of(&expression.place).map(|_| At {
        line: location.line,
        column: location.column,
        start: location.start,
        end: location.end,
    })
}

/// `tree`'s locations, in `expression`'s text, moved to its file, so that
/// the evaluator's errors name each operand's place there.
fn moved(tree: &mut Expr<Location>, expression: &Expression) {
    if At::of(&expression.place).is_none() {
        return;
    }
    let mut stack = vec![tree];
    while let Some(expr) = stack.pop() {
        if let Some(at) = placed(expression, &expr.at) {
            expr.at = Location {
                start: at.start,
                end: at.end,
                line: at.line,
                column: at.column,
            };
        }
        match &mut expr.node {
            Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
            Node::Binary(_, left, right) => {
                stack.push(left);
                stack.push(right);
            }
            Node::Call(_, args) => stack.extend(args.iter_mut()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
}

/// Where `location`, a place in `expression`'s text, stands in its file;
/// none where the model was read from no file.
fn placed(expression: &Expression, location: &Location) -> Option<At> {
    let place = At::of(&expression.place)?;
    Some(At {
        line: place.line + location.line - 1,
        column: if location.line == 1 {
            place.column + location.column - 1
        } else {
            location.column
        },
        start: place.start + location.start,
        end: place.start + location.end,
    })
}

/// What a conversion admits beside `quantity_from_python`'s: the words'
/// paths, which every mode reads; the statistics and the keys of a
/// measure's result, which a spec's tests' own expressions alone read; or
/// a look's vectors, `v(net("outp"))` and `i(source("VDD"))`, which its columns
/// and formulas alone read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Plain,
    Statistics,
    Look,
}

/// `expression` converted: the tree, or every error of parsing or
/// converting it, each at its place in the file. With `statistics` (every
/// expression of a spec's test, both values and limits), calls of
/// statistics and paths with keys, positions or slices of a measure's
/// result or of `layout().coupling` are read (`holds_own`).
pub fn tree(
    expression: &Expression,
    statistics: bool,
) -> Result<Converted, Vec<(Option<At>, String)>> {
    converted(
        expression,
        if statistics {
            Reading::Statistics
        } else {
            Reading::Plain
        },
    )
}

/// `expression`, a look's column or formula, converted as `tree` converts
/// one without statistics, and `v(net("outp"))` and `i(source("VDD"))` each a
/// name of the vector that it names (`vector_of`), which no other mode admits.
pub fn look_tree(expression: &Expression) -> Result<Converted, Vec<(Option<At>, String)>> {
    converted(expression, Reading::Look)
}

fn converted(
    expression: &Expression,
    mode: Reading,
) -> Result<Converted, Vec<(Option<At>, String)>> {
    let text = expression.text.as_str();
    let whole = Location {
        start: 0,
        end: to_u32(text.len()),
        line: 1,
        column: 1,
    };
    let fail = |location: &Location, message: String| vec![(placed(expression, location), message)];
    if text.trim().is_empty() {
        return Err(fail(
            &whole,
            "an expression is empty: write one, as q(\"1 V\")".to_string(),
        ));
    }
    // The parser's work bounded before it runs, by the file's length and by
    // the expression's tokens, which its canonical text has no more of
    // (read.rs, `bounded`): a bracket inside a string is none.
    if text.len() > read::MOST_LENGTH {
        return Err(fail(
            &whole,
            format!(
                "an expression is at most {} bytes long, a file's most: compute a part of it apart",
                read::MOST_LENGTH
            ),
        ));
    }
    let lines = Lines::new(text);
    let location = |range: TextRange| {
        let at = lines.at(range.start().to_usize(), range.end().to_usize());
        Location {
            start: at.start,
            end: at.end,
            line: at.line,
            column: at.column,
        }
    };
    let nesting =
        format!("an expression nests at most {MOST_NESTING} brackets: compute a part of it apart");
    if let Some((range, message)) = read::bounded(
        text,
        Mode::ParenthesizedExpression,
        0,
        Some((MOST_NESTING, &nesting)),
    ) {
        return Err(fail(&location(range), message));
    }
    let range = TextRange::up_to(TextSize::new(to_u32(text.len())));
    let parsed = match ruff_python_parser::parse_parenthesized_expression_range(text, range) {
        Ok(parsed) => parsed,
        Err(error) => {
            let lines = Lines::new(text);
            let at = lines.at(
                error.location.start().to_usize(),
                error.location.end().to_usize(),
            );
            let location = Location {
                start: at.start,
                end: at.end,
                line: at.line,
                column: at.column,
            };
            return Err(fail(
                &location,
                format!(
                    "{}: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions",
                    error.error
                ),
            ));
        }
    };
    let mut converter = Converter {
        expression,
        lines: Lines::new(text),
        mode,
        within: false,
        read: Vec::new(),
        errors: Vec::new(),
        depth: 0,
    };
    let Some(mut tree) = converter
        .convert(parsed.expr())
        .filter(|_| converter.errors.is_empty())
    else {
        return Err(converter.errors);
    };
    // What the printer writes of it, which every expression that reads has,
    // within `MOST_LENGTH` on one line and the guard's charge alone, which
    // the parentheses that it leaves out may raise: bounds of its tree's, so
    // that its canonical text reads as it does. The file holds it to the
    // charge among the brackets around it too (print.rs, `faults`).
    let canonical = match print::canonical_text(parsed.expr()) {
        Err((range, message)) => return Err(fail(&location(range), message)),
        Ok(canonical) => canonical,
    };
    if canonical.len() > MOST_LENGTH {
        return Err(fail(
            &whole,
            format!(
                "an expression is at most {MOST_LENGTH} bytes long as the format writes it on one line, and this is {}: compute a part of it apart",
                canonical.len()
            ),
        ));
    }
    if let Some((_, message)) = read::bounded(&canonical, Mode::ParenthesizedExpression, 0, None) {
        return Err(fail(
            &whole,
            format!(
                "as the format writes it, without the parentheses that its tree doesn't need, {message}"
            ),
        ));
    }
    moved(&mut tree, expression);
    let mut statistics = converter.read;
    for read in &mut statistics {
        moved(&mut read.argument, expression);
    }
    Ok(Converted { tree, statistics })
}

struct Converter<'a> {
    expression: &'a Expression,
    lines: Lines<'a>,
    mode: Reading,
    /// Whether it converts a statistic's argument, which holds none.
    within: bool,
    read: Vec<Read>,
    errors: Vec<(Option<At>, String)>,
    depth: usize,
}

/// Whether `expr` holds what `quantity_from_python` doesn't read: a call of
/// a word, as `p().bias_current` reads one, or an attribute of another
/// call, which the format refuses in its words; a key or a position of a
/// path of the block's parameters or requirements, `r().plates[0]`, a key
/// of the PDK's descriptor's, `pdk().resistor_classes["poly_high"]`, of an
/// axis or of the block's schematic, `schematic().mosfets["M0"]`; and with
/// `statistics`, what only a spec's expectations read, a call of a
/// statistic, or a map's key, as `currents["VDD"]`; of a look's, a call of
/// a vector's word, `v(net("outp"))`, or of a complex value's, `phase(x)`; at
/// most `MOST_DEPTH` deep.
fn holds_own(expr: &Py, mode: Reading, depth: usize) -> bool {
    if depth > MOST_DEPTH {
        return false;
    }
    let statistics = mode == Reading::Statistics;
    let own = |expr: &Py| holds_own(expr, mode, depth + 1);
    match expr {
        // An element of a list or a map of the block's parameters or
        // requirements, `r().plates[0]`, a key of a path of the PDK's
        // descriptor, `pdk()`, which a spec's formulas read too, an axis of
        // the block's own, `condition()["iin"]`, or a device of the block's
        // schematic, `schematic().mosfets["M0"]`, which every expression
        // reads, or of a spec's expectation's.
        Py::Subscript(_) => {
            statistics
                || matches!(
                    rooted_at(expr),
                    Some(PARAMETERS | REQUIREMENTS | PDK | CONDITION | SCHEMATIC)
                )
        }
        Py::Call(call) => {
            matches!(&*call.func, Py::Name(name) if word(name.id.as_str()).is_some()
                || collection_reduction(name.id.as_str()).is_some()
                || (statistics && statistic(name.id.as_str()).is_some())
                || (mode == Reading::Look && looks_own(name.id.as_str())))
                || call.arguments.args.iter().any(own)
        }
        Py::BinOp(binary) => own(&binary.left) || own(&binary.right),
        Py::UnaryOp(unary) => own(&unary.operand),
        // An attribute of a call is a word's, or refused in the words of
        // the format's paths.
        Py::Attribute(attribute) => {
            matches!(&*attribute.value, Py::Call(_)) || own(&attribute.value)
        }
        _ => false,
    }
}

/// Whether `name`, called, is a word that a look's columns and formulas
/// alone read: a vector's, `v` or `i`, or a complex value's, `phase`,
/// `real` or `imag`.
fn looks_own(name: &str) -> bool {
    [VOLTAGE, CURRENT].contains(&name) || PARTS.contains(&name)
}

/// The word that the path `expr` is of, its root with its brackets, where
/// it is one: `pdk()` of `pdk().resistor_classes["poly_high"]`.
fn rooted_at(expr: &Py) -> Option<&'static str> {
    let mut base = expr;
    loop {
        match base {
            Py::Attribute(attribute) => base = &attribute.value,
            Py::Subscript(subscript) => base = &subscript.value,
            Py::Call(call) if call.arguments.is_empty() => {
                return match &*call.func {
                    Py::Name(name) => word(name.id.as_str()),
                    _ => None,
                };
            }
            _ => return None,
        }
    }
}

/// The root that `name`, called, is: the word with its brackets, where it
/// is one of `WORDS`.
fn word(name: &str) -> Option<&'static str> {
    WORDS
        .iter()
        .find(|word| word.strip_suffix("()") == Some(name))
        .copied()
}

/// The words that reduce a collection to one figure (`sum`, `greatest`,
/// `least`, `peak_to_peak`, `greatest_to_least_ratio`), which stand as an
/// expectation's whole value alone, never inside arithmetic, another
/// reduction, a statistic, a limit or a formula.
const COLLECTION_REDUCTIONS: &[&str] = &[
    "sum",
    "greatest",
    "least",
    "peak_to_peak",
    "greatest_to_least_ratio",
];

fn collection_reduction(name: &str) -> Option<&'static str> {
    COLLECTION_REDUCTIONS
        .iter()
        .find(|word| **word == name)
        .copied()
}

/// An example of a path of `root`, one of `WORDS`, as a message gives it.
pub fn example(root: &str) -> String {
    let field = match root {
        PARAMETERS => "bias_current",
        REQUIREMENTS => "load",
        CONDITION => "vdd",
        LAYOUT => "area",
        PDK => "resistor_classes[\"poly_high\"].sheet_resistance",
        SCHEMATIC => "mosfets[\"M0\"].multiplier",
        _ => "threshold_gradient",
    };
    format!("{root}.{field}")
}

/// A path's part that a map's key is, as `["VDD"]` writes it: the key in
/// brackets, which no name's part can be.
pub fn key_part(key: &str) -> String {
    format!("[{key}]")
}

/// The key that `part` is, where it is one.
pub fn key_of(part: &str) -> Option<&str> {
    part.strip_prefix('[')?.strip_suffix(']')
}

/// A path's part that a list's position is, as `[0]` or `[-1]` writes it:
/// `#0`, which no name's or key's part can be.
pub fn index_part(index: i64) -> String {
    format!("#{index}")
}

/// The position that `part` is, where it is one, from the end where it is
/// negative, as Python counts.
pub fn index_of(part: &str) -> Option<i64> {
    let rest = part.strip_prefix('#')?;
    if rest.contains(':') {
        return None;
    }
    rest.parse().ok()
}

/// A path's part that a range of a list's positions is, as `[1:]` writes
/// it: `#1:`, the slice's start and stop, each where it is written.
pub fn slice_part(start: Option<i64>, stop: Option<i64>) -> String {
    let end = |bound: Option<i64>| bound.map(|bound| bound.to_string()).unwrap_or_default();
    format!("#{}:{}", end(start), end(stop))
}

/// The slice that `part` is, its start and stop, where it is one.
pub fn slice_of(part: &str) -> Option<(Option<i64>, Option<i64>)> {
    let (start, stop) = part.strip_prefix('#')?.split_once(':')?;
    let bound = |text: &str| -> Option<Option<i64>> {
        if text.is_empty() {
            Some(None)
        } else {
            text.parse().ok().map(Some)
        }
    };
    Some((bound(start)?, bound(stop)?))
}

/// The positions that a slice of `start` and `stop` takes of a list of
/// `length`, in their order, as Python slices one: a negative bound from
/// the end, each clamped to the list.
pub fn sliced(start: Option<i64>, stop: Option<i64>, length: usize) -> std::ops::Range<usize> {
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    let bound = |bound: Option<i64>, default: i64| match bound {
        None => default,
        Some(at) if at < 0 => (length + at).max(0),
        Some(at) => at.min(length),
    };
    let (start, stop) = (bound(start, 0), bound(stop, length));
    let start = usize::try_from(start).unwrap_or(0);
    let stop = usize::try_from(stop.max(0)).unwrap_or(0);
    start..stop.max(start)
}

/// The axis of the block's own that `path` reads, `iin` of
/// `condition()["iin"]`, where it reads one: the condition's word, then a
/// key, whatever follows it, which only an axis's name can be.
pub fn axis_of(path: &[String]) -> Option<&str> {
    match path {
        [root, key, ..] if root == CONDITION => key_of(key),
        _ => None,
    }
}

/// The value and unit of `expression`, an axis's value of the block's own:
/// a quantity written in place, `q("5e-6 A")`, as conditions.py's `sweep`
/// takes quantities, which a report records in their units; or why it is
/// none, at its place, of what it is instead: a number, a name, or
/// anything that computes.
pub fn written_quantity(expression: &Expression) -> Result<(f64, String), (Option<At>, String)> {
    let converted = tree(expression, false).map_err(|mut errors| errors.remove(0))?;
    let at = At::of(&expression.place);
    match &converted.tree.node {
        Node::Quantity { value, unit } => Ok((*value, unit.clone())),
        Node::Number(value) => Err((
            at,
            format!(
                "an axis's value is a quantity, as conditions.py's sweep takes one, and {value} is a number: write q(\"{value} 1\")"
            ),
        )),
        Node::Name(path) => Err((
            at,
            format!(
                "an axis's value is a quantity written in place, as q(\"5 uA\"): {} is a name, and a formula stands where an expression does, which this isn't",
                shown(path)
            ),
        )),
        _ => Err((
            at,
            "an axis's value is a quantity written in place, as q(\"5 uA\") or q(\"-1 1\"), which nothing computes".to_string(),
        )),
    }
}

/// `path` as an expression writes it: `levels.currents["VDD"]`,
/// `step.error[0]`, `cycles.cycles[1:]`, each key quoted as the printer
/// writes a string (`print::quote`), so that a diagnostic's rewrite reads
/// back, `["\u0007"]`.
pub fn shown(path: &[String]) -> String {
    let mut text = String::new();
    for part in path {
        if let Some(index) = index_of(part) {
            text.push_str(&format!("[{index}]"));
            continue;
        }
        if let Some((start, stop)) = slice_of(part) {
            let end = |bound: Option<i64>| bound.map(|bound| bound.to_string()).unwrap_or_default();
            text.push_str(&format!("[{}:{}]", end(start), end(stop)));
            continue;
        }
        match key_of(part) {
            Some(key) => text.push_str(&format!("[{}]", crate::print::quote(key))),
            None if text.is_empty() => text.push_str(part),
            None => {
                text.push('.');
                text.push_str(part);
            }
        }
    }
    text
}

/// The path that `expr` names: a name or a word with its brackets, then its
/// attributes and its maps' keys; or where and why it names none.
fn path_of(expr: &Py) -> Result<Vec<String>, (TextRange, String)> {
    let mut parts = Vec::new();
    let mut base = expr;
    loop {
        match base {
            Py::Attribute(attribute) => {
                parts.push(attribute.attr.id.to_string());
                base = &attribute.value;
            }
            Py::Subscript(subscript) => {
                parts.push(subscript_part(&subscript.slice)?);
                base = &subscript.value;
            }
            Py::Name(name) => {
                parts.push(name.id.to_string());
                parts.reverse();
                return Ok(parts);
            }
            Py::Call(call) if matches!(&*call.func, Py::Name(name) if word(name.id.as_str()).is_some()) =>
            {
                let Py::Name(name) = &*call.func else {
                    unreachable!("a word's call is of its name");
                };
                let root = word(name.id.as_str()).expect("a word");
                if !call.arguments.is_empty() {
                    return Err((
                        call.range(),
                        format!(
                            "{root} takes no argument: an expression reads its fields, as {}",
                            example(root)
                        ),
                    ));
                }
                parts.push(root.to_string());
                parts.reverse();
                return Ok(parts);
            }
            other => {
                return Err((
                    other.range(),
                    format!(
                        "an attribute or a key of anything but a name or a word: a path is a name's, as loop.phase_margin or currents[\"VDD\"], or a word's, of {}",
                        words()
                    ),
                ));
            }
        }
    }
}

/// What a path's subscript reads: a map's key, a string, `["VDD"]`; a
/// list's position, an integer, `[0]`, from the end where it is negative,
/// `[-1]`; or a range of its positions, a slice of integers or nothing,
/// `[1:]`, `[:3]`, without a step, as Python slices; else where and why it
/// is none.
fn subscript_part(slice: &Py) -> Result<String, (TextRange, String)> {
    const READS: &str = "a map is read by its key, a string, as currents[\"VDD\"], and a list by its position, an integer, as error[0], or by a range of them, as cycles[1:]";
    let integer = |expr: &Py| -> Option<i64> {
        let (negative, literal) = match expr {
            Py::UnaryOp(unary) if unary.op == UnaryOp::USub => (true, &*unary.operand),
            other => (false, other),
        };
        let Py::NumberLiteral(number) = literal else {
            return None;
        };
        let ruff_python_ast::Number::Int(int) = &number.value else {
            return None;
        };
        let value = int.as_i64()?;
        Some(if negative { -value } else { value })
    };
    match slice {
        Py::StringLiteral(literal) if !literal.value.is_implicit_concatenated() => {
            Ok(key_part(literal.value.to_str()))
        }
        Py::Slice(range) => {
            if let Some(step) = &range.step {
                return Err((
                    step.range(),
                    "a slice takes a range of a list's positions, as cycles[1:], without a step"
                        .to_string(),
                ));
            }
            let bound = |bound: &Option<Box<Py>>| -> Result<Option<i64>, (TextRange, String)> {
                match bound {
                    None => Ok(None),
                    Some(expr) => integer(expr)
                        .map(Some)
                        .ok_or_else(|| (expr.range(), READS.to_string())),
                }
            };
            Ok(slice_part(bound(&range.lower)?, bound(&range.upper)?))
        }
        other => integer(other)
            .map(index_part)
            .ok_or_else(|| (other.range(), READS.to_string())),
    }
}

fn statistic(name: &str) -> Option<&'static Statistic> {
    STATISTICS.iter().find(|statistic| statistic.name == name)
}

impl Converter<'_> {
    fn location(&self, range: TextRange) -> Location {
        let at = self
            .lines
            .at(range.start().to_usize(), range.end().to_usize());
        Location {
            start: at.start,
            end: at.end,
            line: at.line,
            column: at.column,
        }
    }

    fn at(&self, range: TextRange) -> Option<At> {
        placed(self.expression, &self.location(range))
    }

    fn fail<T>(&mut self, range: TextRange, message: String) -> Option<T> {
        let at = self.at(range);
        self.errors.push((at, message));
        None
    }

    /// `expr` converted: by `quantity_from_python` where it holds no word,
    /// statistic or key, else node by node down to each.
    fn convert(&mut self, expr: &Py) -> Option<Expr<Location>> {
        if !holds_own(expr, self.mode, 0) {
            return match convert(expr, &self.expression.text) {
                Ok(tree) => Some(tree),
                Err(errors) => {
                    for error in errors {
                        let at = placed(self.expression, &error.at);
                        self.errors.push((at, error.message));
                    }
                    None
                }
            };
        }
        if self.depth == MOST_DEPTH {
            return self.fail(
                expr.range(),
                format!(
                    "an expression nests at most {MOST_DEPTH} operations deep: compute a part of it apart"
                ),
            );
        }
        self.depth += 1;
        let converted = self.node(expr);
        self.depth -= 1;
        converted
    }

    fn node(&mut self, expr: &Py) -> Option<Expr<Location>> {
        let at = self.location(expr.range());
        match expr {
            Py::BinOp(binary) => {
                let op = match binary.op {
                    Operator::Add => Binary::Add,
                    Operator::Sub => Binary::Subtract,
                    Operator::Mult => Binary::Multiply,
                    Operator::Div => Binary::Divide,
                    Operator::Pow => Binary::Power,
                    other => {
                        return self.fail(
                            binary.range,
                            format!(
                                "`{}` is outside an expression of quantities: it holds `+ - * / **`",
                                other.as_str()
                            ),
                        );
                    }
                };
                let (left, right) = (self.convert(&binary.left), self.convert(&binary.right));
                Some(Expr::binary(at, op, left?, right?))
            }
            Py::UnaryOp(unary) => {
                let op = match unary.op {
                    UnaryOp::UAdd => Unary::Plus,
                    UnaryOp::USub => Unary::Minus,
                    _ => {
                        return self.fail(
                            unary.range,
                            "only `+` and `-` stand before a value in an expression".to_string(),
                        );
                    }
                };
                Some(Expr::unary(at, op, self.convert(&unary.operand)?))
            }
            Py::Call(call) => {
                let Py::Name(name) = &*call.func else {
                    return self.fail(
                        call.func.range(),
                        format!(
                            "a call of anything but a function's name: the functions are {}",
                            FUNCTIONS.join(", ")
                        ),
                    );
                };
                let function = name.id.as_str();
                if let Some(root) = word(function) {
                    return self.fail(
                        call.range(),
                        format!("{root} is read by its fields, as {}", example(root)),
                    );
                }
                if let Some(reduction) = collection_reduction(function) {
                    return self.fail(
                        call.range(),
                        format!(
                            "{reduction}(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula"
                        ),
                    );
                }
                if self.mode == Reading::Statistics
                    && let Some(statistic) = statistic(function)
                {
                    return self.statistic(statistic, call);
                }
                if self.mode == Reading::Look
                    && let Some(word) = [VOLTAGE, CURRENT].into_iter().find(|w| *w == function)
                {
                    return self.vector(word, call);
                }
                if function == CONVERT {
                    return self.to(call);
                }
                let complex_word = self.mode == Reading::Look && PARTS.contains(&function);
                if !(FUNCTIONS.contains(&function) || complex_word) || function == QUANTITY {
                    let mut message = format!(
                        "no function is named {function}: the functions are {}",
                        FUNCTIONS.join(", ")
                    );
                    if self.mode == Reading::Statistics {
                        message.push_str(&format!(
                            ", and of a population {}",
                            STATISTICS
                                .iter()
                                .map(|s| s.name)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    if self.mode == Reading::Look {
                        message.push_str(&format!(", and of a complex value {}", PARTS.join(", ")));
                    }
                    return self.fail(call.func.range(), message);
                }
                if let Some(keyword) = call.arguments.keywords.first() {
                    return self.fail(
                        keyword.range(),
                        format!("a keyword argument: {function} takes its arguments by position"),
                    );
                }
                let mut args = Vec::new();
                let mut failed = false;
                for arg in &call.arguments.args {
                    match self.convert(arg) {
                        Some(arg) => args.push(arg),
                        None => failed = true,
                    }
                }
                if failed {
                    return None;
                }
                Some(Expr::call(at, function, args))
            }
            Py::Attribute(_) | Py::Subscript(_) => match path_of(expr) {
                Ok(path) => Some(Expr {
                    at,
                    node: Node::Name(path),
                }),
                Err((range, message)) => self.fail(range, message),
            },
            _ => unreachable!("only a call, an operator or a path holds a statistic or a key"),
        }
    }

    /// A look's vector, `v(net("outp"))` or `i(source("VDD"))`, of `word`: a
    /// name of the tree, as `vector_of` reads it, at the call's place.
    fn vector(
        &mut self,
        word: &'static str,
        call: &ruff_python_ast::ExprCall,
    ) -> Option<Expr<Location>> {
        let what = format!("`{word}`");
        let wanted = Wanted {
            what: &what,
            kinds: read_by(word),
            reach: Reach::Inside,
        };
        let ([argument], []) = (&call.arguments.args[..], &call.arguments.keywords[..]) else {
            return self.fail(
                call.range(),
                format!(
                    "{what} takes one reference, by position, as {}",
                    if word == CURRENT {
                        "i(source(\"VDD\")) or i(term(\"DUT/M1.d\"))"
                    } else {
                        "v(net(\"outp\")) or v(term(\"DUT/M1.d\"))"
                    }
                ),
            );
        };
        let whole = argument.range();
        let (kind, argument) = match (shape(argument), argument) {
            (Shape::Reference(kind, name), _) => (kind, name),
            (Shape::Malformed(kind), _) => return self.fail(argument.range(), malformed(kind)),
            (Shape::Pin(name), _) => {
                let why = match name {
                    Py::StringLiteral(literal) => {
                        wanted.refusal(Given::Pin(literal.value.to_str()))
                    }
                    _ => "`pin` is no kind of reference".to_string(),
                };
                return self.fail(argument.range(), why);
            }
            (Shape::Str, Py::StringLiteral(literal)) => {
                let why = wanted.refusal(Given::Str(literal.value.to_str()));
                return self.fail(argument.range(), why);
            }
            (Shape::Str, _) => unreachable!("a string is a string literal"),
            (Shape::Other(other), _) => {
                return self.fail(argument.range(), wanted.refusal(Given::Other(other)));
            }
        };
        let name = match argument {
            Py::StringLiteral(literal) if !literal.value.is_implicit_concatenated() => {
                literal.value.to_str().to_string()
            }
            _ => {
                return self.fail(
                    argument.range(),
                    format!("`{}` takes one string literal", kind.word()),
                );
            }
        };
        let reference = Reference { kind, name };
        if let Err(why) = wanted.check(&reference) {
            return self.fail(whole, why);
        }
        Some(Expr {
            at: self.location(call.range()),
            node: Node::Name(vec![
                format!("{word}()"),
                format!("{}()", kind.word()),
                key_part(&reference.name),
            ]),
        })
    }

    /// `to(x, "m")`, which holds a statistic or a key: `x` converted here,
    /// as `quantity_from_python` converts a `to` of anything else.
    fn to(&mut self, call: &ruff_python_ast::ExprCall) -> Option<Expr<Location>> {
        let takes = "to takes an expression and a string of a unit, as to(x, \"m\")";
        let ([value, unit], []) = (&call.arguments.args[..], &call.arguments.keywords[..]) else {
            return self.fail(call.range(), takes.to_string());
        };
        let converted = self.convert(value);
        // One string, as `quantity_from_python` takes a unit: not strings
        // written side by side.
        let Py::StringLiteral(literal) = unit else {
            return self.fail(unit.range(), takes.to_string());
        };
        if literal.value.is_implicit_concatenated() {
            return self.fail(
                literal.range,
                format!("strings written side by side: {takes}"),
            );
        }
        let text = literal.value.to_str();
        if let Err(error) = quantity::check_unit(text) {
            return self.fail(literal.range, format!("{error}: {takes}"));
        }
        Some(Expr::to(self.location(call.range()), converted?, text))
    }

    /// A statistic's call: of one argument, a population's figure or an
    /// expression of its figures, which holds no statistic.
    fn statistic(
        &mut self,
        statistic: &'static Statistic,
        call: &ruff_python_ast::ExprCall,
    ) -> Option<Expr<Location>> {
        let name = statistic.name;
        if self.within {
            return self.fail(
                call.range(),
                format!(
                    "a statistic of a statistic: {name} reads a population's figures, each sample's or case's, and a statistic is of the whole population"
                ),
            );
        }
        let takes = || {
            format!(
                "{name} takes one figure of a population of {}, or an expression of its figures, as {name}(offsets.offset)",
                statistic.population.what()
            )
        };
        let ([argument], []) = (&call.arguments.args[..], &call.arguments.keywords[..]) else {
            return self.fail(call.range(), takes());
        };
        self.within = true;
        let argument = self.convert(argument);
        self.within = false;
        let argument = argument?;
        let range = call.range();
        let marker =
            self.expression.text[range.start().to_usize()..range.end().to_usize()].to_string();
        let location = self.location(range);
        self.read.push(Read {
            statistic,
            argument,
            at: placed(self.expression, &location),
            marker: marker.clone(),
        });
        Some(Expr {
            at: location,
            node: Node::Name(vec![marker]),
        })
    }
}

/// The names that `tree` reads, each a path at its node's location, but the
/// statistics' (whose one part is a call's text), in the order of the tree.
pub fn names(tree: &Expr<Location>) -> Vec<(&[String], &Location)> {
    let mut found = Vec::new();
    let mut stack = vec![tree];
    while let Some(expr) = stack.pop() {
        match &expr.node {
            // A statistic's one part is its call's text; a word's path has
            // more than one.
            Node::Name(path) if !(path.len() == 1 && path[0].contains('(')) => {
                found.push((path.as_slice(), &expr.at));
            }
            Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
            Node::Binary(_, left, right) => {
                stack.push(right);
                stack.push(left);
            }
            Node::Call(_, args) => stack.extend(args.iter().rev()),
            _ => {}
        }
    }
    found
}
