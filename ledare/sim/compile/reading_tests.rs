// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::MessageField;
use circuit_rust_proto::ledare::cards::{Card, Device as CardDevice, card};
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, IdealCapacitor, Instance, Module, Mosfet, Netlist, Package,
    PdkCapacitor, PdkDiode, PdkResistor, Port, device, module, port,
};
use compile_rust_proto::ledare::sim as compile;

use super::{DiodeSide, Node, Reading, Records, Term, Unit, reading_with};

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            cell: "nfet".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: "res".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn diode(name: &str, a: &str, c: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: a.to_string(),
            c: c.to_string(),
            cell: "ndiode".to_string(),
            width_nm: 1000,
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The ports of `names`, `vss` and `gnd` the ground.
fn ports(names: &[&str]) -> Vec<Port> {
    names
        .iter()
        .map(|name| Port {
            name: (*name).to_string(),
            role: if matches!(*name, "vss" | "gnd") {
                port::Role::GROUND.into()
            } else {
                port::Role::SIGNAL.into()
            },
            ..Default::default()
        })
        .collect()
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

fn netlist(
    name: &str,
    module_ports: &[&str],
    nets: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
) -> Module {
    Module {
        name: name.to_string(),
        ports: ports(module_ports),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|net| (*net).to_string()).collect(),
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The block's ports.
const PORTS: [&str; 4] = ["g", "d1", "d2", "vss"];

/// The block: M1 and M2 on the gate `g`, M1's drain on `d1` and M2's on
/// `d2`; MD of its drain and its source on `mid`; MG diode-connected on `g`; R1 from `d1` to `mid`; C1
/// and C2 from `mid` to `vss`, of one key; D1 an N+ diode from `vss` to `d2`;
/// and X1 of `leaf`, whose pins `p`, `q` and `r` are on `mid`, `d2` and `vss`.
fn schematic() -> Package {
    Package {
        modules: vec![
            netlist(
                "block",
                &PORTS,
                &["d1", "d2", "g", "mid", "vss"],
                vec![
                    mosfet("M1", "d1", "g", "vss"),
                    mosfet("M2", "d2", "g", "vss"),
                    mosfet("MD", "mid", "g", "mid"),
                    mosfet("MG", "g", "g", "vss"),
                    resistor("R1", "d1", "mid"),
                    capacitor("C1", "mid", "vss"),
                    capacitor("C2", "mid", "vss"),
                    diode("D1", "vss", "d2"),
                ],
                vec![instance(
                    "X1",
                    "leaf",
                    &[("p", "mid"), ("q", "d2"), ("r", "vss")],
                )],
            ),
            netlist(
                "leaf",
                &["p", "q", "r"],
                &["p", "q", "r"],
                vec![mosfet("MX", "p", "q", "r")],
                Vec::new(),
            ),
        ],
        top: "block".to_string(),
        ..Default::default()
    }
}

/// The testbench of `dut`, a module of the block's ports, its `vss` on the
/// ground, `gnd`.
fn testbench(dut: Vec<Module>) -> Package {
    let mut modules = vec![netlist(
        "tb",
        &["gnd"],
        &["d1", "d2", "g", "gnd"],
        Vec::new(),
        vec![instance(
            "DUT",
            &dut[0].name,
            &[("g", "g"), ("d1", "d1"), ("d2", "d2"), ("vss", "gnd")],
        )],
    )];
    modules.extend(dut);
    Package {
        modules,
        top: "tb".to_string(),
        ..Default::default()
    }
}

/// An N+ diode's cathode is read.
fn cathode(cell: &str) -> Result<Option<DiodeSide>, String> {
    match cell {
        "ndiode" => Ok(Some(DiodeSide::Cathode)),
        _ => Err(format!("no diode class of {cell}")),
    }
}

fn node(inside: &[&str], name: &str) -> Option<Node> {
    Some(Node {
        inside: inside.iter().map(|part| (*part).to_string()).collect(),
        node: name.to_string(),
    })
}

fn terms(found: &[(Option<Node>, f64)]) -> Vec<Term> {
    found
        .iter()
        .map(|(node, weight)| Term {
            node: node.clone(),
            weight: *weight,
            occurrence: None,
        })
        .collect()
}

/// `found` without its terms' occurrences, which
/// `each_term_says_which_occurrence_of_its_terminal_it_reads` holds.
fn unplaced(found: Result<Reading, String>) -> Result<Reading, String> {
    found.map(|mut reading| {
        for term in &mut reading.terms {
            term.occurrence = None;
        }
        reading
    })
}

fn before(path: &str) -> Result<Reading, String> {
    unplaced(before_placed(path))
}

fn before_placed(path: &str) -> Result<Reading, String> {
    let package = testbench(schematic().modules);
    reading_with(&package, |_| None, path, cathode)
}

#[test]
fn before_layout_a_terminal_or_a_pin_reads_its_net() {
    let one = |node: Option<Node>| Reading {
        terms: terms(&[(node, 1.0)]),
        mean: String::new(),
    };
    // Through the block's port `g` to the testbench's net.
    assert_eq!(before("DUT/M1.g"), Ok(one(node(&[], "g"))));
    // `vss` is the testbench's ground: 0 V.
    assert_eq!(before("DUT/M1.s"), Ok(one(None)));
    assert_eq!(before("DUT/MD.d"), Ok(one(node(&["DUT"], "mid"))));
    assert_eq!(before("DUT/R1.b"), Ok(one(node(&["DUT"], "mid"))));
    assert_eq!(before("DUT/D1.c"), Ok(one(node(&[], "d2"))));
    assert_eq!(before("DUT/X1.p"), Ok(one(node(&["DUT"], "mid"))));
    assert_eq!(before("DUT/X1.r"), Ok(one(None)));
    // A terminal inside the instance, through its port and the block's.
    assert_eq!(before("DUT/X1/MX.g"), Ok(one(node(&[], "d2"))));
}

#[test]
fn an_element_that_no_layout_draws_reads_its_net() {
    let load = netlist(
        "load",
        &["p", "gnd"],
        &["p", "gnd", "q"],
        vec![Device {
            name: "C".to_string(),
            kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                a: "q".to_string(),
                b: "gnd".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        Vec::new(),
    );
    let package = Package {
        modules: vec![
            netlist(
                "tb",
                &["gnd"],
                &["out", "gnd"],
                Vec::new(),
                vec![instance("LOAD", "load", &[("p", "out"), ("gnd", "gnd")])],
            ),
            load,
        ],
        top: "tb".to_string(),
        ..Default::default()
    };
    let read = |path: &str| unplaced(reading_with(&package, |_| None, path, cathode));
    assert_eq!(
        read("LOAD/C.a"),
        Ok(Reading {
            terms: terms(&[(node(&["LOAD"], "q"), 1.0)]),
            mean: String::new(),
        })
    );
    assert_eq!(
        read("LOAD/C.b"),
        Ok(Reading {
            terms: terms(&[(None, 1.0)]),
            mean: String::new(),
        })
    );
}

#[test]
fn a_body_a_diodes_other_side_and_what_names_none_are_refused() {
    for (path, words) in [
        ("DUT/M1.b", "a MOSFET's body"),
        ("DUT/R1.body", "a resistor's body"),
        ("DUT/D1.a", "an N+ diode's anode, the substrate"),
        ("DUT/M1.x", "isn't a terminal of 'M1'"),
        ("DUT/M9.g", "has no device or instance 'M9'"),
        ("DUT/X1.z", "has no port 'z'"),
        ("DUT/mid", "names no device's terminal or instance's port"),
        ("M1.g", "isn't inside an instance of the testbench"),
        ("DUT/X9/M1.g", "block has no instance 'X9'"),
    ] {
        let refused = before(path).expect_err(path);
        assert!(refused.contains(words), "{path}: {refused}");
        assert!(
            refused.starts_with(&format!("reading '{path}'")),
            "{refused}"
        );
    }
    // Where the side isn't judged, either is read.
    let package = testbench(schematic().modules);
    assert_eq!(
        unplaced(reading_with(&package, |_| None, "DUT/D1.a", |_| Ok(None))),
        Ok(Reading {
            terms: terms(&[(None, 1.0)]),
            mean: String::new(),
        })
    );
}

/// An X card of `cell` on `nets`.
fn card_of(name: &str, cell: &str, nets: &[&str]) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(CardDevice {
            cell: cell.to_string(),
            nets: nets.iter().map(|net| (*net).to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The block extracted: M1's fingers X1 and X2, X2's drain and source
/// swapped and its gate on the port `g`; M2's X3; MD's X4 and X5; MX's X6;
/// R1's card, its ends the other way round; C1's and C2's, of one key;
/// D1's; MG's X11, its drain and its gate on two pieces of `g`.
fn extracted() -> Module {
    Module {
        name: "block_extracted".to_string(),
        ports: ports(&PORTS),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                card_of("X1", "nfet", &["d1.t1", "g.t1", "vss", "vss"]),
                card_of("X2", "nfet", &["vss", "g", "d1.t2", "vss"]),
                card_of("X3", "nfet", &["d2", "g.t5", "vss", "vss"]),
                card_of("X4", "nfet", &["mid.t3", "g.t6", "mid.t4", "vss"]),
                card_of("X5", "nfet", &["mid.t5", "g.t7", "mid.t6", "vss"]),
                card_of("X6", "nfet", &["mid", "d2", "vss", "vss"]),
                card_of("X7", "res", &["mid.t7", "d1.t3", "vss"]),
                card_of("X8", "cap", &["mid", "vss"]),
                card_of("X9", "cap", &["mid.t8", "vss"]),
                card_of("X10", "ndiode", &["vss", "d2.t1"]),
                card_of("X11", "nfet", &["g.t8", "g.t9", "vss", "vss"]),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn point(nodes: &[(&str, f64)], unbound: &str) -> compile::PinPoint {
    compile::PinPoint {
        x_nm: 1500,
        y_nm: -250,
        nodes: nodes
            .iter()
            .map(|(node, weight)| compile::NodeWeight {
                node: (*node).to_string(),
                weight: *weight,
                ..Default::default()
            })
            .collect(),
        unbound: unbound.to_string(),
        ..Default::default()
    }
}

fn pin(name: &str, points: Vec<compile::PinPoint>) -> compile::PlacedPin {
    compile::PlacedPin {
        instance: "X1".to_string(),
        pin: name.to_string(),
        points,
        ..Default::default()
    }
}

fn pool(devices: &[&str], cards: &[&str]) -> compile::Pool {
    compile::Pool {
        devices: devices.iter().map(|d| (*d).to_string()).collect(),
        cards: cards.iter().map(|c| (*c).to_string()).collect(),
        key: "its key".to_string(),
        ..Default::default()
    }
}

/// The extracted block's annotations: its schematic, its fingers' places,
/// its pools and X1's pins' points, `p`'s two, the second on `mid`, `r`'s
/// on the ground's port and a piece of its wiring, and `q`'s unbound.
fn annotated() -> compile::Annotated {
    let places = [
        ("X1", "M1"),
        ("X2", "M1"),
        ("X3", "M2"),
        ("X4", "MD"),
        ("X5", "MD"),
        ("X6", "X1/MX"),
        ("X11", "MG"),
    ];
    compile::Annotated {
        module: "block_extracted".to_string(),
        schematic: MessageField::some(schematic()),
        places: MessageField::some(compile::Places {
            places: places
                .iter()
                .map(|(card, device)| compile::Place {
                    device: (*device).to_string(),
                    instance: (*card).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        pools: vec![
            pool(&["C1", "C2"], &["X8", "X9"]),
            pool(&["D1"], &["X10"]),
            pool(&["R1"], &["X7"]),
        ],
        pins: vec![
            pin(
                "p",
                vec![
                    point(&[("mid.t1", 0.25), ("mid.t2", 0.75)], ""),
                    point(&[("mid", 1.0)], ""),
                ],
            ),
            pin("q", vec![point(&[], "the shape is on no conductor of d2")]),
            pin("r", vec![point(&[("vss", 0.5), ("vss.t1", 0.5)], "")]),
        ],
        ..Default::default()
    }
}

fn after(path: &str) -> Result<Reading, String> {
    unplaced(after_placed(path))
}

fn after_placed(path: &str) -> Result<Reading, String> {
    let package = testbench(vec![extracted()]);
    let own = annotated();
    reading_with(
        &package,
        |module| {
            (module == "block_extracted")
                .then(|| Records::of(&own))
                .flatten()
        },
        path,
        cathode,
    )
}

/// The occurrences of `found`'s terms, each its unit and its position.
fn occurrences(found: Result<Reading, String>) -> Vec<Option<(Vec<String>, Unit, usize)>> {
    (found.expect("read").terms.into_iter())
        .map(|term| {
            term.occurrence
                .map(|found| (found.inside, found.unit, found.position))
        })
        .collect()
}

#[test]
fn each_term_says_which_occurrence_of_its_terminal_it_reads() {
    let dut = vec!["DUT".to_string()];
    let device = |name: &str, terminal: &str| Unit::Device {
        name: name.to_string(),
        terminal: terminal.to_string(),
    };
    // Before layout, the device's terminal, by its position among the
    // device's terminals in a card's order.
    assert_eq!(
        occurrences(before_placed("DUT/M1.g")),
        [Some((dut.clone(), device("M1", "g"), 1))]
    );
    assert_eq!(
        occurrences(before_placed("DUT/X1/MX.g")),
        [Some((
            vec!["DUT".to_string(), "X1".to_string()],
            device("MX", "g"),
            1
        ))]
    );
    // An instance's port is no terminal's occurrence.
    assert_eq!(occurrences(before_placed("DUT/X1.p")), [None]);
    // After layout, each finger's card and its pin: X2's drain is its third
    // pin, as the finger is swapped.
    assert_eq!(
        occurrences(after_placed("DUT/M1.g")),
        [
            Some((dut.clone(), Unit::Card(0), 1)),
            Some((dut.clone(), Unit::Card(1), 1))
        ]
    );
    assert_eq!(
        occurrences(after_placed("DUT/M1.d")),
        [
            Some((dut.clone(), Unit::Card(0), 0)),
            Some((dut.clone(), Unit::Card(1), 2))
        ]
    );
    // A passive's card's pin, a resistor's end by its net, either way
    // round: R1's `a` is its card's second pin.
    assert_eq!(
        occurrences(after_placed("DUT/R1.a")),
        [Some((dut, Unit::Card(6), 1))]
    );
}

#[test]
fn after_layout_a_mosfets_terminal_reads_the_mean_of_its_fingers() {
    // X2's gate is on the port, the testbench's `g`.
    assert_eq!(
        after("DUT/M1.g"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "g.t1"), 0.5), (node(&[], "g"), 0.5)]),
            mean: "mean of 2 fingers".to_string(),
        })
    );
    // A drain by its net, X2's swapped.
    assert_eq!(
        after("DUT/M1.d"),
        Ok(Reading {
            terms: terms(&[
                (node(&["DUT"], "d1.t1"), 0.5),
                (node(&["DUT"], "d1.t2"), 0.5)
            ]),
            mean: "mean of 2 fingers".to_string(),
        })
    );
    // Sources on the ground's port, each 0 V with its weight.
    assert_eq!(
        after("DUT/M1.s"),
        Ok(Reading {
            terms: terms(&[(None, 0.5), (None, 0.5)]),
            mean: "mean of 2 fingers".to_string(),
        })
    );
    assert_eq!(
        after("DUT/M2.g"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "g.t5"), 1.0)]),
            mean: "its finger".to_string(),
        })
    );
    // A finger inside an instance of the block's schematic.
    assert_eq!(
        after("DUT/X1/MX.g"),
        Ok(Reading {
            terms: terms(&[(node(&[], "d2"), 1.0)]),
            mean: "its finger".to_string(),
        })
    );
}

#[test]
fn a_drain_and_a_source_on_one_net_read_both_channel_pins_and_a_gate_its_own() {
    let both = Reading {
        terms: terms(&[
            (node(&["DUT"], "mid.t3"), 0.25),
            (node(&["DUT"], "mid.t4"), 0.25),
            (node(&["DUT"], "mid.t5"), 0.25),
            (node(&["DUT"], "mid.t6"), 0.25),
        ]),
        mean: "mean of both channel pins of 2 fingers".to_string(),
    };
    assert_eq!(after("DUT/MD.d"), Ok(both.clone()));
    assert_eq!(after("DUT/MD.s"), Ok(both));
    assert_eq!(
        after("DUT/MD.g"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "g.t6"), 0.5), (node(&["DUT"], "g.t7"), 0.5)]),
            mean: "mean of 2 fingers".to_string(),
        })
    );
}

