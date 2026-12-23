// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The runner of benches and specs as data (proposals/done/measurements.md, "The
//! runner, in Rust from the start"; decisions/specs.md, "The runner"): it
//! reads a block's bench file and spec file through the format
//! (`spec_format`), checks them against the block's messages and its
//! measurement types' descriptions, and plans the spec's tests: at each
//! condition that a test names, each measure's instance, alone or as a
//! population of Monte Carlo samples or gradients' cases, its fixture built
//! into a testbench and its parameters evaluated, as a call on its type's
//! program (ledare/spec/measurements/protocol.proto). Each type's program
//! answers its calls in an action of its own (ledare/spec/simulation.bzl),
//! and the runner's pool simulates what they plan as a Python pool does,
//! round by round, and calls them again to extract each call's result, from
//! which it evaluates the spec's expectations and writes the check's report.
//!
//! This crate is `spec_runner`, on the crate `spec_fixtures`, whose modules
//! it re-exports:
//!
//! - [`load`] reads a check's bench and spec and checks them;
//! - [`conditions`] resolves a test's conditions as ledare/spec/conditions.py
//!   does, and expands a population around an instance;
//! - [`scope`] gives the names that a bench's expressions read their values:
//!   the block's parameters and requirements, the condition, a fixture's own
//!   parameters;
//! - [`testbench`] builds a fixture's testbench from its drawing and its
//!   elements' values, as `Netlist.build` builds one, named by its content;
//! - [`hooks`] builds a spec's DC states' and activities' testbenches;
//! - [`plan`] makes every type's calls of a spec check's first round;
//! - [`rounds`] gathers a round's plan and requests from its calls'
//!   responses, as a Python pool's planning writes them, and makes a
//!   search's advances and each call's extraction;
//! - [`results`] reads a pool's results by their requests' digests;
//! - [`readback`] holds what ngspice read back of each finger's stress to
//!   Ledare's estimate before any result reaches a type;
//! - [`figures`] reads each call's extraction by its id;
//! - [`encode`] writes bounded protobuf messages, failing with the whole
//!   encoded size rather than panicking past 2 GiB;
//! - [`groups`] groups a test's resolved conditions by a reduction over
//!   them, and holds their rules where the plan is made;
//! - [`evaluation`] evaluates a spec's tests at their conditions through the
//!   expectation core, each expectation recorded as its measurement;
//! - [`report`] writes a spec check's report.
//!
//! What it reads of the block that only Python builds, the block under test
//! and its messages, a Python program of the framework's writes
//! (ledare/spec/dut).

pub mod encode;
pub mod evaluation;
pub mod figures;
pub mod groups;
pub mod limit_units;
pub mod matching;
pub mod plan;
pub mod readback;
pub mod report;
pub mod rounds;

/// The fixture/probe lookup and raw-plot decoder (`spec_decode`), under the
/// runner's paths.
pub use spec_decode::{lookup, results, stages};

/// What a check's fixtures are built of, and how (the crate
/// `spec_fixtures`), under the runner's paths.
pub use spec_fixtures::{conditions, hooks, load, scope, testbench};

#[cfg(test)]
mod arithmetic_tests;
#[cfg(test)]
mod formulas_tests;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
mod readback_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod rounds_tests;
#[cfg(test)]
mod tests;

/// The deck compiler's input messages and the protocol that a type's program
/// speaks.
pub use spec_fixtures::{compile, protocol};

/// What a Python program of the framework's writes of a spec check's block.
pub use spec_fixtures::{BlockUnderTest, Coupling};
