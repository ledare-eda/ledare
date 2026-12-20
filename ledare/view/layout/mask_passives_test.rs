// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for Mask-mode passive device attribution (capacitors,
//! resistors, shared-net disambiguation, finished-cell coordinates, and turned
//! bottom plates).

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::Graph;

#[test]
fn passive_rows_attribute_each_device_individually() {
    use circuit_rust_proto::ledare::{
        Device, Module, Package, PdkCapacitor, PdkResistor, device, module,
    };
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Capacitors, Declarations, DeclaredFrame, DeclaredRow, Resistors, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_high_po".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            body: "vss".to_owned(),
            width_nm: 350,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let cap_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: 2000,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "passives".to_owned(),
        modules: vec![Module {
            name: "passives".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec![
                        "vin".to_owned(),
                        "mid1".to_owned(),
                        "mid2".to_owned(),
                        "vss".to_owned(),
                        "top".to_owned(),
                        "b0".to_owned(),
                        "b1".to_owned(),
                    ],
                    devices: vec![
                        res_dev("R0", "vin", "mid1"),
                        res_dev("R1", "mid1", "mid2"),
                        res_dev("R2", "mid2", "vss"),
                        cap_dev("C0", "top", "b0"),
                        cap_dev("C1", "top", "b1"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                        name: MessageField::some(Value {
                            value: Some(value::Value::Str("chain".to_owned())),
                            ..Default::default()
                        }),
                        tap: MessageField::some(Value {
                            value: Some(value::Value::Str("down".to_owned())),
                            ..Default::default()
                        }),
                        left: vec!["R0".to_owned(), "R1".to_owned(), "R2".to_owned()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                        name: MessageField::some(Value {
                            value: Some(value::Value::Str("caps".to_owned())),
                            ..Default::default()
                        }),
                        names: vec!["C0".to_owned(), "C1".to_owned()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut shapes = Vec::new();
    let mut owners = Vec::new();
    let mut push_owned = |row: &str, s: Shape| {
        let idx = shapes.len() as i32;
        shapes.push(s);
        owners.push(Owner {
            shape: idx,
            row: row.to_owned(),
            ..Default::default()
        });
    };
    let mut res_contacts = Vec::new();
    for (k, (name, a, b)) in [
        ("R0", "vin", "mid1"),
        ("R1", "mid1", "mid2"),
        ("R2", "mid2", "vss"),
    ]
    .into_iter()
    .enumerate()
    {
        let x0 = (k as i64) * 1000;
        let x1 = x0 + 400;
        push_owned("chain", shape("resistor", "", x0, 0, x1, 2000));
        push_owned("chain", shape("poly", a, x0, 2000, x1, 2500));
        push_owned("chain", shape("poly", b, x0, -500, x1, 0));
        res_contacts.push(Contact {
            name: format!("chain.{name}.a"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m1", a, x0 + 50, 2100, x1 - 50, 2400)),
            ..Default::default()
        });
        res_contacts.push(Contact {
            name: format!("chain.{name}.b"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m1", b, x0 + 50, -400, x1 - 50, -100)),
            ..Default::default()
        });
    }

    let mut cap_contacts = Vec::new();
    for (k, (name, b)) in [("C0", "b0"), ("C1", "b1")].into_iter().enumerate() {
        let x0 = (k as i64) * 3000;
        let x1 = x0 + 2000;
        push_owned("caps", shape("m3", b, x0 - 100, 4900, x1 + 100, 7100));
        push_owned("caps", shape("capm", "top", x0, 5000, x1, 7000));
        cap_contacts.push(Contact {
            name: format!("caps.{name}.a"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m4", "top", x0 + 200, 5200, x1 - 200, 6800)),
            ..Default::default()
        });
        cap_contacts.push(Contact {
            name: format!("caps.{name}.b"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m3", b, x0 + 800, 4600, x0 + 1200, 4900)),
            ..Default::default()
        });
    }

    let rows = Rows {
        rows: vec![
            Row {
                name: "chain".to_owned(),
                envelope: MessageField::some(Rect {
                    x0: 0,
                    y0: -500,
                    x1: 2400,
                    y1: 2500,
                    ..Default::default()
                }),
                contacts: res_contacts,
                ..Default::default()
            },
            Row {
                name: "caps".to_owned(),
                envelope: MessageField::some(Rect {
                    x0: -100,
                    y0: 4600,
                    x1: 5100,
                    y1: 7100,
                    ..Default::default()
                }),
                contacts: cap_contacts,
                ..Default::default()
            },
        ],
        shapes,
        owners,
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };

    let built = layout_view::scene::build(&layout_view::scene::Inputs {
        title: "passives",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: None,
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    for (name, expected_x0, expected_x1) in [
        ("R0", 0.0, 400.0),
        ("R1", 1000.0, 1400.0),
        ("R2", 2000.0, 2400.0),
        ("C0", -100.0, 2100.0),
        ("C1", 2900.0, 5100.0),
    ] {
        let (di, dev) = built
            .devices
            .iter()
            .enumerate()
            .find(|(_, d)| d.name == name)
            .unwrap_or_else(|| panic!("missing device {name}"));
        assert!(
            dev.l_box[2] > dev.l_box[0] && dev.l_box[3] > dev.l_box[1],
            "{name} has non-zero logical bounds: {:?}",
            dev.l_box
        );
        assert_eq!(dev.p_box[0], expected_x0, "{name} p_box x0");
        assert_eq!(dev.p_box[2], expected_x1, "{name} p_box x1");
        assert!(
            built.l_polys.iter().any(|p| p.device == Some(di)),
            "{name} has logical selection polygons"
        );
        assert!(
            built.p_polys.iter().any(|p| p.device == Some(di)),
            "{name} has proportional selection polygons"
        );
        assert!(
            built
                .labels
                .iter()
                .any(|l| l.kind == "device" && l.device == Some(di)),
            "{name} has its own device label"
        );
    }
}

#[test]
fn mask_only_passives_disambiguate_shared_nets_and_omit_ambiguous() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{
        Device, Module, Package, PdkCapacitor, PdkResistor, device, module,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let cap_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: 1000,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let res_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_po".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            body: "vss".to_owned(),
            width_nm: 350,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "mix".to_owned(),
        modules: vec![Module {
            name: "mix".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices: vec![
                        // Two distinct capacitors sharing `top`, distinguished by `b0` vs `b1`.
                        cap_dev("C0", "top", "b0"),
                        cap_dev("C1", "top", "b1"),
                        // Two parallel capacitors sharing BOTH `ptop` and `pbot` (ambiguous).
                        cap_dev("CP0", "ptop", "pbot"),
                        cap_dev("CP1", "ptop", "pbot"),
                        // Two ladder resistors sharing `mid` (`R0`: vin-mid, `R1`: mid-vss).
                        res_dev("R0", "vin", "mid"),
                        res_dev("R1", "mid", "vss"),
                        // Two parallel resistors sharing BOTH `ra` and `rb` (ambiguous).
                        res_dev("RP0", "ra", "rb"),
                        res_dev("RP1", "ra", "rb"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let cells = Library {
        top: "mix".to_owned(),
        cells: vec![Cell {
            name: "mix".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // C0 plate & bottom metal
                    shape("m3", "b0", 0, 0, 1200, 1200),
                    shape("capm", "top", 100, 100, 1100, 1100),
                    // C1 plate & bottom metal
                    shape("m3", "b1", 2000, 0, 3200, 1200),
                    shape("capm", "top", 2100, 100, 3100, 1100),
                    // Ambiguous CP0/CP1 plates
                    shape("m3", "pbot", 4000, 0, 5200, 1200),
                    shape("capm", "ptop", 4100, 100, 5100, 1100),
                    shape("m3", "pbot", 6000, 0, 7200, 1200),
                    shape("capm", "ptop", 6100, 100, 7100, 1100),
                    // R0 body + heads
                    shape("resistor", "", 0, 3000, 400, 4000),
                    shape("poly", "vin", 0, 4000, 400, 4500),
                    shape("poly", "mid", 0, 2500, 400, 3000),
                    // R1 body + heads
                    shape("resistor", "", 1000, 3000, 1400, 4000),
                    shape("poly", "mid", 1000, 4000, 1400, 4500),
                    shape("poly", "vss", 1000, 2500, 1400, 3000),
                    // Ambiguous RP0/RP1 bodies + heads
                    shape("resistor", "", 3000, 3000, 3400, 4000),
                    shape("poly", "ra", 3000, 4000, 3400, 4500),
                    shape("poly", "rb", 3000, 2500, 3400, 3000),
                    shape("resistor", "", 4000, 3000, 4400, 4000),
                    shape("poly", "ra", 4000, 4000, 4400, 4500),
                    shape("poly", "rb", 4000, 2500, 4400, 3000),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let built = layout_view::scene::build_mask_scene(&layout_view::scene::MaskInputs {
        title: "mix",
        pdk_name: "demo",
        gds_extent_nm: [0.0, 0.0, 8000.0, 5000.0],
        circuit: Some(&circuit),
        cells: Some(&cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("mask scene builds");

    let dev_box = |name: &str| {
        built
            .devices
            .iter()
            .find(|d| d.name == name)
            .expect(name)
            .p_box
    };
    let dev_idx = |name: &str| {
        built
            .devices
            .iter()
            .position(|d| d.name == name)
            .expect(name)
    };

    assert_eq!(dev_box("C0"), [0.0, 0.0, 1200.0, 1200.0]);
    assert_eq!(dev_box("C1"), [2000.0, 0.0, 3200.0, 1200.0]);
    assert_eq!(dev_box("R0"), [0.0, 2500.0, 400.0, 4500.0]);
    assert_eq!(dev_box("R1"), [1000.0, 2500.0, 1400.0, 4500.0]);

    for ambig in ["CP0", "CP1", "RP0", "RP1"] {
        let di = dev_idx(ambig);
        assert_eq!(
            dev_box(ambig),
            [0.0; 4],
            "{ambig} must leave bounds empty when ownership is ambiguous"
        );
        assert!(
            !built.mask_polys.iter().any(|p| p.device == Some(di)),
            "{ambig} must have no mask_polys when ownership is ambiguous"
        );
    }
}

#[test]
fn full_view_without_lowered_rows_uses_finished_cell_coordinates_for_mask() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkCapacitor, device, module};
    use lowering_rust_proto::ledare::lowering::Drawn;
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Capacitors, Declarations, DeclaredFrame, DeclaredRow, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let circuit = Package {
        top: "cdac_like".to_owned(),
        modules: vec![Module {
            name: "cdac_like".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec!["top".to_owned(), "b0".to_owned()],
                    devices: vec![Device {
                        name: "C0".to_owned(),
                        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                            cell: "cap_mim_2f0fF".to_owned(),
                            a: "top".to_owned(),
                            b: "b0".to_owned(),
                            width_nm: 5000,
                            length_nm: 5000,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("bank".to_owned())),
                        ..Default::default()
                    }),
                    names: vec!["C0".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Pre-lowering `rows_initial` places C0 at y = 29_390..34_390.
    let rows_initial = Rows {
        rows: vec![Row {
            name: "bank".to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0: 29_000,
                x1: 6000,
                y1: 35_000,
                ..Default::default()
            }),
            contacts: vec![Contact {
                name: "bank.C0.a".to_owned(),
                kind: EnumValue::from(contact::Kind::TERMINAL),
                shape: MessageField::some(shape("m5", "top", 500, 29_500, 4500, 34_200)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        shapes: vec![
            shape("m4", "b0", 0, 29_000, 6000, 35_000),
            shape("capm", "top", 500, 29_390, 5500, 34_390),
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "bank".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "bank".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Finished `cells` places C0 at lowered y = 36_570..41_570.
    let cells = Library {
        top: "cdac_like".to_owned(),
        cells: vec![Cell {
            name: "cdac_like".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    shape("m4", "b0", 0, 36_100, 6000, 42_000),
                    shape("capm", "top", 500, 36_570, 5500, 41_570),
                    shape("m5", "top", 700, 36_800, 5300, 41_300),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };
    let drawn = Drawn::default();

    let built = layout_view::scene::build(&layout_view::scene::Inputs {
        title: "cdac_like",
        pdk_name: "gf180mcuD",
        expanded: &expanded,
        rows_initial: &rows_initial,
        rows_lowered: None,
        drawn: Some(&drawn),
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: None,
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let c0_idx = built
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    let cap_layer = built
        .palette
        .by_name
        .get("capm")
        .copied()
        .expect("capm layer");
    let c0_cap_polys: Vec<_> = built
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c0_idx) && p.layer == cap_layer)
        .collect();
    assert_eq!(c0_cap_polys.len(), 1);
    let ys: Vec<f64> = c0_cap_polys[0]
        .loops
        .iter()
        .flat_map(|ring| ring.iter().map(|&(_, y)| y))
        .collect();
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(min_y, 36_570.0, "Mask must use finished cell y0");
    assert_eq!(max_y, 41_570.0, "Mask must use finished cell y1");
}

#[test]
fn resistor_fallback_skips_bodies_claimed_by_row_placement() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkResistor, device, module};
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Declarations, DeclaredFrame, DeclaredRow, Resistors, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res_dev = |name: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_po".to_owned(),
            a: "ra".to_owned(),
            b: "rb".to_owned(),
            body: "vss".to_owned(),
            width_nm: 400,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "par_res".to_owned(),
        modules: vec![Module {
            name: "par_res".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec!["ra".to_owned(), "rb".to_owned(), "vss".to_owned()],
                    devices: vec![res_dev("RP0"), res_dev("RP1")],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Only RP0 is placed via a Resistors row; RP1 is placed outside the row.
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("r_row".to_owned())),
                        ..Default::default()
                    }),
                    tap: MessageField::some(Value {
                        value: Some(value::Value::Str("down".to_owned())),
                        ..Default::default()
                    }),
                    left: vec!["RP0".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let rows = Rows {
        rows: vec![Row {
            name: "r_row".to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0: -500,
                x1: 400,
                y1: 1500,
                ..Default::default()
            }),
            contacts: vec![
                Contact {
                    name: "r_row.RP0.a".to_owned(),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    shape: MessageField::some(shape("m1", "ra", 50, 1100, 350, 1400)),
                    ..Default::default()
                },
                Contact {
                    name: "r_row.RP0.b".to_owned(),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    shape: MessageField::some(shape("m1", "rb", 50, -400, 350, -100)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        shapes: vec![
            shape("resistor", "", 0, 0, 400, 1000),
            shape("poly", "ra", 0, 1000, 400, 1500),
            shape("poly", "rb", 0, -500, 400, 0),
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "r_row".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "r_row".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 2,
                row: "r_row".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let cells = Library {
        top: "par_res".to_owned(),
        cells: vec![Cell {
            name: "par_res".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // RP0 body + heads (claimed by row placement)
                    shape("resistor", "", 0, 0, 400, 1000),
                    shape("poly", "ra", 0, 1000, 400, 1500),
                    shape("poly", "rb", 0, -500, 400, 0),
                    // RP1 body + heads (unclaimed; fallback must take ONLY x = 1000..1400)
                    shape("resistor", "", 1000, 0, 1400, 1000),
                    shape("poly", "ra", 1000, 1000, 1400, 1500),
                    shape("poly", "rb", 1000, -500, 1400, 0),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };

    let built = layout_view::scene::build(&layout_view::scene::Inputs {
        title: "par_res",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: None,
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let x_bounds_for = |name: &str| {
        let di = built
            .devices
            .iter()
            .position(|d| d.name == name)
            .expect(name);
        let xs: Vec<f64> = built
            .mask_polys
            .iter()
            .filter(|p| p.device == Some(di))
            .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
            .collect();
        assert!(!xs.is_empty(), "{name} missing mask_polys");
        (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    assert_eq!(x_bounds_for("RP0"), (0.0, 400.0));
    assert_eq!(x_bounds_for("RP1"), (1000.0, 1400.0));
}

#[test]
fn mask_only_capacitor_filters_bottom_plate_layer_and_includes_turned_bottom_plate() {
    use std::collections::{BTreeMap, BTreeSet};

    use cell_rust_proto::ledare::{Cell, Geometry, Library, TurnedDevice, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkCapacitor, device, module};
    use gds_view::PdkLayers;

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let cap_dev = |name: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim_2f0fF".to_owned(),
            a: "top".to_owned(),
            b: b.to_owned(),
            width_nm: 1000,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "gf_caps".to_owned(),
        modules: vec![Module {
            name: "gf_caps".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices: vec![
                        cap_dev("C0", "b0"),
                        cap_dev("C1", "b1"),
                        cap_dev("C_turn", "bt"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let cells = Library {
        top: "gf_caps".to_owned(),
        cells: vec![Cell {
            name: "gf_caps".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // Unrelated wide M2 conductor carrying `b1` running under C0
                    // plus an overlapping M3 wire carrying `top` (that does NOT
                    // cover C0's `capm_via` cuts).
                    shape("m2", "b1", -200, -200, 1600, 1600),
                    shape("m3", "top", 100, 100, 300, 1100),
                    // C0: real M4 bottom plate (`b0`) + capm (`top`) + capm_via + M5 landing (`top`)
                    shape("m4", "b0", 0, 0, 1200, 1200),
                    shape("capm", "top", 100, 100, 1100, 1100),
                    shape("capm_via", "top", 450, 450, 750, 750),
                    shape("m5", "top", 400, 400, 800, 800),
                    // C1: M4 bottom plate (`b1`) + capm (`top`) + capm_via + M5 landing (`top`)
                    shape("m4", "b1", 3000, 0, 4200, 1200),
                    shape("capm", "top", 3100, 100, 4100, 1100),
                    shape("capm_via", "top", 3450, 450, 3750, 750),
                    shape("m5", "top", 3400, 400, 3800, 800),
                    // C_turn: recorded in `Geometry.turned`; must get BOTH capm AND M4!
                    shape("m4", "bt", 6000, 0, 7200, 1200),
                    shape("capm", "top", 6100, 100, 7100, 1100),
                    shape("capm_via", "top", 6450, 450, 6750, 750),
                    shape("m5", "top", 6400, 400, 6800, 800),
                ],
                turned: vec![TurnedDevice {
                    device: "C_turn".to_owned(),
                    rotation: 90,
                    plates: vec![Rect {
                        x0: 6100,
                        y0: 100,
                        x1: 7100,
                        y1: 1100,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let gf_pdk = PdkLayers {
        cap_bottom_by_cell: BTreeMap::from([("cap_mim_2f0fF".to_owned(), "m4".to_owned())]),
        cap_bottom_by_plate: BTreeMap::from([(
            "capm".to_owned(),
            BTreeSet::from(["m4".to_owned()]),
        )]),
        ..Default::default()
    };

    for pdk_opt in [Some(&gf_pdk), None] {
        let built = layout_view::scene::build_mask_scene(&layout_view::scene::MaskInputs {
            title: "gf_caps",
            pdk_name: "gf180mcuD",
            gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
            circuit: Some(&circuit),
            cells: Some(&cells),
            pdk_layers: pdk_opt,
            layer_properties: None,
        })
        .expect("mask scene builds");

        let layers_for = |name: &str| -> BTreeSet<String> {
            let di = built
                .devices
                .iter()
                .position(|d| d.name == name)
                .expect(name);
            built
                .mask_polys
                .iter()
                .filter(|p| p.device == Some(di))
                .map(|p| built.palette.look.layers[p.layer].name.clone())
                .collect()
        };

        assert_eq!(
            layers_for("C0"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
            "C0 must match M4 bottom plate despite enclosing M2 and overlapping M3 (pdk={})",
            pdk_opt.is_some()
        );
        assert_eq!(
            layers_for("C1"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
        );
        assert_eq!(
            layers_for("C_turn"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
            "Turned capacitor unit must include its M4 bottom plate too"
        );
    }

    // Without a PDK descriptor, when an M3 `top` conductor ALSO covers C0's
    // `capm_via` cuts (making M2/M3 and M4/M5 genuinely ambiguous), C0 must
    // remain unresolved rather than being reassigned to C1 OR to a separate
    // shorted capacitor whose terminals are both `top`. With the PDK
    // descriptor, C0 still resolves cleanly to M4 (`b0`).
    let mut ambig_circuit = circuit.clone();
    if let Some(module::Body::Netlist(nl)) = &mut ambig_circuit.modules[0].body {
        nl.devices.push(cap_dev("C_short", "top"));
    }
    let mut ambig_cells = cells;
    if let Some(cell::Body::Geometry(geom)) = &mut ambig_cells.cells[0].body {
        geom.shapes.push(shape("m3", "top", 350, 350, 850, 850));
    }
    let no_pdk_ambig = layout_view::scene::build_mask_scene(&layout_view::scene::MaskInputs {
        title: "gf_caps_ambig",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
        circuit: Some(&ambig_circuit),
        cells: Some(&ambig_cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("ambiguous no-pdk mask scene builds");
    let c0_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    let c1_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C1")
        .expect("C1");
    let c_short_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C_short")
        .expect("C_short");
    assert!(
        !no_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c0_di)),
        "ambiguous no-PDK C0 must stay unresolved"
    );
    assert!(
        !no_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c_short_di)),
        "ambiguous no-PDK C0 plate must NEVER fall back to shorted C_short(top, top)"
    );
    let c1_xs: Vec<f64> = no_pdk_ambig
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c1_di))
        .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
        .collect();
    assert!(
        c1_xs.iter().all(|&x| x >= 3000.0),
        "C0 plate must NEVER be reassigned to C1: {c1_xs:?}"
    );

    let with_pdk_ambig = layout_view::scene::build_mask_scene(&layout_view::scene::MaskInputs {
        title: "gf_caps_ambig",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
        circuit: Some(&circuit),
        cells: Some(&ambig_cells),
        pdk_layers: Some(&gf_pdk),
        layer_properties: None,
    })
    .expect("with-pdk mask scene builds");
    let c0_with_pdk = with_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    assert!(
        with_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c0_with_pdk)),
        "with PDK descriptor, C0 still resolves cleanly"
    );

    // Without a PDK descriptor, a shorted capacitor `C_short(top, top)` on M4
    // with an M5 landing over its `capm_via` and an unrelated enclosing M2
    // wire on `b1` underneath must match `C_short` (including its M4 bottom
    // plate) and NEVER be reassigned to `C1(top, b1)`.
    let mut short_cells = ambig_cells;
    if let Some(cell::Body::Geometry(geom)) = &mut short_cells.cells[0].body {
        geom.shapes.extend([
            shape("m2", "b1", 8800, -200, 10_600, 1600),
            shape("m4", "top", 9000, 0, 10_200, 1200),
            shape("capm", "top", 9100, 100, 10_100, 1100),
            shape("capm_via", "top", 9450, 450, 9750, 750),
            shape("m5", "top", 9400, 400, 9800, 800),
        ]);
    }
    let no_pdk_short = layout_view::scene::build_mask_scene(&layout_view::scene::MaskInputs {
        title: "gf_caps_short",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 11_000.0, 1600.0],
        circuit: Some(&ambig_circuit),
        cells: Some(&short_cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("shorted no-pdk mask scene builds");
    let c1_s = no_pdk_short
        .devices
        .iter()
        .position(|d| d.name == "C1")
        .expect("C1");
    let c_short_s = no_pdk_short
        .devices
        .iter()
        .position(|d| d.name == "C_short")
        .expect("C_short");
    let c1_s_xs: Vec<f64> = no_pdk_short
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c1_s))
        .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
        .collect();
    assert!(
        !c1_s_xs.is_empty(),
        "C1 must still own its own mask geometry in the shorted fixture"
    );
    assert!(
        c1_s_xs.iter().all(|&x| (3000.0..=4200.0).contains(&x)),
        "C_short plate must NEVER be assigned to C1: {c1_s_xs:?}"
    );
    let c_short_layers: BTreeSet<String> = no_pdk_short
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c_short_s))
        .map(|p| no_pdk_short.palette.look.layers[p.layer].name.clone())
        .collect();
    assert_eq!(
        c_short_layers,
        BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
        "C_short(top, top) resolves cleanly to its capm + M4 bottom plate"
    );
}
