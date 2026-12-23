// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias's Rust: of what diode_bias_test.py, which holds the
//! check through its extension, can't reach, a diode's worst in NumPy's
//! order of its maximum, and the figure of a junction that the voltage
//! check's figures don't give; and `measure_target` on plain data, a block
//! of one diode on each PDK's descriptor and answer to the hazard, of the
//! build's compiled files, with gf180mcuD's figures filled as the check's
//! program reads them, of readings as diode_bias.py gives them to the
//! crate, built in process or a file's: a forward bias at its limit, a
//! junction without a forward bias nor why, figures of unknown fields
//! alone, the block under test read once the pool is, a count past int32,
//! and infinities less each other. diode_bias_test.py holds the check
//! through its extension on Ledare's fixtures, what its binding takes in
//! process, and the action's program.

use super::*;

use std::cell::RefCell;

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{Device, Instance, Module, Netlist, PdkDiode};
use pdk_rust_proto::ledare::voltages;
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{
    Condition, Declared, Held, HeldDevice, Reading, State, Use,
};
use signoff_readings::{TYPICAL_PASSIVE_CORNER, describe, nominal_supply};
use voltages_config_rust_proto::ledare::VoltagesConfig;

/// The target whose report the tests measure.
const TARGET: &str = "//t:protected";

fn waveforms(times: Vec<f64>, anode: Vec<f64>, cathode: Vec<f64>) -> VoltageWaveforms {
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), anode);
    terminals.insert("c".to_string(), cathode);
    let mut volts = Dict::new();
    volts.insert("D1".to_string(), Source::Owned(terminals));
    VoltageWaveforms { times, volts }
}

fn held_only(_: usize, _: usize) -> Result<Terminals, Fault> {
    Ok(Dict::new())
}

#[test]
fn the_worst_over_a_period() {
    let at = At {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
    };
    let mut periods = Dict::new();
    periods.insert(
        at.clone(),
        waveforms(
            vec![0.0, 1e-9, 2e-9],
            vec![0.0, 0.5, 0.2],
            vec![0.0, 0.0, 0.0],
        ),
    );
    let found = worst(
        &["D1".to_string()],
        "D1",
        &Dict::new(),
        &periods,
        &held_only,
    )
    .ok()
    .unwrap();
    assert_eq!((found.volts, found.into), (0.5, Some(1e-9)));
    // A reverse-biased diode's forward bias is 0, less its tolerance.
    assert!(found.beyond < 0.5 && found.beyond > 0.49);
    let refused = worst(
        &["D2".to_string()],
        "X1/D2",
        &Dict::new(),
        &periods,
        &held_only,
    )
    .unwrap_err();
    assert!(
        matches!(refused, Fault::Reported(w) if w == "cycling at tt gives no voltages of X1/D2")
    );
    let refused = worst(
        &["D1".to_string()],
        "D1",
        &Dict::new(),
        &Dict::new(),
        &held_only,
    )
    .unwrap_err();
    assert!(matches!(refused, Fault::Reported(w) if w == "no DC state and no activity gives D1"));
}

