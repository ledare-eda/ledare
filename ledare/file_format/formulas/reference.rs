// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading a reference to a circuit's object, `net("tail")`, of Ruff's
//! syntax tree (proposals/explicit_references.md): the call of a kind's word
//! with one string literal, at an argument that takes some of the kinds. The
//! kinds, their names' forms and their refusals are the crate
//! `reference_kinds`'s, which the hosts of scripts share.
//!
//! A reference is recognised where one belongs alone. A front end's own word
//! of a kind's spelling, as a schematic's `port_group(name, ports)`, is read
//! where that stands.

use reference_kinds::{Given, Kind, Reference, Wanted};
use ruff_python_ast::{Expr as Py, ExprCall};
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

/// The kind whose word `expr` calls, if it is such a call.
fn kind_called(expr: &Py) -> Option<(Kind, &ExprCall)> {
    let Py::Call(call) = expr else { return None };
    Some((Kind::named(word(call)?)?, call))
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
    let Some((kind, call)) = kind_called(expr) else {
        let refusal = match expr {
            Py::StringLiteral(_) => {
                let name = host.string_literal(expr, wanted.what)?;
                wanted.refusal(Given::Str(&name.value))
            }
            other => wanted.refusal(Given::Other(described(other))),
        };
        return fail(host, range, refusal);
    };
    let (positional, keywords) = (&call.arguments.args, &call.arguments.keywords);
    let ([argument], []) = (positional.as_ref(), keywords.as_ref()) else {
        return fail(
            host,
            range,
            format!("`{}` takes one name, by position", kind.word()),
        );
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
