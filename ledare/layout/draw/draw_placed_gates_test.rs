// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests placed blocks' matched groups, `same_metal` coverage by member paths,
//! and G13 keep-off / `allow_unrelated_conductors` waivers through the Rust
//! drawing pipeline (`rows_placing::placement` on `Instances` rows,
//! `draw_rows::placed`, `draw_finishing::checked`,
//! `techniques::matched_gates::covered_gates`, and `statements::by_path`)
//! (moved from `ledare/layout/placed_gates_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

use std::collections::{BTreeMap, HashMap};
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
    AllowUnrelatedConductors, Library, OpenLayers, Shape, cell, shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package, Polarity,
    Port, device, intent, match_group, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{Expanded, PassedPin};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::{
    Graph, SameMetal as GraphSameMetal, same_metal as graph_same_metal,
};
use pdk_rust_proto::ledare::{Pdk, matched_cuts};
use placed_rust_proto::ledare::rows::{MatchedGroup, Rows};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, StatedGap, Taps, Transistors, Turn, Value,
    declared_row, stated_gap, value,
};
use statements_rust_proto::ledare::{SameMetal, Statement, Statements, same_metal, statement};
use tech::Tech;
use techniques::matched_gates::{Stated as GateStated, covered_gates};
use techniques::stated_metal::Metal;

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

/// `fixture_pdk` + `drawn_cuts_pdk` on sky130A (tap distance 15 um, matched cuts
/// unchecked so 1 um gates stay clear of li), matching `matched_pair_case.py`.
fn fixture_tech(env_var: &str) -> Tech {
    let mut pdk = Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK");
    if pdk.name == "sky130A"
        && let Some(signoff) = pdk.signoff.as_option_mut()
    {
        if let Some(tap_distance) = signoff.tap_distance.as_option_mut()
            && let Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(limits)) =
                &mut tap_distance.answer
        {
            for rule in &mut limits.rules {
                for step in &mut rule.steps {
                    step.distance_nm = 15_000;
                }
            }
        }
        if let Some(mc) = signoff.matched_cuts.as_option_mut() {
            mc.answer = Some(matched_cuts::Answer::Unchecked(Box::new(
                pdk_rust_proto::ledare::Unchecked {
                    reason: "drawn as any other's".into(),
                    ..Default::default()
                },
            )));
        }
    }
    Tech::new(pdk).expect("PDK tech")
}

fn matched_free_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("MATCHED_FREE")).expect("decode matched_free graph")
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

fn str_value(s: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(s.into())),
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

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn conn(port: &str, net: &str) -> Connection {
    Connection {
        port: port.into(),
        net: net.into(),
        ..Default::default()
    }
}

