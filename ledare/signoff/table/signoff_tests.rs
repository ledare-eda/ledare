// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lines of the sign-off report's hazards and of the hazards that the
//! PDK answers unchecked, ported from table_test.py's cases of them, on
//! reports made up for them, against each PDK's answers of the table's set.
//! A case of table_test.py's that calls `signoff_line` holds its line as
//! that makes it; one that reads `lines`, as the hazard loop takes it: a
//! guideline's through `as_guideline`, then `Slot::line`.

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Entry, Taken};
use report_rust_proto::ledare::{
    SignoffError, SignoffFinding, SignoffReport, StatedMatchedCuts, StatedSingleCuts,
};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, Basis, Family, HeldEstimate, Rating, held_estimate, resting, sentence::Of as Says,
};
use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};

use super::*;
use crate::arguments::{Block, Estimate};
use crate::inputs::ProcessInputs;
use crate::lines::{Composed, Slot, as_guideline, slots};
use crate::pool_shared::testing::{
    configured, entry, figure_checks_from_pdks, pdk_list, signoff_tool, signoff_unchecked,
    unfinishing_from_pdks,
};

/// A hazard's answer on `pdk`: how it answers, its source, whether it is a
/// guideline, and its reason where it is unchecked: of the sign-off tool's
/// configuration, filled, of a hazard that the sign-off program checks, and
/// else of the PDK's list, of an entry that it lists unimplemented.
fn answer(pdk: &str, hazard: &str) -> (String, String, bool, String) {
    let config = signoff_tool(pdk);
    if let Some(found) = signoff_configs::signoff_answer(&config, hazard) {
        let reason = signoff_unchecked(&config, hazard);
        let how = match (&reason, found.answered) {
            (Some(_), _) => "unchecked",
            (None, true) => "limits",
            (None, false) => "",
        };
        return (
            how.to_string(),
            found.source.to_string(),
            found.guideline,
            reason.unwrap_or_default(),
        );
    }
    match entry(pdk, hazard).kind {
        Some(list_rust_proto::ledare::check_entry::Kind::Unimplemented(unimplemented)) => (
            "unchecked".to_string(),
            String::new(),
            false,
            unimplemented.reason.clone(),
        ),
        other => panic!("{pdk}'s {hazard}: {other:?}"),
    }
}

/// What a block lists, `<check>|<item>|<at_most>|<why>` (`_listed`), with
/// what it takes of the estimates and whether it draws from a diagram.
fn listed(known: &[&str], diagram: bool, taken: Taken) -> Listed {
    let mut found = Listed {
        unfinishing: unfinishing_from_pdks(),
        figure_checks: figure_checks_from_pdks(),
        diagram,
        taken,
        ..Listed::default()
    };
    for line in known {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        let [check, item, at_most, why] = parts[..] else {
            panic!("{line}");
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().expect("a float")),
        };
        let mut entries = found.listed_entries.get(check).cloned().unwrap_or_default();
        entries.set(item, entry);
        found.listed_entries.set(check, entries);
    }
    found
}

/// A report of `pdk` whose checks of `checked` ran.
fn report(pdk: &str, checked: &[&str]) -> SignoffReport {
    SignoffReport {
        cell: "toy".into(),
        pdk: pdk.into(),
        checked: checked.iter().map(|s| s.to_string()).collect(),
        ..SignoffReport::default()
    }
}

/// The estimates of the sign-off checks' reader, as the build's arguments
/// give sky130A's and gf180mcuD's.
fn block() -> Block {
    let estimate = |name: &str, pdks: &[&str], answers: &str, unit: &str| Estimate {
        name: name.into(),
        pdks: pdks.iter().map(|s| s.to_string()).collect(),
        answers: answers.into(),
        unit: unit.into(),
    };
    Block {
        estimates: vec![
            estimate(
                "estimated_mos_capacitor_area",
                &["gf180mcuD", "sky130A"],
                "mos_capacitor_area",
                "um^2",
            ),
            estimate(
                "estimated_speed_critical_fanout",
                &["sky130A"],
                "speed_critical_fanout",
                "devices",
            ),
            estimate("estimated_tap_contacts", &["sky130A"], "tap_contacts", "%"),
            estimate("estimated_well_bias", &["sky130A"], "well_bias", ""),
        ],
        readers: vec![(
            "signoff".into(),
            [
                "well_bias",
                "tap_contacts",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        )],
        ..Block::default()
    }
}

/// The part of the exceptions file that lists each item of `hazard` on
/// `pdk`, by the basis that the PDK's list gives it, as the dispatcher
/// reads it (`lines::slots`).
fn sections(pdk: &str, hazard: &str) -> impl Fn(&str) -> Section {
    let listed = entry(pdk, hazard);
    move |item| Section::listed(&listed, item)
}

/// `hazard`'s line on `pdk` of `found`, by what `known` lists.
fn line_of(pdk: &str, hazard: &str, found: &SignoffReport, listed: &Listed) -> Line {
    let (_, source, guideline, _) = answer(pdk, hazard);
    signoff_line(
        hazard,
        &source,
        guideline,
        &sections(pdk, hazard),
        found,
        listed,
        &block(),
    )
    .expect("a line")
}

fn finding(hazard: &str, item: &str, value: f64, limit: f64, unit: &str) -> SignoffFinding {
    SignoffFinding {
        hazard: hazard.into(),
        item: item.into(),
        value,
        limit,
        ratio: value / limit,
        unit: unit.into(),
        ..SignoffFinding::default()
    }
}

/// The matched cuts' check finds the nearest item where none falls short,
/// so no finding means no matched device, which its line says; another
/// check's says that none falls short
/// (`test_matched_cuts_without_a_matched_device_say_so`).
#[test]
fn matched_cuts_without_a_matched_device_say_so() {
    let none = line_of(
        "gf180mcuD",
        "matched_cuts",
        &report("gf180mcuD", &["matched_cuts"]),
        &listed(&[], false, Taken::default()),
    );
    assert_eq!(
        (none.result.as_str(), none.rating.as_known()),
        ("No matched devices", Some(Rating::OK))
    );
    let cuts = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &report("gf180mcuD", &["redundant_cuts"]),
        &listed(&[], false, Taken::default()),
    );
    assert_eq!(cuts.result, "None falls short");
    assert_eq!(cuts.family.as_known(), Some(Family::SIGNOFF));
    assert_eq!(cuts.key, "redundant_cuts");
}

/// A block that states its matched devices' least enclosures declines the
/// matched cuts' guideline there: its line is Not OK, and accepts each
/// statement's cuts that fall short, how many of how many devices, with
/// its reason, a placed block's with its path; beside a finding of the
/// others' cuts, after it
/// (`test_matched_cuts_that_a_block_declines_read_accepted`).
#[test]
fn matched_cuts_that_a_block_declines_read_accepted() {
    let mut found = report("sky130A", &["matched_cuts"]);
    found.stated_matched_cuts = vec![
        StatedMatchedCuts {
            devices: vec!["M1".into(), "M2".into()],
            cuts: 12,
            why: "a test's".into(),
            ..StatedMatchedCuts::default()
        },
        StatedMatchedCuts {
            path: "X1".into(),
            devices: vec!["X1/M1".into(), "X1/M2".into()],
            cuts: 4,
            why: "a child's".into(),
            ..StatedMatchedCuts::default()
        },
    ];
    let accepts = "Accepts no_matched_enclosures (12 cuts of 2 devices): a test's. \
                   Accepts no_matched_enclosures of X1 (4 cuts of 2 devices): a child's";
    let none = listed(&[], false, Taken::default());
    let alone = line_of("sky130A", "matched_cuts", &found, &none);
    assert_eq!(
        (alone.result.as_str(), alone.rating.as_known()),
        (accepts, Some(Rating::NOT_OK))
    );
    assert!(problems(&alone).is_empty());
    found.findings.push(SignoffFinding {
        ratio: 1.0,
        at_least: true,
        may_equal: true,
        ..finding("matched_cuts", "M3: mcon", 0.12, 0.12, "um")
    });
    let beside = line_of("sky130A", "matched_cuts", &found, &none);
    assert_eq!(beside.rating.as_known(), Some(Rating::NOT_OK));
    assert!(beside.result.ends_with(accepts), "{}", beside.result);
    assert!(problems(&beside).is_empty());
}

/// The MOS capacitors' line, by its title: where the circuit has no MOSFET
/// wired as a capacitor, its finding is none, which it says; and their gate
/// area against Ledare's figure in µm², by its one item
/// (`test_the_mos_capacitors_line_names_their_area`).
#[test]
fn the_mos_capacitors_line_names_their_area() {
    let mut found = report("gf180mcuD", &["mos_capacitor_area"]);
    let none = line_of(
        "gf180mcuD",
        "mos_capacitor_area",
        &found,
        &listed(&[], false, Taken::default()),
    );
    assert_eq!(
        (
            none.check.as_str(),
            none.result.as_str(),
            none.rating.as_known()
        ),
        (
            "MOS capacitors' gate area",
            "No MOSFET wired as a capacitor",
            Some(Rating::OK)
        )
    );
    found.findings.push(SignoffFinding {
        ratio: 1.1,
        ..finding(
            "mos_capacitor_area",
            "MOS capacitors",
            11_000.0,
            10_000.0,
            "um^2",
        )
    });
    let known = ["mos_capacitor_area|MOS capacitors|1.2|a test's"];
    let short = line_of(
        "gf180mcuD",
        "mos_capacitor_area",
        &found,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(short.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        short
            .result
            .contains("Worst 1.1 of 10000 µm², `MOS capacitors`"),
        "{}",
        short.result
    );
    assert!(problems(&short).is_empty());
}

/// The speed-critical fanout's line, by its title: where the block states
/// no net speed-critical, OK, which it says; a stated net within the figure
/// is OK too, by its ratio; one over it Not OK, failing where the block
/// doesn't decline it and, declined, with the block's reason. In the
/// Guidelines part, by the hazard loop's step
/// (`test_the_speed_critical_fanout_line_names_each_stated_net`).
#[test]
fn the_speed_critical_fanout_line_names_each_stated_net() {
    let found = report("gf180mcuD", &["speed_critical_fanout"]);
    let none_listed = listed(&[], false, Taken::default());
    let none = line_of("gf180mcuD", "speed_critical_fanout", &found, &none_listed);
    assert_eq!(
        (
            none.check.as_str(),
            none.result.as_str(),
            none.rating.as_known()
        ),
        (
            "Speed-critical fanout",
            "No net stated speed-critical",
            Some(Rating::OK)
        )
    );
    assert!(
        none.by.contains("GF180MCU design manual, 14.1.4.1 c"),
        "{}",
        none.by
    );
    let stated = |count: f64| {
        let mut report = found.clone();
        report.findings.push(SignoffFinding {
            guideline: true,
            ..finding("speed_critical_fanout", "clk", count, 10.0, "devices")
        });
        report
    };
    let within = line_of(
        "gf180mcuD",
        "speed_critical_fanout",
        &stated(5.0),
        &none_listed,
    );
    assert_eq!(
        (within.result.as_str(), within.rating.as_known()),
        ("Worst 0.50 of 10 devices, `clk`", Some(Rating::OK))
    );
    let unlisted = line_of(
        "gf180mcuD",
        "speed_critical_fanout",
        &stated(11.0),
        &none_listed,
    );
    assert_eq!(unlisted.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        unlisted
            .result
            .contains("clk: 11.000 devices, 1.10 of 10 devices"),
        "{}",
        unlisted.result
    );
    let known = ["speed_critical_fanout|clk|1.1|a test's decline"];
    let declined = line_of(
        "gf180mcuD",
        "speed_critical_fanout",
        &stated(11.0),
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(declined.rating.as_known(), Some(Rating::NOT_OK));
    assert!(declined.result.contains("Worst 1.1 of 10 devices, `clk`"));
    assert!(declined.result.contains("a test's decline"));
}

/// The guard rings' line, by its title and its rules: OK where no stated
/// ring falls short; Not OK where a ring has room beside it, failing where
/// the block doesn't decline it and, declined, with the block's reason;
/// sky130A answers it unchecked
/// (`test_the_guard_rings_line_is_rated_by_its_rings_findings`).
#[test]
fn the_guard_rings_line_is_rated_by_its_rings_findings() {
    let found = report("gf180mcuD", &["guard_rings"]);
    let none_listed = listed(&[], false, Taken::default());
    let none = line_of("gf180mcuD", "guard_rings", &found, &none_listed);
    assert_eq!(
        (
            none.check.as_str(),
            none.result.as_str(),
            none.rating.as_known()
        ),
        ("Guard rings", "None falls short", Some(Rating::OK))
    );
    assert!(none.by.contains("14.3.4 items 4 and 5"), "{}", none.by);
    let mut room = found.clone();
    room.findings.push(SignoffFinding {
        hazard: "guard_rings".into(),
        item: "guard: top room".into(),
        guideline: true,
        context: "the cell leaves room within its top side".into(),
        ..SignoffFinding::default()
    });
    let unlisted = line_of("gf180mcuD", "guard_rings", &room, &none_listed);
    assert_eq!(unlisted.rating.as_known(), Some(Rating::NOT_OK));
    assert!(unlisted.result.contains("guard: top room"));
    let known = ["guard_rings|guard: top room||a test's decline"];
    let declined = line_of(
        "gf180mcuD",
        "guard_rings",
        &room,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(declined.rating.as_known(), Some(Rating::NOT_OK));
    assert!(declined.result.contains("a test's decline"));
    assert_eq!(answer("sky130A", "guard_rings").0, "unchecked");
}

/// Single cuts stated with `why` on `pdk`'s report, each listed by its count.
fn single_cuts(stated: Vec<StatedSingleCuts>) -> SignoffReport {
    SignoffReport {
        stated,
        ..report("gf180mcuD", &["redundant_cuts"])
    }
}

/// A statement of `cuts` single cuts of `item`, each a via's cut of its
/// own, side by side along x.
fn cut(item: &str, cuts: i32, why: &str, at: &[&str]) -> StatedSingleCuts {
    StatedSingleCuts {
        item: item.into(),
        cuts,
        why: why.into(),
        at: at.iter().map(|s| s.to_string()).collect(),
        singles: (0..i64::from(cuts)).map(|i| square(1000 * i, 0)).collect(),
        ..StatedSingleCuts::default()
    }
}

/// A cut 260 nm square at (`x0`, `y0`).
fn square(x0: i64, y0: i64) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0,
        y0,
        x1: x0 + 260,
        y1: y0 + 260,
        ..Default::default()
    }
}

/// Each statement listed at its count, as a block declines it.
fn listing_each(found: &SignoffReport) -> Vec<String> {
    found
        .stated
        .iter()
        .map(|s| format!("redundant_cuts|{}|{}|{}", s.item, s.cuts, s.why))
        .collect()
}

/// A single cut on a net that the block states keeps single cuts is a
/// connection by one cut that the block accepts, with its reason: Not OK,
/// its result saying what it accepts, each item with how many single cuts
/// it has, a sentence a reason
/// (`test_stated_single_cuts_are_accepted_shortfalls`).
#[test]
fn stated_single_cuts_are_accepted_shortfalls() {
    let found = single_cuts(vec![
        cut("vdd: via2", 2, "room", &[]),
        cut("out: via1", 1, "coupling", &[]),
        cut("vdd: via1", 3, "room", &[]),
    ]);
    let known = listing_each(&found);
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    let cuts = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(
        cuts.result,
        "Every other connection holds two cuts. Accepts `out: via1` (1): coupling. Accepts \
         `vdd: via1` (3) and `vdd: via2` (2): room"
    );
    assert_eq!(cuts.rating.as_known(), Some(Rating::NOT_OK));
    assert!(problems(&cuts).is_empty());
    assert_eq!(cuts.items.len(), 3);
}

/// A block on a stick diagram states its single cuts there without a
/// reason, which its exceptions file's entry for each item gives: the line
/// gives the entries' reasons, a sentence each, never the statement's. A
/// block on a picture keeps its statement's
/// (`test_a_diagrams_single_cuts_take_their_reasons_from_the_exceptions_file`).
#[test]
fn a_diagrams_single_cuts_take_their_reasons_from_the_exceptions_file() {
    let given = "the block's stick diagram states it; the block's exceptions file gives the reason";
    let found = single_cuts(vec![
        cut("d: via1", 1, given, &[]),
        cut("s: via1", 2, given, &[]),
        cut("d: contact", 1, given, &[]),
    ]);
    let known = [
        "redundant_cuts|d: contact|1|narrow",
        "redundant_cuts|d: via1|1|narrow",
        "redundant_cuts|s: via1|2|the rail's landing",
    ];
    for (diagram, result) in [
        (
            true,
            "Every other connection holds two cuts. Accepts `d: contact` (1) and `d: via1` \
             (1): narrow. Accepts `s: via1` (2): the rail's landing"
                .to_string(),
        ),
        (
            false,
            format!(
                "Every other connection holds two cuts. Accepts `d: contact` (1), `d: via1` \
                 (1) and `s: via1` (2): {given}"
            ),
        ),
    ] {
        let cuts = line_of(
            "gf180mcuD",
            "redundant_cuts",
            &found,
            &listed(&known, diagram, Taken::default()),
        );
        assert_eq!(cuts.result, result, "diagram {diagram}");
        assert_eq!(cuts.rating.as_known(), Some(Rating::NOT_OK));
        assert!(problems(&cuts).is_empty());
    }
}

/// Single cuts that a statement accepts at the vias that it names: each
/// item with how many and its vias, a sentence a reason
/// (`test_single_cuts_stated_at_vias_name_each_via`).
#[test]
fn single_cuts_stated_at_vias_name_each_via() {
    let found = single_cuts(vec![
        cut("f1: via1", 2, "pins", &["via.E.f1", "via.W.f1"]),
        cut("f1: via2", 1, "contradict", &["via.E.f1+1"]),
        cut("vss: mcon", 2, "room", &[]),
    ]);
    let known = listing_each(&found);
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    let cuts = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(
        cuts.result,
        "Every other connection holds two cuts. Accepts `f1: via1` (2, at `via.E.f1` and \
         `via.W.f1`): pins. Accepts `f1: via2` (1, at `via.E.f1+1`): contradict. Accepts \
         `vss: mcon` (2): room"
    );
    assert_eq!(cuts.rating.as_known(), Some(Rating::NOT_OK));
    assert!(problems(&cuts).is_empty());
}

/// A redundant cut's finding, a single cut that no statement covers, is
/// accepted by nothing, whatever entry lists its item, as the judge fails
/// it: its item names no acceptance and no pin, so that a view counts it
/// among the failures; the item's stated cuts keep the entry's exact pin.
#[test]
fn a_listed_unstated_single_cut_is_accepted_by_nothing() {
    let mut found = single_cuts(vec![cut("vdd: via1", 1, "room", &[])]);
    found.findings.push(SignoffFinding {
        hazard: "redundant_cuts".into(),
        item: "vdd: via1".into(),
        x_um: Some(0.5),
        y_um: Some(0.5),
        context: "a connection by one via1, between m1 and m2".into(),
        ..SignoffFinding::default()
    });
    let cuts = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(
            &["redundant_cuts|vdd: via1|1|room"],
            false,
            Taken::default(),
        ),
    );
    let finding = cuts
        .items
        .iter()
        .find(|i| i.role == FINDING)
        .expect("the finding's item");
    assert_eq!(
        (
            finding.accepted.as_str(),
            finding.accepted_by.as_str(),
            finding.at_most
        ),
        ("", "", None)
    );
    let stated = cuts
        .items
        .iter()
        .find(|i| i.role == STATEMENT)
        .expect("the stated cuts' item");
    assert_eq!(stated.accepted_by, SINGLE_CUTS);
    assert_eq!(stated.at_most, Some(1.0));
    assert_eq!(cuts.rating.as_known(), Some(Rating::NOT_OK));
}

