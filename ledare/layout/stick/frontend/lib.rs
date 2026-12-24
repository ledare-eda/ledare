// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stick's front end: it reads a stick diagram, a block's rows and routing
//! stored as `<block>.stk`, into a [`Document`], and prints a document as the
//! format's one canonical text.
//!
//! This crate is `stick_frontend`. Stick's expansion, in
//! ledare/layout/stick/expansion/, compiles a [`Variant`] into the rows'
//! declarations and the routing IR; it depends on this crate, never the
//! reverse, which Bazel's visibility enforces
//! (docs/internal/decisions/routing.md, "Stick's expansion depends on
//! its front end, never the reverse, ...").
//!
//! The format is docs/stick_format.md, and the plan of this crate
//! docs/proposals/done/stick.md, "The front end". A stick diagram is
//! written in Python's expression syntax, with none of Python's meaning: Ruff's
//! parser reads it, and its syntax tree stays inside [`read`].
//!
//! Its formulas are the crate `formulas`' (ledare/file_format/formulas/):
//! their tree, their reading from Ruff's, their typing, their evaluation in a
//! variant and their printing, which a drawn schematic's front end is to
//! share (proposals/done/schematic_format.md, step 2a). This crate re-exports
//! what its own API names of them.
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
//! - [`Facts`] are what the checks read of the block in a variant: its
//!   circuit from its schematic, the images of its nets under its schematic's
//!   pairs, and its PDK's layers.
//! - [`resolve`] runs every check of stick_format.md's "Each variant checks"
//!   on a document, its variant's switches and values, and its facts, and
//!   gives a [`Variant`]: the entries that exist there, each reference to the
//!   one definition that exists, each formula's value, and the points that no
//!   symmetry statement gives an image. The expansion reads a `Variant`.
//!
//! - [`apply`] makes a track edit, a [`Edit`]: a track moved within its
//!   list, two neighbouring tracks merged, or one split, on a document,
//!   with the checks that the text alone shows, and [`edit`] makes a
//!   sequence of them, checked besides in each variant
//!   (stick_format.md, "Editing tracks"); [`apply_in`] and [`edit_in`] make
//!   them on a subcell's tracks, in its scope.
//!
//! A diagram's subcells, `def name():` (stick_format.md, "Subcells"), are
//! scopes of their own: [`read`] resolves each name by its binding in its
//! scope, [`evaluate`] and [`switches`] evaluate each scope's formulas and
//! `when`s, and [`resolve`] checks each subcell of the call tree in the
//! variant, those that the block's layout calls and those that they call,
//! against its [`Part`], a cut of the block's circuit, and the call tree
//! whole. [`levels`] gives each subcell's level in the tree, and [`beyond`]
//! refuses the calls deeper than the block's `subcell_depth`. [`derived`]
//! prints a scope alone, its derived source, which [`read_derived`] reads
//! and [`resolve_derived`] resolves, as the build's actions on one subcell
//! do.

#![deny(missing_docs)]

mod canonical;
mod checks;
mod document;
mod edit;
mod evaluate;
mod facts;
mod held;
mod lists;
mod order;
mod parts;
mod print;
mod read;
mod report;
mod resolve;
mod shield;
mod symmetry;
pub mod variant;

#[cfg(test)]
mod interface_tests;
#[cfg(test)]
mod tests;

pub use buffa_descriptor::DescriptorPool;
pub use buffa_descriptor::reflect::DynamicMessage;
pub use document::*;
pub use edit::{
    Edit, Place, Refusal, Which, apply, apply_in, bound_names, edit, edit_in, edit_text,
    edit_text_in,
};
pub use evaluate::{Switches, evaluate, switches};
pub use facts::{
    Device, DeviceKind, Facts, MatchGroup, PdkLayers, PlacedGroup, Port, Role, UnitSize,
};
pub use formulas::{Diagnostic, Evaluated, Pdk, Schema, Source, Value, Values};
pub use lists::empty_step;
pub use parts::{Part, beyond, levels};
pub use print::{WIDTH, derived, print};
pub use read::{read, read_derived};
pub use report::{Report, VariantFacts, check_derived, check_variants};
pub use resolve::{Scope, resolve, resolve_derived};
pub use shield::{ShieldGuard, shield_guards};
pub use variant::{Id, Listed, Unpaired, Variant};

/// `text`, a stick diagram, read and resolved in the variant of
/// `parameters` on `pdk`, of the block whose schematic and PDK `facts`
/// hold: the whole file where `scope` is `None`, as [`read`] and
/// [`resolve`] do; else a derived source of the scope `scope`, as
/// [`read_derived`] and [`resolve_derived`] do. Or every diagnostic of why
/// it fails there, at its place in `text`.
pub fn read_resolved(
    text: &str,
    schema: &Schema,
    parameters: &DynamicMessage,
    pdk: Pdk,
    facts: &Facts,
    scope: Option<Scope>,
) -> Result<Variant, Vec<Diagnostic>> {
    let document = match scope {
        None => read(text, schema)?,
        Some(_) => read_derived(text, schema)?,
    };
    let values = evaluate(&document, parameters, pdk.clone())?;
    let switches = switches(&document, parameters, pdk);
    match scope {
        None => resolve(&document, &switches, &values, facts),
        Some(scope) => resolve_derived(&document, &switches, &values, facts, scope),
    }
}

/// The canonical text of `text`, read for its shape alone: its words,
/// keywords, positions, literals and labels, with no name resolved and no
/// formula typed. For a text that [`read`] reads, it is `print(read(text))`.
/// Or the diagnostics of why its shape doesn't read.
pub fn format(text: &str) -> Result<String, Vec<Diagnostic>> {
    read::read_shape(text).map(|document| print(&document))
}
