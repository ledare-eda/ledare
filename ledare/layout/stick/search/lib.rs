// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stick's search for a better track order, which the designer runs, never
//! a build (proposals/done/stick_blocks.md, step 6b): it frees a channel's tracks,
//! or all, of their written order (the expansion's `--free`), has the
//! lowering choose their order, writes what it chose back as track edits of
//! the text, which the front end makes and checks (`stick_frontend::edit`),
//! and lowers each proposal strictly, as a build would, to confirm it.
//!
//! - [`channels`] gives a diagram's channels, what the search frees at
//!   once, and their lists, what an edit keeps a track in.
//! - [`writeback`] makes a freed lowering's heights the edits of a
//!   proposal.
//! - [`outcome`] reads a draw report's outcome, whose area counts only
//!   where the draw passed.
//!
//! The lowerings are the draw program's (framework_tests'
//! `stick_draw_report`, as blocks are no crate's here), one subprocess
//! each, whose reports (draw_report.proto) this crate reads; `stick_search`
//! runs them.

#![deny(missing_docs)]

pub mod channels;
pub mod choose;
pub mod diff;
pub mod outcome;
pub mod singles;
pub mod writeback;

#[cfg(test)]
mod tests;

pub use draw_report_rust_proto::ledare::stick::search as report;
pub use search_report_rust_proto::ledare::stick::search as search_report;
