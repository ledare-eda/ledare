// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expressions of quantities read from Python's expression syntax, as a
//! Starlark-like file writes them (decisions/specs.md, "Quantities and
//! units"): Ruff's tree of an expression, and the text that it was parsed
//! from, made the evaluator's tree (`quantity::evaluator`), each node at its
//! place in the text. Any reader of such a file, of specs or of benches,
//! converts its expressions here, so that the crate `quantity` holds no
//! parser and this crate is the one place where Python's syntax meets it.
//!
//! An expression holds:
//!
//! - numbers, `0.95`, `2`, `1e-9`;
//! - quantities, `q` of a string of a number, whitespace and a unit that the
//!   crate's grammar reads: `q("0.95 V")`, `q("-40 degC")`,
//!   `q("10 mV/(%/mm)")`, so that a reader tells a quantity from the plain
//!   strings, names of nets and fixtures, beside expressions in a call;
//! - names and attribute paths, `vdd`, `requirements.load`;
//! - unary `+` and `-`, binary `+ - * / **`, and parentheses;
//! - calls of the evaluator's functions, by position;
//! - `to` of an expression and a string of a unit, `to(x, "m")`, which
//!   states the expression's value in that unit;
//! - `pi()`, the constant, a number.
//!
//! A word, `q`, `to`, `pi` or a function, stands before `(` alone, as
//! Stick's words do (docs/stick_format.md, "Words, keywords and names"), so
//! that any other name is the file's, a word's too: `2 * pi` reads a name.
//!
//! Anything else is refused, at its place, saying what an expression holds.
//! So is a text longer than `MOST_LENGTH` or nesting brackets deeper than
//! `MOST_NESTING`, before Ruff parses it, and a tree deeper than the
//! evaluator's `MOST_DEPTH`, before it is converted, so that no parsing,
//! conversion or check recurses deeply.

use std::fmt;

use quantity::evaluator::{Binary, Error, Expr, FUNCTIONS, MOST_DEPTH, Node, Unary};
use ruff_python_ast::{Expr as Py, ExprCall, Number, Operator, UnaryOp};
use ruff_text_size::{Ranged, TextRange};

/// A place in a file's text: its range in bytes, and the line and column,
/// from 1 and in characters, where it starts. It displays as `line:column`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Location {
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub column: u32,
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

const HOLDS: &str = "an expression holds numbers, quantities as q(\"0.95 V\"), names, \
                     `+ - * / **`, parentheses and calls of the functions";

/// The call that writes a quantity, `q("0.95 V")`.
pub const QUANTITY: &str = "q";

/// The call that states a value in a unit, `to(x, "m")`.
pub const CONVERT: &str = "to";

/// The call that is the constant π, `pi()`.
pub const PI: &str = "pi";

/// The longest expression that `parse` reads, in bytes: a limit's is tens.
pub const MOST_LENGTH: usize = 1000;

/// The most brackets that an expression that `parse` reads nests.
pub const MOST_NESTING: usize = 32;

/// `text`, all of it one expression in Python's syntax, as the evaluator's
/// tree; or every error of parsing or converting it, at its place. A text
/// past `MOST_LENGTH` or `MOST_NESTING` is refused before it is parsed.
pub fn parse(text: &str) -> Result<Expr<Location>, Vec<Error<Location>>> {
    let lines = Lines::new(text);
    let whole = |end: usize| {
        let end = u32::try_from(end).unwrap_or(u32::MAX);
        lines.at(TextRange::new(0.into(), end.into()))
    };
    if text.len() > MOST_LENGTH {
        return Err(vec![Error {
            at: whole(text.len()),
            message: format!(
                "an expression is at most {MOST_LENGTH} bytes long: compute a part of it apart"
            ),
        }]);
    }
    let mut nesting = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => nesting += 1,
            ')' | ']' | '}' => nesting = nesting.saturating_sub(1),
            _ => {}
        }
        if nesting > MOST_NESTING {
            let at = u32::try_from(i).unwrap_or(u32::MAX);
            return Err(vec![Error {
                at: lines.at(TextRange::new(at.into(), (at + 1).into())),
                message: format!(
                    "an expression nests at most {MOST_NESTING} brackets: compute a part of it \
                     apart"
                ),
            }]);
        }
    }
    match ruff_python_parser::parse_expression(text) {
        Ok(parsed) => convert_in(parsed.expr(), text, &lines),
        Err(error) => Err(vec![Error {
            at: lines.at(error.location),
            message: format!("{}: {HOLDS}", error.error),
        }]),
    }
}

