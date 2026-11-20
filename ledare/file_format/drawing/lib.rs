//! A drawing in a file: an ASCII schematic (docs/schematic_syntax.md) that a
//! file of Python's syntax holds as one string, as a bench's fixture holds
//! its own (docs/bench_format.md, "Fixtures"; decisions/specs.md, "A bench
//! file is `<block>.bench` and a spec file `<spec>.spec`, ..."), and as a
//! drawn schematic's file holds its own, or its sheets
//! (proposals/done/schematic_format.md, "The drawing"). Benches' and specs'
//! format (ledare/spec/format) and a drawn schematic's
//! (ledare/schematic/format) use it; it depends on neither, nor on Stick's,
//! only on Ruff's syntax tree,
//! which it reads a string of, and on the drawing's parser
//! (ledare/schematic/parser), whose lines and columns it places.
//!
//! What a drawing is in a file, and nothing that its format pairs it with
//! (a fixture's elements, a schematic's parts), each of which its own
//! format reads, checks and words:
//!
//! - [`read`]: the string, from Ruff's tree, whose text is its value as
//!   written, raw, `r"""..."""`, or not raw where it holds no `\`, so that
//!   the parser's lines and columns are the file's.
//! - [`Drawing`]: a drawing's text and where it stands in its file, which
//!   [`Drawing::parse`] parses, its lines ending at `\n`, `\r\n` and a `\r`
//!   alone ([`lines`]), refused past [`MOST_CELLS`] before its parser runs;
//!   and [`Drawing::at`], the parser's line and column as a place in the
//!   file ([`At`]), where a format's check of its elements stands.
//! - [`print`]: a drawing as the printer writes it, raw and triple-quoted;
//!   [`quotable`], whether a file can write it so, which a model, as a GUI's,
//!   is held to, refused with [`UNQUOTABLE`].
//! - [`Sheets`]: several drawings of one file that make one together, a
//!   drawn schematic's sheets, each with its own place: their texts joined,
//!   each on lines of its own with an empty line between two, parsed as one,
//!   and each of the parser's places mapped to the drawing that holds it,
//!   where that drawing's [`Drawing::at`] places it.
//!
//! Each refusal names a drawing and nothing that its format pairs it with,
//! so each format gives it as it is, at its place.

#![deny(missing_docs)]

mod place;
mod print;
mod read;

#[cfg(test)]
mod tests;

pub use place::{At, Drawing, MOST_CELLS, Refusal, Sheets, lines};
pub use print::{UNQUOTABLE, holds, print, quotable};
pub use read::{Written, read};
