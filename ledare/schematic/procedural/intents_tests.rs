// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use declarations_rust_proto::ledare::procedural::{
    AgingCritical, ForwardBiased, Group as DeclaredGroup, Names, Net, Pair, ParasiticSymmetry,
};

fn declared(intent: declared_intent::Intent) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(intent),
        ..Default::default()
    }
}

fn members() -> Vec<String> {
    vec!["M1".to_string(), "M2".to_string()]
}

fn stated_preset(without: &[&str], electrical: Option<&[&str]>) -> Preset {
    Preset {
        members: members(),
        without: without.iter().map(|name| name.to_string()).collect(),
        electrical: match electrical {
            Some(names) => buffa::MessageField::some(Names {
                names: names.iter().map(|name| name.to_string()).collect(),
                ..Default::default()
            }),
            None => buffa::MessageField::none(),
        },
        ..Default::default()
    }
}

/// Each intent's source and property, of a group of `members()` alone.
fn properties(expanded: &[Sourced]) -> Vec<(&'static str, Property)> {
    expanded
        .iter()
        .map(|sourced| {
            let Some(intent::Kind::Match(group)) = &sourced.intent.kind else {
                panic!("not a matched group: {sourced:?}");
            };
            assert_eq!(group.members, members());
            let property = match (&group.geometry[..], &group.electrical[..]) {
                ([geometry], []) => Property::Geometry(geometry.as_known().expect("named")),
                ([], [electrical]) => Property::Electrical(electrical.as_known().expect("named")),
                _ => panic!("not of one property: {group:?}"),
            };
            (sourced.source, property)
        })
        .collect()
}

fn of(source: &'static str, groups: &[GroupWord]) -> Vec<(&'static str, Property)> {
    groups
        .iter()
        .map(|group| (source, group.property))
        .collect()
}

fn refused(expanded: Result<Vec<Sourced>, Refused>) -> String {
    match expanded {
        Err(Refused::Script(words)) => words,
        other => panic!("not the script's error: {other:?}"),
    }
}

#[test]
fn a_preset_is_its_first_geometric_intents_and_its_own_electrical_ones() {
    let minimal = expand(&declared(declared_intent::Intent::MinimalMatch(Box::new(
        stated_preset(&[], None),
    ))))
    .expect("expanded");
    assert_eq!(properties(&minimal), of("minimal_match", &GROUP_WORDS[..5]));
    let moderate = expand(&declared(declared_intent::Intent::ModerateMatch(Box::new(
        stated_preset(&[], None),
    ))))
    .expect("expanded");
    assert_eq!(
        properties(&moderate),
        [&GROUP_WORDS[..13], &GROUP_WORDS[18..19]]
            .concat()
            .iter()
            .map(|group| ("moderate_match", group.property))
            .collect::<Vec<_>>()
    );
    let precise = expand(&declared(declared_intent::Intent::PreciseMatch(Box::new(
        stated_preset(&[], None),
    ))))
    .expect("expanded");
    assert_eq!(properties(&precise), of("precise_match", &GROUP_WORDS));
}

#[test]
fn electrical_replaces_the_presets_own_in_its_order() {
    let precise = |electrical: &[&str]| {
        expand(&declared(declared_intent::Intent::PreciseMatch(Box::new(
            stated_preset(&[], Some(electrical)),
        ))))
        .expect("expanded")
    };
    assert_eq!(
        properties(&precise(&[])),
        of("precise_match", &GROUP_WORDS[..18])
    );
    assert_eq!(
        properties(&precise(&["equal_coupling_per_unit", "wiring_drop_match"])),
        of(
            "precise_match",
            &[&GROUP_WORDS[..18], &[GROUP_WORDS[19], GROUP_WORDS[18]]].concat()
        )
    );
    let minimal = expand(&declared(declared_intent::Intent::MinimalMatch(Box::new(
        stated_preset(&[], Some(&["wiring_drop_match"])),
    ))))
    .expect("expanded");
    assert_eq!(
        properties(&minimal),
        of(
            "minimal_match",
            &[&GROUP_WORDS[..5], &GROUP_WORDS[18..19]].concat()
        )
    );
}

