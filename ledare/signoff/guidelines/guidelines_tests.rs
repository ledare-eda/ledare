// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guidelines' verdict held to guidelines.py's words, which the parity
//! probe held to base's; guidelines_test.py held the binding to them until
//! 16i-15i deleted both.

use cell_rust_proto::ledare::Shape;
use drc_proto::drc::Rule;
use drc_report_rust_proto::ledare::GuidelineOrigin;
use exceptions_rust_proto::ledare::GuidelineOutput;
use report_rust_proto::ledare::{EndPadLanding, G13LineFinding, MatchedCutJudgement};

use super::*;

fn bounds(x0: i64, y0: i64, x1: i64, y1: i64) -> drc_proto::drc::Rect {
    drc_proto::drc::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn place(cell: &str, b: Option<drc_proto::drc::Rect>) -> Place {
    Place {
        cell: cell.into(),
        role: "r".into(),
        value: "v".into(),
        bounds_nm: b.into(),
        ..Default::default()
    }
}

fn violation(places: Vec<Place>) -> Violation {
    Violation {
        places,
        ..Default::default()
    }
}

fn rule(name: &str, guideline: &str, violations: Vec<Violation>) -> Rule {
    Rule {
        name: name.into(),
        guideline: guideline.into(),
        kind: RuleKind::guideline.into(),
        violations,
        ..Default::default()
    }
}

/// A report of `rules`, each finding's source the next of `sources`.
fn report(rules: Vec<Rule>, sources: &[i32]) -> DrcReport {
    let count = rules.iter().map(|r| r.violations.len()).sum::<usize>();
    DrcReport {
        cell: "top".into(),
        guidelines: rules,
        guideline_findings: count as i64,
        guideline_origins: sources
            .iter()
            .map(|&s| GuidelineOrigin {
                source: s.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn cut(layer: &str, r: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: "n".into(),
        rect: Some(r).into(),
        ..Default::default()
    }
}

/// A pad's end of `cell` at the cut (0, 0, 10, 10) on via1 and m1.
fn end(cell: &str, scope: &str) -> EndPadFinding {
    EndPadFinding {
        cell: cell.into(),
        cut: Some(cut("via1", rect(0, 0, 10, 10))).into(),
        metal: "m1".into(),
        scope: scope.into(),
        ..Default::default()
    }
}

/// A DMF.5 marker on via1 and m1 at (0, 0, 10, 10), within a nanometre.
fn pad_marker() -> Violation {
    violation(vec![place("top", Some(bounds(-1, 0, 10, 11)))])
}

fn pad_finding(v: &Violation, source: Source) -> Finding<'_> {
    Finding {
        output: "DMF.5_Via1_Metal1",
        violation: v,
        source: source.into(),
    }
}

#[test]
fn grouped_by_guideline_in_the_order_first_given() {
    let found = report(
        vec![
            rule(
                "A_Metal1",
                "DFM.2",
                vec![violation(vec![]), violation(vec![])],
            ),
            rule("B", "G4", vec![violation(vec![])]),
            rule("A_Metal2", "DFM.2", vec![violation(vec![])]),
        ],
        &[2, 1, 0, 5],
    );
    let grouped = grouped_at(&found).unwrap();
    assert_eq!(
        grouped,
        [
            (
                "DFM.2",
                vec![
                    At {
                        output: 0,
                        violation: 0,
                        source: Source::BLOCK.into()
                    },
                    At {
                        output: 0,
                        violation: 1,
                        source: Source::GENERATED.into()
                    },
                    At {
                        output: 2,
                        violation: 0,
                        source: EnumValue::Unknown(5)
                    },
                ]
            ),
            (
                "G4",
                vec![At {
                    output: 1,
                    violation: 0,
                    source: Source::UNKNOWN.into()
                }]
            ),
        ]
    );
}

#[test]
fn a_report_that_doesn_t_count_its_findings_is_refused() {
    let one = || report(vec![rule("A", "G4", vec![violation(vec![])])], &[1]);
    let mut not_a_guideline = one();
    not_a_guideline.guidelines[0].kind = 0.into();
    assert_eq!(
        grouped_at(&not_a_guideline).unwrap_err(),
        "A is not a guideline output"
    );
    let mut no_id = one();
    no_id.guidelines[0].guideline.clear();
    assert_eq!(grouped_at(&no_id).unwrap_err(), "A names no guideline ID");
    let mut short = one();
    short.guideline_origins.clear();
    assert_eq!(
        grouped_at(&short).unwrap_err(),
        "guideline origins are shorter than findings"
    );
    let mut long = one();
    long.guideline_origins.push(GuidelineOrigin::default());
    assert_eq!(
        grouped_at(&long).unwrap_err(),
        "guideline origins are longer than findings"
    );
    let mut miscounted = one();
    miscounted.guideline_findings = 2;
    assert_eq!(
        grouped_at(&miscounted).unwrap_err(),
        "guideline count differs from its output markers"
    );
}

#[test]
fn counts_and_places() {
    let (a, b) = (
        violation(vec![place("z", None), place("a", None)]),
        violation(vec![place("m", None)]),
    );
    let findings = [
        Finding {
            output: "O2",
            violation: &a,
            source: Source::UNKNOWN.into(),
        },
        Finding {
            output: "O1",
            violation: &b,
            source: Source::UNKNOWN.into(),
        },
        Finding {
            output: "O2",
            violation: &b,
            source: Source::UNKNOWN.into(),
        },
    ];
    assert_eq!(output_counts(&findings), [("O2", 2), ("O1", 1)]);
    assert_eq!(
        places(&findings),
        "O1: m r v; O2: a r v; O2: m r v; O2: z r v"
    );
}

#[test]
fn a_width_is_stated_where_every_drawing_that_meets_it_states_it() {
    let v = violation(vec![
        place("top", None),
        place("top", Some(bounds(0, 0, 10, 2))),
    ]);
    let f = Finding {
        output: "DFM.2_Metal2",
        violation: &v,
        source: Source::BLOCK.into(),
    };
    let line = |scope: &str, why: &str| StatedLeastWidth {
        cell: "top".into(),
        layer: "m2".into(),
        line: Some(rect(5, 1, 20, 3)).into(),
        why: why.into(),
        scope: scope.into(),
        ..Default::default()
    };
    let mut signoff = SignoffReport {
        stated_least_widths: vec![line("a", "narrow")],
        ..Default::default()
    };
    assert_eq!(stated_width_why(&f, Some(&signoff)), "narrow");
    assert_eq!(stated_width_why(&f, None), "");
    // A drawing's line that meets it unstated, where none of that
    // drawing's that meets it is stated.
    signoff.unstated_least_widths = vec![line("b", "")];
    assert_eq!(stated_width_why(&f, Some(&signoff)), "");
    signoff.unstated_least_widths = vec![line("a", "")];
    assert_eq!(stated_width_why(&f, Some(&signoff)), "narrow");
    // Lines that only touch share no area, and another layer's is none.
    signoff.stated_least_widths[0].line = Some(rect(10, 1, 20, 3)).into();
    assert_eq!(stated_width_why(&f, Some(&signoff)), "");
    signoff.stated_least_widths = vec![StatedLeastWidth {
        layer: "m1".into(),
        ..line("a", "x")
    }];
    assert_eq!(stated_width_why(&f, Some(&signoff)), "");
}

#[test]
fn an_end_s_reasons() {
    let v = pad_marker();
    let f = pad_finding(&v, Source::GENERATED);
    // A blocker that the pass measured.
    let mut blocked = end("top", "a");
    blocked.status = EndPadStatus::END_PAD_BLOCKED.into();
    blocked.why = "no room".into();
    let mut signoff = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "no room");
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "");
    // A drawn or covered end is no end that the marker is of.
    signoff.end_pads[0].status = EndPadStatus::END_PAD_DRAWN.into();
    signoff.end_pads[0].why.clear();
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    signoff.end_pads[0].status = EndPadStatus::END_PAD_ALREADY_COVERED.into();
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    // A statement of the drawing that draws it, the cut's.
    signoff.end_pads[0].status = EndPadStatus::END_PAD_STATUS_UNSPECIFIED.into();
    signoff.stated_no_end_pads = vec![StatedNoEndPad {
        cell: "top".into(),
        metal: "m1".into(),
        cut: Some(cut("via1", rect(0, 0, 10, 10))).into(),
        why: "kept short".into(),
        scope: "a".into(),
        ..Default::default()
    }];
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "kept short");
    // A stated reason is no measured blocker.
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    // An end that another drawing's metal draws, which states nothing,
    // says no reason: none is stated, and none measured.
    signoff.end_pad_landings = vec![EndPadLanding {
        cell: "top".into(),
        cut: Some(cut("via1", rect(0, 0, 10, 10))).into(),
        metal: "m1".into(),
        scope: "b".into(),
        ..Default::default()
    }];
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "");
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    // The drawing's own outcome's statement explains it.
    signoff.end_pads.push(EndPadFinding {
        status: EndPadStatus::END_PAD_STATED_NO_END_PADS.into(),
        why: "own".into(),
        ..end("top", "b")
    });
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "own");
    signoff.end_pad_landings[0].scope = "a".into();
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "kept short");
    // A statement on another layer explains nothing.
    let other = Finding {
        output: "DMF.5_Via2_Metal1",
        ..f
    };
    assert_eq!(stated_pad_why(&other, Some(&signoff)), "");
}

