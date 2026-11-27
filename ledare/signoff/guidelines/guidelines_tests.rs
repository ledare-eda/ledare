//! The guidelines' verdict held to guidelines.py's words;
//! guidelines_test.py holds the binding to them, and the parity probe to
//! base's.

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
        kind: GUIDELINE.into(),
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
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

fn pad_finding(v: &Violation, source: i64) -> Finding<'_> {
    Finding {
        output: b"DMF.5_Via1_Metal1",
        violation: v,
        source,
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
                        source: 2
                    },
                    At {
                        output: 0,
                        violation: 1,
                        source: 1
                    },
                    At {
                        output: 2,
                        violation: 0,
                        source: 5
                    },
                ]
            ),
            (
                "G4",
                vec![At {
                    output: 1,
                    violation: 0,
                    source: 0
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
            output: b"O2",
            violation: &a,
            source: 0,
        },
        Finding {
            output: b"O1",
            violation: &b,
            source: 0,
        },
        Finding {
            output: b"O2",
            violation: &b,
            source: 0,
        },
    ];
    assert_eq!(output_counts(&findings), [(&b"O2"[..], 2), (&b"O1"[..], 1)]);
    assert_eq!(
        text(&places(&findings)),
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
        output: b"DFM.2_Metal2",
        violation: &v,
        source: 2,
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
    let f = pad_finding(&v, GENERATED);
    // A blocker that the pass measured.
    let mut blocked = end("top", "a");
    blocked.blocker = "no room".into();
    let mut signoff = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "no room");
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "");
    // A drawn or covered end is no end that the marker is of.
    signoff.end_pads[0].drawn = true;
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    signoff.end_pads[0].drawn = false;
    signoff.end_pads[0].blocker = ALREADY_COVERED.into();
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), "");
    // A statement of the drawing that draws it, the cut's.
    signoff.end_pads[0].blocker.clear();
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
        statement_why: "own".into(),
        ..end("top", "b")
    });
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "own");
    signoff.end_pad_landings[0].scope = "a".into();
    assert_eq!(stated_pad_why(&f, Some(&signoff)), "kept short");
    // A statement on another layer explains nothing.
    let other = Finding {
        output: b"DMF.5_Via2_Metal1",
        ..f
    };
    assert_eq!(stated_pad_why(&other, Some(&signoff)), "");
}

#[test]
fn a_fill_kept_out_by_a_statement() {
    let v = pad_marker();
    let f = pad_finding(&v, GENERATED);
    let mut kept = end("top", "a");
    kept.blocker = NO_NOTCH_FILL.into();
    kept.statement_why = "the notch stays".into();
    let signoff = SignoffReport {
        end_pads: vec![kept],
        ..Default::default()
    };
    assert_eq!(stated_fill_why(&f, Some(&signoff)), "the notch stays");
    assert_eq!(measured_pad_blocker(&f, Some(&signoff)), NO_NOTCH_FILL);
}

#[test]
fn ends_that_no_marker_flags() {
    let v = pad_marker();
    let f = pad_finding(&v, GENERATED);
    let mut far = end("top", "a");
    far.cut = Some(cut("via1", rect(50, 50, 60, 60))).into();
    let mut drawn = end("top", "a");
    drawn.drawn = true;
    // An end that the pass found already covered needs no marker.
    let mut covered = end("top", "a");
    covered.blocker = ALREADY_COVERED.into();
    let signoff = SignoffReport {
        end_pads: vec![end("top", "a"), far, drawn, end("sub", "a"), covered],
        ..Default::default()
    };
    assert_eq!(unflagged_ends(&[f], &signoff, "top"), [1]);
    assert_eq!(unflagged_ends(&[], &signoff, "top"), [0, 1]);
}

