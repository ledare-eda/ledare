//! The hot carrier verdict held to hot_carriers_reading.py's words and
//! marks, on hot_carriers_reading_test.py's report; that test holds the
//! binding to them, and the parity probe to base's.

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

fn words(all: &[Bytes]) -> Vec<String> {
    all.iter()
        .map(|w| String::from_utf8(w.clone()).unwrap())
        .collect()
}

fn known(entries: &[(&str, &str, Option<f64>)]) -> Vec<(Bytes, Listed)> {
    entries
        .iter()
        .map(|(name, why, at_most)| {
            (
                name.as_bytes().to_vec(),
                Listed {
                    why: why.as_bytes().to_vec(),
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
        b"//t",
        b"",
        &known(&[
            ("M1: V_DS", "needed", Some(1.66)),
            ("M1: bidirectional", "needed", None),
        ]),
        &Taken::default(),
        &mut events,
    )
    .unwrap();
    assert_eq!(
        words(&verdict),
        [
            "M1: bidirectional is 1.38 of its figure, more than the 0 that the exceptions file \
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
                why: b"needed".to_vec(),
                at_most: 1.66,
            },
            Event::Known {
                device: 0,
                which: Which::Bidirectional,
                why: b"needed".to_vec(),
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
        .set(b"estimated_hot_carriers", b"why".to_vec());
    let mut own = Dict::new();
    own.set(b"", 0.9);
    taken.figures.set(b"estimated_hot_carriers", own);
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
                why: b"why".to_vec(),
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
        .set(b"estimated_hot_carriers_current", b"for speed".to_vec());
    let mut events = Vec::new();
    assert!(
        as_taken(&mut found, &taken, &mut events)
            .unwrap()
            .is_empty()
    );
    let why = b"the target declines estimated_hot_carriers_current: for speed".to_vec();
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
    own.set(b"", 1e4);
    taken.figures.set(b"estimated_hot_carriers_current", own);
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
    let found = report();
    assert_eq!(
        String::from_utf8(to_list(&found, &known(&[]), b"").unwrap()).unwrap(),
        "To accept them on gf180mcuD, in the target's exceptions file:\nguideline_decline {\n  \
         check: \"hot_carriers\"\n  pdk: \"gf180mcuD\"\n  why: \"<why>\"\n  item { name: \"M1: \
         V_DS\" at_most: 1.66 }\n  item { name: \"M1: bidirectional\" at_most: 1.39 }\n}"
    );
    let mut infinite = report();
    infinite.devices[0].drain.get_or_insert_default().ratio = f64::INFINITY;
    assert_eq!(to_list(&infinite, &known(&[]), b""), Err(Raised::Overflow));
    infinite.devices[0].drain.get_or_insert_default().ratio = f64::NAN;
    assert_eq!(
        to_list(&infinite, &known(&[]), b""),
        Err(Raised::NotANumber)
    );
    infinite.devices[0].drain.get_or_insert_default().limit = 0.0;
    assert_eq!(
        to_list(&infinite, &known(&[]), b""),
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

fn own_figure(estimate: &[u8], figure: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set(estimate, b"why".to_vec());
    let mut own = Dict::new();
    own.set(b"", figure);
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
        &own_figure(b"estimated_hot_carriers", 0.9),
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
        &own_figure(b"estimated_hot_carriers", 0.5 * (1.0 + 1e-10)),
        &mut events,
    )
    .unwrap();
    assert_eq!(
        words(&problems),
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
        .set(b"estimated_hot_carriers", b"for speed".to_vec());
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
        b"//t",
        b"",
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
    let listed = String::from_utf8(
        to_list(
            &found,
            &known(&[
                ("M1: V_DS", "w", Some(ratio)),
                ("M1: bidirectional", "w", Some(2.0)),
            ]),
            b"",
        )
        .unwrap(),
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
        .set(b"estimated_hot_carriers", b"why".to_vec());
    let mut events = Vec::new();
    let verdict = judge(&mut found, b"//t", b"", &known(&[]), &taken, &mut events).unwrap();
    assert_eq!(
        words(&verdict),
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
