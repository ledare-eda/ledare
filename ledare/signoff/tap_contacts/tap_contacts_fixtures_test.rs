// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap contacts' check on the inverter of Ledare's layout tests drawn
//! on both PDKs, and on cells made for it (tap_contacts_fixtures.py), read
//! as the sign-off program reads them (`signoff_cells::Cells`), held to
//! gf180mcuD's LU.7 and to figures made up for it: the region that comes
//! nearest, every region that falls short, worst first, a region without
//! taps, an answer that isn't the figure, a placed block's well, the
//! contacts of every row of a tap, and two wells of one device. The
//! program's reports of the fixtures are read here as the Python's report
//! tests read them, and their part that the check writes is the golden
//! test's (testdata/tap_contacts_reports_golden.txtpb).

use std::collections::{BTreeMap, BTreeSet};

use geometry::Rect;
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{cells, flat, own, report, signoff};
use signoff_rust_proto::ledare::{TapContactArea, TapContacts, tap_contacts};

const PACKAGE: &str = "ledare/signoff/tap_contacts";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// gf180mcuD's answer, LU.7's 3 %.
fn lu7() -> TapContacts {
    signoff(PACKAGE, "gf180mcuD")
        .tap_contacts
        .as_option()
        .cloned()
        .expect("LU.7")
}

/// gf180mcuD's answer at `fraction` of the channels' area.
fn answer(fraction: f64) -> TapContacts {
    TapContacts {
        answer: Some(tap_contacts::Answer::Limits(Box::new(TapContactArea {
            at_least_fraction: fraction,
            ..Default::default()
        }))),
        ..lu7()
    }
}

fn findings(fixture: &str, hazard: &TapContacts) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .tap_contacts(hazard, false)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

fn area(r: &Rect) -> i128 {
    i128::from(r.x1 - r.x0) * i128::from(r.y1 - r.y0)
}

/// Each region's taps' contacts' area over its channels', in %, measured
/// apart from the check: the taps' drawing of the cell flat (the crate
/// `taps`), and the top's own channels, its diffusion of no net; the
/// substrate's, and the well's, which holds MP.
fn regions(fixture: &str) -> BTreeMap<&'static str, f64> {
    let drawn: Vec<(taps::Layer, Rect)> = flat(PACKAGE, fixture)
        .into_iter()
        .filter_map(|s| taps::Layer::of(&s.layer).map(|layer| (layer, s.rect)))
        .collect();
    let read = taps::read(&drawn);
    let picked = |indices: &[usize]| -> Vec<Rect> { indices.iter().map(|&i| drawn[i].1).collect() };
    let contacts = picked(&read.contacts);
    let distances = taps::Distances::new(taps::Drawing {
        wells: picked(&read.wells),
        contacts: contacts.clone(),
        ncomp: picked(&read.ncomp),
    });
    let channels: Vec<Rect> = own(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    let mut found = BTreeMap::new();
    for (name, in_well) in [("substrate", false), ("n-well of MP", true)] {
        let of = |rects: &[Rect]| -> i128 {
            rects
                .iter()
                .filter(|r| distances.region(r).is_some() == in_well)
                .map(area)
                .sum()
        };
        found.insert(name, (100 * of(&contacts)) as f64 / of(&channels) as f64);
    }
    found
}

/// As unittest's assertAlmostEqual: equal to 7 decimal places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-8
}

/// One finding, the region whose contacts are the least share of its
/// channels, by its name, the figure a least, its ratio the figure's to the
/// value, on both PDKs held to gf180mcuD's 3 %.
#[test]
fn the_region_that_comes_nearest_where_none_falls_short() {
    let rule = lu7();
    for pdk in PDKS {
        let fixture = format!("inverter_{pdk}");
        let found = findings(&fixture, &rule);
        assert_eq!(found.len(), 1, "{fixture}: {found:?}");
        let finding = &found[0];
        let regions = regions(&fixture);
        let (least, value) = regions
            .iter()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(r, v)| (*r, *v))
            .expect("a region");
        assert_eq!(finding.hazard, "tap_contacts");
        assert_eq!(finding.item, least, "{fixture}");
        assert!(finding.at_least);
        assert_eq!((finding.limit, finding.unit.as_str()), (3.0, "%"));
        assert!(close(finding.value, value), "{} != {value}", finding.value);
        assert!(close(finding.ratio, 3.0 / value), "{}", finding.ratio);
        assert!(finding.ratio < 1.0);
        assert_eq!(finding.source, rule.source);
        assert!(finding.guideline);
        assert!(
            finding.context.contains("um^2 of channels"),
            "{}",
            finding.context
        );
    }
}