#[test]
fn without_leaves_out_its_intents_of_the_presets() {
    let moderate = expand(&declared(declared_intent::Intent::ModerateMatch(Box::new(
        stated_preset(&["same_well", "end_dummies", "same_well"], Some(&[])),
    ))))
    .expect("expanded");
    let kept: Vec<GroupWord> = GROUP_WORDS[..13]
        .iter()
        .filter(|group| !matches!(group.word, "same_well" | "end_dummies"))
        .copied()
        .collect();
    assert_eq!(properties(&moderate), of("moderate_match", &kept));
}

#[test]
fn a_presets_refusals_are_in_a_scripts_words() {
    let minimal = |without: &[&str], electrical: Option<&[&str]>| {
        expand(&declared(declared_intent::Intent::MinimalMatch(Box::new(
            stated_preset(without, electrical),
        ))))
    };
    assert_eq!(
        refused(minimal(&["EndDummies"], None)),
        "minimal_match: `without` names `EndDummies`, which is no geometric intent: they are \
         unit_devices, gate_direction, proximity, same_well, same_contact_positions, \
         current_direction, interdigitation, end_dummies, equal_diffusion_lengths, \
         equal_metal_coverage, no_mim_above, non_minimum_size, equal_wiring, common_centroid, \
         equal_second_moments, compact_placement, equal_well_edges, no_unrelated_conductors"
    );
    // A spelling of a word with spaces, or a report's former name for one,
    // names the word to write, before the list.
    const EVERY: &str = "they are unit_devices, gate_direction, proximity, same_well, \
                         same_contact_positions, current_direction, interdigitation, \
                         end_dummies, equal_diffusion_lengths, equal_metal_coverage, \
                         no_mim_above, non_minimum_size, equal_wiring, common_centroid, \
                         equal_second_moments, compact_placement, equal_well_edges, \
                         no_unrelated_conductors";
    assert_eq!(
        refused(minimal(&["end dummies"], None)),
        format!(
            "minimal_match: `without` names `end dummies`, which is no geometric intent: write \
             `end_dummies`; {EVERY}"
        )
    );
    assert_eq!(
        refused(minimal(&["No MIM above"], None)),
        format!(
            "minimal_match: `without` names `No MIM above`, which is no geometric intent: write \
             `no_mim_above`; {EVERY}"
        )
    );
    assert_eq!(
        refused(minimal(&["distance"], None)),
        format!(
            "minimal_match: `without` names `distance`, which is no geometric intent but the \
             matching report's former name for `proximity`: write `proximity`; {EVERY}"
        )
    );
    // A former name of an electrical intent in `without` names no word: it
    // is none of the geometric.
    assert_eq!(
        refused(minimal(&["same drops"], None)),
        format!(
            "minimal_match: `without` names `same drops`, which is no geometric intent: {EVERY}"
        )
    );
    assert_eq!(
        refused(minimal(&[], Some(&["same coupling"]))),
        "minimal_match: `electrical` names `same coupling`, which is no electrical intent but \
         the symmetry report's former name for `equal_coupling_per_unit`: write \
         `equal_coupling_per_unit`; they are wiring_drop_match and equal_coupling_per_unit"
    );
    assert_eq!(
        refused(minimal(&[], Some(&["wiring drop match"]))),
        "minimal_match: `electrical` names `wiring drop match`, which is no electrical intent: \
         write `wiring_drop_match`; they are wiring_drop_match and equal_coupling_per_unit"
    );
    assert_eq!(
        refused(minimal(&["common_centroid"], None)),
        "minimal_match: `without` names `common_centroid`, which isn't one of its geometric \
         intents: they are unit_devices, gate_direction, proximity, same_well, \
         same_contact_positions"
    );
    assert_eq!(
        refused(minimal(&[], Some(&["common_centroid"]))),
        "minimal_match: `electrical` names `common_centroid`, which is no electrical intent: \
         they are wiring_drop_match and equal_coupling_per_unit"
    );
    assert_eq!(
        refused(minimal(
            &[
                "unit_devices",
                "gate_direction",
                "proximity",
                "same_well",
                "same_contact_positions",
            ],
            None,
        )),
        "minimal_match: `without` leaves out every geometric intent; a group of electrical \
         intents alone states each with its word, `wiring_drop_match(members)`"
    );
    // Of two refusals, the first in the Python's order: a name of no
    // geometric intent before an electrical one of none, and that before
    // one that isn't the preset's.
    assert!(
        refused(minimal(&["common_centroid", "nothing"], Some(&["nothing"])))
            .contains("`without` names `nothing`")
    );
    assert!(
        refused(minimal(&["common_centroid"], Some(&["nothing"])))
            .contains("`electrical` names `nothing`")
    );
}

