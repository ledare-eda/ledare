// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `finish`'s check of the same metal over a matched group's gates
//! (`same_metal`) against the drawn cell (moved from
//! `ledare/layout/same_metal_test.py`, `docs/proposals/done/layout_in_rust.md`
//! step 17):
//!
//! - metal drawn after routing over one member's gate parts equal shares and
//!   is refused by `coverage="equal"`;
//! - metal drawn after routing over a gate is refused by `coverage="none"`.

use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{Shape, shape::Source as ShapeSource};
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Module, Mosfet, Netlist, Package, Polarity, Port, device, intent,
    match_group, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{
    Graph, SameMetal as GraphSameMetal, same_metal as graph_same_metal,
};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, StatedGap, Taps, Transistors, Value, declared_row,
    stated_gap, value,
};
use statements_rust_proto::ledare::{SameMetal, Statement, Statements, same_metal, statement};
use tech::Tech;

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

fn matched_pair_package(tech: &Tech) -> Package {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let make_nmos = |name: &str, net: &str, fingers: i32| Device {
        name: name.into(),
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
    let module = Module {
        name: "kept".into(),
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
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M1".into(), "M2".into()],
                    geometry: vec![
                        EnumValue::from(match_group::Geometry::COMMON_CENTROID),
                        EnumValue::from(match_group::Geometry::END_DUMMIES),
                        EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
                        EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "kept".into(),
        modules: vec![module],
        ..Default::default()
    }
}

fn drawn(coverage: same_metal::Coverage, tag: &str) -> (Drawing, Inputs) {
    let tech = tech_of("GF180MCUD");
    let package = matched_pair_package(&tech);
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
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried::default(),
    )
    .expect("place matched pair rows");
    let rows_msg = placed_rows.placed.rows.as_option().expect("rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_same_metal_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);

    let (cov_word, graph_cov) = match coverage {
        same_metal::Coverage::EQUAL => ("equal", graph_same_metal::Coverage::EQUAL),
        same_metal::Coverage::NONE => ("none", graph_same_metal::Coverage::NONE),
        _ => panic!("unexpected coverage"),
    };
    let mut graph = matched_free_graph();
    graph.same_metals.push(GraphSameMetal {
        name: format!("same_metal(\"M1\", \"M2\", coverage=\"{cov_word}\")"),
        members: vec!["M1".into(), "M2".into()],
        coverage: EnumValue::from(graph_cov),
        ..Default::default()
    });
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements: vec![Statement {
            kind: Some(statement::Kind::SameMetal(Box::new(SameMetal {
                members: vec!["M1".into(), "M2".into()],
                coverage: EnumValue::from(coverage),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let src_file = std::env::temp_dir().join(format!(
        "draw_same_metal_src_{}_{}.stk",
        std::process::id(),
        tag,
    ));
    std::fs::write(&src_file, "").expect("write dummy source");
    let said = Said {
        block: tag,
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
    (drawing, inputs)
}

fn m2_first_gate(drawing: &Drawing, inputs: &Inputs) -> Rect {
    let module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module");
    let mosfets: Vec<(String, Mosfet)> = draw_finishing::devices(module)
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect();
    let shapes_owned: Vec<(String, Rect, String)> = drawing
        .cell
        .shapes
        .iter()
        .map(|s| (s.layer.clone(), rect_of(s.rect.as_option()), s.net.clone()))
        .collect();
    let viewed: Vec<spacing::Shape<'_>> = shapes_owned
        .iter()
        .map(|(layer, rect, net)| spacing::Shape {
            layer,
            rect: *rect,
            net,
        })
        .collect();
    let mut gates: Vec<Rect> = fingers::channels(&viewed, &[], &mosfets)
        .into_iter()
        .filter(|(name, _)| name == "M2")
        .map(|(_, rect)| rect)
        .collect();
    assert_eq!(gates.len(), 2, "M2 must have 2 gate fingers");
    gates.remove(0)
}

#[test]
fn finish_refuses_shares_that_metal_drawn_after_the_routing_parts() {
    let (mut ok_drawing, mut ok_inputs) = drawn(same_metal::Coverage::EQUAL, "equal_ok");
    let (checked, failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "freeze", "refusal: {:?}", checked.refusal);

    let (mut drawing, mut inputs) = drawn(same_metal::Coverage::EQUAL, "equal_parted");
    let gate = m2_first_gate(&drawing, &inputs);
    drawing.cell.shapes.push(Shape {
        layer: "m4".into(),
        net: "a".into(),
        rect: rect_msg(gate),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    let expected_problem = "same_metal(\"M1\", \"M2\", coverage=\"equal\"): m4 over 50 % of M2's, \
                            0 % of M1's gate area, 50 % apart, past 1 %";
    let all_problems: Vec<&str> = checked
        .steps
        .iter()
        .flat_map(|(_, ps)| ps.iter().map(String::as_str))
        .collect();
    assert_eq!(all_problems, vec![expected_problem]);
    let expected_refusal = format!(
        "kept:\n  {expected_problem}\n\nRows:\n{}",
        drawing.rows.descriptions.join("\n")
    );
    assert_eq!(checked.refusal.as_deref(), Some(expected_refusal.as_str()));
}

#[test]
fn finish_refuses_metal_drawn_over_a_gate_after_the_routing() {
    let (mut ok_drawing, mut ok_inputs) = drawn(same_metal::Coverage::NONE, "none_ok");
    let (checked, failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "freeze", "refusal: {:?}", checked.refusal);

    let (mut drawing, mut inputs) = drawn(same_metal::Coverage::NONE, "none_covered");
    let gate = m2_first_gate(&drawing, &inputs);
    drawing.cell.shapes.push(Shape {
        layer: "m4".into(),
        net: "a".into(),
        rect: rect_msg(gate),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    let expected_problem =
        "same_metal(\"M1\", \"M2\", coverage=\"none\"): m4 of a over 50 % of M2's gate area";
    let all_problems: Vec<&str> = checked
        .steps
        .iter()
        .flat_map(|(_, ps)| ps.iter().map(String::as_str))
        .collect();
    assert_eq!(all_problems, vec![expected_problem]);
    let expected_refusal = format!(
        "kept:\n  {expected_problem}\n\nRows:\n{}",
        drawing.rows.descriptions.join("\n")
    );
    assert_eq!(checked.refusal.as_deref(), Some(expected_refusal.as_str()));
}
