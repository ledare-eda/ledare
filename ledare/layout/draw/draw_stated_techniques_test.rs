// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests stated routing techniques (`shield`, `clear`, `alike`, `spacing`,
//! `width`, `same_metal`, `allow_unrelated_conductors`) through
//! `rows_placing::placement`, `draw_rows::placed`, `draw_lowering::state_of`,
//! `draw_lowering::lowered`, `draw_lowering::applied::applied`, and
//! `draw_finishing::checked` (moved from
//! `ledare/layout/stated_techniques_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    AllowUnrelatedConductors, Library, OpenLayers, Pin, Placement, Shape,
    shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package, Polarity,
    Port, device, intent, match_group, module, port,
};
use draw_finishing::Checked;
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::{Refusal, Said};
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Spacing};
use lowering_rust_proto::ledare::lowering::{
    Failure as LoweringFailure, failure as lowering_failure, refused as lowering_refused,
};
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, StatedGap, Taps, Transistors, Value, declared_row,
    stated_gap, value,
};
use statements::{Shielded as RustShielded, Spaced as RustSpaced, Stated, Widened as RustWidened};
use statements_rust_proto::ledare::{
    Alike, AlikeGap, Cleared, SameMetal, Shielded, Spaced, Statement, Statements, Widened,
    same_metal, statement,
};
use tech::Tech;
use techniques::stated_metal::Metal;

const PDKS: [&str; 2] = ["GF180MCUD", "SKY130A"];
const WHY: &str = "the column of x stands where its contact does";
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

/// PDK rules as `tap_distance_testing.fixture_pdk` loads them: sky130A at
/// Magic's 15 um tap distance, every other PDK as its descriptor gives it.
fn fixture_tech(env_var: &str) -> Tech {
    let mut pdk = Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK descriptor");
    if pdk.name == "sky130A"
        && let Some(signoff) = pdk.signoff.as_option_mut()
        && let Some(td) = signoff.tap_distance.as_option_mut()
        && let Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(limits)) = &mut td.answer
    {
        for rule in &mut limits.rules {
            for step in &mut rule.steps {
                step.distance_nm = 15_000;
            }
        }
    }
    Tech::new(pdk).expect("fixture tech")
}

