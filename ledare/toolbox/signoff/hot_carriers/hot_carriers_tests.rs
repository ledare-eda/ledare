// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's measuring on plain data, of each PDK's
//! descriptor as the build compiles it and of its figures filled from
//! Ledare's estimates as the check's program reads them: a channel's
//! squares, of its fingers and its multiples, and its current at a DC
//! state, what enters at one terminal and leaves at the other; each MOSFET
//! at its class's least length against the figures of 14.1.4.1 a and e on
//! both PDKs (`device_findings`), over an activity's period and at a DC
//! state, named by its instances, a longer one not held, a multiple's
//! floor, either way of a PMOS, each way of an NMOS, and the frontier of
//! the most V_DS at each current; b's of a device that a module states
//! aging-critical, at its floor to the last double; and the inverter's
//! channels where its terminals' currents mislead, as signoff/channels.py
//! gave them (channels_test.py read them). And what hot_carriers_test.py,
//! which holds the check through its extension, reached only with care:
//! squares rounded once past 2^53 and a length of 0; NumPy's `where`,
//! `sign` and `minimum` of NaNs and zeros; NumPy's broadcasting and
//! indexing errors of a period's arrays; the frontier's order, and of a
//! period of one dimension in one pass as of its arrays; Python's
//! `max` and `min` of ties; the stated walk's refusals; and the channels of
//! a file, their failures and a device without its current.

use super::*;

use buffa::{EnumValue, Message};
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use channels_part_rust_proto::ledare::ChannelsPart;
use channels_part_rust_proto::ledare::channels_part::{
    Array as ChannelsArray, Device as ChannelsDevice, Named, Period as ChannelsPeriod,
};
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{
    AgingCritical, Device, Instance, Intent, Module, Netlist, intent,
};
use hot_carriers_config_rust_proto::ledare::HotCarriersConfig;
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Held, HeldDevice, Reading,
};

fn mosfet(finger_width_nm: i64, fingers: i32, length_nm: i64) -> Mosfet {
    Mosfet {
        finger_width_nm,
        fingers,
        multiplier: 1,
        length_nm,
        ..Default::default()
    }
}

#[test]
fn squares_rounded_once_and_a_length_of_none() {
    // 2**60 + 1 nm over 280: Python's quotient, rounded once.
    let wide = mosfet((1 << 60) + 1, 1000, 280);
    assert_eq!(
        squares(&wide).unwrap().to_bits(),
        python_int::true_division_by(((1i128 << 60) + 1) * 1000, 280).to_bits()
    );
    assert_eq!(squares(&mosfet(1000, 0, 280)).unwrap(), 1000.0 / 280.0);
    assert_eq!(squares(&mosfet(1000, 1, -500)).unwrap(), -2.0);
    let refused = squares(&mosfet(1000, 1, 0)).unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (Class::ZeroDivisionError, "division by zero")
    );
}

/// A channel's squares, its width over its length, count its fingers and
/// its multiples: two fingers of 0.5 um at 0.28 um, and three multiples of
/// them.
#[test]
fn a_channels_squares_count_its_fingers_and_multiples() {
    almost_equal(
        squares(mosfet_of(&m1(Polarity::NMOS, 280, 1))).unwrap(),
        1000.0 / 280.0,
    );
    almost_equal(
        squares(mosfet_of(&m1(Polarity::NMOS, 280, 3))).unwrap(),
        3000.0 / 280.0,
    );
}

/// A DC state's channel current, what enters at one terminal and leaves
/// at the other, the lesser of the two, positive from the drain to the
/// source, none where both enter; of NaNs and zeros as NumPy's `where`,
/// `sign` and `minimum` give it; NumPy's error of shapes that don't
/// broadcast; and arrays of two dimensions broadcast as NumPy broadcasts
/// them.
#[test]
fn through_as_numpy_computes_it() {
    // The source's the lesser, then the drain's, and both entering.
    let found = through(&line(&[5e-5, -2e-5, 3e-5]), &line(&[-4e-5, 3e-5, 1e-5])).unwrap();
    assert_eq!(
        (found.values, found.shape),
        (vec![4e-5, -2e-5, 0.0], vec![3])
    );
    let found = through(
        &line(&[2e-6, -2e-6, 1e-5, 0.0, -0.0, f64::NAN]),
        &line(&[-1e-6, 3e-6, 2e-6, 1.0, -1.0, 1.0]),
    )
    .unwrap()
    .values;
    assert_eq!(&found[..5], &[1e-6, -2e-6, 0.0, 0.0, 0.0]);
    // NaN * 1.0 isn't below 0: 0.0, as `where` chose.
    assert_eq!(found[5], 0.0);
    let found = through(&line(&[f64::NAN]), &line(&[-1.0])).unwrap();
    assert_eq!(found.values, vec![0.0]);
    let refused = through(&line(&[1.0, 2.0, 3.0]), &line(&[1.0, 2.0])).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) "
    );
    // One value is taken at every time, as NumPy broadcasts it.
    assert_eq!(
        through(&line(&[2.0]), &line(&[-1.0, -3.0])).unwrap().values,
        vec![1.0, 2.0]
    );
    // Of two dimensions, broadcast as NumPy broadcast them.
    let column = Nd::of(vec![2.0, -3.0], vec![2, 1]);
    let found = through(&column, &line(&[-1.0, 4.0])).unwrap();
    assert_eq!(
        (found.values, found.shape),
        (vec![1.0, 0.0, 0.0, -3.0], vec![2, 2])
    );
}

fn at(state: &str) -> At {
    At {
        state: state.to_string(),
        condition: "tt".to_string(),
    }
}

fn period<'a>(at: &'a At, times: &[f64], current: &[f64], d: &[f64], s: &[f64]) -> Period<'a> {
    Period {
        at,
        times: Nd::line(times.to_vec()),
        current: Nd::line(current.to_vec()),
        drain_v: Nd::line(d.to_vec()),
        source_v: Nd::line(s.to_vec()),
        reltol: TRANSIENT_RELTOL,
    }
}

fn line(values: &[f64]) -> Nd<f64> {
    Nd::line(values.to_vec())
}

#[test]
fn a_frontier_of_currents_falling_and_voltages_rising() {
    let (early, late) = (at("a"), at("b"));
    let periods = [
        period(
            &early,
            &[0.0, 1.0, 2.0],
            &[3e-3, 1e-3, f64::NAN],
            &[1.0, 3.0, 9.0],
            &[0.0, 0.0, 0.0],
        ),
        // As far beyond at a lower current: not a frontier's point.
        period(&late, &[0.0, 1.0], &[2e-3, 5e-4], &[1.0, 3.5], &[0.0, 0.0]),
    ];
    let found = frontier(&periods, 1.0).unwrap();
    let points: Vec<(f64, f64, &str)> = found
        .iter()
        .map(|p| (p.current_ua, p.volts, p.state.as_str()))
        .collect();
    assert_eq!(
        points,
        vec![
            (3e-3 * 1e6, 1.0, "a"),
            (1e-3 * 1e6, 3.0, "a"),
            (5e-4 * 1e6, 3.5, "b")
        ]
    );
    // Reversed, nothing conducts the other way.
    assert!(frontier(&periods, -1.0).unwrap().is_empty());
}

/// Of a seeded generator, the next of `palette`: a period's values among
/// zeros of either sign, NaNs, infinities, and drain voltages at their
/// tolerance's edge, where a sample is or isn't beyond it to the last bit.
fn drawn(state: &mut u64, palette: &[f64]) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    palette[(*state % palette.len() as u64) as usize]
}

