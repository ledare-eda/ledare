// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fingers of a tree of a cell made up for them: each finger's
//! diffusions by their places among the cell's every shape flat, shapes of
//! other layers among them; and fingers that aren't the circuit's, in
//! fingers.py's FingerError's words.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, ExternalGds, Geometry, Library, Placement, Rect as RectMessage,
    Shape as ShapeMessage, cell,
};
use circuit_rust_proto::ledare::{Device, Module, Netlist, Polarity};

use super::*;

fn shape(layer: &str, r: Rect, net: &str) -> ShapeMessage {
    ShapeMessage {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// The tree of a top cell of `shapes` alone.
fn tree_of(shapes: Vec<ShapeMessage>) -> Tree {
    let library = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("the tree reads")
}

/// A circuit of module `module`, of one NMOS M1, one finger, s, g and d.
fn package(module: &str) -> Package {
    let mosfet = Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "s".to_string(),
        device_class: "core".to_string(),
        finger_width_nm: 1000,
        length_nm: 200,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    Package {
        top: module.to_string(),
        modules: vec![Module {
            name: module.to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// An NMOS finger of gate g between its source s and drain d, after two
/// shapes of m1, which the recognition doesn't read.
fn shapes() -> Vec<ShapeMessage> {
    vec![
        shape("m1", rect(0, 5000, 500, 5500), "w"),
        shape("m1", rect(1000, 5000, 1500, 5500), "w"),
        shape("diff", rect(0, 0, 500, 1000), "s"),
        shape("diff", rect(500, 0, 700, 1000), ""),
        shape("diff", rect(700, 0, 1200, 1000), "d"),
        shape("poly", rect(500, -300, 700, 1300), "g"),
        shape("nplus", rect(-100, -100, 1300, 1100), ""),
    ]
}

/// The finger's source and drain diffusions are named by their places among
/// every shape of the cell flat, the two of m1 before them counted, as
/// fingers.py's `Cell.flat` counts them.
#[test]
fn a_finger_s_diffusions_by_their_places_among_every_shape() {
    let found = of_tree(&tree_of(shapes()), &package("top"), &LayoutRules::default())
        .expect("the circuit's fingers");
    let fingers: Vec<(&str, usize, usize)> = (found.iter())
        .map(|f| (f.device.as_str(), f.source_diffusion, f.drain_diffusion))
        .collect();
    assert_eq!(fingers, [("M1", 2, 4)]);
}

/// Of a circuit without the cell's module, the fingers aren't the
/// circuit's, in fingers.py's FingerError's words.
#[test]
fn fingers_that_aren_t_the_circuit_s() {
    let Err(Refused::Fingers(error)) = of_tree(
        &tree_of(shapes()),
        &package("other"),
        &LayoutRules::default(),
    ) else {
        panic!("the fingers aren't the circuit's");
    };
    assert_eq!(
        error.to_string(),
        "top: its fingers aren't the schematic's MOSFETs':\n  top: the circuit has no module top"
    );
}

/// The pre-4b full-package recognition kept as reference: clones every
/// module of `package` and hands them all to `fingers::recognised`, of cells
/// that record no finger.
fn reference_of_tree(tree: &Tree, package: &Package) -> Result<Vec<Found>, Refused> {
    let rules = LayoutRules::default();
    let classes = Classes::of(&rules);
    let mut held = Vec::new();
    let mut last: Option<(std::rc::Rc<str>, Arc<str>)> = None;
    for (index, shape) in tree.flat(0).enumerate() {
        let shape = shape.map_err(|Overflow| Refused::Overflow)?;
        let message = shape.message(tree);
        if !reads_layer(&message.layer, &classes) {
            continue;
        }
        let path = match &last {
            Some((of, path)) if **of == *shape.path => path.clone(),
            _ => {
                let path: Arc<str> = Arc::from(&*shape.path);
                last = Some((shape.path.clone(), path.clone()));
                path
            }
        };
        held.push(FlatShape::of(index, path, shape.rect, message));
    }
    let flat: Vec<fingers::Flat<'_>> = held
        .iter()
        .map(|s| fingers::Flat {
            path: &s.path,
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
            scope: &s.scope,
        })
        .collect();
    let walked: Vec<(std::rc::Rc<str>, usize)> = tree.walk(0, "").collect();
    let walk: Vec<fingers::Placed<'_>> = walked
        .iter()
        .map(|(path, at)| {
            let external = tree.external(*at).is_some();
            fingers::Placed {
                path,
                name: tree.name(*at),
                external,
                dummies: if external {
                    Vec::new()
                } else {
                    dummies(tree, *at)
                },
                fingers: Vec::new(),
            }
        })
        .collect();
    let found = fingers::recognised(&flat, &walk, &modules(package), &classes);
    let mut found = found.map_err(|problems| {
        Refused::Fingers(FingerError {
            cell: tree.name(0).to_string(),
            problems,
        })
    })?;
    for finger in &mut found {
        finger.source_diffusion = held[finger.source_diffusion].index;
        finger.drain_diffusion = held[finger.drain_diffusion].index;
    }
    Ok(found)
}

fn mosfet_device(name: &str, g: &str, s: &str, d: &str, pmos: bool, fingers: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: s.to_string(),
            device_class: "core".to_string(),
            polarity: if pmos {
                Polarity::PMOS.into()
            } else {
                Polarity::NMOS.into()
            },
            finger_width_nm: 1000,
            length_nm: 200,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn finger_shapes(x0: i64, g: &str, s: &str, d: &str, pmos: bool) -> Vec<ShapeMessage> {
    let mut out = vec![
        shape("diff", rect(x0, 0, x0 + 500, 1000), s),
        shape("diff", rect(x0 + 500, 0, x0 + 700, 1000), ""),
        shape("diff", rect(x0 + 700, 0, x0 + 1200, 1000), d),
        shape("poly", rect(x0 + 500, -300, x0 + 700, 1300), g),
        shape(
            if pmos { "pplus" } else { "nplus" },
            rect(x0 - 100, -100, x0 + 1300, 1100),
            "",
        ),
    ];
    if pmos {
        out.push(shape("nwell", rect(x0 - 200, -400, x0 + 1400, 1400), ""));
    }
    out
}

/// Seeded differential holding `of_tree_with_modules` and `of_tree` to the
/// old full-package scan across distinct/repeated cells, external cells,
/// unplaced modules, duplicate module names (last-wins), non-netlist
/// modules, missing modules, dummies, channel errors and finger count
/// errors.
#[test]
fn of_tree_with_modules_matches_full_package_reference_on_seeded_trees() {
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = || -> usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    let (mut ok_count, mut err_count, mut dup_count, mut ext_count) = (0usize, 0, 0, 0);
    for seed in 0..200usize {
        let n_cells = 1 + (next() % 5);
        let mut cells: Vec<CellMessage> = Vec::new();
        let mut mods: Vec<Module> = Vec::new();
        let mut placements: Vec<Placement> = Vec::new();

        // Add unrelated unplaced modules that should never affect results.
        for u in 0..(next() % 4) {
            mods.push(Module {
                name: format!("unplaced_{u}"),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices: vec![mosfet_device("MU", "gu", "su", "du", false, 1)],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }

        for i in 0..n_cells {
            let cname = format!("c_{i}");
            let mode = next() % 10;
            let pmos = next() % 2 == 1;
            if mode == 0 {
                // External GDS cell (skipped whether module is present or not).
                ext_count += 1;
                cells.push(CellMessage {
                    name: cname.clone(),
                    body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                        gds: b"gds".to_vec(),
                        cell: "ext".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                if next() % 2 == 0 {
                    mods.push(Module {
                        name: cname.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![mosfet_device("M_EXT", "g", "s", "d", false, 99)],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                }
            } else {
                let mut cshapes = finger_shapes(0, "g0", "s0", "d0", pmos);
                let mut dummies_list = Vec::new();
                if mode == 1 {
                    // Add a cell dummy finger too.
                    cshapes.extend(finger_shapes(2000, "gd", "sd", "sd", pmos));
                    dummies_list.push(mosfet_device("MD", "gd", "sd", "sd", pmos, 1));
                } else if mode == 2 {
                    // Wrong gate net on channel -> FingerError.
                    cshapes = finger_shapes(0, "wrong_g", "s0", "d0", pmos);
                }
                cells.push(CellMessage {
                    name: cname.clone(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes: cshapes,
                        dummies: dummies_list,
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                let expected_fingers = if mode == 3 { 2 } else { 1 };
                let real_mod = Module {
                    name: cname.clone(),
                    body: match mode {
                        4 => None,
                        5 => Some(module::Body::Cards(Box::default())),
                        _ => Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![mosfet_device(
                                "M1",
                                "g0",
                                "s0",
                                "d0",
                                pmos,
                                expected_fingers,
                            )],
                            ..Default::default()
                        }))),
                    },
                    ..Default::default()
                };
                if mode == 6 {
                    // Missing module -> FingerError.
                } else if mode == 7 {
                    // Duplicate module name: decoy first (wrong gate), real last.
                    dup_count += 1;
                    mods.push(Module {
                        name: cname.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![mosfet_device("M1", "decoy_g", "s0", "d0", pmos, 1)],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    mods.push(real_mod);
                } else if mode == 8 {
                    // Duplicate module name: real first, wrong last (last wins -> error).
                    dup_count += 1;
                    mods.push(real_mod);
                    mods.push(Module {
                        name: cname.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![mosfet_device("M1", "wrong_last", "s0", "d0", pmos, 1)],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                } else {
                    mods.push(real_mod);
                }
            }
            // Place cell once or twice.
            let copies = 1 + (next() % 2);
            for copy in 0..copies {
                placements.push(Placement {
                    name: format!("X{i}_{copy}"),
                    cell: cname.clone(),
                    x: (i as i64 * 2 + copy as i64) * 5000,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                });
            }
        }

        cells.push(CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements,
                ..Default::default()
            }))),
            ..Default::default()
        });
        if next() % 12 != 0 {
            mods.push(Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            });
        }
        let library = Library {
            top: "top".to_string(),
            cells,
            ..Default::default()
        };
        let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
        let pkg = Package {
            top: "top".to_string(),
            modules: mods,
            ..Default::default()
        };
        let by_name: HashMap<&str, &Module> =
            pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect();

        let expected = reference_of_tree(&tree, &pkg);
        let actual_shared = of_tree_with_modules(&tree, &by_name, &LayoutRules::default());
        let actual_pkg = of_tree(&tree, &pkg, &LayoutRules::default());
        assert_eq!(actual_shared, expected, "seed {seed} (with_modules)");
        assert_eq!(actual_pkg, expected, "seed {seed} (of_tree)");
        match expected {
            Ok(_) => ok_count += 1,
            Err(_) => err_count += 1,
        }
    }
    assert!(ok_count >= 20, "ok_count={ok_count}");
    assert!(err_count >= 100, "err_count={err_count}");
    assert!(dup_count >= 20, "dup_count={dup_count}");
    assert!(ext_count >= 20, "ext_count={ext_count}");
}

/// Reading many siblings against one shared module map clones only the
/// modules placed in each tree (and once per distinct placed cell name),
/// never the rest of the package.
#[test]
fn of_tree_with_modules_clones_only_placed_modules() {
    const N: usize = 5_000;
    let mods: Vec<Module> = (0..N)
        .map(|k| Module {
            name: format!("m_{k}"),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![mosfet_device("M1", "g0", "s0", "d0", false, 1)],
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let pkg = Package {
        top: "m_0".to_string(),
        modules: mods,
        ..Default::default()
    };
    let by_name: HashMap<&str, &Module> =
        pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect();

    // 100 distinct single-cell siblings each clone only their own 1 module.
    CLONED_MODULES.with(|c| c.set(0));
    for k in 0..100usize {
        let name = format!("m_{k}");
        let lib = Library {
            top: name.clone(),
            cells: vec![CellMessage {
                name,
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: finger_shapes(0, "g0", "s0", "d0", false),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tree = Tree::read(lib.encode_to_vec()).expect("valid tree");
        let found =
            of_tree_with_modules(&tree, &by_name, &LayoutRules::default()).expect("recognised");
        assert_eq!(found.len(), 1);
    }
    assert_eq!(CLONED_MODULES.with(|c| c.replace(0)), 100);

    // One cell placed 50 times in a parent clones its module once (plus the
    // parent's own module).
    let placements: Vec<Placement> = (0..50)
        .map(|k| Placement {
            name: format!("X{k}"),
            cell: "m_42".to_string(),
            x: (k as i64) * 3000,
            y: 0,
            ..Default::default()
        })
        .collect();
    let lib = Library {
        top: "m_0".to_string(),
        cells: vec![
            CellMessage {
                name: "m_42".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: finger_shapes(0, "g0", "s0", "d0", false),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "m_0".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: finger_shapes(-5000, "g0", "s0", "d0", false),
                    placements,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).expect("valid tree");
    let found = of_tree_with_modules(&tree, &by_name, &LayoutRules::default()).expect("recognised");
    assert_eq!(found.len(), 51);
    assert_eq!(CLONED_MODULES.with(|c| c.replace(0)), 2);
}

/// A block of two alike in parallel, M1 and M2, whose cell records them,
/// placed as drawn and placed mirrored and turned a quarter in a top: each
/// finger where its placement puts it, of the device that the record gives
/// there; and a record that swaps a device's size for the other's, refused
/// by the finger's path.
#[test]
fn a_placed_cells_record_stands_where_it_is_placed() {
    let entry = |r: Rect, device: &str| cell_rust_proto::ledare::DeviceRect {
        device: device.to_string(),
        rect: shape("", r, "").rect,
        ..Default::default()
    };
    let at = |x: i64| rect(500 + x, 0, 700 + x, 1000);
    let mut drawn = Vec::new();
    for x in [0, 3000] {
        for mut s in shapes() {
            let r = s.rect.get_or_insert_default();
            (r.x0, r.x1) = (r.x0 + x, r.x1 + x);
            drawn.push(s);
        }
    }
    let turned = Placement {
        name: "X2".to_string(),
        cell: "pair".to_string(),
        x: 20_000,
        y: 7_000,
        rotation: 90,
        mirror: true,
        ..Default::default()
    };
    let cell = |name: &str, geometry: Geometry| CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![
            cell(
                "pair",
                Geometry {
                    shapes: drawn,
                    fingers: vec![entry(at(3000), "M1"), entry(at(0), "M2")],
                    ..Default::default()
                },
            ),
            cell(
                "top",
                Geometry {
                    placements: vec![
                        Placement {
                            name: "X1".to_string(),
                            cell: "pair".to_string(),
                            ..Default::default()
                        },
                        turned.clone(),
                    ],
                    ..Default::default()
                },
            ),
        ],
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("the tree reads");
    let mut circuit = package("pair");
    let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body else {
        panic!("pair's netlist");
    };
    let mut second = netlist.devices[0].clone();
    second.name = "M2".to_string();
    netlist.devices.push(second);
    circuit.modules.push(Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    });
    circuit.top = "top".to_string();
    let rules = LayoutRules {
        mos_classes: vec![pdk_rust_proto::ledare::MosClassLayout {
            device_class: "core".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    for module in &mut circuit.modules {
        let Some(module::Body::Netlist(netlist)) = &mut module.body else {
            continue;
        };
        for d in &mut netlist.devices {
            if let Some(device::Kind::Mosfet(m)) = &mut d.kind {
                m.polarity = Polarity::NMOS.into();
            }
        }
    }
    let mut found: Vec<(String, String, Rect)> = (of_tree(&tree, &circuit, &rules))
        .expect("the circuit's fingers")
        .into_iter()
        .map(|f| (f.path, f.device, f.channel))
        .collect();
    found.sort();
    let moved = geometry::Transform {
        x: turned.x,
        y: turned.y,
        rotation: turned.rotation,
        mirror: turned.mirror,
    };
    let named = |path: &str, device: &str, r: Rect| (path.to_string(), device.to_string(), r);
    assert_eq!(
        found,
        [
            named("X1", "M1", at(3000)),
            named("X1", "M2", at(0)),
            named("X2", "M1", moved.rect(&at(3000))),
            named("X2", "M2", moved.rect(&at(0))),
        ]
    );

    let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body else {
        panic!("pair's netlist");
    };
    if let Some(device::Kind::Mosfet(m)) = &mut netlist.devices[1].kind {
        m.length_nm = 300;
    }
    let Err(Refused::Fingers(error)) = of_tree(&tree, &circuit, &rules) else {
        panic!("M2's finger is of another length");
    };
    assert!(
        error.problems[2].starts_with(&format!(
            "X2 (pair): channel at {} (gate g, between s and d) is recorded as a finger of M2, of \
             1000 x 300 nm, where it is drawn 1000 x 200 nm: a fault of Ledare's",
            moved.rect(&at(0))
        )),
        "{:?}",
        error.problems
    );
}
