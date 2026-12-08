// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A fill's place within its hazard's answer: its key's parts, then its
/// field.
#[test]
fn a_fills_place() {
    let fill = |figure: &str, field: &str| EstimatedFigure {
        figure: figure.to_string(),
        field: field.to_string(),
        ..Default::default()
    };
    assert_eq!(
        place(&fill("125 °C: contact", "")),
        vec!["125 °C", "contact"]
    );
    assert_eq!(place(&fill("", "sizes")), vec!["sizes"]);
    assert!(place(&fill("", "")).is_empty());
}

use electromigration_report_rust_proto::ledare::{LayerCurrent, NetCurrent, WireCurrent};
use em_network::Amount;
use em_network::entering::Inlet;
use readings_rust_proto::ledare::pool_readings::{Held, HeldDevice};
use signoff_readings::PartReading;

/// A wire over its limit, held whole by `instance`.
fn over(instance: &str) -> WireCurrent {
    WireCurrent {
        instance: instance.to_string(),
        ..Default::default()
    }
}

/// A report of one net, its layer "m1" over its limit at each of
/// `instances`, and its layer "contact" of a worst of `limit_ma`.
fn report_of(instances: &[&str], limit_ma: f64) -> ElectromigrationReport {
    let worst = |limit_ma: f64| WireCurrent {
        limit_ma,
        ..Default::default()
    };
    ElectromigrationReport {
        limits_c: 125.0,
        nets: vec![NetCurrent {
            net: "a".to_string(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".to_string(),
                    worst: worst(2.0).into(),
                    over: instances.iter().map(|i| over(i)).collect(),
                    ..Default::default()
                },
                LayerCurrent {
                    layer: "contact".to_string(),
                    worst: worst(limit_ma).into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Each wire over its limit that a child's cell holds whole is named by
/// the child's target, of the readings' children; the cell's own, and
/// another instance's, by none.
#[test]
fn a_child_s_wires_named_by_its_target() {
    let mut report = report_of(&["X1", "", "X9"], 0.0);
    let readings = PoolReadings {
        children: [("X1".to_string(), "//t:child".to_string())]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    mark_children(&mut report, &readings);
    let children: Vec<&str> = report.nets[0].layers[0]
        .over
        .iter()
        .map(|w| w.child.as_str())
        .collect();
    assert_eq!(children, ["//t:child", "", ""]);
}

/// A fill of Ledare's of the electromigration limits, at `figure`.
fn fill(figure: &str, estimate: &str) -> EstimatedFigure {
    EstimatedFigure {
        hazard: ELECTROMIGRATION.to_string(),
        figure: figure.to_string(),
        estimate: estimate.to_string(),
        ..Default::default()
    }
}

/// Each estimate that gives a limit of the report's column is named on
/// each layer that it held, a layer's before the column's, in its words
/// with how many it held; a layer whose worst has no limit is held by none;
/// another column's estimate isn't named; the column's derating is its
/// estimate's.
#[test]
fn whose_each_limit_is() {
    let mut deratings = Dict::new();
    deratings.insert("column".to_string(), 0.5);
    let limits = Limits {
        fills: vec![
            fill("85 °C", "cooler"),
            fill("125 °C", "column"),
            fill("125 °C: contact", "contact"),
            fill("125 °C: capm", "plate"),
        ],
        deratings,
    };
    let mut report = report_of(&[], 1.0);
    mark_estimates(&mut report, &limits);
    let estimates: Vec<&str> = (report.nets[0].layers.iter())
        .map(|l| l.estimate.as_str())
        .collect();
    assert_eq!(estimates, ["column", "contact"]);
    let words: Vec<(&str, i32)> = (report.estimated.iter())
        .map(|e| (e.estimate.as_str(), e.held))
        .collect();
    assert_eq!(words, [("column", 1), ("contact", 1), ("plate", 0)]);
    assert_eq!(report.estimated_derating, 0.5);
    // A layer of no limit holds none.
    let mut unlimited = report_of(&[], 0.0);
    mark_estimates(&mut unlimited, &limits);
    assert_eq!(unlimited.nets[0].layers[1].estimate, "");
    assert_eq!(unlimited.estimated[1].held, 0);
}

/// The inlets of one MOSFET, M1, its drain and its source into regions 0
/// and 1, and a resistor's, R1, both ends into region 1, by half each.
fn inlets() -> Inlets {
    let inlet = |device: &str, terminal: &str, region: i64, part: i128, parts: i128| Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        part: Amount::Int(part),
        parts: Amount::Int(parts),
    };
    Inlets {
        inlets: vec![
            inlet("M1", "d", 0, 1, 1),
            inlet("M1", "s", 1, 1, 1),
            inlet("R1", "a", 1, 1, 2),
            inlet("R1", "b", 1, 1, 2),
        ],
        kinds: vec![
            ("M1".to_string(), Some("mosfet")),
            ("R1".to_string(), Some("pdk_resistor")),
            ("V1".to_string(), Some("voltage_source")),
        ],
        passives: vec![("R1".to_string(), "a resistor".to_string())],
        drawn: vec!["R1".to_string()],
        ..Default::default()
    }
}

/// A DC state's currents, by device and terminal.
fn held(devices: &[(&str, &[(&str, f64)])]) -> Measured {
    Measured::Held(
        (devices.iter())
            .map(|(d, t)| {
                (
                    d.to_string(),
                    t.iter().map(|(t, v)| (t.to_string(), *v)).collect(),
                )
            })
            .collect(),
    )
}

/// What enters each region: into the net, out of the device, its sizes
/// apart; a passive that draws less than 1 pA at every time is left out,
/// by its size.
#[test]
fn what_enters_each_region() {
    let at = At {
        state: "on".to_string(),
        condition: String::new(),
    };
    let measured = held(&[
        ("M1", &[("d", 1e-3), ("s", -1e-3)]),
        ("R1", &[("a", 2e-13), ("b", -2e-13)]),
    ]);
    let found = entering_of(&inlets(), &at, &measured).expect("entering");
    assert_eq!(found.amperes, vec![(0, vec![-1e-3]), (1, vec![1e-3])]);
    assert_eq!(found.gross[&1], vec![1e-3]);
    // R1, quiet, is left out of region 1, by its terminals' sizes.
    assert_eq!(found.left_out[&1], vec![2e-13]);
    // A current that isn't finite.
    let nan = held(&[("M1", &[("d", f64::NAN), ("s", 0.0)])]);
    assert_eq!(
        entering_of(&inlets(), &at, &nan),
        Err(Failure::Reported(
            "M1's current into its d is nan, not a finite current".to_string()
        ))
    );
    // A kind that the check doesn't place, drawing current.
    let source = held(&[("V1", &[("p", 1e-3), ("n", -1e-3)])]);
    assert_eq!(
        entering_of(&inlets(), &at, &source),
        Err(Failure::Reported(
            "V1, a voltage_source, draws current, and the check knows only how MOSFETs', \
             resistors', capacitors' and diodes' enters their nets"
                .to_string()
        ))
    );
    // A passive drawing current that the cell has none of the strips of.
    let mut undrawn = inlets();
    undrawn.drawn.clear();
    let drawing = held(&[("R1", &[("a", 1e-3), ("b", -1e-3)])]);
    let found = entering_of(&undrawn, &at, &drawing);
    assert!(
        matches!(&found, Err(Failure::Reported(words))
            if words.starts_with("R1, a resistor, draws current, and the cell has none of its strips")),
        "{found:?}"
    );
}

/// What enters each region over a period of three times: a current of one
/// sample at every time; one of another number of samples than the
/// period's times refused, in NumPy's `broadcast_to`'s words, as
/// measuring.rs's `by_region` refuses it; and a sample that isn't finite
/// reported at a time of the period.
#[test]
fn what_enters_over_a_period() {
    let at = At {
        state: "cycling".to_string(),
        condition: String::new(),
    };
    let cycled = |d: Vec<f64>, s: Vec<f64>| Measured::Cycled {
        times: vec![0.0, 1e-9, 2e-9],
        currents: [(
            "M1".to_string(),
            [("d".to_string(), d), ("s".to_string(), s)]
                .into_iter()
                .collect(),
        )]
        .into_iter()
        .collect(),
    };
    let found = entering_of(&inlets(), &at, &cycled(vec![1e-3], vec![-1e-3])).expect("entering");
    assert_eq!(found.amperes, vec![(0, vec![-1e-3; 3]), (1, vec![1e-3; 3])]);
    assert_eq!(found.times, Some(vec![0.0, 1e-9, 2e-9]));
    for samples in [2, 0, 4] {
        let wrong = cycled(vec![1e-4; samples], vec![-1e-4; samples]);
        assert_eq!(
            entering_of(&inlets(), &at, &wrong),
            Err(Failure::Raised(Raised::new(
                Class::ValueError,
                format!(
                    "operands could not be broadcast together with remapped shapes \
                     [original->remapped]: ({samples},)  and requested shape (3,)"
                )
            ))),
            "{samples} samples"
        );
    }
    let infinite = cycled(vec![1e-3, f64::INFINITY, 0.0], vec![0.0; 3]);
    assert_eq!(
        entering_of(&inlets(), &at, &infinite),
        Err(Failure::Reported(
            "M1's current into its d is inf at a time of the period, not a finite current"
                .to_string()
        ))
    );
}

/// The pool's currents by state and condition, a later reading of one in
/// an earlier one's place; a reading of no values none; a period's each
/// fetched.
#[test]
fn the_pool_s_currents() {
    let device = |name: &str, value: f64| HeldDevice {
        name: name.to_string(),
        terminals: vec!["d".to_string()],
        values: vec![value],
        ..Default::default()
    };
    let reading = |state: &str, measured: PartMeasured| PartReading {
        state: state.to_string(),
        condition: "tt".to_string(),
        measured,
    };
    let held = |value: f64| {
        let held = Held {
            devices: vec![device("M1", value)],
            ..Default::default()
        };
        PartMeasured::Held(signoff_readings::Voltages::of(&held))
    };
    let part = PoolPart {
        file: true,
        read: true,
        currents: vec![
            reading("a", held(1.0)),
            reading("b", PartMeasured::Unset),
            reading("a", held(2.0)),
            reading(
                "c",
                PartMeasured::Cycled {
                    times: vec![0.0, 1.0],
                    devices: vec!["M2".to_string()],
                },
            ),
        ],
        ..Default::default()
    };
    let fetched = |k: usize, d: usize| -> Result<Dict<String, Vec<f64>>, Raised> {
        Ok([(format!("{k}:{d}"), vec![k as f64, d as f64])]
            .into_iter()
            .collect())
    };
    let found = currents(&part, fetched, unstored).expect("currents");
    let states: Vec<&str> = found.iter().map(|(at, _)| at.state.as_str()).collect();
    assert_eq!(states, ["a", "b", "c"]);
    let at = |state: &str| At {
        state: state.to_string(),
        condition: "tt".to_string(),
    };
    let Some(Measured::Held(a)) = found.get(&at("a")) else {
        panic!("a DC state");
    };
    assert_eq!(
        a.get(&"M1".to_string())
            .and_then(|t| t.get(&"d".to_string())),
        Some(&2.0)
    );
    assert!(matches!(found.get(&at("b")), Some(Measured::Held(b)) if b.is_empty()));
    let Some(Measured::Cycled {
        times,
        currents: devices,
    }) = found.get(&at("c"))
    else {
        panic!("a period");
    };
    assert_eq!(times, &vec![0.0, 1.0]);
    assert!(
        devices
            .get(&"M2".to_string())
            .is_some_and(|t| t.get(&"3:0".to_string()).is_some())
    );
    // A part that the action didn't read is refused.
    let unread = PoolPart {
        file: true,
        ..Default::default()
    };
    assert!(matches!(
        currents(&unread, fetched, unstored),
        Err(Failure::Raised(_))
    ));
}

/// The `Stored` of a reading, of readings that hold none.
fn unstored(k: usize) -> Result<Rc<Stored>, Raised> {
    panic!("reading {k} names no plot's rows")
}

// What measure_test.py held measure.py's `measure` to, of cells drawn and
// the currents through their devices given, and what entering_test.py held
// it to of a capacitor's plates: the measuring of check.rs (`measure`),
// which the check's program measures a target with, of the check's
// fixtures drawn (electromigration_fixtures.py), measure.py and its binding
// having gone (proposals/done/layout_in_rust.md, step 16j).

/// The package whose fixtures these are.
const FIXTURES: &str = "ledare/toolbox/signoff/electromigration";

/// The typical corner and the nominal supply at 125 °C, as a condition's
/// description names them (testing.py's `TT`).
const TT: &str = "tt, 125 °C, vdd 3.3 V";

/// A milliampere, in amperes.
const MA: f64 = 1e-3;

/// A drawn fixture's cells, its circuit and its PDK's descriptor, and the
/// rules that it is measured by.
struct Fixture {
    tree: Tree,
    package: Package,
    pdk: Pdk,
    tech: Tech,
}

fn fixture(name: &str) -> Fixture {
    let pdk = signoff_fixtures::descriptor(FIXTURES, name);
    Fixture {
        tree: signoff_fixtures::tree(FIXTURES, name),
        package: signoff_fixtures::circuit(FIXTURES, name),
        tech: Tech::new(pdk.clone()).expect("the PDK's rules"),
        pdk,
    }
}

/// `fixture` measured at a junction of `temperature_c`, at `currents`, each
/// a DC state's or an activity's at a condition, as measure.py's `measure`
/// measured it: its report and its problems, or what refused it.
fn measured(
    fixture: &Fixture,
    temperature_c: f64,
    currents: Vec<(At, Measured)>,
) -> Result<(ElectromigrationReport, Vec<String>), Failure> {
    let readings = PoolReadings::default();
    let check = Check {
        tree: &fixture.tree,
        package: &fixture.package,
        pdk: &fixture.pdk,
        tech: &fixture.tech,
        readings: &readings,
        plots: &Plots::none(),
        target: "//t",
        limits: None,
    };
    measure(&check, temperature_c, &currents.into_iter().collect())
}

/// The words of what refused a measuring, reported as the check reports
/// it.
fn reported(found: Result<(ElectromigrationReport, Vec<String>), Failure>) -> String {
    match found {
        Err(Failure::Reported(words)) => words,
        Err(Failure::Raised(raised)) => panic!("raised, not reported: {raised:?}"),
        Ok(_) => panic!("measured"),
    }
}

fn at(state: &str, condition: &str) -> At {
    At {
        state: state.to_string(),
        condition: condition.to_string(),
    }
}

/// Each device's current into each of its terminals, at each of `times`
/// of an activity's period.
/// A device's name and its terminals' currents at each time of a period.
type Waveforms<'a> = (&'a str, &'a [(&'a str, Vec<f64>)]);

fn cycled(times: &[f64], devices: &[Waveforms<'_>]) -> Measured {
    Measured::Cycled {
        times: times.to_vec(),
        currents: (devices.iter())
            .map(|(device, terminals)| {
                let terminals = (terminals.iter())
                    .map(|(terminal, amperes)| (terminal.to_string(), amperes.clone()))
                    .collect();
                (device.to_string(), terminals)
            })
            .collect(),
    }
}

/// testing.py's `through_inverter`: `amperes` from vdd through MP and MN
/// to vss, into each terminal, MP's and MN's named `prefix` and their
/// names.
/// Each device's terminals' currents, by its name.
type Terminals = Vec<(String, Vec<(&'static str, f64)>)>;

fn inverter_terminals(prefix: &str, amperes: f64) -> Terminals {
    vec![
        (
            format!("{prefix}MP"),
            vec![("s", amperes), ("d", -amperes), ("g", 0.0), ("b", 0.0)],
        ),
        (
            format!("{prefix}MN"),
            vec![("d", amperes), ("s", -amperes), ("g", 0.0), ("b", 0.0)],
        ),
    ]
}

/// Devices' terminals' currents, as `held` takes them.
fn held_of(devices: &[(String, Vec<(&'static str, f64)>)]) -> Measured {
    let named: Vec<(&str, &[(&str, f64)])> = (devices.iter())
        .map(|(device, terminals)| (device.as_str(), terminals.as_slice()))
        .collect();
    held(&named)
}

fn through_inverter(amperes: f64) -> Measured {
    held_of(&inverter_terminals("", amperes))
}

/// testing.py's `through_chain`: `first` through X1's MOSFETs and `second`
/// through X2's, named as the chain's flat netlist names them.
fn through_chain(first: f64, second: f64) -> Measured {
    let mut devices = inverter_terminals("XX1.", first);
    devices.extend(inverter_terminals("XX2.", second));
    held_of(&devices)
}

/// measure_test.py's `_cycle`: the inverter's currents over a period,
/// `into_y` at each of `times`, from vdd through MP into y where it is
/// positive, and out of y through MN to vss where it is negative.
fn cycle(times: &[f64], into_y: &[f64]) -> Measured {
    let up: Vec<f64> = into_y.iter().map(|c| c.max(0.0)).collect();
    let down: Vec<f64> = into_y.iter().map(|c| (-c).max(0.0)).collect();
    let negated = |v: &[f64]| v.iter().map(|x| -x).collect::<Vec<f64>>();
    let none = vec![0.0; times.len()];
    cycled(
        times,
        &[
            (
                "MP",
                &[
                    ("s", up.clone()),
                    ("d", negated(&up)),
                    ("g", none.clone()),
                    ("b", none.clone()),
                ],
            ),
            (
                "MN",
                &[
                    ("d", down.clone()),
                    ("s", negated(&down)),
                    ("g", none.clone()),
                    ("b", none),
                ],
            ),
        ],
    )
}

/// measure_test.py's `_through_plates`: `first` into b from a1 through C1,
/// and `second` out of b to a2 through C2, at a DC state.
fn through_plates(first: f64, second: f64) -> Measured {
    held(&[
        ("C1", &[("a", first), ("b", -first)]),
        ("C2", &[("a", -second), ("b", second)]),
    ])
}

/// `through_plates` at each of `times`.
fn through_plates_over(times: &[f64], first: &[f64], second: &[f64]) -> Measured {
    let negated = |v: &[f64]| v.iter().map(|x| -x).collect::<Vec<f64>>();
    cycled(
        times,
        &[
            ("C1", &[("a", first.to_vec()), ("b", negated(first))]),
            ("C2", &[("a", negated(second)), ("b", second.to_vec())]),
        ],
    )
}

/// What `report` gives of `net`'s `layer` (testing.py's `layer_of`).
fn layer_of<'a>(report: &'a ElectromigrationReport, net: &str, layer: &str) -> &'a LayerCurrent {
    let found = (report.nets.iter())
        .find(|n| n.net == net)
        .unwrap_or_else(|| panic!("no net {net}"));
    (found.layers.iter())
        .find(|m| m.layer == layer)
        .unwrap_or_else(|| panic!("no layer {layer} of {net}"))
}

/// The worst wire or cut of `net`, of its limit, the first of the largest
/// (measure_test.py's `_worst_of`).
fn worst_of<'a>(report: &'a ElectromigrationReport, net: &str) -> &'a WireCurrent {
    let found = report.nets.iter().find(|n| n.net == net).expect("the net");
    let mut worst: Option<&WireCurrent> = None;
    for layer in &found.layers {
        if worst.is_none_or(|w| layer.worst.ratio > w.ratio) {
            worst = Some(&layer.worst);
        }
    }
    worst.expect("a layer")
}

/// What each net carries, by its name.
fn carried(report: &ElectromigrationReport) -> HashMap<String, f64> {
    (report.nets.iter())
        .map(|n| (n.net.clone(), n.amperes))
        .collect()
}

/// Whether `a` is `b` to `places` decimal places, as `assertAlmostEqual`
/// holds it.
fn almost(a: f64, b: f64, places: i32) -> bool {
    (a - b).abs() < 0.5 * 10f64.powi(-places)
}

/// NumPy's `linspace(0, stop, count)`.
fn linspace(stop: f64, count: usize) -> Vec<f64> {
    (0..count)
        .map(|k| stop * k as f64 / (count - 1) as f64)
        .collect()
}

/// Its supplies carry what flows through it; y carries nothing through
/// its pin, but from MP's drain to MN's; at 0.1 mA nothing is over a limit
/// (`test_the_inverters_currents`).
#[test]
fn the_inverter_s_currents() {
    let inverter = fixture("inverter_gf180mcuD");
    let (mut report, problems) = measured(
        &inverter,
        125.0,
        vec![(at("on", TT), through_inverter(0.1 * MA))],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((report.temperature_c, report.limits_c), (125.0, 125.0));
    let amperes = carried(&report);
    let mut nets: Vec<&str> = amperes.keys().map(String::as_str).collect();
    nets.sort();
    assert_eq!(nets, ["vdd", "vss", "y"]);
    for net in ["vdd", "vss", "y"] {
        assert!(almost(amperes[net] / MA, 0.1, 7), "{net}: {}", amperes[net]);
    }
    let vdd = report.nets.iter().find(|n| n.net == "vdd").unwrap();
    assert_eq!(vdd.layers[0].layer, "m1");
    assert!(vdd.layers.iter().any(|m| m.layer == "contact"));
    for measured in &vdd.layers {
        assert!(measured.worst.ratio < 1.0, "{}", measured.layer);
        assert!(measured.over.is_empty(), "{}", measured.layer);
        assert_eq!(measured.worst.state, "on", "{}", measured.layer);
    }
    let known = electromigration_reading::known_problems(&mut report, &[], &mut Vec::new());
    assert_eq!(known, Vec::<String>::new());
    let summary = electromigration_reading::summary(&report);
    assert!(
        summary.contains("0 wires and 0 cuts over their limits"),
        "{summary}"
    );
}

/// On b's bottom plate, which no pin leads out of, C1 lets in 1.2 pA and
/// C2, which draws less than 1 pA, would let out 0.4 pA: with C2's
/// current, 0.8 pA is left, under 1 pA, so the piece balances, and it
/// balances with C2's left out too, at a DC state and at each time of a
/// period, as the balance tolerates what the floor leaves out; the bottom
/// plate carries C1's current from where it enters to where it leaves,
/// through its other terminals
/// (`test_what_the_floor_leaves_out_of_a_piece_without_a_pin`).
#[test]
fn what_the_floor_leaves_out_of_a_piece_without_a_pin() {
    let capacitors = fixture("capacitors_gf180mcuD");
    let times = linspace(1e-9, 3);
    let (report, problems) = measured(
        &capacitors,
        125.0,
        vec![
            (at("on", TT), through_plates(1.2e-12, 4e-13)),
            (
                at("cycling", TT),
                through_plates_over(&times, &[1.2e-12; 3], &[4e-13; 3]),
            ),
        ],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let b = carried(&report)["b"];
    assert!((b - 1.2e-12).abs() <= 1e-21, "{b}");
}

/// Where C1 lets 5 pA into b's bottom plate, which no pin leads out of,
/// 4.6 pA is left with C2's 0.4 pA, more than C2's current could explain:
/// the piece fails, at a DC state and over a period, as it would with C2's
/// current let in (`test_an_imbalance_beyond_what_the_floor_left_out_fails`).
#[test]
fn an_imbalance_beyond_what_the_floor_left_out_fails() {
    let capacitors = fixture("capacitors_gf180mcuD");
    let times = linspace(1e-9, 3);
    let (_, problems) = measured(
        &capacitors,
        125.0,
        vec![
            (at("on", TT), through_plates(5e-12, 4e-13)),
            (
                at("cycling", TT),
                through_plates_over(&times, &[5e-12; 3], &[4e-13; 3]),
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        problems,
        [
            format!("on at {TT}: 5e-06 uA enters a piece of b's metal that no pin leads out of"),
            format!(
                "cycling at {TT}: 5e-06 uA enters a piece of b's metal that no pin leads out \
                 of, at its worst time"
            ),
        ]
    );
}

/// A passive's current that isn't finite at a DC state or at any time, as
/// a simulation that didn't converge gives, fails, rather than reading as
/// none, or widening the balance of b's bottom plate, where C1's 5 pA would
/// fail (`test_a_current_that_isnt_finite`).
#[test]
fn a_current_that_isn_t_finite() {
    let capacitors = fixture("capacitors_gf180mcuD");
    let times = linspace(1e-9, 3);
    for (currents, when) in [
        (through_plates(5e-12, f64::NAN), ""),
        (
            through_plates_over(&times, &[5e-12; 3], &[3e-13, f64::NAN, 3e-13]),
            " at a time of the period",
        ),
    ] {
        let words = reported(measured(&capacitors, 125.0, vec![(at("on", TT), currents)]));
        assert!(
            words.contains(&format!(
                "C2's current into its a is nan{when}, not a finite current"
            )),
            "{words}"
        );
    }
}

/// A junction at 90 °C takes the column at 110 °C, the coolest that is
/// as hot; one at 130 °C, above every column, is refused
/// (`test_a_cooler_junction_takes_a_hotter_column`).
#[test]
fn a_cooler_junction_takes_a_hotter_column() {
    let inverter = fixture("inverter_gf180mcuD");
    let on = || vec![(at("on", TT), through_inverter(MA))];
    let (report, _) = measured(&inverter, 90.0, on()).unwrap();
    assert_eq!(report.limits_c, 110.0);
    let words = reported(measured(&inverter, 130.0, on()));
    assert!(
        words.contains("no source covers gf180mcuD at 130 °C"),
        "{words}"
    );
}

/// The chain's second stage, turned and mirrored every way, carrying what
/// the inverter alone does, puts the same through each wire, beside the
/// first stage, level with it, as alone: a figure within 1e-9 of its net's
/// largest, as a layer that carries next to nothing carries the rounding
/// of its net's currents, which the factorization's order, another for the
/// flat cell, moves (`test_an_oriented_child_carries_what_it_does_alone`).
#[test]
fn an_oriented_child_carries_what_it_does_alone() {
    let (alone, problems) = measured(
        &fixture("inverter_gf180mcuD"),
        125.0,
        vec![(at("on", TT), through_inverter(MA))],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let to_parent: HashMap<&str, &str> = [("a", "mid"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]
        .into_iter()
        .collect();
    for rotation in [0, 90, 180, 270] {
        for mirrored in ["", "_mirrored"] {
            let name = format!("oriented_{rotation}{mirrored}_gf180mcuD");
            let (report, problems) = measured(
                &fixture(&name),
                125.0,
                vec![(at("on", TT), through_chain(0.0, MA))],
            )
            .unwrap();
            assert!(problems.is_empty(), "{name}: {problems:?}");
            for net in &alone.nets {
                let largest = net
                    .layers
                    .iter()
                    .map(|m| m.worst.value_ma)
                    .fold(f64::NEG_INFINITY, f64::max);
                for measured in &net.layers {
                    let got = layer_of(&report, to_parent[net.net.as_str()], &measured.layer);
                    let expected = measured.worst.value_ma;
                    assert!(
                        (got.worst.value_ma - expected).abs() <= (1e-9 * largest).max(1e-12),
                        "{name}: {} {}: {} against {expected}",
                        net.net,
                        measured.layer,
                        got.worst.value_ma
                    );
                    if expected > 1e-9 {
                        assert_eq!(got.worst.instance, "X2", "{name}: {}", measured.layer);
                    }
                }
            }
        }
    }
}

/// Devices two levels down are named as the simulator names them; a shape
/// there is held by the instance one level down, on its net as that
/// instance names it; and the nets carry their devices' sums
/// (`test_two_levels_of_hierarchy`).
#[test]
fn two_levels_of_hierarchy() {
    let chains = fixture("chains_gf180mcuD");
    let flat = Flat::of(&chains.tree, &chains.package).expect("flat");
    let found =
        super::inlets(&chains.tree, &chains.package, &chains.pdk, &flat, false).expect("inlets");
    let kinds: HashSet<&str> = found.kinds.iter().map(|(name, _)| name.as_str()).collect();
    let mut named = HashSet::new();
    for outer in ["X1", "X2"] {
        for stage in ["X1", "X2"] {
            for device in ["MP", "MN"] {
                named.insert(format!("X{outer}.X{stage}.{device}"));
            }
        }
    }
    assert_eq!(kinds, named.iter().map(String::as_str).collect());
    for held in [("X1", "mid"), ("X2", "vdd")] {
        assert!(
            flat.held
                .contains(&(held.0.to_string(), held.1.to_string())),
            "{held:?}"
        );
    }
    let nets: HashSet<&str> = flat.shapes.iter().map(|s| s.net.as_ref()).collect();
    for net in ["X1/mid", "X2/mid", "m", "vdd2"] {
        assert!(nets.contains(net), "{net}");
    }
    let mut devices = Vec::new();
    for (outer, amperes) in [("X1", 0.01 * MA), ("X2", 0.03 * MA)] {
        for (stage, times) in [("X1", 1.0), ("X2", 2.0)] {
            devices.extend(inverter_terminals(
                &format!("X{outer}.X{stage}."),
                amperes * times,
            ));
        }
    }
    let (report, problems) =
        measured(&chains, 125.0, vec![(at("on", TT), held_of(&devices))]).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let amperes = carried(&report);
    for (net, expected) in [("vdd", 0.03), ("vdd2", 0.09), ("vss", 0.12)] {
        assert!(
            almost(amperes[net] / MA, expected, 9),
            "{net}: {}",
            amperes[net]
        );
    }
}

/// On gf180mcuD, y's current reverses between its pin and the drains,
/// where both halves of the period pass; but each drain's strap and
/// contacts carry one half, one way, which the steady limit holds tighter.
/// vdd's doesn't reverse, and is held to the steady limit by its average,
/// as a DC state's current is, 0.4 of what a steady current of the pulses'
/// height puts through it (`test_an_output_that_charges_and_discharges`).
#[test]
fn an_output_that_charges_and_discharges() {
    let inverter = fixture("inverter_gf180mcuD");
    let times = [0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0];
    let amperes = 0.1 * MA;
    let into_y = [0.0, amperes, amperes, 0.0, -amperes, -amperes, 0.0];
    let (report, problems) = measured(
        &inverter,
        125.0,
        vec![(at("cycling", TT), cycle(&times, &into_y))],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(report.states.is_empty());
    assert_eq!(report.activities, ["cycling"]);
    let y = report.nets.iter().find(|n| n.net == "y").unwrap();
    let figure = |layer: &str| {
        let m = y.layers.iter().find(|m| m.layer == layer).unwrap();
        (m.worst.figure.clone(), m.worst.limit_ma)
    };
    assert_eq!(figure("m1"), ("average".to_string(), 0.67));
    assert_eq!(figure("contact"), ("average".to_string(), 0.18));
    for net in ["vdd", "vss"] {
        let found = report.nets.iter().find(|n| n.net == net).unwrap();
        let figures: HashSet<&str> = found
            .layers
            .iter()
            .map(|m| m.worst.figure.as_str())
            .collect();
        assert_eq!(figures, ["average"].into_iter().collect(), "{net}");
    }
    let (steady, _) = measured(
        &inverter,
        125.0,
        vec![(at("on", TT), through_inverter(amperes))],
    )
    .unwrap();
    for net in ["vdd", "vss"] {
        let ratio = worst_of(&report, net).value_ma / worst_of(&steady, net).value_ma;
        assert!(almost(ratio, 0.4, 7), "{net}: {ratio}");
    }
    assert!(almost(carried(&report)["vdd"] / amperes, 0.4, 7));
    let summary = electromigration_reading::summary(&report);
    assert!(summary.contains("; the activity cycling\n"), "{summary}");
}

/// On sky130A, short pulses each way are held to the RMS limit on the
/// metals, where it is the nearer, and on the cuts, which have none, by
/// each direction's average to the steady limit (`test_pulses_on_sky130A`).
#[test]
fn pulses_on_sky130a() {
    let inverter = fixture("drawn_inverter_sky130A");
    let amperes = 0.1 * MA;
    let times = [0.0, 0.01, 0.04, 0.05, 0.5, 0.51, 0.54, 0.55, 1.0];
    let into_y = [
        0.0, amperes, amperes, 0.0, 0.0, -amperes, -amperes, 0.0, 0.0,
    ];
    let (report, problems) = measured(
        &inverter,
        90.0,
        vec![(
            at("cycling", "tt, 90 °C, vdd 1.8 V"),
            cycle(&times, &into_y),
        )],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let cuts = ["mcon", "via1", "via2", "via3", "via4"];
    let y = report.nets.iter().find(|n| n.net == "y").unwrap();
    let mut figures = HashSet::new();
    for measured in &y.layers {
        if measured.worst.limit_ma == 0.0 {
            continue;
        }
        let figure = measured.worst.figure.as_str();
        figures.insert(figure);
        if cuts.contains(&measured.layer.as_str()) {
            // A cut that only one half of the period passes holds its
            // average, as large as its direction's.
            assert!(
                ["average", "each direction"].contains(&figure),
                "{}: {figure}",
                measured.layer
            );
        } else {
            assert_eq!(figure, "rms", "{}", measured.layer);
            let limit = (inverter.tech)
                .reversing_limit(&measured.layer, 90.0, tech::Reversing::Rms, "")
                .expect("an RMS limit");
            assert_eq!(measured.worst.limit_ma, limit, "{}", measured.layer);
        }
    }
    assert!(figures.contains("rms"));
}

/// A capacitor's current, over a period, is held where its plates' metal
/// carries it to their cuts and pins: both plates' nets carry it
/// (entering_test.py's `test_a_capacitors_current_enters_where_its_plates_face`,
/// whose entering stays its own).
#[test]
fn a_capacitor_s_plates_carry_its_current() {
    let plates = fixture("plates_gf180mcuD");
    let times = linspace(1e-9, 5);
    let swing: Vec<f64> = [0.0, 1.0, 0.0, -1.0, 0.0].iter().map(|v| v * MA).collect();
    let negated: Vec<f64> = swing.iter().map(|v| -v).collect();
    let (report, problems) = measured(
        &plates,
        125.0,
        vec![(
            at("charging", TT),
            cycled(&times, &[("C1", &[("a", swing), ("b", negated)])]),
        )],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let amperes = carried(&report);
    let mut nets: Vec<&str> = amperes.keys().map(String::as_str).collect();
    nets.sort();
    assert_eq!(nets, ["a", "b"]);
    assert!(almost(amperes["a"] / MA, 0.5, 7), "{}", amperes["a"]);
    let layers: HashSet<(&str, &str)> = (report.nets.iter())
        .flat_map(|n| {
            n.layers
                .iter()
                .map(move |m| (n.net.as_str(), m.layer.as_str()))
        })
        .collect();
    assert!(layers.contains(&("a", "capm_via")), "{layers:?}");
    assert!(layers.contains(&("b", "m4")), "{layers:?}");
}

/// The report's DC states, each named once in the order first given, of
/// four entries over two conditions; and its activities in theirs, the
/// second at a later condition: check.rs's `measure_entering` writes them,
/// as measure.py did (measure_test.py's
/// `test_the_states_and_activities_by_their_first_entries`, commit 696f43353).
/// And of both kinds mixed, each kind's apart: a state `z` given before a
/// state `a`, an activity repeated at a later condition, and a name that is
/// both a state and an activity, in each list where its kind first gives
/// it, so that neither a sort nor one list of names for both kinds passes.
#[test]
fn the_states_and_activities_by_their_first_entries() {
    let inverter = fixture("inverter_gf180mcuD");
    let ff = "ff, 125 °C, vdd 3.63 V";
    let (report, problems) = measured(
        &inverter,
        125.0,
        vec![
            (at("idle", TT), through_inverter(MA)),
            (at("loaded", TT), through_inverter(0.5 * MA)),
            (at("idle", ff), through_inverter(0.8 * MA)),
            (at("loaded", ff), through_inverter(0.4 * MA)),
        ],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.states, ["idle", "loaded"]);
    assert!(report.activities.is_empty());
    let times = [0.0, 0.25, 0.75, 1.0];
    let into_y = [0.0, 0.08 * MA, 0.08 * MA, 0.0];
    let (report, problems) = measured(
        &inverter,
        125.0,
        vec![
            (at("first", TT), cycle(&times, &into_y)),
            (at("second", ff), cycle(&times, &into_y)),
        ],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.activities, ["first", "second"]);
    assert!(report.states.is_empty());
    let (report, problems) = measured(
        &inverter,
        125.0,
        vec![
            (at("z", TT), through_inverter(MA)),
            (at("cycling", TT), cycle(&times, &into_y)),
            (at("a", TT), through_inverter(0.5 * MA)),
            (at("both", TT), through_inverter(0.4 * MA)),
            (at("z", ff), through_inverter(0.8 * MA)),
            (at("cycling", ff), cycle(&times, &into_y)),
            (at("both", ff), cycle(&times, &into_y)),
        ],
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.states, ["z", "a", "both"]);
    assert_eq!(report.activities, ["cycling", "both"]);
}

/// Where poly is meshed, a gate's current enters a face of poly over each
/// finger's channel, rather than the poly's region: each gate's inlet is
/// keyed by a face's key, each face of poly, keyed past the cell's regions;
/// without poly meshed, no face (poly_test.py's
/// `test_a_gates_current_enters_over_its_channel`, of check.rs's `inlets`,
/// which the poly checks call as inlets.py's `inlets_of` was).
#[test]
fn a_gate_s_current_enters_over_its_channel() {
    let inverter = fixture("inverter_gf180mcuD");
    let (tree, package, pdk) = (&inverter.tree, &inverter.package, &inverter.pdk);
    let flat = Flat::of(tree, package).expect("the cell flat");
    let found = super::inlets(tree, package, pdk, &flat, true).expect("the inlets");
    let mut gates: Vec<i64> = (found.inlets.iter())
        .filter(|i| i.terminal == "g")
        .map(|i| i.region)
        .collect();
    gates.sort_unstable();
    let mut keys: Vec<i64> = found.faces.iter().map(|f| f.key).collect();
    keys.sort_unstable();
    assert!(!gates.is_empty());
    assert_eq!(gates, keys);
    // Past twice the cell's own shapes, counted from its serialized
    // geometry, a single cell, apart from the flat walk that keys the
    // faces (commit e273eab81).
    let shapes = signoff_fixtures::own(FIXTURES, "inverter_gf180mcuD").len() as i64;
    assert!(shapes > 0);
    for face in &found.faces {
        assert_eq!(&*face.layer, "poly");
        assert!(
            face.key >= 2 * shapes,
            "{} against {shapes} shapes",
            face.key
        );
    }
    let plain = super::inlets(tree, package, pdk, &flat, false).expect("the inlets");
    assert!(plain.faces.is_empty(), "{:?}", plain.faces);
}

/// `mark_children` marks `child` and `field` on both `worst` (even when not
/// over its limit) and every `over` wire/cut, leaving parent-owned entries empty.
#[test]
fn mark_children_marks_both_worst_and_over_with_child_and_field() {
    use electromigration_report_rust_proto::ledare::{
        ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
    };

    let wire = |instance: &str| WireCurrent {
        instance: instance.to_string(),
        instance_net: if instance.is_empty() {
            String::new()
        } else {
            "vdd".to_string()
        },
        ..Default::default()
    };
    let mut report = ElectromigrationReport {
        nets: vec![NetCurrent {
            net: "vdd".to_string(),
            layers: vec![
                // Non-over layer whose worst belongs to X1.
                LayerCurrent {
                    layer: "m1".to_string(),
                    worst: buffa::MessageField::some(wire("X1")),
                    ..Default::default()
                },
                // Over layer with both child-owned and parent-owned wires.
                LayerCurrent {
                    layer: "m2".to_string(),
                    worst: buffa::MessageField::some(wire("X2")),
                    over: vec![wire("X2"), wire("")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut readings = PoolReadings::default();
    readings
        .children
        .insert("X1".to_string(), "//t:child_a".to_string());
    readings
        .children
        .insert("X2".to_string(), "//t:child_b".to_string());
    readings
        .child_fields
        .insert("X1".to_string(), "first".to_string());
    readings
        .child_fields
        .insert("X2".to_string(), "second".to_string());

    super::mark_children(&mut report, &readings);
    let m1 = &report.nets[0].layers[0];
    assert_eq!(m1.worst.child, "//t:child_a");
    assert_eq!(m1.worst.field, "first");
    let m2 = &report.nets[0].layers[1];
    assert_eq!(m2.worst.child, "//t:child_b");
    assert_eq!(m2.worst.field, "second");
    assert_eq!(m2.over[0].child, "//t:child_b");
    assert_eq!(m2.over[0].field, "second");
    assert_eq!(m2.over[1].child, "");
    assert_eq!(m2.over[1].field, "");
}

/// A literal level-1 instance named `"A/B"` alongside nested `"A"` -> `"B"`
/// with different port bindings resolves both top-level nets and level-1 child
/// holders structurally without colliding in either placement order.
#[test]
fn flat_resolves_slash_in_level1_instance_name_without_splitting() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{
        Cell as ProtoCell, Geometry, Library, Placement, Rect as ProtoRect, Shape as ProtoShape,
        cell::Body,
    };
    use circuit_rust_proto::ledare::{
        Connection, Instance as CircuitInstance, Module, Netlist, Package, Port, module,
    };

    let proto_rect = |x0, y0, x1, y1| {
        MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let leaf = ProtoCell {
        name: "leaf".to_string(),
        body: Some(Body::Geometry(Box::new(Geometry {
            shapes: vec![
                ProtoShape {
                    layer: "m1".to_string(),
                    rect: proto_rect(0, 0, 500, 500),
                    net: "p".to_string(),
                    ..Default::default()
                },
                ProtoShape {
                    layer: "m1".to_string(),
                    rect: proto_rect(600, 0, 1100, 500),
                    net: "o".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid = ProtoCell {
        name: "mid".to_string(),
        body: Some(Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "B".to_string(),
                cell: "leaf".to_string(),
                x: 200,
                y: 100,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let place_nested = Placement {
        name: "A".to_string(),
        cell: "mid".to_string(),
        x: 1000,
        y: 0,
        ..Default::default()
    };
    let place_literal = Placement {
        name: "A/B".to_string(),
        cell: "leaf".to_string(),
        x: 5000,
        y: 2000,
        rotation: 90,
        mirror: true,
        ..Default::default()
    };
    let package = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "leaf".to_string(),
                ports: vec![Port {
                    name: "p".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["p".to_string()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "mid".to_string(),
                ports: vec![Port {
                    name: "mid_p".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["mid_p".to_string()],
                    instances: vec![CircuitInstance {
                        name: "B".to_string(),
                        module: "leaf".to_string(),
                        connections: vec![Connection {
                            port: "p".to_string(),
                            net: "mid_p".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "top".to_string(),
                ports: vec![
                    Port {
                        name: "n_nested".to_string(),
                        ..Default::default()
                    },
                    Port {
                        name: "n_literal".to_string(),
                        ..Default::default()
                    },
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["n_nested".to_string(), "n_literal".to_string()],
                    instances: vec![
                        CircuitInstance {
                            name: "A".to_string(),
                            module: "mid".to_string(),
                            connections: vec![Connection {
                                port: "mid_p".to_string(),
                                net: "n_nested".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        CircuitInstance {
                            name: "A/B".to_string(),
                            module: "leaf".to_string(),
                            connections: vec![Connection {
                                port: "p".to_string(),
                                net: "n_literal".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    for (label, placements, expected_nets, expected_held) in [
        (
            "nested_then_literal",
            vec![place_nested.clone(), place_literal.clone()],
            vec!["n_nested", "A/B/o", "n_literal", "A/B/o"],
            vec![
                ("A".to_string(), "mid_p".to_string()),
                // Internal net "o" collides on rendered name "A/B/o" across
                // A -> B and literal A/B: child attribution is cleared.
                (String::new(), String::new()),
                ("A/B".to_string(), "p".to_string()),
                (String::new(), String::new()),
            ],
        ),
        (
            "literal_then_nested",
            vec![place_literal, place_nested],
            vec!["n_literal", "A/B/o", "n_nested", "A/B/o"],
            vec![
                ("A/B".to_string(), "p".to_string()),
                (String::new(), String::new()),
                ("A".to_string(), "mid_p".to_string()),
                (String::new(), String::new()),
            ],
        ),
    ] {
        let top = ProtoCell {
            name: "top".to_string(),
            body: Some(Body::Geometry(Box::new(Geometry {
                placements,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let library = Library {
            top: "top".to_string(),
            cells: vec![leaf.clone(), mid.clone(), top],
            ..Default::default()
        };
        let tree = Tree::read(library.encode_to_vec()).expect("tree");
        let flat = Flat::of(&tree, &package).expect("flat");
        let actual_nets: Vec<&str> = flat.shapes.iter().map(|s| s.net.as_ref()).collect();
        assert_eq!(actual_nets, expected_nets, "{label}");
        assert_eq!(flat.held, expected_held, "{label}");
        assert_eq!(
            flat.instance_transforms["A/B"],
            geometry::Transform {
                x: 5000,
                y: 2000,
                rotation: 90,
                mirror: true,
            },
            "{label}"
        );
    }
}

/// Unnamed direct placements (`&[""]`) and unnamed leaves below a named child
/// (`&["X1", ""]`) resolve port bindings through `Nets::at_segments` while
/// keeping legacy display `paths` and named-holder rules unchanged.
#[test]
fn flat_resolves_unnamed_direct_and_nested_placements() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{
        Cell as ProtoCell, Geometry, Library, Placement, Rect as ProtoRect, Shape as ProtoShape,
        cell::Body,
    };
    use circuit_rust_proto::ledare::{
        Connection, Instance as CircuitInstance, Module, Netlist, Package, Port, module,
    };

    let proto_rect = |x0, y0, x1, y1| {
        MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let leaf = ProtoCell {
        name: "leaf".to_string(),
        body: Some(Body::Geometry(Box::new(Geometry {
            shapes: vec![ProtoShape {
                layer: "m1".to_string(),
                rect: proto_rect(0, 0, 500, 500),
                net: "p".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid = ProtoCell {
        name: "mid".to_string(),
        body: Some(Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: String::new(),
                cell: "leaf".to_string(),
                x: 100,
                y: 0,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = ProtoCell {
        name: "top".to_string(),
        body: Some(Body::Geometry(Box::new(Geometry {
            placements: vec![
                Placement {
                    name: String::new(),
                    cell: "leaf".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "X1".to_string(),
                    cell: "mid".to_string(),
                    x: 2000,
                    y: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![leaf, mid, top],
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("tree");
    let package = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "leaf".to_string(),
                ports: vec![Port {
                    name: "p".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["p".to_string()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "mid".to_string(),
                ports: vec![Port {
                    name: "x1_p".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["x1_p".to_string()],
                    instances: vec![CircuitInstance {
                        name: String::new(),
                        module: "leaf".to_string(),
                        connections: vec![Connection {
                            port: "p".to_string(),
                            net: "x1_p".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["n_direct_unnamed".to_string(), "n_x1_unnamed".to_string()],
                    instances: vec![
                        CircuitInstance {
                            name: String::new(),
                            module: "leaf".to_string(),
                            connections: vec![Connection {
                                port: "p".to_string(),
                                net: "n_direct_unnamed".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        CircuitInstance {
                            name: "X1".to_string(),
                            module: "mid".to_string(),
                            connections: vec![Connection {
                                port: "x1_p".to_string(),
                                net: "n_x1_unnamed".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let flat = Flat::of(&tree, &package).expect("flat");
    let nets: Vec<&str> = flat.shapes.iter().map(|s| s.net.as_ref()).collect();
    assert_eq!(nets, vec!["n_direct_unnamed", "n_x1_unnamed"]);
    assert_eq!(flat.paths, vec!["".to_string(), "X1".to_string()]);
    assert_eq!(
        flat.held,
        vec![
            (String::new(), String::new()),
            ("X1".to_string(), "x1_p".to_string()),
        ]
    );
}

#[path = "check_stored_tests.rs"]
mod stored;
