// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The wells' verdict held to high_voltage_wells_reading.py's words, which
//! the parity probe held to base's; its Python test held the binding to
//! them until 16i-15j deleted both.

use high_voltage_wells_report_rust_proto::ledare::WellFinding;
use pool_reading::Listed;

use super::*;

fn finding(item: &str, falls_short: bool) -> WellFinding {
    WellFinding {
        item: item.into(),
        wells: 1,
        marked: 0,
        volts: 5.123456,
        above_v: 3.6,
        high: true,
        falls_short,
        x_um: 1.5,
        y_um: 2.0,
        ..Default::default()
    }
}

fn report() -> Report {
    Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state typical".into()],
        well_count: 2,
        wells: vec![finding("vdd", true), finding("mid", false)],
        ..Default::default()
    }
}

#[test]
fn a_net_is_described_as_the_python_describes_it() {
    assert_eq!(
        describe(&finding("vdd", true)),
        "vdd, 1 well (0 marked), 5.123 V, above 3.6 V; unmarked at (1.5, 2) um"
    );
}

#[test]
fn the_verdict_marks_what_the_target_lists() {
    let known = [
        (
            "mid".to_string(),
            Listed {
                why: "w".to_string(),
                at_most: None,
            },
        ),
        (
            "gone".to_string(),
            Listed {
                why: "x".to_string(),
                at_most: None,
            },
        ),
    ];
    let (words, marks) = judge(&report(), "//t:block", "", &known);
    assert_eq!(words.len(), 3, "{words:?}");
    assert!(words[0].starts_with("known_violations lists gone, which no well"));
    assert!(words[1].starts_with("known_violations lists mid, which no longer falls short"));
    assert!(words[2].starts_with("vdd's wells are above 3.6 V without  over them"));
    assert_eq!(marks.known, [(1, "w".to_string())]);
}

#[test]
fn a_summary_without_its_rule_s_voltage_is_refused() {
    assert_eq!(
        summary(&report()),
        Err("a quantity without its value".to_string())
    );
}

/// `judge`'s marks made on the report as high_voltage_wells_reading.py sets
/// them on its message: the opt-out's reason, then each listed net's entry,
/// by its finding, the last of two of one net.
#[test]
fn the_marks_are_made_as_the_python_makes_them() {
    let mut found = report();
    found.wells.push(finding("vdd", true));
    let known = [(
        "vdd".to_string(),
        Listed {
            why: "a test's".to_string(),
            at_most: None,
        },
    )];
    let (_, marks) = judge(&found, "//t:block", "", &known);
    let mut expected = found.clone();
    expected.wells[2].known = "a test's".into();
    apply_marks(&mut found, &marks).unwrap();
    assert_eq!(found, expected);
    let mut none = Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        unchecked: "no DC state".into(),
        well_count: 1,
        ..Default::default()
    };
    let (_, marks) = judge(&none, "//t:block", "capacitors only", &[]);
    apply_marks(&mut none, &marks).unwrap();
    assert_eq!(none.unchecked, "capacitors only");
}

/// A mark that the Python's assignment raises at is refused with its class
/// and words, the marks before it made and nothing of it: a net that the
/// report doesn't have, and an index past the largest that Python reads.
#[test]
fn a_mark_that_the_python_raises_at_is_refused() {
    let base = report();
    let marks = |known: Vec<(usize, String)>| Marks {
        unchecked: Some("why".to_string()),
        known,
    };
    let mut found = base.clone();
    let refused = apply_marks(
        &mut found,
        &marks(vec![(1, "w".to_string()), (2, "x".to_string())]),
    );
    assert_eq!(
        refused.map_err(|r| r.python()),
        Err(("IndexError", "list index out of range".to_string()))
    );
    let mut expected = base.clone();
    expected.unchecked = "why".into();
    expected.wells[1].known = "w".into();
    assert_eq!(found, expected);
    let mut found = base.clone();
    let refused = apply_marks(&mut found, &marks(vec![(usize::MAX, "w".to_string())]));
    assert_eq!(
        refused.map_err(|r| r.python()),
        Err(("TypeError", "list indices must be integers".to_string()))
    );
    assert_eq!(found.unchecked, "why");
}

