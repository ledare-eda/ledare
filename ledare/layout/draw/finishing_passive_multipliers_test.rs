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
//!   native pins, one of its top plates left out of the cell's shapes) is
//!   refused with that problem alone, while the whole drawing finishes
//!   cleanly, its rows' tally of `C` changed or not, as `finish` counts a
//!   capacitor's units by its top plates.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{DrawnUnits, Library, Pin, Rect, Shape, cell, shape};
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Module, Netlist, Package, PdkCapacitor, PdkResistor, Port, device, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_rows::{Drawing, FillExclusion};
use golden_rust_proto::ledare::Drawing as GoldenDrawing;
use part_rust_proto::ledare::stick::{Part, Units};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    CapacitorUnits, Declarations, DeclaredFrame, DeclaredRow, FillGroup, Instances, Resistors,
    Subcell, Value, declared_row, value,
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
    part: Option<Part>,
    subcells: Vec<Subcell>,
) -> (Inputs, Drawing) {
    let mut inputs = Inputs {
        source: Source::Script(PathBuf::from("passives.stk.star")),
        part,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new([]),
        subcells: subcells.clone(),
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
            part: inputs.part.as_ref(),
            form: rows_placing::Form::Script,
        },
        rows_placing::Carried {
            subcells,
            ..Default::default()
        },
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
                    tap: str_value("down"),
                    source: Some("rc.stk.star:2".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    place_and_pin(
        block,
        tech,
        package,
        declarations,
        Vec::new(),
        None,
        Vec::new(),
    )
}

/// Real placed `capacitor_units("units", "C C", legs = "down")` on `units`
/// (`C` 5 um x 5 um, multiplier 2), with merged fill exclusion and pins on the
/// real placed `top` and `bottom` terminal shapes.
fn units_placed(block: &str) -> (Inputs, Drawing) {
    units_drawn(block, 2, 2, None, Vec::new())
}

/// Real placed `capacitor_units("units", ...)` of `places` units of `C`, of
/// `multiplier` units in the schematic, as the drawing of `part`, a
/// subcell's own, where given, whose plan counts its units, else as the
/// block's own, given `subcells` to place; its units' pads joined over them
/// and their feet by a trunk below them, so that `connectivity` passes.
fn units_drawn(
    block: &str,
    multiplier: i32,
    places: usize,
    part: Option<Part>,
    subcells: Vec<Subcell>,
) -> (Inputs, Drawing) {
    units_sized(block, multiplier, places, part, subcells, (5_000, 5_000))
}

/// [`units_drawn`] of a capacitor `width` by `length`, in nm.
fn units_sized(
    block: &str,
    multiplier: i32,
    places: usize,
    part: Option<Part>,
    subcells: Vec<Subcell>,
    (width, length): (i64, i64),
) -> (Inputs, Drawing) {
    let tech = gf180_tech();
    let c = gf180_capacitor(&tech, "top", "bottom", width, length, multiplier);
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
    // The row of units, and a row of cells of each subcell below it.
    let mut rows = vec![DeclaredRow {
        row: Some(declared_row::Row::CapacitorUnits(Box::new(
            CapacitorUnits {
                places: vec!["C".into(); places],
                name: str_value("units"),
                legs: str_value("down"),
                source: Some("units.stk.star:2".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }];
    for given in &subcells {
        let name = given.part.as_option().expect("a part").name.clone();
        rows.push(DeclaredRow {
            row: Some(declared_row::Row::Instances(Box::new(Instances {
                left: vec![name.clone()],
                name: str_value(&format!("cells_{name}")),
                source: Some("units.stk.star:3".into()),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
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
        part,
        subcells,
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
    let tops: Vec<&Shape> = (0..places)
        .map(|k| pin_shape(&format!("units.C.a.{k}")))
        .collect();
    let bounding = |rects: &[&Rect]| Rect {
        x0: rects.iter().map(|r| r.x0).min().expect("a rect"),
        y0: rects.iter().map(|r| r.y0).min().expect("a rect"),
        x1: rects.iter().map(|r| r.x1).max().expect("a rect"),
        y1: rects.iter().map(|r| r.y1).max().expect("a rect"),
        ..Default::default()
    };
    let top_rects: Vec<&Rect> = (tops.iter())
        .map(|t| t.rect.as_option().expect("a top pad's rect"))
        .collect();
    push_bar(
        &mut drawing.cell.shapes,
        &tops[0].layer,
        &tops[0].net,
        bounding(&top_rects),
    );
    let feet: Vec<&Shape> = (0..places)
        .map(|k| pin_shape(&format!("units.C.b.{k}")))
        .collect();
    let foot_rects: Vec<&Rect> = (feet.iter())
        .map(|f| f.rect.as_option().expect("a foot's rect"))
        .collect();
    let (layer, net) = (feet[0].layer.clone(), feet[0].net.clone());
    let trunk_y1 = foot_rects.iter().map(|r| r.y0).min().expect("a foot") - 300;
    let trunk_y0 = trunk_y1 - (foot_rects[0].y1 - foot_rects[0].y0);
    for br in &foot_rects {
        push_bar(
            &mut drawing.cell.shapes,
            &layer,
            &net,
            Rect {
                x0: br.x0,
                y0: trunk_y0,
                x1: br.x1,
                y1: br.y1,
                ..Default::default()
            },
        );
    }
    let span = bounding(&foot_rects);
    push_bar(
        &mut drawing.cell.shapes,
        &layer,
        &net,
        Rect {
            x0: span.x0,
            y0: trunk_y0,
            x1: span.x1,
            y1: trunk_y1,
            ..Default::default()
        },
    );
    (inputs, drawing)
}

/// The part of a subcell `name` that draws `count` of C's units, which
/// stands in part, and places `subcells`.
fn tile_part(name: &str, count: i64, subcells: &[&str]) -> Part {
    Part {
        name: name.into(),
        devices: vec!["C".into()],
        subcells: subcells.iter().map(|s| (*s).to_string()).collect(),
        ports: vec!["bottom".into(), "top".into()],
        units: vec![Units {
            device: "C".into(),
            count,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The problems of `checked`'s refusal of a capacitor's count, its
/// subcells' records' and its own, each its line: those of the fill's
/// exclusions, which a test of the counts places too near, left out.
fn counted_problems(checked: &draw_finishing::Checked) -> Vec<String> {
    problems_of(checked)
        .into_iter()
        .filter(|p| !p.starts_with("the ndmy that"))
        .collect()
}

/// The problems of `checked`'s refusal, each its line.
fn problems_of(checked: &draw_finishing::Checked) -> Vec<String> {
    let refusal = checked.refusal.as_deref().expect("expected refusal");
    refusal
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .lines()
        .skip(1)
        .map(|line| line.trim().to_string())
        .collect()
}

/// The cells that `checked` wrote, read.
fn written_cells(checked: &draw_finishing::Checked) -> Library {
    let written = checked.written.as_ref().expect("written files");
    let (_, bytes) = (written.files.iter())
        .find(|(flag, _)| *flag == "--cells")
        .expect("the cells");
    Library::decode_from_slice(bytes).expect("a Library")
}

/// The geometry of `library`'s top cell.
fn top_geometry(library: &mut Library) -> &mut cell_rust_proto::ledare::Geometry {
    let top = library.top.clone();
    let cell = (library.cells.iter_mut())
        .find(|c| c.name == top)
        .expect("the top cell");
    match &mut cell.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        _ => panic!("a geometry"),
    }
}

/// The finished cells of a subcell `name` that draws `places` of C's units
/// of 4 and whose part counts `count`, its record of its top plates set to
/// `recorded`.
fn tile_cells(name: &str, places: usize, count: i64, recorded: i64) -> (Part, Library) {
    tile_recorded(name, places, count, |units| units[0].count = recorded)
}

/// The finished cells of a subcell `name` that draws `places` of C's units
/// of 4 and whose part counts `count`, its record of its top plates as
/// `doctor` leaves it.
fn tile_recorded(
    name: &str,
    places: usize,
    count: i64,
    doctor: impl FnOnce(&mut Vec<DrawnUnits>),
) -> (Part, Library) {
    let part = tile_part(name, count, &[]);
    let (mut inputs, mut drawing) = units_drawn(name, 4, places, Some(part.clone()), Vec::new());
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.refusal, None, "{checked:?}");
    let mut cells = written_cells(&checked);
    let units = &mut top_geometry(&mut cells).units;
    assert_eq!(units.len(), 1, "{units:?}");
    doctor(units);
    (part, cells)
}

/// The subcell of `part`, drawn as `cells`, as a drawing is given it.
fn subcell(part: &Part, cells: &Library) -> Subcell {
    Subcell {
        part: MessageField::some(part.clone()),
        cells: MessageField::some(cells.clone()),
        ..Default::default()
    }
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

    // The rows' tally is no evidence: a tally of 1 where the cell draws two
    // top plates of C finishes, as `finish` counts the plates, and the
    // golden drawing holds the plates' 2, not the tally's 1.
    let (mut inputs, mut drawing) = units_placed("units_tally");
    drawing.own.drawn.insert("C".into(), 1);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.refusal, None, "{checked:?}");
    let written = checked.written.as_ref().expect("written files");
    let (_, golden) = (written.files.iter())
        .find(|(flag, _)| *flag == "--drawing")
        .expect("the golden drawing");
    let golden = GoldenDrawing::decode_from_slice(golden).expect("a Drawing");
    let published: Vec<(&str, i32)> = (golden.devices.iter())
        .map(|d| (d.device.as_str(), d.count))
        .collect();
    assert_eq!(published, [("C", 2)]);

    // One top plate of C left out of the cell's shapes, its rows' tally
    // and the schematic agreeing: refused with that single problem alone.
    let (mut inputs, mut drawing) = units_placed("units_part");
    assert_eq!(drawing.own.drawn.get("C"), Some(&2));
    let plate = inputs.tech.pdk().layout.capacitors[0].plate.clone();
    let first = (drawing.cell.shapes.iter())
        .position(|s| s.layer == plate)
        .expect("a top plate");
    drawing.cell.shapes.remove(first);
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

#[test]
fn a_subcells_drawing_with_a_plate_left_out_is_refused_at_its_own_finish() {
    // A tile of 2 of C's 4 units, whose part counts 2: it finishes and
    // records its two top plates.
    let (mut inputs, mut drawing) =
        units_drawn("tile", 4, 2, Some(tile_part("tile", 2, &[])), Vec::new());
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.refusal, None, "{checked:?}");
    let units: Vec<(Vec<String>, i64)> = (top_geometry(&mut written_cells(&checked)).units)
        .iter()
        .map(|u| (u.devices.clone(), u.count))
        .collect();
    assert_eq!(units, [(vec!["C".to_string()], 2)]);

    // One of its plates left out of its shapes, its rows' pattern and its
    // plan agreeing: refused there.
    let (mut inputs, mut drawing) =
        units_drawn("tile", 4, 2, Some(tile_part("tile", 2, &[])), Vec::new());
    assert_eq!(drawing.own.drawn.get("C"), Some(&2));
    let plate = inputs.tech.pdk().layout.capacitors[0].plate.clone();
    let first = (drawing.cell.shapes.iter())
        .position(|s| s.layer == plate)
        .expect("a top plate");
    drawing.cell.shapes.remove(first);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        problems_of(&checked),
        [
            "C has 2 units in the subcell's part but 1 top plate in the layout, 1 of its own \
          shapes'"
        ]
    );
}

#[test]
fn a_placer_holds_a_subcells_record_of_its_plates_to_its_part() {
    // The block draws 2 of C's 4 units, and places a tile whose part counts
    // the other 2: the plan sums to the multiplier. Its cell recording 2, it
    // finishes, crediting the tile with its record.
    let (part, cells) = tile_cells("tile", 2, 2, 2);
    let (mut inputs, mut drawing) = units_drawn("block", 4, 2, None, vec![subcell(&part, &cells)]);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let refused = checked.refusal.as_deref().unwrap_or_default();
    assert!(
        !refused.contains("C has") && !refused.contains("records"),
        "{refused}"
    );

    // Its cell recording 1, though its part counts 2: refused by the
    // placement's name, and the block's count short.
    let (part, cells) = tile_cells("tile", 2, 2, 1);
    let (mut inputs, mut drawing) = units_drawn("block", 4, 2, None, vec![subcell(&part, &cells)]);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        counted_problems(&checked),
        [
            "the subcell tile's cell records 1 top plate of C, but its part counts 2 units: a \
             placer credits a subcell with the units that its own `finish` counted, held to its \
             plan",
            "C has 4 units in the schematic but 3 top plates in the layout, 2 of its own \
             shapes', 1 of the subcell tile's",
        ]
    );
}

#[test]
fn a_subcell_holds_its_callees_record_one_level_down() {
    // `outer` draws 1 of C's 4 units and places `tile`, which draws 1 and
    // records 2: `outer`'s own `finish` refuses it.
    let (part, cells) = tile_cells("tile", 1, 1, 2);
    let (mut inputs, mut drawing) = units_drawn(
        "outer",
        4,
        1,
        Some(tile_part("outer", 2, &["tile"])),
        vec![subcell(&part, &cells)],
    );
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        counted_problems(&checked),
        [
            "the subcell tile's cell records 2 top plates of C, but its part counts 1 unit: a \
             placer credits a subcell with the units that its own `finish` counted, held to its \
             plan",
            "C has 2 units in the subcell's part but 3 top plates in the layout, 1 of its own \
             shapes', 2 of the subcell tile's",
        ]
    );
}

#[test]
fn a_subcells_record_is_of_a_pool_whole_once_and_of_a_count() {
    // The block draws 2 of C's 4 units and places a tile whose part counts
    // the other 2, its record doctored each way.
    let refusals = |doctor: fn(&mut Vec<DrawnUnits>)| {
        let (part, cells) = tile_recorded("tile", 2, 2, doctor);
        let (mut inputs, mut drawing) =
            units_drawn("block", 4, 2, None, vec![subcell(&part, &cells)]);
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "unexpected failure: {failure:?}");
        counted_problems(&checked)
    };
    // A device that is none of the pool's beside C.
    let found = refusals(|units| units[0].devices.push("unknown".into()));
    assert_eq!(
        found[0],
        "the subcell tile's cell records top plates of C and unknown, which aren't the module's \
         MIM capacitors that a top plate can't tell apart, each such set whole"
    );
    // The pool twice.
    let found = refusals(|units| units.push(units[0].clone()));
    assert_eq!(
        found[0],
        "the subcell tile's cell records 2 top plates of C again: a subcell's cell records each \
         set of capacitors that it draws plates of once, of a count more than none"
    );
    // A count of none.
    let found = refusals(|units| units[0].count = 0);
    assert_eq!(
        found[0],
        "the subcell tile's cell records 0 top plates of C: a subcell's cell records each set of \
         capacitors that it draws plates of once, of a count more than none"
    );
}

#[test]
fn a_copy_of_a_plate_stands_for_no_missing_one() {
    // A tile of 2 of C's 4 units with one top plate replaced by a copy of
    // the other: one plate, refused at its own `finish`.
    let (mut inputs, mut drawing) =
        units_drawn("tile", 4, 2, Some(tile_part("tile", 2, &[])), Vec::new());
    let plate = inputs.tech.pdk().layout.capacitors[0].plate.clone();
    let at: Vec<usize> = (drawing.cell.shapes.iter().enumerate())
        .filter(|(_, s)| s.layer == plate)
        .map(|(k, _)| k)
        .collect();
    drawing.cell.shapes[at[1]] = drawing.cell.shapes[at[0]].clone();
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        counted_problems(&checked),
        [
            "C has 2 units in the subcell's part but 1 top plate in the layout, 1 of its own \
          shapes'"
        ]
    );
}

#[test]
fn plates_that_touch_along_an_edge_are_refused_at_finish() {
    // Two units' top plates moved edge to edge, over one bottom plate under
    // a marker of both: one plate 10 um long, which the recognition would
    // read as two rectangles of C's size.
    let (mut inputs, mut drawing) = units_placed("touching");
    let layout = inputs.tech.pdk().layout.capacitors[0].clone();
    let mut plates: Vec<(usize, Rect)> = (drawing.cell.shapes.iter().enumerate())
        .filter(|(_, s)| s.layer == layout.plate)
        .map(|(k, s)| (k, s.rect.as_option().expect("a plate's rect").clone()))
        .collect();
    plates.sort_by_key(|(_, r)| r.x0);
    let (left, (k, right)) = (plates[0].1.clone(), plates[1].clone());
    let moved = left.x1 - right.x0;
    let right = Rect {
        x0: right.x0 + moved,
        x1: right.x1 + moved,
        ..right
    };
    drawing.cell.shapes[k].rect = MessageField::some(right.clone());
    let within = |r: &Rect| {
        [&left, &right]
            .iter()
            .any(|p| p.x0 <= r.x0 && r.x1 <= p.x1 && p.y0 <= r.y0 && r.y1 <= p.y1)
    };
    drawing.cell.shapes.retain(|s| {
        s.layer != layout.plate_cut || within(s.rect.as_option().expect("a cut's rect"))
    });
    let joined = Rect {
        x0: left.x0,
        y0: left.y0,
        x1: right.x1,
        y1: right.y1,
        ..Default::default()
    };
    drawing.cell.shapes.push(Shape {
        layer: layout.bottom.clone(),
        net: "bottom".into(),
        rect: MessageField::some(Rect {
            x0: joined.x0 - 600,
            y0: joined.y0 - 600,
            x1: joined.x1 + 600,
            y1: joined.y1 + 600,
            ..Default::default()
        }),
        ..Default::default()
    });
    drawing.cell.shapes.retain(|s| s.layer != "cap_mk");
    drawing.cell.shapes.push(Shape {
        layer: "cap_mk".into(),
        rect: MessageField::some(joined),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let found = counted_problems(&checked);
    assert!(
        found.iter().any(
            |p| p.contains("touch along an edge: one plate, which `finish` would count as two")
        ),
        "{found:?}"
    );
}

#[test]
fn a_plate_is_its_capacitors_by_its_size_in_its_own_frame() {
    // Two upright plates 5 um across and 8 along, where the schematic has a
    // dummy C of that size and a dummy D of 8 um by 5, on one net: both
    // C's, as the recognition reads them, so D is short and C over.
    let (mut inputs, mut drawing) = units_sized("framed", 2, 2, None, Vec::new(), (5_000, 8_000));
    let Some(module::Body::Netlist(netlist)) = &mut inputs.package.modules[0].body else {
        panic!("the module's netlist");
    };
    let Some(device::Kind::PdkCapacitor(c)) = &mut netlist.devices[0].kind else {
        panic!("C");
    };
    c.multiplier = 1;
    let mut d = c.as_ref().clone();
    (d.width_nm, d.length_nm) = (d.length_nm, d.width_nm);
    netlist.devices.push(Device {
        name: "D".into(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(d))),
        ..Default::default()
    });
    for device in &mut netlist.devices {
        if let Some(device::Kind::PdkCapacitor(c)) = &mut device.kind {
            c.b = "top".into();
        }
    }
    inputs.package.modules[0].ports.retain(|p| p.name == "top");
    for shape in &mut drawing.cell.shapes {
        if shape.net == "bottom" {
            shape.net = "top".into();
        }
    }
    drawing.cell.pins.retain(|p| p.net == "top");
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(
        counted_problems(&checked),
        [
            "C has 1 devices in the schematic but 2 in the layout",
            "D has 1 devices in the schematic but 0 in the layout"
        ]
    );
}

#[test]
fn a_bridge_between_two_plates_is_refused_at_finish() {
    // The two units' top plates joined by a rectangle on their layer and
    // net across the space between them, over one bottom plate under a
    // marker of all three: one plate, of no unit's size, which the plates
    // alone would count as C's two units.
    let (mut inputs, mut drawing) = units_placed("bridged");
    let layout = inputs.tech.pdk().layout.capacitors[0].clone();
    let mut plates: Vec<Rect> = (drawing.cell.shapes.iter())
        .filter(|s| s.layer == layout.plate)
        .map(|s| s.rect.as_option().expect("a plate's rect").clone())
        .collect();
    plates.sort_by_key(|r| r.x0);
    let [left, right] = plates.as_slice() else {
        panic!("two plates: {plates:?}");
    };
    assert_eq!((left.y0, left.y1), (right.y0, right.y1));
    let bridge = Rect {
        x0: left.x1,
        x1: right.x0,
        ..left.clone()
    };
    drawing.cell.shapes.push(Shape {
        layer: layout.plate.clone(),
        net: "top".into(),
        rect: MessageField::some(bridge),
        ..Default::default()
    });
    let joined = Rect {
        x0: left.x0,
        x1: right.x1,
        ..left.clone()
    };
    drawing.cell.shapes.push(Shape {
        layer: layout.bottom.clone(),
        net: "bottom".into(),
        rect: MessageField::some(Rect {
            x0: joined.x0 - 600,
            y0: joined.y0 - 600,
            x1: joined.x1 + 600,
            y1: joined.y1 + 600,
            ..Default::default()
        }),
        ..Default::default()
    });
    drawing.cell.shapes.retain(|s| s.layer != "cap_mk");
    drawing.cell.shapes.push(Shape {
        layer: "cap_mk".into(),
        rect: MessageField::some(joined),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let found = counted_problems(&checked);
    assert_eq!(
        found
            .iter()
            .filter(|p| p.contains(
                "touch along an edge: one plate of another size, which `finish` would count as \
                 a unit"
            ))
            .count(),
        2,
        "{found:?}"
    );
}

#[test]
fn a_subcells_plate_of_a_capacitor_outside_its_part_is_refused_at_its_own_finish() {
    // A tile whose part counts one of C's four units, which its row draws,
    // and a plate of D, 5 um by 8 um on C's nets, a pool of its own, that
    // its part doesn't own: refused at the tile's own `finish`, not by its
    // placer a level late.
    let (mut inputs, mut drawing) =
        units_drawn("tile", 4, 1, Some(tile_part("tile", 1, &[])), Vec::new());
    let Some(module::Body::Netlist(netlist)) = &mut inputs.package.modules[0].body else {
        panic!("the module's netlist");
    };
    let Some(device::Kind::PdkCapacitor(c)) = &netlist.devices[0].kind else {
        panic!("C");
    };
    let mut d = c.as_ref().clone();
    (d.length_nm, d.multiplier) = (8_000, 1);
    netlist.devices.push(Device {
        name: "D".into(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(d))),
        ..Default::default()
    });
    let layout = inputs.tech.pdk().layout.capacitors[0].clone();
    let right = (drawing.cell.shapes.iter())
        .filter_map(|s| s.rect.as_option())
        .map(|r| r.x1)
        .max()
        .expect("a shape");
    let plate = Rect {
        x0: right + 20_000,
        y0: 0,
        x1: right + 25_000,
        y1: 8_000,
        ..Default::default()
    };
    drawing.cell.shapes.push(Shape {
        layer: layout.bottom.clone(),
        net: "bottom".into(),
        rect: MessageField::some(Rect {
            x0: plate.x0 - 600,
            y0: plate.y0 - 600,
            x1: plate.x1 + 600,
            y1: plate.y1 + 600,
            ..Default::default()
        }),
        ..Default::default()
    });
    drawing.cell.shapes.push(Shape {
        layer: layout.plate.clone(),
        net: "top".into(),
        rect: MessageField::some(plate),
        ..Default::default()
    });
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let found = counted_problems(&checked);
    assert!(
        found.iter().any(|p| p
            == "D has 0 units in the subcell's part but 1 top plate in the layout, 1 of its own \
                shapes'"),
        "{found:?}"
    );
}
