// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::groups::GROUP_WORDS;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Each intent's word, and an intent that its constructor makes.
fn made() -> Vec<(&'static IntentWord, Intent)> {
    let mut made: Vec<(&'static IntentWord, Intent)> = Vec::new();
    for preset in PresetWord::ALL {
        made.push((preset.word(), preset.intent(names(&["R1"]), None, None)));
    }
    for pair in PairWord::ALL {
        made.push((pair.word(), pair.intent("R1".into(), "R2".into())));
    }
    for net in NetWord::ALL {
        made.push((net.word(), net.intent("a".into())));
    }
    made.push((
        &PARASITIC_SYMMETRY,
        parasitic_symmetry(None, None, None, None),
    ));
    made.push((&AGING_CRITICAL, aging_critical("M1".into())));
    made.push((
        &FORWARD_BIASED,
        forward_biased("M1".into(), "d".into(), "why".into()),
    ));
    let ratio = Ratio::new(1, 2).expect("a ratio");
    made.push((
        &DUMMY_SWITCH,
        dummy_switch("MD".into(), "MS".into(), "a".into(), ratio),
    ));
    made
}

#[test]
fn each_intent_is_stated_by_the_word_that_makes_it() {
    let made = made();
    for (word, intent) in &made {
        assert_eq!(word_of(intent), word.word);
        assert_eq!(IntentWord::named(word.word), Some(*word));
    }
    // Every word of the table makes an intent, once.
    let words: Vec<&str> = made.iter().map(|(word, _)| word.word).collect();
    let mut table: Vec<&str> = INTENT_WORDS.iter().map(|word| word.word).collect();
    let mut sorted = words.clone();
    sorted.sort();
    table.sort();
    assert_eq!(sorted, table);
    for group in &GROUP_WORDS {
        assert_eq!(word_of(&group.intent(names(&["R1", "R2"]))), group.word);
        assert_eq!(IntentWord::named(group.word), None);
    }
}

#[test]
fn a_preset_left_without_its_keywords_is_its_own() {
    let keywords: Vec<String> = PRECISE_MATCH
        .keywords
        .iter()
        .map(Keyword::written)
        .collect();
    assert_eq!(keywords, ["electrical = None", "without = []"]);
    let Intent::MinimalMatch(own) = PresetWord::MinimalMatch.intent(names(&["R1"]), None, None)
    else {
        panic!("not a minimal match");
    };
    assert!(own.electrical.as_option().is_none());
    assert!(own.without.is_empty());
    // An empty list states no electrical intents, where one left out
    // states the preset's own.
    let Intent::PreciseMatch(none) = PresetWord::PreciseMatch.intent(
        names(&["R1"]),
        Some(Vec::new()),
        Some(names(&["end_dummies"])),
    ) else {
        panic!("not a precise match");
    };
    assert_eq!(none.electrical.as_option().map(|e| e.names.len()), Some(0));
    assert_eq!(none.without, ["end_dummies"]);
}

#[test]
fn parasitic_symmetry_left_without_its_keywords_is_its_tables_defaults() {
    let keywords: Vec<String> = PARASITIC_SYMMETRY
        .keywords
        .iter()
        .map(Keyword::written)
        .collect();
    assert_eq!(
        keywords,
        [
            "nets = []",
            "capacitance = True",
            "resistance = True",
            "exclude_capacitances = []"
        ]
    );
    let Intent::ParasiticSymmetry(symmetry) = parasitic_symmetry(None, None, None, None) else {
        panic!("not a parasitic symmetry");
    };
    assert!(symmetry.nets.is_empty());
    assert!(symmetry.capacitance);
    assert!(symmetry.resistance);
    assert!(symmetry.exclude_capacitances.is_empty());
    let Intent::ParasiticSymmetry(stated) = parasitic_symmetry(
        Some(names(&["inp"])),
        Some(false),
        Some(false),
        Some(vec![("out".into(), "vdd".into())]),
    ) else {
        panic!("not a parasitic symmetry");
    };
    assert_eq!(stated.nets, ["inp"]);
    assert!(!stated.capacitance && !stated.resistance);
    assert_eq!(
        (
            stated.exclude_capacitances[0].a.as_str(),
            stated.exclude_capacitances[0].b.as_str()
        ),
        ("out", "vdd")
    );
}

#[test]
fn a_ratio_is_as_given_but_over_0() {
    assert_eq!(Ratio::new(1, 0), None);
    let ratio = Ratio::new(2, 4).expect("a ratio");
    assert_eq!((ratio.numerator(), ratio.denominator()), (2, 4));
    let Intent::DummySwitch(dummy) = dummy_switch("MD".into(), "MS".into(), "a".into(), ratio)
    else {
        panic!("not a dummy switch");
    };
    assert_eq!((dummy.numerator, dummy.denominator), (2, 4));
}

#[test]
fn each_word_takes_what_its_table_says() {
    let taken: Vec<String> = INTENT_WORDS
        .iter()
        .map(|word| {
            let keywords: Vec<String> = word.keywords.iter().map(Keyword::written).collect();
            format!(
                "{}({})",
                word.word,
                [word.positional.join(", "), keywords.join(", ")]
                    .iter()
                    .filter(|part| !part.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })
        .collect();
    assert_eq!(
        taken,
        [
            "precise_match(members; electrical = None, without = [])",
            "moderate_match(members; electrical = None, without = [])",
            "minimal_match(members; electrical = None, without = [])",
            "symmetric(a, b)",
            "parasitic_symmetry(nets = [], capacitance = True, resistance = True, \
             exclude_capacitances = [])",
            "aging_critical(device)",
            "sensitive(net)",
            "aggressor(net)",
            "speed_critical(net)",
            "resistance_critical(net)",
            "forward_biased(device, terminal; why)",
            "mirrored(a, b)",
            "dummy_switch(dummy; switch, node, ratio)",
            "differential_pair(a, b)",
        ]
    );
}
