// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The file format that benches, specs and looks share
//! (proposals/done/measurements.md, "Expressions"; proposals/done/looks.md, step
//! 3; decisions/specs.md, "The format of benches and specs";
//! docs/bench_format.md): its model, the protos of format.proto; its reader
//! of a file into the model, through Ruff's parser; and its type checker.
//!
//! This crate is `spec_format`. It runs nothing: the runner
//! (ledare/spec/runner), which plans a bench's simulations and evaluates a
//! spec's expectations, reads its model, converts its expressions as the
//! checker does (`tree`, `names`) and types a type's parameters' fields as
//! it does (`field_type`).
//!
//! - [`read_bench`] and [`read_spec`] read a file of the format's surface, a
//!   Starlark-like subset of Python's syntax, into its model, each refusal a
//!   [`Diagnostic`] at its place: a word that the format lacks, an argument
//!   of the wrong shape, a name given twice, an expression that doesn't
//!   convert. They know no block.
//! - [`Schema::new`] takes what the checker reads: the descriptors of the
//!   block's parameters and requirements and of the condition, each
//!   measurement type's description ([`MeasurementType`]), its name, its
//!   messages' full names and descriptors and its roles, and the ports of
//!   the block under test.
//! - [`check`] checks a bench and a spec that reads it against a schema:
//!   every expression's dimensions, every role bound to a net or an element
//!   of its kind that the fixture's drawing has, every name that the spec
//!   reads one that exists, and every expectation's value and limit of one
//!   dimension (check.rs).
//! - [`Formulas`] are a file's formulas, each converted or expanded once,
//!   which the checker types and the runner evaluates at each condition,
//!   each once, when first read ([`Values`]): one environment of what a
//!   formula means, wherever its file reads it (formulas.rs).
//! - [`print_bench`] and [`print_spec`] are the printer: a model's one
//!   canonical text (print.rs). `print(read(t))` is `t` for every canonical
//!   text `t`, and `read(print(m))` is `m` but for its places and its
//!   expressions' texts, which print as their trees. [`format`] reads a
//!   file's shape alone, as the reader does, prints it, and reads what it
//!   printed back before giving it, which `spec_fmt` runs in `//:format`.
//! - [`read_look`], [`print_look`] and [`check_look`] are a look's, the
//!   format's third kind of file, in modules of their own beside the
//!   bench's and the spec's (look_read.rs, look_print.rs, look_check.rs):
//!   which simulations a look reads, from a test, an activity or a pool of
//!   its own, and which columns of their waveforms.

pub mod axes;
mod bands;
mod check;
pub mod columns;
mod diagnostic;
mod elements;
pub mod estimates;
mod expression;
pub mod formulas;
mod geometry;
mod names;
mod print;
mod prose;
pub mod ratios;
mod read;
pub mod references;
mod roles;
mod schema;
mod structure;
mod transient;
mod walk;

#[cfg(test)]
mod formulas_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod look_tests;
#[cfg(test)]
mod print_tests;
#[cfg(test)]
mod prose_tests;
#[cfg(test)]
mod reductions_tests;
#[cfg(test)]
mod tests;

/// The model: the messages of format.proto, package `ledare.format`.
pub use format_rust_proto::ledare::format as model;

pub use bands::{Band, band, band_mut};
pub use check::{
    COUPLING, FRAMEWORK, Inside, LAYOUT_SIZE, LookChecked, Owned, PDK_MESSAGE, Sources,
    TypedDerived, TypedLimits, altered, check, check_bench, check_derived, check_look, check_typed,
    expectation_expressions, expectation_reads_layout_size, reachable_expressions,
    reads_layout_size, run_only_marks, test_reads_layout_size, vector_unit,
};
pub use diagnostic::{At, Diagnostic, File, listed};
pub use elements::{
    GAIN, SWITCH_VALUES, SwitchValue, TRANSCONDUCTANCE, element_values, switch_values,
};
pub use expression::{
    CONDITION, CURRENT, Converted, LAYOUT, PARAMETERS, PDK, PROCESS, Population, REQUIREMENTS,
    Read, SCHEMATIC, STATISTICS, Statistic, VOLTAGE, Vector, WORDS, axis_of, index_of, index_part,
    key_of, key_part, look_tree, names, shown, slice_of, sliced, tree, vector_of, written_quantity,
};
pub use formulas::{Expanded, Factor, Formulas, MOST_AXES, Values, placed};
pub use geometry::{
    Axis, circuit_port_kind, connectivity_input, driver_symbol, fixture_places, fixture_scene,
    format_element_value, infer_dut_ports, resolve_geometry_fixture, shift_bench,
    strip_fixture_geometry,
};
pub use names::keyed_read;
pub use print::{WIDTH, canonical_expression, format, print_bench, print_look, print_spec, quote};
pub use read::{MOST_LENGTH, MOST_NESTING, MOST_OPERATORS, read_bench, read_look, read_spec};
pub use roles::{
    Binds, CONTROLLED_TERMINALS, ElementKind, ROLES, Role, SWITCH_TERMINALS, chained_input,
    driver_child, driver_ports, port_words, role,
};
pub use schema::{
    Across, ELEMENT_NAME, FieldType, Integer, LENGTH, MeasurementType, NANOMETRES, PortKinds,
    Reading, Schema, TypeRole, check_result_no_extension_ranges, field_type, is_nanometres,
    named_elements, read_path,
};
pub use transient::{
    PIECEWISE_LINEAR, PULSE, PULSE_TIMES, TRANSIENTS, piecewise_linear_points, pulse_levels,
    pulse_times, source_values,
};

pub use buffa_descriptor::generated::descriptor::FileDescriptorSet;
