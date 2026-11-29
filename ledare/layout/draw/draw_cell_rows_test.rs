// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests rows of cells (`Instances` declarations) through
//! `rows_placing::placement`, `draw_rows::placed`, `draw_lowering::lowered`,
//! `draw_lowering::applied::{applied, placed_again}`, and
//! `draw_finishing::checked` (moved from `ledare/layout/cell_rows_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - cells stand where the rows' placement puts them, mirrored and turned;
//! - cells move with the rows placed again, in the drawing and in its
//!   snapshot, and shapes added before routing make widening fail;
//! - applying a lowered result that widens the gap moves the cells while
//!   keeping drawn metal;
//! - a real CP-SAT solve that widens the gap moves the upper cell's pins and
//!   metal so the via lands between the pin and the moved bar;
//! - a row of MIM cells carries `object_crosses` through placement and into
//!   the lowering's first request;
//! - an omitted instance is refused by `draw_finishing::checked`, and missing,
//!   conflicting, wrong-PDK, or duplicate instances are refused before any
//!   instance is placed.

use std::collections::{HashMap, HashSet};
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
    Cell, Geometry, Library, OpenLayers, Pin, Shape, cell, shape::Source as ShapeSource,
};
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkResistor, Polarity, Port,
    device, module, port,
};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::{
    Graph, Junction, NativeAccess, Node, Pin as GraphPin, Segment, Spacing, SpatialOrder, Via,
    native_access, node, pin, segment, spatial_order,
};
use lowering_rust_proto::ledare::lowering::{
    Choices, Drawn, Owned, Result as LoweringResult, result,
};
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::{Contact, Rows};
use placement_rust_proto::ledare::rows::{
    Again, At, Declarations, DeclaredFrame, DeclaredRow, Gaps, Instances, PlaceRequest, Placed,
    Resistors, Taps, Transistors, Turn, Value, declared_row, place_result, value,
};
use statements_rust_proto::ledare::{Statement, Statements, statement};
use tech::{LeastRows, Tech};

const SINGLE_CUTS_WHY: &str = "the supply's landing and the output's access on the PMOS \
    stand too near for the lowering to prove two cuts' pads \
    apart on both: with vdd's one cut, y's vias hold two";

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

fn tech_of(env_var: &str) -> Tech {
    let pdk = Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK descriptor");
    Tech::new(pdk).expect("PDK tech")
}

fn inverter_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("INVERTER_GRAPH")).expect("decode inverter graph")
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

