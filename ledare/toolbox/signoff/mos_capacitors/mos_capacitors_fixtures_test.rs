// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MOS capacitors' check on circuits that the schematic API builds
//! (mos_capacitors_fixtures.py), held to a figure of the test's own,
//! 100 um^2: a capacitor over the figure, under it and at it, MOSFETs not so
//! wired, a body on another net, devices in parallel, a placed block's
//! capacitors, a cell's dummies, an area's words, an answer without a
//! figure, and SPICE text; and the program's reports of the circuits alone,
//! held to Ledare's estimate on each PDK, as the Python's report tests read
//! them. The reports' part that the check writes is the golden test's
//! (testdata/mos_capacitors_reports_golden.txtpb).

use buffa::MessageField;
use circuit_rust_proto::ledare::{Device, Mosfet, Package, device, module};
use mos_capacitors::{Dummies, Error, area, capacitors, findings, held};
use pdk_rust_proto::ledare::Unchecked;
use quantity_rust_proto::ledare::Quantity;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{circuit, circuit_report};
use signoff_rust_proto::ledare::{MosCapacitorArea, MosCapacitorAreaLimit, mos_capacitor_area};

const PACKAGE: &str = "ledare/toolbox/signoff/mos_capacitors";
const HAZARD: &str = "mos_capacitor_area";

/// A figure of the test's own, in um^2.
const FIGURE: f64 = 100.0;