#[test]
fn a_period_of_one_dimension_measured_in_one_pass_as_by_its_arrays() {
    // The drain's voltages about where |V_DS| meets its tolerance with the
    // source at 0, d = reltol * d + 2 * VNTOL, a few ulps either side, of
    // each reltol: some equal to it, which `>` leaves out.
    let mut edges = Vec::new();
    for reltol in [STATIC_RELTOL, TRANSIENT_RELTOL] {
        let root = 2.0 * VNTOL / (1.0 - reltol);
        let mut d = root;
        for _ in 0..8 {
            d = f64::from_bits(d.to_bits() - 1);
        }
        for _ in 0..17 {
            edges.push(d);
            edges.push(-d);
            d = f64::from_bits(d.to_bits() + 1);
        }
    }
    let currents = [
        0.0,
        -0.0,
        1e-3,
        -1e-3,
        2e-3,
        1e-3,
        5e-4,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MIN_POSITIVE,
    ];
    let mut volts = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        3.3,
        -3.3,
        1e-9,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    volts.extend(&edges);
    let sources = [0.0, -0.0, 0.0, 1.0, -1.0, f64::NAN, f64::INFINITY];
    let states = [at("a"), at("b")];
    let mut state = 0x9e37_79b9_7f4a_7c15;
    let (mut points, mut beyond_edge, mut at_edge) = (0, 0, 0);
    for case in 0..400 {
        let n = case % 23;
        let mut series =
            |palette: &[f64]| -> Vec<f64> { (0..n).map(|_| drawn(&mut state, palette)).collect() };
        let times: Vec<f64> = (0..n).map(|k| k as f64 * 1e-9).collect();
        let current = series(&currents);
        let d = series(&volts);
        // The source mostly at 0, so that the drain meets its edge.
        let s: Vec<f64> = series(&sources)
            .into_iter()
            .map(|v| if case % 3 == 0 { v } else { 0.0 })
            .collect();
        let mut held = period(&states[case % 2], &times, &current, &d, &s);
        held.reltol = [STATIC_RELTOL, TRANSIENT_RELTOL][case % 4 / 2];
        // What `frontier` measures in one pass.
        assert_eq!(one_dimensional(&held), Some(n));
        for sign in [1.0, -1.0] {
            let (mut once, mut arrays) = (Vec::new(), Vec::new());
            line_points(&held, sign, n, &mut once);
            array_points(&held, sign, &mut arrays).unwrap();
            let bits = |found: &[Point<'_>]| -> Vec<(u64, u64, u64, *const At, u64)> {
                found
                    .iter()
                    .map(|&(c, v, p, at, t)| {
                        (
                            c.to_bits(),
                            v.to_bits(),
                            p.to_bits(),
                            at as *const At,
                            t.to_bits(),
                        )
                    })
                    .collect()
            };
            assert_eq!(bits(&once), bits(&arrays), "case {case}, sign {sign}");
            points += once.len();
            for k in 0..n {
                let vds = sign * (d[k] - s[k]);
                let within = held.reltol * (d[k].abs() + s[k].abs()) + 2.0 * VNTOL;
                if sign * current[k] > 0.0 && edges.contains(&d[k]) && s[k] == 0.0 {
                    beyond_edge += usize::from(vds > within);
                    at_edge += usize::from(vds == within);
                }
            }
        }
    }
    // The cases reach what they hold: points of either way, beyond the
    // edge and at it.
    assert!(points > 400, "{points}");
    assert!(beyond_edge > 10 && at_edge > 0, "{beyond_edge} {at_edge}");
}

#[test]
fn a_series_shorter_than_its_shape_is_measured_by_its_arrays() {
    // A current of one sample by its shape and none by its values, as a
    // Rust caller may build it, which no file's readings give: the arrays'
    // path, which finds nothing, where the one pass would index past it.
    let here = at("a");
    let mut short = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    short.current = Nd::of(vec![], vec![1]);
    let mut arrays = Vec::new();
    array_points(&short, 1.0, &mut arrays).unwrap();
    assert!(arrays.is_empty());
    assert_eq!(frontier(std::slice::from_ref(&short), 1.0), Ok(vec![]));
    assert_eq!(one_dimensional(&short), None);
    // So of each series, and of values beyond the shape.
    for k in 0..4 {
        for values in [vec![], vec![1.0, 1.0]] {
            let mut held = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
            let series = [
                &mut held.current,
                &mut held.drain_v,
                &mut held.source_v,
                &mut held.times,
            ];
            *series.into_iter().nth(k).unwrap() = Nd::of(values.clone(), vec![1]);
            assert_eq!(one_dimensional(&held), None, "series {k}, {values:?}");
        }
    }
}

