// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `Layout.abut` and `Layout.pins_at` through `rows_placing::placement`,
//! `draw_rows::placed`, `draw_lowering::lowered`, `draw_lowering::applied::applied`,
//! and `draw_finishing::checked` on the kept graphs in `ledare/layout/testdata/`
//! (moved from `ledare/layout/abutting_pins_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

use std::collections::HashSet;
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
    Device, Intent, Module, Mosfet, Netlist, Package, Polarity, Port, SymmetryPair, device, intent,
    module, port,
};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::{Refusal, Said};
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::Graph;
use lowering_rust_proto::ledare::lowering::failure::Failure as LoweringFailure;
use parameters_rust_proto::ledare::EdgePin;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Names, StatedGap, Taps, Transistors, Value,
    declared_row, stated_gap, value,
};
use statements_rust_proto::ledare::Statements;
use tech::{LeastRows, Tech};
use units_rust_proto::ledare::{Length, length};

const ALL_SIDES: &[&str] = &["left", "right", "top", "bottom"];

const DEFAULT_EDGES: &[(&str, port::Edge)] = &[
    ("ina", port::Edge::TOP),
    ("inb", port::Edge::TOP),
    ("outa", port::Edge::BOTTOM),
    ("outb", port::Edge::BOTTOM),
];

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

fn tech_of(env_var: &str) -> Tech {
    let bytes = runfile_bytes(env_var);
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode PDK descriptor");
    Tech::new(pdk).expect("PDK tech")
}