#[test]
fn a_passive_alone_of_its_key_reads_its_card_and_one_that_shares_it_is_refused() {
    // R1's card has its ends the other way round.
    assert_eq!(
        after("DUT/R1.a"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "d1.t3"), 1.0)]),
            mean: "its unit".to_string(),
        })
    );
    assert_eq!(
        after("DUT/R1.b"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "mid.t7"), 1.0)]),
            mean: "its unit".to_string(),
        })
    );
    assert_eq!(
        after("DUT/D1.c"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "d2.t1"), 1.0)]),
            mean: "its unit".to_string(),
        })
    );
    let refused = after("DUT/C1.a").unwrap_err();
    assert!(
        refused.contains("C1 shares its key, its key, with C2"),
        "{refused}"
    );
    let refused = after("DUT/D1.a").unwrap_err();
    assert!(refused.contains("an N+ diode's anode"), "{refused}");
    let refused = after("DUT/M1.b").unwrap_err();
    assert!(refused.contains("a MOSFET's body"), "{refused}");
}

/// A reading after layout of `path` where the pool of C1 and C2 gives its
/// cards, X8 and X9, the devices `placed` by their places.
fn placed_after(path: &str, placed: &[&str]) -> Result<Reading, String> {
    let package = testbench(vec![extracted()]);
    let mut own = annotated();
    own.pools[0].placed = placed.iter().map(|device| (*device).to_string()).collect();
    unplaced(reading_with(
        &package,
        |module| {
            (module == "block_extracted")
                .then(|| Records::of(&own))
                .flatten()
        },
        path,
        cathode,
    ))
}

