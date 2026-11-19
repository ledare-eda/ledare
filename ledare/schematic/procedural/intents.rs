//! A script's intents expanded, as the Python finish expanded them, its
//! `_intents` and `_preset`, which the circuit parity test keeps
//! (ledare/circuit/parity/parity.py's `_declared_intents` and `_preset`),
//! with what they replay of ledare/schematic/intents.py, each declaration's
//! `expand`, the presets' `_match` and `DummySwitch`'s ratio, and the
//! source that `Netlist.add_intents` gives each intent. These are the only
//! checks and normalizations of the declarations' classes that a script's
//! intents reach: the other classes take their values as given.
//! `describe`, `EffectiveIntent` and `dummy_switch_size` stay Python's.

use std::fmt;

use circuit_rust_proto::ledare::{
    self as circuit, Intent, MatchGroup, MirrorParasitics, MirroredPair, NetPair, SymmetryPair,
    intent,
    match_group::{Electrical, Geometry},
};
use declarations_rust_proto::ledare::procedural::{
    self as declarations, DeclaredIntent, Preset, declared_intent,
};

/// A property of a matched group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    /// A geometric intent, of `MatchGroup.geometry`.
    Geometry(Geometry),
    /// An electrical intent, of `MatchGroup.electrical`.
    Electrical(Electrical),
}

/// A group property by its word: the word that states a group of it, and
/// that a preset's `without` and `electrical` name it by, its class's name
/// in snake case, `end_dummies`; the class's name, `EndDummies`, the source
/// of a group that its word states; and the property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    /// Its word, `end_dummies`.
    pub word: &'static str,
    /// Its class's name, `EndDummies`.
    pub class: &'static str,
    /// The property that its class's `expand` gives a group.
    pub property: Property,
}

const fn geometric(word: &'static str, class: &'static str, property: Geometry) -> Group {
    Group {
        word,
        class,
        property: Property::Geometry(property),
    }
}

const fn electrical(word: &'static str, class: &'static str, property: Electrical) -> Group {
    Group {
        word,
        class,
        property: Property::Electrical(property),
    }
}

/// How many of [`GROUPS`] are geometric: schematic/intents.py's
/// `GEOMETRIC`, which a preset's `without` names.
const GEOMETRIC: usize = 18;

/// The twenty properties of a matched group by their words, the one table
/// that a preset's `without` and `electrical` and a group's `kind` read:
/// schematic/intents.py's `GEOMETRIC`, in its order, of which each preset
/// takes the first, and then its two electrical intents, which a preset's
/// `electrical` names. Each word is its property's value named in lower
/// case.
pub const GROUPS: [Group; 20] = [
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

/// A matching helper: its word, which is each of its intents' source; how
/// many of `GEOMETRIC` it asks for, the first; and its own electrical
/// intents, which a preset's `electrical` replaces.
struct Helper {
    word: &'static str,
    count: usize,
    electrical: &'static [Electrical],
}

/// `minimal_match`: the first five, and no electrical intent.
const MINIMAL: Helper = Helper {
    word: "minimal_match",
    count: 5,
    electrical: &[],
};

/// `moderate_match`: the first thirteen, and the wiring's drops.
const MODERATE: Helper = Helper {
    word: "moderate_match",
    count: 13,
    electrical: &[Electrical::WIRING_DROP_MATCH],
};

/// `precise_match`: all eighteen, the wiring's drops and the coupling per
/// unit.
const PRECISE: Helper = Helper {
    word: "precise_match",
    count: 18,
    electrical: &[
        Electrical::WIRING_DROP_MATCH,
        Electrical::EQUAL_COUPLING_PER_UNIT,
    ],
};

/// An intent as expanded, with its source, as `Netlist.add_intents` gives
/// it: the source of the declaration that expanded it, a preset's word,
/// `precise_match`, or else its class's name, `CommonCentroid`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sourced {
    /// The preset's word or the declaration's class's name.
    pub source: &'static str,
    /// The intent, as the circuit holds it.
    pub intent: Intent,
}

