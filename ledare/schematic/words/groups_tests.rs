// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::Enumeration;

use super::*;

#[test]
fn a_groups_word_is_its_propertys_name_in_lower_case_and_its_class_in_camel_case() {
    for group in &GROUP_WORDS {
        let name = match group.property {
            Property::Geometry(value) => value.proto_name(),
            Property::Electrical(value) => value.proto_name(),
        };
        assert_eq!(group.word, name.to_lowercase());
        let camel: String = group
            .word
            .split('_')
            .map(|part| part[..1].to_uppercase() + &part[1..])
            .collect();
        assert_eq!(group.class, camel);
        assert_eq!(GroupWord::named(group.word), Some(group));
    }
    assert_eq!(GroupWord::named("CommonCentroid"), None);
    let mut words: Vec<&str> = GROUP_WORDS.iter().map(|group| group.word).collect();
    words.sort();
    words.dedup();
    assert_eq!(words.len(), 20);
}

#[test]
fn the_eighteen_geometric_come_first() {
    let geometric: Vec<bool> = GROUP_WORDS.iter().map(GroupWord::is_geometric).collect();
    assert_eq!(
        geometric,
        [[true; GEOMETRIC].as_slice(), &[false; 20 - GEOMETRIC]].concat()
    );
    assert_eq!(GEOMETRIC, 18);
}

#[test]
fn a_group_word_states_a_group_of_its_kind() {
    let made = GROUP_WORDS[13].intent(vec!["C0".to_string(), "C1".to_string()]);
    let Intent::Group(group) = made else {
        panic!("not a group: {made:?}");
    };
    assert_eq!(group.kind, "common_centroid");
    assert_eq!(group.members, ["C0", "C1"]);
}
