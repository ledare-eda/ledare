// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry verdict and summary and LVS's words held to reading.py's;
//! mirror_test.py holds the binding to them, and the parity probe to
//! base's.

use symmetry_report_rust_proto::ledare::{MirrorComparison, SymmetryMismatch};

use super::*;

fn rule(name: &str, shortfalls: usize) -> Rule {
    Rule {
        rule: name.into(),
        compared: 2,
        shortfalls: vec![Comparison::default(); shortfalls],
        ..Default::default()
    }
}

fn report() -> Report {
    Report {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        compared: 3,
        mismatches: vec![SymmetryMismatch {
            quantity: "capacitance between M1.d and vss".into(),
            mirror: "capacitance between M2.d and vss".into(),
            value: 1.5e-15,
            mirror_value: 1.2e-15,
            unit: "F".into(),
            ..Default::default()
        }],
        comparisons: vec![MirrorComparison {
            quantity: "resistance of M1.s".into(),
            mirror: "resistance of M2.s".into(),
            value: 10.0,
            mirror_value: 10.5,
            unit: "Ohm".into(),
            limit: 1.0,
            ..Default::default()
        }],
        groups: vec![Group {
            group: "M1+M2".into(),
            level: "moderate".into(),
            rules: vec![rule(COUPLING, 1), rule(DROPS, 0)],
            ..Default::default()
        }],
        typical_state: "typical".into(),
        ..Default::default()
    }
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

#[test]
fn a_group_s_name_keeps_its_path() {
    assert_eq!(group_name("X1/M2+M1"), "X1/M1+M2");
    assert_eq!(group_name("M10+M9"), "M9+M10");
    // An empty path is none, as `rpartition` gives it.
    assert_eq!(group_name("/M2+M1"), "M1+M2");
    assert_eq!(group_name("M1+\u{b2}"), "M1+\u{b2}");
    let long = format!("M{}+M2", "1".repeat(4301));
    assert_eq!(group_name(&long), format!("M2+M{}", "1".repeat(4301)));
}

#[test]
fn a_listing_by_parasitic_rule_and_drops() {
    let found = listing_of(
        &pairs(&[
            ("capacitance between M1.d and vss", "a"),
            ("M2+M1: equal_coupling_per_unit", "b"),
        ]),
        &pairs(&[("M2+M1", "c")]),
    )
    .unwrap();
    assert_eq!(
        found.parasitics,
        pairs(&[("capacitance between M1.d and vss", "a")])
    );
    assert_eq!(
        found.rules,
        [(
            ("M1+M2".to_string(), "equal_coupling_per_unit".to_string()),
            "b".to_string()
        )]
    );
    assert_eq!(found.drops, pairs(&[("M1+M2", "c")]));
    assert_eq!(
        listing_of(&[], &pairs(&[("M2+M1", "c"), ("M1+M2", "d")])),
        Err("drops lists M1+M2 twice".to_string())
    );
}

#[test]
fn the_parasitics_their_marks_and_stale_entries() {
    let mut marks = Vec::new();
    let found = parasitic_problems(
        &report(),
        &pairs(&[
            ("capacitance between M1.d and vss", "known"),
            ("resistance of M1.s", "x"),
            ("resistance of M2.s", "y"),
            ("nowhere", "z"),
        ]),
        &mut marks,
    );
    assert_eq!(
        marks,
        [Mark::Mismatch {
            at: 0,
            why: "known".to_string()
        }]
    );
    assert_eq!(
        found,
        [
            "known_violations lists nowhere for symmetry, which names no parasitic that the \
             check compares with its mirror image's in pair",
            "known_violations lists resistance of M1.s for symmetry, which is within its limit \
             of its mirror image's: remove it from the list",
            "known_violations lists resistance of M2.s for symmetry, the mirror image of \
             resistance of M1.s, by which the check names their comparison",
        ]
    );
}

#[test]
fn the_rules_their_marks_and_their_refusals() {
    let listed = |rule: &str| vec![(("M2+M1".to_string(), rule.to_string()), "w".to_string())];
    let mut marks = Vec::new();
    assert_eq!(
        rule_problems(&report(), &listed(COUPLING), &mut marks),
        Vec::<String>::new()
    );
    assert_eq!(
        marks,
        [Mark::Rule {
            group: 0,
            rule: 0,
            why: "w".to_string()
        }]
    );
    let refused = |rule: &str| rule_problems(&report(), &listed(rule), &mut Vec::new());
    assert_eq!(
        refused("end_dummies")[0],
        "known_violations lists M1+M2: end_dummies for symmetry, but end_dummies is a geometric rule, \
         which the matching test measures: list it under matching"
    );
    assert_eq!(
        refused("bogus")[0],
        "known_violations lists M1+M2: bogus for symmetry, but 'bogus' is no parasitic rule of \
         a group's (see mirror_rules.RULES, and matching_rules.RULES for the matching test's)"
    );
    assert_eq!(
        refused(DROPS)[0],
        "known_violations lists M1+M2: wiring_drop_match for symmetry, but the drops are a check of \
         their own: list M1+M2 under drops"
    );
    // Unlisted, the coupling falls short.
    assert_eq!(
        rule_problems(&report(), &[], &mut Vec::new()),
        [
            "M1+M2: equal_coupling_per_unit falls short, which known_violations doesn't list for symmetry on \
          sky130A"
        ]
    );
}

/// A report of `report()`'s compared group, then one of instances and one
/// of diodes, neither compared, and one with no
/// electrical intents.
fn uncompared() -> Report {
    let mut found = report();
    for (group, why) in [
        ("X1+X2", "groups of instances aren't compared yet"),
        // Its members in their declared order, which number alike.
        ("D7+D007", "groups of parts aren't compared yet"),
        ("M5+M6", ""),
    ] {
        found.groups.push(Group {
            group: group.into(),
            level: "precise".into(),
            not_checked: why.into(),
            ..Default::default()
        });
    }
    found
}

/// A group alone, under `symmetry`, beside a parasitic and a rule; listed
/// twice, by its members in another order, refused as a rule is.
#[test]
fn a_listing_by_group_alone() {
    let found = listing_of(
        &pairs(&[
            ("X2+X1", "a"),
            ("capacitance between M1.d and vss", "b"),
            ("M2+M1: equal_coupling_per_unit", "c"),
        ]),
        &[],
    )
    .unwrap();
    assert_eq!(found.groups, pairs(&[("X2+X1", "a")]));
    assert_eq!(found.parasitics.len(), 1);
    assert_eq!(found.rules.len(), 1);
    assert_eq!(
        listing_of(&pairs(&[("X2+X1", "a"), ("X1+X2", "b")]), &[]),
        Err("symmetry lists X1+X2 twice".to_string())
    );
    // Names that number alike are ordered by their bytes, so that either
    // order is one group.
    assert_eq!(
        listing_of(&pairs(&[("M7+M007", "a"), ("M007+M7", "b")]), &[]),
        Err("symmetry lists M007+M7 twice".to_string())
    );
    assert_eq!(group_name("M7+M007"), group_name("M007+M7"));
    assert_eq!(group_name("M7+M007"), "M007+M7");
    assert!(names_a_group("X1/M1+M2") && names_a_group("M1+M2"));
    assert!(!names_a_group("M1+M2: equal_coupling_per_unit") && !names_a_group("M1"));
}

/// Each group not compared, for whatever reason, fails unlisted, in the
/// report's order, and is marked where the block lists it alone, by its
/// members in any order; a listing of a group that is compared, that asks
/// for no electrical comparison, that the block hasn't, or of a placed
/// block's, is stale, by its name.
#[test]
fn the_groups_not_compared_their_marks_and_stale_entries() {
    let mut marks = Vec::new();
    assert_eq!(
        group_problems(&uncompared(), &[], &mut marks),
        [
            "X1+X2 isn't compared, which known_violations doesn't list for symmetry on sky130A: \
             groups of instances aren't compared yet; if the block accepts it unchecked, list the \
             group alone, X1+X2, under symmetry, with why",
            "D7+D007 isn't compared, which known_violations doesn't list for symmetry on \
             sky130A: groups of parts aren't compared yet; if the block accepts it unchecked, \
             list the group alone, D7+D007, \
             under symmetry, with why",
        ]
    );
    assert!(marks.is_empty());
    let listed = pairs(&[("D007+D7", "fingers"), ("X2+X1", "own blocks")]);
    assert_eq!(
        group_problems(&uncompared(), &listed, &mut marks),
        Vec::<String>::new()
    );
    assert_eq!(
        marks,
        [
            Mark::Group {
                at: 1,
                why: "own blocks".to_string()
            },
            Mark::Group {
                at: 2,
                why: "fingers".to_string()
            },
        ]
    );
    let mut marked = uncompared();
    apply(&mut marked, &marks);
    assert_eq!(marked.groups[1].known, "own blocks");
    assert!(summary(&marked).unwrap().contains(
        "  X1+X2 (precise): not compared, groups of instances aren't compared yet; known: own \
             blocks"
    ));
    // Partly listed: the other still fails.
    assert_eq!(
        group_problems(&uncompared(), &pairs(&[("X1+X2", "w")]), &mut Vec::new()).len(),
        1
    );
    let stale = pairs(&[
        ("M2+M1", "compared"),
        ("M6+M5", "no intents"),
        ("M8+M9", "gone"),
        ("X3/M1+M2", "placed"),
    ]);
    let mut marks = Vec::new();
    let found = group_problems(&report(), &stale, &mut marks);
    assert!(marks.is_empty());
    assert_eq!(
        found,
        [
            "known_violations lists M1+M2 for symmetry, which the check compares: remove it \
             from the list",
            "known_violations lists M5+M6 for symmetry, but it is no matched group of pair",
            "known_violations lists M8+M9 for symmetry, but it is no matched group of pair",
            "known_violations lists X3/M1+M2 for symmetry, a group of a placed block, whose own \
             block's symmetry test compares it",
        ]
    );
    let found = group_problems(&uncompared(), &pairs(&[("M6+M5", "w")]), &mut Vec::new());
    assert_eq!(
        found.last().map(String::as_str),
        Some(
            "known_violations lists M5+M6 for symmetry, whose intents ask for no electrical \
             comparison: remove it from the list"
        )
    );
}

/// A group's listing alone accepts no rule's failure, and a rule's listing
/// no group's omission.
#[test]
fn a_group_s_listing_and_its_rules_are_apart() {
    let mut found = uncompared();
    found.groups.truncate(2);
    // The rule's listing of the group not compared fails as it did, and
    // leaves the omission unlisted.
    let rules = vec![(("X1+X2".to_string(), COUPLING.to_string()), "w".to_string())];
    assert_eq!(
        rule_problems(&found, &rules, &mut Vec::new()),
        [
            "known_violations lists X1+X2: equal_coupling_per_unit for symmetry, which isn't \
             checked: groups of instances aren't compared yet",
            "M1+M2: equal_coupling_per_unit falls short, which known_violations doesn't list for \
             symmetry on sky130A",
        ]
    );
    assert_eq!(group_problems(&found, &[], &mut Vec::new()).len(), 1);
    // The group's listing alone leaves the compared group's shortfall
    // failing.
    let groups = pairs(&[("X1+X2", "w")]);
    assert!(group_problems(&found, &groups, &mut Vec::new()).is_empty());
    assert_eq!(rule_problems(&found, &[], &mut Vec::new()).len(), 1);
}

/// A DAC's split bit, C6 on b6 and C7_0 and C7_2 in parallel on b7, whose
/// coupling compares C6 with their element, `{C7_0+C7_2}`, as the report
/// names it; with `outside`, the coupling unchecked for a capacitor beside
/// the element; and C7_0 and C7_2 alone, one element, which compares
/// nothing.
fn split_bit(outside: bool) -> Report {
    let short = Comparison {
        net: "top".into(),
        member: "{C7_0+C7_2}".into(),
        value: 0.15,
        other: "C6".into(),
        other_value: 0.1,
        limit: 0.0306,
        unit: "fF".into(),
        member_devices: vec!["C7_0".into(), "C7_2".into()],
        other_devices: vec!["C6".into()],
        ..Default::default()
    };
    let coupling = if outside {
        Rule {
            rule: COUPLING.into(),
            not_checked: "C9 is on top and b7 too, outside the group: the capacitance between \
                          those nets is of its units as well as C7_0 and C7_2's, so it gives no \
                          coupling per unit of the group's"
                .into(),
            ..Default::default()
        }
    } else {
        Rule {
            rule: COUPLING.into(),
            compared: 1,
            worst: Some(short.clone()).into(),
            shortfalls: vec![short],
            unit_spread: 0.01,
            passive: true,
            ..Default::default()
        }
    };
    Report {
        cell: "dac".into(),
        pdk: "gf180mcuD".into(),
        groups: vec![
            Group {
                group: "C6+C7_0+C7_2".into(),
                level: "precise".into(),
                rules: vec![coupling],
                ..Default::default()
            },
            Group {
                group: "C7_0+C7_2".into(),
                level: "precise".into(),
                rules: vec![Rule {
                    rule: COUPLING.into(),
                    passive: true,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// A split bit's coupling is the whole group's rule: its shortfall, or its
/// rule unchecked for a capacitor beside an element, is listed by the
/// group's members in any order and the rule, never by an element; a
/// listing of the group alone, as when the check didn't compare it, is
/// stale; and the summary names each element by its label, and says that
/// a group of one element has nothing to compare.
#[test]
fn a_split_bit_s_coupling_is_its_whole_group_s_rule() {
    let rule = |group: &str| vec![((group.to_string(), COUPLING.to_string()), "w".to_string())];
    for outside in [false, true] {
        let mut marks = Vec::new();
        assert_eq!(
            rule_problems(&split_bit(outside), &rule("C7_2+C6+C7_0"), &mut marks),
            Vec::<String>::new()
        );
        assert_eq!(
            marks,
            [Mark::Rule {
                group: 0,
                rule: 0,
                why: "w".to_string()
            }]
        );
    }
    assert_eq!(
        rule_problems(&split_bit(false), &[], &mut Vec::new()),
        [
            "C6+C7_0+C7_2: equal_coupling_per_unit falls short, which known_violations doesn't \
          list for symmetry on gf180mcuD"
        ]
    );
    assert_eq!(
        rule_problems(&split_bit(true), &[], &mut Vec::new()),
        [
            "C6+C7_0+C7_2: equal_coupling_per_unit isn't checked, which known_violations doesn't \
          list for symmetry on gf180mcuD: C9 is on top and b7 too, outside the group: the \
          capacitance between those nets is of its units as well as C7_0 and C7_2's, so it gives \
          no coupling per unit of the group's"
        ]
    );
    // The group one element has nothing to compare, which no listing names.
    assert_eq!(
        rule_problems(&split_bit(false), &rule("C7_0+C7_2"), &mut Vec::new()),
        [
            "known_violations lists C7_0+C7_2: equal_coupling_per_unit for symmetry, which \
             C7_0+C7_2 meets: remove it from the list",
            "C6+C7_0+C7_2: equal_coupling_per_unit falls short, which known_violations doesn't \
             list for symmetry on gf180mcuD",
        ]
    );
    assert_eq!(
        group_problems(
            &split_bit(false),
            &pairs(&[("C7_2+C6+C7_0", "split")]),
            &mut Vec::new()
        ),
        [
            "known_violations lists C6+C7_0+C7_2 for symmetry, which the check compares: remove it \
          from the list"
        ]
    );
    let text = summary(&split_bit(false)).unwrap();
    for line in [
        "    equal_coupling_per_unit: falls short in 1 of 1 comparisons; the worst, \
         {C7_0+C7_2}'s other end 0.15 fF and C6's 0.1 fF per unit to top, 0.05 fF apart (limit \
         0.0306 fF); two units at least 1 % apart at one sigma (95 %)",
        "    equal_coupling_per_unit: nothing to compare, no net that the members share has two \
         elements, the members on the same two nets being one",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

/// A comparison's words name its sides and its net whole, where `describe`
/// puts them, of each kind of comparison: never a side whose label only
/// begins the words', nor another net, nor the sides swapped.
#[test]
fn a_comparison_s_words_name_its_sides_and_net_whole() {
    let compared = |member: &str, other: &str, net: &str, unit: &str| Comparison {
        net: net.into(),
        member: member.into(),
        value: 0.15,
        other: other.into(),
        other_value: 0.1,
        limit: 0.03,
        unit: unit.into(),
        ..Default::default()
    };
    for (c, passive) in [
        (compared("{C7_0+C7_2}", "C60", "top", "fF"), true),
        (compared("M1", "M2", "s", "fF"), false),
        (compared("M1", "M2", "s", "V"), false),
        (compared("R1", "R2", "", ""), true),
    ] {
        let detail = describe(&c, passive);
        assert!(
            names_sides(&detail, &c.unit, &c.member, &c.other, &c.net),
            "{detail}"
        );
        assert!(!names_sides(&detail, &c.unit, &c.other, &c.member, &c.net));
        let short: String = c.other.chars().take(c.other.len() - 1).collect();
        assert!(!names_sides(&detail, &c.unit, &c.member, &short, &c.net));
        assert!(!names_sides(&detail, &c.unit, &c.member, &c.other, "b6"));
    }
    // The other's label "C6" of words that name "C60".
    let detail = describe(&compared("{C7_0+C7_2}", "C60", "top", "fF"), true);
    assert!(!names_sides(&detail, "fF", "{C7_0+C7_2}", "C6", "top"));
    // A passive's shares name no net.
    let shares = describe(&compared("R1", "R2", "", ""), true);
    assert!(!names_sides(&shares, "", "R1", "R2", "top"));
}

#[test]
fn the_drops_opt_out_and_its_marks() {
    let mut marks = Vec::new();
    let found = drops_problems(&report(), &[], "logic", &mut marks);
    assert_eq!(
        found,
        [
            "unchecked names drops ('logic'), but the block's spec declares typical, at which the \
          check takes the drops: remove it from the target's exceptions file, or, where the \
          file's other targets keep it, narrow its entry's `target` to them"
        ]
    );
    let mut stateless = report();
    stateless.typical_state.clear();
    let mut marks = Vec::new();
    let found = drops_problems(
        &stateless,
        &pairs(&[("M2+M1", "w")]),
        "no DC state",
        &mut marks,
    );
    assert_eq!(marks, [Mark::DropsUnchecked("no DC state".to_string())]);
    assert_eq!(
        found,
        [
            "known_violations lists M1+M2 for drops, but unchecked says that the drops have nothing \
          to read"
        ]
    );
}

#[test]
fn the_summary_and_its_division_by_zero() {
    let mut found = report();
    found.mismatches.clear();
    let text = summary(&found).unwrap();
    assert!(
        text.contains(
            "  The nearest its limit, resistance of M1.s: 10 Ohm, and resistance of M2.s: 10.5 \
             Ohm, 0.5 Ohm apart (limit 1 Ohm)"
        ),
        "{text}"
    );
    assert!(text.contains(
        "Matched groups of pair on sky130A: 1 of the 1 compared fall short of their declared \
         electrical intents"
    ));
    found.comparisons[0].limit = 0.0;
    assert_eq!(summary(&found), Err(DivisionByZero));
    // A group of MOSFETs whose coupling compares nothing keeps its words;
    // a passive group's says that it has no two elements.
    let mut nothing = report();
    nothing.groups[0].rules[0] = Rule {
        rule: COUPLING.into(),
        ..Default::default()
    };
    assert!(summary(&nothing).unwrap().contains(
        "    equal_coupling_per_unit: nothing to compare, no net that the members share has two \
         that it compares"
    ));
    nothing.groups[0].rules[0].passive = true;
    assert!(summary(&nothing).unwrap().contains(
        "    equal_coupling_per_unit: nothing to compare, no net that the members share has two \
         elements, the members on the same two nets being one"
    ));
}

#[test]
fn lvs_s_words() {
    let report = LvsReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        result: "mismatch".into(),
        netlists_match: true,
        unlike_sizes: vec!["M1 w".into()],
        ..Default::default()
    };
    assert_eq!(
        lvs_lines(&report),
        (
            vec![
                "LVS of pair on sky130A: mismatch".to_string(),
                "Device sizes differ".to_string(),
                "  M1 w".to_string(),
                "See netgen's report, lvs.report in the test's outputs".to_string(),
            ],
            false
        )
    );
}

/// The extraction's warnings fail a layout that netgen matches, each with
/// where it is.
#[test]
fn lvs_s_words_of_the_extraction_s_warnings() {
    let report = LvsReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        result: "Circuits match uniquely.".into(),
        properties_match: true,
        warnings: vec![ExtractionWarning {
            text: "device missing 1 terminal".into(),
            x0_nm: -1005,
            y0_nm: 0,
            x1_nm: 150,
            y1_nm: 2000,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        lvs_lines(&report),
        (
            vec![
                "LVS of pair on sky130A: Circuits match uniquely.".to_string(),
                "The extraction warns, so what LVS compared may not be the layout as drawn:"
                    .to_string(),
                "  device missing 1 terminal, at (-1.005, 0) to (0.15, 2) um".to_string(),
                "The extraction's warnings fail LVS, whatever netgen's report says of the netlists"
                    .to_string(),
                "See netgen's report, lvs.report in the test's outputs".to_string(),
            ],
            false
        )
    );
}

/// A parasitic that differs where it is unlisted fails once, however many
/// mismatches name it; a mirror that a comparison and a mismatch share
/// names the mismatch's quantity, as the mismatches' images come last.
#[test]
fn a_parasitic_fails_once_and_a_mismatch_names_its_image() {
    let mut found = report();
    found.mismatches.push(found.mismatches[0].clone());
    found.comparisons[0].mirror = found.mismatches[0].mirror.clone();
    let mut marks = Vec::new();
    let words_of = parasitic_problems(
        &found,
        &pairs(&[("capacitance between M2.d and vss", "w")]),
        &mut marks,
    );
    assert_eq!(words_of.len(), 2, "{words_of:?}");
    assert!(words_of[0].starts_with("capacitance between M1.d and vss differs"));
    assert!(
        words_of[1].contains("the mirror image of capacitance between M1.d and vss,"),
        "{words_of:?}"
    );
}

/// A group that isn't compared has no rule measured, whatever its rules.
#[test]
fn a_group_that_isn_t_compared_has_no_rule_measured() {
    let mut found = report();
    found.groups[0].not_checked = "of instances".into();
    assert!(measured_rules(&found.groups[0]).is_empty());
    assert_eq!(measured_rules(&report().groups[0]), [0, 1]);
}

/// Of two comparisons as near their limits, the first is the nearest.
#[test]
fn the_first_of_the_nearest() {
    let mut found = report();
    found.mismatches.clear();
    let mut second = found.comparisons[0].clone();
    second.quantity = "resistance of M3.s".into();
    found.comparisons.push(second);
    let text = summary(&found).unwrap();
    assert!(
        text.contains("  The nearest its limit, resistance of M1.s:"),
        "{text}"
    );
}

/// The verdict's marks made on a report as reading.py's `_marked` makes
/// them: a parasitic's entry, a group's rule's, and the drops' opt-out, each
/// in its order, a later mark of the same field the one kept; and a mark of
/// an index that the report doesn't have, which no verdict gives, left out.
#[test]
fn the_marks_are_made_on_the_report() {
    let mut marked = report();
    apply(
        &mut marked,
        &[
            Mark::Mismatch {
                at: 0,
                why: "known".to_string(),
            },
            Mark::Rule {
                group: 0,
                rule: 1,
                why: "first".to_string(),
            },
            Mark::Rule {
                group: 0,
                rule: 1,
                why: "the drops".to_string(),
            },
            Mark::DropsUnchecked("no DC state".to_string()),
            Mark::Rule {
                group: 3,
                rule: 0,
                why: "none".to_string(),
            },
        ],
    );
    assert_eq!(marked.mismatches[0].known, "known");
    assert_eq!(marked.groups[0].rules[0].known, "");
    assert_eq!(marked.groups[0].rules[1].known, "the drops");
    assert_eq!(marked.drops_unchecked, "no DC state");
    // The verdict's own marks, made, mark the report as the Python's do.
    let mut marks = Vec::new();
    let problems = parasitic_problems(
        &report(),
        &pairs(&[("capacitance between M1.d and vss", "accepted")]),
        &mut marks,
    );
    let mut judged = report();
    apply(&mut judged, &marks);
    assert_eq!(judged.mismatches[0].known, "accepted");
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn coupling_placement_summary_reports_internal_and_port_without_gating() {
    use symmetry_report_rust_proto::ledare::CouplingPlacement;

    let mut clean = Report {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        compared: 1,
        comparisons: vec![MirrorComparison {
            quantity: "capacitance between inp and vss".into(),
            mirror: "capacitance between inn and vss".into(),
            value: 1.0,
            mirror_value: 1.0,
            unit: "fF".into(),
            limit: 0.02,
            ..Default::default()
        }],
        ..Default::default()
    };
    let without = summary(&clean).expect("summary");
    assert!(!without.contains("Coupling placement"));

    clean.coupling_placements = vec![
        CouplingPlacement {
            quantity: "coupling placement of tail to clk at M1.s".into(),
            mirror: "coupling placement of tail to clk at M2.s".into(),
            value: 10.0,
            mirror_value: 10.0,
            capacitance: 12.0,
            mirror_capacitance: 12.0,
            unit: "ohm".into(),
            ported: false,
            nets: vec!["tail".into(), "clk".into()],
            devices: vec!["M1".into()],
            mirror_nets: vec!["tail".into(), "clk".into()],
            mirror_devices: vec!["M2".into()],
            ..Default::default()
        },
        CouplingPlacement {
            quantity: "coupling placement of vdd to clk at M3.s".into(),
            mirror: "coupling placement of vdd to clk at M4.s".into(),
            value: 0.0,
            mirror_value: 4.5,
            capacitance: 6.0,
            mirror_capacitance: 6.0,
            unit: "ohm".into(),
            ported: true,
            nets: vec!["vdd".into(), "clk".into()],
            devices: vec!["M3".into()],
            mirror_nets: vec!["vdd".into(), "clk".into()],
            mirror_devices: vec!["M4".into()],
            ..Default::default()
        },
    ];
    let mut marks = Vec::new();
    assert!(parasitic_problems(&clean, &[], &mut marks).is_empty());
    let with = summary(&clean).expect("summary");
    assert!(with.contains("Coupling placement (diagnostic, 2 compared):"));
    assert!(with.contains("worst internal 0 ohm"));
    assert!(with.contains("worst port 4.5 ohm"));
}
