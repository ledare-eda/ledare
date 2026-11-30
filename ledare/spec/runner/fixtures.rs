// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's fixtures built from its bench and spec as data
//! (decisions/specs.md, "The runner"): what the runner plans its calls on,
//! and what the checks that read a spec's DC states and activities read of
//! a spec of data, through Python (`ledare.spec._hooks`), each a testbench
//! built as the runner builds a measure's. It is a crate of its own beside
//! the runner's, `spec_runner`, which re-exports its modules, so that what
//! the checks link of the runner is this alone: an edit of the runner's
//! pool or its report changes no check's program.
//!
//! This crate is `spec_fixtures`:
//!
//! - [`load`] reads a check's bench and spec and checks them;
//! - [`conditions`] resolves a test's conditions as ledare/spec/conditions.py
//!   does, and expands a population around an instance;
//! - [`scope`] gives the names that a bench's expressions read their values:
//!   the block's parameters and requirements, the condition, a fixture's own
//!   parameters;
//! - [`testbench`] builds a fixture's testbench from its drawing and its
//!   elements' values, as `Netlist.build` builds one, named by its content;
//! - [`hooks`] builds a spec's DC states' and activities' testbenches.

pub mod conditions;
pub mod hooks;
pub mod load;
pub mod scope;
pub mod testbench;

/// The deck compiler's input messages (fixtures, conditions and plans).
pub use compile_rust_proto::ledare::sim as compile;

/// The messages of the protocol that a type's program speaks.
pub use protocol_rust_proto::ledare::measurements as protocol;

/// What a Python program of the framework's writes of a spec check's block.
pub use dut_rust_proto::ledare::dut::{BlockUnderTest, Coupling};
