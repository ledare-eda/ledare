// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The toolbox's extraction of a layout with its parasitics, in Rust, which
//! replaced extraction.py (proposals/done/layout_in_rust.md, step 11c), and
//! which the toolbox's program runs (extract_main.rs): the flattening of the
//! layout's GDS that Magic reads (`flat`), the same bytes as extraction.py's
//! `_flat` wrote; and the extraction itself (`extract`), with the readers of
//! Magic's files (`readers`), the resistors under the least of Ledare's
//! netlists (`small_resistors`), the port-less coupling centre
//! (`coupling_center`), the floating fill (`floating`), the nets'
//! names (`named`) and each transistor's diffusion (`diffusions`, of
//! `regions`), the same netlist as extraction.py's `extract_parasitics`
//! wrote, whose marks are the fields of the extraction's typed result
//! (`extract::Found`; ledare/circuit/extraction_cards.rs writes them); and
//! each extracted passive's size in nanometres on the typed result
//! (`sizes`).

pub mod coupling_center;
pub mod diffusions;
pub mod extract;
pub mod flat;
pub mod floating;
pub mod named;
pub mod pins;
pub mod readers;
pub mod regions;
pub mod sizes;
pub mod small_resistors;

#[cfg(test)]
mod flat_tests;

#[cfg(test)]
mod extract_tests;

#[cfg(test)]
mod diffusions_tests;

#[cfg(test)]
mod python_cases_tests;