/// A stated single cut needs a decline that pins its count, which names
/// its reason and leaves the entry to the sign-off judge's paste
/// (`test_stated_single_cut_count_requires_a_guideline_pin`).
#[test]
fn stated_single_cut_count_requires_a_guideline_pin() {
    let found = single_cuts(vec![cut("vdd: via1", 2, "room", &[])]);
    let unlisted = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&[], false, Taken::default()),
    );
    assert!(
        unlisted.result.contains(
            "vdd: via1 has 2 stated single cuts, which guideline_declines doesn't decline on \
             gf180mcuD: room; decline them with that count in the target's exceptions file, as \
             the sign-off judge's guideline_decline entry to paste does"
        ),
        "{}",
        unlisted.result
    );
    let changed = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(
            &["redundant_cuts|vdd: via1|1|room"],
            false,
            Taken::default(),
        ),
    );
    assert!(
        changed
            .result
            .contains("not the 1 that its guideline_decline pins"),
        "{}",
        changed.result
    );
}

/// A figure that is the least that a value may be, GF180MCU's LU.7: the
/// worst value's ratio to it, below 1 where it falls short, and the items
/// at it (`test_a_least_reads_as_the_value_s_ratio_to_it`).
#[test]
fn a_least_reads_as_the_value_s_ratio_to_it() {
    let line = |values: &[(&str, f64)], known: &[&str]| {
        let mut found = report("gf180mcuD", &["tap_contacts"]);
        found.findings = values
            .iter()
            .map(|&(item, value)| SignoffFinding {
                ratio: 3.0 / value,
                at_least: true,
                ..finding("tap_contacts", item, value, 3.0, "%")
            })
            .collect();
        line_of(
            "gf180mcuD",
            "tap_contacts",
            &found,
            &listed(known, false, Taken::default()),
        )
    };
    let within = line(&[("substrate", 4.1)], &[]);
    assert_eq!(
        (within.result.as_str(), within.rating.as_known()),
        ("Worst 1.4 of at least 3 %, `substrate`", Some(Rating::OK))
    );
    let short = line(&[("n-well of M7", 2.69), ("substrate", 2.69)], &[]);
    assert_eq!(short.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        short
            .result
            .starts_with("Fails: tap_contacts: n-well of M7: 2.690 %, 0.90 of at least 3 %"),
        "{}",
        short.result
    );
    // At the figure exactly, it falls short: LU.7 asks for more than 3 %.
    let at = line(&[("substrate", 3.0)], &[]);
    assert!(at.result.starts_with("Fails: tap_contacts: substrate"));
    // A listed least's bound reads in its terms: the value's least ratio to
    // the figure that the block accepts, 1 / at_most.
    let listed_least = line(
        &[("n-well of M7", 2.69)],
        &["tap_contacts|n-well of M7|1.12|a test's"],
    );
    assert_eq!(
        (listed_least.result.as_str(), listed_least.rating.as_known()),
        (
            "Worst 0.90 of at least 3 %, `n-well of M7`. Accepts `n-well of M7` (at least 0.89 \
             of the figure): a test's",
            Some(Rating::NOT_OK)
        )
    );
    assert!(problems(&listed_least).is_empty());
    // Two items of different least figures read their figures, without "at
    // least " (MR 3's review).
    let mut found = report("gf180mcuD", &["tap_contacts"]);
    found.findings = [("a", 3.3, 3.0), ("b", 4.4, 4.0)]
        .iter()
        .map(|&(item, value, limit)| SignoffFinding {
            ratio: limit / value,
            at_least: true,
            ..finding("tap_contacts", item, value, limit, "%")
        })
        .collect();
    let two = line_of(
        "gf180mcuD",
        "tap_contacts",
        &found,
        &listed(&[], false, Taken::default()),
    );
    assert_eq!(two.result, "Worst 1.1 of their figures, `a` and `b`");
}

/// The toy block's sign-off report on sky130A where Ledare's estimates fill
/// what sky130A leaves out: its bodies on its rails and its regions' tap
/// contacts against them, all within (`_estimated_reports`' signoff), each
/// estimate's words as its library gives them.
fn estimated_report() -> SignoffReport {
    let mut found = report(
        "sky130A",
        &[
            "tap_distance",
            "well_bias",
            "tap_contacts",
            "contact_coverage",
            "redundant_cuts",
            "matched_cuts",
            "device_sizes",
            "mos_capacitor_area",
            "speed_critical_fanout",
            "routing_over_resistors",
        ],
    );
    found.findings = vec![
        SignoffFinding {
            ratio: 0.3167,
            ..finding("tap_distance", "M3", 4.75, 15.0, "um")
        },
        SignoffFinding {
            ratio: 0.15,
            ..finding("contact_coverage", "vss: li", 1.5, 10.0, "squares")
        },
    ];
    for (item, value) in [("n-well of M2", 9.6), ("substrate", 19.3)] {
        found.findings.push(SignoffFinding {
            ratio: 3.0 / value,
            at_least: true,
            source: "GF180MCU design manual, 14.3.1 (LU.7)".into(),
            guideline: true,
            estimate: "estimated_tap_contacts".into(),
            ..finding("tap_contacts", item, value, 3.0, "%")
        });
    }
    let figure =
        |hazard: &str, estimate: &str, source: &str, missing: &str, held: i32| EstimatedFigure {
            hazard: hazard.into(),
            estimate: estimate.into(),
            firmness: "Ledare's rough estimate".into(),
            basis: "another PDK's rule".into(),
            source: source.into(),
            missing: missing.into(),
            held,
            ..EstimatedFigure::default()
        };
    found.estimated = vec![
        figure(
            "well_bias",
            "estimated_well_bias",
            "GF180MCU's LU.9 and LU.10",
            "SkyWater's latch-up rules are under NDA (known_issues, \"Latchup and soft design \
             rules\")",
            4,
        ),
        figure(
            "tap_contacts",
            "estimated_tap_contacts",
            "GF180MCU's LU.7",
            "SkyWater's latch-up rules are under NDA",
            2,
        ),
        figure(
            "mos_capacitor_area",
            "estimated_mos_capacitor_area",
            "GF180MCU's MOS capacitor area",
            "SkyWater gives none",
            0,
        ),
        figure(
            "speed_critical_fanout",
            "estimated_speed_critical_fanout",
            "GF180MCU's 14.1.4.1 c",
            "SkyWater gives none",
            0,
        ),
    ];
    found
}

/// What the block takes: its declines, `<estimate>|<why>`, and its own
/// figures, `<estimate>|<why>|<figure>`, of an estimate of one figure.
fn taking(declined: &[&str], overridden: &[(&str, &str, f64)]) -> Taken {
    let mut taken = Taken::default();
    for decline in declined {
        let (name, why) = decline.split_once('|').expect("a decline");
        taken.declined.set(name, why.to_string());
    }
    for &(name, why, figure) in overridden {
        taken.overridden.set(name, why.to_string());
        let mut figures = Dict::new();
        figures.set("", figure);
        taken.figures.set(name, figures);
    }
    taken
}

/// `hazard`'s line on sky130A, as the hazard loop takes it (table.py's
/// `lines`): a guideline's basis and purposes, and its Not OK Not followed.
fn estimated_line(hazard: &str, found: &SignoffReport, taken: Taken) -> Line {
    let line = line_of("sky130A", hazard, found, &listed(&[], false, taken));
    let line = if answer("sky130A", hazard).2 {
        as_guideline(&entry("sky130A", hazard), &signoff_tool("sky130A"), line)
            .expect("a guideline's")
    } else {
        line
    };
    Slot::line(line).listed().cloned().expect("listed")
}

/// A hazard that sky130A answers unchecked and Ledare estimates is listed
/// and rated by its check, against the estimate, which checked it, with
/// why the PDK has none (`EstimatesTest.test_each_is_rated_against_ledares_
/// estimate`, its sign-off hazards).
#[test]
fn each_is_rated_against_ledares_estimate() {
    let found = estimated_report();
    let well = estimated_line("well_bias", &found, Taken::default());
    assert_eq!(
        (
            well.check.as_str(),
            well.by.as_str(),
            well.result.as_str(),
            well.rating.as_known(),
            well.resting.as_str(),
            well.basis.as_known()
        ),
        (
            "Well bias",
            "The PDK package's rough estimate, from another PDK's rule, GF180MCU's LU.9 and LU.10, \
             as SkyWater's latch-up rules are under NDA (known_issues, \"Latchup and soft design \
             rules\"); for reliability",
            "None falls short",
            Some(Rating::OK),
            "against the PDK package's rough estimate",
            Some(Basis::GUIDELINE)
        )
    );
    assert_eq!(well.checked_by.estimates.len(), 1);
    let taps = estimated_line("tap_contacts", &found, Taken::default());
    assert_eq!(taps.result, "Worst 3.2 of at least 3 %, `n-well of M2`");
    assert_eq!(taps.resting, "against the PDK package's rough estimate");
    assert!(problems(&taps).is_empty());
}

/// Declined, the line is Unchecked, with the block's reason, and what
/// checked it the estimate that it declines
/// (`EstimatesTest.test_a_declined_estimate_leaves_its_line_unchecked`,
/// its Well bias).
#[test]
fn a_declined_estimate_leaves_its_line_unchecked() {
    let well = estimated_line(
        "well_bias",
        &estimated_report(),
        taking(&["estimated_well_bias|a test's"], &[]),
    );
    assert_eq!(
        (well.result.as_str(), well.rating.as_known()),
        (
            "The PDK package's rough estimate declined, as its exceptions file lists: a test's",
            Some(Rating::UNCHECKED)
        )
    );
    assert!(
        well.by
            .starts_with("The PDK package's rough estimate, from")
    );
    assert_eq!(well.resting, "");
    assert_eq!(well.basis.as_known(), Some(Basis::GUIDELINE));
}

