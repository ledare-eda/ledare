// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off table (docs/proposals/done/signoff_table_in_rust.md): the crate
//! that composes each process's lines of a block's sign-off table as
//! `ProcessTable` messages (signoff_table.proto), which its binary renders
//! as markdown, and a view reads. It is a port of ledare/signoff/table.py,
//! whose markdown it rendered byte for byte on every table when the Python
//! was deleted (the port's MR 14), so that its words and refusals are
//! described here by the Python's that they keep. Each table's consistency
//! test holds its binary's markdown and data to what the crate composes,
//! and the data's words to its structure (`gate::consistent`).
//!
//! The port's first MR, its inputs, as table.py took them:
//!
//! - `arguments`: the command line and its files of arguments, which
//!   `_signoff_table_arguments` in ledare/ledare.bzl writes, the Rust
//!   table's own file (since MR 14 the only one,
//!   `name_signoff_table_arguments`), which is
//!   table.py's with the spec's shards compiled to binary, the estimates of
//!   a check's figures and their readers, and each process's answers and
//!   descriptor (`parse`, `read_command`);
//! - `inputs`: what each process reads, in table.py's order: what the block
//!   lists, the PDK's descriptor and its answers of the table's set, every
//!   check's report, the circuit and KLayout's rules, of the crate
//!   `klayout_report` (signoff/drc), then what the block takes of Ledare's
//!   estimates (`read_process`);
//! - `spec_listing`: what the block's spec checks leave out, and its listed
//!   expectations after layout, as spec/reading.py reads them, which the
//!   spec's lines read where table.py reads them (`unsimulated`,
//!   `expectations_of`).
//!
//! Its second MR, the table's frame and its gate, on the third's words:
//!
//! - `lines`: the table's lines on a process, in table.py's order, each a
//!   `Slot`, a family's line, Layout, LVS, Spec without a spec and a
//!   hazard that the descriptor doesn't answer made with `words`'
//!   constructors, taken as table.py's `lines` takes a family's line
//!   (`Slot::line`, `slots`);
//! - `table`: each process read and composed in table.py's order, the
//!   table's data, each part's counts `heading`'s, and the table written
//!   (`compose`, `write`);
//! - `render`: the markdown of the data alone (`render`);
//! - `gate`: the data's words held to its structure (`consistent`), which
//!   each family's MR extends with what its structure holds.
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
//! Its fourth MR, the first of the families' lines:
//!
//! - `drc`: DRC's line and the lines of the hazards that a deck answers,
//!   by the DRC test's verdict;
//! - `deck_guidelines`: the DRC package's guideline deck's outputs, and the
//!   matched cuts' intent scope;
//! - `relaxed`: G13's lines, the rows' and the gaps held equal.
//!
//! Its fifth MR, the lines of the hazards that the sign-off checks' action
//! answers, and of those that the PDK answers unchecked (`signoff`).
//!
//! Its sixth MR, the matching test's lines, the Matching line and its
//! guidance's, on the matching report as the block takes Ledare's
//! estimates and lists its rules (`matching`).
//!
//! Its seventh MR, the symmetry test's lines, the Symmetry line and the
//! Drops line, on the symmetry report by what the block lists under
//! `symmetry` and `drops` (`symmetry`).
//!
//! Its eighth MR, the spec's line, before and after layout (`spec`).
//!
//! Its ninth MR, the guidelines that only a limit of the spec holds
//! (`spec_held`).
//!
//! Its tenth MR, a voltage row's words and structure, of the report that
//! the split into rows gives it (`voltages`'s `voltages_line`), which MR
//! 11's split puts in the dispatcher's slots.
//!
//! Its eleventh MR, the voltage check's rows, the report held, judged and
//! split into them, and the rows that apply of the circuit where the check
//! couldn't measure (`voltages`'s `voltages_lines`, `voltage_inventory`),
//! each a slot of the dispatcher's.
//!
//! Its twelfth MR, the lines of four checks of the electromigration check's
//! pool: `resistor_currents` (and its guideline's), `high_voltage_wells`,
//! `hot_carriers` and `diode_bias`, and what they share (`pool_shared`).
//!
//! Its thirteenth MR, the lines of the electromigration check and of the
//! poly checks, each a check of the electromigration check's pool
//! (`electromigration`, `poly`).
//!
//! What the families share beyond the words, since MR 14: the places of
//! DRC's, G13's and the guideline deck's items (`places`); whether a
//! figure holds an item and the distinct figures (`worst`); the bounds
//! alike (`accepts`); and an estimate read back from what checked a line
//! (`estimates`).
//!
//! A judge's crate, tagged `judges`: no check's action may link it
//! (decisions/verification.md, "No action's program contains a test's
//! judging code"); its one action is the manual sign-off view data action
//! (`name_<pdk>_signoff_data`, `//ledare/signoff/table:signoff_data`),
//! under the narrow exemption for manual views. Where its
//! words or its refusals depart from table.py's, the departure is a refusal,
//! never another answer: what the Python read, it reads the same.

pub mod accepts;
pub mod arguments;
pub mod deck_guidelines;
pub mod diode_bias;
pub mod drc;
pub mod electromigration;
pub mod estimates;
pub mod fill;
pub mod gate;
pub mod heading;
pub mod high_voltage_wells;
pub mod hot_carriers;
pub mod inputs;
pub mod lines;
pub mod matching;
mod places;
pub mod poly;
pub mod pool_shared;
pub mod python_round;
pub mod relaxed;
pub mod render;
pub mod resistor_currents;
pub mod signoff;
pub mod spec;
pub mod spec_held;
pub mod spec_listing;
pub mod symmetry;
pub mod table;
pub mod voltages;
pub mod words;
pub mod worst;
