// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The runner's tests, on a block and a measurement type of their own
//! (runner_test.proto).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{DynamicMessage, MapKey, MapValue, ReflectMessage, Value as Field};
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, IdealResistor, Instance, Module, Mosfet, Netlist, Package,
    PiecewiseLinear, Port, Pulse, SourceValue, Switch, Vccs, Vcvs, cards, device, module,
    piecewise_linear, port, source_value,
};
use pdk_rust_proto::ledare::{
    DescriptorSignoff, DeviceClass, MosfetVoltages, Pdk, TerminalVoltages, VoltageFigure,
    VoltageFigures, Voltages, voltage_figure, voltages,
};
use quantity::evaluator::Value;
use quantity_rust_proto::ledare::Quantity;
use spec_format::model::{Bench, Spec};
use spec_format::{
    Expanded, FileDescriptorSet, Formulas, MeasurementType, Owned, TypeRole, Values, read_bench,
    read_spec,
};

use crate::BlockUnderTest;
use crate::compile;
use crate::conditions::{Condition, gradients, monte_carlo, overridden, resolve, supply_cap};
use crate::plan::{
    Check, Own, PlannedType, broken_nets, checked, needs_layout, plan, plan_kept, simulated,
};
use crate::scope::{Messages, Scope, evaluated};
use crate::testbench::{GROUND, built, module_hash, problems};

pub(crate) const PARAMETERS: &str = "ledare.runner_test.TestParameters";
pub(crate) const REQUIREMENTS: &str = "ledare.runner_test.TestRequirements";

