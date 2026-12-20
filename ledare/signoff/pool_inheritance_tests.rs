// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the shared pool-check and electromigration inheritance engine
//! (`pool_inheritance.rs`), covering all 8 participating pool checks and every
//! Step 4 fixture scenario in `docs/proposals/done/inherited_shortfalls.md`.

use buffa::MessageField;
use cell_rust_proto::ledare::Rect;
use electromigration_report_rust_proto::ledare::{
    CrossSectionSpan, ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{
    EffectiveEstimateOverride, EffectiveInputs, EffectiveTransientFigure, ExtractedEstimateFigure,
};
use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellFinding, WellPart};
use hot_carriers_report_rust_proto::ledare::{
    HotCarrierDevice, HotCarrierFinding, HotCarrierPoint, HotCarriersReport,
};
use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
use report_rust_proto::ledare::TestedChild;
use resistor_currents_report_rust_proto::ledare::{ResistorCurrentFinding, ResistorCurrentsReport};
use voltages_report_rust_proto::ledare::{
    LocalVoltageCause, OwnTransientFigure, TimePast, VoltageCause, VoltageFinding, VoltagesReport,
};

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn axis_span(axis: &str, floor: i64, low: i64, high: i64) -> CrossSectionSpan {
    CrossSectionSpan {
        axis: axis.into(),
        at_nm: floor as f64,
        at_floor_nm: floor,
        at_rem: 0,
        at_den: 1,
        low_nm: low,
        high_nm: high,
        ..Default::default()
    }
}

fn tested(instance: &str, field: &str, target: &str) -> TestedChild {
    TestedChild {
        instance: instance.into(),
        field: field.into(),
        target: target.into(),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn em_wire(
    value_ma: f64,
    limit_ma: f64,
    cuts: i32,
    instance: &str,
    field: &str,
    child: &str,
    instance_net: &str,
    shapes: Vec<Rect>,
    span: Option<CrossSectionSpan>,
) -> WireCurrent {
    WireCurrent {
        value_ma,
        limit_ma,
        ratio: value_ma / limit_ma,
        figure: "average".into(),
        width_um: if cuts == 0 { 0.5 } else { 0.0 },
        cuts,
        below: if cuts != 0 {
            "m1".into()
        } else {
            String::new()
        },
        state: "nom".into(),
        condition: "tt, 125 °C, vdd 3.3 V".into(),
        resistances: "typical".into(),
        exit: "to pin".into(),
        instance: instance.into(),
        field: field.into(),
        child: child.into(),
        instance_net: instance_net.into(),
        local_shapes: shapes,
        local_span: span.into(),
        ..Default::default()
    }
}

fn em_report(pdk: &str, nets: Vec<NetCurrent>) -> ElectromigrationReport {
    ElectromigrationReport {
        cell: "cell".into(),
        pdk: pdk.into(),
        states: vec!["nom".into()],
        nets,
        ..Default::default()
    }
}

// =========================================================================
// 1. Electromigration: driven harder, overrun moved to another cut, mixed
//    layer, variant-of-same-geometry, opt-out, 3-level frame fail-closed.
// =========================================================================

#[test]
fn electromigration_inherits_same_wire_and_rejects_harder_or_moved_cut() {
    let shape_a = rect(0, 0, 1000, 500);
    let cut_a = rect(100, 100, 300, 300);
    let cut_b = rect(500, 100, 700, 300);
    let span_a = axis_span("x", 500, 0, 500);

    let child_wire = em_wire(
        2.0,
        1.0,
        0,
        "",
        "",
        "",
        "",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let child_cut = em_wire(1.5, 1.0, 1, "", "", "", "", vec![cut_a.clone()], None);
    let child_rep = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(child_wire.clone()),
                    over: vec![child_wire],
                    ..Default::default()
                },
                LayerCurrent {
                    layer: "via1".into(),
                    worst: MessageField::some(child_cut.clone()),
                    over: vec![child_cut],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    );

    // 1a. Same wire at <= current -> inherited; stale parent listing names child.
    let p_wire_ok = em_wire(
        1.8,
        1.0,
        0,
        "X1",
        "stage",
        "//b:child",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    // 1b. Driven harder (2.1 > 2.0) -> parent-owned + WorseThanChild.
    let p_wire_worse = em_wire(
        2.1,
        1.0,
        0,
        "X1",
        "stage",
        "//b:child",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    // 1c. Overrun moved to cut_b (different rect on same net & layer) -> parent-owned, NO WorseThanChild.
    let p_cut_moved = em_wire(
        1.4,
        1.0,
        1,
        "X1",
        "stage",
        "//b:child",
        "vdd",
        vec![cut_b.clone()],
        None,
    );

    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "stage", "//b:child")];
    let inputs = PoolInheritanceInputs {
        tested_children: &tc,
        self_inputs: Some(&eff),
        children: vec![PoolChildBaseline {
            field: "stage",
            target: "//b:child",
            inputs: &eff,
            report: &child_rep,
        }],
    };

    // Pass case (1a): wholly inherited.
    let parent_ok = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "top_vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(p_wire_ok.clone()),
                over: vec![p_wire_ok.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let out_ok = inherit_electromigration(&parent_ok, &inputs);
    assert!(out_ok.residual.nets[0].layers[0].over.is_empty());
    assert_eq!(out_ok.inherited.len(), 1);
    assert_eq!(
        out_ok.inherited_children,
        vec![InheritedChildSummary {
            target: "//b:child".into(),
            instances: vec!["X1".into()],
            count: 1,
        }]
    );
    assert_eq!(
        out_ok.inherited_items.get("top_vdd: m1"),
        Some(&vec!["//b:child".to_owned()])
    );
    // Stale parent listing fails naming `//b:child`.
    let mut res = out_ok.residual.clone();
    let stale_known = vec![(
        ("top_vdd".into(), "m1".into()),
        electromigration_reading::Known {
            at_most: 2.0,
            why: "restated".into(),
        },
    )];
    let probs = electromigration_reading::known_problems_with_notes(
        &mut res,
        &stale_known,
        &out_ok.notes(),
        &mut Vec::new(),
    );
    assert_eq!(probs.len(), 1);
    assert!(
        probs[0].contains("which is `//b:child`'s, as its own sign-off finds it; remove it"),
        "{probs:?}"
    );

    // Driven harder (1b) + moved cut (1c).
    let parent_fail = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "top_vdd".into(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(p_wire_worse.clone()),
                    over: vec![p_wire_worse],
                    ..Default::default()
                },
                LayerCurrent {
                    layer: "via1".into(),
                    worst: MessageField::some(p_cut_moved.clone()),
                    over: vec![p_cut_moved],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    );
    let out_fail = inherit_electromigration(&parent_fail, &inputs);
    assert!(out_fail.inherited.is_empty());
    assert_eq!(out_fail.residual.nets[0].layers[0].over.len(), 1);
    assert_eq!(out_fail.residual.nets[0].layers[1].over.len(), 1);
    let worse_m1 = out_fail
        .worse_than_child
        .get("top_vdd: m1")
        .expect("m1 worse");
    assert!(
        worse_m1
            .words()
            .contains("worse than `//b:child`'s own sign-off"),
        "{}",
        worse_m1.words()
    );
    assert!(
        !out_fail.worse_than_child.contains_key("top_vdd: via1"),
        "moved cut must not claim worse-than-child on a different cut"
    );
}

#[test]
fn electromigration_mixed_layer_pins_residual_worst_only_and_variant_distinguished() {
    let shape_a = rect(0, 0, 1000, 500);
    let span_a = axis_span("x", 500, 0, 500);
    let shape_own = rect(2000, 0, 3000, 500);
    let span_own = axis_span("x", 2500, 0, 500);

    // One geometry placed as `:base` (2.0 mA) and as variant `:strong` (1.2 mA).
    let base_w = em_wire(
        2.0,
        1.0,
        0,
        "",
        "",
        "",
        "",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let strong_w = em_wire(
        1.2,
        1.0,
        0,
        "",
        "",
        "",
        "",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let base_rep = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(base_w.clone()),
                over: vec![base_w],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let strong_rep = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(strong_w.clone()),
                over: vec![strong_w],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );

    // X1 (:base) at 1.9 mA <= 2.0 (inherited); X2 (:strong) at 1.5 mA > 1.2 (stays parent's!).
    // Plus own top-cell wire at 1.4 mA.
    let p_x1 = em_wire(
        1.9,
        1.0,
        0,
        "X1",
        "first",
        "//b:base",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let p_x2 = em_wire(
        1.5,
        1.0,
        0,
        "X2",
        "second",
        "//b:strong",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let p_own = em_wire(1.4, 1.0, 0, "", "", "", "", vec![shape_own], Some(span_own));
    let parent = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(p_x1.clone()),
                over: vec![p_x1, p_x2.clone(), p_own],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let eff = EffectiveInputs::default();
    let tc = [
        tested("X1", "first", "//b:base"),
        tested("X2", "second", "//b:strong"),
    ];
    let inputs = PoolInheritanceInputs {
        tested_children: &tc,
        self_inputs: Some(&eff),
        children: vec![
            PoolChildBaseline {
                field: "first",
                target: "//b:base",
                inputs: &eff,
                report: &base_rep,
            },
            PoolChildBaseline {
                field: "second",
                target: "//b:strong",
                inputs: &eff,
                report: &strong_rep,
            },
        ],
    };
    let out = inherit_electromigration(&parent, &inputs);
    assert_eq!(out.inherited.len(), 1);
    assert_eq!(out.inherited[0].instance, "X1");
    assert_eq!(out.residual.nets[0].layers[0].over.len(), 2);
    // Residual worst is updated from 1.9 (inherited X1) to 1.5 (X2, worse than :strong's 1.2).
    assert_eq!(out.residual.nets[0].layers[0].worst.value_ma, 1.5);
    let worse = out
        .worse_than_child
        .get("vdd: m1")
        .expect("X2 worse than :strong");
    assert_eq!(worse.child, "//b:strong");
}

#[test]
fn electromigration_fails_closed_on_child_opt_out_and_grandchild_frame() {
    let shape_a = rect(0, 0, 1000, 500);
    let span_a = axis_span("x", 500, 0, 500);
    // Child whose wire is inside a grandchild (`instance: "G1"`): its
    // `local_shapes` is in `G1`'s frame, not `child`'s top frame -> must NOT match!
    let grandchild_w = em_wire(
        2.0,
        1.0,
        0,
        "G1",
        "leaf",
        "//b:leaf",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let mid_rep = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(grandchild_w.clone()),
                over: vec![grandchild_w],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let p_w = em_wire(
        1.5,
        1.0,
        0,
        "X1",
        "mid",
        "//b:mid",
        "vdd",
        vec![shape_a.clone()],
        Some(span_a.clone()),
    );
    let parent = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(p_w.clone()),
                over: vec![p_w],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "mid", "//b:mid")];
    let out = inherit_electromigration(
        &parent,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_rep,
            }],
        },
    );
    assert!(
        out.inherited.is_empty(),
        "geometric child wire with non-empty instance must fail closed"
    );

    // Child that opted out of the pool gives no baseline.
    let child_own_w = em_wire(2.0, 1.0, 0, "", "", "", "", vec![shape_a], Some(span_a));
    let child_rep = em_report(
        "gf180mcuD",
        vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: MessageField::some(child_own_w.clone()),
                over: vec![child_own_w],
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let child_opt_out = EffectiveInputs {
        unchecked: vec!["electromigration".into()],
        ..Default::default()
    };
    let out_opt = inherit_electromigration(
        &parent,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &child_opt_out,
                report: &child_rep,
            }],
        },
    );
    assert!(out_opt.inherited.is_empty());
}

