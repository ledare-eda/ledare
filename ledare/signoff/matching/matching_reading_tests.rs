// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching verdict held to matching_reading.py's words, which the
//! parity probe held to base's; its Python test held the binding to them
//! until 16i-15j deleted both.

use super::*;

fn rule(name: &str, passed: bool) -> Rule {
    Rule {
        rule: name.into(),
        passed,
        ..Default::default()
    }
}

fn report() -> Report {
    Report {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        groups: vec![Group {
            name: "M1+M2".into(),
            level: "moderate".into(),
            meets: "minimal".into(),
            rules: vec![
                rule("unit_devices", true),
                Rule {
                    detail: "1 of 2 sides".into(),
                    limit: 2.0,
                    unit: "um".into(),
                    ..rule("end_dummies", false)
                },
                Rule {
                    inapplicable: "a capacitor".into(),
                    ..rule("current_direction", true)
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Each mark, in order: an unknown entry's words, or a rule's why.
fn shown(marks: &[Mark]) -> Vec<String> {
    marks
        .iter()
        .map(|mark| match mark {
            Mark::Unknown(words) => words.clone(),
            Mark::Known(group, rule, why) => format!("known: group {group}, rule {rule}: {why}"),
        })
        .collect()
}

/// What the Python raised, of `class` and `words`.
fn raised(class: &'static str, words: &str) -> Raised {
    Raised {
        class,
        words: words.to_string(),
    }
}

fn listed(rules: &[(&str, &str)]) -> Vec<(String, String)> {
    rules
        .iter()
        .map(|(r, w)| ((*r).to_string(), (*w).to_string()))
        .collect()
}

#[test]
fn entries_by_group_then_rule() {
    let known = rules_of(&listed(&[
        ("M2+M1: end_dummies", "w"),
        ("X1/M2+M1: equal_metal_coverage", "x"),
    ]))
    .unwrap();
    assert_eq!(
        known,
        vec![
            ("M1+M2".to_string(), listed(&[("end_dummies", "w")])),
            (
                "X1/M1+M2".to_string(),
                listed(&[("equal_metal_coverage", "x")])
            ),
        ]
    );
    // Two rules of one group, its members spelt in two orders that are one
    // group's name, in one bucket, in the order listed, as the Python's
    // dict of groups held them.
    assert_eq!(
        rules_of(&listed(&[
            ("M2+M1: end_dummies", "w"),
            ("M1+M2: proximity", "x")
        ]))
        .unwrap(),
        vec![(
            "M1+M2".to_string(),
            listed(&[("end_dummies", "w"), ("proximity", "x")])
        )]
    );
    assert_eq!(
        rules_of(&listed(&[
            ("M1+M2: end_dummies", ""),
            ("M2+M1: end_dummies", "")
        ])),
        Err("matching lists M1+M2: end_dummies twice".to_string())
    );
    assert_eq!(
        rules_of(&listed(&[("M1 dummies", "")])),
        Err("matching lists M1 dummies, which isn't a matched group and a rule".to_string())
    );
}

#[test]
fn a_listed_rule_is_marked_or_named_unknown() {
    let known = vec![
        (
            "M2+M1".to_string(),
            listed(&[
                ("end_dummies", "on purpose"),
                ("equal_coupling_per_unit", "w"),
                ("wiring_drop_match", "w"),
                ("bogus", "w"),
                ("compact_placement", "w"),
                ("current_direction", "w"),
                ("unit_devices", " \x1c"),
            ]),
        ),
        ("M7+M8".to_string(), listed(&[("end_dummies", "w")])),
    ];
    let marked = mark_known(&report(), &known);
    assert_eq!(
        shown(&marked),
        [
            "M1+M2: bogus for matching, but 'bogus' is no rule of the check's (see \
             matching_rules.RULES)",
            "M1+M2: compact_placement for matching, which M1+M2's intents don't ask for",
            "M1+M2: current_direction for matching, which doesn't apply to M1+M2: a capacitor",
            "known: group 0, rule 1: on purpose",
            "M1+M2: equal_coupling_per_unit for matching, which the symmetry test checks: list it under \
             symmetry",
            "M1+M2: unit_devices for matching, with no reason",
            "M1+M2: wiring_drop_match for matching, which the symmetry test checks: list it under drops \
             as M1+M2",
            "M7+M8: end_dummies for matching, but M7+M8 is no matched group of pair",
        ]
    );
    // A superscript or other non-ASCII character is plain text, not an error.
    let marked = mark_known(
        &report(),
        &[
            ("M1+M2".to_string(), listed(&[("end_dummies", "w")])),
            ("²".to_string(), listed(&[("end_dummies", "w")])),
        ],
    );
    assert_eq!(
        shown(&marked),
        [
            "known: group 0, rule 1: w",
            "²: end_dummies for matching, but ² is no matched group of pair",
        ]
    );
}

#[test]
fn a_declined_estimate_drops_its_rule_and_the_level_is_met_again() {
    let mut found = report();
    found.groups[0].rules[1].estimate = "e".into();
    found.estimated.push(Default::default());
    found.estimated[0].estimate = "e".into();
    found.estimated[0].held = 1;
    let mut taken = Taken::default();
    taken.declined.set("e", String::new());
    let (problems, groups) = as_taken(&found, &taken);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        groups,
        [Taking {
            kept: vec![0, 2],
            changes: Vec::new(),
            // Minimal's gate direction, which the group doesn't measure,
            // falls short.
            meets: Some("none".into()),
        }]
    );
}

#[test]
fn a_figure_of_the_block_s_holds_its_rule() {
    let mut found = report();
    found.groups[0].rules.push(Rule {
        estimate: "e".into(),
        value: 1.5,
        limit: 2.0,
        detail: "1.50 times".into(),
        ..rule("non_minimum_size", false)
    });
    found.estimated.push(Default::default());
    found.estimated[0].estimate = "e".into();
    found.estimated[0].held = 1;
    let mut taken = Taken::default();
    taken.overridden.set("e", String::new());
    let mut given = Dict::new();
    given.set("", 2.0 * (1.0 + 1e-10));
    taken.figures.set("e", given);
    let (problems, groups) = as_taken(&found, &taken);
    assert_eq!(
        problems,
        [
            "the target gives e's own figure, 2, on sky130A: a block overrides an estimate with a \
          figure of its own, or takes it"
        ]
    );
    assert_eq!(groups[0].kept, [0, 1, 2, 3]);
    assert_eq!(
        groups[0].changes,
        [Change {
            at: 3,
            detail: "1.50 times; held to 2 times, the block's own figure, in place of e's 2".into(),
            limit: 2.0 * (1.0 + 1e-10),
            passed: false,
        }]
    );
    assert_eq!(groups[0].meets.as_deref(), Some("none"));
}

#[test]
fn lines_wrap_as_textwrap_wraps_them() {
    let words = "word ".repeat(30);
    let filled = fill(words.trim_end());
    let lines: Vec<&str> = filled.lines().collect();
    assert_eq!(lines[0].len(), 76);
    assert!(lines[0].starts_with("  word") && lines[1].starts_with("    word"));
    assert!(lines.iter().all(|l| l.chars().count() <= 79));
    // A word longer than a line is broken where the line ends.
    let long = "x".repeat(100);
    assert_eq!(
        fill(&format!("a {long}")),
        format!("  a {}\n    {}", &long[..75], &long[75..])
    );
    // Tabs expand to columns of 8; a line's other whitespace is a space.
    assert_eq!(fill("a\tb\nc"), "  a       b c");
    // A run of Python's spaces is dropped where a line starts, but the first.
    assert_eq!(fill(" a"), "   a");
    assert_eq!(fill(""), "");
}

#[test]
fn a_number_keeps_its_unit() {
    assert_eq!(
        keep_units("1 um, 5 %, 3 m, x um"),
        "1\u{a0}um, 5\u{a0}%, 3 m, x um"
    );
    assert_eq!(keep_units("٣ um"), "٣ um");
}

#[test]
fn the_summary_and_the_problems() {
    let mut found = report();
    found.groups[0].rules[1].known = "on purpose".into();
    assert_eq!(
        summary(&found),
        "Matching of pair on sky130A: 1 of 1 groups fall short of their level\n  M1+M2 \
         (moderate): meets minimal; end_dummies: 1 of 2 sides (limit 2 um),\n    known: on purpose"
    );
    assert!(problems(&found).is_empty());
    found.groups[0].rules[1].known.clear();
    assert_eq!(
        problems(&found),
        [
            "M1+M2: end_dummies falls short, which known_violations doesn't list for matching on \
          sky130A"
        ]
    );
    found.error = "no fingers".into();
    found.untested = vec!["X2, made by b".into()];
    assert_eq!(
        problems(&found)[0],
        "no fingers",
        "an error first, then the untested cells"
    );
    assert!(
        summary(&found)
            .ends_with("\n  placed as a cell that no test of its own checks: X2, made by b")
    );
}

/// A report that the check couldn't measure fails on its error alone, one
/// problem of its lines: matching_test.py's `test_unrecognised`'s report,
/// whose error goes on to an indented line, which the test prints indented
/// as a problem's, so that only the problems themselves tell it from two.
#[test]
fn an_error_of_lines_is_one_problem() {
    let error = "shapes_9146a90d9c17: its fingers aren't the schematic's MOSFETs':\n  \
                 shapes_9146a90d9c17: MB has 1 finger in the schematic but 0 in the cell";
    let found = Report {
        cell: "shapes_9146a90d9c17".into(),
        pdk: "gf180mcuD".into(),
        error: error.into(),
        ..Default::default()
    };
    assert_eq!(problems(&found), [error]);
}

/// The level met is recomputed of each rule once, the last of a rule's, as
/// a dict of them keeps it.
#[test]
fn the_level_met_is_of_a_rule_s_last() {
    let mut found = report();
    let group = &mut found.groups[0];
    group.level = "custom".into();
    group.rules = vec![
        rule("end_dummies", false),
        rule("end_dummies", true),
        Rule {
            estimate: "e".into(),
            ..rule("equal_metal_coverage", false)
        },
    ];
    let mut taken = Taken::default();
    taken.declined.set("e", String::new());
    let (_, groups) = as_taken(&found, &taken);
    assert_eq!(groups[0].kept, [0, 1]);
    assert_eq!(groups[0].meets.as_deref(), Some("custom"));
}

/// A listed rule is marked in the last group of its name, as a dict of the
/// groups keeps it.
#[test]
fn a_rule_is_marked_in_the_last_group_of_its_name() {
    let mut found = report();
    let mut second = found.groups[0].clone();
    second.rules = vec![rule("equal_metal_coverage", false)];
    found.groups.push(second);
    let marked = mark_known(
        &found,
        &[(
            "M1+M2".to_string(),
            listed(&[("equal_metal_coverage", "w")]),
        )],
    );
    assert_eq!(shown(&marked), ["known: group 1, rule 0: w"]);
}

#[test]
fn a_space_that_ends_a_full_line_starts_none() {
    let full = "a".repeat(77);
    assert_eq!(fill(&format!("{full} b")), format!("  {full}\n    b"));
}

#[test]
fn a_number_keeps_its_unit_on_its_line() {
    let mut found = report();
    found.groups[0].rules[1].detail = "x".repeat(23);
    assert_eq!(
        summary(&found).lines().skip(1).collect::<Vec<_>>(),
        [
            "  M1+M2 (moderate): meets minimal; end_dummies: xxxxxxxxxxxxxxxxxxxxxxx (limit",
            "    2 um)",
        ]
    );
}

/// The takings set on the report as matching_reading.py's `as_taken` sets
/// them: a changed rule's detail, limit and verdict, then the rules kept,
/// in order, and the level met; a group without a recomputed level keeps
/// its own; takings of other than one a group refused, in `zip`'s words.
#[test]
fn the_takings_are_set_as_the_python_sets_them() {
    let mut found = report();
    found.groups.push(found.groups[0].clone());
    let takings = [
        Taking {
            kept: vec![1, 2],
            changes: vec![Change {
                at: 1,
                detail: "held".into(),
                limit: 3.0,
                passed: true,
            }],
            meets: Some("moderate".into()),
        },
        Taking {
            kept: vec![0, 1, 2],
            ..Taking::default()
        },
    ];
    apply_taking(&mut found, &takings).unwrap();
    let first = &found.groups[0];
    assert_eq!(
        first
            .rules
            .iter()
            .map(|r| r.rule.as_str())
            .collect::<Vec<_>>(),
        ["end_dummies", "current_direction"]
    );
    assert_eq!(
        (
            first.rules[0].detail.as_str(),
            first.rules[0].limit,
            first.rules[0].passed
        ),
        ("held", 3.0, true)
    );
    assert_eq!(first.meets, "moderate");
    assert_eq!(found.groups[1], report().groups[0]);
    let mut two = report();
    two.groups.push(two.groups[0].clone());
    assert_eq!(
        apply_taking(&mut two, &takings[..1]),
        Err(raised(
            VALUE_ERROR,
            "zip() argument 2 is shorter than argument 1"
        ))
    );
    // Its one pair taken, the second group as it was.
    assert_eq!(two.groups[0], found.groups[0]);
    assert_eq!(two.groups[1], report().groups[0]);
    let mut one = report();
    assert_eq!(
        apply_taking(&mut one, &takings),
        Err(raised(
            VALUE_ERROR,
            "zip() argument 2 is longer than argument 1"
        ))
    );
    // Its one group taken by the first taking, as zip takes the pair
    // before it finds the second taking has no group.
    assert_eq!(one.groups[0], found.groups[0]);
    assert_eq!(one.groups.len(), 1);
}

/// The marks set on the report in their order, as matching_reading.py's
/// `mark_known` sets them: a rule's why, an unknown entry appended.
#[test]
fn the_marks_are_set_in_their_order() {
    let mut found = report();
    let known = mark_known(
        &found,
        &[
            (
                "M1+M2".to_string(),
                listed(&[("end_dummies", "on purpose"), ("bogus", "w")]),
            ),
            ("M7+M8".to_string(), listed(&[("end_dummies", "w")])),
        ],
    );
    apply_known(&mut found, &known).unwrap();
    assert_eq!(found.groups[0].rules[1].known, "on purpose");
    assert_eq!(
        found.unknown,
        [
            "M1+M2: bogus for matching, but 'bogus' is no rule of the check's (see \
             matching_rules.RULES)",
            "M7+M8: end_dummies for matching, but M7+M8 is no matched group of pair",
        ]
    );
    let mut marked = report();
    let known = mark_known(
        &marked,
        &[
            ("M1+M2".to_string(), listed(&[("end_dummies", "w")])),
            ("²".to_string(), listed(&[("end_dummies", "w")])),
        ],
    );
    apply_known(&mut marked, &known).unwrap();
    assert_eq!(marked.groups[0].rules[1].known, "w");
    assert_eq!(
        marked.unknown,
        ["²: end_dummies for matching, but ² is no matched group of pair"]
    );
}

/// An index past a group's rules is refused in the words of Python's
/// IndexError, where the Python's replay raises it, what it set before it
/// left set: a change's, its group's earlier changes set and its rules not
/// replaced; a kept one's, its changes set; and the groups before it
/// taken. Takings of other than one a group are refused after every pair.
#[test]
fn an_index_past_the_rules_is_refused_where_the_python_raises() {
    let change = |at: usize| Change {
        at,
        detail: format!("changed {at}"),
        limit: 9.0,
        passed: true,
    };
    let mut found = report();
    let refused = apply_taking(
        &mut found,
        &[Taking {
            kept: vec![0],
            changes: vec![change(1), change(3)],
            meets: Some("precise".into()),
        }],
    );
    assert_eq!(refused, Err(raised(INDEX_ERROR, OUT_OF_RANGE)));
    let group = &found.groups[0];
    assert_eq!(group.rules.len(), 3, "its rules not replaced");
    assert_eq!(group.rules[1].detail, "changed 1");
    assert_eq!(group.meets, "minimal");

    let mut found = report();
    found.groups.push(found.groups[0].clone());
    let refused = apply_taking(
        &mut found,
        &[
            Taking {
                kept: vec![2, 0, 0],
                ..Taking::default()
            },
            Taking {
                kept: vec![0, 5],
                changes: vec![change(0)],
                ..Taking::default()
            },
        ],
    );
    assert_eq!(refused, Err(raised(INDEX_ERROR, OUT_OF_RANGE)));
    let rules = |at: usize| -> Vec<String> {
        found.groups[at]
            .rules
            .iter()
            .map(|r| r.rule.clone())
            .collect()
    };
    assert_eq!(
        rules(0),
        ["current_direction", "unit_devices", "unit_devices"],
        "kept twice, a rule twice"
    );
    assert_eq!(rules(1).len(), 3);
    assert_eq!(found.groups[1].rules[0].detail, "changed 0");

    // An empty group and a kept index: refused, not a panic.
    let mut found = report();
    found.groups[0].rules.clear();
    assert_eq!(
        apply_taking(
            &mut found,
            &[Taking {
                kept: vec![1],
                ..Taking::default()
            }],
        ),
        Err(raised(INDEX_ERROR, OUT_OF_RANGE))
    );

    // A mismatched count of takings: refused after the pairs are taken.
    let mut found = report();
    found.groups.push(found.groups[0].clone());
    let refused = apply_taking(
        &mut found,
        &[Taking {
            kept: vec![0],
            ..Taking::default()
        }],
    );
    assert_eq!(
        refused,
        Err(raised(
            VALUE_ERROR,
            "zip() argument 2 is shorter than argument 1"
        ))
    );
    assert_eq!(found.groups[0].rules.len(), 1, "the first pair taken");
    assert_eq!(found.groups[1].rules.len(), 3);
}

/// A mark of a group or a rule past the report's is refused in the words
/// of Python's IndexError, the marks before it set and none after it.
#[test]
fn a_mark_past_the_report_is_refused_where_the_python_raises() {
    for (group, rule) in [(1, 0), (0, 3)] {
        let mut found = report();
        let known = vec![
            Mark::Known(0, 1, "first".to_string()),
            Mark::Known(group, rule, "past".to_string()),
            Mark::Unknown("after".to_string()),
        ];
        assert_eq!(
            apply_known(&mut found, &known),
            Err(raised(INDEX_ERROR, OUT_OF_RANGE))
        );
        assert_eq!(found.groups[0].rules[1].known, "first");
        assert!(found.unknown.is_empty());
    }
}

/// An index past `isize::MAX`, which doesn't fit Python's Py_ssize_t, is
/// refused as the message's TypeError, before the range is checked, at
/// each of the four indices: a change's, a kept rule's, a mark's group's
/// and its rule's; what was set before it left set.
#[test]
fn an_index_past_a_py_ssize_t_is_a_type_error() {
    let not_an_index = || Err(raised(TYPE_ERROR, NOT_AN_INDEX));
    for huge in [1usize << 63, usize::MAX] {
        // A change's: the change before it set, the rules not replaced.
        let mut found = report();
        let refused = apply_taking(
            &mut found,
            &[Taking {
                kept: vec![0],
                changes: vec![
                    Change {
                        at: 1,
                        detail: "first".into(),
                        limit: 9.0,
                        passed: true,
                    },
                    Change {
                        at: huge,
                        detail: "huge".into(),
                        limit: 9.0,
                        passed: true,
                    },
                ],
                meets: Some("precise".into()),
            }],
        );
        assert_eq!(refused, not_an_index(), "{huge}");
        assert_eq!(found.groups[0].rules.len(), 3);
        assert_eq!(found.groups[0].rules[1].detail, "first");
        assert_eq!(found.groups[0].meets, "minimal");

        // A kept rule's, the first of the kept that fails in order: a
        // huge one before one past the rules a TypeError, after it an
        // IndexError.
        for (kept, class, words) in [
            (vec![0, huge, 7], TYPE_ERROR, NOT_AN_INDEX),
            (vec![0, 7, huge], INDEX_ERROR, OUT_OF_RANGE),
        ] {
            let mut found = report();
            found.groups.push(found.groups[0].clone());
            let refused = apply_taking(
                &mut found,
                &[
                    Taking {
                        kept: vec![2],
                        ..Taking::default()
                    },
                    Taking {
                        kept,
                        changes: vec![Change {
                            at: 0,
                            detail: "changed".into(),
                            limit: 9.0,
                            passed: true,
                        }],
                        ..Taking::default()
                    },
                ],
            );
            assert_eq!(refused, Err(raised(class, words)), "{huge}");
            assert_eq!(found.groups[0].rules.len(), 1, "the first group taken");
            assert_eq!(found.groups[1].rules.len(), 3, "not replaced");
            assert_eq!(found.groups[1].rules[0].detail, "changed");
        }

        // A mark's group's, before its rule's, and its rule's: the marks
        // before it set, none after.
        for (group, rule) in [(huge, 0), (huge, huge), (0, huge), (huge, 99)] {
            let mut found = report();
            let known = vec![
                Mark::Known(0, 0, "first".to_string()),
                Mark::Known(group, rule, "huge".to_string()),
                Mark::Unknown("after".to_string()),
            ];
            assert_eq!(
                apply_known(&mut found, &known),
                not_an_index(),
                "{group} {rule}"
            );
            assert_eq!(found.groups[0].rules[0].known, "first");
            assert!(
                found.groups[0].rules[1..]
                    .iter()
                    .all(|r| r.known.is_empty())
            );
            assert!(found.unknown.is_empty());
        }
        // A group past the report's before a huge rule: an IndexError.
        let known = vec![Mark::Known(5, huge, "w".to_string())];
        assert_eq!(
            apply_known(&mut report(), &known),
            Err(raised(INDEX_ERROR, OUT_OF_RANGE))
        );
    }
    // The most that a Py_ssize_t holds is an index past the rules alone.
    let known = vec![Mark::Known(0, isize::MAX as usize, "w".to_string())];
    assert_eq!(
        apply_known(&mut report(), &known),
        Err(raised(INDEX_ERROR, OUT_OF_RANGE))
    );
}

/// Each refusal's class and words by `python`, one case a class: an
/// IndexError, a TypeError and a ValueError, as the functions refuse them.
#[test]
fn a_refusal_gives_its_python_class_and_words() {
    let mut found = report();
    found.groups[0].rules.clear();
    let index = apply_taking(
        &mut found,
        &[Taking {
            kept: vec![0],
            ..Taking::default()
        }],
    )
    .unwrap_err();
    let huge = apply_taking(
        &mut report(),
        &[Taking {
            kept: vec![usize::MAX],
            ..Taking::default()
        }],
    )
    .unwrap_err();
    let zip = apply_taking(&mut report(), &[]).unwrap_err();
    for (raised, class, words) in [
        (index, INDEX_ERROR, OUT_OF_RANGE),
        (huge, TYPE_ERROR, NOT_AN_INDEX),
        (
            zip,
            VALUE_ERROR,
            "zip() argument 2 is shorter than argument 1",
        ),
    ] {
        assert_eq!(raised.python(), (class, words.to_string()));
        assert_eq!(raised.python(), (raised.class, raised.words.clone()));
    }
}

const ESTIMATED_SIZES: &str = "estimated_matched_sizes";

/// A moderate pair on sky130A that meets every rule of minimal and moderate
/// except `non-minimum size`, held by Ledare's estimate (2 times the least,
/// of which its L is 1.5 times) (matching_reading_test.py's `_report`).
fn moderate_report(held: i32) -> Report {
    let mut rules: Vec<Rule> = matching_rules::RULES
        .iter()
        .filter(|&&(_, rank)| rank <= 1)
        .map(|&(name, _)| rule(name, true))
        .collect();
    let size = rules
        .iter_mut()
        .find(|r| r.rule == "non_minimum_size")
        .expect("non_minimum_size");
    size.value = 1.5;
    size.limit = 2.0;
    size.passed = false;
    size.detail = "the L of M1 and M2, 0.225 um, 1.50 times the least: below 2 times".into();
    size.estimate = ESTIMATED_SIZES.into();
    let mut report = Report {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        groups: vec![Group {
            name: "M1+M2".into(),
            level: "moderate".into(),
            meets: "minimal".into(),
            rules,
            ..Default::default()
        }],
        ..Default::default()
    };
    report.estimated.push(Default::default());
    let est = &mut report.estimated[0];
    est.hazard = "matching".into();
    est.field = "sizes".into();
    est.estimate = ESTIMATED_SIZES.into();
    est.firmness = "Ledare's rough estimate".into();
    est.held = held;
    report
}

fn taken_for(declined: &[(&str, &str)], overridden: &[(&str, &str, f64)]) -> Taken {
    let mut taken = Taken::default();
    for &(name, why) in declined {
        taken.declined.set(name, why.to_string());
    }
    for &(name, why, figure) in overridden {
        taken.overridden.set(name, why.to_string());
        let mut given = Dict::new();
        given.set("", figure);
        taken.figures.set(name, given);
    }
    taken
}

#[test]
fn a_decline_drops_the_rule_and_its_level_is_met() {
    let mut found = moderate_report(1);
    let (found_problems, groups) =
        as_taken(&found, &taken_for(&[(ESTIMATED_SIZES, "a test's")], &[]));
    assert_eq!(found_problems, Vec::<String>::new());
    apply_taking(&mut found, &groups).unwrap();
    assert_eq!(found.groups.len(), 1);
    let group = &found.groups[0];
    assert!(
        group.rules.iter().all(|r| r.rule != "non_minimum_size"),
        "{:?}",
        group.rules
    );
    assert_eq!(group.meets, "moderate");
    assert_eq!(problems(&found), Vec::<String>::new());
}

#[test]
fn an_override_holds_the_rule_to_the_blocks_figure() {
    let mut found = moderate_report(1);
    let (found_problems, groups) = as_taken(
        &found,
        &taken_for(&[], &[(ESTIMATED_SIZES, "a test's", 1.5)]),
    );
    assert_eq!(found_problems, Vec::<String>::new());
    apply_taking(&mut found, &groups).unwrap();
    assert_eq!(found.groups.len(), 1);
    let group = &found.groups[0];
    assert_eq!(group.rules.len(), 13);
    let sizes: Vec<_> = group
        .rules
        .iter()
        .filter(|r| r.rule == "non_minimum_size")
        .collect();
    assert_eq!(sizes.len(), 1);
    let size = sizes[0];
    assert!(size.limit.is_finite());
    assert_eq!((size.limit, size.passed), (1.5, true));
    assert_eq!(
        size.detail,
        "the L of M1 and M2, 0.225 um, 1.50 times the least: below 2 times; held to 1.5 times, \
         the block's own figure, in place of estimated_matched_sizes's 2"
    );
    assert_eq!(group.meets, "moderate");
    let mut stricter = moderate_report(1);
    let (found_problems, groups) = as_taken(
        &stricter,
        &taken_for(&[], &[(ESTIMATED_SIZES, "a test's", 1.6)]),
    );
    assert_eq!(found_problems, Vec::<String>::new());
    apply_taking(&mut stricter, &groups).unwrap();
    assert_eq!(stricter.groups.len(), 1);
    let stricter_group = &stricter.groups[0];
    assert_eq!(stricter_group.rules.len(), 13);
    let stricter_sizes: Vec<_> = stricter_group
        .rules
        .iter()
        .filter(|r| r.rule == "non_minimum_size")
        .collect();
    assert_eq!(stricter_sizes.len(), 1);
    let size = stricter_sizes[0];
    assert!(size.limit.is_finite());
    assert_eq!((size.limit, size.passed), (1.6, false));
    assert_eq!(stricter_group.meets, "minimal");
}

#[test]
fn what_nothing_rests_on_is_refused() {
    let (found_problems, _) = as_taken(
        &moderate_report(0),
        &taken_for(&[(ESTIMATED_SIZES, "a test's")], &[]),
    );
    assert_eq!(
        found_problems,
        [
            "the target declines estimated_matched_sizes on sky130A, but the matching check held \
             nothing in the block to it: remove it"
        ]
    );
    let (found_problems, _) = as_taken(
        &moderate_report(1),
        &taken_for(&[], &[(ESTIMATED_SIZES, "a test's", 2.0)]),
    );
    assert_eq!(
        found_problems,
        [
            "the target gives estimated_matched_sizes's own figure, 2, on sky130A: a block \
             overrides an estimate with a figure of its own, or takes it"
        ]
    );
}

#[test]
fn the_rules_and_their_levels_are_held() {
    assert_eq!(matching_rules::LEVELS, ["minimal", "moderate", "precise"]);
    assert_eq!(
        matching_rules::RULES,
        [
            ("unit_devices", 0),
            ("gate_direction", 0),
            ("proximity", 0),
            ("current_direction", 1),
            ("interdigitation", 1),
            ("end_dummies", 1),
            ("equal_diffusion_lengths", 1),
            ("equal_metal_coverage", 1),
            ("common_centroid", 2),
            ("equal_second_moments", 2),
            ("compact_placement", 2),
            ("equal_well_edges", 2),
            ("no_unrelated_conductors", 2),
            ("no_mim_above", 1),
            ("non_minimum_size", 1),
            ("same_well", 0),
            ("equal_wiring", 1),
            ("same_contact_positions", 0),
        ]
    );
}

#[test]
fn a_figure_to_three_digits() {
    use buffa::Message;
    use three_digits_cases_rust_proto::ledare::ThreeDigitsCases;
    let oracle = ThreeDigitsCases::decode_from_slice(&signoff_fixtures::bytes(
        "ledare/signoff/matching",
        "three_digits_cases.binpb",
    ))
    .expect("CPython's three_digits cases decode");
    // 10 special values + 26,400 boundary/neighbour values across -320..309 +
    // 3,000 seeded random samples (matching_reading_test.py's full sweep).
    assert_eq!(oracle.cases.len(), 29_410);
    for case in &oracle.cases {
        let value = f64::from_bits(case.value_bits);
        assert_eq!(
            three_digits(value),
            case.expected,
            "{value:?} ({:#018x})",
            case.value_bits
        );
    }
    let has = |v: f64| oracle.cases.iter().any(|c| c.value_bits == v.to_bits());
    assert!(has(-0.0));
    assert!(has(f64::MAX));
    assert!(has(1.0050000000000001e-75));
    assert!(has(-5.2407074581621727e256));
}

#[test]
fn the_level_met_handles_without_and_unmeasured() {
    let all = |level: usize| -> Vec<(&str, bool)> {
        matching_rules::level_rules(level)
            .into_iter()
            .map(|r| (r, true))
            .collect()
    };
    let mut moderate_without = all(1);
    moderate_without.retain(|(r, _)| *r != "end_dummies" && *r != "equal_metal_coverage");
    assert_eq!(
        meets(
            &moderate_without,
            "moderate without end dummies and equal metal coverage",
            &[]
        ),
        "moderate without end dummies and equal metal coverage"
    );
    let mut precise_without = all(2);
    precise_without.retain(|(r, _)| !["unit_devices", "gate_direction", "proximity"].contains(r));
    assert_eq!(
        meets(
            &precise_without,
            "precise without unit devices, gate direction and proximity",
            &[]
        ),
        "precise without unit devices, gate direction and proximity"
    );
    // A level whose every measured rule the group leaves out asks for nothing
    // of it and is skipped: a moderate group without all minimal rules meets
    // "none" when a moderate rule fails, and "moderate without ..." when all
    // moderate rules pass.
    let minimal_rules = matching_rules::level_rules(0);
    let mut only_moderate = all(1);
    only_moderate.retain(|(r, _)| !minimal_rules.contains(r));
    assert_eq!(
        meets(&only_moderate, "moderate without minimal", &[]),
        "moderate without unit devices, gate direction, proximity, same well and same contact \
         positions"
    );
    only_moderate[0].1 = false;
    assert_eq!(
        meets(&only_moderate, "moderate without minimal", &[]),
        "none"
    );
    // A level whose rules are all unmeasured is met.
    assert_eq!(meets(&[], "minimal", &minimal_rules), "minimal");
    // Mixed measured and unmeasured: a custom group with an unmeasured rule and
    // a failing measured rule meets "none", not "custom".
    assert_eq!(
        meets(&[("no_mim_above", false)], "custom", &["unit_devices"]),
        "none"
    );
    assert_eq!(
        meets(&[("no_mim_above", true)], "custom", &["unit_devices"]),
        "custom"
    );
    let minimal_measured: Vec<(&str, bool)> = minimal_rules
        .iter()
        .filter(|&&r| r != "unit_devices")
        .map(|&r| (r, true))
        .collect();
    assert_eq!(
        meets(&minimal_measured, "minimal", &["unit_devices"]),
        "minimal"
    );
    let mut minimal_failing = minimal_measured;
    minimal_failing[0].1 = false;
    assert_eq!(
        meets(&minimal_failing, "minimal", &["unit_devices"]),
        "none"
    );
}

#[test]
fn a_groups_name_edge_cases() {
    for (input, expected) in [
        ("", ""),
        ("/", ""),
        ("//", "//"),
        ("///", "///"),
        ("/M2+M1", "M1+M2"),
        ("X1/X2/M2+M1", "X1/X2/M1+M2"),
        ("X1//M2+M1", "X1//M1+M2"),
        ("/X1/M2+M1", "/X1/M1+M2"),
        ("+", "+"),
        ("X1/10+9+09", "X1/09+9+10"),
        ("M10+M9+M09", "M09+M9+M10"),
        ("M٣+M2+a²", "M2+M٣+a²"),
        ("M٣+M9", "M9+M٣"),
    ] {
        assert_eq!(normal_name(input), expected, "{input:?}");
    }
    let long_sup = format!("M1+{}", "²".repeat(300));
    assert_eq!(normal_name(&long_sup), long_sup);
    let long_digits = format!("M{}+M2", "1".repeat(4301));
    assert_eq!(
        normal_name(&long_digits),
        format!("M2+M{}", "1".repeat(4301))
    );
}

#[test]
fn guideline_rules_name_guideline_declines_and_build_pasteable_entry() {
    let mut found = Report {
        cell: "charge_pump".into(),
        pdk: "gf180mcuD".into(),
        groups: vec![
            Group {
                name: "MNSN+MNSP".into(),
                level: "precise".into(),
                meets: "none".into(),
                rules: vec![
                    // Unlisted guideline via NON_MINIMUM (always guideline).
                    rule("non_minimum_size", false),
                    // Unlisted guideline via PDK's guideline_matching_rules.
                    rule("same_well", false),
                    // Unlisted non-guideline rule.
                    rule("end_dummies", false),
                    // Stale guideline listing (group meets it).
                    Rule {
                        known: "old".into(),
                        ..rule("no_mim_above", true)
                    },
                    // Stale non-guideline listing.
                    Rule {
                        known: "old".into(),
                        ..rule("common_centroid", true)
                    },
                ],
                ..Default::default()
            },
            Group {
                name: "X1/M1+M2".into(),
                level: "moderate".into(),
                meets: "none".into(),
                rules: vec![
                    // Inner guideline shortfall listed on parent.
                    Rule {
                        inner: true,
                        known: "child".into(),
                        ..rule("non_minimum_size", false)
                    },
                    // Inner unlisted guideline shortfall (excluded from paste).
                    Rule {
                        inner: true,
                        ..rule("same_well", false)
                    },
                    // Inner non-guideline shortfall listed on parent.
                    Rule {
                        inner: true,
                        known: "child".into(),
                        ..rule("end_dummies", false)
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let marks = mark_known(
        &found,
        &[(
            "M9+M10".into(),
            vec![
                ("non_minimum_size".into(), "gone".into()),
                ("same_well".into(), "gone".into()),
                ("end_dummies".into(), "gone".into()),
            ],
        )],
    );
    apply_known(&mut found, &marks).unwrap();

    let gf_guides: Vec<String> = ["no_mim_above", "same_contact_positions", "same_well"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        problems_with_guidelines(&found, &gf_guides),
        [
            "MNSN+MNSP: non_minimum_size falls short, which guideline_declines doesn't list for \
             matching on gf180mcuD",
            "MNSN+MNSP: same_well falls short, which guideline_declines doesn't list for matching \
             on gf180mcuD",
            "MNSN+MNSP: end_dummies falls short, which known_violations doesn't list for matching \
             on gf180mcuD",
            "guideline_declines lists MNSN+MNSP: no_mim_above for matching, which MNSN+MNSP \
             meets: remove it from the list",
            "known_violations lists MNSN+MNSP: common_centroid for matching, which MNSN+MNSP \
             meets: remove it from the list",
            "guideline_declines lists X1/M1+M2: non_minimum_size for matching, which falls short \
             as much in X1's cell by itself, which its block's own test checks: list it there, \
             not in this block's guideline_declines",
            "known_violations lists X1/M1+M2: end_dummies for matching, which falls short as much \
             in X1's cell by itself, which its block's own test checks: list it there, not in \
             this block's known_violations",
            "known_violations lists M9+M10: end_dummies for matching, but M9+M10 is no matched \
             group of charge_pump",
            "guideline_declines lists M9+M10: non_minimum_size for matching, but M9+M10 is no \
             matched group of charge_pump",
            "guideline_declines lists M9+M10: same_well for matching, but M9+M10 is no matched \
             group of charge_pump",
        ]
    );
    assert_eq!(
        guideline_decline_entry(&found, &gf_guides).as_deref(),
        Some(
            "matching: decline what guideline_declines doesn't list in the target's exceptions \
             file: guideline_decline { check: \"matching\" pdk: \"gf180mcuD\" target: \"<target>\" \
             why: \"<why>\" item { name: \"MNSN+MNSP: non_minimum_size\" } item { name: \
             \"MNSN+MNSP: same_well\" } }"
        )
    );

    // Without PDK guideline_matching_rules (as on sky130A), only non_minimum_size
    // is a guideline; same_well and no_mim_above name known_violations.
    let sky_problems = problems_with_guidelines(&found, &[]);
    assert!(sky_problems.iter().any(|p| p == "MNSN+MNSP: non_minimum_size falls short, which guideline_declines doesn't list for matching on gf180mcuD"));
    assert!(sky_problems.iter().any(|p| p == "MNSN+MNSP: same_well falls short, which known_violations doesn't list for matching on gf180mcuD"));
    assert_eq!(
        guideline_decline_entry(&found, &[]).as_deref(),
        Some(
            "matching: decline what guideline_declines doesn't list in the target's exceptions \
             file: guideline_decline { check: \"matching\" pdk: \"gf180mcuD\" target: \"<target>\" \
             why: \"<why>\" item { name: \"MNSN+MNSP: non_minimum_size\" } }"
        )
    );

    // Error reports emit no pasteable decline.
    found.error = "unrecognised".into();
    assert_eq!(guideline_decline_entry(&found, &gf_guides), None);
}