#[test]
fn a_fill_kept_out_by_a_statement() {
    let v = pad_marker();
    let f = pad_finding(&v, Source::GENERATED);
    let mut kept = end("top", "a");
    kept.status = EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL.into();
    kept.why = "the notch stays".into();
    let signoff = SignoffReport {
        end_pads: vec![kept],
        ..Default::default()
    };
    assert_eq!(stated_fill_why(&f, Some(&signoff)), "the notch stays");
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
}

#[test]
fn ends_that_no_marker_flags() {
    let v = pad_marker();
    let f = pad_finding(&v, Source::GENERATED);
    let mut far = end("top", "a");
    far.cut = Some(cut("via1", rect(50, 50, 60, 60))).into();
    let mut drawn = end("top", "a");
    drawn.status = EndPadStatus::END_PAD_DRAWN.into();
    // An end that the pass found already covered needs no marker.
    let mut covered = end("top", "a");
    covered.status = EndPadStatus::END_PAD_ALREADY_COVERED.into();
    // An unrecognized wire status counts as padless and fails closed.
    let mut unknown = end("top", "a");
    unknown.cut = Some(cut("via1", rect(90, 90, 100, 100))).into();
    unknown.status = EnumValue::Unknown(99);
    let signoff = SignoffReport {
        end_pads: vec![
            end("top", "a"),
            far,
            drawn,
            end("sub", "a"),
            covered,
            unknown,
        ],
        ..Default::default()
    };
    assert_eq!(unflagged_ends(&[f], &signoff, "top"), [1, 5]);
    assert_eq!(unflagged_ends(&[], &signoff, "top"), [0, 1, 5]);
}

#[test]
fn python_s_lower_case() {
    assert_eq!(python_lower("Via1"), "via1");
    // A character that Python 3.12's Unicode has no lower case of, as it is.
    assert_eq!(python_lower("\u{A7CB}A"), "\u{A7CB}a");
    // A final sigma by its context.
    assert_eq!(python_lower("ΣΑΣ"), "σας");
    assert_eq!(python_lower("İ"), "i\u{307}");
}

fn output(name: Option<&str>, count: Option<i32>) -> GuidelineOutput {
    GuidelineOutput {
        name: name.map(Into::into),
        count,
        ..Default::default()
    }
}

fn decline(name: &str, why: &str, outputs: Vec<GuidelineOutput>) -> ExtractedGuideline {
    ExtractedGuideline {
        guideline: name.into(),
        why: why.into(),
        outputs,
        ..Default::default()
    }
}

#[test]
fn a_file_s_declines_and_their_refusals() {
    let path = "p/α";
    let good = decline("G4", "w", vec![output(Some("o"), Some(2))]);
    assert_eq!(
        declines(path, std::slice::from_ref(&good), &[]).unwrap(),
        [(
            "G4".to_string(),
            vec![("o".to_string(), 2)],
            "w".to_string()
        )]
    );
    // A decline of two outputs, each counted, with its reason, as
    // guidelines_test.py's file held it.
    let two = decline(
        "DFM.2",
        "measured route capacitance",
        vec![
            output(Some("DFM.2_Metal3"), Some(2)),
            output(Some("DFM.2_Metal4"), Some(1)),
        ],
    );
    assert_eq!(
        declines(path, &[two], &[]).unwrap(),
        [(
            "DFM.2".to_string(),
            vec![
                ("DFM.2_Metal3".to_string(), 2),
                ("DFM.2_Metal4".to_string(), 1)
            ],
            "measured route capacitance".to_string()
        )]
    );
    let refused = |entries: Vec<ExtractedGuideline>, earlier: &[&str]| -> String {
        declines(path, &entries, earlier).unwrap_err()
    };
    assert_eq!(
        refused(
            vec![decline("\u{3000}", "w", vec![output(Some("o"), Some(1))])],
            &[]
        ),
        "invalid guideline decline in p/α: '\u{3000}'"
    );
    assert_eq!(
        refused(
            vec![decline("G4", " ", vec![output(Some("o"), Some(1))])],
            &[]
        ),
        "invalid guideline decline in p/α: 'G4'"
    );
    assert_eq!(
        refused(vec![decline("G4", "w", vec![])], &[]),
        "invalid guideline decline in p/α: 'G4'"
    );
    assert_eq!(
        refused(vec![good.clone()], &["G4"]),
        "duplicate guideline decline: G4"
    );
    assert_eq!(
        refused(vec![good.clone(), good.clone()], &[]),
        "duplicate guideline decline: G4"
    );
    for (bad, words) in [
        (output(None, Some(1)), "=1"),
        (output(Some(""), Some(1)), "=1"),
        (output(Some("o"), None), "o=0"),
        (output(Some("o"), Some(0)), "o=0"),
        (output(Some("o"), Some(2)), "o=2"),
    ] {
        assert_eq!(
            refused(
                vec![decline("G4", "w", vec![output(Some("o"), Some(1)), bad])],
                &[]
            ),
            format!("invalid guideline output count for G4 in p/α: {words}")
        );
    }
}

#[test]
fn scope_counts_markers_outside_the_intent_and_disagreements() {
    let found = report(
        vec![rule(
            "MC_out",
            "MC.1",
            vec![violation(vec![
                place("top", Some(bounds(0, 0, 4, 4))),
                place("top", Some(bounds(9, 9, 12, 12))),
                place("sub", Some(bounds(0, 0, 4, 4))),
                place("top", None),
            ])],
        )],
        &[1],
    );
    let judged = |enclosure_nm, x0| MatchedCutJudgement {
        output: "MC.1".into(),
        cut: Some(rect(x0, 0, 4, 4)).into(),
        enclosure_nm,
        required_nm: 5,
        ..Default::default()
    };
    let signoff = SignoffReport {
        matched_cut_guidelines: vec![judged(3, 0), judged(3, 1)],
        ..Default::default()
    };
    let (outside, errors) = scope(&found, &signoff, &["MC.1"]).unwrap();
    assert_eq!(outside, [("MC.1", 3)]);
    assert_eq!(
        errors,
        ["MC.1 at (1, 0) nm: deck and matched_cuts disagree"]
    );
    assert_eq!(scope(&found, &signoff, &[]).unwrap().0, []);
}

