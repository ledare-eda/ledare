// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared fixture builders for `layout_view` integration tests.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::{
    ColumnIndex, Expanded, FrameIndex, TrackIndex, WireIndex,
};
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment, Via, node, segment};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact};

/// Minimal valid `Expanded` + `Rows` pair with one 2-contact row, one vertical
/// escape segment, one horizontal track wire, and one column.
#[must_use]
pub fn minimal_expanded_and_rows() -> (Expanded, Rows) {
    let mut rows = Rows::default();
    rows.rows.push(Row {
        name: "pair".to_owned(),
        offset: 0,
        envelope: MessageField::some(Rect {
            x0: -1000,
            y0: 0,
            x1: 1000,
            y1: 1200,
            ..Default::default()
        }),
        contacts: vec![
            Contact {
                name: "pair.x.sd.0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m1".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -500,
                        y0: 200,
                        x1: -300,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                kind: EnumValue::from(contact::Kind::SD),
                up: Some(true),
                ..Default::default()
            },
            Contact {
                name: "pair.out.sd.1".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m1".to_owned(),
                    net: "out".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 300,
                        y0: 200,
                        x1: 500,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                kind: EnumValue::from(contact::Kind::SD),
                up: Some(true),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    for c in &rows.rows[0].contacts {
        rows.pins.push(placed_rust_proto::ledare::rows::Pin {
            name: c.name.clone(),
            shape: c.shape.clone(),
            ..Default::default()
        });
    }

    let mut graph = Graph::default();
    graph.nodes.push(Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: "pair.x.sd.0".to_owned(),
            source: "pair.x.sd.0".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "x@t0".to_owned(),
            bottom: "m1".to_owned(),
            top: "m2".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.segments.push(Segment {
        name: "esc".to_owned(),
        layer: "m1".to_owned(),
        start: "pair.x.sd.0".to_owned(),
        end: "x@t0".to_owned(),
        direction: EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });

    let expanded = Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![TrackIndex {
                label: "t0".to_owned(),
                wires: vec![WireIndex {
                    name: "t0.x".to_owned(),
                    net: "x".to_owned(),
                    layer: "m2".to_owned(),
                    stops: vec!["x@t0".to_owned()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            columns: vec![ColumnIndex {
                label: "x".to_owned(),
                net: "x".to_owned(),
                layer: "m3".to_owned(),
                nodes: vec!["x@t0".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    (expanded, rows)
}

/// Extracts all double-quoted HTML attribute values for `name` in document order.
#[must_use]
pub fn html_attributes<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let marker = format!(" {name}=\"");
    html.match_indices(&marker)
        .map(|(start, _)| {
            let value = &html[start + marker.len()..];
            &value[..value.find('"').unwrap()]
        })
        .collect()
}
