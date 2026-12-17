// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The net names held to what names.py gives of the same inputs, of the
//! Magic's netlist's cards; and `number`, a card's value's.

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist as Circuit, Package, PdkDiode,
    PdkResistor, Port, device::Kind, module::Body,
};

use super::*;

/// The cards of `lines`, each its words split at blanks.
fn netlist(lines: &[&str]) -> Vec<magic_netlist::Card> {
    (lines.iter())
        .map(|line| magic_netlist::Card {
            words: line.split(' ').map(String::from).collect(),
            line: 0,
            comment: String::new(),
        })
        .collect()
}

fn cards(read: &[magic_netlist::Card]) -> Vec<&magic_netlist::Card> {
    read.iter().collect()
}

#[test]
fn a_cards_parts_are_python_s() {
    // Through the trait, as the crate reads them: the external SPICE
    // crate's own methods give None where Python raised.
    let read = netlist(&["XM1 a b nfet w=1", "", "C1 a=1"]);
    assert_eq!(Card::name(&read[0]), Ok("XM1"));
    assert_eq!(Card::kind(&read[0]), Ok('X'));
    assert_eq!(Card::nodes(&read[0]), ["a", "b"]);
    assert_eq!(Card::value(&read[0]), Ok("nfet"));
    // An empty first word, and no positional word but the name.
    let index = |words: &str| Raised::new("IndexError", words);
    assert_eq!(
        Card::kind(&read[1]),
        Err(index("string index out of range"))
    );
    assert_eq!(Card::nodes(&read[2]), Vec::<&str>::new());
    let empty = magic_netlist::Card {
        words: Vec::new(),
        line: 0,
        comment: String::new(),
    };
    assert_eq!(Card::name(&empty), Err(index("tuple index out of range")));
    assert_eq!(Card::value(&empty), Err(index("tuple index out of range")));
}

fn set(nets: &[&str]) -> HashSet<String> {
    nets.iter().map(|n| n.to_string()).collect()
}

