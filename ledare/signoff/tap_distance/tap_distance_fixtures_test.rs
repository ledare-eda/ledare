// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap distance's check on an inverter drawn on both PDKs
//! (tap_distance_fixtures.py), read as the sign-off program reads it
//! (`signoff_cells::Cells`), on the PDKs' own rules and at a tap distance
//! of 0.5 um: the device that comes nearest, every device that falls short,
//! worst first, and each finding the furthest point that the crate `taps`
//! measures of the device's diffusion in the flat cell. The program's
//! reports of the fixtures are read here as the Python's report tests read
//! them, and their part that the check writes is the golden test's
//! (testdata/tap_distance_reports_golden.txtpb).

use geometry::Rect;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{cells, descriptor, flat, library, own, report};

const PACKAGE: &str = "ledare/signoff/tap_distance";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn findings(fixture: &str) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .tap_distance()
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// As unittest's assertAlmostEqual: equal to 7 decimal places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-8
}

/// One finding, the device with the worst ratio, its diffusion's furthest
/// point from its taps, by its name, with the PDK's figure at its space to
/// an n-well and the descriptor's source.
#[test]
fn the_device_that_comes_nearest_where_none_falls_short() {
    for pdk in PDKS {
        let fixture = format!("inverter_{pdk}");
        let found = findings(&fixture);
        assert_eq!(found.len(), 1, "{fixture}: {found:?}");
        let finding = &found[0];
        assert!(
            ["MN", "MP"].contains(&finding.item.as_str()),
            "{}",
            finding.item
        );
        assert_eq!(finding.hazard, "tap_distance");
        // Of its device, the circuit's, and of no net.
        assert_eq!(finding.devices, std::slice::from_ref(&finding.item));
        assert!(finding.nets.is_empty());
        assert!(
            0.0 < finding.ratio && finding.ratio < 1.0,
            "{}",
            finding.ratio
        );
        assert!(
            close(finding.ratio, finding.value / finding.limit),
            "{fixture}"
        );
        assert_eq!(finding.unit, "um");
        let rules = descriptor(PACKAGE, &fixture);
        let source = rules
            .signoff
            .as_option()
            .and_then(|s| s.tap_distance.as_option())
            .map(|t| t.source.clone());
        assert_eq!(Some(finding.source.clone()), source);
        // The inverter's NMOS is beside the PMOS's well, at the rows' least
        // space, their gates' heads between them: on gf180mcuD from 1 um to
        // 2 um, where LU.3 and LU.4 step to 30 um, so that DF.13 and DF.14's
        // 20 um holds it; sky130A's flat 6 um asks no space.
        if pdk == "gf180mcuD" {
            assert_eq!(finding.limit, 20.0);
            let space = finding.well_space_um.expect("a space to an n-well");
            assert!((1.0..2.0).contains(&space), "{space}");
            assert_eq!(
                finding.context,
                format!("n-well {space:.2} um from n-diffusion")
            );
        } else {
            assert_eq!(finding.well_space_um, None);
            assert_eq!(finding.context, "");
        }
    }
}

/// With a figure that both fall short of, each is a finding, the worst
/// first.
#[test]
fn every_device_that_falls_short_worst_first() {
    for pdk in PDKS {
        let found = findings(&format!("at_500_{pdk}"));
        let mut items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
        items.sort();
        assert_eq!(items, ["MN", "MP"], "{pdk}");
        assert!(
            found.iter().all(|f| f.ratio > 1.0 && f.limit == 0.5),
            "{pdk}"
        );
        let ratios: Vec<f64> = found.iter().map(|f| f.ratio).collect();
        let mut worst = ratios.clone();
        worst.sort_by(|a, b| b.total_cmp(a));
        assert_eq!(ratios, worst, "{pdk}");
    }
}

