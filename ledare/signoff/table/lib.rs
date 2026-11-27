//! The sign-off table in Rust (docs/proposals/signoff_table_in_rust.md):
//! the crate that will compose each process's lines of a block's sign-off
//! table as `ProcessTable` messages (signoff_table.proto), which its binary
//! renders as ledare/signoff/table.py's markdown, byte for byte, and a view
//! reads. table.py stays the table until the port's last MR; each MR adds
//! what it ports here, held to table.py's lines by a parity test of every
//! table.
//!
//! This is the port's first MR, its inputs, as table.py takes them:
//!
//! - `arguments`: the command line and its files of arguments, which
//!   `_signoff_table_arguments` in ledare/ledare.bzl writes, the Rust
//!   table's own file (`name_signoff_table_rust_arguments`), which is
//!   table.py's with the spec's shards compiled to binary, the estimates of
//!   a check's figures and their readers, and each process's answers and
//!   descriptor (`parse`, `read_command`);
//! - `inputs`: what each process reads, in table.py's order: what the block
//!   lists, the PDK's descriptor and its answers of the table's set, every
//!   check's report, the circuit and KLayout's rules, then what the block
//!   takes of Ledare's estimates (`read_process`);
//! - `klayout`: the rules that a KLayout deck checked, of its report
//!   (`categories`), as signoff/drc/klayout_report.py reads them;
//! - `spec_listing`: what the block's spec checks leave out, and its listed
//!   expectations after layout, as spec/reading.py reads them, which the
//!   spec's lines read where table.py reads them (`unsimulated`,
//!   `expectations_of`).
//!
//! Its third MR adds the words that every family of lines shares, each
//! function giving a sentence's words and the structure that the proto
//! keeps beside them in one value:
//!
//! - `words`: a ratio to two significant figures, the natural order of
//!   items, lists, joined sentences, a failing test's words, the hooks read
//!   and the spec's refusals, a check's title, a unit, a source, a
//!   guideline's purposes, and the lines made of them;
//! - `python_round`: Python's `round` of a float to a place, which `ratio`
//!   rounds by;
//! - `worst`: the worst ratio and the items at it;
//! - `accepts`: what the block lists and accepts, its bounds, that listing
//!   marks it unfinished, an opt-out's line and nothing at risk's;
//! - `estimates`: what a line says of Ledare's estimates;
//! - `heading`: each part's counts and heading.
//!
//! A judge's crate, tagged `judges`: no action's program may link it
//! (decisions/verification.md, "No action's program contains a test's
//! judging code"); the table is a binary, which no action runs. Where its
//! words or its refusals depart from table.py's, the departure is a refusal,
//! never another answer: what the Python read, it reads the same.

pub mod arguments;
pub mod inputs;
pub mod klayout;
pub mod spec_listing;

pub mod accepts;
pub mod estimates;
pub mod heading;
pub mod python_round;
pub mod words;
pub mod worst;