/// sky130A's speed-critical fanout against Ledare's estimate: a block that
/// states no net has nothing at risk, OK, no line against the estimate; one
/// that states a net is rated against it, and, declining it, Unchecked,
/// with the block's reason (`EstimatesTest.test_the_speed_critical_fanout_
/// against_ledare_s_estimate`).
#[test]
fn the_speed_critical_fanout_against_ledare_s_estimate() {
    let line = estimated_line(
        "speed_critical_fanout",
        &estimated_report(),
        Taken::default(),
    );
    assert_eq!(
        (
            line.result.as_str(),
            line.rating.as_known(),
            line.resting.as_str()
        ),
        ("No net stated speed-critical", Some(Rating::OK), "")
    );
    assert_eq!(line.basis.as_known(), Some(Basis::GUIDELINE));
    assert!(line.by.ends_with("; for reliability"), "{}", line.by);
    assert!(
        line.by
            .starts_with("The PDK package's rough estimate, from"),
        "{}",
        line.by
    );
    let mut found = estimated_report();
    found.findings.push(SignoffFinding {
        ratio: 0.5,
        guideline: true,
        estimate: "estimated_speed_critical_fanout".into(),
        ..finding("speed_critical_fanout", "clk", 5.0, 10.0, "devices")
    });
    for e in &mut found.estimated {
        if e.hazard == "speed_critical_fanout" {
            e.held = 1;
        }
    }
    let line = estimated_line("speed_critical_fanout", &found, Taken::default());
    assert_eq!(
        (
            line.result.as_str(),
            line.rating.as_known(),
            line.resting.as_str()
        ),
        (
            "Worst 0.50 of 10 devices, `clk`",
            Some(Rating::OK),
            "against the PDK package's rough estimate"
        )
    );
    let line = estimated_line(
        "speed_critical_fanout",
        &found,
        taking(&["estimated_speed_critical_fanout|a test's"], &[]),
    );
    assert_eq!(
        (line.result.as_str(), line.rating.as_known()),
        (
            "The PDK package's rough estimate declined, as its exceptions file lists: a test's",
            Some(Rating::UNCHECKED)
        )
    );
}

/// Overridden, the line is rated against the block's figure, which it
/// gives with the estimate's and the reason (`EstimatesTest.test_an_
/// overridden_estimate_is_the_blocks_own_figure`, its Tap contacts).
#[test]
fn an_overridden_estimate_is_the_blocks_own_figure() {
    let line = estimated_line(
        "tap_contacts",
        &estimated_report(),
        taking(&[], &[("estimated_tap_contacts", "a test's", 5.0)]),
    );
    assert_eq!(
        line.resting,
        "against the block's own figure, in place of the PDK package's estimate"
    );
    assert_eq!(
        line.result,
        "Worst 1.9 of at least 5 %, `n-well of M2`. Its exceptions file gives 5 % in place of \
         the PDK package's rough estimate, 3 %: a test's"
    );
    assert!(line.by.starts_with("The block's own figure, in place of"));
    assert!(problems(&line).is_empty());
}

/// A check that couldn't measure the cell fails its line, which names the
/// estimate that it would have held, not the source of the estimate's
/// basis (`EstimatesTest.test_an_errored_check_names_its_estimate`).
#[test]
fn an_errored_check_names_its_estimate() {
    let mut found = estimated_report();
    found.findings.retain(|f| f.hazard != "tap_contacts");
    found.checked.retain(|c| c != "tap_contacts");
    found.errors.push(SignoffError {
        hazard: "tap_contacts".into(),
        reason: "a test's fingers".into(),
        ..SignoffError::default()
    });
    for e in &mut found.estimated {
        if e.hazard == "tap_contacts" {
            e.held = 0;
        }
    }
    let line = estimated_line("tap_contacts", &found, Taken::default());
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(line.result.contains("a test's fingers"), "{}", line.result);
    assert!(
        line.by
            .starts_with("The PDK package's rough estimate, from"),
        "{}",
        line.by
    );
}

/// A decline of an estimate that the check held nothing to, or an
/// override of its own figure, fails the line (`EstimatesTest.test_a_
/// decline_of_what_nothing_rests_on_fails`).
#[test]
fn a_decline_of_what_nothing_rests_on_fails() {
    let mut found = estimated_report();
    for e in &mut found.estimated {
        if e.hazard == "well_bias" {
            e.held = 0;
        }
    }
    let line = estimated_line(
        "well_bias",
        &found,
        taking(&["estimated_well_bias|why"], &[]),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        line.result.contains("held nothing in the block to it"),
        "{}",
        line.result
    );
    let line = estimated_line(
        "tap_contacts",
        &estimated_report(),
        taking(&[], &[("estimated_tap_contacts", "why", 3.0)]),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(line.result.contains("own figure, 3 %"), "{}", line.result);
}

/// Where table.py raises, the line is refused in Python's words: a block's
/// own figure of nought that a value is divided by, and a ratio of a NaN.
#[test]
fn what_table_py_raises_is_refused() {
    let found = estimated_report();
    let taken = taking(&[], &[("estimated_tap_contacts", "why", 0.0)]);
    let mut nought = found.clone();
    for f in &mut nought.findings {
        if f.hazard == "tap_contacts" {
            f.at_least = false;
        }
    }
    assert_eq!(
        signoff_line(
            "tap_contacts",
            "",
            false,
            &|_| Section::of(false),
            &nought,
            &listed(&[], false, taken),
            &block()
        ),
        Err("float division by zero".to_string())
    );
    let mut nan = report("gf180mcuD", &["tap_contacts"]);
    nan.findings.push(SignoffFinding {
        at_least: true,
        ..finding("tap_contacts", "substrate", f64::NAN, 3.0, "%")
    });
    assert_eq!(
        signoff_line(
            "tap_contacts",
            "",
            false,
            &|_| Section::of(false),
            &nan,
            &listed(&[], false, Taken::default()),
            &block()
        ),
        Err("cannot convert float NaN to integer".to_string())
    );
}

/// The dispatcher's places of the family: a rule's hazard ported, its line
/// the family's; a hazard that the PDK answers unchecked and no block
/// lists Unlisted; a guideline's line made one by the hazard loop; and a
/// check of the pool's answered unchecked, Unlisted where its own family's
/// line (MR 12's) doesn't fail.
#[test]
fn the_family_s_slots() {
    let mut on = configured(
        "gf180mcuD",
        ProcessInputs {
            pdk: "gf180mcuD".into(),
            list: pdk_list("gf180mcuD"),
            ..ProcessInputs::default()
        },
    );
    let reports = &mut on.reports;
    reports.drc = Some(Default::default());
    reports.lvs = Some(Default::default());
    reports.matching = Some(Default::default());
    reports.symmetry = Some(Default::default());
    reports.signoff = Some(report("gf180mcuD", &["tap_distance", "well_bias"]));
    reports.voltages = Some(Default::default());
    reports.high_voltage_wells = Some(Default::default());
    reports.electromigration = Some(Default::default());
    reports.resistor_currents = Some(Default::default());
    reports.preferred_resistor_currents = Some(Default::default());
    reports.poly_currents = Some(Default::default());
    reports.narrow_poly = Some(Default::default());
    reports.hot_carriers = Some(Default::default());
    reports.diode_bias = Some(Default::default());
    // A circuit of an empty top, which has nothing that a spec-held
    // guideline is of (MR 9's lines read it).
    reports.circuit = Some(circuit_rust_proto::ledare::Package {
        modules: vec![circuit_rust_proto::ledare::Module {
            name: "top".into(),
            ..Default::default()
        }],
        top: "top".into(),
        ..Default::default()
    });
    // A spec's report before and after layout, of one expectation met, as
    // a block with a spec has them (MR 8's spec line reads them).
    for (netlist, run) in [
        (Netlist::SCHEMATIC, &mut reports.spec),
        (Netlist::EXTRACTED, &mut reports.postlayout),
    ] {
        run.push(SpecReport {
            netlist: netlist.into(),
            measurements: vec![measurement_rust_proto::ledare::Measurement {
                test: "test_delay".into(),
                label: "delay".into(),
                passed: true,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let found = slots(
        &Block {
            layout: true,
            spec: true,
            ..Block::default()
        },
        &on,
    )
    .expect("slots");
    let slot = |key: &str| {
        found
            .iter()
            .find(|slot| slot.key == key)
            .unwrap_or_else(|| panic!("{key}"))
    };
    let tap = slot("tap_distance").listed().expect("ported");
    assert_eq!(
        (
            tap.check.as_str(),
            tap.result.as_str(),
            tap.family.as_known()
        ),
        ("Tap distance", "None falls short", Some(Family::SIGNOFF))
    );
    assert_eq!(slot("aging").composed, Composed::Unlisted);
    let well = slot("well_bias").listed().expect("ported");
    assert_eq!(well.basis.as_known(), Some(Basis::GUIDELINE));
    assert!(well.by.ends_with("; for reliability"), "{}", well.by);
    assert_eq!(slot("high_voltage_wells").composed, Composed::Unlisted);
}

/// Each mutation of a composed line's structure that leaves its words is a
/// problem of `problems`, named by `problem`.
fn caught(line: &Line, problem: &str, mutate: impl Fn(&mut Line)) {
    assert_eq!(problems(line), Vec::<String>::new(), "{line:?}");
    let mut changed = line.clone();
    mutate(&mut changed);
    let words = (&changed.check, &changed.by, &changed.result);
    assert_eq!(words, (&line.check, &line.by, &line.result), "{problem}");
    let found = problems(&changed);
    assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
}

/// A finding of a rule, which states no figure, by `hazard` of `item`, of
/// `devices` and `nets`.
fn of_rule(hazard: &str, item: &str, devices: &[&str], nets: &[&str]) -> SignoffFinding {
    SignoffFinding {
        hazard: hazard.into(),
        item: item.into(),
        devices: devices.iter().map(|s| s.to_string()).collect(),
        nets: nets.iter().map(|s| s.to_string()).collect(),
        ..SignoffFinding::default()
    }
}

/// A finding's devices, nets and point are one place of its item, as the
/// report gives them, which a view lights and marks together; one with
/// none of them has none. The gate holds the place's shape, and of each
/// hazard what its check names, from the item, its value or its detail.
#[test]
fn a_finding_s_place_is_its_devices_nets_and_point() {
    let mut found = report("gf180mcuD", &["well_bias"]);
    found.findings = vec![
        of_rule("well_bias", "MP", &["MP"], &["tail"]),
        of_rule("well_bias", "X1/second", &[], &["X1/mid"]),
        of_rule("well_bias", "MQ", &[], &[]),
    ];
    let none = listed(&[], false, Taken::default());
    let line = line_of("gf180mcuD", "well_bias", &found, &none);
    let places: Vec<Vec<Place>> = line.items.iter().map(|i| i.places.clone()).collect();
    assert_eq!(
        places,
        [
            vec![Place {
                devices: vec!["MP".into()],
                nets: vec!["tail".into()],
                ..Place::default()
            }],
            vec![Place {
                nets: vec!["X1/mid".into()],
                ..Place::default()
            }],
            vec![],
        ]
    );
    let shape = "a finding's place isn't its devices, its nets and its point";
    let named = "a finding's devices and nets aren't what its check names";
    caught(&line, shape, |l| l.items[0].places[0].layer = "m1".into());
    caught(&line, shape, |l| l.items[0].places[0].cell = "X1".into());
    caught(&line, shape, |l| {
        l.items[1].places[0].box_nm = BoxNm {
            x1: 10,
            y1: 10,
            ..BoxNm::default()
        }
        .into()
    });
    caught(&line, shape, |l| l.items[2].places.push(Place::default()));
    caught(&line, "a finding has more than one place", |l| {
        let again = l.items[0].places[0].clone();
        l.items[0].places.push(again);
    });
    caught(
        &line,
        "a finding's place names a device or a net twice, or none by its name",
        |l| l.items[0].places[0].nets.push("tail".into()),
    );
    caught(
        &line,
        "a finding's place names a device or a net twice, or none by its name",
        |l| l.items[1].places[0].devices.push(String::new()),
    );
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["MQ".into()]
    });
    caught(&line, named, |l| l.items[0].places[0].nets.clear());
    caught(&line, named, |l| {
        l.items[1].places[0].nets.push("vdd".into())
    });

    // The point beside the device, of a source's distance to its taps, in
    // one place.
    let mut found = report("gf180mcuD", &["source_tap_distance"]);
    found.findings = vec![SignoffFinding {
        x_um: Some(2.5),
        y_um: Some(-1.0),
        devices: vec!["M3".into()],
        ..finding("source_tap_distance", "M3", 3.0, 2.0, "um")
    }];
    let line = line_of("gf180mcuD", "source_tap_distance", &found, &none);
    assert_eq!(
        line.items[0].places,
        [Place {
            devices: vec!["M3".into()],
            x_um: Some(2.5),
            y_um: Some(-1.0),
            ..Place::default()
        }]
    );
    caught(&line, named, |l| {
        l.items[0].places[0].nets = vec!["s".into()]
    });
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["M4".into()]
    });

    // A speed-critical net's devices are as many as its fanout.
    let mut found = report("gf180mcuD", &["speed_critical_fanout"]);
    found.findings = vec![SignoffFinding {
        devices: vec!["M1".into(), "X1/M2".into()],
        nets: vec!["clk".into()],
        ..finding("speed_critical_fanout", "clk", 2.0, 10.0, "devices")
    }];
    let line = line_of("gf180mcuD", "speed_critical_fanout", &found, &none);
    caught(&line, named, |l| {
        l.items[0].places[0].devices.pop();
    });
    caught(&line, named, |l| {
        l.items[0].places[0].nets.push("clk2".into())
    });

    // The MOS capacitors' as many as their detail counts.
    let mut found = report("gf180mcuD", &["mos_capacitor_area"]);
    found.findings = vec![SignoffFinding {
        context: "2 MOSFETs wired as capacitors, the largest M1, 6 um^2".into(),
        devices: vec!["M1".into(), "X1/M1".into()],
        ..finding("mos_capacitor_area", "MOS capacitors", 8.0, 10.0, "um^2")
    }];
    let line = line_of("gf180mcuD", "mos_capacitor_area", &found, &none);
    caught(&line, named, |l| {
        l.items[0].places[0].devices.push("M9".into())
    });
    // Fewer, where the detail counts a cell's dummy that it doesn't name.
    let mut fewer = line.clone();
    fewer.items[0].places[0].devices.pop();
    assert_eq!(problems(&fewer), Vec::<String>::new());
    caught(&line, named, |l| l.items[0].places[0].nets.push("a".into()));

    // A U's devices, or its nets, joined its item, with its point.
    let mut found = report("gf180mcuD", &["u_shaped_diffusion"]);
    found.findings = vec![
        SignoffFinding {
            x_um: Some(1.0),
            y_um: Some(0.5),
            value: 1.0,
            unit: "U".into(),
            ..of_rule("u_shaped_diffusion", "M7+MD7", &["M7", "MD7"], &[])
        },
        SignoffFinding {
            x_um: Some(4.0),
            y_um: Some(0.5),
            value: 1.0,
            unit: "U".into(),
            ..of_rule("u_shaped_diffusion", "vss", &[], &["vss"])
        },
    ];
    let line = line_of("gf180mcuD", "u_shaped_diffusion", &found, &none);
    assert_eq!(line.items[1].places[0].nets, ["vss"]);
    caught(&line, named, |l| l.items[0].places[0].devices.reverse());
    caught(&line, named, |l| {
        l.items[0].places[0].nets.push("vss".into())
    });
    caught(&line, named, |l| {
        l.items[1].places[0].nets = vec!["vdd".into()]
    });
    // Fewer devices than the item names, where one of them is a dummy that
    // a cell draws and the circuit doesn't have; but each a member of the
    // item, and none that it doesn't name.
    for kept in ["M7", "MD7"] {
        let mut fewer = line.clone();
        fewer.items[0].places[0].devices = vec![kept.into()];
        assert_eq!(problems(&fewer), Vec::<String>::new(), "{kept}");
    }
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["M".into()]
    });
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["M7".into(), "M9".into()]
    });

    // A device's sizes name the device, and no net.
    let mut found = report("gf180mcuD", &["device_sizes"]);
    found.findings = vec![SignoffFinding {
        devices: vec!["M3".into()],
        ..finding("device_sizes", "M3", 3.0, 2.0, "um")
    }];
    let line = line_of("gf180mcuD", "device_sizes", &found, &none);
    assert_eq!(
        line.items[0].places,
        [Place {
            devices: vec!["M3".into()],
            ..Place::default()
        }]
    );
    caught(&line, named, |l| {
        l.items[0].places[0].nets = vec!["s".into()]
    });
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["M4".into()]
    });

    // The tap distance's names its device beside its point, and no net;
    // or its point alone, where its device is a dummy that a cell draws.
    let mut found = report("gf180mcuD", &["tap_distance"]);
    found.findings = vec![
        SignoffFinding {
            x_um: Some(1.0),
            y_um: Some(1.0),
            devices: vec!["XC/M1".into()],
            ..finding("tap_distance", "XC/M1", 30.0, 20.0, "um")
        },
        SignoffFinding {
            x_um: Some(4.0),
            y_um: Some(1.0),
            ..finding("tap_distance", "dummy1", 25.0, 20.0, "um")
        },
    ];
    let line = line_of("gf180mcuD", "tap_distance", &found, &none);
    assert_eq!(
        line.items[0].places,
        [Place {
            devices: vec!["XC/M1".into()],
            x_um: Some(1.0),
            y_um: Some(1.0),
            ..Place::default()
        }]
    );
    held_to_its_device(&line, named);

    // The routing over resistors' names its resistor beside its point, and
    // no net, not those that cross it.
    let mut found = report("sky130A", &["routing_over_resistors"]);
    found.findings = vec![SignoffFinding {
        x_um: Some(2.0),
        y_um: Some(3.0),
        ..of_rule("routing_over_resistors", "X1/R1", &["X1/R1"], &[])
    }];
    let line = line_of("sky130A", "routing_over_resistors", &found, &none);
    held_to_its_device(&line, named);

    // The matched cuts' names the device of its item, before its cut's
    // layer, and no net.
    let mut found = report("sky130A", &["matched_cuts"]);
    found.findings = vec![SignoffFinding {
        ratio: 1.2,
        at_least: true,
        may_equal: true,
        x_um: Some(0.5),
        y_um: Some(0.25),
        devices: vec!["X1/M3".into()],
        ..finding("matched_cuts", "X1/M3: mcon", 0.1, 0.12, "um")
    }];
    let line = line_of("sky130A", "matched_cuts", &found, &none);
    assert_eq!(line.items[0].places[0].devices, ["X1/M3"]);
    held_to_its_device(&line, named);
    // Its item whole, the layer with it, is no device.
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["X1/M3: mcon".into()]
    });
    caught(&line, named, |l| {
        l.items[0].places[0].devices = vec!["X1".into()]
    });

    // Another hazard's check names none.
    let mut found = report("gf180mcuD", &["contact_coverage"]);
    found.findings = vec![SignoffFinding {
        x_um: Some(1.0),
        y_um: Some(1.0),
        ..finding("contact_coverage", "vdd: diff", 3.0, 6.0, "um")
    }];
    let line = line_of("gf180mcuD", "contact_coverage", &found, &none);
    assert_eq!(problems(&line), Vec::<String>::new());
    caught(&line, named, |l| {
        l.items[0].places[0].devices.push("M1".into())
    });
    caught(&line, named, |l| {
        l.items[0].places[0].nets.push("vdd".into())
    });
}