fn decode_graph(env_var: &str) -> Graph {
    Graph::decode_from_slice(&runfile_bytes(env_var))
        .unwrap_or_else(|e| panic!("decode {env_var}: {e}"))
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

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn um(nm: i64) -> String {
    python_format::format_g(python_format::true_divide(nm, 1000))
}

fn temp_rows_file(tag: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draw_stated_techniques_test_{}_{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("rows.binpb");
    std::fs::write(&path, bytes).expect("write rows");
    path
}

fn shield_stmt(net: &str, by: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::Shielded(Box::new(Shielded {
            net: net.into(),
            by: by.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn clear_stmt(rows: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::Cleared(Box::new(Cleared {
            rows: rows.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn alike_stmt(gaps: &[(&str, &str)], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::Alike(Box::new(Alike {
            gaps: gaps
                .iter()
                .map(|(u, l)| AlikeGap {
                    upper: (*u).into(),
                    lower: (*l).into(),
                    ..Default::default()
                })
                .collect(),
            why: why.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn spacing_stmt(a: &[&str], b: &[&str], times: i64) -> Statement {
    Statement {
        kind: Some(statement::Kind::Spaced(Box::new(Spaced {
            a: a.iter().map(|s| (*s).into()).collect(),
            b: b.iter().map(|s| (*s).into()).collect(),
            times,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn width_stmt(nets: &[&str], nm: i64, layers: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::Widened(Box::new(Widened {
            nets: nets.iter().map(|s| (*s).into()).collect(),
            nm,
            layers: layers.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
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

fn state_on(
    drawing: &mut Drawing,
    inputs: &Inputs,
    statements: Vec<Statement>,
) -> Result<(), Refusal> {
    let expanded = Expanded {
        statements,
        ..Default::default()
    };
    draw_lowering::state_of(drawing, inputs, &expanded)
}

fn step_problems<'a>(checked: &'a Checked, name: &str) -> &'a [String] {
    checked
        .steps
        .iter()
        .find(|(step, _)| *step == name)
        .map(|(_, problems)| problems.as_slice())
        .unwrap_or(&[])
}

fn graph_spaced(times: i64) -> Spacing {
    let stated = format!("spacing(\"ina\", \"vss\", times={times})");
    Spacing {
        name: stated.clone(),
        a: vec!["ina".into()],
        b: vec!["vss".into()],
        times,
        label: stated,
        ..Default::default()
    }
}

/// M1, the pair, and M2, the other row, whose gate is port y; with `vdd`,
/// M2's source on a supply, for a second net that may shield.
fn stated_package(tech: &Tech, vdd: bool) -> Package {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let make_nmos = |name: &str, d: &str, g: &str, s: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 1_000,
            length_nm: 1_000,
            fingers: 2,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut ports = vec![
        port_msg("ina", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("y", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("out", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    let mut nets = vec![
        "ina".into(),
        "out".into(),
        "vss".into(),
        "x".into(),
        "y".into(),
    ];
    if vdd {
        ports.push(port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY));
        nets.push("vdd".into());
    }
    let module = Module {
        name: "stated".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices: vec![
                make_nmos("M1", "out", "ina", "vss"),
                make_nmos("M2", "x", "y", if vdd { "vdd" } else { "vss" }),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "stated".into(),
        modules: vec![module],
        ..Default::default()
    }
}

fn stated_rows_declarations() -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "top".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "other".into(),
                        left: vec!["M2".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![exact_gap(3_000), exact_gap(2_000)],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn place_inputs(mut inputs: Inputs, tag: &str) -> (Drawing, Inputs) {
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
    .unwrap_or_else(|e| panic!("place rows for {tag}: {e:?}"));
    let rows_msg = placed_rows.placed.rows.as_option().expect("rows");
    let rows_path = temp_rows_file(tag, &rows_msg.encode_to_vec());
    let drawing = draw_rows::placed(tag, rows_path.as_os_str(), &mut inputs)
        .unwrap_or_else(|e| panic!("draw_rows::placed for {tag}: {e:?}"));
    (drawing, inputs)
}

fn placed_stated(pdk_env: &str, vdd: bool, single: &[&str], tag: &str) -> (Drawing, Inputs) {
    let tech = fixture_tech(pdk_env);
    let package = stated_package(&tech, vdd);
    let statements = if single.is_empty() {
        Statements::default()
    } else {
        Statements {
            statements: vec![Statement {
                kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                    nets: single.iter().map(|s| (*s).into()).collect(),
                    why: Some("the test's subject is the routing, not the cuts".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
    };
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("stated_rows.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: stated_rows_declarations(),
        statements,
    };
    let (mut drawing, inputs) = place_inputs(inputs, tag);
    // No graph routes y: its pin is the strap of M2's gates, written into
    // the cell.
    let first_conductor = inputs.tech.conductors()[0];
    let straps: Vec<&Shape> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.net == "y" && s.layer == first_conductor)
        .collect();
    assert_eq!(
        straps.len(),
        1,
        "expected one y gate strap on {first_conductor}"
    );
    let strap = straps[0];
    drawing.cell.pins.push(Pin {
        net: "y".into(),
        layer: strap.layer.clone(),
        rect: strap.rect.clone(),
        ..Default::default()
    });
    (drawing, inputs)
}

fn temp_diagram_file(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draw_stated_techniques_test_{}_{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("stated.stk");
    std::fs::write(&path, "").expect("write diagram");
    path
}

fn lower_and_apply(
    drawing: &mut Drawing,
    inputs: &Inputs,
    graph: Graph,
    extra_statements: Vec<Statement>,
    tag: &str,
) -> Result<(), Refusal> {
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements: extra_statements,
        ..Default::default()
    };
    let diagram_path = temp_diagram_file(tag);
    let said = Said {
        block: tag,
        name: "stated.stk",
        path: diagram_path.as_os_str(),
        script: false,
    };
    let lowered = draw_lowering::lowered(drawing, inputs, &expanded, &said, &[])?;
    draw_lowering::applied::applied(
        drawing,
        inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )?;
    Ok(())
}

fn drawn_shielded(pdk_env: &str, tag: &str) -> (Drawing, Inputs) {
    let (mut drawing, inputs) = placed_stated(pdk_env, false, &[], tag);
    let graph = decode_graph("SHIELDED");
    lower_and_apply(
        &mut drawing,
        &inputs,
        graph,
        vec![shield_stmt("ina", "vss"), clear_stmt(&["pair"])],
        tag,
    )
    .unwrap_or_else(|e| panic!("lower SHIELDED: {:?}", e.failure));
    (drawing, inputs)
}

#[derive(Clone, Copy)]
enum MatchLevel {
    Minimal,
    Moderate,
    Precise,
}

fn matched_package(tech: &Tech, level: MatchLevel, name: &str) -> Package {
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
    let geometry: Vec<EnumValue<match_group::Geometry>> = match level {
        MatchLevel::Minimal => vec![
            EnumValue::from(match_group::Geometry::END_DUMMIES),
            EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
        ],
        MatchLevel::Moderate => vec![
            EnumValue::from(match_group::Geometry::COMMON_CENTROID),
            EnumValue::from(match_group::Geometry::END_DUMMIES),
            EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
            EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
        ],
        MatchLevel::Precise => vec![
            EnumValue::from(match_group::Geometry::COMMON_CENTROID),
            EnumValue::from(match_group::Geometry::END_DUMMIES),
            EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
            EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
            EnumValue::from(match_group::Geometry::NO_UNRELATED_CONDUCTORS),
        ],
    };
    let module = Module {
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
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M1".into(), "M2".into()],
                    geometry,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: name.into(),
        modules: vec![module],
        ..Default::default()
    }
}

fn placed_matched(level: MatchLevel, name: &str, tag: &str) -> (Drawing, Inputs) {
    let tech = fixture_tech("GF180MCUD");
    let package = matched_package(&tech, level, name);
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
            gaps: vec![exact_gap(0), exact_gap(1_000)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("stated_matched.stk")),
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
    place_inputs(inputs, tag)
}

fn switch_inputs() -> Inputs {
    let tech = tech_of("GF180MCUD");
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let module = Module {
        name: "switch".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("out", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("g", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["g".into(), "out".into(), "vss".into()],
            devices: vec![Device {
                name: "M0".into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "out".into(),
                    g: "g".into(),
                    s: "vss".into(),
                    b: "vss".into(),
                    cell: nmos.cell.clone(),
                    device_class: core.name.clone(),
                    polarity: EnumValue::from(Polarity::NMOS),
                    finger_width_nm: 2_000,
                    length_nm: nmos.min_length_nm,
                    fingers: 2,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "switch".into(),
                        left: vec!["M0".into()],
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
            gaps: vec![exact_gap(1_200)],
            ..Default::default()
        }],
        ..Default::default()
    };
    Inputs {
        source: Source::Diagram(PathBuf::from("stated_switch.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: Package {
            top: "switch".into(),
            modules: vec![module],
            ..Default::default()
        },
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    }
}

fn draw_inverter_cell() -> (Module, Library, Vec<u8>) {
    let tech = tech_of("GF180MCUD");
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let pmos = core.pmos.as_option().expect("core pmos");
    let nmos = core.nmos.as_option().expect("core nmos");
    let length_nm = pmos.min_length_nm.max(nmos.min_length_nm);
    let module = Module {
        name: "inverter_1um".into(),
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
                        finger_width_nm: 1_000,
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
                        finger_width_nm: 2_000,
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
    let statements = Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                nets: vec!["vdd".into()],
                why: Some(SINGLE_CUTS_WHY.into()),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("inverter_rows.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: Package {
            top: module.name.clone(),
            modules: vec![module.clone()],
            ..Default::default()
        },
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements,
    };
    let (mut drawing, mut inputs) = place_inputs(inputs, "inv_gf180");
    let graph = decode_graph("INVERTER_GRAPH");
    let expanded = Expanded {
        graph: MessageField::some(graph),
        open_layers: vec![OpenLayers {
            layers: vec!["m3".into(), "m4".into()],
            why: "a parent routes over it on m4 and lands on its pins on m3".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let diagram_path = temp_diagram_file("inv_gf180");
    let said = Said {
        block: "inv_gf180",
        name: "inverter.stk",
        path: diagram_path.as_os_str(),
        script: false,
    };
    let lowered = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[])
        .unwrap_or_else(|e| panic!("lower inverter: {:?}", e.failure));
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|e| panic!("apply inverter: {:?}", e.failure));
    draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
        .unwrap_or_else(|e| panic!("said inverter: {:?}", e.failure));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "inverter finish failed: {failure:?}");
    assert!(
        checked.refusal.is_none(),
        "inverter finish refused: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("inverter written");
    let bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .expect("--cells")
        .1
        .clone();
    let tree = Tree::read(bytes.clone()).expect("read inverter tree");
    assert_eq!(
        tree.geometry(0).open_layers,
        vec![OpenLayers {
            layers: vec!["m3".into(), "m4".into()],
            why: "a parent routes over it on m4 and lands on its pins on m3".into(),
            ..Default::default()
        }]
    );
    let library = Library::decode_from_slice(&bytes).expect("decode inverter library");
    (module, library, bytes)
}

fn with_inverter(tag: &str) -> (Drawing, Inputs, Rect, Rect) {
    let (inv_mod, inv_lib, inv_bytes) = draw_inverter_cell();
    let inv_tree = Tree::read(inv_bytes.clone()).expect("inverter tree");
    let inv_box = draw_finishing::cells::bounds(&inv_tree, 0)
        .expect("inverter bounds")
        .expect("non-empty inverter");

    let tech = tech_of("GF180MCUD");
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let parent = Module {
        name: "stated_parent".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("ina", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("out", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "ina".into(),
                "out".into(),
                "vdd".into(),
                "vss".into(),
                "z".into(),
            ],
            devices: vec![Device {
                name: "M1".into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "out".into(),
                    g: "ina".into(),
                    s: "vss".into(),
                    b: "vss".into(),
                    cell: nmos.cell.clone(),
                    device_class: core.name.clone(),
                    polarity: EnumValue::from(Polarity::NMOS),
                    finger_width_nm: 1_000,
                    length_nm: 1_000,
                    fingers: 2,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            instances: vec![Instance {
                name: "X1".into(),
                module: inv_mod.name.clone(),
                connections: vec![
                    Connection {
                        port: "a".into(),
                        net: "ina".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "y".into(),
                        net: "z".into(),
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
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into()],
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
            gaps: vec![exact_gap(1_000)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let children = Children::new([Child::new(
        inv_lib,
        inv_bytes,
        "//test:inverter".to_string(),
    )]);
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from("stated_pair.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package: Package {
            top: "stated_parent".into(),
            modules: vec![parent, inv_mod],
            ..Default::default()
        },
        children,
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let (drawing, inputs) = place_inputs(inputs, tag);
    let placed_msg = drawing
        .rows
        .native
        .as_ref()
        .expect("native")
        .placed()
        .expect("placed")
        .expect("decode placed");
    let pair_active = rect_of(placed_msg.placed_rows[0].active.as_option());
    (drawing, inputs, pair_active, inv_box)
}

fn column_rect(shapes: &[Shape], net: &str) -> Rect {
    Rect::bounding(
        shapes
            .iter()
            .filter(|s| s.layer == "m3" && s.net == net)
            .map(|s| rect_of(s.rect.as_option())),
    )
    .expect("m3 column")
}

fn beside_rect(shapes: &[Shape], victim: Rect, by: &str) -> Rect {
    shapes
        .iter()
        .filter(|s| s.layer == "m3" && s.net == by)
        .map(|s| rect_of(s.rect.as_option()))
        .filter(|r| r.x0 >= victim.x1)
        .min_by_key(|r| r.x0)
        .expect("shield right of column")
}

fn layout_refusal_words(result: Result<(), Refusal>) -> String {
    match result {
        Err(Refusal {
            failure: Failure::Refused(words),
            lowering: None,
            class,
        }) => {
            assert_eq!(
                class, "",
                "expected LayoutError refusal (class \"\"), got class {class:?}: {words}"
            );
            words
        }
        Err(other) => panic!(
            "expected LayoutError refusal without lowering record, got failure={:?} class={:?} \
             lowering={:?}",
            other.failure, other.class, other.lowering
        ),
        Ok(()) => panic!("expected refusal, succeeded"),
    }
}

fn metal_of(s: &Shape) -> Metal<'_> {
    Metal {
        layer: &s.layer,
        rect: rect_of(s.rect.as_option()),
        net: &s.net,
        relaxed_strip: s.relaxed_strip,
        layer_read: true,
        net_read: true,
    }
}

fn shape_msg(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(r),
        net: net.into(),
        source: EnumValue::from(ShapeSource::BLOCK),
        ..Default::default()
    }
}

// --- StateTest ---------------------------------------------------------------

#[test]
fn the_layout_refuses_what_it_cant_hold() {
    // Bypass protobuf decoding to test `Layout.state`'s own LayoutError refusal
    // on a self-shielding record (`statements::stating`), distinct from the
    // protobuf reader's `ValueError` refusal in `draw_lowering::state_of`.
    {
        let (mut drawing, inputs) = placed_stated("GF180MCUD", true, &[], "refuse_self_shield");
        let module = inputs
            .package
            .modules
            .iter()
            .find(|m| m.name == inputs.package.top)
            .expect("top module");
        let placed_msg = drawing
            .rows
            .native
            .as_ref()
            .expect("native")
            .placed()
            .expect("placed")
            .expect("decode placed");
        assert_eq!(placed_msg.placed_rows.len(), 3);
        let rows = [
            statements::Row {
                name: "top".into(),
                frame: String::new(),
                kind: statements::RowKind::Taps,
            },
            statements::Row {
                name: "pair".into(),
                frame: String::new(),
                kind: statements::RowKind::Transistors,
            },
            statements::Row {
                name: "other".into(),
                frame: String::new(),
                kind: statements::RowKind::Transistors,
            },
        ];
        let layout = statements::Layout {
            package: &inputs.package,
            module,
            tech: &inputs.tech,
            frozen: false,
            rows: Some(&rows),
            bare: false,
            lowerings: 0,
            cut: false,
        };
        let state_err = statements::stating(
            &layout,
            Vec::new(),
            vec![Stated::Shielded(RustShielded {
                net: "vss".into(),
                by: "vss".into(),
            })],
        )
        .expect("stating returns LayoutError, not a raised exception")
        .expect_err("self-shield must be refused by state");
        assert_eq!(
            state_err,
            "stated: shield(\"vss\", by=\"vss\"): a net can't shield itself; choose a supply or \
             ground"
        );
        // Through the protobuf message path, `from_message` refuses it earlier as ValueError.
        match state_on(&mut drawing, &inputs, vec![shield_stmt("vss", "vss")]) {
            Err(Refusal {
                failure: Failure::Refused(words),
                lowering: None,
                class: "ValueError",
            }) => assert_eq!(
                words,
                "shield(\"vss\", by=\"vss\"): a net can't shield itself; choose a supply or ground"
            ),
            Err(other) => panic!(
                "expected ValueError refusal from from_message, got failure={:?} class={:?} \
                 lowering={:?}",
                other.failure, other.class, other.lowering
            ),
            Ok(()) => panic!("expected ValueError refusal from from_message, succeeded"),
        }
    }

    let cases = [
        (
            shield_stmt("ina", "out"),
            "stated: shield(\"ina\", by=\"out\"): out is not a supply or ground port, which a \
             shield is",
        ),
        (
            clear_stmt(&["load"]),
            "stated: clear(\"load\"): no row named load; the rows are top, pair, other",
        ),
        (
            clear_stmt(&["top", "other"]),
            "stated: clear(\"top\", \"other\"): its rows aren't next to each other, as pair is \
             between them; name every row from the first to the last",
        ),
        (
            clear_stmt(&["top"]),
            "stated: clear(\"top\"): its rows hold no transistors, whose diffusion it keeps clear",
        ),
    ];
    for (i, (stmt, expected)) in cases.iter().enumerate() {
        let (mut drawing, inputs) = placed_stated("GF180MCUD", true, &[], &format!("refuse_{i}"));
        let words = layout_refusal_words(state_on(&mut drawing, &inputs, vec![stmt.clone()]));
        assert_eq!(words, *expected, "case {i}");
    }
}

#[test]
fn a_net_is_shielded_by_one_net() {
    let (mut drawing, inputs) = placed_stated("GF180MCUD", true, &[], "shield_one");
    state_on(&mut drawing, &inputs, vec![shield_stmt("ina", "vss")])
        .unwrap_or_else(|e| panic!("first shield ok: {:?}", e.failure));
    // The same statement again is the one statement.
    state_on(&mut drawing, &inputs, vec![shield_stmt("ina", "vss")])
        .unwrap_or_else(|e| panic!("same shield ok: {:?}", e.failure));
    assert_eq!(drawing.statements.len(), 1);
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![shield_stmt("ina", "vdd")],
    ));
    assert_eq!(
        err,
        "stated: shield(\"ina\", by=\"vdd\"): ina is already shielded by vss"
    );

    let (mut drawing, inputs) = placed_stated("GF180MCUD", true, &[], "shield_one_call");
    let words = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![shield_stmt("out", "vss"), shield_stmt("out", "vdd")],
    ));
    assert_eq!(
        words,
        "stated: shield(\"out\", by=\"vdd\"): out is already shielded by vss"
    );
}

#[test]
fn a_spacing_names_the_schematics_nets() {
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "spacing_unknown");
    let words = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![spacing_stmt(&["clk"], &["ina"], 2)],
    ));
    assert_eq!(
        words,
        "stated: spacing(\"clk\", \"ina\", times=2): clk is not a net of stated"
    );
}

#[test]
fn a_net_isnt_spaced_from_its_own_shield() {
    let body = "spacing(\"ina\", \"vss\", times=2): vss shields ina (shield(\"ina\", \
        by=\"vss\")) within room for another wire of it, which a spacing of \
        the two contradicts once it asks for that room (from 3 times the \
        least spacing, where a layer's wires are as wide as its spacing) and \
        short of it narrows: state one or the other";
    let expected = format!("stated: {body}");
    // Shield then spacing.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "space_shield_1");
    state_on(&mut drawing, &inputs, vec![shield_stmt("ina", "vss")])
        .unwrap_or_else(|e| panic!("shield ok: {:?}", e.failure));
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![spacing_stmt(&["ina"], &["vss"], 2)],
    ));
    assert_eq!(err, expected);

    // Spacing then shield.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "space_shield_2");
    state_on(
        &mut drawing,
        &inputs,
        vec![spacing_stmt(&["ina"], &["vss"], 2)],
    )
    .unwrap_or_else(|e| panic!("space ok: {:?}", e.failure));
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![shield_stmt("ina", "vss")],
    ));
    assert_eq!(err, expected);

    // Both in one call.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "space_shield_one_call");
    let words = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![
            shield_stmt("ina", "vss"),
            spacing_stmt(&["ina", "out"], &["vss"], 2),
        ],
    ));
    assert_eq!(
        words,
        expected.replace(
            "spacing(\"ina\", \"vss\"",
            "spacing((\"ina\", \"out\"), \"vss\""
        )
    );

    // Another net may be spaced from the shield.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "space_shield_other");
    state_on(
        &mut drawing,
        &inputs,
        vec![
            shield_stmt("ina", "vss"),
            spacing_stmt(&["out"], &["vss"], 2),
        ],
    )
    .unwrap_or_else(|e| panic!("unrelated net ok: {:?}", e.failure));
    assert_eq!(drawing.statements.len(), 2);

    // A shielded net that sorts after its shield, x after vdd.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", true, &[], "space_shield_sort");
    let words = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![shield_stmt("x", "vdd"), spacing_stmt(&["vdd"], &["x"], 2)],
    ));
    assert_eq!(
        words,
        "stated: spacing(\"vdd\", \"x\", times=2): vdd shields x (shield(\"x\", by=\"vdd\")) \
         within room for another wire of it, which a spacing of the two contradicts once it asks \
         for that room (from 3 times the least spacing, where a layer's wires are as wide as its \
         spacing) and short of it narrows: state one or the other"
    );

    // The routing IR's spacing, which the lowering keeps, too.
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "space_shield_ir");
    let mut graph = decode_graph("SHIELDED");
    graph.spacings.push(Spacing {
        name: "apart".into(),
        a: vec!["ina".into()],
        b: vec!["vss".into()],
        times: 2,
        ..Default::default()
    });
    let refusal = lower_and_apply(
        &mut drawing,
        &inputs,
        graph,
        vec![shield_stmt("ina", "vss")],
        "space_shield_ir",
    )
    .expect_err("expected refusal from lowering");
    assert_eq!(refusal.class, "");
    let Failure::Refused(words) = refusal.failure else {
        panic!("expected Failure::Refused, got {:?}", refusal.failure);
    };
    let low = refusal.lowering.expect("expected LoweringRefusal");
    match low.failure {
        Some(LoweringFailure {
            failure: Some(lowering_failure::Failure::Refused(refused)),
            ..
        }) => {
            assert_eq!(
                refused.kind.as_known(),
                Some(lowering_refused::Kind::REQUEST)
            );
        }
        other => panic!("expected lowering Refused(REQUEST), got {other:?}"),
    }
    assert_eq!(words, format!("spacing apart: {body}"));
}

#[test]
fn it_states_none_of_them_if_one_cant_hold() {
    let (mut drawing, mut inputs) = placed_stated("GF180MCUD", false, &[], "atomic_state");
    let words = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![clear_stmt(&["pair"]), clear_stmt(&["load"])],
    ));
    assert_eq!(
        words,
        "stated: clear(\"load\"): no row named load; the rows are top, pair, other"
    );
    assert!(
        drawing.statements.is_empty(),
        "failed stating must leave drawing statements empty"
    );
    // So finish doesn't check the pair kept clear.
    let graph = decode_graph("SHIELDED");
    lower_and_apply(&mut drawing, &inputs, graph, Vec::new(), "atomic_state")
        .unwrap_or_else(|e| panic!("lower SHIELDED: {:?}", e.failure));
    let placed_msg = drawing
        .rows
        .native
        .as_ref()
        .expect("native")
        .placed()
        .expect("placed")
        .expect("decode placed");
    let pair_active = rect_of(placed_msg.placed_rows[1].active.as_option());
    drawing.cell.shapes.push(shape_msg("m4", pair_active, "y"));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert!(
        !checked
            .steps
            .iter()
            .any(|(step, _)| *step == "stated_techniques"),
        "stated_techniques should not run without statements: {:?}",
        checked.steps
    );
    let refusal = checked.refusal.expect("m4 of y causes open/unconnected");
    assert!(!refusal.contains("clear("), "{refusal}");
}

#[test]
fn refuses_stating_without_placed_rows() {
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "before_rows");
    drawing.rows.native = None;
    let err =
        state_on(&mut drawing, &inputs, vec![clear_stmt(&["pair"])]).expect_err("no rows placed");
    assert_eq!(err.class, "");
    assert!(err.lowering.is_none());
    assert!(
        matches!(&err.failure, Failure::Unread(msg) if msg == "no rows placed"),
        "expected Failure::Unread(\"no rows placed\"), got {:?}",
        err.failure
    );
    // `draw_lowering::state` always runs before `finish` (`frozen: false`);
    // post-finish freezing is checked on `statements::stating` in
    // `statements/state_tests.rs` and on Python `Layout` in
    // `stated_techniques_test.py`.
}

#[test]
fn the_layout_refuses_same_metal_members_that_arent_a_group_asking_for_it() {
    let cases = [
        (
            MatchLevel::Moderate,
            "kept",
            vec!["M1", "M9"],
            "kept: same_metal(\"M1\", \"M9\", coverage=\"none\"): M9 is not a MOSFET of kept",
        ),
        (
            MatchLevel::Moderate,
            "kept",
            vec!["M1", "M3"],
            "kept: same_metal(\"M1\", \"M3\", coverage=\"none\"): M1 and M3 aren't a matched \
             group of kept's, whose intent it serves",
        ),
        (
            MatchLevel::Minimal,
            "unkept",
            vec!["M1", "M2"],
            "unkept: same_metal(\"M1\", \"M2\", coverage=\"none\"): the group M1/M2 doesn't ask \
             for the same metal (EqualMetalCoverage, which the moderate and precise presets \
             include), the intent that it serves",
        ),
    ];
    for (i, (level, name, members, expected)) in cases.iter().enumerate() {
        let (mut drawing, inputs) = placed_matched(*level, name, &format!("sm_refuse_{i}"));
        let words = layout_refusal_words(state_on(
            &mut drawing,
            &inputs,
            vec![same_metal_stmt(members, same_metal::Coverage::NONE)],
        ));
        assert_eq!(words, *expected, "case {i}");
    }
}

#[test]
fn the_layout_refuses_a_waivers_members_that_arent_one_such_group() {
    let cases = [
        (
            MatchLevel::Precise,
            "unrelated",
            vec!["M1", "M3"],
            format!(
                "unrelated: allow_unrelated_conductors('M1', 'M3', why='{WHY}'): its devices \
                 aren't all the members of one matched group of unrelated's that asks for no \
                 unrelated conductors (those that do: M1/M2)"
            ),
        ),
        (
            MatchLevel::Precise,
            "unrelated",
            vec!["M1", "M2", "M3"],
            format!(
                "unrelated: allow_unrelated_conductors('M1', 'M2', 'M3', why='{WHY}'): its \
                 devices aren't all the members of one matched group of unrelated's that asks \
                 for no unrelated conductors (those that do: M1/M2)"
            ),
        ),
        (
            MatchLevel::Moderate,
            "related",
            vec!["M1", "M2"],
            format!(
                "related: allow_unrelated_conductors('M1', 'M2', why='{WHY}'): its devices \
                 aren't all the members of one matched group of related's that asks for no \
                 unrelated conductors (those that do: none)"
            ),
        ),
    ];
    for (i, (level, name, members, expected)) in cases.iter().enumerate() {
        let (mut drawing, inputs) = placed_matched(*level, name, &format!("waiver_refuse_{i}"));
        let words = layout_refusal_words(state_on(
            &mut drawing,
            &inputs,
            vec![allow_unrelated_stmt(members, WHY)],
        ));
        assert_eq!(words, *expected, "case {i}");
    }
}

#[test]
fn the_cell_records_a_waiver() {
    let (mut drawing, mut inputs) =
        placed_matched(MatchLevel::Precise, "unrelated", "waiver_record");
    let graph = decode_graph("UNRELATED_FIXED");
    lower_and_apply(
        &mut drawing,
        &inputs,
        graph,
        vec![allow_unrelated_stmt(&["M1", "M2"], WHY)],
        "waiver_record",
    )
    .unwrap_or_else(|e| panic!("lower UNRELATED_FIXED: {:?}", e.failure));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(
        checked.refusal.is_none(),
        "finish refused: {:?}",
        checked.refusal
    );
    assert_eq!(drawing.cell.allow_unrelated_conductors.len(), 1);
    let recorded = &drawing.cell.allow_unrelated_conductors[0];
    assert_eq!(recorded.members, vec!["M1", "M2"]);
    assert_eq!(recorded.why, WHY);

    let written = checked.written.expect("written files");
    let bytes = &written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .expect("--cells")
        .1;
    let tree = Tree::read(bytes.clone()).expect("read cell tree");
    assert_eq!(
        tree.geometry(0).allow_unrelated_conductors,
        drawing.cell.allow_unrelated_conductors
    );
}

// --- AlikeTest ---------------------------------------------------------------

#[test]
fn gaps_held_equal_are_two_adjacent_rows_each() {
    let why = "the test's subject";
    let cases = [
        (
            [("top", "pair"), ("top", "other")],
            "stated: alike(('top', 'pair'), ('top', 'other'), why=\"the test's subject\"): top \
             and other aren't two adjacent rows of one frame, the first above the second",
        ),
        (
            [("top", "pair"), ("other", "pair")],
            "stated: alike(('top', 'pair'), ('other', 'pair'), why=\"the test's subject\"): \
             other and pair aren't two adjacent rows of one frame, the first above the second",
        ),
        (
            [("top", "pair"), ("pair", "e")],
            "stated: alike(('top', 'pair'), ('pair', 'e'), why=\"the test's subject\"): pair \
             and e aren't two adjacent rows of one frame, the first above the second",
        ),
    ];
    for (i, (gaps, expected)) in cases.iter().enumerate() {
        let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], &format!("alike_{i}"));
        let words =
            layout_refusal_words(state_on(&mut drawing, &inputs, vec![alike_stmt(gaps, why)]));
        assert_eq!(words, *expected, "case {i}");
    }
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "alike_ok");
    state_on(
        &mut drawing,
        &inputs,
        vec![alike_stmt(&[("top", "pair"), ("pair", "other")], why)],
    )
    .unwrap_or_else(|e| panic!("adjacent gaps accepted: {:?}", e.failure));
    assert_eq!(drawing.statements.len(), 1);
}

// --- LoweringTest ------------------------------------------------------------

#[test]
fn the_lowering_keeps_the_distance_where_the_nets_face() {
    let cases = [
        (
            "GF180MCUD",
            Rect::new(-1930, -470, 2150, 8440),
            "spacing(\"ina\", \"vss\", times=2): ina's m2 at (-0.26, 5.185)-(0.26, 5.215) um and \
             vss's at (-1.135, 4.815)-(2.075, 4.83) um are 0.355 um apart, less than 0.56 um, 2 \
             times m2's least spacing (15 more pairs on m2)",
            "spacing(\"ina\", \"vss\", times=2): ina's m3 at (-0.275, 5.165)-(0.275, 5.545) um \
             and vss's at (-1.21, 4.485)-(-0.78, 4.865) um are 0.505 um apart, less than 0.56 um, \
             2 times m3's least spacing (1 more pair on m3)",
        ),
        (
            "SKY130A",
            Rect::new(-1530, -505, 1780, 8085),
            "spacing(\"ina\", \"vss\", times=2): ina's m2 at (-0.185, 4.71)-(0.185, 4.99) um and \
             vss's at (-0.7, 4.36)-(1.665, 4.5) um are 0.21 um apart, less than 0.28 um, 2 times \
             m2's least spacing (2 more pairs on m2)",
            "spacing(\"ina\", \"vss\", times=2): ina's m3 at (-0.165, 4.685)-(0.165, 5.015) um \
             and vss's at (-0.795, 4.265)-(-0.465, 4.595) um are 0.3 um apart, less than 0.6 um, \
             2 times m3's least spacing (15 more pairs on m3)",
        ),
    ];
    for (pdk_env, expected_box, expected_plain_m2, expected_plain_m3) in cases {
        let mut plain_box = None;
        let mut wide_box = None;
        let mut plain_m2 = Vec::new();
        let mut plain_m3 = Vec::new();
        for spaced in [false, true] {
            let tag = format!("lower_dist_{pdk_env}_{spaced}");
            let (mut drawing, mut inputs) = placed_stated(pdk_env, false, &["ina", "vss"], &tag);
            let mut graph = decode_graph("SHIELDED");
            let mut stmts = Vec::new();
            if spaced {
                graph.spacings.push(graph_spaced(2));
                stmts.push(spacing_stmt(&["ina"], &["vss"], 2));
            }
            lower_and_apply(&mut drawing, &inputs, graph, stmts, &tag)
                .unwrap_or_else(|e| panic!("lower {tag}: {:?}", e.failure));
            let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
            assert!(failure.is_none(), "{tag} finish failed: {failure:?}");
            assert!(
                checked.refusal.is_none(),
                "{tag} finish refused: {:?}",
                checked.refusal
            );
            let written = checked.written.as_ref().expect("written files");
            let bytes = &written
                .files
                .iter()
                .find(|(flag, _)| *flag == "--cells")
                .expect("--cells")
                .1;
            let tree = Tree::read(bytes.clone()).expect("read cell tree");
            let bbox = draw_finishing::cells::bounds(&tree, 0)
                .expect("cell bounds")
                .expect("non-empty cell");
            if spaced {
                assert_eq!(
                    step_problems(&checked, "spaced"),
                    &[] as &[String],
                    "{pdk_env} wide must hold spacing"
                );
                wide_box = Some(bbox);
            } else {
                plain_box = Some(bbox);
                // Check the unspaced drawing against spacing("ina", "vss", times=2)
                // on m2 and m3 separately via production `unspaced_nets` to prove both
                // layers stood nearer than twice their spacing before lowering with it.
                let stated = [RustSpaced {
                    a: vec!["ina".into()],
                    b: vec!["vss".into()],
                    times: 2,
                }];
                let mut words = |k: usize| -> Result<String, Infallible> {
                    Ok(Stated::Spaced(stated[k].clone()).to_string())
                };
                let m2_shapes: Vec<Metal<'_>> = drawing
                    .cell
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "m2")
                    .map(metal_of)
                    .collect();
                plain_m2 = techniques::stated_metal::unspaced_nets(
                    &inputs.tech,
                    &m2_shapes,
                    &stated,
                    &mut words,
                )
                .expect("unspaced m2");
                let m3_shapes: Vec<Metal<'_>> = drawing
                    .cell
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "m3")
                    .map(metal_of)
                    .collect();
                plain_m3 = techniques::stated_metal::unspaced_nets(
                    &inputs.tech,
                    &m3_shapes,
                    &stated,
                    &mut words,
                )
                .expect("unspaced m3");
            }
        }
        assert_eq!(plain_box, wide_box, "{pdk_env}: cell box changed");
        assert_eq!(
            (plain_box.unwrap(), plain_m2, plain_m3),
            (
                expected_box,
                vec![expected_plain_m2.into()],
                vec![expected_plain_m3.into()],
            ),
            "{pdk_env}"
        );
    }
}

#[test]
fn a_distance_that_cant_fit_names_the_spacing_in_the_conflict() {
    let (mut drawing, inputs) = placed_stated("GF180MCUD", false, &[], "conflict_spacing");
    let mut graph = decode_graph("SHIELDED");
    graph.spacings.push(graph_spaced(20));
    let refusal = lower_and_apply(
        &mut drawing,
        &inputs,
        graph,
        vec![spacing_stmt(&["ina"], &["vss"], 20)],
        "conflict_spacing",
    )
    .expect_err("infeasible spacing must refuse");
    assert_eq!(refusal.class, "");
    let Failure::Refused(words) = refusal.failure else {
        panic!("expected Failure::Refused, got {:?}", refusal.failure);
    };
    let low = refusal.lowering.expect("expected LoweringRefusal");
    let conflict = match low.failure {
        Some(LoweringFailure {
            failure: Some(lowering_failure::Failure::Conflict(cf)),
            ..
        }) => cf.conflict.as_option().cloned().expect("Conflict payload"),
        other => panic!("expected Conflict failure, got {other:?}"),
    };
    assert!(
        conflict
            .rows
            .iter()
            .any(|row| row.reason.contains("spacing(\"ina\", \"vss\", times=20)")),
        "expected Conflict row naming spacing(\"ina\", \"vss\", times=20), got {:?}",
        conflict.rows
    );
    assert_eq!(
        words,
        "contradictory geometry constraints: these 6 can't all hold, as they add up to 0 >= 4.715 \
         um:\n\
         \x20 top.landing.pin: native m1 pin window lower x: top.landing.pin.x >= -1.57 um\n\
         \x20 top.landing at top.landing.pin: top.landing.x = top.landing.pin.x\n\
         \x20 wire.S.top-high+3: up alignment: via.S.high+3.x = top.landing.x\n\
         \x20 order.wire.S.top-high+3.pair.ina.gate.access.via: wire.S.top-high+3 left of \
         pair.ina.gate.access.via on m3, keeping the room of via.S.high+3's end pad on m3, which \
         no_end_pads('vss', layers='m3', at='via.S.high+3', why=...) would release, 5.6 um apart \
         on m3 by spacing(\"ina\", \"vss\", times=20): pair.ina.gate.access.via.x >= \
         via.S.high+3.x + 6.285 um\n\
         \x20 pair.ina.gate.access.escape: up alignment: pair.ina.gate.0.x = \
         pair.ina.gate.access.via.x\n\
         \x20 pair.ina.gate.0: native m1 pin window upper x: pair.ina.gate.0.x <= 0 um"
    );
}

// --- FinishTest --------------------------------------------------------------

#[test]
fn the_drawn_cell_holds_what_is_stated() {
    for pdk_env in PDKS {
        let (mut drawing, mut inputs) = drawn_shielded(pdk_env, &format!("holds_{pdk_env}"));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(
            checked.refusal.is_none(),
            "{pdk_env}: {:?}",
            checked.refusal
        );
    }
}

#[test]
fn a_shield_lands_through_contacts_strapped_to_a_rail() {
    for pdk_env in PDKS {
        let tag = format!("strapped_{pdk_env}");
        let (mut drawing, mut inputs) = placed_stated(pdk_env, false, &[], &tag);
        let graph = decode_graph("SHIELDED_STRAPPED");
        lower_and_apply(
            &mut drawing,
            &inputs,
            graph,
            vec![shield_stmt("ina", "vss")],
            &tag,
        )
        .unwrap_or_else(|e| panic!("lower STRAPPED: {:?}", e.failure));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(
            checked.refusal.is_none(),
            "{pdk_env}: {:?}",
            checked.refusal
        );
    }
}

#[test]
fn metal_of_another_net_between_a_column_and_its_shield() {
    struct BetweenCase {
        pdk_env: &'static str,
        right_shield_x: (i64, i64),
        expected: &'static str,
    }
    let cases = [
        BetweenCase {
            pdk_env: "GF180MCUD",
            right_shield_x: (710, 1510),
            expected: "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has out's m3 \
                       nearest on its right, at x = 0.555 um, from y = 5.22 to 6.68 um, not vss's",
        },
        BetweenCase {
            pdk_env: "SKY130A",
            right_shield_x: (465, 1195),
            expected: "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has out's m3 \
                       nearest on its right, at x = 0.315 um, from y = 4.685 to 6.235 um, not \
                       vss's",
        },
    ];
    for BetweenCase {
        pdk_env,
        right_shield_x,
        expected,
    } in cases
    {
        let (mut drawing, mut inputs) = drawn_shielded(pdk_env, &format!("between_{pdk_env}"));
        let victim = column_rect(&drawing.cell.shapes, "ina");
        let right = beside_rect(&drawing.cell.shapes, victim, "vss");
        assert_eq!(
            (right.x0, right.x1),
            right_shield_x,
            "{pdk_env}: right shield x"
        );
        let grid = inputs.tech.grid();
        let between = Rect::new(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1);
        drawing.cell.shapes.push(shape_msg("m3", between, "out"));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(checked.refusal.is_some(), "{pdk_env}: expected refusal");
        assert_eq!(
            step_problems(&checked, "stated_techniques"),
            &[expected],
            "{pdk_env}"
        );
    }
}

#[test]
fn another_nets_column_on_a_neighbouring_layer() {
    for pdk_env in PDKS {
        let (mut drawing, mut inputs) = drawn_shielded(pdk_env, &format!("neighbour_{pdk_env}"));
        let grid = inputs.tech.grid();
        let victim = column_rect(&drawing.cell.shapes, "ina");
        let right = beside_rect(&drawing.cell.shapes, victim, "vss");
        let column = format!(
            "shield(\"ina\", by=\"vss\"): ina's m3 column at x = {} um",
            um(victim.cx())
        );
        let stated = [RustShielded {
            net: "ina".into(),
            by: "vss".into(),
        }];
        let mut over = drawing.cell.shapes.clone();
        over.push(shape_msg("m4", victim, "out"));
        let over_shapes: Vec<spacing::Shape<'_>> = over
            .iter()
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: rect_of(s.rect.as_option()),
                net: &s.net,
            })
            .collect();
        let pins: Vec<statements::Pin<'_>> = drawing
            .cell
            .pins
            .iter()
            .map(|p| statements::Pin {
                net: &p.net,
                layer: &p.layer,
                rect: rect_of(p.rect.as_option()),
            })
            .collect();
        assert_eq!(
            statements::unshielded_columns(&inputs.tech, &over_shapes, &pins, &stated)
                .expect("unshielded_columns"),
            vec![format!(
                "{column} has out's m4 column over it from y = {} to {} um",
                um(victim.y0),
                um(victim.y1),
            )]
        );
        let gap = Rect::new(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1);
        drawing.cell.shapes.push(shape_msg("m4", gap, "x"));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(checked.refusal.is_some(), "{pdk_env}: expected refusal");
        assert_eq!(
            step_problems(&checked, "stated_techniques"),
            &[format!(
                "{column} has x's m4 column between it and vss's m3 on its right, from y = {} to \
                 {} um",
                um(victim.y0),
                um(victim.y1),
            )],
            "{pdk_env}"
        );
    }
}

fn to_spacing(list: &[Shape]) -> Vec<spacing::Shape<'_>> {
    list.iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: rect_of(s.rect.as_option()),
            net: &s.net,
        })
        .collect()
}

fn to_pins(list: &[Pin]) -> Vec<statements::Pin<'_>> {
    list.iter()
        .map(|p| statements::Pin {
            net: &p.net,
            layer: &p.layer,
            rect: rect_of(p.rect.as_option()),
        })
        .collect()
}

#[test]
fn a_shield_missing_far_or_cut_off_from_its_rail_and_pin() {
    struct ShieldCase {
        pdk_env: &'static str,
        missing: &'static [&'static str],
        moved: &'static [&'static str],
        unlanded: &'static [&'static str],
    }
    let cases = [
        ShieldCase {
            pdk_env: "GF180MCUD",
            missing: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has no m3 on its right \
                 from y = 5.22 to 6.68 um, where vss's should be",
            ],
            moved: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 right, at x = 1.95 um, from y = 5.22 to 6.68 um, 1.67 um from it, where another \
                 m3 wire fits between (from 0.84 um)",
            ],
            unlanded: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 left, at x = -1.11 um, from y = 5.22 to 6.68 um, which joins neither vss's tap \
                 rail nor its pin through metal",
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 right, at x = 1.11 um, from y = 5.22 to 6.68 um, which joins neither vss's tap \
                 rail nor its pin through metal",
            ],
        },
        ShieldCase {
            pdk_env: "SKY130A",
            missing: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 right, at x = 1.66 um, from y = 4.685 to 4.795 um, 1.33 um from it, where \
                 another m3 wire fits between (from 0.9 um)",
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has no m3 on its right \
                 from y = 4.795 to 6.235 um, where vss's should be",
            ],
            moved: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 right, at x = 1.66 um, from y = 4.685 to 6.235 um, 1.33 um from it, where \
                 another m3 wire fits between (from 0.9 um)",
            ],
            unlanded: &[
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 left, at x = -0.83 um, from y = 4.685 to 6.235 um, which joins neither vss's tap \
                 rail nor its pin through metal",
                "shield(\"ina\", by=\"vss\"): ina's m3 column at x = 0 um has vss's m3 on its \
                 right, at x = 0.83 um, from y = 4.685 to 6.235 um, which joins neither vss's tap \
                 rail nor its pin through metal",
            ],
        },
    ];
    for ShieldCase {
        pdk_env,
        missing: expected_missing,
        moved: expected_moved,
        unlanded: expected_unlanded,
    } in cases
    {
        let (drawing, inputs) = drawn_shielded(pdk_env, &format!("shield_faults_{pdk_env}"));
        let tech = &inputs.tech;
        let shapes = &drawing.cell.shapes;
        let stated = [RustShielded {
            net: "ina".into(),
            by: "vss".into(),
        }];
        assert_eq!(
            statements::unshielded_columns(
                tech,
                &to_spacing(shapes),
                &to_pins(&drawing.cell.pins),
                &stated
            )
            .expect("clean"),
            Vec::<String>::new()
        );
        let victim = column_rect(shapes, "ina");
        let right = beside_rect(shapes, victim, "vss");
        let t = right.x0 + right.x1;
        let of_t = |s: &Shape| -> bool {
            let r = rect_of(s.rect.as_option());
            s.layer == "m3" && s.net == "vss" && r.x0 + r.x1 == t
        };
        // Without the shield's column on the right, T.
        let missing: Vec<Shape> = shapes.iter().filter(|s| !of_t(s)).cloned().collect();
        let found_missing = statements::unshielded_columns(
            tech,
            &to_spacing(&missing),
            &to_pins(&drawing.cell.pins),
            &stated,
        )
        .expect("missing T");
        // T moved right by room for another wire, landed by a pin.
        let room = tech.width("m3").expect("m3 width") + 2 * tech.space("m3", None).expect("m3 sp");
        let moved: Vec<Shape> = shapes
            .iter()
            .map(|s| {
                if of_t(s) {
                    let r = rect_of(s.rect.as_option());
                    shape_msg(
                        &s.layer,
                        Rect::new(r.x0 + room, r.y0, r.x1 + room, r.y1),
                        &s.net,
                    )
                } else {
                    s.clone()
                }
            })
            .collect();
        let far = Rect::bounding(
            moved
                .iter()
                .zip(shapes.iter())
                .filter(|(_, was)| of_t(was))
                .map(|(s, _)| rect_of(s.rect.as_option())),
        )
        .expect("far bbox");
        let mut pins_with_far = drawing.cell.pins.clone();
        pins_with_far.push(Pin {
            net: "vss".into(),
            layer: "m3".into(),
            rect: rect_msg(far),
            ..Default::default()
        });
        let found_moved = statements::unshielded_columns(
            tech,
            &to_spacing(&moved),
            &to_pins(&pins_with_far),
            &stated,
        )
        .expect("moved T");
        // Without the vias that land the shields on the top tap's rail.
        let tap_rect = shapes
            .iter()
            .find(|s| s.layer == "tap")
            .map(|s| rect_of(s.rect.as_option()))
            .expect("tap shape");
        let unlanded: Vec<Shape> = shapes
            .iter()
            .filter(|s| !(tech.is_cut(&s.layer) && rect_of(s.rect.as_option()).overlaps(&tap_rect)))
            .cloned()
            .collect();
        assert_eq!(
            statements::unshielded_columns(
                tech,
                &to_spacing(&unlanded),
                &to_pins(&drawing.cell.pins),
                &stated
            )
            .expect("unlanded with pin"),
            Vec::<String>::new()
        );
        let found_unlanded =
            statements::unshielded_columns(tech, &to_spacing(&unlanded), &[], &stated)
                .expect("unlanded without pins");
        let to_strs = |v: &[&str]| -> Vec<String> { v.iter().map(|s| (*s).to_string()).collect() };
        assert_eq!(
            (found_missing, found_moved, found_unlanded),
            (
                to_strs(expected_missing),
                to_strs(expected_moved),
                to_strs(expected_unlanded)
            ),
            "{pdk_env}"
        );
    }
}

#[test]
fn metal_nearer_than_a_spacing_asks() {
    let cases = [
        (
            "GF180MCUD",
            "spacing(\"ina\", \"vss\", times=2): ina's m3 at (-0.14, 5.66)-(0.14, 6.56) um and \
             vss's at (0.42, 5.66)-(0.7, 5.94) um are 0.28 um apart, less than 0.56 um, 2 times \
             m3's least spacing (1 more pair on m3)",
        ),
        (
            "SKY130A",
            "spacing(\"ina\", \"vss\", times=2): ina's m3 at (-0.165, 5.225)-(0.165, 5.955) um \
             and vss's at (0.465, 5.225)-(0.765, 5.525) um are 0.3 um apart, less than 0.6 um, 2 \
             times m3's least spacing (3 more pairs on m3)",
        ),
    ];
    for (pdk_env, expected) in cases {
        let tag = format!("nearer_{pdk_env}");
        let (mut drawing, mut inputs) = placed_stated(pdk_env, false, &[], &tag);
        let mut graph = decode_graph("SHIELDED");
        graph.spacings.push(graph_spaced(2));
        lower_and_apply(
            &mut drawing,
            &inputs,
            graph,
            vec![spacing_stmt(&["ina"], &["vss"], 2)],
            &tag,
        )
        .unwrap_or_else(|e| panic!("lower spaced: {:?}", e.failure));
        let victim = column_rect(&drawing.cell.shapes, "ina");
        let space = inputs.tech.space("m3", None).expect("m3 space");
        let width = inputs.tech.width("m3").expect("m3 width");
        let near = Rect::new(
            victim.x1 + space,
            victim.y0,
            victim.x1 + space + width,
            victim.y0 + width,
        );
        drawing.cell.shapes.push(shape_msg("m3", near, "vss"));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(checked.refusal.is_some(), "{pdk_env}: expected refusal");
        assert_eq!(step_problems(&checked, "spaced"), &[expected], "{pdk_env}");
    }
}

#[test]
fn a_spacing_of_nets_without_metal_from_m2_up_is_named() {
    let tech = fixture_tech("GF180MCUD");
    let stated = [RustSpaced {
        a: vec!["a".into()],
        b: vec!["b".into()],
        times: 2,
    }];
    let mut words = |k: usize| -> Result<String, Infallible> {
        Ok(Stated::Spaced(stated[k].clone()).to_string())
    };
    let s_m1 = shape_msg("m1", Rect::new(0, 0, 1_000, 280), "a");
    let s_m3 = shape_msg("m3", Rect::new(0, 0, 280, 1_000), "b");
    let found = techniques::stated_metal::unspaced_nets(
        &tech,
        &[metal_of(&s_m1), metal_of(&s_m3)],
        &stated,
        &mut words,
    )
    .expect("unspaced_nets");
    assert_eq!(
        found,
        vec!["spacing(\"a\", \"b\", times=2): a has no metal on m2, m3, m4, m5 to keep apart"]
    );
    let s_m2 = shape_msg("m2", Rect::new(0, 0, 1_000, 280), "a");
    let found = techniques::stated_metal::unspaced_nets(
        &tech,
        &[metal_of(&s_m2), metal_of(&s_m3)],
        &stated,
        &mut words,
    )
    .expect("unspaced_nets");
    assert_eq!(
        found,
        vec![
            "spacing(\"a\", \"b\", times=2): a and b have metal on no layer alike \
             (m2, against m3), so it keeps nothing apart"
        ]
    );
}

#[test]
fn metal_of_a_placed_block_nearer_than_a_spacing_asks() {
    let (mut drawing, mut inputs, _, _) = with_inverter("placed_spacing");
    state_on(
        &mut drawing,
        &inputs,
        vec![spacing_stmt(&["vdd"], &["z"], 20)],
    )
    .unwrap_or_else(|e| panic!("state spacing: {:?}", e.failure));
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: "inverter_1um".into(),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(checked.refusal.is_some(), "spacing in child refused");
    assert_eq!(
        step_problems(&checked, "spaced"),
        &[
            "spacing(\"vdd\", \"z\", times=20): vdd's m2 at (-0.655, 6.285)-(-0.135, 6.3) um and \
             z's at (0.2, 4.53)-(0.6, 4.875) um are 1.41 um apart, less than 5.6 um, 20 times \
             m2's least spacing (35 more pairs on m2)",
            "spacing(\"vdd\", \"z\", times=20): vdd's m3 at (-0.255, -0.16)-(-0.24, 6.78) um and \
             z's at (0.185, 0.7)-(0.615, 1.08) um are 0.425 um apart, less than 5.6 um, 20 times \
             m3's least spacing (65 more pairs on m3)",
        ]
    );
}

#[test]
fn metal_of_another_net_over_a_row_kept_clear() {
    for pdk_env in PDKS {
        let (mut drawing, mut inputs) = drawn_shielded(pdk_env, &format!("over_clear_{pdk_env}"));
        let placed_msg = drawing
            .rows
            .native
            .as_ref()
            .expect("native")
            .placed()
            .expect("placed")
            .expect("decode placed");
        let pair_active = rect_of(placed_msg.placed_rows[1].active.as_option());
        drawing.cell.shapes.push(shape_msg("m4", pair_active, "y"));
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{pdk_env}: {failure:?}");
        assert!(checked.refusal.is_some(), "{pdk_env}: expected refusal");
        assert_eq!(
            step_problems(&checked, "stated_techniques"),
            &[format!(
                "clear(\"pair\"): m4 of y crosses its span, its rows' diffusion from x = {} to {} \
                 um and its rows from y = {} to {} um, where only its own nets' metal may",
                um(pair_active.x0),
                um(pair_active.x1),
                um(pair_active.y0),
                um(pair_active.y1),
            )],
            "{pdk_env}"
        );
    }
}

#[test]
fn a_frame_that_states_no_clearance_isnt_checked_for_one() {
    let (mut drawing, mut inputs) = placed_stated("GF180MCUD", false, &[], "no_clear_check");
    let graph = decode_graph("SHIELDED");
    lower_and_apply(
        &mut drawing,
        &inputs,
        graph,
        vec![shield_stmt("ina", "vss")],
        "no_clear_check",
    )
    .unwrap_or_else(|e| panic!("lower SHIELDED: {:?}", e.failure));
    let placed_msg = drawing
        .rows
        .native
        .as_ref()
        .expect("native")
        .placed()
        .expect("placed")
        .expect("decode placed");
    let pair_active = rect_of(placed_msg.placed_rows[1].active.as_option());
    drawing.cell.shapes.push(shape_msg("m4", pair_active, "y"));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert_eq!(
        step_problems(&checked, "stated_techniques"),
        &[] as &[String]
    );
    assert_eq!(
        checked.clearance_checks, 0,
        "a shield-only frame must not run the clearance check"
    );

    let (mut drawing, mut inputs) = placed_stated("GF180MCUD", false, &[], "with_clear_check");
    lower_and_apply(
        &mut drawing,
        &inputs,
        decode_graph("SHIELDED"),
        vec![shield_stmt("ina", "vss"), clear_stmt(&["pair"])],
        "with_clear_check",
    )
    .unwrap_or_else(|e| panic!("lower SHIELDED with clear: {:?}", e.failure));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(
        checked.refusal.is_none(),
        "unexpected refusal: {:?}",
        checked.refusal
    );
    assert_eq!(
        step_problems(&checked, "stated_techniques"),
        &[] as &[String]
    );
    assert_eq!(
        checked.clearance_checks, 1,
        "a frame that states clear(\"pair\") must run the clearance check once"
    );
}

#[test]
fn metal_of_a_placed_block_over_a_row_kept_clear() {
    let (mut drawing, mut inputs, pair_active, inv_box) = with_inverter("placed_clear");
    state_on(&mut drawing, &inputs, vec![clear_stmt(&["pair"])])
        .unwrap_or_else(|e| panic!("state clear: {:?}", e.failure));
    let grid = inputs.tech.grid();
    let dx = (pair_active.cx() - inv_box.cx()).div_euclid(grid) * grid;
    let dy = (pair_active.cy() - inv_box.cy()).div_euclid(grid) * grid;
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: "inverter_1um".into(),
        x: dx,
        y: dy,
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(
        checked.refusal.is_some(),
        "child metal over clear pair refused"
    );
    assert_eq!(
        step_problems(&checked, "stated_techniques"),
        &[format!(
            "clear(\"pair\"): m3 of vdd and z crosses its span, its rows' diffusion from x = {} \
             to {} um and its rows from y = {} to {} um, where only its own nets' metal may",
            um(pair_active.x0),
            um(pair_active.x1),
            um(pair_active.y0),
            um(pair_active.y1),
        )]
    );
}

// --- WidthsTest --------------------------------------------------------------

#[test]
fn a_layer_that_no_width_sizes_is_refused() {
    let cases = [
        (
            "m1",
            "switch: width(\"out\", 1000, layers=\"m1\"): m1 is no layer that a width sizes: its \
             wires are the contacts' stubs and straps, which keep their least, and a rail's \
             height is place_rows's rail_widths",
        ),
        (
            "via2",
            "switch: width(\"out\", 1000, layers=\"via2\"): via2 is a cut, not a metal; a width \
             sizes m2, m3, m4, m5",
        ),
        (
            "m9",
            "switch: width(\"out\", 1000, layers=\"m9\"): m9 is no metal of gf180mcuD; a width \
             sizes m2, m3, m4, m5",
        ),
    ];
    for (i, (layer, expected)) in cases.iter().enumerate() {
        let (mut drawing, inputs) = place_inputs(switch_inputs(), &format!("width_layer_{i}"));
        let words = layout_refusal_words(state_on(
            &mut drawing,
            &inputs,
            vec![width_stmt(&["out"], 1_000, &[layer])],
        ));
        assert_eq!(words, *expected, "case {i}");
    }
}

#[test]
fn the_layout_refuses_a_net_sized_on_other_layers() {
    let (mut drawing, inputs) = place_inputs(switch_inputs(), "width_other_layers");
    state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["out"], 1_000, &[])],
    )
    .unwrap_or_else(|e| panic!("first width ok: {:?}", e.failure));
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["out"], 1_000, &["m3"])],
    ));
    assert_eq!(
        err,
        "switch: width(\"out\", 1000, layers=\"m3\"): out is already sized on every metal from \
         m2 up (width(\"out\", 1000)): one statement sizes a net's wires"
    );
    // The same statement again is the one statement.
    state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["out"], 1_000, &[])],
    )
    .unwrap_or_else(|e| panic!("same width ok: {:?}", e.failure));
    assert_eq!(drawing.statements.len(), 1);
}