#[test]
fn the_verdict_s_words() {
    let v = violation(vec![place("top", Some(bounds(0, 0, 2, 2)))]);
    let found = report(
        vec![
            rule("G4_a", "G4", vec![v.clone(), v.clone()]),
            rule("G5_a", "G5", vec![v.clone()]),
        ],
        &[2, 2, 2],
    );
    let package = Package::default();
    let words = |accepted: &Accepted<'_>, signoff: Option<&SignoffReport>| -> Vec<String> {
        problems(&found, accepted, package, signoff).unwrap()
    };
    assert_eq!(
        words(&[("G4", vec![("G4_a", 2)])], None),
        ["G5: 1 undeclined guideline finding(s): G5_a: top r v"]
    );
    assert_eq!(
        words(
            &[
                ("G4", vec![("G4_a", 1), ("G4_b", 1)]),
                ("G5", vec![("G5_a", 1)])
            ],
            None
        ),
        [
            "G4_b is not an output of G4",
            "G4: findings differ from the block's pinned output counts {'G4_a': 1, 'G4_b': 1}; \
             found {'G4_a': 2} at G4_a: top r v; G4_a: top r v",
        ]
    );
    assert_eq!(
        words(
            &[
                ("G4", vec![("G4_a", 2)]),
                ("G5", vec![("G5_a", 1)]),
                ("G6", vec![])
            ],
            None
        ),
        ["G6: decline has no findings"]
    );
    // G13's lines that nothing explains, by kind, and its decline's counts;
    // unspecified or unrecognized kinds always fail closed.
    let line = |kind: RelaxedKind, explanation: RelaxedExplanation, why: &str| G13LineFinding {
        cell: "top".into(),
        net: "n".into(),
        layer: "m1".into(),
        line: Some(rect(3, 4, 5, 6)).into(),
        kind: kind.into(),
        explanation: explanation.into(),
        why: why.into(),
        ..Default::default()
    };
    let signoff = SignoffReport {
        g13_lines: vec![
            line(
                RelaxedKind::RELAXED_WIDTH,
                RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
                "",
            ),
            line(
                RelaxedKind::RELAXED_SPACE,
                RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
                "",
            ),
            line(
                RelaxedKind::RELAXED_WIDTH,
                RelaxedExplanation::RELAXED_EXPLANATION_STATED,
                "stated",
            ),
        ],
        ..Default::default()
    };
    let declined: &Accepted<'_> = &[("G4", vec![("G4_a", 2)]), ("G5", vec![("G5_a", 1)])];
    assert_eq!(
        words(declined, Some(&signoff)),
        [
            "G13: 1 line(s) with room for the relaxed figure and no statement, recorded \
             outcome or decline: top n m1 at (3, 4) nm",
            "G13: 1 pair(s) of nets' metal nearer than the relaxed space and no statement, \
             recorded outcome or decline: top n m1 at (3, 4) nm",
        ]
    );
    let with_g13 = |counts: Vec<(&'static str, i64)>| -> Vec<Pinned<'static>> {
        vec![
            ("G4", vec![("G4_a", 2)]),
            ("G5", vec![("G5_a", 1)]),
            ("G13", counts),
        ]
    };
    assert_eq!(
        words(
            &with_g13(vec![("G13_m1", 1), ("G13_space_m1", 1)]),
            Some(&signoff)
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        words(&with_g13(vec![("G13_m1", 1)]), Some(&signoff)),
        [
            "G13: findings differ from the block's pinned output counts {'G13_m1': 1}; found \
          {'G13_m1': 1, 'G13_space_m1': 1}"
        ]
    );
    // An unspecified or unrecognized wire `RelaxedKind` fails closed whether or
    // not G13 is declined.
    for bad_kind in [
        EnumValue::from(RelaxedKind::RELAXED_KIND_UNSPECIFIED),
        EnumValue::Unknown(99),
    ] {
        let mut bogus = line(
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "even with a reason",
        );
        bogus.kind = bad_kind;
        let bad_signoff = SignoffReport {
            g13_lines: vec![bogus],
            ..Default::default()
        };
        let with_empty_g13 = with_g13(vec![]);
        let with_m1_g13 = with_g13(vec![("G13_m1", 1)]);
        for accepted_case in [declined, with_empty_g13.as_slice(), with_m1_g13.as_slice()] {
            let found_errors = words(accepted_case, Some(&bad_signoff));
            assert!(
                found_errors
                    .iter()
                    .any(|e| e.contains("unspecified or unrecognized kind")),
                "{accepted_case:?}: {found_errors:?}"
            );
        }
    }
}

#[test]
fn end_pads_by_their_landings_provenance() {
    let v = pad_marker();
    let found = report(
        vec![rule(
            "DMF.5_Via1_Metal1",
            "DMF.5",
            vec![v.clone(), v.clone(), v.clone()],
        )],
        &[0, 1, 2],
    );
    let end_pads: &[&str] = &["DMF.5"];
    let package = Package {
        end_pads,
        ..Package::default()
    };
    let signoff = SignoffReport {
        end_pads: vec![end("top", "a")],
        ..Default::default()
    };
    let words = problems(&found, &[], package, Some(&signoff)).unwrap();
    assert_eq!(
        words,
        [
            "DMF.5: 1 landing(s) have no recorded source: DMF.5_Via1_Metal1: top r v",
            "DMF.5: 1 generated landing(s) with no recorded blocker, where Ledare's end-pad \
             reading and the deck's differ: DMF.5_Via1_Metal1: top r v",
            "DMF.5: 1 undeclined guideline finding(s): DMF.5_Via1_Metal1: top r v",
        ]
    );
    // An end that no marker flags fails, with its cut and why.
    let mut far = end("top", "a");
    far.cut = Some(cut("via1", rect(50, 50, 60, 60))).into();
    far.along = "x".into();
    far.status = EndPadStatus::END_PAD_STATED_NO_END_PADS.into();
    far.why = "w".into();
    let signoff = SignoffReport {
        end_pads: vec![far],
        ..Default::default()
    };
    let words = problems(&found, &[], package, Some(&signoff)).unwrap();
    assert_eq!(
        words[0],
        "DMF.5: 1 end(s) that G13's end-pad pass left without a pad, where the deck finds \
         none, where Ledare's end-pad reading and the deck's differ: top via1 of n on m1 at \
         (50, 50, 60, 60) nm along x by a: no_end_pads, w"
    );
}

/// A marker two nanometres off a cut stands on none of it, though one
/// nanometre is within its edges.
#[test]
fn a_marker_stands_on_a_cut_within_a_nanometre() {
    let mut blocked = end("top", "a");
    blocked.status = EndPadStatus::END_PAD_BLOCKED.into();
    blocked.why = "no room".into();
    let signoff = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    let near = pad_marker();
    assert_eq!(
        measured_pad_blocker(&pad_finding(&near, Source::GENERATED), Some(&signoff)),
        "no room"
    );
    let off = violation(vec![place("top", Some(bounds(-2, 0, 10, 10)))]);
    assert_eq!(
        measured_pad_blocker(&pad_finding(&off, Source::GENERATED), Some(&signoff)),
        ""
    );
}

/// A statement whose why is empty gives way to the outcome's own, as
/// `stated.get(...) or own.get(...)` reads them; and a fill's reason is an
/// `END_PAD_STATED_NO_NOTCH_FILL` outcome's alone.
#[test]
fn an_empty_statement_and_another_blocker() {
    let v = pad_marker();
    let f = pad_finding(&v, Source::GENERATED);
    let signoff = SignoffReport {
        end_pads: vec![EndPadFinding {
            status: EndPadStatus::END_PAD_STATED_NO_END_PADS.into(),
            why: "own".into(),
            ..end("top", "a")
        }],
        stated_no_end_pads: vec![StatedNoEndPad {
            cell: "top".into(),
            metal: "m1".into(),
            cut: Some(cut("via1", rect(0, 0, 10, 10))).into(),
            scope: "a".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "own");
    let mut blocked = end("top", "a");
    blocked.status = EndPadStatus::END_PAD_BLOCKED.into();
    blocked.why = "no room".into();
    let signoff = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    assert_eq!(stated_fill_why(&f, Some(&signoff)), "");
}

/// A decline's outputs that the guideline doesn't have are named in
/// sorted order; its counts are a dict's, in any order.
#[test]
fn a_decline_s_outputs_sorted_and_its_counts_in_any_order() {
    let v = violation(vec![place("top", None)]);
    let found = report(
        vec![
            rule("G4_b", "G4", vec![v.clone(), v.clone()]),
            rule("G4_a", "G4", vec![v.clone()]),
        ],
        &[2, 2, 2],
    );
    let words = |accepted: &Accepted<'_>| -> Vec<String> {
        problems(&found, accepted, Package::default(), None).unwrap()
    };
    assert_eq!(
        words(&[("G4", vec![("G4_a", 1), ("G4_b", 2)])]),
        Vec::<String>::new()
    );
    assert_eq!(
        words(&[("G4", vec![("G4_a", 1), ("G4_b", 2), ("z", 1), ("y", 1)])]),
        [
            "y is not an output of G4",
            "z is not an output of G4",
            "G4: findings differ from the block's pinned output counts {'G4_a': 1, 'G4_b': 2, \
             'z': 1, 'y': 1}; found {'G4_b': 2, 'G4_a': 1} at G4_a: top r v; G4_b: top r v; \
             G4_b: top r v",
        ]
    );
}

/// A capital sigma is final by Python 3.12's Unicode: U+0897, which its
/// Unicode doesn't have, is neither case-ignorable nor cased to it, so that
/// a sigma before it is final, where Rust's newer Unicode skips it as
/// case-ignorable; a combining acute is skipped by both.
#[test]
fn a_final_sigma_by_python_s_unicode() {
    assert_eq!(python_lower("AΣ\u{897}A"), "aς\u{897}a");
    assert_eq!(python_lower("AΣ\u{301}"), "aς\u{301}");
    assert_eq!(python_lower("AΣ\u{301}B"), "aσ\u{301}b");
    assert_eq!(python_lower("\u{301}Σ"), "\u{301}σ");
    assert_eq!(python_lower("ΣΣ"), "σς");
}

// The cases that guidelines_test.py held of the verdict through the binding,
// each as it held it, moved here when 16i-15i deleted the binding: of
// gf180mcuD's package guidelines, as its sign-off file names them
// (package_guidelines).

const GF_MATCHED: &[&str] = &["CO.6iii", "V1.3iii", "V1.4iii"];
const GF_JUDGED: &[&str] = &["CO.6iii", "V1.3iii", "V1.4iii", "DMF.3"];
const GF_RELAXED_WIDTHS: &[&str] = &["DFM.2"];
const GF_END_PADS: &[&str] = &["DMF.5"];

/// A marker's place over (x, 0) to (x + 1, 1) in the cell `top`, as the
/// package writes a polygon's.
fn unit_place(x: i64) -> Place {
    Place {
        cell: "top".into(),
        value: format!("polygon: ({x},0;{x},1;{0},1;{0},0)", x + 1),
        bounds_nm: Some(bounds(x, 0, x + 1, 1)).into(),
        ..Default::default()
    }
}

fn origin(source: Source) -> GuidelineOrigin {
    GuidelineOrigin {
        source: source.into(),
        ..Default::default()
    }
}

/// A report of the output `name`, of the guideline before its first `_`,
/// with a marker for each of `sources`, the next one a nanometre to the
/// right.
fn gf_report(name: &str, sources: &[Source]) -> DrcReport {
    let guideline = name.split('_').next().unwrap();
    let violations = (0..sources.len() as i64)
        .map(|x| violation(vec![unit_place(x)]))
        .collect();
    let mut found = report(vec![rule(name, guideline, violations)], &[]);
    found.guideline_origins = sources.iter().map(|&s| origin(s)).collect();
    found
}

/// Adds to `found` a generated landing's marker of the output `name` over
/// (x, 0) to (x + 1, 1), after its others.
fn add_marker(found: &mut DrcReport, name: &str, x: i64) {
    let guideline = name.split('_').next().unwrap();
    found
        .guidelines
        .push(rule(name, guideline, vec![violation(vec![unit_place(x)])]));
    found.guideline_origins.push(origin(Source::GENERATED));
    found.guideline_findings += 1;
}

/// The verdict's words of `found` by gf180mcuD's package guidelines, but
/// for its relaxed widths' and end pads' guidelines, which are given.
fn gf_words(
    found: &DrcReport,
    accepted: &Accepted<'_>,
    signoff: Option<&SignoffReport>,
    relaxed_widths: &[&str],
    end_pads: &[&str],
) -> Vec<String> {
    let package = Package {
        judged: GF_JUDGED,
        matched: GF_MATCHED,
        relaxed_widths,
        end_pads,
    };
    problems(found, accepted, package, signoff).unwrap()
}

/// The verdict's words of `found` by gf180mcuD's package guidelines.
fn gf(found: &DrcReport, accepted: &Accepted<'_>, signoff: Option<&SignoffReport>) -> Vec<String> {
    gf_words(found, accepted, signoff, GF_RELAXED_WIDTHS, GF_END_PADS)
}

fn signoff_of(cell: &str) -> SignoffReport {
    SignoffReport {
        cell: cell.into(),
        pdk: "gf180mcuD".into(),
        ..Default::default()
    }
}

fn clk_cut(layer: &str, x: i64) -> Shape {
    Shape {
        layer: layer.into(),
        net: "clk".into(),
        rect: Some(rect(x, 0, x + 1, 1)).into(),
        ..Default::default()
    }
}

/// A sign-off report whose block states the least width of a line on m3,
/// and no end pad at a via1 on m1, both over (0, 0) to (1, 1), with the
/// block's own line that lands on the cut there, the end that the
/// statement keeps.
fn stated() -> SignoffReport {
    SignoffReport {
        stated_least_widths: vec![StatedLeastWidth {
            cell: "top".into(),
            net: "clk".into(),
            layer: "m3".into(),
            line: Some(rect(0, 0, 1, 1)).into(),
            why: "the measured clock load needs the least width".into(),
            ..Default::default()
        }],
        stated_no_end_pads: vec![StatedNoEndPad {
            cell: "top".into(),
            net: "clk".into(),
            metal: "m1".into(),
            cut: Some(clk_cut("via1", 0)).into(),
            why: "the measured coupling needs this landing".into(),
            ..Default::default()
        }],
        end_pad_landings: vec![EndPadLanding {
            cell: "top".into(),
            cut: Some(clk_cut("via1", 0)).into(),
            metal: "m1".into(),
            along: "y".into(),
            ..Default::default()
        }],
        ..signoff_of("top")
    }
}

fn none() -> Vec<String> {
    Vec::new()
}

/// The one finding of `found`'s one guideline, DMF.5, as guidelines_test.py
/// unpacked it: exactly one of each.
fn only_finding(found: &DrcReport) -> Finding<'_> {
    let groups = grouped(found).unwrap();
    assert_eq!(groups.len(), 1, "{groups:?}");
    let (id, findings) = &groups[0];
    assert_eq!(*id, "DMF.5");
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings[0]
}

#[test]
fn findings_are_grouped_by_the_report_s_guideline_id() {
    let mut found = gf_report("PRECISION_ROUTING_m2", &[Source::BLOCK]);
    found.guidelines[0].guideline = "PRECISION_ROUTING".into();
    let ids: Vec<&str> = grouped(&found).unwrap().iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, ["PRECISION_ROUTING"]);
    found.guidelines[0].guideline = String::new();
    let refused = grouped(&found).unwrap_err();
    assert!(refused.contains("names no guideline ID"), "{refused}");
}