/// The first item of `line` names one device, its own, and no net: the
/// gate refuses a net beside it, another device, and a second device.
fn held_to_its_device(line: &Line, named: &str) {
    caught(line, named, |l| {
        l.items[0].places[0].nets = vec!["vdd".into()]
    });
    caught(line, named, |l| {
        l.items[0].places[0].devices = vec!["M9".into()]
    });
    caught(line, named, |l| {
        l.items[0].places[0].devices.push("M9".into())
    });
}

/// A finding's line: its item's held, over, figure, ratio, unit and least
/// as its worst and its words say them; its acceptance's reason and bound
/// on the item that it names; its source as what checked it says; and
/// nothing on an item that no sign-off finding gives.
#[test]
fn a_finding_s_structure_is_its_words() {
    let mut found = report("gf180mcuD", &["tap_distance"]);
    found.findings.push(SignoffFinding {
        x_um: Some(1.25),
        y_um: Some(-3.5),
        state: "midway".into(),
        condition: "tt".into(),
        context: "n-well 1.75 um from n-diffusion".into(),
        ..finding("tap_distance", "M1", 3.0, 6.0, "um")
    });
    let none = listed(&[], false, Taken::default());
    let line = line_of("gf180mcuD", "tap_distance", &found, &none);
    assert_eq!(line.result, "Worst 0.50 of 6 µm, `M1`");
    // What only the report decides, as it gives it.
    let item = &line.items[0];
    assert_eq!(
        (
            item.value,
            item.state.as_str(),
            item.condition.as_str(),
            item.detail.as_str(),
            item.places[0].x_um,
            item.places[0].y_um,
            item.estimate.as_str(),
            item.over,
        ),
        (
            3.0,
            "midway",
            "tt",
            "n-well 1.75 um from n-diffusion",
            Some(1.25),
            Some(-3.5),
            "",
            false
        )
    );
    caught(&line, "its worst isn't its items'", |l| {
        l.items[0].ratio = 5.0
    });
    caught(&line, "its worst isn't its items'", |l| {
        l.items[0].limit = 12.0
    });
    caught(&line, "its worst isn't its items'", |l| {
        l.items[0].unit = "V".into()
    });
    caught(&line, "its worst isn't its items'", |l| {
        l.items[0].least = true
    });
    caught(&line, "an item's held isn't its figure's", |l| {
        l.items[0].held = false
    });
    caught(&line, "an item's over isn't its ratio's", |l| {
        l.items[0].over = true
    });
    caught(&line, "an item has what no sign-off finding gives", |l| {
        l.items[0].unchecked = "x".into()
    });
    caught(
        &line,
        "a finding's place isn't its devices, its nets and its point",
        |l| l.items[0].places[0].role = "gate".into(),
    );
    caught(&line, "an item's quantity is no statement's", |l| {
        l.items[0].quantity = "bogus".into()
    });
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[0].accepted = "a reason".into()
    });
    caught(&line, "what checked it isn't its source", |l| {
        l.checked_by.get_or_insert_default().sources[0].words = "another".into()
    });
    caught(&line, "what checked it isn't its source", |l| {
        let source = &mut l.checked_by.get_or_insert_default().sources[0];
        source.guideline = !source.guideline;
    });
    // A least at its figure is over or not as its `may_equal` says, which
    // the report alone gives.
    let mut at = report("gf180mcuD", &["tap_contacts"]);
    at.findings.push(SignoffFinding {
        ratio: 1.0,
        at_least: true,
        may_equal: true,
        ..finding("tap_contacts", "substrate", 3.0, 3.0, "%")
    });
    let line = line_of("gf180mcuD", "tap_contacts", &at, &none);
    assert!(!line.items[0].over);
    assert!(problems(&line).is_empty());
    // An accepted item carries its acceptance's reason and bound.
    let mut short = report("gf180mcuD", &["mos_capacitor_area"]);
    short.findings.push(SignoffFinding {
        ratio: 1.1,
        ..finding(
            "mos_capacitor_area",
            "MOS capacitors",
            11_000.0,
            10_000.0,
            "um^2",
        )
    });
    let known = ["mos_capacitor_area|MOS capacitors|1.2|a test's"];
    let line = line_of(
        "gf180mcuD",
        "mos_capacitor_area",
        &short,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(
        (line.items[0].accepted.as_str(), line.items[0].at_most),
        ("a test's", Some(1.2))
    );
    let carried = "an accepted item doesn't carry its acceptance's reason and bound";
    caught(&line, carried, |l| l.items[0].accepted = "another".into());
    caught(&line, carried, |l| l.items[0].at_most = Some(1.3));
    caught(&line, carried, |l| l.items[0].at_most = None);
}

/// A statement's line: each statement's item carries its reason, its
/// listed bound and its count, as its acceptance says them (the review of
/// MR 5: a diagram's single cut accepted at a count for the listing's
/// reason); and an acceptance whose statement, items, devices or bound the
/// line's items don't bear out is a problem.
#[test]
fn a_statement_s_items_are_its_acceptance_s() {
    let found = single_cuts(vec![cut("inn: via1", 1, "cell's reason", &["via.E.f1"])]);
    let known = ["redundant_cuts|inn: via1|1|narrow"];
    let line = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&known, true, Taken::default()),
    );
    assert_eq!(
        line.result,
        "Every other connection holds two cuts. Accepts `inn: via1` (1, at `via.E.f1`): narrow"
    );
    let item = &line.items[0];
    assert_eq!(
        (
            item.quantity.as_str(),
            item.value,
            item.accepted.as_str(),
            item.at_most,
            item.detail.as_str()
        ),
        ("redundant_cuts", 1.0, "narrow", Some(1.0), "1 single cut")
    );
    let Some(Says::Acceptance(acceptance)) = &line.sentences[1].of else {
        panic!("an acceptance");
    };
    assert_eq!(acceptance.items[0].at_most, Some(1.0));
    // A picture's statement keeps its own reason, and the listing's bound.
    let picture = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&known, false, Taken::default()),
    );
    assert_eq!(
        (picture.items[0].accepted.as_str(), picture.items[0].at_most),
        ("cell's reason", Some(1.0))
    );
    let theirs = "a statement's acceptance isn't its items'";
    caught(&line, theirs, |l| l.items.clear());
    caught(&line, theirs, |l| l.items[0].accepted = "room".into());
    caught(&line, theirs, |l| l.items[0].at_most = Some(2.0));
    caught(&line, theirs, |l| {
        acceptance_of(l, 1).items[0].at_most = None
    });
    caught(&line, "a statement's detail isn't its count's", |l| {
        l.items[0].value = 2.0
    });
    caught(
        &line,
        "an acceptance's statement is none that the family writes",
        |l| acceptance_of(l, 1).statement = "bogus".into(),
    );
    caught(&line, "a statement's item isn't accepted", |l| {
        let mut twin = l.items[0].clone();
        twin.item = "out: via1".into();
        l.items.push(twin);
    });
    // The matched cuts' statement: its reason and its devices.
    let mut matched = report("sky130A", &["matched_cuts"]);
    matched.stated_matched_cuts.push(StatedMatchedCuts {
        path: "X1".into(),
        devices: vec!["X1/M1".into(), "X1/M2".into()],
        cuts: 4,
        why: "room".into(),
        ..StatedMatchedCuts::default()
    });
    let none = listed(&[], false, Taken::default());
    let line = line_of("sky130A", "matched_cuts", &matched, &none);
    assert_eq!(
        (
            line.items[0].accepted.as_str(),
            line.items[0].places[0].devices.clone()
        ),
        ("room", vec!["X1/M1".to_string(), "X1/M2".to_string()])
    );
    caught(&line, theirs, |l| l.items[0].accepted = "".into());
    caught(&line, theirs, |l| {
        l.items[0].places[0].devices[1] = "X1/M3".into()
    });
    caught(&line, theirs, |l| {
        acceptance_of(l, 0).items[0].devices[0] = "X1/M9".into()
    });
}

/// A line's first estimate that its check held.
fn held_of(line: &mut Line) -> &mut HeldEstimate {
    &mut line.checked_by.get_or_insert_default().estimates[0]
}

/// The `n`th sentence's acceptance.
fn acceptance_of(line: &mut Line, n: usize) -> &mut Acceptance {
    match &mut line.sentences[n].of {
        Some(Says::Acceptance(acceptance)) => acceptance,
        _ => panic!("an acceptance"),
    }
}

