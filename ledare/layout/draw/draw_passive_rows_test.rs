// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests rows of passives (resistors and MIM capacitors) through
//! `rows_placing::placement`, `draw_rows::placed`, `rows::messages::place`,
//! `draw_lowering::lowered`, and `draw_lowering::applied::placed_again`
//! (moved from `ledare/layout/passive_rows_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - a mirrored pair of resistors is turned by the nets at its ends (including
//!   `Resistors.flipped` for `written_round` and `mirrored_loads`);
//! - the schematic's pairs of resistors and capacitors must stand in a row
//!   with an axis (whether or not another row has one);
//! - an undeclared symmetry mirrored by a row of resistors and transistors is
//!   refused;
//! - `keep_clear(...)` refuses a row of resistors and a row of a capacitor;
//! - widening a gap below a capacitor row moves the row, its pins, and its
//!   object box up by the exact widening while preserving `object_spaces`.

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
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Intent, MirroredPair, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkResistor,
    Polarity, Port, SymmetryPair, device, intent, module, port,
};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{
    Again, At, Capacitors, Declarations, DeclaredFrame, DeclaredRow, Gaps, Names, PlaceRequest,
    Resistors, Taps, Transistors, Value, Values, declared_row, place_result, value,
};
use statements_rust_proto::ledare::{Cleared, Statement, Statements, statement};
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