#[test]
fn a_decline_pins_outputs_of_its_guideline() {
    let found = gf_report("DFM.2_Metal3", &[Source::BLOCK]);
    let words = gf(&found, &[("DFM.2", vec![("DMF.5_Via1_Metal1", 1)])], None).join(" ");
    assert!(
        words.contains("DMF.5_Via1_Metal1 is not an output of DFM.2"),
        "{words}"
    );
}

/// Where the PDK names no guideline of relaxed widths or end pads, its
/// deck's findings of the same outputs are as any guideline's: a
/// `least_widths` or `no_end_pads` statement covers none, and a generated
/// landing needs a decline, not a recorded blocker.
#[test]
fn a_pdk_without_g13_s_guidelines_judges_none_as_g13_s() {
    let signoff = stated();
    for name in ["DFM.2_Metal3", "DMF.5_Via1_Metal1"] {
        let found = gf_report(name, &[Source::GENERATED]);
        let words = gf_words(&found, &[], Some(&signoff), &[], &[]).join(" ");
        assert!(
            words.contains("1 undeclined guideline finding(s)"),
            "{name}: {words}"
        );
        assert!(!words.contains("no recorded blocker"), "{name}: {words}");
    }
}

/// A PDK that names other guidelines as its relaxed widths' and end pads'
/// gets G13's judgement under those: its statements cover their findings,
/// and a generated landing needs the blocker that G13 recorded; the IDs
/// that are gf180mcuD's are then any guideline's.
#[test]
fn g13_s_judgement_under_the_pdk_s_ids() {
    let signoff = stated();
    let (widths, pads): (&[&str], &[&str]) = (&["XW.1"], &["XP.5"]);
    let width = gf_report("XW.1_Metal3", &[Source::BLOCK]);
    let pad = gf_report("XP.5_Via1_Metal1", &[Source::BLOCK]);
    assert_eq!(gf_words(&width, &[], Some(&signoff), widths, pads), none());
    assert_eq!(gf_words(&pad, &[], Some(&signoff), widths, pads), none());
    let generated = gf_report("XP.5_Via1_Metal1", &[Source::GENERATED]);
    let words = gf_words(&generated, &[], None, widths, pads).join(" ");
    assert!(
        words.contains("XP.5: 1 generated landing(s) with no recorded blocker"),
        "{words}"
    );
    for name in ["DFM.2_Metal3", "DMF.5_Via1_Metal1"] {
        let found = gf_report(name, &[Source::BLOCK]);
        let words = gf_words(&found, &[], Some(&signoff), widths, pads).join(" ");
        assert!(words.contains("undeclined"), "{name}: {words}");
    }
}

