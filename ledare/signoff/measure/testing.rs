// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's tests' fixtures: circuits built as operating_point_test.py's
//! are, each module named by hand, as the transforms read a circuit by its
//! modules' names alone; and binary raw plots, as ngspice writes them, of
//! vectors given by name, which `Analysis` reads.

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, IdealCapacitor, Instance, Module, Mosfet, Netlist, Package,
    Polarity, Port, Pulse, SourceValue, VoltageSource, device, module, port, source_value,
};
use raw_plot::Plot;

use crate::extract::Analysis;

/// A port of `name`, `direction` and `role`.
pub fn port(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

/// A signal port, both ways.
pub fn inout(name: &str) -> Port {
    port(name, port::Direction::INOUT, port::Role::SIGNAL)
}

/// A ground port.
pub fn ground(name: &str) -> Port {
    port(name, port::Direction::INOUT, port::Role::GROUND)
}

/// A core MOSFET finger of 2 x 1 um of `polarity`, as the current mirror's
/// unit, without its nets.
pub fn unit(polarity: Polarity) -> Mosfet {
    Mosfet {
        cell: if polarity == Polarity::NMOS {
            "nfet_03v3"
        } else {
            "pfet_03v3"
        }
        .to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(polarity),
        finger_width_nm: 2000,
        length_nm: 1000,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

/// The NMOS `name`, a unit of `multiplier`, on `nets`, d, g, s and b.
pub fn nmos(name: &str, [d, g, s, b]: [&str; 4], multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            multiplier,
            ..unit(Polarity::NMOS)
        }))),
        ..Default::default()
    }
}

/// A source's value of `dc`.
pub fn dc(volts: f64) -> SourceValue {
    SourceValue {
        dc: volts,
        ..Default::default()
    }
}

/// The voltage source `name` from `p` to `n` of `value`.
pub fn vsource(name: &str, p: &str, n: &str, value: SourceValue) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(value),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The current source `name` from `p` to `n` of `amperes` at DC.
pub fn isource(name: &str, p: &str, n: &str, amperes: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(dc(amperes)),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The instance `name` of `module`, each of its ports on a net.
pub fn instance(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The module `name` of `kind`, with its ports, nets, instances and
/// devices.
pub fn module(
    name: &str,
    kind: module::Kind,
    ports: Vec<Port>,
    nets: &[&str],
    instances: Vec<Instance>,
    devices: Vec<Device>,
) -> Module {
    Module {
        name: name.to_string(),
        kind: EnumValue::from(kind),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|net| net.to_string()).collect(),
            instances,
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A package of `modules`, its top `top`.
pub fn package(top: &str, modules: Vec<Module>) -> Package {
    Package {
        top: top.to_string(),
        modules,
        ..Default::default()
    }
}

/// A 1 : 2 current mirror, the diode M1 on iin (operating_point_test.py's
/// `_mirror`).
pub fn mirror() -> Package {
    package(
        "mirror",
        vec![module(
            "mirror",
            module::Kind::MANUFACTURABLE,
            vec![inout("iin"), inout("iout"), ground("vss")],
            &["iin", "iout", "vss"],
            vec![],
            vec![
                nmos("M1", ["iin", "iin", "vss", "vss"], 1),
                nmos("M2", ["iout", "iin", "vss", "vss"], 2),
            ],
        )],
    )
}

/// The mirror inside a block of its own, as instance X1 (`_wrapped`).
pub fn wrapped() -> Package {
    let mut modules = mirror().modules;
    modules.push(module(
        "wrapped",
        module::Kind::MANUFACTURABLE,
        vec![inout("iin"), inout("iout"), ground("vss")],
        &["iin", "iout", "vss"],
        vec![instance(
            "X1",
            "mirror",
            &[("iin", "iin"), ("iout", "iout"), ("vss", "vss")],
        )],
        vec![],
    ));
    package("wrapped", modules)
}

/// The testbench `name` of `dut` with `nets`, `instances` and `devices`,
/// its one port the ground.
pub fn bench(
    name: &str,
    dut: &Package,
    nets: &[&str],
    instances: Vec<Instance>,
    devices: Vec<Device>,
) -> Package {
    let mut modules = dut.modules.clone();
    modules.push(module(
        name,
        module::Kind::TESTBENCH,
        vec![ground("gnd")],
        nets,
        instances,
        devices,
    ));
    package(name, modules)
}

/// 10 uA into the mirror's input, its output at half the supply
/// (`_bench`).
pub fn fed(dut: &Package) -> Package {
    bench(
        "testbench",
        dut,
        &["gnd", "iin", "iout", "vdd"],
        vec![instance(
            "DUT",
            &dut.top,
            &[("iin", "iin"), ("iout", "iout"), ("vss", "gnd")],
        )],
        vec![
            vsource("VDD", "vdd", "gnd", dc(3.3)),
            isource("IIN", "vdd", "iin", 10e-6),
            vsource("VOUT", "iout", "gnd", dc(1.65)),
        ],
    )
}

/// Two diode-connected NMOS in series, through a net of their own, mid
/// (`_stack`).
pub fn stack() -> Package {
    package(
        "stack",
        vec![module(
            "stack",
            module::Kind::MANUFACTURABLE,
            vec![inout("iin"), ground("vss")],
            &["iin", "mid", "vss"],
            vec![],
            vec![
                nmos("M1", ["iin", "iin", "mid", "vss"], 1),
                nmos("M2", ["mid", "mid", "vss", "vss"], 1),
            ],
        )],
    )
}

/// The stack inside a block of its own, as instance X1 (`_nested`).
pub fn nested() -> Package {
    let mut modules = stack().modules;
    modules.push(module(
        "nested",
        module::Kind::MANUFACTURABLE,
        vec![inout("iin"), ground("vss")],
        &["iin", "vss"],
        vec![instance("X1", "stack", &[("iin", "iin"), ("vss", "vss")])],
        vec![],
    ));
    package("nested", modules)
}

/// 10 uA into the nested stack's input, which charges 5 fF there, beside
/// another stack, placed as a block of the bench, `LOAD`, fed 5 uA; with
/// `clash`, a net of the bench named as the one inside the block under
/// test (`_pulsed`, its pulse a DC current here, as no test simulates it).
pub fn pulsed(clash: bool) -> Package {
    let mut devices = vec![
        vsource("VDD", "vdd", "gnd", dc(3.3)),
        isource("IIN", "vdd", "iin", 10e-6),
        Device {
            name: "CIN".to_string(),
            kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                a: "iin".to_string(),
                b: "gnd".to_string(),
                farads: 5e-15,
                ..Default::default()
            }))),
            ..Default::default()
        },
        isource("IOTHER", "vdd", "other", 5e-6),
    ];
    let mut nets = vec!["gnd", "iin", "other", "vdd"];
    if clash {
        devices.push(vsource("VCLASH", "DUT.X1.mid", "gnd", dc(0.0)));
        nets.push("DUT.X1.mid");
    }
    bench(
        "pulsed",
        &nested(),
        &nets,
        vec![
            instance("DUT", "nested", &[("iin", "iin"), ("vss", "gnd")]),
            instance("LOAD", "stack", &[("iin", "other"), ("vss", "gnd")]),
        ],
        devices,
    )
}