/// `expr`, which Ruff parsed from `text`, as the evaluator's tree; or every
/// error of converting it, at its place in `text`. A node deeper than the
/// evaluator's `MOST_DEPTH` is refused, unconverted.
pub fn convert(expr: &Py, text: &str) -> Result<Expr<Location>, Vec<Error<Location>>> {
    convert_in(expr, text, &Lines::new(text))
}

fn convert_in(
    expr: &Py,
    text: &str,
    lines: &Lines,
) -> Result<Expr<Location>, Vec<Error<Location>>> {
    let mut converter = Converter {
        text,
        lines,
        errors: Vec::new(),
        depth: 0,
        too_deep: false,
    };
    match converter.convert(expr) {
        Some(converted) if converter.errors.is_empty() => Ok(converted),
        _ => Err(converter.errors),
    }
}

/// Where each line of a text starts, which a location's line and column
/// count from: after `\n`, `\r\n` and a `\r` alone, as Ruff's lexer ends
/// lines.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        let mut starts = vec![0];
        let bytes = text.as_bytes();
        for (i, byte) in bytes.iter().enumerate() {
            let ends = match byte {
                b'\n' => true,
                b'\r' => bytes.get(i + 1) != Some(&b'\n'),
                _ => false,
            };
            if ends {
                starts.push(i + 1);
            }
        }
        Lines { text, starts }
    }

    fn at(&self, range: TextRange) -> Location {
        let start = range.start().to_usize().min(self.text.len());
        let line = self.starts.partition_point(|&s| s <= start);
        let line_start = self.starts[line - 1];
        let column = self
            .text
            .get(line_start..start)
            .map_or(0, |s| s.chars().count());
        Location {
            start: range.start().into(),
            end: range.end().into(),
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column + 1).unwrap_or(u32::MAX),
        }
    }
}

struct Converter<'a> {
    text: &'a str,
    lines: &'a Lines<'a>,
    errors: Vec<Error<Location>>,
    /// The nodes above the one converted.
    depth: usize,
    /// Whether a node was too deep, which the tree's error says once.
    too_deep: bool,
}

