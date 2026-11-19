//! What the front ends of Ledare's file formats share: Stick's front end, in
//! ledare/layout/stick/frontend/, and a procedural schematic's host
//! (proposals/done/procedural_schematics.md, "What the front ends share (2a)").
//!
//! It depends on neither front end, nor on a parser of theirs, so that each
//! takes from it only how a block's parameters read and how an error shows.
//!
//! - [`fields`] lists a message's fields as its descriptor declares them, with
//!   two answers taken from the raw `FileDescriptorProto` where buffa answers
//!   otherwise: whether a field is required, and its `[default = ...]`.
//! - [`length_nm`] reads a `ledare.Length` in nm, or says why it can't, a
//!   [`LengthError`] that each caller words.
//! - [`render`] shows a message at its place in a text: `path:line:column:`,
//!   the message, and the line with carets under the place.

#![deny(missing_docs)]

mod fields;
mod length;
mod render;

pub use fields::{Field, fields};
pub use length::{LengthError, length_nm};
pub use render::render;
