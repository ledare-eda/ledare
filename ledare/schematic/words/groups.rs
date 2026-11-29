// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of the properties of a matched group, stated once: each states
//! a group of its property alone over its members, `common_centroid(["C0",
//! "C1"])`, and is the name by which a preset's `without` and `electrical`
//! name the property, `"end_dummies"`. The finish reads them too, to expand
//! a group, a preset's `without` and its `electrical`
//! (ledare/schematic/procedural/intents.rs).

use circuit_rust_proto::ledare::match_group::{Electrical, Geometry};
use declarations_rust_proto::ledare::procedural::{self as proto, declared_intent::Intent};

/// A property of a matched group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    /// A geometric intent, of `MatchGroup.geometry`, which a preset's
    /// `without` names.
    Geometry(Geometry),
    /// An electrical intent, of `MatchGroup.electrical`, which a preset's
    /// `electrical` names.
    Electrical(Electrical),
}

/// A group property's word: its property's name in lower case, which is
/// its class's name in ledare/schematic/intents.py in snake case. Each
/// takes the group's members by position, a list of parts' names, and no
/// keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupWord {
    /// The word, `common_centroid`.
    pub word: &'static str,
    /// The name of its class in ledare/schematic/intents.py,
    /// `CommonCentroid`, which the finish gives as the source of a group
    /// that the word states, as a drawing's `intents=` would.
    pub class: &'static str,
    /// The property that it states.
    pub property: Property,
}

const fn geometric(word: &'static str, class: &'static str, property: Geometry) -> GroupWord {
    GroupWord {
        word,
        class,
        property: Property::Geometry(property),
    }
}

const fn electrical(word: &'static str, class: &'static str, property: Electrical) -> GroupWord {
    GroupWord {
        word,
        class,
        property: Property::Electrical(property),
    }
}

/// How many of [`GROUP_WORDS`] are geometric, the first: those of
/// ledare/schematic/intents.py's `GEOMETRIC`, which a preset's `without`
/// names.
pub const GEOMETRIC: usize = 18;

/// The twenty group properties' words, the one table that a group's word, a
/// preset's `without` and `electrical`, and a group's kind in the
/// declarations read: the geometric in the order of
/// ledare/schematic/intents.py's `GEOMETRIC`, of which each preset takes
/// the first, and then the two electrical, which a preset's `electrical`
/// names.
pub const GROUP_WORDS: [GroupWord; 20] = [
    geometric("unit_devices", "UnitDevices", Geometry::UNIT_DEVICES),
    geometric("gate_direction", "GateDirection", Geometry::GATE_DIRECTION),
    geometric("proximity", "Proximity", Geometry::PROXIMITY),
    geometric("same_well", "SameWell", Geometry::SAME_WELL),
    geometric(
        "same_contact_positions",
        "SameContactPositions",
        Geometry::SAME_CONTACT_POSITIONS,
    ),
    geometric(
        "current_direction",
        "CurrentDirection",
        Geometry::CURRENT_DIRECTION,
    ),
    geometric(
        "interdigitation",
        "Interdigitation",
        Geometry::INTERDIGITATION,
    ),
    geometric("end_dummies", "EndDummies", Geometry::END_DUMMIES),
    geometric(
        "equal_diffusion_lengths",
        "EqualDiffusionLengths",
        Geometry::EQUAL_DIFFUSION_LENGTHS,
    ),
    geometric(
        "equal_metal_coverage",
        "EqualMetalCoverage",
        Geometry::EQUAL_METAL_COVERAGE,
    ),
    geometric("no_mim_above", "NoMimAbove", Geometry::NO_MIM_ABOVE),
    geometric(
        "non_minimum_size",
        "NonMinimumSize",
        Geometry::NON_MINIMUM_SIZE,
    ),
    geometric("equal_wiring", "EqualWiring", Geometry::EQUAL_WIRING),
    geometric(
        "common_centroid",
        "CommonCentroid",
        Geometry::COMMON_CENTROID,
    ),
    geometric(
        "equal_second_moments",
        "EqualSecondMoments",
        Geometry::EQUAL_SECOND_MOMENTS,
    ),
    geometric(
        "compact_placement",
        "CompactPlacement",
        Geometry::COMPACT_PLACEMENT,
    ),
    geometric(
        "equal_well_edges",
        "EqualWellEdges",
        Geometry::EQUAL_WELL_EDGES,
    ),
    geometric(
        "no_unrelated_conductors",
        "NoUnrelatedConductors",
        Geometry::NO_UNRELATED_CONDUCTORS,
    ),
    electrical(
        "wiring_drop_match",
        "WiringDropMatch",
        Electrical::WIRING_DROP_MATCH,
    ),
    electrical(
        "equal_coupling_per_unit",
        "EqualCouplingPerUnit",
        Electrical::EQUAL_COUPLING_PER_UNIT,
    ),
];

impl GroupWord {
    /// What each takes by position: the group's members.
    pub const POSITIONAL: &'static [&'static str] = &["members"];

    /// The group property's word `word`, if it is one.
    pub fn named(word: &str) -> Option<&'static GroupWord> {
        GROUP_WORDS.iter().find(|group| group.word == word)
    }

    /// Whether its property is geometric.
    pub fn is_geometric(&self) -> bool {
        match self.property {
            Property::Geometry(_) => true,
            Property::Electrical(_) => false,
        }
    }

    /// The intent of a group of its property alone over `members`, its
    /// kind its word.
    pub fn intent(&self, members: Vec<String>) -> Intent {
        Intent::Group(Box::new(proto::Group {
            kind: self.word.to_string(),
            members,
            ..Default::default()
        }))
    }
}

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;
