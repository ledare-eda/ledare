// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a parent's report makes of each rule of a group in the cell of a
//! verified direct child, a placement whose cell its block's own test checks
//! (report.rs's `Verified`), and how the report shows a rule that it takes
//! from that child's own measurement or measures along another cell's axes
//! (proposals/hierarchical_matching.md, "Rule ownership and dependencies";
//! decisions/signoff.md, "A placed block's groups are measured in the
//! parent, ...").
//!
//! Every geometric property has one answer for each kind of device, by an
//! exhaustive match on circuit.proto's `MatchGroup.Geometry`, so that a rule
//! can't be added without one: none is inherited by default. The rules
//! intrinsic to the child's drawing and the same wiring, which measures the
//! members' wiring to their own block's ports, are inherited: the parent
//! can't change them inside the block. The rules that the parent's shapes
//! near the block can change are measured again along the axes of the cell
//! that the child's measurement measured them along (`Reuse::Framed`), and a
//! transistor group's rules of its diffusion's runs and contacts, which a
//! parent's diffusion can join from anywhere, where the parent places the
//! cell (`Reuse::Flat`); each is compared with the child's own measurement
//! by its parts.

use circuit_rust_proto::ledare::match_group::Geometry;
use matching_measures::{Devices, Kind};

use crate::MeasuredRule;

#[cfg(test)]
#[path = "reuse_tests.rs"]
mod tests;

/// What a parent's report makes of a rule of a group in a verified direct
/// child's cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reuse {
    /// The child's own measurement as it stands, its verdict included,
    /// whose shortfall is the child's: what the rule measures is inside
    /// the child, which the parent can't change.
    Inherited,
    /// Measured again with every shape of the parent's, along the axes of
    /// the group's frame, the cell whose axes the child's own measurement
    /// measured it along, as the child measured it; a shortfall the child's
    /// only where the child's own measurement falls as far short
    /// (report.rs's `adds`). A passive group's end dummies are held to its
    /// frame's units and the units that meet the frame's box.
    Framed,
    /// Measured again where the parent places the cell, in the parent's
    /// own frame, with every shape of the parent's, compared with the
    /// child's own measurement as `Framed`'s is.
    Flat,
}

/// What a parent's report makes of the rule of `property` of a group of
/// `devices` in a verified direct child's cell.
pub fn of(property: Geometry, devices: Devices) -> Reuse {
    let mosfets = devices == Devices::Mosfets;
    match property {
        // The child's drawing alone decides them, along its frame's axes.
        Geometry::UNIT_DEVICES
        | Geometry::GATE_DIRECTION
        | Geometry::PROXIMITY
        | Geometry::CURRENT_DIRECTION
        | Geometry::INTERDIGITATION
        | Geometry::NON_MINIMUM_SIZE
        | Geometry::COMMON_CENTROID
        | Geometry::EQUAL_SECOND_MOMENTS => Reuse::Inherited,
        // To the block's own pins, which the parent can't change inside it.
        Geometry::EQUAL_WIRING => Reuse::Inherited,
        // The parent's metal over the block, its wells near it, its
        // devices in its array.
        Geometry::EQUAL_METAL_COVERAGE
        | Geometry::NO_MIM_ABOVE
        | Geometry::NO_UNRELATED_CONDUCTORS
        | Geometry::EQUAL_WELL_EDGES
        | Geometry::SAME_WELL
        | Geometry::COMPACT_PLACEMENT => Reuse::Framed,
        // A finger's run of diffusion and its contacts, which a parent's
        // diffusion joined to the block's anywhere changes; a passive's
        // neighbours, which no unit outside its frame's box can be.
        Geometry::END_DUMMIES if mosfets => Reuse::Flat,
        Geometry::END_DUMMIES => Reuse::Framed,
        // Of passives, rules that don't apply to them, which nothing
        // changes.
        Geometry::EQUAL_DIFFUSION_LENGTHS | Geometry::SAME_CONTACT_POSITIONS if mosfets => {
            Reuse::Flat
        }
        Geometry::EQUAL_DIFFUSION_LENGTHS | Geometry::SAME_CONTACT_POSITIONS => Reuse::Inherited,
        // No rule: measured as an own group's would be, to its error.
        Geometry::GEOMETRY_UNSPECIFIED => Reuse::Flat,
    }
}

/// The geometric property whose rule is `word`, None of a word that names
/// none.
fn property(word: &str) -> Option<Geometry> {
    (match_properties::GEOMETRY.iter())
        .find(|named| named.word == word)
        .map(|named| named.property)
}

/// What a parent's report makes of the rule `word` of a group of
/// `devices`: measured again where the parent places it, of a word that
/// names no rule.
pub fn of_rule(word: &str, devices: Devices) -> Reuse {
    property(word).map_or(Reuse::Flat, |p| of(p, devices))
}

