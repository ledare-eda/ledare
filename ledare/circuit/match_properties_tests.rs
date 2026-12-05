// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::Enumeration;

use super::*;

#[test]
fn each_word_is_its_property_s_name_in_lower_case() {
    for named in GEOMETRY {
        assert_eq!(named.word, named.property.proto_name().to_lowercase());
    }
    for named in ELECTRICAL {
        assert_eq!(named.word, named.property.proto_name().to_lowercase());
    }
}

#[test]
fn the_tables_hold_every_property_in_the_order_of_their_numbers() {
    let numbers: Vec<i32> = GEOMETRY.iter().map(|n| n.property as i32).collect();
    assert_eq!(numbers, (1..=18).collect::<Vec<i32>>());
    assert_eq!(Geometry::from_i32(19), None);
    let numbers: Vec<i32> = ELECTRICAL.iter().map(|n| n.property as i32).collect();
    assert_eq!(numbers, vec![1, 2]);
    assert_eq!(Electrical::from_i32(3), None);
}

#[test]
fn each_label_spells_its_word() {
    for (word, label, _) in every() {
        let spelt: String = label
            .to_lowercase()
            .chars()
            .map(|c| if c == ' ' || c == '-' { '_' } else { c })
            .collect();
        assert_eq!(spelt, word, "{label}");
        // The word with spaces, but two that keep their readable forms.
        if !["no_mim_above", "non_minimum_size"].contains(&word) {
            assert_eq!(label, word.replace('_', " "), "{word}");
        }
    }
    assert_eq!(label_of("no_mim_above"), Some("no MIM above"));
    assert_eq!(label_of("non_minimum_size"), Some("non-minimum size"));
    assert_eq!(label_of("end_dummies"), Some("end dummies"));
    assert_eq!(
        label_of("equal_coupling_per_unit"),
        Some("equal coupling per unit")
    );
    assert_eq!(label_of("end dummies"), None);
}

#[test]
fn the_former_names_are_the_twenty_that_the_reports_gave() {
    let formers: Vec<&str> = every().map(|(_, _, former)| former).collect();
    assert_eq!(
        formers,
        [
            "unit devices",
            "gate direction",
            "distance",
            "current direction",
            "interdigitation",
            "dummies",
            "same diffusion lengths",
            "same metal",
            "common centroid",
            "dispersion",
            "compactness",
            "same well edges",
            "no unrelated conductors",
            "no MIM above",
            "non-minimum size",
            "same well",
            "same wiring",
            "same contact positions",
            "same drops",
            "same coupling",
        ]
    );
    let distinct: BTreeSet<&str> = formers.iter().copied().collect();
    assert_eq!(distinct.len(), formers.len());
    assert_eq!(former("dummies"), Some("end_dummies"));
    assert_eq!(former("same coupling"), Some("equal_coupling_per_unit"));
    assert_eq!(former("same drops"), Some("wiring_drop_match"));
    assert_eq!(former("distance"), Some("proximity"));
    // One former name is its word: a caller asks `is_word` first.
    assert_eq!(former("interdigitation"), Some("interdigitation"));
    assert_eq!(former("end_dummies"), None);
}

#[test]
fn spelt_and_meant_name_the_word_of_another_spelling() {
    assert_eq!(spelt("end dummies"), Some("end_dummies"));
    assert_eq!(spelt("No MIM above"), Some("no_mim_above"));
    assert_eq!(spelt("non-minimum size"), Some("non_minimum_size"));
    assert_eq!(spelt("Wiring_Drop_Match"), Some("wiring_drop_match"));
    assert_eq!(spelt("end_dummies"), None);
    assert_eq!(spelt("dummies"), None);
    assert_eq!(meant("dummies"), Some("end_dummies"));
    assert_eq!(meant("same metal"), Some("equal_metal_coverage"));
    assert_eq!(meant("end dummies"), Some("end_dummies"));
    assert_eq!(meant("Dummies"), None);
    assert!(is_word("same_well") && is_geometric("same_well"));
    assert!(is_word("wiring_drop_match") && !is_geometric("wiring_drop_match"));
    assert!(!is_word("same well"));
}

