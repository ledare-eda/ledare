// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The contact coverage's check on the inverter of Ledare's layout tests
//! drawn on both PDKs, on shapes made up for it, and on DMF.4's layouts of
//! a transistor's contacts (contact_coverage_fixtures.py), read as the
//! sign-off program reads them (`signoff_cells::Cells`), held to sky130A's
//! licon.12 and li.2, to Ledare's estimate of gf180mcuD's DMF.4 and to
//! figures made up for it; and the program's reports of the inverter, as
//! the Python's report test read them. Their part that the check writes is
//! the golden test's (testdata/contact_coverage_reports_golden.txtpb). The
//! runs of shapes that no cut reaches are the crate's own tests'.

use std::collections::{BTreeMap, BTreeSet};

use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{answers, cells, own, report, signoff};
use signoff_rust_proto::ledare::{
    ConductorSquares, ContactCoverage, ContactCoverageRules, contact_coverage as answer,
};

const PACKAGE: &str = "ledare/signoff/contact_coverage";
const HAZARD: &str = "contact_coverage";

/// sky130A's answer, licon.12 and li.2.
fn rules() -> ContactCoverage {
    signoff(PACKAGE, "sky130A")
        .contact_coverage
        .as_option()
        .cloned()
        .expect("licon.12")
}

/// sky130A's answer, with figures `diffusion_nm` and `squares` of li.
fn figures(diffusion_nm: i64, squares: f64) -> ContactCoverage {
    let mut answer = rules();
    match &mut answer.answer {
        Some(answer::Answer::Limits(limits)) => {
            limits.diffusion_without_contact_nm = diffusion_nm;
            limits.conductors = vec![ConductorSquares {
                layer: "li".to_string(),
                at_most_squares: squares,
                ..Default::default()
            }];
        }
        other => panic!("{other:?}"),
    }
    answer
}

/// gf180mcuD's answer as the sign-off checks' action reads it, filled from
/// Ledare's estimate of DMF.4 (gf180mcuD_estimates.txtpb).
fn estimated() -> ContactCoverage {
    answers(PACKAGE, "gf180mcuD")
        .contact_coverage
        .as_option()
        .cloned()
        .expect("the estimate")
}

fn found(fixture: &str, hazard: &ContactCoverage, every: bool) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .contact_coverage(hazard, every, every)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// As unittest's assertAlmostEqual: equal to 7 decimal places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-8
}

