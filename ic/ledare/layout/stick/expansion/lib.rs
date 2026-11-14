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

#![deny(missing_docs)]

pub mod declarations;

pub use declarations::declarations;
