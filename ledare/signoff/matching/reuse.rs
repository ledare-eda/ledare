// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a parent's report makes of each rule of a group in the cell of a
//! verified direct child, a placement whose cell its block's own test checks
//! (report.rs's `Verified`), and how the report shows a rule that it takes
//! from that child's own measurement or measures along another cell's axes
//! (proposals/done/hierarchical_matching.md, "Rule ownership and dependencies";
//! decisions/signoff.md, "A placed block's groups are measured in the
//! parent, ...").
//!
//! Every geometric property has one answer for each kind of device, by an
//! exhaustive match on circuit.proto's `MatchGroup.Geometry`, so that a rule
//! can't be added without one: none is inherited by default. The rules
//! intrinsic to the child's drawing and the same wiring, which measures the
//! members' wiring to their own block's ports, are inherited: the parent
//! can't change them inside the block. The rules that the parent's shapes
//! near the block can change are measured again where what can change them
//! reaches the block (`Reach`; scoped.rs), along the axes of the cell that
//! the child's measurement measured them along (`Reuse::Framed`), and a
//! transistor group's rules of its diffusion's runs and contacts, which a
//! parent's diffusion can join from anywhere, where the parent places the
//! cell (`Reuse::Flat`); each is compared with the child's own measurement
//! by its parts, and is that measurement as it stands where nothing reaches
//! it.

use circuit_rust_proto::ledare::match_group::Geometry;
use matching_measures::{Devices, Kind, Part};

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
    /// Where something of the parent's reaches it (`Reach`), measured again
    /// with every shape of the parent's that it reads, along the axes of the
    /// group's frame, the cell whose axes the child's own measurement
    /// measured it along, as the child measured it; a shortfall the child's
    /// only where the child's own measurement falls as far short
    /// (report.rs's `adds`). A passive group's end dummies are held to its
    /// frame's units and the units that meet the frame's box.
    Framed,
    /// Where something of the parent's reaches it, measured again where the
    /// parent places the cell, in the parent's own frame, on the parent read
    /// whole, compared with the child's own measurement as `Framed`'s is.
    Flat,
}

/// What of a verified placement's surroundings, the shapes and nets of the
/// parent's outside it (`matching_surroundings::Interference`), can change
/// a rule of a group inside it, by the proposal's trigger table: where
/// nothing of it does, the rule is the block's own measurement as it
/// stands, as the parent would measure it the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Nothing: the rule is inherited.
    Nothing,
    /// Metal over the group's units on the layers that the rule reads of
    /// them (`metal_layers`), the group's array overlapped.
    Metal,
    /// MIM's top plate over the group's units.
    Mim,
    /// Any conductor over or under the group's units (`under`), or two of
    /// the block's ports joined where its own measurement found other nets
    /// there, which joined nets may make the members' own.
    Conductors,
    /// An n-well within reach of the block (`nwell_halo`), which can add
    /// an edge, join two of its wells or merge with one.
    Wells,
    /// A device at the block's box (`device_overlap`), which can lie in a
    /// group's array or beside a passive unit.
    Devices,
    /// Active shapes at the block's box, or ports joined where a group of
    /// its transistors asks for the same contact positions
    /// (`active_fallback`): a run of diffusion or a same-net diffusion that
    /// a parent's joins, anywhere.
    Active,
    /// Everything: the rule has no measurement of the block's to inherit.
    Everything,
}

/// What of a verified placement's surroundings can change the rule of
/// `property` of a group of `devices` in its cell.
pub fn reach(property: Geometry, devices: Devices) -> Reach {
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
        | Geometry::EQUAL_SECOND_MOMENTS => Reach::Nothing,
        // To the block's own pins, which the parent can't change inside it.
        Geometry::EQUAL_WIRING => Reach::Nothing,
        // The parent's metal over the block, its wells near it, its
        // devices in its array.
        Geometry::EQUAL_METAL_COVERAGE => Reach::Metal,
        Geometry::NO_MIM_ABOVE => Reach::Mim,
        Geometry::NO_UNRELATED_CONDUCTORS => Reach::Conductors,
        Geometry::EQUAL_WELL_EDGES | Geometry::SAME_WELL => Reach::Wells,
        Geometry::COMPACT_PLACEMENT => Reach::Devices,
        // A finger's run of diffusion and its contacts, which a parent's
        // diffusion joined to the block's anywhere changes; a passive's
        // neighbours, which no unit outside its frame's box can be.
        Geometry::END_DUMMIES if mosfets => Reach::Active,
        Geometry::END_DUMMIES => Reach::Devices,
        // Of passives, rules that don't apply to them, which nothing
        // changes.
        Geometry::EQUAL_DIFFUSION_LENGTHS | Geometry::SAME_CONTACT_POSITIONS if mosfets => {
            Reach::Active
        }
        Geometry::EQUAL_DIFFUSION_LENGTHS | Geometry::SAME_CONTACT_POSITIONS => Reach::Nothing,
        // No rule: measured as an own group's would be, to its error.
        Geometry::GEOMETRY_UNSPECIFIED => Reach::Everything,
    }
}