#[test]
fn a_passive_that_shares_its_key_reads_the_cards_that_its_places_give_it() {
    // X8 stands in C2's plate, X9 in C1's.
    assert_eq!(
        placed_after("DUT/C1.a", &["C2", "C1"]),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "mid.t8"), 1.0)]),
            mean: "its unit".to_string(),
        })
    );
    assert_eq!(
        placed_after("DUT/C2.a", &["C2", "C1"]),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "mid"), 1.0)]),
            mean: "its unit".to_string(),
        })
    );
    // A card of the pool with no device by its place, named.
    let refused = placed_after("DUT/C2.a", &["C2", ""]).unwrap_err();
    assert!(
        refused.contains(
            "C2 shares its key, its key, with C1, and the extraction's card X9 of the key has no \
             device by its place"
        ),
        "{refused}"
    );
    // A device whose places give it other than its units.
    let refused = placed_after("DUT/C1.a", &["C2", "C2"]).unwrap_err();
    assert!(
        refused.contains("C1 has 1 unit in the schematic, and 0 of its key's cards"),
        "{refused}"
    );
}

#[test]
fn an_instances_pin_reads_the_mean_of_its_points_weighted_nodes() {
    assert_eq!(
        after("DUT/X1.p"),
        Ok(Reading {
            terms: terms(&[
                (node(&["DUT"], "mid.t1"), 0.125),
                (node(&["DUT"], "mid.t2"), 0.375),
                (node(&["DUT"], "mid"), 0.5),
            ]),
            mean: "mean of 2 points".to_string(),
        })
    );
    // The ground's share reads 0 V and keeps its weight.
    assert_eq!(
        after("DUT/X1.r"),
        Ok(Reading {
            terms: terms(&[(None, 0.5), (node(&["DUT"], "vss.t1"), 0.5)]),
            mean: "its point".to_string(),
        })
    );
    let refused = after("DUT/X1.q").unwrap_err();
    assert!(
        refused.contains(
            "point 1 of X1's port q, of its shape 1 at (1500, -250) nm, is unbound: the shape is \
             on no conductor of d2"
        ),
        "{refused}"
    );
}

