// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of row_cells.rs: a placed cell's shapes named as layout.py's
// `_flat` names them, its box as `Cell.bbox` makes it, and what the request
// carries of the rows of cells, as `_row_children` found it. draw_test.py
// holds them to the Python on rows of cells' command lines.

use super::*;
use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Cell, ExternalGds, Geometry, Library, Rect as RectMessage};
use circuit_rust_proto::ledare::{Connection, Netlist};
use placement_rust_proto::ledare::rows::{DeclaredFrame, DeclaredRow, declared_row};
use rows::text::Value;

type Inline = MessageField<RectMessage, buffa::Inline<RectMessage>>;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Inline {
    MessageField::some(RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn shape(layer: &str, net: &str, x: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect(x, 0, x + 10, 10),
        ..Default::default()
    }
}

fn placed(name: &str, cell: &str, x: i64) -> PlacementMessage {
    PlacementMessage {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        ..Default::default()
    }
}

fn drawn(name: &str, geometry: Geometry) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

/// A tree of `cells`, its top `top`.
fn tree(top: &str, cells: Vec<Cell>) -> Tree {
    let library = Library {
        cells,
        top: top.to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("the cells make a tree")
}

/// An instance of a module: its name, its module's and its connections,
/// port to net.
type Instanced<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// A module `name` of `instances`.
fn module(name: &str, instances: &[Instanced]) -> Module {
    Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: instances
                .iter()
                .map(|(name, of, connections)| Instance {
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
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// rows/testdata/cells.txtpb's double, of ports a and y and a net m of its
/// own, which places unit as U1, a to a and y to m, and as U2, a to m and
/// y to y; and unit, of ports a and y and a net n of its own.
fn double() -> (Tree, Vec<Module>) {
    let unit = drawn(
        "unit",
        Geometry {
            shapes: vec![
                shape("m1", "a", 0),
                shape("m1", "y", 20),
                shape("m1", "n", 40),
            ],
            ..Default::default()
        },
    );
    let double = drawn(
        "double",
        Geometry {
            shapes: vec![
                shape("m1", "a", 0),
                shape("m1", "m", 20),
                shape("poly", "", 40),
            ],
            placements: vec![placed("U1", "unit", 100), placed("U2", "unit", 200)],
            ..Default::default()
        },
    );
    let modules = vec![
        module(
            "double",
            &[
                ("U1", "unit", &[("a", "a"), ("y", "m")]),
                ("U2", "unit", &[("a", "m"), ("y", "y")]),
            ],
        ),
        module("unit", &[]),
    ];
    (tree("double", vec![double, unit]), modules)
}

fn blocks(modules: &[Module]) -> HashMap<&str, &Module> {
    modules.iter().map(|m| (m.name.as_str(), m)).collect()
}

fn nets(shapes: &[Shape]) -> Vec<&str> {
    shapes.iter().map(|s| s.net.as_str()).collect()
}

fn outer(ports: &[(&str, &str)]) -> HashMap<String, String> {
    ports
        .iter()
        .map(|(p, n)| (p.to_string(), n.to_string()))
        .collect()
}

#[test]
fn a_blocks_nets_are_named_as_flat_names_them() {
    // X3, a double from in to out: its ports by the nets that they join,
    // its own net by its path, and each unit's by its instance's
    // connections in double, its own net by its path below X3's.
    let (tree, modules) = double();
    let blocks = blocks(&modules);
    let found = flattened(
        &tree,
        0,
        blocks["double"],
        "X3/",
        &outer(&[("a", "in"), ("y", "out")]),
        &blocks,
        0,
    )
    .unwrap_or_else(|_| panic!("flattened"));
    assert_eq!(
        nets(&found),
        [
            "in", "X3/m", "", // double's own
            "in", "X3/m", "X3/U1/n", // U1
            "X3/m", "out", "X3/U2/n", // U2
        ]
    );
    // Each where its instance puts it.
    let x0: Vec<i64> = found.iter().map(|s| s.rect.x0).collect();
    assert_eq!(x0, [0, 20, 40, 100, 120, 140, 200, 220, 240]);
}

#[test]
fn a_subcell_placed_in_a_cell_is_transparent() {
    // A cell that places the subcell s, whose shape on a is the cell's own,
    // named as the cell's are, and whose unit is placed at its own path.
    let s = drawn(
        "t/s",
        Geometry {
            shapes: vec![shape("m1", "a", 0)],
            placements: vec![placed("U1", "unit", 50)],
            subcell: true,
            ..Default::default()
        },
    );
    let unit = drawn(
        "unit",
        Geometry {
            shapes: vec![shape("m1", "n", 0)],
            ..Default::default()
        },
    );
    let top = drawn(
        "t",
        Geometry {
            placements: vec![placed("s", "t/s", 1000)],
            ..Default::default()
        },
    );
    let tree = tree("t", vec![top, s, unit]);
    let modules = vec![module("t", &[("U1", "unit", &[])]), module("unit", &[])];
    let blocks = blocks(&modules);
    let found = flattened(
        &tree,
        0,
        blocks["t"],
        "X1/",
        &outer(&[("a", "in")]),
        &blocks,
        0,
    )
    .unwrap_or_else(|_| panic!("flattened"));
    assert_eq!(nets(&found), ["in", "X1/U1/n"]);
    let x0: Vec<i64> = found.iter().map(|s| s.rect.x0).collect();
    assert_eq!(x0, [1000, 1050]);
}

#[test]
fn a_cell_drawn_elsewhere_is_its_pins() {
    // Its GDS's message states its pins, which stand as shapes of it and
    // bound its box.
    let external = Cell {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            pins: vec![Pin {
                net: "a".to_string(),
                layer: "m2".to_string(),
                rect: rect(5, 5, 15, 25),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree("ext", vec![external]);
    let modules = vec![module("ext", &[])];
    let blocks = blocks(&modules);
    let found = flattened(
        &tree,
        0,
        blocks["ext"],
        "X1/",
        &outer(&[("a", "in")]),
        &blocks,
        0,
    )
    .unwrap_or_else(|_| panic!("flattened"));
    assert_eq!(nets(&found), ["in"]);
    assert_eq!(found[0].layer, "m2");
    let bbox = bounds(&tree, 0, 0).unwrap_or_else(|_| panic!("bounded"));
    assert_eq!(bbox, Rect::new(5, 5, 15, 25));
}

#[test]
fn a_cells_instance_that_its_block_lacks_is_refused_in_the_pythons_words() {
    let (tree, mut modules) = double();
    modules[0] = module("double", &[("U1", "unit", &[("a", "a"), ("y", "m")])]);
    let blocks = blocks(&modules);
    let Err(Unplaced::Refused(words)) =
        flattened(&tree, 0, blocks["double"], "X3/", &outer(&[]), &blocks, 0)
    else {
        panic!("U2 is no instance of double's");
    };
    assert_eq!(words, "double has no instance 'U2' (its instances: U1)");
}

#[test]
fn a_cells_box_holds_its_shapes_its_pins_and_its_cells() {
    let (made, _) = double();
    assert_eq!(
        bounds(&made, 0, 0).unwrap_or_else(|_| panic!("bounded")),
        Rect::new(0, 0, 250, 10)
    );
    // A pin past its shapes bounds it too.
    let pinned = tree(
        "pinned",
        vec![drawn(
            "pinned",
            Geometry {
                shapes: vec![shape("m1", "a", 0)],
                pins: vec![Pin {
                    net: "a".to_string(),
                    layer: "m1".to_string(),
                    rect: rect(0, 0, 10, 40),
                    ..Default::default()
                }],
                ..Default::default()
            },
        )],
    );
    assert_eq!(
        bounds(&pinned, 0, 0).unwrap_or_else(|_| panic!("bounded")),
        Rect::new(0, 0, 10, 40)
    );
    let empty = tree_of_empty();
    let Err(Unplaced::Refused(words)) = bounds(&empty, 0, 0) else {
        panic!("an empty cell is refused");
    };
    assert_eq!(words, "nothing is empty");
}

fn tree_of_empty() -> Tree {
    tree("nothing", vec![drawn("nothing", Geometry::default())])
}

/// A child of `library`'s, as `--child-cells` gives one.
fn child(library: Library) -> child_cells::Child {
    let bytes = library.encode_to_vec();
    child_cells::Child::new(library, bytes, "//t's layout".to_string())
}

fn library(top: &str, names: &[&str]) -> Library {
    Library {
        cells: names
            .iter()
            .map(|n| drawn(n, Geometry::default()))
            .collect(),
        top: top.to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    }
}

/// Declarations of rows of cells, each its instances.
fn rows_of_cells(rows: &[&[&str]]) -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows: rows
                .iter()
                .map(|names| DeclaredRow {
                    row: Some(declared_row::Row::Instances(Box::new(
                        placement_rust_proto::ledare::rows::Instances {
                            left: names.iter().map(|n| n.to_string()).collect(),
                            name: MessageField::some(rows::messages::value_message(&Value::Str(
                                "stages".to_string(),
                            ))),
                            source: Some("b.stk:3".to_string()),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn the_cells_carried_are_each_top_once_in_the_order_found() {
    // X3 (double), X1 (unit) and X2 (unit) again: the Libraries of double
    // and unit, once each, in the order that their instances were found.
    let top = module(
        "top",
        &[
            ("X1", "unit", &[]),
            ("X2", "unit", &[]),
            ("X3", "double", &[]),
        ],
    );
    let mut children = Children::new([
        child(library("unit", &["unit"])),
        child(library("double", &["double", "unit"])),
    ]);
    let found = carried(
        &rows_of_cells(&[&["X3", "X1"], &["X2"]]),
        &top,
        None,
        &mut children,
        &[],
        "sky130A",
    )
    .unwrap_or_else(|_| panic!("carried"));
    let tops: Vec<&str> = found.cells.iter().map(|c| c.top.as_str()).collect();
    assert_eq!(tops, ["double", "unit"]);
    assert!(found.modules);
    // No row of cells: nothing carried.
    let none = carried_of_none(&top, &mut children);
    assert!(none.cells.is_empty() && !none.modules && none.subcells.is_empty());
    // A module whose cells aren't given: refused after the row's source.
    let mut lone = Children::new([child(library("double", &["double", "unit"]))]);
    let Err(Failed::Refused(words)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        None,
        &mut lone,
        &[],
        "sky130A",
    ) else {
        panic!("X1's cells aren't given");
    };
    assert!(
        words.starts_with(
            "top: b.stk:3: instances('X1', name='stages'): X1: no cells of its \
                           module, unit, are given."
        ),
        "{words}"
    );
}

fn carried_of_none(top: &Module, children: &mut Children) -> Carried {
    carried(
        &Declarations::default(),
        top,
        None,
        children,
        &[],
        "sky130A",
    )
    .unwrap_or_else(|_| panic!("carried"))
}

fn checked_child_for_policy(
    field: &str,
    target_label: &str,
    lib: &Library,
    port_name: &str,
    can_leave_open: bool,
) -> child_cells::Child {
    use physical_interface_rust_proto::ledare::{
        CanonicalRegion, InterfaceIdentity, InterfacePin, InterfacePort, PhysicalInterface,
        RegionSlab, YInterval,
    };
    let bytes = lib.encode_to_vec();
    let tree = Tree::read(bytes.clone()).expect("tree");
    let fp = physical_interface::top_cell_fingerprint(&tree).expect("fingerprint");
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: target_label.to_string(),
            top_cell: lib.top.clone(),
            pdk: lib.pdk.clone(),
            pdk_rules_digest: "pdk-digest".to_string(),
            cell_fingerprint: fp,
            declarations_digest: format!("decl-{field}"),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 10,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: port_name.to_string(),
            can_leave_open,
            pins: vec![InterfacePin {
                key: format!("{port_name}:0"),
                layer: "m1".to_string(),
                region: MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: 0,
                        x1: 10,
                        y_intervals: vec![YInterval {
                            y0: 0,
                            y1: 10,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = physical_interface::expected_identity_of(&iface).expect("expected identity");
    child_cells::Child::with_binding(
        lib.clone(),
        bytes,
        format!("{target_label}'s layout"),
        child_cells::ChildBinding {
            field: field.to_string(),
            target_label: target_label.to_string(),
            interface: Some(iface),
            expected: Some(expected),
        },
    )
}

#[test]
fn schematic_bindings_resolve_identical_geometry_by_explicit_field_and_reject_wrong_field() {
    use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};

    let top = module("top", &[("X1", "unit", &[])]);
    let unit_lib = library("unit", &["unit"]);
    // Two child bindings with identical geometry (`unit`) but distinct policies
    // on fields `primary` and `alternate`.
    let primary = checked_child_for_policy("primary", "//pkg:unit_a", &unit_lib, "a", false);
    let alternate = checked_child_for_policy("alternate", "//pkg:unit_b", &unit_lib, "a", true);
    let mut children = Children::new([primary, alternate]);

    // Unqualified lookup without bindings refuses the ambiguous interface pair.
    let Err(Failed::Refused(ambiguous)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        None,
        &mut children,
        &[],
        "sky130A",
    ) else {
        panic!("expected ambiguous interface pair without bindings to fail");
    };
    assert!(ambiguous.contains("unit"), "{ambiguous}");

    // With SchematicBindings naming `X1 -> primary`, placement resolves unambiguously.
    let bindings = SchematicBindings {
        module: "top".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "primary".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        Some(&bindings),
        &mut children,
        &[],
        "sky130A",
    )
    .expect("explicit field resolves unambiguously");
    assert_eq!(found.cells.len(), 1);
    assert_eq!(found.cells[0].top, "unit");

    // Supplying a wrong field name fails loudly instead of falling back to of_module.
    let wrong_bindings = SchematicBindings {
        module: "top".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "wrong_field".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut single = Children::new([checked_child_for_policy(
        "primary",
        "//pkg:unit_a",
        &unit_lib,
        "a",
        false,
    )]);
    let Err(Failed::Refused(err)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        Some(&wrong_bindings),
        &mut single,
        &[],
        "sky130A",
    ) else {
        panic!("wrong child_field must fail loudly");
    };
    assert!(err.contains("wrong_field"), "{err}");

    // Omitting `X1` from SchematicBindings.instances fails loudly.
    let missing_bindings = SchematicBindings {
        module: "top".to_string(),
        instances: vec![],
        ..Default::default()
    };
    let Err(Failed::Refused(missing)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        Some(&missing_bindings),
        &mut single,
        &[],
        "sky130A",
    ) else {
        panic!("missing instance in SchematicBindings must fail loudly");
    };
    assert!(missing.contains("X1"), "{missing}");

    // Stale pdk_rules_digest is refused when active PDK descriptor digest is set on Children.
    single.set_pdk_rules_digest("other-pdk-digest".to_string());
    let Err(Failed::Refused(stale)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        Some(&bindings),
        &mut single,
        &[],
        "sky130A",
    ) else {
        panic!("stale pdk_rules_digest must be refused");
    };
    assert!(stale.contains("pdk_rules_digest"), "{stale}");

    // Even when SchematicBindings is omitted (unqualified of_module), a checked child whose
    // `can_leave_open` was mutated while retaining the original expectation is refused.
    let base_child = checked_child_for_policy("primary", "//pkg:unit_a", &unit_lib, "a", false);
    let mut binding = base_child.binding().unwrap().clone();
    binding.interface.as_mut().unwrap().ports[0].can_leave_open = true;
    let mutated_child = child_cells::Child::with_binding(
        unit_lib.clone(),
        unit_lib.encode_to_vec(),
        "//pkg:unit_a's layout".to_string(),
        binding,
    );
    let mut unqual_children = Children::new([mutated_child]);
    let Err(Failed::Refused(unqual_err)) = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        None,
        &mut unqual_children,
        &[],
        "sky130A",
    ) else {
        panic!("unqualified lookup must reject mutated checked interface");
    };
    assert!(unqual_err.contains("interface_digest"), "{unqual_err}");

    // When SchematicBindings names child fields for a parent with two distinct unambiguous
    // modules, but Children carries only unqualified libraries (`!has_field_bindings()`),
    // both `carried` (resolve_child_instance) and `resolve_child_instance_readonly` succeed.
    let two_top = module("top", &[("X1", "unit_a", &[]), ("X2", "unit_b", &[])]);
    let lib_a = library("unit_a", &["unit_a"]);
    let lib_b = library("unit_b", &["unit_b"]);
    let mut unqual_two = Children::new([
        child_cells::Child::new(
            lib_a.clone(),
            lib_a.encode_to_vec(),
            "//pkg:a's layout".to_string(),
        ),
        child_cells::Child::new(
            lib_b.clone(),
            lib_b.encode_to_vec(),
            "//pkg:b's layout".to_string(),
        ),
    ]);
    assert!(!unqual_two.has_field_bindings());
    let two_bindings = SchematicBindings {
        module: "top".to_string(),
        instances: vec![
            InstanceBinding {
                name: "X1".to_string(),
                child_field: "first".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "X2".to_string(),
                child_field: "second".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let carried_two = carried(
        &rows_of_cells(&[&["X1", "X2"]]),
        &two_top,
        Some(&two_bindings),
        &mut unqual_two,
        &[],
        "sky130A",
    )
    .expect("SchematicBindings with unqualified unambiguous children must succeed");
    assert_eq!(carried_two.cells.len(), 2);
    assert_eq!(
        resolve_child_instance_readonly(
            "X1",
            "unit_a",
            "sky130A",
            Some(&two_bindings),
            &unqual_two
        ),
        Ok(0)
    );
    assert_eq!(
        resolve_child_instance_readonly(
            "X2",
            "unit_b",
            "sky130A",
            Some(&two_bindings),
            &unqual_two
        ),
        Ok(1)
    );

    // Empty-field checked child binding (`field == ""`) keeps `has_field_bindings() == false`
    // and still runs full checked-interface validation on unqualified lookup.
    let empty_field_valid = checked_child_for_policy("", "//pkg:unit_a", &unit_lib, "a", false);
    let mut empty_field_children = Children::new([empty_field_valid]);
    assert!(!empty_field_children.has_field_bindings());
    let found_empty = carried(
        &rows_of_cells(&[&["X1"]]),
        &top,
        Some(&bindings),
        &mut empty_field_children,
        &[],
        "sky130A",
    )
    .expect("empty-field checked binding resolves via validated of_module");
    assert_eq!(found_empty.cells.len(), 1);
}

/// A chain of `levels` cells within cells: C<levels> at the top, placing
/// C<levels - 1> as `inside`, down to C0, each a shape on its net n; and
/// each's module.
fn chain(levels: usize) -> (Tree, Vec<Module>) {
    let mut cells = Vec::new();
    let mut modules = Vec::new();
    for i in (0..=levels).rev() {
        let name = format!("C{i}");
        let below = (i > 0).then(|| format!("C{}", i - 1));
        cells.push(drawn(
            &name,
            Geometry {
                shapes: vec![shape("m1", "n", 0)],
                placements: below
                    .iter()
                    .map(|cell| placed("inside", cell, 500))
                    .collect(),
                ..Default::default()
            },
        ));
        modules.push(Module {
            name,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: below
                    .into_iter()
                    .map(|module| Instance {
                        name: "inside".to_string(),
                        module,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    (tree(&format!("C{levels}"), cells), modules)
}

#[test]
fn a_hierarchy_is_walked_to_its_limit_and_refused_at_it() {
    // By the walk's own count, at the same depth in every form, its shapes
    // and its box alike; a hierarchy far past it refused, its stack never
    // deeper than the limit.
    for (levels, refused) in [(LEVELS - 1, false), (LEVELS, true), (100_000, true)] {
        let (tree, modules) = chain(levels);
        let blocks = blocks(&modules);
        let top = blocks[format!("C{levels}").as_str()];
        let found = flattened(&tree, 0, top, "X1/", &outer(&[]), &blocks, 0);
        let boxed = bounds(&tree, 0, 0);
        if !refused {
            let shapes = found.unwrap_or_else(|_| panic!("{levels} levels flattened"));
            assert_eq!(shapes.len(), levels + 1);
            assert!(boxed.is_ok(), "{levels} levels bounded");
            continue;
        }
        for result in [found.map(|_| ()), boxed.map(|_| ())] {
            let Err(Unplaced::Raised(class, words)) = result else {
                panic!("{levels} levels refused");
            };
            assert_eq!(
                (class, words.as_str()),
                ("RecursionError", "maximum recursion depth exceeded")
            );
        }
    }
}

#[test]
fn a_coordinate_past_64_bits_is_refused_in_the_pythons_words() {
    // unit's shape at the far right, which double places further right:
    // its shapes and its box, each as `Shape.transformed` and `Cell.bbox`
    // raised it.
    let unit = drawn(
        "unit",
        Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: rect(i64::MAX - 1000, 0, i64::MAX - 1, 10),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let double = drawn(
        "double",
        Geometry {
            placements: vec![placed("U1", "unit", 2000)],
            ..Default::default()
        },
    );
    let tree = tree("double", vec![double, unit]);
    let modules = vec![
        module("double", &[("U1", "unit", &[])]),
        module("unit", &[]),
    ];
    let blocks = blocks(&modules);
    let words = cell_tree::Overflow.to_string();
    let found = flattened(&tree, 0, blocks["double"], "X1/", &outer(&[]), &blocks, 0);
    for result in [found.map(|_| ()), bounds(&tree, 0, 0).map(|_| ())] {
        let Err(Unplaced::Raised(class, said)) = result else {
            panic!("past 64 bits refused");
        };
        assert_eq!((class, said.as_str()), ("OverflowError", words.as_str()));
    }
}
