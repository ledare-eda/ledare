// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the shared package-deck guideline and G13 inheritance
//! engine (`inheritance.rs`).

use cell_rust_proto::ledare::{EndPadStatus, Rect, RelaxedExplanation, RelaxedKind, Shape};
use drc_proto::drc::{Place, Rule, Violation};
use drc_report_rust_proto::ledare::{DirectPlacement, DrcReport, GuidelineOrigin};
use exceptions_rust_proto::ledare::EffectiveInputs;
use placement_transform_rust_proto::ledare::PlacementTransform;
use report_rust_proto::ledare::{
    EndPadFinding, EndPadLanding, G13LineFinding, RemovedFill, SignoffReport, StatedLeastWidth,
    StatedNoEndPad, TestedChild,
};

use super::*;
use crate::{Package, Source, problems_with_inheritance};
use rules_rust_proto::drc::RuleKind;

fn tf(x: i64, y: i64, rotation: i32, mirror: bool) -> PlacementTransform {
    PlacementTransform {
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

fn direct_placement(instance: &str, cell: &str, t: PlacementTransform) -> DirectPlacement {
    DirectPlacement {
        instance: instance.into(),
        cell: cell.into(),
        transform: Some(t).into(),
        ..Default::default()
    }
}

fn direct_placement_with_subtree(
    instance: &str,
    cell: &str,
    t: PlacementTransform,
    subtree_cells: &[&str],
) -> DirectPlacement {
    DirectPlacement {
        instance: instance.into(),
        cell: cell.into(),
        transform: Some(t).into(),
        subtree_cells: subtree_cells.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}

fn tested_child(instance: &str, field: &str, target: &str) -> TestedChild {
    TestedChild {
        instance: instance.into(),
        field: field.into(),
        target: target.into(),
        ..Default::default()
    }
}

fn drc_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> drc_proto::drc::Rect {
    drc_proto::drc::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn cell_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn place_val(cell: &str, value: &str, bounds: Option<drc_proto::drc::Rect>) -> Place {
    Place {
        cell: cell.into(),
        role: "r".into(),
        value: value.into(),
        bounds_nm: bounds.into(),
        ..Default::default()
    }
}

fn violation_of(places: Vec<Place>) -> Violation {
    Violation {
        places,
        ..Default::default()
    }
}

fn guideline_rule(name: &str, guideline: &str, violations: Vec<Violation>) -> Rule {
    Rule {
        name: name.into(),
        guideline: guideline.into(),
        kind: RuleKind::guideline.into(),
        violations,
        ..Default::default()
    }
}

fn drc_report(
    pdk: &str,
    cell: &str,
    rules: Vec<Rule>,
    sources: &[Source],
    placements: Vec<DirectPlacement>,
) -> DrcReport {
    let count = rules.iter().map(|r| r.violations.len()).sum::<usize>();
    let origins = if sources.is_empty() {
        vec![
            GuidelineOrigin {
                source: Source::BLOCK.into(),
                ..Default::default()
            };
            count
        ]
    } else {
        sources
            .iter()
            .map(|&s| GuidelineOrigin {
                source: s.into(),
                ..Default::default()
            })
            .collect()
    };
    DrcReport {
        pdk: pdk.into(),
        cell: cell.into(),
        guidelines: rules,
        guideline_findings: count as i64,
        guideline_origins: origins,
        placements,
        ..Default::default()
    }
}

fn signoff_report(pdk: &str, cell: &str, tested: Vec<TestedChild>) -> SignoffReport {
    SignoffReport {
        pdk: pdk.into(),
        cell: cell.into(),
        tested_children: tested,
        ..Default::default()
    }
}

/// Forward-transforms a child coordinate `(x_nm, y_nm)` by `t` into parent nm
/// and formats as decimal µm string matching KLayout's marker format.
fn fwd_um(x_nm: i64, y_nm: i64, t: &PlacementTransform) -> String {
    let xi = x_nm;
    let yi = if t.mirror { -y_nm } else { y_nm };
    let (rx, ry) = match t.rotation.rem_euclid(360) {
        0 => (xi, yi),
        90 => (-yi, xi),
        180 => (-xi, -yi),
        270 => (yi, -xi),
        _ => panic!("invalid rotation"),
    };
    let fx = rx + t.x;
    let fy = ry + t.y;
    format!("{},{}", nm_to_um_str(fx), nm_to_um_str(fy))
}

fn nm_to_um_str(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let abs = nm.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let s = format!("{frac:03}");
        format!("{sign}{whole}.{}", s.trim_end_matches('0'))
    }
}

fn shape_cut(layer: &str, r: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: "n".into(),
        rect: Some(r).into(),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn g13_finding(
    cell: &str,
    net: &str,
    layer: &str,
    r: Rect,
    kind: RelaxedKind,
    scope: &str,
    explanation: RelaxedExplanation,
    why: &str,
) -> G13LineFinding {
    G13LineFinding {
        cell: cell.into(),
        net: net.into(),
        layer: layer.into(),
        line: Some(r).into(),
        target_width_nm: 300,
        drawn_width_nm: 230,
        explanation: explanation.into(),
        why: why.into(),
        kind: kind.into(),
        scope: scope.into(),
        ..Default::default()
    }
}

#[test]
fn parse_um_to_fm_exact_decimals_exponents_and_fail_closed() {
    assert_eq!(parse_um_to_fm("0"), Some(0));
    assert_eq!(parse_um_to_fm("-0.000"), Some(0));
    assert_eq!(parse_um_to_fm("1"), Some(1_000_000_000));
    assert_eq!(parse_um_to_fm("-2.345"), Some(-2_345_000_000));
    assert_eq!(parse_um_to_fm("+0.000000001"), Some(1));
    assert_eq!(parse_um_to_fm("1.25e-3"), Some(1_250_000));
    assert_eq!(parse_um_to_fm("100e-11"), Some(1));
    assert_eq!(parse_um_to_fm("2.5E2"), Some(250_000_000_000));
    assert_eq!(parse_um_to_fm(".5"), Some(500_000_000));
    assert_eq!(parse_um_to_fm("5."), Some(5_000_000_000));

    // Fail closed on invalid syntax, too-fine precision, or exponent overflow.
    assert_eq!(parse_um_to_fm(""), None);
    assert_eq!(parse_um_to_fm("   "), None);
    assert_eq!(parse_um_to_fm("."), None);
    assert_eq!(parse_um_to_fm("-"), None);
    assert_eq!(parse_um_to_fm("1.2.3"), None);
    assert_eq!(parse_um_to_fm("NaN"), None);
    assert_eq!(parse_um_to_fm("inf"), None);
    assert_eq!(parse_um_to_fm("0.0000000001"), None); // finer than 1 fm
    assert_eq!(parse_um_to_fm("1e-10"), None);
    assert_eq!(parse_um_to_fm("1e35"), None);
    assert_eq!(parse_um_to_fm("1e"), None);
}

#[test]
fn canonical_geometry_round_trips_all_d4_orientations_and_primitives() {
    // Non-symmetric box, polygon with closing vertex & hole, edge, symmetric
    // edge-pair (`|`), and asymmetric edge-pair (`/`).
    let box_pts = [(100_i64, 200_i64), (450, 725)];
    let poly_outer = [(100, 200), (600, 200), (600, 500), (350, 500), (100, 350)];
    let poly_hole = [(200, 250), (300, 250), (300, 320), (200, 320)];
    let edge_pts = [(120, 340), (560, 780)];
    let ep_a = [(100, 100), (100, 500)];
    let ep_b = [(350, 500), (350, 100)];

    let child_box = parse_and_canonicalize("box: (0.1,0.2;0.45,0.725)", None).unwrap();
    let child_poly = parse_and_canonicalize(
        "polygon: (0.1,0.2;0.6,0.2;0.6,0.5;0.35,0.5;0.1,0.35;0.1,0.2/0.2,0.25;0.3,0.25;0.3,0.32;0.2,0.32)",
        None,
    )
    .unwrap();
    let child_edge = parse_and_canonicalize("edge: (0.12,0.34;0.56,0.78)", None).unwrap();
    let child_ep_sym =
        parse_and_canonicalize("edge-pair: (0.1,0.1;0.1,0.5)|(0.35,0.5;0.35,0.1)", None).unwrap();
    let child_ep_asym =
        parse_and_canonicalize("edge-pair: (0.1,0.1;0.1,0.5)/(0.35,0.5;0.35,0.1)", None).unwrap();

    // Polygon invariance under cyclic shift and winding reversal.
    let child_poly_rev = parse_and_canonicalize(
        "polygon: (0.35,0.5;0.6,0.5;0.6,0.2;0.1,0.2;0.1,0.35/0.3,0.32;0.3,0.25;0.2,0.25;0.2,0.32)",
        None,
    )
    .unwrap();
    assert_eq!(child_poly, child_poly_rev);

    // Symmetric edge-pair ignores order of the two edges; asymmetric preserves it.
    let child_ep_sym_swapped =
        parse_and_canonicalize("edge-pair: (0.35,0.1;0.35,0.5)|(0.1,0.5;0.1,0.1)", None).unwrap();
    assert_eq!(child_ep_sym, child_ep_sym_swapped);
    let child_ep_asym_swapped =
        parse_and_canonicalize("edge-pair: (0.35,0.1;0.35,0.5)/(0.1,0.5;0.1,0.1)", None).unwrap();
    assert_ne!(child_ep_asym, child_ep_asym_swapped);

    for mirror in [false, true] {
        for rot in [0, 90, 180, 270] {
            let t = tf(-27_355, 14_820, rot, mirror);

            let p_box = format!(
                "box: ({};{})",
                fwd_um(box_pts[0].0, box_pts[0].1, &t),
                fwd_um(box_pts[1].0, box_pts[1].1, &t)
            );
            assert_eq!(
                parse_and_canonicalize(&p_box, Some(&t)),
                Some(child_box.clone()),
                "box failed at rot={rot} mirror={mirror}"
            );

            // Reverse outer vertices and rotate index to exercise canonicalization.
            let outer_str = poly_outer
                .iter()
                .rev()
                .map(|&(x, y)| fwd_um(x, y, &t))
                .collect::<Vec<_>>()
                .join(";");
            let hole_str = poly_hole
                .iter()
                .map(|&(x, y)| fwd_um(x, y, &t))
                .collect::<Vec<_>>()
                .join(";");
            let p_poly = format!("polygon: ({outer_str}/{hole_str})");
            assert_eq!(
                parse_and_canonicalize(&p_poly, Some(&t)),
                Some(child_poly.clone()),
                "polygon failed at rot={rot} mirror={mirror}"
            );

            let p_edge = format!(
                "edge: ({};{})",
                fwd_um(edge_pts[1].0, edge_pts[1].1, &t),
                fwd_um(edge_pts[0].0, edge_pts[0].1, &t)
            );
            assert_eq!(
                parse_and_canonicalize(&p_edge, Some(&t)),
                Some(child_edge.clone()),
                "edge failed at rot={rot} mirror={mirror}"
            );

            let p_ep_sym = format!(
                "edge-pair: ({};{})|({};{})",
                fwd_um(ep_b[0].0, ep_b[0].1, &t),
                fwd_um(ep_b[1].0, ep_b[1].1, &t),
                fwd_um(ep_a[0].0, ep_a[0].1, &t),
                fwd_um(ep_a[1].0, ep_a[1].1, &t)
            );
            assert_eq!(
                parse_and_canonicalize(&p_ep_sym, Some(&t)),
                Some(child_ep_sym.clone()),
                "symmetric edge-pair failed at rot={rot} mirror={mirror}"
            );

            let p_ep_asym = format!(
                "edge-pair: ({};{})/({};{})",
                fwd_um(ep_a[1].0, ep_a[1].1, &t),
                fwd_um(ep_a[0].0, ep_a[0].1, &t),
                fwd_um(ep_b[1].0, ep_b[1].1, &t),
                fwd_um(ep_b[0].0, ep_b[0].1, &t)
            );
            assert_eq!(
                parse_and_canonicalize(&p_ep_asym, Some(&t)),
                Some(child_ep_asym.clone()),
                "asymmetric edge-pair failed at rot={rot} mirror={mirror}"
            );
        }
    }

    // Fail closed on empty, malformed, invalid rotation, or missing prefix.
    assert_eq!(parse_and_canonicalize("", None), None);
    assert_eq!(parse_and_canonicalize("text: foo", None), None);
    assert_eq!(parse_and_canonicalize("polygon: (0,0;1,0)", None), None);
    assert_eq!(
        parse_and_canonicalize("edge-pair: (0,0;1,0)|(0,1;1,1)/(0,2;1,2)", None),
        None
    );
    assert_eq!(
        parse_and_canonicalize("box: (0,0;1,1)", Some(&tf(0, 0, 45, false))),
        None
    );
}

#[test]
fn flat_markers_inherit_across_rotations_mirrors_and_three_levels() {
    // Leaf has 1 marker on PL.3b at box (100, 200; 300, 400) nm.
    let leaf_drc = drc_report(
        "gf180mcuD",
        "leaf_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "leaf_c",
                "box: (0.1,0.2;0.3,0.4)",
                Some(drc_rect(100, 200, 300, 400)),
            )])],
        )],
        &[],
        vec![],
    );
    let leaf_so = signoff_report("gf180mcuD", "leaf_c", vec![]);
    let leaf_inputs = EffectiveInputs::default();

    // Mid places Leaf at XL with rot=180, mirror=true, translate=(1000, 2000).
    let t_xl = tf(1000, 2000, 180, true);
    let mid_marker = format!(
        "box: ({};{})",
        fwd_um(100, 200, &t_xl),
        fwd_um(300, 400, &t_xl)
    );
    let mid_drc = drc_report(
        "gf180mcuD",
        "mid_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val("mid_c", &mid_marker, None)])],
        )],
        &[],
        vec![direct_placement("XL", "leaf_c", t_xl.clone())],
    );
    let mid_so = signoff_report(
        "gf180mcuD",
        "mid_c",
        vec![tested_child("XL", "leaf", "//leaf")],
    );
    let mid_inputs = EffectiveInputs::default();

    let mid_inh = GuidelineInheritanceInputs {
        self_inputs: Some(&mid_inputs),
        children: vec![GuidelineChildBaseline {
            field: "leaf",
            target: "//leaf",
            inputs: &leaf_inputs,
            drc: Some(&leaf_drc),
            signoff: Some(&leaf_so),
        }],
    };
    let mid_out =
        problems_with_inheritance(&mid_drc, &[], Package::default(), Some(&mid_so), &mid_inh)
            .unwrap();
    assert!(mid_out.problems.is_empty(), "{:?}", mid_out.problems);
    assert_eq!(mid_out.inheritance.inherited_markers.len(), 1);
    assert_eq!(
        mid_out.inheritance.all_inherited_children,
        vec![InheritedChildSummary {
            target: "//leaf".into(),
            instances: vec!["XL".into()],
            count: 1,
        }]
    );

    // Top places Mid at XM with rot=90, mirror=false, translate=(-5000, 3000):
    // 3-level chaining works purely from Mid's standalone flat DrcReport!
    let t_xm = tf(-5000, 3000, 90, false);
    // Child box in Mid is (700, 2200) to (900, 2400).
    let mid_box = apply_placement_transform_rect(&t_xl, &cell_rect(100, 200, 300, 400)).unwrap();
    let top_marker = format!(
        "box: ({};{})",
        fwd_um(mid_box.x0, mid_box.y0, &t_xm),
        fwd_um(mid_box.x1, mid_box.y1, &t_xm)
    );
    let top_drc = drc_report(
        "gf180mcuD",
        "top_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val("top_c", &top_marker, None)])],
        )],
        &[],
        vec![direct_placement("XM", "mid_c", t_xm)],
    );
    let top_so = signoff_report(
        "gf180mcuD",
        "top_c",
        vec![tested_child("XM", "mid", "//mid")],
    );
    let top_inputs = EffectiveInputs::default();
    let top_inh = GuidelineInheritanceInputs {
        self_inputs: Some(&top_inputs),
        children: vec![GuidelineChildBaseline {
            field: "mid",
            target: "//mid",
            inputs: &mid_inputs,
            drc: Some(&mid_drc),
            signoff: Some(&mid_so),
        }],
    };
    let top_out =
        problems_with_inheritance(&top_drc, &[], Package::default(), Some(&top_so), &top_inh)
            .unwrap();
    assert!(top_out.problems.is_empty(), "{:?}", top_out.problems);
    assert_eq!(
        top_out.inheritance.all_inherited_children,
        vec![InheritedChildSummary {
            target: "//mid".into(),
            instances: vec!["XM".into()],
            count: 1,
        }]
    );
}

