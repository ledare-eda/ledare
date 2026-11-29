// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The high-voltage wells' line, on reports made up for it, as table.py's
//! `high_voltage_wells_line` words them (table_test.py's cases of it are
//! pool_shared_tests.rs's, with the other checks of the pool); what only the
//! report decides of its items, held from a known report; and its
//! structure held to its words, each check by a mutation that leaves them.

use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use listing::Taken;
use quantity_rust_proto::ledare::Quantity;
use signoff_table_rust_proto::ledare::signoff::table::Rating;

use super::*;
use crate::pool_shared::testing::{block, caught, listed};

const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";

/// A net's finding: above the rule's 1.8 V where `high`, falling short
/// where a well of it isn't covered.
fn well(item: &str, high: bool, falls_short: bool) -> WellFinding {
    WellFinding {
        item: item.into(),
        wells: 2,
        marked: if falls_short { 1 } else { 2 },
        volts: if high { 3.3 } else { 1.8 },
        state: "midway".into(),
        condition: "tt".into(),
        above_v: 1.8,
        high,
        falls_short,
        x_um: 1.25,
        y_um: -3.5,
        ..WellFinding::default()
    }
}

/// The toy block's report on sky130A of `wells`, at the rule's 1.8 V in
/// `unit`.
fn report_of(wells: Vec<WellFinding>, above: f64, unit: &str) -> Report {
    Report {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state midway".into()],
        rule: HighVoltageWellRule {
            well: "nwell".into(),
            above: Quantity {
                value: Some(above),
                unit: Some(unit.into()),
                ..Quantity::default()
            }
            .into(),
            marker: "hvi".into(),
            ..HighVoltageWellRule::default()
        }
        .into(),
        source: "SkyWater's note on hvnwell".into(),
        conditions: CONDITIONS.into(),
        states: vec!["midway".into()],
        well_count: wells.len() as i32,
        wells,
        ..Report::default()
    }
}

fn line_of(found: &Report, known: &[&str]) -> Line {
    high_voltage_wells_line(found, &block(), &listed(known, &[], Taken::default())).expect("a line")
}

/// The nets above the rule's voltage that the marker covers, named; none
/// above it, said so; one that falls short, which the block accepts, Not
/// OK; unlisted, its test's failure; and what checked it, the rule's
/// source, layer, voltage and marker, at the DC states and conditions.
#[test]
fn each_net_above_the_rule_is_covered() {
    let covered = line_of(
        &report_of(
            vec![well("vdd", true, false), well("mid", false, false)],
            1.8,
            "V",
        ),
        &[],
    );
    assert_eq!(
        (covered.result.as_str(), covered.rating.as_known()),
        (
            "Every `nwell` on a net above 1.8 V covered: `vdd`",
            Some(Rating::OK)
        )
    );
    assert_eq!(
        covered.by,
        "SkyWater's note on hvnwell: every `nwell` on a net above 1.8 V covered by `hvi`; at \
         the DC state midway, at tt, 90 °C, vdd 1.62, 1.8 and 1.949 V"
    );
    // The rule's voltage in another unit, as value_in converts it.
    let low = line_of(
        &report_of(vec![well("mid", false, false)], 1800.0, "mV"),
        &[],
    );
    assert_eq!(low.result, "No `nwell` on a net above 1.8 V");
    let short = report_of(
        vec![well("vdd", true, true), well("mid", false, false)],
        1.8,
        "V",
    );
    let accepted = line_of(&short, &["high_voltage_wells|vdd||a test's"]);
    assert_eq!(
        (accepted.result.as_str(), accepted.rating.as_known()),
        ("Accepts `vdd`: a test's", Some(Rating::NOT_OK))
    );
    let failing = line_of(&short, &[]);
    assert_eq!(failing.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        failing
            .result
            .starts_with("Fails: vdd's wells are above 1.8 V without hvi over them"),
        "{}",
        failing.result
    );
    let mut counted = report_of(Vec::new(), 1.8, "V");
    counted.well_count = 1;
    let none = line_of(&counted, &[]);
    assert_eq!(none.result, "No `nwell`");
    for line in [&covered, &low, &accepted, &failing] {
        assert_eq!(problems(line), Vec::<String>::new(), "{line:?}");
    }
}

