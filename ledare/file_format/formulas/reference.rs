// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading a reference to a circuit's object, `net("tail")`, of Ruff's
//! syntax tree (proposals/done/explicit_references.md): the call of a kind's word
//! with one string literal, at an argument that takes some of the kinds. The
//! kinds, their names' forms and their refusals are the crate
//! `reference_kinds`'s, which the hosts of scripts share.
//!
//! A reference is recognised where one belongs alone. A front end's own word
//! of a kind's spelling, as a schematic's `port_group(name, ports)`, is read
//! where that stands.

use reference_kinds::{Given, Kind, Reference, Wanted};
use ruff_python_ast::Expr as Py;
use ruff_text_size::Ranged;

use crate::diagnostic::Diagnostic;
use crate::read::{Host, fail, span, word};
use crate::tree::{Span, Spanned};

/// A reference as written, with where its call and the name in it stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The kind that its word states.
    pub kind: Kind,
    /// The name in it, at its string literal.
    pub name: Spanned<String>,
    /// The whole call.
    pub range: Span,
}

impl Written {
    /// The reference without its places.
    pub fn reference(&self) -> Reference {
        Reference {
            kind: self.kind,
            name: self.name.value.clone(),
        }
    }
}

/// What an expression is where a reference belongs.
#[derive(Clone, Copy, Debug)]
pub enum Shape<'e> {
    /// A kind's word around one argument by position, which a string literal
    /// is to be.
    Reference(Kind, &'e Py),
    /// A kind's word around something else.
    Malformed(Kind),
    /// `pin` around one argument, which is no kind's word
    /// ([`Given::Pin`]).
    Pin(&'e Py),
    /// A string literal.
    Str,
    /// Anything else, as a message names it.
    Other(&'static str),
}

/// The shape of `expr`.
pub fn shape(expr: &Py) -> Shape<'_> {
    let call = match expr {
        Py::StringLiteral(_) => return Shape::Str,
        Py::Call(call) => call,
        _ => return Shape::Other(described(expr)),
    };
    let argument = match (&*call.arguments.args, &*call.arguments.keywords) {
        ([argument], []) => Some(argument),
        _ => None,
    };
    // A port's name says whose it is, and one that is no plain string is
    // refused as such, whosever.
    let name = match argument {
        Some(Py::StringLiteral(literal)) => literal.value.to_str(),
        _ => "",
    };
    let word = word(call);
    match (word.and_then(|word| Kind::named(word, name)), argument) {
        (Some(kind), Some(argument)) => Shape::Reference(kind, argument),
        (Some(kind), None) => Shape::Malformed(kind),
        (None, Some(argument)) if word == Some("pin") => Shape::Pin(argument),
        (None, _) => Shape::Other(described(expr)),
    }
}

/// Why a kind's word around anything but one string is refused.
pub fn malformed(kind: Kind) -> String {
    format!("`{}` takes one name, by position", kind.word())
}

/// The reference that `expr` writes, of a kind that `wanted` takes, or
/// `None` after the diagnostic of why it is none, which `host` takes. Its
/// name's form is held only where `checking`, as a formatter reads a file's
/// shape alone. Its kind is part of that shape: a front end's tree holds the
/// name at an argument of one kind, so that a formatter which took another
/// would write the reference as the kind that the argument takes.
pub fn reference(
    host: &mut impl Host,
    expr: &Py,
    wanted: Wanted,
    checking: bool,
) -> Option<Written> {
    let range = span(expr.range());
    let (kind, argument) = match shape(expr) {
        Shape::Reference(kind, argument) => (kind, argument),
        Shape::Malformed(kind) => return fail(host, range, malformed(kind)),
        Shape::Str => {
            let name = host.string_literal(expr, wanted.what)?;
            return fail(host, range, wanted.refusal(Given::Str(&name.value)));
        }
        Shape::Pin(argument) => {
            let name = host.string_literal(argument, "`pin`'s name")?;
            return fail(host, range, wanted.refusal(Given::Pin(&name.value)));
        }
        Shape::Other(other) => return fail(host, range, wanted.refusal(Given::Other(other))),
    };
    if !wanted.kinds.contains(&kind) {
        let given = Reference {
            kind,
            name: host.string_literal(argument, wanted.what)?.value,
        };
        return fail(host, range, wanted.refusal(Given::Reference(&given)));
    }
    let name = host.string_literal(argument, &format!("`{}`'s name", kind.word()))?;
    let written = Written { kind, name, range };
    if checking && let Err(why) = wanted.check(&written.reference()) {
        host.diagnostic(Diagnostic::new(range, why));
        return None;
    }
    Some(written)
}

/// `expr`, which is no string and no reference, as a refusal names it.
fn described(expr: &Py) -> &'static str {
    match expr {
        Py::List(_) => "a list",
        Py::Dict(_) => "a dict",
        Py::Tuple(_) => "a tuple",
        Py::NumberLiteral(_) => "a number",
        Py::BooleanLiteral(_) => "a bool",
        Py::NoneLiteral(_) => "`None`",
        Py::Name(_) => "a name",
        Py::Call(_) => "another call",
        _ => "an expression",
    }
}