/// The nets of the top's own diffusion of `fixture`, each "<net>: diff",
/// sorted.
fn diffusion_items(fixture: &str) -> Vec<String> {
    let nets: BTreeSet<String> = own(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .map(|s| s.net)
        .collect();
    nets.into_iter().map(|n| format!("{n}: diff")).collect()
}

fn ratios_worst_first(found: &[&SignoffFinding]) -> bool {
    found.windows(2).all(|w| w[0].ratio >= w[1].ratio)
}

/// The review's L of li in a cell of its own, held to sky130A's li.2: 15
/// squares from its mcon to its far end, over the figure.
#[test]
fn the_reviews_l_falls_short() {
    let found = found("l_of_li_sky130A", &rules(), false);
    let li: Vec<&SignoffFinding> = found.iter().filter(|f| f.item == "a: li").collect();
    assert_eq!(li.len(), 1);
    assert!(close(li[0].value, 15.0), "{}", li[0].value);
    assert!(li[0].ratio > 1.0);
}

/// On sky130A, one finding of each figure, a net's diffusion and a net's
/// li, its stretch against the figure; the rows contact every source and
/// drain along it, and every li strip.
#[test]
fn the_items_that_come_nearest_where_none_falls_short() {
    let rules = rules();
    let found = found("inverter_sky130A", &rules, false);
    let figures: Vec<(&str, f64)> = found.iter().map(|f| (f.unit.as_str(), f.limit)).collect();
    assert_eq!(figures, [("um", 5.7), ("squares", 10.0)]);
    assert!(found[0].item.ends_with(": diff"), "{}", found[0].item);
    assert!(found[1].item.ends_with(": li"), "{}", found[1].item);
    for finding in &found {
        assert_eq!(finding.hazard, HAZARD);
        assert!(finding.ratio < 1.0, "{}", finding.item);
        assert!(
            close(finding.ratio, finding.value / finding.limit),
            "{}",
            finding.item
        );
        assert!(finding.guideline);
        assert_eq!(finding.source, rules.source);
    }
}

/// Held to figures that every shape falls short of, each net's diffusion
/// and li is a finding, each figure's worst first.
#[test]
fn every_item_that_falls_short_worst_first() {
    let found = found("inverter_sky130A", &figures(5, 0.01), false);
    let diffusion: Vec<&SignoffFinding> = found.iter().filter(|f| f.unit == "um").collect();
    let mut items: Vec<String> = diffusion.iter().map(|f| f.item.clone()).collect();
    items.sort();
    assert_eq!(items, diffusion_items("inverter_sky130A"));
    let li: Vec<&SignoffFinding> = found.iter().filter(|f| f.unit == "squares").collect();
    assert!(!li.is_empty());
    for kind in [&diffusion, &li] {
        assert!(kind.iter().all(|f| f.ratio > 1.0));
        assert!(ratios_worst_first(kind));
    }
}

/// The inverter placed as X1: its ports' shapes by the parent's nets that
/// the instance joins them to.
#[test]
fn a_placed_blocks_nets_are_the_parents() {
    let found = found("placed_sky130A", &figures(5, 0.01), false);
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert!(items.contains(&"mid: diff"), "{items:?}");
    assert!(!items.contains(&"y: diff"), "{items:?}");
}

#[test]
fn a_pdk_that_doesnt_answer_by_its_figures_finds_nothing() {
    let gf180 = signoff(PACKAGE, "gf180mcuD")
        .contact_coverage
        .as_option()
        .cloned()
        .unwrap_or_default();
    assert!(!matches!(gf180.answer, Some(answer::Answer::Limits(_))));
    assert_eq!(found("inverter_sky130A", &gf180, false), Vec::new());
}

/// With `every`, as where the figures are Ledare's estimate, every net's
/// diffusion and li is a finding, those within the figures too, worst
/// first, so that a block's own figure in their place holds each.
#[test]
fn every_item_where_the_figures_are_ledares_estimate() {
    let found = found("inverter_sky130A", &rules(), true);
    let diffusion: Vec<&SignoffFinding> = found.iter().filter(|f| f.unit == "um").collect();
    let mut items: Vec<String> = diffusion.iter().map(|f| f.item.clone()).collect();
    items.sort();
    assert_eq!(items, diffusion_items("inverter_sky130A"));
    assert!(found.iter().all(|f| f.ratio < 1.0));
    assert!(ratios_worst_first(&diffusion));
    assert!(found.iter().filter(|f| f.unit == "squares").count() > 1);
}

/// Each item's widest stretch of `fixture`'s regions, on gf180mcuD, held to
/// Ledare's estimate with `every`, each finding at the estimate's 0.305 um,
/// a guideline.
fn widest(fixture: &str) -> BTreeMap<String, f64> {
    let found = found(&format!("{fixture}_gf180mcuD"), &estimated(), true);
    for finding in &found {
        assert_eq!(finding.limit, 0.305, "{fixture}");
        assert!(finding.guideline, "{fixture}");
    }
    found.into_iter().map(|f| (f.item, f.value)).collect()
}

fn values(found: &BTreeMap<String, f64>) -> Vec<f64> {
    let mut found: Vec<f64> = found.values().copied().collect();
    found.sort_by(f64::total_cmp);
    found.dedup();
    found
}

/// The estimate is Ledare's of the sources and drains alone: the most that
/// a centred column of contacts at CO.2a's space leaves, 0.305 um.
#[test]
fn the_estimate_is_ledares_of_the_sources_and_drains() {
    match estimated().answer {
        Some(answer::Answer::Limits(limits)) => {
            let limits: &ContactCoverageRules = &limits;
            assert_eq!(limits.diffusion_without_contact_nm, 305);
            assert!(limits.conductors.is_empty());
        }
        other => panic!("{other:?}"),
    }
}

/// On a region 1 um along its gate, which holds two contacts: layout-a's
/// corner contacts leave 0.71 um, layout-b's centred one 0.39 um, both
/// short, and layout-c's column of two, 0.25 um between them, CO.2a's
/// space, meets it.
#[test]
fn a_column_meets_it_and_corner_and_centre_contacts_fall_short() {
    for (contacts, value) in [("corner", 0.71), ("centre", 0.39), ("column", 0.25)] {
        assert_eq!(
            widest(&format!("region_{contacts}_1000")),
            BTreeMap::from([
                ("d: diff".to_string(), value),
                ("s: diff".to_string(), value)
            ]),
            "{contacts}"
        );
    }
}

/// A column at CO.2a's space, centred, leaves at most 0.305 um past its
/// ends on a region of any width from 0.36 um to 6 um, a grid step apart,
/// the most on a region just under one that holds another contact, as
/// 0.825 um, which holds one. A single contact, centred, sits at 0.305 um on
/// a region of 0.83 um, which holds two, and falls short where a second fits
/// with room to spare.
#[test]
fn a_column_meets_it_on_a_region_of_any_width() {
    let columns = widest("columns");
    let mut widths = 0;
    for width in (360..6000).step_by(5) {
        let ends = [format!("s_{width}: diff"), format!("d_{width}: diff")];
        for item in &ends {
            let value = columns.get(item).unwrap_or_else(|| panic!("{item}"));
            assert!(*value <= 0.305, "{item}: {value}");
        }
        widths += 1;
    }
    assert_eq!(columns.len(), 2 * widths);
    assert_eq!(values(&widest("region_column_825")).last(), Some(&0.305));
    assert_eq!(values(&widest("region_centre_830")), [0.305]);
    assert!(values(&widest("region_centre_840"))[0] > 0.305);
}

/// The same column pinned to one end of a region whose leftover length is
/// just short of another contact, 1.29 um, which holds two, leaves 0.53 um
/// at the other end and falls short, with no room for a third; centred, it
/// leaves 0.3 um at each.
#[test]
fn it_assumes_the_column_centred() {
    assert_eq!(values(&widest("region_pinned_1290")), [0.53]);
    assert_eq!(values(&widest("region_column_1290")), [0.3]);
}

/// DFM.10's T1, a contact at a region's corner, falls short on a region
/// over 0.595 um along its gate, CO.4's enclosure, the contact and the
/// figure.
#[test]
fn a_corner_contact_falls_short_beyond_0p595_um() {
    assert_eq!(values(&widest("region_corner_595")), [0.305]);
    assert_eq!(values(&widest("region_corner_600")), [0.31]);
}

/// The report of the sign-off checks' action has the check's findings and
/// says that it ran: on sky130A, which answers licon.12 and li.2, the item
/// of each that comes nearest; on gf180mcuD, which answers the hazard
/// unchecked, against Ledare's estimate of DMF.4, which the report names,
/// every net's diffusion, each named by the estimate, so that the test can
/// hold each to a block's own figure. The rows' column of contacts in each
/// source and drain meets it.
#[test]
fn it_runs_by_the_pdks_figures_or_ledares_estimate() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let fixture = format!("inverter_{pdk}");
        let found = report(PACKAGE, &fixture);
        let held: Vec<&SignoffFinding> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .collect();
        assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
        assert!(!found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        let named: Vec<_> = found
            .estimated
            .iter()
            .filter(|e| e.hazard == HAZARD)
            .collect();
        if pdk == "sky130A" {
            let units: Vec<&str> = held.iter().map(|f| f.unit.as_str()).collect();
            assert_eq!(units, ["um", "squares"]);
            assert!(held.iter().all(|f| f.estimate.is_empty()));
            assert!(named.is_empty());
            continue;
        }
        let mut items: Vec<String> = held.iter().map(|f| f.item.clone()).collect();
        items.sort();
        let nets = diffusion_items(&fixture);
        assert_eq!(items, nets);
        let figures: BTreeSet<(String, u64)> = held
            .iter()
            .map(|f| (f.estimate.clone(), f.limit.to_bits()))
            .collect();
        assert_eq!(
            figures,
            BTreeSet::from([("estimated_contact_coverage".to_string(), 0.305f64.to_bits())])
        );
        assert!(held.iter().all(|f| f.ratio <= 1.0));
        assert_eq!(named.len(), 1);
        let entry = named[0];
        assert_eq!(entry.estimate, "estimated_contact_coverage");
        assert_eq!(entry.firmness, "Ledare's rough estimate");
        assert_eq!(entry.basis, "the same PDK's figure");
        assert_eq!(entry.held as usize, nets.len());
    }
}

