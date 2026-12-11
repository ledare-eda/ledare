// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use circuit_rust_proto::ledare::{
    Connection, Device, IdealResistor, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor,
    PdkResistor, Port, device, module,
};

use super::{
    Extracted, GATE, Metered, MeteredKind, Pin, Terminal, metered, metered_terminals, set_terminal,
    terminal,
};

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
            a: a.to_string(),
            b: b.to_string(),
            ohms: 1e3,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn instance(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: (*port).to_string(),
                net: (*net).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn netlist_module(
    name: &str,
    ports: &[&str],
    nets: &[&str],
    instances: Vec<Instance>,
    devices: Vec<Device>,
) -> Module {
    Module {
        name: name.to_string(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: (*port).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|net| (*net).to_string()).collect(),
            instances,
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A testbench whose block under test, `DUT`, holds M1 with its drain on
/// `x` beside a net named `M1.d`, as the drawing parser names an unlabelled
/// net after a terminal, which a probe names as `DUT/M1.d`, and a child
/// `X1`, whose M3's gate is on `in`.
fn testbench() -> Package {
    let child = netlist_module(
        "child",
        &["in", "vss"],
        &["in", "out", "vss"],
        Vec::new(),
        vec![
            mosfet("M3", "out", "in", "vss"),
            resistor("R1", "out", "vss"),
        ],
    );
    let block = netlist_module(
        "block",
        &["a", "vss"],
        &["M1.d", "a", "vss", "x"],
        vec![instance("X1", "child", &[("in", "a"), ("vss", "vss")])],
        vec![mosfet("M1", "x", "a", "vss"), resistor("R2", "M1.d", "x")],
    );
    let top = netlist_module(
        "bench",
        &["vss"],
        &["a", "vss"],
        vec![instance("DUT", "block", &[("a", "a"), ("vss", "vss")])],
        vec![resistor("RT", "a", "vss")],
    );
    Package {
        modules: vec![block, child, top],
        top: "bench".to_string(),
        ..Default::default()
    }
}

fn walked(package: &Package, path: &str) -> Result<Terminal, String> {
    terminal(package, path, &HashMap::new())
}

/// What a refusal says a terminal's path is.
const FORM: &str = "a terminal's path is the instances that hold its device, joined by a slash, and the device's name and the terminal's, joined by a dot, as DUT/M1.g or DUT/X1/M3.g";

#[test]
fn a_dotted_net_spelled_as_a_path_is_never_read_as_one() {
    // DUT has a net `M1.d`, which a probe names as `DUT/M1.d`; a terminal's
    // walk reads M1's drain, on `x`.
    assert_eq!(
        walked(&testbench(), "DUT/M1.d"),
        Ok(Terminal {
            inside: vec!["DUT".to_string()],
            device: "M1".to_string(),
            pin: Pin::Drain,
            net: "x".to_string(),
            extracted: None,
        })
    );
}

#[test]
fn a_device_of_a_nested_instance() {
    assert_eq!(
        walked(&testbench(), "DUT/X1/M3.g"),
        Ok(Terminal {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            device: "M3".to_string(),
            pin: Pin::Gate,
            net: "in".to_string(),
            extracted: None,
        })
    );
    assert_eq!(walked(&testbench(), "DUT/X1/M3.s").unwrap().net, "vss");
}

#[test]
fn refuses_a_device_that_the_block_lacks() {
    for (path, is) in [
        ("DUT/M9.g", "block has no device 'M9'"),
        ("DUT/X1.g", "'X1' is an instance of block, not a device"),
        ("DUT/X2/M3.g", "block has no instance 'X2'"),
        ("DUT/M1/M3.g", "'M1' is a device of block"),
        ("DUT/M1", "'M1' names no device's terminal"),
        ("DUT/X1/", "'' names no device's terminal"),
    ] {
        assert_eq!(
            walked(&testbench(), path),
            Err(format!(
                "terminal {}: {is}; {FORM}",
                ledare_literals::quoted(path)
            )),
        );
    }
}

/// What the refusal of a passive's terminal says, of the path `path`, its
/// device's name `device` and its module `module`.
fn not_a_mosfet(path: &str, device: &str, module: &str) -> String {
    format!(
        "terminal '{path}': '{device}' of {module}, of kind ideal_resistor, isn't a MOSFET: a \
         loop breaks at a MOSFET's drain, gate or source, before layout and after it, where a \
         passive's extracted card has no place that names it; {GATE}"
    )
}

/// What the refusal of a body says, of the path `path`.
fn a_body(path: &str) -> String {
    format!(
        "terminal '{path}': 'b', a body, isn't a terminal at which a loop breaks: after layout a \
         body is a well that many devices share, which no one node or wire of its net separates \
         from theirs; {GATE}"
    )
}

#[test]
fn refuses_a_device_that_isnt_a_mosfet() {
    assert_eq!(
        walked(&testbench(), "DUT/R2.a"),
        Err(not_a_mosfet("DUT/R2.a", "R2", "block"))
    );
}

#[test]
fn refuses_a_body_suggesting_a_gate() {
    assert_eq!(walked(&testbench(), "DUT/M1.b"), Err(a_body("DUT/M1.b")));
    assert!(GATE.starts_with("break at a MOSFET's gate instead"));
}

#[test]
fn refuses_a_terminal_other_than_a_drain_a_gate_or_a_source() {
    for pin in ["x", "D", "", "d.x"] {
        let path = format!("DUT/M1.{pin}");
        assert_eq!(
            walked(&testbench(), &path),
            Err(format!(
                "terminal {}: {} isn't a terminal at which a loop breaks: a MOSFET's drain, \
                 gate or source, d, g or s",
                ledare_literals::quoted(&path),
                ledare_literals::quoted(pin)
            )),
        );
    }
}

#[test]
fn refuses_a_path_outside_an_instance() {
    // The dotted form among them, which holds no slash.
    for path in ["RT.a", "M1", "", "DUT.M1.g"] {
        assert_eq!(
            walked(&testbench(), path),
            Err(format!(
                "terminal {} isn't inside an instance of the testbench: {FORM}",
                ledare_literals::quoted(path)
            )),
        );
    }
}

/// The testbench with its block extracted: a module of cards, whose
/// schematic is the block's.
fn extracted() -> (Package, HashMap<String, Package>) {
    let mut package = testbench();
    let schematic = Package {
        modules: package
            .modules
            .iter()
            .filter(|module| module.name != "bench")
            .cloned()
            .collect(),
        top: "block".to_string(),
        ..Default::default()
    };
    let block = package
        .modules
        .iter_mut()
        .find(|module| module.name == "block")
        .unwrap();
    block.body = Some(module::Body::Cards(Box::default()));
    (package, HashMap::from([("block".to_string(), schematic)]))
}

#[test]
fn walks_an_extracted_block_by_its_schematic() {
    let (package, schematics) = extracted();
    assert_eq!(
        terminal(&package, "DUT/X1/M3.g", &schematics),
        Ok(Terminal {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            device: "M3".to_string(),
            pin: Pin::Gate,
            net: "in".to_string(),
            extracted: Some(Extracted {
                module: "block".to_string(),
                reached: 1,
                device: "X1/M3".to_string(),
            }),
        })
    );
    assert_eq!(
        terminal(&package, "DUT/M1.d", &schematics)
            .unwrap()
            .extracted,
        Some(Extracted {
            module: "block".to_string(),
            reached: 1,
            device: "M1".to_string(),
        })
    );
    // A passive's terminal and a body are refused after layout as before
    // it, by the schematic's device.
    assert_eq!(
        terminal(&package, "DUT/R2.a", &schematics),
        Err(not_a_mosfet("DUT/R2.a", "R2", "block"))
    );
    assert_eq!(
        terminal(&package, "DUT/X1/R1.a", &schematics),
        Err(not_a_mosfet("DUT/X1/R1.a", "R1", "child"))
    );
    assert_eq!(
        terminal(&package, "DUT/X1/M3.b", &schematics),
        Err(a_body("DUT/X1/M3.b"))
    );
    assert_eq!(
        terminal(&package, "DUT/M1.g", &HashMap::new()),
        Err(
            "terminal 'DUT/M1.g': DUT is a module of cards without its schematic, whose devices \
             no path names"
                .to_string()
        )
    );
}

// ---------------------------------------------------------------------------
// A look's meter of a device's terminal (`metered`), by the walk that a
// break's shares.
// ---------------------------------------------------------------------------

fn pdk_resistor(name: &str, a: &str, b: &str, body: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pdk_capacitor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The testbench with a PDK resistor and a PDK capacitor in its block.
fn passives() -> Package {
    let mut package = testbench();
    let block = package
        .modules
        .iter_mut()
        .find(|module| module.name == "block")
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut block.body else {
        unreachable!("a netlist");
    };
    netlist.devices.push(pdk_resistor("R5", "x", "a", "vss"));
    netlist.devices.push(pdk_capacitor("C1", "x", "vss"));
    package
}

fn meter(package: &Package, path: &str) -> Result<Metered, String> {
    metered(package, path, &HashMap::new())
}

#[test]
fn a_meter_names_each_terminal_of_a_mosfet_and_of_a_pdk_passive() {
    let package = passives();
    for (path, kind, terminal, position, net) in [
        ("DUT/M1.d", MeteredKind::Mosfet, "d", 0, "x"),
        ("DUT/M1.g", MeteredKind::Mosfet, "g", 1, "a"),
        ("DUT/M1.s", MeteredKind::Mosfet, "s", 2, "vss"),
        ("DUT/M1.b", MeteredKind::Mosfet, "b", 3, "vss"),
        ("DUT/R5.a", MeteredKind::PdkResistor, "a", 0, "x"),
        ("DUT/R5.b", MeteredKind::PdkResistor, "b", 1, "a"),
        ("DUT/R5.body", MeteredKind::PdkResistor, "body", 2, "vss"),
        ("DUT/C1.a", MeteredKind::PdkCapacitor, "a", 0, "x"),
        ("DUT/C1.b", MeteredKind::PdkCapacitor, "b", 1, "vss"),
    ] {
        let found = meter(&package, path).expect(path);
        assert_eq!(
            (
                found.kind,
                found.terminal,
                found.position,
                found.net.as_str()
            ),
            (kind, terminal, position, net),
            "{path}"
        );
        assert_eq!(found.inside, ["DUT"]);
        assert_eq!(found.extracted, None);
    }
    // A device of a nested instance, as a break's walk finds it.
    let found = meter(&package, "DUT/X1/M3.b").expect("M3's body");
    assert_eq!(
        (found.inside.as_slice(), found.device.as_str()),
        (["DUT".to_string(), "X1".to_string()].as_slice(), "M3")
    );
}

#[test]
fn a_meter_refuses_another_kind_and_another_terminal() {
    let package = passives();
    assert_eq!(
        meter(&package, "DUT/R2.a"),
        Err(
            "terminal 'DUT/R2.a': 'R2' of block, of kind ideal_resistor, isn't a device whose \
             terminal a look meters: a look meters a MOSFET's d, g, s or b, a PDK resistor's a, b \
             or body, and a PDK capacitor's a or b"
                .to_string()
        )
    );
    for (path, word, terminals) in [
        ("DUT/M1.q", "'M1', a MOSFET", "d, g, s, b"),
        ("DUT/R5.body.x", "'R5', a PDK resistor", "a, b, body"),
        ("DUT/C1.body", "'C1', a PDK capacitor", "a, b"),
    ] {
        let found = meter(&package, path).expect_err(path);
        assert!(
            found.contains(&format!("isn't a terminal of {word}, that a look meters"))
                && found.ends_with(&format!("its terminals are {terminals}")),
            "{path}: {found}"
        );
    }
    // What the walk refuses, it refuses of a meter alike.
    assert_eq!(
        meter(&package, "DUT/M9.g"),
        Err(format!(
            "terminal 'DUT/M9.g': block has no device 'M9'; {FORM}"
        ))
    );
}

#[test]
fn a_meter_walks_an_extracted_block_by_its_schematic() {
    let (package, schematics) = extracted();
    let found = metered(&package, "DUT/M1.b", &schematics).expect("M1's body");
    assert_eq!(found.position, 3);
    assert_eq!(
        found.extracted,
        Some(Extracted {
            module: "block".to_string(),
            reached: 1,
            device: "M1".to_string(),
        })
    );
}

#[test]
fn a_terminal_is_set_by_its_name() {
    let mut found = pdk_resistor("R5", "x", "a", "vss");
    assert!(set_terminal(&mut found, "body", "R5_body"));
    assert!(!set_terminal(&mut found, "g", "R5_g"));
    let (_, terminals) = metered_terminals(&found).expect("a PDK resistor");
    assert_eq!(terminals, [("a", "x"), ("b", "a"), ("body", "R5_body")]);
    assert_eq!(metered_terminals(&resistor("R2", "a", "b")), None);
}