pub(crate) fn q(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn figure(volts: f64) -> VoltageFigure {
    VoltageFigure {
        figure: Some(voltage_figure::Figure::AtMost(Box::new(q(volts, "V")))),
        ..Default::default()
    }
}

/// A PDK of a core class of 1.8 V, whose devices allow at most 1.95 V, as
/// sky130A's.
pub(crate) fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: MessageField::some(q(1.8, "V")),
            ..Default::default()
        }],
        signoff: MessageField::some(DescriptorSignoff {
            voltages: MessageField::some(Voltages {
                answer: Some(voltages::Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            gate_source: MessageField::some(figure(1.98)),
                            drain_source: MessageField::some(figure(1.95)),
                            // Not one that the supply bounds.
                            forward_bias: MessageField::some(figure(0.5)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

thread_local! {
    /// The tests' descriptors, read once a thread, and their pool, built
    /// once, which no test changes: formulas_tests.rs's expressions made at
    /// random load a spec 2000 times, which read and built them each time.
    static DESCRIPTORS: FileDescriptorSet = {
        let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
        let path = std::env::var("RUNNER_TEST_DESCRIPTORS").expect("the descriptors' path");
        let found = runfiles
            .rlocation(&path)
            .expect("the descriptors in the runfiles");
        let bytes = std::fs::read(found).expect("the descriptors");
        FileDescriptorSet::decode_from_slice(&bytes).expect("the tests' descriptors")
    };
    static POOL: Arc<DescriptorPool> =
        Arc::new(DescriptorPool::new(descriptors()).expect("a pool"));
}

/// The descriptors of the tests' messages and the condition's.
pub(crate) fn descriptors() -> FileDescriptorSet {
    DESCRIPTORS.with(Clone::clone)
}

pub(crate) fn pool() -> Arc<DescriptorPool> {
    POOL.with(Arc::clone)
}

#[test]
fn a_driver_chains_copies_of_a_gate_as_its_interface_states() {
    // Its input a, its output y, its supply and its ground, each by its
    // direction and role: a gate of those names whose a is an output and y
    // an input would chain backwards, and is refused.
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    let gate = |a: port::Direction, y: port::Direction| Package {
        top: "gate".to_string(),
        modules: vec![Module {
            name: "gate".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("a", a, port::Role::SIGNAL),
                port("y", y, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let chain = crate::testbench::driver(
        &gate(port::Direction::INPUT, port::Direction::OUTPUT),
        "gate",
        None,
    )
    .expect("a chain");
    assert!(chain.name.starts_with("logic_driver_"));
    assert_eq!(
        crate::testbench::driver(
            &gate(port::Direction::OUTPUT, port::Direction::INPUT),
            "gate",
            None
        )
        .err(),
        Some(
            "a driver chains copies of gate as a logic gate, a an input, y an output, vdd a supply and vss a ground, and its a is an output and its y is an input"
                .to_string()
        )
    );
}

#[test]
fn a_driver_chains_a_gate_of_several_inputs_through_the_one_that_it_names() {
    // A two-input gate's copies chained through a, or through b: the
    // chain's ports are the gate's, its inputs first, and each copy's other
    // input is on the chain's port of its name, which the fixture holds as
    // it holds the block's.
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    let gate = Package {
        top: "nand2".to_string(),
        modules: vec![Module {
            name: "nand2".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            // In another order than a driver's ports', which is its inputs'
            // and then y, vdd and vss.
            ports: vec![
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("a", port::Direction::INPUT, port::Role::SIGNAL),
                port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("b", port::Direction::INPUT, port::Role::SIGNAL),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let wired = |chain: &Module| -> Vec<Vec<(String, String)>> {
        let Some(module::Body::Netlist(copies)) = &chain.body else {
            panic!("a chain of no netlist");
        };
        copies
            .instances
            .iter()
            .map(|copy| {
                copy.connections
                    .iter()
                    .map(|c| (c.port.clone(), c.net.clone()))
                    .collect()
            })
            .collect()
    };
    let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(port, net)| (port.to_string(), net.to_string()))
            .collect()
    };
    let through_a = crate::testbench::driver(&gate, "nand2", Some("a")).expect("a chain");
    let ports: Vec<&str> = through_a.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ports, ["a", "b", "y", "vdd", "vss"]);
    assert_eq!(
        wired(&through_a)[0],
        pairs(&[
            ("a", "a"),
            ("b", "b"),
            ("vdd", "vdd"),
            ("vss", "vss"),
            ("y", "n1")
        ])
    );
    assert_eq!(
        wired(&through_a)[3],
        pairs(&[
            ("a", "n3"),
            ("b", "b"),
            ("vdd", "vdd"),
            ("vss", "vss"),
            ("y", "y")
        ])
    );
    let through_b = crate::testbench::driver(&gate, "nand2", Some("b")).expect("a chain");
    assert_eq!(
        wired(&through_b)[1],
        pairs(&[
            ("a", "a"),
            ("b", "n1"),
            ("vdd", "vdd"),
            ("vss", "vss"),
            ("y", "n2")
        ])
    );
    assert_ne!(through_a.name, through_b.name);
    // A gate of several inputs names the one; and it is an input of its.
    for (input, why) in [
        (
            None,
            "a driver chains copies of nand2 through one input, and nand2's inputs are a and b: name the one that the copies chain, as input = \"a\"",
        ),
        (
            Some("c"),
            "a driver chains copies of nand2 through c, which isn't among nand2's inputs, a and b",
        ),
        (
            Some("y"),
            "a driver chains copies of nand2 through y, which is a logic gate's output: its copies chain through one of its inputs, a and b",
        ),
    ] {
        assert_eq!(
            crate::testbench::driver(&gate, "nand2", input).err(),
            Some(why.to_string())
        );
    }
}

#[test]
fn a_chains_nets_are_named_apart_from_its_gates_ports_in_any_case() {
    // A gate's input N1 is the net n1 to ngspice, which lowercases its
    // deck: the chain's first net between copies is named past it.
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    let gate = Package {
        top: "nand2".to_string(),
        modules: vec![Module {
            name: "nand2".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("a", port::Direction::INPUT, port::Role::SIGNAL),
                port("N1", port::Direction::INPUT, port::Role::SIGNAL),
                port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let chain = crate::testbench::driver(&gate, "nand2", Some("a")).expect("a chain");
    let Some(module::Body::Netlist(copies)) = &chain.body else {
        panic!("a chain of no netlist");
    };
    assert_eq!(
        copies.nets,
        ["N1", "a", "n1_", "n2", "n3", "vdd", "vss", "y"]
    );
    let lowered: std::collections::BTreeSet<String> =
        copies.nets.iter().map(|net| net.to_lowercase()).collect();
    assert_eq!(lowered.len(), copies.nets.len());
}

#[test]
fn a_testbench_refuses_a_driver_that_names_no_input_before_its_open_ports() {
    // A NAND's driver of the earlier spelling, `driver(dut())`, its copies'
    // b left open: the runner says to name the input, as the checker does,
    // rather than only that b is on no net.
    let nand = Module {
        name: "nand2_0123456789ab".to_string(),
        kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ["a", "b", "y", "vdd", "vss"]
            .map(|name| Port {
                name: name.to_string(),
                ..Default::default()
            })
            .to_vec(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let dut = compile::Fixture {
        testbench: MessageField::some(Package {
            top: nand.name.clone(),
            modules: vec![nand],
            ..Default::default()
        }),
        ..Default::default()
    };
    let text = r#"driven = fixture(
    ground = net("vss"),
    elements = {
        "VDD": vsource(q("1 V"), at = (4, 4)),
        "VIN": vsource(q("0 V"), at = (4, 14)),
        "XDRIVER": driver(dut(), at = (16, 10)),
        "DUT": dut(at = (28, 10)),
    },
    wires = [
        wire(net("src"), [term("VIN.p"), port("XDRIVER.a")]),
        wire(net("a"), [port("XDRIVER.y"), x(22), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("XDRIVER.vdd")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vdd"), at = port("DUT.b")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("XDRIVER.vss")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
)

bench(
    measurements = {
        "levels": operating_point(driven, voltages = [net("y")]),
    },
)
"#;
    let bench = read_bench(text).expect("the bench reads");
    let pool = pool();
    let messages = messages(&pool);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let at = condition("tt", 1.0);
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: 1.0,
        local: &none,
        formulas: &values,
        block: None,
    };
    assert_eq!(
        built(&bench.fixtures[0], &scope, &dut, "test.bench").err(),
        Some(
            "test.bench: driven's XDRIVER: a driver chains copies of nand2_0123456789ab through one input, and nand2_0123456789ab's inputs are a and b: name the one that the copies chain, as input = \"a\""
                .to_string()
        )
    );
}

#[test]
fn a_testbench_chains_a_childs_copies_through_the_childs_own_ports() {
    // A block of ports a, y, vdd and vss whose child X1 is a gate of two
    // inputs, a and b: `driver(dut(), child = part("X1"), input = "b")` chains the child's
    // module by the child's ports, the driver's ports a, b, y, vdd and vss,
    // its a held where the fixture holds it, not the block's four.
    let port = |name: &str| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(match name {
            "y" => port::Direction::OUTPUT,
            "vdd" | "vss" => port::Direction::INOUT,
            _ => port::Direction::INPUT,
        }),
        role: buffa::EnumValue::from(match name {
            "vdd" => port::Role::SUPPLY,
            "vss" => port::Role::GROUND,
            _ => port::Role::SIGNAL,
        }),
        ..Default::default()
    };
    let gate = Module {
        name: "nand2_0123456789ab".to_string(),
        kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ["a", "b", "y", "vdd", "vss"].map(port).to_vec(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let parent = Module {
        name: "and2_0123456789ab".to_string(),
        kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vdd", "vss"].map(port).to_vec(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X1".to_string(),
                module: gate.name.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let dut = compile::Fixture {
        testbench: MessageField::some(Package {
            top: parent.name.clone(),
            modules: vec![gate, parent],
            ..Default::default()
        }),
        ..Default::default()
    };
    let text = r#"driven = fixture(
    ground = net("vss"),
    elements = {
        "VDD": vsource(q("1 V"), at = (4, 4)),
        "VIN": vsource(q("0 V"), at = (4, 14)),
        "XDRIVER": driver(dut(), child = part("X1"), input = "b", at = (16, 10)),
        "DUT": dut(at = (28, 10)),
    },
    wires = [
        wire(net("src"), [term("VIN.p"), port("XDRIVER.b")]),
        wire(net("a"), [port("XDRIVER.y"), x(22), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("XDRIVER.vdd")),
        label(net("vdd"), at = port("XDRIVER.a")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("XDRIVER.vss")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
)

bench(
    measurements = {
        "levels": operating_point(driven, voltages = [net("y")]),
    },
)
"#;
    let bench = read_bench(text).expect("the bench reads");
    let pool = pool();
    let messages = messages(&pool);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let at = condition("tt", 1.0);
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: 1.0,
        local: &none,
        formulas: &values,
        block: None,
    };
    let found = built(&bench.fixtures[0], &scope, &dut, "test.bench").expect("the testbench");
    let package = found.testbench.as_option().expect("a testbench");
    let top = package
        .modules
        .iter()
        .find(|found| found.name == package.top)
        .expect("its top");
    let placed = netlist(top)
        .instances
        .iter()
        .find(|instance| instance.name == "XDRIVER")
        .expect("the driver");
    let connections: Vec<(&str, &str)> = placed
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    assert_eq!(
        connections,
        [
            ("a", "vdd"),
            ("b", "src"),
            ("vdd", "vdd"),
            ("vss", GROUND),
            ("y", "a")
        ]
    );
    let chain = package
        .modules
        .iter()
        .find(|found| found.name == placed.module)
        .expect("the chain");
    let ports: Vec<&str> = chain.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ports, ["a", "b", "y", "vdd", "vss"]);
    assert!(
        netlist(chain)
            .instances
            .iter()
            .all(|copy| copy.module == "nand2_0123456789ab")
    );
    // An empty child, of a model edited as a proto, names no child rather
    // than the block itself, whose copies would chain in its place.
    let mut edited = bench.fixtures[0].clone();
    for element in &mut edited.elements {
        if let Some(spec_format::model::element::Kind::Driver(driver)) = &mut element.kind
            && let Some(child) = driver.child.as_option_mut()
        {
            child.name.clear();
        }
    }
    assert_eq!(
        built(&edited, &scope, &dut, "test.bench").map(|_| ()),
        Err(format!(
            "test.bench: driven's XDRIVER's {}",
            "child, a child of the block under test, is empty: name one, as child = part(\"X1\"), or leave it out for the block itself"
        ))
    );
}

#[test]
fn an_inverters_chain_is_the_module_that_it_was() {
    // Its ports a, y, vdd and vss, its copies on a, n1, n2, n3 and y: the
    // chain of a gate of one input, named or not, is one module, so that an
    // inverter's testbench is what it was before a driver took an input.
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    let gate = Package {
        top: "gate".to_string(),
        modules: vec![Module {
            name: "gate".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("a", port::Direction::INPUT, port::Role::SIGNAL),
                port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let chain = crate::testbench::driver(&gate, "gate", None).expect("a chain");
    let ports: Vec<&str> = chain.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ports, ["a", "y", "vdd", "vss"]);
    let Some(module::Body::Netlist(copies)) = &chain.body else {
        panic!("a chain of no netlist");
    };
    assert_eq!(copies.nets, ["a", "n1", "n2", "n3", "vdd", "vss", "y"]);
    let first: Vec<(&str, &str)> = copies.instances[0]
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    assert_eq!(
        first,
        [("a", "a"), ("vdd", "vdd"), ("vss", "vss"), ("y", "n1")]
    );
    assert_eq!(
        crate::testbench::driver(&gate, "gate", Some("a")).expect("a chain"),
        chain
    );
}

#[test]
fn a_drivers_gate_is_the_block_or_a_child_that_it_places() {
    // A child, `child = part("X1")`, whose module the chain
    // copies, as the block's own is the block's.
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    let ports = vec![
        port("a", port::Direction::INPUT, port::Role::SIGNAL),
        port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
        port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
        port("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    let module = |name: &str, instances: Vec<Instance>| Module {
        name: name.to_string(),
        kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent = Package {
        top: "parent".to_string(),
        modules: vec![
            module("gate", Vec::new()),
            module(
                "parent",
                vec![Instance {
                    name: "X1".to_string(),
                    module: "gate".to_string(),
                    ..Default::default()
                }],
            ),
        ],
        ..Default::default()
    };
    let gate = |child: &str| crate::testbench::gate_module(&parent, child);
    assert_eq!(gate(""), Ok("parent".to_string()));
    assert_eq!(gate("X1"), Ok("gate".to_string()));
    assert_eq!(
        gate("X9"),
        Err("the block under test places no child X9: its children are X1".to_string())
    );
    let chain = crate::testbench::driver(&parent, "gate", None).expect("a chain");
    let Some(module::Body::Netlist(copies)) = &chain.body else {
        panic!("a chain of no netlist");
    };
    assert!(copies.instances.iter().all(|copy| copy.module == "gate"));
}

/// The block under test: a module of ports inp, out, vdd and vss.
pub(crate) fn dut() -> compile::Fixture {
    let ports = ["inp", "out", "vdd", "vss"].map(|name| Port {
        name: name.to_string(),
        ..Default::default()
    });
    let amp = Module {
        name: "amp_0123456789ab".to_string(),
        kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ports.to_vec(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["inp", "out", "vdd", "vss"].map(String::from).to_vec(),
            devices: vec![Device {
                name: "R1".to_string(),
                kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
                    a: "inp".to_string(),
                    b: "out".to_string(),
                    ohms: 1e3,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    compile::Fixture {
        testbench: MessageField::some(Package {
            top: amp.name.clone(),
            modules: vec![amp],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "amp_0123456789ab".to_string(),
            stress_scale: Some(1.0),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A message of `pool` named `full_name`, with `fields` set.
pub(crate) fn message(
    pool: &Arc<DescriptorPool>,
    full_name: &str,
    fields: Vec<(&str, Field)>,
) -> DynamicMessage {
    let mut found = DynamicMessage::new_by_name(pool.clone(), full_name).expect("the message");
    for (name, value) in fields {
        crate::plan::set(&mut found, name, value).expect("the field");
    }
    found
}

pub(crate) fn quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
    Field::Message(message(
        pool,
        "ledare.Quantity",
        vec![
            ("value", Field::F64(value)),
            ("unit", Field::String(unit.to_string())),
        ],
    ))
}

/// The block's parameters, its ratio left at its default, and its
/// requirements.
pub(crate) fn messages(pool: &Arc<DescriptorPool>) -> Messages {
    let parameters = message(
        pool,
        PARAMETERS,
        vec![
            ("bias_current", quantity(pool, 20.0, "uA")),
            ("fraction", Field::F64(0.25)),
        ],
    );
    let requirements = message(
        pool,
        REQUIREMENTS,
        vec![("load", quantity(pool, 1e-12, "F"))],
    );
    Messages::decode(
        pool.clone(),
        PARAMETERS,
        &parameters.encode_to_vec(),
        REQUIREMENTS,
        &requirements.encode_to_vec(),
    )
    .expect("the messages")
}

pub(crate) const BENCH: &str = r#"
follower = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),
        "CL": capacitor(r().load, at = (28, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("CL.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("CL.b")),
    ],
)

open = fixture(
    parameters = [level := parameter("V")],
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": isource(level / q("2 ohm"), at = (6, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
    ],
    labels = [
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {
        "gain": probe(
            follower,
            output = net("out"),
            sources = [source("VDD"), source("VIN")],
            start = q("1 kHz"),
            per_decade = 2 * p().ratio,
            inverted = True,
            scale = 0.1,
            label = "x",
            codes = [p().ratio, 2],
            weights = [0.1, 2],
        ),
        "nominal_gain": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "ss", temperature = 27, supply = 1.0),
        ),
        "open_gain": probe(testbench(open, level = condition().vdd / 4), output = net("out")),
        "grounded": probe(follower, output = net("vss")),
    },
)
"#;

pub(crate) fn spec_text(tests: &str) -> String {
    format!(
        r#"
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{{tests}}},
)
"#
    )
}

const TESTS: &str = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain, nominal := bench().nominal_gain],
            expect = [at_least(gain.gain, q("1 V/V"), label = "gain")],
        ),
        "open": test(
            measures = [open := bench().open_gain],
            expect = [at_least(open.gain, q("1 V/V"), label = "gain")],
        ),
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(gains.gain), q("1 V/V"), label = "sigma")],
        ),
        "slopes": test(
            measures = [gains := gradients(bench().gain)],
            expect = [at_most(threshold_sensitivity(gains.gain), q("1 m"), label = "slope")],
        ),
        "area": test(expect = [at_most(layout().area, q("1 m^2"), label = "area")]),
"#;

pub(crate) fn bench() -> Bench {
    read_bench(BENCH).expect("the tests' bench reads")
}

pub(crate) fn spec(tests: &str) -> Spec {
    read_spec(&spec_text(tests)).expect("the tests' spec reads")
}

pub(crate) fn probe(search: bool) -> MeasurementType {
    let role = |field: &str, reference: &str, repeated: bool| TypeRole {
        field: field.to_string(),
        reference: reference.to_string(),
        repeated,
    };
    MeasurementType {
        name: "probe".to_string(),
        parameters: "ledare.runner_test.ProbeParameters".to_string(),
        result: "ledare.runner_test.ProbeResult".to_string(),
        descriptors: descriptors(),
        roles: vec![
            role("output", "ledare.Net", false),
            role("sources", "ledare.Source", true),
            role("probes", "ledare.Probe", true),
            role("terminals", "ledare.Terminal", true),
        ],
        search,
        max_stages: if search { 3 } else { 1 },
    }
}

pub(crate) fn block() -> BlockUnderTest {
    BlockUnderTest {
        pdk: MessageField::some(pdk()),
        dut: MessageField::some(dut()),
        taken: vec![simulations_rust_proto::ledare::sim::TakenEstimate {
            name: "resistor".to_string(),
            figure: MessageField::some(q(0.5, "%*um")),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The calls and compile inputs that `tests` plans, by the type's name; or why it can't.
pub(crate) fn planned(
    tests: &str,
    types: &[MeasurementType],
    stages: u32,
    unsimulated: &[String],
) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    planned_of(BENCH, &spec_text(tests), types, stages, unsimulated)
}

/// The calls and compile inputs that `tests` plans, by the type's name, of
/// each test that `kept` names only the samples whose seeds it lists
/// (`plan_kept`); or why it can't.
fn planned_kept(
    tests: &str,
    types: &[MeasurementType],
    stages: u32,
    kept: &BTreeMap<String, Vec<u32>>,
) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    let pool = pool();
    let messages = messages(&pool);
    let bench = read_bench(BENCH).expect("the bench reads");
    let spec = read_spec(&spec_text(tests)).expect("the spec reads");
    let block = block();
    plan_kept(
        &Check {
            bench: &bench,
            spec: &spec,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool,
            types,
            block: &block,
            messages: &messages,
            stages,
            unsimulated: &[],
            defers_layout: false,
        },
        &Own {
            seeds: kept.clone(),
            ..Own::default()
        },
    )
}

/// The calls and compile inputs that the bench `bench` and the spec `spec`,
/// files' texts, plan, by the type's name; or why they can't.
fn planned_of(
    bench: &str,
    spec: &str,
    types: &[MeasurementType],
    stages: u32,
    unsimulated: &[String],
) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    let pool = pool();
    planned_given(bench, spec, types, stages, unsimulated, &messages(&pool))
}

/// `planned_of`, of the block's messages `messages`.
fn planned_given(
    bench: &str,
    spec: &str,
    types: &[MeasurementType],
    stages: u32,
    unsimulated: &[String],
    messages: &Messages,
) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    let pool = pool();
    let bench = read_bench(bench).expect("the bench reads");
    let spec = read_spec(spec).expect("the spec reads");
    let block = block();
    plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool,
        types,
        block: &block,
        messages,
        stages,
        unsimulated,
        defers_layout: false,
    })
}

/// The formulas of a file that binds none.
pub(crate) fn no_formulas() -> Formulas {
    Formulas::of(&[], "test.bench").expect("no formulas")
}

pub(crate) fn condition(corner: &str, supply_scale: f64) -> Condition {
    Condition {
        corner: corner.to_string(),
        supply_scale,
        ..Condition::default()
    }
}

#[test]
fn the_cap_is_the_least_figure_that_the_supply_bounds() {
    let cap = supply_cap(&pdk()).expect("a PDK").expect("a cap");
    assert_eq!((cap.nominal, cap.highest), (1.8, 1.95));
    assert_eq!(cap.scale(), 1.95 / 1.8);
    assert!(cap.lowers(1.1));
    assert!(!cap.lowers(1.0));
}

#[test]
fn a_tests_axes_resolve_in_order_and_the_cap_makes_two_one() {
    let found =
        resolve(&Expanded::product(&spec(TESTS).tests[0].conditions), &pdk()).expect("conditions");
    let cap = 1.95 / 1.8;
    // 1.1 and 1.2 of the nominal supply are both above the cap, which makes
    // them one condition at each corner.
    assert_eq!(
        found,
        vec![
            condition("tt", 1.0),
            condition("tt", cap),
            condition("ss", 1.0),
            condition("ss", cap),
        ]
    );
}

#[test]
fn a_sum_of_conditions_resolves_as_conditions_py_joins_and_multiplies() {
    // A formula of a sum multiplied on either side, and a test's own sum:
    // each product's conditions after those before it, and a factor that
    // is a sum its conditions in their order for each condition before it,
    // as conditions.py's `+` and `*` make them; the cap makes two of two
    // products one.
    let area = r#"expect = [at_most(layout().area, q("1 m^2"), label = "area")]"#;
    let text = format!(
        "matching = corners(\"tt\") * temperatures(-40, 27) + corners(\"ff\")\n{}",
        spec_text(&format!(
            r#"
        "left": test(conditions = supplies(0.9, 1.0) * matching, {area}),
        "right": test(conditions = matching * supplies(0.9, 1.0), {area}),
        "own": test(conditions = corners("tt") * supplies(1.1) + corners("ss") + corners("tt") * supplies(1.2), {area}),
"#
        )),
    );
    let spec = read_spec(&text).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("the formulas expand");
    let resolved = |index: usize| {
        let test = &spec.tests[index];
        let expanded = formulas
            .expanded(&test.conditions, &test.added, "spec")
            .expect("the conditions expand");
        resolve(&expanded, &pdk()).expect("conditions")
    };
    let at = |corner: &str, temperature_c: f64, supply_scale: f64| Condition {
        temperature_c,
        ..condition(corner, supply_scale)
    };
    let nominal = Condition::default().temperature_c;
    assert_eq!(
        resolved(0),
        [
            at("tt", -40.0, 0.9),
            at("tt", 27.0, 0.9),
            at("ff", nominal, 0.9),
            at("tt", -40.0, 1.0),
            at("tt", 27.0, 1.0),
            at("ff", nominal, 1.0),
        ]
    );
    assert_eq!(
        resolved(1),
        [
            at("tt", -40.0, 0.9),
            at("tt", -40.0, 1.0),
            at("tt", 27.0, 0.9),
            at("tt", 27.0, 1.0),
            at("ff", nominal, 0.9),
            at("ff", nominal, 1.0),
        ]
    );
    let cap = 1.95 / 1.8;
    assert_eq!(resolved(2), [condition("tt", cap), condition("ss", 1.0)]);
}

#[test]
fn a_test_without_axes_is_at_the_nominal_condition_and_an_axis_without_names_at_all() {
    assert_eq!(
        resolve(&Expanded::product(&[]), &pdk()).expect("conditions"),
        vec![Condition::default()]
    );
    let spec = spec(
        r#""all": test(conditions = corners() * passive_corners(), expect = [at_most(layout().area, q("1 m^2"), label = "area")]),"#,
    );
    let found = resolve(&Expanded::product(&spec.tests[0].conditions), &pdk()).expect("conditions");
    assert_eq!(found.len(), 25);
    assert_eq!(
        (found[1].corner.as_str(), found[1].passive_corner.as_str()),
        ("tt", "ll")
    );
    assert_eq!(found[24].corner, "sf");
}

#[test]
fn populations_are_conditions_py_s() {
    let at = condition("ss", 0.9);
    let samples = monte_carlo(&at, 3, None);
    assert_eq!(
        samples
            .iter()
            .map(|s| (s.sample, s.mismatch, s.process))
            .collect::<Vec<_>>(),
        [(1, true, false), (2, true, false), (3, true, false)]
    );
    assert!(
        samples
            .iter()
            .all(|s| s.corner == "ss" && s.supply_scale == 0.9)
    );
    let cases = gradients(&at);
    assert_eq!(cases.len(), 16);
    let first = cases[0].gradient.as_ref().expect("a gradient");
    assert_eq!(
        (
            first.parameter,
            first.polarity,
            first.dx,
            first.dy,
            first.size
        ),
        ("threshold", "nmos", 1.0, 0.0, 10.0)
    );
    let last = cases[15].gradient.as_ref().expect("a gradient");
    assert_eq!(
        (last.parameter, last.polarity, last.dx, last.dy, last.size),
        ("current_factor", "pmos", 0.0, 1.0, -10.0)
    );
}

#[test]
fn an_instances_own_condition_sets_what_it_states_and_caps_its_supply() {
    let bench = bench();
    let at = bench.measurements[1].at.as_option().expect("an override");
    let cap = supply_cap(&pdk()).expect("a PDK").expect("a cap");
    let found = overridden(&condition("ff", 1.2), at, Some(&cap));
    assert_eq!(found, condition("ss", 1.0));
    let sample = Condition {
        sample: 4,
        mismatch: true,
        temperature_c: 125.0,
        ..condition("ff", 0.9)
    };
    let found = overridden(&sample, at, Some(&cap));
    assert_eq!(
        (found.sample, found.temperature_c, found.supply_scale),
        (4, 27.0, 1.0)
    );
    // An explicit supply above the PDK's cap is lowered to the cap; one at
    // or below it, or on a PDK without a cap, stays as stated.
    let above = spec_format::model::ConditionOverride {
        supply: Some(1.2),
        ..at.clone()
    };
    assert_eq!(
        overridden(&sample, &above, Some(&cap)).supply_scale,
        cap.scale()
    );
    assert_eq!(overridden(&sample, &above, None).supply_scale, 1.2);
    let exact = spec_format::model::ConditionOverride {
        supply: Some(cap.scale()),
        ..at.clone()
    };
    assert_eq!(
        overridden(&sample, &exact, Some(&cap)).supply_scale,
        cap.scale()
    );
    let no_supply = spec_format::model::ConditionOverride {
        supply: None,
        ..at.clone()
    };
    assert_eq!(
        overridden(&sample, &no_supply, Some(&cap)).supply_scale,
        0.9
    );
}

#[test]
fn plan_caps_explicit_measurement_supply_to_pdk_limit() {
    // On a PDK whose voltage cap is 1.95 V (1.95 / 1.8 of nominal), an
    // explicit `at = pvt(supply = 1.2)` is lowered to the cap in both the
    // call's condition and the built fixture's `condition().vdd`, while one
    // at or below the cap stays as stated.
    let cap = supply_cap(&pdk()).expect("a PDK").expect("a cap");
    let high_bench = BENCH.replace(
        "\"grounded\": probe(follower, output = net(\"vss\")),",
        r#""grounded": probe(follower, output = net("vss")),
        "high_gain": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "ff", temperature = 125, supply = 1.2),
        ),
        "at_cap_gain": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "tt", temperature = 27, supply = 1.0833333333333333),
        ),"#,
    );
    let spec = spec_text(
        r#"
        "explicit": test(
            conditions = corners("tt"),
            measures = [
                high := bench().high_gain,
                at_cap := bench().at_cap_gain,
                low := bench().nominal_gain,
            ],
            expect = [at_least(high.gain, q("1 V/V"), label = "gain")],
        ),
"#,
    );
    let found = planned_of(&high_bench, &spec, &[probe(false)], 1, &[]).expect("plan succeeds");
    let inputs = &found["probe"].compile_inputs;
    let call_for = |measure: &str| {
        inputs
            .calls
            .iter()
            .find(|c| c.id == format!("explicit/0/{measure}/0"))
            .unwrap_or_else(|| panic!("missing call for {measure}"))
    };
    let vdd_of = |fixture_name: &str| -> f64 {
        let fixture = &inputs.fixtures[fixture_name];
        let pkg = fixture.testbench.as_option().expect("a package");
        let top = pkg
            .modules
            .iter()
            .find(|m| m.name == pkg.top)
            .expect("top module");
        let Some(device::Kind::VoltageSource(vdd)) = &netlist(top).devices[1].kind else {
            panic!("VDD is no voltage source");
        };
        vdd.value.as_option().expect("VDD value").dc
    };
    let high = call_for("high");
    assert_eq!(
        high.condition
            .as_option()
            .and_then(|c| c.supply_scale.as_option())
            .and_then(|q| q.value),
        Some(cap.scale())
    );
    assert_eq!(vdd_of(&high.fixture), cap.highest);
    let at_cap = call_for("at_cap");
    assert_eq!(
        at_cap
            .condition
            .as_option()
            .and_then(|c| c.supply_scale.as_option())
            .and_then(|q| q.value),
        Some(1.0833333333333333)
    );
    assert_eq!(vdd_of(&at_cap.fixture), cap.highest);
    let low = call_for("low");
    assert_eq!(
        low.condition
            .as_option()
            .and_then(|c| c.supply_scale.as_option())
            .and_then(|q| q.value),
        Some(1.0)
    );
    assert_eq!(vdd_of(&low.fixture), 1.8);
}

#[test]
fn a_condition_crosses_with_every_field() {
    let found = gradients(&condition("fs", 0.9))[2].proto();
    assert_eq!(found.corner, "fs");
    assert_eq!(found.passive_corner, "tt");
    assert_eq!(found.supply_class, "core");
    assert_eq!(found.supply_scale.as_option(), Some(&q(0.9, "1")));
    assert_eq!(found.temperature.as_option(), Some(&q(27.0, "degC")));
    let gradient = found.gradient.as_option().expect("a gradient");
    assert_eq!(
        (gradient.polarity.as_str(), gradient.dx, gradient.dy),
        ("nmos", 0.0, 1.0)
    );
    assert_eq!(
        gradient.size,
        Some(compile::gradient::Size::Threshold(Box::new(q(10.0, "V/m"))))
    );
}

/// The follower's testbench at `at`.
fn follower(at: &Condition) -> compile::Fixture {
    follower_with_load("capacitor(r().load)", at).expect("the testbench")
}

/// The follower's testbench at `at`, its load CL the element `load`.
fn follower_with_load(load: &str, at: &Condition) -> Result<compile::Fixture, String> {
    follower_around(load, at, &dut())
}

/// The follower's testbench at the typical corner around `dut`, the block
/// under test as a fixture of it alone, which carries what `dut` carries
/// beside its circuit.
pub(crate) fn follower_of(dut: &compile::Fixture) -> compile::Fixture {
    follower_around("capacitor(r().load)", &condition("tt", 1.0), dut).expect("the testbench")
}

/// The follower's testbench at `at` around `dut`, its load CL the element
/// `load`.
fn follower_around(
    load: &str,
    at: &Condition,
    dut: &compile::Fixture,
) -> Result<compile::Fixture, String> {
    follower_given(load, at, dut, &messages(&pool()))
}

/// The follower's testbench at `at` around `dut`, its load CL the element
/// `load`, of the block's parameters and requirements `messages`.
fn follower_given(
    load: &str,
    at: &Condition,
    dut: &compile::Fixture,
    messages: &Messages,
) -> Result<compile::Fixture, String> {
    let given = r#""CL": capacitor(r().load, at = (28, 14))"#;
    assert!(BENCH.contains(given));
    let placed = format!(
        "{}, at = (28, 14))",
        load.strip_suffix(')').expect("a call")
    );
    let bench =
        read_bench(&BENCH.replace(given, &format!(r#""CL": {placed}"#))).expect("the bench reads");
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages,
        condition: at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &none,
        formulas: &values,
        block: None,
    };
    built(&bench.fixtures[0], &scope, dut, "test.bench")
}

fn netlist(module: &Module) -> &Netlist {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("{} has no netlist", module.name),
    }
}

#[test]
fn a_testbench_is_built_as_netlist_build_builds_one() {
    let found = follower(&condition("tt", 0.9));
    assert_eq!(found.annotated, dut().annotated);
    let package = found.testbench.as_option().expect("a package");
    let names: Vec<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names.len(), 2);
    assert_eq!(names[0], "amp_0123456789ab");
    assert!(package.top.starts_with("testbench_"));
    assert_eq!(package.top.len(), "testbench_".len() + 12);
    let top = &package.modules[1];
    assert_eq!(top.name, package.top);
    assert_eq!(top.kind.as_known(), Some(module::Kind::TESTBENCH));
    assert_eq!(top.ports.len(), 1);
    assert_eq!(top.ports[0].name, GROUND);
    let netlist = netlist(top);
    // The ground, vss, is the testbench's gnd, and the nets are sorted.
    assert_eq!(netlist.nets, ["gnd", "inp", "out", "vdd"]);
    assert_eq!(
        netlist.instances,
        vec![Instance {
            name: "DUT".to_string(),
            module: "amp_0123456789ab".to_string(),
            connections: [
                ("inp", "inp"),
                ("out", "out"),
                ("vdd", "vdd"),
                ("vss", "gnd")
            ]
            .map(|(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .to_vec(),
            ..Default::default()
        }]
    );
    let devices: Vec<&str> = netlist.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(devices, ["CL", "VDD", "VIN"]);
    let Some(device::Kind::VoltageSource(vin)) = &netlist.devices[2].kind else {
        panic!("VIN is no voltage source");
    };
    let value = vin.value.as_option().expect("its value");
    // condition().vdd / 2 at 0.9 of 1.8 V, computed as Python computes it.
    assert_eq!(value.dc, 1.8 * 0.9 / 2.0);
    assert_eq!(value.ac_magnitude, 1.0);
    assert_eq!((vin.p.as_str(), vin.n.as_str()), ("inp", "gnd"));
    let Some(device::Kind::IdealCapacitor(load)) = &netlist.devices[0].kind else {
        panic!("CL is no capacitor");
    };
    assert_eq!(load.farads, 1e-12);
}

/// The block's requirements with lists and maps of loads: `loads` of 1 pF,
/// 2 pF and 3 pF, the first and the last stated in pF; `named_loads`, a
/// heavy one of 5 pF; and `load_groups`, whose two loads, 1 pF and 2 pF,
/// lie at paths whose parts joined by dots would be one,
/// `load_groups["a"].loads["b].loads.[c"]` and
/// `load_groups["a].loads.[b"].loads["c"]`; and `lengths`, of 100 nm and
/// 0.25 um.
pub(crate) fn listed_requirements(pool: &Arc<DescriptorPool>) -> DynamicMessage {
    let loads = [(1.0, "pF"), (2e-12, "F"), (3.0, "pF")]
        .map(|(value, unit)| quantity(pool, value, unit))
        .to_vec();
    let map = |entries: Vec<(&str, Field)>| {
        Field::Map(MapValue::from_entries(
            entries
                .into_iter()
                .map(|(key, value)| (MapKey::String(key.to_string()), value))
                .collect(),
        ))
    };
    let group = |key: &str, farads: f64| {
        Field::Message(message(
            pool,
            "ledare.runner_test.LoadGroup",
            vec![("loads", map(vec![(key, quantity(pool, farads, "F"))]))],
        ))
    };
    message(
        pool,
        REQUIREMENTS,
        vec![
            ("loads", Field::List(loads)),
            (
                "named_loads",
                map(vec![("heavy", quantity(pool, 5.0, "pF"))]),
            ),
            (
                "load_groups",
                map(vec![
                    ("a", group("b].loads.[c", 1e-12)),
                    ("a].loads.[b", group("c", 2e-12)),
                ]),
            ),
            (
                "lengths",
                Field::List(vec![
                    Field::Message(message(
                        pool,
                        "ledare.Length",
                        vec![("nm", Field::I64(100))],
                    )),
                    Field::Message(message(
                        pool,
                        "ledare.Length",
                        vec![("um", Field::F64(0.25))],
                    )),
                ]),
            ),
        ],
    )
}

#[test]
fn a_testbench_reads_an_element_of_a_list_of_the_blocks() {
    // The requirements' loads, of which CL reads one by its position, from
    // the end where it is negative, in the unit that the file states it in,
    // and its named loads, of which CL reads one by its key.
    let pool = pool();
    let parameters = message(&pool, PARAMETERS, vec![]);
    let requirements = listed_requirements(&pool);
    let messages = Messages::decode(
        pool.clone(),
        PARAMETERS,
        &parameters.encode_to_vec(),
        REQUIREMENTS,
        &requirements.encode_to_vec(),
    )
    .expect("the messages");
    let at = condition("tt", 1.0);
    let farads = |load: &str| {
        let found = follower_given(load, &at, &dut(), &messages).expect(load);
        let top = &found.testbench.as_option().expect("a package").modules[1];
        let Some(device::Kind::IdealCapacitor(load)) = &netlist(top).devices[0].kind else {
            panic!("CL is no capacitor");
        };
        load.farads
    };
    assert_eq!(farads("capacitor(r().loads[1])"), 2e-12);
    assert_eq!(farads("capacitor(r().loads[-1])"), 3e-12);
    assert_eq!(
        farads("capacitor(r().loads[0] + r().loads[1])"),
        1e-12 + 2e-12
    );
    assert_eq!(farads("capacitor(r().named_loads[\"heavy\"])"), 5e-12);
    // Two paths whose parts joined by dots would be one each read their
    // own load.
    let a = r#"r().load_groups["a"].loads["b].loads.[c"]"#;
    let b = r#"r().load_groups["a].loads.[b"].loads["c"]"#;
    assert_eq!(farads(&format!("capacitor({a})")), 1e-12);
    assert_eq!(farads(&format!("capacitor({b})")), 2e-12);
    assert_eq!(farads(&format!("capacitor({a} + {b})")), 1e-12 + 2e-12);
    // An exact length, read whole in its whole nanometres.
    assert_eq!(farads(r#"capacitor(r().lengths[0] * q("1 F/m"))"#), 1e-7);
    assert_eq!(farads(r#"capacitor(r().lengths[-1] * q("1 F/m"))"#), 2.5e-7);
    // A position that the file's list hasn't, which the checker, reading
    // no file, can't refuse.
    for (load, element) in [
        ("capacitor(r().loads[3])", 3),
        ("capacitor(r().loads[-4])", -4),
    ] {
        let why = follower_given(load, &at, &dut(), &messages).expect_err(load);
        assert!(
            why.contains(&format!("r().loads has no element [{element}]: it has 3")),
            "{load}: {why}"
        );
    }
    let why = follower_given(
        r#"capacitor(r().lengths[0].nm * q("1 F"))"#,
        &at,
        &dut(),
        &messages,
    )
    .expect_err("a field of a length");
    assert!(
        why.contains("r().lengths[0] is a length, which has no fields"),
        "{why}"
    );
    let why = follower_given(
        "capacitor(r().named_loads[\"light\"])",
        &at,
        &dut(),
        &messages,
    )
    .expect_err("a key that the map lacks");
    assert!(
        why.contains("r().named_loads[\"light\"] isn't set"),
        "{why}"
    );
}

#[test]
fn a_sources_pulse_is_built_as_parts_py_makes_one() {
    let pool = pool();
    let messages = messages(&pool);
    let given = r#""VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),"#;
    let pulsed = r#""VIN": vsource(q("0 V"), transient = pulse(q("0 V"), condition().vdd, delay = q("1e-9 s"), rise = q("100 ps"), fall = q("100e-12 s"), width = q("11e-9 s") - q("1e-9 s") - q("100e-12 s"), period = 2 * q("21e-9 s")), at = (6, 14)),"#;
    assert!(BENCH.contains(given));
    let bench = read_bench(&BENCH.replace(given, pulsed)).expect("the bench reads");
    let at = condition("tt", 0.9);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &none,
        formulas: &values,
        block: None,
    };
    let found = built(&bench.fixtures[0], &scope, &dut(), "test.bench").expect("the testbench");
    let package = found.testbench.as_option().expect("a package");
    let top = &package.modules[1];
    let Some(device::Kind::VoltageSource(vin)) = &netlist(top).devices[2].kind else {
        panic!("VIN is no voltage source");
    };
    // `parts.vsource(0, transient=parts.pulse(0, vdd, delay_s=1e-9, ...))`:
    // each figure in its field, in s, as the bench computes it, and the
    // zeros left out of the message as Python's are.
    assert_eq!(
        vin.value.as_option(),
        Some(&SourceValue {
            transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
                pulsed: 1.8 * 0.9,
                delay_s: 1e-9,
                rise_s: 1e-10,
                fall_s: 100e-12,
                width_s: 11e-9 - 1e-9 - 100e-12,
                period_s: 2.0 * 21e-9,
                ..Default::default()
            }))),
            ..Default::default()
        })
    );
    // Its waveform is the testbench's content, and so in its name.
    assert_ne!(package.top, follower(&at).testbench.top);
}

/// The follower's testbench at nominal, its input VIN a source of 0 V
/// whose transient is the pulse whose keywords `times` writes after its
/// levels, its delay first.
fn pulsed(times: &str) -> Result<compile::Fixture, String> {
    let pool = pool();
    let messages = messages(&pool);
    let given = r#""VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),"#;
    assert!(BENCH.contains(given));
    let pulsed = format!(
        r#""VIN": vsource(q("0 V"), transient = pulse(q("0 V"), condition().vdd, delay = q("1e-9 s"), {times}), at = (6, 14)),"#
    );
    let bench = read_bench(&BENCH.replace(given, &pulsed)).expect("the bench reads");
    let at = condition("tt", 0.9);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &none,
        formulas: &values,
        block: None,
    };
    built(&bench.fixtures[0], &scope, &dut(), "test.bench")
}

#[test]
fn a_pulse_whose_times_ngspice_would_replace_is_refused() {
    // Its times as they evaluate where its fixture is built, at its
    // condition: a width that a formula leaves negative, as the buck
    // stage's low side's of a duty cycle that leaves its gate less than an
    // edge, which ngspice would replace with the transient's stop, or of
    // 0, a pulse that never holds its level; and a rise, a fall or a
    // period that isn't positive, which it would replace with its time
    // step or the stop.
    let refused = |times: &str| pulsed(times).expect_err("the pulse is refused");
    let whole = |rise: &str, fall: &str, width: &str, period: &str| {
        format!("rise = {rise}, fall = {fall}, width = {width}, period = {period}")
    };
    let ps = |picoseconds: &str| format!(r#"q("{picoseconds} ps")"#);
    assert!(pulsed(&whole(&ps("100"), &ps("100"), &ps("400"), &ps("1000"))).is_ok());
    assert_eq!(
        refused(&whole(
            &ps("100"),
            &ps("100"),
            &format!("{} - {}", ps("100"), ps("100")),
            &ps("1000")
        )),
        "test.bench: follower's VIN's pulse's width is 0e0 s, a pulse that never holds its pulsed level: a pulse's rise, fall, width and period are each more than 0 s"
    );
    let negative = refused(&whole(
        &ps("100"),
        &ps("100"),
        &format!("{} - {}", ps("100"), ps("125")),
        &ps("1000"),
    ));
    assert!(
        negative.starts_with("test.bench: follower's VIN's pulse's width is -"),
        "{negative}"
    );
    assert!(
        negative.ends_with(" s, which ngspice would replace with the transient's stop: a pulse's rise, fall, width and period are each more than 0 s"),
        "{negative}"
    );
    for (times, keyword, replaced) in [
        (
            whole(&ps("0"), &ps("100"), &ps("400"), &ps("1000")),
            "rise",
            "its time step",
        ),
        (
            whole(&ps("100"), &ps("-1"), &ps("400"), &ps("1000")),
            "fall",
            "its time step",
        ),
        (
            whole(&ps("100"), &ps("100"), &ps("400"), &ps("0")),
            "period",
            "the transient's stop",
        ),
    ] {
        let why = refused(&times);
        assert!(
            why.starts_with(&format!(
                "test.bench: follower's VIN's pulse's {keyword} is "
            )),
            "{why}"
        );
        assert!(
            why.contains(&format!("which ngspice would replace with {replaced}")),
            "{why}"
        );
    }
}

/// The follower's testbench at nominal, its input VIN a source of 0 V
/// whose transient is the piecewise linear waveform of `points`.
fn stepped(points: &str) -> Result<compile::Fixture, String> {
    let pool = pool();
    let messages = messages(&pool);
    let given = r#""VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),"#;
    assert!(BENCH.contains(given));
    let stepped = format!(
        r#""VIN": vsource(q("0 V"), transient = piecewise_linear([{points}]), at = (6, 14)),"#
    );
    let bench = read_bench(&BENCH.replace(given, &stepped)).expect("the bench reads");
    let at = condition("tt", 0.9);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &none,
        formulas: &values,
        block: None,
    };
    built(&bench.fixtures[0], &scope, &dut(), "test.bench")
}

#[test]
fn a_sources_piecewise_linear_waveform_is_built_as_parts_py_makes_one() {
    let found = stepped(
        r#"(q("0 s"), q("0 V")), (q("2.5e-9 s"), q("0 V")), (q("2.5e-9 s") + q("100 ps"), condition().vdd / 2)"#,
    )
    .expect("the testbench");
    let package = found.testbench.as_option().expect("a package");
    let Some(device::Kind::VoltageSource(vin)) = &netlist(&package.modules[1]).devices[2].kind
    else {
        panic!("VIN is no voltage source");
    };
    // `parts.vsource(0, transient=[(0.0, 0.0), (2.5e-9, 0.0), (2.5e-9 +
    // 1e-10, vdd / 2)])`: each point's figures in its fields, in s and in
    // V, as the bench computes them, in their order, and the zeros left out
    // of the message as Python's are.
    let point = |time_s: f64, value: f64| piecewise_linear::Point {
        time_s,
        value,
        ..Default::default()
    };
    assert_eq!(
        vin.value.as_option(),
        Some(&SourceValue {
            transient: Some(source_value::Transient::Pwl(Box::new(PiecewiseLinear {
                points: vec![
                    point(0.0, 0.0),
                    point(2.5e-9, 0.0),
                    point(2.5e-9 + 100e-12, 1.8 * 0.9 / 2.0),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        })
    );
}

#[test]
fn a_piecewise_linear_waveform_whose_times_are_out_of_order_is_refused() {
    // As validate.py holds a PiecewiseLinear's times, sorted, as they
    // evaluate where the fixture is built; two at one time are a step, in
    // order.
    assert!(
        stepped(r#"(q("0 s"), q("0 V")), (q("1 ns"), q("0 V")), (q("1 ns"), q("1 V"))"#).is_ok()
    );
    let refused = stepped(r#"(q("0 s"), q("0 V")), (q("2 ns"), q("0 V")), (q("1 ns"), q("1 V"))"#)
        .expect_err("the waveform is refused");
    assert!(
        refused.starts_with("test.bench: follower's testbench is an invalid circuit:"),
        "{refused}"
    );
    assert!(
        refused.ends_with("/VIN: PWL times must be non-empty and sorted"),
        "{refused}"
    );
}

#[test]
fn a_sources_ac_phase_reaches_its_value_in_degrees() {
    // As circuit.proto's SourceValue holds it, of a quantity of an angle in
    // any unit of it: a differential pair's negative input's 180 degrees.
    let phased = |phase: &str| {
        let pool = pool();
        let messages = messages(&pool);
        let given = r#""VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14))"#;
        assert!(BENCH.contains(given));
        let bench = read_bench(&BENCH.replace(
            given,
            &format!(
                r#""VIN": vsource(condition().vdd / 2, ac = q("1 V"), ac_phase = {phase}, at = (6, 14))"#
            ),
        ))
        .expect("the bench reads");
        let none = BTreeMap::new();
        let formulas = no_formulas();
        let values = Values::new(&formulas, "test.bench");
        let at = condition("tt", 0.9);
        let scope = Scope {
            messages: &messages,
            condition: &at,
            vdd: at.vdd(&pdk()).expect("a supply"),
            local: &none,
            formulas: &values,
            block: None,
        };
        let found = built(&bench.fixtures[0], &scope, &dut(), "test.bench").expect("it builds");
        let package = found.testbench.as_option().expect("a package");
        let netlist = netlist(&package.modules[1]);
        let Some(device::Kind::VoltageSource(vin)) = &netlist.devices[2].kind else {
            panic!("VIN is no voltage source");
        };
        let value = vin.value.as_option().expect("its value").clone();
        (value.ac_magnitude, value.ac_phase_degrees)
    };
    assert_eq!(phased(r#"q("180 deg")"#), (1.0, 180.0));
    assert_eq!(phased(r#"q("0.5 rad")"#).1, 0.5_f64.to_degrees());
}

#[test]
fn a_testbench_is_named_by_its_content() {
    let at = condition("tt", 0.9);
    assert_eq!(follower(&at), follower(&at));
    // Another corner is another condition, but not another testbench.
    assert_eq!(follower(&at), follower(&condition("ss", 0.9)));
    let (one, other) = (follower(&at), follower(&condition("tt", 1.0)));
    let name = |fixture: &compile::Fixture| fixture.testbench.as_option().map(|p| p.top.clone());
    assert_ne!(name(&one), name(&other));
    // The name is the hash of the content without the name.
    let package = one.testbench.as_option().expect("a package");
    let digest = module_hash(package, &package.top).expect("a hash");
    assert_eq!(Some(format!("testbench_{}", &digest[..12])), name(&one));
    assert_eq!(digest.len(), 64);
}

#[test]
fn a_fixtures_own_parameters_reach_its_values() {
    let pool = pool();
    let messages = messages(&pool);
    let bench = bench();
    let at = condition("tt", 1.0);
    let local = BTreeMap::from([("level".to_string(), Value::new(0.45, "V"))]);
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: 1.8,
        local: &local,
        formulas: &values,
        block: None,
    };
    let found = built(&bench.fixtures[1], &scope, &dut(), "test.bench").expect("the testbench");
    let package = found.testbench.as_option().expect("a package");
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("its top");
    let vin = &netlist(top).devices[1];
    let Some(device::Kind::CurrentSource(source)) = &vin.kind else {
        panic!("VIN is no current source");
    };
    // 0.45 V over 2 ohm, in A.
    assert_eq!(source.value.as_option().map(|v| v.dc), Some(0.45 / 2.0));
}

/// What an expression reads of a condition has no passive corner, on which
/// a sign-off pool relies where the conditions that differ only in their
/// passive corner share one simulation (signoff/measure/layout_pool.rs's
/// `pooled`), as a spec's hooks build their benches, transients, periods
/// and steered inputs of it: the scope refuses `condition().passive_corner`,
/// and gives each name that it reads of a condition alike at two
/// conditions that differ only in it.
#[test]
fn the_scope_reads_no_passive_corner() {
    let pool = pool();
    let messages = messages(&pool);
    let typical = condition("tt", 1.0);
    let other = Condition {
        passive_corner: "ll".to_string(),
        ..typical.clone()
    };
    assert_ne!(typical, other);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = |at| Scope {
        messages: &messages,
        condition: at,
        vdd: 1.8,
        local: &none,
        formulas: &values,
        block: None,
    };
    let path = |dotted: &str| -> Vec<String> { dotted.split('.').map(String::from).collect() };
    for at in [&typical, &other] {
        assert!(
            scope(at)
                .value(&path("condition().passive_corner"))
                .is_err()
        );
    }
    for name in [
        "condition().vdd",
        "condition().temperature",
        "condition().supply_scale",
        "condition().sample",
    ] {
        let found = scope(&typical).named(&path(name));
        assert!(found.is_ok(), "{name}");
        assert_eq!(found, scope(&other).named(&path(name)), "{name}");
    }
}

#[test]
fn a_name_reads_the_blocks_messages_and_an_unset_number_its_default() {
    let pool = pool();
    let messages = messages(&pool);
    let at = condition("tt", 1.0);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: 1.8,
        local: &none,
        formulas: &values,
        block: None,
    };
    let path = |dotted: &str| -> Vec<String> { dotted.split('.').map(String::from).collect() };
    assert_eq!(
        scope.value(&path("p().bias_current")),
        Ok(Value::new(20.0, "uA"))
    );
    assert_eq!(scope.value(&path("p().ratio")), Ok(Value::new(3.0, "1")));
    assert_eq!(
        scope.value(&path("p().fraction")),
        Ok(Value::new(0.25, "1"))
    );
    assert_eq!(scope.value(&path("r().load")), Ok(Value::new(1e-12, "F")));
    assert_eq!(
        scope.value(&path("condition().vdd")),
        Ok(Value::new(1.8, "V"))
    );
    assert_eq!(
        scope.value(&path("condition().temperature")),
        Ok(Value::new(27.0, "degC"))
    );
    assert!(scope.value(&path("p().nothing")).is_err());
    assert!(scope.value(&path("condition().corner")).is_err());
    let expression = spec_format::model::Expression {
        text: "p().bias_current * (1 + p().ratio)".to_string(),
        ..Default::default()
    };
    // In the unit of the file's value, as the Python reads it.
    assert_eq!(
        evaluated(&expression, &scope, "test.bench"),
        Ok(Value::new(20.0 * 4.0, "uA"))
    );
}

#[test]
fn a_name_reads_the_blocks_schematics_mosfets_multipliers() {
    // The source schematic's MOSFETs, as a check's loading reads them of
    // the block under test's package (load.rs, `mosfets`): of a netlist's
    // devices, the MOSFETs alone, each its multiplier.
    let mosfet = |name: &str, multiplier: i32| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "out".to_string(),
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut schematic = dut().testbench.as_option().expect("a package").clone();
    let Some(module::Body::Netlist(netlist)) = &mut schematic.modules[0].body else {
        panic!("a netlist");
    };
    netlist.devices.push(mosfet("M0", 2));
    netlist.devices.push(mosfet("M3", 4));
    let found = crate::load::mosfets(&schematic);
    assert_eq!(
        found,
        BTreeMap::from([("M0".to_string(), 2), ("M3".to_string(), 4)])
    );
    let pool = pool();
    let at = condition("tt", 1.0);
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let path = |dotted: &str| -> Vec<String> {
        let (word, rest) = dotted.split_once("().").expect("a word");
        let mut parts = vec![format!("{word}()")];
        for part in rest.split('.') {
            match part.split_once('[') {
                Some((field, key)) => {
                    parts.push(field.to_string());
                    parts.push(format!("[{}]", key.trim_end_matches(']').trim_matches('"')));
                }
                None => parts.push(part.to_string()),
            }
        }
        parts
    };
    let read = path("schematic().mosfets[\"M3\"].multiplier");
    // A number, as the checker types it, in a bench's expression too.
    let with = messages(&pool).with_mosfets(found);
    let scope = Scope {
        messages: &with,
        condition: &at,
        vdd: 1.8,
        local: &none,
        formulas: &values,
        block: None,
    };
    assert_eq!(scope.named(&read), Ok((Value::new(4.0, "1"), true)));
    let expression = spec_format::model::Expression {
        text: "schematic().mosfets[\"M3\"].multiplier / schematic().mosfets[\"M0\"].multiplier"
            .to_string(),
        ..Default::default()
    };
    assert_eq!(
        evaluated(&expression, &scope, "test.bench"),
        Ok(Value::new(2.0, "1"))
    );
    assert_eq!(
        scope.value(&path("schematic().mosfets[\"M9\"].multiplier")),
        Err("the block's schematic has no MOSFET M9".to_string())
    );
    // A block under test that carries no schematic, which a check's always
    // does: its reads refused, saying why.
    let without = messages(&pool);
    let scope = Scope {
        messages: &without,
        ..scope
    };
    assert_eq!(
        scope.value(&read),
        Err(
            "the block under test carries no source schematic, which schematic() reads".to_string()
        )
    );
}

/// A spec that measures nothing, whose bench instantiates no type, as a
/// fixture's that holds its layout alone, is checked as any other and plans
/// no call (decisions/specs.md, "A spec of data that measures nothing plans
/// no simulation, ...").
#[test]
fn a_spec_that_measures_nothing_plans_no_call() {
    let bench = "bench(\n    measurements = {},\n)\n";
    let area = r#""area": test(expect = [at_most(layout().area, q("1 m^2"), label = "area")]),"#;
    assert_eq!(
        planned_of(bench, &spec_text(area), &[], 1, &[]),
        Ok(BTreeMap::new())
    );
    // It is checked all the same: a test that reads an instance of the
    // bench names one that it lacks.
    let measured = r#""gain": test(
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("1 V/V"), label = "gain")],
        ),"#;
    let refused = planned_of(bench, &spec_text(measured), &[], 1, &[])
        .expect_err("a measure of an instance that the bench lacks is refused");
    assert!(
        refused.iter().any(|why| why.contains("gain")),
        "{refused:?}"
    );
}

#[test]
fn a_spec_check_plans_a_call_for_each_measure_and_sample() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found = planned(TESTS, &types, 1, &unsimulated).expect("a plan");
    let requests = &found["probe"].requests;
    let compile_inputs = &found["probe"].compile_inputs;
    let ids: Vec<&str> = requests.requests.iter().map(|r| r.id.as_str()).collect();
    // Four conditions of two measures, the open fixture, three samples and
    // sixteen cases; the area measures nothing.
    assert_eq!(ids.len(), 4 * 2 + 1 + 3 + 16);
    assert_eq!(
        &ids[..4],
        [
            "response/0/gain/0",
            "response/0/nominal/0",
            "response/1/gain/0",
            "response/1/nominal/0"
        ]
    );
    assert_eq!(ids[8], "open/0/open/0");
    assert_eq!(
        &ids[9..12],
        [
            "mismatch/0/gains/0",
            "mismatch/0/gains/1",
            "mismatch/0/gains/2"
        ]
    );
    assert_eq!(ids[27], "slopes/0/gains/15");
    // Each distinct testbench once: the follower at two supplies, the
    // nominal one among them, and the open fixture.
    assert_eq!(compile_inputs.fixtures.len(), 3);
    assert_eq!(requests.views.len(), 3);
    for (request, compile_call) in requests.requests.iter().zip(&compile_inputs.calls) {
        assert_eq!(request.id, compile_call.id);
        assert_eq!(request.fixture, compile_call.fixture);
        assert!(
            compile_inputs.fixtures.contains_key(&request.fixture),
            "{}",
            request.id
        );
        let view = requests
            .views
            .get(&request.fixture)
            .unwrap_or_else(|| panic!("{} lacks a view", request.id));
        assert_eq!(view.ground, "gnd");
        assert!(view.nets.contains(&"out".to_string()));
        assert!(view.sources.iter().any(|s| s.name == "VDD"));
    }
    // The open fixture's VIN is a current source, so its view holds VDD alone.
    let open_fixture = &requests.requests[8].fixture;
    let open_sources: Vec<&str> = requests.views[open_fixture]
        .sources
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(open_sources, vec!["VDD"]);
    let condition = |index: usize| {
        compile_inputs.calls[index]
            .condition
            .as_option()
            .cloned()
            .expect("a condition")
    };
    assert_eq!(condition(2).corner, "tt");
    // The nominal instance is at its own condition, ss at the nominal
    // supply, wherever its test measures.
    assert_eq!(condition(3).corner, "ss");
    assert_eq!(condition(3).supply_scale.as_option(), Some(&q(1.0, "1")));
    assert_eq!(condition(10).sample, 2);
    assert!(condition(10).mismatch);
    assert!(condition(12).gradient.is_set());
    // The block's choices of its simulator's estimates are its compile
    // inputs', which the runner's gathering gives each Monte Carlo sample,
    // and no condition's.
    assert_eq!(compile_inputs.estimates, block().taken);
}

#[test]
fn a_formula_reads_the_condition_of_each_use_an_instances_own_too() {
    // The bench with the half supply and a parameter as formulas, and the
    // spec with its product of conditions as one, read where their
    // expressions stood: the same calls, to the byte.
    let bench = BENCH
        .replacen(
            "\nfollower = fixture(",
            "\nhalf = condition().vdd / 2\ndecades = 2 * p().ratio\n\nfollower = fixture(",
            1,
        )
        .replace(
            r#""VIN": vsource(condition().vdd / 2, ac"#,
            r#""VIN": vsource(half, ac"#,
        )
        .replace("per_decade = 2 * p().ratio", "per_decade = decades");
    assert_ne!(bench, BENCH);
    let tests = TESTS.replace(
        "corners(\"tt\", \"ss\") * supplies(1.0, 1.1, 1.2)",
        "pvt * supplies(1.0, 1.1, 1.2)",
    );
    let spec = spec_text(&tests).replacen("\nspec(", "\npvt = corners(\"tt\", \"ss\")\n\nspec(", 1);
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found = planned_of(&bench, &spec, &types, 1, &unsimulated).expect("a plan");
    assert_eq!(
        found,
        planned(TESTS, &types, 1, &unsimulated).expect("a plan")
    );
    // The half supply of each call's condition: the gain's at its test's,
    // the nominal gain's at its own, `pvt(supply = 1.0)`, whatever its
    // test's supply.
    let requests = &found["probe"].requests;
    let compile_inputs = &found["probe"].compile_inputs;
    let vin = |id: &str| {
        let request = requests
            .requests
            .iter()
            .find(|request| request.id == id)
            .unwrap_or_else(|| panic!("a call {id}"));
        let package = compile_inputs.fixtures[&request.fixture]
            .testbench
            .as_option()
            .expect("a package");
        let top = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .expect("its top");
        let source = netlist(top)
            .devices
            .iter()
            .find(|device| device.name == "VIN")
            .expect("VIN");
        let Some(device::Kind::VoltageSource(source)) = &source.kind else {
            panic!("VIN is no voltage source");
        };
        source.value.as_option().map(|v| v.dc).expect("a value")
    };
    // The fourth condition, `ss` at the PDK's cap, 1.95 V, which 1.1 and
    // 1.2 of the nominal supply both are.
    assert_eq!(vin("response/3/gain/0"), 1.8 * (1.95 / 1.8) / 2.0);
    assert_eq!(vin("response/3/nominal/0"), 1.8 * 1.0 / 2.0);
    assert_eq!(vin("response/0/gain/0"), 1.8 * 1.0 / 2.0);
}

#[test]
fn a_calls_parameters_are_its_instances_evaluated() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found = planned(TESTS, &types, 1, &unsimulated).expect("a plan");
    let request = &found["probe"].requests.requests[0];
    let packed = request.parameters.as_option().expect("its parameters");
    assert_eq!(packed.type_name, "ledare.runner_test.ProbeParameters");
    let pool = pool();
    let mut parameters =
        DynamicMessage::new_by_name(pool.clone(), &packed.type_name).expect("the message");
    parameters.merge(&packed.payload).expect("the parameters");
    let get = |name: &str| {
        let field = parameters
            .message_descriptor()
            .field_by_name(name)
            .expect("the field");
        parameters.field_by_number(field.number()).cloned()
    };
    let name_of = |value: &Field| match value {
        Field::Message(role) => {
            let field = role
                .message_descriptor()
                .field_by_name("name")
                .expect("name");
            role.field_by_number(field.number()).cloned()
        }
        _ => None,
    };
    let output = get("output").expect("its output");
    assert_eq!(name_of(&output), Some(Field::String("out".to_string())));
    let Some(Field::List(sources)) = get("sources") else {
        panic!("no sources");
    };
    assert_eq!(
        sources.iter().map(name_of).collect::<Vec<_>>(),
        [
            Some(Field::String("VDD".to_string())),
            Some(Field::String("VIN".to_string()))
        ]
    );
    // Twice the ratio at its default, 3.
    assert_eq!(get("per_decade"), Some(Field::I32(6)));
    assert_eq!(get("inverted"), Some(Field::Bool(true)));
    assert_eq!(get("scale"), Some(Field::F32(0.1)));
    assert_eq!(get("label"), Some(Field::String("x".to_string())));
    assert_eq!(get("start"), Some(quantity(&pool, 1.0, "kHz")));
    // A list of numbers, each of its field's type: the ratio at its
    // default, 3, and the float nearest 0.1.
    assert_eq!(
        get("codes"),
        Some(Field::List(vec![Field::U32(3), Field::U32(2)]))
    );
    assert_eq!(
        get("weights"),
        Some(Field::List(vec![Field::F32(0.1), Field::F32(2.0)]))
    );
}

#[test]
fn a_list_parameter_takes_a_list_of_the_blocks_whole() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let pool = pool();
    // The listed requirements, with the load that the follower reads.
    let mut requirements = listed_requirements(&pool);
    crate::plan::set(&mut requirements, "load", quantity(&pool, 1e-12, "F")).expect("the load");
    let listed = Messages::decode(
        pool.clone(),
        PARAMETERS,
        &message(&pool, PARAMETERS, vec![]).encode_to_vec(),
        REQUIREMENTS,
        &requirements.encode_to_vec(),
    )
    .expect("the messages");
    let codes = "codes = [p().ratio, 2],";
    assert!(BENCH.contains(codes));
    let with = |given: &str| BENCH.replace(codes, &format!("{given}\n            {codes}"));
    let payload = |bench: &str, messages: &Messages| {
        let found = planned_given(bench, &spec_text(TESTS), &types, 1, &unsimulated, messages)
            .expect("a plan");
        let request = &found["probe"].requests.requests[0];
        request
            .parameters
            .as_option()
            .expect("its parameters")
            .payload
            .clone()
    };
    let found = payload(
        &with("loads = r().loads,\n            widths = r().lengths,"),
        &listed,
    );
    let mut parameters =
        DynamicMessage::new_by_name(pool.clone(), "ledare.runner_test.ProbeParameters")
            .expect("the message");
    parameters.merge(&found).expect("the parameters");
    let get = |name: &str| {
        let field = parameters
            .message_descriptor()
            .field_by_name(name)
            .expect("the field");
        parameters.field_by_number(field.number()).cloned()
    };
    // Every element in its order, each in the unit that the file states it
    // in, as `r().loads[0]` reads it; an exact length in whole nanometres.
    assert_eq!(
        get("loads"),
        Some(Field::List(vec![
            quantity(&pool, 1.0, "pF"),
            quantity(&pool, 2e-12, "F"),
            quantity(&pool, 3.0, "pF"),
        ]))
    );
    assert_eq!(
        get("widths"),
        Some(Field::List(vec![
            quantity(&pool, 100.0, "nm"),
            quantity(&pool, 250.0, "nm"),
        ]))
    );
    // A list that the file leaves empty is none, as `[]` is.
    assert_eq!(
        payload(&with("loads = r().loads,"), &messages(&pool)),
        payload(&with("loads = [],"), &messages(&pool))
    );
    // What the checker refuses, the runner refuses too, at its place.
    for (given, why) in [
        (
            "loads = r().named_loads,",
            "r().named_loads is no list of quantities, exact lengths or numbers, which a list parameter takes whole",
        ),
        (
            "loads = r().loads[1:],",
            "r().loads[1:] is no list of quantities, exact lengths or numbers, which a list parameter takes whole",
        ),
        (
            "loads = r().load,",
            "r().load is no list of quantities, exact lengths or numbers, which a list parameter takes whole",
        ),
        (
            "loads = r().loads * 2,",
            "a list parameter is a list of expressions, or a list of the block's parameters or requirements whole, as r().plates",
        ),
    ] {
        let bench = with(given);
        let offset = bench.find(given).expect("the case") + "loads = ".len();
        let line = bench[..offset].matches('\n').count() + 1;
        let column = offset - bench[..offset].rfind('\n').map_or(0, |at| at + 1) + 1;
        let errors = planned_given(&bench, &spec_text(TESTS), &types, 1, &unsimulated, &listed)
            .expect_err("a refusal");
        let placed = format!(": test.bench:{line}:{column}: {why}");
        assert!(
            !errors.is_empty() && errors.iter().all(|error| error.ends_with(&placed)),
            "{given}: {errors:?}, not ending {placed}"
        );
    }
    // An element that isn't finite is refused, by its position, as the
    // element written alone would be.
    let mut infinite = message(
        &pool,
        REQUIREMENTS,
        vec![(
            "loads",
            Field::List(vec![
                quantity(&pool, 1.0, "pF"),
                quantity(&pool, f64::INFINITY, "F"),
            ]),
        )],
    );
    crate::plan::set(&mut infinite, "load", quantity(&pool, 1e-12, "F")).expect("the load");
    let infinite = Messages::decode(
        pool.clone(),
        PARAMETERS,
        &message(&pool, PARAMETERS, vec![]).encode_to_vec(),
        REQUIREMENTS,
        &infinite.encode_to_vec(),
    )
    .expect("the messages");
    // Of several that no plan takes, the first is refused, as of a list of
    // them written out: here one not finite before one without its value.
    let mut first = message(
        &pool,
        REQUIREMENTS,
        vec![(
            "loads",
            Field::List(vec![
                quantity(&pool, f64::INFINITY, "F"),
                Field::Message(message(
                    &pool,
                    "ledare.Quantity",
                    vec![("unit", Field::String("F".to_string()))],
                )),
            ]),
        )],
    );
    crate::plan::set(&mut first, "load", quantity(&pool, 1e-12, "F")).expect("the load");
    let first = Messages::decode(
        pool.clone(),
        PARAMETERS,
        &message(&pool, PARAMETERS, vec![]).encode_to_vec(),
        REQUIREMENTS,
        &first.encode_to_vec(),
    )
    .expect("the messages");
    let errors = planned_given(
        &with("loads = r().loads,"),
        &spec_text(TESTS),
        &types,
        1,
        &unsimulated,
        &first,
    )
    .expect_err("a refusal");
    assert!(
        !errors.is_empty()
            && errors.iter().all(
                |error| error.ends_with("r().loads[0]: the value is inf F, which isn't finite")
            ),
        "{errors:?}"
    );
    // The element written alone is refused at its place; read whole, the
    // list's is refused at the list's, by its position.
    for (given, why) in [
        (
            "loads = r().loads,",
            "r().loads[1]: the value is inf F, which isn't finite",
        ),
        (
            "loads = [r().loads[1]],",
            "the value is inf F, which isn't finite",
        ),
    ] {
        let errors = planned_given(
            &with(given),
            &spec_text(TESTS),
            &types,
            1,
            &unsimulated,
            &infinite,
        )
        .expect_err("a refusal");
        assert!(
            !errors.is_empty() && errors.iter().all(|error| error.ends_with(why)),
            "{given}: {errors:?}"
        );
    }
}

#[test]
fn a_list_of_numbers_is_read_by_element_and_given_whole() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let pool = pool();
    // The parameters' codes, 3 and 2, and fractions, of the case's.
    let given_fractions = |fractions: Vec<f64>| {
        let parameters = message(
            &pool,
            PARAMETERS,
            vec![
                ("codes", Field::List(vec![Field::U32(3), Field::U32(2)])),
                (
                    "fractions",
                    Field::List(fractions.into_iter().map(Field::F64).collect()),
                ),
                (
                    "big_codes",
                    Field::List(vec![Field::U64(1 << 53), Field::U64((1 << 53) + 1)]),
                ),
            ],
        );
        let requirements = message(
            &pool,
            REQUIREMENTS,
            vec![("load", quantity(&pool, 1e-12, "F"))],
        );
        Messages::decode(
            pool.clone(),
            PARAMETERS,
            &parameters.encode_to_vec(),
            REQUIREMENTS,
            &requirements.encode_to_vec(),
        )
        .expect("the messages")
    };
    let lists = "codes = [p().ratio, 2],\n            weights = [0.1, 2],";
    assert!(BENCH.contains(lists));
    let with = |given: &str| BENCH.replace(lists, given);
    let parameters = |bench: &str, messages: &Messages| {
        let found = planned_given(bench, &spec_text(TESTS), &types, 1, &unsimulated, messages)
            .expect("a plan");
        let packed = found["probe"].requests.requests[0]
            .parameters
            .as_option()
            .expect("its parameters")
            .payload
            .clone();
        let mut parameters =
            DynamicMessage::new_by_name(pool.clone(), "ledare.runner_test.ProbeParameters")
                .expect("the message");
        parameters.merge(&packed).expect("the parameters");
        parameters
    };
    let get = |parameters: &DynamicMessage, name: &str| {
        let field = parameters
            .message_descriptor()
            .field_by_name(name)
            .expect("the field");
        parameters.field_by_number(field.number()).cloned()
    };
    let halves = given_fractions(vec![0.5, 0.25]);
    // An element by its position, a number; a list whole, each element of
    // its field's type, in its order.
    let found = parameters(
        &with("codes = [p().codes[-1], p().codes[0] * 2],\n            weights = p().fractions,"),
        &halves,
    );
    assert_eq!(
        get(&found, "codes"),
        Some(Field::List(vec![Field::U32(2), Field::U32(6)]))
    );
    assert_eq!(
        get(&found, "weights"),
        Some(Field::List(vec![Field::F32(0.5), Field::F32(0.25)]))
    );
    let found = parameters(&with("codes = p().codes,"), &halves);
    assert_eq!(
        get(&found, "codes"),
        Some(Field::List(vec![Field::U32(3), Field::U32(2)]))
    );
    // Each element held to an integer's range where it binds, by its
    // position, the first refused first: here a fraction before one that
    // isn't finite.
    for (fractions, why) in [
        (
            vec![0.5, 1.0],
            "p().fractions[0]: each of codes is a uint32, a whole number, not 0.5",
        ),
        (
            vec![0.5, f64::INFINITY],
            "p().fractions[0]: each of codes is a uint32, a whole number, not 0.5",
        ),
        (
            vec![1.0, f64::INFINITY],
            "p().fractions[1]: the value is inf 1, which isn't finite",
        ),
    ] {
        let bench = with("codes = p().fractions,");
        let errors = planned_given(
            &bench,
            &spec_text(TESTS),
            &types,
            1,
            &unsimulated,
            &given_fractions(fractions.clone()),
        )
        .expect_err("a refusal");
        assert!(
            !errors.is_empty() && errors.iter().all(|error| error.ends_with(why)),
            "{fractions:?}: {errors:?}"
        );
    }
    // An integer beyond 2^53 - 1 is refused where it is read, whose
    // neighbour a double would read as it, so that a difference of two
    // isn't 0; a number beyond a float's range is refused where a float
    // binds it, as a list read whole and as a list of expressions.
    for (given, fractions, why) in [
        (
            "codes = [p().big_codes[1] - p().big_codes[0]],",
            vec![0.5],
            "p().big_codes[1] is 9007199254740993, beyond the integers that an expression reads exactly, of at most 2^53 - 1 either way",
        ),
        (
            "weights = p().fractions,",
            vec![1.0, 1e40],
            "p().fractions[1]: each of weights is a float, and 1e+40 overflows it, rounding to infinity",
        ),
        (
            "weights = [1e40],",
            vec![0.5],
            "each of weights is a float, and 1e+40 overflows it, rounding to infinity",
        ),
    ] {
        let errors = planned_given(
            &with(given),
            &spec_text(TESTS),
            &types,
            1,
            &unsimulated,
            &given_fractions(fractions),
        )
        .expect_err("a refusal");
        assert!(
            !errors.is_empty() && errors.iter().all(|error| error.ends_with(why)),
            "{given}: {errors:?}"
        );
    }
    // One past a float's largest that rounds to it, a finite float, binds.
    let found = parameters(&with("weights = [3.40282355e38],"), &halves);
    assert_eq!(
        get(&found, "weights"),
        Some(Field::List(vec![Field::F32(f32::MAX)]))
    );
    // A figure finite in its own unit, infinite in `1`, is refused by its
    // position, not packed as an infinity.
    let mut requirements = message(
        &pool,
        REQUIREMENTS,
        vec![(
            "ratios",
            Field::List(vec![
                quantity(&pool, 0.5, "1"),
                quantity(&pool, 1e308, "1/%"),
            ]),
        )],
    );
    crate::plan::set(&mut requirements, "load", quantity(&pool, 1e-12, "F")).expect("the load");
    let ratios = Messages::decode(
        pool.clone(),
        PARAMETERS,
        &message(&pool, PARAMETERS, vec![]).encode_to_vec(),
        REQUIREMENTS,
        &requirements.encode_to_vec(),
    )
    .expect("the messages");
    // Of a list of floats and of doubles alike.
    for field in ["weights", "levels"] {
        let errors = planned_given(
            &with(&format!("{field} = r().ratios,")),
            &spec_text(TESTS),
            &types,
            1,
            &unsimulated,
            &ratios,
        )
        .expect_err("a refusal");
        let why = format!(
            "r().ratios[1]: each of {field} is a number, and this is inf in 1, which isn't finite"
        );
        assert!(
            !errors.is_empty() && errors.iter().all(|error| error.ends_with(&why)),
            "{field}: {errors:?}"
        );
    }
}

#[test]
fn a_64_bit_integer_is_read_exactly_or_refused_its_default_too() {
    // Unset, each at its declared default: the edge of the integers that a
    // double holds exactly read, one beyond either way refused, as one set
    // there would be.
    let pool = pool();
    let parameters = message(&pool, PARAMETERS, vec![]);
    let read = |name: &str| {
        crate::scope::read(
            &pool,
            &parameters,
            spec_format::PARAMETERS,
            &[name.to_string()],
        )
        .map(|(value, number)| (value.value, value.unit, number))
    };
    assert_eq!(
        read("edge_default"),
        Ok((9_007_199_254_740_991.0, "1".to_string(), true))
    );
    assert_eq!(
        read("large_default"),
        Err("p().large_default is 9007199254740993, beyond the integers that an expression reads exactly, of at most 2^53 - 1 either way".to_string())
    );
    assert_eq!(
        read("negative_default"),
        Err("p().negative_default is -9007199254740993, beyond the integers that an expression reads exactly, of at most 2^53 - 1 either way".to_string())
    );
}

#[test]
fn a_number_is_held_to_its_fields_range_where_it_binds_at_its_place() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    // Each case: what replaces what in the bench, the refused expression,
    // and why; the error names the expression's place in the bench, as
    // the checker's would of a constant.
    for (old, new, refused, why) in [
        (
            "codes = [p().ratio, 2]",
            "codes = [2, p().ratio / 2]",
            "p().ratio / 2",
            "each of codes is a uint32, a whole number, not 1.5",
        ),
        (
            "codes = [p().ratio, 2]",
            "codes = [p().ratio - 4]",
            "p().ratio - 4",
            "each of codes is a uint32, from 0 to 4294967295, not -1",
        ),
        (
            "per_decade = 2 * p().ratio",
            "per_decade = p().ratio / 2",
            "p().ratio / 2",
            "per_decade is an int32, a whole number, not 1.5",
        ),
    ] {
        let bench = BENCH.replace(old, new);
        assert_ne!(bench, BENCH);
        let offset = bench.find(new).expect("the case") + new.find(refused).expect("its element");
        let line = bench[..offset].matches('\n').count() + 1;
        let column = offset - bench[..offset].rfind('\n').map_or(0, |at| at + 1) + 1;
        let errors =
            planned_of(&bench, &spec_text(TESTS), &types, 1, &unsimulated).expect_err("a refusal");
        assert!(!errors.is_empty(), "{new}");
        let placed = format!(": test.bench:{line}:{column}: {why}");
        assert!(
            errors.iter().all(|error| error.ends_with(&placed)),
            "{new}: {errors:?}, not ending {placed}"
        );
    }
}

#[test]
fn an_empty_list_of_numbers_packs_as_none() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let payload = |bench: &str| {
        let found = planned_of(bench, &spec_text(TESTS), &types, 1, &unsimulated).expect("a plan");
        let request = &found["probe"].requests.requests[0];
        request
            .parameters
            .as_option()
            .expect("its parameters")
            .payload
            .clone()
    };
    let lists = "codes = [p().ratio, 2],\n            weights = [0.1, 2],";
    assert!(BENCH.contains(lists));
    assert_eq!(
        payload(&BENCH.replace(lists, "codes = [],\n            weights = [],")),
        payload(&BENCH.replace(lists, ""))
    );
}

#[test]
fn a_role_bound_to_the_ground_is_refused() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let tests = r#""grounded": test(measures = [g := bench().grounded], expect = [at_least(g.gain, q("1 V/V"), label = "gain")]),"#;
    let errors = planned(tests, &types, 1, &unsimulated).expect_err("a refusal");
    assert_eq!(
        errors,
        [
            "grounded/0/g/0: output binds vss, follower's ground, which the testbench names gnd, SPICE's node 0: a role binds another net"
        ]
    );
}

#[test]
fn a_search_needs_its_stages_of_the_schedule() {
    let types = [probe(true)];
    let unsimulated: [String; 0] = [];
    let tests = r#""open": test(measures = [open := bench().open_gain], expect = [at_least(open.gain, q("1 V/V"), label = "gain")]),"#;
    let errors = planned(tests, &types, 2, &unsimulated).expect_err("a refusal");
    assert_eq!(
        errors,
        ["open/0/open: probe requires 3 stages; BUILD allocates 2"]
    );
    assert!(planned(tests, &types, 3, &unsimulated).is_ok());
}

/// A pool of a look's own (`plan_kept`; proposals/done/looks.md, step 9): of an
/// instance that the look alters, what it writes reads the look's formulas,
/// the lowered spec's, and what it keeps the bench's, each at the call's
/// condition; and each call's compile inputs carry the nets that its test
/// saves, the terminals that it meters (step 15) and the connections
/// whose voltages it reads, where a check's carry none.
#[test]
fn a_looks_instance_reads_its_formulas_and_its_calls_save_its_nets() {
    let types = [probe(false)];
    let pool = pool();
    let messages = messages(&pool);
    // open_gain, its fixture's level and its start replaced by a look that
    // names them by its own formulas, which the bench lacks.
    let held = read_bench(
        r#"
bench(
    measurements = {
        "low": probe(testbench(open, level = quarter), output = net("out"), start = start_of),
    },
)
"#,
    )
    .expect("the instance reads");
    let mut bench = read_bench(BENCH).expect("the bench reads");
    let mut instance = held.measurements[0].clone();
    instance.name = "own.low".to_string();
    bench.measurements.push(instance);
    let mut spec = read_spec(
        r#"
quarter = condition().vdd / 8
start_of = q("2 kHz")

spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "own": test(
            measures = [low := bench().open_gain],
            expect = [at_least(low.gain, q("1 V/V"), label = "gain")],
        ),
    },
)
"#,
    )
    .expect("the spec reads");
    spec.tests[0].measures[0]
        .instance
        .get_or_insert_default()
        .name = "own.low".to_string();
    let block = block();
    let check = Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.look",
        pool,
        types: &types,
        block: &block,
        messages: &messages,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    };
    let own = Own {
        saves: BTreeMap::from([("own".to_string(), vec!["DUT/tail".to_string()])]),
        owned: BTreeMap::from([(
            "own.low".to_string(),
            Owned {
                arguments: ["start".to_string()].into_iter().collect(),
                parameters: ["level".to_string()].into_iter().collect(),
                ..Owned::default()
            },
        )]),
        ..Own::default()
    };
    let planned = plan_kept(&check, &own).expect("plans");
    let inputs = &planned["probe"].compile_inputs;
    let [call] = inputs.calls.as_slice() else {
        panic!("one call: {:?}", inputs.calls);
    };
    assert_eq!(call.id, "own/0/low/0");
    assert_eq!(call.saves, ["DUT/tail"]);
    // The level, the look's quarter of the nominal 1.8 V, over 2 ohm.
    let package = inputs.fixtures[&call.fixture]
        .testbench
        .as_option()
        .expect("a package");
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("its top");
    let vin = netlist(top)
        .devices
        .iter()
        .find(|device| device.name == "VIN")
        .expect("VIN");
    let Some(device::Kind::CurrentSource(source)) = &vin.kind else {
        panic!("VIN is no current source");
    };
    assert_eq!(
        source.value.as_option().map(|v| v.dc),
        Some(1.8 / 8.0 / 2.0)
    );
    // Of the bench's own formulas alone, the look's names read nothing.
    let errors = plan_kept(
        &check,
        &Own {
            owned: BTreeMap::new(),
            ..own.clone()
        },
    )
    .expect_err("refused");
    assert!(
        errors.iter().any(|why| why.contains("quarter")),
        "{errors:?}"
    );
    // A look's meters (proposals/done/looks.md, step 15): an ideal resistor's
    // terminal is refused before any type runs, by the walk that a break's
    // shares with the meter's rules; a PDK resistor's is planned, each
    // call's compile inputs carrying it.
    let metering = Own {
        meters: BTreeMap::from([("own".to_string(), vec!["DUT/R1.a".to_string()])]),
        ..own.clone()
    };
    let errors = plan_kept(&check, &metering).expect_err("an ideal resistor's terminal");
    assert!(
        errors.iter().any(|why| why.contains(
            "terminal 'DUT/R1.a': 'R1' of amp_0123456789ab, of kind ideal_resistor, isn't a device whose terminal a look meters"
        )),
        "{errors:?}"
    );
    let mut passive = block.clone();
    let dut = passive.dut.as_option_mut().expect("a DUT");
    let amp = &mut dut.testbench.as_option_mut().expect("a package").modules[0];
    let Some(module::Body::Netlist(found)) = &mut amp.body else {
        panic!("a netlist");
    };
    found.devices[0].kind = Some(device::Kind::PdkResistor(Box::new(
        circuit_rust_proto::ledare::PdkResistor {
            a: "inp".to_string(),
            b: "out".to_string(),
            body: "vss".to_string(),
            ..Default::default()
        },
    )));
    let metered = plan_kept(
        &Check {
            block: &passive,
            pool: check.pool.clone(),
            ..check
        },
        &metering,
    )
    .expect("plans");
    let call = &metered["probe"].compile_inputs.calls[0];
    assert_eq!(
        (call.saves.as_slice(), call.meters.as_slice()),
        (
            ["DUT/tail".to_string()].as_slice(),
            ["DUT/R1.a".to_string()].as_slice()
        )
    );
    // A look's voltages at connections (proposals/done/names_and_terminals.md, "In a
    // look"): a terminal of the schematic's is read, each call's compile
    // inputs carrying it, and a connection that the schematic lacks is refused before
    // any type runs, never saved as a net of its spelling, as is a body, by
    // the reading's walk.
    let reading = Own {
        readings: BTreeMap::from([("own".to_string(), vec!["DUT/R1.b".to_string()])]),
        ..own.clone()
    };
    let read = plan_kept(&check, &reading).expect("plans");
    let call = &read["probe"].compile_inputs.calls[0];
    assert_eq!(
        (call.readings.as_slice(), call.saves.as_slice()),
        (
            ["DUT/R1.b".to_string()].as_slice(),
            ["DUT/tail".to_string()].as_slice()
        )
    );
    let missing = Own {
        readings: BTreeMap::from([("own".to_string(), vec!["DUT/XX1.mid".to_string()])]),
        ..own.clone()
    };
    let errors = plan_kept(&check, &missing).expect_err("no connection");
    assert!(
        errors
            .iter()
            .any(|why| why.contains("has no device or instance 'XX1'")),
        "{errors:?}"
    );
    let body = Own {
        readings: BTreeMap::from([("own".to_string(), vec!["DUT/R1.body".to_string()])]),
        ..own.clone()
    };
    let errors = plan_kept(
        &Check {
            block: &passive,
            pool: check.pool.clone(),
            ..check
        },
        &body,
    )
    .expect_err("a body");
    assert!(
        errors.iter().any(|why| why.contains(
            "reading 'DUT/R1.body': 'body' is a resistor's body, the substrate or a well"
        )),
        "{errors:?}"
    );
    // A check's calls save nothing, meter nothing and read nothing.
    let checked = plan_kept(
        &check,
        &Own {
            saves: BTreeMap::new(),
            ..own
        },
    )
    .expect("plans");
    assert!(checked["probe"].compile_inputs.calls[0].saves.is_empty());
    assert!(checked["probe"].compile_inputs.calls[0].meters.is_empty());
    assert!(checked["probe"].compile_inputs.calls[0].readings.is_empty());
}

/// A look's population that says which devices draw mismatch
/// (proposals/done/mismatch_budget.md, "The look's part"), as `spec_lowered`
/// lowers it, its mask on the measure's population: each sample's condition
/// carries the mask to the compiler, `only = []` as `none`, a sample of
/// `at = pvt(...)` among them, and a population without one none, so that a
/// check's conditions cross as they did.
#[test]
fn a_masked_populations_samples_carry_its_mask_to_the_compiler() {
    use spec_format::model::{Reference, References, measure, monte_carlo as mask};
    let types = [probe(false)];
    let pool = pool();
    let messages = messages(&pool);
    let bench = read_bench(BENCH).expect("the bench reads");
    let mut spec = read_spec(&spec_text(
        r#""budget": test(
            measures = [
                full := monte_carlo(bench().gain, samples = 2),
                pair := monte_carlo(bench().gain, samples = 2),
                matched := monte_carlo(bench().gain, samples = 2),
                rest := monte_carlo(bench().nominal_gain, samples = 2),
            ],
            expect = [at_most(sigma(full.gain), q("1 V/V"), label = "sigma")],
        ),"#,
    ))
    .expect("the spec reads");
    let paths = |names: &[&str]| {
        Box::new(References {
            names: names
                .iter()
                .map(|name| Reference {
                    name: name.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    };
    for (found, given) in spec.tests[0].measures.iter_mut().zip([
        None,
        Some(mask::Mask::Only(paths(&["DUT/M2", "DUT/M1"]))),
        Some(mask::Mask::Only(paths(&[]))),
        Some(mask::Mask::Without(paths(&["DUT/X1"]))),
    ]) {
        let Some(measure::Population::MonteCarlo(population)) = &mut found.population else {
            panic!("{} is a population", found.name);
        };
        population.mask = given;
    }
    let block = block();
    let planned = plan_kept(
        &Check {
            bench: &bench,
            spec: &spec,
            bench_file: "test.bench",
            spec_file: "test.look",
            pool,
            types: &types,
            block: &block,
            messages: &messages,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        },
        &Own::default(),
    )
    .expect("plans");
    let list = |paths: &[&str]| {
        Box::new(compile::PathList {
            paths: paths.iter().map(|path| path.to_string()).collect(),
            ..Default::default()
        })
    };
    let only = compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::Only(list(&[
            "DUT/M1", "DUT/M2",
        ]))),
        ..Default::default()
    };
    let none = compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::None(true)),
        ..Default::default()
    };
    let without = compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::Without(list(&["DUT/X1"]))),
        ..Default::default()
    };
    let found: Vec<(&str, u32, bool, &str, Option<&compile::MismatchMask>)> = planned["probe"]
        .compile_inputs
        .calls
        .iter()
        .map(|call| {
            let condition = call.condition.as_option().expect("a condition");
            (
                call.id.as_str(),
                condition.sample,
                condition.mismatch,
                condition.corner.as_str(),
                condition.mismatch_mask.as_option(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("budget/0/full/0", 1, true, "tt", None),
            ("budget/0/full/1", 2, true, "tt", None),
            // Its paths sorted, as the compiler holds them.
            ("budget/0/pair/0", 1, true, "tt", Some(&only)),
            ("budget/0/pair/1", 2, true, "tt", Some(&only)),
            // `only = []`, the matched baseline, crosses as `none`.
            ("budget/0/matched/0", 1, true, "tt", Some(&none)),
            ("budget/0/matched/1", 2, true, "tt", Some(&none)),
            // Of an instance of its own condition, at its corner.
            ("budget/0/rest/0", 1, true, "ss", Some(&without)),
            ("budget/0/rest/1", 2, true, "ss", Some(&without)),
        ]
    );
    // As it crosses back, a hook's condition (`condition_of`).
    let pdk = block.pdk.as_option().expect("a PDK");
    for call in &planned["probe"].compile_inputs.calls {
        let crossed = call.condition.as_option().expect("a condition");
        let (back, _) = crate::hooks::condition_of(crossed, pdk).expect("it reads back");
        assert_eq!(&back.proto(), crossed, "{}", call.id);
    }
}

/// A look's wiring ablation, as `spec_wiring_cases` makes its cases: a call of
/// each at each condition, by its place, all of the wiring with a condition that
/// states none, and an instance's own condition with its case.
#[test]
fn a_wiring_ablation_plans_each_of_its_cases_at_each_condition() {
    let types = [probe(false)];
    let pool = pool();
    let messages = messages(&pool);
    let bench = read_bench(BENCH).expect("the bench reads");
    let spec = read_spec(&spec_text(
        r#""ablated": test(
            conditions = corners("tt", "ff"),
            measures = [m := bench().gain, nominal := bench().nominal_gain, whole := bench().gain],
            expect = [at_least(m.gain, q("1 V/V"), label = "gain")],
        ),"#,
    ))
    .expect("the spec reads");
    let ablation = compile::WiringAblation {
        instance: "DUT".to_string(),
        resistance: vec!["out".to_string()],
        case: "R out".to_string(),
        ..Default::default()
    };
    let of = |measure: &str| ("ablated".to_string(), measure.to_string());
    let cases = vec![None, Some(ablation.clone())];
    let block = block();
    let planned = plan_kept(
        &Check {
            bench: &bench,
            spec: &spec,
            bench_file: "test.bench",
            spec_file: "test.look",
            pool,
            types: &types,
            block: &block,
            messages: &messages,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        },
        &Own {
            ablated: BTreeMap::from([(of("m"), cases.clone()), (of("nominal"), cases)]),
            ..Own::default()
        },
    )
    .expect("plans");
    let calls = &planned["probe"].compile_inputs.calls;
    let found: Vec<(&str, &str, Option<&compile::WiringAblation>)> = (calls.iter())
        .map(|call| {
            let condition = &call.condition;
            let left_out = condition.wiring_ablation.as_option();
            (call.id.as_str(), condition.corner.as_str(), left_out)
        })
        .collect();
    let out = Some(&ablation);
    assert_eq!(
        found,
        [
            ("ablated/0/m/0", "tt", None),
            ("ablated/0/m/1", "tt", out),
            ("ablated/0/nominal/0", "ss", None),
            ("ablated/0/nominal/1", "ss", out),
            ("ablated/0/whole/0", "tt", None),
            ("ablated/1/m/0", "ff", None),
            ("ablated/1/m/1", "ff", out),
            ("ablated/1/nominal/0", "ss", None),
            ("ablated/1/nominal/1", "ss", out),
            ("ablated/1/whole/0", "ff", None),
        ]
    );
    // All of the wiring is planned as a measure of no ablation is, and each
    // condition crosses back whole.
    assert_eq!(calls[0].condition, calls[4].condition);
    let pdk = block.pdk.as_option().expect("a PDK");
    for call in calls {
        let (back, _) = crate::hooks::condition_of(&call.condition, pdk).expect("it reads back");
        assert_eq!(back.proto(), *call.condition, "{}", call.id);
    }
}

#[test]
fn a_search_of_which_a_test_keeps_no_sample_needs_no_stages() {
    // Of two populations of a search, the seeds that a test keeps
    // (`plan_kept`, a look's query's `seeds`) are of the second alone: the
    // first plans nothing and takes no stage, and the second's one sample,
    // by its place in the population, takes the search's stages.
    let types = [probe(true)];
    let tests = r#""open": test(
            measures = [
                few := monte_carlo(bench().open_gain, samples = 3),
                many := monte_carlo(bench().open_gain, samples = 30),
            ],
            expect = [at_least(few.gain, q("1 V/V"), label = "gain")],
        ),"#;
    let kept = |seeds: &[u32]| BTreeMap::from([("open".to_string(), seeds.to_vec())]);
    let ids = |found: BTreeMap<String, PlannedType>| -> Vec<String> {
        found["probe"]
            .requests
            .requests
            .iter()
            .map(|request| request.id.clone())
            .collect()
    };
    let errors = planned_kept(tests, &types, 1, &kept(&[17])).expect_err("a refusal");
    assert_eq!(
        errors,
        ["open/0/many: probe requires 3 stages; BUILD allocates 1"]
    );
    assert_eq!(
        ids(planned_kept(tests, &types, 3, &kept(&[17])).expect("plans")),
        ["open/0/many/16"]
    );
    // Seeds that neither population has plan nothing, and need no stage.
    assert_eq!(
        ids(planned_kept(tests, &types, 1, &kept(&[31])).expect("plans")),
        Vec::<String>::new()
    );
    // A seed of both is the stages' of both.
    let errors = planned_kept(tests, &types, 1, &kept(&[2])).expect_err("a refusal");
    assert_eq!(
        errors,
        [
            "open/0/few: probe requires 3 stages; BUILD allocates 1",
            "open/0/many: probe requires 3 stages; BUILD allocates 1"
        ]
    );
}

#[test]
fn a_test_needs_the_layout_where_it_measures_gradients_or_reads_the_cells_size() {
    let spec = spec(TESTS);
    let needing: Vec<(&str, String)> = spec
        .tests
        .iter()
        .filter_map(|test| needs_layout(test).map(|why| (test.name.as_str(), why)))
        .collect();
    assert_eq!(
        needing,
        [
            (
                "slopes",
                "it measures gains under the gradients across the die, which shift each finger by its place in the drawn cell".to_string()
            ),
            (
                "area",
                "it reads the drawn cell's size, layout().area or layout().width".to_string()
            ),
        ]
    );
    // The wiring's coupling, 0 before layout, needs none; the width does.
    let reads = spec_format::read_spec(&spec_text(
        r#""coupled": test(expect = [at_most(layout().coupling["ibias"]["clk"], q("1 fF"), label = "coupling")]),
        "narrow": test(expect = [at_least(q("1 m"), layout().width, label = "width")]),"#,
    ))
    .expect("a spec");
    assert_eq!(needs_layout(&reads.tests[0]), None);
    assert!(needs_layout(&reads.tests[1]).is_some());
}

#[test]
fn a_check_that_defers_the_layout_leaves_its_tests_to_the_check_after_layout() {
    let spec = spec(TESTS);
    let names = |unsimulated: &[&str], defers: bool| {
        let given: Vec<String> = unsimulated.iter().map(|s| s.to_string()).collect();
        checked(&spec, &given, defers).map(|found| {
            (
                found.run.iter().map(|t| t.name.clone()).collect::<Vec<_>>(),
                found
                    .left_to_layout
                    .iter()
                    .map(|(t, _)| t.name.clone())
                    .collect::<Vec<_>>(),
            )
        })
    };
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    // A check after layout, or of a block without a layout, runs every test.
    assert_eq!(
        names(&[], false),
        Ok((
            strings(&["response", "open", "mismatch", "slopes", "area"]),
            Vec::new()
        ))
    );
    assert_eq!(
        names(&[], true),
        Ok((
            strings(&["response", "open", "mismatch"]),
            strings(&["slopes", "area"])
        ))
    );
    // A test that `unsimulated` leaves out waits for no check.
    assert_eq!(
        names(&["gradients"], true),
        Ok((
            strings(&["response", "open", "mismatch"]),
            strings(&["area"])
        ))
    );
    // Every test left to the check after layout is no error ...
    let area = spec_format::read_spec(&spec_text(
        r#""area": test(expect = [at_most(layout().area, q("1 m^2"), label = "area")]),"#,
    ))
    .expect("a spec");
    let found = checked(&area, &[], true).expect("no error");
    assert!(found.run.is_empty());
    assert_eq!(found.left_to_layout.len(), 1);
    // ... but `unsimulated` that leaves none still is.
    let slopes = spec_format::read_spec(&spec_text(
        r#""slopes": test(measures = [gains := gradients(bench().gain)], expect = [at_most(threshold_sensitivity(gains.gain), q("1 m"), label = "slope")]),"#,
    ))
    .expect("a spec");
    assert_eq!(
        checked(&slopes, &["gradients".to_string()], true).map(|found| found.run.len()),
        Err("unsimulated leaves none of the spec's tests to run".to_string())
    );
}

#[test]
fn a_check_that_defers_the_layout_plans_no_call_of_the_tests_that_need_it() {
    let types = [probe(false)];
    let pool = pool();
    let messages = messages(&pool);
    let bench = bench();
    let spec = spec(TESTS);
    let block = block();
    let found = plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool,
        types: &types,
        block: &block,
        messages: &messages,
        stages: 1,
        unsimulated: &[],
        defers_layout: true,
    })
    .expect("a plan");
    let ids: Vec<&str> = found["probe"]
        .requests
        .requests
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    // Four conditions of two measures, the open fixture and three samples:
    // none of the sixteen gradients' cases, which a block under test before
    // layout has no places for.
    assert_eq!(ids.len(), 4 * 2 + 1 + 3);
    assert!(ids.iter().all(|id| !id.starts_with("slopes/")), "{ids:?}");
}

/// The tests' spec with each of `marked` marked `run_only`.
fn marked(marked: &[&str]) -> Spec {
    let mut text = TESTS.to_string();
    for name in marked {
        let test = format!("\"{name}\": test(");
        assert!(text.contains(&test), "{name} is a test");
        text = text.replace(&test, &format!("{test}run_only = True, "));
    }
    spec(&text)
}

#[test]
fn run_only_keeps_the_marked_tests_alone() {
    let names = |tests: &[&spec_format::model::Test]| -> Vec<String> {
        tests.iter().map(|t| t.name.clone()).collect()
    };
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    // A spec that marks none runs every test, and says nothing of run_only.
    let unmarked = spec(TESTS);
    let found = checked(&unmarked, &[], false).expect("no error");
    assert!(found.run_only.is_none());
    assert_eq!(found.run.len(), 5);
    // After layout, the marked tests alone, the rest left out.
    let spec = marked(&["open", "area"]);
    let found = checked(&spec, &[], false).expect("no error");
    assert_eq!(names(&found.run), strings(&["open", "area"]));
    assert!(found.left_to_layout.is_empty());
    let narrowed = found.run_only.expect("narrowed");
    assert_eq!(names(&narrowed.kept), strings(&["open", "area"]));
    assert_eq!(
        names(&narrowed.left_out),
        strings(&["response", "mismatch", "slopes"])
    );
    // Before layout, a marked test that needs the drawn layout waits for
    // the check after layout, and is kept; the unmarked one that does is
    // left out, and waits for nothing.
    let found = checked(&spec, &[], true).expect("no error");
    assert_eq!(names(&found.run), strings(&["open"]));
    let waiting: Vec<String> = found
        .left_to_layout
        .iter()
        .map(|(t, _)| t.name.clone())
        .collect();
    assert_eq!(waiting, strings(&["area"]));
    let narrowed = found.run_only.expect("narrowed");
    assert_eq!(names(&narrowed.kept), strings(&["open", "area"]));
    // A test that `unsimulated` leaves out is neither kept nor left out by
    // the marks: the check would run it in no case.
    let spec = marked(&["open", "mismatch"]);
    let found = checked(&spec, &["monte_carlo".to_string()], false).expect("no error");
    let narrowed = found.run_only.expect("narrowed");
    assert_eq!(names(&narrowed.kept), strings(&["open"]));
    assert_eq!(
        names(&narrowed.left_out),
        strings(&["response", "slopes", "area"])
    );
    // Marks that `unsimulated` leaves nothing of are refused.
    let spec = marked(&["mismatch"]);
    assert_eq!(
        checked(&spec, &["monte_carlo".to_string()], false).map(|found| found.run.len()),
        Err(
            "run_only marks mismatch, which unsimulated leaves out, so the check would run no test"
                .to_string()
        )
    );
}

#[test]
fn run_only_plans_the_calls_of_the_marked_tests_alone() {
    let types = [probe(false)];
    let pool = pool();
    let messages = messages(&pool);
    let bench = bench();
    let spec = marked(&["open", "mismatch"]);
    let block = block();
    let found = plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool,
        types: &types,
        block: &block,
        messages: &messages,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
    .expect("a plan");
    let ids: Vec<&str> = found["probe"]
        .requests
        .requests
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    // The open fixture and three samples, in the spec's order, each as the
    // whole spec's plan names it, so that its sessions are the whole
    // check's.
    assert_eq!(
        ids,
        [
            "open/0/open/0",
            "mismatch/0/gains/0",
            "mismatch/0/gains/1",
            "mismatch/0/gains/2"
        ]
    );
}

#[test]
fn unsimulated_kinds_leave_their_tests_out() {
    let spec = spec(TESTS);
    let names = |unsimulated: &[&str]| {
        let given: Vec<String> = unsimulated.iter().map(|s| s.to_string()).collect();
        simulated(&spec, &given).map(|kept| kept.iter().map(|t| t.name.clone()).collect::<Vec<_>>())
    };
    assert_eq!(
        names(&["monte_carlo"]),
        Ok(["response", "open", "slopes", "area"]
            .map(String::from)
            .to_vec())
    );
    assert_eq!(
        names(&["monte_carlo", "gradients"]),
        Ok(["response", "open", "area"].map(String::from).to_vec())
    );
    assert_eq!(
        names(&["sweeps"]),
        Err("unsimulated: sweeps is no simulation that a spec check leaves out; those are gradients, monte_carlo".to_string())
    );
    let only = spec_format::read_spec(&spec_text(
        r#""mismatch": test(measures = [gains := monte_carlo(bench().gain, samples = 3)], expect = [at_most(sigma(gains.gain), q("1 V/V"), label = "sigma")]),"#,
    ))
    .expect("a spec");
    let given = ["gradients".to_string()];
    assert_eq!(
        simulated(&only, &given).map(|kept| kept.len()),
        Err("unsimulated names gradients, but the spec has no test that measures gradients(bench().<instance>): remove it".to_string())
    );
    let given = ["monte_carlo".to_string()];
    assert_eq!(
        simulated(&only, &given).map(|kept| kept.len()),
        Err("unsimulated leaves none of the spec's tests to run".to_string())
    );
}

#[test]
fn a_testbench_of_a_value_that_netlist_build_refuses_is_refused() {
    let at = condition("tt", 1.0);
    // Given literally, and computed from the block's messages: its
    // requirements' load less twice itself, and its parameters' fraction,
    // 0.25, of -4 ohm.
    for (load, problem) in [
        (
            r#"capacitor(q("-1 F"))"#,
            "CL: capacitance must not be negative",
        ),
        (
            "capacitor(r().load - 2 * r().load)",
            "CL: capacitance must not be negative",
        ),
        (r#"resistor(q("0 ohm"))"#, "CL: resistance must be positive"),
        (
            r#"resistor(p().fraction * q("-4 ohm"))"#,
            "CL: resistance must be positive",
        ),
        (r#"inductor(q("0 H"))"#, "CL: inductance must be positive"),
        (
            r#"inductor(-1 * p().ratio * q("1 nH"))"#,
            "CL: inductance must be positive",
        ),
    ] {
        let why = follower_with_load(load, &at).expect_err(load);
        let (head, tail) = why.split_once("\n  ").expect("a problem");
        assert_eq!(
            head,
            "test.bench: follower's testbench is an invalid circuit:"
        );
        assert!(
            tail.starts_with("testbench_") && tail.ends_with(&format!("/{problem}")),
            "{load}: {tail}"
        );
    }
    // A capacitance of 0 is no capacitor, which validate.py takes.
    assert!(follower_with_load(r#"capacitor(q("0 F"))"#, &at).is_ok());
}

#[test]
fn a_testbench_module_is_held_to_validate_py_s_rules_of_names() {
    let found = follower(&condition("tt", 1.0));
    let package = found.testbench.as_option().expect("a package");
    let mut top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("its top")
        .clone();
    assert_eq!(problems(&top), Vec::<String>::new());
    let name = top.name.clone();
    let Some(module::Body::Netlist(netlist)) = &mut top.body else {
        panic!("no netlist");
    };
    netlist.nets = ["a-b", "inp", "out", "vdd"].map(String::from).to_vec();
    netlist.devices[0].name = "1CL".to_string();
    netlist.devices[1].name = "VIN".to_string();
    assert_eq!(
        problems(&top),
        [
            format!("{name}: invalid net name 'a-b'"),
            format!("{name}: port 'gnd' has no net"),
            format!("{name}: 'VIN' is defined more than once"),
            format!("{name}: invalid instance or device name '1CL'"),
        ]
    );
}

/// A test that sweeps an axis of the block's own, `level`, between two
/// axes of the condition's, and an instance that reads it, whose fixture's
/// level it is.
const SWEPT: &str = r#"
        "swept": test(
            conditions = corners("tt", "ss") * sweep("level", q("0.5 V"), q("900 mV")) * supplies(1.1, 1.2),
            measures = [open := bench().swept_gain],
            expect = [at_least(open.gain, q("1 V/V"), label = "gain")],
        ),
"#;

/// The tests' bench with an instance that reads the axis `level`.
fn swept_bench() -> String {
    let given = r#""grounded": probe(follower, output = net("vss")),"#;
    assert!(BENCH.contains(given));
    BENCH.replace(
        given,
        &format!(
            "{given}\n        \"swept_gain\": probe(testbench(open, level = condition()[\"level\"]), output = net(\"out\")),"
        ),
    )
}

#[test]
fn a_block_s_own_axis_resolves_as_conditions_py_s_sweep_in_its_place() {
    let swept = spec(SWEPT);
    let found =
        resolve(&Expanded::product(&swept.tests[0].conditions), &pdk()).expect("conditions");
    let cap = 1.95 / 1.8;
    // Each corner, each level, and the supplies that the cap makes one: the
    // first axis slowest, each level as its sweep states it.
    let at = |corner: &str, value: f64, unit: &str| Condition {
        values: vec![("level".to_string(), value, unit.to_string())],
        ..condition(corner, cap)
    };
    assert_eq!(
        found,
        vec![
            at("tt", 0.5, "V"),
            at("tt", 900.0, "mV"),
            at("ss", 0.5, "V"),
            at("ss", 900.0, "mV"),
        ]
    );
    // Two axes of the block's own, sorted by name, as conditions.py's
    // `values` are; one swept twice keeps its second's, as its dict does,
    // which the checker refuses.
    let two = spec(
        r#""two": test(conditions = sweep("zeta", q("1 1")) * sweep("alpha", q("2 A"), q("3 A")) * sweep("zeta", q("4 1")), expect = [at_most(layout().area, q("1 m^2"), label = "area")]),"#,
    );
    let found = resolve(&Expanded::product(&two.tests[0].conditions), &pdk()).expect("conditions");
    let values: Vec<Vec<(String, f64, String)>> = found
        .into_iter()
        .map(|condition| condition.values)
        .collect();
    assert_eq!(
        values,
        [
            vec![
                ("alpha".to_string(), 2.0, "A".to_string()),
                ("zeta".to_string(), 4.0, "1".to_string()),
            ],
            vec![
                ("alpha".to_string(), 3.0, "A".to_string()),
                ("zeta".to_string(), 4.0, "1".to_string()),
            ],
        ]
    );
}

#[test]
fn an_axis_is_read_at_each_condition_and_crosses_and_records_with_it() {
    let pool = pool();
    let messages = messages(&pool);
    let at = Condition {
        values: vec![("level".to_string(), 900.0, "mV".to_string())],
        ..condition("ss", 1.0)
    };
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: 1.8,
        local: &none,
        formulas: &values,
        block: None,
    };
    let read = |text: &str| {
        let expression = spec_format::model::Expression {
            text: text.to_string(),
            ..Default::default()
        };
        evaluated(&expression, &scope, "test.bench")
    };
    // In its sweep's unit, a quantity.
    assert_eq!(read("condition()[\"level\"]"), Ok(Value::new(900.0, "mV")));
    assert_eq!(
        read("condition()[\"level\"] * 2"),
        Ok(Value::new(1800.0, "mV"))
    );
    assert_eq!(
        read("condition()[\"step\"]"),
        Err("test.bench:1:1: the condition has no axis step, which condition()[\"step\"] reads: a test's conditions sweep it, and a DC state's or an activity's, which a check gives, sweep none".to_string())
    );
    // It crosses to a type's call, and a report records it, in its unit.
    let swept = vec![measurement_rust_proto::ledare::NamedQuantity {
        name: "level".to_string(),
        quantity: MessageField::some(q(900.0, "mV")),
        ..Default::default()
    }];
    let compile_swept = vec![compile::Swept {
        name: "level".to_string(),
        quantity: MessageField::some(q(900.0, "mV")),
        ..Default::default()
    }];
    assert_eq!(at.proto().swept, compile_swept);
    assert_eq!(at.recorded(1.8).swept, swept);
    assert_eq!(condition("tt", 1.0).recorded(1.8).swept, Vec::new());
}

#[test]
fn an_instance_that_reads_an_axis_is_planned_at_each_of_its_values() {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found =
        planned_of(&swept_bench(), &spec_text(SWEPT), &types, 1, &unsimulated).expect("a plan");
    let requests = &found["probe"].requests;
    let compile_inputs = &found["probe"].compile_inputs;
    let ids: Vec<&str> = requests.requests.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "swept/0/open/0",
            "swept/1/open/0",
            "swept/2/open/0",
            "swept/3/open/0"
        ]
    );
    // Its fixture's level is the axis's at each call's condition, VIN its
    // level over 2 ohm, in A: a testbench a level, at both corners.
    assert_eq!(compile_inputs.fixtures.len(), 2);
    let vin = |index: usize| {
        let request = &requests.requests[index];
        let package = compile_inputs.fixtures[&request.fixture]
            .testbench
            .as_option()
            .expect("a package");
        let top = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .expect("its top");
        let Some(device::Kind::CurrentSource(source)) = &netlist(top).devices[1].kind else {
            panic!("VIN is no current source");
        };
        source.value.as_option().map(|v| v.dc).expect("a value")
    };
    assert_eq!((vin(0), vin(1), vin(2)), (0.25, 0.45, 0.25));
    // Each call's condition carries the axis, in its sweep's unit.
    let swept = |index: usize| {
        compile_inputs.calls[index]
            .condition
            .as_option()
            .cloned()
            .expect("a condition")
            .swept
    };
    assert_eq!(swept(1)[0].name, "level");
    assert_eq!(swept(1)[0].quantity.as_option(), Some(&q(900.0, "mV")));
}

#[test]
fn points_resolves_columns_together_and_binds_int32_parameters() {
    // A `points` axis assigns each row's columns together into `Condition.values`
    // (sorted by column name), in row order inside any product of conditions,
    // and binds a column in `1` directly to an `int32` parameter (`per_decade`)
    // the same way a table's number binds.
    let spec_body = r#"
        "pts": test(
            conditions = corners("tt", "ss") * points(
                "pair",
                columns = ["level", "steps"],
                rows = [
                    [q("0.5 V"), q("10 1")],
                    [q("900 mV"), q("20 1")],
                ],
            ),
            measures = [open := bench().points_gain],
            expect = [at_least(open.gain, q("1 V/V"), label = "gain")],
        ),
"#;
    let parsed = spec(spec_body);
    let resolved =
        resolve(&Expanded::product(&parsed.tests[0].conditions), &pdk()).expect("conditions");
    let at = |corner: &str, level: f64, unit: &str, steps: f64| Condition {
        values: vec![
            ("level".to_string(), level, unit.to_string()),
            ("steps".to_string(), steps, "1".to_string()),
        ],
        ..condition(corner, 1.0)
    };
    assert_eq!(
        resolved,
        vec![
            at("tt", 0.5, "V", 10.0),
            at("tt", 900.0, "mV", 20.0),
            at("ss", 0.5, "V", 10.0),
            at("ss", 900.0, "mV", 20.0),
        ]
    );

    let given = r#""grounded": probe(follower, output = net("vss")),"#;
    let bench_text = BENCH.replace(
        given,
        &format!(
            "{given}\n        \"points_gain\": probe(testbench(open, level = condition()[\"level\"]), output = net(\"out\"), per_decade = condition()[\"steps\"]),"
        ),
    );
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found =
        planned_of(&bench_text, &spec_text(spec_body), &types, 1, &unsimulated).expect("a plan");
    let requests = &found["probe"].requests;
    let compile_inputs = &found["probe"].compile_inputs;
    assert_eq!(requests.requests.len(), 4);
    let pool_desc = pool();
    let per_decades: Vec<i32> = requests
        .requests
        .iter()
        .map(|req| {
            let packed = req.parameters.as_option().expect("parameters");
            let msg_idx = pool_desc
                .message_index(&packed.type_name)
                .expect("message index");
            let msg = buffa_descriptor::reflect::DynamicMessage::decode(
                Arc::clone(&pool_desc),
                msg_idx,
                &packed.payload,
            )
            .expect("decodes");
            let field = pool_desc
                .message(msg_idx)
                .field_by_name("per_decade")
                .expect("per_decade");
            match msg.get(field) {
                buffa_descriptor::reflect::ValueRef::I32(v) => v,
                other => panic!("expected I32, got {other:?}"),
            }
        })
        .collect();
    assert_eq!(per_decades, [10, 20, 10, 20]);
    // Each call's CompileCall condition carries both columns sorted by name.
    let swept1 = &compile_inputs.calls[1]
        .condition
        .as_option()
        .expect("condition")
        .swept;
    assert_eq!(swept1.len(), 2);
    assert_eq!(swept1[0].name, "level");
    assert_eq!(swept1[0].quantity.as_option(), Some(&q(900.0, "mV")));
    assert_eq!(swept1[1].name, "steps");
    assert_eq!(swept1[1].quantity.as_option(), Some(&q(20.0, "1")));

    // Non-whole and out-of-range `points` column values are refused when
    // binding to `int32` at plan time.
    let non_whole = spec_body.replace("q(\"20 1\")", "q(\"20.5 1\")");
    let err = planned_of(&bench_text, &spec_text(&non_whole), &types, 1, &unsimulated)
        .expect_err("non-whole refused");
    assert!(
        err.iter()
            .any(|e| e.contains("per_decade is an int32, a whole number, not 20.5")),
        "{err:?}"
    );
    let overflow = spec_body.replace("q(\"20 1\")", "q(\"3000000000 1\")");
    let err = planned_of(&bench_text, &spec_text(&overflow), &types, 1, &unsimulated)
        .expect_err("overflow refused");
    assert!(
        err.iter()
            .any(|e| e.contains("per_decade is an int32, from -2147483648 to 2147483647")),
        "{err:?}"
    );
}

#[test]
fn plan_resolves_and_merges_probes_into_fixture_views_and_refuses_bad_probes() {
    let mut dut_with_internal = dut();
    let top = &mut dut_with_internal
        .testbench
        .as_option_mut()
        .expect("package")
        .modules[0];
    let Some(module::Body::Netlist(netlist)) = &mut top.body else {
        panic!("expected netlist");
    };
    netlist.nets.push("tail".to_string());
    netlist.nets.push("R1.b".to_string());

    let mut block_with_internal = block();
    block_with_internal.dut = MessageField::some(dut_with_internal);

    let types = [probe(false)];

    let bench_with_probes = BENCH.split("measurements = {").next().unwrap().to_string()
        + r#"measurements = {
        "first": probe(follower, output = net("out"), probes = [net("DUT/tail")]),
        "second": probe(follower, output = net("out"), probes = [term("DUT/R1.b"), net("DUT/tail")]),
    },
)
"#;
    let spec_with_probes = spec_text(
        r#"
        "both": test(
            measures = [a := bench().first, b := bench().second],
            expect = [
                at_least(a.gain, q("1 V/V"), label = "a"),
                at_least(b.gain, q("1 V/V"), label = "b"),
            ],
        ),
"#,
    );
    let pool_desc = pool();
    let msgs = messages(&pool_desc);
    let bench = read_bench(&bench_with_probes).expect("the bench reads");
    let spec = read_spec(&spec_with_probes).expect("the spec reads");
    let found = plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool: pool_desc,
        types: &types,
        block: &block_with_internal,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
    .expect("planned");
    let requests = &found["probe"].requests;
    assert_eq!(requests.views.len(), 1);
    let view = requests.views.values().next().expect("view");
    let resolved: Vec<(&str, Vec<&str>, &str)> = view
        .probes
        .iter()
        .map(|p| {
            (
                p.path.as_str(),
                p.inside.iter().map(String::as_str).collect(),
                p.net.as_str(),
            )
        })
        .collect();
    // Merged across both calls sharing `follower`, deduplicated and sorted by path.
    assert_eq!(
        resolved,
        vec![
            ("DUT/R1.b", vec!["DUT"], "R1.b"),
            ("DUT/tail", vec!["DUT"], "tail"),
        ]
    );
    // A probe of a connection's form is R1's terminal, whose voltage the type's
    // simulations read, though the block has a net named `R1.b`
    // (proposals/done/names_and_terminals.md, "Only what an author writes is
    // read so"); one of an identifier is a net.
    assert_eq!(
        view.probes
            .iter()
            .map(|p| (p.path.as_str(), p.reading))
            .collect::<Vec<_>>(),
        [("DUT/R1.b", true), ("DUT/tail", false)]
    );

    // Invalid probes (missing net, port of DUT) are refused by `plan` before any type runs.
    for (bad_probe, expected) in [
        (
            r#"net("DUT/missing")"#,
            "has no instance 'missing' or net 'missing'",
        ),
        (r#"net("DUT/out")"#, "'out' is a port of amp_0123456789ab"),
        (
            r#"term("DUT/R1.q")"#,
            "reading 'DUT/R1.q': 'q' isn't a terminal of 'R1', whose terminals are a, b",
        ),
        // R1 is a device, whose connections aren't ports.
        (
            r#"port("DUT/R1.b")"#,
            r#"`port("DUT/R1.b")`: R1 is a device, whose connections are terminals: write `term("DUT/R1.b")`"#,
        ),
        // The block has a net named `R1.b`, and R1 a terminal b.
        (
            r#"net("DUT/R1.b")"#,
            r#"`net("DUT/R1.b")` names a device's terminal or an instance's port, whose voltage is read where it is: write `term("DUT/R1.b")`"#,
        ),
    ] {
        let bad_bench = BENCH.split("measurements = {").next().unwrap().to_string()
            + &format!(
                r#"measurements = {{
        "bad": probe(follower, output = net("out"), probes = [{bad_probe}]),
    }},
)
"#
            );
        let bad_spec = spec_text(
            r#"
        "bad": test(
            measures = [m := bench().bad],
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
"#,
        );
        let pool_desc = pool();
        let msgs = messages(&pool_desc);
        let bench = read_bench(&bad_bench).expect("the bench reads");
        let spec = read_spec(&bad_spec).expect("the spec reads");
        let errors = plan(&Check {
            bench: &bench,
            spec: &spec,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool_desc,
            types: &types,
            block: &block_with_internal,
            messages: &msgs,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .expect_err("invalid probe must be refused");
        assert!(
            errors
                .iter()
                .any(|why| why.contains("bad/0/m/0:") && why.contains(expected)),
            "{bad_probe}: {errors:?}"
        );
    }
}

/// The tests' block with a MOSFET, M1, its drain on `out`, its gate on
/// `inp`, beside a net named `M1.d`, as the drawing parser names an
/// unlabelled net after a terminal.
fn block_with_mosfet() -> BlockUnderTest {
    let mut fixture = dut();
    let amp = &mut fixture.testbench.as_option_mut().expect("package").modules[0];
    let Some(module::Body::Netlist(netlist)) = &mut amp.body else {
        panic!("expected netlist");
    };
    netlist.nets.push("M1.d".to_string());
    netlist.devices.push(Device {
        name: "M1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "out".to_string(),
            g: "inp".to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let mut found = block();
    found.dut = MessageField::some(fixture);
    found
}

/// What planning `terminal`, a `ledare.Terminal`, of `block` gives: its
/// errors, none where it plans.
fn planned_terminal(block: &BlockUnderTest, terminal: &str) -> Vec<String> {
    planned_naming(block, &format!("terminals = [term(\"{terminal}\")]"))
}

/// `planned_terminal`, of `probe`, a reference as the bench writes it.
fn planned_probe(block: &BlockUnderTest, probe: &str) -> Vec<String> {
    planned_naming(block, &format!("probes = [{probe}]"))
}

/// What planning a measurement of `block` with `argument` gives: its errors,
/// none where it plans.
fn planned_naming(block: &BlockUnderTest, argument: &str) -> Vec<String> {
    match with_naming(block, argument, plan) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}

/// What `made` makes of the check of a measurement of `block` with
/// `argument`.
fn with_naming<T>(block: &BlockUnderTest, argument: &str, made: impl FnOnce(&Check) -> T) -> T {
    let types = [probe(false)];
    let given = BENCH.split("measurements = {").next().unwrap().to_string()
        + &format!(
            r#"measurements = {{
        "broken": probe(follower, output = net("out"), {argument}),
    }},
)
"#
        );
    let tested = spec_text(
        r#"
        "broken": test(
            measures = [m := bench().broken],
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
"#,
    );
    let pool_desc = pool();
    let msgs = messages(&pool_desc);
    let bench = read_bench(&given).expect("the bench reads");
    let spec = read_spec(&tested).expect("the spec reads");
    made(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool: pool_desc,
        types: &types,
        block,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
}

#[test]
fn plan_resolves_terminals_by_their_own_walk_and_refuses_bad_ones() {
    let block = block_with_mosfet();
    // M1's drain, never the net named `M1.d`.
    assert_eq!(planned_terminal(&block, "DUT/M1.d"), Vec::<String>::new());
    assert_eq!(planned_terminal(&block, "DUT/M1.g"), Vec::<String>::new());
    // Refused before any type runs, in the walk's words.
    for (terminal, expected) in [
        ("DUT/M9.g", "amp_0123456789ab has no device 'M9'"),
        (
            "DUT/R1.a",
            "'R1' of amp_0123456789ab, of kind ideal_resistor, isn't a MOSFET",
        ),
        (
            "DUT/M1.b",
            "'b', a body, isn't a terminal at which a loop breaks",
        ),
        ("DUT/X1/M1.g", "amp_0123456789ab has no instance 'X1'"),
    ] {
        let errors = planned_terminal(&block, terminal);
        assert!(
            errors
                .iter()
                .any(|why| why.starts_with("broken/0/m/0: ") && why.contains(expected)),
            "{terminal}: {errors:?}"
        );
    }
}

/// A card of the block extracted: a finger of the cell `nfet` on `nets`,
/// drain, gate, source and body, or a resistor between two nodes.
fn extracted_card(name: &str, nets: &[&str]) -> cards::Card {
    let nets: Vec<String> = nets.iter().map(|net| (*net).to_string()).collect();
    cards::Card {
        name: name.to_string(),
        element: Some(if name.starts_with('R') {
            cards::card::Element::Resistor(Box::new(cards::Ideal {
                nets,
                value: "10".to_string(),
                ..Default::default()
            }))
        } else {
            cards::card::Element::Device(Box::new(cards::Device {
                cell: "nfet".to_string(),
                nets,
                ..Default::default()
            }))
        }),
        ..Default::default()
    }
}

#[test]
fn plan_resolves_a_terminal_of_an_extracted_block_through_its_schematic() {
    // The block extracted from its layout, a module of cards, whose
    // schematic names its devices: M1's finger X1, its gate on `inp.t1`,
    // which R1 joins to the port `inp`, and its drain on `out`. The
    // schematic of a block with a layout holds no ideal element, and so
    // not the tests' block's ideal resistor.
    let mut schematic = block_with_mosfet().dut.as_option().expect("a DUT").clone();
    let Some(module::Body::Netlist(netlist)) = &mut schematic
        .testbench
        .as_option_mut()
        .expect("package")
        .modules[0]
        .body
    else {
        panic!("expected netlist");
    };
    netlist.devices.retain(|device| device.name == "M1");
    let mut extracted = block_with_mosfet();
    let fixture = extracted.dut.as_option_mut().expect("a DUT");
    let amp = &mut fixture.testbench.as_option_mut().expect("package").modules[0];
    amp.body = Some(module::Body::Cards(Box::new(Cards {
        cards: vec![
            extracted_card("X1", &["out", "inp.t1", "vss", "vss"]),
            extracted_card("R1", &["inp.t1", "inp"]),
        ],
        ..Default::default()
    })));
    assert!(
        planned_terminal(&extracted, "DUT/M1.g")
            .iter()
            .any(|why| why.contains("DUT is a module of cards without its schematic")),
    );
    // A probe of a connection is refused so too, and one of the cards' own net,
    // whose name has a dot, is that net.
    assert!(
        planned_probe(&extracted, "term(\"DUT/M1.g\")")
            .iter()
            .any(|why| why.contains("a module of cards without its schematic")),
    );
    assert_eq!(
        planned_probe(&extracted, "net(\"DUT/inp.t1\")"),
        Vec::<String>::new()
    );
    extracted.dut.as_option_mut().expect("a DUT").annotated[0].schematic =
        schematic.testbench.clone();
    assert!(
        planned_terminal(&extracted, "DUT/M9.g")
            .iter()
            .any(|why| why.contains("amp_0123456789ab has no device 'M9'"))
    );
    // Its schematic gives M1 a terminal d, so a net isn't what names it.
    assert!(
        planned_probe(&extracted, "net(\"DUT/M1.d\")")
            .iter()
            .any(|why| why.contains("write `term(\"DUT/M1.d\")`")),
    );
    // Without the places of its fingers, the break finds no cut, and the
    // call's error says why, before any type runs.
    assert!(planned_terminal(&extracted, "DUT/M1.g").iter().any(|why| {
        why.starts_with(
            "broken/0/m/0: terminal 'DUT/M1.g': amp_0123456789ab, a block \
                             extracted from its layout, carries no places of its fingers",
        )
    }),);
    extracted.dut.as_option_mut().expect("a DUT").annotated[0].places =
        MessageField::some(compile::Places {
            places: vec![compile::Place {
                device: "M1".to_string(),
                instance: "X1".to_string(),
                polarity: "nmos".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    assert_eq!(
        planned_terminal(&extracted, "DUT/M1.g"),
        Vec::<String>::new()
    );
    // Which net the break cuts, by its module, for a reduction of the wiring
    // to keep whole; none of a schematic, whose breaks need no cut.
    let broken = |block: &BlockUnderTest| {
        with_naming(block, "terminals = [term(\"DUT/M1.g\")]", |check| {
            broken_nets(check, &Own::default())
        })
        .expect("plans")
    };
    assert_eq!(
        broken(&extracted),
        BTreeMap::from([(
            "amp_0123456789ab".to_string(),
            BTreeSet::from(["inp".to_string()])
        )])
    );
    assert_eq!(broken(&block_with_mosfet()), BTreeMap::new());
    // Its drain shares `out`, the port's node: a port is no device, and the
    // cut splits that node.
    assert_eq!(
        planned_terminal(&extracted, "DUT/M1.d"),
        Vec::<String>::new()
    );
    // Another card on its gate's node is refused, naming it: of a cell that
    // the schematic's M1, of none, isn't, so not read as a dummy's.
    let fixture = extracted.dut.as_option_mut().expect("a DUT");
    let amp = &mut fixture.testbench.as_option_mut().expect("package").modules[0];
    let Some(module::Body::Cards(cards)) = &mut amp.body else {
        panic!("cards");
    };
    cards
        .cards
        .push(extracted_card("X2", &["inp.t1", "vss", "vss", "vss"]));
    assert!(
        planned_terminal(&extracted, "DUT/M1.g").iter().any(|why| {
            why.starts_with(
                "broken/0/m/0: terminal 'DUT/M1.g': M1's gate doesn't break after layout",
            ) && why.contains("on inp.t1, terminal 1 of X2, a nfet;")
        }),
        "{:?}",
        planned_terminal(&extracted, "DUT/M1.g")
    );
}

/// A fixture of the switch and the controlled sources around the tests'
/// block: the switch samples `in` onto `held` while `clock` is high, the
/// vcvs buffers `held` onto `buffered`, which the block follows, and the
/// vccs drives `summed` from the block's output. `switch` is its switch's
/// element, `""` for none, and its labels.
fn sampled(switch: &str) -> String {
    let (element, labels) = if switch.is_empty() {
        (String::new(), "")
    } else {
        (
            format!("        \"SW\": {switch},\n"),
            r#"        label(net("in"), at = term("SW.a")),
        label(net("held"), at = term("SW.b")),
        label(net("clock"), at = term("SW.cp")),
        label(net("vss"), at = term("SW.cn")),
"#,
        )
    };
    format!(
        r#"sampled = fixture(
    ground = net("vss"),
    elements = {{
        "DUT": dut(at = (60, 12)),
        "VDD": vsource(condition().vdd, at = (4, 30)),
{element}        "EBUF": vcvs(q("2 V/V"), at = (26, 12)),
        "GSUM": vccs(q("1 mA") / q("1 V"), at = (42, 12)),
    }},
    labels = [
{labels}        label(net("buffered"), at = term("EBUF.p")),
        label(net("vss"), at = term("EBUF.n")),
        label(net("held"), at = term("EBUF.cp")),
        label(net("vss"), at = term("EBUF.cn")),
        label(net("summed"), at = term("GSUM.p")),
        label(net("vss"), at = term("GSUM.n")),
        label(net("out"), at = term("GSUM.cp")),
        label(net("vss"), at = term("GSUM.cn")),
        label(net("buffered"), at = port("DUT.inp")),
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vss"), at = term("VDD.n")),
    ],
)

bench(
    measurements = {{}},
)
"#
    )
}

const SWITCH: &str = r#"switch(on = q("1 kohm"), off = q("1e12 ohm"), threshold = condition().vdd / 2, width = q("100 mV"), at = (10, 12))"#;

/// The testbench of `bench`'s one fixture at the typical corner, or why it
/// can't be built.
fn built_of(bench: &str) -> Result<compile::Fixture, String> {
    let pool = pool();
    let messages = messages(&pool);
    let bench = read_bench(bench).expect("the bench reads");
    let none = BTreeMap::new();
    let formulas = no_formulas();
    let values = Values::new(&formulas, "test.bench");
    let at = condition("tt", 1.0);
    let scope = Scope {
        messages: &messages,
        condition: &at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &none,
        formulas: &values,
        block: None,
    };
    built(&bench.fixtures[0], &scope, &dut(), "test.bench")
}

/// The devices of `fixture`'s testbench's own module, by their names.
fn own_devices(fixture: &compile::Fixture) -> BTreeMap<String, device::Kind> {
    let package = fixture.testbench.as_option().expect("a package");
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("no netlist");
    };
    netlist
        .devices
        .iter()
        .map(|d| (d.name.clone(), d.kind.clone().expect("a kind")))
        .collect()
}

#[test]
fn a_fixtures_switch_and_controlled_sources_are_the_circuits() {
    let found = built_of(&sampled(SWITCH)).expect("the testbench");
    let vdd = condition("tt", 1.0).vdd(&pdk()).expect("a supply");
    let devices = own_devices(&found);
    assert_eq!(
        devices.get("SW"),
        Some(&device::Kind::Switch(Box::new(Switch {
            a: "in".to_string(),
            b: "held".to_string(),
            cp: "clock".to_string(),
            cn: GROUND.to_string(),
            on: 1e3,
            off: 1e12,
            threshold: vdd / 2.0,
            width: 0.1,
            ..Default::default()
        })))
    );
    assert_eq!(
        devices.get("EBUF"),
        Some(&device::Kind::Vcvs(Box::new(Vcvs {
            p: "buffered".to_string(),
            n: GROUND.to_string(),
            cp: "held".to_string(),
            cn: GROUND.to_string(),
            gain: 2.0,
            ..Default::default()
        })))
    );
    // In S, from A/V.
    assert_eq!(
        devices.get("GSUM"),
        Some(&device::Kind::Vccs(Box::new(Vccs {
            p: "summed".to_string(),
            n: GROUND.to_string(),
            cp: "out".to_string(),
            cn: GROUND.to_string(),
            siemens: 1e-3,
            ..Default::default()
        })))
    );
}

#[test]
fn a_switch_outside_its_bounds_is_refused_where_its_testbench_is_built() {
    for (old, new, problem) in [
        (
            r#"off = q("1e12 ohm")"#,
            r#"off = q("1.5 kohm")"#,
            "SW: off resistance must be at least twice the on resistance, got 1500.0 and 1000.0",
        ),
        (
            r#"on = q("1 kohm")"#,
            r#"on = q("1e-9 ohm")"#,
            "SW: on resistance must be from 1e-6 ohm to 1e15 ohm, got 1e-09",
        ),
        (
            r#"width = q("100 mV")"#,
            r#"width = q("2 MV")"#,
            "SW: width must be from 1e-9 V to 1e6 V, got 2000000.0",
        ),
    ] {
        let why = built_of(&sampled(&SWITCH.replace(old, new))).expect_err(new);
        let (head, tail) = why.split_once("\n  ").expect("a problem");
        assert_eq!(
            head,
            "test.bench: sampled's testbench is an invalid circuit:"
        );
        assert!(
            tail.starts_with("testbench_") && tail.ends_with(&format!("/{problem}")),
            "{new}: {tail}"
        );
    }
}

#[test]
fn a_fixtures_switch_and_controlled_sources_reach_the_deck() {
    let mut context = sim_compile::netlister::CircuitContext::default();
    // The controlled sources as ngspice's E and G cards, of their figures.
    let found = built_of(&sampled("")).expect("the testbench");
    let package = found.testbench.as_option().expect("a package");
    let text =
        sim_compile::netlister::circuit(package, None, &mut context).expect("a deck's circuit");
    let cards: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("EEBUF ") || line.starts_with("GGSUM "))
        .collect();
    assert_eq!(cards.len(), 2, "{text}");
    assert!(cards[0].ends_with(" 2.0"), "{text}");
    assert!(cards[1].ends_with(" 0.001"), "{text}");
    // The switch reaches the netlister, which writes it as a behavioural
    // source that reads its control from a node of its own, which its
    // control's resistor and source hold (ledare/toolbox/ngspice/docs/
    // decisions.md, "A switch is a behavioural current source of its law,
    // ...").
    let found = built_of(&sampled(SWITCH)).expect("the testbench");
    let package = found.testbench.as_option().expect("a package");
    let text =
        sim_compile::netlister::circuit(package, None, &mut context).expect("a deck's circuit");
    assert!(
        text.lines()
            .any(|line| line == "RSW#control SW#control 0 1.0 noisy=0"),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("GSW#control 0 SW#control ") && line.ends_with(" 1.0")),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("BSW ") && line.contains("v(SW#control)")),
        "{text}"
    );
}

#[test]
fn plan_refuses_eligible_limit_unit_mismatches_and_accepts_neighbours() {
    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let base_block = block();

    let make_messages = |req_fields: &[(&str, f64, &str)]| {
        let mut fields = vec![("load", quantity(&pool, 1e-12, "F"))];
        for (name, val, unit) in req_fields {
            fields.push((name, quantity(&pool, *val, unit)));
        }
        let params = message(
            &pool,
            PARAMETERS,
            vec![
                ("bias_current", quantity(&pool, 5.0, "uA")),
                ("fraction", Field::F64(0.25)),
            ],
        );
        let reqs = message(&pool, REQUIREMENTS, fields);
        Messages::decode(
            pool.clone(),
            PARAMETERS,
            &params.encode_to_vec(),
            REQUIREMENTS,
            &reqs.encode_to_vec(),
        )
        .expect("messages")
    };

    let plan_with = |src: &str,
                     msgs: &Messages,
                     blk: &BlockUnderTest,
                     unsimulated: &[String],
                     defers_layout: bool| {
        let parsed = read_spec(src).expect("spec parses");
        plan(&Check {
            bench: &bench,
            spec: &parsed,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool.clone(),
            types: &types,
            block: blk,
            messages: msgs,
            stages: 1,
            unsimulated,
            defers_layout,
        })
    };

    let placed_err = |src: &str, label: &str, body: &str| -> String {
        let needle = format!("label = \"{label}\"");
        for (idx, line) in src.lines().enumerate() {
            if let Some(pos) = line.find(&needle) {
                let col = pos + "label = ".len() + 1;
                return format!("test.spec:{}:{col}: {body}", idx + 1);
            }
        }
        panic!("label {label:?} not found in spec:\n{src}");
    };

    let msgs_empty = make_messages(&[]);
    let msgs_db = make_messages(&[("min_dc_gain", 45.0, "dB")]);
    let msgs_between_bad = make_messages(&[("low", 100.0, "mV"), ("high", 0.0, "dBV")]);
    let msgs_between_ok = make_messages(&[("low", 100.0, "mV"), ("high", 1.0, "V")]);
    let msgs_target_v = make_messages(&[("target", 1.0, "V")]);
    let msgs_tol_db = make_messages(&[("min_gain_db", 1.0, "dB")]);
    let msgs_tol_vv = make_messages(&[("gain_tol", 5.0, "V/V")]);

    // 1. File in dB about which a band is a factor, not absolute.
    let file_db_tol = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(amplitude_db(gain.gain), r().min_dc_gain, absolute = q("10 V/V"), label = "dc_gain")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&file_db_tol, &msgs_db, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &file_db_tol,
            "dc_gain",
            "dc_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (r().min_dc_gain is in dB)"
        )]
    );
    let file_db_tol_ok = file_db_tol.replace(r#"absolute = q("10 V/V")"#, r#"factor = q("1 dB")"#);
    assert!(plan_with(&file_db_tol_ok, &msgs_db, &base_block, &[], false).is_ok());

    // 2. `between` bounds of two kinds from a file; of one kind, in two
    //    units, they convert.
    let between_file = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [between(gain.levels["a"], r().low, r().high, label = "lvl")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&between_file, &msgs_between_bad, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &between_file,
            "lvl",
            "lvl: a range's bounds are in units of one kind that convert into each other, not in mV and dBV (r().low is in mV and r().high is in dBV)"
        )]
    );
    assert!(plan_with(&between_file, &msgs_between_ok, &base_block, &[], false).is_ok());

    // 3. A relative band about a file's dB.
    let relative_db = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(amplitude_db(gain.gain), r().min_dc_gain, relative = 0.05, label = "gain_rel")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&relative_db, &msgs_db, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &relative_db,
            "gain_rel",
            "gain_rel: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative (r().min_dc_gain is in dB)"
        )]
    );

    // 3b. A slope per % times a field declared `%` is a difference in dB, a
    //     factor's target, whichever of % and 1 its file writes, as the
    //     figure reads in its field's declared unit (`scope::declared`).
    let slope_target = spec_text(
        r#"
        "t": test(
            expect = [within(q("1 dB"), q("10 dB/%") * r().fraction_pct, factor = q("1 dB"), label = "slope")],
        ),
        "#,
    );
    for written in [(0.1, "%"), (0.001, "1")] {
        let msgs = make_messages(&[("fraction_pct", written.0, written.1)]);
        assert!(
            plan_with(&slope_target, &msgs, &base_block, &[], false).is_ok(),
            "{written:?}"
        );
    }

    // 4. Swept axis with units of two kinds across conditions; of one kind,
    //    they convert.
    let swept_axis = spec_text(
        r#"
        "t": test(
            conditions = sweep("lvl", q("1 V"), q("0 dBV")),
            expect = [within(q("1 V"), condition()["lvl"], absolute = q("5 mV"), label = "lvl")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&swept_axis, &msgs_empty, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &swept_axis,
            "lvl",
            "lvl: a band about a target in dBV is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (condition()[\"lvl\"] is in dBV)"
        )]
    );
    let swept_axis_ok = swept_axis.replace(r#"q("0 dBV")"#, r#"q("500 mV")"#);
    assert!(plan_with(&swept_axis_ok, &msgs_empty, &base_block, &[], false).is_ok());

    // 5. `process()` gradient (present vs unset).
    let mut block_with_grad = base_block.clone();
    block_with_grad.threshold_gradient = MessageField::some(Quantity {
        value: Some(10.0),
        unit: Some("V/m".to_string()),
        ..Default::default()
    });
    let process_spec = spec_text(
        r#"
        "t": test(
            expect = [within(q("10 V/m"), process().threshold_gradient, factor = q("1 mV/mm"), label = "grad")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&process_spec, &msgs_empty, &block_with_grad, &[], false).unwrap_err(),
        [placed_err(
            &process_spec,
            "grad",
            "grad: a factor about a target in V/m is a number of at least 1, factor = 1.1, not a value in mV/mm (process().threshold_gradient is in V/m)"
        )]
    );
    let process_spec_ok =
        process_spec.replace(r#"factor = q("1 mV/mm")"#, r#"absolute = q("1 mV/mm")"#);
    assert!(plan_with(&process_spec_ok, &msgs_empty, &block_with_grad, &[], false).is_ok());
    // Unset `process()` gradient is `Unknown`, never a plan error.
    let mut block_no_grad = base_block.clone();
    block_no_grad.threshold_gradient = MessageField::none();
    assert!(plan_with(&process_spec, &msgs_empty, &block_no_grad, &[], false).is_ok());

    // 6. `at = pvt(...)` (bench instance with `at = pvt(...)` and condition formula `pvt`).
    let at_pvt_spec = r#"
pvt = corners("tt", "ss") * temperatures(-40, 27, 125)
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = pvt,
            measures = [nominal := bench().nominal_gain],
            expect = [within(amplitude_db(nominal.gain), r().min_dc_gain, absolute = q("10 V/V"), label = "nom_gain")],
        ),
    },
)
"#;
    // Six conditions deduplicate to one error.
    assert_eq!(
        plan_with(at_pvt_spec, &msgs_db, &base_block, &[], false).unwrap_err(),
        [placed_err(
            at_pvt_spec,
            "nom_gain",
            "nom_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (r().min_dc_gain is in dB)"
        )]
    );

    // 7. Sum of products of conditions.
    let sum_of_products = spec_text(
        r#"
        "t": test(
            conditions = corners("tt") * sweep("iin", q("1 uA")) + corners("ff") * sweep("iin", q("1 mA")),
            expect = [within(p().bias_current, condition()["iin"], factor = q("1 uA"), label = "sop")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&sum_of_products, &msgs_empty, &base_block, &[], false).unwrap_err(),
        ["uA", "mA"].map(|unit| placed_err(
            &sum_of_products,
            "sop",
            &format!(
                "sop: a factor about a target in {unit} is a number of at least 1, factor = 1.1, not a value in uA (condition()[\"iin\"] is in {unit})"
            )
        ))
    );
    let sum_of_products_ok =
        sum_of_products.replace(r#"factor = q("1 uA")"#, r#"absolute = q("1 uA")"#);
    assert!(plan_with(&sum_of_products_ok, &msgs_empty, &base_block, &[], false).is_ok());

    // 8. Formula over a file field (and literal alias substituted in place).
    let formula_spec = r#"
target_gain = r().min_dc_gain * q("0 dB")
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(amplitude_db(gain.gain), target_gain, absolute = q("10 V/V"), label = "fgain")],
        ),
    },
)
"#;
    assert_eq!(
        plan_with(formula_spec, &msgs_db, &base_block, &[], false).unwrap_err(),
        [placed_err(
            formula_spec,
            "fgain",
            "fgain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (r().min_dc_gain is in dB)"
        )]
    );
    let formula_spec_ok =
        formula_spec.replace(r#"absolute = q("10 V/V")"#, r#"factor = q("1 dB")"#);
    assert!(plan_with(&formula_spec_ok, &msgs_db, &base_block, &[], false).is_ok());

    let literal_alias_spec = r#"
cold = q("40 degC")
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            expect = [within(condition().temperature, -cold, relative = 0.05, label = "temp")],
        ),
    },
)
"#;
    assert_eq!(
        plan_with(literal_alias_spec, &msgs_empty, &base_block, &[], false).unwrap_err(),
        [placed_err(
            literal_alias_spec,
            "temp",
            "temp: a band about a target in degC is absolute, with a tolerance in K, absolute = q(\"1 K\"), not relative, as a ratio of temperatures in degC depends on where their zero is"
        )]
    );

    // 9. Measured scalar bound (`gain.gain` declared in `V/V`), its
    //    tolerance a file's field of dB or of V/V.
    let measured_bound = |tolerance: &str| {
        spec_text(&format!(
            r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(gain.gain, gain.gain, absolute = r().{tolerance}, label = "mbound")],
        ),
        "#
        ))
    };
    let measured_bound_file = measured_bound("min_gain_db");
    assert_eq!(
        plan_with(&measured_bound_file, &msgs_tol_db, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &measured_bound_file,
            "mbound",
            "mbound: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in V/V: hold the value and its target in dB, not the tolerance in V/V (gain.gain is in V/V and r().min_gain_db is in dB)"
        )]
    );
    assert!(
        plan_with(
            &measured_bound("gain_tol"),
            &msgs_tol_vv,
            &base_block,
            &[],
            false
        )
        .is_ok()
    );

    // 10. `each`, `worst`, and `sum` value wrappers with scalar eligible limits.
    // Under `each(...)`, the plan refusal names the written label template.
    let each_scalar = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(each(gain.levels), r().target, factor = q("10 mV"), label = "lvl_{}")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&each_scalar, &msgs_target_v, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &each_scalar,
            "lvl_{}",
            "lvl_{}: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV (r().target is in V)"
        )]
    );
    let each_scalar_ok = each_scalar.replace(r#"factor = q("10 mV")"#, r#"absolute = q("10 mV")"#);
    assert!(plan_with(&each_scalar_ok, &msgs_target_v, &base_block, &[], false).is_ok());

    let every_scalar = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [between(worst(gain.levels), r().low, r().high, label = "all_lvl")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&every_scalar, &msgs_between_bad, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &every_scalar,
            "all_lvl",
            "all_lvl: a range's bounds are in units of one kind that convert into each other, not in mV and dBV (r().low is in mV and r().high is in dBV)"
        )]
    );
    assert!(plan_with(&every_scalar, &msgs_between_ok, &base_block, &[], false).is_ok());

    let sum_scalar = spec_text(
        r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(sum(gain.levels), r().target, factor = q("10 mV"), label = "sum_lvl")],
        ),
        "#,
    );
    assert_eq!(
        plan_with(&sum_scalar, &msgs_target_v, &base_block, &[], false).unwrap_err(),
        [placed_err(
            &sum_scalar,
            "sum_lvl",
            "sum_lvl: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV (r().target is in V)"
        )]
    );
    let sum_scalar_ok = sum_scalar.replace(r#"factor = q("10 mV")"#, r#"absolute = q("10 mV")"#);
    assert!(plan_with(&sum_scalar_ok, &msgs_target_v, &base_block, &[], false).is_ok());

    for word in ["greatest", "least", "peak_to_peak"] {
        let reduced = spec_text(&format!(
            r#"
        "t": test(
            measures = [gain := bench().gain],
            expect = [within({word}(gain.levels), r().target, factor = q("10 mV"), label = "{word}_lvl")],
        ),
        "#
        ));
        assert_eq!(
            plan_with(&reduced, &msgs_target_v, &base_block, &[], false).unwrap_err(),
            [placed_err(
                &reduced,
                &format!("{word}_lvl"),
                &format!(
                    "{word}_lvl: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV (r().target is in V)"
                )
            )]
        );
        let reduced_ok = reduced.replace(r#"factor = q("10 mV")"#, r#"absolute = q("10 mV")"#);
        assert!(plan_with(&reduced_ok, &msgs_target_v, &base_block, &[], false).is_ok());
    }

    // 11. `--defer-layout` and `unsimulated` skip non-planned tests.
    let deferred_and_unsimulated = spec_text(
        r#"
        "ok": test(
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("1 V/V"), label = "ok")],
        ),
        "area_bad": test(
            expect = [
                at_most(layout().area, q("1 m^2"), label = "area"),
                within(q("0 dB"), r().min_dc_gain, absolute = q("10 V/V"), label = "deferred_bad"),
            ],
        ),
        "grad_bad": test(
            measures = [gains := gradients(bench().gain)],
            expect = [within(q("0 dB"), r().min_dc_gain, absolute = q("10 V/V"), label = "grad_bad")],
        ),
        "#,
    );
    // Deferred layout test skipped when `defers_layout = true`; gradients test skipped when unsimulated.
    assert!(
        plan_with(
            &deferred_and_unsimulated,
            &msgs_db,
            &base_block,
            &["gradients".to_string()],
            true,
        )
        .is_ok()
    );
    // When both are planned, both are refused.
    let both_errs =
        plan_with(&deferred_and_unsimulated, &msgs_db, &base_block, &[], false).unwrap_err();
    assert_eq!(both_errs.len(), 2, "{both_errs:?}");
    assert!(both_errs[0].contains("deferred_bad:"));
    assert!(both_errs[1].contains("grad_bad:"));

    // 12. Unset file field, `Held::Table`, `Held::Keyed`, and crossing bounds
    //     are `Unknown`, never a plan error.
    let unknown_bounds = r#"