#[test]
fn a_pdk_names_a_matching_rule_by_its_word() {
    assert_eq!(matching_rule_problem("same_well"), None);
    assert_eq!(
        matching_rule_problem("same well").as_deref(),
        Some(
            "names `same well`, which is no matching rule's name: a rule is named by its \
             intent's word, `same_well`"
        )
    );
    assert!(
        matching_rule_problem("no MIM above")
            .is_some_and(|problem| problem.ends_with("intent's word, `no_mim_above`"))
    );
    assert!(
        matching_rule_problem("compactness")
            .is_some_and(|problem| problem.ends_with("intent's word, `compact_placement`"))
    );
    // An electrical word, or a former name of one, is no matching rule: the
    // words are listed.
    let words: Vec<&str> = GEOMETRY.iter().map(|named| named.word).collect();
    for name in ["wiring_drop_match", "same drops", "closeness"] {
        assert_eq!(
            matching_rule_problem(name),
            Some(format!(
                "names `{name}`, which is no matching rule's name: a rule is named by its \
                 intent's word, {}",
                words.join(", ")
            ))
        );
    }
}

#[test]
fn lookups_by_property_and_number() {
    const DUMMIES: &str = geometry(Geometry::END_DUMMIES).word;
    assert_eq!(DUMMIES, "end_dummies");
    assert_eq!(
        electrical(Electrical::WIRING_DROP_MATCH).label,
        "wiring drop match"
    );
    assert_eq!(geometry_of(16).map(|n| n.word), Some("same_well"));
    assert_eq!(geometry_of(0), None);
    assert_eq!(geometry_of(19), None);
    assert_eq!(
        electrical_of(2).map(|n| n.word),
        Some("equal_coupling_per_unit")
    );
    assert_eq!(electrical_of(0), None);
}

#[test]
fn the_presets_nest_and_rank_their_intents() {
    let set = |preset: &[Geometry]| -> BTreeSet<i32> { preset.iter().map(|&g| g as i32).collect() };
    assert!(set(&MINIMAL).is_subset(&set(&MODERATE)));
    assert!(set(&MODERATE).is_subset(&set(&PRECISE)));
    assert_eq!(set(&PRECISE).len(), 18);
    assert_eq!(lowest(Geometry::SAME_WELL), 0);
    assert_eq!(lowest(Geometry::END_DUMMIES), 1);
    assert_eq!(lowest(Geometry::EQUAL_WIRING), 1);
    assert_eq!(lowest(Geometry::COMMON_CENTROID), 2);
}

#[test]
fn a_grade_is_its_nearest_preset_less_what_it_leaves_out() {
    let numbers = |preset: &[Geometry]| -> Vec<i32> { preset.iter().map(|&g| g as i32).collect() };
    assert_eq!(grade(&numbers(&MINIMAL)), "minimal");
    assert_eq!(grade(&numbers(&PRECISE)), "precise");
    assert_eq!(grade(&[]), "custom");
    // The labels of the intents left out, in the order of their numbers.
    let without_well: Vec<i32> = numbers(&MINIMAL)
        .into_iter()
        .filter(|&p| p != Geometry::SAME_WELL as i32)
        .collect();
    assert_eq!(grade(&without_well), "minimal without same well");
    let mut custom = numbers(&MINIMAL);
    custom.push(Geometry::COMMON_CENTROID as i32);
    assert_eq!(grade(&custom), "custom");
    let two_left: Vec<i32> = numbers(&PRECISE)
        .into_iter()
        .filter(|&p| {
            p != Geometry::COMMON_CENTROID as i32 && p != Geometry::COMPACT_PLACEMENT as i32
        })
        .collect();
    assert_eq!(
        grade(&two_left),
        "precise without common centroid and compact placement"
    );
    let without_mim: Vec<i32> = numbers(&MODERATE)
        .into_iter()
        .filter(|&p| p != Geometry::NO_MIM_ABOVE as i32)
        .collect();
    assert_eq!(grade(&without_mim), "moderate without no MIM above");
}
