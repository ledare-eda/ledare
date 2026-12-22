// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests native row technique checks (`undummied`, `unmarked_sharing`,
//! `stray_dummy_switches`) through `rows_placing::placement`,
//! `draw_rows::placed`, `rows::declarations::parse_row`, and
//! `draw_finishing::checked` (moved from `ledare/layout/techniques_test.py`'s
//! `DummiesTest` finish tests, `DummySwitchesTest`, and `MarksTest`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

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
    Device, DummySwitch, ForwardBiased, Intent, MatchGroup, MirrorParasitics, Module, Mosfet,
    Netlist, Package, PdkResistor, Polarity, Port, SymmetryPair, device, intent, module, port,
};
use draw_finishing::Checked;
use draw_inputs::{Inputs, Source};
use draw_rows::{Drawing, Object};
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Names, Placed, Resistors, StatedGap, Taps,
    Transistors, Value, declared_row, stated_gap, value,
};
use statements_rust_proto::ledare::Statements;
use tech::Tech;

const PDKS: [&str; 2] = ["GF180MCUD", "SKY130A"];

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

fn int_value(n: i64) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Int(n)),
        ..Default::default()
    })
}

fn bool_value(b: bool) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Bool(b)),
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

fn shape_msg(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(r),
        net: net.into(),
        source: EnumValue::from(ShapeSource::BLOCK),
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

fn temp_rows_file(tag: &str, bytes: &[u8]) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("draw_techniques_test_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("rows.binpb");
    std::fs::write(&path, bytes).expect("write rows");
    path
}

fn step_problems<'a>(checked: &'a Checked, name: &str) -> &'a [String] {
    checked
        .steps
        .iter()
        .find(|(step, _)| *step == name)
        .unwrap_or_else(|| {
            panic!(
                "expected finish step {name:?} to run; ran {:?}",
                checked.steps
            )
        })
        .1
        .as_slice()
}

fn finish_step(drawing: &mut Drawing, inputs: &mut Inputs, step: &str) -> Vec<String> {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    step_problems(&checked, step).to_vec()
}

fn place_drawing(
    tech: Tech,
    make_package: impl FnOnce(&Tech) -> Package,
    declarations: Declarations,
    tag: &str,
) -> (Drawing, Inputs, Placed) {
    let package = make_package(&tech);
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
    .unwrap_or_else(|e| panic!("place rows for {tag}: {e:?}"));
    let rows_msg = placed_rows.placed.rows.as_option().expect("rows");
    let rows_path = temp_rows_file(tag, &rows_msg.encode_to_vec());
    let drawing = draw_rows::placed(tag, rows_path.as_os_str(), &mut inputs)
        .unwrap_or_else(|e| panic!("draw_rows::placed for {tag}: {e:?}"));
    (drawing, inputs, placed_rows.placed)
}