#[test]
fn a_periods_arrays_refused_as_numpy_refused_them() {
    let early = at("a");
    // A drain's voltages of another length than its source's.
    let refused = frontier(
        &[period(
            &early,
            &[0.0],
            &[1.0],
            &[1.0, 2.0],
            &[0.0, 0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (2,) (3,) "
    );
    // A current of another length than the voltages'.
    let refused = frontier(
        &[period(
            &early,
            &[0.0, 1.0],
            &[1.0, 1.0, 1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) "
    );
    // A current of one value, taken at every time, which its index then
    // refuses past the first.
    let refused = frontier(
        &[period(
            &early,
            &[0.0, 1.0],
            &[1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (
            Class::IndexError,
            "index 1 is out of bounds for axis 0 with size 1"
        )
    );
    // Fewer times than values.
    let refused = frontier(
        &[period(
            &early,
            &[0.0],
            &[1.0, 1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "index 1 is out of bounds for axis 0 with size 1"
    );
}

fn point(current_ua: f64, beyond_v: f64, state: &str) -> HotCarrierPoint {
    HotCarrierPoint {
        current_ua,
        volts: beyond_v + 0.1,
        beyond_v,
        state: state.to_string(),
        ..Default::default()
    }
}

#[test]
fn of_two_ways_as_far_the_first() {
    let device = HotCarrierDevice {
        forward: vec![point(10.0, 1.0, "f")],
        reverse: vec![point(10.0, 1.0, "r")],
        floor_ua: 5.0,
        ..Default::default()
    };
    assert_eq!(drain_finding(&device, 2.0, "M1: V_DS").state, "f");
    assert_eq!(
        bidirectional_finding(&device, 2.0, "M1: bidirectional").state,
        "f"
    );
    // Below the floor, neither way conducts.
    let low = HotCarrierDevice {
        floor_ua: 11.0,
        ..device.clone()
    };
    assert_eq!(drain_finding(&low, 2.0, "M1: V_DS").state, "");
    // One way alone isn't bidirectional.
    let one = HotCarrierDevice {
        reverse: Vec::new(),
        ..device
    };
    let found = bidirectional_finding(&one, 2.0, "M1: bidirectional");
    assert_eq!((found.value, found.limit), (0.0, 2.0));
}

fn module(name: &str, critical: &[&str], instances: &[(&str, &str)]) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            intents: critical
                .iter()
                .map(|d| Intent {
                    kind: Some(intent::Kind::AgingCritical(Box::new(AgingCritical {
                        device: d.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            instances: instances
                .iter()
                .map(|(i, m)| Instance {
                    name: i.to_string(),
                    module: m.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn the_stated_devices_where_each_is_placed() {
    let package = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &["M3"], &[("X1", "child"), ("X2", "child")]),
            module("child", &["M1"], &[]),
        ],
        ..Default::default()
    };
    let found = stated(&package, "top").unwrap();
    let mut items: Vec<&str> = found.iter().map(String::as_str).collect();
    items.sort();
    assert_eq!(items, vec!["M3", "X1/M1", "X2/M1"]);
    let cycle = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "a")]),
            module("a", &["M1"], &[("X2", "top")]),
        ],
        ..Default::default()
    };
    assert_eq!(stated(&cycle, "top"), Err(Raised::recursion()));
    let missing = Package {
        top: "top".to_string(),
        modules: vec![module("top", &[], &[("X1", "gone")])],
        ..Default::default()
    };
    assert_eq!(stated(&missing, "top"), Err(Raised::key("gone")));
    // SPICE text states nothing and places nothing.
    let spice = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "text")]),
            Module {
                name: "text".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert!(stated(&spice, "top").unwrap().is_empty());
}

fn cycled(devices: &[(&str, &[&str])]) -> Reading {
    Reading {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
        measured: Some(Measured::Cycled(Box::new(Cycled {
            times: vec![0.0, 1e-9],
            devices: devices
                .iter()
                .map(|(name, terminals)| CycledDevice {
                    name: name.to_string(),
                    terminals: terminals
                        .iter()
                        .map(|t| CycledTerminal {
                            name: t.to_string(),
                            values: vec![1.0, 2.0],
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_files_channels_and_their_failures() {
    let found = channels::of_file(HotCarriersReadings {
        channels: vec![cycled(&[("M1", &["id", "d", "s"]), ("M2", &["id", "s"])])],
        ..Default::default()
    })
    .unwrap();
    let period = found.get(&at("cycling")).unwrap();
    assert_eq!(period.amperes.len(), 2);
    let m1 = period.volts.get(&"M1".to_string()).unwrap();
    assert_eq!(m1.keys().cloned().collect::<Vec<_>>(), vec!["d", "s"]);
    // A device without its current, as the Python's dict refused it.
    let refused = channels::of_file(HotCarriersReadings {
        channels: vec![cycled(&[("M1", &["d", "s"])])],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(refused, Raised::key("id"));
    for (name, class) in [
        ("ChannelsError", Class::ChannelsError),
        ("RawFileError", Class::RawFileError),
        ("KeyError", Class::KeyError),
    ] {
        let refused = channels::of_file(HotCarriersReadings {
            failure: "words".to_string(),
            failure_type: name.to_string(),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(refused.class, class);
    }
    let refused = channels::of_file(HotCarriersReadings {
        failure: "words".to_string(),
        failure_type: "Mystery".to_string(),
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(
        refused.words,
        "the readings record a failure of an unknown class, 'Mystery': words"
    );
}

/// A period that shares an earlier one's values (`same_as`), as a later
/// logical entry of the pool of channels' group does, is given that one's
/// channels, at its own state and condition, as it was when it held them;
/// a later of one state and condition in an earlier one's place, as the
/// Python's dict kept it; and one that names no earlier reading of values
/// is a ValueError.
#[test]
fn a_files_channels_that_share_an_earlier_ones() {
    let devices: &[(&str, &[&str])] = &[("M1", &["id", "d", "s"])];
    let at_condition = |condition: &str, measured: Option<Measured>| Reading {
        condition: condition.to_string(),
        measured: measured.or_else(|| cycled(devices).measured),
        ..cycled(devices)
    };
    let shared = channels::of_file(HotCarriersReadings {
        channels: vec![
            at_condition("tt", None),
            at_condition("tt, passives ll", Some(Measured::SameAs(0))),
            at_condition("tt, passives hh", Some(Measured::SameAs(0))),
            at_condition("ff", None),
            at_condition("ff, passives ll", Some(Measured::SameAs(3))),
        ],
        ..Default::default()
    })
    .expect("the channels");
    let whole = channels::of_file(HotCarriersReadings {
        channels: [
            "tt",
            "tt, passives ll",
            "tt, passives hh",
            "ff",
            "ff, passives ll",
        ]
        .map(|condition| at_condition(condition, None))
        .to_vec(),
        ..Default::default()
    })
    .expect("the channels");
    assert_eq!(shared, whole);
    assert_eq!(shared.len(), 5);
    let refused = channels::of_file(HotCarriersReadings {
        channels: vec![
            at_condition("tt", Some(Measured::SameAs(1))),
            cycled(devices),
        ],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(
        refused,
        Raised::new(
            Class::ValueError,
            "reading 0 of the readings is the same as reading 1, which isn't an earlier \
             reading of values"
        )
    );
}

#[test]
fn a_figure_of_each_kind() {
    use quantity_rust_proto::ledare::Quantity;
    let fraction = HotCarrierFigures {
        drain: buffa::MessageField::some(HotCarrierFigure {
            figure: Some(Figure::Fraction(0.5)),
            ..Default::default()
        }),
        current: buffa::MessageField::some(HotCarrierFigure {
            figure: Some(Figure::PerSquare(Box::new(Quantity {
                value: Some(1.0),
                unit: Some("uA".to_string()),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(figure(&fraction, FRACTION).unwrap(), Value::Figure(0.5));
    assert_eq!(figure(&fraction, CURRENT).unwrap(), Value::Figure(1000.0));
    // A fraction where a current goes, and none.
    let swapped = HotCarrierFigures {
        current: fraction.drain.clone(),
        ..Default::default()
    };
    for field in [FRACTION, CURRENT] {
        assert!(matches!(
            figure(&swapped, field),
            Err(Fault::Reported(words)) if words == format!(
                "the PDK's answer gives no {field} figure, nor why (signoff.hot_carriers)"
            )
        ));
    }
}

#[test]
fn a_frontier_beyond_the_tolerance_alone() {
    // At exactly the tolerance, 2 * VNTOL of a reltol of 0, no point; at
    // the next double above it, one.
    let here = at("boundary");
    let tolerance = 2.0 * VNTOL;
    let mut exact = period(&here, &[0.0], &[1.0], &[tolerance], &[0.0]);
    exact.reltol = 0.0;
    assert!(
        frontier(std::slice::from_ref(&exact), 1.0)
            .unwrap()
            .is_empty()
    );
    exact.drain_v.values[0] = tolerance.next_up();
    assert_eq!(frontier(&[exact], 1.0).unwrap().len(), 1);
}

/// Channels of one MOSFET, M1, held, at each of `states`, each period the
/// same.
fn same_channels(states: &[&str]) -> Dict<At, Channels> {
    let mut channels = Dict::new();
    for state in states {
        let mut volts = Dict::new();
        volts.insert("d".to_string(), Values::Owned(line(&[1.0])));
        volts.insert("s".to_string(), Values::Owned(line(&[0.0])));
        let mut amperes = Dict::new();
        amperes.insert("M1".to_string(), Values::Owned(line(&[1e-3])));
        let mut by_device = Dict::new();
        by_device.insert("M1".to_string(), volts);
        channels.insert(
            at(state),
            Channels {
                times: Values::Owned(line(&[1e-9])),
                amperes,
                volts: by_device,
            },
        );
    }
    channels
}

fn none(_: usize) -> Result<Nd<f64>, Fault> {
    panic!("held channels fetch nothing")
}

#[test]
fn of_periods_as_strong_the_first() {
    let channels = same_channels(&["first", "second"]);
    let hot = HotReadings {
        currents: Vec::new(),
        voltages: &Dict::new(),
        channels: &channels,
        fetch: &none,
        plots: &Plots::none(),
    };
    let read = periods("M1", "M1", &hot, &[]).unwrap();
    let points = frontier_of(&read, 1.0, &Plots::none()).unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].state, "first");
}

#[test]
fn a_devices_series_fetched_where_it_is_read() {
    // Of channels read in process, each series fetched of its index, the
    // times first, then the current, the drain's and the source's, of the
    // device read alone.
    let mut channels = Dict::new();
    let mut volts = Dict::new();
    let mut each = Dict::new();
    each.insert("d".to_string(), Values::At(2));
    each.insert("s".to_string(), Values::At(3));
    volts.insert("M1".to_string(), each);
    let mut other = Dict::new();
    other.insert("d".to_string(), Values::At(5));
    other.insert("s".to_string(), Values::At(6));
    volts.insert("M2".to_string(), other);
    let mut amperes = Dict::new();
    amperes.insert("M1".to_string(), Values::At(1));
    amperes.insert("M2".to_string(), Values::At(4));
    channels.insert(
        at("cycling"),
        Channels {
            times: Values::At(0),
            amperes,
            volts,
        },
    );
    let fetched = std::cell::RefCell::new(Vec::new());
    let fetch = |k: usize| -> Result<Nd<f64>, Fault> {
        fetched.borrow_mut().push(k);
        Ok(Nd::line(vec![1e-9 * k as f64, 2e-9]))
    };
    let hot = HotReadings {
        currents: Vec::new(),
        voltages: &Dict::new(),
        channels: &channels,
        fetch: &fetch,
        plots: &Plots::none(),
    };
    let read = periods("M1", "M1", &hot, &[]).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(*fetched.borrow(), vec![0, 1, 2, 3]);
}

/// A chain of `levels` modules below the top, each placing the next, the
/// last stating its MOSFET aging-critical.
fn chain(levels: usize) -> Package {
    let mut modules: Vec<Module> = (0..levels)
        .map(|k| module(&format!("m{k}"), &[], &[("X", &format!("m{}", k + 1))]))
        .collect();
    modules.push(module(&format!("m{levels}"), &["M1"], &[]));
    Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    }
}

#[test]
fn a_hierarchy_levels_deep_is_refused() {
    // A module 299 levels below the top is walked, one 300 levels below,
    // which the Python walked, and one of 1,200, which it refused, are
    // refused alike.
    let found = stated(&chain(LEVELS - 1), "m0").unwrap();
    assert_eq!(found.len(), 1);
    assert!(found.iter().next().unwrap().ends_with("/M1"));
    assert_eq!(stated(&chain(LEVELS), "m0"), Err(Raised::recursion()));
    assert_eq!(stated(&chain(1200), "m0"), Err(Raised::recursion()));
}

/// A module of cards, which states and places nothing.
fn spice(name: &str) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Cards(Box::default())),
        ..Default::default()
    }
}

#[test]
fn a_spice_leaf_levels_deep_is_refused() {
    // A chain whose last module is SPICE text, which the Python entered a
    // level of its own: 299 levels below the top walked, 300 and 1,200
    // refused, as any module is.
    let spiced = |levels: usize| {
        let mut package = chain(levels);
        let last = package.modules.len() - 1;
        package.modules[last] = spice(&format!("m{levels}"));
        package
    };
    assert!(stated(&spiced(LEVELS - 1), "m0").unwrap().is_empty());
    assert_eq!(stated(&spiced(LEVELS), "m0"), Err(Raised::recursion()));
    assert_eq!(stated(&spiced(1200), "m0"), Err(Raised::recursion()));
    // A module whose subtree is SPICE text alone, walked once 298 levels
    // below the top, its leaf at 299; placed again a level lower, its leaf
    // 300 below the top, refused: its levels below count the leaf.
    let depth = LEVELS - 3;
    let mut modules: Vec<Module> = (0..depth)
        .map(|k| module(&format!("m{k}"), &[], &[("X", &format!("m{}", k + 1))]))
        .collect();
    modules.push(module(&format!("m{depth}"), &[], &[("A", "a"), ("Y", "y")]));
    modules.push(module("y", &[], &[("A", "a")]));
    modules.push(module("a", &[], &[("S", "s")]));
    modules.push(spice("s"));
    let package = Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    };
    assert_eq!(stated(&package, "m0"), Err(Raised::recursion()));
    // A level higher, both placements' leaves within the limit.
    let higher = Package {
        top: "m1".to_string(),
        ..package
    };
    assert!(stated(&higher, "m1").unwrap().is_empty());
}

#[test]
fn a_block_placed_many_times_walked_once() {
    // 30 modules, each placing two of the next, none stating anything: 2^30
    // placements, walked in the time of 30 modules. Then a statement at the
    // bottom, found where each placement puts it; and a module missing at
    // the bottom of the first branch, refused there, first.
    let levels = 30;
    let mut modules: Vec<Module> = (0..levels)
        .map(|k| {
            let next = format!("m{}", k + 1);
            module(&format!("m{k}"), &[], &[("A", &next), ("B", &next)])
        })
        .collect();
    modules.push(module(&format!("m{levels}"), &[], &[]));
    let mut package = Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    };
    assert!(stated(&package, "m0").unwrap().is_empty());
    let short = Package {
        modules: package.modules[..4]
            .iter()
            .cloned()
            .chain([module("m4", &["M1"], &[])])
            .collect(),
        ..package.clone()
    };
    assert_eq!(stated(&short, "m0").unwrap().len(), 16);
    package.modules.pop();
    assert_eq!(
        stated(&package, "m0"),
        Err(Raised::key(&format!("m{levels}")))
    );
}

#[test]
fn a_periods_arrays_of_other_shapes_as_numpy_read_them() {
    let here = at("cycling");
    // Times of one sample, of two dimensions, read as the one.
    let mut single = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    single.times = Nd::of(vec![0.0], vec![1, 1]);
    let found = frontier(&[single], 1.0).unwrap();
    assert_eq!(found.len(), 1);
    // Times of two samples, of two dimensions: `float` of a row of two.
    let mut wide = period(&here, &[0.0, 1.0], &[1.0, 1.0], &[1.0, 1.0], &[0.0, 0.0]);
    wide.times = Nd::of(vec![0.0, 1e-9], vec![1, 2]);
    let refused = frontier(&[wide], 1.0).unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (
            Class::TypeError,
            "only length-1 arrays can be converted to Python scalars"
        )
    );
    // Of no dimensions: its product with the sign NumPy's scalar, which it
    // indexes in its own words; the times an array, in others.
    let mut scalar = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    scalar.current = Nd::of(vec![1.0], vec![]);
    let refused = frontier(&[scalar], 1.0).unwrap_err();
    assert_eq!(refused.words, "invalid index to scalar variable.");
    let times = Nd::of(vec![0.0], vec![]);
    assert_eq!(
        times.row(0).unwrap_err().words,
        "too many indices for array: array is 0-dimensional, but 1 were indexed"
    );
    // Shapes that don't broadcast, in NumPy's words.
    let mut square = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    square.drain_v = Nd::of(vec![1.0; 6], vec![2, 3]);
    square.source_v = line(&[0.0; 4]);
    let refused = frontier(&[square], 1.0).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (2,3) (4,) "
    );
}

/// An array of the channels apart, of `values` and `shape`.
fn array(values: &[f64], shape: &[u64]) -> Option<ChannelsArray> {
    Some(ChannelsArray {
        values: values.to_vec(),
        shape: shape.to_vec(),
        ..Default::default()
    })
}

/// A named array of the channels apart, of one dimension.
fn named(name: &str, values: &[f64]) -> Named {
    Named {
        name: name.to_string(),
        values: array(values, &[values.len() as u64]).into(),
        ..Default::default()
    }
}

#[test]
fn the_channels_apart_each_array_of_its_shape() {
    // A device of currents and no voltages, and one of voltages of no
    // terminal: each read as the in-process channels gave it; the times
    // of two dimensions, as NumPy held them.
    let period = ChannelsPeriod {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
        times: array(&[0.0, 1e-9], &[1, 2]).into(),
        amperes: vec![named("M1", &[1.0, 2.0]), named("M2", &[1.0, 2.0])],
        volts: vec![
            ChannelsDevice {
                name: "M1".to_string(),
                terminals: vec![named("d", &[1.0, 2.0]), named("s", &[0.0, 0.0])],
                ..Default::default()
            },
            ChannelsDevice {
                name: "M3".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = channels::of_part(ChannelsPart {
        periods: vec![period.clone()],
        ..Default::default()
    })
    .unwrap();
    let read = found.get(&at("cycling")).unwrap();
    assert_eq!(
        read.times,
        Values::Owned(Nd::of(vec![0.0, 1e-9], vec![1, 2]))
    );
    assert_eq!(
        read.amperes.keys().cloned().collect::<Vec<_>>(),
        vec!["M1", "M2"]
    );
    assert_eq!(
        read.volts.keys().cloned().collect::<Vec<_>>(),
        vec!["M1", "M3"]
    );
    assert!(read.volts.get(&"M3".to_string()).unwrap().is_empty());
    assert!(read.volts.get(&"M2".to_string()).is_none());
    // An array of no dimensions, of its one value; and a shape that its
    // values don't fill, refused.
    let mut scalar = period.clone();
    scalar.times = array(&[0.0], &[]).into();
    let found = channels::of_part(ChannelsPart {
        periods: vec![scalar],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        found.get(&at("cycling")).unwrap().times,
        Values::Owned(Nd::of(vec![0.0], vec![]))
    );
    // NumPy's scalar, which NumPy indexes in its own words.
    let mut numpy = period.clone();
    let mut times = array(&[0.0], &[]).unwrap();
    times.scalar = true;
    numpy.times = Some(times).into();
    let found = channels::of_part(ChannelsPart {
        periods: vec![numpy],
        ..Default::default()
    })
    .unwrap();
    let Values::Owned(times) = &found.get(&at("cycling")).unwrap().times else {
        panic!("held")
    };
    assert_eq!(
        times.row(0).unwrap_err().words,
        "invalid index to scalar variable."
    );
    let mut short = period;
    short.times = array(&[0.0], &[2]).into();
    let refused = channels::of_part(ChannelsPart {
        periods: vec![short],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(refused.class, Class::ValueError);
}

/// The message of the build's file whose path in the runfiles the
/// environment's `variable` gives (BUILD.bazel's `env`).
fn read<M: Message>(variable: &str) -> M {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable)
        .unwrap_or_else(|_| panic!("{variable}, a file's path in the runfiles"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("{path} doesn't decode: {e}"))
}

/// `pdk`'s descriptor, as pdk.py's `load` gives it.
fn descriptor(pdk: &str) -> Pdk {
    read(&format!("{}_DESCRIPTOR", pdk.to_uppercase()))
}

/// `pdk`'s figures of the hazard, its answer filled from Ledare's
/// estimates, as the check's program reads them (`--config`, the tool's
/// `hot_carriers_config`), which fill_hot_carriers_parity_test.py holds to
/// the fill that hot_carriers_test.py made in process
/// (`check_estimates.filled` of `hot_carriers_program.estimated`, its
/// `_filled(pdk).answers.hot_carriers.limits`).
fn limits(pdk: &str) -> HotCarrierFigures {
    let config: HotCarriersConfig = read(&format!("{}_CONFIG", pdk.to_uppercase()));
    match &config.answers.answer {
        Some(Answer::Limits(limits)) => (**limits).clone(),
        other => panic!("{pdk}'s figures, not {other:?}"),
    }
}

/// Python's `assertAlmostEqual`: `found` is `expected`, or their
/// difference rounds to 0 at 7 decimal places (`round(abs(a - b), 7)`).
#[track_caller]
fn almost_equal(found: f64, expected: f64) {
    assert!(
        found == expected || round_to((found - expected).abs(), 7) == 0.0,
        "{found} != {expected} within 7 places"
    );
}

/// Python's `round(value, places)`: correctly rounded from the double's
/// exact value, an exact tie to even, as CPython's `float.__round__`
/// formats it (dtoa's mode 3) and parses it back. Rust's formatting at a
/// precision rounds so too, where scaling by a power of ten first can make
/// a tie of what was below one, or round a tie away from zero.
fn round_to(value: f64, places: usize) -> f64 {
    format!("{value:.places$}")
        .parse()
        .expect("a formatted double parses")
}

/// Rounded as Python rounds them: 50.0000005, whose double is below the
/// half, to 50.0, where scaling it by 1e6 makes a tie that rounds up; 2.675,
/// below the half too; exact ties to even; and the values that
/// `float.__round__` returns as they are.
#[test]
fn round_to_rounds_as_python_does() {
    for (value, places, rounded) in [
        (50.0000005, 6, 50.0),
        (2.675, 2, 2.67),
        (0.125, 2, 0.12),
        (0.375, 2, 0.38),
        (2.5, 0, 2.0),
        (3.5, 0, 4.0),
        (-2.5, 0, -2.0),
        (5e-8, 7, 0.0),
        (1e300, 7, 1e300),
        (f64::INFINITY, 7, f64::INFINITY),
    ] {
        assert_eq!(round_to(value, places), rounded, "{value} at {places}");
    }
    assert!(round_to(f64::NAN, 7).is_nan());
    // As `assertAlmostEqual(5e-8, 0.0)` passes, where 5e-8 by 1e7 is 0.5.
    almost_equal(5e-8, 0.0);
}

/// M1, a core MOSFET of `polarity` on the nets d, g, s and b, 1 um wide a
/// multiple, in two fingers, at `length_nm`, `multiplier` multiples.
fn m1(polarity: Polarity, length_nm: i64, multiplier: i32) -> Device {
    Device {
        name: "M1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            device_class: "core".to_string(),
            polarity: EnumValue::from(polarity),
            finger_width_nm: 500,
            length_nm,
            fingers: 2,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// M1, a core NMOS at 0.28 um, gf180mcuD's least length, one multiple.
fn nmos() -> Device {
    m1(Polarity::NMOS, 280, 1)
}

/// The MOSFET of `device`, one.
fn mosfet_of(device: &Device) -> &Mosfet {
    match &device.kind {
        Some(device::Kind::Mosfet(found)) => found,
        other => panic!("a MOSFET, not {other:?}"),
    }
}

/// What the check reads, held (hot_carriers.py's `Readings`): each DC
/// state's currents into each terminal (`currents`) and its terminals'
/// voltages (`voltages`), as the readings record them and the binding
/// reads them (`Voltages::of`), and each activity's channels over its
/// period (`channels`).
#[derive(Default)]
struct Made {
    currents: Dict<At, Voltages>,
    voltages: Dict<At, Voltages>,
    channels: Dict<At, Channels>,
}

/// A DC state's values of each terminal of each device, by the device's
/// name and each terminal in its order, as readings.py's `held` records
/// them.
fn dc_state(devices: &[(&str, &[(&str, f64)])]) -> Voltages {
    Voltages::of(&Held {
        devices: devices
            .iter()
            .map(|(name, values)| HeldDevice {
                name: name.to_string(),
                terminals: values.iter().map(|(t, _)| t.to_string()).collect(),
                values: values.iter().map(|&(_, v)| v).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
    .expect("as many values as terminals")
}

/// An activity's period, "cycling" at tt, at one time 1 ns apart for each
/// of `vds`: of each device of `devices`, by its name in the block's flat
/// netlist, its channel's current, positive from its drain to its source,
/// and its drain's voltage, its source at 0 V.
fn period_of(devices: &[(&str, &[f64], &[f64])]) -> Made {
    let count = devices.first().map_or(0, |(_, _, vds)| vds.len());
    let times: Vec<f64> = (0..count).map(|k| k as f64 * 1e-9).collect();
    let mut amperes = Dict::new();
    let mut volts = Dict::new();
    for &(flat, current_a, vds) in devices {
        amperes.insert(flat.to_string(), Values::Owned(line(current_a)));
        let mut terminals = Dict::new();
        terminals.insert("d".to_string(), Values::Owned(line(vds)));
        terminals.insert(
            "s".to_string(),
            Values::Owned(Nd::line(vec![0.0; vds.len()])),
        );
        volts.insert(flat.to_string(), terminals);
    }
    let mut channels = Dict::new();
    channels.insert(
        at("cycling"),
        Channels {
            times: Values::Owned(line(&times)),
            amperes,
            volts,
        },
    );
    Made {
        channels,
        ..Default::default()
    }
}

/// An activity's period, "cycling" at tt, in which device `flat`'s channel
/// carries `current_a`, positive from its drain to its source, at a V_DS of
/// `vds`, its source at 0 V, one time each, 1 ns apart.
fn readings(flat: &str, current_a: &[f64], vds: &[f64]) -> Made {
    period_of(&[(flat, current_a, vds)])
}

/// Where `found_as` places a device and what it holds it to: the PDK,
/// whose descriptor and figures hold it; the device's name in the block's
/// flat netlist, its own where empty, and the instances that place it; the
/// DC states read; and the devices that the block states aging-critical,
/// as an item names them.
struct Placing<'a> {
    pdk: &'a str,
    flat: &'a str,
    instances: &'a [&'a str],
    states: &'a [&'a str],
    aging_critical: &'a [&'a str],
}

impl Default for Placing<'_> {
    /// gf180mcuD's, of the block's own module, of no DC state, none
    /// stated.
    fn default() -> Self {
        Placing {
            pdk: "gf180mcuD",
            flat: "",
            instances: &[],
            states: &[],
            aging_critical: &[],
        }
    }
}

/// `device_findings` of `devices` on `pdk`'s descriptor and its figures
/// filled from Ledare's estimates, of `made`, at the DC states `states`,
/// those that `aging_critical` names stated.
fn findings(
    pdk: &str,
    devices: &[Placed],
    made: &Made,
    states: &[&str],
    aging_critical: &[&str],
) -> (Vec<HotCarrierDevice>, i32) {
    let hot = HotReadings {
        currents: made.currents.iter().collect(),
        voltages: &made.voltages,
        channels: &made.channels,
        fetch: &none,
        plots: &Plots::none(),
    };
    let states: Vec<String> = states.iter().map(|s| s.to_string()).collect();
    let named: HashSet<String> = aging_critical.iter().map(|s| s.to_string()).collect();
    device_findings(
        &descriptor(pdk),
        &limits(pdk),
        devices,
        &hot,
        &states,
        &named,
    )
    .unwrap()
}

/// The findings of `device`, placed and held as `placing` says, of `made`,
/// and how many devices are longer than their class's least length.
fn found_as(device: Device, made: &Made, placing: &Placing<'_>) -> (Vec<HotCarrierDevice>, i32) {
    let flat = if placing.flat.is_empty() {
        device.name.clone()
    } else {
        placing.flat.to_string()
    };
    let placed = Placed {
        units: vec![flat.clone()],
        flat,
        instances: placing.instances.iter().map(|i| i.to_string()).collect(),
        device,
        nets: Dict::new(),
        local_nets: Dict::new(),
    };
    findings(
        placing.pdk,
        &[placed],
        made,
        placing.states,
        placing.aging_critical,
    )
}

/// The findings of `device`, of the block's own module on gf180mcuD, of
/// `made`, none stated.
fn found(device: Device, made: &Made) -> (Vec<HotCarrierDevice>, i32) {
    found_as(device, made, &Placing::default())
}

/// The one device of `found`, as Python's `(device,), _ = found` unpacks
/// it.
#[track_caller]
fn one((found, _): (Vec<HotCarrierDevice>, i32)) -> HotCarrierDevice {
    let count = found.len();
    let [device]: [HotCarrierDevice; 1] = found
        .try_into()
        .unwrap_or_else(|_| panic!("one device, not {count}"));
    device
}

/// 50 uA, over its floor of 0.36 uA, at 3 V, over half of 3.63 V: held at
/// the activity's time, at its condition.
#[test]
fn a_least_length_device_above_both_figures_is_over() {
    let (devices, longer) = found(nmos(), &readings("M1", &[5e-5, 0.0], &[3.0, 0.0]));
    assert_eq!(longer, 0);
    let device = one((devices, longer));
    assert_eq!(device.device, "M1");
    almost_equal(device.floor_ua, 100e-3 * 1000.0 / 280.0);
    let drain = &*device.drain;
    assert_eq!((drain.item.as_str(), drain.over), ("M1: V_DS", true));
    almost_equal(drain.limit, 1.815);
    almost_equal(drain.ratio, 3.0 / 1.815);
    almost_equal(drain.current_ua, 50.0);
    assert_eq!(
        (drain.state.as_str(), drain.condition.as_str()),
        ("cycling", "tt")
    );
}

/// At 1.5 V, below the fraction; and at 3 V, but with 0.2 uA, below its
/// floor, while its 50 uA run at 0.2 V, which is its worst.
#[test]
fn a_device_below_either_figure_isnt() {
    for (current, vds, value) in [
        ([5e-5, 0.0], [1.5, 0.0], 1.5),
        ([2e-7, 5e-5], [3.0, 0.2], 0.2),
    ] {
        let device = one(found(nmos(), &readings("M1", &current, &vds)));
        assert!(!device.drain.over, "{vds:?}");
        almost_equal(device.drain.value, value);
    }
}

/// A current against its V_DS is none: no finding, and neither way a
/// point.
#[test]
fn a_current_against_its_v_ds_is_none() {
    let device = one(found(nmos(), &readings("M1", &[-5e-5, 0.0], &[3.0, 0.0])));
    assert_eq!((device.drain.value, device.drain.over), (0.0, false));
    assert!(device.forward.is_empty() && device.reverse.is_empty());
}

/// Three multiples conduct at 1.07 uA: 1 uA at 3 V is below it, and above
/// one multiple's 0.36 uA.
#[test]
fn a_multiples_floor_is_its_multiples() {
    let device = one(found(
        m1(Polarity::NMOS, 280, 3),
        &readings("M1", &[1e-6, 0.0], &[3.0, 0.0]),
    ));
    almost_equal(device.floor_ua, 0.3 * 1000.0 / 280.0);
    almost_equal(device.width_um, 3.0);
    assert!(!device.drain.over);
    let device = one(found(nmos(), &readings("M1", &[1e-6, 0.0], &[3.0, 0.0])));
    assert!(device.drain.over);
}

/// A device longer than its class's least length isn't held, only
/// counted.
#[test]
fn a_longer_device_isnt_held() {
    let longer = found(
        m1(Polarity::NMOS, 560, 1),
        &readings("M1", &[5e-5, 0.0], &[3.0, 0.0]),
    );
    assert_eq!(longer, (Vec::new(), 1));
}

/// 50 uA into the drain and out of the source at 3 V, at a DC state of the
/// electromigration check's pool, where no charge flows.
#[test]
fn a_dc_state_is_held_by_its_terminals_current() {
    let mut made = Made::default();
    made.currents.insert(
        at("midway"),
        dc_state(&[("M1", &[("d", 5e-5), ("s", -5e-5), ("g", 0.0), ("b", 0.0)])]),
    );
    made.voltages.insert(
        at("midway"),
        dc_state(&[("M1", &[("d", 3.0), ("s", 0.0), ("g", 1.0), ("b", 0.0)])]),
    );
    let device = one(found_as(
        nmos(),
        &made,
        &Placing {
            states: &["midway"],
            ..Placing::default()
        },
    ));
    assert!(device.drain.over);
    assert_eq!(
        (device.drain.state.as_str(), device.drain.time_s),
        ("midway", 0.0)
    );
    almost_equal(device.drain.current_ua, 50.0);
}

/// A nested child's device, read by its name in the block's flat netlist,
/// is named by the path of the instances that place it.
#[test]
fn a_nested_childs_device_is_named_by_its_path() {
    let device = one(found_as(
        nmos(),
        &readings("XX1.XX3.M1", &[5e-5, 0.0], &[3.0, 0.0]),
        &Placing {
            flat: "XX1.XX3.M1",
            instances: &["X1", "X3"],
            ..Placing::default()
        },
    ));
    assert_eq!(device.device, "X1/X3/M1");
    assert_eq!(device.drain.item, "X1/X3/M1: V_DS");
    assert!(device.drain.over);
}

/// 50 uA at 3 V from its drain to its source, and 40 uA at 2.5 V back, the
/// weaker way's.
#[test]
fn an_nmos_that_conducts_each_way_at_a_high_v_ds_is_bidirectional() {
    let device = one(found(
        nmos(),
        &readings("M1", &[5e-5, -4e-5, 0.0], &[3.0, -2.5, 0.0]),
    ));
    let finding = &*device.bidirectional;
    assert_eq!(
        (finding.item.as_str(), finding.over),
        ("M1: bidirectional", true)
    );
    almost_equal(finding.value, 2.5);
    almost_equal(finding.current_ua, 40.0);
    almost_equal(finding.time_s, 1e-9);
    assert!(device.drain.over);
    almost_equal(device.drain.value, 3.0);
}

/// One way alone; and back at 0.05 V, as a node kicked past a rail
/// reverses a channel's current, below the fraction.
#[test]
fn an_nmos_whose_current_runs_one_way_isnt() {
    for (current, vds, value) in [
        ([5e-5, 0.0], [3.0, 0.0], 0.0),
        ([5e-5, -4e-5], [3.0, -0.05], 0.05),
    ] {
        let device = one(found(nmos(), &readings("M1", &current, &vds)));
        let finding = &*device.bidirectional;
        assert!(!finding.over, "{vds:?}");
        almost_equal(finding.value, value);
        assert!(device.drain.over);
    }
}

/// A PMOS's channel from its source to its drain, as it conducts; and from
/// its drain to its source, its drain above its source, in reverse: each
/// at 3 V, a point of its way, and no bidirectional finding.
#[test]
fn a_pmos_is_held_either_way_and_has_no_bidirectional_finding() {
    for (current, vds) in [([-5e-5, 0.0], [-3.0, 0.0]), ([5e-5, 0.0], [3.0, 0.0])] {
        let device = one(found(
            m1(Polarity::PMOS, 280, 1),
            &readings("M1", &current, &vds),
        ));
        assert!(device.drain.over, "{vds:?}");
        almost_equal(device.drain.value, 3.0);
        assert!(!device.bidirectional.is_set());
        let way = if vds[0] > 0.0 {
            &device.forward
        } else {
            &device.reverse
        };
        assert_eq!(way.len(), 1);
    }
}

/// Falling current, rising V_DS: 50 uA at 1 V, then 1 uA at 3 V; 20 uA at
/// 0.5 V is below 50 uA's V_DS, so isn't a point.
#[test]
fn the_frontier_keeps_the_most_v_ds_at_each_current() {
    let device = one(found(
        nmos(),
        &readings("M1", &[5e-5, 2e-5, 1e-6], &[1.0, 0.5, 3.0]),
    ));
    let points: Vec<(f64, f64)> = device
        .forward
        .iter()
        .map(|p| (round_to(p.current_ua, 6), p.volts))
        .collect();
    assert_eq!(points, vec![(50.0, 1.0), (1.0, 3.0)]);
}

/// At 0.15 um, half of SKY130's 1.95 V for its 1.8 V devices.
#[test]
fn sky130a_holds_its_own_classes_figure() {
    let device = one(found_as(
        m1(Polarity::NMOS, 150, 1),
        &readings("M1", &[5e-5, 0.0], &[1.5, 0.0]),
        &Placing {
            pdk: "sky130A",
            ..Placing::default()
        },
    ));
    almost_equal(device.drain.limit, 0.975);
    assert!(device.drain.over);
}

/// 14.1.4.1 b: a device that a module states aging-critical, held as a's.
/// 50 uA at 3 V, over half of 3.63 V: b's finding is a's.
#[test]
fn a_stated_least_length_device_above_the_figure_is_over() {
    let device = one(found_as(
        nmos(),
        &readings("M1", &[5e-5, 0.0], &[3.0, 0.0]),
        &Placing {
            aging_critical: &["M1"],
            ..Placing::default()
        },
    ));
    let finding = &*device.aging_critical;
    assert_eq!(
        (finding.item.as_str(), finding.over),
        ("M1: aging-critical", true)
    );
    almost_equal(finding.ratio, 3.0 / 1.815);
    assert_eq!(finding.ratio, device.drain.ratio);
    assert_eq!(finding.state, "cycling");
}

/// A stated NMOS, 1 um wide at 0.28 um, its floor 0.357 uA, that carries
/// 10 uA at 0.1 V in its linear use and 0.1 uA at 3.3 V in another phase:
/// at 3.3 V its current is below the estimated floor, so the screen leaves
/// that time out, and b, as a, holds 0.1 V.
#[test]
fn a_high_v_ds_below_the_floor_isnt_bs() {
    let device = one(found_as(
        nmos(),
        &readings("M1", &[1e-5, 1e-7], &[0.1, 3.3]),
        &Placing {
            aging_critical: &["M1"],
            ..Placing::default()
        },
    ));
    for finding in [&*device.drain, &*device.aging_critical] {
        assert!(!finding.over, "{}", finding.item);
        almost_equal(finding.value, 0.1);
    }
}

/// At 3 V, above the figure, a current exactly at the device's floor
/// conducts, so b falls short; a float below it doesn't, the control.
#[test]
fn a_stated_device_at_its_floor_counts() {
    let floor_ua = 100.0 * 1e-3 * squares(mosfet_of(&nmos())).unwrap();
    let mut exact = floor_ua * 1e-6;
    while exact * 1e6 < floor_ua {
        exact = exact.next_up();
    }
    while exact * 1e6 > floor_ua {
        exact = exact.next_down();
    }
    assert_eq!(exact * 1e6, floor_ua);
    // `nextafter(exact, 0.0)`, of a current above 0.
    assert!(exact > 0.0);
    let below = exact.next_down();
    for (current, over) in [(exact, true), (below, false)] {
        let device = one(found_as(
            nmos(),
            &readings("M1", &[current, 0.0], &[3.0, 0.0]),
            &Placing {
                aging_critical: &["M1"],
                ..Placing::default()
            },
        ));
        assert_eq!(device.floor_ua, floor_ua, "{current}");
        assert_eq!(device.aging_critical.over, over, "{current}");
    }
}

/// At 1.5 V, below the fraction.
#[test]
fn a_stated_device_below_the_figure_isnt() {
    let device = one(found_as(
        nmos(),
        &readings("M1", &[5e-5, 0.0], &[1.5, 0.0]),
        &Placing {
            aging_critical: &["M1"],
            ..Placing::default()
        },
    ));
    assert!(!device.aging_critical.over);
    almost_equal(device.aging_critical.value, 1.5);
}

/// A stated device longer than its class's least length passes: it isn't
/// held, only counted.
#[test]
fn a_stated_longer_device_passes() {
    let longer = found_as(
        m1(Polarity::NMOS, 560, 1),
        &readings("M1", &[5e-5, 0.0], &[3.0, 0.0]),
        &Placing {
            aging_critical: &["M1"],
            ..Placing::default()
        },
    );
    assert_eq!(longer, (Vec::new(), 1));
}

/// A device that the block doesn't state has no b finding, its a finding
/// over all the same.
#[test]
fn an_unstated_device_has_no_such_finding() {
    let device = one(found(nmos(), &readings("M1", &[5e-5, 0.0], &[3.0, 0.0])));
    assert!(!device.aging_critical.is_set());
    assert!(device.drain.over);
}

/// The statement is the block's; b's figure holds it whatever its
/// polarity.
#[test]
fn a_stated_pmos_is_held_too() {
    let device = one(found_as(
        m1(Polarity::PMOS, 280, 1),
        &readings("M1", &[-5e-5, 0.0], &[-3.0, 0.0]),
        &Placing {
            aging_critical: &["M1"],
            ..Placing::default()
        },
    ));
    assert!(device.aging_critical.over);
    assert!(!device.bidirectional.is_set());
}

/// A child's statement held where it is placed: X1's M1, stated as
/// `stated` names it, read by its name in the block's flat netlist, has b's
/// finding of its item, over. Where `stated` finds each statement is
/// `the_stated_devices_where_each_is_placed`'s.
#[test]
fn a_childs_statement_is_its_own_where_it_is_placed() {
    let device = one(found_as(
        nmos(),
        &readings("XX1.M1", &[5e-5, 0.0], &[3.0, 0.0]),
        &Placing {
            flat: "XX1.M1",
            instances: &["X1"],
            aging_critical: &["X1/M1"],
            ..Placing::default()
        },
    ));
    assert_eq!(device.aging_critical.item, "X1/M1: aging-critical");
    assert!(device.aging_critical.over);
}

/// The inverter of Ledare's electromigration tests on gf180mcuD, 1 um
/// wide, as `operating_point.flat_devices` gives its devices: MP, a core
/// PMOS 2 um wide, then MN, a core NMOS 1 um wide, each of one finger at
/// the class's least length, 0.28 um (electromigration/testing.py's
/// `inverter`).
fn inverter() -> Vec<Placed> {
    let placed = |name: &str, polarity: Polarity, cell: &str, width_nm: i64, rail: &str| Placed {
        units: vec![name.to_string()],
        flat: name.to_string(),
        instances: Vec::new(),
        device: Device {
            name: name.to_string(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: "y".to_string(),
                g: "a".to_string(),
                s: rail.to_string(),
                b: rail.to_string(),
                cell: cell.to_string(),
                device_class: "core".to_string(),
                polarity: EnumValue::from(polarity),
                finger_width_nm: width_nm,
                length_nm: 280,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        },
        nets: Dict::new(),
        local_nets: Dict::new(),
    };
    vec![
        placed("MP", Polarity::PMOS, "pfet_03v3", 2000, "vdd"),
        placed("MN", Polarity::NMOS, "nfet_03v3", 1000, "vss"),
    ]
}

/// The inverter's findings over a made-up transient's period, at 0, 1 and
/// 2 ns, of its channels as signoff/channels.py read them (`channels_of`)
/// and gave them to the check (`channels_from`), of the transient that
/// channels_test.py's `ChannelsTest` reads: MN and MP alike, each at 3 V of
/// its polarity's sign at the second time, 0 V at the others, its source at
/// 0 V, its static drain current `static_a` there, signed by its V_DS, by
/// device in the order of their names. These very numbers, times, voltages
/// and currents, are what its `_assert_as_handed` holds that reading to.
fn inverter_findings(static_a: f64) -> Vec<HotCarrierDevice> {
    let made = period_of(&[
        ("MN", &[0.0, static_a, 0.0], &[0.0, 3.0, 0.0]),
        ("MP", &[0.0, -static_a, 0.0], &[0.0, -3.0, 0.0]),
    ]);
    let (found, _) = findings("gf180mcuD", &inverter(), &made, &[], &[]);
    found
}

/// An off device, of each polarity, 2 uA into its drain and out of its
/// source, which the terminals' reading would take for its channel's,
/// above its floor of 0.36 uA, at 3 V, above half of 3.63 V; its static
/// drain current is none, which isn't held.
#[test]
fn an_off_device_whose_terminals_carry_its_capacitances_isnt_held() {
    almost_equal(
        through(&line(&[2e-6]), &line(&[-2e-6])).unwrap().values[0],
        2e-6,
    );
    let found = inverter_findings(0.0);
    assert_eq!(found.len(), 2);
    for device in &found {
        assert!(!device.drain.over, "{}", device.device);
        assert_eq!(device.drain.value, 0.0, "{}", device.device);
    }
}

/// A conducting device, of each polarity, 20 uA through its channel and
/// 30 uA into its source's capacitance, so that 20 uA enters its drain and
/// 10 uA its source, which the terminals' reading would take for none; its
/// static drain current, 20 uA, signed by its V_DS, is held at 3 V.
#[test]
fn a_conducting_device_whose_source_charges_a_capacitance_is_held() {
    assert_eq!(
        through(&line(&[2e-5]), &line(&[1e-5])).unwrap().values[0],
        0.0
    );
    let found = inverter_findings(2e-5);
    assert_eq!(found.len(), 2);
    for device in &found {
        assert!(device.drain.over, "{}", device.device);
        almost_equal(device.drain.value, 3.0);
        almost_equal(device.drain.current_ua, 20.0);
    }
}

/// Child MOSFETs record level-1 `instance`, `field`, `child`, `local_device`,
/// and `aging_critical_from_child` (true when stated inside the child or its
/// descendants, false when added solely by the parent).
#[test]
fn child_holder_local_device_and_aging_critical_origin() {
    use circuit_rust_proto::ledare::module::Body;
    use circuit_rust_proto::ledare::{
        AgingCritical, Instance, Intent, Module, Netlist, Package, intent,
    };
    use readings_rust_proto::ledare::pool_readings::{Condition, Declared, State, Use};

    let make_mos = |name: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "y".to_string(),
            g: "a".to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let critical = |device: &str| Intent {
        kind: Some(intent::Kind::AgingCritical(Box::new(AgingCritical {
            device: device.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf = Module {
        name: "leaf".to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            devices: vec![make_mos("M1"), make_mos("M2"), make_mos("M3")],
            // M1 is stated aging-critical by the child alone; M2 by the parent
            // alone; M3 by BOTH the child and the parent.
            intents: vec![critical("M1"), critical("M3")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid = Module {
        name: "mid".to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X3".to_string(),
                module: "leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = Module {
        name: "top".to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            devices: vec![make_mos("M0")],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "mid".to_string(),
                ..Default::default()
            }],
            // Parent adds aging-critical on M0, on child's X1/X3/M2, and also
            // re-declares X1/X3/M3 which the child already stated.
            intents: vec![critical("M0"), critical("X1/X3/M2"), critical("X1/X3/M3")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "top".to_string(),
        modules: vec![top, mid, leaf],
        ..Default::default()
    };
    let (all, from_child) = stated_with_origin(&package, "top").expect("stated_with_origin");
    assert!(all.contains("M0"));
    assert!(all.contains("X1/X3/M1"));
    assert!(all.contains("X1/X3/M2"));
    assert!(all.contains("X1/X3/M3"));
    assert!(!from_child.contains("M0"));
    assert!(from_child.contains("X1/X3/M1"));
    assert!(!from_child.contains("X1/X3/M2"));
    assert!(from_child.contains("X1/X3/M3"));

    let pdk = descriptor("gf180mcuD");
    let config: HotCarriersConfig = read("GF180MCUD_CONFIG");
    let answers = HazardAnswers {
        hot_carriers: config.answers.clone(),
        ..Default::default()
    };
    let filled = Filled {
        answers: &answers,
        hazards: Vec::new(),
    };
    let condition = "tt, 125 °C, vdd 3.3 V";
    let mut readings = PoolReadings {
        spec: true,
        read: true,
        declared: buffa::MessageField::some(Declared {
            states: vec![State {
                name: "held".to_string(),
                ..Default::default()
            }],
            no_activity: Some("dc only".to_string()),
            ..Default::default()
        }),
        r#use: buffa::MessageField::some(Use {
            temperature_c: 125.0,
            conditions: vec![Condition {
                corner: "tt".to_string(),
                passive_corner: "tt".to_string(),
                temperature_c: 125.0,
                supply_scale: 1.0,
                supply_class: "core".to_string(),
                vdd: 3.3,
                described: condition.to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        dut: buffa::MessageField::some(package.clone()),
        currents: vec![Reading {
            state: "held".to_string(),
            condition: condition.to_string(),
            measured: Some(Measured::Held(Box::new(Held {
                devices: ["M0", "XX1.XX3.M1", "XX1.XX3.M2", "XX1.XX3.M3"]
                    .into_iter()
                    .map(|name| HeldDevice {
                        name: name.to_string(),
                        terminals: vec!["d".to_string(), "s".to_string()],
                        values: vec![2e-5, -2e-5],
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        voltages: vec![Reading {
            state: "held".to_string(),
            condition: condition.to_string(),
            measured: Some(Measured::Held(Box::new(Held {
                devices: ["M0", "XX1.XX3.M1", "XX1.XX3.M2", "XX1.XX3.M3"]
                    .into_iter()
                    .map(|name| HeldDevice {
                        name: name.to_string(),
                        terminals: vec!["d".to_string(), "s".to_string()],
                        values: vec![3.0, 0.0],
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    readings
        .children
        .insert("X1".to_string(), "//t:mid_block".to_string());
    readings
        .child_fields
        .insert("X1".to_string(), "stage".to_string());

    let part = PoolPart::of(&readings);
    let fetch = |_: usize| -> Result<Nd<f64>, Fault> { Ok(Nd::line(vec![])) };
    let late = Late {
        pool: move || -> Result<PoolPart, Fault> { Ok(part) },
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(&package)) },
        channels: move || -> Result<_, Fault> { Ok((Dict::new(), fetch)) },
        record: |_: usize| -> Result<EstimatedFigure, Fault> { Ok(EstimatedFigure::default()) },
    };
    let report = measure_target(
        &package,
        &pdk,
        &filled,
        &readings,
        late,
        "//t:top",
        &Plots::none(),
    )
    .expect("report");
    assert_eq!(report.error, "");
    let by_name: HashMap<&str, &HotCarrierDevice> = report
        .devices
        .iter()
        .map(|d| (d.device.as_str(), d))
        .collect();
    let m0 = by_name["M0"];
    assert_eq!(m0.instance, "");
    assert_eq!(m0.field, "");
    assert_eq!(m0.child, "");
    assert_eq!(m0.local_device, "");
    assert!(m0.aging_critical.is_set());
    assert!(!m0.aging_critical_from_child);

    let m1 = by_name["X1/X3/M1"];
    assert_eq!(m1.instance, "X1");
    assert_eq!(m1.field, "stage");
    assert_eq!(m1.child, "//t:mid_block");
    assert_eq!(m1.local_device, "X3/M1");
    assert!(m1.aging_critical.is_set());
    assert!(m1.aging_critical_from_child);

    let m2 = by_name["X1/X3/M2"];
    assert_eq!(m2.instance, "X1");
    assert_eq!(m2.field, "stage");
    assert_eq!(m2.child, "//t:mid_block");
    assert_eq!(m2.local_device, "X3/M2");
    assert!(m2.aging_critical.is_set());
    assert!(!m2.aging_critical_from_child);

    // M3 is declared aging-critical in BOTH parent and child -> from_child is true.
    let m3 = by_name["X1/X3/M3"];
    assert_eq!(m3.instance, "X1");
    assert_eq!(m3.field, "stage");
    assert_eq!(m3.child, "//t:mid_block");
    assert_eq!(m3.local_device, "X3/M3");
    assert!(m3.aging_critical.is_set());
    assert!(m3.aging_critical_from_child);
}

#[path = "hot_carriers_stored_tests.rs"]
mod stored;

/// A device of an extraction is held by its worst finger, each against one
/// finger's floor, under its own name.
#[test]
fn a_device_of_several_fingers_is_held_by_its_worst() {
    let units = ["M1#X0", "M1#X1"].map(str::to_string);
    let placed = Placed {
        units: vec!["M1".to_string()],
        flat: "M1".to_string(),
        instances: Vec::new(),
        device: m1(Polarity::NMOS, 280, 2),
        nets: Dict::new(),
        local_nets: Dict::new(),
    };
    let devices = signoff_devices::with_units(vec![placed], units.iter());
    let made = period_of(&[
        ("M1#X0", &[5e-5, 0.0], &[2.0, 0.0]),
        ("M1#X1", &[4e-5, 0.0], &[3.0, 0.0]),
    ]);
    let device = one(findings("gf180mcuD", &devices, &made, &[], &[]));
    assert_eq!(device.device, "M1");
    // Of one of its fingers of 0.5 um.
    almost_equal(device.floor_ua, 100e-3 * 500.0 / 280.0);
    let drain = &*device.drain;
    assert_eq!((drain.item.as_str(), drain.over), ("M1: V_DS", true));
    almost_equal(drain.value, 3.0);
    almost_equal(drain.current_ua, 40.0);
}
