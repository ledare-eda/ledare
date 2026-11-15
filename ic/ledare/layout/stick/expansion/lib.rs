//! Stick's expansion: what a stick diagram, checked in a variant by the front
//! end (the crate `stick_frontend`, its
//! [`Variant`](stick_frontend::Variant)), compiles into
//! (proposals/stick_blocks.md, "Scope"). The front end reads, evaluates and
//! checks a diagram; the expansion depends on it, never the reverse
//! (decisions/authored_routing.md, "Stick's expansion depends on its front
//! end, never the reverse, ...").
//!
//! - [`declarations`] writes the rows' declarations of a variant, the message
//!   `ledare.rows.Declarations` (rows/declarations.proto), which the rows'
//!   placement reads, as Python's `place_rows` and `place_frames` write
//!   theirs (stick_blocks.md, step 1).
//! - [`expand`] makes, on the rows as placed, the routing IR's graph
//!   (routing/graph.proto) with each name's provenance, the message
//!   `ledare.stick.Expanded` (expansion.proto): its wires, columns, rails,
//!   straps and pins, and the orders that the text binds and states, so
//!   far (stick_blocks.md, steps 2a, 2b and 2d), reading the placed rows
//!   through [`contacts`] and where the lines and columns stand through
//!   [`lines`]. What steps 2e and 2f draw it refuses, which a test alone may
//!   have it leave out ([`expand_leaving_out`]).
//! - [`text`] writes an `Expanded` as text, which the tests' golden files
//!   hold.

#![deny(missing_docs)]

pub mod contacts;
pub mod declarations;
pub mod expand;
pub mod lines;
pub mod text;

pub use declarations::declarations;
pub use expand::{NotYet, expand, expand_leaving_out, not_yet_held};