#[test]
fn a_reading_after_layout_refuses_what_its_records_lack() {
    let package = testbench(vec![extracted()]);
    let mut own = annotated();
    own.places = MessageField::none();
    own.pools.clear();
    own.pins.clear();
    let read = |path: &str| {
        reading_with(
            &package,
            |module| {
                (module == "block_extracted")
                    .then(|| Records::of(&own))
                    .flatten()
            },
            path,
            cathode,
        )
    };
    for (path, words) in [
        ("DUT/M1.g", "carries no places of its fingers"),
        ("DUT/R1.a", "keys no card of R1"),
        ("DUT/X1.p", "records no point of X1's port p"),
    ] {
        let refused = read(path).expect_err(path);
        assert!(refused.contains(words), "{path}: {refused}");
    }
    // A pool whose cards aren't its device's units.
    let mut short = annotated();
    short.pools[2].cards.push("X8".to_string());
    let refused = reading_with(
        &package,
        |module| {
            (module == "block_extracted")
                .then(|| Records::of(&short))
                .flatten()
        },
        "DUT/R1.a",
        cathode,
    )
    .unwrap_err();
    assert!(
        refused.contains("R1 has 1 unit in the schematic, and the extraction has 2 cards"),
        "{refused}"
    );
}

#[test]
fn a_diode_connected_devices_gate_and_drain_are_two_readings() {
    // Before layout both are the net that they share.
    let net = Reading {
        terms: terms(&[(node(&[], "g"), 1.0)]),
        mean: String::new(),
    };
    assert_eq!(before("DUT/MG.g"), Ok(net.clone()));
    assert_eq!(before("DUT/MG.d"), Ok(net));
    // After layout, a gate by its position and a drain by its net, at two
    // nodes.
    assert_eq!(
        after("DUT/MG.g"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "g.t9"), 1.0)]),
            mean: "its finger".to_string(),
        })
    );
    assert_eq!(
        after("DUT/MG.d"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "g.t8"), 1.0)]),
            mean: "its finger".to_string(),
        })
    );
}