#[test]
fn the_layout_refuses_a_net_it_lacks_or_a_second_width() {
    let (mut drawing, inputs) = place_inputs(switch_inputs(), "width_lacks");
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["nothing"], 1_000, &[])],
    ));
    assert_eq!(
        err,
        "switch: width(\"nothing\", 1000): nothing is not a net of switch"
    );

    state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["out"], 1_000, &[])],
    )
    .unwrap_or_else(|e| panic!("first width ok: {:?}", e.failure));
    let err = layout_refusal_words(state_on(
        &mut drawing,
        &inputs,
        vec![width_stmt(&["out", "vss"], 2_000, &[])],
    ));
    assert_eq!(
        err,
        "switch: width((\"out\", \"vss\"), 2000): out is already 1 um wide (width(\"out\", \
         1000)): a net's wires are one width"
    );
}

fn check_narrow(tech: &Tech, shapes: &[Shape], stated: &[RustWidened]) -> Vec<String> {
    let metals: Vec<Metal<'_>> = shapes.iter().map(metal_of).collect();
    let mut checked = |_: usize| -> Result<(), Infallible> { Ok(()) };
    let mut words = |k: usize| -> Result<String, Infallible> {
        Ok(Stated::Widened(stated[k].clone()).to_string())
    };
    techniques::stated_metal::narrow_wires(tech, &metals, stated, &mut checked, &mut words)
        .expect("narrow_wires")
}

