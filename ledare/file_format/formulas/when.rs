// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An entry's condition, `when = cond`: a conjunction of switches, formulas
//! of type `Bool` bound at the top of a file, each maybe under `not`
//! (stick_format.md, "Entries and conditions"); and each switch's value in a
//! variant, so whether each entry exists there. A stick diagram's entries
//! take one, and so do a drawn schematic's parts, intents and sheets
//! (proposals/done/schematic_format.md, "`when`, `require` and prose").
//!
//! What a format's entry is, and which take a `when`, is the format's: this
//! module reads a `when` ([`read::when`](crate::read::when)), prints it as
//! the formula that it is written as ([`When::node`]) and evaluates its
//! switches ([`Switches`]).

use std::collections::BTreeMap;

use crate::evaluate::{Evaluated, Evaluator, Value};
use crate::tree::{Expr, LogicOp, Node, Span, Spanned};

/// `when = a and not b`: a conjunction of switches.
#[derive(Clone, Debug, PartialEq)]
pub struct When {
    /// The switches, each maybe under `not`.
    pub terms: Vec<WhenTerm>,
    /// The whole condition.
    pub range: Span,
}

/// A switch in a `when`, or `not` a switch.
#[derive(Clone, Debug, PartialEq)]
pub struct WhenTerm {
    /// Whether it is written `not switch`.
    pub negated: bool,
    /// The name of a formula of type `Bool`.
    pub switch: Spanned<String>,
    /// The term, `not` included.
    pub range: Span,
}

impl When {
    /// The formula that it is written as, which a printer prints: its
    /// switches, each maybe under `not`, joined by `and`.
    pub fn node(&self) -> Node {
        let terms: Vec<Node> = self
            .terms
            .iter()
            .map(|term| {
                let name = Node {
                    expr: Expr::Name(term.switch.value.clone()),
                    range: term.switch.range,
                };
                if term.negated {
                    Node {
                        expr: Expr::Not(Box::new(name)),
                        range: term.range,
                    }
                } else {
                    name
                }
            })
            .collect();
        match <[Node; 1]>::try_from(terms) {
            Ok([term]) => term,
            Err(terms) => Node {
                expr: Expr::Logic {
                    op: LogicOp::And,
                    operands: terms,
                },
                range: self.range,
            },
        }
    }
}

/// Each switch's value in a variant, and so each entry's presence. A switch
/// is a formula of type `Bool` that a `when` names (stick_format.md,
/// "Switches"). One that fails to evaluate is unknown, and its failure is
/// the evaluator's diagnostic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    values: BTreeMap<String, Option<bool>>,
}

impl Switches {
    /// Each switch of `names` evaluated by `evaluator`, in its variant: its
    /// value, or unknown where it fails, which the evaluator's diagnostics
    /// say why.
    pub fn evaluate(
        evaluator: &mut Evaluator,
        names: impl IntoIterator<Item = String>,
    ) -> Switches {
        let values = names
            .into_iter()
            .map(|name| {
                let value = match evaluator.named(&name) {
                    Some(Evaluated {
                        value: Value::Bool(value),
                        ..
                    }) => Some(value),
                    _ => None,
                };
                (name, value)
            })
            .collect();
        Switches { values }
    }

    /// Each switch of `names` unknown, as in a variant that isn't one of
    /// the file's block.
    pub fn unknown(names: impl IntoIterator<Item = String>) -> Switches {
        Switches {
            values: names.into_iter().map(|name| (name, None)).collect(),
        }
    }

    /// The switch `name`'s value: `None` where it is unknown, or isn't a
    /// switch.
    pub fn get(&self, name: &str) -> Option<bool> {
        self.values.get(name).copied().flatten()
    }

    /// Each switch, by name, and its value: `None` where it is unknown.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Option<bool>)> {
        self.values
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
    }

    /// Whether `when` holds: `None` where it is unknown, as a switch that it
    /// needs is.
    pub fn holds(&self, when: &When) -> Option<bool> {
        let mut known = true;
        for term in &when.terms {
            match self.get(&term.switch.value) {
                Some(value) if value == term.negated => return Some(false),
                Some(_) => {}
                None => known = false,
            }
        }
        known.then_some(true)
    }

    /// Whether an entry whose own `when` is `when` exists: always where it
    /// has none, and `None` where it is unknown. An entry within another,
    /// as a wire of a stick diagram's track, exists only where the other
    /// does too, which its format asks.
    pub fn exists(&self, when: Option<&When>) -> Option<bool> {
        when.map_or(Some(true), |when| self.holds(when))
    }
}