/// Whether the detail of the rule of `property` names nets or drawings of
/// the cell measured beside the group's members, which a rule inherited
/// from a child's measurement names as that child's cell names them: no
/// unrelated conductors' nets, compactness's other devices and the same
/// wiring's nets and pins. Other details name the members alone, by their
/// group's own names, which every level shares.
fn names_others(property: Geometry) -> bool {
    match property {
        Geometry::NO_UNRELATED_CONDUCTORS
        | Geometry::COMPACT_PLACEMENT
        | Geometry::EQUAL_WIRING => true,
        Geometry::UNIT_DEVICES
        | Geometry::GATE_DIRECTION
        | Geometry::PROXIMITY
        | Geometry::CURRENT_DIRECTION
        | Geometry::INTERDIGITATION
        | Geometry::END_DUMMIES
        | Geometry::EQUAL_DIFFUSION_LENGTHS
        | Geometry::EQUAL_METAL_COVERAGE
        | Geometry::COMMON_CENTROID
        | Geometry::EQUAL_SECOND_MOMENTS
        | Geometry::EQUAL_WELL_EDGES
        | Geometry::NO_MIM_ABOVE
        | Geometry::NON_MINIMUM_SIZE
        | Geometry::SAME_WELL
        | Geometry::SAME_CONTACT_POSITIONS
        | Geometry::GEOMETRY_UNSPECIFIED => false,
    }
}

/// Whether the detail of the rule of `property` of a group of `devices`
/// names its frame's axes: x or y, or the sides that they make, left and
/// below, which a cell turned a quarter has along the other axis of the
/// cell measured. A gate's direction, a source's side and the centroids'
/// and second moments' axes; a plate's sizes, its extent along x by its
/// extent along y, and a capacitor array's rows, along x. A finger's or a
/// strip's sizes and rows are along its own gate or current.
fn names_axes(property: Geometry, devices: Devices) -> bool {
    let plates = devices == Devices::Passives(Kind::Capacitor);
    match property {
        Geometry::GATE_DIRECTION
        | Geometry::CURRENT_DIRECTION
        | Geometry::INTERDIGITATION
        | Geometry::COMMON_CENTROID
        | Geometry::EQUAL_SECOND_MOMENTS => true,
        Geometry::UNIT_DEVICES | Geometry::NON_MINIMUM_SIZE | Geometry::COMPACT_PLACEMENT => plates,
        Geometry::PROXIMITY
        | Geometry::END_DUMMIES
        | Geometry::EQUAL_DIFFUSION_LENGTHS
        | Geometry::EQUAL_METAL_COVERAGE
        | Geometry::EQUAL_WELL_EDGES
        | Geometry::NO_UNRELATED_CONDUCTORS
        | Geometry::NO_MIM_ABOVE
        | Geometry::SAME_WELL
        | Geometry::SAME_CONTACT_POSITIONS
        | Geometry::EQUAL_WIRING
        | Geometry::GEOMETRY_UNSPECIFIED => false,
    }
}

/// The cell whose axes `found`'s detail is to be labelled by, of a group of
/// `devices` measured along the axes of `frame`, the path of a cell placed
/// in the cell measured, turned a quarter from it where `turned`: `frame`
/// where its detail names the axes, "" where they are the cell measured's.
pub fn axes_of(found: &MeasuredRule, devices: Devices, frame: &str, turned: bool) -> String {
    let named = property(&found.rule).is_some_and(|p| names_axes(p, devices));
    if turned && named && !frame.is_empty() {
        frame.to_string()
    } else {
        String::new()
    }
}

/// `found`'s detail as the report shows it (`MatchingRule.detail`): its
/// text, and, where it was measured in a placed cell (its namespace) and
/// names that cell's nets or drawings, "(names of <namespace>)" after it,
/// so that "s" in "each member's wiring on s to its pin" reads as the
/// placed cell's net; and, where its words name the axes of a cell turned
/// a quarter in the cell measured, `axes` (`axes_of`), "(axes of <axes>)"
/// after that, so that "every gate along y" reads as along the placed
/// cell's y, which is the cell measured's x. The labels are the report's
/// alone, made once where the report is written: the evidence keeps the
/// text, its namespace and its group's frame apart, so that a parent of
/// the parent prefixes them and labels the text once, "(names of X1/X2)".
pub fn shown(found: &MeasuredRule, axes: &str) -> String {
    let mut shown = found.detail.clone();
    if !found.namespace.is_empty() && property(&found.rule).is_some_and(names_others) {
        shown.push_str(&format!(" (names of {})", found.namespace));
    }
    if !axes.is_empty() {
        shown.push_str(&format!(" (axes of {axes})"));
    }
    shown
}