#[test]
fn a_group_is_its_kinds_property_sourced_by_its_class() {
    for group in &GROUP_WORDS {
        let expanded = expand(&declared(declared_intent::Intent::Group(Box::new(
            DeclaredGroup {
                kind: group.word.to_string(),
                members: members(),
                ..Default::default()
            },
        ))))
        .expect("expanded");
        assert_eq!(properties(&expanded), [(group.class, group.property)]);
    }
    assert_eq!(
        refused(expand(&declared(declared_intent::Intent::Group(Box::new(
            DeclaredGroup {
                kind: "CommonCentroid".to_string(),
                members: members(),
                ..Default::default()
            }
        ))))),
        "a group of no property that the finish knows (CommonCentroid); the declarations \
         aren't the host's"
    );
}

fn dummy(numerator: i64, denominator: i64) -> Result<Vec<Sourced>, Refused> {
    expand(&declared(declared_intent::Intent::DummySwitch(Box::new(
        declarations::DummySwitch {
            dummy: "XD".to_string(),
            switch: "XS".to_string(),
            node: "n".to_string(),
            numerator,
            denominator,
            ..Default::default()
        },
    ))))
}

fn ratio(expanded: Result<Vec<Sourced>, Refused>) -> (i64, i64) {
    let expanded = expanded.expect("expanded");
    let [
        Sourced {
            source: "DummySwitch",
            intent:
                Intent {
                    kind: Some(intent::Kind::DummySwitch(value)),
                    ..
                },
        },
    ] = &expanded[..]
    else {
        panic!("not one dummy switch: {expanded:?}");
    };
    assert_eq!(
        (&value.dummy[..], &value.switch[..], &value.node[..]),
        ("XD", "XS", "n")
    );
    (value.numerator, value.denominator)
}

#[test]
fn a_dummy_switchs_ratio_is_reduced_its_sign_on_the_numerator() {
    assert_eq!(ratio(dummy(1, 2)), (1, 2));
    assert_eq!(ratio(dummy(3, 1)), (3, 1));
    assert_eq!(ratio(dummy(6, 4)), (3, 2));
    assert_eq!(ratio(dummy(-2, -4)), (1, 2));
    assert_eq!(ratio(dummy(i64::MAX, i64::MAX)), (1, 1));
    assert_eq!(ratio(dummy(i64::MIN, -2)), (1 << 62, 1));
    assert_eq!(ratio(dummy(-2, i64::MIN)), (1, 1 << 62));
    assert_eq!(ratio(dummy(i64::MIN, i64::MIN)), (1, 1));
}

#[test]
fn a_ratio_that_isnt_positive_is_refused_in_dummy_switchs_words() {
    assert_eq!(refused(dummy(-1, 2)), "XD's ratio is -1/2, not positive");
    assert_eq!(refused(dummy(2, -4)), "XD's ratio is -1/2, not positive");
    assert_eq!(refused(dummy(0, -5)), "XD's ratio is 0, not positive");
    assert_eq!(refused(dummy(-3, 1)), "XD's ratio is -3, not positive");
    assert_eq!(
        refused(dummy(i64::MIN, 1)),
        "XD's ratio is -9223372036854775808, not positive"
    );
}