/// With a figure that both regions fall short of, each is a finding, the
/// worst first; an n-well is placed by its channels, the substrate,
/// everywhere, isn't.
#[test]
fn every_region_that_falls_short_worst_first() {
    let found = findings("inverter_gf180mcuD", &answer(0.99));
    let regions = regions("inverter_gf180mcuD");
    let mut items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    let mut worst: Vec<&str> = regions.keys().copied().collect();
    worst.sort_by(|a, b| regions[a].total_cmp(&regions[b]));
    assert_eq!(items, worst);
    items.sort();
    assert_eq!(items, regions.keys().copied().collect::<Vec<_>>());
    assert!(found.iter().all(|f| f.ratio > 1.0));
    let placed: BTreeMap<&str, bool> = found
        .iter()
        .map(|f| (f.item.as_str(), f.x_um.is_some()))
        .collect();
    assert_eq!(
        placed,
        BTreeMap::from([("n-well of MP", true), ("substrate", false)])
    );
}

/// A region's channels that no tap's contact serves: the inverter with its
/// well's taps' contacts left out of the cell.
#[test]
fn a_region_without_taps_is_infinitely_short() {
    let found = findings("stripped_gf180mcuD", &lu7());
    let well = found
        .iter()
        .find(|f| f.item == "n-well of MP")
        .unwrap_or_else(|| panic!("the well's finding: {found:?}"));
    assert_eq!(well.value, 0.0);
    assert!(
        well.ratio.is_infinite() && well.ratio > 0.0,
        "{}",
        well.ratio
    );
}