/// Whether a path names a terminal or a port of the schematic, before layout
/// and through an extracted block's schematic after it: a device's terminal,
/// a body's too, which the reading then refuses, and an instance's port; not
/// a part that the module lacks, a pin that the part lacks, a leaf of no
/// dot, nor a path outside an instance.
#[test]
fn a_path_names_a_terminal_or_a_pin_of_the_schematic_or_none() {
    let written = testbench(schematic().modules);
    let laid_out = testbench(vec![extracted()]);
    let own = annotated();
    let records = |module: &str| {
        (module == "block_extracted")
            .then(|| Records::of(&own))
            .flatten()
    };
    for path in [
        "DUT/M1.g",
        "DUT/M1.b",
        "DUT/R1.body",
        "DUT/D1.a",
        "DUT/X1.q",
    ] {
        assert!(
            super::connection_at(&written, |_| None, path).is_some(),
            "{path}"
        );
        assert!(
            super::connection_at(&laid_out, records, path).is_some(),
            "{path}"
        );
    }
    for path in [
        "DUT/M9.g",
        "DUT/M1.q",
        "DUT/X1.zz",
        "DUT/X9/M1.g",
        "DUT/mid",
        "DUT/mid.t3",
        "DUT/X1/MX.zz",
        "M1.g",
    ] {
        assert!(
            super::connection_at(&written, |_| None, path).is_none(),
            "{path}"
        );
        assert!(
            super::connection_at(&laid_out, records, path).is_none(),
            "{path}"
        );
    }
    // A terminal inside a placed block's module.
    assert!(super::connection_at(&written, |_| None, "DUT/X1/MX.g").is_some());
    // A module of cards without its records names none.
    assert!(super::connection_at(&laid_out, |_| None, "DUT/M1.g").is_none());
}

