// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing over resistors' check on each PDK's poly_high resistor as the
//! PDK's device library draws it, with shapes added over and under it
//! (resistor_routing_fixtures.py), read as the sign-off program reads them
//! (`signoff_cells::Cells`): another net's conductor over or under a
//! resistor's strip, of a class that the answer names. The program's reports
//! of them, by sky130A's answer and by poly_high held on gf180mcuD, are the
//! golden test's (testdata/routing_over_resistors_reports_golden.txtpb),
//! each finding whole, its place among it.

use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{cells, signoff};
use signoff_rust_proto::ledare::{
    ResistorClasses, RoutingOverResistors, routing_over_resistors as answer,
};

const PACKAGE: &str = "ledare/signoff/resistor_routing";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// What the check holds a PDK to here: the `classes`, whatever the PDK's own
/// answer, so that each PDK's layout of the poly_high class is tried.
fn held(classes: &[&str]) -> RoutingOverResistors {
    RoutingOverResistors {
        answer: Some(answer::Answer::Limits(Box::new(ResistorClasses {
            classes: classes.iter().map(|c| c.to_string()).collect(),
            ..Default::default()
        }))),
        guideline: true,
        source: "a test's".to_string(),
        ..Default::default()
    }
}

fn found(fixture: &str, hazard: &RoutingOverResistors) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .resistor_routing(hazard)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// Another net's metal across a fifth of the strip is a finding of its
/// resistor, which names the layer and the net; one of its own terminals',
/// a's, or of its body's, isn't.
#[test]
fn another_nets_wire_over_the_strip() {
    for pdk in PDKS {
        let found_x = found(&format!("m3_x_{pdk}"), &held(&["poly_high"]));
        assert_eq!(found_x.len(), 1, "{pdk}");
        let finding = &found_x[0];
        assert_eq!(finding.item, "R");
        // Of its resistor, and of no net, not those that cross it.
        assert_eq!(finding.devices, ["R"]);
        assert!(finding.nets.is_empty());
        assert_eq!(finding.hazard, "routing_over_resistors");
        assert_eq!(finding.source, "a test's");
        assert!(finding.guideline);
        assert_eq!(finding.context, "20 % of a strip's body under m3 of x");
        assert_eq!(
            found(&format!("m3_a_m2_vss_{pdk}"), &held(&["poly_high"])),
            Vec::new()
        );
    }
}

/// A resistor whose ends are one net, as a dummy strip is, couples to what
/// crosses its body as any does: another net's metal over it is a finding,
/// its own net's isn't.
#[test]
fn a_shorted_resistor_is_held_too() {
    for pdk in PDKS {
        let found_x = found(&format!("shorted_m3_x_{pdk}"), &held(&["poly_high"]));
        assert_eq!(found_x.len(), 1, "{pdk}");
        assert_eq!(found_x[0].item, "R");
        assert_eq!(
            found(&format!("shorted_m3_a_m2_vss_{pdk}"), &held(&["poly_high"])),
            Vec::new()
        );
    }
}

/// Another net's diffusion under the strip, which GF180MCU's MP.10 names
/// with metal and poly, is a finding too, the strip over it.
#[test]
fn another_nets_diffusion_under_the_strip() {
    let found = found("diff_x_m4_y_sky130A", &held(&["poly_high"]));
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].context,
        "20 % of a strip's body under m4 of y and over diff of x"
    );
}

/// A resistor of a class that the answer doesn't name, and an answer that
/// leaves the hazard unchecked, as gf180mcuD's does, hold nothing; sky130A's
/// own answer names poly_high.
#[test]
fn only_the_classes_that_the_answer_names() {
    assert_eq!(found("m3_x_gf180mcuD", &held(&["poly_p"])), Vec::new());
    let gf180 = signoff(PACKAGE, "gf180mcuD")
        .routing_over_resistors
        .as_option()
        .cloned()
        .unwrap_or_default();
    assert!(matches!(gf180.answer, Some(answer::Answer::Unchecked(_))));
    assert_eq!(found("m3_x_gf180mcuD", &gf180), Vec::new());
    let sky130 = signoff(PACKAGE, "sky130A")
        .routing_over_resistors
        .as_option()
        .cloned()
        .unwrap_or_default();
    match &sky130.answer {
        Some(answer::Answer::Limits(limits)) => assert_eq!(limits.classes, ["poly_high"]),
        other => panic!("{other:?}"),
    }
    assert_eq!(found("m3_x_sky130A", &sky130).len(), 1);
}