fn pair_module(tech: &Tech, name: &str, precise: bool) -> Module {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let make_nmos = |dev: &str, net: &str, fingers: i32| Device {
        name: dev.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: net.into(),
            g: net.into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 2_000 / i64::from(fingers),
            length_nm: 1_000,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let match_intent = if precise {
        MatchGroup {
            members: vec!["M1".into(), "M2".into()],
            geometry: vec![
                EnumValue::from(match_group::Geometry::COMMON_CENTROID),
                EnumValue::from(match_group::Geometry::END_DUMMIES),
                EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
                EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
                EnumValue::from(match_group::Geometry::NO_UNRELATED_CONDUCTORS),
            ],
            ..Default::default()
        }
    } else {
        MatchGroup {
            members: vec!["M1".into(), "M2".into()],
            geometry: vec![EnumValue::from(match_group::Geometry::CURRENT_DIRECTION)],
            ..Default::default()
        }
    };
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("b", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "vss".into(), "x".into()],
            devices: vec![
                make_nmos("M1", "a", 2),
                make_nmos("M2", "b", 2),
                make_nmos("M3", "x", 1),
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(match_intent))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Draws `pair` (M1, M2, M3) with `matched_free.txtpb`, leaving `m4` open so a
/// parent may route/widen over it on `m4`, and finishes it through
/// `draw_finishing::checked`.
fn draw_pair_cell(pdk_env: &str, name: &str, precise: bool) -> (Module, Library, Vec<u8>) {
    let tech = fixture_tech(pdk_env);
    let module = pair_module(&tech, name, precise);
    let package = Package {
        top: module.name.clone(),
        modules: vec![module.clone()],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into(), "M2".into()],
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
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "lower".into(),
                        left: vec!["M3".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(0)),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(1_000)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("matched_pair_case.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let tag = format!("pair_{pdk_env}_{name}_{precise}");
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: &tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried::default(),
    )
    .expect("place pair rows");
    let rows_msg = placed_rows.placed.rows.as_option().expect("rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_placed_gates_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let mut drawing =
        draw_rows::placed(&tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows pair");
    let _ = std::fs::remove_file(&rows_file);

    let mut graph = matched_free_graph();
    let mut statements = Vec::new();
    if precise {
        statements.push(same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE));
        graph.same_metals.push(GraphSameMetal {
            name: "same_metal(\"M1\", \"M2\", coverage=\"none\")".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: EnumValue::from(graph_same_metal::Coverage::NONE),
            ..Default::default()
        });
    }
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements,
        open_layers: vec![OpenLayers {
            layers: vec!["m1".into(), "m2".into(), "m3".into(), "m4".into()],
            why: "parent connects to the pair's pins and routes over it".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let src_file = std::env::temp_dir().join(format!(
        "draw_placed_gates_src_{}_{}.stk",
        std::process::id(),
        tag,
    ));
    std::fs::write(&src_file, "").expect("write dummy source");
    let said = Said {
        block: &tag,
        name: "matched_pair_case.stk",
        path: src_file.as_os_str(),
        script: false,
    };
    let lowered_res = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]);
    let _ = std::fs::remove_file(&src_file);
    let lowered = match lowered_res {
        Ok(l) => l,
        Err(refusal) => panic!("{tag}: lowering failed: {:?}", refusal.failure),
    };
    if let Err(refusal) = draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    ) {
        panic!("{tag}: apply failed: {:?}", refusal.failure);
    }
    if let Err(refusal) = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said) {
        panic!("{tag}: said failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refused: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("written");
    let cells_bytes = written
        .files
        .iter()
        .find(|(k, _)| *k == "--cells")
        .expect("--cells")
        .1
        .clone();
    let lib = Library::decode_from_slice(&cells_bytes).expect("decode pair library");
    (module, lib, cells_bytes)
}

fn instances_row(
    names: &[&str],
    row_name: &str,
    mirrored: &[&str],
    turned: &[(&str, i64)],
) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::new(Instances {
            left: names.iter().map(|s| (*s).into()).collect(),
            name: str_value(row_name),
            mirrored: mirrored.iter().map(|s| (*s).into()).collect(),
            turned: turned
                .iter()
                .map(|(inst, deg)| Turn {
                    instance: (*inst).into(),
                    degrees: *deg,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn place_parent(
    pdk_env: &str,
    package: Package,
    rows: Vec<DeclaredRow>,
    children_libs: Vec<(Library, Vec<u8>, String)>,
    tag: &str,
) -> (Drawing, Inputs, rows_placing::Placement) {
    let tech = fixture_tech(pdk_env);
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    let carried_cells: Vec<Library> = children_libs.iter().map(|(l, _, _)| l.clone()).collect();
    let child_items: Vec<Child> = children_libs
        .into_iter()
        .map(|(lib, bytes, label)| Child::new(lib, bytes, label))
        .collect();
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        children: Children::new(child_items),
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
    .expect("place parent rows");
    let rows_msg = placement.placed.rows.as_option().expect("rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_placed_gates_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows parent");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs, placement)
}

/// Copies `ports`' pins from `rows` and applies `open_layers` through
/// production `draw_lowering::applied::said` (`pass_through` and `leave_open`).
fn pass_pins_and_open_layers(
    drawing: &mut Drawing,
    inputs: &Inputs,
    rows: &Rows,
    ports: &[&str],
    open_layers: Vec<OpenLayers>,
    tag: &str,
) {
    let mut passed = Vec::new();
    for &port in ports {
        let contacts: Vec<String> = rows
            .pins
            .iter()
            .filter_map(|p| {
                let s = p.shape.as_option()?;
                (s.net == port).then(|| p.name.clone())
            })
            .collect();
        assert!(
            !contacts.is_empty(),
            "{tag}: missing row contacts for port {port}"
        );
        passed.push(PassedPin {
            port: port.into(),
            contacts,
            ..Default::default()
        });
    }
    let expanded = Expanded {
        passed,
        open_layers,
        ..Default::default()
    };
    let said = Said {
        block: tag,
        name: "placed_gates.stk",
        path: OsStr::new("placed_gates.stk"),
        script: false,
    };
    if let Err(refusal) = draw_lowering::applied::said(drawing, inputs, &expanded, &said) {
        panic!("{tag}: applied::said failed: {:?}", refusal.failure);
    }
}

/// Builds `outer` placing `X3` (`pair`) turned 180° in a row of cells, passing
/// `n` and `vss` pins and leaving `m4` open through production
/// `draw_lowering::applied::said`, connecting internal net `own` (`b` to `x`)
/// cleanly below `X3` on `m4`, and finishing through production
/// `draw_finishing::checked`.
fn draw_outer_cell(
    pdk_env: &str,
    pair_mod: &Module,
    pair_lib: &Library,
    pair_bytes: &[u8],
) -> (Module, Library, Vec<u8>) {
    let outer_mod = Module {
        name: "outer".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("n", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["n".into(), "own".into(), "vss".into()],
            instances: vec![Instance {
                name: "X3".into(),
                module: pair_mod.name.clone(),
                connections: vec![
                    conn("a", "n"),
                    conn("b", "own"),
                    conn("x", "own"),
                    conn("vss", "vss"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "outer".into(),
        modules: vec![outer_mod.clone(), pair_mod.clone()],
        ..Default::default()
    };
    let tag = format!("outer_{pdk_env}");
    let (mut drawing, mut inputs, placement) = place_parent(
        pdk_env,
        package,
        vec![instances_row(&["X3"], "inner", &[], &[("X3", 180)])],
        vec![(pair_lib.clone(), pair_bytes.to_vec(), "//test:pair".into())],
        &tag,
    );
    let rows = placement.placed.rows.as_option().expect("outer rows");
    pass_pins_and_open_layers(
        &mut drawing,
        &inputs,
        rows,
        &["n", "vss"],
        vec![OpenLayers {
            layers: vec!["m1".into(), "m2".into(), "m3".into(), "m4".into()],
            why: "parent connects outer's pins and routes over outer on m4".into(),
            ..Default::default()
        }],
        &tag,
    );
    // Connect X3's `b` (m1) and `x` (m3) pins on net `own` below X3's bounding
    // box (after the 180° turn, both sit at the bottom edge of X3) so `outer`
    // finishes cleanly through production `draw_finishing::checked`.
    let pair_top = pair_lib
        .cells
        .iter()
        .find(|c| c.name == pair_lib.top)
        .expect("pair top");
    let Some(cell::Body::Geometry(pair_geom)) = &pair_top.body else {
        panic!("pair top geometry");
    };
    let x3_p = &drawing.cell.placements[0];
    let x3_t = Transform {
        x: x3_p.x,
        y: x3_p.y,
        rotation: x3_p.rotation,
        mirror: x3_p.mirror,
    };
    let placed_box = Rect::bounding(
        pair_geom
            .shapes
            .iter()
            .map(|s| x3_t.checked_rect(&rect_of(s.rect.as_option())).expect("t")),
    )
    .expect("placed X3 bbox");
    let m4_w = inputs.tech.width("m4").expect("m4 width");
    let half = inputs.tech.snap_up(m4_w / 2 + 200).expect("snap half");
    let below_y = inputs
        .tech
        .snap_down(placed_box.y0 - 2_000)
        .expect("snap below_y");
    let stack = devices::primitives::Stack::default();
    let mut vx_list: Vec<i64> = Vec::new();
    for pin in &rows.pins {
        let shape = pin.shape.as_option().expect("pin shape");
        if shape.net != "own" {
            continue;
        }
        let r = rect_of(shape.rect.as_option());
        let vx = inputs
            .tech
            .snap_down((r.x0 + r.x1) / 2)
            .expect("snap own vx");
        vx_list.push(vx);
        drawing.cell.shapes.push(Shape {
            layer: shape.layer.clone(),
            net: "own".into(),
            rect: rect_msg(Rect::new(r.x0, below_y - half, r.x1, r.y0)),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });
        if shape.layer != "m4" {
            for vs in devices::primitives::via(
                &inputs.tech,
                &shape.layer,
                "m4",
                vx,
                below_y,
                "own",
                &stack,
            )
            .expect("via own to m4")
            {
                drawing.cell.shapes.push(Shape {
                    layer: vs.layer,
                    net: vs.net,
                    rect: rect_msg(vs.rect),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
            }
        }
    }
    assert!(vx_list.len() >= 2, "{tag}: expected b and x pins on own");
    let min_vx = *vx_list.iter().min().expect("min vx");
    let max_vx = *vx_list.iter().max().expect("max vx");
    drawing.cell.shapes.push(Shape {
        layer: "m4".into(),
        net: "own".into(),
        rect: rect_msg(Rect::new(
            min_vx - half,
            below_y - half,
            max_vx + half,
            below_y + half,
        )),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refused: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("outer written");
    let bytes = written
        .files
        .iter()
        .find(|(k, _)| *k == "--cells")
        .expect("--cells")
        .1
        .clone();
    let lib = Library::decode_from_slice(&bytes).expect("decode outer library");
    (outer_mod, lib, bytes)
}

/// Finishes `drawing` through production `draw_finishing::checked` and returns
/// the writer's `--cells` `Library` bytes.
fn finish_cells_bytes(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> Vec<u8> {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refused: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("parent written");
    written
        .files
        .iter()
        .find(|(k, _)| *k == "--cells")
        .expect("--cells")
        .1
        .clone()
}

/// Walks the finished parent's `--cells` `Library` (`checked.written`) and runs
/// `fingers::channels` over every placed module instance, returning channels by
/// full member path (matching `fingers_lib.fingers` in Python).
fn flat_channels_by_path(cells_bytes: &[u8], package: &Package) -> BTreeMap<String, Vec<Rect>> {
    let tree = Tree::read(cells_bytes.to_vec()).expect("tree");
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut found: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for walked in tree.placed(0, "") {
        let (path, cell_at, transform) = walked.expect("walk placed");
        let cell_name = tree.name(cell_at);
        let Some(module) = modules.get(cell_name) else {
            continue;
        };
        let mosfets: Vec<(String, Mosfet)> = draw_finishing::devices(module)
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
                _ => None,
            })
            .collect();
        if mosfets.is_empty() {
            continue;
        }
        let geom = tree.geometry(cell_at);
        let shapes_owned: Vec<(String, Rect, String)> = geom
            .shapes
            .iter()
            .map(|s| {
                (
                    s.layer.clone(),
                    cell_tree::rect(s.rect.as_option()),
                    s.net.clone(),
                )
            })
            .collect();
        let viewed: Vec<spacing::Shape<'_>> = shapes_owned
            .iter()
            .map(|(layer, rect, net)| spacing::Shape {
                layer,
                rect: *rect,
                net,
            })
            .collect();
        for (dev, rect) in fingers::channels(&viewed, &mosfets) {
            let member = if path.is_empty() {
                dev
            } else {
                format!("{path}/{dev}")
            };
            let moved = transform.checked_rect(&rect).expect("transform rect");
            found.entry(member).or_default().push(moved);
        }
    }
    for rects in found.values_mut() {
        rects.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    }
    found
}

/// Unrotated channels of `pair_lib`'s top cell directly from `fingers::channels`,
/// independent of any parent placement transform.
fn unrotated_pair_channels(pair_lib: &Library, pair_mod: &Module) -> BTreeMap<String, Vec<Rect>> {
    let top = pair_lib
        .cells
        .iter()
        .find(|c| c.name == pair_lib.top)
        .expect("pair top");
    let Some(cell::Body::Geometry(geom)) = &top.body else {
        panic!("pair top geometry");
    };
    let mosfets: Vec<(String, Mosfet)> = draw_finishing::devices(pair_mod)
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect();
    let owned: Vec<(String, Rect, String)> = geom
        .shapes
        .iter()
        .map(|s| (s.layer.clone(), rect_of(s.rect.as_option()), s.net.clone()))
        .collect();
    let viewed: Vec<spacing::Shape<'_>> = owned
        .iter()
        .map(|(l, r, n)| spacing::Shape {
            layer: l,
            rect: *r,
            net: n,
        })
        .collect();
    let mut found: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for (dev, rect) in fingers::channels(&viewed, &mosfets) {
        if dev == "M1" || dev == "M2" {
            found.entry(dev).or_default().push(rect);
        }
    }
    found
}

/// Shifts every channel rectangle by `(-bbox.x0, -bbox.y0)` so channel
/// orientation and relative finger positions can be compared independently of
/// translation.
fn relative_channels(channels: &BTreeMap<String, Vec<Rect>>) -> BTreeMap<String, Vec<Rect>> {
    let bbox = Rect::bounding(channels.values().flatten().copied()).expect("channels bbox");
    let mut out = BTreeMap::new();
    for (member, rects) in channels {
        let mut shifted: Vec<Rect> = rects
            .iter()
            .map(|r| {
                Rect::new(
                    r.x0 - bbox.x0,
                    r.y0 - bbox.y0,
                    r.x1 - bbox.x0,
                    r.y1 - bbox.y0,
                )
            })
            .collect();
        shifted.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
        out.insert(member.clone(), shifted);
    }
    out
}

fn same_metal_stmt(members: &[&str], coverage: same_metal::Coverage) -> Statement {
    Statement {
        kind: Some(statement::Kind::SameMetal(Box::new(SameMetal {
            members: members.iter().map(|s| (*s).into()).collect(),
            coverage: EnumValue::from(coverage),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn allow_unrelated_stmt(members: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: members.iter().map(|s| (*s).into()).collect(),
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

#[test]
fn the_gates_and_nets_match_fingers_across_depths_and_minimal_match_is_none() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (pair_mod, pair_lib, pair_bytes) = draw_pair_cell(pdk_env, "pair", true);
        let (outer_mod, outer_lib, outer_bytes) =
            draw_outer_cell(pdk_env, &pair_mod, &pair_lib, &pair_bytes);
        let top_mod = Module {
            name: "top".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["p".into(), "q".into(), "vss".into(), "x".into()],
                instances: vec![
                    Instance {
                        name: "XC".into(),
                        module: pair_mod.name.clone(),
                        connections: vec![
                            conn("a", "p"),
                            conn("b", "q"),
                            conn("x", "x"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X1".into(),
                        module: outer_mod.name.clone(),
                        connections: vec![conn("n", "p"), conn("vss", "vss")],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let package = Package {
            top: "top".into(),
            modules: vec![top_mod, outer_mod.clone(), pair_mod.clone()],
            ..Default::default()
        };
        let tag = format!("parent_{pdk_env}");
        let (mut drawing, mut inputs, placement) = place_parent(
            pdk_env,
            package.clone(),
            vec![instances_row(&["XC", "X1"], "cells", &["XC"], &[])],
            vec![
                (pair_lib.clone(), pair_bytes.clone(), "//test:pair".into()),
                (
                    outer_lib.clone(),
                    outer_bytes.clone(),
                    "//test:outer".into(),
                ),
            ],
            &tag,
        );
        let rows = placement.placed.rows.as_option().expect("rows");
        let group_names: Vec<&str> = rows
            .matched_groups
            .iter()
            .map(|g| g.group.as_str())
            .collect();
        assert_eq!(group_names, vec!["X1/X3:M1/M2", "XC:M1/M2"]);

        // Pass `XC` and `X1`'s pins through production `applied::said` and join
        // shared nets `p` (above the row) and `vss` (below the row) on `m4` so
        // `top` finishes through production `draw_finishing::checked` and its
        // `--cells` library feeds `flat_channels_by_path`.
        pass_pins_and_open_layers(
            &mut drawing,
            &inputs,
            rows,
            &["p", "q", "x", "vss"],
            Vec::new(),
            &tag,
        );
        let row_box = rect_of(placement.placed.placed_rows[0].active.as_option());
        let m4_w = inputs.tech.width("m4").expect("m4 width");
        let half = inputs.tech.snap_up(m4_w / 2 + 200).expect("snap half");
        let top_y = inputs.tech.snap_up(row_box.y1 + 2_000).expect("top_y");
        let bot_y = inputs.tech.snap_down(row_box.y0 - 2_000).expect("bot_y");
        let left_x = inputs.tech.snap_down(row_box.x0 - 2_000).expect("left_x");
        let right_x = inputs.tech.snap_up(row_box.x1 + 2_000).expect("right_x");
        let stack = devices::primitives::Stack::default();

        // Join `p` pins of XC and X1 on m4 at `top_y`.
        let mut p_vxs = Vec::new();
        for inst in ["cells.XC.", "cells.X1."] {
            let p_shape = rows
                .pins
                .iter()
                .find(|p| {
                    p.name.starts_with(inst) && p.shape.as_option().is_some_and(|s| s.net == "p")
                })
                .expect("p pin")
                .shape
                .as_option()
                .expect("p shape");
            let r = rect_of(p_shape.rect.as_option());
            let vx = inputs.tech.snap_down((r.x0 + r.x1) / 2).expect("p vx");
            let vy = inputs.tech.snap_down((r.y0 + r.y1) / 2).expect("p vy");
            p_vxs.push(vx);
            for vs in
                devices::primitives::via(&inputs.tech, &p_shape.layer, "m4", vx, vy, "p", &stack)
                    .expect("via p to m4")
            {
                drawing.cell.shapes.push(Shape {
                    layer: vs.layer,
                    net: vs.net,
                    rect: rect_msg(vs.rect),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
            }
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: "p".into(),
                rect: rect_msg(Rect::new(vx - half, vy - half, vx + half, top_y + half)),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }
        drawing.cell.shapes.push(Shape {
            layer: "m4".into(),
            net: "p".into(),
            rect: rect_msg(Rect::new(
                p_vxs[0].min(p_vxs[1]) - half,
                top_y - half,
                p_vxs[0].max(p_vxs[1]) + half,
                top_y + half,
            )),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });

        // Join `vss` rails of XC (extended left) and X1 (extended right) on m4 at `bot_y`.
        let mut vss_vxs = Vec::new();
        for (inst, to_left) in [("cells.XC.", true), ("cells.X1.", false)] {
            let v_shape = rows
                .pins
                .iter()
                .find(|p| {
                    p.name.starts_with(inst) && p.shape.as_option().is_some_and(|s| s.net == "vss")
                })
                .expect("vss pin")
                .shape
                .as_option()
                .expect("vss shape");
            let r = rect_of(v_shape.rect.as_option());
            let vx = if to_left { left_x } else { right_x };
            let vy = inputs.tech.snap_down((r.y0 + r.y1) / 2).expect("vss vy");
            vss_vxs.push(vx);
            let ext = if to_left {
                Rect::new(vx - half, r.y0, r.x0, r.y1)
            } else {
                Rect::new(r.x1, r.y0, vx + half, r.y1)
            };
            drawing.cell.shapes.push(Shape {
                layer: v_shape.layer.clone(),
                net: "vss".into(),
                rect: rect_msg(ext),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
            for vs in
                devices::primitives::via(&inputs.tech, &v_shape.layer, "m4", vx, vy, "vss", &stack)
                    .expect("via vss to m4")
            {
                drawing.cell.shapes.push(Shape {
                    layer: vs.layer,
                    net: vs.net,
                    rect: rect_msg(vs.rect),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
            }
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: "vss".into(),
                rect: rect_msg(Rect::new(vx - half, bot_y - half, vx + half, vy + half)),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }
        drawing.cell.shapes.push(Shape {
            layer: "m4".into(),
            net: "vss".into(),
            rect: rect_msg(Rect::new(
                vss_vxs[0].min(vss_vxs[1]) - half,
                bot_y - half,
                vss_vxs[0].max(vss_vxs[1]) + half,
                bot_y + half,
            )),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });

        let parent_bytes = finish_cells_bytes(&mut drawing, &mut inputs, &tag);
        let flat = flat_channels_by_path(&parent_bytes, &package);
        let mut nets: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut insts: HashMap<&str, &str> = HashMap::new();
        for g in &rows.matched_groups {
            assert!(g.no_unrelated_conductors);
            assert!(g.equal_metal_coverage);
            for m in &g.held {
                let mut recorded: Vec<Rect> = m.channels.iter().map(|c| rect_of(Some(c))).collect();
                recorded.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
                assert_eq!(recorded, flat[&m.member], "{pdk_env}: {}", m.member);
                assert_eq!(recorded.len(), 2);
                nets.insert(
                    m.member.as_str(),
                    m.nets.iter().map(String::as_str).collect(),
                );
                insts.insert(m.member.as_str(), m.instance.as_str());
            }
        }
        assert_eq!(nets["XC/M1"], vec!["p", "vss"]);
        assert_eq!(nets["XC/M2"], vec!["q", "vss"]);
        assert_eq!(nets["X1/X3/M1"], vec!["p", "vss"]);
        assert_eq!(nets["X1/X3/M2"], vec!["X1/own", "vss"]);
        assert_eq!(
            insts,
            HashMap::from([
                ("XC/M1", "XC"),
                ("XC/M2", "XC"),
                ("X1/X3/M1", "X1"),
                ("X1/X3/M2", "X1"),
            ])
        );
    }

    // Minimal match (asks for neither no_unrelated_conductors nor equal_metal_coverage)
    // records no group.
    let (loose_mod, loose_lib, loose_bytes) = draw_pair_cell("SKY130A", "loose", false);
    let top_loose = Module {
        name: "top_loose".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p".into(), "q".into(), "vss".into(), "x".into()],
            instances: vec![Instance {
                name: "XC".into(),
                module: loose_mod.name.clone(),
                connections: vec![
                    conn("a", "p"),
                    conn("b", "q"),
                    conn("x", "x"),
                    conn("vss", "vss"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let (_, _, placement) = place_parent(
        "SKY130A",
        Package {
            top: "top_loose".into(),
            modules: vec![top_loose, loose_mod],
            ..Default::default()
        },
        vec![instances_row(&["XC"], "cells", &[], &[])],
        vec![(loose_lib, loose_bytes, "//test:loose".into())],
        "parent_minimal",
    );
    assert!(
        placement
            .placed
            .rows
            .as_option()
            .expect("rows")
            .matched_groups
            .is_empty()
    );
}

#[test]
fn a_block_turned_a_quarter_has_its_gates_where_fingers_finds_them() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (pair_mod, pair_lib, pair_bytes) = draw_pair_cell(pdk_env, "pair", true);
        let unrotated = unrotated_pair_channels(&pair_lib, &pair_mod);
        let unrot_all: Vec<Rect> = unrotated.values().flatten().copied().collect();
        let unrot_box = Rect::bounding(unrot_all.iter().copied()).expect("unrotated bbox");
        assert!(
            unrot_box.width() > unrot_box.height(),
            "{pdk_env}: unrotated pair row must be horizontal"
        );
        for degrees in [90_i64, 270_i64] {
            let top_mod = Module {
                name: "top".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![
                    port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
                    port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
                    port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
                    port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["p".into(), "q".into(), "vss".into(), "x".into()],
                    instances: vec![Instance {
                        name: "XC".into(),
                        module: pair_mod.name.clone(),
                        connections: vec![
                            conn("a", "p"),
                            conn("b", "q"),
                            conn("x", "x"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let package = Package {
                top: "top".into(),
                modules: vec![top_mod, pair_mod.clone()],
                ..Default::default()
            };
            let tag = format!("turn_{pdk_env}_{degrees}");
            let (mut drawing, mut inputs, placement) = place_parent(
                pdk_env,
                package.clone(),
                vec![instances_row(&["XC"], "cells", &[], &[("XC", degrees)])],
                vec![(pair_lib.clone(), pair_bytes.clone(), "//test:pair".into())],
                &tag,
            );
            // Assert XC's placed rotation and orientation independently of
            // `drawing`'s transform before comparing against flattened fingers.
            assert_eq!(drawing.cell.placements.len(), 1);
            let placed_xc = &drawing.cell.placements[0];
            assert_eq!(placed_xc.name, "XC");
            assert_eq!(
                placed_xc.rotation, degrees as i32,
                "{pdk_env}: XC must be placed at {degrees}°"
            );
            assert!(!placed_xc.mirror, "{pdk_env}: XC must not be mirrored");

            let rows = placement.placed.rows.as_option().expect("rows");
            assert_eq!(rows.matched_groups.len(), 1);
            pass_pins_and_open_layers(
                &mut drawing,
                &inputs,
                rows,
                &["p", "q", "x", "vss"],
                Vec::new(),
                &tag,
            );
            let parent_bytes = finish_cells_bytes(&mut drawing, &mut inputs, &tag);
            let expected_turn = Transform {
                x: 0,
                y: 0,
                rotation: degrees as i32,
                mirror: false,
            };
            let mut expected_turned: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
            for (dev, rects) in &unrotated {
                expected_turned.insert(
                    format!("XC/{dev}"),
                    rects
                        .iter()
                        .map(|r| expected_turn.checked_rect(r).expect("rotate"))
                        .collect(),
                );
            }
            let mut recorded_by_member: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
            let flat = flat_channels_by_path(&parent_bytes, &package);
            for m in &rows.matched_groups[0].held {
                let mut recorded: Vec<Rect> = m.channels.iter().map(|c| rect_of(Some(c))).collect();
                recorded.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
                assert_eq!(recorded, flat[&m.member], "{pdk_env} rot={degrees}");
                assert_eq!(recorded.len(), 2);
                recorded_by_member.insert(m.member.clone(), recorded);
            }
            let rec_all: Vec<Rect> = recorded_by_member.values().flatten().copied().collect();
            let rec_box = Rect::bounding(rec_all.iter().copied()).expect("recorded bbox");
            assert!(
                rec_box.height() > rec_box.width(),
                "{pdk_env} rot={degrees}: quarter-turned pair fingers must form a vertical column"
            );
            assert!(
                rec_all
                    .iter()
                    .all(|r| r.x0 == rec_box.x0 && r.x1 == rec_box.x1),
                "{pdk_env} rot={degrees}: quarter-turned fingers must share one x column"
            );
            assert_eq!(
                relative_channels(&recorded_by_member),
                relative_channels(&expected_turned),
                "{pdk_env} rot={degrees}: recorded gate geometry must match independent {degrees}° turn"
            );
        }
    }
}

#[test]
fn covered_gates_by_member_paths_and_missing_or_incomplete_gates() {
    let (pair_mod, pair_lib, pair_bytes) = draw_pair_cell("SKY130A", "pair", true);
    let make_top = |tag: &str| {
        let top_mod = Module {
            name: "top".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["p".into(), "q".into(), "vss".into(), "x".into()],
                instances: vec![Instance {
                    name: "XC".into(),
                    module: pair_mod.name.clone(),
                    connections: vec![
                        conn("a", "p"),
                        conn("b", "q"),
                        conn("x", "x"),
                        conn("vss", "vss"),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let package = Package {
            top: "top".into(),
            modules: vec![top_mod, pair_mod.clone()],
            ..Default::default()
        };
        let (mut drawing, inputs, placement) = place_parent(
            "SKY130A",
            package,
            vec![instances_row(&["XC"], "cells", &[], &[])],
            vec![(pair_lib.clone(), pair_bytes.clone(), "//test:pair".into())],
            tag,
        );
        let rows = placement.placed.rows.as_option().expect("rows").clone();
        pass_pins_and_open_layers(
            &mut drawing,
            &inputs,
            &rows,
            &["p", "q", "x", "vss"],
            Vec::new(),
            tag,
        );
        (drawing, inputs, rows)
    };

    // 1. Clean coverage="none" control finishes with zero covered problems,
    //    and coverage="none" refuses parent m4 over XC/M1's first gate.
    let (mut none_ok, mut none_ok_inputs, _) = make_top("covered_none_ok");
    let none_stmt = Expanded {
        statements: vec![same_metal_stmt(
            &["XC/M1", "XC/M2"],
            same_metal::Coverage::NONE,
        )],
        ..Default::default()
    };
    if let Err(refusal) = draw_lowering::state_of(&mut none_ok, &none_ok_inputs, &none_stmt) {
        panic!("covered_none_ok: state_of failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut none_ok, &mut none_ok_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "clean coverage=\"none\" must freeze: {:?}",
        checked.refusal
    );
    let covered_problems: Vec<String> = checked
        .steps
        .iter()
        .find(|(s, _)| *s == "covered")
        .expect("covered step")
        .1
        .clone();
    assert!(
        covered_problems.is_empty(),
        "clean coverage=\"none\" must have no covered problems, got {covered_problems:?}"
    );

    let (mut drawing, mut inputs, rows) = make_top("covered_none");
    let group: &MatchedGroup = &rows.matched_groups[0];
    let xc_m1: Vec<Rect> = group.held[0]
        .channels
        .iter()
        .map(|c| rect_of(Some(c)))
        .collect();
    let xc_m2: Vec<Rect> = group.held[1]
        .channels
        .iter()
        .map(|c| rect_of(Some(c)))
        .collect();
    if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &none_stmt) {
        panic!("covered_none: state_of failed: {:?}", refusal.failure);
    }
    drawing.cell.shapes.push(Shape {
        layer: "m4".into(),
        net: "x".into(),
        rect: rect_msg(xc_m1[0].grown(10, 10).expect("grown")),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let covered_problems: Vec<String> = checked
        .steps
        .iter()
        .find(|(s, _)| *s == "covered")
        .expect("covered step")
        .1
        .clone();
    assert_eq!(
        covered_problems,
        vec![
            "same_metal(\"XC/M1\", \"XC/M2\", coverage=\"none\"): m4 of x over 50 % of XC/M1's gate area"
        ]
    );

    // 2. coverage="equal" refuses unequal m4 over XC/M1 alone, and passes equal m4 over both.
    let equal_stmt = Expanded {
        statements: vec![same_metal_stmt(
            &["XC/M1", "XC/M2"],
            same_metal::Coverage::EQUAL,
        )],
        ..Default::default()
    };
    let (mut eq_bad, mut eq_bad_inputs, _) = make_top("covered_equal_bad");
    if let Err(refusal) = draw_lowering::state_of(&mut eq_bad, &eq_bad_inputs, &equal_stmt) {
        panic!("covered_equal_bad: state_of failed: {:?}", refusal.failure);
    }
    eq_bad.cell.shapes.push(Shape {
        layer: "m4".into(),
        net: "x".into(),
        rect: rect_msg(xc_m1[0].grown(10, 10).expect("grown")),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut eq_bad, &mut eq_bad_inputs);
    assert!(failure.is_none());
    let covered_problems: Vec<String> = checked
        .steps
        .iter()
        .find(|(s, _)| *s == "covered")
        .expect("covered step")
        .1
        .clone();
    assert_eq!(
        covered_problems,
        vec![
            "same_metal(\"XC/M1\", \"XC/M2\", coverage=\"equal\"): m4 over 50 % of XC/M1's, 0 % of XC/M2's gate area, 50 % apart, past 1 %"
        ]
    );

    let (mut eq_ok, mut eq_ok_inputs, _) = make_top("covered_equal_ok");
    if let Err(refusal) = draw_lowering::state_of(&mut eq_ok, &eq_ok_inputs, &equal_stmt) {
        panic!("covered_equal_ok: state_of failed: {:?}", refusal.failure);
    }
    for r in xc_m1.iter().chain(xc_m2.iter()) {
        eq_ok.cell.shapes.push(Shape {
            layer: "m4".into(),
            net: "x".into(),
            rect: rect_msg(*r),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });
    }
    let (checked, failure) = draw_finishing::checked(&mut eq_ok, &mut eq_ok_inputs);
    assert!(failure.is_none());
    let covered_problems: Vec<String> = checked
        .steps
        .iter()
        .find(|(s, _)| *s == "covered")
        .expect("covered step")
        .1
        .clone();
    assert!(
        covered_problems.is_empty(),
        "equal m4 must have no covered problems, got {covered_problems:?}"
    );

    // 3. Direct `techniques::matched_gates::covered_gates` checks:
    // own net m1 counts under coverage="none"; missing/external gates refused at both
    // coverages; incomplete fingers named.
    let placed_map = vec![
        ("XC/M1".to_string(), (xc_m1.clone(), 2_i64)),
        ("XC/M2".to_string(), (xc_m2.clone(), 2_i64)),
    ];
    let own = [Metal {
        layer: "m1",
        rect: xc_m1[0],
        net: "p",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    }];
    let stmt_none = [GateStated {
        members: vec!["XC/M1".into(), "XC/M2".into()],
        coverage: "none".into(),
    }];
    let mut noop = |_: usize| -> Result<(), ()> { Ok(()) };
    let mut words_none = |_: usize| -> Result<String, ()> {
        Ok("same_metal(\"XC/M1\", \"XC/M2\", coverage=\"none\")".into())
    };
    assert_eq!(
        covered_gates(
            &[],
            &own,
            &stmt_none,
            &[],
            &placed_map,
            &mut noop,
            &mut words_none
        )
        .expect("covered_gates"),
        vec![
            "same_metal(\"XC/M1\", \"XC/M2\", coverage=\"none\"): m1 of p over 50 % of XC/M1's gate area"
        ]
    );

    for cov in ["none", "equal"] {
        let stmts = [GateStated {
            members: vec!["XC/M1".into(), "XC/M2".into()],
            coverage: cov.into(),
        }];
        let over = [Metal {
            layer: "m4",
            rect: Rect::new(0, 0, 10, 10),
            net: "x",
            relaxed_strip: false,
            layer_read: true,
            net_read: true,
        }];
        let label = format!("same_metal(\"XC/M1\", \"XC/M2\", coverage=\"{cov}\")");
        let mut words = |_: usize| -> Result<String, ()> { Ok(label.clone()) };
        assert_eq!(
            covered_gates(&[], &over, &stmts, &[], &[], &mut noop, &mut words)
                .expect("covered_gates missing"),
            vec![format!(
                "{label}: XC/M1 and XC/M2 have no gates that the layout reads: no row of cells \
                 records them, and the block's cell gives none, as a cell drawn elsewhere, so \
                 nothing measures the metal over them"
            )]
        );
    }

    let partial = vec![
        ("XC/M1".to_string(), (vec![Rect::new(0, 0, 10, 10)], 2_i64)),
        ("XC/M2".to_string(), (Vec::new(), 2_i64)),
    ];
    assert_eq!(
        covered_gates(
            &[],
            &[],
            &stmt_none,
            &[],
            &partial,
            &mut noop,
            &mut words_none
        )
        .expect("covered_gates incomplete"),
        vec![
            "same_metal(\"XC/M1\", \"XC/M2\", coverage=\"none\"): XC/M1 has 1 of its 2 fingers; \
             XC/M2 has 0 of its 2 fingers in the cell"
        ]
    );
}

#[test]
fn g13_keeps_off_and_waives_placed_groups_gates() {
    // On gf180mcuD (which widens least-width m4 lines in G13), place two precise
    // pairs XC and XD in an Instances row with disjoint port nets, and place a
    // least-width horizontal m4 probe abutting the top edge of XC/M1[0] and
    // XD/M1[0] (symmetric G13 widening grows downward over the gate unless the
    // gate is kept off for that net):
    // - unwaived: unrelated nets `x` / `x2` add no G13 strip over XC or XD,
    //   while XC/M1's own net `p` IS allowed to widen over XC/M1's gate;
    // - waiving XC (`allow_unrelated_conductors("XC/M2", "XC/M1", ...)`):
    //   records the proto statement's member order verbatim (`["XC/M2", "XC/M1"]`)
    //   while matching waived groups as a set regardless of order, so G13
    //   widens `x` over XC's gate while still keeping `x2` off XD's gates;
    // - waiving XC AND stating `same_metal("XC/M1", "XC/M2", coverage="none")`:
    //   keeps EVERY net (`x` and `p`) off XC's gates.
    let tech = fixture_tech("GF180MCUD");
    let (pair_mod, pair_lib, pair_bytes) = draw_pair_cell("GF180MCUD", "pair", true);
    let m4_w = tech.width("m4").expect("m4 width");
    let m5_w = tech.width("m5").expect("m5 width");
    let m5_s = tech.space("m5", None).expect("m5 space");

    let run_case = |waive_xc: bool, same_metal_xc: bool, own_net_on_xc: bool, tag: &str| {
        let parent_mod = Module {
            name: "waiving".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("p", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("q", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("r", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("t", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("x2", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "p".into(),
                    "q".into(),
                    "r".into(),
                    "t".into(),
                    "vss".into(),
                    "x".into(),
                    "x2".into(),
                ],
                instances: vec![
                    Instance {
                        name: "XC".into(),
                        module: pair_mod.name.clone(),
                        connections: vec![
                            conn("a", "p"),
                            conn("b", "q"),
                            conn("x", "x"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "XD".into(),
                        module: pair_mod.name.clone(),
                        connections: vec![
                            conn("a", "r"),
                            conn("b", "t"),
                            conn("x", "x2"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let package = Package {
            top: "waiving".into(),
            modules: vec![parent_mod, pair_mod.clone()],
            ..Default::default()
        };
        let (mut drawing, mut inputs, placement) = place_parent(
            "GF180MCUD",
            package,
            vec![instances_row(&["XC", "XD"], "cells", &[], &[])],
            vec![(pair_lib.clone(), pair_bytes.clone(), "//test:pair".into())],
            tag,
        );
        let rows = placement.placed.rows.as_option().expect("rows").clone();
        let gate_of = |member: &str| -> Vec<Rect> {
            rows.matched_groups
                .iter()
                .flat_map(|g| g.held.iter())
                .find(|m| m.member == member)
                .unwrap_or_else(|| panic!("missing {member}"))
                .channels
                .iter()
                .map(|c| rect_of(Some(c)))
                .collect()
        };
        let xc_gates: Vec<Rect> = [gate_of("XC/M1"), gate_of("XC/M2")].concat();
        let xd_gates: Vec<Rect> = [gate_of("XD/M1"), gate_of("XD/M2")].concat();
        let xc_m1_0 = gate_of("XC/M1")[0];
        let xd_m1_0 = gate_of("XD/M1")[0];

        pass_pins_and_open_layers(
            &mut drawing,
            &inputs,
            &rows,
            &["p", "q", "r", "t", "x", "x2", "vss"],
            Vec::new(),
            tag,
        );
        // Bridge XC's and XD's shared `vss` tap rails on m1.
        let vss_rects: Vec<Rect> = rows
            .pins
            .iter()
            .filter_map(|p| {
                let s = p.shape.as_option()?;
                (s.net == "vss" && s.layer == "m1").then(|| rect_of(s.rect.as_option()))
            })
            .collect();
        let vss_bridge = Rect::bounding(vss_rects).expect("vss bridge");
        drawing.cell.shapes.push(Shape {
            layer: "m1".into(),
            net: "vss".into(),
            rect: rect_msg(vss_bridge),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });
        let mut stmts = Vec::new();
        if waive_xc {
            stmts.push(allow_unrelated_stmt(
                &["XC/M2", "XC/M1"],
                "the parent's track crosses",
            ));
        }
        if same_metal_xc {
            stmts.push(same_metal_stmt(
                &["XC/M1", "XC/M2"],
                same_metal::Coverage::NONE,
            ));
        }
        if !stmts.is_empty() {
            let expanded = Expanded {
                statements: stmts,
                ..Default::default()
            };
            if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &expanded) {
                panic!("{tag}: state_of failed: {:?}", refusal.failure);
            }
        }

        // Place one horizontal least-width m4 probe abutting the top of XC/M1[0]
        // and one abutting the top of XD/M1[0], each connected to its port's pin
        // via m5 well above both cells so connectivity passes cleanly.
        let top_y = rows
            .pins
            .iter()
            .map(|p| rect_of(p.shape.as_option().expect("s").rect.as_option()).y1)
            .max()
            .unwrap_or(xc_m1_0.y1)
            + 2_000;
        let stack = devices::primitives::Stack::default();
        let xc_net = if own_net_on_xc { "p" } else { "x" };
        for (k, (net, gate)) in [(xc_net, xc_m1_0), ("x2", xd_m1_0)].into_iter().enumerate() {
            let probe = Rect::new(gate.x0, gate.y1, gate.x1, gate.y1 + m4_w);
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: net.into(),
                rect: rect_msg(probe),
                source: ShapeSource::GENERATED.into(),
                ..Default::default()
            });
            // Connect probe's left end via a tall m4 landing pad (extending only
            // upward so it clears all gates and pins below, with step >= m4_w)
            // + via4 to m5 outside the pair's pin x-range.
            let cell_x0 = rows
                .pins
                .iter()
                .filter_map(|p| {
                    let s = p.shape.as_option()?;
                    (s.net == net).then(|| rect_of(s.rect.as_option()).x0)
                })
                .min()
                .unwrap_or(probe.x0);
            let via_x = inputs
                .tech
                .snap_down(probe.x0.min(cell_x0) - 1_500)
                .expect("snap vx");
            let via_y = inputs.tech.snap_down(probe.y0 + 300).expect("snap vy");
            let pad = Rect::new(via_x - 400, probe.y0, probe.x0, probe.y1 + 500);
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: net.into(),
                rect: rect_msg(pad),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
            let pin = drawing
                .cell
                .pins
                .iter()
                .find(|p| p.net == net)
                .unwrap_or_else(|| panic!("missing pin {net}"))
                .clone();
            let pin_r = rect_of(pin.rect.as_option());
            let pin_cx = inputs
                .tech
                .snap_down((pin_r.x0 + pin_r.x1) / 2)
                .expect("snap px");
            // Extend pin upward on its own layer above the cell before dropping
            // the via stack to m5, so the via's m4 pad stays clear of `pad`.
            let pin_cy = inputs.tech.snap_down(top_y - 1_000).expect("snap py");
            drawing.cell.shapes.push(Shape {
                layer: pin.layer.clone(),
                net: net.into(),
                rect: rect_msg(Rect::new(pin_r.x0, pin_r.y1, pin_r.x1, pin_cy + 400)),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
            let bus_y = top_y + (k as i64) * (m5_w + m5_s + 1_000);
            for (layer, cx, cy) in [("m4", via_x, via_y), (pin.layer.as_str(), pin_cx, pin_cy)] {
                if layer != "m5" {
                    for vs in
                        devices::primitives::via(&inputs.tech, layer, "m5", cx, cy, net, &stack)
                            .expect("via to m5")
                    {
                        drawing.cell.shapes.push(Shape {
                            layer: vs.layer,
                            net: vs.net,
                            rect: rect_msg(vs.rect),
                            source: ShapeSource::BLOCK.into(),
                            ..Default::default()
                        });
                    }
                }
                let stem = Rect::new(
                    cx - m5_w / 2,
                    cy.min(bus_y),
                    cx + m5_w / 2,
                    cy.max(bus_y) + m5_w,
                );
                drawing.cell.shapes.push(Shape {
                    layer: "m5".into(),
                    net: net.into(),
                    rect: rect_msg(stem),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
            }
            let bar = Rect::new(
                via_x.min(pin_cx) - m5_w / 2,
                bus_y,
                via_x.max(pin_cx) + m5_w / 2,
                bus_y + m5_w,
            );
            drawing.cell.shapes.push(Shape {
                layer: "m5".into(),
                net: net.into(),
                rect: rect_msg(bar),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }

        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: failure {failure:?}");
        assert_eq!(
            checked.terminal, "freeze",
            "{tag}: expected freeze, got refusal {:?}",
            checked.refusal
        );
        let written = checked.written.expect("written");
        let cells_bytes = &written
            .files
            .iter()
            .find(|(k, _)| *k == "--cells")
            .expect("--cells")
            .1;
        let lib = Library::decode_from_slice(cells_bytes).expect("decode lib");
        let top = lib.cells.iter().find(|c| c.name == lib.top).expect("top");
        let Some(cell::Body::Geometry(geom)) = &top.body else {
            panic!("expected geometry");
        };
        let strips_over = |gates: &[Rect], net: &str| -> usize {
            geom.shapes
                .iter()
                .filter(|s| {
                    s.relaxed_strip
                        && s.scope.is_empty()
                        && s.layer == "m4"
                        && s.net == net
                        && gates
                            .iter()
                            .any(|g| rect_of(s.rect.as_option()).overlaps(g))
                })
                .count()
        };
        (
            geom.clone(),
            strips_over(&xc_gates, xc_net),
            strips_over(&xd_gates, "x2"),
        )
    };

    // Unwaived: unrelated net `x` adds no strip over XC or XD.
    let (_, xc_unwaived_x, xd_unwaived_x) = run_case(false, false, false, "unwaived_x");
    assert_eq!(
        xc_unwaived_x, 0,
        "unwaived XC must keep unrelated x off gates"
    );
    assert_eq!(
        xd_unwaived_x, 0,
        "unwaived XD must keep unrelated x off gates"
    );

    // Unwaived: member's own net `p` IS allowed to widen over XC/M1's gate.
    let (_, xc_unwaived_p, xd_unwaived_p) = run_case(false, false, true, "unwaived_p");
    assert!(
        xc_unwaived_p > 0,
        "unwaived XC must allow own net p over gate"
    );
    assert_eq!(
        xd_unwaived_p, 0,
        "unwaived XD must still keep unrelated x off gates"
    );

    // Waived XC (passed in reversed member order `["XC/M2", "XC/M1"]`):
    // `draw_lowering::state_of` and `draw_finishing` preserve the proto
    // statement's member order verbatim in `allow_unrelated_conductors` while
    // matching waived groups as a set regardless of order, so G13 widens `x`
    // over XC while still keeping `x2` off XD.
    let (waived_geom, xc_waived_x, xd_waived_x) = run_case(true, false, false, "waived_x");
    let recorded_waivers: Vec<Vec<&str>> = waived_geom
        .allow_unrelated_conductors
        .iter()
        .map(|w| w.members.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(recorded_waivers, vec![vec!["XC/M2", "XC/M1"]]);
    assert!(
        xc_waived_x > 0,
        "waived XC must allow G13 strip of x over gate"
    );
    assert_eq!(xd_waived_x, 0, "unwaived XD must still keep x2 off gates");

    // Waived XC + same_metal("XC/M1", "XC/M2", coverage="none"): keeps EVERY net
    // (both unrelated `x` and own net `p`) off XC's gates.
    let (_, xc_both_x, xd_both_x) = run_case(true, true, false, "waived_and_same_x");
    assert_eq!(xc_both_x, 0, "same_metal overrides waiver for x");
    assert_eq!(xd_both_x, 0, "XD still kept off");
    let (_, xc_both_p, _) = run_case(true, true, true, "waived_and_same_p");
    assert_eq!(
        xc_both_p, 0,
        "same_metal keeps own net p off XC's gates too"
    );
}

#[test]
fn a_placed_blocks_devices_are_named_by_their_paths() {
    assert!(statements::by_path("XC/M1"));
    assert!(statements::by_path("X1/X3/M2"));
    assert!(!statements::by_path("M1"));
}
