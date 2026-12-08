// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the shared sign-off inheritance comparison (`inheritance.rs`)
//! and inheritance-aware problem wording (`typed_signoff_problems_with_inheritance`).

use buffa::MessageField;
use cell_rust_proto::ledare::Rect;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{
    EffectiveEstimateOverride, EffectiveInputs, ExtractedEstimateFigure,
};
use list_rust_proto::ledare::{CheckBasis, CheckEntry};
use report_rust_proto::ledare::{
    CellTransform, FindingPart, MatchedCutPart, SignoffError, SignoffFinding, SignoffReport,
    StatedCutPart, StatedMatchedCuts, StatedSingleCuts, TestedChild, WellBiasPart, finding_part,
};

use crate::{
    ChildBaseline, InheritanceInputs, InheritedEntry, Items, Known, ProblemKind, Section,
    apply_inheritance, guideline_decline_entry, typed_signoff_problems_with_inheritance,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn transform(x: i64, y: i64, rotation: i32, mirror: bool) -> CellTransform {
    CellTransform {
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

fn tested(instance: &str, field: &str, target: &str) -> TestedChild {
    TestedChild {
        instance: instance.to_owned(),
        field: field.to_owned(),
        target: target.to_owned(),
        ..Default::default()
    }
}

fn known_of(check: &str, items: &[(&str, Option<f64>, &str)]) -> Known {
    let mut k = Known::new();
    let mut dict = Items::new();
    for &(name, at_most, why) in items {
        dict.set(name, (why.to_owned(), at_most));
    }
    k.set(check, dict);
    k
}

fn guideline_entry(key: &str, figure: bool) -> CheckEntry {
    CheckEntry {
        key: key.to_owned(),
        basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
        shortfall_uses_figure: figure,
        ..Default::default()
    }
}

#[test]
fn redundant_cuts_wholly_inherited_excused_and_parent_listing_is_stale_naming_child() {
    let child_cut = rect(100, 200, 300, 400);
    let child_report = SignoffReport {
        cell: "inv".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 1,
            why: "tight pitch".into(),
            singles: vec![child_cut.clone()],
            parts: vec![StatedCutPart {
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![child_cut.clone()],
                cell: "inv".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let t1 = transform(1000, 0, 0, false);
    let t2 = transform(2000, 0, 0, false);
    let parent_report = SignoffReport {
        cell: "buf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        tested_children: vec![
            tested("X1", "x1", "//blocks/inverter:inverter"),
            tested("X2", "x2", "//blocks/inverter:inverter"),
        ],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 2,
            why: "tight pitch".into(),
            singles: vec![rect(1100, 200, 1300, 400), rect(2100, 200, 2300, 400)],
            parts: vec![
                StatedCutPart {
                    instance: "X1".into(),
                    field: "x1".into(),
                    child: "//blocks/inverter:inverter".into(),
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![child_cut.clone()],
                    cell: "inv".into(),
                    transform: MessageField::some(t1),
                    ..Default::default()
                },
                StatedCutPart {
                    instance: "X2".into(),
                    field: "x2".into(),
                    child: "//blocks/inverter:inverter".into(),
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![child_cut],
                    cell: "inv".into(),
                    transform: MessageField::some(t2),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let inputs = InheritanceInputs {
        self_inputs: Some(&empty),
        children: vec![
            ChildBaseline {
                field: "x1",
                target: "//blocks/inverter:inverter",
                inputs: &empty,
                report: &child_report,
            },
            ChildBaseline {
                field: "x2",
                target: "//blocks/inverter:inverter",
                inputs: &empty,
                report: &child_report,
            },
        ],
    };

    let outcome = apply_inheritance(&parent_report, &inputs);
    assert!(outcome.residual.stated.is_empty());
    assert_eq!(outcome.inherited_children.len(), 1);
    assert_eq!(
        outcome.inherited_children[0].target,
        "//blocks/inverter:inverter"
    );
    assert_eq!(outcome.inherited_children[0].instances, vec!["X1", "X2"]);
    assert_eq!(outcome.inherited_children[0].count, 1);

    // Unlisted parent passes.
    let problems = typed_signoff_problems_with_inheritance(
        &outcome.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(
        guideline_decline_entry(
            &outcome.residual,
            &Known::new(),
            &guideline_entry("redundant_cuts", false)
        )
        .is_none()
    );

    // Parent listing the inherited item fails as StaleListing naming the child.
    let listed = known_of("redundant_cuts", &[("vdd: via1", Some(2.0), "restated")]);
    let stale = typed_signoff_problems_with_inheritance(
        &outcome.residual,
        &listed,
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].kind, ProblemKind::StaleListing);
    assert!(
        stale[0]
            .text
            .contains("is `//blocks/inverter:inverter`'s, as its own sign-off finds it; remove it"),
        "{}",
        stale[0].text
    );
}

#[test]
fn redundant_cuts_mixed_item_pins_residual_only_and_subset_cut_stays_inherited() {
    let cut_a = rect(100, 100, 200, 200);
    let cut_b = rect(300, 100, 400, 200);
    let parent_cut = rect(5000, 5000, 5100, 5100);

    // Child has TWO stated cuts (cut_a and cut_b). Parent fixed cut_b with a
    // second cut (so parent only sees cut_a from child) and added its own
    // stated single cut `parent_cut` on the same port net `vdd: via1`.
    let child_report = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 2,
            why: "tight".into(),
            singles: vec![cut_a.clone(), cut_b.clone()],
            parts: vec![StatedCutPart {
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![cut_a.clone(), cut_b],
                cell: "child".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let parent_report = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 2,
            why: "tight".into(),
            at: vec!["child_via".into(), "parent_via".into()],
            singles: vec![rect(1100, 100, 1200, 200), parent_cut.clone()],
            parts: vec![
                StatedCutPart {
                    instance: String::new(),
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![parent_cut.clone()],
                    cell: "parent".into(),
                    via: "parent_via".into(),
                    ..Default::default()
                },
                StatedCutPart {
                    instance: "X1".into(),
                    field: "x1".into(),
                    child: "//b:child".into(),
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![cut_a],
                    cell: "child".into(),
                    transform: MessageField::some(transform(1000, 0, 0, false)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let inputs = InheritanceInputs {
        self_inputs: Some(&empty),
        children: vec![ChildBaseline {
            field: "x1",
            target: "//b:child",
            inputs: &empty,
            report: &child_report,
        }],
    };
    let outcome = apply_inheritance(&parent_report, &inputs);
    assert_eq!(outcome.residual.stated.len(), 1);
    assert_eq!(outcome.residual.stated[0].cuts, 1);
    assert_eq!(outcome.residual.stated[0].singles, vec![parent_cut]);
    assert_eq!(outcome.residual.stated[0].at, vec!["parent_via"]);

    // Parent pinning 1 (its own residual count) passes; pinning 2 fails StatedPin.
    let pin1 = known_of("redundant_cuts", &[("vdd: via1", Some(1.0), "own via")]);
    assert!(
        typed_signoff_problems_with_inheritance(
            &outcome.residual,
            &pin1,
            &|_, _| Section::GuidelineDeclines,
            &outcome
        )
        .unwrap()
        .is_empty()
    );
    let pin2 = known_of("redundant_cuts", &[("vdd: via1", Some(2.0), "both")]);
    let wrong_pin = typed_signoff_problems_with_inheritance(
        &outcome.residual,
        &pin2,
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .unwrap();
    assert_eq!(wrong_pin.len(), 1);
    assert_eq!(wrong_pin[0].kind, ProblemKind::StatedPin);

    // Pasteable decline entry suggests count 1 (residual only).
    let paste = guideline_decline_entry(
        &outcome.residual,
        &Known::new(),
        &guideline_entry("redundant_cuts", false),
    )
    .expect("paste");
    assert!(paste.contains("at_most: 1"), "{paste}");
}

#[test]
fn redundant_cuts_three_level_transform_lifting_and_unstated_never_inherited() {
    // Leaf has a cut at (10, 20, 30, 40) in Leaf's frame.
    // Middle places Leaf as XL at (100, 200, rot=90, mirror=true):
    //   mirror: (10, -20) and (30, -40)
    //   rot90:  (20, 10)  and (40, 30)
    //   trans:  (120, 210) to (140, 230) in Middle's frame!
    let leaf_cut = rect(10, 20, 30, 40);
    let middle_cut_in_middle = rect(120, 210, 140, 230);
    let middle_report = SignoffReport {
        cell: "middle".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "XL/n: via1".into(),
            cuts: 1,
            why: "leaf".into(),
            singles: vec![middle_cut_in_middle.clone()],
            parts: vec![StatedCutPart {
                instance: "XL".into(),
                field: "xl".into(),
                child: "//b:leaf".into(),
                local_item: "n: via1".into(),
                layer: "via1".into(),
                cuts: vec![leaf_cut],
                cell: "leaf".into(),
                sized: true,
                sized_device: "M1".into(),
                sized_terminal: "g".into(),
                transform: MessageField::some(transform(100, 200, 90, true)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Top places Middle as XM at (500, 600, rot=0, mirror=false).
    // Top also has an UNSTATED single cut finding (must NEVER be inherited!).
    let top_report = SignoffReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        tested_children: vec![tested("XM", "xm", "//b:middle")],
        findings: vec![SignoffFinding {
            hazard: "redundant_cuts".into(),
            item: "XM/XL/bad: via1".into(),
            ..Default::default()
        }],
        stated: vec![StatedSingleCuts {
            item: "XM/XL/n: via1".into(),
            cuts: 1,
            why: "leaf".into(),
            singles: vec![rect(620, 810, 640, 830)],
            parts: vec![StatedCutPart {
                instance: "XM".into(),
                field: "xm".into(),
                child: "//b:middle".into(),
                local_item: "XL/n: via1".into(),
                layer: "via1".into(),
                cuts: vec![middle_cut_in_middle],
                block: "XL".into(),
                cell: "leaf".into(),
                sized: true,
                sized_device: "XL:M1".into(),
                sized_terminal: "g".into(),
                transform: MessageField::some(transform(500, 600, 0, false)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let inputs = InheritanceInputs {
        self_inputs: Some(&empty),
        children: vec![ChildBaseline {
            field: "xm",
            target: "//b:middle",
            inputs: &empty,
            report: &middle_report,
        }],
    };
    let outcome = apply_inheritance(&top_report, &inputs);
    // Stated cut lifted through 3 levels IS inherited.
    assert!(outcome.residual.stated.is_empty());
    assert_eq!(outcome.inherited_entries.len(), 1);
    // Unstated single cut is NEVER inherited.
    assert_eq!(outcome.residual.findings.len(), 1);
    assert_eq!(outcome.residual.findings[0].item, "XM/XL/bad: via1");
}

#[test]
fn well_bias_internal_inherited_port_fed_owned_and_declined_estimate_rejected() {
    let wb_finding = |item: &str,
                      net: &str,
                      inst: &str,
                      field: &str,
                      child: &str,
                      local_item: &str,
                      port_fed: bool,
                      local_net: &str,
                      actual_role: &str,
                      estimate: &str| SignoffFinding {
        hazard: "well_bias".into(),
        item: item.into(),
        guideline: true,
        estimate: estimate.into(),
        devices: vec![item.into()],
        nets: vec![net.into()],
        parts: vec![FindingPart {
            instance: inst.into(),
            field: field.into(),
            child: child.into(),
            local_item: local_item.into(),
            detail: Some(finding_part::Detail::WellBias(Box::new(WellBiasPart {
                n_well: true,
                second_ring: false,
                rule: "LU.9".into(),
                wanted_role: "SUPPLY".into(),
                actual_role: actual_role.into(),
                port_fed,
                local_net: local_net.into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let child_report = SignoffReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        checked: vec!["well_bias".into()],
        estimated: vec![EstimatedFigure {
            hazard: "well_bias".into(),
            estimate: "estimated_well_bias".into(),
            held: 2,
            ..Default::default()
        }],
        findings: vec![
            wb_finding(
                "M_INT",
                "tail",
                "",
                "",
                "",
                "M_INT",
                false,
                "tail",
                "",
                "estimated_well_bias",
            ),
            wb_finding(
                "M_PORT",
                "p_sig",
                "",
                "",
                "",
                "M_PORT",
                false,
                "p_sig",
                "SIGNAL",
                "estimated_well_bias",
            ),
        ],
        ..Default::default()
    };

    let parent_report = SignoffReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        checked: vec!["well_bias".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        estimated: vec![EstimatedFigure {
            hazard: "well_bias".into(),
            estimate: "estimated_well_bias".into(),
            held: 2,
            ..Default::default()
        }],
        findings: vec![
            // Body on child's strictly internal net -> inherited.
            wb_finding(
                "X1:M_INT",
                "X1:tail",
                "X1",
                "x1",
                "//b:child",
                "M_INT",
                false,
                "tail",
                "",
                "estimated_well_bias",
            ),
            // Body on child's port driven by parent's non-supply net -> parent's!
            wb_finding(
                "X1:M_PORT",
                "sig",
                "X1",
                "x1",
                "//b:child",
                "M_PORT",
                true,
                "p_sig",
                "SIGNAL",
                "estimated_well_bias",
            ),
        ],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let outcome = apply_inheritance(
        &parent_report,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &child_report,
            }],
        },
    );
    assert_eq!(outcome.residual.findings.len(), 1);
    assert_eq!(outcome.residual.findings[0].item, "X1:M_PORT");
    assert_eq!(outcome.inherited_entries.len(), 1);
    assert_eq!(outcome.inherited_entries[0].item_name(), "X1:M_INT");

    // Rule 4: if child declines `estimated_well_bias` while parent keeps it,
    // child gives NO baseline, so BOTH findings stay parent-owned!
    let child_declined = EffectiveInputs {
        declined: vec!["estimated_well_bias".into()],
        ..Default::default()
    };
    let rejected = apply_inheritance(
        &parent_report,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &child_declined,
                report: &child_report,
            }],
        },
    );
    assert_eq!(rejected.residual.findings.len(), 2);
    assert!(rejected.inherited_entries.is_empty());
}

#[test]
fn matched_cuts_exact_integer_worse_mixed_residual_and_stated_waivers() {
    let cut_a = rect(0, 0, 100, 100);
    let cut_b = rect(200, 0, 300, 100);
    let t = transform(1000, 0, 0, false);

    let mc_part = |inst: &str,
                   field: &str,
                   child: &str,
                   local_item: &str,
                   c: Rect,
                   enc: i64,
                   tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::MatchedCut(Box::new(MatchedCutPart {
            cut_layer: "contact".into(),
            conductor: "m1".into(),
            cut: MessageField::some(c),
            enclosure_nm: enc,
            required_nm: 120,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let child_report = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["matched_cuts".into()],
        findings: vec![
            SignoffFinding {
                hazard: "matched_cuts".into(),
                item: "M1: contact".into(),
                value: 0.06,
                limit: 0.12,
                ratio: 2.0,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["M1".into()],
                parts: vec![
                    mc_part("", "", "", "M1: contact", cut_a.clone(), 60, None),
                    mc_part("", "", "", "M1: contact", cut_b.clone(), 80, None),
                ],
                ..Default::default()
            },
            SignoffFinding {
                hazard: "matched_cuts".into(),
                item: "M2: contact".into(),
                value: 0.08,
                limit: 0.12,
                ratio: 1.5,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["M2".into()],
                parts: vec![mc_part("", "", "", "M2: contact", cut_a.clone(), 80, None)],
                ..Default::default()
            },
        ],
        stated_matched_cuts: vec![StatedMatchedCuts {
            path: String::new(),
            devices: vec!["M3".into()],
            cuts: 2,
            why: "child waiver".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent has:
    // - X1:M1: contact with cut_a at 60 nm (same as child -> inherited!) and
    //   cut_b worsened to 40 nm (child had 80 nm -> parent-owned worse!)
    // - X1:M2: contact with cut_a at 80 nm (same as child -> wholly inherited!)
    // - stated_matched_cuts: 1 valid child waiver (cuts=2 -> inherited) +
    //   1 stale waiver (cuts=0 -> NEVER inherited!)
    let parent_report = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["matched_cuts".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        findings: vec![
            SignoffFinding {
                hazard: "matched_cuts".into(),
                item: "X1:M1: contact".into(),
                value: 0.04,
                limit: 0.12,
                ratio: 3.0,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["X1:M1".into()],
                parts: vec![
                    mc_part(
                        "X1",
                        "x1",
                        "//b:child",
                        "M1: contact",
                        cut_a.clone(),
                        60,
                        Some(t.clone()),
                    ),
                    mc_part(
                        "X1",
                        "x1",
                        "//b:child",
                        "M1: contact",
                        cut_b,
                        40,
                        Some(t.clone()),
                    ),
                ],
                ..Default::default()
            },
            SignoffFinding {
                hazard: "matched_cuts".into(),
                item: "X1:M2: contact".into(),
                value: 0.08,
                limit: 0.12,
                ratio: 1.5,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["X1:M2".into()],
                parts: vec![mc_part(
                    "X1",
                    "x1",
                    "//b:child",
                    "M2: contact",
                    cut_a,
                    80,
                    Some(t),
                )],
                ..Default::default()
            },
        ],
        stated_matched_cuts: vec![
            StatedMatchedCuts {
                path: "X1".into(),
                devices: vec!["X1:M3".into()],
                cuts: 2,
                why: "child waiver".into(),
                instance: "X1".into(),
                field: "x1".into(),
                child: "//b:child".into(),
                local_path: String::new(),
                local_devices: vec!["M3".into()],
                ..Default::default()
            },
            StatedMatchedCuts {
                path: "X1".into(),
                devices: vec!["X1:M4".into()],
                cuts: 0,
                why: "stale".into(),
                instance: "X1".into(),
                field: "x1".into(),
                child: "//b:child".into(),
                local_path: String::new(),
                local_devices: vec!["M4".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let outcome = apply_inheritance(
        &parent_report,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &child_report,
            }],
        },
    );

    // X1:M2 wholly inherited; X1:M1 reconstructed from cut_b (40 nm, worse than 80 nm).
    assert_eq!(outcome.residual.findings.len(), 1);
    let m1 = &outcome.residual.findings[0];
    assert_eq!(m1.item, "X1:M1: contact");
    assert_eq!(m1.value, 0.04);
    assert_eq!(m1.ratio, 3.0);
    assert_eq!(m1.parts.len(), 1);
    assert_eq!(m1.x_um, Some(1.25));
    assert_eq!(m1.y_um, Some(0.05));

    // Stale waiver kept, valid child waiver inherited.
    assert_eq!(outcome.residual.stated_matched_cuts.len(), 1);
    assert_eq!(outcome.residual.stated_matched_cuts[0].cuts, 0);
    assert!(outcome.inherited_entries.iter().any(|e| matches!(
        e,
        InheritedEntry::StatedMatchedCuts { statement, .. } if statement.cuts == 2
    )));

    // Failure wording for X1:M1 quotes child's own 0.08 um figure!
    let problems = typed_signoff_problems_with_inheritance(
        &outcome.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .unwrap();
    let unlisted = problems
        .iter()
        .find(|p| p.kind == ProblemKind::Unlisted)
        .expect("unlisted");
    assert!(
        unlisted
            .text
            .contains("worse than `//b:child`'s own sign-off, which measures 0.08 um"),
        "{}",
        unlisted.text
    );
    assert!(
        problems
            .iter()
            .any(|p| p.kind == ProblemKind::StaleStatement),
        "stale waiver must still fail"
    );
}

#[test]
fn rule_6_and_rule_4_fail_closed_on_unchecked_errors_missing_checked_or_override_mismatch() {
    let cut = rect(0, 0, 100, 100);
    let base_child = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 1,
            why: "w".into(),
            singles: vec![cut.clone()],
            parts: vec![StatedCutPart {
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![cut.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 1,
            why: "w".into(),
            singles: vec![cut.clone()],
            parts: vec![StatedCutPart {
                instance: "X1".into(),
                field: "x1".into(),
                child: "//b:child".into(),
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![cut],
                transform: MessageField::some(transform(0, 0, 0, false)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();

    // Missing self_inputs -> fails closed.
    let no_self = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: None,
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &base_child,
            }],
        },
    );
    assert_eq!(no_self.residual.stated.len(), 1);

    // Child opted out (`unchecked`) -> fails closed.
    let child_unchecked = EffectiveInputs {
        unchecked: vec!["redundant_cuts".into()],
        ..Default::default()
    };
    let out_unch = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &child_unchecked,
                report: &base_child,
            }],
        },
    );
    assert_eq!(out_unch.residual.stated.len(), 1);

    // Child report has error on redundant_cuts -> fails closed.
    let mut err_child = base_child.clone();
    err_child.errors.push(SignoffError {
        hazard: "redundant_cuts".into(),
        reason: "boom".into(),
        ..Default::default()
    });
    let out_err = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &err_child,
            }],
        },
    );
    assert_eq!(out_err.residual.stated.len(), 1);

    // Child report omitted redundant_cuts from `checked` -> fails closed.
    let mut not_checked_child = base_child.clone();
    not_checked_child.checked.clear();
    let out_nc = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &not_checked_child,
            }],
        },
    );
    assert_eq!(out_nc.residual.stated.len(), 1);

    // Parent and child disagree on an estimate override -> fails closed.
    let mut est_parent = parent.clone();
    est_parent.estimated.push(EstimatedFigure {
        hazard: "redundant_cuts".into(),
        estimate: "est_x".into(),
        held: 1,
        ..Default::default()
    });
    let p_ovr = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "est_x".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let c_ovr = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "est_x".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 3.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let out_ovr = apply_inheritance(
        &est_parent,
        &InheritanceInputs {
            self_inputs: Some(&p_ovr),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &c_ovr,
                report: &base_child,
            }],
        },
    );
    assert_eq!(out_ovr.residual.stated.len(), 1);
}

#[test]
fn placement_instances_use_canonical_natural_order() {
    let wb_part = |inst: &str, field: &str, child: &str| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: "MP1".into(),
        detail: Some(finding_part::Detail::WellBias(Box::new(WellBiasPart {
            n_well: true,
            rule: "LU.9".into(),
            wanted_role: "SUPPLY".into(),
            local_net: "int_w".into(),
            port_fed: false,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["well_bias".into()],
        findings: vec![SignoffFinding {
            hazard: "well_bias".into(),
            item: "MP1".into(),
            guideline: true,
            nets: vec!["int_w".into()],
            parts: vec![wb_part("", "", "")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["well_bias".into()],
        tested_children: vec![
            tested("X01B", "c", "//b:child"),
            tested("X1A", "c", "//b:child"),
        ],
        findings: vec![
            SignoffFinding {
                hazard: "well_bias".into(),
                item: "X01B:MP1".into(),
                guideline: true,
                nets: vec!["X01B/int_w".into()],
                parts: vec![wb_part("X01B", "c", "//b:child")],
                ..Default::default()
            },
            SignoffFinding {
                hazard: "well_bias".into(),
                item: "X1A:MP1".into(),
                guideline: true,
                nets: vec!["X1A/int_w".into()],
                parts: vec![wb_part("X1A", "c", "//b:child")],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let empty = EffectiveInputs::default();
    let outcome = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "c",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert_eq!(outcome.inherited_children.len(), 1);
    assert_eq!(outcome.inherited_children[0].instances, vec!["X1A", "X01B"]);
    assert_eq!(
        crate::inheritance::natural_set(vec![
            "X1".into(),
            "X01".into(),
            "X01B".into(),
            "X1A".into()
        ]),
        vec!["X01", "X1", "X1A", "X01B"]
    );
}