#[test]
fn a_decline_pins_each_output_count() {
    let mut found = gf_report("DFM.2_Metal3", &[Source::BLOCK]);
    let accepted: &Accepted<'_> = &[("DFM.2", vec![("DFM.2_Metal3", 1)])];
    assert_eq!(gf(&found, accepted, None), none());
    found.guidelines[0].violations.push(violation(vec![Place {
        cell: "top".into(),
        value: "new metal place".into(),
        ..Default::default()
    }]));
    found.guideline_origins.push(origin(Source::BLOCK));
    found.guideline_findings += 1;
    let words = gf(&found, accepted, None).join(" ");
    assert!(words.contains("differ"), "{words}");
    assert!(words.contains("new metal place"), "{words}");
}

#[test]
fn an_undeclined_guideline_fails() {
    let words = gf(&gf_report("DFM.2_Metal3", &[Source::BLOCK]), &[], None).join(" ");
    assert!(words.contains("undeclined"), "{words}");
    assert!(words.contains("DFM.2_Metal3: top"), "{words}");
}

/// A DMF.5 marker on a cut that Ledare generated, where its end-pad pass
/// recorded no blocker, is where Ledare's reading of DMF.5 and the deck's
/// differ: it fails. A blocker that it measured explains it; a pad that it
/// drew, or found already covered, doesn't; nor does a blocker of another
/// metal's; a pad that a `no_notch_fill` statement keeps out is explained by
/// it, with its reason.
#[test]
fn a_generated_landing_without_a_recorded_blocker_fails() {
    let found = gf_report("DMF.5_Via1_Metal1", &[Source::GENERATED]);
    let words = gf(&found, &[], None).join(" ");
    assert!(
        words.contains("1 generated landing(s) with no recorded blocker"),
        "{words}"
    );
    let blocked = "metal or cut spacing, or abutment";
    let mut signoff = SignoffReport {
        end_pads: vec![EndPadFinding {
            cell: "top".into(),
            cut: Some(Shape {
                layer: "via1".into(),
                rect: Some(rect(0, 0, 1, 1)).into(),
                ..Default::default()
            })
            .into(),
            metal: "m1".into(),
            status: EndPadStatus::END_PAD_BLOCKED.into(),
            why: blocked.into(),
            ..Default::default()
        }],
        ..signoff_of("top")
    };
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    let first = only_finding(&found);
    assert_eq!(measured_pad_blocker(&first, Some(&signoff)), blocked);
    for status in [
        EndPadStatus::END_PAD_DRAWN,
        EndPadStatus::END_PAD_ALREADY_COVERED,
    ] {
        signoff.end_pads[0].status = status.into();
        signoff.end_pads[0].why.clear();
        let words = gf(&found, &[], Some(&signoff)).join(" ");
        assert!(words.contains("no recorded blocker"), "{status:?}: {words}");
    }
    signoff.end_pads[0].status = EndPadStatus::END_PAD_BLOCKED.into();
    signoff.end_pads[0].why = "same-net notch spacing".into();
    signoff.end_pads[0].metal = "m2".into();
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("no recorded blocker"), "{words}");
    signoff.end_pads[0].metal = "m1".into();
    signoff.end_pads[0].status = EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL.into();
    signoff.end_pads[0].why = "measured clock coupling".into();
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    assert_eq!(
        stated_fill_why(&first, Some(&signoff)),
        "measured clock coupling"
    );
}

/// A DMF.5 marker at a cut that a flattened subcell `first` drew, whose
/// statement keeps its own end, along x, without a pad, where its placer's
/// metal lands on the cut along y: the statement explains the marker where
/// the placer padded its end; where the placer left its end without one,
/// that end's own blocker does, and where that end says no reason, nothing
/// does, nor a fill statement of the subcell's. A statement of the
/// placer's at the cut explains the placer's end, not the subcell's.
#[test]
fn a_statement_explains_its_own_drawing_s_ends_alone() {
    let found = gf_report("DMF.5_Via1_Metal1", &[Source::GENERATED]);
    let finding = only_finding(&found);
    let cut = clk_cut("via1", 0);
    let why = "the subcell's measured coupling";
    let blocked = "metal or cut spacing, or abutment";
    let mut signoff = SignoffReport {
        stated_no_end_pads: vec![StatedNoEndPad {
            cell: "top".into(),
            net: "clk".into(),
            metal: "m1".into(),
            cut: Some(cut.clone()).into(),
            why: why.into(),
            scope: "first".into(),
            ..Default::default()
        }],
        end_pads: vec![
            EndPadFinding {
                cell: "top".into(),
                cut: Some(cut.clone()).into(),
                metal: "m1".into(),
                status: EndPadStatus::END_PAD_STATED_NO_END_PADS.into(),
                why: why.into(),
                along: "x".into(),
                scope: "first".into(),
                ..Default::default()
            },
            EndPadFinding {
                cell: "top".into(),
                cut: Some(cut.clone()).into(),
                metal: "m1".into(),
                status: EndPadStatus::END_PAD_DRAWN.into(),
                along: "y".into(),
                ..Default::default()
            },
        ],
        ..signoff_of("top")
    };
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), why);
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    signoff.end_pads[1].status = EndPadStatus::END_PAD_BLOCKED.into();
    signoff.end_pads[1].why = blocked.into();
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), "");
    assert_eq!(measured_pad_blocker(&finding, Some(&signoff)), blocked);
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    signoff.end_pads[1].status = EndPadStatus::END_PAD_STATUS_UNSPECIFIED.into();
    signoff.end_pads[1].why = String::new();
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), "");
    assert_eq!(measured_pad_blocker(&finding, Some(&signoff)), "");
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("no recorded blocker"), "{words}");
    signoff.end_pads[0].status = EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL.into();
    signoff.stated_no_end_pads.clear();
    assert_eq!(stated_fill_why(&finding, Some(&signoff)), "");
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("no recorded blocker"), "{words}");
    // A statement of the placer's at the cut: with the subcell's end saying
    // no reason, the marker stands unexplained; with its own statement,
    // both ends are their statements'.
    signoff.stated_no_end_pads.push(StatedNoEndPad {
        cell: "top".into(),
        net: "clk".into(),
        metal: "m1".into(),
        cut: Some(cut).into(),
        why: "the placer's".into(),
        ..Default::default()
    });
    signoff.end_pads[0].status = EndPadStatus::END_PAD_STATUS_UNSPECIFIED.into();
    signoff.end_pads[0].why = String::new();
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), "");
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("no recorded blocker"), "{words}");
    signoff.end_pads[0].status = EndPadStatus::END_PAD_STATED_NO_END_PADS.into();
    signoff.end_pads[0].why = why.into();
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), why);
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
}