#[test]
fn replaced_marker_at_equal_count_does_not_inherit() {
    // Child has 1 marker at (0.1,0.2;0.3,0.4); parent fixed it and added a
    // brand new marker at (5,5;5.2,5.2) -> equal count (1), different geometry.
    let child_drc = drc_report(
        "gf180mcuD",
        "child_c",
        vec![guideline_rule(
            "DF.1b",
            "DF.1b",
            vec![violation_of(vec![place_val(
                "child_c",
                "edge-pair: (0.1,0.2;0.1,0.4)|(0.3,0.4;0.3,0.2)",
                None,
            )])],
        )],
        &[],
        vec![],
    );
    let parent_drc = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "DF.1b",
            "DF.1b",
            vec![violation_of(vec![place_val(
                "parent_c",
                "edge-pair: (5,5;5,5.2)|(5.2,5.2;5.2,5)",
                None,
            )])],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(0, 0, 0, false))],
    );
    let parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("XC", "c", "//c")],
    );
    let inputs = EffectiveInputs::default();
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &inputs,
            drc: Some(&child_drc),
            signoff: None,
        }],
    };
    let out =
        problems_with_inheritance(&parent_drc, &[], Package::default(), Some(&parent_so), &inh)
            .unwrap();
    assert!(out.inheritance.inherited_markers.is_empty());
    assert_eq!(out.problems.len(), 1);
    assert!(out.problems[0].contains("DF.1b: 1 undeclined guideline finding(s)"));
}