/// Flared narrow rows on gf180mcuD stay within Ledare's 305 nm estimate
/// (zero over-limit findings, `ratio <= 1.0` for every diffusion item) at:
/// - `355 nm` ordinary and `415 nm` butted equal-width boundaries,
/// - Case B flared steps (`220 ~ 300 nm` ordinary and butted),
/// - 2-cut Case A steps (`385 ~ 890 nm` butted),
/// - and `220 ~ 830 nm` butted (exact `305 nm` / `ratio = 1.0`).
#[test]
fn narrow_flared_boundaries_and_steps_have_zero_over_limit_findings() {
    let findings = found("flared_within_limit_gf180mcuD", &estimated(), true);
    assert!(!findings.is_empty());
    let by_item: BTreeMap<&str, &SignoffFinding> =
        findings.iter().map(|f| (f.item.as_str(), f)).collect();
    for item in [
        "d355: diff",
        "s355: diff",
        "d415: diff",
        "step_220_300: diff",
        "bstep_220_300: diff",
        "step_385_890: diff",
        "step_220_830: diff",
        "vss: diff",
    ] {
        assert!(by_item.contains_key(item), "missing {item}: {by_item:?}");
    }
    for f in &findings {
        assert_eq!(f.limit, 0.305, "{}", f.item);
        assert!(f.guideline, "{}", f.item);
        assert!(
            f.ratio <= 1.0,
            "{}: value={} ratio={} exceeds 1.0",
            f.item,
            f.value,
            f.ratio
        );
    }
    let step_220_830 = by_item["step_220_830: diff"];
    assert!(close(step_220_830.value, 0.305), "{}", step_220_830.value);
    assert!(close(step_220_830.ratio, 1.0), "{}", step_220_830.ratio);
}