/// Each finding is what the crate `taps` measures of the device's
/// diffusion in the flat cell: each channel is within its run, so the
/// run's furthest point is at least as far as the channel's.
#[test]
fn a_figure_is_the_taps_measure() {
    let fixture = "at_500_sky130A";
    let drawn: Vec<(taps::Layer, Rect)> = flat(PACKAGE, fixture)
        .into_iter()
        .filter_map(|s| taps::Layer::of(&s.layer).map(|layer| (layer, s.rect)))
        .collect();
    let read = taps::read(&drawn);
    let picked = |indices: &[usize]| -> Vec<Rect> { indices.iter().map(|&i| drawn[i].1).collect() };
    let distances = taps::Distances::new(taps::Drawing {
        wells: picked(&read.wells),
        contacts: picked(&read.contacts),
        ncomp: picked(&read.ncomp),
    });
    let diffusion: Vec<Rect> = own(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    let found = findings(fixture);
    assert!(!found.is_empty());
    for finding in found {
        let measured: Vec<f64> = diffusion
            .iter()
            .filter(|d| distances.region(d).is_some() == (finding.item == "MP"))
            .map(|d| distances.furthest(d).distance / 1000.0)
            .collect();
        assert!(!measured.is_empty(), "{}", finding.item);
        let most = measured.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(
            finding.value >= most - 1e-6,
            "{}: {} < {most}",
            finding.item,
            finding.value
        );
    }
}

/// The report holds the check's one finding, first, and the hazards that
/// the PDK answers unchecked, of the inverter's cell on its PDK, with no
/// error.
#[test]
fn the_report_holds_the_findings_and_the_unchecked_hazards() {
    for pdk in PDKS {
        let fixture = format!("inverter_{pdk}");
        let found = report(PACKAGE, &fixture);
        assert_eq!(found.cell, library(PACKAGE, &fixture).top);
        assert_eq!(found.pdk, pdk);
        assert!(found.errors.is_empty(), "{pdk}: {:?}", found.errors);
        let hazards: Vec<&str> = found.findings.iter().map(|f| f.hazard.as_str()).collect();
        assert_eq!(hazards.first(), Some(&"tap_distance"), "{pdk}");
        assert_eq!(hazards.iter().filter(|h| **h == "tap_distance").count(), 1);
        assert!(found.unchecked.iter().any(|u| u.hazard == "aging"), "{pdk}");
    }
}

/// Rules that answer the tap distance unchecked: no finding, and the report
/// lists it with the answer's reason.
#[test]
fn an_unchecked_tap_distance_has_no_findings() {
    let found = report(PACKAGE, "unchecked_sky130A");
    assert!(!found.findings.iter().any(|f| f.hazard == "tap_distance"));
    assert!(
        found
            .unchecked
            .iter()
            .any(|u| u.hazard == "tap_distance" && u.reason == "a test's")
    );
}

/// The check names its items by the devices, so a cell whose fingers aren't
/// the circuit's says so, which fails the test: a device that the cell
/// doesn't draw. The tap distance, the tap contacts, which Ledare's
/// estimate answers there, and the matched cuts, TCONOVLP's, read the
/// fingers. The tap contacts' estimate held nothing, as the check couldn't
/// measure the cell; the well bias's held the three bodies, MX's too; the
/// MOS capacitors', none, as the inverter has none; and the speed-critical
/// fanout's, none, as the inverter states no net.
#[test]
fn fingers_that_cant_be_recognised_are_its_error() {
    let found = report(PACKAGE, "unrecognised_sky130A");
    let errors: Vec<&str> = found.errors.iter().map(|e| e.hazard.as_str()).collect();
    assert_eq!(errors, ["tap_distance", "tap_contacts", "matched_cuts"]);
    assert!(
        found.errors[0]
            .reason
            .contains("MX has 1 finger in the schematic but 0"),
        "{}",
        found.errors[0].reason
    );
    assert!(!found.findings.iter().any(|f| f.hazard == "tap_distance"));
    let estimated: Vec<(&str, i32)> = found
        .estimated
        .iter()
        .map(|e| (e.hazard.as_str(), e.held))
        .collect();
    assert_eq!(
        estimated,
        [
            ("well_bias", 3),
            ("tap_contacts", 0),
            ("mos_capacitor_area", 0),
            ("speed_critical_fanout", 0),
        ]
    );
}

/// The inverter with an NMOS and a PMOS dummy of one size on vss, all four
/// nets, beside it, as a cell that flattened two subcells' rows reports
/// them: their fingers are told apart by the implant over each, so that the
/// tap distance and the tap contacts measure the cell; with neither implant
/// drawn over them, they can't be, and the checks say so.
#[test]
fn an_nmos_and_a_pmos_dummy_of_one_size_on_vss() {
    let implanted = report(PACKAGE, "dummies_implanted_sky130A");
    let failed: Vec<&str> = implanted.errors.iter().map(|e| e.hazard.as_str()).collect();
    assert!(!failed.contains(&"tap_distance") && !failed.contains(&"tap_contacts"));
    assert!(
        implanted
            .findings
            .iter()
            .any(|f| f.hazard == "tap_distance")
    );
    let unimplanted = report(PACKAGE, "dummies_unimplanted_sky130A");
    let failed: Vec<&str> = unimplanted
        .errors
        .iter()
        .map(|e| e.hazard.as_str())
        .collect();
    assert!(failed.contains(&"tap_distance") && failed.contains(&"tap_contacts"));
    let reasons: Vec<&str> = unimplanted
        .errors
        .iter()
        .filter(|e| e.hazard == "tap_distance")
        .map(|e| e.reason.as_str())
        .collect();
    assert_eq!(reasons.len(), 1);
    assert!(reasons[0].contains("is dummy1 or dummy2"), "{}", reasons[0]);
}

/// The dummies in a cell that records its fingers, each an entry of no name:
/// an NMOS and a PMOS by the implant over each, as without the record, whose
/// report this one is; and a core and a thick-oxide NMOS of one size, which
/// the markers over them alone tell apart, each measured by its class.
#[test]
fn recorded_dummies_are_told_apart_by_implant_and_by_class() {
    let recorded = report(PACKAGE, "dummies_recorded_sky130A");
    let implanted = report(PACKAGE, "dummies_implanted_sky130A");
    assert_eq!(recorded.findings, implanted.findings);
    assert_eq!(recorded.errors, implanted.errors);
    let classes = report(PACKAGE, "dummies_of_two_classes_gf180mcuD");
    let failed: Vec<&str> = classes.errors.iter().map(|e| e.hazard.as_str()).collect();
    assert!(
        !failed.contains(&"tap_distance") && !failed.contains(&"tap_contacts"),
        "{:?}",
        classes.errors
    );
}