// =========================================================================
// 2. Voltages: transient_figure mismatch, lower peak / longer duty,
//    declined estimate, named override pass vs fail, unstated forward bias,
//    supplies never inherited, 3-level chaining.
// =========================================================================

fn v_finding(
    item: &str,
    device: &str,
    quantity: &str,
    volts: f64,
    limit_v: f64,
    past: Option<(f64, f64)>,
    causes: Vec<VoltageCause>,
) -> VoltageFinding {
    VoltageFinding {
        item: item.into(),
        device: device.into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: quantity.into(),
        volts,
        beyond_v: volts - 0.002,
        limit_v,
        ratio: volts / limit_v,
        over: volts > limit_v,
        state: "cycling".into(),
        condition: "ss, 125 °C, vdd 1.95 V".into(),
        past: past
            .map(|(fraction, seconds)| TimePast {
                fraction,
                seconds,
                state: "cycling".into(),
                condition: "ss, 125 °C, vdd 1.95 V".into(),
                ..Default::default()
            })
            .into(),
        causes,
        ..Default::default()
    }
}

fn child_cause(node: &str, volts: f64) -> VoltageCause {
    VoltageCause {
        node: node.into(),
        beyond_v: volts - 1.95,
        volts,
        ..Default::default()
    }
}

fn parent_cause(node: &str, local_node: &str, on_port: bool, volts: f64) -> VoltageCause {
    VoltageCause {
        node: node.into(),
        beyond_v: volts - 1.95,
        volts,
        local_causes: vec![LocalVoltageCause {
            node: local_node.into(),
            on_port,
            beyond_v: volts - 1.95,
            volts,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn voltage_comparisons_remain_exact_and_name_the_deciding_component() {
    let child = v_finding(
        "MN: V_GS",
        "MN",
        "V_GS",
        3.874168,
        3.63,
        Some((0.012629, 3.89e-9)),
        vec![],
    );
    let value = ChildVoltageValue::from_finding(&child).unwrap();
    let mut parent = child.clone();
    parent.volts = 3.874170;
    parent.past.get_or_insert_default().seconds = 12.6e-9;
    assert_eq!(
        value.worse(&parent).unwrap(),
        "peak 3.87417 V in the parent and 3.874168 V in the child"
    );
    parent.volts = child.volts;
    assert!(value.worse(&parent).is_none());
    parent.beyond_v = child.beyond_v.next_up();
    assert!(
        value
            .worse(&parent)
            .unwrap()
            .contains("voltage after tolerance")
    );
    parent.beyond_v = child.beyond_v;
    parent.past.get_or_insert_default().fraction = child.past.fraction.next_up();
    assert!(value.worse(&parent).unwrap().contains("duty"));
    parent.past.get_or_insert_default().fraction = child.past.fraction;
    parent.past.get_or_insert_default().seconds = f64::NAN;
    assert!(value.worse(&parent).is_some());
    assert!(ChildVoltageValue::from_finding(&parent).is_none());
    parent.past = MessageField::default();
    assert!(value.worse(&parent).is_some());
}

#[test]
fn voltages_peak_and_duty_transient_figure_and_unstated_forward_bias() {
    let cf = v_finding(
        "MN: V_GS",
        "MN",
        "V_GS",
        2.10,
        1.95,
        Some((0.02, 40e-12)),
        vec![child_cause("y", 2.10)],
    );
    let child_rep = VoltagesReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        device_count: 1,
        transients: vec![cf.clone()],
        ..Default::default()
    };

    // 2a. Parent lower peak AND shorter duty -> inherited, stale node-cause entry names child!
    let mut pf_ok = v_finding(
        "X1/MN: V_GS",
        "X1/MN",
        "V_GS",
        2.05,
        1.95,
        Some((0.015, 30e-12)),
        vec![parent_cause("mid", "y", true, 2.05)],
    );
    pf_ok.instance = "X1".into();
    pf_ok.field = "first".into();
    pf_ok.child = "//b:child".into();
    pf_ok.local_device = "MN".into();
    pf_ok.local_item = "MN: V_GS".into();

    let parent_ok = VoltagesReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        device_count: 1,
        transients: vec![pf_ok.clone()],
        ..Default::default()
    };
    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "first", "//b:child")];
    let out_ok = inherit_voltages(
        &parent_ok,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out_ok.inherited.len(), 1);
    assert!(out_ok.residual.transients.is_empty());
    assert_eq!(
        out_ok.inherited_items.get("mid: overshoot"),
        Some(&vec!["//b:child".to_owned()])
    );
    let mut res = out_ok.residual.clone();
    let stale_node = vec![(
        "mid: overshoot".to_owned(),
        pool_reading::Listed {
            why: "restated".into(),
            at_most: Some(1.1),
        },
    )];
    let probs = voltages_reading::known_issues_with_notes(
        &mut res,
        &stale_node,
        &out_ok.notes(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(probs.len(), 1);
    assert!(
        probs[0]
            .1
            .contains("which is `//b:child`'s, as its own sign-off finds it; remove it"),
        "{probs:?}"
    );

    // 2b. Lower peak (2.05 < 2.10) BUT longer duty (0.03 > 0.02) -> parent-owned + quotes duty!
    let mut pf_longer = pf_ok.clone();
    pf_longer.past.get_or_insert_default().fraction = 0.03;
    pf_longer.past.get_or_insert_default().seconds = 60e-12;
    let parent_longer = VoltagesReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        device_count: 1,
        transients: vec![pf_longer],
        ..Default::default()
    };
    let out_longer = inherit_voltages(
        &parent_longer,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert!(out_longer.inherited.is_empty());
    assert_eq!(out_longer.residual.transients.len(), 1);
    let worse = out_longer
        .worse_than_child
        .get("X1/MN: V_GS")
        .expect("longer duty worse");
    assert!(
        worse
            .words()
            .contains("duty 0.03 in the parent and 0.02 in the child"),
        "{}",
        worse.words()
    );

    // 2c. Child has a transient_figure that passes its finding, parent does not -> NO baseline!
    let child_tf_inputs = EffectiveInputs {
        transient_figures: vec![EffectiveTransientFigure {
            device_class: "core".into(),
            peak: 1.15,
            duty: 0.05,
            ..Default::default()
        }],
        ..Default::default()
    };
    let out_tf_mismatch = inherit_voltages(
        &parent_ok,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &child_tf_inputs,
                report: &child_rep,
            }],
        },
    );
    assert!(out_tf_mismatch.inherited.is_empty());

    // 2d. Both share the SAME transient_figure that STILL FAILS -> inherited!
    let tight_tf = EffectiveInputs {
        transient_figures: vec![EffectiveTransientFigure {
            device_class: "core".into(),
            peak: 1.02,
            duty: 0.01,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut parent_tight = parent_ok.clone();
    parent_tight.transients[0].transient_figure = MessageField::some(OwnTransientFigure {
        peak: 1.02,
        duty: 0.01,
        why: "tight".into(),
        met: false,
        ..Default::default()
    });
    // Equal duty over a period three times as long.
    let past = parent_tight.transients[0].past.get_or_insert_default();
    past.fraction = 0.02;
    past.seconds = 120e-12;
    let out_tf_same = inherit_voltages(
        &parent_tight,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&tight_tf),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &tight_tf,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out_tf_same.inherited.len(), 1);

    // 2e. Unstated forward-biased junction on a latchup-marked PDK -> NEVER inherited!
    let mut cf_fwd = v_finding(
        "MP: forward V_DB",
        "MP",
        "forward V_DB",
        0.5,
        0.3,
        None,
        vec![child_cause("y", 3.8)],
    );
    cf_fwd.kind = "pmos".into();
    let child_lu = VoltagesReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        latchup_marked: true,
        device_count: 1,
        terminals: vec![cf_fwd],
        ..Default::default()
    };
    let mut pf_fwd = v_finding(
        "X1/MP: forward V_DB",
        "X1/MP",
        "forward V_DB",
        0.45,
        0.3,
        None,
        vec![parent_cause("mid", "y", true, 3.75)],
    );
    pf_fwd.kind = "pmos".into();
    pf_fwd.instance = "X1".into();
    pf_fwd.field = "first".into();
    pf_fwd.child = "//b:child".into();
    pf_fwd.local_device = "MP".into();
    pf_fwd.local_item = "MP: forward V_DB".into();
    let parent_lu = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        latchup_marked: true,
        device_count: 1,
        terminals: vec![pf_fwd],
        ..Default::default()
    };
    let out_lu = inherit_voltages(
        &parent_lu,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &eff,
                report: &child_lu,
            }],
        },
    );
    assert!(
        out_lu.inherited.is_empty(),
        "unstated forward bias on latchup-marked PDK must never be inherited"
    );
}

