// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit physical interface authoring, single-use declaration tracking,
//! placed child site handles, unions, and line operations for procedural
//! layout scripts.
//!
//! Populates the exact same `Expanded.authored_interface` and
//! `Expanded.bound_lines` protobuf messages as Stick expansion so downstream
//! lowering, region assembly, landmark evaluation, `line_at` checking, and
//! `PhysicalInterface` emission share one pipeline.
//!
//! A script's words record what it declares, and once it has run the
//! declarations are checked and resolved:
//!
//! - The words, by subject: access_words.rs, port_words.rs, line_words.rs and
//!   guarantee_words.rs, giving the values of declared.rs; and placed.rs, what
//!   a script reads of the rows once `place_rows` has placed them.
//! - [`finalize`] (finalize.rs), which holds each declaration to its single use
//!   and writes the interface: its ports (ports.rs), with their access
//!   expressions (access.rs) and forwards (forwards.rs), its lines (lines.rs)
//!   and its guarantees (guarantees.rs).

use std::collections::BTreeMap;

use expansion_rust_proto::ledare::stick::AuthoredInterface;
use lowering_rust_proto::ledare::lowering::BoundLine;
use procedural_host::Place;
use starlark::environment::GlobalsBuilder;

use crate::host::Inputs;

mod access;
mod access_words;
mod declared;
mod finalize;
mod forwards;
mod guarantee_words;
mod guarantees;
mod line_words;
mod lines;
mod placed;
mod port_words;
mod ports;
#[cfg(test)]
mod private_subcell_tests;
#[cfg(test)]
mod site_symmetry_tests;
#[cfg(test)]
mod testing;

pub(crate) use declared::{
    InterfaceValue, LineValue, RecordedInterface, ScriptLandmarkTarget, ScriptLine,
    ScriptMidlineSource, TrackedDecl,
};
pub(crate) use finalize::finalize;
pub(crate) use placed::{
    PlacedRowsValue, PlacedSiteValue, SiteRefValue, intervening_subcell_for_instance,
    subcell_landmarks_hint, subcell_site_keys_hint,
};

/// The words of physical interfaces, access expressions, site references and
/// lines, each registered in the file of its subject.
pub(crate) fn interface_words(builder: &mut GlobalsBuilder) {
    access_words::access_words(builder);
    port_words::port_words(builder);
    line_words::line_words(builder);
    guarantee_words::guarantee_words(builder);
}

/// What a run's declarations are resolved against, the same for each of them.
#[derive(Clone, Copy)]
struct Scope<'a> {
    inputs: &'a Inputs,
    /// The members of each drawn segment's straight run, by the segment's name.
    run_members: &'a BTreeMap<String, Vec<String>>,
    /// The returned interface's landmarks, by name.
    landmarks: &'a [(String, ScriptLine, Place)],
}

/// What a run's declarations are written into as they are resolved, and the
/// recorder takes at the end.
#[derive(Default)]
struct Written {
    authored: AuthoredInterface,
    bound_lines: Vec<BoundLine>,
}

fn bound_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn line_number(inputs: &Inputs, place: &Place) -> u32 {
    procedural_host::line_and_column(inputs.text(), place.call.start).0
}