tbl = {0: r().min_dc_gain, 1: q("10 dB")}[condition()["mode"]]
derived = tbl * q("0 dB")
keyed = {"a": r().target, "b": q("1 V")}
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [gain := bench().gain],
            expect = [
                within(amplitude_db(gain.gain), tbl, factor = q("1 dB"), label = "from_table"),
                within(amplitude_db(gain.gain), derived, factor = q("1 dB"), label = "from_table_chain"),
                within(each(gain.levels), each(keyed), absolute = q("10 mV"), label = "from_keyed_{}"),
                within(amplitude_db(gain.gain), r().min_dc_gain, factor = q("1 dB"), label = "unset_field"),
            ],
        ),
    },
)
"#;
    // `msgs_empty` leaves `r().min_dc_gain` and `r().target` unset -> all four are Unknown.
    assert!(plan_with(unknown_bounds, &msgs_empty, &base_block, &[], false).is_ok());

    // 13. Deep chain of plain value formulas (8,000 formulas on a 2 MiB thread
    //     stack — well past the e8e8a9caf overflow thresholds in both fastbuild
    //     and opt): accepted for a valid Hz chain, and refused with provenance
    //     when either the root or the tip of the chain reads a file field in dB
    //     about which a band is a factor (with accepted factor neighbours).
    let chain_len = 8000usize;
    let mut hz_chain = String::from("f0 = q(\"1 Hz\") * 1\n");
    for i in 1..chain_len {
        hz_chain.push_str(&format!("f{i} = f{} * 1\n", i - 1));
    }
    let last = chain_len - 1;
    hz_chain.push_str(&format!(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{
        "t": test(
            expect = [within(q("1 Hz"), f{last}, absolute = q("1 Hz"), label = "freq")],
        ),
    }},
)
"#
    ));
    let chain_spec_tail = format!(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{
        "t": test(
            measures = [gain := bench().gain],
            expect = [within(amplitude_db(gain.gain), f{last}, absolute = q("10 V/V"), label = "chain_gain")],
        ),
    }},
)
"#
    );
    let mut db_chain_root = String::from("f0 = r().min_dc_gain ** 1\n");
    for i in 1..chain_len {
        db_chain_root.push_str(&format!("f{i} = f{} ** 1\n", i - 1));
    }
    db_chain_root.push_str(&chain_spec_tail);
    let db_chain_root_ok =
        db_chain_root.replace(r#"absolute = q("10 V/V")"#, r#"factor = q("1 dB")"#);

    let mut db_chain_tip = String::from("f0 = 1 * 1\n");
    for i in 1..(chain_len - 1) {
        db_chain_tip.push_str(&format!("f{i} = f{} * 1\n", i - 1));
    }
    db_chain_tip.push_str(&format!(
        "f{last} = r().min_dc_gain ** f{}\n",
        chain_len - 2
    ));
    db_chain_tip.push_str(&chain_spec_tail);
    let db_chain_tip_ok =
        db_chain_tip.replace(r#"absolute = q("10 V/V")"#, r#"factor = q("1 dB")"#);

    let expected_db_chain_root_err = placed_err(
        &db_chain_root,
        "chain_gain",
        "chain_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (r().min_dc_gain is in dB)",
    );
    let expected_db_chain_tip_err = placed_err(
        &db_chain_tip,
        "chain_gain",
        "chain_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (r().min_dc_gain is in dB)",
    );
    let parsed_hz = read_spec(&hz_chain).expect("hz chain parses");
    let parsed_db_root = read_spec(&db_chain_root).expect("db chain root parses");
    let parsed_db_root_ok = read_spec(&db_chain_root_ok).expect("db chain root ok parses");
    let parsed_db_tip = read_spec(&db_chain_tip).expect("db chain tip parses");
    let parsed_db_tip_ok = read_spec(&db_chain_tip_ok).expect("db chain tip ok parses");
    let pool_clone = pool.clone();
    let bench_clone = bench.clone();
    let types_clone = types.to_vec();
    let block_clone = base_block.clone();
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let check_spec = |spec: &Spec, msgs: &Messages| {
                plan(&Check {
                    bench: &bench_clone,
                    spec,
                    bench_file: "test.bench",
                    spec_file: "test.spec",
                    pool: pool_clone.clone(),
                    types: &types_clone,
                    block: &block_clone,
                    messages: msgs,
                    stages: 1,
                    unsimulated: &[],
                    defers_layout: false,
                })
            };
            let params = message(
                &pool_clone,
                PARAMETERS,
                vec![("bias_current", quantity(&pool_clone, 5.0, "uA"))],
            );
            let reqs_db = message(
                &pool_clone,
                REQUIREMENTS,
                vec![
                    ("load", quantity(&pool_clone, 1e-12, "F")),
                    ("min_dc_gain", quantity(&pool_clone, 45.0, "dB")),
                ],
            );
            let msgs_db = Messages::decode(
                pool_clone.clone(),
                PARAMETERS,
                &params.encode_to_vec(),
                REQUIREMENTS,
                &reqs_db.encode_to_vec(),
            )
            .expect("messages");
            assert!(check_spec(&parsed_hz, &msgs_db).is_ok());
            assert_eq!(
                check_spec(&parsed_db_root, &msgs_db).unwrap_err(),
                [expected_db_chain_root_err]
            );
            assert!(check_spec(&parsed_db_root_ok, &msgs_db).is_ok());
            assert_eq!(
                check_spec(&parsed_db_tip, &msgs_db).unwrap_err(),
                [expected_db_chain_tip_err]
            );
            assert!(check_spec(&parsed_db_tip_ok, &msgs_db).is_ok());
        })
        .expect("spawn 2 MiB thread")
        .join()
        .expect("deep formula chain did not overflow 2 MiB stack");

    // 14. Refusals across differing swept-axis signatures are reported strictly
    //     in spec order (expectation order before condition order), even when
    //     the first signature refuses a later expectation first.
    let swept_order = spec_text(
        r#"
        "units": test(
            conditions = corners("tt") * sweep("level", q("1 V")) + corners("ff") * sweep("level", q("0 dBV")),
            expect = [
                within(q("1 V"), condition()["level"], absolute = q("1 mV"), label = "first"),
                within(q("1 V"), condition()["level"], factor = q("1 dB"), label = "second"),
            ],
        ),
"#,
    );
    assert_eq!(
        plan_with(&swept_order, &msgs_empty, &base_block, &[], false).unwrap_err(),
        [
            placed_err(
                &swept_order,
                "first",
                "first: a band about a target in dBV is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute (condition()[\"level\"] is in dBV)",
            ),
            placed_err(
                &swept_order,
                "second",
                "second: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB (condition()[\"level\"] is in V)",
            ),
        ]
    );

    // 15. A relative band with an eligible scalar target and a crossing
    //     fraction (`each(...)`) is still decided at plan time.
    let msgs_target_dbv = make_messages(&[("target", -40.0, "dBV")]);
    let crossing_fraction_rel = spec_text(
        r#"
        "ratios": test(
            measures = [gain := bench().gain],
            expect = [
                within(each(gain.errors), r().target, relative = each(gain.fractions), label = "{}_err"),
            ],
        ),
"#,
    );
    assert_eq!(
        plan_with(
            &crossing_fraction_rel,
            &msgs_target_dbv,
            &base_block,
            &[],
            false
        )
        .unwrap_err(),
        [placed_err(
            &crossing_fraction_rel,
            "{}_err",
            "{}_err: a band about a target in dBV is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative (r().target is in dBV)",
        )]
    );
    assert!(
        plan_with(
            &crossing_fraction_rel,
            &msgs_target_v,
            &base_block,
            &[],
            false
        )
        .is_ok()
    );
}

