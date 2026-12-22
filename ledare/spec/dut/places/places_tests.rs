// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, DeviceRect, Geometry, Library, Placement, Rect as ProtoRect, Shape, cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkDiode,
    PdkResistor, Polarity as ProtoPolarity, Port, cards, device, module,
};
use extraction_rust_proto::ledare::{Extraction, extraction};
use pdk_rust_proto::ledare::{CapacitorClass, DiodeClass, Pdk, ResistorClass};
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
fn bbox_error_maps_to_places_error() {
    assert_eq!(
        Error::from(BboxError::Empty("leaf".to_string())),
        Error::EmptyCell("leaf".to_string())
    );
    assert_eq!(Error::from(BboxError::Overflow), Error::Overflow);
}

#[test]
fn drawn_places_nmos_pmos_and_skips_dummies() {
    let (tree, package) = inverter_fixture();
    let box_ = bbox(&tree).unwrap();
    let found = drawn(&tree, &package, &LayoutRules::default()).unwrap();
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
    assert_eq!(drawn(&tree, &package, &LayoutRules::default()), Ok(vec![]));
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
    let found = extracted(&cards, &tree, &package, &LayoutRules::default(), &points).unwrap();
    let expected_drawn = drawn(&tree, &package, &LayoutRules::default()).unwrap();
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
    let err = extracted(
        &cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &boundary_points,
    )
    .unwrap_err();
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
    let err = extracted(
        &cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &missing_point,
    )
    .unwrap_err();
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
    let err = extracted(
        &cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &two_in_one,
    )
    .unwrap_err();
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
    let err = extracted(
        &cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &swapped_dummy,
    )
    .unwrap_err();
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
    let err = extracted(&cards, &tree, &package, &LayoutRules::default(), &points).unwrap_err();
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

/// A row of `count` placements of a leaf of one NMOS finger, `M1`, whose
/// channel is (0, 0)-(500, 1000), every 2 um along x: `Ui`, its drain on
/// `di`, its gate and source shared; with the card `Xi` of each, on its
/// nets.
fn finger_row(count: usize) -> (Tree, Package, Cards) {
    let leaf = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: finger_shapes(0, 0, 1000, 500, "d", "g", "s", false),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: (0..count)
                .map(|at| Placement {
                    name: format!("U{at}"),
                    cell: "leaf".to_string(),
                    x: i64::try_from(at).unwrap() * 2000,
                    y: 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("top", vec![top, leaf]);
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
    let connection = |port: &str, net: String| Connection {
        port: port.to_string(),
        net,
        ..Default::default()
    };
    let drains: Vec<String> = (0..count).map(|at| format!("d{at}")).collect();
    let mut nets: Vec<&str> = drains.iter().map(String::as_str).collect();
    nets.extend(["g", "s"]);
    let mut ports = nets.clone();
    ports.sort_unstable();
    let top_mod = netlist_module(
        "top",
        &ports,
        &ports,
        vec![],
        (0..count)
            .map(|at| Instance {
                name: format!("U{at}"),
                module: "leaf".to_string(),
                connections: vec![
                    connection("d", format!("d{at}")),
                    connection("g", "g".to_string()),
                    connection("s", "s".to_string()),
                ],
                ..Default::default()
            })
            .collect(),
    );
    let package = Package {
        top: "top".to_string(),
        modules: vec![leaf_mod, top_mod],
        ..Default::default()
    };
    let cards = Cards {
        cards: (0..count)
            .map(|at| {
                device_card(
                    &format!("X{at}"),
                    "nfet",
                    &[&format!("d{at}"), "g", "s", "s"],
                )
            })
            .collect(),
        ..Default::default()
    };
    (tree, package, cards)
}

#[test]
fn extracted_finds_each_card_among_many_fingers() {
    // 40 fingers, more than a scan of the lookup's rectangles takes: each
    // card's point, at its channel's lower left corner or its far corner,
    // is in its own finger's channel.
    let (tree, package, cards) = finger_row(40);
    let points: BTreeMap<String, (i64, i64)> = (0..40)
        .map(|at| {
            let x = at * 2000;
            let point = if at % 2 == 0 { (x, 0) } else { (x + 499, 999) };
            (format!("X{at}"), point)
        })
        .collect();
    let found = extracted(&cards, &tree, &package, &LayoutRules::default(), &points).unwrap();
    let mut placed: Vec<(String, String)> = (found.iter())
        .map(|place| (place.instance.clone(), place.device.clone()))
        .collect();
    placed.sort_unstable();
    let mut expected: Vec<(String, String)> = (0..40)
        .map(|at| (format!("X{at}"), format!("U{at}/M1")))
        .collect();
    expected.sort_unstable();
    assert_eq!(placed, expected);

    // A point beside a channel, one on a channel's upper edge, and one in
    // another's channel, which it takes, among as many.
    let mut wrong = points.clone();
    wrong.insert("X3".to_string(), (6500, 0));
    wrong.insert("X5".to_string(), (10_000, 1000));
    wrong.insert("X7".to_string(), (16_000, 500));
    let err = extracted(&cards, &tree, &package, &LayoutRules::default(), &wrong).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X3 (nfet on d3 g s s) at (6.5, 0) um is in no channel".to_string(),
                "X5 (nfet on d5 g s s) at (10, 1) um is in no channel".to_string(),
                "X7 (nfet on d7 g s s) is in the channel of U8/M1 (nfet on d8 g s s) at (16, \
                 0)-(16.5, 1) um"
                    .to_string(),
                "X8 and X7 are both in U8/M1's channel at (16, 0)-(16.5, 1) um".to_string(),
                "U3/M1's channel at (6, 0)-(6.5, 1) um holds no device".to_string(),
                "U5/M1's channel at (10, 0)-(10.5, 1) um holds no device".to_string(),
                "U7/M1's channel at (14, 0)-(14.5, 1) um holds no device".to_string(),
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
    assert_eq!(
        attached.places,
        drawn(&tree, &package, &LayoutRules::default()).unwrap()
    );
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
    let found = extracted(&cards, &tree, &package, &LayoutRules::default(), &points).unwrap();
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

#[test]
fn units_mosfet_ranked_by_y_then_x_independent_of_card_order() {
    let mut shapes = Vec::new();
    // M1 has 4 fingers in two rows (quad-like positions), M2 has 2 fingers.
    for (x, y) in [(1000, 3000), (3000, 0), (1000, 0), (3000, 3000)] {
        shapes.extend(finger_shapes(x, y, 1000, 500, "outn", "inp", "tail", false));
    }
    for (x, y) in [(6000, 3000), (6000, 0)] {
        shapes.extend(finger_shapes(x, y, 1000, 500, "outp", "inn", "tail", false));
    }
    let tree = tree_of(
        "pair",
        vec![CellMessage {
            name: "pair".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let package = Package {
        top: "pair".to_string(),
        modules: vec![netlist_module(
            "pair",
            &["inp", "inn", "outn", "outp", "tail", "vss"],
            &["inp", "inn", "outn", "outp", "tail", "vss"],
            vec![
                mosfet_device(
                    "M1",
                    "nfet",
                    ProtoPolarity::NMOS,
                    "outn",
                    "inp",
                    "tail",
                    "vss",
                    1000,
                    500,
                    4,
                ),
                mosfet_device(
                    "M2",
                    "nfet",
                    ProtoPolarity::NMOS,
                    "outp",
                    "inn",
                    "tail",
                    "vss",
                    1000,
                    500,
                    2,
                ),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let forward_cards = Cards {
        cards: vec![
            device_card("X0", "nfet", &["outn.t0", "inp.t0", "tail.t0", "vss.t0"]),
            device_card("X1", "nfet", &["outn.t1", "inp.t1", "tail.t1", "vss.t1"]),
            device_card("X2", "nfet", &["outn.t2", "inp.t2", "tail.t2", "vss.t2"]),
            device_card("X3", "nfet", &["outn.t3", "inp.t3", "tail.t3", "vss.t3"]),
            device_card("X4", "nfet", &["outp.t0", "inn.t0", "tail.t4", "vss.t4"]),
            device_card("X5", "nfet", &["outp.t1", "inn.t1", "tail.t5", "vss.t5"]),
        ],
        ..Default::default()
    };
    let points = BTreeMap::from([
        ("X0".to_string(), (1000, 3000)),
        ("X1".to_string(), (3000, 0)),
        ("X2".to_string(), (1000, 0)),
        ("X3".to_string(), (3000, 3000)),
        ("X4".to_string(), (6000, 3000)),
        ("X5".to_string(), (6000, 0)),
    ]);
    let pdk = test_pdk();
    let facts = test_facts(&["nfet"]);

    let ext_forward = extracted(
        &forward_cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &points,
    )
    .unwrap();
    let found = units(
        &forward_cards,
        &package,
        &pdk,
        &facts,
        &ext_forward,
        &[],
        None,
    )
    .unwrap();
    assert_eq!(found.len(), 6);
    let m1: Vec<(&str, i32)> = found
        .iter()
        .filter(|u| u.device == "M1")
        .map(|u| (u.instance.as_str(), u.index))
        .collect();
    assert_eq!(m1, vec![("X2", 0), ("X1", 1), ("X0", 2), ("X3", 3)]);
    let m2: Vec<(&str, i32)> = found
        .iter()
        .filter(|u| u.device == "M2")
        .map(|u| (u.instance.as_str(), u.index))
        .collect();
    assert_eq!(m2, vec![("X5", 0), ("X4", 1)]);

    // Reversing card order yields the exact same (instance, device, index) assignment.
    let mut rev_cards = forward_cards.clone();
    rev_cards.cards.reverse();
    let ext_rev = extracted(
        &rev_cards,
        &tree,
        &package,
        &LayoutRules::default(),
        &points,
    )
    .unwrap();
    let again = units(&rev_cards, &package, &pdk, &facts, &ext_rev, &[], None).unwrap();
    assert_eq!(again, found);
}

#[test]
fn units_parallel_capacitors_pooled_by_size_and_plate_order() {
    let pdk = test_pdk();
    let facts = test_facts(&["cap_mim"]);

    // 1. Two same-size capacitors on the same nets are pooled and dealt by device path.
    let same_pkg = Package {
        top: "caps".to_string(),
        modules: vec![netlist_module(
            "caps",
            &["top", "bot"],
            &["top", "bot"],
            vec![
                cap_device("C2", "cap_mim", "top", "bot", 5000, 5000, 1),
                cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let same_cards = Cards {
        cards: vec![
            device_card("X10", "cap_mim_ext", &["top.t1", "bot.t1"]),
            device_card("X11", "cap_mim_ext", &["top.t2", "bot.t2"]),
        ],
        ..Default::default()
    };
    let same_sizes = BTreeMap::from([
        ("X10".to_string(), (5000, 5000)),
        ("X11".to_string(), (5000, 5000)),
    ]);
    let found = units(
        &same_cards,
        &same_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&same_sizes),
    )
    .unwrap();
    // Dealt in sorted path order ("C1" -> X10, "C2" -> X11), emitted in
    // schematic device order (C2 before C1).
    assert_eq!(
        found,
        vec![
            Unit {
                instance: "X11".to_string(),
                device: "C2".to_string(),
                index: 0,
                cell: "cap_mim".to_string(),
            },
            Unit {
                instance: "X10".to_string(),
                device: "C1".to_string(),
                index: 0,
                cell: "cap_mim".to_string(),
            },
        ]
    );

    // 2. Different sizes (5x5, 5x8, 8x5) on the same nets stay in separate pools.
    let sized_pkg = Package {
        top: "sized".to_string(),
        modules: vec![netlist_module(
            "sized",
            &["top", "bot"],
            &["top", "bot"],
            vec![
                cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, 1),
                cap_device("C2", "cap_mim", "top", "bot", 5000, 8000, 1),
                cap_device("C3", "cap_mim", "top", "bot", 8000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let sized_cards = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["top.t0", "bot.t0"]),
            device_card("X1", "cap_mim_ext", &["top.t1", "bot.t1"]),
            device_card("X2", "cap_mim_ext", &["top.t2", "bot.t2"]),
        ],
        ..Default::default()
    };
    let sized_map = BTreeMap::from([
        ("X0".to_string(), (8000, 5000)),
        ("X1".to_string(), (5000, 8000)),
        ("X2".to_string(), (5000, 5000)),
    ]);
    let by_inst: BTreeMap<_, _> = units(
        &sized_cards,
        &sized_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&sized_map),
    )
    .unwrap()
    .into_iter()
    .map(|u| (u.instance, (u.device, u.index)))
    .collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X0".to_string(), ("C3".to_string(), 0)),
            ("X1".to_string(), ("C2".to_string(), 0)),
            ("X2".to_string(), ("C1".to_string(), 0)),
        ])
    );

    // 3. Back-to-back capacitors are distinguished by ordered plates (a, b).
    let b2b_pkg = Package {
        top: "b2b".to_string(),
        modules: vec![netlist_module(
            "b2b",
            &["x", "y"],
            &["x", "y"],
            vec![
                cap_device("C1", "cap_mim", "x", "y", 5000, 5000, 1),
                cap_device("C2", "cap_mim", "y", "x", 5000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let b2b_cards = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["y.t0", "x.t0"]),
            device_card("X1", "cap_mim_ext", &["x.t1", "y.t1"]),
        ],
        ..Default::default()
    };
    let b2b_sizes = BTreeMap::from([
        ("X0".to_string(), (5000, 5000)),
        ("X1".to_string(), (5000, 5000)),
    ]);
    let by_inst: BTreeMap<_, _> = units(
        &b2b_cards,
        &b2b_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&b2b_sizes),
    )
    .unwrap()
    .into_iter()
    .map(|u| (u.instance, (u.device, u.index)))
    .collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X0".to_string(), ("C2".to_string(), 0)),
            ("X1".to_string(), ("C1".to_string(), 0)),
        ])
    );
}

#[test]
fn units_parallel_resistors_end_symmetry_body_cells_and_estimated() {
    let mut pdk = test_pdk();
    pdk.resistor_classes.push(ResistorClass {
        name: "poly_hi".to_string(),
        cell: "res_poly_hi".to_string(),
        ..Default::default()
    });
    let facts = test_facts(&["res_poly"]);

    // 1. Resistors with swapped ends (a, b vs b, a) and same body/size pool together;
    //    different size separates.
    let pkg = Package {
        top: "res".to_string(),
        modules: vec![netlist_module(
            "res",
            &["a", "b", "vss"],
            &["a", "b", "vss"],
            vec![
                res_device("R2", "res_poly", "b", "a", "vss", 1000, 5000, 1),
                res_device("R1", "res_poly", "a", "b", "vss", 1000, 5000, 1),
                res_device("R3", "res_poly", "a", "b", "vss", 1000, 8000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let cards = Cards {
        cards: vec![
            device_card("X0", "res_poly", &["b.t0", "a.t0", "vss.t0"]),
            device_card("X1", "res_poly", &["b.t1", "a.t1", "vss.t1"]),
            device_card("X2", "res_poly", &["a.t2", "b.t2", "vss.t2"]),
        ],
        ..Default::default()
    };
    let sizes = BTreeMap::from([
        ("X0".to_string(), (1000, 8000)),
        ("X1".to_string(), (1000, 5000)),
        ("X2".to_string(), (1000, 5000)),
    ]);
    let by_inst: BTreeMap<_, _> = units(&cards, &pkg, &pdk, &facts, &[], &[], Some(&sizes))
        .unwrap()
        .into_iter()
        .map(|u| (u.instance, (u.device, u.index)))
        .collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X0".to_string(), ("R3".to_string(), 0)),
            ("X1".to_string(), ("R1".to_string(), 0)),
            ("X2".to_string(), ("R2".to_string(), 0)),
        ])
    );

    // 2. Different body nets (vss vs vdd) separate.
    let body_pkg = Package {
        top: "bodies".to_string(),
        modules: vec![netlist_module(
            "bodies",
            &["a", "b", "vss", "vdd"],
            &["a", "b", "vss", "vdd"],
            vec![
                res_device("R1", "res_poly", "a", "b", "vss", 1000, 5000, 1),
                res_device("R2", "res_poly", "a", "b", "vdd", 1000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let body_cards = Cards {
        cards: vec![
            device_card("X0", "res_poly", &["b.t0", "a.t0", "vdd.t0"]),
            device_card("X1", "res_poly", &["a.t1", "b.t1", "vss.t1"]),
        ],
        ..Default::default()
    };
    let body_sizes = BTreeMap::from([
        ("X0".to_string(), (1000, 5000)),
        ("X1".to_string(), (1000, 5000)),
    ]);
    let by_inst: BTreeMap<_, _> = units(
        &body_cards,
        &body_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&body_sizes),
    )
    .unwrap()
    .into_iter()
    .map(|u| (u.instance, (u.device, u.index)))
    .collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X0".to_string(), ("R2".to_string(), 0)),
            ("X1".to_string(), ("R1".to_string(), 0)),
        ])
    );

    // 3. Different cells on same nets: `res_poly_hi` is included only when estimated.
    let cell_pkg = Package {
        top: "cells".to_string(),
        modules: vec![netlist_module(
            "cells",
            &["a", "b", "vss"],
            &["a", "b", "vss"],
            vec![
                res_device("R1", "res_poly", "a", "b", "vss", 1000, 5000, 1),
                res_device("R2", "res_poly_hi", "a", "b", "vss", 1000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let cell_cards = Cards {
        cards: vec![
            device_card("X0", "res_poly_hi", &["b.t0", "a.t0", "vss.t0"]),
            device_card("X1", "res_poly", &["a.t1", "b.t1", "vss.t1"]),
        ],
        ..Default::default()
    };
    let without_est = units(
        &cell_cards,
        &cell_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&body_sizes),
    )
    .unwrap();
    assert_eq!(without_est.len(), 1);
    assert_eq!(without_est[0].instance, "X1");
    assert_eq!(without_est[0].device, "R1");

    let with_est: BTreeMap<_, _> = units(
        &cell_cards,
        &cell_pkg,
        &pdk,
        &facts,
        &[],
        &["res_poly_hi".to_string()],
        Some(&body_sizes),
    )
    .unwrap()
    .into_iter()
    .map(|u| (u.instance, (u.device, u.index, u.cell)))
    .collect();
    assert_eq!(
        with_est,
        BTreeMap::from([
            (
                "X0".to_string(),
                ("R2".to_string(), 0, "res_poly_hi".to_string())
            ),
            (
                "X1".to_string(),
                ("R1".to_string(), 0, "res_poly".to_string())
            ),
        ])
    );
}

#[test]
fn units_tied_end_dummies_children_and_interleaved_multipliers() {
    let pdk = test_pdk();
    let facts = test_facts(&["cap_mim", "res_poly"]);

    // 1. Child capacitor with ports joined at parent pools with top-level tied-end dummy,
    //    dealt in sorted path order ("A1/C" < "CD").
    let leaf = netlist_module(
        "leaf",
        &["p", "q"],
        &["p", "q"],
        vec![cap_device("C", "cap_mim", "p", "q", 5000, 5000, 1)],
        vec![],
    );
    let joined_top = netlist_module(
        "joined",
        &["vss"],
        &["vss"],
        vec![cap_device("CD", "cap_mim", "vss", "vss", 5000, 5000, 1)],
        vec![Instance {
            name: "A1".to_string(),
            module: "leaf".to_string(),
            connections: vec![
                Connection {
                    port: "p".to_string(),
                    net: "vss".to_string(),
                    ..Default::default()
                },
                Connection {
                    port: "q".to_string(),
                    net: "vss".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    );
    let joined_pkg = Package {
        top: "joined".to_string(),
        modules: vec![joined_top, leaf.clone()],
        ..Default::default()
    };
    let joined_cards = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["vss.t0", "vss.t1"]),
            device_card("X1", "cap_mim_ext", &["vss.t2", "vss.t3"]),
        ],
        ..Default::default()
    };
    let sizes2 = BTreeMap::from([
        ("X0".to_string(), (5000, 5000)),
        ("X1".to_string(), (5000, 5000)),
    ]);
    let found = units(
        &joined_cards,
        &joined_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&sizes2),
    )
    .unwrap();
    assert_eq!(
        found
            .iter()
            .map(|u| (u.instance.as_str(), u.device.as_str(), u.index))
            .collect::<Vec<_>>(),
        vec![("X1", "CD", 0), ("X0", "A1/C", 0)]
    );

    // 2. Two child instances on the same parent nets pool and sort by path ("X1/C" < "X2/C").
    let children_top = netlist_module(
        "children",
        &["top", "b0"],
        &["top", "b0"],
        vec![],
        vec![
            Instance {
                name: "X2".to_string(),
                module: "leaf".to_string(),
                connections: vec![
                    Connection {
                        port: "p".to_string(),
                        net: "top".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "q".to_string(),
                        net: "b0".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Instance {
                name: "X1".to_string(),
                module: "leaf".to_string(),
                connections: vec![
                    Connection {
                        port: "p".to_string(),
                        net: "top".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "q".to_string(),
                        net: "b0".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
    );
    let children_pkg = Package {
        top: "children".to_string(),
        modules: vec![children_top, leaf],
        ..Default::default()
    };
    let children_cards = Cards {
        cards: vec![
            device_card("X10", "cap_mim_ext", &["top.t0", "b0.t0"]),
            device_card("X11", "cap_mim_ext", &["top.t1", "b0.t1"]),
        ],
        ..Default::default()
    };
    let children_sizes = BTreeMap::from([
        ("X10".to_string(), (5000, 5000)),
        ("X11".to_string(), (5000, 5000)),
    ]);
    let by_inst: BTreeMap<_, _> = units(
        &children_cards,
        &children_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&children_sizes),
    )
    .unwrap()
    .into_iter()
    .map(|u| (u.instance, (u.device, u.index)))
    .collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X10".to_string(), ("X1/C".to_string(), 0)),
            ("X11".to_string(), ("X2/C".to_string(), 0)),
        ])
    );

    // 3. Multipliers 3 and 1 in one pool deal indices 0, 1, 2 to C1 and 0 to C2.
    let mult_pkg = Package {
        top: "pool".to_string(),
        modules: vec![netlist_module(
            "pool",
            &["top", "vss"],
            &["top", "vss"],
            vec![
                cap_device("C1", "cap_mim", "top", "vss", 5000, 5000, 3),
                cap_device("C2", "cap_mim", "top", "vss", 5000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let mult_cards = Cards {
        cards: vec![
            device_card("X_c1_a", "cap_mim_ext", &["top.t0", "vss.t0"]),
            device_card("X_c2", "cap_mim_ext", &["top.t1", "vss.t1"]),
            device_card("X_c1_b", "cap_mim_ext", &["top.t2", "vss.t2"]),
            device_card("X_c1_c", "cap_mim_ext", &["top.t3", "vss.t3"]),
        ],
        ..Default::default()
    };
    let mult_sizes = BTreeMap::from([
        ("X_c1_a".to_string(), (5000, 5000)),
        ("X_c2".to_string(), (5000, 5000)),
        ("X_c1_b".to_string(), (5000, 5000)),
        ("X_c1_c".to_string(), (5000, 5000)),
    ]);
    let dealt = units(
        &mult_cards,
        &mult_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&mult_sizes),
    )
    .unwrap();
    assert_eq!(
        dealt
            .iter()
            .map(|u| (u.instance.as_str(), u.device.as_str(), u.index))
            .collect::<Vec<_>>(),
        vec![
            ("X_c1_a", "C1", 0),
            ("X_c2", "C1", 1),
            ("X_c1_b", "C1", 2),
            ("X_c1_c", "C2", 0),
        ]
    );
}

#[test]
fn units_passive_size_mismatches_pool_counts_reversed_plates_and_passthrough() {
    let pdk = test_pdk();
    let facts = test_facts(&["cap_mim"]);

    // 1. Exact whole-nm size errors: 1 nm off, non-positive size, missing size.
    let one_pkg = Package {
        top: "exact".to_string(),
        modules: vec![netlist_module(
            "exact",
            &["top", "bot"],
            &["top", "bot"],
            vec![cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, 1)],
            vec![],
        )],
        ..Default::default()
    };
    let one_card = Cards {
        cards: vec![device_card("X0", "cap_mim_ext", &["top.t0", "bot.t0"])],
        ..Default::default()
    };
    let off_sizes = BTreeMap::from([("X0".to_string(), (5000, 5001))]);
    let err = units(
        &one_card,
        &one_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&off_sizes),
    )
    .unwrap_err();
    let joined = err.problems().unwrap().join("\n");
    assert!(
        joined.contains("X0") && joined.contains("5 by 5.001 um") && joined.contains("5 by 5 um")
    );

    for bad in [(0, 0), (5000, 0), (-5000, 5000)] {
        let bad_sizes = BTreeMap::from([("X0".to_string(), bad)]);
        let err = units(
            &one_card,
            &one_pkg,
            &pdk,
            &facts,
            &[],
            &[],
            Some(&bad_sizes),
        )
        .unwrap_err();
        assert_eq!(
            err.problems().unwrap()[0],
            format!(
                "X0 (cap_mim on top bot) has a size of {} by {} nm in the extraction's typed \
                 result, where a size is above 0",
                bad.0, bad.1
            )
        );
    }

    let err = units(&one_card, &one_pkg, &pdk, &facts, &[], &[], None).unwrap_err();
    assert_eq!(
        err.problems(),
        Some(
            &[
                "X0 (cap_mim on top bot) has no size in the extraction's typed result".to_string(),
                "C1 has 1 unit in the schematic, but 0 in the extracted netlist (cap_mim on top \
                 bot, 5 by 5 um)"
                    .to_string(),
            ][..]
        )
    );

    // 2. Pool count mismatch (3 vs 4 and 5 vs 4) is one error naming the pool.
    let pool_pkg = Package {
        top: "pool".to_string(),
        modules: vec![netlist_module(
            "pool",
            &["top", "bot"],
            &["top", "bot"],
            vec![
                cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, 3),
                cap_device("C2", "cap_mim", "top", "bot", 5000, 5000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    for count in [3usize, 5usize] {
        let cards = Cards {
            cards: (0..count)
                .map(|k| device_card(&format!("X{k}"), "cap_mim_ext", &["top.t0", "bot.t0"]))
                .collect(),
            ..Default::default()
        };
        let sizes: BTreeMap<_, _> = (0..count)
            .map(|k| (format!("X{k}"), (5000, 5000)))
            .collect();
        let err = units(&cards, &pool_pkg, &pdk, &facts, &[], &[], Some(&sizes)).unwrap_err();
        let probs = err.problems().unwrap();
        assert_eq!(probs.len(), 1);
        assert!(probs[0].contains("C1, C2"));
        assert!(probs[0].contains("4 units"));
        assert!(probs[0].contains(&format!("{count} in the extracted netlist")));
    }

    // 3. Reversed-plate extra card reports "opposite order"; unrelated-net card is passed through.
    let two_pkg = Package {
        top: "caps".to_string(),
        modules: vec![netlist_module(
            "caps",
            &["top", "bot"],
            &["top", "bot"],
            vec![
                cap_device("C1", "cap_mim", "top", "bot", 5000, 5000, 1),
                cap_device("C2", "cap_mim", "top", "bot", 5000, 8000, 1),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let rev_extra = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["top.t0", "bot.t0"]),
            device_card("X1", "cap_mim_ext", &["top.t1", "bot.t1"]),
            device_card("X8", "cap_mim_ext", &["bot.t2", "top.t2"]),
        ],
        ..Default::default()
    };
    let rev_sizes = BTreeMap::from([
        ("X0".to_string(), (5000, 5000)),
        ("X1".to_string(), (5000, 8000)),
        ("X8".to_string(), (5000, 5000)),
    ]);
    let err = units(
        &rev_extra,
        &two_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&rev_sizes),
    )
    .unwrap_err();
    assert!(
        err.problems()
            .unwrap()
            .iter()
            .any(|p| p.contains("X8") && p.contains("opposite order"))
    );

    let passthrough = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["top.t0", "bot.t0"]),
            device_card("X1", "cap_mim_ext", &["top.t1", "bot.t1"]),
            device_card("X99", "cap_mim_ext", &["other1", "other2"]),
        ],
        ..Default::default()
    };
    let pass_sizes = BTreeMap::from([
        ("X0".to_string(), (5000, 5000)),
        ("X1".to_string(), (5000, 8000)),
        ("X99".to_string(), (5000, 5000)),
    ]);
    let found = units(
        &passthrough,
        &two_pkg,
        &pdk,
        &facts,
        &[],
        &[],
        Some(&pass_sizes),
    )
    .unwrap();
    let by_inst: BTreeMap<_, _> = found.into_iter().map(|u| (u.instance, u.device)).collect();
    assert_eq!(
        by_inst,
        BTreeMap::from([
            ("X0".to_string(), "C1".to_string()),
            ("X1".to_string(), "C2".to_string()),
        ])
    );
}

#[test]
fn units_preserves_refusal_order_with_cards_leaf() {
    use circuit_rust_proto::ledare::{
        Cards, Device, Instance, Module, Netlist, Package, device, module,
    };

    let pdk = Pdk::default();
    let facts = SimulatorFacts::default();
    let empty_cards = Cards::default();
    let cards_leaf = Module {
        name: "sub_cards".into(),
        body: Some(module::Body::Cards(Box::default())),
        ..Default::default()
    };

    // 1. Cards child before unresolved sibling -> unresolved sibling's KeyError.
    let cards_then_missing = Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "top".into(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "C1".into(),
                            module: "sub_cards".into(),
                            ..Default::default()
                        },
                        Instance {
                            name: "U1".into(),
                            module: "missing".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards_leaf.clone(),
        ],
        ..Default::default()
    };
    assert_eq!(
        units(
            &empty_cards,
            &cards_then_missing,
            &pdk,
            &facts,
            &[],
            &[],
            None
        )
        .unwrap_err(),
        Error::Names(Raised::new("KeyError", "'missing'")),
    );

    // 2. Ideal device in top + Cards child -> AttributeError: cell before NamesError.
    let ideal_with_cards = Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "top".into(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices: vec![Device {
                        name: "Rideal".into(),
                        kind: Some(device::Kind::IdealResistor(Box::default())),
                        ..Default::default()
                    }],
                    instances: vec![Instance {
                        name: "C1".into(),
                        module: "sub_cards".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards_leaf.clone(),
        ],
        ..Default::default()
    };
    assert_eq!(
        units(
            &empty_cards,
            &ideal_with_cards,
            &pdk,
            &facts,
            &[],
            &[],
            None
        )
        .unwrap_err(),
        Error::Names(Raised::new("AttributeError", "cell")),
    );

    // 3. Valid hierarchy + Cards child + unknown place device -> place's KeyError before NamesError.
    let valid_with_cards = Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "top".into(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "C1".into(),
                        module: "sub_cards".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards_leaf,
        ],
        ..Default::default()
    };
    let missing_place = vec![Place {
        device: "no_such_device".into(),
        polarity: Polarity::Nmos,
        x: 0.0,
        y: 0.0,
        instance: "X0".into(),
    }];
    assert_eq!(
        units(
            &empty_cards,
            &valid_with_cards,
            &pdk,
            &facts,
            &missing_place,
            &[],
            None,
        )
        .unwrap_err(),
        Error::Names(Raised::new("KeyError", "'no_such_device'")),
    );

    // 4. Valid hierarchy + Cards child + valid places -> flat-walk NamesError.
    assert_eq!(
        units(
            &empty_cards,
            &valid_with_cards,
            &pdk,
            &facts,
            &[],
            &[],
            None
        )
        .unwrap_err(),
        Error::Names(Raised::new(
            net_names::NAMES_ERROR,
            "sub_cards has no netlist",
        )),
    );
}

/// `pools`' answers, each pool's devices and cards, of `cards` of `package`
/// on `test_pdk()` with a diode's class, given `sizes` and `junctions` by
/// card name.
fn pooled(
    cards: &[cards::Card],
    package: &Package,
    sizes: &[(&str, (i64, i64))],
    junctions: &[(&str, (i64, i64))],
) -> Vec<(Vec<String>, Vec<String>, String)> {
    let mut pdk = test_pdk();
    pdk.diode_classes.push(DiodeClass {
        name: "ndiode".to_string(),
        cell: "diode_n".to_string(),
        ..Default::default()
    });
    let owned = |given: &[(&str, (i64, i64))]| -> BTreeMap<String, (i64, i64)> {
        given
            .iter()
            .map(|(name, size)| ((*name).to_string(), *size))
            .collect()
    };
    let found = pools(
        &Cards {
            cards: cards.to_vec(),
            ..Default::default()
        },
        package,
        &pdk,
        &owned(sizes),
        &owned(junctions),
    )
    .unwrap();
    found
        .into_iter()
        .map(|pool| (pool.devices, pool.cards, pool.key))
        .collect()
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn pools_key_every_passive_and_diode_whatever_varies() {
    // A leaf of one resistor, placed as X1 on the parent's nets, beside the
    // parent's own: a resistor of two units alone of its key, two
    // capacitors of one key, one of another size on the same nets, and
    // two diodes of one size and one of another.
    let leaf = netlist_module(
        "leaf",
        &["p", "q", "w"],
        &["p", "q", "w"],
        vec![res_device("R1", "res_poly", "p", "q", "w", 1000, 9000, 1)],
        vec![],
    );
    let mut bigger = diode_device("D3", "diode_n", "vss", "g");
    if let Some(device::Kind::PdkDiode(diode)) = &mut bigger.kind {
        diode.width_nm = 2000;
    }
    let top = netlist_module(
        "top",
        &["a", "b", "vss", "g"],
        &["a", "b", "vss", "g"],
        vec![
            res_device("R0", "res_poly", "b", "a", "vss", 1000, 5000, 2),
            cap_device("C2", "cap_mim", "a", "b", 5000, 5000, 1),
            cap_device("C1", "cap_mim", "a", "b", 5000, 5000, 1),
            cap_device("C3", "cap_mim", "a", "b", 5000, 8000, 1),
            diode_device("D1", "diode_n", "vss", "g"),
            diode_device("D2", "diode_n", "vss", "g"),
            bigger,
        ],
        vec![Instance {
            name: "X1".to_string(),
            module: "leaf".to_string(),
            connections: ["p:a", "q:g", "w:vss"]
                .iter()
                .map(|pair| {
                    let (port, net) = pair.split_once(':').unwrap();
                    Connection {
                        port: port.to_string(),
                        net: net.to_string(),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        }],
    );
    let package = Package {
        top: "top".to_string(),
        modules: vec![top, leaf],
        ..Default::default()
    };
    let cards = [
        // R0's two units, either way round, each on a piece of its nets.
        device_card("X0", "res_poly", &["a.t1", "b.t2", "vss"]),
        device_card("X1", "res_poly", &["b.t3", "a", "vss.t4"]),
        device_card("X2", "cap_mim_ext", &["a.t5", "b.t6"]),
        device_card("X3", "cap_mim_ext", &["a", "b"]),
        device_card("X4", "cap_mim_ext", &["a", "b"]),
        // A capacitor turned, of no device's key.
        device_card("X5", "cap_mim_ext", &["b", "a"]),
        device_card("X6", "diode_n", &["vss.t1", "g.t1"]),
        device_card("X7", "diode_n", &["vss", "g"]),
        device_card("X8", "diode_n", &["vss", "g.t2"]),
        // A diode the wrong way round, and one without its junction.
        device_card("X9", "diode_n", &["g", "vss"]),
        device_card("X10", "diode_n", &["vss", "g"]),
        // X1/R1, and a resistor of no size.
        device_card("X11", "res_poly", &["g", "a", "vss"]),
        device_card("X12", "res_poly", &["a", "g", "vss"]),
        resistor_parasitic_card("R0", "a", "a.t1", "1"),
    ];
    let found = pooled(
        &cards,
        &package,
        &[
            ("X0", (1000, 5000)),
            ("X1", (1000, 5000)),
            ("X2", (5000, 5000)),
            ("X3", (5000, 5000)),
            ("X4", (5000, 8000)),
            ("X5", (5000, 5000)),
            ("X11", (1000, 9000)),
        ],
        &[
            ("X6", (1_000_000, 4000)),
            ("X7", (1_000_000, 4000)),
            ("X8", (2_000_000, 6000)),
            ("X9", (1_000_000, 4000)),
        ],
    );
    assert_eq!(
        found,
        vec![
            (
                strings(&["C1", "C2"]),
                strings(&["X2", "X3"]),
                "cap_mim on a b, 5 by 5 um".to_string()
            ),
            (
                strings(&["C3"]),
                strings(&["X4"]),
                "cap_mim on a b, 5 by 8 um".to_string()
            ),
            (
                strings(&["D1", "D2"]),
                strings(&["X6", "X7"]),
                "diode_n on vss g, 1 um2 and 4 um".to_string()
            ),
            (
                strings(&["D3"]),
                strings(&["X8"]),
                "diode_n on vss g, 2 um2 and 6 um".to_string()
            ),
            (
                strings(&["R0"]),
                strings(&["X0", "X1"]),
                "res_poly on a b vss, 1 by 5 um".to_string()
            ),
            (
                strings(&["X1/R1"]),
                strings(&["X11"]),
                "res_poly on a g vss, 1 by 9 um".to_string()
            ),
        ]
    );
}

#[test]
fn pools_of_a_device_without_cards_and_of_a_block_without_passives() {
    let package = Package {
        top: "top".to_string(),
        modules: vec![netlist_module(
            "top",
            &["a", "b"],
            &["a", "b"],
            vec![cap_device("C1", "cap_mim", "a", "b", 5000, 5000, 1)],
            vec![],
        )],
        ..Default::default()
    };
    assert_eq!(
        pooled(&[], &package, &[], &[]),
        vec![(
            strings(&["C1"]),
            Vec::new(),
            "cap_mim on a b, 5 by 5 um".to_string()
        )]
    );
    let (_, inverter) = inverter_fixture();
    assert!(pooled(&[], &inverter, &[], &[]).is_empty());
}

/// The drawn units of a top cell that records `units`, each a device and
/// its rectangle.
fn drawn_units(units: &[(&str, i64, i64, i64, i64)]) -> Drawn {
    let passives = (units.iter())
        .map(|&(device, x0, y0, x1, y1)| DeviceRect {
            device: device.to_string(),
            rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
            ..Default::default()
        })
        .collect();
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            passives,
            ..Default::default()
        }))),
        ..Default::default()
    };
    Drawn::of(&tree_of("top", vec![top])).unwrap()
}

/// `pools` placed as `place_cards` placed them before the drawing's lookup
/// was shared (`Drawn::holding`): each card's point held to every unit.
fn scanned_places(
    pools: &[Pool],
    drawn: &Drawn,
    points: &BTreeMap<String, (i64, i64)>,
) -> Vec<Vec<String>> {
    (pools.iter())
        .map(|pool| {
            if pool.placed.is_empty() {
                return Vec::new();
            }
            (pool.cards.iter())
                .map(|card| {
                    let Some(&(x, y)) = points.get(card) else {
                        return String::new();
                    };
                    let holding: Vec<&placed_passives::Placed> = (drawn.units().iter())
                        .map(|unit| &unit.placed)
                        .filter(|unit| {
                            let r = unit.rect;
                            r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1
                        })
                        .collect();
                    match holding.as_slice() {
                        [one] if pool.devices.contains(&one.device) => one.device.clone(),
                        _ => String::new(),
                    }
                })
                .collect()
        })
        .collect()
}

/// Two capacitors of one key, C1 and C2, and a resistor alone, R0; and a
/// diode pool, which has no places.
fn place_pools() -> Vec<Pool> {
    let pool = |devices: &[&str], cards: &[&str], placed: usize| Pool {
        devices: strings(devices),
        cards: strings(cards),
        key: "key".to_string(),
        placed: vec![String::new(); placed],
    };
    vec![
        pool(&["C1", "C2"], &["X2", "X3", "X4", "X5", "X6", "X7"], 6),
        pool(&["R0"], &["X0"], 1),
        pool(&["D1", "D2"], &["X8", "X9"], 0),
    ]
}

/// The units of `place_pools`' devices, and two strips over each other.
const PLACE_UNITS: [(&str, i64, i64, i64, i64); 5] = [
    ("C1", 0, 0, 5000, 5000),
    ("C2", 6000, 0, 11000, 5000),
    ("R0", 20000, 0, 20350, 9000),
    // A strip over another's, which leaves a point in both no device.
    ("R9", 30000, 0, 30350, 9000),
    ("R8", 30000, 0, 30350, 9000),
];

/// The points of `place_pools`' cards.
fn place_points() -> BTreeMap<String, (i64, i64)> {
    [
        // C2's card at its plate's lower left corner, C1's inside its plate.
        ("X2", (6000, 0)),
        ("X3", (100, 200)),
        // At C1's plate's right edge, outside it, in no unit.
        ("X4", (5000, 0)),
        // In R0's strip, a device of another pool.
        ("X5", (20000, 80)),
        // In two strips.
        ("X6", (30000, 0)),
        // X7 has no point.
        ("X0", (20000, 80)),
        ("X8", (0, 0)),
    ]
    .into_iter()
    .map(|(name, point)| (name.to_string(), point))
    .collect()
}

#[test]
fn place_cards_gives_each_card_the_device_whose_unit_holds_its_point() {
    let mut pools = place_pools();
    let drawn = drawn_units(&PLACE_UNITS);
    let points = place_points();
    let scanned = scanned_places(&pools, &drawn, &points);
    place_cards(&mut pools, &drawn, &points);
    assert_eq!(
        pools[0].placed,
        strings(&["C2", "C1", "", "", "", ""]),
        "{:?}",
        pools[0]
    );
    assert_eq!(pools[1].placed, strings(&["R0"]));
    assert!(pools[2].placed.is_empty());
    assert_eq!(pools[0].to_proto().placed, pools[0].placed);
    let placed: Vec<Vec<String>> = pools.iter().map(|pool| pool.placed.clone()).collect();
    assert_eq!(placed, scanned);
}

#[test]
fn place_cards_places_as_a_scan_of_every_unit_in_any_order() {
    // The units, the pools and each pool's cards in other orders, and a
    // card given twice: each card placed as a scan of every unit places it.
    let mut units = PLACE_UNITS.to_vec();
    let points = place_points();
    for turn in 0..units.len() {
        units.rotate_left(1);
        let drawn = drawn_units(&units);
        let mut pools = place_pools();
        let count = pools.len();
        pools.rotate_left(turn % count);
        for pool in &mut pools {
            let count = pool.cards.len();
            pool.cards.rotate_left(turn % count);
        }
        pools[0].cards.push("X3".to_string());
        if !pools[0].placed.is_empty() {
            pools[0].placed.push(String::new());
        }
        let scanned = scanned_places(&pools, &drawn, &points);
        place_cards(&mut pools, &drawn, &points);
        let placed: Vec<Vec<String>> = pools.iter().map(|pool| pool.placed.clone()).collect();
        assert_eq!(placed, scanned, "turn {turn}");
        let diodes = pools.iter().find(|pool| pool.devices[0] == "D1").unwrap();
        assert!(diodes.placed.is_empty());
    }
}

#[test]
fn a_passive_pool_has_a_place_for_each_card_and_a_diode_pool_none() {
    let package = Package {
        top: "top".to_string(),
        modules: vec![netlist_module(
            "top",
            &["a", "b", "vss", "g"],
            &["a", "b", "vss", "g"],
            vec![
                cap_device("C1", "cap_mim", "a", "b", 5000, 5000, 1),
                diode_device("D1", "diode_n", "vss", "g"),
            ],
            vec![],
        )],
        ..Default::default()
    };
    let mut pdk = test_pdk();
    pdk.diode_classes.push(DiodeClass {
        name: "ndiode".to_string(),
        cell: "diode_n".to_string(),
        ..Default::default()
    });
    let cards = Cards {
        cards: vec![
            device_card("X0", "cap_mim_ext", &["a", "b"]),
            device_card("X1", "diode_n", &["vss", "g"]),
        ],
        ..Default::default()
    };
    let sizes: BTreeMap<String, (i64, i64)> = [("X0".to_string(), (5000, 5000))].into();
    let junctions: BTreeMap<String, (i64, i64)> = [("X1".to_string(), (1_000_000, 4000))].into();
    let found = pools(&cards, &package, &pdk, &sizes, &junctions).unwrap();
    let placed: Vec<(Vec<String>, Vec<String>)> = found
        .into_iter()
        .map(|pool| (pool.devices, pool.placed))
        .collect();
    assert_eq!(
        placed,
        vec![
            (strings(&["C1"]), strings(&[""])),
            (strings(&["D1"]), Vec::new()),
        ]
    );
}