#[test]
fn a_ratio_past_64_bits_once_reduced_is_refused() {
    assert_eq!(
        refused(dummy(i64::MIN, -1)),
        "XD's ratio is 9223372036854775808, of a term past 64 bits, which a circuit can't hold"
    );
    assert_eq!(
        refused(dummy(-1, i64::MIN)),
        "XD's ratio is 1/9223372036854775808, of a term past 64 bits, which a circuit can't hold"
    );
    assert!(refused(dummy(i64::MIN, -3)).contains("9223372036854775808/3"));
}

#[test]
fn a_ratio_over_0_is_its_callers() {
    assert!(matches!(dummy(1, 0), Err(Refused::Caller(_))));
    assert!(matches!(dummy(0, 0), Err(Refused::Caller(_))));
}

#[test]
fn an_intent_of_no_word_is_its_callers() {
    assert!(matches!(
        expand(&DeclaredIntent::default()),
        Err(Refused::Caller(_))
    ));
}

fn the_one(intent: declared_intent::Intent) -> (&'static str, intent::Kind) {
    let expanded = expand(&declared(intent)).expect("expanded");
    let [Sourced { source, intent }] = &expanded[..] else {
        panic!("not one: {expanded:?}");
    };
    (source, intent.kind.clone().expect("a kind"))
}

fn pair(a: &str, b: &str) -> Pair {
    Pair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    }
}

fn net(name: &str) -> Net {
    Net {
        net: name.to_string(),
        ..Default::default()
    }
}

#[test]
fn every_other_word_is_its_intent_as_stated() {
    assert_eq!(
        the_one(declared_intent::Intent::Symmetric(Box::new(pair(
            "XP", "XN"
        )))),
        (
            "Symmetric",
            SymmetryPair {
                a: "XP".to_string(),
                b: "XN".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::Mirrored(Box::new(pair(
            "XP", "XN"
        )))),
        (
            "Mirrored",
            MirroredPair {
                a: "XP".to_string(),
                b: "XN".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::DifferentialPair(Box::new(pair(
            "M1", "M2"
        )))),
        (
            "DifferentialPair",
            circuit::DifferentialPair {
                a: "M1".to_string(),
                b: "M2".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::Sensitive(Box::new(net("a")))),
        (
            "Sensitive",
            circuit::Sensitive {
                net: "a".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::Aggressor(Box::new(net("b")))),
        (
            "Aggressor",
            circuit::Aggressor {
                net: "b".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::SpeedCritical(Box::new(net("c")))),
        (
            "SpeedCritical",
            circuit::SpeedCritical {
                net: "c".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::ResistanceCritical(Box::new(net(
            "d"
        )))),
        (
            "ResistanceCritical",
            circuit::ResistanceCritical {
                net: "d".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::ForwardBiased(Box::new(
            ForwardBiased {
                device: "M1".to_string(),
                terminal: "x".to_string(),
                why: " ".to_string(),
                ..Default::default()
            }
        ))),
        (
            "ForwardBiased",
            circuit::ForwardBiased {
                device: "M1".to_string(),
                terminal: "x".to_string(),
                why: " ".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::AgingCritical(Box::new(
            AgingCritical {
                device: "M1".to_string(),
                ..Default::default()
            }
        ))),
        (
            "AgingCritical",
            circuit::AgingCritical {
                device: "M1".to_string(),
                ..Default::default()
            }
            .into()
        )
    );
    assert_eq!(
        the_one(declared_intent::Intent::ParasiticSymmetry(Box::new(
            ParasiticSymmetry {
                nets: vec!["b".to_string(), "a".to_string()],
                capacitance: true,
                resistance: false,
                exclude_capacitances: vec![pair("b", "a"), pair("c", "c")],
                ..Default::default()
            }
        ))),
        (
            "ParasiticSymmetry",
            MirrorParasitics {
                nets: vec!["b".to_string(), "a".to_string()],
                capacitance: true,
                resistance: false,
                exclude_capacitances: vec![
                    NetPair {
                        a: "b".to_string(),
                        b: "a".to_string(),
                        ..Default::default()
                    },
                    NetPair {
                        a: "c".to_string(),
                        b: "c".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }
            .into()
        )
    );
}