/// A block's schematic classifies a path inside it by its element, whatever
/// the element's name: a device's terminal, a body's too, and an instance's
/// port, at any depth; not a net, an extracted block's node of a connection's form,
/// a part that the module lacks, nor a path of no instance.
#[test]
fn a_blocks_schematic_tells_its_terminals_and_pins_from_its_nets() {
    let pins = super::PinsInside::new(&schematic());
    for path in [
        "DUT/M1.g",
        "XDUT/M1.b",
        "DUT/D1.a",
        "DUT/X1.q",
        "DUT/X1/MX.g",
    ] {
        assert!(pins.names(path), "{path}");
    }
    for path in [
        "DUT/mid",
        "DUT/XX1.mid",
        "DUT/M9.g",
        "DUT/X1.zz",
        "DUT/X1/p",
        "M1.g",
    ] {
        assert!(!pins.names(path), "{path}");
    }
}

/// A PDK diode's side that is read, its diffusion's, by its class's
/// junction: an N+ diode's cathode and a P+ diode's anode; a cell of no
/// class, or of a class of no junction, is refused.
#[test]
fn a_diodes_side_is_its_classs_junctions() {
    use pdk_rust_proto::ledare::{DiodeClass, Pdk, diode_class};
    let class = |cell: &str, junction: diode_class::Junction| DiodeClass {
        cell: cell.to_string(),
        junction: junction.into(),
        ..Default::default()
    };
    let pdk = Pdk {
        name: "process".to_string(),
        diode_classes: vec![
            class("ndiode", diode_class::Junction::N_IN_SUBSTRATE),
            class("pdiode", diode_class::Junction::P_IN_NWELL),
            class("unstated", diode_class::Junction::JUNCTION_UNSPECIFIED),
        ],
        ..Default::default()
    };
    assert_eq!(
        super::diode_side(&pdk, "ndiode"),
        Ok(Some(DiodeSide::Cathode))
    );
    assert_eq!(
        super::diode_side(&pdk, "pdiode"),
        Ok(Some(DiodeSide::Anode))
    );
    assert_eq!(
        super::diode_side(&pdk, "zener"),
        Err(
            "process has no diode class of the cell zener, whose junction says which side is \
             its diffusion"
                .to_string()
        )
    );
    assert_eq!(
        super::diode_side(&pdk, "unstated"),
        Err(
            "process's diode class of the cell unstated states no junction, which says which \
             side is its diffusion"
                .to_string()
        )
    );
}

