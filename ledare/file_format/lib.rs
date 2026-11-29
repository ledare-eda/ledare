// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the front ends of Ledare's file formats share: Stick's front end, in
//! ledare/layout/stick/frontend/, and a procedural schematic's host
//! (proposals/done/procedural_schematics.md, "What the front ends share (2a)").
//!
//! It depends on neither front end, nor on a parser of theirs, so that each
//! takes from it how a block's parameters read, how an error shows, and how
//! a file comment reads and prints.
//!
//! - [`fields`] lists a message's fields as its descriptor declares them, with
//!   two answers taken from the raw `FileDescriptorProto` where buffa answers
//!   otherwise: whether a field is required, and its `[default = ...]`.
//! - [`length_nm`] reads a `ledare.Length` in nm, or says why it can't, a
//!   [`LengthError`] that each caller words.
//! - [`render`] shows a message at its place in a text: `path:line:column:`,
//!   the message, and the line with carets under the place.
//! - [`is_identifier`] says whether a text is a Unicode identifier (`_` or
//!   `XID_Start`, followed by `XID_Continue`).
//! - [`is_name`] says whether a text is a name as Python reads one, as Ruff's
//!   parser reads a stick diagram's labels, for a front end that names
//!   things by strs (a procedural layout's rows).

#![deny(missing_docs)]

mod comment;
mod fields;
mod length;
mod name;
mod render;

pub use comment::{is_file_comment_line, read_file_comment, with_file_comment};
pub use fields::{Field, fields};
pub use length::{LengthError, length_nm};
pub use name::{is_identifier, is_name};
pub use render::render;
