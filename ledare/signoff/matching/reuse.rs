// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a parent's report makes of each rule of a group in the cell of a
//! verified direct child, a placement whose cell its block's own test checks
//! (report.rs's `Verified`), and how the report shows a rule that it takes
//! from that child's own measurement (proposals/hierarchical_matching.md,
//! "Rule ownership and dependencies"; decisions/signoff.md, "A placed
//! block's groups are measured in the parent, ...").
//!
//! Every geometric property has one answer, by an exhaustive match on
//! circuit.proto's `MatchGroup.Geometry`, so that a rule can't be added
//! without one: none is inherited by default. The same wiring is inherited:
//! it measures the members' wiring to their own block's ports, which the
//! block's own test measures to its pins and the parent can't change
//! inside the block, as the symmetry test compares no placed block's group.
//! Every other rule is measured again where the parent places the cell and
//! compared with the child's own measurement by its parts.

use circuit_rust_proto::ledare::match_group::Geometry;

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
    /// Measured where the parent places the cell, a shortfall the child's
    /// only where the child's own measurement falls as far short
    /// (report.rs's `adds`).
    Remeasured,
}

/// What a parent's report makes of the rule of `property` of a group in a
/// verified direct child's cell.
pub fn of(property: Geometry) -> Reuse {
    match property {
        Geometry::EQUAL_WIRING => Reuse::Inherited,
        // A parent's shapes can't change the eight rules intrinsic to the
        // child's drawing either; inheriting them, with the axes that they
        // are measured along, is step 4's, as are the rules that a parent's
        // shapes near the child change.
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
        | Geometry::COMPACT_PLACEMENT
        | Geometry::EQUAL_WELL_EDGES
        | Geometry::NO_UNRELATED_CONDUCTORS
        | Geometry::NO_MIM_ABOVE
        | Geometry::NON_MINIMUM_SIZE
        | Geometry::SAME_WELL
        | Geometry::SAME_CONTACT_POSITIONS
        | Geometry::GEOMETRY_UNSPECIFIED => Reuse::Remeasured,
    }
}

/// The geometric property whose rule is `word`, None of a word that names
/// none.
fn property(word: &str) -> Option<Geometry> {
    (match_properties::GEOMETRY.iter())
        .find(|named| named.word == word)
        .map(|named| named.property)
}

/// What a parent's report makes of the rule `word`: measured again, of a
/// word that names no rule.
pub fn of_rule(word: &str) -> Reuse {
    property(word).map_or(Reuse::Remeasured, of)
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

/// `found`'s detail as the report shows it (`MatchingRule.detail`): its
/// text, and, where it was measured in a placed cell (its namespace) and
/// names that cell's nets or drawings, "(names of <namespace>)" after it,
/// so that "s" in "each member's wiring on s to its pin" reads as the
/// placed cell's net. The label is the report's alone, made once where the
/// report is written: the evidence keeps the text and its namespace apart,
/// so that a parent of the parent prefixes the namespace and labels the
/// text once, "(names of X1/X2)".
pub fn shown(found: &MeasuredRule) -> String {
    if found.namespace.is_empty() || !property(&found.rule).is_some_and(names_others) {
        return found.detail.clone();
    }
    format!("{} (names of {})", found.detail, found.namespace)
}
