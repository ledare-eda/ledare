// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' declarations that the Python's tests placed, as Stick's cases'
//! case_drawing.py writes them (`declarations`, `transistors`, `taps`), and
//! the schematics of their blocks as `Netlist.build` gave them, by the
//! schematic scripts' host's `Netlist` of the PDK's classes.

use std::collections::BTreeMap;

use buffa::MessageField;
use circuit_rust_proto::ledare::{Package, Port, port};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, DeclaredPort, Pair, Preset, declared_intent,
};
use placement_rust_proto::ledare::rows::{
    Capacitors, Declarations, DeclaredFrame, DeclaredRow, Names, Resistors, StatedGap, Taps,
    Transistors, Turn, Value, Values, declared_row, stated_gap, value,
};
use procedural_finish::netlist::{Connected, Netlist};

use crate::descriptor;

fn of(v: value::Value) -> Value {
    Value {
        value: Some(v),
        ..Default::default()
    }
}

/// `rows`, from the top down, as one frame of the rows' declarations, `gaps`
/// nm apart (case_drawing.py's `declarations`).
pub fn declarations(rows: Vec<DeclaredRow>, gaps: &[i64]) -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows,
            gaps: gaps
                .iter()
                .map(|&nm| StatedGap {
                    gap: Some(stated_gap::Gap::Nm(nm)),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn gaps_of(gaps: &[i64]) -> Vec<StatedGap> {
    gaps.iter()
        .map(|&nm| StatedGap {
            gap: Some(stated_gap::Gap::Nm(nm)),
            ..Default::default()
        })
        .collect()
}

/// A gap of at least `nm` nm, `auto` at 0, the rows' least
/// (case_drawing.py's `least`).
pub fn least(nm: i64) -> StatedGap {
    StatedGap {
        gap: Some(stated_gap::Gap::AtLeast(nm)),
        ..Default::default()
    }
}

/// A gap of `nm` nm exactly, as a number of nm states it.
pub fn exact(nm: i64) -> StatedGap {
    StatedGap {
        gap: Some(stated_gap::Gap::Nm(nm)),
        ..Default::default()
    }
}

/// `declared` with every gap pinned, its `source` cleared: each frame's
/// gaps between its rows at `row_gaps_by_frame`'s, frame by frame, and
/// where frames stand side by side the gaps between them at
/// `frame_gaps_nm`, each a number of nm, as request_checks.py's
/// `stated_back` places the rows again at a report's gaps.
pub fn pin_declarations(
    declared: &mut Declarations,
    row_gaps_by_frame: &[Vec<i64>],
    frame_gaps_nm: &[i64],
) {
    assert_eq!(declared.frames.len(), row_gaps_by_frame.len());
    for (frame, gaps) in declared.frames.iter_mut().zip(row_gaps_by_frame) {
        frame.gaps = gaps_of(gaps);
    }
    if declared.frames.len() > 1 {
        declared.gaps = gaps_of(frame_gaps_nm);
    }
}

/// `rows`, from the top down, as one frame of the rows' declarations,
/// `gaps` apart, each as stated, a number of nm or at least one
/// (case_drawing.py's `declarations`).
pub fn declarations_stated(rows: Vec<DeclaredRow>, gaps: Vec<StatedGap>) -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows,
            gaps,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `framed`, from left to right, `gaps` apart, each as stated, their top
/// rows' tops level (case_drawing.py's `frames`, `align="top"`).
pub fn frames_at_top(framed: Vec<DeclaredFrame>, gaps: Vec<StatedGap>) -> Declarations {
    Declarations {
        frames: framed,
        gaps,
        align: MessageField::some(of(value::Value::Str("top".into()))),
        ..Default::default()
    }
}

/// A frame `name` of `rows`, from the top down, `gaps` nm apart
/// (case_drawing.py's `frame`).
pub fn frame(name: &str, rows: Vec<DeclaredRow>, gaps: &[i64]) -> DeclaredFrame {
    DeclaredFrame {
        name: name.into(),
        rows,
        gaps: gaps_of(gaps),
        ..Default::default()
    }
}

/// `framed`, from left to right, `gaps` nm apart, aligned at the rows
/// `align`, one in each frame, the middles of whose rails stand level
/// (case_drawing.py's `frames`).
pub fn frames(framed: Vec<DeclaredFrame>, gaps: &[i64], align: &[&str]) -> Declarations {
    Declarations {
        frames: framed,
        gaps: gaps_of(gaps),
        align: MessageField::some(of(value::Value::Tuple(Box::new(Values {
            items: align
                .iter()
                .map(|&name| of(value::Value::Str(name.into())))
                .collect(),
            ..Default::default()
        })))),
        ..Default::default()
    }
}

/// A row of resistors `name`: `left`, from left to right, no axis, none
/// flipped, each on the tap of its body below it, the row's rail
/// (case_drawing.py's `resistors`).
pub fn resistors(name: &str, left: &[&str]) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Resistors(Box::new(Resistors {
            left: left.iter().map(|&s| s.into()).collect(),
            name: MessageField::some(of(value::Value::Str(name.into()))),
            tap: MessageField::some(of(value::Value::Str("down".into()))),
            flipped: MessageField::some(of(value::Value::Tuple(Box::default()))),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A row of a capacitor `name`: `names`, its contacts on its `contacts`
/// side, each of `turned` turned by its degrees (case_drawing.py's
/// `capacitors`, and a test's `row.capacitors.turned.add`).
pub fn capacitors(
    name: &str,
    names: &[&str],
    contacts: &str,
    turned: &[(&str, i64)],
) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
            names: names.iter().map(|&s| s.into()).collect(),
            name: MessageField::some(of(value::Value::Str(name.into()))),
            contacts: MessageField::some(of(value::Value::Str(contacts.into()))),
            turned: turned
                .iter()
                .map(|&(instance, degrees)| Turn {
                    instance: instance.into(),
                    degrees,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A row of transistors `name`: `left`, from left to right, and, where
/// given, `right`, the other half of a mirrored row beyond its axis; turned
/// `sd`, with no dummies and nothing butted (case_drawing.py's
/// `transistors`).
pub fn transistors(name: &str, left: &[&str], right: Option<&[&str]>, sd: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: left.iter().map(|&s| s.into()).collect(),
            right: right.map_or_else(MessageField::none, |names| {
                MessageField::some(Names {
                    names: names.iter().map(|&s| s.into()).collect(),
                    ..Default::default()
                })
            }),
            sd: MessageField::some(of(value::Value::Str(sd.into()))),
            dummies: MessageField::some(of(value::Value::Int(0))),
            butted: MessageField::some(of(value::Value::Bool(false))),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A row of taps `name` on `net`, of one row of contacts
/// (case_drawing.py's `taps`).
pub fn taps(name: &str, net: &str) -> DeclaredRow {
    taps_of(name, net, Value::default())
}

/// A row of taps `name` on `net` whose rail is `nm` tall, of one row of
/// contacts.
pub fn taps_of_rail(name: &str, net: &str, nm: i64) -> DeclaredRow {
    taps_of(name, net, of(value::Value::Int(nm)))
}

fn taps_of(name: &str, net: &str, rail_width: Value) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: name.into(),
            net: net.into(),
            rail_width: MessageField::some(rail_width),
            contact_rows: MessageField::some(of(value::Value::Int(1))),
            width: MessageField::some(Value::default()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn port(name: &str, direction: port::Direction, role: port::Role) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: direction.into(),
            role: role.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A signal's port, both ways (schematic.py's `inout`).
pub fn inout(name: &str) -> DeclaredPort {
    port(name, port::Direction::INOUT, port::Role::SIGNAL)
}

/// A signal's input (schematic.py's `inp`).
pub fn input(name: &str) -> DeclaredPort {
    port(name, port::Direction::INPUT, port::Role::SIGNAL)
}

/// A signal's output (schematic.py's `out`).
pub fn output(name: &str) -> DeclaredPort {
    port(name, port::Direction::OUTPUT, port::Role::SIGNAL)
}

/// The ground's port (schematic.py's `ground`).
pub fn ground(name: &str) -> DeclaredPort {
    port(name, port::Direction::INOUT, port::Role::GROUND)
}

/// `members` stated moderately matched (intents.py's `ModerateMatch`).
pub fn moderate_match(members: &[&str]) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::ModerateMatch(Box::new(Preset {
            members: members.iter().map(|&m| m.into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `a` and `b` stated symmetric (intents.py's `Symmetric`).
pub fn symmetric(a: &str, b: &str) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::Symmetric(Box::new(Pair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// An NMOS of `pdk`'s core class, `width_nm` wide in all and `length_nm`
/// long, of `fingers`, each terminal on its net of `pins` (d, g, s and b).
pub struct Nmos<'a> {
    pub name: &'a str,
    pub width_nm: i64,
    pub length_nm: i64,
    pub fingers: i32,
    pub pins: [&'a str; 4],
}

/// The least length of `pdk`'s core class, of its NMOS's and PMOS's
/// (pdk.py's `DeviceClass.min_length_nm`).
pub fn core_min_length(pdk: &str) -> i64 {
    let descriptor = descriptor(pdk);
    let core = descriptor
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("its core class");
    let nmos = core.nmos.as_option().map_or(0, |c| c.min_length_nm);
    let pmos = core.pmos.as_option().map_or(0, |c| c.min_length_nm);
    nmos.max(pmos)
}

/// The block `base` of `devices` on `pdk`, of `intents` in their order
/// after them, and of `ports`, as `Netlist.build` gives it.
pub fn block(
    base: &str,
    pdk: &str,
    devices: &[Nmos<'_>],
    intents: &[DeclaredIntent],
    ports: &[DeclaredPort],
) -> Package {
    let classes = pdk_classes::Pdk::new(descriptor(pdk)).expect("the PDK's classes");
    let core = classes.device_class("core").expect("its core class");
    let mut netlist = Netlist::default();
    for device in devices {
        let kind = core
            .nmos(pdk_classes::MosfetSize {
                width_nm: device.width_nm.into(),
                length_nm: device.length_nm,
                fingers: device.fingers,
                multiplier: 1,
            })
            .expect("an NMOS");
        let pins: BTreeMap<String, Connected> = ["d", "g", "s", "b"]
            .into_iter()
            .zip(device.pins)
            .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
            .collect();
        netlist
            .place_device(device.name, kind, &pins)
            .expect("the device placed");
    }
    for intent in intents {
        let expanded = procedural_finish::intents::expand(intent).expect("the intent");
        netlist.add_intents(&expanded);
    }
    netlist.build(base, ports).expect("the block built")
}