#[test]
fn deep_variant_ambiguity_and_multiset_consumption_fail_closed() {
    let child_drc = drc_report(
        "gf180mcuD",
        "child_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![place_val(
                "child_c",
                "edge: (0,0;0,1)",
                None,
            )])],
        )],
        &[],
        vec![],
    );
    let inputs = EffectiveInputs::default();
    let child_bl = GuidelineChildBaseline {
        field: "c",
        target: "//c",
        inputs: &inputs,
        drc: Some(&child_drc),
        signoff: None,
    };

    // 1. Deep-mode variant != "" always fails closed.
    let mut variant_place = place_val("child_c", "edge: (0,0;0,1)", None);
    variant_place.variant = "child_c$1".into();
    let parent_variant = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![variant_place])],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(0, 0, 0, false))],
    );
    let parent_so_one = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("XC", "c", "//c")],
    );
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![child_bl.clone()],
    };
    let out = inherit_guidelines(
        &parent_variant,
        Some(&parent_so_one),
        Package::default(),
        &inh,
    );
    assert!(out.inherited_markers.is_empty());

    // 2. Deep-mode variant == "" with unique verified placement inherits.
    let parent_deep_one = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![place_val(
                "child_c",
                "edge: (0,0;0,1)",
                None,
            )])],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(1000, 0, 0, false))],
    );
    let out = inherit_guidelines(
        &parent_deep_one,
        Some(&parent_so_one),
        Package::default(),
        &inh,
    );
    assert_eq!(out.inherited_markers.len(), 1);
    assert_eq!(out.inherited_markers[&(0, 0)].instance, "XC");

    // 3. Deep-mode variant == "" with TWO placements of child_c fails closed.
    let parent_deep_two = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![place_val(
                "child_c",
                "edge: (0,0;0,1)",
                None,
            )])],
        )],
        &[],
        vec![
            direct_placement("X1", "child_c", tf(0, 0, 0, false)),
            direct_placement("X2", "child_c", tf(5000, 0, 0, false)),
        ],
    );
    let parent_so_two = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("X1", "c", "//c"),
            tested_child("X2", "c", "//c"),
        ],
    );
    let out = inherit_guidelines(
        &parent_deep_two,
        Some(&parent_so_two),
        Package::default(),
        &inh,
    );
    assert!(out.inherited_markers.is_empty());

    // 3b. Deep-mode variant == "" when child_c is placed BOTH directly as
    // verified X1 AND inside a wrapper UNIT/X2 fails closed via subtree_cells.
    let parent_deep_wrapped = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![place_val(
                "child_c",
                "edge: (0,0;0,1)",
                None,
            )])],
        )],
        &[],
        vec![
            direct_placement_with_subtree("X1", "child_c", tf(0, 0, 0, false), &["child_c"]),
            direct_placement_with_subtree(
                "UNIT",
                "unit_c",
                tf(5000, 0, 0, false),
                &["child_c", "unit_c"],
            ),
        ],
    );
    let parent_so_x1 = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("X1", "c", "//c")],
    );
    let out = inherit_guidelines(
        &parent_deep_wrapped,
        Some(&parent_so_x1),
        Package::default(),
        &inh,
    );
    assert!(out.inherited_markers.is_empty());

    // 4. Coincident flat placements matching the same marker fail closed.
    let parent_coincident = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![violation_of(vec![place_val(
                "parent_c",
                "edge: (0,0;0,1)",
                None,
            )])],
        )],
        &[],
        vec![
            direct_placement("X1", "child_c", tf(0, 0, 0, false)),
            direct_placement("X2", "child_c", tf(0, 0, 0, false)),
        ],
    );
    let out = inherit_guidelines(
        &parent_coincident,
        Some(&parent_so_two),
        Package::default(),
        &inh,
    );
    assert!(out.inherited_markers.is_empty());

    // 5. 1-to-1 multiset consumption: child has 1 copy, parent has 2 identical
    // flat markers -> only 1 is inherited, 1 stays parent-owned.
    let parent_dup = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "SH.4",
            "SH.4",
            vec![
                violation_of(vec![place_val("parent_c", "edge: (0,0;0,1)", None)]),
                violation_of(vec![place_val("parent_c", "edge: (0,0;0,1)", None)]),
            ],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(0, 0, 0, false))],
    );
    let out = inherit_guidelines(&parent_dup, Some(&parent_so_one), Package::default(), &inh);
    assert_eq!(out.inherited_markers.len(), 1);
}