fn graph_of(env_var: &str) -> Graph {
    let bytes = runfile_bytes(env_var);
    Graph::decode_from_slice(&bytes).expect("decode graph binpb")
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

fn edge_of(edges: &[(&str, port::Edge)], name: &str) -> port::Edge {
    edges
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(port::Edge::EDGE_UNSPECIFIED, |(_, e)| *e)
}

fn supplies_package(tech: &Tech, edges: &[(&str, port::Edge)]) -> Package {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let make = |name: &str, d: &str, g: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 2_000,
            length_nm: 1_000,
            fingers: 2,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let port_spec = |name: &str, dir: port::Direction, role: port::Role| Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        edge: EnumValue::from(edge_of(edges, name)),
        ..Default::default()
    };
    Package {
        top: "supplies".into(),
        modules: vec![Module {
            name: "supplies".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_spec("ina", port::Direction::INPUT, port::Role::SIGNAL),
                port_spec("inb", port::Direction::INPUT, port::Role::SIGNAL),
                port_spec("outa", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_spec("outb", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_spec("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "ina".into(),
                    "inb".into(),
                    "outa".into(),
                    "outb".into(),
                    "vss".into(),
                ],
                devices: vec![make("M1", "outa", "ina"), make("M2", "outb", "inb")],
                intents: vec![Intent {
                    kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "M1".into(),
                        b: "M2".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn placed_pair(pdk_env: &str, edges: &[(&str, port::Edge)], tag: &str) -> (Drawing, Inputs) {
    let tech = tech_of(pdk_env);
    let package = supplies_package(&tech, edges);
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into()],
                        right: MessageField::some(Names {
                            names: vec!["M2".into()],
                            ..Default::default()
                        }),
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "ground".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![StatedGap {
                gap: Some(stated_gap::Gap::Nm(2_000)),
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
    .expect("place pair rows");
    let rows_msg = placed_rows
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_abutting_pins_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs)
}

fn try_draw(
    pdk_env: &str,
    graph_env: &str,
    edges: &[(&str, port::Edge)],
    abut: &[&str],
    stated: &[EdgePin],
    tag: &str,
) -> Result<(Drawing, Inputs), Refusal> {
    let (mut drawing, inputs) = placed_pair(pdk_env, edges, tag);
    let expanded = Expanded {
        graph: MessageField::some(graph_of(graph_env)),
        abut: abut.iter().map(|s| (*s).into()).collect(),
        pins_at: stated.to_vec(),
        ..Default::default()
    };
    let src_file = std::env::temp_dir().join(format!(
        "draw_abutting_pins_src_{}_{}.stk",
        std::process::id(),
        tag,
    ));
    std::fs::write(&src_file, "").expect("write dummy source");
    let said = Said {
        block: tag,
        name: "abutting.stk",
        path: src_file.as_os_str(),
        script: false,
    };
    let lowered_res = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]);
    let _ = std::fs::remove_file(&src_file);
    let lowered = lowered_res?;
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )?;
    Ok((drawing, inputs))
}

fn drawn(
    pdk_env: &str,
    graph_env: &str,
    abut: &[&str],
    stated: &[EdgePin],
    tag: &str,
) -> (Drawing, Inputs) {
    match try_draw(pdk_env, graph_env, DEFAULT_EDGES, abut, stated, tag) {
        Ok(done) => done,
        Err(refusal) => panic!(
            "{tag}: unexpected refusal ({:?}): {:?}",
            refusal.class, refusal.failure
        ),
    }
}

fn finish_ok(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: expected freeze, got refusal: {:?}",
        checked.refusal
    );
}

fn finish_refused(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> String {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse", "{tag}: expected refusal");
    checked
        .refusal
        .unwrap_or_else(|| panic!("{tag}: missing refusal text"))
}

fn cell_bbox(drawing: &Drawing) -> Rect {
    let rects = drawing
        .cell
        .shapes
        .iter()
        .map(|s| rect_of(s.rect.as_option()))
        .chain(
            drawing
                .cell
                .pins
                .iter()
                .map(|p| rect_of(p.rect.as_option())),
        );
    Rect::bounding(rects).expect("non-empty cell")
}

fn pins_of(drawing: &Drawing, net: &str) -> Vec<Rect> {
    drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| rect_of(p.rect.as_option()))
        .collect()
}

fn edge_pin(port: &str, nm: i64) -> EdgePin {
    EdgePin {
        port: port.into(),
        at: MessageField::some(Length {
            value: Some(length::Value::Nm(nm)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn fmt_um(nm: i64) -> String {
    python_format::format_g(nm as f64 / 1000.0)
}

#[test]
fn an_abutting_cell_keeps_its_shapes_from_its_edges() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (mut drawing, mut inputs) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            ALL_SIDES,
            &[],
            &format!("abut_all_{pdk_env}"),
        );
        finish_ok(&mut drawing, &mut inputs, &format!("abut_all_{pdk_env}"));
        let box_ = cell_bbox(&drawing);
        let allowed: HashSet<(String, Rect)> = drawing
            .cell
            .pins
            .iter()
            .map(|p| (p.layer.clone(), rect_of(p.rect.as_option())))
            .collect();
        let shapes_owned: Vec<(String, Rect, String)> = drawing
            .cell
            .shapes
            .iter()
            .map(|s| (s.layer.clone(), rect_of(s.rect.as_option()), s.net.clone()))
            .collect();
        let margin_shapes: Vec<spacing::Shape<'_>> = shapes_owned
            .iter()
            .map(|(layer, rect, net)| spacing::Shape {
                layer,
                rect: *rect,
                net,
            })
            .collect();
        let keeps =
            margins::margins(&inputs.tech, &margin_shapes, LeastRows::default()).expect("margins");
        for ((layer, r, net), keep) in shapes_owned.iter().zip(keeps) {
            if allowed.contains(&(layer.clone(), *r)) || keep == 0 {
                continue;
            }
            let dist = (r.x0 - box_.x0)
                .min(box_.x1 - r.x1)
                .min(r.y0 - box_.y0)
                .min(box_.y1 - r.y1);
            assert!(
                dist >= keep,
                "{pdk_env}: ({layer}, {net}, {r:?}) dist {dist} < margin {keep}"
            );
        }
        // Without the margins, the cell is smaller.
        let (plain, _) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            &[],
            &[],
            &format!("plain_{pdk_env}"),
        );
        let plain_box = cell_bbox(&plain);
        assert!(
            plain_box.area() < box_.area(),
            "{pdk_env}: expected plain area {} < abutted area {}",
            plain_box.area(),
            box_.area()
        );
    }
}

#[test]
fn finish_refuses_a_shape_at_an_abutting_edge() {
    let (mut drawing, mut inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_RAILS",
        ALL_SIDES,
        &[],
        "abut_nwell_refused",
    );
    let box_ = cell_bbox(&drawing);
    let well = Rect::new(box_.x0, box_.y0 + 2000, box_.x0 + 1000, box_.y0 + 3000);
    drawing.cell.shapes.push(Shape {
        layer: "nwell".into(),
        rect: rect_msg(well),
        net: String::new(),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let refusal = finish_refused(&mut drawing, &mut inputs, "abut_nwell_refused");
    let expected = format!(
        "nwell ({}, {})-({}, {}) um is 0 um from the cell's left edge, where the cell abuts its neighbours",
        fmt_um(box_.x0),
        fmt_um(box_.y0 + 2000),
        fmt_um(box_.x0 + 1000),
        fmt_um(box_.y0 + 3000),
    );
    assert!(
        refusal.contains(&expected),
        "expected {expected:?} in {refusal:?}"
    );

    // Abutting only at top and bottom, the left edge is free.
    let (mut free, mut free_inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_RAILS",
        &["top", "bottom"],
        &[],
        "abut_nwell_free",
    );
    let fbox = cell_bbox(&free);
    free.cell.shapes.push(Shape {
        layer: "nwell".into(),
        rect: rect_msg(Rect::new(
            fbox.x0,
            fbox.y0 + 2000,
            fbox.x0 + 1000,
            fbox.y0 + 3000,
        )),
        net: String::new(),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    finish_ok(&mut free, &mut free_inputs, "abut_nwell_free");
}

/// A shape of the test's, `layer` at `rect` of `net`, drawn by the block.
fn metal(layer: &str, rect: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(rect),
        net: net.into(),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    }
}

/// A pin of the test's, `layer` at `rect` of `net`.
fn pin(layer: &str, rect: Rect, net: &str) -> cell_rust_proto::ledare::Pin {
    cell_rust_proto::ledare::Pin {
        net: net.into(),
        layer: layer.into(),
        rect: rect_msg(rect),
        ..Default::default()
    }
}

#[test]
fn only_an_edges_own_shapes_reach_it_and_others_keep_their_margin() {
    // abutting_pins_test.py's `test_only_an_edges_own_wires_may_reach_it`,
    // on the drawn cell abutting at every side: m3, which keeps 155 nm
    // (half the 310 nm that the layout draws two nets' metal at), at the
    // cell's top and bottom edges, ina's pins joined at the top, outa's at
    // the bottom (`DEFAULT_EDGES`). Each case is apart from the others and
    // from the cell's own pins of ina and inb, and the refusal names each
    // shape that comes too near its edge, and no other, as `finish` lists
    // every problem.
    let (mut drawing, mut inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_RAILS",
        ALL_SIDES,
        &[],
        "abut_own_shapes",
    );
    let b = cell_bbox(&drawing);
    let pins: Vec<Rect> = drawing
        .cell
        .pins
        .iter()
        .map(|p| rect_of(p.rect.as_option()))
        .collect();
    // Places along an edge, 500 nm apart, that no pin of the cell's at that
    // edge stands within 100 nm of, past a shape's 100 nm widening.
    let free = |at_edge: &dyn Fn(&Rect) -> bool| -> Vec<i64> {
        (0..)
            .map(|k| b.x0 + 200 + 500 * k)
            .take_while(|x| x + 380 <= b.x1)
            .filter(|x| {
                pins.iter()
                    .filter(|r| at_edge(r))
                    .all(|r| r.x1 + 200 <= *x || x + 380 <= r.x0)
            })
            .collect()
    };
    let free_top = free(&|r| r.y1 == b.y1);
    let free_bottom = free(&|r| r.y0 == b.y0);
    assert!(
        free_top.len() >= 7,
        "room along the top of {b:?}: {free_top:?}"
    );
    assert!(
        free_bottom.len() >= 2,
        "room along the bottom of {b:?}: {free_bottom:?}"
    );
    let top = |x: i64, short: i64| Rect::new(x, b.y1 - 1000, x + 280, b.y1 - short);
    let bottom = |x: i64| Rect::new(x, b.y0, x + 280, b.y0 + 1000);
    let mut add = |shape: Rect, net: &str, pinned: Option<(Rect, &str)>| {
        drawing.cell.shapes.push(metal("m3", shape, net));
        if let Some((rect, port)) = pinned {
            drawing.cell.pins.push(pin("m3", rect, port));
        }
        shape
    };
    // Its port's pin at the edge where the schematic joins it lets it reach.
    let own = add(
        top(free_top[0], 0),
        "ina",
        Some((top(free_top[0], 0), "ina")),
    );
    // Not at another edge: outa is joined at the bottom.
    let elsewhere = add(
        top(free_top[1], 0),
        "outa",
        Some((top(free_top[1], 0), "outa")),
    );
    // Nor a wider shape there, 100 nm past its pin's left end.
    let pinned = top(free_top[2], 0);
    let wider = Rect::new(pinned.x0 - 100, pinned.y0, pinned.x1, pinned.y1);
    let wider = add(wider, "ina", Some((pinned, "ina")));
    // Nor another net's on its pin.
    let other = add(
        top(free_top[3], 0),
        "zz",
        Some((top(free_top[3], 0), "ina")),
    );
    // A pin that stops short of the edge, by 10 nm, lets nothing reach it.
    let short = add(
        top(free_top[4], 10),
        "ina",
        Some((top(free_top[4], 10), "ina")),
    );
    // A port's pin at its own edge, the bottom, and ina's at the bottom, not
    // its own.
    let at_own = add(
        bottom(free_bottom[0]),
        "outa",
        Some((bottom(free_bottom[0]), "outa")),
    );
    let not_own = add(
        bottom(free_bottom[1]),
        "ina",
        Some((bottom(free_bottom[1]), "ina")),
    );
    // 155 nm away is far enough; a grid step less isn't.
    let away = add(top(free_top[5], 155), "zz", None);
    let near = add(top(free_top[6], 150), "zz", None);
    let refusal = finish_refused(&mut drawing, &mut inputs, "abut_own_shapes");
    let named = |rect: Rect, net: &str| refusal.contains(&format!("m3 {rect}, {net} is "));
    let line = |rect: Rect, net: &str, nm: i64, edge: &str| {
        format!(
            "m3 {rect}, {net} is {} um from the cell's {edge} edge, where the cell abuts its \
             neighbours (Layout.abut): it keeps 0.155 um",
            fmt_um(nm)
        )
    };
    for (rect, net, nm, edge) in [
        (elsewhere, "outa", 0, "top"),
        (wider, "ina", 0, "top"),
        (other, "zz", 0, "top"),
        (short, "ina", 10, "top"),
        (not_own, "ina", 0, "bottom"),
        (near, "zz", 150, "top"),
    ] {
        let expected = line(rect, net, nm, edge);
        assert!(
            refusal.contains(&expected),
            "expected {expected:?} in {refusal:?}"
        );
    }
    for (rect, net) in [(own, "ina"), (at_own, "outa"), (away, "zz")] {
        assert!(!named(rect, net), "{rect} of {net} named in {refusal:?}");
    }
}

#[test]
fn a_cell_that_doesnt_abut_isnt_checked() {
    let (mut drawing, mut inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_RAILS_UNARROWED",
        &[],
        &[],
        "unarrowed",
    );
    finish_ok(&mut drawing, &mut inputs, "unarrowed");
}

#[test]
fn a_wire_to_an_edge_that_meets_nothing_keeps_its_margin() {
    let (mut plain, mut plain_inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_STRAP_UNEXPORTED",
        &[],
        &[],
        "unexported_plain",
    );
    finish_ok(&mut plain, &mut plain_inputs, "unexported_plain");

    let (mut abutted, mut abutted_inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_STRAP_UNEXPORTED",
        &["bottom"],
        &[],
        "unexported_bottom",
    );
    let refusal = finish_refused(&mut abutted, &mut abutted_inputs, "unexported_bottom");
    assert!(
        refusal.contains("um, vss is 0 um from the cell's bottom edge"),
        "unexpected refusal: {refusal}"
    );

    let (mut strap, mut strap_inputs) = drawn(
        "GF180MCUD",
        "SUPPLIES_STRAP",
        &["bottom"],
        &[],
        "strap_bottom",
    );
    finish_ok(&mut strap, &mut strap_inputs, "strap_bottom");
}

#[test]
fn abut_names_edges() {
    let err = match try_draw(
        "GF180MCUD",
        "SUPPLIES_RAILS",
        DEFAULT_EDGES,
        &["middle"],
        &[],
        "abut_middle",
    ) {
        Ok(_) => panic!("'middle' must be refused"),
        Err(refusal) => refusal.failure,
    };
    match err {
        Failure::Refused(words) => assert!(
            words.contains("'middle' is no edge"),
            "unexpected refusal: {words}"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }
}

#[test]
fn finish_refuses_what_extends_the_cell_past_a_pin() {
    let (mut drawing, mut inputs) = drawn("GF180MCUD", "SUPPLIES_RAILS", &[], &[], "extend_rails");
    let box_ = cell_bbox(&drawing);
    drawing.cell.shapes.push(Shape {
        layer: "nwell".into(),
        rect: rect_msg(Rect::new(box_.x0, box_.y1, box_.x0 + 1000, box_.y1 + 1000)),
        net: String::new(),
        source: ShapeSource::BLOCK.into(),
        ..Default::default()
    });
    let refusal = finish_refused(&mut drawing, &mut inputs, "extend_rails");
    let expected = format!(
        "(m3, ina) was routed to the cell's top edge, at y = {} um, but the cell now ends at y = {} um: draw what extends it before the routing",
        fmt_um(box_.y1),
        fmt_um(box_.y1 + 1000),
    );
    assert!(
        refusal.contains(&expected),
        "expected {expected:?} in {refusal:?}"
    );

    let (mut ok_rails, mut ok_inputs) = drawn("GF180MCUD", "SUPPLIES_RAILS", &[], &[], "ok_rails");
    finish_ok(&mut ok_rails, &mut ok_inputs, "ok_rails");

    for extend in [false, true] {
        let tag = if extend {
            "sides_extend"
        } else {
            "sides_plain"
        };
        let (mut drawing, mut inputs) = drawn("GF180MCUD", "EDGES_SIDES", &[], &[], tag);
        let box_ = cell_bbox(&drawing);
        if extend {
            drawing.cell.shapes.push(Shape {
                layer: "nwell".into(),
                rect: rect_msg(Rect::new(box_.x0 - 1000, box_.y0, box_.x0, box_.y0 + 1000)),
                net: String::new(),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }
        let refusal = finish_refused(&mut drawing, &mut inputs, tag);
        assert!(
            refusal.contains("port outa, outb has no pin"),
            "{tag}: missing unpinned refusal in {refusal}"
        );
        assert_eq!(
            refusal.contains("routed to the cell's"),
            extend,
            "{tag}: {refusal}"
        );
        if extend {
            let expected = format!(
                "(m2, ina) was routed to the cell's left edge, at x = {} um, but the cell now ends at x = {} um",
                fmt_um(box_.x0),
                fmt_um(box_.x0 - 1000),
            );
            assert!(
                refusal.contains(&expected),
                "{tag}: expected {expected:?} in {refusal:?}"
            );
        }
    }
}

#[test]
fn the_lowering_fixes_stated_pins_where_they_are() {
    // Literal unstated `ina` centres and stated positions (two m3 column
    // pitches further out, mirrored) from base Python `abutting_pins_test.py`
    // (gf180mcuD: -1525 - 2*590 = -2705 nm; sky130A: -1285 - 2*630 = -2545 nm).
    for (pdk_env, unstated_x, stated_x) in [
        ("GF180MCUD", -1_525_i64, -2_705_i64),
        ("SKY130A", -1_285_i64, -2_545_i64),
    ] {
        let (drawing, _) = drawn(
            pdk_env,
            "SUPPLIES_JOGGED",
            &[],
            &[],
            &format!("jogged_base_{pdk_env}"),
        );
        let ina_pins = pins_of(&drawing, "ina");
        assert_eq!(ina_pins.len(), 1);
        let ina = ina_pins[0];
        assert_eq!(
            ina.x0 + ina.x1,
            2 * unstated_x,
            "{pdk_env}: unexpected unstated ina pin {ina:?}"
        );
        let (mut moved, mut moved_inputs) = drawn(
            pdk_env,
            "SUPPLIES_JOGGED",
            &[],
            &[edge_pin("ina", stated_x), edge_pin("inb", -stated_x)],
            &format!("jogged_moved_{pdk_env}"),
        );
        let moved_ina = pins_of(&moved, "ina");
        let moved_inb = pins_of(&moved, "inb");
        assert_eq!(moved_ina.len(), 1);
        assert_eq!(moved_inb.len(), 1);
        assert_eq!(moved_ina[0].x0 + moved_ina[0].x1, 2 * stated_x);
        assert_eq!(moved_inb[0].x0 + moved_inb[0].x1, -2 * stated_x);
        finish_ok(
            &mut moved,
            &mut moved_inputs,
            &format!("jogged_moved_{pdk_env}"),
        );
    }
}

#[test]
fn a_stated_place_that_the_graph_cant_take_is_infeasible() {
    let refusal = match try_draw(
        "GF180MCUD",
        "SUPPLIES_RAILS_PLAIN",
        DEFAULT_EDGES,
        &[],
        &[edge_pin("ina", -20_000)],
        "infeasible_stated",
    ) {
        Ok(_) => panic!("infeasible stated pin must fail"),
        Err(refusal) => refusal,
    };
    let lowering = refusal
        .lowering
        .as_ref()
        .expect("infeasible stated pin must carry a lowering refusal");
    let failure_msg = lowering
        .failure
        .as_ref()
        .expect("lowering refusal must carry a structured Failure");
    let Some(LoweringFailure::Conflict(conflict)) = &failure_msg.failure else {
        panic!(
            "expected structured Conflict (ConstraintError), got {:?}",
            failure_msg.failure
        );
    };
    assert!(
        conflict.conflict.as_option().is_some(),
        "expected a conflict record, got {conflict:?}"
    );
    match refusal.failure {
        Failure::Refused(words) => {
            assert!(
                words.contains("contradictory geometry constraints")
                    && words.contains(
                        "ina's pin at the cell's top edge, where the parameters state it, x = -20 um"
                    ),
                "unexpected constraint refusal: {words}"
            );
        }
        other => panic!("expected Refused constraint error, got {other:?}"),
    }
}

#[test]
fn finish_checks_the_stated_places() {
    let (mut drawing, mut inputs) = drawn("GF180MCUD", "SUPPLIES_RAILS", &[], &[], "stated_off");
    let ina_pins = pins_of(&drawing, "ina");
    assert_eq!(ina_pins.len(), 1);
    let ina = ina_pins[0];
    let x = (ina.x0 + ina.x1) / 2;

    drawing.own.positions.insert("ina".to_string(), x + 1000);
    let refusal = finish_refused(&mut drawing, &mut inputs, "stated_off_1000");
    let expected = format!(
        "port ina's pins at the cell's top edge are centred at x = {} um, but the parameters state x = {} um",
        fmt_um(x),
        fmt_um(x + 1000),
    );
    assert!(
        refusal.contains(&expected),
        "expected {expected:?} in {refusal:?}"
    );

    assert!(ina.width() > 2 * inputs.tech.grid());
    let (mut off_grid, mut off_inputs) =
        drawn("GF180MCUD", "SUPPLIES_RAILS", &[], &[], "stated_off_grid");
    off_grid
        .own
        .positions
        .insert("ina".to_string(), x + off_inputs.tech.grid());
    let refusal = finish_refused(&mut off_grid, &mut off_inputs, "stated_off_grid");
    assert!(
        refusal.contains("port ina's pins at the cell's top"),
        "unexpected refusal: {refusal}"
    );

    let (mut exact, mut exact_inputs) =
        drawn("GF180MCUD", "SUPPLIES_RAILS", &[], &[], "stated_exact");
    exact.own.positions.insert("ina".to_string(), x);
    finish_ok(&mut exact, &mut exact_inputs, "stated_exact");
}

#[test]
fn pins_at_refuses_what_means_nothing() {
    type EdgeDecl<'a> = (&'a str, port::Edge);
    let cases: &[(&[EdgeDecl<'_>], Vec<EdgePin>, &str)] = &[
        (DEFAULT_EDGES, vec![edge_pin("vdd", 0)], "has no port 'vdd'"),
        (
            &[],
            vec![edge_pin("ina", 0)],
            "the schematic declares no edge for ina",
        ),
        (DEFAULT_EDGES, vec![edge_pin("ina", 3)], "off the 5 nm grid"),
        (
            DEFAULT_EDGES,
            vec![EdgePin {
                port: "ina".into(),
                ..Default::default()
            }],
            "states no place",
        ),
        (
            DEFAULT_EDGES,
            vec![edge_pin("ina", 0), edge_pin("ina", 10)],
            "stated twice",
        ),
    ];
    for (k, (edges, stated, expected)) in cases.iter().enumerate() {
        let err = match try_draw(
            "GF180MCUD",
            "SUPPLIES_RAILS",
            edges,
            &[],
            stated,
            &format!("pins_at_bad_{k}"),
        ) {
            Ok(_) => panic!("case {k} ({expected}) must be refused"),
            Err(refusal) => refusal.failure,
        };
        match err {
            Failure::Refused(words) => assert!(
                words.contains(expected),
                "case {k}: expected {expected:?} in {words:?}"
            ),
            other => panic!("case {k}: expected Refused, got {other:?}"),
        }
    }
}

#[test]
fn pins_at_takes_a_place_that_an_i64_of_nm_holds() {
    let beyond = EdgePin {
        port: "ina".into(),
        at: MessageField::some(Length {
            value: Some(length::Value::Um(1e20)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let err = match try_draw(
        "GF180MCUD",
        "SUPPLIES_RAILS",
        DEFAULT_EDGES,
        &[],
        &[beyond],
        "pins_at_overflow",
    ) {
        Ok(_) => panic!("1e20 um must overflow"),
        Err(refusal) => refusal.failure,
    };
    match err {
        Failure::Raised(raised) => {
            assert_eq!(raised.class, "OverflowError");
            assert!(
                raised.words.contains("too large to convert"),
                "unexpected words: {}",
                raised.words
            );
        }
        other => panic!("expected Raised OverflowError, got {other:?}"),
    }
}

#[test]
fn checked_abutment_exemption_requires_offered_mating_end_on_that_side_on_both_pdks() {
    use draw_finishing::{CheckedAbutment, EligibleEnd, checked_with_abutment, pre_relax_bbox};
    use geometry::Side;

    for pdk_env in ["GF180MCUD", "SKY130A"] {
        // 1. Checked block with NO offered ends on abutting sides refuses exported edge pins!
        let (mut no_offers, mut inputs_no) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            ALL_SIDES,
            &[],
            &format!("checked_no_offers_{pdk_env}"),
        );
        let (res, failure) = checked_with_abutment(
            &mut no_offers,
            &mut inputs_no,
            Some(CheckedAbutment::default()),
        );
        assert!(
            failure.is_none(),
            "{pdk_env}: unexpected failure {failure:?}"
        );
        assert_eq!(
            res.terminal, "refuse",
            "{pdk_env}: checked block with abutting edges and zero offers must refuse exported pins"
        );
        let msg = res.refusal.unwrap_or_default();
        assert!(
            msg.contains("abuts") && msg.contains("offered mating end"),
            "{pdk_env}: expected abutting margin refusal, got: {msg}"
        );

        // 2. Checked block offering ONLY the actual exported pins on the edges they reach passes,
        //    whereas dropping ONE offered side (e.g. `outa` on bottom) is refused!
        let (mut offered, mut inputs_ok) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            ALL_SIDES,
            &[],
            &format!("checked_offered_{pdk_env}"),
        );
        let bbox = pre_relax_bbox(&mut offered, &mut inputs_ok)
            .expect("pre_relax_bbox")
            .expect("non-empty bbox");
        let mut all_sides: Vec<(Side, Vec<EligibleEnd>)> =
            [Side::Top, Side::Bottom, Side::Left, Side::Right]
                .into_iter()
                .map(|s| (s, Vec::new()))
                .collect();
        for pin in &offered.cell.pins {
            let r = rect_of(pin.rect.as_option());
            let matching_shapes: Vec<Rect> = offered
                .cell
                .shapes
                .iter()
                .filter(|s| s.layer == pin.layer && s.net == pin.net)
                .map(|s| rect_of(s.rect.as_option()))
                .filter(|sr| {
                    let x_touch = sr.x0 <= r.x1 && r.x0 <= sr.x1;
                    let y_touch = sr.y0 <= r.y1 && r.y0 <= sr.y1;
                    x_touch && y_touch && !(sr.x1 == r.x0 && sr.y1 == r.y0)
                })
                .collect();
            let mut contributors = vec![r];
            contributors.extend(matching_shapes);
            for (side, touches) in [
                (Side::Top, r.y1 == bbox.y1),
                (Side::Bottom, r.y0 == bbox.y0),
                (Side::Left, r.x0 == bbox.x0),
                (Side::Right, r.x1 == bbox.x1),
            ] {
                if touches && let Some((_, ends)) = all_sides.iter_mut().find(|(s, _)| *s == side) {
                    ends.push(EligibleEnd {
                        layer: pin.layer.clone(),
                        net: pin.net.clone(),
                        strip: r,
                        contributors: contributors.clone(),
                        forwarded_instances: Vec::new(),
                    });
                }
            }
        }
        assert!(
            all_sides.iter().any(|(_, ends)| !ends.is_empty()),
            "{pdk_env}: expected edge-reaching pins"
        );
        let (res_ok, failure_ok) = checked_with_abutment(
            &mut offered,
            &mut inputs_ok,
            Some(CheckedAbutment {
                sides: all_sides.clone(),
            }),
        );
        assert!(
            failure_ok.is_none(),
            "{pdk_env}: unexpected failure {failure_ok:?}"
        );
        assert_eq!(
            res_ok.terminal, "freeze",
            "{pdk_env}: checked block offering all edge-reaching pins must pass, got: {:?}",
            res_ok.refusal
        );

        // Drop the `outa` bottom offer while keeping all other offers -> bottom MUST fail!
        let mut without_outa_bottom = all_sides.clone();
        let before_bottom = without_outa_bottom
            .iter()
            .find(|(s, _)| *s == Side::Bottom)
            .map_or(0, |(_, v)| v.len());
        if let Some((_, list)) = without_outa_bottom
            .iter_mut()
            .find(|(s, _)| *s == Side::Bottom)
        {
            list.retain(|e| e.net != "outa");
        }
        let after_bottom = without_outa_bottom
            .iter()
            .find(|(s, _)| *s == Side::Bottom)
            .map_or(0, |(_, v)| v.len());
        assert!(
            after_bottom < before_bottom,
            "{pdk_env}: expected outa bottom end to exist"
        );
        let (mut drop_one, mut inputs_drop) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            ALL_SIDES,
            &[],
            &format!("checked_drop_outa_{pdk_env}"),
        );
        let (res_drop, failure_drop) = checked_with_abutment(
            &mut drop_one,
            &mut inputs_drop,
            Some(CheckedAbutment {
                sides: without_outa_bottom,
            }),
        );
        assert!(failure_drop.is_none());
        assert_eq!(
            res_drop.terminal, "refuse",
            "{pdk_env}: dropping outa bottom offer must refuse outa on abutting bottom edge"
        );
        let drop_msg = res_drop.refusal.unwrap_or_default();
        assert!(
            drop_msg.contains("outa") && drop_msg.contains("bottom"),
            "{pdk_env}: expected outa bottom refusal, got: {drop_msg}"
        );

        // 3. Unrelated same-net shape near the abutting top edge NOT owned by any offered end
        //    is STILL refused on a checked block!
        let (mut behind, mut inputs_behind) = drawn(
            pdk_env,
            "SUPPLIES_RAILS",
            ALL_SIDES,
            &[],
            &format!("checked_behind_{pdk_env}"),
        );
        let ina_top = all_sides
            .iter()
            .find(|(s, _)| *s == Side::Top)
            .and_then(|(_, v)| v.iter().find(|e| e.net == "ina"))
            .expect("ina top offer");
        let unowned = Rect::new(
            ina_top.strip.x1 + 500,
            bbox.y1 - 50,
            ina_top.strip.x1 + 800,
            bbox.y1 - 10,
        );
        behind.cell.shapes.push(Shape {
            layer: ina_top.layer.clone(),
            net: "ina".into(),
            rect: MessageField::some(cell_rust_proto::ledare::Rect {
                x0: unowned.x0,
                y0: unowned.y0,
                x1: unowned.x1,
                y1: unowned.y1,
                ..Default::default()
            }),
            source: EnumValue::from(ShapeSource::GENERATED),
            ..Default::default()
        });
        let (res_behind, failure_behind) = checked_with_abutment(
            &mut behind,
            &mut inputs_behind,
            Some(CheckedAbutment { sides: all_sides }),
        );
        assert!(failure_behind.is_none());
        assert_eq!(
            res_behind.terminal, "refuse",
            "{pdk_env}: unoffered same-net metal near abutting top edge must be refused"
        );
    }
}