/// What only the report decides of the items: each net's highest voltage,
/// the rule's, whether it is above it and falls short, its counts, state
/// and condition, at the net, at the first unmarked well's corner where it
/// falls short; and what the block accepts of it.
#[test]
fn the_items_are_the_report_s() {
    let mut found = report_of(
        vec![well("vdd", true, true), well("mid", false, false)],
        1.8,
        "V",
    );
    found.wells[0].time_s = Some(2e-9);
    let line = line_of(&found, &["high_voltage_wells|vdd||a test's"]);
    let items: Vec<_> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.role.as_str(),
                i.over,
                i.time_s,
                i.accepted.as_str(),
                i.detail.as_str(),
                i.places[0].nets.as_slice(),
                i.places[0].x_um,
                i.places[0].y_um,
            )
        })
        .collect();
    let vdd = ["vdd".to_string()];
    let mid = ["mid".to_string()];
    assert_eq!(
        items,
        [
            (
                "vdd",
                ABOVE,
                true,
                Some(2e-9),
                "a test's",
                "3.3 V, above 1.8 V; 2 wells (1 marked)",
                &vdd[..],
                Some(1.25),
                Some(-3.5)
            ),
            (
                "mid",
                WITHIN,
                false,
                None,
                "",
                "1.8 V, within 1.8 V; 2 wells (2 marked)",
                &mid[..],
                None,
                None
            ),
        ]
    );
    // No item is held to a figure: the rule is about marking.
    assert!(
        line.items
            .iter()
            .all(|i| !i.held && i.value == 0.0 && i.limit == 0.0 && i.unit.is_empty())
    );
}

/// Where table.py raises: the rule's voltage of another dimension, in the
/// words of value_in's QuantityError.
#[test]
fn what_table_py_raises_is_refused() {
    let found = report_of(vec![well("vdd", true, false)], 1.8, "A");
    let rule = found.rule.as_option().expect("a rule");
    let words = quantity::value_in(rule.above.as_option().expect("a voltage"), "V")
        .expect_err("refused")
        .to_string();
    assert_eq!(
        high_voltage_wells_line(&found, &block(), &listed(&[], &[], Taken::default())),
        Err(words)
    );
}

/// Each check of `problems` caught by a mutation of a composed line's
/// structure that leaves its words.
#[test]
fn a_line_s_structure_is_its_words() {
    let line = line_of(
        &report_of(
            vec![well("vdd", true, false), well("mid", false, false)],
            1.8,
            "V",
        ),
        &[],
    );
    caught(&line, "an item isn't a net's as the report gives it", |l| {
        l.items[0].places[0].x_um = Some(1.0);
    });
    caught(&line, "an item isn't a net's as the report gives it", |l| {
        l.items[1].places[0].nets = vec!["vdd".into()];
    });
    caught(&line, "its lead isn't its items'", |l| {
        l.items[1].role = ABOVE.into();
    });
    caught(&line, "its rating isn't its items'", |l| {
        l.items[1].over = true;
        l.items[1].places[0].x_um = Some(1.25);
        l.items[1].places[0].y_um = Some(-3.5);
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().states.clear();
    });
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].accepted = "a test's".into();
    });
    // A bound that no acceptance names (the review of MR 12).
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[0].at_most = Some(1.5);
    });
    // No item is held to a figure (the review of MR 12): not held, nor
    // given a value, a limit, a ratio or a unit; and of a role of the two.
    for mutate in [
        |l: &mut Line| l.items[0].held = true,
        |l: &mut Line| l.items[0].value = 3.3,
        |l: &mut Line| l.items[0].limit = 1.8,
        |l: &mut Line| l.items[0].ratio = 1.8,
        |l: &mut Line| l.items[0].unit = "V".into(),
        |l: &mut Line| l.items[0].role = "wrong".into(),
        |l: &mut Line| l.items[0].estimate = "orphan".into(),
    ] {
        caught(
            &line,
            "an item isn't a net's as the report gives it",
            mutate,
        );
    }
    caught(
        &line,
        "it names an estimate, which the check holds none of",
        |l| {
            l.checked_by
                .get_or_insert_default()
                .estimates
                .push(Default::default());
        },
    );
    let accepted = line_of(
        &report_of(vec![well("vdd", true, true)], 1.8, "V"),
        &["high_voltage_wells|vdd|2|a test's"],
    );
    caught(
        &accepted,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| {
            l.items[0].at_most = None;
        },
    );
}
/// Words for every position that a kept rule reads past: `gate::HOSTILE`
/// and the gate-words review's ("; at ", "its limits at", a column's " °C",
/// leading and trailing spaces, letters beyond ASCII).
fn kept_words() -> Vec<String> {
    crate::gate::HOSTILE
        .iter()
        .map(|w| w.to_string())
        .chain(
            [
                "; at ",
                "with after layout, ; at ",
                "its limits at",
                ", its limits at 90 °C",
                " leading",
                "trailing ",
                "åäö 漢字",
            ]
            .map(String::from),
        )
        .collect()
}

