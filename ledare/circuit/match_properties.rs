// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The names of a matched group's properties, stated once
//! (decisions/signoff.md, "The matching and symmetry checks name a group's
//! rule by its intent word, ..."): each of circuit.proto's
//! `MatchGroup.Geometry` and `MatchGroup.Electrical` with its word, the
//! name by which a schematic states it and the checks, their reports and a
//! target's exceptions file name its rule, an identifier; its label, the
//! word in prose; and the name by which the matching and symmetry reports
//! named it before, which a name is refused for. With them, the presets'
//! geometric intents and the label of a group's set of them, "minimal
//! without same well" (circuit/intents.py's `PRESETS` and
//! `geometric_grade`), which the matching and the symmetry checks report.
//! Every crate that names a property reads it here, the schematic's words
//! (ledare/schematic/words/groups.rs) too.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::match_group::{Electrical, Geometry};

/// A property's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named<P> {
    /// The property.
    pub property: P,
    /// Its word: its name in circuit.proto in lower case, `end_dummies`,
    /// by which a schematic states it, a preset's `without` or
    /// `electrical` names it, and a check's report and a target's
    /// exceptions file name its rule, "M1+M2: end_dummies".
    pub word: &'static str,
    /// The word in prose, "end dummies", as a level's label names it:
    /// its underscores spaces, but "no MIM above" and "non-minimum size".
    pub label: &'static str,
    /// The name that the matching or the symmetry report gave the rule
    /// before it took the word, "dummies", which a target's exceptions file
    /// and a preset's `without` are refused, naming the word.
    pub former: &'static str,
}

const fn geometric(
    property: Geometry,
    word: &'static str,
    label: &'static str,
    former: &'static str,
) -> Named<Geometry> {
    Named {
        property,
        word,
        label,
        former,
    }
}

const fn electric(
    property: Electrical,
    word: &'static str,
    label: &'static str,
    former: &'static str,
) -> Named<Electrical> {
    Named {
        property,
        word,
        label,
        former,
    }
}

/// The geometric properties, in the order of their numbers, which order a
/// group's rules in the matching report.
pub const GEOMETRY: [Named<Geometry>; 18] = [
    geometric(
        Geometry::UNIT_DEVICES,
        "unit_devices",
        "unit devices",
        "unit devices",
    ),
    geometric(
        Geometry::GATE_DIRECTION,
        "gate_direction",
        "gate direction",
        "gate direction",
    ),
    geometric(Geometry::PROXIMITY, "proximity", "proximity", "distance"),
    geometric(
        Geometry::CURRENT_DIRECTION,
        "current_direction",
        "current direction",
        "current direction",
    ),
    geometric(
        Geometry::INTERDIGITATION,
        "interdigitation",
        "interdigitation",
        "interdigitation",
    ),
    geometric(
        Geometry::END_DUMMIES,
        "end_dummies",
        "end dummies",
        "dummies",
    ),
    geometric(
        Geometry::EQUAL_DIFFUSION_LENGTHS,
        "equal_diffusion_lengths",
        "equal diffusion lengths",
        "same diffusion lengths",
    ),
    geometric(
        Geometry::EQUAL_METAL_COVERAGE,
        "equal_metal_coverage",
        "equal metal coverage",
        "same metal",
    ),
    geometric(
        Geometry::COMMON_CENTROID,
        "common_centroid",
        "common centroid",
        "common centroid",
    ),
    geometric(
        Geometry::EQUAL_SECOND_MOMENTS,
        "equal_second_moments",
        "equal second moments",
        "dispersion",
    ),
    geometric(
        Geometry::COMPACT_PLACEMENT,
        "compact_placement",
        "compact placement",
        "compactness",
    ),
    geometric(
        Geometry::EQUAL_WELL_EDGES,
        "equal_well_edges",
        "equal well edges",
        "same well edges",
    ),
    geometric(
        Geometry::NO_UNRELATED_CONDUCTORS,
        "no_unrelated_conductors",
        "no unrelated conductors",
        "no unrelated conductors",
    ),
    geometric(
        Geometry::NO_MIM_ABOVE,
        "no_mim_above",
        "no MIM above",
        "no MIM above",
    ),
    geometric(
        Geometry::NON_MINIMUM_SIZE,
        "non_minimum_size",
        "non-minimum size",
        "non-minimum size",
    ),
    geometric(Geometry::SAME_WELL, "same_well", "same well", "same well"),
    geometric(
        Geometry::EQUAL_WIRING,
        "equal_wiring",
        "equal wiring",
        "same wiring",
    ),
    geometric(
        Geometry::SAME_CONTACT_POSITIONS,
        "same_contact_positions",
        "same contact positions",
        "same contact positions",
    ),
];