#[test]
fn voltages_estimate_decline_and_named_override_pass_vs_fail() {
    let mut cf = v_finding("MN: V_GB", "MN", "V_GB", 2.1, 1.95, None, vec![]);
    cf.estimate = "estimated_gate_body_voltage".into();
    let child_rep = VoltagesReport {
        cell: "child".into(),
        pdk: "sky130A".into(),
        device_count: 1,
        terminals: vec![cf],
        estimated: vec![EstimatedFigure {
            estimate: "estimated_gate_body_voltage".into(),
            figure: "core: nmos".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut pf = v_finding("X1/MN: V_GB", "X1/MN", "V_GB", 2.08, 1.95, None, vec![]);
    pf.estimate = "estimated_gate_body_voltage".into();
    pf.instance = "X1".into();
    pf.field = "first".into();
    pf.child = "//b:child".into();
    pf.local_device = "MN".into();
    pf.local_item = "MN: V_GB".into();
    let parent_rep = VoltagesReport {
        cell: "parent".into(),
        pdk: "sky130A".into(),
        device_count: 1,
        terminals: vec![pf.clone()],
        estimated: child_rep.estimated.clone(),
        ..Default::default()
    };
    let tc = [tested("X1", "first", "//b:child")];
    let eff = EffectiveInputs::default();

    // Child declines estimate -> no baseline.
    let child_decl = EffectiveInputs {
        declined: vec!["estimated_gate_body_voltage".into()],
        ..Default::default()
    };
    let out_decl = inherit_voltages(
        &parent_rep,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &child_decl,
                report: &child_rep,
            }],
        },
    );
    assert!(out_decl.inherited.is_empty());

    // Child gives named override 2.2 V making raw finding PASS -> no baseline.
    let child_pass_ovr = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_gate_body_voltage".into(),
            figures: vec![ExtractedEstimateFigure {
                name: "core: nmos".into(),
                value: 2.2,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let out_pass_ovr = inherit_voltages(
        &parent_rep,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &child_pass_ovr,
                report: &child_rep,
            }],
        },
    );
    assert!(out_pass_ovr.inherited.is_empty());

    // Parent AND child share named override 2.0 V where BOTH STILL FAIL (2.08 <= 2.10) -> match!
    let shared_fail_ovr = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_gate_body_voltage".into(),
            figures: vec![ExtractedEstimateFigure {
                name: "core: nmos".into(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut parent_ovr = parent_rep.clone();
    parent_ovr.terminals[0].limit_v = 2.0;
    parent_ovr.terminals[0].ratio = 2.08 / 2.0;
    parent_ovr.terminals[0].own_figure = true;
    parent_ovr.terminals[0].over = true;
    let out_same_ovr = inherit_voltages(
        &parent_ovr,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&shared_fail_ovr),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//b:child",
                inputs: &shared_fail_ovr,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out_same_ovr.inherited.len(), 1);
    assert!(out_same_ovr.residual.terminals.is_empty());
}

// =========================================================================
// 3. Hot carriers: buffer-style comparison & aging_critical_from_child.
// =========================================================================

fn hc_finding(item: &str, value: f64, limit: f64) -> HotCarrierFinding {
    HotCarrierFinding {
        item: item.into(),
        value,
        beyond_v: value - 0.002,
        limit,
        ratio: value / limit,
        over: value > limit,
        current_ua: 50.0,
        state: "cycling".into(),
        condition: "ss, 125 °C".into(),
        estimates: vec!["estimated_hot_carriers".into()],
        ..Default::default()
    }
}

#[test]
fn hot_carriers_inherits_within_child_rejects_worse_and_checks_aging_critical_from_child() {
    let child_rep = HotCarriersReport {
        cell: "inv".into(),
        pdk: "sky130A".into(),
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 2,
        devices: vec![
            HotCarrierDevice {
                device: "MN".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                width_um: 1.0,
                length_um: 0.15,
                floor_ua: 0.6667,
                drain: MessageField::some(hc_finding("MN: V_DS", 2.051, 0.975)),
                aging_critical: MessageField::some(hc_finding("MN: aging-critical", 2.051, 0.975)),
                forward: vec![HotCarrierPoint {
                    current_ua: 50.0,
                    volts: 2.051,
                    beyond_v: 2.049,
                    ..Default::default()
                }],
                ..Default::default()
            },
            HotCarrierDevice {
                device: "MP".into(),
                device_class: "core".into(),
                kind: "pmos".into(),
                width_um: 2.0,
                length_um: 0.15,
                floor_ua: 1.3333,
                drain: MessageField::some(hc_finding("MP: V_DS", 2.0185, 0.975)),
                ..Default::default()
            },
        ],
        estimated: vec![EstimatedFigure {
            estimate: "estimated_hot_carriers".into(),
            held: 2,
            ..Default::default()
        }],
        ..Default::default()
    };

    let parent_rep = HotCarriersReport {
        cell: "buf".into(),
        pdk: "sky130A".into(),
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 2,
        devices: vec![
            HotCarrierDevice {
                device: "X1/MN".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                width_um: 1.0,
                length_um: 0.15,
                floor_ua: 0.6667,
                // Strictly worse than child (2.0593 > 2.051) -> parent-owned!
                drain: MessageField::some(hc_finding("X1/MN: V_DS", 2.0593, 0.975)),
                // Parent-stated aging_critical (`aging_critical_from_child: false`) -> parent-owned!
                aging_critical: MessageField::some(hc_finding(
                    "X1/MN: aging-critical",
                    2.04,
                    0.975,
                )),
                instance: "X1".into(),
                field: "first".into(),
                child: "//blocks/inverter:inverter".into(),
                local_device: "MN".into(),
                aging_critical_from_child: false,
                ..Default::default()
            },
            HotCarrierDevice {
                device: "X1/MP".into(),
                device_class: "core".into(),
                kind: "pmos".into(),
                width_um: 2.0,
                length_um: 0.15,
                floor_ua: 1.3333,
                // No worse than child (2.0175 <= 2.0185) -> inherited!
                drain: MessageField::some(hc_finding("X1/MP: V_DS", 2.0175, 0.975)),
                instance: "X1".into(),
                field: "first".into(),
                child: "//blocks/inverter:inverter".into(),
                local_device: "MP".into(),
                ..Default::default()
            },
        ],
        estimated: child_rep.estimated.clone(),
        ..Default::default()
    };

    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "first", "//blocks/inverter:inverter")];
    let out = inherit_hot_carriers(
        &parent_rep,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//blocks/inverter:inverter",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out.inherited.len(), 1);
    assert_eq!(out.inherited[0].device, 1);
    assert!(out.residual.devices[0].drain.over);
    assert!(out.residual.devices[0].aging_critical.over);
    assert!(!out.residual.devices[1].drain.over);
    assert!(out.worse_than_child.contains_key("X1/MN: V_DS"));

    // Flip `aging_critical_from_child` to true -> now aging_critical (2.04 <= 2.051) inherits!
    let mut parent_from_child = parent_rep.clone();
    parent_from_child.devices[0].aging_critical_from_child = true;
    let out2 = inherit_hot_carriers(
        &parent_from_child,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "first",
                target: "//blocks/inverter:inverter",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out2.inherited.len(), 2);
    assert!(!out2.residual.devices[0].aging_critical.over);
}

