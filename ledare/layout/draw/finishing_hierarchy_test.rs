// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `draw_finishing::cells::flat_by_instance` and end-to-end production
//! `pass_through` pin copying on scoped shapes (moved from
//! `ledare/layout/hierarchy_test.py`'s `OwnShapesByDrawingTest`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - a cell's own shape with `scope = ""` stands at `""`, while a shape
//!   carrying `scope = "X1"` stands at `"X1"`;
//! - placing a real finished child cell `X1` through `rows_placing::placement`
//!   -> `draw_rows::placed` and copying its pins through
//!   `draw_lowering::applied::said` (`pass_through`) produces `scope = "X1"`
//!   in production, flattens both the copied pins and `X1`'s own shapes under
//!   `"X1"` in `flat_by_instance`, and produces no G13 `space` finding in
//!   `draw_finishing::checked` for `X1`'s internal 290 nm pair, whereas an
//!   unscoped parent-drawn wire at the same 290 nm spacing produces one.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    EndPadStatus, Geometry, Library, Pin, Rect, RelaxationStatement, Shape,
    shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Netlist, Package, Port, module, port,
};
use draw_finishing::{Placed, cells};
use draw_inputs::{Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredInterface, AuthoredPort, AuthoredSite, Expanded,
    authored_access_leaf,
};
use geometry::Transform;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, Value, declared_row, value,
};
use statements_rust_proto::ledare::{Statement, Statements, statement};
use tech::Tech;

fn gf180_tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("read gf180mcuD descriptor");
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode gf180mcuD descriptor");
    Tech::new(pdk).expect("gf180mcuD tech")
}

