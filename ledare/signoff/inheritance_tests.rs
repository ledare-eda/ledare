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
    CellTransform, ContactCoveragePart, FindingPart, LayerRect, MatchedCutPart, MosCapacitorPart,
    RemovedFill, RemovedLayer, ResistorRoutingPart, SignoffError, SignoffFinding, SignoffReport,
    SpeedCriticalFanoutPart, StatedCutPart, StatedMatchedCuts, StatedSingleCuts, TapContactsPart,
    TestedChild, WellBiasPart, finding_part,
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
                sized_device: "XL/M1".into(),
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
                "X1/M_INT",
                "X1/tail",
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
                "X1/M_PORT",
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
    assert_eq!(outcome.residual.findings[0].item, "X1/M_PORT");
    assert_eq!(outcome.inherited_entries.len(), 1);
    assert_eq!(outcome.inherited_entries[0].item_name(), "X1/M_INT");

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
    // - X1/M1: contact with cut_a at 60 nm (same as child -> inherited!) and
    //   cut_b worsened to 40 nm (child had 80 nm -> parent-owned worse!)
    // - X1/M2: contact with cut_a at 80 nm (same as child -> wholly inherited!)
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
                item: "X1/M1: contact".into(),
                value: 0.04,
                limit: 0.12,
                ratio: 3.0,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["X1/M1".into()],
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
                item: "X1/M2: contact".into(),
                value: 0.08,
                limit: 0.12,
                ratio: 1.5,
                unit: "um".into(),
                at_least: true,
                may_equal: true,
                devices: vec!["X1/M2".into()],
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
                devices: vec!["X1/M3".into()],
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
                devices: vec!["X1/M4".into()],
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

    // X1/M2 wholly inherited; X1/M1 reconstructed from cut_b (40 nm, worse than 80 nm).
    assert_eq!(outcome.residual.findings.len(), 1);
    let m1 = &outcome.residual.findings[0];
    assert_eq!(m1.item, "X1/M1: contact");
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

    // Failure wording for X1/M1 quotes child's own 0.08 um figure!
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
                item: "X01B/MP1".into(),
                guideline: true,
                nets: vec!["X01B/int_w".into()],
                parts: vec![wb_part("X01B", "c", "//b:child")],
                ..Default::default()
            },
            SignoffFinding {
                hazard: "well_bias".into(),
                item: "X1A/MP1".into(),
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

#[test]
fn tap_contacts_inherited_three_level_mirrored_worse_and_override() {
    let tap_part = |inst: &str,
                    field: &str,
                    child: &str,
                    local_item: &str,
                    devices: &[&str],
                    contacts: Vec<Rect>,
                    tap_area: &str,
                    chan_area: &str,
                    tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::TapContacts(Box::new(
            TapContactsPart {
                devices: devices.iter().map(|s| (*s).to_owned()).collect(),
                contacts,
                tap_contact_area_nm2: tap_area.into(),
                channel_area_nm2: chan_area.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };

    let c1 = rect(10, 20, 30, 40);
    let c2 = rect(50, 60, 70, 80);
    // Transform (100, 200, rot=90, mirror=true):
    //   c1 (10,20)-(30,40) -> mirror (10,-20),(30,-40) -> rot90 (20,10),(40,30) -> (120,210)-(140,230)
    //   c2 (50,60)-(70,80) -> (160,250)-(180,270)
    let t_mir = transform(100, 200, 90, true);
    let c1_mid = rect(120, 210, 140, 230);
    let c2_mid = rect(160, 250, 180, 270);

    // Leaf: n-well of M1 at 2.5 % (250 / 10000) < 3 %.
    let leaf = SignoffReport {
        cell: "leaf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of M1".into(),
            value: 2.5,
            limit: 3.0,
            ratio: 3.0 / 2.5,
            unit: "%".into(),
            at_least: true,
            parts: vec![tap_part(
                "",
                "",
                "",
                "n-well of M1",
                &["M2", "M1"],
                vec![c2.clone(), c1.clone()],
                "250",
                "10000",
                None,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Middle places leaf as XL with t_mir -> inherits cleanly, stale listing names leaf.
    let mid = SignoffReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        tested_children: vec![tested("XL", "xl", "//b:leaf")],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of XL/M1".into(),
            value: 2.5,
            limit: 3.0,
            ratio: 3.0 / 2.5,
            unit: "%".into(),
            at_least: true,
            parts: vec![tap_part(
                "XL",
                "xl",
                "//b:leaf",
                "n-well of M1",
                &["M1", "M2"],
                vec![c1.clone(), c2.clone()],
                "250",
                "10000",
                Some(t_mir.clone()),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let mid_out = apply_inheritance(
        &mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert!(mid_out.residual.findings.is_empty());
    assert_eq!(mid_out.inherited_entries.len(), 1);
    let stale = typed_signoff_problems_with_inheritance(
        &mid_out.residual,
        &known_of(
            "tap_contacts",
            &[("n-well of XL/M1", Some(1.3), "restated")],
        ),
        &|_, _| Section::KnownViolations,
        &mid_out,
    )
    .unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].kind, ProblemKind::StaleListing);
    assert!(stale[0].text.contains("`//b:leaf`'s"), "{}", stale[0].text);

    // Top places mid as XM: contacts and devices in XM's frame match mid's lifted atoms!
    let top = SignoffReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        tested_children: vec![tested("XM", "xm", "//b:mid")],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of XM/XL/M1".into(),
            value: 2.5,
            limit: 3.0,
            ratio: 3.0 / 2.5,
            unit: "%".into(),
            at_least: true,
            parts: vec![tap_part(
                "XM",
                "xm",
                "//b:mid",
                "n-well of XL/M1",
                &["XL/M1", "XL/M2"],
                vec![c1_mid, c2_mid],
                "250",
                "10000",
                Some(transform(500, 0, 0, false)),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_out = apply_inheritance(
        &top,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid,
            }],
        },
    );
    assert!(top_out.residual.findings.is_empty());
    assert_eq!(top_out.inherited_children.len(), 1);
    assert_eq!(top_out.inherited_children[0].target, "//b:mid");

    // Strictly worse ratio (200 / 10000 = 2 % < child's 2.5 %) stays parent-owned
    // and quotes child's own 2.5 % figure!
    let mut worse_mid = mid.clone();
    worse_mid.findings[0].value = 2.0;
    worse_mid.findings[0].ratio = 1.5;
    if let Some(finding_part::Detail::TapContacts(tp)) =
        worse_mid.findings[0].parts[0].detail.as_mut()
    {
        tp.tap_contact_area_nm2 = "200".into();
    }
    let worse_out = apply_inheritance(
        &worse_mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert_eq!(worse_out.residual.findings.len(), 1);
    let probs = typed_signoff_problems_with_inheritance(
        &worse_out.residual,
        &Known::new(),
        &|_, _| Section::KnownViolations,
        &worse_out,
    )
    .unwrap();
    assert_eq!(probs.len(), 1);
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:leaf`'s own sign-off, which measures 2.5 %"),
        "{}",
        probs[0].text
    );

    // Joined n-well (empty instance) stays parent-owned without WorseThanChild.
    let mut joined = mid.clone();
    joined.findings[0].parts[0].instance.clear();
    let joined_out = apply_inheritance(
        &joined,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert_eq!(joined_out.residual.findings.len(), 1);
    assert!(joined_out.worse_than_child.is_empty());

    // Matching scalar estimate override (sky130A estimated_tap_contacts 3% -> 4%):
    // child raw 3.5% passes Ledare's 3%, fails child's 4% override -> inherited!
    let child_est = SignoffReport {
        cell: "leaf".into(),
        pdk: "sky130A".into(),
        checked: vec!["tap_contacts".into()],
        estimated: vec![EstimatedFigure {
            hazard: "tap_contacts".into(),
            estimate: "estimated_tap_contacts".into(),
            held: 1,
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of M1".into(),
            value: 3.5,
            limit: 3.0,
            ratio: 3.0 / 3.5,
            unit: "%".into(),
            at_least: true,
            guideline: true,
            estimate: "estimated_tap_contacts".into(),
            parts: vec![tap_part(
                "",
                "",
                "",
                "n-well of M1",
                &["M1"],
                vec![c1.clone()],
                "350",
                "10000",
                None,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_est = SignoffReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        checked: vec!["tap_contacts".into()],
        tested_children: vec![tested("XL", "xl", "//b:leaf")],
        estimated: child_est.estimated.clone(),
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of XL/M1".into(),
            value: 3.5,
            // Already adjusted by apply_taken for parent's 4% override.
            limit: 4.0,
            ratio: 4.0 / 3.5,
            unit: "%".into(),
            at_least: true,
            guideline: true,
            estimate: "estimated_tap_contacts".into(),
            parts: vec![tap_part(
                "XL",
                "xl",
                "//b:leaf",
                "n-well of M1",
                &["M1"],
                vec![c1],
                "350",
                "10000",
                Some(t_mir),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let ovr_4 = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_tap_contacts".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 4.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let est_ok = apply_inheritance(
        &parent_est,
        &InheritanceInputs {
            self_inputs: Some(&ovr_4),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &ovr_4,
                report: &child_est,
            }],
        },
    );
    assert!(est_ok.residual.findings.is_empty());
    assert_eq!(est_ok.inherited_entries.len(), 1);
    let declined = EffectiveInputs {
        declined: vec!["estimated_tap_contacts".into()],
        ..Default::default()
    };
    let est_bad = apply_inheritance(
        &parent_est,
        &InheritanceInputs {
            self_inputs: Some(&ovr_4),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &declined,
                report: &child_est,
            }],
        },
    );
    assert_eq!(est_bad.residual.findings.len(), 1);
}

#[test]
fn contact_coverage_diffusion_and_squares_mixed_split_three_level_and_overrides() {
    let diff_part = |inst: &str,
                     field: &str,
                     child: &str,
                     local_item: &str,
                     seg: Rect,
                     span_half_nm: i64,
                     limit_half_nm: i64,
                     tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::ContactCoverage(Box::new(
            ContactCoveragePart {
                layer: "diff".into(),
                shapes: vec![seg.clone()],
                segments: vec![seg],
                by_squares: false,
                span_half_nm,
                limit_half_nm,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };

    let seg_a = rect(0, 0, 200, 500);
    let seg_b = rect(400, 0, 600, 450);
    let seg_own = rect(3000, 1000, 3200, 1400);
    let t1 = transform(1000, 0, 0, false);

    // Child has two failing diffusion runs on vdd: diff (0.50 um and 0.45 um > 0.305 um).
    let child_report = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["contact_coverage".into()],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "vdd: diff".into(),
            value: 0.5,
            limit: 0.305,
            ratio: 0.5 / 0.305,
            unit: "um".into(),
            guideline: true,
            parts: vec![
                diff_part("", "", "", "vdd: diff", seg_a.clone(), 1000, 610, None),
                diff_part("", "", "", "vdd: diff", seg_b.clone(), 900, 610, None),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent on same port net `vdd: diff` has:
    // - seg_a unchanged at 0.50 um (inherited!)
    // - seg_b worsened to 0.60 um (parent-owned, WorseThanChild quoting 0.45 um!)
    // - seg_own in parent at 0.40 um (parent-owned)
    let parent_report = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "vdd: diff".into(),
            value: 0.6,
            limit: 0.305,
            ratio: 0.6 / 0.305,
            unit: "um".into(),
            guideline: true,
            parts: vec![
                diff_part(
                    "X1",
                    "x1",
                    "//b:child",
                    "vdd: diff",
                    seg_a.clone(),
                    1000,
                    610,
                    Some(t1.clone()),
                ),
                diff_part(
                    "X1",
                    "x1",
                    "//b:child",
                    "vdd: diff",
                    seg_b,
                    1200,
                    610,
                    Some(t1.clone()),
                ),
                diff_part("", "", "", "vdd: diff", seg_own, 800, 610, None),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let out = apply_inheritance(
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
    assert_eq!(out.residual.findings.len(), 1);
    let res = &out.residual.findings[0];
    assert_eq!(res.parts.len(), 2);
    assert_eq!(res.value, 0.6);
    assert_eq!(res.x_um, Some(1.5));
    assert_eq!(res.y_um, Some(0.225));
    assert_eq!(out.inherited_entries.len(), 1);
    let probs = typed_signoff_problems_with_inheritance(
        &out.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &out,
    )
    .unwrap();
    assert_eq!(probs.len(), 1);
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:child`'s own sign-off, which measures 0.45 um"),
        "{}",
        probs[0].text
    );

    // Two distinct children on the same port net `vdd: diff`: wholly inherited,
    // stale listing names both children!
    let two_children = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("X1", "x1", "//b:c1"), tested("X2", "x2", "//b:c2")],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "vdd: diff".into(),
            value: 0.5,
            limit: 0.305,
            ratio: 0.5 / 0.305,
            unit: "um".into(),
            guideline: true,
            parts: vec![
                diff_part(
                    "X1",
                    "x1",
                    "//b:c1",
                    "vdd: diff",
                    seg_a.clone(),
                    1000,
                    610,
                    Some(t1.clone()),
                ),
                diff_part(
                    "X2",
                    "x2",
                    "//b:c2",
                    "vdd: diff",
                    seg_a.clone(),
                    1000,
                    610,
                    Some(transform(2000, 0, 0, false)),
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let two_out = apply_inheritance(
        &two_children,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![
                ChildBaseline {
                    field: "x1",
                    target: "//b:c1",
                    inputs: &empty,
                    report: &child_report,
                },
                ChildBaseline {
                    field: "x2",
                    target: "//b:c2",
                    inputs: &empty,
                    report: &child_report,
                },
            ],
        },
    );
    assert!(two_out.residual.findings.is_empty());
    assert_eq!(two_out.inherited_entries.len(), 2);
    let stale_both = typed_signoff_problems_with_inheritance(
        &two_out.residual,
        &known_of("contact_coverage", &[("vdd: diff", Some(1.7), "restated")]),
        &|_, _| Section::GuidelineDeclines,
        &two_out,
    )
    .unwrap();
    assert_eq!(stale_both.len(), 1);
    assert!(
        stale_both[0]
            .text
            .contains("`//b:c1` and `//b:c2`'s, as their own sign-offs find it"),
        "{}",
        stale_both[0].text
    );

    // 3-level chaining with rotation+mirror (`leaf -> mid -> top`) AND conductor `by_squares`:
    let sq_part = |inst: &str,
                   field: &str,
                   child: &str,
                   local_item: &str,
                   seg: Rect,
                   squares: f64,
                   tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::ContactCoverage(Box::new(
            ContactCoveragePart {
                layer: "li".into(),
                shapes: vec![seg.clone()],
                segments: vec![seg],
                by_squares: true,
                squares,
                limit_squares: 10.0,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let leaf_sq = rect(10, 20, 30, 270);
    // mirror + rot90 + translate (100, 200):
    // (10,20),(30,270) -> mirror (10,-20),(30,-270) -> rot90 (20,10),(270,30) -> (120,210)-(370,230)
    let mid_sq_rect = rect(120, 210, 370, 230);
    let t_mir = transform(100, 200, 90, true);
    let mid_sq = SignoffReport {
        cell: "mid".into(),
        pdk: "sky130A".into(),
        checked: vec!["contact_coverage".into()],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "XL/n: li".into(),
            value: 12.5,
            limit: 10.0,
            ratio: 1.25,
            unit: "squares".into(),
            parts: vec![sq_part(
                "XL",
                "xl",
                "//b:leaf",
                "n: li",
                leaf_sq,
                12.5,
                Some(t_mir),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_sq = SignoffReport {
        cell: "top".into(),
        pdk: "sky130A".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("XM", "xm", "//b:mid")],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "XM/XL/n: li".into(),
            value: 12.5,
            limit: 10.0,
            ratio: 1.25,
            unit: "squares".into(),
            parts: vec![sq_part(
                "XM",
                "xm",
                "//b:mid",
                "XL/n: li",
                mid_sq_rect.clone(),
                12.5,
                Some(t1.clone()),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let sq_inh = apply_inheritance(
        &top_sq,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid_sq,
            }],
        },
    );
    assert!(sq_inh.residual.findings.is_empty());
    assert_eq!(sq_inh.inherited_entries.len(), 1);

    // Worse squares in top (14.0 > 12.5) quotes "12.5 squares".
    let mut top_sq_worse = top_sq;
    top_sq_worse.findings[0].value = 14.0;
    top_sq_worse.findings[0].ratio = 1.4;
    if let Some(finding_part::Detail::ContactCoverage(cc)) =
        top_sq_worse.findings[0].parts[0].detail.as_mut()
    {
        cc.squares = 14.0;
    }
    let sq_worse_out = apply_inheritance(
        &top_sq_worse,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid_sq,
            }],
        },
    );
    assert_eq!(sq_worse_out.residual.findings.len(), 1);
    let sq_probs = typed_signoff_problems_with_inheritance(
        &sq_worse_out.residual,
        &Known::new(),
        &|_, _| Section::KnownViolations,
        &sq_worse_out,
    )
    .unwrap();
    assert!(
        sq_probs[0]
            .text
            .contains("worse than `//b:mid`'s own sign-off, which measures 12.5 squares"),
        "{}",
        sq_probs[0].text
    );

    // Tighter scalar estimate override (0.20 um vs raw 0.305 um): `every = true`
    // attaches both failing and passing runs; child's 0.25 um fails 0.20 um and
    // inherits, while parent's 0.15 um passes 0.20 um and is ignored!
    let ovr_tight = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_contact_coverage".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 0.2,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_est = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["contact_coverage".into()],
        estimated: vec![EstimatedFigure {
            hazard: "contact_coverage".into(),
            estimate: "estimated_contact_coverage".into(),
            held: 1,
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "vdd: diff".into(),
            value: 0.25,
            limit: 0.305,
            ratio: 0.25 / 0.305,
            unit: "um".into(),
            guideline: true,
            estimate: "estimated_contact_coverage".into(),
            parts: vec![diff_part(
                "",
                "",
                "",
                "vdd: diff",
                seg_a.clone(),
                500,
                610,
                None,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_est = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        estimated: child_est.estimated.clone(),
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "vdd: diff".into(),
            value: 0.25,
            limit: 0.2,
            ratio: 0.25 / 0.2,
            unit: "um".into(),
            guideline: true,
            estimate: "estimated_contact_coverage".into(),
            parts: vec![
                diff_part(
                    "X1",
                    "x1",
                    "//b:child",
                    "vdd: diff",
                    seg_a,
                    500,
                    610,
                    Some(t1),
                ),
                // Passing parent run (0.15 um <= 0.20 um) present because `every = true`.
                diff_part(
                    "",
                    "",
                    "",
                    "vdd: diff",
                    rect(5000, 0, 5200, 150),
                    300,
                    610,
                    None,
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let tight_out = apply_inheritance(
        &parent_est,
        &InheritanceInputs {
            self_inputs: Some(&ovr_tight),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &ovr_tight,
                report: &child_est,
            }],
        },
    );
    assert!(tight_out.residual.findings.is_empty());
    assert_eq!(tight_out.inherited_entries.len(), 1);

    // Tighter scalar override (0.20 um < raw 0.305 um) on a raw-failing finding
    // (0.50 um > 0.305 um) fails closed because `cells::ranked_with_parts` only
    // attaches runs > 0.305 um when raw ratio > 1.0, so a parent-owned run in
    // (0.20, 0.305] could be absent from `parts`.
    let mut parent_est_raw_fail = parent_est;
    parent_est_raw_fail.findings[0].value = 0.5;
    parent_est_raw_fail.findings[0].ratio = 0.5 / 0.2;
    if let Some(finding_part::Detail::ContactCoverage(cc)) =
        parent_est_raw_fail.findings[0].parts[0].detail.as_mut()
    {
        cc.span_half_nm = 1000;
    }
    let mut child_est_raw_fail = child_est;
    child_est_raw_fail.findings[0].value = 0.5;
    child_est_raw_fail.findings[0].ratio = 0.5 / 0.305;
    if let Some(finding_part::Detail::ContactCoverage(cc)) =
        child_est_raw_fail.findings[0].parts[0].detail.as_mut()
    {
        cc.span_half_nm = 1000;
    }
    let tight_raw_fail_out = apply_inheritance(
        &parent_est_raw_fail,
        &InheritanceInputs {
            self_inputs: Some(&ovr_tight),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &ovr_tight,
                report: &child_est_raw_fail,
            }],
        },
    );
    assert_eq!(tight_raw_fail_out.residual.findings.len(), 1);
    assert!(tight_raw_fail_out.inherited_entries.is_empty());
    let _ = mid_sq_rect;
}

#[test]
fn routing_over_resistors_single_and_multi_strip_three_level_and_worse() {
    let lr = |layer: &str, r: Rect| LayerRect {
        layer: layer.into(),
        rect: MessageField::some(r),
        ..Default::default()
    };
    let rr_part = |inst: &str,
                   field: &str,
                   child: &str,
                   local_item: &str,
                   body: Rect,
                   crossings: Vec<LayerRect>,
                   cov: &str,
                   area: &str,
                   tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::ResistorRouting(Box::new(
            ResistorRoutingPart {
                body: MessageField::some(body),
                body_area_nm2: area.into(),
                covered_area_nm2: cov.into(),
                crossings,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };

    let b1 = rect(0, 0, 100, 1000);
    let x1 = rect(0, 100, 100, 350); // 25% of 100000 = 25000
    let b2 = rect(200, 0, 300, 1000);
    let x2 = rect(200, 100, 300, 300); // 20% of 100000 = 20000

    let child = SignoffReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        checked: vec!["routing_over_resistors".into()],
        findings: vec![SignoffFinding {
            hazard: "routing_over_resistors".into(),
            item: "R1".into(),
            guideline: true,
            devices: vec!["R1".into()],
            parts: vec![
                rr_part(
                    "",
                    "",
                    "",
                    "R1",
                    b1.clone(),
                    vec![lr("m1", x1.clone())],
                    "25000",
                    "100000",
                    None,
                ),
                rr_part(
                    "",
                    "",
                    "",
                    "R1",
                    b2.clone(),
                    vec![lr("m1", x2.clone())],
                    "20000",
                    "100000",
                    None,
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Multi-strip unchanged in mid (rotated 180 + mirrored about x):
    //   mirror: (x, -y), rot180: (-x, y) -> (-x1, y0) to (-x0, y1) + translate (1000, 500)
    let t_rot = transform(1000, 500, 180, true);
    let mid = SignoffReport {
        cell: "mid".into(),
        pdk: "sky130A".into(),
        checked: vec!["routing_over_resistors".into()],
        tested_children: vec![tested("XL", "xl", "//b:child")],
        findings: vec![SignoffFinding {
            hazard: "routing_over_resistors".into(),
            item: "XL/R1".into(),
            guideline: true,
            devices: vec!["XL/R1".into()],
            parts: vec![
                rr_part(
                    "XL",
                    "xl",
                    "//b:child",
                    "R1",
                    b1.clone(),
                    vec![lr("m1", x1.clone())],
                    "25000",
                    "100000",
                    Some(t_rot.clone()),
                ),
                rr_part(
                    "XL",
                    "xl",
                    "//b:child",
                    "R1",
                    b2.clone(),
                    vec![lr("m1", x2.clone())],
                    "20000",
                    "100000",
                    Some(t_rot),
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let mid_out = apply_inheritance(
        &mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert!(mid_out.residual.findings.is_empty());
    assert_eq!(mid_out.inherited_entries.len(), 1);

    // 3-level chaining: top places mid as XM using lifted rects in mid's frame!
    let top = SignoffReport {
        cell: "top".into(),
        pdk: "sky130A".into(),
        checked: vec!["routing_over_resistors".into()],
        tested_children: vec![tested("XM", "xm", "//b:mid")],
        findings: vec![SignoffFinding {
            hazard: "routing_over_resistors".into(),
            item: "XM/XL/R1".into(),
            guideline: true,
            devices: vec!["XM/XL/R1".into()],
            parts: vec![
                rr_part(
                    "XM",
                    "xm",
                    "//b:mid",
                    "XL/R1",
                    rect(900, 500, 1000, 1500),
                    vec![lr("m1", rect(900, 600, 1000, 850))],
                    "25000",
                    "100000",
                    Some(transform(0, 0, 0, false)),
                ),
                rr_part(
                    "XM",
                    "xm",
                    "//b:mid",
                    "XL/R1",
                    rect(700, 500, 800, 1500),
                    vec![lr("m1", rect(700, 600, 800, 800))],
                    "20000",
                    "100000",
                    Some(transform(0, 0, 0, false)),
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_out = apply_inheritance(
        &top,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid,
            }],
        },
    );
    assert!(top_out.residual.findings.is_empty());
    assert_eq!(top_out.inherited_entries.len(), 1);

    // Strip 2 gains an extra parent crossing -> whole finding stays parent-owned (never splits!).
    let mut extra_crossing = mid.clone();
    if let Some(finding_part::Detail::ResistorRouting(rr)) =
        extra_crossing.findings[0].parts[1].detail.as_mut()
    {
        rr.crossings.push(lr("m2", rect(200, 500, 300, 700)));
    }
    let extra_out = apply_inheritance(
        &extra_crossing,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert_eq!(extra_out.residual.findings.len(), 1);
    assert!(extra_out.inherited_entries.is_empty());
    assert!(extra_out.worse_than_child.is_empty());

    // Strip 2 has same atoms but higher covered area (30000 > 20000) -> parent-owned
    // with WorseThanChild quoting child's 20 % figure!
    let mut worse_rr = mid;
    if let Some(finding_part::Detail::ResistorRouting(rr)) =
        worse_rr.findings[0].parts[1].detail.as_mut()
    {
        rr.covered_area_nm2 = "30000".into();
    }
    let worse_out = apply_inheritance(
        &worse_rr,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert_eq!(worse_out.residual.findings.len(), 1);
    let probs = typed_signoff_problems_with_inheritance(
        &worse_out.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &worse_out,
    )
    .unwrap();
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:child`'s own sign-off, which measures 20 %"),
        "{}",
        probs[0].text
    );
}

#[test]
fn mos_capacitor_area_devices_dummies_three_level_worse_and_override() {
    let mc_part =
        |inst: &str, field: &str, child: &str, devices: &[&str], dummies: &[&str], area: &str| {
            FindingPart {
                instance: inst.into(),
                field: field.into(),
                child: child.into(),
                local_item: "MOS capacitors".into(),
                detail: Some(finding_part::Detail::MosCapacitor(Box::new(
                    MosCapacitorPart {
                        devices: devices.iter().map(|s| (*s).to_owned()).collect(),
                        dummies: dummies.iter().map(|s| (*s).to_owned()).collect(),
                        total_area_nm2: area.into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }
        };

    let leaf = SignoffReport {
        cell: "leaf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["mos_capacitor_area".into()],
        estimated: vec![EstimatedFigure {
            hazard: "mos_capacitor_area".into(),
            estimate: "estimated_mos_capacitor_area".into(),
            held: 2,
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "mos_capacitor_area".into(),
            item: "MOS capacitors".into(),
            value: 12_000.0,
            limit: 10_000.0,
            ratio: 1.2,
            unit: "um^2".into(),
            guideline: true,
            estimate: "estimated_mos_capacitor_area".into(),
            devices: vec!["MC1".into()],
            parts: vec![mc_part("", "", "", &["MC1"], &["D1"], "12000000000")],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mid = SignoffReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["mos_capacitor_area".into()],
        tested_children: vec![tested("XL", "xl", "//b:leaf")],
        estimated: leaf.estimated.clone(),
        findings: vec![SignoffFinding {
            hazard: "mos_capacitor_area".into(),
            item: "MOS capacitors".into(),
            value: 12_000.0,
            limit: 10_000.0,
            ratio: 1.2,
            unit: "um^2".into(),
            guideline: true,
            estimate: "estimated_mos_capacitor_area".into(),
            devices: vec!["XL/MC1".into()],
            parts: vec![mc_part(
                "XL",
                "xl",
                "//b:leaf",
                &["MC1"],
                &["D1"],
                "12000000000",
            )],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let mid_out = apply_inheritance(
        &mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert!(mid_out.residual.findings.is_empty());
    assert_eq!(mid_out.inherited_entries.len(), 1);

    // 3-level chaining lifts both `devices` (`XL/MC1`) and `dummies` (`XL/D1`)!
    let top = SignoffReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["mos_capacitor_area".into()],
        tested_children: vec![tested("XM", "xm", "//b:mid")],
        estimated: leaf.estimated.clone(),
        findings: vec![SignoffFinding {
            hazard: "mos_capacitor_area".into(),
            item: "MOS capacitors".into(),
            value: 12_000.0,
            limit: 10_000.0,
            ratio: 1.2,
            unit: "um^2".into(),
            guideline: true,
            estimate: "estimated_mos_capacitor_area".into(),
            devices: vec!["XM/XL/MC1".into()],
            parts: vec![mc_part(
                "XM",
                "xm",
                "//b:mid",
                &["XL/MC1"],
                &["XL/D1"],
                "12000000000",
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_out = apply_inheritance(
        &top,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid,
            }],
        },
    );
    assert!(top_out.residual.findings.is_empty());
    assert_eq!(top_out.inherited_entries.len(), 1);

    // Larger total_area_nm2 on same devices/dummies -> parent-owned with WorseThanChild.
    let mut worse_mid = mid.clone();
    worse_mid.findings[0].value = 15_000.0;
    worse_mid.findings[0].ratio = 1.5;
    if let Some(finding_part::Detail::MosCapacitor(mp)) =
        worse_mid.findings[0].parts[0].detail.as_mut()
    {
        mp.total_area_nm2 = "15000000000".into();
    }
    let worse_out = apply_inheritance(
        &worse_mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert_eq!(worse_out.residual.findings.len(), 1);
    let probs = typed_signoff_problems_with_inheritance(
        &worse_out.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &worse_out,
    )
    .unwrap();
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:leaf`'s own sign-off, which measures 12000 um^2"),
        "{}",
        probs[0].text
    );

    // Matching override (8000 um^2) inherits; child declining fails closed!
    let ovr = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_mos_capacitor_area".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 8_000.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut mid_ovr = mid;
    mid_ovr.findings[0].limit = 8_000.0;
    mid_ovr.findings[0].ratio = 1.5;
    let ovr_ok = apply_inheritance(
        &mid_ovr,
        &InheritanceInputs {
            self_inputs: Some(&ovr),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &ovr,
                report: &leaf,
            }],
        },
    );
    assert!(ovr_ok.residual.findings.is_empty());
    let declined = EffectiveInputs {
        declined: vec!["estimated_mos_capacitor_area".into()],
        ..Default::default()
    };
    let ovr_bad = apply_inheritance(
        &mid_ovr,
        &InheritanceInputs {
            self_inputs: Some(&ovr),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &declined,
                report: &leaf,
            }],
        },
    );
    assert_eq!(ovr_bad.residual.findings.len(), 1);
}

#[test]
fn speed_critical_fanout_exact_devices_three_level_worse_and_override() {
    let sf_part =
        |inst: &str, field: &str, child: &str, local_item: &str, devices: &[&str], fanout: i64| {
            FindingPart {
                instance: inst.into(),
                field: field.into(),
                child: child.into(),
                local_item: local_item.into(),
                detail: Some(finding_part::Detail::SpeedCriticalFanout(Box::new(
                    SpeedCriticalFanoutPart {
                        devices: devices.iter().map(|s| (*s).to_owned()).collect(),
                        fanout,
                        limit: 10,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }
        };

    let leaf_devs: Vec<&str> = vec![
        "M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10", "M11",
    ];
    let leaf = SignoffReport {
        cell: "leaf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["speed_critical_fanout".into()],
        findings: vec![SignoffFinding {
            hazard: "speed_critical_fanout".into(),
            item: "clk".into(),
            value: 11.0,
            limit: 10.0,
            ratio: 1.1,
            unit: "devices".into(),
            guideline: true,
            nets: vec!["clk".into()],
            devices: leaf_devs.iter().map(|s| (*s).to_owned()).collect(),
            parts: vec![sf_part("", "", "", "clk", &leaf_devs, 11)],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mid = SignoffReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["speed_critical_fanout".into()],
        tested_children: vec![tested("XL", "xl", "//b:leaf")],
        findings: vec![SignoffFinding {
            hazard: "speed_critical_fanout".into(),
            item: "XL/clk".into(),
            value: 11.0,
            limit: 10.0,
            ratio: 1.1,
            unit: "devices".into(),
            guideline: true,
            nets: vec!["XL/clk".into()],
            devices: leaf_devs.iter().map(|s| format!("XL/{s}")).collect(),
            parts: vec![sf_part("XL", "xl", "//b:leaf", "clk", &leaf_devs, 11)],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let mid_out = apply_inheritance(
        &mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert!(mid_out.residual.findings.is_empty());
    assert_eq!(mid_out.inherited_entries.len(), 1);

    // 3-level chaining: XM lifts XL/M1..XL:M11 cleanly in natural order!
    let mid_lifted_devs: Vec<String> = leaf_devs.iter().map(|s| format!("XL/{s}")).collect();
    let mid_lifted_refs: Vec<&str> = mid_lifted_devs.iter().map(String::as_str).collect();
    let top = SignoffReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["speed_critical_fanout".into()],
        tested_children: vec![tested("XM", "xm", "//b:mid")],
        findings: vec![SignoffFinding {
            hazard: "speed_critical_fanout".into(),
            item: "XM/XL/clk".into(),
            value: 11.0,
            limit: 10.0,
            ratio: 1.1,
            unit: "devices".into(),
            guideline: true,
            nets: vec!["XM/XL/clk".into()],
            devices: leaf_devs.iter().map(|s| format!("XM/XL/{s}")).collect(),
            parts: vec![sf_part(
                "XM",
                "xm",
                "//b:mid",
                "XL/clk",
                &mid_lifted_refs,
                11,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_out = apply_inheritance(
        &top,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xm",
                target: "//b:mid",
                inputs: &empty,
                report: &mid,
            }],
        },
    );
    assert!(top_out.residual.findings.is_empty());
    assert_eq!(top_out.inherited_entries.len(), 1);

    // Worse fanout (12 devices, strict superset of child's 11) -> parent-owned
    // with WorseThanChild quoting child's 11 devices!
    let mut worse_devs = leaf_devs.clone();
    worse_devs.push("M12");
    let mut worse_mid = mid;
    worse_mid.findings[0].value = 12.0;
    worse_mid.findings[0].ratio = 1.2;
    worse_mid.findings[0].devices = worse_devs.iter().map(|s| format!("XL/{s}")).collect();
    worse_mid.findings[0].parts = vec![sf_part("XL", "xl", "//b:leaf", "clk", &worse_devs, 12)];
    let worse_out = apply_inheritance(
        &worse_mid,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "xl",
                target: "//b:leaf",
                inputs: &empty,
                report: &leaf,
            }],
        },
    );
    assert_eq!(worse_out.residual.findings.len(), 1);
    let probs = typed_signoff_problems_with_inheritance(
        &worse_out.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &worse_out,
    )
    .unwrap();
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:leaf`'s own sign-off, which measures 11 devices"),
        "{}",
        probs[0].text
    );
}

#[test]
fn removed_fill_rule_2_keeps_non_fill_checks_and_rejects_fill_reading_checks() {
    use crate::inheritance::{check_reads_fill, has_pruned_fill};

    for non_fill in [
        "redundant_cuts",
        "well_bias",
        "matched_cuts",
        "tap_contacts",
        "contact_coverage",
        "routing_over_resistors",
        "mos_capacitor_area",
        "speed_critical_fanout",
    ] {
        assert!(!check_reads_fill(non_fill), "{non_fill} reads no fill");
    }
    assert!(check_reads_fill("drc"));
    assert!(check_reads_fill("unknown_future_check"));

    let report_with_pruned = SignoffReport {
        removed_fill: vec![
            RemovedFill {
                path: "X1".into(),
                layers: vec![RemovedLayer {
                    layer: "m2".into(),
                    polygons: 4,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RemovedFill {
                path: "X2/SUB".into(),
                layers: vec![RemovedLayer {
                    layer: "m3".into(),
                    polygons: 2,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RemovedFill {
                path: "X3[0,1]".into(),
                layers: vec![RemovedLayer {
                    layer: "m2".into(),
                    polygons: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RemovedFill {
                path: "X10".into(),
                layers: vec![RemovedLayer {
                    layer: "m2".into(),
                    polygons: 3,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert!(has_pruned_fill(&report_with_pruned, "X1"));
    assert!(has_pruned_fill(&report_with_pruned, "X2"));
    assert!(has_pruned_fill(&report_with_pruned, "X3"));
    assert!(has_pruned_fill(&report_with_pruned, "X10"));
    assert!(!has_pruned_fill(&report_with_pruned, "X4"));
    assert!(!has_pruned_fill(&report_with_pruned, "X"));
    assert!(!has_pruned_fill(&report_with_pruned, ""));

    // Pruned fill on X1 MUST NOT revoke X1's baseline for non-fill checks like tap_contacts!
    let c = rect(0, 0, 200, 200);
    let child = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of M1".into(),
            value: 2.0,
            limit: 3.0,
            ratio: 1.5,
            unit: "%".into(),
            at_least: true,
            parts: vec![FindingPart {
                local_item: "n-well of M1".into(),
                detail: Some(finding_part::Detail::TapContacts(Box::new(
                    TapContactsPart {
                        devices: vec!["M1".into()],
                        contacts: vec![c.clone()],
                        tap_contact_area_nm2: "200".into(),
                        channel_area_nm2: "10000".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        removed_fill: vec![RemovedFill {
            path: "X1".into(),
            layers: vec![RemovedLayer {
                layer: "m2".into(),
                polygons: 8,
                ..Default::default()
            }],
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of X1/M1".into(),
            value: 2.0,
            limit: 3.0,
            ratio: 1.5,
            unit: "%".into(),
            at_least: true,
            parts: vec![FindingPart {
                instance: "X1".into(),
                field: "x1".into(),
                child: "//b:child".into(),
                local_item: "n-well of M1".into(),
                transform: MessageField::some(transform(0, 0, 0, false)),
                detail: Some(finding_part::Detail::TapContacts(Box::new(
                    TapContactsPart {
                        devices: vec!["M1".into()],
                        contacts: vec![c],
                        tap_contact_area_nm2: "200".into(),
                        channel_area_nm2: "10000".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let empty = EffectiveInputs::default();
    let out = apply_inheritance(
        &parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert!(out.residual.findings.is_empty());
    assert_eq!(out.inherited_entries.len(), 1);
}

#[test]
fn mos_capacitor_area_subset_inheritance_and_extra_atom_rejection() {
    let mc_part =
        |inst: &str, field: &str, child: &str, devices: &[&str], dummies: &[&str], area: &str| {
            FindingPart {
                instance: inst.into(),
                field: field.into(),
                child: child.into(),
                local_item: "MOS capacitors".into(),
                detail: Some(finding_part::Detail::MosCapacitor(Box::new(
                    MosCapacitorPart {
                        devices: devices.iter().map(|s| (*s).to_owned()).collect(),
                        dummies: dummies.iter().map(|s| (*s).to_owned()).collect(),
                        total_area_nm2: area.into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }
        };

    let leaf = SignoffReport {
        cell: "leaf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["mos_capacitor_area".into()],
        estimated: vec![EstimatedFigure {
            hazard: "mos_capacitor_area".into(),
            estimate: "estimated_mos_capacitor_area".into(),
            held: 4,
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "mos_capacitor_area".into(),
            item: "MOS capacitors".into(),
            value: 16_000.0,
            limit: 10_000.0,
            ratio: 1.6,
            unit: "um^2".into(),
            guideline: true,
            estimate: "estimated_mos_capacitor_area".into(),
            devices: vec!["MC1".into(), "MC2".into()],
            parts: vec![mc_part(
                "",
                "",
                "",
                &["MC1", "MC2"],
                &["D1", "D2"],
                "16000000000",
            )],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let run_parent = |devices: &[&str], dummies: &[&str], area: &str, value: f64| {
        let parent = SignoffReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            checked: vec!["mos_capacitor_area".into()],
            tested_children: vec![tested("XL", "xl", "//b:leaf")],
            estimated: leaf.estimated.clone(),
            findings: vec![SignoffFinding {
                hazard: "mos_capacitor_area".into(),
                item: "MOS capacitors".into(),
                value,
                limit: 10_000.0,
                ratio: value / 10_000.0,
                unit: "um^2".into(),
                guideline: true,
                estimate: "estimated_mos_capacitor_area".into(),
                devices: devices.iter().map(|d| format!("XL/{d}")).collect(),
                parts: vec![mc_part("XL", "xl", "//b:leaf", devices, dummies, area)],
                ..Default::default()
            }],
            ..Default::default()
        };
        apply_inheritance(
            &parent,
            &InheritanceInputs {
                self_inputs: Some(&empty),
                children: vec![ChildBaseline {
                    field: "xl",
                    target: "//b:leaf",
                    inputs: &empty,
                    report: &leaf,
                }],
            },
        )
    };

    // Subset of child devices & dummies with lower total area -> inherited (Rule 3).
    let subset_out = run_parent(&["MC1"], &["D1"], "12000000000", 12_000.0);
    assert!(subset_out.residual.findings.is_empty());
    assert_eq!(subset_out.inherited_entries.len(), 1);
    assert!(subset_out.worse_than_child.is_empty());

    // Extra device not in child -> parent-owned (even with smaller area).
    let extra_dev = run_parent(&["MC1", "MC_NEW"], &["D1"], "11000000000", 11_000.0);
    assert_eq!(extra_dev.residual.findings.len(), 1);
    assert!(extra_dev.inherited_entries.is_empty());
    assert!(extra_dev.worse_than_child.is_empty());

    // Extra dummy not in child -> parent-owned (even with smaller area).
    let extra_dum = run_parent(&["MC1"], &["D1", "D_NEW"], "11000000000", 11_000.0);
    assert_eq!(extra_dum.residual.findings.len(), 1);
    assert!(extra_dum.inherited_entries.is_empty());
    assert!(extra_dum.worse_than_child.is_empty());

    // Subset of devices & dummies but strictly larger area -> parent-owned with WorseThanChild.
    let worse_subset = run_parent(&["MC1"], &["D1"], "18000000000", 18_000.0);
    assert_eq!(worse_subset.residual.findings.len(), 1);
    assert!(worse_subset.inherited_entries.is_empty());
    let probs = typed_signoff_problems_with_inheritance(
        &worse_subset.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &worse_subset,
    )
    .unwrap();
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:leaf`'s own sign-off, which measures 16000 um^2"),
        "{}",
        probs[0].text
    );
}

#[test]
fn routing_over_resistors_subset_crossings_and_extra_crossing_rejection() {
    let lr = |layer: &str, r: Rect| LayerRect {
        layer: layer.into(),
        rect: MessageField::some(r),
        ..Default::default()
    };
    let body = rect(0, 0, 100, 1000);
    let x1 = rect(0, 100, 100, 300);
    let x2 = rect(0, 500, 100, 600);
    let x_extra = rect(0, 700, 100, 800);

    let child = SignoffReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        checked: vec!["routing_over_resistors".into()],
        findings: vec![SignoffFinding {
            hazard: "routing_over_resistors".into(),
            item: "R1".into(),
            guideline: true,
            devices: vec!["R1".into()],
            parts: vec![FindingPart {
                local_item: "R1".into(),
                detail: Some(finding_part::Detail::ResistorRouting(Box::new(
                    ResistorRoutingPart {
                        body: MessageField::some(body.clone()),
                        crossings: vec![lr("m1", x1.clone()), lr("m2", x2.clone())],
                        covered_area_nm2: "30000".into(),
                        body_area_nm2: "100000".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let run_parent = |crossings: Vec<LayerRect>, covered: &str| {
        let parent = SignoffReport {
            cell: "parent".into(),
            pdk: "sky130A".into(),
            checked: vec!["routing_over_resistors".into()],
            tested_children: vec![tested("XL", "xl", "//b:child")],
            findings: vec![SignoffFinding {
                hazard: "routing_over_resistors".into(),
                item: "XL/R1".into(),
                guideline: true,
                devices: vec!["XL/R1".into()],
                parts: vec![FindingPart {
                    instance: "XL".into(),
                    field: "xl".into(),
                    child: "//b:child".into(),
                    local_item: "R1".into(),
                    transform: MessageField::some(transform(0, 0, 0, false)),
                    detail: Some(finding_part::Detail::ResistorRouting(Box::new(
                        ResistorRoutingPart {
                            body: MessageField::some(body.clone()),
                            crossings,
                            covered_area_nm2: covered.into(),
                            body_area_nm2: "100000".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        apply_inheritance(
            &parent,
            &InheritanceInputs {
                self_inputs: Some(&empty),
                children: vec![ChildBaseline {
                    field: "xl",
                    target: "//b:child",
                    inputs: &empty,
                    report: &child,
                }],
            },
        )
    };

    // One of two crossings dropped on the same body -> inherited (Rule 3).
    let subset_out = run_parent(vec![lr("m1", x1.clone())], "20000");
    assert!(subset_out.residual.findings.is_empty());
    assert_eq!(subset_out.inherited_entries.len(), 1);
    assert!(subset_out.worse_than_child.is_empty());

    // Different/added crossing not in child -> parent-owned (even with smaller area).
    let extra_out = run_parent(vec![lr("m3", x_extra)], "10000");
    assert_eq!(extra_out.residual.findings.len(), 1);
    assert!(extra_out.inherited_entries.is_empty());
    assert!(extra_out.worse_than_child.is_empty());

    // Subset crossing with strictly larger covered fraction -> parent-owned with WorseThanChild.
    let worse_out = run_parent(vec![lr("m1", x1)], "35000");
    assert_eq!(worse_out.residual.findings.len(), 1);
    assert!(worse_out.inherited_entries.is_empty());
    let probs = typed_signoff_problems_with_inheritance(
        &worse_out.residual,
        &Known::new(),
        &|_, _| Section::GuidelineDeclines,
        &worse_out,
    )
    .unwrap();
    assert!(
        probs[0]
            .text
            .contains("worse than `//b:child`'s own sign-off, which measures 30 %"),
        "{}",
        probs[0].text
    );
}

#[test]
fn split_contact_coverage_t_shaped_run_focuses_longest_segment_not_empty_space() {
    // Asymmetric T-shaped run:
    //   horizontal bar: (0, 4000) .. (10000, 4200) -> length 10000, center (5.0 um, 4.1 um)
    //   vertical stem:  (1000, 0) .. (1200, 4000)  -> length 4000,  center (1.1 um, 2.0 um)
    // Union bbox is (0, 0) .. (10000, 4200) whose center (5.0 um, 2.1 um) lies in
    // empty space outside both segments!
    let h_bar = rect(0, 4000, 10000, 4200);
    let v_stem = rect(1000, 0, 1200, 4000);
    let t_part = |inst: &str,
                  field: &str,
                  child: &str,
                  local_item: &str,
                  segs: Vec<Rect>,
                  squares: f64,
                  tr: Option<CellTransform>| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local_item.into(),
        transform: tr.map_or_else(MessageField::none, MessageField::some),
        detail: Some(finding_part::Detail::ContactCoverage(Box::new(
            ContactCoveragePart {
                layer: "li".into(),
                by_squares: true,
                shapes: segs.clone(),
                segments: segs,
                squares,
                limit_squares: 10.0,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };

    let child = SignoffReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        checked: vec!["contact_coverage".into()],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "sig: li".into(),
            value: 12.0,
            limit: 10.0,
            ratio: 1.2,
            unit: "squares".into(),
            x_um: Some(9.99),
            y_um: Some(8.88),
            parts: vec![t_part(
                "",
                "",
                "",
                "sig: li",
                vec![v_stem.clone(), h_bar.clone()],
                12.0,
                None,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Place child rotated 90 deg CCW at (20000, 1000):
    //   h_bar  (0, 4000)-(10000, 4200) -> (-4200, 0)-(-4000, 10000) + (20000, 1000)
    //                                  = (15800, 1000)-(16000, 11000), center (15.9, 6.0)
    //   v_stem (1000, 0)-(1200, 4000)  -> (-4000, 1000)-(0, 1200) + (20000, 1000)
    //                                  = (16000, 2000)-(20000, 2200)
    // Union bbox center (17.9, 6.0) would sit in empty space!
    let t_rot90 = transform(20000, 1000, 90, false);
    let mixed_parent = SignoffReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "sig: li".into(),
            value: 14.0,
            limit: 10.0,
            ratio: 1.4,
            unit: "squares".into(),
            x_um: Some(5.0),
            y_um: Some(4.1),
            parts: vec![
                t_part(
                    "",
                    "",
                    "",
                    "sig: li",
                    vec![v_stem.clone(), h_bar.clone()],
                    14.0,
                    None,
                ),
                t_part(
                    "X1",
                    "x1",
                    "//b:child",
                    "sig: li",
                    vec![v_stem.clone(), h_bar.clone()],
                    12.0,
                    Some(t_rot90.clone()),
                ),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let empty = EffectiveInputs::default();
    let out = apply_inheritance(
        &mixed_parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );

    // Split residual (parent-owned) focuses the horizontal bar (5.0, 4.1), not bbox center (5.0, 2.1).
    assert_eq!(out.residual.findings.len(), 1);
    let res = &out.residual.findings[0];
    assert_eq!(res.x_um, Some(5.0));
    assert_eq!(res.y_um, Some(4.1));

    // Split inherited finding focuses the rotated horizontal bar (15.9, 6.0), not bbox center (17.9, 6.0).
    assert_eq!(out.inherited_entries.len(), 1);
    let InheritedEntry::Finding { finding: inh, .. } = &out.inherited_entries[0] else {
        panic!("expected InheritedEntry::Finding");
    };
    assert_eq!(inh.x_um, Some(15.9));
    assert_eq!(inh.y_um, Some(6.0));

    // Equal-length L-shaped segments break ties deterministically by sorted_rect_key
    // regardless of segment ordering in the part.
    let arm_a = rect(0, 0, 5000, 200); // key (0, 0, 5000, 200), center (2.5, 0.1)
    let arm_b = rect(0, 200, 200, 5200); // key (0, 200, 200, 5200), center (0.1, 2.7)
    for seg_order in [
        vec![arm_a.clone(), arm_b.clone()],
        vec![arm_b.clone(), arm_a.clone()],
    ] {
        let tie_parent = SignoffReport {
            cell: "parent".into(),
            pdk: "sky130A".into(),
            checked: vec!["contact_coverage".into()],
            tested_children: vec![tested("X1", "x1", "//b:child")],
            findings: vec![SignoffFinding {
                hazard: "contact_coverage".into(),
                item: "sig: li".into(),
                value: 14.0,
                limit: 10.0,
                ratio: 1.4,
                unit: "squares".into(),
                parts: vec![
                    t_part("", "", "", "sig: li", seg_order, 14.0, None),
                    t_part(
                        "X1",
                        "x1",
                        "//b:child",
                        "sig: li",
                        vec![v_stem.clone(), h_bar.clone()],
                        12.0,
                        Some(t_rot90.clone()),
                    ),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let tie_out = apply_inheritance(
            &tie_parent,
            &InheritanceInputs {
                self_inputs: Some(&empty),
                children: vec![ChildBaseline {
                    field: "x1",
                    target: "//b:child",
                    inputs: &empty,
                    report: &child,
                }],
            },
        );
        assert_eq!(tie_out.residual.findings[0].x_um, Some(2.5));
        assert_eq!(tie_out.residual.findings[0].y_um, Some(0.1));
    }

    // Unsplit single-holder inherited finding preserves its original x_um/y_um verbatim.
    let unsplit_parent = SignoffReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        checked: vec!["contact_coverage".into()],
        tested_children: vec![tested("X1", "x1", "//b:child")],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "sig: li".into(),
            value: 12.0,
            limit: 10.0,
            ratio: 1.2,
            unit: "squares".into(),
            x_um: Some(12.34),
            y_um: Some(56.78),
            parts: vec![t_part(
                "X1",
                "x1",
                "//b:child",
                "sig: li",
                vec![v_stem, h_bar],
                12.0,
                Some(t_rot90),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let unsplit_out = apply_inheritance(
        &unsplit_parent,
        &InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "x1",
                target: "//b:child",
                inputs: &empty,
                report: &child,
            }],
        },
    );
    assert!(unsplit_out.residual.findings.is_empty());
    let InheritedEntry::Finding {
        finding: unsplit_inh,
        ..
    } = &unsplit_out.inherited_entries[0]
    else {
        panic!("expected InheritedEntry::Finding");
    };
    assert_eq!(unsplit_inh.x_um, Some(12.34));
    assert_eq!(unsplit_inh.y_um, Some(56.78));
}
