// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier verdict held to hot_carriers_reading.py's words and
//! marks, on hot_carriers_reading_test.py's report, which the parity probe
//! held to base's; that test held the binding to them until 16i-15j
//! deleted both.

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use hot_carriers_report_rust_proto::ledare::HotCarrierDevice;
use pool_reading::Listed;

use super::*;

fn estimated_figure(estimate: &str, field: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        hazard: "hot_carriers".into(),
        field: field.into(),
        estimate: estimate.into(),
        firmness: "Ledare's rough estimate".into(),
        held,
        ..Default::default()
    }
}

fn point(current_ua: f64, volts: f64, beyond_v: f64) -> Point {
    Point {
        current_ua,
        volts,
        beyond_v,
        state: "cycling".into(),
        ..Default::default()
    }
}

fn found(item: &str, value: f64, beyond_v: f64, current_ua: f64) -> Finding {
    Finding {
        item: item.into(),
        value,
        beyond_v,
        limit: 1.815,
        ratio: value / 1.815,
        over: true,
        current_ua,
        estimates: vec![
            "estimated_hot_carriers".into(),
            "estimated_hot_carriers_current".into(),
        ],
        ..Default::default()
    }
}

/// hot_carriers_reading_test.py's `_report`: an NMOS, M1, both of whose
/// findings are over half of 3.63 V.
fn report() -> Report {
    let mut device = HotCarrierDevice {
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        length_um: 0.28,
        width_um: 1.0,
        floor_ua: 1e2 * 1e-3 / 0.28,
        forward: vec![point(50.0, 3.0, 2.997)],
        reverse: vec![point(1.0, 2.5, 2.4975)],
        ..Default::default()
    };
    *device.drain.get_or_insert_default() = found("M1: V_DS", 3.0, 2.997, 50.0);
    *device.bidirectional.get_or_insert_default() = found("M1: bidirectional", 2.5, 2.4975, 1.0);
    Report {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the activity cycling".into()],
        source: "GF180MCU design manual, 14.1.4.1 a, b and e".into(),
        guideline: true,
        activities: vec!["cycling".into()],
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 1,
        devices: vec![device],
        estimated: vec![
            estimated_figure("estimated_hot_carriers", "drain", 2),
            estimated_figure("estimated_hot_carriers_current", "current", 2),
        ],
        ..Default::default()
    }
}

fn known(entries: &[(&str, &str, Option<f64>)]) -> Vec<(String, Listed)> {
    entries
        .iter()
        .map(|(name, why, at_most)| {
            (
                (*name).to_string(),
                Listed {
                    why: (*why).to_string(),
                    at_most: *at_most,
                },
            )
        })
        .collect()
}

#[test]
fn a_finding_is_described_as_the_python_describes_it() {
    let found = report();
    let device = &found.devices[0];
    assert_eq!(
        describe(device, &device.drain),
        "M1: V_DS, 1.65 of 1.815 V: 3 V while it conducts 50 uA (core nmos, 1 / 0.28 um, \
         conducting at 0.3571 uA)"
    );
    assert_eq!(
        describe(device, &device.bidirectional),
        "M1: bidirectional, 1.38 of 1.815 V: 2.5 V while it conducts 1 uA its weaker way (core \
         nmos, 1 / 0.28 um, conducting at 0.3571 uA)"
    );
}

