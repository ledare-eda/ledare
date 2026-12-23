// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage check's measuring on plain data, of each PDK's descriptor as
//! the build compiles it, and of readings as voltages.py gives them to the
//! crate: a device's quantities at its terminals' voltages, the figures
//! that hold them on each PDK, the use's highest supply against each class
//! of the block's devices (part 1), with the sources of the figures that
//! limit it, a figure of 0 and one that the descriptor leaves out, a
//! difference held within both its nodes' tolerances, and each device's
//! worst at the DC states (part 2), named by its instances; the nodes that
//! put a quantity where it is, named in the block's terms; each device's
//! worst over the activities' periods (part 3) and its time past its
//! figure, linear between the times, in NumPy's order; parts 1 to 3 at
//! once; what the Python did that the crate does too, of readings as a
//! file holds them or built in process: where it reads late, a quantity of
//! no device, figures of unknown fields alone, a count past int32, a
//! hierarchy deeper than Python's recursion and a report of two NaNs; and
//! the report of a block without a spec, of gf180mcuD's figures filled from
//! Ledare's estimates as the check's program reads them, or without a
//! device. And a negative zero as upb writes it, which voltages_test.py
//! holds of Python's bytes. NumPy's errors in its words and the devices'
//! walk are devices_tests.rs's; voltages_test.py holds the check through
//! its extension, of what Python that stays gives it.

use super::*;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::module::{Body, Kind as ModuleKind};
use circuit_rust_proto::ledare::port::{Direction, Role};
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Mosfet, Netlist, PdkCapacitor, PdkDiode, PdkResistor, Port,
};
use readings_rust_proto::ledare::pool_readings::{
    Activity, Condition, Cycled, CycledDevice, CycledTerminal, Declared, Held, HeldDevice, Reading,
    State, Use, reading,
};
use signoff_readings::{TYPICAL_PASSIVE_CORNER, describe, nominal_supply};
use voltages_config_rust_proto::ledare::VoltagesConfig;

/// The supply at each condition of the made-up states (voltages_test.py's
/// `SUPPLIES`).
const SUPPLIES: [(&str, f64); 2] = [("tt", 1.8), ("ff", 1.8)];