#[test]
fn finish_checks_narrow_wires() {
    let tech = tech_of("GF180MCUD");
    let stated = [RustWidened {
        nets: vec!["a".into()],
        nm: 1_000,
        layers: Vec::new(),
    }];
    let wide = shape_msg("m2", Rect::new(0, 0, 10_000, 1_000), "a");
    let pad = shape_msg("m2", Rect::new(0, 0, 380, 280), "a");
    let cut = shape_msg("via1", Rect::new(60, 10, 320, 270), "a");
    let narrow = shape_msg("m2", Rect::new(0, 5_000, 10_000, 5_280), "a");
    let covered = shape_msg("m2", Rect::new(100, 300, 9_000, 600), "a");
    assert_eq!(
        check_narrow(&tech, &[wide.clone(), pad, cut, covered], &stated),
        Vec::<String>::new()
    );
    assert_eq!(
        check_narrow(&tech, &[wide.clone(), narrow], &stated),
        vec!["width(\"a\", 1000): a's m2 at (0, 5)-(10, 5.28) um is 0.28 um wide, less than 1 um"]
    );
    assert_eq!(
        check_narrow(
            &tech,
            &[shape_msg("m1", Rect::new(0, 0, 9_000, 230), "a")],
            &stated,
        ),
        vec!["width(\"a\", 1000): a has no metal on m2, m3, m4, m5 to size"]
    );

    // A track of the least width with a via at each end: two groups, which no pad spans.
    let track = shape_msg("m2", Rect::new(0, 0, 19_500, 280), "a");
    let ends = [
        shape_msg("via1", Rect::new(60, 10, 320, 270), "a"),
        shape_msg("via1", Rect::new(19_180, 10, 19_440, 270), "a"),
    ];
    assert_eq!(
        check_narrow(
            &tech,
            &[wide.clone(), track, ends[0].clone(), ends[1].clone()],
            &stated,
        ),
        vec![
            "width(\"a\", 1000): a's m2 at (0, 0)-(19.5, 0.28) um is 0.28 um wide, less than 1 um"
        ]
    );

    // An array's pad, a group of cuts at their space, is no wire.
    let mut array = vec![wide, shape_msg("m2", Rect::new(0, 50, 1_420, 330), "a")];
    for i in 0..3 {
        array.push(shape_msg(
            "via1",
            Rect::new(60 + 520 * i, 60, 320 + 520 * i, 320),
            "a",
        ));
    }
    assert_eq!(check_narrow(&tech, &array, &stated), Vec::<String>::new());
}

