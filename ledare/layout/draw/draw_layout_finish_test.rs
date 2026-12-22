// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `draw_finishing::checked` and its interaction with `rows_placing`,
//! `draw_rows`, and `draw_lowering` across:
//!
//! - wide metal stubs at cell and child levels on gf180mcuD and sky130A
//!   (`WideStubsTest`);
//! - finished-cell checks (`FinishTest`: devices and ports, dummy reporting,
//!   n-well net assignment and untied/outside-tied wells, abutting edges,
//!   shorts, opens, floating pieces, child pins, external-GDS children,
//!   multi-shape pin coverage, pin over gap, off-net pins, off-grid shapes and
//!   placements, and parent/child net renaming);
//! - passive resistor rows sharing the substrate (`PassivesTest`);
//! - multi-level block hierarchy cell uniqueness, reuse, conflict refusal,
//!   isolation, and unplaced-instance refusal (`HierarchyTest`).
//!
//! Finish-only exception: `rows_placing` refuses `ExternalGds` cells inside
//! `Instances` rows (`ledare/layout/rows/instances.rs`), so the three
//! `ExternalGds` cases insert their `Placement` records directly on `Drawing`
//! with matching GDS bytes produced by `cell_gds::write`.
//!
//! Moved from `ledare/layout/layout_test.py` (`docs/proposals/done/layout_in_rust.md`
//! step 17).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FieldDescriptorProto, FileDescriptorProto, FileDescriptorSet,
    OneofDescriptorProto, field_descriptor_proto::Type as FieldType,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    Cell, ExternalGds, Geometry, Library, Pin, Placement, Shape, cell, shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit::canonical;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkResistor,
    Polarity, Port, device, module, port,
};
use devices::primitives::{Stack as ViaStack, via as primitive_via};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::Graph;
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Capacitors, Declarations, DeclaredFrame, DeclaredRow, Instances, Resistors, StatedGap, Taps,
    Transistors, Value, declared_row, stated_gap, value,
};
use statements_rust_proto::ledare::{Statement, Statements, statement};
use tech::Tech;
use units_rust_proto::ledare::{Length, length};

const SINGLE_CUTS_WHY: &str = "the supply's landing and the output's access on the PMOS \
    stand too near for the lowering to prove two cuts' pads \
    apart on both: with vdd's one cut, y's vias hold two";

/// An n-well beside the inverter, far to the right of its rows, which no tap
/// of the inverter's ties.
const UNTIED_WELL: Rect = Rect {
    x0: 50_000,
    y0: 0,
    x1: 52_000,
    y1: 2_000,
};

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

fn inverter_dummy_gate_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("INVERTER_DUMMY_GATE_GRAPH"))
        .expect("decode inverter_dummy_gate graph")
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

fn int_value(n: i64) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Int(n)),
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

fn shape_msg(layer: &str, rect: Rect, net: &str, source: ShapeSource) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(rect),
        net: net.into(),
        source: EnumValue::from(source),
        ..Default::default()
    }
}

fn pin_msg(net: &str, layer: &str, rect: Rect) -> Pin {
    Pin {
        net: net.into(),
        layer: layer.into(),
        rect: rect_msg(rect),
        ..Default::default()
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

fn no_connect_port(name: &str) -> Port {
    port_msg(name, port::Direction::INOUT, port::Role::SIGNAL)
}

fn add_block(drawing: &mut Drawing, layer: &str, rect: Rect, net: &str) {
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::BLOCK));
}

fn add_pin(drawing: &mut Drawing, net: &str, layer: &str, rect: Rect) {
    drawing.cell.pins.push(pin_msg(net, layer, rect));
}

fn add_generated_via(
    drawing: &mut Drawing,
    tech: &Tech,
    net: &str,
    x: i64,
    y: i64,
    bottom: &str,
    top: &str,
) {
    let shapes =
        primitive_via(tech, bottom, top, x, y, net, &ViaStack::default()).expect("primitive via");
    for s in shapes {
        drawing
            .cell
            .shapes
            .push(shape_msg(&s.layer, s.rect, &s.net, ShapeSource::GENERATED));
    }
}

fn add_generated_wire(
    drawing: &mut Drawing,
    tech: &Tech,
    net: &str,
    layer: &str,
    start: (i64, i64),
    end: (i64, i64),
) {
    let grid = tech.grid();
    let width = tech.width(layer).expect("layer width");
    let half = ((width + 2 * grid - 1) / (2 * grid)) * grid;
    let rect = Rect::new(
        start.0.min(end.0) - half,
        start.1.min(end.1) - half,
        start.0.max(end.0) + half,
        start.1.max(end.1) + half,
    );
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::GENERATED));
}

