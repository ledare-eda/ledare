// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, ExternalGds, Geometry, Library, Pin, Placement, Rect as ProtoRect, Shape,
    cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkDiode,
    PdkResistor, Polarity as ProtoPolarity, Port, cards, device, module,
};
use extraction_rust_proto::ledare::{Extraction, extraction};
use geometry::Rect;
use pdk_rust_proto::ledare::{CapacitorClass, Pdk, ResistorClass};
use simulator_facts_rust_proto::ledare::SimulatorFacts;

use super::*;

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn pin(net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Pin {
    Pin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn tree_of(top: &str, cells: Vec<CellMessage>) -> Tree {
    let lib = Library {
        cells,
        top: top.to_string(),
        pdk: "test_pdk".to_string(),
        ..Default::default()
    };
    Tree::read(lib.encode_to_vec()).expect("valid library")
}

/// Draws a single vertical-gate finger at `(x, y)` with channel width `w`
/// (along y) and length `l` (along x), drain diffusion left and source right.
#[allow(clippy::too_many_arguments)]
fn finger_shapes(
    x: i64,
    y: i64,
    w: i64,
    l: i64,
    d: &str,
    g: &str,
    s: &str,
    pmos: bool,
) -> Vec<Shape> {
    let mut out = vec![
        shape("diff", d, x - 500, y, x, y + w),
        shape("diff", "", x, y, x + l, y + w),
        shape("diff", s, x + l, y, x + l + 500, y + w),
        shape("poly", g, x, y - 300, x + l, y + w + 300),
        shape(
            if pmos { "pplus" } else { "nplus" },
            "",
            x - 700,
            y - 500,
            x + l + 700,
            y + w + 500,
        ),
    ];
    if pmos {
        out.push(shape(
            "nwell",
            "",
            x - 1000,
            y - 800,
            x + l + 1000,
            y + w + 800,
        ));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn mosfet_device(
    name: &str,
    cell: &str,
    polarity: ProtoPolarity,
    d: &str,
    g: &str,
    s: &str,
    b: &str,
    w: i64,
    l: i64,
    fingers: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: cell.to_string(),
            device_class: "core".to_string(),
            polarity: EnumValue::Known(polarity),
            finger_width_nm: w,
            length_nm: l,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn cap_device(
    name: &str,
    cell: &str,
    a: &str,
    b: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: cell.to_string(),
            device_class: "mim".to_string(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn res_device(
    name: &str,
    cell: &str,
    a: &str,
    b: &str,
    body: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            cell: cell.to_string(),
            device_class: "poly".to_string(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn diode_device(name: &str, cell: &str, a: &str, c: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: a.to_string(),
            c: c.to_string(),
            cell: cell.to_string(),
            device_class: "ndiode".to_string(),
            width_nm: 1000,
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn device_card(name: &str, cell: &str, nets: &[&str]) -> cards::Card {
    cards::Card {
        name: name.to_string(),
        element: Some(cards::card::Element::Device(Box::new(cards::Device {
            cell: cell.to_string(),
            nets: nets.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor_parasitic_card(name: &str, a: &str, b: &str, value: &str) -> cards::Card {
    cards::Card {
        name: name.to_string(),
        element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
            nets: vec![a.to_string(), b.to_string()],
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn netlist_module(
    name: &str,
    ports: &[&str],
    nets: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
) -> Module {
    Module {
        name: name.to_string(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: (*p).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| (*n).to_string()).collect(),
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn test_pdk() -> Pdk {
    Pdk {
        name: "test_pdk".to_string(),
        resistor_classes: vec![ResistorClass {
            name: "poly".to_string(),
            cell: "res_poly".to_string(),
            ..Default::default()
        }],
        capacitor_classes: vec![CapacitorClass {
            name: "mim".to_string(),
            cell: "cap_mim".to_string(),
            extracted_cell: "cap_mim_ext".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn test_facts(cells: &[&str]) -> SimulatorFacts {
    SimulatorFacts {
        mismatch_cells: cells.iter().map(|c| (*c).to_string()).collect(),
        ..Default::default()
    }
}

/// An inverter cell with one NMOS finger (`MN`), one PMOS finger (`MP`), and
/// one NMOS dummy (`dummy1`).
fn inverter_fixture() -> (Tree, Package) {
    let mut shapes = finger_shapes(1000, 0, 1000, 500, "y", "a", "vss", false);
    shapes.extend(finger_shapes(1000, 3000, 2000, 500, "y", "a", "vdd", true));
    shapes.extend(finger_shapes(
        4000, 0, 1000, 500, "vss", "vss", "vss", false,
    ));

    let dummy = mosfet_device(
        "dummy1",
        "nfet",
        ProtoPolarity::NMOS,
        "vss",
        "vss",
        "vss",
        "vss",
        1000,
        500,
        1,
    );
    let tree = tree_of(
        "inv",
        vec![CellMessage {
            name: "inv".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                dummies: vec![dummy],
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let package = Package {
        top: "inv".to_string(),
        modules: vec![netlist_module(
            "inv",
            &["a", "y", "vdd", "vss"],
            &["a", "vdd", "vss", "y"],
            vec![
                mosfet_device(
                    "MN",
                    "nfet",
                    ProtoPolarity::NMOS,
                    "y",
                    "a",
                    "vss",
                    "vss",
                    1000,
                    500,
                    1,
                ),
                mosfet_device(
                    "MP",
                    "pfet",
                    ProtoPolarity::PMOS,
                    "y",
                    "a",
                    "vdd",
                    "vdd",
                    2000,
                    500,
                    1,
                ),
            ],
            vec![],
        )],
        ..Default::default()
    };
    (tree, package)
}

#[test]
fn bbox_covers_shapes_pins_placed_and_external_cells() {
    let ext_child = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            pins: vec![pin("p", "m1", 0, 0, 100, 200)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 10, 20, 50, 60)],
            pins: vec![pin("a", "m1", -100, 0, 0, 30)],
            placements: vec![
                // Rotated 90 deg CCW: (0,0)-(100,200) -> (-200,0)-(0,100), then shifted +(500, 1000).
                Placement {
                    name: "X1".to_string(),
                    cell: "ext".to_string(),
                    x: 500,
                    y: 1000,
                    rotation: 90,
                    mirror: false,
                    ..Default::default()
                },
                // Same child placed again (tests DAG memoization).
                Placement {
                    name: "X2".to_string(),
                    cell: "ext".to_string(),
                    x: 1000,
                    y: -500,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("top", vec![top, ext_child]);
    assert_eq!(bbox(&tree), Ok(Rect::new(-100, -500, 1100, 1100)));
}

#[test]
fn bbox_refuses_empty_top_and_empty_child_and_overflow() {
    let empty_top = tree_of(
        "empty",
        vec![CellMessage {
            name: "empty".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
    );
    assert_eq!(bbox(&empty_top), Err(BboxError::Empty("empty".to_string())));
    assert_eq!(bbox(&empty_top).unwrap_err().to_string(), "empty is empty");

    let empty_child = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::default())),
        ..Default::default()
    };
    let parent = CellMessage {
        name: "parent".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 0, 0, 10, 10)],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("parent", vec![parent, empty_child]);
    assert_eq!(bbox(&tree), Err(BboxError::Empty("leaf".to_string())));

    let big_child = CellMessage {
        name: "big".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 0, 0, i64::MAX, 10)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let overflow_parent = CellMessage {
        name: "parent".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "big".to_string(),
                x: 1,
                y: 0,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let overflow_tree = tree_of("parent", vec![overflow_parent, big_child]);
    assert_eq!(bbox(&overflow_tree), Err(BboxError::Overflow));
}

#[test]
fn drawn_places_nmos_pmos_and_skips_dummies() {
    let (tree, package) = inverter_fixture();
    let box_ = bbox(&tree).unwrap();
    let found = drawn(&tree, &package).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].device, "MN");
    assert_eq!(found[0].polarity, Polarity::Nmos);
    assert_eq!(found[0].instance, "");
    assert_eq!(
        found[0].x.to_bits(),
        python_format::true_divide_wide(1000 + 1500 - i128::from(box_.x0) - i128::from(box_.x1), 2)
            .to_bits()
    );
    assert_eq!(
        found[0].y.to_bits(),
        python_format::true_divide_wide(1000 - i128::from(box_.y0) - i128::from(box_.y1), 2)
            .to_bits()
    );
    assert_eq!(found[1].device, "MP");
    assert_eq!(found[1].polarity, Polarity::Pmos);

    let proto = places_proto(&found);
    assert_eq!(proto.places.len(), 2);
    assert_eq!(proto.places[0].polarity, "nmos");
    assert_eq!(proto.places[1].polarity, "pmos");
    assert_eq!(proto.places[0].x.value, Some(found[0].x));
    assert_eq!(proto.places[0].x.unit.as_deref(), Some("nm"));
}

#[test]
fn drawn_empty_cell_with_no_mosfets_succeeds() {
    let tree = tree_of(
        "empty",
        vec![CellMessage {
            name: "empty".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
    );
    let package = Package {
        top: "empty".to_string(),
        modules: vec![netlist_module("empty", &[], &[], vec![], vec![])],
        ..Default::default()
    };
    assert_eq!(drawn(&tree, &package), Ok(vec![]));
}

#[test]
fn extracted_matches_fingers_dummies_boundaries_and_refusals() {
    let (tree, package) = inverter_fixture();
    let cards = Cards {
        cards: vec![
            device_card("X0", "nfet", &["y.t0", "a.t0", "vss.t0", "vss.t1"]),
            device_card("X1", "pfet", &["vdd.t0", "a.t1", "y.t1", "vdd.t1"]),
            device_card("X2", "nfet", &["vss.t2", "vss.t3", "vss.t4", "vss.t5"]),
            resistor_parasitic_card("R0", "y.t0", "y", "10"),
        ],
        ..Default::default()
    };
    // Exact half-open bounds: (x0, y0) and (x1 - 1, y1 - 1) are inside.
    let points = BTreeMap::from([
        ("X0".to_string(), (1000, 0)),
        ("X1".to_string(), (1499, 4999)),
        ("X2".to_string(), (4499, 999)),
    ]);
    let found = extracted(&cards, &tree, &package, &points).unwrap();
    let expected_drawn = drawn(&tree, &package).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].instance, "X0");
    assert_eq!(found[0].device, "MN");
    assert_eq!(found[0].x.to_bits(), expected_drawn[0].x.to_bits());
    assert_eq!(found[0].y.to_bits(), expected_drawn[0].y.to_bits());
    assert_eq!(found[1].instance, "X1");
    assert_eq!(found[1].device, "MP");
    assert_eq!(found[1].x.to_bits(), expected_drawn[1].x.to_bits());
    assert_eq!(found[1].y.to_bits(), expected_drawn[1].y.to_bits());

    // Upper-exclusive boundary (x1, y0) is outside the channel.
    let boundary_points = BTreeMap::from([
        ("X0".to_string(), (1500, 0)),
        ("X1".to_string(), (1000, 3000)),
        ("X2".to_string(), (4000, 0)),
    ]);
    let err = extracted(&cards, &tree, &package, &boundary_points).unwrap_err();
    assert_eq!(err.kind(), "PlacesError");
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X0 (nfet on y a vss vss) at (1.5, 0) um is in no channel".to_string(),
                "MN's channel at (1, 0)-(1.5, 1) um holds no device".to_string(),
            ][..]
        )
    );

    // Missing point for X2 leaves dummy1's channel holding no device too.
    let missing_point = BTreeMap::from([
        ("X0".to_string(), (1000, 0)),
        ("X1".to_string(), (1000, 3000)),
    ]);
    let err = extracted(&cards, &tree, &package, &missing_point).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X2 (nfet on vss vss vss vss): the netlist has no point of it".to_string(),
                "dummy1's channel at (4, 0)-(4.5, 1) um holds no device".to_string(),
            ][..]
        )
    );

    // Two devices in one channel.
    let two_in_one = BTreeMap::from([
        ("X0".to_string(), (1000, 0)),
        ("X1".to_string(), (1000, 3000)),
        ("X2".to_string(), (1005, 5)),
    ]);
    let err = extracted(&cards, &tree, &package, &two_in_one).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X2 and X0 are both in MN's channel at (1, 0)-(1.5, 1) um".to_string(),
                "dummy1's channel at (4, 0)-(4.5, 1) um holds no device".to_string(),
            ][..]
        )
    );

    // Device in dummy's channel with wrong nets.
    let swapped_dummy = BTreeMap::from([
        ("X0".to_string(), (4000, 0)),
        ("X1".to_string(), (1000, 3000)),
        ("X2".to_string(), (1000, 0)),
    ]);
    let err = extracted(&cards, &tree, &package, &swapped_dummy).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X0 (nfet on y a vss vss) is in the channel of dummy1 (nfet on vss vss vss vss) \
                 at (4, 0)-(4.5, 1) um"
                    .to_string(),
                "X2 (nfet on vss vss vss vss) is in the channel of MN (nfet on y a vss vss) at \
                 (1, 0)-(1.5, 1) um"
                    .to_string(),
            ][..]
        )
    );
}

#[test]
fn extracted_refuses_device_in_two_overlapping_channels() {
    let child_cell = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: finger_shapes(0, 0, 1000, 500, "d", "g", "s", false),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![
                Placement {
                    name: "U1".to_string(),
                    cell: "leaf".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                },
                // Overlaps U1's channel (0,0)-(500,1000) on (200,0)-(500,1000).
                Placement {
                    name: "U2".to_string(),
                    cell: "leaf".to_string(),
                    x: 200,
                    y: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("top", vec![top_cell, child_cell]);
    let leaf_mod = netlist_module(
        "leaf",
        &["d", "g", "s"],
        &["d", "g", "s"],
        vec![mosfet_device(
            "M1",
            "nfet",
            ProtoPolarity::NMOS,
            "d",
            "g",
            "s",
            "s",
            1000,
            500,
            1,
        )],
        vec![],
    );
    let top_mod = netlist_module(
        "top",
        &["d1", "d2", "g", "s"],
        &["d1", "d2", "g", "s"],
        vec![],
        vec![
            Instance {
                name: "U1".to_string(),
                module: "leaf".to_string(),
                connections: vec![
                    Connection {
                        port: "d".to_string(),
                        net: "d1".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "g".to_string(),
                        net: "g".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "s".to_string(),
                        net: "s".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Instance {
                name: "U2".to_string(),
                module: "leaf".to_string(),
                connections: vec![
                    Connection {
                        port: "d".to_string(),
                        net: "d2".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "g".to_string(),
                        net: "g".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "s".to_string(),
                        net: "s".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
    );
    let package = Package {
        top: "top".to_string(),
        modules: vec![leaf_mod, top_mod],
        ..Default::default()
    };
    let cards = Cards {
        cards: vec![
            device_card("X0", "nfet", &["d1", "g", "s", "s"]),
            device_card("X1", "nfet", &["d2", "g", "s", "s"]),
        ],
        ..Default::default()
    };
    let points = BTreeMap::from([
        ("X0".to_string(), (300, 500)),
        ("X1".to_string(), (600, 500)),
    ]);
    let err = extracted(&cards, &tree, &package, &points).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X0 (nfet on d1 g s s) at (0.3, 0.5) um is in 2 channels".to_string(),
                "U1/M1's channel at (0, 0)-(0.5, 1) um holds no device".to_string(),
            ][..]
        )
    );
}

#[test]
fn units_refuses_unknown_passive_class_and_wrong_terminal_count_and_size_errors() {
    let pdk = test_pdk();
    let facts = test_facts(&["cap_mim", "res_poly"]);

    // 1. Varying diode cell isn't a resistor or capacitor class of the PDK.
    let diode_pkg = Package {
        top: "d_top".to_string(),
        modules: vec![netlist_module(
            "d_top",
            &["a", "c"],
            &["a", "c"],
            vec![diode_device("D1", "my_diode", "a", "c")],
            vec![],
        )],
        ..Default::default()
    };
    let diode_cards = Cards {
        cards: vec![device_card("D0", "my_diode", &["a", "c"])],
        ..Default::default()
    };
    let err = units(
        &diode_cards,
        &diode_pkg,
        &pdk,
        &facts,
        &[],
        &["my_diode".to_string()],
        None,
    )
    .unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "D0 (my_diode on a c): my_diode isn't a resistor or capacitor class of test_pdk"
                    .to_string()
            ][..]
        )
    );

    // 2. Card with wrong terminal count (2 terminals on a cell registered as a resistor class).
    let bad_term_pkg = Package {
        top: "bad_term".to_string(),
        modules: vec![netlist_module(
            "bad_term",
            &["a", "b"],
            &["a", "b"],
            vec![cap_device("C1", "res_poly", "a", "b", 5000, 5000, 1)],
            vec![],
        )],
        ..Default::default()
    };
    let bad_term_cards = Cards {
        cards: vec![device_card("X0", "res_poly", &["a", "b"])],
        ..Default::default()
    };
    let err = units(&bad_term_cards, &bad_term_pkg, &pdk, &facts, &[], &[], None).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X0 (res_poly on a b) has 2 terminals, expected 3".to_string(),
                "C1 has 1 unit in the schematic, but 0 in the extracted netlist (res_poly on a b, \
                 5 by 5 um)"
                    .to_string(),
            ][..]
        )
    );

    // 3. Multiple failing pools preserve schematic insertion order; `_um` formats exact decimals.
    let multi_pkg = Package {
        top: "multi".to_string(),
        modules: vec![netlist_module(
            "multi",
            &["a", "b", "vss"],
            &["a", "b", "vss"],
            vec![
                res_device("R2", "res_poly", "b", "a", "vss", 1050, 5005, 1),
                cap_device("C1", "cap_mim", "a", "b", 5500, 5000, 2),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let err = units(
        &Cards::default(),
        &multi_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&BTreeMap::new()),
    )
    .unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "R2 has 1 unit in the schematic, but 0 in the extracted netlist (res_poly on a b \
                 vss, 1.05 by 5.005 um)"
                    .to_string(),
                "C1 has 2 units in the schematic, but 0 in the extracted netlist (cap_mim on a b, \
                 5.5 by 5 um)"
                    .to_string(),
            ][..]
        )
    );
}

#[test]
fn units_mosfet_tie_breaking_treats_negative_and_positive_zero_as_equal() {
    let (_, package) = inverter_fixture();
    let pdk = test_pdk();
    let facts = test_facts(&["nfet"]);
    let places = vec![
        Place {
            device: "MN".to_string(),
            polarity: Polarity::Nmos,
            x: 0.0,
            y: 0.0,
            instance: "X_first".to_string(),
        },
        Place {
            device: "MN".to_string(),
            polarity: Polarity::Nmos,
            x: -0.0,
            y: -0.0,
            instance: "X_second".to_string(),
        },
    ];
    let found = units(
        &Cards::default(),
        &package,
        &pdk,
        &facts,
        &places,
        &[],
        None,
    )
    .unwrap();
    assert_eq!(
        found,
        vec![
            Unit {
                instance: "X_first".to_string(),
                device: "MN".to_string(),
                index: 0,
                cell: "nfet".to_string(),
            },
            Unit {
                instance: "X_second".to_string(),
                device: "MN".to_string(),
                index: 1,
                cell: "nfet".to_string(),
            },
        ]
    );
}

#[test]
fn attach_checks_order_and_words_match_python() {
    let (tree, package) = inverter_fixture();
    let pdk = test_pdk();
    let facts = test_facts(&["nfet", "pfet"]);

    // Pre-layout: wrong block module checked before wrong cell.
    let other_cell = tree_of(
        "other_cell",
        vec![CellMessage {
            name: "other_cell".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
    );
    let wrong_dut = netlist_module("other_block", &[], &[], vec![], vec![]);
    let err = attach(
        &wrong_dut,
        &other_cell,
        &package,
        &pdk,
        &facts,
        &[],
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind(), "ValueError");
    assert_eq!(
        err.to_string(),
        "other_block isn't the block whose cell this is, inv"
    );

    // Pre-layout: matching block module, wrong cell.
    let ok_dut = &package.modules[0];
    let err = attach(ok_dut, &other_cell, &package, &pdk, &facts, &[], None, None).unwrap_err();
    assert_eq!(err.kind(), "ValueError");
    assert_eq!(
        err.to_string(),
        "the cell is other_cell, not the block's module, inv"
    );

    // Pre-layout: success has places and no units.
    let attached = attach(ok_dut, &tree, &package, &pdk, &facts, &[], None, None).unwrap();
    assert_eq!(attached.places, drawn(&tree, &package).unwrap());
    assert_eq!(attached.units, None);

    // Extracted: cards without points refused BEFORE cell top check.
    let ext_cards = Cards {
        cards: vec![
            device_card("X0", "nfet", &["y", "a", "vss", "vss"]),
            device_card("X1", "pfet", &["y", "a", "vdd", "vdd"]),
            device_card("X2", "nfet", &["vss", "vss", "vss", "vss"]),
        ],
        ..Default::default()
    };
    let ext_dut = Module {
        name: "inv_extracted".to_string(),
        body: Some(module::Body::Cards(Box::new(ext_cards))),
        ..Default::default()
    };
    let err = attach(
        &ext_dut,
        &other_cell,
        &package,
        &pdk,
        &facts,
        &[],
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind(), "PlacesError");
    assert_eq!(
        err.to_string(),
        "inv_extracted: the extracted devices aren't the drawn fingers, one to one:\n  \
         its cards come without their devices' points, which the extraction's typed result gives"
    );

    // Extracted: points present, wrong cell top -> ValueError.
    let points = BTreeMap::from([
        ("X0".to_string(), (1000, 0)),
        ("X1".to_string(), (1000, 3000)),
        ("X2".to_string(), (4000, 0)),
    ]);
    let err = attach(
        &ext_dut,
        &other_cell,
        &package,
        &pdk,
        &facts,
        &[],
        Some(&points),
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind(), "ValueError");
    assert_eq!(
        err.to_string(),
        "the cell is other_cell, not the block's module, inv"
    );

    // Extracted: valid points and cell -> both places and units returned.
    let attached = attach(
        &ext_dut,
        &tree,
        &package,
        &pdk,
        &facts,
        &[],
        Some(&points),
        None,
    )
    .unwrap();
    assert_eq!(attached.places.len(), 2);
    let u = attached.units.expect("extracted attach produces units");
    assert_eq!(u.len(), 2);
    assert_eq!(u[0].instance, "X0");
    assert_eq!(u[0].device, "MN");
    assert_eq!(u[1].instance, "X1");
    assert_eq!(u[1].device, "MP");
}

#[test]
fn points_of_and_sizes_of_read_extraction_proto() {
    let ext = Extraction {
        points: vec![
            extraction::Point {
                device: "X0".to_string(),
                x_nm: 100,
                y_nm: 200,
                ..Default::default()
            },
            extraction::Point {
                device: "X0".to_string(),
                x_nm: 300,
                y_nm: 400,
                ..Default::default()
            },
        ],
        cards: vec![
            extraction::Card {
                name: "X10".to_string(),
                element: Some(extraction::card::Element::Device(Box::new(
                    extraction::Device {
                        cell: "cap_mim_ext".to_string(),
                        size: MessageField::some(extraction::Size {
                            width_nm: 5000,
                            length_nm: 8000,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            extraction::Card {
                name: "X11".to_string(),
                element: Some(extraction::card::Element::Device(Box::new(
                    extraction::Device {
                        cell: "nfet".to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            extraction::Card {
                name: String::new(),
                element: Some(extraction::card::Element::Comment("* comment".to_string())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        points_of(&ext),
        BTreeMap::from([("X0".to_string(), (300, 400))])
    );
    assert_eq!(
        sizes_of(&ext),
        BTreeMap::from([("X10".to_string(), (5000, 8000))])
    );
}

#[test]
fn empty_card_name_matches_python_slice_semantics() {
    let (tree, package) = inverter_fixture();
    let cards = Cards {
        cards: vec![
            device_card("", "nfet", &["y.t0", "a.t0", "vss.t0", "vss.t0"]),
            device_card("X1", "pfet", &["y.t1", "a.t1", "vdd.t1", "vdd.t1"]),
            device_card("X2", "nfet", &["vss.t2", "vss.t2", "vss.t2", "vss.t2"]),
        ],
        ..Default::default()
    };
    let points = BTreeMap::from([
        (String::new(), (1000, 0)),
        ("X1".to_string(), (1000, 3000)),
        ("X2".to_string(), (4000, 0)),
    ]);
    let found = extracted(&cards, &tree, &package, &points).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].instance, "");
    assert_eq!(found[0].device, "MN");
    assert_eq!(found[1].instance, "X1");
    assert_eq!(found[1].device, "MP");
}

#[test]
fn units_refuses_unvalidated_negative_multipliers_without_panicking() {
    let pdk = test_pdk();
    let facts = test_facts(&["cap_mim"]);
    let cards = Cards {
        cards: vec![device_card("X0", "cap_mim_ext", &["top.t0", "bot.t0"])],
        ..Default::default()
    };
    let sizes = BTreeMap::from([("X0".to_string(), (5000, 5000))]);

    // Multipliers (2, -1) sum to 1 matching card: must refuse rather than panic slicing 0..2.
    for (m1, m2) in [(2, -1), (-1, 2)] {
        let package = Package {
            top: "bad_mult".to_string(),
            modules: vec![netlist_module(
                "bad_mult",
                &["top", "bot"],
                &["top", "bot"],
                vec![
                    cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, m1),
                    cap_device("C2", "cap_mim", "top", "bot", 5000, 5000, m2),
                ],
                vec![],
            )],
            ..Default::default()
        };
        let err = units(&cards, &package, &pdk, &facts, &[], &[], Some(&sizes)).unwrap_err();
        assert_eq!(err.kind(), "ValueError");
    }
}
