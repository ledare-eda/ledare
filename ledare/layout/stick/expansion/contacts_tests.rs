// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the placed rows' reading, on rows written by hand: a row's
//! contacts selected by kind, net and half, left to right, about its
//! frame's axis, and a contact's support by its name.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use placed_rust_proto::ledare::rows::{
    Contact, Frame, Object, Row, Rows, contact::Kind, object::Role,
};
use stick_frontend::variant::Half;

use super::Placed;

fn contact(name: &str, kind: Kind, net: &str, x0: i64, x1: i64) -> Contact {
    Contact {
        name: name.to_string(),
        shape: MessageField::some(Shape {
            layer: "m1".to_string(),
            net: net.to_string(),
            rect: MessageField::some(Rect {
                x0,
                y0: 0,
                x1,
                y1: 100,
                ..Default::default()
            }),
            ..Default::default()
        }),
        kind: EnumValue::from(kind),
        ..Default::default()
    }
}

/// A row `pair` in frame `core`, moved `offset` right, whose contacts are
/// written in another order than left to right: three of "tail", one of
/// them on the axis, and a gate strap of "tail" too.
fn rows(offset: i64) -> Rows {
    Rows {
        rows: vec![Row {
            name: "pair".to_string(),
            frame: "core".to_string(),
            contacts: vec![
                contact("c", Kind::SD, "tail", offset + 200, offset + 300),
                contact("a", Kind::SD, "tail", offset - 300, offset - 200),
                contact("b", Kind::SD, "tail", offset - 50, offset + 50),
                contact("o", Kind::SD, "out", offset - 150, offset - 100),
                contact("g", Kind::GATE, "tail", offset + 100, offset + 150),
            ],
            ..Default::default()
        }],
        frames: vec![Frame {
            name: "core".to_string(),
            offset,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn names(found: &[&Contact]) -> Vec<String> {
    found.iter().map(|c| c.name.clone()).collect()
}

#[test]
fn selects_by_kind_and_net_left_to_right() {
    let rows = rows(0);
    let placed = Placed::new(&rows);
    let row = placed.row("pair").unwrap();
    assert_eq!(
        names(&placed.select(row, &[Kind::SD], "tail", None, None)),
        ["a", "b", "c"]
    );
    assert_eq!(
        names(&placed.select(row, &[Kind::GATE], "tail", None, None)),
        ["g"]
    );
    assert!(
        placed
            .select(row, &[Kind::GATE], "out", None, None)
            .is_empty()
    );
    assert!(placed.row("tail").is_none());
}

#[test]
fn a_half_is_its_side_of_the_frames_axis_and_both_hold_one_on_it() {
    for offset in [0, 5000] {
        let rows = rows(offset);
        let placed = Placed::new(&rows);
        let row = placed.row("pair").unwrap();
        assert_eq!(placed.axis(row), offset);
        let left = placed.select(row, &[Kind::SD], "tail", Some(Half::Left), None);
        let right = placed.select(row, &[Kind::SD], "tail", Some(Half::Right), None);
        assert_eq!(names(&left), ["a", "b"]);
        assert_eq!(names(&right), ["b", "c"]);
    }
}

#[test]
fn one_frame_stands_about_x_0() {
    let mut rows = rows(0);
    rows.frames.clear();
    rows.rows[0].frame.clear();
    let placed = Placed::new(&rows);
    assert_eq!(placed.axis(placed.row("pair").unwrap()), 0);
}

#[test]
fn a_row_of_cells_pins_are_its_terminals_and_rails_together() {
    let rows = Rows {
        rows: vec![Row {
            name: "stages".to_string(),
            contacts: vec![
                contact("stages.X2.vdd", Kind::RAIL, "vdd", 2500, 4500),
                contact("stages.X1.vdd", Kind::RAIL, "vdd", 0, 2000),
                contact("stages.X1.y", Kind::TERMINAL, "vdd", 1500, 1800),
                contact("stages.X1.a", Kind::TERMINAL, "in", 0, 300),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let placed = Placed::new(&rows);
    let row = placed.row("stages").unwrap();
    assert_eq!(
        names(&placed.select(row, &[Kind::TERMINAL, Kind::RAIL], "vdd", None, None)),
        ["stages.X1.vdd", "stages.X1.y", "stages.X2.vdd"]
    );
    assert_eq!(
        names(&placed.select(row, &[Kind::TERMINAL], "vdd", None, None)),
        ["stages.X1.y"]
    );
}

/// A support object of `row` named `name`, on `net`, at the rectangle of
/// [`contact`]'s window from `x0` to `x1`.
fn support(name: &str, row: &str, net: &str, x0: i64, x1: i64) -> Object {
    Object {
        name: name.to_string(),
        rect: MessageField::some(Rect {
            x0,
            y0: 0,
            x1,
            y1: 100,
            ..Default::default()
        }),
        row: row.to_string(),
        role: EnumValue::from(Role::SUPPORT),
        net: net.to_string(),
        ..Default::default()
    }
}

#[test]
fn a_contacts_support_is_the_one_named_after_it_though_another_shares_its_place() {
    // Two pins of one port at one place, on two metals and one net, whose
    // supports differ in their names alone, as a cell's may
    // (rows/testdata/cells.txtpb's `wide`).
    let mut low = contact("stages.X4.a.0", Kind::TERMINAL, "in", 0, 600);
    let mut high = contact("stages.X4.a.1", Kind::TERMINAL, "in", 0, 600);
    low.shape.as_option_mut().unwrap().layer = "m2".to_string();
    high.shape.as_option_mut().unwrap().layer = "m3".to_string();
    let rows = Rows {
        rows: vec![Row {
            name: "stages".to_string(),
            contacts: vec![low.clone(), high.clone()],
            ..Default::default()
        }],
        objects: vec![
            support("native.stages.X4.a.0", "stages", "in", 0, 600),
            support("native.stages.X4.a.1", "stages", "in", 0, 600),
        ],
        ..Default::default()
    };
    let placed = Placed::new(&rows);
    assert_eq!(
        placed.support("stages", &low).map(|o| o.name.as_str()),
        Some("native.stages.X4.a.0")
    );
    assert_eq!(
        placed.support("stages", &high).map(|o| o.name.as_str()),
        Some("native.stages.X4.a.1")
    );
    // Of another row, or of none, it is no support of this row's contact.
    assert!(placed.support("other", &low).is_none());
    let lone = contact("stages.X4.y", Kind::TERMINAL, "out", 0, 600);
    assert!(placed.support("stages", &lone).is_none());
}

#[test]
fn select_filters_by_structured_device_and_terminal() {
    use stick_frontend::Span;
    use stick_frontend::variant::{PinEntry, PinFilter, PinFilterKind};

    let pin_contact = |name: &str, device: &str, terminal: &str, x0: i64, x1: i64| {
        let mut c = contact(name, Kind::TERMINAL, "fb", x0, x1);
        c.device = device.to_string();
        c.terminal = terminal.to_string();
        c
    };
    let rows = Rows {
        rows: vec![Row {
            name: "cells".to_string(),
            contacts: vec![
                pin_contact("cells.X1.d", "X1", "d", -400, -200),
                pin_contact("cells.X3.y.0", "X3", "y", 100, 300),
                pin_contact("cells.X3.y.1", "X3", "y", 350, 550),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let placed = Placed::new(&rows);
    let row = placed.row("cells").unwrap();
    let filter = |kind: PinFilterKind, dev: &str, term: &str| PinFilter {
        kind,
        pins: vec![PinEntry {
            device: dev.to_string(),
            terminal: term.to_string(),
            kind: reference_kinds::Kind::PartPort,
            pin_key: None,
            range: Span::default(),
        }],
        key: None,
        range: Span::default(),
    };

    // Multi-shape port: `only = [port("X3.y")]` selects both shapes.
    let only_x3 = filter(PinFilterKind::Only, "X3", "y");
    assert_eq!(
        names(&placed.select(row, &[Kind::TERMINAL], "fb", None, Some(&only_x3))),
        ["cells.X3.y.0", "cells.X3.y.1"]
    );
    // `without = [port("X3.y")]` keeps only `X1.d`.
    let without_x3 = filter(PinFilterKind::Without, "X3", "y");
    assert_eq!(
        names(&placed.select(row, &[Kind::TERMINAL], "fb", None, Some(&without_x3))),
        ["cells.X1.d"]
    );
    // Half + filter intersect cleanly.
    assert!(
        placed
            .select(
                row,
                &[Kind::TERMINAL],
                "fb",
                Some(Half::Left),
                Some(&only_x3)
            )
            .is_empty()
    );
    assert_eq!(
        names(&placed.select(
            row,
            &[Kind::TERMINAL],
            "fb",
            Some(Half::Right),
            Some(&only_x3)
        )),
        ["cells.X3.y.0", "cells.X3.y.1"]
    );
}
