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
    Geometry, Library, OpenLayers, Pin, Rect, Shape, shape::Source as ShapeSource,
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
use expansion_rust_proto::ledare::stick::{Expanded, PassedPin};
use geometry::Transform;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, Value, declared_row, value,
};
use statements_rust_proto::ledare::Statements;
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
fn finished_close_pins_child(tech: &Tech) -> (Library, Vec<u8>) {
    let child_module = close_pins_module();
    let package = Package {
        top: child_module.name.clone(),
        modules: vec![child_module],
        ..Default::default()
    };
    let fill_layers: Vec<String> = tech
        .pdk()
        .verification
        .as_option()
        .and_then(|v| v.fill.as_option())
        .map(|f| f.layers.iter().map(|l| l.layer.clone()).collect())
        .unwrap_or_default();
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
            open_layers: vec![OpenLayers {
                layers: fill_layers.clone(),
                why: "test child whose pins parent passes through".into(),
                ..Default::default()
            }],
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
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    drawing.cell.open_layers.clear();
    draw_lowering::applied::open_layers(
        &mut drawing,
        &inputs,
        &fill_layers,
        "test child whose pins parent passes through",
    )
    .expect("open child fill layers");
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
        passed: vec![
            PassedPin {
                port: "p".into(),
                contacts: vec!["x1.X1.p".into()],
                ..Default::default()
            },
            PassedPin {
                port: "q".into(),
                contacts: vec!["x1.X1.q".into()],
                ..Default::default()
            },
        ],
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
    let tech = gf180_tech();
    let (child_library, child_bytes) = finished_close_pins_child(&tech);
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
        .filter(|line| line.kind == "space")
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
    let own_spaces: Vec<(i64, i64, &str)> = with_own
        .cell
        .g13_lines
        .iter()
        .filter(|line| line.kind == "space")
        .map(|line| {
            (
                line.target_width_nm,
                line.drawn_width_nm,
                line.statement.as_str(),
            )
        })
        .collect();
    // One finding against the `pass_through` copy of q (scope="X1") and one
    // against X1's own flattened q wire (path="X1").
    assert_eq!(own_spaces, vec![(310, 290, ""), (310, 290, "")]);
}