/// A shift register of `bits` flip-flops, each two latches of transmission
/// gates and inverters that its own two inverters clock from clk: bit `b`
/// takes its input, d or the bit before's output, into its first latch
/// while clk is low and gives it to its output, q of the last bit, when clk
/// rises. Its MOSFETs are a finger each, the NMOS 0.6 by 0.28 um and the
/// PMOS 1.2 by 0.28 um, in the order that it builds them, M0 on. Logic of
/// stacked latches, as an activity's metered transient simulates it.
pub fn register(bits: usize) -> Package {
    let mut devices: Vec<Device> = Vec::new();
    let mut nets: Vec<String> = ["d", "clk", "q", "vdd", "vss"].map(str::to_string).to_vec();
    let mut place = |polarity: Polarity, [d, g, s]: [&str; 3]| {
        let name = format!("M{}", devices.len());
        let nmos = polarity == Polarity::NMOS;
        devices.push(Device {
            name,
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: d.to_string(),
                g: g.to_string(),
                s: s.to_string(),
                b: if nmos { "vss" } else { "vdd" }.to_string(),
                finger_width_nm: if nmos { 600 } else { 1200 },
                length_nm: 280,
                ..unit(polarity)
            }))),
            ..Default::default()
        });
    };
    for bit in 0..bits {
        let net = |name: &str| format!("f{bit}{name}");
        let [cn, c, m1, m2, m3, s1, s3] = ["cn", "c", "m1", "m2", "m3", "s1", "s3"].map(net);
        let input = if bit == 0 {
            "d".to_string()
        } else {
            format!("q{bit}")
        };
        let output = if bit + 1 == bits {
            "q".to_string()
        } else {
            format!("q{}", bit + 1)
        };
        let mut inverter = |a: &str, y: &str| {
            place(Polarity::NMOS, [y, a, "vss"]);
            place(Polarity::PMOS, [y, a, "vdd"]);
        };
        inverter("clk", &cn);
        inverter(&cn, &c);
        inverter(&m1, &m2);
        inverter(&m2, &m3);
        inverter(&s1, &output);
        inverter(&output, &s3);
        // A transmission gate from a to y, on while `on` is high.
        let mut gate = |a: &str, y: &str, on: &str, off: &str| {
            place(Polarity::NMOS, [y, on, a]);
            place(Polarity::PMOS, [y, off, a]);
        };
        gate(&input, &m1, &cn, &c);
        gate(&m3, &m1, &c, &cn);
        gate(&m2, &s1, &c, &cn);
        gate(&s3, &s1, &cn, &c);
        nets.extend([cn, c, m1, m2, m3, s1, s3]);
        if bit + 1 < bits {
            nets.push(output);
        }
    }
    let nets: Vec<&str> = nets.iter().map(String::as_str).collect();
    package(
        "register",
        vec![module(
            "register",
            module::Kind::MANUFACTURABLE,
            vec![
                inout("d"),
                port("clk", port::Direction::INOUT, port::Role::CLOCK),
                inout("q"),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                ground("vss"),
            ],
            &nets,
            vec![],
            devices,
        )],
    )
}

