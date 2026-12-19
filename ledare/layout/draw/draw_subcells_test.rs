// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests a layout holding a subcell of its block's stick diagram through
//! `finish` (`draw_rows::placed`, `draw_lowering::{state_of, snapshot_of,
//! request, applied::{said, placed_again}}`, and
//! `draw_finishing::checked`; moved from `ledare/layout/subcells_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

use std::collections::{BTreeMap, BTreeSet};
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
    Cell, EndPadStatus, Library, Pin, Placement, RelaxationStatement, Shape, cell,
    shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, DummySwitch, Instance, Intent, Module, Mosfet, Netlist, Package,
    PdkCapacitor, Polarity, Port, device, intent, module, port,
};
use devices::primitives::{Around, Stack, row_regions, via};
use draw_finishing::{Checked, checked, checked_pad_passes, transform_of};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::{Refusal, Said, applied, request, snapshot_of, state_of};
use draw_rows::Drawing;
use draw_state::Edge;
use expansion_rust_proto::ledare::stick::{Expanded, FillExclusion, PassedPin};
use geometry::{Rect, Transform};
use golden_rust_proto::ledare::Drawing as GoldenDrawing;
use graph_rust_proto::ledare::routing::Graph;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::{Contact, Rows};
use placement_rust_proto::ledare::rows::{
    Again, At, Capacitors, Declarations, DeclaredFrame, DeclaredRow, Gaps, Instances, PlaceRequest,
    Placed, StatedGap, Subcell, Taps, Transistors, Turn, Value, declared_row, place_result,
    stated_gap, value,
};
use statements_rust_proto::ledare::{Statement, Statements, statement};
use tech::Tech;

const PDKS: &[&str] = &["GF180MCUD", "SKY130A"];

// A unit's cell: 2 um square, p's pin over its top, q's over its bottom.
const UNIT_P: Rect = Rect {
    x0: 200,
    y0: 1_400,
    x1: 1_800,
    y1: 1_800,
};
const UNIT_Q: Rect = Rect {
    x0: 200,
    y0: 200,
    x1: 1_800,
    y1: 600,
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
    let pdk = Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK");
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

fn exact_gap(nm: i64) -> StatedGap {
    StatedGap {
        gap: Some(stated_gap::Gap::Nm(nm)),
        ..Default::default()
    }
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

fn shape_msg(layer: &str, r: Rect, net: &str, source: ShapeSource) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(r),
        net: net.into(),
        source: EnumValue::from(source),
        ..Default::default()
    }
}

fn pin_msg(net: &str, layer: &str, r: Rect, scope: &str) -> Pin {
    Pin {
        net: net.into(),
        layer: layer.into(),
        rect: rect_msg(r),
        scope: scope.into(),
        ..Default::default()
    }
}

fn port_msg(name: &str, dir: port::Direction, role: port::Role, edge: port::Edge) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        edge: EnumValue::from(edge),
        ..Default::default()
    }
}

fn inout_no_connect(name: &str) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(port::Role::SIGNAL),
        ..Default::default()
    }
}

fn part_msg(
    name: &str,
    devices: &[&str],
    instances: &[&str],
    subcells: &[&str],
    ports: &[&str],
) -> Part {
    Part {
        name: name.into(),
        devices: devices.iter().map(|s| (*s).into()).collect(),
        instances: instances.iter().map(|s| (*s).into()).collect(),
        subcells: subcells.iter().map(|s| (*s).into()).collect(),
        ports: ports.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}

fn unwrap_ok(res: Result<(), Refusal>, ctx: &str) {
    if let Err(err) = res {
        panic!("{ctx}: failure={:?} class={:?}", err.failure, err.class);
    }
}

fn temp_rows_file(tag: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let path = dir.join(format!(
        "draw_subcells_{tag}_{}.rows.binpb",
        std::process::id()
    ));
    std::fs::write(&path, bytes).expect("write rows file");
    path
}

fn said_of(block: &str) -> Said<'_> {
    Said {
        block,
        name: "subcells.stk",
        path: OsStr::new("subcells.stk"),
        script: false,
    }
}

fn step_problems<'a>(checked: &'a Checked, name: &str) -> &'a [String] {
    checked
        .steps
        .iter()
        .find(|(s, _)| *s == name)
        .unwrap_or_else(|| {
            panic!(
                "expected finish step {name:?} to run; ran {:?}",
                checked.steps.iter().map(|(s, _)| *s).collect::<Vec<_>>()
            )
        })
        .1
        .as_slice()
}

fn written_file<'a>(checked: &'a Checked, flag: &str) -> &'a [u8] {
    checked
        .written
        .as_ref()
        .expect("written files")
        .files
        .iter()
        .find(|(f, _)| *f == flag)
        .unwrap_or_else(|| panic!("missing written file {flag}"))
        .1
        .as_slice()
}

fn instances_row(
    name: &str,
    left: &[&str],
    mirrored: &[&str],
    turned: &[(&str, i64)],
) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::new(Instances {
            name: str_value(name),
            left: left.iter().map(|s| (*s).into()).collect(),
            mirrored: mirrored.iter().map(|s| (*s).into()).collect(),
            turned: turned
                .iter()
                .map(|(instance, degrees)| Turn {
                    instance: (*instance).into(),
                    degrees: *degrees,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitors_row(name: &str, device: &str, contacts: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
            name: str_value(name),
            names: vec![device.into()],
            contacts: str_value(contacts),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn transistors_row(name: &str, left: &[&str], sd: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: left.iter().map(|s| (*s).into()).collect(),
            sd: str_value(sd),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn taps_row(name: &str, net: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: name.into(),
            net: net.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn frame_decls(rows: Vec<DeclaredRow>, gaps: Vec<StatedGap>) -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows,
            gaps,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn place_inputs(mut inputs: Inputs, tag: &str) -> (Drawing, Inputs, PlaceRequest, Placed) {
    let block = inputs.package.top.clone();
    let given = rows_placing::Inputs {
        block: &block,
        parameters: &inputs.parameters,
        package: &inputs.package,
        tech: &inputs.tech,
        declarations: &inputs.declarations,
        statements: &inputs.statements,
        part: inputs.part.as_ref(),
        form: rows_placing::Form::Diagram,
    };
    let read = rows_placing::read(&given).expect("read declarations");
    let module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module");
    let carried = draw_rows::row_cells::carried(
        &read.declarations,
        module,
        inputs.bindings.as_ref(),
        &mut inputs.children,
        &inputs.subcells,
        &inputs.tech.pdk().name,
    )
    .expect("carried cells");
    let placement = rows_placing::place(&given, read, carried).expect("place rows");
    let rows_bytes = placement
        .placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    let rows_path = temp_rows_file(tag, &rows_bytes);
    let drawing =
        draw_rows::placed(&block, rows_path.as_os_str(), &mut inputs).expect("draw_rows::placed");
    (drawing, inputs, placement.request, placement.placed)
}

fn placed_rows_of(drawing: &Drawing) -> Placed {
    drawing
        .rows
        .native
        .as_ref()
        .expect("native rows")
        .placed()
        .expect("placed bytes")
        .expect("decode Placed")
}

fn rows_pin(rows: &Rows, name: &str) -> Shape {
    rows.pins
        .iter()
        .rev()
        .find(|p| p.name == name)
        .and_then(|p| p.shape.as_option())
        .unwrap_or_else(|| panic!("missing rows pin {name}"))
        .clone()
}

fn rows_contact<'a>(rows: &'a Rows, name: &str) -> &'a Contact {
    rows.rows
        .iter()
        .flat_map(|r| r.contacts.iter().chain(r.rail.as_option()))
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("missing rows contact {name}"))
}

fn placement_of<'a>(drawing: &'a Drawing, name: &str) -> &'a Placement {
    let found: Vec<&Placement> = drawing
        .cell
        .placements
        .iter()
        .filter(|p| p.name == name)
        .collect();
    assert_eq!(found.len(), 1, "expected one placement named {name}");
    found[0]
}

fn library_bbox(lib: &Library) -> Rect {
    let tree = Tree::read(lib.encode_to_vec()).expect("decode tree");
    draw_finishing::cells::bounds(&tree, 0)
        .expect("bounds")
        .expect("non-empty cell")
}

fn finish_ok(drawing: &mut Drawing, inputs: &mut Inputs) -> Checked {
    let (res, failure) = checked(drawing, inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(
        res.refusal.is_none(),
        "unexpected refusal: {:?}\nsteps: {:?}",
        res.refusal,
        res.steps
    );
    assert_eq!(res.terminal, "freeze");
    res
}

fn library_of(checked: &Checked) -> Library {
    Library::decode_from_slice(written_file(checked, "--cells")).expect("decode --cells library")
}

fn add_block_shape(drawing: &mut Drawing, layer: &str, rect: Rect, net: &str) {
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::BLOCK));
}

fn add_pin(drawing: &mut Drawing, net: &str, layer: &str, rect: Rect) {
    drawing.cell.pins.push(pin_msg(net, layer, rect, ""));
}

fn pin_contacts(drawing: &mut Drawing, rows: &Rows, contacts: &[(&str, &str)]) {
    for &(contact, net) in contacts {
        let pin = rows_pin(rows, contact);
        let r = rect_of(pin.rect.as_option());
        add_block_shape(drawing, &pin.layer, r, net);
        add_pin(drawing, net, &pin.layer, r);
    }
}

fn top_module(inputs: &Inputs) -> &Module {
    inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module")
}

fn add_generated_shape(drawing: &mut Drawing, layer: &str, rect: Rect, net: &str) {
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::GENERATED));
}

fn state_on(drawing: &mut Drawing, inputs: &Inputs, statements: Vec<Statement>) {
    let expanded = Expanded {
        statements,
        ..Default::default()
    };
    unwrap_ok(state_of(drawing, inputs, &expanded), "state_of");
}