/// A via1 and a via2 can share one box, each with ends on m2: a via1's
/// blocker or statement explains no Via2_Metal2 marker, the via2's own
/// does. A statement explains a marker only with evidence of each end
/// there: none where no end is known, its own drawing's landing, and
/// another drawing's landing only with its own reason; each end by its
/// direction too.
#[test]
fn a_reason_is_its_cut_s_and_its_ends_alone() {
    let lone = gf_report("DMF.5_Via2_Metal2", &[Source::GENERATED]);
    let finding = only_finding(&lone);
    // The via1's own end on m2, which its blocker explains.
    let mut found = lone.clone();
    add_marker(&mut found, "DMF.5_Via1_Metal2", 0);
    let (via1, via2) = (clk_cut("via1", 0), clk_cut("via2", 0));
    let stated_at = |cut: &Shape, why: &str, scope: &str| StatedNoEndPad {
        cell: "top".into(),
        net: "clk".into(),
        metal: "m2".into(),
        cut: Some(cut.clone()).into(),
        why: why.into(),
        scope: scope.into(),
        ..Default::default()
    };
    let landing = |cut: &Shape, along: &str, scope: &str| EndPadLanding {
        cell: "top".into(),
        cut: Some(cut.clone()).into(),
        metal: "m2".into(),
        along: along.into(),
        scope: scope.into(),
        ..Default::default()
    };
    let pad = |cut: &Shape| EndPadFinding {
        cell: "top".into(),
        cut: Some(cut.clone()).into(),
        metal: "m2".into(),
        ..Default::default()
    };
    let mut signoff = SignoffReport {
        end_pads: vec![EndPadFinding {
            status: EndPadStatus::END_PAD_BLOCKED.into(),
            why: "no room".into(),
            ..pad(&via1)
        }],
        stated_no_end_pads: vec![stated_at(&via1, "the via1's", "")],
        end_pad_landings: vec![landing(&via1, "x", "")],
        ..signoff_of("top")
    };
    assert_eq!(measured_pad_blocker(&finding, Some(&signoff)), "");
    assert_eq!(stated_pad_why(&finding, Some(&signoff)), "");
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("no recorded blocker"), "{words}");
    signoff.end_pads.push(EndPadFinding {
        status: EndPadStatus::END_PAD_BLOCKED.into(),
        why: "contested".into(),
        ..pad(&via2)
    });
    assert_eq!(measured_pad_blocker(&finding, Some(&signoff)), "contested");
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    // A statement of the via2's: no end known, no evidence; its own
    // drawing's landing, its own; a subcell's landing beside it, no reason
    // of its own, none.
    let block = gf_report("DMF.5_Via2_Metal2", &[Source::BLOCK]);
    let marker = only_finding(&block);
    let mut by_via2 = SignoffReport {
        stated_no_end_pads: vec![stated_at(&via2, "the via2's", "")],
        ..signoff_of("top")
    };
    assert_eq!(stated_pad_why(&marker, Some(&by_via2)), "");
    by_via2.end_pad_landings.push(landing(&via2, "y", ""));
    assert_eq!(stated_pad_why(&marker, Some(&by_via2)), "the via2's");
    assert_eq!(gf(&block, &[], Some(&by_via2)), none());
    by_via2.end_pad_landings.push(landing(&via2, "x", "first"));
    assert_eq!(stated_pad_why(&marker, Some(&by_via2)), "");
    let words = gf(&block, &[], Some(&by_via2)).join(" ");
    assert!(words.contains("undeclined"), "{words}");
    // A via1's statement at the box explains no via2 end there.
    let other = SignoffReport {
        stated_no_end_pads: vec![stated_at(&via1, "the via1's", "")],
        end_pad_landings: vec![landing(&via2, "y", "")],
        ..signoff_of("top")
    };
    assert_eq!(stated_pad_why(&marker, Some(&other)), "");
    // Each end by its direction: a subcell's statement and its own landing,
    // and the placer's end along x, padded, and its line along y, which no
    // outcome says anything of: the end along y has no reason, whatever the
    // end along x's pad.
    let mut sub = SignoffReport {
        stated_no_end_pads: vec![stated_at(&via2, "the subcell's", "first")],
        end_pad_landings: vec![landing(&via2, "y", "first")],
        end_pads: vec![EndPadFinding {
            status: EndPadStatus::END_PAD_DRAWN.into(),
            along: "x".into(),
            ..pad(&via2)
        }],
        ..signoff_of("top")
    };
    assert_eq!(stated_pad_why(&marker, Some(&sub)), "the subcell's");
    sub.end_pad_landings.push(landing(&via2, "y", ""));
    assert_eq!(stated_pad_why(&marker, Some(&sub)), "");
}

/// The other way of a generated marker without a recorded blocker: an end
/// that G13's end-pad pass left without a pad, in the cell that DRC
/// checked, where the deck finds no marker of its cut's layer on its metal
/// at its cut, whatever kept the pad out, a blocker or a statement; a pad
/// that the pass drew, or found already covered, is no such end, nor is one
/// that it recorded under a placed block's own cell. A PDK whose end pads
/// are no guideline's has nothing to compare.
#[test]
fn an_end_left_without_a_pad_where_the_deck_finds_none_fails() {
    let mut found = gf_report("DMF.5_Via1_Metal1", &[Source::GENERATED]);
    add_marker(&mut found, "DMF.5_Via1_Metal2", 5);
    let blocked = "metal or cut spacing, or abutment";
    let pad = |cell: &str, x: i64, metal: &str| EndPadFinding {
        cell: cell.into(),
        cut: Some(clk_cut("via1", x)).into(),
        metal: metal.into(),
        ..Default::default()
    };
    let mut signoff = SignoffReport {
        end_pads: vec![
            EndPadFinding {
                status: EndPadStatus::END_PAD_BLOCKED.into(),
                why: blocked.into(),
                ..pad("top", 0, "m1")
            },
            EndPadFinding {
                status: EndPadStatus::END_PAD_BLOCKED.into(),
                why: blocked.into(),
                ..pad("top", 5, "m2")
            },
        ],
        ..signoff_of("top")
    };
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    // Padded, already covered, or a placed block's own cell's: no end.
    signoff.end_pads.push(EndPadFinding {
        status: EndPadStatus::END_PAD_DRAWN.into(),
        ..pad("top", 9, "m1")
    });
    signoff.end_pads.push(EndPadFinding {
        status: EndPadStatus::END_PAD_ALREADY_COVERED.into(),
        ..pad("top", 9, "m2")
    });
    signoff.end_pads.push(EndPadFinding {
        status: EndPadStatus::END_PAD_BLOCKED.into(),
        why: blocked.into(),
        ..pad("inverter", 9, "m1")
    });
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    for (metal, status, why, expected) in [
        (
            "m1",
            EnumValue::Known(EndPadStatus::END_PAD_BLOCKED),
            blocked,
            blocked,
        ),
        (
            "m2",
            EnumValue::Known(EndPadStatus::END_PAD_STATED_NO_END_PADS),
            "measured coupling",
            "no_end_pads, measured coupling",
        ),
        (
            "m2",
            EnumValue::Known(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL),
            "notch stays",
            "no_notch_fill, notch stays",
        ),
        (
            "m1",
            EnumValue::Known(EndPadStatus::END_PAD_STATUS_UNSPECIFIED),
            "",
            ": unexplained",
        ),
        ("m1", EnumValue::Unknown(99), "", ": unexplained"),
    ] {
        // A via1 on m2 where the marker is of m1 alone, or a stated/unexplained
        // end where no marker stands.
        let mut unflagged = signoff.clone();
        unflagged.end_pads.push(EndPadFinding {
            status,
            why: why.into(),
            along: "y".into(),
            ..pad("top", if metal == "m2" { 0 } else { 7 }, metal)
        });
        let words = gf(&found, &[], Some(&unflagged));
        assert_eq!(words.len(), 1, "{metal} {status:?}: {words:?}");
        assert!(
            words[0].contains(
                "DMF.5: 1 end(s) that G13's end-pad pass left without a pad, where the deck \
                 finds none"
            ),
            "{}",
            words[0]
        );
        assert!(
            words[0].contains(&format!("top via1 of clk on {metal} at")),
            "{}",
            words[0]
        );
        assert!(words[0].contains(expected), "{status:?}: {}", words[0]);
        let without = gf_words(&found, &[], Some(&unflagged), GF_RELAXED_WIDTHS, &[]).join(" ");
        assert!(!without.contains("end-pad pass"), "{without}");
    }
    // A report whose deck finds no end pad at all still reads the ends.
    let empty = gf_report("DMF.5_Via1_Metal1", &[]);
    let words = gf(&empty, &[], Some(&signoff)).join(" ");
    assert!(words.contains("DMF.5: 2 end(s)"), "{words}");
}

#[test]
fn a_generated_route_s_reason_cannot_cover_a_hand_drawn_pad() {
    let words = gf(&gf_report("DMF.5_Via1_Metal1", &[Source::BLOCK]), &[], None).join(" ");
    assert!(words.contains("undeclined"), "{words}");
    let unknown = gf(
        &gf_report("DMF.5_Via1_Metal1", &[Source::UNKNOWN]),
        &[],
        None,
    )
    .join(" ");
    assert!(unknown.contains("no recorded source"), "{unknown}");
    assert!(unknown.contains("DMF.5_Via1_Metal1: top"), "{unknown}");
}