/// What a parent's report makes of the rule of `property` of a group of
/// `devices` in a verified direct child's cell: inherited where nothing
/// reaches it; measured where the parent places the cell where active
/// shapes do, or where nothing of the block's is to inherit; else along
/// the group's frame.
pub fn of(property: Geometry, devices: Devices) -> Reuse {
    match reach(property, devices) {
        Reach::Nothing => Reuse::Inherited,
        Reach::Active | Reach::Everything => Reuse::Flat,
        Reach::Metal | Reach::Mim | Reach::Conductors | Reach::Wells | Reach::Devices => {
            Reuse::Framed
        }
    }
}

/// What of a verified placement's surroundings can change the rule `word`
/// of a group of `devices`: everything, of a word that names no rule.
pub fn reach_of_rule(word: &str, devices: Devices) -> Reach {
    property(word).map_or(Reach::Everything, |p| reach(p, devices))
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

/// Whether the detail of `found` names nets or drawings of the cell
/// measured beside the group's members, which a rule inherited from a
/// child's measurement names as that child's cell names them: no unrelated
/// conductors' nets, where it found any (its value); compactness's other
/// devices, where it counted any (its part `others`); and the same wiring's
/// nets and pins. Other details name the members alone, by their group's
/// own names, which every level shares, or nothing else.
fn names_others(found: &MeasuredRule) -> bool {
    let Some(property) = property(&found.rule) else {
        return false;
    };
    match property {
        Geometry::NO_UNRELATED_CONDUCTORS => found.value != 0.0,
        Geometry::COMPACT_PLACEMENT => {
            (found.parts.iter()).any(|(name, part)| name == "others" && *part != Part::Int(0))
        }
        Geometry::EQUAL_WIRING => true,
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

/// How a frame's axes stand against the cell measured's: aligned (identity
/// linear part), reversed (mirrored or turned 180 degrees, so x stays x
/// and y stays y while at least one axis reverses sign), or turned a
/// quarter (90 or 270 degrees, swapping x and y).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Aligned,
    Reversed,
    Turned,
}

/// Whether the detail of `found` (of a group of `members` members) names a
/// side or signed offset along its frame's axes, which reverses under a
/// mirror or a 180-degree turn: a source's side (`current_direction`), and
/// the per-member signed centroid offsets of `common_centroid` (failing)
/// and `interdigitation` (spread above 10 nm) for three or more members.
fn names_direction(property: Geometry, found: &MeasuredRule, members: usize) -> bool {
    match property {
        Geometry::CURRENT_DIRECTION => true,
        Geometry::COMMON_CENTROID => members > 2 && !found.passed,
        Geometry::INTERDIGITATION => members > 2 && found.value > 0.0,
        Geometry::UNIT_DEVICES
        | Geometry::GATE_DIRECTION
        | Geometry::PROXIMITY
        | Geometry::END_DUMMIES
        | Geometry::EQUAL_DIFFUSION_LENGTHS
        | Geometry::EQUAL_METAL_COVERAGE
        | Geometry::EQUAL_SECOND_MOMENTS
        | Geometry::COMPACT_PLACEMENT
        | Geometry::EQUAL_WELL_EDGES
        | Geometry::NO_UNRELATED_CONDUCTORS
        | Geometry::NO_MIM_ABOVE
        | Geometry::NON_MINIMUM_SIZE
        | Geometry::SAME_WELL
        | Geometry::SAME_CONTACT_POSITIONS
        | Geometry::EQUAL_WIRING
        | Geometry::GEOMETRY_UNSPECIFIED => false,
    }
}

/// The cell whose axes `found`'s detail is to be labelled by, of a group of
/// `members` members of `devices` measured along the axes of `frame`, the
/// path of a cell placed in the cell measured with `orientation`: `frame`
/// where its detail names axes that `orientation` changes (any axis-naming
/// rule when turned a quarter; directed or signed rules when mirrored or
/// turned 180 degrees), "" where aligned or it names none or doesn't apply.
pub fn axes_of(
    found: &MeasuredRule,
    devices: Devices,
    members: usize,
    frame: &str,
    orientation: Orientation,
) -> String {
    if frame.is_empty() || !found.inapplicable.is_empty() {
        return String::new();
    }
    let Some(property) = property(&found.rule) else {
        return String::new();
    };
    let label = match orientation {
        Orientation::Aligned => false,
        Orientation::Reversed => names_direction(property, found, members),
        Orientation::Turned => names_axes(property, devices),
    };
    if label {
        frame.to_string()
    } else {
        String::new()
    }
}

/// `found`'s detail as the report shows it (`MatchingRule.detail`): its
/// text, and, where it was measured in a placed cell (its namespace) and
/// names that cell's nets or drawings (`names_others`), "(names of
/// <namespace>)" after it,
/// so that "s" in "each member's wiring on s to its pin" reads as the
/// placed cell's net; and, where its words name axes or directions that the
/// frame's placement turns or reverses in the cell measured, `axes`
/// (`axes_of`), "(axes of <axes>)" after that, so that "every gate along y"
/// reads as along the placed cell's y and signed centroid offsets read in
/// the placed cell's signs. The labels are the report's alone, made once
/// where the report is written: the evidence keeps the text, its namespace
/// and its group's frame apart, so that a parent of the parent prefixes
/// them and labels the text once, "(names of X1/X2)".
pub fn shown(found: &MeasuredRule, axes: &str) -> String {
    let mut shown = found.detail.clone();
    if !found.namespace.is_empty() && names_others(found) {
        shown.push_str(&format!(" (names of {})", found.namespace));
    }
    if !axes.is_empty() {
        shown.push_str(&format!(" (axes of {axes})"));
    }
    shown
}