#[test]
fn pruned_fill_blocks_package_deck_guidelines_but_allows_g13() {
    let child_drc = drc_report(
        "gf180mcuD",
        "child_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "child_c",
                "box: (0,0;0.2,0.2)",
                None,
            )])],
        )],
        &[],
        vec![],
    );
    let g13_line = g13_finding(
        "child_c",
        "vdd",
        "m1",
        cell_rect(0, 0, 200, 1000),
        RelaxedKind::RELAXED_WIDTH,
        "",
        RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
        "",
    );
    let mut child_so = signoff_report("gf180mcuD", "child_c", vec![]);
    child_so.g13_lines.push(g13_line.clone());

    let parent_drc = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "parent_c",
                "box: (1,2;1.2,2.2)",
                None,
            )])],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(1000, 2000, 0, false))],
    );
    let mut parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("XC", "c", "//c")],
    );
    parent_so.g13_lines.push(g13_line);
    parent_so.removed_fill.push(RemovedFill {
        path: "XC/fill".into(),
        ..Default::default()
    });

    let inputs = EffectiveInputs::default();
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &inputs,
            drc: Some(&child_drc),
            signoff: Some(&child_so),
        }],
    };
    let out = inherit_guidelines(&parent_drc, Some(&parent_so), Package::default(), &inh);
    // Package-deck guideline is BLOCKED by pruned fill on XC.
    assert!(out.inherited_markers.is_empty());
    // G13 (drawn cells only) STILL INHERITS despite pruned fill!
    assert_eq!(out.inherited_g13.len(), 1);
    assert_eq!(out.inherited_g13[&0].child, "//c");
    assert_eq!(
        out.inherited_g13[&0].top_boxes,
        vec![("XC".into(), Some(cell_rect(1000, 2000, 1200, 3000)))]
    );
}

