//! The cards, the names and the capacitances held to what external_spice.py,
//! names.py and parasitics.py give of the same inputs.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist as Circuit, Package, PdkResistor, Port,
    device::Kind, module::Body,
};
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use crate::Raised;
use crate::cards::{cards, number};
use crate::names::{self, Key, net};
use crate::parasitics::capacitances;

fn netlist(lines: &[&str]) -> Netlist {
    Netlist {
        body: lines
            .iter()
            .map(|line| Item {
                item: Some(item::Item::Card(Box::new(Message {
                    words: line.split(' ').map(String::from).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn set(nets: &[&str]) -> HashSet<String> {
    nets.iter().map(|n| n.to_string()).collect()
}

#[test]
fn a_number_is_external_spice_s() {
    assert_eq!(number("1", 0), Ok(1.0));
    assert_eq!(number("2.5f", -15), Ok(2.5));
    assert_eq!(number("12e-3", 0), Ok(0.012));
    assert_eq!(number("3p", -15), Ok(3.0 * 1e3));
    assert_eq!(number("1e+2u", 0), Ok(100.0 * 1e-6));
    // Any decimal digit, as Python's `\d` and `float` read it.
    assert_eq!(number("\u{663}", 0), Ok(3.0));
    assert_eq!(number(&"1".repeat(21), 0), Ok(111111111111111111111.0));
    for refused in [
        "", "1.", ".5", "1e5", "1e+123", "x", "1E+5", "1k", "-1", "1 ",
    ] {
        assert_eq!(
            number(refused, 0),
            Err(Raised::new(
                "ledare.circuit.external_spice.SpiceError",
                format!("{} isn't a number", python_format::repr(refused))
            )),
            "{refused:?}"
        );
    }
    assert!(number(&"1".repeat(22), 0).is_err());
    // A power at either end of its range, as Python's integers hold the
    // exponent that it leaves: past a double's either way.
    assert_eq!(number("1", i32::MIN), Ok(f64::INFINITY));
    assert_eq!(number("1f", i32::MAX), Ok(0.0));
    assert!(number("0", i32::MIN).unwrap().is_nan());
}

#[test]
fn a_node_s_net_is_names_py_s() {
    let nets = set(&["XX1.n2"]);
    for (node, expected) in [
        ("M1.d.t2", "M1.d"),
        ("XX1.n2", "XX1.n2"),
        ("a.B2", "a.B2"),
        ("a.b", "a.b"),
        ("a.b2\n", "a"),
        ("a\nb.c2", "a\nb.c2"),
        ("a.b\u{663}", "a"),
        ("a.b2.c3", "a.b2"),
        ("y", "y"),
    ] {
        assert_eq!(net(node, &nets), expected, "{node:?}");
    }
}

fn mosfet(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: "nfet".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: "vss".into(),
            cell: "res".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn module(name: &str, ports: &[&str], devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_string(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: p.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(Body::Netlist(Box::new(Circuit {
            devices,
            instances,
            nets: vec!["inner".into()],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn instance(name: &str, of: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: of.to_string(),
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

fn package() -> Package {
    Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &["a", "b"],
                vec![mosfet("M1", "a", "g", "b", "vss")],
                vec![instance("X1", "leaf", &[("p", "a")])],
            ),
            module("leaf", &["p"], vec![resistor("R1", "p", "q")], Vec::new()),
        ],
        ..Default::default()
    }
}

#[test]
fn the_schematic_s_devices_are_flat_as_names_py_flattens_them() {
    let found = names::schematic_devices(&package()).unwrap();
    let named: Vec<(&str, &str, Vec<&str>)> = found
        .iter()
        .map(|d| {
            (
                d.name.as_str(),
                d.cell.as_str(),
                d.nets.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        named,
        vec![
            ("M1", "nfet", vec!["a", "g", "b", "vss"]),
            ("XX1.R1", "res", vec!["a", "XX1.q", "XX1.vss"]),
        ]
    );
    let nets = names::flat_nets(&package()).unwrap();
    let mut sorted: Vec<&String> = nets.iter().collect();
    sorted.sort();
    assert_eq!(sorted, ["XX1.q", "XX1.vss", "a", "b", "g", "inner", "vss"]);
}

#[test]
fn a_port_bound_to_a_parent_s_own_net_is_named_at_every_level() {
    // A's p on the top's own n, B's on A's own n, a sibling C after them on
    // the top's n again: each binding the net of its own module's prefix,
    // the path walked back past A before C.
    let package = Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &[],
                Vec::new(),
                vec![
                    instance("A", "mid", &[("p", "n")]),
                    instance("C", "leaf", &[("p", "n")]),
                ],
            ),
            module(
                "mid",
                &["p"],
                vec![resistor("R0", "p", "n")],
                vec![instance("B", "leaf", &[("p", "n")])],
            ),
            module("leaf", &["p"], vec![resistor("R1", "p", "q")], Vec::new()),
        ],
        ..Default::default()
    };
    let found = names::schematic_devices(&package).unwrap();
    let named: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|d| (d.name.as_str(), d.nets.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        named,
        vec![
            ("XA.R0", vec!["n", "XA.n", "XA.vss"]),
            ("XA.XB.R1", vec!["XA.n", "XA.XB.q", "XA.XB.vss"]),
            ("XC.R1", vec!["n", "XC.q", "XC.vss"]),
        ]
    );
}

#[test]
fn a_port_forwarded_through_a_module_keeps_its_ancestor_s_net() {
    // 中's p bound to é's own 線, a prefix past the top's, then forwarded on
    // by fwd's port to L: L's p names é's 線, not 中's (!1320's review). A
    // sibling D walked after them binds its own 線 the same way, the path
    // walked back past é first.
    let package = Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &[],
                Vec::new(),
                vec![
                    instance("é", "mid", &[("p", "n")]),
                    instance("D", "mid", &[("p", "m")]),
                ],
            ),
            module(
                "mid",
                &["p"],
                vec![resistor("R0", "p", "線")],
                vec![instance("中", "fwd", &[("p", "線")])],
            ),
            module(
                "fwd",
                &["p"],
                Vec::new(),
                vec![instance("L", "leaf", &[("p", "p")])],
            ),
            module("leaf", &["p"], vec![resistor("R1", "p", "q")], Vec::new()),
        ],
        ..Default::default()
    };
    let found = names::schematic_devices(&package).unwrap();
    let named: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|d| (d.name.as_str(), d.nets.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        named,
        vec![
            ("Xé.R0", vec!["n", "Xé.線", "Xé.vss"]),
            (
                "Xé.X中.XL.R1",
                vec!["Xé.線", "Xé.X中.XL.q", "Xé.X中.XL.vss"]
            ),
            ("XD.R0", vec!["m", "XD.線", "XD.vss"]),
            (
                "XD.X中.XL.R1",
                vec!["XD.線", "XD.X中.XL.q", "XD.X中.XL.vss"]
            ),
        ]
    );
}

#[test]
fn a_schematic_that_names_py_refuses_is_refused_alike() {
    let mut cyclic = package();
    if let Some(Body::Netlist(netlist)) = &mut cyclic.modules[1].body {
        netlist.instances.push(instance("X2", "leaf", &[]));
    }
    assert_eq!(
        names::schematic_devices(&cyclic).unwrap_err().class,
        "RecursionError"
    );
    let mut missing = package();
    missing.modules.pop();
    assert_eq!(
        names::schematic_devices(&missing).unwrap_err(),
        Raised::new("KeyError", "'leaf'")
    );
    let mut bodiless = package();
    bodiless.modules[1].body = None;
    assert_eq!(
        names::schematic_devices(&bodiless).unwrap_err(),
        Raised::new("ledare.layout.names.NamesError", "leaf has no netlist")
    );
    let mut topless = package();
    topless.top = "other".into();
    assert_eq!(
        names::flat_nets(&topless).unwrap_err(),
        Raised::new("StopIteration", "")
    );
    // An ideal element, whose message has no cell.
    let mut ideal = package();
    if let Some(Body::Netlist(netlist)) = &mut ideal.modules[1].body {
        netlist.devices[0].kind = Some(Kind::IdealResistor(Box::default()));
    }
    assert_eq!(
        names::schematic_devices(&ideal).unwrap_err(),
        Raised::new("AttributeError", "cell")
    );
}

/// A chain of `levels` modules, `m0` the top, each instantiating the next
/// `copies` times, the last holding a resistor if `leaf`; and `extra`
/// modules after them.
fn chain(levels: usize, copies: usize, leaf: bool, extra: Vec<Module>) -> Package {
    let mut modules: Vec<Module> = (0..levels)
        .map(|k| {
            let instances = if k + 1 < levels {
                (0..copies)
                    .map(|c| instance(&format!("{c}"), &format!("m{}", k + 1), &[("p", "p")]))
                    .collect()
            } else {
                Vec::new()
            };
            let devices = if leaf && k + 1 == levels {
                vec![resistor("R", "p", "q")]
            } else {
                Vec::new()
            };
            module(&format!("m{k}"), &["p"], devices, instances)
        })
        .collect();
    modules.extend(extra);
    Package {
        top: "m0".into(),
        modules,
        ..Default::default()
    }
}

#[test]
fn a_hierarchy_levels_deep_is_refused_as_python_s_recursion_was() {
    // `LEVELS` levels walked, the leaf's names flat through every one.
    let found = names::schematic_devices(&chain(names::LEVELS, 1, true, Vec::new())).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].name,
        format!("{}R", "X0.".repeat(names::LEVELS - 1))
    );
    assert_eq!(found[0].nets[0], "p");
    // One more, refused, as Python's recursion refused a few hundred more.
    assert_eq!(
        names::schematic_devices(&chain(names::LEVELS + 1, 1, true, Vec::new())).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
}

#[test]
fn a_module_that_gave_no_devices_is_walked_once() {
    // Forty levels, each instantiating the next twice: 2^40 walks of the
    // leaf, where one of each module tells that none holds a device.
    let found = names::schematic_devices(&chain(40, 2, false, Vec::new())).unwrap();
    assert!(found.is_empty());
    // An empty module walked again where its levels below no longer fit:
    // the top walks `e0`, five levels of none, then `LEVELS - 4` levels
    // whose last instantiates `e0` again, which ends at `LEVELS`, refused.
    let mut deep = chain(names::LEVELS - 4, 1, false, Vec::new());
    let empty = chain(5, 1, false, Vec::new());
    for mut module in empty.modules {
        module.name = module.name.replacen('m', "e", 1);
        if let Some(Body::Netlist(netlist)) = &mut module.body {
            for instance in &mut netlist.instances {
                instance.module = instance.module.replacen('m', "e", 1);
            }
        }
        deep.modules.push(module);
    }
    let instantiate = |deep: &mut Package, at: usize| {
        if let Some(Body::Netlist(netlist)) = &mut deep.modules[at].body {
            netlist.instances.insert(0, instance("E", "e0", &[]));
        }
    };
    instantiate(&mut deep, 0);
    let last = names::LEVELS - 5;
    instantiate(&mut deep, last);
    assert_eq!(
        names::schematic_devices(&deep).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
    // One level shallower, it fits, and is walked once.
    if let Some(Body::Netlist(netlist)) = &mut deep.modules[last].body {
        netlist.instances.clear();
    }
    instantiate(&mut deep, last - 1);
    assert!(names::schematic_devices(&deep).unwrap().is_empty());
}

#[test]
fn an_extracted_device_is_matched_by_its_key() {
    let read = netlist(&[
        "XM1 b.t1 g a vss nfet w=1",
        "M2 a g b vss nfet",
        "XR1 a XX1.q.n4 XX1.vss resx",
        "XR2 a b vss resx",
        "C1 a b 1f",
        "R1 a a.n1 5",
    ]);
    let cards = cards(&read);
    let cells: HashMap<String, String> = [("resx".to_string(), "res".to_string())].into();
    let found = names::matched(&cards, &package(), &cells).unwrap();
    let named: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|(e, s)| (e.name.as_str(), s.iter().map(|d| d.name.as_str()).collect()))
        .collect();
    // XM1's source and drain the other way round; M2, an M card, as Magic
    // may write a MOSFET; XR1 on the leaf's nets; XR2 on nets of no
    // schematic device.
    assert_eq!(
        named,
        vec![
            ("XM1", vec!["M1"]),
            ("M2", vec!["M1"]),
            ("XR1", vec!["XX1.R1"])
        ]
    );
    // One group, shared by the devices of its key.
    assert!(std::rc::Rc::ptr_eq(&found[0].1, &found[1].1));
    assert_eq!(found[2].0.nodes, ["a", "XX1.q.n4", "XX1.vss"]);
    let mosfets = names::mosfet_cells(&package());
    assert_eq!(
        found[0].0.key(&mosfets, &HashSet::new()),
        Key::Mosfet(
            "nfet".into(),
            "g".into(),
            "vss".into(),
            ["a", "b"].map(String::from).into()
        )
    );
}

#[test]
fn the_capacitances_are_parasitics_py_s() {
    let read = netlist(&[
        "C1 a b 1f",
        "C2 b.n3 a 2f",
        "C3 a a.n1 0.5f",
        "C4 a 0 1e-1p",
        "Cx a b",
    ]);
    let found = capacitances(&cards(&read)[..4], &set(&["a", "b"])).unwrap();
    let pair = |nets: &[&str]| {
        nets.iter()
            .map(|n| n.to_string())
            .collect::<BTreeSet<String>>()
    };
    assert_eq!(
        found,
        vec![
            (pair(&["a", "b"]), (1.0 + 2.0) * 1e-15),
            (pair(&["a"]), 0.5 * 1e-15),
            (pair(&["0", "a"]), 100.0 * 1e-15),
        ]
    );
    // A pair's femtofarads summed in the cards' order, as parasitics.py
    // sums them: 1e16 + 1 rounds to 1e16, twice, where 1 + 1 + 1e16 is
    // 1e16 + 2.
    let ordered = netlist(&["C1 a b 1e+16f", "C2 a b 1f", "C3 a b 1f"]);
    let summed = capacitances(&cards(&ordered), &set(&["a", "b"])).unwrap();
    assert_eq!(summed[0].1.to_bits(), 0x4024000000000000);
    // A capacitor of one node, as Python's `a, b = card.nodes` refused it.
    assert_eq!(
        capacitances(&cards(&read)[4..], &set(&[])).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
}