fn empty_parameters() -> DynamicMessage {
    let file = FileDescriptorProto {
        name: Some("empty.proto".into()),
        message_type: vec![DescriptorProto {
            name: Some("Empty".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    })
    .expect("descriptor pool");
    DynamicMessage::new_by_name(Arc::new(pool), "Empty").expect("Empty message")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> MessageField<Rect, buffa::Inline<Rect>> {
    MessageField::some(Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn str_value(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn port_io(name: &str) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(port::Role::SIGNAL),
        ..Default::default()
    }
}

fn close_pins_module() -> Module {
    Module {
        name: "close_pins".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_io("p"), port_io("q")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p".into(), "q".into()],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Finishes a real `close_pins` child cell on `gf180mcuD` through
/// `draw_finishing::checked`, returning its `Library` and encoded bytes.
fn finished_close_pins_child() -> (Library, Vec<u8>) {
    let child_module = close_pins_module();
    let package = Package {
        top: child_module.name.clone(),
        modules: vec![child_module],
        ..Default::default()
    };
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                Shape {
                    layer: "res_mk".into(),
                    rect: rect(-1000, -1000, 2500, 4000),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                },
                Shape {
                    layer: "m3".into(),
                    net: "p".into(),
                    rect: rect(0, 0, 400, 3000),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                },
                Shape {
                    layer: "m3".into(),
                    net: "q".into(),
                    rect: rect(690, 0, 1090, 3000),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                },
            ],
            pins: vec![
                Pin {
                    net: "p".into(),
                    layer: "m3".into(),
                    rect: rect(0, 0, 400, 3000),
                    ..Default::default()
                },
                Pin {
                    net: "q".into(),
                    layer: "m3".into(),
                    rect: rect(690, 0, 1090, 3000),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("close_pins.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: gf180_tech(),
        package,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "child finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "child refusal: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("child written outputs");
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .expect("--cells output");
    let library = Library::decode_from_slice(&cells_bytes).expect("decode child Library");
    (library, cells_bytes)
}

/// Places `X1` (`close_pins`) in a parent cell through real
/// `rows_placing::placement` -> `draw_rows::placed`, then copies `X1`'s pins
/// through production `draw_lowering::applied::said` (`pass_through`).
fn placed_parent_with_pass_through(
    tag: &str,
    child_library: &Library,
    child_bytes: &[u8],
) -> (Drawing, Inputs) {
    let child_module = close_pins_module();
    let parent_module = Module {
        name: "passed_child".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_io("p"), port_io("q")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p".into(), "q".into()],
            instances: vec![Instance {
                name: "X1".into(),
                module: child_module.name.clone(),
                connections: vec![
                    Connection {
                        port: "p".into(),
                        net: "p".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "q".into(),
                        net: "q".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: parent_module.name.clone(),
        modules: vec![parent_module, child_module],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    left: vec!["X1".into()],
                    name: str_value("x1"),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("placed_child.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: gf180_tech(),
        package,
        bindings: None,
        children: Children::new([Child::new(
            child_library.clone(),
            child_bytes.to_vec(),
            "the test's child".to_string(),
        )]),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: vec![child_library.clone()],
            modules: true,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .expect("place real child row");
    let rows_msg = placed_rows
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "finishing_hierarchy_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);

    let expanded = Expanded {
        authored_interface: MessageField::some(AuthoredInterface {
            ports: vec![
                AuthoredPort {
                    name: "p".into(),
                    sites: vec![AuthoredSite {
                        leaves: vec![AuthoredAccessLeaf {
                            kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                AuthoredChildSite {
                                    contact: "x1.X1.p".into(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                AuthoredPort {
                    name: "q".into(),
                    sites: vec![AuthoredSite {
                        leaves: vec![AuthoredAccessLeaf {
                            kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                AuthoredChildSite {
                                    contact: "x1.X1.q".into(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let said = Said {
        block: tag,
        name: "placed_child.stk",
        path: OsStr::new("placed_child.stk"),
        script: false,
    };
    if let Err(refusal) = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said) {
        panic!("applied::said pass_through failed: {:?}", refusal.failure);
    }
    (drawing, inputs)
}

#[test]
fn a_copy_of_a_placed_cells_pin_is_that_cells() {
    let block = Module {
        name: "copies".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_io("p")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let geometry = Geometry {
        shapes: vec![
            Shape {
                layer: "m3".into(),
                net: "p".into(),
                rect: rect(0, 0, 280, 1000),
                ..Default::default()
            },
            Shape {
                layer: "m3".into(),
                net: "p".into(),
                rect: rect(1000, 0, 1280, 1000),
                scope: "X1".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let blocks = HashMap::from([(block.name.as_str(), &block)]);
    let found = cells::flat_by_instance(&geometry, &[], &block, &blocks).expect("flat_by_instance");
    let entries: Vec<(String, i64)> = found
        .into_iter()
        .map(|(path, shape)| (path, shape.rect.x0))
        .collect();
    assert_eq!(entries, vec![(String::new(), 0), ("X1".to_string(), 1000)]);
}

#[test]
fn pass_through_copy_of_placed_child_pin_is_scoped_to_child() {
    let (child_library, child_bytes) = finished_close_pins_child();
    let child_tree = Tree::read(child_bytes.clone()).expect("child tree");

    // 1. Production placement + `applied::said` (`pass_through`) copies X1's
    // pins onto the parent cell with `scope = "X1"`; `flat_by_instance` places
    // both the copies and X1's own wires under `"X1"`, and finishing finds no
    // G13 space violation across drawings.
    let (mut drawing, mut inputs) =
        placed_parent_with_pass_through("pass_through", &child_library, &child_bytes);
    let mut copied: Vec<(String, String)> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m3")
        .map(|s| (s.net.clone(), s.scope.clone()))
        .collect();
    copied.sort();
    assert_eq!(
        copied,
        vec![
            ("p".to_string(), "X1".to_string()),
            ("q".to_string(), "X1".to_string()),
        ]
    );
    let placement = &drawing.cell.placements[0];
    assert_eq!(placement.name, "X1");
    let placed = [Placed {
        name: placement.name.clone(),
        transform: Transform {
            x: placement.x,
            y: placement.y,
            rotation: placement.rotation,
            mirror: placement.mirror,
        },
        tree: &child_tree,
        part: None,
    }];
    let blocks = cells::blocks_of(&inputs.package);
    let parent_module = blocks[inputs.package.top.as_str()];
    let mut flat_m3: Vec<(String, String, i64)> =
        cells::flat_by_instance(&drawing.cell, &placed, parent_module, &blocks)
            .expect("flat_by_instance")
            .into_iter()
            .filter(|(_, shape)| shape.layer == "m3")
            .map(|(path, shape)| (path, shape.net, shape.rect.x0))
            .collect();
    flat_m3.sort();
    // Both the pass_through copies and X1's own shapes stand under "X1" (none
    // under "").
    assert_eq!(flat_m3.len(), 4);
    assert!(
        flat_m3.iter().all(|(path, _, _)| path == "X1"),
        "expected every m3 shape under X1, got {flat_m3:?}"
    );

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "parent finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent refusal: {:?}",
        checked.refusal
    );
    let spaces: Vec<_> = drawing
        .cell
        .g13_lines
        .iter()
        .filter(|line| {
            line.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_SPACE)
        })
        .collect();
    assert!(
        spaces.is_empty(),
        "pass_through copies of X1's pins must not produce parent space findings: {spaces:?}"
    );

    // 2. Positive control: an unscoped parent-drawn wire on p at the same
    // rectangle stands at "" in `flat_by_instance` and triggers a G13 space
    // finding (310 nm target vs 290 nm drawn) against X1's q wire.
    let (mut with_own, mut own_inputs) =
        placed_parent_with_pass_through("with_parent_wire", &child_library, &child_bytes);
    let p_rect = with_own
        .cell
        .shapes
        .iter()
        .find(|s| s.layer == "m3" && s.net == "p")
        .expect("copied p shape")
        .rect
        .clone();
    with_own.cell.shapes.push(Shape {
        layer: "m3".into(),
        net: "p".into(),
        rect: p_rect,
        source: ShapeSource::BLOCK.into(),
        scope: String::new(),
        ..Default::default()
    });
    let own_blocks = cells::blocks_of(&own_inputs.package);
    let own_parent = own_blocks[own_inputs.package.top.as_str()];
    let own_paths: Vec<String> =
        cells::flat_by_instance(&with_own.cell, &placed, own_parent, &own_blocks)
            .expect("flat_by_instance with parent wire")
            .into_iter()
            .filter(|(_, shape)| shape.layer == "m3" && shape.net == "p")
            .map(|(path, _)| path)
            .collect();
    assert_eq!(
        own_paths,
        vec!["X1".to_string(), String::new(), "X1".to_string()]
    );
    let (checked, failure) = draw_finishing::checked(&mut with_own, &mut own_inputs);
    assert!(failure.is_none(), "parent wire finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent wire refusal: {:?}",
        checked.refusal
    );
    let own_spaces: Vec<_> = with_own
        .cell
        .g13_lines
        .iter()
        .filter(|line| {
            line.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_SPACE)
        })
        .map(|line| {
            (
                line.target_width_nm,
                line.drawn_width_nm,
                line.explanation.as_known(),
            )
        })
        .collect();
    // One finding against the `pass_through` copy of q (scope="X1") and one
    // against X1's own flattened q wire (path="X1").
    assert_eq!(
        own_spaces,
        vec![
            (
                310,
                290,
                Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED)
            ),
            (
                310,
                290,
                Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED)
            ),
        ]
    );
}

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64, source: ShapeSource) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: rect(x0, y0, x1, y1),
        source: EnumValue::from(source),
        ..Default::default()
    }
}

fn ports_module(name: &str, ports: &[&str]) -> Module {
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ports.iter().map(|p| port_io(p)).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ports.iter().map(|p| (*p).into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn finish_ports_child(
    name: &str,
    ports: &[&str],
    shapes: Vec<Shape>,
    pins: Vec<Pin>,
    statements: Statements,
) -> (Module, Library, Vec<u8>) {
    let child_module = ports_module(name, ports);
    let package = Package {
        top: child_module.name.clone(),
        modules: vec![child_module.clone()],
        ..Default::default()
    };
    let mut drawing = Drawing {
        cell: Geometry {
            shapes,
            pins,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{name}.stk"))),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: gf180_tech(),
        package,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements,
    };
    for message in &inputs.statements.statements {
        let stated = statements::from_message(message).expect("decode child statement");
        let key = draw_rows::key_of(&stated);
        drawing.statements.push(draw_state::Record {
            object: draw_rows::Object::Stated(stated),
            key,
        });
    }
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{name} finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{name} refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    let written = checked.written.expect("child written outputs");
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .expect("--cells output");
    let library = Library::decode_from_slice(&cells_bytes).expect("decode child Library");
    (child_module, library, cells_bytes)
}

fn finish_single_port_child(
    name: &str,
    port: &str,
    shapes: Vec<Shape>,
    pins: Vec<Pin>,
    statements: Statements,
) -> (Module, Library, Vec<u8>) {
    finish_ports_child(name, &[port], shapes, pins, statements)
}

#[allow(clippy::too_many_arguments)]
fn place_merged_ports_parent(
    tag: &str,
    child_module: &Module,
    child_library: &Library,
    child_bytes: &[u8],
    child_ports: &[&str],
    port: &str,
    pass_through: bool,
    statements: Statements,
) -> (Drawing, Inputs, i64, i64) {
    let parent_module = Module {
        name: format!("{tag}_parent"),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_io(port)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![port.into()],
            instances: vec![Instance {
                name: "X1".into(),
                module: child_module.name.clone(),
                connections: child_ports
                    .iter()
                    .map(|child_port| Connection {
                        port: (*child_port).into(),
                        net: port.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: parent_module.name.clone(),
        modules: vec![parent_module, child_module.clone()],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    left: vec!["X1".into()],
                    name: str_value("x1"),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: gf180_tech(),
        package,
        bindings: None,
        children: Children::new([Child::new(
            child_library.clone(),
            child_bytes.to_vec(),
            "the test's child".to_string(),
        )]),
        subcells: Vec::new(),
        declarations,
        statements,
    };
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: vec![child_library.clone()],
            modules: true,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .expect("place child row");
    let rows_msg = placed_rows
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "finishing_hierarchy_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);
    let p = &drawing.cell.placements[0];
    let (dx, dy) = (p.x, p.y);
    if pass_through || !inputs.statements.statements.is_empty() {
        let expanded = Expanded {
            authored_interface: if pass_through {
                MessageField::some(AuthoredInterface {
                    ports: vec![AuthoredPort {
                        name: port.into(),
                        sites: vec![AuthoredSite {
                            leaves: vec![AuthoredAccessLeaf {
                                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                    AuthoredChildSite {
                                        contact: format!("x1.X1.{port}"),
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            } else {
                MessageField::none()
            },
            ..Default::default()
        };
        let said = Said {
            block: tag,
            name: "parent.stk",
            path: OsStr::new("parent.stk"),
            script: false,
        };
        if let Err(refusal) = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
        {
            panic!("applied::said failed: {:?}", refusal.failure);
        }
    }
    (drawing, inputs, dx, dy)
}

fn place_single_port_parent(
    tag: &str,
    child_module: &Module,
    child_library: &Library,
    child_bytes: &[u8],
    port: &str,
    pass_through: bool,
    statements: Statements,
) -> (Drawing, Inputs, i64, i64) {
    place_merged_ports_parent(
        tag,
        child_module,
        child_library,
        child_bytes,
        &[port],
        port,
        pass_through,
        statements,
    )
}

#[test]
fn parent_poly_at_child_contact_far_station_is_judged() {
    // GF180MCU D lists only m1..m5 in `layout.metals`, while `contact`'s sole
    // end-pad layer is `poly`. A child cell with a generated contact on a short
    // poly stub has no far station inside the child; when the parent extends
    // `poly` past the contact's far station (500 nm away, without overlapping
    // the contact), finishing must discover and pad the contact on `poly`.
    let (child_module, child_library, child_bytes) = finish_single_port_child(
        "poly_contact_child",
        "g",
        vec![
            shape("res_mk", "", -1000, -1000, 1000, 1000, ShapeSource::BLOCK),
            shape("poly", "g", -180, -180, 180, 200, ShapeSource::BLOCK),
            shape("contact", "g", -110, -110, 110, 110, ShapeSource::GENERATED),
            shape("m1", "g", -200, -200, 200, 200, ShapeSource::BLOCK),
        ],
        vec![Pin {
            net: "g".into(),
            layer: "m1".into(),
            rect: rect(-200, -200, 200, 200),
            ..Default::default()
        }],
        Statements::default(),
    );
    let (mut drawing, mut inputs, dx, dy) = place_single_port_parent(
        "poly_contact",
        &child_module,
        &child_library,
        &child_bytes,
        "g",
        false,
        Statements::default(),
    );
    // Parent draws unscoped poly from y = 200 to y = 1000 (spanning the
    // contact's far station at y = 500 without overlapping the contact [-110, 110]).
    drawing.cell.shapes.push(shape(
        "poly",
        "g",
        dx - 180,
        dy + 200,
        dx + 180,
        dy + 1000,
        ShapeSource::BLOCK,
    ));
    drawing.cell.pins.push(Pin {
        net: "g".into(),
        layer: "poly".into(),
        rect: rect(dx - 180, dy + 200, dx + 180, dy + 1000),
        ..Default::default()
    });
    let (checked, failure, passes) = draw_finishing::checked_pad_passes(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "parent finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[1]
            .cuts
            .iter()
            .any(|c| c.layer == "contact" && c.net == "g"),
        "EndPads pass must discover the foreign poly contact: {:?}",
        passes[1].cuts
    );
    let poly_outcomes: Vec<_> = drawing
        .cell
        .end_pad_outcomes
        .iter()
        .filter(|o| o.metal == "poly")
        .collect();
    assert_eq!(
        poly_outcomes.len(),
        1,
        "expected 1 poly outcome: {poly_outcomes:?}"
    );
    assert_eq!(
        poly_outcomes[0].status.as_known(),
        Some(EndPadStatus::END_PAD_DRAWN),
        "expected parent to draw poly end pad on foreign contact: {:?}",
        poly_outcomes[0]
    );
    assert!(
        drawing
            .cell
            .shapes
            .iter()
            .any(|s| s.layer == "poly" && s.relaxed_strip),
        "expected parent to add a poly relaxed strip"
    );
}

#[test]
fn enclosure_pad_discovers_neighboring_foreign_cut_in_later_round() {
    // Child has via1 [-130, 130] and via2 [190, 450] on a common m2 strip
    // [-190, 510] x [0, 280] (60 nm end enclosure, short of GF180MCU D's 70 nm
    // relaxed enclosure). Parent draws m2 overlapping only via1; Pass 1 grows
    // via1's m2 enclosure to x = 200, overlapping via2 by 10 nm, so via2 must
    // be discovered in a later round and enclosed to x >= 520.
    let child_statements = Statements {
        statements: vec![
            Statement {
                kind: Some(statement::Kind::LeastEnclosures(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m2".into()],
                        why: "child leaves m2 at 60 nm enclosure".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastWidths(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m2".into()],
                        why: "child keeps m2 at 280 nm width".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (child_module, child_library, child_bytes) = finish_single_port_child(
        "enc_cascade_child",
        "p",
        vec![
            shape("res_mk", "", -1000, -1000, 2000, 2000, ShapeSource::BLOCK),
            shape("m1", "p", -200, -60, 200, 340, ShapeSource::BLOCK),
            shape("via1", "p", -130, 10, 130, 270, ShapeSource::GENERATED),
            shape("m2", "p", -190, 0, 510, 280, ShapeSource::BLOCK),
            shape("via2", "p", 190, 10, 450, 270, ShapeSource::GENERATED),
            shape("m3", "p", 120, -60, 520, 340, ShapeSource::BLOCK),
        ],
        vec![Pin {
            net: "p".into(),
            layer: "m2".into(),
            rect: rect(-190, 0, 130, 280),
            ..Default::default()
        }],
        child_statements,
    );
    // Keep parent m2 at 280 nm width so via1's m2 side enclosure stays at 10 nm
    // (< 15 nm relaxed), causing Pass 1 to grow via1's m2 pad to x = 200.
    let parent_statements = Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::LeastWidths(Box::new(
                RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m2".into()],
                    why: "parent keeps m2 at 280 nm width".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut drawing, mut inputs, dx, dy) = place_single_port_parent(
        "enc_cascade",
        &child_module,
        &child_library,
        &child_bytes,
        "p",
        false,
        parent_statements,
    );
    // Parent m2 overlaps via1 [-130, 130] only, stopping 60 nm short of via2 [190, 450].
    drawing.cell.shapes.push(shape(
        "m2",
        "p",
        dx - 600,
        dy,
        dx + 130,
        dy + 280,
        ShapeSource::BLOCK,
    ));
    drawing.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m2".into(),
        rect: rect(dx - 600, dy, dx - 300, dy + 280),
        ..Default::default()
    });
    let (checked, failure, passes) = draw_finishing::checked_pad_passes(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "parent finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    let pass0_layers: Vec<&str> = passes[0].cuts.iter().map(|c| c.layer.as_str()).collect();
    assert!(
        pass0_layers.contains(&"via1") && pass0_layers.contains(&"via2"),
        "Pass 1 must discover both via1 and via2: {pass0_layers:?}"
    );
    let max_m2_x1 = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m2" && s.relaxed_strip)
        .map(|s| s.rect.as_option().expect("rect").x1)
        .max()
        .expect("expected m2 relaxed enclosure strips");
    assert!(
        max_m2_x1 >= dx + 520,
        "expected via2 m2 relaxed enclosure to reach {}, got {max_m2_x1}",
        dx + 520
    );
    let unexplained_enc: Vec<_> = drawing
        .cell
        .g13_lines
        .iter()
        .filter(|l| {
            l.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_ENCLOSURE)
                && l.explanation.as_known()
                    == Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED)
        })
        .collect();
    assert!(
        unexplained_enc.is_empty(),
        "expected no unexplained enclosure finding, got {unexplained_enc:?}"
    );
}

#[test]
fn end_pad_discovers_neighboring_foreign_cut_in_later_round() {
    // Child has two via1 cuts on an L-shaped 280 nm m1 wire:
    //   via1 #1: [-130, 130] x [-130, 130] on horizontal branch [-950, 190] x [-140, 140]
    //            (left far station x = -630)
    //   via1 #2: [-130, 130] x [690, 950] on vertical branch [-140, 140] x [140, 1010]
    //            (bottom far station y = 190; end_pad_reach = 520 -> search box
    //            starts at y = 170)
    // Parent m1 [-1200, -550] x [-140, 140] covers via1 #1's left far station
    // (-630) while standing 30 nm below via1 #2's initial search box (y = 170).
    // Round 1 pads via1 #1 to [-190, 190] x [-200, 200], which enters via1 #2's
    // search box and covers via1 #2's bottom far station (y = 190), so round 2
    // must discover and pad via1 #2 as well.
    let child_statements = Statements {
        statements: vec![
            Statement {
                kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m1".into()],
                    why: "child leaves m1 unpadded".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastEnclosures(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m1".into()],
                        why: "child leaves m1 at 60 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastWidths(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m1".into()],
                        why: "child keeps m1 at 280 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (child_module, child_library, child_bytes) = finish_single_port_child(
        "pad_cascade_child",
        "p",
        vec![
            shape("res_mk", "", -1500, -1000, 1500, 1500, ShapeSource::BLOCK),
            shape("m1", "p", -950, -140, 190, 140, ShapeSource::BLOCK),
            shape("m1", "p", -140, 140, 140, 1010, ShapeSource::BLOCK),
            shape("via1", "p", -130, -130, 130, 130, ShapeSource::GENERATED),
            shape("via1", "p", -130, 690, 130, 950, ShapeSource::GENERATED),
            shape("m2", "p", -200, -200, 200, 1050, ShapeSource::BLOCK),
        ],
        vec![Pin {
            net: "p".into(),
            layer: "m1".into(),
            rect: rect(-950, -140, -550, 140),
            ..Default::default()
        }],
        child_statements,
    );
    let parent_statements = Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::LeastWidths(Box::new(
                RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m1".into()],
                    why: "parent keeps m1 at 280 nm".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut drawing, mut inputs, dx, dy) = place_single_port_parent(
        "pad_cascade",
        &child_module,
        &child_library,
        &child_bytes,
        "p",
        false,
        parent_statements,
    );
    drawing.cell.shapes.push(shape(
        "m1",
        "p",
        dx - 1200,
        dy - 140,
        dx - 550,
        dy + 140,
        ShapeSource::BLOCK,
    ));
    drawing.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m1".into(),
        rect: rect(dx - 1200, dy - 140, dx - 950, dy + 140),
        ..Default::default()
    });
    let (checked, failure, passes) = draw_finishing::checked_pad_passes(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "parent finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    let pass1_y0s: Vec<i64> = passes[1]
        .cuts
        .iter()
        .filter(|c| c.layer == "via1")
        .map(|c| c.rect.y0 - dy)
        .collect();
    assert!(
        pass1_y0s.contains(&-130) && pass1_y0s.contains(&690),
        "EndPads pass must discover both via1 cuts across rounds: {pass1_y0s:?}; outcomes={:?}",
        drawing.cell.end_pad_outcomes
    );
    let outcome_y0s: Vec<(i64, Option<EndPadStatus>)> = drawing
        .cell
        .end_pad_outcomes
        .iter()
        .filter(|o| o.metal == "m1")
        .map(|o| {
            let cut = o.cut.as_option().expect("cut");
            let r = cut.rect.as_option().expect("rect");
            (r.y0 - dy, o.status.as_known())
        })
        .collect();
    assert!(
        outcome_y0s.contains(&(-130, Some(EndPadStatus::END_PAD_DRAWN)))
            && outcome_y0s.contains(&(690, Some(EndPadStatus::END_PAD_DRAWN))),
        "expected both via1 cuts padded on m1 across rounds, got {outcome_y0s:?}"
    );
}

#[test]
fn pass_through_copy_does_not_trigger_parent_end_pad_or_enclosure() {
    // Child has a generated via2 whose 310 nm m3 pin (above GF180MCU D's 280 nm
    // least width so G13 widening adds no parent strip, yet narrow enough for
    // end pads and short of 70 nm relaxed end enclosures) runs horizontally
    // with `no_end_pads` and `least_enclosures` in the child. Passing that pin
    // through (`pass_through` -> `scope = "X1"`) must not cause the parent to
    // pad or relax enclosures on the child's via2; an unscoped parent shape at
    // the same rectangle (positive control) must do both.
    let child_statements = Statements {
        statements: vec![
            Statement {
                kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m3".into()],
                    why: "child leaves m3 unpadded".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastEnclosures(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m3".into()],
                        why: "child leaves m3 at 60 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (child_module, child_library, child_bytes) = finish_single_port_child(
        "pt_via_child",
        "p",
        vec![
            shape("res_mk", "", -1000, -1000, 2000, 2000, ShapeSource::BLOCK),
            shape("m2", "p", -200, -200, 200, 200, ShapeSource::BLOCK),
            shape("via2", "p", -130, -130, 130, 130, ShapeSource::GENERATED),
            shape("m3", "p", -190, -155, 1000, 155, ShapeSource::BLOCK),
        ],
        vec![Pin {
            net: "p".into(),
            layer: "m3".into(),
            rect: rect(-190, -155, 1000, 155),
            ..Default::default()
        }],
        child_statements,
    );

    // 1. pass_through copy carries scope = "X1": parent owns neither enclosure
    // nor end pad on the child's via2.
    let (mut drawing, mut inputs, dx, dy) = place_single_port_parent(
        "pt_via",
        &child_module,
        &child_library,
        &child_bytes,
        "p",
        true,
        Statements::default(),
    );
    let (checked, failure, passes) = draw_finishing::checked_pad_passes(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "parent finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "parent refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[0].cuts.is_empty() && passes[1].cuts.is_empty(),
        "pass_through copy must not discover foreign cuts: enc={:?} pad={:?}",
        passes[0].cuts,
        passes[1].cuts
    );
    assert!(
        drawing.cell.end_pad_outcomes.is_empty(),
        "pass_through copy must produce no parent end_pad_outcomes: {:?}",
        drawing.cell.end_pad_outcomes
    );
    assert!(
        !drawing.cell.shapes.iter().any(|s| s.relaxed_strip),
        "pass_through copy must add no parent relaxed strips"
    );

    // 2. Positive control: an unscoped parent m3 shape at the same rectangle
    // owns the child's via2 and pads it.
    let (mut with_own, mut own_inputs, dx2, dy2) = place_single_port_parent(
        "pt_via_own",
        &child_module,
        &child_library,
        &child_bytes,
        "p",
        true,
        Statements::default(),
    );
    assert_eq!((dx, dy), (dx2, dy2));
    with_own.cell.shapes.push(shape(
        "m3",
        "p",
        dx2 - 190,
        dy2 - 155,
        dx2 + 1000,
        dy2 + 155,
        ShapeSource::BLOCK,
    ));
    let (checked, failure, passes) =
        draw_finishing::checked_pad_passes(&mut with_own, &mut own_inputs);
    assert!(failure.is_none(), "positive control failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "positive control refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[0].cuts.iter().any(|c| c.layer == "via2")
            && passes[1].cuts.iter().any(|c| c.layer == "via2"),
        "unscoped parent m3 must discover child via2 in both passes"
    );
    assert!(
        with_own
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m3" && o.status.as_known() == Some(EndPadStatus::END_PAD_DRAWN)),
        "unscoped parent m3 must draw end pad on child via2: outcomes={:?}; shapes={:?}; p={:?}",
        with_own.cell.end_pad_outcomes,
        with_own.cell.shapes,
        with_own.cell.placements
    );

    // 3. A 280 nm child pin held at minimum width by the child's `least_widths`
    // statement:
    // - When another net's m3 blocks G13 widening in the parent, the parent
    //   draws only the scoped `pass_through` copy (`scope = "X1"`), so the
    //   parent owns neither enclosure nor end pad on the child's via2.
    // - When the parent has room to widen the 280 nm copy, G13's width pass
    //   draws the widening strip under the passing cell (`scope = ""`, per
    //   docs/internal/decisions/signoff.md), and EndPads discovers and judges
    //   the child's via2 so finishing matches `records.rs`.
    let narrow_child_statements = Statements {
        statements: vec![
            Statement {
                kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m3".into()],
                    why: "child leaves m3 unpadded".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastEnclosures(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m3".into()],
                        why: "child leaves m3 at 60 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastWidths(Box::new(
                    RelaxationStatement {
                        nets: vec!["p".into()],
                        layers: vec!["m3".into()],
                        why: "child holds m3 at 280 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (narrow_mod, narrow_lib, narrow_bytes) = finish_single_port_child(
        "pt_narrow_via_child",
        "p",
        vec![
            shape("res_mk", "", -1000, -1000, 2000, 2000, ShapeSource::BLOCK),
            shape("m2", "p", -200, -200, 200, 200, ShapeSource::BLOCK),
            shape("via2", "p", -130, -130, 130, 130, ShapeSource::GENERATED),
            shape("m3", "p", -190, -140, 1000, 140, ShapeSource::BLOCK),
        ],
        vec![Pin {
            net: "p".into(),
            layer: "m3".into(),
            rect: rect(-190, -140, 1000, 140),
            ..Default::default()
        }],
        narrow_child_statements,
    );

    // 3a. Widening blocked in parent by neighboring m3 on net `q` (280 nm space
    // on both sides -> no room to widen): parent adds no strips and no outcomes.
    let (mut blocked_pt, mut blocked_inputs, bdx, bdy) = place_single_port_parent(
        "pt_narrow_blocked",
        &narrow_mod,
        &narrow_lib,
        &narrow_bytes,
        "p",
        true,
        Statements::default(),
    );
    blocked_inputs.package.modules[0].ports.push(port_io("q"));
    if let Some(module::Body::Netlist(netlist)) = &mut blocked_inputs.package.modules[0].body {
        netlist.nets.push("q".into());
    }
    blocked_pt.cell.shapes.push(shape(
        "m3",
        "q",
        bdx - 190,
        bdy + 420,
        bdx + 1560,
        bdy + 700,
        ShapeSource::BLOCK,
    ));
    blocked_pt.cell.shapes.push(shape(
        "m3",
        "q",
        bdx - 190,
        bdy - 700,
        bdx + 1560,
        bdy - 420,
        ShapeSource::BLOCK,
    ));
    blocked_pt.cell.shapes.push(shape(
        "m3",
        "q",
        bdx + 1280,
        bdy - 700,
        bdx + 1560,
        bdy + 700,
        ShapeSource::BLOCK,
    ));
    blocked_pt.cell.pins.push(Pin {
        net: "q".into(),
        layer: "m3".into(),
        rect: rect(bdx + 1280, bdy - 700, bdx + 1560, bdy + 700),
        ..Default::default()
    });
    let (checked, failure, passes) =
        draw_finishing::checked_pad_passes(&mut blocked_pt, &mut blocked_inputs);
    assert!(failure.is_none(), "blocked narrow pt failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "blocked narrow pt refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[0].cuts.is_empty() && passes[1].cuts.is_empty(),
        "unwidened 280 nm pass_through copy must not discover foreign cuts: enc={:?} pad={:?}",
        passes[0].cuts,
        passes[1].cuts
    );
    assert!(
        blocked_pt.cell.end_pad_outcomes.is_empty(),
        "unwidened 280 nm pass_through copy must produce no parent end_pad_outcomes: {:?}",
        blocked_pt.cell.end_pad_outcomes
    );

    // 3b. Widening unblocked in parent: parent's width pass emits its own
    // unscoped widening strip, so EndPads discovers and judges the child's via2.
    let (mut widened_pt, mut widened_inputs, _, _) = place_single_port_parent(
        "pt_narrow_widened",
        &narrow_mod,
        &narrow_lib,
        &narrow_bytes,
        "p",
        true,
        Statements::default(),
    );
    let (checked, failure, passes) =
        draw_finishing::checked_pad_passes(&mut widened_pt, &mut widened_inputs);
    assert!(failure.is_none(), "widened narrow pt failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "widened narrow pt refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[1].cuts.iter().any(|c| c.layer == "via2"),
        "parent widening strip on 280 nm pass_through copy must enroll child via2 in EndPads"
    );
    assert!(
        widened_pt
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m3" && o.status.as_known() == Some(EndPadStatus::END_PAD_DRAWN)),
        "parent widening strip must cause EndPads to judge child via2: {:?}",
        widened_pt.cell.end_pad_outcomes
    );
}

#[test]
fn parent_bridge_creating_child_via_end_is_judged_and_passes_signoff() {
    // Child has a generated `via1` [-130, 130] x [-130, 130] on an isolated m1
    // landing [-190, 190] x [-140, 140] (with a long leg down to y = -2500) and
    // a disconnected same-net m1 line [420, 1200] x [-140, 140] (230 nm gap,
    // also with a leg down to y = -2500), connected on m2.
    // The child alone has no end candidate at `via1` (zero end_pad_outcomes).
    let child_statements = || Statements {
        statements: vec![
            Statement {
                kind: Some(statement::Kind::LeastWidths(Box::new(
                    RelaxationStatement {
                        nets: vec!["p1".into(), "p2".into()],
                        layers: vec!["m1".into()],
                        why: "child keeps m1 at 280 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastEnclosures(Box::new(
                    RelaxationStatement {
                        nets: vec!["p1".into()],
                        layers: vec!["m1".into()],
                        why: "child keeps m1 at 60 nm".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Statement {
                kind: Some(statement::Kind::LeastSpaces(Box::new(
                    RelaxationStatement {
                        nets: vec!["p1".into(), "p2".into()],
                        layers: vec!["m1".into()],
                        why: "child keeps m1 pieces 230-240 nm apart".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (child_module, child_library, child_bytes) = finish_ports_child(
        "bridged_via_child",
        &["p1", "p2"],
        vec![
            shape("res_mk", "", -1000, -1000, 2000, 1500, ShapeSource::BLOCK),
            // Port p1: isolated landing on via1 (520 x 280 nm = 0.1456 um^2 >= min area,
            // stops at x = 330 < 630 far station).
            shape("m1", "p1", -190, -140, 330, 140, ShapeSource::BLOCK),
            shape("via1", "p1", -130, -130, 130, 130, ShapeSource::GENERATED),
            shape("m2", "p1", -200, -200, 200, 200, ShapeSource::BLOCK),
            // Port p2: separate m1 line past via1 (230 nm gap) covering far station x = 630.
            shape("m1", "p2", 560, -140, 1200, 140, ShapeSource::BLOCK),
        ],
        vec![
            Pin {
                net: "p1".into(),
                layer: "m1".into(),
                rect: rect(-190, -140, 330, 140),
                ..Default::default()
            },
            Pin {
                net: "p2".into(),
                layer: "m1".into(),
                rect: rect(560, -140, 1200, 140),
                ..Default::default()
            },
        ],
        child_statements(),
    );
    let child_tree = Tree::read(child_bytes.clone()).expect("child tree");
    assert!(
        child_tree.geometry(0).end_pad_outcomes.is_empty(),
        "child alone must have no end_pad_outcomes on the isolated via1"
    );

    let parent_statements = || Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::LeastWidths(Box::new(
                RelaxationStatement {
                    nets: vec!["p".into()],
                    layers: vec!["m1".into()],
                    why: "parent keeps m1 at 280 nm".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Case A: local parent bridge [330, 600] joins the two child m1 pieces
    // while stopping 30 nm short of the 630 nm far station. The parent must
    // judge and pad the newly created end on `via1`.
    let (mut local_draw, mut local_inputs, dx, dy) = place_merged_ports_parent(
        "bridge_local_unblocked",
        &child_module,
        &child_library,
        &child_bytes,
        &["p1", "p2"],
        "p",
        false,
        parent_statements(),
    );
    local_draw.cell.shapes.push(shape(
        "m1",
        "p",
        dx + 330,
        dy - 140,
        dx + 600,
        dy + 140,
        ShapeSource::BLOCK,
    ));
    local_draw.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m1".into(),
        rect: rect(dx + 330, dy - 140, dx + 600, dy + 140),
        ..Default::default()
    });
    let (checked, failure, passes) =
        draw_finishing::checked_pad_passes(&mut local_draw, &mut local_inputs);
    assert!(failure.is_none(), "local bridge failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "local bridge refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[1].cuts.iter().any(|c| c.layer == "via1"),
        "EndPads must enroll bridged child via1"
    );
    assert!(
        local_draw
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m1" && o.status.as_known() == Some(EndPadStatus::END_PAD_DRAWN)),
        "parent must pad the via1 end created by its local bridge: {:?}",
        local_draw.cell.end_pad_outcomes
    );

    // Case B: same local parent bridge [330, 600], but another net `q` blocks
    // `via1`'s pad with spacing. Finishing records a parent-scoped blocker,
    // `records::records` preserves it, and `guidelines::problems` accepts a
    // DMF.5 marker at `via1` with zero unrecorded-blocker sign-off errors.
    let (mut blocked_draw, mut blocked_inputs, bdx, bdy) = place_merged_ports_parent(
        "bridge_local_blocked",
        &child_module,
        &child_library,
        &child_bytes,
        &["p1", "p2"],
        "p",
        false,
        parent_statements(),
    );
    blocked_inputs.package.modules[0].ports.push(port_io("q"));
    if let Some(module::Body::Netlist(netlist)) = &mut blocked_inputs.package.modules[0].body {
        netlist.nets.push("q".into());
    }
    blocked_draw.cell.shapes.push(shape(
        "m1",
        "p",
        bdx + 330,
        bdy - 140,
        bdx + 600,
        bdy + 140,
        ShapeSource::BLOCK,
    ));
    blocked_draw.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m1".into(),
        rect: rect(bdx + 330, bdy - 140, bdx + 600, bdy + 140),
        ..Default::default()
    });
    // Net `q` stands 260 nm above m1 [-140, 140] (y = 400..680), clearing the
    // drawn m1 cleanly while blocking `via1`'s pad (y1 = 200 -> gap 200 < 260).
    blocked_draw.cell.shapes.push(shape(
        "m1",
        "q",
        bdx - 300,
        bdy + 400,
        bdx + 300,
        bdy + 680,
        ShapeSource::BLOCK,
    ));
    blocked_draw.cell.pins.push(Pin {
        net: "q".into(),
        layer: "m1".into(),
        rect: rect(bdx - 300, bdy + 400, bdx + 300, bdy + 680),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut blocked_draw, &mut blocked_inputs);
    assert!(failure.is_none(), "blocked bridge failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "blocked bridge refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        blocked_draw
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m1"
                && o.status.as_known() == Some(EndPadStatus::END_PAD_BLOCKED)
                && !o.why.is_empty()),
        "parent must record a blocker on the bridged via1 end: {:?}",
        blocked_draw.cell.end_pad_outcomes
    );
    let written = checked.written.expect("parent written outputs");
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .expect("--cells output");
    let tree = Tree::read(cells_bytes).expect("read parent Tree");
    let tech = gf180_tech();
    let signoff = signoff_records::records(&tree, &tech).expect("signoff records");
    let top_cell = tree.name(0).to_string();
    let drc_report = drc_report_rust_proto::ledare::DrcReport {
        cell: top_cell.clone(),
        guidelines: vec![drc_proto::drc::Rule {
            name: "DMF.5_Via1_Metal1".into(),
            guideline: "DMF.5".into(),
            kind: 1.into(),
            violations: vec![drc_proto::drc::Violation {
                places: vec![drc_proto::drc::Place {
                    cell: top_cell,
                    role: "polygon".into(),
                    value: "box".into(),
                    bounds_nm: MessageField::some(drc_proto::drc::Rect {
                        x0: bdx - 130,
                        y0: bdy - 130,
                        x1: bdx + 130,
                        y1: bdy + 130,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        guideline_findings: 1,
        guideline_origins: vec![drc_report_rust_proto::ledare::GuidelineOrigin {
            source: ShapeSource::GENERATED.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let problems = guidelines::problems(
        &drc_report,
        &[],
        guidelines::Package {
            judged: &["DMF.5"],
            matched: &[],
            relaxed_widths: &[],
            end_pads: &["DMF.5"],
        },
        Some(&signoff),
    )
    .expect("guidelines::problems");
    assert!(
        problems.is_empty(),
        "sign-off must accept the parent blocker on the bridged via1 end: {problems:?}; end_pads={:?}",
        signoff.end_pads
    );

    // Case C: remote parent bridge at y = -2500 (2,500 nm below `via1`, well
    // outside `end_pad_reach` = 520 nm) joins the two child m1 legs. The child
    // alone has no end at `via1` (`p1`'s vertical leg is 540 nm wide > 2 * 260
    // nm so it is not a narrow `-y` line, stops at x = -270 outside the `-x`
    // corridor [-630, -280], and `p2` at x = 620..1200 is a separate
    // component). Once the parent bridges them at y = -2500, the assembled
    // component covers x = 630 and the parent must enroll and pad `via1`.
    let (remote_child_module, remote_child_library, remote_child_bytes) = finish_ports_child(
        "remote_bridged_via_child",
        &["p1", "p2"],
        vec![
            shape("res_mk", "", -1000, -3000, 2000, 1500, ShapeSource::BLOCK),
            // Port p1: landing on via1 + 540 nm wide vertical leg.
            shape("m1", "p1", -190, -140, 190, 140, ShapeSource::BLOCK),
            shape("m1", "p1", -270, -2500, 270, -140, ShapeSource::BLOCK),
            shape("via1", "p1", -130, -130, 130, 130, ShapeSource::GENERATED),
            shape("m2", "p1", -200, -200, 200, 200, ShapeSource::BLOCK),
            // Port p2: separate m1 line covering far station x = 630 + leg.
            shape("m1", "p2", 620, -140, 1200, 140, ShapeSource::BLOCK),
            shape("m1", "p2", 920, -2500, 1200, -140, ShapeSource::BLOCK),
        ],
        vec![
            Pin {
                net: "p1".into(),
                layer: "m1".into(),
                rect: rect(-270, -2500, 270, -140),
                ..Default::default()
            },
            Pin {
                net: "p2".into(),
                layer: "m1".into(),
                rect: rect(920, -2500, 1200, -140),
                ..Default::default()
            },
        ],
        child_statements(),
    );
    let remote_child_tree = Tree::read(remote_child_bytes.clone()).expect("remote child tree");
    assert!(
        remote_child_tree.geometry(0).end_pad_outcomes.is_empty(),
        "remote child alone must have no end_pad_outcomes on via1"
    );
    let (mut remote_draw, mut remote_inputs, rdx, rdy) = place_merged_ports_parent(
        "bridge_remote",
        &remote_child_module,
        &remote_child_library,
        &remote_child_bytes,
        &["p1", "p2"],
        "p",
        false,
        parent_statements(),
    );
    remote_draw.cell.shapes.push(shape(
        "m1",
        "p",
        rdx + 270,
        rdy - 2500,
        rdx + 920,
        rdy - 2220,
        ShapeSource::BLOCK,
    ));
    remote_draw.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m1".into(),
        rect: rect(rdx + 270, rdy - 2500, rdx + 920, rdy - 2220),
        ..Default::default()
    });
    let (checked, failure, passes) =
        draw_finishing::checked_pad_passes(&mut remote_draw, &mut remote_inputs);
    assert!(failure.is_none(), "remote bridge failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "remote bridge refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        passes[1].cuts.iter().any(|c| c.layer == "via1"),
        "EndPads must enroll remotely bridged child via1"
    );
    assert!(
        remote_draw
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m1" && o.status.as_known() == Some(EndPadStatus::END_PAD_DRAWN)),
        "parent must pad the via1 end created by its remote bridge: {:?}",
        remote_draw.cell.end_pad_outcomes
    );

    // Case D: same remote parent bridge at y = -2500 (outside sign-off's 2 um
    // local search window), but net `q` blocks `via1`'s pad with spacing.
    // Finishing records a parent-scoped blocker, `signoff_records::records`
    // must still see the merged conductor and preserve the blocker, and
    // `guidelines::problems` must accept the DMF.5 marker with zero errors.
    let (mut remote_blocked_draw, mut remote_blocked_inputs, rbdx, rbdy) =
        place_merged_ports_parent(
            "bridge_remote_blocked",
            &remote_child_module,
            &remote_child_library,
            &remote_child_bytes,
            &["p1", "p2"],
            "p",
            false,
            parent_statements(),
        );
    remote_blocked_inputs.package.modules[0]
        .ports
        .push(port_io("q"));
    if let Some(module::Body::Netlist(netlist)) = &mut remote_blocked_inputs.package.modules[0].body
    {
        netlist.nets.push("q".into());
    }
    remote_blocked_draw.cell.shapes.push(shape(
        "m1",
        "p",
        rbdx + 270,
        rbdy - 2500,
        rbdx + 920,
        rbdy - 2220,
        ShapeSource::BLOCK,
    ));
    remote_blocked_draw.cell.pins.push(Pin {
        net: "p".into(),
        layer: "m1".into(),
        rect: rect(rbdx + 270, rbdy - 2500, rbdx + 920, rbdy - 2220),
        ..Default::default()
    });
    remote_blocked_draw.cell.shapes.push(shape(
        "m1",
        "q",
        rbdx - 300,
        rbdy + 400,
        rbdx + 300,
        rbdy + 680,
        ShapeSource::BLOCK,
    ));
    remote_blocked_draw.cell.pins.push(Pin {
        net: "q".into(),
        layer: "m1".into(),
        rect: rect(rbdx - 300, rbdy + 400, rbdx + 300, rbdy + 680),
        ..Default::default()
    });
    let (checked, failure) =
        draw_finishing::checked(&mut remote_blocked_draw, &mut remote_blocked_inputs);
    assert!(
        failure.is_none(),
        "remote blocked bridge failure: {failure:?}"
    );
    assert_eq!(
        checked.terminal, "freeze",
        "remote blocked bridge refusal: {:?}, steps: {:?}",
        checked.refusal, checked.steps
    );
    assert!(
        remote_blocked_draw
            .cell
            .end_pad_outcomes
            .iter()
            .any(|o| o.metal == "m1"
                && o.status.as_known() == Some(EndPadStatus::END_PAD_BLOCKED)
                && !o.why.is_empty()),
        "parent must record a blocker on the remotely bridged via1 end: {:?}",
        remote_blocked_draw.cell.end_pad_outcomes
    );
    let written = checked.written.expect("remote blocked written outputs");
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .expect("--cells output");
    let tree = Tree::read(cells_bytes).expect("read remote blocked parent Tree");
    let signoff = signoff_records::records(&tree, &tech).expect("remote signoff records");
    assert!(
        signoff.end_pads.iter().any(|e| e.metal == "m1"
            && e.status.as_known() == Some(EndPadStatus::END_PAD_BLOCKED)
            && !e.why.is_empty()),
        "sign-off records must preserve parent blocker across remote bridge: {:?}",
        signoff.end_pads
    );
    let top_cell = tree.name(0).to_string();
    let drc_report = drc_report_rust_proto::ledare::DrcReport {
        cell: top_cell.clone(),
        guidelines: vec![drc_proto::drc::Rule {
            name: "DMF.5_Via1_Metal1".into(),
            guideline: "DMF.5".into(),
            kind: 1.into(),
            violations: vec![drc_proto::drc::Violation {
                places: vec![drc_proto::drc::Place {
                    cell: top_cell,
                    role: "polygon".into(),
                    value: "box".into(),
                    bounds_nm: MessageField::some(drc_proto::drc::Rect {
                        x0: rbdx - 130,
                        y0: rbdy - 130,
                        x1: rbdx + 130,
                        y1: rbdy + 130,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        guideline_findings: 1,
        guideline_origins: vec![drc_report_rust_proto::ledare::GuidelineOrigin {
            source: ShapeSource::GENERATED.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let problems = guidelines::problems(
        &drc_report,
        &[],
        guidelines::Package {
            judged: &["DMF.5"],
            matched: &[],
            relaxed_widths: &[],
            end_pads: &["DMF.5"],
        },
        Some(&signoff),
    )
    .expect("guidelines::problems");
    assert!(
        problems.is_empty(),
        "sign-off must accept parent blocker on remotely bridged via1 end: {problems:?}; end_pads={:?}",
        signoff.end_pads
    );
}