#[test]
fn a_stacks_pad_grown_to_its_least_area_is_no_wire() {
    let tech = tech_of("GF180MCUD");
    let stated = [RustWidened {
        nets: vec!["a".into()],
        nm: 4_000,
        layers: vec!["m2".into(), "m3".into()],
    }];
    let wide = [
        shape_msg("m2", Rect::new(0, 2_000, 10_000, 6_000), "a"),
        shape_msg("m3", Rect::new(0, 2_000, 10_000, 6_000), "a"),
    ];
    let stack = [
        shape_msg("via1", Rect::new(0, 50, 260, 310), "a"),
        shape_msg("via2", Rect::new(0, -210, 260, 50), "a"),
        shape_msg("via2", Rect::new(0, 310, 260, 570), "a"),
        shape_msg("m2", Rect::new(-130, -220, 390, 580), "a"),
    ];
    let mut ok_shapes = wide.to_vec();
    ok_shapes.extend(stack.iter().cloned());
    assert_eq!(
        check_narrow(&tech, &ok_shapes, &stated),
        Vec::<String>::new()
    );
    // Longer than that, it is a wire.
    let mut longer_shapes = wide.to_vec();
    longer_shapes.extend(stack[..3].iter().cloned());
    longer_shapes.push(shape_msg("m2", Rect::new(-130, -220, 390, 1_580), "a"));
    assert_eq!(
        check_narrow(&tech, &longer_shapes, &stated),
        vec![
            "width(\"a\", 4000, layers=(\"m2\", \"m3\")): a's m2 at (-0.13, -0.22)-(0.39, 1.58) \
             um is 0.52 um wide, less than 4 um"
        ]
    );
}