/// Why a declared intent wasn't expanded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The script's error, at the intent's place, in the finish's words for
    /// a script: a preset's `without` or `electrical` that names no intent
    /// of its kind, or none of the preset's, or that leaves out all of
    /// them; a group of a kind that [`GROUPS`] lacks; and a dummy switch's
    /// ratio that isn't positive, in `DummySwitch`'s words, or of a term
    /// past 64 bits once reduced.
    Script(String),
    /// Declarations that the host never writes, which aren't the host's: a
    /// dummy switch's ratio over 0, on which the Python fails with a
    /// `ZeroDivisionError`, and an intent of no word.
    Caller(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Script(words) | Refused::Caller(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Refused {}

/// The intents that `intent` states, in the order that the module holds
/// them, each with its source: the Python finish's `_intents`, and each
/// declaration's `expand`. A preset expands into its geometric intents but
/// those of `without`, then its electrical ones, `electrical`'s or its
/// own where that is unset, each a group of its own; a group, its kind's
/// property on its members; and every other word, its intent as stated.
pub fn expand(intent: &DeclaredIntent) -> Result<Vec<Sourced>, Refused> {
    use declared_intent::Intent as Stated;
    let Some(stated) = &intent.intent else {
        return Err(Refused::Caller(
            "an intent of no word that the finish knows; the declarations aren't the host's"
                .to_string(),
        ));
    };
    match stated {
        Stated::PreciseMatch(value) => preset(&PRECISE, value),
        Stated::ModerateMatch(value) => preset(&MODERATE, value),
        Stated::MinimalMatch(value) => preset(&MINIMAL, value),
        Stated::Symmetric(pair) => Ok(one(
            "Symmetric",
            SymmetryPair {
                a: pair.a.clone(),
                b: pair.b.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::Mirrored(pair) => Ok(one(
            "Mirrored",
            MirroredPair {
                a: pair.a.clone(),
                b: pair.b.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::Sensitive(value) => Ok(one(
            "Sensitive",
            circuit::Sensitive {
                net: value.net.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::Aggressor(value) => Ok(one(
            "Aggressor",
            circuit::Aggressor {
                net: value.net.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::SpeedCritical(value) => Ok(one(
            "SpeedCritical",
            circuit::SpeedCritical {
                net: value.net.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::ResistanceCritical(value) => Ok(one(
            "ResistanceCritical",
            circuit::ResistanceCritical {
                net: value.net.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::ForwardBiased(value) => Ok(one(
            "ForwardBiased",
            circuit::ForwardBiased {
                device: value.device.clone(),
                terminal: value.terminal.clone(),
                why: value.why.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::AgingCritical(value) => Ok(one(
            "AgingCritical",
            circuit::AgingCritical {
                device: value.device.clone(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::ParasiticSymmetry(value) => Ok(one(
            "ParasiticSymmetry",
            MirrorParasitics {
                nets: value.nets.clone(),
                capacitance: value.capacitance,
                resistance: value.resistance,
                exclude_capacitances: value
                    .exclude_capacitances
                    .iter()
                    .map(|pair| NetPair {
                        a: pair.a.clone(),
                        b: pair.b.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }
            .into(),
        )),
        Stated::DummySwitch(value) => dummy_switch(value),
        Stated::Group(group) => {
            let Some(found) = GROUPS.iter().find(|known| known.word == group.kind) else {
                return Err(Refused::Script(format!(
                    "a group of no property that the finish knows ({}); the declarations \
                     aren't the host's",
                    group.kind
                )));
            };
            Ok(vec![Sourced {
                source: found.class,
                intent: grouped(&group.members, found.property),
            }])
        }
    }
}

/// The one intent of `kind`, of the source `source`.
fn one(source: &'static str, kind: intent::Kind) -> Vec<Sourced> {
    vec![Sourced {
        source,
        intent: Intent {
            kind: Some(kind),
            ..Default::default()
        },
    }]
}

/// A matched group of `members` of the one property `property`, as a group
/// declaration's `expand` makes it.
fn grouped(members: &[String], property: Property) -> Intent {
    let mut group = MatchGroup {
        members: members.to_vec(),
        ..Default::default()
    };
    match property {
        Property::Geometry(value) => group.geometry.push(value.into()),
        Property::Electrical(value) => group.electrical.push(value.into()),
    }
    Intent {
        kind: Some(group.into()),
        ..Default::default()
    }
}

/// The words of `groups`, joined by `separator`.
fn words(groups: &[Group], separator: &str) -> String {
    groups
        .iter()
        .map(|group| group.word)
        .collect::<Vec<_>>()
        .join(separator)
}

/// The intents of the matching helper `helper` that `value` states:
/// the Python finish's `_preset`. Refuses a name of `without` that is no geometric
/// intent and one of `electrical` that is no electrical intent, in that
/// order, each at the first, and then as `_match` refuses.
fn preset(helper: &Helper, value: &Preset) -> Result<Vec<Sourced>, Refused> {
    let word = helper.word;
    let (geometric, electrical) = GROUPS.split_at(GEOMETRIC);
    let mut without = Vec::new();
    for name in &value.without {
        let Some(found) = geometric.iter().find(|known| known.word == name.as_str()) else {
            return Err(Refused::Script(format!(
                "{word}: `without` names `{name}`, which is no geometric intent: they are {}",
                words(geometric, ", ")
            )));
        };
        without.push(found);
    }
    let stated = match value.electrical.as_option() {
        None => helper
            .electrical
            .iter()
            .map(|value| Property::Electrical(*value))
            .collect(),
        Some(names) => {
            let mut stated = Vec::new();
            for name in &names.names {
                let Some(found) = electrical.iter().find(|known| known.word == name.as_str())
                else {
                    return Err(Refused::Script(format!(
                        "{word}: `electrical` names `{name}`, which is no electrical intent: \
                         they are {}",
                        words(electrical, " and ")
                    )));
                };
                stated.push(found.property);
            }
            stated
        }
    };
    r#match(&value.members, helper, &stated, &without)
}

/// The preset `helper`'s first geometric intents but those of `without`,
/// and then `electrical`, each a group of its own on `members`, each
/// sourced by the helper's word: intents.py's `_match`. Refuses an entry of
/// `without` that isn't one of the preset's geometric intents, the first,
/// and a `without` that leaves out all of them, in words that name them by
/// a script's words, where `_match` names Python's classes.
fn r#match(
    members: &[String],
    helper: &Helper,
    electrical: &[Property],
    without: &[&Group],
) -> Result<Vec<Sourced>, Refused> {
    let word = helper.word;
    let preset = &GROUPS[..helper.count];
    if let Some(other) = without.iter().find(|kind| !preset.contains(**kind)) {
        return Err(Refused::Script(format!(
            "{word}: `without` names `{}`, which isn't one of its geometric intents: they are {}",
            other.word,
            words(preset, ", ")
        )));
    }
    let kept: Vec<&Group> = preset
        .iter()
        .filter(|kind| !without.contains(kind))
        .collect();
    if kept.is_empty() {
        return Err(Refused::Script(format!(
            "{word}: `without` leaves out every geometric intent; a group of electrical intents \
             alone states each with its word, `wiring_drop_match(members)`"
        )));
    }
    Ok(kept
        .iter()
        .map(|kind| kind.property)
        .chain(electrical.iter().copied())
        .map(|property| Sourced {
            source: word,
            intent: grouped(members, property),
        })
        .collect())
}

/// The greatest common divisor of `a` and `b`, neither negative, as
/// `math.gcd` gives it: `b`'s where `a` is 0.
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `Fraction(numerator, denominator)`'s terms, in `i128`: reduced by the
/// two's greatest common divisor, the sign on the numerator. `None` over 0,
/// where `Fraction` raises a `ZeroDivisionError`.
fn fraction(numerator: i64, denominator: i64) -> Option<(i128, i128)> {
    if denominator == 0 {
        return None;
    }
    let (numerator, denominator) = (i128::from(numerator), i128::from(denominator));
    // At least 1, as the denominator isn't 0, and at most 2^63.
    let mut divisor = gcd(numerator.abs(), denominator.abs());
    if denominator < 0 {
        divisor = -divisor;
    }
    Some((numerator / divisor, denominator / divisor))
}

/// A fraction as `Fraction`'s `str` writes it: `n`, or `n/d`.
fn written(numerator: i128, denominator: i128) -> String {
    if denominator == 1 {
        return numerator.to_string();
    }
    format!("{numerator}/{denominator}")
}

/// The dummy switch that `value` states, its ratio reduced as `Fraction`
/// reduces it. Refuses a ratio that isn't positive, in `DummySwitch`'s
/// words, `XD's ratio is -1/2, not positive`, and one whose reduced terms
/// pass 64 bits, which Python's protobuf refuses; and, as its caller's, a
/// ratio over 0.
fn dummy_switch(value: &declarations::DummySwitch) -> Result<Vec<Sourced>, Refused> {
    let Some((numerator, denominator)) = fraction(value.numerator, value.denominator) else {
        return Err(Refused::Caller(format!(
            "{}'s ratio is {}/0, over 0; the declarations aren't the host's",
            value.dummy, value.numerator
        )));
    };
    let ratio = written(numerator, denominator);
    if numerator <= 0 {
        return Err(Refused::Script(format!(
            "{}'s ratio is {ratio}, not positive",
            value.dummy
        )));
    }
    let (Ok(numerator), Ok(denominator)) = (i64::try_from(numerator), i64::try_from(denominator))
    else {
        return Err(Refused::Script(format!(
            "{}'s ratio is {ratio}, of a term past 64 bits, which a circuit can't hold",
            value.dummy
        )));
    };
    Ok(one(
        "DummySwitch",
        circuit::DummySwitch {
            dummy: value.dummy.clone(),
            switch: value.switch.clone(),
            node: value.node.clone(),
            numerator,
            denominator,
            ..Default::default()
        }
        .into(),
    ))
}

#[cfg(test)]
#[path = "intents_tests.rs"]
mod tests;