/// The electrical properties, in the order of their numbers: the drops,
/// which the drops check holds, and the coupling, the symmetry check's.
pub const ELECTRICAL: [Named<Electrical>; 2] = [
    electric(
        Electrical::WIRING_DROP_MATCH,
        "wiring_drop_match",
        "wiring drop match",
        "same drops",
    ),
    electric(
        Electrical::EQUAL_COUPLING_PER_UNIT,
        "equal_coupling_per_unit",
        "equal coupling per unit",
        "same coupling",
    ),
];

/// The names of the geometric property `property`; a build error in a
/// constant of `GEOMETRY_UNSPECIFIED`, which names none.
pub const fn geometry(property: Geometry) -> Named<Geometry> {
    let mut at = 0;
    while at < GEOMETRY.len() {
        if GEOMETRY[at].property as i32 == property as i32 {
            return GEOMETRY[at];
        }
        at += 1;
    }
    panic!("GEOMETRY_UNSPECIFIED names no property")
}

/// The names of the electrical property `property`; a build error in a
/// constant of `ELECTRICAL_UNSPECIFIED`.
pub const fn electrical(property: Electrical) -> Named<Electrical> {
    let mut at = 0;
    while at < ELECTRICAL.len() {
        if ELECTRICAL[at].property as i32 == property as i32 {
            return ELECTRICAL[at];
        }
        at += 1;
    }
    panic!("ELECTRICAL_UNSPECIFIED names no property")
}

/// The geometric property of the number `number` in circuit.proto, if it
/// is one: not `GEOMETRY_UNSPECIFIED`, nor a number that the enum doesn't
/// name.
pub fn geometry_of(number: i32) -> Option<Named<Geometry>> {
    GEOMETRY
        .iter()
        .find(|named| named.property as i32 == number)
        .copied()
}

/// The electrical property of the number `number`, if it is one.
pub fn electrical_of(number: i32) -> Option<Named<Electrical>> {
    ELECTRICAL
        .iter()
        .find(|named| named.property as i32 == number)
        .copied()
}

/// Every property's word, label and former name, the geometric first.
fn every() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    (GEOMETRY.iter().map(|n| (n.word, n.label, n.former)))
        .chain(ELECTRICAL.iter().map(|n| (n.word, n.label, n.former)))
}

/// Whether `name` is a property's word.
pub fn is_word(name: &str) -> bool {
    every().any(|(word, _, _)| word == name)
}

/// Whether `name` is a geometric property's word.
pub fn is_geometric(name: &str) -> bool {
    GEOMETRY.iter().any(|named| named.word == name)
}

/// The label of the property whose word is `word`, if it is one.
pub fn label_of(word: &str) -> Option<&'static str> {
    every().find_map(|(w, label, _)| (w == word).then_some(label))
}

/// The word of the property that a report named `name` before it took the
/// words, "dummies" `end_dummies`, if it is one of those names.
pub fn former(name: &str) -> Option<&'static str> {
    every().find_map(|(word, _, former)| (former == name).then_some(word))
}

/// The word that `name` spells otherwise than as written, in its letters'
/// other case or with spaces or hyphens for its underscores, "end dummies"
/// or "Non-minimum size", if it spells one and isn't it.
pub fn spelt(name: &str) -> Option<&'static str> {
    let plain: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == ' ' || c == '-' { '_' } else { c })
        .collect();
    every().find_map(|(word, _, _)| (word == plain && word != name).then_some(word))
}

/// The word that `name` means where it isn't one: a report's former name
/// for it, or a spelling of it (`former`, `spelt`).
pub fn meant(name: &str) -> Option<&'static str> {
    former(name).or_else(|| spelt(name))
}

/// What is wrong with `name` where a PDK names a matching rule, as its
/// guideline rules do, or `None` where it is a geometric property's word:
/// the word that it means, where it is a report's former name or another
/// spelling of a geometric one, else the words. A stale name would match
/// no rule of the report's and change nothing, so it is refused.
pub fn matching_rule_problem(name: &str) -> Option<String> {
    if is_geometric(name) {
        return None;
    }
    if let Some(word) = meant(name).filter(|word| is_geometric(word)) {
        return Some(format!(
            "names `{name}`, which is no matching rule's name: a rule is named by its intent's \
             word, `{word}`"
        ));
    }
    let words: Vec<&str> = GEOMETRY.iter().map(|named| named.word).collect();
    Some(format!(
        "names `{name}`, which is no matching rule's name: a rule is named by its intent's word, \
         {}",
        words.join(", ")
    ))
}

/// The minimal preset's geometric intents: proximity's and those before it,
/// the same well, MP.13's, and the same contact positions, DFM.10's, which
/// came after precise's (decisions/signoff.md, "Every matched group asks
/// for the same well, ..." and "Every matched group asks for the same
/// contact positions, ...").
pub const MINIMAL: [Geometry; 5] = [
    Geometry::UNIT_DEVICES,
    Geometry::GATE_DIRECTION,
    Geometry::PROXIMITY,
    Geometry::SAME_WELL,
    Geometry::SAME_CONTACT_POSITIONS,
];