/// An answer that isn't the figure finds nothing: the hazard unchecked, as
/// a test's answer and as sky130A's catalogue answers it.
#[test]
fn a_pdk_that_doesnt_answer_by_its_figure_finds_nothing() {
    let unchecked = TapContacts {
        answer: Some(tap_contacts::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(findings("inverter_gf180mcuD", &unchecked), Vec::new());
    let sky130 = signoff(PACKAGE, "sky130A")
        .tap_contacts
        .as_option()
        .cloned()
        .unwrap_or_default();
    assert!(!matches!(
        sky130.answer,
        Some(tap_contacts::Answer::Limits(_))
    ));
    assert_eq!(findings("inverter_gf180mcuD", &sky130), Vec::new());
}

/// The inverter placed as X1 in a parent: its well's first device by its
/// instance's path, "n-well of X1:MP".
#[test]
fn a_placed_blocks_well_is_named_by_its_path() {
    let mut items: Vec<String> = findings("placed_gf180mcuD", &answer(0.99))
        .into_iter()
        .map(|f| f.item)
        .collect();
    items.sort();
    assert_eq!(items, ["n-well of X1:MP", "substrate"]);
}

/// The inverter's rows with taps of one, two and three rows of contacts:
/// each region's contacts are n times one row's, their area too, on both
/// PDKs.
#[test]
fn it_counts_the_contacts_of_every_row_of_a_tap() {
    for pdk in PDKS {
        // A figure that every region falls short of, so that each is a
        // finding: its contacts, the context's first word, and its value.
        let found: Vec<BTreeMap<String, (u64, f64)>> = (1..=3)
            .map(|n| {
                findings(&format!("contact_rows_{n}_{pdk}"), &answer(1000.0))
                    .into_iter()
                    .map(|f| {
                        let contacts = f
                            .context
                            .split_whitespace()
                            .next()
                            .and_then(|w| w.parse().ok())
                            .unwrap_or_else(|| panic!("{}", f.context));
                        (f.item, (contacts, f.value))
                    })
                    .collect()
            })
            .collect();
        for n in [2u64, 3] {
            let of = &found[(n - 1) as usize];
            assert_eq!(
                of.keys().map(String::as_str).collect::<Vec<_>>(),
                ["n-well of MP", "substrate"],
                "{pdk}, {n} rows"
            );
            for (item, (contacts, value)) in of {
                let (one, value_of_one) = found[0][item];
                assert_eq!(*contacts, n * one, "{pdk}, {n} rows, {item}");
                assert!(
                    close(*value, n as f64 * value_of_one),
                    "{pdk}, {n} rows, {item}"
                );
            }
        }
    }
}

/// A PMOS whose two fingers stand in two n-wells, each with a tap of its
/// own: each well's first device is MP, so each is named by its place among
/// them too, from the bottom left, and neither finding hides the other in
/// the test, which keys them by their items.
#[test]
fn two_wells_of_one_device_are_two_items() {
    let mut found = findings("split_gf180mcuD", &answer(0.99));
    found.sort_by(|a, b| {
        a.y_um
            .unwrap_or_default()
            .total_cmp(&b.y_um.unwrap_or_default())
    });
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["n-well of MP (1 of 2)", "n-well of MP (2 of 2)"]);
}

/// The report of the sign-off checks' action has the check's finding and
/// says that it ran: on gf180mcuD, which answers LU.7, its worst region; on
/// sky130A, which answers the hazard unchecked, against Ledare's estimate,
/// GF180MCU's LU.7, which the report names, every region, each named by the
/// estimate, so that the test can hold each to a block's own figure.
#[test]
fn it_runs_by_the_pdks_figure_or_ledares_estimate() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("inverter_{pdk}"));
        let held: Vec<&SignoffFinding> = found
            .findings
            .iter()
            .filter(|f| f.hazard == "tap_contacts")
            .collect();
        let estimated = pdk == "sky130A";
        assert_eq!(held.len(), if estimated { 2 } else { 1 }, "{pdk}");
        assert!(found.checked.iter().any(|h| h == "tap_contacts"), "{pdk}");
        assert!(
            !found.unchecked.iter().any(|u| u.hazard == "tap_contacts"),
            "{pdk}"
        );
        let estimate = if estimated {
            "estimated_tap_contacts"
        } else {
            ""
        };
        assert!(held.iter().all(|f| f.estimate == estimate), "{pdk}");
        let named: Vec<_> = found
            .estimated
            .iter()
            .filter(|e| e.hazard == "tap_contacts")
            .collect();
        if estimated {
            assert_eq!(named.len(), 1, "{pdk}");
            let entry = named[0];
            assert_eq!(entry.estimate, "estimated_tap_contacts");
            assert_eq!(entry.firmness, "Ledare's rough estimate");
            assert_eq!(entry.basis, "another PDK's rule");
            assert_eq!(entry.held, 2);
            assert!(held.iter().all(|f| f.limit == 3.0));
        } else {
            assert!(named.is_empty(), "{pdk}");
        }
    }
}

/// A circuit with a device that the cell doesn't draw: each check that reads
/// the fingers errs, in one reason, and doesn't run; the contact coverage,
/// which reads no fingers, ran, against Ledare's estimate, and the MOS
/// capacitors', whose check reads the circuit, which has none.
#[test]
fn fingers_that_cant_be_recognised_are_its_error() {
    let found = report(PACKAGE, "unrecognised_gf180mcuD");
    let errors: Vec<&str> = found.errors.iter().map(|e| e.hazard.as_str()).collect();
    assert_eq!(
        errors,
        [
            "tap_distance",
            "tap_contacts",
            "butted_taps",
            "source_tap_distance",
            "u_shaped_diffusion",
            "matched_cuts",
        ]
    );
    let estimated: Vec<&str> = found.estimated.iter().map(|e| e.hazard.as_str()).collect();
    assert_eq!(estimated, ["contact_coverage", "mos_capacitor_area"]);
    let reasons: BTreeSet<&str> = found.errors.iter().map(|e| e.reason.as_str()).collect();
    assert_eq!(reasons.len(), 1);
    for hazard in [
        "tap_distance",
        "tap_contacts",
        "source_tap_distance",
        "u_shaped_diffusion",
        "matched_cuts",
    ] {
        assert!(!found.checked.iter().any(|h| h == hazard), "{hazard}");
    }
}