#[test]
fn python_s_lower_case() {
    assert_eq!(text(&python_lower("Via1".as_bytes())), "via1");
    // A character that Python 3.12's Unicode has no lower case of, and a
    // lone surrogate, as they are.
    assert_eq!(python_lower("\u{A7CB}A".as_bytes()), "\u{A7CB}a".as_bytes());
    assert_eq!(python_lower(b"\xed\xb2\x80A"), b"\xed\xb2\x80a");
    // A final sigma by its context.
    assert_eq!(text(&python_lower("ΣΑΣ".as_bytes())), "σας");
    assert_eq!(text(&python_lower("İ".as_bytes())), "i\u{307}");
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
    let path = b"p\xed\xb2\x80";
    let good = decline("G4", "w", vec![output(Some("o"), Some(2))]);
    assert_eq!(
        declines(path, std::slice::from_ref(&good), &[]).unwrap(),
        [(
            "G4".to_string(),
            vec![("o".to_string(), 2)],
            "w".to_string()
        )]
    );
    let refused = |entries: Vec<ExtractedGuideline>, earlier: &[&str]| -> Bytes {
        declines(path, &entries, earlier).unwrap_err()
    };
    assert_eq!(
        refused(
            vec![decline("\u{3000}", "w", vec![output(Some("o"), Some(1))])],
            &[]
        ),
        b"invalid guideline decline in p\xed\xb2\x80: '\\u3000'".to_vec()
    );
    assert_eq!(
        refused(
            vec![decline("G4", " ", vec![output(Some("o"), Some(1))])],
            &[]
        ),
        b"invalid guideline decline in p\xed\xb2\x80: 'G4'".to_vec()
    );
    assert_eq!(
        refused(vec![decline("G4", "w", vec![])], &[]),
        b"invalid guideline decline in p\xed\xb2\x80: 'G4'".to_vec()
    );
    assert_eq!(
        refused(vec![good.clone()], &["G4"]),
        b"duplicate guideline decline: G4".to_vec()
    );
    assert_eq!(
        refused(vec![good.clone(), good.clone()], &[]),
        b"duplicate guideline decline: G4".to_vec()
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
            [
                &b"invalid guideline output count for G4 in p\xed\xb2\x80: "[..],
                words.as_bytes()
            ]
            .concat()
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
    let (outside, errors) = scope(&found, &signoff, &[b"MC.1"]).unwrap();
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
        problems(&found, accepted, package, signoff)
            .unwrap()
            .iter()
            .map(|w| text(w))
            .collect()
    };
    assert_eq!(
        words(&[(b"G4", vec![(b"G4_a", 2)])], None),
        ["G5: 1 undeclined guideline finding(s): G5_a: top r v"]
    );
    assert_eq!(
        words(
            &[
                (b"G4", vec![(b"G4_a", 1), (b"G4_b", 1)]),
                (b"G5", vec![(b"G5_a", 1)])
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
                (b"G4", vec![(b"G4_a", 2)]),
                (b"G5", vec![(b"G5_a", 1)]),
                (b"G6", vec![])
            ],
            None
        ),
        ["G6: decline has no findings"]
    );
    // G13's lines that nothing explains, by kind, and its decline's counts.
    let line = |kind: &str, statement: &str, why: &str| G13LineFinding {
        cell: "top".into(),
        net: "n".into(),
        layer: "m1".into(),
        line: Some(rect(3, 4, 5, 6)).into(),
        kind: kind.into(),
        statement: statement.into(),
        why: why.into(),
        ..Default::default()
    };
    let signoff = SignoffReport {
        g13_lines: vec![
            line("", "", ""),
            line("space", "outcome", ""),
            line("", "least_widths", "stated"),
            line("other", "", ""),
        ],
        ..Default::default()
    };
    let declined: &Accepted<'_> = &[(b"G4", vec![(b"G4_a", 2)]), (b"G5", vec![(b"G5_a", 1)])];
    assert_eq!(
        words(declined, Some(&signoff)),
        [
            "G13: 1 line(s) with room for the relaxed figure and no statement, recorded \
             outcome or decline: top n m1 at (3, 4) nm",
            "G13: 1 pair(s) of nets' metal nearer than the relaxed space and no statement, \
             recorded outcome or decline: top n m1 at (3, 4) nm",
        ]
    );
    let with_g13 = |counts: Vec<(&'static [u8], i64)>| -> Vec<Pinned<'static>> {
        vec![
            (b"G4", vec![(b"G4_a", 2)]),
            (b"G5", vec![(b"G5_a", 1)]),
            (b"G13", counts),
        ]
    };
    assert_eq!(
        words(
            &with_g13(vec![
                (b"G13_m1", 1),
                (b"G13_space_m1", 1),
                (b"G13_other_m1", 1)
            ]),
            Some(&signoff)
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        words(&with_g13(vec![(b"G13_m1", 1)]), Some(&signoff)),
        [
            "G13: findings differ from the block's pinned output counts {'G13_m1': 1}; found \
          {'G13_m1': 1, 'G13_space_m1': 1, 'G13_other_m1': 1}"
        ]
    );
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
    let end_pads: &[&[u8]] = &[b"DMF.5"];
    let package = Package {
        end_pads,
        ..Package::default()
    };
    let signoff = SignoffReport {
        end_pads: vec![end("top", "a")],
        ..Default::default()
    };
    let words: Vec<String> = problems(&found, &[], package, Some(&signoff))
        .unwrap()
        .iter()
        .map(|w| text(w))
        .collect();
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
    far.statement_why = "w".into();
    let signoff = SignoffReport {
        end_pads: vec![far],
        ..Default::default()
    };
    let words: Vec<String> = problems(&found, &[], package, Some(&signoff))
        .unwrap()
        .iter()
        .map(|w| text(w))
        .collect();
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
    blocked.blocker = "no room".into();
    let signoff = SignoffReport {
        end_pads: vec![blocked],
        ..Default::default()
    };
    let near = pad_marker();
    assert_eq!(
        measured_pad_blocker(&pad_finding(&near, GENERATED), Some(&signoff)),
        "no room"
    );
    let off = violation(vec![place("top", Some(bounds(-2, 0, 10, 10)))]);
    assert_eq!(
        measured_pad_blocker(&pad_finding(&off, GENERATED), Some(&signoff)),
        ""
    );
}

/// A statement whose why is empty gives way to the outcome's own, as
/// `stated.get(...) or own.get(...)` reads them; and a fill's reason is a
/// `no_notch_fill` blocker's alone.
#[test]
fn an_empty_statement_and_another_blocker() {
    let v = pad_marker();
    let f = pad_finding(&v, GENERATED);
    let signoff = SignoffReport {
        end_pads: vec![EndPadFinding {
            statement_why: "own".into(),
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
    blocked.blocker = "no room".into();
    blocked.statement_why = "a why".into();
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
        problems(&found, accepted, Package::default(), None)
            .unwrap()
            .iter()
            .map(|w| text(w))
            .collect()
    };
    assert_eq!(
        words(&[(b"G4", vec![(b"G4_a", 1), (b"G4_b", 2)])]),
        Vec::<String>::new()
    );
    assert_eq!(
        words(&[(
            b"G4",
            vec![(b"G4_a", 1), (b"G4_b", 2), (b"z", 1), (b"y", 1)]
        )]),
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
    let lower = |text: &str| text_of_lower(text);
    assert_eq!(lower("AΣ\u{897}A"), "aς\u{897}a");
    assert_eq!(lower("AΣ\u{301}"), "aς\u{301}");
    assert_eq!(lower("AΣ\u{301}B"), "aσ\u{301}b");
    assert_eq!(lower("\u{301}Σ"), "\u{301}σ");
    assert_eq!(lower("ΣΣ"), "σς");
}

fn text_of_lower(text: &str) -> String {
    text_bytes(&python_lower(text.as_bytes()))
}

fn text_bytes(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}