#[test]
fn plan_limit_formula_cache_stays_bounded_across_many_signatures() {
    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let base_block = block();
    let msgs = messages(&pool);
    let pdk = base_block.pdk.as_option().expect("pdk");

    let inspect = |src: &str| {
        let parsed = read_spec(src).expect("spec parses");
        let spec_formulas = Formulas::of(&parsed.formulas, "test.spec").expect("formulas");
        let tests = checked(&parsed, &[], false).expect("checked").run;
        let planned_tests: Vec<_> = tests
            .into_iter()
            .map(|test| {
                let expanded = spec_formulas
                    .expanded(&test.conditions, &test.added, "test.spec")
                    .expect("expanded");
                let conditions = resolve(&expanded, pdk).expect("resolved");
                (test, conditions)
            })
            .collect();
        let check = Check {
            bench: &bench,
            spec: &parsed,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool.clone(),
            types: &types,
            block: &base_block,
            messages: &msgs,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        };
        crate::limit_units::inspect_plan_limits_with_stats(&check, &planned_tests)
    };

    // 1. Exact shape of the reviewer's OOM repro: 3,000 formulas and 16,384
    //    distinct swept-axis combinations (`a0 * ... * a13`), with one test
    //    reading only `f0`. Memory stays linear in reached formulas, never
    //    `formulas × signatures`.
    let mut base_formulas = String::from("f0 = q(\"1 V\") * 1\n");
    for i in 1..3000 {
        base_formulas.push_str(&format!("f{i} = f{}\n", i - 1));
    }
    for k in 0..14 {
        base_formulas.push_str(&format!(
            "a{k} = corners(\"tt\") + sweep(\"axis{k}\", q(\"1 V\"))\n"
        ));
    }
    let sweep_only = format!(
        "{base_formulas}spec(\n\
            no_dc_state = \"none\",\n\
            no_activity = \"none\",\n\
            no_steering = \"none\",\n\
            tests = {{\n\
                \"sweep\": test(\n\
                    conditions = a0 * a1 * a2 * a3 * a4 * a5 * a6 * a7 * a8 * a9 * a10 * a11 * a12 * a13,\n\
                    expect = [within(f0, f0, absolute = f0, label = \"voltage\")],\n\
                ),\n\
            }},\n\
        )\n"
    );
    let (errors, outcomes, stats) = inspect(&sweep_only);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].decided && !outcomes[0].refused);
    assert_eq!(stats.peak_formula_cache_entries, 1);
    assert_eq!(stats.conditions_checked, 1);

    let chain_and_sweep = format!(
        "{base_formulas}spec(\n\
            no_dc_state = \"none\",\n\
            no_activity = \"none\",\n\
            no_steering = \"none\",\n\
            tests = {{\n\
                \"chain\": test(expect = [within(f2999, f2999, absolute = f2999, label = \"voltage\")]),\n\
                \"sweep\": test(\n\
                    conditions = a0 * a1 * a2 * a3 * a4 * a5 * a6 * a7 * a8 * a9 * a10 * a11 * a12 * a13,\n\
                    expect = [within(f0, f0, absolute = f0, label = \"voltage\")],\n\
                ),\n\
            }},\n\
        )\n"
    );
    let (errors, outcomes, stats) = inspect(&chain_and_sweep);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(|o| o.decided && !o.refused));
    assert_eq!(stats.peak_formula_cache_entries, 3000);
    assert_eq!(stats.conditions_checked, 2);

    // 2. Axis-dependent sparse case where all 256 signatures genuinely differ
    //    on axes read by `f0` (so condition deduplication cannot collapse them)
    //    alongside 2,999 unreached formulas: peak cache size is still 1.
    let mut axis_sparse = String::from(
        "f0 = condition()[\"axis0\"] * condition()[\"axis1\"] * condition()[\"axis2\"] \
         * condition()[\"axis3\"] * condition()[\"axis4\"] * condition()[\"axis5\"] \
         * condition()[\"axis6\"] * condition()[\"axis7\"]\n",
    );
    for i in 1..3000 {
        axis_sparse.push_str(&format!("f{i} = q(\"1 V\") * {i}\n"));
    }
    for k in 0..8 {
        axis_sparse.push_str(&format!(
            "a{k} = sweep(\"axis{k}\", q(\"1 V\"), q(\"1 mV\"))\n"
        ));
    }
    axis_sparse.push_str(
        "spec(\n\
            no_dc_state = \"none\",\n\
            no_activity = \"none\",\n\
            no_steering = \"none\",\n\
            tests = {\n\
                \"sweep\": test(\n\
                    conditions = a0 * a1 * a2 * a3 * a4 * a5 * a6 * a7,\n\
                    expect = [within(f0, f0, absolute = f0, label = \"prod\")],\n\
                ),\n\
            },\n\
        )\n",
    );
    let (errors, outcomes, stats) = inspect(&axis_sparse);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].decided && !outcomes[0].refused);
    assert_eq!(stats.conditions_checked, 256);
    assert_eq!(stats.peak_formula_cache_entries, 1);

    // 3. Axis-dependent chain of 50 formulas across 64 distinct signatures:
    //    working map is cleared and reused per signature, so peak cache size is
    //    50 (linear in reached formulas, never 50 × 64 = 3,200).
    let mut axis_chain = String::from(
        "f0 = condition()[\"axis0\"] * condition()[\"axis1\"] * condition()[\"axis2\"] \
         * condition()[\"axis3\"] * condition()[\"axis4\"] * condition()[\"axis5\"]\n",
    );
    for i in 1..50 {
        axis_chain.push_str(&format!("f{i} = f{} * 1\n", i - 1));
    }
    for k in 0..6 {
        axis_chain.push_str(&format!(
            "a{k} = sweep(\"axis{k}\", q(\"1 V\"), q(\"1 mV\"))\n"
        ));
    }
    axis_chain.push_str(
        "spec(\n\
            no_dc_state = \"none\",\n\
            no_activity = \"none\",\n\
            no_steering = \"none\",\n\
            tests = {\n\
                \"sweep\": test(\n\
                    conditions = a0 * a1 * a2 * a3 * a4 * a5,\n\
                    expect = [within(f49, f49, absolute = f49, label = \"prod\")],\n\
                ),\n\
            },\n\
        )\n",
    );
    let (errors, outcomes, stats) = inspect(&axis_chain);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].decided && !outcomes[0].refused);
    assert_eq!(stats.conditions_checked, 64);
    assert_eq!(stats.peak_formula_cache_entries, 50);
}