impl Converter<'_> {
    fn fail<T>(&mut self, range: TextRange, message: String) -> Option<T> {
        self.errors.push(Error {
            at: self.lines.at(range),
            message,
        });
        None
    }

    fn refuse<T>(&mut self, range: TextRange, what: &str) -> Option<T> {
        self.fail(
            range,
            format!("{what} is outside an expression of quantities: {HOLDS}"),
        )
    }

    /// `expr` converted, where it stands at most `MOST_DEPTH` nodes deep,
    /// as the evaluator's check holds a tree; a deeper node is refused,
    /// unconverted, at the first such place alone.
    fn convert(&mut self, expr: &Py) -> Option<Expr<Location>> {
        if self.depth == MOST_DEPTH {
            if std::mem::replace(&mut self.too_deep, true) {
                return None;
            }
            return self.fail(
                expr.range(),
                format!(
                    "an expression nests at most {MOST_DEPTH} operations deep: compute a part \
                     of it apart"
                ),
            );
        }
        self.depth += 1;
        let converted = self.node(expr);
        self.depth -= 1;
        converted
    }

    fn node(&mut self, expr: &Py) -> Option<Expr<Location>> {
        let range = expr.range();
        let at = self.lines.at(range);
        let node = match expr {
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => match int.as_i64() {
                    // Exact up to 2^53, and rounded once beyond.
                    Some(value) => Node::Number(value as f64),
                    None => {
                        return self.fail(
                            range,
                            "an integer past 64 bits: write it as a float, as 1e30".to_string(),
                        );
                    }
                },
                Number::Float(value) => Node::Number(*value),
                Number::Complex { .. } => return self.refuse(range, "a complex number"),
            },
            Py::StringLiteral(literal) => {
                return self.fail(
                    range,
                    format!(
                        "{:?} is a bare string: write a quantity as q(\"0.95 V\")",
                        literal.value.to_str()
                    ),
                );
            }
            Py::Name(name) => Node::Name(vec![name.id.to_string()]),
            Py::Attribute(_) => {
                let mut path = Vec::new();
                let mut base = expr;
                while let Py::Attribute(attribute) = base {
                    path.push(attribute.attr.id.to_string());
                    base = &attribute.value;
                }
                let Py::Name(name) = base else {
                    return self.fail(
                        range,
                        "an attribute of anything but a name: a path is a name's, as \
                         loop.phase_margin"
                            .to_string(),
                    );
                };
                path.push(name.id.to_string());
                path.reverse();
                Node::Name(path)
            }
            Py::UnaryOp(unary) => {
                let op = match unary.op {
                    UnaryOp::UAdd => Unary::Plus,
                    UnaryOp::USub => Unary::Minus,
                    UnaryOp::Not => return self.refuse(range, "`not`"),
                    UnaryOp::Invert => return self.refuse(range, "`~`"),
                };
                Node::Unary(op, Box::new(self.convert(&unary.operand)?))
            }
            Py::BinOp(binary) => {
                let op = match binary.op {
                    Operator::Add => Some(Binary::Add),
                    Operator::Sub => Some(Binary::Subtract),
                    Operator::Mult => Some(Binary::Multiply),
                    Operator::Div => Some(Binary::Divide),
                    Operator::Pow => Some(Binary::Power),
                    _ => None,
                };
                // Both operands, for their errors too.
                let (left, right) = (self.convert(&binary.left), self.convert(&binary.right));
                let Some(op) = op else {
                    return self.refuse(range, &format!("`{}`", binary.op.as_str()));
                };
                Node::Binary(op, Box::new(left?), Box::new(right?))
            }
            Py::Call(call) => {
                let Py::Name(name) = &*call.func else {
                    return self.fail(
                        range,
                        format!(
                            "a call of anything but a function's name: the functions are {}",
                            FUNCTIONS.join(", ")
                        ),
                    );
                };
                let function = name.id.as_str();
                if function == QUANTITY {
                    return self.literal(range, call);
                }
                if function == CONVERT {
                    return self.to(range, call);
                }
                if function == PI {
                    return self.pi(range, call);
                }
                let mut args = Vec::new();
                let mut failed = false;
                for arg in &call.arguments.args {
                    if let Py::Starred(_) = arg {
                        self.refuse::<()>(arg.range(), "`*` in a call");
                        failed = true;
                    } else if let Some(arg) = self.convert(arg) {
                        args.push(arg);
                    } else {
                        failed = true;
                    }
                }
                for keyword in &call.arguments.keywords {
                    self.fail::<()>(
                        keyword.range(),
                        format!("a keyword argument: {function} takes its arguments by position"),
                    );
                    failed = true;
                }
                if !FUNCTIONS.contains(&function) {
                    return self.fail(
                        call.func.range(),
                        format!(
                            "no function is named {function}: the functions are {}",
                            FUNCTIONS.join(", ")
                        ),
                    );
                }
                if failed {
                    return None;
                }
                Node::Call(function.to_string(), args)
            }
            Py::Compare(_) => return self.refuse(range, "a comparison"),
            Py::BoolOp(_) => return self.refuse(range, "`and` or `or`"),
            Py::Subscript(_) => return self.refuse(range, "a subscript"),
            Py::Lambda(_) => return self.refuse(range, "a lambda"),
            Py::ListComp(_) | Py::SetComp(_) | Py::DictComp(_) | Py::Generator(_) => {
                return self.refuse(range, "a comprehension");
            }
            Py::FString(_) | Py::TString(_) => {
                return self.refuse(range, "an f-string");
            }
            Py::BytesLiteral(_) => return self.refuse(range, "a bytes literal"),
            Py::BooleanLiteral(_) => return self.refuse(range, "a boolean"),
            Py::NoneLiteral(_) => return self.refuse(range, "`None`"),
            Py::If(_) => return self.refuse(range, "a conditional expression"),
            Py::List(_) | Py::Tuple(_) | Py::Set(_) | Py::Dict(_) => {
                return self.refuse(range, "a collection");
            }
            _ => return self.refuse(range, "this syntax"),
        };
        Some(Expr { at, node })
    }

    /// `pi()` at `range`, the constant, which takes no argument.
    fn pi(&mut self, range: TextRange, call: &ExprCall) -> Option<Expr<Location>> {
        if !call.arguments.args.is_empty() || !call.arguments.keywords.is_empty() {
            return self.fail(
                range,
                "pi() is the constant: it takes no argument".to_string(),
            );
        }
        Some(Expr::number(self.lines.at(range), std::f64::consts::PI))
    }

    /// `to(x, "m")` at `range`: its expression stated in its string's unit.
    fn to(&mut self, range: TextRange, call: &ExprCall) -> Option<Expr<Location>> {
        let takes = "to takes an expression and a string of a unit, as to(x, \"m\")";
        let ([value, unit], []) = (&call.arguments.args[..], &call.arguments.keywords[..]) else {
            return self.fail(range, takes.to_string());
        };
        let converted = self.convert(value);
        let unit = match unit {
            Py::StringLiteral(literal) if !literal.value.is_implicit_concatenated() => {
                let text = literal.value.to_str();
                if let Err(error) = quantity::check_unit(text) {
                    let at = self.within(literal.range, 0, text.len());
                    return self.fail(at, format!("{error}: {takes}"));
                }
                text.to_string()
            }
            other => return self.fail(other.range(), takes.to_string()),
        };
        Some(Expr::to(self.lines.at(range), converted?, &unit))
    }

    /// The quantity that `q(...)` at `range` writes, of its one string.
    fn literal(&mut self, range: TextRange, call: &ExprCall) -> Option<Expr<Location>> {
        let takes = "q takes one string, of a number, a space and a unit, as q(\"0.95 V\")";
        let [string] = &call.arguments.args[..] else {
            return self.fail(range, takes.to_string());
        };
        if !call.arguments.keywords.is_empty() {
            return self.fail(range, takes.to_string());
        }
        match string {
            Py::StringLiteral(literal) if literal.value.is_implicit_concatenated() => self.fail(
                literal.range,
                "strings written side by side: a quantity is one string, as q(\"0.95 V\")"
                    .to_string(),
            ),
            Py::StringLiteral(literal) => {
                self.quantity(range, literal.range, literal.value.to_str())
            }
            other => self.fail(other.range(), takes.to_string()),
        }
    }

    /// The quantity at `range` that a string literal at `string` writes,
    /// `value`: a number, whitespace and a unit.
    fn quantity(
        &mut self,
        range: TextRange,
        string: TextRange,
        value: &str,
    ) -> Option<Expr<Location>> {
        let form = "a quantity is q of a string of a number, a space and a unit, as q(\"0.95 V\")";
        let Some((number, unit)) = value
            .split_once(char::is_whitespace)
            .map(|(number, rest)| (number, rest.trim_start()))
        else {
            if value.parse::<f64>().is_ok() {
                return self.fail(
                    string,
                    format!("{value:?} has no unit: write the number {value} alone, without q"),
                );
            }
            return self.fail(string, format!("{value:?} has no number: {form}"));
        };
        let parsed = match number.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() => parsed,
            _ => return self.fail(string, format!("{value:?} starts with no number: {form}")),
        };
        if unit.is_empty() {
            return self.fail(
                string,
                format!("{value:?} has no unit: write the number {number} alone, without q"),
            );
        }
        if let Err(error) = quantity::check_unit(unit) {
            let at = self.within(string, value.len() - unit.len(), unit.len());
            return self.fail(at, format!("{error}: {form}"));
        }
        Some(Expr::quantity(self.lines.at(range), parsed, unit))
    }

    /// The range of `length` bytes from `offset` in the value of the string
    /// literal at `range`, where the text writes the value as it is,
    /// without escapes; else the literal's range.
    fn within(&self, range: TextRange, offset: usize, length: usize) -> TextRange {
        let written = &self.text[range.start().to_usize()..range.end().to_usize()];
        let prefix = written.find(['"', '\'']).unwrap_or(0);
        let quote = &written[prefix..prefix + 1];
        let quotes = if written[prefix..].starts_with(&quote.repeat(3)) {
            3
        } else {
            1
        };
        if written.contains('\\') {
            return range;
        }
        let start = range.start().to_usize() + prefix + quotes + offset;
        match (u32::try_from(start), u32::try_from(start + length)) {
            (Ok(start), Ok(end)) => TextRange::new(start.into(), end.into()),
            _ => range,
        }
    }
}

#[cfg(test)]
#[path = "from_python_tests.rs"]
mod tests;