#[test]
fn a_listed_finding_is_marked() {
    let mut found = report();
    let mut events = Vec::new();
    let verdict = judge(
        &mut found,
        "//t",
        "",
        &known(&[
            ("M1: V_DS", "needed", Some(1.66)),
            ("M1: bidirectional", "needed", None),
        ]),
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    assert_eq!(
        verdict,
        [
            "M1: bidirectional is 1.38 of its figure, more than the 0 that guideline_declines \
          accepts: M1: bidirectional, 1.38 of 1.815 V: 2.5 V while it conducts 1 uA its weaker \
          way (core nmos, 1 / 0.28 um, conducting at 0.3571 uA)"
        ]
    );
    // In the order of their items' code points: "V" before "b".
    assert_eq!(
        events,
        [
            Event::Known {
                device: 0,
                which: Which::Drain,
                why: "needed".to_string(),
                at_most: 1.66,
            },
            Event::Known {
                device: 0,
                which: Which::Bidirectional,
                why: "needed".to_string(),
                at_most: 0.0,
            },
        ]
    );
}

#[test]
fn an_own_fraction_holds_each_finding_in_order() {
    let mut found = report();
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_hot_carriers", "why".to_string());
    let mut own = Dict::new();
    own.set("", 0.9);
    taken.figures.set("estimated_hot_carriers", own);
    let mut events = Vec::new();
    let problems = as_taken(&mut found, &taken, &mut events).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let limit = 0.9 * (1.815 / 0.5);
    let (ratio, over) = (3.0 / limit, false);
    assert_eq!(
        events,
        [
            Event::Own {
                estimate: "estimated_hot_carriers".into(),
                estimated: 0.5,
                figure: 0.9,
                unit: "of the most V_DS",
                why: "why".to_string(),
            },
            Event::Floor {
                device: 0,
                floor_ua: 100.0 * 1e-3 * 1.0 / 0.28,
            },
            // a's at the way of the greatest V_DS beyond its tolerance, the
            // forward one; e's at the least, the reverse one.
            Event::Hold {
                device: 0,
                which: Which::Drain,
                limit,
                point: Some((Way::Forward, 0, ratio, over)),
            },
            Event::Hold {
                device: 0,
                which: Which::Bidirectional,
                limit,
                point: Some((Way::Reverse, 0, 2.5 / limit, false)),
            },
        ]
    );
    assert_eq!(applied(&found), (0.9, 100.0));
}

#[test]
fn a_decline_leaves_every_finding_unchecked() {
    let mut found = report();
    let mut taken = Taken::default();
    taken
        .declined
        .set("estimated_hot_carriers_current", "for speed".to_string());
    let mut events = Vec::new();
    assert!(
        as_taken(&mut found, &taken, &mut events)
            .unwrap()
            .is_empty()
    );
    let why = "the target declines estimated_hot_carriers_current: for speed".to_string();
    assert_eq!(
        events,
        [
            Event::Declined {
                device: 0,
                which: Which::Drain,
                why: why.clone(),
            },
            Event::Declined {
                device: 0,
                which: Which::Bidirectional,
                why,
            },
        ]
    );
    assert!(summary(&found).contains("M1: V_DS: unchecked: the target declines"));
}

#[test]
fn a_division_by_zero_raises_after_the_marks_before_it() {
    let mut found = report();
    found.devices.push(HotCarrierDevice {
        length_um: 0.0,
        ..found.devices[0].clone()
    });
    let mut taken = Taken::default();
    let mut own = Dict::new();
    own.set("", 1e4);
    taken.figures.set("estimated_hot_carriers_current", own);
    let mut events = Vec::new();
    assert_eq!(
        as_taken(&mut found, &taken, &mut events),
        Err(DivisionByZero)
    );
    // The own figure, the first device's floor and holds, and nothing of
    // the second.
    assert_eq!(events.len(), 4);
    assert!(matches!(events[3], Event::Hold { device: 0, .. }));
    // And of the estimate's fraction, at the first finding held.
    let mut found = report();
    found.fraction = 0.0;
    let mut events = Vec::new();
    assert_eq!(
        as_taken(&mut found, &taken, &mut events),
        Err(DivisionByZero)
    );
    assert_eq!(events.len(), 2);
}

#[test]
fn what_to_list_stands_two_tolerances_above_each_ratio() {
    let mut found = report();
    judged(&mut found, &[], &Taken::default());
    assert_eq!(
        to_list(&found, &known(&[]), "").unwrap(),
        "To accept them on gf180mcuD, in the target's exceptions file:\nguideline_decline {\n  \
         check: \"hot_carriers\"\n  pdk: \"gf180mcuD\"\n  why: \"<why>\"\n  item { name: \"M1: \
         V_DS\" at_most: 1.66 }\n  item { name: \"M1: bidirectional\" at_most: 1.39 }\n}"
    );
    let mut infinite = report();
    infinite.devices[0].drain.get_or_insert_default().ratio = f64::INFINITY;
    assert_eq!(to_list(&infinite, &known(&[]), ""), Err(Raised::Overflow));
    infinite.devices[0].drain.get_or_insert_default().ratio = f64::NAN;
    assert_eq!(to_list(&infinite, &known(&[]), ""), Err(Raised::NotANumber));
    infinite.devices[0].drain.get_or_insert_default().limit = 0.0;
    assert_eq!(
        to_list(&infinite, &known(&[]), ""),
        Err(Raised::ZeroDivision)
    );
}

#[test]
fn a_hundredth_up_has_no_sign_of_zero() {
    let below = Finding {
        ratio: -0.003,
        limit: 1.0,
        ..Default::default()
    };
    assert_eq!(at_most(&below).map(|v| v.to_bits()), Ok(0.0f64.to_bits()));
}

fn own_figure(estimate: &str, figure: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set(estimate, "why".to_string());
    let mut own = Dict::new();
    own.set("", figure);
    taken.figures.set(estimate, own);
    taken
}

/// Of a way's frontier, the last point at the floor or above holds.
#[test]
fn the_last_conducting_point_of_a_way_holds() {
    let mut found = report();
    found.devices[0].forward = vec![point(50.0, 3.0, 2.997), point(40.0, 3.1, 3.05)];
    let mut events = Vec::new();
    as_taken(
        &mut found,
        &own_figure("estimated_hot_carriers", 0.9),
        &mut events,
    )
    .unwrap();
    assert!(
        matches!(
            events[2],
            Event::Hold {
                which: Which::Drain,
                point: Some((Way::Forward, 1, _, _)),
                ..
            }
        ),
        "{:?}",
        events[2]
    );
}

/// A figure within a relative 1e-9 of the estimate's is the estimate's own.
#[test]
fn an_own_figure_within_isclose_is_refused() {
    let mut found = report();
    let mut events = Vec::new();
    let problems = as_taken(
        &mut found,
        &own_figure("estimated_hot_carriers", 0.5 * (1.0 + 1e-10)),
        &mut events,
    )
    .unwrap();
    assert_eq!(
        problems,
        [
            "the target gives estimated_hot_carriers's own figure, 0.5 of the most V_DS, on \
          gf180mcuD: a block overrides an estimate with a figure of its own, or takes it"
        ]
    );
}

/// A finding that nothing judges already keeps its reason.
#[test]
fn a_decline_leaves_an_unchecked_finding_as_it_is() {
    let mut found = report();
    found.devices[0].drain.get_or_insert_default().unchecked = "no figure".into();
    let mut taken = Taken::default();
    taken
        .declined
        .set("estimated_hot_carriers", "for speed".to_string());
    let mut events = Vec::new();
    as_taken(&mut found, &taken, &mut events).unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        events[0],
        Event::Declined {
            which: Which::Bidirectional,
            ..
        }
    ));
}

