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

/// A drop just below the figure isn't critical, and one at it is.
#[test]
fn the_drop_s_boundary() {
    assert!(!critical(1.0 - 1e-6, 1.0));
    assert!(critical(1.0, 1.0));
    assert!(critical(1.0 - 1e-10, 1.0));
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
    assert_eq!(
        (quiet[0].ratio, quiet[0].over, quiet[0].runs[0].critical),
        (0.0, false, false)
    );
    // A run judged critical by its judged drop, though its own is less.
    let mut judged = run_of("a", 0.1, 0.18, 0.9999998);
    judged.judged_drop_mv = Some(1.0000002);
    let nets = held(&[judged], &ats(), NARROW, 2.0, 0.18, 1.0).expect("held");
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