// =========================================================================
// 4 & 5. Resistor currents & preferred_resistor_currents (including 3-level).
// =========================================================================

#[test]
fn resistor_currents_inherits_and_chains_three_levels() {
    let mid_rep = ResistorCurrentsReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        resistor_count: 1,
        resistors: vec![ResistorCurrentFinding {
            item: "XLEAF/R1".into(),
            device_class: "poly".into(),
            ma_per_um: 0.5,
            beyond_ma_per_um: 0.499,
            limit_ma_per_um: 0.25,
            ratio: 2.0,
            width_um: 1.0,
            over: true,
            instance: "XLEAF".into(),
            field: "leaf".into(),
            child: "//b:leaf".into(),
            local_item: "R1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_rep = ResistorCurrentsReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        resistor_count: 1,
        resistors: vec![ResistorCurrentFinding {
            item: "XMID/XLEAF/R1".into(),
            device_class: "poly".into(),
            ma_per_um: 0.48,
            beyond_ma_per_um: 0.479,
            limit_ma_per_um: 0.25,
            ratio: 1.92,
            width_um: 1.0,
            over: true,
            instance: "XMID".into(),
            field: "mid".into(),
            child: "//b:mid".into(),
            local_item: "XLEAF/R1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let eff = EffectiveInputs::default();
    let tc = [tested("XMID", "mid", "//b:mid")];
    let out = inherit_resistor_currents(
        &top_rep,
        resistor_currents_reading::PREFERRED,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_rep,
            }],
        },
    );
    assert_eq!(out.inherited.len(), 1);
    assert!(!out.residual.resistors[0].over);
    assert_eq!(out.inherited_children[0].target, "//b:mid");
}

// =========================================================================
// 6 & 7. Poly currents & narrow_poly: per-run splitting & narrowest/drop Rule 5.
// =========================================================================

#[test]
fn poly_currents_and_narrow_poly_split_per_run() {
    let run_shape = vec![rect(0, 0, 500, 100)];
    let own_shape = vec![rect(1000, 0, 1500, 100)];

    let child_run = PolyRun {
        ma_per_um: 0.2,
        narrowest_um: 0.15,
        drop_mv: 5.0,
        ratio: 2.0,
        critical: true,
        over: true,
        local_shapes: run_shape.clone(),
        ..Default::default()
    };
    let child_rep = PolyCurrentsReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 1,
        least_um: 0.15,
        drop_limit_mv: 1.0,
        nets: vec![PolyNet {
            item: "g".into(),
            limit: 0.1,
            ratio: 2.0,
            over: true,
            runs: vec![child_run],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent net mixes one inherited child run (ratio 1.8 <= 2.0) and one own run (ratio 1.5).
    let p_child_run = PolyRun {
        ma_per_um: 0.18,
        narrowest_um: 0.15,
        drop_mv: 4.5,
        ratio: 1.8,
        critical: true,
        over: true,
        instance: "X1".into(),
        field: "stage".into(),
        child: "//b:child".into(),
        instance_net: "g".into(),
        local_shapes: run_shape.clone(),
        ..Default::default()
    };
    let p_own_run = PolyRun {
        ma_per_um: 0.15,
        narrowest_um: 0.2,
        drop_mv: 2.0,
        ratio: 1.5,
        critical: true,
        over: true,
        local_shapes: own_shape,
        ..Default::default()
    };
    let parent_rep = PolyCurrentsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 2,
        least_um: 0.15,
        drop_limit_mv: 1.0,
        nets: vec![PolyNet {
            item: "top_g".into(),
            limit: 0.1,
            ratio: 1.8,
            over: true,
            runs: vec![p_child_run.clone(), p_own_run],
            ..Default::default()
        }],
        ..Default::default()
    };
    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "stage", "//b:child")];
    let out = inherit_poly_currents(
        &parent_rep,
        poly_currents_reading::CHECK,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert_eq!(out.inherited.len(), 1);
    assert_eq!(out.residual.nets[0].runs.len(), 1);
    assert!(out.residual.nets[0].over);
    // Residual ratio drops from 1.8 to own run's 1.5!
    assert_eq!(out.residual.nets[0].ratio, 1.5);

    // Narrow poly: higher drop_mv (6.0 > 5.0) at equal narrowest_um fails Rule 5!
    let mut parent_narrow = parent_rep.clone();
    parent_narrow.nets[0].runs.truncate(1);
    parent_narrow.nets[0].runs[0].drop_mv = 6.0;
    let out_narrow = inherit_poly_currents(
        &parent_narrow,
        poly_currents_reading::NARROW,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff,
                report: &child_rep,
            }],
        },
    );
    assert!(out_narrow.inherited.is_empty());
    assert!(out_narrow.worse_than_child.contains_key("top_g"));
}

