// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's tests' fixtures: circuits built as operating_point_test.py's
//! are, each module named by hand, as the transforms read a circuit by its
//! modules' names alone; binary raw plots, as ngspice writes them, of
//! vectors given by name, which the raw files' reader reads; and analyses
//! of vectors given by label, each name that a reader binds its own path
//! (`names_of`), which `Analysis` reads.

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, IdealCapacitor, Instance, Module, Mosfet, Netlist, Package,
    Polarity, Port, SourceValue, VoltageSource, device, module, port,
};
use index_rust_proto::ledare::sim::{Bindings, Bound, Vectors};
use raw_plot::{Plot, Variable};
use vector_rust_proto::ledare::sim::Vector as Identity;

use crate::extract::{Analysis, Names};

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

/// The labels' bindings, each name that a reader binds its own path, of
/// each of `labels`: `v(<path>)` a net's, of the instances and the net that
/// its path joins with `.`; `i(<name>)` a voltage source's; and
/// `<device>[channel_current]` a kept device's one vector.
pub fn names_of(labels: &[&str]) -> Names {
    let mut bindings = Bindings::default();
    let mut kept = Vec::new();
    let bound = |path: Vec<String>| Bound {
        name: path.clone(),
        path,
        ..Default::default()
    };
    for label in labels {
        if let Some(inner) = label
            .strip_prefix("v(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            bindings
                .probes
                .push(bound(inner.split('.').map(String::from).collect()));
        } else if let Some(inner) = label
            .strip_prefix("i(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            bindings.sources.push(bound(vec![inner.to_string()]));
        } else if let Some(device) = label.strip_suffix("[channel_current]") {
            kept.push(vec![device.to_string()]);
            bindings.kept.push(Vectors {
                vectors: vec![Identity {
                    quantity: "channel_current".to_string(),
                    path: vec![device.to_string()],
                    kind: "current".to_string(),
                    unit: "A".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    Names::bound(&bindings, &kept).expect("the labels' bindings")
}

/// The plot `name` of `vectors`, each its label and its values, point by
/// point, complex where `complex`, as `raw_plot` holds a plot, its labels
/// as given.
pub fn plot_of(name: &str, vectors: &[(String, Vec<(f64, f64)>)], complex: bool) -> Plot {
    let points = vectors.first().map_or(0, |(_, values)| values.len());
    let mut values = Vec::new();
    for point in 0..points {
        for (_, given) in vectors {
            let (re, im) = given[point];
            values.push(re);
            if complex {
                values.push(im);
            }
        }
    }
    let variables = vectors
        .iter()
        .map(|(label, _)| Variable {
            name: label.clone(),
            kind: "voltage".to_string(),
        })
        .collect();
    Plot::new(name.to_string(), complex, variables, points, values)
}

/// The analysis of the plot `name` of `vectors`, each its label and its
/// values, complex where `complex`, named by its labels' bindings
/// (`names_of`).
pub fn analysis_of(name: &str, vectors: &[(String, Vec<(f64, f64)>)], complex: bool) -> Analysis {
    let labels: Vec<&str> = vectors.iter().map(|(label, _)| label.as_str()).collect();
    Analysis::of(plot_of(name, vectors, complex), names_of(&labels))
}

/// The analysis of a real plot, `name`, of `vectors`, each its label and
/// its values (`analysis_of`).
pub fn analysis(name: &str, vectors: &[(&str, &[f64])]) -> Analysis {
    analysis_of(name, &reals(vectors), false)
}
