// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor current check's measuring on plain data: a resistor's
//! width, each PDK's figures and the guideline's, of their sign-off files
//! as the build compiles them, a current held to its figure, each
//! resistor's worst at the DC states and its peak over the activities, of
//! the readings as the programs read them, and a block under test without
//! its top module, which the program fails with; and what the Python
//! reached only with care: a width that two roundings would change,
//! Python's `max` of a NaN, a resistor of no width, a period's NaN, equal
//! peaks the first's, and the refusals' words. What the programs write of
//! the check's fixtures, the loaded inverter's among them, is
//! resistor_currents_fixtures_test.rs's.

use super::*;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{Device, Module, Netlist};
use pdk_rust_proto::ledare::{Unchecked, voltage_figures};
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Declared, Held, HeldDevice, Reading, State,
};
use signoff_readings::Dict;

fn resistor(width_nm: i64, multiplier: i32) -> PdkResistor {
    PdkResistor {
        width_nm,
        multiplier,
        device_class: "poly".to_string(),
        ..Default::default()
    }
}

fn placed(flat: &str, width_nm: i64) -> Placed {
    Placed {
        units: vec![flat.to_string()],
        flat: flat.to_string(),
        instances: Vec::new(),
        device: circuit_rust_proto::ledare::Device {
            name: flat.to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(resistor(width_nm, 1)))),
            ..Default::default()
        },
        nets: Dict::new(),
        local_nets: Dict::new(),
    }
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