/// A block that places X1, of `middle`, which places Y1, of `inner`: Y1's
/// pin `q` on middle's own net `n`, a pin at two levels; and X1's pin `c` on
/// the block's net `open`, which nothing else of the block connects, a pin
/// left open (proposals/done/names_and_terminals.md, "An instance's port"). No
/// shipped fixture places a block in a block or leaves a placed block's pin
/// open, so these are held here.
fn nested_schematic() -> Package {
    Package {
        modules: vec![
            netlist(
                "outer",
                &PORTS,
                &["d1", "d2", "g", "open", "vss"],
                vec![mosfet("M1", "d1", "g", "vss")],
                vec![instance(
                    "X1",
                    "middle",
                    &[("a", "d1"), ("c", "open"), ("vss", "vss")],
                )],
            ),
            netlist(
                "middle",
                &["a", "c", "vss"],
                &["a", "c", "n", "vss"],
                vec![mosfet("MN", "n", "a", "vss")],
                vec![instance(
                    "Y1",
                    "inner",
                    &[("p", "a"), ("q", "n"), ("r", "vss")],
                )],
            ),
            netlist(
                "inner",
                &["p", "q", "r"],
                &["p", "q", "r"],
                vec![mosfet("MI", "q", "p", "r")],
                Vec::new(),
            ),
        ],
        top: "outer".to_string(),
        ..Default::default()
    }
}

