// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's computed columns (proposals/done/looks.md, step 13; "Columns"):
//! which of a look's formulas are a column's, and what a query's columns
//! compute, in their order, which the look's checker types
//! (look_columns.rs) and the look's program evaluates over each plot's
//! rows (`quantity::evaluator::rows`).
//!
//! - **A formula is a column's** where it reads a plot's vector, `v(...)`
//!   or `i(...)`, calls a complex value's word, `phase`, `real` or `imag`,
//!   or reads a column's formula above it: `t = v("out") / v("inp")`. It
//!   names an expression that a column reads and that no table exports.
//!   Every other formula is a value's, the spec's language's, which a
//!   window, a `where` and a query's conditions read, and which a column
//!   reads as one value at every row.
//! - **A column is named** by its label, `vod := ...`, or, a bare term, by
//!   its vector, as a plot's table names it, `v(outp)`.
//! - **A query computes**, in order, the column formulas that its columns
//!   read, themselves or through each other, in the file's order, and then
//!   its columns, each of which reads the formulas and the columns before
//!   it.

use std::collections::BTreeSet;

use quantity::evaluator::Expr;
use quantity_from_python::Location;

use crate::expression::{self, vector_of};
use crate::model::{Column, Expression, Formula, Look, Query, formula};
use crate::print;

/// The names of a plot's axes in its table: a transient's time, an AC
/// analysis's frequency, whose fields are `real(frequency)` and
/// `imag(frequency)`, and a DC sweep's, which a column's label names none
/// of, as a table's fields would then repeat one.
pub const AXES: &[&str] = &["frequency", "sweep", "time"];

/// Whether each of `formulas`, a look's, is a column's, in their order.
pub fn of_columns(formulas: &[Formula]) -> Vec<bool> {
    let mut columns: BTreeSet<&str> = BTreeSet::new();
    let mut found = Vec::with_capacity(formulas.len());
    for bound in formulas {
        let column = match &bound.value {
            // What converts in the look's mode and not in the spec's reads a
            // vector or calls a complex value's word; an expression that
            // converts in neither is a value's, whose conversion's errors
            // the checker gives.
            Some(formula::Value::Expression(value)) => match expression::look_tree(value) {
                Ok(converted) => {
                    expression::tree(value, false).is_err()
                        || expression::names(&converted.tree).iter().any(|(path, _)| {
                            vector_of(path).is_some()
                                || (path.len() == 1 && columns.contains(path[0].as_str()))
                        })
                }
                Err(_) => false,
            },
            _ => false,
        };
        if column {
            columns.insert(&bound.name);
        }
        found.push(column);
    }
    found
}

/// `formulas`, a look's, but its columns': the formulas of values, of
/// conditions, of tables and of dicts, as a spec's language reads them, in
/// their order.
pub fn value_formulas(formulas: &[Formula]) -> Vec<Formula> {
    formulas
        .iter()
        .zip(of_columns(formulas))
        .filter(|(_, column)| !column)
        .map(|(bound, _)| bound.clone())
        .collect()
}

/// What a query computes, one step of it: a column formula that its
/// columns read, or one of its columns.
#[derive(Clone, Debug)]
pub struct Computed<'l> {
    /// The name that later steps read it by: the formula's, the column's
    /// label, or a bare term's as the look writes it, `v("outp")`.
    pub name: String,
    pub value: &'l Expression,
    /// Of a column, its place among the query's columns; none of a
    /// formula.
    pub column: Option<usize>,
    /// Of a formula, its place among the look's formulas.
    pub formula: Option<usize>,
}

/// What `asked`, a query of `look`, computes, in order: each column
/// formula that its columns read, themselves or through each other, in the
/// file's order, then each of its columns. A column without a value, which
/// the structure refuses, is left out.
pub fn computed<'l>(look: &'l Look, asked: &'l Query) -> Vec<Computed<'l>> {
    let columns = of_columns(&look.formulas);
    let formula_of = |name: &str| {
        look.formulas
            .iter()
            .enumerate()
            .find(|(at, bound)| columns[*at] && bound.name == name)
    };
    // The column formulas that the columns read, through each other.
    let mut read: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<&Expression> = asked
        .columns
        .iter()
        .filter_map(|column| column.value.as_option())
        .collect();
    while let Some(value) = stack.pop() {
        for name in bare_names(value) {
            if let Some((at, bound)) = formula_of(&name)
                && read.insert(at)
                && let Some(formula::Value::Expression(found)) = &bound.value
            {
                stack.push(found);
            }
        }
    }
    let mut steps = Vec::new();
    for at in read {
        let bound = &look.formulas[at];
        if let Some(formula::Value::Expression(value)) = &bound.value {
            steps.push(Computed {
                name: bound.name.clone(),
                value,
                column: None,
                formula: Some(at),
            });
        }
    }
    for (place, column) in asked.columns.iter().enumerate() {
        let Some(value) = column.value.as_option() else {
            continue;
        };
        steps.push(Computed {
            name: read_as(column).unwrap_or_default(),
            value,
            column: Some(place),
            formula: None,
        });
    }
    steps
}

/// The names of one part that `value`, converted in the look's mode,
/// reads: the formulas and the labels that it may name.
fn bare_names(value: &Expression) -> Vec<String> {
    expression::look_tree(value)
        .map(|converted| {
            expression::names(&converted.tree)
                .into_iter()
                .filter(|(path, _)| path.len() == 1)
                .map(|(path, _)| path[0].clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The vectors that `tree`, a column's or a column formula's, reads, each
/// once, in its order: each its word, `v` or `i`, and what it names, `outp`
/// or `DUT/tail`.
pub fn vectors(tree: &Expr<Location>) -> Vec<(&'static str, String)> {
    let mut found: Vec<(&'static str, String)> = Vec::new();
    for (path, _) in expression::names(tree) {
        if let Some((word, name)) = vector_of(path) {
            let vector = (word, name.to_string());
            if !found.contains(&vector) {
                found.push(vector);
            }
        }
    }
    found
}

/// The vector that `value`, a column, names where it is a bare term: its
/// word, `v` or `i`, and its string.
pub fn bare(value: &Expression) -> Option<(&'static str, String)> {
    let converted = expression::look_tree(value).ok()?;
    match &converted.tree.node {
        quantity::evaluator::Node::Name(path) => {
            vector_of(path).map(|(word, name)| (word, name.to_string()))
        }
        _ => None,
    }
}

/// The name that a bare term, `term`, is read by: as the look writes it,
/// `v("outp")`.
pub fn term_name(term: &(&'static str, String)) -> String {
    format!("{}({})", term.0, print::quote(&term.1))
}

/// The name that `column` is read by in the look, which no two columns of
/// a query share: its label, or a bare term's as the look writes it,
/// `v("outp")`; none of a computed column without a label, which the
/// reader and the structure refuse.
pub fn read_as(column: &Column) -> Option<String> {
    if !column.name.is_empty() {
        return Some(column.name.clone());
    }
    bare(column.value.as_option()?).map(|term| term_name(&term))
}

/// The name of `column` in a plot's table: its label, or a bare term's
/// without its quotes, `v(outp)`, `i(VDD)`, `v(DUT/tail)`.
pub fn table_name(column: &Column) -> Option<String> {
    if !column.name.is_empty() {
        return Some(column.name.clone());
    }
    let (word, name) = bare(column.value.as_option()?)?;
    Some(format!("{word}({name})"))
}