#[test]
fn needs_layout_and_limit_units_walk_through_derived_values() {
    // 1. `needs_layout` walks expectations (value and limits) through chained
    // derived values, returning `Some` for `layout().area`/`layout().width`
    // and `None` for `layout().coupling` or measures alone.
    let layout_spec = read_spec(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "via_value": test(
            derived = [a := layout().area, b := a * 1.1],
            expect = [at_most(b, q("100 um^2"), label = "area")],
        ),
        "via_limit": test(
            derived = [w := layout().width],
            expect = [at_most(q("1 um"), w, label = "width")],
        ),
        "coupling_only": test(
            derived = [c := sum(abs(layout().coupling["ibias"]))],
            expect = [at_most(c, q("10 fF"), label = "c")],
        ),
        "measure_only": test(
            measures = [m := bench().gain],
            derived = [g := m.gain * 2],
            expect = [at_least(g, q("2 V/V"), label = "g")],
        ),
    },
)
"#,
    )
    .expect("spec parses");
    assert!(needs_layout(&layout_spec.tests[0]).is_some());
    assert!(needs_layout(&layout_spec.tests[1]).is_some());
    assert!(needs_layout(&layout_spec.tests[2]).is_none());
    assert!(needs_layout(&layout_spec.tests[3]).is_none());

    // 2. `limit_units::inspect_plan_limits` decides scalar derived bounds
    // (including across swept axes) and treats collection-reduction derived
    // bounds as Unknown.
    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let msgs = messages(&pool);
    let blk = block();
    let spec_src = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "swept_derived": test(
            conditions = sweep("ref", q("1 V"), q("0 dBV")),
            derived = [a := condition()["ref"], b := a],
            expect = [within(q("2 V"), b, factor = q("1 dB"), label = "v")],
        ),
        "reduction_unknown": test(
            measures = [m := bench().gain],
            derived = [hi := greatest(m.errors)],
            expect = [between(q("1 V"), q("0 V"), hi, label = "e")],
        ),
    },
)
"#;
    let parsed = read_spec(spec_src).expect("spec parses");
    let pdk = pdk();
    let formulas = Formulas::of(&parsed.formulas, "test.spec").expect("formulas");
    let planned_tests: Vec<(&spec_format::model::Test, Vec<Condition>)> = parsed
        .tests
        .iter()
        .map(|t| {
            let expanded = formulas
                .expanded(&t.conditions, &t.added, "test.spec")
                .expect("expanded");
            (t, resolve(&expanded, &pdk).expect("resolved"))
        })
        .collect();
    let check = Check {
        bench: &bench,
        spec: &parsed,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool: pool.clone(),
        types: &types,
        block: &blk,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    };
    let (errors, outcomes) = crate::limit_units::inspect_plan_limits(&check, &planned_tests);
    // At condition ref = 1 V, target `b` is in V, about which a factor is a
    // number, not in dB -> refused; at 0 dBV it is a level's.
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("condition()[\"ref\"] is in V"),
        "{errors:?}"
    );
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes[0].decided && outcomes[0].refused);
    assert!(!outcomes[1].decided && !outcomes[1].refused);
}

