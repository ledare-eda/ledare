// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The formulas of Ledare's formats that a block's parameters configure:
//! values that depend on a parameter, written in Python's expression syntax
//! with none of Python's meaning (stick_format.md, "Formulas"). A stick
//! diagram's front end, in ledare/layout/stick/frontend/, reads its formulas
//! with this crate, and so does a drawn schematic's, in
//! ledare/schematic/format/ (proposals/done/schematic_format.md, "What a file
//! reads").
//!
//! This crate is `formulas`. It depends on neither front end, on no layout's
//! check, and on Ruff's syntax tree, which the crate `file_format` that it
//! stands beneath doesn't link (proposals/done/schematic_format.md, "Where the code
//! lives").
//!
//! - [`tree`]'s [`Node`] is a formula as written, each node with its text
//!   range; a [`Binding`] binds one to a name at the top of a file, and a
//!   [`Formula<T>`] is one at a position of a type `T`, of [`types`].
//! - [`read::node`] reads a formula of Ruff's syntax tree, given what of its
//!   format is the front end's, a [`read::Host`]; [`read::when`] reads an
//!   entry's condition, a [`When`], whose [`Switches`] say in a variant
//!   whether the entry exists.
//! - [`Schema::new`] takes what types a block's formulas, its parameters'
//!   descriptors and its PDKs, or [`Schema::without_pdks`] its parameters'
//!   alone, for a format that reads no PDK, as a drawn schematic's; and a
//!   [`Typer`] types the formulas against it, once, without any variant's
//!   values, a position's where what its front end says [`Holds`] there.
//! - An [`Evaluator`] evaluates them in a variant, its parameters and its
//!   PDK, or its parameters alone ([`Evaluator::without_pdk`]), to their
//!   [`Values`], each with its [`Source`]: a formula that fails there is its
//!   diagnostic.
//! - [`reference::reference`] reads a reference to a circuit's object,
//!   `net("tail")`, at an argument that takes one, which a front end's own
//!   tree holds. [`tree`] holds those that a formula chooses among, in a
//!   format that lets one ([`read::Host::references`]).
//! - [`print`] writes a formula's canonical text.
//! - A [`Diagnostic`] is a failure at a place in the text, in the variants
//!   where it holds, which a front end renders.

#![deny(missing_docs)]

mod diagnostic;
mod evaluate;
pub mod print;
pub mod read;
pub mod reference;
mod schema;
pub mod tree;
pub mod types;
mod typing;
mod when;

#[cfg(test)]
mod tests;

pub use diagnostic::Diagnostic;
pub use evaluate::{Evaluated, Evaluator, Mismatch, Source, Value, Values};
pub use schema::{MessageSchema, Pdk, Reading, Schema};
pub use tree::{ArithOp, Binding, CompareOp, Expr, Formula, LogicOp, Node, Span, Spanned};
pub use typing::{Expect, Holds, Names, Strings, Type, Typer};
pub use when::{Switches, When, WhenTerm};
