// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading: a formula of Ruff's syntax tree to its [`Node`], or the
//! diagnostic of why it isn't one (stick_format.md, "Formulas", "Syntax");
//! and an entry's condition to its [`When`] ("Entries and conditions").
//!
//! A front end parses its file with Ruff's parser and reads its own words; it
//! reads each formula with [`node`], and each `when` with [`when`], which are
//! given what of the format is the front end's, a [`Host`]: where a name that
//! a formula uses is bound, and the type of the formula that it names, how a
//! string literal reads, and the words of what the format refuses in a
//! formula that only the format can say.

use ruff_python_ast::{BoolOp, CmpOp, Expr as Py, ExprCall, Number, Operator, UnaryOp};
use ruff_text_size::{Ranged, TextRange};

use crate::diagnostic::Diagnostic;
use crate::reference::{Shape, Written, malformed, shape};
use crate::tree::{ArithOp, CompareOp, Expr, LogicOp, Node, Span, Spanned};
use crate::typing::Type;
use crate::when::{When, WhenTerm};

/// What a front end gives the reading of its formulas.
pub trait Host {
    /// Takes a diagnostic of reading.
    fn diagnostic(&mut self, diagnostic: Diagnostic);

    /// A formula or a `when` uses the name `name`, written at `range`: the
    /// name of a formula bound above, or a diagnostic of why it isn't one.
    fn formula_name(&mut self, name: &str, range: Span);

    /// The type of the formula bound to `name`, where the front end types
    /// its formulas and that one has a type: what a `when` holds each of
    /// its switches to, a `Bool`.
    fn formula_type(&self, name: &str) -> Option<Type>;