/// A block on sky130A with a 5 V well without the marker and a 1.8 V one
/// (high_voltage_wells_reading_test.py's `_report`).
fn sky130_report() -> Report {
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use quantity_rust_proto::ledare::Quantity;
    Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        well_count: 2,
        declared: vec!["the DC state typical".into()],
        no_activity: "biased at DC".into(),
        rule: buffa::MessageField::some(HighVoltageWellRule {
            well: "nwell".into(),
            above: buffa::MessageField::some(Quantity {
                value: Some(1.8),
                unit: Some("V".into()),
                ..Default::default()
            }),
            marker: "hvi".into(),
            supply_scale: 1.0,
            ..Default::default()
        }),
        source: "SkyWater's periphery rules".into(),
        conditions: "tt, 90 °C, vdd 1.8 V".into(),
        states: vec!["typical".into()],
        wells: vec![
            WellFinding {
                item: "vhigh".into(),
                wells: 1,
                volts: 5.0,
                above_v: 1.8,
                high: true,
                falls_short: true,
                x_um: 1.5,
                y_um: 2.0,
                state: "typical".into(),
                condition: "tt".into(),
                ..Default::default()
            },
            WellFinding {
                item: "vdd".into(),
                wells: 2,
                volts: 1.8,
                above_v: 1.8,
                state: "typical".into(),
                condition: "tt".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn a_net_that_falls_short_unlisted() {
    let (verdict, marks) = judge(&sky130_report(), "//t:block", "", &[]);
    assert_eq!(
        verdict,
        [
            "vhigh's wells are above 1.8 V without hvi over them, which known_violations doesn't \
             list on sky130A: vhigh, 1 well (0 marked), 5 V, above 1.8 V; typical at tt; unmarked \
             at (1.5, 2) um"
        ]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn listed_and_stale() {
    let mut found = sky130_report();
    let known = [(
        "vhigh".to_string(),
        Listed {
            why: "a test".to_string(),
            at_most: None,
        },
    )];
    let (verdict, marks) = judge(&found, "//t:block", "", &known);
    assert_eq!(verdict, Vec::<String>::new());
    apply_marks(&mut found, &marks).unwrap();
    assert_eq!(found.wells[0].known, "a test");
    let listed = [
        (
            "vhigh".to_string(),
            Listed {
                why: "a test".to_string(),
                at_most: None,
            },
        ),
        (
            "vdd".to_string(),
            Listed {
                why: "stale".to_string(),
                at_most: None,
            },
        ),
        (
            "nowhere".to_string(),
            Listed {
                why: "names nothing".to_string(),
                at_most: None,
            },
        ),
    ];
    let (problems, marks) = judge(&sky130_report(), "//t:block", "", &listed);
    assert_eq!(
        problems,
        [
            "known_violations lists nowhere, which no well that the check measures is on in block \
             on sky130A",
            "known_violations lists vdd, which no longer falls short: vdd, 2 wells (0 marked), \
             1.8 V, within 1.8 V; typical at tt; remove it from the list",
        ]
    );
    assert_eq!(
        marks.known,
        [(1, "stale".to_string()), (0, "a test".to_string())]
    );
}

#[test]
fn the_opt_out_is_refused_with_the_checks_key_and_what_it_reads() {
    let (verdict, marks) = judge(&sky130_report(), "//t:block", "logic", &[]);
    assert_eq!(
        verdict,
        [
            "//t:block's unchecked names electromigration ('logic'), which the high_voltage_wells \
             check follows, but its spec declares the DC state typical, at which the \
             high_voltage_wells check reads its wells' nets: remove it from its exceptions file, \
             or, where the file's other targets keep it, narrow its entry's `target` to them"
        ]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn a_rules_voltage_of_another_dimension_is_refused() {
    let mut found = sky130_report();
    let above = found
        .rule
        .get_or_insert_default()
        .above
        .get_or_insert_default();
    above.unit = Some("A".into());
    assert_eq!(
        summary(&found),
        Err("\"A\" doesn't convert to \"V\": they are of different dimensions".to_string())
    );
    found
        .rule
        .get_or_insert_default()
        .above
        .get_or_insert_default()
        .value = None;
    assert_eq!(
        summary(&found),
        Err("a quantity without its value".to_string())
    );
}

#[test]
fn summary_what_it_says() {
    let text = summary(&sky130_report()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "High-voltage wells of block on sky130A, held to SkyWater's periphery rules: every \
             nwell on a net above 1.8 V covered by hvi",
            "  At the DC states typical, at tt, 90 °C, vdd 1.8 V, each net's highest:",
            "    vhigh, 1 well (0 marked), 5 V, above 1.8 V; typical at tt; unmarked at (1.5, 2) \
             um",
            "    vdd, 2 wells (0 marked), 1.8 V, within 1.8 V; typical at tt",
            "  1 net short",
            "    vhigh, 1 well (0 marked), 5 V, above 1.8 V; typical at tt; unmarked at (1.5, 2) \
             um",
        ]
    );
}

#[test]
fn summary_an_activitys_time_into_its_period() {
    let mut found = sky130_report();
    found.activities.push("toggling".into());
    found.wells[1].state = "toggling".into();
    found.wells[1].time_s = Some(2.5e-9);
    let text = summary(&found).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "High-voltage wells of block on sky130A, held to SkyWater's periphery rules: every \
             nwell on a net above 1.8 V covered by hvi",
            "  At the DC states typical and over the periods of the activities toggling, at tt, \
             90 °C, vdd 1.8 V, each net's highest:",
            "    vhigh, 1 well (0 marked), 5 V, above 1.8 V; typical at tt; unmarked at (1.5, 2) \
             um",
            "    vdd, 2 wells (0 marked), 1.8 V, within 1.8 V; toggling at tt, 2.5 ns into its \
             period",
            "  1 net short",
            "    vhigh, 1 well (0 marked), 5 V, above 1.8 V; typical at tt; unmarked at (1.5, 2) \
             um",
        ]
    );
    found.states.clear();
    let text = summary(&found).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1],
        "  Over the periods of the activities toggling, at tt, 90 °C, vdd 1.8 V, each net's \
         highest:"
    );
}