#[test]
fn mixed_own_and_inherited_pins_residual_and_stale_decline_names_children() {
    let child_a_drc = drc_report(
        "gf180mcuD",
        "ca",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "ca",
                "box: (0,0;0.2,0.2)",
                None,
            )])],
        )],
        &[],
        vec![],
    );
    let child_b_drc = drc_report(
        "gf180mcuD",
        "cb",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "cb",
                "box: (0,0;0.3,0.3)",
                None,
            )])],
        )],
        &[],
        vec![],
    );
    let parent_mixed = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![
                violation_of(vec![place_val("parent_c", "box: (0,0;0.2,0.2)", None)]),
                violation_of(vec![place_val("parent_c", "box: (5,0;5.3,0.3)", None)]),
                violation_of(vec![place_val("parent_c", "box: (9,9;9.5,9.5)", None)]),
            ],
        )],
        &[],
        vec![
            direct_placement("XA", "ca", tf(0, 0, 0, false)),
            direct_placement("XB", "cb", tf(5000, 0, 0, false)),
        ],
    );
    let parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("XA", "a", "//a"),
            tested_child("XB", "b", "//b"),
        ],
    );
    let inputs = EffectiveInputs::default();
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![
            GuidelineChildBaseline {
                field: "a",
                target: "//a",
                inputs: &inputs,
                drc: Some(&child_a_drc),
                signoff: None,
            },
            GuidelineChildBaseline {
                field: "b",
                target: "//b",
                inputs: &inputs,
                drc: Some(&child_b_drc),
                signoff: None,
            },
        ],
    };

    // Parent pins ONLY its 1 own residual finding -> passes!
    let accepted = vec![("PL.3b", vec![("PL.3b_LV", 1)])];
    let ok = problems_with_inheritance(
        &parent_mixed,
        &accepted,
        Package::default(),
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert!(ok.problems.is_empty(), "{:?}", ok.problems);
    assert_eq!(ok.inheritance.inherited_markers.len(), 2);

    // Parent pins total count 3 -> fails showing found {'PL.3b_LV': 1}.
    let wrong = vec![("PL.3b", vec![("PL.3b_LV", 3)])];
    let bad = problems_with_inheritance(
        &parent_mixed,
        &wrong,
        Package::default(),
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert_eq!(bad.problems.len(), 1);
    assert!(bad.problems[0].contains("found {'PL.3b_LV': 1}"));

    // Parent has ONLY the 2 inherited findings (0 own) and declines PL.3b ->
    // stale decline names BOTH `//a` and `//b`!
    let parent_only_inherited = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![
                violation_of(vec![place_val("parent_c", "box: (0,0;0.2,0.2)", None)]),
                violation_of(vec![place_val("parent_c", "box: (5,0;5.3,0.3)", None)]),
            ],
        )],
        &[],
        vec![
            direct_placement("XA", "ca", tf(0, 0, 0, false)),
            direct_placement("XB", "cb", tf(5000, 0, 0, false)),
        ],
    );
    let stale_two = problems_with_inheritance(
        &parent_only_inherited,
        &accepted,
        Package::default(),
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert_eq!(
        stale_two.problems,
        vec![
            "PL.3b: decline has no own findings, which is `//a` and `//b`'s, as their own \
             sign-offs find it; remove it"
        ]
    );

    // Single child stale decline wording.
    let parent_one_inherited = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "PL.3b_LV",
            "PL.3b",
            vec![violation_of(vec![place_val(
                "parent_c",
                "box: (0,0;0.2,0.2)",
                None,
            )])],
        )],
        &[],
        vec![direct_placement("XA", "ca", tf(0, 0, 0, false))],
    );
    let stale_one = problems_with_inheritance(
        &parent_one_inherited,
        &accepted,
        Package::default(),
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert_eq!(
        stale_one.problems,
        vec![
            "PL.3b: decline has no own findings, which is `//a`'s, as its own sign-off finds \
             it; remove it"
        ]
    );
}

