// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's tests' fixtures: the PDKs' descriptors and estimates, of the
//! runfiles; calibration_test.py's and operating_point_test.py's circuits,
//! each as the Python's `Netlist.build` built it (as scratch Python dumped
//! them), with an extracted netlist that names its nets as the schematic
//! does; a spec's hooks given by hand (`Hooks`); and binary raw plots, as
//! ngspice writes them, of vectors given by name.

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Cell, Library, PassiveUnit, Rect, cell};
use circuit_rust_proto::ledare::match_group::{Electrical, Geometry};
use circuit_rust_proto::ledare::{
    Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package, PdkCapacitor,
    PdkResistor, Polarity, Port, device, intent, module, port,
};
use compile_rust_proto::ledare::sim as compile;
use extraction_rust_proto::ledare::Extraction;
use parameters_rust_proto::ledare::Lifetime;
use pdk_rust_proto::ledare::Pdk;
use raw_plot::Plot;
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::{DeclaredSpec, HooksSource, Period, State};

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use signoff_prepared::{Fault, Measurement, Next, Process, Start};
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulatorConfig;
use simulator_facts_rust_proto::ledare::SimulatorFacts;

use crate::symmetry_plan::Given;

/// The bytes of the runfile that the environment's `variable` names.
pub fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    let found = runfiles.rlocation(&path).expect("the runfile");
    std::fs::read(found).expect("the runfile's bytes")
}

/// The PDK `name`, "gf180mcuD" or "sky130A": its descriptor with what
/// Ledare's planning reads of its simulator.
pub fn pdk(name: &str) -> Process {
    let descriptor = format!("{}_DESCRIPTOR", name.to_uppercase());
    let facts = format!("{}_FACTS", name.to_uppercase());
    Process::new(
        Pdk::decode_from_slice(&runfile(&descriptor)).expect("the descriptor"),
        SimulatorFacts::decode_from_slice(&runfile(&facts)).expect("the facts"),
    )
}

/// The ngspice simulator's configuration of the PDK `name`, which its
/// compile program reads.
pub fn config(name: &str) -> SimulatorConfig {
    let simulation = format!("{}_SIMULATION", name.to_uppercase());
    SimulatorConfig::decode_from_slice(&runfile(&simulation)).expect("the configuration")
}

/// The cards' facts of the PDK `name`, which its compile program reads beside
/// its configuration, and of which the tests' extractions read the
/// vocabulary of its cards.
pub fn cards(name: &str) -> CardFormat {
    let cards = format!("{}_SPICE_CARD_FORMAT", name.to_uppercase());
    CardFormat::decode_from_slice(&runfile(&cards)).expect("the cards' facts")
}

/// `pdk` with each Monte Carlo sample in a session of its own, as a
/// simulator that batches none has them (`SimulatorFacts.samples`, 1).
pub fn a_sample_a_session(pdk: &Process) -> Process {
    let mut found = pdk.clone();
    found.facts.samples = 1;
    found
}