/// Off-axis `385 ~ 830 nm` butted steps in the mixed-run `385 385 ~ 830 nm`
/// fixture report the expected `385 nm > 305 nm` (`ratio > 1.0`)
/// `estimated_contact_coverage` guideline finding, matching unchanged straight
/// `420 ~ 830 nm` butted step behavior (`420 nm > 305 nm`), while the
/// deduplicated centered `830 nm` shared-axis cut on `tail` stays at `305 nm`
/// (`ratio = 1.0`).
#[test]
fn off_axis_385_830_butted_step_reports_expected_estimated_contact_coverage() {
    let rep = report(PACKAGE, "flared_mixed_run_385_830_gf180mcuD");
    let cc: BTreeMap<&str, &SignoffFinding> = rep
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .map(|f| (f.item.as_str(), f))
        .collect();
    for item in ["s2: diff", "rc: diff"] {
        let f = cc
            .get(item)
            .unwrap_or_else(|| panic!("missing {item}: {cc:?}"));
        assert_eq!(f.estimate, "estimated_contact_coverage", "{item}");
        assert!(f.guideline, "{item}");
        assert!(close(f.value, 0.385), "{item}: {}", f.value);
        assert!(close(f.limit, 0.305), "{item}: {}", f.limit);
        assert!(f.ratio > 1.0, "{item}: {}", f.ratio);
    }
    let tail = cc["tail: diff"];
    assert_eq!(tail.estimate, "estimated_contact_coverage");
    assert!(close(tail.value, 0.305), "tail: {}", tail.value);
    assert!(close(tail.ratio, 1.0), "tail: {}", tail.ratio);
    for item in ["s1: diff", "ra: diff", "rb: diff", "vss: diff"] {
        let f = cc[item];
        assert!(f.ratio <= 1.0, "{item}: {} / {}", f.value, f.limit);
    }

    // Matching unchanged straight 420 ~ 830 nm butted step baseline (`420 nm`).
    let straight = widest("straight_420_830_butted");
    assert!(
        close(straight["step_420_830: diff"], 0.42),
        "{:?}",
        straight
    );
}