/// `entry.at_most or 0.0`: a pin of -0.0 is nought's, of no sign.
#[test]
fn a_pin_of_minus_nought_is_nought() {
    let mut found = report();
    let mut events = Vec::new();
    judge(
        &mut found,
        "//t",
        "",
        &known(&[("M1: V_DS", "w", Some(-0.0))]),
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    let Event::Known { at_most, .. } = events[0] else {
        panic!("{events:?}");
    };
    assert_eq!(at_most.to_bits(), 0.0f64.to_bits());
}

/// An entry that accepts the ratio exactly needs no update.
#[test]
fn an_entry_at_its_ratio_needs_no_update() {
    let found = report();
    let ratio = found.devices[0].drain.ratio;
    let listed = to_list(
        &found,
        &known(&[
            ("M1: V_DS", "w", Some(ratio)),
            ("M1: bidirectional", "w", Some(2.0)),
        ]),
        "",
    )
    .unwrap();
    assert_eq!(listed, "");
}

/// Without a MOSFET, a decline that nothing rests on fails beside the
/// opt-out's verdict.
#[test]
fn without_a_mosfet_what_the_target_takes_is_judged() {
    let mut found = report();
    found.mosfets = 0;
    for e in &mut found.estimated {
        e.held = 0;
    }
    let mut taken = Taken::default();
    taken
        .declined
        .set("estimated_hot_carriers", "why".to_string());
    let mut events = Vec::new();
    let verdict = judge(&mut found, "//t", "", &known(&[]), &taken, &mut events).unwrap();
    assert_eq!(
        verdict,
        [
            "the target declines estimated_hot_carriers on gf180mcuD, but the hot carrier check \
          held nothing in the block to it: remove it"
        ]
    );
}

#[test]
fn the_summary_says_its_conditions() {
    let mut found = report();
    found.conditions = "tt, 27 °C".into();
    assert!(
        summary(&found)
            .contains("  At the DC states none and over the activities cycling, at tt, 27 °C\n")
    );
}

/// Names that join to nothing are none, as `", ".join(names) or "none"`
/// gives them.
#[test]
fn an_empty_name_is_none() {
    let mut found = report();
    found.states = vec![String::new()];
    found.activities = vec![String::new()];
    assert!(
        summary(&found).contains("  At the DC states none and over the activities none\n"),
        "{}",
        summary(&found)
    );
}

/// `round` to six places before `ceil`: a hundredth up from a ratio past
/// the sixth place's half, and not from one short of it.
#[test]
fn a_hundredth_up_rounds_at_the_sixth_place() {
    let at = |ratio: f64| {
        at_most(&Finding {
            ratio,
            limit: 1.0,
            ..Default::default()
        })
    };
    assert_eq!(at(145.000_000_51 / 100.0), Ok(1.46));
    assert_eq!(at(145.000_000_49 / 100.0), Ok(1.45));
}

// The cases that hot_carriers_reading_test.py held of the verdict through the
// binding and no Rust test held, each as it held it, moved here before
// 16i-15j's deletion of the binding.

/// hot_carriers_reading_test.py's `_stated`: `report`'s, its M1 stated
/// aging-critical: b's finding is a's, under its own item, and each estimate
/// holds three.
fn stated() -> Report {
    let mut found = report();
    found.aging_critical.push("M1".into());
    let device = &mut found.devices[0];
    device.aging_critical = device.drain.clone();
    device.aging_critical.get_or_insert_default().item = "M1: aging-critical".into();
    for e in &mut found.estimated {
        e.held = 3;
    }
    found
}

fn declining(estimate: &str, why: &str) -> Taken {
    let mut taken = Taken::default();
    taken.declined.set(estimate, why.to_string());
    taken
}

/// The verdict's words of `found`, judged with `entries` and `taken`.
fn judged(found: &mut Report, entries: &[(&str, &str, Option<f64>)], taken: &Taken) -> Vec<String> {
    let mut events = Vec::new();
    judge(found, "//t", "", &known(entries), taken, &mut events).unwrap()
}

/// `assertAlmostEqual(a, b)`'s test: equal, or their difference nought
/// rounded to seven places as Python's `round` rounds it, to the decimal
/// nearest its exact value, ties to the even (`format_fixed`).
fn almost_equal(a: f64, b: f64) -> bool {
    a == b
        || python_format::format_fixed((a - b).abs(), 7)
            .parse::<f64>()
            .expect("a float's digits")
            == 0.0
}

/// Python's `round(4.9e-8, 7)` is 0.0, and of 5.1e-8 and 7.5e-8, 1e-07.
#[test]
fn almost_equal_is_assert_almost_equal_s() {
    assert!(almost_equal(1.0, 1.0 + 4.9e-8));
    assert!(!almost_equal(1.0, 1.0 + 5.1e-8));
    assert!(!almost_equal(3.0, 3.0 + 7.5e-8));
    assert!(almost_equal(f64::INFINITY, f64::INFINITY));
    assert!(!almost_equal(f64::NAN, f64::NAN));
}

#[test]
fn a_finding_over_its_figure_that_nothing_lists_fails() {
    let verdict = judged(&mut report(), &[], &Taken::default());
    assert_eq!(verdict.len(), 2, "{verdict:?}");
    assert!(
        verdict[0].contains("M1: V_DS is over its figure"),
        "{}",
        verdict[0]
    );
    assert!(
        verdict[1].contains("M1: bidirectional is over its figure"),
        "{}",
        verdict[1]
    );
}

#[test]
fn a_listed_finding_is_accepted_and_marked() {
    let mut found = report();
    let verdict = judged(
        &mut found,
        &[
            ("M1: V_DS", "needed", Some(1.66)),
            ("M1: bidirectional", "needed", Some(1.38)),
        ],
        &Taken::default(),
    );
    assert!(verdict.is_empty(), "{verdict:?}");
    assert_eq!(
        (
            found.devices[0].drain.known.as_str(),
            found.devices[0].drain.at_most
        ),
        ("needed", 1.66)
    );
}

#[test]
fn the_printed_ratio_exceeds_the_pin_even_when_the_summary_rounds_to_it() {
    let mut report = report();
    report.devices[0].drain = found("M1: V_DS", 3.7573, 3.75354, 50.0).into();
    let verdict = judged(
        &mut report,
        &[("M1: V_DS", "needed", Some(2.07))],
        &Taken::default(),
    );
    assert!(
        verdict[0].contains("2.0701 of its figure, more than the 2.07"),
        "{verdict:?}"
    );
}

#[test]
fn more_over_than_the_entry_accepts_fails() {
    let verdict = judged(
        &mut report(),
        &[
            ("M1: V_DS", "needed", Some(1.5)),
            ("M1: bidirectional", "needed", Some(1.38)),
        ],
        &Taken::default(),
    );
    assert_eq!(verdict.len(), 1, "{verdict:?}");
    assert!(
        verdict[0].contains("more than the 1.5 that guideline_declines accepts"),
        "{}",
        verdict[0]
    );
}

#[test]
fn a_listing_that_names_nothing_measured_is_stale() {
    let mut found = report();
    let bidirectional = found.devices[0].bidirectional.get_or_insert_default();
    bidirectional.over = false;
    bidirectional.ratio = 0.5;
    let verdict = judged(
        &mut found,
        &[
            ("M1: V_DS", "needed", Some(1.66)),
            ("M1: bidirectional", "needed", Some(1.38)),
            ("M2: V_DS", "needed", Some(2.0)),
        ],
        &Taken::default(),
    );
    assert_eq!(verdict.len(), 2, "{verdict:?}");
    assert!(
        verdict[0].contains("M1: bidirectional, which is 0.5 of its figure"),
        "{}",
        verdict[0]
    );
    assert!(
        verdict[1].contains("M2: V_DS, which the hot carrier check doesn't measure"),
        "{}",
        verdict[1]
    );
}

/// An already-listed item whose bound is too low is an update rather than in
/// the new `guideline_decline`, and a target scopes the new one.
#[test]
fn what_to_list_updates_an_item_listed_too_low() {
    let mut found = report();
    judged(&mut found, &[], &Taken::default());
    let listed = to_list(
        &found,
        &known(&[("M1: V_DS", "already listed", Some(1.5))]),
        "stage_fast",
    )
    .unwrap();
    assert_eq!(
        listed.lines().collect::<Vec<_>>(),
        [
            "To accept them on gf180mcuD, in the target's exceptions file:",
            "guideline_decline {",
            "  check: \"hot_carriers\"",
            "  pdk: \"gf180mcuD\"",
            "  target: \"stage_fast\"",
            "  why: \"<why>\"",
            "  item { name: \"M1: bidirectional\" at_most: 1.39 }",
            "}",
            "To update existing items for hot_carriers on gf180mcuD:",
            "  item { name: \"M1: V_DS\" at_most: 1.66 }  # listed: \"already listed\"",
        ]
    );
}

/// Each finding rests on both estimates, so a decline of either leaves every
/// one unjudged, its reason in the report.
#[test]
fn a_decline_is_honoured_and_said_with_its_reason() {
    for name in ["estimated_hot_carriers", "estimated_hot_carriers_current"] {
        let mut found = report();
        let verdict = judged(
            &mut found,
            &[],
            &declining(name, "the least is needed for speed"),
        );
        assert!(verdict.is_empty(), "{name}: {verdict:?}");
        assert_eq!(findings(&found).len(), 2, "{name}");
        for (device, which) in findings(&found) {
            let judged = finding(&found.devices[device], which);
            assert!(!judged.over, "{name}");
            assert_eq!(
                judged.unchecked,
                format!("the target declines {name}: the least is needed for speed")
            );
        }
        assert!(
            summary(&found).contains("M1: V_DS: unchecked: the target declines"),
            "{name}"
        );
    }
}

#[test]
fn a_decline_of_what_nothing_rests_on_fails() {
    let mut found = report();
    for e in &mut found.estimated {
        e.held = 0;
    }
    let verdict = judged(&mut found, &[], &declining("estimated_hot_carriers", "why"));
    assert!(
        verdict[0].contains("held nothing in the block to it: remove it"),
        "{verdict:?}"
    );
}

/// 0.9 of 3.63 V, 3.267 V, above both of M1's V_DS: the estimate's figure
/// stays, the override recorded beside it with its reason, and the summary
/// says whose figure holds.
#[test]
fn the_target_s_own_fraction_holds_each_finding() {
    let mut found = report();
    let verdict = judged(&mut found, &[], &own_figure("estimated_hot_carriers", 0.9));
    assert!(verdict.is_empty(), "{verdict:?}");
    let device = &found.devices[0];
    assert!(
        almost_equal(device.drain.limit, 3.267),
        "{}",
        device.drain.limit
    );
    assert!(!device.drain.over);
    assert!(!device.bidirectional.over);
    assert_eq!(found.fraction, 0.5);
    let owned: Vec<(&str, f64, f64, &str)> = found
        .own_figures
        .iter()
        .map(|o| (o.estimate.as_str(), o.estimated, o.figure, o.why.as_str()))
        .collect();
    assert_eq!(owned, [("estimated_hot_carriers", 0.5, 0.9, "why")]);
    assert_eq!(applied(&found), (0.9, 100.0));
    let text = summary(&found);
    assert!(text.contains("above 0.9 of its class's most"), "{text}");
    assert!(
        text.contains(
            "against the block's own figure, 0.9 of the most V_DS, in place of the PDK package's \
             rough estimate, 0.5 of the most V_DS"
        ),
        "{text}"
    );
    assert!(!text.contains("above 0.5 of its class's most"), "{text}");
}

/// 10 uA a square, a floor of 35.7 uA: M1 conducts 50 uA from its drain to
/// its source, at 3 V, over its figure, but its 1 uA back no longer counts,
/// so that it is no longer bidirectional.
#[test]
fn the_target_s_own_floor_holds_each_finding() {
    let mut found = report();
    let verdict = judged(
        &mut found,
        &[("M1: V_DS", "needed", Some(1.66))],
        &own_figure("estimated_hot_carriers_current", 1e4),
    );
    assert!(verdict.is_empty(), "{verdict:?}");
    assert_eq!(found.na_per_square, 100.0);
    let text = summary(&found);
    assert!(
        text.contains(
            "against the block's own figure, 10000 nA a square, in place of the PDK package's \
             rough estimate, 100 nA a square"
        ),
        "{text}"
    );
    assert!(text.contains("It conducts at 10000 nA a square"), "{text}");
    let device = &found.devices[0];
    assert!(
        almost_equal(device.floor_ua, 1e4 * 1e-3 / 0.28),
        "{}",
        device.floor_ua
    );
    assert!(device.drain.over);
    assert!(!device.bidirectional.over);
    assert_eq!(device.bidirectional.value, 0.0);
}

#[test]
fn an_override_with_the_estimate_s_own_figure_fails() {
    let verdict = judged(
        &mut report(),
        &[
            ("M1: V_DS", "needed", Some(1.66)),
            ("M1: bidirectional", "needed", Some(1.38)),
        ],
        &own_figure("estimated_hot_carriers", 0.5),
    );
    assert_eq!(verdict.len(), 1, "{verdict:?}");
    assert!(
        verdict[0].contains("gives estimated_hot_carriers's own figure, 0.5"),
        "{}",
        verdict[0]
    );
}

/// hot_carriers_reading_test.py's `_BOTH`: both of M1's findings, listed.
const BOTH: [(&str, &str, Option<f64>); 2] = [
    ("M1: V_DS", "needed", Some(1.66)),
    ("M1: bidirectional", "needed", Some(1.39)),
];

/// A stated device's finding fails unlisted, is accepted listed, and is to
/// list as a's are.
#[test]
fn an_unlisted_aging_critical_finding_fails_and_a_listed_one_is_accepted() {
    let verdict = judged(&mut stated(), &BOTH, &Taken::default());
    assert_eq!(verdict.len(), 1, "{verdict:?}");
    assert!(
        verdict[0].contains("M1: aging-critical is over its figure"),
        "{}",
        verdict[0]
    );
    let mut found = stated();
    let mut all = BOTH.to_vec();
    all.push(("M1: aging-critical", "stated", Some(1.66)));
    assert!(judged(&mut found, &all, &Taken::default()).is_empty());
    assert_eq!(found.devices[0].aging_critical.known, "stated");
    let listed = to_list(&stated(), &known(&[]), "").unwrap();
    assert!(
        listed.contains("  item { name: \"M1: aging-critical\" at_most: 1.66 }"),
        "{listed}"
    );
}

#[test]
fn a_decline_of_the_fraction_leaves_an_aging_critical_finding_unjudged() {
    let mut found = stated();
    let verdict = judged(&mut found, &[], &declining("estimated_hot_carriers", "why"));
    assert!(verdict.is_empty(), "{verdict:?}");
    let aging = &found.devices[0].aging_critical;
    assert!(!aging.over);
    assert_eq!(
        aging.unchecked,
        "the target declines estimated_hot_carriers: why"
    );
}

/// b's rests on the current as a's does.
#[test]
fn a_decline_of_the_current_leaves_an_aging_critical_finding_unjudged() {
    let mut found = stated();
    let verdict = judged(
        &mut found,
        &[],
        &declining("estimated_hot_carriers_current", "why"),
    );
    assert!(verdict.is_empty(), "{verdict:?}");
    assert!(
        found.devices[0]
            .aging_critical
            .unchecked
            .contains("declines estimated_hot_carriers_current"),
        "{}",
        found.devices[0].aging_critical.unchecked
    );
}

/// 10 uA a square, a floor of 35.7 uA, above the 1 uA of the reverse: e's no
/// longer conducts both ways, and b's, as a's, is 50 uA at 3 V.
#[test]
fn the_target_s_own_floor_holds_an_aging_critical_finding_as_a_s() {
    let mut found = stated();
    judged(
        &mut found,
        &[],
        &own_figure("estimated_hot_carriers_current", 1e4),
    );
    let device = &found.devices[0];
    assert!(!device.bidirectional.over);
    assert!(device.aging_critical.over);
    assert!(
        almost_equal(device.aging_critical.value, 3.0),
        "{}",
        device.aging_critical.value
    );
}

/// 0.9 of 3.63 V, above M1's 3 V; and 0.8, 2.904 V, below it.
#[test]
fn the_target_s_own_fraction_holds_an_aging_critical_finding_as_a_s() {
    for (figure, over) in [(0.9, false), (0.8, true)] {
        let mut entries = Vec::new();
        if over {
            entries = BOTH.to_vec();
            entries.push(("M1: aging-critical", "s", Some(1.66)));
        }
        let mut found = stated();
        judged(
            &mut found,
            &entries,
            &own_figure("estimated_hot_carriers", figure),
        );
        let device = &found.devices[0];
        assert!(
            almost_equal(device.aging_critical.limit, figure * 3.63),
            "{figure}: {}",
            device.aging_critical.limit
        );
        assert_eq!(device.aging_critical.over, over, "{figure}");
        assert_eq!(device.aging_critical.ratio, device.drain.ratio, "{figure}");
    }
}

/// The marks in the entries' order, by their items' code points: "M1:
/// V_DS", then "M1: aging-critical", then "M1: bidirectional", each why as
/// the entry gives it.
#[test]
fn marks_are_in_item_order() {
    let entries = known(&[
        ("M1: V_DS", "needed", Some(1.66)),
        ("M1: aging-critical", "stated", Some(1.5)),
        ("M1: bidirectional", "needed", Some(1.38)),
    ]);
    let mut events = Vec::new();
    judge(
        &mut stated(),
        "//t",
        "",
        &entries,
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    assert_eq!(
        events,
        [
            Event::Known {
                device: 0,
                which: Which::Drain,
                why: "needed".to_string(),
                at_most: 1.66,
            },
            Event::Known {
                device: 0,
                which: Which::AgingCritical,
                why: "stated".to_string(),
                at_most: 1.5,
            },
            Event::Known {
                device: 0,
                which: Which::Bidirectional,
                why: "needed".to_string(),
                at_most: 1.38,
            },
        ]
    );
}

#[test]
fn the_summary_names_the_stated_devices() {
    assert!(summary(&stated()).contains("  Stated aging-critical: M1"));
    assert!(summary(&report()).contains("  No device stated aging-critical"));
}

/// A block whose spec declares nothing opts out, or fails with what to add.
#[test]
fn a_block_whose_spec_declares_nothing_opts_out() {
    let mut found = Report {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        no_operating_point: "r".into(),
        no_activity: "r".into(),
        mosfets: 1,
        ..Default::default()
    };
    let mut events = Vec::new();
    let verdict = judge(
        &mut found,
        "//t",
        "",
        &known(&[]),
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    assert!(
        verdict[0]
            .contains("unchecked { check: \"electromigration\" target: \"t\" why: \"<why>\" }"),
        "{verdict:?}"
    );
    let verdict = judge(
        &mut found,
        "//t",
        "nothing to read",
        &known(&[]),
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    assert!(verdict.is_empty(), "{verdict:?}");
}

/// Nothing is at risk without a MOSFET, with a spec or without one: no
/// opt-out, the electromigration check's changes nothing, and the summary
/// says so.
#[test]
fn a_block_without_a_mosfet() {
    let mut found = Report {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        source: "s".into(),
        guideline: true,
        ..Default::default()
    };
    let mut events = Vec::new();
    for opt_out in ["", "nothing to read"] {
        let verdict = judge(
            &mut found,
            "//t",
            opt_out,
            &known(&[]),
            &Taken::default(),
            &mut events,
        )
        .unwrap();
        assert!(verdict.is_empty(), "{verdict:?}");
    }
    assert_eq!(found.unchecked, "");
    assert_eq!(
        summary(&found),
        "Hot carriers of toy on gf180mcuD, held to s, a guideline\n  No MOSFET"
    );
}

#[test]
fn hot_carriers_section_respects_item_basis_in_problems_and_to_list() {
    let mut found = report();
    let section = |item: &str| {
        if item == "M1: V_DS" {
            Section::KnownViolations
        } else {
            Section::GuidelineDeclines
        }
    };
    let problems = known_problems_with_section(
        &mut found,
        &[],
        &pool_reading::InheritanceNotes::default(),
        &mut Vec::new(),
        &section,
    );
    assert!(
        problems[0].contains("which known_violations doesn't list on gf180mcuD"),
        "{problems:?}"
    );
    assert!(
        problems[1].contains("which guideline_declines doesn't list on gf180mcuD"),
        "{problems:?}"
    );
    let listed = to_list_with_section(&found, &[], "stage_fast", &section).unwrap();
    assert_eq!(
        listed.lines().collect::<Vec<_>>(),
        [
            "To accept them on gf180mcuD, in the target's exceptions file:",
            "guideline_decline {",
            "  check: \"hot_carriers\"",
            "  pdk: \"gf180mcuD\"",
            "  target: \"stage_fast\"",
            "  why: \"<why>\"",
            "  item { name: \"M1: bidirectional\" at_most: 1.39 }",
            "}",
            "known_violation {",
            "  check: \"hot_carriers\"",
            "  pdk: \"gf180mcuD\"",
            "  target: \"stage_fast\"",
            "  why: \"<why>\"",
            "  item { name: \"M1: V_DS\" at_most: 1.66 }",
            "}",
        ]
    );
}