#[test]
fn dfm2_stays_parent_owned_while_stated_least_widths_still_explains() {
    let pkg = Package {
        relaxed_widths: &["DFM.2"],
        ..Default::default()
    };
    // Sol's pair-swap scenario: child emits wires A and B for pair A/B; parent
    // adds wire C beside B and a short shape beside A eliminating A/B, so
    // parent emits B and C for the new pair B/C. B's polygon matches the
    // child's B identically, yet DFM.2 stays conservatively parent-owned.
    let child_drc = drc_report(
        "gf180mcuD",
        "child_c",
        vec![guideline_rule(
            "DFM.2_Metal1",
            "DFM.2",
            vec![
                violation_of(vec![place_val(
                    "child_c",
                    "box: (0,0;0.23,1)",
                    Some(drc_rect(0, 0, 230, 1000)),
                )]),
                violation_of(vec![place_val(
                    "child_c",
                    "box: (0.46,0;0.69,2.5)",
                    Some(drc_rect(460, 0, 690, 2500)),
                )]),
            ],
        )],
        &[],
        vec![],
    );
    let parent_drc = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "DFM.2_Metal1",
            "DFM.2",
            vec![
                violation_of(vec![place_val(
                    "parent_c",
                    "box: (0.46,0;0.69,2.5)",
                    Some(drc_rect(460, 0, 690, 2500)),
                )]),
                violation_of(vec![place_val(
                    "parent_c",
                    "box: (0.92,1.5;1.15,2.5)",
                    Some(drc_rect(920, 1500, 1150, 2500)),
                )]),
            ],
        )],
        &[],
        vec![direct_placement("XC", "child_c", tf(0, 0, 0, false))],
    );
    let parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("XC", "c", "//c")],
    );
    let child_so = signoff_report("gf180mcuD", "child_c", vec![]);
    let inputs = EffectiveInputs::default();
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &inputs,
            drc: Some(&child_drc),
            signoff: Some(&child_so),
        }],
    };

    // 1. Both B (matching child's B polygon) and C stay parent-owned (0
    // inherited), so pinning C alone fails and parent must pin both.
    let out = inherit_guidelines(&parent_drc, Some(&parent_so), pkg, &inh);
    assert!(out.inherited_markers.is_empty());
    let res_c_only = problems_with_inheritance(
        &parent_drc,
        &[("DFM.2", vec![("DFM.2_Metal1", 1)])],
        pkg,
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert_eq!(res_c_only.problems.len(), 1);
    assert!(res_c_only.problems[0].contains("findings differ"));
    let res_both = problems_with_inheritance(
        &parent_drc,
        &[("DFM.2", vec![("DFM.2_Metal1", 2)])],
        pkg,
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert!(res_both.problems.is_empty(), "{:?}", res_both.problems);

    // 2. Stated `least_widths` recorded in `SignoffReport` (`records.rs`) still
    // explains the stated wire without inheritance.
    let mut parent_so_stated = parent_so.clone();
    parent_so_stated.stated_least_widths.push(StatedLeastWidth {
        cell: "parent_c".into(),
        layer: "m1".into(),
        line: Some(cell_rect(460, 0, 690, 2500)).into(),
        scope: "XC".into(),
        why: "narrow child bus".into(),
        ..Default::default()
    });
    let res_stated = problems_with_inheritance(
        &parent_drc,
        &[("DFM.2", vec![("DFM.2_Metal1", 1)])],
        pkg,
        Some(&parent_so_stated),
        &inh,
    )
    .unwrap();
    assert!(res_stated.problems.is_empty(), "{:?}", res_stated.problems);
    assert!(res_stated.inheritance.inherited_markers.is_empty());
}

#[test]
fn dmf5_unexplained_block_stays_parent_owned_while_records_and_invariants_hold() {
    let pkg = Package {
        end_pads: &["DMF.5"],
        ..Default::default()
    };
    let inputs = EffectiveInputs::default();
    // Widened-wire cut with no `end_pad_landings` record (normal for hand-drawn
    // BLOCK cuts without `no_end_pads` or a pass outcome): cut polygon and
    // BLOCK source match the child identically, yet DMF.5 stays conservatively
    // parent-owned.
    let child_drc_block = drc_report(
        "gf180mcuD",
        "child_c",
        vec![guideline_rule(
            "DMF.5_Via1_Metal1",
            "DMF.5",
            vec![violation_of(vec![place_val(
                "child_c",
                "box: (0,0;0.26,0.26)",
                Some(drc_rect(0, 0, 260, 260)),
            )])],
        )],
        &[Source::BLOCK],
        vec![],
    );
    let child_so_clean = signoff_report("gf180mcuD", "child_c", vec![]);

    let parent_drc_block = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "DMF.5_Via1_Metal1",
            "DMF.5",
            vec![violation_of(vec![place_val(
                "parent_c",
                "box: (1,2;1.26,2.26)",
                Some(drc_rect(1000, 2000, 1260, 2260)),
            )])],
        )],
        &[Source::BLOCK],
        vec![direct_placement("XC", "child_c", tf(1000, 2000, 0, false))],
    );
    let parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("XC", "c", "//c")],
    );
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &inputs,
            drc: Some(&child_drc_block),
            signoff: Some(&child_so_clean),
        }],
    };

    // 1. Unexplained BLOCK DMF.5 stays parent-owned even with no
    // `end_pad_landings` record (or with a child-scope landing record).
    let out =
        problems_with_inheritance(&parent_drc_block, &[], pkg, Some(&parent_so), &inh).unwrap();
    assert!(out.inheritance.inherited_markers.is_empty());
    assert_eq!(out.problems.len(), 1);
    assert!(out.problems[0].contains("undeclined guideline finding"));

    // 2. Stated `no_end_pads` in `SignoffReport` (`records.rs`) still explains
    // the cut without inheritance.
    let mut parent_so_stated = parent_so.clone();
    parent_so_stated.end_pad_landings.push(EndPadLanding {
        cell: "parent_c".into(),
        cut: Some(shape_cut("via1", cell_rect(1000, 2000, 1260, 2260))).into(),
        metal: "m1".into(),
        along: "x".into(),
        scope: "XC".into(),
        ..Default::default()
    });
    parent_so_stated.stated_no_end_pads.push(StatedNoEndPad {
        cell: "parent_c".into(),
        cut: Some(shape_cut("via1", cell_rect(1000, 2000, 1260, 2260))).into(),
        metal: "m1".into(),
        scope: "XC".into(),
        why: "tight pitch".into(),
        ..Default::default()
    });
    let res_stated =
        problems_with_inheritance(&parent_drc_block, &[], pkg, Some(&parent_so_stated), &inh)
            .unwrap();
    assert!(res_stated.problems.is_empty(), "{:?}", res_stated.problems);
    assert!(res_stated.inheritance.inherited_markers.is_empty());

    // 3. GENERATED landing with a recorded blocker in `SignoffReport` still
    // passes via `records.rs`.
    let parent_drc_gen = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![guideline_rule(
            "DMF.5_Via1_Metal1",
            "DMF.5",
            vec![violation_of(vec![place_val(
                "parent_c",
                "box: (1,2;1.26,2.26)",
                Some(drc_rect(1000, 2000, 1260, 2260)),
            )])],
        )],
        &[Source::GENERATED],
        vec![direct_placement("XC", "child_c", tf(1000, 2000, 0, false))],
    );
    let mut parent_so_gen_ok = parent_so.clone();
    parent_so_gen_ok.end_pads.push(EndPadFinding {
        cell: "parent_c".into(),
        cut: Some(shape_cut("via1", cell_rect(1000, 2000, 1260, 2260))).into(),
        metal: "m1".into(),
        along: "x".into(),
        status: EndPadStatus::END_PAD_BLOCKED.into(),
        why: "same-net notch spacing".into(),
        ..Default::default()
    });
    let res_gen =
        problems_with_inheritance(&parent_drc_gen, &[], pkg, Some(&parent_so_gen_ok), &inh)
            .unwrap();
    assert!(res_gen.problems.is_empty(), "{:?}", res_gen.problems);
    assert!(res_gen.inheritance.inherited_markers.is_empty());

    // 4. Full-evidence invariants (UNKNOWN, unexplained GENERATED,
    // unflagged_ends) continue to fail.
    for bad_source in [Source::UNKNOWN, Source::GENERATED] {
        let parent_bad = drc_report(
            "gf180mcuD",
            "parent_c",
            vec![guideline_rule(
                "DMF.5_Via1_Metal1",
                "DMF.5",
                vec![violation_of(vec![place_val(
                    "parent_c",
                    "box: (1,2;1.26,2.26)",
                    Some(drc_rect(1000, 2000, 1260, 2260)),
                )])],
            )],
            &[bad_source],
            vec![direct_placement("XC", "child_c", tf(1000, 2000, 0, false))],
        );
        let res = problems_with_inheritance(&parent_bad, &[], pkg, Some(&parent_so), &inh).unwrap();
        assert!(res.inheritance.inherited_markers.is_empty());
        assert_eq!(res.problems.len(), 1);
    }

    let mut parent_so_unflagged = parent_so.clone();
    parent_so_unflagged.end_pads.push(EndPadFinding {
        cell: "parent_c".into(),
        cut: Some(shape_cut("via1", cell_rect(5000, 5000, 5260, 5260))).into(),
        metal: "m1".into(),
        along: "x".into(),
        status: EndPadStatus::END_PAD_BLOCKED.into(),
        why: "drc".into(),
        ..Default::default()
    });
    let res = problems_with_inheritance(
        &parent_drc_block,
        &[("DMF.5", vec![("DMF.5_Via1_Metal1", 1)])],
        pkg,
        Some(&parent_so_unflagged),
        &inh,
    )
    .unwrap();
    assert_eq!(res.problems.len(), 1);
    assert!(res.problems[0].contains("left without a pad, where the deck finds none"));
}

