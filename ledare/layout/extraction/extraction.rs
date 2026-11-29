// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extraction of a layout with its parasitics, in Rust, beside
//! extraction.py, which it replaces step by step
//! (proposals/done/layout_in_rust.md, step 11c): the flattening of the layout's
//! GDS that Magic reads (`flat`), the same bytes as extraction.py's `_flat`
//! wrote; and the extraction itself (`extract`), with the readers of
//! Magic's files (`readers`), the floating fill (`floating`), the nets'
//! names (`named`), each transistor's diffusion (`diffusions`, of
//! `regions`) and the marks (`marks`), the same netlist as extraction.py's
//! `extract_parasitics` writes.

pub mod diffusions;
pub mod extract;
pub mod flat;
pub mod floating;
pub mod marks;
pub mod named;
pub mod readers;
pub mod regions;

#[cfg(test)]
mod flat_tests;

#[cfg(test)]
mod extract_tests;

#[cfg(test)]
mod diffusions_tests;

#[cfg(test)]
mod python_cases_tests;