// =========================================================================
// 8. High-voltage wells: per-unmarked-WellPart splitting & voltage Rule 5.
// =========================================================================

#[test]
fn high_voltage_wells_splits_per_unmarked_well_part() {
    let rule = HighVoltageWellRule {
        well: "nwell".into(),
        marker: "dualgate".into(),
        ..Default::default()
    };
    let child_rect = rect(0, 0, 2000, 2000);
    let own_rect = rect(5000, 0, 7000, 2000);

    let child_rep = HighVoltageWellsReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule.clone()),
        well_count: 1,
        wells: vec![WellFinding {
            item: "vdd".into(),
            wells: 1,
            marked: 0,
            volts: 5.0,
            beyond_v: 4.999,
            above_v: 3.63,
            high: true,
            falls_short: true,
            parts: vec![WellPart {
                marked: false,
                rects: vec![child_rect.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let parent_mixed = HighVoltageWellsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule),
        well_count: 2,
        wells: vec![WellFinding {
            item: "vdd_hv".into(),
            wells: 2,
            marked: 0,
            volts: 4.9,
            beyond_v: 4.899,
            above_v: 3.63,
            high: true,
            falls_short: true,
            parts: vec![
                WellPart {
                    instance: "X1".into(),
                    field: "stage".into(),
                    child: "//b:child".into(),
                    local_net: "vdd".into(),
                    marked: false,
                    rects: vec![child_rect],
                    ..Default::default()
                },
                WellPart {
                    marked: false,
                    rects: vec![own_rect],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let eff = EffectiveInputs::default();
    let tc = [tested("X1", "stage", "//b:child")];
    let inputs = PoolInheritanceInputs {
        tested_children: &tc,
        self_inputs: Some(&eff),
        children: vec![PoolChildBaseline {
            field: "stage",
            target: "//b:child",
            inputs: &eff,
            report: &child_rep,
        }],
    };
    let out_mixed = inherit_high_voltage_wells(&parent_mixed, &inputs);
    assert_eq!(out_mixed.inherited.len(), 1);
    assert!(out_mixed.residual.wells[0].falls_short);
    assert_eq!(out_mixed.residual.wells[0].parts.len(), 1);
    assert_eq!(out_mixed.residual.wells[0].x_um, 5.0);

    // Remove parent's own unmarked well -> wholly inherited, residual.falls_short == false.
    let mut parent_only_child = parent_mixed.clone();
    parent_only_child.wells[0].parts.truncate(1);
    let out_wholly = inherit_high_voltage_wells(&parent_only_child, &inputs);
    assert_eq!(out_wholly.inherited.len(), 1);
    assert!(!out_wholly.residual.wells[0].falls_short);

    // Higher voltage in parent (5.1 > 5.0) -> parent-owned + WorseThanChild.
    let mut parent_higher = parent_only_child;
    parent_higher.wells[0].volts = 5.1;
    parent_higher.wells[0].beyond_v = 5.099;
    let out_higher = inherit_high_voltage_wells(&parent_higher, &inputs);
    assert!(out_higher.inherited.is_empty());
    assert!(out_higher.residual.wells[0].falls_short);
    assert!(out_higher.worse_than_child.contains_key("vdd_hv"));
}

// =========================================================================
// 9. Round-1 review regressions: transient own_figure fail-closed, D4
//    span/rect round-trip + 3-level geometric chaining, and parent-frame
//    high-voltage well origins.
// =========================================================================

#[test]
fn voltage_transient_shared_override_and_missing_past_fail_closed() {
    let eff_override = EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "estimated_gate_body_voltage".into(),
            figures: vec![ExtractedEstimateFigure {
                name: String::new(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let tc = [tested("X1", "stage", "//b:child")];

    // 1. Shared tighter override on a Transients finding where parent has
    //    `past == None` (didn't exceed the raw limit) and child has `past == Some`:
    //    MUST fail closed (not inherited) because parent's duty past the tighter
    //    overridden figure was never measured!
    let make_tr = |item: &str,
                   inst: &str,
                   local_item: &str,
                   volts: f64,
                   own_figure: bool,
                   past: Option<(f64, f64)>| VoltageFinding {
        item: item.into(),
        device: if inst.is_empty() {
            "MN".into()
        } else {
            format!("{inst}/MN")
        },
        kind: "nmos".into(),
        device_class: "core".into(),
        quantity: "V_GB".into(),
        volts,
        limit_v: 2.0,
        ratio: volts / 2.0,
        beyond_v: volts - 0.001,
        over: true,
        estimate: if own_figure {
            "estimated_gate_body_voltage".into()
        } else {
            String::new()
        },
        own_figure,
        past: past
            .map(|(fraction, seconds)| TimePast {
                fraction,
                seconds,
                ..Default::default()
            })
            .into(),
        instance: inst.into(),
        field: if inst.is_empty() {
            String::new()
        } else {
            "stage".into()
        },
        child: if inst.is_empty() {
            String::new()
        } else {
            "//b:child".into()
        },
        local_device: if inst.is_empty() {
            String::new()
        } else {
            "MN".into()
        },
        local_item: local_item.into(),
        ..Default::default()
    };

    let child_ov = VoltagesReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        transients: vec![make_tr("MN: V_GB", "", "", 3.0, true, Some((0.05, 5e-9)))],
        ..Default::default()
    };
    let parent_ov_no_past = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        transients: vec![make_tr("X1/MN: V_GB", "X1", "MN: V_GB", 2.5, true, None)],
        ..Default::default()
    };
    let out_no_past = inherit_voltages(
        &parent_ov_no_past,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff_override),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff_override,
                report: &child_ov,
            }],
        },
    );
    assert!(
        out_no_past.inherited.is_empty(),
        "shared override transient with parent past==None must fail closed"
    );

    // 2. Shared tighter override on a Transients finding where BOTH parent and
    //    child have `past == Some` (measured against the raw limit, not the
    //    tighter override): MUST ALSO fail closed!
    let parent_ov_both_past = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        transients: vec![make_tr(
            "X1/MN: V_GB",
            "X1",
            "MN: V_GB",
            2.9,
            true,
            Some((0.02, 2e-9)),
        )],
        ..Default::default()
    };
    let out_both_past = inherit_voltages(
        &parent_ov_both_past,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff_override),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff_override,
                report: &child_ov,
            }],
        },
    );
    assert!(
        out_both_past.inherited.is_empty(),
        "shared override transient with both past==Some must fail closed"
    );

    // 3. Even without `own_figure`, `ChildVoltageValue::covers` rejects
    //    `(parent.past == None, child.past == Some)`!
    let eff_plain = EffectiveInputs::default();
    let child_raw = VoltagesReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        transients: vec![make_tr("MN: V_GB", "", "", 3.0, false, Some((0.05, 5e-9)))],
        ..Default::default()
    };
    let parent_raw_no_past = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        transients: vec![make_tr("X1/MN: V_GB", "X1", "MN: V_GB", 2.5, false, None)],
        ..Default::default()
    };
    let out_covers = inherit_voltages(
        &parent_raw_no_past,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff_plain),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff_plain,
                report: &child_raw,
            }],
        },
    );
    assert!(
        out_covers.inherited.is_empty(),
        "(None, Some) on past must fail closed"
    );
    assert!(out_covers.worse_than_child.contains_key("X1/MN: V_GB"));

    // 4. DC `Terminals` with a shared `own_figure` override has no duty component
    //    and STILL inherits cleanly.
    let child_dc = VoltagesReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        terminals: vec![make_tr("MN: V_GB", "", "", 2.8, true, None)],
        ..Default::default()
    };
    let parent_dc = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        terminals: vec![make_tr("X1/MN: V_GB", "X1", "MN: V_GB", 2.5, true, None)],
        ..Default::default()
    };
    let out_dc = inherit_voltages(
        &parent_dc,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff_override),
            children: vec![PoolChildBaseline {
                field: "stage",
                target: "//b:child",
                inputs: &eff_override,
                report: &child_dc,
            }],
        },
    );
    assert_eq!(out_dc.inherited.len(), 1);
    assert!(out_dc.residual.terminals.is_empty());
}