/// The moderate preset's: minimal's, the five after proximity, no MIM
/// above, G.MIM's, the non-minimum size, MP.9's, and the equal wiring,
/// MP.6's, which came after precise's.
pub const MODERATE: [Geometry; 13] = [
    Geometry::UNIT_DEVICES,
    Geometry::GATE_DIRECTION,
    Geometry::PROXIMITY,
    Geometry::SAME_WELL,
    Geometry::SAME_CONTACT_POSITIONS,
    Geometry::CURRENT_DIRECTION,
    Geometry::INTERDIGITATION,
    Geometry::END_DUMMIES,
    Geometry::EQUAL_DIFFUSION_LENGTHS,
    Geometry::EQUAL_METAL_COVERAGE,
    Geometry::NO_MIM_ABOVE,
    Geometry::NON_MINIMUM_SIZE,
    Geometry::EQUAL_WIRING,
];

/// The precise preset's: every geometric intent.
pub const PRECISE: [Geometry; 18] = {
    let mut found = [Geometry::GEOMETRY_UNSPECIFIED; 18];
    let mut at = 0;
    while at < GEOMETRY.len() {
        found[at] = GEOMETRY[at].property;
        at += 1;
    }
    found
};

/// The presets by name, smallest first, each holding the one before it
/// (intents.py's `PRESETS`).
pub const PRESETS: [(&str, &[Geometry]); 3] = [
    ("minimal", &MINIMAL),
    ("moderate", &MODERATE),
    ("precise", &PRECISE),
];

/// The rank in `PRESETS` of the smallest preset that asks for `property`.
pub const fn lowest(property: Geometry) -> usize {
    let mut rank = 0;
    while rank < PRESETS.len() {
        let preset = PRESETS[rank].1;
        let mut at = 0;
        while at < preset.len() {
            if preset[at] as i32 == property as i32 {
                return rank;
            }
            at += 1;
        }
        rank += 1;
    }
    panic!("a property of no preset")
}

/// How a level's label names the intents that a preset is without:
/// "minimal without same well".
pub const WITHOUT: &str = " without ";

/// `items` as a list in words: "a", "a and b", "a, b and c".
pub fn in_words<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", rest.join(", "), last.as_ref())
        }
    }
}

/// The non-minimum size rule (`non_minimum_size`), which every PDK classifies
/// as a guideline (`guideline_declines`) in addition to the rules listed in
/// `PdkList.guideline_matching_rules`.
pub const NON_MINIMUM_SIZE_WORD: &str = geometry(Geometry::NON_MINIMUM_SIZE).word;

/// Whether matching rule `rule` belongs in `guideline_declines` rather than
/// `known_violations` on a PDK whose `PdkList.guideline_matching_rules` is
/// `guideline_rules`: `non_minimum_size` always, plus every rule in
/// `guideline_rules`.
pub fn is_guideline_rule<S: AsRef<str>>(
    rule: &str,
    guideline_rules: impl IntoIterator<Item = S>,
) -> bool {
    rule == NON_MINIMUM_SIZE_WORD || guideline_rules.into_iter().any(|r| r.as_ref() == rule)
}

/// The label of a group's geometric intents, `properties` by their
/// numbers, from the set alone (intents.py's `geometric_grade`): the preset
/// that it is, "minimal", or that preset less some of its intents,
/// "minimal without same well", their labels in the intents' order, where
/// the preset nearest the set, by the intents that it leaves out and adds
/// together, holds the set, ties to the smaller; "custom" where the nearest
/// adds to it, and of no intent. Display only: the checks read the intents.
pub fn grade(properties: &[i32]) -> String {
    let found: BTreeSet<i32> = properties.iter().copied().collect();
    if found.is_empty() {
        return "custom".to_string();
    }
    let set = |preset: &[Geometry]| -> BTreeSet<i32> { preset.iter().map(|&g| g as i32).collect() };
    let distance = |preset: &[Geometry]| found.symmetric_difference(&set(preset)).count();
    let mut nearest = PRESETS[0];
    for candidate in &PRESETS[1..] {
        if distance(candidate.1) < distance(nearest.1) {
            nearest = *candidate;
        }
    }
    let (name, preset) = nearest;
    let preset = set(preset);
    if !found.is_subset(&preset) {
        return "custom".to_string();
    }
    let left: Vec<&str> = (preset.difference(&found))
        .filter_map(|&p| geometry_of(p))
        .map(|named| named.label)
        .collect();
    if left.is_empty() {
        name.to_string()
    } else {
        format!("{name}{WITHOUT}{}", in_words(&left))
    }
}

#[cfg(test)]
#[path = "match_properties_tests.rs"]
mod tests;