#[test]
fn finish_checks_the_named_layers_alone() {
    let tech = tech_of("GF180MCUD");
    let stated = [RustWidened {
        nets: vec!["a".into()],
        nm: 1_000,
        layers: vec!["m3".into()],
    }];
    let wide = shape_msg("m3", Rect::new(0, 0, 1_000, 10_000), "a");
    let narrow_m2 = shape_msg("m2", Rect::new(0, 5_000, 10_000, 5_280), "a");
    let narrow_m3 = shape_msg("m3", Rect::new(5_000, 0, 5_280, 10_000), "a");
    assert_eq!(
        check_narrow(&tech, &[wide.clone(), narrow_m2.clone()], &stated),
        Vec::<String>::new()
    );
    assert_eq!(
        check_narrow(&tech, &[wide.clone(), narrow_m3], &stated),
        vec![
            "width(\"a\", 1000, layers=\"m3\"): a's m3 at (5, 0)-(5.28, 10) um is 0.28 um wide, \
             less than 1 um"
        ]
    );

    assert_eq!(
        check_narrow(
            &tech,
            std::slice::from_ref(&narrow_m2),
            &[RustWidened {
                nets: vec!["a".into()],
                nm: 1_000,
                layers: vec!["m2".into(), "m3".into()],
            }],
        ),
        vec![
            "width(\"a\", 1000, layers=(\"m2\", \"m3\")): a has no metal on m3 to size",
            "width(\"a\", 1000, layers=(\"m2\", \"m3\")): a's m2 at (0, 5)-(10, 5.28) um is 0.28 \
             um wide, less than 1 um",
        ]
    );

    let pad = shape_msg("m3", Rect::new(0, 0, 380, 380), "a");
    let cut = shape_msg("via2", Rect::new(60, 60, 320, 320), "a");
    assert_eq!(
        check_narrow(&tech, &[pad.clone(), cut.clone(), narrow_m2], &stated),
        vec!["width(\"a\", 1000, layers=\"m3\"): a has no wire on m3 to size"]
    );
    assert_eq!(
        check_narrow(&tech, &[pad, cut, wide], &stated),
        Vec::<String>::new()
    );
}
