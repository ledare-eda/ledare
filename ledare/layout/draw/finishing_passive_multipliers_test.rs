// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Passive device count checks in `draw_finishing::checked` (moved from
//! `ledare/layout/devices/passives_test.py`'s `FinishTest`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - a device of the schematic left undrawn (`resistors("r", "R")` placed on
//!   an RC schematic, leaving `C` undrawn) is refused;
//! - a multi-unit capacitor drawn only in part (`capacitor_units("units",
//!   "C C", legs = "down")` placed with real shapes, fill exclusion, and
//!   native pins, changing only the recorded drawn count of `C` from 2 to 1)
//!   is refused with that problem alone, while leaving the real count of 2
//!   finishes cleanly.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{Pin, Rect, Shape, shape};
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Module, Netlist, Package, PdkCapacitor, PdkResistor, Port, device, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_rows::{Drawing, FillExclusion};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    CapacitorUnits, Declarations, DeclaredFrame, DeclaredRow, FillGroup, Resistors, Value,
    declared_row, value,
};
use statements_rust_proto::ledare::Statements;
use tech::Tech;

/// GF180MCU's layout rules, loaded from the compiled PDK descriptor runfile.
fn gf180_tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("read gf180mcuD descriptor");
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode gf180mcuD descriptor");
    Tech::new(pdk).expect("gf180mcuD tech")
}

/// An empty dynamic parameters message for `Inputs::parameters`.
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

fn port_msg(name: &str, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

/// A real `PdkResistor` of GF180MCU's `poly_high` class at its least width.
fn gf180_resistor(
    tech: &Tech,
    a: &str,
    b: &str,
    body: &str,
    length_nm: i64,
    multiplier: i32,
) -> PdkResistor {
    let class = tech
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.name == "poly_high")
        .expect("gf180mcuD poly_high resistor class");
    PdkResistor {
        a: a.into(),
        b: b.into(),
        body: body.into(),
        cell: class.cell.clone(),
        device_class: class.name.clone(),
        width_nm: class.min_width_nm,
        length_nm,
        multiplier,
        ..Default::default()
    }
}