    /// The string literal `expr`, a diagnostic calls it `what`: its value, or
    /// `None` after a diagnostic of why it isn't one.
    fn string_literal(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>>;

    /// Whether the format's formulas choose among references to the
    /// circuit's objects, `[net("a")] if c else [net("b")]`, which a call of
    /// a reference's word then writes.
    fn references(&self) -> bool {
        false
    }

    /// Why `word(...)`, a call of a word other than `p` and `pdk`, can't stand
    /// in a formula.
    fn call_refusal(&self, word: &str) -> String;

    /// Why `name := value` can't stand in a formula.
    fn label_refusal(&self) -> String;
}

pub(crate) fn span(range: TextRange) -> Span {
    Span::new(range.start().to_u32(), range.end().to_u32())
}

pub(crate) fn fail<T>(host: &mut impl Host, range: Span, message: impl Into<String>) -> Option<T> {
    host.diagnostic(Diagnostic::new(range, message));
    None
}

/// The word that `call` calls, if its function is a name.
pub(crate) fn word(call: &ExprCall) -> Option<&str> {
    match &*call.func {
        Py::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// Whether `expr` calls a reference's word.
fn is_reference(expr: &Py) -> bool {
    matches!(
        shape(expr),
        Shape::Reference(..) | Shape::Malformed(_) | Shape::Pin(_)
    )
}

/// The reference that `expr`, a formula or a list's element, writes, of
/// whatever kind: a [`Typer`](crate::Typer) holds it to the position's.
fn reference(host: &mut impl Host, expr: &Py) -> Option<Written> {
    let range = span(expr.range());
    match shape(expr) {
        Shape::Reference(kind, name) => {
            let name = host.string_literal(name, &format!("`{}`'s name", kind.word()))?;
            Some(Written { kind, name, range })
        }
        Shape::Malformed(kind) => fail(host, range, malformed(kind)),
        Shape::Str => fail(
            host,
            range,
            "a list holds references alone or strings alone, and this is a string",
        ),
        Shape::Pin(_) => fail(
            host,
            range,
            "`pin` is no kind of reference: a device has terminals, `term(\"M1.g\")`, and a block has \
             ports, `port(\"X1.y\")`",
        ),
        Shape::Other(other) => fail(
            host,
            range,
            format!(
                "a list in a formula holds literals, and this is {other}: a list whose members \
                 differ by variant is `[...] if c else [...]`"
            ),
        ),
    }
}

/// The formula that `expr` writes, or `None` after the diagnostics of why it
/// is none, which `host` takes. Its names aren't resolved and its types
/// aren't found: each name is given to `host`, and a
/// [`Typer`](crate::Typer) types the formula.
pub fn node(host: &mut impl Host, expr: &Py) -> Option<Node> {
    let range = span(expr.range());
    let refuse = |what: &str| format!("{what} is outside the format's formulas");
    let expr = match expr {
        Py::BooleanLiteral(literal) => Expr::Bool(literal.value),
        Py::NoneLiteral(_) => Expr::None,
        Py::NumberLiteral(number) => match &number.value {
            Number::Int(int) => match int.as_i64() {
                Some(value) => Expr::Int(value),
                None => return fail(host, range, "an integer too large for 64 bits"),
            },
            _ => {
                return fail(
                    host,
                    range,
                    "a number that isn't an integer: lengths are integers, in nm",
                );
            }
        },
        Py::StringLiteral(_) => Expr::Str(host.string_literal(expr, "a string")?.value),
        Py::List(list) if host.references() && list.elts.iter().any(is_reference) => {
            let mut written = Vec::new();
            for element in &list.elts {
                written.push(reference(host, element)?);
            }
            Expr::References(written)
        }
        Py::List(list) => {
            let mut values = Vec::new();
            for element in &list.elts {
                match element {
                    Py::StringLiteral(_) => values.push(host.string_literal(element, "a string")?),
                    other => {
                        return fail(
                            host,
                            span(other.range()),
                            format!(
                                "a list in a formula holds {}: a list whose members differ by \
                                 variant is `[...] if c else [...]`",
                                if host.references() {
                                    "string literals or references"
                                } else {
                                    "string literals"
                                }
                            ),
                        );
                    }
                }
            }
            Expr::List(values)
        }
        Py::Name(name) => {
            host.formula_name(name.id.as_str(), range);
            Expr::Name(name.id.to_string())
        }
        Py::Call(_) if host.references() && is_reference(expr) => {
            Expr::Reference(reference(host, expr)?)
        }
        Py::Call(call) => match word(call) {
            Some("pdk") if call.arguments.is_empty() => Expr::Pdk,
            Some("p") if call.arguments.is_empty() => {
                return fail(
                    host,
                    range,
                    "`p()` is the parameters message: a formula reads a field of it, \
                     `p().field`",
                );
            }
            Some(name @ ("p" | "pdk")) => {
                return fail(host, range, format!("`{name}()` takes no arguments"));
            }
            Some(name) => {
                let message = host.call_refusal(name);
                return fail(host, range, message);
            }
            None => return fail(host, range, refuse("a call")),
        },
        Py::Attribute(_) => {
            let mut path = Vec::new();
            let mut at = expr;
            while let Py::Attribute(attribute) = at {
                path.push(Spanned {
                    value: attribute.attr.id.to_string(),
                    range: span(attribute.attr.range),
                });
                at = &attribute.value;
            }
            path.reverse();
            match at {
                Py::Call(call) if word(call) == Some("p") && call.arguments.is_empty() => {
                    Expr::Parameter(path)
                }
                _ => {
                    return fail(
                        host,
                        range,
                        "an attribute that isn't a parameter's path, `p().field.field`",
                    );
                }
            }
        }
        Py::If(conditional) => Expr::If {
            test: Box::new(node(host, &conditional.test)?),
            body: Box::new(node(host, &conditional.body)?),
            orelse: Box::new(node(host, &conditional.orelse)?),
        },
        Py::Subscript(subscript) => {
            let Py::Dict(dict) = &*subscript.value else {
                return fail(
                    host,
                    range,
                    "a subscript that isn't a table's, `{\"a\": x, \"b\": y}[key]`",
                );
            };
            let mut entries = Vec::new();
            for item in &dict.items {
                let Some(key @ Py::StringLiteral(_)) = &item.key else {
                    let at = item
                        .key
                        .as_ref()
                        .map_or(span(item.value.range()), |k| span(k.range()));
                    return fail(host, at, "a table's keys are string literals");
                };
                let key = host.string_literal(key, "a table's key")?;
                entries.push((key, node(host, &item.value)?));
            }
            entries.sort_by(|(a, _), (b, _)| a.value.cmp(&b.value));
            Expr::Table {
                entries,
                key: Box::new(node(host, &subscript.slice)?),
            }
        }
        Py::Dict(_) => {
            return fail(
                host,
                range,
                "a dict in a formula is a table, which its key subscripts: \
                 `{\"a\": x, \"b\": y}[key]`",
            );
        }
        Py::UnaryOp(unary) => {
            let operand = Box::new(node(host, &unary.operand)?);
            match unary.op {
                UnaryOp::Not => Expr::Not(operand),
                UnaryOp::USub => Expr::Neg(operand),
                UnaryOp::UAdd => return fail(host, range, refuse("unary `+`")),
                UnaryOp::Invert => return fail(host, range, refuse("`~`")),
            }
        }
        Py::BinOp(binary) => {
            let op = match binary.op {
                Operator::Add => ArithOp::Add,
                Operator::Sub => ArithOp::Sub,
                Operator::Mult => ArithOp::Mul,
                Operator::FloorDiv => ArithOp::FloorDiv,
                Operator::Mod => ArithOp::Mod,
                Operator::Div => {
                    return fail(
                        host,
                        range,
                        "`/`: lengths are integers, and `//` divides them",
                    );
                }
                other => return fail(host, range, refuse(&format!("`{}`", other.as_str()))),
            };
            Expr::Arith {
                op,
                left: Box::new(node(host, &binary.left)?),
                right: Box::new(node(host, &binary.right)?),
            }
        }
        Py::Compare(compare) => {
            if compare.ops.len() != 1 {
                return fail(
                    host,
                    range,
                    "a chained comparison, `a < b < c`: write `a < b and b < c`",
                );
            }
            let op = match compare.ops[0] {
                CmpOp::Eq => CompareOp::Eq,
                CmpOp::NotEq => CompareOp::NotEq,
                CmpOp::Lt => CompareOp::Lt,
                CmpOp::LtE => CompareOp::LtE,
                CmpOp::Gt => CompareOp::Gt,
                CmpOp::GtE => CompareOp::GtE,
                other => return fail(host, range, refuse(&format!("`{}`", other.as_str()))),
            };
            Expr::Compare {
                op,
                left: Box::new(node(host, &compare.operands[0])?),
                right: Box::new(node(host, &compare.operands[1])?),
            }
        }
        Py::BoolOp(logic) => {
            let mut operands = Vec::new();
            for value in &logic.values {
                operands.push(node(host, value)?);
            }
            Expr::Logic {
                op: match logic.op {
                    BoolOp::And => LogicOp::And,
                    BoolOp::Or => LogicOp::Or,
                },
                operands,
            }
        }
        Py::Named(_) => {
            let message = host.label_refusal();
            return fail(host, range, message);
        }
        Py::FString(_) | Py::TString(_) => return fail(host, range, refuse("an f-string")),
        Py::BytesLiteral(_) => return fail(host, range, refuse("a bytes literal")),
        Py::Lambda(_) => return fail(host, range, refuse("a lambda")),
        Py::ListComp(_) | Py::SetComp(_) | Py::DictComp(_) | Py::Generator(_) => {
            return fail(host, range, refuse("a comprehension"));
        }
        Py::Tuple(_) => return fail(host, range, refuse("a tuple")),
        Py::Set(_) => return fail(host, range, refuse("a set")),
        Py::Starred(_) => return fail(host, range, refuse("`*`")),
        other => return fail(host, span(other.range()), refuse("this syntax")),
    };
    Some(Node { expr, range })
}

/// The condition that `expr`, an entry's `when`, writes: switches, the names
/// of formulas of type `Bool`, each maybe under `not`, joined by `and`; or
/// `None` after the diagnostic of why it is none, which `host` takes. Each
/// switch's name is given to `host`, and a switch that the host types as
/// other than a `Bool` is a diagnostic.
pub fn when(host: &mut impl Host, expr: &Py) -> Option<When> {
    // The terms of `and`s, also of one in parentheses: `(a and b) and c`.
    fn conjuncts<'e>(expr: &'e Py, terms: &mut Vec<&'e Py>) {
        match expr {
            Py::BoolOp(logic) if logic.op == BoolOp::And => {
                for value in &logic.values {
                    conjuncts(value, terms);
                }
            }
            other => terms.push(other),
        }
    }
    let mut terms = Vec::new();
    conjuncts(expr, &mut terms);
    let mut read = Vec::new();
    for term in terms {
        let (negated, name) = match term {
            Py::Name(name) => (false, name),
            Py::UnaryOp(unary) if unary.op == UnaryOp::Not => match &*unary.operand {
                Py::Name(name) => (true, name),
                _ => {
                    return fail(
                        host,
                        span(term.range()),
                        "a `when` is a conjunction of switches: the names of `Bool` formulas, \
                         each maybe under `not`, joined by `and`",
                    );
                }
            },
            _ => {
                return fail(
                    host,
                    span(term.range()),
                    "a `when` is a conjunction of switches: the names of `Bool` formulas, each \
                     maybe under `not`, joined by `and`; bind a condition to a name at the top of \
                     the file",
                );
            }
        };
        let switch = Spanned {
            value: name.id.to_string(),
            range: span(name.range),
        };
        host.formula_name(&switch.value, switch.range);
        if let Some(ty) = host.formula_type(&switch.value)
            && !ty.is_exactly_bool()
        {
            host.diagnostic(Diagnostic::new(
                switch.range,
                format!(
                    "`when` names switches, formulas of type `Bool`, and `{}` is of type `{ty}`",
                    switch.value
                ),
            ));
        }
        read.push(WhenTerm {
            negated,
            switch,
            range: span(term.range()),
        });
    }
    Some(When {
        terms: read,
        range: span(expr.range()),
    })
}