#[test]
fn placement_transform_d4_round_trip_on_rects_and_all_span_kinds() {
    let inv_of = |t: &PlacementTransform| -> PlacementTransform {
        let rot = if t.mirror {
            t.rotation
        } else {
            (360 - t.rotation) % 360
        };
        let linear = PlacementTransform {
            x: 0,
            y: 0,
            rotation: rot,
            mirror: t.mirror,
            ..Default::default()
        };
        let (ix, iy) = transform_point(&linear, -t.x, -t.y).expect("inverse origin");
        PlacementTransform {
            x: ix,
            y: iy,
            rotation: rot,
            mirror: t.mirror,
            ..Default::default()
        }
    };
    let key_to_proto = |k: &SpanKey| -> CrossSectionSpan {
        match k {
            SpanKey::AxisRational {
                axis,
                floor_nm,
                rem,
                den,
                low_nm,
                high_nm,
            } => CrossSectionSpan {
                axis: axis.clone(),
                at_nm: *floor_nm as f64 + (*rem as f64 / *den as f64),
                at_floor_nm: *floor_nm,
                at_rem: *rem,
                at_den: *den,
                low_nm: *low_nm,
                high_nm: *high_nm,
                ..Default::default()
            },
            SpanKey::AxisFloat {
                axis,
                at_bits,
                low_nm,
                high_nm,
            } => CrossSectionSpan {
                axis: axis.clone(),
                at_nm: f64::from_bits(*at_bits),
                low_nm: *low_nm,
                high_nm: *high_nm,
                ..Default::default()
            },
            SpanKey::Diagonal {
                x0_nm,
                y0_nm,
                x1_nm,
                y1_nm,
            } => CrossSectionSpan {
                axis: "diagonal".into(),
                x0_nm: *x0_nm,
                y0_nm: *y0_nm,
                x1_nm: *x1_nm,
                y1_nm: *y1_nm,
                ..Default::default()
            },
        }
    };

    let spans = vec![
        // Rational X: positive, negative, integer, zero
        CrossSectionSpan {
            axis: "x".into(),
            at_floor_nm: 123,
            at_rem: 1,
            at_den: 4,
            low_nm: -50,
            high_nm: 410,
            ..Default::default()
        },
        CrossSectionSpan {
            axis: "x".into(),
            at_floor_nm: -17,
            at_rem: 3,
            at_den: 4,
            low_nm: 100,
            high_nm: 900,
            ..Default::default()
        },
        axis_span("x", -50, -300, 200),
        axis_span("x", 0, 0, 100),
        // Rational Y: positive, negative, integer
        CrossSectionSpan {
            axis: "y".into(),
            at_floor_nm: 77,
            at_rem: 2,
            at_den: 3,
            low_nm: -200,
            high_nm: 350,
            ..Default::default()
        },
        CrossSectionSpan {
            axis: "y".into(),
            at_floor_nm: -1,
            at_rem: 5,
            at_den: 8,
            low_nm: 10,
            high_nm: 80,
            ..Default::default()
        },
        axis_span("y", 0, -40, 40),
        // Float fallback X and Y (at_den == 0)
        CrossSectionSpan {
            axis: "x".into(),
            at_nm: 12.5,
            low_nm: -10,
            high_nm: 90,
            ..Default::default()
        },
        CrossSectionSpan {
            axis: "y".into(),
            at_nm: -0.5,
            low_nm: 20,
            high_nm: 120,
            ..Default::default()
        },
        // Diagonal
        CrossSectionSpan {
            axis: "diagonal".into(),
            x0_nm: -100,
            y0_nm: 250,
            x1_nm: 400,
            y1_nm: -50,
            ..Default::default()
        },
    ];
    let sample_rect = rect(-120, 40, 380, 610);

    for rotation in [0, 90, 180, 270] {
        for mirror in [false, true] {
            let fwd = PlacementTransform {
                x: 4200,
                y: -1750,
                rotation,
                mirror,
                ..Default::default()
            };
            let inv = inv_of(&fwd);

            let (rx0, ry0, rx1, ry1) = apply_placement_rect(&inv, &sample_rect).expect("inv rect");
            let back_r = apply_placement_rect(&fwd, &rect(rx0, ry0, rx1, ry1)).expect("fwd rect");
            assert_eq!(
                back_r,
                (
                    sample_rect.x0,
                    sample_rect.y0,
                    sample_rect.x1,
                    sample_rect.y1
                ),
                "rect round-trip failed for rot={rotation} mirror={mirror}"
            );

            for span in &spans {
                let orig = span_key(span).expect("orig span_key");
                let local_key = transform_span_key(span, &inv).expect("inv span");
                let local_proto = key_to_proto(&local_key);
                let lifted = transform_span_key(&local_proto, &fwd).expect("fwd span");
                assert_eq!(
                    lifted, orig,
                    "span round-trip failed for rot={rotation} mirror={mirror} span={span:?}"
                );
            }
        }
    }

    // Invalid rotation and overflow fail closed.
    let bad_rot = PlacementTransform {
        rotation: 45,
        ..Default::default()
    };
    assert!(apply_placement_rect(&bad_rot, &sample_rect).is_none());
    assert!(transform_span_key(&spans[0], &bad_rot).is_none());
    let overflow = PlacementTransform {
        x: i64::MAX,
        ..Default::default()
    };
    assert!(apply_placement_rect(&overflow, &rect(10, 0, 20, 10)).is_none());
    assert!(transform_span_key(&spans[0], &overflow).is_none());
}