/// The message of the build's file whose path in the runfiles the
/// environment's `variable` gives (BUILD.bazel's `env`).
fn read<M: buffa::Message>(variable: &str) -> M {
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

/// `pdk`'s voltage figures, as the descriptor that pdk.py's `load` gives
/// answers the hazard (voltages_test.py's `_limits`,
/// `pdk.descriptor.signoff.voltages.limits`).
fn limits(pdk: &str) -> VoltageFigures {
    descriptor(pdk)
        .signoff
        .as_option()
        .and_then(|s| s.voltages.as_option())
        .map(limits_of)
        .unwrap_or_default()
}

/// gf180mcuD's compiled voltage check configuration, the voltage figures that
/// it leaves out filled from Ledare's estimates, with each fill's record, as
/// the check's program reads them (`--config`).
fn answers() -> VoltagesConfig {
    read("GF180MCUD_VOLTAGES_CONFIG")
}

/// `answers` as the check takes them (voltages_report.rs).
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

/// M1, a MOSFET of `polarity` and class `device_class` on the nets d, g, s
/// and b (voltages_test.py's `_mosfet`).
fn mosfet(polarity: Polarity, device_class: &str) -> Device {
    Device {
        name: "M1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            device_class: device_class.to_string(),
            polarity: EnumValue::from(polarity),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// M1, a core NMOS (voltages_test.py's `NMOS`).
fn nmos() -> Device {
    mosfet(Polarity::NMOS, "core")
}

/// M1, a core PMOS (`PMOS`).
fn pmos() -> Device {
    mosfet(Polarity::PMOS, "core")
}

/// R1, a poly_high resistor (`RESISTOR`).
fn resistor() -> Device {
    Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            device_class: "poly_high".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// C1, a MIM capacitor (`CAPACITOR`).
fn capacitor() -> Device {
    Device {
        name: "C1".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            device_class: "mim".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// D1, an N+ diode (`DIODE`).
fn diode() -> Device {
    Device {
        name: "D1".to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            device_class: "ndiode".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `device` of the block's own module, on the nets that it names
/// (voltages_test.py's `_top`).
fn top(device: Device) -> Placed {
    let nets = devices::terminals(&device)
        .expect("a device of a kind")
        .into_iter()
        .map(|(terminal, net)| (terminal.to_string(), net.to_string()))
        .collect();
    Placed {
        units: vec![device.name.clone()],
        flat: device.name.clone(),
        instances: Vec::new(),
        device,
        nets,
        local_nets: Dict::new(),
    }
}

/// `pairs` as a dict, by name: each terminal's voltage, or each
/// condition's supply.
fn dict(pairs: &[(&str, f64)]) -> Dict<String, f64> {
    pairs
        .iter()
        .map(|&(name, value)| (name.to_string(), value))
        .collect()
}

/// `state` at `condition` (electromigration/at.py's `At`).
fn at(state: &str, condition: &str) -> At {
    At {
        state: state.to_string(),
        condition: condition.to_string(),
    }
}

/// A DC state's voltages of each device's terminals, by the device's name
/// in the block's flat netlist, as readings.py's `voltages_part` records
/// them (`held`).
fn dc_state(devices: &[(&str, &[(&str, f64)])]) -> Held {
    Held {
        devices: devices
            .iter()
            .map(|(name, volts)| HeldDevice {
                name: name.to_string(),
                terminals: volts.iter().map(|(t, _)| t.to_string()).collect(),
                values: volts.iter().map(|&(_, v)| v).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// `dc_state(devices)` as the crate reads it.
fn state(devices: &[(&str, &[(&str, f64)])]) -> Voltages {
    Voltages::of(&dc_state(devices)).expect("as many values as terminals")
}

/// A device's terminals' waveforms over a period, each by its terminal.
type Waveforms<'a> = &'a [(&'a str, &'a [f64])];

/// What fetches a period's device's waveforms where a test reads none.
type Unfetched = fn(usize, usize) -> Found<Terminals>;

/// An activity's period: its `times`, and each device's terminals'
/// waveforms, by the device's name in the block's flat netlist, each in
/// its order, as readings.py's `voltages_part` records them (`cycled`).
fn cycled(times: &[f64], devices: &[(&str, Waveforms<'_>)]) -> Cycled {
    Cycled {
        times: times.to_vec(),
        devices: devices
            .iter()
            .map(|(name, terminals)| CycledDevice {
                name: name.to_string(),
                terminals: terminals
                    .iter()
                    .map(|(terminal, values)| CycledTerminal {
                        name: terminal.to_string(),
                        values: values.to_vec(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A period of M1's over `times`, its drain, gate, source and body, in
/// that order, as voltages_test.py's periods give them.
fn m1_period(times: &[f64], d: &[f64], g: &[f64], s: &[f64], b: &[f64]) -> Cycled {
    cycled(times, &[("M1", &[("d", d), ("g", g), ("s", s), ("b", b)])])
}

/// The voltages of `states` and then of `periods`, each at its state and
/// condition, as readings.py's `voltages_part` records a
/// `VoltageReadings`, which voltages.py gives the extension (`_part`).
fn part(states: Vec<(At, Held)>, periods: Vec<(At, Cycled)>) -> PoolReadings {
    let reading_of = |at: At, measured: reading::Measured| Reading {
        state: at.state,
        condition: at.condition,
        measured: Some(measured),
        ..Default::default()
    };
    let mut voltages: Vec<Reading> = states
        .into_iter()
        .map(|(at, held)| reading_of(at, reading::Measured::Held(Box::new(held))))
        .collect();
    voltages.extend(
        periods
            .into_iter()
            .map(|(at, period)| reading_of(at, reading::Measured::Cycled(Box::new(period)))),
    );
    PoolReadings {
        voltages,
        ..Default::default()
    }
}

/// What the extension reads of `part`, the readings' voltages: each DC
/// state's and each period's, and what fetches a period's device's
/// waveforms of it (voltages_extension.rs's `voltages_of`).
fn read_part(
    part: &PoolReadings,
) -> (
    VoltageReadings,
    impl Fn(usize, usize) -> Found<Terminals> + '_,
) {
    let found = signoff_readings::voltages(PoolPart::of(part)).expect("the readings' voltages");
    let fetch = move |reading: usize, device: usize| -> Found<Terminals> {
        Ok(signoff_readings::device(
            part,
            &signoff_readings::Plots::none(),
            reading,
            device,
        )?)
    };
    (found, fetch)
}

/// Part 3 of `devices` over the periods of `part`, as voltages.py's
/// `transient_findings` gives them to the extension.
fn transients(
    limits: &VoltageFigures,
    devices: &[Placed],
    part: &PoolReadings,
    supplies: &Dict<String, f64>,
    source: &str,
) -> Found<Vec<VoltageFinding>> {
    let (read, fetch) = read_part(part);
    transient_findings(limits, devices, &read.periods, &fetch, supplies, source)
}

/// `np.arange(start, stop, step)` of floats, to the bit: its length the
/// ceiling of `(stop - start) / step`, its first two values `start` and
/// `start + step`, and each later one `start + i * delta`, `delta` their
/// difference, as NumPy fills them.
fn arange(start: f64, stop: f64, step: f64) -> Vec<f64> {
    let length = ((stop - start) / step).ceil() as usize;
    let mut found: Vec<f64> = [start, start + step].into_iter().take(length).collect();
    let delta = if length > 1 { found[1] - found[0] } else { 0.0 };
    found.extend((2..length).map(|i| start + i as f64 * delta));
    found
}

/// A period of 4 ns, at 0.5 ns steps from 2 ns (voltages_test.py's
/// `TransientsTest.TIMES`).
fn period_of_4ns() -> Vec<f64> {
    arange(2e-9, 6.01e-9, 0.5e-9)
}

/// A module `name` of `netlist`, as a test of the walk builds one.
fn module(name: &str, netlist: Netlist) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(netlist))),
        ..Default::default()
    }
}

/// A module `name` of `netlist` and of `ports`, each by its name, its
/// direction and its role, as Python's schematic builds a block's
/// (`Netlist.build`): manufacturable.
fn built(name: &str, ports: &[(&str, Direction, Role)], netlist: Netlist) -> Module {
    Module {
        kind: EnumValue::from(ModuleKind::MANUFACTURABLE),
        ports: ports
            .iter()
            .map(|&(port, direction, role)| Port {
                name: port.to_string(),
                direction: EnumValue::from(direction),
                role: EnumValue::from(role),
                ..Default::default()
            })
            .collect(),
        ..module(name, netlist)
    }
}

/// An instance `name` of `module`, each of its ports on a net.
fn instance(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|&(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The names `names`.
fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// A core MOSFET `name` of gf180mcuD's of `polarity`, `width_nm` wide and
/// of the class's least length, on the nets `[d, g, s, b]`, as pdk.py's
/// `DeviceClass.nmos` and `pmos` give it.
fn gf180_core(name: &str, polarity: Polarity, width_nm: i64, [d, g, s, b]: [&str; 4]) -> Device {
    let cell = if polarity == Polarity::NMOS {
        "nfet_03v3"
    } else {
        "pfet_03v3"
    };
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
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
    }
}

/// The block of voltages_test.py's `_hierarchy`, as Python's schematic
/// builds it: X1, a stage that places X3, a pair, X3's M1 driving its M2's
/// gate through x, which no port of X3 carries out, and M2 X1's own M4
/// through X1's m, X3's y.
fn hierarchy() -> Package {
    let ports = |input: &'static str, output: &'static str| {
        [
            (input, Direction::INPUT, Role::SIGNAL),
            (output, Direction::OUTPUT, Role::SIGNAL),
            ("vss", Direction::INOUT, Role::GROUND),
        ]
    };
    let (block, pair, stage) = (
        "block_7ca035d0dea9",
        "pair_d9788c069c21",
        "stage_bbf102039c09",
    );
    Package {
        top: block.to_string(),
        modules: vec![
            built(
                block,
                &ports("in", "out"),
                Netlist {
                    nets: names(&["in", "out", "vss"]),
                    instances: vec![instance(
                        "X1",
                        stage,
                        &[("a", "in"), ("vss", "vss"), ("y", "out")],
                    )],
                    ..Default::default()
                },
            ),
            built(
                pair,
                &ports("a", "y"),
                Netlist {
                    nets: names(&["a", "vss", "x", "y"]),
                    devices: vec![
                        gf180_core("M1", Polarity::NMOS, 220, ["x", "a", "vss", "vss"]),
                        gf180_core("M2", Polarity::NMOS, 220, ["y", "x", "vss", "vss"]),
                    ],
                    ..Default::default()
                },
            ),
            built(
                stage,
                &ports("a", "y"),
                Netlist {
                    nets: names(&["a", "m", "vss", "y"]),
                    instances: vec![instance(
                        "X3",
                        pair,
                        &[("a", "a"), ("vss", "vss"), ("y", "m")],
                    )],
                    devices: vec![gf180_core(
                        "M4",
                        Polarity::NMOS,
                        220,
                        ["y", "m", "vss", "vss"],
                    )],
                    ..Default::default()
                },
            ),
        ],
        ..Default::default()
    }
}

/// The inverter of Ledare's electromigration tests on gf180mcuD, 2 um
/// wide, as Python's schematic builds it
/// (signoff/electromigration/testing.py's `inverter_spec().dut.package`).
fn inverter() -> Package {
    let name = "inverter_2edc2e07017b";
    Package {
        top: name.to_string(),
        modules: vec![built(
            name,
            &[
                ("a", Direction::INPUT, Role::SIGNAL),
                ("y", Direction::OUTPUT, Role::SIGNAL),
                ("vdd", Direction::INOUT, Role::SUPPLY),
                ("vss", Direction::INOUT, Role::GROUND),
            ],
            Netlist {
                nets: names(&["a", "vdd", "vss", "y"]),
                devices: vec![
                    gf180_core("MN", Polarity::NMOS, 2000, ["y", "a", "vss", "vss"]),
                    gf180_core("MP", Polarity::PMOS, 4000, ["y", "a", "vdd", "vdd"]),
                ],
                ..Default::default()
            },
        )],
        ..Default::default()
    }
}

/// M1 of X3 in X1, keyed in the flat netlist as XX1.XX3.M1, on the nets
/// that `placed` names (voltages_test.py's `_NETS`).
fn in_x1_x3() -> Placed {
    Placed {
        units: vec!["XX1.XX3.M1".to_string()],
        flat: "XX1.XX3.M1".to_string(),
        instances: names(&["X1", "X3"]),
        device: nmos(),
        nets: [("d", "X1/X3/x"), ("g", "in"), ("s", "vss"), ("b", "vss")]
            .into_iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect(),
        local_nets: [
            ("d", ("X3/x", false)),
            ("g", ("in_p", true)),
            ("s", ("vss", true)),
            ("b", ("vss", true)),
        ]
        .into_iter()
        .map(|(t, (n, p))| (t.to_string(), (n.to_string(), p)))
        .collect(),
    }
}

/// A block of a core NMOS, M0, and its readings as a file holds them, of
/// a DC state, held, and an activity, period, at one condition,
/// gf180mcuD's at 125 °C, its supply the core class's nominal, with no
/// reading yet (voltages_test.py's `_poolless`).
fn poolless() -> (Package, PoolReadings) {
    let package = Package {
        top: "top".to_string(),
        modules: vec![module(
            "top",
            Netlist {
                devices: vec![Device {
                    name: "M0".to_string(),
                    ..nmos()
                }],
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    // `Condition(pdk=GF180, temperature_c=125)`: the core class's nominal
    // supply, at a scale of 1.
    let vdd = nominal_supply(&descriptor("gf180mcuD"), "core").unwrap();
    let message = PoolReadings {
        spec: true,
        read: true,
        dut: MessageField::some(package.clone()),
        declared: MessageField::some(Declared {
            states: vec![State {
                name: "held".to_string(),
                ..Default::default()
            }],
            activities: vec![Activity {
                name: "period".to_string(),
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

/// A period of M0's at `state` and `message`'s condition, its gate at
/// `gate`, its other terminals at 0 V, as a file holds it
/// (voltages_test.py's `_period`).
fn add_period(message: &mut PoolReadings, state: &str, times: &[f64], gate: &[f64]) {
    let condition = message.r#use.as_option().expect("a use").conditions[0]
        .described
        .clone();
    let zero = vec![0.0; times.len()];
    let period = cycled(
        times,
        &[(
            "M0",
            &[("g", gate), ("d", &zero), ("s", &zero), ("b", &zero)],
        )],
    );
    message.voltages.push(Reading {
        state: state.to_string(),
        condition,
        measured: Some(reading::Measured::Cycled(Box::new(period))),
        ..Default::default()
    });
}

/// The report of `package` on `pdk` of `readings`, a file's, as the check's
/// program measures them (voltages_report.rs) with no figures filled: the
/// pool's part and the block under test the file's.
fn measured_of_file(
    package: &Package,
    pdk: &Pdk,
    readings: &PoolReadings,
) -> Result<VoltagesReport, Fault> {
    let late = Late {
        pool: || -> Result<_, Fault> {
            let fetch = move |reading: usize, device: usize| -> Found<Terminals> {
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
    measure_target(package, pdk, readings, late, "//t:b", None)
}

/// The report of `package` on `pdk` of a block without a spec, with the
/// figures `filled` where given, as voltages.py gives the crate readings
/// that pool_readings.py's `of_spec(None, ...)` builds in process: what
/// they say, `PoolReadings(spec=False)`, of no block under test, and each
/// fill's record whole; their pool's part, which asserts a spec, unread.
fn of_no_spec(package: &Package, pdk: &Pdk, filled: Option<&Filled<'_>>) -> VoltagesReport {
    let head = PoolReadings::default();
    let fills = filled.map_or(&[][..], |f| &f.fills[..]);
    let late = Late {
        pool: || -> Result<(PoolPart, Unfetched), Fault> {
            panic!("the pool of a block without a spec read")
        },
        dut: || -> Result<Cow<'_, Package>, Fault> { Ok(Cow::Borrowed(Readings(&head).dut()?)) },
        record: |k: usize| -> Result<EstimatedFigure, Fault> { Ok(fills[k].clone()) },
    };
    measure_target(package, pdk, &head, late, "//t", filled).unwrap()
}

/// The value of `key` in `found`, as voltages.py's dict of them gives it,
/// the last of its key's.
#[track_caller]
fn lookup<'a, T>(found: &'a [(&str, T)], key: &str) -> &'a T {
    &found
        .iter()
        .rev()
        .find(|(k, _)| *k == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .1
}

/// The keys of `found`, in its order.
fn keys<T>(found: &[(&'static str, T)]) -> Vec<&'static str> {
    found.iter().map(|(k, _)| *k).collect()
}

/// `{key(f): f for f in found}`, as a Python dict keeps them: each key in
/// its first finding's place, with its last finding.
fn keyed(
    found: &[VoltageFinding],
    key: fn(&VoltageFinding) -> &str,
) -> Dict<&str, &VoltageFinding> {
    found.iter().map(|f| (key(f), f)).collect()
}

/// The finding of `key` in `found`, as `found[key]`.
#[track_caller]
fn get<'a>(found: &Dict<&str, &'a VoltageFinding>, key: &str) -> &'a VoltageFinding {
    found
        .get(&key)
        .copied()
        .unwrap_or_else(|| panic!("no finding of {key}"))
}

fn items(found: &[VoltageFinding]) -> Vec<&str> {
    found.iter().map(|f| f.item.as_str()).collect()
}

/// `value` volts.
fn in_volts(value: f64) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some("V".to_string()),
        ..Default::default()
    }
}

/// The most that `figure` allows, in volts, as `value_in(figure.at_most,
/// "V")`.
#[track_caller]
fn at_most_v(figure: &VoltageFigure) -> f64 {
    quantity::value_in(at_most(figure).expect("a figure at most"), "V").unwrap()
}

/// The words of the `VoltagesError` that `found` fails with, as the
/// extension raises a `Fault::Voltages`.
#[track_caller]
fn voltages_error<T: std::fmt::Debug>(found: Found<T>) -> String {
    match found {
        Err(Fault::Voltages(words)) => words,
        other => panic!("a VoltagesError, not {other:?}"),
    }
}

/// Python's `round(value, places)`: correctly rounded from the double's
/// exact value, ties to even, as `format!` rounds it, then read back.
fn round_to(value: f64, places: usize) -> f64 {
    format!("{value:.places$}").parse().expect("a number")
}

/// Python's `assertAlmostEqual`'s test: `found` is `expected`, or their
/// difference rounds to 0 at 7 decimal places.
fn close(found: f64, expected: f64) -> bool {
    found == expected || round_to((found - expected).abs(), 7) == 0.0
}

/// A time in seconds held to within 1e-18 s, which 7 decimal places of a
/// second, Python's `assertAlmostEqual`, couldn't tell from any other time
/// of a nanosecond's period.
#[track_caller]
fn same_time(found: f64, expected: f64) {
    assert!(
        (found - expected).abs() < 1e-18,
        "{found} s != {expected} s within 1e-18 s"
    );
}

/// `round_to` rounds as Python's `round` does: of a double just below a
/// half, down, where scaling it first makes an exact half; exact ties to
/// even; and `close` passes what `assertAlmostEqual` passes.
#[test]
fn round_to_rounds_as_python_does() {
    assert_eq!(round_to(50.0000005, 6), 50.0);
    assert_eq!(round_to(0.125, 2), 0.12);
    assert_eq!(round_to(0.375, 2), 0.38);
    assert_eq!(round_to(2.5, 0), 2.0);
    assert_eq!(round_to(5e-8, 7), 0.0);
    assert!(close(5e-8, 0.0));
    assert!(!close(6e-8, 0.0));
}

/// Python's `assertAlmostEqual`.
#[track_caller]
fn almost_equal(found: f64, expected: f64) {
    assert!(
        close(found, expected),
        "{found} != {expected} within 7 places"
    );
}

/// How long a quantity stays past its figure in a period, where its
/// excess, its value less its tolerance and its figure, is above 0, linear
/// between the transient's times: an excess that rises from -1 to 1 and
/// falls to -1 again over 2 ns is above 0 from 0.5 ns to 1.5 ns, one that
/// rises to 3 from 0.25 ns to 1.75 ns; one at 0 at a time counts it as past
/// only where it is above; no time, none.
#[test]
fn a_time_past_its_figure() {
    let times = [0.0, 1e-9, 2e-9];
    assert_eq!(time_past(&times, &[-1.0, 1.0, -1.0]).ok(), Some(1e-9));
    same_time(time_past(&times, &[-1.0, 3.0, -1.0]).unwrap(), 1.5e-9);
    assert_eq!(time_past(&times, &[1.0, 1.0, 0.0]).ok(), Some(2e-9));
    assert_eq!(time_past(&times, &[0.0, -1.0, 0.0]).ok(), Some(0.0));
    assert_eq!(time_past(&[], &[]).ok(), Some(0.0));
}

/// Each excursion past its figure summed: 0.5 ns falling from the first
/// time, and 1.5 ns from rising halfway to the last.
#[test]
fn each_excursion_summed() {
    let times = arange(0.0, 5e-9, 1e-9);
    same_time(
        time_past(&times, &[1.0, -1.0, -1.0, 1.0, 1.0]).unwrap(),
        0.5e-9 + 1.5e-9,
    );
}

#[test]
fn a_negative_zero_written_as_protobufs_python_writes_it() {
    // A proto3 double that is -0.0 is written, as upb writes it, its
    // bits not 0 (voltages_test.py holds Python's bytes to the same).
    use buffa::Message;
    let found = VoltageFinding {
        volts: -0.0,
        ..Default::default()
    };
    let mut expected = vec![0x31];
    expected.extend((-0.0f64).to_le_bytes());
    assert_eq!(found.encode_to_vec(), expected);
    assert!(VoltageFinding::default().encode_to_vec().is_empty());
}

/// An NMOS's quantities, each a magnitude, in `MOSFET`'s order: its gate
/// below its source, its drain and source swapped, and its body above its
/// source, forward, and below its drain, reverse.
#[test]
fn an_nmoss_quantities() {
    let found = quantities(
        &nmos(),
        &dict(&[("d", 0.2), ("g", 0.1), ("s", 1.0), ("b", 0.5)]),
    )
    .unwrap();
    assert_eq!(keys(&found), MOSFET.map(|(q, _)| q));
    for (quantity, volts) in [
        ("V_GS", 0.9),
        ("V_GD", 0.1),
        ("V_GB", 0.4),
        ("V_DS", 0.8),
        ("forward V_SB", 0.0),
        ("forward V_DB", 0.3),
        ("reverse V_SB", 0.5),
        ("reverse V_DB", 0.0),
    ] {
        let value = *lookup(&found, quantity);
        assert!(
            close(value, volts),
            "{quantity}: {value} != {volts} within 7 places"
        );
    }
}

/// A PMOS is forward-biased with its body below its source, and
/// reverse-biased with its drain below its body; each other way, 0.
#[test]
fn a_pmos_is_forward_biased_with_its_body_below() {
    let found = quantities(
        &pmos(),
        &dict(&[("d", 0.0), ("g", 0.0), ("s", 1.8), ("b", 1.7)]),
    )
    .unwrap();
    almost_equal(*lookup(&found, "forward V_SB"), 0.1);
    almost_equal(*lookup(&found, "reverse V_DB"), 1.7);
    assert_eq!(*lookup(&found, "reverse V_SB"), 0.0);
    assert_eq!(*lookup(&found, "forward V_DB"), 0.0);
}

/// A resistor's or a capacitor's one quantity, across its terminals a and
/// b, whatever its body.
#[test]
fn a_passive_across_its_terminals() {
    for device in [resistor(), capacitor()] {
        assert_eq!(
            quantities(&device, &dict(&[("a", 0.5), ("b", 2.0), ("body", 0.0)])).unwrap(),
            [("V_AB", 1.5)],
            "{}",
            device.name
        );
    }
}

/// A diode's one quantity, across its anode and cathode, its magnitude
/// either way: reverse-biased, its anode below its cathode, and forward.
#[test]
fn a_diode_across_its_anode_and_cathode() {
    for (a, c) in [(0.0, 1.8), (0.7, 0.0)] {
        let found = quantities(&diode(), &dict(&[("a", a), ("c", c)])).unwrap();
        assert_eq!(keys(&found), DIODE.map(|(q, _)| q));
        almost_equal(*lookup(&found, "V_AC"), (a - c).abs());
    }
}

/// sky130A's descriptor gives each quantity of a core MOSFET its models'
/// range, in `MOSFET`'s order, but the gate to the body, which it leaves
/// unchecked with SkyWater's reason; the PMOS's forward bias its own, and
/// the poly_high resistor 5 V.
#[test]
fn sky130a_holds_its_models_ranges_but_the_gate_to_body() {
    let sky130 = limits("sky130A");
    let held = figures(&sky130, &nmos()).unwrap();
    assert_eq!(keys(&held), MOSFET.map(|(q, _)| q));
    assert_eq!(at_most_v(lookup(&held, "V_GS")), 1.95);
    assert_eq!(at_most_v(lookup(&held, "forward V_SB")), 0.3);
    assert_eq!(at_most_v(lookup(&held, "reverse V_DB")), 1.95);
    assert_eq!(
        unchecked_reason(lookup(&held, "V_GB")),
        "SkyWater's ranges give none"
    );
    assert_eq!(
        at_most_v(lookup(&figures(&sky130, &pmos()).unwrap(), "forward V_DB")),
        0.1
    );
    assert_eq!(
        at_most_v(lookup(&figures(&sky130, &resistor()).unwrap(), "V_AB")),
        5.0
    );
}

/// gf180mcuD's descriptor holds a core MOSFET's gate to every other node
/// and its drain to its source to 3.63 V, and leaves its junctions
/// unchecked, as its manual gives them no figure; the poly_high resistor
/// unchecked, and the MIM capacitor 6.6 V.
#[test]
fn gf180mcud_holds_the_gate_to_every_node_and_no_junction() {
    let gf180 = limits("gf180mcuD");
    let held = figures(&gf180, &nmos()).unwrap();
    for quantity in ["V_GS", "V_GD", "V_GB", "V_DS"] {
        assert_eq!(at_most_v(lookup(&held, quantity)), 3.63, "{quantity}");
    }
    for quantity in ["forward V_SB", "reverse V_DB"] {
        assert!(
            unchecked_reason(lookup(&held, quantity)).contains("no figure"),
            "{quantity}"
        );
    }
    assert!(matches!(
        lookup(&figures(&gf180, &resistor()).unwrap(), "V_AB").figure,
        Some(Figure::Unchecked(_))
    ));
    assert_eq!(
        at_most_v(lookup(&figures(&gf180, &capacitor()).unwrap(), "V_AB")),
        6.6
    );
}

/// A diode by its class's figure: sky130A's diodes where their models are
/// valid, 5.0 V, of which part 1 holds the class within at 1.98 V; on
/// gf180mcuD, whose manual gives a junction no figure, unchecked.
#[test]
fn a_diode_by_its_classs_figure() {
    let sky130 = limits("sky130A");
    assert_eq!(
        at_most_v(lookup(&figures(&sky130, &diode()).unwrap(), "V_AC")),
        5.0
    );
    assert!(
        unchecked_reason(lookup(
            &figures(&limits("gf180mcuD"), &diode()).unwrap(),
            "V_AC"
        ))
        .contains("no figure")
    );
    let found = supply_findings(&sky130, &[&diode()], 1.98, "").unwrap();
    let [ndiode] = &found[..] else {
        panic!("one class, not {found:?}");
    };
    assert_eq!(
        (ndiode.item.as_str(), ndiode.over),
        ("ndiode: supply", false)
    );
}

/// A class that the descriptor gives no figures of, a VoltagesError.
#[test]
fn a_class_without_figures() {
    assert_eq!(
        voltages_error(figures(
            &limits("gf180mcuD"),
            &mosfet(Polarity::NMOS, "native")
        )),
        "the descriptor gives no voltage figures of class native's nmos (signoff.voltages)"
    );
}

/// The sources of a class's finding of part 1 are those of the least of
/// the figures that the supply bounds alone, each its own or the default,
/// as a passive class's is its figure's; each finding of part 2 its own
/// figure's, or the default, and none of an unchecked one's.
#[test]
fn sources_follow_the_limiting_figures_and_passive_class() {
    let mut given = limits("gf180mcuD");
    let first = given.mosfets[0]
        .nmos
        .as_option_mut()
        .expect("the first class's NMOS");
    first
        .gate_body
        .as_option_mut()
        .expect("its gate to body")
        .source = "A separate gate-body rule".to_string();
    let drain = first
        .drain_source
        .as_option_mut()
        .expect("its drain to source");
    drain.figure = Some(Figure::AtMost(Box::new(in_volts(4.0))));
    drain.source = "A looser drain rule".to_string();
    let classes =
        supply_findings(&given, &[&nmos(), &capacitor()], 3.3, "Default MOS rules").unwrap();
    let [core, mim] = &classes[..] else {
        panic!("two classes, not {classes:?}");
    };
    assert_eq!(
        core.sources,
        ["Default MOS rules", "A separate gate-body rule"]
    );
    assert_eq!(
        mim.sources,
        ["GF180MCU electrical specifications, 6.2(c), for the MIM capacitor"]
    );
    let states: Dict<At, Voltages> = [(
        at("biased", "tt"),
        state(&[
            ("M1", &[("d", 1.0), ("g", 1.0), ("s", 0.0), ("b", 0.0)]),
            ("C1", &[("a", 1.0), ("b", 0.0)]),
        ]),
    )]
    .into_iter()
    .collect();
    let found = terminal_findings(
        &given,
        &[top(nmos()), top(capacitor())],
        &states,
        &dict(&[("tt", 3.3)]),
        "Default MOS rules",
    )
    .unwrap();
    let by_item = keyed(&found, |f| f.item.as_str());
    assert_eq!(get(&by_item, "M1: V_GS").sources, ["Default MOS rules"]);
    assert_eq!(
        get(&by_item, "M1: V_GB").sources,
        ["A separate gate-body rule"]
    );
    assert_eq!(get(&by_item, "M1: V_DS").sources, ["A looser drain rule"]);
    assert!(get(&by_item, "M1: forward V_DB").sources.is_empty());
    assert_eq!(get(&by_item, "C1: V_AB").sources, mim.sources);
}

/// 1.98 V, 1.1 of sky130A's 1.8 V, is beyond the 1.95 V of the core
/// devices' models, by the figures that the supply bounds, not their
/// forward bias; 1.083 of 1.8 V is within, as are the passives' 5 V.
#[test]
fn sky130a_at_1_1_and_at_1_083_of_its_supply() {
    let devices = [nmos(), pmos(), resistor(), capacitor()];
    let all: Vec<&Device> = devices.iter().collect();
    let sky130 = limits("sky130A");
    let [over, within] =
        [1.1, 1.083].map(|scale| supply_findings(&sky130, &all, scale * 1.8, "").unwrap());
    assert_eq!(
        items(&over),
        ["core: supply", "poly_high: supply", "mim: supply"]
    );
    let core = &over[0];
    assert!(core.over);
    almost_equal(core.ratio, 1.98 / 1.95);
    assert_eq!(core.limit_v, 1.95);
    assert_eq!(
        core.bound,
        ["V_GS", "V_GD", "V_DS", "reverse V_SB", "reverse V_DB"]
    );
    assert_eq!(
        over[1..].iter().map(|f| f.over).collect::<Vec<_>>(),
        [false, false]
    );
    assert_eq!(
        within.iter().map(|f| f.over).collect::<Vec<_>>(),
        [false, false, false]
    );
    almost_equal(within[0].ratio, 1.9494 / 1.95);
}

/// 1.1 of gf180mcuD's 3.3 V is 3.63 V, the gate's figure exactly, which it
/// meets within an operating point's tolerance, and 10 uV more doesn't;
/// the resistor has none; a PMOS at 4 V is over.
#[test]
fn gf180mcud_meets_its_figures_at_1_1_of_its_supply() {
    let gf180 = limits("gf180mcuD");
    let found =
        supply_findings(&gf180, &[&nmos(), &resistor(), &capacitor()], 1.1 * 3.3, "").unwrap();
    let [core, poly, mim] = &found[..] else {
        panic!("three classes, not {found:?}");
    };
    assert!(!core.over);
    almost_equal(core.ratio, 1.0);
    // Held as a node at 3.63 V against ground, within 5.63 uV
    // (signoff/holding_test.py).
    let nudged = supply_findings(&gf180, &[&nmos()], 3.63 + 4e-6, "").unwrap();
    assert!(!nudged[0].over);
    assert!(supply_findings(&gf180, &[&nmos()], 3.63 + 1e-5, "").unwrap()[0].over);
    assert_eq!(core.bound, ["V_GS", "V_GD", "V_GB", "V_DS"]);
    assert!(poly.unchecked.contains("1 kOhm/sq poly resistor"));
    assert_eq!((poly.limit_v, poly.over), (0.0, false));
    assert!(!mim.over);
    let pmos_classes = supply_findings(&gf180, &[&pmos()], 4.0, "").unwrap();
    assert_eq!(items(&pmos_classes), ["core: supply"]);
    assert!(pmos_classes[0].over);
}

/// sky130A's 5 V devices' models allow no forward bias: any beyond its
/// tolerance is infinitely over (signoff/holding_test.py); a figure that
/// the descriptor leaves out, nor why, is a VoltagesError.
#[test]
fn a_figure_of_0() {
    let zero = VoltageFigure {
        figure: Some(Figure::AtMost(Box::new(in_volts(0.0)))),
        ..Default::default()
    };
    let mut finding = VoltageFinding {
        volts: 0.01,
        ..Default::default()
    };
    held(&mut finding, &zero, "x", 0.01 - 2e-6, "").unwrap();
    assert_eq!((finding.over, finding.ratio), (true, f64::INFINITY));
    assert_eq!(
        voltages_error(held(&mut finding, &VoltageFigure::default(), "x", 0.0, "")),
        "the descriptor gives no figure of x, nor why"
    );
}

/// A quantity is the difference of two nodes' voltages, each converged to
/// the Op's reltol of itself and its vntol: a gate at 1.45 V over a drain
/// at -0.5 V, 1.95 V apart, is held within 1e-6 of 1.95 V and 2 uV,
/// 3.95 uV, so that 3 uV over sky130A's 1.95 V meets it and 5 uV doesn't.
#[test]
fn a_difference_is_held_within_both_nodes_tolerance() {
    let volts = [("d", -0.5), ("g", 1.45), ("s", 0.0), ("b", 0.0)];
    let series: Terminals = volts
        .iter()
        .map(|&(t, v)| (t.to_string(), vec![v]))
        .collect();
    let within = tolerances(&nmos(), &series, STATIC_RELTOL).unwrap();
    almost_equal(of(&within, "V_GD")[0], 3.95e-6);
    let sky130 = limits("sky130A");
    for (over, expected) in [(3e-6, false), (5e-6, true)] {
        let raised = volts.map(|(t, v)| (t, if t == "g" { 1.45 + over } else { v }));
        let states: Dict<At, Voltages> = [(at("s", "tt"), state(&[("M1", &raised)]))]
            .into_iter()
            .collect();
        let found =
            terminal_findings(&sky130, &[top(nmos())], &states, &dict(&SUPPLIES), "").unwrap();
        let gd = found
            .iter()
            .find(|f| f.quantity == "V_GD")
            .expect("a finding of V_GD");
        assert_eq!(gd.over, expected, "{over}");
    }
}

/// Part 2: the worst of each quantity at the DC states, the earliest where
/// two are as bad, each held to its figure, with the node that puts it
/// there; an unchecked one with its reason.
#[test]
fn the_worst_and_where() {
    let states: Dict<At, Voltages> = [
        (
            at("low", "tt"),
            state(&[("M1", &[("d", 1.0), ("g", 1.0), ("s", 0.0), ("b", 0.0)])]),
        ),
        (
            at("high", "tt"),
            state(&[("M1", &[("d", 1.0), ("g", 2.0), ("s", 0.0), ("b", 0.0)])]),
        ),
        (
            at("high", "ff"),
            state(&[("M1", &[("d", 0.0), ("g", 2.0), ("s", 0.0), ("b", 0.0)])]),
        ),
    ]
    .into_iter()
    .collect();
    let all = terminal_findings(
        &limits("sky130A"),
        &[top(nmos())],
        &states,
        &dict(&SUPPLIES),
        "",
    )
    .unwrap();
    let found = keyed(&all, |f| f.quantity.as_str());
    assert_eq!(
        found.keys().copied().collect::<Vec<_>>(),
        MOSFET.map(|(q, _)| q)
    );
    let gs = get(&found, "V_GS");
    assert_eq!(
        (
            gs.item.as_str(),
            gs.volts,
            gs.state.as_str(),
            gs.condition.as_str(),
            gs.over
        ),
        ("M1: V_GS", 2.0, "high", "tt", true)
    );
    almost_equal(gs.ratio, 2.0 / 1.95);
    // The gate, 0.2 V above the supply in both states where V_GS is
    // worst, puts it there; the drain to the source is within the
    // supplies, which no node leaves.
    let [cause] = &gs.causes[..] else {
        panic!("one cause, not {:?}", gs.causes);
    };
    assert_eq!((cause.node.as_str(), cause.volts), ("g", 2.0));
    almost_equal(cause.beyond_v, 0.2);
    let ds = get(&found, "V_DS");
    assert_eq!(
        (ds.state.as_str(), ds.condition.as_str(), ds.over),
        ("low", "tt", false)
    );
    assert!(ds.causes.is_empty());
    let gb = get(&found, "V_GB");
    assert_eq!(gb.unchecked, "SkyWater's ranges give none");
    assert_eq!((gb.ratio, gb.over), (0.0, false));
    assert_eq!(
        (gb.kind.as_str(), gb.device_class.as_str()),
        ("nmos", "core")
    );
}

/// A placed block's device is named by its instances, as the matching
/// test names a placed block's group: the path of its instances, "/"
/// between them, and ":", never the flat netlist's name, which keys its
/// voltages (voltages_test.py holds items.py's `device` to the same).
#[test]
fn a_placed_blocks_device_is_named_by_its_instances() {
    let device = in_x1_x3();
    let states: Dict<At, Voltages> = [(
        at("s", "tt"),
        state(&[(
            "XX1.XX3.M1",
            &[("d", 0.0), ("g", 1.0), ("s", 0.0), ("b", 0.0)],
        )]),
    )]
    .into_iter()
    .collect();
    let found =
        terminal_findings(&limits("sky130A"), &[device], &states, &dict(&SUPPLIES), "").unwrap();
    assert_eq!(found[0].item, "X1/X3/M1: V_GS");
    assert_eq!(found[0].device, "X1/X3/M1");
}

/// A DC state that gives no voltages of a device's terminals, a
/// VoltagesError.
#[test]
fn a_device_missing_from_a_state() {
    let states: Dict<At, Voltages> = [(at("low", "tt"), state(&[]))].into_iter().collect();
    assert_eq!(
        voltages_error(terminal_findings(
            &limits("sky130A"),
            &[top(nmos())],
            &states,
            &dict(&SUPPLIES),
            ""
        )),
        "low at tt gives no voltages of M1's terminals"
    );
}

/// A node by the outermost module that has it: a net of the block's own
/// module by its name, a port's among them; one inside a placed block that
/// no port carries out by the path of its instances; one that a port
/// carries out by the name that the module placing the block gives it.
/// Each device keyed by its name in the flat netlist, as
/// `operating_point.flat_devices` gives it, with its instances and its
/// name, held as voltages_test.py's dict of them, whatever the order.
#[test]
fn a_node_by_the_outermost_module_that_has_it() {
    let found: BTreeMap<(String, Vec<String>, String), BTreeMap<String, String>> =
        placed(&hierarchy())
            .unwrap()
            .into_iter()
            .map(|p| {
                (
                    (p.flat, p.instances, p.device.name),
                    p.nets.into_iter().collect(),
                )
            })
            .collect();
    let expected = |flat: &str, instances: &[&str], device: &str, nets: [&str; 4]| {
        (
            (flat.to_string(), names(instances), device.to_string()),
            ["d", "g", "s", "b"]
                .into_iter()
                .zip(nets)
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    assert_eq!(
        found,
        BTreeMap::from([
            expected("XX1.M4", &["X1"], "M4", ["out", "X1/m", "vss", "vss"]),
            expected(
                "XX1.XX3.M1",
                &["X1", "X3"],
                "M1",
                ["X1/X3/x", "in", "vss", "vss"]
            ),
            expected(
                "XX1.XX3.M2",
                &["X1", "X3"],
                "M2",
                ["X1/m", "X1/X3/x", "vss", "vss"]
            ),
        ])
    );
}

/// The terminals that put `quantity` where it is, at one time whose
/// terminals' voltages are `volts`, given in the quantity's order, first
/// then second, at a supply of 1.5 V (voltages_test.py's `_putting`).
fn putting<'a>(quantity: &str, volts: &[(&'a str, f64)], reltol: f64) -> BTreeSet<&'a str> {
    let series: Terminals = volts
        .iter()
        .map(|&(t, v)| (t.to_string(), vec![v]))
        .collect();
    let (first, second) = causing_terminals(quantity, &series, 1.5, reltol).unwrap();
    // `zip(pair, masks, strict=True)`.
    assert_eq!(volts.len(), 2, "{volts:?}");
    volts
        .iter()
        .zip([first, second])
        .filter(|(_, mask)| mask[0])
        .map(|(&(terminal, _), _)| terminal)
        .collect()
}

/// A case of `putting`: the terminals' voltages at a time, the quantity
/// of their difference, and the terminals that put it where it is.
type Putting<'a> = (&'a [(&'a str, f64)], &'a str, &'a [&'a str]);

/// Of the quantity's two terminals, each beyond 0 V and the supply, 1.5 V,
/// by more than its tolerance, and, where both are, as far as the other
/// within both's tolerances: the further alone where it is beyond them,
/// both where they are as far, none where neither is beyond the supplies;
/// a transient's 1 mV over the supply is within its tolerance, an Op's
/// isn't. At each time apart.
#[test]
fn the_terminals_beyond_the_supplies() {
    let cases: [Putting<'_>; 10] = [
        (&[("g", 1.75), ("s", 0.0)], "V_GS", &["g"]),
        (&[("g", 1.5), ("s", -0.25)], "V_GS", &["s"]),
        (&[("g", 1.75), ("s", -0.5)], "V_GS", &["s"]),
        (&[("g", 2.0), ("s", -0.25)], "V_GS", &["g"]),
        (&[("g", 1.75), ("s", -0.25)], "V_GS", &["g", "s"]),
        (&[("g", 1.75), ("s", -0.2505)], "V_GS", &["g", "s"]),
        (&[("b", 1.75), ("s", -0.25)], "forward V_SB", &["b", "s"]),
        (&[("d", 1.75), ("b", 0.0)], "reverse V_DB", &["d"]),
        (&[("g", 1.5), ("s", 0.0)], "V_GS", &[]),
        (&[("g", 1.5 + 1e-3), ("s", 0.0)], "V_GS", &[]),
    ];
    for (volts, quantity, expected) in cases {
        assert_eq!(
            putting(quantity, volts, TRANSIENT_RELTOL),
            expected.iter().copied().collect::<BTreeSet<_>>(),
            "{volts:?} {quantity}"
        );
    }
    assert_eq!(
        putting("V_GS", &[("g", 1.5 + 1e-3), ("s", 0.0)], STATIC_RELTOL),
        BTreeSet::from(["g"])
    );
    let volts: Terminals = [("g", vec![1.75, 1.5, 1.0]), ("s", vec![0.0, -0.25, 0.0])]
        .into_iter()
        .map(|(t, v)| (t.to_string(), v))
        .collect();
    assert_eq!(
        causing_terminals("V_GS", &volts, 1.5, TRANSIENT_RELTOL).unwrap(),
        (vec![true, false, false], vec![false, true, false])
    );
}

/// A finding names its node as `placed` names the device's nets: a drain
/// above the supply, on X1/X3's x, with how far above and its voltage,
/// below a gate at 0 V; none for the gate to the source, both at 0 V.
#[test]
fn a_placed_blocks_node() {
    let states: Dict<At, Voltages> = [(
        at("s", "tt"),
        state(&[(
            "XX1.XX3.M1",
            &[("d", 2.0), ("g", 0.0), ("s", 0.0), ("b", 0.0)],
        )]),
    )]
    .into_iter()
    .collect();
    let found = terminal_findings(
        &limits("gf180mcuD"),
        &[in_x1_x3()],
        &states,
        &dict(&SUPPLIES),
        "",
    )
    .unwrap();
    let [gs, gd, ..] = &found[..] else {
        panic!("two findings at least, not {found:?}");
    };
    assert!(gs.causes.is_empty());
    let [cause] = &gd.causes[..] else {
        panic!("one cause, not {:?}", gd.causes);
    };
    assert_eq!(
        (gd.item.as_str(), cause.node.as_str(), cause.volts),
        ("X1/X3/M1: V_GD", "X1/X3/x", 2.0)
    );
    almost_equal(cause.beyond_v, 0.2);
}

/// Where two activities put a quantity as far, within its tolerance, each
/// by another node, the finding keeps both, each with the most that it
/// stood beyond its rail where the quantity is that bad, and chooses
/// neither: the gate to the drain at 2.1 V, the drain 0.3 V above the
/// supply in one activity, the gate 0.3 V below ground and a picovolt more
/// in its mirror image, the worst; a third activity, the gate further below
/// ground but the quantity far from its worst, moves nothing.
#[test]
fn mirror_images_keep_both_nodes() {
    let times = [0.0, 1e-9];
    let zeros = [0.0; 2];
    let period = |gate: &[f64], drain: &[f64]| m1_period(&times, drain, gate, &zeros, &zeros);
    let periods = part(
        vec![],
        vec![
            (at("positive", "tt"), period(&[0.0, 0.0], &[1.8, 2.1])),
            (
                at("negative", "tt"),
                period(&[0.0, -0.3 - 1e-12], &[1.8, 1.8]),
            ),
            (at("idle", "tt"), period(&[0.0, -0.5], &[0.0, 0.5])),
        ],
    );
    let found = transients(
        &limits("sky130A"),
        &[top(nmos())],
        &periods,
        &dict(&SUPPLIES),
        "",
    )
    .unwrap();
    let gd = found
        .iter()
        .find(|f| f.quantity == "V_GD")
        .expect("a finding of V_GD");
    assert_eq!(gd.state, "negative");
    let [drain, gate] = &gd.causes[..] else {
        panic!("two causes, not {:?}", gd.causes);
    };
    assert_eq!((drain.node.as_str(), gate.node.as_str()), ("d", "g"));
    almost_equal(drain.beyond_v, 0.3);
    almost_equal(gate.beyond_v, 0.3);
    almost_equal(drain.volts, 2.1);
    almost_equal(gate.volts, -0.3);
}

/// Part 3: the worst of each quantity over every time of every activity at
/// every condition, the earliest where several are as bad, and how far
/// into its period, held to the figure that holds it at DC; and the longest
/// time past its figure in a period, which needn't be where it is worst:
/// the gate is past 1.95 V for as long at ff as at tt, the earlier kept.
/// The gate's worst is 2 ns into its period, held to within 1e-18 s, where
/// voltages_test.py held it almost equal to 1e-9, to 7 places, which no
/// time of a nanosecond's period fails.
#[test]
fn the_worst_time_and_where() {
    let times = period_of_4ns();
    let zeros = [0.0; 9];
    let period = |gate: &[f64], drain: &[f64]| m1_period(&times, drain, gate, &zeros, &zeros);
    let rising = [0.0, 0.0, 1.0, 1.9, 2.1, 1.95, 1.95, 1.0, 0.0];
    let mut falling = [1.0; 9];
    falling[8] = 2.0;
    let periods = part(
        vec![],
        vec![
            (at("rising", "tt"), period(&rising, &[1.8; 9])),
            (at("rising", "ff"), period(&rising, &[1.8; 9])),
            (at("falling", "tt"), period(&[0.5; 9], &falling)),
        ],
    );
    let all = transients(
        &limits("sky130A"),
        &[top(nmos())],
        &periods,
        &dict(&SUPPLIES),
        "",
    )
    .unwrap();
    let found = keyed(&all, |f| f.quantity.as_str());
    assert_eq!(
        found.keys().copied().collect::<Vec<_>>(),
        MOSFET.map(|(q, _)| q)
    );
    let gs = get(&found, "V_GS");
    assert_eq!(
        (
            gs.item.as_str(),
            gs.volts,
            gs.state.as_str(),
            gs.condition.as_str(),
            gs.over
        ),
        ("M1: V_GS", 2.1, "rising", "tt", true)
    );
    let worst = gs.time_s.expect("a time");
    assert!((worst - 2e-9).abs() < 1e-18, "{worst}");
    almost_equal(gs.ratio, 2.1 / 1.95);
    let causes = |f: &VoltageFinding| -> Vec<(String, f64)> {
        f.causes.iter().map(|c| (c.node.clone(), c.volts)).collect()
    };
    assert_eq!(causes(gs), [("g".to_string(), 2.1)]);
    let ds = get(&found, "V_DS");
    assert_eq!(
        (ds.volts, ds.state.as_str(), ds.over),
        (2.0, "falling", true)
    );
    same_time(ds.time_s.expect("a time"), 4e-9);
    assert_eq!(causes(ds), [("d".to_string(), 2.0)]);
    assert_eq!(get(&found, "V_GB").unchecked, "SkyWater's ranges give none");
    let past = gs.past.as_option().expect("a time past");
    assert_eq!(
        (past.state.as_str(), past.condition.as_str()),
        ("rising", "tt")
    );
    assert!(past.seconds > 0.5e-9, "{}", past.seconds);
    almost_equal(past.fraction, past.seconds / 4e-9);
    let past = ds.past.as_option().expect("a time past");
    assert_eq!(
        (past.state.as_str(), past.condition.as_str()),
        ("falling", "tt")
    );
    assert!(get(&found, "V_GD").past.as_option().is_none());
}

/// A transient converges each node to its own reltol, 1e-3, not the Op's:
/// a gate 1.9 mV over sky130A's 1.95 V, against a source at 0, meets it,
/// within 1e-3 of 1.95 V and 2 uV, 1.952 mV; 2.1 mV over doesn't.
#[test]
fn a_time_is_held_within_the_transients_tolerance() {
    let times = period_of_4ns();
    let zeros = [0.0; 9];
    for (over, expected) in [(1.9e-3, false), (2.1e-3, true)] {
        let mut gate = [0.0; 9];
        gate[4] = 1.95 + over;
        let periods = part(
            vec![],
            vec![(
                at("rising", "tt"),
                m1_period(&times, &zeros, &gate, &zeros, &zeros),
            )],
        );
        let found = transients(
            &limits("sky130A"),
            &[top(nmos())],
            &periods,
            &dict(&SUPPLIES),
            "",
        )
        .unwrap();
        assert_eq!(found[0].over, expected, "{over}");
    }
}

/// A quantity is over its figure where it is beyond it by more than its
/// tolerance at any time: a drain 1.9535 V over a source at 1 V meets
/// sky130A's 1.95 V within its 3.96 mV, and 1.9525 V over a source at 0,
/// lower, is beyond its 1.95 mV; the worst reported is the first.
#[test]
fn over_at_any_time_not_only_the_worsts() {
    let periods = part(
        vec![],
        vec![(
            at("rising", "tt"),
            m1_period(
                &[0.0, 1e-9],
                &[2.9535, 1.9525],
                &[0.0, 0.0],
                &[1.0, 0.0],
                &[0.0, 0.0],
            ),
        )],
    );
    let found = transients(
        &limits("sky130A"),
        &[top(nmos())],
        &periods,
        &dict(&SUPPLIES),
        "",
    )
    .unwrap();
    let ds = found
        .iter()
        .find(|f| f.quantity == "V_DS")
        .expect("a finding of V_DS");
    almost_equal(ds.volts, 1.9535);
    assert_eq!(ds.time_s, Some(0.0));
    assert!(ds.over);
}

/// A period that gives no voltages of a device's terminals, a
/// VoltagesError.
#[test]
fn a_device_missing_from_a_period() {
    let periods = part(
        vec![],
        vec![(at("rising", "tt"), cycled(&period_of_4ns(), &[]))],
    );
    assert_eq!(
        voltages_error(transients(
            &limits("sky130A"),
            &[top(nmos())],
            &periods,
            &dict(&SUPPLIES),
            ""
        )),
        "rising at tt gives no voltages of M1's terminals"
    );
}

/// Parts 1 to 3 at once (`measure_devices`): the use's highest supply
/// against the PDK's own figures alone, and the terminals at the DC states
/// and over the periods against the figures given, here the PDK's with its
/// gate to body filled; none of either where the readings give none.
#[test]
fn the_three_parts() {
    let own = limits("sky130A");
    let mut filled = own.clone();
    let mut cores: Vec<_> = filled
        .mosfets
        .iter_mut()
        .filter(|m| m.device_class == "core")
        .collect();
    let [core] = &mut cores[..] else {
        panic!("one core class");
    };
    core.nmos
        .as_option_mut()
        .expect("the core class's NMOS")
        .gate_body = MessageField::some(VoltageFigure {
        figure: Some(Figure::AtMost(Box::new(in_volts(1.95)))),
        ..Default::default()
    });
    let high = dc_state(&[("M1", &[("d", 1.0), ("g", 2.0), ("s", 0.0), ("b", 0.0)])]);
    let rising = m1_period(
        &[0.0, 1e-9],
        &[0.0, 1.8],
        &[2.1, 0.0],
        &[0.0, 0.0],
        &[0.0, 0.0],
    );
    let states = part(vec![(at("high", "tt"), high.clone())], vec![]);
    let periods = part(vec![], vec![(at("rising", "tt"), rising.clone())]);
    let both = part(
        vec![(at("high", "tt"), high)],
        vec![(at("rising", "tt"), rising)],
    );
    let devices = [top(nmos())];
    let supplies = dict(&SUPPLIES);
    let found = measure_devices(
        &own,
        &filled,
        &devices,
        || -> Result<_, Fault> { Ok(read_part(&both)) },
        1.98,
        &supplies,
        "a source",
    )
    .unwrap();
    assert_eq!(
        found.supplies,
        supply_findings(&own, &[&nmos()], 1.98, "a source").unwrap()
    );
    assert_eq!(
        found.terminals,
        terminal_findings(
            &filled,
            &devices,
            &read_part(&states).0.states,
            &supplies,
            "a source"
        )
        .unwrap()
    );
    assert_eq!(
        found.transients,
        transients(&filled, &devices, &periods, &supplies, "a source").unwrap()
    );
    let gate_body: Vec<&VoltageFinding> = found
        .terminals
        .iter()
        .filter(|f| f.quantity == "V_GB")
        .collect();
    let [gate_body] = &gate_body[..] else {
        panic!("one finding of V_GB, not {gate_body:?}");
    };
    assert_eq!(
        (gate_body.unchecked.as_str(), gate_body.limit_v),
        ("", 1.95)
    );
    assert!(!found.transients.is_empty());
    let empty = part(vec![], vec![]);
    let none = measure_devices(
        &own,
        &filled,
        &devices,
        || -> Result<_, Fault> { Ok(read_part(&empty)) },
        1.98,
        &supplies,
        "",
    )
    .unwrap();
    assert!(none.terminals.is_empty() && none.transients.is_empty());
    assert_eq!(
        none.supplies,
        supply_findings(&own, &[&nmos()], 1.98, "").unwrap()
    );
}

/// A class without figures fails part 1, which needs no reading, before the
/// readings are asked for.
#[test]
fn the_supply_is_held_before_anything_is_read() {
    let gf180 = limits("gf180mcuD");
    let unread = || -> Result<(VoltageReadings, Unfetched), Fault> { panic!("read") };
    assert_eq!(
        voltages_error(measure_devices(
            &gf180,
            &gf180,
            &[top(mosfet(Polarity::NMOS, "native"))],
            unread,
            1.98,
            &dict(&SUPPLIES),
            ""
        )),
        "the descriptor gives no voltage figures of class native (signoff.voltages)"
    );
}

/// A gate on gf180mcuD's rail at 1.1 of the supply, 3.63 V, the figure
/// itself, stays within it for as long as the rail lasts, and is past it
/// only where a kick puts it beyond its tolerance, on either side of 3.8 V,
/// linear between the times to 3.63 V, which is within it: the time past
/// holds a time to the figure as `over` does. Within its figure, a quantity
/// has no time past it.
#[test]
fn a_value_at_its_figure_within_its_tolerance_isnt_past_it() {
    let times = period_of_4ns();
    let zeros = [0.0; 9];
    let gate = [0.0, 3.63, 3.63, 3.8, 3.63, 3.63, 3.63, 0.0, 0.0];
    let periods = part(
        vec![],
        vec![(
            at("cycling", "ss"),
            m1_period(&times, &zeros, &gate, &zeros, &zeros),
        )],
    );
    let all = transients(
        &limits("gf180mcuD"),
        &[top(nmos())],
        &periods,
        &dict(&[("ss", 3.63)]),
        "",
    )
    .unwrap();
    let found = keyed(&all, |f| f.quantity.as_str());
    let gs = get(&found, "V_GS");
    assert!(gs.over);
    let excess = 3.8 - (TRANSIENT_RELTOL * 3.8 + 2.0 * 1e-6) - 3.63;
    let rising = excess / (excess + TRANSIENT_RELTOL * 3.63 + 2e-6);
    let past = gs.past.as_option().expect("a time past");
    let expected = 2.0 * 0.5e-9 * rising;
    assert!(
        (past.seconds - expected).abs() <= 1e-15,
        "{} != {expected} within 1e-15",
        past.seconds
    );
    almost_equal(past.fraction, past.seconds / 4e-9);
    assert_eq!(
        (past.state.as_str(), past.condition.as_str()),
        ("cycling", "ss")
    );
    let ds = get(&found, "V_DS");
    assert!(!ds.over);
    assert!(ds.past.as_option().is_none());
}

/// A block without a spec, of gf180mcuD's figures filled from Ledare's
/// estimates: unchecked, and the report keeps every estimate's words,
/// each by its figure and its field, holding nothing, so that a stale
/// decline or override has a scope.
#[test]
fn unmeasured_report_keeps_estimate_quantity_and_class_metadata() {
    let answers = answers();
    let report = of_no_spec(
        &inverter(),
        &descriptor("gf180mcuD"),
        Some(&filled(&answers)),
    );
    assert!(!report.unchecked.is_empty());
    assert!(!report.estimated.is_empty());
    assert!(
        report
            .estimated
            .iter()
            .all(|e| !e.field.is_empty() && !e.figure.is_empty() && e.held == 0),
        "{:?}",
        report.estimated
    );
}

/// Nothing is at risk of a block without a device, without a spec: the
/// check reads nothing, and reports no reason that it has nothing to read;
/// a descriptor that gives no figures is its error all the same.
/// voltages_test.py holds a block without a device of the inverter's spec.
#[test]
fn a_block_without_a_device_reads_nothing() {
    let bare = Package {
        top: "t".to_string(),
        modules: vec![module("t", Netlist::default())],
        ..Default::default()
    };
    let gf180 = descriptor("gf180mcuD");
    let report = of_no_spec(&bare, &gf180, None);
    assert_eq!(
        (
            report.device_count,
            report.unchecked.as_str(),
            report.error.as_str()
        ),
        (0, "", "")
    );
    assert!(report.supplies.is_empty() && report.terminals.is_empty());
    // Its voltages cleared, as `Clear()` leaves them.
    let mut unset = gf180;
    unset
        .signoff
        .as_option_mut()
        .expect("gf180mcuD's answers")
        .voltages = MessageField::some(VoltagesAnswer::default());
    let report = of_no_spec(&bare, &unset, None);
    assert!(
        report.error.contains("signoff.voltages) is unanswered"),
        "{}",
        report.error
    );
}

/// Figures that hold only fields that the schema lacks, a newer one's, are
/// empty, as `ListFields()` found them, which the report gives as its
/// error.
#[test]
fn figures_of_unknown_fields_alone_are_empty() {
    use buffa::Message;
    // Field 100, varint 1.
    let limits = VoltageFigures::decode_from_slice(&[0xa0, 0x06, 0x01]).unwrap();
    // No field that the schema has, as `ListFields()` lists none.
    assert_eq!(
        VoltageFigures {
            __buffa_unknown_fields: Default::default(),
            ..limits.clone()
        },
        VoltageFigures::default()
    );
    let mut bare = descriptor("gf180mcuD");
    bare.signoff
        .as_option_mut()
        .and_then(|s| s.voltages.as_option_mut())
        .expect("gf180mcuD's voltage figures")
        .answer = Some(Answer::Limits(Box::new(limits)));
    let (package, message) = poolless();
    let report = measured_of_file(&package, &bare, &message).unwrap();
    assert_eq!(
        report.error,
        "gf180mcuD's voltages (signoff.voltages) has empty figures; this reader requires figures"
    );
}

/// A package whose top module places two of the next, `levels` deep, the
/// last of which holds `device`: 2**levels of it in all
/// (voltages_test.py's `_doubling`).
fn doubling(levels: usize, device: Device) -> Package {
    let mut modules: Vec<Module> = (0..levels)
        .map(|rank| {
            module(
                &format!("level{rank}"),
                Netlist {
                    instances: ["X1", "X2"]
                        .map(|name| instance(name, &format!("level{}", rank + 1), &[]))
                        .to_vec(),
                    ..Default::default()
                },
            )
        })
        .collect();
    modules.push(module(
        &format!("level{levels}"),
        Netlist {
            devices: vec![device],
            ..Default::default()
        },
    ));
    Package {
        top: "level0".to_string(),
        modules,
        ..Default::default()
    }
}

/// A hierarchy that places 2**31 devices, by 31 levels of two instances
/// each, is refused as protobuf refused the count, a ValueError, counted
/// without walking each instance.
#[test]
fn a_count_past_int32() {
    let refused = measured_of_file(
        &doubling(31, nmos()),
        &descriptor("gf180mcuD"),
        &PoolReadings::default(),
    );
    match refused {
        Err(Fault::Raised(raised)) => assert_eq!(
            raised,
            Raised::new(Class::ValueError, "Value out of range: 2147483648")
        ),
        other => panic!("a ValueError, not {other:?}"),
    }
}

/// Where the crate reads late what the Python read: the devices counted
/// before an estimate's words are read, a placed module that the circuit
/// lacks the count's KeyError, though each fill's record is refused, as
/// the binding raises check_estimates.py's `Fill.record`'s KeyError of a
/// firmness that Ledare doesn't know (voltages_test.py's `_unworded`); and,
/// of readings built in process, the block under test read before the
/// pool, so that readings that have none, until the pool is read, are a
/// ValueError, with the pool unread. That an estimate's words are read
/// whatever the check measures, through the binding's callback, is
/// voltages_test.py's.
#[test]
fn late_reads_where_the_python_read() {
    let gf180 = descriptor("gf180mcuD");
    let answers = answers();
    let filled = filled(&answers);
    let (package, message) = poolless();
    let mut lost = package.clone();
    let Some(Body::Netlist(netlist)) = &mut lost.modules[0].body else {
        panic!("the top module's netlist");
    };
    netlist.instances.push(instance("X1", "lost", &[]));
    let file = &message;
    let late = Late {
        pool: || -> Result<_, Fault<String>> {
            let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault<String>> {
                Ok(signoff_readings::device(
                    file,
                    &signoff_readings::Plots::none(),
                    reading,
                    device,
                )?)
            };
            Ok((PoolPart::of(file), fetch))
        },
        dut: || -> Result<Cow<'_, Package>, Fault<String>> {
            Ok(Cow::Borrowed(Readings(file).dut()?))
        },
        record: |_: usize| -> Result<EstimatedFigure, Fault<String>> {
            Err(Fault::Pool("KeyError(32000)".to_string()))
        },
    };
    match measure_target(&lost, &gf180, file, late, "//t:b", Some(&filled)) {
        Err(Fault::Raised(raised)) => assert_eq!(raised, Raised::key("lost")),
        other => panic!("a KeyError, not {other:?}"),
    }
    // Readings built in process, which hold no part of the pool until it's
    // read, nor a block under test, which reading the pool gives them; as
    // voltages.py gives them to the crate: without it (`head_of`).
    let message = RefCell::new(PoolReadings {
        read: false,
        dut: MessageField::none(),
        ..message
    });
    let head = {
        let found = message.borrow();
        PoolReadings {
            spec: found.spec,
            declared: found.declared.clone(),
            r#use: found.r#use.clone(),
            ..Default::default()
        }
    };
    let reads = Cell::new(0);
    let late = Late {
        pool: || -> Result<_, Fault> {
            reads.set(reads.get() + 1);
            message.borrow_mut().dut = MessageField::some(package.clone());
            let part = PoolPart {
                file: false,
                ..PoolPart::of(&PoolReadings {
                    read: true,
                    ..Default::default()
                })
            };
            Ok((part, held_only))
        },
        dut: || -> Result<Cow<'_, Package>, Fault> {
            Ok(Cow::Owned(Readings(&message.borrow()).dut()?.clone()))
        },
        record: |_: usize| -> Result<EstimatedFigure, Fault> {
            unreachable!("no fill without figures filled")
        },
    };
    match measure_target(&package, &gf180, &head, late, "//t:b", None) {
        Err(Fault::Raised(raised)) => assert_eq!(
            raised,
            Raised::new(Class::ValueError, "the readings have no block under test")
        ),
        other => panic!("a ValueError, not {other:?}"),
    }
    assert_eq!(reads.get(), 0);
}

/// A quantity that no device has raises the KeyError that the Python's
/// lookup raised, of the quantity.
#[test]
fn a_quantity_of_no_device() {
    for quantity in ["supply", "unknown"] {
        match causing_terminals(quantity, &Dict::new(), 3.3, 1e-3) {
            Err(Fault::Raised(raised)) => assert_eq!(raised, Raised::key(quantity)),
            other => panic!("a KeyError, not {other:?}"),
        }
    }
}

/// A figure in amperes raises the QuantityError of its unit after its
/// source is recorded on the finding, as the Python's did.
#[test]
fn held_records_its_source_before_it_raises() {
    let mut found = VoltageFinding::default();
    let figure = VoltageFigure {
        figure: Some(Figure::AtMost(Box::new(Quantity {
            value: Some(1.0),
            unit: Some("A".to_string()),
            ..Default::default()
        }))),
        source: "origin".to_string(),
        ..Default::default()
    };
    match held(&mut found, &figure, "gate", 0.0, "") {
        Err(Fault::Raised(raised)) => assert_eq!(raised.class, Class::QuantityError),
        other => panic!("a QuantityError, not {other:?}"),
    }
    assert_eq!(found.sources, ["origin"]);
}

/// A block placed 1,100 deep, with no cycle, measures its devices, where
/// the Python raised a RecursionError: a departure that no circuit nests so
/// deep for.
#[test]
fn a_hierarchy_deeper_than_pythons_recursion() {
    let mut modules: Vec<Module> = (0..1100)
        .map(|i| {
            module(
                &format!("m{i}"),
                Netlist {
                    instances: vec![instance("i", &format!("m{}", i + 1), &[])],
                    ..Default::default()
                },
            )
        })
        .collect();
    modules.push(module(
        "m1100",
        Netlist {
            devices: vec![nmos()],
            ..Default::default()
        },
    ));
    let package = Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    };
    let found = placed(&package).unwrap();
    let [found] = &found[..] else {
        panic!("one device, not {}", found.len());
    };
    assert_eq!(found.instances, vec!["i"; 1100]);
}

/// A gate's waveform of two NaNs of other payloads, of which a period's
/// time past its figure keeps one, is the report that the Python wrote,
/// of 9, 8,191 and 8,193 samples, about the bounds of NumPy's orders: the
/// seconds of NumPy's sum, its bits as voltages.py's Python, of NumPy
/// 1.26.4, computed them (voltages_test.py's `_base_time_past`) where
/// NumPy's sum keeps the NaN that the crate keeps, of its AVX2 and AVX-512
/// code (ledare/signoff/numpy_test.py), pinned here.
#[test]
fn a_report_of_two_nans() {
    for (n, bits) in [
        (9, 0x7ff8_0000_0000_0123_u64),
        (8191, 0x7ff8_0000_0000_0123),
        (8193, 0x7ff8_0000_0000_0123),
    ] {
        let times: Vec<f64> = (0..n).map(|k| k as f64).collect();
        let mut gate = vec![4.0; n];
        for k in (1..n).step_by(2) {
            gate[k] = 0.0;
        }
        for k in (0..n).step_by(3) {
            gate[k] = -0.0;
        }
        gate[1] = f64::from_bits(0x7ff8_0000_0000_0123);
        gate[n - 2] = f64::from_bits(0xfff8_0000_0000_0456);
        let (package, mut message) = poolless();
        add_period(&mut message, "poisoned", &times, &gate);
        add_period(&mut message, "clean", &times, &vec![4.0; n]);
        let report = measured_of_file(&package, &descriptor("gf180mcuD"), &message).unwrap();
        let gs: Vec<&VoltageFinding> = report
            .transients
            .iter()
            .filter(|f| f.quantity == "V_GS")
            .collect();
        let [gs] = &gs[..] else {
            panic!("one finding of V_GS, not {gs:?}");
        };
        let seconds = gs.past.as_option().expect("a time past").seconds;
        assert_eq!(seconds.to_bits(), bits, "{n}");
        assert!(seconds.is_nan(), "{n}");
    }
}

/// Child-owned `terminals` and `transients` record level-1 `instance`, `field`,
/// `child`, `local_device`, `local_item`, `beyond_v` when over, and per-cause
/// `local_causes` (`node` + `on_port` for internal vs port nets), while
/// class-level `supplies` NEVER gets a child holder.
#[test]
fn child_holders_local_nodes_and_supplies_without_holder() {
    use circuit_rust_proto::ledare::Port;

    let mut leaf = module(
        "leaf",
        Netlist {
            devices: vec![nmos()],
            ..Default::default()
        },
    );
    leaf.ports = vec![
        Port {
            name: "g".to_string(),
            ..Default::default()
        },
        Port {
            name: "s".to_string(),
            ..Default::default()
        },
        Port {
            name: "b".to_string(),
            ..Default::default()
        },
    ];
    let mut mid = module(
        "mid",
        Netlist {
            instances: vec![instance(
                "X3",
                "leaf",
                &[("g", "inp"), ("s", "vss"), ("b", "vss")],
            )],
            ..Default::default()
        },
    );
    mid.ports = vec![
        Port {
            name: "inp".to_string(),
            ..Default::default()
        },
        Port {
            name: "vss".to_string(),
            ..Default::default()
        },
    ];
    let top = module(
        "top",
        Netlist {
            devices: vec![Device {
                name: "M0".to_string(),
                ..nmos()
            }],
            instances: vec![instance(
                "X1",
                "mid",
                &[("inp", "parent_in"), ("vss", "gnd")],
            )],
            ..Default::default()
        },
    );
    let package = Package {
        top: "top".to_string(),
        modules: vec![top, mid, leaf],
        ..Default::default()
    };
    let (_, mut message) = poolless();
    message.dut = buffa::MessageField::some(package.clone());
    message
        .children
        .insert("X1".to_string(), "//t:mid_block".to_string());
    message
        .child_fields
        .insert("X1".to_string(), "stage".to_string());
    let condition = message.r#use.conditions[0].described.clone();
    // Drive both an internal net (`X1/X3/d` -> local `X3/d`, on_port=false) and
    // a port net (`parent_in` -> local `inp`, on_port=true) past the 3.3 V supply
    // and past the 3.63 V PDK DC limit so both causes and `beyond_v` appear.
    message.voltages.push(Reading {
        state: "held".to_string(),
        condition: condition.clone(),
        measured: Some(
            readings_rust_proto::ledare::pool_readings::reading::Measured::Held(Box::new(Held {
                devices: vec![
                    HeldDevice {
                        name: "M0".to_string(),
                        terminals: names(&["d", "g", "s", "b"]),
                        values: vec![0.0, 0.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    HeldDevice {
                        name: "XX1.XX3.M1".to_string(),
                        terminals: names(&["d", "g", "s", "b"]),
                        values: vec![4.5, 4.2, 0.0, 0.0],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })),
        ),
        ..Default::default()
    });
    let report = measured_of_file(&package, &descriptor("gf180mcuD"), &message).unwrap();
    // Supplies NEVER get a child holder.
    assert!(!report.supplies.is_empty());
    for supply in &report.supplies {
        assert_eq!(supply.instance, "");
        assert_eq!(supply.field, "");
        assert_eq!(supply.child, "");
        assert_eq!(supply.local_device, "");
        assert_eq!(supply.local_item, "");
        assert_eq!(supply.beyond_v, 0.0);
    }
    // Top-cell device M0 has no child holder.
    let m0_gs = report
        .terminals
        .iter()
        .find(|f| f.item == "M0: V_GS")
        .expect("M0: V_GS");
    assert_eq!(m0_gs.instance, "");
    assert_eq!(m0_gs.local_device, "");
    assert_eq!(m0_gs.local_item, "");
    // Child device X1/X3/M1 V_GS: cause is port net `parent_in` -> local `inp`, on_port=true.
    let x_gs = report
        .terminals
        .iter()
        .find(|f| f.item == "X1/X3/M1: V_GS")
        .expect("X1/X3/M1: V_GS");
    assert_eq!(x_gs.instance, "X1");
    assert_eq!(x_gs.field, "stage");
    assert_eq!(x_gs.child, "//t:mid_block");
    assert_eq!(x_gs.local_device, "X3/M1");
    assert_eq!(x_gs.local_item, "X3/M1: V_GS");
    assert!(x_gs.over);
    assert!(x_gs.beyond_v > 0.0, "over DC PDK finding keeps beyond_v");
    assert_eq!(x_gs.causes.len(), 1);
    assert_eq!(x_gs.causes[0].node, "parent_in");
    assert_eq!(x_gs.causes[0].local_causes.len(), 1);
    assert_eq!(x_gs.causes[0].local_causes[0].node, "inp");
    assert!(x_gs.causes[0].local_causes[0].on_port);
    // Child device X1/X3/M1 V_DS: cause is internal net `X1/X3/d` -> local `X3/d`, on_port=false.
    let x_ds = report
        .terminals
        .iter()
        .find(|f| f.item == "X1/X3/M1: V_DS")
        .expect("X1/X3/M1: V_DS");
    assert!(x_ds.over);
    assert!(x_ds.beyond_v > 0.0);
    assert_eq!(x_ds.causes.len(), 1);
    assert_eq!(x_ds.causes[0].node, "X1/X3/d");
    assert_eq!(x_ds.causes[0].local_causes.len(), 1);
    assert_eq!(x_ds.causes[0].local_causes[0].node, "X3/d");
    assert!(!x_ds.causes[0].local_causes[0].on_port);
}

/// When the parent shorts two distinct child ports onto one parent net and both
/// terminals contribute to a finding's cause, `VoltageCause.node` stays a single
/// legacy parent entry while `local_causes` preserves both child port identities.
#[test]
fn shorted_child_ports_preserve_both_local_causes_on_shared_parent_net() {
    use circuit_rust_proto::ledare::Port;

    let mut child = module(
        "child",
        Netlist {
            devices: vec![nmos()],
            ..Default::default()
        },
    );
    child.ports = vec![
        Port {
            name: "g".to_string(),
            ..Default::default()
        },
        Port {
            name: "d".to_string(),
            ..Default::default()
        },
        Port {
            name: "s".to_string(),
            ..Default::default()
        },
        Port {
            name: "b".to_string(),
            ..Default::default()
        },
    ];
    let top = module(
        "top",
        Netlist {
            instances: vec![instance(
                "X1",
                "child",
                &[("g", "shared"), ("d", "shared"), ("s", "vss"), ("b", "vss")],
            )],
            ..Default::default()
        },
    );
    let package = Package {
        top: "top".to_string(),
        modules: vec![top, child],
        ..Default::default()
    };
    let (_, mut message) = poolless();
    message.dut = buffa::MessageField::some(package.clone());
    message
        .children
        .insert("X1".to_string(), "//t:child_block".to_string());
    message
        .child_fields
        .insert("X1".to_string(), "stage".to_string());
    let condition = message.r#use.conditions[0].described.clone();
    // Drive the shorted `shared` node (both `g` and `d`) above the 3.3 V rail:
    // both child ports `d` and `g` cause on `X1/M1: V_GD` under parent `shared`.
    message.voltages.push(Reading {
        state: "held".to_string(),
        condition,
        measured: Some(
            readings_rust_proto::ledare::pool_readings::reading::Measured::Held(Box::new(Held {
                devices: vec![HeldDevice {
                    name: "XX1.M1".to_string(),
                    terminals: names(&["d", "g", "s", "b"]),
                    values: vec![4.2, 4.2, 0.0, 0.0],
                    ..Default::default()
                }],
                ..Default::default()
            })),
        ),
        ..Default::default()
    });
    let report = measured_of_file(&package, &descriptor("gf180mcuD"), &message).unwrap();
    let gd = report
        .terminals
        .iter()
        .find(|f| f.item == "X1/M1: V_GD")
        .expect("X1/M1: V_GD");
    assert_eq!(gd.causes.len(), 1);
    let cause = &gd.causes[0];
    assert_eq!(cause.node, "shared");
    let local_nodes: Vec<(&str, bool)> = cause
        .local_causes
        .iter()
        .map(|lc| (lc.node.as_str(), lc.on_port))
        .collect();
    assert_eq!(local_nodes, vec![("d", true), ("g", true)]);
    for lc in &cause.local_causes {
        assert!((lc.volts - 4.2).abs() < 1e-12);
        assert!((lc.beyond_v - 0.9).abs() < 1e-12);
    }
}

/// Every voltage quantity emitted by this producer matches the shared
/// vocabulary in `signoff_checks::item_keys::VOLTAGE_QUANTITIES` so exceptions
/// validation cannot drift behind newly added device quantities (like `V_AC`).
#[test]
fn emitted_quantities_match_shared_vocabulary() {
    let produced: Vec<&str> = MOSFET
        .iter()
        .chain(PASSIVE.iter())
        .chain(DIODE.iter())
        .map(|&(quantity, _)| quantity)
        .chain(std::iter::once(SUPPLY))
        .collect();
    assert_eq!(
        produced.as_slice(),
        signoff_checks::item_keys::VOLTAGE_QUANTITIES
    );
}

/// A device of an extraction is held by its worst unit, at a DC state and over
/// a period, under its own name, the node that puts it there named in the
/// schematic's terms; and a unit that the readings lack is refused by the
/// device's name.
#[test]
fn a_device_of_several_units_is_held_by_its_worst() {
    let units = names(&["M1#X0", "M1#X1"]);
    let devices = signoff_devices::with_units(vec![top(nmos())], units.iter());
    let low = [("d", 1.0), ("g", 1.0), ("s", 0.0), ("b", 0.0)];
    let high = [("d", 1.0), ("g", 2.0), ("s", 0.0), ("b", 0.0)];
    let states = |volts: &[(&str, &[(&str, f64)])]| -> Dict<At, Voltages> {
        [(at("held", "tt"), state(volts))].into_iter().collect()
    };
    let of = |states: &Dict<At, Voltages>| {
        terminal_findings(&limits("sky130A"), &devices, states, &dict(&SUPPLIES), "")
    };
    for each in [[low, high], [high, low]] {
        let all = of(&states(&[("M1#X0", &each[0]), ("M1#X1", &each[1])])).unwrap();
        assert_eq!(all.len(), MOSFET.len());
        let found = keyed(&all, |f| f.quantity.as_str());
        let gs = get(&found, "V_GS");
        assert_eq!(
            (gs.item.as_str(), gs.volts, gs.over),
            ("M1: V_GS", 2.0, true)
        );
        assert_eq!(gs.device, "M1");
        assert_eq!(gs.causes[0].node, "g");
    }
    let missing = voltages_error(of(&states(&[("M1#X0", &low)])));
    assert!(
        missing.starts_with("held at tt gives no voltages of M1"),
        "{missing}"
    );

    let times = period_of_4ns();
    let (zeros, high) = ([0.0; 9], [1.0; 9]);
    let mut kicked = high;
    kicked[4] = 2.1;
    let waves = |gate| {
        [
            ("d", &high[..]),
            ("g", gate),
            ("s", &zeros[..]),
            ("b", &zeros[..]),
        ]
    };
    let period = part(
        vec![],
        vec![(
            at("swing", "tt"),
            cycled(
                &times,
                &[("M1#X0", &waves(&high[..])), ("M1#X1", &waves(&kicked[..]))],
            ),
        )],
    );
    let all = transients(&limits("sky130A"), &devices, &period, &dict(&SUPPLIES), "").unwrap();
    let found = keyed(&all, |f| f.quantity.as_str());
    let gs = get(&found, "V_GS");
    assert_eq!(
        (gs.item.as_str(), gs.volts, gs.over),
        ("M1: V_GS", 2.1, true)
    );
}