/// The register clocked every 8 ns from 2 ns, its input a pulse of four
/// clock periods' length from 5 ns, every edge 0.2 ns, at 3.3 V, with 20 fF
/// on its output.
pub fn clocked(dut: &Package) -> Package {
    let pulse = |delay_s: f64, width_s: f64, period_s: f64| SourceValue {
        transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
            initial: 0.0,
            pulsed: 3.3,
            delay_s,
            rise_s: 0.2e-9,
            fall_s: 0.2e-9,
            width_s,
            period_s,
            ..Default::default()
        }))),
        ..Default::default()
    };
    bench(
        "clocked",
        dut,
        &["gnd", "vdd", "clk", "d", "q"],
        vec![instance(
            "DUT",
            &dut.top,
            &[
                ("d", "d"),
                ("clk", "clk"),
                ("q", "q"),
                ("vdd", "vdd"),
                ("vss", "gnd"),
            ],
        )],
        vec![
            vsource("VDD", "vdd", "gnd", dc(3.3)),
            vsource("VCK", "clk", "gnd", pulse(2e-9, 3.8e-9, 8e-9)),
            vsource("VD", "d", "gnd", pulse(5e-9, 15.8e-9, 32e-9)),
            Device {
                name: "CL".to_string(),
                kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                    a: "q".to_string(),
                    b: "gnd".to_string(),
                    farads: 20e-15,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
    )
}

/// A binary raw file of one plot, `name`, of `vectors`, each a name and
/// its values, point by point: complex where any value has an imaginary
/// part given, as ngspice writes each kind.
pub fn raw(name: &str, vectors: &[(&str, Vec<(f64, f64)>)], complex: bool) -> Vec<u8> {
    let points = vectors.first().map_or(0, |(_, values)| values.len());
    let mut header = format!(
        "Title: * test\nDate: now\nPlotname: {name}\nFlags: {}\nNo. Variables: {}\n\
         No. Points: {points}\nVariables:\n",
        if complex { "complex" } else { "real" },
        vectors.len()
    );
    for (index, (vector, _)) in vectors.iter().enumerate() {
        header.push_str(&format!("\t{index}\t{vector}\tvoltage\n"));
    }
    header.push_str("Binary:\n");
    let mut bytes = header.into_bytes();
    for point in 0..points {
        for (_, values) in vectors {
            let (re, im) = values[point];
            bytes.extend_from_slice(&re.to_le_bytes());
            if complex {
                bytes.extend_from_slice(&im.to_le_bytes());
            }
        }
    }
    bytes
}

/// The real vectors `vectors`, each of its values.
pub fn reals(vectors: &[(&str, &[f64])]) -> Vec<(String, Vec<(f64, f64)>)> {
    vectors
        .iter()
        .map(|(name, values)| {
            (
                name.to_string(),
                values.iter().map(|&value| (value, 0.0)).collect(),
            )
        })
        .collect()
}

/// The analysis of a real plot, `name`, of `vectors`.
pub fn analysis(name: &str, vectors: &[(&str, &[f64])]) -> Analysis {
    let given = reals(vectors);
    let named: Vec<(&str, Vec<(f64, f64)>)> = given
        .iter()
        .map(|(name, values)| (name.as_str(), values.clone()))
        .collect();
    let mut plots: Vec<Plot> = raw_plot::read(&raw(name, &named, false)).expect("a raw plot");
    Analysis::of(plots.remove(0))
}