fn least_enclosures_stmt(nets: &[&str], layers: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::LeastEnclosures(Box::new(
            RelaxationStatement {
                nets: nets.iter().map(|s| (*s).into()).collect(),
                layers: layers.iter().map(|s| (*s).into()).collect(),
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn no_end_pads_stmt(nets: &[&str], layers: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
            nets: nets.iter().map(|s| (*s).into()).collect(),
            layers: layers.iter().map(|s| (*s).into()).collect(),
            why: why.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn least_spaces_stmt(nets: &[&str], layers: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::LeastSpaces(Box::new(
            RelaxationStatement {
                nets: nets.iter().map(|s| (*s).into()).collect(),
                layers: layers.iter().map(|s| (*s).into()).collect(),
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

// --- _Chain fixture ----------------------------------------------------------

#[derive(Clone)]
struct ChainConfig<'a> {
    pdk_env: &'a str,
    areas: bool,
    edged: bool,
    passed: bool,
    doubled: bool,
    extra_p_rect: Option<Rect>,
    extra_q_rect: Option<Rect>,
    unit_p_scope: &'a str,
}

impl<'a> ChainConfig<'a> {
    fn new(pdk_env: &'a str) -> Self {
        Self {
            pdk_env,
            areas: false,
            edged: false,
            passed: false,
            doubled: false,
            extra_p_rect: None,
            extra_q_rect: None,
            unit_p_scope: "",
        }
    }
}

struct ChainFixture {
    tech: Tech,
    unit_mod: Module,
    unit_lib: Library,
    unit_bytes: Vec<u8>,
    chain_mod: Module,
    part: Part,
    passed: bool,
    doubled: bool,
}

impl ChainFixture {
    fn new(cfg: &ChainConfig<'_>) -> Self {
        let tech = tech_of(cfg.pdk_env);
        let core = tech
            .pdk()
            .device_classes
            .iter()
            .find(|c| c.name == "core")
            .expect("core class");
        let nmos = core.nmos.as_option().expect("core nmos");
        let unit_mod = Module {
            name: "unit".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg(
                    "p",
                    port::Direction::OUTPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "q",
                    port::Direction::OUTPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["p".into(), "q".into()],
                devices: vec![Device {
                    name: "MN".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "p".into(),
                        g: "p".into(),
                        s: "q".into(),
                        b: "q".into(),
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
        let mut geom = cell_rust_proto::ledare::Geometry::default();
        for (net, r, scope) in [("p", UNIT_P, cfg.unit_p_scope), ("q", UNIT_Q, "")] {
            geom.shapes
                .push(shape_msg("m2", r, net, ShapeSource::BLOCK));
            geom.pins.push(pin_msg(net, "m2", r, scope));
        }
        if let Some(extra_p) = cfg.extra_p_rect {
            geom.shapes
                .push(shape_msg("m2", extra_p, "p", ShapeSource::BLOCK));
        }
        if let Some(extra_q) = cfg.extra_q_rect {
            geom.shapes
                .push(shape_msg("m2", extra_q, "q", ShapeSource::BLOCK));
        }
        if cfg.areas {
            let layer = tech
                .pdk()
                .layout
                .as_option()
                .and_then(|l| l.stated_fill_exclusions.first())
                .expect("stated fill exclusion layer");
            geom.shapes.push(shape_msg(
                layer,
                Rect::new(0, 0, 2_000, 2_000),
                "",
                ShapeSource::BLOCK,
            ));
        }
        let unit_lib = Library {
            pdk: tech.pdk().name.clone(),
            top: "unit".into(),
            cells: vec![Cell {
                name: "unit".into(),
                body: Some(cell::Body::Geometry(Box::new(geom))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let unit_bytes = unit_lib.encode_to_vec();
        let a_edge = if cfg.edged {
            port::Edge::TOP
        } else {
            port::Edge::EDGE_UNSPECIFIED
        };
        let chain_mod = Module {
            name: "chain".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("a", port::Direction::OUTPUT, port::Role::SIGNAL, a_edge),
                port_msg(
                    "mid",
                    port::Direction::OUTPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "b",
                    port::Direction::OUTPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".into(), "b".into(), "mid".into()],
                instances: vec![
                    Instance {
                        name: "X1".into(),
                        module: "unit".into(),
                        connections: vec![
                            Connection {
                                port: "p".into(),
                                net: "a".into(),
                                ..Default::default()
                            },
                            Connection {
                                port: "q".into(),
                                net: "mid".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".into(),
                        module: "unit".into(),
                        connections: vec![
                            Connection {
                                port: "p".into(),
                                net: "mid".into(),
                                ..Default::default()
                            },
                            Connection {
                                port: "q".into(),
                                net: "b".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let part = part_msg("first", &[], &["X1"], &[], &["a", "mid"]);
        Self {
            tech,
            unit_mod,
            unit_lib,
            unit_bytes,
            chain_mod,
            part,
            passed: cfg.passed,
            doubled: cfg.doubled,
        }
    }

    fn package(&self) -> Package {
        Package {
            top: "chain".into(),
            modules: vec![self.chain_mod.clone(), self.unit_mod.clone()],
            ..Default::default()
        }
    }

    fn children(&self) -> Children {
        Children::new([Child::new(
            self.unit_lib.clone(),
            self.unit_bytes.clone(),
            "//test:unit".to_string(),
        )])
    }

    fn inputs(
        &self,
        declarations: Declarations,
        part: Option<Part>,
        subcells: Vec<Subcell>,
    ) -> Inputs {
        Inputs {
            source: Source::Diagram(PathBuf::from("subcells.stk")),
            part,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: Tech::new(self.tech.pdk().clone()).expect("clone tech"),
            package: self.package(),
            children: self.children(),
            bindings: None,
            subcells,
            declarations,
            statements: Statements::default(),
        }
    }

    fn subcell_drawing(&self, extra: Option<Rect>, pinned: bool, tag: &str) -> (Drawing, Inputs) {
        let decls = frame_decls(vec![instances_row("one", &["X1"], &[], &[])], Vec::new());
        let inputs = self.inputs(decls, Some(self.part.clone()), Vec::new());
        let (mut drawing, inputs, _, placed) = place_inputs(inputs, tag);
        let rows = placed.rows.as_option().expect("rows");
        if self.passed {
            let expanded = Expanded {
                passed: vec![
                    PassedPin {
                        port: "a".into(),
                        contacts: vec!["one.X1.p".into()],
                        ..Default::default()
                    },
                    PassedPin {
                        port: "mid".into(),
                        contacts: vec!["one.X1.q".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            unwrap_ok(
                applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
                "pass pins",
            );
            if self.doubled {
                let pin = rows_pin(rows, "one.X1.p");
                add_pin(&mut drawing, "a", &pin.layer, rect_of(pin.rect.as_option()));
            }
        } else {
            pin_contacts(
                &mut drawing,
                rows,
                &[("one.X1.p", "a"), ("one.X1.q", "mid")],
            );
        }
        if let Some(rect) = extra {
            add_block_shape(&mut drawing, "m2", rect, "a");
            if pinned {
                add_pin(&mut drawing, "a", "m2", rect);
            }
        }
        (drawing, inputs)
    }

    fn subcell(&self, cut: Option<Rect>, tag: &str) -> (Subcell, Checked, Drawing) {
        let (mut drawing, mut inputs) = self.subcell_drawing(None, false, tag);
        if let Some(c) = cut {
            add_block_shape(&mut drawing, "via1", c, "a");
            add_block_shape(&mut drawing, "m1", c.grown(100, 100).expect("grow"), "a");
        }
        let res = finish_ok(&mut drawing, &mut inputs);
        let lib = library_of(&res);
        let sub = Subcell {
            part: MessageField::some(self.part.clone()),
            cells: MessageField::some(lib),
            ..Default::default()
        };
        (sub, res, drawing)
    }

    fn placer(
        &self,
        cut: Option<Rect>,
        tag: &str,
    ) -> (Drawing, Inputs, PlaceRequest, Placed, Subcell) {
        let (sub, _, _) = self.subcell(cut, &format!("{tag}_sub"));
        let decls = frame_decls(
            vec![
                instances_row("sub", &["first"], &[], &[]),
                instances_row("stages", &["X2"], &[], &[]),
            ],
            Vec::new(),
        );
        let inputs = self.inputs(decls, None, vec![sub.clone()]);
        let (drawing, inputs, req, placed) = place_inputs(inputs, &format!("{tag}_top"));
        (drawing, inputs, req, placed, sub)
    }

    fn join(&self, drawing: &mut Drawing, join_mid: bool) {
        let placed = placed_rows_of(drawing);
        let rows = placed.rows.as_option().expect("rows");
        pin_contacts(
            drawing,
            rows,
            &[
                ("sub.first.a", "a"),
                ("stages.X2.p", "mid"),
                ("stages.X2.q", "b"),
            ],
        );
        if join_mid {
            let upper = rect_of(rows_pin(rows, "sub.first.mid").rect.as_option());
            let lower = rect_of(rows_pin(rows, "stages.X2.p").rect.as_option());
            let x0 = upper.x0.max(lower.x0);
            let x1 = upper.x1.min(lower.x1);
            add_block_shape(drawing, "m2", Rect::new(x0, lower.y0, x1, upper.y1), "mid");
        }
    }
}

// --- SubcellTest (21 tests) --------------------------------------------------

#[test]
fn a_row_of_cells_holds_a_subcell_through_finish() {
    for &pdk_env in PDKS {
        let mut cfg = ChainConfig::new(pdk_env);
        cfg.areas = true;
        let chain = ChainFixture::new(&cfg);
        let (mut drawing, mut inputs, _, _, sub) = chain.placer(None, &format!("holds_{pdk_env}"));

        // State exclude_fill("first", "X2") through production `applied::said`.
        let expanded = Expanded {
            fill_exclusions: vec![FillExclusion {
                members: vec!["first".into(), "X2".into()],
                why: "the units' areas".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        unwrap_ok(
            applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
            "exclude_fill",
        );
        chain.join(&mut drawing, true);

        let sub_lib = sub.cells.as_option().expect("subcell library");
        assert_eq!(sub_lib.top, "chain/first");
        let sub_tree = Tree::read(sub_lib.encode_to_vec()).expect("read subcell tree");
        let sub_geom = sub_tree.geometry(0);
        assert!(sub_geom.subcell, "{pdk_env}: subcell flag set");
        let sub_box = library_bbox(sub_lib);

        let first_t = transform_of(placement_of(&drawing, "first"));
        let x2_t = transform_of(placement_of(&drawing, "X2"));
        let x1_in_sub = sub_geom
            .placements
            .iter()
            .find(|p| p.name == "X1")
            .expect("X1 in first");
        let unit_box = library_bbox(&chain.unit_lib);
        let x1_box = transform_of(x1_in_sub).then(&first_t).rect(&unit_box);
        let x2_box = x2_t.rect(&unit_box);
        assert_eq!(x1_box, first_t.rect(&sub_box), "{pdk_env}");

        let res = finish_ok(&mut drawing, &mut inputs);
        assert_eq!(step_problems(&res, "excluded_areas"), &[] as &[String]);

        // Flattened: X1 and X2 placed directly, subcell scope recorded, subcell removed.
        let mut inst_names: Vec<&str> = drawing
            .cell
            .placements
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        inst_names.sort_unstable();
        assert_eq!(inst_names, vec!["X1", "X2"], "{pdk_env}");
        let x1_after = transform_of(placement_of(&drawing, "X1")).rect(&unit_box);
        assert_eq!(x1_after, x1_box, "{pdk_env}");

        let mut pin_nets: Vec<&str> = drawing.cell.pins.iter().map(|p| p.net.as_str()).collect();
        pin_nets.sort_unstable();
        assert_eq!(pin_nets, vec!["a", "b", "mid"], "{pdk_env}");

        assert_eq!(drawing.cell.subcells.len(), 1, "{pdk_env}");
        let scope = &drawing.cell.subcells[0];
        assert_eq!(scope.path, "first", "{pdk_env}");
        assert_eq!(rect_of(scope.r#box.as_option()), sub_box, "{pdk_env}");

        // Written files: all 6 block outputs, library holds only chain + unit (no chain/first).
        let flags: Vec<&str> = res
            .written
            .as_ref()
            .expect("written")
            .files
            .iter()
            .map(|(f, _)| *f)
            .collect();
        assert_eq!(
            flags,
            vec![
                "--gds",
                "--cells",
                "--drawing",
                "--drawing-bindings",
                "--drawn-circuit",
                "--circuit"
            ],
            "{pdk_env}"
        );
        let lib = library_of(&res);
        let mut cell_names: Vec<&str> = lib.cells.iter().map(|c| c.name.as_str()).collect();
        cell_names.sort_unstable();
        assert_eq!(cell_names, vec!["chain", "unit"], "{pdk_env}");

        // Flattened shapes are on the block's own nets, none prefixed with first/ (and `finish_ok`'s
        // `connectivity` passed over the production flattened cell).
        assert_eq!(step_problems(&res, "connectivity"), &[] as &[String]);
        let nets: BTreeSet<&str> = drawing
            .cell
            .shapes
            .iter()
            .map(|s| s.net.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        assert_eq!(nets, BTreeSet::from(["a", "b", "mid"]), "{pdk_env}");

        // Exclusion over X1 and X2: on gf180mcuD draws the bounding box on fill_exclusion and
        // stated_fill_exclusions; on sky130A draws no exclusion areas on any layer.
        let rules = inputs.tech.pdk().layout.as_option().expect("layout rules");
        if pdk_env == "GF180MCUD" {
            let expected_area = vec![Rect::new(-1_000, 0, 1_000, 4_000)];
            assert_eq!(
                expected_area[0],
                Rect::bounding([x1_box, x2_box]).expect("bounding")
            );
            for layer in std::iter::once(&rules.fill_exclusion).chain(&rules.stated_fill_exclusions)
            {
                let drawn: Vec<Rect> = drawing
                    .cell
                    .shapes
                    .iter()
                    .filter(|s| &s.layer == layer)
                    .map(|s| rect_of(s.rect.as_option()))
                    .collect();
                assert_eq!(drawn, expected_area, "{pdk_env}: layer {layer}");
            }
        } else {
            assert!(rules.fill_exclusion.is_empty(), "{pdk_env}");
            assert!(!rules.stated_fill_exclusions.is_empty(), "{pdk_env}");
            let drawn: Vec<(&str, Rect)> = drawing
                .cell
                .shapes
                .iter()
                .filter(|s| rules.stated_fill_exclusions.contains(&s.layer))
                .map(|s| (s.layer.as_str(), rect_of(s.rect.as_option())))
                .collect();
            assert_eq!(drawn, Vec::<(&str, Rect)>::new(), "{pdk_env}");
        }
    }
}

#[test]
fn a_subcell_inside_a_subcell_is_held_and_flattened_level_by_level() {
    for &pdk_env in PDKS {
        let chain = ChainFixture::new(&ChainConfig::new(pdk_env));
        let (first_sub, _, _) = chain.subcell(None, &format!("nested_first_{pdk_env}"));

        let outer_part = part_msg("outer", &[], &["X1", "X2"], &["first"], &["a", "b", "mid"]);
        let outer_decls = frame_decls(
            vec![
                instances_row("sub", &["first"], &[], &[]),
                instances_row("stages", &["X2"], &[], &[]),
            ],
            Vec::new(),
        );
        let outer_inputs = chain.inputs(outer_decls, Some(outer_part.clone()), vec![first_sub]);
        let (mut outer_drawing, mut outer_inputs, _, _) =
            place_inputs(outer_inputs, &format!("nested_outer_{pdk_env}"));
        chain.join(&mut outer_drawing, true);
        let inner_t = transform_of(placement_of(&outer_drawing, "first"));
        let outer_res = finish_ok(&mut outer_drawing, &mut outer_inputs);

        let mut held_insts: Vec<&str> = outer_drawing
            .cell
            .placements
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        held_insts.sort_unstable();
        assert_eq!(held_insts, vec!["X1", "X2"], "{pdk_env}");
        let held_scopes: Vec<&str> = outer_drawing
            .cell
            .subcells
            .iter()
            .map(|s| s.path.as_str())
            .collect();
        assert_eq!(held_scopes, vec!["first"], "{pdk_env}");
        let s0 = &outer_drawing.cell.subcells[0];
        assert_eq!(
            Transform {
                x: s0.x,
                y: s0.y,
                rotation: s0.rotation,
                mirror: s0.mirror,
            },
            inner_t,
            "{pdk_env}"
        );
        let x1_in_outer = transform_of(placement_of(&outer_drawing, "X1"));

        let outer_lib = library_of(&outer_res);
        assert_eq!(outer_lib.top, "chain/outer");
        let outer_sub = Subcell {
            part: MessageField::some(outer_part),
            cells: MessageField::some(outer_lib),
            ..Default::default()
        };

        let top_decls = frame_decls(vec![instances_row("top", &["outer"], &[], &[])], Vec::new());
        let top_inputs = chain.inputs(top_decls, None, vec![outer_sub]);
        let (mut top_drawing, mut top_inputs, _, top_placed) =
            place_inputs(top_inputs, &format!("nested_top_{pdk_env}"));
        pin_contacts(
            &mut top_drawing,
            top_placed.rows.as_option().expect("rows"),
            &[
                ("top.outer.a", "a"),
                ("top.outer.mid", "mid"),
                ("top.outer.b", "b"),
            ],
        );
        let placed_t = transform_of(placement_of(&top_drawing, "outer"));

        // `finish_ok`'s `connectivity` runs before `flatten` over production `flattened(false)`:
        // passing proves `outer` is transparent on `a`, `mid`, `b` before flattening.
        let top_res = finish_ok(&mut top_drawing, &mut top_inputs);
        assert_eq!(step_problems(&top_res, "connectivity"), &[] as &[String]);
        let flat_nets: BTreeSet<&str> = top_drawing
            .cell
            .shapes
            .iter()
            .map(|s| s.net.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        assert_eq!(flat_nets, BTreeSet::from(["a", "b", "mid"]), "{pdk_env}");
        let mut top_insts: Vec<&str> = top_drawing
            .cell
            .placements
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        top_insts.sort_unstable();
        assert_eq!(top_insts, vec!["X1", "X2"], "{pdk_env}");
        assert_eq!(
            transform_of(placement_of(&top_drawing, "X1")),
            x1_in_outer.then(&placed_t),
            "{pdk_env}"
        );

        let scopes: BTreeMap<&str, Transform> = top_drawing
            .cell
            .subcells
            .iter()
            .map(|s| {
                (
                    s.path.as_str(),
                    Transform {
                        x: s.x,
                        y: s.y,
                        rotation: s.rotation,
                        mirror: s.mirror,
                    },
                )
            })
            .collect();
        let scope_paths: Vec<&str> = scopes.keys().copied().collect();
        assert_eq!(scope_paths, vec!["outer", "outer/first"], "{pdk_env}");
        assert_eq!(scopes["outer/first"], inner_t.then(&placed_t), "{pdk_env}");

        let non_empty_scopes: BTreeSet<&str> = top_drawing
            .cell
            .shapes
            .iter()
            .map(|s| s.scope.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(
            non_empty_scopes,
            BTreeSet::from(["outer", "outer/first"]),
            "{pdk_env}"
        );

        let top_lib = library_of(&top_res);
        let mut cell_names: Vec<&str> = top_lib.cells.iter().map(|c| c.name.as_str()).collect();
        cell_names.sort_unstable();
        assert_eq!(cell_names, vec!["chain", "unit"], "{pdk_env}");

        let mut pin_nets: Vec<&str> = top_drawing
            .cell
            .pins
            .iter()
            .map(|p| p.net.as_str())
            .collect();
        pin_nets.sort_unstable();
        assert_eq!(pin_nets, vec!["a", "b", "mid"], "{pdk_env}");
    }
}

#[test]
fn a_nested_subcells_blocks_stand_where_the_assembled_cell_has_them_for_finish() {
    // `finish` reads the blocks of a quarter-turned subcell where the cell
    // assembled with it has them: probes of diffusion, whose fill a
    // parent's shape may not stand over, at the corners of each block's
    // fill region are found over it, and probes just outside it aren't. A
    // parent's metal stands over a block's fill, which gives way to it
    // (proposals/done/fill_under_parents.md, step 2), so the probes are of the
    // fill that the extraction leaves out.
    struct NestedCase {
        pdk_env: &'static str,
        diff_edge_nm: i64,
        x1_box: Rect,
        x2_box: Rect,
    }
    let cases = [
        NestedCase {
            pdk_env: "GF180MCUD",
            diff_edge_nm: 4_000,
            x1_box: Rect::new(-16_000, 2_000, 2_000, 16_000),
            x2_box: Rect::new(2_000, 0, 16_000, 18_000),
        },
        NestedCase {
            pdk_env: "SKY130A",
            diff_edge_nm: 5,
            x1_box: Rect::new(-16_000, 2_000, 2_000, 16_000),
            x2_box: Rect::new(2_000, 0, 16_000, 18_000),
        },
    ];
    for NestedCase {
        pdk_env,
        diff_edge_nm,
        x1_box: expected_x1,
        x2_box: expected_x2,
    } in cases
    {
        let mut cfg = ChainConfig::new(pdk_env);
        // 18 x 14 um asymmetric unit: wider than twice GF180MCUD's 6 um m3 fill ring on both
        // axes so production `blocks_fill` (`Finishing::assembled`) exposes all four edges of
        // X1 and X2 inside the quarter-turned subcell `outer`, while 90-degree turns swap width
        // and height.
        cfg.extra_p_rect = Some(Rect::new(200, 1_400, 1_800, 14_200));
        cfg.extra_q_rect = Some(Rect::new(200, 200, 18_200, 600));
        let chain = ChainFixture::new(&cfg);
        let asym_unit_box = Rect::new(200, 200, 18_200, 14_200);
        assert_eq!(library_bbox(&chain.unit_lib), asym_unit_box);
        let actual_diff_edge = chain
            .tech
            .pdk()
            .verification
            .as_option()
            .and_then(|v| v.fill.as_option())
            .and_then(|f| f.layers.iter().find(|l| l.layer == "diff"))
            .expect("diff fill layer")
            .edge_nm;
        assert_eq!(actual_diff_edge, diff_edge_nm, "{pdk_env}");

        // X1 turned 90 in `first`.
        let first_part = part_msg("first", &[], &["X1"], &[], &["a", "mid"]);
        let first_decls = frame_decls(
            vec![instances_row("one", &["X1"], &[], &[("X1", 90)])],
            Vec::new(),
        );
        let first_inputs = chain.inputs(first_decls, Some(first_part.clone()), Vec::new());
        let (mut first_drawing, mut first_inputs, _, first_placed) =
            place_inputs(first_inputs, &format!("asym_first_{pdk_env}"));
        pin_contacts(
            &mut first_drawing,
            first_placed.rows.as_option().expect("rows"),
            &[("one.X1.p", "a"), ("one.X1.q", "mid")],
        );
        let first_res = finish_ok(&mut first_drawing, &mut first_inputs);
        let first_sub = Subcell {
            part: MessageField::some(first_part),
            cells: MessageField::some(library_of(&first_res)),
            ..Default::default()
        };

        // `first` mirrored + turned 180 in `outer`, above X2.
        let outer_part = part_msg("outer", &[], &["X1", "X2"], &["first"], &["a", "b", "mid"]);
        let outer_decls = frame_decls(
            vec![
                instances_row("sub", &["first"], &["first"], &[("first", 180)]),
                instances_row("stages", &["X2"], &[], &[]),
            ],
            Vec::new(),
        );
        let outer_inputs = chain.inputs(outer_decls, Some(outer_part.clone()), vec![first_sub]);
        let (mut outer_drawing, mut outer_inputs, _, outer_placed) =
            place_inputs(outer_inputs, &format!("asym_outer_{pdk_env}"));
        pin_contacts(
            &mut outer_drawing,
            outer_placed.rows.as_option().expect("rows"),
            &[
                ("sub.first.a", "a"),
                ("sub.first.mid", "mid"),
                ("stages.X2.p", "mid"),
                ("stages.X2.q", "b"),
            ],
        );
        let outer_res = finish_ok(&mut outer_drawing, &mut outer_inputs);
        let outer_lib = library_of(&outer_res);
        let outer_tree = Tree::read(outer_lib.encode_to_vec()).expect("read outer tree");
        let x1_placements: Vec<&Placement> = outer_tree
            .geometry(0)
            .placements
            .iter()
            .filter(|p| p.name == "X1")
            .collect();
        assert_eq!(x1_placements.len(), 1, "{pdk_env}");
        assert!(x1_placements[0].mirror, "{pdk_env}");
        assert_eq!(x1_placements[0].rotation % 180, 90, "{pdk_env}");
        let outer_sub = Subcell {
            part: MessageField::some(outer_part),
            cells: MessageField::some(outer_lib),
            ..Default::default()
        };

        // `outer` mirrored + turned 90 in the block's row `top`.
        let make_top = |suffix: &str| {
            let top_decls = frame_decls(
                vec![instances_row(
                    "top",
                    &["outer"],
                    &["outer"],
                    &[("outer", 90)],
                )],
                Vec::new(),
            );
            let top_inputs = chain.inputs(top_decls, None, vec![outer_sub.clone()]);
            place_inputs(top_inputs, &format!("asym_top_{pdk_env}_{suffix}"))
        };
        let (mut probe_drawing, mut probe_inputs, _, top_placed) = make_top("probe");

        let rows = top_placed.rows.as_option().expect("rows");
        let row_top = rows
            .objects
            .iter()
            .find(|o| o.name == "row.top")
            .expect("row.top object");
        // The row's bound gives the subcell's cell, whose box holds both
        // blocks.
        let [outer] = row_top.cells.as_slice() else {
            panic!("{pdk_env}: {:?}", row_top.cells);
        };
        assert_eq!(outer.instance, "outer", "{pdk_env}");
        let outer_box = rect_of(outer.rect.as_option());
        for b in [expected_x1, expected_x2] {
            assert!(outer_box.contains(&b), "{pdk_env}: {outer_box} {b}");
        }

        // Probe production `Finishing::assembled()` via `blocks_fill`: 2 inside-corner probes and
        // 4 outside-edge probes (5 nm each) around each literal inner box (`expected.grown(-ring)`)
        // pin all 4 edges of X1 and X2 as assembled by finishing (catching opaque quarter-turned
        // subcells and wrong transforms).
        let mut probe_problems: Vec<String> = Vec::new();
        for (b, name) in [(expected_x2, "X2"), (expected_x1, "X1")] {
            let inner = b
                .grown(-diff_edge_nm, -diff_edge_nm)
                .expect("inner fill box");
            for probe in [
                Rect::new(inner.x0, inner.y0, inner.x0 + 5, inner.y0 + 5),
                Rect::new(inner.x1 - 5, inner.y1 - 5, inner.x1, inner.y1),
            ] {
                probe_problems.push(format!(
                    "diff at {probe} is over {name} (unit), whose own fill is on diff, which \
                     gives way to a parent's metal only on the metals that blocks route on: \
                     route over a block on those"
                ));
            }
        }
        for b in [expected_x1, expected_x2] {
            let inner = b
                .grown(-diff_edge_nm, -diff_edge_nm)
                .expect("inner fill box");
            let (cx, cy) = (inner.cx(), inner.cy());
            for probe in [
                Rect::new(inner.x0, inner.y0, inner.x0 + 5, inner.y0 + 5),
                Rect::new(inner.x1 - 5, inner.y1 - 5, inner.x1, inner.y1),
                Rect::new(inner.x0 - 5, cy, inner.x0, cy + 5),
                Rect::new(inner.x1, cy, inner.x1 + 5, cy + 5),
                Rect::new(cx, inner.y0 - 5, cx + 5, inner.y0),
                Rect::new(cx, inner.y1, cx + 5, inner.y1 + 5),
            ] {
                add_block_shape(&mut probe_drawing, "diff", probe, "a");
            }
        }
        let (probe_res, probe_failure) = checked(&mut probe_drawing, &mut probe_inputs);
        assert!(probe_failure.is_none(), "{pdk_env}: {probe_failure:?}");
        assert!(probe_res.refusal.is_some(), "{pdk_env}");
        assert_eq!(
            step_problems(&probe_res, "blocks_fill"),
            probe_problems,
            "{pdk_env}"
        );

        // Also compare against production flattening (`finish_ok`) on a clean drawing.
        let (mut finish_drawing, mut finish_inputs, _, finish_placed) = make_top("finish");
        let frows = finish_placed.rows.as_option().expect("rows");
        pin_contacts(
            &mut finish_drawing,
            frows,
            &[
                ("top.outer.a", "a"),
                ("top.outer.mid.0", "mid"),
                ("top.outer.mid.1", "mid"),
                ("top.outer.b", "b"),
            ],
        );
        // Connect the two `mid` pins through m1 (no m1 shapes inside `unit`) so
        // `finish_ok` passes connectivity and runs production `flatten`.
        let m0 = rect_of(rows_pin(frows, "top.outer.mid.0").rect.as_option());
        let m1 = rect_of(rows_pin(frows, "top.outer.mid.1").rect.as_option());
        for pt in [(m0.cx(), m0.cy()), (m1.cx(), m1.cy())] {
            for shape in via(
                &chain.tech,
                "m1",
                "m2",
                pt.0,
                pt.1,
                "mid",
                &Stack::default(),
            )
            .expect("via1")
            {
                add_block_shape(&mut finish_drawing, &shape.layer, shape.rect, &shape.net);
            }
        }
        let w_half = chain.tech.width("m1").expect("m1 width") + 100;
        add_block_shape(
            &mut finish_drawing,
            "m1",
            Rect::new(
                m0.cx() - w_half,
                m0.cy().min(m1.cy()) - w_half,
                m0.cx() + w_half,
                m0.cy().max(m1.cy()) + w_half,
            ),
            "mid",
        );
        add_block_shape(
            &mut finish_drawing,
            "m1",
            Rect::new(
                m0.cx().min(m1.cx()) - w_half,
                m1.cy() - w_half,
                m0.cx().max(m1.cx()) + w_half,
                m1.cy() + w_half,
            ),
            "mid",
        );
        finish_ok(&mut finish_drawing, &mut finish_inputs);
        assert_eq!(
            transform_of(placement_of(&finish_drawing, "X1")).rect(&asym_unit_box),
            expected_x1,
            "{pdk_env}"
        );
        assert_eq!(
            transform_of(placement_of(&finish_drawing, "X2")).rect(&asym_unit_box),
            expected_x2,
            "{pdk_env}"
        );
    }
}

#[test]
fn the_rows_placed_again_place_the_subcell_again() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (mut drawing, mut inputs, req, placed, _) = chain.placer(None, "again");
    let rows = placed.rows.as_option().expect("rows");
    let upper = &rows.rows[0];
    let lower = &rows.rows[1];
    let gap = rect_of(upper.envelope.as_option()).y0 - rect_of(lower.envelope.as_option()).y1;
    let before = transform_of(placement_of(&drawing, "first"));

    let mut again_req = req;
    again_req.again = MessageField::some(Again {
        at: MessageField::some(At {
            frames: vec![Gaps {
                nm: vec![gap + 2_000],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    let moved = match rows::messages::place(&again_req).result {
        Some(place_result::Result::Placed(p)) => *p,
        other => panic!("expected Placed on widened gap, got {other:?}"),
    };
    let moved_upper_offset = moved.rows.as_option().expect("moved rows").rows[0].offset;
    let module = top_module(&inputs).clone();
    applied::placed_again(&mut drawing, &inputs.tech, &module, moved).expect("placed_again");

    let after = transform_of(placement_of(&drawing, "first"));
    assert_eq!(after.y - before.y, 2_000);
    assert_eq!(after.y - before.y, moved_upper_offset - upper.offset);
    chain.join(&mut drawing, true);
    finish_ok(&mut drawing, &mut inputs);
}

#[test]
fn a_join_that_the_block_misses_fails_at_the_block() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (mut drawing, mut inputs, _, placed, _) = chain.placer(None, "missed_join");
    chain.join(&mut drawing, false);
    let pin = rows_pin(placed.rows.as_option().expect("rows"), "sub.first.mid");
    let pin_r = rect_of(pin.rect.as_option());
    add_block_shape(&mut drawing, &pin.layer, pin_r, "mid");
    add_pin(&mut drawing, "mid", &pin.layer, pin_r);

    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "connectivity"),
        &[
            "mid is in 2 unconnected pieces, e.g. at m2 (-0.8, 1.2)-(0.8, 1.6) um; m2 (-0.8, \
             1.88)-(0.8, 2.28) um"
        ]
    );
}

#[test]
fn a_piece_of_a_port_that_reaches_no_pin_fails_in_the_subcell() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (mut drawing, mut inputs) = chain.subcell_drawing(
        Some(Rect::new(3_000, 1_400, 4_000, 1_800)),
        false,
        "unpinned_piece",
    );
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "connectivity"),
        &[
            "a is in 2 unconnected pieces, e.g. at m2 (-0.8, 1.2)-(0.8, 1.6) um; m2 (3, 1.4)-(4, \
             1.8) um",
            "a piece of net a floats: m2 (3, 1.4)-(4, 1.8) um reaches no gate, diffusion, tap, \
             resistor head, capacitor plate or pin",
        ]
    );
}

#[test]
fn pieces_of_a_port_each_pinned_pass_in_the_subcell() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (mut drawing, mut inputs) = chain.subcell_drawing(
        Some(Rect::new(3_000, 1_400, 4_000, 1_800)),
        true,
        "pinned_pieces",
    );
    finish_ok(&mut drawing, &mut inputs);
    let mut nets: Vec<&str> = drawing.cell.pins.iter().map(|p| p.net.as_str()).collect();
    nets.sort_unstable();
    assert_eq!(nets, vec!["a", "a", "mid"]);
}

#[test]
fn a_subcells_drawing_places_what_its_part_owns_alone() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let decls = frame_decls(
        vec![instances_row("one", &["X1", "X2"], &[], &[])],
        Vec::new(),
    );
    let inputs = chain.inputs(decls, Some(chain.part.clone()), Vec::new());
    let (mut drawing, mut inputs, _, _) = place_inputs(inputs, "unowned_inst");
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "instances_placed"),
        &["instance X2 is placed, but the part of the subcell chain/first doesn't own it"]
    );
}

#[test]
fn an_instance_placed_by_the_block_and_by_a_subcell_is_refused() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (mut drawing, mut inputs, _, _, _) = chain.placer(None, "placed_twice");
    chain.join(&mut drawing, true);
    let x2 = placement_of(&drawing, "X2").clone();
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: x2.cell,
        ..Default::default()
    });
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "instances_placed"),
        &["instance X1 is placed both by the cell and by the subcell first, whose part owns it"]
    );
}

#[test]
fn no_file_holds_a_subcells_drawing_or_its_cell() {
    let chain = ChainFixture::new(&ChainConfig::new("SKY130A"));
    let (sub, sub_res, sub_drawing) = chain.subcell(None, "no_file_sub");
    assert!(sub_drawing.cell.subcell);
    let sub_flags: Vec<&str> = sub_res
        .written
        .as_ref()
        .expect("subcell written")
        .files
        .iter()
        .map(|(f, _)| *f)
        .collect();
    assert_eq!(
        sub_flags,
        vec!["--cells", "--drawing", "--drawing-bindings"]
    );

    let sub_lib_bytes = written_file(&sub_res, "--cells");
    let sub_tree = Tree::read(sub_lib_bytes.to_vec()).expect("read subcell tree");
    assert_eq!(sub_tree.name(0), "chain/first");
    assert!(
        sub_tree.geometry(0).subcell,
        "reloaded Library carries subcell mark"
    );

    // GDS writer refuses a subcell's own drawing library.
    let gds_read = cell_gds::read(sub_lib_bytes).expect("read library for gds");
    match cell_gds::write(&gds_read, &chain.tech, cell_gds::FRACTURED) {
        Err(cell_gds::Refusal::Value(words)) => assert_eq!(
            words,
            "chain/first: the subcell's cell chain/first, a cut of its block, which no GDS holds: \
             its placer flattens it"
        ),
        other => panic!("expected cell_gds::Refusal::Value, got {other:?}"),
    }

    // Subcell's own golden Drawing is written and non-empty.
    let sub_golden = GoldenDrawing::decode_from_slice(written_file(&sub_res, "--drawing"))
        .expect("decode subcell drawing");
    assert_eq!(
        sub_golden
            .cells
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["chain/first", "unit"]
    );

    // Finished block writes all 5 files, with no subcell left in its Library.
    let decls = frame_decls(
        vec![
            instances_row("sub", &["first"], &[], &[]),
            instances_row("stages", &["X2"], &[], &[]),
        ],
        Vec::new(),
    );
    let inputs = chain.inputs(decls, None, vec![sub]);
    let (mut top_drawing, mut top_inputs, _, _) = place_inputs(inputs, "no_file_top");
    chain.join(&mut top_drawing, true);

    // Before finish flattens `first`, GDS writer also refuses the placer's own library.
    let mut unflattened_cells = vec![Cell {
        name: "chain".into(),
        body: Some(cell::Body::Geometry(Box::new(top_drawing.cell.clone()))),
        ..Default::default()
    }];
    unflattened_cells.extend(sub_tree.library().cells.iter().cloned());
    let unflattened_lib = Library {
        pdk: chain.tech.pdk().name.clone(),
        top: "chain".into(),
        cells: unflattened_cells,
        ..Default::default()
    };
    let unflattened_read = cell_gds::read(&unflattened_lib.encode_to_vec()).expect("read unflat");
    match cell_gds::write(&unflattened_read, &chain.tech, cell_gds::FRACTURED) {
        Err(cell_gds::Refusal::Value(words)) => assert_eq!(
            words,
            "chain: the subcell's cell chain/first, a cut of its block, which no GDS holds: its \
             placer flattens it"
        ),
        other => panic!("expected cell_gds::Refusal::Value on unflattened parent, got {other:?}"),
    }

    let top_res = finish_ok(&mut top_drawing, &mut top_inputs);
    let top_flags: Vec<&str> = top_res
        .written
        .as_ref()
        .expect("top written")
        .files
        .iter()
        .map(|(f, _)| *f)
        .collect();
    assert_eq!(
        top_flags,
        vec![
            "--gds",
            "--cells",
            "--drawing",
            "--drawing-bindings",
            "--drawn-circuit",
            "--circuit"
        ]
    );
    let top_lib = library_of(&top_res);
    assert!(
        top_lib.cells.iter().all(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => !g.subcell,
            _ => true,
        }),
        "finished block library must hold no subcell"
    );
    let top_golden = GoldenDrawing::decode_from_slice(written_file(&top_res, "--drawing"))
        .expect("decode top drawing");
    assert_eq!(
        top_golden
            .cells
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["chain", "unit"]
    );
}

#[test]
fn the_drawing_keeps_the_ports_of_its_part_as_given() {
    // Declare a top edge on port `a` so clearing both `circuit.edges` and port-level `edge` on
    // the subcell's cut is non-vacuous.
    let mut cfg = ChainConfig::new("SKY130A");
    cfg.edged = true;
    let chain = ChainFixture::new(&cfg);
    let decls = frame_decls(vec![instances_row("one", &["X1"], &[], &[])], Vec::new());
    let inputs = chain.inputs(decls, Some(chain.part.clone()), Vec::new());
    let (mut drawing, inputs, _, placed) = place_inputs(inputs, "part_ports");

    // Lowering's first request carries only the part's ports, with cut=true, empty edges, and
    // cleared port-level edge fields.
    let snap = snapshot_of(&drawing, &inputs, &placed, &placed).expect("snapshot");
    let req = request::first(&snap, &Graph::default());
    let circuit = req.circuit.as_option().expect("circuit");
    assert!(circuit.cut);
    assert!(circuit.edges.is_empty());
    let req_ports: Vec<(&str, Option<port::Edge>)> = circuit
        .module
        .as_option()
        .expect("module")
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.edge.as_known()))
        .collect();
    assert_eq!(
        req_ports,
        vec![
            ("a", Some(port::Edge::EDGE_UNSPECIFIED)),
            ("mid", Some(port::Edge::EDGE_UNSPECIFIED)),
        ]
    );

    // Independent root baseline: without `part`, `request::first` keeps both `circuit.edges` and
    // port `a`'s top edge.
    let root_decls = frame_decls(
        vec![
            instances_row("one", &["X1"], &[], &[]),
            instances_row("two", &["X2"], &[], &[]),
        ],
        Vec::new(),
    );
    let root_inputs = chain.inputs(root_decls, None, Vec::new());
    let (root_drawing, root_inputs, _, root_placed) = place_inputs(root_inputs, "root_ports");
    let root_snap =
        snapshot_of(&root_drawing, &root_inputs, &root_placed, &root_placed).expect("root snap");
    let root_req = request::first(&root_snap, &Graph::default());
    let root_circuit = root_req.circuit.as_option().expect("root circuit");
    assert!(!root_circuit.cut);
    let root_edges: Vec<(&str, Option<port::Edge>)> = root_circuit
        .edges
        .iter()
        .map(|e| (e.port.as_str(), e.edge.as_known()))
        .collect();
    assert_eq!(root_edges, vec![("a", Some(port::Edge::TOP))]);
    let root_ports: Vec<(&str, Option<port::Edge>)> = root_circuit
        .module
        .as_option()
        .expect("root module")
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.edge.as_known()))
        .collect();
    assert_eq!(
        root_ports,
        vec![
            ("a", Some(port::Edge::TOP)),
            ("mid", Some(port::Edge::EDGE_UNSPECIFIED)),
            ("b", Some(port::Edge::EDGE_UNSPECIFIED)),
        ]
    );

    // Attempting to pass a pin onto a non-part port ("b") is refused whole.
    let bad = Expanded {
        passed: vec![PassedPin {
            port: "b".into(),
            contacts: vec!["one.X1.p".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    match applied::said(&mut drawing, &inputs, &bad, &said_of("chain")) {
        Err(Refusal {
            failure: Failure::Refused(words),
            class: "",
            ..
        }) => assert_eq!(words, "chain has no port 'b'"),
        Err(other) => panic!("expected Failure::Refused, got {:?}", other.failure),
        Ok(()) => panic!("expected refusal for non-part port b"),
    }
}

/// Builds a block with an open 280x280 m4 `stub` child (`X0` on net `s`) so even tests that draw
/// bare m1/via1 shapes place their rows through production `draw_rows::placed` and state through
/// production `draw_lowering::state_of`.
fn stub_block(top: &str, ports: &[&str], tech: &Tech) -> (Package, Vec<u8>) {
    let stub_mod = Module {
        name: "stub".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![inout_no_connect("s")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["s".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    // m4's least area, 0.1444 um^2, as DRC holds the stub's pin to it.
    let stub_rect = Rect::new(0, 0, 280, 520);
    let mut geom = cell_rust_proto::ledare::Geometry::default();
    geom.shapes
        .push(shape_msg("m4", stub_rect, "s", ShapeSource::BLOCK));
    geom.pins.push(pin_msg("s", "m4", stub_rect, ""));
    let stub_lib = Library {
        pdk: tech.pdk().name.clone(),
        top: "stub".into(),
        cells: vec![Cell {
            name: "stub".into(),
            body: Some(cell::Body::Geometry(Box::new(geom))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut mod_ports: Vec<Port> = ports.iter().map(|p| inout_no_connect(p)).collect();
    mod_ports.push(inout_no_connect("s"));
    let mut nets: Vec<String> = ports.iter().map(|p| (*p).into()).collect();
    nets.push("s".into());
    let pkg = Package {
        top: top.into(),
        modules: vec![
            stub_mod,
            Module {
                name: top.into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: mod_ports,
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets,
                    instances: vec![Instance {
                        name: "X0".into(),
                        module: "stub".into(),
                        connections: vec![Connection {
                            port: "s".into(),
                            net: "s".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    (pkg, stub_lib.encode_to_vec())
}

fn stub_children(stub_bytes: &[u8]) -> Children {
    let lib = Library::decode_from_slice(stub_bytes).expect("decode stub library");
    Children::new([Child::new(
        lib,
        stub_bytes.to_vec(),
        "//test:stub".to_string(),
    )])
}

#[test]
fn the_cells_finishing_takes_a_subcells_cuts_as_foreign() {
    // Both G13 passes (`Reading::Enclosures` with `least_enclosures`, and `Reading::EndPads` with
    // `no_end_pads`) treat a subcell's GENERATED cut as foreign while waiving an identical own
    // GENERATED cut in the same parent cell.
    let tech = tech_of("GF180MCUD");
    let (pkg, stub_bytes) = stub_block("rail_on_a_cut", &["p"], &tech);
    let part = part_msg("first", &[], &["X0"], &[], &["p", "s"]);
    let stub_row = || frame_decls(vec![instances_row("u", &["X0"], &[], &[])], Vec::new());

    // --- Pass 1 (`Reading::Enclosures`): subcell cut vs own cut under `least_enclosures` ---
    let sub1_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: Vec::new(),
        declarations: stub_row(),
        statements: Statements::default(),
    };
    let (mut sub1_drawing, mut sub1_inputs, _, sub1_placed) =
        place_inputs(sub1_inputs, "foreign_enc_sub");
    pin_contacts(
        &mut sub1_drawing,
        sub1_placed.rows.as_option().expect("rows"),
        &[("u.X0.s", "s")],
    );
    // 260 x 260 GENERATED via1 cut + m1 pad (60 nm left/right end-enclosure < 70 nm GF180MCU
    // relaxed end-enclosure, waived inside `first`) + m2 pad in `first`.
    add_generated_shape(
        &mut sub1_drawing,
        "via1",
        Rect::new(-130, 10, 130, 270),
        "p",
    );
    add_block_shape(&mut sub1_drawing, "m1", Rect::new(-190, 0, 190, 280), "p");
    add_block_shape(&mut sub1_drawing, "m2", Rect::new(-200, -60, 200, 340), "p");
    add_pin(&mut sub1_drawing, "p", "m2", Rect::new(-200, -60, 200, 340));
    state_on(
        &mut sub1_drawing,
        &sub1_inputs,
        vec![least_enclosures_stmt(&["p"], &["m1"], "in subcell")],
    );
    let sub1_res = finish_ok(&mut sub1_drawing, &mut sub1_inputs);
    let sub1 = Subcell {
        part: MessageField::some(part.clone()),
        cells: MessageField::some(library_of(&sub1_res)),
        ..Default::default()
    };

    let top1_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: vec![sub1],
        declarations: frame_decls(vec![instances_row("sub", &["first"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut top1_drawing, mut top1_inputs, _, top1_placed) =
        place_inputs(top1_inputs, "foreign_enc_top");
    pin_contacts(
        &mut top1_drawing,
        top1_placed.rows.as_option().expect("rows"),
        &[("sub.first.s", "s")],
    );
    let at1 = transform_of(placement_of(&top1_drawing, "first"));
    let foreign_cut1 = at1.rect(&Rect::new(-130, 10, 130, 270));
    assert_eq!(foreign_cut1, Rect::new(-130, 70, 130, 330));
    let own_cut1 = Rect::new(2_870, 70, 3_130, 330);
    // Keep ample cell margin around both cuts so only `least_enclosures` decides whether Pass 1
    // widens m1 around each cut.
    add_block_shape(
        &mut top1_drawing,
        "res_mk",
        Rect::new(-3_000, -2_000, 6_000, 3_000),
        "",
    );
    // Parent lands identical 280 nm tall m1 stubs ending 60 nm past the right edge (< 70 nm
    // GF180MCU relaxed end enclosure) of BOTH `foreign_cut1` and `own_cut1`, joined below.
    add_block_shape(
        &mut top1_drawing,
        "m1",
        Rect::new(-1_000, 60, 190, 340),
        "p",
    );
    add_block_shape(
        &mut top1_drawing,
        "m1",
        Rect::new(2_000, 60, 3_190, 340),
        "p",
    );
    add_block_shape(
        &mut top1_drawing,
        "m1",
        Rect::new(-1_000, -1_000, -500, 60),
        "p",
    );
    add_block_shape(
        &mut top1_drawing,
        "m1",
        Rect::new(2_000, -1_000, 2_500, 60),
        "p",
    );
    add_block_shape(
        &mut top1_drawing,
        "m1",
        Rect::new(-1_000, -1_000, 2_500, -500),
        "p",
    );
    add_pin(
        &mut top1_drawing,
        "p",
        "m1",
        Rect::new(-1_000, -1_000, -500, -500),
    );
    add_generated_shape(&mut top1_drawing, "via1", own_cut1, "p");
    add_block_shape(
        &mut top1_drawing,
        "m2",
        Rect::new(2_800, 0, 3_200, 400),
        "p",
    );
    state_on(
        &mut top1_drawing,
        &top1_inputs,
        vec![least_enclosures_stmt(&["p"], &["m1"], "parent tight")],
    );
    let (res1, fail1, passes1) = checked_pad_passes(&mut top1_drawing, &mut top1_inputs);
    assert!(fail1.is_none(), "unexpected failure: {fail1:?}");
    assert!(
        res1.refusal.is_none(),
        "unexpected refusal: {:?}",
        res1.refusal
    );
    assert_eq!(res1.terminal, "freeze");
    assert_eq!(step_problems(&res1, "relax"), &[] as &[String]);
    // Both G13 `end_pads` passes (`Reading::Enclosures` and `Reading::EndPads`) receive
    // `foreign_cut1` with scope "first" and `own_cut1` with scope "", in both `cuts` and
    // `obstacles`, while parent obstacles carry scope "".
    assert_eq!(passes1.len(), 2);
    for (idx, pass) in passes1.iter().enumerate() {
        let pass_cuts: Vec<(&str, Rect, &str)> = pass
            .cuts
            .iter()
            .map(|c| (c.layer.as_str(), c.rect, c.scope.as_str()))
            .collect();
        assert_eq!(
            pass_cuts,
            vec![("via1", own_cut1, ""), ("via1", foreign_cut1, "first")],
            "pass1[{idx}] cuts"
        );
        let foreign_obs: Vec<(&str, &str)> = pass
            .obstacles
            .iter()
            .filter(|s| s.rect == foreign_cut1)
            .map(|s| (s.layer.as_str(), s.scope.as_str()))
            .collect();
        assert_eq!(
            foreign_obs,
            vec![("via1", "first")],
            "pass1[{idx}] foreign obstacle"
        );
        let own_obs: Vec<(&str, &str)> = pass
            .obstacles
            .iter()
            .filter(|s| s.rect == own_cut1)
            .map(|s| (s.layer.as_str(), s.scope.as_str()))
            .collect();
        assert_eq!(own_obs, vec![("via1", "")], "pass1[{idx}] own obstacle");
        assert!(
            pass.obstacles
                .iter()
                .any(|s| s.layer == "m1" && s.scope.is_empty()),
            "pass1[{idx}] must include parent-scoped m1 obstacles"
        );
    }
    // Pass 1 widens `foreign_cut1`'s m1 enclosure (right end-enclosure pad) and waives `own_cut1`
    // under `parent tight`.
    let m1_strips: Vec<Rect> = top1_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m1" && s.relaxed_strip)
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    let enc_findings: Vec<_> = top1_drawing
        .cell
        .g13_lines
        .iter()
        .filter(|l| {
            l.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_ENCLOSURE)
        })
        .map(|l| {
            let s = l.line.as_option().expect("enc line");
            (
                s.layer.as_str(),
                rect_of(s.rect.as_option()),
                s.scope.as_str(),
                l.explanation.as_known(),
                l.why.as_str(),
            )
        })
        .collect();
    assert_eq!(m1_strips, vec![Rect::new(-200, 60, 200, 340)]);
    assert_eq!(
        enc_findings,
        vec![
            (
                "m1",
                own_cut1,
                "",
                Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_STATED),
                "parent tight"
            ),
            (
                "m1",
                foreign_cut1,
                "first",
                Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_STATED),
                "in subcell"
            ),
        ]
    );

    // --- Pass 2 (`Reading::EndPads`): subcell 2-cut via vs own 2-cut via under `no_end_pads` ---
    let sub2_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: Vec::new(),
        declarations: stub_row(),
        statements: Statements::default(),
    };
    let (mut sub2_drawing, mut sub2_inputs, _, sub2_placed) =
        place_inputs(sub2_inputs, "foreign_pad_sub");
    pin_contacts(
        &mut sub2_drawing,
        sub2_placed.rows.as_option().expect("rows"),
        &[("u.X0.s", "s")],
    );
    add_two_cut_via(&mut sub2_drawing, &tech, "p", 0, 190);
    let m2_pad = sub2_drawing
        .cell
        .shapes
        .iter()
        .find(|s| s.layer == "m2")
        .map(|s| rect_of(s.rect.as_option()))
        .expect("sub2 m2 pad");
    add_pin(&mut sub2_drawing, "p", "m2", m2_pad);
    let sub2_res = finish_ok(&mut sub2_drawing, &mut sub2_inputs);
    let sub2 = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(library_of(&sub2_res)),
        ..Default::default()
    };

    let top2_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg,
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: vec![sub2],
        declarations: frame_decls(vec![instances_row("sub", &["first"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut top2_drawing, mut top2_inputs, _, top2_placed) =
        place_inputs(top2_inputs, "foreign_pad_top");
    pin_contacts(
        &mut top2_drawing,
        top2_placed.rows.as_option().expect("rows"),
        &[("sub.first.s", "s")],
    );
    // Place own 2-cut via 3 um above the subcell's 2-cut via, with identical 500 nm m1 rails
    // joined on the left.
    add_two_cut_via(&mut top2_drawing, &tech, "p", 0, 3_190);
    add_block_shape(
        &mut top2_drawing,
        "res_mk",
        Rect::new(-4_000, -4_000, 4_000, 7_000),
        "",
    );
    add_block_shape(
        &mut top2_drawing,
        "m1",
        Rect::new(-2_700, -60, 300, 440),
        "p",
    );
    add_block_shape(
        &mut top2_drawing,
        "m1",
        Rect::new(-2_700, 2_940, 300, 3_440),
        "p",
    );
    add_block_shape(
        &mut top2_drawing,
        "m1",
        Rect::new(-2_700, -60, -2_200, 3_440),
        "p",
    );
    add_pin(
        &mut top2_drawing,
        "p",
        "m1",
        Rect::new(-2_700, -60, -2_200, 440),
    );
    state_on(
        &mut top2_drawing,
        &top2_inputs,
        vec![no_end_pads_stmt(&["p"], &["m1"], "parent short")],
    );
    let (res2, fail2, passes2) = checked_pad_passes(&mut top2_drawing, &mut top2_inputs);
    assert!(fail2.is_none(), "unexpected failure: {fail2:?}");
    assert!(
        res2.refusal.is_none(),
        "unexpected refusal: {:?}",
        res2.refusal
    );
    assert_eq!(res2.terminal, "freeze");
    assert_eq!(step_problems(&res2, "relax"), &[] as &[String]);
    assert_eq!(passes2.len(), 2);
    let own_cuts2 = [
        Rect::new(-390, 3_060, -130, 3_320),
        Rect::new(130, 3_060, 390, 3_320),
    ];
    let foreign_cuts2 = [Rect::new(-390, 60, -130, 320), Rect::new(130, 60, 390, 320)];
    for (idx, pass) in passes2.iter().enumerate() {
        let pass_cuts: Vec<(&str, Rect, &str)> = pass
            .cuts
            .iter()
            .map(|c| (c.layer.as_str(), c.rect, c.scope.as_str()))
            .collect();
        assert_eq!(
            pass_cuts,
            vec![
                ("via1", own_cuts2[0], ""),
                ("via1", own_cuts2[1], ""),
                ("via1", foreign_cuts2[0], "first"),
                ("via1", foreign_cuts2[1], "first"),
            ],
            "pass2[{idx}] cuts"
        );
        for cut in foreign_cuts2 {
            let obs: Vec<(&str, &str)> = pass
                .obstacles
                .iter()
                .filter(|s| s.rect == cut)
                .map(|s| (s.layer.as_str(), s.scope.as_str()))
                .collect();
            assert_eq!(
                obs,
                vec![("via1", "first")],
                "pass2[{idx}] foreign obs {cut}"
            );
        }
        for cut in own_cuts2 {
            let obs: Vec<(&str, &str)> = pass
                .obstacles
                .iter()
                .filter(|s| s.rect == cut)
                .map(|s| (s.layer.as_str(), s.scope.as_str()))
                .collect();
            assert_eq!(obs, vec![("via1", "")], "pass2[{idx}] own obs {cut}");
        }
        assert!(
            pass.obstacles
                .iter()
                .any(|s| s.layer == "m1" && s.scope.is_empty()),
            "pass2[{idx}] must include parent-scoped m1 obstacles"
        );
    }
    let pad_outcomes: Vec<(Rect, Option<EndPadStatus>, &str, &str)> = top2_drawing
        .cell
        .end_pad_outcomes
        .iter()
        .filter(|o| o.metal == "m1" && o.scope.is_empty())
        .map(|o| {
            (
                rect_of(o.cut.as_option().and_then(|c| c.rect.as_option())),
                o.status.as_known(),
                o.why.as_str(),
                o.along.as_str(),
            )
        })
        .collect();
    assert_eq!(
        pad_outcomes,
        vec![
            (
                Rect::new(130, 60, 390, 320),
                Some(EndPadStatus::END_PAD_DRAWN),
                "",
                "x",
            ),
            (
                Rect::new(130, 3_060, 390, 3_320),
                Some(EndPadStatus::END_PAD_STATED_NO_END_PADS),
                "parent short",
                "x",
            ),
        ]
    );
}

fn add_two_cut_via(drawing: &mut Drawing, tech: &Tech, net: &str, x: i64, y: i64) {
    let regions = row_regions(tech, "m1", "m2", 2, "x", &Around::default()).expect("row_regions");
    let stack = Stack {
        regions,
        ..Default::default()
    };
    for shape in via(tech, "m1", "m2", x, y, net, &stack).expect("via") {
        drawing.cell.shapes.push(shape_msg(
            &shape.layer,
            shape.rect,
            &shape.net,
            ShapeSource::GENERATED,
        ));
    }
}

#[test]
fn the_cells_finishing_pads_a_subcells_cut_its_statement_covers_not() {
    let tech = tech_of("GF180MCUD");
    let (pkg, stub_bytes) = stub_block("rail_on_a_cut", &["p"], &tech);
    let part = part_msg("first", &[], &["X0"], &[], &["p", "s"]);
    let stub_row = || frame_decls(vec![instances_row("u", &["X0"], &[], &[])], Vec::new());

    // Draw subcell `first` with a 2-cut via1 on p through production row placement + finish.
    let sub_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: Vec::new(),
        declarations: stub_row(),
        statements: Statements::default(),
    };
    let (mut sub_drawing, mut sub_inputs, _, sub_placed) =
        place_inputs(sub_inputs, "pad_foreign_sub");
    pin_contacts(
        &mut sub_drawing,
        sub_placed.rows.as_option().expect("rows"),
        &[("u.X0.s", "s")],
    );
    add_two_cut_via(&mut sub_drawing, &tech, "p", 0, 190);
    let m2_pads: Vec<Rect> = sub_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m2")
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    assert_eq!(m2_pads.len(), 1);
    add_pin(&mut sub_drawing, "p", "m2", m2_pads[0]);
    let sub_res = finish_ok(&mut sub_drawing, &mut sub_inputs);
    let sub_cuts: Vec<Rect> = sub_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "via1")
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    let sub = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(library_of(&sub_res)),
        ..Default::default()
    };

    // Parent places `first`, lands an m1 rail on its cuts, and states no_end_pads("p", layers="m1").
    let decls = frame_decls(vec![instances_row("sub", &["first"], &[], &[])], Vec::new());
    let top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: vec![sub],
        declarations: decls,
        statements: Statements::default(),
    };
    let (mut top_drawing, mut top_inputs, _, top_placed) =
        place_inputs(top_inputs, "pad_foreign_cut");
    pin_contacts(
        &mut top_drawing,
        top_placed.rows.as_option().expect("rows"),
        &[("sub.first.s", "s")],
    );
    let at = transform_of(placement_of(&top_drawing, "first"));
    let cuts: Vec<Rect> = sub_cuts.iter().map(|r| at.rect(r)).collect();
    let cuts_box = Rect::bounding(cuts.iter().copied()).expect("cuts bbox");
    let (x, y) = (cuts_box.cx(), cuts_box.cy());
    add_block_shape(
        &mut top_drawing,
        "res_mk",
        Rect::new(x - 4_000, y - 4_000, x + 4_000, y + 4_000),
        "",
    );
    add_block_shape(
        &mut top_drawing,
        "m1",
        Rect::new(x - 2_700, y - 250, x + 300, y + 250),
        "p",
    );
    add_pin(
        &mut top_drawing,
        "p",
        "m1",
        Rect::new(x - 2_700, y - 250, x - 2_200, y + 250),
    );
    state_on(
        &mut top_drawing,
        &top_inputs,
        vec![no_end_pads_stmt(&["p"], &["m1"], "measured load")],
    );
    finish_ok(&mut top_drawing, &mut top_inputs);

    let theirs: Vec<(Rect, Option<EndPadStatus>, &str, &str, &str)> = top_drawing
        .cell
        .end_pad_outcomes
        .iter()
        .filter(|o| {
            o.metal == "m1"
                && o.cut
                    .as_option()
                    .is_some_and(|c| cuts.contains(&rect_of(c.rect.as_option())))
        })
        .map(|o| {
            (
                rect_of(o.cut.as_option().and_then(|c| c.rect.as_option())),
                o.status.as_known(),
                o.why.as_str(),
                o.along.as_str(),
                o.scope.as_str(),
            )
        })
        .collect();
    assert_eq!(
        theirs,
        vec![
            (
                Rect::new(130, 60, 390, 320),
                Some(EndPadStatus::END_PAD_DRAWN),
                "",
                "x",
                "",
            ),
            (
                Rect::new(-390, 60, -130, 320),
                Some(EndPadStatus::END_PAD_BLOCKED),
                "cell boundary",
                "x",
                "first",
            ),
        ]
    );

    // Independent baseline: the exact same 2-cut via + m1 rail drawn directly by the parent (no
    // subcell) IS covered by no_end_pads("p", layers="m1", why="measured load") -> not drawn.
    let own_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg,
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: Vec::new(),
        declarations: stub_row(),
        statements: Statements::default(),
    };
    let (mut own_drawing, mut own_inputs, _, own_placed) = place_inputs(own_inputs, "pad_own_cut");
    pin_contacts(
        &mut own_drawing,
        own_placed.rows.as_option().expect("rows"),
        &[("u.X0.s", "s")],
    );
    add_two_cut_via(&mut own_drawing, &tech, "p", 0, 190);
    let own_cuts: Vec<Rect> = own_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "via1")
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    let own_box = Rect::bounding(own_cuts.iter().copied()).expect("own cuts bbox");
    let (ox, oy) = (own_box.cx(), own_box.cy());
    add_block_shape(
        &mut own_drawing,
        "res_mk",
        Rect::new(ox - 4_000, oy - 4_000, ox + 4_000, oy + 4_000),
        "",
    );
    add_block_shape(
        &mut own_drawing,
        "m1",
        Rect::new(ox - 2_700, oy - 250, ox + 300, oy + 250),
        "p",
    );
    add_pin(
        &mut own_drawing,
        "p",
        "m1",
        Rect::new(ox - 2_700, oy - 250, ox - 2_200, oy + 250),
    );
    state_on(
        &mut own_drawing,
        &own_inputs,
        vec![no_end_pads_stmt(&["p"], &["m1"], "measured load")],
    );
    finish_ok(&mut own_drawing, &mut own_inputs);
    let own_outcomes: Vec<(Option<EndPadStatus>, &str)> = own_drawing
        .cell
        .end_pad_outcomes
        .iter()
        .filter(|o| {
            o.metal == "m1"
                && o.cut
                    .as_option()
                    .is_some_and(|c| own_cuts.contains(&rect_of(c.rect.as_option())))
        })
        .map(|o| (o.status.as_known(), o.why.as_str()))
        .collect();
    assert!(!own_outcomes.is_empty());
    assert!(
        own_outcomes.iter().all(|&(status, why)| status
            == Some(EndPadStatus::END_PAD_STATED_NO_END_PADS)
            && why == "measured load"),
        "expected parent statement to waive own cut: {own_outcomes:?}"
    );
}

#[test]
fn a_cut_that_two_drawings_draw_is_refused() {
    let chain = ChainFixture::new(&ChainConfig::new("GF180MCUD"));
    let at = Rect::new(600, 1_450, 860, 1_710);
    let (mut drawing, mut inputs, _, _, _) = chain.placer(Some(at), "coincident_cut");
    chain.join(&mut drawing, true);
    let placed_cut = transform_of(placement_of(&drawing, "first")).rect(&at);
    assert_eq!(placed_cut, Rect::new(520, 3_360, 780, 3_620));
    add_block_shape(&mut drawing, "via1", placed_cut, "a");

    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert_eq!(res.terminal, "coincident_cuts");
    assert_eq!(res.class, "");
    assert!(
        !res.steps.iter().any(|(s, _)| *s == "relax"),
        "relax must not run after coincident_cuts refusal: {:?}",
        res.steps
    );
    match failure {
        Some(Failure::Refused(words)) => assert_eq!(
            words,
            "chain: the cell's own and the subcell first's via1 cuts coincide at (0.52, \
             3.36)-(0.78, 3.62) um, one cut that each drawing would claim: draw it in one of \
             them, where the other lands its metal on it"
        ),
        other => panic!("expected Failure::Refused, got {other:?}"),
    }

    // Independent positive baseline: a cut beside `placed_cut` on a's m2 is the block's alone,
    // so `coincident_cuts` passes and `relax` runs.
    let (mut ok_drawing, mut ok_inputs, _, _, _) = chain.placer(Some(at), "non_coincident_cut");
    chain.join(&mut ok_drawing, true);
    let beside = Rect::new(
        placed_cut.x0 - 800,
        placed_cut.y0,
        placed_cut.x1 - 800,
        placed_cut.y1,
    );
    add_block_shape(&mut ok_drawing, "via1", beside, "a");
    add_block_shape(
        &mut ok_drawing,
        "m1",
        beside.grown(100, 100).expect("grow"),
        "a",
    );
    let ok_res = finish_ok(&mut ok_drawing, &mut ok_inputs);
    assert_eq!(step_problems(&ok_res, "coincident_cuts"), &[] as &[String]);
    assert!(ok_res.steps.iter().any(|(s, _)| *s == "relax"));
}

#[test]
fn a_pair_that_a_subcell_keeps_at_the_least_space_is_its_own() {
    let tech = tech_of("GF180MCUD");
    let (block, stub_bytes) = stub_block("close_pair", &["p", "q"], &tech);
    let part = part_msg("first", &[], &["X0"], &[], &["p", "q", "s"]);
    let sub_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: block.clone(),
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: Vec::new(),
        declarations: frame_decls(vec![instances_row("u", &["X0"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut sub_drawing, mut sub_inputs, _, sub_placed) =
        place_inputs(sub_inputs, "least_space_sub");
    pin_contacts(
        &mut sub_drawing,
        sub_placed.rows.as_option().expect("rows"),
        &[("u.X0.s", "s")],
    );
    for (net, x) in [("p", 0), ("q", 460)] {
        let r = Rect::new(x, 0, x + 230, 3_000);
        add_block_shape(&mut sub_drawing, "m1", r, net);
        add_pin(&mut sub_drawing, net, "m1", r);
    }
    state_on(
        &mut sub_drawing,
        &sub_inputs,
        vec![least_spaces_stmt(&["p", "q"], &["m1"], "pinned pins")],
    );
    let sub_res = finish_ok(&mut sub_drawing, &mut sub_inputs);
    let sub = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(library_of(&sub_res)),
        ..Default::default()
    };

    let decls = frame_decls(vec![instances_row("sub", &["first"], &[], &[])], Vec::new());
    let top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: block,
        bindings: None,
        children: stub_children(&stub_bytes),
        subcells: vec![sub],
        declarations: decls,
        statements: Statements::default(),
    };
    let (mut top_drawing, mut top_inputs, _, top_placed) =
        place_inputs(top_inputs, "least_space_pair");
    let rows = top_placed.rows.as_option().expect("rows");
    pin_contacts(&mut top_drawing, rows, &[("sub.first.s", "s")]);
    let p = rect_of(rows_pin(rows, "sub.first.p").rect.as_option());
    let q = rect_of(rows_pin(rows, "sub.first.q").rect.as_option());
    assert!(p.x1 < q.x0);
    for (net, r) in [
        ("p", Rect::new(p.x0 - 1_000, p.y0, p.x0, p.y1)),
        ("q", Rect::new(q.x1, q.y0, q.x1 + 1_000, q.y1)),
    ] {
        add_block_shape(&mut top_drawing, "m1", r, net);
        add_pin(&mut top_drawing, net, "m1", r);
    }
    finish_ok(&mut top_drawing, &mut top_inputs);

    let spaces: Vec<_> = top_drawing
        .cell
        .g13_lines
        .iter()
        .filter(|line| {
            line.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_SPACE)
        })
        .map(|line| {
            let s = line.line.as_option().expect("space shape");
            (
                s.layer.as_str(),
                s.net.as_str(),
                rect_of(s.rect.as_option()),
                s.scope.as_str(),
                line.explanation.as_known(),
                line.why.as_str(),
                line.target_width_nm,
                line.drawn_width_nm,
            )
        })
        .collect();
    assert_eq!(
        spaces,
        vec![(
            "m1",
            "p",
            Rect::new(-275, 0, -45, 3_000),
            "first",
            Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_STATED),
            "pinned pins",
            255,
            230,
        )]
    );
}

#[test]
fn a_passed_pin_is_the_placed_cells_metal() {
    let chain = ChainFixture::new(&ChainConfig::new("GF180MCUD"));
    let (mut drawing, inputs, _, placed, _) = chain.placer(None, "passed_pin");
    let rows = placed.rows.as_option().expect("rows");
    let pin = rows_pin(rows, "stages.X2.p");
    let pin_rect = rect_of(pin.rect.as_option());

    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "mid".into(),
            contacts: vec!["stages.X2.p".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
        "pass X2.p",
    );

    let copies: Vec<&Shape> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == pin.layer && rect_of(s.rect.as_option()) == pin_rect)
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        (
            copies[0].net.as_str(),
            copies[0].source.as_known(),
            copies[0].scope.as_str(),
        ),
        ("mid", Some(ShapeSource::GENERATED), "X2")
    );
    let pins: Vec<(&str, &str, Rect, &str)> = drawing
        .cell
        .pins
        .iter()
        .map(|p| {
            (
                p.net.as_str(),
                p.layer.as_str(),
                rect_of(p.rect.as_option()),
                p.scope.as_str(),
            )
        })
        .collect();
    assert_eq!(pins, vec![("mid", pin.layer.as_str(), pin_rect, "X2")]);
}

#[test]
fn a_pin_passed_on_keeps_the_drawing_that_drew_it() {
    let mut cfg = ChainConfig::new("GF180MCUD");
    cfg.passed = true;
    let chain = ChainFixture::new(&cfg);
    let (mut drawing, inputs, _, placed, _) = chain.placer(None, "passed_on");
    let rows = placed.rows.as_option().expect("rows");
    let contact = rows_contact(rows, "sub.first.a");
    assert_eq!(contact.scope, "X1");
    let pin = rows_pin(rows, "sub.first.a");
    let pin_rect = rect_of(pin.rect.as_option());

    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "a".into(),
            contacts: vec!["sub.first.a".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
        "pass sub.first.a",
    );

    let copies: Vec<&Shape> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == pin.layer && rect_of(s.rect.as_option()) == pin_rect)
        .collect();
    assert_eq!(copies.len(), 1);
    let passed_pins: Vec<&Pin> = drawing.cell.pins.iter().filter(|p| p.net == "a").collect();
    assert_eq!(passed_pins.len(), 1);
    assert_eq!(
        (
            copies[0].source.as_known(),
            copies[0].scope.as_str(),
            rect_of(passed_pins[0].rect.as_option()),
            passed_pins[0].scope.as_str(),
        ),
        (Some(ShapeSource::GENERATED), "X1", pin_rect, "X1")
    );
}

#[test]
fn coincident_pins_keep_their_own_drawings() {
    let mut cfg = ChainConfig::new("GF180MCUD");
    cfg.passed = true;
    cfg.doubled = true;
    let chain = ChainFixture::new(&cfg);
    let (mut drawing, inputs, _, placed, _) = chain.placer(None, "coincident_pins");
    let rows = placed.rows.as_option().expect("rows");
    let c0 = rows_contact(rows, "sub.first.a.0");
    let c1 = rows_contact(rows, "sub.first.a.1");
    let s0 = c0.shape.as_option().expect("c0 shape");
    let s1 = c1.shape.as_option().expect("c1 shape");
    assert_eq!(
        (
            s0.layer.as_str(),
            rect_of(s0.rect.as_option()),
            s0.net.as_str()
        ),
        (
            s1.layer.as_str(),
            rect_of(s1.rect.as_option()),
            s1.net.as_str()
        )
    );
    assert_eq!([c0.scope.as_str(), c1.scope.as_str()], ["X1", ""]);
    let pin_rect = rect_of(s0.rect.as_option());

    // Pass both in reverse order: first sub.first.a.1 (scope ""), then sub.first.a.0 (scope "X1").
    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "a".into(),
            contacts: vec!["sub.first.a.1".into(), "sub.first.a.0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
        "pass reversed",
    );

    let pin_scopes: Vec<&str> = drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "a")
        .map(|p| p.scope.as_str())
        .collect();
    assert_eq!(pin_scopes, vec!["first", "X1"]);
    let shape_scopes: Vec<&str> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == s0.layer && rect_of(s.rect.as_option()) == pin_rect)
        .map(|s| s.scope.as_str())
        .collect();
    assert_eq!(shape_scopes, vec!["first", "X1"]);
}

#[test]
fn a_pin_that_a_block_passed_is_of_its_drawing_within_it() {
    let mut cfg = ChainConfig::new("GF180MCUD");
    cfg.unit_p_scope = "first";
    let chain = ChainFixture::new(&cfg);
    let (mut drawing, inputs, _, placed, _) = chain.placer(None, "block_passed_pin");
    let rows = placed.rows.as_option().expect("rows");
    assert_eq!(rows_contact(rows, "stages.X2.p").scope, "first");
    let pin = rows_pin(rows, "stages.X2.p");
    let pin_rect = rect_of(pin.rect.as_option());

    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "mid".into(),
            contacts: vec!["stages.X2.p".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut drawing, &inputs, &expanded, &said_of("chain")),
        "pass X2.p",
    );

    let copies: Vec<&Shape> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == pin.layer && rect_of(s.rect.as_option()) == pin_rect)
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].scope, "X2/first");
    let pin_scopes: Vec<&str> = drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "mid")
        .map(|p| p.scope.as_str())
        .collect();
    assert_eq!(pin_scopes, vec!["X2/first"]);
}

#[test]
fn a_subcells_drawing_finishes_by_no_edges() {
    let mut cfg = ChainConfig::new("GF180MCUD");
    cfg.edged = true;
    let chain = ChainFixture::new(&cfg);
    let (mut drawing, mut inputs) = chain.subcell_drawing(None, false, "no_edges_sub");
    // Add a 400 nm tall BLOCK m3 pin pad on `a` flush with the top edge (y = 1.2..1.6 um, not
    // least-width) and a least-width vertical (280 nm < 310 nm G13 target) GENERATED m3 strip on
    // `a` stopping 80 nm below the top edge (y = 0.4..1.52 um, strictly inside the cell's box
    // when widened horizontally by +/-15 nm, yet inside the 155 nm top abutment margin), joined to
    // `a`'s m2 via a BLOCK via2 safely inside the top margin.
    let sub_pad = Rect::new(-800, 1_200, 800, 1_600);
    let sub_strip = Rect::new(-140, 400, 140, 1_520);
    add_block_shape(&mut drawing, "m3", sub_pad, "a");
    add_generated_shape(&mut drawing, "m3", sub_strip, "a");
    add_pin(&mut drawing, "a", "m3", sub_pad);
    add_block_shape(
        &mut drawing,
        "via2",
        Rect::new(-130, 1_200, 130, 1_460),
        "a",
    );
    drawing.own.abutting.insert(Edge::Top);

    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    let crowded_m2 = "m2 (-0.8, 1.2)-(0.8, 1.6) um, a is 0 um from the cell's top edge, where \
                      the cell abuts its neighbours (Layout.abut): it keeps 0.155 um, half its \
                      layer's spacing or what it needs beyond the half that a neighbour's shape \
                      keeps, unless the routing ends it at that edge as a pin or a rail, or it \
                      is the pin of a port that the schematic joins there";
    let crowded_m3_pad = "m3 (-0.8, 1.2)-(0.8, 1.6) um, a is 0 um from the cell's top edge, \
                          where the cell abuts its neighbours (Layout.abut): it keeps 0.155 um, \
                          half its layer's spacing or what it needs beyond the half that a \
                          neighbour's shape keeps, unless the routing ends it at that edge as a \
                          pin or a rail, or it is the pin of a port that the schematic joins there";
    let crowded_m3_strip = "m3 (-0.14, 0.4)-(0.14, 1.52) um, a is 0.08 um from the cell's top \
                            edge, where the cell abuts its neighbours (Layout.abut): it keeps \
                            0.155 um, half its layer's spacing or what it needs beyond the half \
                            that a neighbour's shape keeps, unless the routing ends it at that \
                            edge as a pin or a rail, or it is the pin of a port that the \
                            schematic joins there";
    assert_eq!(
        step_problems(&res, "abutment"),
        &[crowded_m2, crowded_m3_pad, crowded_m3_strip, crowded_m2]
    );
    // G13 `relax` ran before `abutment` and also received empty edges: widening `sub_strip` is
    // blocked by "no room: the margin at an abutting edge", with no relaxed m3 strip drawn.
    assert_eq!(step_problems(&res, "relax"), &[] as &[String]);
    let sub_g13_outcomes: Vec<(&str, Rect, &str)> = drawing
        .cell
        .g13_outcomes
        .iter()
        .map(|o| {
            let s = o.line.as_option().expect("g13 outcome line");
            (
                s.layer.as_str(),
                rect_of(s.rect.as_option()),
                o.reason.as_str(),
            )
        })
        .collect();
    assert_eq!(
        sub_g13_outcomes,
        vec![("m3", sub_strip, "no room: the margin at an abutting edge")]
    );
    assert!(
        !drawing
            .cell
            .shapes
            .iter()
            .any(|s| s.layer == "m3" && s.relaxed_strip),
        "subcell G13 must not widen m3 at the abutting top edge"
    );

    // Independent baseline: the same port `a` with edge=TOP on a root block (`part: None`)
    // abutting at "top" gives BOTH `abutment` and G13 `relax` port `a`'s top edge shapes, so
    // `abutment` passes and G13 widens the vertical m3 strip symmetrically instead of blocking it
    // at the abutting edge.
    let decls = frame_decls(
        vec![
            instances_row("one", &["X1"], &[], &[]),
            instances_row("two", &["X2"], &[], &[]),
        ],
        Vec::new(),
    );
    let root_inputs = chain.inputs(decls, None, Vec::new());
    let (mut root_drawing, mut root_inputs, _, root_placed) =
        place_inputs(root_inputs, "no_edges_root");
    let rows = root_placed.rows.as_option().expect("rows");
    pin_contacts(
        &mut root_drawing,
        rows,
        &[("one.X1.p", "a"), ("two.X2.p", "mid"), ("two.X2.q", "b")],
    );
    let top_a = rect_of(rows_pin(rows, "one.X1.p").rect.as_option());
    let root_pad = Rect::new(top_a.x0, top_a.y1 - 400, top_a.x1, top_a.y1);
    let root_strip = Rect::new(-140, top_a.y1 - 1_200, 140, top_a.y1 - 80);
    add_block_shape(&mut root_drawing, "m3", root_pad, "a");
    add_generated_shape(&mut root_drawing, "m3", root_strip, "a");
    add_pin(&mut root_drawing, "a", "m3", root_pad);
    add_block_shape(
        &mut root_drawing,
        "via2",
        Rect::new(-130, top_a.y1 - 400, 130, top_a.y1 - 140),
        "a",
    );
    let upper = rect_of(rows_pin(rows, "one.X1.q").rect.as_option());
    let lower = rect_of(rows_pin(rows, "two.X2.p").rect.as_option());
    add_block_shape(
        &mut root_drawing,
        "m2",
        Rect::new(
            upper.x0.max(lower.x0),
            lower.y0,
            upper.x1.min(lower.x1),
            upper.y1,
        ),
        "mid",
    );
    root_drawing.own.abutting.insert(Edge::Top);
    let root_res = finish_ok(&mut root_drawing, &mut root_inputs);
    assert_eq!(step_problems(&root_res, "abutment"), &[] as &[String]);
    assert_eq!(step_problems(&root_res, "relax"), &[] as &[String]);
    assert!(
        root_drawing.cell.g13_outcomes.is_empty(),
        "root G13 must not block widening at allowed top edge: {:?}",
        root_drawing.cell.g13_outcomes
    );
    let root_m3_strips: Vec<Rect> = root_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m3" && s.relaxed_strip)
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    assert_eq!(
        root_m3_strips,
        vec![
            Rect::new(
                root_strip.x0 - 15,
                root_strip.y0,
                root_strip.x0,
                root_strip.y1
            ),
            Rect::new(
                root_strip.x1,
                root_strip.y0,
                root_strip.x1 + 15,
                root_strip.y1
            ),
        ]
    );
}

#[test]
fn the_fill_checks_see_a_block_inside_a_subcell() {
    let cfg = ChainConfig::new("SKY130A");
    let chain = ChainFixture::new(&cfg);
    let (mut drawing, mut inputs, _, _, sub) = chain.placer(None, "fill_inside_subcell");
    chain.join(&mut drawing, true);

    let sub_box = library_bbox(sub.cells.as_option().expect("subcell cells"));
    let x1 = transform_of(placement_of(&drawing, "first")).rect(&sub_box);
    assert_eq!(x1, Rect::new(-800, 1_880, 800, 3_480));
    // A shape of the parent's over X1's fill: of diffusion, whose fill
    // gives way to no parent's shape, as a parent's metal stands over a
    // block's fill on m1 to m5 (proposals/done/fill_under_parents.md, step 2).
    let over = Rect::new(x1.x0 + 600, x1.y0 + 600, x1.x0 + 1_400, x1.y1 - 600);
    add_block_shape(&mut drawing, "diff", over, "a");

    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "blocks_fill"),
        &[
            "diff at (-0.2, 2.48)-(0.6, 2.88) um is over X1 (unit), whose own fill is on diff, \
             which gives way to a parent's metal only on the metals that blocks route on: route \
             over a block on those",
        ]
    );
}

// --- FillReachTest (1 test) --------------------------------------------------

fn mim_capacitor_device(tech: &Tech, name: &str, a: &str, b: &str, size_nm: i64) -> Device {
    let cls = tech
        .pdk()
        .capacitor_classes
        .iter()
        .find(|c| c.name == "mim")
        .expect("mim capacitor class");
    Device {
        name: name.into(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.into(),
            b: b.into(),
            cell: cls.cell.clone(),
            device_class: cls.name.clone(),
            width_nm: size_nm,
            length_nm: size_nm,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor_module(tech: &Tech, name: &str, size_nm: i64) -> Module {
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg(
                "top",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "bottom",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["bottom".into(), "top".into()],
            devices: vec![mim_capacitor_device(tech, "C", "top", "bottom", size_nm)],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn draw_capacitor_row_cell(tech: &Tech, size_nm: i64, tag: &str) -> (Module, Library, Vec<u8>) {
    let cap_mod = capacitor_module(tech, "capacitor", size_nm);
    let decls = frame_decls(vec![capacitors_row("c", "C", "right")], Vec::new());
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("capacitor.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: Package {
            top: "capacitor".into(),
            modules: vec![cap_mod.clone()],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: decls,
        statements: Statements::default(),
    };
    let (mut drawing, mut inputs, _, placed) = place_inputs(inputs, tag);
    let rows = placed.rows.as_option().expect("rows");
    let row0 = &rows.rows[0];
    let mut bottom_plate: Option<Shape> = None;
    for c in &row0.contacts {
        let s = c.shape.as_option().expect("contact shape");
        add_pin(&mut drawing, &s.net, &s.layer, rect_of(s.rect.as_option()));
        if c.name == "c.C.b" {
            bottom_plate = Some(s.clone());
        }
    }
    let owned_rects: Vec<Rect> = rows
        .owners
        .iter()
        .filter(|o| o.row == "c")
        .map(|o| rect_of(rows.shapes[o.shape as usize].rect.as_option()))
        .collect();
    let c_box = Rect::bounding(owned_rects).expect("c bbox");
    let plate = bottom_plate.expect("c.C.b");
    let pr = rect_of(plate.rect.as_option());
    let (x, y) = (pr.x0 + 300, pr.y0 + 300);
    add_block_shape(
        &mut drawing,
        &plate.layer,
        Rect::new(c_box.x0 - 4_000, pr.y0, x, y),
        &plate.net,
    );
    add_block_shape(
        &mut drawing,
        &plate.layer,
        Rect::new(pr.x0, c_box.y0 - 4_000, x, y),
        &plate.net,
    );
    let expanded = Expanded {
        fill_exclusions: vec![FillExclusion {
            members: vec!["C".into()],
            why: "its parasitics would change".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut drawing, &inputs, &expanded, &said_of("capacitor")),
        "exclude C",
    );
    let res = finish_ok(&mut drawing, &mut inputs);
    let bytes = written_file(&res, "--cells").to_vec();
    let lib = Library::decode_from_slice(&bytes).expect("decode capacitor library");
    (cap_mod, lib, bytes)
}

#[test]
fn an_area_reaching_a_blocks_fill_in_a_subcell_names_the_block() {
    let tech = tech_of("GF180MCUD");
    let (cap_mod, cap_lib, cap_bytes) = draw_capacitor_row_cell(&tech, 6_000, "fill_reach_cap");

    let beside_mod = Module {
        name: "beside".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg(
                "top",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "bottom",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "ca",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "cb",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["bottom".into(), "ca".into(), "cb".into(), "top".into()],
            devices: vec![mim_capacitor_device(&tech, "C1", "ca", "cb", 12_000)],
            instances: vec![Instance {
                name: "X2".into(),
                module: "capacitor".into(),
                connections: vec![
                    Connection {
                        port: "top".into(),
                        net: "top".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "bottom".into(),
                        net: "bottom".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "beside".into(),
        modules: vec![beside_mod, cap_mod],
        ..Default::default()
    };
    let make_children = || {
        Children::new([Child::new(
            cap_lib.clone(),
            cap_bytes.clone(),
            "//test:capacitor".to_string(),
        )])
    };

    // Subcell `half` places X2.
    let part = part_msg("half", &[], &["X2"], &[], &["top", "bottom"]);
    let half_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: make_children(),
        subcells: Vec::new(),
        declarations: frame_decls(vec![instances_row("row", &["X2"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut half_drawing, mut half_inputs, _, half_placed) =
        place_inputs(half_inputs, "fill_reach_half");
    pin_contacts(
        &mut half_drawing,
        half_placed.rows.as_option().expect("rows"),
        &[("row.X2.top", "top"), ("row.X2.bottom", "bottom")],
    );
    let half_res = finish_ok(&mut half_drawing, &mut half_inputs);
    let half_sub = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(library_of(&half_res)),
        ..Default::default()
    };

    // Parent places `half` 2 um above C1, and excludes fill over ("C1", "half").
    let top_decls = frame_decls(
        vec![
            instances_row("upper", &["half"], &[], &[]),
            capacitors_row("lower", "C1", "right"),
        ],
        vec![exact_gap(2_000)],
    );
    let top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg,
        bindings: None,
        children: make_children(),
        subcells: vec![half_sub],
        declarations: top_decls,
        statements: Statements::default(),
    };
    let (mut top_drawing, mut top_inputs, _, top_placed) =
        place_inputs(top_inputs, "fill_reach_top");
    let rows = top_placed.rows.as_option().expect("rows");
    pin_contacts(
        &mut top_drawing,
        rows,
        &[("upper.half.top", "top"), ("upper.half.bottom", "bottom")],
    );
    for c in &rows.rows[1].contacts {
        let s = c.shape.as_option().expect("lower contact shape");
        add_pin(
            &mut top_drawing,
            &s.net,
            &s.layer,
            rect_of(s.rect.as_option()),
        );
    }
    let expanded = Expanded {
        fill_exclusions: vec![FillExclusion {
            members: vec!["C1".into(), "half".into()],
            why: "their areas are near".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    unwrap_ok(
        applied::said(&mut top_drawing, &top_inputs, &expanded, &said_of("beside")),
        "exclude C1, half",
    );

    let (res, failure) = checked(&mut top_drawing, &mut top_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "blocks_fill"),
        &[
            "exclude_fill(\"C1\", \"half\", why='their areas are near')'s area, (-6.6, \
             -0.6)-(7.06, 39.8) um, reaches into X2 (capacitor) where its own fill may stand: \
             beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, \
             between them and its edge"
        ]
    );
}

#[test]
fn the_drawings_devices_are_sorted_by_name() {
    // Two capacitors in two rows, C2's first: what was drawn of each is in
    // the order drawn, and the Drawing that the golden test hashes
    // (`--drawing`) holds them by name.
    for &pdk_env in PDKS {
        let tech = tech_of(pdk_env);
        let port = |name: &str| {
            port_msg(
                name,
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            )
        };
        let pkg = Package {
            top: "pair".into(),
            modules: vec![Module {
                name: "pair".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: ["a", "b", "c", "d"].map(port).to_vec(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["a".into(), "b".into(), "c".into(), "d".into()],
                    devices: vec![
                        mim_capacitor_device(&tech, "C1", "a", "b", 6_000),
                        mim_capacitor_device(&tech, "C2", "c", "d", 6_000),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let inputs = Inputs {
            source: Source::Diagram(PathBuf::from("pair.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: Tech::new(tech.pdk().clone()).expect("tech"),
            package: pkg,
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: frame_decls(
                vec![
                    capacitors_row("second", "C2", "left"),
                    capacitors_row("first", "C1", "left"),
                ],
                Vec::new(),
            ),
            statements: Statements::default(),
        };
        let (mut drawing, mut inputs, _, placed) =
            place_inputs(inputs, &format!("sorted_devices_{pdk_env}"));
        for row in &placed.rows.as_option().expect("rows").rows {
            for c in &row.contacts {
                let s = c.shape.as_option().expect("cap contact");
                add_pin(&mut drawing, &s.net, &s.layer, rect_of(s.rect.as_option()));
            }
        }
        let res = finish_ok(&mut drawing, &mut inputs);
        assert_eq!(
            drawing.own.drawn.entries(),
            &[("C2".to_string(), 1), ("C1".to_string(), 1)],
            "{pdk_env}"
        );
        let golden = GoldenDrawing::decode_from_slice(written_file(&res, "--drawing"))
            .expect("decode golden drawing");
        let devices: Vec<(&str, i32)> = golden
            .devices
            .iter()
            .map(|d| (d.device.as_str(), d.count))
            .collect();
        assert_eq!(devices, [("C1", 1), ("C2", 1)], "{pdk_env}");
    }
}

// --- DrawnTest (1 test) ------------------------------------------------------

#[test]
fn what_a_subcell_draws_is_drawn_in_the_block() {
    for &pdk_env in PDKS {
        let tech = tech_of(pdk_env);
        let pkg = Package {
            top: "mim".into(),
            modules: vec![Module {
                name: "mim".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![
                    port_msg(
                        "ca",
                        port::Direction::INOUT,
                        port::Role::SIGNAL,
                        port::Edge::EDGE_UNSPECIFIED,
                    ),
                    port_msg(
                        "cb",
                        port::Direction::INOUT,
                        port::Role::SIGNAL,
                        port::Edge::EDGE_UNSPECIFIED,
                    ),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["ca".into(), "cb".into()],
                    devices: vec![mim_capacitor_device(&tech, "C1", "ca", "cb", 6_000)],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let part = part_msg("half", &["C1"], &[], &[], &["ca", "cb"]);
        let sub_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("subcells_mim.stk")),
            part: Some(part.clone()),
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: Tech::new(tech.pdk().clone()).expect("tech"),
            package: pkg.clone(),
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: frame_decls(vec![capacitors_row("caps", "C1", "left")], Vec::new()),
            statements: Statements::default(),
        };
        let (mut sub_drawing, mut sub_inputs, _, sub_placed) =
            place_inputs(sub_inputs, &format!("drawn_sub_{pdk_env}"));
        for c in &sub_placed.rows.as_option().expect("rows").rows[0].contacts {
            let s = c.shape.as_option().expect("cap contact");
            add_pin(
                &mut sub_drawing,
                &s.net,
                &s.layer,
                rect_of(s.rect.as_option()),
            );
        }
        let sub_res = finish_ok(&mut sub_drawing, &mut sub_inputs);
        assert_eq!(
            sub_drawing.own.drawn.entries(),
            &[("C1".to_string(), 1)],
            "{pdk_env}"
        );
        let sub = Subcell {
            part: MessageField::some(part),
            cells: MessageField::some(library_of(&sub_res)),
            ..Default::default()
        };

        let top_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("subcells.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: Tech::new(tech.pdk().clone()).expect("tech"),
            package: pkg,
            bindings: None,
            children: Children::new([]),
            subcells: vec![sub],
            declarations: frame_decls(
                vec![instances_row("upper", &["half"], &[], &[])],
                Vec::new(),
            ),
            statements: Statements::default(),
        };
        let (mut top_drawing, mut top_inputs, _, top_placed) =
            place_inputs(top_inputs, &format!("drawn_top_{pdk_env}"));
        pin_contacts(
            &mut top_drawing,
            top_placed.rows.as_option().expect("rows"),
            &[("upper.half.ca", "ca"), ("upper.half.cb", "cb")],
        );
        assert!(top_drawing.own.drawn.entries().is_empty(), "{pdk_env}");
        let top_res = finish_ok(&mut top_drawing, &mut top_inputs);
        assert_eq!(
            top_drawing.own.drawn.entries(),
            &[("C1".to_string(), 1)],
            "{pdk_env}"
        );
        let golden = GoldenDrawing::decode_from_slice(written_file(&top_res, "--drawing"))
            .expect("decode golden drawing");
        let devices: Vec<(&str, i32)> = golden
            .devices
            .iter()
            .map(|d| (d.device.as_str(), d.count))
            .collect();
        assert_eq!(devices, vec![("C1", 1)], "{pdk_env}");
        let cells: Vec<&str> = golden.cells.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(cells, vec!["mim"], "{pdk_env}");
    }
}

// --- DummySwitchAcrossACutTest (4 tests) -------------------------------------

fn switch_package(tech: &Tech) -> Package {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let pmos = core.pmos.as_option().expect("core pmos");
    let length_nm = nmos.min_length_nm.max(pmos.min_length_nm);
    Package {
        top: "switch".into(),
        modules: vec![Module {
            name: "switch".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg(
                    "a",
                    port::Direction::INOUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "y",
                    port::Direction::INOUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "clk",
                    port::Direction::INPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "clkb",
                    port::Direction::INPUT,
                    port::Role::SIGNAL,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
                port_msg(
                    "vss",
                    port::Direction::INOUT,
                    port::Role::GROUND,
                    port::Edge::EDGE_UNSPECIFIED,
                ),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "a".into(),
                    "clk".into(),
                    "clkb".into(),
                    "vss".into(),
                    "y".into(),
                ],
                devices: vec![
                    Device {
                        name: "M1".into(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "y".into(),
                            g: "clk".into(),
                            s: "a".into(),
                            b: "vss".into(),
                            cell: nmos.cell.clone(),
                            device_class: core.name.clone(),
                            polarity: EnumValue::from(Polarity::NMOS),
                            finger_width_nm: 1_000,
                            length_nm,
                            fingers: 2,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Device {
                        name: "MD1".into(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "y".into(),
                            g: "clkb".into(),
                            s: "y".into(),
                            b: "vss".into(),
                            cell: nmos.cell.clone(),
                            device_class: core.name.clone(),
                            polarity: EnumValue::from(Polarity::NMOS),
                            finger_width_nm: 1_000,
                            length_nm,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                intents: vec![Intent {
                    kind: Some(intent::Kind::DummySwitch(Box::new(DummySwitch {
                        dummy: "MD1".into(),
                        switch: "M1".into(),
                        node: "y".into(),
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

fn switch_across_cut(pdk_env: &str, tag: &str) -> (Drawing, Inputs, Placed, Rect) {
    let tech = tech_of(pdk_env);
    let pkg = switch_package(&tech);
    let part = part_msg("dummy", &["MD1"], &[], &[], &["clkb", "vss", "y"]);

    // Subcell `dummy` draws MD1 + vss tap as its rows draw them (unfinished cell, subcell=true).
    let sub_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: frame_decls(
            vec![
                transistors_row("dummy", &["MD1"], "down"),
                taps_row("vss", "vss"),
            ],
            Vec::new(),
        ),
        statements: Statements::default(),
    };
    let (sub_drawing, _, _, _) = place_inputs(sub_inputs, &format!("{tag}_sub"));
    let md1_ch_in_sub = sub_drawing
        .cell
        .shapes
        .iter()
        .find(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| rect_of(s.rect.as_option()))
        .expect("MD1 channel in dummy");
    let sub_lib = Library {
        pdk: tech.pdk().name.clone(),
        top: "switch/dummy".into(),
        cells: vec![Cell {
            name: "switch/dummy".into(),
            body: Some(cell::Body::Geometry(Box::new(sub_drawing.cell))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sub = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(sub_lib),
        ..Default::default()
    };

    // Parent places `dummy` above M1's row and vss tap.
    let top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: pkg,
        bindings: None,
        children: Children::new([]),
        subcells: vec![sub],
        declarations: frame_decls(
            vec![
                instances_row("sub", &["dummy"], &[], &[]),
                transistors_row("switch", &["M1"], "up"),
                taps_row("vss", "vss"),
            ],
            Vec::new(),
        ),
        statements: Statements::default(),
    };
    let (top_drawing, top_inputs, _, top_placed) = place_inputs(top_inputs, &format!("{tag}_top"));
    let sub_t = transform_of(placement_of(&top_drawing, "dummy"));
    let md1_ch_in_top = sub_t.rect(&md1_ch_in_sub);
    (top_drawing, top_inputs, top_placed, md1_ch_in_top)
}

#[test]
fn the_dummy_switches_check_reads_across_the_cut() {
    let (mut drawing, mut inputs, _, md1_ch) = switch_across_cut("SKY130A", "dummy_cut");
    assert_eq!(md1_ch, Rect::new(-75, 3_055, 75, 4_055));
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "dummy_switches"),
        &[
            "MD1, the dummy switch of M1 on y: its finger at (-0.075, 3.055) um is beside no \
             finger of M1 with diffusion of y between them"
        ]
    );
}

#[test]
fn the_rows_named_are_the_cells_own() {
    // On gf180mcuD, `intervening` calls `Finishing::row_of(channel)` for every unprotected channel:
    // channels in an own row (`switch`) are named `, in row 'switch',`, whereas channels in a
    // subcell row (`sub`) get `row_of == ""` and name no row.
    let (mut drawing, mut inputs, _, _) = switch_across_cut("GF180MCUD", "row_of_own");
    // Place an 85 x 85 um res_mk marker 5 um right of the rows (inside the 20 um reach, no tie
    // column between them).
    add_block_shape(
        &mut drawing,
        "res_mk",
        Rect::new(6_210, -40_160, 91_210, 44_840),
        "",
    );

    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "intervening"),
        &[
            "switch: the channel at (-0.54, 1.045)-(-0.26, 2.045) um, in row 'switch', is 5.23 \
             um from the res_mk at (6.21, -40.16)-(91.21, 44.84) um, 85 x 85 um, with no \
             contacted substrate tie across the space between them, along the channel's side and \
             3 um past each end, with gaps of 3 um at most (DCF.8b): state tap(\"vss\") between \
             them, or a guard ring around the channel's rows, `ring(...)`, whose column stands \
             between them, or keep the channel's diffusion 20 um from the marker",
            "switch: the channel at (-0.14, 3.495)-(0.14, 4.495) um, is 5.63 um from the res_mk \
             at (6.21, -40.16)-(91.21, 44.84) um, 85 x 85 um, with no contacted substrate tie \
             across the space between them, along the channel's side and 3 um past each end, with \
             gaps of 3 um at most (DCF.8b): state tap(\"vss\") between them, or a guard ring \
             around the channel's rows, `ring(...)`, whose column stands between them, or keep \
             the channel's diffusion 20 um from the marker",
            "switch: the channel at (0.26, 1.045)-(0.54, 2.045) um, in row 'switch', is 5.23 um \
             from the res_mk at (6.21, -40.16)-(91.21, 44.84) um, 85 x 85 um, with no contacted \
             substrate tie across the space between them, along the channel's side and 3 um past \
             each end, with gaps of 3 um at most (DCF.8b): state tap(\"vss\") between them, or a \
             guard ring around the channel's rows, `ring(...)`, whose column stands between them, \
             or keep the channel's diffusion 20 um from the marker",
        ]
    );
}

#[test]
fn a_subcells_drawing_draws_what_its_part_owns_alone() {
    let tech = tech_of("SKY130A");
    let pkg = switch_package(&tech);
    let part = part_msg("dummy", &["MD1"], &[], &[], &["clkb", "vss", "y"]);
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("subcells.stk")),
        part: Some(part),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: pkg,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: frame_decls(
            vec![
                transistors_row("dummy", &["MD1"], "down"),
                transistors_row("switch", &["M1"], "up"),
                taps_row("vss", "vss"),
            ],
            Vec::new(),
        ),
        statements: Statements::default(),
    };
    let (mut drawing, mut inputs, _, _) = place_inputs(inputs, "unowned_dev");
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    assert_eq!(
        step_problems(&res, "fingers"),
        &["M1 is drawn, but the part of the subcell switch/dummy doesn't own it"]
    );
}

#[test]
fn the_native_rows_techniques_leave_the_subcell_out() {
    let (mut drawing, mut inputs, _, _) = switch_across_cut("SKY130A", "native_leave_out");
    let (res, failure) = checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(res.refusal.is_some());
    // MD1 (drawn by subcell `dummy`) counts as drawn in `fingers`, and `rows_techniques`
    // excludes the subcell row from dummy/sharing/butting checks.
    assert_eq!(step_problems(&res, "fingers"), &[] as &[String]);
    assert_eq!(step_problems(&res, "rows_techniques"), &[] as &[String]);
}

#[test]
fn fill_exclusion_limit_keeps_flattened_subcell_scope() {
    // Two-level nested subcells (`held` flattening `single`, which draws a MIM
    // capacitor `C1`) on gf180mcuD:
    // - at the exact NDMY area limit, `top` passes `finish` and its flattened
    //   NDMY carries scope `held/single`;
    // - 1 nm^2 lower, `top` refuses `fill_exclusion_limit` naming `held/single`
    //   (not `held` alone);
    // - placing the finished `top` block as `X1` in a parent cell at 1 nm^2
    //   lower refuses naming `X1/held/single`.
    let tech = tech_of("GF180MCUD");
    let with_limit = |area_nm2: i64| -> Tech {
        let mut pdk = tech.pdk().clone();
        let layout = pdk.layout.get_or_insert_default();
        layout.fill_exclusion_limit =
            MessageField::some(pdk_rust_proto::ledare::FillExclusionLimit {
                rule: "DE.3".into(),
                area_nm2,
                ..Default::default()
            });
        Tech::new(pdk).expect("tech with custom fill_exclusion_limit")
    };

    let mim_mod = Module {
        name: "mim".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg(
                "ca",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "cb",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["ca".into(), "cb".into()],
            devices: vec![mim_capacitor_device(&tech, "C1", "ca", "cb", 6_000)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "mim".into(),
        modules: vec![mim_mod.clone()],
        ..Default::default()
    };

    // Level 2 subcell `single` draws C1 (with NDMY over its bottom plate).
    let single_part = part_msg("single", &["C1"], &[], &[], &["ca", "cb"]);
    let single_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("nested.stk")),
        part: Some(single_part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: frame_decls(vec![capacitors_row("caps", "C1", "left")], Vec::new()),
        statements: Statements::default(),
    };
    let (mut single_drawing, mut single_inputs, _, single_placed) =
        place_inputs(single_inputs, "fill_limit_single");
    for c in &single_placed.rows.as_option().expect("rows").rows[0].contacts {
        let s = c.shape.as_option().expect("cap contact");
        add_pin(
            &mut single_drawing,
            &s.net,
            &s.layer,
            rect_of(s.rect.as_option()),
        );
    }
    let single_res = finish_ok(&mut single_drawing, &mut single_inputs);
    let ndmy_rects: Vec<Rect> = single_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "ndmy")
        .map(|s| rect_of(s.rect.as_option()))
        .collect();
    assert_eq!(ndmy_rects.len(), 1);
    let plate_area = (ndmy_rects[0].x1 - ndmy_rects[0].x0) * (ndmy_rects[0].y1 - ndmy_rects[0].y0);
    let single_sub = Subcell {
        part: MessageField::some(single_part),
        cells: MessageField::some(library_of(&single_res)),
        ..Default::default()
    };

    // Level 1 subcell `held` places `single` and flattens it (so `held`'s NDMY
    // carries `scope = "single"`).
    let held_part = part_msg("held", &["C1"], &[], &["single"], &["ca", "cb"]);
    let held_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("nested.stk")),
        part: Some(held_part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: pkg.clone(),
        bindings: None,
        children: Children::new([]),
        subcells: vec![single_sub],
        declarations: frame_decls(vec![instances_row("x", &["single"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut held_drawing, mut held_inputs, _, held_placed) =
        place_inputs(held_inputs, "fill_limit_held");
    pin_contacts(
        &mut held_drawing,
        held_placed.rows.as_option().expect("rows"),
        &[("x.single.ca", "ca"), ("x.single.cb", "cb")],
    );
    let held_res = finish_ok(&mut held_drawing, &mut held_inputs);
    let held_ndmy_scopes: Vec<&str> = held_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "ndmy")
        .map(|s| s.scope.as_str())
        .collect();
    assert_eq!(held_ndmy_scopes, vec!["single"]);
    let held_lib = library_of(&held_res);

    // Top block places `held`.
    let build_top = |limit_area: i64, tag: &str| {
        let held_sub = Subcell {
            part: MessageField::some(held_part.clone()),
            cells: MessageField::some(held_lib.clone()),
            ..Default::default()
        };
        let top_inputs = Inputs {
            source: Source::Diagram(PathBuf::from("nested.stk")),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: with_limit(limit_area),
            package: pkg.clone(),
            bindings: None,
            children: Children::new([]),
            subcells: vec![held_sub],
            declarations: frame_decls(vec![instances_row("y", &["held"], &[], &[])], Vec::new()),
            statements: Statements::default(),
        };
        let (mut top_drawing, top_inputs, _, top_placed) = place_inputs(top_inputs, tag);
        pin_contacts(
            &mut top_drawing,
            top_placed.rows.as_option().expect("rows"),
            &[("y.held.ca", "ca"), ("y.held.cb", "cb")],
        );
        (top_drawing, top_inputs)
    };

    // Exact limit passes and preserves flattened scope `held/single`.
    let (mut ok_drawing, mut ok_inputs) = build_top(plate_area, "fill_limit_top_ok");
    let ok_res = finish_ok(&mut ok_drawing, &mut ok_inputs);
    let top_ndmy_scopes: Vec<&str> = ok_drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "ndmy")
        .map(|s| s.scope.as_str())
        .collect();
    assert_eq!(top_ndmy_scopes, vec!["held/single"]);

    // 1 nm^2 lower refuses and names `held/single` (not `held` alone).
    let (mut over_drawing, mut over_inputs) = build_top(plate_area - 1, "fill_limit_top_over");
    let (over_res, failure) = checked(&mut over_drawing, &mut over_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(over_res.refusal.is_some());
    let problems = step_problems(&over_res, "fill_exclusion_limit");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("DE.3") && problems[0].ends_with("holds shapes of held/single"),
        "expected refusal naming held/single, got: {}",
        problems[0]
    );

    // Placing the finished `mim` block (holding flattened `held/single`) as `X1`
    // in a parent block refuses naming `X1/held/single`.
    let parent_mod = Module {
        name: "parent".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg(
                "pa",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                "pb",
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["pa".into(), "pb".into()],
            instances: vec![Instance {
                name: "X1".into(),
                module: "mim".into(),
                connections: vec![
                    Connection {
                        port: "ca".into(),
                        net: "pa".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "cb".into(),
                        net: "pb".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "parent".into(),
        modules: vec![parent_mod, mim_mod],
        ..Default::default()
    };
    let child_bytes = written_file(&ok_res, "--cells").to_vec();
    let parent_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("parent.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: with_limit(plate_area - 1),
        package: parent_pkg,
        bindings: None,
        children: Children::new([Child::new(
            library_of(&ok_res),
            child_bytes,
            "//test:mim".to_string(),
        )]),
        subcells: Vec::new(),
        declarations: frame_decls(vec![instances_row("row", &["X1"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut parent_drawing, mut parent_inputs, _, parent_placed) =
        place_inputs(parent_inputs, "fill_limit_parent_over");
    pin_contacts(
        &mut parent_drawing,
        parent_placed.rows.as_option().expect("rows"),
        &[("row.X1.ca", "pa"), ("row.X1.cb", "pb")],
    );
    let (parent_res, failure) = checked(&mut parent_drawing, &mut parent_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(parent_res.refusal.is_some());
    let parent_problems = step_problems(&parent_res, "fill_exclusion_limit");
    assert_eq!(parent_problems.len(), 1, "{parent_problems:?}");
    assert!(
        parent_problems[0].contains("DE.3")
            && parent_problems[0].ends_with("holds shapes of X1/held/single"),
        "expected refusal naming X1/held/single, got: {}",
        parent_problems[0]
    );
}

#[test]
fn overlapping_keeps_flattened_subcell_scope() {
    // Two-level nested subcells (`held` flattening `single`, which draws a MIM
    // capacitor `C1` with its own `exclude_fill`) on gf180mcuD:
    // - in `top_with_caps`, a statement over passive rows above and below `held`
    //   refuses in `excluded_areas` naming `held/single` (not `held` alone);
    // - placing the finished `mim` block (whose flattened PMNDMY carries scope
    //   `held/single`) as `X1` in a parent cell between two passive rows of one
    //   statement refuses naming `X1/held/single (mim)` and `name X1`.
    let tech = tech_of("GF180MCUD");
    let cap_ports = |a: &str, b: &str| {
        vec![
            port_msg(
                a,
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
            port_msg(
                b,
                port::Direction::INOUT,
                port::Role::SIGNAL,
                port::Edge::EDGE_UNSPECIFIED,
            ),
        ]
    };

    // Level 2 subcell `single` draws C1 and states `exclude_fill` on its row.
    let mim_mod = Module {
        name: "mim".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: cap_ports("ca", "cb"),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["ca".into(), "cb".into()],
            devices: vec![mim_capacitor_device(&tech, "C1", "ca", "cb", 6_000)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mim_pkg = Package {
        top: "mim".into(),
        modules: vec![mim_mod.clone()],
        ..Default::default()
    };
    let single_part = part_msg("single", &["C1"], &[], &[], &["ca", "cb"]);
    let single_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("overlap_nested.stk")),
        part: Some(single_part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: mim_pkg.clone(),
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: frame_decls(vec![capacitors_row("caps", "C1", "left")], Vec::new()),
        statements: Statements::default(),
    };
    let (mut single_drawing, mut single_inputs, _, single_placed) =
        place_inputs(single_inputs, "overlap_single");
    for c in &single_placed.rows.as_option().expect("rows").rows[0].contacts {
        let s = c.shape.as_option().expect("cap contact");
        add_pin(
            &mut single_drawing,
            &s.net,
            &s.layer,
            rect_of(s.rect.as_option()),
        );
    }
    unwrap_ok(
        applied::said(
            &mut single_drawing,
            &single_inputs,
            &Expanded {
                fill_exclusions: vec![FillExclusion {
                    rows: vec!["caps".into()],
                    why: "single cap".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            &said_of("single"),
        ),
        "exclude single caps",
    );
    let single_res = finish_ok(&mut single_drawing, &mut single_inputs);
    let single_sub = Subcell {
        part: MessageField::some(single_part),
        cells: MessageField::some(library_of(&single_res)),
        ..Default::default()
    };

    // Level 1 subcell `held` places `single` and flattens it (`pmndmy` scope = `single`).
    let held_part = part_msg("held", &["C1"], &[], &["single"], &["ca", "cb"]);
    let held_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("overlap_nested.stk")),
        part: Some(held_part.clone()),
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: mim_pkg.clone(),
        bindings: None,
        children: Children::new([]),
        subcells: vec![single_sub],
        declarations: frame_decls(vec![instances_row("x", &["single"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut held_drawing, mut held_inputs, _, held_placed) =
        place_inputs(held_inputs, "overlap_held");
    pin_contacts(
        &mut held_drawing,
        held_placed.rows.as_option().expect("rows"),
        &[("x.single.ca", "ca"), ("x.single.cb", "cb")],
    );
    let held_res = finish_ok(&mut held_drawing, &mut held_inputs);
    let held_lib = library_of(&held_res);

    // Case 1: block places `held` directly between two passive rows named in one
    // `exclude_fill`; `excluded_areas` refuses naming `held/single`.
    let mut top_ports = cap_ports("ca", "cb");
    top_ports.extend(cap_ports("ua", "ub"));
    top_ports.extend(cap_ports("la", "lb"));
    let top_mod = Module {
        name: "top_overlap".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: top_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "ca".into(),
                "cb".into(),
                "ua".into(),
                "ub".into(),
                "la".into(),
                "lb".into(),
            ],
            devices: vec![
                mim_capacitor_device(&tech, "C1", "ca", "cb", 6_000),
                mim_capacitor_device(&tech, "CU", "ua", "ub", 5_000),
                mim_capacitor_device(&tech, "CL", "la", "lb", 5_000),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("overlap_top.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: Package {
            top: "top_overlap".into(),
            modules: vec![top_mod],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([]),
        subcells: vec![Subcell {
            part: MessageField::some(held_part.clone()),
            cells: MessageField::some(held_lib.clone()),
            ..Default::default()
        }],
        declarations: frame_decls(
            vec![
                capacitors_row("upper", "CU", "left"),
                instances_row("mid", &["held"], &[], &[]),
                capacitors_row("lower", "CL", "left"),
            ],
            Vec::new(),
        ),
        statements: Statements::default(),
    };
    let (mut top_drawing, mut top_inputs, _, top_placed) =
        place_inputs(top_inputs, "overlap_top_subcell");
    let top_rows = top_placed.rows.as_option().expect("rows");
    for row in &top_rows.rows {
        for c in &row.contacts {
            let s = c.shape.as_option().expect("contact");
            add_pin(
                &mut top_drawing,
                &s.net,
                &s.layer,
                rect_of(s.rect.as_option()),
            );
        }
    }
    unwrap_ok(
        applied::said(
            &mut top_drawing,
            &top_inputs,
            &Expanded {
                fill_exclusions: vec![FillExclusion {
                    rows: vec!["upper".into(), "lower".into()],
                    why: "outer rows".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            &said_of("top_overlap"),
        ),
        "exclude outer rows over subcell",
    );
    let (top_res, failure) = checked(&mut top_drawing, &mut top_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let subcell_problems = step_problems(&top_res, "excluded_areas");
    assert_eq!(subcell_problems.len(), 1, "{subcell_problems:?}");
    assert!(
        subcell_problems[0].contains("outer rows")
            && subcell_problems[0].contains("held/single's stated exclusion"),
        "expected refusal naming held/single, got: {}",
        subcell_problems[0]
    );

    // Case 2: finish `mim` (flattening `held/single` into `mim`'s shapes),
    // then place `mim` as `X1` in `parent` between `upper` and `lower`.
    let mim_top_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("overlap_mim.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: mim_pkg,
        bindings: None,
        children: Children::new([]),
        subcells: vec![Subcell {
            part: MessageField::some(held_part),
            cells: MessageField::some(held_lib),
            ..Default::default()
        }],
        declarations: frame_decls(vec![instances_row("y", &["held"], &[], &[])], Vec::new()),
        statements: Statements::default(),
    };
    let (mut mim_drawing, mut mim_inputs, _, mim_placed) =
        place_inputs(mim_top_inputs, "overlap_mim_ok");
    pin_contacts(
        &mut mim_drawing,
        mim_placed.rows.as_option().expect("rows"),
        &[("y.held.ca", "ca"), ("y.held.cb", "cb")],
    );
    let mim_res = finish_ok(&mut mim_drawing, &mut mim_inputs);
    let child_bytes = written_file(&mim_res, "--cells").to_vec();

    let mut parent_ports = cap_ports("pa", "pb");
    parent_ports.extend(cap_ports("ua", "ub"));
    parent_ports.extend(cap_ports("la", "lb"));
    let parent_mod = Module {
        name: "parent_overlap".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: parent_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "pa".into(),
                "pb".into(),
                "ua".into(),
                "ub".into(),
                "la".into(),
                "lb".into(),
            ],
            devices: vec![
                mim_capacitor_device(&tech, "CU", "ua", "ub", 5_000),
                mim_capacitor_device(&tech, "CL", "la", "lb", 5_000),
            ],
            instances: vec![Instance {
                name: "X1".into(),
                module: "mim".into(),
                connections: vec![
                    Connection {
                        port: "ca".into(),
                        net: "pa".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "cb".into(),
                        net: "pb".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("overlap_parent.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: Tech::new(tech.pdk().clone()).expect("tech"),
        package: Package {
            top: "parent_overlap".into(),
            modules: vec![parent_mod, mim_mod],
            ..Default::default()
        },
        bindings: None,
        children: Children::new([Child::new(
            library_of(&mim_res),
            child_bytes,
            "//test:mim".to_string(),
        )]),
        subcells: Vec::new(),
        declarations: frame_decls(
            vec![
                capacitors_row("upper", "CU", "left"),
                instances_row("mid", &["X1"], &[], &[]),
                capacitors_row("lower", "CL", "left"),
            ],
            Vec::new(),
        ),
        statements: Statements::default(),
    };
    let (mut parent_drawing, mut parent_inputs, _, parent_placed) =
        place_inputs(parent_inputs, "overlap_parent_x1");
    let parent_rows = parent_placed.rows.as_option().expect("rows");
    for row in &parent_rows.rows {
        for c in &row.contacts {
            let s = c.shape.as_option().expect("contact");
            add_pin(
                &mut parent_drawing,
                &s.net,
                &s.layer,
                rect_of(s.rect.as_option()),
            );
        }
    }
    unwrap_ok(
        applied::said(
            &mut parent_drawing,
            &parent_inputs,
            &Expanded {
                fill_exclusions: vec![FillExclusion {
                    rows: vec!["upper".into(), "lower".into()],
                    why: "outer rows".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            &said_of("parent_overlap"),
        ),
        "exclude outer rows over X1",
    );
    let (parent_res, failure) = checked(&mut parent_drawing, &mut parent_inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let parent_problems = step_problems(&parent_res, "excluded_areas");
    assert_eq!(parent_problems.len(), 1, "{parent_problems:?}");
    assert!(
        parent_problems[0].contains("outer rows")
            && parent_problems[0].contains("X1/held/single (mim)'s stated exclusion")
            && parent_problems[0].contains("name X1 in the statement"),
        "expected refusal naming X1/held/single (mim), got: {}",
        parent_problems[0]
    );
}