/// An estimate's structure: its words what checked it reads, its unit,
/// figure and shortfall its items', the block's figure on its items, each
/// clause of what the rating rests on its taking's, and its notes' words.
#[test]
fn an_estimate_s_structure_is_its_words() {
    let found = estimated_report();
    let line = line_of(
        "sky130A",
        "tap_contacts",
        &found,
        &listed(&[], false, Taken::default()),
    );
    assert_eq!(line.resting, "against the PDK package's rough estimate");
    let by = "what checked it isn't its estimate's";
    caught(&line, by, |l| {
        held_of(l).firmness = "the PDK package's estimate".into()
    });
    caught(&line, by, |l| held_of(l).basis = "a rule".into());
    caught(&line, by, |l| held_of(l).source = "a source".into());
    caught(&line, by, |l| held_of(l).missing = "none".into());
    caught(&line, "an estimate's unit isn't its items'", |l| {
        held_of(l).unit = "V".into()
    });
    caught(&line, "an estimate's figure isn't its items'", |l| {
        held_of(l).ledares[0].value = 4.0
    });
    caught(&line, "an estimate's shortfall isn't its items'", |l| {
        held_of(l).short = true
    });
    caught(&line, "a clause names no estimate that it held", |l| {
        held_of(l).estimate = "another".into()
    });
    caught(&line, "a clause isn't its estimate's", |l| {
        l.rests_on[0].kind = resting::Kind::AGAINST_OWN_FIGURE.into()
    });
    caught(&line, "a clause names no estimate that it held", |l| {
        l.rests_on[0].estimate = "another".into()
    });
    caught(&line, "a clause isn't its estimate's", |l| {
        held_of(l).taken = held_estimate::Taken::DECLINED.into()
    });
    // The block's own figure: on its items, and its note's words.
    let given = line_of(
        "sky130A",
        "tap_contacts",
        &found,
        &listed(
            &[],
            false,
            taking(&[], &[("estimated_tap_contacts", "a test's", 5.0)]),
        ),
    );
    caught(&given, "the block's figure isn't on its items", |l| {
        held_of(l).blocks[0].value = 6.0
    });
    caught(&given, "a note isn't its estimate's", |l| {
        held_of(l).why = "another".into()
    });
    caught(&given, "a clause isn't its estimate's", |l| {
        held_of(l).taken = held_estimate::Taken::AS_LEDARES.into()
    });
    // A decline beside an override of the same estimate, as the estimates'
    // fixture `transistor` has: the block's own figure in what checked it,
    // though its taking is the decline's (MR 5's probe).
    let both = line_of(
        "sky130A",
        "well_bias",
        &found,
        &listed(
            &[],
            false,
            taking(
                &["estimated_well_bias|a test's"],
                &[("estimated_well_bias", "measured", 1.0)],
            ),
        ),
    );
    assert!(
        both.by.starts_with("The block's own figure, in place of"),
        "{}",
        both.by
    );
    assert_eq!(both.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(problems(&both), Vec::<String>::new());
    caught(&both, "what checked it isn't its estimate's", |l| {
        held_of(l).taken = held_estimate::Taken::AS_LEDARES.into()
    });
    // A decline: its note's words.
    let declined = line_of(
        "sky130A",
        "well_bias",
        &found,
        &listed(&[], false, taking(&["estimated_well_bias|a test's"], &[])),
    );
    caught(&declined, "a note isn't its estimate's", |l| {
        held_of(l).why = "another".into()
    });
    caught(&declined, "a note isn't its estimate's", |l| {
        held_of(l).taken = held_estimate::Taken::AS_LEDARES.into()
    });
}

/// A guideline's item that the exceptions file declines with a bound is
/// accepted by its `guideline_decline` entry, which an acceptance of that
/// statement names with its reason and bound, apart from an item of the
/// same reason that the list gives a rule's basis (`item_basis`), which its
/// `known_violation` entry accepts; the family's and the table's gates pass
/// both, and refuse either acceptance under the other's statement.
#[test]
fn a_guideline_s_declined_item_is_accepted_by_its_decline() {
    let mut found = report("gf180mcuD", &["tap_contacts"]);
    found.findings = vec![
        finding("tap_contacts", "n-well of MP", 39.0, 30.0, "%"),
        finding("tap_contacts", "substrate", 72.0, 60.0, "%"),
    ];
    let known = listed(
        &[
            "tap_contacts|n-well of MP|1.32|few taps fit",
            "tap_contacts|substrate|1.25|few taps fit",
        ],
        false,
        Taken::default(),
    );
    let mut listed_entry = entry("gf180mcuD", "tap_contacts");
    listed_entry.item_basis.insert(
        "substrate".into(),
        list_rust_proto::ledare::CheckBasis::CHECK_BASIS_RULE.into(),
    );
    let (_, source, guideline, _) = answer("gf180mcuD", "tap_contacts");
    let line = signoff_line(
        "tap_contacts",
        &source,
        guideline,
        &|item| Section::listed(&listed_entry, item),
        &found,
        &known,
        &block(),
    )
    .expect("a line");
    let accepted: Vec<(&str, &str, Option<f64>)> = line
        .items
        .iter()
        .map(|i| (i.item.as_str(), i.accepted_by.as_str(), i.at_most))
        .collect();
    assert_eq!(
        accepted,
        [
            ("n-well of MP", GUIDELINE_DECLINE, Some(1.32)),
            ("substrate", KNOWN_VIOLATION, Some(1.25)),
        ]
    );
    let acceptances: Vec<(&str, &str, Vec<&str>)> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::Acceptance(a)) => Some((
                a.statement.as_str(),
                s.words.as_str(),
                a.items.iter().map(|i| i.item.as_str()).collect(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        acceptances,
        [
            (
                GUIDELINE_DECLINE,
                "Accepts `n-well of MP` (at most 1.32): few taps fit",
                vec!["n-well of MP"]
            ),
            (
                KNOWN_VIOLATION,
                "Accepts `substrate` (at most 1.25): few taps fit",
                vec!["substrate"]
            ),
        ]
    );
    let linked = crate::accepts::link(line.clone());
    assert_eq!(crate::gate::consistent_line(&linked), Vec::<String>::new());
    let swapped = "an accepted item doesn't carry its acceptance's reason and bound";
    let at = |statement: &str| {
        line.sentences
            .iter()
            .position(|s| matches!(&s.of, Some(Says::Acceptance(a)) if a.statement == statement))
            .expect("its acceptance")
    };
    let (declined, violated) = (at(GUIDELINE_DECLINE), at(KNOWN_VIOLATION));
    caught(&line, swapped, |l| {
        acceptance_of(l, declined).statement = KNOWN_VIOLATION.into()
    });
    caught(&line, swapped, |l| {
        acceptance_of(l, violated).statement = GUIDELINE_DECLINE.into()
    });
    // An entry's acceptance names its items and counts none, though a count
    // of the items that name it would hold every family's contract.
    let alone = "an entry's acceptance doesn't name its items alone";
    caught(&line, alone, |l| acceptance_of(l, declined).count = 1);
    caught(&line, alone, |l| acceptance_of(l, violated).count = 1);
    let counted = crate::gate::consistent_changed(&line, |l| {
        if let Some(Says::Acceptance(a)) = &mut l.sentences[declined].of {
            a.count = 1;
        }
    });
    assert!(counted.iter().any(|p| p.contains(alone)), "{counted:?}");
    assert!(
        !counted
            .iter()
            .any(|p| p.contains("doesn't count its items")),
        "{counted:?}"
    );
}

/// The items' contract of a sign-off hazard's line, from a known report:
/// each item a finding or a statement (`role`); a statement a shortfall
/// that the block states and accepts by it (`accepted_by`), but a matched
/// cuts' statement that waives no cut, which accepts nothing, and which
/// fails the line; a matched
/// cuts' statement named by its cell, "the block" of the block's own,
/// which the acceptance names it by too; a finding accepted by the entry
/// that names it, a guideline's decline of sky130A's matched cuts, which
/// its list gives a guideline's basis. Each mutation of the structure, the
/// words left alone, is refused.
#[test]
fn the_items_contract() {
    let mut found = report("sky130A", &["matched_cuts"]);
    found.stated_matched_cuts = vec![
        StatedMatchedCuts {
            devices: vec!["M1".into(), "M2".into()],
            cuts: 12,
            why: "a test's".into(),
            ..StatedMatchedCuts::default()
        },
        StatedMatchedCuts {
            path: "X1".into(),
            devices: vec!["X1/M1".into()],
            cuts: 4,
            why: "a child's".into(),
            ..StatedMatchedCuts::default()
        },
    ];
    found.findings.push(SignoffFinding {
        ratio: 1.2,
        ..finding("matched_cuts", "M3: mcon", 0.1, 0.12, "um")
    });
    let known = listed(&["matched_cuts|M3: mcon||thin"], false, Taken::default());
    let line = line_of("sky130A", "matched_cuts", &found, &known);
    let shown: Vec<(&str, &str, bool, &str, &str)> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.role.as_str(),
                i.over,
                i.accepted_by.as_str(),
                i.accepted.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("M3: mcon", FINDING, true, GUIDELINE_DECLINE, "thin"),
            (
                "the block",
                STATEMENT,
                true,
                NO_MATCHED_ENCLOSURES,
                "a test's"
            ),
            ("X1", STATEMENT, true, NO_MATCHED_ENCLOSURES, "a child's"),
        ]
    );
    assert_eq!(line.items[2].places[0].cell, "X1");
    let acceptance = line
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(Says::Acceptance(a)) if a.statement == NO_MATCHED_ENCLOSURES => Some(a),
            _ => None,
        })
        .expect("the statement's acceptance");
    assert_eq!(acceptance.items[0].item, "the block");
    assert_eq!(problems(&line), Vec::<String>::new());
    assert_eq!(crate::gate::contract_of(&line), Vec::<String>::new());
    caught(
        &line,
        "a statement's item isn't the shortfall that it accepts",
        |l| l.items[1].over = false,
    );
    caught(
        &line,
        "a statement's item isn't the shortfall that it accepts",
        |l| l.items[2].accepted_by.clear(),
    );
    caught(&line, "a statement's place isn't its statement's", |l| {
        l.items[1].item = String::new()
    });
    caught(
        &line,
        "an item's role isn't a finding's or a statement's",
        |l| l.items[0].role = STATEMENT.into(),
    );
    caught(
        &line,
        "an item is accepted by what its line doesn't state",
        |l| l.items[0].accepted_by = "redundant_cuts".into(),
    );
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[0].accepted_by.clear(),
    );
    // Accepted by the other part's entry than the acceptance that names it.
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[0].accepted_by = KNOWN_VIOLATION.into(),
    );
    // A statement that waives no cut, which fails the line, falls short of
    // nothing and is accepted by nothing.
    found.stated_matched_cuts[1].cuts = 0;
    let none = line_of("sky130A", "matched_cuts", &found, &known);
    assert!(none.result.starts_with("Fails: "), "{}", none.result);
    let item = &none.items[2];
    assert_eq!(
        (item.over, item.accepted_by.as_str(), item.accepted.as_str()),
        (false, "", "")
    );
    assert_eq!(problems(&none), Vec::<String>::new());
    // Single cuts: each statement accepted by its statement, over.
    let cuts = single_cuts(vec![cut("vdd: via2", 2, "room", &[])]);
    let cuts = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &cuts,
        &listed(&[], false, Taken::default()),
    );
    let item = &cuts.items[0];
    assert_eq!(
        (
            item.role.as_str(),
            item.over,
            item.accepted_by.as_str(),
            item.accepted.as_str()
        ),
        (STATEMENT, true, "redundant_cuts", "room")
    );
    assert_eq!(crate::gate::contract_of(&cuts), Vec::<String>::new());
    caught(
        &cuts,
        "a statement's item isn't the shortfall that it accepts",
        |l| l.items[0].accepted_by.clear(),
    );
    // Its places are its cuts, as many as it has, each a box alone.
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places.pop();
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places.clear();
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            let extra = l.items[0].places[0].clone();
            l.items[0].places.push(extra);
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[1].devices.push("M1".into());
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[0].nets.push("vdd".into());
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[0].layer = "via2".into();
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[0].frame = "cell".into();
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[0].x_um = Some(0.1);
        },
    );
    caught(
        &cuts,
        "a single cuts' statement's places aren't its cuts' boxes",
        |l| {
            l.items[0].places[0].box_nm = Default::default();
            l.items[0].places[0].cell = "X1".into();
        },
    );
}

/// A single cuts' statement's places are its cuts' boxes, in the report's
/// order, its bottom and then its left first, each in the top cell's frame
/// and nothing else of it; one whose report gives no boxes, as a report
/// before them did, has no places, which the gate refuses.
#[test]
fn a_statement_s_places_are_its_cuts_boxes_in_order() {
    let mut stated = cut("vdd: via2", 3, "room", &[]);
    stated.singles = vec![square(500, 100), square(100, 900), square(700, 900)];
    let found = single_cuts(vec![stated]);
    let line = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &found,
        &listed(&[], false, Taken::default()),
    );
    let boxes: Vec<(i64, i64, i64, i64)> = line.items[0]
        .places
        .iter()
        .map(|p| {
            assert_eq!(
                *p,
                Place {
                    box_nm: p.box_nm.clone(),
                    ..Place::default()
                }
            );
            let b = p.box_nm.as_option().expect("a box");
            (b.x0, b.y0, b.x1, b.y1)
        })
        .collect();
    assert_eq!(
        boxes,
        [
            (500, 100, 760, 360),
            (100, 900, 360, 1160),
            (700, 900, 960, 1160)
        ]
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    let mut bare = cut("vdd: via2", 3, "room", &[]);
    bare.singles.clear();
    let bare = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &single_cuts(vec![bare]),
        &listed(&[], false, Taken::default()),
    );
    assert!(bare.items[0].places.is_empty());
    assert_eq!(bare.result, line.result);
    assert!(
        problems(&bare)
            .iter()
            .any(|p| p == "a single cuts' statement's places aren't its cuts' boxes"),
        "{:?}",
        problems(&bare)
    );
}

/// Every rule of the items' contract that a sign-off hazard's line meets,
/// on edge inputs (the re-check of C1's fixes): findings whose value,
/// figure and ratio are NaN, -0, 0 or an infinity, of names that begin one
/// another and of an empty name, one again; matched cuts' statements of the
/// block's own, of "X1" and of "X1/X3", one again, of an empty reason;
/// single cuts' statements listed at bounds of NaN, -0, 0 and infinity.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
        bounded.set(bounded.get() + crate::gate::bounds_are_held(line));
    };
    for special in [f64::NAN, -0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY] {
        let mut found = report("sky130A", &["matched_cuts"]);
        for item in ["M1: mcon", "M1: mcon1", "", "M1: mcon"] {
            found.findings.push(SignoffFinding {
                ratio: special,
                ..finding("matched_cuts", item, special, 0.12, "um")
            });
        }
        found
            .findings
            .push(finding("matched_cuts", "M2: mcon", 0.1, special, "um"));
        for (path, why) in [("", ""), ("X1", "room"), ("X1/X3", "room"), ("X1", "room")] {
            found.stated_matched_cuts.push(StatedMatchedCuts {
                path: path.into(),
                devices: vec![format!("{path}M1")],
                cuts: 2,
                why: why.into(),
                ..StatedMatchedCuts::default()
            });
        }
        // Listed whole, so that the line doesn't fail, and not.
        for known in [
            vec!["matched_cuts|M1: mcon||thin", "matched_cuts|M1: mcon1|nan|"],
            vec![
                "matched_cuts|M1: mcon||thin",
                "matched_cuts|M1: mcon1|nan|",
                "matched_cuts||-0|empty",
                "matched_cuts|M2: mcon|inf|wide",
            ],
        ] {
            let known = listed(&known, false, Taken::default());
            let line = line_of("sky130A", "matched_cuts", &found, &known);
            holds(&line, &format!("{special}"));
        }
    }
    for bound in ["nan", "-0", "0", "inf", "-inf", "1"] {
        let found = single_cuts(vec![
            cut("vdd: via2", 2, "room", &[]),
            cut("vdd: via", 1, "", &[]),
        ]);
        let known = [
            format!("redundant_cuts|vdd: via2|{bound}|room"),
            format!("redundant_cuts|vdd: via|{bound}|"),
        ];
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        for diagram in [false, true] {
            let line = line_of(
                "gf180mcuD",
                "redundant_cuts",
                &found,
                &listed(&known, diagram, Taken::default()),
            );
            holds(&line, &format!("{bound} {diagram}"));
        }
    }
    assert!(bounded.get() > 0, "no bound held");
}