/// A deck polygon may merge adjacent rectangles into one marker, and
/// KLayout can extend a cut marker's high edge by one nanometre; a marker
/// past the statement's place is no longer its.
#[test]
fn stated_relaxations_cover_only_their_marked_places() {
    let signoff = stated();
    let mut width = gf_report("DFM.2_Metal3", &[Source::BLOCK]);
    let mut pad = gf_report("DMF.5_Via1_Metal1", &[Source::BLOCK]);
    assert_eq!(gf(&width, &[], Some(&signoff)), none());
    assert_eq!(gf(&pad, &[], Some(&signoff)), none());
    let set_bounds = |found: &mut DrcReport, x0: i64, x1: i64| {
        found.guidelines[0].violations[0].places[0].bounds_nm = Some(bounds(x0, 0, x1, 1)).into();
    };
    set_bounds(&mut width, 0, 2);
    set_bounds(&mut pad, 0, 2);
    assert_eq!(gf(&width, &[], Some(&signoff)), none());
    assert_eq!(gf(&pad, &[], Some(&signoff)), none());
    set_bounds(&mut width, 5, 2);
    set_bounds(&mut pad, 5, 2);
    let words = gf(&width, &[], Some(&signoff)).join(" ");
    assert!(words.contains("undeclined"), "{words}");
    let words = gf(&pad, &[], Some(&signoff)).join(" ");
    assert!(words.contains("undeclined"), "{words}");
}

/// A G13 finding with no statement and no recorded outcome fails; the
/// block's statement, the pass's outcome, or a decline pinned to its count
/// explains it, and a pin that the findings no longer meet fails.
#[test]
fn a_g13_finding_needs_a_statement_an_outcome_or_a_decline() {
    let found = gf_report("DFM.2_Metal3", &[]);
    let mut signoff = SignoffReport {
        g13_lines: vec![G13LineFinding {
            cell: "top".into(),
            net: "clk".into(),
            layer: "m3".into(),
            line: Some(rect(0, 0, 280, 2000)).into(),
            target_width_nm: 310,
            drawn_width_nm: 280,
            kind: RelaxedKind::RELAXED_WIDTH.into(),
            ..Default::default()
        }],
        ..signoff_of("top")
    };
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("G13: 1 line(s) with room"), "{words}");
    let declined: &Accepted<'_> = &[("G13", vec![("G13_m3", 1)])];
    assert_eq!(gf(&found, declined, Some(&signoff)), none());
    let words = gf(&found, &[("G13", vec![("G13_m3", 2)])], Some(&signoff)).join(" ");
    assert!(words.contains("differ"), "{words}");
    for explanation in [
        RelaxedExplanation::RELAXED_EXPLANATION_STATED,
        RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
    ] {
        signoff.g13_lines[0].explanation = explanation.into();
        signoff.g13_lines[0].why = "measured clock coupling".into();
        assert_eq!(gf(&found, &[], Some(&signoff)), none(), "{explanation:?}");
        let words = gf(&found, declined, Some(&signoff)).join(" ");
        assert!(words.contains("differ"), "{explanation:?}: {words}");
    }
    signoff.g13_lines[0].why = String::new();
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("G13"), "{words}");
}

/// An end cap's or an enclosure's finding that nothing explains fails under
/// its kind, and a decline pins it by kind and layer (`G13_end_cap_poly`);
/// its statement or outcome explains it.
#[test]
fn g13_s_end_caps_and_enclosures_count_by_kind() {
    let found = gf_report("DFM.2_Metal3", &[]);
    let mut signoff = SignoffReport {
        g13_lines: vec![G13LineFinding {
            cell: "top".into(),
            net: "clk".into(),
            layer: "poly".into(),
            line: Some(rect(0, 0, 280, 1440)).into(),
            target_width_nm: 245,
            drawn_width_nm: 220,
            kind: RelaxedKind::RELAXED_END_CAP.into(),
            ..Default::default()
        }],
        ..signoff_of("top")
    };
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(
        words.contains("G13: 1 gate end cap(s) with room"),
        "{words}"
    );
    let declined: &Accepted<'_> = &[("G13", vec![("G13_end_cap_poly", 1)])];
    assert_eq!(gf(&found, declined, Some(&signoff)), none());
    signoff.g13_lines[0].explanation = RelaxedExplanation::RELAXED_EXPLANATION_STATED.into();
    signoff.g13_lines[0].why = "measured gate load".into();
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    signoff.g13_lines.push(G13LineFinding {
        cell: "top".into(),
        net: "a".into(),
        layer: "m2".into(),
        kind: RelaxedKind::RELAXED_ENCLOSURE.into(),
        target_width_nm: 70,
        ..Default::default()
    });
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(
        words.contains("G13: 1 cut enclosure(s) with room"),
        "{words}"
    );
}

fn judgement(enclosure_nm: i64) -> MatchedCutJudgement {
    MatchedCutJudgement {
        output: "CO.6iii".into(),
        cut: Some(rect(0, 0, 1, 1)).into(),
        enclosure_nm,
        required_nm: 120,
        ..Default::default()
    }
}

#[test]
fn the_matched_cuts_judges_must_agree() {
    let found = gf_report("CO.6iii", &[Source::UNKNOWN]);
    let mut signoff = SignoffReport {
        matched_cut_guidelines: vec![judgement(100)],
        ..signoff_of("top")
    };
    assert_eq!(gf(&found, &[], Some(&signoff)), none());
    assert_eq!(scope(&found, &signoff, GF_MATCHED).unwrap().0, []);
    signoff.matched_cut_guidelines[0].enclosure_nm = 120;
    let words = gf(&found, &[], Some(&signoff)).join(" ");
    assert!(words.contains("disagree"), "{words}");
    signoff.matched_cut_guidelines.clear();
    assert_eq!(
        scope(&found, &signoff, GF_MATCHED).unwrap().0,
        [("CO.6iii", 1)]
    );
    // Another PDK's matched cuts' check judges no CO.6iii.
    assert_eq!(scope(&found, &signoff, &[]).unwrap().0, []);
}

#[test]
fn the_matched_cuts_scope_counts_findings_outside_the_intent() {
    let found = gf_report(
        "CO.6iii",
        &[Source::UNKNOWN, Source::UNKNOWN, Source::UNKNOWN],
    );
    let signoff = SignoffReport {
        matched_cut_guidelines: vec![judgement(100)],
        ..signoff_of("top")
    };
    let (outside, errors) = scope(&found, &signoff, GF_MATCHED).unwrap();
    assert_eq!(outside, [("CO.6iii", 2)]);
    assert!(errors.is_empty(), "{errors:?}");
}

/// The deck's redundant cuts' finding is evidence for Ledare's own judge,
/// which no decline answers; where no check of Ledare's judges it, the
/// deck's finding is the block's.
#[test]
fn the_redundant_cuts_deck_is_evidence_for_ledare_s_judge() {
    let found = gf_report("DMF.3_Via1", &[Source::UNKNOWN]);
    assert_eq!(gf(&found, &[], None), none());
    let words = gf(&found, &[("DMF.3", vec![("DMF.3_Via1", 1)])], None).join(" ");
    assert!(words.contains("decline has no findings"), "{words}");
    let words = problems(&found, &[], Package::default(), None).unwrap();
    assert!(words.join(" ").contains("undeclined"), "{words:?}");
}

/// A DMF.5 marker's cut layer read as Python lowers it, a final sigma by
/// its context: a blocker recorded at the cut of Python's spelling
/// explains a generated marker, and one at another's doesn't.
#[test]
fn a_final_sigma_s_cut_either_way() {
    let found = gf_report("DMF.5_AΣ\u{897}A_Metal1", &[Source::GENERATED]);
    for (layer, explained) in [("aς\u{897}a", true), ("aσ\u{897}a", false)] {
        let signoff = SignoffReport {
            end_pads: vec![EndPadFinding {
                cell: "top".into(),
                cut: Some(Shape {
                    layer: layer.into(),
                    rect: Some(rect(0, 0, 1, 1)).into(),
                    ..Default::default()
                })
                .into(),
                metal: "m1".into(),
                status: EndPadStatus::END_PAD_BLOCKED.into(),
                why: "no room".into(),
                ..Default::default()
            }],
            ..signoff_of("top")
        };
        let words = gf(&found, &[], Some(&signoff)).join(" ");
        assert_eq!(
            !words.contains("no recorded blocker"),
            explained,
            "{layer}: {words}"
        );
    }
}