#[test]
fn combined_gradient_sensitivities_plan_as_on_main() {
    // Regression: arithmetic combining two gradient sensitivities (e.g.
    // summing threshold and current-factor contributions) and
    // `sum`/`greatest`/`least`/`peak_to_peak` over a gradient sensitivity plan
    // cleanly outside `derived`.
    let tests = r#"
        "slopes": test(
            measures = [cases := gradients(bench().gain)],
            expect = [
                at_most(
                    abs(threshold_sensitivity(cases.errors[0])) * process().threshold_gradient
                        + abs(current_factor_sensitivity(cases.errors[0])) * process().current_factor_gradient,
                    q("10 mV"),
                    label = "gradient_total",
                ),
                at_most(
                    sum(threshold_sensitivity(cases.errors)),
                    q("1 V/(V/m)"),
                    label = "gradient_sum",
                ),
                at_most(
                    greatest(threshold_sensitivity(cases.errors)),
                    q("1 V/(V/m)"),
                    label = "gradient_greatest",
                ),
                at_least(
                    least(threshold_sensitivity(cases.errors)),
                    q("-1 V/(V/m)"),
                    label = "gradient_least",
                ),
                at_most(
                    peak_to_peak(threshold_sensitivity(cases.errors)),
                    q("1 V/(V/m)"),
                    label = "gradient_pp",
                ),
            ],
        ),
    "#;
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found = planned(tests, &types, 1, &unsimulated).expect("combined gradients plan");
    assert_eq!(found["probe"].requests.requests.len(), 16);
}