#[test]
fn every_reading_found_before_what_measuring_one_raised() {
    let at = |state: &str| At {
        state: state.to_string(),
        condition: "tt".to_string(),
    };
    // An anode and a cathode that don't broadcast, which NumPy's
    // subtraction refused, at the first period.
    let mut periods = Dict::new();
    periods.insert(
        at("unbroadcast"),
        waveforms(vec![0.0, 1e-9], vec![0.1, 0.2], vec![0.0, 0.0, 0.0]),
    );
    let unbroadcast = worst(
        &["D1".to_string()],
        "D1",
        &Dict::new(),
        &periods,
        &held_only,
    )
    .unwrap_err();
    assert!(matches!(
        &unbroadcast,
        Fault::Raised(r) if r.class == Class::ValueError && r.words.starts_with("operands could not be broadcast together")
    ));
    // A later period without the diode, which the Python found before it
    // measured the first: its error, not the first's.
    let mut volts = Dict::new();
    volts.insert("D2".to_string(), Source::Owned(Dict::new()));
    periods.insert(
        at("later"),
        VoltageWaveforms {
            times: vec![0.0],
            volts,
        },
    );
    let missing = worst(
        &["D1".to_string()],
        "D1",
        &Dict::new(),
        &periods,
        &held_only,
    )
    .unwrap_err();
    assert!(matches!(missing, Fault::Reported(w) if w == "later at tt gives no voltages of D1"));
    // A later period whose waveforms are fetched, without the anode.
    let mut volts = Dict::new();
    volts.insert(
        "D1".to_string(),
        Source::At {
            reading: 0,
            device: 0,
        },
    );
    periods.insert(
        at("later"),
        VoltageWaveforms {
            times: vec![0.0],
            volts,
        },
    );
    let unfetched = worst(
        &["D1".to_string()],
        "D1",
        &Dict::new(),
        &periods,
        &held_only,
    )
    .unwrap_err();
    assert!(matches!(unfetched, Fault::Raised(r) if r == Raised::key("a")));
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

/// `pdk`'s answer to the hazard, as its compiled `DiodeBias` tool config holds it.
fn answer(pdk: &str) -> DiodeBias {
    read(&format!("{}_DIODE_BIAS_CONFIG", pdk.to_uppercase()))
}

/// gf180mcuD's compiled `VoltagesConfig`, with the voltage figures filled from
/// Ledare's estimates that the check reads, the junctions' forward bias
/// among them, with each fill's record, as the check's program reads them
/// (`--config`).
fn answers() -> VoltagesConfig {
    read("GF180MCUD_VOLTAGES_CONFIG")
}

/// `answers` as the check takes them (diode_bias_report.rs).
fn filled(answers: &VoltagesConfig) -> Filled<'_> {
    Filled {
        own: answers.own.as_option().expect("the PDK's own voltages"),
        answers: answers
            .answers
            .as_option()
            .expect("the filled voltage figures"),
        fills: answers.fills.iter().collect(),
    }
}

/// The forward bias that `answers` allow an N+ diode's junction, of core
/// NMOSes (diode_bias_test.py's `_forward_limit`).
fn forward_limit(answers: &mut VoltagesConfig) -> &mut VoltageFigure {
    let figures = answers
        .answers
        .as_option_mut()
        .expect("the voltage figures");
    let Some(voltages::Answer::Limits(limits)) = &mut figures.answer else {
        panic!("voltage figures answered by their limits");
    };
    limits
        .mosfets
        .iter_mut()
        .find(|m| m.device_class == "core")
        .and_then(|m| m.nmos.as_option_mut())
        .and_then(|nmos| nmos.forward_bias.as_option_mut())
        .expect("the core NMOS's forward bias")
}

/// A module `name` of `netlist`.
fn module(name: &str, netlist: Netlist) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(netlist))),
        ..Default::default()
    }
}