#[test]
fn a_number_is_a_cards_value() {
    assert_eq!(number("1", 0), Ok(1.0));
    assert_eq!(number("2.5f", -15), Ok(2.5));
    assert_eq!(number("12e-3", 0), Ok(0.012));
    assert_eq!(number("3p", -15), Ok(3.0 * 1e3));
    assert_eq!(number("1e+2u", 0), Ok(100.0 * 1e-6));
    assert_eq!(number(&"1".repeat(21), 0), Ok(111111111111111111111.0));
    for refused in [
        "", "1.", ".5", "1e5", "1e+123", "x", "1E+5", "1k", "-1", "1 ", "\u{663}",
    ] {
        assert_eq!(
            number(refused, 0),
            Err(Raised::new(
                "ledare.circuit.external_spice.SpiceError",
                format!("{} isn't a number", ledare_literals::quoted(refused))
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
        ("a.b\u{663}", "a.b\u{663}"),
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
    let found = schematic_devices(&package()).unwrap();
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
    let nets = flat_nets(&package()).unwrap();
    let mut sorted: Vec<&String> = nets.iter().collect();
    sorted.sort();
    assert_eq!(sorted, ["XX1.q", "XX1.vss", "a", "b", "g", "inner", "vss"]);
    // The same nets of a walk with paths, which a caller already holds.
    let package = package();
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap();
    let walked = schematic_devices_with_paths(&package).unwrap();
    assert_eq!(flat_nets_of(top, walked.iter().map(|d| &d.device)), nets);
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
    let found = schematic_devices(&package).unwrap();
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
    // by fwd's port to L: L's p names é's 線, not 中's (commit 1635847c2). A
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
    let found = schematic_devices(&package).unwrap();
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
        schematic_devices(&cyclic).unwrap_err().class,
        "RecursionError"
    );
    let mut missing = package();
    missing.modules.pop();
    assert_eq!(
        schematic_devices(&missing).unwrap_err(),
        Raised::new("KeyError", "'leaf'")
    );
    let mut bodiless = package();
    bodiless.modules[1].body = None;
    assert_eq!(
        schematic_devices(&bodiless).unwrap_err(),
        Raised::new("ledare.layout.names.NamesError", "leaf has no netlist")
    );
    let mut topless = package();
    topless.top = "other".into();
    assert_eq!(
        flat_nets(&topless).unwrap_err(),
        Raised::new("StopIteration", "")
    );
    // An ideal element, whose message has no cell.
    let mut ideal = package();
    if let Some(Body::Netlist(netlist)) = &mut ideal.modules[1].body {
        netlist.devices[0].kind = Some(Kind::IdealResistor(Box::default()));
    }
    assert_eq!(
        schematic_devices(&ideal).unwrap_err(),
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
    let found = schematic_devices(&chain(LEVELS, 1, true, Vec::new())).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, format!("{}R", "X0.".repeat(LEVELS - 1)));
    assert_eq!(found[0].nets[0], "p");
    // One more, refused, as Python's recursion refused a few hundred more.
    assert_eq!(
        schematic_devices(&chain(LEVELS + 1, 1, true, Vec::new())).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
}

#[test]
fn a_module_that_gave_no_devices_is_walked_once() {
    // Forty levels, each instantiating the next twice: 2^40 walks of the
    // leaf, where one of each module tells that none holds a device.
    let found = schematic_devices(&chain(40, 2, false, Vec::new())).unwrap();
    assert!(found.is_empty());
    // An empty module walked again where its levels below no longer fit:
    // the top walks `e0`, five levels of none, then `LEVELS - 4` levels
    // whose last instantiates `e0` again, which ends at `LEVELS`, refused.
    let mut deep = chain(LEVELS - 4, 1, false, Vec::new());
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
    let last = LEVELS - 5;
    instantiate(&mut deep, last);
    assert_eq!(
        schematic_devices(&deep).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
    assert_eq!(
        schematic_devices_with_paths(&deep).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
    // One level shallower, it fits, and is walked once.
    if let Some(Body::Netlist(netlist)) = &mut deep.modules[last].body {
        netlist.instances.clear();
    }
    instantiate(&mut deep, last - 1);
    assert!(schematic_devices(&deep).unwrap().is_empty());
    assert!(schematic_devices_with_paths(&deep).unwrap().is_empty());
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
    let found = matched(&cards, &package(), &cells).unwrap();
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
    let mosfets = mosfet_cells(&package());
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

fn checked(
    lines: &[&str],
    package: &Package,
    cells: &[(&str, &str)],
    dummies: &HashMap<String, Vec<Device>>,
) -> Result<(), Raised> {
    let read = netlist(lines);
    let cells: HashMap<String, String> = (cells.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    check(&cards(&read), package, &cells, dummies)
}

fn problems(lines: &[&str]) -> String {
    format!(
        "the extracted netlist doesn't name its nets as the schematic does:\n{}",
        lines.join("\n")
    )
}

#[test]
fn a_netlist_of_the_schematic_s_names_passes() {
    // The source and the drain either way round, a node of a net's network
    // on its net, and parasitics, which aren't devices.
    let good = [
        "XM1 b g a.t2 vss nfet w=1",
        "XR1 a XX1.q.n4 XX1.vss res",
        "C1 a b 1f",
        "R1 a a.t2 5",
    ];
    assert_eq!(checked(&good, &package(), &[], &HashMap::new()), Ok(()));
}

#[test]
fn each_problem_is_named_as_names_py_names_it() {
    let found = checked(
        &[
            "XM1 a g b vss nfet",
            "XR9 a zz XX1.vss ya res",
            "XR2 a b XX1.vss res",
        ],
        &package(),
        &[],
        &HashMap::new(),
    );
    assert_eq!(
        found,
        Err(Raised::new(
            NAMES_ERROR,
            problems(&[
                "XR9 (res on a zz XX1.vss ya) is on ya, zz, which the schematic has no net of: a \
                 net without a label, or one that is two pieces in the layout",
                "XR2 (res on a b XX1.vss) is no schematic device: a label names the wrong net",
                "XX1.R1 (res on a XX1.q XX1.vss) is not in the extracted netlist with these nets",
            ])
        ))
    );
}

#[test]
fn a_cell_that_magic_extracts_as_another_is_the_schematic_s() {
    let lines = ["XM1 a g b vss nfet", "XR1 a XX1.q XX1.vss resx"];
    assert_eq!(
        checked(&lines, &package(), &[("resx", "res")], &HashMap::new()),
        Ok(())
    );
    let found = checked(&lines, &package(), &[], &HashMap::new()).unwrap_err();
    assert!(
        found
            .words
            .contains("XR1 (resx on a XX1.q XX1.vss) is no schematic device:")
    );
}

#[test]
fn the_dummies_that_the_cells_report_are_devices_too() {
    let dummies: HashMap<String, Vec<Device>> =
        [("leaf".to_string(), vec![mosfet("D1", "p", "p", "p", "vss")])].into();
    let good = [
        "XM1 a g b vss nfet",
        "XR1 a XX1.q XX1.vss res",
        "XD a a a XX1.vss nfet",
    ];
    assert_eq!(checked(&good, &package(), &[], &dummies), Ok(()));
    assert_eq!(
        dummy_devices(&package(), &dummies).unwrap()[0].name,
        "XX1.D1"
    );
    // Missing, and another in its place, which is no dummy either.
    let found = checked(
        &[good[0], good[1], "XD a a b XX1.vss nfet"],
        &package(),
        &[],
        &dummies,
    );
    assert_eq!(
        found,
        Err(Raised::new(
            NAMES_ERROR,
            problems(&[
                "XD (nfet on a a b XX1.vss) is no schematic device or dummy: a label names the \
                 wrong net",
                "XX1.D1 (nfet on a a a XX1.vss) is not in the extracted netlist with these nets",
            ])
        ))
    );
}

#[test]
fn a_diode_is_its_anode_then_its_cathode_and_parallel_devices_are_one() {
    let diode = Device {
        name: "D1".into(),
        kind: Some(Kind::PdkDiode(Box::new(PdkDiode {
            a: "n".into(),
            c: "p".into(),
            cell: "dio".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![module(
            "top",
            &["n", "p"],
            vec![
                diode,
                mosfet("M1", "n", "p", "p", "n"),
                mosfet("M2", "p", "p", "n", "n"),
            ],
            Vec::new(),
        )],
        ..Default::default()
    };
    let good = ["XD1 n p dio", "XM9 p p n n nfet"];
    assert_eq!(checked(&good, &package, &[], &HashMap::new()), Ok(()));
    let found = checked(&["XD1 p n dio", good[1]], &package, &[], &HashMap::new());
    assert_eq!(
        found,
        Err(Raised::new(
            NAMES_ERROR,
            problems(&[
                "XD1 (dio on p n) is no schematic device: a label names the wrong net",
                "D1 (dio on n p) is not in the extracted netlist with these nets",
            ])
        ))
    );
}

#[test]
fn the_missing_groups_are_named_in_python_s_order() {
    // Two schematic groups missing, the top's M1 before the leaf's R1 as the
    // walk met them, and then a dummy group: the schematic's in their order,
    // then the dummies', as names.py's `[*expected.items(), *drawn.items()]`.
    let dummies: HashMap<String, Vec<Device>> =
        [("leaf".to_string(), vec![mosfet("D1", "p", "p", "p", "vss")])].into();
    let found = checked(&["C1 a b 1f"], &package(), &[], &dummies);
    assert_eq!(
        found,
        Err(Raised::new(
            NAMES_ERROR,
            problems(&[
                "M1 (nfet on a g b vss) is not in the extracted netlist with these nets",
                "XX1.R1 (res on a XX1.q XX1.vss) is not in the extracted netlist with these nets",
                "XX1.D1 (nfet on a a a XX1.vss) is not in the extracted netlist with these nets",
            ])
        ))
    );
}

// names_test.py's NamesTest cases of names.py's `check`, ported (F-1c)
// before F-2 deleted it: the crate's `check` says its words. Each on the
// Python's schematic, a gf180mcuD block's, as its `Netlist` built it, and
// on the Python's extracted lines; each refusal asserted whole, its
// problems in order, which hold what the Python searched for.

/// gf180mcuD's core NMOS cell, MIM capacitor cell and the cell that Magic
/// extracts the capacitor as, and its N+ diode cell (gf180mcuD.txtpb).
const NFET: &str = "nfet_03v3";
const MIM: &str = "cap_mim_2f0fF";
const MIM_EXTRACTED: &str = "cap_mim_2f0_m4m5_noshield";
const NDIODE: &str = "diode_nd2ps_03v3";

/// A core NMOS on its drain, gate, source and bulk.
fn nmos(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    let mut device = mosfet(name, d, g, s, b);
    if let Some(Kind::Mosfet(m)) = &mut device.kind {
        m.cell = NFET.into();
    }
    device
}

/// A module as a `Netlist` builds it: its ports, its devices, its
/// instances, and every net that it uses, sorted.
fn built(
    name: &str,
    ports: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
    nets: &[&str],
) -> Module {
    let mut module = module(name, ports, devices, instances);
    if let Some(Body::Netlist(netlist)) = &mut module.body {
        netlist.nets = nets.iter().map(|n| n.to_string()).collect();
    }
    module
}

/// names_test.py's `_stacks`: two stacks in series, X1 and X2, of internal
/// net mid, each two transistors in series of internal net m.
fn stacks() -> Package {
    let stack = built(
        "stack",
        &["d", "g", "s"],
        vec![
            nmos("M1", "d", "g", "m", "s"),
            nmos("M2", "m", "g", "s", "s"),
        ],
        Vec::new(),
        &["d", "g", "m", "s"],
    );
    let stacks = built(
        "stacks",
        &["d", "g", "s"],
        Vec::new(),
        vec![
            instance("X1", "stack", &[("d", "d"), ("g", "g"), ("s", "mid")]),
            instance("X2", "stack", &[("d", "mid"), ("g", "g"), ("s", "s")]),
        ],
        &["d", "g", "mid", "s"],
    );
    Package {
        top: "stacks".into(),
        modules: vec![stack, stacks],
        ..Default::default()
    }
}

/// names_test.py's `_good`: the extracted devices as Magic names their
/// terminals' nodes, each on a node of its net's network.
const GOOD: [&str; 4] = [
    "d.t0 g.t0 XX1.m.t0 mid.t2",
    "XX1.m.t1 g.t1 mid.t0 mid.t3",
    "mid.t1 g.t2 XX2.m.t0 s.t0",
    "XX2.m.t1 g.t3 s.t1 s.t2",
];

/// names_test.py's `_spice`: each device's nodes a card of the core NMOS.
fn spice(devices: &[&str]) -> Vec<String> {
    (devices.iter().enumerate())
        .map(|(k, nodes)| format!("X{k} {nodes} {NFET} w=1u l=0.5u"))
        .collect()
}

/// `check` of `lines` against `package`, with `cells` and `dummies`.
fn names_of(
    lines: &[String],
    package: &Package,
    cells: &[(&str, &str)],
    dummies: &HashMap<String, Vec<Device>>,
) -> Result<(), Raised> {
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    checked(&lines, package, cells, dummies)
}

/// That `found` is a NamesError of exactly `lines`, its problems in
/// order, which hold what the Python's regular expressions searched for.
fn refused_with(found: Result<(), Raised>, lines: &[&str]) {
    assert_eq!(found, Err(Raised::new(NAMES_ERROR, problems(lines))));
}

#[test]
fn the_names_of_the_schematic_pass() {
    // names_test.py's NamesTest.test_names_of_the_schematic_pass.
    assert_eq!(
        names_of(&spice(&GOOD), &stacks(), &[], &HashMap::new()),
        Ok(())
    );
}

#[test]
fn a_source_and_a_drain_may_be_either_way_round() {
    // names_test.py's NamesTest.test_source_and_drain_may_be_either_way_round.
    let mut devices = GOOD;
    devices[0] = "XX1.m.t0 g.t0 d.t0 mid.t2";
    assert_eq!(
        names_of(&spice(&devices), &stacks(), &[], &HashMap::new()),
        Ok(())
    );
}

#[test]
fn a_label_on_the_wrong_net() {
    // names_test.py's NamesTest.test_a_label_on_the_wrong_net: X2's
    // internal net, labelled as X1's.
    let mut devices = GOOD;
    devices[2] = "mid.t1 g.t2 XX1.m.t2 s.t0";
    refused_with(
        names_of(&spice(&devices), &stacks(), &[], &HashMap::new()),
        &[
            "X2 (nfet_03v3 on mid g XX1.m s) is no schematic device: a label names the wrong net",
            "XX2.M1 (nfet_03v3 on mid g XX2.m s) is not in the extracted netlist with these nets",
        ],
    );
}

#[test]
fn a_net_without_a_label() {
    // names_test.py's NamesTest.test_a_net_without_a_label.
    let mut devices = GOOD;
    devices[1] = "a_5_8.t0 g.t1 mid.t0 mid.t3";
    refused_with(
        names_of(&spice(&devices), &stacks(), &[], &HashMap::new()),
        &[
            "X1 (nfet_03v3 on a_5_8 g mid mid) is on a_5_8, which the schematic has no net of: a \
             net without a label, or one that is two pieces in the layout",
            "XX1.M2 (nfet_03v3 on XX1.m g mid mid) is not in the extracted netlist with these nets",
        ],
    );
}

#[test]
fn every_schematic_device_is_extracted() {
    // names_test.py's NamesTest.test_every_schematic_device_is_extracted.
    refused_with(
        names_of(&spice(&GOOD[..3]), &stacks(), &[], &HashMap::new()),
        &["XX2.M2 (nfet_03v3 on XX2.m g s s) is not in the extracted netlist with these nets"],
    );
}

/// names_test.py's `_dummies`: a dummy that the stack's cell reports, at
/// the end of its row, its source and drain on d and its gate on its bulk,
/// s.
fn dummies() -> HashMap<String, Vec<Device>> {
    [(
        "stack".to_string(),
        vec![nmos("dummy1", "d", "s", "d", "s")],
    )]
    .into()
}

/// The extracted lines of the two stacks' dummies, each on the nets of
/// the ports of its stack, X1's on d and mid and X2's on mid and s; with
/// X1's gate on `gate`.
fn with_dummies(gate: &str) -> Vec<String> {
    let first = format!("d.t1 {gate} d.t2 mid.t5");
    let mut devices = GOOD.to_vec();
    devices.extend([first.as_str(), "mid.t6 s.t3 mid.t7 s.t4"]);
    spice(&devices)
}

#[test]
fn the_dummies_that_the_cells_report() {
    // names_test.py's NamesTest.test_dummies_that_the_cells_report, of
    // `check`: the extracted netlist with both stacks' dummies names its
    // nets as the schematic does.
    assert_eq!(
        names_of(&with_dummies("mid.t4"), &stacks(), &[], &dummies()),
        Ok(())
    );
}

#[test]
fn a_device_that_is_no_schematic_device_or_dummy() {
    // names_test.py's NamesTest.test_a_device_that_is_no_schematic_device_or_dummy:
    // a dummy whose gate is on the wrong net, and a reported dummy that
    // isn't extracted; without the reported dummies, the extracted ones are
    // no schematic devices.
    refused_with(
        names_of(&with_dummies("g.t4"), &stacks(), &[], &dummies()),
        &[
            "X4 (nfet_03v3 on d g d mid) is no schematic device or dummy: a label names the wrong \
             net",
            "XX1.dummy1 (nfet_03v3 on d mid d mid) is not in the extracted netlist with these nets",
        ],
    );
    refused_with(
        names_of(&with_dummies("mid.t4"), &stacks(), &[], &HashMap::new()),
        &[
            "X4 (nfet_03v3 on d mid d mid) is no schematic device: a label names the wrong net",
            "X5 (nfet_03v3 on mid s mid s) is no schematic device: a label names the wrong net",
        ],
    );
}

#[test]
fn a_cell_extracted_under_another_name() {
    // names_test.py's NamesTest.test_cells_extracted_under_other_names:
    // GF180MCU's MIM capacitor is cap_mim_2f0fF in the schematic and
    // cap_mim_2f0_m4m5_noshield in extracted netlists.
    use circuit_rust_proto::ledare::PdkCapacitor;
    let capacitor = Device {
        name: "C".into(),
        kind: Some(Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: "top".into(),
            b: "bottom".into(),
            cell: MIM.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "cap".into(),
        modules: vec![built(
            "cap",
            &["top", "bottom"],
            vec![capacitor],
            Vec::new(),
            &["bottom", "top"],
        )],
        ..Default::default()
    };
    let lines = [format!("X0 top bottom {MIM_EXTRACTED}")];
    refused_with(
        names_of(&lines, &package, &[], &HashMap::new()),
        &[
            "X0 (cap_mim_2f0_m4m5_noshield on top bottom) is no schematic device: a label names \
             the wrong net",
            "C (cap_mim_2f0fF on top bottom) is not in the extracted netlist with these nets",
        ],
    );
    assert_eq!(
        names_of(&lines, &package, &[(MIM_EXTRACTED, MIM)], &HashMap::new()),
        Ok(())
    );
}

#[test]
fn a_diode_is_anode_then_cathode() {
    // names_test.py's NamesTest.test_a_diode_is_anode_then_cathode, of
    // `check`: a diode extracted the other way round is another circuit.
    let diode = Device {
        name: "D".into(),
        kind: Some(Kind::PdkDiode(Box::new(PdkDiode {
            a: "vss".into(),
            c: "g".into(),
            cell: NDIODE.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "diode".into(),
        modules: vec![built(
            "diode",
            &["g", "vss"],
            vec![diode],
            Vec::new(),
            &["g", "vss"],
        )],
        ..Default::default()
    };
    let good = [format!("D0 vss.t0 g.t0 {NDIODE} area=1p")];
    assert_eq!(names_of(&good, &package, &[], &HashMap::new()), Ok(()));
    let swapped = [format!("D0 g.t0 vss.t0 {NDIODE} area=1p")];
    refused_with(
        names_of(&swapped, &package, &[], &HashMap::new()),
        &[
            "D0 (diode_nd2ps_03v3 on g vss) is no schematic device: a label names the wrong net",
            "D (diode_nd2ps_03v3 on vss g) is not in the extracted netlist with these nets",
        ],
    );
}

#[test]
fn devices_in_parallel_are_one() {
    // names_test.py's NamesTest.test_devices_in_parallel_are_one, of
    // `check`.
    let package = Package {
        top: "split".into(),
        modules: vec![built(
            "split",
            &["d", "g", "s"],
            vec![
                nmos("Ma", "d", "g", "s", "s"),
                nmos("Mb", "d", "g", "s", "s"),
            ],
            Vec::new(),
            &["d", "g", "s"],
        )],
        ..Default::default()
    };
    let lines = [
        format!("X0 d.t0 g.t0 s.t0 s.t1 {NFET}"),
        format!("X1 s.t2 g.t1 d.t1 s.t3 {NFET}"),
    ];
    assert_eq!(names_of(&lines, &package, &[], &HashMap::new()), Ok(()));
}

#[test]
fn device_cell_handles_every_kind_and_missing_kind() {
    use circuit_rust_proto::ledare::PdkCapacitor;

    assert_eq!(device_cell(&mosfet("M1", "a", "g", "b", "vss")), Ok("nfet"));
    assert_eq!(device_cell(&resistor("R1", "a", "b")), Ok("res"));

    let cap = Device {
        name: "C1".into(),
        kind: Some(Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: "a".into(),
            b: "b".into(),
            cell: "mim_cap".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(device_cell(&cap), Ok("mim_cap"));

    let diode = Device {
        name: "D1".into(),
        kind: Some(Kind::PdkDiode(Box::new(PdkDiode {
            a: "a".into(),
            c: "b".into(),
            cell: "ndio".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(device_cell(&diode), Ok("ndio"));

    let kindless = Device {
        name: "U1".into(),
        kind: None,
        ..Default::default()
    };
    assert_eq!(
        device_cell(&kindless),
        Err(Raised::new("ValueError", "device 'U1' has no kind"))
    );

    let ideals: [Kind; 8] = [
        Kind::IdealResistor(Box::default()),
        Kind::IdealCapacitor(Box::default()),
        Kind::IdealInductor(Box::default()),
        Kind::VoltageSource(Box::default()),
        Kind::CurrentSource(Box::default()),
        Kind::Vcvs(Box::default()),
        Kind::Vccs(Box::default()),
        Kind::Switch(Box::default()),
    ];
    for kind in ideals {
        let ideal = Device {
            name: "I1".into(),
            kind: Some(kind),
            ..Default::default()
        };
        assert_eq!(
            device_cell(&ideal),
            Err(Raised::new("AttributeError", "cell"))
        );
    }
}

#[test]
fn schematic_devices_with_paths_walks_paths_messages_and_flat_devices() {
    let pkg = package();
    let walked = schematic_devices_with_paths(&pkg).unwrap();
    let flat = schematic_devices(&pkg).unwrap();
    assert_eq!(walked.len(), flat.len());
    assert_eq!(
        walked
            .iter()
            .map(|e| (
                e.path.as_str(),
                e.device.name.as_str(),
                e.device.cell.as_str(),
                e.device.nets.iter().map(String::as_str).collect::<Vec<_>>(),
            ))
            .collect::<Vec<_>>(),
        vec![
            ("M1", "M1", "nfet", vec!["a", "g", "b", "vss"]),
            ("X1/R1", "XX1.R1", "res", vec!["a", "XX1.q", "XX1.vss"]),
        ]
    );
    for (entry, expected_flat) in walked.iter().zip(&flat) {
        assert_eq!(&entry.device, expected_flat);
    }
    // Each message points directly into its module's device slice.
    let Body::Netlist(top_netlist) = pkg.modules[0].body.as_ref().unwrap() else {
        panic!("expected netlist");
    };
    let Body::Netlist(leaf_netlist) = pkg.modules[1].body.as_ref().unwrap() else {
        panic!("expected netlist");
    };
    assert!(std::ptr::eq(walked[0].message, &top_netlist.devices[0]));
    assert!(std::ptr::eq(walked[1].message, &leaf_netlist.devices[0]));

    // Multi-level hierarchy with sibling backtracking and UTF-8 instance names.
    let nested = Package {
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
    let walked = schematic_devices_with_paths(&nested).unwrap();
    let flat = schematic_devices(&nested).unwrap();
    assert_eq!(
        walked
            .iter()
            .map(|e| (e.path.as_str(), e.device.name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("é/R0", "Xé.R0"),
            ("é/中/L/R1", "Xé.X中.XL.R1"),
            ("D/R0", "XD.R0"),
            ("D/中/L/R1", "XD.X中.XL.R1"),
        ]
    );
    assert_eq!(
        walked.into_iter().map(|e| e.device).collect::<Vec<_>>(),
        flat
    );
}

#[test]
fn schematic_devices_with_paths_refuses_cycles_missing_modules_and_invalid_devices() {
    // Direct self-cycle.
    let mut self_cycle = package();
    if let Some(Body::Netlist(netlist)) = &mut self_cycle.modules[1].body {
        netlist.instances.push(instance("X2", "leaf", &[]));
    }
    assert_eq!(
        schematic_devices_with_paths(&self_cycle).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );

    // Indirect cycle A -> B -> A.
    let indirect_cycle = Package {
        top: "A".into(),
        modules: vec![
            module("A", &[], Vec::new(), vec![instance("U1", "B", &[])]),
            module("B", &[], Vec::new(), vec![instance("U2", "A", &[])]),
        ],
        ..Default::default()
    };
    assert_eq!(
        schematic_devices_with_paths(&indirect_cycle).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );

    // Missing top module.
    let mut missing_top = package();
    missing_top.top = "missing_top".into();
    assert_eq!(
        schematic_devices_with_paths(&missing_top).unwrap_err(),
        Raised::new("KeyError", "'missing_top'")
    );

    // Missing child module.
    let mut missing_child = package();
    missing_child.modules.pop();
    assert_eq!(
        schematic_devices_with_paths(&missing_child).unwrap_err(),
        Raised::new("KeyError", "'leaf'")
    );

    // Child module without netlist body.
    let mut bodiless = package();
    bodiless.modules[1].body = None;
    assert_eq!(
        schematic_devices_with_paths(&bodiless).unwrap_err(),
        Raised::new(NAMES_ERROR, "leaf has no netlist")
    );

    // Device without kind.
    let mut kindless = package();
    if let Some(Body::Netlist(netlist)) = &mut kindless.modules[1].body {
        netlist.devices[0].name = "M0".into();
        netlist.devices[0].kind = None;
    }
    assert_eq!(
        schematic_devices_with_paths(&kindless).unwrap_err(),
        Raised::new("ValueError", "device 'M0' has no kind")
    );

    // Ideal element (no cell).
    let mut ideal = package();
    if let Some(Body::Netlist(netlist)) = &mut ideal.modules[1].body {
        netlist.devices[0].kind = Some(Kind::IdealResistor(Box::default()));
    }
    assert_eq!(
        schematic_devices_with_paths(&ideal).unwrap_err(),
        Raised::new("AttributeError", "cell")
    );
}

#[test]
fn schematic_devices_with_paths_enforces_levels_limit_and_empty_memoization() {
    // Exactly `LEVELS` levels succeeds with both slash path and flat name.
    let deep = chain(LEVELS, 1, true, Vec::new());
    let found = schematic_devices_with_paths(&deep).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, format!("{}R", "0/".repeat(LEVELS - 1)));
    assert_eq!(
        found[0].device.name,
        format!("{}R", "X0.".repeat(LEVELS - 1))
    );
    assert_eq!(found[0].device.cell, "res");
    assert_eq!(found[0].device.nets[0], "p");

    // One more level is refused with RecursionError.
    let too_deep = chain(LEVELS + 1, 1, true, Vec::new());
    assert_eq!(
        schematic_devices_with_paths(&too_deep).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );

    // 2^40 DAG of empty modules completes via empty-module memoization.
    let empty_dag = chain(40, 2, false, Vec::new());
    assert!(schematic_devices_with_paths(&empty_dag).unwrap().is_empty());

    // Skipping a memoized empty module leaves a following sibling's path intact.
    let empty_then_leaf = Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &[],
                Vec::new(),
                vec![
                    instance("E1", "empty", &[]),
                    instance("E2", "empty", &[]),
                    instance("U1", "leaf", &[("p", "n")]),
                ],
            ),
            module("empty", &[], Vec::new(), Vec::new()),
            module("leaf", &["p"], vec![resistor("R1", "p", "q")], Vec::new()),
        ],
        ..Default::default()
    };
    let walked = schematic_devices_with_paths(&empty_then_leaf).unwrap();
    assert_eq!(walked.len(), 1);
    assert_eq!(walked[0].path, "U1/R1");
    assert_eq!(walked[0].device.name, "XU1.R1");
}

#[test]
fn schematic_devices_with_paths_preserves_hierarchy_error_precedence() {
    // Top-level ideal device followed by a 301-level acyclic hierarchy:
    // `schematic_devices_with_paths` completes the hierarchy walk first and
    // returns `RecursionError` (matching `dut_places::units` before step 4b),
    // while `schematic_devices` still fails immediately on `AttributeError`.
    let mut deep_with_ideal = chain(LEVELS + 1, 1, false, Vec::new());
    if let Some(Body::Netlist(netlist)) = &mut deep_with_ideal.modules[0].body {
        netlist.devices.push(Device {
            name: "Rideal".into(),
            kind: Some(Kind::IdealResistor(Box::default())),
            ..Default::default()
        });
    }
    assert_eq!(
        schematic_devices_with_paths(&deep_with_ideal).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
    assert_eq!(
        schematic_devices(&deep_with_ideal).unwrap_err(),
        Raised::new("AttributeError", "cell")
    );

    // Top-level kindless device followed by an unresolved child module:
    // `schematic_devices_with_paths` returns `KeyError` (hierarchy error first),
    // while `schematic_devices` still returns `ValueError` immediately.
    let kindless_before_missing = Package {
        top: "top".into(),
        modules: vec![module(
            "top",
            &[],
            vec![Device {
                name: "D0".into(),
                kind: None,
                ..Default::default()
            }],
            vec![instance("U1", "missing", &[])],
        )],
        ..Default::default()
    };
    assert_eq!(
        schematic_devices_with_paths(&kindless_before_missing).unwrap_err(),
        Raised::new("KeyError", "'missing'")
    );
    assert_eq!(
        schematic_devices(&kindless_before_missing).unwrap_err(),
        Raised::new("ValueError", "device 'D0' has no kind")
    );

    // Cards child before unresolved sibling: `walk_schematic_with_paths` and
    // `schematic_devices_with_paths` treat the Cards module as a leaf during
    // the hierarchy walk and report `KeyError: 'missing'`, whereas
    // `schematic_devices` reports `NamesError` on the first child.
    let cards_mod = Module {
        name: "sub_cards".into(),
        body: Some(Body::Cards(Box::default())),
        ..Default::default()
    };
    let cards_before_missing = Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &[],
                Vec::new(),
                vec![
                    instance("C1", "sub_cards", &[]),
                    instance("U1", "missing", &[]),
                ],
            ),
            cards_mod.clone(),
        ],
        ..Default::default()
    };
    assert_eq!(
        schematic_devices_with_paths(&cards_before_missing).unwrap_err(),
        Raised::new("KeyError", "'missing'")
    );
    assert_eq!(
        schematic_devices(&cards_before_missing).unwrap_err(),
        Raised::new(NAMES_ERROR, "sub_cards has no netlist")
    );

    // Ideal device in top alongside a Cards child: `AttributeError: cell`
    // beats `NamesError: sub_cards has no netlist`.
    let ideal_with_cards = Package {
        top: "top".into(),
        modules: vec![
            module(
                "top",
                &[],
                vec![Device {
                    name: "Rideal".into(),
                    kind: Some(Kind::IdealResistor(Box::default())),
                    ..Default::default()
                }],
                vec![instance("C1", "sub_cards", &[])],
            ),
            cards_mod,
        ],
        ..Default::default()
    };
    assert_eq!(
        schematic_devices_with_paths(&ideal_with_cards).unwrap_err(),
        Raised::new("AttributeError", "cell")
    );
}