/// The DFM.2 markers that each drawing's least-width lines waive, on the
/// sign-off program's records of gaps_alike_test.py's cells, which that test
/// holds the records to: a subcell `first` states its m1 line, and the cell
/// continues it with a line of its own and draws another beside it, which
/// it states or doesn't; then a placed block X1 continues the cell's stated
/// line by one that it doesn't state, under the cell by X1's path. A marker
/// on the subcell's line alone is waived by its statement; one that meets
/// a line that its drawing doesn't state isn't.
#[test]
fn a_dfm2_marker_s_waiver_by_each_drawing_s_records() {
    let line = |cell: &str, r: Rect, why: &str, scope: &str| StatedLeastWidth {
        cell: cell.into(),
        layer: "m1".into(),
        line: Some(r).into(),
        why: why.into(),
        scope: scope.into(),
        ..Default::default()
    };
    let marker = |r: drc_proto::drc::Rect| violation(vec![place("top", Some(r))]);
    let waived = |v: &Violation, signoff: &SignoffReport| {
        let finding = Finding {
            output: "DFM.2_Metal1",
            violation: v,
            source: Source::BLOCK.into(),
        };
        !stated_width_why(&finding, Some(signoff)).is_empty()
    };
    // gf180mcuD's least width of m1, 230 nm: the subcell's line, the cell's
    // continuation of it, and the cell's line beside it, 230 nm apart.
    let (theirs, continued, beside) = (
        rect(0, 0, 230, 3000),
        rect(0, 3000, 230, 6000),
        rect(460, 0, 690, 3000),
    );
    let markers = [
        marker(bounds(0, 1000, 230, 2000)),
        marker(bounds(0, 2500, 230, 3500)),
        marker(bounds(0, 1000, 690, 2000)),
    ];
    let unstated = SignoffReport {
        stated_least_widths: vec![line("top", theirs.clone(), "the subcell's", "first")],
        unstated_least_widths: vec![
            line("top", continued.clone(), "", ""),
            line("top", beside.clone(), "", ""),
        ],
        ..Default::default()
    };
    let by_markers = |signoff: &SignoffReport| -> Vec<bool> {
        markers.iter().map(|m| waived(m, signoff)).collect()
    };
    assert_eq!(by_markers(&unstated), [true, false, false]);
    let stated = SignoffReport {
        stated_least_widths: vec![
            line("top", theirs.clone(), "the subcell's", "first"),
            line("top", continued.clone(), "the cell's", ""),
            line("top", beside, "the cell's", ""),
        ],
        ..Default::default()
    };
    assert_eq!(by_markers(&stated), [true, true, true]);
    let placed = SignoffReport {
        stated_least_widths: vec![line("top", theirs.clone(), "the cell's", "")],
        unstated_least_widths: vec![
            line("block", theirs, "", ""),
            line("top", continued, "", "X1"),
        ],
        ..Default::default()
    };
    assert!(!waived(&markers[1], &placed));
    assert!(waived(&markers[0], &placed));
}

#[test]
fn an_end_pad_marker_is_classified_by_statement_then_source_and_blocker() {
    let v = pad_marker();

    // Block-drawn landing with no covering statement.
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::BLOCK), None),
        EndPadVerdict::BlockDrawn
    );

    // Untraceable or unrecognized wire source fails closed as UnknownProvenance,
    // even when a measured blocker exists at the cut.
    let mut blocked = end("top", "");
    blocked.status = EndPadStatus::END_PAD_BLOCKED.into();
    blocked.why = "metal or cut spacing, or abutment".into();
    let signoff_blocked = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::UNKNOWN), Some(&signoff_blocked)),
        EndPadVerdict::UnknownProvenance
    );
    let bogus = Finding {
        output: "DMF.5_Via1_Metal1",
        violation: &v,
        source: EnumValue::Unknown(99),
    };
    assert_eq!(
        classify_end_pad(&bogus, Some(&signoff_blocked)),
        EndPadVerdict::UnknownProvenance
    );

    // Generated landing: no blocker -> GeneratedUnexplained; measured blocker -> MeasuredBlocker.
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), None),
        EndPadVerdict::GeneratedUnexplained
    );
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_blocked)),
        EndPadVerdict::MeasuredBlocker("metal or cut spacing, or abutment")
    );

    // Generated landing kept out by `no_notch_fill`: non-empty why -> StatedNoNotchFill;
    // empty why fails closed as GeneratedUnexplained.
    let mut unfilled = end("top", "");
    unfilled.status = EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL.into();
    unfilled.why = "notch stays".into();
    let signoff_unfilled = SignoffReport {
        end_pads: vec![unfilled.clone()],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_unfilled)),
        EndPadVerdict::StatedNoNotchFill("notch stays")
    );
    unfilled.why.clear();
    let signoff_unfilled_empty = SignoffReport {
        end_pads: vec![unfilled],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(
            &pad_finding(&v, Source::GENERATED),
            Some(&signoff_unfilled_empty)
        ),
        EndPadVerdict::GeneratedUnexplained
    );

    // Unspecified or unrecognized wire status fails closed as GeneratedUnexplained.
    for status in [
        EnumValue::Known(EndPadStatus::END_PAD_STATUS_UNSPECIFIED),
        EnumValue::Unknown(99),
    ] {
        let mut unknown = end("top", "");
        unknown.status = status;
        unknown.why = "should not explain".into();
        let signoff_unknown = SignoffReport {
            end_pads: vec![unknown],
            ..Default::default()
        };
        assert_eq!(
            classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_unknown)),
            EndPadVerdict::GeneratedUnexplained
        );
    }

    // Covered by `no_end_pads` statement regardless of source.
    let mut stated = end("top", "");
    stated.status = EndPadStatus::END_PAD_STATED_NO_END_PADS.into();
    stated.why = "tight pitch".into();
    let signoff_stated = SignoffReport {
        end_pads: vec![stated],
        ..Default::default()
    };
    for source in [Source::BLOCK, Source::GENERATED, Source::UNKNOWN] {
        assert_eq!(
            classify_end_pad(&pad_finding(&v, source), Some(&signoff_stated)),
            EndPadVerdict::StatedNoEndPads("tight pitch")
        );
    }
}

#[test]
fn multi_end_cuts_and_unrecognized_sources_classify_consistently() {
    let v = pad_marker();

    // Two ends: one measured blocker and one `no_notch_fill` -> `no_notch_fill` takes precedence.
    let mut end_x = end("top", "");
    end_x.along = "x".into();
    end_x.status = EndPadStatus::END_PAD_BLOCKED.into();
    end_x.why = "metal or cut spacing, or abutment".into();
    let mut end_y = end("top", "");
    end_y.along = "y".into();
    end_y.status = EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL.into();
    end_y.why = "keep notch".into();
    let signoff_both = SignoffReport {
        end_pads: vec![end_x.clone(), end_y],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_both)),
        EndPadVerdict::StatedNoNotchFill("keep notch")
    );

    // Mix of stated end and blocked end -> not all ends stated, so falls back to source.
    let mut end_stated = end("top", "");
    end_stated.along = "y".into();
    end_stated.status = EndPadStatus::END_PAD_STATED_NO_END_PADS.into();
    end_stated.why = "tight pitch".into();
    let signoff_mixed = SignoffReport {
        end_pads: vec![end_x, end_stated.clone()],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_mixed)),
        EndPadVerdict::MeasuredBlocker("metal or cut spacing, or abutment")
    );
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::BLOCK), Some(&signoff_mixed)),
        EndPadVerdict::BlockDrawn
    );

    // One end with no reason at all causes `end_reasons` to return `None` -> GeneratedUnexplained.
    let mut end_bare = end("top", "");
    end_bare.along = "x".into();
    let signoff_bare = SignoffReport {
        end_pads: vec![end_stated, end_bare],
        ..Default::default()
    };
    assert_eq!(
        classify_end_pad(&pad_finding(&v, Source::GENERATED), Some(&signoff_bare)),
        EndPadVerdict::GeneratedUnexplained
    );

    // Unrecognized wire source fails closed in `problems`, both with and without a block decline.
    let mut report = gf_report("DMF.5_Via1_Metal1", &[Source::UNKNOWN]);
    report.guideline_origins[0].source = EnumValue::Unknown(99);
    let words = gf(&report, &[], None).join(" ");
    assert!(words.contains("no recorded source"), "{words}");
    let with_decline = gf(&report, &[("DMF.5", vec![("DMF.5_Via1_Metal1", 1)])], None).join(" ");
    assert!(
        with_decline.contains("decline has no findings")
            && with_decline.contains("no recorded source"),
        "{with_decline}"
    );
}
