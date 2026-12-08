// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly checks' parts, of figures and runs made up for them: each
//! figure of an answer and what refuses it, poly's sheets, a drop's
//! boundary, nets held to each hazard's figure, listed as the Python
//! listed them, ties and NaN among them, and the declared DC states' readings.

use buffa::MessageField;
use pdk_rust_proto::ledare::Unchecked;

use super::*;

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

/// The one state, at its condition, of the runs made up here.
fn ats() -> Vec<(String, String)> {
    vec![("s".to_string(), "c".to_string())]
}

fn run_of(net: &str, ma_per_um: f64, narrowest_um: f64, drop_mv: f64) -> Run {
    Run {
        net: net.to_string(),
        ma_per_um,
        width_um: narrowest_um,
        narrowest_um,
        x_um: 0.0,
        y_um: 0.0,
        at: 0,
        resistances: "typical",
        exit: "e".to_string(),
        shapes: Vec::new(),
        local_shapes: Vec::new(),
        transform: None,
        instance: String::new(),
        instance_net: String::new(),
        drop_mv,
        drop_at: None,
        drop_resistances: "",
        drop_exit: String::new(),
        judged_ma_per_um: None,
        judged_drop_mv: None,
    }
}

/// Each figure in its unit; the reason of one that its source doesn't
/// give; and another figure, or none, refused in the Python's words.
#[test]
fn each_figure_of_an_answer() {
    let at_most = PolyFigure {
        figure: Some(Figure::AtMost(Box::new(quantity(1.0, "mA/um")))),
        ..Default::default()
    };
    assert_eq!(
        figure(Some(&at_most), "at_most", CURRENTS, "p"),
        Ok(Given::Figure(1.0))
    );
    let multiple = PolyFigure {
        figure: Some(Figure::LeastWidthMultiple(2.0)),
        ..Default::default()
    };
    assert_eq!(
        figure(Some(&multiple), "least_width_multiple", NARROW, "p"),
        Ok(Given::Figure(2.0))
    );
    let unchecked = PolyFigure {
        figure: Some(Figure::Unchecked(Box::new(Unchecked {
            reason: "why".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        figure(Some(&unchecked), DROP, NARROW, "p"),
        Ok(Given::Reason("why".to_string()))
    );
    assert_eq!(
        figure(Some(&multiple), "at_most", CURRENTS, "p"),
        Err(Failure::Reported(
            "p's answer to poly_currents gives least_width_multiple, not its at_most".to_string()
        ))
    );
    assert_eq!(
        figure(None, DROP, NARROW, "p"),
        Err(Failure::Reported(
            "p's answer to narrow_poly gives no figure, not its drop".to_string()
        ))
    );
}

/// Poly's sheets at each set of resistances, in ohms; none, another
/// layer's, or a typical sheet of nought, refused in the Python's words.
#[test]
fn poly_s_sheets() {
    let given = LayerResistance {
        layer: "poly".to_string(),
        typical: MessageField::some(quantity(7.3, "ohm")),
        high: MessageField::some(quantity(15.0, "ohm")),
        low: MessageField::some(quantity(1.0, "ohm")),
        ..Default::default()
    };
    assert_eq!(
        resistances(&given, "p"),
        Ok(Sheets {
            typical: 7.3,
            high: 15.0,
            low: 1.0
        })
    );
    let words = "p's sign-off file gives no resistance of poly (signoff.poly_resistance)";
    let refused = Err(Failure::Reported(words.to_string()));
    assert_eq!(resistances(&LayerResistance::default(), "p"), refused);
    let metal = LayerResistance {
        layer: "m1".to_string(),
        ..given.clone()
    };
    assert_eq!(resistances(&metal, "p"), refused);
    let nought = LayerResistance {
        typical: MessageField::some(quantity(0.0, "ohm")),
        ..given
    };
    assert_eq!(resistances(&nought, "p"), refused);
}

/// A drop just below the figure isn't critical, and one at it is, of the
/// run alone and of a net held to its width (poly_currents_test.py's
/// `test_the_drops_boundary`).
#[test]
fn the_drop_s_boundary() {
    assert!(!critical(1.0 - 1e-6, 1.0));
    assert!(critical(1.0, 1.0));
    assert!(critical(1.0 - 1e-10, 1.0));
    for (drop, over) in [(1.0 - 1e-6, false), (1.0, true)] {
        let nets = held(
            &[run_of("a", 0.1, 0.18, drop)],
            &ats(),
            NARROW,
            2.0,
            0.18,
            1.0,
        )
        .expect("held");
        assert_eq!(nets.len(), 1, "{drop}: {nets:?}");
        assert_eq!(nets[0].over, over, "{drop}");
    }
}

/// A net's verdict is its runs' as judged: runs either side of the
/// operating point's tolerance at the limit give the over one's ratio and
/// verdict, the over listed first whatever their order; and a run that
/// names a cross-section among tied ones is held by its judged figure, not
/// its own (poly_currents_test.py's
/// `test_a_net_is_held_by_its_runs_judged_figures`, whose judged drop is
/// `nets_held_to_a_width_where_the_drop_is_critical`'s).
#[test]
fn a_net_is_held_by_its_runs_judged_figures() {
    let runs = [
        run_of("vdd", 1.0000008, 1.0, 0.0),
        run_of("vdd", 1.0000012, 2.0, 0.0),
    ];
    let nets = held(&runs, &ats(), CURRENTS, 1.0, 0.0, 0.0).expect("held");
    let vdd = &nets[0];
    assert_eq!((vdd.ratio, vdd.over), (1.0000012, true));
    let listed: Vec<(bool, f64)> = vdd.runs.iter().map(|r| (r.over, r.ma_per_um)).collect();
    assert_eq!(listed, [(true, 1.0000012), (false, 1.0000008)]);
    let mut named = run_of("vdd", 1.0, 1.0, 0.0);
    named.judged_ma_per_um = Some(1.5);
    let nets = held(&[named], &ats(), CURRENTS, 1.2, 0.0, 0.0).expect("held");
    assert!(nets[0].over);
    assert_eq!(nets[0].runs[0].judged_ma_per_um, Some(1.5));
    assert_eq!(nets[0].runs[0].ma_per_um, 1.0);
}

/// Each net's worst run by its current per um, over the figure beyond the
/// operating point's tolerance alone, the over listed first; the nets in
/// their runs' order.
#[test]
fn nets_held_to_a_current() {
    let runs = [
        run_of("vdd", 0.5, 1.0, 0.0),
        run_of("vss", 0.2, 1.0, 0.0),
        run_of("vdd", 1.5, 2.0, 0.0),
    ];
    let nets = held(&runs, &ats(), CURRENTS, 1.0, 0.0, 0.0).expect("held");
    let items: Vec<&str> = nets.iter().map(|n| n.item.as_str()).collect();
    assert_eq!(items, ["vdd", "vss"]);
    let vdd = &nets[0];
    assert_eq!((vdd.limit, vdd.ratio, vdd.over), (1.0, 1.5, true));
    let listed: Vec<(bool, f64)> = vdd.runs.iter().map(|r| (r.over, r.ma_per_um)).collect();
    assert_eq!(listed, [(true, 1.5), (false, 0.5)]);
    assert_eq!(vdd.runs[0].ma, 3.0);
    let within = held(
        &[run_of("vdd", 1.0 + 1e-12, 1.0, 0.0)],
        &ats(),
        CURRENTS,
        1.0,
        0.0,
        0.0,
    );
    assert!(!within.expect("held")[0].over);
}

/// Runs of ratios tied, 5e-8 apart, are listed in the net's order,
/// whichever is the larger; 5 ppm apart, the larger first; and a NaN, which
/// orders against none, lists the whole net as Python's sort did, the over
/// not apart.
#[test]
fn runs_listed_as_the_python_listed_them() {
    for later in [1.5 + 7.5e-8, 1.5 - 7.5e-8] {
        let runs = [run_of("vdd", 1.5, 1.0, 0.0), run_of("vdd", later, 2.0, 0.0)];
        let nets = held(&runs, &ats(), CURRENTS, 1.0, 0.0, 0.0).expect("held");
        let listed: Vec<f64> = nets[0].runs.iter().map(|r| r.ma_per_um).collect();
        assert_eq!(listed, [1.5, later]);
    }
    let apart = [
        run_of("vdd", 1.5, 1.0, 0.0),
        run_of("vdd", 1.5 * (1.0 + 5e-6), 2.0, 0.0),
    ];
    let nets = held(&apart, &ats(), CURRENTS, 1.0, 0.0, 0.0).expect("held");
    let listed: Vec<f64> = nets[0].runs.iter().map(|r| r.ma_per_um).collect();
    assert_eq!(listed, [1.5 * (1.0 + 5e-6), 1.5]);
    // Python's `sorted(..., key=lambda ma: -ma)` of each, by the
    // interpreter: a NaN stays where it can't compare.
    let nan = f64::NAN;
    for (currents, expected) in [
        (vec![nan, 0.9], vec![nan, 0.9]),
        (vec![0.9, nan], vec![0.9, nan]),
        (vec![0.5, nan, 0.9], vec![0.5, nan, 0.9]),
        (vec![nan, 2.0], vec![nan, 2.0]),
        (vec![0.5, nan, 2.0], vec![0.5, nan, 2.0]),
    ] {
        let runs: Vec<Run> = (currents.iter().enumerate())
            .map(|(x, ma)| run_of("vdd", *ma, (x + 1) as f64, 0.0))
            .collect();
        let nets = held(&runs, &ats(), CURRENTS, 1.0, 0.0, 0.0).expect("held");
        let listed: Vec<String> = nets[0]
            .runs
            .iter()
            .map(|r| r.ma_per_um.to_string())
            .collect();
        let expected: Vec<String> = expected.iter().map(f64::to_string).collect();
        assert_eq!(listed, expected, "{currents:?}");
        assert_eq!(nets[0].ratio.is_nan(), expected[0] == "NaN");
    }
}

/// Each net's worst run of those whose drop is critical, by its narrowest
/// width, over the figure, twice 0.18 um, where narrower; a narrower run
/// whose drop is less is no shortfall; a run of no width, Python's
/// ZeroDivisionError.
#[test]
fn nets_held_to_a_width_where_the_drop_is_critical() {
    let runs = [run_of("a", 0.1, 0.36, 2.0), run_of("a", 0.1, 0.18, 2.0)];
    let nets = held(&runs, &ats(), NARROW, 2.0, 0.18, 1.0).expect("held");
    let a = &nets[0];
    assert_eq!(
        (a.limit, a.ratio, a.over),
        (2.0 * 0.18, 2.0 * 0.18 / 0.18, true)
    );
    let listed: Vec<(bool, bool)> = a.runs.iter().map(|r| (r.over, r.critical)).collect();
    assert_eq!(listed, [(true, true), (false, true)]);
    let quiet = held(
        &[run_of("a", 0.1, 0.18, 0.5)],
        &ats(),
        NARROW,
        2.0,
        0.18,
        1.0,
    )
    .expect("held");
    assert_eq!(quiet.len(), 1, "{quiet:?}");
    assert_eq!(
        (quiet[0].ratio, quiet[0].over, quiet[0].runs[0].critical),
        (0.0, false, false)
    );
    // A run judged critical by its judged drop, though its own is less,
    // 1 um wide, wider than the limit, as base held it (commit 9e40de205).
    let mut judged = run_of("a", 1.0, 1.0, 0.9999998);
    judged.judged_drop_mv = Some(1.0000002);
    let nets = held(&[judged], &ats(), NARROW, 2.0, 0.18, 1.0).expect("held");
    assert_eq!(nets.len(), 1, "{nets:?}");
    assert!(nets[0].runs[0].critical);
    assert_eq!(
        held(
            &[run_of("a", 0.1, 0.0, 2.0)],
            &ats(),
            NARROW,
            2.0,
            0.18,
            1.0
        ),
        Err(Raised::new(
            Class::ZeroDivisionError,
            "float division by zero"
        ))
    );
}

fn at(state: &str, condition: &str) -> At {
    At {
        state: state.to_string(),
        condition: condition.to_string(),
    }
}

/// The readings of a declared DC state, at each condition, in the
/// readings' order, whatever the declaration's; an activity's and an
/// undeclared state's left out.
#[test]
fn the_declared_dc_states_in_the_readings_order() {
    let held = || Measured::Held(Dict::new());
    let mut measured = Dict::new();
    measured.insert(at("b", "hot"), held());
    measured.insert(at("other", "hot"), held());
    measured.insert(at("a", "hot"), held());
    measured.insert(
        at("a", "cold"),
        Measured::Cycled {
            times: Vec::new(),
            currents: Dict::new(),
        },
    );
    measured.insert(at("b", "cold"), held());
    let declared = ["a".to_string(), "b".to_string()];
    let found: Vec<&At> = dc_states(&measured, &declared)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    assert_eq!(found, [&at("b", "hot"), &at("a", "hot"), &at("b", "cold")]);
}

/// A reading per state of many states is found among the declared in time
/// that grows with them, not with their square: scanning the declared
/// states for each reading takes seconds here, a set milliseconds.
#[test]
fn many_dc_states_found_in_linear_time() {
    let n = 60_000;
    let declared: Vec<String> = (0..n).map(|k| format!("state{k}")).collect();
    let mut measured = Dict::new();
    for state in declared.iter().rev() {
        measured.insert(at(state, "c"), Measured::Held(Dict::new()));
    }
    let start = std::time::Instant::now();
    let found = dc_states(&measured, &declared);
    let took = start.elapsed();
    assert_eq!(found.len(), n);
    assert!(took.as_secs_f64() < 2.0, "{took:?}");
}

// What poly_test.py's PolyTest held poly.py's `measure_poly` to, of cells
// drawn, through the extension (proposals/done/layout_in_rust.md, step 16j): the
// crate's own measuring of a target (`measure_target`), on cells that the
// electromigration check's generator draws, each run of poly in the
// report, which lists them all.

/// The package whose generator draws the cells.
const FIXTURES: &str = "ledare/toolbox/signoff/electromigration";

/// The typical corner and the nominal supply at 125 °C, as a condition's
/// description names them (testing.py's `TT`).
const TT: &str = "tt, 125 °C, vdd 3.3 V";

/// A milliampere, in amperes.
const MA: f64 = 1e-3;

/// The drawn cells, circuit and descriptor of the generator's fixture
/// `name`.
struct Drawn {
    tree: Tree,
    package: Package,
    pdk: Pdk,
}

fn drawn(name: &str) -> Drawn {
    Drawn {
        tree: signoff_fixtures::tree(FIXTURES, name),
        package: signoff_fixtures::circuit(FIXTURES, name),
        pdk: signoff_fixtures::descriptor(FIXTURES, name),
    }
}

/// The poly current check's answer, 1 mA per um, and poly at gf180mcuD's
/// sheets, 7.3 ohms a square, 15 at its high resistances and 1 at its low
/// (poly_test.py's `POLY`, as gf180mcuD's sign-off file gives it).
fn config() -> (PolyCurrents, LayerResistance) {
    let figure = PolyFigure {
        figure: Some(Figure::AtMost(Box::new(quantity(1.0, "mA/um")))),
        ..Default::default()
    };
    let limits = PolyFigures {
        figure: MessageField::some(figure),
        ..Default::default()
    };
    (
        PolyCurrents {
            answer: Some(Answer::Limits(Box::new(limits))),
            ..Default::default()
        },
        LayerResistance {
            layer: "poly".to_string(),
            typical: MessageField::some(quantity(7.3, "ohm")),
            high: MessageField::some(quantity(15.0, "ohm")),
            low: MessageField::some(quantity(1.0, "ohm")),
            ..Default::default()
        },
    )
}

/// The report of `drawn`'s poly currents at `currents`, each a DC state's
/// or an activity's at a condition, of the inverter's readings, which
/// declare its DC state `midway` at the conditions of its use.
fn report_of(drawn: &Drawn, currents: Vec<(At, Measured)>) -> PolyCurrentsReport {
    let readings = signoff_fixtures::readings(FIXTURES, "inverter_gf180mcuD");
    let target = Target {
        tree: &drawn.tree,
        package: &drawn.package,
        pdk: &drawn.pdk,
        readings: &readings,
        target: "//t:inverter",
    };
    let (answer, poly_resistance) = config();
    let filled = Filled {
        answer: &answer,
        poly_resistance: &poly_resistance,
        hazards: Vec::new(),
    };
    let mut measured = Dict::new();
    for (at, found) in currents {
        measured.insert(at, found);
    }
    let late = Late {
        pool: move || Ok(measured),
        record: |_: usize| -> Result<EstimatedFigure, Failure> { unreachable!("no estimate") },
    };
    let report = measure_target(&target, CURRENTS, &filled, late).expect("the report");
    assert_eq!(report.error, "");
    assert!(
        report.states.iter().any(|s| s == "midway"),
        "{:?}",
        report.states
    );
    report
}

/// Each run of `report`.
fn report_runs(report: &PolyCurrentsReport) -> Vec<&PolyRun> {
    report.nets.iter().flat_map(|n| n.runs.iter()).collect()
}

/// Devices' terminals' currents at a DC state.
fn held_currents(devices: &[(&str, &[(&str, f64)])]) -> Measured {
    Measured::Held(
        (devices.iter())
            .map(|(d, t)| {
                let terminals = t.iter().map(|(t, v)| (t.to_string(), *v)).collect();
                (d.to_string(), terminals)
            })
            .collect(),
    )
}

/// 1 mA through the resistor, from a to b, at the DC state `midway`.
fn through_resistor() -> (At, Measured) {
    let currents = [("a", MA), ("b", -MA), ("body", 0.0)];
    (at("midway", TT), held_currents(&[("R1", &currents)]))
}

/// Each strip's half of the resistor's 1 mA runs from where its body meets
/// each head of poly to the head's contacts, across the head's 1 um: 0.5 mA
/// per um, at the edge; and some of it sideways, to the contacts from the
/// head's sides beyond them, across the head's 0.61 um length, a run of its
/// own. Along a head, 0.5 mA over the 0.32 um to its contacts, at 15 ohms a
/// square, the high: 2.4 mV in 1D by hand, with 2D crowding into the two
/// 0.22 um contacts and exact body-edge face placement putting the mesh's
/// drop slightly higher (~3.1 mV at size 1.0, ~2.85 mV at size 0.5);
/// sideways, across the head's width, far less (poly_test.py's
/// `test_a_resistors_current_runs_through_its_heads`).
#[test]
fn a_resistor_s_current_runs_through_its_heads() {
    let report = report_of(&drawn("resistor_gf180mcuD"), vec![through_resistor()]);
    let found = report_runs(&report);
    let along: Vec<&&PolyRun> = found.iter().filter(|r| r.width_um == 1.0).collect();
    let sideways: Vec<&&PolyRun> = found.iter().filter(|r| r.width_um != 1.0).collect();
    for those in [&along, &sideways] {
        let mut nets: Vec<&str> = (those.iter()).map(|r| net_of(&report, r)).collect();
        nets.sort_unstable();
        assert_eq!(nets, ["a", "a", "b", "b"]);
    }
    for run in &along {
        assert!((run.ma_per_um - 0.5).abs() < 5e-7, "{}", run.ma_per_um);
        assert!(
            (run.narrowest_um - 1.0).abs() < 5e-8,
            "{}",
            run.narrowest_um
        );
        assert_eq!((run.state.as_str(), run.condition.as_str()), ("midway", TT));
        assert_eq!(run.drop_resistances, "high");
        assert!((2.4..=3.3).contains(&run.drop_mv), "{}", run.drop_mv);
    }
    let least = along
        .iter()
        .map(|r| r.drop_mv)
        .fold(f64::INFINITY, f64::min);
    for run in &sideways {
        assert!((run.width_um - 0.61).abs() < 5e-8, "{}", run.width_um);
        assert!(run.ma < 0.25, "{}", run.ma);
        assert!(run.drop_mv < 0.5 * least, "{}", run.drop_mv);
    }
}

/// The net of `run`, among `report`'s.
fn net_of<'a>(report: &'a PolyCurrentsReport, run: &PolyRun) -> &'a str {
    (report.nets.iter())
        .find(|n| n.runs.iter().any(|r| std::ptr::eq(r, run)))
        .map(|n| n.item.as_str())
        .expect("the run's net")
}

/// At a DC state, the inverter's gate draws nothing, so its poly carries
/// nothing; its drains' and sources' currents enter diffusion, which no
/// poly carries (`test_a_gate_carries_nothing_at_a_dc_state`).
#[test]
fn a_gate_carries_nothing_at_a_dc_state() {
    let mp = [("s", MA), ("d", -MA), ("g", 0.0), ("b", 0.0)];
    let mn = [("d", MA), ("s", -MA), ("g", 0.0), ("b", 0.0)];
    let currents = held_currents(&[("MP", &mp), ("MN", &mn)]);
    let report = report_of(
        &drawn("inverter_gf180mcuD"),
        vec![(at("midway", TT), currents)],
    );
    assert!(report.nets.is_empty(), "{:?}", report.nets);
}

/// A DC current into the inverter's NMOS's gate, 1 uA, enters the poly over
/// its channel and runs along its finger, 0.28 um wide, its least length,
/// to the gate's contact, all of it at the finger's end: a run that carries
/// it whole (`test_a_gates_dc_current_runs_through_its_finger`).
#[test]
fn a_gate_s_dc_current_runs_through_its_finger() {
    let mp = [("s", MA), ("d", -MA), ("g", 0.0), ("b", 0.0)];
    let mn = [("d", MA), ("s", -MA), ("g", 1e-6), ("b", 0.0)];
    let currents = held_currents(&[("MP", &mp), ("MN", &mn)]);
    let report = report_of(
        &drawn("inverter_gf180mcuD"),
        vec![(at("midway", TT), currents)],
    );
    let nets: Vec<&str> = report.nets.iter().map(|n| n.item.as_str()).collect();
    assert_eq!(nets, ["a"]);
    // NumPy's `isclose`, within 1e-5 of 0.28 and 1e-8.
    let finger: Vec<&PolyRun> = (report_runs(&report).into_iter())
        .filter(|r| (r.narrowest_um - 0.28).abs() <= 1e-8 + 1e-5 * 0.28)
        .collect();
    assert!(!finger.is_empty());
    let most = most_of(finger.iter().map(|r| r.ma));
    assert!((most - 1e-3).abs() <= 1e-9, "{most}");
}

/// The most of `values`, NaN where any is, as Python's `max` of a leading
/// NaN and NumPy's of any keep it.
fn most_of(values: impl IntoIterator<Item = f64>) -> f64 {
    (values.into_iter()).fold(f64::NEG_INFINITY, |m, v| {
        if v.is_nan() || m.is_nan() {
            f64::NAN
        } else {
            m.max(v)
        }
    })
}

/// A NaN among the candidates is the most, where `f64::max` would pass
/// over it (commit e273eab81).
#[test]
fn the_most_of_currents_keeps_a_nan() {
    assert!(most_of([f64::NAN, 1e-3]).is_nan());
    assert!(most_of([1e-3, f64::NAN]).is_nan());
    assert_eq!(most_of([1e-3, 2e-3]), 2e-3);
}

/// Each run of `report`, keyed by its net, where it is and how wide, which
/// tell its runs apart, whatever their order.
fn keyed(report: &PolyCurrentsReport) -> Vec<((String, u64, u64, u64), PolyRun)> {
    let mut found: Vec<((String, u64, u64, u64), PolyRun)> = (report.nets.iter())
        .flat_map(|n| {
            (n.runs.iter()).map(move |r| {
                let key = (
                    n.item.clone(),
                    r.x_um.to_bits(),
                    r.y_um.to_bits(),
                    r.width_um.to_bits(),
                );
                (key, r.clone())
            })
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// What an activity puts through poly isn't measured, however much: the
/// resistor's runs are the DC state's alone, as without it, every run
/// the same, and of the activity alone, none. The activity's readings are
/// given under the declared DC state's name, at a condition of their own,
/// so that only their kind leaves them out, as base's test gave a waveform
/// (`test_an_activity_is_left_out`; commit e273eab81).
#[test]
fn an_activity_is_left_out() {
    let resistor = drawn("resistor_gf180mcuD");
    let cycling = || {
        let swing = |amperes: f64| vec![amperes; 3];
        let currents = [
            ("a".to_string(), swing(10.0 * MA)),
            ("b".to_string(), swing(-10.0 * MA)),
        ];
        let mut devices = Dict::new();
        devices.insert("R1".to_string(), currents.into_iter().collect());
        (
            at("midway", "ff, 125 °C, vdd 3.63 V"),
            Measured::Cycled {
                times: vec![0.0, 1e-9, 2e-9],
                currents: devices,
            },
        )
    };
    let alone = report_of(&resistor, vec![through_resistor()]);
    let both = report_of(&resistor, vec![through_resistor(), cycling()]);
    assert!(!alone.nets.is_empty());
    assert_eq!(both.nets, alone.nets);
    let (alone, both) = (keyed(&alone), keyed(&both));
    let keys: std::collections::HashSet<_> = alone.iter().map(|(k, _)| k).collect();
    assert_eq!(
        keys.len(),
        alone.len(),
        "runs that their keys don't tell apart"
    );
    assert_eq!(both, alone);
    let only = report_of(&resistor, vec![cycling()]);
    assert!(only.nets.is_empty(), "{:?}", only.nets);
}

/// Placing the drawn resistor inside a parent cell via a mirrored and rotated
/// level-1 instance populates `instance`, `instance_net`, `field`, `child`,
/// and child-frame `local_shapes` matching the standalone resistor's runs for
/// both `poly_currents` and `narrow_poly`.
#[test]
fn placed_child_poly_run_gets_field_child_and_local_shapes() {
    use buffa::Message;
    use cell_rust_proto::ledare::{Cell as CellMsg, Geometry, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, module};

    let child_drawn = drawn("resistor_gf180mcuD");
    let standalone = report_of(&child_drawn, vec![through_resistor()]);
    let standalone_shapes: std::collections::BTreeSet<Vec<(i64, i64, i64, i64)>> =
        report_runs(&standalone)
            .into_iter()
            .map(|r| {
                r.local_shapes
                    .iter()
                    .map(|s| (s.x0, s.y0, s.x1, s.y1))
                    .collect()
            })
            .collect();
    assert!(!standalone_shapes.is_empty());

    let mut lib = signoff_fixtures::library(FIXTURES, "resistor_gf180mcuD");
    let child_top = lib.top.clone();
    let transform = geometry::Transform {
        x: 12_000,
        y: -8_000,
        rotation: 90,
        mirror: true,
    };
    // Expose the child's pins as top-level pins on the renamed parent nets.
    let child_pins: Vec<cell_rust_proto::ledare::Pin> = lib
        .cells
        .iter()
        .find(|c| c.name == child_top)
        .and_then(|c| match c.body.as_ref() {
            Some(cell::Body::Geometry(g)) => Some(g.pins.as_slice()),
            _ => None,
        })
        .unwrap_or(&[])
        .iter()
        .map(|p| {
            let r = p.rect.as_option().expect("pin rect");
            let mapped = transform
                .checked_rect(&geometry::Rect::new(r.x0, r.y0, r.x1, r.y1))
                .expect("pin rect transform");
            let net = match p.net.as_str() {
                "a" => "top_a",
                "b" => "top_b",
                "body" => "top_body",
                other => other,
            };
            cell_rust_proto::ledare::Pin {
                net: net.to_string(),
                layer: p.layer.clone(),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: mapped.x0,
                    y0: mapped.y0,
                    x1: mapped.x1,
                    y1: mapped.y1,
                    ..Default::default()
                }),
                ..Default::default()
            }
        })
        .collect();
    lib.top = "parent".to_string();
    lib.cells.push(CellMsg {
        name: "parent".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            pins: child_pins,
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: child_top.clone(),
                x: transform.x,
                y: transform.y,
                rotation: transform.rotation,
                mirror: transform.mirror,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let parent_tree = Tree::read(lib.encode_to_vec()).expect("parent tree");

    let mut parent_pkg = child_drawn.package.clone();
    parent_pkg.top = "parent".to_string();
    parent_pkg.modules.push(Module {
        name: "parent".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["top_a".into(), "top_b".into(), "top_body".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: child_top,
                connections: vec![
                    Connection {
                        port: "a".into(),
                        net: "top_a".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "b".into(),
                        net: "top_b".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "body".into(),
                        net: "top_body".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });

    let mut readings = signoff_fixtures::readings(FIXTURES, "inverter_gf180mcuD");
    readings
        .children
        .insert("X1".to_string(), "//t:resistor".to_string());
    readings
        .child_fields
        .insert("X1".to_string(), "load".to_string());

    let flat_r1 = signoff_devices::flat_devices(&parent_pkg).expect("flat devices")[0]
        .flat
        .clone();
    let currents = [("a", MA), ("b", -MA), ("body", 0.0)];
    let parent_current = || {
        let mut measured = Dict::new();
        measured.insert(
            at("midway", TT),
            held_currents(&[(flat_r1.as_str(), &currents)]),
        );
        measured
    };

    let (_, poly_resistance) = config();
    let target = Target {
        tree: &parent_tree,
        package: &parent_pkg,
        pdk: &child_drawn.pdk,
        readings: &readings,
        target: "//t:parent",
    };

    // Check both poly_currents and narrow_poly.
    let narrow_answer = PolyCurrents {
        answer: Some(Answer::Limits(Box::new(PolyFigures {
            figure: MessageField::some(PolyFigure {
                figure: Some(Figure::LeastWidthMultiple(2.0)),
                ..Default::default()
            }),
            drop: MessageField::some(PolyFigure {
                figure: Some(Figure::Drop(Box::new(quantity(1.0, "mV")))),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let (currents_answer, _) = config();

    for (hazard, answer) in [(CURRENTS, &currents_answer), (NARROW, &narrow_answer)] {
        let filled = Filled {
            answer,
            poly_resistance: &poly_resistance,
            hazards: Vec::new(),
        };
        let measured = parent_current();
        let late = Late {
            pool: move || Ok(measured),
            record: |_: usize| -> Result<EstimatedFigure, Failure> { unreachable!("no estimate") },
        };
        let report = measure_target(&target, hazard, &filled, late).expect("parent report");
        assert_eq!(report.error, "", "{hazard}");
        let runs = report_runs(&report);
        assert!(!runs.is_empty(), "{hazard}");
        for r in &runs {
            assert_eq!(r.instance, "X1", "{hazard}");
            assert_eq!(r.field, "load", "{hazard}");
            assert_eq!(r.child, "//t:resistor", "{hazard}");
            assert!(
                r.instance_net == "a" || r.instance_net == "b",
                "{hazard}: {}",
                r.instance_net
            );
        }
        let parent_shapes: std::collections::BTreeSet<Vec<(i64, i64, i64, i64)>> = runs
            .into_iter()
            .map(|r| {
                r.local_shapes
                    .iter()
                    .map(|s| (s.x0, s.y0, s.x1, s.y1))
                    .collect()
            })
            .collect();
        assert_eq!(parent_shapes, standalone_shapes, "{hazard}");
    }
}
