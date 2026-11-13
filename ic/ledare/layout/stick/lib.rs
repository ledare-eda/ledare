//! Stick's front end: it reads a stick diagram, a block's rows and routing
//! stored as `<block>.stk`, into a [`Document`], and prints a document as the
//! format's one canonical text.
//!
//! The format is ic/ledare/docs/stick_format.md, and the plan of this crate
//! ic/ledare/docs/proposals/stick.md, "The front end". A stick diagram is
//! written in Python's expression syntax, with none of Python's meaning: Ruff's
//! parser reads it, and its syntax tree stays inside [`read`].
//!
//! - [`Schema::new`] takes what types a block's formulas: its parameters'
//!   descriptors and its PDKs.
//! - [`read`] refuses everything that stick_format.md, "Reading refuses",
//!   lists, each refusal a [`Diagnostic`] at its place in the text, so a
//!   `Document` is a stick diagram whose names all resolve to things of the
//!   kinds that their positions allow and whose formulas all type.
//! - [`print`] is the formatter: `print(read(t))` is `t` for every canonical
//!   text `t`, and `read(print(d))` is `d` but for text ranges.
//! - [`format`] prints a text that it reads without a schema, which the
//!   formatter of `//:format` does, as it knows no block.
//!
//! - [`switches`] evaluates each switch in a variant, its parameters and its
//!   PDK, so each entry's presence, and [`evaluate`] each formula there, each
//!   value with its [`Source`]: a formula that fails in the variant is its
//!   diagnostic.
//!
//! The checks against a variant's schematic (stick_format.md, "Each variant
//! checks") come later, from a `Document` and its variant's values.

#![deny(missing_docs)]

mod diagnostic;
mod document;
mod evaluate;
mod print;
mod read;
mod schema;
mod typing;

#[cfg(test)]
mod tests;

pub use buffa_descriptor::DescriptorPool;
pub use buffa_descriptor::reflect::DynamicMessage;
pub use diagnostic::Diagnostic;
pub use document::*;
pub use evaluate::{EdgePin, Evaluated, Source, Switches, Value, Values, evaluate, switches};
pub use print::{WIDTH, print};
pub use read::read;
pub use schema::{Pdk, Schema};

/// The canonical text of `text`, read for its shape alone: its words,
/// keywords, positions, literals and labels, with no name resolved and no
/// formula typed. For a text that [`read`] reads, it is `print(read(text))`.
/// Or the diagnostics of why its shape doesn't read.
pub fn format(text: &str) -> Result<String, Vec<Diagnostic>> {
    read::read_shape(text).map(|document| print(&document))
}