/// A finding that passes against a figure of NaN, its worst "Worst 0.50 of
/// nan µm" (the third re-check of C1): the worst made again of the items
/// is its line's, compared by bytes, which a comparison by PartialEq of a
/// figure of NaN refuses.
#[test]
fn a_worst_of_a_figure_of_nan() {
    let mut found = report("sky130A", &["matched_cuts"]);
    found.findings.push(SignoffFinding {
        ratio: 0.5,
        ..finding("matched_cuts", "M1: mcon", 0.06, f64::NAN, "um")
    });
    let line = line_of(
        "sky130A",
        "matched_cuts",
        &found,
        &listed(&[], false, Taken::default()),
    );
    assert!(
        line.result.contains("Worst 0.50 of nan µm"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): findings named so and of a name that begins with one; matched cuts' statements of paths so, of such reasons; single cuts named so, listed of such reasons.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let mut found = report("sky130A", &["matched_cuts"]);
            for item in [name, &format!("{name}1"), "X11", name] {
                found
                    .findings
                    .push(finding("matched_cuts", item, 0.06, 0.12, "um"));
            }
            for path in [name, "X11", ""] {
                found.stated_matched_cuts.push(StatedMatchedCuts {
                    path: path.into(),
                    devices: vec![format!("{path}M1")],
                    cuts: 2,
                    why: why.into(),
                    ..StatedMatchedCuts::default()
                });
            }
            for known in [
                Vec::new(),
                vec![
                    format!("matched_cuts|{name}||{why}"),
                    format!("matched_cuts|X11||{name}"),
                ],
            ] {
                let known: Vec<&str> = known.iter().map(String::as_str).collect();
                let known = listed(&known, false, Taken::default());
                let line = line_of("sky130A", "matched_cuts", &found, &known);
                holds(&line, &format!("matched {name:?} {why:?}"));
            }
            let cuts = single_cuts(vec![cut(name, 2, why, &[]), cut("X11", 1, name, &[])]);
            let known = [format!("redundant_cuts|{name}||{why}")];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            for diagram in [false, true] {
                let line = line_of(
                    "gf180mcuD",
                    "redundant_cuts",
                    &cuts,
                    &listed(&known, diagram, Taken::default()),
                );
                holds(&line, &format!("single {name:?} {why:?} {diagram}"));
            }
        }
    }
}

/// A sign-off hazard's "What checked it", of which the gate strips its
/// rebuilt base and reads past at most a guideline's purposes (`problems`,
/// `follows`), of a source of any words, a guideline's and not, of a
/// hazard with a figure and of one without, with findings and without (the
/// gate-words review's audit): each composed line passes the whole gate.
#[test]
fn what_checked_it_of_any_source() {
    for w in crate::gate::HOSTILE.iter().map(|w| w.to_string()).chain(
        [
            "; at ",
            "; for x",
            "its limits at",
            " leading",
            "trailing ",
            "åäö 漢字",
        ]
        .map(String::from),
    ) {
        for guideline in [false, true] {
            for (hazard, found) in [
                (
                    "matched_cuts",
                    vec![finding("matched_cuts", "M1: mcon", 0.06, 0.12, "um")],
                ),
                ("matched_cuts", Vec::new()),
                ("guard_rings", Vec::new()),
            ] {
                let mut report = report("sky130A", &[hazard]);
                report.findings = found;
                let line = signoff_line(
                    hazard,
                    &w,
                    guideline,
                    &|_| Section::of(guideline),
                    &report,
                    &listed(&[], false, Taken::default()),
                    &block(),
                )
                .expect("a line");
                assert_eq!(
                    crate::gate::consistent_line(&line),
                    Vec::<String>::new(),
                    "{hazard} {w:?} {guideline}: {}",
                    line.by
                );
            }
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, a finding's source and the estimates' text, of each hazard that an estimate holds, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = SignoffReport;
    let mut fields: Vec<Field<R>> = vec![(
        "a finding's source",
        Box::new(|r: &mut R, w: &str| {
            for f in &mut r.findings {
                f.source = w.into();
            }
        }),
    )];
    fields.extend(estimate_fields(|r: &mut R| &mut r.estimated));
    holds_of_every_field(&estimated_report(), &fields, |report| {
        Ok([
            "well_bias",
            "tap_contacts",
            "mos_capacitor_area",
            "speed_critical_fanout",
            "contact_coverage",
        ]
        .iter()
        .map(|hazard| estimated_line(hazard, report, Taken::default()))
        .collect())
    });
}

/// The first bounded item of `line` as the dispatcher takes it: what its
/// bound bounds, its words and what it counts.
fn bounded_item(
    line: &Line,
) -> (
    Option<signoff_table_rust_proto::ledare::signoff::table::Bound>,
    String,
    String,
) {
    let linked = crate::accepts::link(line.clone());
    let item = linked
        .items
        .iter()
        .find(|i| i.at_most.is_some())
        .expect("a bounded item");
    eprintln!(
        "BOUNDEX {} `{}`: {:?} {:?} {:?} {:?}",
        line.check, item.item, item.at_most, item.bound, item.bound_words, item.counts
    );
    (
        item.bound.as_known(),
        item.bound_words.clone(),
        item.counts.clone(),
    )
}

/// What an entry's bound bounds of the sign-off hazards (`Item.bound`): a
/// count of Us of the U-shaped diffusion, of stated single cuts of the
/// redundant cuts, the ratio of the matched cuts, of every bound, the gate
/// holding each of its bound's fields.
#[test]
fn what_a_bound_bounds() {
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", "2"] {
        let mut us = report("gf180mcuD", &["u_shaped_diffusion"]);
        us.findings
            .push(finding("u_shaped_diffusion", "M7+MD7", 2.0, 0.0, ""));
        let mut cuts = report("sky130A", &["matched_cuts"]);
        cuts.findings
            .push(finding("matched_cuts", "M1: mcon", 0.06, 0.12, "um"));
        let single = single_cuts(vec![cut("vdd: via", 2, "room", &[])]);
        for (pdk, hazard, found, item) in [
            ("gf180mcuD", "u_shaped_diffusion", &us, "M7+MD7"),
            ("sky130A", "matched_cuts", &cuts, "M1: mcon"),
            ("gf180mcuD", "redundant_cuts", &single, "vdd: via"),
        ] {
            let entry = format!("{hazard}|{item}|{bound}|why");
            let Ok(line) = signoff_line(
                hazard,
                &answer(pdk, hazard).1,
                answer(pdk, hazard).2,
                &sections(pdk, hazard),
                found,
                &listed(&[entry.as_str()], false, Taken::default()),
                &block(),
            ) else {
                continue;
            };
            assert!(crate::gate::bounds_are_held(&line) > 0, "{hazard} {bound}");
            bounded_item(&line);
        }
    }
}

/// The counts that the sign-off hazards' entries pin: two Us of a U-shaped
/// diffusion, in their words, and a statement's single cuts, which its
/// words don't say.
#[test]
fn a_counts_bound_in_words() {
    let mut us = report("gf180mcuD", &["u_shaped_diffusion"]);
    us.findings
        .push(finding("u_shaped_diffusion", "M7+MD7", 2.0, 0.0, ""));
    let line = line_of(
        "gf180mcuD",
        "u_shaped_diffusion",
        &us,
        &listed(
            &["u_shaped_diffusion|M7+MD7|2|why"],
            false,
            Taken::default(),
        ),
    );
    assert_eq!(
        bounded_item(&line),
        (
            Some(signoff_table_rust_proto::ledare::signoff::table::Bound::COUNT),
            "2 Us".to_string(),
            "U".to_string()
        )
    );
    let single = single_cuts(vec![cut("vdd: via", 2, "room", &[])]);
    let line = line_of(
        "gf180mcuD",
        "redundant_cuts",
        &single,
        &listed(&["redundant_cuts|vdd: via|2|why"], false, Taken::default()),
    );
    assert_eq!(
        bounded_item(&line),
        (
            Some(signoff_table_rust_proto::ledare::signoff::table::Bound::COUNT),
            String::new(),
            "stated single cut".to_string()
        )
    );
}

/// Every double of a sign-off hazard's findings that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = SignoffReport;
    fn each(r: &mut R, set: impl Fn(&mut SignoffFinding)) {
        for f in &mut r.findings {
            set(f);
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a finding's value",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.value = v)),
        ),
        (
            "a finding's figure",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.limit = v)),
        ),
        (
            "a finding's ratio",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.ratio = v)),
        ),
        (
            "a finding's x",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.x_um = Some(v))),
        ),
        (
            "a finding's y",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.y_um = Some(v))),
        ),
    ];
    let mut cuts = report("sky130A", &["matched_cuts"]);
    cuts.findings
        .push(finding("matched_cuts", "M1: mcon", 0.06, 0.12, "um"));
    let mut taps = report("gf180mcuD", &["tap_contacts"]);
    taps.findings.push(SignoffFinding {
        at_least: true,
        ratio: 3.0 / 9.6,
        ..finding("tap_contacts", "n-well of M2", 9.6, 3.0, "%")
    });
    for (pdk, hazard, base, known) in [
        ("sky130A", "matched_cuts", &cuts, vec![]),
        (
            "sky130A",
            "matched_cuts",
            &cuts,
            vec!["matched_cuts|M1: mcon|2|thin"],
        ),
        ("gf180mcuD", "tap_contacts", &taps, vec![]),
    ] {
        let composed = holds_of_every_double(base, &fields, |report| {
            Ok(vec![signoff_line(
                hazard,
                &answer(pdk, hazard).1,
                answer(pdk, hazard).2,
                &sections(pdk, hazard),
                report,
                &listed(&known, false, Taken::default()),
                &block(),
            )?])
        });
        assert!(composed.iter().any(|(_, n)| *n > 0), "{composed:?}");
    }
}

#[test]
fn inherited_table_link_resolves_relative_and_cross_repo_targets() {
    assert_eq!(
        inherited_table_link("//blocks/buffer:buffer", "//blocks/buffer:inverter_x3"),
        "inverter_x3_signoff.md"
    );
    assert_eq!(
        inherited_table_link("//blocks/buffer:buffer", "//blocks/inverter:inverter"),
        "../inverter/inverter_signoff.md"
    );
    assert_eq!(
        inherited_table_link("@@//blocks/a/b:parent", "//blocks/c:child"),
        "../../c/child_signoff.md"
    );
    assert_eq!(
        inherited_table_link("//blocks/parent:parent", "@other//pkg:child"),
        ""
    );
}

