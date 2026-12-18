// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guideline deck's outputs, on table_test.py's cases of them
//! (PackageGuidelineTextTest's), and the matched cuts' intent scope.

use cell_rust_proto::ledare::{EndPadStatus, Rect, Shape, shape::Source};
use drc_proto::drc::{Place as DrcPlace, Rect as DrcRect, Rule, Violation};
use drc_report_rust_proto::ledare::GuidelineOrigin;
use report_rust_proto::ledare::{
    EndPadFinding, EndPadLanding, MatchedCutJudgement, StatedNoEndPad,
};
use rules_rust_proto::drc::RuleKind;

use super::*;

/// gf180mcuD's guideline of end pads (`PackageGuidelines.end_pads`).
fn end_pads() -> Package {
    Package {
        end_pads: vec!["DMF.5".into()],
        ..Package::default()
    }
}

fn output(name: &str, guideline: &str) -> Rule {
    Rule {
        name: name.into(),
        guideline: guideline.into(),
        kind: RuleKind::guideline.into(),
        ..Default::default()
    }
}

/// A DRC report of one DMF.5 finding, its landing's `source` (`_report`).
fn reported(source: Source) -> DrcReport {
    DrcReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        guideline_findings: 1,
        guidelines: vec![Rule {
            title: "Route end pads".into(),
            violations: vec![Violation {
                places: vec![DrcPlace {
                    cell: "toy".into(),
                    value: "cut at (1,2)".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..output("DMF.5_Via1_Metal1", "DMF.5")
        }],
        guideline_origins: vec![GuidelineOrigin {
            source: source.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn bounds(report: &mut DrcReport, x0: i64, y0: i64, x1: i64, y1: i64) {
    report.guidelines[0].violations[0].places[0].bounds_nm = DrcRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
    .into();
}

fn rating(line: &Line) -> Option<Rating> {
    line.rating.as_known()
}

#[test]
fn guideline_names_and_sources() {
    for (pdk, outputs, title, id) in [
        (
            "gf180mcuD",
            &["DF.1b"][..],
            "Diffusion resistor width",
            "DF.1b",
        ),
        (
            "gf180mcuD",
            &["PL.3b_LV", "PL.3b_MV"][..],
            "Gate spacing for low diffusion resistance",
            "PL.3b",
        ),
        (
            "sky130A",
            &["PRECISION_ROUTING_diff", "PRECISION_ROUTING_m2"][..],
            "Precision resistor routing keep-out",
            "PRECISION_ROUTING",
        ),
    ] {
        let report = DrcReport {
            cell: "toy".into(),
            pdk: pdk.into(),
            guidelines: outputs
                .iter()
                .map(|name| Rule {
                    title: title.into(),
                    description: format!("{name}: the deck's description"),
                    purposes: vec![
                        rules_rust_proto::drc::GuidelinePurpose::electrical_performance.into(),
                    ],
                    ..output(name, id)
                })
                .collect(),
            ..Default::default()
        };
        let found = package_guidelines(&report, &[], &Package::default(), None).expect("lines");
        assert_eq!(found.len(), 1, "{id}");
        assert_eq!(found[0].check, title);
        assert_eq!(
            found[0].by,
            format!("The DRC package's guideline deck ({id}); for electrical performance")
        );
        assert_eq!(rating(&found[0]), Some(Rating::OK));
        assert_eq!(found[0].key, id);
    }
}

#[test]
fn an_untitled_guideline_uses_its_report_description() {
    let report = DrcReport {
        cell: "toy".into(),
        pdk: "another".into(),
        guidelines: vec![Rule {
            description: "Diffusion spacing".into(),
            ..output("DF.1b", "DF.1b")
        }],
        ..Default::default()
    };
    let found = package_guidelines(&report, &[], &Package::default(), None).expect("lines");
    assert_eq!(found[0].check, "Diffusion spacing");
    assert!(found[0].by.contains("(DF.1b)"));
}

#[test]
fn a_guideline_that_ledare_judges_has_no_line_of_its_own() {
    let report = DrcReport {
        cell: "toy".into(),
        pdk: "toy".into(),
        guidelines: vec![output("DMF.3_Via1", "DMF.3")],
        ..Default::default()
    };
    let judged = Package {
        judged: ["DMF.3".to_string()].into_iter().collect(),
        ..Package::default()
    };
    assert!(
        package_guidelines(&report, &[], &judged, None)
            .expect("lines")
            .is_empty()
    );
    assert!(
        package_guidelines(&report, &[], &Package::default(), None)
            .expect("lines")
            .len()
            == 1
    );
}

#[test]
fn intent_scope_and_disagreements_surfaces_deck_mismatch_even_without_deck_output() {
    let matched: BTreeSet<String> = ["V1.4iii".to_string()].into_iter().collect();
    let signoff = SignoffReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        matched_cut_guidelines: vec![MatchedCutJudgement {
            output: "V1.4iii".into(),
            cut: Some(Rect {
                x0: 100,
                y0: 200,
                x1: 360,
                y1: 460,
                ..Rect::default()
            })
            .into(),
            enclosure_nm: 80,
            required_nm: 120,
            ..MatchedCutJudgement::default()
        }],
        ..SignoffReport::default()
    };
    // Deck has V1.4iii output with 0 violations -> disagrees with Ledare's 80 < 120 nm!
    let with_output = DrcReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        guidelines: vec![output("V1.4iii", "V1.4iii")],
        ..DrcReport::default()
    };
    let (scope, disagreements) =
        intent_scope_and_disagreements(&with_output, &signoff, &matched).expect("scoped");
    assert!(scope.is_some(), "expected scope sentence");
    assert!(
        disagreements.iter().any(|d| d.contains("disagree")),
        "expected disagreement: {disagreements:?}"
    );

    // Even when the deck omits the V1.4iii output altogether, disagreements still surface.
    let without_output = DrcReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        ..DrcReport::default()
    };
    let (scope_none, disagreements_none) =
        intent_scope_and_disagreements(&without_output, &signoff, &matched).expect("scoped");
    assert!(scope_none.is_none());
    assert!(
        disagreements_none.iter().any(|d| d.contains("disagree")),
        "expected disagreement without output: {disagreements_none:?}"
    );
}

#[test]
fn block_unknown_and_generated_provenance_text() {
    for (source, phrase) in [
        (Source::BLOCK, "block-drawn landings"),
        (Source::UNKNOWN, "untraceable landing provenance"),
        (Source::GENERATED, "no recorded blocker"),
    ] {
        let found = package_guidelines(&reported(source), &[], &end_pads(), None).expect("lines");
        let line = &found[0];
        assert!(line.result.contains(phrase), "{}", line.result);
        assert_eq!(line.check, "Route end pads");
        assert!(line.by.contains("(DMF.5)"));
        assert_eq!(line.basis.as_known(), Some(Basis::GUIDELINE));
        assert_eq!(rating(line), Some(Rating::NOT_FOLLOWED));
    }
}

/// A DFM.2 finding as `_report` makes it.
fn dfm2() -> DrcReport {
    let mut report = reported(Source::BLOCK);
    report.guidelines[0].name = "DFM.2_Metal3".into();
    report.guidelines[0].guideline = "DFM.2".into();
    report
}

#[test]
fn undeclined_finding_text() {
    let found = package_guidelines(&dfm2(), &[], &Package::default(), None).expect("lines");
    assert!(found[0].result.contains("no block decline"));
    assert!(found[0].result.contains("cut at (1,2)"));
    assert_eq!(rating(&found[0]), Some(Rating::NOT_FOLLOWED));
}

#[test]
fn declined_guideline_keeps_its_name_and_rule_source() {
    let mut report = dfm2();
    report.guidelines[0].title = "Metal routing width and spacing".into();
    let decline: Decline = (
        "DFM.2".into(),
        vec![("DFM.2_Metal3".into(), 1)],
        "Keep the compact routing".into(),
    );
    let found = package_guidelines(&report, &[decline], &Package::default(), None).expect("lines");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].check, "Metal routing width and spacing");
    assert!(found[0].by.contains("(DFM.2)"));
    assert!(
        found[0]
            .result
            .contains("declined by the block: Keep the compact routing")
    );
    assert_eq!(rating(&found[0]), Some(Rating::NOT_FOLLOWED));
}

/// The end of `g13_statements_are_visible_as_accepted_guidelines`: a
/// `no_end_pads` statement at a block-drawn landing's cut is accepted.
#[test]
fn a_stated_end_without_a_pad_is_accepted() {
    let mut report = reported(Source::BLOCK);
    bounds(&mut report, 1, 2, 2, 3);
    let cut = Shape {
        layer: "via1".into(),
        net: "clk".into(),
        rect: Rect {
            x0: 1,
            y0: 2,
            x1: 2,
            y1: 3,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let signoff = SignoffReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        stated_no_end_pads: vec![StatedNoEndPad {
            cell: "toy".into(),
            net: "clk".into(),
            metal: "m1".into(),
            cut: cut.clone().into(),
            why: "measured clock coupling".into(),
            ..Default::default()
        }],
        end_pad_landings: vec![EndPadLanding {
            cell: "toy".into(),
            cut: cut.into(),
            metal: "m1".into(),
            along: "y".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = package_guidelines(&report, &[], &end_pads(), Some(&signoff)).expect("lines");
    assert!(
        found[0]
            .result
            .contains("Accepts no_end_pads (1): measured clock coupling"),
        "{}",
        found[0].result
    );
    assert_eq!(rating(&found[0]), Some(Rating::NOT_FOLLOWED));
}

/// A sign-off report whose end-pad pass left `metal`'s end at a 260 nm cut
/// with `status` and `why`.
fn blocked(metal: &str, status: EndPadStatus, why: &str) -> SignoffReport {
    SignoffReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        end_pads: vec![EndPadFinding {
            cell: "toy".into(),
            metal: metal.into(),
            cut: Shape {
                layer: if metal == "m1" { "via1" } else { "contact" }.into(),
                net: "clk".into(),
                rect: Rect {
                    x0: 0,
                    y0: 0,
                    x1: 260,
                    y1: 260,
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            }
            .into(),
            status: status.into(),
            why: why.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn generated_pad_blocker_matches_polys_and_rounded_cut_boxes() {
    for (name, metal) in [("DMF.5_Via1_Metal1", "m1"), ("DMF.5_Contact_Poly2", "poly")] {
        let mut report = reported(Source::GENERATED);
        report.guidelines[0].name = name.into();
        bounds(&mut report, 0, 0, 261, 261);
        let signoff = blocked(
            metal,
            EndPadStatus::END_PAD_BLOCKED,
            "same-net notch spacing",
        );
        let found = package_guidelines(&report, &[], &end_pads(), Some(&signoff)).expect("lines");
        assert!(
            found[0].result.contains("same-net notch spacing"),
            "{}",
            found[0].result
        );
    }
}

/// A generated landing whose pad a `no_notch_fill` statement keeps out, as
/// it needs a same-net fill, shows as the statement's, Not followed with
/// its reason.
#[test]
fn a_pad_that_no_notch_fill_keeps_out_shows_its_reason() {
    let mut report = reported(Source::GENERATED);
    bounds(&mut report, 0, 0, 260, 260);
    let signoff = blocked(
        "m1",
        EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL,
        "measured clock coupling",
    );
    let found = package_guidelines(&report, &[], &end_pads(), Some(&signoff)).expect("lines");
    assert_eq!(
        found[0].result,
        "Accepts no_notch_fill (1): measured clock coupling"
    );
    assert_eq!(rating(&found[0]), Some(Rating::NOT_FOLLOWED));
}

/// A PDK's DRC judge configuration, by the variable that names it.
fn judge(variable: &str) -> judge_config_rust_proto::ledare::DrcJudgeConfig {
    crate::pool_shared::testing::read(variable)
}

/// The guidelines that G13 answers are the PDK's answer: gf180mcuD names
/// DFM.2 and DMF.5, sky130A neither. Where the PDK names no end pads'
/// guideline, a generated landing's finding is as any guideline's; under
/// another ID that a PDK names, it is G13's.
#[test]
fn g13s_guidelines_are_the_pdks() {
    let gf180 = package_of(&judge("GF180MCUD_DRC_JUDGE"));
    assert_eq!(
        (gf180.relaxed_widths.clone(), gf180.end_pads.clone()),
        (vec!["DFM.2".to_string()], vec!["DMF.5".to_string()])
    );
    let sky130 = package_of(&judge("SKY130A_DRC_JUDGE"));
    assert!(sky130.relaxed_widths.is_empty() && sky130.end_pads.is_empty());
    assert!(gf180.judged.contains("DMF.3") && gf180.matched.contains("CO.6iii"));
    let mut report = reported(Source::GENERATED);
    let plain = package_guidelines(&report, &[], &Package::default(), None).expect("lines");
    assert!(plain[0].result.contains("1 finding; no block decline"));
    assert!(!plain[0].result.contains("no recorded blocker"));
    report.guidelines[0].name = "XP.5_Via1_Metal1".into();
    report.guidelines[0].guideline = "XP.5".into();
    let named = Package {
        end_pads: vec!["XP.5".into()],
        ..Package::default()
    };
    let other = package_guidelines(&report, &[], &named, None).expect("lines");
    assert!(other[0].result.contains("no recorded blocker"));
    assert!(other[0].by.contains("(XP.5)"));
}

/// The matched cuts' line names the deck's findings outside its intent, of
/// each of its guideline IDs that the deck reports, and nothing where it
/// reports none; another line is left as it is.
#[test]
fn the_matched_cuts_intent_scope() {
    let mut report = DrcReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        guideline_findings: 2,
        guidelines: vec![Rule {
            violations: vec![
                Violation {
                    places: vec![DrcPlace {
                        cell: "toy".into(),
                        bounds_nm: DrcRect {
                            x0: 0,
                            y0: 0,
                            x1: 220,
                            y1: 220,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Violation {
                    places: vec![DrcPlace {
                        cell: "elsewhere".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..output("CO.6iii", "CO.6iii")
        }],
        guideline_origins: vec![GuidelineOrigin::default(), GuidelineOrigin::default()],
        ..Default::default()
    };
    let signoff = SignoffReport {
        cell: "toy".into(),
        matched_cut_guidelines: vec![MatchedCutJudgement {
            output: "CO.6iii".into(),
            cut: Rect {
                x0: 0,
                y0: 0,
                x1: 220,
                y1: 220,
                ..Default::default()
            }
            .into(),
            enclosure_nm: 10,
            required_nm: 50,
            ..Default::default()
        }],
        ..Default::default()
    };
    let matched = ["CO.6iii".to_string(), "V1.3iii".to_string()]
        .into_iter()
        .collect();
    let scope = intent_scope(&report, &signoff, &matched)
        .expect("a scope")
        .expect("of a deck's output");
    assert_eq!(
        scope,
        "Intent scope: matched devices' contacts and first vias, where resistance variation \
         matters to matching; guideline-deck findings outside it: CO.6iii 1"
    );
    let line = Line {
        key: "matched_cuts".into(),
        ..crate::words::single(
            "Matched cuts",
            "",
            crate::words::note("Every matched cut met."),
            Rating::OK,
        )
    };
    let with = scoped(line.clone(), &scope);
    assert_eq!(with.result, format!("Every matched cut met. {scope}"));
    assert!(with.joined);
    // Dispatches by key even when the PDK list customizes the display title.
    let renamed = Line {
        check: "Matched device cuts".into(),
        ..line.clone()
    };
    let with_renamed = scoped(renamed, &scope);
    assert_eq!(with_renamed.check, "Matched device cuts");
    assert_eq!(
        with_renamed.result,
        format!("Every matched cut met. {scope}")
    );
    let other = Line {
        key: "redundant_cuts".into(),
        check: "Redundant cuts".into(),
        ..line
    };
    assert_eq!(scoped(other.clone(), &scope), other);
    report.guidelines[0].guideline = "DF.1b".into();
    assert_eq!(intent_scope(&report, &signoff, &matched), Ok(None));
}

/// An end pads' line's items are its findings in the report's order,
/// whatever its sentences group them by: a block-drawn landing's before a
/// generated one's, as the report gives them (the review of MR 4, case
/// 3).
#[test]
fn end_pad_items_keep_the_reports_order() {
    let mut report = reported(Source::BLOCK);
    let generated = report.guidelines[0].violations[0].clone();
    report.guidelines[0].violations.push(generated);
    report.guideline_origins.push(GuidelineOrigin {
        source: Source::GENERATED.into(),
        ..Default::default()
    });
    report.guideline_findings = 2;
    let found = package_guidelines(&report, &[], &end_pads(), None).expect("lines");
    let details: Vec<&str> = found[0].items.iter().map(|i| i.detail.as_str()).collect();
    assert_eq!(details, ["block", "generated"]);
    assert!(
        found[0]
            .result
            .find("no recorded blocker")
            .is_some_and(|at| at < found[0].result.find("block-drawn").expect("block's"))
    );
}

/// What the items' contract finds of `line`: the gate's block of the
/// family and every family's contract (gate.rs).
fn contract(line: &Line) -> Vec<String> {
    let mut found = crate::gate::contract_of(line);
    found.extend(crate::gate::drc_family_problems(line));
    found
}

/// The items' contract of the guideline deck's outputs, from known reports:
/// each finding over, accepted by what explains it, by the word of its
/// statement, the end-pad pass's measured blocker, or the block's decline;
/// each place in the frame of the cell that KLayout gives it in, "" of the
/// top cell, a box, and no place of the top cell's that says nothing more.
/// Each mutation of the structure, the words left alone, is refused.
#[test]
fn the_items_contract() {
    // A stated end, a no_notch_fill statement's and a measured blocker's.
    let mut stated = reported(Source::GENERATED);
    bounds(&mut stated, 0, 0, 260, 260);
    let by = |report: &DrcReport, signoff: &SignoffReport| {
        let found = package_guidelines(report, &[], &end_pads(), Some(signoff)).expect("lines");
        let item = &found[0].items[0];
        assert_eq!(
            contract(&found[0]),
            Vec::<String>::new(),
            "{}",
            found[0].result
        );
        (item.accepted_by.clone(), item.accepted.clone(), item.over)
    };
    assert_eq!(
        by(
            &stated,
            &blocked("m1", EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL, "coupling"),
        ),
        ("no_notch_fill".to_string(), "coupling".to_string(), true)
    );
    assert_eq!(
        by(
            &stated,
            &blocked(
                "m1",
                EndPadStatus::END_PAD_BLOCKED,
                "same-net notch spacing"
            ),
        ),
        (
            "pad_blocker".to_string(),
            "same-net notch spacing".to_string(),
            true
        )
    );
    // A finding of a placed cell's own, in its frame; the top cell's, of no
    // place where KLayout gives no box.
    let mut placed = dfm2();
    placed.guidelines[0].violations[0].places = vec![
        DrcPlace {
            cell: "inv_1a2b".into(),
            bounds_nm: DrcRect {
                x0: 1,
                y0: 2,
                x1: 3,
                y1: 4,
                ..Default::default()
            }
            .into(),
            ..Default::default()
        },
        DrcPlace {
            cell: "toy".into(),
            ..Default::default()
        },
    ];
    let decline: Decline = ("DFM.2".into(), Vec::new(), "load".into());
    let found = package_guidelines(&placed, &[decline], &Package::default(), None).expect("lines");
    let item = &found[0].items[0];
    assert_eq!(
        (
            item.accepted_by.as_str(),
            item.accepted.as_str(),
            item.over,
            item.places.len(),
            item.places[0].frame.as_str(),
            item.places[0].cell.as_str()
        ),
        ("guideline_decline", "load", true, 1, "inv_1a2b", "")
    );
    assert_eq!(contract(&found[0]), Vec::<String>::new());
    type Change = fn(&mut Line);
    let changes: [(&str, Change); 5] = [
        ("its acceptance doesn't count its items", |l| {
            l.items[0].accepted_by.clear();
            l.items[0].accepted.clear();
        }),
        // A decline counts the findings that it accepts and bounds none.
        ("its item `DFM.2_Metal3` has a bound of no entry's", |l| {
            l.items[0].at_most = Some(1.5)
        }),
        (
            "its item `DFM.2_Metal3` isn't of its line's kinds, or accepted so",
            |l| l.items[0].over = false,
        ),
        (
            "its item `DFM.2_Metal3` isn't of its line's kinds, or accepted so",
            |l| l.items[0].places[0].cell = std::mem::take(&mut l.items[0].places[0].frame),
        ),
        ("its item `DFM.2_Metal3` has an empty place", |l| {
            l.items[0].places.push(Place::default())
        }),
    ];
    for (problem, change) in changes {
        let mut changed = found[0].clone();
        change(&mut changed);
        let problems = contract(&changed);
        assert!(
            problems.iter().any(|p| p == problem),
            "{problem}: {problems:?}"
        );
    }
}

/// Every rule of the items' contract that a guideline deck output's line
/// meets, on edge inputs (the re-check of C1's fixes): a finding of the top
/// cell without a box, of another cell, of an empty cell, one again; a
/// decline of an empty reason; statements, fills and blockers of empty
/// reasons. Each composed line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    let mut placed = dfm2();
    let place = |cell: &str, boxed: bool| DrcPlace {
        cell: cell.into(),
        bounds_nm: boxed
            .then(|| DrcRect {
                x1: 1,
                y1: 1,
                ..Default::default()
            })
            .into(),
        ..Default::default()
    };
    placed.guidelines[0].violations = vec![
        Violation {
            places: vec![place("toy", false), place("inner", true), place("", true)],
            ..Default::default()
        },
        Violation {
            places: vec![place("toy", true)],
            ..Default::default()
        },
        Violation {
            places: vec![place("toy", true)],
            ..Default::default()
        },
    ];
    placed.guideline_findings = 3;
    placed.guideline_origins = vec![GuidelineOrigin::default(); 3];
    for decline in [
        Vec::new(),
        vec![("DFM.2".to_string(), Vec::new(), String::new())],
    ] {
        let found =
            package_guidelines(&placed, &decline, &Package::default(), None).expect("lines");
        for line in &found {
            holds(line, "dfm2");
        }
    }
    let mut stated = reported(Source::GENERATED);
    bounds(&mut stated, 0, 0, 260, 260);
    for (status, why) in [
        (EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL, ""),
        (EndPadStatus::END_PAD_STATUS_UNSPECIFIED, ""),
        (EndPadStatus::END_PAD_BLOCKED, "a blocker"),
    ] {
        let found =
            package_guidelines(&stated, &[], &end_pads(), Some(&blocked("m1", status, why)))
                .expect("lines");
        holds(&found[0], &format!("{status:?} {why:?}"));
    }
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): findings titled so, of cells named so and of values so; declines of such reasons; end pads' blockers and statements' reasons so.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    let place = |cell: &str, value: &str| DrcPlace {
        cell: cell.into(),
        value: value.into(),
        bounds_nm: DrcRect {
            x1: 1,
            y1: 1,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let mut placed = dfm2();
            placed.guidelines[0].title = name.into();
            placed.guidelines[0].violations = vec![
                Violation {
                    places: vec![place(name, why), place("toy", name)],
                    ..Default::default()
                },
                Violation {
                    places: vec![place("X11", why)],
                    ..Default::default()
                },
            ];
            placed.guideline_findings = 2;
            placed.guideline_origins = vec![GuidelineOrigin::default(); 2];
            for decline in [
                Vec::new(),
                vec![("DFM.2".to_string(), Vec::new(), why.to_string())],
            ] {
                let found = package_guidelines(&placed, &decline, &Package::default(), None)
                    .expect("lines");
                for line in &found {
                    holds(line, &format!("dfm2 {name:?} {why:?}"));
                }
            }
        }
    }
    let mut stated = reported(Source::GENERATED);
    bounds(&mut stated, 0, 0, 260, 260);
    for why in crate::gate::HOSTILE {
        for status in [
            EndPadStatus::END_PAD_BLOCKED,
            EndPadStatus::END_PAD_STATED_NO_END_PADS,
            EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL,
        ] {
            let found =
                package_guidelines(&stated, &[], &end_pads(), Some(&blocked("m1", status, why)))
                    .expect("lines");
            holds(&found[0], &format!("{status:?} {why:?}"));
        }
    }
}

/// The guideline deck's decline of findings, which the gate reads by its
/// count's opening and its reason's phrase (`drc_family_problems`), of
/// none, one and two findings and a reason of any words (the gate-words
/// review's, of every word): each composed line passes the whole gate.
#[test]
fn a_decline_of_any_count_and_words() {
    let words = crate::gate::HOSTILE.iter().map(|w| w.to_string()).chain(
        [
            "; at ",
            "; declined by the block: x; at y",
            "åäö 漢字",
            " reason ",
        ]
        .map(String::from),
    );
    for why in words {
        for count in 0..=2 {
            let mut report = dfm2();
            let violation = report.guidelines[0].violations[0].clone();
            report.guidelines[0].violations = vec![violation; count];
            report.guideline_findings = count as i64;
            report.guideline_origins = vec![GuidelineOrigin::default(); count];
            let decline = [("DFM.2".to_string(), Vec::new(), why.clone())];
            for line in
                package_guidelines(&report, &decline, &Package::default(), None).expect("lines")
            {
                assert_eq!(
                    crate::gate::consistent_line(&line),
                    Vec::<String>::new(),
                    "{count} {why:?}: {}",
                    line.result
                );
            }
        }
    }
}

/// The kept rules of this family's decline of findings (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the decline's reason, a finding's cell and value, and the guideline's title, of none, one and two findings, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, holds_of_every_field};
    type R = (DrcReport, String);
    let fields: Vec<Field<R>> = vec![
        (
            "the decline's reason",
            Box::new(|r: &mut R, w: &str| r.1 = w.into()),
        ),
        (
            "a finding's cell",
            Box::new(|r: &mut R, w: &str| {
                for v in &mut r.0.guidelines[0].violations {
                    v.places[0].cell = w.into();
                }
            }),
        ),
        (
            "a finding's value",
            Box::new(|r: &mut R, w: &str| {
                for v in &mut r.0.guidelines[0].violations {
                    v.places[0].value = w.into();
                }
            }),
        ),
        (
            "the title",
            Box::new(|r: &mut R, w: &str| r.0.guidelines[0].title = w.into()),
        ),
    ];
    for count in 1..=2 {
        let mut report = dfm2();
        let violation = report.guidelines[0].violations[0].clone();
        report.guidelines[0].violations = vec![violation; count];
        report.guideline_findings = count as i64;
        report.guideline_origins = vec![GuidelineOrigin::default(); count];
        holds_of_every_field(&(report, "why".to_string()), &fields, |(report, why)| {
            package_guidelines(
                report,
                &[("DFM.2".to_string(), Vec::new(), why.clone())],
                &Package::default(),
                None,
            )
        });
    }
}

#[test]
fn package_guidelines_inheritance_generic_dfm2_and_dmf5_pass_gate() {
    use drc_report_rust_proto::ledare::DirectPlacement;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use guidelines::{GuidelineChildBaseline, GuidelineInheritanceInputs};
    use placement_transform_rust_proto::ledare::PlacementTransform;
    use report_rust_proto::ledare::{StatedLeastWidth, TestedChild};
    use signoff_table_rust_proto::ledare::signoff::table::sentence::Of as Says;

    let block = Block {
        label: "//blocks/parent:parent".into(),
        ..Block::default()
    };
    let inputs = EffectiveInputs::default();
    let child_drc = DrcReport {
        pdk: "gf180mcuD".into(),
        cell: "child_c".into(),
        guidelines: vec![
            Rule {
                violations: vec![Violation {
                    places: vec![DrcPlace {
                        cell: "child_c".into(),
                        role: "marker".into(),
                        value: "box: (0.1,0.2;0.3,0.4)".into(),
                        bounds_nm: DrcRect {
                            x0: 100,
                            y0: 200,
                            x1: 300,
                            y1: 400,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..output("PL.3b_LV", "PL.3b")
            },
            Rule {
                violations: vec![Violation {
                    places: vec![DrcPlace {
                        cell: "child_c".into(),
                        role: "marker".into(),
                        value: "box: (0,0;0.23,1)".into(),
                        bounds_nm: DrcRect {
                            x0: 0,
                            y0: 0,
                            x1: 230,
                            y1: 1000,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..output("DFM.2_Metal1", "DFM.2")
            },
            Rule {
                violations: vec![Violation {
                    places: vec![DrcPlace {
                        cell: "child_c".into(),
                        role: "marker".into(),
                        value: "box: (0,0;0.26,0.26)".into(),
                        bounds_nm: DrcRect {
                            x0: 0,
                            y0: 0,
                            x1: 260,
                            y1: 260,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..output("DMF.5_Via1_Metal1", "DMF.5")
            },
        ],
        guideline_findings: 3,
        guideline_origins: vec![
            GuidelineOrigin {
                source: Source::BLOCK.into(),
                ..Default::default()
            };
            3
        ],
        ..Default::default()
    };
    let child_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "child_c".into(),
        ..Default::default()
    };
    let parent_drc = DrcReport {
        pdk: "gf180mcuD".into(),
        cell: "parent_c".into(),
        guidelines: vec![
            // Wholly inherited PL.3b
            Rule {
                violations: vec![Violation {
                    places: vec![DrcPlace {
                        cell: "parent_c".into(),
                        role: "marker".into(),
                        value: "box: (1.1,2.2;1.3,2.4)".into(),
                        bounds_nm: DrcRect {
                            x0: 1100,
                            y0: 2200,
                            x1: 1300,
                            y1: 2400,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..output("PL.3b_LV", "PL.3b")
            },
            // Mixed DFM.2: 1 inherited + 1 parent stated + 1 parent declined
            Rule {
                violations: vec![
                    Violation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (1,2;1.23,3)".into(),
                            bounds_nm: DrcRect {
                                x0: 1000,
                                y0: 2000,
                                x1: 1230,
                                y1: 3000,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Violation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (5,5;5.23,6)".into(),
                            bounds_nm: DrcRect {
                                x0: 5000,
                                y0: 5000,
                                x1: 5230,
                                y1: 6000,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Violation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (8,8;8.23,9)".into(),
                            bounds_nm: DrcRect {
                                x0: 8000,
                                y0: 8000,
                                x1: 8230,
                                y1: 9000,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..output("DFM.2_Metal1", "DFM.2")
            },
            // Mixed DMF.5: 1 inherited BLOCK + 1 own BLOCK
            Rule {
                violations: vec![
                    Violation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (1,2;1.26,2.26)".into(),
                            bounds_nm: DrcRect {
                                x0: 1000,
                                y0: 2000,
                                x1: 1260,
                                y1: 2260,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Violation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (9,9;9.26,9.26)".into(),
                            bounds_nm: DrcRect {
                                x0: 9000,
                                y0: 9000,
                                x1: 9260,
                                y1: 9260,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..output("DMF.5_Via1_Metal1", "DMF.5")
            },
        ],
        guideline_findings: 6,
        guideline_origins: vec![
            GuidelineOrigin {
                source: Source::BLOCK.into(),
                ..Default::default()
            };
            6
        ],
        placements: vec![DirectPlacement {
            instance: "XC".into(),
            cell: "child_c".into(),
            transform: Some(PlacementTransform {
                x: 1000,
                y: 2000,
                rotation: 0,
                mirror: false,
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "parent_c".into(),
        tested_children: vec![TestedChild {
            instance: "XC".into(),
            field: "c1".into(),
            target: "//blocks/child:child".into(),
            ..Default::default()
        }],
        stated_least_widths: vec![StatedLeastWidth {
            cell: "parent_c".into(),
            layer: "m1".into(),
            line: Some(Rect {
                x0: 5000,
                y0: 5000,
                x1: 5230,
                y1: 6000,
                ..Default::default()
            })
            .into(),
            why: "tight bus".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pkg = Package {
        relaxed_widths: vec!["DFM.2".into()],
        end_pads: vec!["DMF.5".into()],
        ..Package::default()
    };
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c1",
            target: "//blocks/child:child",
            inputs: &inputs,
            drc: Some(&child_drc),
            signoff: Some(&child_so),
        }],
    };
    let declines = vec![
        (
            "DFM.2".into(),
            vec![("DFM.2_Metal1".into(), 2)],
            "parent wire".into(),
        ),
        (
            "DMF.5".into(),
            vec![("DMF.5_Via1_Metal1".into(), 2)],
            "parent cut".into(),
        ),
    ];
    let lines = package_guidelines_with_inheritance(
        &parent_drc,
        &declines,
        &pkg,
        Some(&parent_so),
        &block,
        &inh,
    )
    .expect("lines");
    assert_eq!(lines.len(), 3);
    for line in &lines {
        assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "key={} result={}",
            line.key,
            line.result
        );
    }

    // Generic package-deck guideline (PL.3b) inherits cleanly with relative link.
    let pl3b = lines.iter().find(|l| l.key == "PL.3b").unwrap();
    assert!(
        pl3b.sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
        "expected Inherited sentence on PL.3b: {}",
        pl3b.result
    );
    assert!(
        pl3b.result.contains("../child/child_signoff.md"),
        "expected relative child link on PL.3b: {}",
        pl3b.result
    );
    assert_eq!(pl3b.items.len(), 1);
    assert_eq!(pl3b.items[0].accepted_by, "inherited");
    assert_eq!(pl3b.items[0].places[0].cell, "XC");
    assert_eq!(pl3b.items[0].places[0].child, "//blocks/child:child");
    assert!(pl3b.items[0].places[0].frame.is_empty());

    // Unexplained DFM.2 and BLOCK DMF.5 stay conservatively parent-owned (no
    // Inherited sentence, accepted only by parent's own least_widths/decline).
    for key in ["DFM.2", "DMF.5"] {
        let row = lines.iter().find(|l| l.key == key).unwrap();
        assert!(
            !row.sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
            "{key} must stay parent-owned: {}",
            row.result
        );
        assert!(
            row.items.iter().all(|i| i.accepted_by != "inherited"),
            "{key} items must not be inherited: {:?}",
            row.items
        );
    }
    let dfm2 = lines.iter().find(|l| l.key == "DFM.2").unwrap();
    assert_eq!(dfm2.items.len(), 3);
    assert_eq!(dfm2.items[0].accepted_by, "guideline_decline");
    assert_eq!(dfm2.items[1].accepted_by, "least_widths");
    assert_eq!(dfm2.items[2].accepted_by, "guideline_decline");
    let dmf5 = lines.iter().find(|l| l.key == "DMF.5").unwrap();
    assert_eq!(dmf5.items.len(), 2);
    assert!(
        dmf5.items
            .iter()
            .all(|i| i.accepted_by == "guideline_decline")
    );
}

#[test]
fn dmf5_unknown_item_stays_unaccepted_with_block_decline_and_passes_gate() {
    let report = DrcReport {
        cell: "parent_c".into(),
        pdk: "gf180mcuD".into(),
        guideline_findings: 2,
        guidelines: vec![Rule {
            title: "Route end pads".into(),
            violations: vec![
                Violation {
                    places: vec![DrcPlace {
                        cell: "parent_c".into(),
                        role: "marker".into(),
                        value: "box: (1,2;1.26,2.26)".into(),
                        bounds_nm: DrcRect {
                            x0: 1000,
                            y0: 2000,
                            x1: 1260,
                            y1: 2260,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Violation {
                    places: vec![DrcPlace {
                        cell: "parent_c".into(),
                        role: "marker".into(),
                        value: "box: (5,6;5.26,6.26)".into(),
                        bounds_nm: DrcRect {
                            x0: 5000,
                            y0: 6000,
                            x1: 5260,
                            y1: 6260,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..output("DMF.5_Via1_Metal1", "DMF.5")
        }],
        guideline_origins: vec![
            GuidelineOrigin {
                source: Source::BLOCK.into(),
                ..Default::default()
            },
            GuidelineOrigin {
                source: Source::UNKNOWN.into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let decline: Decline = (
        "DMF.5".into(),
        vec![("DMF.5_Via1_Metal1".into(), 1)],
        "hand-drawn pad".into(),
    );
    let found = package_guidelines(&report, &[decline], &end_pads(), None).expect("lines");
    assert_eq!(found.len(), 1);
    let linked = crate::accepts::link(found[0].clone());
    assert_eq!(
        crate::gate::consistent_line(&found[0]),
        Vec::<String>::new(),
        "result={}",
        found[0].result
    );
    assert_eq!(linked.items.len(), 2);
    // BLOCK item is accepted by the block decline and linked to the decline sentence.
    assert_eq!(linked.items[0].detail, "block");
    assert_eq!(linked.items[0].accepted_by, "guideline_decline");
    assert_eq!(linked.items[0].accepted, "hand-drawn pad");
    assert!(linked.items[0].acceptance.is_some());
    // UNKNOWN item stays strictly unaccepted (never linked to the decline).
    assert_eq!(linked.items[1].detail, "unknown");
    assert!(linked.items[1].accepted_by.is_empty());
    assert!(linked.items[1].accepted.is_empty());
    assert_eq!(linked.items[1].acceptance, None);
}

#[test]
fn end_pad_unrecognized_wire_source_fails_closed_as_untraceable() {
    let mut report = reported(Source::UNKNOWN);
    report.guideline_origins[0].source = 99.into();
    let decline: Decline = (
        "DMF.5".into(),
        vec![("DMF.5_Via1_Metal1".into(), 1)],
        "hand-drawn pad".into(),
    );
    let found = package_guidelines(&report, &[decline], &end_pads(), None).expect("lines");
    assert_eq!(found.len(), 1);
    assert_eq!(
        crate::gate::consistent_line(&found[0]),
        Vec::<String>::new(),
        "result={}",
        found[0].result
    );
    assert!(
        found[0].result.contains("untraceable landing provenance"),
        "result={}",
        found[0].result
    );
    assert_eq!(found[0].items[0].detail, "");
    assert!(found[0].items[0].accepted_by.is_empty());
}

#[test]
fn judge_table_and_gate_agree_across_all_end_pad_statuses_and_sources() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, Enumeration};
    use guidelines::{EndPadVerdict, Finding, Package as JudgePackage, classify_end_pad, problems};

    let statuses: Vec<EnumValue<EndPadStatus>> = EndPadStatus::values()
        .iter()
        .copied()
        .map(EnumValue::Known)
        .chain(std::iter::once(EnumValue::Unknown(99)))
        .collect();
    let sources: Vec<EnumValue<Source>> = Source::values()
        .iter()
        .copied()
        .map(EnumValue::Known)
        .chain(std::iter::once(EnumValue::Unknown(99)))
        .collect();
    let judge_pkg = JudgePackage {
        judged: &[],
        matched: &[],
        relaxed_widths: &[],
        end_pads: &["DMF.5"],
    };

    let mut seen_verdicts: BTreeSet<&'static str> = BTreeSet::new();
    for &status in &statuses {
        for why in ["", "tight pitch"] {
            let mut signoff = blocked("m1", EndPadStatus::END_PAD_STATUS_UNSPECIFIED, why);
            signoff.end_pads[0].status = status;
            for &source in &sources {
                // Independently derive the expected verdict from `(status, why, source)`
                // rather than reading it back from `classify_end_pad`.
                let expected_verdict = if status.as_known()
                    == Some(EndPadStatus::END_PAD_STATED_NO_END_PADS)
                    && !why.is_empty()
                {
                    EndPadVerdict::StatedNoEndPads(why)
                } else {
                    match source.as_known() {
                        Some(Source::GENERATED) => match status.as_known() {
                            Some(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL) if !why.is_empty() => {
                                EndPadVerdict::StatedNoNotchFill(why)
                            }
                            Some(EndPadStatus::END_PAD_BLOCKED) if !why.is_empty() => {
                                EndPadVerdict::MeasuredBlocker(why)
                            }
                            _ => EndPadVerdict::GeneratedUnexplained,
                        },
                        Some(Source::BLOCK) => EndPadVerdict::BlockDrawn,
                        Some(Source::UNKNOWN) | None => EndPadVerdict::UnknownProvenance,
                    }
                };
                seen_verdicts.insert(match expected_verdict {
                    EndPadVerdict::StatedNoEndPads(_) => "StatedNoEndPads",
                    EndPadVerdict::StatedNoNotchFill(_) => "StatedNoNotchFill",
                    EndPadVerdict::MeasuredBlocker(_) => "MeasuredBlocker",
                    EndPadVerdict::GeneratedUnexplained => "GeneratedUnexplained",
                    EndPadVerdict::UnknownProvenance => "UnknownProvenance",
                    EndPadVerdict::BlockDrawn => "BlockDrawn",
                });

                let mut report = reported(Source::UNKNOWN);
                report.guideline_origins[0].source = source;
                bounds(&mut report, 0, 0, 260, 260);
                let finding = Finding {
                    output: "DMF.5_Via1_Metal1",
                    violation: &report.guidelines[0].violations[0],
                    source,
                };
                assert_eq!(
                    classify_end_pad(&finding, Some(&signoff)),
                    expected_verdict,
                    "classify_end_pad mismatch for status={status:?} why={why:?} source={source:?}"
                );
                for declined in [false, true] {
                    let table_declines: Vec<Decline> = if declined {
                        vec![(
                            "DMF.5".into(),
                            vec![("DMF.5_Via1_Metal1".into(), 1)],
                            "hand-drawn pad".into(),
                        )]
                    } else {
                        Vec::new()
                    };
                    let judge_declines: Vec<(&str, Vec<(&str, i64)>)> = if declined {
                        vec![("DMF.5", vec![("DMF.5_Via1_Metal1", 1)])]
                    } else {
                        Vec::new()
                    };
                    let judge_problems =
                        problems(&report, &judge_declines, judge_pkg, Some(&signoff))
                            .expect("problems");
                    let expect_judge_ok = match expected_verdict {
                        EndPadVerdict::StatedNoEndPads(_)
                        | EndPadVerdict::StatedNoNotchFill(_)
                        | EndPadVerdict::MeasuredBlocker(_) => !declined,
                        EndPadVerdict::BlockDrawn => declined,
                        EndPadVerdict::GeneratedUnexplained | EndPadVerdict::UnknownProvenance => {
                            false
                        }
                    };
                    assert_eq!(
                        judge_problems.is_empty(),
                        expect_judge_ok,
                        "judge mismatch for status={status:?} why={why:?} source={source:?} declined={declined} expected={expected_verdict:?}: {judge_problems:?}"
                    );

                    let lines =
                        package_guidelines(&report, &table_declines, &end_pads(), Some(&signoff))
                            .expect("package_guidelines");
                    assert_eq!(lines.len(), 1);
                    let line = &lines[0];
                    assert_eq!(
                        crate::gate::consistent_line(line),
                        Vec::<String>::new(),
                        "gate mismatch for status={status:?} why={why:?} source={source:?} declined={declined}: {}",
                        line.result
                    );
                    assert_eq!(line.items.len(), 1);
                    let want_by = match expected_verdict {
                        EndPadVerdict::StatedNoEndPads(_) => "no_end_pads",
                        EndPadVerdict::StatedNoNotchFill(_) => "no_notch_fill",
                        EndPadVerdict::MeasuredBlocker(_) => "pad_blocker",
                        EndPadVerdict::BlockDrawn if declined => "guideline_decline",
                        EndPadVerdict::BlockDrawn
                        | EndPadVerdict::GeneratedUnexplained
                        | EndPadVerdict::UnknownProvenance => "",
                    };
                    assert_eq!(
                        line.items[0].accepted_by, want_by,
                        "table accepted_by mismatch for status={status:?} why={why:?} source={source:?} declined={declined} expected={expected_verdict:?}"
                    );
                }
            }
        }
    }
    assert_eq!(
        seen_verdicts.len(),
        6,
        "matrix must exercise all six EndPadVerdict variants: {seen_verdicts:?}"
    );
}
