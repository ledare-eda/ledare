// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A drawn schematic's front end, the crate `schematic_format`: it reads a
//! `.schi` file — a block's ports, optional block symbol, placed parts,
//! `wires`, `labels`, `intents`, and `requires` — into a [`Document`], and
//! prints a document as the format's one canonical text
//! (proposals/done/schematic_format.md, "The format", "The front end";
//! proposals/done/schematic_geometry.md).
//!
//! A `.schi` file is written in Python's syntax, with none of Python's
//! meaning, as a stick diagram, a bench and a spec are: Ruff's parser reads
//! it, and its syntax tree stays inside [`read`]. What it shares with the
//! other formats and with a script's host is each one's crate:
//!
//! - its formulas are the crate `formulas`' (ledare/file_format/formulas/),
//!   Stick's, typed against the block's parameters with no PDK, as a
//!   `.schi` file reads none;
//! - its geometry, connectivity, picture checks, and symbols are the crate
//!   `schematic_geometry`'s (ledare/schematic/geometry/);
//! - its prose is written by the rule of the crate `prose_blocks`
//!   (ledare/file_format/prose/);
//! - its words are the vocabulary's, the crate `schematic_words`
//!   (ledare/schematic/words/), which the reader looks each call's word up
//!   in, beside the format's own (`schematic`, `wire`, `label`, `port`, `x`,
//!   `y`, `box`, `triangle`, `trapezoid`, `drawn`, `symbol_pin`, `instance`, `child`,
//!   `p`, `preset_match`, and `require`);
//! - an entry's `when` and its switches are the formulas crate's, as a
//!   stick diagram's are, and an entry's `when` narrows what the entry
//!   reads, which the crate types by what this front end says holds
//!   (`formulas::Holds`).
//!
//! The API:
//!
//! - [`Schema::new`] takes what types a file: the block's descriptors and
//!   the full name of its parameters message.
//! - [`read`] refuses everything that the format refuses before a variant,
//!   each refusal a [`Diagnostic`] at its place in the text: so a `Document`
//!   is a file whose names all resolve and whose formulas and paths all
//!   type, for every variant. [`read_shape`] reads its shape alone, with no
//!   schema.
//! - [`print`] is the formatter: `print(read(t))` is `t` for every canonical
//!   text `t`, and `read(print(d))` is `d` but for text ranges;
//!   [`print_intent`] prints one intent as `print` does in its list.
//! - [`format`] prints a text that it reads without a schema, which the
//!   formatter, `schi_fmt`, does, as it knows no block.
//! - [`declare`] and [`declare_with_scene`] write a variant's declarations,
//!   the `Declarations` that a script's host writes
//!   (ledare/schematic/procedural/declarations.proto), so that the same finish
//!   makes the circuit: they read and type the file of their [`Inputs`],
//!   evaluate it on the variant's parameters, which says which parts, wires,
//!   labels, and intents exist there, resolve connectivity (and full scene and
//!   block symbol in [`declare_with_scene`]) through `schematic_geometry`,
//!   check the module's intents, and write each port, part, and intent that
//!   exists with the place of its entry; or give every error at its place.
//!   `schi_declarations` runs them, with the scripts' host's arguments and
//!   exit codes.

#![deny(missing_docs)]

mod declare;
mod document;
mod geometry;
mod module;
mod paths;
mod print;
mod prose;
mod read;
mod schema;
mod types;
mod variant;
mod words;

#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod tests;

pub use buffa_descriptor::DescriptorPool;
pub use declare::{DeclaredScene, Inputs, declare, declare_with_scene, symbol_of};
pub use document::*;
pub use formulas::Diagnostic;
pub use geometry::{Axis, format_style_note, places, shift};
pub use print::{WIDTH, print, print_intent};
pub use read::{read, read_shape};
pub use schema::Schema;
pub use schematic_geometry::scene_proto::{Scene, StyleNote};
pub use schematic_geometry::symbol_proto::Symbol;

/// The canonical text of `text`, read for its shape alone: its words,
/// keywords, positions and literals, with no name bound, no formula or path
/// typed and no name's form checked. For a text that [`read`] reads, it is
/// `print(read(text))`. Or the diagnostics of why its shape doesn't read;
/// or, where the canonical text doesn't read back to the same document but
/// for its ranges, why it is left as it is, so that no formatter writes a
/// text that means another or nothing, as the bench format's formatter holds
/// its own (ledare/spec/format/print.rs, `format`).
pub fn format(text: &str) -> Result<String, Vec<Diagnostic>> {
    let document = read::read_shape(text)?;
    let printed = print(&document);
    verified(&document, printed)
}

/// `printed`, the canonical text of `document`, where it reads back to
/// `document` but for its ranges; else why it is refused, at the text's
/// start, as a fault of the printer's.
fn verified(document: &Document, printed: String) -> Result<String, Vec<Diagnostic>> {
    let refused = |why: String| {
        Err(vec![Diagnostic::new(
            Span::default(),
            format!(
                "its canonical text {why}, so it is left as it is: a fault of the format's printer"
            ),
        )])
    };
    match read::read_shape(&printed) {
        Ok(again) if again.erased() == document.erased() => Ok(printed),
        Ok(_) => refused("reads back to another document".to_string()),
        Err(diagnostics) => {
            let first = &diagnostics[0];
            let before = &printed[..(first.range.start as usize).min(printed.len())];
            let line = before.matches('\n').count() + 1;
            let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
            refused(format!(
                "doesn't read at {line}:{column}: {}",
                first.message
            ))
        }
    }
}
