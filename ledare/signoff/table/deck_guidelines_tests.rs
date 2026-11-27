//! The guideline deck's outputs, on table_test.py's cases of them
//! (PackageGuidelineTextTest's), and the matched cuts' intent scope.

use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{Rect, Shape};
use drc_proto::drc::{Place as DrcPlace, Rect as DrcRect, Rule, Violation};
use drc_report_rust_proto::ledare::GuidelineOrigin;
use report_rust_proto::ledare::{
    EndPadFinding, EndPadLanding, MatchedCutJudgement, StatedNoEndPad,
};

use super::*;

/// The `RuleKind` of a guideline (rules.proto).
const GUIDELINE: i32 = 1;

/// `Shape.Source`'s values (cell.proto).
const SOURCE_BLOCK: i32 = 2;
const SOURCE_UNKNOWN: i32 = 0;
const SOURCE_GENERATED: i32 = 1;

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
        kind: GUIDELINE.into(),
        ..Default::default()
    }
}

/// A DRC report of one DMF.5 finding, its landing's `source` (`_report`).
fn reported(source: i32) -> DrcReport {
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
    assert_eq!(
        package_guidelines(&report, &[], &Package::default(), None)
            .expect("lines")
            .len(),
        1
    );
}

#[test]
fn block_unknown_and_generated_provenance_text() {
    for (source, phrase) in [
        (SOURCE_BLOCK, "block-drawn landings"),
        (SOURCE_UNKNOWN, "untraceable landing provenance"),
        (SOURCE_GENERATED, "no recorded blocker"),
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
    let mut report = reported(SOURCE_BLOCK);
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
    let mut report = reported(SOURCE_BLOCK);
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
/// without a pad, for `blocker`.
fn blocked(metal: &str, blocker: &str, why: &str) -> SignoffReport {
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
            blocker: blocker.into(),
            statement_why: why.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn generated_pad_blocker_matches_polys_and_rounded_cut_boxes() {
    for (name, metal) in [("DMF.5_Via1_Metal1", "m1"), ("DMF.5_Contact_Poly2", "poly")] {
        let mut report = reported(SOURCE_GENERATED);
        report.guidelines[0].name = name.into();
        bounds(&mut report, 0, 0, 261, 261);
        let signoff = blocked(metal, "same-net notch spacing", "");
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
    let mut report = reported(SOURCE_GENERATED);
    bounds(&mut report, 0, 0, 260, 260);
    let signoff = blocked("m1", "no_notch_fill", "measured clock coupling");
    let found = package_guidelines(&report, &[], &end_pads(), Some(&signoff)).expect("lines");
    assert_eq!(
        found[0].result,
        "Accepts no_notch_fill (1): measured clock coupling"
    );
    assert_eq!(rating(&found[0]), Some(Rating::NOT_FOLLOWED));
}

/// A PDK's answers of the table's set, by the variable that names them.
fn answers(variable: &str) -> Signoff {
    let rlocation = std::env::var(variable).expect("set");
    let path: PathBuf = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
        &std::fs::read(path).expect("read"),
    )
    .expect("decoded")
    .answers
    .as_option()
    .cloned()
    .expect("a catalogue")
}

/// The guidelines that G13 answers are the PDK's answer: gf180mcuD names
/// DFM.2 and DMF.5, sky130A neither. Where the PDK names no end pads'
/// guideline, a generated landing's finding is as any guideline's; under
/// another ID that a PDK names, it is G13's.
#[test]
fn g13s_guidelines_are_the_pdks() {
    let gf180 = package_of(&answers("GF180MCUD_ANSWERS"));
    assert_eq!(
        (gf180.relaxed_widths.clone(), gf180.end_pads.clone()),
        (vec!["DFM.2".to_string()], vec!["DMF.5".to_string()])
    );
    let sky130 = package_of(&answers("SKY130A_ANSWERS"));
    assert!(sky130.relaxed_widths.is_empty() && sky130.end_pads.is_empty());
    assert!(gf180.judged.contains("DMF.3") && gf180.matched.contains("CO.6iii"));
    let mut report = reported(SOURCE_GENERATED);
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
    let line = crate::words::single(
        "Matched cuts",
        "",
        crate::words::note("Every matched cut met."),
        Rating::OK,
    );
    let with = scoped(line.clone(), &scope);
    assert_eq!(with.result, format!("Every matched cut met. {scope}"));
    assert!(with.joined);
    let other = Line {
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
    let mut report = reported(SOURCE_BLOCK);
    let generated = report.guidelines[0].violations[0].clone();
    report.guidelines[0].violations.push(generated);
    report.guideline_origins.push(GuidelineOrigin {
        source: SOURCE_GENERATED.into(),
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