/// A placed block's pin's record of `instance`, by its path in the block.
fn placed_pin(instance: &str, name: &str, points: Vec<compile::PinPoint>) -> compile::PlacedPin {
    compile::PlacedPin {
        instance: instance.to_string(),
        pin: name.to_string(),
        points,
        ..Default::default()
    }
}

#[test]
fn a_pin_at_two_levels_and_one_left_open_read_their_nets_and_their_points() {
    // Before layout, each the net that it is on: Y1's q middle's net n,
    // inside X1, and X1's c the block's net that nothing else connects.
    let written = testbench(nested_schematic().modules);
    let before = |path: &str| reading_with(&written, |_| None, path, cathode);
    assert_eq!(
        before("DUT/X1/Y1.q"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT", "X1"], "n"), 1.0)]),
            mean: String::new(),
        })
    );
    assert_eq!(
        before("DUT/X1.c"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "open"), 1.0)]),
            mean: String::new(),
        })
    );
    // After layout, each its points' weighted nodes, as the extraction
    // records them by the pin's instance path in the block, `X1/Y1`.
    let cards = Module {
        name: "outer_extracted".to_string(),
        ports: ports(&PORTS),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                card_of("X1", "nfet", &["d1", "g", "vss", "vss"]),
                card_of("X2", "nfet", &["XX1.n", "d1", "vss", "vss"]),
                card_of("X3", "nfet", &["XX1.n.t1", "d1.t1", "vss", "vss"]),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let annotated = compile::Annotated {
        module: "outer_extracted".to_string(),
        schematic: MessageField::some(nested_schematic()),
        pins: vec![
            placed_pin(
                "X1/Y1",
                "q",
                vec![
                    point(&[("XX1.n.t1", 1.0)], ""),
                    point(&[("XX1.n", 0.5), ("XX1.n.t1", 0.5)], ""),
                ],
            ),
            placed_pin("X1", "c", vec![point(&[("open", 1.0)], "")]),
        ],
        ..Default::default()
    };
    let laid_out = testbench(vec![cards]);
    let after = |path: &str| {
        reading_with(
            &laid_out,
            |module| {
                (module == "outer_extracted")
                    .then(|| Records::of(&annotated))
                    .flatten()
            },
            path,
            cathode,
        )
    };
    assert_eq!(
        after("DUT/X1/Y1.q"),
        Ok(Reading {
            terms: terms(&[
                (node(&["DUT"], "XX1.n.t1"), 0.5),
                (node(&["DUT"], "XX1.n"), 0.25),
                (node(&["DUT"], "XX1.n.t1"), 0.25),
            ]),
            mean: "mean of 2 points".to_string(),
        })
    );
    assert_eq!(
        after("DUT/X1.c"),
        Ok(Reading {
            terms: terms(&[(node(&["DUT"], "open"), 1.0)]),
            mean: "its point".to_string(),
        })
    );
}