/// The test's own answer, at most `FIGURE` um^2, a guideline.
fn figure() -> MosCapacitorArea {
    MosCapacitorArea {
        answer: Some(mos_capacitor_area::Answer::Limits(Box::new(
            MosCapacitorAreaLimit {
                at_most: MessageField::some(Quantity {
                    value: Some(FIGURE),
                    unit: Some("um^2".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ))),
        source: "a test's".to_string(),
        guideline: true,
        ..Default::default()
    }
}

fn of(fixture: &str) -> Package {
    circuit(PACKAGE, &format!("{fixture}_gf180mcuD"))
}

fn found(fixture: &str, hazard: &MosCapacitorArea) -> Vec<SignoffFinding> {
    findings(&of(fixture), hazard, &Dummies::new()).unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// The gate area that the check finds in `fixture`, or 0 where it finds
/// nothing.
fn total(fixture: &str, hazard: &MosCapacitorArea) -> f64 {
    found(fixture, hazard).iter().map(|f| f.value).sum()
}

/// As unittest's assertAlmostEqual to 6 places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-7
}

/// One finding, of the block, its gate area against the figure, a ratio
/// over 1, which the sign-off test's judge holds short
/// (mos_capacitors_test.py, on the program's report of it).
#[test]
fn a_capacitor_over_the_figure_falls_short() {
    let found = found("cap_121", &figure());
    assert_eq!(found.len(), 1);
    let finding = &found[0];
    assert_eq!(
        (
            finding.hazard.as_str(),
            finding.item.as_str(),
            finding.unit.as_str()
        ),
        (HAZARD, "MOS capacitors", "um^2")
    );
    assert!(close(finding.value, 121.0), "{}", finding.value);
    assert_eq!(finding.limit, FIGURE);
    assert!(close(finding.ratio, 1.21), "{}", finding.ratio);
    assert_eq!(
        (finding.source.as_str(), finding.guideline),
        ("a test's", true)
    );
    assert!(finding.x_um.is_none() && finding.y_um.is_none());
    assert_eq!(
        finding.context,
        "1 MOSFET wired as a capacitor, M1, 121 um^2"
    );
    assert!(!finding.at_least);
}

/// Under the figure, and at it, the finding is there, as the nearest, its
/// ratio 0.81 and 1, which the sign-off test's judge holds met
/// (mos_capacitors_test.py).
#[test]
fn one_under_the_figure_doesnt() {
    for (fixture, ratio) in [("cap_81", 0.81), ("cap_100", 1.0)] {
        let found = found(fixture, &figure());
        assert_eq!(found.len(), 1, "{fixture}");
        assert!(
            close(found[0].ratio, ratio),
            "{fixture}: {}",
            found[0].ratio
        );
        assert!(!found[0].at_least, "{fixture}");
    }
    assert_eq!(found("cap_100", &figure())[0].ratio, 1.0);
}

/// A switch, its drain and source apart, and a device whose gate is on its
/// drain and source's net too, which holds no voltage across its oxide, are
/// no capacitors: the block has no finding.
#[test]
fn a_mosfet_not_so_wired_is_ignored() {
    assert_eq!(found("switches", &figure()), Vec::new());
    assert_eq!(held(&of("switches"), &Dummies::new()), Ok(0));
}

/// A capacitor between two nets other than its body's, its drain and source
/// on one, its body on the rail, as the well bias's rules put it.
#[test]
fn a_body_on_another_net_is_a_capacitor_still() {
    assert!(close(total("body_apart", &figure()), 121.0));
}

/// Fingers, a multiplier and devices side by side each under the figure,
/// together over it, as their oxide's defects cost yield together.
#[test]
fn devices_in_parallel_add_up() {
    for fixture in ["fingers", "copies", "devices3"] {
        let found = found(fixture, &figure());
        assert_eq!(found.len(), 1, "{fixture}");
        assert!(
            close(found[0].value, 108.0),
            "{fixture}: {}",
            found[0].value
        );
        assert!(close(found[0].ratio, 1.08), "{fixture}: {}", found[0].ratio);
    }
    assert_eq!(held(&of("devices3"), &Dummies::new()), Ok(3));
}

/// A child's capacitors count in its parent, by the path of its instances,
/// each placement once; a capacitor of the child whose drain and source the
/// parent joins counts too.
#[test]
fn a_placed_blocks_capacitors_count_where_it_is_placed() {
    let placed = of("placed");
    let devices: Vec<String> = capacitors(&placed, &Dummies::new())
        .expect("the capacitors")
        .into_iter()
        .map(|c| c.device)
        .collect();
    assert_eq!(devices, ["X1:M1", "X2:M1", "X2:M2"]);
    assert!(close(total("placed", &figure()), 97.0));
    let found = found("placed", &figure());
    assert_eq!(found.len(), 1);
    // Of the two as large, the first by name.
    assert_eq!(
        found[0].context,
        "3 MOSFETs wired as capacitors, the largest X1:M1, 36 um^2"
    );
}

/// A dummy of 25 um^2, its source and drain on `drain`, its gate on its
/// bulk, vss.
fn dummy(drain: &str) -> Device {
    Device {
        name: "dummy1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: drain.to_string(),
            g: "vss".to_string(),
            s: drain.to_string(),
            b: "vss".to_string(),
            finger_width_nm: 5000,
            length_nm: 5000,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A dummy that a module's cell draws, its source and drain on a net of the
/// module and its gate on its bulk, counts where it is placed, as a device
/// of the netlist does; one whose source and drain are on its bulk too
/// holds nothing across its oxide.
#[test]
fn a_cells_dummies_count_where_they_make_a_capacitor() {
    let parent = of("dummies");
    let child = parent
        .modules
        .iter()
        .find(|m| m.name != parent.top)
        .map(|m| m.name.clone())
        .expect("the child");
    let dummies: Dummies = [
        (child, vec![dummy("vdd")]),
        (parent.top.clone(), vec![dummy("vss")]),
    ]
    .into_iter()
    .collect();
    let devices: Vec<String> = capacitors(&parent, &dummies)
        .expect("the capacitors")
        .into_iter()
        .map(|c| c.device)
        .collect();
    assert_eq!(devices, ["X1:M1", "X1:dummy1"]);
    assert_eq!(held(&parent, &dummies), Ok(2));
    let found = findings(&parent, &figure(), &dummies).expect("the findings");
    assert_eq!(found.len(), 1);
    assert!(close(found[0].value, 61.0), "{}", found[0].value);
    assert_eq!(
        capacitors(&parent, &Dummies::new())
            .expect("the capacitors")
            .len(),
        1
    );
}

/// Whole from 1000 um^2, to four figures below, so that a square millimetre
/// reads 1000000.
#[test]
fn an_area_prints_without_an_exponent() {
    let words: Vec<String> = [0.14, 36.0, 5501.2, 1e6, 1.5e7]
        .into_iter()
        .map(area)
        .collect();
    assert_eq!(words, ["0.14", "36", "5501", "1000000", "15000000"]);
    let found = found("cap_1e6", &figure());
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].context,
        "1 MOSFET wired as a capacitor, M1, 1000000 um^2"
    );
}

#[test]
fn an_answer_without_a_figure_finds_nothing() {
    let unchecked = MosCapacitorArea {
        answer: Some(mos_capacitor_area::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(total("cap_400", &unchecked), 0.0);
}

#[test]
fn spice_text_hides_its_devices() {
    match findings(&of("spice_top"), &figure(), &Dummies::new()) {
        Err(Error::Spice(words)) => assert!(words.contains("SPICE text"), "{words}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_placed_module_of_spice_text_names_its_path() {
    let package = of("spice_child");
    let spice: Vec<&str> = package
        .modules
        .iter()
        .filter(|m| matches!(m.body, Some(module::Body::ExternalSpice(_))))
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(spice.len(), 1);
    match findings(&package, &figure(), &Dummies::new()) {
        Err(Error::Spice(words)) => assert!(
            words.contains(&format!("X1, a module of SPICE text ({})", spice[0])),
            "{words}"
        ),
        other => panic!("{other:?}"),
    }
}

/// The capacitor is held against Ledare's estimate on each PDK, which the
/// report names with the one device that it held; a block without one has
/// no finding, and the estimate held nothing.
#[test]
fn each_pdk_holds_the_estimate() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = circuit_report(PACKAGE, &format!("estimate_cap_{pdk}"));
        assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
        assert!(!found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        let held: Vec<&SignoffFinding> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .collect();
        assert_eq!(held.len(), 1, "{pdk}");
        let finding = held[0];
        assert_eq!(finding.estimate, "estimated_mos_capacitor_area");
        assert!(finding.guideline);
        assert!(close(finding.value, 100.0), "{}", finding.value);
        // Ledare's figure on both PDKs: a gate oxide's defect density of 0.1
        // a cm^2 at a yield loss of 1e-5.
        assert_eq!(finding.limit, 10_000.0);
        let estimated: Vec<(&str, i32)> = found
            .estimated
            .iter()
            .filter(|e| e.hazard == HAZARD)
            .map(|e| (e.estimate.as_str(), e.held))
            .collect();
        assert_eq!(estimated, [("estimated_mos_capacitor_area", 1)], "{pdk}");
        let none = circuit_report(PACKAGE, &format!("estimate_switch_{pdk}"));
        assert!(!none.findings.iter().any(|f| f.hazard == HAZARD), "{pdk}");
        let held: Vec<i32> = none
            .estimated
            .iter()
            .filter(|e| e.hazard == HAZARD)
            .map(|e| e.held)
            .collect();
        assert_eq!(held, [0], "{pdk}");
    }
}