#[test]
fn three_level_geometric_chaining_works_for_em_poly_and_wells() {
    // Leaf placed inside Mid at (x=10_000, y=5_000, rot=90, mirror=true):
    // For (x, y) in Leaf: yi = -y, rot90 -> (-yi, x) = (y, x), + (10_000, 5_000).
    let leaf_in_mid = PlacementTransform {
        x: 10_000,
        y: 5_000,
        rotation: 90,
        mirror: true,
        ..Default::default()
    };
    let leaf_rect = rect(100, 200, 500, 800);
    // In Mid's top-cell frame:
    // (100, 200) -> (10_200, 5_100), (500, 800) -> (10_800, 5_500).
    let rect_in_mid = rect(10_200, 5_100, 10_800, 5_500);
    // Leaf exact rational span: X = 300 + 1/4, Y in [200, 800].
    // Under (rot=90, mirror=true, +10000, +5000):
    // X=a -> Y = a + ty = 5300 + 1/4, X in [10_200, 10_800].
    let span_in_leaf = CrossSectionSpan {
        axis: "x".into(),
        at_nm: 300.25,
        at_floor_nm: 300,
        at_rem: 1,
        at_den: 4,
        low_nm: 200,
        high_nm: 800,
        ..Default::default()
    };
    let span_in_mid = CrossSectionSpan {
        axis: "y".into(),
        at_nm: 5300.25,
        at_floor_nm: 5300,
        at_rem: 1,
        at_den: 4,
        low_nm: 10_200,
        high_nm: 10_800,
        ..Default::default()
    };
    let diag_in_leaf = CrossSectionSpan {
        axis: "diagonal".into(),
        x0_nm: 100,
        y0_nm: 200,
        x1_nm: 500,
        y1_nm: 800,
        ..Default::default()
    };
    let diag_in_mid = CrossSectionSpan {
        axis: "diagonal".into(),
        x0_nm: 10_200,
        y0_nm: 5_100,
        x1_nm: 10_800,
        y1_nm: 5_500,
        ..Default::default()
    };

    let eff = EffectiveInputs::default();
    let tc_top = [tested("XM", "mid", "//b:mid")];

    // 1. Electromigration: metal wire (rational span) + diagonal wire + via cut.
    let mut mid_wire = em_wire(
        2.0,
        1.0,
        0,
        "XL",
        "leaf",
        "//b:leaf",
        "n_leaf",
        vec![leaf_rect.clone()],
        Some(span_in_leaf.clone()),
    );
    mid_wire.transform = MessageField::some(leaf_in_mid.clone());
    let mut mid_diag = em_wire(
        1.8,
        1.0,
        0,
        "XL",
        "leaf",
        "//b:leaf",
        "n_leaf",
        vec![leaf_rect.clone()],
        Some(diag_in_leaf),
    );
    mid_diag.transform = MessageField::some(leaf_in_mid.clone());
    let mut mid_cut = em_wire(
        1.6,
        1.0,
        2,
        "XL",
        "leaf",
        "//b:leaf",
        "n_leaf",
        vec![leaf_rect.clone()],
        None,
    );
    mid_cut.transform = MessageField::some(leaf_in_mid.clone());

    let mid_em = ElectromigrationReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        states: vec!["dc".into()],
        nets: vec![NetCurrent {
            net: "XL/n_leaf".into(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(mid_wire.clone()),
                    over: vec![mid_wire, mid_diag],
                    ..Default::default()
                },
                LayerCurrent {
                    layer: "via1".into(),
                    worst: MessageField::some(mid_cut.clone()),
                    over: vec![mid_cut],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Top sees the exact same Leaf atoms expressed in Mid's frame via XM's inverse.
    let top_wire = em_wire(
        1.9,
        1.0,
        0,
        "XM",
        "mid",
        "//b:mid",
        "XL/n_leaf",
        vec![rect_in_mid.clone()],
        Some(span_in_mid),
    );
    let top_diag = em_wire(
        1.7,
        1.0,
        0,
        "XM",
        "mid",
        "//b:mid",
        "XL/n_leaf",
        vec![rect_in_mid.clone()],
        Some(diag_in_mid),
    );
    let top_cut = em_wire(
        1.5,
        1.0,
        2,
        "XM",
        "mid",
        "//b:mid",
        "XL/n_leaf",
        vec![rect_in_mid.clone()],
        None,
    );

    let top_em = ElectromigrationReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        states: vec!["dc".into()],
        nets: vec![NetCurrent {
            net: "XM/XL/n_leaf".into(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(top_wire.clone()),
                    over: vec![top_wire, top_diag],
                    ..Default::default()
                },
                LayerCurrent {
                    layer: "via1".into(),
                    worst: MessageField::some(top_cut.clone()),
                    over: vec![top_cut],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let out_em = inherit_electromigration(
        &top_em,
        &PoolInheritanceInputs {
            tested_children: &tc_top,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_em,
            }],
        },
    );
    assert_eq!(
        out_em.inherited.len(),
        3,
        "all 3 EM atoms chain Top->Mid->Leaf"
    );
    assert!(out_em.residual.nets[0].layers[0].over.is_empty());
    assert!(out_em.residual.nets[0].layers[1].over.is_empty());

    // Missing transform on Mid's child-held wires fails closed!
    let mut mid_em_no_t = mid_em.clone();
    for layer in &mut mid_em_no_t.nets[0].layers {
        for w in &mut layer.over {
            w.transform = MessageField::none();
        }
    }
    let out_em_fail = inherit_electromigration(
        &top_em,
        &PoolInheritanceInputs {
            tested_children: &tc_top,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_em_no_t,
            }],
        },
    );
    assert!(
        out_em_fail.inherited.is_empty(),
        "EM 3-level without transform must fail closed"
    );

    // 2. Poly currents & narrow_poly 3-level chaining + missing-transform fail closed.
    let mid_poly = PolyCurrentsReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 1,
        least_um: 0.15,
        drop_limit_mv: 1.0,
        nets: vec![PolyNet {
            item: "XL/g_leaf".into(),
            limit: 0.1,
            ratio: 2.0,
            over: true,
            runs: vec![PolyRun {
                ma_per_um: 0.2,
                narrowest_um: 0.15,
                ratio: 2.0,
                over: true,
                drop_mv: 5.0,
                critical: true,
                instance: "XL".into(),
                field: "leaf".into(),
                child: "//b:leaf".into(),
                instance_net: "g_leaf".into(),
                local_shapes: vec![leaf_rect.clone()],
                transform: MessageField::some(leaf_in_mid.clone()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_poly = PolyCurrentsReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 1,
        least_um: 0.15,
        drop_limit_mv: 1.0,
        nets: vec![PolyNet {
            item: "XM/XL/g_leaf".into(),
            limit: 0.1,
            ratio: 1.8,
            over: true,
            runs: vec![PolyRun {
                ma_per_um: 0.18,
                narrowest_um: 0.15,
                ratio: 1.8,
                over: true,
                drop_mv: 4.5,
                critical: true,
                instance: "XM".into(),
                field: "mid".into(),
                child: "//b:mid".into(),
                instance_net: "XL/g_leaf".into(),
                local_shapes: vec![rect_in_mid.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    for check in [poly_currents_reading::CHECK, poly_currents_reading::NARROW] {
        let out_poly = inherit_poly_currents(
            &top_poly,
            check,
            &PoolInheritanceInputs {
                tested_children: &tc_top,
                self_inputs: Some(&eff),
                children: vec![PoolChildBaseline {
                    field: "mid",
                    target: "//b:mid",
                    inputs: &eff,
                    report: &mid_poly,
                }],
            },
        );
        assert_eq!(
            out_poly.inherited.len(),
            1,
            "{check}: expected 3-level chain"
        );
        assert!(!out_poly.residual.nets[0].over);

        let mut mid_poly_no_t = mid_poly.clone();
        mid_poly_no_t.nets[0].runs[0].transform = MessageField::none();
        let out_poly_fail = inherit_poly_currents(
            &top_poly,
            check,
            &PoolInheritanceInputs {
                tested_children: &tc_top,
                self_inputs: Some(&eff),
                children: vec![PoolChildBaseline {
                    field: "mid",
                    target: "//b:mid",
                    inputs: &eff,
                    report: &mid_poly_no_t,
                }],
            },
        );
        assert!(
            out_poly_fail.inherited.is_empty(),
            "{check}: missing transform must fail closed"
        );
    }

    // 3. High-voltage wells 3-level chaining + missing-transform fail closed.
    let rule = HighVoltageWellRule {
        well: "nwell".into(),
        marker: "dualgate".into(),
        ..Default::default()
    };
    let mid_hvw = HighVoltageWellsReport {
        cell: "mid".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule.clone()),
        well_count: 1,
        wells: vec![WellFinding {
            item: "XL/vdd_hv".into(),
            wells: 1,
            marked: 0,
            volts: 5.0,
            beyond_v: 4.999,
            above_v: 3.63,
            high: true,
            falls_short: true,
            parts: vec![WellPart {
                instance: "XL".into(),
                field: "leaf".into(),
                child: "//b:leaf".into(),
                local_net: "vdd_hv".into(),
                marked: false,
                rects: vec![leaf_rect],
                transform: MessageField::some(leaf_in_mid),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_hvw = HighVoltageWellsReport {
        cell: "top".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule),
        well_count: 1,
        wells: vec![WellFinding {
            item: "XM/XL/vdd_hv".into(),
            wells: 1,
            marked: 0,
            volts: 4.9,
            beyond_v: 4.899,
            above_v: 3.63,
            high: true,
            falls_short: true,
            parts: vec![WellPart {
                instance: "XM".into(),
                field: "mid".into(),
                child: "//b:mid".into(),
                local_net: "XL/vdd_hv".into(),
                marked: false,
                rects: vec![rect_in_mid],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let out_hvw = inherit_high_voltage_wells(
        &top_hvw,
        &PoolInheritanceInputs {
            tested_children: &tc_top,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_hvw,
            }],
        },
    );
    assert_eq!(out_hvw.inherited.len(), 1);
    assert!(!out_hvw.residual.wells[0].falls_short);

    let mut mid_hvw_no_t = mid_hvw;
    mid_hvw_no_t.wells[0].parts[0].transform = MessageField::none();
    let out_hvw_fail = inherit_high_voltage_wells(
        &top_hvw,
        &PoolInheritanceInputs {
            tested_children: &tc_top,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "mid",
                target: "//b:mid",
                inputs: &eff,
                report: &mid_hvw_no_t,
            }],
        },
    );
    assert!(out_hvw_fail.inherited.is_empty());
}

#[test]
fn high_voltage_wells_uses_parent_frame_origins_for_inherited_and_mixed_residual() {
    let rule = HighVoltageWellRule {
        well: "nwell".into(),
        marker: "dualgate".into(),
        ..Default::default()
    };
    // Child well is an L-shape of two rects in child frame:
    // rA = (0, 500, 1000, 2000), rB = (200, 0, 1500, 600).
    // Bounding origin in child frame is (0, 0) nm.
    // Under transform (x=20_000, y=10_000, rot=90, mirror=false):
    // (x, y) -> (-y + 20_000, x + 10_000):
    // rA -> (18_000, 10_000, 19_500, 11_000)
    // rB -> (19_400, 10_200, 20_000, 11_500)
    // Bounding origin in parent frame is (18_000, 10_000) nm = (18.0, 10.0) um!
    let t_x1 = PlacementTransform {
        x: 20_000,
        y: 10_000,
        rotation: 90,
        mirror: false,
        ..Default::default()
    };
    let part_x1 = WellPart {
        instance: "X1".into(),
        field: "c1".into(),
        child: "//b:child1".into(),
        local_net: "vdd".into(),
        marked: false,
        rects: vec![rect(0, 500, 1000, 2000), rect(200, 0, 1500, 600)],
        transform: MessageField::some(t_x1),
        ..Default::default()
    };
    assert_eq!(well_part_parent_origin_um(&part_x1), Some((18.0, 10.0)));

    // Second unmarked well is held by a non-inherited child X2 translated to (40_000, 30_000)
    // with rect (1000, 2000, 3000, 4000) -> parent-frame origin (41.0, 32.0) um!
    let part_x2 = WellPart {
        instance: "X2".into(),
        field: "c2".into(),
        child: "//b:child2".into(),
        local_net: "vdd".into(),
        marked: false,
        rects: vec![rect(1000, 2000, 3000, 4000)],
        transform: MessageField::some(PlacementTransform {
            x: 40_000,
            y: 30_000,
            rotation: 0,
            mirror: false,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(well_part_parent_origin_um(&part_x2), Some((41.0, 32.0)));

    let child1_rep = HighVoltageWellsReport {
        cell: "child1".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule.clone()),
        well_count: 1,
        wells: vec![WellFinding {
            item: "vdd".into(),
            wells: 1,
            marked: 0,
            volts: 5.0,
            beyond_v: 4.999,
            above_v: 3.63,
            high: true,
            falls_short: true,
            parts: vec![WellPart {
                marked: false,
                rects: part_x1.rects.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_rep = HighVoltageWellsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        rule: MessageField::some(rule),
        well_count: 2,
        wells: vec![WellFinding {
            item: "vdd_hv".into(),
            wells: 2,
            marked: 0,
            volts: 4.9,
            beyond_v: 4.899,
            above_v: 3.63,
            high: true,
            falls_short: true,
            x_um: 18.0,
            y_um: 10.0,
            parts: vec![part_x1, part_x2],
            ..Default::default()
        }],
        ..Default::default()
    };
    let eff = EffectiveInputs::default();
    let tc = [
        tested("X1", "c1", "//b:child1"),
        tested("X2", "c2", "//b:child2"),
    ];
    let out = inherit_high_voltage_wells(
        &parent_rep,
        &PoolInheritanceInputs {
            tested_children: &tc,
            self_inputs: Some(&eff),
            children: vec![PoolChildBaseline {
                field: "c1",
                target: "//b:child1",
                inputs: &eff,
                report: &child1_rep,
            }],
        },
    );
    assert_eq!(out.inherited.len(), 1);
    assert!(out.residual.wells[0].falls_short);
    assert_eq!(out.residual.wells[0].parts.len(), 1);
    // Residual origin MUST point to X2's parent-frame origin (41.0, 32.0), NOT X1's (18.0, 10.0)
    // and NOT X2's child-local (1.0, 2.0)!
    assert_eq!(out.residual.wells[0].x_um, 41.0);
    assert_eq!(out.residual.wells[0].y_um, 32.0);
}