/// A real `PdkCapacitor` of GF180MCU's `mim` class.
fn gf180_capacitor(
    tech: &Tech,
    a: &str,
    b: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> PdkCapacitor {
    let class = tech
        .pdk()
        .capacitor_classes
        .iter()
        .find(|c| c.name == "mim")
        .expect("gf180mcuD mim capacitor class");
    PdkCapacitor {
        a: a.into(),
        b: b.into(),
        cell: class.cell.clone(),
        device_class: class.name.clone(),
        width_nm,
        length_nm,
        multiplier,
        ..Default::default()
    }
}

/// Places `declarations` on `package` through the production rows placement
/// crate (`rows_placing::placement` -> `draw_rows::placed`), pins each port on
/// its first real placed terminal/rail shape, and records `fill_exclusions`.
fn place_and_pin(
    block: &str,
    tech: Tech,
    package: Package,
    declarations: Declarations,
    fill_exclusions: Vec<FillExclusion>,
) -> (Inputs, Drawing) {
    let mut inputs = Inputs {
        source: Source::Script(PathBuf::from("passives.stk.star")),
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
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block,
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
    .expect("place real passive rows");
    let rows_msg = placed_rows
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "finishing_passive_multipliers_{}_{}.binpb",
        std::process::id(),
        block,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let mut drawing = draw_rows::placed(block, rows_file.as_os_str(), &mut inputs)
        .expect("build Drawing from real placed rows");
    let _ = std::fs::remove_file(&rows_file);

    let mut pinned = BTreeSet::new();
    for pin in &rows_msg.pins {
        let Some(shape) = pin.shape.as_option() else {
            continue;
        };
        if pinned.insert(shape.net.clone()) {
            drawing.cell.pins.push(Pin {
                net: shape.net.clone(),
                layer: shape.layer.clone(),
                rect: shape.rect.clone(),
                ..Default::default()
            });
        }
    }
    drawing.fill_exclusions = fill_exclusions;
    (inputs, drawing)
}

/// Real placed `resistors("r", "R")` on the RC schematic (`R` 5 um x2 and `C`
/// 10 um x 8 um x1), pinned on `R`'s real terminals and body rail, so `R` is
/// drawn (count 2) and `C` is left undrawn (count 0).
fn rc_placed(block: &str) -> (Inputs, Drawing) {
    let tech = gf180_tech();
    let r = gf180_resistor(&tech, "a", "b", "vss", 5_000, 2);
    let c = gf180_capacitor(&tech, "b", "vss", 10_000, 8_000, 1);
    let module = Module {
        name: "rc".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Role::SIGNAL),
            port_msg("b", port::Role::SIGNAL),
            port_msg("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "vss".into()],
            devices: vec![
                Device {
                    name: "R".into(),
                    kind: Some(device::Kind::PdkResistor(Box::new(r))),
                    ..Default::default()
                },
                Device {
                    name: "C".into(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(c))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "rc".into(),
        modules: vec![module],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                    left: vec!["R".into()],
                    name: str_value("r"),
                    source: Some("rc.stk.star:2".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    place_and_pin(block, tech, package, declarations, Vec::new())
}

/// Real placed `capacitor_units("units", "C C", legs = "down")` on `units`
/// (`C` 5 um x 5 um, multiplier 2), with merged fill exclusion and pins on the
/// real placed `top` and `bottom` terminal shapes.
fn units_placed(block: &str) -> (Inputs, Drawing) {
    let tech = gf180_tech();
    let c = gf180_capacitor(&tech, "top", "bottom", 5_000, 5_000, 2);
    let module = Module {
        name: "units".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("top", port::Role::SIGNAL),
            port_msg("bottom", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["top".into(), "bottom".into()],
            devices: vec![Device {
                name: "C".into(),
                kind: Some(device::Kind::PdkCapacitor(Box::new(c))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "units".into(),
        modules: vec![module],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::CapacitorUnits(Box::new(
                    CapacitorUnits {
                        places: vec!["C".into(), "C".into()],
                        name: str_value("units"),
                        legs: str_value("down"),
                        source: Some("units.stk.star:2".into()),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        fill_groups: vec![FillGroup {
            rows: vec!["units".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (inputs, mut drawing) = place_and_pin(
        block,
        tech,
        package,
        declarations,
        vec![FillExclusion {
            members: Vec::new(),
            rows: vec!["units".into()],
            why: "an array, whose units' exclusions merge".into(),
        }],
    );
    // Join the two units' top-plate pads on m5 directly, and join their
    // bottom-plate feet on m4 via a trunk clear of the bottom plates' spacing,
    // so `connectivity` passes and the full-count positive control freezes.
    let rows_bytes = drawing
        .rows
        .native
        .as_ref()
        .and_then(|n| n.placed.as_ref())
        .expect("placed rows bytes");
    let placed_msg =
        placement_rust_proto::ledare::rows::Placed::decode_from_slice(rows_bytes).expect("Placed");
    let rows_msg = placed_msg.rows.as_option().expect("Rows");
    let pin_shape = |name: &str| {
        rows_msg
            .pins
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.shape.as_option())
            .unwrap_or_else(|| panic!("missing placed pin {name}"))
    };
    let push_bar = |shapes: &mut Vec<Shape>, layer: &str, net: &str, rect: Rect| {
        shapes.push(Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(rect),
            source: EnumValue::from(shape::Source::GENERATED),
            ..Default::default()
        });
    };
    let top0 = pin_shape("units.C.a.0");
    let top1 = pin_shape("units.C.a.1");
    let tr0 = top0.rect.as_option().expect("top 0 rect");
    let tr1 = top1.rect.as_option().expect("top 1 rect");
    push_bar(
        &mut drawing.cell.shapes,
        &top0.layer,
        &top0.net,
        Rect {
            x0: tr0.x0.min(tr1.x0),
            y0: tr0.y0.min(tr1.y0),
            x1: tr0.x1.max(tr1.x1),
            y1: tr0.y1.max(tr1.y1),
            ..Default::default()
        },
    );
    let bot0 = pin_shape("units.C.b.0");
    let bot1 = pin_shape("units.C.b.1");
    let br0 = bot0.rect.as_option().expect("bottom 0 rect");
    let br1 = bot1.rect.as_option().expect("bottom 1 rect");
    let trunk_y1 = br0.y0.min(br1.y0) - 300;
    let trunk_y0 = trunk_y1 - (br0.y1 - br0.y0);
    for br in [br0, br1] {
        push_bar(
            &mut drawing.cell.shapes,
            &bot0.layer,
            &bot0.net,
            Rect {
                x0: br.x0,
                y0: trunk_y0,
                x1: br.x1,
                y1: br.y1,
                ..Default::default()
            },
        );
    }
    push_bar(
        &mut drawing.cell.shapes,
        &bot0.layer,
        &bot0.net,
        Rect {
            x0: br0.x0.min(br1.x0),
            y0: trunk_y0,
            x1: br0.x1.max(br1.x1),
            y1: trunk_y1,
            ..Default::default()
        },
    );
    (inputs, drawing)
}

#[test]
fn a_device_left_undrawn_is_refused() {
    // Real placed `resistors("r", "R")` on `rc` draws R twice and leaves C
    // undrawn: refused with that single problem alone.
    let (mut inputs, mut drawing) = rc_placed("rc_undrawn");
    assert_eq!(drawing.own.drawn.get("R"), Some(&2));
    assert_eq!(drawing.own.drawn.get("C"), None);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    let refusal = checked.refusal.as_deref().expect("expected refusal");
    let problems: Vec<&str> = refusal
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .lines()
        .skip(1)
        .collect();
    assert_eq!(
        problems,
        vec!["  C has 1 devices in the schematic but 0 in the layout"]
    );
}

#[test]
fn a_capacitor_drawn_in_part_is_refused() {
    // Positive control: real placed `capacitor_units("units", "C C")` records
    // both units of C and freezes cleanly with no problems.
    let (mut ok_inputs, mut ok_drawing) = units_placed("units_full");
    assert_eq!(ok_drawing.own.drawn.get("C"), Some(&2));
    let (ok_checked, ok_failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(ok_failure.is_none(), "unexpected failure: {ok_failure:?}");
    assert_eq!(
        ok_checked.refusal, None,
        "expected clean finish: {ok_checked:?}"
    );
    assert_eq!(ok_checked.terminal, "freeze");

    // Change only the recorded drawn count of C from 2 to 1 on the real placed
    // state: refused with that single problem alone.
    let (mut inputs, mut drawing) = units_placed("units_part");
    assert_eq!(drawing.own.drawn.get("C"), Some(&2));
    drawing.own.drawn.insert("C".into(), 1);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    let refusal = checked.refusal.as_deref().expect("expected refusal");
    let problems: Vec<&str> = refusal
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .lines()
        .skip(1)
        .collect();
    assert_eq!(
        problems,
        vec!["  C has 2 devices in the schematic but 1 in the layout"]
    );
}
