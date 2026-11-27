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
    let fetched = |k: usize, d: usize| -> Dict<String, Vec<f64>> {
        [(format!("{k}:{d}"), vec![k as f64, d as f64])]
            .into_iter()
            .collect()
    };
    let found = currents(&part, fetched).expect("currents");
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
        currents(&unread, fetched),
        Err(Failure::Raised(_))
    ));
}
