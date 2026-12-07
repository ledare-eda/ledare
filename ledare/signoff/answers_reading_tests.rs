// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The answers' verdicts and words held to answers_reading.py's, which the
//! parity probe held to base's; answers_reading_test.py held the binding to
//! them until 16i-15i deleted both.

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use report_rust_proto::ledare::{
    FindingNet, FindingVia, SignoffError, StatedMatchedCuts, StatedSingleCuts,
};

use super::*;

fn deck(kind: i32, rules: &[&str]) -> DeckRules {
    DeckRules {
        deck: kind.into(),
        rules: rules.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    }
}

fn rule(name: &str, description: &str, violations: i64) -> DrcRule {
    DrcRule {
        name: name.into(),
        description: description.into(),
        violations,
        ..Default::default()
    }
}

fn drc_deck(kind: i32, rules: Vec<DrcRule>) -> DrcDeck {
    DrcDeck {
        kind: kind.into(),
        deck: "gf180mcu.drc".into(),
        rules,
        ..Default::default()
    }
}

/// A key's listed items, each with why and its pin.
type Listed<'a> = (&'a str, &'a [(&'a str, &'a str, Option<f64>)]);

fn known(entries: &[Listed<'_>]) -> Known {
    let mut found = Known::new();
    for (key, items) in entries {
        let mut all = Items::new();
        for (item, why, at_most) in *items {
            all.set(item, ((*why).to_string(), *at_most));
        }
        found.set(key, all);
    }
    found
}

#[test]
fn an_antenna_violation_s_words() {
    let violation = AntennaViolation {
        cell: "X1".into(),
        plane: "metal1".into(),
        ratio: 3439.94,
        limit: 400.0,
        figure: 8.59985,
        gate: Some(Rect {
            x0: -75,
            y0: 440,
            x1: 75,
            y1: 860,
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };
    assert_eq!(
        describe_antenna(&violation),
        "X1: a gate at (-0.075, 0.44) to (0.075, 0.86) um, 3439.94 > 400, 8.6 of its limit, by \
         metal1 at (0, 0) to (0, 0) um"
    );
}

#[test]
fn a_rule_by_the_hazard_whose_answer_claims_it() {
    let decked = [("antenna", deck(signoff_configs::KLAYOUT_DRC, &["ANT.1"]))];
    let ant = rule("ANT.1", "", 2);
    let m1 = rule("", "M1 width", 1);
    let d = drc_deck(signoff_configs::KLAYOUT_DRC, vec![]);
    let found = drc_finding(&decked, &d, &ant).unwrap();
    assert_eq!(
        (found.key, found.item, found.deck.as_str()),
        ("antenna", "ANT.1", "klayout_drc gf180mcu.drc")
    );
    assert_eq!(drc_finding(&decked, &d, &m1).unwrap().key, DRC);
    // Two answers claiming one rule, and a deck of a kind that `Deck`
    // doesn't name.
    let twice = [
        ("antenna", deck(signoff_configs::KLAYOUT_DRC, &["ANT.1"])),
        ("well_bias", deck(signoff_configs::KLAYOUT_DRC, &["ANT.1"])),
    ];
    assert_eq!(
        drc_finding(&twice, &d, &ant).unwrap_err(),
        Raised::new(
            "ValueError",
            "the answers to antenna and well_bias each claim ANT.1"
        )
    );
    assert_eq!(
        drc_finding(&decked, &drc_deck(7, vec![]), &m1).unwrap_err(),
        Raised::new("ValueError", "Enum Deck has no name defined for value 7")
    );
}

#[test]
fn drc_s_problems_by_key() {
    let decked = [(
        "antenna",
        deck(signoff_configs::KLAYOUT_DRC, &["ANT.1", "ANT.2"]),
    )];
    let report = DrcReport {
        pdk: "gf180mcuD".into(),
        violations: 4,
        decks: vec![drc_deck(
            signoff_configs::KLAYOUT_DRC,
            vec![
                rule("ANT.1", "", 1),
                rule("M1.1", "", 2),
                rule("M2.1", "", 0),
            ],
        )],
        ..Default::default()
    };
    let listed = known(&[
        (
            "drc",
            &[
                ("ANT.1", "w", None),
                ("M2.1", "w", None),
                ("X.9", "w", None),
            ],
        ),
        ("antenna", &[("ANT.2", "w", None), ("M1.1", "w", None)]),
    ]);
    let found = drc_problems(&report, &decked, &listed, &["M2.1"]).unwrap();
    assert_eq!(
        found,
        [
            (
                "drc".to_string(),
                vec![
                    "the report counts 4 violation(s), but its decks' rules 3".to_string(),
                    "known_violations lists M1.1 for antenna, but it is drc's, a rule of no hazard \
                     that a deck answers on gf180mcuD: list it under drc"
                        .to_string(),
                    "known_violations lists M2.1 for drc, which no longer fails: remove it from \
                     the list"
                        .to_string(),
                    "known_violations lists X.9 for drc, which names no rule of the decks that ran \
                     on gf180mcuD: klayout_drc gf180mcu.drc"
                        .to_string(),
                ]
            ),
            (
                "antenna".to_string(),
                vec![
                    "known_violations lists ANT.1 for drc, but it is antenna's, as gf180mcuD's \
                     answer to antenna claims it: list it under antenna"
                        .to_string(),
                    "known_violations lists ANT.2 for antenna, which no longer fails: remove it \
                     from the list"
                        .to_string(),
                ]
            ),
        ]
    );
}

#[test]
fn a_listed_key_that_no_deck_answers() {
    let report = DrcReport {
        pdk: "sky130A".into(),
        decks: vec![drc_deck(signoff_configs::MAGIC_DRC, vec![])],
        ..Default::default()
    };
    let listed = known(&[
        ("well_bias", &[("x", "w", None)]),
        ("drc", &[("y", "w", None)]),
    ]);
    let found = drc_problems(&report, &[], &listed, &[]).unwrap();
    assert_eq!(
        found[0].1,
        [
            "known_violations lists y for drc, which no deck reports on sky130A: it no longer \
          fails, or names no rule of the decks, each by its name in its deck's report (\"M1.1\") \
          or Magic's description of it, as this test prints it: remove it from the list"
        ]
    );
    assert_eq!(
        found[1].1,
        [
            "known_violations lists x for well_bias, but sky130A answers well_bias by no deck that \
          DRC's action runs, so the DRC test doesn't check it"
        ]
    );
}

#[test]
fn a_rule_s_words() {
    let listed = known(&[("antenna", &[("ANT.1", "a why", None)])]);
    assert_eq!(
        describe_drc_rule(
            "antenna",
            "ANT.1",
            &rule("ANT.1", "ANT.1 : gate ratio", 2),
            &listed
        ),
        "     2  ANT.1 : gate ratio (antenna); known: a why"
    );
    assert_eq!(
        describe_drc_rule("drc", "M1.1", &rule("M1.1", "width", -3), &listed),
        "    -3  M1.1: width"
    );
}

/// The part that lists each hazard where only `redundant_cuts` and
/// `u_shaped_diffusion` are guidelines.
fn sections(hazard: &str, _: &str) -> Section {
    Section::of(["redundant_cuts", "u_shaped_diffusion"].contains(&hazard))
}

fn finding(value: f64, limit: f64, ratio: f64) -> SignoffFinding {
    SignoffFinding {
        hazard: "tap_distance".into(),
        item: "M3".into(),
        value,
        limit,
        ratio,
        unit: "um".into(),
        ..Default::default()
    }
}

#[test]
fn a_finding_s_words_and_whether_it_falls_short() {
    let mut f = finding(7.89, 6.0, 1.315);
    f.x_um = Some(-1.18);
    f.y_um = Some(8.99);
    f.condition = "tt".into();
    f.context = "n-well 1.75 um from n-diffusion".into();
    assert_eq!(
        describe_finding(&f),
        "M3: 7.890 um, 1.31 of 6 um, at (-1.18, 8.99) um, tt; n-well 1.75 um from n-diffusion"
    );
    assert!(falls_short(&f));
    let mut least = finding(2.689, 3.0, 1.116);
    least.at_least = true;
    least.unit = "%".into();
    assert_eq!(
        describe_finding(&least),
        "M3: 2.689 %, 0.90 of at least 3 %, the figure 1.12 of it"
    );
    least.ratio = 1.0;
    assert!(falls_short(&least));
    least.may_equal = true;
    assert!(!falls_short(&least));
    let rule = finding(0.0, 0.0, 0.0);
    assert_eq!(describe_finding(&rule), "M3: breaks the rule");
    assert!(falls_short(&rule));
    assert!(!falls_short(&finding(1.0, 2.0, f64::NAN)));
}

#[test]
fn the_sign_off_problems() {
    let mut report = SignoffReport {
        pdk: "gf180mcuD".into(),
        errors: vec![SignoffError {
            hazard: "h".into(),
            reason: "r".into(),
            ..Default::default()
        }],
        findings: vec![finding(7.0, 6.0, 1.2), finding(5.0, 6.0, 0.8)],
        stated: vec![
            StatedSingleCuts {
                item: "V1".into(),
                cuts: 2,
                ..Default::default()
            },
            StatedSingleCuts {
                item: "V1".into(),
                cuts: 1,
                ..Default::default()
            },
        ],
        stated_matched_cuts: vec![StatedMatchedCuts {
            why: "w".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    report.findings[1].item = "M4".into();
    let listed = known(&[
        ("tap_distance", &[("M3", "w", Some(1.1)), ("M9", "w", None)]),
        ("redundant_cuts", &[("V1", "w", Some(2.0))]),
    ]);
    assert_eq!(
        signoff_problems(&report, &listed, &sections).unwrap(),
        [
            "h couldn't measure the cell: r",
            "matched_cuts: no_matched_enclosures (no matched device) waives no cut, as its \
             devices' cuts meet the figure without it, or are also a device's that keeps the \
             guideline, or it names none: remove it (w)",
            "redundant_cuts: V1 has 3 stated single cuts, not the 2.0 that its \
             guideline_decline pins",
            "tap_distance: M3: 7.000 um, 1.20 of 6 um, beyond the 1.1 that known_violations \
             accepts on gf180mcuD",
            "known_violations lists tap_distance's M9 on gf180mcuD, which doesn't fall short, or \
             is nothing that the check measures: remove it",
        ]
    );
}

/// A guideline's shortfalls are named as `guideline_declines` lists them,
/// by the part that the PDK's list gives the item, not by its hazard's key:
/// one that it doesn't list, one beyond its pin, and an entry that falls
/// short of nothing; a rule's of the same report, and an item that the list
/// gives a rule's basis in a guideline's check, as `known_violations` lists
/// them.
#[test]
fn a_guideline_s_problems_name_guideline_declines() {
    let mut breaks = finding(0.0, 0.0, 0.0);
    breaks.hazard = "well_bias".into();
    breaks.item = "M4".into();
    let mut its_rule = finding(0.0, 0.0, 0.0);
    its_rule.hazard = "well_bias".into();
    its_rule.item = "M5".into();
    let mut far = finding(7.23, 0.39, 18.54);
    far.hazard = "source_tap_distance".into();
    far.item = "M1".into();
    let mut few = finding(30.0, 60.0, 2.0);
    few.hazard = "tap_contacts".into();
    few.item = "n-well of MP".into();
    few.unit = "%".into();
    let mut rule = finding(7.0, 6.0, 1.2);
    rule.item = "M2".into();
    let report = SignoffReport {
        pdk: "gf180mcuD".into(),
        findings: vec![breaks, its_rule, far, few, rule],
        ..Default::default()
    };
    let listed = known(&[
        ("tap_contacts", &[("n-well of MP", "w", Some(1.5))]),
        ("well_bias", &[("M9", "w", None)]),
    ]);
    let section = |hazard: &str, item: &str| Section::of(hazard != "tap_distance" && item != "M5");
    assert_eq!(
        signoff_problems(&report, &listed, &section).unwrap(),
        [
            "well_bias: M4: breaks the rule, which guideline_declines doesn't list on gf180mcuD",
            "well_bias: M5: breaks the rule, which known_violations doesn't list on gf180mcuD",
            "source_tap_distance: M1: 7.230 um, 18.54 of 0.39 um, which guideline_declines \
             doesn't list on gf180mcuD",
            "tap_contacts: n-well of MP: 30.000 %, 2.00 of 60 %, beyond the 1.5 that \
             guideline_declines accepts on gf180mcuD",
            "tap_distance: M2: 7.000 um, 1.20 of 6 um, which known_violations doesn't list on \
             gf180mcuD",
            "guideline_declines lists well_bias's M9 on gf180mcuD, which doesn't fall short, or \
             is nothing that the check measures: remove it",
        ]
    );
}

/// The counts that an entry pins, the stated single cuts' and a counted
/// hazard's, are named by the part that lists their item: a stated cut's
/// whole entry to paste, and the pin that its entry gives.
#[test]
fn a_pinned_count_s_entry_is_its_part_s() {
    let mut us = finding(2.0, 0.0, 0.0);
    us.hazard = "u_shaped_diffusion".into();
    let report = SignoffReport {
        pdk: "p".into(),
        findings: vec![us],
        stated: vec![
            StatedSingleCuts {
                item: "V1".into(),
                cuts: 2,
                ..Default::default()
            },
            StatedSingleCuts {
                item: "V2".into(),
                cuts: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let listed = known(&[
        ("redundant_cuts", &[("V2", "w", Some(3.0))]),
        ("u_shaped_diffusion", &[("M3", "w", Some(1.0))]),
    ]);
    let rules = |_: &str, _: &str| Section::KnownViolations;
    assert_eq!(
        signoff_problems(&report, &listed, &rules).unwrap(),
        [
            "redundant_cuts: V1 has 2 stated single cuts; list them with that count in the \
             target's exceptions file: known_violation { check: \"redundant_cuts\" pdk: \"p\" \
             target: \"<target>\" why: \"<why>\" item { name: \"V1\" at_most: 2 } }",
            "redundant_cuts: V2 has 1 stated single cuts, not the 3.0 that its known_violation \
             pins",
            "u_shaped_diffusion: M3 has 2 Us, not the 1 that its known_violation pins",
        ]
    );
    let declined = signoff_problems(&report, &listed, &sections).unwrap();
    assert_eq!(
        declined[0],
        "redundant_cuts: V1 has 2 stated single cuts, which guideline_declines doesn't decline \
         on p; decline them with that count in the target's exceptions file, as the sign-off \
         judge's guideline_decline entry to paste does"
    );
}

/// An item's part is its own basis where the list gives one, else its
/// check's, as the exceptions' validation reads them.
#[test]
fn an_item_s_part_is_its_own_basis_or_its_check_s() {
    let mut entry = CheckEntry {
        key: "well_bias".into(),
        basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
        ..Default::default()
    };
    entry
        .item_basis
        .insert("M5".into(), CheckBasis::CHECK_BASIS_RULE.into());
    assert_eq!(Section::listed(&entry, "M4"), Section::GuidelineDeclines);
    assert_eq!(Section::listed(&entry, "M5"), Section::KnownViolations);
    entry.basis = CheckBasis::CHECK_BASIS_RULE.into();
    entry
        .item_basis
        .insert("M6".into(), CheckBasis::CHECK_BASIS_GUIDELINE.into());
    assert_eq!(Section::listed(&entry, "M4"), Section::KnownViolations);
    assert_eq!(Section::listed(&entry, "M6"), Section::GuidelineDeclines);
    assert_eq!(
        Section::statement(Section::GuidelineDeclines),
        "guideline_decline"
    );
    assert_eq!(
        Section::statement(Section::KnownViolations),
        "known_violation"
    );
}

/// The PDK's list's entry of `check`, a guideline's, with a figure where
/// `figure`.
fn guideline_entry(check: &str, figure: bool) -> CheckEntry {
    CheckEntry {
        key: check.into(),
        basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
        shortfall_uses_figure: figure,
        ..Default::default()
    }
}

fn of(check: &str, item: &str, value: f64, limit: f64, ratio: f64) -> SignoffFinding {
    SignoffFinding {
        hazard: check.into(),
        item: item.into(),
        value,
        limit,
        ratio,
        ..Default::default()
    }
}

fn report_of(findings: Vec<SignoffFinding>) -> SignoffReport {
    SignoffReport {
        pdk: "gf180mcuD".into(),
        findings,
        ..Default::default()
    }
}

/// A figure's bound is its ratio rounded up to two decimals, whose parsed
/// double is the ratio or above, so that pasting it can't fail: of a ratio
/// on a hundredth, that hundredth, of one whose product rounding lifts, the
/// least, and of one a hair above a hundredth, the next; none of a ratio
/// that the exceptions' validation refuses as a bound, finite and above 1.
#[test]
fn a_figure_s_bound_is_its_ratio_rounded_up() {
    for (ratio, bound) in [
        (1.315, "1.32"),
        (1.1, "1.10"),
        (1.0000001, "1.01"),
        (2.0, "2.00"),
        (1.29, "1.29"),
        (1.2900000000000003, "1.30"),
        (12.345_678, "12.35"),
        (99.999, "100.00"),
        (123_456_789.001, "123456789.01"),
        (9.999, "10.00"),
        (2e13 + 0.5, "20000000000000.50"),
        // 2^45 + 5/128: the doubles there are 1/128 apart, so 0.03 parses
        // to the one below the ratio, and 0.04 to the ratio.
        (2f64.powi(45) + 5.0 / 128.0, "35184372088832.04"),
        // 2^47 + 1/32: 0.03 parses to the ratio, 1/32 apart from either
        // neighbour.
        (2f64.powi(47) + 1.0 / 32.0, "140737488355328.03"),
        (1e300, &format!("{:.0}.00", 1e300)),
    ] {
        let given = ratio_bound(ratio).expect("a bound");
        assert_eq!(given, bound, "{ratio}");
        let parsed: f64 = given.parse().expect("a number");
        assert!(parsed >= ratio && parsed > 1.0, "{ratio}: {given}");
    }
    // Every hundredth from 1.01 to 20, and a ratio a ULP either side of it.
    for hundredths in 101..2000u32 {
        let at = f64::from(hundredths) / 100.0;
        let below = f64::from_bits(at.to_bits() - 1);
        let above = f64::from_bits(at.to_bits() + 1);
        for ratio in [below, at, above] {
            let parsed: f64 = ratio_bound(ratio).expect("a bound").parse().unwrap();
            assert!(parsed >= ratio, "{ratio}");
            assert!(parsed - ratio < 0.01 + 1e-12, "{ratio}: {parsed}");
        }
    }
    // Across the finite range, two decimals, parsing to the ratio or above
    // and no further than a hundredth, or than the next double where the
    // doubles are further apart.
    for power in [1, 10, 30, 43, 44, 45, 46, 47, 48, 52, 53, 54, 60, 100, 1000] {
        let base = 2f64.powi(power);
        for step in 1..200u64 {
            let ratio = f64::from_bits(base.to_bits() + step);
            let given = ratio_bound(ratio).expect("a bound");
            let (_, places) = given.split_once('.').expect("a point");
            assert!(
                places.len() == 2 && given.bytes().all(|b| b == b'.' || b.is_ascii_digit()),
                "{ratio}: {given}"
            );
            let parsed: f64 = given.parse().unwrap();
            let next = f64::from_bits(ratio.to_bits() + 1);
            assert!(parsed >= ratio, "{ratio}: {given}");
            assert!(parsed <= next.max(ratio + 0.010_000_1), "{ratio}: {given}");
        }
    }
    for refused in [1.0, 0.5, 0.0, -2.0, f64::NAN, f64::INFINITY] {
        assert_eq!(ratio_bound(refused), None, "{refused}");
    }
}

/// A count's bound is its decimal digits, of a whole number from 1 up to
/// 2^53, as the exceptions' validation takes an exact count.
#[test]
fn a_count_s_bound_is_its_digits() {
    assert_eq!(count_bound(2.0).as_deref(), Some("2"));
    assert_eq!(count_bound(1.0).as_deref(), Some("1"));
    assert_eq!(
        count_bound(9_007_199_254_740_992.0).as_deref(),
        Some("9007199254740992")
    );
    for refused in [0.0, 2.5, -1.0, 1.8e16, f64::NAN, f64::INFINITY] {
        assert_eq!(count_bound(refused), None, "{refused}");
    }
}

#[test]
fn a_textproto_string_escapes_its_quotes_and_backslashes() {
    assert_eq!(textproto_string("n-well of MP"), "\"n-well of MP\"");
    assert_eq!(textproto_string("a \"b\" \\c"), r#""a \"b\" \\c""#);
    assert_eq!(textproto_string("a\nb\u{1}é"), r#""a\nb\001é""#);
}

/// The entry to paste declines each of a guideline's findings that falls
/// short and that the target doesn't list, in one entry of its check, with
/// a bound as the exceptions' validation takes one: of a check that holds a
/// figure, its ratio rounded up, or a placeholder where that would be no
/// bound; of a counted check, its count; of any other, none. A rule's item,
/// one that the target lists and one that doesn't fall short aren't in it.
#[test]
fn the_entry_to_paste_declines_a_guideline_s_unlisted_findings() {
    let mut figure = guideline_entry("tap_contacts", true);
    figure
        .item_basis
        .insert("n-well of M9".into(), CheckBasis::CHECK_BASIS_RULE.into());
    let report = report_of(vec![
        of("tap_contacts", "n-well of MP", 30.0, 60.0, 2.0),
        of("tap_contacts", "substrate", 50.0, 60.0, 1.2000000000000002),
        of("tap_contacts", "n-well of M7", 59.0, 60.0, 1.017),
        of("tap_contacts", "n-well of M8", 61.0, 60.0, 0.98),
        of("tap_contacts", "n-well of M9", 30.0, 60.0, 2.0),
        of(
            "tap_contacts",
            "n-well of X1:M\"2",
            30.0,
            60.0,
            f64::INFINITY,
        ),
    ]);
    let listed = known(&[("tap_contacts", &[("n-well of M7", "w", Some(1.1))])]);
    assert_eq!(
        guideline_decline_entry(&report, &listed, &figure).as_deref(),
        Some(
            "tap_contacts: decline what guideline_declines doesn't list in the target's \
             exceptions file: guideline_decline { check: \"tap_contacts\" pdk: \"gf180mcuD\" \
             target: \"<target>\" why: \"<why>\" item { name: \"n-well of MP\" at_most: 2.00 } \
             item { name: \"substrate\" at_most: 1.21 } item { name: \"n-well of X1:M\\\"2\" \
             at_most: <at_most> } }"
        )
    );
    let report = report_of(vec![of("well_bias", "M4", 0.0, 0.0, 0.0)]);
    assert_eq!(
        guideline_decline_entry(&report, &Known::new(), &guideline_entry("well_bias", false))
            .as_deref(),
        Some(
            "well_bias: decline what guideline_declines doesn't list in the target's exceptions \
             file: guideline_decline { check: \"well_bias\" pdk: \"gf180mcuD\" target: \
             \"<target>\" why: \"<why>\" item { name: \"M4\" } }"
        )
    );
    let us = guideline_entry("u_shaped_diffusion", false);
    let report = report_of(vec![
        of("u_shaped_diffusion", "M7/MD7", 2.0, 0.0, 0.0),
        of("u_shaped_diffusion", "vss", 2.5, 0.0, 0.0),
    ]);
    assert_eq!(
        guideline_decline_entry(&report, &Known::new(), &us).as_deref(),
        Some(
            "u_shaped_diffusion: decline what guideline_declines doesn't list in the target's \
             exceptions file: guideline_decline { check: \"u_shaped_diffusion\" pdk: \
             \"gf180mcuD\" target: \"<target>\" why: \"<why>\" item { name: \"M7/MD7\" at_most: \
             2 } item { name: \"vss\" at_most: <at_most> } }"
        )
    );
}

/// A redundant cut that no statement covers fails whether or not the target
/// lists it, as a listing accepts no single cut, and says how to state it:
/// of one that the routing's vias drew, each via by its name, with the
/// block's choices that place its join; of any other, its net's single cuts.
/// No entry to paste declines it, and beside the item's stated cuts, which
/// its entry pins, it still fails (decisions/signoff.md, "The redundant
/// cuts hold every connection to two cuts ...").
#[test]
fn an_unstated_single_cut_fails_listed_or_not() {
    let mut unstated = of("redundant_cuts", "vdd: via1", 0.0, 0.0, 0.0);
    unstated.context = "a connection by one via1, between met1 and met2".into();
    let mut report = report_of(vec![unstated]);
    assert_eq!(
        signoff_problems(&report, &Known::new(), &sections).unwrap(),
        [
            "redundant_cuts: vdd: via1: breaks the rule; a connection by one via1, between met1 \
             and met2, which no statement covers; state that its net keeps single cuts \
             (`single_cuts`), or make room for a second cut"
        ]
    );
    let entry = guideline_entry("redundant_cuts", false);
    assert_eq!(
        guideline_decline_entry(&report, &Known::new(), &entry),
        None
    );
    let listed = known(&[("redundant_cuts", &[("vdd: via1", "w", Some(1.0))])]);
    let problems = typed_signoff_problems(&report, &listed, &sections).unwrap();
    assert_eq!(
        problems,
        [Problem::new(
            ProblemKind::UnstatedCuts,
            "redundant_cuts: vdd: via1: breaks the rule; a connection by one via1, between met1 \
             and met2, which guideline_declines lists on gf180mcuD, but no statement covers it, \
             and a listing accepts no single cut: state that its net keeps single cuts \
             (`single_cuts`), or make room for a second cut, then pin its stated count"
                .to_string()
        )]
    );
    let via = |name: &str, block: &str, subcell: &str| FindingVia {
        name: name.into(),
        block: block.into(),
        subcell: subcell.into(),
        net: "vdd".into(),
        ..Default::default()
    };
    report.findings[0].vias = vec![via("t_v.vdd/m2.1.via", "", "")];
    let at_join = "with `cuts = \"one\"` on the join that makes it in that layout's stick diagram \
                   (`.stk`), whose block's `:<block>_gf180mcuD_choices` gives the join by the \
                   via's name, with its place and written so";
    assert_eq!(
        signoff_problems(&report, &Known::new(), &sections).unwrap(),
        [format!(
            "redundant_cuts: vdd: via1: breaks the rule; a connection by one via1, between met1 \
             and met2, which no statement covers; the routing's via `t_v.vdd/m2.1.via` of the top \
             cell's layout drew it: state it {at_join}"
        )]
    );
    // A placed block's via, a subcell's, each by its own name, its drawing
    // said apart, a subcell's join under its def's name; and a cut that no
    // via drew, which the statement of its own net in its own drawing
    // covers: a placed block's port a, which the top cell names vdd.
    report.findings[0].vias = vec![
        via("t_v.vdd/m2.2.via", "X1", ""),
        via("t_v.vdd/m2.1.via", "", "first"),
    ];
    let unnamed = |net: &str, block: &str, subcell: &str, cuts: i32| FindingNet {
        net: net.into(),
        block: block.into(),
        subcell: subcell.into(),
        cuts,
        ..Default::default()
    };
    report.findings[0].unnamed = vec![unnamed("a", "X2", "", 1)];
    let text = &signoff_problems(&report, &Known::new(), &sections).unwrap()[0];
    assert!(
        text.ends_with(&format!(
            "which no statement covers; the routing's vias `t_v.vdd/m2.2.via` of placed block \
             X1's layout and `t_v.vdd/m2.1.via` of subcell `first` of the top cell's layout drew \
             them: state each {at_join}, a subcell's under its def's name, the last of its path; \
             its 1 single cut on `a` of placed block X2's layout, which no via of the routing \
             drew: state that `a` keeps single cuts in that drawing, by `single_cuts([\"a\"])` \
             in its stick diagram; or make room for a second cut"
        )),
        "{text}"
    );
    // Cuts that no via drew beside a via, on one net of one drawing: the
    // net's statement covers the via too, which states nothing of its own,
    // as `single_cuts` refuses a net stated both whole and at its vias; the
    // via of the other drawing keeps its own statement.
    report.findings[0].unnamed = vec![unnamed("vdd", "", "first", 2)];
    let text = &signoff_problems(&report, &Known::new(), &sections).unwrap()[0];
    assert!(
        text.ends_with(&format!(
            "which no statement covers; the routing's via `t_v.vdd/m2.2.via` of placed block \
             X1's layout drew it: state it {at_join}; its 2 single cuts on `vdd` of subcell \
             `first` of the top cell's layout, which no via of the routing drew, where the \
             routing's via `t_v.vdd/m2.1.via` drew another: state that `vdd` keeps single cuts \
             in that drawing, by `single_cuts([\"vdd\"])` in its stick diagram, which covers that \
             via too, so that it takes no statement of its own, as `single_cuts` refuses a net \
             stated both whole and at its vias; or make room for a second cut"
        )),
        "{text}"
    );
    // Two such vias, and none alone.
    report.findings[0].vias = vec![
        via("t_v.vdd/m2.1.via", "", "first"),
        via("t_v.vdd/m2.3.via", "", "first"),
    ];
    let text = &signoff_problems(&report, &Known::new(), &sections).unwrap()[0];
    assert!(
        text.ends_with(
            "which no statement covers; its 2 single cuts on `vdd` of subcell `first` of the top \
             cell's layout, which no via of the routing drew, where the routing's vias \
             `t_v.vdd/m2.1.via` and `t_v.vdd/m2.3.via` drew others: state that `vdd` keeps \
             single cuts in that drawing, by `single_cuts([\"vdd\"])` in its stick diagram, \
             which covers those vias too, so that they take no statement of their own, as \
             `single_cuts` refuses a net stated both whole and at its vias; or make room for a \
             second cut"
        ),
        "{text}"
    );
    report.findings[0].vias = vec![via("t_v.vdd/m2.2.via", "X1", "")];
    report.findings[0].unnamed.clear();
    // Beside the item's stated cut, which its entry pins.
    report.stated = vec![StatedSingleCuts {
        item: "vdd: via1".into(),
        cuts: 1,
        ..Default::default()
    }];
    let kinds: Vec<ProblemKind> = typed_signoff_problems(&report, &listed, &sections)
        .unwrap()
        .into_iter()
        .map(|p| p.kind)
        .collect();
    assert_eq!(kinds, [ProblemKind::UnstatedCuts]);
}

/// The advice for a redundant cut's finding is decided of each net where a
/// statement of it whole reaches, across every finding of the report, every
/// cut layer's: a stick diagram's drawing, a procedural layout's every
/// drawing. Where any finding has a single cut that no via drew there, every
/// finding there asks for the net's statement whole, its vias covered and
/// no `cuts` or `at` of their own, and names each statement that already
/// names a via of the net, to drop; a procedural layout's via alone is named
/// by its `at` entry, its subcell's path, `/` and its name.
#[test]
fn the_advice_is_decided_per_net_across_findings() {
    let finding = |item: &str| SignoffFinding {
        hazard: "redundant_cuts".into(),
        item: item.into(),
        ..Default::default()
    };
    let via = |name: &str, block: &str, subcell: &str, procedural: bool| FindingVia {
        name: name.into(),
        block: block.into(),
        subcell: subcell.into(),
        net: "clk".into(),
        procedural,
        ..Default::default()
    };
    let unnamed = |block: &str, subcell: &str, procedural: bool, stated: &[&str]| FindingNet {
        net: "clk".into(),
        block: block.into(),
        subcell: subcell.into(),
        cuts: 1,
        procedural,
        stated: stated.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    const REFUSES: &str = "as `single_cuts` refuses a net stated both whole and at its vias";
    // Across cut layers, in a stick diagram's drawing: an unnamed mcon on
    // clk asks for clk whole, so its routing via1 takes no `cuts`.
    let mut mcon = finding("clk: mcon");
    mcon.unnamed = vec![unnamed("", "", false, &[])];
    let mut via1 = finding("clk: via1");
    via1.vias = vec![via("t_c.clk/m2.1.via", "", "", false)];
    let report = report_of(vec![mcon, via1]);
    let whole = "state that `clk` keeps single cuts in that drawing, by `single_cuts([\"clk\"])` \
                 in its stick diagram";
    assert_eq!(
        unstated_advice(&report.findings[0], &report),
        format!(
            "its 1 single cut on `clk` of the top cell's layout, which no via of the routing \
             drew: {whole}; or make room for a second cut"
        )
    );
    let text = unstated_advice(&report.findings[1], &report);
    assert_eq!(
        text,
        format!(
            "the routing's via `t_c.clk/m2.1.via` of the top cell's layout drew it, on `clk`, \
             whose single cuts that no via drew, `clk: mcon`'s, ask for its statement whole: \
             {whole}, which covers that via too, so that it takes no statement of its own, \
             {REFUSES}; or make room for a second cut"
        )
    );
    assert!(
        !text.contains("cuts = \"one\"` on the join that makes it"),
        "{text}"
    );
    // The same net of a subcell of the stick diagram is its own drawing's:
    // a via1 there keeps its own `cuts`.
    let mut report = report;
    report.findings[1].vias = vec![via("t_c.clk/m2.1.via", "", "first", false)];
    assert!(unstated_advice(&report.findings[1], &report).starts_with(
        "the routing's via `t_c.clk/m2.1.via` of subcell `first` of the top cell's layout \
             drew it: state it with `cuts = \"one\"` on the join"
    ));
    // Statements that already name vias of the net, which a statement of
    // it whole refuses: each finding that asks for it whole names them.
    report.findings[1].vias = vec![via("t_c.clk/m2.1.via", "", "", false)];
    report.findings[0].unnamed = vec![unnamed(
        "",
        "",
        false,
        &["t_c.clk/m2.5.via", "t_c.clk/m3.2.via"],
    )];
    let drop = format!(
        "and drop the `cuts = \"one\"` on the joins of its stated vias `t_c.clk/m2.5.via` and \
         `t_c.clk/m3.2.via`, {REFUSES}"
    );
    assert_eq!(
        unstated_advice(&report.findings[0], &report),
        format!(
            "its 1 single cut on `clk` of the top cell's layout, which no via of the routing \
             drew: {whole}, {drop}; or make room for a second cut"
        )
    );
    assert!(
        unstated_advice(&report.findings[1], &report).ends_with(&format!(
            "{whole}, which covers that via too, {drop}; or make room for a second cut"
        ))
    );
    // A procedural layout's parameters state a net whole in every drawing:
    // an unnamed mcon in subcell first of placed block X1 asks for clk whole
    // there, which covers a via1 of subcell second too, and the `at` entries
    // that name vias of clk in X1's other drawings, by their paths, drop.
    let mut mcon = finding("clk: mcon");
    mcon.unnamed = vec![unnamed("X1", "first", true, &["landing2", "second/tap"])];
    let mut via1 = finding("clk: via1");
    via1.vias = vec![via("landing", "X1", "second", true)];
    let report = report_of(vec![mcon, via1]);
    let whole = "state that `clk` keeps single cuts in every drawing of placed block X1's \
                 layout, by a `single_cuts` entry of its procedural layout's parameters \
                 (`.stk.star`) whose `nets` hold `clk`, with no `at`";
    let drop = format!(
        "and drop `landing2` and `second/tap` from its parameters' `single_cuts` `at`, {REFUSES}"
    );
    assert_eq!(
        unstated_advice(&report.findings[0], &report),
        format!(
            "its 1 single cut on `clk` of subcell `first` of placed block X1's layout, which no \
             via of the routing drew: {whole}, {drop}; or make room for a second cut"
        )
    );
    assert_eq!(
        unstated_advice(&report.findings[1], &report),
        format!(
            "the routing's via `landing` of subcell `second` of placed block X1's layout drew \
             it, on `clk`, whose single cuts that no via drew, `clk: mcon`'s, ask for its \
             statement whole: {whole}, which covers that via too, {drop}; or make room for a \
             second cut"
        )
    );
    // A procedural layout's via alone is named in `at` by its subcell's
    // path, `/` and its name, which the parameters give its drawing, nested
    // or not; of the layout's own drawing, by its name.
    let mut via1 = finding("clk: via1");
    via1.vias = vec![
        via("landing", "", "first", true),
        via("tail", "", "first/inner", true),
        via("top", "", "", true),
    ];
    let report = report_of(vec![via1]);
    assert_eq!(
        unstated_advice(&report.findings[0], &report),
        "the routing's vias `landing` of subcell `first` of the top cell's layout, `tail` of \
         subcell `first/inner` of the top cell's layout and `top` of the top cell's layout drew \
         them: name each in the `at` of a `single_cuts` entry of its procedural layout's \
         parameters (`.stk.star`), its net among the entry's `nets`: `first/landing` (`clk`), \
         `first/inner/tail` (`clk`) and `top` (`clk`)"
    );
}

/// The redundant cuts' entry to paste declines each stated item that the
/// target doesn't list, a statement's or a size's, with its exact count,
/// summed over its reasons, and no finding; the stated cuts' problem names
/// their reasons, what holds a size's cut among them, and leaves the entry
/// to it.
#[test]
fn the_redundant_cuts_entry_declines_their_stated_counts() {
    let mut report = report_of(vec![of("redundant_cuts", "vdd: via1", 0.0, 0.0, 0.0)]);
    let sized = "MD3's source holds one mcon at its width: widen it for a second";
    report.stated = vec![
        StatedSingleCuts {
            item: "fn: mcon".into(),
            cuts: 1,
            why: sized.into(),
            ..Default::default()
        },
        StatedSingleCuts {
            item: "fp: mcon".into(),
            cuts: 1,
            why: "MD4's source holds one mcon at its width: widen it for a second".into(),
            ..Default::default()
        },
        StatedSingleCuts {
            item: "fn: mcon".into(),
            cuts: 2,
            why: "a bias line".into(),
            ..Default::default()
        },
    ];
    let listed = known(&[("redundant_cuts", &[("fp: mcon", "w", Some(1.0))])]);
    assert_eq!(
        guideline_decline_entry(&report, &listed, &guideline_entry("redundant_cuts", false))
            .as_deref(),
        Some(
            "redundant_cuts: decline what guideline_declines doesn't list in the target's \
             exceptions file: guideline_decline { check: \"redundant_cuts\" pdk: \"gf180mcuD\" \
             target: \"<target>\" why: \"<why>\" item { name: \"fn: mcon\" at_most: 3 } }"
        )
    );
    let problems = typed_signoff_problems(&report, &listed, &sections).unwrap();
    assert_eq!(problems[0].kind, ProblemKind::StatedCuts);
    assert_eq!(
        problems[0].text,
        format!(
            "redundant_cuts: fn: mcon has 3 stated single cuts, which guideline_declines doesn't \
             decline on gf180mcuD: {sized}; a bias line; decline them with that count in the \
             target's exceptions file, as the sign-off judge's guideline_decline entry to paste \
             does"
        )
    );
    assert_eq!(problems[0].stated, Some(("fn: mcon".to_string(), 3)));
}

/// Nothing to paste where nothing is declined: a rule's check, a guideline
/// whose findings the target lists or that fall short of nothing, and the
/// redundant cuts' unstated single cuts, which a block accepts only by
/// stating them, or by the size that sets them.
#[test]
fn no_entry_to_paste_of_what_isn_t_declined() {
    let mut rule = guideline_entry("tap_distance", true);
    rule.basis = CheckBasis::CHECK_BASIS_RULE.into();
    let far = report_of(vec![of("tap_distance", "M3", 7.0, 6.0, 1.2)]);
    assert_eq!(guideline_decline_entry(&far, &Known::new(), &rule), None);
    let few = guideline_entry("tap_contacts", true);
    let report = report_of(vec![of("tap_contacts", "substrate", 50.0, 60.0, 1.2)]);
    let listed = known(&[("tap_contacts", &[("substrate", "w", Some(1.1))])]);
    assert_eq!(guideline_decline_entry(&report, &listed, &few), None);
    let none = report_of(vec![of("tap_contacts", "substrate", 70.0, 60.0, 0.9)]);
    assert_eq!(guideline_decline_entry(&none, &Known::new(), &few), None);
    let single = report_of(vec![of("redundant_cuts", "vdd: via1", 0.0, 0.0, 0.0)]);
    assert_eq!(
        guideline_decline_entry(
            &single,
            &Known::new(),
            &guideline_entry("redundant_cuts", false)
        ),
        None
    );
}

#[test]
fn a_counted_hazard_s_pin() {
    let mut f = finding(2.5, 0.0, 0.0);
    f.hazard = "u_shaped_diffusion".into();
    let report = SignoffReport {
        findings: vec![f.clone()],
        ..Default::default()
    };
    let pinned = |at_most| {
        signoff_problems(
            &report,
            &known(&[("u_shaped_diffusion", &[("M3", "w", at_most)])]),
            &sections,
        )
    };
    // Python's round, ties to the even.
    assert_eq!(
        pinned(Some(1.0)).unwrap(),
        ["u_shaped_diffusion: M3 has 2 Us, not the 1 that its guideline_decline pins"]
    );
    assert_eq!(
        pinned(None).unwrap(),
        ["u_shaped_diffusion: M3 has 2 Us, not the none that its guideline_decline pins"]
    );
    assert_eq!(pinned(Some(2.5)).unwrap(), Vec::<String>::new());
    assert_eq!(
        pinned(Some(f64::NAN)).unwrap_err(),
        Raised::new("ValueError", "cannot convert float NaN to integer")
    );
    let report = SignoffReport {
        findings: vec![SignoffFinding {
            value: f64::INFINITY,
            ..f
        }],
        ..Default::default()
    };
    assert_eq!(
        signoff_problems(
            &report,
            &known(&[("u_shaped_diffusion", &[("M3", "w", None)])]),
            &sections,
        )
        .unwrap_err(),
        Raised::new("OverflowError", "cannot convert float infinity to integer")
    );
    assert_eq!(rounded(-0.4).unwrap(), "0");
    assert_eq!(rounded(1e20).unwrap(), "100000000000000000000");
}

fn estimate(name: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        hazard: "tap_distance".into(),
        estimate: name.into(),
        held,
        firmness: "Ledare's rough estimate".into(),
        basis: "b".into(),
        source: "s".into(),
        missing: "m".into(),
        ..Default::default()
    }
}

#[test]
fn as_the_target_takes_the_estimates() {
    let mut f = finding(7.0, 6.0, 7.0 / 6.0);
    f.estimate = "e".into();
    let mut g = finding(3.0, 6.0, 0.5);
    g.estimate = "d".into();
    let report = SignoffReport {
        pdk: "gf180mcuD".into(),
        findings: vec![f.clone(), g],
        estimated: vec![estimate("e", 1), estimate("d", 1)],
        ..Default::default()
    };
    let mut taken = Taken::default();
    taken.declined.set("d", "why".to_string());
    taken.overridden.set("e", "own".to_string());
    let mut figures = Dict::new();
    figures.set("", 7.0);
    taken.figures.set("e", figures);
    let found = as_taken(&report, &taken);
    assert_eq!(found.changes, [(0, 7.0, Some(1.0))]);
    assert_eq!(found.kept, Some(vec![0]));
    assert!(found.problems.is_empty());
    // Its own figure the estimate's, once though twice given.
    let mut same = Dict::new();
    same.set("", 6.0);
    taken.figures.set("e", same);
    let twice = SignoffReport {
        findings: vec![f.clone(), f.clone()],
        ..report.clone()
    };
    assert_eq!(
        as_taken(&twice, &taken).problems,
        [Problem::new(
            ProblemKind::OwnFigure,
            "the target gives e's own figure, 6 um, on gf180mcuD: a block overrides an estimate \
          with a figure of its own, or takes it"
                .to_owned()
        )]
    );
    // A figure of nought raises after the findings before it are held.
    let mut nought = Dict::new();
    nought.set("", 0.0);
    taken.figures.set("e", nought);
    let raised = as_taken(&twice, &taken);
    assert_eq!(raised.changes, [(0, 0.0, None)]);
    assert_eq!(raised.kept, None);
    assert_eq!(
        raised.raised,
        Some(Raised::new("ZeroDivisionError", "float division by zero"))
    );
}

/// `apply_taken` leaves the report as answers_reading.py's `as_taken`
/// leaves its message: a declined estimate's findings dropped, an
/// overridden one's held to the block's figure, its ratio to it, of a least
/// the figure's to the value; and where a division raises, the findings
/// before it held, the one that raised its limit alone, none dropped.
#[test]
fn the_report_as_taken() {
    let mut f = finding(7.0, 6.0, 7.0 / 6.0);
    f.estimate = "e".into();
    let mut g = finding(3.0, 6.0, 0.5);
    g.estimate = "d".into();
    let mut least = finding(4.0, 6.0, 1.5);
    least.estimate = "e".into();
    least.at_least = true;
    let report = SignoffReport {
        pdk: "gf180mcuD".into(),
        findings: vec![f.clone(), g, least.clone(), finding(1.0, 6.0, 1.0 / 6.0)],
        estimated: vec![estimate("e", 1), estimate("d", 1)],
        ..Default::default()
    };
    let mut taken = Taken::default();
    taken.declined.set("d", "why".to_string());
    taken.overridden.set("e", "own".to_string());
    let mut figures = Dict::new();
    figures.set("", 8.0);
    taken.figures.set("e", figures);
    let mut applied = report.clone();
    assert_eq!(apply_taken(&mut applied, &taken), Ok(Vec::new()));
    let held = |mut f: SignoffFinding, limit: f64, ratio: f64| {
        f.limit = limit;
        f.ratio = ratio;
        f
    };
    assert_eq!(
        applied.findings,
        [
            held(f.clone(), 8.0, 7.0 / 8.0),
            held(least, 8.0, 2.0),
            finding(1.0, 6.0, 1.0 / 6.0),
        ]
    );
    // Its problems are as_taken's.
    let mut figures = Dict::new();
    figures.set("", 6.0);
    taken.figures.set("e", figures);
    let mut own = report.clone();
    assert_eq!(
        apply_taken(&mut own, &taken),
        Ok(vec![
            "the target gives e's own figure, 6 um, on gf180mcuD: a block overrides an estimate \
             with a figure of its own, or takes it"
                .to_string()
        ])
    );
    // A figure of nought raises after the findings before it are held, its
    // own limit set and its ratio as it was, no finding dropped.
    let mut nought = Dict::new();
    nought.set("", 0.0);
    taken.figures.set("e", nought);
    let mut raised = SignoffReport {
        findings: vec![f.clone(), report.findings[1].clone()],
        ..report.clone()
    };
    raised.findings[0].value = 0.0;
    raised.findings[0].at_least = true;
    raised.findings.push(f.clone());
    let before = raised.clone();
    assert_eq!(
        apply_taken(&mut raised, &taken),
        Err(Raised::new("ZeroDivisionError", "float division by zero"))
    );
    assert_eq!(
        raised.findings,
        [
            held(before.findings[0].clone(), 0.0, f64::INFINITY),
            before.findings[1].clone(),
            SignoffFinding { limit: 0.0, ..f },
        ]
    );
}

#[test]
fn an_estimate_s_words() {
    let mut taken = Taken::default();
    taken.declined.set("d", "its why".to_string());
    taken.overridden.set("e", "own".to_string());
    let mut figures = Dict::new();
    figures.set("", 1.5);
    taken.figures.set("e", figures);
    assert_eq!(
        estimated(&estimate("d", 2), &taken, "um"),
        "  tap_distance: against the PDK package's rough estimate (b: s), as m; 2 held; declined: \
         its why"
    );
    assert_eq!(
        estimated(&estimate("e", 0), &taken, "\u{3000}"),
        "  tap_distance: against the PDK package's rough estimate (b: s), as m; 0 held; its own \
         figure, 1.5: own"
    );
    taken.figures = Dict::new();
    assert!(estimated(&estimate("e", 0), &taken, "um").ends_with("its own figure, none: own"));
}

#[test]
fn the_summary_by_hazard_in_the_sign_off_tool_s_order() {
    use signoff_rust_proto::ledare::{WellBias, well_bias};
    let config = SignoffToolConfig {
        well_bias: buffa::MessageField::some(WellBias {
            answer: Some(well_bias::Answer::Unchecked(Box::default())),
            source: "the manual".into(),
            guideline: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut f = finding(7.0, 6.0, 1.2);
    f.source = "DRM".into();
    let report = SignoffReport {
        cell: "c".into(),
        pdk: "p".into(),
        findings: vec![f],
        checked: vec!["well_bias".into(), "tap_distance".into()],
        unchecked: vec![report_rust_proto::ledare::UncheckedHazard {
            hazard: "aging".into(),
            reason: "r".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let listed = known(&[("tap_distance", &[("M3", "w", Some(1.5))])]);
    assert_eq!(
        signoff_summary(&report, &listed, &config, &[]),
        "Sign-off of c on p:\n  tap_distance: M3: 7.000 um, 1.20 of 6 um; known, at most 1.5: w\n    \
         (DRM)\n  well_bias: none falls short\n    (the manual, a guideline)\n  aging: unchecked: r"
    );
    assert!(
        signoff_summary(&report, &listed, &config, &["well_bias"]).contains("well_bias: declined")
    );
}

/// A rule's item is its name where it has one, its description else; and
/// a rule listed under other keys names them sorted.
#[test]
fn an_item_by_its_name_and_the_keys_that_list_it_sorted() {
    assert_eq!(drc_item(&rule("M1.1", "width", 1)), "M1.1");
    assert_eq!(drc_item(&rule("", "width", 1)), "width");
    let report = DrcReport {
        pdk: "p".into(),
        violations: 1,
        decks: vec![drc_deck(
            signoff_configs::KLAYOUT_DRC,
            vec![rule("M1.1", "", 1)],
        )],
        ..Default::default()
    };
    let decked = [
        ("zz", deck(signoff_configs::MAGIC_DRC, &[])),
        ("aa", deck(signoff_configs::MAGIC_DRC, &[])),
    ];
    let listed = known(&[
        ("zz", &[("M1.1", "w", None)]),
        ("aa", &[("M1.1", "w", None)]),
    ]);
    let found = drc_problems(&report, &decked, &listed, &[]).unwrap();
    assert!(
        found[0].1[0].starts_with("known_violations lists M1.1 for aa, zz, but it is drc's"),
        "{found:?}"
    );
}

/// A finding at its pin is within it; one past it isn't.
#[test]
fn a_ratio_at_its_pin() {
    let report = SignoffReport {
        pdk: "p".into(),
        findings: vec![finding(7.2, 6.0, 1.2)],
        ..Default::default()
    };
    let pinned = |at_most| {
        signoff_problems(
            &report,
            &known(&[("tap_distance", &[("M3", "w", Some(at_most))])]),
            &sections,
        )
        .unwrap()
    };
    assert_eq!(pinned(1.2), Vec::<String>::new());
    assert_eq!(pinned(1.19).len(), 1);
}

/// A target's own figure within a billionth of the estimate's is the
/// estimate's; and a figure that a value must exceed is held as its ratio
/// to the value.
#[test]
fn an_own_figure_close_to_the_estimate_s_and_a_least_s_ratio() {
    let mut f = finding(4.0, 6.0, 1.5);
    f.estimate = "e".into();
    f.at_least = true;
    let report = SignoffReport {
        pdk: "p".into(),
        findings: vec![f],
        estimated: vec![estimate("e", 1)],
        ..Default::default()
    };
    let mut taken = Taken::default();
    taken.overridden.set("e", "own".to_string());
    let mut figures = Dict::new();
    figures.set("", 6.0 * (1.0 + 5e-10));
    taken.figures.set("e", figures);
    let found = as_taken(&report, &taken);
    assert_eq!(found.problems.len(), 1);
    let mut figures = Dict::new();
    figures.set("", 8.0);
    taken.figures.set("e", figures);
    assert_eq!(as_taken(&report, &taken).changes, [(0, 8.0, Some(2.0))]);
}

/// A pin is its count as Python's `==` of a float and an int is: exactly,
/// past 2^53 too, where the int's float would round.
#[test]
fn a_pin_is_its_count_exactly() {
    assert!(pins(Some(3.0), 3));
    assert!(!pins(Some(9_007_199_254_740_992.0), 9_007_199_254_740_993));
    assert!(pins(Some(9_007_199_254_740_992.0), 9_007_199_254_740_992));
    assert!(!pins(Some(2.5), 2));
    assert!(!pins(Some(f64::NAN), 0));
    assert!(!pins(Some(f64::INFINITY), i64::MAX));
    assert!(!pins(None, 0));
}

/// A matched cuts' statement of one empty name is of no matched device,
/// as the names joined are empty.
#[test]
fn an_empty_device_s_name_is_none() {
    let report = SignoffReport {
        stated_matched_cuts: vec![StatedMatchedCuts {
            devices: vec![String::new()],
            why: "w".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        signoff_problems(&report, &Known::new(), &sections).unwrap()[0]
            .contains("(no matched device)")
    );
}

/// Each refusal's class and words by `python`, one case a class that the
/// crate raises: a deck's value that the enum doesn't name, a ValueError;
/// an OverflowError's and a ZeroDivisionError's words, as raised.
#[test]
fn a_refusal_gives_its_python_class_and_words() {
    let refused = deck_name(99).unwrap_err();
    assert_eq!(
        refused.python(),
        (
            "ValueError",
            "Enum Deck has no name defined for value 99".to_string()
        )
    );
    assert_eq!(refused.python(), (refused.class, refused.words.clone()));
    for (class, words) in [
        ("OverflowError", "cannot convert float infinity to integer"),
        ("ZeroDivisionError", "float division by zero"),
    ] {
        assert_eq!(
            Raised::new(class, words).python(),
            (class, words.to_string())
        );
    }
}

/// A deck's words name its kind as pdk.proto's `DeckRules.Deck` names it,
/// lower-cased, of every kind that the enum has, so that a kind added to it
/// fails here until `deck_name` names it (answers_reading_test.py held the
/// Python's words to the enum until 16i-15i deleted the binding).
#[test]
fn every_deck_is_named_as_pdk_proto_names_it() {
    use buffa::Enumeration;
    use pdk_rust_proto::ledare::deck_rules::Deck as Kind;
    assert!(!Kind::values().is_empty());
    let decked = [("antenna", deck(signoff_configs::KLAYOUT_DRC, &["ANT.1"]))];
    let m1 = rule("M1.1", "", 1);
    for kind in Kind::values() {
        assert_eq!(
            deck_name(kind.to_i32()).unwrap(),
            kind.proto_name().to_lowercase(),
            "{kind:?}"
        );
        let named = DrcDeck {
            kind: kind.to_i32().into(),
            deck: "d".into(),
            ..Default::default()
        };
        assert_eq!(
            drc_finding(&decked, &named, &m1).unwrap().deck,
            format!("{} d", kind.proto_name().to_lowercase()),
            "{kind:?}"
        );
    }
}

/// A figure of nought raises ZeroDivisionError as answers_reading.py did,
/// after the findings before it were held, their limits and ratios set to
/// the block's figures, its own limit set and its ratio as it was, and with
/// none dropped (answers_reading_test.py's case until 16i-15i).
#[test]
fn a_division_by_nought_after_the_findings_before_it() {
    let at = |item: &str, value: f64, limit: f64, ratio: f64, estimate: &str| SignoffFinding {
        hazard: "h".into(),
        item: item.into(),
        value,
        limit,
        ratio,
        estimate: estimate.into(),
        ..Default::default()
    };
    let held = |name: &str| EstimatedFigure {
        estimate: name.into(),
        held: 1,
        ..Default::default()
    };
    let figure = |value: f64| {
        let mut figures = Dict::new();
        figures.set("", value);
        figures
    };
    let mut report = SignoffReport {
        pdk: "p".into(),
        findings: vec![
            at("a", 2.0, 1.0, 2.0, "f"),
            at("b", 3.0, 1.0, 3.0, "e"),
            at("c", 0.0, 0.0, 0.0, "d"),
        ],
        estimated: vec![held("e"), held("f")],
        ..Default::default()
    };
    let mut taken = Taken::default();
    taken.declined.set("d", "why".to_string());
    taken.overridden.set("e", "own".to_string());
    taken.overridden.set("f", "own".to_string());
    taken.figures.set("e", figure(0.0));
    taken.figures.set("f", figure(4.0));
    assert_eq!(
        apply_taken(&mut report, &taken),
        Err(Raised::new("ZeroDivisionError", "float division by zero"))
    );
    let after: Vec<(&str, f64, f64)> = report
        .findings
        .iter()
        .map(|f| (f.item.as_str(), f.limit, f.ratio))
        .collect();
    assert_eq!(after, [("a", 4.0, 0.5), ("b", 0.0, 3.0), ("c", 0.0, 0.0)]);
}
