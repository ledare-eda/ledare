//! The matching verdict held to matching_reading.py's words; its Python
//! tests hold the binding to them, and the parity probe to base's.

use super::*;
use matching_rules::DEFAULT_MAX_DIGITS;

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
            name: "M1/M2".into(),
            level: "moderate".into(),
            meets: "minimal".into(),
            rules: vec![
                rule("unit devices", true),
                Rule {
                    detail: "1 of 2 sides".into(),
                    limit: 2.0,
                    unit: "um".into(),
                    ..rule("dummies", false)
                },
                Rule {
                    inapplicable: "a capacitor".into(),
                    ..rule("current direction", true)
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn words(all: &[Bytes]) -> Vec<String> {
    all.iter()
        .map(|w| String::from_utf8(w.clone()).unwrap())
        .collect()
}

/// Each mark, in order: an unknown entry's words, or a rule's why.
fn shown(marks: &[Mark]) -> Vec<String> {
    marks
        .iter()
        .map(|mark| match mark {
            Mark::Unknown(words) => String::from_utf8(words.clone()).unwrap(),
            Mark::Known(group, rule, why) => format!(
                "known: group {group}, rule {rule}: {}",
                String::from_utf8_lossy(why)
            ),
        })
        .collect()
}

fn listed(rules: &[(&str, &str)]) -> Vec<(Bytes, Bytes)> {
    rules
        .iter()
        .map(|(r, w)| (r.as_bytes().to_vec(), w.as_bytes().to_vec()))
        .collect()
}

#[test]
fn entries_by_group_then_rule() {
    let known = rules_of(
        &listed(&[("M2/M1: dummies", "w"), ("X1:M2/M1: same metal", "x")]),
        DEFAULT_MAX_DIGITS,
    )
    .unwrap();
    assert_eq!(
        known,
        vec![
            (b"M1/M2".to_vec(), listed(&[("dummies", "w")])),
            (b"X1:M1/M2".to_vec(), listed(&[("same metal", "x")])),
        ]
    );
    assert_eq!(
        rules_of(
            &listed(&[("M1/M2: dummies", ""), ("M2/M1: dummies", "")]),
            DEFAULT_MAX_DIGITS
        ),
        Err(b"matching lists M1/M2: dummies twice".to_vec())
    );
    assert_eq!(
        rules_of(&listed(&[("M1 dummies", "")]), DEFAULT_MAX_DIGITS),
        Err(b"matching lists M1 dummies, which isn't a matched group and a rule".to_vec())
    );
}

#[test]
fn a_listed_rule_is_marked_or_named_unknown() {
    let known = vec![
        (
            b"M2/M1".to_vec(),
            listed(&[
                ("dummies", "on purpose"),
                ("same coupling", "w"),
                ("same drops", "w"),
                ("bogus", "w"),
                ("compactness", "w"),
                ("current direction", "w"),
                ("unit devices", " \x1c"),
            ]),
        ),
        (b"M7/M8".to_vec(), listed(&[("dummies", "w")])),
    ];
    let marked = mark_known(&report(), &known, DEFAULT_MAX_DIGITS);
    assert_eq!(marked.error, None);
    assert_eq!(
        shown(&marked.marks),
        [
            "M1/M2: bogus for matching, but 'bogus' is no rule of the check's (see \
             matching_rules.RULES)",
            "M1/M2: compactness for matching, which M1/M2's intents don't ask for",
            "M1/M2: current direction for matching, which doesn't apply to M1/M2: a capacitor",
            "known: group 0, rule 1: on purpose",
            "M1/M2: same coupling for matching, which the symmetry test checks: list it under \
             symmetry",
            "M1/M2: same drops for matching, which the symmetry test checks: list it under drops \
             as M1/M2",
            "M1/M2: unit devices for matching, with no reason",
            "M7/M8: dummies for matching, but M7/M8 is no matched group of pair",
        ]
    );
    // A name that `int` refuses ends the marks, after those before it.
    let refused = mark_known(
        &report(),
        &[
            (b"M1/M2".to_vec(), listed(&[("dummies", "w")])),
            (b"\xc2\xb2".to_vec(), listed(&[("dummies", "w")])),
        ],
        DEFAULT_MAX_DIGITS,
    );
    assert_eq!(shown(&refused.marks), ["known: group 0, rule 1: w"]);
    assert_eq!(
        refused.error,
        Some(
            "invalid literal for int() with base 10: '²'"
                .as_bytes()
                .to_vec()
        )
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
    taken.declined.set(b"e", Vec::new());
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
        ..rule("non-minimum size", false)
    });
    found.estimated.push(Default::default());
    found.estimated[0].estimate = "e".into();
    found.estimated[0].held = 1;
    let mut taken = Taken::default();
    taken.overridden.set(b"e", Vec::new());
    let mut given = Dict::new();
    given.set(b"", 2.0 * (1.0 + 1e-10));
    taken.figures.set(b"e", given);
    let (problems, groups) = as_taken(&found, &taken);
    assert_eq!(
        words(&problems),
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
    assert!(lines.iter().all(|l| l.chars().count() <= WIDTH));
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
    assert_eq!(keep_units("٣ um"), "٣\u{a0}um");
}

#[test]
fn the_summary_and_the_problems() {
    let mut found = report();
    found.groups[0].rules[1].known = "on purpose".into();
    assert_eq!(
        summary(&found),
        "Matching of pair on sky130A: 1 of 1 groups fall short of their level\n  M1/M2 \
         (moderate): meets minimal; dummies: 1 of 2 sides (limit 2 um), known:\n    on purpose"
    );
    assert!(problems(&found).is_empty());
    found.groups[0].rules[1].known.clear();
    assert_eq!(
        problems(&found),
        [
            "M1/M2: dummies falls short, which known_violations doesn't list for matching on \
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

/// The level met is recomputed of each rule once, the last of a rule's, as
/// a dict of them keeps it.
#[test]
fn the_level_met_is_of_a_rule_s_last() {
    let mut found = report();
    let group = &mut found.groups[0];
    group.level = "custom".into();
    group.rules = vec![
        rule("dummies", false),
        rule("dummies", true),
        Rule {
            estimate: "e".into(),
            ..rule("same metal", false)
        },
    ];
    let mut taken = Taken::default();
    taken.declined.set(b"e", Vec::new());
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
    second.rules = vec![rule("same metal", false)];
    found.groups.push(second);
    let marked = mark_known(
        &found,
        &[(b"M1/M2".to_vec(), listed(&[("same metal", "w")]))],
        DEFAULT_MAX_DIGITS,
    );
    assert_eq!(shown(&marked.marks), ["known: group 1, rule 0: w"]);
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
            "  M1/M2 (moderate): meets minimal; dummies: xxxxxxxxxxxxxxxxxxxxxxx (limit",
            "    2 um)",
        ]
    );
}