#[allow(clippy::too_many_arguments)]
fn make_mosfet(
    tech: &Tech,
    name: &str,
    polarity: Polarity,
    finger_width_nm: i64,
    length_nm: i64,
    fingers: i32,
    multiplier: i32,
    (d, g, s, b): (&str, &str, &str, &str),
) -> Device {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let spec = match polarity {
        Polarity::PMOS => core.pmos.as_option().expect("core pmos"),
        _ => core.nmos.as_option().expect("core nmos"),
    };
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: spec.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(polarity),
            finger_width_nm,
            length_nm,
            fingers,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn core_min_length(tech: &Tech) -> i64 {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let pmos = core.pmos.as_option().expect("core pmos");
    nmos.min_length_nm.max(pmos.min_length_nm)
}

fn poly_high_resistor(tech: &Tech, name: &str, a: &str, b: &str, body: &str, l_nm: i64) -> Device {
    let cls = tech
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.name == "poly_high")
        .expect("poly_high resistor class");
    let width_nm = if cls.fixed_width_nm != 0 {
        cls.fixed_width_nm
    } else {
        cls.min_width_nm
    };
    Device {
        name: name.into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: body.into(),
            cell: cls.cell.clone(),
            device_class: cls.name.clone(),
            width_nm,
            length_nm: l_nm,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tap_row(name: &str, net: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: name.into(),
            net: net.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistors_row(name: &str, left: &[&str]) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Resistors(Box::new(Resistors {
            left: left.iter().map(|s| (*s).into()).collect(),
            name: str_value(name),
            tap: str_value("down"),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Parses a row pattern (`"MD1 ~ M1"`, `"M1 ~ M2 / M3 | M4 / M5 ~ M6"`, etc.)
/// through production `rows::declarations::parse_row` into a
/// `DeclaredRow::Transistors`.
fn transistors_row(name: &str, pattern: &str, sd: &str, dummies: Option<i64>) -> DeclaredRow {
    let parsed = rows::declarations::parse_row(pattern)
        .unwrap_or_else(|wrong| panic!("parse_row({pattern:?}): {wrong}"));
    let right = parsed.right.map_or_else(MessageField::none, |names| {
        MessageField::some(Names {
            names,
            ..Default::default()
        })
    });
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: parsed.left,
            right,
            marks: parsed.marks,
            sd: str_value(sd),
            dummies: int_value(dummies.unwrap_or(0)),
            butted: bool_value(false),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn single_frame(rows: Vec<DeclaredRow>) -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn mutate_declarations(drawing: &mut Drawing, f: impl FnOnce(&mut Declarations)) {
    let native = drawing.rows.native.as_mut().expect("native rows");
    match &mut native.rows {
        Object::Rows(decls) => f(decls),
        other => panic!("expected Object::Rows, got {other:?}"),
    }
}

// --- Fixture circuits --------------------------------------------------------

fn quad_package(tech: &Tech) -> Package {
    let l = core_min_length(tech);
    let devices = vec![
        make_mosfet(
            tech,
            "M1",
            Polarity::NMOS,
            1_000,
            2 * l,
            2,
            4,
            ("o1", "i1", "t", "vss"),
        ),
        make_mosfet(
            tech,
            "M2",
            Polarity::NMOS,
            1_000,
            2 * l,
            2,
            4,
            ("o2", "i2", "t", "vss"),
        ),
        make_mosfet(
            tech,
            "M3",
            Polarity::PMOS,
            1_000,
            l,
            1,
            1,
            ("o1", "b", "vdd", "vdd"),
        ),
        make_mosfet(
            tech,
            "M4",
            Polarity::PMOS,
            1_000,
            l,
            1,
            1,
            ("o2", "b", "vdd", "vdd"),
        ),
        make_mosfet(
            tech,
            "M0",
            Polarity::NMOS,
            1_000,
            l,
            2,
            1,
            ("t", "bias", "vss", "vss"),
        ),
    ];
    let mut ports: Vec<Port> = ["i1", "i2", "o1", "o2", "b", "bias"]
        .into_iter()
        .map(|n| port_msg(n, port::Direction::INOUT, port::Role::SIGNAL))
        .collect();
    ports.push(port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY));
    ports.push(port_msg("vss", port::Direction::INOUT, port::Role::GROUND));
    let nets: Vec<String> = ["i1", "i2", "o1", "o2", "b", "bias", "t", "vdd", "vss"]
        .into_iter()
        .map(String::from)
        .collect();
    let intents = vec![
        Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M3".into(),
                b: "M4".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Intent {
            kind: Some(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                capacitance: true,
                resistance: true,
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    Package {
        top: "quad_dummies".into(),
        modules: vec![Module {
            name: "quad_dummies".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn indexed_dummies_package(tech: &Tech) -> Package {
    let devices = vec![
        make_mosfet(
            tech,
            "M0",
            Polarity::NMOS,
            1_000,
            600,
            1,
            1,
            ("y0", "a0", "vss", "vss"),
        ),
        poly_high_resistor(tech, "R0", "a0", "y0", "vss", 2_000),
        make_mosfet(
            tech,
            "M1",
            Polarity::NMOS,
            1_000,
            600,
            1,
            1,
            ("y1", "a1", "vss", "vss"),
        ),
        poly_high_resistor(tech, "R1", "a1", "y1", "vss", 2_000),
    ];
    let mut ports: Vec<Port> = ["a0", "y0", "a1", "y1"]
        .into_iter()
        .map(|n| port_msg(n, port::Direction::INOUT, port::Role::SIGNAL))
        .collect();
    ports.push(port_msg("vss", port::Direction::INOUT, port::Role::GROUND));
    Package {
        top: "indexed_dummies".into(),
        modules: vec![Module {
            name: "indexed_dummies".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["a0", "y0", "a1", "y1", "vss"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The dummy switches' `switch` (stick/cases/dummy_switches.py): M1 of
/// `fingers` fingers 1 um wide from a to y, gated by clk, and MD1, half as
/// wide on y, gated by clkb.
fn switch_package(tech: &Tech, fingers: i32) -> Package {
    let least = core_min_length(tech);
    let halved = fingers % 2 == 0;
    let dummy_fingers = if halved { fingers / 2 } else { fingers };
    let dummy_fw = if halved { 1_000 } else { 500 };
    let devices = vec![
        make_mosfet(
            tech,
            "M1",
            Polarity::NMOS,
            1_000,
            least,
            fingers,
            1,
            ("y", "clk", "a", "vss"),
        ),
        make_mosfet(
            tech,
            "MD1",
            Polarity::NMOS,
            dummy_fw,
            least,
            dummy_fingers,
            1,
            ("y", "clkb", "y", "vss"),
        ),
    ];
    let ports = vec![
        port_msg("a", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("y", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("clk", port::Direction::INPUT, port::Role::CLOCK),
        port_msg("clkb", port::Direction::INPUT, port::Role::CLOCK),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    let intents = vec![Intent {
        kind: Some(intent::Kind::DummySwitch(Box::new(DummySwitch {
            dummy: "MD1".into(),
            switch: "M1".into(),
            node: "y".into(),
            numerator: 1,
            denominator: 2,
            ..Default::default()
        }))),
        ..Default::default()
    }];
    Package {
        top: "dummy_switch".into(),
        modules: vec![Module {
            name: "dummy_switch".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["a", "y", "clk", "clkb", "vss"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                devices,
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `_marked_block` from `techniques_test.py`: P1 (500 nm) and P2 (1 um) sharing
/// n, and mirrored M1..M6 sharing n1/n2 and t1/t2.
fn marked_package(tech: &Tech) -> Package {
    let least = core_min_length(tech);
    let devices = vec![
        make_mosfet(
            tech,
            "P1",
            Polarity::NMOS,
            500,
            least,
            1,
            1,
            ("a", "ga", "n", "vss"),
        ),
        make_mosfet(
            tech,
            "P2",
            Polarity::NMOS,
            1_000,
            least,
            1,
            1,
            ("n", "gb", "c", "vss"),
        ),
        make_mosfet(
            tech,
            "M1",
            Polarity::NMOS,
            500,
            least,
            1,
            1,
            ("p", "g1", "n1", "vss"),
        ),
        make_mosfet(
            tech,
            "M6",
            Polarity::NMOS,
            500,
            least,
            1,
            1,
            ("r", "h1", "n2", "vss"),
        ),
        make_mosfet(
            tech,
            "M2",
            Polarity::NMOS,
            1_000,
            least,
            1,
            1,
            ("n1", "g2", "t1", "vss"),
        ),
        make_mosfet(
            tech,
            "M5",
            Polarity::NMOS,
            1_000,
            least,
            1,
            1,
            ("n2", "h2", "t2", "vss"),
        ),
        make_mosfet(
            tech,
            "M3",
            Polarity::NMOS,
            1_000,
            least,
            1,
            1,
            ("t1", "g3", "q", "vss"),
        ),
        make_mosfet(
            tech,
            "M4",
            Polarity::NMOS,
            1_000,
            least,
            1,
            1,
            ("t2", "h3", "q", "vss"),
        ),
    ];
    let signal_nets = [
        "a", "ga", "n", "gb", "c", "p", "r", "n1", "n2", "t1", "t2", "q", "g1", "h1", "g2", "h2",
        "g3", "h3",
    ];
    let mut ports: Vec<Port> = signal_nets
        .iter()
        .map(|n| port_msg(n, port::Direction::INOUT, port::Role::SIGNAL))
        .collect();
    ports.push(port_msg("vss", port::Direction::INOUT, port::Role::GROUND));
    let mut nets: Vec<String> = signal_nets.iter().map(|s| (*s).to_string()).collect();
    nets.push("vss".into());
    let intents = vec![
        Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M1".into(),
                b: "M6".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M2".into(),
                b: "M5".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M3".into(),
                b: "M4".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Intent {
            kind: Some(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                capacitance: true,
                resistance: true,
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    Package {
        top: "marked".into(),
        modules: vec![Module {
            name: "marked".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

// --- DummiesTest (finish) ----------------------------------------------------

#[test]
fn finish_checks_the_dummies() {
    let quad_decls = || {
        single_frame(vec![
            tap_row("line2", "vdd"),
            transistors_row("line3", "M3 | M4", "up", Some(1)),
            transistors_row("line4", "M1 M2 | M1 M2", "up", Some(1)),
            transistors_row("line5", "M2 M1 | M2 M1", "up", Some(1)),
            transistors_row("line6", "M0 | M0", "up", Some(1)),
            tap_row("line7", "vss"),
        ])
    };
    let (mut drawing, mut inputs, placed) = place_drawing(
        tech_of("GF180MCUD"),
        quad_package,
        quad_decls(),
        "quad_dummies_ok",
    );
    assert_eq!(placed.dummies.iter().map(|m| m.fingers).sum::<i32>(), 8);
    assert_eq!(placed.dummies.len(), 4);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(checked.refusal.is_some(), "unrouted quad must refuse pins");
    assert_eq!(step_problems(&checked, "rows_techniques"), &[] as &[String]);
    assert_eq!(
        step_problems(&checked, "ports_pinned"),
        &["port i1, i2, o1, o2, b, bias, vdd, vss has no pin"]
    );

    // Declared with two dummies on the pair's upper row (`line4`), which finish refuses.
    let (mut drawing, mut inputs, _) = place_drawing(
        tech_of("GF180MCUD"),
        quad_package,
        quad_decls(),
        "quad_dummies_two",
    );
    mutate_declarations(&mut drawing, |decls| {
        if let Some(declared_row::Row::Transistors(t)) = &mut decls.frames[0].rows[2].row {
            t.dummies = int_value(2);
        }
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(checked.refusal.is_some(), "expected dummy refusal");
    assert_eq!(
        step_problems(&checked, "rows_techniques"),
        &[
            "rows[2], row(\"M1 M2 | M1 M2\", sd=\"up\", dummies=2, name=\"line4\"): at its left \
             end, the finger at x = -4.06 um has its gate on i1, not the bulk, vss",
            "rows[2], row(\"M1 M2 | M1 M2\", sd=\"up\", dummies=2, name=\"line4\"): at its right \
             end, the finger at x = 3.5 um has its gate on i2, not the bulk, vss",
            "rows[2], row(\"M1 M2 | M1 M2\", sd=\"up\", dummies=2, name=\"line4\"): its band has 6 \
             fingers within its dummies, where its devices' places have 8, so the diffusion \
             between them can't be checked against its marks",
        ]
    );
}

#[test]
fn finish_numbers_dummies_before_filtering_passives_and_frames() {
    for framed in [false, true] {
        let decls = if framed {
            Declarations {
                frames: vec![
                    DeclaredFrame {
                        name: "frame0".into(),
                        rows: vec![
                            resistors_row("resistor0", &["R0"]),
                            transistors_row("device0", "M0", "up", None),
                            tap_row("ground0", "vss"),
                        ],
                        ..Default::default()
                    },
                    DeclaredFrame {
                        name: "frame1".into(),
                        rows: vec![
                            resistors_row("resistor1", &["R1"]),
                            tap_row("ground1", "vss"),
                            transistors_row("device1", "M1", "up", None),
                        ],
                        ..Default::default()
                    },
                ],
                align: str_value("top"),
                ..Default::default()
            }
        } else {
            single_frame(vec![
                resistors_row("resistor0", &["R0"]),
                transistors_row("device0", "M0", "up", None),
                tap_row("ground0", "vss"),
                resistors_row("resistor1", &["R1"]),
                tap_row("ground1", "vss"),
                transistors_row("device1", "M1", "up", None),
            ])
        };
        let tag = format!("indexed_dummies_{framed}");
        let (mut drawing, mut inputs, _) = place_drawing(
            tech_of("GF180MCUD"),
            indexed_dummies_package,
            decls.clone(),
            &tag,
        );
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: {failure:?}");
        assert!(checked.refusal.is_some(), "{tag}: unrouted must refuse");
        assert_eq!(
            step_problems(&checked, "rows_techniques"),
            &[] as &[String],
            "{tag}"
        );

        for (name, dev, index, frame_index) in [
            ("device0", "M0", 1usize, 0usize),
            ("device1", "M1", 2usize, 1usize),
        ] {
            let sub_tag = format!("indexed_dummies_{framed}_{name}");
            let (mut drawing, mut inputs, _) = place_drawing(
                tech_of("GF180MCUD"),
                indexed_dummies_package,
                decls.clone(),
                &sub_tag,
            );
            mutate_declarations(&mut drawing, |d| {
                for frame in &mut d.frames {
                    for row in &mut frame.rows {
                        if let Some(declared_row::Row::Transistors(t)) = &mut row.row
                            && t.name == name
                        {
                            t.dummies = int_value(1);
                        }
                    }
                }
            });
            let location = if framed {
                format!("frames[{frame_index}].rows[{index}]")
            } else {
                format!("rows[{}]", index + 3 * frame_index)
            };
            let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
            assert!(failure.is_none(), "{sub_tag}: {failure:?}");
            assert!(checked.refusal.is_some(), "{sub_tag}: expected refusal");
            assert_eq!(
                step_problems(&checked, "rows_techniques"),
                &[
                    format!(
                        "{location}, row(\"{dev}\", sd=\"up\", dummies=1, name=\"{name}\"): at \
                         its left end, it has 1 finger, too few for 1 dummy and an end finger"
                    ),
                    format!(
                        "{location}, row(\"{dev}\", sd=\"up\", dummies=1, name=\"{name}\"): at \
                         its right end, it has 1 finger, too few for 1 dummy and an end finger"
                    ),
                    format!(
                        "{location}, row(\"{dev}\", sd=\"up\", dummies=1, name=\"{name}\"): its \
                         band has 0 fingers within its dummies, where its devices' places have 1, \
                         so the diffusion between them can't be checked against its marks"
                    ),
                ],
                "{sub_tag}"
            );
        }
    }
}

// --- DummySwitchesTest -------------------------------------------------------

#[test]
fn a_dummy_switch_beside_its_switch() {
    for pdk_env in PDKS {
        let decls = single_frame(vec![
            transistors_row("row", "MD1 M1", "down", None),
            tap_row("vss", "vss"),
        ]);
        let (mut drawing, mut inputs, _) = place_drawing(
            fixture_tech(pdk_env),
            |t| switch_package(t, 2),
            decls,
            &format!("ds_beside_{pdk_env}"),
        );
        assert_eq!(
            finish_step(&mut drawing, &mut inputs, "dummy_switches"),
            Vec::<String>::new(),
            "{pdk_env}"
        );
    }
}

#[test]
fn a_dummy_switch_of_two_fingers_beside_its_switch() {
    for pdk_env in PDKS {
        let decls = single_frame(vec![
            transistors_row("row", "MD1 M1", "down", None),
            tap_row("vss", "vss"),
        ]);
        let (mut drawing, mut inputs, _) = place_drawing(
            fixture_tech(pdk_env),
            |t| switch_package(t, 4),
            decls,
            &format!("ds_two_fingers_{pdk_env}"),
        );
        assert_eq!(
            finish_step(&mut drawing, &mut inputs, "dummy_switches"),
            Vec::<String>::new(),
            "{pdk_env}"
        );
    }
}

#[test]
fn a_dummy_switch_in_a_row_of_its_own() {
    let decls = single_frame(vec![
        transistors_row("dummy", "MD1", "down", None),
        tap_row("vss", "vss"),
        transistors_row("switch", "M1", "up", None),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("SKY130A"),
        |t| switch_package(t, 2),
        decls,
        "ds_apart",
    );
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(checked.refusal.is_some(), "expected refusal");
    assert_eq!(
        step_problems(&checked, "dummy_switches"),
        &[
            "MD1, the dummy switch of M1 on y: its finger at (-0.075, 1.71) um is beside no \
             finger of M1 with diffusion of y between them"
        ]
    );
}

#[test]
fn each_group_of_a_dummy_switchs_fingers() {
    let both = single_frame(vec![
        transistors_row("upper", "MD1 M1", "down", None),
        tap_row("vss", "vss"),
        transistors_row("lower", "MD1 M1", "up", None),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("GF180MCUD"),
        |t| switch_package(t, 4),
        both,
        "ds_groups_ok",
    );
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        Vec::<String>::new()
    );

    let apart = single_frame(vec![
        transistors_row("upper", "MD1 M1", "down", None),
        tap_row("vss", "vss"),
        transistors_row("lower", "MD1", "up", None),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("GF180MCUD"),
        |t| switch_package(t, 4),
        apart,
        "ds_groups_bad",
    );
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        vec![
            "MD1, the dummy switch of M1 on y: its finger at (-0.14, 0) um is beside no finger of \
             M1 with diffusion of y between them"
        ]
    );
}

#[test]
fn shapes_changed_to_break_it() {
    let decls = single_frame(vec![
        transistors_row("row", "MD1 M1", "down", None),
        tap_row("vss", "vss"),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("GF180MCUD"),
        |t| switch_package(t, 2),
        decls,
        "ds_broken",
    );
    let original = drawing.cell.shapes.clone();
    let channels_on = |gate_net: &str| -> Vec<Rect> {
        let polys: Vec<Rect> = original
            .iter()
            .filter(|s| s.layer == "poly" && s.net == gate_net)
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        original
            .iter()
            .filter(|s| s.layer == "diff" && s.net.is_empty())
            .map(|s| rect_of(s.rect.as_option()))
            .filter(|r| polys.iter().any(|p| p.overlaps(r)))
            .collect()
    };
    let dummy_channels = channels_on("clkb");
    assert_eq!(dummy_channels.len(), 1);
    let dummy = dummy_channels[0];
    let switch_channels = channels_on("clk");
    assert_eq!(switch_channels.len(), 2);
    let is_shared = |s: &Shape| -> bool {
        let r = rect_of(s.rect.as_option());
        s.layer == "diff"
            && s.net == "y"
            && r.touches(&dummy)
            && switch_channels.iter().any(|c| r.touches(c))
    };
    let shared: Vec<&Shape> = original.iter().filter(|s| is_shared(s)).collect();
    assert!(!shared.is_empty(), "expected shared diffusion on y");
    let mut apart: Vec<Shape> = original.iter().filter(|s| !is_shared(s)).cloned().collect();
    for s in shared {
        let r = rect_of(s.rect.as_option());
        let middle = (r.x0 + r.x1).div_euclid(2);
        apart.push(shape_msg(
            "diff",
            Rect::new(r.x0, r.y0, middle - 5, r.y1),
            "y",
        ));
        apart.push(shape_msg(
            "diff",
            Rect::new(middle + 5, r.y0, r.x1, r.y1),
            "y",
        ));
    }
    drawing.cell.shapes = apart;
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        vec![
            "MD1, the dummy switch of M1 on y: its finger at (-0.94, 0.75) um is beside no finger \
             of M1 with diffusion of y between them"
        ]
    );

    drawing.cell.shapes = original
        .iter()
        .filter(|s| rect_of(s.rect.as_option()) != dummy)
        .cloned()
        .collect();
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        vec![
            "MD1, the dummy switch of M1 on y: MD1 has no fingers in the cell, so the dummy \
             stands beside no finger of its switch"
        ]
    );
}

#[test]
fn fingers_one_above_the_other() {
    let tech = fixture_tech("GF180MCUD");
    let package = switch_package(&tech, 2);
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from("ds_vertical.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    let finger = |y: i64, gate: &str, below: &str, above: &str| -> Vec<Shape> {
        vec![
            shape_msg("diff", Rect::new(0, y, 1_000, y + 280), ""),
            shape_msg("poly", Rect::new(-200, y, 1_200, y + 280), gate),
            shape_msg("diff", Rect::new(0, y - 500, 1_000, y), below),
            shape_msg("diff", Rect::new(0, y + 280, 1_000, y + 780), above),
        ]
    };
    let mut drawing = Drawing::default();
    let mut beside = finger(0, "clkb", "y", "y");
    beside.extend(finger(780, "clk", "y", "a"));
    drawing.cell.shapes = beside;
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        Vec::<String>::new()
    );

    let mut apart = finger(0, "clkb", "y", "y");
    apart.extend(finger(2_000, "clk", "y", "a"));
    drawing.cell.shapes = apart;
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "dummy_switches"),
        vec![
            "MD1, the dummy switch of M1 on y: its finger at (0, 0) um is beside no finger of M1 \
             with diffusion of y between them"
        ]
    );
}

/// `switch_package`'s switch and its dummy each written as two halves in
/// parallel, M1 and M2 and MD1 and MD2, which nothing but the rows' record of
/// their fingers tells apart: MD1 is the dummy of M1 and MD2 of M2, M1 and
/// M2 are a matched group, and M1 alone is stated forward-biased.
fn halved_switch_package(tech: &Tech) -> Package {
    let mut package = switch_package(tech, 2);
    let Some(module::Body::Netlist(netlist)) = &mut package.modules[0].body else {
        unreachable!("a netlist");
    };
    for (whole, half) in [("M1", "M2"), ("MD1", "MD2")] {
        let whole = netlist.devices.iter().find(|d| d.name == whole);
        let mut half_device = whole.expect("the switch or its dummy").clone();
        half_device.name = half.into();
        netlist.devices.push(half_device);
    }
    let mut second = netlist.intents[0].clone();
    if let Some(intent::Kind::DummySwitch(s)) = &mut second.kind {
        (s.dummy, s.switch) = ("MD2".into(), "M2".into());
    }
    let others = [
        intent::Kind::Match(Box::new(MatchGroup {
            members: vec!["M1".into(), "M2".into()],
            ..Default::default()
        })),
        intent::Kind::ForwardBiased(Box::new(ForwardBiased {
            device: "M1".into(),
            ..Default::default()
        })),
    ];
    netlist.intents.push(second);
    (netlist.intents).extend(others.map(|kind| Intent {
        kind: Some(kind),
        ..Default::default()
    }));
    netlist.nets.push("vdd".into());
    let vdd = port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY);
    package.modules[0].ports.push(vdd);
    package
}

#[test]
fn devices_in_parallel_are_told_apart_by_the_rows_record() {
    let ringed = |name: &str, net: &str, ring: &str, around: &str| -> DeclaredRow {
        let mut row = tap_row(name, net);
        if let Some(declared_row::Row::Taps(taps)) = &mut row.row {
            (taps.ring, taps.around) = (ring.into(), around.into());
        }
        row
    };
    // A second ring that must stand nearer than any does, so that the check
    // names each device whose diffusion it finds.
    let mut pdk = tech_of("GF180MCUD").pdk().clone();
    let rules = pdk.layout.get_or_insert_default();
    rules.second_ring.get_or_insert_default().space_nm = 1;
    let mut decls = single_frame(vec![
        ringed("outer_top", "vdd", "outer", "inner"),
        ringed("inner_top", "vss", "inner", ""),
        transistors_row("upper", "MD1 M1", "up", None),
        transistors_row("lower", "MD2 M2", "down", None),
        ringed("inner_bottom", "vss", "inner", ""),
        ringed("outer_bottom", "vdd", "outer", "inner"),
    ]);
    // Room over the upper row alone for longer end caps.
    decls.frames[0].gaps = [0, 1_000, 0, 0, 0]
        .map(|nm| StatedGap {
            gap: Some(stated_gap::Gap::AtLeast(nm)),
            ..Default::default()
        })
        .to_vec();
    let (mut drawing, mut inputs, _) = place_drawing(
        Tech::new(pdk).expect("PDK tech"),
        halved_switch_package,
        decls,
        "halved_switch",
    );
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert_eq!(
        step_problems(&checked, "dummy_switches"),
        Vec::<String>::new()
    );
    let [distance] = step_problems(&checked, "second_rings") else {
        panic!("{:?}", step_problems(&checked, "second_rings"));
    };
    assert!(
        distance.starts_with("M1's marked diffusion in row 'upper' stands "),
        "{distance}"
    );
    let drawn = |layer: &str, relaxed: bool| -> Vec<(&str, Rect)> {
        (drawing.cell.shapes.iter())
            .filter(|s| s.layer == layer && s.relaxed_strip == relaxed)
            .map(|s| (s.net.as_str(), rect_of(s.rect.as_option())))
            .collect()
    };
    let diffusion = drawn("diff", false);
    let upper = diffusion.iter().map(|(_, r)| r.y1).max().expect("the rows");
    // The mark covers the upper row's diffusion, M1's, whole, and no more.
    let marked: Vec<Rect> = (drawn("latchup_mk", false).iter())
        .map(|(_, r)| *r)
        .collect();
    let mut of_m1: Vec<Rect> = (diffusion.iter())
        .map(|(_, r)| *r)
        .filter(|r| r.y1 == upper)
        .collect();
    of_m1.sort_by_key(|r| r.x0);
    assert_eq!(marked, of_m1);
    // MD1's end cap is lengthened, and M1's beside it is not, as the group's
    // other member, M2, has no room for its own.
    let capped: Vec<&str> = (drawn("poly", true).iter())
        .filter(|(_, r)| r.y0 > upper)
        .map(|(net, _)| *net)
        .collect();
    assert_eq!(capped, ["clkb"]);
}

// --- MarksTest ---------------------------------------------------------------

fn check_switch_marks(
    pdk_env: &str,
    fingers: i32,
    placed_pattern: &str,
    declared_pattern: &str,
    tag: &str,
) -> Vec<String> {
    let decls = single_frame(vec![
        transistors_row("row", placed_pattern, "down", None),
        tap_row("vss", "vss"),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech(pdk_env),
        |t| switch_package(t, fingers),
        decls,
        tag,
    );
    if declared_pattern != placed_pattern {
        mutate_declarations(&mut drawing, |d| {
            d.frames[0].rows[0] = transistors_row("row", declared_pattern, "down", None);
        });
    }
    finish_step(&mut drawing, &mut inputs, "rows_techniques")
}

#[test]
fn rows_as_their_marks_state() {
    for pdk_env in PDKS {
        for (i, (fingers, pattern)) in [
            (1, "MD1 ~ M1"),
            (2, "MD1 M1"),
            (2, "MD1 / M1"),
            (2, "MD1 ~ M1"),
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(
                check_switch_marks(
                    pdk_env,
                    *fingers,
                    pattern,
                    pattern,
                    &format!("marks_ok_{pdk_env}_{i}")
                ),
                Vec::<String>::new(),
                "{pdk_env} {pattern}"
            );
        }
    }
}

#[test]
fn a_step_where_no_mark_is() {
    assert_eq!(
        check_switch_marks("SKY130A", 1, "MD1 ~ M1", "MD1 M1", "marks_no_tilde"),
        vec![
            "rows[0], row(\"MD1 M1\", sd=\"down\", name=\"row\"): between MD1 and M1, where no \
             \"~\" marks it, their diffusion steps between their widths, 0.5 and 1 um"
        ]
    );
}

#[test]
fn a_break_where_they_share() {
    assert_eq!(
        check_switch_marks("GF180MCUD", 2, "MD1 M1", "MD1 / M1", "marks_break_share"),
        vec![
            "rows[0], row(\"MD1 / M1\", sd=\"down\", name=\"row\"): between MD1 and M1, marked \
             \"/\" not to, they share their diffusion"
        ]
    );
}

#[test]
fn a_share_where_they_dont() {
    assert_eq!(
        check_switch_marks("GF180MCUD", 2, "MD1 / M1", "MD1 ~ M1", "marks_share_dont"),
        vec![
            "rows[0], row(\"MD1 ~ M1\", sd=\"down\", name=\"row\"): between MD1 and M1, marked \
             \"~\" to share their diffusion, they don't"
        ]
    );
}

#[test]
fn a_step_nearer_than_its_distances() {
    let cases = [
        (
            "GF180MCUD",
            440i64,
            45i64,
            "rows[0], row(\"MD1 ~ M1\", sd=\"down\", name=\"row\"): between MD1 and M1, the wider \
             finger's diffusion reaches 0.43 um past its gate where the narrower's doesn't, less \
             than a diffusion end's 0.44 um",
            "rows[0], row(\"MD1 ~ M1\", sd=\"down\", name=\"row\"): between MD1 and M1, the step \
             stands 0.05 um from the narrower finger's gate, less than poly's space to diffusion, \
             0.1 um",
        ),
        (
            "SKY130A",
            265i64,
            0i64,
            "rows[0], row(\"MD1 ~ M1\", sd=\"down\", name=\"row\"): between MD1 and M1, the wider \
             finger's diffusion reaches 0.255 um past its gate where the narrower's doesn't, less \
             than a diffusion end's 0.265 um",
            "rows[0], row(\"MD1 ~ M1\", sd=\"down\", name=\"row\"): between MD1 and M1, the step \
             stands 0.065 um from the narrower finger's gate, less than poly's space to diffusion, \
             0.075 um",
        ),
    ];
    for (pdk_env, least, relaxed, expected_short, expected_near) in cases {
        let decls = single_frame(vec![
            transistors_row("row", "MD1 ~ M1", "down", None),
            tap_row("vss", "vss"),
        ]);
        let (mut drawing, mut inputs, _) = place_drawing(
            fixture_tech(pdk_env),
            |t| switch_package(t, 1),
            decls,
            &format!("marks_step_dist_{pdk_env}"),
        );
        let end = devices::mos::dimensions(
            &inputs.tech,
            tech::LeastRows::default(),
            inputs.tech.width("poly").expect("poly width"),
        )
        .expect("mos dimensions")
        .end;
        assert_eq!(end, least, "{pdk_env}");

        let original = drawing.cell.shapes.clone();
        let mut channels: Vec<Rect> = original
            .iter()
            .filter(|s| s.layer == "diff" && s.net.is_empty())
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        channels.sort_by_key(|r| r.height());
        let tall = *channels.last().expect("tall channel");
        let wide_indices: Vec<usize> = original
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let r = rect_of(s.rect.as_option());
                s.layer == "diff" && s.net == "y" && r.height() == tall.height() && r.x1 == tall.x0
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(wide_indices.len(), 1, "{pdk_env}");
        let wide_idx = wide_indices[0];
        let wide_rect = rect_of(original[wide_idx].rect.as_option());

        let moved = |by: i64| -> Vec<Shape> {
            let mut out = original.clone();
            out[wide_idx] = shape_msg(
                "diff",
                Rect::new(wide_rect.x0 + by, wide_rect.y0, wide_rect.x1, wide_rect.y1),
                "y",
            );
            out
        };

        let mut results = Vec::new();
        // Cut short of a diffusion end's least length from its gate.
        drawing.cell.shapes = moved(relaxed + 10);
        results.push(finish_step(&mut drawing, &mut inputs, "rows_techniques"));

        // Reaching nearer MD1's gate than poly's least space to diffusion.
        drawing.cell.shapes = moved(-60);
        results.push(finish_step(&mut drawing, &mut inputs, "rows_techniques"));

        assert_eq!(
            results,
            vec![
                vec![expected_short.to_string()],
                vec![expected_near.to_string()],
            ],
            "{pdk_env}"
        );
    }
}

fn check_marked_rows(
    pdk_env: &str,
    dummies: i64,
    placed_patterns: (&str, &str),
    declared_patterns: (&str, &str),
    tag: &str,
) -> Vec<String> {
    let d_opt = if dummies == 0 { None } else { Some(dummies) };
    let decls = single_frame(vec![
        tap_row("top", "vss"),
        transistors_row("plain", placed_patterns.0, "up", d_opt),
        transistors_row("mirrored", placed_patterns.1, "down", d_opt),
        tap_row("bottom", "vss"),
    ]);
    let (mut drawing, mut inputs, _) =
        place_drawing(fixture_tech(pdk_env), marked_package, decls, tag);
    if declared_patterns != placed_patterns {
        mutate_declarations(&mut drawing, |d| {
            d.frames[0].rows[1] = transistors_row("plain", declared_patterns.0, "up", d_opt);
            d.frames[0].rows[2] = transistors_row("mirrored", declared_patterns.1, "down", d_opt);
        });
    }
    finish_step(&mut drawing, &mut inputs, "rows_techniques")
}

#[test]
fn rows_with_dummies_and_a_mirrored_rows_marks() {
    let placed = ("P1 ~ P2", "M1 ~ M2 / M3 | M4 / M5 ~ M6");
    for pdk_env in PDKS {
        for dummies in [0i64, 1i64] {
            let d_part = if dummies == 0 { "" } else { ", dummies=1" };
            assert_eq!(
                check_marked_rows(
                    pdk_env,
                    dummies,
                    placed,
                    placed,
                    &format!("marked_ok_{pdk_env}_{dummies}")
                ),
                Vec::<String>::new(),
                "{pdk_env} dummies={dummies}"
            );
            assert_eq!(
                check_marked_rows(
                    pdk_env,
                    dummies,
                    placed,
                    ("P1 P2", "M1 M2 M3 | M4 M5 M6"),
                    &format!("marked_unmarked_{pdk_env}_{dummies}")
                ),
                vec![
                    format!(
                        "rows[1], row(\"P1 P2\", sd=\"up\"{d_part}, name=\"plain\"): between P1 \
                         and P2, where no \"~\" marks it, their diffusion steps between their \
                         widths, 0.5 and 1 um"
                    ),
                    format!(
                        "rows[2], row(\"M1 M2 M3 | M4 M5 M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M1 and M2, where no \"~\" marks it, their \
                         diffusion steps between their widths, 0.5 and 1 um"
                    ),
                    format!(
                        "rows[2], row(\"M1 M2 M3 | M4 M5 M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M5 and M6, where no \"~\" marks it, their \
                         diffusion steps between their widths, 1 and 0.5 um"
                    ),
                ],
                "{pdk_env} unmarked dummies={dummies}"
            );
            assert_eq!(
                check_marked_rows(
                    pdk_env,
                    dummies,
                    placed,
                    ("P1 ~ P2", "M1 / M2 ~ M3 | M4 ~ M5 / M6"),
                    &format!("marked_other_{pdk_env}_{dummies}")
                ),
                vec![
                    format!(
                        "rows[2], row(\"M1 / M2 ~ M3 | M4 ~ M5 / M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M1 and M2, marked \"/\" not to, they share \
                         their diffusion"
                    ),
                    format!(
                        "rows[2], row(\"M1 / M2 ~ M3 | M4 ~ M5 / M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M2 and M3, marked \"~\" to share their \
                         diffusion, they don't"
                    ),
                    format!(
                        "rows[2], row(\"M1 / M2 ~ M3 | M4 ~ M5 / M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M4 and M5, marked \"~\" to share their \
                         diffusion, they don't"
                    ),
                    format!(
                        "rows[2], row(\"M1 / M2 ~ M3 | M4 ~ M5 / M6\", sd=\"down\"{d_part}, \
                         name=\"mirrored\"): between M5 and M6, marked \"/\" not to, they share \
                         their diffusion"
                    ),
                ],
                "{pdk_env} other dummies={dummies}"
            );
        }
    }
}

#[test]
fn a_band_of_other_fingers_than_its_places() {
    let decls = single_frame(vec![
        tap_row("top", "vss"),
        transistors_row("plain", "P1 ~ P2", "up", Some(1)),
        transistors_row("mirrored", "M1 ~ M2 / M3 | M4 / M5 ~ M6", "down", None),
        tap_row("bottom", "vss"),
    ]);
    let (mut drawing, mut inputs, _) =
        place_drawing(fixture_tech("SKY130A"), marked_package, decls, "marks_band");
    mutate_declarations(&mut drawing, |d| {
        d.frames[0].rows[1] = transistors_row("plain", "P1 ~ P2", "up", None);
    });
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "rows_techniques"),
        vec![
            "rows[1], row(\"P1 ~ P2\", sd=\"up\", name=\"plain\"): at its left end, its outer \
             finger, at x = -0.885 um, has its gate on vss and diffusion of a beside it, so it \
             isn't the end finger, P1's, with its gate on ga and diffusion of a and n beside it: \
             the row has other than 0 dummies at that end",
            "rows[1], row(\"P1 ~ P2\", sd=\"up\", name=\"plain\"): at its right end, its outer \
             finger, at x = 0.735 um, has its gate on vss and diffusion of c beside it, so it \
             isn't the end finger, P2's, with its gate on gb and diffusion of c and n beside it: \
             the row has other than 0 dummies at that end",
            "rows[1], row(\"P1 ~ P2\", sd=\"up\", name=\"plain\"): its band has 4 fingers within \
             its dummies, where its devices' places have 2, so the diffusion between them can't \
             be checked against its marks",
        ]
    );
}

#[test]
fn finish_checks_the_marks() {
    let decls = single_frame(vec![
        transistors_row("row", "MD1 ~ M1", "down", None),
        tap_row("vss", "vss"),
    ]);
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("SKY130A"),
        |t| switch_package(t, 1),
        decls,
        "marks_finish",
    );
    mutate_declarations(&mut drawing, |d| {
        if let Some(declared_row::Row::Transistors(t)) = &mut d.frames[0].rows[0].row {
            t.marks.clear();
        }
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "finish failed: {failure:?}");
    assert!(checked.refusal.is_some(), "expected refusal");
    assert_eq!(
        step_problems(&checked, "rows_techniques"),
        &[
            "rows[0], row(\"MD1 M1\", sd=\"down\", name=\"row\"): between MD1 and M1, where no \
             \"~\" marks it, their diffusion steps between their widths, 0.5 and 1 um"
        ]
    );
}

// --- DummiesTest (the check's own cases) --------------------------------------
//
// The old techniques_test.py's `DummiesTest`, ported: the quad placed with `placed`
// dummies at each end of each of its rows of transistors, held to its
// declarations stating `declared`, as `finish`'s rows' techniques read it.

/// The quad's declarations, each row of transistors stating `dummies`.
fn quad_rows(dummies: i64) -> Declarations {
    single_frame(vec![
        tap_row("line2", "vdd"),
        transistors_row("line3", "M3 | M4", "up", Some(dummies)),
        transistors_row("line4", "M1 M2 | M1 M2", "up", Some(dummies)),
        transistors_row("line5", "M2 M1 | M2 M1", "up", Some(dummies)),
        transistors_row("line6", "M0 | M0", "up", Some(dummies)),
        tap_row("line7", "vss"),
    ])
}

/// The quad on `env_var`'s PDK at the tap distance of the techniques'
/// fixtures, placed with `placed` dummies, its declarations stating
/// `declared`: the drawing and its inputs.
fn quad_with(env_var: &str, placed: i64, declared: i64, tag: &str) -> (Drawing, Inputs, Placed) {
    let (mut drawing, inputs, rows) =
        place_drawing(fixture_tech(env_var), quad_package, quad_rows(placed), tag);
    mutate_declarations(&mut drawing, |decls| {
        for row in &mut decls.frames[0].rows {
            if let Some(declared_row::Row::Transistors(t)) = &mut row.row {
                t.dummies = int_value(declared);
            }
        }
    });
    (drawing, inputs, rows)
}

/// The quad's row `k`, from the top down, as a problem names it: its
/// declaration stating `dummies`, and none where it states none.
fn quad_row(k: usize, dummies: i64) -> String {
    let (row, name) = [
        ("M3 | M4", "line3"),
        ("M1 M2 | M1 M2", "line4"),
        ("M2 M1 | M2 M1", "line5"),
        ("M0 | M0", "line6"),
    ][k - 1];
    let stated = match dummies {
        0 => String::new(),
        n => format!(", dummies={n}"),
    };
    format!("rows[{k}], row(\"{row}\", sd=\"up\"{stated}, name=\"{name}\")")
}

/// The marks' check's problem of the quad's row `k`, whose band has
/// `fingers` within its dummies, where its devices' places have 2 or 8.
fn unchecked_marks(k: usize, dummies: i64, fingers: usize) -> String {
    let places = [2, 8, 8, 2][k - 1];
    format!(
        "{}: its band has {fingers} fingers within its dummies, where its devices' places \
         have {places}, so the diffusion between them can't be checked against its marks",
        quad_row(k, dummies)
    )
}

/// The dummy check's problem of the quad's row `k` at its `end` end, where
/// `which` finger, at `x` um, with its gate and the diffusion beside it
/// (`found`), isn't the end finger, of a device with its gate and the
/// diffusion beside it (`end_finger`).
fn not_the_end_finger(
    (k, dummies, end): (usize, i64, &str),
    which: &str,
    x: &str,
    found: (&str, &str),
    end_finger: (&str, &str, &str),
) -> String {
    let stated = match dummies {
        1 => "1 dummy".to_owned(),
        n => format!("{n} dummies"),
    };
    format!(
        "{}: at its {end} end, {which}, at x = {x} um, has its gate on {} and diffusion of {} \
         beside it, so it isn't the end finger, {}'s, with its gate on {} and diffusion of {} \
         beside it: the row has other than {stated} at that end",
        quad_row(k, dummies),
        found.0,
        found.1,
        end_finger.0,
        end_finger.1,
        end_finger.2,
    )
}

/// The rows' techniques' problems of the quad placed with `placed` dummies,
/// against its declarations stating `declared`: the dummy check's, then
/// the marks' check's, the butted taps' being none.
fn quad_problems(placed: i64, declared: i64, tag: &str) -> Vec<String> {
    let (mut drawing, mut inputs, _) = quad_with("SKY130A", placed, declared, tag);
    finish_step(&mut drawing, &mut inputs, "rows_techniques")
}

#[test]
fn rows_have_their_declarations_dummies() {
    // The whole step's problems none: each of its checks found the rows.
    for env_var in ["GF180MCUD", "SKY130A"] {
        for count in [1, 2] {
            let tag = format!("quad_{env_var}_{count}");
            let (mut drawing, mut inputs, _) = quad_with(env_var, count, count, &tag);
            let found = finish_step(&mut drawing, &mut inputs, "rows_techniques");
            assert_eq!(found, Vec::<String>::new(), "{tag}");
        }
    }
}

#[test]
fn rows_without_the_dummies_that_their_declarations_state() {
    // Rows placed without dummies, and with one at each end, against their
    // declarations with two: the outermost finger is the pair's, whose gate
    // isn't the bulk, or the dummy's next one in, which is the end finger;
    // a row of a finger each side of its axis has too few. Each row's marks
    // can't be checked, as its band holds other than its places' fingers.
    let gate = |k: usize, end: &str, x: &str, net: &str, bulk: &str| {
        format!(
            "{}: at its {end} end, the finger at x = {x} um has its gate on {net}, not the \
             bulk, {bulk}",
            quad_row(k, 2)
        )
    };
    let few = |k: usize, end: &str| {
        format!(
            "{}: at its {end} end, it has 2 fingers, too few for 2 dummies and an end finger",
            quad_row(k, 2)
        )
    };
    let pairs = [
        gate(2, "left", "-2.18", "i1", "vss"),
        gate(2, "right", "1.88", "i2", "vss"),
        gate(3, "left", "-2.18", "i2", "vss"),
        gate(3, "right", "1.88", "i1", "vss"),
    ];
    let mut none = vec![few(1, "left"), few(1, "right")];
    none.extend(pairs.iter().cloned());
    none.extend([few(4, "left"), few(4, "right")]);
    none.extend(
        [0, 4, 4, 0]
            .iter()
            .enumerate()
            .map(|(k, &f)| unchecked_marks(k + 1, 2, f)),
    );
    assert_eq!(quad_problems(0, 2, "quad_fewer_0"), none);
    let mut one = vec![
        gate(1, "left", "-0.29", "b", "vdd"),
        gate(1, "right", "0.14", "b", "vdd"),
    ];
    one.extend(pairs.iter().cloned());
    one.extend([
        gate(4, "left", "-0.29", "bias", "vss"),
        gate(4, "right", "0.14", "bias", "vss"),
    ]);
    one.extend(
        [0, 6, 6, 0]
            .iter()
            .enumerate()
            .map(|(k, &f)| unchecked_marks(k + 1, 2, f)),
    );
    assert_eq!(quad_problems(1, 2, "quad_fewer_1"), one);
    // The left dummies of the pair's upper row a gap apart from its end
    // finger: the diffusion between the inner dummy and the end finger
    // taken out, so that the dummy's diffusion stops short of the end
    // finger's (the Python's case moved the dummies 2 um left, which in the
    // drawing takes them out of the row's place).
    let (mut drawing, mut inputs, rows) = quad_with("SKY130A", 2, 2, "quad_gap");
    let band = rows
        .rows
        .as_option()
        .and_then(|r| r.rows.iter().find(|row| row.name == "line4"))
        .and_then(|r| r.envelope.as_option())
        .map(|a| (a.y0, a.y1))
        .expect("line4's band");
    let mut channels: Vec<i64> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| rect_of(s.rect.as_option()))
        .filter(|r| band.0 <= r.y0 && r.y0 < band.1)
        .map(|r| r.x0)
        .collect();
    channels.sort_unstable();
    // The end finger's channel, the third from the left.
    let end_finger = channels[2];
    drawing.cell.shapes.retain(|s| {
        let r = rect_of(s.rect.as_option());
        !(s.layer == "diff"
            && !s.net.is_empty()
            && r.x1 == end_finger
            && band.0 <= r.y0
            && r.y0 < band.1)
    });
    let found = finish_step(&mut drawing, &mut inputs, "rows_techniques");
    // The dummy check's one problem, the whole step's: the rows found, and
    // the band's fingers its places' and dummies'.
    assert_eq!(
        found,
        vec![format!(
            "{}: at its left end, the dummy at x = -2.76 um shares no diffusion with the end \
             finger at x = -2.18 um",
            quad_row(2, 2)
        )]
    );
}

#[test]
fn rows_with_more_dummies_than_their_declarations_state() {
    // Rows placed with two dummies at each end against their declarations
    // with one, and with one against their declarations without any: the
    // finger next in from the stated dummies, or the outer finger, is a
    // dummy, whose gate is the bulk, not the end device's. Each row's marks
    // can't be checked, as its band holds other than its places' fingers.
    let ends = |declared: i64, which: &str, xs: (&str, &str, &str, &str)| {
        let (narrow_left, narrow_right, wide_left, wide_right) = xs;
        let mut found = vec![
            not_the_end_finger(
                (1, declared, "left"),
                which,
                narrow_left,
                ("vdd", "o1"),
                ("M3", "b", "o1 and vdd"),
            ),
            not_the_end_finger(
                (1, declared, "right"),
                which,
                narrow_right,
                ("vdd", "o2"),
                ("M4", "b", "o2 and vdd"),
            ),
        ];
        for (k, left, right) in [
            (2, ("M1", "i1", "o1"), ("M2", "i2", "o2")),
            (3, ("M2", "i2", "o2"), ("M1", "i1", "o1")),
        ] {
            for (end, x, (device, gate, net)) in
                [("left", wide_left, left), ("right", wide_right, right)]
            {
                found.push(not_the_end_finger(
                    (k, declared, end),
                    which,
                    x,
                    ("vss", "t"),
                    (device, gate, &format!("{net} and t")),
                ));
            }
        }
        for (end, x) in [("left", narrow_left), ("right", narrow_right)] {
            found.push(not_the_end_finger(
                (4, declared, end),
                which,
                x,
                ("vss", "vss"),
                ("M0", "bias", "t and vss"),
            ));
        }
        found.extend(
            [4, 10, 10, 4]
                .iter()
                .enumerate()
                .map(|(k, &f)| unchecked_marks(k + 1, declared, f)),
        );
        found
    };
    assert_eq!(
        quad_problems(2, 1, "quad_more_2_1"),
        ends(
            1,
            "the finger next in from its 1 dummy",
            ("-0.74", "0.59", "-2.76", "2.46")
        )
    );
    assert_eq!(
        quad_problems(1, 0, "quad_more_1_0"),
        ends(0, "its outer finger", ("-0.83", "0.68", "-2.76", "2.46"))
    );
    // Without dummies, placed and stated: each row's outer fingers are its
    // end devices', and the whole step's problems none.
    assert_eq!(quad_problems(0, 0, "quad_none"), Vec::<String>::new());
}

// --- Stepped regions of two classes in one frame (MOSFET classes, step 6) ---

/// An NMOS of `class`, at its least length, one finger `finger_width_nm`
/// wide, on `(d, g, s, b)`.
fn class_nmos(
    tech: &Tech,
    class: &str,
    name: &str,
    finger_width_nm: i64,
    (d, g, s, b): (&str, &str, &str, &str),
) -> Device {
    let dc = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == class)
        .unwrap_or_else(|| panic!("no class {class}"));
    let spec = dc.nmos.as_option().expect("an NMOS");
    let length_nm = dc
        .nmos
        .as_option()
        .map_or(0, |m| m.min_length_nm)
        .max(dc.pmos.as_option().map_or(0, |m| m.min_length_nm));
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: spec.cell.clone(),
            device_class: class.into(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm,
            length_nm,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// switch_package's switch twice, a thick-oxide one (T1, its dummy TD1)
/// and a core one (M1, MD1), each its dummy 0.5 um wide beside its 1 um
/// switch, so that each row's shared region steps between their widths.
fn mixed_switches_package(tech: &Tech) -> Package {
    let devices = vec![
        class_nmos(tech, "thick_oxide", "T1", 1_000, ("y1", "clk", "a1", "vss")),
        class_nmos(tech, "thick_oxide", "TD1", 500, ("y1", "clkb", "y1", "vss")),
        class_nmos(tech, "core", "M1", 1_000, ("y2", "clk", "a2", "vss")),
        class_nmos(tech, "core", "MD1", 500, ("y2", "clkb", "y2", "vss")),
    ];
    let ports = vec![
        port_msg("a1", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("a2", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("y1", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("y2", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("clk", port::Direction::INPUT, port::Role::CLOCK),
        port_msg("clkb", port::Direction::INPUT, port::Role::CLOCK),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    Package {
        top: "mixed_switches".into(),
        modules: vec![Module {
            name: "mixed_switches".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["a1", "a2", "clk", "clkb", "vss", "y1", "y2"]
                    .iter()
                    .map(|n| (*n).to_string())
                    .collect(),
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A thick-oxide row and a core row of gf180mcuD in one frame, each with a
/// stepped shared region (proposals/done/mosfet_classes.md, "Step 6 design"):
/// marked, `finish`'s techniques (`unmarked_sharing`) hold each row to its
/// own class's diffusion ends and poly-to-diffusion space and find nothing,
/// where one view for the frame would misread one row's region; each mark
/// cleared, each row's step is found in its own words.
#[test]
fn each_rows_stepped_region_is_held_to_its_own_class_in_a_mixed_frame() {
    let rows = |thick: &str, core: &str| {
        single_frame(vec![
            transistors_row("thick", thick, "down", None),
            tap_row("vss", "vss"),
            transistors_row("core", core, "up", None),
        ])
    };
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("GF180MCUD"),
        mixed_switches_package,
        rows("TD1 ~ T1", "MD1 ~ M1"),
        "mixed_marks",
    );
    assert_eq!(
        finish_step(&mut drawing, &mut inputs, "rows_techniques"),
        Vec::<String>::new()
    );
    let (mut drawing, mut inputs, _) = place_drawing(
        fixture_tech("GF180MCUD"),
        mixed_switches_package,
        rows("TD1 ~ T1", "MD1 ~ M1"),
        "mixed_marks_cleared",
    );
    mutate_declarations(&mut drawing, |d| {
        *d = rows("TD1 T1", "MD1 M1");
    });
    let found = finish_step(&mut drawing, &mut inputs, "rows_techniques");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].contains("name=\"thick\"") && found[0].contains("between TD1 and T1"),
        "{found:?}"
    );
    assert!(
        found[1].contains("name=\"core\"") && found[1].contains("between MD1 and M1"),
        "{found:?}"
    );
}
