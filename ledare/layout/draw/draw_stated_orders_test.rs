// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `finish`'s check of stated routing orders (`order`) on real placed
//! rows lowered through `draw_lowering::lowered` and finished through
//! `draw_finishing::checked` (moved from `ledare/layout/stated_orders_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - an order whose two objects the lowering held (`vq` left of `vp`) passes
//!   `finish`;
//! - a misspelled order (`vpp`) stated before lowering is refused at `finish`;
//! - an order stated after the lowering that held its objects is refused at
//!   `finish`.

use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Module, Netlist, Package, PdkResistor, Port, device, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{
    Export, Graph, Node, Pin as GraphPin, Segment, Via, node, pin, segment,
};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Resistors, Value, declared_row, value,
};
use statements_rust_proto::ledare::{Ordered, Statement, Statements, ordered, statement};
use tech::Tech;

fn tech_of(env_var: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("read PDK descriptor");
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode PDK descriptor");
    Tech::new(pdk).expect("PDK tech")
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

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn resistors_package(tech: &Tech) -> Package {
    let class = tech
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.name == "poly_high")
        .expect("poly_high resistor class");
    let width_nm = if class.fixed_width_nm != 0 {
        class.fixed_width_nm
    } else {
        class.min_width_nm
    };
    let make_res = |name: &str, b_net: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "link".into(),
            b: b_net.into(),
            body: "vss".into(),
            cell: class.cell.clone(),
            device_class: class.name.clone(),
            width_nm,
            length_nm: 6_000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module = Module {
        name: "stated_orders".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("link", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("b0", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("b1", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b0".into(), "b1".into(), "link".into(), "vss".into()],
            devices: vec![make_res("R0", "b0"), make_res("R1", "b1")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "stated_orders".into(),
        modules: vec![module],
        ..Default::default()
    }
}

fn order_stmt(first: &str, second: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::Ordered(Box::new(Ordered {
            first: first.into(),
            second: second.into(),
            relation: EnumValue::from(ordered::Relation::LEFT_OF),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn lowered(stated: Statement, after: bool, tag: &str) -> (Drawing, Inputs) {
    let tech = tech_of("SKY130A");
    let package = resistors_package(&tech);
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                    left: vec!["R0".into(), "R1".into()],
                    name: str_value("res"),
                    tap: str_value("down"),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("stated_orders.stk")),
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
    .expect("place resistor row");
    let rows_msg = placed_rows.placed.rows.as_option().expect("rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_stated_orders_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);

    // Join R0.a (left, via `vq`) to R1.a (right, via `vp`) on m2 and export all ports.
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "q".into(),
                    source: "res.R0.a".into(),
                    native_area: EnumValue::from(pin::NativeArea::AUTO),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p".into(),
                    source: "res.R1.a".into(),
                    native_area: EnumValue::from(pin::NativeArea::AUTO),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "b0_pin".into(),
                    source: "res.R0.b".into(),
                    native_area: EnumValue::from(pin::NativeArea::OFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "b1_pin".into(),
                    source: "res.R1.b".into(),
                    native_area: EnumValue::from(pin::NativeArea::OFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "vss_pin".into(),
                    source: "res.rail".into(),
                    native_area: EnumValue::from(pin::NativeArea::OFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "vq".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    at: Some("q".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "vp".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    at: Some("p".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![Segment {
            name: "q-p".into(),
            layer: "m2".into(),
            start: "vq".into(),
            end: "vp".into(),
            direction: EnumValue::from(segment::Direction::RIGHT),
            ..Default::default()
        }],
        exports: vec![
            Export {
                net: "link".into(),
                segment: "q-p".into(),
                ..Default::default()
            },
            Export {
                net: "b0".into(),
                segment: "b0_pin".into(),
                ..Default::default()
            },
            Export {
                net: "b1".into(),
                segment: "b1_pin".into(),
                ..Default::default()
            },
            Export {
                net: "vss".into(),
                segment: "vss_pin".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements: if after {
            Vec::new()
        } else {
            vec![stated.clone()]
        },
        ..Default::default()
    };
    let src_file = std::env::temp_dir().join(format!(
        "draw_stated_orders_src_{}_{}.stk",
        std::process::id(),
        tag,
    ));
    std::fs::write(&src_file, "").expect("write dummy source");
    let said = Said {
        block: tag,
        name: "stated_orders.stk",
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
    if after {
        let late = Expanded {
            statements: vec![stated],
            ..Default::default()
        };
        if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &late) {
            panic!("{tag}: state_of failed: {:?}", refusal.failure);
        }
    }
    (drawing, inputs)
}

#[test]
fn a_stated_order_that_no_lowering_held_is_refused_at_finish() {
    let (mut ok_drawing, mut ok_inputs) = lowered(order_stmt("vq", "vp"), false, "held");
    let (checked, failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "freeze", "refusal: {:?}", checked.refusal);

    for (tag, first, second, after, expected_problem) in [
        (
            "misspelled",
            "vq",
            "vpp",
            false,
            "order('vq', 'vpp', 'left of'): no routing lowering of the layout held both objects \
             that it names when it was stated: name them as the routing names them, and state it \
             before the lowering that draws them",
        ),
        (
            "after_lowering",
            "vq",
            "vp",
            true,
            "order('vq', 'vp', 'left of'): no routing lowering of the layout held both objects \
             that it names when it was stated: name them as the routing names them, and state it \
             before the lowering that draws them",
        ),
    ] {
        let (mut drawing, mut inputs) = lowered(order_stmt(first, second), after, tag);
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
        assert_eq!(checked.terminal, "refuse", "{tag}: expected refusal");
        let all_problems: Vec<&str> = checked
            .steps
            .iter()
            .flat_map(|(_, ps)| ps.iter().map(String::as_str))
            .collect();
        assert_eq!(all_problems, vec![expected_problem], "{tag}: problems");
        let expected_refusal = format!(
            "stated_orders:\n  {expected_problem}\n\nRows:\n{}",
            drawing.rows.descriptions.join("\n")
        );
        assert_eq!(
            checked.refusal.as_deref(),
            Some(expected_refusal.as_str()),
            "{tag}: refusal"
        );
    }
}