fn length_nm_of(length: &Length) -> i64 {
    let file = FileDescriptorProto {
        name: Some("ledare/units.proto".into()),
        package: Some("ledare".into()),
        message_type: vec![DescriptorProto {
            name: Some("Length".into()),
            field: vec![
                FieldDescriptorProto {
                    name: Some("nm".into()),
                    number: Some(1),
                    r#type: Some(FieldType::TYPE_INT64),
                    oneof_index: Some(0),
                    ..Default::default()
                },
                FieldDescriptorProto {
                    name: Some("um".into()),
                    number: Some(2),
                    r#type: Some(FieldType::TYPE_DOUBLE),
                    oneof_index: Some(0),
                    ..Default::default()
                },
            ],
            oneof_decl: vec![OneofDescriptorProto {
                name: Some("value".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let set = FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    };
    let pool = Arc::new(DescriptorPool::decode(&set.encode_to_vec()).expect("Length pool"));
    let mut msg = DynamicMessage::new_by_name(pool, "ledare.Length").expect("ledare.Length");
    msg.merge(&length.encode_to_vec())
        .expect("decode Length into DynamicMessage");
    file_format::length_nm(&msg).expect("valid ledare.Length")
}

fn cell_bbox(lib: &Library, bytes: &[u8]) -> Rect {
    let tree = Tree::of(lib.clone(), bytes.to_vec()).expect("valid cell library tree");
    draw_finishing::cells::bounds(&tree, 0)
        .expect("cell bounds")
        .expect("non-empty cell bbox")
}

fn top_geometry(lib: &Library) -> &Geometry {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell in Library");
    match &top.body {
        Some(cell::Body::Geometry(g)) => g,
        other => panic!("expected Geometry body, got {other:?}"),
    }
}

fn finish_cell(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> (Library, Vec<u8>) {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: unexpected refusal: {:?}",
        checked.refusal
    );
    assert!(checked.refusal.is_none());
    let written = checked.written.expect("written files");
    assert!(
        written.failure.is_none(),
        "{tag}: written failure: {:?}",
        written.failure
    );
    let bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, b)| b.clone())
        .expect("--cells output");
    let lib = Library::decode_from_slice(&bytes).expect("decode finished Library");
    (lib, bytes)
}

fn expect_refused(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> String {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(
        failure.is_none(),
        "{tag}: expected refusal, got failure: {failure:?}"
    );
    assert_eq!(
        checked.terminal, "refuse",
        "{tag}: expected terminal 'refuse', got '{}'",
        checked.terminal
    );
    assert!(
        checked.written.is_none(),
        "{tag}: refused drawing must write nothing"
    );
    checked.refusal.expect("refusal message")
}

fn place_through_draw_rows(inputs: &mut Inputs, carried_cells: Vec<Library>, tag: &str) -> Drawing {
    let has_cells = !carried_cells.is_empty();
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Script,
        },
        rows_placing::Carried {
            cells: carried_cells,
            modules: has_cells,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("{tag}: rows_placing failed: {e:?}"));
    let rows_msg = placed_rows.placed.rows.as_option().expect("placed rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_layout_finish_{}_{}.binpb",
        std::process::id(),
        tag
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let drawing = draw_rows::placed(tag, rows_file.as_os_str(), inputs)
        .unwrap_or_else(|e| panic!("{tag}: draw_rows::placed failed: {e:?}"));
    let _ = std::fs::remove_file(&rows_file);
    drawing
}

fn inverter_module_named(
    tech: &Tech,
    module_name: &str,
    w_um: i64,
    pmos_name: &str,
    nmos_name: &str,
    extra_ports: Vec<Port>,
) -> Module {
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
    let mut ports = vec![
        port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    let mut nets = vec!["a".into(), "vdd".into(), "vss".into(), "y".into()];
    for extra in extra_ports {
        nets.push(extra.name.clone());
        ports.push(extra);
    }
    nets.sort();
    nets.dedup();
    Module {
        name: module_name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices: vec![
                Device {
                    name: pmos_name.into(),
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
                Device {
                    name: nmos_name.into(),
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
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

struct InverterConfig<'a> {
    pdk_env: &'a str,
    module_name: String,
    w_um: i64,
    pmos_name: &'a str,
    nmos_name: &'a str,
    nmos_dummies: Option<i64>,
    spaced_vdd_pmos_nm: Option<i64>,
    single_cuts_vdd: bool,
    extra_ports: Vec<Port>,
    abut: Vec<String>,
    graph: Graph,
    tag: &'a str,
}

fn draw_inverter_unfinalized(cfg: InverterConfig<'_>) -> (Drawing, Inputs, Module) {
    let tech = tech_of(cfg.pdk_env);
    let module = inverter_module_named(
        &tech,
        &cfg.module_name,
        cfg.w_um,
        cfg.pmos_name,
        cfg.nmos_name,
        cfg.extra_ports,
    );
    let package = Package {
        top: module.name.clone(),
        modules: vec![module.clone()],
        ..Default::default()
    };
    let mut nmos_row = Transistors {
        name: "nmos".into(),
        left: vec![cfg.nmos_name.into()],
        sd: str_value("down"),
        ..Default::default()
    };
    if let Some(d) = cfg.nmos_dummies {
        nmos_row.dummies = int_value(d);
    }
    let gaps = if let Some(nm) = cfg.spaced_vdd_pmos_nm {
        vec![
            StatedGap {
                gap: Some(stated_gap::Gap::AtLeast(nm)),
                ..Default::default()
            },
            StatedGap {
                gap: Some(stated_gap::Gap::AtLeast(0)),
                ..Default::default()
            },
            StatedGap {
                gap: Some(stated_gap::Gap::AtLeast(0)),
                ..Default::default()
            },
        ]
    } else {
        Vec::new()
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
                        left: vec![cfg.pmos_name.into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(nmos_row))),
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
            gaps,
            ..Default::default()
        }],
        ..Default::default()
    };
    let statements = if cfg.single_cuts_vdd && tech.pdk().name == "gf180mcuD" {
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
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements,
    };
    let mut drawing = place_through_draw_rows(&mut inputs, Vec::new(), cfg.tag);
    let expanded = Expanded {
        graph: MessageField::some(cfg.graph),
        abut: cfg.abut,
        ..Default::default()
    };
    let said = Said {
        block: cfg.tag,
        name: "inverter_rows.stk",
        path: OsStr::new("inverter_rows.stk"),
        script: false,
    };
    let lowered = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[])
        .unwrap_or_else(|r| panic!("{}: lowering failed: {:?}", cfg.tag, r.failure));
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|r| panic!("{}: apply failed: {:?}", cfg.tag, r.failure));
    draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
        .unwrap_or_else(|r| panic!("{}: said failed: {:?}", cfg.tag, r.failure));
    (drawing, inputs, module)
}

fn standard_inverter_unfinalized(pdk_env: &str, w_um: i64, tag: &str) -> (Drawing, Inputs, Module) {
    draw_inverter_unfinalized(InverterConfig {
        pdk_env,
        module_name: format!("inverter_{w_um}um"),
        w_um,
        pmos_name: "MP",
        nmos_name: "MN",
        nmos_dummies: None,
        spaced_vdd_pmos_nm: None,
        single_cuts_vdd: true,
        extra_ports: Vec::new(),
        abut: Vec::new(),
        graph: inverter_graph(),
        tag,
    })
}

fn standard_inverter(pdk_env: &str, w_um: i64, tag: &str) -> (Module, Library, Vec<u8>) {
    let (mut drawing, mut inputs, module) = standard_inverter_unfinalized(pdk_env, w_um, tag);
    let (lib, bytes) = finish_cell(&mut drawing, &mut inputs, tag);
    (module, lib, bytes)
}

fn spaced_inverter(pdk_env: &str, w_um: i64, tag: &str) -> (Module, Library, Vec<u8>) {
    let (mut drawing, mut inputs, module) = draw_inverter_unfinalized(InverterConfig {
        pdk_env,
        module_name: format!("inverter_{w_um}um"),
        w_um,
        pmos_name: "MP",
        nmos_name: "MN",
        nmos_dummies: None,
        spaced_vdd_pmos_nm: Some(1_000),
        single_cuts_vdd: false,
        extra_ports: Vec::new(),
        abut: Vec::new(),
        graph: inverter_graph(),
        tag,
    });
    let (lib, bytes) = finish_cell(&mut drawing, &mut inputs, tag);
    (module, lib, bytes)
}

fn canonical_inverter_module(tech: &Tech, width: &Length) -> Module {
    let w_nm = length_nm_of(width);
    assert_eq!(w_nm % 1_000, 0, "inverter width must be whole um: {w_nm}");
    let mut module = inverter_module_named(tech, "inverter", w_nm / 1_000, "MP", "MN", Vec::new());
    let package = Package {
        top: module.name.clone(),
        modules: vec![module.clone()],
        ..Default::default()
    };
    let hash = canonical::module_hash(&package, &module.name).expect("canonical module hash");
    module.name = format!("inverter_{}", &hash[..12]);
    module
}

fn canonical_inverter(pdk_env: &str, width: &Length, spaced: bool, tag: &str) -> BuiltCell {
    let tech = tech_of(pdk_env);
    let module = canonical_inverter_module(&tech, width);
    let w_um = length_nm_of(width) / 1_000;
    let (mut drawing, mut inputs, drawn_module) = draw_inverter_unfinalized(InverterConfig {
        pdk_env,
        module_name: module.name.clone(),
        w_um,
        pmos_name: "MP",
        nmos_name: "MN",
        nmos_dummies: None,
        spaced_vdd_pmos_nm: spaced.then_some(1_000),
        single_cuts_vdd: !spaced,
        extra_ports: Vec::new(),
        abut: Vec::new(),
        graph: inverter_graph(),
        tag,
    });
    assert_eq!(drawn_module, module);
    let (lib, bytes) = finish_cell(&mut drawing, &mut inputs, tag);
    (drawn_module, lib, bytes)
}

fn untied_well_inverter(pdk_env: &str, w_um: i64, tag: &str) -> (Module, Library, Vec<u8>) {
    let (mut drawing, mut inputs, module) = standard_inverter_unfinalized(pdk_env, w_um, tag);
    add_block(&mut drawing, "nwell", UNTIED_WELL, "");
    let (lib, bytes) = finish_cell(&mut drawing, &mut inputs, tag);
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
            port: "y".into(),
            net: y.into(),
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
    ]
}

fn two_package(m1: Module, m2: Module) -> Package {
    let top_name = format!("two_{}", m2.name);
    let top = Module {
        name: top_name.clone(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y1", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("y2", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "vdd".into(),
                "vss".into(),
                "y1".into(),
                "y2".into(),
            ],
            instances: vec![
                Instance {
                    name: "X1".into(),
                    module: m1.name.clone(),
                    connections: inv_connections("a", "y1"),
                    ..Default::default()
                },
                Instance {
                    name: "X2".into(),
                    module: m2.name.clone(),
                    connections: inv_connections("a", "y2"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut modules = vec![top, m1.clone()];
    if m2.name != m1.name {
        modules.push(m2);
    }
    Package {
        top: top_name,
        modules,
        ..Default::default()
    }
}

fn instances_row(names: &[&str], row_name: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::new(Instances {
            left: names.iter().map(|n| (*n).into()).collect(),
            name: str_value(row_name),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

type BuiltCell = (Module, Library, Vec<u8>);

/// Places `two`'s `X1` and `X2` through `rows_placing` + `draw_rows::placed`,
/// then wires `y1`, `y2`, `a`, `vdd`, and `vss` over them as `layout_test.py`'s
/// `_place_two` wired them, returning `(drawing, inputs)` unfinished.
fn place_and_wire_two(
    pdk_env: &str,
    (m1, lib1, b1): BuiltCell,
    (m2, lib2, b2): BuiltCell,
    tag: &str,
) -> (Drawing, Inputs) {
    let tech = tech_of(pdk_env);
    let package = two_package(m1, m2);
    let b1_local = cell_bbox(&lib1, &b1);
    let b2_local = cell_bbox(&lib2, &b2);
    let mut carried_cells = vec![lib1.clone()];
    let mut child_entries = vec![Child::new(lib1.clone(), b1, "inverter_1um".to_string())];
    if lib2.top != lib1.top {
        carried_cells.push(lib2.clone());
        child_entries.push(Child::new(lib2.clone(), b2, "inverter_2um".to_string()));
    }
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![instances_row(&["X1", "X2"], "pair")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("two.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new(child_entries),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let mut drawing = place_through_draw_rows(&mut inputs, carried_cells, tag);
    let p1 = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "X1")
        .expect("X1 placement")
        .clone();
    let p2 = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "X2")
        .expect("X2 placement")
        .clone();
    let t1 = draw_finishing::transform_of(&p1);
    let t2 = draw_finishing::transform_of(&p2);
    let b1_box = t1.rect(&b1_local);
    let b2_box = t2.rect(&b2_local);

    // Export y1 and y2 directly over each inverter's y pin.
    for (k, lib, transform) in [(1, &lib1, t1), (2, &lib2, t2)] {
        for pin in &top_geometry(lib).pins {
            if pin.net == "y" {
                let rect = transform.rect(&rect_of(pin.rect.as_option()));
                let out_net = format!("y{k}");
                add_block(&mut drawing, &pin.layer, rect, &out_net);
                add_pin(&mut drawing, &out_net, &pin.layer, rect);
            }
        }
    }

    // Join a, vdd, vss across X1 and X2 on m4 bars, with via stacks down to each child pin.
    let tech = &inputs.tech;
    let m4_width = tech.width("m4").expect("m4 width");
    let m4_space = tech.space("m4", None).expect("m4 space");
    let half = m4_width / 2;
    let pitch = 2 * (m4_width + m4_space);
    let top_y = top_geometry(&lib1)
        .pins
        .iter()
        .map(|p| t1.rect(&rect_of(p.rect.as_option())).y1)
        .chain(
            top_geometry(&lib2)
                .pins
                .iter()
                .map(|p| t2.rect(&rect_of(p.rect.as_option())).y1),
        )
        .min()
        .expect("at least one pin");
    let full_box = b1_box.union(&b2_box);
    for (k, net) in ["a", "vdd", "vss"].into_iter().enumerate() {
        let y = tech
            .snap_down(top_y - (k as i64 + 1) * pitch)
            .expect("snap y");
        for (lib, transform) in [(&lib1, t1), (&lib2, t2)] {
            for pin in &top_geometry(lib).pins {
                if pin.net == net {
                    let rect = transform.rect(&rect_of(pin.rect.as_option()));
                    let cx = tech.snap_down((rect.x0 + rect.x1) / 2).expect("snap cx");
                    add_generated_via(&mut drawing, tech, net, cx, y, &pin.layer, "m4");
                }
            }
        }
        add_generated_wire(
            &mut drawing,
            tech,
            net,
            "m4",
            (full_box.x0 + half, y),
            (full_box.x1 - half, y),
        );
        add_pin(
            &mut drawing,
            net,
            "m4",
            Rect::new(full_box.x0, y - half, full_box.x1, y + half),
        );
    }
    (drawing, inputs)
}

// =========================================================================
// WideStubsTest
// =========================================================================

struct WideCase {
    layer: &'static str,
    plate: Rect,
    stub: Rect,
    island: Rect,
    p_extension: Rect,
    q_extension: Rect,
}

impl WideCase {
    fn on(pdk_env: &str, gap: i64) -> WideCase {
        if pdk_env == "GF180MCUD" {
            let x = 13_000 + gap;
            WideCase {
                layer: "m5",
                plate: Rect::new(0, 0, 12_000, 12_000),
                stub: Rect::new(12_000, 5_500, 13_000, 6_500),
                island: Rect::new(x, 5_250, x + 600, 6_750),
                p_extension: Rect::new(-1_000, 5_500, 0, 6_500),
                q_extension: Rect::new(x + 600, 5_250, x + 1_600, 6_750),
            }
        } else {
            let x = 400 + gap;
            WideCase {
                layer: "m3",
                plate: Rect::new(-4_000, -2_000, 0, 2_000),
                stub: Rect::new(-500, -500, 400, 500),
                island: Rect::new(x, -500, x + 1_000, 500),
                p_extension: Rect::new(-5_000, -500, -4_000, 500),
                q_extension: Rect::new(x + 1_000, -500, x + 2_000, 500),
            }
        }
    }

    fn run_finish(
        &self,
        pdk_env: &str,
        owner: &str,
        expected_origin: Option<(i64, i64)>,
        tag: &str,
    ) -> Result<(), String> {
        let plated = [(self.plate, "p"), (self.stub, "p")];
        let island = [(self.island, "q")];
        if owner == "cell" {
            let tech = tech_of(pdk_env);
            let module = Module {
                name: "wide_stub".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![no_connect_port("p"), no_connect_port("q")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["p".into(), "q".into()],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let mut inputs = Inputs {
                source: Source::Diagram(PathBuf::from("wide.stk")),
                part: None,
                message: "Empty".into(),
                parameters: empty_parameters(),
                tech,
                package: Package {
                    top: "wide_stub".into(),
                    modules: vec![module],
                    ..Default::default()
                },
                bindings: None,
                children: Children::new([]),
                subcells: Vec::new(),
                declarations: Declarations::default(),
                statements: Statements::default(),
            };
            let mut drawing = Drawing::default();
            for (rect, net) in plated.iter().chain(island.iter()) {
                add_block(&mut drawing, self.layer, *rect, net);
            }
            add_pin(&mut drawing, "p", self.layer, self.stub);
            add_pin(&mut drawing, "q", self.layer, self.island);
            let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
            assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
            return match checked.refusal {
                None => {
                    assert_eq!(checked.terminal, "freeze");
                    Ok(())
                }
                Some(refusal) => {
                    assert_eq!(checked.terminal, "refuse");
                    Err(refusal)
                }
            };
        }

        let p_ext = (self.p_extension, "p");
        let q_ext = (self.q_extension, "q");
        let (inner, outer) = if owner == "child island" {
            (vec![island[0], p_ext], vec![plated[0], plated[1], q_ext])
        } else {
            (vec![plated[0], plated[1], q_ext], vec![island[0], p_ext])
        };

        // Finish the child cell.
        let child_module = Module {
            name: "wide_child".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![no_connect_port("p"), no_connect_port("q")],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["p".into(), "q".into()],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut child_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("wide_child.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: tech_of(pdk_env),
            package: Package {
                top: "wide_child".into(),
                modules: vec![child_module.clone()],
                ..Default::default()
            },
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: Declarations::default(),
            statements: Statements::default(),
        };
        let mut child_drawing = Drawing::default();
        for &(rect, net) in &inner {
            add_block(&mut child_drawing, self.layer, rect, net);
        }
        for net in ["p", "q"] {
            let rect = inner
                .iter()
                .find(|&&(_, n)| n == net)
                .expect("net shape in child")
                .0;
            add_pin(&mut child_drawing, net, self.layer, rect);
        }
        let (child_lib, child_bytes) = finish_cell(
            &mut child_drawing,
            &mut child_inputs,
            &format!("{tag}_child"),
        );

        // Place `X1` in `wide_parent` through `rows_placing` + `draw_rows::placed`,
        // then align `outer` to `X1`'s placed origin so the gap stays exact.
        let parent_module = Module {
            name: "wide_parent".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["p".into(), "q".into()],
                instances: vec![Instance {
                    name: "X1".into(),
                    module: "wide_child".into(),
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
        let mut parent_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("wide_parent.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: tech_of(pdk_env),
            package: Package {
                top: "wide_parent".into(),
                modules: vec![parent_module, child_module],
                ..Default::default()
            },
            bindings: None,
            children: Children::new([Child::new(
                child_lib.clone(),
                child_bytes,
                "wide_child".to_string(),
            )]),
            subcells: Vec::new(),
            declarations: Declarations {
                frames: vec![DeclaredFrame {
                    rows: vec![instances_row(&["X1"], "child")],
                    ..Default::default()
                }],
                ..Default::default()
            },
            statements: Statements::default(),
        };
        let mut parent_drawing = place_through_draw_rows(&mut parent_inputs, vec![child_lib], tag);
        let x1 = &parent_drawing.cell.placements[0];
        assert_eq!(x1.name, "X1");
        let dx = x1.x;
        let dy = x1.y;
        if let Some((want_dx, want_dy)) = expected_origin {
            assert_eq!(
                (dx, dy),
                (want_dx, want_dy),
                "{tag}: X1 placement origin moved"
            );
        }
        let shift = |r: Rect| Rect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy);
        for &(rect, net) in &outer {
            add_block(&mut parent_drawing, self.layer, shift(rect), net);
        }
        for net in ["p", "q"] {
            let rect = outer
                .iter()
                .find(|&&(_, n)| n == net)
                .expect("net shape in parent")
                .0;
            add_pin(&mut parent_drawing, net, self.layer, shift(rect));
        }
        let (checked, failure) = draw_finishing::checked(&mut parent_drawing, &mut parent_inputs);
        assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
        match checked.refusal {
            None => {
                assert_eq!(checked.terminal, "freeze");
                Ok(())
            }
            Some(refusal) => {
                assert_eq!(checked.terminal, "refuse");
                Err(refusal)
            }
        }
    }
}

#[test]
fn wide_stub_nearer_than_the_wide_space_is_named_at_every_level() {
    // Expected literal placement origins and whole refusal strings at every
    // (PDK, owner) combination: `rows_placing` centers a single-cell
    // `Instances` row horizontally about x = 0 (snapped down to the 5 nm grid)
    // and aligns its bottom to y = 0.
    let cases = [
        (
            "GF180MCUD",
            "cell",
            520,
            600,
            None,
            "wide_stub:\n  m5 (12, 5.5)-(13, 6.5) um (p) is of a wide piece of p's merged metal, \
             with m5 (0, 0)-(12, 12) um among it, which the decks hold wide whole, a short stub \
             of it too (`Layer.wide_stubs`), and stands 0.520 um from m5 (13.52, 5.25)-(14.12, \
             6.75) um (q), under the wide metal's space, 0.6 um, which DRC finds",
        ),
        (
            "GF180MCUD",
            "child island",
            520,
            600,
            Some((-6_560, -5_250)),
            "wide_parent:\n  m5 (5.44, 0.25)-(6.44, 1.25) um (p) is of a wide piece of p's merged \
             metal, with m5 (-6.56, -5.25)-(5.44, 6.75) um among it, which the decks hold wide \
             whole, a short stub of it too (`Layer.wide_stubs`), and stands 0.520 um from m5 \
             (6.96, 0)-(7.56, 1.5) um (q), under the wide metal's space, 0.6 um, which DRC finds\n\n\
             Rows:\n\
             Native rows (top to bottom):\n\
             instances('X1', name='child'): active y = 0 to 1.5 um\n\
             minimum gaps (nm): ()",
        ),
        (
            "GF180MCUD",
            "child plate",
            520,
            600,
            Some((-7_560, 0)),
            "wide_parent:\n  m5 (4.44, 5.5)-(5.44, 6.5) um (p) is of a wide piece of p's merged \
             metal, with m5 (-7.56, 0)-(4.44, 12) um among it, which the decks hold wide whole, a \
             short stub of it too (`Layer.wide_stubs`), and stands 0.520 um from m5 (5.96, \
             5.25)-(6.56, 6.75) um (q), under the wide metal's space, 0.6 um, which DRC finds\n\n\
             Rows:\n\
             Native rows (top to bottom):\n\
             instances('X1', name='child'): active y = 0 to 12 um\n\
             minimum gaps (nm): ()",
        ),
        (
            "SKY130A",
            "cell",
            395,
            400,
            None,
            "wide_stub:\n  m3 (-0.5, -0.5)-(0.4, 0.5) um (p) is of a wide piece of p's merged \
             metal, with m3 (-4, -2)-(0, 2) um among it, whose metal within 0.4 um of its wide \
             region the decks hold to its space (`Layer.wide_stubs`), and stands 0.395 um from m3 \
             (0.795, -0.5)-(1.795, 0.5) um (q), under the wide metal's space, 0.4 um, which DRC \
             finds",
        ),
        (
            "SKY130A",
            "child island",
            395,
            400,
            Some((1_605, 500)),
            "wide_parent:\n  m3 (1.105, 0)-(2.005, 1) um (p) is of a wide piece of p's merged \
             metal, with m3 (-2.395, -1.5)-(1.605, 2.5) um among it, whose metal within 0.4 um of \
             its wide region the decks hold to its space (`Layer.wide_stubs`), and stands 0.395 \
             um from m3 (2.4, 0)-(3.4, 1) um (q), under the wide metal's space, 0.4 um, which DRC \
             finds\n\n\
             Rows:\n\
             Native rows (top to bottom):\n\
             instances('X1', name='child'): active y = 0 to 1 um\n\
             minimum gaps (nm): ()",
        ),
        (
            "SKY130A",
            "child plate",
            395,
            400,
            Some((605, 2_000)),
            "wide_parent:\n  m3 (0.105, 1.5)-(1.005, 2.5) um (p) is of a wide piece of p's merged \
             metal, with m3 (-3.395, 0)-(0.605, 4) um among it, whose metal within 0.4 um of its \
             wide region the decks hold to its space (`Layer.wide_stubs`), and stands 0.395 um \
             from m3 (1.4, 1.5)-(2.4, 2.5) um (q), under the wide metal's space, 0.4 um, which DRC \
             finds\n\n\
             Rows:\n\
             Native rows (top to bottom):\n\
             instances('X1', name='child'): active y = 0 to 4 um\n\
             minimum gaps (nm): ()",
        ),
    ];
    for (pdk_env, owner, refused, kept, refused_origin, expected_refusal) in cases {
        let tag = format!("wide_{pdk_env}_{}", owner.replace(' ', "_"));
        WideCase::on(pdk_env, kept)
            .run_finish(pdk_env, owner, None, &format!("{tag}_kept"))
            .unwrap_or_else(|e| panic!("{tag}: kept gap {kept} should pass, got: {e}"));
        let refusal = WideCase::on(pdk_env, refused)
            .run_finish(pdk_env, owner, refused_origin, &format!("{tag}_refused"))
            .expect_err(&format!("{tag}: refused gap {refused} should fail"));
        assert_eq!(refusal, expected_refusal, "{tag}: unexpected refusal");
    }
}

#[test]
fn wide_stub_past_the_halo_keeps_the_layers_space() {
    let mut case = WideCase::on("SKY130A", 395);
    case.stub = Rect::new(-500, -500, 1_000, 500);
    case.island = Rect::new(1_395, -500, 2_395, 500);
    case.q_extension = Rect::new(2_395, -500, 3_395, 500);
    case.run_finish("SKY130A", "cell", None, "wide_past_halo")
        .expect("stub past 0.4 um halo passes on sky130A");
}

#[test]
fn mim_capacitor_of_tight_cut_array_sizes_draws_without_wide_stub_refusal() {
    // Regression test for gf180mcuD MIM capacitors where the top plate's
    // capm_via array fits tightly (e.g. 34.5 um and 34.6 um, beside 34.4 um):
    // G13's relaxed enclosure pads at the top plate's corners used to protrude
    // 30 nm past the wide m5 plate into the 0.6 um MT.2b space from the bottom
    // plate's widened m5 strip (or strap), failing the `wide_stubs` check.
    let tech = tech_of("GF180MCUD");
    let cls = tech
        .pdk()
        .capacitor_classes
        .iter()
        .find(|c| c.name == "mim")
        .expect("gf180mcuD mim capacitor class");
    for &(size_nm, contacts, add_bot_strap) in &[
        (34_400, "left", false),
        (34_500, "left", false),
        (34_600, "left", true),
        (34_500, "right", false),
    ] {
        let tag = format!("mim_{size_nm}_{contacts}");
        let cap_mod = Module {
            name: tag.clone(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("top", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("bot", port::Direction::INOUT, port::Role::SIGNAL),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["bot".into(), "top".into()],
                devices: vec![Device {
                    name: "CB".into(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                        a: "top".into(),
                        b: "bot".into(),
                        cell: cls.cell.clone(),
                        device_class: cls.name.clone(),
                        width_nm: size_nm,
                        length_nm: size_nm,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut inputs = Inputs {
            source: Source::Diagram(PathBuf::from("mim.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: tech_of("GF180MCUD"),
            package: Package {
                top: tag.clone(),
                modules: vec![cap_mod],
                ..Default::default()
            },
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: Declarations {
                frames: vec![DeclaredFrame {
                    rows: vec![DeclaredRow {
                        row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                            name: str_value("cb"),
                            names: vec!["CB".into()],
                            contacts: str_value(contacts),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            statements: Statements::default(),
        };
        let mut drawing = place_through_draw_rows(&mut inputs, Vec::new(), &tag);
        let top_m5 = drawing
            .cell
            .shapes
            .iter()
            .find(|s| s.layer == "m5" && s.net == "top")
            .expect("top m5 plate")
            .rect
            .as_option()
            .expect("top m5 rect");
        let bot_m5 = drawing
            .cell
            .shapes
            .iter()
            .find(|s| s.layer == "m5" && s.net == "bot")
            .expect("bot m5 strip")
            .rect
            .as_option()
            .expect("bot m5 rect");
        let top_rect = Rect::new(top_m5.x0, top_m5.y0, top_m5.x1, top_m5.y1);
        let bot_rect = Rect::new(bot_m5.x0, bot_m5.y0, bot_m5.x1, bot_m5.y1);
        // Place pins at the middle of each terminal (not over the entire top
        // plate, which would keep G13's relaxed enclosure pads off the corners
        // via `on_pin`).
        let top_cx = ((top_rect.x0 + top_rect.x1) / 2 / 5) * 5;
        let top_cy = ((top_rect.y0 + top_rect.y1) / 2 / 5) * 5;
        add_pin(
            &mut drawing,
            "top",
            "m5",
            Rect::new(top_cx - 500, top_cy - 500, top_cx + 500, top_cy + 500),
        );
        let bot_cy = ((bot_rect.y0 + bot_rect.y1) / 2 / 5) * 5;
        add_pin(
            &mut drawing,
            "bot",
            "m5",
            Rect::new(bot_rect.x0, bot_cy - 220, bot_rect.x1, bot_cy + 220),
        );
        if add_bot_strap {
            // A routing strap landing on bot's m5 strip that protrudes 35 nm
            // toward the top plate (as at 34.6 um in the bug report: 616 nm
            // from the raw plate, 586 nm from a 30 nm proud corner pad).
            let strap = Rect::new(
                bot_rect.x0 - 200,
                bot_rect.y0,
                bot_rect.x1 + 35,
                bot_rect.y0 + 440,
            );
            add_block(&mut drawing, "m5", strap, "bot");
        }
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
        assert_eq!(
            checked.refusal, None,
            "{tag}: should draw cleanly without wide_stubs refusal"
        );
        assert_eq!(checked.terminal, "freeze", "{tag}");
        // Every G13 line finding (if any) must be explained, never unexplained.
        let unexplained: Vec<_> = drawing
            .cell
            .g13_lines
            .iter()
            .filter(|line| {
                line.explanation.as_known()
                    == Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED)
            })
            .collect();
        assert!(
            unexplained.is_empty(),
            "{tag}: unexplained G13 lines: {unexplained:?}"
        );
        // Double-check `spacing::wide_stubs` directly on the finished cell shapes.
        let flat: Vec<spacing::Shape<'_>> = drawing
            .cell
            .shapes
            .iter()
            .map(|s| {
                let r = s.rect.as_option().expect("rect");
                spacing::Shape {
                    layer: &s.layer,
                    rect: Rect::new(r.x0, r.y0, r.x1, r.y1),
                    net: &s.net,
                }
            })
            .collect();
        let stubs = spacing::wide_stubs(&tech, &flat).expect("wide_stubs");
        assert!(stubs.is_empty(), "{tag}: wide_stubs found: {stubs:?}");
        // Verify G13 still relaxed both `bot`'s strip (except where strapped)
        // and `top`'s non-conflicting corner/edge enclosures while keeping
        // every `top` m5 shape >= 600 nm from every `bot` m5 shape.
        let top_relaxed = drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == "m5" && s.net == "top" && s.relaxed_strip)
            .count();
        assert!(
            top_relaxed > 0,
            "{tag}: expected non-conflicting relaxed m5 enclosure pads on top"
        );
        if size_nm == 34_500 && !add_bot_strap {
            let bot_relaxed = drawing
                .cell
                .shapes
                .iter()
                .filter(|s| s.layer == "m5" && s.net == "bot" && s.relaxed_strip)
                .count();
            assert!(
                bot_relaxed > 0,
                "{tag}: expected bot's m5 strip to still widen cleanly"
            );
        }
        let top_m5s: Vec<Rect> = flat
            .iter()
            .filter(|s| s.layer == "m5" && s.net == "top")
            .map(|s| s.rect)
            .collect();
        let bot_m5s: Vec<Rect> = flat
            .iter()
            .filter(|s| s.layer == "m5" && s.net == "bot")
            .map(|s| s.rect)
            .collect();
        for t in &top_m5s {
            for b in &bot_m5s {
                let sq = t.squared_distance(b).expect("distance");
                assert!(
                    sq >= 600 * 600,
                    "{tag}: top {t} and bot {b} stand sqrt({sq}) nm apart (< 600 nm MT.2b)"
                );
            }
        }
    }
}

// =========================================================================
// FinishTest
// =========================================================================

#[test]
fn a_finished_cell_on_both_pdks() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (module, lib, _bytes) = standard_inverter(pdk_env, 1, &format!("finished_{pdk_env}"));
        assert_eq!(lib.top, module.name);
        let geom = top_geometry(&lib);
        let pin_nets: BTreeSet<&str> = geom.pins.iter().map(|p| p.net.as_str()).collect();
        assert_eq!(
            pin_nets,
            BTreeSet::from(["a", "vdd", "vss", "y"]),
            "{pdk_env}: pins"
        );
        assert!(geom.placements.is_empty(), "{pdk_env}: placements");
    }
}

#[test]
fn every_device_and_port_is_checked_with_rows_description() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module_named(&tech, "inverter_1um", 1, "MP", "MN", Vec::new());
    let package = Package {
        top: module.name.clone(),
        modules: vec![module],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "line1".into(),
                        left: vec!["MN".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "line2".into(),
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
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("nmos.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let mut drawing = place_through_draw_rows(&mut inputs, Vec::new(), "every_device_and_port");
    let refusal = expect_refused(&mut drawing, &mut inputs, "every_device_and_port");
    assert_eq!(
        refusal,
        "inverter_1um:\n  \
         port a, y, vdd, vss has no pin\n  \
         MP has 1 fingers in the schematic but 0 in the layout\n\n\
         Rows:\n\
         Native rows (top to bottom):\n\
         row(\"MN\", sd=\"down\", name=\"line1\"): active y = 0.75 to 1.75 um; furthest point \
         (-0.58, 1.75) um, tap distance 1.479 um, limit 20 um, held by tap row line2\n\
         tap(\"vss\", name=\"line2\"): active y = 0 to 0.36 um\n\
         gaps (nm): (160,), stated as (auto)"
    );
}

#[test]
fn dummies_are_reported_in_the_cell_avoiding_existing_device_names() {
    let (mut drawing, mut inputs, _module) = draw_inverter_unfinalized(InverterConfig {
        pdk_env: "GF180MCUD",
        module_name: "named".into(),
        w_um: 1,
        pmos_name: "dummy1",
        nmos_name: "dummy3",
        nmos_dummies: Some(1),
        spaced_vdd_pmos_nm: None,
        single_cuts_vdd: false,
        extra_ports: Vec::new(),
        abut: Vec::new(),
        graph: inverter_dummy_gate_graph(),
        tag: "finish_dummies",
    });
    let core = inputs
        .tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let expected_dummies = vec![
        Mosfet {
            d: "vss".into(),
            g: "vss".into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 1_000,
            length_nm: nmos.min_length_nm,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        },
        Mosfet {
            d: "y".into(),
            g: "vss".into(),
            s: "y".into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 1_000,
            length_nm: nmos.min_length_nm,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        },
    ];
    let row_dummies: Vec<Mosfet> = drawing
        .rows
        .dummies
        .iter()
        .map(|h| h.decoded().expect("decode row dummy"))
        .collect();
    assert_eq!(row_dummies, expected_dummies);

    let (lib, _bytes) = finish_cell(&mut drawing, &mut inputs, "finish_dummies");
    let geom = top_geometry(&lib);
    let dummy_names: Vec<&str> = geom.dummies.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(dummy_names, vec!["dummy2", "dummy4"]);
    let finished_mosfets: Vec<Mosfet> = geom
        .dummies
        .iter()
        .map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => (**m).clone(),
            other => panic!("expected Mosfet dummy, got {other:?}"),
        })
        .collect();
    assert_eq!(finished_mosfets, row_dummies);

    // A block without dummies reports none.
    let (_m, plain_lib, _b) = standard_inverter("GF180MCUD", 1, "plain_no_dummies");
    assert!(top_geometry(&plain_lib).dummies.is_empty());
}

#[test]
fn each_n_well_carries_the_net_of_its_taps() {
    let (mut drawing, mut inputs, _m) = standard_inverter_unfinalized("GF180MCUD", 1, "nwell_nets");
    let (lib, _b) = finish_cell(&mut drawing, &mut inputs, "nwell_nets");
    let cell_wells: Vec<&str> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "nwell")
        .map(|s| s.net.as_str())
        .collect();
    assert!(!cell_wells.is_empty());
    assert!(
        cell_wells.iter().all(|&net| net == "vdd"),
        "cell wells: {cell_wells:?}"
    );
    let lib_wells: Vec<&str> = top_geometry(&lib)
        .shapes
        .iter()
        .filter(|s| s.layer == "nwell")
        .map(|s| s.net.as_str())
        .collect();
    assert_eq!(lib_wells, cell_wells);
}

#[test]
fn a_well_that_no_tap_ties_carries_no_net() {
    let (mut drawing, mut inputs, _module) =
        standard_inverter_unfinalized("GF180MCUD", 1, "untied_nwell");
    add_block(&mut drawing, "nwell", UNTIED_WELL, "vdd");
    let (lib, _b) = finish_cell(&mut drawing, &mut inputs, "untied_nwell");
    let well_states: BTreeSet<(bool, &str)> = top_geometry(&lib)
        .shapes
        .iter()
        .filter(|s| s.layer == "nwell")
        .map(|s| (rect_of(s.rect.as_option()) == UNTIED_WELL, s.net.as_str()))
        .collect();
    assert_eq!(well_states, BTreeSet::from([(false, "vdd"), (true, "")]));
}

#[test]
fn a_placed_blocks_well_that_only_the_cell_ties_is_refused() {
    let (m1, lib1, b1) = standard_inverter("GF180MCUD", 1, "well_child_x1");
    let (m2, lib2, b2) = untied_well_inverter("GF180MCUD", 2, "well_child_x2");

    // Control: without a parent tap inside X2's untied well, finishing succeeds.
    let (mut baseline_drawing, mut baseline_inputs) = place_and_wire_two(
        "GF180MCUD",
        (m1.clone(), lib1.clone(), b1.clone()),
        (m2.clone(), lib2.clone(), b2.clone()),
        "well_parent_baseline",
    );
    finish_cell(
        &mut baseline_drawing,
        &mut baseline_inputs,
        "well_parent_baseline",
    );

    // Adding a parent tap + nplus inside X2's untied n-well is refused.
    let (mut drawing, mut inputs) = place_and_wire_two(
        "GF180MCUD",
        (m1, lib1, b1),
        (m2, lib2, b2),
        "well_parent_tied",
    );
    let x2 = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "X2")
        .expect("X2 placement");
    let well = draw_finishing::transform_of(x2).rect(&UNTIED_WELL);
    let tap = Rect::new(
        well.x0 + 500,
        well.y0 + 500,
        well.x0 + 1_000,
        well.y0 + 1_000,
    );
    add_block(&mut drawing, "tap", tap, "vdd");
    add_block(
        &mut drawing,
        "nplus",
        tap.grown(200, 200).expect("grown nplus"),
        "",
    );
    let refusal = expect_refused(&mut drawing, &mut inputs, "well_parent_tied");
    assert!(
        refusal.contains(&format!(
            "X2's n-well at {well} is tied to vdd by taps outside its block alone: \
             a placed block ties its n-wells with taps of its own"
        )),
        "unexpected refusal:\n{refusal}"
    );
}

#[test]
fn the_abutting_edges_are_recorded_in_the_cell() {
    let (_m, plain_lib, _b) = standard_inverter("GF180MCUD", 1, "abut_none");
    assert!(top_geometry(&plain_lib).abutting.is_empty());

    let (mut drawing, mut inputs, _module) = draw_inverter_unfinalized(InverterConfig {
        pdk_env: "GF180MCUD",
        module_name: "inverter_1um".into(),
        w_um: 1,
        pmos_name: "MP",
        nmos_name: "MN",
        nmos_dummies: None,
        spaced_vdd_pmos_nm: None,
        single_cuts_vdd: true,
        extra_ports: Vec::new(),
        abut: vec!["bottom".into(), "top".into()],
        graph: inverter_graph(),
        tag: "abut_top_bottom",
    });
    let (lib, _b) = finish_cell(&mut drawing, &mut inputs, "abut_top_bottom");
    assert_eq!(
        top_geometry(&lib).abutting,
        vec![
            EnumValue::from(port::Edge::TOP),
            EnumValue::from(port::Edge::BOTTOM),
        ]
    );
}

#[test]
fn short_is_refused_with_exact_shapes() {
    let (mut drawing, mut inputs, _m) = standard_inverter_unfinalized("GF180MCUD", 1, "short");
    add_block(
        &mut drawing,
        "m2",
        Rect::new(100_000, 0, 101_000, 1_000),
        "a",
    );
    add_block(
        &mut drawing,
        "m2",
        Rect::new(101_000, 0, 102_000, 1_000),
        "y",
    );
    let refusal = expect_refused(&mut drawing, &mut inputs, "short");
    assert!(
        refusal.contains(
            "a and y are shorted: m2 (100, 0)-(101, 1) um (a) touches m2 (101, 0)-(102, 1) um (y)"
        ),
        "unexpected refusal:\n{refusal}"
    );
}

#[test]
fn open_is_refused() {
    let (mut drawing, mut inputs, _m) = standard_inverter_unfinalized("GF180MCUD", 1, "open");
    add_block(
        &mut drawing,
        "m1",
        Rect::new(100_000, 0, 101_000, 1_000),
        "a",
    );
    let refusal = expect_refused(&mut drawing, &mut inputs, "open");
    assert!(
        refusal.contains("a is in 2 unconnected pieces, e.g. at "),
        "missing open count in:\n{refusal}"
    );
    assert!(
        refusal.contains("m1 (100, 0)-(101, 1) um"),
        "missing stray m1 rect in:\n{refusal}"
    );
}

#[test]
fn floating_island_is_refused_once() {
    let (mut drawing, mut inputs, _m) = standard_inverter_unfinalized("GF180MCUD", 1, "floating");
    add_block(
        &mut drawing,
        "m1",
        Rect::new(100_000, 0, 101_000, 1_000),
        "a",
    );
    add_block(
        &mut drawing,
        "via1",
        Rect::new(100_100, 100, 100_360, 360),
        "a",
    );
    add_block(
        &mut drawing,
        "m2",
        Rect::new(100_000, 0, 101_000, 3_000),
        "a",
    );
    let refusal = expect_refused(&mut drawing, &mut inputs, "floating");
    assert!(
        refusal.contains(
            "a piece of net a floats: 3 shapes on m1, m2 and via1 within (100, 0)-(101, 3) um, \
             e.g. m1 (100, 0)-(101, 1) um, reach no gate, diffusion, tap, resistor head, \
             capacitor plate or pin"
        ),
        "unexpected refusal:\n{refusal}"
    );
    assert_eq!(refusal.matches("floats").count(), 1, "refusal:\n{refusal}");
}

#[test]
fn a_childs_pin_ends_no_piece_in_its_parent() {
    let (mut child_drawing, mut child_inputs, child_module) =
        draw_inverter_unfinalized(InverterConfig {
            pdk_env: "GF180MCUD",
            module_name: "stubbed".into(),
            w_um: 1,
            pmos_name: "MP",
            nmos_name: "MN",
            nmos_dummies: None,
            spaced_vdd_pmos_nm: None,
            single_cuts_vdd: true,
            extra_ports: vec![no_connect_port("p")],
            abut: Vec::new(),
            graph: inverter_graph(),
            tag: "stubbed_child",
        });
    let child_shapes_box = Rect::bounding(
        child_drawing
            .cell
            .shapes
            .iter()
            .map(|s| rect_of(s.rect.as_option())),
    )
    .expect("child bbox");
    let stub = Rect::new(
        child_shapes_box.x1 + 2_000,
        0,
        child_shapes_box.x1 + 3_000,
        1_000,
    );
    add_block(&mut child_drawing, "m2", stub, "p");
    add_pin(&mut child_drawing, "p", "m2", stub);
    let (child_lib, child_bytes) =
        finish_cell(&mut child_drawing, &mut child_inputs, "stubbed_child");

    let parent_module = Module {
        name: "stub_holder".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "n".into(),
                "vdd".into(),
                "vss".into(),
                "y".into(),
            ],
            instances: vec![Instance {
                name: "X1".into(),
                module: "stubbed".into(),
                connections: vec![
                    Connection {
                        port: "a".into(),
                        net: "a".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "y".into(),
                        net: "y".into(),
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
                        port: "p".into(),
                        net: "n".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut parent_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("stub_holder.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech_of("GF180MCUD"),
        package: Package {
            top: "stub_holder".into(),
            modules: vec![parent_module, child_module],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([Child::new(
            child_lib.clone(),
            child_bytes,
            "stubbed_layout".to_string(),
        )]),
        subcells: Vec::new(),
        declarations: Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(&["X1"], "child")],
                ..Default::default()
            }],
            ..Default::default()
        },
        statements: Statements::default(),
    };
    let mut parent_drawing =
        place_through_draw_rows(&mut parent_inputs, vec![child_lib.clone()], "stub_holder");
    let x1_t = draw_finishing::transform_of(&parent_drawing.cell.placements[0]);
    let mut placed_stub = None;
    for pin in &top_geometry(&child_lib).pins {
        let rect = x1_t.rect(&rect_of(pin.rect.as_option()));
        if pin.net == "p" {
            placed_stub = Some(rect);
        } else {
            add_block(&mut parent_drawing, &pin.layer, rect, &pin.net);
            add_pin(&mut parent_drawing, &pin.net, &pin.layer, rect);
        }
    }
    let placed_stub = placed_stub.expect("X1 pin p");
    let refusal = expect_refused(&mut parent_drawing, &mut parent_inputs, "stub_holder");
    assert!(
        refusal.contains(&format!(
            "a piece of net n floats: m2 {placed_stub} reaches no gate, diffusion, tap, \
             resistor head, capacitor plate or pin; it holds X1's pin of p, which reaches \
             nothing in X1 and so ends no piece here: connect n to a terminal, or delete the pin"
        )),
        "unexpected refusal:\n{refusal}"
    );
}

/// Builds a two-stage inverter chain whose children are `ExternalGds` cells
/// placed at `(0, 0)` and `(0, 2000)`, wired on `m4` except for `vss` (left
/// for the caller to draw).
///
/// Finish-only exception: production `rows_placing` refuses `ExternalGds`
/// cells inside `Instances` rows (`ledare/layout/rows/instances.rs`), so this
/// helper inserts `X1` and `X2` directly into `Drawing.cell.placements`. Its
/// GDS bytes are generated by `cell_gds::write` from matching `m4` shapes and
/// pins for `a`, `y`, `vdd`, and `vss` so the GDS geometry matches the
/// declared `ExternalGds.pins`.
fn external_gds_chain_without_vss() -> (Drawing, Inputs) {
    external_gds_chain_named("chain")
}

/// `external_gds_chain_without_vss`'s chain, its top module named `top`.
fn external_gds_chain_named(top: &str) -> (Drawing, Inputs) {
    let tech = tech_of("GF180MCUD");
    let child_mod = inverter_module_named(&tech, "inverter_1um", 1, "MP", "MN", Vec::new());
    let gds_pin_rects = [
        ("a", Rect::new(0, 0, 500, 500)),
        ("y", Rect::new(1_000, 0, 1_500, 500)),
        ("vdd", Rect::new(2_000, 0, 2_500, 500)),
        ("vss", Rect::new(3_000, 0, 3_500, 500)),
    ];
    let gds_shapes: Vec<Shape> = gds_pin_rects
        .iter()
        .map(|&(net, rect)| shape_msg("m4", rect, net, ShapeSource::BLOCK))
        .collect();
    let gds_pins: Vec<Pin> = gds_pin_rects
        .iter()
        .map(|&(net, rect)| pin_msg(net, "m4", rect))
        .collect();
    let source_lib = Library {
        top: child_mod.name.clone(),
        pdk: "gf180mcuD".into(),
        cells: vec![Cell {
            name: child_mod.name.clone(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: gds_shapes,
                pins: gds_pins.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let valid_gds =
        cell_gds::write(&source_lib, &tech, cell_gds::FRACTURED).expect("write matching GDS");
    let child_lib = Library {
        top: child_mod.name.clone(),
        pdk: "gf180mcuD".into(),
        cells: vec![Cell {
            name: child_mod.name.clone(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: valid_gds,
                cell: child_mod.name.clone(),
                pins: gds_pins,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();

    let parent_mod = Module {
        name: top.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "mid".into(),
                "vdd".into(),
                "vss".into(),
                "y".into(),
            ],
            instances: vec![
                Instance {
                    name: "X1".into(),
                    module: child_mod.name.clone(),
                    connections: inv_connections("a", "mid"),
                    ..Default::default()
                },
                Instance {
                    name: "X2".into(),
                    module: child_mod.name.clone(),
                    connections: inv_connections("mid", "y"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("chain.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: Package {
            top: top.into(),
            modules: vec![parent_mod, child_mod.clone()],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([Child::new(
            child_lib,
            child_bytes,
            "external_gds".to_string(),
        )]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    let mut drawing = Drawing::default();
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: child_mod.name.clone(),
        x: 0,
        y: 0,
        ..Default::default()
    });
    drawing.cell.placements.push(Placement {
        name: "X2".into(),
        cell: child_mod.name,
        x: 0,
        y: 2_000,
        ..Default::default()
    });
    for rect in [
        Rect::new(1_000, 0, 1_500, 1_500),
        Rect::new(0, 1_000, 1_500, 1_500),
        Rect::new(0, 1_000, 500, 2_500),
    ] {
        add_block(&mut drawing, "m4", rect, "mid");
    }
    for (net, rect) in [
        ("a", Rect::new(0, 0, 500, 500)),
        ("y", Rect::new(1_000, 2_000, 1_500, 2_500)),
        ("vdd", Rect::new(2_000, 0, 2_500, 2_500)),
    ] {
        add_block(&mut drawing, "m4", rect, net);
        add_pin(&mut drawing, net, "m4", rect);
    }
    (drawing, inputs)
}

#[test]
fn cells_drawn_elsewhere_stand_for_what_they_hold() {
    let (mut drawing, mut inputs) = external_gds_chain_without_vss();
    let vss = Rect::new(3_000, 0, 3_500, 2_500);
    add_block(&mut drawing, "m4", vss, "vss");
    add_pin(&mut drawing, "vss", "m4", vss);
    finish_cell(&mut drawing, &mut inputs, "external_gds_chain");
}

#[test]
fn the_drawings_cells_are_sorted_by_name() {
    // The Drawing that the golden test hashes (`--drawing`): its cells by
    // name, the top, `zeta`, after the cell that it places, `inverter_1um`.
    let (mut drawing, mut inputs) = external_gds_chain_named("zeta");
    let vss = Rect::new(3_000, 0, 3_500, 2_500);
    add_block(&mut drawing, "m4", vss, "vss");
    add_pin(&mut drawing, "vss", "m4", vss);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "freeze", "{:?}", checked.refusal);
    let written = checked.written.expect("written files");
    let (_, bytes) = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--drawing")
        .expect("--drawing output");
    let drawn = golden_rust_proto::ledare::Drawing::decode_from_slice(bytes).expect("a Drawing");
    let names: Vec<&str> = drawn.cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["inverter_1um", "zeta"]);
}

#[test]
fn a_pin_may_span_several_shapes_of_its_net() {
    let (mut drawing, mut inputs) = external_gds_chain_without_vss();
    add_block(&mut drawing, "m4", Rect::new(3_000, 0, 3_500, 1_200), "vss");
    add_block(
        &mut drawing,
        "m4",
        Rect::new(3_000, 1_200, 3_500, 2_500),
        "vss",
    );
    add_pin(&mut drawing, "vss", "m4", Rect::new(3_000, 0, 3_500, 2_500));
    finish_cell(&mut drawing, &mut inputs, "pin_spans_shapes");
}

#[test]
fn a_pin_over_a_gap_in_its_nets_metal_is_refused() {
    let (mut drawing, mut inputs) = external_gds_chain_without_vss();
    for rect in [
        Rect::new(3_000, 0, 3_500, 2_500),
        Rect::new(4_000, 0, 4_500, 2_500),
        Rect::new(3_000, 2_000, 4_500, 2_500),
    ] {
        add_block(&mut drawing, "m4", rect, "vss");
    }
    let over = Rect::new(3_000, 0, 4_500, 500);
    add_pin(&mut drawing, "vss", "m4", over);
    let refusal = expect_refused(&mut drawing, &mut inputs, "pin_over_gap");
    assert_eq!(
        refusal,
        "chain:\n  pin vss at m4 (3, 0)-(4.5, 0.5) um is not on a shape of its net"
    );
}

#[test]
fn pins_are_on_shapes_of_their_net() {
    let (mut drawing, mut inputs, _m) =
        standard_inverter_unfinalized("GF180MCUD", 1, "pin_off_net");
    let y_pin = drawing
        .cell
        .pins
        .iter()
        .find(|p| p.net == "y")
        .expect("y pin")
        .clone();
    let y_rect = rect_of(y_pin.rect.as_option());
    add_pin(&mut drawing, "a", &y_pin.layer, y_rect);
    let refusal = expect_refused(&mut drawing, &mut inputs, "pin_off_net");
    assert!(
        refusal.contains(&format!(
            "pin a at {} {y_rect} is not on a shape of its net",
            y_pin.layer
        )),
        "unexpected refusal:\n{refusal}"
    );
}

#[test]
fn shapes_are_on_the_grid() {
    let (mut drawing, mut inputs, _m) = standard_inverter_unfinalized("GF180MCUD", 1, "off_grid");
    add_block(
        &mut drawing,
        "m2",
        Rect::new(100_000, 0, 101_002, 1_000),
        "a",
    );
    let refusal = expect_refused(&mut drawing, &mut inputs, "off_grid");
    assert!(
        refusal.contains("off the 5 nm grid: m2 (100, 0)-(101.002, 1) um (a)"),
        "unexpected refusal:\n{refusal}"
    );
}

#[test]
fn blocks_are_placed_on_the_grid() {
    let (m1, lib1, b1) = standard_inverter("GF180MCUD", 1, "grid_x1");
    let (m2, lib2, b2) = standard_inverter("GF180MCUD", 2, "grid_x2");
    let (mut drawing, mut inputs) = place_and_wire_two(
        "GF180MCUD",
        (m1, lib1, b1),
        (m2, lib2, b2),
        "off_grid_block",
    );
    let x2 = drawing
        .cell
        .placements
        .iter_mut()
        .find(|p| p.name == "X2")
        .expect("X2 placement");
    assert_eq!(x2.x % 5, 0, "X2 starts on the 5 nm grid");
    assert_eq!(x2.y % 5, 0, "X2 starts on the 5 nm grid");
    x2.x += 3;
    let moved_x = x2.x;
    let moved_y = x2.y;
    let refusal = expect_refused(&mut drawing, &mut inputs, "off_grid_block");
    let x_um = python_um(moved_x);
    let y_um = python_um(moved_y);
    assert!(
        refusal.contains(&format!("off the 5 nm grid: X2 at ({x_um}, {y_um}) um")),
        "unexpected refusal:\n{refusal}"
    );
}

fn python_um(nm: i64) -> String {
    let v = (nm as f64) / 1000.0;
    format!("{v}")
}

#[test]
fn nets_of_blocks_are_named_as_in_the_parent() {
    let (m1, lib1, b1) = standard_inverter("GF180MCUD", 1, "rename_x1");
    let (m2, lib2, b2) = standard_inverter("GF180MCUD", 2, "rename_x2");
    let (mut drawing, mut inputs) = place_and_wire_two(
        "GF180MCUD",
        (m1, lib1.clone(), b1),
        (m2, lib2, b2),
        "parent_short",
    );
    let x1 = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "X1")
        .expect("X1 placement");
    // Pick a child-only m1 conductor on X1's port `y`, which maps to the
    // distinct parent net `y1`. The parent draws no `m1` shapes over it, so
    // the short can only arise from X1's own flattened shape renamed `y` -> `y1`.
    let child_y_m1 = top_geometry(&lib1)
        .shapes
        .iter()
        .find(|s| s.layer == "m1" && s.net == "y")
        .expect("X1 m1 shape on y");
    let y1_rect = draw_finishing::transform_of(x1).rect(&rect_of(child_y_m1.rect.as_option()));
    assert!(
        drawing
            .cell
            .shapes
            .iter()
            .all(|s| s.layer != "m1" || !rect_of(s.rect.as_option()).touches(&y1_rect)),
        "parent must not draw m1 touching X1's child-only y shape {y1_rect}"
    );
    add_block(&mut drawing, "m1", y1_rect, "vdd");
    let refusal = expect_refused(&mut drawing, &mut inputs, "parent_short");
    assert_eq!(
        refusal,
        "two_inverter_2um:\n  \
         vdd and y1 are shorted: m1 (-1.59, 1.005)-(-1.33, 1.815) um (vdd) touches m1 (-1.59, \
         1.005)-(-1.33, 1.815) um (y1)\n  \
         vdd is in 2 unconnected pieces, e.g. at m3 (-2.395, 4.44)-(-2.115, 4.96) um; m1 (-1.59, \
         1.005)-(-1.33, 1.815) um\n  \
         a piece of net vdd floats: m1 (-1.59, 1.005)-(-1.33, 1.815) um reaches no gate, \
         diffusion, tap, resistor head, capacitor plate or pin\n\n\
         Rows:\n\
         Native rows (top to bottom):\n\
         instances('X1 X2', name='pair'): active y = 0 to 9.94 um\n\
         minimum gaps (nm): ()"
    );
}

// =========================================================================
// PassivesTest
// =========================================================================

fn resistors_package(tech: &Tech, bodies: &[&str]) -> Package {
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
    let mut devices = Vec::new();
    let mut ports = vec![port_msg("vss", port::Direction::INOUT, port::Role::GROUND)];
    let mut nets = vec!["vss".to_string()];
    let mut extra_bodies: BTreeSet<&str> = BTreeSet::new();
    for (k, &body) in bodies.iter().enumerate() {
        let a = format!("a{k}");
        let b = format!("b{k}");
        devices.push(Device {
            name: format!("R{k}"),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: a.clone(),
                b: b.clone(),
                body: body.into(),
                cell: cls.cell.clone(),
                device_class: cls.name.clone(),
                width_nm,
                length_nm: 5_000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
        ports.push(port_msg(&a, port::Direction::INOUT, port::Role::SIGNAL));
        ports.push(port_msg(&b, port::Direction::INOUT, port::Role::SIGNAL));
        nets.push(a);
        nets.push(b);
        if body != "vss" {
            extra_bodies.insert(body);
        }
    }
    for body in extra_bodies {
        ports.push(port_msg(body, port::Direction::INOUT, port::Role::SIGNAL));
        nets.push(body.into());
    }
    nets.sort();
    nets.dedup();
    Package {
        top: "resistors".into(),
        modules: vec![Module {
            name: "resistors".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn draw_resistor_rows(bodies: &[&str], tag: &str) -> (Drawing, Inputs) {
    let tech = tech_of("GF180MCUD");
    let package = resistors_package(&tech, bodies);
    let rows = (0..bodies.len())
        .map(|k| DeclaredRow {
            row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                left: vec![format!("R{k}")],
                name: str_value(&format!("r{k}")),
                tap: str_value("down"),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("resistors.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new([]),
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
            form: rows_placing::Form::Script,
        },
        rows_placing::Carried::default(),
    )
    .expect("place resistor rows");
    let rows_msg = placed_rows.placed.rows.as_option().expect("placed rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_layout_finish_{}_{}.binpb",
        std::process::id(),
        tag
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw resistor rows");
    let _ = std::fs::remove_file(&rows_file);

    for k in 0..bodies.len() {
        for pin_name in [
            format!("r{k}.R{k}.a"),
            format!("r{k}.R{k}.b"),
            format!("r{k}.rail"),
        ] {
            let pin = rows_msg
                .pins
                .iter()
                .find(|p| p.name == pin_name)
                .unwrap_or_else(|| panic!("missing pin {pin_name}"));
            let shape = pin.shape.as_option().expect("pin shape");
            add_pin(
                &mut drawing,
                &shape.net,
                &shape.layer,
                rect_of(shape.rect.as_option()),
            );
        }
    }
    (drawing, inputs)
}

#[test]
fn the_substrate_is_one_net() {
    // Control: both resistor rows sharing body net vss, with their rails joined
    // on m1 outside the resistors, finish cleanly.
    let (mut ok_drawing, mut ok_inputs) = draw_resistor_rows(&["vss", "vss"], "res_same_body");
    let vss_rails: Vec<Rect> = ok_drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "vss")
        .map(|p| rect_of(p.rect.as_option()))
        .collect();
    assert_eq!(vss_rails.len(), 2);
    let y0 = vss_rails[0].y0.min(vss_rails[1].y0);
    let y1 = vss_rails[0].y1.max(vss_rails[1].y1);
    let strap_x = -4_000;
    add_block(
        &mut ok_drawing,
        "m1",
        Rect::new(strap_x, y0, strap_x + 500, y1),
        "vss",
    );
    for rail in &vss_rails {
        add_block(
            &mut ok_drawing,
            "m1",
            Rect::new(strap_x, rail.y0, rail.x0, rail.y1),
            "vss",
        );
    }
    finish_cell(&mut ok_drawing, &mut ok_inputs, "res_same_body");

    // Different body nets (vdd and vss) short through the substrate.
    let (mut drawing, mut inputs) = draw_resistor_rows(&["vdd", "vss"], "res_short_body");
    let refusal = expect_refused(&mut drawing, &mut inputs, "res_short_body");
    assert_eq!(
        refusal,
        "resistors:\n  \
         vdd and vss are shorted through the substrate, which taps tie to each: tap (-0.9, \
         6.59)-(0.9, 6.95) um (vdd); tap (-0.9, -1.67)-(0.9, -1.31) um (vss)\n\n\
         Rows:\n\
         Native rows (top to bottom):\n\
         resistors('R0', name='r0', tap='down'): active y = 6.58 to 13.88 um\n\
         resistors('R1', name='r1', tap='down'): active y = -1.68 to 5.62 um\n\
         gaps (nm): (420,), stated as (auto)"
    );
}

// =========================================================================
// HierarchyTest
// =========================================================================

#[test]
fn blocks_are_placed_cells() {
    let (m1, lib1, b1) = standard_inverter("GF180MCUD", 1, "hier_x1");
    let (m2, lib2, b2) = standard_inverter("GF180MCUD", 2, "hier_x2");
    let (mut drawing, mut inputs) = place_and_wire_two(
        "GF180MCUD",
        (m1.clone(), lib1, b1),
        (m2.clone(), lib2, b2),
        "hier_two",
    );
    let (lib, _bytes) = finish_cell(&mut drawing, &mut inputs, "hier_two");
    assert_eq!(lib.top, "two_inverter_2um");
    assert_eq!(lib.cells.len(), 3);
    let top = top_geometry(&lib);
    let mut inst_cells: Vec<&str> = top.placements.iter().map(|p| p.cell.as_str()).collect();
    inst_cells.sort();
    assert_eq!(inst_cells, vec![m1.name.as_str(), m2.name.as_str()]);
    for name in [&m1.name, &m2.name] {
        let child = lib
            .cells
            .iter()
            .find(|c| c.name == *name)
            .expect("child cell");
        let geom = match &child.body {
            Some(cell::Body::Geometry(g)) => g,
            other => panic!("expected Geometry, got {other:?}"),
        };
        assert!(geom.placements.is_empty());
        let pin_nets: BTreeSet<&str> = geom.pins.iter().map(|p| p.net.as_str()).collect();
        assert_eq!(pin_nets, BTreeSet::from(["a", "vdd", "vss", "y"]));
    }
    let top_pins: BTreeSet<&str> = top.pins.iter().map(|p| p.net.as_str()).collect();
    assert_eq!(top_pins, BTreeSet::from(["a", "vdd", "vss", "y1", "y2"]));
}

#[test]
fn a_module_has_one_cell() {
    // Parameters that differ only in how they are written (`1 um` vs `1000 nm`)
    // canonicalize to the same module, so both instances place one cell.
    let len_um = Length {
        value: Some(length::Value::Um(1.0)),
        ..Default::default()
    };
    let len_nm = Length {
        value: Some(length::Value::Nm(1_000)),
        ..Default::default()
    };
    assert_ne!(len_um, len_nm);
    assert_ne!(len_um.encode_to_vec(), len_nm.encode_to_vec());

    let (m_um, lib_um, b_um) = canonical_inverter("GF180MCUD", &len_um, false, "one_cell_um");
    let (m_nm, lib_nm, b_nm) = canonical_inverter("GF180MCUD", &len_nm, false, "one_cell_nm");
    assert_eq!(m_um, m_nm);
    assert_eq!(m_um.name, m_nm.name);
    assert_eq!(b_um, b_nm);

    let (mut drawing, mut inputs) = place_and_wire_two(
        "GF180MCUD",
        (m_um.clone(), lib_um, b_um),
        (m_nm.clone(), lib_nm, b_nm),
        "one_cell_two",
    );
    let (lib, _bytes) = finish_cell(&mut drawing, &mut inputs, "one_cell_two");
    // Both instances share one child cell in the Library (top + 1 inverter).
    assert_eq!(lib.cells.len(), 2);
    let top = top_geometry(&lib);
    assert_eq!(top.placements.len(), 2);
    assert_eq!(top.placements[0].cell, m_um.name);
    assert_eq!(top.placements[1].cell, m_nm.name);
}

/// Triggers a sibling conflict between `1 um` (standard) and `1000 nm` (spaced)
/// under their shared canonical hashed module name, returning both canonical
/// `1 um` children (`standard`, `spaced`) so callers can reuse the exact
/// hash-derived module name after the conflict.
fn expect_sibling_conflict(pdk_env: &str, tag: &str) -> (BuiltCell, BuiltCell) {
    let len_um = Length {
        value: Some(length::Value::Um(1.0)),
        ..Default::default()
    };
    let len_nm = Length {
        value: Some(length::Value::Nm(1_000)),
        ..Default::default()
    };
    let (m1, lib1, b1) =
        canonical_inverter(pdk_env, &len_um, false, &format!("{tag}_std_{pdk_env}"));
    let (m2, lib2, b2) =
        canonical_inverter(pdk_env, &len_nm, true, &format!("{tag}_spc_{pdk_env}"));
    assert_eq!(m1, m2);
    assert_eq!(lib1.top, lib2.top);
    assert_ne!(b1, b2);

    let canonical_name = m1.name.clone();
    let package = two_package(m1.clone(), m2.clone());
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("two.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech_of(pdk_env),
        package,
        bindings: None,
        children: Children::new([
            Child::new(lib1.clone(), b1.clone(), "inverter_layout".to_string()),
            Child::new(
                lib2.clone(),
                b2.clone(),
                "other_inverter_layout".to_string(),
            ),
        ]),
        subcells: Vec::new(),
        declarations: Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(&["X1", "X2"], "pair")],
                ..Default::default()
            }],
            ..Default::default()
        },
        statements: Statements::default(),
    };
    let rows_file = std::env::temp_dir().join(format!(
        "draw_layout_finish_never_{}_{tag}_{pdk_env}.binpb",
        std::process::id()
    ));
    let err = draw_rows::placed("two_conflict", rows_file.as_os_str(), &mut inputs)
        .expect_err("conflicting cells of one module must be refused");
    match err {
        Failure::Refused(words) => assert_eq!(
            words,
            format!(
                "two_conflict: the rows that its stick diagram declares can't be placed:\n\
                 two_{canonical_name}: instances('X1 X2', name='pair'): X1: the cells given of its \
                 module, {canonical_name}, differ, from inverter_layout and from \
                 other_inverter_layout, and a layout holds one cell of a name: two different \
                 cells are named {canonical_name}"
            ),
            "{pdk_env}: unexpected refusal"
        ),
        other => panic!("{pdk_env}: expected Failure::Refused, got {other:?}"),
    }
    ((m1, lib1, b1), (m2, lib2, b2))
}

#[test]
fn a_module_has_one_layout() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let _ = expect_sibling_conflict(pdk_env, "same_mod");
    }
}

#[test]
fn a_failed_hierarchy_does_not_restrict_later_layouts() {
    // Immediately after a conflicting pair of siblings (`1 um` vs `1000 nm`),
    // drawing `two` reusing the exact canonical `1 um` child (same hash-derived
    // module name that conflicted) beside a canonical `2 um` spaced child
    // succeeds with no stale entry blocking the hash-derived name.
    let len_2um = Length {
        value: Some(length::Value::Um(2.0)),
        ..Default::default()
    };
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let ((m1, lib1, b1), _spaced_1um) =
            expect_sibling_conflict(pdk_env, "after_sibling_conflict");
        let (m2, lib2_spc, b2_spc) = canonical_inverter(
            pdk_env,
            &len_2um,
            true,
            &format!("after_sib_x2_spc_{pdk_env}"),
        );
        let canonical_1um = m1.name.clone();
        let (mut d, mut i) = place_and_wire_two(
            pdk_env,
            (m1, lib1.clone(), b1),
            (m2, lib2_spc.clone(), b2_spc),
            &format!("after_sib_two_{pdk_env}"),
        );
        let (lib, _bytes) = finish_cell(&mut d, &mut i, &format!("after_sib_two_{pdk_env}"));
        assert_eq!(lib.cells.len(), 3);
        let kept_1um = lib
            .cells
            .iter()
            .find(|c| c.name == canonical_1um)
            .expect("canonical 1 um cell in finished Library");
        assert_eq!(kept_1um, &lib1.cells[0]);
        let kept_2um = lib
            .cells
            .iter()
            .find(|c| c.name == lib2_spc.top)
            .expect("canonical 2 um spaced cell in finished Library");
        assert_eq!(kept_2um, &lib2_spc.cells[0]);
    }
}

#[test]
fn independent_hierarchies_may_choose_different_layouts() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (m1, lib1, b1) = standard_inverter(pdk_env, 1, &format!("indep_x1_{pdk_env}"));
        let (m2, lib2_std, b2_std) =
            standard_inverter(pdk_env, 2, &format!("indep_x2_std_{pdk_env}"));
        let (_m2b, lib2_spc, b2_spc) =
            spaced_inverter(pdk_env, 2, &format!("indep_x2_spc_{pdk_env}"));

        let (mut d1, mut i1) = place_and_wire_two(
            pdk_env,
            (m1.clone(), lib1.clone(), b1.clone()),
            (m2.clone(), lib2_std.clone(), b2_std),
            &format!("indep_first_{pdk_env}"),
        );
        let (first_lib, first_bytes) =
            finish_cell(&mut d1, &mut i1, &format!("indep_first_{pdk_env}"));

        let (mut d2, mut i2) = place_and_wire_two(
            pdk_env,
            (m1, lib1, b1),
            (m2, lib2_spc.clone(), b2_spc),
            &format!("indep_second_{pdk_env}"),
        );
        let (second_lib, second_bytes) =
            finish_cell(&mut d2, &mut i2, &format!("indep_second_{pdk_env}"));

        assert_eq!(first_lib.top, second_lib.top);
        assert_ne!(first_bytes, second_bytes);
        assert_eq!(first_lib.cells.len(), 3);
        assert_eq!(second_lib.cells.len(), 3);
        let first_x2 = first_lib
            .cells
            .iter()
            .find(|c| c.name == "inverter_2um")
            .expect("first inverter_2um");
        let second_x2 = second_lib
            .cells
            .iter()
            .find(|c| c.name == "inverter_2um")
            .expect("second inverter_2um");
        assert_eq!(first_x2, &lib2_std.cells[0]);
        assert_eq!(second_x2, &lib2_spc.cells[0]);
    }
}

#[test]
fn layout_conflicts_across_hierarchy_levels_fail_at_finish_and_leave_later_layouts_free() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (m1, lib1, b1) = standard_inverter(pdk_env, 1, &format!("nested_x1_{pdk_env}"));
        let (m2, lib2_std, b2_std) =
            standard_inverter(pdk_env, 2, &format!("nested_x2_std_{pdk_env}"));
        let (_m2b, lib2_spc, b2_spc) =
            spaced_inverter(pdk_env, 2, &format!("nested_x2_spc_{pdk_env}"));

        // Build `two` with X2 drawn by the spaced layout.
        let (mut inner_d, mut inner_i) = place_and_wire_two(
            pdk_env,
            (m1.clone(), lib1.clone(), b1.clone()),
            (m2.clone(), lib2_spc.clone(), b2_spc.clone()),
            &format!("nested_inner_{pdk_env}"),
        );
        let (inner_lib, inner_bytes) = finish_cell(
            &mut inner_d,
            &mut inner_i,
            &format!("nested_inner_{pdk_env}"),
        );
        let two_mod = inner_i
            .package
            .modules
            .iter()
            .find(|m| m.name == inner_lib.top)
            .expect("two module")
            .clone();

        // `nested` places X1 (`two`, containing spaced inverter_2um) and X2 (standard inverter_2um).
        let nested_mod = Module {
            name: "nested".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
                port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".into(), "vdd".into(), "vss".into(), "y".into()],
                instances: vec![
                    Instance {
                        name: "X1".into(),
                        module: two_mod.name.clone(),
                        connections: vec![
                            Connection {
                                port: "a".into(),
                                net: "a".into(),
                                ..Default::default()
                            },
                            Connection {
                                port: "y1".into(),
                                net: "y".into(),
                                ..Default::default()
                            },
                            Connection {
                                port: "y2".into(),
                                net: "y".into(),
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
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".into(),
                        module: m2.name.clone(),
                        connections: inv_connections("a", "y"),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut nested_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("nested.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: tech_of(pdk_env),
            package: Package {
                top: "nested".into(),
                modules: vec![nested_mod, two_mod, m1.clone(), m2.clone()],
                ..Default::default()
            },
            bindings: None,
            children: Children::new([
                Child::new(inner_lib.clone(), inner_bytes, "two_layout".to_string()),
                Child::new(lib2_std.clone(), b2_std, "inverter_layout".to_string()),
            ]),
            subcells: Vec::new(),
            declarations: Declarations {
                frames: vec![DeclaredFrame {
                    rows: vec![instances_row(&["X1", "X2"], "top")],
                    ..Default::default()
                }],
                ..Default::default()
            },
            statements: Statements::default(),
        };
        let mut nested_drawing = place_through_draw_rows(
            &mut nested_inputs,
            vec![inner_lib, lib2_std],
            &format!("nested_{pdk_env}"),
        );
        let (checked, failure) = draw_finishing::checked(&mut nested_drawing, &mut nested_inputs);
        assert_eq!(checked.terminal, "cells");
        match failure {
            Some(Failure::Refused(words)) => assert_eq!(
                words, "nested: two different cells are named inverter_2um",
                "{pdk_env}: unexpected conflict failure"
            ),
            other => panic!("{pdk_env}: expected Failure::Refused at cells, got {other:?}"),
        }

        // A failed hierarchy does not restrict a later layout using the spaced inverter.
        let (mut later_d, mut later_i) = place_and_wire_two(
            pdk_env,
            (m1, lib1, b1),
            (m2, lib2_spc, b2_spc),
            &format!("later_after_fail_{pdk_env}"),
        );
        let (later_lib, _b) = finish_cell(
            &mut later_d,
            &mut later_i,
            &format!("later_after_fail_{pdk_env}"),
        );
        assert_eq!(later_lib.cells.len(), 3);
    }
}

#[test]
fn every_instance_is_placed() {
    let (m1, lib1, b1) = standard_inverter("GF180MCUD", 1, "unplaced_x1");
    let (m2, lib2, b2) = standard_inverter("GF180MCUD", 4, "unplaced_x2");
    let package = two_package(m1, m2);
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("partial.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech_of("GF180MCUD"),
        package,
        bindings: None,
        children: Children::new([
            Child::new(lib1.clone(), b1, "inverter_1um".to_string()),
            Child::new(lib2.clone(), b2, "inverter_4um".to_string()),
        ]),
        subcells: Vec::new(),
        declarations: Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(&["X1"], "only_x1")],
                ..Default::default()
            }],
            ..Default::default()
        },
        statements: Statements::default(),
    };
    let mut drawing = place_through_draw_rows(&mut inputs, vec![lib1, lib2], "partial_two");
    let refusal = expect_refused(&mut drawing, &mut inputs, "partial_two");
    assert!(
        refusal.contains("instance X2 is not placed (in a row of cells, or Cell.place)"),
        "unexpected refusal:\n{refusal}"
    );
}

/// The inverter on `pdk_env` with two lines of m3's least width of its own
/// nets p and q to its right, each under its pin, q the cell's rightmost
/// shape, finished: the lines, and the cell.
fn inverter_with_lines(pdk_env: &str, tag: &str) -> ((Rect, Rect), Library, Vec<u8>) {
    let (mut drawing, mut inputs, _module) = draw_inverter_unfinalized(InverterConfig {
        pdk_env,
        module_name: "inverter_1um".into(),
        w_um: 1,
        pmos_name: "MP",
        nmos_name: "MN",
        nmos_dummies: None,
        spaced_vdd_pmos_nm: None,
        single_cuts_vdd: true,
        extra_ports: vec![no_connect_port("p"), no_connect_port("q")],
        abut: Vec::new(),
        graph: inverter_graph(),
        tag,
    });
    let width = inputs.tech.width("m3").expect("m3's width");
    let drawn = Rect::bounding(
        drawing
            .cell
            .shapes
            .iter()
            .map(|s| rect_of(s.rect.as_option())),
    )
    .expect("the inverter's shapes");
    let x = inputs
        .tech
        .snap_down(drawn.x1 + 3_000)
        .expect("on the grid");
    let p = Rect::new(x, drawn.y0, x + width, drawn.y1);
    let q = Rect::new(x + 3_000, drawn.y0, x + 3_000 + width, drawn.y1);
    for (net, line) in [("p", p), ("q", q)] {
        add_block(&mut drawing, "m3", line, net);
        add_pin(&mut drawing, net, "m3", line);
    }
    let (lib, bytes) = finish_cell(&mut drawing, &mut inputs, tag);
    ((p, q), lib, bytes)
}

/// The m3 of nets p and q in `geometry`, each with whether it is a
/// relaxed strip, sorted.
fn lines_metal(geometry: &Geometry) -> Vec<(String, Rect, bool)> {
    let mut metal: Vec<(String, Rect, bool)> = geometry
        .shapes
        .iter()
        .filter(|s| s.layer == "m3" && (s.net == "p" || s.net == "q"))
        .map(|s| (s.net.clone(), rect_of(s.rect.as_option()), s.relaxed_strip))
        .collect();
    metal.sort_by_key(|(net, r, strip)| (net.clone(), *strip, r.x0, r.y0, r.x1, r.y1));
    metal
}

#[test]
fn g13_adds_each_strip_once_and_marked_within_the_cells_box() {
    // The old relaxed_rules_test.py's WideningTest at the drawing program, which
    // adds the width pass's strips to the cell (draw/finishing_relaxed/passes.rs)
    // as the Python's `widen_lines` added them to its cell (commit 4d7a17b7b's
    // review): of `test_a_mirror_pair_and_a_matched_line_beside_it_add_
    // each_strip_once`, that each strip is in the cell once, a relaxed
    // strip; of `test_keeps_the_box_and_the_abutment_margin`, that the
    // cell's box stays. p, with room on both sides, splits m3's 30 nm; q,
    // at the cell's box, widens left alone.
    let ((p, q), lib, bytes) = inverter_with_lines("GF180MCUD", "g13_strips");
    let (y0, y1) = (p.y0, p.y1);
    assert_eq!(
        lines_metal(top_geometry(&lib)),
        [
            ("p".to_string(), p, false),
            ("p".to_string(), Rect::new(p.x0 - 15, y0, p.x0, y1), true),
            ("p".to_string(), Rect::new(p.x1, y0, p.x1 + 15, y1), true),
            ("q".to_string(), q, false),
            ("q".to_string(), Rect::new(q.x0 - 30, y0, q.x0, y1), true),
        ]
    );
    let geometry = top_geometry(&lib);
    let without_strips = Rect::bounding(
        geometry
            .shapes
            .iter()
            .filter(|s| !s.relaxed_strip)
            .map(|s| rect_of(s.rect.as_option()))
            .chain(geometry.pins.iter().map(|p| rect_of(p.rect.as_option()))),
    )
    .expect("the cell's shapes");
    assert_eq!(cell_bbox(&lib, &bytes), without_strips);
    assert_eq!(without_strips.x1, q.x1);
}

#[test]
fn g13_leaves_a_sky130a_cell_as_drawn() {
    // WideningTest.test_sky130a_has_no_width_figure at the drawing
    // program: sky130A's rules give no relaxed width, so its finishing
    // runs no width pass (draw/finishing_relaxed/passes.rs), and the cell's
    // lines of m3's least width, 300 nm, stay as drawn, with no strip beside
    // them, nor any relaxed strip in the cell.
    let ((p, q), lib, _bytes) = inverter_with_lines("SKY130A", "g13_sky130a");
    assert_eq!(p.width(), 300);
    assert_eq!(
        lines_metal(top_geometry(&lib)),
        [("p".to_string(), p, false), ("q".to_string(), q, false)]
    );
    assert!(top_geometry(&lib).shapes.iter().all(|s| !s.relaxed_strip));
}

/// A parent's m1 on `a` beside its child X1's pin of 0.3 by 0.3 um, X1
/// turned a quarter, the two one piece of 0.135 um^2 under gf180mcuD's
/// least area: the child's own geometry, or a cell drawn elsewhere
/// (`ExternalGds`) whose pin stands for its metal where `external`.
fn beside_a_childs_pin(external: bool) -> (Drawing, Inputs) {
    let tech = tech_of("GF180MCUD");
    let pin_rect = Rect::new(0, 0, 300, 300);
    let leaf = Module {
        name: "leaf".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_msg("p", port::Direction::INOUT, port::Role::SIGNAL)],
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let geometry = Geometry {
        shapes: vec![shape_msg("m1", pin_rect, "p", ShapeSource::BLOCK)],
        pins: vec![pin_msg("p", "m1", pin_rect)],
        ..Default::default()
    };
    let drawn = Library {
        top: "leaf".into(),
        pdk: "gf180mcuD".into(),
        cells: vec![Cell {
            name: "leaf".into(),
            body: Some(cell::Body::Geometry(Box::new(geometry.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child = if external {
        let gds = cell_gds::write(&drawn, &tech, cell_gds::FRACTURED).expect("the leaf's GDS");
        Library {
            top: "leaf".into(),
            pdk: "gf180mcuD".into(),
            cells: vec![Cell {
                name: "leaf".into(),
                body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                    gds,
                    cell: "leaf".into(),
                    pins: geometry.pins.clone(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
    } else {
        drawn
    };
    let bytes = child.encode_to_vec();
    let top = Module {
        name: "beside".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_msg("a", port::Direction::INOUT, port::Role::SIGNAL)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into()],
            instances: vec![Instance {
                name: "X1".into(),
                module: "leaf".into(),
                connections: vec![Connection {
                    port: "p".into(),
                    net: "a".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("beside.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: Package {
            top: "beside".into(),
            modules: vec![top, leaf],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([Child::new(child, bytes, "leaf".to_string())]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    let mut drawing = Drawing::default();
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: "leaf".into(),
        x: 300,
        y: 0,
        rotation: 90,
        ..Default::default()
    });
    let own = Rect::new(150, 0, 450, 300);
    add_block(&mut drawing, "m1", own, "a");
    add_pin(&mut drawing, "a", "m1", own);
    (drawing, inputs)
}

/// `finish`'s check of the area measures a child's metal that it can see,
/// and passes a piece that holds a pin of a cell drawn elsewhere, whose
/// metal it can't, which the decks judge (a GDS of the cell's own whose
/// metal there joins the parent's at 0.135 um^2 fails gf180mcuD's M1.3).
#[test]
fn a_piece_that_holds_a_pin_of_a_cell_drawn_elsewhere_is_left_to_the_decks() {
    let (mut drawing, mut inputs) = beside_a_childs_pin(false);
    let refused = expect_refused(&mut drawing, &mut inputs, "beside");
    assert!(
        refused.contains(
            "a piece of net a's m1 within (0, 0)-(0.45, 0.3) um, 2 shapes, covers 0.135 um^2"
        ),
        "{refused}"
    );
    let (mut drawing, mut inputs) = beside_a_childs_pin(true);
    finish_cell(&mut drawing, &mut inputs, "beside elsewhere");
}
