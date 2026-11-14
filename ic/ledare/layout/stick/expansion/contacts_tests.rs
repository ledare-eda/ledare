//! Tests of the placed rows' reading, on rows written by hand: a row's
//! contacts selected by kind, net and half, left to right, about its
//! frame's axis.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use placed_rust_proto::ledare::rows::{Contact, Frame, Row, Rows, contact::Kind};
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
        names(&placed.select(row, Kind::SD, "tail", None)),
        ["a", "b", "c"]
    );
    assert_eq!(names(&placed.select(row, Kind::GATE, "tail", None)), ["g"]);
    assert!(placed.select(row, Kind::GATE, "out", None).is_empty());
    assert!(placed.row("tail").is_none());
}

#[test]
fn a_half_is_its_side_of_the_frames_axis_and_both_hold_one_on_it() {
    for offset in [0, 5000] {
        let rows = rows(offset);
        let placed = Placed::new(&rows);
        let row = placed.row("pair").unwrap();
        assert_eq!(placed.axis(row), offset);
        let left = placed.select(row, Kind::SD, "tail", Some(Half::Left));
        let right = placed.select(row, Kind::SD, "tail", Some(Half::Right));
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