#[test]
fn plan_handles_after_layout_subsets_pdks_and_samples() {
    use crate::plan::validate_block_pdks;
    use buffa::EnumValue;
    use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};

    let pool = pool();
    let bench = read_bench(BENCH).expect("bench");
    let types = [probe(false)];
    let msgs = messages(&pool);

    let spec_src = r#"sub = corners("ss") * temperatures(125)

spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "slewing": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [m := bench().gain],
            after_layout = after_layout(
                conditions = sub,
                pdks = ["sky130A"],
                why = "subset on sky130A",
            ),
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
        "mc": test(
            measures = [ms := monte_carlo(bench().gain, samples = 10)],
            after_layout = after_layout(samples = 4, pdks = ["sky130A"], why = "fewer MC samples"),
            expect = [at_most(3 * sigma(ms.gain), q("1 V/V"), label = "s")],
        ),
    },
)
"#;
    let parsed = read_spec(spec_src).expect("spec parses");

    // validate_block_pdks accepts matching PDK list and rejects unknown PDK name.
    assert!(validate_block_pdks(&parsed, &["gf180mcuD".into(), "sky130A".into()]).is_ok());
    let bad_pdk = validate_block_pdks(&parsed, &["gf180mcuD".into()]).expect_err("unknown PDK");
    assert!(bad_pdk[0].contains("sky130A"), "{bad_pdk:?}");

    let run_plan = |pdk_name: &str, netlist: Netlist| {
        let mut blk = block();
        blk.pdk.get_or_insert_default().name = pdk_name.to_string();
        blk.report = MessageField::some(SpecReport {
            netlist: EnumValue::from(netlist),
            ..Default::default()
        });
        plan(&Check {
            bench: &bench,
            spec: &parsed,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool.clone(),
            types: &types,
            block: &blk,
            messages: &msgs,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .expect("plans")
    };

    // 1. Schematic on sky130A: all 4 slewing conditions and all 10 mc samples.
    let sch = run_plan("sky130A", Netlist::SCHEMATIC);
    let sch_calls = &sch["probe"].compile_inputs.calls;
    let slewing_sch: Vec<_> = sch_calls
        .iter()
        .filter(|c| c.id.starts_with("slewing/"))
        .collect();
    assert_eq!(slewing_sch.len(), 4);
    let mc_sch: Vec<_> = sch_calls
        .iter()
        .filter(|c| c.id.starts_with("mc/"))
        .collect();
    assert_eq!(mc_sch.len(), 10);

    // 2. Extracted on sky130A: slewing runs only index 3 ("ss, 125"); mc runs 4 samples.
    let ext_sky = run_plan("sky130A", Netlist::EXTRACTED);
    let sky_calls = &ext_sky["probe"].compile_inputs.calls;
    let slewing_sky: Vec<_> = sky_calls
        .iter()
        .filter(|c| c.id.starts_with("slewing/"))
        .collect();
    assert_eq!(slewing_sky.len(), 1);
    assert_eq!(slewing_sky[0].id, "slewing/3/m/0");
    let mc_sky: Vec<_> = sky_calls
        .iter()
        .filter(|c| c.id.starts_with("mc/"))
        .collect();
    assert_eq!(mc_sky.len(), 4);

    // 3. Extracted on gf180mcuD: pdks=["sky130A"] doesn't match, so all 4 slewing conditions
    //    and all 10 mc samples run.
    let ext_gf = run_plan("gf180mcuD", Netlist::EXTRACTED);
    let gf_calls = &ext_gf["probe"].compile_inputs.calls;
    let slewing_gf: Vec<_> = gf_calls
        .iter()
        .filter(|c| c.id.starts_with("slewing/"))
        .collect();
    assert_eq!(slewing_gf.len(), 4);
    let mc_gf: Vec<_> = gf_calls
        .iter()
        .filter(|c| c.id.starts_with("mc/"))
        .collect();
    assert_eq!(mc_gf.len(), 10);

    // 4. Non-subset condition is refused even on SCHEMATIC.
    let bad_subset = read_spec(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "slewing": test(
            conditions = corners("tt", "ss"),
            measures = [m := bench().gain],
            after_layout = after_layout(
                conditions = corners("ff"),
                why = "bad corner",
            ),
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
    },
)
"#,
    )
    .expect("parses");
    let mut blk = block();
    blk.pdk.get_or_insert_default().name = "sky130A".to_string();
    blk.report = MessageField::some(SpecReport {
        netlist: EnumValue::from(Netlist::SCHEMATIC),
        ..Default::default()
    });
    let errs = plan(&Check {
        bench: &bench,
        spec: &bad_subset,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool: pool.clone(),
        types: &types,
        block: &blk,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
    .expect_err("non-subset refused");
    assert!(
        errs[0].contains("not in the test's pre-layout conditions"),
        "{errs:?}"
    );
}

#[test]
fn after_layout_rejects_repeated_authored_condition_at_supply_cap_but_merges_distinct_supplies() {
    use buffa::EnumValue;
    use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};

    let pool = pool();
    let bench = read_bench(BENCH).expect("bench");
    let types = [probe(false)];
    let msgs = messages(&pool);

    // `pdk()` has 1.8 V nominal and 1.95 V cap (scale 1.0833...); both 1.1 and
    // 1.2 are lowered to the cap.
    let mut blk = block();
    blk.pdk = MessageField::some(pdk());
    blk.report = MessageField::some(SpecReport {
        netlist: EnumValue::from(Netlist::EXTRACTED),
        ..Default::default()
    });

    // 1. Repeated authored condition at the supply cap (`1.1` + `1.1`) must be
    //    rejected rather than silently coalesced by the cap.
    let duplicate_at_cap = read_spec(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "slewing": test(
            conditions = corners("tt", "ss") * supplies(0.9, 1.0, 1.1),
            measures = [m := bench().gain],
            after_layout = after_layout(
                conditions = supplies(1.1) + supplies(1.1),
                why = "duplicate authored capped supply",
            ),
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
    },
)
"#,
    )
    .expect("parses");
    let errs = plan(&Check {
        bench: &bench,
        spec: &duplicate_at_cap,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool: pool.clone(),
        types: &types,
        block: &blk,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
    .expect_err("repeated authored condition at cap must be refused");
    assert!(
        errs[0].contains("duplicate condition"),
        "expected duplicate condition error, got: {errs:?}"
    );

    // 2. Distinct authored supplies that the PDK caps to one voltage (`1.1` and
    //    `1.2`) remain valid and coalesce into one planned post-layout condition.
    let distinct_capped = read_spec(
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "slewing": test(
            conditions = corners("tt", "ss") * supplies(0.9, 1.0, 1.1, 1.2),
            measures = [m := bench().gain],
            after_layout = after_layout(
                conditions = supplies(1.1) + supplies(1.2),
                why = "distinct supplies coalesced at cap",
            ),
            expect = [at_least(m.gain, q("1 V/V"), label = "g")],
        ),
    },
)
"#,
    )
    .expect("parses");
    let planned = plan(&Check {
        bench: &bench,
        spec: &distinct_capped,
        bench_file: "test.bench",
        spec_file: "test.spec",
        pool,
        types: &types,
        block: &blk,
        messages: &msgs,
        stages: 1,
        unsimulated: &[],
        defers_layout: false,
    })
    .expect("distinct capped supplies coalesce cleanly");
    let calls = &planned["probe"].compile_inputs.calls;
    assert_eq!(
        calls.len(),
        1,
        "coalesced subset runs 1 condition: {calls:?}"
    );
    // Pre-layout resolved order for `tt` is [0.9 (0), 1.0 (1), cap (2)], so the
    // single capped condition keeps full-list index 2.
    assert_eq!(calls[0].id, "slewing/2/m/0");
}