#[test]
fn inherited_redundant_cuts_table_line_gate_and_intro() {
    use answers_reading::inheritance::{ChildBaseline, InheritanceInputs};
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{CellTransform, StatedCutPart, TestedChild};
    use signoff_table_rust_proto::ledare::signoff::table::{Part, ProcessTable, SignoffTable};

    let cut_rect = Rect {
        x0: 100,
        y0: 200,
        x1: 300,
        y1: 400,
        ..Rect::default()
    };
    let mut child_report = report("gf180mcuD", &["redundant_cuts"]);
    child_report.stated = vec![StatedSingleCuts {
        item: "vdd: via1".into(),
        cuts: 1,
        why: "child's pin".into(),
        singles: vec![cut_rect.clone()],
        parts: vec![StatedCutPart {
            local_item: "vdd: via1".into(),
            layer: "via1".into(),
            cuts: vec![cut_rect.clone()],
            ..StatedCutPart::default()
        }],
        ..StatedSingleCuts::default()
    }];
    let child_inputs = EffectiveInputs::default();
    let self_inputs = EffectiveInputs::default();

    // 1. Inherited-only across 2 placements (X1, X2) -> Not followed, INHERITED_INTRO, passes gate.
    let mut parent_report = report("gf180mcuD", &["redundant_cuts"]);
    parent_report.tested_children = vec![
        TestedChild {
            instance: "X1".into(),
            field: "inv".into(),
            target: "//blocks/inverter:inverter".into(),
            ..TestedChild::default()
        },
        TestedChild {
            instance: "X2".into(),
            field: "inv".into(),
            target: "//blocks/inverter:inverter".into(),
            ..TestedChild::default()
        },
    ];
    parent_report.stated = vec![StatedSingleCuts {
        item: "vdd: via1".into(),
        cuts: 2,
        why: "child's pin".into(),
        singles: vec![cut_rect.clone(), cut_rect.clone()],
        parts: vec![
            StatedCutPart {
                instance: "X1".into(),
                field: "inv".into(),
                child: "//blocks/inverter:inverter".into(),
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![cut_rect.clone()],
                transform: MessageField::some(CellTransform::default()),
                ..StatedCutPart::default()
            },
            StatedCutPart {
                instance: "X2".into(),
                field: "inv".into(),
                child: "//blocks/inverter:inverter".into(),
                local_item: "vdd: via1".into(),
                layer: "via1".into(),
                cuts: vec![cut_rect.clone()],
                transform: MessageField::some(CellTransform::default()),
                ..StatedCutPart::default()
            },
        ],
        ..StatedSingleCuts::default()
    }];

    let inh = InheritanceInputs {
        self_inputs: Some(&self_inputs),
        children: vec![ChildBaseline {
            field: "inv",
            target: "//blocks/inverter:inverter",
            inputs: &child_inputs,
            report: &child_report,
        }],
    };
    let mut blk = block();
    blk.label = "//blocks/buffer:buffer".into();
    let (_, source, guideline, _) = answer("gf180mcuD", "redundant_cuts");
    let compose = |p_report: &SignoffReport, listed_entries: &Listed| -> Line {
        let mut l = signoff_line_with_inheritance(
            "redundant_cuts",
            &source,
            guideline,
            &sections("gf180mcuD", "redundant_cuts"),
            p_report,
            listed_entries,
            &blk,
            &inh,
        )
        .expect("line");
        if guideline {
            l = as_guideline(
                &entry("gf180mcuD", "redundant_cuts"),
                &signoff_tool("gf180mcuD"),
                l,
            )
            .expect("guideline");
        }
        match Slot::line(l).composed {
            Composed::Listed(line) => *line,
            other => panic!("expected composed line, got {other:?}"),
        }
    };
    let line = compose(&parent_report, &listed(&[], false, Taken::default()));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        line.result.contains(
            "Inherits from [`//blocks/inverter:inverter`](../inverter/inverter_signoff.md) \
             (X1, X2), as its own sign-off judges it: 1 finding"
        ),
        "{}",
        line.result
    );
    assert!(problems(&line).is_empty(), "{:?}", problems(&line));
    assert!(
        crate::gate::consistent_line(&line).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&line)
    );
    let table = SignoffTable {
        target: "//blocks/buffer:buffer_signoff_table".into(),
        block: "//blocks/buffer:buffer".into(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".into(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![line.clone()],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let intro = crate::render::introduction(&table.processes);
    assert!(
        intro.iter().any(|s| s.contains("child's own sign-off")),
        "{intro:?}"
    );

    // Gate catches corrupted Inherited count and missing Place.child.
    let mut bad_count = line.clone();
    if let Some(Says::Inherited(inh_s)) = bad_count.sentences.last_mut().and_then(|s| s.of.as_mut())
    {
        inh_s.count = 99;
    }
    assert!(
        !crate::gate::consistent_line(&bad_count).is_empty(),
        "corrupted Inherited count must fail gate"
    );
    let mut bad_place = line.clone();
    bad_place.items[0].places[0].child.clear();
    assert!(
        !crate::gate::consistent_line(&bad_place).is_empty(),
        "inherited item without Place.child must fail gate"
    );

    // 2. >3 placements summarize as "(4 placements)".
    for inst in ["X3", "X4"] {
        parent_report.tested_children.push(TestedChild {
            instance: inst.into(),
            field: "inv".into(),
            target: "//blocks/inverter:inverter".into(),
            ..TestedChild::default()
        });
        parent_report.stated[0].parts.push(StatedCutPart {
            instance: inst.into(),
            field: "inv".into(),
            child: "//blocks/inverter:inverter".into(),
            local_item: "vdd: via1".into(),
            layer: "via1".into(),
            cuts: vec![cut_rect.clone()],
            transform: MessageField::some(CellTransform::default()),
            ..StatedCutPart::default()
        });
        parent_report.stated[0].singles.push(cut_rect.clone());
    }
    parent_report.stated[0].cuts = 4;
    let four = compose(&parent_report, &listed(&[], false, Taken::default()));
    assert!(
        four.result.contains("(4 placements)"),
        "expected (4 placements) in {}",
        four.result
    );
    assert!(
        crate::gate::consistent_line(&four).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&four)
    );

    // 3. Mixed item: 1 parent-owned cut + 4 inherited cuts on the same port net `vdd: via1`.
    let own_rect = Rect {
        x0: 900,
        y0: 900,
        x1: 1100,
        y1: 1100,
        ..Rect::default()
    };
    parent_report.stated[0].singles.push(own_rect.clone());
    parent_report.stated[0].parts.push(StatedCutPart {
        local_item: "vdd: via1".into(),
        layer: "via1".into(),
        cuts: vec![own_rect],
        ..StatedCutPart::default()
    });
    parent_report.stated[0].cuts = 5;
    let mixed = compose(
        &parent_report,
        &listed(
            &["redundant_cuts|vdd: via1|1|parent's own"],
            true,
            Taken::default(),
        ),
    );
    assert_eq!(mixed.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        mixed.result.contains("parent's own"),
        "expected parent's own reason in {}",
        mixed.result
    );
    assert!(
        mixed.result.contains("Inherits from"),
        "expected inherited sentence in {}",
        mixed.result
    );
    assert!(problems(&mixed).is_empty(), "{:?}", problems(&mixed));
    assert!(
        crate::gate::consistent_line(&mixed).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&mixed)
    );
}

#[test]
fn inherited_well_bias_table_line_rules_rating_and_estimate_mismatch() {
    use answers_reading::inheritance::{ChildBaseline, InheritanceInputs};
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{FindingPart, TestedChild, WellBiasPart, finding_part::Detail};

    let mut child_report = report("sky130A", &["well_bias"]);
    child_report.findings = vec![SignoffFinding {
        hazard: "well_bias".into(),
        item: "M1: body".into(),
        value: 1.0,
        limit: 0.0,
        ratio: 1.0,
        estimate: "estimated_well_bias".into(),
        nets: vec!["int_n".into()],
        parts: vec![FindingPart {
            local_item: "M1: body".into(),
            detail: Some(Detail::WellBias(Box::new(WellBiasPart {
                n_well: true,
                second_ring: false,
                rule: "LU.9".into(),
                wanted_role: "SUPPLY".into(),
                actual_role: String::new(),
                port_fed: false,
                local_net: "int_n".into(),
                ..WellBiasPart::default()
            }))),
            ..FindingPart::default()
        }],
        ..SignoffFinding::default()
    }];

    let mut parent_report = report("sky130A", &["well_bias"]);
    parent_report.tested_children = vec![TestedChild {
        instance: "X1".into(),
        field: "stage".into(),
        target: "//blocks/stage:stage".into(),
        ..TestedChild::default()
    }];
    parent_report.findings = vec![SignoffFinding {
        hazard: "well_bias".into(),
        item: "X1/M1: body".into(),
        value: 1.0,
        limit: 0.0,
        ratio: 1.0,
        estimate: "estimated_well_bias".into(),
        nets: vec!["X1/int_n".into()],
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "stage".into(),
            child: "//blocks/stage:stage".into(),
            local_item: "M1: body".into(),
            detail: Some(Detail::WellBias(Box::new(WellBiasPart {
                n_well: true,
                second_ring: false,
                rule: "LU.9".into(),
                wanted_role: "SUPPLY".into(),
                actual_role: String::new(),
                port_fed: false,
                local_net: "int_n".into(),
                ..WellBiasPart::default()
            }))),
            ..FindingPart::default()
        }],
        ..SignoffFinding::default()
    }];

    let mut blk = block();
    blk.label = "//blocks/top:top".into();
    let (_, source, guideline, _) = answer("sky130A", "well_bias");

    // Matching effective inputs -> inherited, rated Not OK (rule basis), passes gate.
    let self_inputs = EffectiveInputs::default();
    let child_inputs = EffectiveInputs::default();
    let inh = InheritanceInputs {
        self_inputs: Some(&self_inputs),
        children: vec![ChildBaseline {
            field: "stage",
            target: "//blocks/stage:stage",
            inputs: &child_inputs,
            report: &child_report,
        }],
    };
    let line = match Slot::line(
        signoff_line_with_inheritance(
            "well_bias",
            &source,
            guideline,
            &sections("sky130A", "well_bias"),
            &parent_report,
            &listed(&[], false, Taken::default()),
            &blk,
            &inh,
        )
        .expect("line"),
    )
    .composed
    {
        Composed::Listed(line) => *line,
        other => panic!("expected composed line, got {other:?}"),
    };
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains("Inherits from"),
        "expected inherited well_bias in {}",
        line.result
    );
    assert!(problems(&line).is_empty(), "{:?}", problems(&line));
    assert!(
        crate::gate::consistent_line(&line).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&line)
    );

    // Child declines `estimated_well_bias` while parent uses it -> NO baseline, fails unlisted.
    let declined_child_inputs = EffectiveInputs {
        declined: vec!["estimated_well_bias".into()],
        ..EffectiveInputs::default()
    };
    let declined_inh = InheritanceInputs {
        self_inputs: Some(&self_inputs),
        children: vec![ChildBaseline {
            field: "stage",
            target: "//blocks/stage:stage",
            inputs: &declined_child_inputs,
            report: &child_report,
        }],
    };
    let no_base = signoff_line_with_inheritance(
        "well_bias",
        &source,
        guideline,
        &sections("sky130A", "well_bias"),
        &parent_report,
        &listed(&[], false, Taken::default()),
        &blk,
        &declined_inh,
    )
    .expect("line");
    assert!(
        !no_base.result.contains("Inherits from"),
        "estimate mismatch must not inherit: {}",
        no_base.result
    );
    assert!(
        no_base.result.starts_with("Fails:"),
        "unlisted well_bias without baseline must fail: {}",
        no_base.result
    );
    assert!(problems(&no_base).is_empty(), "{:?}", problems(&no_base));
}

#[test]
fn inherited_matched_cuts_finding_waiver_and_worse_in_parent() {
    use answers_reading::inheritance::{ChildBaseline, InheritanceInputs};
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{
        CellTransform, FindingPart, MatchedCutPart, TestedChild, finding_part::Detail,
    };

    let cut_rect = Rect {
        x0: 10,
        y0: 20,
        x1: 110,
        y1: 120,
        ..Rect::default()
    };
    let mut child_report = report("gf180mcuD", &["matched_cuts"]);
    child_report.findings = vec![SignoffFinding {
        hazard: "matched_cuts".into(),
        item: "M1: contact".into(),
        value: 0.08,
        limit: 0.12,
        ratio: 0.12 / 0.08,
        unit: "um".into(),
        at_least: true,
        may_equal: true,
        parts: vec![FindingPart {
            local_item: "M1: contact".into(),
            detail: Some(Detail::MatchedCut(Box::new(MatchedCutPart {
                cut_layer: "contact".into(),
                conductor: "m1".into(),
                cut: MessageField::some(cut_rect.clone()),
                enclosure_nm: 80,
                required_nm: 120,
                ..MatchedCutPart::default()
            }))),
            ..FindingPart::default()
        }],
        ..SignoffFinding::default()
    }];
    child_report.stated_matched_cuts = vec![StatedMatchedCuts {
        devices: vec!["M2".into(), "M3".into()],
        cuts: 4,
        why: "child's pair".into(),
        ..StatedMatchedCuts::default()
    }];

    let mut parent_report = report("gf180mcuD", &["matched_cuts"]);
    parent_report.tested_children = vec![TestedChild {
        instance: "X1".into(),
        field: "pair".into(),
        target: "//blocks/pair:pair".into(),
        ..TestedChild::default()
    }];
    parent_report.findings = vec![SignoffFinding {
        hazard: "matched_cuts".into(),
        item: "X1/M1: contact".into(),
        value: 0.08,
        limit: 0.12,
        ratio: 0.12 / 0.08,
        unit: "um".into(),
        at_least: true,
        may_equal: true,
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "pair".into(),
            child: "//blocks/pair:pair".into(),
            local_item: "M1: contact".into(),
            transform: MessageField::some(CellTransform::default()),
            detail: Some(Detail::MatchedCut(Box::new(MatchedCutPart {
                cut_layer: "contact".into(),
                conductor: "m1".into(),
                cut: MessageField::some(cut_rect),
                enclosure_nm: 80,
                required_nm: 120,
                ..MatchedCutPart::default()
            }))),
            ..FindingPart::default()
        }],
        ..SignoffFinding::default()
    }];
    parent_report.stated_matched_cuts = vec![StatedMatchedCuts {
        path: "X1".into(),
        instance: "X1".into(),
        field: "pair".into(),
        child: "//blocks/pair:pair".into(),
        devices: vec!["X1/M2".into(), "X1/M3".into()],
        local_devices: vec!["M2".into(), "M3".into()],
        cuts: 4,
        why: "child's pair".into(),
        ..StatedMatchedCuts::default()
    }];

    let self_inputs = EffectiveInputs::default();
    let child_inputs = EffectiveInputs::default();
    let inh = InheritanceInputs {
        self_inputs: Some(&self_inputs),
        children: vec![ChildBaseline {
            field: "pair",
            target: "//blocks/pair:pair",
            inputs: &child_inputs,
            report: &child_report,
        }],
    };
    let mut blk = block();
    blk.label = "//blocks/top:top".into();
    let (_, source, guideline, _) = answer("gf180mcuD", "matched_cuts");

    // Equal enclosure + matching waiver -> both inherited, passes gate, rated Not followed (guideline).
    let compose_mc = |p_report: &SignoffReport| -> Line {
        let mut l = signoff_line_with_inheritance(
            "matched_cuts",
            &source,
            guideline,
            &sections("gf180mcuD", "matched_cuts"),
            p_report,
            &listed(&[], false, Taken::default()),
            &blk,
            &inh,
        )
        .expect("line");
        if guideline {
            l = as_guideline(
                &entry("gf180mcuD", "matched_cuts"),
                &signoff_tool("gf180mcuD"),
                l,
            )
            .expect("guideline");
        }
        match Slot::line(l).composed {
            Composed::Listed(line) => *line,
            other => panic!("expected composed line, got {other:?}"),
        }
    };
    let line = compose_mc(&parent_report);
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        line.result.contains("2 findings"),
        "expected both finding and waiver inherited: {}",
        line.result
    );
    assert!(problems(&line).is_empty(), "{:?}", problems(&line));
    assert!(
        crate::gate::consistent_line(&line).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&line)
    );

    // Worse enclosure in parent (60 nm < child's 80 nm) -> parent-owned failure quoting child figure!
    parent_report.findings[0].value = 0.06;
    parent_report.findings[0].ratio = 0.12 / 0.06;
    if let Some(Detail::MatchedCut(mc)) = parent_report.findings[0].parts[0].detail.as_mut() {
        mc.enclosure_nm = 60;
    }
    let worse = signoff_line_with_inheritance(
        "matched_cuts",
        &source,
        guideline,
        &sections("gf180mcuD", "matched_cuts"),
        &parent_report,
        &listed(&[], false, Taken::default()),
        &blk,
        &inh,
    )
    .expect("line");
    assert_eq!(worse.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        worse
            .result
            .contains("worse than `//blocks/pair:pair`'s own sign-off, which measures 0.08 um"),
        "{}",
        worse.result
    );
    assert!(problems(&worse).is_empty(), "{:?}", problems(&worse));
}