#[test]
fn g13_inheritance_parent_drawn_stale_decline_unchecked_and_unverified_guard() {
    let child_line = g13_finding(
        "child_c",
        "n1",
        "m1",
        cell_rect(10, 20, 210, 520),
        RelaxedKind::RELAXED_WIDTH,
        "sub",
        RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
        "",
    );
    let parent_line = g13_finding(
        "parent_c",
        "n2",
        "m2",
        cell_rect(0, 0, 200, 400),
        RelaxedKind::RELAXED_SPACE,
        "",
        RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
        "",
    );

    let mut child_so = signoff_report("gf180mcuD", "child_c", vec![]);
    child_so.g13_lines.push(child_line.clone());

    let parent_drc = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![],
        &[],
        vec![
            direct_placement("X1", "child_c", tf(1000, 0, 0, false)),
            direct_placement("X2", "child_c", tf(2000, 0, 180, true)),
        ],
    );
    let mut parent_so = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("X1", "c", "//c"),
            tested_child("X2", "c", "//c"),
        ],
    );
    parent_so.g13_lines.push(child_line.clone());
    parent_so.g13_lines.push(parent_line);

    let inputs = EffectiveInputs::default();
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &inputs,
            drc: None,
            signoff: Some(&child_so),
        }],
    };

    // 1. Child unexplained line inherits across both placements (X1, X2);
    // parent-drawn line stays parent-owned and is pinned alone.
    let accepted = vec![("G13", vec![("G13_space_m2", 1)])];
    let out = problems_with_inheritance(
        &parent_drc,
        &accepted,
        Package::default(),
        Some(&parent_so),
        &inh,
    )
    .unwrap();
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    assert_eq!(out.inheritance.inherited_g13.len(), 1);
    assert_eq!(
        out.inheritance.inherited_g13[&0].instances,
        vec!["X1", "X2"]
    );
    assert_eq!(
        out.inheritance.inherited_g13_children,
        vec![InheritedChildSummary {
            target: "//c".into(),
            instances: vec!["X1".into(), "X2".into()],
            count: 1,
        }]
    );

    // 2. Stale parent G13 decline when ONLY child's G13 line is present names child.
    let mut parent_so_child_only = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("X1", "c", "//c"),
            tested_child("X2", "c", "//c"),
        ],
    );
    parent_so_child_only.g13_lines.push(child_line.clone());
    let stale = problems_with_inheritance(
        &parent_drc,
        &[("G13", vec![("G13_m1", 1)])],
        Package::default(),
        Some(&parent_so_child_only),
        &inh,
    )
    .unwrap();
    assert_eq!(
        stale.problems,
        vec![
            "G13: decline has no own findings, which is `//c`'s, as its own sign-off finds \
             it; remove it"
        ]
    );

    // 3. Unverified placement of `child_c` (X2 not in tested_children) fails closed!
    let mut parent_so_unverified = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("X1", "c", "//c")],
    );
    parent_so_unverified.g13_lines.push(child_line.clone());
    let (map, _) = inherit_g13(&parent_so_unverified, Some(&parent_drc), &inh);
    assert!(map.is_empty());

    // 4. Child with `unchecked = ["drc"]` fails closed!
    let unchecked_inputs = EffectiveInputs {
        unchecked: vec!["drc".into()],
        ..Default::default()
    };
    let inh_unchecked = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c",
            target: "//c",
            inputs: &unchecked_inputs,
            drc: None,
            signoff: Some(&child_so),
        }],
    };
    let (map, _) = inherit_g13(&parent_so_child_only, Some(&parent_drc), &inh_unchecked);
    assert!(map.is_empty());

    // 5. Missing parent `DrcReport` fails closed for G13.
    let (map, _) = inherit_g13(&parent_so_child_only, None, &inh);
    assert!(map.is_empty());

    // 6. Leaf placed BOTH directly as verified `X1` and inside unverified
    // parent-authored wrapper `UNIT/X2` -> stays parent-owned!
    let parent_drc_wrapped = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![],
        &[],
        vec![
            direct_placement_with_subtree("X1", "child_c", tf(0, 0, 0, false), &["child_c"]),
            direct_placement_with_subtree(
                "UNIT",
                "unit_c",
                tf(5000, 0, 0, false),
                &["child_c", "unit_c"],
            ),
        ],
    );
    let mut parent_so_wrapped = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![tested_child("X1", "c", "//c")],
    );
    parent_so_wrapped.g13_lines.push(child_line.clone());
    let (map, _) = inherit_g13(&parent_so_wrapped, Some(&parent_drc_wrapped), &inh);
    assert!(
        map.is_empty(),
        "G13 under unverified wrapper UNIT/X2 must stay parent-owned"
    );

    // 7. Leaf inside two middle branches (`M1` valid, `M2` invalid/unchecked)
    // -> stays parent-owned!
    let mut m1_so = signoff_report("gf180mcuD", "m1_c", vec![]);
    m1_so.g13_lines.push(child_line.clone());
    let mut m2_so = signoff_report("gf180mcuD", "m2_c", vec![]);
    m2_so.g13_lines.push(child_line.clone());
    let parent_drc_two_mid = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![],
        &[],
        vec![
            direct_placement_with_subtree("M1", "m1_c", tf(0, 0, 0, false), &["child_c", "m1_c"]),
            direct_placement_with_subtree(
                "M2",
                "m2_c",
                tf(5000, 0, 0, false),
                &["child_c", "m2_c"],
            ),
        ],
    );
    let mut parent_so_two_mid = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("M1", "m1", "//m1"),
            tested_child("M2", "m2", "//m2"),
        ],
    );
    parent_so_two_mid.g13_lines.push(child_line.clone());
    let inh_one_invalid = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![
            GuidelineChildBaseline {
                field: "m1",
                target: "//m1",
                inputs: &inputs,
                drc: None,
                signoff: Some(&m1_so),
            },
            GuidelineChildBaseline {
                field: "m2",
                target: "//m2",
                inputs: &unchecked_inputs,
                drc: None,
                signoff: Some(&m2_so),
            },
        ],
    };
    let (map, _) = inherit_g13(
        &parent_so_two_mid,
        Some(&parent_drc_two_mid),
        &inh_one_invalid,
    );
    assert!(
        map.is_empty(),
        "G13 shared across valid M1 and invalid M2 must stay parent-owned"
    );

    // 8. Leaf inside two verified middle branches of the SAME target (`//m1`)
    // inherits cleanly with `top_boxes = None` (since `dp.cell != line.cell`,
    // never emitting a bogus transform).
    let parent_drc_same_mid = drc_report(
        "gf180mcuD",
        "parent_c",
        vec![],
        &[],
        vec![
            direct_placement_with_subtree("M1A", "m1_c", tf(0, 0, 0, false), &["child_c", "m1_c"]),
            direct_placement_with_subtree(
                "M1B",
                "m1_c",
                tf(5000, 0, 90, false),
                &["child_c", "m1_c"],
            ),
        ],
    );
    let mut parent_so_same_mid = signoff_report(
        "gf180mcuD",
        "parent_c",
        vec![
            tested_child("M1A", "m1", "//m1"),
            tested_child("M1B", "m1", "//m1"),
        ],
    );
    parent_so_same_mid.g13_lines.push(child_line.clone());
    let inh_same_mid = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "m1",
            target: "//m1",
            inputs: &inputs,
            drc: None,
            signoff: Some(&m1_so),
        }],
    };
    let (map, summaries) = inherit_g13(
        &parent_so_same_mid,
        Some(&parent_drc_same_mid),
        &inh_same_mid,
    );
    assert_eq!(map.len(), 1);
    assert_eq!(map[&0].child, "//m1");
    assert_eq!(map[&0].instances, vec!["M1A", "M1B"]);
    assert_eq!(
        map[&0].top_boxes,
        vec![("M1A".to_string(), None), ("M1B".to_string(), None)]
    );
    assert_eq!(summaries.len(), 1);

    // 9. Leaf inside valid M1 (holds G13) and valid M2 (missing G13) fails closed.
    let m2_so_empty = signoff_report("gf180mcuD", "m2_c", vec![]);
    let inh_m2_missing = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![
            GuidelineChildBaseline {
                field: "m1",
                target: "//m1",
                inputs: &inputs,
                drc: None,
                signoff: Some(&m1_so),
            },
            GuidelineChildBaseline {
                field: "m2",
                target: "//m2",
                inputs: &inputs,
                drc: None,
                signoff: Some(&m2_so_empty),
            },
        ],
    };
    let (map, _) = inherit_g13(
        &parent_so_two_mid,
        Some(&parent_drc_two_mid),
        &inh_m2_missing,
    );
    assert!(
        map.is_empty(),
        "G13 missing in one containing branch must stay parent-owned"
    );

    // 10. Unspecified or unrecognized wire `RelaxedKind` is never inherited even
    // when child and parent carry identical findings.
    for bad_kind in [
        buffa::EnumValue::from(RelaxedKind::RELAXED_KIND_UNSPECIFIED),
        buffa::EnumValue::Unknown(99),
    ] {
        let mut bad_line = child_line.clone();
        bad_line.kind = bad_kind;
        let mut bad_child_so = signoff_report("gf180mcuD", "child_c", vec![]);
        bad_child_so.g13_lines.push(bad_line.clone());
        let mut bad_parent_so = signoff_report(
            "gf180mcuD",
            "parent_c",
            vec![tested_child("X1", "c", "//c")],
        );
        bad_parent_so.g13_lines.push(bad_line);
        let bad_parent_drc = drc_report(
            "gf180mcuD",
            "parent_c",
            vec![],
            &[],
            vec![direct_placement("X1", "child_c", tf(1000, 0, 0, false))],
        );
        let bad_inh = GuidelineInheritanceInputs {
            self_inputs: Some(&inputs),
            children: vec![GuidelineChildBaseline {
                field: "c",
                target: "//c",
                inputs: &inputs,
                drc: None,
                signoff: Some(&bad_child_so),
            }],
        };
        let (bad_map, bad_summaries) = inherit_g13(&bad_parent_so, Some(&bad_parent_drc), &bad_inh);
        assert!(
            bad_map.is_empty() && bad_summaries.is_empty(),
            "unspecified/unrecognized RelaxedKind {bad_kind:?} must never inherit"
        );
    }
}