/// D1, an N+ diode from a to c.
fn diode() -> Device {
    Device {
        name: "D1".to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: "a".to_string(),
            c: "c".to_string(),
            device_class: "ndiode".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A block of one N+ diode, D1, and its readings in process, of a DC
/// state, held, at one condition, gf180mcuD's at 125 °C, the pool not yet
/// read (diode_bias_test.py's `_one_diode`).
fn one_diode() -> (Package, PoolReadings) {
    let package = Package {
        top: "top".to_string(),
        modules: vec![module(
            "top",
            Netlist {
                devices: vec![diode()],
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    // At the core MOSFETs' nominal supply, a scale of 1.
    let vdd = nominal_supply(&descriptor("gf180mcuD"), "core").unwrap();
    let message = PoolReadings {
        spec: true,
        dut: MessageField::some(package.clone()),
        declared: MessageField::some(Declared {
            states: vec![State {
                name: "held".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        r#use: MessageField::some(Use {
            temperature_c: 125.0,
            conditions: vec![Condition {
                corner: "tt".to_string(),
                passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
                temperature_c: 125.0,
                supply_scale: 1.0,
                supply_class: "core".to_string(),
                vdd,
                described: describe("tt", TYPICAL_PASSIVE_CORNER, 125.0, vdd),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    (package, message)
}

/// The pool's part of `message`, D1's anode at `a` and its cathode at `c`
/// at the DC state held (diode_bias_test.py's `_held`).
fn held(message: &PoolReadings, a: f64, c: f64) -> PoolReadings {
    let condition = &message.r#use.as_option().expect("a use").conditions[0];
    PoolReadings {
        read: true,
        voltages: vec![Reading {
            state: "held".to_string(),
            condition: condition.described.clone(),
            measured: Some(Measured::Held(Box::new(Held {
                devices: vec![HeldDevice {
                    name: "D1".to_string(),
                    terminals: vec!["a".to_string(), "c".to_string()],
                    values: vec![a, c],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `part`, the pool's part of readings built in process, as the extension
/// gives it.
fn in_process(part: &PoolReadings) -> PoolPart {
    PoolPart {
        file: false,
        ..PoolPart::of(part)
    }
}

/// The report of `package` on `pdk`, which answers the hazard by `answer`,
/// of `message`'s readings built in process, the pool's part `part`, with
/// the voltage figures `filled` where given, as diode_bias.py gives them to
/// the crate: the readings without their block under test, which the check
/// reads late, as it reads the pool's part, and each fill's record whole.
fn measured_in_process(
    package: &Package,
    pdk: &Pdk,
    answer: &DiodeBias,
    message: &PoolReadings,
    part: &PoolReadings,
    filled: Option<&Filled<'_>>,
) -> Result<DiodeBiasReport, Fault> {
    let head = PoolReadings {
        dut: MessageField::none(),
        ..message.clone()
    };
    let fills = filled.map_or(&[][..], |f| &f.fills[..]);
    let late = Late {
        pool: || -> Result<_, Fault> {
            let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault> {
                Ok(signoff_readings::device(
                    part,
                    &signoff_readings::Plots::none(),
                    reading,
                    device,
                )?)
            };
            Ok((in_process(part), fetch))
        },
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(Readings(message).dut()?)) },
        record: |k: usize| -> Result<EstimatedFigure, Fault> { Ok(fills[k].clone()) },
    };
    measure_target(package, pdk, answer, &head, late, TARGET, filled)
}

/// `measured_in_process` of the block of one diode on gf180mcuD by its
/// answer, D1's anode at `a` and its cathode at `c`, with `answers`' figures
/// (diode_bias_test.py's `_report`).
fn one_diode_on_gf180(a: f64, c: f64, answers: &VoltagesConfig) -> DiodeBiasReport {
    let (package, message) = one_diode();
    measured_in_process(
        &package,
        &descriptor("gf180mcuD"),
        &answer("gf180mcuD"),
        &message,
        &held(&message, a, c),
        Some(&filled(answers)),
    )
    .unwrap()
}

/// A junction that the voltage check's figures give no MOSFET of; and one
/// whose MOSFET's forward bias gives no figure, nor why, which the report
/// gives as its error, without findings.
#[test]
fn a_junction_without_figures() {
    let refused = figure(&VoltageFigures::default(), "core", "nmos").unwrap_err();
    assert!(matches!(
        refused,
        Fault::Reported(w) if w == "the voltage check's figures give no nmos of class core, \
            whose junction's forward bias holds a diode"
    ));
    let mut figures = answers();
    forward_limit(&mut figures).figure = None;
    let report = one_diode_on_gf180(0.5, 0.0, &figures);
    assert_eq!(
        report.error,
        "the voltage check's figures give no forward bias of core: nmos, nor why"
    );
    assert!(report.findings.is_empty());
}

/// A forward bias beyond its tolerance exactly at its figure holds, and
/// one ulp above the figure's; one ulp below fails.
#[test]
fn a_forward_bias_at_its_limit_holds() {
    let beyond = one_diode_on_gf180(0.5, 0.0, &answers()).findings[0].beyond_v;
    for (limit, over) in [
        (beyond, false),
        (beyond.next_up(), false),
        (beyond.next_down(), true),
    ] {
        let mut figures = answers();
        forward_limit(&mut figures).figure = Some(Figure::AtMost(Box::new(
            quantity_rust_proto::ledare::Quantity {
                value: Some(limit),
                unit: Some("V".to_string()),
                ..Default::default()
            },
        )));
        let report = one_diode_on_gf180(0.5, 0.0, &figures);
        let [d1] = &report.findings[..] else {
            panic!("one finding, not {:?}", report.findings);
        };
        assert_eq!((d1.beyond_v, d1.limit_v), (beyond, limit), "{limit}");
        assert_eq!(d1.over, over, "{limit}");
    }
}

/// Figures that hold only fields that the schema lacks, a newer one's, are
/// empty, as `ListFields()` found them, which the report gives as its
/// error.
#[test]
fn figures_of_unknown_fields_alone_are_empty() {
    // Field 100, varint 1.
    let limits = VoltageFigures::decode_from_slice(&[0xa0, 0x06, 0x01]).unwrap();
    // No field that the schema has, as `ListFields()` lists none, but the
    // field that it lacks kept.
    let known = VoltageFigures {
        __buffa_unknown_fields: Default::default(),
        ..limits.clone()
    };
    assert_eq!(known, VoltageFigures::default());
    assert_eq!(limits.encode_to_vec(), [0xa0, 0x06, 0x01]);
    let mut bare = descriptor("sky130A");
    let figures = bare
        .signoff
        .as_option_mut()
        .and_then(|s| s.voltages.as_option_mut())
        .expect("sky130A's voltage figures");
    figures.answer = Some(voltages::Answer::Limits(Box::new(limits)));
    let (package, message) = one_diode();
    let report = measured_in_process(
        &package,
        &bare,
        &answer("sky130A"),
        &message,
        &held(&message, 0.5, 0.0),
        None,
    )
    .unwrap();
    assert_eq!(
        report.error,
        "sky130A's voltages (signoff.voltages) has empty figures; this reader requires figures"
    );
}

/// The block under test of readings built in process read once the pool's
/// part is, as diode_bias.py's extension reads it where the check reads it,
/// not before; readings that have none, a ValueError, as `Readings.dut`
/// raised it.
#[test]
fn the_block_under_test_read_once_the_pool_is() {
    let (package, message) = one_diode();
    let message = RefCell::new(PoolReadings {
        dut: MessageField::none(),
        ..message
    });
    let part = &held(&message.borrow(), 0.8, 0.0);
    let head = message.borrow().clone();
    let gf180 = descriptor("gf180mcuD");
    let late = Late {
        pool: || -> Result<_, Fault> {
            message.borrow_mut().dut = MessageField::some(package.clone());
            let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault> {
                Ok(signoff_readings::device(
                    part,
                    &signoff_readings::Plots::none(),
                    reading,
                    device,
                )?)
            };
            Ok((in_process(part), fetch))
        },
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Owned(Readings(&message.borrow()).dut()?.clone()))
        },
        record: |_: usize| -> Result<EstimatedFigure, Fault> {
            unreachable!("no fill without figures filled")
        },
    };
    let report = measure_target(
        &package,
        &gf180,
        &answer("gf180mcuD"),
        &head,
        late,
        TARGET,
        None,
    )
    .unwrap();
    let found: Vec<(&str, f64)> = report
        .findings
        .iter()
        .map(|f| (f.item.as_str(), f.volts))
        .collect();
    assert_eq!(found, [("D1", 0.8)]);
    let without = PoolReadings {
        dut: MessageField::none(),
        ..message.into_inner()
    };
    let refused = measured_in_process(
        &package,
        &gf180,
        &answer("gf180mcuD"),
        &without,
        &held(&without, 0.8, 0.0),
        None,
    );
    match refused {
        Err(Fault::Raised(raised)) => assert_eq!(
            raised,
            Raised::new(Class::ValueError, "the readings have no block under test")
        ),
        other => panic!("a ValueError, not {other:?}"),
    }
}

/// A hierarchy that places 2**31 diodes, by 31 levels of two instances
/// each, is refused as protobuf refused the count, a ValueError, counted
/// without walking each instance.
#[test]
fn a_count_past_int32() {
    let mut modules: Vec<Module> = (0..31)
        .map(|rank| {
            let instances = ["X1", "X2"].map(|name| Instance {
                name: name.to_string(),
                module: format!("level{}", rank + 1),
                ..Default::default()
            });
            module(
                &format!("level{rank}"),
                Netlist {
                    instances: instances.to_vec(),
                    ..Default::default()
                },
            )
        })
        .collect();
    modules.push(module(
        "level31",
        Netlist {
            devices: vec![diode()],
            ..Default::default()
        },
    ));
    let package = Package {
        top: "level0".to_string(),
        modules,
        ..Default::default()
    };
    // Readings of a file, empty, as the program reads them.
    let readings = &PoolReadings::default();
    let late = Late {
        pool: || -> Result<_, Fault> {
            let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault> {
                Ok(signoff_readings::device(
                    readings,
                    &signoff_readings::Plots::none(),
                    reading,
                    device,
                )?)
            };
            Ok((PoolPart::of(readings), fetch))
        },
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(Readings(readings).dut()?)) },
        record: |_: usize| -> Result<EstimatedFigure, Fault> {
            unreachable!("no fill without figures filled")
        },
    };
    let refused = measure_target(
        &package,
        &descriptor("gf180mcuD"),
        &answer("gf180mcuD"),
        readings,
        late,
        TARGET,
        None,
    );
    match refused {
        Err(Fault::Raised(raised)) => assert_eq!(
            raised,
            Raised::new(Class::ValueError, "Value out of range: 2147483648")
        ),
        other => panic!("a ValueError, not {other:?}"),
    }
}

/// An anode and a cathode both at infinity give NaN, of the bits that
/// NumPy's subtraction gave on x86 under its default policy, which warned,
/// on every CPU, where arm64's has the sign bit clear; its
/// forward bias beyond its tolerance is then -inf, never over. The crate
/// neither warns nor raises where a caller's policy would (`np.errstate`,
/// warnings as errors), a departure that diode_bias.py states.
#[test]
fn infinities_less_each_other_under_numpys_default_policy() {
    let report = one_diode_on_gf180(f64::INFINITY, f64::INFINITY, &answers());
    let [d1] = &report.findings[..] else {
        panic!("one finding, not {:?}", report.findings);
    };
    assert_eq!(d1.volts.to_bits(), 0xfff8000000000000);
    assert_eq!((d1.beyond_v, d1.over), (f64::NEG_INFINITY, false));
}

/// A diode of an extraction is held by its most forward card, under its name.
#[test]
fn a_diode_of_several_cards_is_held_by_its_worst() {
    let (package, message) = one_diode();
    let mut part = held(&message, 0.0, 1.0);
    let Some(Measured::Held(read)) = &mut part.voltages[0].measured else {
        panic!("a DC state");
    };
    let card = |name: &str, a: f64| HeldDevice {
        name: name.to_string(),
        values: vec![a, 0.0],
        ..read.devices[0].clone()
    };
    read.devices = vec![card("D1#D0", -1.0), card("D1#D1", 0.5), card("D1#D2", 0.0)];
    let report = measured_in_process(
        &package,
        &descriptor("gf180mcuD"),
        &answer("gf180mcuD"),
        &message,
        &part,
        Some(&filled(&answers())),
    )
    .unwrap();
    let whole = one_diode_on_gf180(0.5, 0.0, &answers());
    assert_eq!(report.findings, whole.findings);
}