/// The high-voltage wells' lead, whose openings ("No ", "Every ") and
/// covered nets the gate holds (`problems`), and its "What checked it",
/// of a well, a marker, a source, conditions, a state and nets of any
/// words, one and several, covered or not: each composed line passes the
/// whole gate (the gate-words review's audit).
#[test]
fn the_lead_of_any_words() {
    for w in kept_words() {
        for wells in [
            vec![well(&w, true, false)],
            vec![well(&w, true, false), well(&format!("{w}2"), true, false)],
            vec![well(&w, false, false)],
            vec![well(&w, true, true), well("vdd", true, false)],
        ] {
            let mut report = report_of(wells, 1.8, "V");
            let rule = report.rule.get_or_insert_default();
            rule.well = w.clone();
            rule.marker = w.clone();
            report.source = w.clone();
            report.conditions = w.clone();
            report.states = vec![w.clone()];
            report.declared = vec![format!("the DC state {w}")];
            let line = line_of(&report, &[&format!("high_voltage_wells|{w}||why")]);
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{w:?}: {}",
                line.result
            );
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the well, the marker, the source, the conditions, a state and the nets, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, holds_of_every_field};
    type R = Report;
    let fields: Vec<Field<R>> = vec![
        (
            "the well",
            Box::new(|r: &mut R, w: &str| r.rule.get_or_insert_default().well = w.into()),
        ),
        (
            "the marker",
            Box::new(|r: &mut R, w: &str| r.rule.get_or_insert_default().marker = w.into()),
        ),
        (
            "the source",
            Box::new(|r: &mut R, w: &str| r.source = w.into()),
        ),
        (
            "the conditions",
            Box::new(|r: &mut R, w: &str| r.conditions = w.into()),
        ),
        (
            "a state",
            Box::new(|r: &mut R, w: &str| {
                r.states = vec![w.into()];
                r.declared = vec![format!("the DC state {w}")];
            }),
        ),
        (
            "a net",
            Box::new(|r: &mut R, w: &str| r.wells[0].item = w.into()),
        ),
    ];
    for wells in [
        vec![well("vdd", true, false), well("vdd2", true, false)],
        vec![well("vdd", false, false)],
        vec![well("vdd", true, true), well("vdd2", true, false)],
    ] {
        holds_of_every_field(&report_of(wells, 1.8, "V"), &fields, |report| {
            Ok(vec![high_voltage_wells_line(
                report,
                &block(),
                &listed(&["high_voltage_wells|vdd||why"], &[], Taken::default()),
            )?])
        });
    }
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

/// What a high-voltage well entry's bound bounds (`Item.bound`): nothing
/// that its test reads, as the check holds no figure, of every bound, the
/// gate holding each of its bound's fields.
#[test]
fn what_a_bound_bounds() {
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", "2"] {
        let entry = format!("high_voltage_wells|vdd|{bound}|a test's");
        let line = line_of(
            &report_of(vec![well("vdd", true, true)], 1.8, "V"),
            &[entry.as_str()],
        );
        assert!(crate::gate::bounds_are_held(&line) > 0, "{bound}");
        bounded_item(&line);
    }
}

/// A high-voltage well entry's bound of 2: of a check that holds no figure,
/// which no test reads, worded as the entry gives it.
#[test]
fn a_wells_bound_in_words() {
    let line = line_of(
        &report_of(vec![well("vdd", true, true)], 1.8, "V"),
        &["high_voltage_wells|vdd|2|a test's"],
    );
    assert_eq!(
        bounded_item(&line),
        (
            Some(signoff_table_rust_proto::ledare::signoff::table::Bound::UNREAD),
            "at most 2".to_string(),
            String::new()
        )
    );
}
