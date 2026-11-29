// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stick's expansion: what a stick diagram, checked in a variant by the front
//! end (the crate `stick_frontend`, its
//! [`Variant`](stick_frontend::Variant)), compiles into
//! (proposals/done/stick_blocks.md, "Scope"). The front end reads, evaluates and
//! checks a diagram; the expansion depends on it, never the reverse
//! (decisions/routing.md, "Stick's expansion depends on its front
//! end, never the reverse, ...").
//!
//! - [`declarations`] writes the rows' declarations of a variant, the message
//!   `ledare.rows.Declarations` (rows/declarations.proto), which the rows'
//!   placement reads, as Python's `place_rows` and `place_frames` write
//!   theirs (stick_blocks.md, step 1).
//! - [`expand`] makes, on the rows as placed, the routing IR's graph
//!   (routing/graph.proto) with each name's provenance, the message
//!   `ledare.stick.Expanded` (expansion.proto): its wires, columns, rails,
//!   straps and pins, the orders that the text binds and states, and its
//!   symmetry statements' correspondences and the gaps that they hold
//!   equal, its other statements' spacings, widths and same metals, and
//!   the layout's statements that its caller states, with the cell's
//!   abutting edges, its pins' places and the layers that it leaves open
//!   (stick_blocks.md, step 2), reading
//!   the placed rows through [`contacts`] and where the lines and columns
//!   stand through [`lines`].
//! - [`statements`] gives a diagram's statements as the layout's, those
//!   that the rows draw by among them, which are stated before the rows
//!   are placed ([`statements::rows_statements`]).
//!
//! An `Expanded` as text, which the tests' golden files hold, is the crate
//! `expanded_text`'s, beside this one, which reads the message alone.

#![deny(missing_docs)]

pub mod contacts;
pub mod declarations;
pub mod expand;
mod gaps;
pub mod lines;
pub mod statements;

pub use declarations::declarations;
pub use expand::{Free, expand, expand_freeing};