#[test]
fn inherited_instances_with_leading_zeros_match_gate_natural_order() {
    use answers_reading::inheritance::{ChildBaseline, InheritanceInputs};
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{FindingPart, TestedChild, WellBiasPart, finding_part::Detail};

    let wb_part = |inst: &str, field: &str, child: &str| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: "MP1".into(),
        detail: Some(Detail::WellBias(Box::new(WellBiasPart {
            n_well: true,
            rule: "LU.9".into(),
            wanted_role: "SUPPLY".into(),
            local_net: "int_w".into(),
            port_fed: false,
            ..WellBiasPart::default()
        }))),
        ..FindingPart::default()
    };
    let mut child_report = report("gf180mcuD", &["well_bias"]);
    child_report.findings = vec![SignoffFinding {
        hazard: "well_bias".into(),
        item: "MP1".into(),
        guideline: true,
        devices: vec!["MP1".into()],
        nets: vec!["int_w".into()],
        parts: vec![wb_part("", "", "")],
        ..SignoffFinding::default()
    }];
    let mut parent_report = report("gf180mcuD", &["well_bias"]);
    parent_report.tested_children = vec![
        TestedChild {
            instance: "X01B".into(),
            field: "c".into(),
            target: "//blocks/child:child".into(),
            ..TestedChild::default()
        },
        TestedChild {
            instance: "X1A".into(),
            field: "c".into(),
            target: "//blocks/child:child".into(),
            ..TestedChild::default()
        },
    ];
    parent_report.findings = vec![
        SignoffFinding {
            hazard: "well_bias".into(),
            item: "X01B/MP1".into(),
            guideline: true,
            devices: vec!["X01B/MP1".into()],
            nets: vec!["X01B/int_w".into()],
            parts: vec![wb_part("X01B", "c", "//blocks/child:child")],
            ..SignoffFinding::default()
        },
        SignoffFinding {
            hazard: "well_bias".into(),
            item: "X1A/MP1".into(),
            guideline: true,
            devices: vec!["X1A/MP1".into()],
            nets: vec!["X1A/int_w".into()],
            parts: vec![wb_part("X1A", "c", "//blocks/child:child")],
            ..SignoffFinding::default()
        },
    ];
    let empty = EffectiveInputs::default();
    let inh = InheritanceInputs {
        self_inputs: Some(&empty),
        children: vec![ChildBaseline {
            field: "c",
            target: "//blocks/child:child",
            inputs: &empty,
            report: &child_report,
        }],
    };
    let mut blk = block();
    blk.label = "//blocks/top:top".into();
    let (_, source, guideline, _) = answer("gf180mcuD", "well_bias");
    let mut line = signoff_line_with_inheritance(
        "well_bias",
        &source,
        guideline,
        &sections("gf180mcuD", "well_bias"),
        &parent_report,
        &listed(&[], false, Taken::default()),
        &blk,
        &inh,
    )
    .expect("line");
    if guideline {
        line = as_guideline(
            &entry("gf180mcuD", "well_bias"),
            &signoff_tool("gf180mcuD"),
            line,
        )
        .expect("guideline");
    }
    let composed = match Slot::line(line).composed {
        Composed::Listed(l) => *l,
        other => panic!("expected listed line, got {other:?}"),
    };
    assert!(
        composed.result.contains("(X1A, X01B)"),
        "expected canonical natural order (X1A, X01B): {}",
        composed.result
    );
    assert!(
        crate::gate::consistent_line(&composed).is_empty(),
        "{:?}",
        crate::gate::consistent_line(&composed)
    );
}

#[test]
fn gate_rejects_failing_line_with_orphaned_inherited_item() {
    use signoff_table_rust_proto::ledare::signoff::table::{Failure, Place, sentence::Of as Says};

    let mut line = single(
        "Redundant cuts",
        "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3), a guideline",
        Sentence {
            words: "Fails: redundant_cuts: d: contact has 1 stated single cut, not the 2 listed"
                .into(),
            of: Some(Says::Failure(Box::new(Failure {
                problems: vec![
                    "redundant_cuts: d: contact has 1 stated single cut, not the 2 listed".into(),
                ],
                ..Failure::default()
            }))),
            ..Sentence::default()
        },
        Rating::NOT_FOLLOWED,
    );
    line.family = Family::SIGNOFF.into();
    line.key = SINGLE_CUTS.into();
    line.basis = Basis::GUIDELINE.into();
    line.items.push(Item {
        item: "d: contact".into(),
        quantity: SINGLE_CUTS.into(),
        value: 1.0,
        over: true,
        accepted_by: INHERITED.into(),
        places: vec![Place {
            cell: "X1".into(),
            child: "//blocks/leaf:leaf".into(),
            ..Place::default()
        }],
        ..Item::default()
    });
    let found = problems(&line);
    assert!(
        found
            .iter()
            .any(|p| p == "an inherited item is named by no inheritance sentence"),
        "expected orphaned inherited item error on failing line: {found:?}"
    );
}

#[test]
fn inherited_step_3_cell_geometry_checks_pass_table_and_gate() {
    use answers_reading::inheritance::{ChildBaseline, InheritanceInputs};
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{
        CellTransform, ContactCoveragePart, FindingPart, LayerRect, MosCapacitorPart,
        ResistorRoutingPart, SpeedCriticalFanoutPart, TapContactsPart, TestedChild,
        finding_part::Detail,
    };

    let r = |x0, y0, x1, y1| Rect {
        x0,
        y0,
        x1,
        y1,
        ..Rect::default()
    };
    let empty = EffectiveInputs::default();
    let mut blk = block();
    blk.label = "//blocks/top:top".into();

    let check_line = |pdk: &str,
                      hazard: &str,
                      parent_rep: &SignoffReport,
                      child_rep: &SignoffReport,
                      known: &[&str]|
     -> Line {
        let (_, source, guideline, _) = answer(pdk, hazard);
        let inh = InheritanceInputs {
            self_inputs: Some(&empty),
            children: vec![ChildBaseline {
                field: "c",
                target: "//blocks/child:child",
                inputs: &empty,
                report: child_rep,
            }],
        };
        let mut l = signoff_line_with_inheritance(
            hazard,
            &source,
            guideline,
            &sections(pdk, hazard),
            parent_rep,
            &listed(known, false, Taken::default()),
            &blk,
            &inh,
        )
        .expect("line");
        if guideline {
            l = as_guideline(&entry(pdk, hazard), &signoff_tool(pdk), l).expect("guideline");
        }
        let composed = match Slot::line(l).composed {
            Composed::Listed(line) => *line,
            other => panic!("expected listed line for {hazard}, got {other:?}"),
        };
        assert!(
            problems(&composed).is_empty(),
            "{hazard} problems: {:?}",
            problems(&composed)
        );
        assert!(
            crate::gate::consistent_line(&composed).is_empty(),
            "{hazard} gate: {:?}",
            crate::gate::consistent_line(&composed)
        );
        composed
    };

    let tc = vec![TestedChild {
        instance: "X1".into(),
        field: "c".into(),
        target: "//blocks/child:child".into(),
        ..TestedChild::default()
    }];

    // 1. tap_contacts (substrate without x_um/y_um + n-well with point, gf180mcuD rule -> Not OK).
    let tap_c = r(10, 10, 230, 230);
    let mut tap_child = report("gf180mcuD", &["tap_contacts"]);
    tap_child.findings = vec![SignoffFinding {
        hazard: "tap_contacts".into(),
        item: "substrate".into(),
        value: 2.5,
        limit: 3.0,
        ratio: 3.0 / 2.5,
        unit: "%".into(),
        at_least: true,
        parts: vec![FindingPart {
            local_item: "substrate".into(),
            detail: Some(Detail::TapContacts(Box::new(TapContactsPart {
                devices: vec!["MN1".into()],
                contacts: vec![tap_c.clone()],
                tap_contact_area_nm2: "250".into(),
                channel_area_nm2: "10000".into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let mut tap_parent = report("gf180mcuD", &["tap_contacts"]);
    tap_parent.tested_children = tc.clone();
    tap_parent.findings = vec![SignoffFinding {
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            transform: MessageField::some(CellTransform::default()),
            ..tap_child.findings[0].parts[0].clone()
        }],
        ..tap_child.findings[0].clone()
    }];
    let tap_line = check_line("gf180mcuD", "tap_contacts", &tap_parent, &tap_child, &[]);
    assert_eq!(tap_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        tap_line.result.contains("Inherits from"),
        "{}",
        tap_line.result
    );

    // 2. contact_coverage mixed item (`vdd: diff`: own accepted run + inherited child run).
    let seg_child = r(0, 0, 200, 500);
    let seg_own = r(3000, 0, 3200, 400);
    let mut cc_child = report("gf180mcuD", &["contact_coverage"]);
    cc_child.findings = vec![SignoffFinding {
        hazard: "contact_coverage".into(),
        item: "vdd: diff".into(),
        x_um: Some(0.1),
        y_um: Some(0.25),
        value: 0.5,
        limit: 0.305,
        ratio: 0.5 / 0.305,
        unit: "um".into(),
        guideline: true,
        parts: vec![FindingPart {
            local_item: "vdd: diff".into(),
            detail: Some(Detail::ContactCoverage(Box::new(ContactCoveragePart {
                layer: "diff".into(),
                shapes: vec![seg_child.clone()],
                segments: vec![seg_child.clone()],
                span_half_nm: 1000,
                limit_half_nm: 610,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let mut cc_parent = report("gf180mcuD", &["contact_coverage"]);
    cc_parent.tested_children = tc.clone();
    cc_parent.findings = vec![SignoffFinding {
        hazard: "contact_coverage".into(),
        item: "vdd: diff".into(),
        x_um: Some(1.1),
        y_um: Some(0.25),
        value: 0.5,
        limit: 0.305,
        ratio: 0.5 / 0.305,
        unit: "um".into(),
        guideline: true,
        parts: vec![
            FindingPart {
                instance: "X1".into(),
                field: "c".into(),
                child: "//blocks/child:child".into(),
                local_item: "vdd: diff".into(),
                transform: MessageField::some(CellTransform {
                    x: 1000,
                    ..Default::default()
                }),
                detail: Some(Detail::ContactCoverage(Box::new(ContactCoveragePart {
                    layer: "diff".into(),
                    shapes: vec![seg_child.clone()],
                    segments: vec![seg_child],
                    span_half_nm: 1000,
                    limit_half_nm: 610,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            FindingPart {
                local_item: "vdd: diff".into(),
                detail: Some(Detail::ContactCoverage(Box::new(ContactCoveragePart {
                    layer: "diff".into(),
                    shapes: vec![seg_own.clone()],
                    segments: vec![seg_own],
                    span_half_nm: 800,
                    limit_half_nm: 610,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }];
    let cc_line = check_line(
        "gf180mcuD",
        "contact_coverage",
        &cc_parent,
        &cc_child,
        &["contact_coverage|vdd: diff|1.4|parent's own diffusion"],
    );
    assert_eq!(cc_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert_eq!(cc_line.items.len(), 2);

    // 3. routing_over_resistors on sky130A.
    let body = r(0, 0, 100, 1000);
    let cross = r(0, 100, 100, 350);
    let mut rr_child = report("sky130A", &["routing_over_resistors"]);
    rr_child.findings = vec![SignoffFinding {
        hazard: "routing_over_resistors".into(),
        item: "R1".into(),
        guideline: true,
        devices: vec!["R1".into()],
        x_um: Some(0.05),
        y_um: Some(0.5),
        parts: vec![FindingPart {
            local_item: "R1".into(),
            detail: Some(Detail::ResistorRouting(Box::new(ResistorRoutingPart {
                body: MessageField::some(body.clone()),
                body_area_nm2: "100000".into(),
                covered_area_nm2: "25000".into(),
                crossings: vec![LayerRect {
                    layer: "m1".into(),
                    rect: MessageField::some(cross.clone()),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let mut rr_parent = report("sky130A", &["routing_over_resistors"]);
    rr_parent.tested_children = tc.clone();
    rr_parent.findings = vec![SignoffFinding {
        item: "X1/R1".into(),
        devices: vec!["X1/R1".into()],
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            transform: MessageField::some(CellTransform::default()),
            ..rr_child.findings[0].parts[0].clone()
        }],
        ..rr_child.findings[0].clone()
    }];
    let rr_line = check_line(
        "sky130A",
        "routing_over_resistors",
        &rr_parent,
        &rr_child,
        &[],
    );
    assert_eq!(rr_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        rr_line.result.contains("Inherits from"),
        "{}",
        rr_line.result
    );

    // 4. mos_capacitor_area (dummies-only finding with empty `devices`).
    let mut mos_child = report("gf180mcuD", &["mos_capacitor_area"]);
    mos_child.findings = vec![SignoffFinding {
        hazard: "mos_capacitor_area".into(),
        item: "MOS capacitors".into(),
        value: 12_000.0,
        limit: 10_000.0,
        ratio: 1.2,
        unit: "um^2".into(),
        guideline: true,
        context: "1 MOSFET wired as a capacitor, D1, 12000 um^2".into(),
        parts: vec![FindingPart {
            local_item: "MOS capacitors".into(),
            detail: Some(Detail::MosCapacitor(Box::new(MosCapacitorPart {
                dummies: vec!["D1".into()],
                total_area_nm2: "12000000000".into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let mut mos_parent = report("gf180mcuD", &["mos_capacitor_area"]);
    mos_parent.tested_children = tc.clone();
    mos_parent.findings = vec![SignoffFinding {
        context: "1 MOSFET wired as a capacitor, X1/D1, 12000 um^2".into(),
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            ..mos_child.findings[0].parts[0].clone()
        }],
        ..mos_child.findings[0].clone()
    }];
    let mos_line = check_line(
        "gf180mcuD",
        "mos_capacitor_area",
        &mos_parent,
        &mos_child,
        &[],
    );
    assert_eq!(mos_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        mos_line.result.contains("Inherits from"),
        "{}",
        mos_line.result
    );

    // 5. speed_critical_fanout.
    let devs: Vec<String> = (1..=11).map(|i| format!("M{i}")).collect();
    let xdevs: Vec<String> = (1..=11).map(|i| format!("X1/M{i}")).collect();
    let mut sf_child = report("gf180mcuD", &["speed_critical_fanout"]);
    sf_child.findings = vec![SignoffFinding {
        hazard: "speed_critical_fanout".into(),
        item: "clk".into(),
        value: 11.0,
        limit: 10.0,
        ratio: 1.1,
        unit: "devices".into(),
        guideline: true,
        nets: vec!["clk".into()],
        devices: devs.clone(),
        parts: vec![FindingPart {
            local_item: "clk".into(),
            detail: Some(Detail::SpeedCriticalFanout(Box::new(
                SpeedCriticalFanoutPart {
                    devices: devs,
                    fanout: 11,
                    limit: 10,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let mut sf_parent = report("gf180mcuD", &["speed_critical_fanout"]);
    sf_parent.tested_children = tc;
    sf_parent.findings = vec![SignoffFinding {
        item: "X1/clk".into(),
        nets: vec!["X1/clk".into()],
        devices: xdevs,
        parts: vec![FindingPart {
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            ..sf_child.findings[0].parts[0].clone()
        }],
        ..sf_child.findings[0].clone()
    }];
    let sf_line = check_line(
        "gf180mcuD",
        "speed_critical_fanout",
        &sf_parent,
        &sf_child,
        &[],
    );
    assert_eq!(sf_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        sf_line.result.contains("Inherits from"),
        "{}",
        sf_line.result
    );
}