/// A port of `name`, `direction` and `role`.
pub fn port_of(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

/// A matched group of `members` of `electrical` intents, the moderate
/// preset's geometry, which reads no request.
pub fn group(members: &[&str], electrical: &[Electrical]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: vec![
                EnumValue::from(Geometry::UNIT_DEVICES),
                EnumValue::from(Geometry::GATE_DIRECTION),
                EnumValue::from(Geometry::PROXIMITY),
            ],
            electrical: electrical.iter().map(|&e| EnumValue::from(e)).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The top module `name` of a block, its `ports`, `nets`, `devices`,
/// `instances` and `intents`.
pub fn block(
    name: &str,
    ports: Vec<Port>,
    nets: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
    intents: Vec<Intent>,
) -> Module {
    Module {
        name: name.to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            devices,
            instances,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A package of `modules`, its top the first's.
pub fn package(modules: Vec<Module>) -> Package {
    Package {
        top: modules[0].name.clone(),
        modules,
        ..Default::default()
    }
}

/// The core NMOS cell of `pdk`.
pub fn nmos_cell(pdk: &Pdk) -> String {
    pdk.device_classes
        .iter()
        .find(|class| class.name == "core")
        .expect("a core class")
        .nmos
        .cell
        .clone()
}

/// The core MOSFET `name` of `pdk`, a 2 x 1 um finger of `multiplier`, on
/// `nets`, d, g, s and b.
pub fn nmos(pdk: &Pdk, name: &str, [d, g, s, b]: [&str; 4], multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: nmos_cell(pdk),
            device_class: "core".to_string(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 2000,
            length_nm: 1000,
            fingers: 1,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The MIM capacitor `name` of `pdk`, 5 x 5 um, of `multiplier`, from `a`
/// to `b`.
pub fn mim(pdk: &Pdk, name: &str, a: &str, b: &str, multiplier: i32) -> Device {
    let class = pdk
        .capacitor_classes
        .iter()
        .find(|class| class.name == "mim")
        .expect("a MIM class");
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: class.cell.clone(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The poly_high resistor `name` of `pdk`, of its class's width and
/// `length_nm`, from `a` to `b`, its body on `body`.
pub fn poly(pdk: &Pdk, name: &str, [a, b, body]: [&str; 3], length_nm: i64) -> Device {
    let class = pdk
        .resistor_classes
        .iter()
        .find(|class| class.name == "poly_high")
        .expect("a poly_high class");
    let width_nm = if pdk.name == "sky130A" { 350 } else { 1000 };
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            cell: class.cell.clone(),
            device_class: "poly_high".to_string(),
            width_nm,
            length_nm,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// calibration_test.py's `_fixture`: four core NMOS on `pdk`, each its own
/// output o<k>, matched two by two for their drops; and its extracted
/// netlist, each MOSFET's source through a resistor of its own.
pub fn bank(pdk: &Pdk) -> (Package, String) {
    let ports = vec![
        port_of("g", port::Direction::INPUT, port::Role::SIGNAL),
        port_of("vss", port::Direction::INOUT, port::Role::GROUND),
        port_of("o0", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_of("o1", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_of("o2", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_of("o3", port::Direction::OUTPUT, port::Role::SIGNAL),
    ];
    let devices = (0..4)
        .map(|k| {
            let output = format!("o{k}");
            nmos(pdk, &format!("M{k}"), [&output, "g", "vss", "vss"], 1)
        })
        .collect();
    let drops = [Electrical::WIRING_DROP_MATCH];
    let found = package(vec![block(
        "bank",
        ports,
        &["g", "o0", "o1", "o2", "o3", "vss"],
        devices,
        vec![],
        vec![group(&["M0", "M1"], &drops), group(&["M2", "M3"], &drops)],
    )]);
    let mut lines = vec![".subckt bank g vss o0 o1 o2 o3".to_string()];
    for k in 0..4 {
        lines.push(format!("X{k} o{k} g vss.s{k} vss {}", nmos_cell(pdk)));
        lines.push(format!("R{k} vss vss.s{k} {}", k + 1));
    }
    lines.push(".ends".to_string());
    lines.push(String::new());
    (found, lines.join("\n"))
}

/// The bank's MOSFETs' currents at a DC state where each carries
/// `amperes`, into its drain, out of its source, none at its gate and bulk.
pub fn bank_currents(amperes: f64) -> BTreeMap<String, BTreeMap<String, f64>> {
    (0..4)
        .map(|k| {
            (
                format!("M{k}"),
                [("d", amperes), ("s", -amperes), ("g", 0.0), ("b", 0.0)]
                    .into_iter()
                    .map(|(t, v)| (t.to_string(), v))
                    .collect(),
            )
        })
        .collect()
}

/// calibration_test.py's array of MIM capacitors on `pdk`, C1 of one unit
/// and C2 of two, on the net top, matched for `electrical`; and its
/// extracted netlist, a card for each unit.
pub fn array(pdk: &Pdk, electrical: &[Electrical]) -> (Package, String) {
    let ports = vec![
        port_of("top", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_of("b1", port::Direction::INPUT, port::Role::SIGNAL),
        port_of("b2", port::Direction::INPUT, port::Role::SIGNAL),
    ];
    let found = package(vec![block(
        "array",
        ports,
        &["b1", "b2", "top"],
        vec![
            mim(pdk, "C1", "top", "b1", 1),
            mim(pdk, "C2", "top", "b2", 2),
        ],
        vec![],
        vec![group(&["C1", "C2"], electrical)],
    )]);
    let cell = match &found.modules[0].body {
        Some(module::Body::Netlist(netlist)) => match &netlist.devices[0].kind {
            Some(device::Kind::PdkCapacitor(c)) => c.cell.clone(),
            _ => unreachable!("a capacitor"),
        },
        _ => unreachable!("a netlist"),
    };
    let mut lines = vec![".subckt array top b1 b2".to_string()];
    for (name, count) in [("C1", 1), ("C2", 2)] {
        for k in 0..count {
            lines.push(format!("X{name}{k} top b{count} {cell}"));
        }
    }
    lines.push(".ends".to_string());
    lines.push(String::new());
    (found, lines.join("\n"))
}

/// calibration_test.py's chain of three MIM capacitors in series on `pdk`,
/// matched precisely, and its extracted netlist.
pub fn chain(pdk: &Pdk) -> (Package, String) {
    let links = [("C1", "a", "n1"), ("C2", "n1", "n2"), ("C3", "n2", "b")];
    let devices: Vec<Device> = links
        .iter()
        .map(|(name, a, b)| mim(pdk, name, a, b, 1))
        .collect();
    let cell = match &devices[0].kind {
        Some(device::Kind::PdkCapacitor(c)) => c.cell.clone(),
        _ => unreachable!("a capacitor"),
    };
    let found = package(vec![block(
        "chain",
        vec![
            port_of("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_of("b", port::Direction::OUTPUT, port::Role::SIGNAL),
        ],
        &["a", "b", "n1", "n2"],
        devices,
        vec![],
        vec![group(
            &["C1", "C2", "C3"],
            &[
                Electrical::WIRING_DROP_MATCH,
                Electrical::EQUAL_COUPLING_PER_UNIT,
            ],
        )],
    )]);
    let mut lines = vec![".subckt chain a b".to_string()];
    for (name, a, b) in links {
        lines.push(format!("X{name} {a} {b} {cell}"));
    }
    lines.push(".ends".to_string());
    lines.push(String::new());
    (found, lines.join("\n"))
}

/// The extraction's typed result of `spice`, an extracted netlist of
/// `package`'s top module on the PDK `pdk`, its ports in the module's order
/// (extraction_testing.rs); of no text, an extraction of the module's ports
/// and no card.
pub fn extraction(pdk: &Process, package: &Package, spice: &str) -> Extraction {
    let cards = cards(&pdk.descriptor.name);
    let vocabulary =
        magic_netlist::vocabulary(Some((&pdk.descriptor, &cards.mosfet_parameters[..])))
            .expect("the PDK's vocabulary");
    let ports: Vec<String> = (package.modules.iter())
        .find(|module| module.name == package.top)
        .map(|module| module.ports.iter().map(|port| port.name.clone()).collect())
        .unwrap_or_default();
    // Its header's words, of a module of no port too, one blank between
    // each, as the grammar takes them.
    let header: Vec<&str> = [".subckt", package.top.as_str()]
        .into_iter()
        .chain(ports.iter().map(String::as_str))
        .collect();
    let bare = format!("{}\n.ends\n", header.join(" "));
    let spice = if spice.is_empty() { &bare } else { spice };
    extraction_testing::extraction(spice, &vocabulary, Some(&ports))
        .expect("a netlist of the grammar")
}

/// The bytes of the extraction of `spice` (`extraction`), which a
/// calibration of it binds into its pool's identity (symmetry_plan.rs's
/// `identity_digest`), as `given` gives them.
pub fn bound_extraction(pdk: &Process, package: &Package, spice: &str) -> Vec<u8> {
    extraction(pdk, package, spice).encode_to_vec()
}

/// What a pool of `package`, extracted as `spice`, on the PDK `pdk` is of,
/// without a spec, and of Ledare's estimates `estimates`, each a part's
/// bytes: the extraction's typed result of `spice`, whose bytes the pool's
/// identity binds.
pub fn given(pdk: &Process, package: &Package, spice: &str, estimates: Vec<Vec<u8>>) -> Given {
    let found = extraction(pdk, package, spice);
    Given {
        block: format!("//tests:{}", package.top),
        pdk: pdk.descriptor.encode_to_vec(),
        facts: pdk.facts.encode_to_vec(),
        circuit: package.encode_to_vec(),
        extraction_bytes: found.encode_to_vec(),
        extraction: found,
        estimates,
        ..Default::default()
    }
}

/// The bytes of cells of `package`'s top module on `pdk`, its top cell
/// recording a unit of each of `owners`, a device and its rectangle's
/// corners, as the extraction of `package` was extracted from.
pub fn cells(package: &Package, pdk: &Pdk, owners: &[(&str, [i64; 4])]) -> Vec<u8> {
    let passives = (owners.iter())
        .map(|&(device, [x0, y0, x1, y1])| PassiveUnit {
            device: device.to_string(),
            rect: MessageField::some(Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect();
    Library {
        top: package.top.clone(),
        pdk: pdk.name.clone(),
        cells: vec![Cell {
            name: package.top.clone(),
            body: Some(cell::Body::Geometry(Box::new(
                cell_rust_proto::ledare::Geometry {
                    passives,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

/// A spec's hooks given by hand: what it declares, and the testbench of
/// each DC state, by its name.
pub struct Hooks {
    pub declared: DeclaredSpec,
    pub benches: BTreeMap<String, compile::Fixture>,
}

impl Hooks {
    /// A spec that declares the typical DC state `name`, of `bench`.
    pub fn typical(name: &str, bench: Package) -> Hooks {
        Hooks {
            declared: DeclaredSpec {
                states: vec![State {
                    name: name.to_string(),
                    typical: true,
                    steered: None,
                }],
                no_activity: Some("a fixture of the calibration: biased at DC".to_string()),
                ..Default::default()
            },
            benches: [(
                name.to_string(),
                compile::Fixture {
                    testbench: MessageField::some(bench),
                    ..Default::default()
                },
            )]
            .into(),
        }
    }

    /// A spec that refuses DC states, for `why`.
    pub fn unbiased(why: &str) -> Hooks {
        Hooks {
            declared: DeclaredSpec {
                no_dc_state: Some(why.to_string()),
                no_activity: Some(
                    "a fixture of the calibration: nothing drives its block".to_string(),
                ),
                ..Default::default()
            },
            benches: BTreeMap::new(),
        }
    }
}

impl HooksSource for Hooks {
    fn declared(&self) -> &DeclaredSpec {
        &self.declared
    }

    fn lifetime(&self, _: &str, _: &str) -> Result<Lifetime, String> {
        Err("no lifetime of the calibration's fixtures".to_string())
    }

    fn dc_state(
        &self,
        name: &str,
        _: &compile::Condition,
    ) -> Result<compile::Fixture, signoff_readings::Raised> {
        self.benches
            .get(name)
            .cloned()
            .ok_or_else(|| signoff_readings::Raised::new(signoff_readings::Class::KeyError, name))
    }

    fn activity(
        &self,
        name: &str,
        _: &compile::Condition,
    ) -> Result<Period, signoff_readings::Raised> {
        Err(signoff_readings::Raised::new(
            signoff_readings::Class::KeyError,
            name,
        ))
    }
}

/// The lower 95 % bound of the spread of `values`, of `unit`, as spec.py's
/// `sigma` gives it.
pub fn lower(values: &[f64], unit: &str) -> f64 {
    let samples: Vec<quantity_rust_proto::ledare::Quantity> = values
        .iter()
        .map(|&value| quantity_rust_proto::ledare::Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
        .collect();
    expectations::statistics::sigma(&samples).unwrap().0.lower
}

/// The analysis of an operating point's plot of `vectors`, each its label
/// and its values, each `v(<net>)` the voltage of the testbench's own net
/// and each `i(<source>)` the current of its own voltage source that its
/// binding names.
pub fn operating_point(vectors: &[(&str, &[f64])]) -> Analysis {
    let points = vectors.first().map_or(0, |(_, values)| values.len());
    let mut values = Vec::new();
    for point in 0..points {
        for (_, given) in vectors {
            values.push(given[point]);
        }
    }
    let variables = vectors
        .iter()
        .map(|(label, _)| raw_plot::Variable {
            name: label.to_string(),
            kind: "voltage".to_string(),
        })
        .collect();
    let mut bindings = index_rust_proto::ledare::sim::Bindings::default();
    let bound = |name: &str| index_rust_proto::ledare::sim::Bound {
        name: vec![name.to_string()],
        path: vec![name.to_string()],
        ..Default::default()
    };
    for (label, _) in vectors {
        if let Some(net) = label
            .strip_prefix("v(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            bindings.nets.push(bound(net));
        } else if let Some(source) = label
            .strip_prefix("i(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            bindings.sources.push(bound(source));
        }
    }
    Analysis::of(
        Plot::new("op".to_string(), false, variables, points, values),
        signoff_measure::extract::Names::bound(&bindings, &[]).expect("the names"),
    )
}

/// `fault`'s class, by its name, and its words.
pub fn words(fault: &Fault) -> (&str, &str) {
    match fault {
        Fault::Raised(raised) => (raised.class.name(), raised.words.as_str()),
        Fault::Reported(words) => ("ElectromigrationError", words),
        Fault::Readback(words) => ("ReadbackError", words),
        Fault::Simulation(words) => ("SimulationError", words),
        Fault::Io(words) => ("OSError", words),
    }
}

/// operating_point_test.py's `_mirror` on `pdk`: a 1 : 2 current mirror,
/// the diode M1 on iin, matched for its drops.
pub fn mirror(pdk: &Pdk) -> Package {
    package(vec![block(
        "mirror",
        vec![
            port_of("iin", port::Direction::INOUT, port::Role::SIGNAL),
            port_of("iout", port::Direction::INOUT, port::Role::SIGNAL),
            port_of("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        &["iin", "iout", "vss"],
        vec![
            nmos(pdk, "M1", ["iin", "iin", "vss", "vss"], 1),
            nmos(pdk, "M2", ["iout", "iin", "vss", "vss"], 2),
        ],
        vec![],
        vec![group(&["M1", "M2"], &[Electrical::WIRING_DROP_MATCH])],
    )])
}

/// A source of `kind` named `name` from `p` to `n` of `dc`.
fn source(name: &str, p: &str, n: &str, dc: f64, current: bool) -> Device {
    let value = MessageField::some(circuit_rust_proto::ledare::SourceValue {
        dc,
        ..Default::default()
    });
    let (p, n) = (p.to_string(), n.to_string());
    Device {
        name: name.to_string(),
        kind: Some(if current {
            device::Kind::CurrentSource(Box::new(circuit_rust_proto::ledare::CurrentSource {
                p,
                n,
                value,
                ..Default::default()
            }))
        } else {
            device::Kind::VoltageSource(Box::new(circuit_rust_proto::ledare::VoltageSource {
                p,
                n,
                value,
                ..Default::default()
            }))
        }),
        ..Default::default()
    }
}

/// operating_point_test.py's `_bench` of `dut`, the mirror: 10 uA into its
/// input, its output at half the supply.
pub fn fed(dut: &Package) -> Package {
    let mut modules = dut.modules.clone();
    modules.insert(
        0,
        Module {
            name: "testbench".to_string(),
            kind: EnumValue::from(module::Kind::TESTBENCH),
            ports: vec![port_of("gnd", port::Direction::INOUT, port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["gnd", "iin", "iout", "vdd"].map(String::from).to_vec(),
                devices: vec![
                    source("VDD", "vdd", "gnd", 3.3, false),
                    source("IIN", "vdd", "iin", 10e-6, true),
                    source("VOUT", "iout", "gnd", 1.65, false),
                ],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: dut.top.clone(),
                    connections: [("iin", "iin"), ("iout", "iout"), ("vss", "gnd")]
                        .map(|(port, net)| circuit_rust_proto::ledare::Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .to_vec(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        },
    );
    package(modules)
}

/// mirror_test.py's `_bank` on gf180mcuD: the diode M0 on ibias, and M1,
/// M2 and M3 sinking o1, o2 and o3, of 1, 1 and 2 units of 1 x 1 um; M1
/// and M2 each other's mirror image, a precise group of their own, and the
/// bank a precise group; and `_bank_netlist(bank, [10] * 4, [0, 1, 1, 2])`,
/// its extracted netlist, as the Python wrote it, with the member M1
/// named `first`.
pub fn mirror_bank(first: &str) -> (Package, String) {
    let pdk = pdk("gf180mcuD");
    let unit = |name: &str, drain: &str, multiplier: i32| {
        let mut found = nmos(&pdk, name, [drain, "ibias", "vss", "vss"], multiplier);
        if let Some(device::Kind::Mosfet(m)) = &mut found.kind {
            m.finger_width_nm = 1000;
        }
        found
    };
    let both = [
        Electrical::WIRING_DROP_MATCH,
        Electrical::EQUAL_COUPLING_PER_UNIT,
    ];
    let found = package(vec![block(
        "bank_b3b9043a036f",
        vec![
            port_of("ibias", port::Direction::INPUT, port::Role::BIAS),
            port_of("o1", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_of("o2", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_of("o3", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_of("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        &["ibias", "o1", "o2", "o3", "vss"],
        vec![
            unit("M0", "ibias", 1),
            unit(first, "o1", 1),
            unit("M2", "o2", 1),
            unit("M3", "o3", 2),
        ],
        vec![],
        vec![
            group(&[first, "M2"], &both),
            group(&["M0", first, "M2", "M3"], &both),
            Intent {
                kind: Some(intent::Kind::Symmetry(Box::new(
                    circuit_rust_proto::ledare::SymmetryPair {
                        a: first.to_string(),
                        b: "M2".to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Intent {
                kind: Some(intent::Kind::MirrorParasitics(Box::new(
                    circuit_rust_proto::ledare::MirrorParasitics {
                        capacitance: true,
                        resistance: true,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
    )]);
    let spice = "\
.subckt bank_b3b9043a036f ibias o1 o2 o3 vss
X0 ibias.z0 ibias.a0 vss.a0 vss nfet_03v3
R0 ibias ibias.z0 2
R1 ibias ibias.a0 1
R2 vss vss.a0 10
C0 ibias vss 1.0f
X1 o1.d0 ibias.b0 vss.b0 vss nfet_03v3
R3 o1 o1.d0 1
R4 ibias ibias.b0 1
R5 vss vss.b0 10
C1 o1 ibias 1.0f
C2 o1 vss 1.0f
X2 o2.d0 ibias.c0 vss.c0 vss nfet_03v3
R6 o2 o2.d0 1
R7 ibias ibias.c0 1
R8 vss vss.c0 10
C3 o2 ibias 1.0f
C4 o2 vss 1.0f
X3 o3.d0 ibias.d0 vss.d0 vss nfet_03v3
R9 o3 o3.d0 1
R10 ibias ibias.d0 1
R11 vss vss.d0 10
X4 o3.d1 ibias.d1 vss.d1 vss nfet_03v3
R12 o3 o3.d1 1
R13 ibias ibias.d1 1
R14 vss vss.d1 10
C5 o3 ibias 2.0f
C6 o3 vss 2.0f
.ends
";
    (found, spice.to_string())
}

/// Each device's value at each terminal, `values`, as the readers give
/// them.
pub fn terminals(
    values: &BTreeMap<String, BTreeMap<String, f64>>,
) -> signoff_measure::extract::Terminals<f64> {
    let mut found = signoff_readings::Dict::new();
    for (device, by_terminal) in values {
        let mut inner = signoff_readings::Dict::new();
        for (terminal, &value) in by_terminal {
            inner.insert(terminal.clone(), value);
        }
        found.insert(device.clone(), inner);
    }
    found
}

/// The MOSFET unit that the drops' comparison asks the spread of, of a
/// member of `finger_width_nm` x 1 um on `pdk` (groups.rs's `drops`).
pub fn unit_of_member(pdk: &Pdk, finger_width_nm: i64) -> Mosfet {
    Mosfet {
        cell: nmos_cell(pdk),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm,
        length_nm: 1000,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

/// A measurement of one step, its start, and nothing after, whose stage the
/// stage machinery compiles.
pub struct Fixed(pub Next);

impl Measurement for Fixed {
    fn ids(&self) -> Vec<String> {
        vec!["bench/0".to_string()]
    }

    fn max_stages(&self, _: &str) -> u32 {
        3
    }

    fn type_name(&self) -> &str {
        crate::symmetry_plan::STATE
    }

    fn start(&self, _: &str) -> Result<Start, Fault> {
        match &self.0 {
            Next::Step { simulations, state } => Ok(Start::Step {
                simulations: simulations.clone(),
                state: state.clone(),
            }),
            Next::Done { .. } => unreachable!("a step"),
        }
    }

    fn advance(
        &self,
        _: &str,
        _: &preparation_rust_proto::ledare::spec::WorkflowState,
        _: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        unreachable!("one step")
    }
}