/// `pdk`'s answer to `hazard`, `resistor_currents` or
/// `preferred_resistor_currents`, read from its compiled `ResistorCurrents`
/// tool configuration where the PDK declares the tool, or, where its list
/// says that nothing checks the guideline (`gf180mcuD`), unchecked with the
/// list's reason.
fn answer(pdk: &str, hazard: &str) -> ResistorCurrents {
    let prefix = pdk.to_uppercase();
    let var = format!("{prefix}_{}_CONFIG", hazard.to_uppercase());
    if std::env::var_os(&var).is_some() {
        return read(&var);
    }
    let list: list_rust_proto::ledare::PdkList = read(&format!("{prefix}_LIST"));
    let reason = list
        .checks
        .iter()
        .find(|entry| entry.key == hazard)
        .and_then(|entry| match &entry.kind {
            Some(list_rust_proto::ledare::check_entry::Kind::Unimplemented(found)) => {
                Some(found.reason.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{pdk} lists {hazard} unimplemented"));
    ResistorCurrents {
        answer: Some(
            signoff_rust_proto::ledare::resistor_currents::Answer::Unchecked(Box::new(
                pdk_rust_proto::ledare::Unchecked {
                    reason,
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    }
}

/// The figures of `answer`, an answer by them.
fn limits(answer: &ResistorCurrents) -> &ResistorCurrentFigures {
    match &answer.answer {
        Some(Answer::Limits(limits)) => limits,
        other => panic!("an answer by figures, not {other:?}"),
    }
}

/// The most current per um of `figure`, a figure that gives one, in mA/um.
fn ma_per_um(figure: &ResistorCurrentFigure) -> f64 {
    match &figure.figure {
        Some(Figure::AtMost(at_most)) => quantity::value_in(at_most, "mA/um").unwrap(),
        other => panic!("a figure of a current, not {other:?}"),
    }
}

/// Python's `assertAlmostEqual`: `found` is `expected`, or their
/// difference rounds to 0 at 7 decimal places, as Python's `round` rounds
/// it, correctly from the double's exact value, ties to even.
#[track_caller]
fn almost_equal(found: f64, expected: f64) {
    let difference: f64 = format!("{:.7}", (found - expected).abs())
        .parse()
        .expect("a number");
    assert!(
        found == expected || difference == 0.0,
        "{found} != {expected} within 7 places"
    );
}

/// `almost_equal` passes a difference of 5e-8, which rounds to 0 at 7
/// places as Python rounds it, where scaling it first made an exact half.
#[test]
fn almost_equal_rounds_as_python_does() {
    almost_equal(5e-8, 0.0);
}

/// The device `name`, a poly_high resistor between a and b, its body on
/// vss, `multiplier` strips each `width_nm` wide.
fn pdk_resistor(name: &str, width_nm: i64, multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "a".to_string(),
            b: "b".to_string(),
            body: "vss".to_string(),
            device_class: "poly_high".to_string(),
            width_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// R1 of the block's own module, two strips of 350 nm, and R1 of X1, a
/// placed block's, one strip.
fn devices() -> Vec<Placed> {
    vec![
        Placed {
            units: vec!["R1".to_string()],
            flat: "R1".to_string(),
            instances: Vec::new(),
            device: pdk_resistor("R1", 350, 2),
            nets: Dict::new(),
            local_nets: Dict::new(),
        },
        Placed {
            units: vec!["XX1.R1".to_string()],
            flat: "XX1.R1".to_string(),
            instances: vec!["X1".to_string()],
            device: pdk_resistor("R1", 350, 1),
            nets: Dict::new(),
            local_nets: Dict::new(),
        },
    ]
}

/// The device `name`'s currents into its ends, at a DC state.
fn ends(name: &str, a: f64, b: f64) -> HeldDevice {
    HeldDevice {
        name: name.to_string(),
        terminals: vec!["a".to_string(), "b".to_string()],
        values: vec![a, b],
        ..Default::default()
    }
}

/// The DC state `state`'s currents at `condition`, of `devices`, as
/// readings.py's `currents_part` records them.
fn state(state: &str, condition: &str, devices: Vec<HeldDevice>) -> Reading {
    Reading {
        state: state.to_string(),
        condition: condition.to_string(),
        measured: Some(Measured::Held(Box::new(Held {
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The device `name`'s currents into its ends over a period.
fn waveforms(name: &str, a: &[f64], b: &[f64]) -> CycledDevice {
    let terminal = |terminal: &str, values: &[f64]| CycledTerminal {
        name: terminal.to_string(),
        values: values.to_vec(),
        ..Default::default()
    };
    CycledDevice {
        name: name.to_string(),
        terminals: vec![terminal("a", a), terminal("b", b)],
        ..Default::default()
    }
}

/// The activity `state`'s period at `condition`, at `times`, of
/// `devices`, as readings.py's `currents_part` records it.
fn period(state: &str, condition: &str, times: &[f64], devices: Vec<CycledDevice>) -> Reading {
    Reading {
        state: state.to_string(),
        condition: condition.to_string(),
        measured: Some(Measured::Cycled(Box::new(Cycled {
            times: times.to_vec(),
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The DC states' currents of `read`, as `measure_target` gives them to
/// `state_findings`.
fn held_states(read: &Dict<At, Currents>) -> Vec<(&At, &Voltages)> {
    read.iter()
        .filter_map(|(at, found)| match found {
            Currents::Held(values) => Some((at, values)),
            Currents::Cycled(_) => None,
        })
        .collect()
}

fn items(found: &[ResistorCurrentFinding]) -> Vec<&str> {
    found.iter().map(|f| f.item.as_str()).collect()
}

#[test]
fn a_width_rounded_once() {
    // 2**53 + 3 nm, which a double rounds before the division.
    let found = width_um(&resistor((1 << 53) + 3, 1));
    assert_eq!(found.to_bits(), 0x42a0624dd2f1a9fd);
    assert_ne!(found, ((1u64 << 53) + 3) as f64 / 1000.0);
    // A multiplier below 1 counts as 1, and the product is exact.
    assert_eq!(width_um(&resistor(1000, 0)), 1.0);
    assert_eq!(
        width_um(&resistor(i64::MAX, i32::MAX)),
        python_int::true_division(i128::from(i64::MAX) * i128::from(i32::MAX), 1000)
    );
}

/// A resistor's width is each strip's times their number, its multiplier,
/// as they carry its current side by side: two of 350 nm are 0.7 um; a
/// multiplier of 0 counts as one strip.
#[test]
fn a_resistors_width_is_its_strips() {
    let width = |device: &Device| match &device.kind {
        Some(device::Kind::PdkResistor(r)) => width_um(r),
        _ => unreachable!(),
    };
    almost_equal(width(&pdk_resistor("R1", 350, 2)), 0.7);
    almost_equal(width(&pdk_resistor("R1", 1000, 0)), 1.0);
}

#[test]
fn the_larger_end_as_max_compares_them() {
    assert_eq!(larger(1.0, 2.0), 2.0);
    assert_eq!(larger(2.0, 2.0), 2.0);
    // A NaN first is kept; a NaN second isn't larger.
    assert!(larger(f64::NAN, 1.0).is_nan());
    assert_eq!(larger(1.0, f64::NAN), 1.0);
}

#[test]
fn a_figure_that_the_answer_gives_none_of() {
    let limits = ResistorCurrentFigures {
        resistors: vec![ResistorCurrentFigure {
            device_class: "poly".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        figure(&limits, "poly", RESISTOR_CURRENTS).unwrap_err(),
        "the PDK gives no figure of resistor class poly, nor why (signoff.resistor_currents)"
    );
    assert_eq!(
        figure(&limits, "rhigh", PREFERRED_RESISTOR_CURRENTS).unwrap_err(),
        "the PDK gives no figure of resistor class rhigh, nor why \
         (signoff.preferred_resistor_currents)"
    );
}

/// Each resistor class's figure in each PDK's sign-off file, as its source
/// gives it, and the kind: HRES.11's 1 mA per um, a limit for its life, on
/// gf180mcuD; res_high_po's 500 uA, where its models are valid, on sky130A;
/// and a class of neither refused, naming the hazard, which the report
/// records as its error.
#[test]
fn each_pdks_figures() {
    for (pdk, ma, kind) in [
        ("gf180mcuD", 1.0, voltage_figures::Kind::RELIABILITY),
        ("sky130A", 0.5, voltage_figures::Kind::MODEL_VALIDITY),
    ] {
        let given = answer(pdk, RESISTOR_CURRENTS);
        let limits = limits(&given);
        assert_eq!(limits.kind, EnumValue::from(kind), "{pdk}");
        let found = figure(limits, "poly_high", RESISTOR_CURRENTS).unwrap();
        assert_eq!(ma_per_um(found), ma, "{pdk}");
        assert_eq!(
            figure(limits, "poly_low", RESISTOR_CURRENTS).unwrap_err(),
            "the PDK gives no figure of resistor class poly_low, nor why \
             (signoff.resistor_currents)",
            "{pdk}"
        );
    }
}

/// The current that the PDK prefers, a guideline: res_high_po's "preferred
/// use" of 100 uA per um on sky130A, of a kind of its own, a preference
/// stated without a reason (not where the models end, as they hold to the
/// 500 uA beside it), below the figure beside it; none on gf180mcuD, whose
/// manual states none.
#[test]
fn each_pdks_preferred_figures() {
    let preferred = answer("sky130A", PREFERRED_RESISTOR_CURRENTS);
    assert!(preferred.guideline);
    let figures = limits(&preferred);
    assert_eq!(
        figures.kind,
        EnumValue::from(voltage_figures::Kind::PREFERRED_USE)
    );
    let found = figure(figures, "poly_high", PREFERRED_RESISTOR_CURRENTS).unwrap();
    assert_eq!(
        figure(figures, "poly_low", PREFERRED_RESISTOR_CURRENTS).unwrap_err(),
        "the PDK gives no figure of resistor class poly_low, nor why \
         (signoff.preferred_resistor_currents)"
    );
    assert_eq!(ma_per_um(found), 0.1);
    let held = answer("sky130A", RESISTOR_CURRENTS);
    assert!(
        ma_per_um(found)
            < ma_per_um(figure(limits(&held), "poly_high", RESISTOR_CURRENTS).unwrap())
    );
    let none = answer("gf180mcuD", PREFERRED_RESISTOR_CURRENTS);
    let Some(Answer::Unchecked(unchecked)) = &none.answer else {
        panic!("gf180mcuD's preferred current answered unchecked, not {none:?}");
    };
    assert!(unchecked.reason.contains("HRES.11"), "{}", unchecked.reason);
}

#[test]
fn a_resistor_of_no_width() {
    let at = At {
        state: "held".to_string(),
        condition: "tt".to_string(),
    };
    let none = placed("R1", 0);
    let Some(device::Kind::PdkResistor(r)) = &none.device.kind else {
        unreachable!()
    };
    assert_eq!(
        finding(&none, r, 1e-3, &at).unwrap_err(),
        Raised::new(Class::ZeroDivisionError, "float division by zero")
    );
}

/// The worst of each resistor at the DC states, the earliest where several
/// are as bad, by its item's name, against its class's figure on sky130A:
/// 0.35 mA in 0.7 um is 0.5 mA per um, at its figure; 0.21 mA in 0.35 um
/// over it.
#[test]
fn each_resistors_worst_at_the_states() {
    let part = PoolReadings {
        currents: vec![
            state(
                "low",
                "tt",
                vec![ends("R1", 3.5e-4, -3.5e-4), ends("XX1.R1", 1e-4, -1e-4)],
            ),
            state(
                "high",
                "tt",
                vec![ends("R1", -3.5e-4, 3.5e-4), ends("XX1.R1", 2.1e-4, -2.1e-4)],
            ),
        ],
        ..Default::default()
    };
    let read = signoff_readings::currents(PoolPart::of(&part)).unwrap();
    let given = answer("sky130A", RESISTOR_CURRENTS);
    let found = state_findings::<Infallible>(
        limits(&given),
        &devices(),
        &held_states(&read),
        RESISTOR_CURRENTS,
    )
    .unwrap();
    assert_eq!(items(&found), ["R1", "X1/R1"]);
    let named: Vec<String> = devices()
        .iter()
        .map(|p| signoff_items::device(&p.instances, &p.device.name))
        .collect();
    assert_eq!(items(&found), named);
    let [first, second] = &found[..] else {
        panic!("two findings, not {found:?}");
    };
    assert_eq!((first.state.as_str(), first.over), ("low", false));
    almost_equal(first.ma_per_um, 0.5);
    almost_equal(first.width_um, 0.7);
    assert_eq!(
        (
            second.state.as_str(),
            second.condition.as_str(),
            second.over
        ),
        ("high", "tt", true)
    );
    almost_equal(second.ratio, 1.2);
}

/// A DC state that gives no currents of a resistor is refused, naming it,
/// which the report records as its error.
#[test]
fn a_state_without_a_resistors_currents_is_an_error() {
    let part = PoolReadings {
        currents: vec![state("low", "tt", vec![ends("R1", 0.0, 0.0)])],
        ..Default::default()
    };
    let read = signoff_readings::currents(PoolPart::of(&part)).unwrap();
    let given = answer("sky130A", RESISTOR_CURRENTS);
    let refused = state_findings::<Infallible>(
        limits(&given),
        &devices(),
        &held_states(&read),
        RESISTOR_CURRENTS,
    );
    match refused {
        Err(Fault::Reported(words)) => {
            assert_eq!(words, "low at tt gives no currents of X1/R1's terminals");
        }
        other => panic!("a refusal, not {other:?}"),
    }
}

/// Each resistor's peak over the activities' periods, of their devices'
/// currents fetched where the check reads them, as the programs fetch
/// them: 0.7 mA in 0.7 um, 1 mA per um, unchecked, as no
/// figure holds it, and so not over one.
#[test]
fn each_resistors_peak_over_the_activities_unchecked() {
    let part = PoolReadings {
        currents: vec![period(
            "cycling",
            "tt",
            &[0.0, 1e-9, 2e-9],
            vec![
                waveforms("R1", &[0.0, 7e-4, -1e-4], &[0.0; 3]),
                waveforms("XX1.R1", &[0.0; 3], &[0.0, -1e-4, 0.0]),
            ],
        )],
        ..Default::default()
    };
    let read = signoff_readings::currents(PoolPart::of(&part)).unwrap();
    let periods: Vec<(&At, &VoltageWaveforms)> = read
        .iter()
        .filter_map(|(at, found)| match found {
            Currents::Cycled(period) => Some((at, period)),
            Currents::Held(_) => None,
        })
        .collect();
    let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
        Ok(signoff_readings::current_device(
            &part,
            &signoff_readings::Plots::none(),
            reading,
            device,
        )?)
    };
    let found = transient_findings(&devices(), &periods, &fetch).unwrap();
    assert_eq!(items(&found), ["R1", "X1/R1"]);
    almost_equal(found[0].ma_per_um, 1.0);
    assert_eq!(found[0].unchecked, TRANSIENTS_UNCHECKED);
    assert!(!found[0].over);
}

#[test]
fn a_periods_nan_is_its_peak() {
    let at = At {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
    };
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), vec![1e-4, f64::NAN, -2e-4]);
    terminals.insert("b".to_string(), vec![1e-4, 1e-4, 1e-4]);
    let mut volts = Dict::new();
    volts.insert("R1".to_string(), Source::Owned(terminals));
    let period = VoltageWaveforms {
        times: vec![0.0, 1e-9, 2e-9],
        volts,
    };
    let none = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let found = transient_findings(&[placed("R1", 1000)], &[(&at, &period)], &none).unwrap();
    assert!(found[0].ma.is_nan());
    assert_eq!(found[0].unchecked, TRANSIENTS_UNCHECKED);
    // An end without currents, as NumPy's max of none refused.
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), Vec::new());
    terminals.insert("b".to_string(), vec![1e-4]);
    let mut volts = Dict::new();
    volts.insert("R1".to_string(), Source::Owned(terminals));
    let empty = VoltageWaveforms {
        times: Vec::new(),
        volts,
    };
    let refused = transient_findings(&[placed("R1", 1000)], &[(&at, &empty)], &none).unwrap_err();
    assert!(matches!(
        refused,
        Fault::Raised(r) if r.words == "zero-size array to reduction operation maximum which has no identity"
    ));
}

/// A current meets its figure within its tolerance, the operating point's
/// reltol of itself, as signoff/holding_tests.rs holds a current per um,
/// and is over it beyond; a figure that the source leaves out holds
/// nothing, and gives its reason.
#[test]
fn a_current_meets_its_figure_within_the_tolerance() {
    let holding = ResistorCurrentFigure {
        device_class: "poly_high".to_string(),
        figure: Some(Figure::AtMost(Box::new(
            quantity_rust_proto::ledare::Quantity {
                value: Some(0.5),
                unit: Some("mA/um".to_string()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    for (ma_per_um, over) in [(0.5 * (1.0 + 5e-7), false), (0.501, true)] {
        let mut found = ResistorCurrentFinding {
            ma_per_um,
            ..Default::default()
        };
        held(&mut found, &holding).unwrap();
        assert_eq!(found.over, over, "{ma_per_um}");
        almost_equal(found.ratio, ma_per_um / 0.5);
    }
    let unchecked = ResistorCurrentFigure {
        device_class: "poly_high".to_string(),
        figure: Some(Figure::Unchecked(Box::new(Unchecked {
            reason: "none".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut found = ResistorCurrentFinding {
        ma_per_um: 9.0,
        ..Default::default()
    };
    held(&mut found, &unchecked).unwrap();
    assert_eq!(
        (found.unchecked.as_str(), found.over, found.ratio),
        ("none", false, 0.0)
    );
}

#[test]
fn held_at_its_limit_holds() {
    let mut found = ResistorCurrentFinding {
        ma_per_um: 1.0,
        ..Default::default()
    };
    let figure = ResistorCurrentFigure {
        device_class: "poly".to_string(),
        figure: Some(Figure::AtMost(Box::new(
            quantity_rust_proto::ledare::Quantity {
                value: Some(1.0),
                unit: Some("mA/um".to_string()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    held(&mut found, &figure).unwrap();
    assert!(!found.over);
    assert_eq!((found.limit_ma_per_um, found.ratio), (1.0, 1.0));
}

#[test]
fn of_equal_peaks_the_first_periods() {
    // Python's `>` of the worst so far: a later period's peak as high is
    // not the worst.
    let period = |condition: &str| {
        let mut terminals = Dict::new();
        terminals.insert("a".to_string(), vec![1e-4, -3e-4]);
        terminals.insert("b".to_string(), vec![1e-4, 3e-4]);
        let mut volts = Dict::new();
        volts.insert("R1".to_string(), Source::Owned(terminals));
        (
            At {
                state: "cycling".to_string(),
                condition: condition.to_string(),
            },
            VoltageWaveforms {
                times: vec![0.0, 1e-9],
                volts,
            },
        )
    };
    let (first, early) = period("ff");
    let (second, late) = period("ss");
    let none = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let found = transient_findings(
        &[placed("R1", 1000)],
        &[(&first, &early), (&second, &late)],
        &none,
    )
    .unwrap();
    assert_eq!(found[0].condition, "ff");
}

/// A block of one module, `block`, which holds R1, a resistor of 1 um, as
/// the loaded inverter holds its load, its top `top`.
fn block(top: &str) -> Package {
    Package {
        top: top.to_string(),
        modules: vec![Module {
            name: "block".to_string(),
            body: Some(Body::Netlist(Box::new(Netlist {
                devices: vec![pdk_resistor("R1", 1000, 1)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A block under test whose top names no module of it, in a file's
/// readings, as the program reads them: the check fails with the bare
/// StopIteration of `Block.module`'s `next`, of no words, as
/// operating_point.py's `flat_devices` raised it, not its report's error.
/// The program writes it bare (pool_program_tests.rs, `failed`), and
/// programs.py raises it again bare (programs_test.py), as the Python
/// raised it.
#[test]
fn a_block_under_test_without_its_top_module() {
    let readings = PoolReadings {
        spec: true,
        declared: MessageField::some(Declared {
            states: vec![State {
                name: "midway".to_string(),
                ..Default::default()
            }],
            no_activity: Some("the inverter held midway, biased at DC".to_string()),
            ..Default::default()
        }),
        dut: MessageField::some(block("absent")),
        ..Default::default()
    };
    let fetch = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let late = Late {
        pool: move || -> Result<_, Fault> { Ok((PoolPart::default(), fetch)) },
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Borrowed(Readings(&readings).dut()?))
        },
    };
    let pdk: Pdk = read("GF180MCUD_DESCRIPTOR");
    let refused = measure_target(
        &block("block"),
        &pdk,
        RESISTOR_CURRENTS,
        &answer("gf180mcuD", RESISTOR_CURRENTS),
        &readings,
        late,
        "//t",
    );
    match refused {
        Err(Fault::Raised(raised)) => {
            assert_eq!(raised, Raised::new(Class::StopIteration, ""));
        }
        other => panic!("a bare StopIteration, not {other:?}"),
    }
}

/// Child resistors record level-1 `instance`, `field`, `child`, `local_item`,
/// and exact `beyond_ma_per_um` (`ma_per_um - tolerance`) on held findings.
#[test]
fn child_holder_local_item_and_beyond_ma_per_um() {
    use circuit_rust_proto::ledare::Instance;
    use readings_rust_proto::ledare::pool_readings::{Condition, Use};

    let leaf = Module {
        name: "leaf".to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            devices: vec![pdk_resistor("R1", 350, 1)],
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
            devices: vec![pdk_resistor("R0", 350, 1)],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "mid".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "top".to_string(),
        modules: vec![top, mid, leaf],
        ..Default::default()
    };
    let condition = "tt, 125 °C, vdd 3.3 V";
    let mut readings = PoolReadings {
        spec: true,
        read: true,
        declared: MessageField::some(Declared {
            states: vec![State {
                name: "midway".to_string(),
                ..Default::default()
            }],
            no_activity: Some("dc only".to_string()),
            ..Default::default()
        }),
        r#use: MessageField::some(Use {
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
        dut: MessageField::some(package.clone()),
        currents: vec![Reading {
            state: "midway".to_string(),
            condition: condition.to_string(),
            measured: Some(Measured::Held(Box::new(Held {
                devices: vec![
                    ends("R0", 0.35e-3, -0.35e-3),
                    ends("XX1.XX3.R1", 0.7e-3, -0.7e-3),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    readings
        .children
        .insert("X1".to_string(), "//t:mid_res".to_string());
    readings
        .child_fields
        .insert("X1".to_string(), "divider".to_string());
    let part = PoolPart::of(&readings);
    let fetch = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let late = Late {
        pool: move || -> Result<_, Fault> { Ok((part, fetch)) },
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(&package)) },
    };
    let pdk: Pdk = read("GF180MCUD_DESCRIPTOR");
    let report = measure_target(
        &package,
        &pdk,
        RESISTOR_CURRENTS,
        &answer("gf180mcuD", RESISTOR_CURRENTS),
        &readings,
        late,
        "//t:top",
    )
    .expect("report");
    assert_eq!(report.error, "");
    assert_eq!(report.resistors.len(), 2);

    let r0 = &report.resistors[0];
    assert_eq!(r0.item, "R0");
    assert_eq!(r0.instance, "");
    assert_eq!(r0.field, "");
    assert_eq!(r0.child, "");
    assert_eq!(r0.local_item, "");
    let expected_tol0 = STATIC_RELTOL * r0.ma_per_um;
    assert_eq!(r0.beyond_ma_per_um, r0.ma_per_um - expected_tol0);

    let r1 = &report.resistors[1];
    assert_eq!(r1.item, "X1/X3/R1");
    assert_eq!(r1.instance, "X1");
    assert_eq!(r1.field, "divider");
    assert_eq!(r1.child, "//t:mid_res");
    assert_eq!(r1.local_item, "X3/R1");
    let expected_tol1 = STATIC_RELTOL * r1.ma_per_um;
    assert_eq!(r1.beyond_ma_per_um, r1.ma_per_um - expected_tol1);
}