/// What planning `test`, a test's entry of the tests' spec, gives of its
/// reductions over conditions: every reason that it can't plan.
fn grouped(test: &str) -> Vec<String> {
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    planned(test, &types, 1, &unsimulated).expect_err("a reduction over conditions is held")
}

#[test]
fn a_reductions_groups_are_of_the_resolved_conditions_held_before_any_solve() {
    // Of the resolved conditions, the PDK's cap among them: 1.1 and 1.2 are
    // one supply at the cap, so each corner's group has two points.
    let capped = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            expect = [at_most(peak_to_peak(gain.gain, over = "supply", per = "corner"), q("1 V/V"), label = "spread")],
        ),
"#;
    let types = [probe(false)];
    let unsimulated: [String; 0] = [];
    let found = planned(capped, &types, 1, &unsimulated).expect("its groups hold");
    assert_eq!(found["probe"].requests.requests.len(), 4);
    // A group of one point, and groups of unlike points, are refused, of a
    // derived value's reduction as of an expectation's.
    let one = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0),
            measures = [gain := bench().gain],
            derived = [spread := peak_to_peak(gain.gain, over = "supply", per = "corner")],
            expect = [at_most(spread, q("1 V/V"), label = "spread")],
        ),
"#;
    assert_eq!(
        grouped(one),
        [
            "test.spec: test response's derived value spread: its group at corner tt has one point of supply, 1, and a reduction over conditions takes at least two",
            "test.spec: test response's derived value spread: its group at corner ss has one point of supply, 1, and a reduction over conditions takes at least two",
        ]
    );
    let unlike = r#"
        "response": test(
            conditions = corners("tt") * temperatures(-40, 27, 125) + corners("ss") * temperatures(-40, 125),
            measures = [gain := bench().gain],
            expect = [at_most(greatest(gain.gain, over = "temperature", per = "corner"), q("1 V/V"), label = "most")],
        ),
"#;
    assert_eq!(
        grouped(unlike),
        [
            "test.spec: test response's most: its groups cover unlike points of temperature, -40 degC, 27 degC and 125 degC at corner tt but -40 degC and 125 degC at corner ss, and every group covers the same points of the axes that it collapses, as one claim: a spec that reduces over unlike sets states each as a test of its own"
        ]
    );
    // The comparator's request read over the common mode within each gain
    // code: each code's inputs are other inputs, so its groups are unlike.
    let within = r#"
        "kickback": test(
            conditions = sweep("g2", q("0 1")) * sweep("common_mode", q("0 1"), q("0.5 1"))
            + sweep("g2", q("1 1")) * sweep("common_mode", q("0.25 1"), q("0.75 1")),
            measures = [gain := bench().gain],
            expect = [at_most(peak_to_peak(gain.gain, over = "common_mode", per = "g2"), q("1 V/V"), label = "variation")],
        ),
"#;
    assert_eq!(
        grouped(within),
        [
            "test.spec: test kickback's variation: its groups cover unlike points of common_mode, 0 1 and 0.5 1 at g2 0 1 but 0.25 1 and 0.75 1 at g2 1 1, and every group covers the same points of the axes that it collapses, as one claim: a spec that reduces over unlike sets states each as a test of its own"
        ]
    );
    // Two values equal in one unit are one point, and a test whose resolved
    // conditions hold one twice holds no reduction over conditions.
    let twice = r#"
        "response": test(
            conditions = corners("tt", "ss") * sweep("iin", q("20 uA"), q("2e-05 A")),
            measures = [gain := bench().gain],
            expect = [at_most(peak_to_peak(gain.gain, over = "corner", per = "iin"), q("1 V/V"), label = "spread")],
        ),
"#;
    assert_eq!(
        grouped(twice),
        [
            "test.spec: test response's conditions 0 and 1 are one point, corner tt, iin 20 uA, and a test that reduces over its conditions holds each once, as a group has one member a point: state it once"
        ]
    );
}

#[test]
fn after_layout_runs_a_reductions_groups_whole_or_not_at_all() {
    use buffa::EnumValue;
    use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};
    let pool = pool();
    let bench = read_bench(BENCH).expect("bench");
    let types = [probe(false)];
    let msgs = messages(&pool);
    let spec_of = |subset: &str| {
        read_spec(&spec_text(&format!(
            r#"
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [gain := bench().gain],
            after_layout = after_layout(conditions = {subset}, why = "fewer after layout"),
            expect = [at_most(peak_to_peak(gain.gain, over = "temperature", per = "corner"), q("1 V/V"), label = "spread")],
        ),
"#
        )))
        .expect("the spec reads")
    };
    let planned = |spec: &spec_format::model::Spec, netlist: Netlist| {
        let mut blk = block();
        blk.report = MessageField::some(SpecReport {
            netlist: EnumValue::from(netlist),
            ..Default::default()
        });
        plan(&Check {
            bench: &bench,
            spec,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool.clone(),
            types: &types,
            block: &blk,
            messages: &msgs,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
    };
    // ss's whole group after layout: both checks plan.
    let whole = spec_of(r#"corners("ss") * temperatures(-40, 125)"#);
    for netlist in [Netlist::SCHEMATIC, Netlist::EXTRACTED] {
        assert!(planned(&whole, netlist).is_ok(), "{netlist:?}");
    }
    // One of ss's two points: refused on both checks, before any solve.
    let partial = spec_of(r#"corners("ss") * temperatures(125)"#);
    for netlist in [Netlist::SCHEMATIC, Netlist::EXTRACTED] {
        assert_eq!(
            planned(&partial, netlist).expect_err("a partial group"),
            [
                "test.spec: test response's spread: after_layout runs 1 of the 2 conditions of its group at corner ss and not the rest, and a reduction over conditions after layout covers the points that it covers before layout: narrow after layout by whole groups, the axes that it keeps, or give the reduction a test of its own"
            ],
            "{netlist:?}"
        );
    }
}

#[test]
fn run_only_conditions_keep_what_they_choose_by_the_axes_that_they_name() {
    use buffa::EnumValue;
    use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};
    let pool = pool();
    let bench = read_bench(BENCH).expect("bench");
    let types = [probe(false)];
    let msgs = messages(&pool);
    let spec_of = |marked: &str, after: &str, expect: &str| {
        read_spec(&spec_text(&format!(
            r#"
        "response": test(
            run_only = {marked},
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [gain := bench().gain],
            {after}
            expect = [{expect}],
        ),
        "open": test(
            measures = [open := bench().open_gain],
            expect = [at_least(open.gain, q("1 V/V"), label = "gain")],
        ),
"#
        )))
        .expect("the spec reads")
    };
    let at_least = r#"at_least(gain.gain, q("1 V/V"), label = "gain")"#;
    let planned = |spec: &spec_format::model::Spec, netlist: Netlist| {
        let mut blk = block();
        blk.report = MessageField::some(SpecReport {
            netlist: EnumValue::from(netlist),
            ..Default::default()
        });
        plan(&Check {
            bench: &bench,
            spec,
            bench_file: "test.bench",
            spec_file: "test.spec",
            pool: pool.clone(),
            types: &types,
            block: &blk,
            messages: &msgs,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .map(|found| {
            found["probe"]
                .requests
                .requests
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>()
        })
    };
    // ss at both temperatures, as `corners("ss")` names the corner alone,
    // each call by its condition's index in the test's whole list (tt -40,
    // tt 125, ss -40, ss 125), so that its sessions are the whole check's;
    // the unmarked test none.
    let spec = spec_of(r#"corners("ss")"#, "", at_least);
    assert_eq!(
        planned(&spec, Netlist::SCHEMATIC),
        Ok(vec![
            "response/2/gain/0".to_string(),
            "response/3/gain/0".to_string()
        ])
    );
    // A sum chooses what each of its branches does, by the axes of each.
    let spec = spec_of(
        r#"corners("tt") * temperatures(125) + corners("ss") * temperatures(-40)"#,
        "",
        at_least,
    );
    assert_eq!(
        planned(&spec, Netlist::SCHEMATIC),
        Ok(vec![
            "response/1/gain/0".to_string(),
            "response/2/gain/0".to_string()
        ])
    );
    // A condition that the test doesn't have keeps none of it, but another
    // branch keeps what it chooses.
    let spec = spec_of(
        r#"corners("ff") + corners("tt") * temperatures(-40)"#,
        "",
        at_least,
    );
    assert_eq!(
        planned(&spec, Netlist::SCHEMATIC),
        Ok(vec!["response/0/gain/0".to_string()])
    );
    // Marks that keep none of the test's conditions are refused.
    let spec = spec_of(r#"corners("ff")"#, "", at_least);
    assert_eq!(
        planned(&spec, Netlist::SCHEMATIC),
        Err(vec![
            "test response: run_only's conditions keep none of the 4 conditions that the check \
             runs it at on test"
                .to_string()
        ])
    );
    // After layout, of after_layout's subset, what the marks choose; none
    // kept of it is refused there alone.
    let after = r#"after_layout = after_layout(conditions = corners("tt") * temperatures(-40, 125), why = "fewer"),"#;
    let spec = spec_of(r#"temperatures(125)"#, after, at_least);
    assert_eq!(
        planned(&spec, Netlist::EXTRACTED),
        Ok(vec!["response/1/gain/0".to_string()])
    );
    let spec = spec_of(r#"corners("ss")"#, after, at_least);
    assert!(planned(&spec, Netlist::SCHEMATIC).is_ok());
    assert_eq!(
        planned(&spec, Netlist::EXTRACTED),
        Err(vec![
            "test response: run_only's conditions keep none of the 2 conditions that the check \
             runs it at on test"
                .to_string()
        ])
    );
    // A reduction over conditions runs each of its groups whole or not at
    // all.
    let spread = r#"at_most(peak_to_peak(gain.gain, over = "temperature", per = "corner"), q("1 V/V"), label = "spread")"#;
    let spec = spec_of(r#"corners("ss")"#, "", spread);
    assert!(planned(&spec, Netlist::SCHEMATIC).is_ok());
    let spec = spec_of(r#"corners("ss") * temperatures(125)"#, "", spread);
    assert_eq!(
        planned(&spec, Netlist::SCHEMATIC),
        Err(vec![
            "test.spec: test response's spread: run_only runs 1 of the 2 conditions of its group \
             at corner ss and not the rest, and a reduction over conditions reduces each group \
             whole: mark it by whole groups, the axes that it keeps"
                .to_string()
        ])
    );
}

#[test]
fn load_supplies_port_groups_and_plan_lowers_sources_for_identically() {
    // Mark `vdd` and `inp` as a contiguous port group on the test DUT.
    let pool = pool();
    let mut blk = block();
    blk.parameters = message(
        &pool,
        PARAMETERS,
        vec![
            ("bias_current", quantity(&pool, 20.0, "uA")),
            ("fraction", Field::F64(0.25)),
        ],
    )
    .encode_to_vec();
    blk.requirements = message(
        &pool,
        REQUIREMENTS,
        vec![("load", quantity(&pool, 1e-12, "F"))],
    )
    .encode_to_vec();
    let pkg = blk
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap();
    let top = pkg
        .modules
        .iter_mut()
        .find(|m| m.name == pkg.top)
        .expect("top module");
    // Ensure `vdd`, `inp` are contiguous in `top.ports` for group `"driven"`.
    top.ports = vec![
        Port {
            name: "vdd".to_string(),
            group: "driven".to_string(),
            ..Default::default()
        },
        Port {
            name: "inp".to_string(),
            group: "driven".to_string(),
            ..Default::default()
        },
        Port {
            name: "out".to_string(),
            ..Default::default()
        },
        Port {
            name: "vss".to_string(),
            ..Default::default()
        },
    ];
    let spec_src = spec_text(
        r#"
        "response": test(
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("1 V/V"), label = "gain")],
        ),
"#,
    );
    let grouped_bench = BENCH.replace(
        r#"sources = [source("VDD"), source("VIN")],"#,
        r#"sources = sources_for(dut_port_group("driven"), [source("VDD"), source("VIN")], terminal = "p"),"#,
    );
    let swapped_bench = BENCH.replace(
        r#"sources = [source("VDD"), source("VIN")],"#,
        r#"sources = sources_for(dut_port_group("driven"), [source("VIN"), source("VDD")], terminal = "p"),"#,
    );

    let load_with = |bench_src: &str| {
        crate::load::loaded(
            crate::load::Text {
                path: "test.bench",
                text: bench_src,
            },
            crate::load::Text {
                path: "test.spec",
                text: &spec_src,
            },
            crate::load::Block {
                block: blk.clone(),
                descriptors: descriptors(),
                parameters_type: PARAMETERS.to_string(),
                requirements_type: REQUIREMENTS.to_string(),
                types: vec![probe(false)],
            },
        )
    };

    let explicit_loaded = load_with(BENCH).expect("explicit list loads");
    let grouped_loaded = load_with(&grouped_bench).expect("sources_for loads");
    assert_eq!(
        grouped_loaded.schema.port_group("driven"),
        Some(["vdd".to_string(), "inp".to_string()].as_slice())
    );

    let swapped_err = load_with(&swapped_bench)
        .err()
        .expect("swapped sources refused");
    assert!(
        swapped_err
            .iter()
            .any(|msg| msg.contains("port group \"driven\" member vdd expects a source on DUT.vdd")),
        "{swapped_err:#?}"
    );

    // Planning produces byte-identical packed measurement parameters.
    let plan_loaded = |loaded: &crate::load::Loaded| {
        plan(&Check {
            bench: &loaded.bench,
            spec: &loaded.spec,
            bench_file: &loaded.bench_file,
            spec_file: &loaded.spec_file,
            pool: loaded.pool.clone(),
            types: &loaded.types,
            block: &loaded.block,
            messages: &loaded.messages,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .expect("plans")
    };
    let explicit_plan = plan_loaded(&explicit_loaded);
    let grouped_plan = plan_loaded(&grouped_loaded);
    assert_eq!(
        explicit_plan["probe"].requests,
        grouped_plan["probe"].requests
    );
    assert_eq!(
        explicit_plan["probe"].compile_inputs,
        grouped_plan["probe"].compile_inputs
    );

    // Extracted (post-layout) Cards module carrying Port.group loads and plans
    // identically too.
    use buffa::EnumValue;
    use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist as ReportNetlist};
    let mut extracted_blk = blk.clone();
    extracted_blk.report = MessageField::some(SpecReport {
        netlist: EnumValue::from(ReportNetlist::EXTRACTED),
        ..Default::default()
    });
    let extracted_pkg = extracted_blk
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap();
    let extracted_top = extracted_pkg
        .modules
        .iter_mut()
        .find(|m| m.name == extracted_pkg.top)
        .expect("top module");
    extracted_top.body = Some(module::Body::Cards(Box::new(Cards {
        cards: vec![extracted_card("R1", &["inp", "out"])],
        ..Default::default()
    })));
    let load_extracted = |bench_src: &str| {
        crate::load::loaded(
            crate::load::Text {
                path: "test.bench",
                text: bench_src,
            },
            crate::load::Text {
                path: "test.spec",
                text: &spec_src,
            },
            crate::load::Block {
                block: extracted_blk.clone(),
                descriptors: descriptors(),
                parameters_type: PARAMETERS.to_string(),
                requirements_type: REQUIREMENTS.to_string(),
                types: vec![probe(false)],
            },
        )
        .expect("extracted loads")
    };
    let explicit_ext = plan_loaded(&load_extracted(BENCH));
    let grouped_ext = plan_loaded(&load_extracted(&grouped_bench));
    assert_eq!(
        explicit_ext["probe"].requests,
        grouped_ext["probe"].requests
    );
    assert_eq!(
        explicit_ext["probe"].compile_inputs,
        grouped_ext["probe"].compile_inputs
    );
}
