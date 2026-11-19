//! A drawing in a file: an ASCII schematic (docs/schematic_syntax.md) that a
//! file of Python's syntax holds as one string, as a bench's fixture holds
//! its own (docs/bench_format.md, "Fixtures"; decisions/specs.md, "A bench
//! file is `<block>.bench` and a spec file `<spec>.spec`, ..."), and a
//! drawn schematic's file is to (proposals/schematic_format.md, "The
//! drawing"). Benches' and specs' format (ledare/spec/format) uses it; it
//! depends on neither that format nor Stick's, only on Ruff's syntax tree,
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
//!
//! Each refusal names a drawing and nothing that its format pairs it with,
//! so each format gives it as it is, at its place. A file of several
//! drawings, a schematic's sheets, each with its own place, maps a line of
//! the text that they make together to the sheet that holds it and calls
//! that sheet's [`Drawing::at`].

#![deny(missing_docs)]

mod place;
mod print;
mod read;

#[cfg(test)]
mod tests;

pub use place::{At, Drawing, MOST_CELLS, Refusal, lines};
pub use print::{UNQUOTABLE, holds, print, quotable};
pub use read::{Written, read};