fn str_value(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn tuple_value(items: &[&str]) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Tuple(Box::new(Values {
            items: items
                .iter()
                .map(|text| Value {
                    value: Some(value::Value::Str((*text).into())),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    })
}

fn port_msg(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn nmos_device(tech: &Tech, name: &str, nets: [&str; 4], total_w_nm: i64, fingers: i32) -> Device {
    let [d, g, s, b] = nets;
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: total_w_nm / i64::from(fingers),
            length_nm: nmos.min_length_nm,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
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

fn mim_capacitor(tech: &Tech, name: &str, a: &str, b: &str, w_nm: i64, l_nm: i64) -> Device {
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
            width_nm: w_nm,
            length_nm: l_nm,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn symmetric(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mirrored(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package_of(name: &str, ports: Vec<Port>, devices: Vec<Device>, intents: Vec<Intent>) -> Package {
    let mut nets: Vec<String> = ports.iter().map(|p| p.name.clone()).collect();
    for dev in &devices {
        match &dev.kind {
            Some(device::Kind::Mosfet(m)) => {
                nets.extend([m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()]);
            }
            Some(device::Kind::PdkResistor(r)) => {
                nets.extend([r.a.clone(), r.b.clone(), r.body.clone()]);
            }
            Some(device::Kind::PdkCapacitor(c)) => {
                nets.extend([c.a.clone(), c.b.clone()]);
            }
            Some(
                device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None => {}
        }
    }
    nets.sort();
    nets.dedup();
    Package {
        top: name.into(),
        modules: vec![Module {
            name: name.into(),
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

fn pair_package(tech: &Tech, paired: bool) -> Package {
    let devices = vec![
        nmos_device(tech, "M1", ["outn", "inp", "tail", "vss"], 2_000, 2),
        nmos_device(tech, "M2", ["outp", "inn", "tail", "vss"], 2_000, 2),
        poly_high_resistor(tech, "R1", "vdd", "outn", "vss", 5_000),
        poly_high_resistor(tech, "R2", "vdd", "outp", "vss", 5_000),
    ];
    let intents = if paired {
        vec![symmetric("M1", "M2"), symmetric("R1", "R2")]
    } else {
        Vec::new()
    };
    package_of(
        if paired { "resistor_pair" } else { "unpaired" },
        vec![
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("inp", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("inn", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("tail", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        devices,
        intents,
    )
}

fn written_round_package(tech: &Tech) -> Package {
    package_of(
        "written_round",
        vec![
            port_msg("outp", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("outn", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        vec![
            poly_high_resistor(tech, "R1", "vdd", "outn", "vss", 2_000),
            poly_high_resistor(tech, "R2", "outp", "vdd", "vss", 2_000),
        ],
        vec![symmetric("R1", "R2")],
    )
}

fn mirrored_loads_package(tech: &Tech) -> Package {
    package_of(
        "mirrored_loads",
        vec![
            port_msg("out", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        vec![
            nmos_device(tech, "M1", ["x", "x", "vss", "vss"], 2_000, 1),
            nmos_device(tech, "M2", ["out", "x", "vss", "vss"], 2_000, 1),
            poly_high_resistor(tech, "R1", "vdd", "x", "vss", 2_000),
            poly_high_resistor(tech, "R2", "vdd", "out", "vss", 2_000),
        ],
        vec![mirrored("M1", "M2"), mirrored("R1", "R2")],
    )
}

fn over_package(tech: &Tech) -> Package {
    package_of(
        "capacitor_over",
        vec![
            port_msg("out", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        vec![
            mim_capacitor(tech, "CC", "z", "out", 6_000, 5_000),
            poly_high_resistor(tech, "RZ", "x", "z", "vss", 4_000),
        ],
        Vec::new(),
    )
}

fn paired_capacitors_package(tech: &Tech, capacitors: bool) -> Package {
    let mut devices = vec![
        nmos_device(tech, "M1", ["x", "i1", "g", "g"], 2_000, 1),
        nmos_device(tech, "M2", ["y", "i2", "g", "g"], 2_000, 1),
    ];
    let mut intents = vec![symmetric("M1", "M2")];
    if capacitors {
        devices.push(mim_capacitor(tech, "C1", "x", "g", 6_000, 5_000));
        devices.push(mim_capacitor(tech, "C2", "y", "g", 6_000, 5_000));
        intents.push(symmetric("C1", "C2"));
    } else {
        devices.push(mim_capacitor(tech, "C1", "x", "y", 6_000, 5_000));
    }
    package_of(
        "paired",
        vec![
            port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("i1", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("i2", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("g", port::Direction::INOUT, port::Role::GROUND),
        ],
        devices,
        intents,
    )
}

fn resistor_row(
    left: &[&str],
    right: Option<&[&str]>,
    name: &str,
    flipped: &[&str],
) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Resistors(Box::new(Resistors {
            left: left.iter().map(|s| (*s).into()).collect(),
            right: match right {
                Some(r) => MessageField::some(Names {
                    names: r.iter().map(|s| (*s).into()).collect(),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            name: str_value(name),
            tap: str_value("down"),
            flipped: if flipped.is_empty() {
                MessageField::none()
            } else {
                tuple_value(flipped)
            },
            flipped_names: flipped.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn transistor_row(left: &[&str], right: Option<&[&str]>, name: &str, sd: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: left.iter().map(|s| (*s).into()).collect(),
            right: match right {
                Some(r) => MessageField::some(Names {
                    names: r.iter().map(|s| (*s).into()).collect(),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            sd: str_value(sd),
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

fn capacitor_row(device: &str, name: &str, contacts: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
            names: vec![device.into()],
            name: str_value(name),
            contacts: str_value(contacts),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn try_place(
    tech: Tech,
    package: Package,
    rows: Vec<DeclaredRow>,
    tag: &str,
) -> Result<(rows_placing::Placement, Inputs), rows_placing::Failed> {
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    let inputs = Inputs {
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
    let placed = rows_placing::placement(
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
    )?;
    Ok((placed, inputs))
}

fn place_drawing(
    tech: Tech,
    package: Package,
    rows: Vec<DeclaredRow>,
    tag: &str,
) -> (Drawing, Inputs, rows_placing::Placement) {
    let (placement, mut inputs) =
        try_place(tech, package, rows, tag).expect("rows placement succeeds");
    let rows_msg = placement
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_passive_rows_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows::placed");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs, placement)
}

/// The words that the step says of the rows' own refusal (`Unplaced::said`),
/// as place_rows prints them.
fn refusal_text(failed: rows_placing::Failed) -> String {
    match failed {
        rows_placing::Failed::Unplaced(found) => found.said(),
        other => panic!("expected the rows' own refusal, Unplaced, got {other:?}"),
    }
}

fn rect_of(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.expect("rect set");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn pins_map(rows: &Rows) -> HashMap<String, Rect> {
    rows.pins
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                rect_of(p.shape.as_option().expect("pin shape").rect.as_option()),
            )
        })
        .collect()
}

fn objects_map(rows: &Rows) -> HashMap<String, Rect> {
    rows.objects
        .iter()
        .map(|o| (o.name.clone(), rect_of(o.rect.as_option())))
        .collect()
}

fn object_spaces(rows: &Rows) -> Vec<(String, String, i64)> {
    let mut entries: Vec<(String, String, i64)> = rows
        .objects
        .iter()
        .flat_map(|o| {
            o.spaces
                .iter()
                .map(|s| (o.name.clone(), s.layer.clone(), s.nm))
        })
        .collect();
    entries.sort();
    entries
}

fn unwrap_err<T, E>(res: Result<T, E>, msg: &str) -> E {
    match res {
        Ok(_) => panic!("{msg}"),
        Err(err) => err,
    }
}

#[test]
fn a_mirrored_pair_is_turned_by_its_nets() {
    let tech = tech_of("GF180MCUD");
    let err = refusal_text(unwrap_err(
        try_place(
            tech_of("GF180MCUD"),
            written_round_package(&tech),
            vec![resistor_row(&["R1"], Some(&["R2"]), "loads", &[])],
            "written_round_unflipped",
        ),
        "unflipped written_round must be refused",
    ));
    assert!(
        err.contains(
            "R1 and R2 are mirror images, but R1's top is on vdd and R2's on \
             outp, which isn't vdd's mirror image, vdd: turn R2 over (name it \
             in flipped), or R1"
        ),
        "unexpected refusal: {err}"
    );

    for flipped in [["R2"], ["R1"]] {
        try_place(
            tech_of("GF180MCUD"),
            written_round_package(&tech),
            vec![resistor_row(&["R1"], Some(&["R2"]), "loads", &flipped)],
            &format!("written_round_flipped_{}", flipped[0]),
        )
        .expect("flipped written_round must succeed");
    }

    // Mirrored loads: vdd is its own mirror image while x and out have none.
    try_place(
        tech_of("GF180MCUD"),
        mirrored_loads_package(&tech),
        vec![resistor_row(&["R1"], Some(&["R2"]), "loads", &[])],
        "mirrored_loads_unflipped",
    )
    .expect("unflipped mirrored_loads must succeed");

    let err = refusal_text(unwrap_err(
        try_place(
            tech_of("GF180MCUD"),
            mirrored_loads_package(&tech),
            vec![resistor_row(&["R1"], Some(&["R2"]), "loads", &["R2"])],
            "mirrored_loads_flipped",
        ),
        "flipped mirrored_loads must be refused",
    ));
    assert!(
        err.contains(
            "R1's top is on vdd and R2's on out, which isn't vdd's mirror image, \
             vdd: turn R2 over (leave it out of flipped), or R1"
        ),
        "unexpected refusal: {err}"
    );
}

#[test]
fn resistor_schematics_pairs_are_mirrored() {
    let tech = tech_of("GF180MCUD");
    for mirrored_pair in [true, false] {
        let pair_row = if mirrored_pair {
            transistor_row(&["M1"], Some(&["M2"]), "pair", "up")
        } else {
            transistor_row(&["M1", "M2"], None, "pair", "up")
        };
        let err = refusal_text(unwrap_err(
            try_place(
                tech_of("GF180MCUD"),
                pair_package(&tech, true),
                vec![
                    resistor_row(&["R1", "R2"], None, "loads", &[]),
                    pair_row,
                    tap_row("vss", "vss"),
                ],
                if mirrored_pair {
                    "resistor_unaxed_with_axis"
                } else {
                    "resistor_unaxed_without_axis"
                },
            ),
            "unaxed paired resistors must be refused",
        ));
        assert!(
            err.contains(
                "resistors('R1 R2', name='loads', tap='down'): the schematic pairs R1 \
                 with R2, but R1 is in no row with an axis"
            ),
            "unexpected refusal: {err}"
        );
        if !mirrored_pair {
            assert!(!err.contains("M1"), "unaxed transistor row checked: {err}");
        }
    }
}

#[test]
fn resistor_mirrored_pair_is_declared() {
    let tech = tech_of("GF180MCUD");
    let err = refusal_text(unwrap_err(
        try_place(
            tech_of("GF180MCUD"),
            pair_package(&tech, false),
            vec![
                resistor_row(&["R1"], Some(&["R2"]), "loads", &[]),
                transistor_row(&["M1"], Some(&["M2"]), "pair", "up"),
                tap_row("vss", "vss"),
            ],
            "resistor_undeclared",
        ),
        "undeclared symmetry must be refused",
    ));
    assert!(
        err.contains("the rows mirror M1+M2, which with R1+R2 is a symmetry")
            || err.contains("the rows mirror M1+M2, R1+R2, which is a symmetry"),
        "unexpected refusal: {err}"
    );
}

#[test]
fn clear_keeps_rows_of_transistors_clear_for_resistors() {
    let tech = tech_of("GF180MCUD");
    let (mut drawing, inputs, _) = place_drawing(
        tech_of("GF180MCUD"),
        pair_package(&tech, true),
        vec![
            resistor_row(&["R1"], Some(&["R2"]), "loads", &[]),
            transistor_row(&["M1"], Some(&["M2"]), "pair", "up"),
            tap_row("vss", "vss"),
        ],
        "clear_resistors",
    );
    let expanded = Expanded {
        statements: vec![Statement {
            kind: Some(statement::Kind::Cleared(Box::new(Cleared {
                rows: vec!["loads".into(), "pair".into()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let said = Said {
        block: "clear_resistors",
        name: "passive_rows_pair.stk",
        path: OsStr::new("passive_rows_pair.stk"),
        script: false,
    };
    let err = match draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]) {
        Ok(_) => panic!("clear on resistor row must be refused"),
        Err(refusal) => refusal.failure,
    };
    match err {
        Failure::Refused(words) => assert!(
            words.contains("loads is a row of resistors"),
            "unexpected refusal: {words}"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }
}

#[test]
fn a_capacitor_row_moves_with_the_rows_placed_again() {
    for env_var in ["GF180MCUD", "SKY130A"] {
        let tech = tech_of(env_var);
        let (mut drawing, inputs, placement) = place_drawing(
            tech_of(env_var),
            over_package(&tech),
            vec![
                capacitor_row("CC", "cc", "left"),
                resistor_row(&["RZ"], None, "rz", &["RZ"]),
            ],
            &format!("cap_move_{env_var}"),
        );
        let native = placement.placed.rows.as_option().expect("native rows");
        assert_eq!(native.rows.len(), 2, "{env_var}: expected 2 rows (cc, rz)");
        let placed_gap = rect_of(native.rows[0].envelope.as_option()).y0
            - rect_of(native.rows[1].envelope.as_option()).y1;

        let mut request: PlaceRequest = placement.request.clone();
        request.again = MessageField::some(Again {
            at: MessageField::some(At {
                frames: vec![Gaps {
                    nm: vec![placed_gap + 1000],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        });
        let moved_placed = match rows::messages::place(&request).result {
            Some(place_result::Result::Placed(placed)) => *placed,
            other => panic!("{env_var}: expected Placed on widened gap, got {other:?}"),
        };
        let moved = moved_placed.rows.as_option().expect("moved rows").clone();
        let by = moved.rows[0].offset - native.rows[0].offset;
        assert_eq!(by, 1000, "{env_var}: offset shift");
        assert_eq!(
            moved.rows[1].offset, native.rows[1].offset,
            "{env_var}: lower row must stay fixed"
        );
        let native_pins = pins_map(native);
        let moved_pins = pins_map(&moved);
        for name in ["cc.CC.a", "cc.CC.b"] {
            assert_eq!(
                moved_pins[name],
                native_pins[name].moved(0, by),
                "{env_var}: pin {name}"
            );
        }
        let native_objects = objects_map(native);
        let moved_objects = objects_map(&moved);
        assert_eq!(
            moved_objects["row.cc"],
            native_objects["row.cc"].moved(0, by),
            "{env_var}: row.cc bound"
        );
        assert_eq!(
            object_spaces(&moved),
            object_spaces(native),
            "{env_var}: object_spaces must be preserved"
        );

        let module = inputs
            .package
            .modules
            .iter()
            .find(|m| m.name == inputs.package.top)
            .expect("top module");
        draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, module, moved_placed)
            .expect("placed_again succeeds");
    }
}

#[test]
fn capacitor_schematics_pairs_are_mirrored() {
    let tech = tech_of("GF180MCUD");
    for mirrored_pair in [true, false] {
        let pair_row = if mirrored_pair {
            transistor_row(&["M1"], Some(&["M2"]), "pair", "up")
        } else {
            transistor_row(&["M1", "M2"], None, "pair", "up")
        };
        let err = refusal_text(unwrap_err(
            try_place(
                tech_of("GF180MCUD"),
                paired_capacitors_package(&tech, true),
                vec![
                    capacitor_row("C1", "c1", "left"),
                    capacitor_row("C2", "c2", "right"),
                    pair_row,
                    tap_row("ground", "g"),
                ],
                if mirrored_pair {
                    "cap_pair_with_axis"
                } else {
                    "cap_pair_without_axis"
                },
            ),
            "paired capacitor in single-cap row must be refused",
        ));
        assert!(
            err.contains(
                "capacitors('C1', name='c1', contacts='left'): the \
                 schematic pairs C1 with C2, but nothing makes their rows each \
                 other's images: a row of a capacitor has no axis, so its frame \
                 must make its row the image of the row that draws C2"
            ),
            "unexpected refusal: {err}"
        );
        if !mirrored_pair {
            assert!(!err.contains("M1"), "unaxed transistor row checked: {err}");
        }
    }

    // One self-symmetric capacitor beside an unaxed transistor pair succeeds.
    try_place(
        tech_of("GF180MCUD"),
        paired_capacitors_package(&tech, false),
        vec![
            capacitor_row("C1", "c1", "left"),
            transistor_row(&["M1", "M2"], None, "pair", "up"),
            tap_row("ground", "g"),
        ],
        "single_capacitor",
    )
    .expect("single self-symmetric capacitor must succeed");
}

#[test]
fn clear_keeps_rows_of_transistors_clear_for_capacitor() {
    let tech = tech_of("GF180MCUD");
    let (mut drawing, inputs, _) = place_drawing(
        tech_of("GF180MCUD"),
        over_package(&tech),
        vec![
            capacitor_row("CC", "cc", "left"),
            resistor_row(&["RZ"], None, "rz", &["RZ"]),
        ],
        "clear_capacitor",
    );
    let expanded = Expanded {
        statements: vec![Statement {
            kind: Some(statement::Kind::Cleared(Box::new(Cleared {
                rows: vec!["cc".into()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let said = Said {
        block: "clear_capacitor",
        name: "capacitor_case.stk",
        path: OsStr::new("capacitor_case.stk"),
        script: false,
    };
    let err = match draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[]) {
        Ok(_) => panic!("clear on capacitor row must be refused"),
        Err(refusal) => refusal.failure,
    };
    match err {
        Failure::Refused(words) => assert!(
            words.contains("cc is a row of a capacitor; it keeps"),
            "unexpected refusal: {words}"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }
}