fn str_value(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn rect_msg(
    r: Rect,
) -> MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>> {
    MessageField::some(cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

fn rect_of(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.expect("rect set");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn placement_transform(p: &cell_rust_proto::ledare::Placement) -> Transform {
    Transform {
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    }
}

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn inverter_module(tech: &Tech, w_um: i64) -> Module {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let pmos = core.pmos.as_option().expect("core pmos");
    let nmos = core.nmos.as_option().expect("core nmos");
    let length_nm = pmos.min_length_nm.max(nmos.min_length_nm);
    let w_nm = w_um * 1_000;
    Module {
        name: format!("inverter_{w_um}um"),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "vdd".into(), "vss".into(), "y".into()],
            devices: vec![
                Device {
                    name: "MN".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vss".into(),
                        b: "vss".into(),
                        cell: nmos.cell.clone(),
                        device_class: core.name.clone(),
                        polarity: EnumValue::from(Polarity::NMOS),
                        finger_width_nm: w_nm,
                        length_nm,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "MP".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vdd".into(),
                        b: "vdd".into(),
                        cell: pmos.cell.clone(),
                        device_class: core.name.clone(),
                        polarity: EnumValue::from(Polarity::PMOS),
                        finger_width_nm: 2 * w_nm,
                        length_nm,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn draw_inverter_cell(pdk_env: &str, w_um: i64) -> (Module, Library, Vec<u8>) {
    let tech = tech_of(pdk_env);
    let module = inverter_module(&tech, w_um);
    let package = Package {
        top: module.name.clone(),
        modules: vec![module.clone()],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vdd".into(),
                        net: "vdd".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pmos".into(),
                        left: vec!["MP".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "nmos".into(),
                        left: vec!["MN".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let statements = if tech.pdk().name == "gf180mcuD" {
        Statements {
            statements: vec![Statement {
                kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                    nets: vec!["vdd".into()],
                    why: Some(SINGLE_CUTS_WHY.into()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
    } else {
        Statements::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("inverter_rows.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements,
    };
    let tag = format!("inv_{pdk_env}_{w_um}");
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: &tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Script,
        },
        rows_placing::Carried::default(),
    )
    .expect("place inverter rows");
    let rows_msg = placed_rows.placed.rows.as_option().expect("inverter rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_cell_rows_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write inverter rows");
    let mut drawing =
        draw_rows::placed(&tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows inverter");
    let _ = std::fs::remove_file(&rows_file);

    let expanded = Expanded {
        graph: MessageField::some(inverter_graph()),
        open_layers: vec![OpenLayers {
            layers: vec!["m3".into(), "m4".into()],
            why: "a parent routes over it on m4 and lands on its pins on m3".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let said = Said {
        block: &tag,
        name: "inverter_rows.stk",
        path: OsStr::new("inverter_rows.stk"),
        script: false,
    };
    let lowered = match draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]) {
        Ok(l) => l,
        Err(refusal) => panic!("{tag}: inverter lowering failed: {:?}", refusal.failure),
    };
    if let Err(refusal) = draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    ) {
        panic!("{tag}: inverter apply failed: {:?}", refusal.failure);
    }
    if let Err(refusal) = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said) {
        panic!("{tag}: inverter said failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{tag}: finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refusal: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("inverter written files");
    let bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, b)| b.clone())
        .expect("--cells output");
    let lib = Library::decode_from_slice(&bytes).expect("decode inverter Library");
    (module, lib, bytes)
}

fn inv_connections(a: &str, y: &str) -> Vec<Connection> {
    vec![
        Connection {
            port: "a".into(),
            net: a.into(),
            ..Default::default()
        },
        Connection {
            port: "vdd".into(),
            net: "vdd".into(),
            ..Default::default()
        },
        Connection {
            port: "vss".into(),
            net: "vss".into(),
            ..Default::default()
        },
        Connection {
            port: "y".into(),
            net: y.into(),
            ..Default::default()
        },
    ]
}

fn chain_package(tech: &Tech, m1: Module, m2: Module, with_load: bool) -> Package {
    let mut devices = Vec::new();
    let mut nets = vec![
        "a".into(),
        "mid".into(),
        "vdd".into(),
        "vss".into(),
        "y".into(),
    ];
    if with_load {
        let cls = tech
            .pdk()
            .resistor_classes
            .iter()
            .find(|c| c.name == "poly_high")
            .expect("poly_high class");
        let width_nm = if cls.fixed_width_nm != 0 {
            cls.fixed_width_nm
        } else {
            cls.min_width_nm
        };
        devices.push(Device {
            name: "R1".into(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "y".into(),
                b: "vss".into(),
                body: "vss".into(),
                cell: cls.cell.clone(),
                device_class: cls.name.clone(),
                width_nm,
                length_nm: 2_000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    nets.sort();
    nets.dedup();
    let parent_name = if with_load { "loaded" } else { "chain" };
    let parent = Module {
        name: parent_name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            instances: vec![
                Instance {
                    name: "X1".into(),
                    module: m1.name.clone(),
                    connections: inv_connections("a", "mid"),
                    ..Default::default()
                },
                Instance {
                    name: "X2".into(),
                    module: m2.name.clone(),
                    connections: inv_connections("mid", "y"),
                    ..Default::default()
                },
            ],
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: parent_name.into(),
        modules: vec![parent, m1, m2],
        ..Default::default()
    }
}

fn instances_row(
    left: &[&str],
    name: &str,
    mirrored: &[&str],
    turned: &[(&str, i64)],
    source: Option<&str>,
) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::new(Instances {
            left: left.iter().map(|s| (*s).into()).collect(),
            name: str_value(name),
            mirrored: mirrored.iter().map(|s| (*s).into()).collect(),
            turned: turned
                .iter()
                .map(|&(inst, deg)| Turn {
                    instance: inst.into(),
                    degrees: deg,
                    ..Default::default()
                })
                .collect(),
            source: source.map(str::to_string),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor_row(name: &str, dev: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Resistors(Box::new(Resistors {
            left: vec![dev.into()],
            name: str_value(name),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn hand_cell(
    tech: &Tech,
    name: &str,
    ports: &[(&str, &[(&str, Rect)])],
    open_layers: &[&str],
) -> (Module, Library, Vec<u8>) {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let first_net = ports[0].0;
    let last_net = ports[ports.len() - 1].0;
    let mut nets: Vec<String> = ports.iter().map(|(n, _)| (*n).into()).collect();
    nets.sort();
    nets.dedup();
    let module = Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ports
            .iter()
            .map(|(n, _)| port_msg(n, port::Direction::OUTPUT, port::Role::SIGNAL))
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices: vec![Device {
                name: "MN".into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: first_net.into(),
                    g: first_net.into(),
                    s: last_net.into(),
                    b: last_net.into(),
                    cell: nmos.cell.clone(),
                    device_class: core.name.clone(),
                    polarity: EnumValue::from(Polarity::NMOS),
                    finger_width_nm: 1_000,
                    length_nm: nmos.min_length_nm,
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut shapes = Vec::new();
    let mut pins = Vec::new();
    for &(net, items) in ports {
        for &(layer, r) in items {
            shapes.push(Shape {
                layer: layer.into(),
                net: net.into(),
                rect: rect_msg(r),
                ..Default::default()
            });
            pins.push(Pin {
                net: net.into(),
                layer: layer.into(),
                rect: rect_msg(r),
                ..Default::default()
            });
        }
    }
    let cell = Cell {
        name: name.into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            pins,
            open_layers: vec![OpenLayers {
                layers: open_layers.iter().map(|s| (*s).into()).collect(),
                why: "test".into(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        pdk: tech.pdk().name.clone(),
        top: name.into(),
        cells: vec![cell],
        ..Default::default()
    };
    let bytes = lib.encode_to_vec();
    (module, lib, bytes)
}

fn place_with_children(
    pdk_env: &str,
    package: Package,
    rows: Vec<DeclaredRow>,
    children: Vec<(Library, Vec<u8>, String)>,
    tag: &str,
) -> (Drawing, Inputs, rows_placing::Placement) {
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    let carried_cells: Vec<Library> = children.iter().map(|(l, _, _)| l.clone()).collect();
    let child_objs: Vec<Child> = children
        .into_iter()
        .map(|(l, b, s)| Child::new(l, b, s))
        .collect();
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech_of(pdk_env),
        package,
        children: Children::new(child_objs),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let placement = rows_placing::placement(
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
            cells: carried_cells,
            modules: true,
            subcells: Vec::new(),
        },
    )
    .expect("place_with_children placement");
    let rows_msg = placement.placed.rows.as_option().expect("placed rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_cell_rows_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs, placement)
}

fn placed_row<'a>(
    placed: &'a Placed,
    name: &str,
) -> (
    &'a placed_rust_proto::ledare::rows::Row,
    &'a placement_rust_proto::ledare::rows::PlacedRow,
) {
    let rows = placed.rows.as_option().expect("rows");
    let idx = rows
        .rows
        .iter()
        .position(|r| r.name == name)
        .unwrap_or_else(|| panic!("row {name} not found"));
    (&rows.rows[idx], &placed.placed_rows[idx])
}

fn widen_first_gap(request: &PlaceRequest, rows: &Rows, delta: i64) -> Placed {
    assert_eq!(rows.rows.len(), 2, "expected 2 rows (stages, load)");
    let gap = rect_of(rows.rows[0].envelope.as_option()).y0
        - rect_of(rows.rows[1].envelope.as_option()).y1;
    let mut req = request.clone();
    req.again = MessageField::some(Again {
        at: MessageField::some(At {
            frames: vec![Gaps {
                nm: vec![gap + delta],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    match rows::messages::place(&req).result {
        Some(place_result::Result::Placed(placed)) => *placed,
        other => panic!("expected Placed on widened gap, got {other:?}"),
    }
}

fn child_bbox(lib: &Library) -> Rect {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(g)) = &top.body else {
        panic!("expected geometry cell");
    };
    let rects = g
        .shapes
        .iter()
        .map(|s| rect_of(s.rect.as_option()))
        .chain(g.pins.iter().map(|p| rect_of(p.rect.as_option())));
    Rect::bounding(rects).expect("non-empty child cell")
}

fn child_pins(lib: &Library, transform: Transform, port: &str) -> Vec<Rect> {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(g)) = &top.body else {
        panic!("expected geometry cell");
    };
    g.pins
        .iter()
        .filter(|p| p.net == port)
        .map(|p| transform.rect(&rect_of(p.rect.as_option())))
        .collect()
}

fn shape_key(s: &Shape) -> (String, Rect, String, bool) {
    (
        s.layer.clone(),
        rect_of(s.rect.as_option()),
        s.net.clone(),
        s.relaxed_strip,
    )
}

fn child_shapes_transformed(
    lib: &Library,
    transform: Transform,
    instance: &str,
    connections: &[(&str, &str)],
) -> Vec<(String, Rect, String, bool)> {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(g)) = &top.body else {
        panic!("expected geometry cell");
    };
    let net_map: HashMap<&str, &str> = connections.iter().copied().collect();
    g.shapes
        .iter()
        .map(|s| {
            let net = if s.net.is_empty() {
                String::new()
            } else if let Some(&outer) = net_map.get(s.net.as_str()) {
                outer.to_string()
            } else {
                format!("{instance}/{}", s.net)
            };
            (
                s.layer.clone(),
                transform.rect(&rect_of(s.rect.as_option())),
                net,
                s.relaxed_strip,
            )
        })
        .collect()
}

fn line_starts_whole_word<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.lines().find(|line| {
        let Some(rest) = line.strip_prefix(prefix) else {
            return false;
        };
        rest.chars()
            .next()
            .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_')
    })
}

#[test]
fn the_cells_stand_where_the_rows_put_them() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let tech = tech_of(pdk_env);
        let (m1, lib1, b1) = draw_inverter_cell(pdk_env, 1);
        let (m2, lib2, b2) = draw_inverter_cell(pdk_env, 2);
        let package = chain_package(&tech, m1.clone(), m2.clone(), false);
        let (drawing, _, placement) = place_with_children(
            pdk_env,
            package,
            vec![instances_row(
                &["X1", "X2"],
                "stages",
                &["X1"],
                &[("X2", 90)],
                None,
            )],
            vec![
                (lib1.clone(), b1, "//test:inverter_1um".into()),
                (lib2.clone(), b2, "//test:inverter_2um".into()),
            ],
            &format!("turned_{pdk_env}"),
        );
        let (row, extra) = placed_row(&placement.placed, "stages");
        let instances: HashMap<&str, &cell_rust_proto::ledare::Placement> = drawing
            .cell
            .placements
            .iter()
            .map(|p| (p.name.as_str(), p))
            .collect();
        let expected_transforms: HashMap<&str, Transform> = extra
            .placements
            .iter()
            .map(|p| (p.name.as_str(), placement_transform(p)))
            .collect();
        assert_eq!(instances.len(), expected_transforms.len());
        for (name, p) in &instances {
            assert_eq!(placement_transform(p), expected_transforms[name]);
        }
        // X1 mirrored left-to-right is (180, true); X2 turned 90 is (90, false).
        let mut rot_mirror: Vec<(&str, i32, bool)> = drawing
            .cell
            .placements
            .iter()
            .map(|p| (p.name.as_str(), p.rotation, p.mirror))
            .collect();
        rot_mirror.sort();
        assert_eq!(rot_mirror, vec![("X1", 180, true), ("X2", 90, false)]);

        let libs = HashMap::from([("X1", &lib1), ("X2", &lib2)]);
        for contact in &row.contacts {
            let parts: Vec<&str> = contact.name.split('.').collect();
            let inst_name = parts[1];
            let port_name = parts[2];
            let c_rect = rect_of(
                contact
                    .shape
                    .as_option()
                    .expect("contact shape")
                    .rect
                    .as_option(),
            );
            let pins = child_pins(
                libs[inst_name],
                placement_transform(instances[inst_name]),
                port_name,
            );
            assert!(
                pins.contains(&c_rect),
                "{pdk_env}: contact {} ({c_rect:?}) not in {pins:?}",
                contact.name
            );
        }
        let bboxes = [
            placement_transform(instances["X1"]).rect(&child_bbox(&lib1)),
            placement_transform(instances["X2"]).rect(&child_bbox(&lib2)),
        ];
        assert_eq!(
            rect_of(extra.active.as_option()),
            Rect::bounding(bboxes).expect("bounding")
        );
        assert!(drawing.cell.shapes.is_empty());
        let cell_names: HashSet<&str> = drawing
            .cell
            .placements
            .iter()
            .map(|p| p.cell.as_str())
            .collect();
        assert_eq!(
            cell_names,
            HashSet::from([m1.name.as_str(), m2.name.as_str()])
        );
    }
}

#[test]
fn the_cells_move_with_the_rows_placed_again() {
    let tech = tech_of("SKY130A");
    let (m1, lib1, b1) = draw_inverter_cell("SKY130A", 1);
    let (m2, lib2, b2) = draw_inverter_cell("SKY130A", 2);
    let make_loaded = |tag: &str| {
        let package = chain_package(&tech, m1.clone(), m2.clone(), true);
        place_with_children(
            "SKY130A",
            package,
            vec![
                instances_row(&["X1", "X2"], "stages", &["X2"], &[], None),
                resistor_row("load", "R1"),
            ],
            vec![
                (lib1.clone(), b1.clone(), "//test:inverter_1um".into()),
                (lib2.clone(), b2.clone(), "//test:inverter_2um".into()),
            ],
            tag,
        )
    };

    let (mut drawing, inputs, placement) = make_loaded("loaded_move");
    let before: HashMap<String, Transform> = drawing
        .cell
        .placements
        .iter()
        .map(|p| (p.name.clone(), placement_transform(p)))
        .collect();
    let expected_before = HashMap::from([
        (
            "X1".to_string(),
            Transform {
                x: -1_210,
                y: 5_400,
                rotation: 0,
                mirror: false,
            },
        ),
        (
            "X2".to_string(),
            Transform {
                x: 1_210,
                y: 5_400,
                rotation: 180,
                mirror: true,
            },
        ),
    ]);
    assert_eq!(before, expected_before);

    // Pre-widening snapshot check against independent expectations: the load
    // row's own shapes plus each child cell's shapes at its initial transform,
    // and the literal extent from base Python `cell_rows_test.py`.
    let load_shapes: Vec<(String, Rect, String, bool)> =
        drawing.cell.shapes.iter().map(shape_key).collect();
    assert!(!load_shapes.is_empty(), "expected resistor row shapes");
    let x1_conns = [("a", "a"), ("y", "mid"), ("vdd", "vdd"), ("vss", "vss")];
    let x2_conns = [("a", "mid"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")];
    let expected_cells_before: Vec<(String, Rect, String, bool)> =
        child_shapes_transformed(&lib1, expected_before["X1"], "X1", &x1_conns)
            .into_iter()
            .chain(child_shapes_transformed(
                &lib2,
                expected_before["X2"],
                "X2",
                &x2_conns,
            ))
            .collect();
    let expected_shapes_before: Vec<(String, Rect, String, bool)> = load_shapes
        .iter()
        .cloned()
        .chain(expected_cells_before.iter().cloned())
        .collect();
    assert_eq!(expected_shapes_before.len(), 334);
    let snap0 = draw_lowering::snapshot_of(&drawing, &inputs, &placement.placed, &placement.placed)
        .expect("snapshot before");
    let snap0_keys: Vec<_> = snap0.shapes.iter().map(shape_key).collect();
    assert_eq!(snap0_keys, expected_shapes_before);
    assert_eq!(
        rect_of(snap0.extent.as_ref()),
        Rect::new(-2_580, -2_855, 2_580, 14_730)
    );

    let moved_placed = widen_first_gap(
        &placement.request,
        placement.placed.rows.as_option().expect("rows"),
        500,
    );
    let module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module");
    draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, module, moved_placed.clone())
        .expect("placed_again");

    let after: HashMap<String, Transform> = drawing
        .cell
        .placements
        .iter()
        .map(|p| (p.name.clone(), placement_transform(p)))
        .collect();
    let expected_after = HashMap::from([
        (
            "X1".to_string(),
            Transform {
                x: -1_210,
                y: 5_900,
                rotation: 0,
                mirror: false,
            },
        ),
        (
            "X2".to_string(),
            Transform {
                x: 1_210,
                y: 5_900,
                rotation: 180,
                mirror: true,
            },
        ),
    ]);
    let (_, moved_extra) = placed_row(&moved_placed, "stages");
    let from_placed: HashMap<String, Transform> = moved_extra
        .placements
        .iter()
        .map(|p| (p.name.clone(), placement_transform(p)))
        .collect();
    assert_eq!(after, expected_after);
    assert_eq!(after, from_placed);

    // Independent post-widening snapshot check: resistor row shapes stay put,
    // every child shape moves up by +500 nm and is owned by "stages", and the
    // extent's y1 rises from 14,730 to 15,230 nm.
    let expected_cells_after: Vec<(String, Rect, String, bool)> =
        child_shapes_transformed(&lib1, expected_after["X1"], "X1", &x1_conns)
            .into_iter()
            .chain(child_shapes_transformed(
                &lib2,
                expected_after["X2"],
                "X2",
                &x2_conns,
            ))
            .collect();
    let expected_shapes_after: Vec<(String, Rect, String, bool)> = load_shapes
        .iter()
        .cloned()
        .chain(expected_cells_after.iter().cloned())
        .collect();
    let snap1 = draw_lowering::snapshot_of(&drawing, &inputs, &moved_placed, &placement.placed)
        .expect("snapshot moved");
    let snap1_keys: Vec<_> = snap1.shapes.iter().map(shape_key).collect();
    assert_eq!(snap1_keys, expected_shapes_after);
    let snap1_cell_keys: Vec<_> = snap1
        .cells
        .iter()
        .map(|(s, row)| (shape_key(s), row.as_str()))
        .collect();
    let expected_cell_owners: Vec<_> = expected_cells_after
        .iter()
        .cloned()
        .map(|k| (k, "stages"))
        .collect();
    assert_eq!(snap1_cell_keys, expected_cell_owners);
    assert_eq!(
        rect_of(snap1.extent.as_ref()),
        Rect::new(-2_580, -2_855, 2_580, 15_230)
    );

    // A fresh layout placed again draws the same instances and snapshot.
    let (mut again_drawing, again_inputs, again_placement) = make_loaded("loaded_again");
    let again_moved = widen_first_gap(
        &again_placement.request,
        again_placement.placed.rows.as_option().expect("rows"),
        500,
    );
    let again_module = again_inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == again_inputs.package.top)
        .expect("top module");
    draw_lowering::applied::placed_again(
        &mut again_drawing,
        &again_inputs.tech,
        again_module,
        again_moved.clone(),
    )
    .expect("placed_again fresh");
    assert_eq!(
        again_drawing
            .cell
            .placements
            .iter()
            .map(|p| (&p.name, placement_transform(p)))
            .collect::<Vec<_>>(),
        drawing
            .cell
            .placements
            .iter()
            .map(|p| (&p.name, placement_transform(p)))
            .collect::<Vec<_>>(),
    );
    let snap2 = draw_lowering::snapshot_of(
        &again_drawing,
        &again_inputs,
        &again_moved,
        &again_placement.placed,
    )
    .expect("snapshot fresh");
    assert_eq!(snap1.shapes, snap2.shapes);
    assert_eq!(snap1.extent, snap2.extent);
}

#[test]
fn a_lowering_that_widens_the_gap_moves_the_cells() {
    let tech = tech_of("SKY130A");
    let (m1, lib1, b1) = draw_inverter_cell("SKY130A", 1);
    let (m2, lib2, b2) = draw_inverter_cell("SKY130A", 2);
    let package = chain_package(&tech, m1, m2, true);
    let (mut drawing, inputs, placement) = place_with_children(
        "SKY130A",
        package,
        vec![
            instances_row(&["X1", "X2"], "stages", &[], &[("X2", 180)], None),
            resistor_row("load", "R1"),
        ],
        vec![
            (lib1, b1, "//test:inverter_1um".into()),
            (lib2, b2, "//test:inverter_2um".into()),
        ],
        "loaded_turned",
    );
    let (placed_stages, _) = placed_row(&placement.placed, "stages");
    let (placed_load, _) = placed_row(&placement.placed, "load");
    let before: HashMap<String, Transform> = drawing
        .cell
        .placements
        .iter()
        .map(|p| (p.name.clone(), placement_transform(p)))
        .collect();
    let moved_placed = widen_first_gap(
        &placement.request,
        placement.placed.rows.as_option().expect("rows"),
        700,
    );
    let (moved_stages, _) = placed_row(&moved_placed, "stages");
    let by = moved_stages.offset - placed_stages.offset;
    assert_eq!(by, 700);

    let upper_contact: &Contact = placed_load
        .contacts
        .iter()
        .max_by_key(|c| rect_of(c.shape.as_option().expect("shape").rect.as_option()).y1)
        .expect("load upper contact");
    let moved_rows = moved_placed.rows.as_option().expect("moved rows");
    let upper_rect = rect_of(
        moved_rows
            .pins
            .iter()
            .find(|p| p.name == upper_contact.name)
            .expect("upper pin")
            .shape
            .as_option()
            .expect("pin shape")
            .rect
            .as_option(),
    );
    let pad_rect = Rect::new(
        upper_rect.x0,
        upper_rect.y1 - 300,
        upper_rect.x1,
        upper_rect.y1,
    );
    let pad_shape = Shape {
        layer: "m1".into(),
        net: "y".into(),
        rect: rect_msg(pad_rect),
        source: ShapeSource::GENERATED.into(),
        ..Default::default()
    };
    let pad_key = shape_key(&pad_shape);
    // Expected shapes of the widened pre-pad snapshot: the load row's shapes
    // stay in place and every child shape in `snap0` moves up by +700 nm.
    let snap0 = draw_lowering::snapshot_of(&drawing, &inputs, &placement.placed, &placement.placed)
        .expect("snapshot before 700nm apply");
    let own_count = drawing.cell.shapes.len();
    assert!(own_count > 0 && snap0.shapes.len() > own_count);
    let expected_widened_shapes: Vec<(String, Rect, String, bool)> = snap0.shapes[..own_count]
        .iter()
        .map(shape_key)
        .chain(snap0.shapes[own_count..].iter().map(|s| {
            let (layer, r, net, strip) = shape_key(s);
            (
                layer,
                Rect::new(r.x0, r.y0 + by, r.x1, r.y1 + by),
                net,
                strip,
            )
        }))
        .collect();
    let result_bytes = LoweringResult {
        result: Some(result::Result::Drawn(Box::new(Drawn {
            shapes: vec![Owned {
                owner: "pad".into(),
                shape: MessageField::some(pad_shape),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();

    if let Err(refusal) = draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &result_bytes,
        Some(moved_placed.clone()),
        &Choices::default(),
    ) {
        panic!("applied failed: {:?}", refusal.failure);
    }
    // The drawing retains the widened rows and their description.
    let retained = drawing
        .rows
        .native
        .as_ref()
        .expect("drawing retained native rows")
        .placed()
        .expect("native rows bytes")
        .expect("decode retained Placed");
    assert_eq!(retained, moved_placed);
    assert_eq!(
        drawing.rows.descriptions,
        vec![moved_placed.description.clone()]
    );

    let after: HashMap<String, Transform> = drawing
        .cell
        .placements
        .iter()
        .map(|p| (p.name.clone(), placement_transform(p)))
        .collect();
    for (name, t) in &before {
        assert_eq!(
            after[name],
            Transform {
                x: t.x,
                y: t.y + by,
                rotation: t.rotation,
                mirror: t.mirror,
            }
        );
    }
    assert!(
        drawing.cell.shapes.iter().any(|s| shape_key(s) == pad_key),
        "drawn pad missing from cell shapes"
    );
    // A snapshot of the applied drawing, with the drawn pad removed, matches
    // the widened snapshot's shapes.
    let after_snap = draw_lowering::snapshot_of(&drawing, &inputs, &retained, &placement.placed)
        .expect("snapshot after apply");
    let mut without_pad = Vec::with_capacity(after_snap.shapes.len());
    let mut pads_found = 0usize;
    for s in &after_snap.shapes {
        let key = shape_key(s);
        if key == pad_key {
            pads_found += 1;
        } else {
            without_pad.push(key);
        }
    }
    assert_eq!(pads_found, 1, "expected exactly one drawn pad in snapshot");
    assert_eq!(without_pad, expected_widened_shapes);
}

#[test]
fn a_solve_that_widens_the_gap_moves_the_cells_pins_and_metal() {
    let tech = tech_of("GF180MCUD");
    let stack = devices::primitives::Stack {
        landed: vec!["m2".into(), "m3".into()],
        ..Default::default()
    };
    let via_shapes =
        devices::primitives::via(&tech, "m2", "m3", 0, 0, "y", &stack).expect("via m2-m3");
    let pad3 = via_shapes
        .iter()
        .find(|s| s.layer == "m3")
        .expect("m3 pad")
        .rect;

    let wide = tech.width("m3").expect("m3 width");
    let pin_rect = Rect::new(1100 - wide / 2, 0, 1100 - wide / 2 + wide, 800);
    let bottom = pin_rect.y1
        + pad3.height()
        + tech
            .drawn_space("m3", None, LeastRows::default())
            .expect("m3 drawn space")
        + tech.grid();
    let bar_rect = Rect::new(0, bottom, 2200, bottom + 300);
    let (upper_mod, upper_lib, upper_bytes) = hand_cell(
        &tech,
        "upper",
        &[("y", &[("m3", pin_rect)]), ("w", &[("m3", bar_rect)])],
        &["m1", "m2", "m3", "m4"],
    );
    let m2_w = tech.width("m2").expect("m2 width");
    let (floor_mod, floor_lib, floor_bytes) = hand_cell(
        &tech,
        "floor",
        &[(
            "z",
            &[
                ("m1", Rect::new(0, 0, 2200, 300)),
                ("m2", Rect::new(100, 600 - m2_w, 2100, 600)),
            ],
        )],
        &["m2", "m3", "m4"],
    );

    let make_stacked = |tag: &str| {
        let parent = Module {
            name: "stacked".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("out", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("w", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("z", port::Direction::OUTPUT, port::Role::SIGNAL),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["out".into(), "w".into(), "z".into()],
                instances: vec![
                    Instance {
                        name: "X1".into(),
                        module: upper_mod.name.clone(),
                        connections: vec![
                            Connection {
                                port: "w".into(),
                                net: "w".into(),
                                ..Default::default()
                            },
                            Connection {
                                port: "y".into(),
                                net: "out".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".into(),
                        module: floor_mod.name.clone(),
                        connections: vec![Connection {
                            port: "z".into(),
                            net: "z".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let package = Package {
            top: "stacked".into(),
            modules: vec![parent, upper_mod.clone(), floor_mod.clone()],
            ..Default::default()
        };
        place_with_children(
            "GF180MCUD",
            package,
            vec![
                instances_row(&["X1"], "uppers", &[], &[], None),
                instances_row(&["X2"], "floors", &[], &[], None),
            ],
            vec![
                (
                    upper_lib.clone(),
                    upper_bytes.clone(),
                    "//test:upper".into(),
                ),
                (
                    floor_lib.clone(),
                    floor_bytes.clone(),
                    "//test:floor".into(),
                ),
            ],
            tag,
        )
    };

    let (mut drawing, inputs, placement) = make_stacked("stacked_solve");
    let before = placed_row(&placement.placed, "uppers").0.offset;
    let floor_before = placed_row(&placement.placed, "floors").0.offset;
    let m2_contacts: Vec<&Contact> = placed_row(&placement.placed, "floors")
        .0
        .contacts
        .iter()
        .filter(|c| c.shape.as_option().expect("shape").layer == "m2")
        .collect();
    assert_eq!(
        m2_contacts.len(),
        1,
        "expected exactly one m2 z contact on floors, got {m2_contacts:?}"
    );
    let shelf = m2_contacts[0].name.clone();

    // Verify snapshot and the lowering's native rows both hold every child cell
    // shape with its row owner.
    let snap = draw_lowering::snapshot_of(&drawing, &inputs, &placement.placed, &placement.placed)
        .expect("snapshot stacked");
    let mut cell_y0_owners: Vec<(i64, &str)> = snap
        .cells
        .iter()
        .map(|(s, r)| (rect_of(s.rect.as_option()).y0, r.as_str()))
        .collect();
    cell_y0_owners.sort();
    let mut expected_y0_owners = vec![
        (before, "uppers"),
        (before + bar_rect.y0, "uppers"),
        (floor_before, "floors"),
        (floor_before + 600 - m2_w, "floors"),
    ];
    expected_y0_owners.sort();
    assert_eq!(cell_y0_owners, expected_y0_owners);

    let first_req = draw_lowering::request::first(&snap, &Graph::default());
    let native_rows_msg = first_req
        .placed
        .as_option()
        .expect("placed")
        .native_rows
        .as_option()
        .expect("native_rows");
    let decoded_rows =
        messages::rows_messages::rows_of_message(native_rows_msg).expect("decode stacked rows");
    let snap_shape_keys: Vec<_> = snap.shapes.iter().map(shape_key).collect();
    for (shape, row_name) in &snap.cells {
        let key = shape_key(shape);
        assert!(
            snap_shape_keys.contains(&key),
            "child shape {key:?} missing from snapshot.shapes"
        );
        let decoded_shape =
            messages::rows_messages::shape_of_message(shape, "cell").expect("decode cell shape");
        assert!(
            decoded_rows.shapes.contains(&decoded_shape),
            "child shape {key:?} missing from lowering native_rows.shapes"
        );
        assert_eq!(
            decoded_rows.owners.get(&decoded_shape).map(String::as_str),
            Some(row_name.as_str()),
            "wrong owner for child shape {key:?}"
        );
    }

    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "native".into(),
                    source: "uppers.X1.y".into(),
                    native_area: EnumValue::from(pin::NativeArea::REQUIRED),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "landing".into(),
                    bottom: "m2".into(),
                    top: "m3".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "shelf".into(),
                    source: shelf,
                    native_area: EnumValue::from(pin::NativeArea::OFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Junction(Box::new(Junction {
                    name: "end".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "escape".into(),
                layer: "m3".into(),
                start: "native".into(),
                end: "landing".into(),
                direction: EnumValue::from(segment::Direction::UP),
                ..Default::default()
            },
            Segment {
                name: "ledge".into(),
                layer: "m2".into(),
                start: "shelf".into(),
                end: "end".into(),
                direction: EnumValue::from(segment::Direction::RIGHT),
                ..Default::default()
            },
        ],
        orders: vec![SpatialOrder {
            direction: EnumValue::from(spatial_order::Direction::BOTTOM_TO_TOP),
            items: vec!["ledge".into(), "landing".into()],
            name: "ledge_below_landing".into(),
            ..Default::default()
        }],
        accesses: vec![NativeAccess {
            name: "access".into(),
            pin: "native".into(),
            landing: "landing".into(),
            side: EnumValue::from(native_access::Side::UP),
            ..Default::default()
        }],
        spacings: vec![Spacing {
            name: "apart".into(),
            a: vec!["out".into()],
            b: vec!["z".into()],
            times: 5,
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(graph.clone()),
        ..Default::default()
    };
    let said = Said {
        block: "stacked_solve",
        name: "cell_rows_stacked.stk",
        path: OsStr::new("cell_rows_stacked.stk"),
        script: false,
    };
    let lowered = match draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]) {
        Ok(l) => l,
        Err(refusal) => panic!("stacked solve failed: {:?}", refusal.failure),
    };
    let moved = lowered.moved.clone().expect("solve must widen gap");
    if let Err(refusal) = draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    ) {
        panic!("stacked apply failed: {:?}", refusal.failure);
    }

    let by = placed_row(&moved, "uppers").0.offset - before;
    assert!(by > 0, "expected positive gap widening, got {by}");
    assert_eq!(placed_row(&moved, "floors").0.offset, floor_before);

    let x1_placements: Vec<_> = drawing
        .cell
        .placements
        .iter()
        .filter(|p| p.name == "X1")
        .collect();
    assert_eq!(x1_placements.len(), 1, "expected exactly one X1 placement");
    let w_pins = child_pins(&upper_lib, placement_transform(x1_placements[0]), "w");
    assert_eq!(
        w_pins.len(),
        1,
        "expected exactly one w pin on X1, got {w_pins:?}"
    );
    let moved_w = w_pins[0];
    let cuts: Vec<Rect> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "via2")
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    assert!(!cuts.is_empty(), "expected via2 cuts");
    for cut in &cuts {
        assert!(
            cut.y1 <= moved_w.y0,
            "cut {cut:?} exceeds moved bar {moved_w:?}"
        );
    }
    let highest_cut = cuts.iter().map(|c| c.y1).max().expect("cuts");
    assert!(
        highest_cut > before + bar_rect.y0,
        "cuts ({highest_cut}) did not rise past old bar ({})",
        before + bar_rect.y0
    );

    // Adding a shape after rows makes widening refuse ("would no longer stand").
    let (mut blocked, blocked_inputs, _) = make_stacked("stacked_blocked");
    blocked.cell.shapes.push(Shape {
        layer: "m1".into(),
        net: "z".into(),
        rect: rect_msg(Rect::new(0, -1000, 500, -500)),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let err = match draw_lowering::lowered(&mut blocked, &blocked_inputs, &expanded, &said, &[]) {
        Ok(_) => panic!("shape drawn after rows must refuse widening"),
        Err(refusal) => refusal.failure,
    };
    match err {
        Failure::Refused(words) => assert!(
            words.contains("would no longer stand"),
            "unexpected refusal: {words}"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }
}

#[test]
fn a_row_of_mim_cells_gives_the_lowering_its_spaces_between_layers() {
    let tech = tech_of("SKY130A");
    let (plate_mod, plate_lib, plate_bytes) = hand_cell(
        &tech,
        "plate",
        &[
            ("t", &[("capm", Rect::new(0, 0, 2000, 2000))]),
            ("b", &[("m3", Rect::new(-140, -140, 2140, 2140))]),
        ],
        &[],
    );
    let parent = Module {
        name: "capped".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("t", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("b", port::Direction::OUTPUT, port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b".into(), "t".into()],
            instances: vec![Instance {
                name: "X1".into(),
                module: plate_mod.name.clone(),
                connections: vec![
                    Connection {
                        port: "b".into(),
                        net: "b".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "t".into(),
                        net: "t".into(),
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
        top: "capped".into(),
        modules: vec![parent, plate_mod],
        ..Default::default()
    };
    let (drawing, inputs, placement) = place_with_children(
        "SKY130A",
        package,
        vec![instances_row(&["X1"], "plates", &[], &[], None)],
        vec![(plate_lib, plate_bytes, "//test:plate".into())],
        "mim_crosses",
    );
    let rows = placement.placed.rows.as_option().expect("rows");
    let placed_obj = rows
        .objects
        .iter()
        .find(|o| o.name == "row.plates")
        .expect("row.plates in placed rows");
    let placed_crosses: Vec<(String, String, i64)> = placed_obj
        .crosses
        .iter()
        .map(|c| (c.layer.clone(), c.other.clone(), c.nm))
        .collect();
    assert!(
        placed_crosses
            .iter()
            .any(|(l, o, n)| l == "capm" && o == "via3" && *n == 400),
        "missing (capm, via3, 400) in {placed_crosses:?}"
    );
    assert!(
        placed_crosses
            .iter()
            .any(|(l, o, n)| l == "capm" && o == "m3" && *n == 500),
        "missing (capm, m3, 500) in {placed_crosses:?}"
    );

    let snap = draw_lowering::snapshot_of(&drawing, &inputs, &placement.placed, &placement.placed)
        .expect("snapshot plates");
    let first = draw_lowering::request::first(&snap, &Graph::default());
    // Top-level Request.objects carries the crosses.
    let top_obj = first
        .objects
        .as_option()
        .expect("Request.objects")
        .objects
        .iter()
        .find(|o| o.name == "row.plates")
        .expect("row.plates in top-level Request.objects");
    let top_crosses: Vec<(String, String, i64)> = top_obj
        .crosses
        .iter()
        .map(|c| (c.layer.clone(), c.other.clone(), c.nm))
        .collect();
    assert_eq!(top_crosses, placed_crosses);

    // placed.native_rows.objects carries the crosses.
    let native_rows_msg = first
        .placed
        .as_option()
        .expect("placed")
        .native_rows
        .as_option()
        .expect("native_rows");
    let req_obj = native_rows_msg
        .objects
        .iter()
        .find(|o| o.name == "row.plates")
        .expect("row.plates in placed.native_rows.objects");
    let req_crosses: Vec<(String, String, i64)> = req_obj
        .crosses
        .iter()
        .map(|c| (c.layer.clone(), c.other.clone(), c.nm))
        .collect();
    assert_eq!(req_crosses, placed_crosses);

    // Message round-trip through the lowering's own decoders (both rows alone
    // and the full Request, checking both top-level objects and native_rows).
    let decoded_rows =
        messages::rows_messages::rows_of_message(native_rows_msg).expect("decode native_rows");
    assert_eq!(
        decoded_rows
            .objects
            .get("row.plates")
            .expect("row.plates in decoded native_rows")
            .crosses,
        placed_crosses
    );
    let decoded_request = messages::request_of_message(&first).expect("decode first Request");
    assert_eq!(
        decoded_request
            .objects
            .as_ref()
            .expect("decoded Request.objects")
            .get("row.plates")
            .expect("row.plates in decoded Request.objects")
            .crosses,
        placed_crosses
    );
    assert_eq!(
        decoded_request
            .placed
            .native_rows
            .as_ref()
            .expect("decoded placed.native_rows")
            .objects
            .get("row.plates")
            .expect("row.plates in decoded placed.native_rows")
            .crosses,
        placed_crosses
    );
}

#[test]
fn an_instance_left_out_is_unplaced() {
    let tech = tech_of("SKY130A");
    let (m1, lib1, b1) = draw_inverter_cell("SKY130A", 1);
    let (m2, lib2, b2) = draw_inverter_cell("SKY130A", 2);
    let package = chain_package(&tech, m1, m2, false);
    let (mut drawing, mut inputs, _) = place_with_children(
        "SKY130A",
        package,
        vec![instances_row(&["X1"], "stages", &[], &[], None)],
        vec![
            (lib1, b1, "//test:inverter_1um".into()),
            (lib2, b2, "//test:inverter_2um".into()),
        ],
        "unplaced_x2",
    );
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    let refusal = checked.refusal.expect("refusal text");
    assert!(
        refusal.contains("instance X2 is not placed"),
        "unexpected refusal: {refusal}"
    );
}

#[test]
fn a_cell_not_given_is_refused_after_the_rows_source() {
    let tech = tech_of("SKY130A");
    let (m1, lib1, b1) = draw_inverter_cell("SKY130A", 1);
    let (m2, lib2, b2) = draw_inverter_cell("SKY130A", 2);
    let package = chain_package(&tech, m1.clone(), m2.clone(), false);
    let module_name = m2.name.clone();

    let mut other = lib2.clone();
    if let Some(cell::Body::Geometry(g)) = &mut other.cells[0].body {
        g.shapes.pop();
    }
    let other_bytes = other.encode_to_vec();
    let (_, mut elsewhere, _) = draw_inverter_cell("GF180MCUD", 2);
    elsewhere.top = module_name.clone();
    let elsewhere_bytes = elsewhere.encode_to_vec();

    type ChildSpec<'a> = (Library, Vec<u8>, &'a str);
    let cases: Vec<(Vec<ChildSpec<'_>>, Vec<String>)> = vec![
        (
            vec![(lib1.clone(), b1.clone(), "//test:inverter_1um's layout")],
            vec![
                format!("no cells of its module, {module_name}, are given"),
                "`children`".to_string(),
            ],
        ),
        (
            vec![
                (lib1.clone(), b1.clone(), "//test:inverter_1um's layout"),
                (lib2.clone(), b2.clone(), "//test:inverter_2um's layout"),
                (other, other_bytes, "elsewhere"),
            ],
            vec![format!("two different cells are named {module_name}")],
        ),
        (
            vec![
                (lib1.clone(), b1.clone(), "//test:inverter_1um's layout"),
                (elsewhere, elsewhere_bytes, "gf180"),
            ],
            vec!["drawn on gf180mcuD, not on sky130A".to_string()],
        ),
    ];

    let line_prefix = format!(
        "{}: cell_rows_two.stk:9: instances('X1 X2', name='stages'): X2",
        package.top
    );
    let nonexistent_rows = std::env::temp_dir().join(format!(
        "draw_cell_rows_never_read_{}.binpb",
        std::process::id(),
    ));
    for (k, (children_spec, expected_parts)) in cases.into_iter().enumerate() {
        let declarations = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(
                    &["X1", "X2"],
                    "stages",
                    &[],
                    &[],
                    Some("cell_rows_two.stk:9"),
                )],
                ..Default::default()
            }],
            ..Default::default()
        };
        let child_objs: Vec<Child> = children_spec
            .into_iter()
            .map(|(l, b, s)| Child::new(l, b, s.to_string()))
            .collect();
        let mut inputs = Inputs {
            source: Source::Diagram(PathBuf::from("cell_rows_two.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: tech_of("SKY130A"),
            package: package.clone(),
            children: Children::new(child_objs),
            subcells: Vec::new(),
            declarations,
            statements: Statements::default(),
        };
        let err = draw_rows::placed("chain", nonexistent_rows.as_os_str(), &mut inputs)
            .expect_err("invalid child cells must be refused");
        let words = match err {
            Failure::Refused(words) => words,
            other => panic!("case {k}: expected Refused, got {other:?}"),
        };
        let line = line_starts_whole_word(&words, &line_prefix).unwrap_or_else(|| {
            panic!("case {k}: missing line starting with {line_prefix:?} in {words:?}")
        });
        for expected in &expected_parts {
            assert!(
                line.contains(expected),
                "case {k}: expected {expected:?} in line {line:?}"
            );
        }
        // `draw_rows::placed` returns `Err` without producing a `Drawing`, so
        // there is no placement list to inspect on refusal; assert that no
        // child cell tree at any index in `Children` was materialized before
        // refusal.
        assert!(!inputs.children.is_empty());
        for idx in 0..inputs.children.len() {
            assert!(
                inputs.children.made(idx).is_none(),
                "case {k}: child {idx}'s cell tree must not be built before refusal"
            );
        }
    }

    // Duplicate instance in declarations is refused too, before anything is placed.
    let dup_declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![instances_row(
                &["X1", "X1"],
                "stages",
                &[],
                &[],
                Some("cell_rows_two.stk:9"),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut dup_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("cell_rows_two.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech_of("SKY130A"),
        package,
        children: Children::new(vec![
            Child::new(lib1, b1, "//test:inverter_1um's layout".to_string()),
            Child::new(lib2, b2, "//test:inverter_2um's layout".to_string()),
        ]),
        subcells: Vec::new(),
        declarations: dup_declarations,
        statements: Statements::default(),
    };
    let err = draw_rows::placed("chain", nonexistent_rows.as_os_str(), &mut dup_inputs)
        .expect_err("duplicate instance must be refused");
    match err {
        Failure::Refused(words) => {
            let dup_line = "chain: cell_rows_two.stk:9: instances('X1 X1', name='stages'): \
                            names X1 more than once; a row of cells places each instance once";
            assert!(
                words.lines().any(|line| line == dup_line),
                "missing duplicate line {dup_line:?} in {words:?}"
            );
        }
        other => panic!("expected Refused, got {other:?}"),
    }
    // `draw_rows::placed` returns `Err` without producing a `Drawing`, so no
    // placement list exists on refusal; assert no child tree was materialized.
    assert!(!dup_inputs.children.is_empty());
    for idx in 0..dup_inputs.children.len() {
        assert!(
            dup_inputs.children.made(idx).is_none(),
            "child {idx}'s cell tree must not be built when duplicate instance is refused"
        );
    }
}
